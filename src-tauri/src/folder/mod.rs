//! Armarius's own library: a folder the user puts wherever they like (their disk, a folder synced
//! by Google Drive, Dropbox, Syncthing…).
//!
//! ```text
//! <library>/
//!   armarius.json               what this folder is
//!   <Author>/<Title>/
//!     book.json                  the book's card: metadata and where each value comes from
//!     cover.jpg
//!     notes.json                 highlights, notes and bookmarks (`notes.rs`)
//!     <Title> - <Author>.epub    the book's file(s)
//!     history/                   earlier versions of the card and cover, kept before each change
//!     extras/                    other files that came with the book
//!   .armarius/                   Armarius's own small files: shelves, readers, and what each
//!                                computer says of itself and of the places reached (`computers.rs`)
//! ```
//!
//! There is no database in the folder: a sync service can corrupt one, and cannot corrupt a set of
//! small files written one at a time. Each device keeps its own index of the folder (`index.db` in
//! Armarius's data folder), which can be thrown away and rebuilt.

pub mod add;
pub mod adopt;
pub mod apply;
pub mod bin;
pub mod card;
pub mod columns;
pub mod computers;
pub mod create;
pub mod days;
pub mod duplicates;
pub mod edit;
#[cfg(desktop)]
pub mod enhance;
#[cfg(desktop)]
pub mod enhance_queue;
pub mod fields;
pub mod find;
pub mod found;
pub mod gather;
pub mod goals;
pub mod index;
pub mod journal;
pub mod lock;
pub mod margins;
pub mod marks;
pub mod merge;
pub mod names;
#[cfg(desktop)]
pub mod ncnn;
pub mod notes;
pub mod order;
pub mod overlap;
pub mod people;
#[cfg(desktop)]
pub mod proposed;
pub mod readings;
pub mod rules;
pub mod shelves;
pub mod text_index;
pub mod together;
pub mod undo;
pub mod waiting;
pub mod watch;

use crate::error::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

pub const MARKER_FILE: &str = "armarius.json";

/// `armarius.json`, at the root of a library.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Marker {
    pub app: String,
    /// Version of the folder's layout.
    pub format: u32,
    /// This library's identity, the same on every device.
    pub id: String,
    pub created_at: String,
    /// How many entries `history/` keeps for each book (see `card::history_kept`); absent, 20.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub history_kept: Option<u32>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// What the builds named Librarian wrote in a library: their marker and their own folder.
pub(crate) const OLD_MARKER_FILE: &str = "librarian.json";
const OLD_OWN_DIR: &str = ".librarian";
/// Armarius's own small files in a library (readers, books that are not duplicates).
const OWN_DIR: &str = ".armarius";

fn parse_marker(path: &Path, app: &str) -> Option<Marker> {
    let marker: Marker = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    (marker.app == app && !marker.id.is_empty()).then_some(marker)
}

/// The library's marker. A library made by a build named Librarian is renamed on the way, keeping
/// its identity: `librarian.json` becomes `armarius.json` and `.librarian/` becomes `.armarius/`.
/// When the folder cannot be written, the old marker is still read.
pub fn read_marker(library: &Path) -> Option<Marker> {
    if let Some(marker) = parse_marker(&library.join(MARKER_FILE), "Armarius") {
        move_old_own_dir(library);
        return Some(marker);
    }
    let old = library.join(OLD_MARKER_FILE);
    let mut marker = parse_marker(&old, "Librarian")?;
    marker.app = "Armarius".into();
    if card::write_json(&library.join(MARKER_FILE), &marker).is_ok() {
        let _ = fs::remove_file(&old);
        move_old_own_dir(library);
    }
    Some(marker)
}

fn move_old_own_dir(library: &Path) {
    let old = library.join(OLD_OWN_DIR);
    let new = library.join(OWN_DIR);
    if old.is_dir() && !new.exists() {
        let _ = fs::rename(old, new);
    }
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
    let marker = Marker { app: "Armarius".into(), format: card::CARD_FORMAT, id: uuid::Uuid::new_v4().to_string(), created_at: card::iso(now), history_kept: None, extra: Default::default() };
    card::write_json(&library.join(MARKER_FILE), &marker)?;
    Ok(marker)
}

/// Makes the Armarius library in `target` this device's library: one that exists already (made
/// on another device, say), or a new, empty one when the folder is empty. No calibre needed.
pub fn open(data: &Path, target: &Path, now: i64) -> AppResult<crate::library::LibraryView> {
    open_reporting(data, target, now, &|_| {})
}

/// `open`, telling `progress` each step of the reading of the folder (`index::scan_in_steps`).
pub(crate) fn open_reporting(data: &Path, target: &Path, now: i64, progress: &(dyn Fn(crate::library::Progress) + Sync)) -> AppResult<crate::library::LibraryView> {
    if read_marker(target).is_none() && !create::is_empty_folder(target) {
        return Err(AppError::new("targetNotEmpty", target.display()));
    }
    ensure_marker(target, now)?;
    fs::create_dir_all(data)?;
    let mut config = crate::library::read_config(data).unwrap_or(crate::library::Config { calibre_library: String::new(), imported_at: 0, library_folder: None });
    config.imported_at = now.max(0) as u64;
    config.library_folder = Some(target.to_string_lossy().into_owned());
    crate::library::write_config(data, &config)?;
    // (the thumbnails are made once the library is open: `library::load` sets them going)
    index::scan_in_steps(target, data, index::Thumbs::Later, progress)?;
    crate::library::load(data)?.ok_or_else(|| AppError::new("noLibrary", ""))
}

/// Sets how many entries `history/` keeps for each book of the library (1 to `HISTORY_MOST`).
/// Nothing is taken away now: a book's entries beyond it go at the next change of that book.
/// What the library keeps now.
pub fn set_history_kept(library: &Path, kept: usize) -> AppResult<usize> {
    let mut marker = read_marker(library).ok_or_else(|| AppError::new("libraryUnreachable", library.display()))?;
    let kept = kept.clamp(1, card::HISTORY_MOST);
    marker.history_kept = Some(kept as u32);
    card::write_json(&library.join(MARKER_FILE), &marker)?;
    Ok(kept)
}

/// A moment a writer of several steps (a merge, a renaming, a file attached) can be cut at, in
/// the test that kills Armarius while it writes (`outside_tests/cut_while_writing.rs`): the
/// process ends there, as abruptly as a kill, when it is the `ARMARIUS_CUT_AT`-th such moment it
/// reaches. Nothing in the program itself.
#[cfg(test)]
pub(crate) fn cut_point() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static REACHED: AtomicUsize = AtomicUsize::new(0);
    if let Some(at) = std::env::var("ARMARIUS_CUT_AT").ok().and_then(|at| at.parse::<usize>().ok())
        && REACHED.fetch_add(1, Ordering::SeqCst) + 1 == at
    {
        std::process::abort();
    }
}

#[cfg(not(test))]
#[inline(always)]
pub(crate) fn cut_point() {}

/// Milliseconds since 1970 of a file's last change, and its size; None when it does not exist.
pub(crate) fn stat(path: &Path) -> Option<(i64, u64)> {
    stat_of(&fs::metadata(path).ok()?)
}

/// `stat`, from what is already known of the file (as a listing of its folder gives it).
pub(crate) fn stat_of(meta: &fs::Metadata) -> Option<(i64, u64)> {
    if !meta.is_file() {
        return None;
    }
    let modified = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as i64;
    Some((modified, meta.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renames_a_library_made_by_librarian() {
        let lib = std::env::temp_dir().join(format!("armarius-old-names-{}", std::process::id()));
        let _ = fs::remove_dir_all(&lib);
        fs::create_dir_all(lib.join(".librarian/readers")).unwrap();
        fs::write(lib.join(".librarian/readers/kobo.json"), "{}").unwrap();
        fs::write(lib.join(OLD_MARKER_FILE), r#"{"app":"Librarian","format":1,"id":"abc","createdAt":"2026-11-01T00:00:00Z","note":"kept"}"#).unwrap();

        let marker = read_marker(&lib).unwrap();
        assert_eq!((marker.app.as_str(), marker.id.as_str()), ("Armarius", "abc"));
        assert!(!lib.join(OLD_MARKER_FILE).exists() && !lib.join(OLD_OWN_DIR).exists());
        assert!(lib.join(".armarius/readers/kobo.json").is_file());
        let again: Marker = serde_json::from_slice(&fs::read(lib.join(MARKER_FILE)).unwrap()).unwrap();
        assert_eq!((again.app.as_str(), again.id.as_str(), again.created_at.as_str()), ("Armarius", "abc", "2026-11-01T00:00:00Z"));
        assert_eq!(again.extra.get("note").and_then(|v| v.as_str()), Some("kept"));
        assert_eq!(read_marker(&lib), Some(again));

        // a marker written by another program is not taken
        fs::remove_file(lib.join(MARKER_FILE)).unwrap();
        fs::write(lib.join(OLD_MARKER_FILE), r#"{"app":"Other","id":"x"}"#).unwrap();
        assert_eq!(read_marker(&lib), None);
        let _ = fs::remove_dir_all(&lib);
    }
}
