//! Opening the library: the configuration that says where its folder is, the index brought up to
//! date with the folder when it has to be, and the covers' thumbnails. The copy of a calibre
//! library's database that adopting or copying it reads is kept here too; nothing is ever written
//! to the calibre library itself.

use crate::calibre;
use crate::error::{AppError, AppResult};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Instant;

/// Thumbnail height: enough to stay sharp on a high-density screen.
const THUMB_HEIGHT: u32 = 360;
const THUMB_QUALITY: u8 = 82;
/// A cover up to this size is read into memory before it is decoded: the JPEG decoder takes it
/// byte by byte, a fifth faster from memory than through a file (17 against 22 ms for a cover of
/// 765 KB, session 30). A larger one is read from its file as it is decoded.
const THUMB_READ_WHOLE: u64 = 32 << 20;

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
    /// Armarius's library folder.
    pub folder: String,
    /// False when that folder cannot be reached (disk unplugged, sync folder not mounted): the
    /// books shown are the ones known at the last opening.
    pub folder_reachable: bool,
    pub imported_at: u64,
    pub thumbs_dir: String,
    /// How many books the library holds. The books themselves are not sent: the window asks the
    /// index for the numbers of what it shows and for the lines it draws (`folder::find`).
    pub books: usize,
    /// Time taken to read the index, in milliseconds.
    pub load_ms: u128,
    /// The folder had to be read again to open the library (an index deleted, or made by an
    /// earlier version) and that reading failed: the books shown are the ones the index already
    /// held, and the next opening tries again.
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "crate::error::as_said_maybe")]
    pub reading_failed: Option<AppError>,
    /// The index could not be opened (damaged, or no database): it was set aside under another
    /// name, given in the detail, and made again from the folder ("indexRemade"). Told once.
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "crate::error::as_said_maybe")]
    pub index_remade: Option<AppError>,
    /// Whether the folder is watched, and if not why: given by the opening of the library and by
    /// "Read the library again", absent from the views other commands send back.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub watch: Option<crate::folder::watch::WatchState>,
    /// The folder is being taken in: the library is sent before its first card is written, and
    /// its books come as they are taken in (`folder::adopt`). Set by the taking in alone.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub taking_in: bool,
    /// The taking in of the folder stopped before its end (stopped, or Armarius closed in the
    /// middle): the library holds what was taken in, and the folder chosen again goes on.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub taken_in_part: bool,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    /// How far a reading of the library folder has gone (see `folder::index::scan_in_steps`):
    /// "opening", "folders", "books", "cards", "writing", "order", "covers".
    pub step: &'static str,
    pub done: usize,
    pub total: usize,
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
                // An index left by an earlier version is read whole, and not opened here to know
                // it: its first opening by this version makes it ready (its tables of search taken
                // away, every book marked to be read again: seconds at 100,000 books, which kept
                // the window without a word), and the reading says so ("opening").
                if !crate::folder::index::of_an_earlier_version(data) && !needs_reading(data) {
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
        crate::folder::index::scan_in_steps(folder, data, crate::folder::index::Thumbs::Later, |step| {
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
    // (what the reading took on its way is not kept while the library stays open)
    crate::give_back();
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
    // (a calibre library read and never made into a library of cards was once shown as it was,
    // read only; that view is gone, and such a configuration opens on the choice of a library)
    let Some((config, folder)) = read_config(data).and_then(|config| config.library_folder.clone().map(|folder| (config, folder))) else {
        return Ok(None);
    };
    let started = Instant::now();
    let marker = crate::folder::read_marker(Path::new(&folder));
    let reachable = marker.is_some();
    let taken_in_part = marker.as_ref().is_some_and(|m| crate::folder::adopt::taking_in(m).is_some());
    // A reading that fails does not keep the library shut: the books the index holds are shown,
    // and the failure with them.
    let reading_failed = if reachable { bring_up_to_date(Path::new(&folder), data, progress).err() } else { None };
    // the thumbnails a reading left are made now, the library shown without them meanwhile
    if reachable {
        crate::folder::index::resume_thumbs(Path::new(&folder), data);
    }
    let books = match crate::folder::index::count(data) {
        // The index was damaged and set aside on the way: the folder is read into a new one.
        Err(error) if error.code == "indexRemade" && reachable => {
            bring_up_to_date(Path::new(&folder), data, progress)?;
            crate::folder::index::count(data)?
        }
        counted => counted?,
    };
    // (an index set aside when it was first opened, by this request or an earlier one)
    let index_remade = crate::folder::index::take_remade(data);
    Ok(Some(LibraryView {
        folder,
        folder_reachable: reachable,
        imported_at: config.imported_at,
        thumbs_dir: thumbs_dir(data).to_string_lossy().into_owned(),
        books,
        load_ms: started.elapsed().as_millis(),
        reading_failed,
        index_remade,
        watch: None,
        taking_in: false,
        taken_in_part,
    }))
}

/// Every book of the library, once the folder is read when it has to be (a reading under way is
/// waited for, not started again). Nothing when no library was imported.
pub fn every_book(data: &Path) -> AppResult<Option<Vec<calibre::Book>>> {
    read_up_to_date(data, crate::folder::index::load)
}

/// What the release watch compares of every book of the library (`releases::WatchedBook`), read
/// as `every_book` reads the books: the one look at the whole library left, without the rest of
/// each book.
pub fn watched_books(data: &Path) -> AppResult<Option<Vec<crate::releases::WatchedBook>>> {
    read_up_to_date(data, crate::folder::index::watched)
}

fn read_up_to_date<T>(data: &Path, read: fn(&Path) -> AppResult<T>) -> AppResult<Option<T>> {
    let Some(folder) = read_config(data).and_then(|config| config.library_folder) else {
        return Ok(None);
    };
    if crate::folder::read_marker(Path::new(&folder)).is_some() {
        // (a reading that fails leaves the books the index holds, as the opening shows them)
        let _ = bring_up_to_date(Path::new(&folder), data, &|_| {});
    }
    Ok(Some(read(data)?))
}

/// Each book's summary as plain text (books without one left out), for the search of "To
/// organize".
pub fn about_texts(data: &Path) -> AppResult<HashMap<i64, String>> {
    match read_config(data).and_then(|config| config.library_folder) {
        Some(folder) => crate::folder::index::about_texts(Path::new(&folder), data),
        None => Ok(HashMap::new()),
    }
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
    calibre::open_read_only(&tmp)?.query_row("SELECT count(*) FROM books", [], |r| r.get::<_, i64>(0)).map_err(|e| AppError::new("databaseUnreadable", e))?;
    let _ = fs::remove_file(dir.join("metadata.db-wal"));
    fs::rename(&tmp, &target)?;
    if tmp_wal.is_file() {
        fs::rename(&tmp_wal, dir.join("metadata.db-wal"))?;
    }
    Ok(())
}

/// Makes a cover's thumbnail, over the one there was.
///
/// A JPEG is decoded no larger than the thumbnail needs (a quarter of a usual cover), and one too
/// large to decode whole is read smaller; any other picture within the converter's limits is
/// decoded whole, and one beyond them gets no thumbnail. A cover that could not be read is noted
/// beside where its thumbnail would be (`.failed`: its path, size and date), and is not decoded
/// again until its file changes.
pub(crate) fn make_thumb(source: &Path, target: &Path) -> Result<(), String> {
    let failed = failed_mark(target);
    let seen = cover_seen(source);
    if let Some(seen) = &seen
        && fs::read_to_string(&failed).is_ok_and(|noted| &noted == seen)
    {
        return Err(format!("{}: could not be read before, and has not changed since", source.display()));
    }
    let image = match thumb_of(source) {
        Ok(image) => image,
        Err(e) => {
            // (a cover that is not there is not noted: it may come)
            if let Some(seen) = &seen {
                let _ = fs::write(&failed, seen);
            }
            return Err(e);
        }
    };
    let _ = fs::remove_file(&failed);
    write_thumb(&image, target)
}

/// Where a cover that could not be read is noted: beside its thumbnail's name.
fn failed_mark(target: &Path) -> PathBuf {
    let mut name = target.file_name().unwrap_or_default().to_os_string();
    name.push(".failed");
    target.with_file_name(name)
}

/// A cover file's path, size and date, to know whether it changed. None when it is not there.
fn cover_seen(source: &Path) -> Option<String> {
    let meta = fs::metadata(source).ok()?;
    let modified = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
    Some(format!(
        "{}
{}
{modified}",
        source.display(),
        meta.len()
    ))
}

/// The thumbnail's picture: the cover decoded no larger than needed, brought to its height.
fn thumb_of(source: &Path) -> Result<image::DynamicImage, String> {
    #[cfg(test)]
    tests::decoded(source);
    let small = fs::metadata(source).is_ok_and(|meta| meta.len() <= THUMB_READ_WHOLE);
    let read = if small {
        let bytes = fs::read(source).map_err(|e| format!("{}: {e}", source.display()))?;
        crate::convert::bounds::cover_bytes_smaller(&bytes, Some(THUMB_HEIGHT))
    } else {
        crate::convert::bounds::cover_file_smaller(source, Some(THUMB_HEIGHT))
    };
    let image = read.map_err(|e| e.to_string())?.image;
    Ok(if image.height() > THUMB_HEIGHT {
        let width = ((image.width() as f64) * (THUMB_HEIGHT as f64) / (image.height() as f64)).round() as u32;
        image.resize_exact(width.max(1), THUMB_HEIGHT, FilterType::Triangle)
    } else {
        image
    })
}

/// Writes a thumbnail through a temporary file of its own: two makers of one thumbnail at once
/// never write into the same file.
fn write_thumb(image: &image::DynamicImage, target: &Path) -> Result<(), String> {
    static MADE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let mut name = target.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}-{}.tmp", std::process::id(), MADE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    let tmp = target.with_file_name(name);
    let written = (|| {
        {
            let file = fs::File::create(&tmp).map_err(|e| e.to_string())?;
            let mut encoder = JpegEncoder::new_with_quality(BufWriter::new(file), THUMB_QUALITY);
            encoder.encode_image(&image.to_rgb8()).map_err(|e| e.to_string())?;
        }
        fs::rename(&tmp, target).map_err(|e| e.to_string())
    })();
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    written
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::folder::card::{CARD_FORMAT, Card};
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

    /// How many times each cover was decoded for a thumbnail.
    fn decodings() -> MutexGuard<'static, HashMap<PathBuf, usize>> {
        static DECODED: OnceLock<Mutex<HashMap<PathBuf, usize>>> = OnceLock::new();
        lock(DECODED.get_or_init(Default::default))
    }

    pub(super) fn decoded(source: &Path) {
        *decodings().entry(source.to_path_buf()).or_default() += 1;
    }

    pub(crate) fn times_decoded(source: &Path) -> usize {
        decodings().get(source).copied().unwrap_or(0)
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

    /// A library of three books with a cover each, opened, its thumbnails made, then its index
    /// damaged by `damage` (given the index's file, every connection to it closed). Opened
    /// again: its books are all there, the index set aside and told once, the thumbnails kept.
    fn opens_with_a_damaged_index(name: &str, damage: impl Fn(&Path)) {
        let turn = crate::faults::tests::journal_in(&format!("index-{name}"));
        let tmp = std::env::temp_dir().join(format!("armarius-damaged-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data) = (tmp.join("library"), tmp.join("data"));
        crate::folder::ensure_marker(&library, 0).unwrap();
        for n in 0..3 {
            let dir = library.join("Ursula K. Le Guin").join(format!("Book {n}"));
            fs::create_dir_all(&dir).unwrap();
            Card { format: CARD_FORMAT, id: format!("card-{n}"), title: format!("Book {n}"), authors: vec!["Ursula K. Le Guin".into()], ..Default::default() }.write(&dir).unwrap();
            image::RgbImage::new(20, 30).save(dir.join(crate::folder::card::COVER_FILE)).unwrap();
        }
        fs::create_dir_all(&data).unwrap();
        write_config(&data, &Config { calibre_library: String::new(), imported_at: 0, library_folder: Some(library.to_string_lossy().into_owned()) }).unwrap();
        let first = load(&data).unwrap().unwrap();
        index::wait_for_thumbs(&data);
        let before: Vec<(i64, String)> = index::load(&data).unwrap().iter().map(|b| (b.id, b.title.clone())).collect();
        let decoded: Vec<usize> = (0..3).map(|n| times_decoded(&library.join(format!("Ursula K. Le Guin/Book {n}/cover.jpg")))).collect();
        assert!(first.index_remade.is_none());

        // (the last connection let go writes what the log holds into the file)
        index::close(&data);
        damage(&index::index_path(&data));
        let opened = load(&data).unwrap().unwrap();
        assert!(opened.reading_failed.is_none());
        let mut books: Vec<(i64, String)> = index::load(&data).unwrap().iter().map(|b| (b.id, b.title.clone())).collect();
        books.sort();
        assert_eq!(books.iter().map(|(_, title)| title.as_str()).collect::<Vec<_>>(), before.iter().map(|(_, title)| title.as_str()).collect::<Vec<_>>());
        // the window is told, once, with the name the damaged file now bears, which is kept
        let told = opened.index_remade.expect("told");
        assert_eq!(told.code, "indexRemade");
        assert!(told.detail.starts_with("index.damaged-") && told.detail.ends_with(".db"), "{}", told.detail);
        assert!(data.join(&told.detail).is_file());
        assert!(load(&data).unwrap().unwrap().index_remade.is_none());
        // the thumbnails are kept: no cover decoded again
        index::wait_for_thumbs(&data);
        assert!(index::load(&data).unwrap().iter().all(|b| b.thumb.as_ref().is_some_and(|t| thumbs_dir(&data).join(t).is_file())));
        assert_eq!((0..3).map(|n| times_decoded(&library.join(format!("Ursula K. Le Guin/Book {n}/cover.jpg")))).collect::<Vec<_>>(), decoded);
        // and the journal of faults says it
        let journal = crate::faults::read(&turn.data);
        assert!(journal.lines().any(|l| l.contains(" index: the index could not be opened") && l.contains(&told.detail)), "{journal}");
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn an_index_that_is_no_database_is_set_aside_and_made_again() {
        opens_with_a_damaged_index("garbage", |index| fs::write(index, b"what a cut, a disk or another program can leave here").unwrap());
    }

    #[test]
    fn a_damaged_index_is_set_aside_and_made_again() {
        // every page but the first (the file's header and the list of tables) wiped: the
        // index opens, and fails at the first table it reads
        opens_with_a_damaged_index("pages", |index| {
            let mut bytes = fs::read(index).unwrap();
            assert!(bytes.len() > 8192);
            bytes[4096..].fill(0);
            fs::write(index, bytes).unwrap();
        });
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
            Card { format: CARD_FORMAT, id: format!("card-{n}"), title: format!("Book {n:03}"), authors: vec!["Ursula K. Le Guin".into()], ..Default::default() }.write(&dir).unwrap();
            image::RgbImage::new(20, 30).save(dir.join(crate::folder::card::COVER_FILE)).unwrap();
        }
        fs::create_dir_all(&data).unwrap();
        write_config(&data, &Config { calibre_library: String::new(), imported_at: 0, library_folder: Some(library.to_string_lossy().into_owned()) }).unwrap();
        let first = load(&data).unwrap().unwrap();
        assert!(first.reading_failed.is_none());
        // (the thumbnails are made once the library is open)
        index::wait_for_thumbs(&data);
        assert_eq!(first.books, count);
        let books: Vec<(i64, String)> = index::load(&data).unwrap().iter().map(|b| (b.id, b.title.clone())).collect();
        assert_eq!(books.len(), count);
        rusqlite::Connection::open(index::index_path(&data)).unwrap().execute("UPDATE meta SET value = '4' WHERE key = 'version'", []).unwrap();
        // (0.4.0 named every thumbnail by the book's number: none is named by its card yet)
        for (n, (id, _)) in books.iter().enumerate() {
            fs::remove_file(thumbs_dir(&data).join(index::thumb_name(&format!("card-{n}")))).unwrap();
            fs::write(thumbs_dir(&data).join(format!("{id}.jpg")), b"whose cover?").unwrap();
        }
        (tmp, data, books)
    }

    #[test]
    fn a_cover_that_fails_is_decoded_once_until_it_changes() {
        // the review of 2026-12-06: a cover that fails was decoded again at each reading
        let tmp = std::env::temp_dir().join(format!("armarius-library-failed-cover-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data) = (tmp.join("library"), tmp.join("data"));
        crate::folder::ensure_marker(&library, 0).unwrap();
        let dir = library.join("Ursula K. Le Guin").join("Lavinia");
        fs::create_dir_all(&dir).unwrap();
        Card { format: CARD_FORMAT, id: "card-failed".into(), title: "Lavinia".into(), authors: vec!["Ursula K. Le Guin".into()], ..Default::default() }.write(&dir).unwrap();
        let cover = dir.join(crate::folder::card::COVER_FILE);
        fs::write(&cover, b"<html>not a cover</html>").unwrap();
        let thumb = thumbs_dir(&data).join(index::thumb_name("card-failed"));
        for _ in 0..3 {
            index::scan(&library, &data, |_, _| {}).unwrap();
        }
        assert_eq!(times_decoded(&cover), 1);
        assert!(!thumb.exists());
        // the book read again alone (the watcher's way) does not decode it either
        let id = index::by_card_id(&data, "card-failed").unwrap().unwrap().id;
        index::refresh(&library, &data, id, "Ursula K. Le Guin/Lavinia").unwrap();
        assert_eq!(times_decoded(&cover), 1);
        // a cover put right is read at the next reading, and no longer noted
        let mut jpeg = Vec::new();
        image::RgbImage::from_pixel(400, 600, image::Rgb([120, 60, 30])).write_to(&mut std::io::Cursor::new(&mut jpeg), image::ImageFormat::Jpeg).unwrap();
        fs::write(&cover, jpeg).unwrap();
        index::scan(&library, &data, |_, _| {}).unwrap();
        assert_eq!(times_decoded(&cover), 2);
        assert!(thumb.is_file());
        assert!(!failed_mark(&thumb).exists());
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn each_maker_of_a_thumbnail_writes_its_own_file() {
        // the review of 2026-12-06: every maker shared one temporary name
        let tmp = std::env::temp_dir().join(format!("armarius-library-makers-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let cover = tmp.join("cover.jpg");
        image::RgbImage::from_pixel(800, 1200, image::Rgb([120, 60, 30])).save(&cover).unwrap();
        let target = tmp.join("thumb.jpg");
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| make_thumb(&cover, &target).unwrap());
            }
        });
        assert_eq!(image::image_dimensions(&target).unwrap(), (240, 360));
        // nothing left behind but the thumbnail
        let left: Vec<String> = fs::read_dir(&tmp).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(left.len(), 2, "{left:?}");
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_thumbnail_read_at_a_quarter_is_the_one_read_whole_to_the_eye() {
        use image::GenericImageView;
        // a cover the size of real ones (`make_library --real-covers`: 1,466 × 2,200): colours
        // that change slowly, edges sharp as letters, and a grain on every pixel
        let tmp = std::env::temp_dir().join(format!("armarius-library-quarter-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let mut seed = 7u32;
        let cover = image::RgbImage::from_fn(1_466, 2_200, |x, y| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let grain = (seed >> 24) as i32 % 24 - 12;
            let letters = (x / 40 + y / 90).is_multiple_of(5) && (300..1_100).contains(&y);
            let base = if letters { [240, 230, 200] } else { [(x * 255 / 1_466) as i32, 90, (y * 255 / 2_200) as i32] };
            image::Rgb(base.map(|c| (c + grain).clamp(0, 255) as u8))
        });
        let path = tmp.join("cover.jpg");
        let mut bytes = Vec::new();
        JpegEncoder::new_with_quality(&mut bytes, 85).encode_image(&cover).unwrap();
        fs::write(&path, &bytes).unwrap();

        // the old way: decoded whole, then brought to the thumbnail's height
        let whole = image::load_from_memory(&bytes).unwrap();
        assert_eq!((whole.width(), whole.height()), (1_466, 2_200));
        let old = whole.resize_exact(240, THUMB_HEIGHT, FilterType::Triangle).to_rgb8();
        // the new way: read at a quarter (550 high, the smallest still above 360), as `make_thumb` does
        let read = crate::convert::bounds::cover_file_smaller(&path, Some(THUMB_HEIGHT)).unwrap();
        assert_eq!((read.image.width(), read.image.height()), (367, 550));
        let new = thumb_of(&path).unwrap().to_rgb8();
        assert_eq!(new.dimensions(), old.dimensions());
        // the same to the eye: on average less than one step in 255 apart (one in 255 cannot be
        // seen), and no pixel far off where colours change slowly
        let apart: Vec<u32> = old.as_raw().iter().zip(new.as_raw()).map(|(a, b)| u32::from(a.abs_diff(*b))).collect();
        let mean = f64::from(apart.iter().sum::<u32>()) / apart.len() as f64;
        assert!(mean < 1.0, "on average {mean:.2} apart");
        let sky = |image: &image::RgbImage| image.view(20, 250, 200, 100).to_image();
        let (sky_old, sky_new) = (sky(&old), sky(&new));
        let worst = sky_old.as_raw().iter().zip(sky_new.as_raw()).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        assert!(worst <= 8, "{worst} apart at worst in the plain colours");
        let _ = fs::remove_dir_all(&tmp);
    }

    /// The books a view opened, as the index holds them (a view carries how many alone).
    fn numbers(view: &LibraryView, data: &Path) -> Vec<(i64, String)> {
        let books: Vec<(i64, String)> = index::load(data).unwrap().into_iter().map(|b| (b.id, b.title)).collect();
        assert_eq!(view.books, books.len());
        books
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
        assert_eq!(numbers(&first, &data), before);
        assert_eq!(numbers(&second, &data), before);
        assert!(!index::stale(&data));
        // the reading said how far it had gone, each step in turn
        let steps = lock(&steps).clone();
        assert_eq!(steps.first(), Some(&("opening", 0, 0)));
        assert!(steps.contains(&("books", 0, 30)) && steps.contains(&("cards", 30, 30)), "{steps:?}");
        // … to the index put in order: the thumbnails are made once the library is open, without
        // holding it
        assert_eq!(steps.last(), Some(&("order", 0, 0)));
        assert!(!steps.iter().any(|(step, _, _)| *step == "covers"));
        index::wait_for_thumbs(&data);
        // the thumbnails named by number were 0.4.0's: gone, and made again under the card's name
        assert!(!thumbs_dir(&data).join(format!("{}.jpg", before[0].0)).exists());
        assert!((0..30).all(|n| thumbs_dir(&data).join(index::thumb_name(&format!("card-{n}"))).is_file()));

        // the index is up to date: opening it again reads nothing
        load_reporting(&data, &|_| panic!("read again")).unwrap();
        assert_eq!(readings_started(&data) - readings_before, 1);
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn the_first_opening_after_an_update_says_what_it_does_from_its_start_to_its_end() {
        // (the update from 0.6.0 tried on 2026-12-11: at 100,000 books, the first 14 s and the
        // last 105 s said nothing)
        let (tmp, data, before) = older_library("update-steps", 30);
        // nothing asked of the index before: that it is of an earlier version is read from the file
        assert!(index::of_an_earlier_version(&data));
        let steps = Mutex::new(Vec::new());
        let view = load_reporting(&data, &|step| lock(&steps).push((step.step, step.done, step.total))).unwrap().unwrap();
        assert!(view.reading_failed.is_none());
        assert_eq!(numbers(&view, &data), before);
        let steps = steps.into_inner().unwrap();
        // the index opened (and made ready for this version) is the first thing said, the index
        // put in order the last; between them, the folders listed, the cards read and the books
        // written, each counted to its end
        assert_eq!(steps.first(), Some(&("opening", 0, 0)));
        assert_eq!(steps.last(), Some(&("order", 0, 0)));
        for counted in [("folders", 1), ("cards", 30), ("writing", 30)] {
            assert!(steps.contains(&(counted.0, 0, counted.1)) && steps.contains(&(counted.0, counted.1, counted.1)), "{counted:?} in {steps:?}");
        }
        let order: Vec<&str> = steps.iter().map(|(step, _, _)| *step).collect();
        let all = ["opening", "folders", "books", "cards", "writing", "order"];
        assert!(order.is_sorted_by_key(|step| all.iter().position(|s| s == step)), "{order:?}");
        assert!(!index::of_an_earlier_version(&data));
        index::wait_for_thumbs(&data);

        // an index of this version and up to date opens without a reading: nothing is said
        load_reporting(&data, &|step| panic!("read again: {step:?}")).unwrap();
        // nor of one that is not there
        assert!(!index::of_an_earlier_version(&tmp.join("nowhere")));
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_reading_that_fails_does_not_keep_the_library_shut() {
        let (tmp, data, before) = older_library("fails", 3);
        // the reading stops in its middle (a panic stands for anything that can stop it)
        let view = load_reporting(&data, &|_| panic!("stopped while reading")).unwrap().unwrap();
        assert_eq!(view.reading_failed.as_ref().map(|e| e.code), Some("internal"));
        // the books the index held are shown, and the index is still to be brought up to date
        assert_eq!(numbers(&view, &data), before);
        assert!(index::stale(&data));
        // the next opening reads the folder again, and this time to its end
        let again = load(&data).unwrap().unwrap();
        assert!(again.reading_failed.is_none());
        assert_eq!(numbers(&again, &data), before);
        assert!(!index::stale(&data));
        index::wait_for_thumbs(&data);

        // a failure after the books were written (the thumbnails' folder cannot be made): told too
        rusqlite::Connection::open(index::index_path(&data)).unwrap().execute("UPDATE meta SET value = '4' WHERE key = 'version'", []).unwrap();
        fs::remove_dir_all(thumbs_dir(&data)).unwrap();
        fs::write(thumbs_dir(&data), b"not a folder").unwrap();
        let view = load(&data).unwrap().unwrap();
        assert_eq!(view.reading_failed.as_ref().map(|e| e.code), Some("io"));
        assert_eq!(numbers(&view, &data), before);
        crate::folder::index::close(&data);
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
        assert_eq!((numbers(&first, &data), numbers(&second, &data)), (before.clone(), before));
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }
}
