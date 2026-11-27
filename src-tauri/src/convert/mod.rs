//! Converting a book into another format, kept in the book's folder next to the file it was made
//! from. See `docs/CONVERSION.md`.
//!
//! EPUB and KEPUB are made from each other by Librarian itself (`kepub.rs`); every other
//! conversion is done by calibre's converter, the user's or the one Librarian downloads for them
//! (`calibre.rs`, `download.rs`). Which format a reader needs, and from which file, is decided in
//! `plan.rs`. The new file is made in Librarian's
//! data folder, checked, then copied into the library and read back, so that a synchronised
//! library never sees half a file. Nothing in the book's folder is replaced: a format the book
//! already has is not made again.

pub mod book;
pub mod calibre;
pub mod download;
pub mod input;
pub mod kepub;
pub mod palm;
pub mod plan;
pub mod xhtml;

use crate::bookfile;
use crate::error::{AppError, AppResult};
use crate::folder::card::{self, BookFile, Card, Converted, COVER_FILE};
use crate::folder::create::copy_checked;
use crate::folder::index;
use calibre::Engine;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64};

const WORK_DIR: &str = "convert-work";

/// The extension a file of `format` gets in the library, and the one calibre is asked for.
fn extensions(format: &str) -> (&'static str, &'static str) {
    match format {
        "KEPUB" => ("kepub.epub", "kepub"),
        "EPUB" => ("epub", "epub"),
        "AZW3" => ("azw3", "azw3"),
        "MOBI" => ("mobi", "mobi"),
        "PDF" => ("pdf", "pdf"),
        "FB2" => ("fb2", "fb2"),
        "DOCX" => ("docx", "docx"),
        "RTF" => ("rtf", "rtf"),
        _ => ("txt", "txt"),
    }
}

/// Whether `path` really is a file of `format`, from its first bytes (and, for EPUB, its parts).
fn looks_like(format: &str, path: &Path) -> bool {
    let mut head = [0u8; 68];
    let read = File::open(path).and_then(|mut f| f.read(&mut head)).unwrap_or(0);
    let head = &head[..read];
    match format {
        "EPUB" | "KEPUB" | "DOCX" => {
            let Ok(file) = File::open(path) else { return false };
            let Ok(mut zip) = zip::ZipArchive::new(file) else { return false };
            if format == "DOCX" {
                return zip.by_name("word/document.xml").is_ok();
            }
            zip.by_name("META-INF/container.xml").is_ok()
        }
        // a Palm database whose type and creator are BOOK MOBI
        "AZW3" | "MOBI" => head.len() >= 68 && &head[60..68] == b"BOOKMOBI",
        "PDF" => head.starts_with(b"%PDF"),
        "FB2" => String::from_utf8_lossy(head).contains("<?xml") || String::from_utf8_lossy(head).contains("<FictionBook"),
        "RTF" => head.starts_with(b"{\\rtf"),
        _ => !head.is_empty(),
    }
}

/// The places of this computer a converter may write into a book: its temporary folder (calibre
/// names the pages of a PDF after the folder it unpacked them in), the work folder, the user's
/// folder. Each with `/` and `\`, longest first.
fn local_paths(work: &Path) -> Vec<String> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from);
    let mut paths: Vec<String> = [Some(work.to_path_buf()), Some(std::env::temp_dir()), home]
        .into_iter()
        .flatten()
        .map(|p| p.to_string_lossy().trim_end_matches(['/', '\\']).to_string())
        .filter(|p| p.len() > 3)
        .flat_map(|p| [p.replace('\\', "/"), p.replace('/', "\\")])
        .collect();
    paths.sort_by_key(|p| std::cmp::Reverse(p.len()));
    paths.dedup();
    paths
}

/// Takes the paths of this computer out of the text of an EPUB (or KEPUB) the converter made: a
/// page titled after a temporary folder gets the book's title, any other mention is removed. The
/// book may be sent to a reader or lent; it must not carry the user's name. Returns whether
/// anything was found.
fn scrub(path: &Path, paths: &[String], title: &str) -> AppResult<bool> {
    let lower: Vec<String> = paths.iter().map(|p| p.to_lowercase()).collect();
    let mention = |text: &str| {
        let text = text.to_lowercase();
        lower.iter().any(|p| text.contains(p.as_str()))
    };
    let mut zip = zip::ZipArchive::new(File::open(path)?).map_err(|e| AppError::new("convertFailed", e))?;
    let titled = regex::Regex::new(r"(?s)<title>(.*?)</title>").expect("a pattern");
    let mut entries: Vec<(String, Vec<u8>, bool)> = Vec::new();
    let mut found = false;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| AppError::new("convertFailed", e))?;
        let name = entry.name().map_err(|e| AppError::new("convertFailed", e))?.to_string();
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes)?;
        let textual = [".html", ".xhtml", ".htm", ".opf", ".ncx", ".xml", ".css"].iter().any(|e| name.to_lowercase().ends_with(e));
        if textual
            && let Ok(text) = std::str::from_utf8(&bytes)
            && mention(text)
        {
            found = true;
            let mut text = titled
                .replace_all(text, |c: &regex::Captures| if mention(&c[1]) { format!("<title>{}</title>", html_escape::encode_text(title)) } else { c[0].to_string() })
                .into_owned();
            // (case aside: Windows paths are written in any case)
            for l in &lower {
                let anywhere = regex::Regex::new(&format!("(?i){}", regex::escape(l))).expect("a pattern");
                text = anywhere.replace_all(&text, "").into_owned();
            }
            bytes = text.into_bytes();
        }
        entries.push((name, bytes, entry.compression() == zip::CompressionMethod::Stored));
    }
    if !found {
        return Ok(false);
    }
    let tmp = crate::folder::card::tmp_path(path);
    let mut writer = zip::ZipWriter::new(File::create(&tmp)?);
    let deflated = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, bytes, was_stored) in &entries {
        writer.start_file(name.as_str(), if *was_stored { stored } else { deflated }).map_err(|e| AppError::new("convertFailed", e))?;
        writer.write_all(bytes)?;
    }
    writer.finish().map_err(|e| AppError::new("convertFailed", e))?;
    fs::rename(&tmp, path)?;
    Ok(true)
}

/// A free name for a file in `dir`: `name`, or `name (2)`… (`.kepub.epub` kept whole).
fn free_name(dir: &Path, stem: &str, extension: &str) -> String {
    let first = format!("{stem}.{extension}");
    if !dir.join(&first).exists() {
        return first;
    }
    (2..).map(|n| format!("{stem} ({n}).{extension}")).find(|candidate| !dir.join(candidate).exists()).expect("a free name")
}

/// The card's details, as the converter takes them.
fn details(card: &Card, dir: &Path) -> calibre::Details {
    calibre::Details {
        title: card.title.clone(),
        authors: card.authors.clone(),
        series: card.series.as_ref().map(|s| (s.name.clone(), s.index.unwrap_or(1.0))),
        language: card.languages.first().cloned(),
        publisher: card.publisher.clone(),
        published: card.published.clone(),
        isbn: card.identifiers.get("isbn").cloned(),
        tags: card.tags.clone(),
        description: card.description.clone(),
        cover: Some(dir.join(COVER_FILE)).filter(|p| p.is_file()),
    }
}

/// Whether Librarian makes `to` from `from` by itself, without calibre.
pub fn native(from: &str, to: &str) -> bool {
    matches!((from.to_uppercase().as_str(), to.to_uppercase().as_str()), ("EPUB", "KEPUB") | ("KEPUB", "EPUB"))
}

/// What converting did.
#[derive(serde::Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Done {
    pub book: i64,
    pub file: BookFile,
}

/// Makes a file of `to` for book `id` from its `from` file (its best one when `from` is None),
/// adds it to the book's folder and card, and returns it. `progress` goes from 0 to 100. Without
/// `engine`, only what Librarian makes by itself can be made.
#[allow(clippy::too_many_arguments)]
pub fn convert(library: &Path, data: &Path, engine: Option<&Engine>, id: i64, from: Option<&str>, to: &str, now: i64, cancel: &AtomicBool, progress: &dyn Fn(f32)) -> AppResult<Done> {
    let to = to.to_uppercase();
    if !plan::WRITABLE.contains(&to.as_str()) {
        return Err(AppError::new("convertUnknownFormat", &to));
    }
    let location = index::by_id(data, id)?.ok_or_else(|| AppError::new("bookNotInLibrary", id))?;
    let dir = library.join(&location.folder);
    let mut card = Card::read(&dir)?;
    if card.files.iter().any(|f| f.format.eq_ignore_ascii_case(&to) && dir.join(&f.name).is_file()) {
        return Err(AppError::new("convertAlready", &to));
    }
    let present: Vec<&BookFile> = card.files.iter().filter(|f| dir.join(&f.name).is_file()).collect();
    let source = match from {
        Some(from) => present.iter().find(|f| f.format.eq_ignore_ascii_case(from)),
        // what Librarian makes by itself first, then the best file to convert from
        None => present
            .iter()
            .find(|f| native(&f.format, &to))
            .or_else(|| plan::SOURCES.iter().find_map(|format| present.iter().find(|f| f.format.eq_ignore_ascii_case(format)))),
    }
    .copied()
    .cloned()
    .ok_or_else(|| AppError::new("convertNoSource", card.files.iter().map(|f| f.format.as_str()).collect::<Vec<_>>().join(", ")))?;

    // made in the data folder, never half-written in the library
    let work = data.join(WORK_DIR).join(uuid::Uuid::new_v4().to_string());
    fs::create_dir_all(&work)?;
    let outcome = (|| -> AppResult<Done> {
        let (extension, asked) = extensions(&to);
        let made = work.join(format!("book.{asked}"));
        let by = if native(&source.format, &to) {
            progress(0.0);
            kepub::convert(&dir.join(&source.name), &made, if to == "KEPUB" { kepub::Way::ToKepub } else { kepub::Way::ToEpub })?;
            progress(100.0);
            format!("Librarian {}", env!("CARGO_PKG_VERSION"))
        } else {
            let engine = engine.ok_or_else(|| AppError::new("convertNoEngine", &to))?;
            calibre::run(engine, &dir.join(&source.name), &made, &details(&card, &dir), cancel, progress)?;
            if matches!(to.as_str(), "EPUB" | "KEPUB") {
                scrub(&made, &local_paths(&work), &card.title)?;
            }
            engine.version.clone()
        };
        if !looks_like(&to, &made) {
            return Err(AppError::new("convertFailed", format!("the converter's {to} file cannot be read")));
        }
        let name = free_name(&dir, &bookfile::stem_of(&dir.join(&source.name)), extension);
        let target = dir.join(&name);
        card::backup(&dir, now, false)?;
        let (sha256, size) = copy_checked(&made, &target, cancel, &AtomicU64::new(0)).map_err(|e| AppError::new(if e == "cancelled" { "cancelled" } else { "convertFailed" }, e))?;
        let file = BookFile {
            name,
            format: to.clone(),
            size,
            sha256: Some(sha256),
            converted: Some(Converted { from: source.format.to_uppercase(), from_sha256: source.sha256.clone(), engine: by, date: card::iso(now) }),
        };
        card.files.push(file.clone());
        if let Err(e) = card.write(&dir) {
            let _ = fs::remove_file(&target);
            return Err(e);
        }
        index::refresh(library, data, id, &location.folder)?;
        Ok(Done { book: id, file })
    })();
    let _ = fs::remove_dir_all(&work);
    outcome
}

/// calibre's converter: the path the user chose in the settings first, then calibre installed,
/// then the one Librarian downloaded into its data folder.
pub fn engine(chosen: Option<PathBuf>, data: &Path) -> Option<Engine> {
    calibre::find(chosen.as_deref(), download::own(data))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::bookfile::tests::{write_epub, MORT_OPF};
    use crate::folder::{self, add};

    /// An EPUB with a chapter of text in its spine, as the converter needs.
    pub(crate) fn readable_epub(path: &Path) {
        let opf = MORT_OPF.replace("</manifest>", "</manifest>
  <spine><itemref idref=\"text\"/></spine>").replace("<item id=\"cover-img\" href=\"images/the%20cover.png\" media-type=\"image/png\"/>", "");
        let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("mimetype", options).unwrap();
        zip.write_all(b"application/epub+zip").unwrap();
        zip.start_file("META-INF/container.xml", options).unwrap();
        zip.write_all(br#"<?xml version="1.0"?><container xmlns="urn:oasis:names:tc:opendocument:xmlns:container" version="1.0"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#).unwrap();
        zip.start_file("OEBPS/content.opf", options).unwrap();
        zip.write_all(opf.as_bytes()).unwrap();
        zip.start_file("OEBPS/text.xhtml", options).unwrap();
        let body = "<p>Death rode out of the morning mist.</p>".repeat(40);
        zip.write_all(format!("<?xml version=\"1.0\" encoding=\"utf-8\"?><html xmlns=\"http://www.w3.org/1999/xhtml\"><head><title>Mort</title></head><body><h1>One</h1>{body}</body></html>").as_bytes()).unwrap();
        zip.finish().unwrap();
    }

    #[test]
    fn checks_what_the_converter_made() {
        let dir = std::env::temp_dir().join(format!("librarian-convert-look-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let epub = dir.join("a.epub");
        write_epub(&epub, MORT_OPF, None);
        assert!(looks_like("EPUB", &epub));
        assert!(!looks_like("AZW3", &epub));
        let mut mobi = vec![0u8; 60];
        mobi.extend_from_slice(b"BOOKMOBI");
        fs::write(dir.join("a.azw3"), &mobi).unwrap();
        assert!(looks_like("AZW3", &dir.join("a.azw3")));
        fs::write(dir.join("a.pdf"), b"%PDF-1.7").unwrap();
        assert!(looks_like("PDF", &dir.join("a.pdf")));
        assert!(!looks_like("PDF", &dir.join("missing.pdf")));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn takes_the_computers_paths_out_of_a_converted_book() {
        let dir = std::env::temp_dir().join(format!("librarian-convert-scrub-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let book = dir.join("made.epub");
        {
            let mut zip = zip::ZipWriter::new(File::create(&book).unwrap());
            let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
            zip.start_file("mimetype", stored).unwrap();
            zip.write_all(b"application/epub+zip").unwrap();
            zip.start_file("index_split_000.html", zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(br"<html><head><title>c:/users/someone/AppData/Local/Temp/calibre_x/index</title></head><body><p>See C:\Users\Someone\AppData\Local\Temp\calibre_x\a.png. The maximum.</p></body></html>").unwrap();
            zip.finish().unwrap();
        }
        let paths: Vec<String> = ["C:/Users/Someone/AppData/Local/Temp", r"C:\Users\Someone\AppData\Local\Temp", "C:/Users/Someone", r"C:\Users\Someone"].map(String::from).to_vec();
        assert!(scrub(&book, &paths, "Tombs & Atuan").unwrap());
        let mut zip = zip::ZipArchive::new(File::open(&book).unwrap()).unwrap();
        assert_eq!(zip.by_index(0).unwrap().compression(), zip::CompressionMethod::Stored);
        let mut page = String::new();
        zip.by_name("index_split_000.html").unwrap().read_to_string(&mut page).unwrap();
        assert!(page.contains("<title>Tombs &amp; Atuan</title>"), "{page}");
        assert!(!page.to_lowercase().contains("someone"), "{page}");
        assert!(page.contains("The maximum."));
        drop(zip);
        // nothing to take out: the file is left as it is
        assert!(!scrub(&book, &paths, "Tombs").unwrap());
        fs::remove_dir_all(&dir).unwrap();
    }

    /// Without calibre: a KEPUB is made all the same, and anything else says calibre is needed.
    #[test]
    fn makes_a_kepub_without_calibre() {
        let base = std::env::temp_dir().join(format!("librarian-convert-native-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (library, data, inbox) = (base.join("library"), base.join("data"), base.join("inbox"));
        fs::create_dir_all(&inbox).unwrap();
        folder::open(&data, &library, 0).unwrap();
        let epub = inbox.join("Mort.epub");
        readable_epub(&epub);
        let added = add::add(&library, &data, std::slice::from_ref(&epub), 1_700_000_000, |_, _| {}).unwrap();
        let id = added.view.unwrap().books[0].id;
        let none = convert(&library, &data, None, id, None, "AZW3", 1_700_000_100, &AtomicBool::new(false), &|_| {});
        assert_eq!(none.unwrap_err().code, "convertNoEngine");
        let told = std::cell::RefCell::new(Vec::new());
        let done = convert(&library, &data, None, id, None, "KEPUB", 1_700_000_200, &AtomicBool::new(false), &|p| told.borrow_mut().push(p)).unwrap();
        assert_eq!(done.file.format, "KEPUB");
        assert_eq!(told.borrow().last(), Some(&100.0));
        let dir = library.join(index::by_id(&data, id).unwrap().unwrap().folder);
        assert!(looks_like("KEPUB", &dir.join(&done.file.name)));
        assert_eq!(bookfile::format_of(&dir.join(&done.file.name)).unwrap().0, "KEPUB");
        let converted = done.file.converted.unwrap();
        assert_eq!((converted.from.as_str(), converted.engine.starts_with("Librarian ")), ("EPUB", true));
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn names_never_take_an_existing_file() {
        let dir = std::env::temp_dir().join(format!("librarian-convert-names-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        assert_eq!(free_name(&dir, "Mort", "kepub.epub"), "Mort.kepub.epub");
        fs::write(dir.join("Mort.azw3"), b"x").unwrap();
        assert_eq!(free_name(&dir, "Mort", "azw3"), "Mort (2).azw3");
        fs::remove_dir_all(&dir).unwrap();
    }

    /// With calibre installed, a real conversion into a scratch library: the new file is next to
    /// the old one, on the card with what it was made from, and the old one is untouched.
    #[test]
    fn converts_a_book_with_calibre_when_it_is_there() {
        let Some(engine) = engine(None, Path::new("no data folder")) else {
            eprintln!("calibre is not installed here: skipped");
            return;
        };
        let base = std::env::temp_dir().join(format!("librarian-convert-real-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (library, data, inbox) = (base.join("library"), base.join("data"), base.join("inbox"));
        fs::create_dir_all(&inbox).unwrap();
        folder::open(&data, &library, 0).unwrap();
        let epub = inbox.join("Mort.epub");
        readable_epub(&epub);
        let before = fs::read(&epub).unwrap();
        let added = add::add(&library, &data, std::slice::from_ref(&epub), 1_700_000_000, |_, _| {}).unwrap();
        let id = added.view.unwrap().books[0].id;
        let done = convert(&library, &data, Some(&engine), id, None, "AZW3", 1_700_000_100, &AtomicBool::new(false), &|_| {}).unwrap();
        assert_eq!(done.file.format, "AZW3");
        assert_eq!(done.file.converted.as_ref().unwrap().from, "EPUB");
        let location = index::by_id(&data, id).unwrap().unwrap();
        let dir = library.join(&location.folder);
        let card = Card::read(&dir).unwrap();
        assert_eq!(card.files.len(), 2);
        assert!(looks_like("AZW3", &dir.join(&done.file.name)));
        let original = card.files.iter().find(|f| f.format == "EPUB").unwrap();
        assert_eq!(fs::read(dir.join(&original.name)).unwrap(), before);
        // a format the book has is not made again
        let again = convert(&library, &data, Some(&engine), id, None, "AZW3", 1_700_000_200, &AtomicBool::new(false), &|_| {});
        assert_eq!(again.unwrap_err().code, "convertAlready");
        // KEPUB keeps its double extension
        let kepub = convert(&library, &data, Some(&engine), id, Some("EPUB"), "KEPUB", 1_700_000_300, &AtomicBool::new(false), &|_| {}).unwrap();
        assert!(kepub.file.name.ends_with(".kepub.epub"), "{}", kepub.file.name);
        // made by Librarian itself
        assert!(kepub.file.converted.as_ref().unwrap().engine.starts_with("Librarian"));
        assert!(!data.join(WORK_DIR).read_dir().is_ok_and(|mut d| d.next().is_some()));
        fs::remove_dir_all(&base).unwrap();
    }
}
