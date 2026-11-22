//! Import d'une bibliothèque calibre : copie de la base, vignettes des couvertures.
//! Rien n'est jamais écrit dans la bibliothèque calibre elle-même.

use crate::calibre::{self, Book};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::ImageReader;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Hauteur des vignettes : de quoi rester net sur un écran haute définition.
const THUMB_HEIGHT: u32 = 360;
const THUMB_QUALITY: u8 = 82;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    pub calibre_library: String,
    /// Secondes depuis 1970.
    pub imported_at: u64,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LibraryView {
    pub calibre_library: String,
    pub imported_at: u64,
    pub thumbs_dir: String,
    pub books: Vec<Book>,
    /// Temps de lecture de la base, en millisecondes.
    pub load_ms: u128,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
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
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn read_config(data: &Path) -> Option<Config> {
    let text = fs::read_to_string(config_path(data)).ok()?;
    serde_json::from_str(&text).ok()
}

fn write_config(data: &Path, config: &Config) -> Result<(), String> {
    let text = serde_json::to_string_pretty(config).map_err(|e| e.to_string())?;
    let tmp = config_path(data).with_extension("json.tmp");
    fs::write(&tmp, text).map_err(|e| e.to_string())?;
    fs::rename(&tmp, config_path(data)).map_err(|e| e.to_string())
}

/// Ouvre la bibliothèque déjà importée, s'il y en a une.
pub fn load(data: &Path) -> Result<Option<LibraryView>, String> {
    let Some(config) = read_config(data) else {
        return Ok(None);
    };
    let db = snapshot_path(data);
    if !db.exists() {
        return Ok(None);
    }
    let started = Instant::now();
    let books = calibre::read_books(&db)?;
    Ok(Some(LibraryView {
        calibre_library: config.calibre_library,
        imported_at: config.imported_at,
        thumbs_dir: thumbs_dir(data).to_string_lossy().into_owned(),
        books,
        load_ms: started.elapsed().as_millis(),
    }))
}

/// Copie la base calibre dans le dossier de Librarian (en passant par un fichier
/// temporaire, pour ne jamais laisser une copie à moitié écrite).
fn copy_database(library: &Path, data: &Path) -> Result<(), String> {
    let source = library.join("metadata.db");
    if !source.is_file() {
        return Err(format!(
            "Ce dossier n'est pas une bibliothèque calibre : « metadata.db » est introuvable dans {}",
            library.display()
        ));
    }
    let target = snapshot_path(data);
    let dir = target.parent().expect("dossier de la copie");
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let tmp = dir.join("metadata.db.tmp");
    fs::copy(&source, &tmp).map_err(|e| format!("Copie de la base impossible : {e}"))?;
    // Si calibre tourne en mode WAL, les dernières modifications sont dans metadata.db-wal.
    let wal = library.join("metadata.db-wal");
    let tmp_wal = dir.join("metadata.db.tmp-wal");
    if wal.is_file() {
        fs::copy(&wal, &tmp_wal).map_err(|e| e.to_string())?;
    } else {
        let _ = fs::remove_file(&tmp_wal);
    }
    // Vérifie que la copie se lit avant de remplacer l'ancienne.
    calibre::open_read_only(&tmp)?
        .query_row("SELECT count(*) FROM books", [], |r| r.get::<_, i64>(0))
        .map_err(|e| format!("La copie de la base est illisible : {e}"))?;
    let _ = fs::remove_file(dir.join("metadata.db-wal"));
    fs::rename(&tmp, &target).map_err(|e| e.to_string())?;
    if tmp_wal.is_file() {
        fs::rename(&tmp_wal, dir.join("metadata.db-wal")).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn modified(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).and_then(|m| m.modified()).ok()
}

enum Thumb {
    Made,
    Reused,
}

fn make_thumb(source: &Path, target: &Path) -> Result<Thumb, String> {
    if let (Some(src), Some(dst)) = (modified(source), modified(target)) {
        if dst >= src {
            return Ok(Thumb::Reused);
        }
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
        encoder
            .encode_image(&image.to_rgb8())
            .map_err(|e| e.to_string())?;
    }
    fs::rename(&tmp, target).map_err(|e| e.to_string())?;
    Ok(Thumb::Made)
}

pub fn import<F>(library: &Path, data: &Path, progress: F) -> Result<ImportReport, String>
where
    F: Fn(Progress) + Sync,
{
    let started = Instant::now();
    progress(Progress { step: "base", done: 0, total: 1 });
    copy_database(library, data)?;

    let read_started = Instant::now();
    let books = calibre::read_books(&snapshot_path(data))?;
    let load_ms = read_started.elapsed().as_millis();

    let thumbs = thumbs_dir(data);
    fs::create_dir_all(&thumbs).map_err(|e| e.to_string())?;
    let with_cover: Vec<&Book> = books.iter().filter(|b| b.has_cover).collect();
    let total = with_cover.len();
    let done = AtomicUsize::new(0);
    let made = AtomicUsize::new(0);
    let reused = AtomicUsize::new(0);
    progress(Progress { step: "couvertures", done: 0, total });

    let failed: Vec<i64> = with_cover
        .par_iter()
        .filter_map(|book| {
            let source = library.join(&book.path).join("cover.jpg");
            let target = thumbs.join(format!("{}.jpg", book.id));
            let result = make_thumb(&source, &target);
            let n = done.fetch_add(1, Ordering::Relaxed) + 1;
            if n % 25 == 0 || n == total {
                progress(Progress { step: "couvertures", done: n, total });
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

    // Retire les vignettes des livres qui ne sont plus dans la bibliothèque.
    let keep: std::collections::HashSet<String> =
        books.iter().map(|b| format!("{}.jpg", b.id)).collect();
    if let Ok(entries) = fs::read_dir(&thumbs) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !keep.contains(&name) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    let config = Config {
        calibre_library: library.to_string_lossy().into_owned(),
        imported_at: now(),
    };
    write_config(data, &config)?;

    let mut failed = failed;
    failed.sort_unstable();
    Ok(ImportReport {
        view: LibraryView {
            calibre_library: config.calibre_library,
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
