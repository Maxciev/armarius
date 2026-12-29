//! Reading a calibre database (`metadata.db`), always read-only.
//! Armarius only ever reads its own copy of the database, never the original.

use crate::error::{AppError, AppResult};
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// What parts two authors written in one name: "George R. R. Martin;Lisa Tuttle", "Ian
/// Edginton/D'Israeli" are two. (Not the comma: it parts a name turned round as well, "Martin,
/// George R. R.".)
pub const AUTHORS_APART: [char; 2] = [';', '/'];

/// A book's authors as the window shows them: a name that holds several (`AUTHORS_APART`) is
/// each of them, without the spaces around; a name left empty is none. The card keeps them as
/// they were written, until the book is changed (`splitAuthors` in `src/library.ts` is the same).
pub fn split_authors(names: &[String]) -> Vec<String> {
    names.iter().flat_map(|name| name.split(AUTHORS_APART)).map(str::trim).filter(|name| !name.is_empty()).map(str::to_string).collect()
}

/// A calibre custom column of type "series" (for example `#cycle`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CustomSeries {
    pub label: String,
    pub name: String,
    pub value: String,
    pub index: Option<f64>,
}

/// A calibre custom column that is not the cycle (`CustomSeries`): one Armarius takes in as a field
/// of one's own when asked (`folder/columns.rs`). Its values stay in calibre's own file, untouched.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Column {
    /// The name calibre looks it up by, without its `#`.
    pub label: String,
    /// The name calibre shows.
    pub name: String,
    /// calibre's kind: text, comments, int, float, bool, datetime, rating, enumeration, series,
    /// composite.
    pub kind: String,
    /// The kind of field it becomes (`folder::fields::Kind`); absent for one that is not taken in
    /// (composite).
    #[serde(rename = "as")]
    pub becomes: Option<String>,
    /// The field it became already, by its identity.
    pub field: Option<String>,
    /// How many books have a value in it; absent for a column calibre works out from the others
    /// (composite), which holds none.
    pub books: Option<usize>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Book {
    pub id: i64,
    pub title: String,
    pub sort: String,
    pub authors: Vec<String>,
    pub author_sort: String,
    pub series: Option<String>,
    /// Its number in the series; absent for a book in no series, and for one in a series without a
    /// number (an omnibus, a companion): such a book is not the first.
    pub series_index: Option<f64>,
    pub custom_series: Vec<CustomSeries>,
    pub tags: Vec<String>,
    pub languages: Vec<String>,
    pub formats: Vec<String>,
    /// Publication day (`YYYY-MM-DD`), absent when unknown.
    pub pubdate: Option<String>,
    /// Date the book was added to the library.
    pub added: Option<String>,
    /// calibre rating, from 0 to 10 (2 = one star).
    pub rating: Option<i64>,
    pub has_cover: bool,
    pub has_comments: bool,
    /// Book folder, relative to the library (`Author/Title (id)`).
    pub path: String,
    pub uuid: Option<String>,
    /// The file name of the cover's thumbnail in the thumbnails folder; absent for a book without
    /// a cover, and for a book read from a calibre library (which has no thumbnail).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumb: Option<String>,
    /// "reading", "read" or "aside"; absent for a book not begun.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read: Option<String>,
    /// The last day it was read to its end (`YYYY-MM-DD`), when one is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished: Option<String>,
    /// The user validated this book's details in "To organize".
    #[serde(default)]
    pub organized: bool,
    /// The values of the fields of one's own (`folder/fields.rs`), by the field's identity.
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub fields: serde_json::Map<String, serde_json::Value>,
}

pub fn open_read_only(db: &Path) -> AppResult<Connection> {
    Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX).map_err(|e| AppError::new("databaseUnreadable", e))
}

/// calibre stores an unknown date as the year 101.
fn clean_date(raw: Option<String>) -> Option<String> {
    raw.filter(|d| !d.is_empty() && !d.starts_with("0101") && !d.starts_with("0100"))
}

/// The publication day (`YYYY-MM-DD`), read as calibre shows it rather than as it stores it.
fn publication_day(raw: Option<String>) -> Option<String> {
    let raw = clean_date(raw)?;
    crate::folder::card::calibre_date(&raw).or(Some(raw))
}

fn multi(conn: &Connection, sql: &str) -> AppResult<HashMap<i64, Vec<String>>> {
    let mut out: HashMap<i64, Vec<String>> = HashMap::new();
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    for row in rows {
        let (book, value) = row?;
        out.entry(book).or_default().push(value);
    }
    Ok(out)
}

pub(crate) fn table_exists(conn: &Connection, name: &str) -> bool {
    conn.query_row("SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1", [name], |_| Ok(())).is_ok()
}

pub(crate) fn has_column(conn: &Connection, table: &str, column: &str) -> bool {
    conn.prepare(&format!("SELECT {column} FROM {table} LIMIT 0")).is_ok()
}

/// A custom column, as calibre's database describes it.
#[derive(Clone, Debug, Default)]
pub(crate) struct CustomColumn {
    pub id: i64,
    /// Without its `#`.
    pub label: String,
    pub name: String,
    pub datatype: String,
    /// It holds several values a book, as tags do.
    pub several: bool,
    /// Its values are people's names.
    pub names: bool,
    /// Its long texts are HTML.
    pub html: bool,
    /// What an enumeration offers.
    pub choices: Vec<String>,
}

/// The library's custom columns, in calibre's order, but the one that is the cycle (named so,
/// else the first of the kind "series", as `create::card_from_calibre` takes it) and those
/// calibre is deleting. Nothing when the library has none, or a database too old to say.
pub(crate) fn columns(conn: &Connection) -> Vec<CustomColumn> {
    let cycle: Option<i64> = conn.query_row("SELECT id FROM custom_columns WHERE datatype = 'series' ORDER BY label <> 'cycle', id LIMIT 1", [], |r| r.get(0)).ok();
    let there = |column: &str| has_column(conn, "custom_columns", column);
    let sql = format!(
        "SELECT id, label, name, datatype, {}, {} FROM custom_columns{} ORDER BY id",
        if there("is_multiple") { "is_multiple" } else { "0" },
        if there("display") { "display" } else { "NULL" },
        if there("mark_for_delete") { " WHERE NOT mark_for_delete" } else { "" },
    );
    let Ok(mut stmt) = conn.prepare(&sql) else { return Vec::new() };
    let Ok(rows) = stmt.query_map([], |r| {
        let display: Option<String> = r.get(5).unwrap_or(None);
        let display: serde_json::Value = display.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
        let choices = display["enum_values"].as_array().map(|all| all.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default();
        Ok(CustomColumn {
            id: r.get(0)?,
            label: r.get(1)?,
            name: r.get(2)?,
            datatype: r.get(3)?,
            several: r.get::<_, Option<bool>>(4).unwrap_or(None).unwrap_or(false),
            names: display["is_names"].as_bool().unwrap_or(false),
            html: display["interpret_as"].as_str().is_none_or(|how| how == "html"),
            choices,
        })
    }) else {
        return Vec::new();
    };
    rows.flatten().filter(|column| Some(column.id) != cycle).collect()
}

/// The library's custom columns that are not read as the cycle (`Column`), in calibre's order,
/// leaving out those no book has a value in and those calibre is deleting.
pub fn columns_left(conn: &Connection) -> Vec<Column> {
    let count = |sql: String| conn.query_row(&sql, [], |r| r.get::<_, i64>(0)).map(|n| n.max(0) as usize).unwrap_or(0);
    columns(conn)
        .into_iter()
        .map(|column| {
            // values shared by several books have a table of links; a value of each book's own is
            // kept beside the book; a worked out column has no table at all
            let link = format!("books_custom_column_{}_link", column.id);
            let values = format!("custom_column_{}", column.id);
            let books = if column.datatype == "composite" {
                None
            } else if table_exists(conn, &link) {
                Some(count(format!("SELECT count(DISTINCT book) FROM {link}")))
            } else if has_column(conn, &values, "book") {
                Some(count(format!("SELECT count(DISTINCT book) FROM {values} WHERE value IS NOT NULL")))
            } else {
                Some(0)
            };
            let becomes = crate::folder::columns::kind_of(&column.datatype, column.several).map(|kind| kind.name().to_string());
            Column { label: column.label, name: column.name, kind: column.datatype, becomes, field: None, books }
        })
        .filter(|column| column.books != Some(0))
        .collect()
}

pub fn read_books(db: &Path) -> AppResult<Vec<Book>> {
    let conn = open_read_only(db)?;

    // calibre replaces commas with "|" in author names; the order is the link order.
    let authors = multi(&conn, "SELECT l.book, a.name FROM books_authors_link l JOIN authors a ON a.id = l.author ORDER BY l.book, l.id")?;
    let tags = multi(&conn, "SELECT l.book, t.name FROM books_tags_link l JOIN tags t ON t.id = l.tag ORDER BY l.book, t.name")?;
    let languages = multi(&conn, "SELECT l.book, g.lang_code FROM books_languages_link l JOIN languages g ON g.id = l.lang_code ORDER BY l.book, l.item_order")?;
    let formats = multi(&conn, "SELECT book, format FROM data ORDER BY book, format")?;
    let series = multi(&conn, "SELECT l.book, s.name FROM books_series_link l JOIN series s ON s.id = l.series")?;

    let mut ratings: HashMap<i64, i64> = HashMap::new();
    {
        let mut stmt = conn.prepare("SELECT l.book, r.rating FROM books_ratings_link l JOIN ratings r ON r.id = l.rating")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?)))?;
        for row in rows {
            let (book, rating) = row?;
            if let Some(rating) = rating.filter(|r| *r > 0) {
                ratings.insert(book, rating);
            }
        }
    }

    let mut with_comments: HashSet<i64> = HashSet::new();
    {
        let mut stmt = conn.prepare("SELECT book FROM comments WHERE length(trim(text)) > 0")?;
        let rows = stmt.query_map([], |r| r.get::<_, i64>(0))?;
        for row in rows {
            with_comments.insert(row?);
        }
    }

    // Custom columns of type "series" (the #cycle of large sagas, for example).
    let mut custom: HashMap<i64, Vec<CustomSeries>> = HashMap::new();
    {
        let mut stmt = conn.prepare("SELECT id, label, name FROM custom_columns WHERE datatype = 'series' ORDER BY id")?;
        let columns: Vec<(i64, String, String)> = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?;
        for (id, label, name) in columns {
            let link = format!("books_custom_column_{id}_link");
            let values = format!("custom_column_{id}");
            if !table_exists(&conn, &link) || !table_exists(&conn, &values) {
                continue;
            }
            let sql = format!("SELECT l.book, c.value, l.extra FROM {link} l JOIN {values} c ON c.id = l.value");
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<f64>>(2)?)))?;
            for row in rows {
                let (book, value, index) = row?;
                custom.entry(book).or_default().push(CustomSeries { label: label.clone(), name: name.clone(), value, index });
            }
        }
    }

    let mut stmt = conn.prepare(
        "SELECT id, title, COALESCE(sort, title), COALESCE(author_sort, ''), series_index,
                pubdate, timestamp, has_cover, path, uuid
         FROM books ORDER BY id",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, Option<f64>>(4)?,
            r.get::<_, Option<String>>(5)?,
            r.get::<_, Option<String>>(6)?,
            r.get::<_, Option<bool>>(7)?,
            r.get::<_, String>(8)?,
            r.get::<_, Option<String>>(9)?,
        ))
    })?;

    let mut books = Vec::new();
    for row in rows {
        let (id, title, sort, author_sort, series_index, pubdate, added, has_cover, path, uuid) = row?;
        books.push(Book {
            id,
            title,
            sort,
            authors: split_authors(&authors.get(&id).map(|v| v.iter().map(|a| a.replace('|', ",")).collect::<Vec<_>>()).unwrap_or_default()),
            author_sort,
            series: series.get(&id).and_then(|v| v.first().cloned()),
            // (calibre numbers every book, 1 when it was told nothing: its number is kept as it says it)
            series_index: series_index.filter(|_| series.get(&id).is_some_and(|v| !v.is_empty())),
            custom_series: custom.remove(&id).unwrap_or_default(),
            tags: tags.get(&id).cloned().unwrap_or_default(),
            languages: languages.get(&id).cloned().unwrap_or_default(),
            formats: formats.get(&id).cloned().unwrap_or_default(),
            pubdate: publication_day(pubdate),
            added: clean_date(added),
            rating: ratings.get(&id).copied(),
            has_cover: has_cover.unwrap_or(false),
            has_comments: with_comments.contains(&id),
            path,
            uuid,
            thumb: None,
            read: None,
            finished: None,
            organized: false,
            fields: Default::default(),
        });
    }
    Ok(books)
}

/// A book file as calibre stores it: `<name>.<format in lower case>` in the book's folder.
#[derive(Clone, Debug)]
pub struct FileEntry {
    pub format: String,
    pub name: String,
    pub size: u64,
}

impl FileEntry {
    pub fn file_name(&self) -> String {
        format!("{}.{}", self.name, self.format.to_lowercase())
    }
}

/// What the wall of covers does not need, but a full copy of the library does.
#[derive(Clone, Debug, Default)]
pub struct Details {
    /// The summary, as HTML.
    pub comments: Option<String>,
    pub publisher: Option<String>,
    /// isbn, google, goodreads…
    pub identifiers: std::collections::BTreeMap<String, String>,
    pub files: Vec<FileEntry>,
}

pub fn read_details(db: &Path) -> AppResult<HashMap<i64, Details>> {
    let conn = open_read_only(db)?;
    let mut out: HashMap<i64, Details> = HashMap::new();
    {
        let mut stmt = conn.prepare("SELECT book, text FROM comments WHERE length(trim(text)) > 0")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
        for row in rows {
            let (book, text) = row?;
            out.entry(book).or_default().comments = Some(text);
        }
    }
    {
        let mut stmt = conn.prepare("SELECT l.book, p.name FROM books_publishers_link l JOIN publishers p ON p.id = l.publisher")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
        for row in rows {
            let (book, name) = row?;
            out.entry(book).or_default().publisher = Some(name);
        }
    }
    {
        let mut stmt = conn.prepare("SELECT book, type, val FROM identifiers ORDER BY book, type")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?;
        for row in rows {
            let (book, kind, value) = row?;
            out.entry(book).or_default().identifiers.insert(kind, value);
        }
    }
    {
        let mut stmt = conn.prepare("SELECT book, format, name, uncompressed_size FROM data ORDER BY book, format")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, Option<i64>>(3)?)))?;
        for row in rows {
            let (book, format, name, size) = row?;
            out.entry(book).or_default().files.push(FileEntry { format, name, size: size.unwrap_or(0).max(0) as u64 });
        }
    }
    Ok(out)
}

/// The identifier calibre gave this library (kept in each card, to know where a book came from).
pub fn library_id(db: &Path) -> Option<String> {
    library_id_in(&open_read_only(db).ok()?)
}

/// `library_id`, from a database already open.
pub(crate) fn library_id_in(conn: &Connection) -> Option<String> {
    conn.query_row("SELECT uuid FROM library_id LIMIT 1", [], |r| r.get::<_, String>(0)).ok()
}
