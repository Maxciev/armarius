//! Converting a book into another format, kept in the book's folder next to the file it was made
//! from. See `docs/CONVERSION.md`.
//!
//! Armarius converts by itself, with nothing to install: a book is read into memory (`book.rs`:
//! EPUB and KEPUB; the other formats each have their reader), given the card's details, and
//! written as EPUB, KEPUB (`kepub.rs`) or AZW3 (`kf8.rs`). EPUB and KEPUB are made from each
//! other directly, byte for byte but the Kobo's marks. A PDF of pictures of pages, which has no
//! text to flow, can be made into a CBZ (`pdf/cbz.rs`): its pictures as they are, and its other
//! pages drawn; so can a CBR (`cbr.rs`): its pictures, taken out of the RAR archive as they are.
//! Which format a reader needs, and from which file, is decided in `plan.rs`. The new
//! file is made in Armarius's data folder, checked, then copied into the library and read back, so
//! that a synchronised library never sees half a file. Nothing in the book's folder is replaced: a format the book already has is not made again.

pub mod book;
pub mod bounds;
pub mod cbr;
pub mod input;
pub mod kepub;
pub mod kf8;
pub mod mobi;
pub mod palm;
pub mod pdf;
pub mod plan;
pub mod xhtml;

use crate::bookfile;
use crate::error::{AppError, AppResult};
use crate::folder::card::{self, BookFile, COVER_FILE, Card, Converted, own_file};
use crate::folder::create::copy_checked;
use crate::folder::edit::{Chosen, EachFailed};
use crate::folder::index;
use book::{Book, Meta};
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

const WORK_DIR: &str = "convert-work";

/// What Armarius calls the engine on a card (`converted.engine`).
pub fn engine_name() -> String {
    format!("Armarius {}", env!("CARGO_PKG_VERSION"))
}

/// The extension a file of `format` gets in the library.
fn extension(format: &str) -> &'static str {
    match format {
        "KEPUB" => "kepub.epub",
        "AZW3" => "azw3",
        "CBZ" => "cbz",
        _ => "epub",
    }
}

/// Whether `path` really is a file of `format`, from its first bytes (and, for EPUB, its parts).
fn looks_like(format: &str, path: &Path) -> bool {
    let mut head = [0u8; 68];
    let read = File::open(path).and_then(|mut f| f.read(&mut head)).unwrap_or(0);
    let head = &head[..read];
    match format {
        "EPUB" | "KEPUB" => {
            let Ok(file) = File::open(path) else { return false };
            let Ok(mut zip) = zip::ZipArchive::new(file) else { return false };
            zip.by_name("META-INF/container.xml").is_ok()
        }
        // a Palm database whose type and creator are BOOK MOBI
        "AZW3" | "MOBI" => head.len() >= 68 && &head[60..68] == b"BOOKMOBI",
        // a zip of at least one picture
        "CBZ" => File::open(path).ok().and_then(|f| zip::ZipArchive::new(f).ok()).is_some_and(|zip| !zip.is_empty()),
        _ => !head.is_empty(),
    }
}

/// Reads a book file of `format` into memory.
pub fn read(path: &Path, format: &str) -> AppResult<Book> {
    match format {
        "EPUB" | "KEPUB" => Book::read_epub(path),
        "AZW3" | "AZW" | "MOBI" | "PRC" | "PDB" => mobi::read(path),
        "FB2" | "FBZ" | "TXT" | "HTML" | "HTM" | "XHTML" | "HTMLZ" | "DOCX" | "ODT" | "RTF" => input::read(path, format),
        "PDF" => pdf::read(path),
        other => Err(AppError::new("convertUnknownFormat", other)),
    }
}

/// A free name for a file in `dir`: `name`, or `name (2)`… (`.kepub.epub` kept whole).
fn free_name(dir: &Path, stem: &str, extension: &str) -> String {
    let first = format!("{stem}.{extension}");
    if !dir.join(&first).exists() {
        return first;
    }
    (2..).map(|n| format!("{stem} ({n}).{extension}")).find(|candidate| !dir.join(candidate).exists()).expect("a free name")
}

/// The card's details, as a converted file carries them.
fn details(card: &Card) -> Meta {
    Meta {
        title: card.title.clone(),
        authors: card.authors.clone(),
        language: card.languages.first().cloned(),
        publisher: card.publisher.clone(),
        published: card.published.clone(),
        isbn: card.identifiers.get("isbn").cloned(),
        description: card.description.clone(),
        series: card.series.as_ref().map(|s| (s.name.clone(), s.index.unwrap_or(1.0))),
        tags: card.tags.clone(),
        uuid: Some(card.id.clone()),
    }
}

/// Makes `to` from the file at `source` (of format `from`) into `made`, with the card's details, and
/// gives how many pages were drawn as pictures to make it (a CBZ only).
#[allow(clippy::too_many_arguments)]
fn make(source: &Path, from: &str, to: &str, made: &Path, work: &Path, card: &Card, cover: Option<Vec<u8>>, cancel: &AtomicBool, progress: &dyn Fn(f32)) -> AppResult<usize> {
    // EPUB and KEPUB from each other: the same book, only the Kobo's marks added or taken away
    if matches!((from, to), ("EPUB", "KEPUB") | ("KEPUB", "EPUB")) {
        return kepub::convert(source, made, if to == "KEPUB" { kepub::Way::ToKepub } else { kepub::Way::ToEpub }).map(|()| 0);
    }
    // a comic's pages, as they look: neither the card's details nor its cover go in. A CBR's
    // pictures are copied; a PDF's are too, or its pages drawn
    if to == plan::COMIC {
        return if from == "CBR" { cbr::write(source, made, cancel, progress).map(|()| 0) } else { pdf::cbz::write(source, made, cancel, progress) };
    }
    let mut book = read(source, from)?;
    if cancel.load(Ordering::Relaxed) {
        return Err(AppError::new("cancelled", ""));
    }
    progress(50.0);
    book.apply(&details(card), cover);
    match to {
        "EPUB" => book.write_epub(made),
        "KEPUB" => {
            let epub = work.join("book.epub");
            book.write_epub(&epub)?;
            kepub::convert(&epub, made, kepub::Way::ToKepub)
        }
        "AZW3" => kf8::write(&book, made),
        other => Err(AppError::new("convertUnknownFormat", other)),
    }?;
    Ok(0)
}

/// What converting did.
#[derive(serde::Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Done {
    pub book: i64,
    pub file: BookFile,
    /// How many pages of a PDF were drawn to make a CBZ: their text is part of the picture now.
    pub drawn_pages: usize,
}

/// Makes a file of `to` for book `id` from its `from` file (its best one when `from` is None),
/// adds it to the book's folder and card, and returns it. `progress` goes from 0 to 100. A CBZ is
/// made from a CBR or a PDF only (`plan::COMIC_SOURCES`): from the CBR when `from` is None and the
/// book has both, as its pictures are copied where a PDF's pages may be drawn again.
#[allow(clippy::too_many_arguments)]
pub fn convert(library: &Path, data: &Path, id: i64, from: Option<&str>, to: &str, now: i64, cancel: &AtomicBool, progress: &dyn Fn(f32)) -> AppResult<Done> {
    let to = to.to_uppercase();
    let comic = to == plan::COMIC;
    if !plan::WRITABLE.contains(&to.as_str()) && !comic {
        return Err(AppError::new("convertUnknownFormat", &to));
    }
    let location = index::by_id(data, id)?.ok_or_else(|| AppError::new("bookNotInLibrary", id))?;
    let dir = library.join(&location.folder);
    let mut card = Card::read(&dir)?;
    if card.files.iter().any(|f| f.format.eq_ignore_ascii_case(&to) && own_file(&dir, &f.name).is_some()) {
        return Err(AppError::new("convertAlready", &to));
    }
    let present: Vec<&BookFile> = card.files.iter().filter(|f| own_file(&dir, &f.name).is_some()).collect();
    let source = match from {
        Some(from) => present.iter().find(|f| f.format.eq_ignore_ascii_case(from)),
        None if comic => plan::COMIC_SOURCES.iter().find_map(|format| present.iter().find(|f| f.format.eq_ignore_ascii_case(format))),
        None => plan::SOURCES.iter().find_map(|format| present.iter().find(|f| f.format.eq_ignore_ascii_case(format))),
    }
    .copied()
    .cloned()
    .ok_or_else(|| AppError::new("convertNoSource", card.files.iter().map(|f| f.format.as_str()).collect::<Vec<_>>().join(", ")))?;
    let from = source.format.to_uppercase();
    if comic && !plan::COMIC_SOURCES.contains(&from.as_str()) {
        return Err(AppError::new("convertNoSource", &from));
    }

    // made in the data folder, never half-written in the library
    let work = data.join(WORK_DIR).join(uuid::Uuid::new_v4().to_string());
    fs::create_dir_all(&work)?;
    let outcome = (|| -> AppResult<Done> {
        progress(0.0);
        let made = work.join(format!("book.{}", extension(&to)));
        let cover = fs::read(dir.join(COVER_FILE)).ok();
        // a reader that trips on a damaged file gives an error, never closes Armarius
        let source_path = own_file(&dir, &source.name).ok_or_else(|| AppError::new("convertNoSource", &from))?;
        let drawn_pages = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| make(&source_path, &from, &to, &made, &work, &card, cover, cancel, progress)))
            .map_err(|_| AppError::new("convertFailed", format!("the {from} file could not be read")))??;
        if !looks_like(&to, &made) {
            return Err(AppError::new("convertFailed", format!("the {to} file made cannot be read")));
        }
        let name = free_name(&dir, &bookfile::stem_of(&source_path), extension(&to));
        let target = dir.join(&name);
        card::backup(&dir, now, false)?;
        let (sha256, size) = copy_checked(&made, &target, cancel, &AtomicU64::new(0)).map_err(|e| AppError::new(if e == "cancelled" { "cancelled" } else { "convertFailed" }, e))?;
        let file = BookFile {
            name,
            format: to.clone(),
            size,
            sha256: Some(sha256),
            converted: Some(Converted { from: from.clone(), from_sha256: source.sha256.clone(), engine: engine_name(), date: card::iso(now) }),
        };
        card.files.push(file.clone());
        if let Err(e) = card.write(&dir) {
            let _ = fs::remove_file(&target);
            return Err(e);
        }
        index::refresh(library, data, id, &location.folder)?;
        progress(100.0);
        Ok(Done { book: id, file, drawn_pages })
    })();
    let _ = fs::remove_dir_all(&work);
    outcome
}

/// What converting several books did.
#[derive(serde::Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct EachConverted {
    /// The books given the format, as the index holds them now.
    pub changed: Vec<crate::calibre::Book>,
    /// The books that had the format already: left as they were.
    pub had: Vec<i64>,
    /// The books that could not be converted, and why.
    pub failed: Vec<EachFailed>,
    /// Stopped before the last book: the book being made then was not kept, those after not touched.
    pub stopped: bool,
}

/// Converts the books chosen into `to`, one after the other, each from its best file, as
/// `convert` does one. A book whose number no longer names the book chosen is not touched. Stopped
/// by `cancel`, between two books or within one (which is then not kept). `progress` gives the
/// books done before the one being made, how many there are, its title, and how far it is (0 to
/// 100).
#[allow(clippy::too_many_arguments)]
pub fn convert_each(library: &Path, data: &Path, books: &[Chosen], to: &str, now: i64, cancel: &AtomicBool, progress: &dyn Fn(usize, usize, &str, f32)) -> EachConverted {
    let mut done = EachConverted::default();
    let mut made = Vec::new();
    for (at, chosen) in books.iter().enumerate() {
        if cancel.load(Ordering::SeqCst) {
            done.stopped = true;
            break;
        }
        let named = index::by_id(data, chosen.id).ok().flatten().and_then(|location| Card::read(&library.join(&location.folder)).ok()).filter(|card| card.id == chosen.uuid);
        let Some(card) = named else {
            done.failed.push(EachFailed { id: chosen.id, error: AppError::new("bookNotInLibrary", chosen.id) });
            continue;
        };
        let title = card.title;
        progress(at, books.len(), &title, 0.0);
        match convert(library, data, chosen.id, None, to, now, cancel, &|percent| progress(at, books.len(), &title, percent)) {
            Ok(_) => made.push(chosen.id),
            Err(e) if e.code == "convertAlready" => done.had.push(chosen.id),
            Err(e) if e.code == "cancelled" => {
                done.stopped = true;
                break;
            }
            Err(error) => done.failed.push(EachFailed { id: chosen.id, error }),
        }
    }
    progress(made.len() + done.had.len() + done.failed.len(), books.len(), "", 100.0);
    // (in the order they were chosen; a book the index cannot give keeps its old line in the
    // window until the next answer)
    done.changed = index::books(data, &made).unwrap_or_default();
    done
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::bookfile::tests::{MORT_OPF, write_epub};
    use crate::folder::{self, add};
    use std::io::Write;

    /// An EPUB with a chapter of text in its spine.
    pub(crate) fn readable_epub(path: &Path) {
        titled_epub(path, "Mort");
    }

    /// The same book under another title: another file, not a copy of the first.
    pub(crate) fn titled_epub(path: &Path, title: &str) {
        let opf = MORT_OPF
            .replace("<dc:title>Mort</dc:title>", &format!("<dc:title>{title}</dc:title>"))
            .replace(
                "</manifest>",
                "</manifest>
  <spine><itemref idref=\"text\"/></spine>",
            )
            .replace("<item id=\"cover-img\" href=\"images/the%20cover.png\" media-type=\"image/png\"/>", "");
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
        zip.write_all(
            format!("<?xml version=\"1.0\" encoding=\"utf-8\"?><html xmlns=\"http://www.w3.org/1999/xhtml\"><head><title>Mort</title></head><body><h1>One</h1>{body}</body></html>").as_bytes(),
        )
        .unwrap();
        zip.finish().unwrap();
    }

    #[test]
    fn checks_what_was_made() {
        let dir = std::env::temp_dir().join(format!("armarius-convert-look-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let epub = dir.join("a.epub");
        write_epub(&epub, MORT_OPF, None);
        assert!(looks_like("EPUB", &epub));
        assert!(!looks_like("AZW3", &epub));
        let mut mobi = vec![0u8; 60];
        mobi.extend_from_slice(b"BOOKMOBI");
        fs::write(dir.join("a.azw3"), &mobi).unwrap();
        assert!(looks_like("AZW3", &dir.join("a.azw3")));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn names_never_take_an_existing_file() {
        let dir = std::env::temp_dir().join(format!("armarius-convert-names-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        assert_eq!(free_name(&dir, "Mort", "kepub.epub"), "Mort.kepub.epub");
        fs::write(dir.join("Mort.azw3"), b"x").unwrap();
        assert_eq!(free_name(&dir, "Mort", "azw3"), "Mort (2).azw3");
        fs::remove_dir_all(&dir).unwrap();
    }

    /// Books chosen converted one after the other: one that has the format is left as it is, one
    /// whose number names another book is not touched, the others are made in the order chosen;
    /// stopped before it starts, none is.
    #[test]
    fn converts_the_books_chosen_one_after_the_other() {
        let base = std::env::temp_dir().join(format!("armarius-convert-each-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (library, data, inbox) = (base.join("library"), base.join("data"), base.join("inbox"));
        fs::create_dir_all(&inbox).unwrap();
        folder::open(&data, &library, 0).unwrap();
        let files: Vec<_> = ["Mort", "Sourcery", "Eric"]
            .iter()
            .map(|name| {
                let dir = inbox.join(name);
                fs::create_dir_all(&dir).unwrap();
                let epub = dir.join(format!("{name}.epub"));
                titled_epub(&epub, name);
                epub
            })
            .collect();
        let added = add::add(&library, &data, &files, 1_700_000_000, |_, _| {}).unwrap();
        let chosen: Vec<Chosen> = added.books.iter().map(|b| Chosen { id: b.id, uuid: b.uuid.clone().unwrap() }).collect();
        assert_eq!(chosen.len(), 3);
        convert(&library, &data, chosen[0].id, None, "AZW3", 1_700_000_050, &AtomicBool::new(false), &|_| {}).unwrap();

        // stopped before it starts: nothing is made
        let stopped = convert_each(&library, &data, &chosen, "AZW3", 1_700_000_080, &AtomicBool::new(true), &|_, _, _, _| {});
        assert!(stopped.stopped && stopped.changed.is_empty() && stopped.had.is_empty());

        let mut asked = vec![chosen[0].clone(), Chosen { id: chosen[1].id, uuid: "another book".into() }, chosen[2].clone()];
        asked.push(chosen[1].clone());
        let told = std::cell::RefCell::new(Vec::new());
        let done = convert_each(&library, &data, &asked, "AZW3", 1_700_000_100, &AtomicBool::new(false), &|at, total, title, _| told.borrow_mut().push((at, total, title.to_string())));
        assert!(!done.stopped);
        assert_eq!(done.had, vec![chosen[0].id]);
        assert_eq!(done.failed.iter().map(|f| (f.id, f.error.code)).collect::<Vec<_>>(), vec![(chosen[1].id, "bookNotInLibrary")]);
        assert_eq!(done.changed.iter().map(|b| b.id).collect::<Vec<_>>(), vec![chosen[2].id, chosen[1].id]);
        assert!(done.changed.iter().all(|b| b.formats.iter().any(|f| f == "AZW3")), "{:?}", done.changed.iter().map(|b| &b.formats).collect::<Vec<_>>());
        // each book is said with its place and its title, and the end with all of them counted
        assert!(told.borrow().contains(&(2, 4, added.books[2].title.clone())));
        assert_eq!(told.borrow().last(), Some(&(4, 4, String::new())));
        let _ = fs::remove_dir_all(&base);
    }

    /// A CBR in a scratch library made into a CBZ: the same pictures in a zip next to the CBR,
    /// which is untouched; the card says what it was made from.
    #[test]
    fn makes_a_cbz_of_a_cbr_in_a_library() {
        let base = std::env::temp_dir().join(format!("armarius-convert-cbr-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (library, data, inbox) = (base.join("library"), base.join("data"), base.join("inbox"));
        fs::create_dir_all(&inbox).unwrap();
        folder::open(&data, &library, 0).unwrap();
        let cbr = inbox.join("Album.cbr");
        fs::write(&cbr, cbr::tests::rar_of(&[("Album/2.jpg", b"the second page"), ("Album/1.jpg", b"the first page")], false)).unwrap();
        let before = fs::read(&cbr).unwrap();
        let added = add::add(&library, &data, std::slice::from_ref(&cbr), 1_700_000_000, |_, _| {}).unwrap();
        let id = added.books[0].id;
        assert_eq!(added.books[0].formats, ["CBR"]);
        let done = convert(&library, &data, id, None, "CBZ", 1_700_000_100, &AtomicBool::new(false), &|_| {}).unwrap();
        assert_eq!((done.file.format.as_str(), done.drawn_pages), ("CBZ", 0));
        assert_eq!(done.file.converted.as_ref().unwrap().from, "CBR");
        let dir = library.join(index::by_id(&data, id).unwrap().unwrap().folder);
        assert!(done.file.name.ends_with(".cbz"), "{}", done.file.name);
        let mut zip = zip::ZipArchive::new(File::open(dir.join(&done.file.name)).unwrap()).unwrap();
        let mut first = Vec::new();
        zip.by_name("001.jpg").unwrap().read_to_end(&mut first).unwrap();
        assert_eq!((zip.len(), first.as_slice()), (2, b"the first page".as_slice()));
        let card = Card::read(&dir).unwrap();
        let original = card.files.iter().find(|f| f.format == "CBR").unwrap();
        assert_eq!(fs::read(dir.join(&original.name)).unwrap(), before);
        // the book has its CBZ: it is not made again, and nothing else is made of a comic
        assert_eq!(convert(&library, &data, id, Some("CBR"), "CBZ", 1_700_000_200, &AtomicBool::new(false), &|_| {}).unwrap_err().code, "convertAlready");
        assert_eq!(convert(&library, &data, id, None, "EPUB", 1_700_000_300, &AtomicBool::new(false), &|_| {}).unwrap_err().code, "convertNoSource");
        assert!(!data.join(WORK_DIR).read_dir().is_ok_and(|mut d| d.next().is_some()));
        index::close(&data);
        fs::remove_dir_all(&base).unwrap();
    }

    /// A real conversion into a scratch library: the new file is next to the old one, on the card
    /// with what it was made from, says what the card says, and the old file is untouched.
    #[test]
    fn converts_a_book_into_a_library() {
        let base = std::env::temp_dir().join(format!("armarius-convert-real-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (library, data, inbox) = (base.join("library"), base.join("data"), base.join("inbox"));
        fs::create_dir_all(&inbox).unwrap();
        folder::open(&data, &library, 0).unwrap();
        let epub = inbox.join("Mort.epub");
        readable_epub(&epub);
        let before = fs::read(&epub).unwrap();
        let added = add::add(&library, &data, std::slice::from_ref(&epub), 1_700_000_000, |_, _| {}).unwrap();
        let id = added.books[0].id;
        let told = std::cell::RefCell::new(Vec::new());
        let done = convert(&library, &data, id, None, "AZW3", 1_700_000_100, &AtomicBool::new(false), &|p| told.borrow_mut().push(p)).unwrap();
        assert_eq!(done.file.format, "AZW3");
        assert_eq!(told.borrow().last(), Some(&100.0));
        let converted = done.file.converted.as_ref().unwrap();
        assert_eq!((converted.from.as_str(), converted.engine.starts_with("Armarius ")), ("EPUB", true));
        let dir = library.join(index::by_id(&data, id).unwrap().unwrap().folder);
        let card = Card::read(&dir).unwrap();
        assert_eq!(card.files.len(), 2);
        assert!(looks_like("AZW3", &dir.join(&done.file.name)));
        let original = card.files.iter().find(|f| f.format == "EPUB").unwrap();
        assert_eq!(fs::read(dir.join(&original.name)).unwrap(), before);
        // a format the book has is not made again
        let again = convert(&library, &data, id, None, "AZW3", 1_700_000_200, &AtomicBool::new(false), &|_| {});
        assert_eq!(again.unwrap_err().code, "convertAlready");
        // KEPUB keeps its double extension and the Kobo's marks
        let kepub = convert(&library, &data, id, Some("EPUB"), "KEPUB", 1_700_000_300, &AtomicBool::new(false), &|_| {}).unwrap();
        assert!(kepub.file.name.ends_with(".kepub.epub"), "{}", kepub.file.name);
        assert_eq!(bookfile::format_of(&dir.join(&kepub.file.name)).unwrap().0, "KEPUB");
        // an EPUB made from the AZW3 alone has the text, and says what the card says
        fs::remove_file(dir.join(&original.name)).unwrap();
        let back = convert(&library, &data, id, Some("AZW3"), "EPUB", 1_700_000_400, &AtomicBool::new(false), &|_| {}).unwrap();
        let read = Book::read_epub(&dir.join(&back.file.name)).unwrap();
        assert_eq!(read.meta.title, "Mort");
        assert_eq!(read.meta.authors, ["Terry Pratchett"]);
        assert_eq!(read.plain_text().matches("Death rode out of the morning mist.").count(), 40);
        // a CBZ is made from a PDF's pictures only
        let comic = convert(&library, &data, id, None, "CBZ", 1_700_000_500, &AtomicBool::new(false), &|_| {});
        assert_eq!(comic.unwrap_err().code, "convertNoSource");
        let comic = convert(&library, &data, id, Some("AZW3"), "CBZ", 1_700_000_500, &AtomicBool::new(false), &|_| {});
        assert_eq!(comic.unwrap_err().code, "convertNoSource");
        assert!(!data.join(WORK_DIR).read_dir().is_ok_and(|mut d| d.next().is_some()));
        index::close(&data);
        fs::remove_dir_all(&base).unwrap();
    }
}
