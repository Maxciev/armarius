//! Reading a book inside Librarian: the books open in tabs, the place reached in each, and how
//! the page looks. All of it is kept in Librarian's data folder (`reading.json`), on this
//! computer: closing Librarian and coming back days later finds every tab at its page.
//!
//! The library itself is only read here (the file of a book); what a book's card says about
//! reading ("reading", "read") is written by `folder::edit::mark_reading`.

use crate::error::{AppError, AppResult};
use crate::folder::card::{self, BookFile};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Where the reader is in one book.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Place {
    /// The format read ("EPUB"): a place is exact in the file it was taken in.
    pub format: String,
    /// The exact place in that file, as the reading engine names it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cfi: Option<String>,
    /// The part of the book before that place, 0 to 1: holds in any format of the book.
    pub fraction: f64,
    /// When the book was last read (ISO).
    pub at: String,
}

/// What Librarian remembers about reading, from one opening to the next.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Memory {
    /// The books open in tabs (their cards' ids), in the order of the tabs.
    pub tabs: Vec<String>,
    /// The tab shown when Librarian was closed; absent when it was the library.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active: Option<String>,
    /// Book (its card's id) → the place reached. Kept when a tab is closed.
    pub places: BTreeMap<String, Place>,
    /// How the page looks (paper, size of the text…): the interface's own words.
    pub look: serde_json::Value,
}

/// One change at a time: two tabs saving their place must not undo each other.
static WRITING: Mutex<()> = Mutex::new(());

fn path(data: &Path) -> PathBuf {
    data.join("reading.json")
}

/// What was remembered; nothing when Librarian never read a book, or cannot read its notes.
pub fn load(data: &Path) -> Memory {
    fs::read_to_string(path(data)).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

fn change(data: &Path, with: impl FnOnce(&mut Memory)) -> AppResult<()> {
    let _guard = WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut memory = load(data);
    let before = memory.clone();
    with(&mut memory);
    if memory != before {
        fs::create_dir_all(data)?;
        card::write_json(&path(data), &memory)?;
    }
    Ok(())
}

/// The tabs as they are now, and the one shown.
pub fn save_tabs(data: &Path, tabs: Vec<String>, active: Option<String>) -> AppResult<()> {
    change(data, |memory| {
        memory.active = active.filter(|book| tabs.contains(book));
        memory.tabs = tabs;
    })
}

/// The place reached in a book.
pub fn save_place(data: &Path, book: &str, mut place: Place, now: i64) -> AppResult<()> {
    if book.is_empty() || !place.fraction.is_finite() {
        return Err(AppError::new("internal", "reading place"));
    }
    place.fraction = place.fraction.clamp(0.0, 1.0);
    place.at = card::iso(now);
    change(data, |memory| {
        memory.places.insert(book.to_string(), place);
    })
}

pub fn save_look(data: &Path, look: serde_json::Value) -> AppResult<()> {
    change(data, |memory| memory.look = look)
}

/// The bytes of the book's file in this format, for the reading engine. `files` are those the
/// book's card names; only a plain file name inside the book's folder is ever read.
pub fn file(folder: &Path, files: &[BookFile], format: &str) -> AppResult<Vec<u8>> {
    let found = files.iter().find(|f| f.format.eq_ignore_ascii_case(format)).ok_or_else(|| AppError::new("bookFileMissing", format))?;
    let plain = Path::new(&found.name).file_name().is_some_and(|name| name == found.name.as_str());
    if !plain {
        return Err(AppError::new("bookFileMissing", &found.name));
    }
    fs::read(folder.join(&found.name)).map_err(|e| AppError::new("bookFileMissing", format!("{}: {e}", found.name)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("librarian-reading-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn remembers_tabs_places_and_look() {
        let data = scratch("memory");
        assert_eq!(load(&data), Memory::default());

        save_tabs(&data, vec!["a".into(), "b".into()], Some("b".into())).unwrap();
        save_place(&data, "b", Place { format: "EPUB".into(), cfi: Some("epubcfi(/6/4!/4/2)".into()), fraction: 0.42, at: String::new() }, 1_795_000_000).unwrap();
        save_look(&data, serde_json::json!({ "paper": "eink", "size": 110 })).unwrap();

        let memory = load(&data);
        assert_eq!(memory.tabs, ["a", "b"]);
        assert_eq!(memory.active.as_deref(), Some("b"));
        let place = &memory.places["b"];
        assert_eq!((place.format.as_str(), place.cfi.as_deref(), place.fraction), ("EPUB", Some("epubcfi(/6/4!/4/2)"), 0.42));
        assert!(place.at.starts_with("20"));
        assert_eq!(memory.look["size"], 110);

        // a tab closed: its place stays, for the day the book is opened again
        save_tabs(&data, vec!["a".into()], Some("b".into())).unwrap();
        let memory = load(&data);
        assert_eq!(memory.tabs, ["a"]);
        assert_eq!(memory.active, None);
        assert!(memory.places.contains_key("b"));

        // a place that is no number is refused, one out of bounds is brought back
        assert!(save_place(&data, "a", Place { fraction: f64::NAN, ..Default::default() }, 1).is_err());
        save_place(&data, "a", Place { fraction: 7.0, ..Default::default() }, 1).unwrap();
        assert_eq!(load(&data).places["a"].fraction, 1.0);

        // notes that cannot be read are no reason to fail: reading starts afresh
        fs::write(path(&data), "{ not json").unwrap();
        assert_eq!(load(&data), Memory::default());
        let _ = fs::remove_dir_all(&data);
    }

    #[test]
    fn reads_only_a_file_of_the_book() {
        let dir = scratch("file");
        fs::write(dir.join("Mort.epub"), b"epub").unwrap();
        fs::write(dir.join("secret.txt"), b"no").unwrap();
        let book = dir.join("book");
        fs::create_dir_all(&book).unwrap();
        fs::write(book.join("Mort.epub"), b"the book").unwrap();
        let files = vec![
            BookFile { name: "Mort.epub".into(), format: "EPUB".into(), size: 8, sha256: None, converted: None },
            BookFile { name: "../secret.txt".into(), format: "MOBI".into(), size: 2, sha256: None, converted: None },
            BookFile { name: "gone.fb2".into(), format: "FB2".into(), size: 2, sha256: None, converted: None },
        ];
        assert_eq!(file(&book, &files, "epub").unwrap(), b"the book");
        assert_eq!(file(&book, &files, "MOBI").unwrap_err().code, "bookFileMissing");
        assert_eq!(file(&book, &files, "FB2").unwrap_err().code, "bookFileMissing");
        assert_eq!(file(&book, &files, "AZW3").unwrap_err().code, "bookFileMissing");
        let _ = fs::remove_dir_all(&dir);
    }
}
