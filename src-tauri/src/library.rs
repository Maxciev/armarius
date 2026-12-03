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
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    /// "database" or "covers".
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

/// Opens the library imported earlier, if there is one.
pub fn load(data: &Path) -> AppResult<Option<LibraryView>> {
    let Some(config) = read_config(data) else {
        return Ok(None);
    };
    if let Some(folder) = &config.library_folder {
        let started = Instant::now();
        let reachable = crate::folder::read_marker(Path::new(folder)).is_some();
        if reachable && (!crate::folder::index::index_path(data).exists() || crate::folder::index::stale(data)) {
            // the index was deleted, or was made by a version that kept less of each book (it
            // could not be searched): it is brought up to date from the folder
            crate::folder::index::scan(Path::new(folder), data, |_, _| {})?;
        }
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
        },
        thumbs_made: made.into_inner(),
        thumbs_reused: reused.into_inner(),
        covers_failed: failed,
        seconds: started.elapsed().as_secs_f64(),
    })
}
