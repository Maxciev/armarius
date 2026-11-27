//! FictionBook 2 (`.fb2`, and `.fb2.zip` / `.fbz`, a zip holding one): an XML file with the
//! book's details in `<description>`, its text in `<body>` (nested `<section>`s with their
//! `<title>`s), its notes in a second body named "notes" and its pictures as base64 `<binary>`s.
//!
//! Sections become headings and the table of contents (one page per chapter); poems, epigraphs,
//! citations and tables keep their shape with a few classes; a link to a note becomes a small
//! raised number that leads to the note, and the note leads back.

use super::{anchor, assemble, attr, base64, decode, failed, finish_meta, from_page, mend_xml, parse_xml, Block, Layout, BASE_CSS};
use crate::convert::book::{escape, Book};
use crate::error::AppResult;
use roxmltree::Node;
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::Path;

const CSS: &str = "p { margin: 0; text-indent: 1.5em; }
h1 + p, h2 + p, h3 + p, h4 + p, h5 + p, h6 + p, p.subtitle + p, p.first { text-indent: 0; }
p.subtitle { text-align: center; font-weight: bold; text-indent: 0; margin: 0.5em 0; }
p.empty { text-indent: 0; }
blockquote.epigraph { margin: 0.5em 0 1em 30%; font-style: italic; }
p.text-author { text-align: right; font-style: italic; text-indent: 0; }
div.poem { margin: 0.75em 2em; }
div.stanza { margin: 0.5em 0; }
p.v { text-indent: 0; margin-left: 1em; text-indent: -1em; }
p.date { text-align: right; font-size: smaller; text-indent: 0; }
p.poem-title { font-weight: bold; text-indent: 0; }
div.note p.note-title { font-weight: bold; text-indent: 0; }
";

/// Reads an FB2 file, or a zip holding one.
pub fn read(path: &Path) -> AppResult<Book> {
    let bytes = std::fs::read(path)?;
    let bytes = if bytes.starts_with(b"PK") { from_zip(path)? } else { bytes };
    let mut book = from_bytes(&bytes)?;
    finish_meta(&mut book, path);
    Ok(book)
}

fn from_zip(path: &Path) -> AppResult<Vec<u8>> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path)?).map_err(failed)?;
    let index = (0..zip.len())
        .find(|i| zip.by_index(*i).ok().and_then(|e| e.name().ok().map(|n| n.to_lowercase().ends_with(".fb2"))).unwrap_or(false))
        .ok_or_else(|| failed("no .fb2 file in the zip"))?;
    let mut data = Vec::new();
    zip.by_index(index).map_err(failed)?.read_to_end(&mut data)?;
    Ok(data)
}

/// The encoding an XML declaration names.
fn declared_encoding(bytes: &[u8]) -> Option<String> {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(200)]).into_owned();
    let start = head.find("encoding=")? + 9;
    let quote = head[start..].chars().next()?;
    let rest = &head[start + 1..];
    Some(rest[..rest.find(quote)?].to_string())
}

pub(crate) fn from_bytes(bytes: &[u8]) -> AppResult<Book> {
    let text = decode(bytes, declared_encoding(bytes).as_deref()).replace('\0', "");
    // the declaration names the encoding the text no longer is in
    let text = match text.trim_start_matches('\u{feff}').strip_prefix("<?xml") {
        Some(rest) => rest.find("?>").map_or(text.clone(), |end| rest[end + 2..].to_string()),
        None => text,
    };
    let mended;
    let doc = match parse_xml(&text) {
        Ok(doc) => doc,
        Err(_) => {
            mended = mend_xml(&text);
            parse_xml(&mended).map_err(|e| failed(format!("not a valid FB2 file: {e}")))?
        }
    };
    let root = doc.root_element();
    if root.tag_name().name() != "FictionBook" {
        return Err(failed("not an FB2 file"));
    }
    let mut book = Book::default();
    let mut reader = Reader { book: &mut book, binaries: HashMap::new(), images: HashMap::new(), notes: HashSet::new(), note_refs: HashMap::new(), blocks: Vec::new() };
    for binary in root.children().filter(|n| n.tag_name().name() == "binary") {
        if let (Some(id), Some(data)) = (binary.attribute("id"), binary.text()) {
            reader.binaries.insert(id.to_string(), data.to_string());
        }
    }
    let description = child(root, "description");
    if let Some(d) = description {
        reader.details(d);
    }
    let bodies: Vec<Node> = root.children().filter(|n| n.tag_name().name() == "body").collect();
    let is_notes = |b: &Node| b.attribute("name").is_some_and(|n| matches!(n.to_lowercase().as_str(), "notes" | "comments" | "footnotes"));
    // the anchors of the notes, so that links to them become note references
    for body in bodies.iter().filter(|b| is_notes(b)) {
        for section in body.descendants().filter(|n| n.tag_name().name() == "section") {
            if let Some(id) = section.attribute("id") {
                reader.notes.insert(id.to_string());
            }
        }
    }
    let (notes, main): (Vec<Node>, Vec<Node>) = bodies.into_iter().partition(is_notes);
    for body in main {
        reader.blocks.push(Block::Break);
        reader.body(body, false);
    }
    for body in notes {
        reader.blocks.push(Block::Break);
        reader.body(body, true);
    }
    let blocks = std::mem::take(&mut reader.blocks);
    let css = format!("{BASE_CSS}{CSS}");
    assemble(&mut book, blocks, &Layout { css: Some(&css), ..Layout::default() });
    Ok(book)
}

fn child<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    node.children().find(|n| n.tag_name().name() == name)
}

fn text(node: Node) -> String {
    node.descendants().filter(|n| n.is_text()).filter_map(|n| n.text()).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn child_text(node: Node, name: &str) -> Option<String> {
    child(node, name).map(text).filter(|t| !t.is_empty())
}

struct Reader<'b> {
    book: &'b mut Book,
    binaries: HashMap<String, String>,
    /// binary id → href of the picture in the book, once added
    images: HashMap<String, String>,
    notes: HashSet<String>,
    /// note id → anchor of its first reference
    note_refs: HashMap<String, String>,
    blocks: Vec<Block>,
}

impl Reader<'_> {
    fn details(&mut self, description: Node) {
        let meta = &mut self.book.meta;
        if let Some(info) = child(description, "title-info") {
            meta.title = child_text(info, "book-title").unwrap_or_default();
            meta.authors = info.children().filter(|n| n.tag_name().name() == "author").filter_map(author).collect();
            meta.tags = info.children().filter(|n| n.tag_name().name() == "genre").map(text).filter(|t| !t.is_empty()).collect();
            meta.language = child_text(info, "lang").map(|l| l.to_lowercase());
            if let Some(annotation) = child(info, "annotation") {
                let mut html = String::new();
                for n in annotation.children().filter(|n| n.is_element()) {
                    if n.tag_name().name() == "p" {
                        html.push_str(&format!("<p>{}</p>", escape(&text(n))));
                    }
                }
                meta.description = (!html.is_empty()).then_some(html);
            }
            if let Some(seq) = child(info, "sequence")
                && let Some(name) = seq.attribute("name").map(str::trim).filter(|n| !n.is_empty()) {
                    let number = seq.attribute("number").and_then(|n| n.trim().parse::<f64>().ok()).unwrap_or(1.0);
                    meta.series = Some((name.to_string(), number));
                }
            if let Some(date) = child(info, "date") {
                meta.published = date.attribute("value").map(str::to_string).or_else(|| Some(text(date))).filter(|d| !d.is_empty());
            }
            let cover = child(info, "coverpage").and_then(|c| c.descendants().find(|n| n.tag_name().name() == "image")).and_then(|i| attr(i, "href")).map(str::to_string);
            if let Some(href) = cover.and_then(|h| self.image(&h)) {
                self.book.cover = Some(href);
            }
        }
        let meta = &mut self.book.meta;
        if let Some(publish) = child(description, "publish-info") {
            meta.publisher = child_text(publish, "publisher");
            if let Some(year) = child_text(publish, "year") {
                meta.published = Some(year);
            }
            meta.isbn = child_text(publish, "isbn").map(|i| i.chars().filter(|c| c.is_ascii_digit() || *c == 'X' || *c == 'x').collect::<String>().to_uppercase()).filter(|i| matches!(i.len(), 10 | 13));
        }
        if let Some(info) = child(description, "document-info") {
            meta.uuid = child_text(info, "id");
        }
    }

    /// The href of the picture a `#id` link names, added to the book the first time.
    fn image(&mut self, link: &str) -> Option<String> {
        let id = link.trim().trim_start_matches('#');
        if let Some(href) = self.images.get(id) {
            return Some(href.clone());
        }
        let data = base64(self.binaries.get(id)?);
        if data.is_empty() {
            return None;
        }
        let href = super::add_image(self.book, id, data);
        self.images.insert(id.to_string(), href.clone());
        Some(href)
    }

    fn body(&mut self, body: Node, notes: bool) {
        for node in body.children().filter(|n| n.is_element()) {
            match node.tag_name().name() {
                "title" => {
                    let html = self.title(node);
                    self.blocks.push(Block::Heading { level: 1, html, id: None });
                }
                "epigraph" => {
                    let html = self.epigraph(node);
                    self.blocks.push(Block::Html(html));
                }
                "image" => {
                    let html = self.picture(node, true);
                    self.blocks.push(Block::Html(html));
                }
                "section" if notes => self.note(node),
                "section" => self.section(node, 1),
                _ => {}
            }
        }
    }

    fn section(&mut self, section: Node, depth: u8) {
        // a new page for each part and each chapter of some length
        if depth == 1 || (depth <= 3 && section.range().len() > 6000) {
            self.blocks.push(Block::Break);
        }
        let mut id = section.attribute("id").map(anchor);
        let has_title = child(section, "title").is_some();
        if !has_title
            && let Some(id) = id.take() {
                self.blocks.push(Block::Html(format!("<div id=\"{id}\"></div>")));
            }
        for node in section.children().filter(|n| n.is_element()) {
            match node.tag_name().name() {
                "title" => {
                    let html = self.title(node);
                    // a section's title is a heading one level below its parent's (the book's own title is 1)
                    self.blocks.push(Block::Heading { level: depth.min(6), html, id: id.take() });
                }
                "section" => self.section(node, depth + 1),
                _ => {
                    let html = self.block(node);
                    if !html.is_empty() {
                        self.blocks.push(Block::Html(html));
                    }
                }
            }
        }
    }

    /// A note of the notes body: its title (often its number) leads back to the first place
    /// that refers to it.
    fn note(&mut self, section: Node) {
        let Some(raw_id) = section.attribute("id") else {
            // a group of notes, or text in the notes body
            for node in section.children().filter(|n| n.is_element()) {
                match node.tag_name().name() {
                    "section" => self.note(node),
                    "title" => {
                        let html = self.title(node);
                        self.blocks.push(Block::Heading { level: 2, html, id: None });
                    }
                    _ => {
                        let html = self.block(node);
                        self.blocks.push(Block::Html(html));
                    }
                }
            }
            return;
        };
        let id = anchor(raw_id);
        let back = self.note_refs.get(raw_id).cloned();
        let mut html = format!("<div class=\"note\" id=\"{id}\">");
        let mut titled = false;
        for node in section.children().filter(|n| n.is_element()) {
            if node.tag_name().name() == "title" {
                let title = self.title(node);
                match &back {
                    Some(r) => html.push_str(&format!("<p class=\"note-title\"><a href=\"#{r}\">{title}</a></p>")),
                    None => html.push_str(&format!("<p class=\"note-title\">{title}</p>")),
                }
                titled = true;
            } else {
                html.push_str(&self.block(node));
            }
        }
        if !titled
            && let Some(r) = &back {
                html.push_str(&format!("<p class=\"note-title\"><a href=\"#{r}\">↩</a></p>"));
            }
        html.push_str("</div>");
        self.blocks.push(Block::Html(html));
    }

    /// A title's paragraphs, one line each.
    fn title(&mut self, title: Node) -> String {
        let lines: Vec<String> = title
            .children()
            .filter(|n| n.is_element())
            .filter(|n| n.tag_name().name() == "p")
            .map(|p| self.inline(p))
            .filter(|l| !l.trim().is_empty())
            .collect();
        lines.join("<br/>")
    }

    fn id_attr(node: Node) -> String {
        node.attribute("id").map(|i| format!(" id=\"{}\"", anchor(i))).unwrap_or_default()
    }

    /// A block of a section, as XHTML.
    fn block(&mut self, node: Node) -> String {
        let id = Self::id_attr(node);
        match node.tag_name().name() {
            "p" => format!("<p{id}>{}</p>", self.inline(node)),
            "empty-line" => "<p class=\"empty\">\u{a0}</p>".to_string(),
            "subtitle" => format!("<p class=\"subtitle\"{id}>{}</p>", self.inline(node)),
            "text-author" => format!("<p class=\"text-author\"{id}>{}</p>", self.inline(node)),
            "date" => format!("<p class=\"date\"{id}>{}</p>", self.inline(node)),
            "image" => self.picture(node, true),
            "epigraph" => self.epigraph(node),
            "cite" => format!("<blockquote class=\"cite\"{id}>{}</blockquote>", self.blocks_of(node)),
            "annotation" => format!("<div class=\"annotation\"{id}>{}</div>", self.blocks_of(node)),
            "poem" => format!("<div class=\"poem\"{id}>{}</div>", self.blocks_of(node)),
            "stanza" => format!("<div class=\"stanza\"{id}>{}</div>", self.blocks_of(node)),
            "v" => format!("<p class=\"v\"{id}>{}</p>", self.inline(node)),
            "title" => format!("<p class=\"poem-title\"{id}>{}</p>", self.title(node)),
            "table" => self.table(node),
            // a section where it should not be (inside a cite…): its content
            "section" => self.blocks_of(node),
            _ => {
                let inner = self.inline(node);
                if inner.trim().is_empty() { String::new() } else { format!("<p{id}>{inner}</p>") }
            }
        }
    }

    fn blocks_of(&mut self, node: Node) -> String {
        node.children().filter(|n| n.is_element()).map(|n| self.block(n)).collect()
    }

    fn epigraph(&mut self, node: Node) -> String {
        format!("<blockquote class=\"epigraph\"{}>{}</blockquote>", Self::id_attr(node), self.blocks_of(node))
    }

    fn table(&mut self, table: Node) -> String {
        let mut html = format!("<table{}>", Self::id_attr(table));
        for row in table.children().filter(|n| n.tag_name().name() == "tr") {
            html.push_str("<tr>");
            for cell in row.children().filter(|n| matches!(n.tag_name().name(), "td" | "th")) {
                let tag = cell.tag_name().name();
                let mut attrs = String::new();
                for name in ["colspan", "rowspan"] {
                    if let Some(v) = cell.attribute(name).filter(|v| v.chars().all(|c| c.is_ascii_digit()) && !v.is_empty()) {
                        attrs.push_str(&format!(" {name}=\"{v}\""));
                    }
                }
                if let Some(align) = cell.attribute("align").filter(|a| matches!(*a, "left" | "right" | "center")) {
                    attrs.push_str(&format!(" class=\"{align}\""));
                }
                html.push_str(&format!("<{tag}{attrs}>{}</{tag}>", self.inline(cell)));
            }
            html.push_str("</tr>");
        }
        html.push_str("</table>");
        html
    }

    fn picture(&mut self, node: Node, block: bool) -> String {
        let Some(href) = attr(node, "href").and_then(|h| self.image(h)) else { return String::new() };
        let alt = node.attribute("alt").unwrap_or("");
        let img = format!("<img src=\"{}\" alt=\"{}\"/>", escape(&from_page(&href)), escape(alt));
        if block { format!("<div class=\"image\"{}>{img}</div>", Self::id_attr(node)) } else { img }
    }

    /// The inline content of a paragraph.
    fn inline(&mut self, node: Node) -> String {
        let mut out = String::new();
        for n in node.children() {
            if n.is_text() {
                out.push_str(&escape(n.text().unwrap_or("")));
                continue;
            }
            if !n.is_element() {
                continue;
            }
            let tag = match n.tag_name().name() {
                "strong" => "strong",
                "emphasis" => "em",
                "strikethrough" => "del",
                "sub" => "sub",
                "sup" => "sup",
                "code" => "code",
                "style" => "span",
                "image" => {
                    out.push_str(&self.picture(n, false));
                    continue;
                }
                "a" => {
                    out.push_str(&self.link(n));
                    continue;
                }
                // a paragraph inside a cell or a title, a line break…
                "p" | "v" | "subtitle" | "text-author" => {
                    if !out.is_empty() {
                        out.push_str("<br/>");
                    }
                    out.push_str(&self.inline(n));
                    continue;
                }
                "empty-line" => {
                    out.push_str("<br/>");
                    continue;
                }
                _ => "span",
            };
            out.push_str(&format!("<{tag}>{}</{tag}>", self.inline(n)));
        }
        out
    }

    fn link(&mut self, a: Node) -> String {
        let inner = self.inline(a);
        let Some(href) = attr(a, "href").map(str::trim) else { return inner };
        if href.contains("://") || href.starts_with("mailto:") {
            return format!("<a href=\"{}\">{inner}</a>", escape(href));
        }
        let target = href.rsplit('#').next().unwrap_or(href);
        if target.is_empty() {
            return inner;
        }
        if a.attribute("type") == Some("note") || self.notes.contains(target) {
            // a reference to a note: the first one is where the note leads back to
            let count = self.note_refs.len();
            let id = match self.note_refs.get(target) {
                Some(_) => format!("ref{}-{}", count + 1, anchor(target)),
                None => {
                    let id = format!("ref-{}", anchor(target));
                    self.note_refs.insert(target.to_string(), id.clone());
                    id
                }
            };
            let shown = if inner.contains("<sup>") { inner } else { format!("<sup>{inner}</sup>") };
            return format!("<a class=\"noteref\" id=\"{id}\" href=\"#{}\">{shown}</a>", anchor(target));
        }
        format!("<a href=\"#{}\">{inner}</a>", anchor(target))
    }
}

fn author(node: Node) -> Option<String> {
    let parts: Vec<String> = ["first-name", "middle-name", "last-name"].iter().filter_map(|p| child_text(node, p)).collect();
    let name = if parts.is_empty() { child_text(node, "nickname")? } else { parts.join(" ") };
    Some(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert::input::check_book;

    const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

    fn sample() -> String {
        let long = "<p>Severian walked on through the fog of the city.</p>".repeat(120);
        format!(
            r##"<?xml version="1.0" encoding="windows-1251"?>
<FictionBook xmlns="http://www.gribuser.ru/xml/fictionbook/2.0" xmlns:l="http://www.w3.org/1999/xlink">
<description><title-info><genre>sf_fantasy</genre><author><first-name>Gene</first-name><last-name>Wolfe</last-name></author>
<book-title>The Shadow &amp; the Claw</book-title><annotation><p>An epic.</p></annotation>
<coverpage><image l:href="#cover.jpg"/></coverpage><lang>en</lang><sequence name="New Sun" number="1"/></title-info>
<document-info><id>abc-123</id></document-info>
<publish-info><publisher>Tor</publisher><year>1980</year><isbn>0-671-25325-5</isbn></publish-info></description>
<body><title><p>The Shadow</p><p>by Gene Wolfe</p></title>
<epigraph><p>Ask not.</p><text-author>Someone</text-author></epigraph>
<section id="s1"><title><p>Part One</p></title>
 <section><title><p>Chapter 1</p></title>{long}<p>He said <emphasis>no</emphasis><a l:href="#n1" type="note">1</a> and <strong>yes</strong><a l:href="#n1">[1]</a>, see <a l:href="#s2">later</a> and <a l:href="http://example.org/?a=1&amp;b=2">here</a>.</p>
 <poem><title><p>Song</p></title><stanza><v>Line one</v><v>Line two</v></stanza><text-author>Bard</text-author></poem>
 <image l:href="#pic"/><p>An <image l:href="#pic"/> inline, a <strikethrough>gone</strikethrough> H<sub>2</sub>O x<sup>2</sup> <code>c</code>.</p>
 <table><tr><th>A</th><td colspan="2">B</td></tr></table><cite><p>Cited</p><text-author>Him</text-author></cite><empty-line/>
 </section>
 <section id="s2"><title><p>Chapter 2</p></title>{long}<subtitle>* * *</subtitle><p>Привет</p></section>
</section>
</body>
<body name="notes"><title><p>Notes</p></title><section id="n1"><title><p>1</p></title><p>The note.</p></section></body>
<binary id="cover.jpg" content-type="image/jpeg">{PNG}</binary>
<binary id="pic" content-type="image/png">{PNG}</binary>
</FictionBook>"##
        )
    }

    #[test]
    fn reads_an_fb2_book() {
        let text = sample();
        let (bytes, _, _) = encoding_rs::WINDOWS_1251.encode(&text);
        let book = from_bytes(&bytes).unwrap();
        check_book(&book);
        let m = &book.meta;
        assert_eq!(m.title, "The Shadow & the Claw");
        assert_eq!(m.authors, ["Gene Wolfe"]);
        assert_eq!(m.language.as_deref(), Some("en"));
        assert_eq!(m.series, Some(("New Sun".into(), 1.0)));
        assert_eq!(m.isbn.as_deref(), Some("0671253255"));
        assert_eq!(m.publisher.as_deref(), Some("Tor"));
        assert_eq!(m.tags, ["sf_fantasy"]);
        assert_eq!(m.uuid.as_deref(), Some("abc-123"));
        assert!(m.description.as_deref().unwrap().contains("An epic."));
        // the cover (a PNG, whatever its name says) and the picture of the text
        assert_eq!(book.cover.as_deref(), Some("images/cover.png"));
        assert!(book.item("images/pic.png").is_some());
        assert!(book.spine[0].ends_with("cover.xhtml"));
        let titles: Vec<&str> = book.toc.iter().map(|t| t.title.as_str()).collect();
        assert_eq!(titles, ["The Shadow by Gene Wolfe", "Part One", "Notes"]);
        let chapters: Vec<&str> = book.toc[1].children.iter().map(|t| t.title.as_str()).collect();
        assert_eq!(chapters, ["Chapter 1", "Chapter 2"]);
        let all: String = book.pages().map(|(_, p)| p).collect();
        assert!(all.contains("<a class=\"noteref\" id=\"ref-n1\" href=\"part"), "{all}");
        assert!(all.contains("<div class=\"note\" id=\"n1\"><p class=\"note-title\"><a href=\"part"));
        assert!(all.contains("<p class=\"v\">Line one</p>"));
        assert!(all.contains("<del>gone</del>") && all.contains("<sub>2</sub>") && all.contains("<th>A</th><td colspan=\"2\">B</td>"));
        assert!(all.contains("href=\"http://example.org/?a=1&amp;b=2\""));
        assert!(all.contains("Привет"));
        let text = book.plain_text();
        assert_eq!(text.matches("Severian").count(), 240);
    }

    #[test]
    fn mends_entities_and_reads_zips() {
        let fb2 = "<?xml version=\"1.0\"?><FictionBook><description><title-info><book-title>A&nbsp;B & C</book-title></title-info></description><body><section><p>Text &mdash; more</p></section></body></FictionBook>";
        let book = from_bytes(fb2.as_bytes()).unwrap();
        assert_eq!(book.meta.title, "A B & C");
        assert!(book.plain_text().contains("Text — more"));
        check_book(&book);

        let path = std::env::temp_dir().join(format!("librarian-fb2-{}.fbz", std::process::id()));
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        zip.start_file("book.fb2", zip::write::SimpleFileOptions::default()).unwrap();
        std::io::Write::write_all(&mut zip, fb2.as_bytes()).unwrap();
        zip.finish().unwrap();
        let book = read(&path).unwrap();
        assert!(book.plain_text().contains("more"));
        std::fs::remove_file(&path).unwrap();
    }
}
