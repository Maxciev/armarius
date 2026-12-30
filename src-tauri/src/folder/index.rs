//! This device's index of the library folder: a small SQLite file in Armarius's data folder, so
//! that opening the library does not mean reading every card again. It can be deleted at any time
//! (while Armarius is closed, on Windows, which does not delete a file held open): `scan` rebuilds
//! it from the folder.

use super::card::{self, CARD_FILE, COVER_FILE, Card};
use super::{find, marks, names, people, read_marker, stat, stat_of};
use crate::calibre::{Book, CustomSeries};
use crate::error::{AppError, AppResult};
use crate::library;
use rayon::prelude::*;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Instant;

/// 6: what the lists are ordered and grouped on, with keys of order, the rows of series and
/// authors (`find`), which an index of 5 does not have: its cards are read again.
/// 7: a book in a series without a number is shown without one (an index of 6 said 1 of it).
const INDEX_VERSION: &str = "7";
/// The version of an index that shows the marks of another than the library's first person (see
/// `show`). An earlier Armarius, which knows of no people, takes it for one to be made again from
/// the cards, and does not show one person's marks for another's.
const PERSON_VERSION: &str = "7, a person's";

pub fn index_path(data: &Path) -> PathBuf {
    data.join("index.db")
}

// One index, many requests at once: the window searches while a scan (minutes at 100,000 books)
// or a refresh writes, and covers are enhanced in the background. So the connections to an index
// are not one behind one lock, which would make a search wait for the whole scan. Each request
// takes a connection of its own, as when each opened one: one of those kept idle, or a new one
// when none is (rarely more than three are in use at once). In WAL, readers go on while a writer
// writes, and writers wait for one another through SQLite's own lock and `busy_timeout`, as they
// did: nothing here waits but for the list of the idle ones.

/// How many idle connections to one index are kept; one given back past that is closed.
const MOST_KEPT: usize = 4;

/// The connections kept open to one data folder's index.
#[derive(Default)]
struct Kept {
    idle: Mutex<Vec<Connection>>,
    /// Whether the tables were declared since the index was first opened by this process.
    declared: AtomicBool,
    #[cfg(test)]
    openings: AtomicUsize,
}

fn kept() -> MutexGuard<'static, HashMap<PathBuf, Arc<Kept>>> {
    static KEPT: OnceLock<Mutex<HashMap<PathBuf, Arc<Kept>>>> = OnceLock::new();
    KEPT.get_or_init(Default::default).lock().unwrap_or_else(PoisonError::into_inner)
}

/// A connection to the index, taken for one request: it is kept for the next when dropped.
pub(super) struct Taken {
    conn: Option<Connection>,
    kept: Arc<Kept>,
    /// The rows it had changed when taken (`Connection::total_changes`): given back having
    /// changed more, it counts as a write (`writes`).
    changes: u64,
}

/// How many times this process has written to an index (any index): a connection given back
/// having changed rows, or an index closed. What is kept from an index between two requests (the
/// wall's groups, `find::groups`) is kept for one count; another program writing to the same
/// file is not counted.
static WRITES: AtomicU64 = AtomicU64::new(0);

pub(super) fn writes() -> u64 {
    WRITES.load(Ordering::Acquire)
}

impl Deref for Taken {
    type Target = Connection;
    fn deref(&self) -> &Connection {
        self.conn.as_ref().expect("a connection taken")
    }
}

impl DerefMut for Taken {
    fn deref_mut(&mut self) -> &mut Connection {
        self.conn.as_mut().expect("a connection taken")
    }
}

impl Drop for Taken {
    fn drop(&mut self) {
        let Some(conn) = self.conn.take() else { return };
        if conn.total_changes() != self.changes {
            WRITES.fetch_add(1, Ordering::AcqRel);
        }
        let mut idle = self.kept.idle.lock().unwrap_or_else(PoisonError::into_inner);
        // (one left in the middle of a transaction is not given to the next request: it is closed)
        if idle.len() < MOST_KEPT && conn.is_autocommit() {
            idle.push(conn);
        }
    }
}

/// A connection to the index, made when none is kept. The tables are declared at the first
/// opening; after that only the versions are looked at, at each request, since the file may have
/// been changed by another hand (a test, or another Armarius on this computer).
pub(super) fn open(data: &Path) -> AppResult<Taken> {
    // The file deleted, or its folder removed: Windows does not let it go while it is open, other
    // systems do, and the connections kept would go on with a file no longer there.
    if !index_path(data).is_file() {
        close(data);
    }
    // An index that cannot be opened keeps the library shut: when the file is damaged (or is no
    // database at all), it is set aside and an empty one made, which the folder fills.
    take(data).or_else(|error| match damage(data) {
        Some(what) => {
            set_aside(data, &what)?;
            take(data).map_err(|again| AppError::new(again.code, format!("{} (the index was set aside after: {})", again.detail, error.detail)))
        }
        None => Err(error),
    })
}

fn take(data: &Path) -> AppResult<Taken> {
    let kept = kept().entry(data.to_path_buf()).or_default().clone();
    let idle = kept.idle.lock().unwrap_or_else(PoisonError::into_inner).pop();
    let conn = match idle {
        Some(conn) => conn,
        None => {
            #[cfg(test)]
            kept.openings.fetch_add(1, Ordering::Relaxed);
            connect(data)?
        }
    };
    if !kept.declared.load(Ordering::Acquire) || !current(&conn) {
        declare(&conn)?;
        kept.declared.store(true, Ordering::Release);
    }
    let changes = conn.total_changes();
    Ok(Taken { conn: Some(conn), kept, changes })
}

// ---------------------------------------------------------------- A damaged index

/// Whether an error of SQLite says the file is damaged, or is no database.
fn is_damage(error: &rusqlite::Error) -> bool {
    matches!(error.sqlite_error_code(), Some(rusqlite::ErrorCode::DatabaseCorrupt | rusqlite::ErrorCode::NotADatabase))
}

/// What is wrong with the index's file, when it is damaged; None when it is whole, or cannot be
/// told (a file another program holds, say: only damage sets an index aside). Asked when the
/// index fails, never on the way of a request that succeeds: SQLite's `quick_check` reads every
/// page.
fn damage(data: &Path) -> Option<String> {
    let path = index_path(data);
    if !path.is_file() {
        return None;
    }
    let conn = Connection::open(&path).ok()?;
    let _ = conn.busy_timeout(std::time::Duration::from_secs(20));
    match conn.query_row("PRAGMA quick_check(1)", [], |r| r.get::<_, String>(0)) {
        Ok(said) if said == "ok" => None,
        Ok(said) => Some(said),
        Err(error) if is_damage(&error) => Some(error.to_string()),
        Err(_) => None,
    }
}

/// Indexes set aside since the window last asked, by data folder: what to tell it.
fn remade() -> MutexGuard<'static, HashMap<PathBuf, AppError>> {
    static REMADE: OnceLock<Mutex<HashMap<PathBuf, AppError>>> = OnceLock::new();
    REMADE.get_or_init(Default::default).lock().unwrap_or_else(PoisonError::into_inner)
}

/// Sets a damaged index aside: `index.db` (with its `-wal` and `-shm`) takes the name
/// `index.damaged-<time>.db`, kept for whoever wants to look into it. The thumbnails stay: they
/// are named after the cards, not after the index. The next request makes an empty index,
/// which `stale` says must be read from the folder. Written in the journal of faults, and kept
/// for the window (`take_remade`).
fn set_aside(data: &Path, what: &str) -> AppResult<()> {
    // (Windows does not rename a file held open: this process's connections let it go first)
    close(data);
    let stamp = card::iso(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)).replace([':', '-'], "");
    let mut name = format!("index.damaged-{stamp}.db");
    let mut n = 2;
    while data.join(&name).exists() {
        name = format!("index.damaged-{stamp}-{n}.db");
        n += 1;
    }
    let path = index_path(data);
    // (several tries: an antivirus may hold the file a moment)
    let mut moved = fs::rename(&path, data.join(&name));
    for _ in 0..10 {
        if moved.is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
        moved = fs::rename(&path, data.join(&name));
    }
    moved.map_err(|e| AppError::new("indexDamaged", format!("{}: {what}; it could not be set aside: {e}", path.display())))?;
    for end in ["-wal", "-shm"] {
        let beside = data.join(format!("index.db{end}"));
        if beside.exists() && fs::rename(&beside, data.join(format!("{name}{end}"))).is_err() {
            let _ = fs::remove_file(&beside);
        }
    }
    crate::faults::note("index", &format!("the index could not be opened ({what}): set aside as {name}, made again from the folder"));
    remade().insert(data.to_path_buf(), AppError::new("indexRemade", name));
    Ok(())
}

/// The index of this data folder was set aside since the last time this was asked: the window is
/// told once ("indexRemade", the name it was given in the detail).
pub fn take_remade(data: &Path) -> Option<AppError> {
    remade().remove(data)
}

/// An error met while the index was read, which the index's own damage may explain: when it
/// does, the index is set aside (see `set_aside`) and the error says so.
pub(crate) fn when_damaged(data: &Path, error: AppError) -> AppError {
    match damage(data) {
        Some(what) => match set_aside(data, &what) {
            Ok(()) => AppError::new("indexRemade", error.detail),
            Err(not) => not,
        },
        None => error,
    }
}

/// Lets go of the connections kept to a data folder's index: the idle ones are closed now, those
/// in use when their request ends. For whoever removes the index or its folder, since Windows
/// does not delete a file that is open; the next request opens it again.
///
/// Armarius itself never needs it: when the library changes, the data folder and its index stay
/// (the next scan sees an index of another library and starts it again). So while Armarius runs,
/// `index.db` cannot be deleted by hand on Windows, which it could between two requests before.
pub fn close(data: &Path) {
    // (closed once the list is let go of: the last connection writes the WAL back to the file)
    let gone = kept().remove(data);
    WRITES.fetch_add(1, Ordering::AcqRel);
    drop(gone);
}

fn connect(data: &Path) -> AppResult<Connection> {
    fs::create_dir_all(data)?;
    let conn = Connection::open(index_path(data))?;
    // (several things may write at once, covers being enhanced in the background for one)
    conn.busy_timeout(std::time::Duration::from_secs(20))?;
    // (a book written asks some forty questions, each prepared once and kept: rusqlite keeps 16)
    conn.set_prepared_statement_cache_capacity(64);
    // WAL, so that a search reads while a scan writes; the file keeps it once set. With it,
    // NORMAL: what is written reaches the disk at each checkpoint, not at each commit. A computer
    // that stops (not Armarius alone) may lose the last writes, never the file; and the index is
    // not the library's data: a write lost is a card read again at the next scan, whose time no
    // longer matches. (Should WAL not be had, the journal stays as it was, and FULL with it.)
    let mode: String = conn.query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0)).unwrap_or_default();
    if mode.eq_ignore_ascii_case("wal") {
        conn.execute_batch("PRAGMA synchronous = NORMAL;")?;
    }
    Ok(conn)
}

/// Whether the index is of this version, for the books and for searching: one small question,
/// asked at each request.
fn current(conn: &Connection) -> bool {
    conn.prepare_cached("SELECT coalesce((SELECT value FROM meta WHERE key = 'version') IN (?1, ?3), 0) AND (SELECT value FROM meta WHERE key = 'search') IS ?2")
        .and_then(|mut stmt| stmt.query_row([INDEX_VERSION, find::SEARCH_VERSION, PERSON_VERSION], |r| r.get::<_, bool>(0)))
        .unwrap_or(false)
}

/// The tables, made when they are not there; an index of another version is marked to be read
/// again.
fn declare(conn: &Connection) -> AppResult<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS books (
             id INTEGER PRIMARY KEY,
             uuid TEXT NOT NULL UNIQUE,
             calibre_id INTEGER,
             folder TEXT NOT NULL,
             card_mtime INTEGER NOT NULL,
             card_size INTEGER NOT NULL,
             cover_mtime INTEGER,
             view TEXT NOT NULL,
             about TEXT,
             folder_key TEXT
         );
         CREATE TABLE IF NOT EXISTS files (book INTEGER NOT NULL, sha256 TEXT NOT NULL, title TEXT NOT NULL);
         CREATE INDEX IF NOT EXISTS files_book ON files (book);
         -- a file being added is looked for by its content alone (`title_with_file`)
         CREATE INDEX IF NOT EXISTS files_sha256 ON files (sha256);
         -- the cards still to be read (see `stale`): these hold only the rows marked so, which
         -- are none once the folder has been read, so that the question costs nothing
         CREATE INDEX IF NOT EXISTS books_cards_stale ON books (id) WHERE card_mtime < 0;
         CREATE INDEX IF NOT EXISTS books_search_stale ON books (id) WHERE card_size < 0;",
    )?;
    // The summary searched by "To organize" came after: an older index gets the column, and each
    // book's summary is read from its card the first time it is asked for (`about_texts`).
    if conn.prepare("SELECT about FROM books LIMIT 0").is_err() {
        conn.execute_batch("ALTER TABLE books ADD COLUMN about TEXT;")?;
    }
    // Each folder as `names::key` has it, so that a reading of some places asks for their rows
    // alone (`read_places`). It came after too: an older index gets the column, and the keys it
    // lacks are made by the next such reading (`fill_keys`).
    if conn.prepare("SELECT folder_key FROM books LIMIT 0").is_err() {
        conn.execute_batch("ALTER TABLE books ADD COLUMN folder_key TEXT;")?;
    }
    conn.execute_batch("CREATE INDEX IF NOT EXISTS books_folder_key ON books (folder_key);")?;
    // What searching stands on (see `find`).
    find::prepare(conn)?;
    // An index made by an earlier version does not know everything this one keeps: every card is
    // read again at the next scan. The rows stay, and with them each book's number: a book is not
    // given another number because Armarius was updated.
    let version: Option<String> = conn.query_row("SELECT value FROM meta WHERE key = 'version'", [], |r| r.get(0)).ok();
    if !matches!(version.as_deref(), Some(INDEX_VERSION | PERSON_VERSION)) {
        conn.execute_batch("UPDATE books SET card_mtime = -1;")?;
        conn.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('version', ?1)", [INDEX_VERSION])?;
        // The thumbnails an earlier version named by number (0.4.0) go at the next scan.
        conn.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('numbered_thumbs', 'drop')", [])?;
    }
    Ok(())
}

/// The file name of a book's thumbnail: made from the id in its card, which the book keeps
/// wherever it goes, and not from its number in this index, which another book can be given when
/// the index is built again. (Not the id itself: nothing says a card's id can be a file name.)
pub fn thumb_name(card_id: &str) -> String {
    let digest = Sha256::digest(card_id.as_bytes());
    let name: String = digest.iter().take(16).map(|byte| format!("{byte:02x}")).collect();
    format!("{name}.jpg")
}

fn thumb_path(data: &Path, card_id: &str) -> PathBuf {
    library::thumbs_dir(data).join(thumb_name(card_id))
}

/// Thumbnails used to be named after the book's number (`1234.jpg`). Those of a library that is a
/// folder are removed: a number may have gone to another book since, and nothing says whose cover
/// such a file shows.
fn drop_numbered_thumbs(data: &Path) {
    let Ok(entries) = fs::read_dir(library::thumbs_dir(data)) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.strip_suffix(".jpg").is_some_and(|stem| !stem.is_empty() && stem.bytes().all(|b| b.is_ascii_digit())) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// The card's summary as plain text, for searching ("" when it has none).
pub fn about(card: &Card) -> String {
    let text = card.description.as_deref().map(crate::bookfile::plain).unwrap_or_default();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The stars of a card, in half stars.
fn stars(card: &Card) -> Option<i64> {
    card.rating.map(|stars| (stars * 2.0).round() as i64).filter(|r| *r > 0)
}

/// The book as the interface shows it, from its card.
pub fn view(id: i64, folder: &str, card: &Card, has_cover: bool) -> Book {
    let mut formats: Vec<String> = card.files.iter().map(|f| f.format.to_uppercase()).collect();
    formats.sort();
    formats.dedup();
    Book {
        id,
        title: card.title.clone(),
        sort: card.sort_title.clone().unwrap_or_else(|| card::title_sort(&card.title, card.language())),
        authors: crate::calibre::split_authors(&card.authors),
        author_sort: card.author_sort.clone().unwrap_or_else(|| card::author_sort(&crate::calibre::split_authors(&card.authors))),
        series: card.series.as_ref().map(|s| s.name.clone()),
        series_index: card.series.as_ref().and_then(|s| s.index),
        custom_series: card.cycle.as_ref().map(|c| vec![CustomSeries { label: "cycle".into(), name: "Cycle".into(), value: c.name.clone(), index: c.index }]).unwrap_or_default(),
        tags: card.tags.clone(),
        languages: card.languages.clone(),
        formats,
        pubdate: card.published.clone(),
        added: card.added.clone(),
        rating: stars(card),
        has_cover,
        has_comments: card.description.as_ref().is_some_and(|d| !d.trim().is_empty()),
        path: folder.to_string(),
        uuid: Some(card.id.clone()),
        thumb: has_cover.then(|| thumb_name(&card.id)),
        read: marks::state(card).map(str::to_string),
        finished: marks::days(card).last().cloned(),
        organized: card.organized.is_some(),
        fields: card.fields.iter().filter(|(_, value)| is_value(value)).map(|(id, value)| (id.clone(), value.clone())).collect(),
    }
}

/// A value of a field of one's own the window knows how to show: what another program wrote there
/// of another shape stays on the card.
fn is_value(value: &serde_json::Value) -> bool {
    use serde_json::Value;
    match value {
        Value::String(_) | Value::Number(_) | Value::Bool(_) => true,
        Value::Array(values) => values.iter().all(Value::is_string),
        _ => false,
    }
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ScanReport {
    pub books: usize,
    pub added: usize,
    pub updated: usize,
    pub removed: usize,
    /// Folders whose card could not be read.
    pub unreadable: Vec<String>,
    /// Folders holding a second copy of a book already found elsewhere.
    pub duplicates: Vec<String>,
    /// Copies a sync tool left beside a file it could not reconcile with another device's
    /// ("book (conflicted copy).json", "book.sync-conflict-….json", "book-PC.json"…), as paths in
    /// the library with `/`. Nothing reads them: what they hold is for the user to look at.
    pub conflicts: Vec<String>,
    /// Files a cut left half written (`….part`), as paths in the library with `/`; and the
    /// folders of books an adding cut before their card (`Author/Title/`, ending with `/`: what
    /// is in one goes with it).
    pub unfinished: Vec<String>,
    pub thumbs_made: usize,
    /// Thumbnails left to be made after the library opens (`Thumbs::Later`).
    pub thumbs_left: usize,
    pub seconds: f64,
}

struct Row {
    id: i64,
    uuid: String,
    card_mtime: i64,
    card_size: i64,
    cover_mtime: Option<i64>,
}

pub(crate) struct Found {
    pub(crate) folder: String,
    card_mtime: i64,
    card_size: i64,
    cover_mtime: Option<i64>,
}

/// Every book folder of the library: `<Author>/<Title>/book.json`.
pub(crate) fn book_folders(library: &Path) -> AppResult<Vec<Found>> {
    Ok(listed_books(library, &|_, _| {})?.0.into_iter().map(|book| book.found).collect())
}

/// A book's folder as one listing of it shows it.
pub(crate) struct Listed {
    found: Found,
    /// Its files left by a sync tool after a conflict, and half written by a cut.
    conflicts: Vec<String>,
    unfinished: Vec<String>,
    /// Its `history` and `extras` folders, looked into for the same.
    inner: Vec<String>,
}

/// What one listing of a folder where a book's would be (`Author/Title`) found there.
enum Listing {
    Book(Listed),
    /// A folder with no card: an adding makes the book's folder, copies its files in and writes
    /// its card last, so a cut in between leaves this.
    NoCard,
    /// Not a folder, or one that cannot be listed.
    Unlisted,
}

/// Every book folder of the library, each listed once, and the folders where a book's would be
/// that hold no card. Nothing is asked of a file apart: on a folder synced from the network
/// (Google Drive's, say), each question about one file costs as much as the listing of a whole
/// folder, and the listing says all that is needed. `progress` is told how many of the authors'
/// folders have been listed, out of how many: at the start, every `LISTED_EVERY`, at the end.
fn listed_books(library: &Path, progress: &(dyn Fn(usize, usize) + Sync)) -> AppResult<(Vec<Listed>, Vec<String>)> {
    let mut authors: Vec<PathBuf> = Vec::new();
    for entry in fs::read_dir(library).map_err(|e| AppError::new("libraryUnreachable", format!("{}: {e}", library.display())))? {
        let entry = entry?;
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            authors.push(entry.path());
        }
    }
    let (listed_now, total) = (AtomicUsize::new(0), authors.len());
    progress(0, total);
    let listed: Vec<Result<Listed, String>> = authors
        .par_iter()
        .flat_map_iter(|author| {
            let author_name = author.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let mut out = Vec::new();
            if let Ok(entries) = fs::read_dir(author) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    let folder = format!("{author_name}/{name}");
                    // (a file is not a book's folder: listing it fails, as asking for its card did)
                    match list_book(&entry.path(), folder.clone()) {
                        Listing::Book(book) => out.push(Ok(book)),
                        Listing::NoCard if !name.starts_with('.') => out.push(Err(folder)),
                        Listing::NoCard | Listing::Unlisted => {}
                    }
                }
            }
            let n = listed_now.fetch_add(1, Ordering::Relaxed) + 1;
            if n.is_multiple_of(LISTED_EVERY) || n == total {
                progress(n, total);
            }
            out
        })
        .collect();
    let (mut found, mut no_card): (Vec<Listed>, Vec<String>) = (Vec::new(), Vec::new());
    for listing in listed {
        match listing {
            Ok(book) => found.push(book),
            Err(folder) => no_card.push(folder),
        }
    }
    found.sort_by(|a, b| a.found.folder.cmp(&b.found.folder));
    no_card.sort();
    Ok((found, no_card))
}

/// One listing of a book's folder: its card and its cover, and what does not belong there.
fn list_book(dir: &Path, folder: String) -> Listing {
    // the names of a book's own files, as the system compares them (Windows and macOS do not
    // tell capitals from small letters)
    let is = |name: &str, own: &str| if cfg!(any(windows, target_os = "macos")) { name.eq_ignore_ascii_case(own) } else { name == own };
    let (mut card, mut cover) = (None, None);
    let (mut conflicts, mut unfinished, mut inner) = (Vec::new(), Vec::new(), Vec::new());
    let Ok(entries) = fs::read_dir(dir) else { return Listing::Unlisted };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_dir() {
            if name == card::HISTORY_DIR || name == card::EXTRAS_DIR {
                inner.push(format!("{folder}/{name}"));
            }
            continue;
        }
        // what the listing says of a file, or of what a link leads to
        let stat = || if kind.is_symlink() { stat(&entry.path()) } else { entry.metadata().ok().and_then(|m| stat_of(&m)) };
        if is(&name, CARD_FILE) {
            card = stat();
        } else if is(&name, COVER_FILE) {
            cover = stat();
        } else if name.ends_with(crate::durable::PART) {
            unfinished.push(format!("{folder}/{name}"));
        } else if is_conflict_copy(&name, true) {
            conflicts.push(format!("{folder}/{name}"));
        }
    }
    let Some((card_mtime, card_size)) = card else { return Listing::NoCard };
    Listing::Book(Listed { found: Found { folder, card_mtime, card_size: card_size as i64, cover_mtime: cover.map(|(m, _)| m) }, conflicts, unfinished, inner })
}

/// What sync tools put in the name of the copy they leave after a conflict: Dropbox ("conflicted
/// copy", "Case Conflict", and in other languages "copie en conflit", "in Konflikt stehende
/// Kopie"…), Nextcloud and ownCloud ("conflicted copy", "_conflict-"), Syncthing
/// (".sync-conflict-"), Google Drive ("[Conflict]"), Seafile ("SFConflict"), odrive
/// ("(conflict)"). Not the word alone: a book's file is named after its title, which may hold it.
pub(super) const CONFLICT_MARKS: [&str; 12] =
    ["conflicted copy", "case conflict", ".sync-conflict-", "_conflict-", "[conflict]", "(conflict", "sfconflict", "en conflit", "konflikt stehende", "in conflitto", "en conflicto", "em conflito"];

/// Whether a file of a book's folder is the copy a sync tool left after a conflict. Besides the
/// marks above, a second card, cover or `notes.json` beside the book's own is one: OneDrive adds the computer's
/// name ("book-LAPTOP.json"), Google Drive a number ("book (1).json"), iCloud one too ("book
/// 2.json"). `in_book` says the file is in the book's folder itself, where the card is.
pub(crate) fn is_conflict_copy(name: &str, in_book: bool) -> bool {
    let lower = name.to_lowercase();
    if CONFLICT_MARKS.iter().any(|mark| lower.contains(mark)) {
        return true;
    }
    let other = |stem: &str, extensions: &[&str], own: &str| lower != own && lower.starts_with(stem) && extensions.iter().any(|e| lower.ends_with(e));
    in_book && (other("book", &[".json"], CARD_FILE) || (!lower.starts_with("cover-reserve") && other("cover", &[".jpg", ".jpeg"], COVER_FILE)) || other("notes", &[".json"], super::notes::NOTES_FILE))
}

/// The copies left by a sync tool after a conflict, and the files a cut left half written, in
/// the library: in each book's folder (its `history` and `extras` too), at the library's root and
/// in Armarius's own folder there (shelves, readers); and the books' folders with no card
/// (`no_card`), each as itself with a `/` after it. Paths in the library, with `/`, in order. The
/// books' own folders are as their listing (`listed_books`) found them.
fn strays(library: &Path, books: &[Listed], no_card: &[String]) -> (Vec<String>, Vec<String>) {
    let own = ".armarius";
    let mut places: Vec<String> = vec![String::new(), own.to_string()];
    for entry in fs::read_dir(library.join(own)).into_iter().flatten().flatten() {
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            places.push(format!("{own}/{}", entry.file_name().to_string_lossy()));
        }
    }
    // (each computer, and each person, has a folder of its own under those)
    for own in [super::computers::COMPUTERS_DIR, super::people::PEOPLE_DIR] {
        for entry in fs::read_dir(library.join(own)).into_iter().flatten().flatten() {
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                places.push(format!("{own}/{}", entry.file_name().to_string_lossy()));
            }
        }
    }
    places.extend(books.iter().flat_map(|book| book.inner.iter().cloned()));
    // (none of these is a book's own folder: a second card or cover there is no conflict)
    let look = |folder: &String| -> (Vec<String>, Vec<String>) {
        let (mut conflicts, mut unfinished) = (Vec::new(), Vec::new());
        let dir = if folder.is_empty() { library.to_path_buf() } else { library.join(folder) };
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = if folder.is_empty() { name.clone() } else { format!("{folder}/{name}") };
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            } else if name.ends_with(crate::durable::PART) {
                unfinished.push(path);
            } else if is_conflict_copy(&name, false) {
                conflicts.push(path);
            }
        }
        (conflicts, unfinished)
    };
    let found: Vec<(Vec<String>, Vec<String>)> = places.par_iter().map(look).collect();
    let mut conflicts: Vec<String> = books.iter().flat_map(|book| book.conflicts.iter().cloned()).collect();
    let mut unfinished: Vec<String> = books.iter().flat_map(|book| book.unfinished.iter().cloned()).collect();
    unfinished.extend(no_card.iter().map(|folder| format!("{folder}/")));
    for (c, u) in found {
        conflicts.extend(c);
        unfinished.extend(u);
    }
    conflicts.sort();
    unfinished.sort();
    (conflicts, unfinished)
}

/// What the last reading of the whole folder found that is no book: kept in the index until the
/// next one, for "My library" (see `found`).
#[derive(Serialize, serde::Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Strays {
    pub conflicts: Vec<String>,
    pub unfinished: Vec<String>,
    pub unreadable: Vec<String>,
    /// The folders whose card has the id of a book read in another: no book of the library is
    /// theirs.
    pub copies: Vec<Copied>,
}

/// A folder whose card has another book's id (a folder copied by hand, most often).
#[derive(Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
pub struct Copied {
    pub folder: String,
    pub id: String,
}

/// What the last reading of the whole folder found (`Strays`); nothing before the first.
pub fn strays_found(data: &Path) -> AppResult<Strays> {
    let conn = open(data)?;
    let kept: Option<String> = conn.query_row("SELECT value FROM meta WHERE key = 'found'", [], |r| r.get(0)).ok();
    Ok(kept.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default())
}

/// Puts right the copies "My library" shows: those `gone` are no more, those `left` were found since the last reading of the whole folder. How many of those it
/// did not show yet.
pub(super) fn set_conflicts(data: &Path, gone: &[String], left: &[String]) -> AppResult<usize> {
    let mut strays = strays_found(data)?;
    let before = strays.conflicts.clone();
    strays.conflicts.retain(|path| !gone.contains(path));
    let new: Vec<String> = left.iter().filter(|path| !before.contains(path)).cloned().collect();
    let count = new.len();
    strays.conflicts.extend(new);
    if strays.conflicts != before {
        strays.conflicts.sort();
        let text = serde_json::to_string(&strays).map_err(|e| AppError::new("internal", e))?;
        open(data)?.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('found', ?1)", [text])?;
    }
    Ok(count)
}

fn thumb_is_current(data: &Path, card_id: &str, cover_mtime: i64) -> bool {
    stat(&thumb_path(data, card_id)).is_some_and(|(thumb, _)| thumb >= cover_mtime)
}

/// The lock each scan of a data folder's index holds from its start to its end: two scans of one
/// index at once would read the same cards twice and write the same thumbnails' files together.
fn scan_lock(data: &Path) -> Arc<Mutex<()>> {
    static LOCKS: OnceLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> = OnceLock::new();
    let mut locks = LOCKS.get_or_init(Default::default).lock().unwrap_or_else(PoisonError::into_inner);
    locks.entry(data.to_path_buf()).or_default().clone()
}

/// Brings the index in line with the folder: new books, changed cards, removed folders, and the
/// cover thumbnails. Cards that did not change since the last scan are not read again. Progress
/// is the number of book folders found (`0` of them), then the thumbnails made.
pub fn scan<F>(library: &Path, data: &Path, progress: F) -> AppResult<ScanReport>
where
    F: Fn(usize, usize) + Sync,
{
    scan_in_steps(library, data, Thumbs::Now, |step| {
        if matches!(step.step, "books" | "covers") {
            progress(step.done, step.total);
        }
    })
}

/// `scan`, leaving the thumbnails to be made once the library is open: by `resume_thumbs`,
/// which `library::load` calls.
pub fn scan_leaving_thumbs<F>(library: &Path, data: &Path, progress: F) -> AppResult<ScanReport>
where
    F: Fn(usize, usize) + Sync,
{
    scan_in_steps(library, data, Thumbs::Later, |step| {
        if matches!(step.step, "books" | "covers") {
            progress(step.done, step.total);
        }
    })
}

/// The most books a reading of the whole folder writes or takes out one by one, the counts of the
/// filters' lists and the rows of series and authors following each (`find::Counts::Now`); past
/// it, they are made again once at the end.
const FOLLOWED: usize = 500;

/// How often a reading of the folder says how far it is, in authors' folders listed, cards read
/// and books written: often enough for the bar to move at 10,000 books, seldom enough that the
/// telling costs nothing next to the work (at 100,000 books, some 700 + 4,000 + 400 times).
const LISTED_EVERY: usize = 64;
const READ_EVERY: usize = 25;
const WRITTEN_EVERY: usize = 250;

/// When a scan makes the thumbnails of the covers it found new or changed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Thumbs {
    /// Before it ends.
    Now,
    /// After: the library opens first, without them (a library read from scratch waits for the
    /// cards alone, which take less than half the time on a folder synced from the network).
    Later,
}

/// `scan`, telling each step apart, in this order (each with `done` of `total`):
/// - "opening": the index opened, and what it knew read (both 0);
/// - "folders": the authors' folders listed;
/// - "books": the book folders found (`done` is 0);
/// - "cards": the cards read;
/// - "writing": the books written into the index (none when no card changed);
/// - "order": the index put in order, the indexes of order made and the counts of the lists
///   (both 0; when many books were written: every one anew, or more than `FOLLOWED`);
/// - "covers": the thumbnails made.
///
/// One scan of an index at a time: a second one waits for the first to end, and stops the
/// thumbnails left by an earlier one being made.
pub fn scan_in_steps<F>(library: &Path, data: &Path, thumbs_when: Thumbs, progress: F) -> AppResult<ScanReport>
where
    F: Fn(library::Progress) + Sync,
{
    stop_thumbs(data);
    let lock = scan_lock(data);
    let _alone = lock.lock().unwrap_or_else(PoisonError::into_inner);
    let started = Instant::now();
    let marker = read_marker(library).ok_or_else(|| AppError::new("notALibrary", library.display()))?;
    progress(library::Progress { step: "opening", done: 0, total: 0 });
    let mut conn = open(data)?;
    let known: Option<String> = conn.query_row("SELECT value FROM meta WHERE key = 'library'", [], |r| r.get(0)).ok();
    // The index is of another library, or of none yet: start again, thumbnails included (a copy
    // of a library holds the same cards, and its covers may be others). Nothing is removed before
    // the end: a scan that fails leaves the index as it was.
    let other_library = known.as_deref().is_some_and(|id| id != marker.id);
    let fresh = known.as_deref() != Some(marker.id.as_str());
    let numbered_thumbs = conn.query_row("SELECT 1 FROM meta WHERE key = 'numbered_thumbs'", [], |_| Ok(())).is_ok();

    let mut rows: HashMap<String, Row> = HashMap::new();
    if !fresh {
        let mut stmt = conn.prepare("SELECT id, uuid, folder, card_mtime, card_size, cover_mtime FROM books")?;
        let found = stmt.query_map([], |r| Ok((r.get::<_, String>(2)?, Row { id: r.get(0)?, uuid: r.get(1)?, card_mtime: r.get(3)?, card_size: r.get(4)?, cover_mtime: r.get(5)? })))?;
        for row in found {
            let (folder, row) = row?;
            rows.insert(names::key(&folder), row);
        }
    }
    let by_uuid: HashMap<String, i64> = rows.values().map(|r| (r.uuid.clone(), r.id)).collect();
    let old_cover: HashMap<i64, Option<i64>> = rows.values().map(|r| (r.id, r.cover_mtime)).collect();
    // books (their cards' ids) whose cover is another file than at the last scan: their thumbnail is made again
    let mut new_cover: HashSet<String> = HashSet::new();
    let mut used_ids: HashSet<i64> = rows.values().map(|r| r.id).collect();
    let mut next_id = used_ids.iter().copied().max().unwrap_or(0) + 1;

    let (listed, no_card) = listed_books(library, &|done, total| progress(library::Progress { step: "folders", done, total }))?;
    progress(library::Progress { step: "books", done: 0, total: listed.len() });
    let (conflicts, unfinished) = strays(library, &listed, &no_card);
    let folders: Vec<Found> = listed.into_iter().map(|book| book.found).collect();

    // Cards to read: new folders and cards changed since the last scan.
    let changed: Vec<&Found> =
        folders.iter().filter(|f| !rows.get(&names::key(&f.folder)).is_some_and(|r| r.card_mtime == f.card_mtime && r.card_size == f.card_size && r.cover_mtime == f.cover_mtime)).collect();
    let (cards_read, cards_total) = (AtomicUsize::new(0), changed.len());
    progress(library::Progress { step: "cards", done: 0, total: cards_total });
    let read: Vec<(&Found, Result<Card, String>)> = changed
        .par_iter()
        .map(|f| {
            let card = Card::read(&library.join(&f.folder)).map_err(|e| e.detail);
            let n = cards_read.fetch_add(1, Ordering::Relaxed) + 1;
            if n.is_multiple_of(READ_EVERY) || n == cards_total {
                progress(library::Progress { step: "cards", done: n, total: cards_total });
            }
            (*f, card)
        })
        .collect();
    // numbers of calibre books are theirs: a book that never was in calibre takes one above them all
    let highest = read.iter().filter_map(|(_, card)| card.as_ref().ok().and_then(Card::calibre_id)).max().unwrap_or(0);
    next_id = next_id.max(highest + 1);

    let mut report = ScanReport { conflicts, unfinished, ..Default::default() };
    let mut copies: Vec<Copied> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let changed_keys: HashSet<String> = changed.iter().map(|f| names::key(&f.folder)).collect();
    // Books whose card did not change keep their row.
    for f in &folders {
        let key = names::key(&f.folder);
        if !changed_keys.contains(&key)
            && let Some(row) = rows.get(&key)
        {
            seen.insert(row.uuid.clone());
        }
    }

    // Every row the index has is to be written again or taken out (the index of an earlier
    // version marks every card to be read again): the tables are emptied first, and each book
    // written new, as at a first reading, keeping its number. Taking each book out of the
    // full-text table and putting it back made the reading after an update the longer of the two.
    let anew = !fresh && seen.is_empty();
    // A few books changed: each one's counts, series and authors follow it, as when one book is
    // changed. Many: they are all made again once, at the end (a few hundred milliseconds at
    // 100,000 books, where following each would take longer).
    let counts = if !fresh && !anew && changed.len() + (rows.len() - seen.len()) <= FOLLOWED { find::Counts::Now } else { find::Counts::AtTheEnd };
    // (the tables emptied first are part of the writing)
    let to_write = read.len();
    if to_write > 0 {
        progress(library::Progress { step: "writing", done: 0, total: to_write });
    }
    // (taken at once: whose marks it shows is read first, and stays so until the end)
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if fresh {
        shows(&tx, None)?;
    }
    let whose = Whose::of(&tx, library)?;
    if fresh || anew {
        tx.execute_batch("DELETE FROM books; DELETE FROM files;")?;
        find::clear(&tx)?;
        // (the indexes of order made once at the end, not book by book: see `find::unindexed`)
        find::unindexed(&tx)?;
    }
    // (which fields of one's own the library has, before the books that have values: one that
    // came or went since says of which other books the words are to be written again. A file that
    // cannot be read now leaves what the index knew)
    if let Ok(fields) = super::fields::list(library) {
        find::fields_are(&tx, &fields)?;
    }
    if fresh {
        tx.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('library', ?1)", [&marker.id])?;
    }
    let mut covers: Vec<(String, String, i64)> = Vec::new();
    for (n, (f, card)) in read.into_iter().enumerate() {
        if n > 0 && n.is_multiple_of(WRITTEN_EVERY) {
            progress(library::Progress { step: "writing", done: n, total: to_write });
        }
        let card = match card {
            Ok(card) => card,
            Err(_) => {
                report.unreadable.push(f.folder.clone());
                continue;
            }
        };
        if !seen.insert(card.id.clone()) {
            report.duplicates.push(f.folder.clone());
            copies.push(Copied { folder: f.folder.clone(), id: card.id });
            continue;
        }
        let id = match by_uuid.get(&card.id) {
            Some(id) => {
                report.updated += 1;
                if old_cover.get(id).copied().flatten() != f.cover_mtime {
                    new_cover.insert(card.id.clone());
                }
                *id
            }
            None => {
                report.added += 1;
                let id = card.calibre_id().filter(|id| *id > 0 && !used_ids.contains(id)).unwrap_or_else(|| {
                    while used_ids.contains(&next_id) {
                        next_id += 1;
                    }
                    next_id
                });
                used_ids.insert(id);
                id
            }
        };
        let card = whose.said(&tx, id, &card)?;
        let book = view(id, &f.folder, &card, f.cover_mtime.is_some());
        let json = serde_json::to_string(&book).map_err(|e| AppError::new("internal", e))?;
        tx.execute(
            "INSERT INTO books (id, uuid, calibre_id, folder, card_mtime, card_size, cover_mtime, view, about, folder_key) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(id) DO UPDATE SET uuid = ?2, calibre_id = ?3, folder = ?4, card_mtime = ?5, card_size = ?6, cover_mtime = ?7, view = ?8, about = ?9, folder_key = ?10",
            params![id, card.id, card.calibre_id(), f.folder, f.card_mtime, f.card_size, f.cover_mtime, json, about(&card), names::key(&f.folder)],
        )?;
        write_files(&tx, id, &card)?;
        find::write(&tx, id, &card, &book, counts)?;
    }
    if to_write > 0 {
        progress(library::Progress { step: "writing", done: to_write, total: to_write });
    }
    // What is made once for every book, when many were written: the indexes of order, the counts
    // of the filters' lists, the rows of series and authors (`find::forget_orphans`), until the
    // write is done.
    if fresh || anew || counts == find::Counts::AtTheEnd {
        progress(library::Progress { step: "order", done: 0, total: 0 });
    }
    if fresh || anew {
        find::indexed(&tx)?;
    }
    // Books whose folder is gone (or now holds another book).
    let gone: Vec<&Row> = rows.values().filter(|r| !seen.contains(&r.uuid)).collect();
    for row in &gone {
        tx.execute("DELETE FROM books WHERE id = ?1", [row.id])?;
        tx.execute("DELETE FROM files WHERE book = ?1", [row.id])?;
        find::forget(&tx, row.id, counts)?;
        library::remove_thumb(&thumb_path(data, &row.uuid));
    }
    report.removed = gone.len();
    // What a book left behind when it was taken out by halves (a crash in the middle, or an earlier
    // version that took it out in several writes): the search would answer a number that is no book.
    tx.execute("DELETE FROM files WHERE book NOT IN (SELECT id FROM books)", [])?;
    find::forget_orphans(&tx, counts)?;
    {
        let mut stmt = tx.prepare("SELECT uuid, folder, cover_mtime FROM books WHERE cover_mtime IS NOT NULL")?;
        let found = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))?;
        for row in found {
            covers.push(row?);
        }
    }
    report.books = tx.query_row("SELECT count(*) FROM books", [], |r| r.get::<_, i64>(0))? as usize;
    // what this reading found that is no book, for "My library" to show until the next one
    let strays = Strays { conflicts: report.conflicts.clone(), unfinished: report.unfinished.clone(), unreadable: report.unreadable.clone(), copies };
    tx.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('found', ?1)", [serde_json::to_string(&strays).map_err(|e| AppError::new("internal", e))?])?;
    tx.commit()?;
    follow_fields(library, &mut conn)?;
    if to_write > 0 || report.removed > 0 {
        books_changed(data);
    }

    if numbered_thumbs {
        drop_numbered_thumbs(data);
        conn.execute("DELETE FROM meta WHERE key = 'numbered_thumbs'", [])?;
    }
    // Thumbnails of new and changed covers.
    let thumbs = library::thumbs_dir(data);
    fs::create_dir_all(&thumbs)?;
    let todo: Vec<&(String, String, i64)> = covers.iter().filter(|(card_id, _, mtime)| other_library || new_cover.contains(card_id) || !thumb_is_current(data, card_id, *mtime)).collect();
    if thumbs_when == Thumbs::Later {
        // What is to be made again goes now: `make_thumbs` makes what has no thumbnail as recent
        // as its cover.
        for (card_id, _, _) in &todo {
            let _ = fs::remove_file(thumbs.join(thumb_name(card_id)));
        }
        if !todo.is_empty() {
            conn.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('thumbs', 'later')", [])?;
        }
        report.thumbs_left = todo.len();
        report.seconds = started.elapsed().as_secs_f64();
        return Ok(report);
    }
    let done = AtomicUsize::new(0);
    let total_thumbs = todo.len();
    report.thumbs_made = todo
        .par_iter()
        .filter(|(card_id, folder, _)| {
            let made = library::make_thumb(&library.join(folder).join(COVER_FILE), &thumbs.join(thumb_name(card_id))).is_ok();
            let n = done.fetch_add(1, Ordering::Relaxed) + 1;
            if n.is_multiple_of(25) || n == total_thumbs {
                progress(library::Progress { step: "covers", done: n, total: total_thumbs });
            }
            made
        })
        .count();
    // (a cover that could not be read stays without a thumbnail, as when it is made later)
    conn.execute("DELETE FROM meta WHERE key = 'thumbs'", [])?;
    report.seconds = started.elapsed().as_secs_f64();
    Ok(report)
}

// ---------------------------------------------------------------- Thumbnails made later

/// How many thumbnails have been made, out of how many, after the library opened.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThumbsMade {
    pub done: usize,
    pub total: usize,
}

/// The making of thumbnails left by a scan, per data folder.
#[derive(Default)]
struct Making {
    /// Changed by each scan: a making begun before it stops.
    generation: u64,
    running: bool,
}

#[derive(Default)]
struct Makers {
    state: Mutex<HashMap<PathBuf, Making>>,
    idle: std::sync::Condvar,
}

fn makers() -> &'static Makers {
    static MAKERS: OnceLock<Makers> = OnceLock::new();
    MAKERS.get_or_init(Default::default)
}

type Told = dyn Fn(&Path, ThumbsMade) + Send + Sync;
static TOLD: OnceLock<Box<Told>> = OnceLock::new();

/// Where the thumbnails made after the library opened are told (to the window, as
/// "thumbnails-made" events): now and then while they are made, and once at the end. Set once,
/// when the application starts.
pub fn report_thumbs(told: impl Fn(&Path, ThumbsMade) + Send + Sync + 'static) {
    let _ = TOLD.set(Box::new(told));
}

type Books = dyn Fn(&Path) + Send + Sync;
static BOOKS: OnceLock<Box<Books>> = OnceLock::new();

/// Where it is told that books came into the index of this data folder, changed or left it: called
/// on the thread that wrote them, after each write, so it has to be quick. Set once, when the
/// application starts.
pub fn report_books(told: impl Fn(&Path) + Send + Sync + 'static) {
    let _ = BOOKS.set(Box::new(told));
}

fn books_changed(data: &Path) {
    if let Some(told) = BOOKS.get() {
        told(data);
    }
}

/// A scan begins: a making of thumbnails under way stops after the thumbnails it is making.
fn stop_thumbs(data: &Path) {
    makers().state.lock().unwrap_or_else(PoisonError::into_inner).entry(data.to_path_buf()).or_default().generation += 1;
}

/// Ends a making however it ends (a panic included): another one can start, and those who wait
/// for it go on.
struct Running(PathBuf);

impl Drop for Running {
    fn drop(&mut self) {
        let makers = makers();
        if let Some(making) = makers.state.lock().unwrap_or_else(PoisonError::into_inner).get_mut(&self.0) {
            making.running = false;
        }
        makers.idle.notify_all();
    }
}

/// Makes, on a thread of its own, the thumbnails a scan left to be made (`Thumbs::Later`), unless
/// that is under way already. Also after Armarius was closed while they were made: the index says
/// so until the last one is made.
pub fn resume_thumbs(library: &Path, data: &Path) {
    let left = open(data).is_ok_and(|conn| conn.query_row("SELECT 1 FROM meta WHERE key = 'thumbs'", [], |_| Ok(())).is_ok());
    if !left {
        return;
    }
    let generation = {
        let mut state = makers().state.lock().unwrap_or_else(PoisonError::into_inner);
        let making = state.entry(data.to_path_buf()).or_default();
        if making.running {
            return;
        }
        making.running = true;
        making.generation
    };
    let running = Running(data.to_path_buf());
    let library = library.to_path_buf();
    // (if the thread cannot start, `running` is dropped with it: the next opening tries again)
    let _ = std::thread::Builder::new().name("thumbnails".into()).spawn(move || {
        let running = running;
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| make_thumbs(&library, &running.0, generation)));
        // (the covers decoded on the way are not kept while the library stays open)
        crate::give_back();
    });
}

/// Waits until no thumbnail is being made for this data folder.
pub fn wait_for_thumbs(data: &Path) {
    let makers = makers();
    let mut state = makers.state.lock().unwrap_or_else(PoisonError::into_inner);
    while state.get(data).is_some_and(|making| making.running) {
        state = makers.idle.wait(state).unwrap_or_else(PoisonError::into_inner);
    }
}

/// Makes the thumbnails the index's covers have not got (or older than the cover), until a scan
/// begins. Scans wait for it: one writer of the thumbnails at a time.
fn make_thumbs(library: &Path, data: &Path, generation: u64) {
    let lock = scan_lock(data);
    let _alone = lock.lock().unwrap_or_else(PoisonError::into_inner);
    let current = || makers().state.lock().unwrap_or_else(PoisonError::into_inner).get(data).is_some_and(|making| making.generation == generation);
    if !current() {
        return;
    }
    let covers: Vec<(String, String, i64)> = match open(data).and_then(|conn| {
        let mut stmt = conn.prepare("SELECT uuid, folder, cover_mtime FROM books WHERE cover_mtime IS NOT NULL")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }) {
        Ok(covers) => covers,
        Err(_) => return,
    };
    let thumbs = library::thumbs_dir(data);
    if fs::create_dir_all(&thumbs).is_err() {
        return;
    }
    let todo: Vec<&(String, String, i64)> = covers.iter().filter(|(card_id, _, mtime)| !thumb_is_current(data, card_id, *mtime)).collect();
    let total = todo.len();
    let tell = |done| {
        if let Some(told) = TOLD.get() {
            told(data, ThumbsMade { done, total });
        }
    };
    let (done, stopped) = (AtomicUsize::new(0), AtomicBool::new(false));
    let last_told = Mutex::new(Instant::now());
    todo.par_iter().for_each(|(card_id, folder, _)| {
        if stopped.load(Ordering::Relaxed) || !current() {
            stopped.store(true, Ordering::Relaxed);
            return;
        }
        let _ = library::make_thumb(&library.join(folder).join(COVER_FILE), &thumbs.join(thumb_name(card_id)));
        let n = done.fetch_add(1, Ordering::Relaxed) + 1;
        // now and then, so that the wall shows them as they come without being drawn again for each
        if let Ok(mut last) = last_told.try_lock()
            && last.elapsed() >= std::time::Duration::from_secs(2)
        {
            *last = Instant::now();
            tell(n);
        }
    });
    if stopped.load(Ordering::Relaxed) || !current() {
        return;
    }
    if let Ok(conn) = open(data) {
        let _ = conn.execute("DELETE FROM meta WHERE key = 'thumbs'", []);
    }
    tell(total);
}

fn write_files(conn: &Connection, id: i64, card: &Card) -> AppResult<()> {
    conn.execute("DELETE FROM files WHERE book = ?1", [id])?;
    for hash in card.files.iter().filter_map(|f| f.sha256.as_ref()) {
        conn.execute("INSERT INTO files (book, sha256, title) VALUES (?1, ?2, ?3)", params![id, hash, card.title])?;
    }
    Ok(())
}

/// The title of a book of the library that holds a file of this content (SHA-256), if the index
/// knows one.
pub fn title_with_file(data: &Path, sha256: &str) -> AppResult<Option<String>> {
    let conn = open(data)?;
    let mut stmt = conn.prepare_cached("SELECT title FROM files WHERE sha256 = ?1 LIMIT 1")?;
    Ok(stmt.query_row([sha256], |r| r.get(0)).optional()?)
}

/// The folders the index has under an author's (`Author/…`), as `names::key` has them: the
/// names an adding must not give a book of that author's.
pub fn folder_keys_under(data: &Path, author: &str) -> AppResult<Vec<String>> {
    let mut conn = open(data)?;
    fill_keys(&mut conn)?;
    let (from, to) = key_range(author);
    let mut stmt = conn.prepare_cached("SELECT folder_key FROM books WHERE folder_key >= ?1 AND folder_key < ?2")?;
    let keys = stmt.query_map([from, to], |r| r.get(0))?.collect::<Result<_, _>>()?;
    Ok(keys)
}

/// The book in this folder of the library, as the window shows it, if the index has one there.
pub fn book_at(data: &Path, folder: &str) -> AppResult<Option<Book>> {
    let mut conn = open(data)?;
    fill_keys(&mut conn)?;
    let view: Option<String> = conn.prepare_cached("SELECT view FROM books WHERE folder_key = ?1 LIMIT 1")?.query_row([names::key(folder)], |r| r.get(0)).optional()?;
    view.map(|json| serde_json::from_str(&json).map_err(|e| AppError::new("internal", e))).transpose()
}

/// True when the index holds this library (its marker's id), read to the end, by this version:
/// what it says of the books can be taken as the folder's without reading it.
pub fn holds(data: &Path, library_id: &str) -> bool {
    !stale(data) && open(data).is_ok_and(|conn| conn.query_row("SELECT value FROM meta WHERE key = 'library'", [], |r| r.get::<_, String>(0)).is_ok_and(|id| id == library_id))
}

/// The files several books hold: for each such file, the books (index ids) that have it.
pub fn shared_files(data: &Path) -> AppResult<Vec<Vec<i64>>> {
    let conn = open(data)?;
    let mut stmt = conn.prepare("SELECT sha256, book FROM files ORDER BY sha256, book")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
    let mut holders: std::collections::BTreeMap<String, Vec<i64>> = std::collections::BTreeMap::new();
    for row in rows {
        let (hash, book) = row?;
        let books = holders.entry(hash).or_default();
        if !books.contains(&book) {
            books.push(book);
        }
    }
    Ok(holders.into_values().filter(|books| books.len() > 1).collect())
}

/// True when the folder has to be read before the index can be trusted: it was never read to the
/// end into this index, or the index was made by an earlier version, which did not keep
/// everything this one does (what searching needs, or anything else `open` marks to be read
/// again). A scan settles it. Asked at each opening and each search, so it reads no table whole:
/// the rows marked are found through indexes that hold them alone.
pub fn stale(data: &Path) -> bool {
    open(data).is_ok_and(|conn| {
        let read = conn.query_row("SELECT 1 FROM meta WHERE key = 'library'", [], |_| Ok(())).is_ok();
        !read || find::stale(&conn) || conn.query_row("SELECT EXISTS (SELECT 1 FROM books WHERE card_mtime < 0)", [], |r| r.get::<_, bool>(0)).unwrap_or(false)
    })
}

/// Whether the index was left by an earlier version, whose first opening by this one makes it
/// ready (`declare`): asked before it is opened as `open` does, of a connection kept idle when
/// there is one (each opening after the first: a connection opened for the question made an
/// opening with nothing to do pass its ceiling of 0.5 ms in the workflow), else of the file read
/// only. False when there is no index, or it cannot be read.
pub fn of_an_earlier_version(data: &Path) -> bool {
    // one question, prepared once for each connection: the index has a version, and it is not
    // this version's (`current`)
    let earlier = |conn: &Connection| {
        conn.prepare_cached(
            "SELECT EXISTS (SELECT 1 FROM meta WHERE key = 'version')
                AND NOT ((SELECT value FROM meta WHERE key = 'version') IN (?1, ?3) AND (SELECT value FROM meta WHERE key = 'search') IS ?2)",
        )
        .and_then(|mut stmt| stmt.query_row([INDEX_VERSION, find::SEARCH_VERSION, PERSON_VERSION], |r| r.get::<_, bool>(0)))
        .unwrap_or(false)
    };
    let kept = kept().get(data).cloned();
    if let Some(kept) = kept {
        let idle = kept.idle.lock().unwrap_or_else(PoisonError::into_inner).pop();
        if let Some(conn) = idle {
            // (given back to the idle ones when the question is answered)
            let changes = conn.total_changes();
            let taken = Taken { conn: Some(conn), kept, changes };
            return earlier(&taken);
        }
    }
    let path = index_path(data);
    path.is_file() && Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX).is_ok_and(|conn| earlier(&conn))
}

/// The library's books, from the index. An index found damaged on the way is set aside, and the
/// error says so ("indexRemade"): the folder is to be read again.
pub fn load(data: &Path) -> AppResult<Vec<Book>> {
    read_books(data).map_err(|error| if error.code == "database" { when_damaged(data, error) } else { error })
}

/// How many books the index holds: what the library's opening tells the window, which asks the
/// books themselves of the index as it shows them (`find::ask`, `find::lines`). An index found
/// damaged on the way is set aside, as by `load`.
pub fn count(data: &Path) -> AppResult<usize> {
    let counted = || -> AppResult<usize> { Ok(open(data)?.query_row("SELECT count(*) FROM books", [], |r| r.get::<_, i64>(0))? as usize) };
    counted().map_err(|error| if error.code == "database" { when_damaged(data, error) } else { error })
}

/// Some books of the index, by their numbers, in the order asked (a number it does not hold is
/// left out): what a command needs of the books it is given, without reading the library.
pub fn books(data: &Path, ids: &[i64]) -> AppResult<Vec<Book>> {
    Ok(super::find::lines(data, None, ids)?.into_iter().map(|line| line.book).collect())
}

/// Every book of the index with only its number, uuid, title, authors and formats (the rest left
/// empty): what a look through the whole library for a title (the series found online) or for
/// what a reader can take (`convert_plans`) needs, read without the rest of each book.
pub fn slim(data: &Path) -> AppResult<Vec<Book>> {
    let read = || -> AppResult<Vec<Book>> {
        let conn = open(data)?;
        let mut stmt = conn.prepare("SELECT id, uuid, json_extract(view, '$.title'), json_extract(view, '$.authors'), json_extract(view, '$.formats') FROM books ORDER BY id")?;
        let list = |text: Option<String>| -> Vec<String> { text.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default() };
        let rows = stmt.query_map([], |r| {
            Ok(Book {
                id: r.get(0)?,
                uuid: Some(r.get::<_, String>(1)?),
                title: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                authors: list(r.get(3)?),
                formats: list(r.get(4)?),
                ..Book::default()
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    };
    read().map_err(|error| if error.code == "database" { when_damaged(data, error) } else { error })
}

/// Every book of the index with only what the release watch compares (`releases::WatchedBook`):
/// read without the rest of each book, which a large library would hold in memory for nothing.
pub fn watched(data: &Path) -> AppResult<Vec<crate::releases::WatchedBook>> {
    let read = || -> AppResult<Vec<crate::releases::WatchedBook>> {
        let conn = open(data)?;
        let mut stmt = conn.prepare(
            "SELECT id, json_extract(view, '$.title'), json_extract(view, '$.authors'), json_extract(view, '$.series'), json_extract(view, '$.seriesIndex'), \
             json_extract(view, '$.customSeries[0].value'), json_extract(view, '$.customSeries[0].index'), json_extract(view, '$.languages[0]'), json_extract(view, '$.pubdate') \
             FROM books ORDER BY id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(crate::releases::WatchedBook {
                id: r.get(0)?,
                title: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                authors: r.get::<_, Option<String>>(2)?.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default(),
                series: r.get(3)?,
                series_index: r.get(4)?,
                cycle: r.get(5)?,
                cycle_index: r.get(6)?,
                language: r.get(7)?,
                year: crate::releases::year_of(r.get::<_, Option<String>>(8)?.as_deref()),
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    };
    read().map_err(|error| if error.code == "database" { when_damaged(data, error) } else { error })
}

fn read_books(data: &Path) -> AppResult<Vec<Book>> {
    let conn = open(data)?;
    let mut stmt = conn.prepare("SELECT view FROM books ORDER BY id")?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
    let mut books = Vec::new();
    for row in rows {
        books.push(serde_json::from_str::<Book>(&row?).map_err(|e| AppError::new("internal", e))?);
    }
    Ok(books)
}

/// Each book's summary as plain text (books without one left out), for the search of "To
/// organize". A summary the index does not hold yet (an index made before it kept them) is read
/// from the book's card once, then kept.
pub fn about_texts(library: &Path, data: &Path) -> AppResult<HashMap<i64, String>> {
    let mut conn = open(data)?;
    let mut known: HashMap<i64, String> = HashMap::new();
    let mut missing: Vec<(i64, String)> = Vec::new();
    {
        let mut stmt = conn.prepare("SELECT id, folder, about FROM books")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?)))?;
        for row in rows {
            match row? {
                (id, _, Some(text)) => {
                    known.insert(id, text);
                }
                (id, folder, None) => missing.push((id, folder)),
            }
        }
    }
    if !missing.is_empty() && library.is_dir() {
        let read: Vec<(i64, String)> = missing.par_iter().filter_map(|(id, folder)| Card::read(&library.join(folder)).ok().map(|card| (*id, about(&card)))).collect();
        let tx = conn.transaction()?;
        for (id, text) in &read {
            tx.execute("UPDATE books SET about = ?2 WHERE id = ?1", params![id, text])?;
        }
        tx.commit()?;
        known.extend(read);
    }
    known.retain(|_, text| !text.is_empty());
    Ok(known)
}

/// Where a book is: (index id, folder relative to the library).
#[derive(Clone, Debug, PartialEq)]
pub struct Location {
    pub id: i64,
    pub folder: String,
}

/// The book copied from this calibre book, if it is in the library.
pub fn by_calibre_id(data: &Path, calibre_id: i64) -> AppResult<Option<Location>> {
    let conn = open(data)?;
    let found = conn.query_row("SELECT id, folder FROM books WHERE calibre_id = ?1 ORDER BY id LIMIT 1", [calibre_id], |r| Ok(Location { id: r.get(0)?, folder: r.get(1)? }));
    match found {
        Ok(location) => Ok(Some(location)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Where the book whose card has this id is: the one way to find a book again that holds
/// whatever becomes of the index.
pub fn by_card_id(data: &Path, card_id: &str) -> AppResult<Option<Location>> {
    let conn = open(data)?;
    match conn.query_row("SELECT id, folder FROM books WHERE uuid = ?1", [card_id], |r| Ok(Location { id: r.get(0)?, folder: r.get(1)? })) {
        Ok(location) => Ok(Some(location)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Where the book with this card id is, for who is about to put one of that id in the library and
/// holds its lock. The index is enough when it has none; when it names a folder that went, the cards
/// are read: `names::rename_all` tells the index of the new names once many folders have theirs.
pub(crate) fn still_there(library: &Path, data: &Path, card_id: &str) -> AppResult<Option<String>> {
    let Some(place) = by_card_id(data, card_id)? else { return Ok(None) };
    if library.join(&place.folder).join(CARD_FILE).try_exists().unwrap_or(true) {
        return Ok(Some(place.folder));
    }
    let (mut books, unread) = books_on_disk(library)?;
    match (books.remove(card_id), unread) {
        (Some(folder), _) => Ok(Some(folder)),
        (None, Some(unread)) => Err(AppError::new("badCard", unread)),
        (None, None) => Ok(None),
    }
}

/// The id in the card of this folder; None when the card is damaged, or holds none.
pub(crate) fn card_id_in(dir: &Path) -> std::io::Result<Option<String>> {
    let bytes = fs::read(dir.join(CARD_FILE))?;
    Ok(serde_json::from_slice::<serde_json::Value>(&bytes).ok().and_then(|card| Some(card.get("id")?.as_str()?.to_string())))
}

/// The folder of each book of a library, by its card, every card read; and something that could not
/// be read, if there is. A folder that went while they were read has another name by then: they are
/// read again.
pub(crate) fn books_on_disk(library: &Path) -> AppResult<(HashMap<String, String>, Option<String>)> {
    let folders = |dir: &Path| -> std::io::Result<Vec<String>> {
        let mut names = Vec::new();
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.starts_with('.') && entry.file_type()?.is_dir() {
                names.push(name);
            }
        }
        Ok(names)
    };
    let mut tries = 0;
    loop {
        tries += 1;
        let (mut books, mut unread, mut gone) = (HashMap::new(), None, None);
        for author in folders(library)? {
            let titles = match folders(&library.join(&author)) {
                Ok(titles) => titles,
                Err(error) => {
                    if error.kind() == std::io::ErrorKind::NotFound { &mut gone } else { &mut unread }.get_or_insert(author);
                    continue;
                }
            };
            for title in titles {
                let folder = format!("{author}/{title}");
                match card_id_in(&library.join(&folder)) {
                    Ok(Some(id)) => {
                        books.entry(id).or_insert(folder);
                    }
                    // (a card damaged for good is no reason to wait: the book comes, in a folder of its own)
                    Ok(None) => {}
                    Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                        unread.get_or_insert(folder);
                    }
                    // (a folder with no card is what an adding cut leaves)
                    Err(_) if library.join(&folder).exists() => {}
                    Err(_) => {
                        gone.get_or_insert(folder);
                    }
                }
            }
        }
        if gone.is_none() || tries == 3 {
            return Ok((books, unread.or(gone)));
        }
    }
}

/// The id in the card of the book with this index id.
pub fn card_id_of(data: &Path, id: i64) -> AppResult<Option<String>> {
    let conn = open(data)?;
    match conn.query_row("SELECT uuid FROM books WHERE id = ?1", [id], |r| r.get(0)) {
        Ok(card_id) => Ok(Some(card_id)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Where the book with this index id is.
pub fn by_id(data: &Path, id: i64) -> AppResult<Option<Location>> {
    let conn = open(data)?;
    match conn.query_row("SELECT id, folder FROM books WHERE id = ?1", [id], |r| Ok(Location { id: r.get(0)?, folder: r.get(1)? })) {
        Ok(location) => Ok(Some(location)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Where the covers of these books are: index id → (folder relative to the library, card's id,
/// which names the thumbnail). A book without a cover is left out.
pub fn cover_places(data: &Path, ids: &[i64]) -> AppResult<HashMap<i64, (String, String)>> {
    let conn = open(data)?;
    let mut stmt = conn.prepare_cached("SELECT folder, uuid FROM books WHERE id = ?1 AND cover_mtime IS NOT NULL")?;
    let mut out = HashMap::new();
    for &id in ids {
        if let Some(place) = stmt.query_row([id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).optional()? {
            out.insert(id, place);
        }
    }
    Ok(out)
}

/// When each book's card was last written, as the index saw it: index id → time.
pub fn card_times(data: &Path) -> AppResult<HashMap<i64, i64>> {
    let conn = open(data)?;
    let mut stmt = conn.prepare("SELECT id, card_mtime FROM books")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?;
    let mut out = HashMap::new();
    for row in rows {
        let (id, time) = row?;
        out.insert(id, time);
    }
    Ok(out)
}

/// What a book is, for who has to see whether it changed without reading its card.
pub struct Seen {
    pub id: i64,
    /// The card's id.
    pub card: String,
    pub folder: String,
    /// When its card and its cover were last written.
    pub times: (i64, Option<i64>),
    /// In capitals.
    pub formats: Vec<String>,
}

/// Every book, in the order it came; or the one with this card.
pub fn seen(data: &Path, card: Option<&str>) -> AppResult<Vec<Seen>> {
    let conn = open(data)?;
    let mut stmt = conn.prepare("SELECT id, uuid, folder, card_mtime, cover_mtime, json_extract(view, '$.formats') FROM books WHERE ?1 IS NULL OR uuid = ?1 ORDER BY id")?;
    let rows = stmt.query_map([card], |r| {
        let formats = r.get::<_, Option<String>>(5)?.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
        Ok(Seen { id: r.get(0)?, card: r.get(1)?, folder: r.get(2)?, times: (r.get(3)?, r.get(4)?), formats })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Book identity (the card's id) → index id.
pub fn ids_by_uuid(data: &Path) -> AppResult<HashMap<String, i64>> {
    let conn = open(data)?;
    let mut stmt = conn.prepare("SELECT uuid, id FROM books")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Forgets a book that left the library: its row, its files and what the search keeps of it go in
/// one write, or none does. The write is taken at once (`BEGIN IMMEDIATE`): a transaction that
/// reads first and writes after fails, and does not wait, when another write (the watcher's) came
/// between the two, and the book's folder is by then on its way to the bin.
pub fn forget(data: &Path, id: i64) -> AppResult<()> {
    let mut conn = open(data)?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let card_id: Option<String> = tx.query_row("SELECT uuid FROM books WHERE id = ?1", [id], |r| r.get(0)).ok();
    tx.execute("DELETE FROM books WHERE id = ?1", [id])?;
    tx.execute("DELETE FROM files WHERE book = ?1", [id])?;
    find::forget(&tx, id, find::Counts::Now)?;
    tx.commit()?;
    if let Some(card_id) = card_id {
        library::remove_thumb(&thumb_path(data, &card_id));
    }
    Ok(())
}

/// Marks the books about to change folders (`names::rename_all`) as cards to be read again, and
/// gives back when each card was last written, for `moved`. Should Armarius be stopped before
/// `moved`, the next opening finds rows marked (`stale`) and reads the folder, which finds each
/// book where it is by its card's id: a folder renamed is never lost to the index.
pub(crate) fn moving(data: &Path, ids: &[i64]) -> AppResult<Vec<(i64, i64)>> {
    let mut conn = open(data)?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let mut times = Vec::with_capacity(ids.len());
    {
        let mut read = tx.prepare_cached("SELECT card_mtime FROM books WHERE id = ?1")?;
        let mut mark = tx.prepare_cached("UPDATE books SET card_mtime = -1 WHERE id = ?1")?;
        for id in ids {
            if let Some(time) = read.query_row([id], |r| r.get::<_, i64>(0)).optional()? {
                // (a row marked already, by a renaming cut before, stays marked: `moved` will not unmark it)
                times.push((*id, time));
                mark.execute([id])?;
            }
        }
    }
    tx.commit()?;
    Ok(times)
}

/// The books renamed (id → its folder now) in one write, without reading their cards: their
/// folder, its key and the line the window shows; then the marks `moving` set are taken away
/// (`times`, as it gave them back), for the books renamed and for those that were not.
pub(crate) fn moved(data: &Path, moves: &[(i64, String)], times: &[(i64, i64)]) -> AppResult<()> {
    let mut conn = open(data)?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    {
        let mut view = tx.prepare_cached("SELECT view FROM books WHERE id = ?1")?;
        let mut write = tx.prepare_cached("UPDATE books SET folder = ?2, folder_key = ?3, view = ?4 WHERE id = ?1")?;
        for (id, folder) in moves {
            let Some(json) = view.query_row([id], |r| r.get::<_, String>(0)).optional()? else { continue };
            let mut line: serde_json::Value = serde_json::from_str(&json).map_err(|e| AppError::new("internal", e))?;
            line["path"] = serde_json::Value::String(folder.clone());
            write.execute(params![id, folder, names::key(folder), line.to_string()])?;
        }
        let mut unmark = tx.prepare_cached("UPDATE books SET card_mtime = ?2 WHERE id = ?1 AND card_mtime = -1")?;
        for (id, time) in times {
            unmark.execute(params![id, time])?;
        }
    }
    tx.commit()?;
    Ok(())
}

/// Updates one book's row after its card (or folder, or cover) was changed here.
pub fn refresh(library: &Path, data: &Path, id: i64, folder: &str) -> AppResult<Book> {
    let dir = library.join(folder);
    let card = Card::read(&dir)?;
    let (card_mtime, card_size) = stat(&dir.join(CARD_FILE)).ok_or_else(|| AppError::new("badCard", dir.display()))?;
    let cover_mtime = stat(&dir.join(COVER_FILE)).map(|(m, _)| m);
    let mut conn = open(data)?;
    // (one write to the disk for the book's row, its files and what the search keeps of it)
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let card = Whose::of(&tx, library)?.said(&tx, id, &card)?;
    let book = view(id, folder, &card, cover_mtime.is_some());
    let json = serde_json::to_string(&book).map_err(|e| AppError::new("internal", e))?;
    let updated = tx.execute(
        "UPDATE books SET folder = ?2, card_mtime = ?3, card_size = ?4, cover_mtime = ?5, view = ?6, about = ?7, folder_key = ?8 WHERE id = ?1",
        params![id, folder, card_mtime, card_size as i64, cover_mtime, json, about(&card), names::key(folder)],
    )?;
    // a book the index no longer has (forgotten meanwhile): nothing is written for it, the search
    // would otherwise keep words of a book that is not there
    if updated == 0 {
        return Err(AppError::new("bookNotInLibrary", format!("{id}: {folder}")));
    }
    write_files(&tx, id, &card)?;
    find::write(&tx, id, &card, &book, find::Counts::Now)?;
    tx.commit()?;
    books_changed(data);
    let thumb = thumb_path(data, &card.id);
    match cover_mtime {
        Some(mtime) if !thumb_is_current(data, &card.id, mtime) => {
            fs::create_dir_all(library::thumbs_dir(data))?;
            library::remove_sharp(&thumb);
            let _ = library::make_thumb(&dir.join(COVER_FILE), &thumb);
        }
        None => {
            library::remove_thumb(&thumb);
        }
        _ => {}
    }
    Ok(book)
}

/// What a reading of some places of the library changed in the index (see `read_places`).
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Changed {
    /// Books that came, or whose card, cover or folder changed: as the window shows them.
    pub books: Vec<Book>,
    /// Numbers of the books that left the library.
    pub gone: Vec<i64>,
    /// The whole folder was read (the index was of another library, or the places were too
    /// many to tell): the window asks for the whole library again.
    pub whole: bool,
    /// How many books had two versions put together without asking (`together.rs`), and how many
    /// copies "My library" shows that it did not before: looked at, and left for the user.
    #[serde(skip_serializing_if = "is_none")]
    pub merged: usize,
    #[serde(skip_serializing_if = "is_none")]
    pub left: usize,
    /// Book folders whose card was there and could not be read (still being written, say), to
    /// be looked at again; nothing of them was changed.
    #[serde(skip)]
    pub unread: Vec<String>,
}

impl Changed {
    /// Nothing changed that the window shows.
    pub fn is_empty(&self) -> bool {
        self.books.is_empty() && self.gone.is_empty() && !self.whole && self.merged == 0 && self.left == 0
    }
}

fn is_none(count: &usize) -> bool {
    *count == 0
}

/// Brings the index in line with some places of the folder only: book folders (`Author/Title`)
/// and authors' folders (every book in it, and every book the index had there). A book whose
/// card, cover and folder are as the index has them is not read: what Armarius wrote itself is in
/// the index already, and costs a look at two files. A book keeps its number wherever its folder
/// goes (it is known by its card's id); a folder that holds a second copy of a book already
/// elsewhere is left out, as `scan` leaves it. The index of another library, or of none yet, is
/// made again by `scan`.
pub fn read_places(library: &Path, data: &Path, books: &[String], authors: &[String]) -> AppResult<Changed> {
    read_places_in(library, data, books, authors, Thumbs::Now)
}

/// `read_places` for book folders only, leaving the thumbnails of their covers to be made apart:
/// a folder being taken in reads each card into the index as it is written (`adopt`), and the
/// thumbnails would hold the next cards back.
pub fn read_places_leaving_thumbs(library: &Path, data: &Path, books: &[String]) -> AppResult<Changed> {
    read_places_in(library, data, books, &[], Thumbs::Later)
}

fn read_places_in(library: &Path, data: &Path, books: &[String], authors: &[String], thumbs_when: Thumbs) -> AppResult<Changed> {
    let lock = scan_lock(data);
    let alone = lock.lock().unwrap_or_else(PoisonError::into_inner);
    let marker = read_marker(library).ok_or_else(|| AppError::new("notALibrary", library.display()))?;
    let mut conn = open(data)?;
    let known: Option<String> = conn.query_row("SELECT value FROM meta WHERE key = 'library'", [], |r| r.get(0)).ok();
    if known.as_deref() != Some(marker.id.as_str()) {
        drop((conn, alone));
        scan(library, data, |_, _| {})?;
        return Ok(Changed { whole: true, ..Default::default() });
    }
    fill_keys(&mut conn)?;

    // The index's rows in those places, by folder (as `names::key` has it): those under each
    // author, and those of the books named. Nothing else of the index is read.
    let mut rows: HashMap<String, (Row, String)> = HashMap::new();
    {
        let row =
            |r: &rusqlite::Row| -> rusqlite::Result<(String, Row)> { Ok((r.get(2)?, Row { id: r.get(0)?, uuid: r.get(1)?, card_mtime: r.get(3)?, card_size: r.get(4)?, cover_mtime: r.get(5)? })) };
        let mut under = conn.prepare_cached("SELECT id, uuid, folder, card_mtime, card_size, cover_mtime FROM books WHERE folder_key >= ?1 AND folder_key < ?2")?;
        for author in authors {
            let (from, to) = key_range(author);
            for found in under.query_map([from, to], row)? {
                let (folder, row) = found?;
                rows.insert(names::key(&folder), (row, folder));
            }
        }
        let mut at = conn.prepare_cached("SELECT id, uuid, folder, card_mtime, card_size, cover_mtime FROM books WHERE folder_key = ?1")?;
        for folder in books {
            for found in at.query_map([names::key(folder)], row)? {
                let (folder, row) = found?;
                rows.insert(names::key(&folder), (row, folder));
            }
        }
    }

    // The folders to look at, by key: those the index had under each author, then those there
    // now (whose name, as written on the disk, wins), then the books named.
    let mut places: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
    for author in authors {
        let under = names::key(&format!("{author}/"));
        for (key, (_, folder)) in &rows {
            if key.starts_with(&under) {
                places.insert(key.clone(), folder.clone());
            }
        }
        for entry in fs::read_dir(library.join(author)).into_iter().flatten().flatten() {
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                let folder = format!("{author}/{}", entry.file_name().to_string_lossy());
                places.insert(names::key(&folder), folder);
            }
        }
    }
    for folder in books {
        places.insert(names::key(folder), folder.clone());
    }

    let mut changed = Changed::default();
    // cards changed or new, with what was found of their folder
    let mut todo: Vec<(Found, Card)> = Vec::new();
    // keys of the rows whose folder no longer holds a card
    let mut emptied: Vec<&str> = Vec::new();
    for (key, folder) in &places {
        let dir = library.join(folder);
        let Some(card_stat) = stat(&dir.join(CARD_FILE)) else {
            if rows.contains_key(key) {
                emptied.push(key);
            }
            continue;
        };
        let cover = stat(&dir.join(COVER_FILE)).map(|(m, _)| m);
        let same = rows.get(key).is_some_and(|(r, written)| r.card_mtime == card_stat.0 && r.card_size == card_stat.1 as i64 && r.cover_mtime == cover && written == folder);
        if same {
            continue;
        }
        match Card::read(&dir) {
            Ok(card) => todo.push((Found { folder: folder.clone(), card_mtime: card_stat.0, card_size: card_stat.1 as i64, cover_mtime: cover }, card)),
            Err(_) => changed.unread.push(folder.clone()),
        }
    }
    let arriving: HashSet<String> = todo.iter().map(|(_, card)| card.id.clone()).collect();
    // what each folder read holds now: (its key, its card's id)
    let holding: Vec<(String, String)> = todo.iter().map(|(found, card)| (names::key(&found.folder), card.id.clone())).collect();

    // Each card's number, and what the index knew of it, decided before anything is written: the
    // only card read here is in the folder where the index had the book, and it is read now, not
    // inside the write.
    let mut by_uuid = conn.prepare_cached("SELECT id, folder, cover_mtime FROM books WHERE uuid = ?1")?;
    let mut is_used = conn.prepare_cached("SELECT EXISTS (SELECT 1 FROM books WHERE id = ?1)")?;
    let mut next_id: i64 = conn.query_row("SELECT coalesce(max(id), 0) + 1 FROM books", [], |r| r.get(0))?;
    let mut given: HashSet<i64> = HashSet::new();
    let mut placed: HashSet<String> = HashSet::new();
    let mut writes: Vec<(i64, Found, Card, bool)> = Vec::new();
    let mut copies: Vec<Copied> = Vec::new();
    for (found, card) in todo {
        if !placed.insert(card.id.clone()) {
            copies.push(Copied { folder: found.folder, id: card.id });
            continue;
        }
        let was: Option<(i64, String, Option<i64>)> = by_uuid.query_row([&card.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?;
        let (id, new_cover) = match was {
            Some((id, was, old_cover)) => {
                // In another folder at the last reading: that folder may still hold it (a copy
                // made by hand), and then this one is the second copy.
                if names::key(&was) != names::key(&found.folder) && Card::read(&library.join(&was)).is_ok_and(|there| there.id == card.id) {
                    copies.push(Copied { folder: found.folder, id: card.id });
                    continue;
                }
                (id, old_cover != found.cover_mtime)
            }
            None => {
                let calibre = match card.calibre_id().filter(|id| *id > 0 && !given.contains(id)) {
                    Some(id) if !is_used.query_row([id], |r| r.get::<_, bool>(0))? => Some(id),
                    _ => None,
                };
                let id = calibre.unwrap_or_else(|| {
                    while given.contains(&next_id) {
                        next_id += 1;
                    }
                    next_id
                });
                (id, true)
            }
        };
        given.insert(id);
        writes.push((id, found, card, new_cover));
    }
    drop((by_uuid, is_used));

    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    // Books that left: their folder is empty of a card, or holds another book now, and they did
    // not come to one of the places read (a folder renamed, an author's name changed).
    let mut gone: Vec<(i64, String)> = Vec::new();
    let replaced = holding.iter().filter_map(|(key, card_id)| rows.get(key).filter(|(r, _)| r.uuid != *card_id).map(|(r, _)| r));
    for row in emptied.iter().filter_map(|key| rows.get(*key).map(|(r, _)| r)).chain(replaced) {
        if arriving.contains(&row.uuid) || gone.iter().any(|(id, _)| *id == row.id) {
            continue;
        }
        tx.execute("DELETE FROM books WHERE id = ?1", [row.id])?;
        tx.execute("DELETE FROM files WHERE book = ?1", [row.id])?;
        find::forget(&tx, row.id, find::Counts::Now)?;
        gone.push((row.id, row.uuid.clone()));
    }

    let whose = Whose::of(&tx, library)?;
    let mut covers: Vec<(String, String, Option<i64>, bool)> = Vec::new();
    for (id, Found { folder, card_mtime, card_size, cover_mtime }, card, new_cover) in writes {
        let card = whose.said(&tx, id, &card)?;
        let book = view(id, &folder, &card, cover_mtime.is_some());
        let json = serde_json::to_string(&book).map_err(|e| AppError::new("internal", e))?;
        tx.execute(
            "INSERT INTO books (id, uuid, calibre_id, folder, card_mtime, card_size, cover_mtime, view, about, folder_key) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(id) DO UPDATE SET uuid = ?2, calibre_id = ?3, folder = ?4, card_mtime = ?5, card_size = ?6, cover_mtime = ?7, view = ?8, about = ?9, folder_key = ?10",
            params![id, card.id, card.calibre_id(), folder, card_mtime, card_size, cover_mtime, json, about(&card), names::key(&folder)],
        )?;
        write_files(&tx, id, &card)?;
        find::write(&tx, id, &card, &book, find::Counts::Now)?;
        covers.push((card.id.clone(), folder, cover_mtime, new_cover));
        changed.books.push(book);
    }
    // a second copy is named with those of the last reading of the whole folder
    if !copies.is_empty() {
        let kept: Option<String> = tx.query_row("SELECT value FROM meta WHERE key = 'found'", [], |r| r.get(0)).optional()?;
        let mut strays: Strays = kept.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
        strays.copies.retain(|known| !copies.iter().any(|copy| names::key(&copy.folder) == names::key(&known.folder)));
        strays.copies.append(&mut copies);
        tx.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('found', ?1)", [serde_json::to_string(&strays).map_err(|e| AppError::new("internal", e))?])?;
    }
    tx.commit()?;
    drop(alone);
    if !changed.books.is_empty() || !gone.is_empty() {
        books_changed(data);
    }

    for (_, card_id) in &gone {
        library::remove_thumb(&thumb_path(data, card_id));
    }
    changed.gone = gone.into_iter().map(|(id, _)| id).collect();
    if thumbs_when == Thumbs::Later {
        return Ok(changed);
    }
    for (card_id, folder, cover_mtime, new_cover) in covers {
        let thumb = thumb_path(data, &card_id);
        match cover_mtime {
            Some(mtime) if new_cover || !thumb_is_current(data, &card_id, mtime) => {
                fs::create_dir_all(library::thumbs_dir(data))?;
                library::remove_sharp(&thumb);
                let _ = library::make_thumb(&library.join(folder).join(COVER_FILE), &thumb);
            }
            None => {
                library::remove_thumb(&thumb);
            }
            _ => {}
        }
    }
    Ok(changed)
}

/// Brings the index in line with the library's fields of one's own (`fields.rs`): the words of a
/// field removed leave the search, those of one that came or came back enter it, each book that
/// has a value there being read again. Nothing is read when no such field changed, nor when the
/// index is of another library: the reading of this one says it.
pub fn fields_changed(library: &Path, data: &Path) -> AppResult<()> {
    static TURN: Mutex<()> = Mutex::new(());
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut conn = open(data)?;
    let known: Option<String> = conn.query_row("SELECT value FROM meta WHERE key = 'library'", [], |r| r.get(0)).optional()?;
    if known.is_none() || known != read_marker(library).map(|marker| marker.id) {
        return Ok(());
    }
    follow_fields(library, &mut conn)
}

/// `fields_changed`, on an index known to be this library's. A file that cannot be read now
/// (being written, damaged) leaves what the index knew.
fn follow_fields(library: &Path, conn: &mut Connection) -> AppResult<()> {
    let Ok(fields) = super::fields::list(library) else { return Ok(()) };
    if find::fields_known(conn, &fields) {
        return Ok(());
    }
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    find::fields_are(&tx, &fields)?;
    tx.commit()?;
    find::say_again(library, conn)
}

// ---------------------------------------------------------------- Whose marks are shown

/// The marks of a book as the lists show them: what `view` makes of a card's.
#[derive(Clone, Debug, Default, PartialEq)]
struct Shown {
    read: Option<String>,
    rating: Option<i64>,
    days: Vec<String>,
}

impl Shown {
    fn of(card: &Card) -> Shown {
        Shown { read: marks::state(card).map(str::to_string), rating: stars(card), days: marks::days(card) }
    }

    /// The days as one text, which no day holds a space in.
    fn joined(&self) -> String {
        self.days.join(" ")
    }

    fn apart(days: Option<String>) -> Vec<String> {
        marks::days_of(days.unwrap_or_default().split_whitespace().map(str::to_string))
    }
}

/// Whose marks the index shows: None for the library's first person, whose are on the cards.
fn whose(conn: &Connection) -> AppResult<Option<String>> {
    let mut stmt = conn.prepare_cached("SELECT p.value FROM meta v CROSS JOIN meta p WHERE v.key = 'version' AND v.value = ?1 AND p.key = 'person'")?;
    Ok(stmt.query_row([PERSON_VERSION], |r| r.get(0)).optional()?)
}

/// Whose marks the index shows; None is the library's first person.
pub fn shown(data: &Path) -> AppResult<Option<String>> {
    whose(&*open(data)?)
}

/// Says whose marks the index shows from now on.
fn shows(conn: &Connection, person: Option<&str>) -> AppResult<()> {
    let mut put = conn.prepare_cached("INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)")?;
    match person {
        Some(person) => {
            put.execute(["person", person])?;
            put.execute(["version", PERSON_VERSION])?;
        }
        None => {
            conn.execute("DELETE FROM meta WHERE key = 'person'", [])?;
            put.execute(["version", INDEX_VERSION])?;
        }
    }
    Ok(())
}

/// What says that some rows were written while the marks shown could not be read (`Whose::Unread`),
/// until they are shown again (`show`).
const UNREAD: &str = "person-unread";

fn is_unread(conn: &Connection) -> AppResult<bool> {
    let mut stmt = conn.prepare_cached("SELECT 1 FROM meta WHERE key = ?1")?;
    Ok(stmt.exists([UNREAD])?)
}

/// Whose marks the index shows, and whether some of its rows may not say them as they are.
pub(super) fn shown_how(data: &Path) -> AppResult<(Option<String>, bool)> {
    let mut conn = open(data)?;
    let tx = conn.transaction()?;
    Ok((whose(&tx)?, is_unread(&tx)?))
}

/// The marks a book's row has now, as a card would say them; none for a book not there.
fn row_marks(conn: &Connection, id: i64) -> AppResult<Card> {
    let mut stmt = conn.prepare_cached("SELECT read, rating, (SELECT group_concat(day, ' ') FROM finished_days d WHERE d.book = f.book) FROM facts f WHERE book = ?1")?;
    let row = stmt.query_row([id], |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, Option<i64>>(1)?, r.get::<_, Option<String>>(2)?))).optional()?;
    let Some((read, rating, days)) = row else { return Ok(Card::default()) };
    let aside = (read.as_deref() == Some("aside")).then(|| super::card::iso(0));
    let reading = read.filter(|_| aside.is_none()).map(|status| super::card::Reading { status, ..Default::default() });
    Ok(Card { reading, aside, rating: rating.map(|halves| halves as f64 / 2.0), finished: Shown::apart(days), ..Default::default() })
}

/// The stars, in halves, the lists show of a book, when they are perhaps not what their person said
/// (`UNREAD`); None when they are.
pub(super) fn stars_unsure(data: &Path, id: i64) -> AppResult<Option<Option<i64>>> {
    let conn = open(data)?;
    if !is_unread(&conn)? {
        return Ok(None);
    }
    Ok(Some(halves(row_marks(&conn, id)?.rating)))
}

/// Stars in halves, as the lists have them.
pub(super) fn halves(rating: Option<f64>) -> Option<i64> {
    stars(&Card { rating, ..Default::default() })
}

/// The marks the lists show of the book of this card, for who cannot read them where they are kept.
pub(super) fn marks_shown(data: &Path, uuid: &str) -> AppResult<Card> {
    let conn = open(data)?;
    let id: Option<i64> = conn.query_row("SELECT id FROM books WHERE uuid = ?1", [uuid], |r| r.get(0)).optional()?;
    id.map_or_else(|| Ok(Card::default()), |id| row_marks(&conn, id))
}

/// Whose marks the books being written are shown with.
enum Whose {
    /// The library's first person's: the cards' own.
    Cards,
    Theirs(Arc<people::Marks>),
    /// Another's, whose file cannot be read now.
    Unread,
}

impl Whose {
    fn of(conn: &Connection, library: &Path) -> AppResult<Whose> {
        let Some(person) = whose(conn)? else { return Ok(Whose::Cards) };
        // (a file that cannot be read now does not stop the library being shown: a book keeps the
        // marks its row had, and the index says that they are to be looked at again)
        Ok(match people::marks_of(library, &person) {
            Ok(marks) => Whose::Theirs(marks),
            Err(_) => {
                conn.execute("INSERT OR REPLACE INTO meta (key, value) VALUES (?1, '1')", [UNREAD])?;
                Whose::Unread
            }
        })
    }

    /// The card as the lists show it. When the marks shown are not its own, those are kept beside
    /// (`card_marks`), for the day its reader is back.
    fn said<'a>(&self, conn: &Connection, id: i64, card: &'a Card) -> AppResult<Cow<'a, Card>> {
        let said = match self {
            Whose::Cards => return Ok(Cow::Borrowed(card)),
            Whose::Theirs(marks) => marks.card(&card.id),
            Whose::Unread => row_marks(conn, id)?,
        };
        let own = Shown::of(card);
        conn.prepare_cached("INSERT OR REPLACE INTO card_marks (book, read, rating, days) VALUES (?1, ?2, ?3, ?4)")?.execute(params![id, own.read, own.rating, own.joined()])?;
        Ok(Cow::Owned(people::put_on(card.clone(), said)))
    }
}

/// The marks the cards have, while another person's are shown: the library's first person's.
fn own_marks(conn: &Connection) -> AppResult<HashMap<i64, Shown>> {
    let mut stmt = conn.prepare("SELECT book, read, rating, days FROM card_marks")?;
    let rows = stmt.query_map([], |r| Ok((r.get(0)?, Shown { read: r.get(1)?, rating: r.get(2)?, days: Shown::apart(r.get(3)?) })))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Shows the marks of this person (None: the library's first) in the place of those the index
/// shows, and what their file says now where it said something else. Only the books whose marks
/// differ are written: their numbers. The rest of the index (words, order, series) is everyone's.
pub(super) fn show(library: &Path, data: &Path, person: Option<&str>) -> AppResult<Vec<i64>> {
    let mut conn = open(data)?;
    // (taken at once: a mark written meanwhile is either in the file read here, or puts itself in
    // the index after)
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let changed = show_in(&tx, library, person)?;
    tx.commit()?;
    if !changed.is_empty() {
        books_changed(data);
    }
    Ok(changed)
}

/// Asks the index something as it would show the library to this person, whoever is at the window:
/// their marks are put in it, and taken out again unwritten. For another than the library's first
/// person their file is read, though the index should show them already: who asks takes books away
/// by the answer, and a row may say less than the file (`Whose::Unread`).
pub(super) fn as_shown_to<T>(library: &Path, data: &Path, person: Option<&str>, ask: impl FnOnce(&Connection) -> AppResult<T>) -> AppResult<T> {
    let mut conn = open(data)?;
    {
        // (one reading of the index for the two questions: a person may be chosen meanwhile)
        let tx = conn.transaction()?;
        if person.is_none() && whose(&tx)?.is_none() {
            return ask(&tx);
        }
    }
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    show_in(&tx, library, person)?;
    // (never committed: let go of, the transaction leaves the index as it was)
    ask(&tx)
}

/// `show`, in a write under way.
fn show_in(tx: &Connection, library: &Path, person: Option<&str>) -> AppResult<Vec<i64>> {
    let was = whose(tx)?;
    if person.is_none() && was.is_none() {
        return Ok(Vec::new());
    }
    let theirs = person.map(|person| people::marks_of(library, person)).transpose()?;
    if was.is_none() {
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS card_marks (book INTEGER PRIMARY KEY, read TEXT, rating INTEGER, days TEXT NOT NULL);
             DELETE FROM card_marks;
             INSERT INTO card_marks (book, read, rating, days)
                 SELECT book, read, rating, coalesce((SELECT group_concat(day, ' ') FROM finished_days d WHERE d.book = f.book), '') FROM facts f;",
        )?;
    }
    let own = if theirs.is_none() { own_marks(tx)? } else { HashMap::new() };
    let mut changed: Vec<(i64, Shown)> = Vec::new();
    {
        let mut stmt = tx.prepare(
            "SELECT b.id, b.uuid, f.read, f.rating, (SELECT group_concat(day, ' ') FROM finished_days d WHERE d.book = b.id)
             FROM books b JOIN facts f ON f.book = b.id ORDER BY b.id",
        )?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let id: i64 = row.get(0)?;
            let now = Shown { read: row.get(2)?, rating: row.get(3)?, days: Shown::apart(row.get(4)?) };
            let wanted = match &theirs {
                Some(marks) => Shown::of(&marks.card(&row.get::<_, String>(1)?)),
                None => own.get(&id).cloned().unwrap_or_default(),
            };
            if wanted != now {
                changed.push((id, wanted));
            }
        }
        let mut view = tx.prepare_cached("SELECT view FROM books WHERE id = ?1")?;
        let mut write = tx.prepare_cached("UPDATE books SET view = ?2 WHERE id = ?1")?;
        for (id, marks) in &changed {
            let mut book: Book = serde_json::from_str(&view.query_row([id], |r| r.get::<_, String>(0))?).map_err(|e| AppError::new("internal", e))?;
            (book.read, book.rating, book.finished) = (marks.read.clone(), marks.rating, marks.days.last().cloned());
            write.execute(params![id, serde_json::to_string(&book).map_err(|e| AppError::new("internal", e))?])?;
            find::mark(tx, *id, marks.read.as_deref(), marks.rating, &marks.days)?;
        }
    }
    if !changed.is_empty() {
        find::recount_marks(tx)?;
    }
    if was.as_deref() != person {
        shows(tx, person)?;
    }
    tx.execute("DELETE FROM meta WHERE key = ?1", [UNREAD])?;
    if person.is_none() {
        tx.execute_batch("DELETE FROM card_marks;")?;
    }
    Ok(changed.into_iter().map(|(id, _)| id).collect())
}

/// These books, with the marks of this person in the place of those shown: for an e-reader, which
/// is told of its owner's reading whoever is at the window.
pub fn said_by(library: &Path, data: &Path, whose_marks: &people::Whose, books: &mut [Book]) -> AppResult<()> {
    let put = |book: &mut Book, marks: Shown| (book.read, book.rating, book.finished) = (marks.read, marks.rating, marks.days.last().cloned());
    match whose_marks {
        people::Whose::First => {
            let conn = open(data)?;
            // (one reading of the index for the two questions: a person may be chosen meanwhile)
            let tx = conn.unchecked_transaction()?;
            if whose(&tx)?.is_some() {
                let mut own = own_marks(&tx)?;
                books.iter_mut().for_each(|book| put(book, own.remove(&book.id).unwrap_or_default()));
            }
        }
        people::Whose::Other(person) => {
            let marks = people::marks_of(library, person)?;
            books.iter_mut().for_each(|book| put(book, book.uuid.as_deref().map(|uuid| Shown::of(&marks.card(uuid))).unwrap_or_default()));
        }
        people::Whose::Nobody => books.iter_mut().for_each(|book| put(book, Shown::default())),
    }
    Ok(())
}

/// The books that came from calibre: each one's number, its card's id and calibre's number.
pub fn from_calibre(data: &Path) -> AppResult<Vec<(i64, String, i64)>> {
    let conn = open(data)?;
    let mut stmt = conn.prepare_cached("SELECT id, uuid, calibre_id FROM books WHERE calibre_id IS NOT NULL ORDER BY id")?;
    Ok(stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?)
}

/// The keys of the folders under an author's, as a range of `folder_key`: from `author/` up to
/// (and without) `author0`, `0` being the character after `/`.
fn key_range(author: &str) -> (String, String) {
    let from = names::key(&format!("{author}/"));
    let to = format!("{}0", &from[..from.len() - 1]);
    (from, to)
}

/// Makes the folder keys an index lacks: those of an index made before it kept them, or of rows
/// an earlier Armarius wrote since. Found through the index on the keys, so that it costs nothing
/// when none lacks one.
fn fill_keys(conn: &mut Connection) -> AppResult<()> {
    let lacking: Vec<(i64, String)> = {
        let mut stmt = conn.prepare_cached("SELECT id, folder FROM books WHERE folder_key IS NULL")?;
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?
    };
    if lacking.is_empty() {
        return Ok(());
    }
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    {
        let mut stmt = tx.prepare("UPDATE books SET folder_key = ?2 WHERE id = ?1 AND folder = ?3")?;
        for (id, folder) in &lacking {
            stmt.execute(params![id, names::key(folder), folder])?;
        }
    }
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folder::card::{CARD_FORMAT, CalibreOrigin, Origin};
    use crate::folder::ensure_marker;

    fn book(library: &Path, folder: &str, id: &str, title: &str, calibre: Option<i64>) {
        let dir = library.join(folder);
        fs::create_dir_all(&dir).unwrap();
        Card {
            format: CARD_FORMAT,
            id: id.into(),
            title: title.into(),
            authors: vec!["Ursula K. Le Guin".into()],
            origin: calibre.map(|id| Origin { calibre: Some(CalibreOrigin { id, library: None }) }),
            ..Default::default()
        }
        .write(&dir)
        .unwrap();
    }

    #[test]
    fn it_is_told_that_books_came() {
        static TOLD: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
        report_books(|data| TOLD.lock().unwrap().push(data.to_path_buf()));
        let tmp = std::env::temp_dir().join(format!("armarius-index-told-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data) = (tmp.join("library"), tmp.join("data"));
        ensure_marker(&library, 0).unwrap();
        // (the other tests' readings are told here too)
        let times = || TOLD.lock().unwrap().iter().filter(|told| **told == data).count();
        book(&library, "A/One", "one", "One", None);
        scan(&library, &data, |_, _| {}).unwrap();
        assert_eq!(times(), 1);
        scan(&library, &data, |_, _| {}).unwrap();
        assert_eq!(times(), 1, "nothing changed");
        book(&library, "A/Two", "two", "Two", None);
        read_places(&library, &data, &["A/Two".into()], &[]).unwrap();
        read_places(&library, &data, &["A/Two".into()], &[]).unwrap();
        assert_eq!(times(), 2);
        book(&library, "A/Two", "two", "Another title", None);
        let id = by_card_id(&data, "two").unwrap().unwrap().id;
        refresh(&library, &data, id, "A/Two").unwrap();
        assert_eq!(times(), 3);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_reading_counts_the_folders_listed_and_the_books_written_as_it_goes() {
        // (the update from 0.6.0 tried on 2026-12-11: the listing and the writing of the index
        // said nothing, for 14 s and 105 s at 100,000 books)
        let tmp = std::env::temp_dir().join(format!("armarius-index-steps-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data) = (tmp.join("library"), tmp.join("data"));
        ensure_marker(&library, 0).unwrap();
        // 520 books, four to each of 130 authors' folders: past two counts of the writing, and
        // of the listing
        for n in 0..520 {
            book(&library, &format!("Author {:03}/Book {n:03}", n / 4), &format!("card-{n}"), &format!("Book {n:03}"), None);
        }
        let steps = |thumbs: Thumbs| {
            let told = Mutex::new(Vec::new());
            scan_in_steps(&library, &data, thumbs, |p| told.lock().unwrap().push((p.step, p.done, p.total))).unwrap();
            told.into_inner().unwrap()
        };
        let told = steps(Thumbs::Later);
        // the listing every 64 authors' folders, the writing every 250 books, each from 0 to its end
        for counted in [("folders", 64, 130), ("folders", 128, 130), ("writing", 250, 520), ("writing", 500, 520)] {
            assert!(told.contains(&counted), "{counted:?} in {told:?}");
        }
        for (step, total) in [("folders", 130), ("cards", 520), ("writing", 520)] {
            assert!(told.contains(&(step, 0, total)) && told.contains(&(step, total, total)), "{step} in {told:?}");
        }
        assert_eq!(told.first(), Some(&("opening", 0, 0)));
        assert_eq!(told.last(), Some(&("order", 0, 0)));
        // what telling costs: a few lines for each step, not one for each book
        let of = |step: &str| told.iter().filter(|(s, _, _)| *s == step).count();
        assert_eq!((of("folders"), of("writing")), (130 / LISTED_EVERY + 2, 520 / WRITTEN_EVERY + 2), "{told:?}");
        assert!(told.iter().all(|(_, n, total)| n <= total));

        // read again with nothing changed: nothing written, nothing put in order
        let told = steps(Thumbs::Later);
        assert!(!told.iter().any(|(step, _, _)| matches!(*step, "writing" | "order")), "{told:?}");
        assert_eq!(told.last(), Some(&("cards", 0, 0)));
        // one card changed: one book written, and its counts follow it (nothing made again for all)
        book(&library, "Author 000/Book 000", "card-0", "Book 000, a longer title", None);
        let told = steps(Thumbs::Later);
        assert!(told.ends_with(&[("cards", 1, 1), ("writing", 0, 1), ("writing", 1, 1)]), "{told:?}");
        close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn the_release_watch_reads_of_each_book_what_the_whole_book_says() {
        let tmp = std::env::temp_dir().join(format!("armarius-index-watched-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data) = (tmp.join("library"), tmp.join("data"));
        ensure_marker(&library, 0).unwrap();
        let series = |name: &str, index: Option<f64>| Some(crate::folder::card::SeriesRef { name: name.into(), index });
        let cards = [
            // every field the watch compares
            Card {
                title: "Tales from Jabba's Palace".into(),
                authors: vec!["Kevin J. Anderson".into(), "Someone Else".into()],
                series: series("Star Wars Legends", Some(126.0)),
                cycle: series("Star Wars Tales", Some(2.5)),
                languages: vec!["eng".into(), "fra".into()],
                published: Some("1996-01-01".into()),
                ..Default::default()
            },
            // a series without its number, a cycle without its place, a date that is a year only
            Card {
                title: "Mort".into(),
                authors: vec!["Terry Pratchett".into()],
                series: series("Discworld", None),
                cycle: series("Death", None),
                published: Some("1987".into()),
                ..Default::default()
            },
            // none of them
            Card { title: "Alone".into(), ..Default::default() },
        ];
        for (n, card) in cards.into_iter().enumerate() {
            let dir = library.join(format!("Author/Book {n}"));
            fs::create_dir_all(&dir).unwrap();
            Card { format: CARD_FORMAT, id: format!("card-{n}"), ..card }.write(&dir).unwrap();
        }
        scan(&library, &data, |_, _| {}).unwrap();
        let whole: Vec<crate::releases::WatchedBook> = load(&data).unwrap().iter().map(crate::releases::WatchedBook::from).collect();
        assert_eq!(whole.len(), 3);
        assert_eq!(watched(&data).unwrap(), whole);
        let first = whole.iter().find(|b| b.title.starts_with("Tales")).unwrap();
        assert_eq!((first.series_index, first.cycle.as_deref(), first.cycle_index, first.language.as_deref(), first.year), (Some(126.0), Some("Star Wars Tales"), Some(2.5), Some("eng"), Some(1996)));
        close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_reading_finds_conflict_copies_and_files_a_cut_left() {
        let tmp = std::env::temp_dir().join(format!("armarius-index-strays-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data) = (tmp.join("library"), tmp.join("data"));
        ensure_marker(&library, 0).unwrap();
        book(&library, "Ursula K. Le Guin/The Conflict", "card-1", "The Conflict", None);
        let dir = library.join("Ursula K. Le Guin/The Conflict");
        let leave = |path: &str| {
            let path = library.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"{}").unwrap();
        };
        // what sync tools leave: Dropbox, Syncthing, Nextcloud, OneDrive, Google Drive, iCloud
        for name in [
            "book (Maxime's conflicted copy 2026-12-03).json",
            "book.sync-conflict-20261203-101010-ABCDEFG.json",
            "book (conflicted copy 2026-12-03 101010).json",
            "book-LAPTOP.json",
            "book (1).json",
            "cover 2.jpg",
            "notes (1).json",
            "notes-LAPTOP.json",
            "history/20261123T103000Z-book (conflicted copy).json",
        ] {
            leave(&format!("Ursula K. Le Guin/The Conflict/{name}"));
        }
        leave(".armarius/shelves/abc [Conflict].json");
        leave(".armarius/computers/0123456789abcdef/places (conflicted copy).json");
        leave(".armarius/computers/0123456789abcdef/places.json");
        // (another person's marks: no other person is made of the folder by this test's library)
        leave(".armarius/people/fedcba9876543210/marks.sync-conflict-20261203-101010-ABCDEFG.json");
        leave(".armarius/people/fedcba9876543210/marks.json.1234-5.part");
        // what a cut leaves
        leave("Ursula K. Le Guin/The Conflict/book.json.1234-5.part");
        leave("Ursula K. Le Guin/The Conflict/history/20261123T103000Z-cover.jpg.1234-6.part");
        leave("armarius.json.1234-7.part");
        // an adding cut before the card: the book's folder, with its file whole or half copied,
        // or with nothing yet; a hidden folder beside them is no book's
        leave("Ursula K. Le Guin/The Dispossessed/The Dispossessed - Ursula K. Le Guin.epub.1234-8.part");
        leave("Ursula K. Le Guin/The Lathe of Heaven/The Lathe of Heaven - Ursula K. Le Guin.epub");
        leave("Ursula K. Le Guin/The Lathe of Heaven/cover.jpg.1234-9.part");
        fs::create_dir_all(library.join("Ursula K. Le Guin/Lavinia")).unwrap();
        leave("Ursula K. Le Guin/.hidden/notes.txt");
        // and what is not either: the book's file (its title holds the word), a cover kept in reserve, the history
        for name in ["The Conflict - Ursula K. Le Guin.epub", "cover.jpg", "notes.json", "cover-reserve.jpg", "extras/cover-reserve-2.jpg", "history/20261123T103000Z-book.json"] {
            leave(&format!("Ursula K. Le Guin/The Conflict/{name}"));
        }
        assert!(dir.join("book.json").is_file());

        let report = scan(&library, &data, |_, _| {}).unwrap();
        assert_eq!(report.books, 1);
        let book_folder = |name: &str| format!("Ursula K. Le Guin/The Conflict/{name}");
        let mut conflicts = vec![
            ".armarius/shelves/abc [Conflict].json".to_string(),
            ".armarius/computers/0123456789abcdef/places (conflicted copy).json".to_string(),
            ".armarius/people/fedcba9876543210/marks.sync-conflict-20261203-101010-ABCDEFG.json".to_string(),
            book_folder("notes (1).json"),
            book_folder("notes-LAPTOP.json"),
            book_folder("book (1).json"),
            book_folder("book (Maxime's conflicted copy 2026-12-03).json"),
            book_folder("book (conflicted copy 2026-12-03 101010).json"),
            book_folder("book-LAPTOP.json"),
            book_folder("book.sync-conflict-20261203-101010-ABCDEFG.json"),
            book_folder("cover 2.jpg"),
            book_folder("history/20261123T103000Z-book (conflicted copy).json"),
        ];
        conflicts.sort();
        assert_eq!(report.conflicts, conflicts);
        assert_eq!(
            report.unfinished,
            vec![
                ".armarius/people/fedcba9876543210/marks.json.1234-5.part".to_string(),
                book_folder("book.json.1234-5.part"),
                book_folder("history/20261123T103000Z-cover.jpg.1234-6.part"),
                "armarius.json.1234-7.part".to_string(),
                "Ursula K. Le Guin/The Dispossessed/".to_string(),
                "Ursula K. Le Guin/The Lathe of Heaven/".to_string(),
                "Ursula K. Le Guin/Lavinia/".to_string(),
            ]
            .into_iter()
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>()
        );
        close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn follows_the_folder() {
        let tmp = std::env::temp_dir().join(format!("armarius-index-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data) = (tmp.join("library"), tmp.join("data"));
        assert_eq!(scan(&library, &data, |_, _| {}).unwrap_err().code, "notALibrary");
        ensure_marker(&library, 0).unwrap();
        book(&library, "Ursula K. Le Guin/The Dispossessed", "a", "The Dispossessed", Some(40));
        book(&library, "Ursula K. Le Guin/Rocannon", "b", "Rocannon's World", None);
        fs::create_dir_all(library.join("Ursula K. Le Guin/Notes")).unwrap();

        let first = scan(&library, &data, |_, _| {}).unwrap();
        assert_eq!((first.books, first.added, first.updated, first.removed), (2, 2, 0, 0));
        let books = load(&data).unwrap();
        // a book from calibre keeps its number; another gets the next free one
        assert_eq!(books.iter().map(|b| (b.id, b.title.as_str())).collect::<Vec<_>>(), vec![(40, "The Dispossessed"), (41, "Rocannon's World")]);
        assert_eq!(books[0].sort, "Dispossessed, The");
        assert_eq!(books[0].author_sort, "Guin, Ursula K. Le");
        assert_eq!(by_calibre_id(&data, 40).unwrap().unwrap().folder, "Ursula K. Le Guin/The Dispossessed");
        assert_eq!(by_calibre_id(&data, 41).unwrap(), None);

        // nothing changed: no card is read again
        let again = scan(&library, &data, |_, _| {}).unwrap();
        assert_eq!((again.books, again.added, again.updated, again.removed), (2, 0, 0, 0));

        // another device renamed a folder, removed a book, added one, and left a copy and a broken card
        fs::rename(library.join("Ursula K. Le Guin/The Dispossessed"), library.join("Ursula K. Le Guin/Les Dépossédés")).unwrap();
        fs::remove_dir_all(library.join("Ursula K. Le Guin/Rocannon")).unwrap();
        book(&library, "Ursula K. Le Guin/Planet of Exile", "c", "Planet of Exile", None);
        book(&library, "Ursula K. Le Guin/Planet of Exile (copy)", "c", "Planet of Exile", None);
        fs::create_dir_all(library.join("Ursula K. Le Guin/Broken")).unwrap();
        fs::write(library.join("Ursula K. Le Guin/Broken/book.json"), b"{ not json").unwrap();
        let third = scan(&library, &data, |_, _| {}).unwrap();
        assert_eq!((third.books, third.added, third.updated, third.removed), (2, 1, 1, 1));
        assert_eq!(third.unreadable, vec!["Ursula K. Le Guin/Broken"]);
        assert_eq!(third.duplicates, vec!["Ursula K. Le Guin/Planet of Exile (copy)"]);
        // the folder's page names it, with the one that is shown; one copied while Armarius is
        // open, too
        let named = || crate::folder::found::found(&library, &data).unwrap().copies.into_iter().map(|c| (c.folder, c.of)).collect::<Vec<_>>();
        let of = |copy: &str| (format!("Ursula K. Le Guin/{copy}"), "Ursula K. Le Guin/Planet of Exile".to_string());
        assert_eq!(named(), [of("Planet of Exile (copy)")]);
        book(&library, "Ursula K. Le Guin/Planet 2", "c", "Planet of Exile", None);
        for _ in 0..2 {
            read_places(&library, &data, &["Ursula K. Le Guin/Planet 2".into()], &[]).unwrap();
            assert_eq!(named(), [of("Planet of Exile (copy)"), of("Planet 2")]);
        }
        // the card given an id of its own is a book, and is named no more
        book(&library, "Ursula K. Le Guin/Planet 2", "d", "Planet of Exile", None);
        assert_eq!(named(), [of("Planet of Exile (copy)")]);
        fs::remove_dir_all(library.join("Ursula K. Le Guin/Planet 2")).unwrap();
        let books = load(&data).unwrap();
        // the renamed book is the same book, under the same number
        assert_eq!((books[0].id, books[0].path.as_str()), (40, "Ursula K. Le Guin/Les Dépossédés"));
        assert_eq!(books[1].title, "Planet of Exile");

        // the index can be thrown away (once let go of: Windows does not delete a file open)
        close(&data);
        fs::remove_file(index_path(&data)).unwrap();
        let rebuilt = scan(&library, &data, |_, _| {}).unwrap();
        assert_eq!((rebuilt.books, rebuilt.added), (2, 2));
        assert_eq!(load(&data).unwrap()[0].id, 40);
        close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn an_update_keeps_each_books_number_and_thumbnails_are_named_by_card() {
        let tmp = std::env::temp_dir().join(format!("armarius-index-identity-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data) = (tmp.join("library"), tmp.join("data"));
        ensure_marker(&library, 0).unwrap();
        book(&library, "Ursula K. Le Guin/The Dispossessed", "a", "The Dispossessed", Some(40));
        book(&library, "Ursula K. Le Guin/Rocannon", "b", "Rocannon's World", None);
        image::RgbImage::new(40, 60).save(library.join("Ursula K. Le Guin/Rocannon").join(COVER_FILE)).unwrap();
        assert_eq!(scan(&library, &data, |_, _| {}).unwrap().thumbs_made, 1);
        let numbers = || {
            let mut books: Vec<(i64, String, Option<String>)> = load(&data).unwrap().into_iter().map(|b| (b.id, b.uuid.unwrap_or_default(), b.thumb)).collect();
            books.sort();
            books
        };
        // the thumbnail's file is named after the card, and the book says which file it is
        let thumbs = library::thumbs_dir(&data);
        assert_eq!(numbers(), vec![(40, "a".to_string(), None), (41, "b".to_string(), Some(thumb_name("b")))]);
        assert!(thumbs.join(thumb_name("b")).is_file());
        assert_ne!(thumb_name("b"), thumb_name("a"));

        // as an earlier Armarius left things: an index of its version, thumbnails named by number
        Connection::open(index_path(&data)).unwrap().execute("UPDATE meta SET value = '4' WHERE key = 'version'", []).unwrap();
        fs::write(thumbs.join("41.jpg"), b"whose cover?").unwrap();
        fs::write(thumbs.join("spare-41-1.jpg"), b"a spare cover").unwrap();
        // … and a book added since, which a new index would count first
        book(&library, "Aaron First/Prelude", "c", "Prelude", None);
        let after = scan(&library, &data, |_, _| {}).unwrap();
        assert_eq!((after.books, after.added, after.removed), (3, 1, 0));
        // every book kept its number, the new one took the next
        assert_eq!(numbers(), vec![(40, "a".to_string(), None), (41, "b".to_string(), Some(thumb_name("b"))), (42, "c".to_string(), None)]);
        assert_eq!(by_card_id(&data, "b").unwrap().unwrap().id, 41);
        assert_eq!(card_id_of(&data, 41).unwrap().as_deref(), Some("b"));
        // the files named by number are gone (nothing says whose cover they show), nothing else
        assert!(!thumbs.join("41.jpg").exists());
        assert!(thumbs.join("spare-41-1.jpg").is_file() && thumbs.join(thumb_name("b")).is_file());

        // a book that leaves takes its thumbnail with it
        fs::remove_dir_all(library.join("Ursula K. Le Guin/Rocannon")).unwrap();
        scan(&library, &data, |_, _| {}).unwrap();
        assert!(!thumbs.join(thumb_name("b")).exists());
        close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn the_thumbnails_left_by_a_first_opening_are_made_afterwards_even_after_a_close() {
        let tmp = std::env::temp_dir().join(format!("armarius-index-later-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data) = (tmp.join("library"), tmp.join("data"));
        ensure_marker(&library, 0).unwrap();
        for n in 0..6 {
            let folder = format!("Ursula K. Le Guin/Book {n}");
            book(&library, &folder, &format!("card-{n}"), &format!("Book {n}"), None);
            image::RgbImage::new(40, 60).save(library.join(&folder).join(COVER_FILE)).unwrap();
        }
        let thumbs = library::thumbs_dir(&data);
        let made = || (0..6).filter(|n| thumbs.join(thumb_name(&format!("card-{n}"))).is_file()).count();
        let left = || open(&data).unwrap().query_row("SELECT 1 FROM meta WHERE key = 'thumbs'", [], |_| Ok(())).is_ok();

        // the library opens with its books and without their thumbnails; the index says some are left
        let first = scan_leaving_thumbs(&library, &data, |_, _| {}).unwrap();
        assert_eq!((first.books, first.thumbs_made, first.thumbs_left), (6, 0, 6));
        assert_eq!(load(&data).unwrap().len(), 6);
        assert_eq!(made(), 0);
        assert!(left());

        // Armarius was closed before they were made: the next opening makes them, on a thread of its own
        resume_thumbs(&library, &data);
        wait_for_thumbs(&data);
        assert_eq!(made(), 6);
        assert!(!left());
        // nothing is left, nothing more is made
        resume_thumbs(&library, &data);
        wait_for_thumbs(&data);

        // a cover changed with a date older than its thumbnail's (a copy keeps its date): made again too
        let cover = library.join("Ursula K. Le Guin/Book 2").join(COVER_FILE);
        let older = fs::metadata(&cover).unwrap().modified().unwrap() - std::time::Duration::from_secs(60);
        image::RgbImage::new(80, 120).save(&cover).unwrap();
        fs::File::options().write(true).open(&cover).unwrap().set_modified(older).unwrap();
        let again = scan_leaving_thumbs(&library, &data, |_, _| {}).unwrap();
        assert_eq!(again.thumbs_left, 1);
        assert_eq!(made(), 5);
        resume_thumbs(&library, &data);
        wait_for_thumbs(&data);
        assert_eq!(image::open(thumbs.join(thumb_name("card-2"))).unwrap().width(), 80);

        // a scan that makes them itself leaves nothing for later
        fs::remove_file(thumbs.join(thumb_name("card-4"))).unwrap();
        scan_leaving_thumbs(&library, &data, |_, _| {}).unwrap();
        assert!(left());
        assert_eq!(scan(&library, &data, |_, _| {}).unwrap().thumbs_made, 1);
        assert!(!left());
        close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_scan_stops_the_thumbnails_being_made_and_takes_up_what_they_left() {
        let tmp = std::env::temp_dir().join(format!("armarius-index-stopped-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data) = (tmp.join("library"), tmp.join("data"));
        ensure_marker(&library, 0).unwrap();
        for n in 0..40 {
            let folder = format!("Ursula K. Le Guin/Book {n}");
            book(&library, &folder, &format!("card-{n}"), &format!("Book {n}"), None);
            image::RgbImage::new(400, 600).save(library.join(&folder).join(COVER_FILE)).unwrap();
        }
        scan_leaving_thumbs(&library, &data, |_, _| {}).unwrap();
        resume_thumbs(&library, &data);
        // a scan now (a book added, say): whatever the making had done, every thumbnail is there after it
        let report = scan(&library, &data, |_, _| {}).unwrap();
        wait_for_thumbs(&data);
        let thumbs = library::thumbs_dir(&data);
        assert!((0..40).all(|n| thumbs.join(thumb_name(&format!("card-{n}"))).is_file()), "{report:?}");
        assert!(open(&data).unwrap().query_row("SELECT 1 FROM meta WHERE key = 'thumbs'", [], |_| Ok(())).is_err());
        close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_scan_clears_what_books_left_behind_and_refresh_writes_nothing_for_a_book_gone() {
        let tmp = std::env::temp_dir().join(format!("armarius-index-orphans-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data) = (tmp.join("library"), tmp.join("data"));
        ensure_marker(&library, 0).unwrap();
        book(&library, "Ursula K. Le Guin/The Dispossessed", "a", "The Dispossessed", Some(40));
        book(&library, "Ursula K. Le Guin/Rocannon", "b", "Rocannon's World", None);
        scan(&library, &data, |_, _| {}).unwrap();
        let found = |words: &str| find::find(&data, None, words, &find::Filters::default(), 0).unwrap().ids;
        let count = |table: &str| -> i64 { open(&data).unwrap().query_row(&format!("SELECT count(*) FROM {table} WHERE book = 999"), [], |r| r.get(0)).unwrap() };

        // a book taken out by halves (a crash between two writes, or an earlier version): its row
        // is gone, what the search and the files kept of it is not
        {
            let conn = open(&data).unwrap();
            conn.execute("INSERT INTO files (book, sha256, title) VALUES (999, 'abc', 'Ghost')", []).unwrap();
            conn.execute("INSERT INTO facts (book, organized) VALUES (999, 0)", []).unwrap();
            conn.execute("INSERT INTO labels (book, kind, value) VALUES (999, 'tag', 'Ghost')", []).unwrap();
            conn.execute("INSERT INTO search (rowid, title) VALUES (999, 'ghost')", []).unwrap();
        }
        assert_eq!(found("ghost"), vec![999]);
        assert_eq!(found("").len(), 3);
        let report = scan(&library, &data, |_, _| {}).unwrap();
        assert_eq!((report.books, report.removed), (2, 0));
        assert_eq!(found("ghost"), Vec::<i64>::new());
        assert_eq!(found(""), vec![40, 41]);
        assert_eq!((count("files"), count("facts"), count("labels")), (0, 0, 0));
        assert_eq!(found("dispossessed"), vec![40]);

        // a book forgotten while its card was being changed: the change writes nothing for it
        forget(&data, 41).unwrap();
        let error = refresh(&library, &data, 41, "Ursula K. Le Guin/Rocannon").unwrap_err();
        assert_eq!(error.code, "bookNotInLibrary");
        assert_eq!(found("rocannon"), Vec::<i64>::new());
        assert_eq!(found(""), vec![40]);
        close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn is_the_index_up_to_date_reads_no_table_whole() {
        let tmp = std::env::temp_dir().join(format!("armarius-index-stale-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data) = (tmp.join("library"), tmp.join("data"));
        ensure_marker(&library, 0).unwrap();
        book(&library, "Ursula K. Le Guin/The Dispossessed", "a", "The Dispossessed", None);
        // an index made, but never read into (a scan that failed, or opened for something else)
        open(&data).unwrap();
        assert!(stale(&data));
        scan(&library, &data, |_, _| {}).unwrap();
        assert!(!stale(&data));
        // each question goes through the index of the rows marked, which holds none by now
        let conn = open(&data).unwrap();
        let plan = |question: &str| -> String {
            let mut stmt = conn.prepare(&format!("EXPLAIN QUERY PLAN {question}")).unwrap();
            stmt.query_map([], |r| r.get::<_, String>(3)).unwrap().map(Result::unwrap).collect::<Vec<_>>().join(" / ")
        };
        let cards = plan("SELECT EXISTS (SELECT 1 FROM books WHERE card_mtime < 0)");
        let search = plan("SELECT EXISTS (SELECT 1 FROM books WHERE card_size < 0)");
        assert!(cards.contains("books_cards_stale"), "{cards}");
        assert!(search.contains("books_search_stale"), "{search}");
        drop(conn);
        close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// A library of two books, scanned, in a folder of the test's own; then the index let go of,
    /// so that the openings counted are the test's.
    fn scanned(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let tmp = std::env::temp_dir().join(format!("armarius-index-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data) = (tmp.join("library"), tmp.join("data"));
        ensure_marker(&library, 0).unwrap();
        book(&library, "Ursula K. Le Guin/The Dispossessed", "a", "The Dispossessed", Some(40));
        book(&library, "Ursula K. Le Guin/Rocannon", "b", "Rocannon's World", None);
        scan(&library, &data, |_, _| {}).unwrap();
        close(&data);
        (tmp, library, data)
    }

    fn openings(data: &Path) -> usize {
        kept().get(data).map_or(0, |kept| kept.openings.load(Ordering::Relaxed))
    }

    #[test]
    fn requests_one_after_another_share_one_connection() {
        let (tmp, _, data) = scanned("kept");
        assert_eq!(find::find(&data, None, "dispossessed", &find::Filters::default(), 0).unwrap().ids, vec![40]);
        assert_eq!(find::facets(&data).unwrap().books, 2);
        assert_eq!(load(&data).unwrap().len(), 2);
        assert!(!stale(&data));
        assert_eq!(openings(&data), 1);
        // in WAL, and its tables declared once
        assert_eq!(open(&data).unwrap().query_row("PRAGMA journal_mode", [], |r| r.get::<_, String>(0)).unwrap(), "wal");
        assert!(kept().get(&data).unwrap().declared.load(Ordering::Relaxed));
        // two at once: a second one is opened, and both are kept
        let (first, second) = (open(&data).unwrap(), open(&data).unwrap());
        drop((first, second));
        assert_eq!(load(&data).unwrap().len(), 2);
        assert_eq!(openings(&data), 2);
        // let go of, the index can be removed, and is made again at the next request
        close(&data);
        fs::remove_dir_all(&data).unwrap();
        assert!(stale(&data));
        assert_eq!(openings(&data), 1);
        close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_search_does_not_wait_for_a_writer() {
        let (tmp, library, data) = scanned("writer");
        let (held, release) = (std::sync::mpsc::channel(), std::sync::mpsc::channel::<()>());
        let writer = {
            let data = data.clone();
            let (held, release) = (held.0, release.1);
            std::thread::spawn(move || {
                let conn = open(&data).unwrap();
                // (EXCLUSIVE: outside WAL, it would keep every reader out until its end)
                conn.execute_batch("BEGIN EXCLUSIVE; DELETE FROM facts; DELETE FROM books;").unwrap();
                held.send(()).unwrap();
                release.recv().unwrap();
                conn.execute_batch("ROLLBACK;").unwrap();
            })
        };
        held.1.recv().unwrap();
        let started = Instant::now();
        // the search, the filters and the books answer, with what was written before the writer began
        assert_eq!(find::find(&data, Some(&library), "", &find::Filters::default(), 0).unwrap().ids, vec![40, 41]);
        assert_eq!(find::facets(&data).unwrap().books, 2);
        assert_eq!(load(&data).unwrap().len(), 2);
        assert!(started.elapsed().as_secs() < 5, "{:?}", started.elapsed());
        release.0.send(()).unwrap();
        writer.join().unwrap();
        close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_version_changed_under_the_kept_connection_is_seen() {
        let (tmp, library, data) = scanned("version");
        assert!(!stale(&data));
        // an earlier Armarius (or another hand) writes the index while a connection is kept
        Connection::open(index_path(&data)).unwrap().execute("UPDATE meta SET value = '4' WHERE key = 'version'", []).unwrap();
        assert!(stale(&data));
        let again = scan(&library, &data, |_, _| {}).unwrap();
        assert_eq!((again.books, again.updated), (2, 2));
        assert!(!stale(&data));
        // and what searching stands on, taken away
        Connection::open(index_path(&data)).unwrap().execute_batch("DROP TABLE search_terms; DROP TABLE search; DELETE FROM meta WHERE key = 'search';").unwrap();
        assert_eq!(find::find(&data, None, "", &find::Filters::default(), 0).unwrap_err().code, "searchNotReady");
        scan(&library, &data, |_, _| {}).unwrap();
        assert_eq!(find::find(&data, None, "rocannon", &find::Filters::default(), 0).unwrap().ids, vec![41]);
        // all on the one connection
        assert_eq!(openings(&data), 1);
        close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_reading_of_some_places_follows_books_that_come_go_and_move() {
        let (tmp, library, data) = scanned("places");
        let outside = tmp.join("outside");
        fs::create_dir_all(&outside).unwrap();
        let le_guin = "Ursula K. Le Guin";
        let rocannon = format!("{le_guin}/Rocannon");
        let numbers = || load(&data).unwrap().into_iter().map(|b| (b.title.clone(), b.id)).collect::<std::collections::BTreeMap<_, _>>();
        let before = numbers();
        let rocannon_id = before["Rocannon's World"];

        // Armarius's own write: the card written, then the index brought up to date, as every
        // command does; the reading finds nothing to tell
        let mut card = Card::read(&library.join(&rocannon)).unwrap();
        card.title = "Rocannon's World".into();
        card.write(&library.join(&rocannon)).unwrap();
        refresh(&library, &data, rocannon_id, &rocannon).unwrap();
        let changed = read_places(&library, &data, std::slice::from_ref(&rocannon), &[]).unwrap();
        assert!(changed.is_empty(), "{changed:?}");

        // moved out of the library, then put back (from the recycle bin, say)
        fs::rename(library.join(&rocannon), outside.join("Rocannon")).unwrap();
        let changed = read_places(&library, &data, std::slice::from_ref(&rocannon), &[]).unwrap();
        assert_eq!((changed.books.len(), changed.gone.clone()), (0, vec![rocannon_id]));
        fs::rename(outside.join("Rocannon"), library.join(&rocannon)).unwrap();
        let changed = read_places(&library, &data, std::slice::from_ref(&rocannon), &[]).unwrap();
        assert_eq!(changed.books.iter().map(|b| b.title.as_str()).collect::<Vec<_>>(), ["Rocannon's World"]);
        assert!(changed.gone.is_empty());
        let rocannon_id = changed.books[0].id;
        assert_eq!(numbers().len(), 2);

        // renamed in place: the same book, the same number
        let renamed = format!("{le_guin}/Rocannon's World");
        fs::rename(library.join(&rocannon), library.join(&renamed)).unwrap();
        let changed = read_places(&library, &data, &[rocannon.clone(), renamed.clone()], &[]).unwrap();
        assert_eq!(changed.books.iter().map(|b| (b.id, b.path.as_str())).collect::<Vec<_>>(), [(rocannon_id, renamed.as_str())]);
        assert!(changed.gone.is_empty(), "{changed:?}");

        // the author's folder taken out whole and put back: calibre's books keep their number
        fs::rename(library.join(le_guin), outside.join(le_guin)).unwrap();
        let changed = read_places(&library, &data, &[], &[le_guin.to_string()]).unwrap();
        assert_eq!(changed.gone.len(), 2);
        assert!(numbers().is_empty());
        fs::rename(outside.join(le_guin), library.join(le_guin)).unwrap();
        let changed = read_places(&library, &data, &[], &[le_guin.to_string()]).unwrap();
        assert_eq!(changed.books.len(), 2);
        assert_eq!(numbers()["The Dispossessed"], 40);

        // a copy of a book made by hand is a second copy, left out as a reading of all leaves it
        book(&library, "Someone/The Dispossessed", "a", "The Dispossessed", Some(40));
        let changed = read_places(&library, &data, &["Someone/The Dispossessed".to_string()], &[]).unwrap();
        assert!(changed.is_empty(), "{changed:?}");
        assert_eq!(load(&data).unwrap().iter().find(|b| b.id == 40).unwrap().path, format!("{le_guin}/The Dispossessed"));

        // a card being written (not yet whole) is left for later, and nothing is changed
        fs::create_dir_all(library.join("New/Coming")).unwrap();
        fs::write(library.join("New/Coming/book.json"), b"{\"format\": 1, \"id\": \"c\", \"tit").unwrap();
        let changed = read_places(&library, &data, &["New/Coming".to_string()], &[]).unwrap();
        assert!(changed.is_empty());
        assert_eq!(changed.unread, ["New/Coming"]);
        book(&library, "New/Coming", "c", "Coming", None);
        let changed = read_places(&library, &data, &["New/Coming".to_string()], &[]).unwrap();
        assert_eq!(changed.books.len(), 1);
        assert!(changed.unread.is_empty());

        // what the window is told keeps the books the index has, as a reading of all finds them
        let all = numbers();
        close(&data);
        let report = scan(&library, &data, |_, _| {}).unwrap();
        assert_eq!((report.added, report.removed), (0, 0), "{report:?}");
        assert_eq!(numbers(), all);
        close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_reading_of_some_places_asks_the_index_for_their_rows_alone() {
        let (tmp, library, data) = scanned("own-rows");
        let rocannon = "Ursula K. Le Guin/Rocannon".to_string();
        // an index made before the folders' keys were kept: the column comes at the next opening,
        // the keys at the next reading of some places
        Connection::open(index_path(&data)).unwrap().execute_batch("DROP INDEX books_folder_key; ALTER TABLE books DROP COLUMN folder_key;").unwrap();
        close(&data);
        // a row of another author that cannot be read at all: a reading of every row would fail on it
        book(&library, "Someone Else/Elsewhere", "e", "Elsewhere", None);
        scan(&library, &data, |_, _| {}).unwrap();
        open(&data).unwrap().execute("UPDATE books SET folder_key = NULL, card_size = 'not a size' WHERE uuid = 'e'", []).unwrap();
        open(&data).unwrap().execute("UPDATE books SET folder_key = NULL", []).unwrap();

        let mut card = Card::read(&library.join(&rocannon)).unwrap();
        card.title = "Rocannon's World (Hainish 1)".into();
        card.write(&library.join(&rocannon)).unwrap();
        let changed = read_places(&library, &data, std::slice::from_ref(&rocannon), &[]).unwrap();
        assert_eq!(changed.books.iter().map(|b| b.title.as_str()).collect::<Vec<_>>(), ["Rocannon's World (Hainish 1)"]);
        let changed = read_places(&library, &data, &[], &["Ursula K. Le Guin".to_string()]).unwrap();
        assert!(changed.is_empty(), "{changed:?}");
        let keys: Vec<(String, String)> = {
            let conn = open(&data).unwrap();
            let mut stmt = conn.prepare("SELECT folder, folder_key FROM books ORDER BY id").unwrap();
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().collect::<Result<_, _>>().unwrap()
        };
        assert!(keys.iter().all(|(folder, key)| *key == names::key(folder)), "{keys:?}");

        // and the questions go through the indexes, not through every row
        let conn = open(&data).unwrap();
        let plan = |sql: &str| -> String {
            let mut stmt = conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
            stmt.query_map([], |r| r.get::<_, String>(3)).unwrap().collect::<Result<Vec<_>, _>>().unwrap().join("; ")
        };
        for sql in [
            "SELECT id, uuid, folder, card_mtime, card_size, cover_mtime FROM books WHERE folder_key >= 'a/' AND folder_key < 'a0'",
            "SELECT id, uuid, folder, card_mtime, card_size, cover_mtime FROM books WHERE folder_key = 'a/b'",
            "SELECT id, folder FROM books WHERE folder_key IS NULL",
        ] {
            assert!(plan(sql).contains("books_folder_key"), "{sql}: {}", plan(sql));
        }
        assert!(plan("SELECT id, folder, cover_mtime FROM books WHERE uuid = 'a'").contains("INDEX"));
        drop(conn);
        close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn the_folder_keys_of_an_author_are_one_range() {
        let (from, to) = key_range("Ursula K. Le Guin");
        for inside in ["Ursula K. Le Guin/Rocannon", "ursula k. le guin/The Dispossessed", "Ursula K. Le Guin/Ω"] {
            let key = names::key(inside);
            assert!(key >= from && key < to, "{inside}");
        }
        for outside in ["Ursula K. Le Guin", "Ursula K. Le Guin2/A", "Ursula K. Le Guin-x/A", "Ursula K. Le Gui/A", "Ursula K. Le Guin0/A"] {
            let key = names::key(outside);
            assert!(!(key >= from && key < to), "{outside}");
        }
    }

    #[test]
    fn a_book_in_a_series_without_a_number_is_shown_without_one() {
        let card = |index: Option<f64>| Card { title: "Mort".into(), series: Some(crate::folder::card::SeriesRef { name: "Discworld".into(), index }), ..Default::default() };
        // not the first: no number; nought and one are numbers
        assert_eq!([None, Some(0.0), Some(1.0)].map(|index| view(1, "x", &card(index), false).series_index), [None, Some(0.0), Some(1.0)]);
        assert_eq!(serde_json::to_value(view(1, "x", &card(None), false)).unwrap()["seriesIndex"], serde_json::Value::Null);
        // a book in no series has none either
        assert_eq!(view(1, "x", &Card { title: "Solaris".into(), ..Default::default() }, false).series_index, None);
    }
}
