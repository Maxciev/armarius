//! A reader's files, whether the reader shows up as a disk or speaks MTP.
//!
//! Everything Armarius does on a reader goes through here: files are named by their path from
//! the reader's root, with `/` (`documents/Armarius/Pratchett/Mort.azw3`), and read, written,
//! listed or removed the same way on both. What only a disk has (the Kobo's database, ejecting
//! the disk) asks for `disk()`.

use super::Device;
use super::mtp::{self, Conn, Entry};
use crate::error::{AppError, AppResult};
use crate::folder::card::tmp_path;
use crate::folder::create::copy_checked;
use serde::Serialize;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64};

pub enum Store {
    Disk(PathBuf),
    Mtp(Arc<Conn>),
}

/// The error of a file not written to (or removed from) the reader: the user cancelled, the
/// reader stopped answering, or it refused.
pub fn write_error(e: String) -> AppError {
    let code = match e.as_str() {
        "cancelled" => "cancelled",
        mtp::STALLED => "readerStalled",
        _ => "readerWrite",
    };
    AppError::new(code, e)
}

/// `rel` as parts of a path that stay inside the reader: no `..`, no drive, no root.
fn inside(rel: &str) -> bool {
    Path::new(rel).components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

impl Store {
    /// The files of this reader, as it is plugged in now.
    pub fn of(device: &Device) -> AppResult<Store> {
        Self::at(&device.root)
    }

    pub fn at(root: &str) -> AppResult<Store> {
        if root.starts_with(mtp::PREFIX) { mtp::by_root(root).map(Store::Mtp).ok_or_else(|| AppError::new("readerGone", root)) } else { Ok(Store::Disk(PathBuf::from(root))) }
    }

    /// The disk the reader is, when it is one.
    pub fn disk(&self) -> Option<&Path> {
        match self {
            Store::Disk(root) => Some(root),
            Store::Mtp(_) => None,
        }
    }

    /// The reader is still there.
    pub fn here(&self) -> bool {
        match self {
            Store::Disk(root) => root.is_dir(),
            Store::Mtp(conn) => mtp::by_root(&conn.root()).is_some(),
        }
    }

    fn path(root: &Path, rel: &str) -> PathBuf {
        rel.split('/').filter(|p| !p.is_empty()).fold(root.to_path_buf(), |path, part| path.join(part))
    }

    pub fn stat(&self, rel: &str) -> Option<Entry> {
        if !inside(rel) {
            return None;
        }
        match self {
            Store::Disk(root) => {
                let path = Self::path(root, rel);
                let meta = fs::metadata(&path).ok()?;
                let modified = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64);
                Some(Entry { name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), is_dir: meta.is_dir(), size: meta.len(), modified })
            }
            Store::Mtp(conn) => conn.stat(rel),
        }
    }

    pub fn is_file(&self, rel: &str) -> bool {
        self.stat(rel).is_some_and(|e| !e.is_dir)
    }

    pub fn is_dir(&self, rel: &str) -> bool {
        self.stat(rel).is_some_and(|e| e.is_dir)
    }

    /// What a folder holds; links on a disk are left out (they could lead out of the reader).
    pub fn list(&self, rel: &str) -> Vec<Entry> {
        if !inside(rel) {
            return Vec::new();
        }
        match self {
            Store::Disk(root) => fs::read_dir(Self::path(root, rel))
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|e| {
                    let kind = e.file_type().ok()?;
                    if kind.is_symlink() {
                        return None;
                    }
                    let meta = e.metadata().ok()?;
                    let modified = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64);
                    Some(Entry { name: e.file_name().to_string_lossy().into_owned(), is_dir: kind.is_dir(), size: meta.len(), modified })
                })
                .collect(),
            Store::Mtp(conn) => conn.list(rel),
        }
    }

    /// The names in a folder, whatever they are (links too), each with whether it is a folder; or
    /// why they cannot be read: "nothing there" and "not known" are not the same to who is about to
    /// write there.
    pub fn names(&self, rel: &str) -> Result<Vec<(String, bool)>, String> {
        if !inside(rel) {
            return Err(format!("{rel}: outside the reader"));
        }
        match self {
            Store::Disk(root) => fs::read_dir(Self::path(root, rel))
                .and_then(|dir| dir.map(|e| e.and_then(|e| Ok((e.file_name().to_string_lossy().into_owned(), e.file_type()?.is_dir())))).collect())
                .map_err(|e| format!("{rel}: {e}")),
            Store::Mtp(conn) => Ok(conn.entries(rel)?.into_iter().map(|e| (e.name, e.is_dir)).collect()),
        }
    }

    pub fn read(&self, rel: &str) -> Option<Vec<u8>> {
        if !inside(rel) {
            return None;
        }
        match self {
            Store::Disk(root) => fs::read(Self::path(root, rel)).ok(),
            Store::Mtp(conn) => conn.read(rel).ok(),
        }
    }

    pub fn create_dir_all(&self, rel: &str) -> Result<(), String> {
        if !inside(rel) {
            return Err(format!("{rel}: outside the reader"));
        }
        match self {
            Store::Disk(root) => fs::create_dir_all(Self::path(root, rel)).map_err(|e| e.to_string()),
            Store::Mtp(conn) => conn.create_dir_all(rel).map(|_| ()),
        }
    }

    /// Writes a small file in one go (a list kept on the reader); it appears whole or not at all.
    pub fn write_json<T: Serialize>(&self, rel: &str, value: &T) -> Result<(), String> {
        let mut text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
        text.push('\n');
        self.write(rel, text.as_bytes())
    }

    /// Writes a small file in one go; it appears whole or not at all.
    pub fn write(&self, rel: &str, bytes: &[u8]) -> Result<(), String> {
        if !inside(rel) {
            return Err(format!("{rel}: outside the reader"));
        }
        match self {
            Store::Disk(root) => {
                let path = Self::path(root, rel);
                if let Some(parent) = path.parent() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                // on the reader's disk before it takes its name: a reader is unplugged without warning
                crate::durable::write(&path, bytes).map_err(|e| e.to_string())
            }
            Store::Mtp(conn) => conn.write(rel, bytes),
        }
    }

    /// Where a copy of a book is to be made before it goes to `rel`: beside it on a disk (the
    /// copy then only changes name), in the computer's temporary folder for an MTP device.
    pub fn staging(&self, rel: &str) -> PathBuf {
        match self {
            Store::Disk(root) => tmp_path(&Self::path(root, rel)),
            Store::Mtp(_) => std::env::temp_dir().join(format!("armarius-send-{}.part", uuid::Uuid::new_v4())),
        }
    }

    /// Puts at `rel` the copy made at `staged` (see `staging`). Returns its size.
    pub fn put_staged(&self, rel: &str, staged: &Path, cancel: &AtomicBool) -> Result<u64, String> {
        match self {
            Store::Disk(root) => {
                let target = Self::path(root, rel);
                // (the copy was forced onto the reader's disk when it was made, see `embed::write_copy`;
                // its name is now asked to reach the disk too)
                crate::durable::rename(staged, &target).map_err(|e| e.to_string())?;
                Ok(fs::metadata(&target).map(|m| m.len()).unwrap_or(0))
            }
            Store::Mtp(conn) => {
                let sent = conn.put_file(rel, staged, cancel);
                let _ = fs::remove_file(staged);
                sent
            }
        }
    }

    /// Copies a file of the computer to `rel`, checked. "cancelled" when the user stopped it.
    pub fn put_file(&self, rel: &str, source: &Path, cancel: &AtomicBool) -> Result<u64, String> {
        if !inside(rel) {
            return Err(format!("{rel}: outside the reader"));
        }
        match self {
            Store::Disk(root) => copy_checked(source, &Self::path(root, rel), cancel, &AtomicU64::new(0)).map(|(_, size)| size),
            Store::Mtp(conn) => conn.put_file(rel, source, cancel),
        }
    }

    pub fn remove_file(&self, rel: &str) -> Result<(), String> {
        if !inside(rel) {
            return Err(format!("{rel}: outside the reader"));
        }
        match self {
            Store::Disk(root) => fs::remove_file(Self::path(root, rel)).map_err(|e| e.to_string()),
            Store::Mtp(conn) => conn.remove_file(rel),
        }
    }

    /// Removes a folder only when it holds nothing; never the reader's root.
    pub fn remove_dir_if_empty(&self, rel: &str) {
        if !inside(rel) || rel.split('/').all(str::is_empty) {
            return;
        }
        match self {
            Store::Disk(root) => {
                let _ = fs::remove_dir(Self::path(root, rel));
            }
            Store::Mtp(conn) => conn.remove_dir_if_empty(rel),
        }
    }

    /// Bytes free on the reader.
    pub fn available(&self) -> Option<u64> {
        match self {
            Store::Disk(root) => fs4::available_space(root).ok(),
            Store::Mtp(conn) => Some(conn.free_bytes()),
        }
    }
}

/// The folder of a path on the reader ("a/b/c.epub" → "a/b").
pub fn parent(rel: &str) -> &str {
    rel.rsplit_once('/').map_or("", |(folder, _)| folder)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_leaves_the_reader() {
        let store = Store::Disk(std::env::temp_dir());
        assert!(store.read("../secret").is_none());
        assert!(store.remove_file("a/../../b").is_err());
        assert!(!inside("/etc/passwd"));
        assert!(inside("documents/Armarius/Mort.azw3"));
        assert_eq!(parent("a/b/c.epub"), "a/b");
        assert_eq!(parent("c.epub"), "");
    }
}
