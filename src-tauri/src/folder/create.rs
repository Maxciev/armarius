//! What the ways of making a library share: a file copied and checked against its original
//! (SHA-256), and the card of a book as another program's catalogue describes it.
//!
//! (The copy of a whole library into a new folder, which this file was written for, is gone:
//! the window takes a folder where it is, see `adopt`.)

use super::card::{CARD_FORMAT, CalibreOrigin, Card, Origin, SeriesRef, tmp_path};
use crate::calibre::{self, Book, Details};
use crate::durable;
use crate::error::AppResult;
use crate::library;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Files a sync service or the system leaves in a folder that is otherwise empty.
const IGNORED: [&str; 3] = ["desktop.ini", "thumbs.db", ".ds_store"];

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    pub book: i64,
    pub title: String,
    pub detail: String,
}

pub(crate) fn is_empty_folder(path: &Path) -> bool {
    let Ok(entries) = fs::read_dir(path) else { return !path.exists() };
    entries.flatten().all(|e| IGNORED.contains(&e.file_name().to_string_lossy().to_lowercase().as_str()))
}

/// The calibre library, as the snapshot kept in the data folder describes it.
pub(super) struct Snapshot {
    pub(super) books: Vec<Book>,
    pub(super) details: HashMap<i64, Details>,
    pub(super) library_id: Option<String>,
}

pub(super) fn read_calibre(data: &Path) -> AppResult<Snapshot> {
    let db = library::snapshot_path(data);
    Ok(Snapshot { books: calibre::read_books(&db)?, details: calibre::read_details(&db)?, library_id: calibre::library_id(&db) })
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn hash_file(path: &Path) -> std::io::Result<(String, u64)> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    let mut size = 0u64;
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
        size += n as u64;
    }
    Ok((hex(&hasher.finalize()), size))
}

/// Copies a file and checks the copy: the bytes written, read back, must be the bytes read.
/// The copy appears under its final name only once it is complete, on the disk and checked.
pub(crate) fn copy_checked(source: &Path, target: &Path, cancel: &AtomicBool, copied: &AtomicU64) -> Result<(String, u64), String> {
    let tmp = tmp_path(target);
    let outcome = (|| -> Result<(String, u64), String> {
        let mut input = File::open(source).map_err(|e| format!("{}: {e}", source.display()))?;
        let modified = input.metadata().and_then(|m| m.modified()).ok();
        let mut output = File::create(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
        let mut hasher = Sha256::new();
        let mut buffer = vec![0u8; 1 << 20];
        let mut size = 0u64;
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err("cancelled".into());
            }
            let n = input.read(&mut buffer).map_err(|e| format!("{}: {e}", source.display()))?;
            if n == 0 {
                break;
            }
            hasher.update(&buffer[..n]);
            output.write_all(&buffer[..n]).map_err(|e| format!("{}: {e}", tmp.display()))?;
            size += n as u64;
            copied.fetch_add(n as u64, Ordering::Relaxed);
        }
        // keep the file's date: the book is not newer because it was copied
        if let Some(modified) = modified {
            let _ = output.set_modified(modified);
        }
        // on the disk, not only in the system's memory: the original may be taken away once this returns
        durable::sync(&output).map_err(|e| format!("{}: {e}", tmp.display()))?;
        drop(output);
        let expected = hex(&hasher.finalize());
        let (written, written_size) = hash_file(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
        if written != expected || written_size != size {
            return Err(format!("{}: the copy differs from the original", target.display()));
        }
        durable::rename(&tmp, target).map_err(|e| format!("{}: {e}", target.display()))?;
        Ok((expected, size))
    })();
    if outcome.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    outcome
}

/// The card of a book as calibre describes it.
pub(super) fn card_from_calibre(book: &Book, details: &Details, library_id: &Option<String>) -> Card {
    let cycle = book.custom_series.iter().find(|c| c.label == "cycle").or(book.custom_series.first());
    Card {
        format: CARD_FORMAT,
        id: book.uuid.clone().filter(|u| !u.trim().is_empty()).unwrap_or_else(|| uuid::Uuid::new_v4().to_string()),
        title: book.title.clone(),
        sort_title: Some(book.sort.clone()).filter(|s| !s.is_empty()),
        authors: book.authors.clone(),
        author_sort: Some(book.author_sort.clone()).filter(|s| !s.is_empty()),
        series: book.series.as_ref().map(|name| SeriesRef { name: name.clone(), index: Some(book.series_index) }),
        cycle: cycle.map(|c| SeriesRef { name: c.value.clone(), index: c.index }),
        tags: book.tags.clone(),
        languages: book.languages.clone(),
        published: book.pubdate.clone(),
        publisher: details.publisher.clone(),
        identifiers: details.identifiers.clone(),
        description: details.comments.clone(),
        rating: book.rating.map(|r| r as f64 / 2.0),
        added: book.added.clone(),
        origin: Some(Origin { calibre: Some(CalibreOrigin { id: book.id, library: library_id.clone() }) }),
        ..Default::default()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use rusqlite::Connection;

    /// A calibre library with three books: two with the same author and title, one whose file is gone.
    pub(crate) fn calibre_library(root: &Path) {
        fs::create_dir_all(root).unwrap();
        let conn = Connection::open(root.join("metadata.db")).unwrap();
        conn.execute_batch(
            "CREATE TABLE books (id INTEGER PRIMARY KEY, title TEXT, sort TEXT, author_sort TEXT, series_index REAL, pubdate TEXT, timestamp TEXT, has_cover BOOL, path TEXT, uuid TEXT);
             CREATE TABLE authors (id INTEGER PRIMARY KEY, name TEXT);
             CREATE TABLE books_authors_link (id INTEGER PRIMARY KEY, book INTEGER, author INTEGER);
             CREATE TABLE tags (id INTEGER PRIMARY KEY, name TEXT);
             CREATE TABLE books_tags_link (id INTEGER PRIMARY KEY, book INTEGER, tag INTEGER);
             CREATE TABLE languages (id INTEGER PRIMARY KEY, lang_code TEXT);
             CREATE TABLE books_languages_link (id INTEGER PRIMARY KEY, book INTEGER, lang_code INTEGER, item_order INTEGER);
             CREATE TABLE data (id INTEGER PRIMARY KEY, book INTEGER, format TEXT, uncompressed_size INTEGER, name TEXT);
             CREATE TABLE series (id INTEGER PRIMARY KEY, name TEXT);
             CREATE TABLE books_series_link (id INTEGER PRIMARY KEY, book INTEGER, series INTEGER);
             CREATE TABLE ratings (id INTEGER PRIMARY KEY, rating INTEGER);
             CREATE TABLE books_ratings_link (id INTEGER PRIMARY KEY, book INTEGER, rating INTEGER);
             CREATE TABLE comments (id INTEGER PRIMARY KEY, book INTEGER, text TEXT);
             CREATE TABLE publishers (id INTEGER PRIMARY KEY, name TEXT);
             CREATE TABLE books_publishers_link (id INTEGER PRIMARY KEY, book INTEGER, publisher INTEGER);
             CREATE TABLE identifiers (id INTEGER PRIMARY KEY, book INTEGER, type TEXT, val TEXT);
             CREATE TABLE custom_columns (id INTEGER PRIMARY KEY, label TEXT, name TEXT, datatype TEXT);
             CREATE TABLE library_id (id INTEGER PRIMARY KEY, uuid TEXT);
             INSERT INTO library_id (uuid) VALUES ('lib-1');
             INSERT INTO authors VALUES (1, 'Terry Pratchett');
             INSERT INTO series VALUES (1, 'Discworld');
             INSERT INTO tags VALUES (1, 'Fantasy');
             INSERT INTO languages VALUES (1, 'eng');
             INSERT INTO ratings VALUES (1, 8);
             INSERT INTO publishers VALUES (1, 'Gollancz');
             INSERT INTO books VALUES (7, 'Mort: a novel?', 'Mort', 'Pratchett, Terry', 4.0, '1987-10-31 23:00:00+00:00', '2021-01-09 16:11:28+00:00', 1, 'Terry Pratchett/Mort (7)', 'uuid-7');
             INSERT INTO books VALUES (8, 'Mort: a novel?', 'Mort', 'Pratchett, Terry', 1.0, '0101-01-01 00:00:00+00:00', '2021-01-10 16:11:28+00:00', 0, 'Terry Pratchett/Mort (8)', 'uuid-8');
             INSERT INTO books VALUES (9, 'Sourcery', 'Sourcery', 'Pratchett, Terry', 1.0, NULL, NULL, 0, 'Terry Pratchett/Sourcery (9)', NULL);
             INSERT INTO books_authors_link (book, author) VALUES (7, 1), (8, 1), (9, 1);
             INSERT INTO books_series_link (book, series) VALUES (7, 1);
             INSERT INTO books_tags_link (book, tag) VALUES (7, 1);
             INSERT INTO books_languages_link (book, lang_code, item_order) VALUES (7, 1, 0);
             INSERT INTO books_ratings_link (book, rating) VALUES (7, 1);
             INSERT INTO books_publishers_link (book, publisher) VALUES (7, 1);
             INSERT INTO comments (book, text) VALUES (7, '<p>Death takes an apprentice.</p>');
             INSERT INTO identifiers (book, type, val) VALUES (7, 'isbn', '9780552131063');
             INSERT INTO data (book, format, uncompressed_size, name) VALUES (7, 'EPUB', 9, 'Mort - Terry Pratchett'), (7, 'PDF', 3, 'Mort - Terry Pratchett'),
                 (8, 'EPUB', 6, 'Mort - Terry Pratchett'), (9, 'EPUB', 5, 'Sourcery - Terry Pratchett');",
        )
        .unwrap();
        let book = |folder: &str, files: &[(&str, &[u8])]| {
            let dir = root.join("Terry Pratchett").join(folder);
            fs::create_dir_all(&dir).unwrap();
            for (name, bytes) in files {
                fs::create_dir_all(dir.join(name).parent().unwrap()).unwrap();
                fs::write(dir.join(name), bytes).unwrap();
            }
        };
        book("Mort (7)", &[("Mort - Terry Pratchett.epub", b"the novel"), ("Mort - Terry Pratchett.pdf", b"pdf"), ("cover.jpg", b"cover"), ("data/cover-reserve.jpg", b"spare")]);
        book("Mort (8)", &[("Mort - Terry Pratchett.epub", b"second")]);
        book("Sourcery (9)", &[]);
    }

    #[test]
    fn a_card_keeps_what_the_catalogue_says_of_its_book() {
        let tmp = std::env::temp_dir().join(format!("armarius-card-from-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        calibre_library(&tmp);
        let db = tmp.join("metadata.db");
        let (books, details) = (calibre::read_books(&db).unwrap(), calibre::read_details(&db).unwrap());
        let card_of = |id: i64| card_from_calibre(books.iter().find(|b| b.id == id).unwrap(), details.get(&id).unwrap_or(&Details::default()), &calibre::library_id(&db));

        let card = card_of(7);
        assert_eq!((card.id.as_str(), card.title.as_str()), ("uuid-7", "Mort: a novel?"));
        assert_eq!(card.published.as_deref(), Some("1987-11-01"));
        assert_eq!(card.series, Some(SeriesRef { name: "Discworld".into(), index: Some(4.0) }));
        assert_eq!((card.rating, card.publisher.as_deref()), (Some(4.0), Some("Gollancz")));
        assert_eq!(card.identifiers["isbn"], "9780552131063");
        assert_eq!(card.description.as_deref(), Some("<p>Death takes an apprentice.</p>"));
        assert_eq!(card.origin, Some(Origin { calibre: Some(CalibreOrigin { id: 7, library: Some("lib-1".into()) }) }));
        // a book without an identifier in the catalogue gets one
        assert!(!card_of(9).id.is_empty());
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_copy_is_checked_against_its_original() {
        let tmp = std::env::temp_dir().join(format!("armarius-copy-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let bytes: Vec<u8> = (0..3_000_000u32).map(|n| (n % 251) as u8).collect();
        fs::write(tmp.join("a.epub"), &bytes).unwrap();
        let (cancel, copied) = (AtomicBool::new(false), AtomicU64::new(0));
        let (hash, size) = copy_checked(&tmp.join("a.epub"), &tmp.join("b.epub"), &cancel, &copied).unwrap();
        assert_eq!((size, copied.load(Ordering::Relaxed)), (3_000_000, 3_000_000));
        assert_eq!(hash, hash_file(&tmp.join("b.epub")).unwrap().0);
        assert_eq!(fs::read(tmp.join("b.epub")).unwrap(), bytes);
        assert!(!fs::read_dir(&tmp).unwrap().flatten().any(|e| e.file_name().to_string_lossy().ends_with(".part")));
        assert!(copy_checked(&tmp.join("missing.epub"), &tmp.join("c.epub"), &cancel, &copied).is_err());
        assert!(!tmp.join("c.epub").exists() && !fs::read_dir(&tmp).unwrap().flatten().any(|e| e.file_name().to_string_lossy().ends_with(".part")));
        let _ = fs::remove_dir_all(&tmp);
    }
}
