//! What a book file says about itself: title, authors, series, cover…
//!
//! EPUB files (and Kobo's KEPUB) carry a full record. The Kindle formats (MOBI, AZW, AZW3, PRC)
//! carry one in their EXTH header, with a cover picture; PDF files in their Info dictionary and
//! XMP packet, with the picture of the first page when that is a cover. For the other formats
//! only the file name is read ("Title - Author.fb2"). Reading never fails: a file that cannot be
//! understood simply gives its name, which also fills in what the file leaves out.
//!
//! What a comic says of the way its pages turn is in `comic.rs`.
//!
//! The text of a book is another matter: it is read from EPUB files here, from the Kindle
//! formats, FictionBook, Word, OpenDocument, RTF and plain text in `text.rs`, and from PDF files
//! by the converter's PDF engine (`convert::pdf::text`), which puts their lines back into
//! paragraphs. The same text cut in its chapters is in `parts.rs`.

pub mod comic;
pub mod embed;
mod parts;
mod text;

pub use parts::{MOST as MOST_PARTS, Part, Reach, parts, pdf_parts, reread};

use image::codecs::jpeg::JpegEncoder;
use image::{ImageFormat, ImageReader};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Cursor, Read};
use std::path::Path;

/// File extensions Armarius takes as books, in lower case.
pub const EXTENSIONS: [&str; 19] = ["epub", "kepub", "pdf", "mobi", "azw", "azw3", "prc", "fb2", "fbz", "htmlz", "cbz", "cbr", "djvu", "lit", "txt", "rtf", "docx", "odt", "kfx"];

const MAX_COVER_BYTES: u64 = 40 << 20;
const MAX_OPF_BYTES: u64 = 8 << 20;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FileMeta {
    pub title: String,
    pub authors: Vec<String>,
    /// ISO 639 codes as calibre writes them ("eng", "fra").
    pub languages: Vec<String>,
    pub publisher: Option<String>,
    /// `YYYY-MM-DD`.
    pub published: Option<String>,
    /// The summary, as HTML.
    pub description: Option<String>,
    pub identifiers: BTreeMap<String, String>,
    pub tags: Vec<String>,
    pub series: Option<String>,
    pub series_index: Option<f64>,
    /// The cover, as a JPEG file.
    pub cover: Option<Vec<u8>>,
}

/// The format of a book file ("EPUB", "KEPUB", "PDF"…) and the extension to keep
/// ("epub", "kepub.epub", "pdf"…); None when the file is not a book.
pub fn format_of(path: &Path) -> Option<(String, String)> {
    let name = path.file_name()?.to_string_lossy().to_lowercase();
    if name.ends_with(".kepub.epub") {
        return Some(("KEPUB".into(), "kepub.epub".into()));
    }
    let extension = name.rsplit_once('.')?.1.to_string();
    EXTENSIONS.contains(&extension.as_str()).then(|| (extension.to_uppercase(), extension))
}

/// The file's name without its extension.
pub fn stem_of(path: &Path) -> String {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let lower = name.to_lowercase();
    let cut = if lower.ends_with(".kepub.epub") { name.len() - ".kepub.epub".len() } else { name.rfind('.').unwrap_or(name.len()) };
    name[..cut].to_string()
}

/// "Title - Author" (the way calibre names files) → title and author; anything else is a title.
pub fn from_name(stem: &str) -> FileMeta {
    let clean = stem.replace('_', " ");
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    match clean.split(" - ").collect::<Vec<_>>().as_slice() {
        [title, author] if !title.trim().is_empty() && !author.trim().is_empty() => FileMeta { title: title.trim().to_string(), authors: vec![author.trim().to_string()], ..Default::default() },
        _ => FileMeta { title: if clean.is_empty() { "Unknown".into() } else { clean }, ..Default::default() },
    }
}

/// What the file says about itself, completed by its name.
pub fn read(path: &Path) -> FileMeta {
    let named = from_name(&stem_of(path));
    let format = format_of(path).map(|(format, _)| format).unwrap_or_default();
    let read = match format.as_str() {
        "EPUB" | "KEPUB" => read_epub(path),
        "MOBI" | "AZW" | "AZW3" | "PRC" => read_kindle(path),
        // the PDF reader is not ours: a file it cannot make sense of must not stop an adding
        "PDF" => std::panic::catch_unwind(|| read_pdf(path)).ok().flatten(),
        _ => None,
    };
    let Some(mut meta) = read else { return named };
    // a PDF's author is often whoever made the file (a scanner's name): when the file's name
    // gives another author, one with no name in common, the file's name is believed
    let words = |names: &[String]| -> Vec<String> { names.iter().flat_map(|n| n.split(|c: char| !c.is_alphabetic())).filter(|w| w.chars().count() >= 3).map(str::to_lowercase).collect() };
    if format == "PDF" && !named.authors.is_empty() && !meta.authors.is_empty() {
        let theirs = words(&named.authors);
        if !words(&meta.authors).iter().any(|w| theirs.contains(w)) {
            meta.authors.clear();
        }
    }
    if meta.title.trim().is_empty() {
        meta.title = named.title;
    }
    if meta.authors.is_empty() {
        meta.authors = named.authors;
    }
    meta
}

/// The title an EPUB or a KEPUB says inside, never the one its name gives.
pub(crate) fn epub_title(path: &Path) -> Option<String> {
    let (format, _) = format_of(path)?;
    (format == "EPUB" || format == "KEPUB").then(|| read_epub(path))?.map(|meta| meta.title).filter(|title| !title.is_empty())
}

/// How much a format says about its book, the most first: of several files of one book, the
/// one whose details are taken.
pub fn knows_most(path: &Path) -> u8 {
    match format_of(path).map(|(format, _)| format).as_deref() {
        Some("EPUB" | "KEPUB") => 0,
        Some("AZW3") => 1,
        Some("MOBI" | "AZW" | "PRC") => 2,
        Some("PDF") => 3,
        _ => 4,
    }
}

// ---------------------------------------------------------------- Kindle formats and PDF

/// The details the converter reads (BCP 47 languages, plain-text summaries…) in this module's
/// terms; the cover made a JPEG file.
fn from_converter(details: crate::convert::book::Meta, cover: Option<Vec<u8>>) -> FileMeta {
    // calibre writes "Unknown" for what it did not know
    let known = |t: &String| !t.is_empty() && !t.eq_ignore_ascii_case("unknown");
    let mut meta = FileMeta { title: Some(details.title.split_whitespace().collect::<Vec<_>>().join(" ")).filter(known).unwrap_or_default(), ..Default::default() };
    // "A & B", "A; B" in one field: each author by name
    for name in details.authors.iter().flat_map(|a| a.split([';', '&'])).map(|a| a.split_whitespace().collect::<Vec<_>>().join(" ")) {
        if known(&name) && !meta.authors.contains(&name) {
            meta.authors.push(name);
        }
    }
    meta.languages = details.language.as_deref().and_then(language_code).into_iter().collect();
    meta.publisher = details.publisher.map(|p| p.trim().to_string()).filter(|p| !p.is_empty());
    meta.published = details.published.as_deref().and_then(date);
    meta.description = details
        .description
        .map(|d| d.trim().to_string())
        .filter(|d| !d.is_empty())
        .map(|d| if d.contains('<') { d } else { d.split("\n\n").map(|p| format!("<p>{}</p>", html_escape::encode_text(p.trim()))).collect() });
    if let Some(number) = details.isbn.as_deref().and_then(isbn) {
        meta.identifiers.insert("isbn".into(), number);
    }
    for tag in details.tags {
        if !meta.tags.contains(&tag) && meta.tags.len() < 20 && tag.chars().count() <= 60 {
            meta.tags.push(tag);
        }
    }
    if let Some((series, index)) = details.series.filter(|(s, _)| !s.trim().is_empty()) {
        meta.series = Some(series.trim().to_string());
        meta.series_index = index;
    }
    meta.cover = cover.as_deref().and_then(to_jpeg);
    meta
}

fn read_kindle(path: &Path) -> Option<FileMeta> {
    let data = std::fs::read(path).ok()?;
    let details = crate::convert::mobi::details_of(&data)?;
    let mut meta = from_converter(details.meta, details.cover);
    if let Some(asin) = details.asin {
        // the name calibre gives it
        meta.identifiers.insert("mobi-asin".into(), asin);
    }
    Some(meta)
}

fn read_pdf(path: &Path) -> Option<FileMeta> {
    let (details, cover) = crate::convert::pdf::details_of(path)?;
    Some(from_converter(details, cover))
}

// ---------------------------------------------------------------- Languages

const LANGUAGES: [(&str, &str); 44] = [
    ("en", "eng"),
    ("fr", "fra"),
    ("de", "deu"),
    ("es", "spa"),
    ("it", "ita"),
    ("pt", "por"),
    ("nl", "nld"),
    ("ru", "rus"),
    ("uk", "ukr"),
    ("pl", "pol"),
    ("tr", "tur"),
    ("ja", "jpn"),
    ("ko", "kor"),
    ("zh", "zho"),
    ("ar", "ara"),
    ("he", "heb"),
    ("sv", "swe"),
    ("da", "dan"),
    ("no", "nor"),
    ("nb", "nob"),
    ("nn", "nno"),
    ("fi", "fin"),
    ("cs", "ces"),
    ("sk", "slk"),
    ("hu", "hun"),
    ("ro", "ron"),
    ("bg", "bul"),
    ("el", "ell"),
    ("ca", "cat"),
    ("eu", "eus"),
    ("gl", "glg"),
    ("hr", "hrv"),
    ("sr", "srp"),
    ("sl", "slv"),
    ("lt", "lit"),
    ("lv", "lav"),
    ("et", "est"),
    ("la", "lat"),
    ("hi", "hin"),
    ("th", "tha"),
    ("vi", "vie"),
    ("id", "ind"),
    ("fa", "fas"),
    ("eo", "epo"),
];

/// "en-US", "FR", "fre" → "eng", "fra", "fra"; a code not known here is kept as it is.
pub fn language_code(raw: &str) -> Option<String> {
    let code = raw.trim().split(['-', '_']).next().unwrap_or("").to_lowercase();
    if code.is_empty() || code == "und" || !code.chars().all(|c| c.is_ascii_alphabetic()) || code.len() > 3 {
        return None;
    }
    let bibliographic = match code.as_str() {
        "fre" => "fra",
        "ger" => "deu",
        "dut" => "nld",
        "chi" => "zho",
        "cze" => "ces",
        "gre" => "ell",
        "rum" => "ron",
        "slo" => "slk",
        "per" => "fas",
        "baq" => "eus",
        other => other,
    };
    Some(LANGUAGES.iter().find(|(two, _)| *two == bibliographic).map(|(_, three)| three.to_string()).unwrap_or_else(|| bibliographic.to_string()))
}

/// The two-letter code of a language, when it has one: "fre", "fra" and "fr" → "fr".
pub fn language_short(raw: &str) -> Option<String> {
    let three = language_code(raw)?;
    LANGUAGES.iter().find(|(two, long)| *long == three || *two == three).map(|(two, _)| two.to_string())
}

// ---------------------------------------------------------------- EPUB

fn zip_text<R: Read + std::io::Seek>(archive: &mut zip::ZipArchive<R>, name: &str, limit: u64) -> Option<String> {
    let mut bytes = Vec::new();
    archive.by_name(name).ok()?.take(limit).read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    Some(text.trim_start_matches('\u{feff}').to_string())
}

fn parse(text: &str) -> Option<roxmltree::Document<'_>> {
    let options = roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() };
    roxmltree::Document::parse_with_options(text, options).ok()
}

/// "%20" → " " in a path inside the archive.
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(hex) = text.get(i + 1..i + 3)
            && let Ok(byte) = u8::from_str_radix(hex, 16)
        {
            out.push(byte);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A path written in the OPF file → the path inside the archive.
fn resolve(opf_path: &str, href: &str) -> String {
    resolve_whole(opf_path, href.split('#').next().unwrap_or(""))
}

/// The same, for a path taken as it is written: some files have a "#" in the name of their
/// chapters ("Title # Author_split_004.htm"), which is not the start of a place in the chapter.
fn resolve_whole(opf_path: &str, href: &str) -> String {
    let href = percent_decode(href);
    let mut parts: Vec<&str> = match opf_path.rsplit_once('/') {
        Some((dir, _)) if !href.starts_with('/') => dir.split('/').collect(),
        _ => Vec::new(),
    };
    for part in href.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

/// "2011", "2011-08", "2011-08-02T00:00:00Z" → "2011-01-01", "2011-08-01", "2011-08-02".
fn date(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let year: u32 = raw.get(0..4)?.parse().ok()?;
    if !(1000..=2999).contains(&year) {
        return None;
    }
    // "-08" at the given place, within 1..=max
    let part = |at: usize, max: u32| raw.get(at..at + 3).filter(|t| t.starts_with('-')).and_then(|t| t[1..].parse::<u32>().ok()).filter(|n| (1..=max).contains(n));
    let month = part(4, 12);
    let day = month.and_then(|_| part(7, 31));
    Some(format!("{year:04}-{:02}-{:02}", month.unwrap_or(1), day.unwrap_or(1)))
}

fn isbn(raw: &str) -> Option<String> {
    let lower = raw.trim().to_lowercase();
    let value = lower.strip_prefix("urn:isbn:").or_else(|| lower.strip_prefix("isbn:")).unwrap_or(&lower);
    let digits: String = value.chars().filter(|c| c.is_ascii_digit() || *c == 'x').collect();
    let plain = value.chars().all(|c| c.is_ascii_digit() || c == 'x' || c == '-' || c == ' ');
    (plain && (digits.len() == 10 || digits.len() == 13)).then(|| digits.to_uppercase())
}

/// Any image → a JPEG file; None when the bytes are not an image Armarius reads. A JPEG is kept as
/// it is, so it is only checked, read at an eighth of its size: one too large to decode whole is
/// kept as well.
pub fn to_jpeg(bytes: &[u8]) -> Option<Vec<u8>> {
    // an AVIF image is decoded by the window, and what it hands back is checked like any picture
    if crate::avif::is_avif(bytes) {
        return crate::avif::to_jpeg(bytes).and_then(|jpeg| to_jpeg(&jpeg));
    }
    let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
    let format = reader.format();
    // (as small as the format allows: a JPEG is kept as it is, its pixels are not used)
    let read = crate::convert::bounds::cover_smaller(reader, Some(1)).ok()?;
    let (w, h) = read.full;
    if w < 50 || h < 50 {
        return None;
    }
    if format == Some(ImageFormat::Jpeg) {
        return Some(bytes.to_vec());
    }
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, 92).encode_image(&read.image.to_rgb8()).ok()?;
    Some(out)
}

/// A chapter's HTML → its text, one line per paragraph. Two words the page shows apart are apart,
/// whatever parts them: the end of a line, of a paragraph, of a cell, or the beginning of one. (The
/// reader's own search knows the same marks: `text-walker.js`.)
pub(crate) fn plain(html: &str) -> String {
    unmarked(html, &[], &[])
}

/// The marks of a paragraph: each ends a line.
const PARAGRAPHS: [&str; 12] = ["p", "div", "li", "tr", "h1", "h2", "h3", "h4", "h5", "h6", "blockquote", "title"];
/// The others that stand on lines of their own.
const BLOCKS: [&str; 34] = [
    "address", "article", "aside", "body", "caption", "center", "dd", "details", "dl", "dt", "fieldset", "figcaption", "figure", "footer", "form", "header", "hr", "html", "legend", "main",
    "mbp:pagebreak", "nav", "ol", "pre", "section", "summary", "table", "tbody", "tfoot", "thead", "ul", // (the FictionBook's)
    "empty-line", "epigraph", "stanza",
];

/// `plain`, for a file that has marks of its own: `paragraphs`, which end a line as those of HTML
/// do, and `spaces`, which stand for a space.
fn unmarked(html: &str, paragraphs: &[&str], spaces: &[&str]) -> String {
    static DROPPED: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"(?is)<(head|script|style)\b.*?</(head|script|style)>").expect("regex"));
    static TAGS: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"(?s)<[^>]+>").expect("regex"));
    let text = DROPPED.replace_all(html, "");
    let mut out = String::with_capacity(text.len() / 2);
    let mut read = 0;
    for mark in TAGS.find_iter(&text) {
        out.push_str(&text[read..mark.start()]);
        read = mark.end();
        let inside = &text[mark.start() + 1..mark.end() - 1];
        let (closes, inside) = inside.strip_prefix('/').map_or((false, inside), |inside| (true, inside));
        let name = inside.split(|c: char| c.is_ascii_whitespace() || c == '/').next().unwrap_or("");
        let among = |names: &[&str]| names.iter().any(|known| known.eq_ignore_ascii_case(name));
        let paragraph = among(&PARAGRAPHS) || among(paragraphs);
        // (words that nothing parts yet; a file that has lines of its own gets none more)
        let touching = out.ends_with(|c: char| !c.is_whitespace());
        if (closes && paragraph) || (!closes && among(&["br"])) {
            out.push('\n');
        } else if among(spaces) {
            out.push(' ');
        } else if touching && among(&["td", "th"]) {
            out.push(' ');
        } else if touching && (paragraph || among(&["br"]) || among(&BLOCKS)) {
            out.push('\n');
        }
    }
    out.push_str(&text[read..]);
    html_escape::decode_html_entities(&out).into_owned()
}

/// The formats whose text can be read, the surest first: EPUB, then the Kindle formats, then
/// the others (see `text.rs`), and PDF last, whose paragraphs are put back together from lines of
/// pages (a PDF that is only pictures of pages, a scan or a comic, gives none). Comics, DjVu, LIT
/// and KFX are not read.
pub const TEXT_FORMATS: [&str; 12] = ["EPUB", "KEPUB", "AZW3", "MOBI", "AZW", "PRC", "FB2", "DOCX", "ODT", "RTF", "TXT", "PDF"];

/// The text of the book, a line for each paragraph; nothing for a format that is not read, a
/// file that cannot be understood, or one protected against copying.
pub fn text(path: &Path) -> Option<String> {
    let (format, _) = format_of(path)?;
    match format.as_str() {
        "EPUB" | "KEPUB" => epub_text(path),
        // the PDF reader is not ours: a file it cannot make sense of gives no text, never a crash
        "PDF" => std::panic::catch_unwind(|| crate::convert::pdf::text(path)).ok().flatten(),
        other => text::read(path, other),
    }
}

/// The text `beginning` gives of a book, in bytes: its title and copyright pages are in it, and
/// words enough to tell its language.
const BEGINNING: usize = 200_000;

/// What the beginning of a book's file says.
pub struct Beginning {
    /// Its first words, a line for each paragraph; then, for an EPUB or a Kindle file, those of its
    /// last pages, where a copyright page may be.
    pub text: String,
    /// The languages the file says it is in, as `read` gives them.
    pub languages: Vec<String>,
}

/// The first words of the book, for its first lines: `text` and the languages of `read`, of the
/// parts of the file that hold them alone. What it costs does not grow with the file; nothing for
/// what `text` gives nothing for.
///
/// A PDF whose table of its own parts is damaged is the one file still read whole; one PDF at a time.
pub fn beginning(path: &Path) -> Option<Beginning> {
    let (format, _) = format_of(path)?;
    let (text, language) = match format.as_str() {
        "EPUB" | "KEPUB" => return epub_beginning(path),
        "PDF" => std::panic::catch_unwind(|| crate::convert::pdf::beginning(path, BEGINNING)).ok().flatten()?,
        other => text::beginning(path, other)?,
    };
    Some(Beginning { text, languages: language.as_deref().and_then(language_code).into_iter().collect() })
}

/// Cuts a text to `most` bytes, at the edge of a character.
fn cut_at(text: &mut String, most: usize) {
    text.truncate(text.floor_char_boundary(most));
}

/// An EPUB open: its archive, the path of its record and the record.
fn open_epub(path: &Path) -> Option<(zip::ZipArchive<File>, String, String)> {
    let mut archive = zip::ZipArchive::new(File::open(path).ok()?).ok()?;
    let container = zip_text(&mut archive, "META-INF/container.xml", 1 << 20)?;
    let opf_path = {
        let doc = parse(&container)?;
        doc.descendants().find(|n| n.has_tag_name("rootfile")).and_then(|n| n.attribute("full-path")).map(percent_decode)?
    };
    let opf = zip_text(&mut archive, &opf_path, MAX_OPF_BYTES)?;
    Some((archive, opf_path, opf))
}

/// The chapters of an EPUB, in reading order: the path of each in the archive, taken as it is
/// written, then without what follows its "#".
fn chapters(opf: &roxmltree::Document, opf_path: &str) -> Vec<(String, String)> {
    let element = |name: &'static str| opf.descendants().filter(move |n| n.is_element() && n.tag_name().name() == name);
    let hrefs: std::collections::HashMap<&str, &str> = element("item").filter_map(|n| Some((n.attribute("id")?, n.attribute("href")?))).collect();
    element("itemref").filter_map(|n| hrefs.get(n.attribute("idref")?).map(|href| (resolve_whole(opf_path, href), resolve(opf_path, href)))).collect()
}

/// The languages an EPUB's record names.
fn epub_languages(opf: &roxmltree::Document) -> Vec<String> {
    let mut languages = Vec::new();
    for language in opf.descendants().filter(|n| n.is_element() && n.tag_name().name() == "language").filter_map(|n| n.text()).filter_map(|l| language_code(l.trim())) {
        if !languages.contains(&language) {
            languages.push(language);
        }
    }
    languages
}

/// The first chapters of an EPUB, and its last.
fn epub_beginning(path: &Path) -> Option<Beginning> {
    // (a chapter may be a whole book: of a larger one, its first part)
    const MAX_CHAPTER: u64 = 1 << 20;
    const LAST_CHAPTERS: usize = 3;
    let (mut archive, opf_path, opf) = open_epub(path)?;
    let (chapters, languages) = {
        let doc = parse(&opf)?;
        (chapters(&doc, &opf_path), epub_languages(&doc))
    };
    let mut words = |(whole, chapter): &(String, String)| -> String {
        let html = zip_text(&mut archive, whole, MAX_CHAPTER).or_else(|| zip_text(&mut archive, chapter, MAX_CHAPTER)).unwrap_or_default();
        // (a mark cut in two is not words)
        let whole = html.rfind('<').filter(|open| !html[*open..].contains('>')).unwrap_or(html.len());
        plain(&html[..whole])
    };
    let mut text = String::new();
    let mut read = 0;
    for chapter in &chapters {
        if text.len() > BEGINNING {
            break;
        }
        text.push_str(&words(chapter));
        text.push('\n');
        read += 1;
    }
    cut_at(&mut text, BEGINNING * 2);
    for chapter in &chapters[read.max(chapters.len().saturating_sub(LAST_CHAPTERS))..] {
        let mut last = words(chapter);
        cut_at(&mut last, BEGINNING / 4);
        text.push_str(&last);
        text.push('\n');
    }
    (!text.trim().is_empty()).then_some(Beginning { text, languages })
}

/// The words of a chapter of an EPUB, by its paths (see `chapters`).
fn epub_text_of(archive: &mut zip::ZipArchive<File>, (whole, chapter): &(String, String), most: u64) -> Option<String> {
    zip_text(archive, whole, most).or_else(|| zip_text(archive, chapter, most)).map(|html| plain(&html))
}

/// The text of an EPUB file, chapter after chapter.
fn epub_text(path: &Path) -> Option<String> {
    const MAX_CHAPTER: u64 = 8 << 20;
    const MAX_TEXT: usize = 20 << 20;
    let (mut archive, opf_path, opf) = open_epub(path)?;
    let chapters = chapters(&parse(&opf)?, &opf_path);
    let mut out = String::new();
    for (whole, chapter) in chapters {
        if let Some(words) = epub_text_of(&mut archive, &(whole, chapter), MAX_CHAPTER) {
            out.push_str(&words);
            out.push('\n');
        }
        if out.len() > MAX_TEXT {
            break;
        }
    }
    (!out.trim().is_empty()).then_some(out)
}

/// The image the record names as the cover: (its path in the archive, its media type).
fn cover_item(doc: &roxmltree::Document, opf_path: &str) -> Option<(String, String)> {
    let element = |name: &'static str| doc.descendants().filter(move |n| n.is_element() && n.tag_name().name() == name);
    let items: Vec<roxmltree::Node> = element("item").collect();
    let image = |n: &&roxmltree::Node| n.attribute("media-type").is_some_and(|t| t.starts_with("image/"));
    let named = element("meta").find(|n| n.attribute("name") == Some("cover")).and_then(|n| n.attribute("content")).map(str::trim);
    let item = items
        .iter()
        .find(|n| n.attribute("properties").is_some_and(|p| p.split_whitespace().any(|x| x == "cover-image")))
        .or_else(|| {
            let id = named?;
            items.iter().find(|n| n.attribute("id") == Some(id)).filter(image)
        })
        .or_else(|| items.iter().filter(image).find(|n| n.attribute("id").is_some_and(|id| id.to_lowercase().contains("cover"))))?;
    let kind = item.attribute("media-type").unwrap_or("").trim().to_lowercase();
    Some((resolve(opf_path, item.attribute("href")?), if kind == "image/jpg" { "image/jpeg".into() } else { kind }))
}

fn read_epub(path: &Path) -> Option<FileMeta> {
    let (mut archive, opf_path, opf) = open_epub(path)?;
    let doc = parse(&opf)?;
    let named = |name: &'static str| doc.descendants().filter(move |n| n.is_element() && n.tag_name().name() == name);
    let text = |n: roxmltree::Node| n.text().map(|t| t.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|t| !t.is_empty());
    // <meta name="…" content="…"> (EPUB 2 and calibre) and <meta property="…">text</meta> (EPUB 3)
    let meta_named = |name: &str| named("meta").find(|n| n.attribute("name") == Some(name)).and_then(|n| n.attribute("content")).map(|c| c.trim().to_string()).filter(|c| !c.is_empty());

    let mut meta = FileMeta { title: named("title").find_map(text).unwrap_or_default(), ..Default::default() };

    // authors: the creators with the role "author", or all of them when no role is given
    let creators: Vec<(String, Option<String>)> = named("creator")
        .filter_map(|n| {
            let role = n.attributes().find(|a| a.name() == "role").map(|a| a.value().to_lowercase()).or_else(|| {
                let id = n.attribute("id")?;
                named("meta").find(|m| m.attribute("refines") == Some(&format!("#{id}")) && m.attribute("property") == Some("role")).and_then(|m| m.text()).map(|t| t.trim().to_lowercase())
            });
            Some((text(n)?, role))
        })
        .collect();
    let authors: Vec<String> = creators.iter().filter(|(_, role)| role.as_deref().is_none_or(|r| r == "aut")).map(|(name, _)| name.clone()).collect();
    meta.authors = if authors.is_empty() { creators.into_iter().map(|(name, _)| name).collect() } else { authors };
    meta.authors.dedup();

    meta.languages = epub_languages(&doc);
    meta.publisher = named("publisher").find_map(text);
    meta.published = named("date").filter_map(|n| n.text()).find_map(date);
    meta.description = named("description")
        .find_map(|n| n.text().map(str::trim).filter(|t| !t.is_empty()).map(str::to_string))
        .map(|d| if d.contains('<') { d } else { format!("<p>{}</p>", html_escape::encode_text(&d)) });
    for node in named("identifier") {
        let Some(value) = node.text().map(str::trim).filter(|v| !v.is_empty()) else { continue };
        let scheme = node.attributes().find(|a| a.name() == "scheme").map(|a| a.value().to_lowercase()).unwrap_or_default();
        if let Some(number) = isbn(value).filter(|_| scheme.is_empty() || scheme == "isbn" || value.to_lowercase().contains("isbn")) {
            meta.identifiers.entry("isbn".into()).or_insert(number);
        } else if ["google", "goodreads", "amazon", "asin", "mobi-asin", "kobo", "barnesnoble"].contains(&scheme.as_str()) {
            meta.identifiers.entry(scheme).or_insert_with(|| value.to_string());
        }
    }
    for tag in named("subject").filter_map(text) {
        if !meta.tags.contains(&tag) && meta.tags.len() < 20 && tag.chars().count() <= 60 {
            meta.tags.push(tag);
        }
    }

    // series: calibre's own fields, or EPUB 3's "belongs-to-collection"
    meta.series = meta_named("calibre:series");
    meta.series_index = meta_named("calibre:series_index").and_then(|i| i.parse().ok());
    if meta.series.is_none()
        && let Some(node) = named("meta").find(|n| n.attribute("property") == Some("belongs-to-collection"))
    {
        meta.series = text(node);
        let refines = node.attribute("id").map(|id| format!("#{id}"));
        meta.series_index =
            named("meta").find(|n| n.attribute("property") == Some("group-position") && n.attribute("refines") == refines.as_deref()).and_then(|n| n.text()).and_then(|t| t.trim().parse().ok());
    }
    if meta.series.is_none() {
        meta.series_index = None;
    }

    // cover: the image the file names as its cover
    if let Some((name, _)) = cover_item(&doc, &opf_path) {
        let mut bytes = Vec::new();
        if let Ok(file) = archive.by_name(&name)
            && file.take(MAX_COVER_BYTES).read_to_end(&mut bytes).is_ok()
        {
            meta.cover = to_jpeg(&bytes);
        }
    }
    Some(meta)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Write;

    /// A small EPUB file, for the tests of this module and of the library.
    pub(crate) fn write_epub(path: &Path, opf: &str, cover: Option<(&str, &[u8])>) {
        let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("mimetype", options).unwrap();
        zip.write_all(b"application/epub+zip").unwrap();
        zip.start_file("META-INF/container.xml", options).unwrap();
        zip.write_all(br#"<?xml version="1.0"?><container xmlns="urn:oasis:names:tc:opendocument:xmlns:container" version="1.0"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#)
            .unwrap();
        zip.start_file("OEBPS/content.opf", options).unwrap();
        zip.write_all(opf.as_bytes()).unwrap();
        if let Some((name, bytes)) = cover {
            zip.start_file(format!("OEBPS/{name}"), options).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("armarius-beginning-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn zip_of(path: &Path, files: &[(&str, &str)]) {
        let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
        for (name, text) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    /// An EPUB in French of so many chapters.
    fn chaptered(path: &Path, chapters: &[String]) {
        let items: String = (0..chapters.len()).map(|n| format!(r#"<item id="c{n}" href="c{n}.xhtml" media-type="application/xhtml+xml"/>"#)).collect();
        let spine: String = (0..chapters.len()).map(|n| format!(r#"<itemref idref="c{n}"/>"#)).collect();
        let opf = format!(
            r#"<package xmlns="http://www.idpf.org/2007/opf" version="2.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>T</dc:title><dc:language>fr</dc:language></metadata><manifest>{items}</manifest><spine>{spine}</spine></package>"#
        );
        let container = r#"<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="content.opf"/></rootfiles></container>"#;
        let names: Vec<String> = (0..chapters.len()).map(|n| format!("c{n}.xhtml")).collect();
        let mut files = vec![("META-INF/container.xml", container), ("content.opf", opf.as_str())];
        files.extend(names.iter().map(String::as_str).zip(chapters.iter().map(String::as_str)));
        zip_of(path, &files);
    }

    #[test]
    fn two_words_a_page_shows_apart_are_not_made_one() {
        let words = |html: &str| plain(html).split_whitespace().map(str::to_string).collect::<Vec<_>>().join(" ");
        // the end of a line, however it is written
        for end in ["<br>", "<br/>", "<br />", "<BR>", r#"<br class="calibre2"/>"#, "<br clear=\"all\">", "<br\nclass='x' />", "<br></br>", "<hr/>", r#"<hr class="x"/>"#] {
            assert_eq!(words(&format!("<p>LASERS{end}FILLS</p>")), "LASERS FILLS", "{end}");
            assert_eq!(words(&format!("<p><b>LASERS</b>{end}<i>FILLS</i></p>")), "LASERS FILLS", "{end}");
        }
        // the end of a block, and the beginning of one that nothing ended
        for block in
            ["p", "div", "li", "h1", "blockquote", "td", "th", "dt", "dd", "center", "section", "article", "aside", "header", "footer", "figcaption", "caption", "pre", "address", "ul", "table"]
        {
            assert_eq!(words(&format!(r#"<{block} class="a">One</{block}><{block}>Two</{block}>"#)), "One Two", "{block}");
            assert_eq!(words(&format!("One<{block}>Two</{block}>Three")), "One Two Three", "{block}");
            assert_eq!(words(&format!("<{block}>One<{block} id='b'>Two")), "One Two", "{block}");
        }
        assert_eq!(words("One<mbp:pagebreak/>Two"), "One Two");
        // what only dresses a word does not cut it
        for mark in ["b", "i", "span", "a", "sup", "small", "font", "em"] {
            assert_eq!(words(&format!("<p>La<{mark} class='x'>ser</{mark}>s</p>")), "Lasers", "{mark}");
        }
        assert_eq!(words("<p>La<!-- a note -->ser</p>"), "Laser");
        // the lines are those they were: one a paragraph, and none more where the file has its own
        assert_eq!(plain("<body>\n<p>One <b>a</b>.</p>\n<p>Two.</p>\n</body>"), "\nOne a.\n\nTwo.\n\n");
        assert_eq!(plain("<div><p>One.</p><p>Two.</p></div>"), "One.\nTwo.\n\n");
        assert_eq!(plain("<tr><td>One</td><td>two</td></tr>"), "One two \n");
    }

    #[test]
    fn the_beginning_of_a_small_book_is_the_whole_of_it() {
        let dir = scratch("small");
        std::fs::write(dir.join("a.txt"), "The first paragraph runs\nover two lines.\n\nThe second one\ndoes too.\n").unwrap();
        std::fs::write(dir.join("old.txt"), b"Caf\xe9 noir\n").unwrap();
        std::fs::write(dir.join("wide.txt"), b"\xff\xfeH\x00i\x00").unwrap();
        std::fs::write(dir.join("a.rtf"), br"{\rtf1\ansi{\fonttbl{\f0 Times;}}Caf\'e9 \u8220?noir\u8221?.\par Second line.\par}").unwrap();
        let fb2 = "<?xml version=\"1.0\" encoding=\"utf-8\"?><FictionBook><description><title-info/></description><body><p>Глава</p><v>Привет</v></body><binary id=\"c\">QUJD</binary></FictionBook>";
        std::fs::write(dir.join("a.fb2"), fb2).unwrap();
        zip_of(&dir.join("zipped.fb2"), &[("a.fb2", fb2)]);
        zip_of(&dir.join("a.docx"), &[("word/document.xml", "<w:p><w:t>First</w:t></w:p><w:p><w:t>Second</w:t></w:p>")]);
        zip_of(&dir.join("a.odt"), &[("content.xml", "<text:h>Title</text:h><text:p>One<text:line-break/>two.</text:p>")]);
        chaptered(&dir.join("a.epub"), &["<p>Un.</p>".into(), "<p>Deux.</p>".into(), "<p>Trois.</p>".into(), "<p>Quatre.</p>".into()]);
        for name in ["a.txt", "old.txt", "wide.txt", "a.rtf", "a.fb2", "zipped.fb2", "a.docx", "a.odt", "a.epub"] {
            let whole = text(&dir.join(name)).expect(name);
            assert_eq!(beginning(&dir.join(name)).expect(name).text, whole, "{name}");
        }
        assert_eq!(beginning(&dir.join("a.epub")).unwrap().languages, read(&dir.join("a.epub")).languages);
        // what `text` gives nothing for
        std::fs::write(dir.join("not.docx"), "not a zip").unwrap();
        std::fs::write(dir.join("not.pdf"), "not a PDF").unwrap();
        std::fs::write(dir.join("empty.txt"), "").unwrap();
        for name in ["not.docx", "not.pdf", "empty.txt", "missing.epub", "a.cbz"] {
            assert!(beginning(&dir.join(name)).is_none(), "{name}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_beginning_of_a_large_book_is_its_first_words() {
        let dir = scratch("large");
        // letters of two bytes: the text is cut in the middle of one, whatever its length
        let line = "Été après été, la même phrase, écrite à la façon d'un très long livre.";
        let long = |before: &str, after: &str| format!("{before}{line}{after}").repeat(60_000);
        std::fs::write(dir.join("a.txt"), long("", "\n\n")).unwrap();
        std::fs::write(dir.join("shifted.txt"), format!("x{}", long("", "\n\n"))).unwrap();
        std::fs::write(dir.join("a.fb2"), format!("<?xml version=\"1.0\" encoding=\"utf-8\"?><FictionBook><body>{}</body></FictionBook>", long("<p>", "</p>"))).unwrap();
        // a picture that begins and does not end in what is read
        std::fs::write(dir.join("pictured.fb2"), format!("<FictionBook><body>{}</body><binary id=\"c\">{}</binary></FictionBook>", format!("<p>{line}</p>").repeat(100), "QUJD".repeat(1 << 20)))
            .unwrap();
        zip_of(&dir.join("a.docx"), &[("word/document.xml", &long("<w:p><w:t>", "</w:t></w:p>"))]);
        zip_of(&dir.join("a.odt"), &[("content.xml", &long("<text:p>", "</text:p>"))]);
        chaptered(&dir.join("one.epub"), &[long("<p>", "</p>")]);
        let mut chapters = vec![format!("<p>{line}</p>").repeat(1000); 60];
        chapters.push("<p>ISBN 978-0-306-40615-7</p>".into());
        chaptered(&dir.join("many.epub"), &chapters);
        for name in ["a.txt", "shifted.txt", "a.fb2", "pictured.fb2", "a.docx", "a.odt", "one.epub", "many.epub"] {
            let whole = text(&dir.join(name)).expect(name);
            let first = beginning(&dir.join(name)).expect(name).text;
            let forty = |text: &str| text.lines().filter(|l| !l.trim().is_empty()).take(40).map(str::to_string).collect::<Vec<_>>();
            assert_eq!(forty(&first), forty(&whole), "{name}");
            assert!(first.len() < 3 * BEGINNING && !first.contains(['<', '>', '\u{fffd}', 'Ã']) && !first.contains("QUJD"), "{name}: {}", first.len());
        }
        // the copyright page of an EPUB may be its last
        assert!(beginning(&dir.join("many.epub")).unwrap().text.trim_end().ends_with("ISBN 978-0-306-40615-7"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    pub(crate) fn png(w: u32, h: u32) -> Vec<u8> {
        let mut out = Vec::new();
        image::RgbImage::from_pixel(w, h, image::Rgb([40, 90, 160])).write_to(&mut Cursor::new(&mut out), ImageFormat::Png).unwrap();
        out
    }

    pub(crate) const MORT_OPF: &str = r##"<?xml version="1.0" encoding="utf-8"?>
<!DOCTYPE package>
<package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:opf="http://www.idpf.org/2007/opf">
    <dc:title>Mort</dc:title>
    <dc:creator opf:role="aut" opf:file-as="Pratchett, Terry">Terry Pratchett</dc:creator>
    <dc:creator opf:role="ill">Josh Kirby</dc:creator>
    <dc:language>en-GB</dc:language>
    <dc:publisher>Gollancz</dc:publisher>
    <dc:date>1987-11-12T00:00:00+00:00</dc:date>
    <dc:description>Death takes an apprentice &amp; regrets it.</dc:description>
    <dc:identifier id="id" opf:scheme="uuid">1b2c</dc:identifier>
    <dc:identifier opf:scheme="ISBN">978-0-552-13106-3</dc:identifier>
    <dc:subject>Fantasy</dc:subject>
    <dc:subject>Humour</dc:subject>
    <meta name="calibre:series" content="Discworld"/>
    <meta name="calibre:series_index" content="4.0"/>
    <meta name="cover" content="cover-img"/>
  </metadata>
  <manifest>
    <item id="cover-img" href="images/the%20cover.png" media-type="image/png"/>
    <item id="text" href="text.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
</package>"##;

    #[test]
    fn reads_an_epub() {
        let tmp = std::env::temp_dir().join(format!("armarius-bookfile-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let path = tmp.join("whatever.epub");
        write_epub(&path, MORT_OPF, Some(("images/the cover.png", &png(80, 120))));
        let meta = read(&path);
        assert_eq!(meta.title, "Mort");
        assert_eq!(meta.authors, vec!["Terry Pratchett"]);
        assert_eq!(meta.languages, vec!["eng"]);
        assert_eq!(meta.publisher.as_deref(), Some("Gollancz"));
        assert_eq!(meta.published.as_deref(), Some("1987-11-12"));
        assert_eq!(meta.description.as_deref(), Some("<p>Death takes an apprentice &amp; regrets it.</p>"));
        assert_eq!(meta.identifiers, BTreeMap::from([("isbn".to_string(), "9780552131063".to_string())]));
        assert_eq!(meta.tags, vec!["Fantasy", "Humour"]);
        assert_eq!((meta.series.as_deref(), meta.series_index), (Some("Discworld"), Some(4.0)));
        assert_eq!(image::guess_format(meta.cover.as_ref().unwrap()).unwrap(), ImageFormat::Jpeg);

        // a cover in AVIF is decoded by the window; one it cannot decode leaves the book without
        crate::avif::tests::window_stand_in();
        write_epub(&path, MORT_OPF, Some(("images/the cover.png", &crate::avif::tests::avif(300, 450))));
        let cover = read(&path).cover.unwrap();
        assert_eq!(image::guess_format(&cover).unwrap(), ImageFormat::Jpeg);
        assert_eq!(image::load_from_memory(&cover).unwrap().height(), 450);
        write_epub(&path, MORT_OPF, Some(("images/the cover.png", &crate::avif::tests::avif(77, 450))));
        let meta = read(&path);
        assert_eq!((meta.title.as_str(), meta.cover), ("Mort", None));

        // EPUB 3: roles and series as "refines", cover as a manifest property
        let epub3 = r##"<package xmlns="http://www.idpf.org/2007/opf" version="3.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
            <dc:title>La Horde du Contrevent</dc:title>
            <dc:creator id="a1">Alain Damasio</dc:creator><meta refines="#a1" property="role" scheme="marc:relators">aut</meta>
            <dc:creator id="a2">Someone Else</dc:creator><meta refines="#a2" property="role" scheme="marc:relators">trl</meta>
            <dc:language>fr</dc:language><dc:date>2004</dc:date>
            <meta property="belongs-to-collection" id="c1">Cycle</meta><meta refines="#c1" property="group-position">2</meta>
            </metadata><manifest><item id="x" href="c.png" media-type="image/png" properties="cover-image"/></manifest></package>"##;
        let path3 = tmp.join("Horde.kepub.epub");
        write_epub(&path3, epub3, Some(("c.png", &png(60, 90))));
        let meta = read(&path3);
        assert_eq!((meta.title.as_str(), meta.authors.clone()), ("La Horde du Contrevent", vec!["Alain Damasio".to_string()]));
        assert_eq!((meta.languages.clone(), meta.published.as_deref()), (vec!["fra".to_string()], Some("2004-01-01")));
        assert_eq!((meta.series.as_deref(), meta.series_index), (Some("Cycle"), Some(2.0)));
        assert!(meta.cover.is_some());
        assert_eq!(format_of(&path3), Some(("KEPUB".into(), "kepub.epub".into())));
        assert_eq!(stem_of(&path3), "Horde");

        // a file that is not really an EPUB gives its name
        let broken = tmp.join("The Colour of Magic - Terry Pratchett.epub");
        std::fs::write(&broken, b"not a zip").unwrap();
        let meta = read(&broken);
        assert_eq!((meta.title.as_str(), meta.authors.clone()), ("The Colour of Magic", vec!["Terry Pratchett".to_string()]));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// A MOBI file: record 0 with an EXTH block of `exth` (id, text), then one text record and
    /// the cover picture.
    fn write_mobi(path: &Path, exth: &[(u32, &str)], cover: &[u8]) {
        let mut record = vec![0u8; 16 + 232];
        record[16..20].copy_from_slice(b"MOBI");
        record[20..24].copy_from_slice(&232u32.to_be_bytes());
        record[28..32].copy_from_slice(&65001u32.to_be_bytes());
        record[0x5C..0x60].copy_from_slice(&0x040Cu32.to_be_bytes());
        record[0x68..0x6C].copy_from_slice(&6u32.to_be_bytes());
        record[0x6C..0x70].copy_from_slice(&2u32.to_be_bytes());
        record[0x80..0x84].copy_from_slice(&0x40u32.to_be_bytes());
        let mut entries: Vec<(u32, Vec<u8>)> = exth.iter().map(|(id, text)| (*id, text.as_bytes().to_vec())).collect();
        entries.push((201, 0u32.to_be_bytes().to_vec()));
        let body: Vec<u8> = entries.iter().flat_map(|(id, v)| [id.to_be_bytes().to_vec(), ((v.len() + 8) as u32).to_be_bytes().to_vec(), v.clone()].concat()).collect();
        record.extend_from_slice(b"EXTH");
        record.extend_from_slice(&((body.len() + 12) as u32).to_be_bytes());
        record.extend_from_slice(&(entries.len() as u32).to_be_bytes());
        record.extend_from_slice(&body);
        std::fs::write(path, crate::convert::palm::write_pdb("Some_Name", b"BOOKMOBI", &[record, b"text".to_vec(), cover.to_vec()])).unwrap();
    }

    #[test]
    fn reads_kindle_files_and_pdfs() {
        let tmp = std::env::temp_dir().join(format!("armarius-bookfile-kindle-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let path = tmp.join("B000W94FE6_EBOK.azw3");
        let exth = [
            (100, "Pratchett, Terry"),
            (101, "Corgi"),
            (103, "Death takes an apprentice & regrets it."),
            (104, "0-552-13106-7"),
            (105, "Fantasy; Humour"),
            (106, "1987-11-12T00:00:00+00:00"),
            (113, "B000W94FE6"),
            (503, "Mort"),
            (524, "en-GB"),
        ];
        write_mobi(&path, &exth, &png(80, 120));
        let meta = read(&path);
        assert_eq!((meta.title.as_str(), meta.authors.clone()), ("Mort", vec!["Terry Pratchett".to_string()]));
        assert_eq!((meta.languages.clone(), meta.publisher.as_deref(), meta.published.as_deref()), (vec!["eng".to_string()], Some("Corgi"), Some("1987-11-12")));
        assert_eq!(meta.description.as_deref(), Some("<p>Death takes an apprentice &amp; regrets it.</p>"));
        assert_eq!(meta.identifiers, BTreeMap::from([("isbn".to_string(), "0552131067".to_string()), ("mobi-asin".to_string(), "B000W94FE6".to_string())]));
        assert_eq!(meta.tags, vec!["Fantasy", "Humour"]);
        assert_eq!(image::guess_format(meta.cover.as_ref().unwrap()).unwrap(), ImageFormat::Jpeg);

        // what the file leaves out, its name says; "Unknown" is not a name
        let path = tmp.join("Sourcery - Terry Pratchett.mobi");
        write_mobi(&path, &[(100, "Unknown"), (503, "Sourcery"), (100, "")], b"not a picture");
        let meta = read(&path);
        assert_eq!((meta.title.as_str(), meta.authors.clone()), ("Sourcery", vec!["Terry Pratchett".to_string()]));
        assert_eq!(meta.languages, vec!["fra"], "from the header's language id");
        assert!(meta.cover.is_none());

        // the details of a PDF
        let pdf = |info: &str| {
            let objects = ["<< /Type /Catalog /Pages 2 0 R >>", "<< /Type /Pages /Kids [3 0 R] /Count 1 >>", "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] >>", info];
            let mut out = b"%PDF-1.7\n".to_vec();
            let mut offsets = Vec::new();
            for (n, o) in objects.iter().enumerate() {
                offsets.push(out.len());
                out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", n + 1).as_bytes());
            }
            let xref = out.len();
            out.extend_from_slice(b"xref\n0 5\n0000000000 65535 f \n");
            for o in offsets {
                out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
            }
            out.extend_from_slice(format!("trailer\n<< /Size 5 /Root 1 0 R /Info 4 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes());
            out
        };
        let path = tmp.join("download (3).pdf");
        std::fs::write(&path, pdf("<< /Title (Good Omens) /Author (Terry Pratchett & Neil Gaiman) /Subject (The world ends on Saturday.) >>")).unwrap();
        let meta = read(&path);
        assert_eq!((meta.title.as_str(), meta.authors.clone()), ("Good Omens", vec!["Terry Pratchett".to_string(), "Neil Gaiman".to_string()]));
        assert_eq!(meta.description.as_deref(), Some("<p>The world ends on Saturday.</p>"));
        let path = tmp.join("Eric - Terry Pratchett.pdf");
        std::fs::write(&path, pdf("<< /Title (eric.indd) >>")).unwrap();
        assert_eq!(read(&path), from_name("Eric - Terry Pratchett"));
        // the one who scanned it is not the author; a genre is not a summary
        std::fs::write(&path, pdf("<< /Title (Eric) /Author (Abbas) /Subject (Fantasy Fiction) >>")).unwrap();
        let meta = read(&path);
        assert_eq!((meta.authors.clone(), meta.tags.clone(), meta.description.clone()), (vec!["Terry Pratchett".to_string()], vec!["Fantasy Fiction".to_string()], None));
        std::fs::write(&path, pdf("<< /Title (Eric) /Author (Sir Terry Pratchett) >>")).unwrap();
        assert_eq!(read(&path).authors, vec!["Sir Terry Pratchett"]);
        std::fs::write(&path, b"%PDF-1.4 cut short").unwrap();
        assert_eq!(read(&path), from_name("Eric - Terry Pratchett"));

        // of several files of one book, the one that knows most
        let mut files = [Path::new("a.pdf"), Path::new("a.txt"), Path::new("a.mobi"), Path::new("a.azw3")];
        files.sort_by_key(|f| knows_most(f));
        assert_eq!(files, [Path::new("a.azw3"), Path::new("a.mobi"), Path::new("a.pdf"), Path::new("a.txt")]);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn reads_names_dates_and_codes() {
        assert_eq!(from_name("Mort - Terry Pratchett"), FileMeta { title: "Mort".into(), authors: vec!["Terry Pratchett".into()], ..Default::default() });
        assert_eq!(from_name("some_scanned_book").title, "some scanned book");
        assert_eq!(from_name("A - B - C").authors, Vec::<String>::new());
        assert_eq!(format_of(Path::new("x/Report.PDF")), Some(("PDF".into(), "pdf".into())));
        assert_eq!(format_of(Path::new("x/notes.md")), None);
        assert_eq!(format_of(Path::new("x/cover.jpg")), None);
        assert_eq!(date("2011").as_deref(), Some("2011-01-01"));
        assert_eq!(date("2011-08").as_deref(), Some("2011-08-01"));
        assert_eq!(date("0101-01-01T00:00:00+00:00"), None);
        assert_eq!(date("unknown"), None);
        assert_eq!(isbn("urn:isbn:9780552131063").as_deref(), Some("9780552131063"));
        assert_eq!(isbn("0-552-13106-X").as_deref(), Some("055213106X"));
        assert_eq!(isbn("1b2c"), None);
        assert_eq!(language_code("en-US").as_deref(), Some("eng"));
        assert_eq!(language_code("fre").as_deref(), Some("fra"));
        assert_eq!(language_code("tlh").as_deref(), Some("tlh"));
        assert_eq!(language_code("und"), None);
        assert_eq!(resolve("OEBPS/content.opf", "../images/a%20b.jpg"), "images/a b.jpg");
        assert_eq!(resolve("content.opf", "cover.jpg"), "cover.jpg");
    }
}
