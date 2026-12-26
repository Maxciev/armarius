//! Writing into a Kobo's own database (`.kobo/KoboReader.sqlite`), the way calibre's driver does.
//!
//! A Kobo that finds a book's file changed treats the book as a new one: what was read, the place
//! reached in it, its bookmarks and its collections are lost. Two things avoid that, and both go
//! through the reader's database:
//!
//! - a book's details (title, authors, series, summary) are written into the database, so that
//!   the file does not have to be replaced for them;
//! - when the file does have to be replaced (a new cover), the size the database remembers for it
//!   is set to the new file's size: the reader then keeps the book it knew.
//!
//! The database is copied aside before anything is written, everything is written in one go (all
//! or nothing), and the database is checked once written. Only columns the reader's database
//! really has are touched.

use crate::durable;
use crate::error::{AppError, AppResult};
use crate::folder::card;
use rusqlite::{Connection, OpenFlags, params};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How the database names a file put on the reader: this, then its path.
pub const PREFIX: &str = "file:///mnt/onboard/";
/// Copies of the database kept before writing, per reader.
const BACKUPS_KEPT: usize = 5;

pub fn database(root: &Path) -> PathBuf {
    root.join(".kobo").join("KoboReader.sqlite")
}

/// What the library says about a book, for the reader's database.
#[derive(Clone, Debug, Default)]
pub struct Details {
    pub title: String,
    pub authors: Vec<String>,
    /// The summary, as HTML; an absent one leaves the reader's as it is.
    pub description: Option<String>,
    /// Series and number; an absent one leaves the reader's as it is. A series without a number
    /// takes away the number the reader had.
    pub series: Option<(String, Option<f64>)>,
}

/// One book of the reader to bring in line with the library.
#[derive(Clone, Debug, Default)]
pub struct Change {
    /// The file's path on the reader, with `/`.
    pub path: String,
    /// The file was replaced: its size now.
    pub replaced: Option<u64>,
    pub details: Option<Details>,
    /// The library says the book was read (when): told to a reader that says it was not begun.
    pub read: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Written {
    /// Books whose details were written.
    pub details: usize,
    /// Replaced files the reader will keep as the books it knew.
    pub kept: usize,
    /// Books marked as read on the reader.
    pub read: usize,
    /// Changes left aside: the reader's database does not know the file (the reader has not
    /// taken the book in yet, and will read the file itself).
    pub unknown: usize,
}

/// "2", "2.5": a series number as the reader writes it.
fn number(n: f64) -> String {
    if (n - n.round()).abs() < 0.0005 { format!("{}", n.round() as i64) } else { format!("{n}") }
}

/// The reader's database opened to be read and written, never made where there is none.
fn open(path: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    conn.busy_timeout(Duration::from_secs(10))?;
    Ok(conn)
}

/// Asks SQLite whether a database is whole (`PRAGMA quick_check`: every page can be read, every
/// table and row is well formed). The longer `integrity_check` also compares each index with its
/// table, which on a reader's USB link takes seconds, for what writing a few rows cannot break.
fn check(path: &Path) -> AppResult<()> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let damaged = |what: String| AppError::new("readerWrite", format!("{name} is damaged: {what}"));
    let failed = |e: rusqlite::Error| match e.sqlite_error_code() {
        // (a page so damaged that the check itself stops on it)
        Some(rusqlite::ErrorCode::DatabaseCorrupt | rusqlite::ErrorCode::NotADatabase) => damaged(e.to_string()),
        _ => AppError::new("readerWrite", format!("{name} could not be checked: {e}")),
    };
    let conn = open(path).map_err(failed)?;
    let answer: Vec<String> = conn.prepare("PRAGMA quick_check").map_err(failed)?.query_map([], |r| r.get(0)).map_err(failed)?.collect::<Result<_, _>>().map_err(failed)?;
    if answer != ["ok"] {
        return Err(damaged(answer.join("; ")));
    }
    Ok(())
}

/// Copies the reader's database into Armarius's data folder before it is written to.
///
/// SQLite makes the copy (`VACUUM INTO`) rather than the file being copied: a reader whose
/// database is in WAL mode keeps its latest changes in `KoboReader.sqlite-wal` beside it, and a
/// copy of the database's file alone would leave them out. The copy is one file that holds
/// everything the reader had, with nothing to keep beside it nor to remember when it is put back.
/// It is forced onto the disk before it takes its name, and checked.
pub fn backup(root: &Path, data: &Path, key: &str, now: i64) -> AppResult<PathBuf> {
    let safe: String = key.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
    let dir = data.join("reader-backups").join(safe);
    fs::create_dir_all(&dir)?;
    let stamp = card::iso(now).replace([':', '-'], "");
    let target = dir.join(format!("KoboReader-{stamp}.sqlite"));
    let part = dir.join(format!("KoboReader-{stamp}.sqlite.part"));
    let failed = |e: &dyn std::fmt::Display| AppError::new("readerWrite", format!("{}: {e}", target.display()));
    let made = (|| -> AppResult<()> {
        // (VACUUM INTO makes a new file, and only that)
        let _ = fs::remove_file(&part);
        let into = part.to_str().ok_or_else(|| failed(&"the data folder's path cannot be given to SQLite"))?;
        open(&database(root)).and_then(|conn| conn.execute("VACUUM INTO ?1", [into])).map_err(|e| failed(&e))?;
        durable::sync(&fs::OpenOptions::new().write(true).open(&part)?).map_err(|e| failed(&e))?;
        check(&part)?;
        durable::rename(&part, &target).map_err(|e| failed(&e))
    })();
    if made.is_err() {
        let _ = fs::remove_file(&part);
    }
    made?;
    // the oldest copies go
    let mut kept: Vec<PathBuf> = fs::read_dir(&dir)?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "sqlite")).collect();
    kept.sort();
    for old in kept.iter().rev().skip(BACKUPS_KEPT) {
        let _ = fs::remove_file(old);
    }
    Ok(target)
}

/// Writes the changes into the reader's database, all or nothing. Returns what was written and
/// the names (`ImageId`) under which the reader keeps the covers of the replaced books.
pub fn write(root: &Path, changes: &[Change]) -> AppResult<(Written, Vec<String>)> {
    let failed = |e: rusqlite::Error| AppError::new("readerWrite", format!("KoboReader.sqlite: {e}"));
    let mut conn = open(&database(root)).map_err(failed)?;
    // (each commit waits for the reader's disk, whatever the database's own setting)
    conn.pragma_update(None, "synchronous", "FULL").map_err(failed)?;
    let columns: HashSet<String> = conn.prepare("PRAGMA table_info(content)").map_err(failed)?.query_map([], |r| r.get::<_, String>(1)).map_err(failed)?.flatten().collect();
    let has = |name: &str| columns.contains(name);
    for needed in ["ContentID", "ContentType", "Title", "Attribution", "ReadStatus", "___FileSize"] {
        if !has(needed) {
            return Err(AppError::new("readerWrite", format!("KoboReader.sqlite: no {needed} column")));
        }
    }
    let mut written = Written::default();
    let mut covers = Vec::new();
    let tx = conn.transaction().map_err(failed)?;
    for change in changes {
        // the reader's own spelling of the file's name is the one to use (a list kept by another
        // program may differ from it by a capital letter)
        let image = if has("ImageId") { "ImageId" } else { "NULL" };
        let known: Option<(String, Option<String>)> = tx
            .query_row(&format!("SELECT ContentID, {image} FROM content WHERE ContentType = 6 AND ContentID = ?1 COLLATE NOCASE LIMIT 1"), [format!("{PREFIX}{}", change.path)], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .ok();
        let Some((id, image)) = known else {
            written.unknown += 1;
            continue;
        };
        if let Some(size) = change.replaced {
            // the reader compares this size with the file's: the same, and the book is the one it knew
            tx.execute("UPDATE content SET ___FileSize = ?1 WHERE ContentType = 6 AND ContentID = ?2", params![size as i64, id]).map_err(failed)?;
            written.kept += 1;
            // (the name calibre works out when the database gives none)
            covers.push(image.filter(|i| !i.is_empty()).unwrap_or_else(|| id.replace(['/', ' ', ':', '.'], "_")));
        }
        if let Some(details) = &change.details {
            let mut set: Vec<&str> = vec!["Title = ?", "Attribution = ?"];
            let mut values: Vec<rusqlite::types::Value> = vec![details.title.clone().into(), details.authors.join(" & ").into()];
            if let Some(description) = details.description.as_ref().filter(|d| !d.trim().is_empty() && has("Description")) {
                set.push("Description = ?");
                values.push(description.clone().into());
            }
            if let Some((series, index)) = details.series.as_ref().filter(|_| has("Series") && has("SeriesNumber")) {
                set.extend(["Series = ?", "SeriesNumber = ?"]);
                values.extend([series.clone().into(), index.map(number).into()]);
                if has("SeriesID") && has("SeriesNumberFloat") {
                    set.extend(["SeriesID = ?", "SeriesNumberFloat = ?"]);
                    values.extend([series.clone().into(), (*index).into()]);
                }
            }
            values.push(id.clone().into());
            tx.execute(&format!("UPDATE content SET {} WHERE ContentType = 6 AND ContentID = ?", set.join(", ")), rusqlite::params_from_iter(values)).map_err(failed)?;
            written.details += 1;
        }
        if let Some(date) = &change.read {
            let mut set = vec!["ReadStatus = 2"];
            if has("FirstTimeReading") {
                set.push("FirstTimeReading = 'false'");
            }
            if has("___PercentRead") {
                set.push("___PercentRead = 100");
            }
            if has("DateLastRead") {
                set.push("DateLastRead = COALESCE(NULLIF(DateLastRead, ''), ?1)");
            }
            // only a book the reader says was not begun: one being read again keeps its place
            let sql = format!("UPDATE content SET {} WHERE ContentType = 6 AND ContentID = ?2 AND (ReadStatus IS NULL OR ReadStatus = 0)", set.join(", "));
            let n = if has("DateLastRead") { tx.execute(&sql, params![date, id]) } else { tx.execute(&sql.replace("?2", "?1"), params![id]) }.map_err(failed)?;
            written.read += n;
        }
    }
    tx.commit().map_err(failed)?;
    drop(conn);
    // what was written is read again, the whole database with it, before the reader is let go
    check(&database(root)).map_err(|e| AppError::new("readerWrite", format!("{} after writing; the copy made just before is in Armarius's data folder, under reader-backups", e.detail)))?;
    Ok((written, covers))
}

/// Removes the small pictures the reader keeps of these books' covers: it makes them again from
/// the books' files, as it does for a book it has just received.
pub fn forget_covers(root: &Path, images: &[String]) -> usize {
    if images.is_empty() {
        return 0;
    }
    let wanted: HashSet<&str> = images.iter().map(String::as_str).collect();
    fn walk(dir: &Path, depth: usize, wanted: &HashSet<&str>, removed: &mut usize) {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                if depth < 3 {
                    walk(&path, depth + 1, wanted, removed);
                }
            } else if let Some(name) = path.file_name().and_then(|n| n.to_str())
                && name.ends_with(".parsed")
                && let Some((image, _)) = name.rsplit_once(" - ")
                && wanted.contains(image)
                && fs::remove_file(&path).is_ok()
            {
                *removed += 1;
            }
        }
    }
    let mut removed = 0;
    for folder in [root.join(".kobo-images"), root.join(".kobo").join("images")] {
        walk(&folder, 0, &wanted, &mut removed);
    }
    removed
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A reader's database with the columns a recent Kobo has (those Armarius reads or writes).
    pub fn kobo_database(root: &Path, rows: &[(&str, &str, &str, i64, i64)]) {
        fs::create_dir_all(root.join(".kobo")).unwrap();
        let conn = Connection::open(database(root)).unwrap();
        conn.execute_batch(
            "CREATE TABLE content (ContentID TEXT, ContentType INTEGER, Title TEXT, Attribution TEXT, Description TEXT, ReadStatus INTEGER, ___PercentRead INTEGER, DateLastRead TEXT, FirstTimeReading TEXT, Series TEXT, SeriesNumber TEXT, SeriesID TEXT, SeriesNumberFloat REAL, ___FileSize INTEGER, ImageId TEXT, BookID TEXT);",
        )
        .unwrap();
        for (path, title, author, status, size) in rows {
            let id = format!("{PREFIX}{path}");
            conn.execute(
                "INSERT INTO content (ContentID, ContentType, Title, Attribution, ReadStatus, ___PercentRead, FirstTimeReading, ___FileSize, ImageId) VALUES (?1, 6, ?2, ?3, ?4, ?5, 'true', ?6, ?7)",
                params![id, title, author, status, if *status == 2 { 100 } else { 0 }, size, id.replace(['/', ' ', ':', '.'], "_")],
            )
            .unwrap();
            // a chapter of the book: never to be touched
            conn.execute("INSERT INTO content (ContentID, ContentType, Title, BookID, ReadStatus, ___FileSize) VALUES (?1, 9, 'Chapter 1', ?2, 0, 0)", params![format!("{id}#chapter1"), id]).unwrap();
        }
    }

    #[test]
    fn writes_details_keeps_replaced_books_and_marks_read() {
        let tmp = std::env::temp_dir().join(format!("armarius-kobo-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (root, data) = (tmp.join("KOBOeReader"), tmp.join("data"));
        kobo_database(
            &root,
            &[
                ("A/Mort [4] - T. Pratchett.kepub.epub", "Mort [4]", "T. Pratchett", 0, 1000),
                ("A/Sourcery.epub", "Sourcery", "Terry Pratchett", 1, 2000),
                ("A/Eric.epub", "Eric", "Terry Pratchett", 2, 3000),
            ],
        );
        let image = format!("{PREFIX}A/Mort [4] - T. Pratchett.kepub.epub").replace(['/', ' ', ':', '.'], "_");
        fs::create_dir_all(root.join(".kobo-images/12/34")).unwrap();
        fs::write(root.join(".kobo-images/12/34").join(format!("{image} - N3_FULL.parsed")), b"old cover").unwrap();
        fs::write(root.join(".kobo-images/12/34").join("another_book - N3_FULL.parsed"), b"kept").unwrap();

        let copy = backup(&root, &data, "1234ABCD-KOBOeReader", 1_795_429_800).unwrap();
        let rows = |path: &Path| -> Vec<(String, i64, String)> {
            let conn = Connection::open(path).unwrap();
            let mut stmt = conn.prepare("SELECT ContentID, ContentType, Title FROM content ORDER BY ContentID").unwrap();
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap().collect::<Result<_, _>>().unwrap()
        };
        assert_eq!(rows(&copy), rows(&database(&root)));
        assert!(copy.ends_with("reader-backups/1234ABCD-KOBOeReader/KoboReader-20261123T103000Z.sqlite"), "{}", copy.display());

        let details = |title: &str, series: Option<(&str, Option<f64>)>| Details {
            title: title.into(),
            authors: vec!["Terry Pratchett".into(), "Josh Kirby".into()],
            description: Some("<p>Death takes an apprentice.</p>".into()),
            series: series.map(|(s, n)| (s.to_string(), n)),
        };
        let changes = [
            // a new cover: the file was replaced, the details changed, and the library says it was read
            Change {
                path: "A/Mort [4] - T. Pratchett.kepub.epub".into(),
                replaced: Some(1234),
                details: Some(details("Mort", Some(("Discworld", Some(4.0))))),
                read: Some("2026-11-11T21:28:11Z".into()),
            },
            // being read on the reader: never marked read over that
            Change { path: "a/sourcery.EPUB".into(), replaced: None, details: Some(details("Sourcery", Some(("Discworld", Some(5.5))))), read: Some("2026-01-01T00:00:00Z".into()) },
            // a file the reader has not taken in yet
            Change { path: "A/Unknown.epub".into(), replaced: Some(5), details: Some(details("Unknown", None)), read: None },
        ];
        let (written, covers) = write(&root, &changes).unwrap();
        assert_eq!(written, Written { details: 2, kept: 1, read: 1, unknown: 1 });
        assert_eq!(covers, vec![image.clone()]);

        let conn = Connection::open(database(&root)).unwrap();
        let row = |path: &str| {
            conn.query_row(
                "SELECT Title, Attribution, Description, Series, SeriesNumber, SeriesID, SeriesNumberFloat, ReadStatus, ___PercentRead, DateLastRead, FirstTimeReading, ___FileSize FROM content WHERE ContentType = 6 AND ContentID = ?1",
                [format!("{PREFIX}{path}")],
                |r| {
                    Ok((
                        (r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?),
                        (r.get::<_, Option<String>>(3)?, r.get::<_, Option<String>>(4)?, r.get::<_, Option<String>>(5)?, r.get::<_, Option<f64>>(6)?),
                        (r.get::<_, i64>(7)?, r.get::<_, i64>(8)?, r.get::<_, Option<String>>(9)?, r.get::<_, String>(10)?, r.get::<_, i64>(11)?),
                    ))
                },
            )
            .unwrap()
        };
        let (what, series, state) = row("A/Mort [4] - T. Pratchett.kepub.epub");
        assert_eq!(what, ("Mort".to_string(), "Terry Pratchett & Josh Kirby".to_string(), Some("<p>Death takes an apprentice.</p>".to_string())));
        assert_eq!(series, (Some("Discworld".to_string()), Some("4".to_string()), Some("Discworld".to_string()), Some(4.0)));
        assert_eq!(state, (2, 100, Some("2026-11-11T21:28:11Z".to_string()), "false".to_string(), 1234));
        let (_, series, state) = row("A/Sourcery.epub");
        assert_eq!(series.1.as_deref(), Some("5.5"));
        // still being read, its size untouched
        assert_eq!((state.0, state.3.as_str(), state.4), (1, "true", 2000));
        // a book nothing was asked for, and the chapters, are as they were
        assert_eq!(row("A/Eric.epub").2, (2, 100, None, "true".to_string(), 3000));
        assert_eq!(conn.query_row("SELECT COUNT(*) FROM content WHERE ContentType = 9 AND Title = 'Chapter 1' AND ReadStatus = 0", [], |r| r.get::<_, i64>(0)).unwrap(), 3);
        drop(conn);
        // a book the library has in its series without a number: the number the reader had goes
        let mort = "A/Mort [4] - T. Pratchett.kepub.epub";
        write(&root, &[Change { path: mort.into(), replaced: None, details: Some(details("Mort", Some(("Discworld", None)))), read: None }]).unwrap();
        let conn = Connection::open(database(&root)).unwrap();
        let said: (Option<String>, Option<String>, Option<f64>) = conn
            .query_row("SELECT Series, SeriesNumber, SeriesNumberFloat FROM content WHERE ContentType = 6 AND ContentID = ?1", [format!("{PREFIX}{mort}")], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap();
        assert_eq!(said, (Some("Discworld".to_string()), None, None));
        drop(conn);

        // the reader makes the replaced book's cover again; the others keep theirs
        assert_eq!(forget_covers(&root, &covers), 1);
        assert!(!root.join(".kobo-images/12/34").join(format!("{image} - N3_FULL.parsed")).exists());
        assert!(root.join(".kobo-images/12/34/another_book - N3_FULL.parsed").is_file());

        // an older reader without series columns: what it has is written, the rest is left out
        let old = tmp.join("old");
        fs::create_dir_all(old.join(".kobo")).unwrap();
        let conn = Connection::open(database(&old)).unwrap();
        conn.execute_batch(&format!("CREATE TABLE content (ContentID TEXT, ContentType INTEGER, Title TEXT, Attribution TEXT, ReadStatus INTEGER, ___FileSize INTEGER); INSERT INTO content VALUES ('{PREFIX}B.epub', 6, 'B [1]', 'X', 0, 10);")).unwrap();
        drop(conn);
        let (written, covers) =
            write(&old, &[Change { path: "B.epub".into(), replaced: Some(11), details: Some(details("B", Some(("S", Some(1.0))))), read: Some("2026-01-01T00:00:00Z".into()) }]).unwrap();
        assert_eq!((written, covers.len()), (Written { details: 1, kept: 1, read: 1, unknown: 0 }, 1));
        let _ = fs::remove_dir_all(&tmp);
    }

    fn title_in(path: &Path) -> String {
        Connection::open(path).unwrap().query_row("SELECT Title FROM content WHERE ContentType = 6", [], |r| r.get(0)).unwrap()
    }

    #[test]
    fn the_backup_holds_what_the_wal_file_holds() {
        let tmp = std::env::temp_dir().join(format!("armarius-kobo-wal-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (root, data) = (tmp.join("KOBOeReader"), tmp.join("data"));
        kobo_database(&root, &[("A/Mort.epub", "Mort", "Terry Pratchett", 0, 1000)]);
        // a reader that keeps its latest changes beside its database, as a Kobo in WAL mode does
        let reader = Connection::open(database(&root)).unwrap();
        assert_eq!(reader.query_row("PRAGMA journal_mode = WAL", [], |r| r.get::<_, String>(0)).unwrap(), "wal");
        reader.pragma_update(None, "wal_autocheckpoint", 0).unwrap();
        reader.execute("UPDATE content SET Title = 'Mort, read on the reader' WHERE ContentType = 6", []).unwrap();
        let wal = root.join(".kobo").join("KoboReader.sqlite-wal");
        assert!(fs::metadata(&wal).unwrap().len() > 0);
        // the file alone does not have it: what a plain copy kept
        fs::create_dir_all(&tmp).unwrap();
        fs::copy(database(&root), tmp.join("plain.sqlite")).unwrap();
        assert_eq!(title_in(&tmp.join("plain.sqlite")), "Mort");

        let copy = backup(&root, &data, "1234ABCD-KOBOeReader", 1_795_429_800).unwrap();
        drop(reader);
        // the copy alone has it, moved where nothing beside it can be needed
        let alone = tmp.join("alone.sqlite");
        fs::copy(&copy, &alone).unwrap();
        assert_eq!(title_in(&alone), "Mort, read on the reader");
        assert!(check(&copy).is_ok());
        // nothing is left half made
        assert_eq!(fs::read_dir(copy.parent().unwrap()).unwrap().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "part")).count(), 0);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn the_database_is_checked_once_written() {
        let tmp = std::env::temp_dir().join(format!("armarius-kobo-check-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let root = tmp.join("KOBOeReader");
        kobo_database(&root, &[("A/Mort.epub", "Mort [4]", "Terry Pratchett", 0, 1000)]);
        // a table of the reader's that Armarius never touches, damaged where its last rows are
        let conn = Connection::open(database(&root)).unwrap();
        conn.execute_batch("CREATE TABLE Bookmark (BookmarkID TEXT, Text TEXT);").unwrap();
        for n in 0..2000 {
            conn.execute("INSERT INTO Bookmark VALUES (?1, ?2)", params![n.to_string(), "A passage marked on the reader. ".repeat(4)]).unwrap();
        }
        let page: usize = conn.query_row("PRAGMA page_size", [], |r| r.get::<_, i64>(0)).unwrap() as usize;
        drop(conn);
        let mut bytes = fs::read(database(&root)).unwrap();
        let last = bytes.len() - page;
        bytes[last] = 0xFF;
        fs::write(database(&root), &bytes).unwrap();

        // the change itself goes through; the check after it says what it found
        let change = Change {
            path: "A/Mort.epub".into(),
            replaced: None,
            details: Some(Details { title: "Mort".into(), authors: vec!["Terry Pratchett".into()], description: None, series: None }),
            read: None,
        };
        let error = write(&root, &[change]).unwrap_err();
        assert_eq!(error.code, "readerWrite");
        assert!(error.detail.starts_with("KoboReader.sqlite is damaged: "), "{}", error.detail);
        assert!(error.detail.ends_with("after writing; the copy made just before is in Armarius's data folder, under reader-backups"), "{}", error.detail);
        assert_eq!(title_in(&database(&root)), "Mort");
        // and a database damaged before is not copied as if it were sound
        assert!(backup(&root, &tmp.join("data"), "k", 1_795_429_800).is_err());
        let _ = fs::remove_dir_all(&tmp);
    }
}
