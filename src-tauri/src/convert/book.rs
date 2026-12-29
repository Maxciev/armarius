//! A book in memory, between the format it is read from and the one it is written in.
//!
//! Every reader of Armarius's converter (EPUB, MOBI/AZW3, FB2, DOCX…) makes a `Book`; every
//! writer (EPUB, AZW3) takes one. A book is what an EPUB holds: its details, its files (pages in
//! XHTML, style sheets, pictures, fonts), the order of its pages and its table of contents. A
//! file's `href` is its path inside the book, `/`-separated and not percent-encoded, relative to
//! the book's root (where the package file is written); links between pages are relative to the
//! page, as in an EPUB, so the layout of the files is kept as it is read.

use crate::error::{AppError, AppResult};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::Write;
use std::path::Path;

pub const XHTML: &str = "application/xhtml+xml";
pub const NCX: &str = "application/x-dtbncx+xml";

/// What a book says about itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Meta {
    pub title: String,
    pub authors: Vec<String>,
    /// BCP 47 ("en", "fr-FR"); "und" when not known.
    pub language: Option<String>,
    pub publisher: Option<String>,
    /// ISO 8601, or a year.
    pub published: Option<String>,
    pub isbn: Option<String>,
    /// HTML or plain text.
    pub description: Option<String>,
    /// A series, and the book's number in it when the file gives one.
    pub series: Option<(String, Option<f64>)>,
    pub tags: Vec<String>,
    /// A unique identifier of this book (a UUID, or what the file had).
    pub uuid: Option<String>,
}

/// One file of the book.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub href: String,
    pub media_type: String,
    pub data: Vec<u8>,
}

/// An entry of the table of contents: `href` is a page's href, with `#fragment` if any.
#[derive(Clone, Debug, PartialEq)]
pub struct Toc {
    pub title: String,
    pub href: String,
    pub children: Vec<Toc>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Book {
    pub meta: Meta,
    pub items: Vec<Item>,
    /// Hrefs of the pages, in reading order.
    pub spine: Vec<String>,
    pub toc: Vec<Toc>,
    /// Href of the cover picture.
    pub cover: Option<String>,
}

fn failed(e: impl std::fmt::Display) -> AppError {
    AppError::new("convertFailed", e)
}

/// The media type a file's name says it has.
pub fn media_type_of(href: &str) -> &'static str {
    let lower = href.to_lowercase();
    let ext = lower.rsplit('.').next().unwrap_or("");
    match ext {
        "xhtml" | "html" | "htm" | "xml" => XHTML,
        "css" => "text/css",
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ncx" => NCX,
        "js" => "application/javascript",
        "mp3" => "audio/mpeg",
        "mp4" => "video/mp4",
        _ => "application/octet-stream",
    }
}

/// The type of a picture, from its first bytes.
pub fn image_type(data: &[u8]) -> Option<(&'static str, &'static str)> {
    if data.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(("image/jpeg", "jpg"))
    } else if data.starts_with(b"\x89PNG") {
        Some(("image/png", "png"))
    } else if data.starts_with(b"GIF8") {
        Some(("image/gif", "gif"))
    } else if data.starts_with(b"BM") {
        Some(("image/bmp", "bmp"))
    } else if data.len() > 12 && &data[..4] == b"RIFF" && &data[8..12] == b"WEBP" {
        Some(("image/webp", "webp"))
    } else {
        let head = String::from_utf8_lossy(&data[..data.len().min(256)]);
        head.contains("<svg").then_some(("image/svg+xml", "svg"))
    }
}

/// `a/b/../c.html` → `a/c.html`; None if it leaves the root.
pub fn normalize(path: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            p => parts.push(p),
        }
    }
    Some(parts.join("/"))
}

/// The folder of an href, with its `/` ("" at the root).
pub fn dir_of(href: &str) -> &str {
    href.rfind('/').map_or("", |i| &href[..=i])
}

/// A link written in `from` (an href), resolved to an href of the book, fragment kept apart.
/// None for links outside the book (`http:`, `mailto:`…).
pub fn resolve(from: &str, link: &str) -> Option<(String, Option<String>)> {
    let link = link.trim();
    if link.is_empty() || link.contains("://") || link.starts_with("mailto:") || link.starts_with("data:") || link.starts_with("javascript:") {
        return None;
    }
    let (path, fragment) = match link.split_once('#') {
        Some((p, f)) => (p, Some(f.to_string())),
        None => (link, None),
    };
    if path.is_empty() {
        return Some((from.to_string(), fragment));
    }
    let path = percent_decode(path);
    let joined = if let Some(rooted) = path.strip_prefix('/') { rooted.to_string() } else { format!("{}{}", dir_of(from), path) };
    Some((normalize(&joined)?, fragment))
}

/// The link to write in page `from` to reach href `to`.
pub fn relative(from: &str, to: &str) -> String {
    let from_dir: Vec<&str> = dir_of(from).split('/').filter(|p| !p.is_empty()).collect();
    let to_parts: Vec<&str> = to.split('/').collect();
    let common = from_dir.iter().zip(&to_parts).take_while(|(a, b)| a == b).count();
    let mut out: Vec<String> = vec!["..".to_string(); from_dir.len() - common];
    out.extend(to_parts[common..].iter().map(|p| p.to_string()));
    percent_encode(&out.join("/"))
}

pub fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && s.is_char_boundary(i + 3)
            && let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16)
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Encodes what a path in a link cannot hold as it is (spaces, `%`, `#`, `?`, quotes, non-ASCII
/// is left as it is: EPUB readers take IRIs).
pub fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            ' ' => out.push_str("%20"),
            '%' => out.push_str("%25"),
            '#' => out.push_str("%23"),
            '?' => out.push_str("%3F"),
            '"' => out.push_str("%22"),
            '<' => out.push_str("%3C"),
            '>' => out.push_str("%3E"),
            c => out.push(c),
        }
    }
    out
}

/// Text made safe for XML content and attribute values.
pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            // characters XML 1.0 does not allow
            c if (c as u32) < 0x20 && !matches!(c, '\t' | '\n' | '\r') => {}
            '\u{FFFE}' | '\u{FFFF}' => {}
            c => out.push(c),
        }
    }
    out
}

impl Book {
    pub fn item(&self, href: &str) -> Option<&Item> {
        self.items.iter().find(|i| i.href == href)
    }

    pub fn item_mut(&mut self, href: &str) -> Option<&mut Item> {
        self.items.iter_mut().find(|i| i.href == href)
    }

    /// A free href like `wanted` (`name-2.ext`… when taken).
    pub fn free_href(&self, wanted: &str) -> String {
        let taken: HashSet<String> = self.items.iter().map(|i| i.href.to_lowercase()).collect();
        if !taken.contains(&wanted.to_lowercase()) {
            return wanted.to_string();
        }
        let (stem, ext) = match wanted.rfind('.') {
            Some(i) if i > wanted.rfind('/').map_or(0, |s| s + 1) => (&wanted[..i], &wanted[i..]),
            _ => (wanted, ""),
        };
        (2..).map(|n| format!("{stem}-{n}{ext}")).find(|c| !taken.contains(&c.to_lowercase())).expect("a free name")
    }

    /// Adds a file under a free href like `wanted` and returns its href.
    pub fn add(&mut self, wanted: &str, media_type: &str, data: Vec<u8>) -> String {
        let href = self.free_href(wanted);
        self.items.push(Item { href: href.clone(), media_type: media_type.to_string(), data });
        href
    }

    /// The pages, in reading order, as text.
    pub fn pages(&self) -> impl Iterator<Item = (&str, String)> {
        self.spine.iter().filter_map(|href| self.item(href).map(|i| (href.as_str(), String::from_utf8_lossy(&i.data).into_owned())))
    }

    /// The text of the book without tags, for checks (words compared before and after).
    pub fn plain_text(&self) -> String {
        let tags = regex::Regex::new(r"(?s)<head.*?</head>|<script.*?</script>|<style.*?</style>|<[^>]*>").expect("a pattern");
        self.pages().map(|(_, page)| html_escape::decode_html_entities(&tags.replace_all(&page, " ")).into_owned()).collect::<Vec<_>>().join("\n")
    }

    // ------------------------------------------------------------ EPUB in

    /// Reads an EPUB (2 or 3) or a KEPUB.
    pub fn read_epub(path: &Path) -> AppResult<Book> {
        let mut zip = zip::ZipArchive::new(File::open(path)?).map_err(failed)?;
        let mut unpacking = super::bounds::Unpacking::of(&mut zip, |_| true)?;
        let mut entries: HashMap<String, Vec<u8>> = HashMap::new();
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i).map_err(failed)?;
            if entry.is_dir() {
                continue;
            }
            let name = entry.name().map_err(failed)?.replace('\\', "/");
            let data = unpacking.read(&mut entry)?;
            entries.insert(name, data);
        }
        let container = entries.get("META-INF/container.xml").ok_or_else(|| failed("no META-INF/container.xml"))?;
        let container = String::from_utf8_lossy(container).into_owned();
        let container = strip_doctype(&container).into_owned();
        let doc = roxmltree::Document::parse(&container).map_err(failed)?;
        let opf_path = doc.descendants().find(|n| n.has_tag_name("rootfile")).and_then(|n| n.attribute("full-path")).ok_or_else(|| failed("no package"))?.to_string();
        let opf = entries.get(&opf_path).ok_or_else(|| failed(format!("{opf_path} is missing")))?;
        let opf = String::from_utf8_lossy(opf).into_owned();
        let opf = strip_doctype(&opf).into_owned();
        let doc = roxmltree::Document::parse(&opf).map_err(failed)?;
        let opf_dir = dir_of(&opf_path).to_string();

        // the manifest, as zip paths
        struct Entry {
            id: String,
            path: String,
            media_type: String,
            properties: String,
        }
        let manifest: Vec<Entry> = doc
            .descendants()
            .filter(|n| n.has_tag_name("item"))
            .filter_map(|n| {
                let href = n.attribute("href")?;
                let path = normalize(&format!("{opf_dir}{}", percent_decode(href)))?;
                Some(Entry {
                    id: n.attribute("id").unwrap_or("").to_string(),
                    media_type: n.attribute("media-type").map(str::to_string).unwrap_or_else(|| media_type_of(&path).to_string()),
                    properties: n.attribute("properties").unwrap_or("").to_string(),
                    path,
                })
            })
            .collect();
        // the book's root: the package's folder, unless a file lies outside it
        let root = if manifest.iter().all(|e| e.path.starts_with(&opf_dir)) { opf_dir.clone() } else { String::new() };
        let href_of = |path: &str| path[root.len()..].to_string();
        let by_id: HashMap<&str, &Entry> = manifest.iter().map(|e| (e.id.as_str(), e)).collect();

        let mut book = Book::default();
        let mut toc_path: Option<String> = None;
        let mut nav_path: Option<String> = None;
        for e in &manifest {
            if e.media_type == NCX {
                toc_path = Some(e.path.clone());
                continue;
            }
            if e.properties.split_whitespace().any(|p| p == "nav") {
                nav_path = Some(e.path.clone());
            }
            let Some(data) = entries.get(&e.path) else { continue };
            book.items.push(Item { href: href_of(&e.path), media_type: e.media_type.clone(), data: data.clone() });
            if e.properties.split_whitespace().any(|p| p == "cover-image") {
                book.cover = Some(href_of(&e.path));
            }
        }
        if let Some(spine) = doc.descendants().find(|n| n.has_tag_name("spine")) {
            if let Some(ncx) = spine.attribute("toc").and_then(|id| by_id.get(id)) {
                toc_path = Some(ncx.path.clone());
            }
            for itemref in spine.children().filter(|n| n.has_tag_name("itemref")) {
                if let Some(e) = itemref.attribute("idref").and_then(|id| by_id.get(id))
                    && entries.contains_key(&e.path)
                {
                    book.spine.push(href_of(&e.path));
                }
            }
        }

        // details
        let metadata = doc.descendants().find(|n| n.has_tag_name("metadata"));
        let text_of = |name: &str| metadata.and_then(|m| m.descendants().find(|n| n.tag_name().name() == name)).and_then(|n| n.text()).map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
        let meta_named =
            |name: &str| metadata.and_then(|m| m.descendants().find(|n| n.has_tag_name("meta") && n.attribute("name") == Some(name))).and_then(|n| n.attribute("content")).map(str::to_string);
        if let Some(m) = metadata {
            book.meta.title = text_of("title").unwrap_or_default();
            book.meta.authors = m
                .descendants()
                .filter(|n| n.tag_name().name() == "creator")
                .filter(|n| n.attributes().find(|a| a.name() == "role").is_none_or(|a| a.value() == "aut"))
                .filter_map(|n| n.text().map(|t| t.trim().to_string()))
                .filter(|t| !t.is_empty())
                .collect();
            book.meta.language = text_of("language");
            book.meta.publisher = text_of("publisher");
            book.meta.published = text_of("date");
            book.meta.description = text_of("description");
            book.meta.tags = m.descendants().filter(|n| n.tag_name().name() == "subject").filter_map(|n| n.text().map(|t| t.trim().to_string())).filter(|t| !t.is_empty()).collect();
            for id in m.descendants().filter(|n| n.tag_name().name() == "identifier") {
                let value = id.text().unwrap_or("").trim();
                let scheme = id.attributes().find(|a| a.name() == "scheme").map(|a| a.value().to_lowercase()).unwrap_or_default();
                let lower = value.to_lowercase();
                let bare = lower.trim_start_matches("urn:").trim_start_matches("isbn:");
                let digits: String = bare.chars().filter(|c| c.is_ascii_digit() || *c == 'x').collect::<String>().to_uppercase();
                let looks_isbn = matches!(digits.len(), 10 | 13) && digits.len() + 4 >= bare.len();
                if scheme == "isbn" || lower.starts_with("urn:isbn:") || lower.starts_with("isbn:") || (scheme.is_empty() && looks_isbn) {
                    if looks_isbn {
                        book.meta.isbn.get_or_insert(digits);
                    }
                } else if book.meta.uuid.is_none() && !value.is_empty() {
                    book.meta.uuid = Some(value.trim_start_matches("urn:uuid:").to_string());
                }
            }
            if let Some(series) = meta_named("calibre:series") {
                let index = meta_named("calibre:series_index").and_then(|i| i.parse().ok());
                book.meta.series = Some((series, index));
            }
            if book.cover.is_none() {
                book.cover = meta_named("cover").and_then(|id| by_id.get(id.as_str()).map(|e| href_of(&e.path))).filter(|h| book.item(h).is_some_and(|i| i.media_type.starts_with("image/")));
            }
        }

        // the table of contents: the EPUB 3 nav, else the NCX
        let nav = nav_path.and_then(|p| entries.get(&p).map(|d| (p, String::from_utf8_lossy(d).into_owned())));
        if let Some((path, text)) = nav {
            book.toc = read_nav(&text, &path, &root);
        }
        if book.toc.is_empty()
            && let Some((path, text)) = toc_path.and_then(|p| entries.get(&p).map(|d| (p, String::from_utf8_lossy(d).into_owned())))
        {
            book.toc = read_ncx(&text, &path, &root);
        }
        Ok(book)
    }

    // ------------------------------------------------------------ EPUB out

    /// Writes the book as an EPUB 2 with an NCX, which every reader opens; KEPUB is made from it
    /// (`kepub.rs`).
    pub fn write_epub(&self, path: &Path) -> AppResult<()> {
        const ROOT: &str = "OEBPS/";
        let mut zip = zip::ZipWriter::new(File::create(path)?);
        let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        let deflated = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        zip.start_file("mimetype", stored).map_err(failed)?;
        zip.write_all(b"application/epub+zip")?;
        zip.start_file("META-INF/container.xml", deflated).map_err(failed)?;
        zip.write_all(
            format!(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="{ROOT}content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>
"#
            )
            .as_bytes(),
        )?;

        let ids: HashMap<&str, String> = self.items.iter().enumerate().map(|(n, i)| (i.href.as_str(), format!("id{}", n + 1))).collect();
        let uuid = self.meta.uuid.clone().unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let ncx_href = self.free_href("toc.ncx");
        let mut opf = String::new();
        opf.push_str(&format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<package xmlns=\"http://www.idpf.org/2007/opf\" version=\"2.0\" unique-identifier=\"uuid_id\">\n  <metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:opf=\"http://www.idpf.org/2007/opf\">\n    <dc:title>{}</dc:title>\n",
            escape(if self.meta.title.is_empty() { "Unknown" } else { &self.meta.title })
        ));
        for author in &self.meta.authors {
            opf.push_str(&format!("    <dc:creator opf:role=\"aut\">{}</dc:creator>\n", escape(author)));
        }
        opf.push_str(&format!("    <dc:language>{}</dc:language>\n", escape(self.meta.language.as_deref().unwrap_or("und"))));
        opf.push_str(&format!("    <dc:identifier id=\"uuid_id\" opf:scheme=\"uuid\">urn:uuid:{}</dc:identifier>\n", escape(&uuid)));
        if let Some(isbn) = &self.meta.isbn {
            opf.push_str(&format!("    <dc:identifier opf:scheme=\"ISBN\">{}</dc:identifier>\n", escape(isbn)));
        }
        for (tag, value) in [("publisher", &self.meta.publisher), ("date", &self.meta.published), ("description", &self.meta.description)] {
            if let Some(v) = value.as_ref().filter(|v| !v.trim().is_empty()) {
                opf.push_str(&format!("    <dc:{tag}>{}</dc:{tag}>\n", escape(v)));
            }
        }
        for tag in &self.meta.tags {
            opf.push_str(&format!("    <dc:subject>{}</dc:subject>\n", escape(tag)));
        }
        if let Some((series, index)) = &self.meta.series {
            opf.push_str(&format!("    <meta name=\"calibre:series\" content=\"{}\"/>\n", escape(series)));
            if let Some(index) = index {
                opf.push_str(&format!("    <meta name=\"calibre:series_index\" content=\"{index}\"/>\n"));
            }
        }
        if let Some(cover) = self.cover.as_deref().and_then(|c| ids.get(c)) {
            opf.push_str(&format!("    <meta name=\"cover\" content=\"{cover}\"/>\n"));
        }
        opf.push_str("  </metadata>\n  <manifest>\n");
        for item in &self.items {
            opf.push_str(&format!("    <item id=\"{}\" href=\"{}\" media-type=\"{}\"/>\n", ids[item.href.as_str()], escape(&percent_encode(&item.href)), escape(&item.media_type)));
        }
        opf.push_str(&format!("    <item id=\"ncx\" href=\"{}\" media-type=\"{NCX}\"/>\n  </manifest>\n  <spine toc=\"ncx\">\n", escape(&percent_encode(&ncx_href))));
        for href in &self.spine {
            if let Some(id) = ids.get(href.as_str()) {
                opf.push_str(&format!("    <itemref idref=\"{id}\"/>\n"));
            }
        }
        opf.push_str("  </spine>\n");
        if let Some(cover) = &self.cover {
            // the page that shows the cover, if there is one first in the spine
            if let Some(first) = self.spine.first().filter(|p| self.item(p).is_some_and(|i| String::from_utf8_lossy(&i.data).contains(&cover.rsplit('/').next().unwrap_or(cover).to_string()))) {
                opf.push_str(&format!("  <guide>\n    <reference type=\"cover\" title=\"Cover\" href=\"{}\"/>\n  </guide>\n", escape(&percent_encode(first))));
            }
        }
        opf.push_str("</package>\n");
        zip.start_file(format!("{ROOT}content.opf"), deflated).map_err(failed)?;
        zip.write_all(opf.as_bytes())?;

        zip.start_file(format!("{ROOT}{ncx_href}"), deflated).map_err(failed)?;
        zip.write_all(self.ncx(&uuid, &ncx_href).as_bytes())?;

        for item in &self.items {
            // pictures and fonts are compressed already
            let options = if item.media_type.starts_with("image/") && item.media_type != "image/svg+xml" { stored } else { deflated };
            zip.start_file(format!("{ROOT}{}", item.href), options).map_err(failed)?;
            zip.write_all(&item.data)?;
        }
        zip.finish().map_err(failed)?;
        Ok(())
    }

    /// The table of contents, or one entry per page when the book has none.
    pub fn toc_or_pages(&self) -> Vec<Toc> {
        if !self.toc.is_empty() {
            return self.toc.clone();
        }
        // each page named by its first heading, else by its own title when that is not the
        // book's, else by its number
        let heading = regex::Regex::new(r"(?is)<h[1-3][^>]*>(.*?)</h[1-3]>").expect("a pattern");
        let title = regex::Regex::new(r"(?is)<title[^>]*>(.*?)</title>").expect("a pattern");
        let tags = regex::Regex::new(r"<[^>]*>").expect("a pattern");
        let clean = |raw: &str| html_escape::decode_html_entities(&tags.replace_all(raw, " ")).split_whitespace().collect::<Vec<_>>().join(" ");
        let book_title = self.meta.title.trim().to_lowercase();
        self.pages()
            .enumerate()
            .map(|(n, (href, page))| {
                let named = heading
                    .captures(&page)
                    .map(|c| clean(&c[1]))
                    .filter(|t| !t.is_empty())
                    .or_else(|| title.captures(&page).map(|c| clean(&c[1])).filter(|t| !t.is_empty() && !t.eq_ignore_ascii_case("unknown") && t.to_lowercase() != book_title));
                Toc { title: named.unwrap_or_else(|| format!("{}", n + 1)), href: href.to_string(), children: Vec::new() }
            })
            .collect()
    }

    fn ncx(&self, uuid: &str, ncx_href: &str) -> String {
        fn points(out: &mut String, entries: &[Toc], order: &mut usize, depth: usize, ncx_href: &str) {
            for entry in entries {
                *order += 1;
                let indent = "  ".repeat(depth + 2);
                let (path, fragment) = entry.href.split_once('#').map_or((entry.href.as_str(), None), |(p, f)| (p, Some(f)));
                let mut src = relative(ncx_href, path);
                if let Some(f) = fragment {
                    src.push('#');
                    src.push_str(f);
                }
                out.push_str(&format!(
                    "{indent}<navPoint id=\"np{order}\" playOrder=\"{order}\">\n{indent}  <navLabel><text>{}</text></navLabel>\n{indent}  <content src=\"{}\"/>\n",
                    escape(&entry.title),
                    escape(&src)
                ));
                points(out, &entry.children, order, depth + 1, ncx_href);
                out.push_str(&format!("{indent}</navPoint>\n"));
            }
        }
        fn depth(entries: &[Toc]) -> usize {
            entries.iter().map(|e| 1 + depth(&e.children)).max().unwrap_or(1)
        }
        let toc = self.toc_or_pages();
        let mut out = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ncx xmlns=\"http://www.daisy.org/z3986/2005/ncx/\" version=\"2005-1\">\n  <head>\n    <meta name=\"dtb:uid\" content=\"urn:uuid:{}\"/>\n    <meta name=\"dtb:depth\" content=\"{}\"/>\n    <meta name=\"dtb:totalPageCount\" content=\"0\"/>\n    <meta name=\"dtb:maxPageNumber\" content=\"0\"/>\n  </head>\n  <docTitle><text>{}</text></docTitle>\n  <navMap>\n",
            escape(uuid),
            depth(&toc),
            escape(&self.meta.title)
        );
        let mut order = 0;
        points(&mut out, &toc, &mut order, 0, ncx_href);
        out.push_str("  </navMap>\n</ncx>\n");
        out
    }

    /// Puts the card's details over what the file said (as calibre's `--title`… did).
    pub fn apply(&mut self, details: &Meta, cover: Option<Vec<u8>>) {
        let d = details.clone();
        if !d.title.trim().is_empty() {
            self.meta.title = d.title;
        }
        if !d.authors.is_empty() {
            self.meta.authors = d.authors;
        }
        for (mine, theirs) in [
            (&mut self.meta.language, d.language),
            (&mut self.meta.publisher, d.publisher),
            (&mut self.meta.published, d.published),
            (&mut self.meta.isbn, d.isbn),
            (&mut self.meta.description, d.description),
            (&mut self.meta.uuid, d.uuid),
        ] {
            if let Some(v) = theirs.filter(|v| !v.trim().is_empty()) {
                *mine = Some(v);
            }
        }
        if d.series.is_some() {
            self.meta.series = d.series;
        }
        if !d.tags.is_empty() {
            self.meta.tags = d.tags;
        }
        if let Some(data) = cover {
            let (media, ext) = image_type(&data).unwrap_or(("image/jpeg", "jpg"));
            match self.cover.clone() {
                Some(href) if self.item(&href).is_some() => {
                    let item = self.item_mut(&href).expect("the cover");
                    item.data = data;
                    item.media_type = media.to_string();
                }
                _ => {
                    let href = self.add(&format!("cover.{ext}"), media, data);
                    self.cover = Some(href);
                }
            }
        }
    }
}

/// roxmltree refuses DTDs with entities; EPUB files sometimes carry an XHTML or NCX doctype.
pub fn strip_doctype(text: &str) -> std::borrow::Cow<'_, str> {
    let text = text.trim_start_matches('\u{feff}');
    match (text.find("<!DOCTYPE"), text.find("<!doctype")) {
        (Some(start), _) | (None, Some(start)) => {
            let rest = &text[start..];
            // a doctype with an internal subset ends at "]>"
            let end = match (rest.find('['), rest.find('>')) {
                (Some(b), Some(g)) if b < g => rest.find("]>").map(|e| e + 2),
                (_, g) => g.map(|g| g + 1),
            };
            match end {
                Some(end) => std::borrow::Cow::Owned(format!("{}{}", &text[..start], &rest[end..])),
                None => std::borrow::Cow::Borrowed(text),
            }
        }
        _ => std::borrow::Cow::Borrowed(text),
    }
}

pub(crate) fn read_ncx(text: &str, path: &str, root: &str) -> Vec<Toc> {
    fn points(node: roxmltree::Node, path: &str, root: &str) -> Vec<Toc> {
        node.children()
            .filter(|n| n.tag_name().name() == "navPoint")
            .filter_map(|p| {
                let title = p.descendants().find(|n| n.tag_name().name() == "text").and_then(|n| n.text()).unwrap_or("").trim().to_string();
                let src = p.children().find(|n| n.tag_name().name() == "content")?.attribute("src")?;
                let (target, fragment) = resolve(path, src)?;
                let href = target.strip_prefix(root)?.to_string();
                Some(Toc { title, href: fragment.map_or(href.clone(), |f| format!("{href}#{f}")), children: points(p, path, root) })
            })
            .collect()
    }
    let text = strip_doctype(text);
    let Ok(doc) = roxmltree::Document::parse(&text) else { return Vec::new() };
    doc.descendants().find(|n| n.tag_name().name() == "navMap").map(|m| points(m, path, root)).unwrap_or_default()
}

pub(crate) fn read_nav(text: &str, path: &str, root: &str) -> Vec<Toc> {
    fn list(ol: roxmltree::Node, path: &str, root: &str) -> Vec<Toc> {
        ol.children()
            .filter(|n| n.tag_name().name() == "li")
            .filter_map(|li| {
                let a = li.children().find(|n| n.tag_name().name() == "a" || n.tag_name().name() == "span")?;
                let title = a.descendants().filter(|n| n.is_text()).filter_map(|n| n.text()).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
                let children = li.children().find(|n| n.tag_name().name() == "ol").map(|o| list(o, path, root)).unwrap_or_default();
                let href = a.attribute("href").and_then(|h| resolve(path, h)).and_then(|(t, f)| t.strip_prefix(root).map(|h| f.map_or(h.to_string(), |f| format!("{h}#{f}"))));
                match href {
                    Some(href) => Some(Toc { title, href, children }),
                    // a heading without a link: its first child's place
                    None => children.first().map(|first| Toc { title, href: first.href.clone(), children: children.clone() }),
                }
            })
            .collect()
    }
    let text = strip_doctype(text);
    let Ok(doc) = roxmltree::Document::parse(&text) else { return Vec::new() };
    let nav = doc.descendants().find(|n| n.tag_name().name() == "nav" && n.attributes().any(|a| a.name() == "type" && a.value().split_whitespace().any(|v| v == "toc")));
    nav.and_then(|n| n.descendants().find(|c| c.tag_name().name() == "ol")).map(|ol| list(ol, path, root)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_links_inside_the_book() {
        assert_eq!(resolve("text/ch1.xhtml", "../images/a%20b.png"), Some(("images/a b.png".into(), None)));
        assert_eq!(resolve("text/ch1.xhtml", "ch2.xhtml#x"), Some(("text/ch2.xhtml".into(), Some("x".into()))));
        assert_eq!(resolve("text/ch1.xhtml", "#top"), Some(("text/ch1.xhtml".into(), Some("top".into()))));
        assert_eq!(resolve("ch1.xhtml", "../../x.png"), None);
        assert_eq!(resolve("ch1.xhtml", "https://example.org"), None);
        assert_eq!(relative("text/ch1.xhtml", "images/a b.png"), "../images/a%20b.png");
        assert_eq!(relative("toc.ncx", "text/ch1.xhtml"), "text/ch1.xhtml");
        assert_eq!(relative("text/a.xhtml", "text/b.xhtml"), "b.xhtml");
    }

    #[test]
    fn a_name_of_the_contents_partly_in_italics_is_read_once() {
        let nav = r#"<html xmlns:epub="http://www.idpf.org/2007/ops"><body><nav epub:type="toc"><ol><li><a href="a.xhtml">The <i>Lamp</i> again</a></li></ol></nav></body></html>"#;
        assert_eq!(read_nav(nav, "nav.xhtml", "")[0].title, "The Lamp again");
    }

    #[test]
    fn writes_an_epub_and_reads_it_back() {
        let mut book = Book {
            meta: Meta {
                title: "Mort & co".into(),
                authors: vec!["Terry Pratchett".into()],
                language: Some("en".into()),
                isbn: Some("9780552131063".into()),
                series: Some(("Discworld".into(), Some(4.0))),
                tags: vec!["Fantasy".into()],
                ..Meta::default()
            },
            ..Book::default()
        };
        let page =
            r#"<?xml version="1.0" encoding="utf-8"?><html xmlns="http://www.w3.org/1999/xhtml"><head><title>One</title></head><body><p>Death <img src="../images/a b.png" alt=""/></p></body></html>"#;
        book.add("text/one.xhtml", XHTML, page.as_bytes().to_vec());
        book.add("images/a b.png", "image/png", b"\x89PNGfake".to_vec());
        book.spine.push("text/one.xhtml".into());
        book.cover = Some("images/a b.png".into());
        book.toc = vec![Toc { title: "Chapter One".into(), href: "text/one.xhtml#c1".into(), children: vec![Toc { title: "Part".into(), href: "text/one.xhtml".into(), children: vec![] }] }];
        let path = std::env::temp_dir().join(format!("armarius-book-{}.epub", std::process::id()));
        book.write_epub(&path).unwrap();
        let back = Book::read_epub(&path).unwrap();
        assert_eq!(back.meta.title, "Mort & co");
        assert_eq!(back.meta.authors, ["Terry Pratchett"]);
        assert_eq!(back.meta.isbn.as_deref(), Some("9780552131063"));
        assert_eq!(back.meta.series, Some(("Discworld".into(), Some(4.0))));
        assert_eq!(back.spine, ["text/one.xhtml"]);
        assert_eq!(back.cover.as_deref(), Some("images/a b.png"));
        assert_eq!(back.toc, book.toc);
        assert_eq!(back.item("text/one.xhtml").unwrap().data, page.as_bytes());
        assert!(back.plain_text().contains("Death"));
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn reads_doctypes_roxmltree_refuses() {
        let ncx = "<?xml version=\"1.0\"?><!DOCTYPE ncx PUBLIC \"-//NISO//DTD ncx 2005-1//EN\" \"http://www.daisy.org/z3986/2005/ncx-2005-1.dtd\"><ncx><navMap><navPoint><navLabel><text>A</text></navLabel><content src=\"a.html\"/></navPoint></navMap></ncx>";
        assert_eq!(read_ncx(ncx, "OEBPS/toc.ncx", "OEBPS/").len(), 1);
    }
}
