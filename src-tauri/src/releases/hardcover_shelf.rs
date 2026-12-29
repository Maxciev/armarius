//! The member's own shelves at Hardcover (READING-LIFE.md, decisions 10 to 12): what they read
//! there, asked for, and what they read here, written there when they press for it.
//!
//! From Hardcover's published schema (`schema.graphql` and the guides of its documentation, read on
//! 2026-12-29), and tried on a stand-in only: no account was ever read nor written by a session.
//!
//! Reading asks for the leave `read:library`, writing for `write:library`. One that is missing is
//! answered "HTTP 403", which is `hardcoverNoLeave` here; a key that is refused is `hardcoverToken`.
//!
//! A request that writes is sent once: a day written twice would be a book read twice.

use super::hardcover::{gql, writers};
use super::http::Http;
use crate::error::{AppError, AppResult};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::time::Duration;

/// Hardcover's numbers for how far a book is. (6 is a book the member wants to see no more.)
pub const WANTED: i64 = 1;
pub const READING: i64 = 2;
pub const READ: i64 = 3;
pub const PAUSED: i64 = 4;
pub const GIVEN_UP: i64 = 5;

/// Books asked for at once. The daily allowance counts the requests, not their weight.
const PAGE: usize = 200;
/// ISBNs asked for at once.
const ISBNS: usize = 100;
/// How long a member who asked too much is made to wait, and how many times.
const BUSY: Duration = Duration::from_secs(if cfg!(test) { 0 } else { 20 });
const BUSY_TRIES: usize = 4;

const ME: &str = "query { me { id } }";

const COUNT: &str = "query($me: Int!) { user_books_aggregate(where: {user_id: {_eq: $me}}) { aggregate { count } } }";

const MINE: &str = r#"query($me: Int!, $limit: Int!, $offset: Int!) {
  user_books(where: {user_id: {_eq: $me}}, order_by: {id: asc}, limit: $limit, offset: $offset) {
    id book_id status_id rating has_review
    user_book_reads { id started_at finished_at finished_at_precision }
    edition { title isbn_13 isbn_10 }
    book { title contributions(limit: 6) { contribution author { name } } }
  }
}"#;

const BY_ISBN: &str = "query($isbns: [String!]!) { editions(where: {isbn_13: {_in: $isbns}}) { isbn_13 book_id } }";

const ADD: &str = r#"mutation($object: UserBookCreateInput!) {
  insert_user_book(object: $object) { id error user_book { user_book_reads { id started_at finished_at } } }
}"#;

const CHANGE: &str = r#"mutation($id: Int!, $object: UserBookUpdateInput!) {
  update_user_book(id: $id, object: $object) { id error user_book { user_book_reads { id started_at finished_at } } }
}"#;

const ADD_READ: &str = r#"mutation($id: Int!, $read: DatesReadInput!) {
  insert_user_book_read(user_book_id: $id, user_book_read: $read) { id error }
}"#;

const CHANGE_READ: &str = r#"mutation($id: Int!, $read: DatesReadInput!) {
  update_user_book_read(id: $id, object: $read) { id error }
}"#;

const DROP_READ: &str = "mutation($id: Int!) { delete_user_book_read(id: $id) { id error } }";

/// Once the book was read, or is being read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reading {
    pub id: i64,
    pub started: Option<String>,
    /// When it was finished, as far as the site knows: a day, or a month or a year alone ("2023-05").
    pub finished: Option<String>,
}

/// A book of the member's shelves.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: i64,
    pub book: i64,
    pub status: i64,
    pub rating: Option<f64>,
    /// The work's title, most often in English.
    pub title: String,
    /// The title and the ISBN of the edition the member chose.
    pub edition: Option<String>,
    pub isbn: Option<String>,
    pub authors: Vec<String>,
    pub reads: Vec<Reading>,
    pub review: bool,
}

/// What is to be written there of one book: what is None is left as it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Written {
    /// The member's own entry for the book, and its readings; None for a book not on their shelves.
    pub entry: Option<i64>,
    pub reads: Vec<Reading>,
    /// Hardcover's number for the book.
    pub book: i64,
    pub status: Option<i64>,
    pub rating: Option<f64>,
    /// The days it was finished that are not there, the oldest first.
    pub finished: Vec<String>,
}

fn asked(http: &Http, token: &str, query: &str, variables: Value) -> AppResult<Value> {
    gql(http, token, query, variables).map_err(|error| {
        let refused = (error.code == "hardcoverToken" && error.detail.contains("403")) || error.detail.contains("insufficient_scope");
        if refused { AppError::new("hardcoverNoLeave", error.detail) } else { error }
    })
}

/// A number of the database: written as one, or as text.
fn number(value: &Value) -> Option<f64> {
    value.as_f64().or_else(|| value.as_str()?.parse().ok())
}

fn text(value: &Value) -> Option<String> {
    value.as_str().map(str::trim).filter(|text| !text.is_empty()).map(str::to_string)
}

fn readings(entry: &Value) -> Vec<Reading> {
    let day = |value: &Value| text(value).and_then(|text| text.get(..10).map(str::to_string));
    let list = entry["user_book_reads"].as_array().map(Vec::as_slice).unwrap_or_default();
    list.iter()
        .filter_map(|read| {
            // (1: the day; 2: the month; 3: the year)
            let known = match read["finished_at_precision"].as_i64() {
                Some(2) => 7,
                Some(3) => 4,
                _ => 10,
            };
            let finished = day(&read["finished_at"]).and_then(|day| day.get(..known).map(str::to_string));
            Some(Reading { id: read["id"].as_i64()?, started: day(&read["started_at"]), finished })
        })
        .collect()
}

fn entry(row: &Value) -> Option<Entry> {
    let isbn = |name: &str| text(&row["edition"][name]);
    Some(Entry {
        id: row["id"].as_i64()?,
        book: row["book_id"].as_i64()?,
        status: row["status_id"].as_i64().unwrap_or(0),
        rating: number(&row["rating"]).filter(|stars| *stars > 0.0),
        title: text(&row["book"]["title"])?,
        edition: text(&row["edition"]["title"]),
        isbn: isbn("isbn_13").or_else(|| isbn("isbn_10")),
        authors: writers(&row["book"]["contributions"]),
        reads: readings(row),
        review: row["has_review"].as_bool().unwrap_or(false),
    })
}

/// The books on the member's shelves, in the order they were put there; `progress` says how many
/// were read, of how many. "cancelled" when the client was.
pub fn mine(http: &Http, token: &str, progress: &dyn Fn(usize, usize)) -> AppResult<Vec<Entry>> {
    let me = asked(http, token, ME, json!({}))?;
    let me = if me["me"].is_array() { &me["me"][0] } else { &me["me"] };
    let me = me["id"].as_i64().ok_or_else(|| AppError::new("hardcoverToken", "hardcover: whose key it is was not said"))?;
    let counted = asked(http, token, COUNT, json!({ "me": me }))?;
    let all = counted["user_books_aggregate"]["aggregate"]["count"].as_u64().unwrap_or(0) as usize;
    let mut entries: Vec<Entry> = Vec::new();
    let mut rows_read = 0;
    loop {
        progress(rows_read.min(all), all);
        let page = asked(http, token, MINE, json!({ "me": me, "limit": PAGE, "offset": rows_read }))?;
        let rows = page["user_books"].as_array().cloned().unwrap_or_default();
        rows_read += rows.len();
        entries.extend(rows.iter().filter_map(entry));
        // (a page may be shorter than what was asked: the site has its own most)
        if rows.is_empty() || (all > 0 && rows_read >= all) {
            break;
        }
    }
    // (a page read while a book is put on the shelves can name one twice)
    let mut seen = std::collections::HashSet::new();
    entries.retain(|entry| seen.insert(entry.id));
    Ok(entries)
}

/// Hardcover's number for the book each of these ISBNs (of thirteen digits) is an edition of.
pub fn books_of(http: &Http, token: &str, isbns: &[String]) -> AppResult<HashMap<String, i64>> {
    let mut found = HashMap::new();
    for some in isbns.chunks(ISBNS) {
        let answer = asked(http, token, BY_ISBN, json!({ "isbns": some }))?;
        for edition in answer["editions"].as_array().map(Vec::as_slice).unwrap_or_default() {
            if let (Some(isbn), Some(book)) = (text(&edition["isbn_13"]), edition["book_id"].as_i64()) {
                found.entry(isbn).or_insert(book);
            }
        }
    }
    Ok(found)
}

/// Sends one request that writes, and gives what it says it did. Sent again only when Hardcover
/// said it was asked too much, and so wrote nothing.
fn told(http: &Http, token: &str, query: &str, name: &str, variables: Value) -> AppResult<Value> {
    let mut tries = 1;
    let answer = loop {
        match asked(http, token, query, variables.clone()) {
            Err(error) if error.detail.ends_with("HTTP 429") && tries < BUSY_TRIES => {
                tries += 1;
                if !http.wait(BUSY) {
                    return Err(AppError::new("cancelled", ""));
                }
            }
            answer => break answer?,
        }
    };
    let done = answer[name].clone();
    match text(&done["error"]) {
        Some(error) => Err(AppError::new("source", format!("hardcover: {error}"))),
        None if done.is_null() => Err(AppError::new("source", "hardcover: nothing was said of what was written")),
        None => Ok(done),
    }
}

/// Writes these marks on the member's shelves: how far the book is and its stars first, then its
/// days.
///
/// Told that a book is read, Hardcover ends the reading under way, or makes one, by itself, and
/// dates it. That reading is given the day the library has; or no day, when the library has none: a
/// book read ten years ago was not finished today.
pub fn write(http: &Http, token: &str, written: &Written) -> AppResult<()> {
    let mut object = serde_json::Map::new();
    if let Some(status) = written.status {
        object.insert("status_id".into(), json!(status));
    }
    if let Some(rating) = written.rating {
        object.insert("rating".into(), json!(rating));
    }
    let (id, now) = match written.entry {
        Some(id) if object.is_empty() => (id, written.reads.clone()),
        Some(id) => (id, readings(&told(http, token, CHANGE, "update_user_book", json!({ "id": id, "object": object }))?["user_book"])),
        None => {
            object.insert("book_id".into(), json!(written.book));
            let done = told(http, token, ADD, "insert_user_book", json!({ "object": object }))?;
            let id = done["id"].as_i64().ok_or_else(|| AppError::new("source", "hardcover: the book was not put on the shelves"))?;
            (id, readings(&done["user_book"]))
        }
    };
    let mut days = written.finished.clone();
    if written.status == Some(READ) {
        let was = |read: &Reading| written.reads.iter().find(|known| known.id == read.id);
        for read in now.iter().filter(|read| read.finished.is_some() && was(read).is_none_or(|known| known.finished.is_none())) {
            let day = days.pop();
            // (the days the library has are there already: this would be a reading too many)
            if day.is_none() && was(read).is_none() && written.reads.iter().any(|known| known.finished.is_some()) {
                told(http, token, DROP_READ, "delete_user_book_read", json!({ "id": read.id }))?;
                continue;
            }
            let mut change = json!({ "finished_at": day });
            if day.is_some() {
                change["finished_at_precision"] = json!(1);
            }
            // (begun by Hardcover at this moment, or after the day it was finished)
            if was(read).is_none() || day.is_none_or(|day| read.started.as_ref().is_some_and(|started| *started > day)) {
                change["started_at"] = Value::Null;
            }
            told(http, token, CHANGE_READ, "update_user_book_read", json!({ "id": read.id, "read": change }))?;
        }
    }
    // a reading said there without its day gets it, rather than one reading more
    let undated = if written.status.is_none() { written.reads.iter().filter(|read| read.finished.is_none()).map(|read| read.id).collect() } else { Vec::new() };
    for id in undated {
        let Some(day) = days.pop() else { break };
        told(http, token, CHANGE_READ, "update_user_book_read", json!({ "id": id, "read": { "finished_at": day, "finished_at_precision": 1 } }))?;
    }
    for day in days {
        told(http, token, ADD_READ, "insert_user_book_read", json!({ "id": id, "read": { "finished_at": day, "finished_at_precision": 1 } }))?;
    }
    Ok(())
}
