//! The library folder watched: a book that comes, changes or goes from outside Armarius (put back
//! from the recycle bin, moved in or out by hand, brought by a sync tool) shows without "Read the
//! library again".
//!
//! The system tells what changed under the folder (`ReadDirectoryChangesW` on Windows, FSEvents on
//! macOS, through the `notify` crate). Each path is turned into the place of the index it touches
//! (`place`): a book's folder, or an author's folder when one comes or goes whole. Paths that
//! cannot change what the index holds are let go there: Armarius's own folder (`.armarius`), the
//! files a write leaves half made (`….part`), a book's `history` and `extras`, its files other
//! than the card and the cover.
//!
//! The places are gathered until the folder has been quiet for a moment (`Settle`), or for a few
//! seconds at most while it never is: a sync tool bringing 500 books, or a restore of 40 folders,
//! makes one reading, of those places only (`index::read_places`). What Armarius wrote itself is
//! in the index already: the reading looks at the card and the cover, finds them as the index has
//! them, and has nothing to tell. While a job writes many books (adding, a batch of "To
//! organize", a merge, a conversion) the reading waits for its end (`hold`). When the system says
//! it lost track (too much at once), the whole folder is read, once.
//!
//! A folder that cannot be watched (a network share that does not tell, a disk unplugged) is not
//! watched: Armarius works as it did, and "Read the library again" is still there.

use super::MARKER_FILE;
use super::card::{CARD_FILE, COVER_FILE};
use super::index::{self, Changed};
use crate::durable::PART;
use crate::error::AppResult;
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::{BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

/// How long the folder stays quiet before what changed in it is read.
pub const QUIET: Duration = Duration::from_millis(1500);
/// How long changes that never stop are gathered before they are read all the same.
pub const LONGEST: Duration = Duration::from_secs(10);
/// How many times a card that could not be read (being written) is looked at again.
const TRIES: u32 = 5;

/// What a changed path touches in the index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// A book's folder, `Author/Title`.
    Book(String),
    /// An author's folder, come or gone whole (or a file at the library's root).
    Author(String),
}

/// The place of the index a changed path touches, or None when it touches none. `library` is the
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
    if first.starts_with('.') || first == MARKER_FILE || last.ends_with(PART) {
        return None;
    }
    match parts.len() {
        1 => Some(Place::Author(first.clone())),
        2 => Some(Place::Book(format!("{first}/{}", parts[1]))),
        3 => {
            let name = parts[2].to_lowercase();
            (name == CARD_FILE || name == COVER_FILE).then(|| Place::Book(format!("{first}/{}", parts[1])))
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
    /// The whole folder is to be read: the system lost track of what changed.
    pub whole: bool,
}

impl Places {
    fn is_empty(&self) -> bool {
        self.books.is_empty() && self.authors.is_empty() && !self.whole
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
}

impl Settle {
    pub fn new(quiet: Duration, longest: Duration) -> Self {
        Settle { quiet, longest, places: Places::default(), first: None, last: None }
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
        };
        self.touched(now);
    }

    /// The whole folder is to be read.
    pub fn note_whole(&mut self, now: Instant) {
        self.places.whole = true;
        self.touched(now);
    }

    /// An event of the system: its paths, or the whole folder when it lost track.
    pub fn note_event(&mut self, library: &Path, data: &Path, event: &Event, now: Instant) {
        if event.need_rescan() {
            self.note_whole(now);
            return;
        }
        for path in &event.paths {
            if let Some(place) = place(library, data, path) {
                self.note(place, now);
            }
        }
    }

    /// How long to wait for the next event before looking again: None while nothing is
    /// gathered (wait for an event however long), and `quiet` while a job holds the reading.
    pub fn wait(&self, now: Instant, held: bool) -> Option<Duration> {
        let (first, last) = (self.first?, self.last?);
        if held {
            return Some(self.quiet);
        }
        let due = (last + self.quiet).min(first + self.longest);
        Some(due.saturating_duration_since(now))
    }

    /// The places to read now, if the folder has been quiet long enough (or changes have been
    /// gathered for `longest`) and no job holds the reading; they are taken out.
    pub fn take(&mut self, now: Instant, held: bool) -> Option<Places> {
        let (first, last) = (self.first?, self.last?);
        if held || self.places.is_empty() {
            return None;
        }
        if now.duration_since(last) < self.quiet && now.duration_since(first) < self.longest {
            return None;
        }
        self.first = None;
        self.last = None;
        Some(std::mem::take(&mut self.places))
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

/// A library folder being watched; the watching stops when this is dropped.
pub struct Watching {
    folder: PathBuf,
    broken: Arc<AtomicBool>,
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
        self.broken.load(Ordering::SeqCst)
    }
}

/// How the watching waits and what holds it: `QUIET`, `LONGEST` and `held` in the application,
/// shorter in the tests.
#[derive(Clone, Copy)]
pub struct Timing {
    pub quiet: Duration,
    pub longest: Duration,
    pub held: fn() -> bool,
}

impl Default for Timing {
    fn default() -> Self {
        Timing { quiet: QUIET, longest: LONGEST, held }
    }
}

/// Reads the places gathered: those places, or the whole folder.
fn read(library: &Path, data: &Path, places: &Places) -> AppResult<Changed> {
    if places.whole {
        index::scan(library, data, |_, _| {})?;
        return Ok(Changed { whole: true, ..Default::default() });
    }
    let books: Vec<String> = places.books.iter().cloned().collect();
    let authors: Vec<String> = places.authors.iter().cloned().collect();
    index::read_places(library, data, &books, &authors)
}

/// Watches the library folder, and tells `tell` what changed in the index each time what the
/// system reported has been read (nothing when nothing the window shows changed). Fails when
/// the folder cannot be watched.
pub fn watch(library: &Path, data: &Path, timing: Timing, tell: impl Fn(Changed) + Send + 'static) -> notify::Result<Watching> {
    let (send, events) = mpsc::channel::<notify::Result<Event>>();
    let mut watcher = notify::recommended_watcher(send)?;
    watcher.watch(library, RecursiveMode::Recursive)?;
    let broken = Arc::new(AtomicBool::new(false));
    let (folder, data_dir) = (library.to_path_buf(), data.to_path_buf());
    // the paths the system gives may be the folder's real name (macOS gives /private/var for /var)
    let real = std::fs::canonicalize(library).ok().filter(|real| real != library);
    let real_data = std::fs::canonicalize(data).unwrap_or_else(|_| data.to_path_buf());
    let lost = broken.clone();
    std::thread::Builder::new()
        .name("library-watch".into())
        .spawn(move || {
            let mut settle = Settle::new(timing.quiet, timing.longest);
            let mut tries: HashMap<String, u32> = HashMap::new();
            loop {
                let got = match settle.wait(Instant::now(), (timing.held)()) {
                    None => events.recv().map_err(|_| RecvTimeoutError::Disconnected),
                    Some(wait) => events.recv_timeout(wait),
                };
                match got {
                    Ok(Ok(event)) => {
                        let now = Instant::now();
                        let before = settle.places.clone();
                        settle.note_event(&folder, &data_dir, &event, now);
                        if let Some(real) = &real
                            && settle.places == before
                        {
                            settle.note_event(real, &real_data, &event, now);
                        }
                    }
                    Ok(Err(_)) => {
                        // (the folder went, or the system lost track: one reading of it all, which
                        // fails quietly if it is gone)
                        if !folder.exists() {
                            lost.store(true, Ordering::SeqCst);
                        }
                        settle.note_whole(Instant::now());
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
                let Some(places) = settle.take(Instant::now(), (timing.held)()) else {
                    continue;
                };
                let Ok(changed) = read(&folder, &data_dir, &places) else {
                    continue;
                };
                for folder in &changed.unread {
                    let tried = tries.entry(folder.clone()).or_default();
                    *tried += 1;
                    if *tried <= TRIES {
                        settle.note(Place::Book(folder.clone()), Instant::now());
                    }
                }
                tries.retain(|folder, _| changed.unread.contains(folder));
                if !changed.is_empty() {
                    tell(changed);
                }
            }
        })
        .map_err(notify::Error::io)?;
    Ok(Watching { folder: library.to_path_buf(), broken, _watcher: watcher })
}

#[cfg(test)]
mod tests {
    use super::*;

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
        // what Armarius writes beside the card and the cover, and what the index does not hold
        for own in [
            "Le Guin/Earthsea/book.json.part",
            "Le Guin/Earthsea/cover.jpg.part",
            "Le Guin/Earthsea/history",
            "Le Guin/Earthsea/history/book-2026.json",
            "Le Guin/Earthsea/extras/map.png",
            "Le Guin/Earthsea/Earthsea - Le Guin.epub",
            ".armarius/shelves.json",
            ".armarius",
            "armarius.json",
            "armarius.json.part",
            "Le Guin.part",
        ] {
            assert_eq!(p(own), None, "{own}");
        }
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
        let timing = Timing { quiet: Duration::from_millis(300), longest: Duration::from_secs(3), held: || false };
        let watching = watch(&library, &data, timing, move |changed| send.send(changed).unwrap()).unwrap();
        // (the system may tell of the watching's own start a moment later)
        std::thread::sleep(Duration::from_millis(500));
        while heard.try_recv().is_ok() {}

        // Armarius's own write: the card through its `.part`, the index brought up to date
        let rocannon = library.join("Ursula K. Le Guin/Rocannon");
        let id = index::by_card_id(&data, "r").unwrap().unwrap().id;
        let mut card = super::super::card::Card::read(&rocannon).unwrap();
        card.title = "Rocannon's World (Hainish 1)".into();
        card.write(&rocannon).unwrap();
        index::refresh(&library, &data, id, "Ursula K. Le Guin/Rocannon").unwrap();
        let heard_own = told(&heard, Duration::from_secs(2), Duration::from_millis(500));
        assert!(heard_own.is_empty(), "{heard_own:?}");

        // the book's folder moved out of the library, then back
        std::fs::rename(&rocannon, outside.join("Rocannon")).unwrap();
        let out = told(&heard, Duration::from_secs(10), Duration::from_millis(800));
        assert_eq!(out.iter().flat_map(|c| c.gone.clone()).collect::<Vec<_>>(), [id], "{out:?}");
        std::fs::rename(outside.join("Rocannon"), &rocannon).unwrap();
        let back = told(&heard, Duration::from_secs(10), Duration::from_millis(800));
        assert_eq!(back.iter().flat_map(|c| c.books.iter().map(|b| b.title.clone())).collect::<Vec<_>>(), ["Rocannon's World (Hainish 1)"], "{back:?}");

        // a burst: 40 books brought at once, told in one go (or two, should the system be slow)
        for n in 0..40 {
            write_book(&library, &format!("Author {}/Book {n}", n % 7), &format!("b{n}"), &format!("Book {n}"));
        }
        let burst = told(&heard, Duration::from_secs(15), Duration::from_millis(1500));
        assert_eq!(burst.iter().map(|c| c.books.len()).sum::<usize>(), 40, "{burst:?}");
        assert!(burst.len() <= 2, "{} readings for one burst", burst.len());
        assert_eq!(index::load(&data).unwrap().len(), 41);

        drop(watching);
        index::close(&data);
        let _ = std::fs::remove_dir_all(&tmp);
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
        let (library, data) = (tmp.join("library"), tmp.join("data"));
        super::super::ensure_marker(&library, 0).unwrap();
        for n in 0..3 {
            write_book(&library, &format!("Ursula K. Le Guin/Binned {n}"), &format!("bin-{n}"), &format!("Binned {n}"));
        }
        index::scan(&library, &data, |_, _| {}).unwrap();
        let (send, heard) = mpsc::channel();
        let timing = Timing { quiet: Duration::from_millis(300), longest: Duration::from_secs(3), held: || false };
        let watching = watch(&library, &data, timing, move |changed| send.send(changed).unwrap()).unwrap();
        std::thread::sleep(Duration::from_millis(500));
        while heard.try_recv().is_ok() {}

        // removed as `book_remove` and "Remove" on several books do: forgotten, then binned
        let dirs: Vec<PathBuf> = (0..3).map(|n| library.join(format!("Ursula K. Le Guin/Binned {n}"))).collect();
        for (n, dir) in dirs.iter().enumerate() {
            let id = index::by_card_id(&data, &format!("bin-{n}")).unwrap().unwrap().id;
            index::forget(&data, id).unwrap();
            trash::delete(dir).unwrap();
        }
        let removed = told(&heard, Duration::from_secs(3), Duration::from_millis(800));
        assert!(removed.is_empty(), "already out of the index: nothing to tell, {removed:?}");
        assert!(index::load(&data).unwrap().is_empty());

        let binned: Vec<trash::TrashItem> = trash::os_limited::list().unwrap().into_iter().filter(|item| dirs.contains(&item.original_path())).collect();
        assert_eq!(binned.len(), 3);
        trash::os_limited::restore_all(binned).unwrap();
        let back = told(&heard, Duration::from_secs(10), Duration::from_millis(1000));
        let mut titles: Vec<String> = back.iter().flat_map(|c| c.books.iter().map(|b| b.title.clone())).collect();
        titles.sort();
        assert_eq!(titles, ["Binned 0", "Binned 1", "Binned 2"], "{back:?}");
        assert_eq!(index::load(&data).unwrap().len(), 3);

        drop(watching);
        index::close(&data);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
