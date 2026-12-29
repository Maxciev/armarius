//! Reading a book inside Armarius: the books open in tabs, the place reached in each, and how
//! the page looks. All of it is kept in Armarius's data folder (`reading.json`), on this
//! computer: closing Armarius and coming back days later finds every tab at its page.
//!
//! The places are written in the library too, for the user's other computers
//! (`folder::computers`), but never by a reader who waits for it: thirty seconds after one changed
//! at most, when a tab is closed or left, and when Armarius is closed (`ToLibrary`). A library
//! that cannot be written takes nothing from the reader: the place is in `reading.json`.
//!
//! The rest of the library is only read here (the file of a book); what a book's card says about
//! reading ("reading", "read") is written by `folder::edit::mark_reading`.

use crate::error::{AppError, AppResult};
use crate::folder::card::{self, BookFile, own_file};
use crate::folder::computers::Other;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

/// Where the reader is in one book.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Place {
    /// The format read ("EPUB"): a place is exact in the file it was taken in.
    pub format: String,
    /// The exact place in that file, as the reading engine names it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cfi: Option<String>,
    /// The part of the book before that place, 0 to 1: holds in any format of the book.
    pub fraction: f64,
    /// When the book was last read (ISO).
    pub at: String,
    /// The person reading; None is the library's first.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
}

/// What Armarius remembers about reading, from one opening to the next.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Memory {
    /// The books open in tabs (their cards' ids), in the order of the tabs.
    pub tabs: Vec<String>,
    /// The tab shown when Armarius was closed; absent when it was the library.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active: Option<String>,
    /// Book (its card's id) → the place reached. Kept when a tab is closed.
    pub places: BTreeMap<String, Place>,
    /// How the page looks (paper, size of the text…): the interface's own words.
    pub look: serde_json::Value,
    /// Book (its card's id) → what "Display" chose for that book alone (`BookLook`). Kept as it
    /// is written: a choice of a later version is no reason not to read the rest.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub books: BTreeMap<String, serde_json::Value>,
}

/// One page or two; `Auto` as the window's width allows.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Pages {
    One,
    Two,
    Auto,
}

/// Which way the pages turn.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Direction {
    Ltr,
    Rtl,
}

/// How large a page that does not flow is drawn.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(untagged)]
pub enum Fit {
    To(FitTo),
    Times(f64),
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum FitTo {
    Page,
    Width,
}

/// What the display is for one book, where it is not as for the others.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct BookLook {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pages: Option<Pages>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub direction: Option<Direction>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fit: Option<Fit>,
}

/// One change at a time: two tabs saving their place must not undo each other.
static WRITING: Mutex<()> = Mutex::new(());

fn path(data: &Path) -> PathBuf {
    data.join("reading.json")
}

/// What was remembered; nothing when Armarius never read a book, or cannot read its notes.
pub fn load(data: &Path) -> Memory {
    fs::read_to_string(path(data)).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

fn change(data: &Path, with: impl FnOnce(&mut Memory)) -> AppResult<()> {
    let _guard = WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut memory = load(data);
    let before = memory.clone();
    with(&mut memory);
    if memory != before {
        fs::create_dir_all(data)?;
        card::write_json(&path(data), &memory)?;
    }
    Ok(())
}

/// The tabs as they are now, and the one shown.
pub fn save_tabs(data: &Path, tabs: Vec<String>, active: Option<String>) -> AppResult<()> {
    change(data, |memory| {
        memory.active = active.filter(|book| tabs.contains(book));
        memory.tabs = tabs;
    })
}

/// The place reached in a book.
pub fn save_place(data: &Path, book: &str, mut place: Place, now: i64) -> AppResult<()> {
    if book.is_empty() || !place.fraction.is_finite() {
        return Err(AppError::new("internal", "reading place"));
    }
    place.fraction = place.fraction.clamp(0.0, 1.0);
    place.at = card::iso(now);
    change(data, |memory| {
        memory.places.insert(book.to_string(), place);
    })
}

/// What "Display" chose for this book; a choice of nothing gives the book the look of the others.
pub fn save_book(data: &Path, book: &str, look: &BookLook) -> AppResult<()> {
    if book.is_empty() || matches!(look.fit, Some(Fit::Times(times)) if !(times.is_finite() && times > 0.0)) {
        return Err(AppError::new("internal", "a book's own display"));
    }
    let said = serde_json::to_value(look).map_err(|e| AppError::new("internal", e))?;
    change(data, |memory| {
        if *look == BookLook::default() {
            memory.books.remove(book);
        } else {
            memory.books.insert(book.to_string(), said);
        }
    })
}

pub fn save_look(data: &Path, look: serde_json::Value) -> AppResult<()> {
    change(data, |memory| memory.look = look)
}

// ---------------------------------------------------------------- With the other computers

/// A place as the window has it: the latest any computer reached.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Reached {
    #[serde(flatten)]
    pub place: Place,
    /// The name of the computer that left it, when it is not this one.
    pub from: Option<String>,
    /// The place this computer had, when `from` is another.
    pub here: Option<Place>,
}

/// `Memory`, its places being those of all the library's computers.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Everywhere {
    pub tabs: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active: Option<String>,
    pub places: BTreeMap<String, Reached>,
    pub look: serde_json::Value,
    pub books: BTreeMap<String, serde_json::Value>,
}

/// A place another computer dates further than this after now was dated by a clock that is wrong:
/// it would be the latest for good, and is not looked at.
const AHEAD: i64 = 86_400;

/// This computer's memory with the places the others left (`folder::computers::others`): for each
/// book the latest, this computer's own where two are of the same second.
pub fn everywhere(memory: Memory, others: &[Other], now: i64) -> Everywhere {
    let mut places: BTreeMap<String, Reached> = memory.places.into_iter().map(|(book, place)| (book, Reached { place, from: None, here: None })).collect();
    let when = |place: &Place| card::secs_of(&place.at);
    for other in others {
        for (book, place) in &other.places {
            let Some(at) = when(place).filter(|at| *at <= now.saturating_add(AHEAD)) else { continue };
            if !place.fraction.is_finite() || places.get(book).is_some_and(|kept| when(&kept.place).is_some_and(|kept| kept >= at && kept <= now.saturating_add(AHEAD))) {
                continue;
            }
            let here = places.remove(book).and_then(|kept| if kept.from.is_none() { Some(kept.place) } else { kept.here });
            let place = Place { fraction: place.fraction.clamp(0.0, 1.0), ..place.clone() };
            places.insert(book.clone(), Reached { place, from: Some(other.name.clone()), here });
        }
    }
    Everywhere { tabs: memory.tabs, active: memory.active, places, look: memory.look, books: memory.books }
}

/// How long a place changed waits at most before it is written in the library.
pub const TO_LIBRARY: Duration = Duration::from_secs(30);

/// Whether a place changed since the places were last written in the library.
#[derive(Default)]
pub struct ToLibrary {
    changed: AtomicBool,
    /// Someone waits `TO_LIBRARY` to write them.
    awaited: AtomicBool,
    /// The last writing failed: said once in the journal of faults, not every thirty seconds.
    failed: AtomicBool,
    writing: Mutex<()>,
}

impl ToLibrary {
    /// A place changed. True when nobody waits to write it yet: the caller does, and calls `due`.
    pub fn changed(&self) -> bool {
        self.changed.store(true, Ordering::SeqCst);
        !self.awaited.swap(true, Ordering::SeqCst)
    }

    /// The wait is over: the next change starts another.
    pub fn due(&self) {
        self.awaited.store(false, Ordering::SeqCst);
    }

    /// Writes with `write` if a place changed since the last time. What failed is to be written
    /// again; the error is given the first time only, until a writing succeeds.
    pub fn flush(&self, write: impl FnOnce() -> AppResult<()>) -> AppResult<()> {
        let _one = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        if !self.changed.swap(false, Ordering::SeqCst) {
            return Ok(());
        }
        match write() {
            Ok(()) => {
                self.failed.store(false, Ordering::SeqCst);
                Ok(())
            }
            Err(error) => {
                self.changed.store(true, Ordering::SeqCst);
                if self.failed.swap(true, Ordering::SeqCst) { Ok(()) } else { Err(error) }
            }
        }
    }
}

/// The book's file in this format, and where it is: only one of the book's own folder.
fn own<'a>(folder: &Path, files: &'a [BookFile], format: &str) -> AppResult<(&'a BookFile, PathBuf)> {
    let found = files.iter().find(|f| f.format.eq_ignore_ascii_case(format)).ok_or_else(|| AppError::new("bookFileMissing", format))?;
    let path = own_file(folder, &found.name).ok_or_else(|| AppError::new("bookFileMissing", &found.name))?;
    Ok((found, path))
}

/// What a book's file says of the way it is to be shown.
#[derive(Serialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Hints {
    pub direction: Option<Direction>,
}

/// What the book's file in this format says of it: which way a comic turns (`bookfile::comic`). A
/// file of another kind says nothing here: the reading engine reads what it says itself.
pub fn hints(folder: &Path, files: &[BookFile], format: &str) -> AppResult<Hints> {
    let (found, path) = own(folder, files, format)?;
    let comic = ["CBZ", "CBR"].iter().any(|kind| found.format.eq_ignore_ascii_case(kind));
    Ok(Hints { direction: if comic { crate::bookfile::comic::direction(&path) } else { None } })
}

/// The bytes of the book's file in this format, for the reading engine. `files` are those the
/// book's card names; only a file of the book's own folder is ever read (`card::own_file`).
///
/// A CBR is the one file not given as it is: the engine opens a zip of pictures and no RAR, so
/// it gets the comic's pictures, byte for byte and in the order of the pages, in a zip made in
/// memory (`convert::cbr`). Nothing is written, in the library or elsewhere.
pub fn file(folder: &Path, files: &[BookFile], format: &str) -> AppResult<Vec<u8>> {
    let (found, path) = own(folder, files, format)?;
    if found.format.eq_ignore_ascii_case("CBR") {
        // (said as a comic that cannot be read, not as a conversion that failed)
        return crate::convert::cbr::pages_of(&path).map_err(|e| if e.code == "convertFailed" { AppError::new("comicUnread", e.detail) } else { e });
    }
    fs::read(path).map_err(|e| AppError::new("bookFileMissing", format!("{}: {e}", found.name)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("armarius-reading-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn remembers_tabs_places_and_look() {
        let data = scratch("memory");
        assert_eq!(load(&data), Memory::default());

        save_tabs(&data, vec!["a".into(), "b".into()], Some("b".into())).unwrap();
        save_place(&data, "b", Place { format: "EPUB".into(), cfi: Some("epubcfi(/6/4!/4/2)".into()), fraction: 0.42, ..Default::default() }, 1_795_000_000).unwrap();
        save_look(&data, serde_json::json!({ "paper": "eink", "size": 110 })).unwrap();

        let memory = load(&data);
        assert_eq!(memory.tabs, ["a", "b"]);
        assert_eq!(memory.active.as_deref(), Some("b"));
        let place = &memory.places["b"];
        assert_eq!((place.format.as_str(), place.cfi.as_deref(), place.fraction), ("EPUB", Some("epubcfi(/6/4!/4/2)"), 0.42));
        assert!(place.at.starts_with("20"));
        assert_eq!(memory.look["size"], 110);

        // a tab closed: its place stays, for the day the book is opened again
        save_tabs(&data, vec!["a".into()], Some("b".into())).unwrap();
        let memory = load(&data);
        assert_eq!(memory.tabs, ["a"]);
        assert_eq!(memory.active, None);
        assert!(memory.places.contains_key("b"));

        // a place that is no number is refused, one out of bounds is brought back
        assert!(save_place(&data, "a", Place { fraction: f64::NAN, ..Default::default() }, 1).is_err());
        save_place(&data, "a", Place { fraction: 7.0, ..Default::default() }, 1).unwrap();
        assert_eq!(load(&data).places["a"].fraction, 1.0);

        // notes that cannot be read are no reason to fail: reading starts afresh
        fs::write(path(&data), "{ not json").unwrap();
        assert_eq!(load(&data), Memory::default());
        let _ = fs::remove_dir_all(&data);
    }

    #[test]
    fn a_book_keeps_a_display_of_its_own() {
        let data = scratch("book-look");
        let said = |text: &str| serde_json::from_str::<BookLook>(text);
        let look = said(r#"{ "pages": "two", "direction": "rtl", "fit": "width" }"#).unwrap();
        assert_eq!(look, BookLook { pages: Some(Pages::Two), direction: Some(Direction::Rtl), fit: Some(Fit::To(FitTo::Width)) });
        save_book(&data, "a", &look).unwrap();
        save_book(&data, "b", &said(r#"{ "fit": 1.5 }"#).unwrap()).unwrap();
        assert_eq!(load(&data).books["a"], serde_json::json!({ "pages": "two", "direction": "rtl", "fit": "width" }));
        assert_eq!(load(&data).books["b"], serde_json::json!({ "fit": 1.5 }));
        // nothing chosen: as the other books
        save_book(&data, "a", &BookLook::default()).unwrap();
        assert!(!load(&data).books.contains_key("a"));
        assert!(said(r#"{ "pages": "three" }"#).is_err() && said(r#"{ "fit": "none" }"#).is_err());
        assert!(save_book(&data, "a", &BookLook { fit: Some(Fit::Times(0.0)), ..Default::default() }).is_err());
        assert!(save_book(&data, "", &look).is_err());

        // a choice of a later version does not make the rest unreadable, and is kept
        fs::write(path(&data), r#"{ "tabs": ["a"], "books": { "c": { "pages": "four" } } }"#).unwrap();
        save_book(&data, "a", &look).unwrap();
        let memory = load(&data);
        assert_eq!((memory.tabs.len(), &memory.books["c"]["pages"]), (1, &serde_json::json!("four")));
        let _ = fs::remove_dir_all(&data);
    }

    #[test]
    fn places_go_to_the_library_when_one_changed_and_once() {
        let to = ToLibrary::default();
        let wrote = std::cell::Cell::new(0);
        let write = || {
            wrote.set(wrote.get() + 1);
            Ok(())
        };
        to.flush(write).unwrap();
        assert_eq!(wrote.get(), 0, "no place changed");
        // many places in one wait are one writing
        assert!(to.changed(), "the first starts the wait");
        assert!(!to.changed() && !to.changed());
        to.due();
        to.flush(write).unwrap();
        to.flush(write).unwrap();
        assert_eq!(wrote.get(), 1);
        // a writing before the end of the wait (a tab closed) leaves the wait nothing to write
        assert!(to.changed());
        to.flush(write).unwrap();
        to.due();
        to.flush(write).unwrap();
        assert_eq!(wrote.get(), 2);
        // one that fails is said once, and tried again until it succeeds
        assert!(to.changed());
        let refuse = || Err(AppError::io("read only"));
        assert!(to.flush(refuse).is_err());
        assert!(to.flush(refuse).is_ok());
        to.flush(write).unwrap();
        to.flush(write).unwrap();
        assert_eq!(wrote.get(), 3);
        to.changed();
        assert!(to.flush(refuse).is_err(), "said again after a success");
    }

    #[test]
    fn reads_only_a_file_of_the_book() {
        let dir = scratch("file");
        fs::write(dir.join("Mort.epub"), b"epub").unwrap();
        fs::write(dir.join("secret.txt"), b"no").unwrap();
        let book = dir.join("book");
        fs::create_dir_all(&book).unwrap();
        fs::write(book.join("Mort.epub"), b"the book").unwrap();
        let files = vec![
            BookFile { name: "Mort.epub".into(), format: "EPUB".into(), size: 8, sha256: None, converted: None },
            BookFile { name: "../secret.txt".into(), format: "MOBI".into(), size: 2, sha256: None, converted: None },
            BookFile { name: "gone.fb2".into(), format: "FB2".into(), size: 2, sha256: None, converted: None },
        ];
        assert_eq!(file(&book, &files, "epub").unwrap(), b"the book");
        assert_eq!(file(&book, &files, "MOBI").unwrap_err().code, "bookFileMissing");
        assert_eq!(file(&book, &files, "FB2").unwrap_err().code, "bookFileMissing");
        assert_eq!(file(&book, &files, "AZW3").unwrap_err().code, "bookFileMissing");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_book_has_a_display_of_its_own() {
        let data = scratch("books");
        save_look(&data, serde_json::json!({ "paper": "eink" })).unwrap();
        let said = |text: &str| serde_json::from_str::<BookLook>(text);
        let look = said(r#"{ "pages": "two", "direction": "rtl", "fit": "width" }"#).unwrap();
        assert_eq!(look, BookLook { pages: Some(Pages::Two), direction: Some(Direction::Rtl), fit: Some(Fit::To(FitTo::Width)) });
        save_book(&data, "a", &look).unwrap();
        save_book(&data, "b", &said(r#"{ "fit": 1.5 }"#).unwrap()).unwrap();
        assert_eq!(load(&data).books["a"], serde_json::json!({ "pages": "two", "direction": "rtl", "fit": "width" }));
        assert_eq!(load(&data).books["b"], serde_json::json!({ "fit": 1.5 }));
        // nothing chosen: as the other books
        save_book(&data, "a", &BookLook::default()).unwrap();
        assert!(!load(&data).books.contains_key("a"));
        // what is no size is refused, and so is what the window never says
        assert!(save_book(&data, "a", &BookLook { fit: Some(Fit::Times(0.0)), ..Default::default() }).is_err());
        assert!(save_book(&data, "", &look).is_err());
        assert!(said(r#"{ "pages": "four" }"#).is_err());
        // a choice this version does not know is kept as it is, with the rest
        fs::write(path(&data), r#"{ "tabs": ["a"], "books": { "c": { "pages": "four" } } }"#).unwrap();
        save_book(&data, "a", &look).unwrap();
        let memory = load(&data);
        assert_eq!((memory.tabs.len(), &memory.books["c"]["pages"]), (1, &serde_json::json!("four")));
        let _ = fs::remove_dir_all(&data);
    }

    #[test]
    fn a_comic_alone_says_which_way_it_turns() {
        use crate::convert::cbr::tests::zip_of;
        let book = scratch("hints");
        let manga = zip_of(&[("1.jpg", b"a page"), ("ComicInfo.xml", b"<ComicInfo><Manga>YesAndRightToLeft</Manga></ComicInfo>")]);
        for name in ["Manga.cbz", "Manga.epub"] {
            fs::write(book.join(name), &manga).unwrap();
        }
        let named = |name: &str, format: &str| vec![BookFile { name: name.into(), format: format.into(), size: 1, sha256: None, converted: None }];
        let said = hints(&book, &named("Manga.cbz", "CBZ"), "cbz").unwrap();
        assert_eq!(serde_json::to_value(said).unwrap(), serde_json::json!({ "direction": "rtl" }));
        assert_eq!(serde_json::to_value(hints(&book, &named("Manga.epub", "EPUB"), "EPUB").unwrap()).unwrap(), serde_json::json!({ "direction": null }));
        assert_eq!(hints(&book, &named("Manga.cbz", "CBZ"), "CBR").unwrap_err().code, "bookFileMissing");
        assert_eq!(hints(&book, &named("../Manga.cbz", "CBZ"), "CBZ").unwrap_err().code, "bookFileMissing");
        let _ = fs::remove_dir_all(&book);
    }

    #[test]
    fn a_cbr_is_given_as_the_zip_of_its_pictures() {
        use crate::convert::cbr::tests::rar_of;
        use std::io::Read;
        let book = scratch("cbr");
        let pages: [(&str, &[u8]); 4] =
            [("Album/page10.jpg", b"the tenth page"), ("Album/page2.jpg", b"the second page"), ("Album/Page1.png", b"the first page"), ("Album/Thumbs.db", b"a system's file")];
        let cbr = rar_of(&pages, false);
        fs::write(book.join("Album.cbr"), &cbr).unwrap();
        fs::write(book.join("Locked.cbr"), rar_of(&pages, true)).unwrap();
        fs::write(book.join("Words.cbr"), b"not an archive at all").unwrap();
        let named = |name: &str, format: &str| vec![BookFile { name: name.into(), format: format.into(), size: 1, sha256: None, converted: None }];

        // the pictures as they are, in the order of the pages, under names every engine sorts right
        let given = file(&book, &named("Album.cbr", "CBR"), "cbr").unwrap();
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(given)).unwrap();
        let read: Vec<(String, Vec<u8>)> = (0..zip.len())
            .map(|i| {
                let mut entry = zip.by_index(i).unwrap();
                let mut bytes = Vec::new();
                entry.read_to_end(&mut bytes).unwrap();
                (entry.name().unwrap().to_string(), bytes)
            })
            .collect();
        let read: Vec<(&str, &[u8])> = read.iter().map(|(name, bytes)| (name.as_str(), bytes.as_slice())).collect();
        assert_eq!(read, [("001.png", pages[2].1), ("002.jpg", pages[1].1), ("003.jpg", pages[0].1)]);
        // nothing was written beside the CBR, which is as it was
        assert_eq!(fs::read_dir(&book).unwrap().count(), 3);
        assert_eq!(fs::read(book.join("Album.cbr")).unwrap(), cbr);

        // what cannot be read says why, as a comic and not as a conversion
        let locked = file(&book, &named("Locked.cbr", "CBR"), "CBR").unwrap_err();
        assert_eq!(locked.code, "comicUnread");
        assert!(locked.detail.contains("password"), "{}", locked.detail);
        assert_eq!(file(&book, &named("Words.cbr", "CBR"), "CBR").unwrap_err().code, "comicUnread");
        assert_eq!(file(&book, &named("gone.cbr", "CBR"), "CBR").unwrap_err().code, "bookFileMissing");
        // a file of another format named like a comic's is given as it is
        assert_eq!(file(&book, &named("Words.cbr", "EPUB"), "EPUB").unwrap(), b"not an archive at all");
        let _ = fs::remove_dir_all(&book);
    }
}
