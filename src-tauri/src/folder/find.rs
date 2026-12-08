//! Finding books: what is typed is looked for in every field of every card (title, authors,
//! series and cycle, tags, publisher, identifiers, formats, summary) with SQLite's full-text
//! search, in this device's index. A word can be kept to one field (`tag:`, `author:`…), left out
//! (`-word`), or kept together with others (`"…"`); filters narrow the answer, and add up.
//!
//! The text is folded here before it is indexed and before it is looked for: lower case, no
//! accents, and each character of a script written without spaces (Chinese, Japanese, Korean,
//! Thai) taken as a word, so that part of a title is found in those too.
//!
//! A word that begins nothing in the library is taken for a slip of the keyboard: the nearest
//! words the library does hold are looked for in its place, and the answer says so.

use super::card::{self, Card};
use super::{index, order};
use crate::calibre::Book;
use crate::error::{AppError, AppResult};
use rayon::prelude::*;
use rusqlite::types::Value;
use rusqlite::{Connection, params, params_from_iter};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use std::path::Path;
use std::time::Instant;

/// Changes when what is kept for searching does: the tables are then made again, and every card
/// is read again at the next scan (the books keep their numbers).
pub(super) const SEARCH_VERSION: &str = "1";

/// How much a word found in each column weighs, in the order of the `search` table's columns.
const WEIGHTS: &str = "10.0, 6.0, 6.0, 3.0, 1.0, 1.0, 1.0, 0.5";

/// The tables searching stands on, made when the index is opened.
pub(super) fn prepare(conn: &Connection) -> AppResult<()> {
    let version: Option<String> = conn.query_row("SELECT value FROM meta WHERE key = 'search'", [], |r| r.get(0)).ok();
    if version.as_deref() != Some(SEARCH_VERSION) {
        conn.execute_batch(
            "DROP TABLE IF EXISTS search_terms;
             DROP TABLE IF EXISTS search;
             DROP TABLE IF EXISTS facts;
             DROP TABLE IF EXISTS labels;
             DROP TABLE IF EXISTS facet_counts;
             DROP TABLE IF EXISTS book_order;
             DROP TABLE IF EXISTS book_authors;
             DROP TABLE IF EXISTS series_rows;
             DROP TABLE IF EXISTS author_rows;
             DELETE FROM meta WHERE key IN ('counted', 'grouped', 'order_by');
             UPDATE books SET card_size = -1;",
        )?;
        conn.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('search', ?1)", [SEARCH_VERSION])?;
    }
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS facts (
             book INTEGER PRIMARY KEY,
             publisher TEXT,
             year INTEGER,
             added TEXT,
             rating INTEGER,
             read TEXT,
             organized INTEGER NOT NULL
         );",
    )?;
    conn.execute_batch(
        "-- what the lists are ordered and grouped on (see `ordered`), a table of its own: `facts`,
         -- which every search reads, stays as narrow as it was
         CREATE TABLE IF NOT EXISTS book_order (
             book INTEGER PRIMARY KEY,
             title_sort TEXT NOT NULL,
             title_key BLOB,
             author_sort TEXT NOT NULL,
             author_key BLOB,
             series TEXT,
             series_key BLOB,
             series_index REAL,
             cycle TEXT,
             cycle_key BLOB,
             cycle_index REAL,
             published TEXT,
             year INTEGER,
             added TEXT,
             rating INTEGER
         );
         CREATE TABLE IF NOT EXISTS book_authors (book INTEGER NOT NULL, name TEXT NOT NULL, alone INTEGER NOT NULL);",
    )?;
    conn.execute_batch(ORDER_INDEXES)?;
    conn.execute_batch(
        "         -- each book's authors (an author once per book; `alone`: the book has no other), found by book
         CREATE INDEX IF NOT EXISTS book_authors_book ON book_authors (book);
         -- the series and the authors, each a row kept as the books change (see `regroup`)
         CREATE TABLE IF NOT EXISTS series_rows (
             name TEXT PRIMARY KEY,
             key BLOB,
             books INTEGER NOT NULL,
             first_year INTEGER,
             last_year INTEGER,
             firsts TEXT NOT NULL
         ) WITHOUT ROWID;
         CREATE INDEX IF NOT EXISTS series_rows_key ON series_rows (key);
         CREATE TABLE IF NOT EXISTS author_rows (
             name TEXT PRIMARY KEY,
             sort TEXT NOT NULL,
             key BLOB,
             books INTEGER NOT NULL,
             series INTEGER NOT NULL,
             first_year INTEGER,
             last_year INTEGER,
             firsts TEXT NOT NULL
         ) WITHOUT ROWID;
         CREATE INDEX IF NOT EXISTS author_rows_key ON author_rows (key);
         -- what each e-reader held when last seen, as the library remembers it (see `readers`)
         CREATE TABLE IF NOT EXISTS reader_books (reader TEXT NOT NULL, uuid TEXT NOT NULL, PRIMARY KEY (reader, uuid)) WITHOUT ROWID;
         CREATE TABLE IF NOT EXISTS labels (book INTEGER NOT NULL, kind TEXT NOT NULL, value TEXT NOT NULL);
         CREATE INDEX IF NOT EXISTS labels_value ON labels (kind, value);
         CREATE INDEX IF NOT EXISTS labels_book ON labels (book);
         CREATE VIRTUAL TABLE IF NOT EXISTS search USING fts5(
             title, authors, series, tags, publisher, ids, formats, about,
             content = '', contentless_delete = 1, tokenize = \"unicode61 remove_diacritics 2\", prefix = '2 3'
         );
         CREATE VIRTUAL TABLE IF NOT EXISTS search_terms USING fts5vocab(search, 'row');
         -- what the filters' lists show, kept as the books change (see `facets`)
         CREATE TABLE IF NOT EXISTS facet_counts (kind TEXT NOT NULL, value TEXT NOT NULL, books INTEGER NOT NULL, PRIMARY KEY (kind, value)) WITHOUT ROWID;
         CREATE INDEX IF NOT EXISTS facts_year ON facts (year);",
    )?;
    // The counts came after the tables they count: an index that has the books and not yet the
    // counts has them made once, from the books.
    if conn.query_row("SELECT 1 FROM meta WHERE key = 'counted'", [], |_| Ok(())).is_err() {
        recount(conn)?;
        conn.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('counted', '1')", [])?;
    }
    // Keys made by another ICU4X than this one's: made again, for the language they were for.
    let (language, made_by) = order_made(conn);
    if made_by.as_deref() != Some(order::VERSION) {
        rekey(conn, &language)?;
    }
    // The rows of series and authors, likewise.
    if conn.query_row("SELECT 1 FROM meta WHERE key = 'grouped'", [], |_| Ok(())).is_err() {
        regroup_all(conn)?;
        conn.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('grouped', '1')", [])?;
    }
    Ok(())
}

// ---------------------------------------------------------------- Order

/// The indexes the lists are ordered and grouped on: one for each order (see `ordered`), a
/// series' books by its name, an author's books by their name. Each takes its books in an order
/// of its own, unlike the order they are written in: written book by book, at 100,000 books they
/// made a reading of the whole folder last 70 % longer. A reading that writes every book takes
/// them away first and makes them again at the end (`unindexed`, `indexed`).
const ORDER_INDEXES: &str = "
    CREATE INDEX IF NOT EXISTS order_added ON book_order (added, book);
    CREATE INDEX IF NOT EXISTS order_title ON book_order (title_key, author_key, book);
    CREATE INDEX IF NOT EXISTS order_author ON book_order (author_key, series_key, series_index, title_key, book);
    CREATE INDEX IF NOT EXISTS order_published ON book_order (published, title_key, book);
    CREATE INDEX IF NOT EXISTS order_series ON book_order (series_key, series_index, title_key, book);
    CREATE INDEX IF NOT EXISTS order_cycle ON book_order (cycle_key, cycle_index, series_index, title_key, book);
    CREATE INDEX IF NOT EXISTS order_rating ON book_order (rating, author_key, series_key, series_index, title_key, book);
    CREATE INDEX IF NOT EXISTS order_in_series ON book_order (series, series_index, title_key, book);
    CREATE INDEX IF NOT EXISTS book_authors_name ON book_authors (name);";

/// Takes away the indexes of `ORDER_INDEXES`, before every book is written (in the same write as
/// `indexed`, which makes them again).
pub(super) fn unindexed(conn: &Connection) -> AppResult<()> {
    for name in ORDER_INDEXES.split("CREATE INDEX IF NOT EXISTS ").skip(1).filter_map(|text| text.split_whitespace().next()) {
        conn.execute_batch(&format!("DROP INDEX IF EXISTS {name};"))?;
    }
    Ok(())
}

/// Makes the indexes of `ORDER_INDEXES` again (each in one pass over its table).
pub(super) fn indexed(conn: &Connection) -> AppResult<()> {
    conn.execute_batch(ORDER_INDEXES)?;
    Ok(())
}

/// The language the keys of order are made for, and by which ICU4X (`order::VERSION`; None when
/// none was ever made). Kept in `meta` as `order` and `order_by`.
fn order_made(conn: &Connection) -> (String, Option<String>) {
    let value = |key: &str| conn.prepare_cached("SELECT value FROM meta WHERE key = ?1").and_then(|mut stmt| stmt.query_row([key], |r| r.get::<_, String>(0))).ok();
    (value("order").unwrap_or_else(|| order::DEFAULT_LANGUAGE.to_string()), value("order_by"))
}

/// A maker of keys for the language the index orders in now.
fn keys(conn: &Connection) -> order::Keys {
    order::Keys::new(&order_made(conn).0)
}

/// Orders the index in this language (as the window names it: "fr", "zh-Hant", "pt-BR"): every
/// key of order is made again when it is not the language they were made for. True when they
/// were. One write: a list asked meanwhile is in the one order or the other, never half of each.
pub fn order_in(data: &Path, language: &str) -> AppResult<bool> {
    let mut conn = index::open(data)?;
    let (now, made_by) = order_made(&conn);
    if now == language && made_by.as_deref() == Some(order::VERSION) {
        return Ok(false);
    }
    let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    rekey(&tx, language)?;
    tx.commit()?;
    Ok(true)
}

/// Makes every key of order again, in this language: the books', the series' and the authors'.
fn rekey(conn: &Connection, language: &str) -> AppResult<()> {
    type Names = (i64, Option<String>, Option<String>, Option<String>, Option<String>);
    let books: Vec<Names> = conn
        .prepare("SELECT book, title_sort, author_sort, series, cycle FROM book_order")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?
        .collect::<Result<_, _>>()?;
    let keys = order::Keys::new(language);
    let key = |name: &Option<String>| name.as_deref().map(|n| keys.key(n));
    let made: Vec<_> = books.par_iter().map(|(book, title, author, series, cycle)| (*book, key(title), key(author), key(series), key(cycle))).collect();
    // (every row changes in every index of order: they are made again after, as by a reading)
    unindexed(conn)?;
    {
        let mut stmt = conn.prepare("UPDATE book_order SET title_key = ?2, author_key = ?3, series_key = ?4, cycle_key = ?5 WHERE book = ?1")?;
        for (book, title, author, series, cycle) in made {
            stmt.execute(params![book, title, author, series, cycle])?;
        }
    }
    indexed(conn)?;
    for (table, column) in [("series_rows", "name"), ("author_rows", "sort")] {
        let names: Vec<(String, String)> = conn.prepare(&format!("SELECT name, {column} FROM {table}"))?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        let mut stmt = conn.prepare(&format!("UPDATE {table} SET key = ?2 WHERE name = ?1"))?;
        for (name, sorted_by) in names {
            stmt.execute(params![name, keys.key(&sorted_by)])?;
        }
    }
    conn.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('order', ?1)", [language])?;
    conn.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('order_by', ?1)", [order::VERSION])?;
    Ok(())
}

/// One part of a list in order: the books it holds (a condition on `book_order o`) and their
/// order. The filters, on `facts f`, join it by its number (`f.book = o.book`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ordered {
    pub holds: &'static str,
    pub order: String,
}

/// The orders a list of books can be in, by name: those of the Library's wall (`added`, `title`,
/// `author`, `published`) and of the table's columns (and `series`, `cycle`, `rating`).
pub const ORDERS: [&str; 7] = ["added", "title", "author", "published", "series", "cycle", "rating"];

/// How the books are asked for in an order: one part, or two when some books have nothing to be
/// ordered by (no series, no date, no rating), which come after the others whichever the way.
/// Each part walks one index of `book_order` (the first column backwards when `descending`; what is
/// equal on it comes in its own order, sorted among themselves only). None for an order not
/// known. The order is the window's (`src/library.ts`, `src/table.ts`) but for what decides
/// between books equal on the first thing: see the journal, "Columns and a key of order".
pub fn ordered(name: &str, descending: bool) -> Option<Vec<Ordered>> {
    let way = if descending { " DESC" } else { "" };
    let part = |holds: &'static str, order: String| Ordered { holds, order };
    Some(match name {
        // (the newest first is the wall's own order: ties too, the last added first)
        "added" => vec![part("o.added IS NOT NULL", format!("o.added{way}, o.book{way}")), part("o.added IS NULL", format!("o.book{way}"))],
        "title" => vec![part("1", format!("o.title_key{way}, o.author_key, o.book"))],
        "author" => vec![part("1", format!("o.author_key{way}, o.series_key, o.series_index, o.title_key, o.book"))],
        "published" => vec![part("o.published IS NOT NULL", format!("o.published{way}, o.title_key, o.book")), part("o.published IS NULL", "o.title_key, o.book".into())],
        "series" => {
            vec![part("o.series_key IS NOT NULL", format!("o.series_key{way}, o.series_index, o.title_key, o.book")), part("o.series_key IS NULL", "o.series_index, o.title_key, o.book".into())]
        }
        "cycle" => vec![
            part("o.cycle_key IS NOT NULL", format!("o.cycle_key{way}, o.cycle_index, o.series_index, o.title_key, o.book")),
            part("o.cycle_key IS NULL", "o.cycle_index, o.series_index, o.title_key, o.book".into()),
        ],
        "rating" => vec![
            part("o.rating IS NOT NULL", format!("o.rating{way}, o.author_key, o.series_key, o.series_index, o.title_key, o.book")),
            part("o.rating IS NULL", "o.author_key, o.series_key, o.series_index, o.title_key, o.book".into()),
        ],
        _ => return None,
    })
}

/// Every book's number, in an order: what a list with no word nor filter shows.
pub fn in_order(data: &Path, name: &str, descending: bool) -> AppResult<Vec<i64>> {
    let conn = index::open(data)?;
    let parts = ordered(name, descending).ok_or_else(|| AppError::new("unknownOrder", name))?;
    let mut ids = Vec::new();
    for part in parts {
        let mut stmt = conn.prepare_cached(&format!("SELECT o.book FROM book_order o WHERE {} ORDER BY {}", part.holds, part.order))?;
        for id in stmt.query_map([], |r| r.get::<_, i64>(0))? {
            ids.push(id?);
        }
    }
    Ok(ids)
}

// ---------------------------------------------------------------- Series and authors

/// The series and the authors one book is in, as the index holds it now.
fn groups_of(conn: &Connection, id: i64) -> AppResult<(BTreeSet<String>, BTreeSet<String>)> {
    let series: BTreeSet<String> = conn.prepare_cached("SELECT series FROM book_order WHERE book = ?1 AND series IS NOT NULL")?.query_map([id], |r| r.get(0))?.collect::<Result<_, _>>()?;
    let authors: BTreeSet<String> = conn.prepare_cached("SELECT name FROM book_authors WHERE book = ?1")?.query_map([id], |r| r.get(0))?.collect::<Result<_, _>>()?;
    Ok((series, authors))
}

/// What the rows of some series hold, from their books (`{which}`: `series = ?1`, one series by
/// its name; or `1`, every series).
fn series_rows(which: &str) -> String {
    format!(
        "SELECT series, min(series_key), count(*), min(year), max(year),
             (SELECT json_group_array(book) FROM (SELECT o.book FROM book_order o WHERE o.series = f.series ORDER BY o.series_index, o.title_key, o.book LIMIT 3))
         FROM book_order f WHERE series IS NOT NULL AND {which} GROUP BY series"
    )
}

/// What the rows of some authors hold, but their keys (`{which}`: `a.name = ?1`, one author; or
/// `1`, every author). How an author is filed: as a book of theirs alone files them, the one with
/// the highest number (`buildAuthors` in `src/library.ts` keeps the last one it meets).
fn author_rows(which: &str) -> String {
    format!(
        "SELECT a.name, count(*), count(DISTINCT f.series), min(f.year), max(f.year),
             (SELECT s.author_sort FROM book_authors b JOIN book_order s ON s.book = b.book WHERE b.name = a.name AND b.alone AND s.author_sort <> '' ORDER BY b.book DESC LIMIT 1),
             (SELECT json_group_array(book) FROM (SELECT o.book FROM book_authors b JOIN book_order o ON o.book = b.book WHERE b.name = a.name
                 ORDER BY o.series IS NULL, o.series_key, o.series_index, coalesce(o.published, '9999'), o.title_key, o.book LIMIT 3))
         FROM book_authors a JOIN book_order f ON f.book = a.book WHERE {which} GROUP BY a.name"
    )
}

/// Makes again the rows of these series and authors from their books (`None`: every one), after
/// some books changed: a series or an author with no book left has no row.
fn regroup(conn: &Connection, series: Option<&BTreeSet<String>>, authors: Option<&BTreeSet<String>>) -> AppResult<()> {
    // (one statement for a name, another for all: a condition that can be either is not walked
    // through an index)
    let names = |set: Option<&BTreeSet<String>>| -> Vec<Option<String>> { set.map_or(vec![None], |set| set.iter().cloned().map(Some).collect()) };
    for name in names(series) {
        let (gone, which) = if name.is_some() { ("DELETE FROM series_rows WHERE name = ?1", "series = ?1") } else { ("DELETE FROM series_rows WHERE ?1 IS NULL", "?1 IS NULL") };
        conn.prepare_cached(gone)?.execute([&name])?;
        conn.prepare_cached(&format!("INSERT INTO series_rows (name, key, books, first_year, last_year, firsts) {}", series_rows(which)))?.execute([&name])?;
    }
    let keys = keys(conn);
    type Row = (String, i64, i64, Option<i64>, Option<i64>, Option<String>, String);
    for name in names(authors) {
        let (gone, which) = if name.is_some() { ("DELETE FROM author_rows WHERE name = ?1", "a.name = ?1") } else { ("DELETE FROM author_rows WHERE ?1 IS NULL", "?1 IS NULL") };
        conn.prepare_cached(gone)?.execute([&name])?;
        let rows: Vec<Row> =
            conn.prepare_cached(&author_rows(which))?.query_map([&name], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))?.collect::<Result<_, _>>()?;
        let made: Vec<(String, Vec<u8>)> = rows
            .par_iter()
            .map(|row| {
                let sort = row.5.clone().unwrap_or_else(|| order::last_name_first(&row.0));
                let key = keys.key(&sort);
                (sort, key)
            })
            .collect();
        let mut put = conn.prepare_cached("INSERT INTO author_rows (name, sort, key, books, series, first_year, last_year, firsts) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)")?;
        for ((name, books, series, first, last, _, firsts), (sort, key)) in rows.into_iter().zip(made) {
            put.execute(params![name, sort, key, books, series, first, last, firsts])?;
        }
    }
    Ok(())
}

/// The rows of every series and every author, made again from the books.
fn regroup_all(conn: &Connection) -> AppResult<()> {
    regroup(conn, None, None)
}

/// When the counts of the filters' lists follow a change of a book's (`write`, `forget`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Counts {
    /// With it, in the same write: one book changed, added or taken out.
    Now,
    /// Once, after many (a reading of the whole folder): `forget_orphans` makes them again.
    AtTheEnd,
}

/// Adds `delta` (1 or -1) to the counts of what the filters go by for one book, as `facts` and
/// `labels` hold it now: its tags, formats, languages and publisher, and the totals.
fn count(conn: &Connection, id: i64, delta: i64) -> AppResult<()> {
    conn.prepare_cached(
        "INSERT INTO facet_counts (kind, value, books)
         SELECT kind, value, ?2 FROM (
             SELECT kind, value FROM labels WHERE book = ?1
             UNION ALL SELECT 'publisher', publisher FROM facts WHERE book = ?1 AND publisher IS NOT NULL
             UNION ALL SELECT 'all', 'books' FROM facts WHERE book = ?1
             UNION ALL SELECT 'all', 'rated' FROM facts WHERE book = ?1 AND rating IS NOT NULL
             UNION ALL SELECT 'all', 'read' FROM facts WHERE book = ?1 AND read IS 'read'
             UNION ALL SELECT 'all', 'reading' FROM facts WHERE book = ?1 AND read IS 'reading'
             UNION ALL SELECT 'all', 'organized' FROM facts WHERE book = ?1 AND organized
         ) WHERE true
         ON CONFLICT (kind, value) DO UPDATE SET books = books + excluded.books",
    )?
    .execute(params![id, delta])?;
    Ok(())
}

/// Makes the counts of the filters' lists again from every book.
fn recount(conn: &Connection) -> AppResult<()> {
    conn.execute_batch(
        "DELETE FROM facet_counts;
         INSERT INTO facet_counts (kind, value, books) SELECT kind, value, count(*) FROM labels GROUP BY kind, value;
         INSERT INTO facet_counts (kind, value, books) SELECT 'publisher', publisher, count(*) FROM facts WHERE publisher IS NOT NULL GROUP BY publisher;
         INSERT INTO facet_counts (kind, value, books)
             SELECT 'all', 'books', count(*) FROM facts
             UNION ALL SELECT 'all', 'rated', count(*) FROM facts WHERE rating IS NOT NULL
             UNION ALL SELECT 'all', 'read', count(*) FROM facts WHERE read IS 'read'
             UNION ALL SELECT 'all', 'reading', count(*) FROM facts WHERE read IS 'reading'
             UNION ALL SELECT 'all', 'organized', count(*) FROM facts WHERE organized;",
    )?;
    Ok(())
}

/// Forgets every book (the index is being built again from nothing). The full-text table is
/// emptied by its own command: a `DELETE` would take its books out one by one.
pub(super) fn clear(conn: &Connection) -> AppResult<()> {
    conn.execute_batch(
        "INSERT INTO search (search) VALUES ('delete-all');
         DELETE FROM facts; DELETE FROM book_order; DELETE FROM labels; DELETE FROM facet_counts;
         DELETE FROM book_authors; DELETE FROM series_rows; DELETE FROM author_rows;",
    )?;
    Ok(())
}

/// True while cards are still to be read before the search knows every book (an index made by an
/// earlier version, until the folder is scanned). Asked at each search: the rows marked are found
/// through an index that holds them alone (`books_search_stale`, made by `index::open`), so the
/// answer costs the same for ten books or a hundred thousand.
pub(super) fn stale(conn: &Connection) -> bool {
    conn.query_row("SELECT EXISTS (SELECT 1 FROM books WHERE card_size < 0)", [], |r| r.get::<_, bool>(0)).unwrap_or(false)
}

/// Forgets what is kept of one book: with `Counts::Now`, the counts of the filters' lists and the
/// rows of its series and authors follow.
pub(super) fn forget(conn: &Connection, id: i64, counts: Counts) -> AppResult<()> {
    let was = if counts == Counts::Now { Some(groups_of(conn, id)?) } else { None };
    remove(conn, id, counts)?;
    if let Some((series, authors)) = was {
        regroup(conn, Some(&series), Some(&authors))?;
    }
    Ok(())
}

/// Takes out what is kept of one book, the counts with it when `Counts::Now`.
fn remove(conn: &Connection, id: i64, counts: Counts) -> AppResult<()> {
    if counts == Counts::Now {
        count(conn, id, -1)?;
    }
    conn.prepare_cached("DELETE FROM search WHERE rowid = ?1")?.execute([id])?;
    conn.prepare_cached("DELETE FROM facts WHERE book = ?1")?.execute([id])?;
    conn.prepare_cached("DELETE FROM book_order WHERE book = ?1")?.execute([id])?;
    conn.prepare_cached("DELETE FROM labels WHERE book = ?1")?.execute([id])?;
    conn.prepare_cached("DELETE FROM book_authors WHERE book = ?1")?.execute([id])?;
    Ok(())
}

/// Forgets what is kept for books the index no longer has. After a reading that wrote its books
/// `Counts::AtTheEnd`, or when such leftovers were found, the counts of the filters' lists and the
/// rows of series and authors are made again from every book; after one that wrote them
/// `Counts::Now`, they are right already.
pub(super) fn forget_orphans(conn: &Connection, counts: Counts) -> AppResult<()> {
    let mut left = 0;
    for table in [
        "DELETE FROM search WHERE rowid NOT IN (SELECT id FROM books)",
        "DELETE FROM facts WHERE book NOT IN (SELECT id FROM books)",
        "DELETE FROM book_order WHERE book NOT IN (SELECT id FROM books)",
        "DELETE FROM labels WHERE book NOT IN (SELECT id FROM books)",
        "DELETE FROM book_authors WHERE book NOT IN (SELECT id FROM books)",
    ] {
        left += conn.execute(table, [])?;
    }
    if counts == Counts::AtTheEnd || left > 0 {
        recount(conn)?;
        regroup_all(conn)?;
    }
    Ok(())
}

/// A name, None when there is none: the window shows an empty one as none.
fn named(text: Option<&str>) -> Option<&str> {
    text.filter(|t| !t.is_empty())
}

/// Keeps what the search needs of one book: its words, what the filters go by, and what its lists
/// are ordered and grouped on (with `Counts::Now`, its series' and authors' rows follow).
pub(super) fn write(conn: &Connection, id: i64, card: &Card, book: &Book, counts: Counts) -> AppResult<()> {
    let was = if counts == Counts::Now { Some(groups_of(conn, id)?) } else { None };
    remove(conn, id, counts)?;
    let series: Vec<&str> = [&card.series, &card.cycle].into_iter().flatten().map(|s| s.name.as_str()).collect();
    let mut ids: Vec<String> = Vec::new();
    for value in card.identifiers.values() {
        ids.push(value.clone());
        // an ISBN is found with or without its hyphens
        let compact: String = value.chars().filter(|c| !matches!(c, '-' | ' ')).collect();
        if compact != *value {
            ids.push(compact);
        }
    }
    conn.prepare_cached("INSERT INTO search (rowid, title, authors, series, tags, publisher, ids, formats, about) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)")?.execute(params![
        id,
        fold(&card.title),
        fold(&card.authors.join(" ; ")),
        fold(&series.join(" ; ")),
        fold(&card.tags.join(" ; ")),
        fold(card.publisher.as_deref().unwrap_or("")),
        fold(&ids.join(" ")),
        fold(&book.formats.join(" ")),
        fold(&index::about(card)),
    ])?;
    let publisher = card.publisher.as_deref().map(str::trim).filter(|p| !p.is_empty());
    let year = card.published.as_deref().and_then(|d| d.get(..4)).and_then(|y| y.parse::<i64>().ok());
    // what the lists are ordered on, as the window takes it from the book (`src/table.ts`)
    let keys = keys(conn);
    let title = if book.sort.is_empty() { book.title.clone() } else { book.sort.clone() };
    let author = if book.author_sort.is_empty() { book.authors.join(" & ") } else { book.author_sort.clone() };
    let in_series = named(book.series.as_deref());
    let cycle = book.custom_series.first().filter(|c| !c.value.is_empty());
    conn.prepare_cached("INSERT INTO facts (book, publisher, year, added, rating, read, organized) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)")?
        .execute(params![id, publisher, year, card.added, book.rating, book.read, book.organized])?;
    conn.prepare_cached(
        "INSERT INTO book_order (book, title_sort, title_key, author_sort, author_key, series, series_key, series_index, cycle, cycle_key, cycle_index, published, year, added, rating)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
    )?
    .execute(params![
        id,
        title,
        keys.key(&title),
        author,
        keys.key(&author),
        in_series,
        in_series.map(|s| keys.key(s)),
        in_series.map(|_| book.series_index),
        cycle.map(|c| c.value.as_str()),
        cycle.map(|c| keys.key(&c.value)),
        cycle.and_then(|c| c.index),
        named(book.pubdate.as_deref()),
        year,
        named(card.added.as_deref()),
        book.rating,
    ])?;
    let mut labels: BTreeSet<(&str, String)> = BTreeSet::new();
    labels.extend(card.tags.iter().map(|t| t.trim()).filter(|t| !t.is_empty()).map(|t| ("tag", t.to_string())));
    labels.extend(book.formats.iter().map(|f| ("format", f.to_uppercase())));
    let languages: Vec<String> = card.languages.iter().filter_map(|l| language_key(l)).collect();
    if languages.is_empty() {
        labels.insert(("lang", NO_LANGUAGE.to_string()));
    }
    labels.extend(languages.into_iter().map(|l| ("lang", l)));
    let mut label = conn.prepare_cached("INSERT INTO labels (book, kind, value) VALUES (?1, ?2, ?3)")?;
    for (kind, value) in labels {
        label.execute(params![id, kind, value])?;
    }
    // (an author named twice on one book has it once, as in the window)
    let alone = book.authors.len() == 1;
    let mut author = conn.prepare_cached("INSERT INTO book_authors (book, name, alone) VALUES (?1, ?2, ?3)")?;
    for name in book.authors.iter().collect::<BTreeSet<_>>() {
        author.execute(params![id, name, alone])?;
    }
    if let Some((mut series, mut authors)) = was {
        count(conn, id, 1)?;
        let (now_series, now_authors) = groups_of(conn, id)?;
        series.extend(now_series);
        authors.extend(now_authors);
        regroup(conn, Some(&series), Some(&authors))?;
    }
    Ok(())
}

// ---------------------------------------------------------------- Folding text

/// The group of books whose language was never filled in.
pub const NO_LANGUAGE: &str = "und";

/// One code per language, the shortest there is: "fre", "fra" and "fr-FR" → "fr". A code not
/// known here is kept as it is; None for "no language".
pub fn language_key(raw: &str) -> Option<String> {
    let lower = raw.trim().to_lowercase().replace('_', "-");
    let base = lower.split('-').next().unwrap_or("");
    match base {
        "" | "und" | "mul" | "zxx" => None,
        "iw" => Some("he".into()),
        two if two.len() == 2 => Some(two.to_string()),
        other => Some(crate::bookfile::language_short(other).unwrap_or_else(|| lower.clone())),
    }
}

/// A character of a script written without spaces between words.
fn unspaced(c: char) -> bool {
    matches!(c as u32,
        0x0E00..=0x0E7F                                                      // Thai
        | 0x3040..=0x30FF                                                    // Hiragana, Katakana
        | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x2FA1F // Chinese characters
        | 0xAC00..=0xD7AF                                                    // Hangul
    )
}

/// Lower case, without accents; the characters of scripts written without spaces stand apart.
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if unspaced(c) {
            out.push(' ');
            out.push(c);
            out.push(' ');
            continue;
        }
        match c {
            'œ' | 'Œ' => out.push_str("oe"),
            'æ' | 'Æ' => out.push_str("ae"),
            'ß' => out.push_str("ss"),
            'ø' | 'Ø' => out.push('o'),
            'đ' | 'Đ' => out.push('d'),
            'ł' | 'Ł' => out.push('l'),
            _ => unicode_normalization::char::decompose_compatible(c, |part| {
                if !unicode_normalization::char::is_combining_mark(part) {
                    out.extend(part.to_lowercase());
                }
            }),
        }
    }
    out
}

/// The words of a text, folded.
fn tokens(text: &str) -> Vec<String> {
    fold(text).split(|c: char| !c.is_alphanumeric()).filter(|t| !t.is_empty()).map(str::to_string).collect()
}

/// The words of something typed without quotes: an ISBN typed with its hyphens is one word.
fn typed_tokens(text: &str) -> Vec<String> {
    let digits = text.chars().filter(char::is_ascii_digit).count();
    if digits >= 9 && text.chars().all(|c| c.is_ascii_digit() || matches!(c, '-' | 'x' | 'X')) {
        return vec![text.chars().filter(|c| *c != '-').collect::<String>().to_lowercase()];
    }
    tokens(text)
}

// ---------------------------------------------------------------- What is typed

/// One piece of what is typed: a word, words in quotes, or a field and its value.
#[derive(Debug, PartialEq)]
struct Piece {
    negate: bool,
    field: Option<String>,
    value: String,
    quoted: bool,
}

fn pieces(query: &str) -> Vec<Piece> {
    let chars: Vec<char> = query.chars().map(|c| if matches!(c, '“' | '”' | '„' | '«' | '»') { '"' } else { c }).collect();
    // what stands between an opening quote and the next one (or the end): its text, and where to go on
    let quoted = |from: usize| -> (String, usize) {
        let end = chars[from.min(chars.len())..].iter().position(|c| *c == '"').map(|p| from + p).unwrap_or(chars.len());
        (chars[from.min(chars.len())..end].iter().collect(), (end + 1).min(chars.len()))
    };
    let mut out = Vec::new();
    let mut i = 0;
    'pieces: while i < chars.len() {
        if chars[i].is_whitespace() {
            i += 1;
            continue;
        }
        let mut negate = false;
        if chars[i] == '-' && chars.get(i + 1).is_some_and(|c| !c.is_whitespace()) {
            negate = true;
            i += 1;
        }
        if chars[i] == '"' {
            let (value, next) = quoted(i + 1);
            i = next;
            out.push(Piece { negate, field: None, value, quoted: true });
            continue;
        }
        let start = i;
        while i < chars.len() && !chars[i].is_whitespace() {
            // field:"several words"
            if chars[i] == ':' && i > start && chars.get(i + 1) == Some(&'"') {
                let name: String = chars[start..i].iter().collect();
                let (value, next) = quoted(i + 2);
                i = next;
                out.push(Piece { negate, field: Some(name), value, quoted: true });
                continue 'pieces;
            }
            i += 1;
        }
        let run: String = chars[start..i].iter().collect();
        match run.split_once(':') {
            Some((name, value)) if !name.is_empty() && !value.is_empty() => out.push(Piece { negate, field: Some(name.to_string()), value: value.to_string(), quoted: false }),
            _ => out.push(Piece { negate, field: None, value: run, quoted: false }),
        }
    }
    out
}

enum Field {
    /// Words looked for in one column of the `search` table.
    Text(&'static str),
    Format,
    Language,
    Rating,
    Read,
    Year,
    Organized,
    Added,
}

fn field(name: &str) -> Option<Field> {
    Some(match fold(name).as_str() {
        "title" => Field::Text("title"),
        "author" | "authors" => Field::Text("authors"),
        "series" | "cycle" => Field::Text("series"),
        "tag" | "tags" => Field::Text("tags"),
        "publisher" => Field::Text("publisher"),
        "isbn" | "id" => Field::Text("ids"),
        "summary" | "about" => Field::Text("about"),
        "format" => Field::Format,
        "lang" | "language" => Field::Language,
        "rating" => Field::Rating,
        "read" => Field::Read,
        "year" => Field::Year,
        "organized" => Field::Organized,
        "added" => Field::Added,
        _ => return None,
    })
}

/// A condition on a book (`f` is its row of `facts`), and the values it takes.
type Sql = (String, Vec<Value>);

fn sql(text: &str, values: Vec<Value>) -> Sql {
    (text.to_string(), values)
}

/// The book has one of these labels (tags, formats, languages).
fn labelled(kind: &str, values: &[String]) -> Sql {
    let marks = vec!["?"; values.len()].join(", ");
    let mut args: Vec<Value> = vec![kind.to_string().into()];
    args.extend(values.iter().map(|v| Value::from(v.clone())));
    (format!("EXISTS (SELECT 1 FROM labels l WHERE l.book = f.book AND l.kind = ? AND l.value IN ({marks}))"), args)
}

/// ">=4", "4+", "<3", "4" → the comparison and its number.
fn comparison(value: &str) -> Option<(&'static str, f64)> {
    let value = value.trim();
    let (operator, rest) = if let Some(rest) = value.strip_prefix(">=") {
        (">=", rest)
    } else if let Some(rest) = value.strip_prefix("<=") {
        ("<=", rest)
    } else if let Some(rest) = value.strip_prefix('>') {
        (">", rest)
    } else if let Some(rest) = value.strip_prefix('<') {
        ("<", rest)
    } else if let Some(rest) = value.strip_suffix('+') {
        (">=", rest)
    } else {
        ("=", value)
    };
    rest.trim().replace(',', ".").parse::<f64>().ok().filter(|n| n.is_finite()).map(|n| (operator, n))
}

fn yes_no(value: &str) -> Option<bool> {
    match fold(value).as_str() {
        "yes" | "true" | "1" | "y" => Some(true),
        "no" | "false" | "0" | "n" => Some(false),
        _ => None,
    }
}

fn read_is(state: &str) -> Option<Sql> {
    Some(match state {
        "read" => sql("f.read = 'read'", vec![]),
        "unread" => sql("f.read IS NULL OR f.read <> 'read'", vec![]),
        "reading" => sql("f.read = 'reading'", vec![]),
        _ => return None,
    })
}

/// What a field and its value ask of a book; None when the value means nothing for that field.
fn condition(kind: &Field, value: &str, now: i64) -> Option<Sql> {
    match kind {
        Field::Text(_) => None,
        Field::Format => Some(labelled("format", &[value.trim().to_uppercase()])),
        Field::Language => {
            let key = match fold(value).as_str() {
                "none" | "unknown" | NO_LANGUAGE => NO_LANGUAGE.to_string(),
                _ => language_key(value)?,
            };
            Some(labelled("lang", &[key]))
        }
        Field::Rating => match fold(value).as_str() {
            "none" | "no" | "0" => Some(sql("f.rating IS NULL", vec![])),
            "any" | "yes" => Some(sql("f.rating IS NOT NULL", vec![])),
            _ => {
                // the index counts in half stars
                let (operator, stars) = comparison(value)?;
                let half = (stars * 2.0).round() as i64;
                Some(match operator {
                    "=" => sql("f.rating >= ? AND f.rating < ?", vec![half.into(), (half + 2).into()]),
                    other => (format!("f.rating {other} ?"), vec![half.into()]),
                })
            }
        },
        Field::Read => match fold(value).as_str() {
            "reading" => read_is("reading"),
            "read" => read_is("read"),
            "unread" => read_is("unread"),
            other => read_is(if yes_no(other)? { "read" } else { "unread" }),
        },
        Field::Year => {
            let years = |a: &str, b: &str| Some((a.trim().parse::<i64>().ok()?, b.trim().parse::<i64>().ok()?));
            if let Some((from, to)) = value.split_once("..").and_then(|(a, b)| years(a, b)).or_else(|| value.split_once('-').and_then(|(a, b)| years(a, b))) {
                return Some(sql("f.year BETWEEN ? AND ?", vec![from.min(to).into(), from.max(to).into()]));
            }
            let (operator, year) = comparison(value)?;
            Some((format!("f.year {operator} ?"), vec![(year as i64).into()]))
        }
        Field::Organized => Some(sql("f.organized = ?", vec![yes_no(value)?.into()])),
        Field::Added => {
            let value = value.trim();
            if let Some(days) = value.strip_suffix(['d', 'D']).and_then(|n| n.parse::<i64>().ok()) {
                return Some(added_since(days, now));
            }
            // a year, a month or a day: "2026", "2026-11", "2026-11-23"
            let date = matches!(value.len(), 4 | 7 | 10) && value.chars().all(|c| c.is_ascii_digit() || c == '-') && value.starts_with(|c: char| c.is_ascii_digit());
            date.then(|| sql("substr(f.added, 1, ?) = ?", vec![(value.len() as i64).into(), value.to_string().into()]))
        }
    }
}

fn added_since(days: i64, now: i64) -> Sql {
    sql("f.added >= ?", vec![card::iso(now - days.clamp(0, 100_000) * 86_400).into()])
}

// ---------------------------------------------------------------- Filters

/// What narrows the books shown, beside what is typed. Every filter set must hold.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Filters {
    /// "read", "unread" (not finished) or "reading".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub read: Option<String>,
    /// In one of these languages (`language_key`; "und" for none).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub languages: Vec<String>,
    /// Carrying every one of these tags.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// Having one of these formats.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub formats: Vec<String>,
    /// Rated at least this many stars; 0: not rated.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rating: Option<i64>,
    /// From one of these publishers.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub publishers: Vec<String>,
    /// First published from this year…
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year_from: Option<i64>,
    /// …to this one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year_to: Option<i64>,
    /// Added in the last so many days.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub added_days: Option<i64>,
    /// Gone through "To organize", or not yet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub organized: Option<bool>,
    /// On this e-reader (its key); "none": on no reader the library knows.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reader: Option<String>,
    /// Filters a newer version knows: kept as they are when a shelf is written again.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// "On no reader", as `Filters::reader` says it.
pub const NO_READER: &str = "none";

impl Filters {
    fn conditions(&self, now: i64) -> Vec<Sql> {
        let mut out = Vec::new();
        out.extend(self.read.as_deref().and_then(read_is));
        if !self.languages.is_empty() {
            out.push(labelled("lang", &self.languages));
        }
        for tag in &self.tags {
            out.push(labelled("tag", std::slice::from_ref(tag)));
        }
        if !self.formats.is_empty() {
            out.push(labelled("format", &self.formats.iter().map(|f| f.to_uppercase()).collect::<Vec<_>>()));
        }
        match self.rating {
            Some(stars) if stars <= 0 => out.push(sql("f.rating IS NULL", vec![])),
            Some(stars) => out.push(sql("f.rating >= ?", vec![(stars * 2).into()])),
            None => {}
        }
        if !self.publishers.is_empty() {
            let marks = vec!["?"; self.publishers.len()].join(", ");
            out.push((format!("f.publisher IN ({marks})"), self.publishers.iter().map(|p| Value::from(p.clone())).collect()));
        }
        if let Some(year) = self.year_from {
            out.push(sql("f.year >= ?", vec![year.into()]));
        }
        if let Some(year) = self.year_to {
            out.push(sql("f.year <= ?", vec![year.into()]));
        }
        if let Some(days) = self.added_days {
            out.push(added_since(days, now));
        }
        if let Some(organized) = self.organized {
            out.push(sql("f.organized = ?", vec![organized.into()]));
        }
        out
    }
}

// ---------------------------------------------------------------- Finding

/// A word that was typed and found nowhere, and the words of the library looked for in its place.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Correction {
    pub typed: String,
    pub used: Vec<String>,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    /// The books found (index ids): the best answers first when words were typed, else by number.
    pub ids: Vec<i64>,
    /// True when `ids` are in order of relevance.
    pub ranked: bool,
    pub corrected: Vec<Correction>,
    pub ms: f64,
}

/// The most books a search puts in order of relevance. Ranking costs some 2 µs a book (bm25 over
/// eight columns, then the sort): one letter typed matches nearly every book, and ranking 94,000
/// of them took 160 ms of a search of 220 at 100,000 books. A search that finds more answers every
/// book all the same, in the library's order, with `ranked` false: the window then shows them in
/// the order chosen, as it does for filters alone.
pub const RANKED: usize = 10_000;

/// What the full-text search is asked for some words in some column ("" for every column).
fn match_expr(column: &str, words: &[String], prefix: bool, others: &[String]) -> String {
    let mut expr = format!("\"{}\"{}", words.join(" "), if prefix { "*" } else { "" });
    if !others.is_empty() {
        expr = format!("({expr} OR {})", others.iter().map(|w| format!("\"{w}\"")).collect::<Vec<_>>().join(" OR "));
    }
    if column.is_empty() { expr } else { format!("{column} : {expr}") }
}

fn exists(conn: &Connection, expr: &str) -> bool {
    conn.query_row("SELECT 1 FROM search WHERE search MATCH ?1 LIMIT 1", [expr], |_| Ok(())).is_ok()
}

/// A word a slip of the keyboard is worth looking for: long enough, and made of letters.
fn forgivable(word: &str) -> bool {
    word.chars().count() >= 4 && word.chars().all(|c| c.is_alphabetic() && !unspaced(c))
}

/// How many words found nowhere one search looks for among the library's words: each costs a pass
/// over the words that begin with one or two of its letters, and a paragraph pasted into the search
/// would otherwise pay it once per word.
const MOST_CORRECTED: usize = 2;

/// The words of the library nearest to one that begins nothing in it: a letter wrong, missing,
/// added or swapped (two for a long word), in the word or in what was typed of it so far.
///
/// The words that begin with the word's first two letters are looked at first, then, unless one
/// of them is a single letter away, those that begin with its first letter, then, when none is
/// near, those that begin with its second (a letter added before the word, the first two
/// swapped). A wrong first letter is not looked for: that would be a pass over the whole
/// vocabulary (850 ms at 100,000 books, where the words of one letter take 60 and of two 6).
fn near(conn: &Connection, column: &str, word: &str) -> Vec<String> {
    let length = word.chars().count();
    let allowed = if length >= 6 { 2 } else { 1 };
    let mut found: Vec<(usize, i64, String)> = Vec::new();
    let look = |found: &mut Vec<(usize, i64, String)>, term: String, books: i64| {
        let size = term.chars().count();
        if size + allowed < length {
            return;
        }
        let whole = if size <= length + allowed { strsim::damerau_levenshtein(word, &term) } else { usize::MAX };
        // (what was typed so far, against as many letters of the library's word)
        let begun = if size > length { term.char_indices().nth(length).map_or(usize::MAX, |(at, _)| strsim::damerau_levenshtein(word, &term[..at])) } else { usize::MAX };
        let distance = whole.min(begun);
        if distance > 0 && distance <= allowed {
            found.push((distance, -books, term));
        }
    };
    let letters: Vec<char> = word.chars().take(2).collect();
    let two: String = letters.iter().collect();
    let (first, second) = (letters[0].to_string(), letters.get(1).map(char::to_string).unwrap_or_default());
    // (each range, and what an earlier one already looked at)
    let mut ranges = vec![(two.clone(), String::new()), (first.clone(), two.clone())];
    if second != first && !second.is_empty() {
        ranges.push((second, String::new()));
    }
    for (pass, (start, done)) in ranges.into_iter().enumerate() {
        let rows: rusqlite::Result<Vec<(String, i64)>> = conn
            .prepare("SELECT term, doc FROM search_terms WHERE term >= ?1 AND term < ?2")
            .and_then(|mut stmt| stmt.query_map([start.clone(), format!("{start}\u{10FFFF}")], |r| Ok((r.get(0)?, r.get(1)?)))?.collect());
        for (term, books) in rows.unwrap_or_default() {
            if done.is_empty() || !term.starts_with(&done) {
                look(&mut found, term, books);
            }
        }
        // a word one letter away is as near as it gets; after the first letter's words, anything found will do
        if found.iter().any(|(distance, _, _)| *distance == 1) || (pass >= 1 && !found.is_empty()) {
            break;
        }
    }
    found.sort();
    // (the list of words can name one whose last book just left: each is tried)
    found.into_iter().take(12).map(|(_, _, term)| term).filter(|term| exists(conn, &match_expr(column, std::slice::from_ref(term), false, &[]))).take(3).collect()
}

/// The books that answer what is typed and the filters.
pub fn find(data: &Path, library: Option<&Path>, query: &str, filters: &Filters, now: i64) -> AppResult<Found> {
    find_ranking(data, library, query, filters, now, RANKED)
}

/// `find`, putting in order of relevance up to `most_ranked` books.
fn find_ranking(data: &Path, library: Option<&Path>, query: &str, filters: &Filters, now: i64, most_ranked: usize) -> AppResult<Found> {
    let started = Instant::now();
    let conn = index::open(data)?;
    if stale(&conn) {
        return Err(AppError::new("searchNotReady", ""));
    }
    let mut wanted: Vec<String> = Vec::new();
    let mut conditions: Vec<Sql> = Vec::new();
    let mut corrected: Vec<Correction> = Vec::new();
    let mut looked = 0;
    for piece in pieces(query) {
        let kind = piece.field.as_deref().and_then(field);
        if let Some(kind) = kind.as_ref().filter(|k| !matches!(k, Field::Text(_)))
            && let Some((text, values)) = condition(kind, &piece.value, now)
        {
            conditions.push(if piece.negate { (format!("NOT coalesce(({text}), 0)"), values) } else { (text, values) });
            continue;
        }
        // words: in one column, or everywhere (a field that is not one is part of the words: "Dune:Messiah")
        let (column, text) = match (&kind, &piece.field) {
            (Some(Field::Text(column)), _) => (*column, piece.value.clone()),
            (_, Some(name)) => ("", format!("{name} {}", piece.value)),
            _ => ("", piece.value.clone()),
        };
        let words = if piece.quoted { tokens(&text) } else { typed_tokens(&text) };
        if words.is_empty() {
            continue;
        }
        let mut expr = match_expr(column, &words, !piece.quoted, &[]);
        if !piece.negate && !piece.quoted && words.len() == 1 && looked < MOST_CORRECTED && forgivable(&words[0]) && !exists(&conn, &expr) {
            looked += 1;
            let others = near(&conn, column, &words[0]);
            if !others.is_empty() {
                expr = match_expr(column, &words, true, &others);
                corrected.push(Correction { typed: words[0].clone(), used: others });
            }
        }
        if piece.negate {
            conditions.push(sql("f.book NOT IN (SELECT rowid FROM search WHERE search MATCH ?)", vec![expr.into()]));
        } else {
            wanted.push(expr);
        }
    }
    conditions.extend(filters.conditions(now));
    // which reader holds a book: asked in SQL of the table the readers' files are kept in, made
    // again when one of them changed
    let mut reader_by_hand = None;
    if let Some(key) = filters.reader.as_deref().filter(|k| !k.is_empty()) {
        if library.is_none_or(|library| readers(&conn, library)) {
            conditions.push(held_by(key));
        } else {
            reader_by_hand = Some(key);
        }
    }

    let mut ranked = !wanted.is_empty();
    let mut clauses: Vec<String> = Vec::new();
    let mut args: Vec<Value> = Vec::new();
    if ranked {
        clauses.push("search MATCH ?".into());
        args.push(wanted.iter().map(|w| format!("({w})")).collect::<Vec<_>>().join(" AND ").into());
    }
    for (text, values) in conditions {
        clauses.push(format!("({text})"));
        args.extend(values);
    }
    let from = if ranked { "search CROSS JOIN facts f ON f.book = search.rowid" } else { "facts f" };
    let filter = if clauses.is_empty() { String::new() } else { format!(" WHERE {}", clauses.join(" AND ")) };
    // every book that answers, in the library's order; then, unless they are too many, in order of
    // relevance (`RANKED`)
    let mut ids: Vec<i64> = conn.prepare(&format!("SELECT f.book FROM {from}{filter} ORDER BY f.book"))?.query_map(params_from_iter(args.iter()), |r| r.get(0))?.collect::<Result<_, _>>()?;
    if ranked && ids.len() > most_ranked {
        ranked = false;
    } else if ranked {
        ids =
            conn.prepare(&format!("SELECT f.book FROM {from}{filter} ORDER BY bm25(search, {WEIGHTS}), f.book"))?.query_map(params_from_iter(args.iter()), |r| r.get(0))?.collect::<Result<_, _>>()?;
    }

    // (a table of readers that could not be brought up to date: the files themselves, as before)
    if let Some(key) = reader_by_hand {
        let readers = library.map(|l| crate::device::shelf::known(l, data)).unwrap_or_default();
        if key == NO_READER {
            let held: HashSet<i64> = readers.iter().flat_map(|r| r.books.iter().copied()).collect();
            ids.retain(|id| !held.contains(id));
        } else {
            let held: HashSet<i64> = readers.iter().filter(|r| r.key == key).flat_map(|r| r.books.iter().copied()).collect();
            ids.retain(|id| held.contains(id));
        }
    }
    Ok(Found { ids, ranked, corrected, ms: started.elapsed().as_secs_f64() * 1000.0 })
}

// ---------------------------------------------------------------- What the e-readers hold

/// The books a reader held when last seen (its key), or on no reader (`NO_READER`): a condition
/// on `facts f`.
fn held_by(key: &str) -> Sql {
    if key == NO_READER {
        sql("f.book NOT IN (SELECT b.id FROM reader_books r JOIN books b ON b.uuid = r.uuid)", vec![])
    } else {
        sql("f.book IN (SELECT b.id FROM reader_books r JOIN books b ON b.uuid = r.uuid WHERE r.reader = ?)", vec![key.to_string().into()])
    }
}

/// Brings the table of what each reader holds (`reader_books`) in line with the files the library
/// keeps of its readers (`.armarius/readers`, written when a reader is plugged in or sent books):
/// read again when one of them is not as it was (its name, time and size, kept as `readers` in
/// `meta`), else not opened. False when it could not be (another write holds the index, say: a
/// reading of the folder); the files are then read as they were before the table.
fn readers(conn: &Connection, library: &Path) -> bool {
    let dir = library.join(crate::device::shelf::READERS_DIR);
    let mut files: Vec<(String, std::path::PathBuf)> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|t| t.is_file()))
        .map(|entry| {
            let (time, size) = super::stat(&entry.path()).unwrap_or((0, 0));
            (format!("{}:{time}:{size}", entry.file_name().to_string_lossy()), entry.path())
        })
        .collect();
    files.sort();
    let seen = files.iter().map(|(stamp, _)| stamp.as_str()).collect::<Vec<_>>().join("|");
    if conn.query_row("SELECT value FROM meta WHERE key = 'readers'", [], |r| r.get::<_, String>(0)).is_ok_and(|kept| kept == seen) {
        return true;
    }
    let write = || -> AppResult<()> {
        // (a search does not wait for a reading of the folder to end: it reads the files instead)
        conn.busy_timeout(std::time::Duration::ZERO)?;
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch("DELETE FROM reader_books;")?;
        let mut put = tx.prepare("INSERT OR IGNORE INTO reader_books (reader, uuid) VALUES (?1, ?2)")?;
        for (_, path) in &files {
            let Some(known) = std::fs::read(path).ok().and_then(|bytes| serde_json::from_slice::<crate::device::shelf::Remembered>(&bytes).ok()) else { continue };
            if known.key.is_empty() {
                continue;
            }
            for uuid in &known.books {
                put.execute(params![known.key, uuid])?;
            }
        }
        drop(put);
        tx.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('readers', ?1)", [&seen])?;
        tx.commit()?;
        Ok(())
    };
    let written = write().is_ok();
    let _ = conn.busy_timeout(std::time::Duration::from_secs(20));
    written
}

// ---------------------------------------------------------------- What there is to filter by

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Count {
    pub value: String,
    pub books: usize,
}

/// What the library holds that a filter can go by, each with its number of books.
#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Facets {
    pub books: usize,
    pub tags: Vec<Count>,
    pub formats: Vec<Count>,
    pub languages: Vec<Count>,
    pub publishers: Vec<Count>,
    pub year_from: Option<i64>,
    pub year_to: Option<i64>,
    pub rated: usize,
    pub read: usize,
    pub reading: usize,
    pub organized: usize,
}

/// The filters' lists. Read from counts the index keeps as the books change (`count`), not
/// counted again at each asking: at 100,000 books, counting took 113 ms, and the window asks
/// after each change of a book.
pub fn facets(data: &Path) -> AppResult<Facets> {
    let conn = index::open(data)?;
    if stale(&conn) {
        return Err(AppError::new("searchNotReady", ""));
    }
    let mut out = Facets::default();
    let mut stmt = conn.prepare_cached("SELECT kind, value, books FROM facet_counts WHERE books > 0 ORDER BY kind, books DESC, value")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)? as usize)))?;
    for row in rows {
        let (kind, value, books) = row?;
        match kind.as_str() {
            "tag" => out.tags.push(Count { value, books }),
            "format" => out.formats.push(Count { value, books }),
            "lang" => out.languages.push(Count { value, books }),
            "publisher" => out.publishers.push(Count { value, books }),
            "all" => match value.as_str() {
                "books" => out.books = books,
                "rated" => out.rated = books,
                "read" => out.read = books,
                "reading" => out.reading = books,
                "organized" => out.organized = books,
                _ => {}
            },
            _ => {}
        }
    }
    // "language unknown" always last
    out.languages.sort_by_key(|c| c.value == NO_LANGUAGE);
    (out.year_from, out.year_to) = conn.query_row("SELECT min(year), max(year) FROM facts", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folder::card::{BookFile, CARD_FORMAT, Reading, SeriesRef};
    use crate::folder::ensure_marker;
    use std::fs;
    use std::path::PathBuf;

    /// A library of a few books in a folder of the tests' own, scanned.
    fn library(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let tmp = std::env::temp_dir().join(format!("armarius-find-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data) = (tmp.join("library"), tmp.join("data"));
        ensure_marker(&library, 0).unwrap();
        let book = |id: &str, title: &str, author: &str, change: &dyn Fn(&mut Card)| {
            let dir = library.join(author).join(id);
            fs::create_dir_all(&dir).unwrap();
            let mut card = Card {
                format: CARD_FORMAT,
                id: id.into(),
                title: title.into(),
                authors: vec![author.into()],
                files: vec![BookFile { name: "book.epub".into(), format: "EPUB".into(), size: 1, sha256: None, converted: None }],
                ..Default::default()
            };
            change(&mut card);
            card.write(&dir).unwrap();
        };
        book("mort", "Mort", "Terry Pratchett", &|c| {
            c.series = Some(SeriesRef { name: "Discworld".into(), index: Some(4.0) });
            c.cycle = Some(SeriesRef { name: "Death".into(), index: Some(1.0) });
            c.tags = vec!["Fantasy".into(), "Humour".into()];
            c.languages = vec!["eng".into()];
            c.publisher = Some("Gollancz".into());
            c.published = Some("1987-11-12".into());
            c.added = Some("2026-11-20T10:00:00Z".into());
            c.rating = Some(5.0);
            c.identifiers.insert("isbn".into(), "978-0-552-13106-3".into());
            c.description = Some("<p>Death comes to us all. When he came to Mort, he offered him a <b>job</b>.</p>".into());
            c.reading = Some(Reading { status: "read".into(), ..Default::default() });
            c.organized = Some("2026-11-21T10:00:00Z".into());
        });
        book("deposs", "Les Dépossédés", "Ursula K. Le Guin", &|c| {
            c.tags = vec!["Science-fiction".into()];
            c.languages = vec!["fre".into()];
            c.publisher = Some("Robert Laffont".into());
            c.published = Some("1975-01-01".into());
            c.added = Some("2025-01-02T10:00:00Z".into());
            c.rating = Some(4.0);
            c.files.push(BookFile { name: "book.pdf".into(), format: "PDF".into(), size: 1, sha256: None, converted: None });
        });
        book("hobbit", "The Hobbit", "J. R. R. Tolkien", &|c| {
            c.tags = vec!["Fantasy".into()];
            c.languages = vec!["en-GB".into()];
            c.published = Some("1937-09-21".into());
            c.reading = Some(Reading { status: "reading".into(), ..Default::default() });
        });
        book("yubiwa", "指輪物語 旅の仲間", "J. R. R. トールキン", &|c| {
            c.languages = vec!["jpn".into()];
            c.tags = vec!["Fantasy".into()];
        });
        book("coeur", "Le Cœur cousu", "Carole Martinez", &|c| {
            c.published = Some("2007-02-08".into());
        });
        index::scan(&library, &data, |_, _| {}).unwrap();
        (tmp, library, data)
    }

    /// The titles found, in the order they come.
    fn titles(data: &Path, query: &str, filters: &Filters) -> Vec<String> {
        let by_id: std::collections::HashMap<i64, String> = index::load(data).unwrap().into_iter().map(|b| (b.id, b.title)).collect();
        // (the tests' "now" is 2026-11-18)
        find(data, None, query, filters, 1_795_000_000).unwrap().ids.iter().map(|id| by_id[id].clone()).collect()
    }

    fn sorted(mut titles: Vec<String>) -> Vec<String> {
        titles.sort();
        titles
    }

    #[test]
    fn folds_text() {
        assert_eq!(fold("Les Dépossédés"), "les depossedes");
        assert_eq!(fold("Le Cœur — ŁÓDŹ"), "le coeur — lodz");
        assert_eq!(tokens("L'Assassin royal, t.1"), ["l", "assassin", "royal", "t", "1"]);
        assert_eq!(tokens("指輪物語 Tolkien"), ["指", "輪", "物", "語", "tolkien"]);
        // Japanese and Korean letters are not taken apart
        assert_eq!(tokens("ガール 한강"), ["ガ", "ー", "ル", "한", "강"]);
        assert_eq!(typed_tokens("978-0-552-13106-3"), ["9780552131063"]);
        assert_eq!(typed_tokens("spider-man"), ["spider", "man"]);
    }

    #[test]
    fn one_code_per_language() {
        assert_eq!(language_key("fre").as_deref(), Some("fr"));
        assert_eq!(language_key("fra").as_deref(), Some("fr"));
        assert_eq!(language_key("en_US").as_deref(), Some("en"));
        assert_eq!(language_key("iw").as_deref(), Some("he"));
        assert_eq!(language_key("tlh").as_deref(), Some("tlh"));
        assert_eq!(language_key("und"), None);
        assert_eq!(language_key(" "), None);
    }

    #[test]
    fn reads_what_is_typed() {
        let piece = |negate, field: Option<&str>, value: &str, quoted| Piece { negate, field: field.map(String::from), value: value.into(), quoted };
        assert_eq!(
            pieces(r#"dragon -lance tag:"science fiction" author:pratchett -read:yes "le guin" «terre mer»"#),
            vec![
                piece(false, None, "dragon", false),
                piece(true, None, "lance", false),
                piece(false, Some("tag"), "science fiction", true),
                piece(false, Some("author"), "pratchett", false),
                piece(true, Some("read"), "yes", false),
                piece(false, None, "le guin", true),
                piece(false, None, "terre mer", true),
            ]
        );
        // a hyphen alone, a colon with nothing after it, a quote never closed
        assert_eq!(pieces("a - b: \"c d"), vec![piece(false, None, "a", false), piece(false, None, "-", false), piece(false, None, "b:", false), piece(false, None, "c d", true)]);
    }

    #[test]
    fn finds_in_every_field() {
        let (tmp, _, data) = library("fields");
        let all = Filters::default();
        assert_eq!(titles(&data, "", &all).len(), 5);
        // title, without its accents, and as it is being typed
        assert_eq!(titles(&data, "depossedes", &all), ["Les Dépossédés"]);
        assert_eq!(titles(&data, "DÉPOS", &all), ["Les Dépossédés"]);
        assert_eq!(titles(&data, "coeur", &all), ["Le Cœur cousu"]);
        // author, series, cycle, tag, publisher, ISBN with or without hyphens, summary, format
        assert_eq!(titles(&data, "guin", &all), ["Les Dépossédés"]);
        assert_eq!(titles(&data, "discworld", &all), ["Mort"]);
        assert_eq!(titles(&data, "humour", &all), ["Mort"]);
        assert_eq!(titles(&data, "gollancz", &all), ["Mort"]);
        assert_eq!(titles(&data, "9780552131063", &all), ["Mort"]);
        assert_eq!(titles(&data, "978-0-552-13106-3", &all), ["Mort"]);
        assert_eq!(titles(&data, "offered job", &all), ["Mort"]);
        assert_eq!(titles(&data, "pdf", &all), ["Les Dépossédés"]);
        // every word must be there; the title weighs more than the summary
        assert_eq!(titles(&data, "mort tolkien", &all), Vec::<String>::new());
        assert_eq!(titles(&data, "death", &all), ["Mort"]);
        assert_eq!(titles(&data, "tolkien fantasy", &all), ["The Hobbit"]);
        // part of a title written without spaces
        assert_eq!(titles(&data, "物語", &all), ["指輪物語 旅の仲間"]);
        assert_eq!(titles(&data, "トールキン", &all), ["指輪物語 旅の仲間"]);
        assert_eq!(titles(&data, "語物", &all), Vec::<String>::new());
        // words kept together, words left out
        assert_eq!(titles(&data, "\"le guin\"", &all), ["Les Dépossédés"]);
        assert_eq!(titles(&data, "\"guin le\"", &all), Vec::<String>::new());
        assert_eq!(sorted(titles(&data, "fantasy -pratchett", &all)), ["The Hobbit", "指輪物語 旅の仲間"]);
        assert_eq!(sorted(titles(&data, "-fantasy", &all)), ["Le Cœur cousu", "Les Dépossédés"]);
        // nothing that the search engine would read as its own language
        assert_eq!(titles(&data, "mort AND (", &all), Vec::<String>::new());
        assert_eq!(titles(&data, "\"", &all).len(), 5);
        assert_eq!(titles(&data, "mort*", &all), ["Mort"]);
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn finds_by_field() {
        let (tmp, _, data) = library("by-field");
        let all = Filters::default();
        assert_eq!(titles(&data, "author:tolkien", &all), ["The Hobbit"]);
        assert_eq!(titles(&data, "title:death", &all), Vec::<String>::new());
        assert_eq!(titles(&data, "series:death", &all), ["Mort"]);
        assert_eq!(titles(&data, "tag:\"science fiction\"", &all), ["Les Dépossédés"]);
        assert_eq!(sorted(titles(&data, "tag:fantasy -tag:humour", &all)), ["The Hobbit", "指輪物語 旅の仲間"]);
        assert_eq!(titles(&data, "publisher:laffont", &all), ["Les Dépossédés"]);
        assert_eq!(titles(&data, "isbn:9780552131063", &all), ["Mort"]);
        assert_eq!(titles(&data, "format:pdf", &all), ["Les Dépossédés"]);
        assert_eq!(titles(&data, "lang:fr", &all), ["Les Dépossédés"]);
        assert_eq!(sorted(titles(&data, "lang:eng", &all)), ["Mort", "The Hobbit"]);
        assert_eq!(titles(&data, "lang:none", &all), ["Le Cœur cousu"]);
        assert_eq!(titles(&data, "rating:5", &all), ["Mort"]);
        assert_eq!(sorted(titles(&data, "rating:>=4", &all)), ["Les Dépossédés", "Mort"]);
        assert_eq!(titles(&data, "rating:<5", &all), ["Les Dépossédés"]);
        assert_eq!(titles(&data, "rating:none", &all).len(), 3);
        assert_eq!(titles(&data, "read:yes", &all), ["Mort"]);
        assert_eq!(titles(&data, "read:reading", &all), ["The Hobbit"]);
        assert_eq!(titles(&data, "read:no", &all).len(), 4);
        assert_eq!(titles(&data, "-read:no", &all), ["Mort"]);
        assert_eq!(titles(&data, "year:1987", &all), ["Mort"]);
        assert_eq!(sorted(titles(&data, "year:1970..1990", &all)), ["Les Dépossédés", "Mort"]);
        assert_eq!(titles(&data, "year:<1950", &all), ["The Hobbit"]);
        // (a book whose year is not known is not from 1987 either)
        assert_eq!(titles(&data, "-year:1987", &all).len(), 4);
        assert_eq!(titles(&data, "organized:yes", &all), ["Mort"]);
        assert_eq!(titles(&data, "added:2026-11", &all), ["Mort"]);
        assert_eq!(titles(&data, "added:30d", &all), ["Mort"]);
        // a field that is not one is words like the others; a value that means nothing too
        assert_eq!(titles(&data, "les:depossedes", &all), ["Les Dépossédés"]);
        assert_eq!(titles(&data, "rating:mort", &all), Vec::<String>::new());
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn filters_add_up() {
        let (tmp, _, data) = library("filters");
        let with = |change: &dyn Fn(&mut Filters)| {
            let mut filters = Filters::default();
            change(&mut filters);
            sorted(titles(&data, "", &filters))
        };
        assert_eq!(with(&|f| f.tags = vec!["Fantasy".into()]), ["Mort", "The Hobbit", "指輪物語 旅の仲間"]);
        assert_eq!(with(&|f| f.tags = vec!["Fantasy".into(), "Humour".into()]), ["Mort"]);
        assert_eq!(with(&|f| f.languages = vec!["en".into(), "ja".into()]), ["Mort", "The Hobbit", "指輪物語 旅の仲間"]);
        assert_eq!(with(&|f| f.formats = vec!["pdf".into()]), ["Les Dépossédés"]);
        assert_eq!(with(&|f| f.rating = Some(4)), ["Les Dépossédés", "Mort"]);
        assert_eq!(with(&|f| f.rating = Some(0)).len(), 3);
        assert_eq!(with(&|f| f.publishers = vec!["Gollancz".into(), "Robert Laffont".into()]), ["Les Dépossédés", "Mort"]);
        assert_eq!(with(&|f| (f.year_from, f.year_to) = (Some(1970), Some(2000))), ["Les Dépossédés", "Mort"]);
        assert_eq!(with(&|f| f.year_to = Some(1940)), ["The Hobbit"]);
        assert_eq!(with(&|f| f.added_days = Some(30)), ["Mort"]);
        assert_eq!(with(&|f| f.organized = Some(false)).len(), 4);
        assert_eq!(with(&|f| f.read = Some("unread".into())).len(), 4);
        assert_eq!(with(&|f| f.read = Some("reading".into())), ["The Hobbit"]);
        assert_eq!(with(&|f| (f.tags, f.languages, f.read) = (vec!["Fantasy".into()], vec!["en".into()], Some("unread".into()))), ["The Hobbit"]);
        // with what is typed
        let fantasy = Filters { tags: vec!["Fantasy".into()], ..Default::default() };
        assert_eq!(titles(&data, "tolkien", &fantasy), ["The Hobbit"]);
        assert_eq!(titles(&data, "guin", &fantasy), Vec::<String>::new());
        // a filter of a newer version is kept, not understood
        let newer: Filters = serde_json::from_str(r#"{"tags":["Fantasy"],"shape":"round"}"#).unwrap();
        assert_eq!(serde_json::to_value(&newer).unwrap(), serde_json::json!({"tags": ["Fantasy"], "shape": "round"}));
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn forgives_a_slip_of_the_keyboard() {
        let (tmp, _, data) = library("slip");
        let found = find(&data, None, "tolkein", &Filters::default(), 0).unwrap();
        assert_eq!(found.corrected, vec![Correction { typed: "tolkein".into(), used: vec!["tolkien".into()] }]);
        assert_eq!(found.ids.len(), 1);
        assert!(found.ranked);
        // a letter missing, a letter too many, in a word still being typed, in one field
        assert_eq!(titles(&data, "pratchet", &Filters::default()), ["Mort"]);
        assert_eq!(titles(&data, "prachett", &Filters::default()), ["Mort"]);
        assert_eq!(titles(&data, "discwrold", &Filters::default()), ["Mort"]);
        assert_eq!(titles(&data, "discwro", &Filters::default()), ["Mort"]);
        assert_eq!(titles(&data, "author:tolkein", &Filters::default()), ["The Hobbit"]);
        // a word of the library is never taken for another; a short word neither; nor one far from any
        assert!(find(&data, None, "mort", &Filters::default(), 0).unwrap().corrected.is_empty());
        assert_eq!(titles(&data, "mrt", &Filters::default()), Vec::<String>::new());
        assert_eq!(titles(&data, "zzzzzzzz", &Filters::default()), Vec::<String>::new());
        // the first two letters swapped, found among the words of the second; a wrong first letter is not looked for
        assert_eq!(titles(&data, "otlkien", &Filters::default()), ["The Hobbit"]);
        assert_eq!(titles(&data, "rolkien", &Filters::default()), Vec::<String>::new());
        // a paragraph pasted in: two words are looked for, not every one
        let found = find(&data, None, "tolkein prachett discwrold", &Filters::default(), 0).unwrap();
        assert_eq!(found.corrected.iter().map(|c| c.typed.as_str()).collect::<Vec<_>>(), ["tolkein", "prachett"]);
        assert!(found.ids.is_empty());
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn ranks_a_bounded_number_of_answers() {
        let (tmp, _, data) = library("ranked");
        let all = Filters::default();
        let by_number: Vec<i64> = {
            let mut ids = find(&data, None, "fantasy", &all, 0).unwrap().ids;
            ids.sort();
            ids
        };
        assert!(by_number.len() >= 2);
        // within the limit: in order of relevance
        let found = find_ranking(&data, None, "fantasy", &all, 0, by_number.len()).unwrap();
        assert!(found.ranked);
        assert_eq!(sorted_ids(found.ids), by_number);
        // past it: every book all the same, in the library's order, and said not to be ranked
        let found = find_ranking(&data, None, "fantasy", &all, 0, by_number.len() - 1).unwrap();
        assert!(!found.ranked);
        assert_eq!(found.ids, by_number);
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    fn sorted_ids(mut ids: Vec<i64>) -> Vec<i64> {
        ids.sort();
        ids
    }

    #[test]
    fn follows_the_cards() {
        let (tmp, library, data) = library("follows");
        let all = Filters::default();
        // a card changed here: what was true of it no longer is
        let mort = index::load(&data).unwrap().into_iter().find(|b| b.title == "Mort").unwrap();
        let dir = library.join(&mort.path);
        let mut card = Card::read(&dir).unwrap();
        card.title = "Mortimer".into();
        card.tags = vec!["Comedy".into()];
        card.write(&dir).unwrap();
        index::refresh(&library, &data, mort.id, &mort.path).unwrap();
        assert_eq!(titles(&data, "mortimer", &all), ["Mortimer"]);
        assert_eq!(titles(&data, "humour", &all), Vec::<String>::new());
        assert_eq!(titles(&data, "tag:comedy", &all), ["Mortimer"]);
        let counted = facets(&data).unwrap();
        assert_eq!(counted.books, 5);
        assert_eq!(counted.tags[0], Count { value: "Fantasy".into(), books: 2 });
        assert_eq!(counted.languages.last().unwrap(), &Count { value: NO_LANGUAGE.into(), books: 1 });
        assert_eq!((counted.year_from, counted.year_to, counted.rated, counted.read, counted.reading, counted.organized), (Some(1937), Some(2007), 2, 1, 1, 1));
        assert_eq!(counted.formats, vec![Count { value: "EPUB".into(), books: 5 }, Count { value: "PDF".into(), books: 1 }]);
        // a book that left
        index::forget(&data, mort.id).unwrap();
        assert_eq!(titles(&data, "mortimer", &all), Vec::<String>::new());
        assert_eq!(titles(&data, "", &all).len(), 4);
        // a folder removed by another device, seen at the next scan
        let hobbit = index::load(&data).unwrap().into_iter().find(|b| b.title == "The Hobbit").unwrap();
        fs::remove_dir_all(library.join(&hobbit.path)).unwrap();
        index::scan(&library, &data, |_, _| {}).unwrap();
        assert_eq!(titles(&data, "tolkien", &all), Vec::<String>::new());

        // an index made before books could be searched: the search waits for the scan, which reads
        // every card again and leaves each book its number
        let before: Vec<(i64, String)> = index::load(&data).unwrap().into_iter().map(|b| (b.id, b.title)).collect();
        {
            let conn = rusqlite::Connection::open(index::index_path(&data)).unwrap();
            conn.execute_batch("DROP TABLE search_terms; DROP TABLE search; DROP TABLE facts; DROP TABLE labels; DELETE FROM meta WHERE key = 'search';").unwrap();
        }
        assert!(index::stale(&data));
        assert_eq!(find(&data, None, "guin", &all, 0).unwrap_err().code, "searchNotReady");
        let report = index::scan(&library, &data, |_, _| {}).unwrap();
        // four: the book forgotten above still had its folder, and the scan before this one found it again
        assert_eq!((report.added, report.updated, report.removed), (0, 4, 0));
        assert!(!index::stale(&data));
        assert_eq!(index::load(&data).unwrap().into_iter().map(|b| (b.id, b.title)).collect::<Vec<_>>(), before);
        assert_eq!(titles(&data, "guin", &all), ["Les Dépossédés"]);

        // an index of an earlier version alone: the cards are read again at the next opening too,
        // and the search answers meanwhile (what it keeps is still true)
        rusqlite::Connection::open(index::index_path(&data)).unwrap().execute("UPDATE meta SET value = '0' WHERE key = 'version'", []).unwrap();
        assert!(index::stale(&data));
        assert_eq!(titles(&data, "guin", &all), ["Les Dépossédés"]);
        index::scan(&library, &data, |_, _| {}).unwrap();
        assert!(!index::stale(&data));
        assert_eq!(index::load(&data).unwrap().into_iter().map(|b| (b.id, b.title)).collect::<Vec<_>>(), before);
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// The filters' lists counted from every book, as `facets` did before it kept its counts.
    fn counted_again(data: &Path) -> serde_json::Value {
        let conn = rusqlite::Connection::open(index::index_path(data)).unwrap();
        let counts =
            |text: &str| -> Vec<Count> { conn.prepare(text).unwrap().query_map([], |r| Ok(Count { value: r.get(0)?, books: r.get::<_, i64>(1)? as usize })).unwrap().map(Result::unwrap).collect() };
        let labels = |kind: &str| counts(&format!("SELECT value, count(*) FROM labels WHERE kind = '{kind}' GROUP BY value ORDER BY count(*) DESC, value"));
        let mut out = Facets { tags: labels("tag"), formats: labels("format"), languages: labels("lang"), ..Default::default() };
        out.publishers = counts("SELECT publisher, count(*) FROM facts WHERE publisher IS NOT NULL GROUP BY publisher ORDER BY count(*) DESC, publisher");
        out.languages.sort_by_key(|c| c.value == NO_LANGUAGE);
        let number = |n: Option<i64>| n.unwrap_or(0) as usize;
        (out.books, out.year_from, out.year_to, out.rated, out.read, out.reading, out.organized) = conn
            .query_row("SELECT count(*), min(year), max(year), sum(rating IS NOT NULL), sum(read IS 'read'), sum(read IS 'reading'), sum(organized) FROM facts", [], |r| {
                Ok((number(r.get(0)?), r.get(1)?, r.get(2)?, number(r.get(3)?), number(r.get(4)?), number(r.get(5)?), number(r.get(6)?)))
            })
            .unwrap();
        serde_json::to_value(out).unwrap()
    }

    #[test]
    fn the_filters_lists_are_kept_as_the_books_change() {
        let (tmp, library, data) = library("counts");
        let kept = || serde_json::to_value(facets(&data).unwrap()).unwrap();
        assert_eq!(kept(), counted_again(&data));
        let books = index::load(&data).unwrap();
        let book = |title: &str| books.iter().find(|b| b.title == title).unwrap().clone();

        // a book changed here: another tag, publisher, language, rating, read, organized
        let mort = book("Mort");
        let dir = library.join(&mort.path);
        let mut card = Card::read(&dir).unwrap();
        card.tags = vec!["Comedy".into(), "Fantasy".into()];
        card.publisher = Some("Corgi".into());
        card.languages = vec![];
        card.rating = None;
        card.reading = None;
        card.organized = None;
        card.published = Some("2030-01-01".into());
        card.write(&dir).unwrap();
        index::refresh(&library, &data, mort.id, &mort.path).unwrap();
        assert_eq!(kept(), counted_again(&data));
        let counted = facets(&data).unwrap();
        assert!(counted.tags.contains(&Count { value: "Comedy".into(), books: 1 }));
        assert!(!counted.tags.iter().any(|c| c.value == "Humour"), "a tag no book has left the list");
        assert_eq!(counted.year_to, Some(2030));

        // a book taken out
        index::forget(&data, book("Les Dépossédés").id).unwrap();
        assert_eq!(kept(), counted_again(&data));
        assert!(!facets(&data).unwrap().publishers.iter().any(|c| c.value == "Robert Laffont"));

        // a book come from outside, read by the reading of a few places (the watcher's); and one
        // whose folder went
        let dir = library.join("Ursula K. Le Guin/lathe");
        fs::create_dir_all(&dir).unwrap();
        Card {
            format: CARD_FORMAT,
            id: "lathe".into(),
            title: "The Lathe of Heaven".into(),
            authors: vec!["Ursula K. Le Guin".into()],
            tags: vec!["Science-fiction".into(), "Fantasy".into()],
            languages: vec!["eng".into()],
            publisher: Some("Gollancz".into()),
            rating: Some(3.0),
            ..Default::default()
        }
        .write(&dir)
        .unwrap();
        let hobbit = book("The Hobbit");
        fs::remove_dir_all(library.join(&hobbit.path)).unwrap();
        index::read_places(&library, &data, &["Ursula K. Le Guin/lathe".into(), hobbit.path.clone()], &[]).unwrap();
        assert_eq!(kept(), counted_again(&data));
        assert_eq!(facets(&data).unwrap().books, 4);

        // a reading of the whole folder makes them again; an index that has the books and not yet
        // the counts makes them once
        index::scan(&library, &data, |_, _| {}).unwrap();
        assert_eq!(kept(), counted_again(&data));
        // the reading after an update writes every book new: each keeps its number, the search
        // and the lists know each once
        let numbers: Vec<(i64, String)> = index::load(&data).unwrap().into_iter().map(|b| (b.id, b.title)).collect();
        rusqlite::Connection::open(index::index_path(&data)).unwrap().execute("UPDATE meta SET value = '0' WHERE key = 'version'", []).unwrap();
        let report = index::scan(&library, &data, |_, _| {}).unwrap();
        assert_eq!((report.added, report.updated, report.removed), (0, 5, 0));
        assert_eq!(index::load(&data).unwrap().into_iter().map(|b| (b.id, b.title)).collect::<Vec<_>>(), numbers);
        assert_eq!(kept(), counted_again(&data));
        assert_eq!(titles(&data, "lathe", &Filters::default()), ["The Lathe of Heaven"]);
        assert_eq!(titles(&data, "", &Filters::default()).len(), 5);
        index::close(&data);
        let conn = rusqlite::Connection::open(index::index_path(&data)).unwrap();
        conn.execute_batch("DELETE FROM facet_counts; DELETE FROM meta WHERE key = 'counted';").unwrap();
        drop(conn);
        assert_eq!(kept(), counted_again(&data));
        assert_eq!(facets(&data).unwrap().books, 5);
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// Writes a book's card in the library (not read by the index yet).
    fn put(library: &Path, folder: &str, change: &dyn Fn(&mut Card)) {
        let dir = library.join(folder);
        fs::create_dir_all(&dir).unwrap();
        let mut card =
            Card { format: CARD_FORMAT, id: folder.replace('/', "-"), title: folder.rsplit('/').next().unwrap().into(), authors: vec![folder.split('/').next().unwrap().into()], ..Default::default() };
        change(&mut card);
        card.write(&dir).unwrap();
    }

    /// The test library, and books in series and cycles, by several authors, with and without a
    /// date, a rating, a date added.
    fn grouped_library(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let (tmp, library, data) = library(name);
        let series = |name: &str, index: f64| Some(SeriesRef { name: name.into(), index: Some(index) });
        put(&library, "Terry Pratchett/Guards", &|c| {
            c.title = "Guards! Guards!".into();
            c.series = series("Discworld", 8.0);
            c.cycle = Some(SeriesRef { name: "City Watch".into(), index: Some(1.0) });
            c.published = Some("1989-11-01".into());
            c.rating = Some(4.0);
            c.added = Some("2026-11-20T10:00:00Z".into());
        });
        put(&library, "Terry Pratchett/Colour", &|c| {
            c.title = "The Colour of Magic".into();
            c.series = series("Discworld", 1.0);
            c.published = Some("1983-11-24".into());
        });
        put(&library, "Terry Pratchett/Good Omens", &|c| {
            c.title = "Good Omens".into();
            c.authors = vec!["Terry Pratchett".into(), "Neil Gaiman".into(), "Terry Pratchett".into()];
            c.published = Some("1990-05-01".into());
            c.added = Some("2026-11-20T10:00:00Z".into());
        });
        put(&library, "Neil Gaiman/Sandman 10", &|c| {
            c.title = "Sandman 10".into();
            c.series = series("Sandman", 10.0);
            c.rating = Some(5.0);
        });
        put(&library, "Neil Gaiman/Sandman 2", &|c| {
            c.title = "Sandman 2".into();
            c.series = series("sandman", 2.0);
            c.sort_title = Some("Sandman 002".into());
        });
        put(&library, "Stanisław Lem/Solaris", &|c| {
            c.title = "Solaris".into();
            c.author_sort = Some("Lem, Stanisław".into());
            c.published = Some("1961".into());
        });
        index::scan(&library, &data, |_, _| {}).unwrap();
        (tmp, library, data)
    }

    /// What the index keeps of the books' order, the series and the authors, as it keeps it.
    fn kept_groups(data: &Path) -> serde_json::Value {
        let conn = rusqlite::Connection::open(index::index_path(data)).unwrap();
        let rows = |text: &str| -> Vec<serde_json::Value> {
            let mut stmt = conn.prepare(text).unwrap();
            let columns = stmt.column_count();
            stmt.query_map([], |r| {
                Ok(serde_json::Value::Array(
                    (0..columns)
                        .map(|i| match r.get_ref(i).unwrap() {
                            rusqlite::types::ValueRef::Null => serde_json::Value::Null,
                            rusqlite::types::ValueRef::Integer(n) => n.into(),
                            rusqlite::types::ValueRef::Real(n) => n.into(),
                            rusqlite::types::ValueRef::Text(t) => String::from_utf8_lossy(t).into(),
                            rusqlite::types::ValueRef::Blob(b) => b.iter().map(|x| format!("{x:02x}")).collect::<String>().into(),
                        })
                        .collect(),
                ))
            })
            .unwrap()
            .map(Result::unwrap)
            .collect()
        };
        serde_json::json!({
            "books": rows("SELECT o.book, title_sort, title_key, author_sort, author_key, series, series_key, series_index, cycle, cycle_key, cycle_index, published, o.added, o.rating, read FROM book_order o JOIN facts f ON f.book = o.book ORDER BY o.book"),
            "series": rows("SELECT name, key, books, first_year, last_year, firsts FROM series_rows ORDER BY name"),
            "authors": rows("SELECT name, sort, key, books, series, first_year, last_year, firsts FROM author_rows ORDER BY name"),
        })
    }

    /// The same, computed from every book as the window has it, in the language the index orders in.
    fn computed_groups(data: &Path, language: &str) -> serde_json::Value {
        let books = index::load(data).unwrap();
        let key = |text: &str| order::key(language, text).iter().map(|x| format!("{x:02x}")).collect::<String>();
        let hex = |text: &str| serde_json::Value::from(key(text));
        let none = named;
        let year = |b: &crate::calibre::Book| b.pubdate.as_deref().and_then(|d| d.get(..4)).and_then(|y| y.parse::<i64>().ok());
        let title = |b: &crate::calibre::Book| if b.sort.is_empty() { b.title.clone() } else { b.sort.clone() };
        let rows: Vec<serde_json::Value> = books
            .iter()
            .map(|b| {
                let author = if b.author_sort.is_empty() { b.authors.join(" & ") } else { b.author_sort.clone() };
                let series = none(b.series.as_deref());
                let cycle = b.custom_series.first().filter(|c| !c.value.is_empty());
                serde_json::json!([
                    b.id,
                    title(b),
                    hex(&title(b)),
                    author,
                    hex(&author),
                    series,
                    series.map(hex),
                    series.map(|_| b.series_index),
                    cycle.map(|c| c.value.clone()),
                    cycle.map(|c| hex(&c.value)),
                    cycle.and_then(|c| c.index),
                    none(b.pubdate.as_deref()),
                    none(b.added.as_deref()),
                    b.rating,
                    b.read,
                ])
            })
            .collect();
        let range = |years: Vec<i64>| (years.iter().min().copied(), years.iter().max().copied());
        // the series: by their name as written, their books by number then title
        let mut by_series: std::collections::BTreeMap<String, Vec<&crate::calibre::Book>> = Default::default();
        for b in books.iter().filter(|b| none(b.series.as_deref()).is_some()) {
            by_series.entry(b.series.clone().unwrap()).or_default().push(b);
        }
        let series: Vec<serde_json::Value> = by_series
            .into_iter()
            .map(|(name, mut own)| {
                own.sort_by(|a, b| a.series_index.total_cmp(&b.series_index).then(key(&title(a)).cmp(&key(&title(b)))).then(a.id.cmp(&b.id)));
                let (first, last) = range(own.iter().filter_map(|b| year(b)).collect());
                let firsts = serde_json::to_string(&own.iter().take(3).map(|b| b.id).collect::<Vec<_>>()).unwrap();
                serde_json::json!([name, hex(&name), own.len(), first, last, firsts])
            })
            .collect();
        // the authors, as `buildAuthors` makes them: books in reading order
        let mut by_author: std::collections::BTreeMap<String, (Option<String>, Vec<&crate::calibre::Book>)> = Default::default();
        for b in &books {
            for name in b.authors.iter().collect::<BTreeSet<_>>() {
                let entry = by_author.entry(name.clone()).or_default();
                if b.authors.len() == 1 && !b.author_sort.is_empty() {
                    entry.0 = Some(b.author_sort.clone());
                }
                entry.1.push(b);
            }
        }
        let reading = |a: &&crate::calibre::Book, b: &&crate::calibre::Book| {
            let series = |x: &crate::calibre::Book| none(x.series.as_deref()).map(&key);
            (series(a).is_none().cmp(&series(b).is_none()))
                .then(series(a).cmp(&series(b)))
                .then(a.series_index.total_cmp(&b.series_index))
                .then(a.pubdate.clone().unwrap_or("9999".into()).cmp(&b.pubdate.clone().unwrap_or("9999".into())))
                .then(key(&title(a)).cmp(&key(&title(b))))
                .then(a.id.cmp(&b.id))
        };
        let authors: Vec<serde_json::Value> = by_author
            .into_iter()
            .map(|(name, (sort, mut own))| {
                own.sort_by(reading);
                let sort = sort.unwrap_or_else(|| order::last_name_first(&name));
                let (first, last) = range(own.iter().filter_map(|b| year(b)).collect());
                let in_series = own.iter().filter_map(|b| none(b.series.as_deref())).collect::<BTreeSet<_>>().len();
                let firsts = serde_json::to_string(&own.iter().take(3).map(|b| b.id).collect::<Vec<_>>()).unwrap();
                serde_json::json!([name, sort, hex(&sort), own.len(), in_series, first, last, firsts])
            })
            .collect();
        serde_json::json!({ "books": rows, "series": series, "authors": authors })
    }

    #[test]
    fn the_columns_keys_series_and_authors_follow_the_books() {
        let (tmp, library, data) = grouped_library("groups");
        let check = |when: &str| assert_eq!(kept_groups(&data), computed_groups(&data, "en"), "{when}");
        check("a first reading");
        let kept = kept_groups(&data);
        assert_eq!(kept["series"].as_array().unwrap().len(), 3, "Discworld, Sandman and sandman are three series, as in the window");
        let books = index::load(&data).unwrap();
        let book = |title: &str| books.iter().find(|b| b.title == title).unwrap().clone();

        // a book changed here: into another series, another author, another date
        let colour = book("The Colour of Magic");
        let dir = library.join(&colour.path);
        let mut card = Card::read(&dir).unwrap();
        card.series = Some(SeriesRef { name: "Sandman".into(), index: Some(0.5) });
        card.authors = vec!["Neil Gaiman".into()];
        card.published = Some("2001-01-01".into());
        card.write(&dir).unwrap();
        index::refresh(&library, &data, colour.id, &colour.path).unwrap();
        check("a book changed");

        // a book forgotten: the last of its author
        index::forget(&data, book("Solaris").id).unwrap();
        check("a book forgotten");
        assert!(!kept_groups(&data)["authors"].as_array().unwrap().iter().any(|a| a[0] == "Stanisław Lem"));

        // books read by the watcher: one come, one gone
        put(&library, "Stanisław Lem/Fiasco", &|c| {
            c.series = Some(SeriesRef { name: "Discworld".into(), index: Some(2.0) });
            c.published = Some("1986".into());
        });
        let guards = book("Guards! Guards!");
        fs::remove_dir_all(library.join(&guards.path)).unwrap();
        index::read_places(&library, &data, &["Stanisław Lem/Fiasco".into(), guards.path.clone()], &[]).unwrap();
        check("read by the watcher");

        // a whole reading with a few changes (followed book by book), then with none
        put(&library, "Ursula K. Le Guin/Lavinia", &|c| c.published = Some("2008".into()));
        index::scan(&library, &data, |_, _| {}).unwrap();
        check("a whole reading");
        index::scan(&library, &data, |_, _| {}).unwrap();
        check("a whole reading with nothing to do");

        // the reading after an update writes every book new
        rusqlite::Connection::open(index::index_path(&data)).unwrap().execute("UPDATE meta SET value = '5' WHERE key = 'version'", []).unwrap();
        let report = index::scan(&library, &data, |_, _| {}).unwrap();
        assert_eq!(report.updated, report.books);
        check("a reading after an update");

        // the rows deleted are made again once; the keys made for another language, and back
        index::close(&data);
        rusqlite::Connection::open(index::index_path(&data)).unwrap().execute_batch("DELETE FROM series_rows; DELETE FROM author_rows; DELETE FROM meta WHERE key = 'grouped';").unwrap();
        // (made when the index is next opened)
        assert!(!index::stale(&data));
        check("rows made again");
        assert!(order_in(&data, "pl").unwrap());
        assert!(!order_in(&data, "pl").unwrap());
        assert_eq!(kept_groups(&data), computed_groups(&data, "pl"));
        assert_ne!(computed_groups(&data, "pl"), computed_groups(&data, "en"), "Ł has its place in Polish");
        // a book written now has its keys in the language of the others
        index::refresh(&library, &data, book("Mort").id, &book("Mort").path).unwrap();
        assert_eq!(kept_groups(&data), computed_groups(&data, "pl"));
        // keys made by another ICU4X are made again
        rusqlite::Connection::open(index::index_path(&data)).unwrap().execute("UPDATE meta SET value = 'older' WHERE key = 'order_by'", []).unwrap();
        index::close(&data);
        rusqlite::Connection::open(index::index_path(&data)).unwrap().execute("UPDATE book_order SET title_key = NULL", []).unwrap();
        assert!(!index::stale(&data));
        assert_eq!(kept_groups(&data), computed_groups(&data, "pl"));
        assert!(order_in(&data, "en").unwrap());
        check("back in English");
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn each_order_walks_an_index() {
        let (tmp, _, data) = grouped_library("orders");
        let conn = index::open(&data).unwrap();
        let facts: Vec<(i64, Vec<Option<Value>>)> = {
            let mut stmt = conn.prepare("SELECT book, added, title_key, author_key, published, series_key, series_index, cycle_key, cycle_index, rating FROM book_order").unwrap();
            stmt.query_map([], |r| Ok((r.get(0)?, (1..10).map(|i| r.get::<_, Option<Value>>(i)).collect::<Result<Vec<_>, _>>()?))).unwrap().map(Result::unwrap).collect()
        };
        // each part's books in their order, as SQLite compares values (NULL first, then numbers,
        // text, bytes), each column of the order one way or the other
        let column = |name: &str| ["added", "title_key", "author_key", "published", "series_key", "series_index", "cycle_key", "cycle_index", "rating"].iter().position(|c| *c == name);
        let compare = |a: &Option<Value>, b: &Option<Value>| -> std::cmp::Ordering {
            use rusqlite::types::Value::*;
            let rank = |v: &Option<Value>| match v {
                None | Some(Null) => 0,
                Some(Integer(_)) | Some(Real(_)) => 1,
                Some(Text(_)) => 2,
                Some(Blob(_)) => 3,
            };
            let number = |v: &Option<Value>| match v {
                Some(Integer(n)) => *n as f64,
                Some(Real(n)) => *n,
                _ => 0.0,
            };
            rank(a).cmp(&rank(b)).then_with(|| match (a, b) {
                (Some(Text(x)), Some(Text(y))) => x.cmp(y),
                (Some(Blob(x)), Some(Blob(y))) => x.cmp(y),
                _ => number(a).total_cmp(&number(b)),
            })
        };
        let mut walked = 0;
        for name in ORDERS {
            for descending in [false, true] {
                let mut expected: Vec<i64> = Vec::new();
                for part in ordered(name, descending).unwrap() {
                    // the plan: an index walked, nothing sorted but what is equal on the first column
                    let plan: Vec<String> = conn
                        .prepare(&format!("EXPLAIN QUERY PLAN SELECT o.book FROM book_order o WHERE {} ORDER BY {}", part.holds, part.order))
                        .unwrap()
                        .query_map([], |r| r.get::<_, String>(3))
                        .unwrap()
                        .map(Result::unwrap)
                        .collect();
                    let plan = plan.join(" / ");
                    assert!(plan.contains("USING INDEX order_") || plan.contains("USING COVERING INDEX order_"), "{name} {descending}: {plan}");
                    assert!(!plan.contains("TEMP B-TREE FOR ORDER BY"), "{name} {descending}: {plan}");
                    walked += 1;
                    // and the books, in the order it says
                    let terms: Vec<(Option<usize>, bool)> = part.order.split(", ").map(|t| (column(t.trim_start_matches("o.").trim_end_matches(" DESC")), t.ends_with(" DESC"))).collect();
                    let mut own: Vec<&(i64, Vec<Option<Value>>)> = facts
                        .iter()
                        .filter(|(_, v)| {
                            let held = |c: &str| !matches!(v[column(c).unwrap()], None | Some(Value::Null));
                            match part.holds {
                                "1" => true,
                                holds => {
                                    let (c, not_null) = holds.trim_start_matches("o.").split_once(" IS ").unwrap();
                                    held(c) == (not_null == "NOT NULL")
                                }
                            }
                        })
                        .collect();
                    own.sort_by(|(a, x), (b, y)| {
                        terms.iter().fold(std::cmp::Ordering::Equal, |so_far, (c, down)| {
                            so_far.then_with(|| {
                                let order = match c {
                                    Some(c) => compare(&x[*c], &y[*c]),
                                    None => a.cmp(b),
                                };
                                if *down { order.reverse() } else { order }
                            })
                        })
                    });
                    expected.extend(own.iter().map(|(id, _)| *id));
                }
                assert_eq!(in_order(&data, name, descending).unwrap(), expected, "{name} {descending}");
                assert_eq!(expected.len(), facts.len());
            }
        }
        assert!(walked >= 2 * ORDERS.len());
        // the wall's order of titles, read back: by title as sorted
        let books = index::load(&data).unwrap();
        let title = |id: &i64| books.iter().find(|b| b.id == *id).unwrap().sort.clone();
        let titles: Vec<String> = in_order(&data, "title", false).unwrap().iter().map(title).collect();
        assert_eq!(titles[..5], ["Colour of Magic, The", "Dépossédés, Les", "Good Omens", "Guards! Guards!", "Le Cœur cousu"]);
        assert!(in_order(&data, "shoe size", false).is_err());
        drop(conn);
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn the_filter_by_reader_is_asked_of_a_table() {
        let (tmp, library, data) = library("readers");
        let books = index::load(&data).unwrap();
        let uuid = |title: &str| books.iter().find(|b| b.title == title).unwrap().uuid.clone().unwrap();
        let readers = library.join(crate::device::shelf::READERS_DIR);
        fs::create_dir_all(&readers).unwrap();
        let remember = |key: &str, held: Vec<String>| {
            let known = crate::device::shelf::Remembered { key: key.into(), name: key.into(), books: held, ..Default::default() };
            fs::write(readers.join(format!("{key}.json")), serde_json::to_vec(&known).unwrap()).unwrap();
        };
        remember("kobo", vec![uuid("Mort"), uuid("The Hobbit"), "a book no longer in the library".into()]);
        remember("kindle", vec![uuid("The Hobbit")]);
        fs::write(readers.join("broken.json"), b"{").unwrap();
        let on = |key: &str| {
            let filters = Filters { reader: Some(key.into()), ..Default::default() };
            let by_id: std::collections::HashMap<i64, String> = index::load(&data).unwrap().into_iter().map(|b| (b.id, b.title)).collect();
            sorted(find(&data, Some(&library), "", &filters, 0).unwrap().ids.iter().map(|id| by_id[id].clone()).collect())
        };
        assert_eq!(on("kobo"), ["Mort", "The Hobbit"]);
        assert_eq!(on("kindle"), ["The Hobbit"]);
        assert_eq!(on(NO_READER), ["Le Cœur cousu", "Les Dépossédés", "指輪物語 旅の仲間"]);
        assert_eq!(on("a reader never seen"), Vec::<String>::new());
        let rows = || rusqlite::Connection::open(index::index_path(&data)).unwrap().query_row("SELECT count(*) FROM reader_books", [], |r| r.get::<_, i64>(0)).unwrap();
        assert_eq!(rows(), 4);
        // a reader plugged in again, holding another book: the table follows its file
        remember("kindle", vec![uuid("Les Dépossédés"), uuid("The Hobbit")]);
        assert_eq!(on("kindle"), ["Les Dépossédés", "The Hobbit"]);
        assert_eq!(rows(), 5);
        // with words, and with the index held by a write: the files are read, as before
        let filters = Filters { reader: Some("kobo".into()), ..Default::default() };
        assert_eq!(find(&data, Some(&library), "mort", &filters, 0).unwrap().ids.len(), 1);
        remember("kobo", vec![uuid("Mort")]);
        let holder = rusqlite::Connection::open(index::index_path(&data)).unwrap();
        holder.execute_batch("BEGIN IMMEDIATE; INSERT INTO meta (key, value) VALUES ('held', '1');").unwrap();
        assert_eq!(on("kobo"), ["Mort"]);
        holder.execute_batch("ROLLBACK;").unwrap();
        drop(holder);
        assert_eq!(on("kobo"), ["Mort"]);
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }
}
