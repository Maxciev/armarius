//! A PDF read into a `Book`, its text flowing again, so that it can be written as an EPUB.
//!
//! The PDF is read by pdfboss (MIT or Apache 2.0, pure Rust): it decodes the fonts, their
//! encodings and ToUnicode maps, and gives each run of text with its place on the page, its size
//! and its font. `layout.rs` makes lines, paragraphs and headings of them; here the book is put
//! together: its details from the Info dictionary and the XMP packet, one page of XHTML per
//! chapter (cut where the PDF's bookmarks point, else at the headings found), the table of
//! contents from the bookmarks or the headings, and the picture of the first page as cover when
//! it is a plain JPEG.
//!
//! A PDF that is only pictures (a scan without text, a comic, a picture book) has no text to
//! flow: it is refused with `convertPdfNoText`. One that needs a password is refused with
//! `convertDrm`. Pictures inside the text are not kept.

pub mod layout;

use super::book::{escape, Book, Meta, Toc, XHTML};
use crate::error::{AppError, AppResult};
use layout::{Block, Flow, Kind};
use pdfboss_core::{Destination, DestinationPage, Document, Fit, Object, ObjRef};
use pdfboss_text::{ArtifactKind, ReadingOrder};
use std::collections::HashMap;
use std::path::Path;

const STYLE_HREF: &str = "styles/pdf.css";
/// The size past which a chapter's page is cut in two at a paragraph: e-readers turn the pages
/// of smaller files faster.
const PAGE_BYTES: usize = 200_000;

fn failed(e: impl std::fmt::Display) -> AppError {
    AppError::new("convertFailed", e)
}

/// Reads a PDF into a book.
pub fn read(path: &Path) -> AppResult<Book> {
    let data = std::fs::read(path)?;
    let doc = match Document::load(data) {
        Ok(doc) => doc,
        Err(pdfboss_core::Error::Encrypted) => return Err(AppError::new("convertDrm", "")),
        Err(e) => return Err(failed(e)),
    };
    if doc.is_locked() {
        return Err(AppError::new("convertDrm", ""));
    }
    if doc.page_count() == 0 {
        return Err(failed("the PDF has no pages"));
    }
    // the text of every page, read on all the processor's cores
    let pages: Vec<layout::Page> = pdfboss_core::map_pages(&doc, |doc, page| Ok(page_text(doc, page))).into_iter().map(|p| p.unwrap_or_default()).collect();
    if !has_text(&doc, &pages) {
        return Err(AppError::new("convertPdfNoText", ""));
    }

    let mut meta = details(&doc);
    let mut names: Vec<String> = meta.authors.clone();
    names.push(meta.title.clone());
    let flow = layout::reflow(&pages, &names);
    if flow.blocks.is_empty() {
        return Err(AppError::new("convertPdfNoText", ""));
    }
    if meta.language.is_none() {
        meta.language = guess_language(&flow);
    }
    if meta.title.is_empty() {
        meta.title = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    }

    let mut book = Book { meta, ..Book::default() };
    if let Some(cover) = cover(&doc) {
        book.cover = Some(book.add("images/cover.jpg", "image/jpeg", cover));
    }
    let marks = outline_marks(&doc, &flow, &pages);
    write_pages(&mut book, &flow, marks);
    Ok(book)
}

// ------------------------------------------------------------------ reading the pages

/// The runs of text of a page, upright, measured from its top left corner. Running heads and
/// page numbers a tagged PDF marks as such are left out here already.
fn page_text(doc: &Document, page: &pdfboss_core::Page) -> layout::Page {
    let crop = page.crop_box;
    let (width, height) = (crop.x1 - crop.x0, crop.y1 - crop.y0);
    let spans = pdfboss_text::extract_spans(doc, page, ReadingOrder::Content).unwrap_or_default();
    let runs = spans
        .into_iter()
        .filter(|s| s.rotate == 0 && !s.vertical && s.artifact.as_ref().is_none_or(|a| a.kind != ArtifactKind::Pagination))
        // the baseline already raised or lowered by the text rise of a superscript
        .map(|s| {
            let (bold, italic) = style_of(&s.font_name);
            layout::Run { x: s.x - crop.x0, end_x: s.end_x - crop.x0, y: crop.y1 - s.y, size: s.size, bold: s.bold || bold, italic: s.italic || italic, text: s.text }
        })
        .collect();
    layout::Page { width, height, runs }
}

/// Bold and italic as a font's name says them ("Minion-BoldIt", "Arial,BoldItalic",
/// "TimesNewRomanPS-BI"), for the fonts whose descriptor does not.
fn style_of(font: &str) -> (bool, bool) {
    // the name without its subset prefix ("ABCDEF+")
    let name = font.split_once('+').filter(|(prefix, _)| prefix.len() == 6).map_or(font, |(_, rest)| rest);
    let lower = name.to_lowercase();
    let style = lower.rsplit_once(['-', ',']).map_or("", |(_, s)| s);
    let italic = lower.contains("italic") || lower.contains("oblique") || lower.contains("kursiv") || ["it", "bi", "boldit", "ital", "i"].contains(&style) || style.ends_with("it");
    let bold = ["bold", "black", "heavy", "semibold", "demibold", "demi"].iter().any(|w| lower.contains(w)) || ["bd", "b", "bi", "bdit"].contains(&style);
    (bold, italic)
}

fn letters(page: &layout::Page) -> usize {
    page.runs.iter().map(|r| r.text.chars().filter(|c| c.is_alphanumeric()).count()).sum()
}

/// Whether the PDF has text to flow: not a scan without text, nor pages of pictures with a few
/// words on them (a comic's bubbles, a picture book).
fn has_text(doc: &Document, pages: &[layout::Page]) -> bool {
    let counts: Vec<usize> = pages.iter().map(letters).collect();
    let total: usize = counts.iter().sum();
    if total < 200 || total < 40 * pages.len() {
        return false;
    }
    // a book of text has a full page's worth of words on most of its pages
    let mut sorted = counts.clone();
    sorted.sort_unstable();
    let median = sorted[sorted.len() / 2];
    if median >= 900 {
        return true;
    }
    // little text on each page: pictures on most of them make it a comic or a picture book
    let pictured = pdfboss_core::map_pages(doc, |doc, page| {
        let area = (page.crop_box.x1 - page.crop_box.x0) * (page.crop_box.y1 - page.crop_box.y0);
        let images = pdfboss_text::placed_images(doc, page).unwrap_or_default();
        let covered: f32 = images.iter().filter(|i| !i.stencil).map(|i| (i.bbox.x1 - i.bbox.x0).abs() * (i.bbox.y1 - i.bbox.y0).abs()).sum();
        Ok(area > 0.0 && covered >= 0.4 * area)
    });
    let pictured = pictured.into_iter().filter(|p| matches!(p, Ok(true))).count();
    pictured * 2 < pages.len()
}

// ------------------------------------------------------------------ details

/// The book's details: the Info dictionary, completed by the XMP packet.
fn details(doc: &Document) -> Meta {
    let info = doc.metadata();
    let xmp = xmp(doc).unwrap_or_default();
    let usable = |t: &Option<String>| t.as_ref().map(|t| t.trim().to_string()).filter(|t| !t.is_empty() && !junk_title(t));
    let title = usable(&info.title).or_else(|| usable(&xmp.title)).unwrap_or_default();
    let mut authors: Vec<String> = match usable(&info.author) {
        Some(a) => split_authors(&a),
        None => xmp.authors.clone(),
    };
    authors.retain(|a| !a.is_empty() && !junk_title(a));
    let language = doc.language().or(xmp.language).map(|l| l.trim().to_string()).filter(|l| !l.is_empty() && l.len() <= 35 && l.to_lowercase() != "x-unknown");
    let tags = info.keywords.map(|k| k.split([',', ';']).map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect()).unwrap_or_default();
    Meta {
        title,
        authors,
        language,
        publisher: xmp.publisher,
        description: usable(&info.subject).or(xmp.description),
        tags,
        ..Meta::default()
    }
}

/// A title a program left: a file's name, "Untitled", "Microsoft Word - …", or the first
/// sentence of the text (a word processor's guess).
fn junk_title(t: &str) -> bool {
    let lower = t.to_lowercase();
    ["untitled", "sans titre", "unknown", "inconnu", "anonymous"].contains(&lower.as_str())
        || t.chars().count() > 100
        || lower.starts_with("microsoft word")
        || [".doc", ".docx", ".pdf", ".indd", ".qxd", ".rtf", ".txt", ".odt", ".tex", ".dvi", ".ps"].iter().any(|e| lower.ends_with(e))
}

fn split_authors(a: &str) -> Vec<String> {
    let parts: Vec<&str> = if a.contains(';') { a.split(';').collect() } else if a.contains(" & ") { a.split(" & ").collect() } else if a.contains(" and ") { a.split(" and ").collect() } else { vec![a] };
    parts.into_iter().map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect()
}

#[derive(Default)]
struct Xmp {
    title: Option<String>,
    authors: Vec<String>,
    language: Option<String>,
    publisher: Option<String>,
    description: Option<String>,
}

/// The Dublin Core details of the XMP packet in the catalog's `/Metadata`.
fn xmp(doc: &Document) -> Option<Xmp> {
    let root = doc.resolve(doc.xref().trailer.get("Root")?).ok()?;
    let stream = doc.resolve(root.as_dict()?.get("Metadata")?).ok()?;
    let data = doc.stream_data(stream.as_stream()?).ok()?;
    parse_xmp(&String::from_utf8_lossy(&data))
}

fn parse_xmp(text: &str) -> Option<Xmp> {
    let start = text.find("<x:xmpmeta").or_else(|| text.find("<rdf:RDF"))?;
    let end = text.rfind("</x:xmpmeta>").map(|e| e + "</x:xmpmeta>".len()).or_else(|| text.rfind("</rdf:RDF>").map(|e| e + "</rdf:RDF>".len()))?;
    let doc = roxmltree::Document::parse(text.get(start..end)?).ok()?;
    const DC: &str = "http://purl.org/dc/elements/1.1/";
    let items = |name: &str| -> Vec<String> {
        doc.descendants()
            .filter(|n| n.tag_name().namespace() == Some(DC) && n.tag_name().name() == name)
            .flat_map(|n| {
                let li: Vec<String> = n.descendants().filter(|c| c.tag_name().name() == "li").filter_map(|c| c.text()).map(|t| t.trim().to_string()).collect();
                if li.is_empty() { n.text().map(|t| vec![t.trim().to_string()]).unwrap_or_default() } else { li }
            })
            .filter(|t| !t.is_empty())
            .collect()
    };
    Some(Xmp {
        title: items("title").into_iter().next(),
        authors: items("creator"),
        language: items("language").into_iter().next(),
        publisher: items("publisher").into_iter().next(),
        description: items("description").into_iter().next(),
    })
}

/// The language of the text, from its commonest small words, when the PDF does not say it.
fn guess_language(flow: &Flow) -> Option<String> {
    const WORDS: [(&str, [&str; 8]); 5] = [
        ("en", ["the", "and", "of", "to", "was", "he", "that", "it"]),
        ("fr", ["le", "la", "les", "et", "des", "est", "il", "une"]),
        ("de", ["der", "die", "und", "das", "nicht", "ist", "ein", "sie"]),
        ("es", ["el", "los", "las", "y", "que", "del", "una", "por"]),
        ("it", ["il", "che", "di", "della", "una", "non", "per", "gli"]),
    ];
    let mut counts = [0usize; 5];
    let mut seen = 0;
    for block in flow.blocks.iter().take(400) {
        for word in block.text.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()) {
            let w = word.to_lowercase();
            seen += 1;
            for (k, (_, list)) in WORDS.iter().enumerate() {
                if list.contains(&w.as_str()) {
                    counts[k] += 1;
                }
            }
        }
    }
    let (best, n) = counts.iter().enumerate().max_by_key(|&(_, n)| *n)?;
    (seen >= 50 && *n * 20 >= seen).then(|| WORDS[best].0.to_string())
}

// ------------------------------------------------------------------ cover

/// The picture of the first page, when it fills most of the page and is a JPEG as it is.
fn cover(doc: &Document) -> Option<Vec<u8>> {
    let page = doc.page(0).ok()?;
    let area = (page.crop_box.x1 - page.crop_box.x0) * (page.crop_box.y1 - page.crop_box.y0);
    let placed = pdfboss_text::placed_images(doc, &page).ok()?;
    let biggest = placed.iter().filter(|i| !i.stencil && !i.inline).max_by(|a, b| {
        let area = |i: &&pdfboss_text::PlacedImage| (i.bbox.x1 - i.bbox.x0).abs() * (i.bbox.y1 - i.bbox.y0).abs();
        area(a).total_cmp(&area(b))
    })?;
    if (biggest.bbox.x1 - biggest.bbox.x0).abs() * (biggest.bbox.y1 - biggest.bbox.y0).abs() < 0.5 * area {
        return None;
    }
    let xobjects = doc.resolve(page.resources.get("XObject")?).ok()?;
    for (_, value) in xobjects.as_dict()?.iter() {
        let Ok(object) = doc.resolve(value) else { continue };
        let Some(stream) = object.as_stream() else { continue };
        let dict = &stream.dict;
        let is_image = dict.get_name("Subtype").is_some_and(|n| n.0 == "Image");
        let size_matches = dict.get_int("Width") == Some(biggest.width as i64) && dict.get_int("Height") == Some(biggest.height as i64);
        let filters: Vec<String> = match dict.get("Filter") {
            Some(Object::Name(n)) => vec![n.0.clone()],
            Some(Object::Array(a)) => a.iter().filter_map(|f| f.as_name().map(|n| n.0.clone())).collect(),
            _ => Vec::new(),
        };
        // a JPEG in a colour space a reader shows as it is
        let plain_colours = match dict.get("ColorSpace") {
            Some(Object::Name(n)) => matches!(n.0.as_str(), "DeviceRGB" | "DeviceGray"),
            Some(Object::Ref(_)) | Some(Object::Array(_)) => {
                // an ICC profile around RGB or grey is fine; CMYK JPEGs show inverted in many readers
                dict.get("ColorSpace").and_then(|c| doc.resolve(c).ok()).and_then(|c| c.as_array().map(|a| a.to_vec())).is_some_and(|a| {
                    a.first().and_then(|n| n.as_name()).is_some_and(|n| n.0 == "ICCBased") && a.get(1).and_then(|p| doc.resolve(p).ok()).and_then(|p| p.as_stream().and_then(|s| s.dict.get_int("N"))).is_some_and(|n| n == 1 || n == 3)
                })
            }
            _ => false,
        };
        if is_image && size_matches && filters.last().is_some_and(|f| f == "DCTDecode" || f == "DCT") && plain_colours {
            let data = doc.stream_data(stream).ok()?;
            return data.starts_with(&[0xFF, 0xD8, 0xFF]).then_some(data);
        }
    }
    None
}

// ------------------------------------------------------------------ bookmarks

/// A bookmark of the PDF, placed in the reflowed text: the block it points to.
struct Mark {
    title: String,
    block: usize,
    depth: usize,
}

/// The PDF's bookmarks, in order, each with the block it points to. Empty when the PDF has none
/// or when they do not point to at least two places of the text.
fn outline_marks(doc: &Document, flow: &Flow, pages: &[layout::Page]) -> Vec<Mark> {
    let outline = doc.outline();
    if outline.is_empty() {
        return Vec::new();
    }
    let refs: HashMap<ObjRef, usize> = (0..doc.page_count()).filter_map(|i| Some((doc.page(i).ok()?.object_ref()?, i))).collect();
    let crops: Vec<(f32, f32)> = (0..doc.page_count()).map(|i| doc.page(i).map(|p| (p.crop_box.y1, p.crop_box.y0)).unwrap_or((0.0, 0.0))).collect();
    let place = |dest: &Destination| -> Option<(usize, f32)> {
        let page = match dest.page {
            DestinationPage::Object(r) => *refs.get(&r)?,
            DestinationPage::Number(n) => n as usize,
        };
        let top = match dest.fit {
            Fit::Xyz { top, .. } | Fit::FitH { top } | Fit::FitBH { top } => top,
            Fit::FitR { top, .. } => Some(top),
            _ => None,
        };
        let (crop_top, crop_bottom) = *crops.get(page)?;
        // from the top of the page, down; a top above the page is its top
        let y = top.map_or(0.0, |t| (crop_top - t.clamp(crop_bottom, crop_top)).max(0.0));
        (page < pages.len()).then_some((page, y))
    };
    fn walk(items: &[pdfboss_core::outline::OutlineItem], depth: usize, out: &mut Vec<(String, Option<Destination>, usize)>) {
        for item in items {
            out.push((item.title.trim().to_string(), item.destination, depth));
            walk(&item.children, depth + 1, out);
        }
    }
    let mut flat = Vec::new();
    walk(&outline, 0, &mut flat);
    let mut marks = Vec::new();
    for (title, dest, depth) in flat {
        let Some((page, y)) = dest.as_ref().and_then(place) else { continue };
        // the first block at or below the place pointed to (a little above it allowed)
        let Some(block) = flow.blocks.iter().position(|b| b.page > page || (b.page == page && b.y >= y - 4.0)) else { continue };
        if title.is_empty() {
            continue;
        }
        marks.push(Mark { title, block, depth });
    }
    let mut places: Vec<usize> = marks.iter().map(|m| m.block).collect();
    places.dedup();
    if places.len() < 2 {
        return Vec::new();
    }
    marks
}

// ------------------------------------------------------------------ the book's pages

fn block_html(b: &Block) -> String {
    match b.kind {
        Kind::Heading(level) => format!("<h{level}>{}</h{level}>\n", b.html),
        Kind::Para if b.spaced => format!("<p class=\"space\">{}</p>\n", b.html),
        Kind::Para => format!("<p>{}</p>\n", b.html),
        Kind::Center => format!("<p class=\"center\">{}</p>\n", b.html),
        Kind::Note => format!("<p class=\"note\">{}</p>\n", b.html),
    }
}

fn style(indented: bool) -> String {
    let paragraphs = if indented {
        "p { margin: 0; text-indent: 1.5em; text-align: justify; }\nh1 + p, h2 + p, p.space { text-indent: 0; }\np.space { margin-top: 1em; }\n"
    } else {
        "p { margin: 0 0 0.6em 0; text-indent: 0; text-align: justify; }\np.space { margin-top: 1.2em; }\n"
    };
    format!(
        "{paragraphs}p.center {{ text-align: center; text-indent: 0; margin: 0.6em 0; }}\np.note {{ font-size: 0.85em; text-indent: 0; margin: 0.4em 0; }}\nh1 {{ text-align: center; font-size: 1.5em; margin: 2em 0 1em 0; }}\nh2 {{ text-align: center; font-size: 1.2em; margin: 1.5em 0 0.8em 0; }}\nsup {{ font-size: 0.7em; line-height: 0; }}\n"
    )
}

fn page_xhtml(title: &str, lang: Option<&str>, body: &str) -> Vec<u8> {
    let lang = lang.map(|l| format!(" xml:lang=\"{0}\" lang=\"{0}\"", escape(l))).unwrap_or_default();
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<html xmlns=\"http://www.w3.org/1999/xhtml\"{lang}>\n<head>\n<meta http-equiv=\"Content-Type\" content=\"text/html; charset=utf-8\"/>\n<title>{}</title>\n<link rel=\"stylesheet\" type=\"text/css\" href=\"../{STYLE_HREF}\"/>\n</head>\n<body>\n{body}</body>\n</html>\n",
        escape(title)
    )
    .into_bytes()
}

/// Cuts the text into chapters (at the bookmarks, else at the headings of the first level),
/// writes a page for each and the table of contents.
fn write_pages(book: &mut Book, flow: &Flow, marks: Vec<Mark>) {
    book.add(STYLE_HREF, "text/css", style(flow.indented).into_bytes());
    let blocks = &flow.blocks;
    // the entries of the table of contents: (title, block, depth)
    let entries: Vec<(String, usize, usize)> = if marks.is_empty() {
        let mut entries = Vec::new();
        let has_two = blocks.iter().any(|b| b.kind == Kind::Heading(2));
        for (i, b) in blocks.iter().enumerate() {
            match b.kind {
                Kind::Heading(1) => entries.push((b.text.clone(), i, 0)),
                Kind::Heading(2) if has_two => entries.push((b.text.clone(), i, 1)),
                _ => {}
            }
        }
        entries
    } else {
        marks.into_iter().map(|m| (m.title, m.block, m.depth)).collect()
    };
    // every entry starts a page: a part's chapters each get theirs
    let mut starts: Vec<usize> = entries.iter().map(|e| e.1).collect();
    starts.push(0);
    starts.sort_unstable();
    starts.dedup();

    let lang = book.meta.language.clone();
    let title = book.meta.title.clone();
    let mut href_of_block: HashMap<usize, String> = HashMap::new();
    let mut n = 0;
    for (k, &start) in starts.iter().enumerate() {
        let end = starts.get(k + 1).copied().unwrap_or(blocks.len());
        if start >= end {
            continue;
        }
        // a long chapter is cut at a paragraph
        let mut body = String::new();
        let mut first = start;
        for (i, block) in blocks.iter().enumerate().take(end).skip(start) {
            body.push_str(&block_html(block));
            if body.len() > PAGE_BYTES && i + 1 < end {
                n += 1;
                let href = book.add(&format!("text/part{n:04}.xhtml"), XHTML, page_xhtml(&title, lang.as_deref(), &body));
                book.spine.push(href.clone());
                href_of_block.insert(first, href);
                body.clear();
                first = i + 1;
            }
        }
        n += 1;
        let href = book.add(&format!("text/part{n:04}.xhtml"), XHTML, page_xhtml(&title, lang.as_deref(), &body));
        book.spine.push(href.clone());
        href_of_block.insert(first, href);
    }
    // the table of contents, nested as the bookmarks or the headings are
    let mut toc: Vec<Toc> = Vec::new();
    for (title, block, depth) in entries {
        let Some(href) = href_of_block.get(&block).cloned() else { continue };
        let entry = Toc { title, href, children: Vec::new() };
        let mut level = &mut toc;
        for _ in 0..depth {
            if level.is_empty() {
                break;
            }
            level = &mut level.last_mut().expect("not empty").children;
        }
        level.push(entry);
    }
    book.toc = toc;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_details_from_xmp() {
        let xmp = r#"<?xpacket begin='' id='W5M0MpCehiHzreSzNTczkc9d'?><x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title><rdf:Alt><rdf:li xml:lang="x-default">Les Tombeaux</rdf:li></rdf:Alt></dc:title><dc:creator><rdf:Seq><rdf:li>Ursula K. Le Guin</rdf:li><rdf:li>Someone Else</rdf:li></rdf:Seq></dc:creator><dc:language><rdf:Bag><rdf:li>fr</rdf:li></rdf:Bag></dc:language></rdf:Description></rdf:RDF></x:xmpmeta><?xpacket end='w'?>"#;
        let x = parse_xmp(xmp).expect("parsed");
        assert_eq!(x.title.as_deref(), Some("Les Tombeaux"));
        assert_eq!(x.authors, ["Ursula K. Le Guin", "Someone Else"]);
        assert_eq!(x.language.as_deref(), Some("fr"));
    }

    #[test]
    fn reads_bold_and_italic_from_font_names() {
        assert_eq!(style_of("ABCDEF+MinionPro-BoldIt"), (true, true));
        assert_eq!(style_of("TimesNewRomanPS-BI"), (true, true));
        assert_eq!(style_of("Arial,Italic"), (false, true));
        assert_eq!(style_of("Helvetica-Oblique"), (false, true));
        assert_eq!(style_of("DFIDHO+Cambria-Bold"), (true, false));
        assert_eq!(style_of("ABCDEF+BookAntiqua"), (false, false));
        assert_eq!(style_of("Times-Roman"), (false, false));
    }

    #[test]
    fn tells_junk_titles() {
        assert!(junk_title("Microsoft Word - livre.doc"));
        assert!(junk_title("tombs.indd"));
        assert!(!junk_title("The Tombs of Atuan"));
        assert_eq!(split_authors("A. One; B. Two"), ["A. One", "B. Two"]);
    }

    fn block(kind: Kind, text: &str) -> Block {
        Block { kind, html: escape(text), text: text.to_string(), page: 0, y: 0.0, spaced: false }
    }

    #[test]
    fn cuts_chapters_at_headings_and_makes_the_toc() {
        let flow = Flow {
            blocks: vec![
                block(Kind::Para, "Front matter"),
                block(Kind::Heading(1), "Part One"),
                block(Kind::Heading(2), "Chapter 1"),
                block(Kind::Para, "Text one"),
                block(Kind::Heading(2), "Chapter 2"),
                block(Kind::Para, "Text two"),
                block(Kind::Heading(1), "Part Two"),
                block(Kind::Para, "Text three"),
            ],
            indented: true,
        };
        let mut book = Book::default();
        write_pages(&mut book, &flow, Vec::new());
        assert_eq!(book.spine.len(), 5, "{:?}", book.spine);
        assert_eq!(book.toc.len(), 2);
        assert_eq!(book.toc[0].title, "Part One");
        assert_eq!(book.toc[0].children.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), ["Chapter 1", "Chapter 2"]);
        for href in &book.spine {
            let page = String::from_utf8(book.item(href).unwrap().data.clone()).unwrap();
            assert!(roxmltree::Document::parse(&page).is_ok(), "{page}");
        }
        let text = book.plain_text();
        assert!(text.contains("Front matter") && text.contains("Text three"));
    }

    /// A PDF of the given objects (numbered from 1, the first the catalog), with its
    /// cross-reference table.
    fn pdf(objects: &[&str], trailer: &str) -> Vec<u8> {
        let mut out = b"%PDF-1.7\n".to_vec();
        let mut offsets = Vec::new();
        for (n, o) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", n + 1).as_bytes());
        }
        let xref = out.len();
        out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
        for o in offsets {
            out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R {trailer} >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).as_bytes());
        out
    }

    fn read_bytes(name: &str, data: &[u8]) -> AppResult<Book> {
        let dir = std::env::temp_dir().join(format!("librarian-pdf-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("{name}.pdf"));
        std::fs::write(&path, data).unwrap();
        let book = read(&path);
        std::fs::remove_dir_all(&dir).ok();
        book
    }

    #[test]
    fn refuses_a_file_that_is_not_a_pdf() {
        assert_eq!(read_bytes("not", b"this is not a PDF").err().map(|e| e.code), Some("convertFailed"));
    }

    #[test]
    fn a_page_without_text_is_refused_as_such() {
        let data = pdf(&["<< /Type /Catalog /Pages 2 0 R >>", "<< /Type /Pages /Kids [3 0 R] /Count 1 >>", "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] >>"], "");
        assert_eq!(read_bytes("empty", &data).err().map(|e| e.code), Some("convertPdfNoText"));
    }

    #[test]
    fn a_pdf_that_needs_a_password_is_refused_as_such() {
        // a user password that is not the empty one: the U entry matches no key from ""
        let o = "<".to_string() + &"41".repeat(32) + ">";
        let u = "<".to_string() + &"42".repeat(32) + ">";
        let encrypt = format!("<< /Filter /Standard /V 2 /R 3 /Length 128 /O {o} /U {u} /P -4 >>");
        let data = pdf(
            &["<< /Type /Catalog /Pages 2 0 R >>", "<< /Type /Pages /Kids [3 0 R] /Count 1 >>", "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] >>", &encrypt],
            "/Encrypt 4 0 R /ID [<0123456789abcdef0123456789abcdef> <0123456789abcdef0123456789abcdef>]",
        );
        assert_eq!(read_bytes("locked", &data).err().map(|e| e.code), Some("convertDrm"));
    }

    #[test]
    fn reads_a_small_pdf_into_a_book() {
        let mut content = String::from("BT /F1 12 Tf 14 TL 72 720 Td ");
        for k in 0..30 {
            content.push_str(&format!("(Line {k} of a story told in plain words, as books are) ' "));
        }
        content.push_str("/F2 12 Tf (emphasis) ' /F1 12 Tf ( and the end.) Tj ET");
        let stream = format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len());
        let data = pdf(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R /F2 7 0 R >> >> /Contents 4 0 R >>",
                &stream,
                "<< /Type /Font /Subtype /Type1 /BaseFont /Times-Roman >>",
                "<< /Title (A Story) /Author (Some One) >>",
                "<< /Type /Font /Subtype /Type1 /BaseFont /Times-Italic >>",
            ],
            "/Info 6 0 R",
        );
        let book = read_bytes("story", &data).expect("read");
        assert_eq!(book.meta.title, "A Story");
        assert_eq!(book.meta.authors, ["Some One"]);
        assert_eq!(book.meta.language.as_deref(), Some("en"));
        let text = book.plain_text();
        assert!(text.contains("Line 0 of a story") && text.contains("Line 29 of a story"), "{text}");
        let page = String::from_utf8(book.item(&book.spine[0]).unwrap().data.clone()).unwrap();
        assert!(page.contains("<i>emphasis</i> and the end."), "{page}");
    }
}
