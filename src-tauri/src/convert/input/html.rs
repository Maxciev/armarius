//! A book in HTML: one `.html` / `.htm` / `.xhtml` file with the pictures and style sheets it
//! links next to it, or an HTMLZ (a zip with `index.html`, `metadata.opf`, `style.css` and the
//! pictures, as calibre writes it).
//!
//! The page is made well-formed by `xhtml::to_xhtml`, the files it links are brought into the
//! book at the same places (those outside its folder under `res/`), links to anything that is
//! not there are left out, and a long page is cut into pages at its chapters: the parts of its
//! body that open with a heading, or the large `<div>`s calibre makes of each file of a book.

use super::{Block, Layout, assemble, decode, failed, finish_meta, parse_xml, unzip};
use crate::convert::book::{Book, Meta, dir_of, escape, image_type, media_type_of, percent_decode, relative, resolve};
use crate::convert::xhtml::to_xhtml;
use crate::error::AppResult;
use regex::Regex;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// Where the files of the book are read from.
enum Source {
    /// the folder of the HTML file
    Folder(PathBuf),
    /// the entries of an HTMLZ
    Zip(HashMap<String, Vec<u8>>),
}

impl Source {
    /// The file a link written in `from` (a path from the source's root) leads to: its place in
    /// the book and its bytes.
    fn locate(&self, from: &str, link: &str) -> Option<(String, Vec<u8>)> {
        match self {
            Source::Zip(entries) => {
                let (path, _) = resolve(from, link)?;
                entries.get(&path).map(|d| (path, d.clone()))
            }
            Source::Folder(dir) => {
                if let Some((path, _)) = resolve(from, link) {
                    let file = dir.join(&path);
                    return file.is_file().then(|| std::fs::read(&file).ok().map(|d| (path, d))).flatten();
                }
                // a file outside the folder, `../images/a.png`
                let link = link.split(['#', '?']).next()?;
                if link.contains("://") || link.starts_with("data:") || link.starts_with("mailto:") {
                    return None;
                }
                let file = dir.join(dir_of(from)).join(percent_decode(link));
                let name = file.file_name()?.to_string_lossy().into_owned();
                let data = std::fs::read(&file).ok()?;
                Some((format!("res/{name}"), data))
            }
        }
    }
}

static NAMED_ANCHOR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<a(\s[^>]*)>").expect("a pattern"));
static NAME_ATTR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"\sname="([^"]*)""#).expect("a pattern"));
static LINK_ATTR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"\s(src|href|xlink:href|poster)="([^"]*)""#).expect("a pattern"));
static CSS_URL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"url\(\s*(['"]?)([^'")]+)['"]?\s*\)|@import\s+(['"])([^'"]+)['"]"#).expect("a pattern"));
static STYLE_ELEMENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)(<style[^>]*>)(.*?)(</style>)").expect("a pattern"));
static TITLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?is)<title[^>]*>(.*?)</title>").expect("a pattern"));
static LANG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?is)<html[^>]*?\s(?:xml:)?lang\s*=\s*["']?([A-Za-z0-9_-]+)"#).expect("a pattern"));
static CHARSET: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)<meta[^>]+charset\s*=\s*["']?([A-Za-z0-9_-]+)"#).expect("a pattern"));
static META: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)<meta\s+name\s*=\s*["']([^"']+)["']\s+content\s*=\s*["']([^"']*)["']"#).expect("a pattern"));

const BLOCK_TAGS: [&str; 30] = [
    "p", "div", "h1", "h2", "h3", "h4", "h5", "h6", "table", "ul", "ol", "dl", "blockquote", "pre", "hr", "section", "article", "aside", "header", "footer", "nav", "figure", "address", "center",
    "main", "form", "svg", "hgroup", "details", "fieldset",
];

/// Reads an HTML file or an HTMLZ.
pub fn read(path: &Path) -> AppResult<Book> {
    let bytes = std::fs::read(path)?;
    let mut book = Book::default();
    if bytes.starts_with(b"PK") {
        let entries = unzip(path)?;
        let page = ["index.html", "index.xhtml", "index.htm"]
            .iter()
            .map(|n| n.to_string())
            .find(|n| entries.contains_key(n))
            .or_else(|| {
                let mut pages: Vec<&String> = entries.keys().filter(|k| k.to_lowercase().ends_with(".html") || k.to_lowercase().ends_with(".xhtml") || k.to_lowercase().ends_with(".htm")).collect();
                pages.sort_by_key(|k| (k.matches('/').count(), (*k).clone()));
                pages.first().map(|p| p.to_string())
            })
            .ok_or_else(|| failed("no HTML page in the HTMLZ"))?;
        let html = decode_html(&entries[&page]);
        let opf = entries.iter().find(|(k, _)| k.to_lowercase().ends_with(".opf")).map(|(k, v)| (k.clone(), String::from_utf8_lossy(v).into_owned()));
        if let Some((opf_path, opf)) = &opf {
            let (meta, cover) = read_opf(opf);
            book.meta = meta;
            if let Some(cover) = cover.and_then(|c| resolve(opf_path, &c)).map(|(p, _)| p)
                && let Some(data) = entries.get(&cover)
            {
                let media = image_type(data).map_or(media_type_of(&cover), |t| t.0);
                book.add(&cover, media, data.clone());
                book.cover = Some(cover);
            }
        }
        from_html(&mut book, &html, &page, &Source::Zip(entries));
    } else {
        let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "index.html".into());
        let html = decode_html(&bytes);
        from_html(&mut book, &html, &name, &Source::Folder(dir));
    }
    finish_meta(&mut book, path);
    Ok(book)
}

/// HTML text from its bytes: a byte-order mark, else the `<meta charset>`, else UTF-8 or the
/// likely code page.
fn decode_html(bytes: &[u8]) -> String {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]).into_owned();
    let declared = CHARSET.captures(&head).map(|c| c[1].to_string()).or_else(|| {
        let xml = head.strip_prefix("<?xml")?;
        let start = xml.find("encoding=")? + 10;
        Some(xml[start..].split(['"', '\'']).next()?.to_string())
    });
    decode(bytes, declared.as_deref())
}

/// The details an OPF package gives, and the href of its cover picture.
fn read_opf(opf: &str) -> (Meta, Option<String>) {
    let mut meta = Meta::default();
    let text = crate::convert::book::strip_doctype(opf);
    let Ok(doc) = parse_xml(&text) else { return (meta, None) };
    let Some(metadata) = doc.descendants().find(|n| n.tag_name().name() == "metadata") else { return (meta, None) };
    let texts =
        |name: &str| -> Vec<String> { metadata.descendants().filter(|n| n.tag_name().name() == name).filter_map(|n| n.text()).map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect() };
    let named = |name: &str| metadata.descendants().find(|n| n.tag_name().name() == "meta" && n.attribute("name") == Some(name)).and_then(|n| n.attribute("content")).map(str::to_string);
    meta.title = texts("title").into_iter().next().unwrap_or_default();
    meta.authors = metadata
        .descendants()
        .filter(|n| n.tag_name().name() == "creator" && n.attributes().find(|a| a.name() == "role").is_none_or(|a| a.value() == "aut"))
        .filter_map(|n| n.text().map(|t| t.trim().to_string()))
        .filter(|t| !t.is_empty())
        .collect();
    meta.language = texts("language").into_iter().next();
    meta.publisher = texts("publisher").into_iter().next();
    meta.published = texts("date").into_iter().next();
    meta.description = texts("description").into_iter().next();
    meta.tags = texts("subject");
    for id in metadata.descendants().filter(|n| n.tag_name().name() == "identifier") {
        let value = id.text().unwrap_or("").trim();
        let scheme = id.attributes().find(|a| a.name() == "scheme").map(|a| a.value().to_lowercase()).unwrap_or_default();
        match scheme.as_str() {
            "isbn" => meta.isbn = Some(value.chars().filter(|c| c.is_ascii_alphanumeric()).collect()),
            "uuid" if meta.uuid.is_none() => meta.uuid = Some(value.trim_start_matches("urn:uuid:").to_string()),
            _ => {}
        }
    }
    if let Some(series) = named("calibre:series") {
        meta.series = Some((series, named("calibre:series_index").and_then(|i| i.parse().ok()).unwrap_or(1.0)));
    }
    let cover = named("cover")
        .and_then(|id| doc.descendants().find(|n| n.tag_name().name() == "item" && n.attribute("id") == Some(id.as_str())).and_then(|n| n.attribute("href")).map(str::to_string))
        .or_else(|| doc.descendants().find(|n| n.tag_name().name() == "reference" && n.attribute("type") == Some("cover")).and_then(|n| n.attribute("href")).map(str::to_string));
    (meta, cover)
}

struct Gather<'s> {
    source: &'s Source,
    page: String,
    /// path in the source → href in the book
    added: HashMap<String, Option<String>>,
}

impl Gather<'_> {
    /// The href in the book of the file `link` (written in `from`) leads to, added with what it
    /// needs itself; None if it is not there.
    fn bring(&mut self, book: &mut Book, from: &str, link: &str) -> Option<String> {
        let key = resolve(from, link).map(|(p, _)| p).unwrap_or_else(|| format!("{from}|{link}"));
        if let Some(done) = self.added.get(&key) {
            return done.clone();
        }
        self.added.insert(key.clone(), None);
        let (href, data) = self.source.locate(from, link)?;
        let lower = href.to_lowercase();
        if lower.ends_with(".html") || lower.ends_with(".htm") || lower.ends_with(".xhtml") {
            // another page: only this one is read
            return None;
        }
        let href = if book.item(&href).is_some() {
            href
        } else {
            let (media, data) = if lower.ends_with(".css") {
                ("text/css", self.css(book, &href, &String::from_utf8_lossy(&data)).into_bytes())
            } else {
                (image_type(&data).map_or(media_type_of(&href), |t| t.0), data)
            };
            book.add(&href, media, data)
        };
        self.added.insert(key, Some(href.clone()));
        Some(href)
    }

    /// A style sheet whose `url()`s and `@import`s lead to files brought into the book.
    fn css(&mut self, book: &mut Book, href: &str, css: &str) -> String {
        CSS_URL
            .replace_all(css, |c: &regex::Captures| {
                let (link, import) = match (c.get(2), c.get(4)) {
                    (Some(l), _) => (l.as_str().trim(), false),
                    (_, Some(l)) => (l.as_str().trim(), true),
                    _ => return c[0].to_string(),
                };
                if link.starts_with("data:") || link.contains("://") || link.starts_with('#') {
                    return c[0].to_string();
                }
                match self.bring(book, href, link) {
                    Some(found) if import => format!("@import '{}'", relative(href, &found)),
                    Some(found) => format!("url('{}')", relative(href, &found)),
                    None => "url('')".to_string(),
                }
            })
            .into_owned()
    }
}

fn from_html(book: &mut Book, html: &str, page: &str, source: &Source) {
    let title = TITLE.captures(html).map(|c| html_escape::decode_html_entities(c[1].trim()).split_whitespace().collect::<Vec<_>>().join(" ")).unwrap_or_default();
    let lang = LANG.captures(html).map(|c| c[1].trim().to_string());
    if book.meta.title.is_empty() {
        book.meta.title = title.clone();
    }
    if book.meta.language.is_none() {
        book.meta.language = lang.clone();
    }
    if book.meta.authors.is_empty() || book.meta.description.is_none() {
        for c in META.captures_iter(&html[..html.find("</head>").unwrap_or(html.len().min(20000))]) {
            match c[1].to_lowercase().as_str() {
                "author" | "dc.creator" if book.meta.authors.is_empty() => book.meta.authors.push(html_escape::decode_html_entities(&c[2]).trim().to_string()),
                "description" | "dc.description" if book.meta.description.is_none() => book.meta.description = Some(html_escape::decode_html_entities(&c[2]).trim().to_string()),
                _ => {}
            }
        }
    }
    let xhtml = to_xhtml(html, &title, lang.as_deref());
    // old pages mark their anchors `<a name="…">`; links in a book reach ids
    let xhtml = NAMED_ANCHOR
        .replace_all(&xhtml, |c: &regex::Captures| {
            let attrs = &c[1];
            match NAME_ATTR.captures(attrs) {
                Some(name) if !attrs.contains(" id=\"") => format!("<a id=\"{}\"{attrs}>", &name[1]),
                _ => c[0].to_string(),
            }
        })
        .into_owned();
    let mut gather = Gather { source, page: page.to_string(), added: HashMap::new() };
    // the links to files: to their place in the book, or left out when there is nothing there
    let xhtml = LINK_ATTR
        .replace_all(&xhtml, |c: &regex::Captures| {
            let raw = html_escape::decode_html_entities(&c[2]).into_owned();
            let link = raw.trim();
            if link.starts_with('#') || link.is_empty() || link.contains("://") || link.starts_with("mailto:") || link.starts_with("data:") {
                return c[0].to_string();
            }
            // a link to a place of this same page
            if let Some((path, fragment)) = resolve(&gather.page, link)
                && path == gather.page
            {
                return fragment.map(|f| format!(" {}=\"#{}\"", &c[1], escape(&f))).unwrap_or_default();
            }
            let page = gather.page.clone();
            match gather.bring(book, &page, link) {
                Some(href) => format!(" {}=\"{}\"", &c[1], escape(&relative(&page, &href))),
                None => String::new(),
            }
        })
        .into_owned();
    let xhtml = STYLE_ELEMENT
        .replace_all(&xhtml, |c: &regex::Captures| {
            let css = html_escape::decode_html_entities(&c[2]).into_owned();
            let page = gather.page.clone();
            format!("{}{}{}", &c[1], escape(&gather.css(book, &page, &css)), &c[3])
        })
        .into_owned();
    let (blocks, layout_head, wrap) = split(&xhtml);
    let dir = dir_of(page).to_string();
    let layout = Layout { dir: &dir, css: None, head: layout_head, wrap, toc: Vec::new() };
    assemble(book, blocks, &layout);
}

/// The page's head (its style sheets), and its body cut into blocks: the body is entered as
/// long as it holds a single element (calibre wraps everything in `<div>`s), whose tags then
/// wrap every page.
fn split(xhtml: &str) -> (Vec<Block>, String, (String, String)) {
    let Ok(doc) = roxmltree::Document::parse(xhtml) else {
        // to_xhtml always writes XML; should it not, the page is kept whole
        let body = xhtml.find("<body").and_then(|s| xhtml[s..].find('>').map(|e| s + e + 1)).zip(xhtml.rfind("</body>")).map(|(s, e)| &xhtml[s..e]).unwrap_or("");
        return (vec![Block::Html(body.to_string())], String::new(), (String::new(), String::new()));
    };
    let mut head = String::new();
    if let Some(h) = doc.descendants().find(|n| n.tag_name().name() == "head") {
        for child in h.children().filter(|n| matches!(n.tag_name().name(), "style" | "link")) {
            head.push_str(&xhtml[child.range()]);
            head.push('\n');
        }
    }
    let Some(body) = doc.descendants().find(|n| n.tag_name().name() == "body") else { return (Vec::new(), head, (String::new(), String::new())) };
    let mut open = String::new();
    let mut close = String::new();
    // the body's own class and style are kept on a <div> around each page
    let body_attrs: String = body.attributes().filter(|a| matches!(a.name(), "class" | "style" | "dir")).map(|a| format!(" {}=\"{}\"", a.name(), escape(a.value()))).collect();
    if !body_attrs.is_empty() {
        open.push_str(&format!("<div{body_attrs}>"));
        close.insert_str(0, "</div>");
    }
    let mut container = body;
    loop {
        let elements: Vec<_> = container.children().filter(|n| n.is_element()).collect();
        let loose_text = container.children().any(|n| n.is_text() && n.text().is_some_and(|t| !t.trim().is_empty()));
        if elements.len() != 1 || loose_text || !matches!(elements[0].tag_name().name(), "div" | "section" | "article" | "main") {
            break;
        }
        let inner = elements[0];
        let range = inner.range();
        let tag_end = xhtml[range.start..].find('>').map(|e| range.start + e + 1).unwrap_or(range.end);
        if xhtml[range.start..tag_end].ends_with("/>") {
            break;
        }
        open.push_str(&xhtml[range.start..tag_end].replace(" xmlns=\"http://www.w3.org/1999/xhtml\"", ""));
        close.insert_str(0, &format!("</{}>", inner.tag_name().name()));
        container = inner;
    }

    let mut blocks = Vec::new();
    let mut inline = String::new();
    for child in container.children() {
        let piece = &xhtml[child.range()];
        let is_block = child.is_element() && BLOCK_TAGS.contains(&child.tag_name().name());
        if !is_block {
            if child.is_element() || child.is_text() {
                inline.push_str(piece);
            }
            continue;
        }
        if !inline.trim().is_empty() {
            blocks.push(Block::Html(std::mem::take(&mut inline)));
        }
        inline.clear();
        // a large division is a file of the book calibre joined, or a chapter
        let name = child.tag_name().name();
        if matches!(name, "div" | "section" | "article") && piece.len() > 4000 {
            blocks.push(Block::Break);
        }
        blocks.push(Block::Html(piece.to_string()));
    }
    if !inline.trim().is_empty() {
        blocks.push(Block::Html(inline));
    }
    (blocks, head, (open, close))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert::input::check_book;

    const PNG: [u8; 8] = *b"\x89PNG\r\n\x1a\n";

    #[test]
    fn reads_a_page_with_its_files() {
        let dir = std::env::temp_dir().join(format!("armarius-html-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("book/img")).unwrap();
        std::fs::write(dir.join("book/img/a b.jpg"), PNG).unwrap();
        std::fs::write(dir.join("up.png"), PNG).unwrap();
        std::fs::write(dir.join("book/style.css"), "body { background: url('img/a b.jpg') }").unwrap();
        let long = "<p>Some text of the chapter, long enough.</p>".repeat(60);
        let html = format!(
            "<html lang=fr><head><title>Le Livre &amp; co</title><meta name=\"author\" content=\"Jean Dupont\"><link rel=stylesheet href=style.css><style>p {{ background: url(../up.png) }}</style></head><body class=main><div class=wrap>\
             <h1 id=top>Chapitre 1</h1>{long}<p>Voir <a href=\"#c2\">plus loin</a>, <a href=\"other.html\">ailleurs</a> et <a href=\"livre.html#top\">en haut</a>.<img src=\"img/a%20b.jpg\"><img src=\"../up.png\"><img src=\"missing.png\"></p>\
             <div><h1 id=c2>Chapitre 2</h1>{long}<p><a name=far>Far</a> <a href=\"#far\">here</a></p></div>Loose <b>text</b></div></body></html>"
        );
        std::fs::write(dir.join("book/livre.html"), html.as_bytes()).unwrap();
        let book = read(&dir.join("book/livre.html")).unwrap();
        check_book(&book);
        assert_eq!(book.meta.title, "Le Livre & co");
        assert_eq!(book.meta.authors, ["Jean Dupont"]);
        assert_eq!(book.meta.language.as_deref(), Some("fr"));
        assert_eq!(book.spine.len(), 2, "{:?}", book.spine);
        assert_eq!(book.toc.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["Chapitre 1", "Chapitre 2"]);
        assert!(book.item("img/a b.jpg").is_some() && book.item("res/up.png").is_some() && book.item("style.css").is_some());
        let first = String::from_utf8(book.item(&book.spine[0]).unwrap().data.clone()).unwrap();
        assert!(first.contains("<div class=\"main\"><div class=\"wrap\">"), "{first}");
        assert!(first.contains("href=\"part0002.xhtml#c2\"") && first.contains("<a href=\"#top\">en haut</a>") && first.contains("<a>ailleurs</a>"), "{first}");
        assert!(first.contains("url('res/up.png')"));
        let second = String::from_utf8(book.item(&book.spine[1]).unwrap().data.clone()).unwrap();
        assert!(second.contains("<a id=\"far\" name=\"far\">Far</a> <a href=\"#far\">here</a>"), "{second}");
        assert!(book.plain_text().contains("Loose") && book.plain_text().contains("text"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reads_an_htmlz() {
        let path = std::env::temp_dir().join(format!("armarius-htmlz-{}.htmlz", std::process::id()));
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        for (name, data) in [
            ("index.html", b"<html><head><link href=\"style.css\" rel=\"stylesheet\" type=\"text/css\" /><title>x</title></head><body><p>Hello <img src=\"images/1.jpg\"/></p></body></html>".to_vec()),
            ("style.css", b"p { margin: 0 }".to_vec()),
            ("images/1.jpg", PNG.to_vec()),
            ("cover.jpg", vec![0xFF, 0xD8, 0xFF, 0xE0]),
            ("metadata.opf", br#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:opf="http://www.idpf.org/2007/opf"><dc:title>Real Title</dc:title><dc:creator opf:role="aut">A. Writer</dc:creator><dc:language>en</dc:language><meta name="calibre:series" content="S"/><meta name="calibre:series_index" content="2"/></metadata><guide><reference type="cover" href="cover.jpg"/></guide></package>"#.to_vec()),
        ] {
            zip.start_file(name, options).unwrap();
            std::io::Write::write_all(&mut zip, &data).unwrap();
        }
        zip.finish().unwrap();
        let book = read(&path).unwrap();
        check_book(&book);
        assert_eq!(book.meta.title, "Real Title");
        assert_eq!(book.meta.authors, ["A. Writer"]);
        assert_eq!(book.meta.series, Some(("S".into(), 2.0)));
        assert_eq!(book.cover.as_deref(), Some("cover.jpg"));
        assert_eq!(book.spine[0], "cover.xhtml");
        assert_eq!(book.item("images/1.jpg").unwrap().media_type, "image/png");
        std::fs::remove_file(&path).unwrap();
    }
}
