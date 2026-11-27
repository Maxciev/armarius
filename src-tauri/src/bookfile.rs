//! What a book file says about itself: title, authors, series, cover…
//!
//! EPUB files (and Kobo's KEPUB) carry a full record. For the other formats only the file name is
//! read for now ("Title - Author.pdf"). Reading never fails: a file that cannot be understood
//! simply gives its name.
//!
//! The text of a book is another matter: it is read from EPUB files here, and from the Kindle
//! formats, FictionBook, Word, OpenDocument, RTF and plain text in `text.rs`.

pub mod embed;
mod text;

use image::codecs::jpeg::JpegEncoder;
use image::{ImageFormat, ImageReader};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Cursor, Read};
use std::path::Path;

/// File extensions Librarian takes as books, in lower case.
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
        [title, author] if !title.trim().is_empty() && !author.trim().is_empty() => {
            FileMeta { title: title.trim().to_string(), authors: vec![author.trim().to_string()], ..Default::default() }
        }
        _ => FileMeta { title: if clean.is_empty() { "Unknown".into() } else { clean }, ..Default::default() },
    }
}

/// What the file says about itself, completed by its name.
pub fn read(path: &Path) -> FileMeta {
    let named = from_name(&stem_of(path));
    let is_epub = format_of(path).is_some_and(|(format, _)| format == "EPUB" || format == "KEPUB");
    let Some(mut meta) = is_epub.then(|| read_epub(path)).flatten() else { return named };
    if meta.title.trim().is_empty() {
        meta.title = named.title;
    }
    if meta.authors.is_empty() {
        meta.authors = named.authors;
    }
    meta
}

// ---------------------------------------------------------------- Languages

const LANGUAGES: [(&str, &str); 44] = [
    ("en", "eng"), ("fr", "fra"), ("de", "deu"), ("es", "spa"), ("it", "ita"), ("pt", "por"), ("nl", "nld"), ("ru", "rus"), ("uk", "ukr"),
    ("pl", "pol"), ("tr", "tur"), ("ja", "jpn"), ("ko", "kor"), ("zh", "zho"), ("ar", "ara"), ("he", "heb"), ("sv", "swe"), ("da", "dan"),
    ("no", "nor"), ("nb", "nob"), ("nn", "nno"), ("fi", "fin"), ("cs", "ces"), ("sk", "slk"), ("hu", "hun"), ("ro", "ron"), ("bg", "bul"),
    ("el", "ell"), ("ca", "cat"), ("eu", "eus"), ("gl", "glg"), ("hr", "hrv"), ("sr", "srp"), ("sl", "slv"), ("lt", "lit"), ("lv", "lav"),
    ("et", "est"), ("la", "lat"), ("hi", "hin"), ("th", "tha"), ("vi", "vie"), ("id", "ind"), ("fa", "fas"), ("eo", "epo"),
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

/// Any image → a JPEG file; None when the bytes are not an image Librarian reads.
pub fn to_jpeg(bytes: &[u8]) -> Option<Vec<u8>> {
    let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
    let format = reader.format();
    let image = reader.decode().ok()?;
    if image.width() < 50 || image.height() < 50 {
        return None;
    }
    if format == Some(ImageFormat::Jpeg) {
        return Some(bytes.to_vec());
    }
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, 92).encode_image(&image.to_rgb8()).ok()?;
    Some(out)
}

/// A chapter's HTML → its text, one line per paragraph.
pub(crate) fn plain(html: &str) -> String {
    static DROPPED: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"(?is)<(head|script|style)\b.*?</(head|script|style)>").expect("regex"));
    static BREAKS: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"(?i)<br\s*/?>|</(p|div|li|tr|h[1-6]|blockquote|title)>").expect("regex"));
    static TAGS: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"(?s)<[^>]+>").expect("regex"));
    let text = DROPPED.replace_all(html, "");
    let text = BREAKS.replace_all(&text, "\n");
    let text = TAGS.replace_all(&text, "");
    html_escape::decode_html_entities(&text).into_owned()
}

/// The formats whose text can be read, the surest first: EPUB, then the Kindle formats, then
/// the others (see `text.rs`). PDF, comics, DjVu, LIT and KFX are not read.
pub const TEXT_FORMATS: [&str; 11] = ["EPUB", "KEPUB", "AZW3", "MOBI", "AZW", "PRC", "FB2", "DOCX", "ODT", "RTF", "TXT"];

/// The text of the book, a line for each paragraph; nothing for a format that is not read, a
/// file that cannot be understood, or one protected against copying.
pub fn text(path: &Path) -> Option<String> {
    let (format, _) = format_of(path)?;
    match format.as_str() {
        "EPUB" | "KEPUB" => epub_text(path),
        other => text::read(path, other),
    }
}

/// The text of an EPUB file, chapter after chapter.
fn epub_text(path: &Path) -> Option<String> {
    const MAX_CHAPTER: u64 = 8 << 20;
    const MAX_TEXT: usize = 20 << 20;
    let mut archive = zip::ZipArchive::new(File::open(path).ok()?).ok()?;
    let container = zip_text(&mut archive, "META-INF/container.xml", 1 << 20)?;
    let opf_path = {
        let doc = parse(&container)?;
        doc.descendants().find(|n| n.has_tag_name("rootfile")).and_then(|n| n.attribute("full-path")).map(percent_decode)?
    };
    let opf = zip_text(&mut archive, &opf_path, MAX_OPF_BYTES)?;
    // the chapters, in reading order
    let chapters: Vec<(String, String)> = {
        let doc = parse(&opf)?;
        let element = |name: &'static str| doc.descendants().filter(move |n| n.is_element() && n.tag_name().name() == name);
        let hrefs: std::collections::HashMap<&str, &str> = element("item").filter_map(|n| Some((n.attribute("id")?, n.attribute("href")?))).collect();
        element("itemref").filter_map(|n| hrefs.get(n.attribute("idref")?).map(|href| (resolve_whole(&opf_path, href), resolve(&opf_path, href)))).collect()
    };
    let mut out = String::new();
    for (whole, chapter) in chapters {
        if let Some(html) = zip_text(&mut archive, &whole, MAX_CHAPTER).or_else(|| zip_text(&mut archive, &chapter, MAX_CHAPTER)) {
            out.push_str(&plain(&html));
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
    let mut archive = zip::ZipArchive::new(File::open(path).ok()?).ok()?;
    let container = zip_text(&mut archive, "META-INF/container.xml", 1 << 20)?;
    let opf_path = {
        let doc = parse(&container)?;
        doc.descendants().find(|n| n.has_tag_name("rootfile")).and_then(|n| n.attribute("full-path")).map(percent_decode)?
    };
    let opf = zip_text(&mut archive, &opf_path, MAX_OPF_BYTES)?;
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

    for language in named("language").filter_map(text).filter_map(|l| language_code(&l)) {
        if !meta.languages.contains(&language) {
            meta.languages.push(language);
        }
    }
    meta.publisher = named("publisher").find_map(text);
    meta.published = named("date").filter_map(|n| n.text()).find_map(date);
    meta.description = named("description").find_map(|n| n.text().map(str::trim).filter(|t| !t.is_empty()).map(str::to_string)).map(|d| {
        if d.contains('<') { d } else { format!("<p>{}</p>", html_escape::encode_text(&d)) }
    });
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
        meta.series_index = named("meta")
            .find(|n| n.attribute("property") == Some("group-position") && n.attribute("refines") == refines.as_deref())
            .and_then(|n| n.text())
            .and_then(|t| t.trim().parse().ok());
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
        let tmp = std::env::temp_dir().join(format!("librarian-bookfile-{}", std::process::id()));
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
