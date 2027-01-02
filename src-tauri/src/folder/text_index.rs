//! The text of every book, searched without a connection (docs/TEXT.md).
//!
//! An index of its own on this computer (`<data>/text.db`), off until the user turns it on: SQLite's
//! full-text table, a line for each part of a book (`bookfile::parts`: a chapter, or some 20,000
//! characters). It keeps no text: the words shown around a place found are read again from the book.
//! Nothing is written in the library, and the file can be thrown away: it is made again.
//!
//! `Texts` makes it in the background, a few books at a time, and follows the library: a book is read
//! again when one of its files has another date or size, and leaves the index when it leaves the
//! library. What was read is kept every few seconds, so that a making stopped, by the user or by the
//! end of Armarius, goes on from there.
//!
//! What is looked for is folded as the cards' search folds it (`find::fold`). The filters are the
//! cards' index's to answer; the two answers are crossed by the books' identities.

use super::card::{Card, own_file};
use super::find::{self, Correction, Filters, fold};
use super::{index, lock};
use crate::bookfile::{self, Reach};
use crate::error::{AppError, AppResult};
use rayon::prelude::*;
use rusqlite::{Connection, OpenFlags, OptionalExtension, params, params_from_iter};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, RwLock};
use std::time::{Duration, Instant};

/// Changes when what the index keeps, or how a book is cut, changes: an index of another version is
/// made again. (2, 2027-01-02: two words on each side of a line's end were one in the first.)
const VERSION: &str = "2";
/// Books answered at a time.
pub const PAGE: usize = 25;
/// Places given for each.
const SHOWN: usize = 3;
/// Places given for one book asked alone.
pub const MOST_PLACES: usize = 50;
/// The most parts put in order of relevance. Above, the books come by how many of their parts hold
/// the words: a word found in more parts than this is one that says little.
const RANKED: usize = 20_000;
/// Characters shown on each side of a place.
const AROUND: usize = 80;
/// How long a search waits for a book another part of Armarius is writing.
const PATIENCE: Duration = Duration::from_millis(500);
/// Words within which several words looked for are said to be together.
const TOGETHER: usize = 40;
/// Letters from which the word being typed is looked for by its beginning.
const BEGINS_FROM: usize = 3;
/// The most words, or phrases, of one question.
const MOST_TERMS: usize = 32;
/// The most words found nowhere for which others are looked for.
const MOST_CORRECTED: usize = 2;
/// A line of the index is named by its book and its number in it: so many bits for the second.
const PART_BITS: i64 = 12;
const _: () = assert!(bookfile::MOST_PARTS < 1 << PART_BITS);
/// Up to so many books read again, after a change, are read without the index being said "making".
const QUIET: usize = 20;
/// What was read is written for good this often.
const KEPT_EVERY: Duration = Duration::from_secs(5);
const KEPT_EVERY_BYTES: usize = 64 << 20;

/// What the index weighs for a byte of text, and the bytes of text read in a second, for the guesses
/// made before it is turned on (measured: docs/TEXT.md).
const WEIGHT: f64 = 0.4;
const BYTES_A_SECOND: f64 = 1e7;

pub fn text_index_path(data: &Path) -> PathBuf {
    data.join("text.db")
}

// ---------------------------------------------------------------- What crosses to the window

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum State {
    Off,
    Making,
    Ready,
    Stopped,
}

/// The index as it is.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TextIndex {
    pub on: bool,
    pub state: State,
    /// Books that have a file whose text can be read.
    pub books: usize,
    /// Books in the index.
    pub done: usize,
    /// The index's size on the disk.
    pub bytes: u64,
    /// What it would weigh for this library, and how long it would take, when it is off.
    pub guess_bytes: u64,
    pub guess_seconds: u64,
    /// Books none of whose files gave any text (a scan, a file protected against copying).
    pub failed: usize,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct TextQuestion {
    pub query: String,
    pub filters: Filters,
    pub cursor: Option<String>,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct TextAnswer {
    pub books: Vec<TextFound>,
    pub total: usize,
    pub next: Option<String>,
    pub corrected: Vec<Correction>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct TextFound {
    pub id: i64,
    pub places: Vec<TextPlace>,
    /// Places of this book beside those.
    pub more: usize,
}

/// A part of a book that holds what is looked for.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TextPlace {
    pub format: String,
    /// Its number among the file's parts that hold words, from 0.
    pub part: i64,
    pub name: Option<String>,
    pub href: Option<String>,
    pub fraction: f64,
    /// The words around, and those found: put end to end, they read as in the book. All three empty
    /// when the file is not there now, or no longer holds them.
    pub before: String,
    #[serde(rename = "match")]
    pub found: String,
    pub after: String,
}

// ---------------------------------------------------------------- The file

fn tuned(conn: Connection) -> rusqlite::Result<Connection> {
    conn.busy_timeout(Duration::from_secs(20))?;
    conn.pragma_update(None, "cache_size", -16_000)?;
    Ok(conn)
}

/// The index opened to write in it, made when there is none; None when the file is of another
/// version, or damaged: it is to be removed.
fn open_to_write(data: &Path) -> AppResult<Option<Connection>> {
    fs::create_dir_all(data)?;
    let opened = || -> rusqlite::Result<Option<Connection>> {
        let conn = tuned(Connection::open(text_index_path(data))?)?;
        // (said before anything is in the file: the room an index being made leaves free, a fifth of
        // it, is given back at the end)
        conn.pragma_update(None, "auto_vacuum", "INCREMENTAL")?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "journal_size_limit", 16 << 20)?;
        let empty = conn.query_row("SELECT count(*) = 0 FROM sqlite_schema", [], |r| r.get::<_, bool>(0))?;
        if empty {
            conn.execute_batch(
                "BEGIN;
                 CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 -- `card_mtime`: the card it was read under; `marks`: its files that can be read, each
                 -- with its date and size; `file`: the one that was; `parts`: how many, 0 when none
                 -- gave any text
                 CREATE TABLE books (
                     id INTEGER PRIMARY KEY AUTOINCREMENT,
                     uuid TEXT NOT NULL UNIQUE,
                     card_mtime INTEGER NOT NULL,
                     marks TEXT NOT NULL,
                     file TEXT NOT NULL,
                     format TEXT NOT NULL,
                     parts INTEGER NOT NULL
                 );
                 CREATE TABLE parts (id INTEGER PRIMARY KEY, name TEXT, href TEXT, start REAL NOT NULL, reach_from INTEGER NOT NULL, reach_to INTEGER NOT NULL);
                 CREATE VIRTUAL TABLE text USING fts5(words, content = '', contentless_delete = 1, tokenize = 'unicode61 remove_diacritics 0');
                 CREATE VIRTUAL TABLE terms USING fts5vocab(text, 'row');
                 INSERT INTO text (text, rank) VALUES ('hashsize', 33554432);
                 COMMIT;",
            )?;
            conn.execute("INSERT INTO meta (key, value) VALUES ('version', ?1)", [VERSION])?;
        }
        Ok(is_ours(&conn).then_some(conn))
    };
    match opened() {
        Err(error) if damaged(&error) => Ok(None),
        other => Ok(other?),
    }
}

/// The index opened to be asked; None when there is none yet.
fn open_to_read(data: &Path) -> AppResult<Option<Connection>> {
    let path = text_index_path(data);
    if !path.is_file() {
        return Ok(None);
    }
    let conn = tuned(Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX)?)?;
    Ok(is_ours(&conn).then_some(conn))
}

fn is_ours(conn: &Connection) -> bool {
    meta(conn, "version").as_deref() == Some(VERSION)
}

fn meta(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0)).ok()
}

fn damaged(error: &rusqlite::Error) -> bool {
    matches!(error.sqlite_error_code(), Some(rusqlite::ErrorCode::DatabaseCorrupt | rusqlite::ErrorCode::NotADatabase))
}

/// Removes the index's file, and what SQLite keeps beside it.
fn remove(data: &Path) -> AppResult<()> {
    for end in ["-shm", "-wal", ""] {
        let file = data.join(format!("text.db{end}"));
        // (several tries: an antivirus may hold the file a moment)
        let mut tries = 0;
        while let Err(error) = fs::remove_file(&file) {
            if error.kind() == std::io::ErrorKind::NotFound {
                break;
            }
            tries += 1;
            if tries == 20 {
                return Err(AppError::io(format!("{}: {error}", file.display())));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    Ok(())
}

fn weight(data: &Path) -> u64 {
    ["", "-wal"].iter().filter_map(|end| fs::metadata(data.join(format!("text.db{end}"))).ok()).map(|file| file.len()).sum()
}

// ---------------------------------------------------------------- Reading a book

/// A book of the library that has a file whose text can be read.
struct Shelved {
    uuid: String,
    folder: String,
    card_mtime: i64,
}

/// What the index holds of one.
struct Known {
    id: i64,
    card_mtime: i64,
    marks: String,
    format: String,
    parts: i64,
}

const TEXT_FORMATS_ASKED: &str = "SELECT l.book FROM labels l WHERE l.kind = 'format' AND l.value IN (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)";

fn shelved(data: &Path) -> AppResult<Vec<Shelved>> {
    let conn = index::open(data)?;
    let mut stmt = conn.prepare(&format!("SELECT b.uuid, b.folder, b.card_mtime FROM books b WHERE b.id IN ({TEXT_FORMATS_ASKED}) ORDER BY b.id"))?;
    Ok(stmt.query_map(params_from_iter(bookfile::TEXT_FORMATS), |r| Ok(Shelved { uuid: r.get(0)?, folder: r.get(1)?, card_mtime: r.get(2)? }))?.collect::<Result<_, _>>()?)
}

fn count_shelved(data: &Path) -> AppResult<usize> {
    let conn = index::open(data)?;
    Ok(conn.query_row(&format!("SELECT count(DISTINCT book) FROM ({TEXT_FORMATS_ASKED})"), params_from_iter(bookfile::TEXT_FORMATS), |r| r.get::<_, i64>(0))? as usize)
}

fn known(conn: &Connection) -> rusqlite::Result<HashMap<String, Known>> {
    let mut stmt = conn.prepare("SELECT uuid, id, card_mtime, marks, format, parts FROM books")?;
    stmt.query_map([], |r| Ok((r.get(0)?, Known { id: r.get(1)?, card_mtime: r.get(2)?, marks: r.get(3)?, format: r.get(4)?, parts: r.get(5)? })))?.collect()
}

/// The book's files whose text can be read, the surest format first: format and name.
fn readable(card: &Card) -> Vec<(String, String)> {
    bookfile::TEXT_FORMATS.iter().filter_map(|format| card.files.iter().find(|f| f.format.eq_ignore_ascii_case(format)).map(|file| (format.to_string(), file.name.clone()))).collect()
}

/// The file is in a cloud folder and not on this computer: to read it would be to download it.
fn elsewhere(about: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, FILE_ATTRIBUTE_RECALL_ON_OPEN};
        about.file_attributes() & (FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS | FILE_ATTRIBUTE_RECALL_ON_OPEN) != 0
    }
    #[cfg(target_os = "macos")]
    {
        use std::os::macos::fs::MetadataExt;
        const SF_DATALESS: u32 = 0x4000_0000;
        about.st_flags() & SF_DATALESS != 0
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = about;
        false
    }
}

/// The date and size of a file that is not there, or not on this computer (`elsewhere`).
const NOT_HERE: &str = "not here";

/// These files' names, dates and sizes, a line each; `NOT_HERE` for one that is not, so that its
/// return is seen.
fn marks<'a>(dir: &Path, names: impl Iterator<Item = &'a str>) -> String {
    let about = |name: &str| {
        let about = fs::metadata(own_file(dir, name)?).ok().filter(|about| !elsewhere(about))?;
        let time = about.modified().ok()?.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
        Some(format!("{time}\t{}", about.len()))
    };
    names.map(|name| format!("{name}\t{}\n", about(name).as_deref().unwrap_or(NOT_HERE))).collect()
}

/// The dates and sizes alone.
fn unnamed(marks: &str) -> impl Iterator<Item = &str> {
    marks.lines().map(|line| line.split_once('\t').map_or("", |(_, about)| about))
}

/// The same, now, of the files `marks` names.
fn marks_now(dir: &Path, marks_then: &str) -> String {
    marks(dir, marks_then.lines().filter_map(|line| line.split('\t').next()))
}

enum Reading {
    /// Its card or its files could not be read now: looked at again another time.
    NotNow,
    /// The card changed, the files did not, but for their names: these are the files' marks, and the
    /// name of the one that was read.
    Same(String, String),
    Read(Text),
}

/// A book's text, folded.
struct Text {
    marks: String,
    file: String,
    format: String,
    parts: Vec<bookfile::Part>,
}

/// What `read` gives of a file. Nothing is believed only when the file can be read whole, and gives
/// nothing again: another program may have held it a moment. An error: it cannot be read now.
/// `hold` is held while the file is open, and let go of between two readings.
fn surely<T, H>(path: &Path, hold: impl Fn() -> H, read: impl Fn() -> Option<T>) -> std::io::Result<Option<T>> {
    let whole = || {
        let _held = hold();
        std::io::copy(&mut fs::File::open(path)?, &mut std::io::sink())
    };
    fs::File::open(path)?;
    if let Some(given) = read() {
        return Ok(Some(given));
    }
    whole()?;
    let given = read();
    if given.is_none() {
        whole()?;
    }
    Ok(given)
}

fn read(library: &Path, book: &Shelved, known: Option<&Known>) -> Reading {
    let dir = library.join(&book.folder);
    let Ok(card) = Card::read(&dir) else { return Reading::NotNow };
    let files = readable(&card);
    let marks = marks(&dir, files.iter().map(|(_, name)| name.as_str()));
    let here: Vec<bool> = unnamed(&marks).map(|about| about != NOT_HERE).collect();
    // (what the index has of a book stays there while the file it was read from is away)
    let read_from_one_away = known.is_some_and(|known| known.parts > 0 && files.iter().zip(&here).any(|((format, _), here)| *format == known.format && !here));
    if !here.contains(&true) || read_from_one_away {
        return Reading::NotNow;
    }
    // (a book given another title has its files renamed)
    if let Some(known) = known.filter(|known| unnamed(&known.marks).eq(unnamed(&marks))) {
        let file = files.into_iter().find(|(format, _)| *format == known.format).map(|(_, name)| name);
        return Reading::Same(marks, file.unwrap_or_default());
    }
    for ((format, name), _) in files.into_iter().zip(here).filter(|(_, here)| *here) {
        let Some(path) = own_file(&dir, &name) else { continue };
        // (Windows does not rename a folder a file of which is open: whoever changes this book waits
        // for its text to be read, some milliseconds; a PDF is let go of before it is made sense of,
        // which takes seconds)
        let hold = || lock::hold([lock::book(&card.id)]);
        let parts = if format == "PDF" {
            let data = {
                let _held = hold();
                fs::read(&path)
            };
            let Ok(data) = data else { return Reading::NotNow };
            bookfile::pdf_parts(data)
        } else {
            let parts = || {
                let _held = hold();
                std::panic::catch_unwind(|| bookfile::parts(&path)).ok().flatten()
            };
            match surely(&path, hold, parts) {
                Ok(parts) => parts,
                Err(_) => return Reading::NotNow,
            }
        };
        if let Some(mut parts) = parts {
            for part in &mut parts {
                part.text = folded(&part.text);
            }
            return Reading::Read(Text { marks, file: name, format, parts });
        }
    }
    // (the disk taken away meanwhile says nothing of the book)
    if marks_now(&dir, &marks) != marks {
        return Reading::NotNow;
    }
    Reading::Read(Text { marks, file: String::new(), format: String::new(), parts: Vec::new() })
}

fn write(conn: &Connection, book: &Shelved, known: Option<&Known>, text: &Text) -> rusqlite::Result<()> {
    if let Some(known) = known {
        forget(conn, known)?;
    }
    conn.prepare_cached("INSERT INTO books (uuid, card_mtime, marks, file, format, parts) VALUES (?1, ?2, ?3, ?4, ?5, ?6)")?.execute(params![
        book.uuid,
        book.card_mtime,
        text.marks,
        text.file,
        text.format,
        text.parts.len() as i64
    ])?;
    let first = conn.last_insert_rowid() << PART_BITS;
    let mut words = conn.prepare_cached("INSERT INTO text (rowid, words) VALUES (?1, ?2)")?;
    let mut about = conn.prepare_cached("INSERT INTO parts (id, name, href, start, reach_from, reach_to) VALUES (?1, ?2, ?3, ?4, ?5, ?6)")?;
    for (part, id) in text.parts.iter().zip(first..) {
        words.execute(params![id, part.text])?;
        about.execute(params![id, part.name, part.href, part.start, part.reach.0, part.reach.1])?;
    }
    Ok(())
}

fn forget(conn: &Connection, known: &Known) -> rusqlite::Result<()> {
    let first = known.id << PART_BITS;
    let mut words = conn.prepare_cached("DELETE FROM text WHERE rowid = ?1")?;
    for id in first..first + known.parts {
        words.execute([id])?;
    }
    conn.prepare_cached("DELETE FROM parts WHERE id >= ?1 AND id < ?2")?.execute([first, first + known.parts])?;
    conn.prepare_cached("DELETE FROM books WHERE id = ?1")?.execute([known.id])?;
    Ok(())
}

// ---------------------------------------------------------------- Making it

/// How the work is paced.
#[derive(Clone, Copy, Debug)]
pub struct Pace {
    /// Left to the window when Armarius opens, and to the library after a change.
    pub opening: Duration,
    pub settles: Duration,
    /// Books read at a time.
    pub readers: usize,
}

impl Default for Pace {
    fn default() -> Pace {
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
        Pace { opening: Duration::from_secs(10), settles: Duration::from_secs(2), readers: (cores / 4).clamp(1, 4) }
    }
}

/// The index of the library's text, and the work that makes it and keeps it.
pub struct Texts {
    shared: Arc<Shared>,
}

struct Shared {
    data: PathBuf,
    pace: Pace,
    tell: Box<dyn Fn(TextIndex) + Send + Sync>,
    run: Mutex<Run>,
    /// Told when the work ends.
    ended: Condvar,
    stop: AtomicBool,
    /// Held to read by whoever has the file open, to write by whoever removes it.
    file: RwLock<()>,
    /// How many times the index was written.
    writes: AtomicU64,
    told: Mutex<Option<Instant>>,
    guessed: Mutex<Option<(usize, u64, u64)>>,
    numbers: Mutex<Option<Numbers>>,
    answered: Mutex<Option<Answered>>,
}

#[derive(Default)]
struct Run {
    on: bool,
    paused: bool,
    /// The work is under way, or about to be.
    running: bool,
    /// What it has still to look at, and from when.
    wanted: Option<Wanted>,
    /// Books to read in the work under way, and how far it is.
    reading: Option<usize>,
    done: usize,
    failed: usize,
    /// It ended before its time: the library is not there, the disk is full.
    broke: bool,
}

#[derive(Clone, Copy)]
struct Wanted {
    /// Every file's date is looked at, not only the cards'.
    whole: bool,
    from: Instant,
}

/// The index's own numbers of the books → the library's, for one state of the two indexes.
struct Numbers {
    of: (u64, u64),
    ids: Arc<HashMap<i64, i64>>,
}

fn held<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Texts {
    /// `tell` is given the index as it is, once a second at most while it is made, and each time
    /// its state changes.
    pub fn new(data: PathBuf, pace: Pace, tell: impl Fn(TextIndex) + Send + Sync + 'static) -> Texts {
        let shared = Shared {
            data,
            pace,
            tell: Box::new(tell),
            run: Mutex::default(),
            ended: Condvar::new(),
            stop: AtomicBool::new(false),
            file: RwLock::new(()),
            writes: AtomicU64::new(0),
            told: Mutex::default(),
            guessed: Mutex::default(),
            numbers: Mutex::default(),
            answered: Mutex::default(),
        };
        Texts { shared: Arc::new(shared) }
    }

    /// Armarius opens: the work goes on from where it was. Turned off, a file that could not be
    /// removed then is removed now.
    pub fn open(&self, on: bool, paused: bool) {
        {
            let mut run = held(&self.shared.run);
            (run.on, run.paused) = (on, paused);
        }
        if on {
            self.look(true, self.shared.pace.opening);
        } else {
            let _alone = self.shared.file.write().unwrap_or_else(PoisonError::into_inner);
            let _ = remove(&self.shared.data);
        }
    }

    /// Turns the index on, and makes it; or off, and removes it once the work has let go of it.
    pub fn turn(&self, on: bool) -> AppResult<TextIndex> {
        if on {
            {
                let mut run = held(&self.shared.run);
                (run.on, run.paused) = (true, false);
            }
            self.look(true, Duration::ZERO);
        } else {
            let mut run = held(&self.shared.run);
            (run.on, run.paused, run.wanted, run.broke) = (false, false, None, false);
            self.shared.stop.store(true, Ordering::SeqCst);
            self.shared.ended.notify_all();
            while run.running {
                run = self.shared.ended.wait(run).unwrap_or_else(PoisonError::into_inner);
            }
            drop(run);
            let _alone = self.shared.file.write().unwrap_or_else(PoisonError::into_inner);
            (*held(&self.shared.numbers), *held(&self.shared.answered)) = (None, None);
            // (turned on again meanwhile: the file is the new work's)
            if !held(&self.shared.run).on {
                remove(&self.shared.data)?;
            }
        }
        self.shared.tell_now();
        Ok(self.now())
    }

    /// Stops the work, or takes it up again.
    pub fn pause(&self, paused: bool) -> TextIndex {
        {
            let mut run = held(&self.shared.run);
            run.paused = paused && run.on;
            if run.paused {
                run.wanted = None;
                self.shared.stop.store(true, Ordering::SeqCst);
                self.shared.ended.notify_all();
            }
        }
        if !paused {
            self.look(true, Duration::ZERO);
        }
        self.shared.tell_now();
        self.now()
    }

    /// Books came, changed or left: they are looked at once the library has settled. Quick.
    pub fn library_changed(&self) {
        self.look(false, self.shared.pace.settles);
    }

    /// The index as it is.
    pub fn now(&self) -> TextIndex {
        self.shared.now()
    }

    /// Waits until the work is done, or stopped.
    pub fn wait(&self) {
        let mut run = held(&self.shared.run);
        while run.running {
            run = self.shared.ended.wait(run).unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn look(&self, whole: bool, after: Duration) {
        let mut run = held(&self.shared.run);
        if !run.on || run.paused {
            return;
        }
        let (whole_too, from) = run.wanted.map_or((false, Instant::now() + after), |wanted| (wanted.whole, wanted.from.min(Instant::now() + after)));
        run.wanted = Some(Wanted { whole: whole || whole_too, from });
        self.shared.stop.store(false, Ordering::SeqCst);
        self.shared.ended.notify_all();
        if run.running {
            return;
        }
        run.running = true;
        let shared = self.shared.clone();
        let work = move || {
            // (however it ends, those who wait for it go on)
            if std::panic::catch_unwind(AssertUnwindSafe(|| shared.work())).is_err() {
                let mut run = held(&shared.run);
                (run.running, run.reading, run.broke) = (false, None, true);
                shared.ended.notify_all();
            }
        };
        if std::thread::Builder::new().name("text-index".into()).spawn(work).is_err() {
            run.running = false;
        }
    }
}

impl Shared {
    /// Looks at the library as long as there is something to look at.
    fn work(&self) {
        slower();
        loop {
            let whole = {
                let mut run = held(&self.run);
                loop {
                    let Some(wanted) = run.wanted.filter(|_| run.on && !run.paused) else {
                        // (under the same lock as the look: nothing asked now is missed)
                        (run.running, run.reading) = (false, None);
                        self.ended.notify_all();
                        return;
                    };
                    let left = wanted.from.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        run.wanted = None;
                        run.broke = false;
                        break wanted.whole;
                    }
                    run = self.ended.wait_timeout(run, left).unwrap_or_else(PoisonError::into_inner).0;
                }
            };
            let ended = self.pass(whole);
            crate::give_back();
            {
                let mut run = held(&self.run);
                run.reading = None;
                if let Err(error) = &ended {
                    // (a library that is not there, on a disk taken away, is no fault)
                    if !matches!(error.code, "noLibrary" | "noLibraryFolder" | "libraryUnreachable") {
                        crate::faults::note_error("text-index", error);
                    }
                    run.broke = true;
                }
            }
            self.tell_now();
        }
    }

    /// Brings the index in line with the library.
    fn pass(&self, whole: bool) -> AppResult<()> {
        let library = crate::library_folder(&self.data)?;
        let marker = super::read_marker(&library).ok_or_else(|| AppError::new("libraryUnreachable", library.display()))?;
        // (an index still being made of the folder, or of another library, says of no book that it
        // left; the end of that reading comes here again)
        if !index::holds(&self.data, &marker.id) {
            return Ok(());
        }
        let ended = self.bring(&library, whole);
        // a file found damaged is thrown away and made again, once
        if ended.as_ref().is_err_and(|error| error.code == "database") && self.is_damaged() {
            crate::faults::note("text-index", "the text's index was damaged: it is made again");
            self.start_over()?;
            return self.bring(&library, whole);
        }
        ended
    }

    fn is_damaged(&self) -> bool {
        let Ok(conn) = Connection::open(text_index_path(&self.data)) else { return false };
        match conn.query_row("PRAGMA quick_check(1)", [], |r| r.get::<_, String>(0)) {
            Ok(said) => said != "ok",
            Err(error) => damaged(&error),
        }
    }

    fn start_over(&self) -> AppResult<()> {
        let _alone = self.file.write().unwrap_or_else(PoisonError::into_inner);
        remove(&self.data)
    }

    fn bring(&self, library: &Path, whole: bool) -> AppResult<()> {
        let mut conn = match open_to_write(&self.data)? {
            Some(conn) => conn,
            None => {
                self.start_over()?;
                open_to_write(&self.data)?.ok_or_else(|| AppError::database("the text's index could not be made"))?
            }
        };
        let books = shelved(&self.data)?;
        let mut known = known(&conn)?;
        let here: HashSet<&str> = books.iter().map(|book| book.uuid.as_str()).collect();
        let gone: Vec<Known> = known.extract_if(|uuid, _| !here.contains(uuid.as_str())).map(|(_, known)| known).collect();
        if known.is_empty() && !gone.is_empty() {
            // (another library: a new file, rather than every line of this one taken out)
            drop(conn);
            self.start_over()?;
            conn = open_to_write(&self.data)?.ok_or_else(|| AppError::database("the text's index could not be made"))?;
            self.writes.fetch_add(1, Ordering::AcqRel);
        } else if !gone.is_empty() {
            let tx = conn.transaction()?;
            for book in &gone {
                forget(&tx, book)?;
            }
            tx.commit()?;
            self.writes.fetch_add(1, Ordering::AcqRel);
        }
        let stopped = || self.stop.load(Ordering::Relaxed);
        let todo: Vec<&Shelved> = books
            .iter()
            .filter(|book| match known.get(&book.uuid) {
                None => true,
                Some(known) => known.card_mtime != book.card_mtime || (whole && !stopped() && marks_now(&library.join(&book.folder), &known.marks) != known.marks),
            })
            .collect();
        {
            let mut run = held(&self.run);
            run.reading = Some(todo.len());
            run.failed = known.values().filter(|known| known.parts == 0).count();
            run.done = known.len() - run.failed;
        }
        self.tell_now();
        if !todo.is_empty() {
            self.read_all(&conn, library, &todo, &known)?;
        }
        if stopped() {
            return Ok(());
        }
        conn.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('whole', '1')", [])?;
        // (the room left free inside the file, a little at a time: this can be stopped)
        let free = || conn.query_row("PRAGMA freelist_count", [], |r| r.get::<_, i64>(0));
        while free()? > 1_000 && !stopped() {
            conn.execute_batch("PRAGMA incremental_vacuum(4000)")?;
        }
        // (what was written goes into the file itself, unless a search is reading it)
        let _ = conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
        Ok(())
    }

    /// Reads these books, several at a time, and writes them one after the other.
    fn read_all(&self, conn: &Connection, library: &Path, todo: &[&Shelved], known: &HashMap<String, Known>) -> AppResult<()> {
        let next = AtomicUsize::new(0);
        // (few books wait to be written: each may hold megabytes)
        let (give, made) = std::sync::mpsc::sync_channel::<(&Shelved, Reading)>(self.pace.readers);
        std::thread::scope(|threads| {
            // (moved here: an early return lets go of it, and the readers end)
            let made = made;
            for _ in 0..self.pace.readers.clamp(1, todo.len()) {
                let (give, next) = (give.clone(), &next);
                threads.spawn(move || {
                    slower();
                    while !self.stop.load(Ordering::Relaxed)
                        && let Some(book) = todo.get(next.fetch_add(1, Ordering::Relaxed))
                    {
                        if give.send((book, read(library, book, known.get(&book.uuid)))).is_err() {
                            break;
                        }
                    }
                });
            }
            drop(give);
            let mut kept = Instant::now();
            let mut bytes = 0;
            let mut tx = conn.unchecked_transaction()?;
            for (book, reading) in made {
                let before = known.get(&book.uuid);
                match reading {
                    Reading::NotNow => {}
                    Reading::Same(marks, file) => {
                        tx.prepare_cached("UPDATE books SET card_mtime = ?2, marks = ?3, file = ?4 WHERE uuid = ?1")?.execute(params![book.uuid, book.card_mtime, marks, file])?;
                    }
                    Reading::Read(text) => {
                        write(&tx, book, before, &text)?;
                        bytes += text.parts.iter().map(|part| part.text.len()).sum::<usize>();
                        let mut run = held(&self.run);
                        match before {
                            Some(known) if known.parts == 0 => run.failed = run.failed.saturating_sub(1),
                            Some(_) => run.done = run.done.saturating_sub(1),
                            None => {}
                        }
                        *(if text.parts.is_empty() { &mut run.failed } else { &mut run.done }) += 1;
                    }
                }
                if kept.elapsed() >= KEPT_EVERY || bytes >= KEPT_EVERY_BYTES {
                    tx.commit()?;
                    self.writes.fetch_add(1, Ordering::AcqRel);
                    tx = conn.unchecked_transaction()?;
                    (kept, bytes) = (Instant::now(), 0);
                }
                self.tell_sometimes();
            }
            tx.commit()?;
            self.writes.fetch_add(1, Ordering::AcqRel);
            Ok(())
        })
    }

    // ------------------------------------------------ What is said of it

    fn now(&self) -> TextIndex {
        let books = count_shelved(&self.data).unwrap_or(0);
        let (on, paused, running, reading, broke, counted) = {
            let run = held(&self.run);
            (run.on, run.paused, run.running, run.reading, run.broke, run.reading.map(|_| (run.done, run.failed)))
        };
        if !on {
            let (guess_bytes, guess_seconds) = self.guess(books);
            return TextIndex { on, state: State::Off, books, done: 0, bytes: 0, guess_bytes, guess_seconds, failed: 0 };
        }
        let _reading = self.file.read().unwrap_or_else(PoisonError::into_inner);
        let conn = open_to_read(&self.data).ok().flatten();
        let whole = conn.as_ref().is_some_and(|conn| meta(conn, "whole").is_some());
        let count = |conn: &Connection| {
            conn.query_row("SELECT count(*) FILTER (WHERE parts > 0), count(*) FILTER (WHERE parts = 0) FROM books", [], |r| Ok((r.get::<_, i64>(0)? as usize, r.get::<_, i64>(1)? as usize)))
        };
        let (done, failed) = counted.or_else(|| conn.as_ref().and_then(|conn| count(conn).ok())).unwrap_or((0, 0));
        let state = if paused || broke {
            State::Stopped
        } else if (running && !whole) || reading.is_some_and(|books| books > QUIET) {
            State::Making
        } else if whole {
            State::Ready
        } else {
            // (it waits for the folder to be read)
            State::Making
        };
        TextIndex { on, state, books, done, bytes: weight(&self.data), guess_bytes: 0, guess_seconds: 0, failed }
    }

    fn tell_now(&self) {
        *held(&self.told) = Some(Instant::now());
        (self.tell)(self.now());
    }

    fn tell_sometimes(&self) {
        let quiet = held(&self.run).reading.is_some_and(|books| books <= QUIET);
        if !quiet && held(&self.told).is_none_or(|last| last.elapsed() >= Duration::from_secs(1)) {
            self.tell_now();
        }
    }

    /// What the index would weigh and how many seconds it would take, from the size of the files of
    /// some of the books, taken all along the library.
    fn guess(&self, books: usize) -> (u64, u64) {
        const LOOKED_AT: usize = 200;
        let mut guessed = held(&self.guessed);
        if let Some((_, bytes, seconds)) = guessed.filter(|(of, _, _)| *of == books) {
            return (bytes, seconds);
        }
        let (Ok(library), Ok(all)) = (crate::library_folder(&self.data), shelved(&self.data)) else { return (0, 0) };
        let step = all.len().div_ceil(LOOKED_AT).max(1);
        let some: Vec<u64> = all
            .par_iter()
            .step_by(step)
            .filter_map(|book| Card::read(&library.join(&book.folder)).ok())
            .filter_map(|card| {
                let (format, name) = readable(&card).into_iter().next()?;
                card.files.iter().find(|file| file.name == name).map(|file| text_guessed(&format, file.size))
            })
            .collect();
        if some.is_empty() {
            return (0, 0);
        }
        let text = some.iter().sum::<u64>() as f64 / some.len() as f64 * all.len() as f64;
        let (bytes, seconds) = ((text * WEIGHT) as u64, (text / BYTES_A_SECOND).ceil() as u64);
        *guessed = Some((books, bytes, seconds));
        (bytes, seconds)
    }
}

/// How much text a file of this format and size holds, about: the rest of a large one is pictures.
fn text_guessed(format: &str, size: u64) -> u64 {
    const A_LONG_NOVEL: f64 = 700_000.0;
    let share = match format {
        "TXT" | "FB2" => 0.9,
        "RTF" => 0.5,
        "PDF" => 0.2,
        _ => 2.0,
    };
    (size as f64 * share).min(A_LONG_NOVEL) as u64
}

/// Lets the window's own work go first.
fn slower() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
        // SAFETY: the calling thread's own handle, which needs no closing
        unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
    }
}

// ---------------------------------------------------------------- What is typed

/// A character that is in a word and not of it: a place where it may be cut at the end of a line.
fn unseen(c: char) -> bool {
    matches!(c, '\u{AD}' | '\u{2060}' | '\u{FEFF}')
}

/// A text as the index keeps it: its words (`Words`), and nothing between them. (The full-text
/// table's own idea of a sign is that of an old Unicode: an emoji of today would be a letter to it.)
fn folded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for word in Words::of(text).all() {
        out.push_str(word);
        out.push(' ');
    }
    out
}

/// A word or a phrase looked for.
#[derive(Clone, Debug, Default, PartialEq)]
struct Term {
    words: Vec<String>,
    /// The last word is only begun.
    begins: bool,
    /// Words of the books looked for in its place, it being nowhere.
    others: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Asked {
    /// All of them are to be in one part of a book…
    wanted: Vec<Term>,
    /// …and none of these.
    unwanted: Vec<Term>,
}

/// What is typed: words, a "phrase", a -word. Of the word being typed (the last, no space after it),
/// three letters are its beginning.
fn asked(query: &str) -> Asked {
    let mut asked = Asked::default();
    let mut rest = query;
    loop {
        rest = rest.trim_start();
        let excluded = rest.strip_prefix('-').filter(|after| after.starts_with(|c: char| !c.is_whitespace() && c != '-'));
        let piece = excluded.unwrap_or(rest);
        let quote = |c: char| matches!(c, '"' | '“' | '”' | '„' | '«' | '»');
        let Some(first) = piece.chars().next() else { break };
        let (text, quoted);
        if quote(first) {
            let inside = &piece[first.len_utf8()..];
            let end = inside.find(quote).unwrap_or(inside.len());
            (text, quoted) = (&inside[..end], true);
            rest = inside[end..].strip_prefix(quote).unwrap_or("");
        } else {
            let end = piece.find(|c: char| c.is_whitespace() || quote(c)).unwrap_or(piece.len());
            (text, quoted) = (&piece[..end], false);
            rest = &piece[end..];
        }
        let words: Vec<String> = Words::of(text).all().map(str::to_string).collect();
        let Some(last) = words.last() else { continue };
        let begins = !quoted && rest.is_empty() && last.chars().count() >= BEGINS_FROM && excluded.is_none();
        let list = if excluded.is_some() { &mut asked.unwanted } else { &mut asked.wanted };
        if list.len() < MOST_TERMS {
            list.push(Term { words, begins, others: Vec::new() });
        }
    }
    asked
}

impl Term {
    fn expr(&self) -> String {
        let whole = format!("\"{}\"{}", self.words.join(" "), if self.begins { "*" } else { "" });
        if self.others.is_empty() { whole } else { format!("({whole} OR {})", self.others.iter().map(|word| format!("\"{word}\"")).collect::<Vec<_>>().join(" OR ")) }
    }

    /// How many words of `words`, from the one numbered `at`, are this term.
    fn is_at(&self, words: &Words, at: usize) -> Option<usize> {
        let last = self.words.len() - 1;
        let same = self.words.iter().enumerate().all(|(n, wanted)| words.get(at + n).is_some_and(|word| if n == last && self.begins { word.starts_with(wanted.as_str()) } else { word == wanted }));
        if same {
            return Some(self.words.len());
        }
        self.others.iter().any(|other| words.get(at) == Some(other.as_str())).then_some(1)
    }
}

impl Asked {
    /// As the full-text table is asked; None when nothing is wanted.
    fn expr(&self) -> Option<String> {
        if self.wanted.is_empty() {
            return None;
        }
        let of = |terms: &[Term], with: &str| terms.iter().map(Term::expr).collect::<Vec<_>>().join(with);
        let wanted = of(&self.wanted, " AND ");
        Some(if self.unwanted.is_empty() { wanted } else { format!("({wanted}) NOT ({})", of(&self.unwanted, " OR ")) })
    }

    /// The words wanted as they were typed, one after the other: what a part that holds the sentence
    /// answers to. None for one word, or one phrase, alone.
    fn sentence(&self) -> Option<String> {
        if self.wanted.len() < 2 {
            return None;
        }
        let begins = self.wanted.last().is_some_and(|last| last.begins && last.others.is_empty());
        // (a word that is in no book has up to three in its place: a sentence for each)
        let mut sentences = vec![String::new()];
        for term in &self.wanted {
            let instead = if term.others.is_empty() { vec![term.words.join(" ")] } else { term.others.clone() };
            sentences = sentences.iter().flat_map(|sentence| instead.iter().map(move |words| format!("{sentence} {words}"))).collect();
        }
        let any: Vec<String> = sentences.iter().map(|sentence| format!("\"{}\"{}", sentence.trim_start(), if begins { "*" } else { "" })).collect();
        let any = any.join(" OR ");
        Some(if self.unwanted.is_empty() { any } else { format!("({any}) NOT ({})", self.unwanted.iter().map(Term::expr).collect::<Vec<_>>().join(" OR ")) })
    }

    /// Looks for words of the books near each word that is in none.
    fn corrected(&mut self, conn: &Connection) -> rusqlite::Result<Vec<Correction>> {
        let mut corrected = Vec::new();
        for term in &mut self.wanted {
            let [word] = term.words.as_slice() else { continue };
            let forgivable = word.chars().count() >= 4
                && word.chars().all(|c| c.is_ascii_alphabetic() || (c.is_alphabetic() && fold(&c.to_string()).trim().chars().eq([c]) && !fold(&c.to_string()).starts_with(' ')));
            if corrected.len() == MOST_CORRECTED || !forgivable || conn.query_row("SELECT 1 FROM text WHERE text MATCH ?1 LIMIT 1", [term.expr()], |_| Ok(())).optional()?.is_some() {
                continue;
            }
            let others = near(conn, word)?;
            if !others.is_empty() {
                corrected.push(Correction { typed: word.clone(), used: others.clone() });
                term.others = others;
            }
        }
        Ok(corrected)
    }
}

/// The three words of the books nearest to one that is in none, among those that begin with the same
/// two letters: a letter wrong, missing, added or swapped, two for a long word.
fn near(conn: &Connection, word: &str) -> rusqlite::Result<Vec<String>> {
    let allowed = if word.chars().count() >= 6 { 2 } else { 1 };
    let start: String = word.chars().take(2).collect();
    let mut found: Vec<(usize, i64, String)> = Vec::new();
    let mut stmt = conn.prepare("SELECT term, doc FROM terms WHERE term >= ?1 AND term < ?2")?;
    for row in stmt.query_map([start.clone(), format!("{start}\u{10FFFF}")], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
        let (term, parts) = row?;
        if term.chars().count().abs_diff(word.chars().count()) <= allowed {
            let distance = strsim::damerau_levenshtein(word, &term);
            if distance <= allowed {
                found.push((distance, -parts, term));
            }
        }
    }
    found.sort();
    Ok(found.into_iter().take(3).map(|(_, _, term)| term).collect())
}

// ---------------------------------------------------------------- The words of a text

/// The words of a text as the index has them, each with its place in the text.
struct Words {
    folded: String,
    /// In `folded`, then in the text.
    places: Vec<(std::ops::Range<usize>, std::ops::Range<usize>)>,
}

impl Words {
    fn of(text: &str) -> Words {
        let mut words = Words { folded: String::with_capacity(text.len()), places: Vec::with_capacity(text.len() / 6) };
        // the word being read: where it starts, in `folded` and in the text
        let mut open: Option<(usize, usize)> = None;
        let mut one = String::new();
        for (at, c) in text.char_indices() {
            if c.is_ascii_alphanumeric() {
                open.get_or_insert((words.folded.len(), at));
                words.folded.push(c.to_ascii_lowercase());
                continue;
            }
            if unseen(c) {
                continue;
            }
            if c.is_ascii() {
                words.close(&mut open, at);
                continue;
            }
            one.clear();
            one.push(c);
            let folded = fold(&one);
            // (a character of a script written without spaces is a word)
            if folded.starts_with(' ') && folded.trim().chars().any(char::is_alphanumeric) {
                words.close(&mut open, at);
                let from = words.folded.len();
                words.folded.push_str(folded.trim());
                words.places.push((from..words.folded.len(), at..at + c.len_utf8()));
                continue;
            }
            // (an accent apart from its letter is nothing, and goes on with the word)
            for part in folded.chars() {
                if part.is_alphanumeric() {
                    open.get_or_insert((words.folded.len(), at));
                    words.folded.push(part);
                } else {
                    // (a sign that is several, "½": each has the whole of it)
                    let end = if open.is_some_and(|(_, from)| from == at) { at + c.len_utf8() } else { at };
                    words.close(&mut open, end);
                }
            }
        }
        words.close(&mut open, text.len());
        words
    }

    fn close(&mut self, open: &mut Option<(usize, usize)>, end: usize) {
        if let Some((from, at)) = open.take() {
            self.places.push((from..self.folded.len(), at..end));
        }
    }

    fn get(&self, n: usize) -> Option<&str> {
        self.places.get(n).map(|(folded, _)| &self.folded[folded.clone()])
    }

    fn all(&self) -> impl Iterator<Item = &str> {
        self.places.iter().map(|(folded, _)| &self.folded[folded.clone()])
    }
}

/// How many words, from the one numbered `at`, are these terms one after the other.
fn follow(words: &Words, terms: &[Term], at: usize) -> Option<usize> {
    terms.iter().try_fold(0, |length, term| Some(length + term.is_at(words, at + length)?))
}

/// The place of a text where these terms follow each other as they were typed: what is before, all
/// of them, what is after. Nowhere, the place where the most of them are together, the first of
/// those: what is before, the first term there, what is after.
fn around(text: &str, terms: &[Term]) -> Option<(String, String, String)> {
    let words = Words::of(text);
    let all = (0..words.places.len()).find_map(|at| Some((at, follow(&words, terms, at).filter(|length| *length > 0)?)));
    let (at, length) = all.or_else(|| together(&words, terms))?;
    let (from, to) = (words.places[at].1.start, words.places[at + length - 1].1.end);
    let line = |text: &str| {
        text.chars().filter(|c| !unseen(*c)).map(|c| if c.is_whitespace() { ' ' } else { c }).fold(String::new(), |mut out, c| {
            if c != ' ' || !out.ends_with(' ') {
                out.push(c);
            }
            out
        })
    };
    // so many characters on each side, whole words
    let start = text[..from].char_indices().rev().nth(AROUND).map_or(0, |(at, c)| at + c.len_utf8());
    let start = if start == 0 { 0 } else { text[start..from].find(char::is_whitespace).map_or(start, |space| start + space) };
    let end = text[to..].char_indices().nth(AROUND).map_or(text.len(), |(at, _)| to + at);
    let end = if end == text.len() { end } else { text[to..end].rfind(char::is_whitespace).map_or(end, |space| to + space) };
    Some((line(&text[start..from]).trim_start().to_string(), line(&text[from..to]), line(&text[to..end]).trim_end().to_string()))
}

/// The first place where the most of these terms are together: which word, and how many, is the
/// first term there.
fn together(words: &Words, terms: &[Term]) -> Option<(usize, usize)> {
    // (each time one of them is found: which word, how many, which term)
    let mut found: Vec<(usize, usize, usize)> = Vec::new();
    for at in 0..words.places.len() {
        found.extend(terms.iter().enumerate().filter_map(|(n, term)| term.is_at(words, at).map(|length| (at, length, n))));
    }
    let mut best: Option<(usize, usize)> = None;
    for (n, (at, _, _)) in found.iter().enumerate() {
        let together: HashSet<usize> = found[n..].iter().take_while(|(next, _, _)| next - at < TOGETHER).map(|(_, _, term)| *term).collect();
        if best.is_none_or(|(most, _)| together.len() > most) {
            best = Some((together.len(), n));
        }
        if together.len() == terms.len() {
            break;
        }
    }
    let (at, length, _) = found[best?.1];
    Some((at, length))
}

// ---------------------------------------------------------------- Finding

/// A book found: the index's number of it and the library's, how many of its parts hold what is
/// looked for, the best of them.
#[derive(Clone, Debug)]
struct Hit {
    row: i64,
    id: i64,
    count: usize,
    best: Vec<i64>,
}

/// The last question answered, kept for its next pages: they go on with the same answer, whatever
/// is written to the index meanwhile.
struct Answered {
    query: String,
    filters: Filters,
    asked: Asked,
    corrected: Vec<Correction>,
    hits: Arc<Vec<Hit>>,
}

impl Texts {
    /// The books whose text answers, the best first, a page at a time (`PAGE`), with the best places
    /// of each. An index being made answers with what it has.
    pub fn find(&self, question: &TextQuestion, now: i64) -> AppResult<TextAnswer> {
        self.is_on()?;
        let _reading = self.shared.file.read().unwrap_or_else(PoisonError::into_inner);
        let Some(conn) = open_to_read(&self.shared.data)? else { return Ok(TextAnswer::default()) };
        let from = question.cursor.as_deref().and_then(|cursor| cursor.parse::<usize>().ok()).unwrap_or(0);
        let kept = held(&self.shared.answered)
            .as_ref()
            .filter(|kept| from > 0 && kept.query == question.query && kept.filters == question.filters)
            .map(|kept| (kept.asked.clone(), kept.corrected.clone(), kept.hits.clone()));
        let (asked, corrected, hits) = match kept {
            Some(kept) => kept,
            None => {
                let mut asked = asked(&question.query);
                let corrected = asked.corrected(&conn)?;
                let hits = Arc::new(self.hits(&conn, &asked, &question.filters, now)?);
                let kept = Answered { query: question.query.clone(), filters: question.filters.clone(), asked: asked.clone(), corrected: corrected.clone(), hits: hits.clone() };
                *held(&self.shared.answered) = Some(kept);
                (asked, corrected, hits)
            }
        };
        let page = &hits[from.min(hits.len())..(from + PAGE).min(hits.len())];
        let places = self.places(&conn, page, &asked)?;
        let books = page.iter().zip(places).map(|(hit, places)| TextFound { id: hit.id, more: hit.count - places.len().min(hit.count), places }).collect();
        let next = (from + PAGE < hits.len()).then(|| (from + PAGE).to_string());
        Ok(TextAnswer { books, total: hits.len(), next, corrected })
    }

    /// The places of one book (its number in the library), in the book's order, `MOST_PLACES` at most.
    pub fn places_of(&self, id: i64, query: &str) -> AppResult<Vec<TextPlace>> {
        self.is_on()?;
        let _reading = self.shared.file.read().unwrap_or_else(PoisonError::into_inner);
        let (Some(conn), Some(uuid)) = (open_to_read(&self.shared.data)?, index::card_id_of(&self.shared.data, id)?) else { return Ok(Vec::new()) };
        let mut asked = asked(query);
        asked.corrected(&conn)?;
        let row: Option<i64> = conn.query_row("SELECT id FROM books WHERE uuid = ?1", [uuid], |r| r.get(0)).optional()?;
        let (Some(row), Some(expr)) = (row, asked.expr()) else { return Ok(Vec::new()) };
        let mut first = conn.prepare("SELECT rowid FROM text WHERE text MATCH ?1 AND rowid >= ?2 AND rowid < ?3 ORDER BY rowid LIMIT ?4")?;
        let mut first = |expr: &str| first.query_map(params![expr, row << PART_BITS, (row + 1) << PART_BITS, MOST_PLACES as i64], |r| r.get(0))?.collect::<Result<Vec<i64>, _>>();
        // (those that hold the sentence are never the ones left out)
        let mut best = asked.sentence().map(|sentence| first(&sentence)).transpose()?.unwrap_or_default();
        let others: Vec<i64> = first(&expr)?.into_iter().filter(|part| !best.contains(part)).collect();
        best.extend(others);
        best.truncate(MOST_PLACES);
        best.sort_unstable();
        Ok(self.places(&conn, &[Hit { row, id, count: best.len(), best }], &asked)?.pop().unwrap_or_default())
    }

    fn is_on(&self) -> AppResult<()> {
        if held(&self.shared.run).on { Ok(()) } else { Err(AppError::new("textOff", "")) }
    }

    fn hits(&self, conn: &Connection, asked: &Asked, filters: &Filters, now: i64) -> AppResult<Vec<Hit>> {
        let Some(expr) = asked.expr() else { return Ok(Vec::new()) };
        let allowed: Option<HashSet<i64>> = if *filters == Filters::default() {
            None
        } else {
            let library = crate::library_folder(&self.shared.data)?;
            Some(find::find(&self.shared.data, Some(&library), "", filters, now)?.ids.into_iter().collect())
        };
        let numbers = self.numbers(conn)?;
        let ranked = conn.query_row("SELECT count(*) FROM (SELECT 1 FROM text WHERE text MATCH ?1 LIMIT ?2)", params![expr, RANKED as i64 + 1], |r| r.get::<_, i64>(0))? <= RANKED as i64;
        // the parts that hold the words as they were typed, one after the other, come first
        let whole: HashSet<i64> = match asked.sentence() {
            Some(sentence) => conn.prepare("SELECT rowid FROM text WHERE text MATCH ?1")?.query_map([sentence], |r| r.get(0))?.collect::<Result<_, _>>()?,
            None => HashSet::new(),
        };
        // (whether its words are apart, then its score: the least is the best)
        type Rank = (bool, f64);
        let least = |a: &Rank, b: &Rank| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1));
        let mut books: HashMap<i64, (Hit, Vec<(Rank, i64)>)> = HashMap::new();
        let mut stmt = conn.prepare(if ranked { "SELECT rowid, bm25(text) FROM text WHERE text MATCH ?1" } else { "SELECT rowid, 0.0 FROM text WHERE text MATCH ?1" })?;
        let mut rows = stmt.query([&expr])?;
        while let Some(found) = rows.next()? {
            let (part, score): (i64, f64) = (found.get(0)?, found.get(1)?);
            let row = part >> PART_BITS;
            // (a book gone from the library is not answered, though the index may still hold it)
            let Some(id) = numbers.get(&row).copied().filter(|id| allowed.as_ref().is_none_or(|allowed| allowed.contains(id))) else { continue };
            let (hit, best) = books.entry(row).or_insert_with(|| (Hit { row, id, count: 0, best: Vec::new() }, Vec::with_capacity(SHOWN + 1)));
            hit.count += 1;
            // (the parts come in the book's order: of two as good, the first stays first)
            let rank = (!whole.contains(&part), score);
            let at = best.partition_point(|(other, _)| least(other, &rank).is_le());
            if at < SHOWN {
                best.insert(at, (rank, part));
                best.truncate(SHOWN);
            }
        }
        let mut books: Vec<(Hit, Vec<(Rank, i64)>)> = books.into_values().collect();
        books.sort_by(|(a, best_a), (b, best_b)| least(&best_a[0].0, &best_b[0].0).then(b.count.cmp(&a.count)).then(a.id.cmp(&b.id)));
        Ok(books.into_iter().map(|(hit, best)| Hit { best: best.into_iter().map(|(_, part)| part).collect(), ..hit }).collect())
    }

    /// The library's number of each book of the index that is in the library.
    fn numbers(&self, conn: &Connection) -> AppResult<Arc<HashMap<i64, i64>>> {
        let of = (index::writes(), self.shared.writes.load(Ordering::Acquire));
        let mut kept = held(&self.shared.numbers);
        if let Some(numbers) = kept.as_ref().filter(|kept| kept.of == of) {
            return Ok(numbers.ids.clone());
        }
        let by_uuid = index::ids_by_uuid(&self.shared.data)?;
        let mut stmt = conn.prepare("SELECT id, uuid FROM books WHERE parts > 0")?;
        let mut ids = HashMap::with_capacity(by_uuid.len());
        let mut gone = false;
        for row in stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
            let (row, uuid) = row?;
            match by_uuid.get(&uuid) {
                Some(id) => _ = ids.insert(row, *id),
                None => gone = true,
            }
        }
        // (a book removed in the window is told by nobody: it leaves the index now)
        if gone {
            self.library_changed();
        }
        let ids = Arc::new(ids);
        *kept = Some(Numbers { of, ids: ids.clone() });
        Ok(ids)
    }

    /// The best places of each of these books, their words read again from their files.
    fn places(&self, conn: &Connection, hits: &[Hit], asked: &Asked) -> AppResult<Vec<Vec<TextPlace>>> {
        struct Book {
            uuid: String,
            file: Option<PathBuf>,
            places: Vec<(TextPlace, Reach)>,
        }
        let library = crate::library_folder(&self.shared.data)?;
        let mut about = conn.prepare("SELECT file, format, uuid FROM books WHERE id = ?1")?;
        let mut part = conn.prepare("SELECT name, href, start, reach_from, reach_to FROM parts WHERE id = ?1")?;
        let mut books = Vec::with_capacity(hits.len());
        for hit in hits {
            let (file, format, uuid): (String, String, String) = about.query_row([hit.row], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?.unwrap_or_default();
            let folder = index::by_id(&self.shared.data, hit.id)?.map(|location| library.join(location.folder));
            let mut places = Vec::with_capacity(hit.best.len());
            for id in &hit.best {
                let place = |r: &rusqlite::Row| {
                    let empty = String::new;
                    let place =
                        TextPlace { format: format.clone(), part: id - (hit.row << PART_BITS), name: r.get(0)?, href: r.get(1)?, fraction: r.get(2)?, before: empty(), found: empty(), after: empty() };
                    Ok((place, (r.get(3)?, r.get(4)?)))
                };
                // (none: written again since the first page of this answer)
                places.extend(part.query_row([id], place).optional()?);
            }
            books.push(Book { uuid, file: folder.and_then(|folder| own_file(&folder, &file)), places });
        }
        let fill = |book: &Book| -> Vec<TextPlace> {
            let reaches: Vec<Reach> = book.places.iter().map(|(_, reach)| *reach).collect();
            let texts = book.file.as_deref().and_then(|file| {
                // (whoever renames or removes this book waits for its file to be let go of; a book
                // being converted is not waited for: its places are said without their words)
                let _held = lock::hold_within([lock::book(&book.uuid)], PATIENCE)?;
                fs::metadata(file).ok().filter(|about| !elsewhere(about))?;
                std::panic::catch_unwind(|| bookfile::reread(file, &reaches)).ok()
            });
            let mut texts = texts.unwrap_or_default().into_iter().chain(std::iter::repeat(None));
            book.places
                .iter()
                .map(|(place, _)| match texts.next().flatten().and_then(|text| around(&text, &asked.wanted)) {
                    Some((before, found, after)) => TextPlace { before, found, after, ..place.clone() },
                    None => place.clone(),
                })
                .collect()
        };
        // (threads of their own: one of rayon's may be lent to who holds the lock it would wait for)
        let next = AtomicUsize::new(0);
        let filled: Vec<Mutex<Vec<TextPlace>>> = books.iter().map(|_| Mutex::default()).collect();
        std::thread::scope(|threads| {
            for _ in 0..books.len().min(std::thread::available_parallelism().map_or(1, |n| n.get())).min(8) {
                threads.spawn(|| {
                    while let Some((n, book)) = Some(next.fetch_add(1, Ordering::Relaxed)).and_then(|n| Some((n, books.get(n)?))) {
                        *held(&filled[n]) = fill(book);
                    }
                });
            }
        });
        Ok(filled.into_iter().map(|places| places.into_inner().unwrap_or_else(PoisonError::into_inner)).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folder::{self, add, edit};
    use std::collections::BTreeMap;
    use std::io::Write;

    const AT_ONCE: Pace = Pace { opening: Duration::ZERO, settles: Duration::ZERO, readers: 2 };

    /// A library of its own, in the temporary folder.
    struct Place {
        tmp: PathBuf,
        library: PathBuf,
        data: PathBuf,
    }

    impl Place {
        fn new(name: &str) -> Place {
            let tmp = std::env::temp_dir().join(format!("armarius-text-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&tmp);
            let place = Place { library: tmp.join("library"), data: tmp.join("data"), tmp };
            fs::create_dir_all(place.tmp.join("inbox")).unwrap();
            folder::open(&place.data, &place.library, 0).unwrap();
            place
        }

        /// Adds a book of these chapters: a name and the words.
        fn book(&self, title: &str, language: &str, chapters: &[(&str, &str)]) {
            let path = self.tmp.join("inbox").join(format!("{title}.epub"));
            write_book(&path, title, language, chapters);
            self.file(&path);
        }

        fn file(&self, path: &Path) {
            let report = add::add(&self.library, &self.data, std::slice::from_ref(&path.to_path_buf()), 0, |_, _| {}).unwrap();
            assert_eq!(report.added.len(), 1, "{}", path.display());
        }

        fn id(&self, title: &str) -> i64 {
            index::load(&self.data).unwrap().iter().find(|book| book.title == title).unwrap_or_else(|| panic!("no book {title}")).id
        }

        fn folder(&self, title: &str) -> PathBuf {
            self.library.join(index::by_id(&self.data, self.id(title)).unwrap().unwrap().folder)
        }

        fn texts(&self) -> Texts {
            Texts::new(self.data.clone(), AT_ONCE, |_| {})
        }

        /// The index turned on and made.
        fn made(&self) -> Texts {
            let texts = self.texts();
            texts.turn(true).unwrap();
            texts.wait();
            assert_eq!(texts.now().state, State::Ready);
            texts
        }

        /// The index's own number of a book: another one once it is read again.
        fn row(&self, title: &str) -> i64 {
            let uuid = index::card_id_of(&self.data, self.id(title)).unwrap().unwrap();
            open_to_read(&self.data).unwrap().unwrap().query_row("SELECT id FROM books WHERE uuid = ?1", [uuid], |r| r.get(0)).unwrap()
        }
    }

    impl Drop for Place {
        fn drop(&mut self) {
            index::close(&self.data);
            let _ = fs::remove_dir_all(&self.tmp);
        }
    }

    fn write_book(path: &Path, title: &str, language: &str, chapters: &[(&str, &str)]) {
        let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
        let mut file = |name: &str, text: &str| {
            zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        };
        file("mimetype", "application/epub+zip");
        file(
            "META-INF/container.xml",
            r#"<?xml version="1.0"?><container xmlns="urn:oasis:names:tc:opendocument:xmlns:container" version="1.0"><rootfiles><rootfile full-path="content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#,
        );
        let items: String = (0..chapters.len()).map(|n| format!(r#"<item id="c{n}" href="c{n}.xhtml" media-type="application/xhtml+xml"/>"#)).collect();
        let spine: String = (0..chapters.len()).map(|n| format!(r#"<itemref idref="c{n}"/>"#)).collect();
        file(
            "content.opf",
            &format!(
                r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{title}</dc:title><dc:creator>Ann Author</dc:creator><dc:language>{language}</dc:language></metadata><manifest>{items}</manifest><spine>{spine}</spine></package>"#
            ),
        );
        for (n, (name, words)) in chapters.iter().enumerate() {
            file(&format!("c{n}.xhtml"), &format!("<html><head><title>x</title></head><body><h1>{name}</h1><p>{words}</p></body></html>"));
        }
        zip.finish().unwrap();
    }

    fn question(query: &str) -> TextQuestion {
        TextQuestion { query: query.into(), ..TextQuestion::default() }
    }

    /// What is found: the books' numbers, and the names of their places.
    fn found(texts: &Texts, query: &str) -> Vec<(i64, Vec<String>)> {
        let answer = texts.find(&question(query), 0).unwrap();
        assert_eq!(answer.total, answer.books.len());
        answer.books.into_iter().map(|book| (book.id, book.places.into_iter().map(|place| place.name.unwrap_or_default()).collect())).collect()
    }

    /// Every file of a folder: its date and what it holds.
    fn files_of(dir: &Path, all: &mut BTreeMap<PathBuf, (std::time::SystemTime, Vec<u8>)>) {
        for entry in fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                all.insert(path.clone(), (std::time::UNIX_EPOCH, Vec::new()));
                files_of(&path, all);
            } else {
                all.insert(path.clone(), (entry.metadata().unwrap().modified().unwrap(), fs::read(&path).unwrap()));
            }
        }
    }

    #[test]
    fn what_is_typed_is_read() {
        let term = |words: &[&str], begins| Term { words: words.iter().map(|word| word.to_string()).collect(), begins, others: Vec::new() };
        let read = asked("Le \"Vieux Pont\" -Été phare");
        assert_eq!(read.wanted, [term(&["le"], false), term(&["vieux", "pont"], false), term(&["phare"], true)]);
        assert_eq!(read.unwanted, [term(&["ete"], false)]);
        assert_eq!(read.expr().unwrap(), r#"("le" AND "vieux pont" AND "phare"*) NOT ("ete")"#);
        // the word is ended, or too short to be a beginning; a word with a sign in it is a phrase
        assert_eq!(asked("phare ").wanted, [term(&["phare"], false)]);
        assert_eq!(asked("ph").wanted, [term(&["ph"], false)]);
        assert_eq!(asked("l'été ").wanted, [term(&["l", "ete"], false)]);
        assert_eq!(asked("cerf-volant ").wanted, [term(&["cerf", "volant"], false)]);
        // a quote left open, others than the straight ones; signs alone say nothing
        assert_eq!(asked("«vieux pont").wanted, [term(&["vieux", "pont"], false)]);
        for nothing in ["", "  ", "-", "--", "\"\"", "\"", "!? -", "* AND ("] {
            assert!(asked(nothing).wanted.iter().all(|term| term.words == ["and"]), "{nothing}");
        }
        // only what is not wanted: nothing is asked
        assert_eq!(asked("-phare").expr(), None);
        // whatever is typed is a question the table understands
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE VIRTUAL TABLE text USING fts5(words, content = '', contentless_delete = 1, tokenize = 'unicode61 remove_diacritics 0')").unwrap();
        for typed in ["NEAR(a b)", "words : x", "^a*", "a OR", "'; DROP", "海の\"本\"-が", "c++ \"a\"\"b\"", "\u{0}x", "🙂 smile", "-\"a b\" c"] {
            if let Some(expr) = asked(typed).expr() {
                conn.prepare("SELECT rowid FROM text WHERE text MATCH ?1")
                    .unwrap()
                    .query_map([&expr], |r| r.get::<_, i64>(0))
                    .unwrap()
                    .for_each(|row| assert!(row.is_ok(), "{typed}: {expr}: {row:?}"));
            }
        }
    }

    #[test]
    fn the_words_of_a_text_are_those_of_the_index() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE VIRTUAL TABLE text USING fts5(words, content = '', contentless_delete = 1, tokenize = 'unicode61 remove_diacritics 0');
             CREATE VIRTUAL TABLE every USING fts5vocab(text, 'instance');",
        )
        .unwrap();
        let texts = [
            "L’Été, l'œuvre d'ÉMILE — “n° 5”; naïve co\u{AD}operation, 3,14 et x² ½.",
            "e\u{301}te\u{301} O\u{308}l Straße ĲSSEL ﬁn Æsir",
            "海の本を読む。東京2020年 ภาษาไทย 한국어 책",
            "Он сказал: «Привет, Ёлка!» και η Αθήνα ΣΟΦΟΣ",
            "עברית וגם العربية؟ हिन्दी में किताब",
            "a_b c-d e.g. 100% €5 🙂ok\u{200B}zero\u{FEFF}width",
        ];
        for (n, text) in texts.iter().enumerate() {
            let rowid = n as i64 + 1;
            conn.execute("INSERT INTO text (rowid, words) VALUES (?1, ?2)", params![rowid, folded(text)]).unwrap();
            let kept: Vec<String> = conn.prepare("SELECT term FROM every WHERE doc = ?1 ORDER BY offset").unwrap().query_map([rowid], |r| r.get(0)).unwrap().collect::<Result<_, _>>().unwrap();
            let words = Words::of(text);
            assert_eq!(words.all().collect::<Vec<_>>(), kept, "{text}");
            // and each is where it is said to be
            for (word, (_, at)) in words.all().zip(&words.places) {
                assert!(folded(&text[at.clone()]).contains(word), "{word}: {}", &text[at.clone()]);
            }
        }
    }

    #[test]
    fn the_words_around_read_as_in_the_book() {
        let terms = |typed: &str| asked(typed).wanted;
        let read = |text: &str, typed: &str| around(text, &terms(typed));
        let said = |before: &str, found: &str, after: &str| Some((before.to_string(), found.to_string(), after.to_string()));
        assert_eq!(read("The keeper lit\nthe old  Lamp, and slept.", "lamp "), said("The keeper lit the old ", "Lamp", ", and slept."));
        assert_eq!(read("Un phare. Le Vieux\u{A0}Pont s’écroule.", "\"vieux pont\""), said("Un phare. Le ", "Vieux Pont", " s’écroule."));
        assert_eq!(read("Les lam\u{AD}pes brillent.", "lamp"), said("Les ", "lampes", " brillent."));
        assert_eq!(read("我喜欢海边的房子", "海"), said("我喜欢", "海", "边的房子"));
        assert_eq!(read("Nothing of it.", "lamp"), None);
        assert_eq!(read("", "lamp"), None);
        // the place where they are together, not the first of each
        let far = format!("A lamp. {} The keeper and his lamp again.", "word ".repeat(60));
        let (before, found, after) = read(&far, "keeper lamp ").unwrap();
        assert!(before.ends_with("word The ") && found == "keeper" && after == " and his lamp again.", "{before}|{found}|{after}");
        // so much on each side, in whole words
        assert!(before.chars().count() <= AROUND && before.trim_start().starts_with("word"), "{before}");
        // words found nowhere, looked for as others
        let mut wrong = terms("keper ");
        wrong[0].others = vec!["keeper".into()];
        assert_eq!(around("The keeper.", &wrong), said("The ", "keeper", "."));
    }

    #[test]
    fn words_typed_as_they_follow_each_other_are_marked_together() {
        let terms = |typed: &str| asked(typed).wanted;
        let read = |text: &str, typed: &str| around(text, &terms(typed));
        let said = |before: &str, found: &str, after: &str| Some((before.to_string(), found.to_string(), after.to_string()));
        // what the maintainer saw: "the" marked, two words before the sentence itself
        let gont = "Through the Mist, the Island of\nGont, a single mountain.";
        assert_eq!(read(gont, "The Island of Gont "), said("Through the Mist, ", "the Island of Gont", ", a single mountain."));
        // the last word only begun; a word with a sign in it; signs between the words
        assert_eq!(read(gont, "the island of gon"), said("Through the Mist, ", "the Island of Gont", ", a single mountain."));
        assert_eq!(read("L'été. Un jour d’été : le cerf-volant monte.", "été le cerf-volant "), said("L'été. Un jour d’", "été : le cerf-volant", " monte."));
        assert_eq!(read("他走了。我喜欢海边的房子", "喜欢 海边"), said("他走了。我", "喜欢海边", "的房子"));
        // wherever it is, though the words stand nearer to the beginning in another order
        let far = format!("Of Gont, the island. {} He saw the island of Gont.", "word ".repeat(300));
        let (_, found, after) = read(&far, "the island of gont ").unwrap();
        assert_eq!((found.as_str(), after.as_str()), ("the island of Gont", "."));
        // in another order only: as before, the first of them where they are together
        assert_eq!(read("Of Gont, the island.", "the island of gont "), said("", "Of", " Gont, the island."));
        // a phrase and a word; a word read as another
        assert_eq!(read("An old lamp, lit. The keeper's old lamp.", "keeper's \"old lamp\""), said("An old lamp, lit. The ", "keeper's old lamp", "."));
        let mut wrong = terms("the keper slept ");
        wrong[1].others = vec!["keeper".into()];
        assert_eq!(around("The lamp. The keeper slept.", &wrong), said("The lamp. ", "The keeper slept", "."));
    }

    #[test]
    fn the_parts_that_hold_the_sentence_come_before_those_that_hold_its_words() {
        let place = Place::new("sentence");
        // (shorter and fuller of the words, these would come first by relevance)
        let apart = "Gont, island of the sea. Of Gont, the island: the island, Gont of Gont.";
        let long = format!("{} He sailed to the island of Gont at last. {}", "Rain fell. ".repeat(200), "Rain fell. ".repeat(200));
        place.book("Words", "en", &[("One", apart), ("Two", apart)]);
        place.book("Sentence", "en", &[("One", apart), ("Two", apart), ("Three", apart), ("Four", &long)]);
        let texts = place.made();
        let (words, sentence) = (place.id("Words"), place.id("Sentence"));
        let answer = |typed: &str| texts.find(&question(typed), 0).unwrap();
        for typed in ["the island of gont ", "the island of gon"] {
            let found = answer(typed);
            assert_eq!(found.books.iter().map(|book| book.id).collect::<Vec<_>>(), [sentence, words], "{typed}");
            assert_eq!((found.books[0].places[0].name.as_deref(), found.books[0].places[0].found.as_str()), (Some("Four"), "the island of Gont"));
            // none is lost by it
            assert_eq!((found.books[0].places.len(), found.books[0].more, found.books[1].places.len()), (3, 1, 2));
        }
        // a word wrong in the sentence
        let found = answer("the islnd of gont ");
        assert_eq!((found.books[0].id, found.books[0].places[0].found.as_str()), (sentence, "the island of Gont"));
        // a word left out leaves the part out, whatever it holds
        let found = answer("the island of gont -sailed ");
        assert!(found.books.iter().all(|book| book.places.iter().all(|place| place.found != "the island of Gont")), "{found:?}");
        assert_eq!(found.total, 2);

        // every place of one book: in its order, and the sentence is among them however many there are
        let many: Vec<(String, &str)> = (0..60).map(|n| (format!("Chapter {n}"), if n == 57 { long.as_str() } else { apart })).collect();
        place.book("Many", "en", &many.iter().map(|(name, words)| (name.as_str(), *words)).collect::<Vec<_>>());
        texts.library_changed();
        texts.wait();
        let places = texts.places_of(place.id("Many"), "the island of gont ").unwrap();
        assert_eq!(places.len(), MOST_PLACES);
        assert!(places.windows(2).all(|two| two[0].part < two[1].part));
        assert_eq!(places.iter().filter(|place| place.found == "the island of Gont").map(|place| place.part).collect::<Vec<_>>(), [57]);
    }

    #[test]
    fn a_sentence_is_found_over_the_end_of_a_line() {
        let place = Place::new("lines");
        // the page of the maintainer's own file, as calibre and Kobo write it
        let page = r#"<span class="bold"><span class="koboSpan" id="kobo.1.1">THE BLAST OF LASERS</span></span><br class="calibre2"/><span class="calibre1"><span class="koboSpan" id="kobo.1.2">FILLS EVERY PAGE,</span></span>"#;
        place.book("Lasers", "en", &[("One", page)]);
        let texts = place.made();
        let found = texts.find(&question("THE BLAST OF LASERS FILLS EVERY"), 0).unwrap();
        assert_eq!(found.total, 1);
        assert_eq!(found.books[0].places[0].found, "THE BLAST OF LASERS FILLS EVERY");
    }

    #[test]
    fn a_word_is_found_in_the_chapter_that_holds_it() {
        let place = Place::new("found");
        place.book(
            "The Lamp",
            "en",
            &[("One", "The keeper climbed the stairs, slowly."), ("Two", "At midnight the lighthouse went dark."), ("Three", "The keeper lit the old lamp of the lighthouse; the lamp smoked.")],
        );
        place.book("Le Phare", "fr", &[("Un", "L’Été, le gardien dormait près du phare."), ("Deux", "Un vieux pont, une lampe, un gardien.")]);
        place.book("海边", "zh", &[("一", "我喜欢海边的房子。"), ("二", "他读书。")]);
        let texts = place.made();
        let (lamp, phare, sea) = (place.id("The Lamp"), place.id("Le Phare"), place.id("海边"));
        let names = |names: &[&str]| names.iter().map(|name| name.to_string()).collect::<Vec<_>>();

        // a word, in the chapter that holds it and in no other
        assert_eq!(found(&texts, "midnight "), [(lamp, names(&["Two"]))]);
        // two words: a chapter that holds both
        assert_eq!(found(&texts, "keeper lighthouse "), [(lamp, names(&["Three"]))]);
        assert_eq!(found(&texts, "midnight keeper "), []);
        // a phrase, in its order
        assert_eq!(found(&texts, "\"old lamp\""), [(lamp, names(&["Three"]))]);
        assert_eq!(found(&texts, "\"lamp old\""), []);
        // a word not wanted, a phrase not wanted
        assert_eq!(found(&texts, "keeper -lamp "), [(lamp, names(&["One"]))]);
        assert_eq!(found(&texts, "gardien -\"vieux pont\""), [(phare, names(&["Un"]))]);
        // accents and capitals
        assert_eq!(found(&texts, "ete "), [(phare, names(&["Un"]))]);
        assert_eq!(found(&texts, "ÉTÉ "), found(&texts, "ete "));
        // one character of a script written without spaces
        assert_eq!(found(&texts, "海"), [(sea, names(&["一"]))]);
        assert_eq!(found(&texts, "书"), [(sea, names(&["二"]))]);
        // the word being typed, by its beginning; ended, it is that word
        assert_eq!(found(&texts, "lighth").len(), 1);
        assert_eq!(found(&texts, "light "), []);
        assert_eq!(found(&texts, "-lamp"), []);

        // the words around, where the reader opens, and the best place first
        let answer = texts.find(&question("lamp "), 0).unwrap();
        let place_found = &answer.books[0].places[0];
        assert_eq!((place_found.format.as_str(), place_found.part, place_found.href.as_deref()), ("EPUB", 2, Some("c2.xhtml")));
        assert_eq!((place_found.before.as_str(), place_found.found.as_str(), place_found.after.as_str()), ("Three The keeper lit the old ", "lamp", " of the lighthouse; the lamp smoked."));
        assert!(place_found.fraction > 0.5 && place_found.fraction < 1.0);
        assert_eq!((answer.books[0].more, answer.total, answer.next), (0, 1, None));

        // a filter crossed: the French books alone, then none
        let only = |languages: &[&str]| TextQuestion { filters: Filters { languages: names(languages), ..Filters::default() }, ..question("lam") };
        assert_eq!(texts.find(&question("lam"), 0).unwrap().total, 2);
        assert_eq!(texts.find(&only(&["fr"]), 0).unwrap().books.iter().map(|book| book.id).collect::<Vec<_>>(), [phare]);
        assert_eq!(texts.find(&only(&["zh"]), 0).unwrap().total, 0);

        // a word with a wrong letter
        let answer = texts.find(&question("lighthuose "), 0).unwrap();
        assert_eq!((answer.total, &answer.corrected), (1, &vec![Correction { typed: "lighthuose".into(), used: vec!["lighthouse".into()] }]));
        assert_eq!(answer.books[0].places[0].found, "lighthouse");
        assert!(texts.find(&question("zzzzzz "), 0).unwrap().corrected.is_empty());

        // every place of one book, in its order
        let places = texts.places_of(lamp, "keeper ").unwrap();
        assert_eq!(places.iter().map(|place| place.name.as_deref().unwrap()).collect::<Vec<_>>(), ["One", "Three"]);
        assert_eq!(texts.places_of(phare, "keeper ").unwrap(), []);
        assert_eq!(texts.places_of(9_999, "keeper ").unwrap(), []);

        // the book's file gone since: the place is still said, without its words
        fs::remove_file(fs::read_dir(place.folder("The Lamp")).unwrap().flatten().map(|entry| entry.path()).find(|path| path.extension().is_some_and(|end| end == "epub")).unwrap()).unwrap();
        let bare = &texts.find(&question("midnight "), 0).unwrap().books[0].places[0];
        assert_eq!((bare.name.as_deref(), bare.before.as_str(), bare.found.as_str(), bare.after.as_str()), (Some("Two"), "", "", ""));
    }

    #[test]
    fn many_books_come_a_page_at_a_time() {
        let place = Place::new("pages");
        let chapters: Vec<(String, String)> = (0..60).map(|n| (format!("Chapter {n}"), format!("The harbour, number {n}."))).collect();
        let chapters: Vec<(&str, &str)> = chapters.iter().map(|(name, words)| (name.as_str(), words.as_str())).collect();
        place.book("Long", "en", &chapters);
        for n in 0..29 {
            place.book(&format!("Short {n}"), "en", &[("One", &format!("Story {n} of a harbour far away."))]);
        }
        let texts = place.made();
        let mut seen = HashSet::new();
        let mut asked = question("harbour ");
        let first = texts.find(&asked, 0).unwrap();
        assert_eq!((first.books.len(), first.total), (PAGE, 30));
        seen.extend(first.books.iter().map(|book| book.id));
        // a book leaves the library between two pages: they go on with the same answer
        fs::remove_dir_all(place.folder("Short 3")).unwrap();
        index::scan(&place.library, &place.data, |_, _| {}).unwrap();
        texts.library_changed();
        texts.wait();
        asked.cursor = first.next;
        let second = texts.find(&asked, 0).unwrap();
        assert_eq!((second.books.len(), second.total, &second.next), (5, 30, &None));
        seen.extend(second.books.iter().map(|book| book.id));
        assert_eq!(seen.len(), 30);
        // three places of a book, and how many others
        let every: Vec<TextFound> = first.books.into_iter().chain(second.books).collect();
        let long = every.iter().find(|book| book.id == place.id("Long")).unwrap();
        assert_eq!((long.places.len(), long.more), (SHOWN, 57));
        assert_eq!(texts.places_of(long.id, "harbour ").unwrap().len(), MOST_PLACES);
        // asked anew, without that book; a cursor that is not one, or too far, is no fault
        assert_eq!(texts.find(&question("harbour "), 0).unwrap().total, 29);
        assert_eq!(texts.find(&TextQuestion { cursor: Some("x".into()), ..question("harbour ") }, 0).unwrap().books.len(), PAGE);
        assert_eq!(texts.find(&TextQuestion { cursor: Some("4000".into()), ..question("harbour ") }, 0).unwrap().books.len(), 0);
    }

    #[test]
    fn the_index_follows_the_library_and_writes_nothing_there() {
        let place = Place::new("follows");
        for (title, words) in [("Kept", "a harbour"), ("Changed", "a mountain"), ("Renamed", "a desert"), ("Gone", "an island")] {
            place.book(title, "en", &[("One", words)]);
        }
        let mut before = BTreeMap::new();
        files_of(&place.library, &mut before);
        let texts = place.made();
        assert_eq!(found(&texts, "island ").len(), 1);
        let mut after = BTreeMap::new();
        files_of(&place.library, &mut after);
        assert!(before == after, "something was written in the library");
        assert!(text_index_path(&place.data).is_file());

        // a card changed: the book is not read again. A book gone: it leaves the index. A book added
        let rows = [place.row("Kept"), place.row("Renamed")];
        let renamed = edit::Edit { title: "Renamed again".into(), authors: vec!["Ann Author".into()], languages: vec!["en".into()], ..edit::Edit::default() };
        edit::update(&place.library, &place.data, place.id("Renamed"), &renamed, 1).unwrap();
        fs::remove_dir_all(place.folder("Gone")).unwrap();
        index::scan(&place.library, &place.data, |_, _| {}).unwrap();
        // (it is not answered already, before the index is brought in line)
        assert_eq!(found(&texts, "island "), []);
        // (and that search alone has it leave)
        texts.wait();
        let held = || open_to_read(&place.data).unwrap().unwrap().query_row("SELECT count(*) FROM text WHERE text MATCH 'island'", [], |r| r.get::<_, i64>(0)).unwrap();
        assert_eq!((held(), texts.now().done), (0, 3));
        place.book("Added", "en", &[("One", "a waterfall")]);
        texts.library_changed();
        texts.wait();
        assert_eq!([place.row("Kept"), place.row("Renamed again")], rows);
        assert_eq!((found(&texts, "desert ").len(), found(&texts, "waterfall ").len()), (1, 1));
        // (its file has another name now: its words are read there)
        assert_eq!(texts.find(&question("desert "), 0).unwrap().books[0].places[0].found, "desert");
        assert_eq!((texts.now().done, texts.now().books), (4, 4));

        // a file replaced by hand, its card as it was: seen when Armarius opens
        let file = fs::read_dir(place.folder("Changed")).unwrap().flatten().map(|entry| entry.path()).find(|path| path.extension().is_some_and(|end| end == "epub")).unwrap();
        write_book(&file, "Changed", "en", &[("One", "a glacier and its long moraine")]);
        let texts = place.texts();
        texts.open(true, false);
        texts.wait();
        assert_eq!((found(&texts, "mountain ").len(), found(&texts, "glacier ").len()), (0, 1));
        assert_eq!(place.row("Kept"), rows[0]);
    }

    #[test]
    fn the_work_stops_and_is_taken_up() {
        let place = Place::new("stops");
        for n in 0..30 {
            place.book(&format!("Book {n}"), "en", &[("One", &format!("The harbour, story {n}."))]);
        }
        let mut books = index::load(&place.data).unwrap();
        books.sort_by_key(|book| book.id);
        // (a book in the middle is held by someone else: the work waits there)
        let held_book = lock::hold([lock::book(books[15].uuid.as_deref().unwrap())]);
        let texts = Texts::new(place.data.clone(), Pace { readers: 1, ..AT_ONCE }, |_| {});
        assert_eq!(texts.turn(true).unwrap().state, State::Making);
        while texts.now().done < 15 {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!((texts.now().state, texts.now().done, texts.now().books), (State::Making, 15, 30));
        assert_eq!(texts.pause(true).state, State::Stopped);
        drop(held_book);
        texts.wait();
        let stopped = texts.now();
        assert_eq!(stopped.state, State::Stopped);
        assert!((15..=17).contains(&stopped.done), "{}", stopped.done);
        // it answers with what it has, and a library that changes does not wake it
        assert_eq!(texts.find(&question("harbour "), 0).unwrap().total, stopped.done);
        texts.library_changed();
        texts.wait();
        assert_eq!(texts.now().done, stopped.done);
        // Armarius closed and opened, still stopped; then taken up: no book is read twice
        let row = place.row("Book 0");
        let texts = place.texts();
        texts.open(true, true);
        assert_eq!((texts.now().state, texts.now().done), (State::Stopped, stopped.done));
        texts.pause(false);
        texts.wait();
        assert_eq!((texts.now().state, texts.now().done, place.row("Book 0")), (State::Ready, 30, row));
        assert_eq!(texts.find(&question("harbour "), 0).unwrap().total, 30);
    }

    #[test]
    fn turned_off_it_answers_nothing_and_leaves_no_file() {
        let place = Place::new("off");
        place.book("The Lamp", "en", &[("One", "a harbour")]);
        let told = Arc::new(Mutex::new(Vec::new()));
        let hears = told.clone();
        let texts = Texts::new(place.data.clone(), AT_ONCE, move |now| hears.lock().unwrap().push(now.state));
        let off = |error: AppError| assert_eq!(error.code, "textOff");
        off(texts.find(&question("harbour "), 0).unwrap_err());
        off(texts.places_of(1, "harbour ").unwrap_err());
        // never turned on: nothing is made, whatever happens; what it would weigh is said
        texts.open(false, false);
        texts.library_changed();
        texts.pause(false);
        texts.wait();
        let now = texts.now();
        assert_eq!((now.on, now.state, now.books, now.done, now.bytes), (false, State::Off, 1, 0, 0));
        assert!(now.guess_bytes > 0 && now.guess_seconds > 0);
        assert!(!text_index_path(&place.data).exists());

        texts.turn(true).unwrap();
        texts.wait();
        assert!(texts.now().bytes > 0 && texts.now().guess_bytes == 0);
        assert_eq!(texts.turn(false).unwrap().state, State::Off);
        off(texts.find(&question("harbour "), 0).unwrap_err());
        let left = || fs::read_dir(&place.data).unwrap().flatten().filter(|entry| entry.file_name().to_string_lossy().starts_with("text.db")).count();
        assert_eq!(left(), 0);
        let told = told.lock().unwrap().clone();
        assert!(told.contains(&State::Making) && told.contains(&State::Ready) && told.last() == Some(&State::Off), "{told:?}");

        // turned off while it is made
        let held_book = lock::hold([lock::book(&index::card_id_of(&place.data, place.id("The Lamp")).unwrap().unwrap())]);
        texts.turn(true).unwrap();
        std::thread::scope(|threads| {
            let ends = threads.spawn(|| texts.turn(false).unwrap());
            std::thread::sleep(Duration::from_millis(50));
            drop(held_book);
            assert_eq!(ends.join().unwrap().state, State::Off);
        });
        assert_eq!(left(), 0);
        // a file left there by a removal that failed goes at the next opening
        fs::write(text_index_path(&place.data), "left").unwrap();
        place.texts().open(false, false);
        assert_eq!(left(), 0);
    }

    #[test]
    fn a_book_without_text_is_counted_apart() {
        let place = Place::new("without");
        place.book("The Lamp", "en", &[("One", "a harbour")]);
        place.book("Pictures", "en", &[("", " ")]);
        let texts = place.made();
        let now = texts.now();
        assert_eq!((now.books, now.done, now.failed), (2, 1, 1));
        // it is not read again and again
        let row = place.row("Pictures");
        let texts = place.texts();
        texts.open(true, false);
        texts.wait();
        assert_eq!((texts.now().failed, place.row("Pictures")), (1, row));
    }

    #[test]
    fn nothing_is_believed_only_the_second_time() {
        let place = Place::new("surely");
        let file = place.tmp.join("a.txt");
        fs::write(&file, "words").unwrap();
        let answers = |answers: &[Option<u8>]| {
            let left = std::cell::RefCell::new(answers.to_vec());
            surely(&file, || (), || left.borrow_mut().remove(0)).unwrap()
        };
        assert_eq!(answers(&[Some(1)]), Some(1));
        // (held a moment by another program, then read)
        assert_eq!(answers(&[None, Some(2)]), Some(2));
        assert_eq!(answers(&[None, None]), None);
        assert!(surely(&place.tmp.join("gone.txt"), || (), || Some(1)).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn a_file_held_or_not_on_this_computer_is_looked_at_another_time() {
        use std::os::windows::fs::OpenOptionsExt;
        let place = Place::new("held");
        place.book("Held", "en", &[("One", "a harbour")]);
        place.book("Cloud", "en", &[("One", "a mountain")]);
        let file = |title: &str| fs::read_dir(place.folder(title)).unwrap().flatten().map(|entry| entry.path()).find(|path| path.extension().is_some_and(|end| end == "epub")).unwrap();
        // one is held by another program, the other marked as a cloud folder marks what it keeps away
        let held = fs::OpenOptions::new().read(true).share_mode(0).open(file("Held")).unwrap();
        let mark = |sign: &str| assert!(std::process::Command::new("attrib").arg(format!("{sign}o")).arg(file("Cloud")).status().unwrap().success());
        mark("+");
        let texts = place.made();
        assert_eq!((texts.now().books, texts.now().done, texts.now().failed), (2, 0, 0));
        drop(held);
        mark("-");
        texts.library_changed();
        texts.wait();
        assert_eq!((texts.now().done, texts.now().failed), (2, 0));
        // in the index, and away since: found all the same, without its words, and it stays there
        mark("+");
        assert_eq!(texts.find(&question("mountain "), 0).unwrap().books[0].places[0].found, "");
        let texts = place.texts();
        texts.open(true, false);
        texts.wait();
        assert_eq!((texts.now().done, found(&texts, "mountain ").len()), (2, 1));
        // the same with another file beside it, which holds no text: what is known is not lost…
        let blank = |title: &str| {
            let dir = place.folder(title);
            fs::write(dir.join("blank.txt"), " ").unwrap();
            let mut card = Card::read(&dir).unwrap();
            let file = crate::folder::card::BookFile { format: "TXT".into(), name: "blank.txt".into(), ..card.files[0].clone() };
            card.files.push(file);
            card.write(&dir).unwrap();
            index::scan(&place.library, &place.data, |_, _| {}).unwrap();
        };
        blank("Cloud");
        texts.library_changed();
        texts.wait();
        assert_eq!((texts.now().done, texts.now().failed, found(&texts, "mountain ").len()), (2, 0, 1));
        // …and a book first read while its file is away is read again once it is back
        texts.turn(false).unwrap();
        texts.turn(true).unwrap();
        texts.wait();
        assert_eq!((texts.now().done, texts.now().failed), (1, 1));
        mark("-");
        let texts = place.texts();
        texts.open(true, false);
        texts.wait();
        assert_eq!((texts.now().done, texts.now().failed, found(&texts, "mountain ").len()), (2, 0, 1));
    }

    #[test]
    fn a_book_being_written_is_waited_for() {
        let place = Place::new("waits");
        place.book("The Lamp", "en", &[("One", "a harbour")]);
        fs::write(place.tmp.join("Paper.pdf"), crate::convert::pdf::tests::picture_pdf(&[crate::convert::pdf::tests::lines("Glacier", 720.0, 30, false)], &[])).unwrap();
        place.file(&place.tmp.join("Paper.pdf"));
        // a PDF's file is not opened while another part of Armarius writes the book
        let written = |title: &str| lock::hold([lock::book(&index::card_id_of(&place.data, place.id(title)).unwrap().unwrap())]);
        let texts = place.texts();
        let held = written("Paper");
        texts.turn(true).unwrap();
        while texts.now().done < 1 {
            std::thread::sleep(Duration::from_millis(5));
        }
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!((texts.now().state, texts.now().done), (State::Making, 1));
        drop(held);
        texts.wait();
        assert_eq!((texts.now().state, texts.now().done), (State::Ready, 2));
        assert_eq!(texts.find(&question("glacier "), 0).unwrap().books[0].places[0].found, "Glacier");
        // nor for the words around a place, which do without after a moment
        let held = written("The Lamp");
        let words = || texts.find(&question("harbour "), 0).unwrap().books[0].places[0].found.clone();
        assert_eq!(words(), "");
        drop(held);
        assert_eq!(words(), "harbour");
    }

    #[test]
    fn a_file_damaged_or_of_another_version_is_made_again() {
        let place = Place::new("again");
        place.book("The Lamp", "en", &[("One", "a harbour")]);
        drop(place.made());
        let conn = Connection::open(text_index_path(&place.data)).unwrap();
        // (the first version's: it holds words stuck together at the end of a line)
        conn.execute("UPDATE meta SET value = '1' WHERE key = 'version'", []).unwrap();
        conn.execute("DELETE FROM text", []).unwrap();
        drop(conn);
        let open = || {
            let texts = place.texts();
            texts.open(true, false);
            texts.wait();
            assert_eq!((texts.now().state, found(&texts, "harbour ").len()), (State::Ready, 1));
        };
        open();
        fs::write(text_index_path(&place.data), "this is not an index, whatever its name says".repeat(100)).unwrap();
        open();
    }

    #[test]
    fn a_library_out_of_reach_empties_nothing() {
        let place = Place::new("reach");
        place.book("The Lamp", "en", &[("One", "a harbour")]);
        let texts = place.made();
        let away = place.tmp.join("away");
        fs::rename(&place.library, &away).unwrap();
        texts.library_changed();
        texts.wait();
        assert_eq!((texts.now().state, texts.now().done), (State::Stopped, 1));
        // its places are still said, without their words
        assert_eq!(texts.find(&question("harbour "), 0).unwrap().books[0].places[0].found, "");
        fs::rename(&away, &place.library).unwrap();
        texts.library_changed();
        texts.wait();
        assert_eq!((texts.now().state, texts.now().done), (State::Ready, 1));
    }

    #[test]
    fn what_crosses_to_the_window_is_named_as_the_contract_says() {
        let place = TextPlace { format: "EPUB".into(), part: 2, name: None, href: Some("a.xhtml".into()), fraction: 0.5, before: "a ".into(), found: "b".into(), after: " c".into() };
        let answer =
            TextAnswer { books: vec![TextFound { id: 7, places: vec![place], more: 1 }], total: 1, next: Some("25".into()), corrected: vec![Correction { typed: "x".into(), used: vec!["y".into()] }] };
        assert_eq!(
            serde_json::to_value(answer).unwrap(),
            serde_json::json!({"books": [{"id": 7, "places": [{"format": "EPUB", "part": 2, "name": null, "href": "a.xhtml", "fraction": 0.5, "before": "a ", "match": "b", "after": " c"}], "more": 1}], "total": 1, "next": "25", "corrected": [{"typed": "x", "used": ["y"]}]})
        );
        let now = TextIndex { on: true, state: State::Making, books: 3, done: 1, bytes: 9, guess_bytes: 0, guess_seconds: 0, failed: 0 };
        assert_eq!(serde_json::to_value(now).unwrap(), serde_json::json!({"on": true, "state": "making", "books": 3, "done": 1, "bytes": 9, "guessBytes": 0, "guessSeconds": 0, "failed": 0}));
        let asked: TextQuestion = serde_json::from_str(r#"{"query": "x", "filters": {"languages": ["fr"]}, "cursor": null}"#).unwrap();
        assert_eq!((asked.query.as_str(), asked.filters.languages.len(), asked.cursor), ("x", 1, None));
    }
}
