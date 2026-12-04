//! Creating Armarius's library from a calibre library: every book is copied into its own
//! folder with its cover and its card. The calibre library is only read.
//!
//! Each file is read back after it is copied and compared with the original (SHA-256). The work
//! can be stopped and started again: books already copied are not copied twice, and a card that
//! exists is never overwritten.

use super::card::{BookFile, CARD_FILE, CARD_FORMAT, COVER_FILE, CalibreOrigin, Card, EXTRAS_DIR, Origin, SeriesRef, tmp_path};
use super::{ensure_marker, index, names, read_marker, stat};
use crate::calibre::{self, Book, Details};
use crate::durable;
use crate::error::{AppError, AppResult};
use crate::library::{self, LibraryView};
use rayon::prelude::*;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::Instant;

/// Files a sync service or the system leaves in a folder that is otherwise empty.
const IGNORED: [&str; 3] = ["desktop.ini", "thumbs.db", ".ds_store"];

/// What creating the library in a given folder would mean.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub target: String,
    /// "new": the folder is empty or does not exist. "resume": it already is an Armarius library
    /// (a creation that was stopped, or books to add). "notEmpty", "insideCalibre",
    /// "containsCalibre": the folder cannot be used.
    pub state: &'static str,
    pub books: usize,
    pub files: usize,
    /// Size of the books and covers to copy.
    pub bytes: u64,
    /// Free space on the target's disk, when the system tells.
    pub free_bytes: Option<u64>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    /// "prepare", "copy", "index".
    pub step: &'static str,
    pub done: usize,
    pub total: usize,
    pub bytes_done: u64,
    pub bytes_total: u64,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    pub book: i64,
    pub title: String,
    pub detail: String,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub books: usize,
    /// Books already in the folder, left as they were.
    pub books_kept: usize,
    pub files_copied: usize,
    pub bytes_copied: u64,
    /// Files calibre lists but that are not in its folder.
    pub missing_files: Vec<Problem>,
    /// Books that could not be copied.
    pub failed: Vec<Problem>,
    /// Books whose folder was checked at the end: card readable, every file there with its size.
    pub verified: usize,
    pub cancelled: bool,
    pub seconds: f64,
    /// The library, now read from the new folder. Absent when the work was stopped or a book
    /// could not be copied: Armarius then keeps showing the calibre library.
    pub view: Option<LibraryView>,
}

/// The path with links and `..` resolved, even when its last parts do not exist yet.
fn resolved(path: &Path) -> PathBuf {
    let mut existing = path.to_path_buf();
    let mut rest: Vec<std::ffi::OsString> = Vec::new();
    loop {
        if let Ok(real) = fs::canonicalize(&existing) {
            let mut out = real;
            for part in rest.iter().rev() {
                out.push(part);
            }
            return out;
        }
        match (existing.parent(), existing.file_name()) {
            (Some(parent), Some(name)) => {
                rest.push(name.to_os_string());
                existing = parent.to_path_buf();
            }
            _ => return path.to_path_buf(),
        }
    }
}

pub(crate) fn is_empty_folder(path: &Path) -> bool {
    let Ok(entries) = fs::read_dir(path) else { return !path.exists() };
    entries.flatten().all(|e| IGNORED.contains(&e.file_name().to_string_lossy().to_lowercase().as_str()))
}

fn target_state(calibre: &Path, target: &Path) -> &'static str {
    let (source, dest) = (resolved(calibre), resolved(target));
    if dest.starts_with(&source) {
        return "insideCalibre";
    }
    if source.starts_with(&dest) {
        return "containsCalibre";
    }
    if read_marker(target).is_some() {
        return "resume";
    }
    if is_empty_folder(target) { "new" } else { "notEmpty" }
}

fn free_space(target: &Path) -> Option<u64> {
    let mut path = target;
    loop {
        if path.exists() {
            return fs4::available_space(path).ok();
        }
        path = path.parent()?;
    }
}

/// The calibre library, as the snapshot kept in the data folder describes it.
pub(super) struct Snapshot {
    pub(super) books: Vec<Book>,
    pub(super) details: HashMap<i64, Details>,
    pub(super) library_id: Option<String>,
}

pub(super) fn read_calibre(data: &Path) -> AppResult<Snapshot> {
    let db = library::snapshot_path(data);
    Ok(Snapshot { books: calibre::read_books(&db)?, details: calibre::read_details(&db)?, library_id: calibre::library_id(&db) })
}

pub fn plan(calibre: &Path, data: &Path, target: &Path) -> AppResult<Plan> {
    library::copy_database(calibre, data)?;
    let Snapshot { books, details, .. } = read_calibre(data)?;
    let files: usize = details.values().map(|d| d.files.len()).sum();
    let file_bytes: u64 = details.values().flat_map(|d| d.files.iter().map(|f| f.size)).sum();
    let cover_bytes: u64 = books.par_iter().filter(|b| b.has_cover).map(|b| stat(&calibre.join(&b.path).join(COVER_FILE)).map(|(_, size)| size).unwrap_or(0)).sum();
    Ok(Plan { target: target.to_string_lossy().into_owned(), state: target_state(calibre, target), books: books.len(), files, bytes: file_bytes + cover_bytes, free_bytes: free_space(target) })
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn hash_file(path: &Path) -> std::io::Result<(String, u64)> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    let mut size = 0u64;
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
        size += n as u64;
    }
    Ok((hex(&hasher.finalize()), size))
}

/// Copies a file and checks the copy: the bytes written, read back, must be the bytes read.
/// The copy appears under its final name only once it is complete, on the disk and checked.
pub(crate) fn copy_checked(source: &Path, target: &Path, cancel: &AtomicBool, copied: &AtomicU64) -> Result<(String, u64), String> {
    let tmp = tmp_path(target);
    let outcome = (|| -> Result<(String, u64), String> {
        let mut input = File::open(source).map_err(|e| format!("{}: {e}", source.display()))?;
        let modified = input.metadata().and_then(|m| m.modified()).ok();
        let mut output = File::create(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
        let mut hasher = Sha256::new();
        let mut buffer = vec![0u8; 1 << 20];
        let mut size = 0u64;
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err("cancelled".into());
            }
            let n = input.read(&mut buffer).map_err(|e| format!("{}: {e}", source.display()))?;
            if n == 0 {
                break;
            }
            hasher.update(&buffer[..n]);
            output.write_all(&buffer[..n]).map_err(|e| format!("{}: {e}", tmp.display()))?;
            size += n as u64;
            copied.fetch_add(n as u64, Ordering::Relaxed);
        }
        // keep the file's date: the book is not newer because it was copied
        if let Some(modified) = modified {
            let _ = output.set_modified(modified);
        }
        // on the disk, not only in the system's memory: the original may be taken away once this returns
        durable::sync(&output).map_err(|e| format!("{}: {e}", tmp.display()))?;
        drop(output);
        let expected = hex(&hasher.finalize());
        let (written, written_size) = hash_file(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
        if written != expected || written_size != size {
            return Err(format!("{}: the copy differs from the original", target.display()));
        }
        durable::rename(&tmp, target).map_err(|e| format!("{}: {e}", target.display()))?;
        Ok((expected, size))
    })();
    if outcome.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    outcome
}

/// The card of a book as calibre describes it.
pub(super) fn card_from_calibre(book: &Book, details: &Details, library_id: &Option<String>) -> Card {
    let cycle = book.custom_series.iter().find(|c| c.label == "cycle").or(book.custom_series.first());
    Card {
        format: CARD_FORMAT,
        id: book.uuid.clone().filter(|u| !u.trim().is_empty()).unwrap_or_else(|| uuid::Uuid::new_v4().to_string()),
        title: book.title.clone(),
        sort_title: Some(book.sort.clone()).filter(|s| !s.is_empty()),
        authors: book.authors.clone(),
        author_sort: Some(book.author_sort.clone()).filter(|s| !s.is_empty()),
        series: book.series.as_ref().map(|name| SeriesRef { name: name.clone(), index: Some(book.series_index) }),
        cycle: cycle.map(|c| SeriesRef { name: c.value.clone(), index: c.index }),
        tags: book.tags.clone(),
        languages: book.languages.clone(),
        published: book.pubdate.clone(),
        publisher: details.publisher.clone(),
        identifiers: details.identifiers.clone(),
        description: details.comments.clone(),
        rating: book.rating.map(|r| r as f64 / 2.0),
        added: book.added.clone(),
        origin: Some(Origin { calibre: Some(CalibreOrigin { id: book.id, library: library_id.clone() }) }),
        ..Default::default()
    }
}

/// True when the folder holds everything its card lists.
fn folder_is_complete(dir: &Path, card: &Card) -> bool {
    card.files.iter().all(|f| stat(&dir.join(&f.name)).is_some_and(|(_, size)| size == f.size)) && card.cover.as_ref().is_none_or(|cover| dir.join(cover).is_file())
}

enum Outcome {
    /// Already there and complete.
    Kept,
    Copied {
        files: usize,
        missing: Vec<String>,
    },
    Failed(String),
    Cancelled,
}

#[allow(clippy::too_many_arguments)]
fn copy_book(calibre: &Path, target: &Path, folder: &str, book: &Book, details: &Details, library_id: &Option<String>, cancel: &AtomicBool, copied: &AtomicU64) -> Outcome {
    let source = calibre.join(&book.path);
    let dir = target.join(folder);
    // A card that exists is never overwritten: the book may have been sorted since.
    if dir.join(CARD_FILE).is_file() {
        return match Card::read(&dir) {
            Ok(card) if folder_is_complete(&dir, &card) => Outcome::Kept,
            Ok(_) => Outcome::Failed(format!("{}: files are missing from this folder", dir.display())),
            Err(e) => Outcome::Failed(e.detail),
        };
    }
    let step = |result: Result<(String, u64), String>| match result {
        Err(e) if e == "cancelled" => Err(Outcome::Cancelled),
        Err(e) => Err(Outcome::Failed(e)),
        Ok(done) => Ok(done),
    };
    let outcome = (|| -> Result<Outcome, Outcome> {
        fs::create_dir_all(&dir).map_err(|e| Outcome::Failed(format!("{}: {e}", dir.display())))?;
        let mut card = card_from_calibre(book, details, library_id);
        let stem = names::file_stem(&book.authors, &book.title);
        let mut missing = Vec::new();
        for file in &details.files {
            let from = source.join(file.file_name());
            if !from.is_file() {
                missing.push(file.file_name());
                continue;
            }
            let name = format!("{stem}.{}", file.format.to_lowercase());
            let (sha256, size) = step(copy_checked(&from, &dir.join(&name), cancel, copied))?;
            card.files.push(BookFile { name, format: file.format.to_uppercase(), size, sha256: Some(sha256), converted: None });
        }
        let cover = source.join(COVER_FILE);
        if cover.is_file() {
            step(copy_checked(&cover, &dir.join(COVER_FILE), cancel, copied))?;
            card.cover = Some(COVER_FILE.to_string());
        }
        // calibre's "data" folder: other files kept with the book
        if let Ok(entries) = fs::read_dir(source.join("data")) {
            for entry in entries.flatten().filter(|e| e.path().is_file()) {
                let extras = dir.join(EXTRAS_DIR);
                fs::create_dir_all(&extras).map_err(|e| Outcome::Failed(format!("{}: {e}", extras.display())))?;
                let name = names::clean(&entry.file_name().to_string_lossy(), 120);
                step(copy_checked(&entry.path(), &extras.join(name), cancel, copied))?;
            }
        }
        // the card last: a folder with a card is a complete book
        card.write(&dir).map_err(|e| Outcome::Failed(e.detail))?;
        Ok(Outcome::Copied { files: card.files.len(), missing })
    })();
    match outcome {
        Ok(outcome) | Err(outcome) => outcome,
    }
}

/// Books already in the target (from an earlier run): calibre id → folder, and the folders that
/// are taken. A folder without a card is not: it is what a stopped copy left, and the same book
/// gets the same name again.
fn existing_books(target: &Path, library_id: &Option<String>) -> AppResult<(HashMap<i64, String>, HashSet<String>)> {
    let folders = index::book_folders(target)?;
    let cards: Vec<(String, Option<Card>)> = folders.par_iter().map(|f| (f.folder.clone(), Card::read(&target.join(&f.folder)).ok())).collect();
    let mut by_calibre = HashMap::new();
    let mut taken = HashSet::new();
    for (folder, card) in cards {
        taken.insert(names::key(&folder));
        let Some(origin) = card.and_then(|c| c.origin).and_then(|o| o.calibre) else { continue };
        if origin.library.is_none() || origin.library == *library_id {
            by_calibre.entry(origin.id).or_insert(folder);
        }
    }
    Ok((by_calibre, taken))
}

pub fn create<F>(calibre: &Path, data: &Path, target: &Path, now: i64, cancel: &AtomicBool, progress: F) -> AppResult<Report>
where
    F: Fn(Progress) + Sync,
{
    let started = Instant::now();
    progress(Progress { step: "prepare", done: 0, total: 0, bytes_done: 0, bytes_total: 0 });
    let plan = plan(calibre, data, target)?;
    match plan.state {
        "notEmpty" => return Err(AppError::new("targetNotEmpty", target.display())),
        "insideCalibre" | "containsCalibre" => return Err(AppError::new("targetInsideCalibre", target.display())),
        _ => {}
    }
    if let Some(free) = plan.free_bytes
        && plan.state == "new"
        && free < plan.bytes
    {
        return Err(AppError::new("notEnoughSpace", target.display()));
    }
    let Snapshot { books, details, library_id } = read_calibre(data)?;
    ensure_marker(target, now)?;

    // Folder of each book: the one it already has, else a new one. Decided in the order of the
    // books so that two runs give the same names.
    let (existing, mut taken) = existing_books(target, &library_id)?;
    let mut folders: Vec<String> = Vec::with_capacity(books.len());
    for book in &books {
        let folder = existing.get(&book.id).cloned().unwrap_or_else(|| names::book_dir(&book.authors, &book.title, &taken));
        taken.insert(names::key(&folder));
        folders.push(folder);
    }

    let total = books.len();
    let done = AtomicUsize::new(0);
    let copied = AtomicU64::new(0);
    let empty = Details::default();
    let problems: Mutex<(Vec<Problem>, Vec<Problem>)> = Mutex::new((Vec::new(), Vec::new()));
    let kept = AtomicUsize::new(0);
    let files_copied = AtomicUsize::new(0);
    let report_progress = |step| {
        progress(Progress { step, done: done.load(Ordering::Relaxed), total, bytes_done: copied.load(Ordering::Relaxed), bytes_total: plan.bytes });
    };
    report_progress("copy");

    // A few copies at a time: faster than one, without drowning a disk or a sync client.
    let pool = rayon::ThreadPoolBuilder::new().num_threads(4).build().map_err(|e| AppError::new("internal", e))?;
    pool.install(|| {
        books.par_iter().zip(folders.par_iter()).for_each(|(book, folder)| {
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            let outcome = copy_book(calibre, target, folder, book, details.get(&book.id).unwrap_or(&empty), &library_id, cancel, &copied);
            match outcome {
                Outcome::Kept => {
                    kept.fetch_add(1, Ordering::Relaxed);
                }
                Outcome::Copied { files, missing } => {
                    files_copied.fetch_add(files, Ordering::Relaxed);
                    if !missing.is_empty() {
                        let mut p = problems.lock().expect("problems");
                        p.0.extend(missing.into_iter().map(|file| Problem { book: book.id, title: book.title.clone(), detail: file }));
                    }
                }
                Outcome::Failed(detail) => {
                    problems.lock().expect("problems").1.push(Problem { book: book.id, title: book.title.clone(), detail });
                }
                Outcome::Cancelled => return,
            }
            done.fetch_add(1, Ordering::Relaxed);
            report_progress("copy");
        });
    });

    let cancelled = cancel.load(Ordering::Relaxed);
    let (mut missing_files, mut failed) = problems.into_inner().expect("problems");
    missing_files.sort_by_key(|p| p.book);
    failed.sort_by_key(|p| p.book);

    // Final check, from the folder itself: every book has a readable card and its files.
    let verified = books
        .par_iter()
        .zip(folders.par_iter())
        .filter(|(book, folder)| {
            let dir = target.join(folder.as_str());
            Card::read(&dir).is_ok_and(|card| card.calibre_id() == Some(book.id) && folder_is_complete(&dir, &card))
        })
        .count();

    // The app moves to the new folder only when every book is in it.
    let mut view = None;
    if !cancelled && failed.is_empty() && verified == total {
        report_progress("index");
        // (the configuration named the calibre library when it was first read in the window, a
        // view that is gone: it is named here)
        let mut config = library::read_config(data).unwrap_or(library::Config { calibre_library: String::new(), imported_at: 0, library_folder: None });
        config.calibre_library = calibre.to_string_lossy().into_owned();
        config.library_folder = Some(target.to_string_lossy().into_owned());
        library::write_config(data, &config)?;
        index::scan(target, data, |_, _| {})?;
        view = library::load(data)?;
    }
    Ok(Report {
        books: total,
        books_kept: kept.into_inner(),
        files_copied: files_copied.into_inner(),
        bytes_copied: copied.into_inner(),
        missing_files,
        failed,
        verified,
        cancelled,
        seconds: started.elapsed().as_secs_f64(),
        view,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use rusqlite::Connection;

    /// A calibre library with three books: two with the same author and title, one whose file is gone.
    pub(crate) fn calibre_library(root: &Path) {
        fs::create_dir_all(root).unwrap();
        let conn = Connection::open(root.join("metadata.db")).unwrap();
        conn.execute_batch(
            "CREATE TABLE books (id INTEGER PRIMARY KEY, title TEXT, sort TEXT, author_sort TEXT, series_index REAL, pubdate TEXT, timestamp TEXT, has_cover BOOL, path TEXT, uuid TEXT);
             CREATE TABLE authors (id INTEGER PRIMARY KEY, name TEXT);
             CREATE TABLE books_authors_link (id INTEGER PRIMARY KEY, book INTEGER, author INTEGER);
             CREATE TABLE tags (id INTEGER PRIMARY KEY, name TEXT);
             CREATE TABLE books_tags_link (id INTEGER PRIMARY KEY, book INTEGER, tag INTEGER);
             CREATE TABLE languages (id INTEGER PRIMARY KEY, lang_code TEXT);
             CREATE TABLE books_languages_link (id INTEGER PRIMARY KEY, book INTEGER, lang_code INTEGER, item_order INTEGER);
             CREATE TABLE data (id INTEGER PRIMARY KEY, book INTEGER, format TEXT, uncompressed_size INTEGER, name TEXT);
             CREATE TABLE series (id INTEGER PRIMARY KEY, name TEXT);
             CREATE TABLE books_series_link (id INTEGER PRIMARY KEY, book INTEGER, series INTEGER);
             CREATE TABLE ratings (id INTEGER PRIMARY KEY, rating INTEGER);
             CREATE TABLE books_ratings_link (id INTEGER PRIMARY KEY, book INTEGER, rating INTEGER);
             CREATE TABLE comments (id INTEGER PRIMARY KEY, book INTEGER, text TEXT);
             CREATE TABLE publishers (id INTEGER PRIMARY KEY, name TEXT);
             CREATE TABLE books_publishers_link (id INTEGER PRIMARY KEY, book INTEGER, publisher INTEGER);
             CREATE TABLE identifiers (id INTEGER PRIMARY KEY, book INTEGER, type TEXT, val TEXT);
             CREATE TABLE custom_columns (id INTEGER PRIMARY KEY, label TEXT, name TEXT, datatype TEXT);
             CREATE TABLE library_id (id INTEGER PRIMARY KEY, uuid TEXT);
             INSERT INTO library_id (uuid) VALUES ('lib-1');
             INSERT INTO authors VALUES (1, 'Terry Pratchett');
             INSERT INTO series VALUES (1, 'Discworld');
             INSERT INTO tags VALUES (1, 'Fantasy');
             INSERT INTO languages VALUES (1, 'eng');
             INSERT INTO ratings VALUES (1, 8);
             INSERT INTO publishers VALUES (1, 'Gollancz');
             INSERT INTO books VALUES (7, 'Mort: a novel?', 'Mort', 'Pratchett, Terry', 4.0, '1987-10-31 23:00:00+00:00', '2021-01-09 16:11:28+00:00', 1, 'Terry Pratchett/Mort (7)', 'uuid-7');
             INSERT INTO books VALUES (8, 'Mort: a novel?', 'Mort', 'Pratchett, Terry', 1.0, '0101-01-01 00:00:00+00:00', '2021-01-10 16:11:28+00:00', 0, 'Terry Pratchett/Mort (8)', 'uuid-8');
             INSERT INTO books VALUES (9, 'Sourcery', 'Sourcery', 'Pratchett, Terry', 1.0, NULL, NULL, 0, 'Terry Pratchett/Sourcery (9)', NULL);
             INSERT INTO books_authors_link (book, author) VALUES (7, 1), (8, 1), (9, 1);
             INSERT INTO books_series_link (book, series) VALUES (7, 1);
             INSERT INTO books_tags_link (book, tag) VALUES (7, 1);
             INSERT INTO books_languages_link (book, lang_code, item_order) VALUES (7, 1, 0);
             INSERT INTO books_ratings_link (book, rating) VALUES (7, 1);
             INSERT INTO books_publishers_link (book, publisher) VALUES (7, 1);
             INSERT INTO comments (book, text) VALUES (7, '<p>Death takes an apprentice.</p>');
             INSERT INTO identifiers (book, type, val) VALUES (7, 'isbn', '9780552131063');
             INSERT INTO data (book, format, uncompressed_size, name) VALUES (7, 'EPUB', 9, 'Mort - Terry Pratchett'), (7, 'PDF', 3, 'Mort - Terry Pratchett'),
                 (8, 'EPUB', 6, 'Mort - Terry Pratchett'), (9, 'EPUB', 5, 'Sourcery - Terry Pratchett');",
        )
        .unwrap();
        let book = |folder: &str, files: &[(&str, &[u8])]| {
            let dir = root.join("Terry Pratchett").join(folder);
            fs::create_dir_all(&dir).unwrap();
            for (name, bytes) in files {
                fs::create_dir_all(dir.join(name).parent().unwrap()).unwrap();
                fs::write(dir.join(name), bytes).unwrap();
            }
        };
        book("Mort (7)", &[("Mort - Terry Pratchett.epub", b"the novel"), ("Mort - Terry Pratchett.pdf", b"pdf"), ("cover.jpg", b"cover"), ("data/cover-reserve.jpg", b"spare")]);
        book("Mort (8)", &[("Mort - Terry Pratchett.epub", b"second")]);
        book("Sourcery (9)", &[]);
    }

    #[test]
    fn creates_a_library_and_resumes() {
        let tmp = std::env::temp_dir().join(format!("armarius-create-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (source, data, target) = (tmp.join("calibre"), tmp.join("data"), tmp.join("My library"));
        calibre_library(&source);
        let before = fs::read(source.join("metadata.db")).unwrap();

        // a folder that cannot be used is refused before anything is written
        assert_eq!(plan(&source, &data, &source.join("inside")).unwrap().state, "insideCalibre");
        assert_eq!(plan(&source, &data, &tmp).unwrap().state, "containsCalibre");
        fs::create_dir_all(tmp.join("photos")).unwrap();
        fs::write(tmp.join("photos/holiday.jpg"), b"x").unwrap();
        assert_eq!(plan(&source, &data, &tmp.join("photos")).unwrap().state, "notEmpty");
        let cancel = AtomicBool::new(false);
        assert_eq!(create(&source, &data, &tmp.join("photos"), 0, &cancel, |_| {}).unwrap_err().code, "targetNotEmpty");

        let first = plan(&source, &data, &target).unwrap();
        assert_eq!((first.state, first.books, first.files), ("new", 3, 4));
        let report = create(&source, &data, &target, 1_795_429_800, &cancel, |_| {}).unwrap();
        assert_eq!((report.books, report.books_kept, report.files_copied, report.verified), (3, 0, 3, 3));
        assert!(report.failed.is_empty());
        assert_eq!(report.missing_files.len(), 1);
        assert_eq!(report.missing_files[0].detail, "Sourcery - Terry Pratchett.epub");

        // one folder per book, named for people; the two "Mort" do not collide
        let dir = target.join("Terry Pratchett/Mort a novel");
        assert_eq!(fs::read(dir.join("Mort a novel - Terry Pratchett.epub")).unwrap(), b"the novel");
        assert_eq!(fs::read(dir.join("Mort a novel - Terry Pratchett.pdf")).unwrap(), b"pdf");
        assert_eq!(fs::read(dir.join("cover.jpg")).unwrap(), b"cover");
        assert_eq!(fs::read(dir.join("extras/cover-reserve.jpg")).unwrap(), b"spare");
        assert_eq!(fs::read(target.join("Terry Pratchett/Mort a novel (2)/Mort a novel - Terry Pratchett.epub")).unwrap(), b"second");
        let card = Card::read(&dir).unwrap();
        assert_eq!((card.id.as_str(), card.title.as_str()), ("uuid-7", "Mort: a novel?"));
        assert_eq!(card.published.as_deref(), Some("1987-11-01"));
        assert_eq!(card.series, Some(SeriesRef { name: "Discworld".into(), index: Some(4.0) }));
        assert_eq!((card.rating, card.publisher.as_deref()), (Some(4.0), Some("Gollancz")));
        assert_eq!(card.identifiers["isbn"], "9780552131063");
        assert_eq!(card.description.as_deref(), Some("<p>Death takes an apprentice.</p>"));
        assert_eq!(card.files.len(), 2);
        assert_eq!(card.origin, Some(Origin { calibre: Some(CalibreOrigin { id: 7, library: Some("lib-1".into()) }) }));
        // a book without an identifier in calibre gets one
        assert!(!Card::read(&target.join("Terry Pratchett/Sourcery")).unwrap().id.is_empty());

        // the app now reads the new folder, with the same books under the same numbers
        let view = report.view.expect("view");
        assert_eq!((view.folder.as_str(), view.books.len()), (target.to_string_lossy().as_ref(), 3));
        assert_eq!(view.books.iter().map(|b| b.id).collect::<Vec<_>>(), vec![7, 8, 9]);
        assert_eq!(view.books[0].path, "Terry Pratchett/Mort a novel");
        assert_eq!(library::read_config(&data).unwrap().library_folder.as_deref(), Some(target.to_string_lossy().as_ref()));

        // a second run copies nothing and never rewrites a card
        let mut edited = Card::read(&dir).unwrap();
        edited.title = "Mort".into();
        edited.write(&dir).unwrap();
        let again = create(&source, &data, &target, 1_795_429_900, &cancel, |_| {}).unwrap();
        assert_eq!((again.books_kept, again.files_copied, again.verified), (3, 0, 3));
        assert_eq!(Card::read(&dir).unwrap().title, "Mort");

        // a book whose copy was stopped (no card yet) is copied again, in the same folder
        fs::remove_file(target.join("Terry Pratchett/Mort a novel (2)").join(CARD_FILE)).unwrap();
        let resumed = create(&source, &data, &target, 1_795_430_000, &cancel, |_| {}).unwrap();
        assert_eq!((resumed.books_kept, resumed.files_copied, resumed.verified), (2, 1, 3));
        assert_eq!(Card::read(&target.join("Terry Pratchett/Mort a novel (2)")).unwrap().id, "uuid-8");

        // stopped at once: nothing is half done, and the app does not move
        let other = tmp.join("Other");
        let stop = AtomicBool::new(true);
        let stopped = create(&source, &data, &other, 0, &stop, |_| {}).unwrap();
        assert!(stopped.cancelled && stopped.view.is_none() && stopped.verified == 0);

        // the calibre library was only read
        assert_eq!(fs::read(source.join("metadata.db")).unwrap(), before);
        assert!(!source.join("Terry Pratchett/Mort (7)/book.json").exists());
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_copy_is_checked_against_its_original() {
        let tmp = std::env::temp_dir().join(format!("armarius-copy-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let bytes: Vec<u8> = (0..3_000_000u32).map(|n| (n % 251) as u8).collect();
        fs::write(tmp.join("a.epub"), &bytes).unwrap();
        let (cancel, copied) = (AtomicBool::new(false), AtomicU64::new(0));
        let (hash, size) = copy_checked(&tmp.join("a.epub"), &tmp.join("b.epub"), &cancel, &copied).unwrap();
        assert_eq!((size, copied.load(Ordering::Relaxed)), (3_000_000, 3_000_000));
        assert_eq!(hash, hash_file(&tmp.join("b.epub")).unwrap().0);
        assert_eq!(fs::read(tmp.join("b.epub")).unwrap(), bytes);
        assert!(!fs::read_dir(&tmp).unwrap().flatten().any(|e| e.file_name().to_string_lossy().ends_with(".part")));
        assert!(copy_checked(&tmp.join("missing.epub"), &tmp.join("c.epub"), &cancel, &copied).is_err());
        assert!(!tmp.join("c.epub").exists() && !fs::read_dir(&tmp).unwrap().flatten().any(|e| e.file_name().to_string_lossy().ends_with(".part")));
        let _ = fs::remove_dir_all(&tmp);
    }
}
