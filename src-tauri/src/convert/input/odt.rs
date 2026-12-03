//! OpenDocument text (`.odt`, as LibreOffice and Word write it): a zip with the text in
//! `content.xml`, the named styles in `styles.xml`, the details in `meta.xml` and the pictures
//! (`Pictures/`, `media/`).
//!
//! `text:h` are headings (their outline level), `text:p` paragraphs; spans keep the bold,
//! italic, underline, strike-through, raised and lowered text and small capitals their styles
//! give (automatic styles followed to the named ones they derive from). A paragraph style that
//! breaks the page starts a new page; lists, tables, pictures, links and bookmarks are kept, and
//! each note is reached from its number and leads back.

use super::{BASE_CSS, Block, EMPTY, Layout, anchor, assemble, base64, failed, finish_meta, from_page, join, parse_xml, text_of, unwrap_paragraph, unzip};
use crate::convert::book::{Book, escape, image_type, resolve};
use crate::error::AppResult;
use roxmltree::Node;
use std::collections::HashMap;
use std::path::Path;

const CSS: &str = "span.smallcaps { font-variant: small-caps; }
div.note p { margin: 0.2em 0; }
";

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Props {
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    sup: bool,
    sub: bool,
    small_caps: bool,
    hidden: bool,
}

#[derive(Clone, Debug, Default)]
struct Style {
    parent: Option<String>,
    // what the style itself says
    bold: Option<bool>,
    italic: Option<bool>,
    underline: Option<bool>,
    strike: Option<bool>,
    position: Option<i8>,
    small_caps: Option<bool>,
    hidden: Option<bool>,
    align: Option<String>,
    break_before: Option<bool>,
    break_after: Option<bool>,
    outline: Option<u8>,
}

/// The named styles (styles.xml) and the automatic ones (content.xml), and the list styles:
/// name → whether each level is numbered.
#[derive(Default)]
struct Styles {
    named: HashMap<String, Style>,
    automatic: HashMap<String, Style>,
    lists: HashMap<String, HashMap<u8, bool>>,
    language: Option<String>,
}

fn attr<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
    node.attributes().find(|a| a.name() == name).map(|a| a.value())
}

fn child<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    node.children().find(|n| n.tag_name().name() == name)
}

fn read_style(s: Node) -> Style {
    let mut style = Style { parent: attr(s, "parent-style-name").map(str::to_string), outline: attr(s, "default-outline-level").and_then(|l| l.parse().ok()), ..Style::default() };
    if let Some(t) = child(s, "text-properties") {
        style.bold = attr(t, "font-weight").map(|w| w == "bold" || w.parse::<u32>().is_ok_and(|n| n >= 600));
        style.italic = attr(t, "font-style").map(|v| v == "italic" || v == "oblique");
        style.underline = attr(t, "text-underline-style").map(|v| v != "none");
        style.strike = attr(t, "text-line-through-style").map(|v| v != "none");
        style.small_caps = attr(t, "font-variant").map(|v| v == "small-caps");
        style.hidden = attr(t, "display").map(|v| v == "none");
        style.position = attr(t, "text-position").map(|p| {
            let first = p.split_whitespace().next().unwrap_or("0");
            match first {
                "super" => 1,
                "sub" => -1,
                n => n
                    .trim_end_matches('%')
                    .parse::<f32>()
                    .map(|v| {
                        if v > 0.0 {
                            1
                        } else if v < 0.0 {
                            -1
                        } else {
                            0
                        }
                    })
                    .unwrap_or(0),
            }
        });
    }
    if let Some(p) = child(s, "paragraph-properties") {
        style.align = attr(p, "text-align").map(str::to_string);
        style.break_before = attr(p, "break-before").map(|b| b == "page");
        style.break_after = attr(p, "break-after").map(|b| b == "page");
    }
    if attr(s, "master-page-name").is_some_and(|m| !m.is_empty()) && style.break_before.is_none() {
        style.break_before = Some(true);
    }
    style
}

impl Styles {
    fn add(&mut self, root: Node, automatic: bool) {
        for group in root.children().filter(|n| matches!(n.tag_name().name(), "styles" | "automatic-styles")) {
            let into_automatic = automatic || group.tag_name().name() == "automatic-styles";
            for s in group.children().filter(|n| n.is_element()) {
                let Some(name) = attr(s, "name") else { continue };
                match s.tag_name().name() {
                    "style" => {
                        let style = read_style(s);
                        if into_automatic {
                            self.automatic.insert(name.to_string(), style)
                        } else {
                            self.named.insert(name.to_string(), style)
                        };
                    }
                    "list-style" => {
                        let levels = s
                            .children()
                            .filter_map(|l| {
                                let level = attr(l, "level")?.parse().ok()?;
                                match l.tag_name().name() {
                                    "list-level-style-number" => Some((level, true)),
                                    "list-level-style-bullet" | "list-level-style-image" => Some((level, false)),
                                    _ => None,
                                }
                            })
                            .collect();
                        self.lists.insert(name.to_string(), levels);
                    }
                    _ => {}
                }
            }
            if self.language.is_none()
                && let Some(t) = group.children().find(|n| n.tag_name().name() == "default-style" && attr(*n, "family") == Some("paragraph")).and_then(|d| child(d, "text-properties"))
            {
                let lang = attr(t, "language").filter(|l| *l != "none");
                let country = attr(t, "country").filter(|c| *c != "none");
                self.language = lang.map(|l| country.map_or(l.to_string(), |c| format!("{l}-{c}")));
            }
        }
    }

    /// A style and those it derives from, nearest first.
    fn chain(&self, name: &str) -> Vec<&Style> {
        let mut out = Vec::new();
        let mut at = Some(name.to_string());
        let mut first = true;
        while let Some(n) = at.take() {
            if out.len() > 20 {
                break;
            }
            // an automatic style derives from a named one of the same name space
            let found = if first { self.automatic.get(&n).or_else(|| self.named.get(&n)) } else { self.named.get(&n).or_else(|| self.automatic.get(&n)) };
            first = false;
            let Some(s) = found else { break };
            at = s.parent.clone();
            out.push(s);
        }
        out
    }

    fn props(&self, name: Option<&str>, under: Props) -> Props {
        let Some(name) = name else { return under };
        let chain = self.chain(name);
        let pick = |f: fn(&Style) -> Option<bool>, default: bool| chain.iter().find_map(|s| f(s)).unwrap_or(default);
        let position = chain.iter().find_map(|s| s.position);
        Props {
            bold: pick(|s| s.bold, under.bold),
            italic: pick(|s| s.italic, under.italic),
            underline: pick(|s| s.underline, under.underline),
            strike: pick(|s| s.strike, under.strike),
            small_caps: pick(|s| s.small_caps, under.small_caps),
            hidden: pick(|s| s.hidden, under.hidden),
            sup: position.map_or(under.sup, |p| p > 0),
            sub: position.map_or(under.sub, |p| p < 0),
        }
    }

    fn paragraph(&self, name: Option<&str>) -> (Option<String>, bool, bool, Option<u8>) {
        let chain = name.map(|n| self.chain(n)).unwrap_or_default();
        (
            chain.iter().find_map(|s| s.align.clone()),
            chain.iter().find_map(|s| s.break_before).unwrap_or(false),
            chain.iter().find_map(|s| s.break_after).unwrap_or(false),
            chain.iter().find_map(|s| s.outline),
        )
    }
}

/// The tags that show `props` where `active` is already shown.
fn tags(props: Props, active: Props) -> (String, String) {
    let mut open = String::new();
    let mut close = String::new();
    for (on, was, tag, end) in [
        (props.bold, active.bold, "b", "b"),
        (props.italic, active.italic, "i", "i"),
        (props.underline, active.underline, "u", "u"),
        (props.strike, active.strike, "s", "s"),
        (props.sup, active.sup, "sup", "sup"),
        (props.sub, active.sub, "sub", "sub"),
        (props.small_caps, active.small_caps, "span class=\"smallcaps\"", "span"),
    ] {
        if on && !was {
            open.push_str(&format!("<{tag}>"));
            close.insert_str(0, &format!("</{end}>"));
        }
    }
    (open, close)
}

struct Reader<'d> {
    entries: &'d HashMap<String, Vec<u8>>,
    styles: Styles,
    book: &'d mut Book,
    images: HashMap<String, Option<String>>,
    /// notes met, in order: (anchor, number shown, its body's XHTML)
    notes: Vec<(String, String, String)>,
    deferred: Vec<Block>,
}

/// Reads an OpenDocument text.
pub fn read(path: &Path) -> AppResult<Book> {
    let entries = unzip(path)?;
    let mut book = Book::default();
    from_entries(&mut book, &entries)?;
    finish_meta(&mut book, path);
    Ok(book)
}

fn text_entry(entries: &HashMap<String, Vec<u8>>, path: &str) -> Option<String> {
    entries.get(path).map(|d| String::from_utf8_lossy(d).trim_start_matches('\u{feff}').to_string())
}

fn from_entries(book: &mut Book, entries: &HashMap<String, Vec<u8>>) -> AppResult<()> {
    let content = text_entry(entries, "content.xml").ok_or_else(|| failed("no content.xml: not an OpenDocument file"))?;
    let doc = parse_xml(&content).map_err(|e| failed(format!("content.xml: {e}")))?;
    let mut styles = Styles::default();
    if let Some(xml) = text_entry(entries, "styles.xml")
        && let Ok(sdoc) = parse_xml(&xml)
    {
        styles.add(sdoc.root_element(), false);
    }
    styles.add(doc.root_element(), true);
    details(book, entries, styles.language.clone());
    let text = doc.descendants().find(|n| n.tag_name().name() == "text" && n.parent().is_some_and(|p| p.tag_name().name() == "body")).ok_or_else(|| failed("content.xml has no text"))?;
    let mut reader = Reader { entries, styles, book, images: HashMap::new(), notes: Vec::new(), deferred: Vec::new() };
    let mut blocks = reader.content(text);
    if !reader.notes.is_empty() {
        let html: String = reader.notes.iter().map(|(id, _, body)| format!("<div class=\"note\" id=\"{id}\">{body}</div>\n")).collect();
        blocks.push(Block::Break);
        blocks.push(Block::Html(html));
    }
    let css = format!("{BASE_CSS}{CSS}");
    assemble(book, blocks, &Layout { css: Some(&css), ..Layout::default() });
    Ok(())
}

fn details(book: &mut Book, entries: &HashMap<String, Vec<u8>>, language: Option<String>) {
    let meta = &mut book.meta;
    meta.language = language;
    let Some(xml) = text_entry(entries, "meta.xml") else { return };
    let Ok(doc) = parse_xml(&xml) else { return };
    let get = |name: &str| doc.descendants().find(|n| n.tag_name().name() == name).and_then(|n| n.text()).map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
    meta.title = get("title").unwrap_or_default();
    // dc:creator is whoever saved the file last; the author is the one who made it
    if let Some(author) = get("initial-creator").or_else(|| get("creator")) {
        meta.authors = author.split([';', '&']).map(|a| a.trim().to_string()).filter(|a| !a.is_empty()).collect();
    }
    if let Some(lang) = get("language") {
        meta.language = Some(lang);
    }
    meta.description = get("description");
    meta.tags = doc.descendants().filter(|n| n.tag_name().name() == "keyword").filter_map(|n| n.text()).map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect();
    if let Some(subject) = get("subject") {
        meta.tags.insert(0, subject);
    }
}

impl Reader<'_> {
    fn content(&mut self, container: Node) -> Vec<Block> {
        let mut blocks = Vec::new();
        self.content_into(container, &mut blocks);
        blocks
    }

    fn content_into(&mut self, container: Node, blocks: &mut Vec<Block>) {
        for node in container.children().filter(|n| n.is_element()) {
            match node.tag_name().name() {
                "p" | "h" => {
                    for b in self.paragraph(node) {
                        if matches!((&b, blocks.last()), (Block::Html(h), Some(Block::Html(last))) if h == EMPTY && last == EMPTY) {
                            continue;
                        }
                        blocks.push(b);
                    }
                    blocks.append(&mut self.deferred);
                }
                "list" => {
                    // a list holding headings (numbered chapters) is read as its paragraphs
                    if node.descendants().any(|n| n.tag_name().name() == "h") {
                        self.flatten_list(node, blocks);
                    } else {
                        let style = attr(node, "style-name").map(str::to_string);
                        let html = self.list(node, style.as_deref(), 1);
                        blocks.push(Block::Html(html));
                        blocks.append(&mut self.deferred);
                    }
                }
                "table" => {
                    let html = self.table(node);
                    blocks.push(Block::Html(html));
                }
                "section" | "index-body" | "table-of-content" | "alphabetical-index" | "illustration-index" | "user-index" | "bibliography" | "object-index" | "table-index" | "deletion" => {
                    if node.tag_name().name() != "deletion" {
                        self.content_into(node, blocks);
                    }
                }
                "index-title" => self.content_into(node, blocks),
                "frame" => {
                    let html = self.frame(node);
                    if !html.is_empty() {
                        blocks.push(Block::Html(format!("<div class=\"image\">{html}</div>")));
                    }
                    blocks.append(&mut self.deferred);
                }
                _ => {}
            }
        }
    }

    fn flatten_list(&mut self, list: Node, blocks: &mut Vec<Block>) {
        for item in list.children().filter(|n| matches!(n.tag_name().name(), "list-item" | "list-header")) {
            for n in item.children().filter(|n| n.is_element()) {
                match n.tag_name().name() {
                    "list" => self.flatten_list(n, blocks),
                    "p" | "h" => {
                        blocks.extend(self.paragraph(n));
                        blocks.append(&mut self.deferred);
                    }
                    _ => {
                        let mut inner = Vec::new();
                        self.content_into(item, &mut inner);
                        blocks.extend(inner);
                        break;
                    }
                }
            }
        }
    }

    fn list(&mut self, list: Node, style: Option<&str>, level: u8) -> String {
        let style = attr(list, "style-name").or(style).map(str::to_string);
        let ordered = style.as_deref().and_then(|s| self.styles.lists.get(s)).and_then(|l| l.get(&level).copied()).unwrap_or(false);
        let tag = if ordered { "ol" } else { "ul" };
        let mut html = format!("<{tag}>");
        for item in list.children().filter(|n| matches!(n.tag_name().name(), "list-item" | "list-header")) {
            let mut parts = Vec::new();
            for n in item.children().filter(|n| n.is_element()) {
                match n.tag_name().name() {
                    "list" => parts.push(self.list(n, style.as_deref(), level + 1)),
                    "p" | "h" => parts.push(join(self.paragraph(n))),
                    _ => parts.push(join(self.content(item))),
                }
            }
            // a single paragraph is the item's own text, its inner list after it
            let inner = match parts.split_first() {
                Some((one, rest)) if !rest.iter().any(|r| r.starts_with("<p")) => format!("{}{}", unwrap_paragraph(one.clone()), rest.concat()),
                _ => parts.concat(),
            };
            html.push_str(&format!("<li>{inner}</li>"));
        }
        html.push_str(&format!("</{tag}>"));
        html
    }

    /// A paragraph or a heading, and a page break before or after it when its style says so.
    fn paragraph(&mut self, p: Node) -> Vec<Block> {
        let style = attr(p, "style-name");
        let (align, before, after, outline) = self.styles.paragraph(style);
        let base = self.styles.props(style, Props::default());
        let (open, close) = tags(base, Props::default());
        let inner = self.inline(p, base);
        let mut blocks = Vec::new();
        if before {
            blocks.push(Block::Break);
        }
        let shown = !text_of(&inner).is_empty() || inner.contains("<img");
        let class = match align.as_deref() {
            Some("center") => " class=\"center\"",
            Some("end" | "right") => " class=\"right\"",
            Some("justify") => " class=\"justify\"",
            _ => "",
        };
        let level = if p.tag_name().name() == "h" { Some(attr(p, "outline-level").and_then(|l| l.parse().ok()).unwrap_or(1u8)) } else { outline.filter(|o| *o >= 1) };
        let id = p.children().find(|n| matches!(n.tag_name().name(), "bookmark" | "bookmark-start")).and_then(|b| attr(b, "name")).map(anchor);
        match level {
            Some(level) if shown => blocks.push(Block::Heading { level: level.clamp(1, 6), html: format!("{open}{inner}{close}"), id }),
            _ if shown || inner.contains(" id=\"") => blocks.push(Block::Html(format!("<p{class}>{open}{inner}{close}</p>"))),
            _ => blocks.push(Block::Html(EMPTY.to_string())),
        }
        if after {
            blocks.push(Block::Break);
        }
        blocks
    }

    fn inline(&mut self, node: Node, active: Props) -> String {
        let mut out = String::new();
        for n in node.children() {
            if n.is_text() {
                if !active.hidden {
                    out.push_str(&escape(&n.text().unwrap_or("").replace(['\n', '\r'], " ")));
                }
                continue;
            }
            if !n.is_element() {
                continue;
            }
            match n.tag_name().name() {
                "span" => {
                    let props = self.styles.props(attr(n, "style-name"), active);
                    let (open, close) = tags(props, active);
                    let inner = self.inline(n, props);
                    out.push_str(&format!("{open}{inner}{close}"));
                }
                "a" => {
                    let inner = self.inline(n, active);
                    match attr(n, "href").map(str::trim) {
                        Some(h) if h.starts_with('#') => out.push_str(&format!("<a href=\"#{}\">{inner}</a>", anchor(&h[1..]))),
                        Some(h) if h.contains("://") || h.starts_with("mailto:") => out.push_str(&format!("<a href=\"{}\">{inner}</a>", escape(h))),
                        _ => out.push_str(&inner),
                    }
                }
                "s" if !active.hidden => {
                    let count = attr(n, "c").and_then(|c| c.parse().ok()).unwrap_or(1usize).min(100);
                    out.push_str(&" ".repeat(count));
                }
                "tab" if !active.hidden => out.push('\t'),
                "line-break" => out.push_str("<br/>"),
                "bookmark" | "bookmark-start" => {
                    if let Some(name) = attr(n, "name") {
                        out.push_str(&format!("<span id=\"{}\"></span>", anchor(name)));
                    }
                }
                "note" => out.push_str(&self.note(n)),
                "frame" => out.push_str(&self.frame(n)),
                // a link around a picture, a field showing text (a date, a number, a title…)
                "sequence" | "date" | "time" | "page-number" | "chapter" | "title" | "subject" | "author-name" | "initial-creator" | "file-name" | "ruby" | "ruby-base" | "bookmark-ref"
                | "reference-ref" | "sequence-ref" | "note-ref" | "meta" | "text-input" | "variable-get" | "user-field-get" | "page-count" | "word-count" | "hidden-text"
                    if n.tag_name().name() != "hidden-text" =>
                {
                    out.push_str(&self.inline(n, active));
                }
                _ => {}
            }
        }
        out
    }

    fn note(&mut self, note: Node) -> String {
        let raw = attr(note, "id").map(str::to_string).unwrap_or_else(|| format!("note{}", self.notes.len() + 1));
        let id = anchor(&raw);
        let citation = child(note, "note-citation")
            .map(|c| c.descendants().filter(|t| t.is_text()).filter_map(|t| t.text()).collect::<String>())
            .filter(|c| !c.trim().is_empty())
            .unwrap_or_else(|| (self.notes.len() + 1).to_string());
        let body = child(note, "note-body").map(|b| join(self.content(b))).unwrap_or_default();
        let back = format!("<a href=\"#ref-{id}\">{}</a> ", escape(citation.trim()));
        // the number leading back opens the note's first paragraph
        let body = match body.find("<p").and_then(|s| body[s..].find('>').map(|e| s + e + 1)) {
            Some(at) if body.starts_with("<p") => format!("{}{back}{}", &body[..at], &body[at..]),
            _ => format!("<p>{back}</p>{body}"),
        };
        self.notes.push((id.clone(), citation.clone(), body));
        format!("<a class=\"noteref\" id=\"ref-{id}\" href=\"#{id}\"><sup>{}</sup></a>", escape(citation.trim()))
    }

    /// A frame: its picture, and its text box put after the paragraph.
    fn frame(&mut self, frame: Node) -> String {
        let mut out = String::new();
        let alt = child(frame, "title").or_else(|| child(frame, "desc")).and_then(|t| t.text()).unwrap_or("").to_string();
        for n in frame.children().filter(|n| n.is_element()) {
            match n.tag_name().name() {
                "image" => {
                    let href = match attr(n, "href") {
                        Some(h) => self.image(h),
                        None => child(n, "binary-data").and_then(|b| b.text()).map(base64).filter(|d| image_type(d).is_some()).map(|d| super::add_image(self.book, "image", d)),
                    };
                    if let Some(href) = href {
                        out.push_str(&format!("<img src=\"{}\" alt=\"{}\"/>", escape(&from_page(&href)), escape(&alt)));
                        // a frame holds the same picture in several kinds; the first that shows is enough
                        break;
                    }
                }
                "text-box" => {
                    let mut found = self.content(n);
                    self.deferred.append(&mut found);
                }
                _ => {}
            }
        }
        out
    }

    fn image(&mut self, link: &str) -> Option<String> {
        let (path, _) = resolve("content.xml", link)?;
        if let Some(done) = self.images.get(&path) {
            return done.clone();
        }
        let data = self.entries.get(&path)?.clone();
        let href = image_type(&data).filter(|(m, _)| *m != "image/bmp").map(|_| super::add_image(self.book, &path, data));
        self.images.insert(path, href.clone());
        href
    }

    fn table(&mut self, table: Node) -> String {
        fn rows<'a, 'i>(node: Node<'a, 'i>, out: &mut Vec<Node<'a, 'i>>) {
            for n in node.children().filter(|n| n.is_element()) {
                match n.tag_name().name() {
                    "table-row" => out.push(n),
                    "table-header-rows" | "table-rows" | "table-row-group" => rows(n, out),
                    _ => {}
                }
            }
        }
        let mut all = Vec::new();
        rows(table, &mut all);
        let mut html = String::from("<table>");
        for row in all {
            html.push_str("<tr>");
            for cell in row.children().filter(|n| n.tag_name().name() == "table-cell") {
                let mut attrs = String::new();
                for (name, html_name) in [("number-columns-spanned", "colspan"), ("number-rows-spanned", "rowspan")] {
                    if let Some(n) = attr(cell, name).filter(|n| *n != "1" && n.chars().all(|c| c.is_ascii_digit())) {
                        attrs.push_str(&format!(" {html_name}=\"{n}\""));
                    }
                }
                let inner = unwrap_paragraph(join(self.content(cell)));
                html.push_str(&format!("<td{attrs}>{inner}</td>"));
            }
            html.push_str("</tr>");
        }
        html.push_str("</table>");
        html
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert::input::check_book;

    const NS: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:meta="urn:oasis:names:tc:opendocument:xmlns:meta:1.0""#;

    #[test]
    fn reads_an_opendocument_text() {
        let long: String = (0..60).map(|_| "<text:p text:style-name=\"Standard\">A paragraph of plain words, and more words.</text:p>").collect();
        let content = format!(
            r##"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content {NS}><office:automatic-styles>
<style:style style:name="T1" style:family="text"><style:text-properties fo:font-weight="bold"/></style:style>
<style:style style:name="T2" style:family="text"><style:text-properties fo:font-style="italic" style:text-position="super 58%"/></style:style>
<style:style style:name="P1" style:family="paragraph" style:parent-style-name="Standard"><style:paragraph-properties fo:text-align="center" fo:break-before="page"/></style:style>
<style:style style:name="P2" style:family="paragraph" style:parent-style-name="Quote"/>
<text:list-style style:name="L1"><text:list-level-style-number text:level="1"/><text:list-level-style-bullet text:level="2"/></text:list-style>
</office:automatic-styles><office:body><office:text>
<text:h text:outline-level="1"><text:bookmark text:name="one"/>Chapter One</text:h>
<text:p>Some <text:span text:style-name="T1">bold <text:span text:style-name="T2">raised</text:span></text:span> text<text:s text:c="2"/>here<text:tab/>and a note<text:note text:id="ftn1" text:note-class="footnote"><text:note-citation>1</text:note-citation><text:note-body><text:p>The note text.</text:p></text:note-body></text:note>.</text:p>
<text:p>A <text:a xlink:href="http://example.org/">site</text:a>, <text:a xlink:href="#two">chapter two</text:a> and a picture <draw:frame><draw:image xlink:href="Pictures/a.jpg"/><svg:title xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0">Alt</svg:title></draw:frame>.</text:p>
<text:list text:style-name="L1"><text:list-item><text:p>First</text:p><text:list><text:list-item><text:p>Inner</text:p></text:list-item></text:list></text:list-item><text:list-item><text:p>Second</text:p></text:list-item></text:list>
<table:table><table:table-row><table:table-cell table:number-columns-spanned="2"><text:p>Wide</text:p></table:table-cell><table:covered-table-cell/></table:table-row><table:table-row><table:table-cell><text:p>A</text:p></table:table-cell><table:table-cell><text:p>B</text:p></table:table-cell></table:table-row></table:table>
{long}
<text:p text:style-name="P1">Centred after a page break</text:p>
<text:h text:outline-level="1"><text:bookmark-start text:name="two"/>Chapter Two<text:bookmark-end text:name="two"/></text:h>
{long}<text:p text:style-name="P2">Quoted</text:p>
</office:text></office:body></office:document-content>"##
        );
        let styles = format!(
            r#"<office:document-styles {NS}><office:styles><style:default-style style:family="paragraph"><style:text-properties fo:language="fr" fo:country="FR"/></style:default-style><style:style style:name="Standard" style:family="paragraph"/><style:style style:name="Quote" style:family="paragraph"><style:text-properties fo:font-style="italic"/></style:style></office:styles></office:document-styles>"#
        );
        let meta = format!(
            r#"<office:document-meta {NS}><office:meta><dc:title>Un Livre</dc:title><meta:initial-creator>Paul Auteur</meta:initial-creator><meta:keyword>roman</meta:keyword></office:meta></office:document-meta>"#
        );
        let mut entries: HashMap<String, Vec<u8>> = HashMap::new();
        entries.insert("content.xml".into(), content.into_bytes());
        entries.insert("styles.xml".into(), styles.into_bytes());
        entries.insert("meta.xml".into(), meta.into_bytes());
        entries.insert("Pictures/a.jpg".into(), vec![0xFF, 0xD8, 0xFF, 0xE0, 1, 2]);
        let mut book = Book::default();
        from_entries(&mut book, &entries).unwrap();
        check_book(&book);
        assert_eq!(book.meta.title, "Un Livre");
        assert_eq!(book.meta.authors, ["Paul Auteur"]);
        assert_eq!(book.meta.language.as_deref(), Some("fr-FR"));
        assert_eq!(book.meta.tags, ["roman"]);
        assert_eq!(book.toc.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["Chapter One", "Chapter Two"]);
        let all: String = book.pages().map(|(_, p)| p).collect();
        assert!(all.contains("Some <b>bold <i><sup>raised</sup></i></b> text  here\tand a note<a class=\"noteref\" id=\"ref-ftn1\" href=\"part"), "{all}");
        assert!(all.contains("<div class=\"note\" id=\"ftn1\"><p><a href=\"part0001.xhtml#ref-ftn1\">1</a> The note text.</p></div>"), "{all}");
        assert!(all.contains("<a href=\"http://example.org/\">site</a>"));
        assert!(all.contains("<img src=\"../images/a.jpg\" alt=\"Alt\"/>"));
        assert!(all.contains("<ol><li>First<ul><li>Inner</li></ul></li><li>Second</li></ol>"), "{all}");
        assert!(all.contains("<td colspan=\"2\">Wide</td></tr><tr><td>A</td><td>B</td>"));
        assert!(all.contains("<p class=\"center\">Centred after a page break</p>"));
        assert!(all.contains("<p><i>Quoted</i></p>"));
        assert_eq!(book.spine.len(), 3, "{:?}", book.spine);
    }
}
