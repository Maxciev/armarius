//! This device's index of the library folder: a small SQLite file in Armarius's data folder, so
//! that opening the library does not mean reading every card again. It can be deleted at any time:
//! `scan` rebuilds it from the folder.

use super::card::{self, Card, CARD_FILE, COVER_FILE};
use super::{find, names, read_marker, stat};
use crate::calibre::{Book, CustomSeries};
use crate::error::{AppError, AppResult};
use crate::library;
use rayon::prelude::*;
use rusqlite::{params, Connection};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

const INDEX_VERSION: &str = "5";

pub fn index_path(data: &Path) -> PathBuf {
    data.join("index.db")
}

pub(super) fn open(data: &Path) -> AppResult<Connection> {
    fs::create_dir_all(data)?;
    let conn = Connection::open(index_path(data))?;
    // (several things may write at once, covers being enhanced in the background for one)
    conn.busy_timeout(std::time::Duration::from_secs(20))?;
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS books (
             id INTEGER PRIMARY KEY,
             uuid TEXT NOT NULL UNIQUE,
             calibre_id INTEGER,
             folder TEXT NOT NULL,
             card_mtime INTEGER NOT NULL,
             card_size INTEGER NOT NULL,
             cover_mtime INTEGER,
             view TEXT NOT NULL,
             about TEXT
         );
         CREATE TABLE IF NOT EXISTS files (book INTEGER NOT NULL, sha256 TEXT NOT NULL, title TEXT NOT NULL);
         CREATE INDEX IF NOT EXISTS files_book ON files (book);",
    )?;
    // The summary searched by "To organize" came after: an older index gets the column, and each
    // book's summary is read from its card the first time it is asked for (`about_texts`).
    if conn.prepare("SELECT about FROM books LIMIT 0").is_err() {
        conn.execute_batch("ALTER TABLE books ADD COLUMN about TEXT;")?;
    }
    // What searching stands on (see `find`).
    find::prepare(&conn)?;
    // An index made by an earlier version does not know everything this one keeps: every card is
    // read again at the next scan. The rows stay, and with them each book's number: a book is not
    // given another number because Armarius was updated.
    let version: Option<String> = conn.query_row("SELECT value FROM meta WHERE key = 'version'", [], |r| r.get(0)).ok();
    if version.as_deref() != Some(INDEX_VERSION) {
        conn.execute_batch("UPDATE books SET card_mtime = -1;")?;
        conn.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('version', ?1)", [INDEX_VERSION])?;
        drop_numbered_thumbs(data);
    }
    Ok(conn)
}

/// The file name of a book's thumbnail: made from the id in its card, which the book keeps
/// wherever it goes, and not from its number in this index, which another book can be given when
/// the index is built again. (Not the id itself: nothing says a card's id can be a file name.)
pub fn thumb_name(card_id: &str) -> String {
    let digest = Sha256::digest(card_id.as_bytes());
    let name: String = digest.iter().take(16).map(|byte| format!("{byte:02x}")).collect();
    format!("{name}.jpg")
}

fn thumb_path(data: &Path, card_id: &str) -> PathBuf {
    library::thumbs_dir(data).join(thumb_name(card_id))
}

/// Thumbnails used to be named after the book's number (`1234.jpg`). Those are removed: a number
/// may have gone to another book since, and nothing says whose cover such a file shows.
fn drop_numbered_thumbs(data: &Path) {
    let Ok(entries) = fs::read_dir(library::thumbs_dir(data)) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.strip_suffix(".jpg").is_some_and(|stem| !stem.is_empty() && stem.bytes().all(|b| b.is_ascii_digit())) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// The card's summary as plain text, for searching ("" when it has none).
pub fn about(card: &Card) -> String {
    let text = card.description.as_deref().map(crate::bookfile::plain).unwrap_or_default();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The book as the interface shows it, from its card.
pub fn view(id: i64, folder: &str, card: &Card, has_cover: bool) -> Book {
    let mut formats: Vec<String> = card.files.iter().map(|f| f.format.to_uppercase()).collect();
    formats.sort();
    formats.dedup();
    Book {
        id,
        title: card.title.clone(),
        sort: card.sort_title.clone().unwrap_or_else(|| card::title_sort(&card.title, card.language())),
        authors: card.authors.clone(),
        author_sort: card.author_sort.clone().unwrap_or_else(|| card::author_sort(&card.authors)),
        series: card.series.as_ref().map(|s| s.name.clone()),
        series_index: card.series.as_ref().and_then(|s| s.index).unwrap_or(1.0),
        custom_series: card
            .cycle
            .as_ref()
            .map(|c| vec![CustomSeries { label: "cycle".into(), name: "Cycle".into(), value: c.name.clone(), index: c.index }])
            .unwrap_or_default(),
        tags: card.tags.clone(),
        languages: card.languages.clone(),
        formats,
        pubdate: card.published.clone(),
        added: card.added.clone(),
        rating: card.rating.map(|stars| (stars * 2.0).round() as i64).filter(|r| *r > 0),
        has_cover,
        has_comments: card.description.as_ref().is_some_and(|d| !d.trim().is_empty()),
        path: folder.to_string(),
        uuid: Some(card.id.clone()),
        thumb: has_cover.then(|| thumb_name(&card.id)),
        read: card.reading.as_ref().map(|r| r.status.clone()).filter(|s| s == "read" || s == "reading"),
        organized: card.organized.is_some(),
    }
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ScanReport {
    pub books: usize,
    pub added: usize,
    pub updated: usize,
    pub removed: usize,
    /// Folders whose card could not be read.
    pub unreadable: Vec<String>,
    /// Folders holding a second copy of a book already found elsewhere.
    pub duplicates: Vec<String>,
    pub thumbs_made: usize,
    pub seconds: f64,
}

struct Row {
    id: i64,
    uuid: String,
    card_mtime: i64,
    card_size: i64,
    cover_mtime: Option<i64>,
}

pub(crate) struct Found {
    pub(crate) folder: String,
    card_mtime: i64,
    card_size: i64,
    cover_mtime: Option<i64>,
}

/// Every book folder of the library: `<Author>/<Title>/book.json`.
pub(crate) fn book_folders(library: &Path) -> AppResult<Vec<Found>> {
    let mut authors: Vec<PathBuf> = Vec::new();
    for entry in fs::read_dir(library).map_err(|e| AppError::new("libraryUnreachable", format!("{}: {e}", library.display())))? {
        let entry = entry?;
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            authors.push(entry.path());
        }
    }
    let mut found: Vec<Found> = authors
        .par_iter()
        .flat_map_iter(|author| {
            let author_name = author.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let mut out = Vec::new();
            if let Ok(entries) = fs::read_dir(author) {
                for entry in entries.flatten() {
                    let dir = entry.path();
                    if let Some((card_mtime, card_size)) = stat(&dir.join(CARD_FILE)) {
                        out.push(Found {
                            folder: format!("{author_name}/{}", entry.file_name().to_string_lossy()),
                            card_mtime,
                            card_size: card_size as i64,
                            cover_mtime: stat(&dir.join(COVER_FILE)).map(|(m, _)| m),
                        });
                    }
                }
            }
            out
        })
        .collect();
    found.sort_by(|a, b| a.folder.cmp(&b.folder));
    Ok(found)
}

fn thumb_is_current(data: &Path, card_id: &str, cover_mtime: i64) -> bool {
    stat(&thumb_path(data, card_id)).is_some_and(|(thumb, _)| thumb >= cover_mtime)
}

/// Brings the index in line with the folder: new books, changed cards, removed folders, and the
/// cover thumbnails. Cards that did not change since the last scan are not read again.
pub fn scan<F>(library: &Path, data: &Path, progress: F) -> AppResult<ScanReport>
where
    F: Fn(usize, usize) + Sync,
{
    let started = Instant::now();
    let marker = read_marker(library).ok_or_else(|| AppError::new("notALibrary", library.display()))?;
    let mut conn = open(data)?;
    let known: Option<String> = conn.query_row("SELECT value FROM meta WHERE key = 'library'", [], |r| r.get(0)).ok();
    // The index is of another library: start again, thumbnails included (a copy of a library
    // holds the same cards, and its covers may be others).
    let other_library = known.as_deref().is_some_and(|id| id != marker.id);
    if known.as_deref() != Some(marker.id.as_str()) {
        conn.execute_batch("DELETE FROM books; DELETE FROM files;")?;
        find::clear(&conn)?;
        conn.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('library', ?1)", [&marker.id])?;
    }

    let mut rows: HashMap<String, Row> = HashMap::new();
    {
        let mut stmt = conn.prepare("SELECT id, uuid, folder, card_mtime, card_size, cover_mtime FROM books")?;
        let found = stmt.query_map([], |r| {
            Ok((r.get::<_, String>(2)?, Row { id: r.get(0)?, uuid: r.get(1)?, card_mtime: r.get(3)?, card_size: r.get(4)?, cover_mtime: r.get(5)? }))
        })?;
        for row in found {
            let (folder, row) = row?;
            rows.insert(names::key(&folder), row);
        }
    }
    let by_uuid: HashMap<String, i64> = rows.values().map(|r| (r.uuid.clone(), r.id)).collect();
    let old_cover: HashMap<i64, Option<i64>> = rows.values().map(|r| (r.id, r.cover_mtime)).collect();
    // books (their cards' ids) whose cover is another file than at the last scan: their thumbnail is made again
    let mut new_cover: HashSet<String> = HashSet::new();
    let mut used_ids: HashSet<i64> = rows.values().map(|r| r.id).collect();
    let mut next_id = used_ids.iter().copied().max().unwrap_or(0) + 1;

    let folders = book_folders(library)?;
    let total = folders.len();
    progress(0, total);

    // Cards to read: new folders and cards changed since the last scan.
    let changed: Vec<&Found> = folders
        .iter()
        .filter(|f| !rows.get(&names::key(&f.folder)).is_some_and(|r| r.card_mtime == f.card_mtime && r.card_size == f.card_size && r.cover_mtime == f.cover_mtime))
        .collect();
    let read: Vec<(&Found, Result<Card, String>)> =
        changed.par_iter().map(|f| (*f, Card::read(&library.join(&f.folder)).map_err(|e| e.detail))).collect();
    // numbers of calibre books are theirs: a book that never was in calibre takes one above them all
    let highest = read.iter().filter_map(|(_, card)| card.as_ref().ok().and_then(Card::calibre_id)).max().unwrap_or(0);
    next_id = next_id.max(highest + 1);

    let mut report = ScanReport::default();
    let mut seen: HashSet<String> = HashSet::new();
    let changed_keys: HashSet<String> = changed.iter().map(|f| names::key(&f.folder)).collect();
    // Books whose card did not change keep their row.
    for f in &folders {
        let key = names::key(&f.folder);
        if !changed_keys.contains(&key)
            && let Some(row) = rows.get(&key)
        {
            seen.insert(row.uuid.clone());
        }
    }

    let tx = conn.transaction()?;
    let mut covers: Vec<(String, String, i64)> = Vec::new();
    for (f, card) in read {
        let card = match card {
            Ok(card) => card,
            Err(_) => {
                report.unreadable.push(f.folder.clone());
                continue;
            }
        };
        if !seen.insert(card.id.clone()) {
            report.duplicates.push(f.folder.clone());
            continue;
        }
        let id = match by_uuid.get(&card.id) {
            Some(id) => {
                report.updated += 1;
                if old_cover.get(id).copied().flatten() != f.cover_mtime {
                    new_cover.insert(card.id.clone());
                }
                *id
            }
            None => {
                report.added += 1;
                let id = card.calibre_id().filter(|id| *id > 0 && !used_ids.contains(id)).unwrap_or_else(|| {
                    while used_ids.contains(&next_id) {
                        next_id += 1;
                    }
                    next_id
                });
                used_ids.insert(id);
                id
            }
        };
        let book = view(id, &f.folder, &card, f.cover_mtime.is_some());
        let json = serde_json::to_string(&book).map_err(|e| AppError::new("internal", e))?;
        tx.execute(
            "INSERT INTO books (id, uuid, calibre_id, folder, card_mtime, card_size, cover_mtime, view, about) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(id) DO UPDATE SET uuid = ?2, calibre_id = ?3, folder = ?4, card_mtime = ?5, card_size = ?6, cover_mtime = ?7, view = ?8, about = ?9",
            params![id, card.id, card.calibre_id(), f.folder, f.card_mtime, f.card_size, f.cover_mtime, json, about(&card)],
        )?;
        write_files(&tx, id, &card)?;
        find::write(&tx, id, &card, &book)?;
    }
    // Books whose folder is gone (or now holds another book).
    let gone: Vec<&Row> = rows.values().filter(|r| !seen.contains(&r.uuid)).collect();
    for row in &gone {
        tx.execute("DELETE FROM books WHERE id = ?1", [row.id])?;
        tx.execute("DELETE FROM files WHERE book = ?1", [row.id])?;
        find::forget(&tx, row.id)?;
        let _ = fs::remove_file(thumb_path(data, &row.uuid));
    }
    report.removed = gone.len();
    {
        let mut stmt = tx.prepare("SELECT uuid, folder, cover_mtime FROM books WHERE cover_mtime IS NOT NULL")?;
        let found = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))?;
        for row in found {
            covers.push(row?);
        }
    }
    report.books = tx.query_row("SELECT count(*) FROM books", [], |r| r.get::<_, i64>(0))? as usize;
    tx.commit()?;

    // Thumbnails of new and changed covers.
    let thumbs = library::thumbs_dir(data);
    fs::create_dir_all(&thumbs)?;
    let todo: Vec<&(String, String, i64)> =
        covers.iter().filter(|(card_id, _, mtime)| other_library || new_cover.contains(card_id) || !thumb_is_current(data, card_id, *mtime)).collect();
    let done = std::sync::atomic::AtomicUsize::new(0);
    let total_thumbs = todo.len();
    report.thumbs_made = todo
        .par_iter()
        .filter(|(card_id, folder, _)| {
            let made = library::make_thumb(&library.join(folder).join(COVER_FILE), &thumbs.join(thumb_name(card_id)), true).is_ok();
            let n = done.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            if n.is_multiple_of(25) || n == total_thumbs {
                progress(n, total_thumbs);
            }
            made
        })
        .count();
    report.seconds = started.elapsed().as_secs_f64();
    Ok(report)
}

fn write_files(conn: &Connection, id: i64, card: &Card) -> AppResult<()> {
    conn.execute("DELETE FROM files WHERE book = ?1", [id])?;
    for hash in card.files.iter().filter_map(|f| f.sha256.as_ref()) {
        conn.execute("INSERT INTO files (book, sha256, title) VALUES (?1, ?2, ?3)", params![id, hash, card.title])?;
    }
    Ok(())
}

/// Every file of the library the index knows by its content: SHA-256 → title of its book.
pub fn file_hashes(data: &Path) -> AppResult<std::collections::BTreeMap<String, String>> {
    let conn = open(data)?;
    let mut stmt = conn.prepare("SELECT sha256, title FROM files")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let mut out = std::collections::BTreeMap::new();
    for row in rows {
        let (hash, title) = row?;
        out.insert(hash, title);
    }
    Ok(out)
}

/// The files several books hold: for each such file, the books (index ids) that have it.
pub fn shared_files(data: &Path) -> AppResult<Vec<Vec<i64>>> {
    let conn = open(data)?;
    let mut stmt = conn.prepare("SELECT sha256, book FROM files ORDER BY sha256, book")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
    let mut holders: std::collections::BTreeMap<String, Vec<i64>> = std::collections::BTreeMap::new();
    for row in rows {
        let (hash, book) = row?;
        let books = holders.entry(hash).or_default();
        if !books.contains(&book) {
            books.push(book);
        }
    }
    Ok(holders.into_values().filter(|books| books.len() > 1).collect())
}

/// The folders of the library's books, relative to the library.
pub fn folders(data: &Path) -> AppResult<Vec<String>> {
    let conn = open(data)?;
    let mut stmt = conn.prepare("SELECT folder FROM books")?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// True when cards have to be read again: an index made by an earlier version, which did not
/// keep everything this one does (what searching needs, or anything else `open` marks to be read
/// again). A scan settles it.
pub fn stale(data: &Path) -> bool {
    open(data).is_ok_and(|conn| find::stale(&conn) || conn.query_row("SELECT EXISTS (SELECT 1 FROM books WHERE card_mtime < 0)", [], |r| r.get::<_, bool>(0)).unwrap_or(false))
}

/// The library's books, from the index.
pub fn load(data: &Path) -> AppResult<Vec<Book>> {
    let conn = open(data)?;
    let mut stmt = conn.prepare("SELECT view FROM books ORDER BY id")?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
    let mut books = Vec::new();
    for row in rows {
        books.push(serde_json::from_str::<Book>(&row?).map_err(|e| AppError::new("internal", e))?);
    }
    Ok(books)
}

/// Each book's summary as plain text (books without one left out), for the search of "To
/// organize". A summary the index does not hold yet (an index made before it kept them) is read
/// from the book's card once, then kept.
pub fn about_texts(library: &Path, data: &Path) -> AppResult<HashMap<i64, String>> {
    let mut conn = open(data)?;
    let mut known: HashMap<i64, String> = HashMap::new();
    let mut missing: Vec<(i64, String)> = Vec::new();
    {
        let mut stmt = conn.prepare("SELECT id, folder, about FROM books")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?)))?;
        for row in rows {
            match row? {
                (id, _, Some(text)) => {
                    known.insert(id, text);
                }
                (id, folder, None) => missing.push((id, folder)),
            }
        }
    }
    if !missing.is_empty() && library.is_dir() {
        let read: Vec<(i64, String)> = missing.par_iter().filter_map(|(id, folder)| Card::read(&library.join(folder)).ok().map(|card| (*id, about(&card)))).collect();
        let tx = conn.transaction()?;
        for (id, text) in &read {
            tx.execute("UPDATE books SET about = ?2 WHERE id = ?1", params![id, text])?;
        }
        tx.commit()?;
        known.extend(read);
    }
    known.retain(|_, text| !text.is_empty());
    Ok(known)
}

/// Where a book is: (index id, folder relative to the library).
#[derive(Clone, Debug, PartialEq)]
pub struct Location {
    pub id: i64,
    pub folder: String,
}

/// The book copied from this calibre book, if it is in the library.
pub fn by_calibre_id(data: &Path, calibre_id: i64) -> AppResult<Option<Location>> {
    let conn = open(data)?;
    let found = conn
        .query_row("SELECT id, folder FROM books WHERE calibre_id = ?1 ORDER BY id LIMIT 1", [calibre_id], |r| Ok(Location { id: r.get(0)?, folder: r.get(1)? }));
    match found {
        Ok(location) => Ok(Some(location)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Where the book whose card has this id is: the one way to find a book again that holds
/// whatever becomes of the index.
pub fn by_card_id(data: &Path, card_id: &str) -> AppResult<Option<Location>> {
    let conn = open(data)?;
    match conn.query_row("SELECT id, folder FROM books WHERE uuid = ?1", [card_id], |r| Ok(Location { id: r.get(0)?, folder: r.get(1)? })) {
        Ok(location) => Ok(Some(location)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// The id in the card of the book with this index id.
pub fn card_id_of(data: &Path, id: i64) -> AppResult<Option<String>> {
    let conn = open(data)?;
    match conn.query_row("SELECT uuid FROM books WHERE id = ?1", [id], |r| r.get(0)) {
        Ok(card_id) => Ok(Some(card_id)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Where the book with this index id is.
pub fn by_id(data: &Path, id: i64) -> AppResult<Option<Location>> {
    let conn = open(data)?;
    match conn.query_row("SELECT id, folder FROM books WHERE id = ?1", [id], |r| Ok(Location { id: r.get(0)?, folder: r.get(1)? })) {
        Ok(location) => Ok(Some(location)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// When each book's card was last written, as the index saw it: index id → time.
pub fn card_times(data: &Path) -> AppResult<HashMap<i64, i64>> {
    let conn = open(data)?;
    let mut stmt = conn.prepare("SELECT id, card_mtime FROM books")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?;
    let mut out = HashMap::new();
    for row in rows {
        let (id, time) = row?;
        out.insert(id, time);
    }
    Ok(out)
}

/// Book identity (the card's id) → index id.
pub fn ids_by_uuid(data: &Path) -> AppResult<HashMap<String, i64>> {
    let conn = open(data)?;
    let mut stmt = conn.prepare("SELECT uuid, id FROM books")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Forgets a book that left the library.
pub fn forget(data: &Path, id: i64) -> AppResult<()> {
    let conn = open(data)?;
    let card_id: Option<String> = conn.query_row("SELECT uuid FROM books WHERE id = ?1", [id], |r| r.get(0)).ok();
    conn.execute("DELETE FROM books WHERE id = ?1", [id])?;
    conn.execute("DELETE FROM files WHERE book = ?1", [id])?;
    find::forget(&conn, id)?;
    if let Some(card_id) = card_id {
        let _ = fs::remove_file(thumb_path(data, &card_id));
    }
    Ok(())
}

/// Updates one book's row after its card (or folder, or cover) was changed here.
pub fn refresh(library: &Path, data: &Path, id: i64, folder: &str) -> AppResult<Book> {
    let dir = library.join(folder);
    let card = Card::read(&dir)?;
    let (card_mtime, card_size) = stat(&dir.join(CARD_FILE)).ok_or_else(|| AppError::new("badCard", dir.display()))?;
    let cover_mtime = stat(&dir.join(COVER_FILE)).map(|(m, _)| m);
    let book = view(id, folder, &card, cover_mtime.is_some());
    let json = serde_json::to_string(&book).map_err(|e| AppError::new("internal", e))?;
    let conn = open(data)?;
    // (one write to the disk for the book's row, its files and what the search keeps of it)
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE books SET folder = ?2, card_mtime = ?3, card_size = ?4, cover_mtime = ?5, view = ?6, about = ?7 WHERE id = ?1",
        params![id, folder, card_mtime, card_size as i64, cover_mtime, json, about(&card)],
    )?;
    write_files(&tx, id, &card)?;
    find::write(&tx, id, &card, &book)?;
    tx.commit()?;
    let thumb = thumb_path(data, &card.id);
    match cover_mtime {
        Some(mtime) if !thumb_is_current(data, &card.id, mtime) => {
            fs::create_dir_all(library::thumbs_dir(data))?;
            let _ = library::make_thumb(&dir.join(COVER_FILE), &thumb, true);
        }
        None => {
            let _ = fs::remove_file(thumb);
        }
        _ => {}
    }
    Ok(book)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folder::card::{CalibreOrigin, Origin, CARD_FORMAT};
    use crate::folder::ensure_marker;

    fn book(library: &Path, folder: &str, id: &str, title: &str, calibre: Option<i64>) {
        let dir = library.join(folder);
        fs::create_dir_all(&dir).unwrap();
        Card {
            format: CARD_FORMAT,
            id: id.into(),
            title: title.into(),
            authors: vec!["Ursula K. Le Guin".into()],
            origin: calibre.map(|id| Origin { calibre: Some(CalibreOrigin { id, library: None }) }),
            ..Default::default()
        }
        .write(&dir)
        .unwrap();
    }

    #[test]
    fn follows_the_folder() {
        let tmp = std::env::temp_dir().join(format!("armarius-index-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data) = (tmp.join("library"), tmp.join("data"));
        assert_eq!(scan(&library, &data, |_, _| {}).unwrap_err().code, "notALibrary");
        ensure_marker(&library, 0).unwrap();
        book(&library, "Ursula K. Le Guin/The Dispossessed", "a", "The Dispossessed", Some(40));
        book(&library, "Ursula K. Le Guin/Rocannon", "b", "Rocannon's World", None);
        fs::create_dir_all(library.join("Ursula K. Le Guin/Notes")).unwrap();

        let first = scan(&library, &data, |_, _| {}).unwrap();
        assert_eq!((first.books, first.added, first.updated, first.removed), (2, 2, 0, 0));
        let books = load(&data).unwrap();
        // a book from calibre keeps its number; another gets the next free one
        assert_eq!(books.iter().map(|b| (b.id, b.title.as_str())).collect::<Vec<_>>(), vec![(40, "The Dispossessed"), (41, "Rocannon's World")]);
        assert_eq!(books[0].sort, "Dispossessed, The");
        assert_eq!(books[0].author_sort, "Guin, Ursula K. Le");
        assert_eq!(by_calibre_id(&data, 40).unwrap().unwrap().folder, "Ursula K. Le Guin/The Dispossessed");
        assert_eq!(by_calibre_id(&data, 41).unwrap(), None);

        // nothing changed: no card is read again
        let again = scan(&library, &data, |_, _| {}).unwrap();
        assert_eq!((again.books, again.added, again.updated, again.removed), (2, 0, 0, 0));

        // another device renamed a folder, removed a book, added one, and left a copy and a broken card
        fs::rename(library.join("Ursula K. Le Guin/The Dispossessed"), library.join("Ursula K. Le Guin/Les Dépossédés")).unwrap();
        fs::remove_dir_all(library.join("Ursula K. Le Guin/Rocannon")).unwrap();
        book(&library, "Ursula K. Le Guin/Planet of Exile", "c", "Planet of Exile", None);
        book(&library, "Ursula K. Le Guin/Planet of Exile (copy)", "c", "Planet of Exile", None);
        fs::create_dir_all(library.join("Ursula K. Le Guin/Broken")).unwrap();
        fs::write(library.join("Ursula K. Le Guin/Broken/book.json"), b"{ not json").unwrap();
        let third = scan(&library, &data, |_, _| {}).unwrap();
        assert_eq!((third.books, third.added, third.updated, third.removed), (2, 1, 1, 1));
        assert_eq!(third.unreadable, vec!["Ursula K. Le Guin/Broken"]);
        assert_eq!(third.duplicates, vec!["Ursula K. Le Guin/Planet of Exile (copy)"]);
        let books = load(&data).unwrap();
        // the renamed book is the same book, under the same number
        assert_eq!((books[0].id, books[0].path.as_str()), (40, "Ursula K. Le Guin/Les Dépossédés"));
        assert_eq!(books[1].title, "Planet of Exile");

        // the index can be thrown away
        fs::remove_file(index_path(&data)).unwrap();
        let rebuilt = scan(&library, &data, |_, _| {}).unwrap();
        assert_eq!((rebuilt.books, rebuilt.added), (2, 2));
        assert_eq!(load(&data).unwrap()[0].id, 40);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn an_update_keeps_each_books_number_and_thumbnails_are_named_by_card() {
        let tmp = std::env::temp_dir().join(format!("armarius-index-identity-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data) = (tmp.join("library"), tmp.join("data"));
        ensure_marker(&library, 0).unwrap();
        book(&library, "Ursula K. Le Guin/The Dispossessed", "a", "The Dispossessed", Some(40));
        book(&library, "Ursula K. Le Guin/Rocannon", "b", "Rocannon's World", None);
        image::RgbImage::new(40, 60).save(library.join("Ursula K. Le Guin/Rocannon").join(COVER_FILE)).unwrap();
        assert_eq!(scan(&library, &data, |_, _| {}).unwrap().thumbs_made, 1);
        let numbers = || {
            let mut books: Vec<(i64, String, Option<String>)> = load(&data).unwrap().into_iter().map(|b| (b.id, b.uuid.unwrap_or_default(), b.thumb)).collect();
            books.sort();
            books
        };
        // the thumbnail's file is named after the card, and the book says which file it is
        let thumbs = library::thumbs_dir(&data);
        assert_eq!(numbers(), vec![(40, "a".to_string(), None), (41, "b".to_string(), Some(thumb_name("b")))]);
        assert!(thumbs.join(thumb_name("b")).is_file());
        assert_ne!(thumb_name("b"), thumb_name("a"));

        // as an earlier Armarius left things: an index of its version, thumbnails named by number
        Connection::open(index_path(&data)).unwrap().execute("UPDATE meta SET value = '4' WHERE key = 'version'", []).unwrap();
        fs::write(thumbs.join("41.jpg"), b"whose cover?").unwrap();
        fs::write(thumbs.join("spare-41-1.jpg"), b"a spare cover").unwrap();
        // … and a book added since, which a new index would count first
        book(&library, "Aaron First/Prelude", "c", "Prelude", None);
        let after = scan(&library, &data, |_, _| {}).unwrap();
        assert_eq!((after.books, after.added, after.removed), (3, 1, 0));
        // every book kept its number, the new one took the next
        assert_eq!(numbers(), vec![(40, "a".to_string(), None), (41, "b".to_string(), Some(thumb_name("b"))), (42, "c".to_string(), None)]);
        assert_eq!(by_card_id(&data, "b").unwrap().unwrap().id, 41);
        assert_eq!(card_id_of(&data, 41).unwrap().as_deref(), Some("b"));
        // the files named by number are gone (nothing says whose cover they show), nothing else
        assert!(!thumbs.join("41.jpg").exists());
        assert!(thumbs.join("spare-41-1.jpg").is_file() && thumbs.join(thumb_name("b")).is_file());

        // a book that leaves takes its thumbnail with it
        fs::remove_dir_all(library.join("Ursula K. Le Guin/Rocannon")).unwrap();
        scan(&library, &data, |_, _| {}).unwrap();
        assert!(!thumbs.join(thumb_name("b")).exists());
        let _ = fs::remove_dir_all(&tmp);
    }
}
