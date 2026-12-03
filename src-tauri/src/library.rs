//! Importing a calibre library: copy of the database, cover thumbnails.
//! Nothing is ever written to the calibre library itself.

use crate::calibre::{self, Book};
use crate::error::{AppError, AppResult};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::ImageReader;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Thumbnail height: enough to stay sharp on a high-density screen.
const THUMB_HEIGHT: u32 = 360;
const THUMB_QUALITY: u8 = 82;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    /// The calibre library the books were read from; empty for a library that never had one.
    #[serde(default)]
    pub calibre_library: String,
    /// Seconds since 1970.
    pub imported_at: u64,
    /// Armarius's own library folder, once it has been created. The books are then read from
    /// it, and the calibre library is no longer used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library_folder: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LibraryView {
    /// "calibre": a calibre library, read only. "folder": Armarius's own library.
    pub kind: &'static str,
    pub calibre_library: String,
    /// Armarius's library folder, when there is one.
    pub folder: Option<String>,
    /// False when that folder cannot be reached (disk unplugged, sync folder not mounted): the
    /// books shown are the ones known at the last opening.
    pub folder_reachable: bool,
    pub imported_at: u64,
    pub thumbs_dir: String,
    pub books: Vec<Book>,
    /// Time taken to read the database, in milliseconds.
    pub load_ms: u128,
    /// The folder had to be read again to open the library (an index deleted, or made by an
    /// earlier version) and that reading failed: the books shown are the ones the index already
    /// held, and the next opening tries again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reading_failed: Option<AppError>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    /// "database" or "covers" for an import. For a reading of the library folder (see
    /// `folder::index::scan_in_steps`): "books", "cards", "covers".
    pub step: &'static str,
    pub done: usize,
    pub total: usize,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub view: LibraryView,
    pub thumbs_made: usize,
    pub thumbs_reused: usize,
    pub covers_failed: Vec<i64>,
    pub seconds: f64,
}

pub fn snapshot_path(data: &Path) -> PathBuf {
    data.join("calibre").join("metadata.db")
}

pub fn thumbs_dir(data: &Path) -> PathBuf {
    data.join("thumbs")
}

fn config_path(data: &Path) -> PathBuf {
    data.join("config.json")
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub fn read_config(data: &Path) -> Option<Config> {
    let text = fs::read_to_string(config_path(data)).ok()?;
    serde_json::from_str(&text).ok()
}

pub(crate) fn write_config(data: &Path, config: &Config) -> AppResult<()> {
    let text = serde_json::to_string_pretty(config).map_err(AppError::io)?;
    crate::durable::write(&config_path(data), text.as_bytes())?;
    Ok(())
}

type Report = dyn Fn(Progress) + Send + Sync;

static REPORT: OnceLock<Box<Report>> = OnceLock::new();

/// Where the progress of a reading of the folder made to open the library goes (to the window, as
/// "library-reading" events). Set once, when the application starts; a second call changes
/// nothing.
pub fn report_readings(report: impl Fn(Progress) + Send + Sync + 'static) {
    let _ = REPORT.set(Box::new(report));
}

/// A reading of the library folder under way, and how it ended once it has.
#[derive(Default)]
struct Reading {
    outcome: Mutex<Option<AppResult<()>>>,
    ended: Condvar,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The readings under way, by data folder.
fn readings() -> MutexGuard<'static, HashMap<PathBuf, Arc<Reading>>> {
    static READINGS: OnceLock<Mutex<HashMap<PathBuf, Arc<Reading>>>> = OnceLock::new();
    lock(READINGS.get_or_init(Default::default))
}

/// Ends the reading led here, however it ends (a panic included): its outcome is given to those
/// who wait for it, and the next request will look at the index again.
struct Leading<'a> {
    reading: &'a Reading,
    data: &'a Path,
    outcome: Option<AppResult<()>>,
}

impl Drop for Leading<'_> {
    fn drop(&mut self) {
        let outcome = self.outcome.take().unwrap_or_else(|| Err(AppError::new("internal", "the reading of the library folder stopped")));
        readings().remove(self.data);
        *lock(&self.reading.outcome) = Some(outcome);
        self.reading.ended.notify_all();
    }
}

/// True when the folder has to be read before the library is opened: the index was deleted, or
/// was made by a version that kept less of each book (it could not be searched).
fn needs_reading(data: &Path) -> bool {
    !crate::folder::index::index_path(data).exists() || crate::folder::index::stale(data)
}

/// Brings the index up to date with the folder when it has to be. One reading per data folder at
/// a time: a request that comes while one is under way (the window asks for the library and for
/// the releases at the same instant) waits for it and takes its outcome, instead of reading the
/// folder a second time.
fn bring_up_to_date(folder: &Path, data: &Path, progress: &(dyn Fn(Progress) + Sync)) -> AppResult<()> {
    let (reading, leads) = {
        let mut all = readings();
        match all.get(data) {
            Some(reading) => (reading.clone(), false),
            None => {
                if !needs_reading(data) {
                    return Ok(());
                }
                let reading = Arc::new(Reading::default());
                all.insert(data.to_path_buf(), reading.clone());
                #[cfg(test)]
                tests::started(data);
                (reading, true)
            }
        }
    };
    if !leads {
        let mut outcome = lock(&reading.outcome);
        loop {
            if let Some(outcome) = outcome.as_ref() {
                return outcome.clone();
            }
            outcome = reading.ended.wait(outcome).unwrap_or_else(PoisonError::into_inner);
        }
    }
    let mut leading = Leading { reading: &reading, data, outcome: None };
    // (a panic while reading, in a cover's picture say, is a failure like another: the library
    // still opens)
    let read = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        crate::folder::index::scan_in_steps(folder, data, |step| {
            progress(step.clone());
            if let Some(report) = REPORT.get() {
                report(step);
            }
        })
    }));
    let outcome = match read {
        Ok(read) => read.map(|_| ()),
        Err(_) => Err(AppError::new("internal", "the reading of the library folder stopped")),
    };
    leading.outcome = Some(outcome.clone());
    outcome
}

/// Opens the library imported earlier, if there is one.
pub fn load(data: &Path) -> AppResult<Option<LibraryView>> {
    load_reporting(data, &|_| {})
}

/// `load`, telling `progress` how the reading of the folder goes, when one is needed and is
/// led by this call.
pub(crate) fn load_reporting(data: &Path, progress: &(dyn Fn(Progress) + Sync)) -> AppResult<Option<LibraryView>> {
    let Some(config) = read_config(data) else {
        return Ok(None);
    };
    if let Some(folder) = &config.library_folder {
        let started = Instant::now();
        let reachable = crate::folder::read_marker(Path::new(folder)).is_some();
        // A reading that fails does not keep the library shut: the books the index holds are
        // shown, and the failure with them.
        let reading_failed = if reachable { bring_up_to_date(Path::new(folder), data, progress).err() } else { None };
        let books = crate::folder::index::load(data)?;
        return Ok(Some(LibraryView {
            kind: "folder",
            calibre_library: config.calibre_library,
            folder: Some(folder.clone()),
            folder_reachable: reachable,
            imported_at: config.imported_at,
            thumbs_dir: thumbs_dir(data).to_string_lossy().into_owned(),
            books,
            load_ms: started.elapsed().as_millis(),
            reading_failed,
        }));
    }
    let db = snapshot_path(data);
    if !db.exists() {
        return Ok(None);
    }
    let started = Instant::now();
    let books = calibre::read_books(&db)?;
    Ok(Some(LibraryView {
        kind: "calibre",
        calibre_library: config.calibre_library,
        folder: None,
        folder_reachable: true,
        imported_at: config.imported_at,
        thumbs_dir: thumbs_dir(data).to_string_lossy().into_owned(),
        books,
        load_ms: started.elapsed().as_millis(),
        reading_failed: None,
    }))
}

/// Each book's summary as plain text (books without one left out), for the search of "To
/// organize".
pub fn about_texts(data: &Path) -> AppResult<HashMap<i64, String>> {
    let Some(config) = read_config(data) else {
        return Ok(HashMap::new());
    };
    if let Some(folder) = &config.library_folder {
        return crate::folder::index::about_texts(Path::new(folder), data);
    }
    let db = snapshot_path(data);
    if !db.exists() {
        return Ok(HashMap::new());
    }
    let conn = calibre::open_read_only(&db)?;
    let mut stmt = conn.prepare("SELECT book, text FROM comments").map_err(|e| AppError::new("databaseUnreadable", e))?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))).map_err(|e| AppError::new("databaseUnreadable", e))?;
    let mut out = HashMap::new();
    for (id, html) in rows.flatten() {
        let text = crate::bookfile::plain(&html).split_whitespace().collect::<Vec<_>>().join(" ");
        if !text.is_empty() {
            out.insert(id, text);
        }
    }
    Ok(out)
}

/// Copies the calibre database into Armarius's folder, through a temporary
/// file so that a half-written copy is never left behind.
pub(crate) fn copy_database(library: &Path, data: &Path) -> AppResult<()> {
    let source = library.join("metadata.db");
    if !source.is_file() {
        return Err(AppError::new("notCalibreLibrary", library.display()));
    }
    let target = snapshot_path(data);
    let dir = target.parent().expect("snapshot folder");
    fs::create_dir_all(dir)?;
    let tmp = dir.join("metadata.db.tmp");
    fs::copy(&source, &tmp).map_err(|e| AppError::new("copyFailed", e))?;
    // When calibre runs in WAL mode, the latest changes are in metadata.db-wal.
    let wal = library.join("metadata.db-wal");
    let tmp_wal = dir.join("metadata.db.tmp-wal");
    if wal.is_file() {
        fs::copy(&wal, &tmp_wal).map_err(|e| AppError::new("copyFailed", e))?;
    } else {
        let _ = fs::remove_file(&tmp_wal);
    }
    // Make sure the copy can be read before replacing the previous one.
    calibre::open_read_only(&tmp)?
        .query_row("SELECT count(*) FROM books", [], |r| r.get::<_, i64>(0))
        .map_err(|e| AppError::new("databaseUnreadable", e))?;
    let _ = fs::remove_file(dir.join("metadata.db-wal"));
    fs::rename(&tmp, &target)?;
    if tmp_wal.is_file() {
        fs::rename(&tmp_wal, dir.join("metadata.db-wal"))?;
    }
    Ok(())
}

fn modified(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).and_then(|m| m.modified()).ok()
}

pub(crate) enum Thumb {
    Made,
    Reused,
}

/// Makes a cover's thumbnail. Unless `force` is set, a thumbnail newer than the cover is kept.
pub(crate) fn make_thumb(source: &Path, target: &Path, force: bool) -> Result<Thumb, String> {
    if !force
        && let (Some(src), Some(dst)) = (modified(source), modified(target))
        && dst >= src {
            return Ok(Thumb::Reused);
        }
    let image = ImageReader::open(source)
        .map_err(|e| e.to_string())?
        .with_guessed_format()
        .map_err(|e| e.to_string())?
        .decode()
        .map_err(|e| e.to_string())?;
    let image = if image.height() > THUMB_HEIGHT {
        let width = ((image.width() as f64) * (THUMB_HEIGHT as f64) / (image.height() as f64)).round() as u32;
        image.resize_exact(width.max(1), THUMB_HEIGHT, FilterType::Triangle)
    } else {
        image
    };
    let tmp = target.with_extension("jpg.tmp");
    {
        let file = fs::File::create(&tmp).map_err(|e| e.to_string())?;
        let mut encoder = JpegEncoder::new_with_quality(BufWriter::new(file), THUMB_QUALITY);
        encoder.encode_image(&image.to_rgb8()).map_err(|e| e.to_string())?;
    }
    fs::rename(&tmp, target).map_err(|e| e.to_string())?;
    Ok(Thumb::Made)
}

pub fn import<F>(library: &Path, data: &Path, progress: F) -> AppResult<ImportReport>
where
    F: Fn(Progress) + Sync,
{
    let started = Instant::now();
    progress(Progress { step: "database", done: 0, total: 1 });
    copy_database(library, data)?;

    let read_started = Instant::now();
    let books = calibre::read_books(&snapshot_path(data))?;
    let load_ms = read_started.elapsed().as_millis();

    let thumbs = thumbs_dir(data);
    fs::create_dir_all(&thumbs)?;
    let with_cover: Vec<&Book> = books.iter().filter(|b| b.has_cover).collect();
    let total = with_cover.len();
    let done = AtomicUsize::new(0);
    let made = AtomicUsize::new(0);
    let reused = AtomicUsize::new(0);
    progress(Progress { step: "covers", done: 0, total });

    let mut failed: Vec<i64> = with_cover
        .par_iter()
        .filter_map(|book| {
            let source = library.join(&book.path).join("cover.jpg");
            let target = thumbs.join(format!("{}.jpg", book.id));
            let result = make_thumb(&source, &target, false);
            let n = done.fetch_add(1, Ordering::Relaxed) + 1;
            if n.is_multiple_of(25) || n == total {
                progress(Progress { step: "covers", done: n, total });
            }
            match result {
                Ok(Thumb::Made) => {
                    made.fetch_add(1, Ordering::Relaxed);
                    None
                }
                Ok(Thumb::Reused) => {
                    reused.fetch_add(1, Ordering::Relaxed);
                    None
                }
                Err(_) => Some(book.id),
            }
        })
        .collect();

    // Remove thumbnails of books that are no longer in the library.
    let keep: HashSet<String> = books.iter().map(|b| format!("{}.jpg", b.id)).collect();
    if let Ok(entries) = fs::read_dir(&thumbs) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !keep.contains(&name) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    // Reading calibre again does not undo the move to Armarius's own library folder.
    let library_folder = read_config(data).and_then(|c| c.library_folder);
    let config = Config { calibre_library: library.to_string_lossy().into_owned(), imported_at: now(), library_folder };
    write_config(data, &config)?;

    failed.sort_unstable();
    Ok(ImportReport {
        view: LibraryView {
            kind: "calibre",
            calibre_library: config.calibre_library,
            folder: None,
            folder_reachable: true,
            imported_at: config.imported_at,
            thumbs_dir: thumbs.to_string_lossy().into_owned(),
            books,
            load_ms,
            reading_failed: None,
        },
        thumbs_made: made.into_inner(),
        thumbs_reused: reused.into_inner(),
        covers_failed: failed,
        seconds: started.elapsed().as_secs_f64(),
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::folder::card::{Card, CARD_FORMAT};
    use crate::folder::index;
    use std::sync::mpsc;
    use std::time::Duration;

    /// How many readings of the folder each data folder has seen start.
    fn started_by_folder() -> MutexGuard<'static, HashMap<PathBuf, usize>> {
        static STARTED: OnceLock<Mutex<HashMap<PathBuf, usize>>> = OnceLock::new();
        lock(STARTED.get_or_init(Default::default))
    }

    pub(super) fn started(data: &Path) {
        *started_by_folder().entry(data.to_path_buf()).or_default() += 1;
    }

    pub(crate) fn readings_started(data: &Path) -> usize {
        started_by_folder().get(data).copied().unwrap_or(0)
    }

    /// The requests waiting on the reading under way for this data folder.
    pub(crate) fn waiting(data: &Path) -> usize {
        // (one count for the list of readings, one for the request that leads)
        readings().get(data).map_or(0, |reading| Arc::strong_count(reading).saturating_sub(2))
    }

    /// Waits until `ready` is true; false after five seconds.
    pub(crate) fn eventually(ready: impl Fn() -> bool) -> bool {
        for _ in 0..500 {
            if ready() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }

    /// A library folder of `count` books with a cover each, opened once, then left as an earlier
    /// Armarius leaves its index: of an older version, thumbnails named by number. Returns the
    /// temporary folder, the data folder and the books' (number, title) as first opened.
    pub(crate) fn older_library(name: &str, count: usize) -> (PathBuf, PathBuf, Vec<(i64, String)>) {
        let tmp = std::env::temp_dir().join(format!("armarius-library-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data) = (tmp.join("library"), tmp.join("data"));
        crate::folder::ensure_marker(&library, 0).unwrap();
        for n in 0..count {
            let dir = library.join("Ursula K. Le Guin").join(format!("Book {n:03}"));
            fs::create_dir_all(&dir).unwrap();
            Card { format: CARD_FORMAT, id: format!("card-{n}"), title: format!("Book {n:03}"), authors: vec!["Ursula K. Le Guin".into()], ..Default::default() }
                .write(&dir)
                .unwrap();
            image::RgbImage::new(20, 30).save(dir.join(crate::folder::card::COVER_FILE)).unwrap();
        }
        fs::create_dir_all(&data).unwrap();
        write_config(&data, &Config { calibre_library: String::new(), imported_at: 0, library_folder: Some(library.to_string_lossy().into_owned()) }).unwrap();
        let first = load(&data).unwrap().unwrap();
        assert!(first.reading_failed.is_none());
        let books: Vec<(i64, String)> = first.books.iter().map(|b| (b.id, b.title.clone())).collect();
        assert_eq!(books.len(), count);
        rusqlite::Connection::open(index::index_path(&data)).unwrap().execute("UPDATE meta SET value = '4' WHERE key = 'version'", []).unwrap();
        // (0.4.0 named every thumbnail by the book's number: none is named by its card yet)
        for (n, (id, _)) in books.iter().enumerate() {
            fs::remove_file(thumbs_dir(&data).join(index::thumb_name(&format!("card-{n}")))).unwrap();
            fs::write(thumbs_dir(&data).join(format!("{id}.jpg")), b"whose cover?").unwrap();
        }
        (tmp, data, books)
    }

    fn numbers(view: &LibraryView) -> Vec<(i64, String)> {
        view.books.iter().map(|b| (b.id, b.title.clone())).collect()
    }

    #[test]
    fn two_openings_at_once_read_an_older_index_once() {
        let (tmp, data, before) = older_library("once", 30);
        assert!(index::stale(&data));
        let readings_before = readings_started(&data);

        // the first request leads the reading; the test holds it at its first step
        let (begun, wait_begun) = mpsc::channel::<()>();
        let (go_on, gate) = mpsc::channel::<()>();
        type Steps = Vec<(&'static str, usize, usize)>;
        let steps: Arc<Mutex<Steps>> = Arc::default();
        let first = {
            let (data, steps) = (data.clone(), steps.clone());
            let gate = Mutex::new(gate);
            std::thread::spawn(move || {
                load_reporting(&data, &|step| {
                    if lock(&steps).is_empty() {
                        begun.send(()).unwrap();
                        lock(&gate).recv().unwrap();
                    }
                    lock(&steps).push((step.step, step.done, step.total));
                })
            })
        };
        wait_begun.recv_timeout(Duration::from_secs(20)).unwrap();
        // the second comes while the folder is being read: it waits for that reading, and starts none
        let second = {
            let data = data.clone();
            std::thread::spawn(move || load_reporting(&data, &|_| panic!("the second request led a reading")))
        };
        assert!(eventually(|| waiting(&data) == 1));
        assert!(!second.is_finished());
        go_on.send(()).unwrap();

        let (first, second) = (first.join().unwrap().unwrap().unwrap(), second.join().unwrap().unwrap().unwrap());
        assert_eq!(readings_started(&data) - readings_before, 1);
        assert!(first.reading_failed.is_none() && second.reading_failed.is_none());
        // every book, under the number it had
        assert_eq!(numbers(&first), before);
        assert_eq!(numbers(&second), before);
        assert!(!index::stale(&data));
        // the reading said how far it had gone, each step in turn
        let steps = lock(&steps).clone();
        assert_eq!(steps.first(), Some(&("books", 0, 30)));
        assert!(steps.contains(&("cards", 30, 30)));
        assert_eq!(steps.last(), Some(&("covers", 30, 30)));
        // the thumbnails named by number were 0.4.0's: gone, and made again under the card's name
        assert!(!thumbs_dir(&data).join(format!("{}.jpg", before[0].0)).exists());
        assert!((0..30).all(|n| thumbs_dir(&data).join(index::thumb_name(&format!("card-{n}"))).is_file()));

        // the index is up to date: opening it again reads nothing
        load_reporting(&data, &|_| panic!("read again")).unwrap();
        assert_eq!(readings_started(&data) - readings_before, 1);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_reading_that_fails_does_not_keep_the_library_shut() {
        let (tmp, data, before) = older_library("fails", 3);
        // the reading stops in its middle (a panic stands for anything that can stop it)
        let view = load_reporting(&data, &|_| panic!("stopped while reading")).unwrap().unwrap();
        assert_eq!(view.reading_failed.as_ref().map(|e| e.code), Some("internal"));
        // the books the index held are shown, and the index is still to be brought up to date
        assert_eq!(numbers(&view), before);
        assert!(index::stale(&data));
        // the next opening reads the folder again, and this time to its end
        let again = load(&data).unwrap().unwrap();
        assert!(again.reading_failed.is_none());
        assert_eq!(numbers(&again), before);
        assert!(!index::stale(&data));

        // a failure after the books were written (the thumbnails' folder cannot be made): told too
        rusqlite::Connection::open(index::index_path(&data)).unwrap().execute("UPDATE meta SET value = '4' WHERE key = 'version'", []).unwrap();
        fs::remove_dir_all(thumbs_dir(&data)).unwrap();
        fs::write(thumbs_dir(&data), b"not a folder").unwrap();
        let view = load(&data).unwrap().unwrap();
        assert_eq!(view.reading_failed.as_ref().map(|e| e.code), Some("io"));
        assert_eq!(numbers(&view), before);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_waiting_request_takes_the_failure_of_the_reading() {
        let (tmp, data, before) = older_library("waits-on-failure", 3);
        let (begun, wait_begun) = mpsc::channel::<()>();
        let (go_on, gate) = mpsc::channel::<()>();
        let first = {
            let data = data.clone();
            let (begun, gate) = (Mutex::new(begun), Mutex::new(gate));
            std::thread::spawn(move || {
                load_reporting(&data, &|_| {
                    lock(&begun).send(()).unwrap();
                    lock(&gate).recv().unwrap();
                    panic!("stopped while reading");
                })
            })
        };
        wait_begun.recv_timeout(Duration::from_secs(20)).unwrap();
        let second = {
            let data = data.clone();
            std::thread::spawn(move || load_reporting(&data, &|_| panic!("the second request led a reading")))
        };
        assert!(eventually(|| waiting(&data) == 1));
        go_on.send(()).unwrap();
        let (first, second) = (first.join().unwrap().unwrap().unwrap(), second.join().unwrap().unwrap().unwrap());
        assert_eq!(first.reading_failed.as_ref().map(|e| e.code), Some("internal"));
        assert_eq!(second.reading_failed.as_ref().map(|e| e.code), Some("internal"));
        assert_eq!((numbers(&first), numbers(&second)), (before.clone(), before));
        let _ = fs::remove_dir_all(&tmp);
    }
}
