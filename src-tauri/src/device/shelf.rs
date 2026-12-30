//! What a reader holds, whoever put it there, and what the library remembers of it.
//!
//! Three lists are read on the reader, none is written:
//! - Armarius's own (`Armarius/armarius.json`): the books it sent;
//! - calibre's (`metadata.calibre` at the reader's root): the books calibre sent, each with the
//!   identity (uuid) it has in the library, which a library taken over from calibre keeps;
//! - on a Kobo, the reader's own database (`.kobo/KoboReader.sqlite`, read from a copy): every
//!   book put on it by hand or by a program, with its title as the reader shows it, and whether it
//!   was read;
//! - on any reader, the files KOReader keeps for each book opened with it (see `koreader`): how
//!   far it was read, and the stars given.
//!
//! A book of the reader is tied to a book of the library by that identity, else by its title and
//! author. For a book tied that way, Armarius says what the library has changed since the copy
//! was made (title, author, series, cover), so that it can be sent again in its place.
//!
//! The library remembers what each reader held the last time it was seen
//! (`.armarius/readers/<reader>.json` in the library folder, one file per reader, so that every
//! computer sharing the library knows it): which books are on which reader can then be shown
//! without the reader.

use super::kobo_sync::{self, Sync};
use super::store::{self, Store};
use super::{Device, by_mail, kindle, koreader, manifest_on, profile};
use crate::bookfile;
use crate::calibre::Book;
use crate::error::{AppError, AppResult};
use crate::folder::add::{self, AddReport};
use crate::folder::card::{self, Card, Open, Reading, write_json};
use crate::folder::marks::{self, Held, Holds};
use crate::folder::people::{self, Whose};
use crate::folder::{days, index, lock, shelves};
use crate::titles;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

pub(crate) const READERS_DIR: &str = ".armarius/readers";
const KOBO_PREFIX: &str = "file:///mnt/onboard/";

/// What the reader says about the reading of a book.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ReadState {
    /// "reading", "read", or "aside" (KOReader's "abandoned").
    pub status: &'static str,
    /// Part read, 0 to 100.
    pub percent: Option<u8>,
    /// When it was last opened (ISO).
    pub date: Option<String>,
}

/// One book found on a reader.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ReaderBook {
    /// Path of the file on the reader, relative to its root, with `/`.
    pub path: String,
    pub title: String,
    pub authors: Vec<String>,
    /// The book of the library it is (index id), when Armarius recognises it.
    pub book: Option<i64>,
    /// Who put it there: "armarius", "calibre" or "other".
    pub source: &'static str,
    pub read: Option<ReadState>,
    /// Stars given on the reader (KOReader), 1 to 5.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rating: Option<u8>,
    /// What the reader does not say as the library does: "title", "authors", "series", "cover",
    /// "summary" (the reader has none), "read" (read in the library, not begun on the reader).
    pub outdated: Vec<&'static str>,
    /// The series and the number in it, as the reader's lists say, else as the library does.
    pub series: Option<String>,
    pub series_index: Option<f64>,
    /// "EPUB", "KEPUB", "AZW3"…, from the file's name; empty for a name Armarius does not know.
    pub format: String,
    /// The file's size in bytes, when the reader says it.
    pub size: Option<u64>,
    /// The reader's own database knows this file (a Kobo that has taken the book in).
    #[serde(skip)]
    pub in_database: bool,
}

impl ReaderBook {
    /// A book found on the reader, before its format and size are looked at.
    fn found(path: String, title: String, authors: Vec<String>, book: Option<i64>, source: &'static str, series: Option<(String, Option<f64>)>) -> Self {
        let (series, series_index) = split_series(series);
        ReaderBook { path, title, authors, book, source, read: None, rating: None, outdated: Vec::new(), series, series_index, format: String::new(), size: None, in_database: false }
    }

    /// Takes the series another list gives, when none was known.
    fn take_series(&mut self, series: Option<(String, Option<f64>)>) {
        if self.series.is_none() {
            (self.series, self.series_index) = split_series(series);
        }
    }
}

fn split_series(series: Option<(String, Option<f64>)>) -> (Option<String>, Option<f64>) {
    series.map_or((None, None), |(name, index)| (Some(name), index))
}

// ---------------------------------------------------------------- calibre's list

struct CalibreEntry {
    path: String,
    uuid: String,
    title: String,
    authors: Vec<String>,
    series: Option<(String, Option<f64>)>,
}

fn text(value: &serde_json::Value, key: &str) -> String {
    value[key].as_str().unwrap_or("").trim().to_string()
}

/// The books calibre says it put on this reader (`metadata.calibre`).
fn calibre_list(store: &Store) -> Vec<CalibreEntry> {
    let Some(bytes) = store.read("metadata.calibre") else { return Vec::new() };
    let Ok(serde_json::Value::Array(entries)) = serde_json::from_slice::<serde_json::Value>(&bytes) else { return Vec::new() };
    entries
        .iter()
        .filter_map(|e| {
            let path = text(e, "lpath").replace('\\', "/");
            (!path.is_empty()).then(|| CalibreEntry {
                path,
                uuid: text(e, "uuid"),
                title: text(e, "title"),
                authors: e["authors"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).map(str::to_string).collect()).unwrap_or_default(),
                series: Some(text(e, "series")).filter(|s| !s.is_empty()).map(|s| (s, e["series_index"].as_f64())),
            })
        })
        .collect()
}

/// Where calibre put each book of the library on this reader: identity → path.
pub(super) fn calibre_paths(store: &Store) -> HashMap<String, String> {
    calibre_list(store).into_iter().filter(|e| !e.uuid.is_empty()).map(|e| (e.uuid, e.path)).collect()
}

// ---------------------------------------------------------------- the Kobo's own database

struct KoboRow {
    path: String,
    title: String,
    author: String,
    series: Option<(String, Option<f64>)>,
    read: Option<ReadState>,
    /// The reader shows a summary for the book.
    has_description: bool,
}

/// The books a Kobo holds besides those bought in its store, as its own database lists them.
/// The database is read from a copy: the reader's file is never opened by a database engine.
fn kobo_rows(root: &Path) -> Vec<KoboRow> {
    let source = root.join(".kobo").join("KoboReader.sqlite");
    if !source.is_file() {
        return Vec::new();
    }
    let copy = std::env::temp_dir().join(format!("armarius-kobo-{}-{}.sqlite", std::process::id(), uuid::Uuid::new_v4()));
    let rows = fs::copy(&source, &copy).ok().and_then(|_| read_kobo(&copy).ok()).unwrap_or_default();
    for leftover in [copy.clone(), PathBuf::from(format!("{}-wal", copy.display())), PathBuf::from(format!("{}-shm", copy.display()))] {
        let _ = fs::remove_file(leftover);
    }
    rows
}

fn read_kobo(db: &Path) -> Result<Vec<KoboRow>, rusqlite::Error> {
    let conn = crate::calibre::open_read_only(db).map_err(|_| rusqlite::Error::InvalidQuery)?;
    // older readers have no series columns
    let columns: Vec<String> = conn.prepare("PRAGMA table_info(content)")?.query_map([], |r| r.get::<_, String>(1))?.flatten().collect();
    let series = if columns.iter().any(|c| c == "Series") && columns.iter().any(|c| c == "SeriesNumber") { "Series, SeriesNumber" } else { "NULL, NULL" };
    let described = if columns.iter().any(|c| c == "Description") { "Description IS NOT NULL AND Description <> ''" } else { "1" };
    let sql = format!("SELECT ContentID, Title, Attribution, ReadStatus, ___PercentRead, DateLastRead, {series}, {described} FROM content WHERE ContentType = 6 AND ContentID LIKE '{KOBO_PREFIX}%'");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], |r| {
        let id: String = r.get(0)?;
        let status: i64 = r.get::<_, Option<i64>>(3)?.unwrap_or(0);
        let percent = r.get::<_, Option<i64>>(4)?.map(|p| p.clamp(0, 100) as u8);
        let date: Option<String> = r.get::<_, Option<String>>(5)?.filter(|d| !d.is_empty());
        let series_name: Option<String> = r.get::<_, Option<String>>(6)?.filter(|s| !s.trim().is_empty());
        // the number is kept as text ("2", "2.5")
        let series_number = r.get::<_, Option<String>>(7).ok().flatten().and_then(|n| n.trim().parse::<f64>().ok());
        Ok(KoboRow {
            path: id[KOBO_PREFIX.len()..].to_string(),
            title: r.get::<_, Option<String>>(1)?.unwrap_or_default().trim().to_string(),
            author: r.get::<_, Option<String>>(2)?.unwrap_or_default().trim().to_string(),
            series: series_name.map(|name| (name.trim().to_string(), series_number)),
            read: match status {
                1 => Some(ReadState { status: "reading", percent, date }),
                2 => Some(ReadState { status: "read", percent, date }),
                _ => None,
            },
            has_description: r.get::<_, Option<bool>>(8)?.unwrap_or(true),
        })
    })?;
    Ok(rows.flatten().collect())
}

/// Of two things said about the reading of a book (by the reader's database, by KOReader), the
/// one further on: read before being read, then the one said last.
fn further(a: Option<ReadState>, b: Option<ReadState>) -> Option<ReadState> {
    match (a, b) {
        (None, x) | (x, None) => x,
        (Some(a), Some(b)) => {
            let finished = |r: &ReadState| r.status == "read";
            Some(if finished(&a) != finished(&b) {
                if finished(&a) { a } else { b }
            } else if b.date > a.date {
                b
            } else {
                a
            })
        }
    }
}

// ---------------------------------------------------------------- tying to the library

/// Title and author as one key, for books that carry no identity.
fn key(title: &str, author: &str) -> String {
    format!("{}|{}", titles::norm(&titles::strip_bracket_number(title)), titles::norm(author))
}

struct Library {
    books: HashMap<i64, Book>,
    by_uuid: HashMap<String, i64>,
    /// Title and author → the book, when only one book answers to them.
    by_name: HashMap<String, Option<i64>>,
}

impl Library {
    /// The library, with the reading of whose the reader is.
    fn load(library: &Path, data: &Path, whose: &Whose) -> AppResult<Library> {
        let mut books = index::load(data)?;
        index::said_by(library, data, whose, &mut books)?;
        let mut by_uuid = HashMap::new();
        let mut by_name: HashMap<String, Option<i64>> = HashMap::new();
        for book in &books {
            if let Some(uuid) = &book.uuid {
                by_uuid.insert(uuid.clone(), book.id);
            }
            for author in &book.authors {
                by_name.entry(key(&book.title, author)).and_modify(|seen| *seen = None).or_insert(Some(book.id));
            }
        }
        Ok(Library { books: books.into_iter().map(|b| (b.id, b)).collect(), by_uuid, by_name })
    }

    fn named(&self, title: &str, authors: &[String]) -> Option<i64> {
        authors.iter().find_map(|author| self.by_name.get(&key(title, author)).copied().flatten())
    }
}

/// "A, B & C" as the reader writes several authors → the names.
fn split_authors(text: &str) -> Vec<String> {
    text.split([',', '&', ';']).map(|a| a.trim().to_string()).filter(|a| !a.is_empty()).collect()
}

/// What the reader's copy says that the library no longer says. `shown`: this is what the
/// reader itself shows (its database), so a series it does not show at all is a difference too.
fn differences(book: &Book, title: &str, authors: &[String], series: &Option<(String, Option<f64>)>, shown: bool) -> Vec<&'static str> {
    let mut out = Vec::new();
    if !title.is_empty() && title.trim() != book.title.trim() {
        out.push("title");
    }
    // the reader may name only the first of several authors: another person altogether is a change
    if let Some(first) = authors.first()
        && !book.authors.iter().any(|a| titles::norm(a) == titles::norm(first))
    {
        out.push("authors");
    }
    if let (Some((name, number)), Some(mine)) = (series, &book.series) {
        let same_number = number.is_none_or(|n| book.series_index.is_some_and(|mine| (n - mine).abs() < 0.001));
        if titles::norm(name) != titles::norm(mine) || !same_number {
            out.push("series");
        }
    } else if shown && series.is_none() && book.series.is_some() {
        out.push("series");
    }
    out
}

/// What a Kobo shows for a book of the library, against what the library says.
fn kobo_differences(book: &Book, row: &KoboRow, authors: &[String]) -> Vec<&'static str> {
    let mut out = differences(book, &row.title, authors, &row.series, true);
    // an author's name written with a comma ("Erikson, Steven") is one name, not two
    if titles::norm(&row.author) == titles::norm(&book.authors.join(" & ")) {
        out.retain(|what| *what != "authors");
    }
    if !row.has_description && book.has_comments {
        out.push("summary");
    }
    // read in the library, not even begun on the reader (a book being read again is left alone)
    if book.read.as_deref() == Some("read") && row.read.is_none() {
        out.push("read");
    }
    out
}

/// Removes one book from the reader, for good (a reader has no recycle bin). Only a file the
/// reader's own lists name can be removed, never a path given from outside.
pub fn remove_book(library: &Path, data: &Path, device: &Device, path: &str) -> AppResult<()> {
    let store = Store::of(device)?;
    let book = shelf(library, data, device)?.into_iter().find(|b| b.path == path).ok_or_else(|| AppError::new("notFound", path))?;
    remove_one(&store, device, &book)
}

/// One book that could not be removed from the reader, or added from it.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NotDone {
    pub path: String,
    pub code: String,
    pub detail: String,
}

/// What became of the books asked to leave the reader.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Removed {
    pub removed: Vec<String>,
    pub failed: Vec<NotDone>,
}

/// Removes several books from the reader, for good, each as `remove_book` does: the reader's
/// lists are read once, a file they do not name is not removed, and one that fails does not stop
/// the others. Asked only once the user has said yes to how many and which (the window's question).
pub fn remove_books(library: &Path, data: &Path, device: &Device, paths: &[String]) -> AppResult<Removed> {
    let store = Store::of(device)?;
    let held: HashMap<String, ReaderBook> = shelf(library, data, device)?.into_iter().map(|b| (b.path.clone(), b)).collect();
    let mut report = Removed::default();
    for path in paths {
        let done = held.get(path).ok_or_else(|| AppError::new("notFound", path)).and_then(|book| remove_one(&store, device, book));
        match done {
            Ok(()) => report.removed.push(path.clone()),
            // the reader stopped answering: the books after this one are not asked of it
            Err(e) if e.code == "readerStalled" => {
                report.failed.extend(paths.iter().skip(report.removed.len() + report.failed.len()).map(|p| NotDone { path: p.clone(), code: e.code.to_string(), detail: e.detail.clone() }));
                break;
            }
            Err(e) => report.failed.push(NotDone { path: path.clone(), code: e.code.to_string(), detail: e.detail }),
        }
    }
    Ok(report)
}

/// The file of a book of the reader on the computer's disk: where it is on a reader that is a
/// disk, never outside it (a path with `..`, a link that leads elsewhere, is not found).
fn on_disk(root: &Path, book: &ReaderBook) -> AppResult<PathBuf> {
    let file = root.join(&book.path);
    let inside = fs::canonicalize(&file).ok().zip(fs::canonicalize(root).ok()).is_some_and(|(file, root)| file.starts_with(root));
    if !inside || !file.is_file() {
        return Err(AppError::new("notFound", &book.path));
    }
    Ok(file)
}

/// Adds books of the reader to the library: their files are copied, as a book added from a
/// reader always is (`add::add`, which takes nothing away). Only a file the reader's lists name is
/// taken. A reader that is not a disk gives its files to a folder of the computer's own first,
/// which goes once they are in the library. `progress` is told how far the adding is.
pub fn add_books<F: Fn(usize, usize)>(library: &Path, data: &Path, device: &Device, paths: &[String], now: i64, progress: F) -> AppResult<(AddReport, Vec<NotDone>)> {
    let store = Store::of(device)?;
    let held: HashMap<String, ReaderBook> = shelf(library, data, device)?.into_iter().map(|b| (b.path.clone(), b)).collect();
    let mut missing = Vec::new();
    let mut files = Vec::new();
    // (each file of an MTP reader in a folder of its own: two books of one name stay two)
    let staging = store.disk().is_none().then(|| std::env::temp_dir().join(format!("armarius-from-reader-{}", uuid::Uuid::new_v4())));
    for (n, path) in paths.iter().enumerate() {
        let not_done = |e: AppError| NotDone { path: path.clone(), code: e.code.to_string(), detail: e.detail };
        let Some(book) = held.get(path) else {
            missing.push(not_done(AppError::new("notFound", path)));
            continue;
        };
        let file = match (store.disk(), &staging) {
            (Some(root), _) => on_disk(root, book),
            (None, Some(folder)) => {
                let name = Path::new(&book.path).file_name().map(|n| n.to_os_string()).unwrap_or_else(|| "book".into());
                let read = || match &store {
                    Store::Mtp(conn) => conn.read(&book.path),
                    Store::Disk(_) => Err(format!("{}: not found", book.path)),
                };
                staged(read, &folder.join(n.to_string()).join(name))
            }
            (None, None) => Err(AppError::new("notFound", path)),
        };
        match file {
            Ok(file) => files.push(file),
            Err(e) => missing.push(not_done(e)),
        }
    }
    let report = if files.is_empty() { Ok(AddReport::default()) } else { add::add(library, data, &files, now, progress) };
    if let Some(folder) = staging {
        let _ = fs::remove_dir_all(folder);
    }
    Ok((report?, missing))
}

/// A file of a reader that is not a disk, read from it (`read`) and put at `copy` on the computer.
/// Each failure is said for what it is: the reader that stopped answering, a file the reader did
/// not give, a file the computer could not write (once all three were "not found" or "could not be
/// written on the e-reader"; then "File error", until session 75g wrote their sentences).
fn staged(read: impl FnOnce() -> Result<Vec<u8>, String>, copy: &Path) -> AppResult<PathBuf> {
    let bytes = read().map_err(|e| if e == super::mtp::STALLED { AppError::new("readerStalled", e) } else { AppError::new("readerRead", e) })?;
    let written = match copy.parent() {
        Some(folder) => fs::create_dir_all(folder).and_then(|_| fs::write(copy, bytes)),
        None => fs::write(copy, bytes),
    };
    written.map_err(|e| AppError::new("computerWrite", format!("{}: {e}", copy.display())))?;
    Ok(copy.to_path_buf())
}

/// Whether the reader takes files: a reader that is a disk is asked to keep a file of nothing,
/// taken away at once (a card whose lock is pushed, a disk the system mounted read-only refuse
/// it). A reader that speaks MTP is taken as one that does: it says it when a file is refused.
pub fn writable(device: &Device) -> bool {
    match Store::of(device) {
        Ok(store) => match store.disk() {
            Some(root) => {
                let probe = root.join(format!(".armarius-write-test-{}", uuid::Uuid::new_v4()));
                let made = fs::OpenOptions::new().write(true).create_new(true).open(&probe).is_ok();
                if made {
                    let _ = fs::remove_file(&probe);
                }
                made
            }
            None => true,
        },
        Err(_) => false,
    }
}

fn remove_one(store: &Store, device: &Device, book: &ReaderBook) -> AppResult<()> {
    let path = book.path.as_str();
    // (the store never goes out of the reader: a path with `..` is not found)
    if let Some(root) = store.disk() {
        on_disk(root, book)?;
    }
    if !store.is_file(&book.path) {
        return Err(AppError::new("notFound", path));
    }
    // a Kindle's cover picture of the book goes with it: named in Armarius's list, else after
    // what the file says
    let thumbnail = (device.profile == "kindle")
        .then(|| manifest_on(store, device).books.into_values().find(|s| s.path == book.path).and_then(|s| s.thumbnail).or_else(|| kindle::thumbnail_name(&store.read(&book.path)?)));
    store.remove_file(&book.path).map_err(|e| store::write_error(if e == super::mtp::STALLED { e } else { format!("{}: {e}", book.path) }))?;
    if let Some(name) = thumbnail.flatten() {
        kindle::remove(store, &name);
    }
    if device.profile == "kindle" {
        kindle::remove_pages(store, &book.path);
    }
    // an author's folder left empty goes too; the reader's own lists forget the file by themselves
    store.remove_dir_if_empty(store::parent(&book.path));
    Ok(())
}

/// Everything the reader holds that Armarius can read about, tied to the library where it can be.
pub fn shelf(library: &Path, data: &Path, device: &Device) -> AppResult<Vec<ReaderBook>> {
    let store = Store::of(device)?;
    if !store.here() {
        return Err(AppError::new("readerGone", &device.root));
    }
    let known = Library::load(library, data, &owner(library, &device.key))?;
    let mut found: BTreeMap<String, ReaderBook> = BTreeMap::new();
    let at = |path: &str| path.to_lowercase();

    // Armarius's own
    for (uuid, sent) in manifest_on(&store, device).books {
        let book = known.by_uuid.get(&uuid).copied();
        let authors = book.and_then(|id| known.books.get(&id)).map(|b| b.authors.clone()).unwrap_or_default();
        found.insert(at(&sent.path), ReaderBook::found(sent.path, sent.title, authors, book, "armarius", None));
    }
    // calibre's
    for entry in calibre_list(&store) {
        if found.contains_key(&at(&entry.path)) || !store.is_file(&entry.path) {
            continue;
        }
        let book = known.by_uuid.get(&entry.uuid).copied().or_else(|| known.named(&entry.title, &entry.authors));
        let outdated = book.and_then(|id| known.books.get(&id)).map(|b| differences(b, &entry.title, &entry.authors, &entry.series, false)).unwrap_or_default();
        found.insert(at(&entry.path), ReaderBook { outdated, ..ReaderBook::found(entry.path, entry.title, entry.authors, book, "calibre", entry.series) });
    }
    // the reader's own word: what it shows, and what was read
    // (a Kobo is always a disk)
    if let (Some(root), "kobo") = (store.disk(), device.profile.as_str()) {
        for row in kobo_rows(root) {
            let authors = split_authors(&row.author);
            match found.get_mut(&at(&row.path)) {
                Some(seen) => {
                    if let Some(book) = seen.book.and_then(|id| known.books.get(&id)) {
                        // what the reader shows is the reference, more than what a list says was sent
                        seen.outdated = kobo_differences(book, &row, &authors);
                    }
                    seen.in_database = true;
                    seen.read = further(seen.read.take(), row.read);
                    seen.take_series(row.series.clone());
                }
                // (the reader's database still names a file removed since, until the reader looks again)
                None if !store.is_file(&row.path) => {}
                None => {
                    let book = known.named(&row.title, &authors);
                    let outdated = book.and_then(|id| known.books.get(&id)).map(|b| kobo_differences(b, &row, &authors)).unwrap_or_default();
                    let series = row.series.clone();
                    found.insert(at(&row.path), ReaderBook { read: row.read, outdated, in_database: true, ..ReaderBook::found(row.path, row.title, authors, book, "other", series) });
                }
            }
        }
    }

    // what KOReader says, on any reader it may be installed on
    for side in koreader::sidecars(&store) {
        match found.get_mut(&at(&side.path)) {
            Some(seen) => {
                seen.read = further(seen.read.take(), side.read);
                seen.rating = seen.rating.or(side.rating);
                seen.take_series(side.series);
            }
            None => {
                let book = known.named(&side.title, &side.authors);
                // nothing is said out of date: on most readers "Update" would send a second copy
                // beside this one, which KOReader would take for another book
                found.insert(at(&side.path), ReaderBook { read: side.read, rating: side.rating, ..ReaderBook::found(side.path, side.title, side.authors, book, "other", side.series) });
            }
        }
    }

    // each file's format and size; the library's series for a book the reader names without one;
    // a cover changed in the library after the copy was made
    let mut books: Vec<ReaderBook> = found.into_values().collect();
    books.par_iter_mut().for_each(|entry| {
        entry.format = bookfile::format_of(Path::new(&entry.path)).map(|(format, _)| format).unwrap_or_default();
        let stat = store.stat(&entry.path);
        entry.size = stat.as_ref().map(|s| s.size);
        let Some(book) = entry.book.and_then(|id| known.books.get(&id)) else { return };
        entry.take_series(book.series.clone().map(|name| (name, book.series_index)));
        let Ok(card) = Card::read(&library.join(&book.path)) else { return };
        if let (Some(changed), Some(copied)) = (card.changed.get("cover"), stat.and_then(|s| s.modified).map(card::iso))
            && *changed > copied
        {
            entry.outdated.push("cover");
        }
    });
    // a file of another kind than the copy Armarius sent (a PDF put there by hand beside the EPUB):
    // "Update" writes in the copy sent, never in that file. Only what the reader's own database
    // carries can be put right for it.
    let sent: HashMap<i64, String> = books.iter().filter(|b| b.source == "armarius").filter_map(|b| Some((b.book?, b.format.clone()))).collect();
    for entry in books.iter_mut().filter(|b| b.source != "armarius" && b.book.and_then(|id| sent.get(&id)).is_some_and(|format| *format != b.format)) {
        let in_database = entry.in_database;
        entry.outdated.retain(|what| in_database && *what != "cover");
    }
    books.sort_by(|a, b| a.authors.first().cmp(&b.authors.first()).then(a.title.cmp(&b.title)));
    Ok(books)
}

// ---------------------------------------------------------------- reading comes back

/// Writes into the library what the reader says was read: a book finished on the reader is
/// marked read, a book begun is marked as being read. Nothing is ever unmarked from here. Stars
/// given on the reader are taken by a book that has none in the library (never over the user's).
/// The day a book was finished is the reader's, when it says one. A book set aside there is set
/// aside here, unless the library's own word came after; one set aside here is being read again once
/// it was read on there since.
/// Returns the books newly marked read.
pub fn sync_reading(library: &Path, data: &Path, device: &Device, books: &[ReaderBook], now: i64) -> AppResult<Vec<i64>> {
    let whose = owner(library, &device.key);
    let mut marked = Vec::new();
    for entry in books {
        let Some(id) = entry.book else { continue };
        // (a card that cannot be written is passed over: the others are not kept waiting for it)
        if let Taken::Written { read: true } = take_reading(library, data, &whose, &device.name, id, entry.read.as_ref(), entry.rating, now)? {
            marked.push(id);
        }
    }
    Ok(marked)
}

/// What became of what a reader said of a book.
#[derive(Debug)]
pub enum Taken {
    /// The card had it already, or the book is no longer there.
    Nothing,
    /// It is on the card; `read`: the book is newly marked read.
    Written { read: bool },
    /// The card could not be read, or written.
    Refused(AppError),
}

/// Writes on one book's card what the reader named `from` says of it, by the rules of
/// `sync_reading`; in the file of whose the reader is, when they are not the library's first person.
#[allow(clippy::too_many_arguments)]
pub fn take_reading(library: &Path, data: &Path, whose: &Whose, from: &str, id: i64, read: Option<&ReadState>, rating: Option<u8>, now: i64) -> AppResult<Taken> {
    take(library, data, whose, from, id, (read, rating), false, now)
}

/// The same for what is said over the network, with nobody at the computer: when the book is read by
/// it, or no longer set aside, the card is kept in `history/` first, and the book's page takes it back
/// as it does an edit. (A part read is not: it is said at every page, and would push the user's own
/// changes out of there. Another person's marks have no such entries.)
pub fn take_reading_from_afar(library: &Path, data: &Path, whose: &Whose, from: &str, id: i64, read: &ReadState, now: i64) -> AppResult<Taken> {
    take(library, data, whose, from, id, (Some(read), None), true, now)
}

#[allow(clippy::too_many_arguments)]
fn take(library: &Path, data: &Path, whose: &Whose, from: &str, id: i64, (read, rating): (Option<&ReadState>, Option<u8>), afar: bool, now: i64) -> AppResult<Taken> {
    if (read.is_none() && rating.is_none()) || index::by_id(data, id)?.is_none() {
        return Ok(Taken::Nothing);
    }
    let person = match whose {
        Whose::First => None,
        Whose::Other(person) => Some(person.as_str()),
        Whose::Nobody => return Ok(Taken::Nothing),
    };
    // (the book is held until the index has its card: see `folder::lock`)
    let held = Open::book(library, data, id).and_then(|(location, open)| Ok((location, Held::of(open, library, person)?)));
    let (location, mut open) = match held {
        Ok(found) => found,
        Err(error) => return Ok(Taken::Refused(error)),
    };
    // (`write` makes the change again on the card another program left: the last is the one written over)
    let earlier = RefCell::new(open.card().clone());
    let before = open.book().clone();
    let kept = if afar {
        let mut wanted = open.card().clone();
        note_reading(&mut wanted, from, read, rating, now);
        let undone = marks::was_finished(open.card(), &wanted) || (open.card().aside.is_some() && wanted.aside.is_none());
        match undone.then(|| open.keep(now)).transpose() {
            Ok(kept) => kept,
            Err(error) => return Ok(Taken::Refused(error)),
        }
    } else {
        None
    };
    let written = open.write(now, &|card| {
        earlier.replace(card.clone());
        note_reading(card, from, read, rating, now);
    });
    match written {
        Ok(false) => {
            if let Some(kept) = kept {
                open.forget(&kept);
            }
            return Ok(Taken::Nothing);
        }
        Ok(true) => {}
        Err(error) => {
            // (only if the card is as it was read: a system may say that a file it replaced was not)
            if let Some(kept) = kept
                && Card::read(&library.join(&location.folder)).is_ok_and(|there| there == before)
            {
                open.forget(&kept);
            }
            return Ok(Taken::Refused(error));
        }
    }
    let indexed = index::refresh(library, data, id, &location.folder);
    let (was, card) = (earlier.into_inner(), open.card().clone());
    drop(open);
    if marks::was_finished(&was, &card) {
        shelves::leave_to_read(library, person, &card.id, now);
    }
    indexed?;
    Ok(Taken::Written { read: marks::is_read(&card) && !marks::is_read(&was) })
}

/// What a reader says of a book, put on its card by the rules of `sync_reading`. It looks at the
/// card it is given, which may not be the one first read (see `Open::write`).
fn note_reading(card: &mut Card, from: &str, read: Option<&ReadState>, rating: Option<u8>, now: i64) {
    let part = card.reading.as_ref().and_then(|r| r.percent);
    // whether the reader's word came after this moment of the card's (after none, when it has none)
    let since = |read: &ReadState, when: Option<&String>| {
        let secs = |date: Option<&String>| date.and_then(|date| card::secs_of(date));
        when.is_none() || secs(read.date.as_ref()).is_some_and(|said| secs(when).is_none_or(|when| said > when))
    };
    // read stays read; a book being read follows the reader
    let news = read.filter(|read| match (marks::state(card), read.status) {
        (Some("read"), _) => false,
        (_, "read") => true,
        (Some("aside"), "aside") => false,
        (_, "aside") => since(read, card.changed.get("aside")) && since(read, card.reading.as_ref().and_then(|r| r.date.as_ref())),
        (Some("aside"), _) => part != read.percent && since(read, card.aside.as_ref()),
        (Some("reading"), _) => part != read.percent,
        _ => true,
    });
    if let Some(read) = news {
        let said = |status: &str| Reading { status: status.into(), percent: read.percent, date: read.date.clone(), source: Some(from.to_string()) };
        match read.status {
            "read" => marks::finish(card, said("read"), days::said(read.date.as_deref(), now), now),
            "aside" => {
                // (a reader whose clock is ahead does not date it after today)
                card.aside = Some(read.date.clone().filter(|date| card::secs_of(date).is_some_and(|said| said <= now)).unwrap_or_else(|| card::iso(now)));
                card.changed.insert("aside".into(), card::iso(now));
                // (how far it was read there, for the day it is taken up again)
                if read.percent.is_some_and(|percent| percent > 0) {
                    card.reading = Some(said("reading"));
                    card.changed.insert("reading".into(), card::iso(now));
                }
            }
            status => {
                card.reading = Some(said(status));
                card.changed.insert("reading".into(), card::iso(now));
                marks::no_longer_aside(card, now);
            }
        }
    }
    if let Some(stars) = rating.filter(|_| card.rating.is_none()) {
        card.rating = Some(f64::from(stars));
        card.changed.insert("rating".into(), card::iso(now));
    }
}

// ---------------------------------------------------------------- what the library remembers

/// A reader as the library remembers it.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Remembered {
    pub key: String,
    pub name: String,
    pub profile: String,
    pub firmware: Option<String>,
    /// When it was last plugged in (ISO).
    pub seen_at: String,
    /// The books of the library it held then (their identity).
    pub books: Vec<String>,
    /// The colour its owner chose for its mark on the covers ("#rrggbb"), if any.
    pub color: Option<String>,
    /// Whose it is: a first name, shown with the reader's name ("Léa's Kobo").
    pub owner: Option<String>,
    /// Whose it is, among the people of the library (`folder/people.rs`; "first" for its first):
    /// what it says was read is theirs. None: in a library of several people, nobody's until the user
    /// says it. The first name (`owner`) is for the eye, and says it no more than that.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub person: Option<String>,
    /// Its mail address ("…@kindle.com"), when books are sent to it by mail.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    /// The books of the library sent to it by mail (their identity). Kept apart from `books`: a
    /// reader plugged in says nothing of them (a Kindle keeps them under names of its own), and
    /// its list must not make the library forget them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub mailed: Vec<String>,
}

/// How the key of a reader added by hand begins: one never plugged in, sent to by mail only. No
/// disk nor device has such a key.
pub const BY_MAIL: &str = "mail:";

fn remembered_path(library: &Path, key: &str) -> PathBuf {
    library.join(READERS_DIR).join(file_named(key))
}

fn file_named(key: &str) -> String {
    let safe: String = key.chars().map(|c| if c.is_alphanumeric() || c == '-' { c } else { '_' }).collect();
    format!("{safe}.json")
}

/// The name of the file that remembers the reader these bytes are of.
pub(crate) fn file_of(bytes: &[u8]) -> Option<String> {
    let reader: Map<String, Value> = serde_json::from_slice(bytes).ok()?;
    reader.get("key").and_then(Value::as_str).filter(|key| !key.is_empty()).map(file_named)
}

/// Two versions of what is remembered of a reader put together (EVERYWHERE.md, decision 2): as
/// the one that saw it last says, with what that one leaves empty (its colour, its owner, its
/// address, whose it is) and every book sent by mail from both. The same whichever is given first.
fn remembered_in(mine: &Map<String, Value>, theirs: &Map<String, Value>) -> Map<String, Value> {
    let order = |kept: &Map<String, Value>| (kept.get("seenAt").and_then(Value::as_str).unwrap_or_default().to_string(), Value::Object(kept.clone()).to_string());
    let (last, first) = if order(theirs) > order(mine) { (theirs, mine) } else { (mine, theirs) };
    let mut out = last.clone();
    for (key, value) in first {
        if out.get(key).is_none_or(Value::is_null) {
            out.insert(key.clone(), value.clone());
        }
    }
    let mut mailed: Vec<&str> = [mine, theirs].into_iter().filter_map(|kept| kept.get("mailed")?.as_array()).flatten().filter_map(Value::as_str).collect();
    mailed.sort_unstable();
    mailed.dedup();
    if !mailed.is_empty() {
        out.insert("mailed".into(), mailed.into());
    }
    out
}

/// What a record says by this key, if anything.
fn given<'a>(kept: &'a Map<String, Value>, what: &str) -> Option<&'a str> {
    kept.get(what).and_then(Value::as_str).filter(|said| !said.trim().is_empty())
}

/// Puts another version of what is remembered of a reader (`theirs`) with the file `name`, once
/// `keep` kept that one as it is. False, and nothing is written, when either cannot be read, or
/// when they give it two colours, two owners, two persons or two addresses: nothing says which came
/// last. So it is when the person of one and the first name of the other would be put together: neither
/// said that.
pub(crate) fn put_version(library: &Path, name: &str, theirs: &[u8], keep: impl Fn(&[u8]) -> AppResult<()>) -> AppResult<bool> {
    let _held = lock::hold([lock::readers(library)]);
    let path = &library.join(READERS_DIR).join(name);
    for _ in 0..3 {
        let seen = fs::read(path)?;
        let (Ok(mine), Ok(theirs)) = (serde_json::from_slice::<Map<String, Value>>(&seen), serde_json::from_slice::<Map<String, Value>>(theirs)) else { return Ok(false) };
        if ["color", "owner", "person", "address"].iter().any(|what| given(&mine, what).zip(given(&theirs, what)).is_some_and(|(mine, theirs)| mine != theirs)) {
            return Ok(false);
        }
        let made = remembered_in(&mine, &theirs);
        let whose = |kept: &Map<String, Value>| ["person", "owner"].map(|what| given(kept, what).map(str::to_string));
        if ![whose(&mine), whose(&theirs)].contains(&whose(&made)) {
            return Ok(false);
        }
        keep(&seen)?;
        if made == mine || card::write_json_unless_changed(path, &made, Some(&seen))? {
            return Ok(true);
        }
    }
    Err(AppError::io(format!("{}: changed meanwhile", path.display())))
}

/// What the library remembered of a reader, before its record is written again: nothing when that is
/// damaged or not there, nor whose it is. One that cannot be read now is not written over where it may
/// say that.
fn earlier(library: &Path, path: &Path) -> AppResult<Remembered> {
    match fs::read(path) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes).unwrap_or_default()),
        Err(error) if error.kind() != std::io::ErrorKind::NotFound && people::were_any(library).unwrap_or(true) => Err(error.into()),
        Err(_) => Ok(Remembered::default()),
    }
}

/// Changes what the library remembers of a reader it knows. One writer at a time: what one says of
/// whose it is would be lost with a record read before it.
fn change(library: &Path, key: &str, change: impl FnOnce(&mut Remembered)) -> AppResult<()> {
    let _held = lock::hold([lock::readers(library)]);
    let mut known = remembered(library, key)?;
    change(&mut known);
    write_json(&remembered_path(library, key), &known)
}

/// Notes in the library what the reader holds now.
pub fn remember(library: &Path, data: &Path, device: &Device, books: &[ReaderBook], now: i64) -> AppResult<()> {
    let uuid_of: HashMap<i64, String> = index::ids_by_uuid(data)?.into_iter().map(|(uuid, id)| (id, uuid)).collect();
    let mut held: Vec<String> = books.iter().filter_map(|b| b.book.and_then(|id| uuid_of.get(&id).cloned())).collect();
    held.sort();
    held.dedup();
    let path = remembered_path(library, &device.key);
    let _held = lock::hold([lock::readers(library)]);
    // the colour, the owner and the address given to it stay, and what was sent to it by mail
    let earlier = earlier(library, &path)?;
    fs::create_dir_all(path.parent().expect("readers folder"))?;
    write_json(
        &path,
        &Remembered { key: device.key.clone(), name: device.name.clone(), profile: device.profile.clone(), firmware: device.firmware.clone(), seen_at: card::iso(now), books: held, ..earlier },
    )
}

/// Adds books just sent to what the library remembers of this reader.
pub fn remember_sent(library: &Path, data: &Path, device: &Device, sent: &[i64], now: i64) -> AppResult<()> {
    let path = remembered_path(library, &device.key);
    let uuid_of: HashMap<i64, String> = index::ids_by_uuid(data)?.into_iter().map(|(uuid, id)| (id, uuid)).collect();
    let _held = lock::hold([lock::readers(library)]);
    let mut known = earlier(library, &path)?;
    known.books.extend(sent.iter().filter_map(|id| uuid_of.get(id).cloned()));
    known.books.sort();
    known.books.dedup();
    known.key = device.key.clone();
    known.name = device.name.clone();
    known.profile = device.profile.clone();
    known.firmware = device.firmware.clone();
    known.seen_at = card::iso(now);
    fs::create_dir_all(path.parent().expect("readers folder"))?;
    write_json(&path, &known)
}

/// The reader of this key, as the library remembers it.
pub fn remembered(library: &Path, key: &str) -> AppResult<Remembered> {
    serde_json::from_slice(&fs::read(remembered_path(library, key))?).map_err(AppError::io)
}

/// Adds books just sent by mail to what the library remembers of this reader. (When it was last
/// plugged in does not change.)
pub fn remember_mailed(library: &Path, data: &Path, key: &str, sent: &[i64]) -> AppResult<()> {
    let uuid_of: HashMap<i64, String> = index::ids_by_uuid(data)?.into_iter().map(|(uuid, id)| (id, uuid)).collect();
    change(library, key, |known| {
        known.mailed.extend(sent.iter().filter_map(|id| uuid_of.get(id).cloned()));
        known.mailed.sort();
        known.mailed.dedup();
    })
}

/// A reader the library knows, with the books it held when last seen and those sent to it by mail
/// (index ids).
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct KnownReader {
    pub key: String,
    pub name: String,
    pub profile: String,
    pub seen_at: String,
    pub books: Vec<i64>,
    pub color: Option<String>,
    pub owner: Option<String>,
    /// Whose it is, as `Remembered` has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub person: Option<String>,
    /// Whether it is nobody's, in a library that has, or had, several people: nothing of what it says
    /// was read is written until the user says whose it is.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub nobodys: bool,
    pub address: Option<String>,
    /// What it takes by mail, best first; nothing while it has no address.
    pub mail_formats: Vec<&'static str>,
    /// How it syncs with Armarius by the network; None: it is no Kobo.
    pub sync: Option<Sync>,
}

impl Remembered {
    /// The reader as the window is told of it; `ids`: the books of the library, by identity.
    fn known(self, ids: &HashMap<String, i64>) -> KnownReader {
        let mut books: Vec<i64> = self.books.iter().chain(&self.mailed).filter_map(|uuid| ids.get(uuid).copied()).collect();
        books.sort_unstable();
        books.dedup();
        let address = self.address.filter(|a| !a.trim().is_empty());
        let mail_formats = if address.is_some() { by_mail(&self.profile).formats.to_vec() } else { Vec::new() };
        KnownReader {
            key: self.key,
            name: self.name,
            profile: self.profile,
            seen_at: self.seen_at,
            books,
            color: self.color.filter(|c| is_color(c)),
            owner: self.owner.filter(|o| !o.trim().is_empty()),
            person: self.person,
            nobodys: false,
            address,
            mail_formats,
            sync: None,
        }
    }
}

/// Every reader this library was ever sent to or seen with, by name.
pub fn known(library: &Path, data: &Path) -> Vec<KnownReader> {
    let syncs = kobo_sync::all(data).unwrap_or_default();
    let of = crate::folder::read_marker(library).map(|marker| marker.id).unwrap_or_default();
    let ids = index::ids_by_uuid(data).unwrap_or_default();
    // (nobody's too while the list is away, as `owner` answers)
    let several = people::were_any(library).unwrap_or(true);
    let nobodys = |person: Option<&str>| several && !matches!(people::of_reader(library, person), Ok(Some(Whose::First | Whose::Other(_))));
    let mut out: Vec<KnownReader> = fs::read_dir(library.join(READERS_DIR))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| serde_json::from_slice::<Remembered>(&fs::read(entry.path()).ok()?).ok())
        .filter(|r| !r.key.is_empty())
        .map(|r| r.known(&ids))
        .map(|reader| KnownReader { nobodys: nobodys(reader.person.as_deref()), ..reader })
        .map(|reader| KnownReader { sync: (reader.profile == "kobo" && !reader.key.starts_with(BY_MAIL)).then(|| kobo_sync::state_of(&syncs, &reader.key, &of)), ..reader })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name).then(a.key.cmp(&b.key)));
    out
}

/// A colour as the app writes it: "#" and six hexadecimal digits.
fn is_color(text: &str) -> bool {
    text.len() == 7 && text.starts_with('#') && text[1..].chars().all(|c| c.is_ascii_hexdigit())
}

/// Gives a reader the colour of its mark on the covers (None: back to the one the app gives).
pub fn set_color(library: &Path, key: &str, color: Option<&str>) -> AppResult<()> {
    change(library, key, |known| known.color = color.filter(|c| is_color(c)).map(str::to_lowercase))
}

/// Gives a reader a first name, shown with its own (empty: none). Among several people, it is by that
/// of whoever has the name, and nobody's when none has; the name it had already changes nothing.
pub fn set_owner(library: &Path, key: &str, owner: &str) -> AppResult<()> {
    let owner = Some(tidy(owner)).filter(|owner| !owner.is_empty());
    let whose = match &owner {
        Some(name) if people::were_any(library)? => match people::named(library, name)? {
            Whose::First => Some(people::FIRST.to_string()),
            Whose::Other(person) => Some(person),
            Whose::Nobody => None,
        },
        _ => None,
    };
    change(library, key, |known| {
        let is_same = match (&known.owner, &owner) {
            (Some(had), Some(owner)) => people::is_name_of(had, owner),
            (had, owner) => had.is_none() && owner.is_none(),
        };
        if !is_same || known.person.is_none() {
            known.person = whose;
        }
        known.owner = owner;
    })
}

/// Says whose it is among the people of the library ("first" for its first; None: nobody's). Their
/// name is written as the reader's too, for the eye.
pub fn set_person(library: &Path, key: &str, person: Option<&str>) -> AppResult<()> {
    let name = person.map(|person| people::name_of(library, Some(person))).transpose()?;
    change(library, key, |known| {
        known.person = person.map(str::to_string);
        if let Some(name) = name {
            known.owner = (!name.is_empty()).then_some(name);
        }
    })
}

/// The readers the library remembers, those whose record can be read.
fn records(library: &Path) -> impl Iterator<Item = Remembered> {
    let files = fs::read_dir(library.join(READERS_DIR)).into_iter().flatten().flatten();
    files.filter_map(|entry| serde_json::from_slice::<Remembered>(&fs::read(entry.path()).ok()?).ok()).filter(|known| !known.key.is_empty())
}

/// The keys of the readers that are this person's.
pub fn of_person(library: &Path, person: &str) -> Vec<String> {
    records(library).filter(|known| known.person.as_deref() == Some(person)).map(|known| known.key).collect()
}

/// The people the readers' records name, the library's first or another.
pub(crate) fn with_readers(library: &Path) -> impl Iterator<Item = String> {
    records(library).filter_map(|known| known.person)
}

/// The first name each person the records name has there, the library's first among them.
pub(crate) fn names_with_readers(library: &Path) -> HashMap<String, String> {
    records(library).filter_map(|known| Some((known.person?, known.owner?))).collect()
}

/// Gives a person just added the readers that have their first name already and are nobody's
/// (EVERYWHERE.md, decision 9): it is written there, once. One that is someone's stays theirs.
pub fn give_named(library: &Path, person: &str, name: &str) -> AppResult<()> {
    let _held = lock::hold([lock::readers(library)]);
    let theirs = records(library).filter(|known| known.person.is_none() && known.owner.as_deref().is_some_and(|owner| people::is_name_of(owner, name)));
    theirs.collect::<Vec<_>>().iter().try_for_each(|known| change(library, &known.key, |known| known.person = Some(person.to_string())))
}

/// Whose the reader of this key is, for who can ask again: an error when it cannot be known now, its
/// record or the list of people being away. None when nothing says it: a record that names nobody (an
/// earlier Armarius writes it so), or someone the list does not know. In a library that never had but
/// one person a record says nothing: it may be damaged, or not be there.
pub fn owner_now(library: &Path, key: &str) -> AppResult<Option<Whose>> {
    let several = people::were_any(library)?;
    let person = match fs::read(remembered_path(library, key)) {
        Ok(bytes) => serde_json::from_slice::<Remembered>(&bytes).map(|known| known.person).map_err(AppError::io),
        // (one that cannot be opened now may name someone: `were_any` did not see it either)
        Err(error) if several || error.kind() != std::io::ErrorKind::NotFound => return Err(error.into()),
        Err(_) => Ok(None),
    };
    match person {
        Ok(None) | Err(_) if !several => Ok(Some(Whose::First)),
        person => people::of_reader(library, person?.as_deref()),
    }
}

/// The same for a reader plugged in, which says it all again the next time: nobody's when it is not
/// known. One never seen before waits so for the user to say whose it is.
pub fn owner(library: &Path, key: &str) -> Whose {
    owner_now(library, key).ok().flatten().unwrap_or(Whose::Nobody)
}

/// A name typed by hand: its spaces tidied, forty characters at most.
fn tidy(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(40).collect()
}

/// Gives a reader the address books are sent to by mail (None, or nothing written: none).
pub fn set_address(library: &Path, key: &str, address: Option<&str>) -> AppResult<()> {
    let address = address.filter(|a| !a.trim().is_empty()).map(crate::mail::address).transpose()?;
    change(library, key, |known| known.address = address)
}

/// Adds a reader that was never plugged in, known by its address alone. Its name is its family's
/// when none is given; a family Armarius does not know is "another reader".
pub fn add_by_mail(library: &Path, name: &str, family: &str, address: &str) -> AppResult<KnownReader> {
    let family = profile(family).unwrap_or_else(|| profile(super::GENERIC).expect("generic profile"));
    let address = crate::mail::address(address)?;
    let name = Some(tidy(name)).filter(|n| !n.is_empty()).unwrap_or_else(|| if family.name.is_empty() { address.clone() } else { family.name.to_string() });
    let reader = Remembered { key: format!("{BY_MAIL}{}", uuid::Uuid::new_v4()), name, profile: family.id.to_string(), address: Some(address), ..Default::default() };
    let path = remembered_path(library, &reader.key);
    fs::create_dir_all(path.parent().expect("readers folder"))?;
    write_json(&path, &reader)?;
    Ok(reader.known(&HashMap::new()))
}

/// Makes the library forget a reader (one that was sold, say).
pub fn forget(library: &Path, key: &str) -> AppResult<()> {
    match fs::remove_file(remembered_path(library, key)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

// ---------------------------------------------------------------- is the reader's software current

/// The latest software Kobo publishes for this reader, when Kobo's update service says so.
/// The reader's serial number is not sent: only its model, its reseller and its current version.
pub fn latest_kobo_firmware(root: &Path) -> Option<String> {
    let version = fs::read_to_string(root.join(".kobo").join("version")).ok()?;
    let fields: Vec<&str> = version.trim().split(',').collect();
    let (model, current) = (fields.last()?.trim(), fields.get(2)?.trim());
    let affiliate = fs::read_to_string(root.join(".kobo").join("affiliate.conf"))
        .ok()
        .and_then(|conf| conf.lines().find_map(|line| line.trim().strip_prefix("affiliate=").map(|a| a.trim().to_string())))
        .filter(|a| !a.is_empty())
        .unwrap_or_else(|| "kobo".into());
    let safe = |text: &str| !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.');
    if !safe(model) || !safe(current) || !safe(&affiliate) {
        return None;
    }
    let url = format!("https://api.kobobooks.com/1.0/UpgradeCheck/Device/{model}/{affiliate}/{current}/N0");
    Some(newer_version(upgrade_url(&url)?.as_deref(), current))
}

/// The most Kobo's answer may weigh: a few hundred bytes of JSON.
const KOBO_ANSWER_BYTES: u64 = 64 << 10;

/// The address of the update Kobo's update service names (None inside when there is none); None
/// when it cannot be asked, or answers anything else.
fn upgrade_url(url: &str) -> Option<Option<String>> {
    let client = crate::net::Client::new(std::time::Duration::from_secs(8), None);
    let (status, body) = client.get("kobo", url, &[], KOBO_ANSWER_BYTES).ok()?;
    if !(200..=299).contains(&status) {
        return None;
    }
    let answer: serde_json::Value = serde_json::from_slice(&body).ok()?;
    Some(answer["UpgradeURL"].as_str().map(str::to_string))
}

/// The version an update address names (`…/kobo-update-4.38.23852.zip`); the current one when
/// there is no update.
fn newer_version(url: Option<&str>, current: &str) -> String {
    url.and_then(|u| u.rsplit('/').next())
        .and_then(|file| file.strip_prefix("kobo-update-"))
        .and_then(|rest| rest.strip_suffix(".zip"))
        .filter(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_digit() || c == '.'))
        .unwrap_or(current)
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use people::FIRST;

    /// "Read stays read" holds for the card that is written, not for the one first read: a sync tool
    /// may have brought another computer's "read" between the two.
    #[test]
    fn a_book_marked_read_meanwhile_stays_read() {
        let dir = std::env::temp_dir().join(format!("armarius-read-meanwhile-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(card::CARD_FILE);
        fs::write(&path, r#"{"format": 1, "id": "read-meanwhile", "title": "Mort"}"#).unwrap();
        let mut open = Open::at(&dir).unwrap();
        let theirs = r#"{"format": 1, "id": "read-meanwhile", "title": "Mort", "reading": {"status": "read"}}"#;
        fs::write(&path, theirs).unwrap();
        let said = ReadState { status: "reading", percent: Some(42), date: None };
        assert!(!open.write(|card| note_reading(card, "Kobo", Some(&said), None, 0)).unwrap());
        assert_eq!(fs::read_to_string(&path).unwrap(), theirs);
        drop(open);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn asks_kobo_within_a_limit() {
        let server = crate::net::testing::serve(|_| (200, "{\"UpgradeURL\": \"https://ereaderfiles.kobo.com/kobo-update-4.38.23852.zip\"}"));
        assert_eq!(upgrade_url(&server.url), Some(Some("https://ereaderfiles.kobo.com/kobo-update-4.38.23852.zip".into())));
        // an answer that never ends is not read past its limit
        let (endless, _) = crate::net::testing::endless();
        let began = std::time::Instant::now();
        assert_eq!(upgrade_url(&endless), None);
        assert!(began.elapsed() < std::time::Duration::from_secs(8), "{:?}", began.elapsed());
    }

    /// A book added from a reader that speaks MTP: a file the reader does not give, a reader that
    /// stopped answering and a file the computer cannot write are each said for what they are (they
    /// were "not found" and "could not be written on the e-reader").
    #[test]
    fn a_file_from_a_reader_that_is_not_a_disk_says_what_failed() {
        let tmp = std::env::temp_dir().join(format!("armarius-staged-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let copy = tmp.join("0").join("Mort.epub");
        let refused = staged(|| Err("Mort.epub: the device answered 0x2009".into()), &copy).unwrap_err();
        assert_eq!((refused.code, refused.detail.as_str()), ("readerRead", "Mort.epub: the device answered 0x2009"));
        assert_eq!(staged(|| Err(super::super::mtp::STALLED.into()), &copy).unwrap_err().code, "readerStalled");
        assert!(!copy.exists());
        // the computer's side: a file stands where the folder of the copy should be
        fs::write(tmp.join("1"), b"in the way").unwrap();
        let blocked = tmp.join("1").join("Mort.epub");
        let unwritten = staged(|| Ok(b"the book".to_vec()), &blocked).unwrap_err();
        assert_eq!(unwritten.code, "computerWrite");
        assert!(unwritten.detail.starts_with(&blocked.display().to_string()), "{}", unwritten.detail);
        // and the copy made
        assert_eq!(staged(|| Ok(b"the book".to_vec()), &copy).unwrap(), copy);
        assert_eq!(fs::read(&copy).unwrap(), b"the book");
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn reads_the_version_an_update_names() {
        assert_eq!(newer_version(Some("https://ereaderfiles.kobo.com/firmwares/kobo9/Oct2026/kobo-update-4.38.23852.zip"), "4.31.19086"), "4.38.23852");
        assert_eq!(newer_version(None, "4.31.19086"), "4.31.19086");
        assert_eq!(newer_version(Some("https://example.org/other.zip"), "4.31.19086"), "4.31.19086");
    }

    #[test]
    fn says_what_the_library_changed() {
        let book = Book {
            id: 1,
            title: "Robot Dreams".into(),
            sort: "Robot Dreams".into(),
            authors: vec!["Isaac Asimov".into()],
            author_sort: "Asimov, Isaac".into(),
            series: Some("Robots".into()),
            series_index: Some(4.0),
            custom_series: Vec::new(),
            tags: Vec::new(),
            languages: Vec::new(),
            formats: Vec::new(),
            pubdate: None,
            added: None,
            rating: None,
            has_cover: false,
            has_comments: false,
            path: String::new(),
            uuid: None,
            thumb: None,
            read: None,
            finished: None,
            organized: false,
            fields: Default::default(),
        };
        let asimov = vec!["Isaac Asimov".to_string()];
        assert!(differences(&book, "Robot Dreams", &asimov, &Some(("Robots".into(), Some(4.0))), false).is_empty());
        assert_eq!(differences(&book, "Robot Dreams [4]", &asimov, &Some(("Robot".into(), Some(4.0))), false), vec!["title", "series"]);
        assert_eq!(differences(&book, "Robot Dreams", &["I. Asimov & friends".to_string()], &Some(("Robots".into(), Some(5.0))), false), vec!["authors", "series"]);
        // a reader that shows no series does not make the book out of date
        assert!(differences(&book, "Robot Dreams", &asimov, &None, false).is_empty());
        // what a reader's own database shows: no series there, one in the library, is a difference
        assert_eq!(differences(&book, "Robot Dreams", &asimov, &None, true), vec!["series"]);
        assert_eq!(split_authors("Brandon Sanderson, Dan Wells & Isaac Stewart"), vec!["Brandon Sanderson", "Dan Wells", "Isaac Stewart"]);
    }

    #[test]
    fn keeps_the_colour_chosen_for_a_reader() {
        let tmp = std::env::temp_dir().join(format!("armarius-reader-colour-{}", std::process::id()));
        let (library, data) = (tmp.join("library"), tmp.join("data"));
        fs::create_dir_all(library.join(READERS_DIR)).unwrap();
        crate::folder::ensure_marker(&library, 0).unwrap();
        fs::create_dir_all(&data).unwrap();
        let path = remembered_path(&library, "kobo-1");
        write_json(&path, &Remembered { key: "kobo-1".into(), name: "Kobo Clara".into(), ..Default::default() }).unwrap();
        assert_eq!(known(&library, &data)[0].color, None);
        set_color(&library, "kobo-1", Some("#E06C9F")).unwrap();
        assert_eq!(known(&library, &data)[0].color.as_deref(), Some("#e06c9f"));
        // anything but a colour is not kept
        set_color(&library, "kobo-1", Some("red; background: url(x)")).unwrap();
        assert_eq!(known(&library, &data)[0].color, None);
        // a reader the library does not know is an error, not a new file
        assert!(set_color(&library, "unknown", Some("#000000")).is_err());
        assert!(!remembered_path(&library, "unknown").exists());
        // whose it is: spaces tidied, nothing at all is nobody
        set_owner(&library, "kobo-1", "  Léa   Marie ").unwrap();
        assert_eq!(known(&library, &data)[0].owner.as_deref(), Some("Léa Marie"));
        set_owner(&library, "kobo-1", "   ").unwrap();
        assert_eq!(known(&library, &data)[0].owner, None);
        fs::remove_dir_all(&tmp).ok();
    }

    /// A library in a folder of its own, with a reader of this record, and the people added after.
    fn of_people(name: &str, record: &Value, names: &[&str]) -> (PathBuf, PathBuf, Vec<String>) {
        let library = std::env::temp_dir().join(format!("armarius-reader-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&library);
        fs::create_dir_all(library.join(READERS_DIR)).unwrap();
        crate::folder::ensure_marker(&library, 0).unwrap();
        let path = remembered_path(&library, "kobo-1");
        write_json(&path, record).unwrap();
        let ids = names.iter().map(|name| people::add(&library, name, 0).unwrap().pop().unwrap().id).collect();
        (library, path, ids)
    }

    fn record(more: Value) -> Value {
        let mut record = serde_json::json!({ "key": "kobo-1", "name": "Kobo", "profile": "kobo", "seenAt": "2026-12-01T00:00:00Z", "books": [] });
        record.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        record
    }

    /// Among several people a reader is of whom its record names, and of nobody else: neither its first
    /// name, nor nothing at all, makes it the first person's.
    #[test]
    fn a_reader_is_of_whom_its_record_names() {
        let (library, path, ids) = of_people("named", &record(serde_json::json!({ "owner": "Zoé" })), &["Zoé", "Léa"]);
        let data = library.join("data");
        fs::create_dir_all(&data).unwrap();
        people::remove(&library, &ids[1], 0).unwrap();
        let (zoe, lea) = (ids[0].as_str(), ids[1].as_str());
        let none: Option<&str> = None;
        for (person, name, whose) in [
            (Some(zoe), Some("Léa"), Some(Whose::Other(zoe.into()))),
            (Some(FIRST), Some("Zoé"), Some(Whose::First)),
            (Some(lea), Some("Zoé"), Some(Whose::Nobody)),
            (Some("0123456789abcdef"), Some("Zoé"), None),
            (none, Some("Zoé"), None),
            (none, none, None),
        ] {
            write_json(&path, &record(serde_json::json!({ "person": person, "owner": name }))).unwrap();
            assert_eq!(owner_now(&library, "kobo-1").unwrap(), whose, "{person:?} {name:?}");
            assert_eq!(owner(&library, "kobo-1"), whose.clone().unwrap_or(Whose::Nobody));
            assert_eq!(known(&library, &data)[0].nobodys, matches!(whose, None | Some(Whose::Nobody)), "{person:?} {name:?}");
        }
        fs::remove_dir_all(&library).ok();
        // alone, whatever it says, it is the first's, as it always was; so is one never seen
        let (library, path, _) = of_people("alone", &record(serde_json::json!({ "owner": "Zoé" })), &[]);
        assert_eq!((owner(&library, "kobo-1"), known(&library, &library)[0].nobodys), (Whose::First, false));
        fs::remove_file(&path).unwrap();
        assert_eq!((owner(&library, "kobo-1"), earlier(&library, &path).unwrap()), (Whose::First, Remembered::default()));
        fs::remove_dir_all(&library).ok();
    }

    /// Its record, or the list of people, not there for a moment: whose a reader is cannot be known
    /// then, and it is nobody's once it was plugged in meanwhile.
    #[test]
    fn a_reader_whose_record_or_list_is_away_is_nobodys() {
        let (library, path, ids) = of_people("away", &record(serde_json::json!({})), &["Zoé"]);
        set_person(&library, "kobo-1", Some(&ids[0])).unwrap();
        let hers = Whose::Other(ids[0].clone());
        assert_eq!(owner(&library, "kobo-1"), hers);
        let list = library.join(".armarius/people.json");
        for away in [&list, &path] {
            let was = fs::read(away).unwrap();
            for damaged in [false, true] {
                if damaged {
                    fs::write(away, "{").unwrap()
                } else {
                    fs::remove_file(away).unwrap()
                }
                people::opened_again(&library);
                assert!(owner_now(&library, "kobo-1").is_err(), "{}", away.display());
                assert_eq!(owner(&library, "kobo-1"), Whose::Nobody);
                // (and it is shown so: what it says is written nowhere meanwhile)
                assert!(known(&library, &library).iter().all(|reader| reader.nobodys));
            }
            fs::write(away, was).unwrap();
            assert_eq!(owner(&library, "kobo-1"), hers);
        }
        // written again while it was away; what comes back says whose it is
        let was = fs::read(&path).unwrap();
        fs::remove_file(&path).unwrap();
        let again = earlier(&library, &path).unwrap();
        write_json(&path, &Remembered { key: "kobo-1".into(), seen_at: "2026-12-29T00:00:00Z".into(), ..again }).unwrap();
        assert_eq!(owner_now(&library, "kobo-1").unwrap(), None);
        assert!(put_version(&library, "kobo-1.json", &was, |_| Ok(())).unwrap());
        assert_eq!(owner(&library, "kobo-1"), hers);
        fs::remove_dir_all(&library).ok();
    }

    /// A first name is taken for a person's when it is given, by the user, and written then: when a
    /// person of this name is added, and when it is typed.
    #[test]
    fn a_first_name_given_says_whose_a_reader_is() {
        let (library, path, ids) = of_people("typed", &record(serde_json::json!({ "owner": "zoe" })), &["Zoé", "Léa"]);
        let [zoe, lea] = [&ids[0], &ids[1]].map(|id| Whose::Other(id.clone()));
        assert_eq!(owner_now(&library, "kobo-1").unwrap(), None);
        give_named(&library, &ids[1], "Léa").unwrap();
        assert_eq!(owner_now(&library, "kobo-1").unwrap(), None);
        give_named(&library, &ids[0], "Zoé").unwrap();
        assert_eq!(owner(&library, "kobo-1"), zoe);
        // (one that is someone's stays theirs)
        set_person(&library, "kobo-1", Some(FIRST)).unwrap();
        change(&library, "kobo-1", |known| known.owner = Some("Zoé".into())).unwrap();
        give_named(&library, &ids[0], "Zoé").unwrap();
        assert_eq!(owner(&library, "kobo-1"), Whose::First);

        let whose = |name: &str| {
            set_owner(&library, "kobo-1", name).unwrap();
            owner(&library, "kobo-1")
        };
        assert_eq!((whose("Léa"), whose("Somebody")), (lea.clone(), Whose::Nobody));
        set_person(&library, "kobo-1", Some(&ids[0])).unwrap();
        assert_eq!((whose(""), whose("lea")), (Whose::Nobody, lea));
        // the name it has, typed again, changes nothing: Zoé is called otherwise since
        set_person(&library, "kobo-1", Some(&ids[0])).unwrap();
        people::change(&library, &ids[0], &people::Change { name: Some("Zélie".into()), ..Default::default() }, 0).unwrap();
        people::change(&library, &ids[1], &people::Change { name: Some("Zoé".into()), ..Default::default() }, 0).unwrap();
        assert_eq!(whose(" zoé "), zoe);
        // nobody's with a name already, typed again it says who
        write_json(&path, &record(serde_json::json!({ "owner": "Zélie" }))).unwrap();
        assert_eq!((owner(&library, "kobo-1"), whose("Zélie")), (Whose::Nobody, zoe));
        // and it is not said while the people are away
        let list = library.join(".armarius/people.json");
        let was = fs::read(&list).unwrap();
        fs::remove_file(&list).unwrap();
        assert_eq!(set_owner(&library, "kobo-1", "Léa").unwrap_err().code, "peopleUnreadable");
        fs::write(&list, was).unwrap();
        fs::remove_dir_all(&library).ok();
    }

    /// Two versions of a record that do not say it is one person's are left to the user, whichever
    /// computer saw the reader last.
    #[test]
    fn two_versions_that_give_a_reader_to_two_people_are_left() {
        let (library, path, _) = of_people("versions", &record(serde_json::json!({})), &[]);
        let of = |person: Option<&str>, owner: Option<&str>| serde_json::json!({ "person": person, "owner": owner });
        let (none, zoe, lea) = (of(None, None), of(Some("zoe"), Some("Zoé")), of(Some("lea"), Some("Léa")));
        let (first, named) = (of(Some(FIRST), None), of(None, Some("Zoé")));
        // the two, and what they make: nothing when they are left
        let cases = [
            (&zoe, &lea, None),
            (&zoe, &first, None),
            // (her first name in one, the first person in the other)
            (&named, &first, None),
            (&of(Some("zoe"), Some("Zoé")), &of(Some("lea"), Some("Zoé")), None),
            (&zoe, &none, Some(&zoe)),
            (&zoe, &named, Some(&zoe)),
            (&first, &none, Some(&first)),
            (&named, &none, Some(&named)),
            (&none, &none, Some(&none)),
        ];
        for (one, other, made) in cases {
            for (mine, theirs) in [(one, other), (other, one)] {
                for days in [("01", "02"), ("02", "01"), ("01", "01")] {
                    let on = |said: &Value, day: &str| {
                        let mut kept = record(said.clone());
                        kept["seenAt"] = format!("2026-12-{day}T00:00:00Z").into();
                        serde_json::to_vec(&kept).unwrap()
                    };
                    fs::write(&path, on(mine, days.0)).unwrap();
                    let put = put_version(&library, "kobo-1.json", &on(theirs, days.1), |_| Ok(())).unwrap();
                    let now: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
                    let now = of(now["person"].as_str(), now["owner"].as_str());
                    assert_eq!((put, &now), (made.is_some(), made.unwrap_or(mine)), "{mine} {theirs} {days:?}");
                }
            }
        }
        fs::remove_dir_all(&library).ok();
    }

    #[test]
    fn a_reader_added_by_hand_is_known_by_its_address() {
        let tmp = std::env::temp_dir().join(format!("armarius-reader-by-mail-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data) = (tmp.join("library"), tmp.join("data"));
        crate::folder::ensure_marker(&library, 0).unwrap();
        fs::create_dir_all(&data).unwrap();
        let added = add_by_mail(&library, "  Ada's   Kindle ", "kindle", " ada_1@kindle.com ").unwrap();
        assert!(added.key.starts_with(BY_MAIL), "{}", added.key);
        assert_eq!((added.name.as_str(), added.profile.as_str(), added.address.as_deref(), added.seen_at.as_str()), ("Ada's Kindle", "kindle", Some("ada_1@kindle.com"), ""));
        assert_eq!(added.mail_formats, ["EPUB", "PDF", "TXT", "RTF", "HTML"]);
        assert_eq!(known(&library, &data), vec![added.clone()]);
        // it is a reader like the others: an owner, a colour
        set_owner(&library, &added.key, "Ada").unwrap();
        set_color(&library, &added.key, Some("#102030")).unwrap();
        let seen = known(&library, &data).remove(0);
        assert_eq!((seen.owner.as_deref(), seen.color.as_deref(), seen.address.as_deref()), (Some("Ada"), Some("#102030"), Some("ada_1@kindle.com")));
        // what is not an address is refused, and what was there stays
        for wrong in ["ada", "ada@", "ada@kindle.com\r\nRCPT TO:<b@example.org>", "Ada <ada@kindle.com>"] {
            assert_eq!(set_address(&library, &added.key, Some(wrong)).unwrap_err().code, "mailBadAddress", "{wrong}");
        }
        assert_eq!(add_by_mail(&library, "Other", "kindle", "nowhere").unwrap_err().code, "mailBadAddress");
        assert_eq!(known(&library, &data).len(), 1);
        // no address: nothing is taken by mail
        set_address(&library, &added.key, Some("  ")).unwrap();
        let seen = known(&library, &data).remove(0);
        assert_eq!((seen.address, seen.mail_formats), (None, Vec::<&str>::new()));
        forget(&library, &added.key).unwrap();
        assert!(known(&library, &data).is_empty());
        fs::remove_dir_all(&tmp).ok();
    }
}
