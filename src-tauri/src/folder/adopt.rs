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
//!
//! The library is shown before its first card is written, and its books as they are taken in
//! (session N3 of the audit): the device is pointed at the folder first, and the books whose card
//! was written are read into the index a batch at a time, beside the writing of the next cards
//! (`show_as_taken`). Until the end the library's marker says the taking in is under way
//! (`TAKING_IN`): stopped, or Armarius closed in the middle, the folder chosen again goes on.
//!
//! A book that cannot be taken in (another program holds its file, say) is left where it was,
//! and the marker lists its files (`LEFT`): the folder's page names them, and takes them in, by
//! the same way, as soon as they can be read (`take_in_left`). The window asks that page at each
//! start: such a book comes by itself, with no gesture (session 75a of the audit; until then it
//! lay where it was for good, the folder "an Armarius library" with nothing more to take in).

use super::add::{card_from_file, group};
use super::card::{self, BookFile, CARD_FILE, COVER_FILE, Card};
use super::columns::{self, WithBooks};
use super::create::{Problem, Snapshot, card_from_calibre, hash_file, is_empty_folder, read_calibre};
use super::{Marker, ensure_marker, index, names, read_marker};
use crate::bookfile;
use crate::calibre::{self, Book, Details};
use crate::durable;
use crate::error::{AppError, AppResult};
use crate::library::{self, LibraryView};
use rayon::prelude::*;
use serde::Serialize;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// How deep a folder is searched for books.
const MAX_DEPTH: usize = 8;

/// The field of the library's marker (`armarius.json`) that says a taking in is under way, or
/// was stopped before its end: "calibre" or "books", what the folder was. Taken away at the end.
pub const TAKING_IN: &str = "takingIn";

/// What a taking in under way says of the folder (`TAKING_IN`), from its marker.
pub fn taking_in(marker: &Marker) -> Option<&str> {
    marker.extra.get(TAKING_IN).and_then(|kind| kind.as_str())
}

/// Says in the library's marker that a taking in is under way (`Some(kind)`), or is over (`None`).
fn mark_taking_in(target: &Path, kind: Option<&str>) -> AppResult<()> {
    let Some(mut marker) = read_marker(target) else { return Ok(()) };
    if taking_in(&marker) == kind {
        return Ok(());
    }
    match kind {
        Some(kind) => marker.extra.insert(TAKING_IN.into(), kind.into()),
        None => marker.extra.remove(TAKING_IN),
    };
    card::write_json(&target.join(super::MARKER_FILE), &marker)
}

/// The field of the library's marker that lists the files of the books a taking in could not
/// take in, left where they were: paths in the library, with `/`. Taken away once none is left.
pub const LEFT: &str = "left";

fn left_in(marker: &Marker) -> Vec<String> {
    marker.extra.get(LEFT).and_then(|left| left.as_array()).map(|left| left.iter().filter_map(|path| path.as_str().map(str::to_string)).collect()).unwrap_or_default()
}

/// Says in the library's marker which files are left (none: the field goes).
fn mark_left(target: &Path, left: &[String]) -> AppResult<()> {
    let Some(mut marker) = read_marker(target) else { return Ok(()) };
    if left_in(&marker) == left {
        return Ok(());
    }
    if left.is_empty() {
        marker.extra.remove(LEFT);
    } else {
        marker.extra.insert(LEFT.into(), left.to_vec().into());
    }
    card::write_json(&target.join(super::MARKER_FILE), &marker)
}

/// A file's path in the library, with `/`.
fn in_library(target: &Path, file: &Path) -> Option<String> {
    file.strip_prefix(target).ok().map(|rel| rel.to_string_lossy().replace('\\', "/"))
}

/// A path the marker lists, as a file of the library: never one that leads out of it, nor into
/// a hidden folder (Armarius's own, a sync tool's).
fn from_library(target: &Path, path: &str) -> Option<PathBuf> {
    let parts: Vec<&str> = path.split('/').collect();
    parts.iter().all(|part| !part.is_empty() && !part.starts_with('.') && !part.contains(['\\', ':'])).then(|| parts.iter().fold(target.to_path_buf(), |at, part| at.join(part)))
}

/// The folders being taken in, in this Armarius: the folder chosen (`adopt`), or what a taking in
/// left, taken in afterwards (`take_in_left`). One at a time for each folder: two at once would
/// move the same file twice.
static TAKING: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// A folder held for its taking in; let go when this is dropped.
struct Taking(PathBuf);

impl Taking {
    /// The folder held, or None when another holds it.
    fn hold(target: &Path) -> Option<Taking> {
        let mut held = TAKING.lock().unwrap_or_else(PoisonError::into_inner);
        if held.iter().any(|t| t == target) {
            return None;
        }
        held.push(target.to_path_buf());
        Some(Taking(target.to_path_buf()))
    }

    /// The folder held, once the one that holds it lets it go (`take_in_left` is short).
    fn wait(target: &Path) -> Taking {
        loop {
            if let Some(held) = Taking::hold(target) {
                return held;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

impl Drop for Taking {
    fn drop(&mut self) {
        TAKING.lock().unwrap_or_else(PoisonError::into_inner).retain(|t| t != &self.0);
    }
}

/// What the window is sent while a folder is taken in, beside how far it is (`Progress`).
pub enum Came {
    /// The library, before the first card is written (what a stopped run took in already): the
    /// window shows it at once, its books coming as they are taken in. `taking_in` is set.
    Library(Box<LibraryView>),
    /// Books read into the index since, as the window shows them; or books whose cover's
    /// thumbnail was made since.
    Books(Vec<Book>),
}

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
    /// For "calibre": its custom columns that are not the cycle (`calibre::columns_left`), taken in
    /// when asked.
    pub columns: Vec<calibre::Column>,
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
    /// Values of calibre's columns longer than a field holds, and cut.
    pub cut: usize,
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
        let mut entries: Vec<(PathBuf, Option<fs::FileType>)> = fs::read_dir(dir).map(|d| d.flatten().map(|e| (e.path(), e.file_type().ok())).collect()).unwrap_or_default();
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        for (entry, kind) in entries {
            if entry.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')) {
                continue;
            }
            // (what the listing says of each entry costs nothing; asking the disk, a look each:
            // some 40,000 at 10,000 books. A link is followed, as the disk answers for it.)
            let (is_dir, is_file) = match kind {
                Some(kind) if !kind.is_symlink() => (kind.is_dir(), kind.is_file()),
                _ => (entry.is_dir(), entry.is_file()),
            };
            if is_dir {
                walk(&entry, depth + 1, out);
            } else if is_file && bookfile::format_of(&entry).is_some() {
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

/// What calibre's database in the folder says (`read`), or `none` without one. It is read from a
/// copy put aside: opening the original, even to read, can make the database engine write files
/// next to it.
pub(super) fn on_a_copy<T>(target: &Path, none: T, read: impl FnOnce(&rusqlite::Connection) -> T) -> T {
    let copy = std::env::temp_dir().join(format!("armarius-look-{}-{}.db", std::process::id(), uuid::Uuid::new_v4()));
    let wal = PathBuf::from(format!("{}-wal", copy.display()));
    if fs::copy(target.join("metadata.db"), &copy).is_err() {
        return none;
    }
    if target.join("metadata.db-wal").is_file() {
        let _ = fs::copy(target.join("metadata.db-wal"), &wal);
    }
    let said = match calibre::open_read_only(&copy) {
        Ok(conn) => read(&conn),
        Err(_) => none,
    };
    for leftover in [copy.clone(), wal, PathBuf::from(format!("{}-shm", copy.display()))] {
        let _ = fs::remove_file(leftover);
    }
    said
}

/// How many books and files calibre lists.
#[cfg(desktop)]
pub(crate) fn calibre_counts(target: &Path) -> (usize, usize, u64) {
    on_a_copy(target, (0, 0, 0), read_counts)
}

fn read_counts(conn: &rusqlite::Connection) -> (usize, usize, u64) {
    let books = conn.query_row("SELECT count(*) FROM books", [], |r| r.get::<_, i64>(0)).unwrap_or(0);
    let (files, bytes) = conn.query_row("SELECT count(*), coalesce(sum(uncompressed_size), 0) FROM data", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))).unwrap_or((0, 0));
    (books.max(0) as usize, files.max(0) as usize, bytes.max(0) as u64)
}

/// What the folder is, without counting anything: "armarius", "calibre", "empty", or "books" when
/// it may hold book files (whether it holds one is known once they are listed). A library whose
/// taking in was stopped is what it was before: taking it again goes on.
fn kind_of(target: &Path) -> &'static str {
    let stopped = read_marker(target).map(|marker| taking_in(&marker).map(str::to_string));
    if let Some(None) = stopped {
        return "armarius";
    }
    if stopped.as_ref().is_none_or(|kind| kind.as_deref() == Some("calibre")) && target.join("metadata.db").is_file() {
        return "calibre";
    }
    if stopped.is_none() && is_empty_folder(target) {
        return "empty";
    }
    "books"
}

/// What a folder of files that holds no book is: refused, unless its taking in was stopped once
/// every book had its card (it is then opened, and its marker made plain again).
fn no_book(target: &Path) -> &'static str {
    if read_marker(target).is_some() { "armarius" } else { "nothing" }
}

/// Says what the folder holds, without changing anything.
pub fn inspect(target: &Path) -> AppResult<Found> {
    let found = |kind, books, files, bytes, to_move| Found { target: target.to_string_lossy().into_owned(), kind, books, files, bytes, to_move, columns: Vec::new() };
    match kind_of(target) {
        "armarius" => return Ok(found("armarius", index::book_folders(target)?.len(), 0, 0, 0)),
        "calibre" => {
            let ((books, files, bytes), mut columns) = on_a_copy(target, ((0, 0, 0), Vec::new()), |conn| (read_counts(conn), calibre::columns_left(conn)));
            columns::already(target, &mut columns);
            return Ok(Found { columns, ..found("calibre", books, files, bytes, 0) });
        }
        "empty" => return Ok(found("empty", 0, 0, 0, 0)),
        _ => {}
    }
    let books = loose_books(target);
    if books.is_empty() {
        let kind = no_book(target);
        let count = if kind == "armarius" { index::book_folders(target)?.len() } else { 0 };
        return Ok(found(kind, count, 0, 0, 0));
    }
    let files: Vec<&PathBuf> = books.iter().flat_map(|b| b.files.iter()).collect();
    let bytes = files.iter().filter_map(|f| fs::metadata(f).ok()).map(|m| m.len()).sum();
    Ok(found("books", books.len(), files.len(), bytes, books.iter().filter(|b| b.own_folder.is_none() && !b.carded).count()))
}

// ---------------------------------------------------------------- Taking the folder

/// Points this device at the library.
fn point(data: &Path, target: &Path, now: i64) -> AppResult<()> {
    fs::create_dir_all(data)?;
    let mut config = library::read_config(data).unwrap_or(library::Config { calibre_library: String::new(), imported_at: 0, library_folder: None });
    config.imported_at = now.max(0) as u64;
    config.library_folder = Some(target.to_string_lossy().into_owned());
    library::write_config(data, &config)
}

/// Before the first card is written: the device pointed at the library, what of it has a card
/// already read into the index (nothing, or what a stopped run took in), and the library sent to
/// the window (`Came::Library`), which shows it at once.
fn begin(data: &Path, target: &Path, now: i64, kind: &str, came: &(dyn Fn(Came) + Sync)) -> AppResult<()> {
    mark_taking_in(target, Some(kind))?;
    point(data, target, now)?;
    index::scan_in_steps(target, data, index::Thumbs::Later, |_| {})?;
    if let Some(mut view) = library::load(data)? {
        view.taking_in = true;
        came(Came::Library(Box::new(view)));
    }
    Ok(())
}

/// Reads the library into the index (what was read already, beside the cards, is not read again)
/// and gives it as the window shows it. Taken in to the end, the marker no longer says it is
/// under way, and lists the files of the books that could not be taken in (`left`), which wait
/// to be (`take_in_left`). Stopped, it says nothing more: the folder chosen again lists them all.
fn finish<F: Fn(Progress) + Sync>(data: &Path, target: &Path, now: i64, cancelled: bool, left: &[String], progress: &F) -> AppResult<Option<LibraryView>> {
    if !cancelled {
        mark_taking_in(target, None)?;
        mark_left(target, left)?;
    }
    point(data, target, now)?;
    // the cards read into the index; the thumbnails are made once the library is open
    // (`library::load` sets them going)
    index::scan_in_steps(target, data, index::Thumbs::Later, reading(progress))?;
    library::load(data)
}

/// How long the thumbnails of the covers shown are made at a time, between two looks for cards
/// written since.
const COVERS_AWHILE: Duration = Duration::from_millis(250);

/// Reads into the index, beside the writing of the cards, the books whose card was written (their
/// folders, sent as each card is written), and sends them to the window (`Came::Books`): all those
/// written since the last reading at once, so that the first come as soon as they are written and
/// the reading never holds the cards back. When no card waits, the thumbnails of the covers shown
/// are made, a while at a time, and their books sent again; those left are made once the library
/// is open. Ends when no more folders can come.
fn show_as_taken(target: &Path, data: &Path, folders: Receiver<String>, came: &(dyn Fn(Came) + Sync)) {
    let thumbs = library::thumbs_dir(data);
    let mut covers: VecDeque<Book> = VecDeque::new();
    loop {
        let first = match if covers.is_empty() { folders.recv().map_err(|_| TryRecvError::Disconnected) } else { folders.try_recv() } {
            Ok(folder) => folder,
            Err(TryRecvError::Disconnected) => return,
            Err(TryRecvError::Empty) => {
                let started = Instant::now();
                let mut made = Vec::new();
                while started.elapsed() < COVERS_AWHILE
                    && let Some(book) = covers.pop_front()
                {
                    let Some(thumb) = &book.thumb else { continue };
                    if fs::create_dir_all(&thumbs).is_ok() && library::make_thumb(&target.join(&book.path).join(COVER_FILE), &thumbs.join(thumb)).is_ok() {
                        made.push(book);
                    }
                }
                if !made.is_empty() {
                    came(Came::Books(made));
                }
                continue;
            }
        };
        let mut batch = vec![first];
        batch.extend(folders.try_iter());
        // (a book that cannot be read into the index now is read with the rest at the end)
        if let Ok(changed) = index::read_places_leaving_thumbs(target, data, &batch)
            && !changed.books.is_empty()
        {
            covers.extend(changed.books.iter().filter(|book| book.has_cover).cloned());
            came(Came::Books(changed.books));
        }
    }
}

/// Runs `cards`, which writes the cards and sends the folder of each card written, beside
/// `show_as_taken`, which reads them into the index and sends them to the window; returns once
/// both are over.
fn taking_in_shown<T: Send>(target: &Path, data: &Path, came: &(dyn Fn(Came) + Sync), cards: impl FnOnce(Sender<String>) -> T + Send) -> T {
    let (written, folders) = mpsc::channel();
    std::thread::scope(|scope| {
        scope.spawn(move || show_as_taken(target, data, folders, came));
        cards(written)
    })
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
fn card_calibre_book(target: &Path, book: &calibre::Book, details: &Details, library_id: &Option<String>, own: &WithBooks) -> Outcome {
    let dir = target.join(&book.path);
    if dir.join(CARD_FILE).is_file() {
        return Outcome::Kept;
    }
    if !dir.is_dir() {
        return Outcome::Failed(format!("{}: the book's folder is missing", dir.display()));
    }
    let mut card = card_from_calibre(book, details, library_id);
    card.fields = own.of(book.id);
    let mut missing = Vec::new();
    for file in &details.files {
        let name = file.file_name();
        let Some(path) = card::own_file(&dir, &name) else {
            missing.push(name);
            continue;
        };
        match hash_file(&path) {
            Ok((sha256, size)) => card.files.push(BookFile { name, format: file.format.to_uppercase(), size, sha256: Some(sha256), converted: None }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => missing.push(name),
            Err(e) => return Outcome::Failed(format!("{}: {e}", path.display())),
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

fn adopt_calibre<F: Fn(Progress) + Sync>(data: &Path, target: &Path, labels: &[String], now: i64, cancel: &AtomicBool, progress: &F, came: &(dyn Fn(Came) + Sync)) -> AppResult<Report> {
    progress(Progress { step: "read", done: 0, total: 0 });
    // calibre's database is read from a copy, as always: the original is never opened for writing
    library::copy_database(target, data)?;
    let Snapshot { books, details, library_id } = read_calibre(data)?;
    // (the columns asked made fields first: one too many stops it before anything is taken in)
    let own = if labels.is_empty() { WithBooks::default() } else { WithBooks::read(target, &calibre::open_read_only(&library::snapshot_path(data))?, labels, now)? };
    ensure_marker(target, now)?;
    begin(data, target, now, "calibre", came)?;

    let total = books.len();
    let (done, kept) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let problems: Mutex<(Vec<Problem>, Vec<Problem>)> = Mutex::new((Vec::new(), Vec::new()));
    let empty = Details::default();
    progress(Progress { step: "cards", done: 0, total });
    // A few books at a time: each file is read once, to know it byte for byte.
    let pool = rayon::ThreadPoolBuilder::new().num_threads(4).build().map_err(|e| AppError::new("internal", e))?;
    taking_in_shown(target, data, came, |written| {
        pool.install(|| {
            books.par_iter().for_each(|book| {
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                match card_calibre_book(target, book, details.get(&book.id).unwrap_or(&empty), &library_id, &own) {
                    Outcome::Kept => {
                        kept.fetch_add(1, Ordering::Relaxed);
                    }
                    Outcome::Carded { missing } => {
                        if !missing.is_empty() {
                            problems.lock().expect("problems").0.extend(missing.into_iter().map(|file| Problem { book: book.id, title: book.title.clone(), detail: file }));
                        }
                        let _ = written.send(book.path.clone());
                    }
                    Outcome::Failed(detail) => problems.lock().expect("problems").1.push(Problem { book: book.id, title: book.title.clone(), detail }),
                }
                let n = done.fetch_add(1, Ordering::Relaxed) + 1;
                if n.is_multiple_of(10) || n == total {
                    progress(Progress { step: "cards", done: n, total });
                }
            });
        })
    });
    let mut cancelled = cancel.load(Ordering::Relaxed);
    let (mut missing_files, mut failed) = problems.into_inner().expect("problems");
    missing_files.sort_by_key(|p| p.book);
    failed.sort_by_key(|p| p.book);
    let uncarded = failed.len();
    // (stopped: what was taken in is the library, until the folder is taken again. A book that
    // failed has its folder still, with no card: the folder's page names it, and adds it)
    let mut view = finish(data, target, now, cancelled, &[], progress)?;
    // (a book that had its card already, from a taking in stopped before: the columns asked now)
    let kept = kept.into_inner();
    if kept > 0 && !cancelled && !own.is_empty() {
        // (the library is taken in by now: values that cannot be given do not say it is not)
        match own.give(target, data, library_id.as_deref(), now, cancel) {
            Ok(given) => {
                cancelled = given.stopped;
                failed.extend(given.failed.into_iter().map(|f| Problem { book: f.id, title: String::new(), detail: f.error.to_string() }));
            }
            Err(e) => failed.push(Problem { book: 0, title: String::new(), detail: e.to_string() }),
        }
        view = library::load(data)?;
    }
    // (the books gone through, not every book calibre lists: stopped half way, it says what it
    // took in; session 75a of the audit)
    let books = done.into_inner().saturating_sub(uncarded);
    Ok(Report { kind: "calibre", books, kept, missing_files, failed, cut: own.cut(), cancelled, view, ..Default::default() })
}

/// Takes in one book found among the files of the folder. Returns whether it was moved, and its
/// folder (relative to the library), or None when every one of its files is the copy of a book
/// already taken in. A file of the book that cannot join it is left where it was and said in
/// `left` (session 75a of the audit; until then it was skipped without a word).
fn card_loose_book(
    target: &Path,
    book: &Loose,
    known: &mut HashMap<String, String>,
    taken: &mut HashSet<String>,
    now: i64,
    duplicates: &mut Vec<Problem>,
    left: &mut Vec<Problem>,
) -> Result<Option<(bool, String)>, Problem> {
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
    // (a folder made here, and the author's, are taken away again if the book is not written)
    let made = [dir.parent().filter(|author| !author.exists()).map(Path::to_path_buf), (!dir.exists()).then(|| dir.clone())];
    fs::create_dir_all(&dir).map_err(|e| problem(&dir, e.to_string()))?;
    let written = write_loose_book(target, &dir, moved, card, &meta, &fresh, left, &problem);
    match written {
        Ok(title) => {
            // the files the card names are known; one left where it was is not
            for (file, hash, _) in fresh {
                if !left.iter().any(|l| Path::new(&l.title) == file.as_path()) {
                    known.insert(hash, title.clone());
                }
            }
            Ok(Some((moved, folder)))
        }
        Err(problem) => {
            // nothing of the book's left in the folder made for it (a cover written, at most):
            // the folder goes, so that the book can have its name when it is taken in later. A
            // card written, whose file could not be moved, keeps it: its move is finished later
            if !dir.join(CARD_FILE).exists() {
                if made[1].is_some() {
                    let _ = fs::remove_file(dir.join(COVER_FILE));
                }
                for made in made.iter().rev().flatten() {
                    let _ = fs::remove_dir(made);
                }
            }
            Err(problem)
        }
    }
}

/// Why a file of a book was left where it was: the book has a file of the name it would take
/// (`welcome.sameName` in the window's words, `AdoptResult.tsx`).
pub const SAME_NAME: &str = "sameName";

/// Writes the card of a loose book in its folder (`dir`), from its files not yet in the library
/// (`fresh`), and moves them there when the book is `moved`. Returns its title.
#[allow(clippy::too_many_arguments)]
fn write_loose_book(
    target: &Path,
    dir: &Path,
    moved: bool,
    mut card: Card,
    meta: &bookfile::FileMeta,
    fresh: &[(&PathBuf, String, u64)],
    left: &mut Vec<Problem>,
    problem: &dyn Fn(&Path, String) -> Problem,
) -> Result<String, Problem> {
    let stem = names::file_stem(&card.authors, &card.title);
    for (file, hash, size) in fresh {
        let Some((format, extension)) = bookfile::format_of(file) else { continue };
        // a book that stays in its folder keeps the names of its files
        let name = if moved { format!("{stem}.{extension}") } else { file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default() };
        if card.files.iter().any(|f| f.name == name) {
            // a second file of the book that would take the same name (`Book.epub` beside
            // `book.EPUB`, where the disk tells capitals from small letters): left where it was,
            // with a reason the window says in the user's language (`SAME_NAME`, session 75g)
            left.push(problem(file, SAME_NAME.into()));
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
    card.write(dir).map_err(|e| problem(&dir.join(CARD_FILE), e.detail))?;
    if !card.renaming.is_empty() {
        for (new, old) in &card.renaming {
            fs::rename(dir.join(old), dir.join(new)).map_err(|e| problem(&dir.join(old), e.to_string()))?;
        }
        card.renaming.clear();
        card.write(dir).map_err(|e| problem(&dir.join(CARD_FILE), e.detail))?;
    }
    Ok(card.title)
}

/// Finishes the moves a run left half done, stopped between a book's card and the move of its
/// file (the card says where the file comes from: `Card::renaming`): the file is then no longer
/// taken for a loose book. Until session 75a of the audit this came after the loose books were
/// listed, and the book whose move it finished was said to have failed.
fn finish_moves(target: &Path, folders: &[index::Found]) {
    for found in folders {
        let dir = target.join(&found.folder);
        if Card::read(&dir).is_ok_and(|card| !card.renaming.is_empty()) {
            let _ = card::Open::at(&dir);
        }
    }
}

/// The books' folders taken, and the files their cards name, by their bytes (→ the book's title).
fn known_of(target: &Path, folders: &[index::Found]) -> (HashMap<String, String>, HashSet<String>) {
    let (mut known, mut taken) = (HashMap::new(), HashSet::new());
    for found in folders {
        taken.insert(names::key(&found.folder));
        if let Ok(card) = Card::read(&target.join(&found.folder)) {
            for file in &card.files {
                if let Some(hash) = &file.sha256 {
                    known.insert(hash.clone(), card.title.clone());
                }
            }
        }
    }
    (known, taken)
}

/// The paths in the library of what a taking in leaves: the files of the books that failed,
/// still there, and the files left by a book (`left`), without one twice, in order.
fn left_paths(target: &Path, failed: &[&Loose], left: &[Problem]) -> Vec<String> {
    let files = failed.iter().flat_map(|book| book.files.iter().cloned()).chain(left.iter().map(|l| PathBuf::from(&l.title)));
    let mut paths: Vec<String> = files.filter(|file| file.is_file()).filter_map(|file| in_library(target, &file)).collect();
    paths.sort();
    paths.dedup();
    paths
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

/// Takes in the books found among the files of the folder (`loose_books`, listed once), its
/// books' folders already listed (`folders`: what an earlier, stopped run took in).
#[allow(clippy::too_many_arguments)]
fn adopt_books<F: Fn(Progress) + Sync>(
    data: &Path,
    target: &Path,
    now: i64,
    cancel: &AtomicBool,
    progress: &F,
    came: &(dyn Fn(Came) + Sync),
    books: Vec<Loose>,
    folders: Vec<index::Found>,
) -> AppResult<Report> {
    ensure_marker(target, now)?;
    let mut report = Report { kind: "books", ..Default::default() };
    // what an earlier, stopped run already took in; meanwhile, the library is shown (`begin`)
    let (mut known, mut taken) = std::thread::scope(|scope| -> AppResult<_> {
        let shown = scope.spawn(|| begin(data, target, now, "books", came));
        let known = known_of(target, &folders);
        shown.join().map_err(|_| AppError::new("internal", "the library could not be shown"))??;
        Ok(known)
    })?;
    let total = books.len();
    let mut emptied: HashSet<PathBuf> = HashSet::new();
    let (mut failed, mut left): (Vec<&Loose>, Vec<Problem>) = (Vec::new(), Vec::new());
    progress(Progress { step: "cards", done: 0, total });
    taking_in_shown(target, data, came, |written| {
        for (n, book) in books.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                report.cancelled = true;
                break;
            }
            if book.carded {
                report.kept += 1;
                report.books += 1;
            } else {
                match card_loose_book(target, book, &mut known, &mut taken, now, &mut report.duplicates, &mut left) {
                    Ok(None) => {}
                    Ok(Some((moved, folder))) => {
                        report.books += 1;
                        if moved {
                            report.moved += 1;
                            emptied.extend(book.files.iter().filter_map(|f| f.parent().map(Path::to_path_buf)));
                        }
                        let _ = written.send(folder);
                    }
                    Err(problem) => {
                        report.failed.push(problem);
                        failed.push(book);
                    }
                }
            }
            progress(Progress { step: "cards", done: n + 1, total });
        }
    });
    remove_emptied(target, &emptied);
    // what could not be taken in: said, and listed in the marker, to be taken in later
    let left_files = left_paths(target, &failed, &left);
    report.failed.extend(left);
    // (stopped: what was taken in is the library, until the folder is taken again)
    report.view = finish(data, target, now, report.cancelled, &left_files, progress)?;
    Ok(report)
}

/// A file of a book a taking in could not take in, still where it was (`take_in_left`).
#[derive(Clone, Debug, PartialEq)]
pub struct LeftFile {
    /// Its path in the library, with `/`.
    pub path: String,
    /// Why it is still there, as the system says it; empty when it was not tried this time.
    pub why: String,
}

/// Takes in, by the taking in's own way, the books a taking in could not take in (`LEFT`) whose
/// files can be read now, and says which files are still left, and why. The folder's page asks
/// this (`found::found`), and the window asks that page at each start: a book whose file another
/// program held is taken in by the first start after it was let go, with no gesture (session 75a
/// of the audit). The window is told of it by the watching of the folder, as of any book that
/// comes. Nothing is done while a taking in runs or was stopped (it lists them itself), nor
/// while another asks the same: they are said as they are.
pub fn take_in_left(target: &Path, now: i64) -> Vec<LeftFile> {
    let untried = |paths: Vec<String>| paths.into_iter().map(|path| LeftFile { path, why: String::new() }).collect();
    let Some(marker) = read_marker(target) else { return Vec::new() };
    let left = left_in(&marker);
    if left.is_empty() {
        return Vec::new();
    }
    let Some(_taking) = Taking::hold(target) else { return untried(left) };
    if taking_in(&marker).is_some() {
        return untried(left);
    }
    left_taken_in(target, now, left)
}

/// `take_in_left`, the lock held: the files `left` lists.
fn left_taken_in(target: &Path, now: i64, left: Vec<String>) -> Vec<LeftFile> {
    let mut still: Vec<LeftFile> = Vec::new();
    let mut readable: Vec<PathBuf> = Vec::new();
    // (a file gone since, moved or removed by hand, is no longer left)
    for (path, file) in left.into_iter().filter_map(|path| from_library(target, &path).filter(|file| file.is_file()).map(|file| (path, file))) {
        match fs::File::open(&file) {
            Ok(_) => readable.push(file),
            Err(e) => still.push(LeftFile { path, why: e.to_string() }),
        }
    }
    if !readable.is_empty() {
        match index::book_folders(target) {
            Err(e) => still.extend(readable.iter().filter_map(|file| in_library(target, file)).map(|path| LeftFile { path, why: e.detail.clone() })),
            Ok(folders) => {
                // a file whose move a run left half done goes into its book first
                finish_moves(target, &folders);
                let (mut known, mut taken) = known_of(target, &folders);
                let (mut duplicates, mut problems, mut emptied) = (Vec::new(), Vec::new(), HashSet::new());
                for book in loose_of(target, group(readable.into_iter().filter(|file| file.is_file()).collect())) {
                    match card_loose_book(target, &book, &mut known, &mut taken, now, &mut duplicates, &mut problems) {
                        Ok(Some((true, _))) => emptied.extend(book.files.iter().filter_map(|f| f.parent().map(Path::to_path_buf))),
                        // (taken in where it was; or the copy of a book now in the library, which
                        // is left where it is, as the taking in leaves copies)
                        Ok(_) => {}
                        Err(problem) => problems.extend(book.files.iter().map(|file| Problem { title: file.display().to_string(), ..problem.clone() })),
                    }
                }
                remove_emptied(target, &emptied);
                for problem in problems {
                    if let Some(path) = in_library(target, Path::new(&problem.title)).filter(|_| Path::new(&problem.title).is_file()) {
                        still.push(LeftFile { path, why: problem.detail });
                    }
                }
            }
        }
    }
    still.sort_by(|a, b| a.path.cmp(&b.path));
    still.dedup_by(|a, b| a.path == b.path);
    let paths: Vec<String> = still.iter().map(|l| l.path.clone()).collect();
    let _ = mark_left(target, &paths);
    still
}

/// The books of files a taking in left, as `loose_books` would make them: one alone in an
/// `<Author>/<Title>` folder with no card stays there.
fn loose_of(target: &Path, groups: Vec<Vec<PathBuf>>) -> Vec<Loose> {
    groups
        .into_iter()
        .map(|files| {
            let dir = files[0].parent().map(Path::to_path_buf).unwrap_or_default();
            let parts: Vec<String> = dir.strip_prefix(target).map(|r| r.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect()).unwrap_or_default();
            let books_there = || fs::read_dir(&dir).map(|d| d.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_file()) && bookfile::format_of(&e.path()).is_some()).count()).unwrap_or(0);
            let alone = parts.len() == 2 && !dir.join(CARD_FILE).exists() && books_there() == files.len();
            Loose { carded: false, own_folder: alone.then(|| parts.join("/")), files }
        })
        .collect()
}

/// Makes `target` this device's library, whatever it holds: an Armarius library is opened, an
/// empty folder becomes a new library, a calibre library or a folder of book files is taken in
/// where it is. A folder that holds files but no book is refused.
///
/// A calibre library or a folder of book files is shown as soon as the device is pointed at it
/// (`Came::Library`), and its books as they are taken in (`Came::Books`). Stopped, the library
/// holds what was taken in, and the report says so (`cancelled`).
pub fn adopt<F: Fn(Progress) + Sync>(data: &Path, target: &Path, now: i64, cancel: &AtomicBool, progress: F, came: impl Fn(Came) + Sync) -> AppResult<Report> {
    adopt_with(data, target, &[], now, cancel, progress, came)
}

/// `adopt`, bringing in with a calibre library's books its custom columns of these labels, as
/// fields of one's own (`columns.rs`); the labels are not looked at for another folder.
pub fn adopt_with<F: Fn(Progress) + Sync>(data: &Path, target: &Path, columns: &[String], now: i64, cancel: &AtomicBool, progress: F, came: impl Fn(Came) + Sync) -> AppResult<Report> {
    let started = Instant::now();
    let _taking = Taking::wait(target);
    // (what the folder is, said without counting: its files are listed once, by the taking in)
    let mut kind = kind_of(target);
    let (mut loose, mut folders) = (Vec::new(), Vec::new());
    if kind == "books" {
        progress(Progress { step: "read", done: 0, total: 0 });
        // the moves a stopped run left half done, finished before the loose books are listed:
        // the file of such a book is in its folder then, not loose
        folders = index::book_folders(target)?;
        finish_moves(target, &folders);
        loose = loose_books(target);
        if loose.is_empty() {
            kind = no_book(target);
        }
    }
    let mut report = match kind {
        "calibre" => adopt_calibre(data, target, columns, now, cancel, &progress, &came)?,
        "books" => adopt_books(data, target, now, cancel, &progress, &came, loose, folders)?,
        "nothing" => return Err(AppError::new("targetNotEmpty", target.display())),
        kind => {
            // (a taking in stopped once every book had its card: over now)
            mark_taking_in(target, None)?;
            // what an earlier taking in could not take in: taken in now if it can be, else said again
            let left = read_marker(target).map(|marker| left_in(&marker)).unwrap_or_default();
            let left = if left.is_empty() { Vec::new() } else { left_taken_in(target, now, left) };
            let failed = left.into_iter().map(|l| Problem { book: 0, title: from_library(target, &l.path).unwrap_or_default().display().to_string(), detail: l.why }).collect();
            let view = super::open_reporting(data, target, now, &reading(&progress))?;
            Report { kind, books: view.books, kept: view.books, failed, view: Some(view), ..Default::default() }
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
        let came = Mutex::new(Vec::new());
        let report = adopt(&data, &library, 1_795_429_800, &AtomicBool::new(false), |p| told.lock().unwrap().push((p.step, p.done, p.total)), |c| came.lock().unwrap().push(c)).unwrap();
        assert_eq!((report.kind, report.books, report.kept, report.failed.len(), report.cancelled), ("calibre", 3, 0, 0, false));
        // each step said, from the folder read to the reading of the folder at the end: the cards
        // given to the books, then the folder read again, which finds them in the index already
        // (until session N3 of the audit they were read into it there, the window showing none)
        let told = told.into_inner().unwrap();
        assert_eq!(told.first(), Some(&("read", 0, 0)));
        for step in [("cards", 3, 3), ("opening", 0, 0), ("folders", 1, 1), ("index", 0, 0)] {
            assert!(told.contains(&step), "{step:?} in {told:?}");
        }
        assert!(!told.iter().any(|(step, _, _)| *step == "writing"), "{told:?}");
        let order: Vec<&str> = told.iter().map(|(step, _, _)| *step).collect();
        let steps = ["read", "cards", "opening", "folders", "index", "writing", "order"];
        assert!(order.is_sorted_by_key(|step| steps.iter().position(|s| s == step)), "{order:?}");
        // the window was sent the library before the first card, then each book as its card was
        // written, read into the index, and again once its cover's thumbnail was made
        let came = came.into_inner().unwrap();
        let Some(Came::Library(first)) = came.first() else { panic!("the library first") };
        assert!(first.taking_in && first.taken_in_part && first.books == 0);
        let mut shown: Vec<i64> = came.iter().filter_map(|c| if let Came::Books(books) = c { Some(books.iter().map(|b| b.id)) } else { None }).flatten().collect();
        shown.sort();
        shown.dedup();
        assert_eq!(shown, vec![7, 8, 9]);
        assert_eq!(report.missing_files.len(), 1);
        let view = report.view.unwrap();
        assert_eq!(view.books, 3);
        // taken in to the end: the marker says nothing more of it
        assert!(!view.taken_in_part && !view.taking_in);
        assert_eq!(read_marker(&library).and_then(|m| taking_in(&m).map(str::to_string)), None);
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
        let again = adopt(&data, &library, 1_795_429_900, &AtomicBool::new(false), |p| told.lock().unwrap().push((p.step, p.done, p.total)), |_| {}).unwrap();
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
        let report = adopt(&data, &library, 1_795_429_800, &AtomicBool::new(false), |_| {}, |_| {}).unwrap();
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
        assert_eq!(adopt(&data, &library.join("photos"), 0, &AtomicBool::new(false), |_| {}, |_| {}).unwrap_err().code, "targetNotEmpty");
        assert_eq!(inspect(&tmp.join("new")).unwrap().kind, "empty");
        assert_eq!(adopt(&data, &tmp.join("new"), 0, &AtomicBool::new(false), |_| {}, |_| {}).unwrap().kind, "empty");
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(tmp);
    }

    /// Stopped (or Armarius closed in the middle), the library holds what was taken in, and the
    /// folder chosen again goes on from there: until session N3 of the audit, the marker written
    /// at the start made it an Armarius library, opened as it was, its other books never taken in.
    #[test]
    fn a_taking_in_stopped_goes_on_when_the_folder_is_chosen_again() {
        let tmp = tmp("stopped");
        let (library, data) = (tmp.join("My books"), tmp.join("data"));
        for (author, title) in [("Ada Lark", "Salt"), ("Bruno Vale", "Roads"), ("Clara Moss", "Lanterns"), ("Dmitri Ash", "Ash")] {
            fs::create_dir_all(library.join(author).join(title)).unwrap();
            fs::write(library.join(author).join(title).join(format!("{title}.mobi")), title).unwrap();
        }
        // stopped once the first book has its card
        let cancel = AtomicBool::new(false);
        let came = Mutex::new(Vec::new());
        let report = adopt(
            &data,
            &library,
            1_795_429_800,
            &cancel,
            |p| {
                if p.step == "cards" && p.done == 1 {
                    cancel.store(true, Ordering::SeqCst);
                }
            },
            |c| {
                if let Came::Books(books) = c {
                    came.lock().unwrap().extend(books.into_iter().map(|b| b.title));
                }
            },
        )
        .unwrap();
        assert!(report.cancelled);
        assert_eq!(came.into_inner().unwrap(), vec!["Salt"]);
        // what was taken in is the library, said to be taken in part
        let view = report.view.unwrap();
        assert_eq!((view.books, view.taken_in_part, view.taking_in), (1, true, false));
        assert!(library::load(&data).unwrap().unwrap().taken_in_part);
        // the folder is still what it was: three books to take in, the fourth kept
        let found = inspect(&library).unwrap();
        assert_eq!((found.kind, found.books), ("books", 4));
        let again = adopt(&data, &library, 1_795_429_900, &AtomicBool::new(false), |_| {}, |_| {}).unwrap();
        assert_eq!((again.kind, again.books, again.kept, again.cancelled), ("books", 4, 1, false));
        let view = again.view.unwrap();
        assert_eq!((view.books, view.taken_in_part), (4, false));
        assert_eq!(inspect(&library).unwrap().kind, "armarius");

        // a calibre library stopped before its first card is a calibre library still
        let calibre = tmp.join("Calibre Library");
        calibre_library(&calibre);
        let stopped = adopt(&data, &calibre, 1_795_430_000, &AtomicBool::new(true), |_| {}, |_| {}).unwrap();
        assert!(stopped.cancelled && stopped.view.is_some_and(|v| v.books == 0 && v.taken_in_part));
        assert_eq!(inspect(&calibre).unwrap().kind, "calibre");
        // (it says what it took in: none, not every book calibre lists; session 75a)
        assert_eq!(stopped.books, 0);
        let again = adopt(&data, &calibre, 1_795_430_100, &AtomicBool::new(false), |_| {}, |_| {}).unwrap();
        assert_eq!((again.kind, again.books, again.view.map(|v| v.books)), ("calibre", 3, Some(3)));
        assert_eq!(inspect(&calibre).unwrap().kind, "armarius");
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(tmp);
    }

    const NOW: i64 = 1_795_429_800;

    /// A file another program holds so that nothing else reads it, until this is dropped. (On
    /// Windows a file opened sharing nothing; elsewhere a file no one may read.)
    struct Refused {
        #[cfg(unix)]
        path: PathBuf,
        #[cfg(windows)]
        _held: fs::File,
    }

    fn refuse(path: &Path) -> Refused {
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            Refused { _held: fs::OpenOptions::new().read(true).share_mode(0).open(path).unwrap() }
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(path, fs::Permissions::from_mode(0o000)).unwrap();
            Refused { path: path.to_path_buf() }
        }
    }

    impl Drop for Refused {
        fn drop(&mut self) {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&self.path, fs::Permissions::from_mode(0o644));
            }
        }
    }

    /// What the folder's page names as left by a taking in: the paths of its files.
    fn left_on_the_page(library: &Path, data: &Path) -> Vec<String> {
        let found = serde_json::to_value(crate::folder::found::found(library, data).unwrap()).unwrap();
        found["left"].as_array().map(|left| left.iter().filter_map(|seen| seen["path"].as_str().map(str::to_string)).collect()).unwrap_or_default()
    }

    fn titles(library: &Path, data: &Path) -> Vec<String> {
        crate::folder::index::scan(library, data, |_, _| {}).unwrap();
        let mut titles: Vec<String> = crate::folder::index::load(data).unwrap().into_iter().map(|b| b.title).collect();
        titles.sort();
        titles
    }

    /// The review's second trial (session 75a): of two loose books, one held open by another
    /// program while the folder was taken in. Until then it lay at the library's root for good:
    /// the folder was "an Armarius library", read again it found nothing, taken again it said
    /// "kept 1, failed none". Now it is named on the folder's page, said again when the folder is
    /// chosen again, and taken in once it can be read, by the next start, with no gesture.
    #[test]
    fn a_book_that_failed_is_named_then_taken_in_once_it_can_be_read() {
        let tmp = tmp("failed");
        let (library, data) = (tmp.join("My books"), tmp.join("data"));
        fs::create_dir_all(&library).unwrap();
        write_epub(&library.join("taken.epub"), MORT_OPF, None);
        let held = library.join("held.epub");
        write_epub(&held, &MORT_OPF.replace("Mort", "Sourcery"), None);
        let refused = refuse(&held);
        let report = adopt(&data, &library, NOW, &AtomicBool::new(false), |_| {}, |_| {}).unwrap();
        assert_eq!((report.kind, report.books, report.failed.len()), ("books", 1, 1));
        assert!(report.failed[0].title.ends_with("held.epub"), "{:?}", report.failed);

        // while it cannot be read: named on the folder's page, where it was, and said again when
        // the folder is chosen again
        assert_eq!(left_on_the_page(&library, &data), vec!["held.epub"]);
        assert!(held.is_file());
        let again = adopt(&data, &library, NOW + 60, &AtomicBool::new(false), |_| {}, |_| {}).unwrap();
        assert_eq!((again.kind, again.books, again.failed.len()), ("armarius", 1, 1), "{:?}", again.failed);
        assert_eq!(titles(&library, &data), vec!["Mort"]);

        // let go: the next start asks the folder's page, which takes it in, its file moved into a
        // folder of its own as the taking in would have
        drop(refused);
        assert_eq!(left_on_the_page(&library, &data), Vec::<String>::new());
        assert!(!held.exists());
        assert!(library.join("Terry Pratchett/Sourcery/Sourcery - Terry Pratchett.epub").is_file());
        assert_eq!(titles(&library, &data), vec!["Mort", "Sourcery"]);
        // and the marker no longer lists anything
        assert_eq!(read_marker(&library).unwrap().extra.get(LEFT), None);
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(tmp);
    }

    /// A taking in stopped between a book's card and the move of its file, chosen again: the move
    /// is finished first, then the loose books listed. Until session 75a they were listed first,
    /// and the book whose move was just finished was said to have failed (its file "not found").
    #[test]
    fn a_taking_in_resumed_counts_the_move_it_finishes_once_and_fails_nothing() {
        let tmp = tmp("resumed");
        let (library, data) = (tmp.join("My books"), tmp.join("data"));
        fs::create_dir_all(&library).unwrap();
        let loose = library.join("download.epub");
        write_epub(&loose, MORT_OPF, None);
        crate::folder::ensure_marker(&library, NOW).unwrap();
        mark_taking_in(&library, Some("books")).unwrap();
        // the card written, saying where its file comes from; the file not moved yet
        let dir = library.join("Terry Pratchett/Mort");
        fs::create_dir_all(&dir).unwrap();
        let (sha256, size) = hash_file(&loose).unwrap();
        let mut card = card_from_file(&bookfile::read(&loose), NOW);
        card.files.push(BookFile { name: "Mort - Terry Pratchett.epub".into(), format: "EPUB".into(), size, sha256: Some(sha256), converted: None });
        card.renaming.insert("Mort - Terry Pratchett.epub".into(), "../../download.epub".into());
        card.write(&dir).unwrap();

        let report = adopt(&data, &library, NOW, &AtomicBool::new(false), |_| {}, |_| {}).unwrap();
        assert_eq!((report.kind, report.books, report.kept, report.failed.len()), ("books", 1, 1, 0), "{:?}", report.failed);
        assert!(dir.join("Mort - Terry Pratchett.epub").is_file() && !loose.exists());
        assert_eq!(report.view.unwrap().books, 1);
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(tmp);
    }

    /// Two files of one book that would take the same name in its folder (`Book.epub` and
    /// `book.EPUB` side by side, where the disk tells capitals from small letters): the second is
    /// left where it was and said, not skipped in silence; nor is it counted among the files
    /// taken in, so its copy elsewhere is not "the copy of another book" (session 75a).
    #[test]
    fn a_second_file_of_the_same_name_and_kind_is_said_not_skipped() {
        let tmp = tmp("same-name");
        let (library, data) = (tmp.join("My books"), tmp.join("data"));
        for folder in ["a", "b", "c"] {
            fs::create_dir_all(library.join(folder)).unwrap();
        }
        write_epub(&library.join("a/Book.epub"), MORT_OPF, None);
        let second = library.join("b/book.EPUB");
        write_epub(&second, &MORT_OPF.replace("Death", "Death and his apprentice"), None);
        fs::copy(&second, library.join("c/copy.epub")).unwrap();
        // (one book of two files, as `group` makes one of `Book.epub` and `book.EPUB` side by
        // side: this disk may not hold both in one folder)
        let books = vec![
            Loose { files: vec![library.join("a/Book.epub"), second.clone()], own_folder: None, carded: false },
            Loose { files: vec![library.join("c/copy.epub")], own_folder: None, carded: false },
        ];
        crate::folder::ensure_marker(&library, NOW).unwrap();
        let report = adopt_books(&data, &library, NOW, &AtomicBool::new(false), &|_| {}, &|_| {}, books, Vec::new()).unwrap();
        assert!(second.is_file(), "left where it was");
        assert_eq!(report.failed.len(), 1, "{:?}", report.failed);
        assert!(report.failed[0].title.ends_with("book.EPUB"), "{:?}", report.failed);
        assert_eq!(report.failed[0].detail, SAME_NAME);
        assert!(report.duplicates.is_empty(), "{:?}", report.duplicates);
        // the book has one file, and its copy elsewhere is a book of its own
        assert_eq!(Card::read(&library.join("Terry Pratchett/Mort")).unwrap().files.len(), 1);
        assert_eq!(report.books, 2);
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(tmp);
    }
}
