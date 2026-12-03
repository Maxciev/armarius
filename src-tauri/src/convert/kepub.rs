//! EPUB → KEPUB and back, without calibre.
//!
//! A KEPUB is the Kobo's own flavour of EPUB: the same book, with each sentence of the text in a
//! `<span class="koboSpan" id="kobo.P.S">` (P counts the paragraphs, S the sentences in one), the
//! body inside `<div id="book-columns"><div id="book-inner">`, and the cover marked as such in the
//! package. The Kobo uses the spans to place highlights, bookmarks and its reading statistics,
//! and turns pages faster. This is the transformation kepubify (MIT) and calibre's KEPUB output
//! make; written here, it needs nothing on the user's computer.
//!
//! The text of the book is not touched: tags are only added (and taken away again for EPUB), the
//! rest of each page is copied byte for byte. A page that is not valid UTF-8 is copied as it is.

use crate::error::{AppError, AppResult};
use regex::Regex;
use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::sync::LazyLock;

const SPAN: &str = "koboSpan";
const STYLE: &str = r#"<style type="text/css" class="kobostylehacks">div#book-inner { margin-top: 0; margin-bottom: 0; }</style>"#;

/// Elements whose text is not the book's text, or must not get HTML inside it.
const LEFT_ALONE: [&str; 8] = ["head", "script", "style", "svg", "math", "textarea", "noscript", "title"];
/// Elements that start a new paragraph for the Kobo's numbering.
const BLOCKS: [&str; 22] =
    ["p", "div", "h1", "h2", "h3", "h4", "h5", "h6", "li", "blockquote", "td", "th", "dt", "dd", "figcaption", "caption", "pre", "aside", "section", "article", "header", "footer"];

/// The end of a sentence: its punctuation, closing quotes or brackets, then the space after.
static SENTENCE_END: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"[.!?…]+['"’”»)\]]*\s+"#).expect("a pattern"));

/// One piece of a page: a tag (or comment, declaration…) or text between them.
enum Piece<'a> {
    Text(&'a str),
    /// The whole of `<…>`.
    Markup(&'a str),
}

/// Cuts an XHTML page into tags and text. Quotes inside a tag are followed (`alt="a > b"`);
/// comments, CDATA and processing instructions are kept whole.
fn pieces(page: &str) -> Vec<Piece<'_>> {
    let bytes = page.as_bytes();
    let mut out = Vec::new();
    let (mut i, mut text_from) = (0, 0);
    while i < bytes.len() {
        if bytes[i] != b'<' {
            i += 1;
            continue;
        }
        if text_from < i {
            out.push(Piece::Text(&page[text_from..i]));
        }
        let rest = &page[i..];
        let end = if rest.starts_with("<!--") {
            rest.find("-->").map(|e| e + 3)
        } else if rest.starts_with("<![CDATA[") {
            rest.find("]]>").map(|e| e + 3)
        } else if rest.starts_with("<?") {
            rest.find("?>").map(|e| e + 2)
        } else {
            let mut quote: Option<u8> = None;
            rest.bytes().enumerate().skip(1).find_map(|(n, b)| match (quote, b) {
                (Some(q), b) if b == q => {
                    quote = None;
                    None
                }
                (Some(_), _) => None,
                (None, b'"' | b'\'') => {
                    quote = Some(b);
                    None
                }
                (None, b'>') => Some(n + 1),
                _ => None,
            })
        };
        let end = end.unwrap_or(rest.len());
        out.push(Piece::Markup(&rest[..end]));
        i += end;
        text_from = i;
    }
    if text_from < bytes.len() {
        out.push(Piece::Text(&page[text_from..]));
    }
    out
}

/// What a tag is: its name in lower case, whether it closes, whether it closes itself.
fn tag(markup: &str) -> Option<(String, bool, bool)> {
    let inner = markup.strip_prefix('<')?.strip_suffix('>')?;
    if inner.starts_with(['!', '?']) {
        return None;
    }
    let (closing, inner) = match inner.strip_prefix('/') {
        Some(rest) => (true, rest),
        None => (false, inner),
    };
    let name: String = inner.chars().take_while(|c| !c.is_whitespace() && *c != '/' && *c != '>').collect();
    if name.is_empty() {
        return None;
    }
    Some((name.to_lowercase(), closing, inner.trim_end().ends_with('/')))
}

static CLASS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)\sclass\s*=\s*(?:"([^"]*)"|'([^']*)')"#).expect("a pattern"));
static ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)\sid\s*=\s*(?:"([^"]*)"|'([^']*)')"#).expect("a pattern"));

/// The value of an attribute (`CLASS` or `ID`) in a start tag.
fn attribute<'a>(markup: &'a str, which: &Regex) -> Option<&'a str> {
    let found = which.captures(markup)?;
    found.get(1).or_else(|| found.get(2)).map(|m| m.as_str())
}

/// A page with each sentence of its text in a Kobo span. None when the page has none to give
/// (no body, or already done).
pub fn page_to_kepub(page: &str) -> Option<String> {
    if page.contains(SPAN) || !page.to_lowercase().contains("<body") {
        return None;
    }
    let mut out = String::with_capacity(page.len() * 2);
    let mut open: Vec<String> = Vec::new();
    let (mut left_alone, mut in_body) = (0usize, false);
    let (mut paragraph, mut sentence) = (0u32, 0u32);
    let span = |out: &mut String, paragraph: u32, sentence: &mut u32, inside: &str| {
        *sentence += 1;
        out.push_str(&format!(r#"<span class="{SPAN}" id="kobo.{paragraph}.{sentence}">{inside}</span>"#));
    };
    for piece in pieces(page) {
        match piece {
            Piece::Markup(markup) => {
                let Some((name, closing, empty)) = tag(markup) else {
                    out.push_str(markup);
                    continue;
                };
                let local = name.rsplit(':').next().unwrap_or(&name).to_string();
                if closing {
                    if local == "body" && in_body {
                        out.push_str("</div></div>");
                        in_body = false;
                    }
                    if local == "head" {
                        out.push_str(STYLE);
                    }
                    // the element it closes, and any left open inside it
                    if let Some(at) = open.iter().rposition(|n| *n == local) {
                        for gone in open.drain(at..) {
                            if LEFT_ALONE.contains(&gone.as_str()) {
                                left_alone = left_alone.saturating_sub(1);
                            }
                        }
                    }
                    out.push_str(markup);
                    continue;
                }
                if local == "img" && in_body && left_alone == 0 {
                    span(&mut out, paragraph, &mut sentence, markup);
                    continue;
                }
                out.push_str(markup);
                if empty {
                    continue;
                }
                if local == "body" {
                    out.push_str(r#"<div id="book-columns"><div id="book-inner">"#);
                    in_body = true;
                }
                if BLOCKS.contains(&local.as_str()) {
                    paragraph += 1;
                    sentence = 0;
                }
                if LEFT_ALONE.contains(&local.as_str()) {
                    left_alone += 1;
                }
                open.push(local);
            }
            Piece::Text(text) => {
                if !in_body || left_alone > 0 || text.trim().is_empty() {
                    out.push_str(text);
                    continue;
                }
                // the space before the first sentence stays outside the spans
                let start = text.len() - text.trim_start().len();
                out.push_str(&text[..start]);
                let mut from = start;
                for end in SENTENCE_END.find_iter(text).map(|m| m.end()).filter(|e| *e > start) {
                    span(&mut out, paragraph, &mut sentence, &text[from..end]);
                    from = end;
                }
                if from < text.len() {
                    let rest = &text[from..];
                    let kept = rest.trim_end();
                    if !kept.is_empty() {
                        span(&mut out, paragraph, &mut sentence, kept);
                    }
                    out.push_str(&rest[kept.len()..]);
                }
            }
        }
    }
    Some(out)
}

/// A page of a KEPUB as plain EPUB: the Kobo's spans, columns and style taken out. None when the
/// page has none of them.
pub fn page_to_epub(page: &str) -> Option<String> {
    if !page.contains(SPAN) && !page.contains("book-columns") && !page.contains("kobostylehacks") {
        return None;
    }
    let mut out = String::with_capacity(page.len());
    // for each span and div open: whether it is the Kobo's, and so goes
    let mut spans: Vec<bool> = Vec::new();
    let mut divs: Vec<bool> = Vec::new();
    let mut in_hack_style = false;
    for piece in pieces(page) {
        match piece {
            Piece::Markup(markup) => {
                if in_hack_style {
                    if tag(markup).is_some_and(|(n, closing, _)| closing && n == "style") {
                        in_hack_style = false;
                    }
                    continue;
                }
                let Some((name, closing, empty)) = tag(markup) else {
                    out.push_str(markup);
                    continue;
                };
                match (name.as_str(), closing) {
                    ("span", false) if !empty => {
                        let kobo = attribute(markup, &CLASS).is_some_and(|c| c.split_whitespace().any(|c| c == SPAN));
                        spans.push(kobo);
                        if kobo {
                            continue;
                        }
                    }
                    ("span", true) => {
                        if spans.pop() == Some(true) {
                            continue;
                        }
                    }
                    ("div", false) if !empty => {
                        let kobo = attribute(markup, &ID).is_some_and(|id| id == "book-columns" || id == "book-inner");
                        divs.push(kobo);
                        if kobo {
                            continue;
                        }
                    }
                    ("div", true) => {
                        if divs.pop() == Some(true) {
                            continue;
                        }
                    }
                    ("style", false) if attribute(markup, &CLASS).is_some_and(|c| c.contains("kobostylehacks")) => {
                        in_hack_style = !empty;
                        continue;
                    }
                    _ => {}
                }
                out.push_str(markup);
            }
            Piece::Text(text) => {
                if !in_hack_style {
                    out.push_str(text);
                }
            }
        }
    }
    Some(out)
}

/// The package with its cover marked `cover-image`, as the Kobo looks for it. None when nothing
/// is to change.
fn mark_cover(opf: &str) -> Option<String> {
    let doc = roxmltree::Document::parse(opf).ok()?;
    let id = doc.descendants().find(|n| n.has_tag_name("meta") && n.attribute("name") == Some("cover"))?.attribute("content")?.to_string();
    let item = doc.descendants().find(|n| n.has_tag_name("item") && n.attribute("id") == Some(id.as_str()))?;
    if item.attribute("properties").is_some_and(|p| p.split_whitespace().any(|p| p == "cover-image")) {
        return None;
    }
    let range = item.range();
    let start_tag_end = opf[range.start..].find('>')? + range.start;
    let start_tag = &opf[range.start..start_tag_end];
    let marked = match Regex::new(r#"\sproperties\s*=\s*(["'])"#).ok()?.find(start_tag) {
        Some(m) => format!("{}cover-image {}", &start_tag[..m.end()], &start_tag[m.end()..]),
        None => {
            let body = start_tag.trim_end_matches('/');
            let closes = &start_tag[body.len()..];
            format!(r#"{body} properties="cover-image"{closes}"#)
        }
    };
    Some(format!("{}{marked}{}", &opf[..range.start], &opf[start_tag_end..]))
}

fn is_page(name: &str) -> bool {
    let name = name.to_lowercase();
    [".xhtml", ".html", ".htm"].iter().any(|e| name.ends_with(e))
}

/// Which way to go.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Way {
    ToKepub,
    ToEpub,
}

/// Writes the KEPUB (or EPUB) of the EPUB (or KEPUB) at `from` to `to`. Pages are changed, the
/// rest of the book is copied as it is; the `mimetype` entry stays first and stored.
pub fn convert(from: &Path, to: &Path, way: Way) -> AppResult<()> {
    let failed = |e: &dyn std::fmt::Display| AppError::new("convertFailed", e);
    let mut zip = zip::ZipArchive::new(File::open(from)?).map_err(|e| failed(&e))?;
    let mut writer = zip::ZipWriter::new(File::create(to)?);
    let deflated = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    writer.start_file("mimetype", stored).map_err(|e| failed(&e))?;
    writer.write_all(b"application/epub+zip")?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| failed(&e))?;
        let name = entry.name().map_err(|e| failed(&e))?.to_string();
        if name == "mimetype" {
            continue;
        }
        let textual = is_page(&name) || name.to_lowercase().ends_with(".opf");
        if !textual || entry.is_dir() {
            writer.raw_copy_file(entry).map_err(|e| failed(&e))?;
            continue;
        }
        let bytes = super::bounds::part(&mut entry)?;
        let changed = std::str::from_utf8(&bytes).ok().and_then(|text| match (way, is_page(&name)) {
            // the table of contents is the reader's to show: left as it is
            (Way::ToKepub, true) if !text.contains("<nav") => page_to_kepub(text),
            (Way::ToKepub, false) => mark_cover(text),
            (Way::ToEpub, true) => page_to_epub(text),
            _ => None,
        });
        writer.start_file(name.as_str(), deflated).map_err(|e| failed(&e))?;
        writer.write_all(changed.as_ref().map_or(&bytes[..], |c| c.as_bytes()))?;
    }
    writer.finish().map_err(|e| failed(&e))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    const PAGE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml"><head><title>Mort. A tale</title><style>p { margin: 0 }</style></head>
<body class="x">
<h1>Chapter One</h1>
<p>Death rode out. “Who are you?” he asked! The <i>boy</i> said nothing.</p>
<!-- a note. Not text. -->
<p><img src="a.png" alt="a &gt; b. c"/> After the picture.</p>
<svg><text>Not. Wrapped.</text></svg>
<p>   </p>
</body></html>"#;

    #[test]
    fn wraps_each_sentence_and_nothing_else() {
        let kepub = page_to_kepub(PAGE).unwrap();
        assert!(kepub.contains(r#"<body class="x"><div id="book-columns"><div id="book-inner">"#), "{kepub}");
        assert!(kepub.contains("</div></div></body>"));
        assert!(kepub.contains(r#"<h1><span class="koboSpan" id="kobo.1.1">Chapter One</span></h1>"#), "{kepub}");
        assert!(kepub.contains(r#"<p><span class="koboSpan" id="kobo.2.1">Death rode out. </span><span class="koboSpan" id="kobo.2.2">“Who are you?” </span><span class="koboSpan" id="kobo.2.3">he asked! </span><span class="koboSpan" id="kobo.2.4">The</span> <i><span class="koboSpan" id="kobo.2.5">boy</span></i> <span class="koboSpan" id="kobo.2.6">said nothing.</span></p>"#), "{kepub}");
        assert!(kepub.contains(r#"<span class="koboSpan" id="kobo.3.1"><img src="a.png" alt="a &gt; b. c"/></span>"#), "{kepub}");
        // title, comments, pictures drawn in SVG and empty paragraphs are left as they are
        assert!(kepub.contains("<title>Mort. A tale</title>"));
        assert!(kepub.contains("<!-- a note. Not text. -->"));
        assert!(kepub.contains("<svg><text>Not. Wrapped.</text></svg>"));
        assert!(kepub.contains("<p>   </p>"));
        assert!(kepub.contains("kobostylehacks"));
        // the text itself is unchanged: taking the tags away gives the page back
        assert_eq!(page_to_epub(&kepub).unwrap(), PAGE);
        // done once only
        assert!(page_to_kepub(&kepub).is_none());
    }

    #[test]
    fn leaves_a_plain_epub_page_alone() {
        assert!(page_to_epub(PAGE).is_none());
        let other = r#"<html><body><div id="main"><span class="small">x</span></div></body></html>"#;
        assert!(page_to_epub(other).is_none());
        let mixed =
            r#"<html><body><div id="book-columns"><div id="book-inner"><div id="main"><span class="koboSpan" id="kobo.1.1"><span class="small">x</span></span></div></div></div></body></html>"#;
        assert_eq!(page_to_epub(mixed).unwrap(), r#"<html><body><div id="main"><span class="small">x</span></div></body></html>"#);
    }

    #[test]
    fn marks_the_cover_for_the_kobo() {
        let opf = r#"<package><metadata><meta name="cover" content="img"/></metadata><manifest><item id="img" href="c.jpg" media-type="image/jpeg"/><item id="t" href="t.xhtml" media-type="application/xhtml+xml"/></manifest></package>"#;
        let marked = mark_cover(opf).unwrap();
        assert!(marked.contains(r#"<item id="img" href="c.jpg" media-type="image/jpeg" properties="cover-image"/>"#), "{marked}");
        assert!(mark_cover(&marked).is_none());
        let with = opf.replace(r#"media-type="image/jpeg"/>"#, r#"media-type="image/jpeg" properties="svg"/>"#);
        assert!(mark_cover(&with).unwrap().contains(r#"properties="cover-image svg""#));
        assert!(mark_cover("<package><manifest/></package>").is_none());
    }

    #[test]
    fn converts_a_whole_book_both_ways() {
        let dir = std::env::temp_dir().join(format!("armarius-kepub-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let epub = dir.join("mort.epub");
        crate::convert::tests::readable_epub(&epub);
        let kepub = dir.join("mort.kepub.epub");
        convert(&epub, &kepub, Way::ToKepub).unwrap();
        let mut zip = zip::ZipArchive::new(File::open(&kepub).unwrap()).unwrap();
        assert_eq!(zip.by_index(0).unwrap().name().unwrap(), "mimetype");
        assert_eq!(zip.by_index(0).unwrap().compression(), zip::CompressionMethod::Stored);
        let mut page = String::new();
        zip.by_name("OEBPS/text.xhtml").unwrap().read_to_string(&mut page).unwrap();
        assert!(page.contains(r#"<span class="koboSpan" id="kobo.2.1">Death rode out of the morning mist.</span>"#), "{page}");
        drop(zip);
        let back = dir.join("back.epub");
        convert(&kepub, &back, Way::ToEpub).unwrap();
        let mut zip = zip::ZipArchive::new(File::open(&back).unwrap()).unwrap();
        let mut again = String::new();
        zip.by_name("OEBPS/text.xhtml").unwrap().read_to_string(&mut again).unwrap();
        let mut original = String::new();
        zip::ZipArchive::new(File::open(&epub).unwrap()).unwrap().by_name("OEBPS/text.xhtml").unwrap().read_to_string(&mut original).unwrap();
        assert_eq!(again, original);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
