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

pub mod apply;
pub mod card;
pub mod create;
pub mod index;
pub mod names;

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

/// Milliseconds since 1970 of a file's last change, and its size; None when it does not exist.
pub(crate) fn stat(path: &Path) -> Option<(i64, u64)> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let modified = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as i64;
    Some((modified, meta.len()))
}
