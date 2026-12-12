//! Making a folder that already holds books Armarius's library, in place: nothing is copied.
//!
//! Two kinds of folders are recognised, besides an empty one and an Armarius library:
//!
//! - a calibre library (`metadata.db`): each book already has its folder. Armarius writes its
//!   card (`book.json`) next to the book's files, from what calibre knows about the book.
//!   calibre's own files (`metadata.db`, `metadata.opf`) and the book files are left as they are.
//! - a folder of book files, in any arrangement: a book alone in an `<Author>/<Title>` folder
//!   stays there; any other is moved into a folder of its own (a move on the same disk, not a
//!   copy). Each gets a card read from its file.
//!
//! A card that exists is never overwritten, so the work can be stopped and started again, and
//! nothing is ever deleted.

use super::add::{card_from_file, group};
use super::card::{self, BookFile, CARD_FILE, COVER_FILE, Card};
use super::create::{Problem, Snapshot, card_from_calibre, hash_file, is_empty_folder, read_calibre};
use super::{ensure_marker, index, names, read_marker};
use crate::bookfile;
use crate::calibre::{self, Details};
use crate::durable;
use crate::error::{AppError, AppResult};
use crate::library::{self, LibraryView};
use rayon::prelude::*;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;

/// How deep a folder is searched for books.
const MAX_DEPTH: usize = 8;

/// What a folder chosen as the library holds.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub target: String,
    /// "armarius": already an Armarius library. "calibre": a calibre library. "books": book
    /// files. "empty": nothing yet (a new library starts there). "nothing": files, but no book.
    pub kind: &'static str,
    pub books: usize,
    pub files: usize,
    pub bytes: u64,
    /// For "books": the books that will be moved into a folder of their own.
    pub to_move: usize,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    /// The adding's own steps, "read" and "cards" (the books given their card), then the reading
    /// of the folder's (`reading`): "opening", "folders", "index", "writing", "order".
    pub step: &'static str,
    pub done: usize,
    pub total: usize,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub kind: &'static str,
    /// Books that now have their card.
    pub books: usize,
    /// Among them, those that already had one.
    pub kept: usize,
    /// Books moved into a folder of their own.
    pub moved: usize,
    /// Files the earlier program lists but that are not in the folder.
    pub missing_files: Vec<Problem>,
    /// Books that could not be taken in.
    pub failed: Vec<Problem>,
    /// Files that are the copy of another book file: left where they were.
    pub duplicates: Vec<Problem>,
    pub cancelled: bool,
    pub seconds: f64,
    /// The library, read from the folder. Absent when the work was stopped.
    pub view: Option<LibraryView>,
}

// ---------------------------------------------------------------- What the folder holds

/// The book files of a folder that is not a library yet.
fn book_files(target: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        if depth > MAX_DEPTH {
            return;
        }
        let mut entries: Vec<PathBuf> = fs::read_dir(dir).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default();
        entries.sort();
        for entry in entries {
            if entry.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')) {
                continue;
            }
            if entry.is_dir() {
                walk(&entry, depth + 1, out);
            } else if entry.is_file() && bookfile::format_of(&entry).is_some() {
                out.push(entry);
            }
        }
    }
    let mut out = Vec::new();
    walk(target, 0, &mut out);
    out
}

/// One book among the files of a folder.
struct Loose {
    files: Vec<PathBuf>,
    /// The folder the book is in (relative to the library), when it is alone in an
    /// `<Author>/<Title>` folder: it then stays there.
    own_folder: Option<String>,
    /// The folder already has a card: the book is already taken in.
    carded: bool,
}

fn loose_books(target: &Path) -> Vec<Loose> {
    let groups = group(book_files(target));
    let dir_of = |files: &[PathBuf]| files[0].parent().map(Path::to_path_buf).unwrap_or_default();
    let mut per_dir: HashMap<PathBuf, usize> = HashMap::new();
    for files in &groups {
        *per_dir.entry(dir_of(files)).or_default() += 1;
    }
    groups
        .into_iter()
        .map(|files| {
            let dir = dir_of(&files);
            let parts: Vec<String> = dir.strip_prefix(target).map(|r| r.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect()).unwrap_or_default();
            let alone = parts.len() == 2 && per_dir.get(&dir) == Some(&1);
            Loose { carded: dir.join(CARD_FILE).is_file(), own_folder: alone.then(|| parts.join("/")), files }
        })
        .collect()
}

/// How many books and files calibre lists. Its database is read from a copy put aside: opening
/// the original, even to read, can make the database engine write files next to it.
fn calibre_counts(target: &Path) -> (usize, usize, u64) {
    let copy = std::env::temp_dir().join(format!("armarius-look-{}-{}.db", std::process::id(), uuid::Uuid::new_v4()));
    let wal = PathBuf::from(format!("{}-wal", copy.display()));
    if fs::copy(target.join("metadata.db"), &copy).is_err() {
        return (0, 0, 0);
    }
    if target.join("metadata.db-wal").is_file() {
        let _ = fs::copy(target.join("metadata.db-wal"), &wal);
    }
    let counts = read_counts(&copy);
    for leftover in [copy.clone(), wal, PathBuf::from(format!("{}-shm", copy.display()))] {
        let _ = fs::remove_file(leftover);
    }
    counts
}

fn read_counts(db: &Path) -> (usize, usize, u64) {
    let Ok(conn) = calibre::open_read_only(db) else { return (0, 0, 0) };
    let books = conn.query_row("SELECT count(*) FROM books", [], |r| r.get::<_, i64>(0)).unwrap_or(0);
    let (files, bytes) = conn.query_row("SELECT count(*), coalesce(sum(uncompressed_size), 0) FROM data", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))).unwrap_or((0, 0));
    (books.max(0) as usize, files.max(0) as usize, bytes.max(0) as u64)
}

/// Says what the folder holds, without changing anything.
pub fn inspect(target: &Path) -> AppResult<Found> {
    let found = |kind, books, files, bytes, to_move| Found { target: target.to_string_lossy().into_owned(), kind, books, files, bytes, to_move };
    if read_marker(target).is_some() {
        return Ok(found("armarius", index::book_folders(target)?.len(), 0, 0, 0));
    }
    if target.join("metadata.db").is_file() {
        let (books, files, bytes) = calibre_counts(target);
        return Ok(found("calibre", books, files, bytes, 0));
    }
    if is_empty_folder(target) {
        return Ok(found("empty", 0, 0, 0, 0));
    }
    let books = loose_books(target);
    if books.is_empty() {
        return Ok(found("nothing", 0, 0, 0, 0));
    }
    let files: Vec<&PathBuf> = books.iter().flat_map(|b| b.files.iter()).collect();
    let bytes = files.iter().filter_map(|f| fs::metadata(f).ok()).map(|m| m.len()).sum();
    Ok(found("books", books.len(), files.len(), bytes, books.iter().filter(|b| b.own_folder.is_none() && !b.carded).count()))
}

// ---------------------------------------------------------------- Taking the folder

/// Points this device at the library and reads it.
fn finish<F: Fn(Progress) + Sync>(data: &Path, target: &Path, now: i64, progress: &F) -> AppResult<Option<LibraryView>> {
    fs::create_dir_all(data)?;
    let mut config = library::read_config(data).unwrap_or(library::Config { calibre_library: String::new(), imported_at: 0, library_folder: None });
    config.imported_at = now.max(0) as u64;
    config.library_folder = Some(target.to_string_lossy().into_owned());
    library::write_config(data, &config)?;
    // the cards read into the index; the thumbnails are made once the library is open
    // (`library::load` sets them going)
    index::scan_in_steps(target, data, index::Thumbs::Later, reading(progress))?;
    library::load(data)
}

/// The steps of the reading of the folder, as the adding tells them after its own ("read",
/// "cards"): the index opened, the authors' folders listed, the cards read into the index
/// ("index"), the books written into it, the index put in order. Not the folders found, said
/// with the folders listed, nor the thumbnails, made once the library is open.
fn reading<F: Fn(Progress) + Sync>(progress: &F) -> impl Fn(library::Progress) + Sync + '_ {
    move |step| {
        let told = match step.step {
            "cards" => "index",
            "opening" => "opening",
            "folders" => "folders",
            "writing" => "writing",
            "order" => "order",
            _ => return,
        };
        progress(Progress { step: told, done: step.done, total: step.total });
    }
}

enum Outcome {
    Kept,
    Carded { missing: Vec<String> },
    Failed(String),
}

/// Writes the card of one calibre book next to its files.
fn card_calibre_book(target: &Path, book: &calibre::Book, details: &Details, library_id: &Option<String>) -> Outcome {
    let dir = target.join(&book.path);
    if dir.join(CARD_FILE).is_file() {
        return Outcome::Kept;
    }
    if !dir.is_dir() {
        return Outcome::Failed(format!("{}: the book's folder is missing", dir.display()));
    }
    let mut card = card_from_calibre(book, details, library_id);
    let mut missing = Vec::new();
    for file in &details.files {
        let name = file.file_name();
        match hash_file(&dir.join(&name)) {
            Ok((sha256, size)) => card.files.push(BookFile { name, format: file.format.to_uppercase(), size, sha256: Some(sha256), converted: None }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => missing.push(name),
            Err(e) => return Outcome::Failed(format!("{}: {e}", dir.join(&name).display())),
        }
    }
    if dir.join(COVER_FILE).is_file() {
        card.cover = Some(COVER_FILE.to_string());
    }
    match card.write(&dir) {
        Ok(()) => Outcome::Carded { missing },
        Err(e) => Outcome::Failed(e.detail),
    }
}

fn adopt_calibre<F: Fn(Progress) + Sync>(data: &Path, target: &Path, now: i64, cancel: &AtomicBool, progress: &F) -> AppResult<Report> {
    progress(Progress { step: "read", done: 0, total: 0 });
    // calibre's database is read from a copy, as always: the original is never opened for writing
    library::copy_database(target, data)?;
    let Snapshot { books, details, library_id } = read_calibre(data)?;
    ensure_marker(target, now)?;

    let total = books.len();
    let (done, kept) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let problems: Mutex<(Vec<Problem>, Vec<Problem>)> = Mutex::new((Vec::new(), Vec::new()));
    let empty = Details::default();
    progress(Progress { step: "cards", done: 0, total });
    // A few books at a time: each file is read once, to know it byte for byte.
    let pool = rayon::ThreadPoolBuilder::new().num_threads(4).build().map_err(|e| AppError::new("internal", e))?;
    pool.install(|| {
        books.par_iter().for_each(|book| {
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            match card_calibre_book(target, book, details.get(&book.id).unwrap_or(&empty), &library_id) {
                Outcome::Kept => {
                    kept.fetch_add(1, Ordering::Relaxed);
                }
                Outcome::Carded { missing } => {
                    if !missing.is_empty() {
                        problems.lock().expect("problems").0.extend(missing.into_iter().map(|file| Problem { book: book.id, title: book.title.clone(), detail: file }));
                    }
                }
                Outcome::Failed(detail) => problems.lock().expect("problems").1.push(Problem { book: book.id, title: book.title.clone(), detail }),
            }
            let n = done.fetch_add(1, Ordering::Relaxed) + 1;
            if n.is_multiple_of(10) || n == total {
                progress(Progress { step: "cards", done: n, total });
            }
        });
    });
    let cancelled = cancel.load(Ordering::Relaxed);
    let (mut missing_files, mut failed) = problems.into_inner().expect("problems");
    missing_files.sort_by_key(|p| p.book);
    failed.sort_by_key(|p| p.book);
    let view = if cancelled { None } else { finish(data, target, now, progress)? };
    Ok(Report { kind: "calibre", books: total - failed.len(), kept: kept.into_inner(), missing_files, failed, cancelled, view, ..Default::default() })
}

/// Takes in one book found among the files of the folder. Returns whether it was moved, or None
/// when every one of its files is the copy of a book already taken in.
fn card_loose_book(target: &Path, book: &Loose, known: &mut HashMap<String, String>, taken: &mut HashSet<String>, now: i64, duplicates: &mut Vec<Problem>) -> Result<Option<bool>, Problem> {
    let problem = |file: &Path, detail: String| Problem { book: 0, title: file.display().to_string(), detail };
    // the same bytes as a file already taken in: the copy is left where it is
    let mut fresh: Vec<(&PathBuf, String, u64)> = Vec::new();
    for file in &book.files {
        let (hash, size) = hash_file(file).map_err(|e| problem(file, e.to_string()))?;
        match known.get(&hash) {
            Some(title) => duplicates.push(problem(file, title.clone())),
            None => fresh.push((file, hash, size)),
        }
    }
    let Some((first, _, _)) = fresh.first() else { return Ok(None) };
    // the EPUB knows most about the book, then the Kindle formats, then the PDF
    let source = fresh.iter().map(|(f, _, _)| *f).min_by_key(|f| bookfile::knows_most(f)).unwrap_or(first);
    let meta = bookfile::read(source);
    let mut card = card_from_file(&meta, now);
    // a file that names no author, in an <Author>/<Title> folder: the folders say who and what
    if card.authors.is_empty()
        && let Some((author, title)) = book.own_folder.as_deref().and_then(|f| f.split_once('/'))
    {
        card.authors = vec![author.to_string()];
        card.author_sort = Some(card::author_sort(&card.authors)).filter(|s| !s.is_empty());
        card.title = title.to_string();
        card.sort_title = Some(card::title_sort(title, card.language()));
    }

    let (folder, moved) = match &book.own_folder {
        Some(folder) => (folder.clone(), false),
        None => {
            let mut folder = names::book_dir(&card.authors, &card.title, taken);
            while target.join(&folder).exists() {
                taken.insert(names::key(&folder));
                folder = names::book_dir(&card.authors, &card.title, taken);
            }
            (folder, true)
        }
    };
    taken.insert(names::key(&folder));
    let dir = target.join(&folder);
    fs::create_dir_all(&dir).map_err(|e| problem(&dir, e.to_string()))?;
    let stem = names::file_stem(&card.authors, &card.title);
    for (file, hash, size) in &fresh {
        let Some((format, extension)) = bookfile::format_of(file) else { continue };
        // a book that stays in its folder keeps the names of its files
        let name = if moved { format!("{stem}.{extension}") } else { file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default() };
        if card.files.iter().any(|f| f.name == name) {
            continue;
        }
        if moved {
            if dir.join(&name).exists() {
                return Err(problem(file, format!("{}: a file with this name is already there", dir.join(&name).display())));
            }
            // moved once the card says where it comes from (see `Card::renaming`)
            let from = file.strip_prefix(target).map_err(|_| problem(file, "outside the library".into()))?;
            card.renaming.insert(name.clone(), format!("../../{}", from.to_string_lossy().replace('\\', "/")));
        }
        card.files.push(BookFile { name, format, size: *size, sha256: Some(hash.clone()), converted: None });
    }
    let cover = dir.join(COVER_FILE);
    if !cover.is_file()
        && let Some(jpeg) = &meta.cover
    {
        durable::write(&cover, jpeg).map_err(|e| problem(&cover, e.to_string()))?;
    }
    if cover.is_file() {
        card.cover = Some(COVER_FILE.to_string());
    }
    card.write(&dir).map_err(|e| problem(&dir.join(CARD_FILE), e.detail))?;
    if !card.renaming.is_empty() {
        for (new, old) in &card.renaming {
            fs::rename(dir.join(old), dir.join(new)).map_err(|e| problem(&dir.join(old), e.to_string()))?;
        }
        card.renaming.clear();
        card.write(&dir).map_err(|e| problem(&dir.join(CARD_FILE), e.detail))?;
    }
    for (_, hash, _) in fresh {
        known.insert(hash, card.title.clone());
    }
    Ok(Some(moved))
}

/// Removes the folders the moved books left empty (never one that still holds something).
fn remove_emptied(target: &Path, dirs: &HashSet<PathBuf>) {
    let mut deepest: Vec<&PathBuf> = dirs.iter().collect();
    deepest.sort_by_key(|d| std::cmp::Reverse(d.components().count()));
    for dir in deepest {
        let mut dir = dir.as_path();
        // the system refuses to remove a folder that holds anything
        while dir != target && dir.starts_with(target) && fs::remove_dir(dir).is_ok() {
            let Some(parent) = dir.parent() else { break };
            dir = parent;
        }
    }
}

fn adopt_books<F: Fn(Progress) + Sync>(data: &Path, target: &Path, now: i64, cancel: &AtomicBool, progress: &F) -> AppResult<Report> {
    progress(Progress { step: "read", done: 0, total: 0 });
    ensure_marker(target, now)?;
    let mut report = Report { kind: "books", ..Default::default() };
    // what an earlier, stopped run already took in
    let mut known: HashMap<String, String> = HashMap::new();
    let mut taken: HashSet<String> = HashSet::new();
    for found in index::book_folders(target)? {
        taken.insert(names::key(&found.folder));
        let dir = target.join(&found.folder);
        // a file the run before was moving when it stopped (its card says from where) is moved now
        if Card::read(&dir).is_ok_and(|card| !card.renaming.is_empty()) {
            let _ = card::Open::at(&dir);
        }
        if let Ok(card) = Card::read(&dir) {
            for file in &card.files {
                if let Some(hash) = &file.sha256 {
                    known.insert(hash.clone(), card.title.clone());
                }
            }
        }
    }
    let books = loose_books(target);
    let total = books.len();
    let mut emptied: HashSet<PathBuf> = HashSet::new();
    progress(Progress { step: "cards", done: 0, total });
    for (n, book) in books.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            report.cancelled = true;
            break;
        }
        if book.carded {
            report.kept += 1;
            report.books += 1;
        } else {
            match card_loose_book(target, book, &mut known, &mut taken, now, &mut report.duplicates) {
                Ok(None) => {}
                Ok(Some(moved)) => {
                    report.books += 1;
                    if moved {
                        report.moved += 1;
                        emptied.extend(book.files.iter().filter_map(|f| f.parent().map(Path::to_path_buf)));
                    }
                }
                Err(problem) => report.failed.push(problem),
            }
        }
        progress(Progress { step: "cards", done: n + 1, total });
    }
    remove_emptied(target, &emptied);
    if !report.cancelled {
        report.view = finish(data, target, now, progress)?;
    }
    Ok(report)
}

/// Makes `target` this device's library, whatever it holds: an Armarius library is opened, an
/// empty folder becomes a new library, a calibre library or a folder of book files is taken in
/// where it is. A folder that holds files but no book is refused.
pub fn adopt<F: Fn(Progress) + Sync>(data: &Path, target: &Path, now: i64, cancel: &AtomicBool, progress: F) -> AppResult<Report> {
    let started = Instant::now();
    let mut report = match inspect(target)?.kind {
        "calibre" => adopt_calibre(data, target, now, cancel, &progress)?,
        "books" => adopt_books(data, target, now, cancel, &progress)?,
        "nothing" => return Err(AppError::new("targetNotEmpty", target.display())),
        kind => {
            let view = super::open_reporting(data, target, now, &reading(&progress))?;
            Report { kind, books: view.books, kept: view.books, view: Some(view), ..Default::default() }
        }
    };
    report.seconds = started.elapsed().as_secs_f64();
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bookfile::tests::{MORT_OPF, png, write_epub};
    use crate::folder::create::tests::calibre_library;

    fn tmp(name: &str) -> PathBuf {
        let tmp = std::env::temp_dir().join(format!("armarius-adopt-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        tmp
    }

    /// Every file under a folder, with its size: to see that nothing moved or changed.
    fn listing(root: &Path) -> Vec<(String, u64)> {
        fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, u64)>) {
            for entry in fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(root, &path, out);
                } else {
                    out.push((path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"), fs::metadata(&path).unwrap().len()));
                }
            }
        }
        let mut out = Vec::new();
        walk(root, root, &mut out);
        out.sort();
        out
    }

    #[test]
    fn takes_a_calibre_library_where_it_is() {
        let tmp = tmp("calibre");
        let (library, data) = (tmp.join("Calibre Library"), tmp.join("data"));
        calibre_library(&library);
        let before = listing(&library);
        let found = inspect(&library).unwrap();
        assert_eq!((found.kind, found.books), ("calibre", 3));
        assert_eq!(listing(&library), before, "looking changes nothing");

        let told = Mutex::new(Vec::new());
        let report = adopt(&data, &library, 1_795_429_800, &AtomicBool::new(false), |p| told.lock().unwrap().push((p.step, p.done, p.total))).unwrap();
        assert_eq!((report.kind, report.books, report.kept, report.failed.len(), report.cancelled), ("calibre", 3, 0, 0, false));
        // each step said, from the folder read to the index put in order: the cards given to the
        // books, then the reading of the folder into the index, its writing counted to the end
        // (until 2026-12-12, the bar stayed at the cards' last count while the index was written)
        let told = told.into_inner().unwrap();
        assert_eq!(told.first(), Some(&("read", 0, 0)));
        for step in [("cards", 3, 3), ("opening", 0, 0), ("folders", 1, 1), ("index", 3, 3), ("writing", 0, 3), ("writing", 3, 3)] {
            assert!(told.contains(&step), "{step:?} in {told:?}");
        }
        assert_eq!(told.last(), Some(&("order", 0, 0)));
        let order: Vec<&str> = told.iter().map(|(step, _, _)| *step).collect();
        let steps = ["read", "cards", "opening", "folders", "index", "writing", "order"];
        assert!(order.is_sorted_by_key(|step| steps.iter().position(|s| s == step)), "{order:?}");
        assert_eq!(report.missing_files.len(), 1);
        let view = report.view.unwrap();
        assert_eq!(view.books, 3);
        // the books keep calibre's numbers, and their files did not move
        let mut ids: Vec<i64> = crate::folder::index::load(&data).unwrap().iter().map(|b| b.id).collect();
        ids.sort();
        assert_eq!(ids, vec![7, 8, 9]);
        // nothing was moved, renamed or changed: only cards and the library's marker were added
        let after = listing(&library);
        let added: Vec<&str> = after.iter().filter(|f| !before.contains(f)).map(|(name, _)| name.as_str()).collect();
        assert_eq!(added.iter().filter(|name| name.ends_with("/book.json")).count(), 3);
        assert_eq!(added.len(), 4, "{added:?}");
        assert!(added.contains(&"armarius.json"));
        assert!(before.iter().all(|f| after.contains(f)));
        // each card names the files that are there, read byte for byte
        let first = crate::folder::index::load(&data).unwrap().into_iter().find(|b| b.id == 7).unwrap();
        assert_eq!(first.path, "Terry Pratchett/Mort (7)");
        let card = Card::read(&library.join(&first.path)).unwrap();
        assert_eq!((card.calibre_id(), card.title.as_str(), card.cover.as_deref()), (Some(7), "Mort: a novel?", Some(COVER_FILE)));
        assert!(!card.files.is_empty() && card.files.iter().all(|f| library.join(&first.path).join(&f.name).is_file() && f.sha256.as_ref().is_some_and(|h| h.len() == 64)));

        // again: every card is kept as it is (a book sorted since is not overwritten)
        let mut edited = card.clone();
        edited.title = "Sorted since".into();
        edited.write(&library.join(&first.path)).unwrap();
        let told = Mutex::new(Vec::new());
        let again = adopt(&data, &library, 1_795_429_900, &AtomicBool::new(false), |p| told.lock().unwrap().push((p.step, p.done, p.total))).unwrap();
        assert_eq!((again.kind, again.books), ("armarius", 3));
        // an Armarius library taken again is read with its steps said too: the one card changed
        // read and written, nothing put in order for all
        let told = told.into_inner().unwrap();
        assert_eq!(told.first(), Some(&("opening", 0, 0)));
        assert!(told.ends_with(&[("index", 1, 1), ("writing", 0, 1), ("writing", 1, 1)]), "{told:?}");
        assert_eq!(Card::read(&library.join(&first.path)).unwrap().title, "Sorted since");
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(tmp);
    }

    #[test]
    fn takes_a_folder_of_book_files() {
        let tmp = tmp("books");
        let (library, data) = (tmp.join("My books"), tmp.join("data"));
        fs::create_dir_all(library.join("Terry Pratchett/Sourcery")).unwrap();
        fs::create_dir_all(library.join("to read/later")).unwrap();
        fs::create_dir_all(library.join("photos")).unwrap();
        // a book alone in an Author/Title folder: stays; loose files: each gets its folder
        fs::write(library.join("Terry Pratchett/Sourcery/sourcery.mobi"), b"sourcery").unwrap();
        fs::write(library.join("Terry Pratchett/Sourcery/notes.txt.bak"), b"mine").unwrap();
        write_epub(&library.join("download (3).epub"), MORT_OPF, Some(("images/the cover.png", &png(80, 120))));
        fs::write(library.join("download (3).pdf"), b"the same book, as a PDF").unwrap();
        fs::write(library.join("to read/later/Eric - Terry Pratchett.azw3"), b"eric").unwrap();
        fs::write(library.join("to read/later/Eric copy - Terry Pratchett.azw3"), b"eric").unwrap();
        fs::write(library.join("photos/holiday.jpg"), b"not a book").unwrap();

        let found = inspect(&library).unwrap();
        assert_eq!((found.kind, found.books, found.files, found.to_move), ("books", 4, 5, 3));
        let report = adopt(&data, &library, 1_795_429_800, &AtomicBool::new(false), |_| {}).unwrap();
        assert_eq!((report.kind, report.books, report.moved, report.failed.len(), report.duplicates.len()), ("books", 3, 2, 0, 1));
        let view = report.view.unwrap();
        assert_eq!(view.books, 3);
        // the book that had its folder kept it, and its file's name
        let sourcery = Card::read(&library.join("Terry Pratchett/Sourcery")).unwrap();
        assert_eq!(sourcery.files[0].name, "sourcery.mobi");
        assert!(library.join("Terry Pratchett/Sourcery/notes.txt.bak").is_file());
        // the loose EPUB and its PDF are one book, in its folder, with the cover found in the EPUB
        let mort = library.join("Terry Pratchett/Mort");
        assert_eq!(Card::read(&mort).unwrap().files.len(), 2);
        assert!(mort.join("Mort - Terry Pratchett.epub").is_file() && mort.join(COVER_FILE).is_file());
        assert!(!library.join("download (3).epub").exists());
        // the copy of a book stays where it was; what is not a book is not touched
        assert!(library.join("Terry Pratchett/Eric/Eric - Terry Pratchett.azw3").is_file());
        assert!(library.join("to read/later/Eric copy - Terry Pratchett.azw3").is_file());
        assert!(library.join("photos/holiday.jpg").is_file());

        // a folder with files but no book is refused, an empty one starts a library
        assert_eq!(adopt(&data, &library.join("photos"), 0, &AtomicBool::new(false), |_| {}).unwrap_err().code, "targetNotEmpty");
        assert_eq!(inspect(&tmp.join("new")).unwrap().kind, "empty");
        assert_eq!(adopt(&data, &tmp.join("new"), 0, &AtomicBool::new(false), |_| {}).unwrap().kind, "empty");
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(tmp);
    }
}
