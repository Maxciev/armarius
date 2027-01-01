//! The library folder watched: a book that comes, changes or goes from outside Armarius (put back
//! from the recycle bin, moved in or out by hand, brought by a sync tool) shows without "Read the
//! library again".
//!
//! The system tells what changed under the folder (`ReadDirectoryChangesW` on Windows, FSEvents on
//! macOS, through the `notify` crate). Each path is turned into the place of the index it touches
//! (`place`): a book's folder, or an author's folder when one comes or goes whole. Paths that
//! cannot change what the index holds are let go there: Armarius's own folder (`.armarius`), the
//! files a write leaves half made (`….part`), a book's `history` and `extras`, its files other
//! than the card, the cover and its notes.
//!
//! Two files that are not in the index are told of all the same, once the folder is quiet: a book's
//! `notes.json` that another program changed (`Told::Notes`), and the places another computer
//! reached (`computers.rs`, `Told::Reached`).
//!
//! The places are gathered until the folder has been quiet for a moment (`Settle`), or for a few
//! seconds at most while it never is: a sync tool bringing 500 books, or a restore of 40 folders,
//! makes one reading, of those places only (`index::read_places`). What Armarius wrote itself is
//! in the index already: the reading looks at the card and the cover, finds them as the index has
//! them, and has nothing to tell. While a job writes many books (adding, a batch of "To
//! organize", a merge, a conversion) the reading waits for its end (`hold`). When the system says
//! it lost track (too much at once), the whole folder is read, once.
//!
//! The system is asked for what is written, made, renamed and removed, not for what is read. Linux
//! would tell of each file opened: the reading of a card would be a change of its book, read a
//! moment after, and so on for as long as Armarius runs.
//!
//! A reading that fails keeps what it was to read: it is read again at the next turn, and the
//! window is told of the failure (`WatchState`). A reading of the whole folder, or one that
//! failed, is followed by a wait that grows while they come one after another (`Pause`): a share
//! that comes and goes is not read in a loop.
//!
//! A folder that cannot be watched (a network share that does not tell, a disk unplugged) is not
//! watched: Armarius works as it did, "Read the library again" is still there, and the library's
//! view says why (`WatchState`).

use super::MARKER_FILE;
use super::card::{CARD_FILE, COVER_FILE, HISTORY_DIR};
use super::fields::{self, FIELDS_FILE};
use super::index::{self, Changed};
use super::{bin, computers, goals, notes, shelves, together};
use crate::durable::PART;
use crate::error::{AppError, AppResult};
use notify::{Config, Event, EventKindMask, RecommendedWatcher, RecursiveMode, Watcher};
use serde::Serialize;
use std::collections::{BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// How long the folder stays quiet before what changed in it is read.
pub const QUIET: Duration = Duration::from_millis(1500);
/// How long changes that never stop are gathered before they are read all the same.
pub const LONGEST: Duration = Duration::from_secs(10);
/// How many times a card that could not be read (being written) is looked at again.
const TRIES: u32 = 5;
/// The wait after a reading of the whole folder, or a reading that failed, before another.
pub const FIRST_PAUSE: Duration = Duration::from_secs(5);
/// What that wait grows to at most, doubled each time one such reading follows another.
pub const LONGEST_PAUSE: Duration = Duration::from_secs(5 * 60);
/// How long without such a reading brings the wait back to `FIRST_PAUSE`.
pub const CALM: Duration = Duration::from_secs(15 * 60);

/// What a changed path touches: a place of the index, or one of the two files told of beside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// A book's folder, `Author/Title`.
    Book(String),
    /// An author's folder, come or gone whole (or a file at the library's root).
    Author(String),
    /// The `notes.json` of the book whose folder this is.
    Notes(String),
    /// What the computer of this identity wrote of the places it reached.
    Reached(String),
    /// The library's fields of one's own (`fields.rs`).
    Fields,
    /// What a sync tool left beside a book's card or its notes: another version of it, to be put
    /// together with it (`together.rs`).
    Copy(String),
    /// Something of a book one version of which waits, not told of by itself: its earlier
    /// versions, its files.
    Waited(String),
    /// A shelf's file.
    Shelves,
    /// Another of Armarius's own small files, which may be the other version of one.
    Own,
}

/// What a changed path touches, or None when it touches nothing Armarius follows. `library` is the
/// folder as it was given to the watcher, `data` Armarius's data folder (which a portable setup
/// may put inside the library).
pub fn place(library: &Path, data: &Path, path: &Path) -> Option<Place> {
    if path.starts_with(data) {
        return None;
    }
    let rel = path.strip_prefix(library).ok()?;
    let parts: Vec<String> = rel
        .components()
        .map(|c| match c {
            Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Option<_>>()?;
    let first = parts.first()?;
    let last = parts.last()?;
    if let [own, folder, computer, file @ ..] = parts.as_slice()
        && format!("{own}/{folder}") == computers::COMPUTERS_DIR
        && matches!(file, [] | [_])
    {
        return file.iter().all(|name| name == computers::PLACES_FILE).then(|| Place::Reached(computer.clone()));
    }
    if parts == [".armarius", FIELDS_FILE] {
        return Some(Place::Fields);
    }
    if let [own, folder @ .., file] = parts.as_slice()
        && own == ".armarius"
        && file.ends_with(".json")
    {
        match folder.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
            ["shelves"] => return Some(Place::Shelves),
            ["readers"] => return Some(Place::Own),
            [] if together::is_version_of(file, FIELDS_FILE) || together::is_version_of(file, goals::GOALS_FILE) => return Some(Place::Own),
            _ => {}
        }
    }
    if first.starts_with('.') || first == MARKER_FILE || last.ends_with(PART) {
        return None;
    }
    match parts.len() {
        1 => Some(Place::Author(first.clone())),
        2 => Some(Place::Book(format!("{first}/{}", parts[1]))),
        3 => {
            let name = parts[2].to_lowercase();
            let folder = format!("{first}/{}", parts[1]);
            match name.as_str() {
                CARD_FILE | COVER_FILE => Some(Place::Book(folder)),
                notes::NOTES_FILE => Some(Place::Notes(folder)),
                _ if together::is_version_of(&parts[2], CARD_FILE) || together::is_version_of(&parts[2], notes::NOTES_FILE) => Some(Place::Copy(format!("{folder}/{}", parts[2]))),
                _ => together::waits(library, &folder).then_some(Place::Waited(folder)),
            }
        }
        4 if parts[2] == HISTORY_DIR => {
            let folder = format!("{first}/{}", parts[1]);
            together::waits(library, &folder).then_some(Place::Waited(folder))
        }
        // (a book's `history` and `extras`, and anything deeper, are not in the index)
        _ => None,
    }
}

/// The places gathered for one reading.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Places {
    pub books: BTreeSet<String>,
    pub authors: BTreeSet<String>,
    /// The books whose notes changed, by their folders.
    pub notes: BTreeSet<String>,
    /// The computers whose places changed.
    pub reached: BTreeSet<String>,
    /// The whole folder is to be read: the system lost track of what changed.
    pub whole: bool,
    /// The library's fields are to be read.
    pub fields: bool,
    /// The other versions that came, and the books one of which waits that something came for.
    pub copies: BTreeSet<String>,
    pub waited: BTreeSet<String>,
    /// A shelf's file changed; another of Armarius's own files did.
    pub shelves: bool,
    pub own: bool,
}

impl Places {
    fn is_empty(&self) -> bool {
        self.books.is_empty()
            && self.authors.is_empty()
            && self.notes.is_empty()
            && self.reached.is_empty()
            && !self.whole
            && !self.fields
            && self.copies.is_empty()
            && self.waited.is_empty()
            && !self.shelves
            && !self.own
    }

    /// Adds the places of another reading to these.
    fn add(&mut self, other: Places) {
        self.books.extend(other.books);
        self.authors.extend(other.authors);
        self.notes.extend(other.notes);
        self.reached.extend(other.reached);
        self.whole |= other.whole;
        self.fields |= other.fields;
        self.copies.extend(other.copies);
        self.waited.extend(other.waited);
        self.shelves |= other.shelves;
        self.own |= other.own;
    }
}

/// The wait after a reading of the whole folder, or a reading that failed: none before the first,
/// then `first`, doubled each time another follows within `calm` of the one before, to `most`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pause {
    pub first: Duration,
    pub most: Duration,
    pub calm: Duration,
}

impl Default for Pause {
    fn default() -> Self {
        Pause { first: FIRST_PAUSE, most: LONGEST_PAUSE, calm: CALM }
    }
}

/// Places gathered until the folder has been quiet for `quiet`, or for `longest` since the first
/// of them while it never is.
#[derive(Debug)]
pub struct Settle {
    quiet: Duration,
    longest: Duration,
    places: Places,
    first: Option<Instant>,
    last: Option<Instant>,
    /// The places of a reading that failed are among those gathered: they wait as a reading of
    /// the whole folder does.
    again: bool,
    pause: Pause,
    /// The wait after the last reading of the whole folder (or that failed), when it ends, and
    /// when that reading was.
    paused: Duration,
    until: Option<Instant>,
    heavy: Option<Instant>,
}

impl Settle {
    pub fn new(quiet: Duration, longest: Duration) -> Self {
        Settle::pausing(quiet, longest, Pause::default())
    }

    pub fn pausing(quiet: Duration, longest: Duration, pause: Pause) -> Self {
        Settle { quiet, longest, places: Places::default(), first: None, last: None, again: false, pause, paused: Duration::ZERO, until: None, heavy: None }
    }

    fn touched(&mut self, now: Instant) {
        self.first.get_or_insert(now);
        self.last = Some(now);
    }

    /// A place changed.
    pub fn note(&mut self, place: Place, now: Instant) {
        match place {
            Place::Book(folder) => self.places.books.insert(folder),
            Place::Author(author) => self.places.authors.insert(author),
            Place::Notes(folder) => self.places.notes.insert(folder),
            Place::Reached(computer) => self.places.reached.insert(computer),
            Place::Fields => !std::mem::replace(&mut self.places.fields, true),
            Place::Copy(path) => self.places.copies.insert(path),
            Place::Waited(folder) => self.places.waited.insert(folder),
            Place::Shelves => !std::mem::replace(&mut self.places.shelves, true),
            Place::Own => !std::mem::replace(&mut self.places.own, true),
        };
        self.touched(now);
    }

    /// The whole folder is to be read.
    pub fn note_whole(&mut self, now: Instant) {
        self.places.whole = true;
        self.touched(now);
    }

    /// An event of the system: its paths, or the whole folder when it lost track. True when it
    /// touched a place of the index.
    pub fn note_event(&mut self, library: &Path, data: &Path, event: &Event, now: Instant) -> bool {
        if event.need_rescan() {
            self.note_whole(now);
            return true;
        }
        let mut noted = false;
        for path in &event.paths {
            if let Some(place) = place(library, data, path) {
                self.note(place, now);
                noted = true;
            }
        }
        noted
    }

    /// An event of the system, its paths taken under each of `roots` (the library and Armarius's
    /// data folder, as given and as the system names them) until one of them knows them. What
    /// it costs is the event's alone, however many places are gathered already.
    pub fn note_under(&mut self, roots: &[(PathBuf, PathBuf)], event: &Event, now: Instant) {
        for (library, data) in roots {
            if self.note_event(library, data, event, now) {
                return;
            }
        }
    }

    /// Whether what is gathered waits for the pause: a reading of the whole folder, or the places
    /// of a reading that failed.
    fn heavy_now(&self) -> bool {
        self.places.whole || self.again
    }

    /// How long to wait for the next event before looking again: None while nothing is
    /// gathered (wait for an event however long), and `quiet` while a job holds the reading.
    pub fn wait(&self, now: Instant, held: bool) -> Option<Duration> {
        let (first, last) = (self.first?, self.last?);
        if held {
            return Some(self.quiet);
        }
        let mut due = (last + self.quiet).min(first + self.longest);
        if let Some(until) = self.until.filter(|_| self.heavy_now()) {
            due = due.max(until);
        }
        Some(due.saturating_duration_since(now))
    }

    /// The places to read now, if the folder has been quiet long enough (or changes have been
    /// gathered for `longest`), no job holds the reading, and the pause after a heavy reading is
    /// over; they are taken out.
    pub fn take(&mut self, now: Instant, held: bool) -> Option<Places> {
        let (first, last) = (self.first?, self.last?);
        if held || self.places.is_empty() {
            return None;
        }
        if now.duration_since(last) < self.quiet && now.duration_since(first) < self.longest {
            return None;
        }
        if self.heavy_now() && self.until.is_some_and(|until| now < until) {
            return None;
        }
        self.first = None;
        self.last = None;
        self.again = false;
        Some(std::mem::take(&mut self.places))
    }

    /// The reading of `places`, taken out by `take`, ended at `now`. One that failed gives its
    /// places back, to be read at the next turn. One of the whole folder, or one that failed,
    /// starts a pause, longer when another came shortly before.
    pub fn read(&mut self, places: Places, failed: bool, now: Instant) {
        if !(failed || places.whole) {
            return;
        }
        let soon = self.heavy.is_some_and(|heavy| now.saturating_duration_since(heavy) < self.pause.calm);
        self.paused = if soon && !self.paused.is_zero() { (self.paused * 2).min(self.pause.most) } else { self.pause.first };
        self.until = Some(now + self.paused);
        self.heavy = Some(now);
        if failed {
            self.places.add(places);
            self.again = true;
            self.touched(now);
        }
    }
}

/// Jobs under way that write many books: while one is, what changed in the folder is gathered
/// and not read.
static HELD: AtomicUsize = AtomicUsize::new(0);

/// A job writing many books is under way for as long as this lives.
#[must_use = "the reading of changes waits only while this lives"]
pub struct Hold(());

/// Holds the reading of what changed in the folder until the job ends (this is dropped).
pub fn hold() -> Hold {
    HELD.fetch_add(1, Ordering::SeqCst);
    Hold(())
}

impl Drop for Hold {
    fn drop(&mut self) {
        HELD.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Whether a job holds the reading of what changed.
pub fn held() -> bool {
    HELD.load(Ordering::SeqCst) > 0
}

/// Whether the library folder is watched, and if not, why: carried by the library's view, and
/// sent to the window ("library-watch") each time it changes.
#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct WatchState {
    /// What changes in the folder from outside shows by itself.
    pub watched: bool,
    /// Why the folder is not watched: the system would not watch it ("watchRefused", with the
    /// system's words), the folder cannot be reached ("libraryUnreachable"), or it went while it
    /// was watched. None while it is watched.
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "crate::error::as_said_maybe")]
    pub not_watched: Option<AppError>,
    /// The last reading of what changed failed: what it was to read is read again, after a wait
    /// that grows while it fails. None once a reading succeeds.
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "crate::error::as_said_maybe")]
    pub reading_failed: Option<AppError>,
}

impl WatchState {
    /// The folder is not watched, for this reason.
    pub fn not_watched(why: AppError) -> Self {
        WatchState { watched: false, not_watched: Some(why), reading_failed: None }
    }
}

/// What the watching tells.
#[derive(Debug, Clone)]
pub enum Told {
    /// What changed in the index ("library-changed").
    Changed(Changed),
    /// The notes of these books (index ids) are not as the window knows them ("notes-changed").
    Notes(Vec<i64>),
    /// Another computer wrote the places it reached ("places-changed").
    Reached,
    /// The watching's state changed: a reading failed, one succeeded after, the folder went.
    State(WatchState),
    /// The library's fields of one's own changed otherwise than by this Armarius
    /// ("fields-changed").
    Fields,
    /// The shelves' files changed otherwise than by this Armarius ("shelves-changed").
    Shelves,
}

/// A library folder being watched; the watching stops when this is dropped.
pub struct Watching {
    folder: PathBuf,
    state: Arc<Mutex<WatchState>>,
    _watcher: RecommendedWatcher,
}

impl Watching {
    /// The library folder watched.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The system stopped telling (the folder went: a disk unplugged, a share lost): a new
    /// watching is to be started once the folder is back.
    pub fn broken(&self) -> bool {
        !self.state().watched
    }

    /// Whether the folder is still watched, and how the last reading went.
    pub fn state(&self) -> WatchState {
        self.state.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

/// How the watching waits and what holds it: `QUIET`, `LONGEST`, the pause and `held` in the
/// application, shorter in the tests.
#[derive(Clone, Copy)]
pub struct Timing {
    pub quiet: Duration,
    pub longest: Duration,
    pub pause: Pause,
    pub held: fn() -> bool,
    /// The system's bin, where a version put together with the other goes.
    pub bin: fn(&Path) -> Result<(), String>,
}

impl Default for Timing {
    fn default() -> Self {
        Timing { quiet: QUIET, longest: LONGEST, pause: Pause::default(), held, bin: bin::system }
    }
}

/// Reads the places gathered: those places, or the whole folder.
fn read(library: &Path, data: &Path, places: &Places) -> AppResult<Changed> {
    if places.whole {
        index::scan(library, data, |_, _| {})?;
        return Ok(Changed { whole: true, ..Default::default() });
    }
    if places.books.is_empty() && places.authors.is_empty() {
        return Ok(Changed::default());
    }
    let books: Vec<String> = places.books.iter().cloned().collect();
    let authors: Vec<String> = places.authors.iter().cloned().collect();
    index::read_places(library, data, &books, &authors)
}

/// Which of the books in these folders have notes the window does not know as they are now.
fn noted(library: &Path, data: &Path, folders: &BTreeSet<String>) -> Vec<i64> {
    folders.iter().filter(|folder| !notes::told_already(&library.join(folder))).filter_map(|folder| Some(index::book_at(data, folder).ok()??.id)).collect()
}

/// Puts together what the places gathered brought two versions of (`together.rs`). A failure is
/// noted in the journal of faults: the versions are where they were, and the next pass finds them.
fn put_together(library: &Path, data: &Path, places: &Places, bin: fn(&Path) -> Result<(), String>) -> together::Done {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let done = if places.whole {
        together::put_all(library, data, now, &bin)
    } else {
        let books: BTreeSet<String> = places.books.iter().chain(&places.notes).chain(&places.waited).cloned().collect();
        together::put_these(library, data, &places.copies, &books, places.shelves || places.own, now, &bin)
    };
    done.unwrap_or_else(|error| {
        crate::faults::note_error("together", &error);
        together::Done::default()
    })
}

/// Brings the index in line with the library's fields when their file changed; true when what
/// changed it is another than this Armarius. (A file being written, or damaged, changes nothing
/// of the index: the window asks for the fields, and is told why it has none.)
fn read_fields(library: &Path, data: &Path) -> AppResult<bool> {
    match index::fields_changed(library, data) {
        Err(error) if error.code != "fieldsUnreadable" => Err(error),
        _ => Ok(fields::news(library)),
    }
}

/// What the system is asked to tell: what changes, and not what is opened or read.
fn config() -> Config {
    Config::default().with_event_kinds(EventKindMask::CORE)
}

/// Watches the library folder, and tells `tell` what changed in the index each time what the
/// system reported has been read (nothing when nothing the window shows changed), and the
/// watching's state each time it changes. Fails when the folder cannot be watched.
pub fn watch(library: &Path, data: &Path, timing: Timing, tell: impl Fn(Told) + Send + 'static) -> notify::Result<Watching> {
    let (send, events) = mpsc::channel::<notify::Result<Event>>();
    let mut watcher = RecommendedWatcher::new(send, config())?;
    watcher.watch(library, RecursiveMode::Recursive)?;
    let state = Arc::new(Mutex::new(WatchState { watched: true, ..Default::default() }));
    follow(library, data, events, timing, state.clone(), tell).map_err(notify::Error::io)?;
    Ok(Watching { folder: library.to_path_buf(), state, _watcher: watcher })
}

/// Gathers what the system tells (`events`), reads it once the folder is quiet, and tells what
/// changed, on a thread of its own that ends with `events`.
fn follow(library: &Path, data: &Path, events: mpsc::Receiver<notify::Result<Event>>, timing: Timing, shared: Arc<Mutex<WatchState>>, tell: impl Fn(Told) + Send + 'static) -> std::io::Result<()> {
    let (folder, data_dir) = (library.to_path_buf(), data.to_path_buf());
    // the paths the system gives may be the folder's real name (macOS gives /private/var for /var)
    let mut roots = vec![(folder.clone(), data_dir.clone())];
    if let Some(real) = std::fs::canonicalize(library).ok().filter(|real| real != library) {
        roots.push((real, std::fs::canonicalize(data).unwrap_or_else(|_| data.to_path_buf())));
    }
    // the state changed as `change` says, and the window told when it did
    let set = move |change: &dyn Fn(&mut WatchState)| {
        let mut state = shared.lock().unwrap_or_else(PoisonError::into_inner);
        let was = (state.watched, state.not_watched.as_ref().map(|e| e.code), state.reading_failed.as_ref().map(|e| e.to_string()));
        change(&mut state);
        let now = (state.watched, state.not_watched.as_ref().map(|e| e.code), state.reading_failed.as_ref().map(|e| e.to_string()));
        (was != now).then(|| state.clone())
    };
    std::thread::Builder::new()
        .name("library-watch".into())
        .spawn(move || {
            let mut settle = Settle::pausing(timing.quiet, timing.longest, timing.pause);
            let mut tries: HashMap<String, u32> = HashMap::new();
            loop {
                let got = match settle.wait(Instant::now(), (timing.held)()) {
                    None => events.recv().map_err(|_| RecvTimeoutError::Disconnected),
                    Some(wait) => events.recv_timeout(wait),
                };
                // (one look at the clock for the event and for the quiet after it: a computer that
                // stops between two looks would make a quiet of its own, with events waiting)
                let now = Instant::now();
                match got {
                    Ok(Ok(event)) => {
                        fields::trace(&format!("event {:?} rescan={} {:?}", event.kind, event.need_rescan(), event.paths.iter().map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())).collect::<Vec<_>>()));
                        settle.note_under(&roots, &event, now)
                    }
                    Ok(Err(error)) => {
                        // (the folder went, or the system lost track: one reading of it all, tried
                        // again after a pause while it fails)
                        if !folder.exists() {
                            let why = AppError::new("libraryUnreachable", format!("{}: {error}", folder.display()));
                            if let Some(state) = set(&|state| {
                                state.watched = false;
                                state.not_watched = Some(why.clone());
                            }) {
                                tell(Told::State(state));
                            }
                        }
                        settle.note_whole(now);
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
                let Some(places) = settle.take(now, (timing.held)()) else {
                    continue;
                };
                let gathered = places.clone();
                fields::trace(&format!("reading {places:?}"));
                let (notes, reached) = (&gathered.notes, &gathered.reached);
                // (the fields first: the books that come may have values in one that comes with them)
                let of_fields = if places.fields { read_fields(&folder, &data_dir) } else { Ok(false) };
                let read = of_fields.and_then(|news| {
                    if news {
                        tell(Told::Fields);
                    }
                    read(&folder, &data_dir, &places)
                });
                settle.read(places, read.is_err(), Instant::now());
                let changed = match read {
                    Ok(changed) => changed,
                    Err(error) => {
                        if let Some(state) = set(&|state| state.reading_failed = Some(error.clone())) {
                            tell(Told::State(state));
                        }
                        continue;
                    }
                };
                if let Some(state) = set(&|state| state.reading_failed = None) {
                    tell(Told::State(state));
                }
                for folder in &changed.unread {
                    let tried = tries.entry(folder.clone()).or_default();
                    *tried += 1;
                    if *tried <= TRIES {
                        settle.note(Place::Book(folder.clone()), Instant::now());
                    }
                }
                tries.retain(|folder, _| changed.unread.contains(folder));
                if !changed.is_empty() {
                    tell(Told::Changed(changed));
                }
                let done = put_together(&folder, &data_dir, &gathered, timing.bin);
                if !done.changed.is_empty() {
                    tell(Told::Changed(done.changed));
                }
                if !done.notes.is_empty() {
                    tell(Told::Notes(done.notes));
                }
                if done.fields {
                    tell(Told::Fields);
                }
                if gathered.shelves && shelves::news(&folder) {
                    tell(Told::Shelves);
                }
                let noted = noted(&folder, &data_dir, notes);
                if !noted.is_empty() {
                    tell(Told::Notes(noted));
                }
                if !reached.is_empty() {
                    let own = computers::own_id(&data_dir);
                    if reached.iter().any(|computer| Some(computer) != own.as_ref()) {
                        tell(Told::Reached);
                    }
                }
            }
        })
        .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A disk without a recycle bin: what goes, goes to the library's own.
    fn no_bin(_: &Path) -> Result<(), String> {
        Err("no recycle bin on this disk".into())
    }

    fn at(start: Instant, ms: u64) -> Instant {
        start + Duration::from_millis(ms)
    }

    #[test]
    fn a_path_is_the_book_or_the_author_it_touches() {
        let (lib, data) = (Path::new("/books"), Path::new("/data"));
        let p = |rel: &str| place(lib, data, &lib.join(rel));
        assert_eq!(p("Le Guin"), Some(Place::Author("Le Guin".into())));
        assert_eq!(p("Le Guin/Earthsea"), Some(Place::Book("Le Guin/Earthsea".into())));
        assert_eq!(p("Le Guin/Earthsea/book.json"), Some(Place::Book("Le Guin/Earthsea".into())));
        assert_eq!(p("Le Guin/Earthsea/cover.jpg"), Some(Place::Book("Le Guin/Earthsea".into())));
        assert_eq!(p("Le Guin/Earthsea/notes.json"), Some(Place::Notes("Le Guin/Earthsea".into())));
        assert_eq!(p(".armarius/computers/0123456789abcdef/places.json"), Some(Place::Reached("0123456789abcdef".into())));
        assert_eq!(p(".armarius/computers/0123456789abcdef"), Some(Place::Reached("0123456789abcdef".into())), "come whole");
        // what Armarius writes beside the card and the cover, and what the index does not hold
        for own in [
            "Le Guin/Earthsea/book.json.part",
            "Le Guin/Earthsea/cover.jpg.part",
            "Le Guin/Earthsea/history",
            "Le Guin/Earthsea/history/book-2026.json",
            "Le Guin/Earthsea/extras/map.png",
            "Le Guin/Earthsea/Earthsea - Le Guin.epub",
            "Le Guin/Earthsea/notes.json.12-3.part",
            "Le Guin/Earthsea/history/notes.json",
            ".armarius/shelves.json",
            ".armarius",
            ".armarius/computers",
            ".armarius/computers/0123456789abcdef/computer.json",
            ".armarius/computers/0123456789abcdef/places.json.12-3.part",
            "armarius.json",
            "armarius.json.part",
            "Le Guin.part",
        ] {
            assert_eq!(p(own), None, "{own}");
        }
        assert_eq!(p(".armarius/fields.json"), Some(Place::Fields));
        // the other version a sync tool leaves of a file, and Armarius's own small files
        for copy in ["book (conflicted copy).json", "book-LAPTOP.json", "book (1).json", "notes.sync-conflict-20261229-101112-ABCDEFG.json"] {
            assert_eq!(p(&format!("Le Guin/Earthsea/{copy}")), Some(Place::Copy(format!("Le Guin/Earthsea/{copy}"))));
        }
        assert_eq!(p("Le Guin/Earthsea/book - Copy.json"), None, "a copy made by hand");
        assert_eq!(p(".armarius/shelves/to-read.json"), Some(Place::Shelves));
        assert_eq!((p(".armarius/readers/kobo.json"), p(".armarius/goals (1).json"), p(".armarius/goals.json")), (Some(Place::Own), Some(Place::Own), None));
        assert_eq!((p(".armarius/bin/x/book.json"), p(".armarius/history/x-own1-goals.json")), (None, None));
        assert_eq!(p(".armarius/fields.json.part"), None);
        assert_eq!(place(lib, data, Path::new("/elsewhere/A/B")), None);
        assert_eq!(place(lib, Path::new("/books/Data"), Path::new("/books/Data/index.db-wal")), None, "a data folder kept in the library");
        assert_eq!(p(""), None, "the library itself");
    }

    #[test]
    fn a_burst_of_changes_is_read_once_after_the_folder_is_quiet() {
        let start = Instant::now();
        let mut settle = Settle::new(Duration::from_millis(1500), Duration::from_secs(10));
        assert_eq!(settle.wait(start, false), None, "nothing gathered: wait for an event");
        // a sync tool brings 500 books, 5 ms apart
        for n in 0..500u64 {
            settle.note(Place::Book(format!("Author {}/Book {n}", n % 40)), at(start, n * 5));
            assert_eq!(settle.take(at(start, n * 5), false), None, "not while the folder is busy");
        }
        let last = 499 * 5;
        assert_eq!(settle.take(at(start, last + 1000), false), None, "not before it has been quiet");
        assert_eq!(settle.wait(at(start, last + 1000), false), Some(Duration::from_millis(500)));
        let places = settle.take(at(start, last + 1500), false).expect("read once quiet");
        assert_eq!(places.books.len(), 500);
        assert!(!places.whole);
        assert_eq!(settle.take(at(start, last + 5000), false), None, "and once only");
        assert_eq!(settle.wait(at(start, last + 5000), false), None);
    }

    #[test]
    fn changes_that_never_stop_are_read_all_the_same() {
        let start = Instant::now();
        let mut settle = Settle::new(Duration::from_millis(1500), Duration::from_secs(10));
        let mut read = Vec::new();
        for n in 0..300u64 {
            let now = at(start, n * 100);
            settle.note(Place::Book(format!("A/B{n}")), now);
            if let Some(places) = settle.take(now, false) {
                read.push((n, places.books.len()));
            }
        }
        // a change every 100 ms for 30 s: one reading each 10 s, never one per change
        assert_eq!(read, vec![(100, 101), (201, 101)]);
    }

    #[test]
    fn a_job_under_way_holds_the_reading_until_it_ends() {
        let start = Instant::now();
        let mut settle = Settle::new(Duration::from_millis(1500), Duration::from_secs(10));
        settle.note(Place::Author("A".into()), start);
        assert_eq!(settle.take(at(start, 60_000), true), None, "held");
        assert_eq!(settle.wait(at(start, 60_000), true), Some(Duration::from_millis(1500)), "looked at again now and then");
        let places = settle.take(at(start, 60_100), false).expect("read once the job ended");
        assert_eq!(places.authors.into_iter().collect::<Vec<_>>(), vec!["A".to_string()]);
    }

    #[test]
    fn the_system_losing_track_reads_the_whole_folder_once() {
        let start = Instant::now();
        let mut settle = Settle::new(Duration::from_millis(1500), Duration::from_secs(10));
        let lost = Event::new(notify::EventKind::Other).set_flag(notify::event::Flag::Rescan);
        settle.note_event(Path::new("/books"), Path::new("/data"), &lost, start);
        settle.note(Place::Book("A/B".into()), at(start, 10));
        let places = settle.take(at(start, 2000), false).unwrap();
        assert!(places.whole);
    }

    #[test]
    fn a_reading_that_fails_gives_its_places_back_for_the_next_turn() {
        let start = Instant::now();
        let pause = Pause { first: Duration::from_secs(5), most: Duration::from_secs(60), calm: Duration::from_secs(600) };
        let mut settle = Settle::pausing(Duration::from_millis(1500), Duration::from_secs(10), pause);
        settle.note(Place::Book("A/B".into()), start);
        settle.note(Place::Author("C".into()), start);
        let places = settle.take(at(start, 1500), false).unwrap();
        // the reading fails; meanwhile another book changed
        settle.note(Place::Book("D/E".into()), at(start, 1600));
        settle.read(places.clone(), true, at(start, 2000));
        assert_eq!(settle.take(at(start, 4000), false), None, "not before the pause");
        assert_eq!(settle.wait(at(start, 4000), false), Some(Duration::from_secs(3)));
        let again = settle.take(at(start, 7000), false).expect("read at the next turn");
        assert_eq!(again.books.into_iter().collect::<Vec<_>>(), ["A/B", "D/E"]);
        assert_eq!(again.authors, places.authors);
        // a reading that succeeds starts no pause: what comes next is read once quiet
        settle.read(Places::default(), false, at(start, 7100));
        settle.note(Place::Book("F/G".into()), at(start, 7200));
        assert!(settle.take(at(start, 8700), false).is_some());
    }

    #[test]
    fn the_system_losing_track_again_and_again_is_read_after_a_wait_that_grows() {
        let start = Instant::now();
        let pause = Pause { first: Duration::from_secs(1), most: Duration::from_secs(8), calm: Duration::from_secs(60) };
        let mut settle = Settle::pausing(Duration::from_millis(100), Duration::from_secs(10), pause);
        // a share that comes and goes: the system loses track again as soon as a reading is made
        let mut readings: Vec<u64> = Vec::new();
        for ms in (0..40_000u64).step_by(50) {
            let now = at(start, ms);
            if settle.first.is_none() {
                settle.note_whole(now);
            }
            if let Some(places) = settle.take(now, false) {
                readings.push(ms);
                settle.read(places, false, now);
            }
        }
        let gaps: Vec<u64> = readings.windows(2).map(|w| w[1] - w[0]).collect();
        assert_eq!(gaps, [1000, 2000, 4000, 8000, 8000, 8000, 8000], "{readings:?}");
        // and a calm long enough brings the wait back to the first
        let later = at(start, 200_000);
        settle.note_whole(later);
        let places = settle.take(later + Duration::from_millis(100), false).unwrap();
        settle.read(places, false, later + Duration::from_millis(100));
        settle.note_whole(later + Duration::from_millis(200));
        assert_eq!(settle.wait(later + Duration::from_millis(200), false), Some(Duration::from_millis(900)));
    }

    /// Notes `count` events of one new place each under a held reading, as the watching does,
    /// with a second root to fall back on; the time it took.
    fn note_held(count: usize) -> Duration {
        let roots = [(PathBuf::from("/books"), PathBuf::from("/data")), (PathBuf::from("/real/books"), PathBuf::from("/real/data"))];
        let events: Vec<Event> = (0..count).map(|n| Event::new(notify::EventKind::Any).add_path(PathBuf::from(format!("/books/Author {}/Book {n}", n % 500)))).collect();
        let mut settle = Settle::new(Duration::from_millis(1500), Duration::from_secs(10));
        let start = Instant::now();
        let began = Instant::now();
        for (n, event) in events.iter().enumerate() {
            settle.note_under(&roots, event, at(start, n as u64));
            assert_eq!(settle.take(at(start, n as u64), true), None);
        }
        let took = began.elapsed();
        assert_eq!(settle.places.books.len(), count);
        took
    }

    #[test]
    fn ten_thousand_places_under_a_held_reading_cost_their_number_not_its_square() {
        // the least of three, against the noise of the other tests
        let least = |count: usize| (0..3).map(|_| note_held(count)).min().unwrap();
        let (quarter, whole) = (least(2_500), least(10_000));
        // four times the places: about four times the time (a copy of what is gathered at each
        // event would make it sixteen)
        assert!(whole < quarter * 10 + Duration::from_millis(20), "2,500 places: {quarter:?}, 10,000: {whole:?}");
    }

    fn write_book(library: &Path, folder: &str, id: &str, title: &str) {
        let dir = library.join(folder);
        std::fs::create_dir_all(&dir).unwrap();
        super::super::card::Card { format: super::super::card::CARD_FORMAT, id: id.into(), title: title.into(), authors: vec!["Ursula K. Le Guin".into()], ..Default::default() }.write(&dir).unwrap();
    }

    /// What the watcher tells: the first within `within`, and what follows it with no more than
    /// `after` between two.
    fn told(heard: &mpsc::Receiver<Changed>, within: Duration, after: Duration) -> Vec<Changed> {
        let mut all: Vec<Changed> = heard.recv_timeout(within).into_iter().collect();
        if !all.is_empty() {
            while let Ok(more) = heard.recv_timeout(after) {
                all.push(more);
            }
        }
        all
    }

    /// The grouping, on the watching's own loop and a real folder, with the system's events given
    /// by the test: all there before the loop looks, they are one burst on any computer.
    #[test]
    fn events_of_one_burst_make_one_reading_and_later_ones_their_own() {
        let tmp = std::env::temp_dir().join(format!("armarius-watch-burst-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let (library, data) = (tmp.join("library"), tmp.join("data"));
        super::super::ensure_marker(&library, 0).unwrap();
        write_book(&library, "Ursula K. Le Guin/Rocannon", "r", "Rocannon's World");
        index::scan(&library, &data, |_, _| {}).unwrap();
        let (system, events) = mpsc::channel();
        let changed = |folder: &str| {
            let dir = library.join(folder);
            for path in [dir.parent().unwrap(), &dir, &dir.join(CARD_FILE)] {
                system.send(Ok(Event::new(notify::EventKind::Any).add_path(path.to_path_buf()))).unwrap();
            }
        };
        // Armarius's own write, in the index already, then 40 books brought
        let id = index::by_card_id(&data, "r").unwrap().unwrap().id;
        write_book(&library, "Ursula K. Le Guin/Rocannon", "r", "Rocannon's World (Hainish 1)");
        index::refresh(&library, &data, id, "Ursula K. Le Guin/Rocannon").unwrap();
        changed("Ursula K. Le Guin/Rocannon");
        for n in 0..40 {
            let folder = format!("Author {}/Book {n}", n % 7);
            write_book(&library, &folder, &format!("b{n}"), &format!("Book {n}"));
            changed(&folder);
        }

        let (send, heard) = mpsc::channel();
        let timing = Timing { quiet: Duration::from_millis(200), longest: Duration::from_secs(600), pause: Pause::default(), held: || false, bin: no_bin };
        follow(&library, &data, events, timing, Arc::default(), changes_to(send)).unwrap();
        let titles = || heard.recv_timeout(Duration::from_secs(60)).expect("told").books.into_iter().map(|b| b.title).collect::<BTreeSet<_>>();
        assert_eq!(titles(), (0..40).map(|n| format!("Book {n}")).collect(), "the 40 in one reading, and not what Armarius wrote");

        // a tool slower than the quiet: a reading for each time it stops, of what came since
        for n in 40..42 {
            let folder = format!("Author {}/Book {n}", n % 7);
            write_book(&library, &folder, &format!("b{n}"), &format!("Book {n}"));
            changed(&folder);
            assert_eq!(titles(), BTreeSet::from([format!("Book {n}")]));
        }
        drop(system);
        assert!(heard.recv().is_err(), "the loop ends with the events, and had nothing more to tell");
        index::close(&data);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn notes_and_places_written_by_others_are_told_and_not_armariuss_own() {
        use super::super::{computers, notes};
        let tmp = std::env::temp_dir().join(format!("armarius-watch-notes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let (library, data) = (tmp.join("library"), tmp.join("data"));
        super::super::ensure_marker(&library, 0).unwrap();
        write_book(&library, "Ursula K. Le Guin/Rocannon", "r", "Rocannon's World");
        index::scan(&library, &data, |_, _| {}).unwrap();
        let id = index::by_card_id(&data, "r").unwrap().unwrap().id;
        let own = computers::this(&data).unwrap().id;
        let (system, events) = mpsc::channel();
        let (send, heard) = mpsc::channel();
        let timing = Timing { quiet: Duration::from_millis(100), longest: Duration::from_secs(600), pause: Pause::default(), held: || false, bin: no_bin };
        follow(&library, &data, events, timing, Arc::default(), move |told| {
            let _ = send.send(format!("{told:?}"));
        })
        .unwrap();
        let changed = |path: &str| system.send(Ok(Event::new(notify::EventKind::Any).add_path(library.join(path)))).unwrap();
        let next = || heard.recv_timeout(Duration::from_secs(60)).expect("told");
        let file = "Ursula K. Le Guin/Rocannon/notes.json";

        // the window's own note and this computer's own places, then another computer's
        notes::get(&library, &data, id).unwrap();
        notes::put(&library, &data, id, &notes::tests::highlight("mine", 0.5), 0).unwrap();
        changed(file);
        changed(&format!(".armarius/computers/{own}/places.json"));
        assert!(heard.recv_timeout(Duration::from_secs(1)).is_err(), "nothing to tell of what Armarius wrote");
        changed(".armarius/computers/0123456789abcdef/places.json");
        assert_eq!(next(), "Reached");

        // a sync tool's version of the notes; one of a folder that is no book tells nothing
        std::fs::write(library.join(file), r#"{ "version": 1, "notes": [] }"#).unwrap();
        changed("Nobody/Nothing/notes.json");
        changed(file);
        assert_eq!(next(), format!("Notes([{id}])"));
        drop(system);
        assert!(heard.recv().is_err(), "and nothing more");
        index::close(&data);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn the_folder_watched_tells_what_came_and_went_and_not_what_armarius_wrote() {
        let tmp = std::env::temp_dir().join(format!("armarius-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let (library, data, outside) = (tmp.join("library"), tmp.join("data"), tmp.join("outside"));
        std::fs::create_dir_all(&outside).unwrap();
        super::super::ensure_marker(&library, 0).unwrap();
        write_book(&library, "Ursula K. Le Guin/Rocannon", "r", "Rocannon's World");
        index::scan(&library, &data, |_, _| {}).unwrap();
        let (send, heard) = mpsc::channel();
        static WRITING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        let timing = Timing { quiet: Duration::from_millis(300), longest: Duration::from_secs(3), pause: Pause::default(), held: || WRITING.load(Ordering::SeqCst), bin: no_bin };
        let watching = watch(&library, &data, timing, changes_to(send)).unwrap();
        // (the system may tell of the watching's own start a moment later)
        std::thread::sleep(Duration::from_millis(500));
        while heard.try_recv().is_ok() {}

        // Armarius's own write: the card through its `.part`, the index brought up to date (the
        // reading held between the two, which a slow disk may put further apart than the quiet)
        let rocannon = library.join("Ursula K. Le Guin/Rocannon");
        let id = index::by_card_id(&data, "r").unwrap().unwrap().id;
        let mut card = super::super::card::Card::read(&rocannon).unwrap();
        card.title = "Rocannon's World (Hainish 1)".into();
        WRITING.store(true, Ordering::SeqCst);
        card.write(&rocannon).unwrap();
        index::refresh(&library, &data, id, "Ursula K. Le Guin/Rocannon").unwrap();
        WRITING.store(false, Ordering::SeqCst);
        let heard_own = told(&heard, Duration::from_secs(2), Duration::from_millis(500));
        assert!(heard_own.is_empty(), "{heard_own:?}");

        // the book's folder moved out of the library, then back
        std::fs::rename(&rocannon, outside.join("Rocannon")).unwrap();
        let out = told(&heard, Duration::from_secs(10), Duration::from_millis(800));
        assert_eq!(out.iter().flat_map(|c| c.gone.clone()).collect::<Vec<_>>(), [id], "{out:?}");
        std::fs::rename(outside.join("Rocannon"), &rocannon).unwrap();
        let back = told(&heard, Duration::from_secs(10), Duration::from_millis(800));
        assert_eq!(back.iter().flat_map(|c| c.books.iter().map(|b| b.title.clone())).collect::<Vec<_>>(), ["Rocannon's World (Hainish 1)"], "{back:?}");

        // 40 books made outside, then moved in one after another as a sync tool does. In how many
        // readings is not asked here: a slow disk may leave the folder quiet between two renames
        // (one was seen to take 1.8 s), and that is then a reading. The grouping has its own test,
        // `events_of_one_burst_make_one_reading_and_later_ones_their_own`
        for n in 0..40 {
            write_book(&outside, &format!("Book {n}"), &format!("b{n}"), &format!("Book {n}"));
        }
        for n in 0..7 {
            std::fs::create_dir_all(library.join(format!("Author {n}"))).unwrap();
        }
        for n in 0..40 {
            std::fs::rename(outside.join(format!("Book {n}")), library.join(format!("Author {}/Book {n}", n % 7))).unwrap();
        }
        let (mut titles, until) = (Vec::new(), Instant::now() + Duration::from_secs(60));
        while titles.len() < 40 {
            let Ok(changed) = heard.recv_timeout(until.saturating_duration_since(Instant::now())) else { break };
            titles.extend(changed.books.into_iter().map(|b| b.title));
        }
        titles.sort();
        let mut brought: Vec<String> = (0..40).map(|n| format!("Book {n}")).collect();
        brought.sort();
        assert_eq!(titles, brought, "each told, and once");
        let more = told(&heard, Duration::from_millis(1500), Duration::from_millis(500));
        assert!(more.is_empty(), "{more:?}");
        assert_eq!(index::load(&data).unwrap().len(), 41);

        drop(watching);
        index::close(&data);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn the_fields_changed_from_outside_are_told_once() {
        let tmp = std::env::temp_dir().join(format!("armarius-watch-fields-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let (library, data) = (tmp.join("library"), tmp.join("data"));
        super::super::ensure_marker(&library, 0).unwrap();
        write_book(&library, "Ursula K. Le Guin/Rocannon", "r", "Rocannon's World");
        index::scan(&library, &data, |_, _| {}).unwrap();
        fields::create(&library, "Bought", fields::Kind::Text, None, 100).unwrap();
        let (send, heard) = mpsc::channel();
        let timing = Timing {
            quiet: Duration::from_millis(300),
            longest: Duration::from_secs(3),
            pause: Pause { first: Duration::from_millis(500), most: Duration::from_secs(2), calm: Duration::from_secs(60) },
            held: || false,
            bin: no_bin,
        };
        let watching = watch(&library, &data, timing, move |told| {
            fields::trace(&format!("TOLD {}", format!("{told:?}").chars().take(300).collect::<String>()));
            let _ = send.send(matches!(told, Told::Fields));
        })
        .unwrap();
        fields::trace("WATCHED");
        std::thread::sleep(Duration::from_millis(std::env::var("TRIAL_SLEEP").ok().and_then(|ms| ms.parse().ok()).unwrap_or(500)));
        while heard.try_recv().is_ok() {}
        // this Armarius's own change is no news
        fields::trace("OWN CHANGE");
        fields::create(&library, "Lent", fields::Kind::YesNo, None, 100).unwrap();
        let first = heard.recv_timeout(Duration::from_secs(2));
        assert!(first.is_err(), "FIRST {first:?}");
        // another computer's is
        let text = std::fs::read_to_string(fields::path(&library)).unwrap();
        std::fs::write(fields::path(&library), text.replace("Bought", "Bought at")).unwrap();
        assert_eq!(heard.recv_timeout(Duration::from_secs(10)), Ok(true));
        assert!(heard.recv_timeout(Duration::from_secs(2)).is_err(), "and once");
        drop(watching);
        index::close(&data);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// A sync tool brings the other version of a card, then a shelf: put together and told,
    /// without anything asked; a shelf this Armarius writes is no news.
    #[test]
    fn a_version_that_comes_is_put_together_and_a_shelf_is_told() {
        let tmp = std::env::temp_dir().join(format!("armarius-watch-together-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let (library, data) = (tmp.join("library"), tmp.join("data"));
        super::super::ensure_marker(&library, 0).unwrap();
        let folder = "Ursula K. Le Guin/Rocannon";
        write_book(&library, folder, "r", "Rocannon's World");
        index::scan(&library, &data, |_, _| {}).unwrap();
        shelves::list(&library, &data, 100).unwrap();
        let (send, heard) = mpsc::channel();
        let timing = Timing {
            quiet: Duration::from_millis(300),
            longest: Duration::from_secs(3),
            pause: Pause { first: Duration::from_millis(500), most: Duration::from_secs(2), calm: Duration::from_secs(60) },
            held: || false,
            bin: no_bin,
        };
        let watching = watch(&library, &data, timing, move |told| {
            let _ = send.send(told);
        })
        .unwrap();
        std::thread::sleep(Duration::from_millis(500));
        while heard.try_recv().is_ok() {}
        let next = |wanted: &dyn Fn(&Told) -> bool, within: u64| {
            let until = Instant::now() + Duration::from_secs(within);
            while Instant::now() < until {
                if let Ok(told) = heard.recv_timeout(Duration::from_millis(200))
                    && wanted(&told)
                {
                    return Some(told);
                }
            }
            None
        };

        let mut other = super::super::card::Card::read(&library.join(folder)).unwrap();
        // (its change keeps the card as it was, under its moment)
        std::fs::create_dir_all(library.join(folder).join("history")).unwrap();
        std::fs::copy(library.join(folder).join("book.json"), library.join(folder).join("history/20261206T090000Z-book.json")).unwrap();
        other.publisher = Some("Ace".into());
        other.changed.insert("publisher".into(), "2026-12-06T09:00:00Z".into());
        std::fs::write(library.join(folder).join("book (conflicted copy).json"), super::super::card::json_bytes(&other).unwrap()).unwrap();
        let Some(Told::Changed(changed)) = next(&|told| matches!(told, Told::Changed(changed) if changed.merged > 0), 15) else { panic!("nothing put together") };
        assert_eq!((changed.merged, changed.left, changed.books.len()), (1, 0, 1));
        assert_eq!(super::super::card::Card::read(&library.join(folder)).unwrap().publisher.as_deref(), Some("Ace"));
        assert!(!library.join(folder).join("book (conflicted copy).json").exists());

        // one that nothing proves stays, and is said once
        other.publisher = Some("Gollancz".into());
        std::fs::write(library.join(folder).join("book (1).json"), super::super::card::json_bytes(&other).unwrap()).unwrap();
        let Some(Told::Changed(changed)) = next(&|told| matches!(told, Told::Changed(changed) if changed.left > 0), 15) else { panic!("nothing said of the one left") };
        assert_eq!((changed.merged, changed.left), (0, 1));
        assert!(library.join(folder).join("book (1).json").exists());

        std::fs::write(library.join(folder).join("notes.json"), b"{}").unwrap();
        assert!(next(&|told| matches!(told, Told::Changed(changed) if changed.left > 0), 2).is_none(), "said once");

        let shelf = shelves::create(&library, &data, "To take away", None, &[], 100).unwrap();
        assert!(next(&|told| matches!(told, Told::Shelves), 2).is_none(), "this Armarius's own");
        let path = library.join(shelves::SHELVES_DIR).join(format!("{}.json", shelf.id));
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, text.replace("To take away", "On holiday")).unwrap();
        assert!(next(&|told| matches!(told, Told::Shelves), 10).is_some(), "another computer's");
        drop(watching);
        index::close(&data);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// What the watching tells of the index, sent on.
    fn changes_to(send: mpsc::Sender<Changed>) -> impl Fn(Told) + Send + 'static {
        move |told| {
            if let Told::Changed(changed) = told {
                let _ = send.send(changed);
            }
        }
    }

    #[test]
    fn a_reading_that_fails_is_told_and_its_places_are_read_at_the_next_turn() {
        let tmp = std::env::temp_dir().join(format!("armarius-watch-fails-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let (library, data) = (tmp.join("library"), tmp.join("data"));
        super::super::ensure_marker(&library, 0).unwrap();
        write_book(&library, "Ursula K. Le Guin/Rocannon", "r", "Rocannon's World");
        index::scan(&library, &data, |_, _| {}).unwrap();
        let (send, heard) = mpsc::channel();
        let timing = Timing {
            quiet: Duration::from_millis(300),
            longest: Duration::from_secs(3),
            pause: Pause { first: Duration::from_millis(500), most: Duration::from_secs(2), calm: Duration::from_secs(60) },
            held: || false,
            bin: no_bin,
        };
        let watching = watch(&library, &data, timing, move |told| {
            let _ = send.send(told);
        })
        .unwrap();
        assert!(watching.state().watched);
        std::thread::sleep(Duration::from_millis(500));
        while heard.try_recv().is_ok() {}

        // the library's mark taken away (a reading then fails: "not a library"), a book brought
        let marker = library.join(super::super::MARKER_FILE);
        std::fs::rename(&marker, tmp.join("marker")).unwrap();
        write_book(&library, "Ursula K. Le Guin/The Word for World", "w", "The Word for World Is Forest");
        let failed = heard.recv_timeout(Duration::from_secs(10)).expect("the failure told");
        let Told::State(state) = failed else { panic!("{failed:?}") };
        assert_eq!(state.reading_failed.as_ref().map(|e| e.code), Some("notALibrary"));
        assert!(state.watched);
        assert_eq!(watching.state().reading_failed.map(|e| e.code), Some("notALibrary"));

        // the mark back: the book is read at the next turn, though nothing changed since
        std::fs::rename(tmp.join("marker"), &marker).unwrap();
        let mut came = Vec::new();
        let mut recovered = false;
        let until = Instant::now() + Duration::from_secs(15);
        while (came.is_empty() || !recovered) && Instant::now() < until {
            match heard.recv_timeout(Duration::from_millis(200)) {
                Ok(Told::Changed(changed)) => came.extend(changed.books.into_iter().map(|b| b.title)),
                Ok(Told::State(state)) => recovered = state.reading_failed.is_none(),
                Ok(Told::Fields | Told::Notes(_) | Told::Reached | Told::Shelves) | Err(_) => {}
            }
        }
        assert_eq!(came, ["The Word for World Is Forest"]);
        assert!(recovered, "the window told that readings go again");
        assert!(watching.state().reading_failed.is_none());
        assert_eq!(index::load(&data).unwrap().len(), 2);

        drop(watching);
        index::close(&data);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// Past the number of folders the system lets a user watch (`fs.inotify.max_user_watches`,
    /// lowered by the workflow: `ci.yml`, "Rust, on a real Linux"), the watching is refused as a
    /// whole and says why; below it, it starts.
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "needs the system's limit lowered to 300 folders"]
    fn a_library_past_the_systems_limit_is_refused_and_said() {
        let root = std::env::temp_dir().join(format!("armarius-watch-limit-{}", std::process::id()));
        let (library, data) = (root.join("books"), root.join("data"));
        std::fs::create_dir_all(&data).unwrap();
        for n in 0..150 {
            std::fs::create_dir_all(library.join("Ada Quill").join(format!("Lantern {n}"))).unwrap();
        }
        assert!(watch(&library, &data, Timing::default(), |_| {}).is_ok());
        for n in 150..400 {
            std::fs::create_dir_all(library.join("Ada Quill").join(format!("Lantern {n}"))).unwrap();
        }
        let refused = watch(&library, &data, Timing::default(), |_| {}).err().expect("refused").to_string();
        assert!(refused.contains("watch limit reached"), "{refused}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn what_is_read_is_not_a_change() {
        let root = std::env::temp_dir().join(format!("armarius-watch-read-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (library, data) = (root.join("books"), root.join("data"));
        std::fs::create_dir_all(&data).unwrap();
        super::super::ensure_marker(&library, 0).unwrap();
        write_book(&library, "Le Guin/Earthsea", "1", "Earthsea");
        let (send, events) = mpsc::channel::<notify::Result<Event>>();
        let mut watcher = RecommendedWatcher::new(send, config()).unwrap();
        watcher.watch(&library, RecursiveMode::Recursive).unwrap();
        let card = library.join("Le Guin/Earthsea").join(CARD_FILE);
        let read = || {
            std::fs::read(&card).unwrap();
            assert_eq!(std::fs::read_dir(library.join("Le Guin")).unwrap().count(), 1);
            index::scan(&library, &data, |_, _| {}).unwrap();
        };
        // (macOS may still tell of what was made just before, and Windows writes the date of a
        // folder just made when it is first read: once, and not at each reading)
        read();
        while events.recv_timeout(Duration::from_millis(700)).is_ok() {}
        (0..3).for_each(|_| read());
        let heard: Vec<_> = std::iter::from_fn(|| events.recv_timeout(Duration::from_millis(700)).ok()).collect();
        let real = std::fs::canonicalize(&library).unwrap();
        let places: Vec<_> = heard.iter().flatten().flat_map(|e| &e.paths).filter_map(|p| place(&library, &data, p).or_else(|| place(&real, &data, p))).collect();
        assert!(places.is_empty(), "{heard:?}");
        std::fs::write(&card, std::fs::read(&card).unwrap()).unwrap();
        assert!(events.recv_timeout(Duration::from_secs(5)).is_ok(), "what is written is told");
        index::close(&data);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The folder of a test that uses the user's own recycle bin: at its end, whether the test passed
    /// or not, what it left in the bin is taken out of it, and the folder is removed.
    #[cfg(windows)]
    struct OutOfTheBin(PathBuf);

    #[cfg(windows)]
    impl Drop for OutOfTheBin {
        fn drop(&mut self) {
            // (one by one: one that cannot come back does not keep the others there)
            for item in trash::os_limited::list().into_iter().flatten().filter(|item| item.original_path().starts_with(&self.0)) {
                let _ = std::fs::create_dir_all(&item.original_parent);
                let _ = trash::os_limited::restore_all([item]);
            }
            index::close(&self.0.join("data"));
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// What the maintainer met: books removed in Armarius (to the recycle bin), then put back
    /// from the recycle bin by the system's own "Restore".
    #[cfg(windows)]
    #[test]
    fn books_put_back_from_the_recycle_bin_come_back() {
        // (the user's own recycle bin, where the books are put back at once; not on a CI runner,
        // whose service account may have none)
        if std::env::var_os("CI").is_some() {
            return;
        }
        let tmp = std::env::temp_dir().join(format!("armarius-watch-bin-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let _leftovers = OutOfTheBin(tmp.clone());
        let (library, data) = (tmp.join("library"), tmp.join("data"));
        super::super::ensure_marker(&library, 0).unwrap();
        for n in 0..3 {
            write_book(&library, &format!("Ursula K. Le Guin/Binned {n}"), &format!("bin-{n}"), &format!("Binned {n}"));
        }
        index::scan(&library, &data, |_, _| {}).unwrap();
        let (send, heard) = mpsc::channel();
        static REMOVING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        let timing = Timing { quiet: Duration::from_millis(300), longest: Duration::from_secs(3), pause: Pause::default(), held: || REMOVING.load(Ordering::SeqCst), bin: no_bin };
        let watching = watch(&library, &data, timing, changes_to(send)).unwrap();
        std::thread::sleep(Duration::from_millis(500));
        while heard.try_recv().is_ok() {}

        // removed as "Remove" on several books does: each binned, then forgotten, the reading held
        // until the last is (the bin may take longer than the folder has to be quiet)
        REMOVING.store(true, Ordering::SeqCst);
        for n in 0..3 {
            let id = index::by_card_id(&data, &format!("bin-{n}")).unwrap().unwrap().id;
            let gone = super::super::edit::remove(&library, &data, id).unwrap();
            assert!(!library.join(format!("Ursula K. Le Guin/Binned {n}")).exists(), "{gone:?}");
        }
        REMOVING.store(false, Ordering::SeqCst);
        let removed = told(&heard, Duration::from_secs(3), Duration::from_millis(800));
        assert!(removed.is_empty(), "already out of the index: nothing to tell, {removed:?}");
        assert!(index::load(&data).unwrap().is_empty());

        // (the author's folder went with its last book: the system's "Restore" makes it again)
        let author = library.join("Ursula K. Le Guin");
        std::fs::create_dir_all(&author).unwrap();
        let binned: Vec<trash::TrashItem> = trash::os_limited::list().unwrap().into_iter().filter(|item| item.original_parent == author).collect();
        assert_eq!(binned.len(), 3);
        trash::os_limited::restore_all(binned).unwrap();
        // (told in one time or in several, however far apart)
        let (mut titles, until) = (BTreeSet::new(), Instant::now() + Duration::from_secs(20));
        while titles.len() < 3 {
            let Ok(changed) = heard.recv_timeout(until.saturating_duration_since(Instant::now())) else { break };
            titles.extend(changed.books.into_iter().map(|b| b.title));
        }
        assert_eq!(titles.into_iter().collect::<Vec<_>>(), ["Binned 0", "Binned 1", "Binned 2"]);
        assert_eq!(index::load(&data).unwrap().len(), 3);
        drop(watching);
    }
}
