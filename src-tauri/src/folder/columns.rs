//! calibre's custom columns brought in as fields of one's own (`fields.rs`): when a calibre
//! library is taken in (`adopt.rs`), or at any time later, for as long as calibre's
//! `metadata.db` is in the library's folder. calibre's database is only ever read, from a copy.
//!
//! What a column becomes is said by `kind_of`. A column brought in is remembered by its label
//! (`Field::calibre`) and is not brought twice: asked again, it gives its values to the books
//! that have none, and leaves alone those the user filled, changed or emptied since.

use super::adopt::on_a_copy;
use super::card;
use super::edit::{self, Chosen};
use super::fields::{self, Field, Kind};
use super::index;
use super::undo::Way;
use crate::calibre::{self, Book};
use crate::error::{AppError, AppResult};
use rusqlite::Connection;
use rusqlite::types::Value as Cell;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::atomic::AtomicBool;

/// What a column of calibre's kind `datatype` becomes: None for one that is not taken in
/// (calibre works a "composite" out from the others).
pub fn kind_of(datatype: &str, several: bool) -> Option<Kind> {
    Some(match datatype {
        "text" if several => Kind::List,
        "text" | "comments" | "series" => Kind::Text,
        "int" | "float" | "rating" => Kind::Number,
        "bool" => Kind::YesNo,
        "datetime" => Kind::Date,
        "enumeration" => Kind::Choice,
        _ => return None,
    })
}

/// A column read: what it becomes, and its values by the books' numbers in calibre.
#[derive(Debug)]
pub struct Read {
    pub column: fields::Column,
    pub values: BTreeMap<i64, Value>,
    /// The values cut to what a field holds (`fields::TEXT_LENGTH`, `fields::LIST_LENGTH`).
    pub cut: usize,
}

/// The columns of these labels (with their `#` or without), in calibre's order, with their values.
/// A label no column has, or of a column that is not taken in, is passed over.
pub fn read(conn: &Connection, labels: &[String]) -> AppResult<Vec<Read>> {
    let wanted: BTreeSet<&str> = labels.iter().map(|l| l.trim_start_matches('#')).collect();
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    calibre::columns(conn)
        .into_iter()
        .filter(|column| wanted.contains(column.label.as_str()))
        .filter_map(|column| Some((kind_of(&column.datatype, column.several)?, column)))
        .map(|(kind, column)| read_one(conn, &column, kind))
        .collect()
}

fn read_one(conn: &Connection, column: &calibre::CustomColumn, kind: Kind) -> AppResult<Read> {
    let mut cut = 0;
    let mut values: BTreeMap<i64, Value> = BTreeMap::new();
    let mut lists: BTreeMap<i64, Vec<String>> = BTreeMap::new();
    let mut read = |book: i64, cell: Cell, extra: Option<f64>| match (kind, cell) {
        (Kind::List, cell) => {
            if let Some(text) = text_of(cell) {
                // (calibre writes the comma of a person's name as "|")
                let text = if column.names { text.replace('|', ",") } else { text };
                lists.entry(book).or_default().push(short(edit::tidy_text(&text), &mut cut));
            }
        }
        (Kind::Text, cell) => {
            let Some(text) = text_of(cell) else { return };
            let text = match column.datatype.as_str() {
                "comments" if column.html => paragraphs(&crate::bookfile::plain(&text)),
                "series" => match extra {
                    Some(number) => format!("{} [{number}]", text.trim()),
                    None => text,
                },
                _ => text.replace("\r\n", "\n"),
            };
            let text = text.trim();
            if !text.is_empty() {
                values.insert(book, short(text.to_string(), &mut cut).into());
            }
        }
        (Kind::Choice, cell) => {
            if let Some(text) = text_of(cell).map(|text| edit::tidy_text(&text)).filter(|text| !text.is_empty()) {
                values.insert(book, short(text, &mut cut).into());
            }
        }
        (Kind::Number, cell) => {
            #[allow(clippy::cast_precision_loss)]
            let number = match cell {
                Cell::Integer(n) => Some(n as f64),
                Cell::Real(n) => Some(n),
                Cell::Text(text) => text.trim().parse().ok(),
                _ => None,
            };
            // (calibre counts its stars by halves, 0 for a book not rated)
            let number = if column.datatype == "rating" { number.filter(|n| *n > 0.0).map(|n| (n / 2.0).clamp(0.0, 5.0)) } else { number };
            if let Some(number) = number.filter(|n| n.is_finite()) {
                values.insert(book, fields::number_value(number));
            }
        }
        (Kind::YesNo, cell) => {
            let yes = match cell {
                Cell::Integer(n) => Some(n != 0),
                Cell::Text(text) => match text.trim().to_lowercase().as_str() {
                    "true" | "1" => Some(true),
                    "false" | "0" => Some(false),
                    _ => None,
                },
                _ => None,
            };
            if let Some(yes) = yes {
                values.insert(book, yes.into());
            }
        }
        (Kind::Date, cell) => {
            // (a day as calibre shows it; an unknown date is the year 101 there)
            if let Some(day) = text_of(cell).filter(|raw| !raw.starts_with("010")).and_then(|raw| card::calibre_date(&raw)) {
                values.insert(book, day.into());
            }
        }
    };
    let (table, link) = (format!("custom_column_{}", column.id), format!("books_custom_column_{}_link", column.id));
    let sql = match () {
        () if calibre::table_exists(conn, &link) => {
            let extra = if column.datatype == "series" { "l.extra" } else { "NULL" };
            format!("SELECT l.book, v.value, {extra} FROM {link} l JOIN {table} v ON v.id = l.value ORDER BY l.book, l.id")
        }
        () if calibre::has_column(conn, &table, "book") => format!("SELECT book, value, NULL FROM {table} WHERE value IS NOT NULL ORDER BY book"),
        () => String::new(),
    };
    if !sql.is_empty() {
        let mut stmt = conn.prepare(&sql)?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            read(row.get(0)?, row.get(1)?, row.get(2)?);
        }
    }
    for (book, list) in lists {
        let mut list = edit::tidy_list(&list);
        if list.len() > fields::LIST_LENGTH {
            list.truncate(fields::LIST_LENGTH);
            cut += 1;
        }
        if !list.is_empty() {
            values.insert(book, list.into());
        }
    }
    // what calibre offers, in its order, then what books have beside
    let mut choices = edit::tidy_list(&column.choices);
    if kind == Kind::Choice {
        let had: BTreeSet<&str> = values.values().filter_map(Value::as_str).collect();
        choices.extend(had.into_iter().filter(|value| !choices.iter().any(|c| c == value)).map(str::to_string).collect::<Vec<_>>());
    }
    let made = fields::Column { label: format!("#{}", column.label), name: column.name.clone(), kind, choices, stars: column.datatype == "rating" };
    Ok(Read { column: made, values, cut })
}

fn text_of(cell: Cell) -> Option<String> {
    match cell {
        Cell::Text(text) => Some(text),
        Cell::Integer(n) => Some(n.to_string()),
        Cell::Real(n) => Some(n.to_string()),
        _ => None,
    }
}

/// A text cut to what a field holds.
fn short(text: String, cut: &mut usize) -> String {
    if text.chars().count() <= fields::TEXT_LENGTH {
        return text;
    }
    *cut += 1;
    text.chars().take(fields::TEXT_LENGTH).collect::<String>().trim_end().to_string()
}

/// A text's lines, each without the spaces around, no empty one left at either end nor two
/// together.
fn paragraphs(text: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for line in text.lines().map(str::trim) {
        if !line.is_empty() || out.last().is_some_and(|last| !last.is_empty()) {
            out.push(line);
        }
    }
    out.join("\n").trim().to_string()
}

/// calibre's columns not taken in as the cycle, each with what it would become and the field it
/// already is; none when the folder holds no calibre database.
pub fn list(library: &Path) -> Vec<calibre::Column> {
    let mut columns = on_a_copy(library, Vec::new(), calibre::columns_left);
    already(library, &mut columns);
    columns
}

/// Says of each column the field it already became.
pub fn already(library: &Path, columns: &mut [calibre::Column]) {
    if columns.is_empty() {
        return;
    }
    let fields = fields::list(library).unwrap_or_default();
    for column in columns {
        let label = format!("#{}", column.label);
        column.field = fields.iter().find(|f| f.calibre.as_deref() == Some(&label) && Some(f.kind.name()) == column.becomes.as_deref()).map(|f| f.id.clone());
    }
}

/// What `calibre_columns_bring` did.
#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Brought {
    /// The library's fields now.
    pub fields: Vec<Field>,
    /// How many books were given a value.
    pub books: usize,
    /// How many books could not be written.
    pub failed: usize,
    /// How many values were longer than a field holds, and were cut (calibre's own are whole).
    pub cut: usize,
    /// Stopped before the last book: asked again, it goes on.
    pub stopped: bool,
    /// The books given a value, as they are now.
    pub changed: Vec<Book>,
    /// How it is taken back, for the journal of gestures (not sent to the window): the fields
    /// made, then each book.
    #[serde(skip)]
    pub ways: Vec<Way>,
}

/// Brings calibre's columns of these labels into the library whose folder holds calibre's
/// database: the fields made (or found, or brought back), then each book's values, one write a
/// book as an edit by hand.
pub fn bring(library: &Path, data: &Path, labels: &[String], now: i64, cancel: &AtomicBool, progress: &dyn Fn(usize, usize)) -> AppResult<Brought> {
    let missing = || AppError::new("notCalibreLibrary", library.display());
    let (reads, calibre_id) = on_a_copy(library, Err(missing()), |conn| Ok((read(conn, labels)?, calibre::library_id_in(conn))))?;
    let columns: Vec<fields::Column> = reads.iter().map(|read| read.column.clone()).collect();
    let (fields, made) = fields::of_columns(library, &columns, now)?;
    // (the values come with their fields' words, unless the index is held now: the next reading of
    // the folder says them then)
    if let Err(fault) = index::fields_changed(library, data) {
        crate::faults::note_error("fields", &fault);
    }
    let mut out = Brought { fields, cut: reads.iter().map(|read| read.cut).sum(), ..Default::default() };
    for ((id, new), column) in made.iter().zip(&columns) {
        if *new {
            out.ways.push(Way::Field { field: id.clone(), name: column.name.clone(), on: true });
        }
    }
    let ids: Vec<String> = made.into_iter().map(|(id, _)| id).collect();
    let done = match give(library, data, &reads, &ids, calibre_id.as_deref(), now, cancel, progress) {
        Ok(done) => done,
        Err(fault) => {
            // nothing was given: no field is left that no gesture would take back
            for way in &out.ways {
                if let Way::Field { field, .. } = way {
                    fields::turn(library, field, false, now)?;
                }
            }
            return Err(fault);
        }
    };
    out.ways.extend(done.ways);
    (out.books, out.failed, out.stopped, out.changed) = (done.changed.len(), done.failed.len(), done.stopped, done.changed);
    Ok(out)
}

/// Gives the books of the index that come from calibre their values in the columns read (`ids`:
/// the field of each).
#[allow(clippy::too_many_arguments)]
fn give(library: &Path, data: &Path, reads: &[Read], ids: &[String], calibre_id: Option<&str>, now: i64, cancel: &AtomicBool, progress: &dyn Fn(usize, usize)) -> AppResult<edit::EachDone> {
    let books: Vec<(Chosen, edit::FromColumns)> = index::from_calibre(data)?
        .into_iter()
        .filter_map(|(id, uuid, number)| {
            let values: Vec<(String, String, Value)> = reads.iter().zip(ids).filter_map(|(read, field)| Some((field.clone(), read.column.label.clone(), read.values.get(&number)?.clone()))).collect();
            (!values.is_empty()).then_some((Chosen { id, uuid }, edit::FromColumns { values }))
        })
        .collect();
    Ok(edit::give_each(library, data, &books, calibre_id, now, cancel, progress))
}

/// What a library being taken in brings with its books: the columns asked, made fields of the
/// library before its first card is written.
#[derive(Default)]
pub struct WithBooks {
    reads: Vec<Read>,
    ids: Vec<String>,
}

impl WithBooks {
    pub fn read(library: &Path, conn: &Connection, labels: &[String], now: i64) -> AppResult<WithBooks> {
        let reads = read(conn, labels)?;
        if reads.is_empty() {
            return Ok(WithBooks::default());
        }
        let columns: Vec<fields::Column> = reads.iter().map(|read| read.column.clone()).collect();
        let (_, made) = fields::of_columns(library, &columns, now)?;
        Ok(WithBooks { reads, ids: made.into_iter().map(|(id, _)| id).collect() })
    }

    pub fn is_empty(&self) -> bool {
        self.reads.is_empty()
    }

    pub fn cut(&self) -> usize {
        self.reads.iter().map(|read| read.cut).sum()
    }

    /// The values of the book calibre numbers so, as its card has them.
    pub fn of(&self, number: i64) -> fields::Values {
        self.reads.iter().zip(&self.ids).filter_map(|(read, field)| Some((field.clone(), read.values.get(&number)?.clone()))).collect()
    }

    /// Gives their values to the books that had a card already (a taking in taken up again).
    pub fn give(&self, library: &Path, data: &Path, calibre_id: Option<&str>, now: i64, cancel: &AtomicBool) -> AppResult<edit::EachDone> {
        give(library, data, &self.reads, &self.ids, calibre_id, now, cancel, &|_, _| {})
    }
}
