//! Librarian's own library: a folder the user puts wherever they like (their disk, a folder synced
//! by Google Drive, Dropbox, Syncthing…).
//!
//! ```text
//! <library>/
//!   librarian.json               what this folder is
//!   <Author>/<Title>/
//!     book.json                  the book's card: metadata and where each value comes from
//!     cover.jpg
//!     <Title> - <Author>.epub    the book's file(s)
//!     history/                   earlier versions of the card and cover, kept before each change
//!     extras/                    other files that came with the book
//! ```
//!
//! There is no database in the folder: a sync service can corrupt one, and cannot corrupt a set of
//! small files written one at a time. Each device keeps its own index of the folder (`index.db` in
//! Librarian's data folder), which can be thrown away and rebuilt.

pub mod add;
pub mod adopt;
pub mod apply;
pub mod card;
pub mod create;
pub mod duplicates;
pub mod edit;
pub mod enhance;
pub mod enhance_queue;
pub mod gather;
pub mod index;
pub mod names;
pub mod overlap;

use crate::error::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

pub const MARKER_FILE: &str = "librarian.json";

/// `librarian.json`, at the root of a library.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Marker {
    pub app: String,
    /// Version of the folder's layout.
    pub format: u32,
    /// This library's identity, the same on every device.
    pub id: String,
    pub created_at: String,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

pub fn read_marker(library: &Path) -> Option<Marker> {
    let marker: Marker = serde_json::from_slice(&fs::read(library.join(MARKER_FILE)).ok()?).ok()?;
    (marker.app == "Librarian" && !marker.id.is_empty()).then_some(marker)
}

/// The marker of an existing library, or a new one written now.
pub fn ensure_marker(library: &Path, now: i64) -> AppResult<Marker> {
    if let Some(marker) = read_marker(library) {
        if marker.format > card::CARD_FORMAT {
            return Err(AppError::new("newerLibrary", library.display()));
        }
        return Ok(marker);
    }
    fs::create_dir_all(library)?;
    let marker = Marker {
        app: "Librarian".into(),
        format: card::CARD_FORMAT,
        id: uuid::Uuid::new_v4().to_string(),
        created_at: card::iso(now),
        extra: Default::default(),
    };
    card::write_json(&library.join(MARKER_FILE), &marker)?;
    Ok(marker)
}

/// Makes the Librarian library in `target` this device's library: one that exists already (made
/// on another device, say), or a new, empty one when the folder is empty. No calibre needed.
pub fn open(data: &Path, target: &Path, now: i64) -> AppResult<crate::library::LibraryView> {
    if read_marker(target).is_none() && !create::is_empty_folder(target) {
        return Err(AppError::new("targetNotEmpty", target.display()));
    }
    ensure_marker(target, now)?;
    fs::create_dir_all(data)?;
    let mut config = crate::library::read_config(data).unwrap_or(crate::library::Config { calibre_library: String::new(), imported_at: 0, library_folder: None });
    config.imported_at = now.max(0) as u64;
    config.library_folder = Some(target.to_string_lossy().into_owned());
    crate::library::write_config(data, &config)?;
    index::scan(target, data, |_, _| {})?;
    crate::library::load(data)?.ok_or_else(|| AppError::new("noLibrary", ""))
}

/// Milliseconds since 1970 of a file's last change, and its size; None when it does not exist.
pub(crate) fn stat(path: &Path) -> Option<(i64, u64)> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let modified = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as i64;
    Some((modified, meta.len()))
}
