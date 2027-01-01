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
use super::fields::{self, Kind};
use super::{index, marks, order};
use crate::calibre::Book;
use crate::error::{AppError, AppResult};
use rayon::prelude::*;
use rusqlite::types::Value;
use rusqlite::{Connection, params, params_from_iter};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

/// Changes when what is kept for searching does: the tables are then made again, and every card
/// is read again at the next scan (the books keep their numbers).
///
/// 2 (session 24): the labels' index holds the books (`labels_found`), and one letter has a
/// prefix index of its own.
/// 3 (session 26): the table's last columns have an order of their own (a series' or a cycle's
/// number alone, the languages, the tags, the formats), and the lists of series and authors an
/// index by size. Version 0.7 reads every card once from 0.6, whichever of these it meets.
/// 3 (on `main` the same day): the title, the authors and the series hold their words two by two
/// joined as well (`joined`): "leguin" finds "Le Guin".
/// 4: the two together; an index made by either is made again.
/// 5: a book may be in a series without a number: such books come after those that have one, the
/// oldest first (`series_place`), where an index made before had them all as the first.
/// 6: the fields of one's own (`fields.rs`): their words in a column of the search, their values
/// in `own_values` and among the labels.
pub(super) const SEARCH_VERSION: &str = "7";

/// How much a word found in each column weighs, in the order of the `search` table's columns.
const WEIGHTS: &str = "10.0, 6.0, 6.0, 3.0, 1.0, 1.0, 1.0, 0.5, 2.0";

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
             DROP TABLE IF EXISTS own_values;
             DROP TABLE IF EXISTS finished_days;
             DELETE FROM meta WHERE key IN ('counted', 'grouped', 'order_by', 'own_fields');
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
             series_place REAL,
             cycle TEXT,
             cycle_key BLOB,
             cycle_index REAL,
             published TEXT,
             year INTEGER,
             added TEXT,
             rating INTEGER,
             languages TEXT,
             languages_key BLOB,
             tags TEXT,
             tags_key BLOB,
             formats TEXT,
             formats_key BLOB
         );
         CREATE TABLE IF NOT EXISTS book_authors (book INTEGER NOT NULL, name TEXT NOT NULL, person TEXT NOT NULL DEFAULT '', alone INTEGER NOT NULL);",
    )?;
    // Who each name is (`person`) came after, and its rule may change: an index made before, or by
    // another rule, has it made again, and the rows of series and authors with it.
    let persons_by: Option<String> = conn.query_row("SELECT value FROM meta WHERE key = 'persons'", [], |r| r.get(0)).ok();
    if persons_by.as_deref() != Some(PERSONS_VERSION) {
        make_persons(conn)?;
    }
    conn.execute_batch(ORDER_INDEXES)?;
    // The series' rows came without their authors (an index made between sessions 23 and 24 of
    // version 0.7, never published): made again with them.
    if conn.prepare("SELECT 1 FROM series_rows LIMIT 0").is_ok() && conn.prepare("SELECT authors FROM series_rows LIMIT 0").is_err() {
        conn.execute_batch("DROP TABLE series_rows; DELETE FROM meta WHERE key = 'grouped';")?;
    }
    conn.execute_batch(
        "         -- each book's authors (an author once per book, as the book writes their name; `person`: who
         -- they are, see `person`; `alone`: the book has no other), found by book with who they are in
         -- the index: the authors of the books a field finds are read from it alone (see `named_in`; the
         -- index of the book alone, before it, sent each to the table)
         DROP INDEX IF EXISTS book_authors_book;
         DROP INDEX IF EXISTS book_authors_book_name;
         CREATE INDEX IF NOT EXISTS book_authors_book_person ON book_authors (book, person);
         -- the series and the authors, each a row kept as the books change (see `regroup`)
         CREATE TABLE IF NOT EXISTS series_rows (
             name TEXT PRIMARY KEY,
             key BLOB,
             books INTEGER NOT NULL,
             first_year INTEGER,
             last_year INTEGER,
             firsts TEXT NOT NULL,
             authors TEXT NOT NULL
         ) WITHOUT ROWID;
         CREATE INDEX IF NOT EXISTS series_rows_key ON series_rows (key);
         CREATE TABLE IF NOT EXISTS author_rows (
             person TEXT PRIMARY KEY,
             name TEXT NOT NULL,
             sort TEXT NOT NULL,
             key BLOB,
             books INTEGER NOT NULL,
             series INTEGER NOT NULL,
             first_year INTEGER,
             last_year INTEGER,
             firsts TEXT NOT NULL
         ) WITHOUT ROWID;
         -- (by name: an author's row is kept by who they are, so the index holds their name as well)
         DROP INDEX IF EXISTS author_rows_key;
         CREATE INDEX IF NOT EXISTS author_rows_name ON author_rows (key, name);
         -- (a page of the lists by size, the largest first, read from these: no row sorted)
         CREATE INDEX IF NOT EXISTS series_rows_size ON series_rows (books DESC, key, name);
         CREATE INDEX IF NOT EXISTS author_rows_size ON author_rows (books DESC, key, name);
         -- what each e-reader held when last seen, as the library remembers it (see `readers`)
         CREATE TABLE IF NOT EXISTS reader_books (reader TEXT NOT NULL, uuid TEXT NOT NULL, PRIMARY KEY (reader, uuid)) WITHOUT ROWID;
         -- (the readers of the books whose lines are asked, found by book: see `lines`)
         CREATE INDEX IF NOT EXISTS reader_books_uuid ON reader_books (uuid);
         CREATE TABLE IF NOT EXISTS labels (book INTEGER NOT NULL, kind TEXT NOT NULL, value TEXT NOT NULL);
         -- (the books of a label read from the index alone: two filters, a tag and a language,
         -- took 54 ms at 100,000 books through an index of (kind, value), 17 ms through this one)
         CREATE INDEX IF NOT EXISTS labels_found ON labels (kind, value, book);
         CREATE INDEX IF NOT EXISTS labels_book ON labels (book);
         -- a row for each value a book has in a field of one's own, what the field is ordered by
         -- (a number, yes or no as 1 or 0; a day; the beginning of a text) and its key of order;
         -- the texts and the values of lists are labels too, of the kind 'f:' and the field
         CREATE TABLE IF NOT EXISTS own_values (
             book INTEGER NOT NULL,
             field TEXT NOT NULL,
             number REAL,
             value TEXT,
             key BLOB,
             PRIMARY KEY (field, book)
         ) WITHOUT ROWID;
         CREATE INDEX IF NOT EXISTS own_values_book ON own_values (book);
         -- the days each book was read to its end: a row a day, none for a book that has none
         CREATE TABLE IF NOT EXISTS finished_days (book INTEGER NOT NULL, day TEXT NOT NULL, PRIMARY KEY (book, day)) WITHOUT ROWID;
         CREATE INDEX IF NOT EXISTS finished_days_day ON finished_days (day);
         -- ('1': one letter typed reads one list of books, not those of every word it begins; 35 ms
         -- at 100,000 books without it, 8 ms with it, the index 6 % larger)
         CREATE VIRTUAL TABLE IF NOT EXISTS search USING fts5(
             title, authors, series, tags, publisher, ids, formats, about, fields,
             content = '', contentless_delete = 1, tokenize = \"unicode61 remove_diacritics 2\", prefix = '1 2 3'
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
/// series' books by its name, an author's books by who they are (and the ways their name is
/// written). Each takes its books in an order
/// of its own, unlike the order they are written in: written book by book, at 100,000 books they
/// made a reading of the whole folder last 70 % longer. A reading that writes every book takes
/// them away first and makes them again at the end (`unindexed`, `indexed`).
const ORDER_INDEXES: &str = "
    CREATE INDEX IF NOT EXISTS order_added ON book_order (added, book);
    CREATE INDEX IF NOT EXISTS order_title ON book_order (title_key, author_key, book);
    CREATE INDEX IF NOT EXISTS order_author ON book_order (author_key, series_key, series_place, title_key, book);
    CREATE INDEX IF NOT EXISTS order_published ON book_order (published, title_key, book);
    CREATE INDEX IF NOT EXISTS order_series ON book_order (series_key, series_place, title_key, book);
    CREATE INDEX IF NOT EXISTS order_cycle ON book_order (cycle_key, cycle_index, series_place, title_key, book);
    CREATE INDEX IF NOT EXISTS order_rating ON book_order (rating, author_key, series_key, series_place, title_key, book);
    CREATE INDEX IF NOT EXISTS order_series_index ON book_order (series_index, series_key, title_key, book);
    CREATE INDEX IF NOT EXISTS order_cycle_index ON book_order (cycle_index, cycle_key, series_place, title_key, book);
    CREATE INDEX IF NOT EXISTS order_languages ON book_order (languages_key, author_key, series_key, series_place, title_key, book);
    CREATE INDEX IF NOT EXISTS order_tags ON book_order (tags_key, author_key, series_key, series_place, title_key, book);
    CREATE INDEX IF NOT EXISTS order_formats ON book_order (formats_key, author_key, series_key, series_place, title_key, book);
    CREATE INDEX IF NOT EXISTS order_in_series ON book_order (series, series_place, title_key, book);
    CREATE INDEX IF NOT EXISTS order_in_cycle ON book_order (cycle);
    CREATE INDEX IF NOT EXISTS book_authors_person ON book_authors (person, name);";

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

/// Orders the index in the language a question names, when it can do so now: a question does
/// not wait for a reading of the folder to end (it would wait 20 s for the lock), it is answered
/// in the order the index has, and the next question orders it.
fn ordered_in(data: &Path, language: Option<&str>) {
    let Some(language) = language.filter(|l| !l.is_empty()) else { return };
    let Ok(conn) = index::open(data) else { return };
    let (now, made_by) = order_made(&conn);
    if now == language && made_by.as_deref() == Some(order::VERSION) {
        return;
    }
    if conn.busy_timeout(std::time::Duration::ZERO).is_err() {
        return;
    }
    let made = conn.execute_batch("BEGIN IMMEDIATE").is_ok() && rekey(&conn, language).is_ok() && conn.execute_batch("COMMIT").is_ok();
    if !made {
        let _ = conn.execute_batch("ROLLBACK");
    }
    let _ = conn.busy_timeout(std::time::Duration::from_secs(20));
}

/// The columns of `book_order` that have a key of order, each with its key's column.
const KEYED: [(&str, &str); 7] =
    [("title_sort", "title_key"), ("author_sort", "author_key"), ("series", "series_key"), ("cycle", "cycle_key"), ("languages", "languages_key"), ("tags", "tags_key"), ("formats", "formats_key")];

/// Makes every key of order again, in this language: the books', the series' and the authors'.
fn rekey(conn: &Connection, language: &str) -> AppResult<()> {
    // (each book, and the names its keys are made of, in the order of `KEYED`)
    let names = KEYED.iter().map(|(name, _)| *name).collect::<Vec<_>>().join(", ");
    let books: Vec<(i64, Vec<Option<String>>)> = conn
        .prepare(&format!("SELECT book, {names} FROM book_order"))?
        .query_map([], |r| Ok((r.get(0)?, (1..=KEYED.len()).map(|i| r.get(i)).collect::<Result<Vec<Option<String>>, _>>()?)))?
        .collect::<Result<_, _>>()?;
    let keys = order::Keys::new(language);
    let made: Vec<(i64, Vec<Option<Vec<u8>>>)> = books.par_iter().map(|(book, names)| (*book, names.iter().map(|name| name.as_deref().map(|n| keys.key(n))).collect())).collect();
    // (every row changes in every index of order: they are made again after, as by a reading)
    unindexed(conn)?;
    {
        let set = KEYED.iter().enumerate().map(|(i, (_, key))| format!("{key} = ?{}", i + 2)).collect::<Vec<_>>().join(", ");
        let mut stmt = conn.prepare(&format!("UPDATE book_order SET {set} WHERE book = ?1"))?;
        for (book, made) in made {
            let mut values: Vec<Value> = vec![book.into()];
            values.extend(made.into_iter().map(|key| key.map_or(Value::Null, Value::Blob)));
            stmt.execute(params_from_iter(values))?;
        }
    }
    indexed(conn)?;
    for (table, row, column) in [("series_rows", "name", "name"), ("author_rows", "person", "sort")] {
        let names: Vec<(String, String)> = conn.prepare(&format!("SELECT {row}, {column} FROM {table}"))?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        let mut stmt = conn.prepare(&format!("UPDATE {table} SET key = ?2 WHERE {row} = ?1"))?;
        for (name, sorted_by) in names {
            stmt.execute(params![name, keys.key(&sorted_by)])?;
        }
    }
    let own: Vec<(String, i64, String)> =
        conn.prepare("SELECT field, book, value FROM own_values WHERE value IS NOT NULL")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?;
    let own: Vec<(String, i64, Vec<u8>)> = own.into_par_iter().map(|(field, book, value)| (field, book, keys.key(&value))).collect();
    let mut stmt = conn.prepare("UPDATE own_values SET key = ?3 WHERE field = ?1 AND book = ?2")?;
    for (field, book, key) in own {
        stmt.execute(params![field, book, key])?;
    }
    conn.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('order', ?1)", [language])?;
    conn.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('order_by', ?1)", [order::VERSION])?;
    Ok(())
}

/// Where a book of a series stands in it (`series_place`): at its number; one without a number
/// after every one that has a number, the oldest first and those without a date last. A column of
/// its own, so that the orders still walk an index: what is absent comes first in SQLite's
/// (`seriesPlace` in `src/questions.ts` is the same).
pub fn series_place(index: Option<f64>, published: Option<&str>) -> f64 {
    index.unwrap_or_else(|| {
        // ("1961" and "1961-05" are dates too: the first day there is in them)
        let day: String = published.unwrap_or("").chars().filter(char::is_ascii_digit).take(8).collect();
        UNNUMBERED + if day.len() >= 4 { format!("{day:0<8}").parse().unwrap_or(NO_DAY) } else { NO_DAY }
    })
}

/// Above every number a series gives a book.
const UNNUMBERED: f64 = 1e12;
/// The day of a book without a date, after every day there is.
const NO_DAY: f64 = 99_999_999.0;

/// One part of a list in order: the books it holds (a condition on `book_order o`) and their
/// order. The filters, on `facts f`, join it by its number (`f.book = o.book`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ordered {
    pub holds: &'static str,
    pub order: String,
}

/// The orders a list of books can be in, by name: those of the Library's wall (`added`, `title`,
/// `author`, `published`), of the table's columns (and `series`, `cycle`, `rating`,
/// `seriesIndex`, `cycleIndex`, `languages`, `tags`, `formats`), and an author's books in the
/// order they are read (`reading`: their series together, each in its order, then the books on
/// their own, the oldest first).
pub const ORDERS: [&str; 13] = ["added", "title", "author", "published", "series", "cycle", "rating", "seriesIndex", "cycleIndex", "languages", "tags", "formats", "reading"];

/// The orders whose books are always put in order by SQLite, never walked through an index: an
/// author's books (`reading`) are asked with the author's name, a few books found by number.
const SORTED_ONLY: [&str; 1] = ["reading"];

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
        "author" => vec![part("1", format!("o.author_key{way}, o.series_key, o.series_place, o.title_key, o.book"))],
        "published" => vec![part("o.published IS NOT NULL", format!("o.published{way}, o.title_key, o.book")), part("o.published IS NULL", "o.title_key, o.book".into())],
        "series" => {
            vec![part("o.series_key IS NOT NULL", format!("o.series_key{way}, o.series_place, o.title_key, o.book")), part("o.series_key IS NULL", "o.series_place, o.title_key, o.book".into())]
        }
        "cycle" => vec![
            part("o.cycle_key IS NOT NULL", format!("o.cycle_key{way}, o.cycle_index, o.series_place, o.title_key, o.book")),
            part("o.cycle_key IS NULL", "o.cycle_index, o.series_place, o.title_key, o.book".into()),
        ],
        "rating" => vec![
            part("o.rating IS NOT NULL", format!("o.rating{way}, o.author_key, o.series_key, o.series_place, o.title_key, o.book")),
            part("o.rating IS NULL", "o.author_key, o.series_key, o.series_place, o.title_key, o.book".into()),
        ],
        // (a series' number alone: then by series, then title, as the table did)
        "seriesIndex" => {
            vec![part("o.series_index IS NOT NULL", format!("o.series_index{way}, o.series_key, o.title_key, o.book")), part("o.series_index IS NULL", "o.series_key, o.title_key, o.book".into())]
        }
        "cycleIndex" => vec![
            part("o.cycle_index IS NOT NULL", format!("o.cycle_index{way}, o.cycle_key, o.series_place, o.title_key, o.book")),
            part("o.cycle_index IS NULL", "o.cycle_key, o.series_place, o.title_key, o.book".into()),
        ],
        "languages" => vec![
            part("o.languages_key IS NOT NULL", format!("o.languages_key{way}, o.author_key, o.series_key, o.series_place, o.title_key, o.book")),
            part("o.languages_key IS NULL", "o.author_key, o.series_key, o.series_place, o.title_key, o.book".into()),
        ],
        "tags" => vec![
            part("o.tags_key IS NOT NULL", format!("o.tags_key{way}, o.author_key, o.series_key, o.series_place, o.title_key, o.book")),
            part("o.tags_key IS NULL", "o.author_key, o.series_key, o.series_place, o.title_key, o.book".into()),
        ],
        "formats" => vec![
            part("o.formats_key IS NOT NULL", format!("o.formats_key{way}, o.author_key, o.series_key, o.series_place, o.title_key, o.book")),
            part("o.formats_key IS NULL", "o.author_key, o.series_key, o.series_place, o.title_key, o.book".into()),
        ],
        // (one way only: an author's page has no other)
        "reading" => vec![part("1", "o.series_key IS NULL, o.series_key, o.series_place, coalesce(o.published, '9999'), o.title_key, o.book".into())],
        _ => return None,
    })
}

/// Every book's number, in an order: what a list with no word nor filter shows.
pub fn in_order(data: &Path, name: &str, descending: bool) -> AppResult<Vec<i64>> {
    let conn = index::open(data)?;
    let parts = ordered(name, descending).ok_or_else(|| AppError::new("unknownOrder", name))?;
    walk(&conn, &parts, |_| true)
}

// ---------------------------------------------------------------- Series and authors

/// Changes when `person` does: the index then makes every author's again (`make_persons`).
const PERSONS_VERSION: &str = "letters";

/// Who an author is, whatever way their name is written: its letters and digits alone, in lower
/// case and without accents, as the search folds them. "Ursula K. le Guin", "Ursula K. Le Guin",
/// "Ursula K Le Guin" and "Ursula K. LeGuin" are one author; so are "R.A. Salvatore" and
/// "R. A. Salvatore", "Jean-Jacques" and "Jean Jacques", "Stanisław" and "Stanislaw". One row in
/// the list of authors, one place among a series' authors (`personOf` in `src/library.ts` is the
/// same). The price: a short first name and initials are one ("Ed Greenwood", "E. D.
/// Greenwood"). Not done: the order of the names ("Martin, George R. R."), where a comma can as
/// well part two people ("R. A. Salvatore, Margaret Weis"); "To organize" mends those.
pub fn person(name: &str) -> String {
    let letters: String = fold(name).chars().filter(|c| c.is_alphanumeric()).collect();
    // (a name of nothing but signs is itself)
    if letters.is_empty() { name.to_lowercase() } else { letters }
}

/// A book's authors, each once, with who they are: an author the book names twice, in whatever
/// way, is named as it names them first.
fn persons(authors: &[String]) -> Vec<(&str, String)> {
    let mut seen = BTreeSet::new();
    authors.iter().map(|name| (name.as_str(), person(name))).filter(|(_, person)| seen.insert(person.clone())).collect()
}

/// Makes who each author is (`person`) again, from the names the index holds, for an index made
/// before the column (it is given it) or by another rule; the rows of series and authors, which
/// stand on it, are made again (`prepare` does, finding none). No card is read again. In one
/// write: an index is never left with the column half made.
fn make_persons(conn: &Connection) -> AppResult<()> {
    let tx = conn.unchecked_transaction()?;
    if tx.prepare("SELECT person FROM book_authors LIMIT 0").is_err() {
        tx.execute_batch("ALTER TABLE book_authors ADD COLUMN person TEXT NOT NULL DEFAULT '';")?;
    }
    let names: Vec<String> = tx.prepare("SELECT DISTINCT name FROM book_authors")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    {
        let mut put = tx.prepare("UPDATE book_authors SET person = ?2 WHERE name = ?1")?;
        for name in names {
            put.execute(params![name, person(&name)])?;
        }
    }
    tx.execute_batch(
        "-- (a book that named one author in two ways has them once)
         DELETE FROM book_authors WHERE rowid NOT IN (SELECT min(rowid) FROM book_authors GROUP BY book, person);
         DROP INDEX IF EXISTS book_authors_name;
         DROP TABLE IF EXISTS series_rows;
         DROP TABLE IF EXISTS author_rows;
         DELETE FROM meta WHERE key = 'grouped';",
    )?;
    tx.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('persons', ?1)", [PERSONS_VERSION])?;
    tx.commit()?;
    Ok(())
}

/// The series and the authors (who they are, see `person`) one book is in, as the index holds it now.
fn groups_of(conn: &Connection, id: i64) -> AppResult<(BTreeSet<String>, BTreeSet<String>)> {
    let series: BTreeSet<String> = conn.prepare_cached("SELECT series FROM book_order WHERE book = ?1 AND series IS NOT NULL")?.query_map([id], |r| r.get(0))?.collect::<Result<_, _>>()?;
    let authors: BTreeSet<String> = conn.prepare_cached("SELECT person FROM book_authors WHERE book = ?1")?.query_map([id], |r| r.get(0))?.collect::<Result<_, _>>()?;
    Ok((series, authors))
}

/// What the rows of some series hold, from their books (`{which}`: `series = ?1`, one series by
/// its name; or `1`, every series). Its authors: the three with the most books in it, those with
/// as many in the order of the first book of theirs (the window shows two, and "…" for more);
/// each under the name their row has (`author_rows`, made before the series').
fn series_rows(which: &str) -> String {
    format!(
        "SELECT series, min(series_key), count(*), min(year), max(year),
             (SELECT json_group_array(book) FROM (SELECT o.book FROM book_order o WHERE o.series = f.series ORDER BY o.series_place, o.title_key, o.book LIMIT 3)),
             (SELECT json_group_array(name) FROM (SELECT r.name FROM book_order o JOIN book_authors a ON a.book = o.book JOIN author_rows r ON r.person = a.person WHERE o.series = f.series
                 GROUP BY a.person ORDER BY count(*) DESC, min(o.series_place), r.name LIMIT 3))
         FROM book_order f WHERE series IS NOT NULL AND {which} GROUP BY series"
    )
}

/// What the rows of some authors hold, but their keys (`{which}`: `a.person = ?1`, one author; or
/// `1`, every author). An author's name: as the most of their books write it, the first in plain
/// order of those as many books write. How an author is filed: as a book of theirs alone files
/// them, the one with the highest number.
fn author_rows(which: &str) -> String {
    format!(
        "SELECT a.person, (SELECT b.name FROM book_authors b WHERE b.person = a.person GROUP BY b.name ORDER BY count(*) DESC, b.name LIMIT 1),
             count(*), count(DISTINCT f.series), min(f.year), max(f.year),
             (SELECT s.author_sort FROM book_authors b JOIN book_order s ON s.book = b.book WHERE b.person = a.person AND b.alone AND s.author_sort <> '' ORDER BY b.book DESC LIMIT 1),
             (SELECT json_group_array(book) FROM (SELECT o.book FROM book_authors b JOIN book_order o ON o.book = b.book WHERE b.person = a.person
                 ORDER BY o.series IS NULL, o.series_key, o.series_place, coalesce(o.published, '9999'), o.title_key, o.book LIMIT 3))
         FROM book_authors a JOIN book_order f ON f.book = a.book WHERE {which} GROUP BY a.person"
    )
}

/// Makes again the rows of these series and authors (who they are, see `person`) from their
/// books (`None`: every one), after some books changed: a series or an author with no book left
/// has no row. The authors first: a series names its authors as their rows do, and the series of
/// an author whose name is now written another way are made again with the others.
fn regroup(conn: &Connection, series: Option<&BTreeSet<String>>, authors: Option<&BTreeSet<String>>) -> AppResult<()> {
    // (one statement for a name, another for all: a condition that can be either is not walked
    // through an index)
    let names = |set: Option<&BTreeSet<String>>| -> Vec<Option<String>> { set.map_or(vec![None], |set| set.iter().cloned().map(Some).collect()) };
    let mut series = series.cloned();
    let keys = keys(conn);
    type Row = (String, String, i64, i64, Option<i64>, Option<i64>, Option<String>, String);
    for person in names(authors) {
        let (gone, which) = if person.is_some() { ("DELETE FROM author_rows WHERE person = ?1", "a.person = ?1") } else { ("DELETE FROM author_rows WHERE ?1 IS NULL", "?1 IS NULL") };
        let was: Option<String> = match &person {
            Some(person) => conn.prepare_cached("SELECT name FROM author_rows WHERE person = ?1")?.query_row([person], |r| r.get(0)).ok(),
            None => None,
        };
        conn.prepare_cached(gone)?.execute([&person])?;
        let rows: Vec<Row> = conn
            .prepare_cached(&author_rows(which))?
            .query_map([&person], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?)))?
            .collect::<Result<_, _>>()?;
        if let (Some(person), Some(series)) = (&person, series.as_mut())
            && was.as_deref() != rows.first().map(|row| row.1.as_str())
        {
            let theirs = conn
                .prepare_cached("SELECT DISTINCT o.series FROM book_authors a JOIN book_order o ON o.book = a.book WHERE a.person = ?1 AND o.series IS NOT NULL")?
                .query_map([person], |r| r.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()?;
            series.extend(theirs);
        }
        let made: Vec<(String, Vec<u8>)> = rows
            .par_iter()
            .map(|row| {
                let sort = row.6.clone().unwrap_or_else(|| order::last_name_first(&row.1));
                let key = keys.key(&sort);
                (sort, key)
            })
            .collect();
        let mut put = conn.prepare_cached("INSERT INTO author_rows (person, name, sort, key, books, series, first_year, last_year, firsts) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)")?;
        for ((person, name, books, series, first, last, _, firsts), (sort, key)) in rows.into_iter().zip(made) {
            put.execute(params![person, name, sort, key, books, series, first, last, firsts])?;
        }
    }
    for name in names(series.as_ref()) {
        let (gone, which) = if name.is_some() { ("DELETE FROM series_rows WHERE name = ?1", "series = ?1") } else { ("DELETE FROM series_rows WHERE ?1 IS NULL", "?1 IS NULL") };
        conn.prepare_cached(gone)?.execute([&name])?;
        conn.prepare_cached(&format!("INSERT INTO series_rows (name, key, books, first_year, last_year, firsts, authors) {}", series_rows(which)))?.execute([&name])?;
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
             UNION ALL SELECT 'all', 'aside' FROM facts WHERE book = ?1 AND read IS 'aside'
             UNION ALL SELECT 'all', 'organized' FROM facts WHERE book = ?1 AND organized
         ) WHERE true
         ON CONFLICT (kind, value) DO UPDATE SET books = books + excluded.books",
    )?
    .execute(params![id, delta])?;
    Ok(())
}

/// Puts these marks in the place of those kept of one book: what the filters and the lists go by.
/// (Its words, its series and its authors are not of anyone's reading.) The counts are to be made
/// again after: `recount_marks`.
pub(super) fn mark(conn: &Connection, id: i64, read: Option<&str>, rating: Option<i64>, days: &[String]) -> AppResult<()> {
    conn.prepare_cached("UPDATE facts SET read = ?2, rating = ?3 WHERE book = ?1")?.execute(params![id, read, rating])?;
    conn.prepare_cached("UPDATE book_order SET rating = ?2 WHERE book = ?1")?.execute(params![id, rating])?;
    conn.prepare_cached("DELETE FROM finished_days WHERE book = ?1")?.execute([id])?;
    let mut finished = conn.prepare_cached("INSERT INTO finished_days (book, day) VALUES (?1, ?2)")?;
    for day in days {
        finished.execute(params![id, day])?;
    }
    Ok(())
}

/// Makes the counts of the marks again from every book (see `mark`).
pub(super) fn recount_marks(conn: &Connection) -> AppResult<()> {
    conn.execute_batch(
        "DELETE FROM facet_counts WHERE kind = 'all' AND value IN ('rated', 'read', 'reading', 'aside');
         INSERT INTO facet_counts (kind, value, books)
             SELECT 'all', 'rated', count(*) FROM facts WHERE rating IS NOT NULL
             UNION ALL SELECT 'all', 'read', count(*) FROM facts WHERE read IS 'read'
             UNION ALL SELECT 'all', 'reading', count(*) FROM facts WHERE read IS 'reading'
             UNION ALL SELECT 'all', 'aside', count(*) FROM facts WHERE read IS 'aside';",
    )?;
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
             UNION ALL SELECT 'all', 'aside', count(*) FROM facts WHERE read IS 'aside'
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
         DELETE FROM book_authors; DELETE FROM series_rows; DELETE FROM author_rows;
         DELETE FROM own_values; DELETE FROM finished_days; DELETE FROM meta WHERE key = 'own_fields';",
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
    conn.prepare_cached("DELETE FROM own_values WHERE book = ?1")?.execute([id])?;
    conn.prepare_cached("DELETE FROM finished_days WHERE book = ?1")?.execute([id])?;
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
        "DELETE FROM own_values WHERE book NOT IN (SELECT id FROM books)",
        "DELETE FROM finished_days WHERE book NOT IN (SELECT id FROM books)",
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

/// Writes the words of one book, for the search: its row is gone (`remove`).
fn write_words(conn: &Connection, id: i64, card: &Card, book: &Book) -> AppResult<()> {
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
    conn.prepare_cached("INSERT INTO search (rowid, title, authors, series, tags, publisher, ids, formats, about, fields) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)")?.execute(params![
        id,
        with_joined(&[card.title.as_str()]),
        with_joined(&book.authors.iter().map(String::as_str).collect::<Vec<_>>()),
        with_joined(&series),
        fold(&card.tags.join(" ; ")),
        fold(card.publisher.as_deref().unwrap_or("")),
        fold(&ids.join(" ")),
        fold(&book.formats.join(" ")),
        fold(&index::about(card)),
        own_words(conn, card),
    ])?;
    Ok(())
}

/// Keeps what the search needs of one book: its words, what the filters go by, and what its lists
/// are ordered and grouped on (with `Counts::Now`, its series' and authors' rows follow).
pub(super) fn write(conn: &Connection, id: i64, card: &Card, book: &Book, counts: Counts) -> AppResult<()> {
    let was = if counts == Counts::Now { Some(groups_of(conn, id)?) } else { None };
    remove(conn, id, counts)?;
    write_words(conn, id, card, book)?;
    let publisher = card.publisher.as_deref().map(str::trim).filter(|p| !p.is_empty());
    let year = card.published.as_deref().and_then(|d| d.get(..4)).and_then(|y| y.parse::<i64>().ok());
    // what the lists are ordered on, as the window takes it from the book (`src/table.ts`)
    let keys = keys(conn);
    let title = if book.sort.is_empty() { book.title.clone() } else { book.sort.clone() };
    let author = if book.author_sort.is_empty() { book.authors.join(" & ") } else { book.author_sort.clone() };
    let in_series = named(book.series.as_deref());
    let cycle = book.custom_series.first().filter(|c| !c.value.is_empty());
    // (the table's columns of languages, tags and formats, as it shows them: nothing when empty)
    let joined = |list: &[String], with: &str| Some(list.join(with)).filter(|text| !text.is_empty());
    let (languages, tags, formats) = (joined(&book.languages, " "), joined(&book.tags, ", "), joined(&book.formats, " "));
    conn.prepare_cached("INSERT INTO facts (book, publisher, year, added, rating, read, organized) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)")?
        .execute(params![id, publisher, year, card.added, book.rating, book.read, book.organized])?;
    conn.prepare_cached(
        "INSERT INTO book_order (book, title_sort, title_key, author_sort, author_key, series, series_key, series_index, series_place, cycle, cycle_key, cycle_index, published, year, added, rating,
                                 languages, languages_key, tags, tags_key, formats, formats_key)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22)",
    )?
    .execute(params![
        id,
        title,
        keys.key(&title),
        author,
        keys.key(&author),
        in_series,
        in_series.map(|s| keys.key(s)),
        in_series.and(book.series_index),
        in_series.map(|_| series_place(book.series_index, book.pubdate.as_deref())),
        cycle.map(|c| c.value.as_str()),
        cycle.map(|c| keys.key(&c.value)),
        cycle.and_then(|c| c.index),
        named(book.pubdate.as_deref()),
        year,
        named(card.added.as_deref()),
        book.rating,
        languages,
        languages.as_deref().map(|l| keys.key(l)),
        tags,
        tags.as_deref().map(|t| keys.key(t)),
        formats,
        formats.as_deref().map(|f| keys.key(f)),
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
    if !card.fields.is_empty() {
        let mut own = conn.prepare_cached("INSERT OR REPLACE INTO own_values (book, field, number, value, key) VALUES (?1, ?2, ?3, ?4, ?5)")?;
        for (field, value) in &card.fields {
            let kind = own_kind(field);
            for value in own_labels(value) {
                label.execute(params![id, kind, value])?;
            }
            let Some((number, text)) = own_order(value) else { continue };
            own.execute(params![id, field, number, text, text.as_deref().map(|text| keys.key(text))])?;
        }
    }
    if !card.finished.is_empty() {
        let mut finished = conn.prepare_cached("INSERT INTO finished_days (book, day) VALUES (?1, ?2)")?;
        for day in marks::days(card) {
            finished.execute(params![id, day])?;
        }
    }
    // (an author named twice on one book has it once, as in the window)
    let alone = book.authors.len() == 1;
    let mut author = conn.prepare_cached("INSERT INTO book_authors (book, name, person, alone) VALUES (?1, ?2, ?3, ?4)")?;
    for (name, person) in persons(&book.authors) {
        author.execute(params![id, name, person, alone])?;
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

// ---------------------------------------------------------------- Fields of one's own

/// The kind of the labels that are the values of a field of one's own.
fn own_kind(field: &str) -> String {
    format!("f:{field}")
}

/// The labels a value is found by: a text, each of a list, yes or no. A number has none.
fn own_labels(value: &serde_json::Value) -> BTreeSet<String> {
    use serde_json::Value;
    let texts: Vec<&str> = match value {
        Value::String(text) => vec![text],
        Value::Array(values) => values.iter().filter_map(Value::as_str).collect(),
        Value::Bool(yes) => vec![if *yes { "yes" } else { "no" }],
        _ => vec![],
    };
    texts.into_iter().map(str::trim).filter(|text| !text.is_empty()).map(str::to_string).collect()
}

/// How many letters of a text its order is made of.
const ORDERED_BY: usize = 100;

/// What a value is ordered by: a number, or a text; None for what is no value.
fn own_order(value: &serde_json::Value) -> Option<(Option<f64>, Option<String>)> {
    use serde_json::Value;
    let text = |text: &str| Some(text.trim().chars().take(ORDERED_BY).collect::<String>()).filter(|text| !text.is_empty()).map(|text| (None, Some(text)));
    match value {
        Value::Number(number) => number.as_f64().map(|n| (Some(n), None)),
        Value::Bool(yes) => Some((Some(f64::from(u8::from(*yes))), None)),
        Value::String(value) => text(value),
        Value::Array(values) => text(&values.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", ")),
        _ => None,
    }
}

/// The library's fields as the index knows them, kept in `meta` as `own_fields` (nothing for a
/// library that never had one).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
struct OwnFields {
    /// The fields shown, each with its kind.
    live: BTreeMap<String, String>,
    /// Those that came or went since their books' words were written: `say_again` writes them.
    again: BTreeSet<String>,
    /// Raised at each change, so that what changes while the words are written is seen.
    turn: u64,
}

fn own_known(conn: &Connection) -> OwnFields {
    conn.prepare_cached("SELECT value FROM meta WHERE key = 'own_fields'")
        .and_then(|mut stmt| stmt.query_row([], |r| r.get::<_, String>(0)))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn know_own(conn: &Connection, known: &OwnFields) -> AppResult<()> {
    let text = serde_json::to_string(known).map_err(|e| AppError::new("internal", e))?;
    conn.execute("INSERT OR REPLACE INTO meta (key, value) VALUES ('own_fields', ?1)", [text])?;
    Ok(())
}

/// Whether the index knows these fields already as they are, with no words left to write.
pub(super) fn fields_known(conn: &Connection, fields: &[fields::Field]) -> bool {
    let known = own_known(conn);
    known.again.is_empty() && known.live == live(fields)
}

fn live(fields: &[fields::Field]) -> BTreeMap<String, String> {
    fields.iter().map(|field| (field.id.clone(), field.kind.name().to_string())).collect()
}

/// Tells the index which fields the library has now. The books that have a value in one that came
/// or went are to have their words written again (`say_again`). In a write of the caller's.
pub(super) fn fields_are(conn: &Connection, fields: &[fields::Field]) -> AppResult<()> {
    let mut known = own_known(conn);
    let now = live(fields);
    if known.live == now {
        return Ok(());
    }
    let mut valued = conn.prepare_cached("SELECT 1 FROM own_values WHERE field = ?1 LIMIT 1")?;
    for (id, kind) in known.live.iter().filter(|(id, _)| !now.contains_key(*id)).chain(now.iter().filter(|(id, _)| !known.live.contains_key(*id))) {
        if in_words(kind) && valued.exists([id])? {
            known.again.insert(id.clone());
        }
    }
    known.live = now;
    known.turn += 1;
    know_own(conn, &known)
}

/// Whether the values of a field of this kind are found by a word typed anywhere.
fn in_words(kind: &str) -> bool {
    [Kind::Text, Kind::List, Kind::Choice].iter().any(|k| k.name() == kind)
}

/// The words of a card's own fields, folded, for the search: of those the library shows, a field
/// removed being found no more.
fn own_words(conn: &Connection, card: &Card) -> String {
    if card.fields.is_empty() {
        return String::new();
    }
    let live = own_known(conn).live;
    let texts: Vec<String> = card.fields.iter().filter(|(id, _)| live.get(*id).is_some_and(|kind| in_words(kind))).flat_map(|(_, value)| own_labels(value)).collect();
    fold(&texts.join(" ; "))
}

/// How many books `say_again` writes at once: the index is let go between.
const SAID_AT_ONCE: usize = 200;

/// Writes again the words of the books that have a value in a field that came or went
/// (`fields_are`), from their cards. A card that cannot be read now keeps its words until it is.
pub(super) fn say_again(library: &Path, conn: &mut Connection) -> AppResult<()> {
    loop {
        let known = own_known(conn);
        if known.again.is_empty() {
            return Ok(());
        }
        let ids = serde_json::to_string(&known.again).map_err(|e| AppError::new("internal", e))?;
        let mut last = i64::MIN;
        loop {
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let books: Vec<(i64, String, String)> = tx
                .prepare_cached(
                    "SELECT b.id, b.folder, b.view FROM books b WHERE b.id > ?2 AND b.id IN (SELECT v.book FROM own_values v WHERE v.field IN (SELECT value FROM json_each(?1))) ORDER BY b.id LIMIT ?3",
                )?
                .query_map(params![ids, last, SAID_AT_ONCE as i64], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .collect::<Result<_, _>>()?;
            let read: Vec<(i64, Card, Book)> = books.par_iter().filter_map(|(id, folder, view)| Some((*id, Card::read(&library.join(folder)).ok()?, serde_json::from_str(view).ok()?))).collect();
            for (id, card, book) in &read {
                tx.prepare_cached("DELETE FROM search WHERE rowid = ?1")?.execute([id])?;
                write_words(&tx, *id, card, book)?;
            }
            tx.commit()?;
            match books.last() {
                Some((id, _, _)) if books.len() == SAID_AT_ONCE => last = *id,
                _ => break,
            }
        }
        // (a field that came or went meanwhile: again)
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let mut now = own_known(&tx);
        if now.turn == known.turn {
            now.again.clear();
            know_own(&tx, &now)?;
        }
        tx.commit()?;
    }
}

/// How many books have a value in a field.
pub fn field_books(data: &Path, field: &str) -> AppResult<usize> {
    let conn = index::open(data)?;
    if stale(&conn) {
        return Err(AppError::new("searchNotReady", ""));
    }
    Ok(conn.query_row("SELECT count(*) FROM own_values WHERE field = ?1", [field], |r| r.get::<_, i64>(0))? as usize)
}

/// The fields the words typed may name: asked of the library's file only when something typed
/// before a colon is no word of Armarius's own, or has the `#` that says so.
fn own_named(library: Option<&Path>, query: &str) -> Vec<fields::Field> {
    let asks = pieces(query).iter().any(|piece| piece.field.as_deref().is_some_and(|name| name.starts_with('#') || field(name).is_none()));
    match library {
        Some(library) if asks => fields::list(library).unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// The field of one's own a name typed before a colon says: one of Armarius's own words is not
/// one, unless `#` stands before it.
fn own_field<'a>(own: &'a [fields::Field], name: &str) -> Option<&'a fields::Field> {
    let (name, said) = name.strip_prefix('#').map_or((name, false), |name| (name, true));
    if name.is_empty() || (!said && field(name).is_some()) {
        return None;
    }
    let key = fields::key(name);
    own.iter().find(|field| fields::key(&field.name) == key)
}

/// The books that have a value in the field, or that have none.
fn own_filled(field: &str, filled: bool) -> Sql {
    (format!("f.book {} (SELECT v.book FROM own_values v WHERE v.field = ?)", if filled { "IN" } else { "NOT IN" }), vec![field.to_string().into()])
}

/// The books whose value in the field holds these comparisons (an operator and what it compares
/// with), on its column of `own_values`.
fn own_between(field: &str, column: &str, bounds: Vec<(&str, Value)>) -> Sql {
    let mut args: Vec<Value> = vec![field.to_string().into()];
    let mut text = "f.book IN (SELECT v.book FROM own_values v WHERE v.field = ?".to_string();
    for (operator, value) in bounds {
        text.push_str(&format!(" AND v.{column} {operator} ?"));
        args.push(value);
    }
    text.push(')');
    (text, args)
}

/// A year, a month or a day: "2026", "2026-11", "2026-11-23".
fn is_period(value: &str) -> bool {
    matches!(value.len(), 4 | 7 | 10) && value.char_indices().all(|(at, c)| if matches!(at, 4 | 7) { c == '-' } else { c.is_ascii_digit() })
}

/// The first and the last day of a period, as `own_values` compares them.
fn period(value: &str) -> Option<(Value, Value)> {
    let value = value.trim();
    is_period(value).then(|| (value.to_string().into(), format!("{value}~").into()))
}

/// What a field of one's own and the value typed after it ask of a book; None when the value
/// means nothing for its kind.
fn own_condition(conn: &Connection, field: &fields::Field, piece: &Piece) -> AppResult<Option<Sql>> {
    let id = field.id.as_str();
    let value = piece.value.trim();
    match (field.kind, fold(value).trim()) {
        (Kind::Number | Kind::Date | Kind::YesNo, "none") => return Ok(Some(own_filled(id, false))),
        (Kind::Number | Kind::Date | Kind::YesNo, "any") => return Ok(Some(own_filled(id, true))),
        _ => {}
    }
    Ok(match field.kind {
        Kind::YesNo => yes_no(value).map(|yes| labelled(&own_kind(id), &[if yes { "yes" } else { "no" }.to_string()])),
        Kind::Number => {
            let number = |text: &str| comparison(text).filter(|(operator, _)| *operator == "=").map(|(_, n)| n);
            match value.split_once("..").and_then(|(a, b)| Some((number(a)?, number(b)?))) {
                Some((a, b)) => Some(own_between(id, "number", vec![(">=", a.min(b).into()), ("<=", a.max(b).into())])),
                None => comparison(value).map(|(operator, n)| own_between(id, "number", vec![(operator, n.into())])),
            }
        }
        Kind::Date => {
            if let Some((a, b)) = value.split_once("..").and_then(|(a, b)| Some((a.trim(), b.trim())).filter(|(a, b)| is_period(a) && is_period(b))) {
                let (from, to) = if a <= b { (a, b) } else { (b, a) };
                return Ok(period(from).zip(period(to)).map(|((from, _), (_, to))| own_between(id, "value", vec![(">=", from), ("<=", to)])));
            }
            let (operator, rest) =
                [">=", "<=", ">", "<"].iter().find_map(|o| value.strip_prefix(o).map(|rest| (*o, rest))).or_else(|| value.strip_suffix('+').map(|rest| (">=", rest))).unwrap_or(("=", value));
            period(rest).map(|(first, last)| {
                let bounds = match operator {
                    ">=" => vec![(">=", first)],
                    "<" => vec![("<", first)],
                    "<=" => vec![("<=", last)],
                    ">" => vec![(">", last)],
                    _ => vec![(">=", first), ("<=", last)],
                };
                own_between(id, "value", bounds)
            })
        }
        Kind::Text | Kind::List | Kind::Choice => {
            let words = tokens(value);
            if words.is_empty() {
                return Ok(None);
            }
            // the books that have the words in some field of one's own, then those that have them
            // in one value of this one
            let found = match_expr("fields", &words, !piece.quoted, &[]);
            let mut stmt = conn.prepare_cached("SELECT l.book, l.value FROM labels l WHERE l.kind = ?1 AND l.book IN (SELECT rowid FROM search WHERE search MATCH ?2)")?;
            let mut rows = stmt.query(params![own_kind(id), found])?;
            let mut books: BTreeSet<i64> = BTreeSet::new();
            while let Some(row) = rows.next()? {
                let text = row.get_ref(1)?.as_str().map_err(|e| AppError::new("internal", e))?;
                if follow(&tokens(text), &words, !piece.quoted) {
                    books.insert(row.get(0)?);
                }
            }
            let books = serde_json::to_string(&books).map_err(|e| AppError::new("internal", e))?;
            Some(sql("f.book IN (SELECT value FROM json_each(?))", vec![books.into()]))
        }
    })
}

/// Whether the words wanted follow each other in a text's, the last being a word's beginning
/// alone when `begun`: as the full-text search finds them.
fn follow(text: &[String], wanted: &[String], begun: bool) -> bool {
    let last = wanted.len() - 1;
    text.windows(wanted.len()).any(|run| run.iter().zip(wanted).enumerate().all(|(at, (word, wanted))| word == wanted || (begun && at == last && word.starts_with(wanted.as_str()))))
}

/// What a filter asks of a field of one's own: every part set must hold.
#[derive(Deserialize, Default)]
#[serde(default)]
struct OwnFilter {
    /// One of these values (a list: has one of them).
    is: Vec<String>,
    /// From this number or this day…
    from: Option<serde_json::Value>,
    /// …to this one, itself included ("2026": the whole year).
    to: Option<serde_json::Value>,
    /// Says yes, or says no.
    yes: Option<bool>,
    /// Has a value, or has none.
    filled: Option<bool>,
}

/// The conditions of the filter of one field. One of a shape not known here (a later version's)
/// narrows nothing, as an unknown filter does.
fn own_filter(field: &str, filter: &serde_json::Value) -> Vec<Sql> {
    let Ok(filter) = serde_json::from_value::<OwnFilter>(filter.clone()) else { return Vec::new() };
    let mut out = Vec::new();
    if !filter.is.is_empty() {
        out.push(labelled(&own_kind(field), &filter.is));
    }
    if let Some(yes) = filter.yes {
        out.push(labelled(&own_kind(field), &[if yes { "yes" } else { "no" }.to_string()]));
    }
    for (operator, bound) in [(">=", filter.from), ("<=", filter.to)] {
        match bound {
            Some(serde_json::Value::Number(n)) => out.extend(n.as_f64().map(|n| own_between(field, "number", vec![(operator, n.into())]))),
            Some(serde_json::Value::String(day)) => out.extend(period(&day).map(|(first, last)| own_between(field, "value", vec![(operator, if operator == ">=" { first } else { last })]))),
            _ => {}
        }
    }
    if let Some(filled) = filter.filled {
        out.push(own_filled(field, filled));
    }
    out
}

/// What an order by a field of one's own begins with, its identity after.
const OWN_ORDER: &str = "field:";

/// The order by the last day a book was finished.
const FINISHED_ORDER: &str = "finished";

/// An order by what few books have, kept in a table of its own and not in `book_order`, whose every
/// row and index would be the longer for it.
#[derive(Clone, Copy)]
enum Apart<'a> {
    /// A field of one's own.
    Field(&'a str),
    /// The last day the book was finished.
    Finished,
}

impl Apart<'_> {
    fn of(order: &str) -> Option<Apart<'_>> {
        if order == FINISHED_ORDER { Some(Apart::Finished) } else { order.strip_prefix(OWN_ORDER).map(Apart::Field) }
    }
}

/// The books `keep` keeps, in one of the orders apart: by its value, then by title; those without a
/// value last whichever the way, by title.
fn in_order_apart(conn: &Connection, order: Apart, descending: bool, keep: impl Fn(i64) -> bool) -> AppResult<Vec<i64>> {
    let way = if descending { " DESC" } else { "" };
    let mut ids = Vec::new();
    let (field, with, without) = match order {
        Apart::Field(field) => (
            Some(field),
            format!(
                "SELECT o.book FROM own_values v CROSS JOIN book_order o ON o.book = v.book WHERE v.field = ?1 ORDER BY v.number{way}, v.key{way}, v.value{way}, o.title_key, o.author_key, o.book"
            ),
            "SELECT o.book FROM book_order o WHERE o.book NOT IN (SELECT v.book FROM own_values v WHERE v.field = ?1) ORDER BY o.title_key, o.author_key, o.book",
        ),
        Apart::Finished => (
            None,
            format!(
                "SELECT o.book FROM (SELECT book, max(day) AS last FROM finished_days GROUP BY book) d CROSS JOIN book_order o ON o.book = d.book ORDER BY d.last{way}, o.title_key, o.author_key, o.book"
            ),
            "SELECT o.book FROM book_order o WHERE o.book NOT IN (SELECT book FROM finished_days) ORDER BY o.title_key, o.author_key, o.book",
        ),
    };
    for text in [with.as_str(), without] {
        let mut stmt = conn.prepare_cached(text)?;
        let mut rows = stmt.query(params_from_iter(field))?;
        while let Some(row) = rows.next()? {
            let id: i64 = row.get(0)?;
            if keep(id) {
                ids.push(id);
            }
        }
    }
    Ok(ids)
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

/// Each two words next to each other in a name, joined: "Ursula K. Le Guin" → "ursulak kle
/// leguin". Kept in the search beside the words themselves, so that "leguin" finds "Le Guin" (and
/// what is typed apart is looked for joined as well: `joined_or_apart`). Not with a character of a
/// script written without spaces, which is a word of its own already, nor a number ("Sandman 10": a
/// number of a volume, and the slips of the keyboard would be offered "sandman10" for "sandmen").
fn joined(name: &str) -> Vec<String> {
    let words = tokens(name);
    words.windows(2).filter(|pair| !pair.iter().any(|w| w.chars().any(unspaced) || w.chars().all(|c| c.is_ascii_digit()))).map(|pair| pair.concat()).collect()
}

/// Some names (a title, the authors, the series and the cycle) as the search keeps them: their
/// words folded, then those of each name two by two joined (`joined`).
fn with_joined(names: &[&str]) -> String {
    let mut text = fold(&names.join(" ; "));
    let pairs: Vec<String> = names.iter().flat_map(|name| joined(name)).collect();
    if !pairs.is_empty() {
        text.push_str(" ; ");
        text.push_str(&pairs.join(" "));
    }
    text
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

impl Field {
    /// What the user did with the book, that no page of the sharing shows.
    fn is_their_own(&self) -> bool {
        matches!(self, Field::Rating | Field::Read | Field::Organized | Field::Added)
    }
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
    // (the books that carry it, found once through `labels_found`: an `EXISTS` asked for each
    // book took 15 ms for a tag and a language at 10,000 books)
    (format!("f.book IN (SELECT l.book FROM labels l WHERE l.kind = ? AND l.value IN ({marks}))"), args)
}

/// The books that carry each of several labels (a tag and a language…), found in one question:
/// the books of each label read from `labels_found` alone and kept when they are in all
/// (`INTERSECT`). Two filters, a tag and a language, took 17 ms at 100,000 books asked as two
/// conditions, 3 ms as one.
fn labelled_together(conditions: Vec<Sql>) -> Vec<Sql> {
    const LABELLED: &str = "f.book IN (SELECT l.book FROM labels l WHERE ";
    let (labels, mut others): (Vec<Sql>, Vec<Sql>) = conditions.into_iter().partition(|(text, _)| text.starts_with(LABELLED));
    if labels.len() < 2 {
        others.extend(labels);
        return others;
    }
    let mut asked = Vec::new();
    let mut args = Vec::new();
    for (text, values) in labels {
        asked.push(text["f.book IN (".len()..text.len() - 1].to_string());
        args.extend(values);
    }
    others.push((format!("f.book IN ({})", asked.join(" INTERSECT ")), args));
    others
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
        "aside" => sql("f.read = 'aside'", vec![]),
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
            "aside" => read_is("aside"),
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
    /// "read", "unread" (not finished), "reading" or "aside".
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
    /// In the series of this name, written as it is (a series' page).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub series: Option<String>,
    /// In the cycle of this name, written as it is (a cycle's page).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cycle: Option<String>,
    /// By the author of this name, written as it is (an author's page).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    /// By the fields of one's own, by their identity: `{"is": […]}`, `{"from": …, "to": …}`,
    /// `{"yes": …}` or `{"filled": …}` (`OwnFilter`). Kept as they came: a shelf written again
    /// loses nothing of one a later version made.
    #[serde(skip_serializing_if = "serde_json::Map::is_empty")]
    pub fields: serde_json::Map<String, serde_json::Value>,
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
        // (a series', a cycle's or an author's books, found by their name through an index:
        // `order_in_series`, `order_in_cycle`, `book_authors_person`; an author whatever way their
        // name is written, `person`)
        if let Some(series) = &self.series {
            out.push(sql("f.book IN (SELECT s.book FROM book_order s WHERE s.series = ?)", vec![series.clone().into()]));
        }
        if let Some(cycle) = &self.cycle {
            out.push(sql("f.book IN (SELECT c.book FROM book_order c WHERE c.cycle = ?)", vec![cycle.clone().into()]));
        }
        if let Some(author) = &self.author {
            out.push(sql("f.book IN (SELECT a.book FROM book_authors a WHERE a.person = ?)", vec![person(author).into()]));
        }
        for (field, filter) in &self.fields {
            out.extend(own_filter(field, filter));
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
/// nine columns, then the sort): one letter typed matches nearly every book, and ranking 94,000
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

/// `find`, as this person would have it answered whoever is at the window (None: the library's
/// first): "not read" is not read by them. For an e-reader, which is given the books of a search.
pub fn find_for(data: &Path, library: &Path, person: Option<&str>, query: &str, filters: &Filters, now: i64) -> AppResult<Found> {
    index::as_shown_to(library, data, person, |conn| find_on(conn, data, Some(library), query, filters, now, RANKED))
}

/// `find`, putting in order of relevance up to `most_ranked` books.
fn find_ranking(data: &Path, library: Option<&Path>, query: &str, filters: &Filters, now: i64, most_ranked: usize) -> AppResult<Found> {
    find_on(&*index::open(data)?, data, library, query, filters, now, most_ranked)
}

fn find_on(conn: &Connection, data: &Path, library: Option<&Path>, query: &str, filters: &Filters, now: i64, most_ranked: usize) -> AppResult<Found> {
    let started = Instant::now();
    if stale(conn) {
        return Err(AppError::new("searchNotReady", ""));
    }
    let asked = matching(conn, library, query, filters, now)?;
    // every book that answers, in the library's order; then, unless they are too many, in order of
    // relevance (`RANKED`)
    let mut ids = asked.ids(conn)?;
    let mut ranked = asked.words.is_some();
    if ranked && ids.len() > most_ranked {
        ranked = false;
    } else if ranked {
        ids = asked.ranked(conn)?;
    }
    asked.by_hand(data, library, &mut ids);
    Ok(Found { ids, ranked, corrected: asked.corrected, ms: started.elapsed().as_secs_f64() * 1000.0 })
}

/// What is typed and the filters, made into SQL: the books that answer are those of `from()`
/// (each one's number `book()`) that hold every clause.
struct Matching {
    /// The words wanted, as the full-text table is asked for them; None when no word is.
    words: Option<String>,
    clauses: Vec<String>,
    args: Vec<Value>,
    corrected: Vec<Correction>,
    /// A reader whose books are kept by hand, after (`readers` could not bring its table up to date).
    reader_by_hand: Option<String>,
}

/// The most words typed one after the other looked for two by two joined as well: the expression
/// grows as the numbers of Fibonacci (8 words alone for 5, 13 for 6); a longer run is cut in runs
/// of that many.
const MOST_JOINED: usize = 6;

/// The words wanted, each an expression the full-text table is asked: words typed alone one after
/// the other, in one column, are looked for apart or two of them joined ("le guin" finds
/// "LeGuin": `(le* AND guin*) OR leguin*`; the index keeps the names' words joined as well, so
/// that "leguin" finds "Le Guin": `with_joined`).
fn joined_or_apart(wanted: Vec<(String, Option<(&'static str, String)>)>) -> Vec<String> {
    // either way, from the word `at` of a run
    fn from(run: &[(&'static str, String, String)], at: usize) -> Option<String> {
        if at >= run.len() {
            return None;
        }
        let and = |first: String, rest: Option<String>| rest.map_or(first.clone(), |rest| format!("{first} AND {rest}"));
        let apart = and(format!("({})", run[at].2), from(run, at + 1));
        if at + 1 >= run.len() {
            return Some(apart);
        }
        let pair = match_expr(run[at].0, &[format!("{}{}", run[at].1, run[at + 1].1)], true, &[]);
        let together = and(pair, from(run, at + 2));
        Some(format!("(({apart}) OR ({together}))"))
    }
    let mut out = Vec::new();
    let mut run: Vec<(&'static str, String, String)> = Vec::new();
    let flush = |run: &mut Vec<(&'static str, String, String)>, out: &mut Vec<String>| {
        if run.len() == 1 {
            out.push(run.remove(0).2);
        } else if let Some(expr) = from(run, 0) {
            out.push(expr);
        }
        run.clear();
    };
    for (expr, alone) in wanted {
        match alone {
            Some((column, word)) if run.last().is_none_or(|last| last.0 == column) && run.len() < MOST_JOINED => run.push((column, word, expr)),
            Some((column, word)) => {
                flush(&mut run, &mut out);
                run.push((column, word, expr));
            }
            None => {
                flush(&mut run, &mut out);
                out.push(expr);
            }
        }
    }
    flush(&mut run, &mut out);
    out
}

/// What is typed and the filters, as `find` and `ask` look for them.
fn matching(conn: &Connection, library: Option<&Path>, query: &str, filters: &Filters, now: i64) -> AppResult<Matching> {
    matching_for(conn, library, query, filters, now, false)
}

/// Every column of the `search` table but the user's own fields.
const NOT_THEIR_OWN: &str = "- fields";

/// The same; `of_the_house`, for a caller of the sharing (`Question::of_the_house`).
fn matching_for(conn: &Connection, library: Option<&Path>, query: &str, filters: &Filters, now: i64, of_the_house: bool) -> AppResult<Matching> {
    let everywhere = if of_the_house { NOT_THEIR_OWN } else { "" };
    // each word wanted: its expression, and, for a word typed alone, its column and itself (words
    // typed one after the other are looked for joined as well: `joined_or_apart`)
    let mut wanted: Vec<(String, Option<(&'static str, String)>)> = Vec::new();
    let mut conditions: Vec<Sql> = Vec::new();
    let mut corrected: Vec<Correction> = Vec::new();
    let mut looked = 0;
    let own = own_named(library, query);
    for piece in pieces(query) {
        if let Some(field) = piece.field.as_deref().and_then(|name| own_field(&own, name))
            && let Some((text, values)) = own_condition(conn, field, &piece)?
        {
            conditions.push(if piece.negate { (format!("NOT ({text})"), values) } else { (text, values) });
            continue;
        }
        let kind = piece.field.as_deref().and_then(field);
        if let Some(kind) = kind.as_ref().filter(|k| !matches!(k, Field::Text(_)) && !(of_the_house && k.is_their_own()))
            && let Some((text, values)) = condition(kind, &piece.value, now)
        {
            conditions.push(if piece.negate { (format!("NOT coalesce(({text}), 0)"), values) } else { (text, values) });
            continue;
        }
        // words: in one column, or everywhere (a field that is not one is part of the words: "Dune:Messiah")
        let (column, text) = match (&kind, &piece.field) {
            (Some(Field::Text(column)), _) => (*column, piece.value.clone()),
            (_, Some(name)) => (everywhere, format!("{name} {}", piece.value)),
            _ => (everywhere, piece.value.clone()),
        };
        let words = if piece.quoted { tokens(&text) } else { typed_tokens(&text) };
        if words.is_empty() {
            continue;
        }
        let mut expr = match_expr(column, &words, !piece.quoted, &[]);
        if !piece.quoted && words.len() > 1 && words.iter().all(|w| !w.chars().any(unspaced)) {
            // ("Le-Guin", "K.LeGuin": the words of one piece, joined as well)
            expr = format!("({expr} OR {})", match_expr(column, &[words.concat()], true, &[]));
        }
        if !piece.negate && !piece.quoted && words.len() == 1 && looked < MOST_CORRECTED && forgivable(&words[0]) && !exists(conn, &expr) {
            looked += 1;
            let others = near(conn, column, &words[0]);
            if !others.is_empty() {
                expr = match_expr(column, &words, true, &others);
                corrected.push(Correction { typed: words[0].clone(), used: others });
            }
        }
        if piece.negate {
            conditions.push(sql("f.book NOT IN (SELECT rowid FROM search WHERE search MATCH ?)", vec![expr.into()]));
        } else {
            let alone = (!piece.quoted && words.len() == 1 && !words[0].chars().any(unspaced)).then(|| (column, words[0].clone()));
            wanted.push((expr, alone));
        }
    }
    let wanted = joined_or_apart(wanted);
    conditions.extend(filters.conditions(now));
    let mut conditions = labelled_together(conditions);
    // which reader holds a book: asked in SQL of the table the readers' files are kept in, made
    // again when one of them changed
    let mut reader_by_hand = None;
    if let Some(key) = filters.reader.as_deref().filter(|k| !k.is_empty()) {
        if library.is_none_or(|library| readers(conn, library)) {
            conditions.push(held_by(key));
        } else {
            reader_by_hand = Some(key.to_string());
        }
    }
    let words = (!wanted.is_empty()).then(|| wanted.iter().map(|w| format!("({w})")).collect::<Vec<_>>().join(" AND "));
    let mut clauses: Vec<String> = Vec::new();
    let mut args: Vec<Value> = Vec::new();
    if let Some(words) = &words {
        clauses.push("search MATCH ?".into());
        args.push(words.clone().into());
    }
    for (text, values) in conditions {
        clauses.push(format!("({text})"));
        args.extend(values);
    }
    Ok(Matching { words, clauses, args, corrected, reader_by_hand })
}

impl Matching {
    /// Nothing is asked: every book answers.
    fn everything(&self) -> bool {
        self.clauses.is_empty() && self.reader_by_hand.is_none()
    }

    /// Words and nothing else: the full-text table alone answers (joined to `facts`, one letter,
    /// most of the books, paid a row of it for each).
    fn words_alone(&self) -> bool {
        self.words.is_some() && self.clauses.len() == 1
    }

    /// The tables the books are found in.
    fn from(&self) -> &'static str {
        if self.words_alone() {
            "search"
        } else if self.words.is_some() {
            "search CROSS JOIN facts f ON f.book = search.rowid"
        } else {
            "facts f"
        }
    }

    /// Each book's number, in `from()`.
    fn book(&self) -> &'static str {
        if self.words_alone() { "search.rowid" } else { "f.book" }
    }

    fn filter(&self) -> String {
        if self.clauses.is_empty() { String::new() } else { format!(" WHERE {}", self.clauses.join(" AND ")) }
    }

    /// The books that answer, by number (a reader's kept by hand not yet: `by_hand`).
    fn ids(&self, conn: &Connection) -> AppResult<Vec<i64>> {
        let book = self.book();
        Ok(conn.prepare(&format!("SELECT {book} FROM {}{} ORDER BY {book}", self.from(), self.filter()))?.query_map(params_from_iter(self.args.iter()), |r| r.get(0))?.collect::<Result<_, _>>()?)
    }

    /// The books that answer, the best first (words were typed).
    fn ranked(&self, conn: &Connection) -> AppResult<Vec<i64>> {
        let book = self.book();
        Ok(conn
            .prepare(&format!("SELECT {book} FROM {}{} ORDER BY bm25(search, {WEIGHTS}), {book}", self.from(), self.filter()))?
            .query_map(params_from_iter(self.args.iter()), |r| r.get(0))?
            .collect::<Result<_, _>>()?)
    }

    /// Keeps of `ids` the books of a reader whose table could not be brought up to date: from
    /// the readers' files themselves, as before the table.
    fn by_hand(&self, data: &Path, library: Option<&Path>, ids: &mut Vec<i64>) {
        let Some(key) = self.reader_by_hand.as_deref() else { return };
        let readers = library.map(|l| crate::device::shelf::known(l, data)).unwrap_or_default();
        if key == NO_READER {
            let held: HashSet<i64> = readers.iter().flat_map(|r| r.books.iter().copied()).collect();
            ids.retain(|id| !held.contains(id));
        } else {
            let held: HashSet<i64> = readers.iter().filter(|r| r.key == key).flat_map(|r| r.books.iter().copied()).collect();
            ids.retain(|id| held.contains(id));
        }
    }
}

// ---------------------------------------------------------------- One question

/// What the window asks for a list of books: what is typed, the filters and an order. The answer
/// is how many books there are and their numbers in that order (`ask`); their lines are asked
/// apart, a few hundred at a time, for what is drawn (`lines`).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Question {
    pub query: String,
    pub filters: Filters,
    /// One of `ORDERS`, "finished" (the last day the book was read to its end), or "field:" and the
    /// identity of a field of one's own.
    pub order: String,
    pub descending: bool,
    /// The best answers first while words are typed: by relevance when they find `RANKED` books
    /// or fewer (`ranked` then says so), in the order asked when they find more.
    pub relevance: bool,
    /// The language the window shows ("fr", "zh-Hant"): the index is put in its order first
    /// when it can be now (`ordered_in`: a question does not wait for a reading of the folder to
    /// end, it is answered in the order the index has). None: the order it is in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// Asked by a caller of the sharing (`served`): what no page of it shows is not found either,
    /// neither by `read:`, `rating:`, `organized:` or `added:` (words like others then), nor by a
    /// word of the user's own fields.
    #[serde(skip)]
    pub of_the_house: bool,
}

/// The answer to a `Question`.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Asked {
    /// The books' numbers, in order.
    pub ids: Vec<i64>,
    /// True when they are in order of relevance, not in the order asked.
    pub ranked: bool,
    pub corrected: Vec<Correction>,
}

/// The bytes' layout of an `Asked` (see `Asked::to_bytes`).
pub const ASKED_LAYOUT: u32 = 1;

impl Asked {
    /// The answer as the window is sent it (`library_ask`): bytes, not JSON, since a number is
    /// four bytes this way and some eight as text, and the window reads them without parsing
    /// (400 KB for 100,000 books). Every number little-endian:
    ///
    /// | Bytes | What |
    /// |---|---|
    /// | 0–3 | `ASKED_LAYOUT`, the layout's version (1) |
    /// | 4–7 | n, how many books answer |
    /// | 8–11 | flags: 1 when the books are in order of relevance (`ranked`) |
    /// | 12 to 12 + 4n | the n books' numbers, in order, each an unsigned 32-bit number |
    /// | after | the words corrected, as JSON (`[{"typed": …, "used": […]}]`), only when there are some |
    pub fn to_bytes(&self) -> AppResult<Vec<u8>> {
        let mut out = Vec::with_capacity(12 + 4 * self.ids.len());
        out.extend(ASKED_LAYOUT.to_le_bytes());
        out.extend(u32::try_from(self.ids.len()).map_err(|e| AppError::new("internal", e))?.to_le_bytes());
        out.extend(u32::from(self.ranked).to_le_bytes());
        for id in &self.ids {
            out.extend(u32::try_from(*id).map_err(|_| AppError::new("internal", format!("a book's number past 32 bits: {id}")))?.to_le_bytes());
        }
        if !self.corrected.is_empty() {
            out.extend(serde_json::to_vec(&self.corrected).map_err(|e| AppError::new("internal", e))?);
        }
        Ok(out)
    }
}

/// When so many books answer that fewer than one book in this many of the library's would be
/// left out, their order is read from a walk of the order's index, each book kept when it
/// answers; fewer are put in order by SQLite, their columns found by number. The walk costs the
/// same for any number of books (6 ms at 100,000 books); the sort, by the books sorted.
const WALKED_FROM: usize = 16;

/// The books that answer a question, in its order. The words and the filters are asked as
/// `find` asks them; the order is one of `ordered`'s, the books with nothing to be ordered by
/// last whichever the way.
pub fn ask(data: &Path, library: Option<&Path>, question: &Question, now: i64) -> AppResult<Asked> {
    let apart = Apart::of(&question.order);
    let parts = match apart {
        Some(_) => Vec::new(),
        None => ordered(&question.order, question.descending).ok_or_else(|| AppError::new("unknownOrder", &question.order))?,
    };
    ordered_in(data, question.language.as_deref());
    let conn = index::open(data)?;
    if stale(&conn) {
        return Err(AppError::new("searchNotReady", ""));
    }
    let asked = matching_for(&conn, library, &question.query, &question.filters, now, question.of_the_house)?;
    if SORTED_ONLY.contains(&question.order.as_str()) {
        let mut found = asked.ids(&conn)?;
        asked.by_hand(data, library, &mut found);
        return Ok(Asked { ids: put_in_order(&conn, &parts, &found)?, ranked: false, corrected: asked.corrected });
    }
    if asked.everything() {
        let ids = match apart {
            Some(order) => in_order_apart(&conn, order, question.descending, |_| true)?,
            None => walk(&conn, &parts, |_| true)?,
        };
        return Ok(Asked { ids, ranked: false, corrected: asked.corrected });
    }
    let mut found = asked.ids(&conn)?;
    asked.by_hand(data, library, &mut found);
    if question.relevance && asked.words.is_some() && found.len() <= RANKED {
        let mut ids = asked.ranked(&conn)?;
        if asked.reader_by_hand.is_some() {
            let kept: HashSet<i64> = found.iter().copied().collect();
            ids.retain(|id| kept.contains(id));
        }
        return Ok(Asked { ids, ranked: true, corrected: asked.corrected });
    }
    let books: usize = conn.query_row("SELECT books FROM facet_counts WHERE kind = 'all' AND value = 'books'", [], |r| r.get::<_, i64>(0)).unwrap_or(0).max(0) as usize;
    let ids = if apart.is_none() && found.len() * WALKED_FROM < books {
        put_in_order(&conn, &parts, &found)?
    } else {
        let mut held = vec![false; found.last().map_or(0, |last| *last as usize + 1)];
        for id in &found {
            held[*id as usize] = true;
        }
        let keep = |id: i64| held.get(id as usize).copied().unwrap_or(false);
        match apart {
            Some(order) => in_order_apart(&conn, order, question.descending, keep)?,
            None => walk(&conn, &parts, keep)?,
        }
    };
    Ok(Asked { ids, ranked: false, corrected: asked.corrected })
}

/// How a part of an order is walked through its index: the order SQLite is asked for, and, for an
/// order whose first column goes down while what is equal on it goes up (the window's way: "the
/// newest first, then by title"), that first column. SQLite gives those by walking the index
/// down and sorting each run of books equal on the first column again: at 100,000 books, as long
/// as walking the whole index up. They are asked here all the way down, the index walked down
/// with nothing sorted, and each run of equal books is turned round after (`walk`).
fn walked(part: &Ordered) -> (String, Option<&str>) {
    let terms: Vec<&str> = part.order.split(", ").collect();
    match terms.split_first() {
        Some((first, rest)) if !rest.is_empty() && first.ends_with(" DESC") && rest.iter().all(|t| !t.ends_with(" DESC")) => {
            (terms.iter().map(|t| format!("{} DESC", t.trim_end_matches(" DESC"))).collect::<Vec<_>>().join(", "), Some(first.trim_end_matches(" DESC")))
        }
        _ => (part.order.clone(), None),
    }
}

/// The books of each part of an order, as its index gives them, those `keep` keeps.
fn walk(conn: &Connection, parts: &[Ordered], keep: impl Fn(i64) -> bool) -> AppResult<Vec<i64>> {
    let mut ids = Vec::new();
    for part in parts {
        let (order, first) = walked(part);
        let Some(first) = first else {
            let mut stmt = conn.prepare_cached(&format!("SELECT o.book FROM book_order o WHERE {} ORDER BY {order}", part.holds))?;
            let mut rows = stmt.query([])?;
            while let Some(row) = rows.next()? {
                let id: i64 = row.get(0)?;
                if keep(id) {
                    ids.push(id);
                }
            }
            continue;
        };
        // (each run of books equal on the first column, turned round)
        let mut stmt = conn.prepare_cached(&format!("SELECT o.book, {first} FROM book_order o WHERE {} ORDER BY {order}", part.holds))?;
        let mut rows = stmt.query([])?;
        let mut run: Vec<i64> = Vec::new();
        let mut equal_on: Option<Value> = None;
        while let Some(row) = rows.next()? {
            let id: i64 = row.get(0)?;
            let value: Value = row.get(1)?;
            if equal_on.as_ref() != Some(&value) {
                ids.extend(run.drain(..).rev());
                equal_on = Some(value);
            }
            if keep(id) {
                run.push(id);
            }
        }
        ids.extend(run.drain(..).rev());
    }
    Ok(ids)
}

/// The question `put_in_order` asks of one part of an order, the numbers given as a JSON array:
/// each book found by its number, then sorted (`CROSS JOIN` keeps SQLite from walking an index
/// of the order instead, looking for the books in it).
fn sorted_part(part: &Ordered) -> String {
    format!("SELECT o.book FROM json_each(?1) j CROSS JOIN book_order o ON o.book = j.value WHERE {} ORDER BY {}", part.holds, part.order)
}

/// These books (by number), put in an order by SQLite.
fn put_in_order(conn: &Connection, parts: &[Ordered], books: &[i64]) -> AppResult<Vec<i64>> {
    let numbers = serde_json::to_string(books).map_err(|e| AppError::new("internal", e))?;
    let mut ids = Vec::with_capacity(books.len());
    for part in parts {
        let mut stmt = conn.prepare_cached(&sorted_part(part))?;
        for id in stmt.query_map([&numbers], |r| r.get::<_, i64>(0))? {
            ids.push(id?);
        }
    }
    Ok(ids)
}

// ---------------------------------------------------------------- The wall grouped

/// What the wall can be grouped by: a book's series, each of its authors, each of its tags, the
/// year it was published.
pub const GROUPINGS: [&str; 4] = ["series", "author", "tag", "year"];

/// One group of the wall: its name (None: the books that have none, always last) and how many
/// of the books asked it holds.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Group {
    pub name: Option<String>,
    pub count: usize,
}

/// The answer to a question grouped (`groups`): the groups in order, then the books of each in
/// turn, each group's in the order of the question. A book with three tags is in three groups,
/// so `ids` holds it three times; `books` is how many books answer, each once.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Grouped {
    pub groups: Vec<Group>,
    pub ids: Vec<i64>,
    pub books: usize,
    pub ranked: bool,
    pub corrected: Vec<Correction>,
}

/// The bytes' layout of a `Grouped` (see `Grouped::to_bytes`).
pub const GROUPED_LAYOUT: u32 = 1;

impl Grouped {
    /// The answer as the window is sent it (`library_groups`), as `Asked::to_bytes` sends its
    /// own: the numbers as bytes, the names as JSON. Every number little-endian:
    ///
    /// | Bytes | What |
    /// |---|---|
    /// | 0–3 | `GROUPED_LAYOUT`, the layout's version (1) |
    /// | 4–7 | g, how many groups |
    /// | 8–11 | n, how many numbers follow the counts (a book in two groups is there twice) |
    /// | 12–15 | flags: 1 when each group's books are in order of relevance (`ranked`) |
    /// | 16 to 16 + 4g | each group's count, in order |
    /// | then 4n | the books' numbers, group after group |
    /// | after | JSON: `{"names": [the g names, null for the books with none], "books": how many books, "corrected": […]}` |
    pub fn to_bytes(&self) -> AppResult<Vec<u8>> {
        let number = |n: usize| u32::try_from(n).map_err(|e| AppError::new("internal", e));
        let mut out = Vec::with_capacity(16 + 4 * (self.groups.len() + self.ids.len()));
        out.extend(GROUPED_LAYOUT.to_le_bytes());
        out.extend(number(self.groups.len())?.to_le_bytes());
        out.extend(number(self.ids.len())?.to_le_bytes());
        out.extend(u32::from(self.ranked).to_le_bytes());
        for group in &self.groups {
            out.extend(number(group.count)?.to_le_bytes());
        }
        for id in &self.ids {
            out.extend(u32::try_from(*id).map_err(|_| AppError::new("internal", format!("a book's number past 32 bits: {id}")))?.to_le_bytes());
        }
        let names: Vec<Option<&str>> = self.groups.iter().map(|g| g.name.as_deref()).collect();
        out.extend(serde_json::to_vec(&serde_json::json!({ "names": names, "books": self.books, "corrected": self.corrected })).map_err(|e| AppError::new("internal", e))?);
        Ok(out)
    }
}

/// What each book answered stands in, for one grouping: (the group's name, the book) as the
/// index holds them. With every book (`few` false) each is read from an index alone, its rows
/// one group after the other (but the authors'); with a few, each book is found by its number.
fn members_question(by: &str, few: bool) -> Option<&'static str> {
    Some(match (by, few) {
        ("series", false) => "SELECT o.series, o.book FROM book_order o WHERE o.series IS NOT NULL ORDER BY o.series",
        ("series", true) => "SELECT o.series, o.book FROM json_each(?1) j CROSS JOIN book_order o ON o.book = j.value WHERE o.series IS NOT NULL",
        ("author", false) => "SELECT a.person, a.book FROM book_authors a",
        ("author", true) => "SELECT a.person, a.book FROM json_each(?1) j CROSS JOIN book_authors a ON a.book = j.value",
        ("tag", false) => "SELECT l.value, l.book FROM labels l WHERE l.kind = 'tag' ORDER BY l.value",
        // (`+l.kind`: each book's labels by number, not every tag's for each book)
        ("tag", true) => "SELECT l.value, l.book FROM json_each(?1) j CROSS JOIN labels l ON l.book = j.value WHERE +l.kind = 'tag'",
        ("year", false) => "SELECT f.year, f.book FROM facts f WHERE f.year IS NOT NULL ORDER BY f.year",
        ("year", true) => "SELECT f.year, f.book FROM json_each(?1) j CROSS JOIN facts f ON f.book = j.value WHERE f.year IS NOT NULL",
        _ => return None,
    })
}

/// The books that answer a question, in groups (`GROUPINGS`): the groups in order, each one's
/// books in the question's order, then those in no group ("No series", "No tag"…). The groups'
/// order: a series, a tag by its name, an author as the list of authors orders them (by the name
/// they are filed under), the years the newest first. A group no book answered is not one.
///
/// The books are those `ask` answers, in its order; each one's place in it puts the books of each
/// group in that order. Nothing in the index is added for it: the series and the years are read
/// from their index of order, the tags from the labels' index, the authors from the books' authors,
/// and the names' keys of order from the rows of the series and of the authors.
pub fn groups(data: &Path, library: Option<&Path>, question: &Question, by: &str, now: i64) -> AppResult<Grouped> {
    if !GROUPINGS.contains(&by) {
        return Err(AppError::new("unknownGrouping", by));
    }
    let asked = ask(data, library, question, now)?;
    // (the members are made from every book, and kept: but for a few books, made from them alone)
    let written = index::writes();
    if let Some(members) = kept_members(data, by, written) {
        return Ok(members.answer(asked));
    }
    let conn = index::open(data)?;
    let library_books: usize = conn.query_row("SELECT books FROM facet_counts WHERE kind = 'all' AND value = 'books'", [], |r| r.get::<_, i64>(0)).unwrap_or(0).max(0) as usize;
    if asked.ids.len() * WALKED_FROM < library_books {
        return grouped(&conn, asked, by, true);
    }
    let members = Arc::new(Members::of(&conn, by)?);
    drop(conn);
    keep_members(data, by, written, members.clone());
    Ok(members.answer(asked))
}

/// Every book's groups for one grouping, the groups in their order: what does not change from one
/// question to the next. Read from every book as `grouped` reads them (the same order, the same
/// names), then kept by book: book b's groups are `of[from[b]..from[b + 1]]`, each a place in
/// `names`. An answer is then one pass over its books (`answer`): at 100,000 books, the tags'
/// 264,098 rows are read once, not at every question (some 30 ms of the index alone).
#[derive(Debug)]
struct Members {
    names: Vec<String>,
    from: Vec<u32>,
    of: Vec<u32>,
}

impl Members {
    fn of(conn: &Connection, by: &str) -> AppResult<Members> {
        let ids: Vec<i64> = conn.prepare_cached("SELECT o.book FROM book_order o ORDER BY o.book")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        let last = ids.last().map_or(0, |last| *last as usize);
        let all = grouped(conn, Asked { ids, ranked: false, corrected: Vec::new() }, by, false)?;
        let mut names = Vec::with_capacity(all.groups.len());
        let mut counts = vec![0u32; last + 2];
        let mut at = 0;
        let mut pairs = Vec::with_capacity(all.ids.len());
        for group in all.groups {
            let books = &all.ids[at..at + group.count];
            at += group.count;
            let Some(name) = group.name else { continue };
            for book in books {
                counts[*book as usize] += 1;
                pairs.push((*book as usize, names.len() as u32));
            }
            names.push(name);
        }
        // (counted by book, then each book's groups put in turn, in the groups' order)
        let mut from = vec![0u32; last + 2];
        for book in 0..=last {
            from[book + 1] = from[book] + counts[book];
        }
        let mut cursor = from.clone();
        let mut of = vec![0u32; pairs.len()];
        for (book, group) in pairs {
            of[cursor[book] as usize] = group;
            cursor[book] += 1;
        }
        Ok(Members { names, from, of })
    }

    /// The books of an answer in their groups, as `grouped` puts them.
    fn answer(&self, asked: Asked) -> Grouped {
        let groups_of = |id: i64| -> &[u32] {
            let book = id as usize;
            match (self.from.get(book), self.from.get(book + 1)) {
                (Some(from), Some(to)) => &self.of[*from as usize..*to as usize],
                _ => &[],
            }
        };
        let mut counts = vec![0usize; self.names.len()];
        let mut none = 0;
        for id in &asked.ids {
            let groups = groups_of(*id);
            none += usize::from(groups.is_empty());
            for group in groups {
                counts[*group as usize] += 1;
            }
        }
        let mut start = vec![0usize; self.names.len()];
        let mut next = 0;
        for (group, count) in counts.iter().enumerate() {
            start[group] = next;
            next += count;
        }
        // (the books met in the answer's order: each group's in that order too)
        let mut ids = vec![0i64; next + none];
        let mut cursor = start;
        let mut lone = next;
        for id in &asked.ids {
            let groups = groups_of(*id);
            if groups.is_empty() {
                ids[lone] = *id;
                lone += 1;
            }
            for group in groups {
                ids[cursor[*group as usize]] = *id;
                cursor[*group as usize] += 1;
            }
        }
        let mut groups: Vec<Group> = counts.iter().enumerate().filter(|(_, count)| **count > 0).map(|(group, count)| Group { name: Some(self.names[group].clone()), count: *count }).collect();
        if none > 0 {
            groups.push(Group { name: None, count: none });
        }
        Grouped { groups, ids, books: asked.ids.len(), ranked: asked.ranked, corrected: asked.corrected }
    }
}

type KeptMembers = HashMap<(PathBuf, &'static str), (u64, Arc<Members>)>;

fn members_kept() -> std::sync::MutexGuard<'static, KeptMembers> {
    static KEPT: std::sync::OnceLock<std::sync::Mutex<KeptMembers>> = std::sync::OnceLock::new();
    KEPT.get_or_init(Default::default).lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The members kept for this index and grouping, when nothing was written since they were read.
fn kept_members(data: &Path, by: &str, written: u64) -> Option<Arc<Members>> {
    let kept = members_kept();
    kept.iter().find(|((path, grouping), (when, _))| path == data && *grouping == by && *when == written).map(|(_, (_, members))| members.clone())
}

/// Lets go of every grouping's members kept, as a write to the index does: `measure` times the
/// first question grouped after one.
pub fn forget_groups() {
    members_kept().clear();
}

fn keep_members(data: &Path, by: &str, written: u64, members: Arc<Members>) {
    let Some(grouping) = GROUPINGS.iter().find(|g| **g == by) else { return };
    let mut kept = members_kept();
    // (one index's at a time: the library open)
    kept.retain(|(path, _), _| path == data);
    kept.insert((data.to_path_buf(), grouping), (written, members));
}

/// A hasher for the groups' names (FNV-1a): many short names, hashed once a row, and none of them
/// typed to harm it. The standard one made the authors' groups half again as long at 100,000 books.
#[derive(Default)]
struct NameHasher(u64);

impl std::hash::Hasher for NameHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        let mut hash = if self.0 == 0 { 0xcbf2_9ce4_8422_2325 } else { self.0 };
        for byte in bytes {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        self.0 = hash;
    }
}

type Names = std::collections::HashMap<Box<str>, u32, std::hash::BuildHasherDefault<NameHasher>>;

/// The books of an answer put in groups, their group read from an index alone or, `few`, for
/// each book by its number (see `groups`).
fn grouped(conn: &Connection, asked: Asked, by: &str, few: bool) -> AppResult<Grouped> {
    // each book's place in the answer, from 1 (0: not answered)
    let mut place = vec![0u32; asked.ids.iter().max().map_or(0, |last| *last as usize + 1)];
    for (at, id) in asked.ids.iter().enumerate() {
        place[*id as usize] = at as u32 + 1;
    }
    // each group met, by its name (copied once, for a group not met before: a row's own is only
    // looked at), and each (group, place) of the books answered
    let mut found = Names::default();
    let mut names: Vec<Box<str>> = Vec::new();
    let mut pairs: Vec<(u32, u32)> = Vec::with_capacity(asked.ids.len());
    let mut grouped = vec![false; asked.ids.len() + 1];
    {
        let text = members_question(by, few).ok_or_else(|| AppError::new("unknownGrouping", by))?;
        let mut stmt = conn.prepare_cached(text)?;
        let numbers = if few { serde_json::to_string(&asked.ids).map_err(|e| AppError::new("internal", e))? } else { String::new() };
        let mut rows = if few { stmt.query([&numbers])? } else { stmt.query([])? };
        // (the rows of one group come together but the authors': the last group is looked at first)
        let mut last: Option<u32> = None;
        let mut year = String::new();
        while let Some(row) = rows.next()? {
            let book: i64 = row.get(1)?;
            let at = place.get(book as usize).copied().unwrap_or(0);
            if at == 0 {
                continue;
            }
            let value = row.get_ref(0)?;
            let name: &str = match value {
                rusqlite::types::ValueRef::Integer(n) => {
                    year.clear();
                    year.push_str(&n.to_string());
                    &year
                }
                _ => value.as_str().map_err(|e| AppError::new("internal", e))?,
            };
            let group = match last.filter(|g| &*names[*g as usize] == name) {
                Some(group) => group,
                None => match found.get(name) {
                    Some(group) => *group,
                    None => {
                        let group = names.len() as u32;
                        names.push(name.into());
                        found.insert(name.into(), group);
                        group
                    }
                },
            };
            last = Some(group);
            pairs.push((group, at));
            grouped[at as usize] = true;
        }
    }
    // the groups' order, and the name each is shown under (an author's, as their row has it)
    let mut shown: Vec<Option<String>> = vec![None; names.len()];
    let mut order: Vec<u32> = (0..names.len() as u32).collect();
    match by {
        // (the newest first)
        "year" => order.sort_by_key(|g| std::cmp::Reverse(names[*g as usize].parse::<i64>().unwrap_or(0))),
        "series" | "author" => {
            // each group's rank in the list of series or of authors, read in its order from its
            // index: nothing sorted, no key copied (a group with no row, which a reading of the
            // folder would make, comes last, by name)
            let mut rank = vec![u32::MAX; names.len()];
            let text = if by == "series" { "SELECT name, name FROM series_rows ORDER BY key, name" } else { "SELECT person, name FROM author_rows ORDER BY key, name" };
            let mut stmt = conn.prepare_cached(text)?;
            let mut rows = stmt.query([])?;
            let mut at = 0u32;
            while let Some(row) = rows.next()? {
                at += 1;
                let Some(group) = row.get_ref(0)?.as_str().ok().and_then(|name| found.get(name)) else { continue };
                rank[*group as usize] = at;
                if by == "author" {
                    shown[*group as usize] = Some(row.get(1)?);
                }
            }
            order.sort_unstable_by(|a, b| rank[*a as usize].cmp(&rank[*b as usize]).then_with(|| names[*a as usize].cmp(&names[*b as usize])));
        }
        _ => {
            let made = self::keys(conn);
            let keys: Vec<Vec<u8>> = names.iter().map(|name| made.key(name)).collect();
            order.sort_unstable_by(|a, b| keys[*a as usize].cmp(&keys[*b as usize]).then_with(|| names[*a as usize].cmp(&names[*b as usize])));
        }
    }
    // the books of each group in turn, each group's in the answer's order: counted, put in their
    // group's place, then each group's sorted by their place in the answer
    let mut counts = vec![0usize; names.len()];
    for (group, _) in &pairs {
        counts[*group as usize] += 1;
    }
    let mut start = vec![0usize; names.len()];
    let mut next = 0;
    for group in &order {
        start[*group as usize] = next;
        next += counts[*group as usize];
    }
    let mut places = vec![0u32; pairs.len()];
    let mut cursor = start.clone();
    for (group, at) in pairs {
        places[cursor[group as usize]] = at;
        cursor[group as usize] += 1;
    }
    let mut groups = Vec::with_capacity(names.len() + 1);
    for group in &order {
        let (from, count) = (start[*group as usize], counts[*group as usize]);
        places[from..from + count].sort_unstable();
        let name = shown[*group as usize].take().unwrap_or_else(|| names[*group as usize].to_string());
        groups.push(Group { name: Some(name), count });
    }
    let mut ids: Vec<i64> = places.iter().map(|at| asked.ids[*at as usize - 1]).collect();
    let none: Vec<i64> = asked.ids.iter().enumerate().filter(|(at, _)| !grouped[at + 1]).map(|(_, id)| *id).collect();
    if !none.is_empty() {
        groups.push(Group { name: None, count: none.len() });
        ids.extend(none);
    }
    Ok(Grouped { groups, ids, books: asked.ids.len(), ranked: asked.ranked, corrected: asked.corrected })
}

// ---------------------------------------------------------------- The lines of some books

/// What the wall and the table draw of one book: the book as the index keeps it (its title,
/// authors, series and number, cycle, thumbnail, read or not, formats, dates, rating, tags and
/// languages), and the e-readers that held it when last seen.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    #[serde(flatten)]
    pub book: Book,
    /// The keys of the e-readers that held it, in the order of the keys (`readers_known` gives
    /// each one's name and colour).
    pub readers: Vec<String>,
}

/// The lines of these books, in the order asked; a number the index does not hold has none.
/// Asked a few hundred at a time: what is drawn, and a screen ahead.
pub fn lines(data: &Path, library: Option<&Path>, ids: &[i64]) -> AppResult<Vec<Line>> {
    let conn = index::open(data)?;
    let numbers = serde_json::to_string(ids).map_err(|e| AppError::new("internal", e))?;
    let mut books: std::collections::HashMap<i64, Book> = std::collections::HashMap::with_capacity(ids.len());
    {
        let mut stmt = conn.prepare_cached("SELECT id, view FROM books WHERE id IN (SELECT value FROM json_each(?1))")?;
        for row in stmt.query_map([&numbers], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
            let (id, view) = row?;
            books.insert(id, serde_json::from_str(&view).map_err(|e| AppError::new("internal", e))?);
        }
    }
    let mut held: std::collections::HashMap<i64, Vec<String>> = std::collections::HashMap::new();
    if library.is_none_or(|library| readers(&conn, library)) {
        let mut stmt = conn.prepare_cached("SELECT b.id, r.reader FROM books b JOIN reader_books r ON r.uuid = b.uuid WHERE b.id IN (SELECT value FROM json_each(?1)) ORDER BY r.reader")?;
        for row in stmt.query_map([&numbers], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
            let (id, reader) = row?;
            held.entry(id).or_default().push(reader);
        }
    } else if let Some(library) = library {
        // (a table of readers that could not be brought up to date: the files themselves)
        let mut known = crate::device::shelf::known(library, data);
        known.sort_by(|a, b| a.key.cmp(&b.key));
        for reader in known {
            for id in reader.books.iter().filter(|id| books.contains_key(id)) {
                held.entry(*id).or_default().push(reader.key.clone());
            }
        }
    }
    Ok(ids.iter().filter_map(|id| Some(Line { book: books.get(id)?.clone(), readers: held.get(id).cloned().unwrap_or_default() })).collect())
}

// ---------------------------------------------------------------- The lists of series and authors

/// What the window asks for the list of series or of authors.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct GroupQuestion {
    pub query: String,
    /// "name", or "size": the most books first, then by name.
    pub order: String,
    /// As `Question::language`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// The rows from this one…
    pub from: usize,
    /// …and so many (None: every row from `from`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<usize>,
}

/// One series, as its list shows it.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SeriesLine {
    pub name: String,
    pub books: i64,
    pub first_year: Option<i64>,
    pub last_year: Option<i64>,
    /// Its first three books, by number (their covers: `lines` gives their thumbnails).
    pub firsts: Vec<i64>,
    /// Its first three authors, the one with the most books first.
    pub authors: Vec<String>,
}

/// One author, as their list shows them.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AuthorLine {
    pub name: String,
    /// "Sanderson, Brandon": what the list is ordered by.
    pub sort: String,
    pub books: i64,
    /// How many series they are in.
    pub series: i64,
    pub first_year: Option<i64>,
    pub last_year: Option<i64>,
    /// Their first three books, in reading order.
    pub firsts: Vec<i64>,
}

/// Some rows of a list, and how many rows it has in all.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Listed<T> {
    pub total: usize,
    pub rows: Vec<T>,
}

/// What is typed on the page of a list, in two: the plain words (those not to be found: `-word`),
/// looked for in a name; and the rest (`tag:fantasy`, `year:1990`, a field of one's own…), as
/// `find` reads it.
fn group_words(library: Option<&Path>, query: &str) -> (Vec<(String, bool)>, String) {
    let own = own_named(library, query);
    let mut words = Vec::new();
    let mut rest = Vec::new();
    for piece in pieces(query) {
        if piece.field.as_deref().is_some_and(|name| field(name).is_some() || own_field(&own, name).is_some()) {
            let value = if piece.quoted { format!("\"{}\"", piece.value) } else { piece.value };
            rest.push(format!("{}{}:{value}", if piece.negate { "-" } else { "" }, piece.field.unwrap_or_default()));
            continue;
        }
        let text = piece.field.map_or(piece.value.clone(), |name| format!("{name} {}", piece.value));
        words.extend(tokens(&text).into_iter().map(|w| (w, piece.negate)));
    }
    (words, rest.join(" "))
}

/// A name holds every word wanted and none of those not wanted (inside a word too, as the window
/// looks for them).
/// The spaces do not count: "leguin" finds "Le Guin" ("le guin" found "LeGuin" already).
fn named_by(name: &str, words: &[(String, bool)]) -> bool {
    let words_of = tokens(name);
    let (hay, joined) = (words_of.join(" "), words_of.concat());
    words.iter().all(|(word, negate)| (hay.contains(word.as_str()) || joined.contains(word.as_str())) != *negate)
}

/// The names (of series or authors) of the books a query finds: `{column}` of `{table}` (`book_order o`
/// or `book_authors a`), of the books found by their number. The books are found first, then
/// their names read and made one in a set here: a page of series for `tag:` (a third of the
/// books) 61 ms at 100,000 books, of authors 96 ms, against 73 and 116 ms with a `DISTINCT` in
/// SQL. The names are read from an index (of (book, name), or `order_in_series`), not from the table.
fn named_in(conn: &Connection, library: Option<&Path>, query: &str, table: &str, column: &str, now: i64) -> AppResult<HashSet<String>> {
    let asked = matching(conn, library, query, &Filters::default(), now)?;
    let mut stmt = conn.prepare(&names_of(&asked, table, column))?;
    let mut names = HashSet::new();
    let mut rows = stmt.query(params_from_iter(asked.args.iter()))?;
    while let Some(row) = rows.next()? {
        names.insert(row.get::<_, String>(0)?);
    }
    Ok(names)
}

/// The SQL of `named_in`: `{column}` of `{table}` for the books `asked` finds. A book's number
/// is the row of `book_order`: SQLite would read each book found from the table's wide rows by
/// it, so the number is kept from being looked up there (`+o.book`), and the index of the series
/// (`order_in_series`, which holds each book's number) is walked whole instead, each book tested
/// against those found.
fn names_of(asked: &Matching, table: &str, column: &str) -> String {
    let alias = table.split_whitespace().last().unwrap_or(table);
    let book = if alias == "o" { "+o.book".to_string() } else { format!("{alias}.book") };
    let found = format!("SELECT {} FROM {}{}", asked.book(), asked.from(), asked.filter());
    format!("SELECT {column} FROM {table} WHERE {book} IN ({found}) AND {column} IS NOT NULL")
}

/// The SQL order of a list's rows (by their key, of their name), for a `GroupQuestion::order`.
fn group_order(order: &str) -> AppResult<&'static str> {
    match order {
        "name" => Ok("key, name"),
        "size" => Ok("books DESC, key, name"),
        other => Err(AppError::new("unknownOrder", other)),
    }
}

/// Whether a series or an author answers what is typed, by its row's key (`key`: a series' name,
/// who an author is) and its name.
type NameTest<'a> = dyn Fn(&str, &str) -> bool + 'a;

/// A page of a list's rows (`table`: `series_rows` or `author_rows`, kept by `key`), each read as
/// `make` reads `columns`, those `wanted` keeps (all of them when None), and how many there are.
/// With nothing typed the page is read alone (`LIMIT`, through the index of its order); with
/// words every name is looked at, and only the rows of the page read whole.
#[allow(clippy::too_many_arguments)]
fn group_page<T>(
    conn: &Connection,
    table: &str,
    key: &str,
    columns: &str,
    order: &str,
    wanted: Option<&NameTest<'_>>,
    question: &GroupQuestion,
    make: impl Fn(&rusqlite::Row) -> rusqlite::Result<T>,
) -> AppResult<Listed<T>> {
    let count = question.count.map_or(-1, |n| n as i64);
    let Some(wanted) = wanted else {
        let total: i64 = conn.prepare_cached(&format!("SELECT count(*) FROM {table}"))?.query_row([], |r| r.get(0))?;
        let rows = conn
            .prepare_cached(&format!("SELECT {columns} FROM {table} ORDER BY {order} LIMIT ?1 OFFSET ?2"))?
            .query_map(params![count, question.from as i64], |r| make(r))?
            .collect::<Result<_, _>>()?;
        return Ok(Listed { total: total as usize, rows });
    };
    let mut total = 0;
    let mut names = Vec::new();
    {
        let mut stmt = conn.prepare_cached(&format!("SELECT {key}, name FROM {table} ORDER BY {order}"))?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let (kept, name): (String, String) = (row.get(0)?, row.get(1)?);
            if !wanted(&kept, &name) {
                continue;
            }
            if total >= question.from && question.count.is_none_or(|n| names.len() < n) {
                names.push(kept);
            }
            total += 1;
        }
    }
    let mut stmt = conn.prepare_cached(&format!("SELECT {columns} FROM {table} WHERE {key} = ?1"))?;
    let rows = names.iter().map(|name| stmt.query_row([name], |r| make(r))).collect::<Result<_, _>>()?;
    Ok(Listed { total, rows })
}

fn numbers(json: &str) -> Vec<i64> {
    serde_json::from_str(json).unwrap_or_default()
}

/// The library's series, each with its books, in an order, those found by what is typed. A word
/// finds a series by its name (inside a word too) and by its books: a book of it that the words
/// find, in any of its fields (its title, its authors, its tags…). `tag:fantasy` finds the series
/// that have a book with that tag.
pub fn series_list(data: &Path, library: Option<&Path>, question: &GroupQuestion, now: i64) -> AppResult<Listed<SeriesLine>> {
    let order = group_order(&question.order)?;
    ordered_in(data, question.language.as_deref());
    let conn = index::open(data)?;
    if stale(&conn) {
        return Err(AppError::new("searchNotReady", ""));
    }
    let wanted: Option<Box<NameTest<'static>>> = if question.query.trim().is_empty() {
        None
    } else {
        let (words, rest) = group_words(library, &question.query);
        let by_books = named_in(&conn, library, &question.query, "book_order o", "o.series", now)?;
        let by_name = !words.is_empty() && rest.is_empty();
        Some(Box::new(move |_, name| by_books.contains(name) || (by_name && named_by(name, &words))))
    };
    group_page(&conn, "series_rows", "name", "name, books, first_year, last_year, firsts, authors", order, wanted.as_deref(), question, |r| {
        Ok(SeriesLine {
            name: r.get(0)?,
            books: r.get(1)?,
            first_year: r.get(2)?,
            last_year: r.get(3)?,
            firsts: numbers(&r.get::<_, String>(4)?),
            authors: serde_json::from_str(&r.get::<_, String>(5)?).unwrap_or_default(),
        })
    })
}

/// The library's authors, each with their books, in an order, those found by what is typed. An
/// author is one whatever the capitals of their name (`person`).
/// A word finds an author by their name (inside a word too, as the window looks); a field
/// (`tag:fantasy`, `series:dune`, `year:1990`…) by their books.
pub fn author_list(data: &Path, library: Option<&Path>, question: &GroupQuestion, now: i64) -> AppResult<Listed<AuthorLine>> {
    let order = group_order(&question.order)?;
    ordered_in(data, question.language.as_deref());
    let conn = index::open(data)?;
    if stale(&conn) {
        return Err(AppError::new("searchNotReady", ""));
    }
    let (words, rest) = group_words(library, &question.query);
    let by_books = if rest.is_empty() { None } else { Some(named_in(&conn, library, &rest, "book_authors a", "a.person", now)?) };
    let wanted = |person: &str, name: &str| (words.is_empty() || named_by(name, &words)) && by_books.as_ref().is_none_or(|persons| persons.contains(person));
    let typed = !words.is_empty() || by_books.is_some();
    group_page(&conn, "author_rows", "person", "name, sort, books, series, first_year, last_year, firsts", order, typed.then_some(&wanted as &NameTest<'_>), question, |r| {
        Ok(AuthorLine { name: r.get(0)?, sort: r.get(1)?, books: r.get(2)?, series: r.get(3)?, first_year: r.get(4)?, last_year: r.get(5)?, firsts: numbers(&r.get::<_, String>(6)?) })
    })
}

// ---------------------------------------------------------------- The list of tags

/// How many of a tag's last books are looked at for the three covers of its card (`tag_list`).
const COVERS_LOOKED_AT: i64 = 24;

/// One tag, as its list shows it.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TagLine {
    /// As the cards write it: a tag written with other capitals is another.
    pub name: String,
    pub books: i64,
    /// Three of its books, the last the index was given first, those another card of the page
    /// shows left for others (their covers: `lines`).
    pub firsts: Vec<i64>,
}

/// The library's tags, each with how many books have it, in an order, those found by what is
/// typed: a word by the tag's name (inside a word too, as on the Authors page), a field
/// (`author:tolkien`, `year:1990`…) by its books, a tag of a book the field finds.
///
/// Nothing is added to the index for it: a tag's count is the filters' (`facet_counts`, kept as
/// the books change), its books those of the labels' index (`labels_found`), and its key of order
/// is made here, at each question, for every tag (a few hundred, a few thousand in the largest
/// libraries: see the journal, "A page of tags"), as the wall grouped by tag makes its own. Only
/// the page asked is read whole.
pub fn tag_list(data: &Path, library: Option<&Path>, question: &GroupQuestion, now: i64) -> AppResult<Listed<TagLine>> {
    let by_size = match question.order.as_str() {
        "name" => false,
        "size" => true,
        other => return Err(AppError::new("unknownOrder", other)),
    };
    ordered_in(data, question.language.as_deref());
    let conn = index::open(data)?;
    if stale(&conn) {
        return Err(AppError::new("searchNotReady", ""));
    }
    let mut tags: Vec<(String, i64)> =
        conn.prepare_cached("SELECT value, books FROM facet_counts WHERE kind = 'tag' AND books > 0")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    let (words, rest) = group_words(library, &question.query);
    if !rest.is_empty() {
        let by_books = tags_named_in(&conn, data, library, &rest, now)?;
        tags.retain(|(name, _)| by_books.contains(name));
    }
    if !words.is_empty() {
        tags.retain(|(name, _)| named_by(name, &words));
    }
    let made = keys(&conn);
    // (on this thread: a few hundred names take a fraction of a millisecond, and giving work to the
    // other threads costs several on a busy Mac, were it six names: see the journal, "A page of
    // tags waited for threads it did not need")
    let mut keyed: Vec<(Vec<u8>, String, i64)> = tags.into_iter().map(|(name, books)| (made.key(&name), name, books)).collect();
    if by_size {
        keyed.sort_unstable_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)).then_with(|| a.1.cmp(&b.1)));
    } else {
        keyed.sort_unstable_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    }
    let total = keyed.len();
    let page = keyed.into_iter().skip(question.from).take(question.count.unwrap_or(usize::MAX));
    // three books of each, read backwards from the labels' index (no book sorted): the last given
    // to the index not yet shown by a card before it on the page, among its last COVERS_LOOKED_AT
    // (tags that share their books, "Science Fiction" and "Star Wars", would show the same covers)
    let mut firsts = conn.prepare_cached("SELECT book FROM labels WHERE kind = 'tag' AND value = ?1 ORDER BY book DESC LIMIT ?2")?;
    let mut shown: HashSet<i64> = HashSet::new();
    let rows = page
        .map(|(_, name, books)| {
            let last: Vec<i64> = firsts.query_map(params![&name, COVERS_LOOKED_AT], |r| r.get(0))?.collect::<Result<_, _>>()?;
            let mut chosen: Vec<i64> = last.iter().copied().filter(|book| !shown.contains(book)).take(3).collect();
            // (too few books not shown yet: the last ones, shown or not)
            for book in &last {
                if chosen.len() >= 3.min(last.len()) {
                    break;
                }
                if !chosen.contains(book) {
                    chosen.push(*book);
                }
            }
            shown.extend(&chosen);
            Ok(TagLine { name, books, firsts: chosen })
        })
        .collect::<AppResult<_>>()?;
    Ok(Listed { total, rows })
}

/// The tags of the books a query finds (see `named_in`): for many books, each one's tags as the wall
/// grouped by tag keeps them (`Members`, read once until the index is written to); for a few, their
/// labels read by their numbers.
fn tags_named_in(conn: &Connection, data: &Path, library: Option<&Path>, query: &str, now: i64) -> AppResult<HashSet<String>> {
    let written = index::writes();
    let asked = matching(conn, library, query, &Filters::default(), now)?;
    let ids = asked.ids(conn)?;
    // (many books: each book's tags, as the wall grouped by tag keeps them, made and kept here if
    // they are not; a few: their labels by number)
    let members = match kept_members(data, "tag", written) {
        Some(members) => Some(members),
        None => {
            let library_books: usize = conn.query_row("SELECT books FROM facet_counts WHERE kind = 'all' AND value = 'books'", [], |r| r.get::<_, i64>(0)).unwrap_or(0).max(0) as usize;
            if ids.len() * WALKED_FROM < library_books {
                None
            } else {
                let members = Arc::new(Members::of(conn, "tag")?);
                keep_members(data, "tag", written, members.clone());
                Some(members)
            }
        }
    };
    if let Some(members) = members {
        let mut met = vec![false; members.names.len()];
        for id in ids {
            let book = id as usize;
            if let (Some(from), Some(to)) = (members.from.get(book), members.from.get(book + 1)) {
                for group in &members.of[*from as usize..*to as usize] {
                    met[*group as usize] = true;
                }
            }
        }
        return Ok(members.names.iter().zip(met).filter(|(_, met)| *met).map(|(name, _)| name.clone()).collect());
    }
    let numbers = serde_json::to_string(&ids).map_err(|e| AppError::new("internal", e))?;
    // (`+l.kind`: each book's labels by number, not every tag's for each book)
    let mut stmt = conn.prepare_cached("SELECT l.value FROM json_each(?1) j CROSS JOIN labels l ON l.book = j.value WHERE +l.kind = 'tag'")?;
    let mut names = HashSet::new();
    let mut rows = stmt.query([&numbers])?;
    while let Some(row) = rows.next()? {
        // (a tag's name copied once, for the first of its books found)
        let name = row.get_ref(0)?.as_str().map_err(|e| AppError::new("internal", e))?;
        if !names.contains(name) {
            names.insert(name.to_string());
        }
    }
    Ok(names)
}

/// The books that have this tag, as the cards write it: each one's number and its card's id
/// (what says the number still names that book when it is written), by number.
pub fn tag_books(data: &Path, tag: &str) -> AppResult<Vec<(i64, String)>> {
    let conn = index::open(data)?;
    let mut stmt = conn.prepare_cached("SELECT b.id, b.uuid FROM labels l JOIN books b ON b.id = l.book WHERE l.kind = 'tag' AND l.value = ?1 ORDER BY l.book")?;
    Ok(stmt.query_map([tag], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?)
}

/// How many books have this tag (0 for a tag no book has).
pub fn tag_count(data: &Path, tag: &str) -> AppResult<i64> {
    let conn = index::open(data)?;
    Ok(conn.prepare_cached("SELECT books FROM facet_counts WHERE kind = 'tag' AND value = ?1")?.query_row([tag], |r| r.get(0)).unwrap_or(0).max(0))
}

/// The books' numbers of these reading keys (their cards' identities, `uuid`), each key with its
/// book: what the reading tabs are kept by. A key the index does not hold has none.
pub fn numbers_of(data: &Path, uuids: &[String]) -> AppResult<Vec<(String, i64)>> {
    let conn = index::open(data)?;
    let keys = serde_json::to_string(uuids).map_err(|e| AppError::new("internal", e))?;
    let mut stmt = conn.prepare_cached("SELECT uuid, id FROM books WHERE uuid IN (SELECT value FROM json_each(?1))")?;
    Ok(stmt.query_map([&keys], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?)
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
    pub aside: usize,
    pub organized: usize,
    /// The values of the library's own fields that have some to choose from (a text, a list, a
    /// choice, yes or no), by the field's identity: the most used, `OWN_COUNTS` at most.
    pub fields: BTreeMap<String, Vec<Count>>,
}

/// How many values of a field of one's own the filters' lists hold.
const OWN_COUNTS: i64 = 40;

/// The filters' lists. Read from counts the index keeps as the books change (`count`), not
/// counted again at each asking: at 100,000 books, counting took 113 ms, and the window asks
/// after each change of a book.
pub fn facets(data: &Path) -> AppResult<Facets> {
    let conn = index::open(data)?;
    if stale(&conn) {
        return Err(AppError::new("searchNotReady", ""));
    }
    let mut out = Facets::default();
    let mut stmt = conn.prepare_cached("SELECT kind, value, books FROM facet_counts WHERE kind IN ('all', 'format', 'lang', 'publisher', 'tag') AND books > 0 ORDER BY kind, books DESC, value")?;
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
                "aside" => out.aside = books,
                "organized" => out.organized = books,
                _ => {}
            },
            _ => {}
        }
    }
    let mut own = conn.prepare_cached("SELECT value, books FROM facet_counts WHERE kind = ?1 AND books > 0 ORDER BY books DESC, value LIMIT ?2")?;
    for (id, kind) in own_known(&conn).live {
        if in_words(&kind) || kind == Kind::YesNo.name() {
            let counts: Vec<Count> = own.query_map(params![own_kind(&id), OWN_COUNTS], |r| Ok(Count { value: r.get(0)?, books: r.get::<_, i64>(1)? as usize }))?.collect::<Result<_, _>>()?;
            if !counts.is_empty() {
                out.fields.insert(id, counts);
            }
        }
    }
    // "language unknown" always last
    out.languages.sort_by_key(|c| c.value == NO_LANGUAGE);
    (out.year_from, out.year_to) = conn.query_row("SELECT min(year), max(year) FROM facts", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(out)
}

/// The names of one kind the library's books carry (`authors`, `series`, `cycles`, `tags`,
/// `publishers`, or `field:` and the identity of a field of one's own), the most books first: what
/// a box typed by hand completes itself with.
pub fn names(data: &Path, kind: &str) -> AppResult<Vec<Count>> {
    let conn = index::open(data)?;
    if stale(&conn) {
        return Err(AppError::new("searchNotReady", ""));
    }
    let counted = "SELECT value, books FROM facet_counts WHERE kind = ?1 AND books > 0 ORDER BY books DESC, value";
    let (text, of) = match kind {
        "authors" => ("SELECT name, books FROM author_rows ORDER BY books DESC, name", None),
        "series" => ("SELECT name, books FROM series_rows ORDER BY books DESC, name", None),
        "cycles" => ("SELECT cycle, count(*) AS books FROM book_order WHERE cycle IS NOT NULL GROUP BY cycle ORDER BY books DESC, cycle", None),
        "tags" => (counted, Some("tag".to_string())),
        "publishers" => (counted, Some("publisher".to_string())),
        _ => match kind.strip_prefix("field:") {
            Some(id) => (counted, Some(own_kind(id))),
            None => return Err(AppError::new("unknownGrouping", kind)),
        },
    };
    let mut stmt = conn.prepare_cached(text)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(of), |r| Ok(Count { value: r.get(0)?, books: r.get::<_, i64>(1)? as usize }))?;
    Ok(rows.collect::<Result<_, _>>()?)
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
    fn an_author_is_the_letters_of_their_name() {
        // (the same names as `personOf`'s test in `src/library.test.ts`)
        for name in ["Ursula K. Le Guin", "Ursula K. le Guin", "Ursula K Le Guin", "Ursula K. LeGuin", "URSULA K. LE GUIN"] {
            assert_eq!(person(name), "ursulakleguin", "{name}");
        }
        assert_eq!(person("R.A. Salvatore"), person("R. A. Salvatore"));
        assert_eq!(person("George R. R. Martin"), person("George R R Martin"));
        assert_eq!(person("Jean-Jacques Rousseau"), person("Jean Jacques Rousseau"));
        assert_eq!(person("Stanisław Lem"), person("Stanislaw Lem"));
        assert_eq!(person("J. R. R. トールキン"), "jrrトールキン");
        // what is not one: a letter more, and the order of the names
        assert_ne!(person("Iain M. Banks"), person("Iain Banks"));
        assert_ne!(person("Martin, George R. R."), person("George R. R. Martin"));
        // the price: a short first name and initials
        assert_eq!(person("Ed Greenwood"), person("E. D. Greenwood"));
        assert_eq!(person("…"), "…");
        assert_eq!(persons(&["Neil Gaiman".into(), "Terry Pratchett".into(), "NEIL GAIMAN.".into()]), [("Neil Gaiman", "neilgaiman".to_string()), ("Terry Pratchett", "terrypratchett".to_string())]);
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
    fn words_typed_joined_or_apart_find_the_same() {
        let (tmp, library, data) = library("joined");
        let all = Filters::default();
        // a card that writes the name joined, beside "Ursula K. Le Guin"'s "Les Dépossédés"
        put(&library, "Other/Lavinia", &|c| {
            c.title = "Lavinia".into();
            c.authors = vec!["Ursula K. LeGuin".into()];
            c.series = Some(SeriesRef { name: "Dragon Lance".into(), index: Some(1.0) });
        });
        index::scan(&library, &data, |_, _| {}).unwrap();
        let both = ["Lavinia", "Les Dépossédés"];
        for query in ["leguin", "le guin", "Le Guin", "LeGuin", "k leguin", "k le guin", "ursula k. le guin", "Le-Guin", "author:leguin", "author:le-guin", "leg"] {
            assert_eq!(sorted(titles(&data, query, &all)), both, "{query}");
        }
        // what is typed in quotes is kept as it is
        assert_eq!(titles(&data, "\"le guin\"", &all), ["Les Dépossédés"]);
        // a name of the series, a title, joined or apart
        assert_eq!(titles(&data, "dragonlance", &all), ["Lavinia"]);
        assert_eq!(titles(&data, "dragon lance", &all), ["Lavinia"]);
        // left out, joined as well
        assert_eq!(titles(&data, "-leguin", &all).len(), 4);
        // two words joined are only next to each other in one name
        assert_eq!(titles(&data, "guinlavinia", &all), Vec::<String>::new());
        assert_eq!(titles(&data, "lavinia leguin", &all), ["Lavinia"]);
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn two_authors_written_in_one_name_are_two() {
        let (tmp, library, data) = library("apart");
        put(&library, "Other/Songs", &|c| {
            c.title = "Songs of the Dying Earth".into();
            c.authors = vec!["George R. R. Martin;Lisa Tuttle".into(), "Ian Edginton / D'Israeli".into(), " ; ".into()];
        });
        index::scan(&library, &data, |_, _| {}).unwrap();
        let book = index::load(&data).unwrap().into_iter().find(|b| b.title == "Songs of the Dying Earth").unwrap();
        assert_eq!(book.authors, ["George R. R. Martin", "Lisa Tuttle", "Ian Edginton", "D'Israeli"]);
        assert_eq!(book.author_sort, "Martin, George R. R. & Tuttle, Lisa & Edginton, Ian & D'Israeli");
        let names = |query: &str| -> Vec<String> {
            author_list(&data, Some(&library), &GroupQuestion { query: query.into(), order: "name".into(), ..Default::default() }, NOW).unwrap().rows.into_iter().map(|r| r.name).collect()
        };
        assert_eq!(names("tuttle"), ["Lisa Tuttle"]);
        assert_eq!(names("george"), ["George R. R. Martin"]);
        assert_eq!(names("israeli"), ["D'Israeli"]);
        assert_eq!(titles(&data, "author:tuttle", &Filters::default()), ["Songs of the Dying Earth"]);
        // (the card keeps them as they were written, until the book is changed)
        assert_eq!(Card::read(&library.join("Other/Songs")).unwrap().authors[0], "George R. R. Martin;Lisa Tuttle");
        assert_eq!(crate::calibre::split_authors(&["Martin, George R. R.".into()]), ["Martin, George R. R."]);
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn the_words_two_by_two() {
        assert_eq!(joined("Ursula K. Le Guin"), ["ursulak", "kle", "leguin"]);
        assert_eq!(joined("Mort"), Vec::<String>::new());
        // (a character of a script written without spaces is a word of its own already)
        assert_eq!(joined("J. R. R. トールキン"), ["jr", "rr"]);
        assert_eq!(with_joined(&["The Hobbit", "Le Guin"]), "the hobbit ; le guin ; thehobbit leguin");
        assert_eq!(with_joined(&["Mort"]), "mort");
        let words = |list: &[&str]| -> Vec<(String, Option<(&'static str, String)>)> { list.iter().map(|w| (format!("\"{w}\"*"), Some(("", w.to_string())))).collect() };
        assert_eq!(joined_or_apart(words(&["le"])), ["\"le\"*"]);
        assert_eq!(joined_or_apart(words(&["le", "guin"])), [r#"((("le"*) AND ("guin"*)) OR ("leguin"*))"#]);
        // a word in a field, or left out, is not joined to its neighbours
        let mut mixed = words(&["le"]);
        mixed.push(("authors : \"guin\"*".into(), Some(("authors", "guin".into()))));
        assert_eq!(joined_or_apart(mixed), ["\"le\"*", "authors : \"guin\"*"]);
        // a long run is cut
        assert_eq!(joined_or_apart(words(&["a", "b", "c", "d", "e", "f", "g"])).len(), 2);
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
        assert_eq!(titles(&data, "wolkien", &Filters::default()), Vec::<String>::new());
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
    fn names_what_the_books_carry() {
        let (tmp, library, data) = library("names");
        let of = |kind: &str| names(&data, kind).unwrap().into_iter().map(|c| (c.value, c.books)).collect::<Vec<_>>();
        let has = |kind: &str, name: &str| of(kind).iter().any(|(value, _)| value == name);
        assert!(has("authors", "Terry Pratchett") && has("series", "Discworld") && has("publishers", "Gollancz"));
        assert!(has("cycles", "Death") && !has("series", "Death"));
        assert_eq!(of("tags"), facets(&data).unwrap().tags.into_iter().map(|c| (c.value, c.books)).collect::<Vec<_>>());
        for kind in ["authors", "series", "cycles", "tags", "publishers"] {
            assert!(of(kind).windows(2).all(|two| two[0].1 >= two[1].1), "{kind}: the most books first");
        }
        assert_eq!(of("field:none"), []);
        assert_eq!(names(&data, "colour").unwrap_err().code, "unknownGrouping");
        // a name no book has any more is not offered again
        let mort = index::load(&data).unwrap().into_iter().find(|b| b.title == "Mort").unwrap();
        let dir = library.join(&mort.path);
        let mut card = Card::read(&dir).unwrap();
        card.cycle = Some(SeriesRef { name: "Mort and Susan".into(), index: None });
        card.publisher = None;
        card.write(&dir).unwrap();
        index::refresh(&library, &data, mort.id, &mort.path).unwrap();
        assert!(has("cycles", "Mort and Susan") && !has("cycles", "Death") && !has("publishers", "Gollancz"));
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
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
            // (one author, their name written with other capitals on one of their books)
            c.authors = vec!["Neil GAIMAN".into()];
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
            "books": rows("SELECT o.book, title_sort, title_key, author_sort, author_key, series, series_key, series_index, cycle, cycle_key, cycle_index, published, o.added, o.rating, read, languages, languages_key, tags, tags_key, formats, formats_key FROM book_order o JOIN facts f ON f.book = o.book ORDER BY o.book"),
            "series": rows("SELECT name, key, books, first_year, last_year, firsts, authors FROM series_rows ORDER BY name"),
            "authors": rows("SELECT name, sort, key, books, series, first_year, last_year, firsts FROM author_rows ORDER BY person"),
        })
    }

    /// The same, computed from every book as the window has it, in the language the index orders in.
    fn computed_groups(data: &Path, language: &str) -> serde_json::Value {
        let books = index::load(data).unwrap();
        let key = |text: &str| order::key(language, text).iter().map(|x| format!("{x:02x}")).collect::<String>();
        let hex = |text: &str| serde_json::Value::from(key(text));
        // (a book's place in its series: its number, one without a number after those that have one)
        let place = |b: &crate::calibre::Book| b.series.as_ref().map_or(0.0, |_| series_place(b.series_index, b.pubdate.as_deref()));
        let none = named;
        let year = |b: &crate::calibre::Book| b.pubdate.as_deref().and_then(|d| d.get(..4)).and_then(|y| y.parse::<i64>().ok());
        let title = |b: &crate::calibre::Book| if b.sort.is_empty() { b.title.clone() } else { b.sort.clone() };
        let rows: Vec<serde_json::Value> = books
            .iter()
            .map(|b| {
                let author = if b.author_sort.is_empty() { b.authors.join(" & ") } else { b.author_sort.clone() };
                let series = none(b.series.as_deref());
                let cycle = b.custom_series.first().filter(|c| !c.value.is_empty());
                // (the last columns of the table, as it shows them: the languages and formats one
                // after another, the tags with commas)
                let joined = |list: &[String], with: &str| Some(list.join(with)).filter(|text| !text.is_empty());
                let (languages, tags, formats) = (joined(&b.languages, " "), joined(&b.tags, ", "), joined(&b.formats, " "));
                serde_json::json!([
                    b.id,
                    title(b),
                    hex(&title(b)),
                    author,
                    hex(&author),
                    series,
                    series.map(hex),
                    series.and(b.series_index),
                    cycle.map(|c| c.value.clone()),
                    cycle.map(|c| hex(&c.value)),
                    cycle.and_then(|c| c.index),
                    none(b.pubdate.as_deref()),
                    none(b.added.as_deref()),
                    b.rating,
                    b.read,
                    languages,
                    languages.as_deref().map(hex),
                    tags,
                    tags.as_deref().map(hex),
                    formats,
                    formats.as_deref().map(hex),
                ])
            })
            .collect();
        let range = |years: Vec<i64>| (years.iter().min().copied(), years.iter().max().copied());
        // who a book's authors are (`person`), each once
        let who = |b: &crate::calibre::Book| b.authors.iter().map(|name| person(name)).collect::<BTreeSet<_>>();
        // the name each is shown under: as the most of their books write it, then the first in plain order
        let mut written: std::collections::BTreeMap<String, std::collections::BTreeMap<&str, usize>> = Default::default();
        for b in &books {
            let mut seen = BTreeSet::new();
            for name in b.authors.iter().filter(|name| seen.insert(person(name))) {
                *written.entry(person(name)).or_default().entry(name).or_default() += 1;
            }
        }
        let shown: std::collections::BTreeMap<String, String> =
            written.into_iter().map(|(person, ways)| (person, ways.iter().max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0))).unwrap().0.to_string())).collect();
        // the series: by their name as written, their books by number then title
        let mut by_series: std::collections::BTreeMap<String, Vec<&crate::calibre::Book>> = Default::default();
        for b in books.iter().filter(|b| none(b.series.as_deref()).is_some()) {
            by_series.entry(b.series.clone().unwrap()).or_default().push(b);
        }
        let series: Vec<serde_json::Value> = by_series
            .into_iter()
            .map(|(name, mut own)| {
                own.sort_by(|a, b| place(a).total_cmp(&place(b)).then(key(&title(a)).cmp(&key(&title(b)))).then(a.id.cmp(&b.id)));
                let (first, last) = range(own.iter().filter_map(|b| year(b)).collect());
                let firsts = serde_json::to_string(&own.iter().take(3).map(|b| b.id).collect::<Vec<_>>()).unwrap();
                // its authors: the most books first, then the first book of theirs, then the name
                let mut counts: std::collections::BTreeMap<String, (usize, f64)> = Default::default();
                for b in &own {
                    for person in who(b) {
                        let count = counts.entry(person).or_insert((0, f64::MAX));
                        *count = (count.0 + 1, count.1.min(place(b)));
                    }
                }
                let mut authors: Vec<(&String, (usize, f64))> = counts.iter().map(|(person, count)| (&shown[person], *count)).collect();
                authors.sort_by(|(a, x), (b, y)| y.0.cmp(&x.0).then(x.1.total_cmp(&y.1)).then(a.cmp(b)));
                let authors = serde_json::to_string(&authors.iter().take(3).map(|(name, _)| name).collect::<Vec<_>>()).unwrap();
                serde_json::json!([name, hex(&name), own.len(), first, last, firsts, authors])
            })
            .collect();
        // the authors, as `buildAuthors` makes them: by who they are, books in reading order
        let mut by_author: std::collections::BTreeMap<String, (Option<String>, Vec<&crate::calibre::Book>)> = Default::default();
        for b in &books {
            for person in who(b) {
                let entry = by_author.entry(person).or_default();
                if b.authors.len() == 1 && !b.author_sort.is_empty() {
                    entry.0 = Some(b.author_sort.clone());
                }
                entry.1.push(b);
            }
        }
        let reading = |a: &&crate::calibre::Book, b: &&crate::calibre::Book| {
            let series = |x: &crate::calibre::Book| none(x.series.as_deref()).map(key);
            (series(a).is_none().cmp(&series(b).is_none()))
                .then(series(a).cmp(&series(b)))
                .then(place(a).total_cmp(&place(b)))
                .then(a.pubdate.clone().unwrap_or("9999".into()).cmp(&b.pubdate.clone().unwrap_or("9999".into())))
                .then(key(&title(a)).cmp(&key(&title(b))))
                .then(a.id.cmp(&b.id))
        };
        let authors: Vec<serde_json::Value> = by_author
            .into_iter()
            .map(|(person, (sort, mut own))| {
                let name = shown[&person].clone();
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

        // one author whose name is written with other capitals on some books: one row, under the
        // name the most of their books give them
        let gaimans = || -> Vec<String> {
            let rows = kept_groups(&data);
            rows["authors"].as_array().unwrap().iter().map(|row| row[0].as_str().unwrap().to_string()).filter(|name| person(name) == "neilgaiman").collect()
        };
        let authors_of = |series: &str| kept_groups(&data)["series"].as_array().unwrap().iter().find(|row| row[0] == series).unwrap()[6].as_str().unwrap().to_string();
        assert_eq!(gaimans(), ["Neil Gaiman"]);
        assert_eq!(authors_of("Sandman"), r#"["Neil Gaiman"]"#);
        // more of their books write it the other way (none of them in a series): the row is under
        // that name, and so are the series they are in. (In a folder of another name: some
        // systems take "Neil GAIMAN" for the folder "Neil Gaiman".)
        let places: Vec<String> = ["Coraline", "Stardust", "Neverwhere"].iter().map(|title| format!("Capitals/{title}")).collect();
        for place in &places {
            put(&library, place, &|c| c.authors = vec!["Neil GAIMAN".into()]);
        }
        index::read_places(&library, &data, &places, &[]).unwrap();
        check("an author's name written another way by the most of their books");
        assert_eq!(gaimans(), ["Neil GAIMAN"]);
        assert_eq!((authors_of("Sandman").as_str(), authors_of("sandman").as_str()), (r#"["Neil GAIMAN"]"#, r#"["Neil GAIMAN"]"#));
        // one author named three times on a book, in three ways: the book is theirs once
        put(&library, "Capitals/Twice", &|c| c.authors = vec!["Neil Gaiman".into(), "NEIL GAIMAN".into(), "Neil Gaïman.".into()]);
        index::read_places(&library, &data, &["Capitals/Twice".into()], &[]).unwrap();
        check("an author named twice on a book");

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

        // an index made before who the authors are was kept (`person`): it is given the column,
        // and the rows of series and authors are made again, without a card read again
        index::close(&data);
        rusqlite::Connection::open(index::index_path(&data))
            .unwrap()
            .execute_batch(
                "DROP INDEX book_authors_person;
                 DROP INDEX book_authors_book_person;
                 ALTER TABLE book_authors DROP COLUMN person;
                 DELETE FROM meta WHERE key = 'persons';
                 CREATE INDEX book_authors_name ON book_authors (name);
                 INSERT INTO book_authors (book, name, alone) SELECT book, 'NEIL GAIMAN', alone FROM book_authors WHERE name = 'Neil Gaiman' AND NOT alone;
                 DROP TABLE author_rows;
                 CREATE TABLE author_rows (name TEXT PRIMARY KEY, sort TEXT NOT NULL, key BLOB, books INTEGER NOT NULL, series INTEGER NOT NULL, first_year INTEGER, last_year INTEGER, firsts TEXT NOT NULL) WITHOUT ROWID;
                 INSERT INTO author_rows (name, sort, books, series, firsts) VALUES ('Neil Gaiman', 'Gaiman, Neil', 3, 2, '[]'), ('Neil GAIMAN', 'GAIMAN, Neil', 1, 1, '[]');",
            )
            .unwrap();
        assert!(!index::stale(&data));
        check("an index made before the authors' persons");
        // one whose persons were made by another rule (capitals alone): made again
        index::close(&data);
        rusqlite::Connection::open(index::index_path(&data))
            .unwrap()
            .execute_batch(
                "INSERT INTO book_authors (book, name, person, alone) SELECT book, 'Neil  Gaiman.', '', alone FROM book_authors WHERE name = 'Neil Gaiman' AND NOT alone;
                 UPDATE book_authors SET person = lower(name);
                 UPDATE meta SET value = 'capitals' WHERE key = 'persons';",
            )
            .unwrap();
        assert!(!index::stale(&data));
        check("an index whose persons were made by another rule");
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn each_order_walks_an_index() {
        let (tmp, _, data) = grouped_library("orders");
        let conn = index::open(&data).unwrap();
        let facts: Vec<(i64, Vec<Option<Value>>)> = {
            let mut stmt = conn
                .prepare("SELECT book, added, title_key, author_key, published, series_key, series_index, cycle_key, cycle_index, rating, languages_key, tags_key, formats_key, series_place FROM book_order")
                .unwrap();
            stmt.query_map([], |r| Ok((r.get(0)?, (1..14).map(|i| r.get::<_, Option<Value>>(i)).collect::<Result<Vec<_>, _>>()?))).unwrap().map(Result::unwrap).collect()
        };
        // each part's books in their order, as SQLite compares values (NULL first, then numbers,
        // text, bytes), each column of the order one way or the other
        let column = |name: &str| {
            ["added", "title_key", "author_key", "published", "series_key", "series_index", "cycle_key", "cycle_index", "rating", "languages_key", "tags_key", "formats_key", "series_place"]
                .iter()
                .position(|c| *c == name)
        };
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
        // (the reading order of an author's shelf is put in order, never walked: see its own test)
        for name in ORDERS.into_iter().filter(|name| !SORTED_ONLY.contains(name)) {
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
        assert!(walked >= 2 * (ORDERS.len() - SORTED_ONLY.len()));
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

    // ------------------------------------------------ One question (session 24)

    /// The tests' "now": 2026-11-18.
    const NOW: i64 = 1_795_000_000;

    fn question(query: &str, filters: Filters, order: &str, descending: bool) -> Question {
        Question { query: query.into(), filters, order: order.into(), descending, ..Default::default() }
    }

    /// The e-readers of the tests: a Kobo holding Mort and Guards! Guards!, a Kindle The Hobbit.
    fn with_readers(library: &Path, data: &Path) {
        let books = index::load(data).unwrap();
        let uuid = |title: &str| books.iter().find(|b| b.title == title).unwrap().uuid.clone().unwrap();
        let readers = library.join(crate::device::shelf::READERS_DIR);
        fs::create_dir_all(&readers).unwrap();
        for (key, held) in [("kobo", vec![uuid("Mort"), uuid("Guards! Guards!")]), ("kindle", vec![uuid("The Hobbit")])] {
            let known = crate::device::shelf::Remembered { key: key.into(), name: key.into(), books: held, ..Default::default() };
            fs::write(readers.join(format!("{key}.json")), serde_json::to_vec(&known).unwrap()).unwrap();
        }
    }

    #[test]
    fn books_set_aside_are_found_and_books_finished_put_in_order() {
        let (tmp, library, data) = grouped_library("finished");
        let titled = |id: i64| index::load(&data).unwrap().into_iter().find(|b| b.id == id).unwrap().title;
        let id_of = |title: &str| index::load(&data).unwrap().into_iter().find(|b| b.title == title).unwrap().id;
        let (mort, guards, hobbit) = (id_of("Mort"), id_of("Guards! Guards!"), id_of("The Hobbit"));
        let books = index::load(&data).unwrap().len();
        let done = |id, days: &[&str]| drop(marks::set_finished(&library, &data, id, &days.iter().map(|day| day.to_string()).collect::<Vec<_>>(), NOW, &mut Vec::new()).unwrap());
        done(mort, &["2020-01-01", "2026-03-14"]);
        done(guards, &["2026-02-01"]);
        done(hobbit, &["2019-05-05"]);
        let ask_for = |query: &str, filters: Filters, descending| ask(&data, Some(&library), &question(query, filters, "finished", descending), NOW).unwrap().ids;
        // by the last day of each; the books with none after, whichever the way
        let (latest, oldest) = (ask_for("", Filters::default(), true), ask_for("", Filters::default(), false));
        assert_eq!((&latest[..3], &oldest[..3]), (&[mort, guards, hobbit][..], &[hobbit, guards, mort][..]));
        assert_eq!((latest.len(), &latest[3..]), (books, &oldest[3..]));
        // a search narrows them, and one unmarked goes with the others
        marks::set_read(&library, &data, mort, false, None, NOW, &mut Vec::new()).unwrap();
        let latest = ask_for("pratchett", Filters::default(), true);
        assert_eq!(latest[0], guards);
        assert!(latest.contains(&mort) && !latest.contains(&hobbit));

        marks::set_aside(&library, &data, mort, true, NOW, &mut Vec::new()).unwrap();
        let aside = || Filters { read: Some("aside".into()), ..Default::default() };
        assert_eq!((ask_for("", aside(), true), ask_for("read:aside", Filters::default(), true)), (vec![mort], vec![mort]));
        assert!(ask_for("", Filters { read: Some("unread".into()), ..Default::default() }, true).contains(&mort), "not finished");
        assert!(!ask_for("", Filters { read: Some("reading".into()), ..Default::default() }, true).contains(&mort));
        assert_eq!(facets(&data).unwrap().aside, 1);
        marks::set_aside(&library, &data, mort, false, NOW, &mut Vec::new()).unwrap();
        assert_eq!((facets(&data).unwrap().aside, titled(mort)), (0, "Mort".to_string()));
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_question_answers_what_the_search_finds_in_the_order_asked() {
        let (tmp, library, data) = grouped_library("ask");
        with_readers(&library, &data);
        let two_filters = Filters { tags: vec!["Fantasy".into()], read: Some("unread".into()), ..Default::default() };
        let asked: Vec<(&str, Filters)> = vec![
            ("", Filters::default()),
            ("pratchett", Filters::default()),
            ("s", Filters::default()),
            ("", two_filters.clone()),
            ("t", two_filters),
            ("-sandman", Filters { year_from: Some(1950), ..Default::default() }),
            ("", Filters { reader: Some("kobo".into()), ..Default::default() }),
            ("", Filters { reader: Some(NO_READER.into()), ..Default::default() }),
            ("", Filters { reader: Some("a reader never seen".into()), ..Default::default() }),
            ("nothing is called this", Filters::default()),
        ];
        let mut answered = 0;
        for (query, filters) in &asked {
            // what the search finds, as a set
            let found: HashSet<i64> = find(&data, Some(&library), query, filters, NOW).unwrap().ids.into_iter().collect();
            for order in ORDERS {
                for descending in [false, true] {
                    let ids = ask(&data, Some(&library), &question(query, filters.clone(), order, descending), NOW).unwrap();
                    // the books found, in the index's order of every book
                    let expected: Vec<i64> = in_order(&data, order, descending).unwrap().into_iter().filter(|id| found.contains(id)).collect();
                    assert_eq!(ids.ids, expected, "{query:?} {filters:?} {order} {descending}");
                    assert!(!ids.ranked);
                    answered += 1;
                }
            }
        }
        assert_eq!(answered, asked.len() * ORDERS.len() * 2);
        // a library of many books, where most are walked through and few are sorted
        let some = |n: usize| (0..n).map(|k| k as i64 + 1).collect::<Vec<_>>();
        let conn = index::open(&data).unwrap();
        for order in ORDERS {
            for descending in [false, true] {
                let parts = ordered(order, descending).unwrap();
                let all = in_order(&data, order, descending).unwrap();
                assert_eq!(walk(&conn, &parts, |_| true).unwrap(), all);
                let few: HashSet<i64> = some(4).into_iter().collect();
                let walked = walk(&conn, &parts, |id| few.contains(&id)).unwrap();
                assert_eq!(put_in_order(&conn, &parts, &some(4)).unwrap(), walked, "{order} {descending}: sorted as walked");
            }
        }
        drop(conn);
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_question_with_words_puts_the_best_first_when_asked() {
        let (tmp, library, data) = grouped_library("relevance");
        let by_relevance = |query: &str| ask(&data, Some(&library), &Question { relevance: true, ..question(query, Filters::default(), "title", false) }, NOW).unwrap();
        // words: in order of relevance, as the search gives them
        let found = find(&data, Some(&library), "sandman", &Filters::default(), NOW).unwrap();
        assert!(found.ranked);
        let asked = by_relevance("sandman");
        assert!(asked.ranked);
        assert_eq!(asked.ids, found.ids);
        // no word: in the order asked
        let asked = by_relevance("");
        assert!(!asked.ranked);
        assert_eq!(asked.ids, in_order(&data, "title", false).unwrap());
        // more books than are ranked: in the order asked
        let conn = index::open(&data).unwrap();
        let books: i64 = conn.query_row("SELECT count(*) FROM books", [], |r| r.get(0)).unwrap();
        drop(conn);
        assert!(books as usize <= RANKED);
        // a word with a slip of the keyboard: corrected, and said
        let asked = ask(&data, Some(&library), &question("sandmen", Filters::default(), "title", false), NOW).unwrap();
        assert_eq!(asked.corrected, vec![Correction { typed: "sandmen".into(), used: vec!["sandman".into()] }]);
        assert_eq!(asked.ids.len(), 2);
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn the_answer_is_sent_as_bytes() {
        let bytes = |asked: &Asked| asked.to_bytes().unwrap();
        let word = |b: &[u8], at: usize| u32::from_le_bytes(b[at..at + 4].try_into().unwrap());
        let empty = bytes(&Asked::default());
        assert_eq!(empty, [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        let asked = Asked { ids: vec![7, 70_000, 1], ranked: true, corrected: vec![] };
        let b = bytes(&asked);
        assert_eq!(b.len(), 12 + 12);
        assert_eq!((word(&b, 0), word(&b, 4), word(&b, 8)), (ASKED_LAYOUT, 3, 1));
        assert_eq!((word(&b, 12), word(&b, 16), word(&b, 20)), (7, 70_000, 1));
        let corrected = Asked { ids: vec![2], ranked: false, corrected: vec![Correction { typed: "dnue".into(), used: vec!["dune".into()] }] };
        let b = bytes(&corrected);
        assert_eq!(std::str::from_utf8(&b[16..]).unwrap(), r#"[{"typed":"dnue","used":["dune"]}]"#);
        // 100,000 books: 400 KB and twelve bytes
        let many = Asked { ids: (1..=100_000).collect(), ..Default::default() };
        assert_eq!(bytes(&many).len(), 400_012);
        assert!(Asked { ids: vec![1 << 33], ..Default::default() }.to_bytes().is_err());
    }

    #[test]
    fn the_ordered_question_with_filters_walks_indexes() {
        let (tmp, library, data) = grouped_library("plan");
        let conn = index::open(&data).unwrap();
        let plan = |text: &str, args: &[Value]| -> String {
            conn.prepare(&format!("EXPLAIN QUERY PLAN {text}"))
                .unwrap()
                .query_map(params_from_iter(args.iter()), |r| r.get::<_, String>(3))
                .unwrap()
                .map(Result::unwrap)
                .collect::<Vec<_>>()
                .join(" / ")
        };
        // the books found: those of the tag, through its index, then each one's other filters by its
        // number, nothing sorted
        let filters = Filters { tags: vec!["Fantasy".into()], year_from: Some(1950), ..Default::default() };
        let asked = matching(&conn, Some(&library), "", &filters, NOW).unwrap();
        let found = plan(&format!("SELECT {book} FROM {}{} ORDER BY {book}", asked.from(), asked.filter(), book = asked.book()), &asked.args);
        assert!(found.contains("SEARCH f USING INTEGER PRIMARY KEY (rowid=?)") && found.contains("SEARCH l USING COVERING INDEX labels_found (kind=? AND value=?)"), "{found}");
        assert!(!found.contains("TEMP B-TREE") && !found.contains("SCAN"), "{found}");
        // several labels: the books of each read from the index alone, kept when in all
        let labels = Filters { tags: vec!["Fantasy".into()], languages: vec!["en".into()], formats: vec!["EPUB".into()], ..Default::default() };
        let asked = matching(&conn, Some(&library), "", &labels, NOW).unwrap();
        let found = plan(&format!("SELECT {book} FROM {}{} ORDER BY {book}", asked.from(), asked.filter(), book = asked.book()), &asked.args);
        assert!(found.contains("INTERSECT") && found.matches("COVERING INDEX labels_found").count() == 3, "{found}");
        assert!(!found.contains("TEMP B-TREE") && !found.contains("SCAN"), "{found}");
        // with a word: the full-text table first
        let asked = matching(&conn, Some(&library), "pratchett", &filters, NOW).unwrap();
        let found = plan(&format!("SELECT {book} FROM {}{} ORDER BY {book}", asked.from(), asked.filter(), book = asked.book()), &asked.args);
        assert!(found.starts_with("SCAN search VIRTUAL TABLE"), "{found}");
        // a word alone: the full-text table alone
        let asked = matching(&conn, Some(&library), "pratchett", &Filters::default(), NOW).unwrap();
        let alone = plan(&format!("SELECT {book} FROM {}{} ORDER BY {book}", asked.from(), asked.filter(), book = asked.book()), &asked.args);
        assert!(alone.starts_with("SCAN search VIRTUAL TABLE") && !alone.contains(" / "), "{alone}");
        // then in order: few books, found by number and sorted; many, by a walk of the order's index
        for order in ORDERS {
            for descending in [false, true] {
                for part in ordered(order, descending).unwrap() {
                    let few = plan(&sorted_part(&part), &[Value::Text("[1,2]".into())]);
                    assert!(few.contains("SEARCH o USING INTEGER PRIMARY KEY (rowid=?)"), "{order} {descending}: {few}");
                    assert!(!few.contains("SCAN o"), "{order} {descending}: {few}");
                    // (as `walk` asks: an order down with its ties up, all the way down)
                    if SORTED_ONLY.contains(&order) {
                        continue;
                    }
                    let (walked, first) = walked(&part);
                    assert_eq!(first.is_some(), descending && order != "added" && part.order.contains(" DESC"), "{order}: {walked}");
                    let many = plan(&format!("SELECT o.book, {} FROM book_order o WHERE {} ORDER BY {walked}", first.unwrap_or("1"), part.holds), &[]);
                    assert!(many.contains("INDEX order_"), "{order} {descending}: {many}");
                    assert!(!many.contains("TEMP B-TREE"), "{order} {descending}: {many}");
                }
            }
        }
        // the lines: each book by its number, its readers by its identity
        let lines = plan("SELECT b.id, r.reader FROM books b JOIN reader_books r ON r.uuid = b.uuid WHERE b.id IN (SELECT value FROM json_each(?1)) ORDER BY r.reader", &[Value::Text("[1]".into())]);
        assert!(lines.contains("SEARCH b USING INTEGER PRIMARY KEY (rowid=?)") && lines.contains("reader_books_uuid"), "{lines}");
        drop(conn);
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn empty_and_unknown_answer_without_fault() {
        // a library with no book
        let tmp = std::env::temp_dir().join(format!("armarius-find-empty-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data) = (tmp.join("library"), tmp.join("data"));
        ensure_marker(&library, 0).unwrap();
        index::scan(&library, &data, |_, _| {}).unwrap();
        for order in ORDERS {
            for query in ["", "a", "dune"] {
                let asked = ask(&data, Some(&library), &question(query, Filters { tags: vec!["x".into()], ..Default::default() }, order, true), NOW).unwrap();
                assert!(asked.ids.is_empty());
                assert!(ask(&data, Some(&library), &question(query, Filters::default(), order, false), NOW).unwrap().ids.is_empty());
            }
        }
        assert!(lines(&data, Some(&library), &[]).unwrap().is_empty());
        assert!(lines(&data, Some(&library), &[1, 2, 3]).unwrap().is_empty());
        let group = |query: &str| GroupQuestion { query: query.into(), order: "name".into(), ..Default::default() };
        assert_eq!(series_list(&data, Some(&library), &group(""), NOW).unwrap(), Listed { total: 0, rows: vec![] });
        assert_eq!(author_list(&data, Some(&library), &group("tag:fantasy"), NOW).unwrap(), Listed { total: 0, rows: vec![] });
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);

        // a library with books: numbers and readers not known, orders not known
        let (tmp, library, data) = grouped_library("unknown");
        let unknown_reader = Filters { reader: Some("a reader never seen".into()), ..Default::default() };
        assert!(ask(&data, Some(&library), &question("", unknown_reader, "title", false), NOW).unwrap().ids.is_empty());
        assert!(lines(&data, Some(&library), &[9_999_999, -1]).unwrap().is_empty());
        assert_eq!(ask(&data, Some(&library), &question("", Filters::default(), "shoe size", false), NOW).unwrap_err().code, "unknownOrder");
        assert_eq!(series_list(&data, Some(&library), &GroupQuestion { order: "colour".into(), ..Default::default() }, NOW).unwrap_err().code, "unknownOrder");
        // rows past the end
        let past = series_list(&data, Some(&library), &GroupQuestion { order: "name".into(), from: 50, count: Some(10), ..Default::default() }, NOW).unwrap();
        assert_eq!((past.total, past.rows.len()), (3, 0));
        // a language no one knows: ordered as the root of the collation, without fault
        assert_eq!(ask(&data, Some(&library), &Question { language: Some("xx-unknown".into()), ..question("", Filters::default(), "title", false) }, NOW).unwrap().ids.len(), 11);
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn the_language_asked_orders_the_index() {
        let (tmp, library, data) = grouped_library("language");
        // (an author whose name English files before "Lem", and Polish after every "L")
        put(&library, "Ewa Łabędź/Ptaki", &|c| c.author_sort = Some("Łabędź, Ewa".into()));
        index::scan(&library, &data, |_, _| {}).unwrap();
        let made = |data: &Path| order_made(&index::open(data).unwrap()).0;
        assert_eq!(made(&data), "en");
        let titles = |language: &str| -> Vec<String> {
            let books = index::load(&data).unwrap();
            let asked = ask(&data, Some(&library), &Question { language: Some(language.into()), ..question("", Filters::default(), "author", false) }, NOW).unwrap();
            assert_eq!(made(&data), language);
            asked.ids.iter().map(|id| books.iter().find(|b| b.id == *id).unwrap().author_sort.clone()).collect()
        };
        // Polish puts "Ł" after "L"; English beside it
        let english = titles("en");
        let polish = titles("pl");
        let place = |names: &[String], name: &str| names.iter().position(|n| n == name).unwrap();
        assert!(place(&english, "Łabędź, Ewa") < place(&english, "Lem, Stanisław"), "{english:?}");
        assert!(place(&polish, "Łabędź, Ewa") > place(&polish, "Lem, Stanisław"), "{polish:?}");
        assert_eq!(made(&data), "pl");
        // no language said: the order the index is in
        ask(&data, Some(&library), &question("", Filters::default(), "title", false), NOW).unwrap();
        assert_eq!(made(&data), "pl");
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn the_lines_say_what_the_wall_draws() {
        let (tmp, library, data) = grouped_library("lines");
        with_readers(&library, &data);
        let books = index::load(&data).unwrap();
        let id = |title: &str| books.iter().find(|b| b.title == title).unwrap().id;
        let asked = [id("Mort"), 9_999_999, id("The Hobbit"), id("Solaris"), id("Mort")];
        let got = lines(&data, Some(&library), &asked).unwrap();
        let shown: Vec<(&str, Vec<&str>)> = got.iter().map(|l| (l.book.title.as_str(), l.readers.iter().map(String::as_str).collect())).collect();
        assert_eq!(shown, [("Mort", vec!["kobo"]), ("The Hobbit", vec!["kindle"]), ("Solaris", vec![]), ("Mort", vec!["kobo"])]);
        // the book as the library holds it
        assert_eq!(got[0].book, books.iter().find(|b| b.title == "Mort").unwrap().clone());
        // as the window is sent it: the book's fields and its readers, side by side
        let json = serde_json::to_value(&got[0]).unwrap();
        assert_eq!(json["title"], "Mort");
        assert_eq!(json["seriesIndex"], 4.0);
        assert_eq!(json["readers"], serde_json::json!(["kobo"]));
        // with the index held by a write: the readers' files are read
        let holder = rusqlite::Connection::open(index::index_path(&data)).unwrap();
        let readers = library.join(crate::device::shelf::READERS_DIR);
        let known = crate::device::shelf::Remembered {
            key: "kindle".into(),
            name: "kindle".into(),
            books: vec![books.iter().find(|b| b.title == "Solaris").unwrap().uuid.clone().unwrap()],
            ..Default::default()
        };
        fs::write(readers.join("kindle.json"), serde_json::to_vec(&known).unwrap()).unwrap();
        holder.execute_batch("BEGIN IMMEDIATE; INSERT INTO meta (key, value) VALUES ('held', '1');").unwrap();
        let held = lines(&data, Some(&library), &[id("Solaris"), id("The Hobbit")]).unwrap();
        holder.execute_batch("ROLLBACK;").unwrap();
        assert_eq!(held.iter().map(|l| l.readers.clone()).collect::<Vec<_>>(), [vec!["kindle".to_string()], vec![]]);
        drop(holder);
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn the_lists_of_series_and_authors_find_by_name_and_by_books() {
        let (tmp, library, data) = grouped_library("groups-asked");
        let group = |query: &str, order: &str| GroupQuestion { query: query.into(), order: order.into(), ..Default::default() };
        let series = |query: &str, order: &str| -> Vec<String> { series_list(&data, Some(&library), &group(query, order), NOW).unwrap().rows.into_iter().map(|r| r.name).collect() };
        let authors = |query: &str, order: &str| -> Vec<String> { author_list(&data, Some(&library), &group(query, order), NOW).unwrap().rows.into_iter().map(|r| r.name).collect() };
        assert_eq!(series("", "name"), ["Discworld", "Sandman", "sandman"]);
        assert_eq!(series("", "size"), ["Discworld", "Sandman", "sandman"]);
        // by name, inside a word too
        assert_eq!(series("andma", "name"), ["Sandman", "sandman"]);
        // by its books: a cycle of one of them, an author, a tag
        assert_eq!(series("death", "name"), ["Discworld"]);
        assert_eq!(series("gaiman", "name"), ["Sandman", "sandman"]);
        assert_eq!(series("tag:humour", "name"), ["Discworld"]);
        assert!(series("nothing is called this", "name").is_empty());
        let discworld = series_list(&data, Some(&library), &group("disc", "name"), NOW).unwrap();
        assert_eq!(discworld.total, 1);
        let row = &discworld.rows[0];
        assert_eq!((row.books, row.first_year, row.last_year, row.authors.clone()), (3, Some(1983), Some(1989), vec!["Terry Pratchett".to_string()]));
        // the authors: by name, inside a word too; by their books with a field
        assert_eq!(authors("", "name").len(), 7);
        assert_eq!(authors("pratch", "name"), ["Terry Pratchett"]);
        assert_eq!(authors("-terry", "name").len(), 6);
        assert_eq!(authors("tag:fantasy", "name"), ["Terry Pratchett", "J. R. R. Tolkien", "J. R. R. トールキン"]);
        assert_eq!(authors("j tag:fantasy", "name"), ["J. R. R. Tolkien", "J. R. R. トールキン"]);
        assert_eq!(authors("", "size")[0], "Terry Pratchett");
        let gaiman = author_list(&data, Some(&library), &group("gaiman", "name"), NOW).unwrap().rows.remove(0);
        // (one of his three books writes "Neil GAIMAN": one author, under the name the most give)
        assert_eq!((gaiman.name.as_str(), gaiman.sort.as_str(), gaiman.books, gaiman.series), ("Neil Gaiman", "Gaiman, Neil", 3, 2));
        assert_eq!(authors("GAIMAN", "name"), ["Neil Gaiman"]);
        // the spaces do not count in a name typed
        assert_eq!(authors("k leguin", "name"), ["Ursula K. Le Guin"]);
        assert_eq!(authors("leguin -ursula", "name"), Vec::<String>::new());
        assert_eq!(authors("series:sandman", "name"), ["Neil Gaiman"]);
        let sandman = series_list(&data, Some(&library), &group("sandman 10", "name"), NOW).unwrap().rows.remove(0);
        assert_eq!((sandman.name.as_str(), sandman.authors), ("Sandman", vec!["Neil Gaiman".to_string()]));
        // some rows of them
        let page = author_list(&data, Some(&library), &GroupQuestion { order: "name".into(), from: 2, count: Some(3), ..Default::default() }, NOW).unwrap();
        assert_eq!(page.total, 7);
        assert_eq!(page.rows.iter().map(|r| r.name.clone()).collect::<Vec<_>>(), authors("", "name")[2..5]);
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_series_an_author_and_a_cycle_are_asked_with_their_order() {
        let (tmp, library, data) = grouped_library("shelves");
        let books = index::load(&data).unwrap();
        let title = |id: &i64| books.iter().find(|b| b.id == *id).unwrap().title.clone();
        let filters = |text: &str| -> Filters { serde_json::from_str(text).unwrap() };
        let asked = |query: &str, with: &str, order: &str, descending: bool| -> Vec<String> {
            ask(&data, Some(&library), &question(query, filters(with), order, descending), NOW).unwrap().ids.iter().map(title).collect()
        };
        // a series' page: its books by number
        assert_eq!(asked("", r#"{"series":"Discworld"}"#, "series", false), ["The Colour of Magic", "Mort", "Guards! Guards!"]);
        // (a series is its name as written: "sandman" is another one)
        assert_eq!(asked("", r#"{"series":"Sandman"}"#, "series", false), ["Sandman 10"]);
        assert!(asked("", r#"{"series":"Nothing"}"#, "series", false).is_empty());
        // an author's shelf in reading order: the series first, by number, then the others, oldest first
        assert_eq!(asked("", r#"{"author":"Terry Pratchett"}"#, "reading", false), ["The Colour of Magic", "Mort", "Guards! Guards!", "Good Omens"]);
        // (the way is not the reading order's: it has one)
        assert_eq!(asked("", r#"{"author":"Terry Pratchett"}"#, "reading", true), asked("", r#"{"author":"Terry Pratchett"}"#, "reading", false));
        let gaiman = asked("", r#"{"author":"Neil Gaiman"}"#, "reading", false);
        assert_eq!((gaiman.len(), gaiman[2].as_str()), (3, "Good Omens"));
        // and with words, another filter, a column of the table
        assert_eq!(asked("guards", r#"{"author":"Terry Pratchett"}"#, "reading", false), ["Guards! Guards!"]);
        assert_eq!(asked("", r#"{"author":"Terry Pratchett","tags":["Fantasy"]}"#, "title", false), ["Mort"]);
        // a cycle's shelf, by its numbers
        assert_eq!(asked("", r#"{"cycle":"City Watch"}"#, "cycleIndex", false), ["Guards! Guards!"]);
        assert_eq!(asked("", r#"{"cycle":"Death"}"#, "cycleIndex", false), ["Mort"]);
        // the reading order is the window's (`readingOrder`): every book, with or without a series
        let mut expected = books.clone();
        let key = |text: &str| order::key("en", text);
        let title_of = |b: &crate::calibre::Book| if b.sort.is_empty() { b.title.clone() } else { b.sort.clone() };
        let place = |b: &crate::calibre::Book| b.series.as_ref().map_or(0.0, |_| series_place(b.series_index, b.pubdate.as_deref()));
        expected.sort_by(|a, b| {
            let series = |x: &crate::calibre::Book| x.series.as_deref().filter(|s| !s.is_empty()).map(key);
            (series(a).is_none().cmp(&series(b).is_none()))
                .then(series(a).cmp(&series(b)))
                .then(place(a).total_cmp(&place(b)))
                .then(a.pubdate.clone().unwrap_or("9999".into()).cmp(&b.pubdate.clone().unwrap_or("9999".into())))
                .then(key(&title_of(a)).cmp(&key(&title_of(b))))
                .then(a.id.cmp(&b.id))
        });
        assert_eq!(asked("", "{}", "reading", false), expected.iter().map(|b| b.title.clone()).collect::<Vec<_>>());
        // the filters of one group are asked of the index alone, each book by its number
        let conn = index::open(&data).unwrap();
        let plan = |filters: &Filters| -> String {
            let asked = matching(&conn, Some(&library), "", filters, NOW).unwrap();
            conn.prepare(&format!("EXPLAIN QUERY PLAN SELECT {book} FROM {}{} ORDER BY {book}", asked.from(), asked.filter(), book = asked.book()))
                .unwrap()
                .query_map(params_from_iter(asked.args.iter()), |r| r.get::<_, String>(3))
                .unwrap()
                .map(Result::unwrap)
                .collect::<Vec<_>>()
                .join(" / ")
        };
        for (with, index) in [(r#"{"series":"Discworld"}"#, "order_in_series"), (r#"{"cycle":"Death"}"#, "order_in_cycle"), (r#"{"author":"Terry Pratchett"}"#, "book_authors_person")] {
            let found = plan(&filters(with));
            assert!(found.contains(index), "{with}: {found}");
            assert!(!found.contains("SCAN"), "{with}: {found}");
        }
        drop(conn);
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn the_names_of_the_books_a_field_finds_are_read_from_an_index_alone() {
        let (tmp, library, data) = grouped_library("groups-names-indexed");
        index::close(&data);
        // an index made before: the authors found by their book alone, who they are in the table
        {
            let conn = rusqlite::Connection::open(index::index_path(&data)).unwrap();
            conn.execute_batch("DROP INDEX book_authors_book_person; CREATE INDEX book_authors_book ON book_authors (book);").unwrap();
        }
        let conn = index::open(&data).unwrap();
        let indexes: Vec<String> =
            conn.prepare("SELECT name FROM sqlite_master WHERE type = 'index' AND tbl_name = 'book_authors' ORDER BY name").unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
        assert_eq!(indexes, ["book_authors_book_person", "book_authors_person"]);
        let asked = matching(&conn, Some(&library), "tag:fantasy", &Filters::default(), NOW).unwrap();
        let plan = conn
            .prepare(&format!("EXPLAIN QUERY PLAN {}", names_of(&asked, "book_authors a", "a.person")))
            .unwrap()
            .query_map(params_from_iter(asked.args.iter()), |r| r.get::<_, String>(3))
            .unwrap()
            .map(Result::unwrap)
            .collect::<Vec<_>>()
            .join(" / ");
        assert!(plan.contains("COVERING INDEX book_authors_book_person"), "{plan}");
        // and they are the same
        assert_eq!(
            named_in(&conn, Some(&library), "tag:fantasy", "book_authors a", "a.person", NOW).unwrap(),
            HashSet::from(["Terry Pratchett", "J. R. R. Tolkien", "J. R. R. トールキン"].map(person))
        );
        // the series too, from the index of the series, not from the table's rows
        let plan = conn
            .prepare(&format!("EXPLAIN QUERY PLAN {}", names_of(&asked, "book_order o", "o.series")))
            .unwrap()
            .query_map(params_from_iter(asked.args.iter()), |r| r.get::<_, String>(3))
            .unwrap()
            .map(Result::unwrap)
            .collect::<Vec<_>>()
            .join(" / ");
        assert!(plan.contains("COVERING INDEX order_in_series") && !plan.contains("PRIMARY KEY"), "{plan}");
        assert_eq!(named_in(&conn, Some(&library), "tag:fantasy", "book_order o", "o.series", NOW).unwrap(), HashSet::from(["Discworld".to_string()]));
        drop(conn);
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// Each group of an answer grouped, by name, with its books' titles in the order they come.
    fn group_titles(data: &Path, grouped: &Grouped) -> Vec<(Option<String>, Vec<String>)> {
        let books = index::load(data).unwrap();
        let title = |id: &i64| books.iter().find(|b| b.id == *id).unwrap().title.clone();
        let mut at = 0;
        grouped
            .groups
            .iter()
            .map(|g| {
                let titles = grouped.ids[at..at + g.count].iter().map(title).collect();
                at += g.count;
                (g.name.clone(), titles)
            })
            .collect()
    }

    #[test]
    fn the_wall_is_grouped_by_series_author_tag_and_year() {
        let (tmp, library, data) = grouped_library("grouped");
        let by = |by: &str, q: &Question| groups(&data, Some(&library), q, by, NOW).unwrap();
        let some = |name: &str| Some(name.to_string());
        let questions = [
            question("", Filters::default(), "title", false),
            question("", Filters::default(), "added", true),
            question("pratchett", Filters::default(), "published", false),
            question("", serde_json::from_str(r#"{"tags":["Fantasy"]}"#).unwrap(), "author", true),
            Question { relevance: true, ..question("sandman", Filters::default(), "title", false) },
        ];
        for q in &questions {
            let asked = ask(&data, Some(&library), q, NOW).unwrap();
            for grouping in GROUPINGS {
                let grouped = by(grouping, q);
                // every book answered is in a group, each group's books in the question's order, the books with none last
                assert_eq!(grouped.books, asked.ids.len());
                assert_eq!(grouped.ranked, asked.ranked);
                assert_eq!(grouped.groups.iter().map(|g| g.count).sum::<usize>(), grouped.ids.len());
                assert!(grouped.groups.iter().all(|g| g.count > 0));
                assert!(grouped.groups.iter().rev().skip(1).all(|g| g.name.is_some()), "{grouping}: {:?}", grouped.groups);
                let every: HashSet<i64> = grouped.ids.iter().copied().collect();
                assert_eq!(every, asked.ids.iter().copied().collect::<HashSet<_>>());
                let mut at = 0;
                for g in &grouped.groups {
                    let own = &grouped.ids[at..at + g.count];
                    let in_order: Vec<i64> = asked.ids.iter().copied().filter(|id| own.contains(id)).collect();
                    assert_eq!(own, in_order.as_slice(), "{grouping} {:?}", g.name);
                    at += g.count;
                }
                // a book found by its number gives the groups an index read whole gives
                let conn = index::open(&data).unwrap();
                let few = grouped_for(&conn, &asked, grouping, true);
                let all = grouped_for(&conn, &asked, grouping, false);
                assert_eq!(few, all, "{grouping} {q:?}");
                assert_eq!(all, grouped);
                // and the members kept give it too
                assert_eq!(Members::of(&conn, grouping).unwrap().answer(asked.clone()), all, "{grouping} {q:?}");
            }
        }
        let all = question("", Filters::default(), "title", false);
        // the series by name (a series written with other capitals is another), "no series" last
        let series = group_titles(&data, &by("series", &all));
        let names: Vec<Option<String>> = series.iter().map(|(name, _)| name.clone()).collect();
        assert_eq!(names[..1], [some("Discworld")]);
        assert!(names.contains(&some("Sandman")) && names.contains(&some("sandman")));
        assert_eq!(names.last(), Some(&None));
        assert_eq!(series[0].1.len(), 3);
        assert!(series.last().unwrap().1.contains(&"Good Omens".to_string()));
        // a book with two tags is in both; a book with none is in "no tag"
        let tags = group_titles(&data, &by("tag", &all));
        let of = |name: Option<String>| tags.iter().find(|(n, _)| *n == name).map(|(_, t)| t.clone()).unwrap_or_default();
        assert!(of(some("Fantasy")).contains(&"Mort".to_string()) && of(some("Humour")).contains(&"Mort".to_string()));
        assert!(of(None).contains(&"Le Cœur cousu".to_string()));
        assert_eq!(tags.iter().filter_map(|(n, _)| n.clone()).collect::<Vec<_>>(), ["Fantasy", "Humour", "Science-fiction"]);
        // an author's books under the name their row has, Good Omens under both its authors
        let authors = group_titles(&data, &by("author", &all));
        let gaiman = authors.iter().find(|(n, _)| n.as_deref().is_some_and(|n| n.to_lowercase() == "neil gaiman")).unwrap();
        assert_eq!(gaiman.1.len(), 3, "{authors:?}");
        assert!(gaiman.1.contains(&"Good Omens".to_string()));
        let pratchett = authors.iter().find(|(n, _)| n.as_deref() == Some("Terry Pratchett")).unwrap();
        assert!(pratchett.1.contains(&"Good Omens".to_string()));
        // ordered as the list of authors orders them
        let listed: Vec<String> = author_list(&data, Some(&library), &GroupQuestion { order: "name".into(), ..Default::default() }, NOW).unwrap().rows.into_iter().map(|r| r.name).collect();
        assert_eq!(authors.iter().filter_map(|(n, _)| n.clone()).collect::<Vec<_>>(), listed);
        // the years, the newest first
        let years = group_titles(&data, &by("year", &all));
        assert_eq!(years.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>()[..3], [some("2007"), some("1990"), some("1989")]);
        assert_eq!(years.last().map(|(n, _)| n.clone()), Some(None));
        // every book's group read from an index alone, nothing sorted
        let conn = index::open(&data).unwrap();
        for grouping in GROUPINGS {
            let text = format!("EXPLAIN QUERY PLAN {}", members_question(grouping, false).unwrap());
            let plan: Vec<String> = conn.prepare(&text).unwrap().query_map([], |r| r.get::<_, String>(3)).unwrap().map(Result::unwrap).collect();
            let plan = plan.join(" / ");
            assert!(plan.contains("COVERING INDEX") && !plan.contains("TEMP B-TREE"), "{grouping}: {plan}");
            // a few books: each found by its number
            let text = format!("EXPLAIN QUERY PLAN {}", members_question(grouping, true).unwrap());
            let plan: Vec<String> = conn.prepare(&text).unwrap().query_map(["[1]"], |r| r.get::<_, String>(3)).unwrap().map(Result::unwrap).collect();
            let plan = plan.join(" / ");
            assert!(!plan.contains("labels_found") && !["SCAN o", "SCAN a", "SCAN f", "SCAN l"].iter().any(|scan| plan.contains(scan)), "{grouping}: {plan}");
        }
        drop(conn);
        // what is kept is read again once the index is written to (a tag given here by hand)
        let before = by("tag", &all);
        assert!(!before.groups.iter().any(|g| g.name.as_deref() == Some("Added by hand")));
        index::open(&data).unwrap().execute("INSERT INTO labels (book, kind, value) SELECT book, 'tag', 'Added by hand' FROM book_order LIMIT 1", []).unwrap();
        let after = by("tag", &all);
        assert_eq!(after.groups.iter().find(|g| g.name.as_deref() == Some("Added by hand")).map(|g| g.count), Some(1));
        // nothing answered: no group; a grouping not known: refused
        let nothing = by("series", &question("nothing is called this", Filters::default(), "title", false));
        assert!(nothing.groups.is_empty() && nothing.ids.is_empty());
        assert_eq!(groups(&data, Some(&library), &all, "colour", NOW).unwrap_err().code, "unknownGrouping");
        // the bytes: the counts, then the numbers, then the names
        let grouped = by("series", &all);
        let bytes = grouped.to_bytes().unwrap();
        let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        assert_eq!((word(0), word(4), word(8), word(12)), (GROUPED_LAYOUT as usize, grouped.groups.len(), grouped.ids.len(), 0));
        assert_eq!(word(16), grouped.groups[0].count);
        let numbers = 16 + 4 * grouped.groups.len();
        assert_eq!(word(numbers) as i64, grouped.ids[0]);
        let tail: serde_json::Value = serde_json::from_slice(&bytes[numbers + 4 * grouped.ids.len()..]).unwrap();
        assert_eq!(tail["names"][0], "Discworld");
        assert_eq!(tail["names"][grouped.groups.len() - 1], serde_json::Value::Null);
        assert_eq!(tail["books"], grouped.books);
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// An answer put in groups one way or the other.
    fn grouped_for(conn: &Connection, asked: &Asked, by: &str, few: bool) -> Grouped {
        grouped(conn, asked.clone(), by, few).unwrap()
    }

    #[test]
    fn the_list_of_tags_is_asked_a_page_at_a_time() {
        let (tmp, library, data) = library("tags-asked");
        // (a tag written with other capitals is another)
        put(&library, "Robin Hobb/Assassin", &|c| {
            c.title = "Assassin's Apprentice".into();
            c.tags = vec!["fantasy".into(), "Épique".into()];
        });
        index::scan(&library, &data, |_, _| {}).unwrap();
        let ask = |query: &str, order: &str, from: usize, count: usize| -> (usize, Vec<String>) {
            let question = GroupQuestion { query: query.into(), order: order.into(), language: Some("en".into()), from, count: Some(count) };
            let listed = tag_list(&data, Some(&library), &question, NOW).unwrap();
            (listed.total, listed.rows.into_iter().map(|r| r.name).collect())
        };
        let all = |query: &str, order: &str| ask(query, order, 0, 100).1;
        assert_eq!(all("", "name"), ["Épique", "Fantasy", "fantasy", "Humour", "Science-fiction"]);
        assert_eq!(all("", "size"), ["Fantasy", "Épique", "fantasy", "Humour", "Science-fiction"]);
        // some rows of them, and how many in all
        assert_eq!(ask("", "name", 1, 2), (5, vec!["Fantasy".to_string(), "fantasy".to_string()]));
        assert_eq!(ask("", "size", 4, 10), (5, vec!["Science-fiction".to_string()]));
        // a word by the tag's name, inside a word too, without accents or capitals; a word left out
        assert_eq!(all("anta", "name"), ["Fantasy", "fantasy"]);
        assert_eq!(all("epiq", "name"), ["Épique"]);
        assert_eq!(all("-fantasy", "name"), ["Épique", "Humour", "Science-fiction"]);
        // a field by the books: the tags of the books it finds
        assert_eq!(all("author:tolkien", "name"), ["Fantasy"]);
        assert_eq!(all("author:hobb", "size"), ["Épique", "fantasy"]);
        assert_eq!(all("hum author:pratchett", "name"), ["Humour"]);
        assert!(all("nothing is called this", "name").is_empty());
        // each row: its count, and three of its books, the last given to the index first
        let fantasy = tag_list(&data, Some(&library), &GroupQuestion { order: "size".into(), count: Some(1), ..Default::default() }, NOW).unwrap().rows.remove(0);
        let books = tag_books(&data, "Fantasy").unwrap();
        assert_eq!((fantasy.name.as_str(), fantasy.books, books.len()), ("Fantasy", 3, 3));
        let mut last: Vec<i64> = books.iter().map(|(id, _)| *id).collect();
        last.reverse();
        assert_eq!(fantasy.firsts, last);
        // (a card leaves the books a card before it shows to the cards after: "Fantasy" first, then
        // "fantasy", whose one book it does not share, then "Humour", whose one book is Fantasy's)
        let page = tag_list(&data, Some(&library), &GroupQuestion { order: "size".into(), count: Some(5), ..Default::default() }, NOW).unwrap();
        assert!(page.rows.iter().all(|r| r.firsts.len() == usize::try_from(r.books).unwrap().min(3)));
        assert_eq!(page.rows.iter().find(|r| r.name == "Humour").map(|r| r.firsts.len()), Some(1));
        assert_eq!((tag_count(&data, "Fantasy").unwrap(), tag_count(&data, "fantasy").unwrap(), tag_count(&data, "Nothing").unwrap()), (3, 1, 0));
        assert!(tag_list(&data, Some(&library), &GroupQuestion { order: "largest".into(), ..Default::default() }, NOW).is_err());
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// A page of tags waits for no other thread: every thread of the pool held, it still answers.
    /// (On a busy Mac, handing six names to the pool cost 4 ms, for a page made in 0.2.)
    #[test]
    fn the_list_of_tags_waits_for_no_other_thread() {
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
        use std::time::Duration;
        let (tmp, library, data) = library("tags-alone");
        index::scan(&library, &data, |_, _| {}).unwrap();
        let ask = |order: &str| GroupQuestion { order: order.into(), language: Some("en".into()), count: Some(120), ..Default::default() };
        // (the order of the language is made by this first question)
        let before = tag_list(&data, Some(&library), &ask("name"), NOW).unwrap().rows;
        assert!(before.len() > 1, "one name alone is never shared between threads");

        let (held, free) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicBool::new(false)));
        let (counted, freed) = (held.clone(), free.clone());
        rayon::spawn_broadcast(move |_| {
            counted.fetch_add(1, Ordering::SeqCst);
            while !freed.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(1));
            }
        });
        while held.load(Ordering::SeqCst) < rayon::current_num_threads() {
            std::thread::sleep(Duration::from_millis(1));
        }
        let (say, hear) = std::sync::mpsc::channel();
        let (its_library, its_data, questions) = (library.clone(), data.clone(), [ask("name"), ask("size")]);
        let asking = std::thread::spawn(move || {
            let pages = questions.map(|question| tag_list(&its_data, Some(&its_library), &question, NOW).unwrap().rows);
            let _ = say.send(pages);
        });
        let answered = hear.recv_timeout(Duration::from_secs(5));
        // (let go before anything is asserted: the other tests use these threads too)
        free.store(true, Ordering::SeqCst);
        asking.join().unwrap();
        let [by_name, by_size] = answered.expect("the page of tags waited for the threads held");
        assert_eq!((by_name, by_size.len()), (before.clone(), before.len()));
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn the_lists_of_series_and_authors_are_asked_a_page_at_a_time() {
        let (tmp, library, data) = grouped_library("groups-paged");
        let page = |query: &str, order: &str, from: usize, count: usize| GroupQuestion { query: query.into(), order: order.into(), from, count: Some(count), ..Default::default() };
        let names = |listed: Listed<SeriesLine>| -> (usize, Vec<String>) { (listed.total, listed.rows.into_iter().map(|r| r.name).collect()) };
        let author_names = |listed: Listed<AuthorLine>| -> (usize, Vec<String>) { (listed.total, listed.rows.into_iter().map(|r| r.name).collect()) };
        // a page of the series, with and without words: how many there are in all, the page's rows
        assert_eq!(names(series_list(&data, Some(&library), &page("", "name", 1, 1), NOW).unwrap()), (3, vec!["Sandman".into()]));
        assert_eq!(names(series_list(&data, Some(&library), &page("sand", "name", 1, 5), NOW).unwrap()), (2, vec!["sandman".into()]));
        assert_eq!(names(series_list(&data, Some(&library), &page("", "size", 0, 1), NOW).unwrap()), (3, vec!["Discworld".into()]));
        // what is typed on the page of series: a field of their books
        assert_eq!(names(series_list(&data, Some(&library), &page("tag:fantasy", "name", 0, 10), NOW).unwrap()), (1, vec!["Discworld".into()]));
        assert_eq!(names(series_list(&data, Some(&library), &page("tag:fantasy", "name", 1, 10), NOW).unwrap()), (1, vec![]));
        // the authors, the same
        let all = author_names(author_list(&data, Some(&library), &page("", "size", 0, 100), NOW).unwrap());
        assert_eq!(author_names(author_list(&data, Some(&library), &page("", "size", 2, 2), NOW).unwrap()), (7, all.1[2..4].to_vec()));
        assert_eq!(author_names(author_list(&data, Some(&library), &page("tag:fantasy", "name", 1, 1), NOW).unwrap()), (3, vec!["J. R. R. Tolkien".into()]));
        // a page with nothing typed is read from the index of its order alone, nothing sorted
        let conn = index::open(&data).unwrap();
        for table in ["series_rows", "author_rows"] {
            for order in ["name", "size"] {
                let text = format!("EXPLAIN QUERY PLAN SELECT name FROM {table} ORDER BY {} LIMIT 10 OFFSET 20", group_order(order).unwrap());
                let plan: Vec<String> = conn.prepare(&text).unwrap().query_map([], |r| r.get::<_, String>(3)).unwrap().map(Result::unwrap).collect();
                let plan = plan.join(" / ");
                assert!(plan.contains("INDEX") && !plan.contains("TEMP B-TREE"), "{table} {order}: {plan}");
            }
        }
        drop(conn);
        // the numbers of books by their uuid (a reading tab's), those the library holds
        let books = index::load(&data).unwrap();
        let mort = books.iter().find(|b| b.title == "Mort").unwrap();
        let asked = [mort.uuid.clone().unwrap(), "a book no longer here".into()];
        assert_eq!(numbers_of(&data, &asked).unwrap(), [(mort.uuid.clone().unwrap(), mort.id)]);
        assert!(numbers_of(&data, &[]).unwrap().is_empty());
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// The questions both sides answer: written by this test from the index, read by the window's
    /// (`src/questions.test.ts`), which answers them with the stand-ins. `ARMARIUS_WRITE_QUESTIONS=1`
    /// writes the file again; else the index's answers must be the file's.
    #[test]
    fn the_stand_ins_are_given_the_index_answers() {
        let (tmp, library, data) = grouped_library("stand-ins");
        // (and books in a series without a number there, with a date, with a year alone, with none)
        for (folder, published) in [("Companion", Some("1994-06-01")), ("Mapp", Some("1993")), ("Almanak", None)] {
            put(&library, &format!("Terry Pratchett/{folder}"), &|c| {
                c.series = Some(SeriesRef { name: "Discworld".into(), index: None });
                c.published = published.map(Into::into);
            });
        }
        index::scan(&library, &data, |_, _| {}).unwrap();
        with_readers(&library, &data);
        let books = index::load(&data).unwrap();
        // (a Kindle written to by mail: the file holds what the window is sent of such a reader, and the
        // stand-ins' list of what it takes is checked against it)
        let mut kindle = crate::device::shelf::remembered(&library, "kindle").unwrap();
        (kindle.profile, kindle.address) = ("kindle".into(), Some("someone@kindle.com".into()));
        fs::write(library.join(crate::device::shelf::READERS_DIR).join("kindle.json"), serde_json::to_vec(&kindle).unwrap()).unwrap();
        let readers = serde_json::to_value(crate::device::shelf::known(&library, &data)).unwrap();
        let id = |title: &str| books.iter().find(|b| b.title == title).unwrap().id;
        let filters = |text: &str| -> Filters { serde_json::from_str(text).unwrap() };
        let mut questions: Vec<Question> = Vec::new();
        for order in ORDERS {
            for descending in [false, true] {
                questions.push(question("", Filters::default(), order, descending));
                questions.push(question("pratchett", Filters::default(), order, descending));
                questions.push(question("", filters(r#"{"tags":["Fantasy"],"read":"unread"}"#), order, descending));
            }
            questions.push(question("tag:fantasy -tolkien", filters(r#"{"yearFrom":1900}"#), order, false));
            questions.push(question("", filters(r#"{"reader":"kobo"}"#), order, true));
            questions.push(question("-tag:humour", filters(r#"{"tags":["Fantasy"],"formats":["EPUB"],"languages":["en","ja"]}"#), order, true));
            questions.push(question("", filters(r#"{"reader":"none","rating":4}"#), order, false));
            questions.push(Question { language: Some("pl".into()), ..question("", Filters::default(), order, false) });
            questions.push(Question { language: Some("ja".into()), ..question("", Filters::default(), order, true) });
        }
        questions.push(question("series:disc author:terry", Filters::default(), "series", false));
        // a series' page, an author's shelf, a cycle's (session 26)
        questions.push(question("", filters(r#"{"series":"Discworld"}"#), "series", false));
        questions.push(question("", filters(r#"{"series":"sandman"}"#), "series", false));
        questions.push(question("", filters(r#"{"author":"Terry Pratchett"}"#), "reading", false));
        questions.push(question("", filters(r#"{"author":"Neil Gaiman"}"#), "reading", false));
        questions.push(question("guards", filters(r#"{"author":"Terry Pratchett","read":"unread"}"#), "title", true));
        questions.push(question("", filters(r#"{"cycle":"City Watch"}"#), "cycleIndex", false));
        questions.push(question("", filters(r#"{"cycle":"Death","tags":["Fantasy"]}"#), "cycleIndex", true));
        // (words typed joined or apart: the same books)
        for query in ["leguin", "le guin", "dragon lance", "j r r tolkien"] {
            questions.push(question(query, Filters::default(), "title", false));
        }
        questions.push(question("nothing is called this", Filters::default(), "title", false));
        let asked: Vec<serde_json::Value> = questions.iter().map(|q| serde_json::json!({ "question": q, "ids": ask(&data, Some(&library), q, NOW).unwrap().ids })).collect();
        let mut groups: Vec<GroupQuestion> = Vec::new();
        for order in ["name", "size"] {
            for query in ["", "sand", "death", "gaiman", "k leguin", "tag:humour", "-terry", "j tag:fantasy", "pratchett tag:fantasy", "nothing is called this"] {
                groups.push(GroupQuestion { query: query.into(), order: order.into(), ..Default::default() });
            }
            groups.push(GroupQuestion { order: order.into(), from: 1, count: Some(2), ..Default::default() });
            // (a page of what is typed)
            groups.push(GroupQuestion { query: "sand".into(), order: order.into(), from: 1, count: Some(1), ..Default::default() });
            groups.push(GroupQuestion { query: "tag:fantasy".into(), order: order.into(), from: 1, count: Some(5), ..Default::default() });
            groups.push(GroupQuestion { order: order.into(), language: Some("pl".into()), ..Default::default() });
        }
        // the wall grouped (session 35 of version 0.8)
        let mut walls: Vec<(Question, &str)> = Vec::new();
        for by in GROUPINGS {
            walls.push((question("", Filters::default(), "title", false), by));
            walls.push((question("", Filters::default(), "added", true), by));
            walls.push((question("pratchett", Filters::default(), "published", false), by));
            walls.push((question("", filters(r#"{"tags":["Fantasy"],"read":"unread"}"#), "author", true), by));
            walls.push((Question { language: Some("pl".into()), ..question("", Filters::default(), "series", false) }, by));
        }
        let grouped: Vec<serde_json::Value> = walls.iter().map(|(q, by)| serde_json::json!({ "question": q, "by": by, "answer": self::groups(&data, Some(&library), q, by, NOW).unwrap() })).collect();
        let series: Vec<serde_json::Value> = groups.iter().map(|q| serde_json::json!({ "question": q, "answer": series_list(&data, Some(&library), q, NOW).unwrap() })).collect();
        let authors: Vec<serde_json::Value> = groups.iter().map(|q| serde_json::json!({ "question": q, "answer": author_list(&data, Some(&library), q, NOW).unwrap() })).collect();
        let asked_lines: Vec<serde_json::Value> = [vec![], vec![id("Mort"), 9_999_999, id("The Hobbit"), id("Solaris")], books.iter().map(|b| b.id).collect()]
            .into_iter()
            .map(|ids| serde_json::json!({ "ids": ids, "lines": lines(&data, Some(&library), &ids).unwrap() }))
            .collect();
        let made = serde_json::json!({
            "about": "Made by find.rs, `the_stand_ins_are_given_the_index_answers` (ARMARIUS_WRITE_QUESTIONS=1 writes it again): the index's answers, which the stand-ins must give (src/questions.test.ts).",
            "now": NOW * 1000,
            "books": books,
            "readers": readers,
            "asked": asked,
            "series": series,
            "authors": authors,
            "lines": asked_lines,
            "grouped": grouped,
        });
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/testing/questions.json");
        if std::env::var_os("ARMARIUS_WRITE_QUESTIONS").is_some() {
            fs::write(&path, serde_json::to_string_pretty(&made).unwrap() + "\n").unwrap();
        }
        let kept: serde_json::Value = serde_json::from_slice(&fs::read(&path).expect("src/testing/questions.json")).unwrap();
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
        assert_eq!(made, kept, "the index no longer answers as src/testing/questions.json says: write it again (ARMARIUS_WRITE_QUESTIONS=1) and look at what changed");
    }

    #[test]
    fn a_book_without_a_number_comes_after_those_of_its_series_that_have_one() {
        // at its number; without one, after every number, the oldest first, the undated last
        assert_eq!((series_place(Some(0.0), None), series_place(Some(2.5), Some("1987-11-01"))), (0.0, 2.5));
        let places = [
            series_place(Some(99_999.0), None),
            series_place(None, Some("0001-01-01")),
            series_place(None, Some("1961")),
            series_place(None, Some("1961-05")),
            series_place(None, Some("1961-05-02")),
            series_place(None, None),
        ];
        assert!(places.windows(2).all(|pair| pair[0] < pair[1]), "{places:?}");
        assert_eq!(series_place(None, Some("soon")), series_place(None, None));

        let (tmp, library, data) = grouped_library("unnumbered");
        let in_discworld = |index: Option<f64>| Some(SeriesRef { name: "Discworld".into(), index });
        put(&library, "Terry Pratchett/Companion", &|c| {
            c.title = "The Discworld Companion".into();
            c.series = in_discworld(None);
            c.published = Some("1994-06-01".into());
        });
        put(&library, "Terry Pratchett/Mapp", &|c| {
            c.title = "The Streets of Ankh-Morpork".into();
            c.series = in_discworld(None);
            c.published = Some("1993-11-01".into());
        });
        put(&library, "Terry Pratchett/Almanak", &|c| {
            c.title = "Almanak".into();
            c.series = in_discworld(None);
        });
        put(&library, "Terry Pratchett/Before", &|c| {
            c.title = "Before the Beginning".into();
            c.series = in_discworld(Some(0.0));
        });
        index::scan(&library, &data, |_, _| {}).unwrap();
        let books = index::load(&data).unwrap();
        let book = |title: &str| books.iter().find(|b| b.title == title).unwrap();
        // shown without a number; nought is a number
        assert_eq!((book("The Discworld Companion").series_index, book("Before the Beginning").series_index, book("Mort").series_index), (None, Some(0.0), Some(4.0)));
        let asked = |with: &str, order: &str, descending: bool| -> Vec<String> {
            let filters: Filters = serde_json::from_str(with).unwrap();
            ask(&data, Some(&library), &question("", filters, order, descending), NOW).unwrap().ids.iter().map(|id| books.iter().find(|b| b.id == *id).unwrap().title.clone()).collect()
        };
        let series = ["Before the Beginning", "The Colour of Magic", "Mort", "Guards! Guards!", "The Streets of Ankh-Morpork", "The Discworld Companion", "Almanak"];
        // the series' page, and the author's shelf in the order it is read
        assert_eq!(asked(r#"{"series":"Discworld"}"#, "series", false), series);
        assert_eq!(asked(r#"{"author":"Terry Pratchett"}"#, "reading", false), [&series[..], &["Good Omens"]].concat());
        // by the number alone: those that have one, then the others
        assert_eq!(asked(r#"{"series":"Discworld"}"#, "seriesIndex", false)[..4], series[..4]);
        assert_eq!(asked(r#"{"series":"Discworld"}"#, "seriesIndex", true)[..4], ["Guards! Guards!", "Mort", "The Colour of Magic", "Before the Beginning"]);
        // every order walks its index all the same, and puts the whole library in the same order twice
        for name in ORDERS {
            let whole = in_order(&data, name, false).unwrap();
            assert_eq!((whole.len(), &whole), (books.len(), &ask(&data, Some(&library), &question("", Filters::default(), name, false), NOW).unwrap().ids), "{name}");
        }
        // the series' row shows its first books: those with a number
        let rows = series_list(&data, Some(&library), &GroupQuestion { query: "discworld".into(), order: "name".into(), ..Default::default() }, NOW).unwrap();
        let firsts: Vec<String> =
            serde_json::to_value(&rows).unwrap()["rows"][0]["firsts"].as_array().unwrap().iter().map(|id| books.iter().find(|b| Some(b.id) == id.as_i64()).unwrap().title.clone()).collect();
        assert_eq!(firsts, series[..3]);
        index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }
}
