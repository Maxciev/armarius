//! The member's own shelves at Hardcover (READING-LIFE.md, decisions 10 to 12): what they read
//! there, asked for, and what they read here, written there when they press for it.
//!
//! From Hardcover's published schema (`schema.graphql` and the guides of its documentation, read on
//! 2026-12-29), and tried on a stand-in only: no account was ever read nor written by a session.
//!
//! Reading asks for the leave `read:library`, writing for `write:library`. One that is missing is
//! answered "HTTP 403", which is `hardcoverNoLeave` here; a key that is refused is `hardcoverToken`.
//!
//! What is written there is taken back by nothing here, so a book is read once more just before it is
//! written, and left alone when it is not as it was shown. Nothing is ever deleted there. A request
//! that adds a day is sent once (a day written twice would be a book read twice); one that gives a
//! value may be sent again, and is, for Hardcover dates a reading by itself until it is given its own.

use super::hardcover::{gql, writers};
use super::http::Http;
use crate::error::{AppError, AppResult};
use serde::{Deserialize, Serialize};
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
const TRIES: usize = 4;
/// How long before a request that was lost is sent again.
const LOST: Duration = Duration::from_secs(if cfg!(test) { 0 } else { 5 });

const ME: &str = "query { me { id } }";

const COUNT: &str = "query($me: Int!) { user_books_aggregate(where: {user_id: {_eq: $me}}) { aggregate { count } } }";

const MINE: &str = r#"query($me: Int!, $limit: Int!, $after: Int!) {
  user_books(where: {user_id: {_eq: $me}, id: {_gt: $after}}, order_by: {id: asc}, limit: $limit) {
    id book_id status_id rating has_review
    user_book_reads { id started_at finished_at finished_at_precision }
    edition { title isbn_13 isbn_10 }
    book { title contributions(limit: 6) { contribution author { name } } }
  }
}"#;

/// The member's entries for one book, as [`MINE`] gives them.
const ONE: &str = r#"query($me: Int!, $book: Int!) {
  user_books(where: {user_id: {_eq: $me}, book_id: {_eq: $book}}, order_by: {id: asc}) {
    id book_id status_id rating has_review
    user_book_reads { id started_at finished_at finished_at_precision }
    edition { title isbn_13 isbn_10 }
    book { title contributions(limit: 6) { contribution author { name } } }
  }
}"#;

const BY_ISBN: &str = "query($isbns: [String!]!) { editions(where: {isbn_13: {_in: $isbns}}) { isbn_13 book_id } }";

const ADD: &str = r#"mutation($object: UserBookCreateInput!) {
  insert_user_book(object: $object) { id error user_book { user_book_reads { id started_at finished_at finished_at_precision } } }
}"#;

const CHANGE: &str = r#"mutation($id: Int!, $object: UserBookUpdateInput!) {
  update_user_book(id: $id, object: $object) { id error user_book { user_book_reads { id started_at finished_at finished_at_precision } } }
}"#;

const ADD_READ: &str = r#"mutation($id: Int!, $read: DatesReadInput!) {
  insert_user_book_read(user_book_id: $id, user_book_read: $read) { id error }
}"#;

const CHANGE_READ: &str = r#"mutation($id: Int!, $read: DatesReadInput!) {
  update_user_book_read(id: $id, object: $read) { id error }
}"#;

/// Once the book was read, or is being read.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Reading {
    pub id: i64,
    pub started: Option<String>,
    /// When it was finished, as far as the site knows: a day, or a month or a year alone ("2023-05").
    pub finished: Option<String>,
}

/// A book of the member's shelves.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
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
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Written {
    /// Whose shelves were read.
    pub me: i64,
    pub title: String,
    /// Hardcover's number for the book.
    pub book: i64,
    /// The member's own entry for the book, as it was read; None for a book not on their shelves.
    pub seen: Option<Entry>,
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
    let mut reads: Vec<Reading> = list
        .iter()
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
        .collect();
    // (the site says them in no order: two answers are compared)
    reads.sort_by_key(|read| read.id);
    reads
}

fn entry(row: &Value) -> Option<Entry> {
    let isbn = |name: &str| text(&row["edition"][name]);
    let (id, edition) = (row["id"].as_i64()?, text(&row["edition"]["title"]));
    Some(Entry {
        id,
        book: row["book_id"].as_i64()?,
        status: row["status_id"].as_i64().unwrap_or(0),
        rating: number(&row["rating"]).filter(|stars| *stars > 0.0),
        // (one without a title is on the shelves all the same: it is not to be put there again)
        title: text(&row["book"]["title"]).or_else(|| edition.clone()).unwrap_or_else(|| format!("#{id}")),
        edition,
        isbn: isbn("isbn_13").or_else(|| isbn("isbn_10")),
        authors: writers(&row["book"]["contributions"]),
        reads: readings(row),
        review: row["has_review"].as_bool().unwrap_or(false),
    })
}

/// Hardcover's number for the member whose key it is.
pub fn me(http: &Http, token: &str) -> AppResult<i64> {
    let me = asked(http, token, ME, json!({}))?;
    let me = if me["me"].is_array() { &me["me"][0] } else { &me["me"] };
    me["id"].as_i64().ok_or_else(|| AppError::new("hardcoverToken", "hardcover: whose key it is was not said"))
}

fn rows(answer: &Value) -> AppResult<&Vec<Value>> {
    answer["user_books"].as_array().ok_or_else(|| AppError::new("source", "hardcover: the shelves were not given"))
}

/// The books on this member's shelves, in the order they were put there; `progress` says how many
/// were read, of how many. "cancelled" when the client was. All of them or an error: a book that is
/// there and was not read would be put there again.
pub fn mine(http: &Http, token: &str, me: i64, progress: &dyn Fn(usize, usize)) -> AppResult<Vec<Entry>> {
    let counted = asked(http, token, COUNT, json!({ "me": me }))?;
    let count = counted["user_books_aggregate"]["aggregate"]["count"].as_u64();
    let all = count.ok_or_else(|| AppError::new("source", "hardcover: how many books are on the shelves was not said"))? as usize;
    let mut entries: Vec<Entry> = Vec::new();
    let (mut rows_read, mut after) = (0, 0);
    while rows_read < all {
        progress(rows_read, all);
        let page = asked(http, token, MINE, json!({ "me": me, "limit": PAGE, "after": after }))?;
        let page = rows(&page)?;
        // (a page may be shorter than what was asked, for the site has its own most, but not empty)
        let last = page.last().and_then(|row| row["id"].as_i64()).filter(|last| *last > after);
        after = last.ok_or_else(|| AppError::new("source", format!("hardcover: {rows_read} books of {all} were given")))?;
        rows_read += page.len();
        entries.extend(page.iter().filter_map(entry));
    }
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

/// Whether this error leaves in doubt what became of the request: all but the plain refusals (an
/// "HTTP 4xx", or a stop before it was sent). An answer cut in the middle says nothing of what was
/// written.
fn lost(error: &AppError) -> bool {
    error.code == "network" || (error.code == "source" && !error.detail.contains(": HTTP 4"))
}

/// Asks until Hardcover answers, a few times at most: when it says it was asked too much (it did
/// nothing then), and when the request was lost, if `again` says that it may be sent twice.
fn patiently<T>(http: &Http, again: bool, ask: impl Fn() -> AppResult<T>) -> AppResult<T> {
    for _ in 1..TRIES {
        let wait = match ask() {
            Err(error) if error.detail.ends_with("HTTP 429") => BUSY,
            Err(error) if again && lost(&error) => LOST,
            answer => return answer,
        };
        if !http.wait(wait) {
            return Err(AppError::new("cancelled", ""));
        }
    }
    ask()
}

/// Sends one request that writes, and gives what it says it did.
fn told(http: &Http, token: &str, again: bool, query: &str, name: &str, variables: Value) -> AppResult<Value> {
    let answer = patiently(http, again, || asked(http, token, query, variables.clone()))?;
    let done = &answer[name];
    match text(&done["error"]) {
        Some(error) => Err(AppError::new("source", format!("hardcover: {error}"))),
        None if done["id"].is_null() => Err(AppError::new("source", "hardcover: nothing was said of what was written")),
        None => Ok(done.clone()),
    }
}

/// The member's entry for this book as it is now; `id`: which one, when there are several.
fn now(http: &Http, token: &str, again: bool, me: i64, book: i64, id: Option<i64>) -> AppResult<Option<Entry>> {
    let answer = patiently(http, again, || asked(http, token, ONE, json!({ "me": me, "book": book })))?;
    let mut entries = rows(&answer)?.iter().filter_map(entry);
    Ok(match id {
        Some(id) => entries.find(|entry| entry.id == id),
        None => entries.next(),
    })
}

impl Entry {
    /// Whether these two answers say the same of the member's book.
    fn same(&self, other: &Entry) -> bool {
        (self.id, self.book, self.status, self.rating, &self.reads) == (other.id, other.book, other.status, other.rating, &other.reads)
    }
}

/// Whether the member's book is as it was.
fn unchanged(one: Option<&Entry>, other: Option<&Entry>) -> bool {
    match (one, other) {
        (Some(one), Some(other)) => one.same(other),
        (None, None) => true,
        _ => false,
    }
}

/// Gives the readings Hardcover ended or made by itself, those of `reads` that were not finished in
/// `seen`, the days the library has, or none; `days` keeps those that are left.
fn put_right<'a>(http: &Http, token: &str, again: bool, seen: &[Reading], reads: impl Iterator<Item = &'a Reading>, days: &mut Vec<String>) -> AppResult<()> {
    for read in reads {
        let was = seen.iter().find(|known| known.id == read.id);
        if read.finished.is_none() || was.is_some_and(|known| known.finished.is_some()) {
            continue;
        }
        // (one Hardcover made has no beginning that is known; one that was there keeps its own)
        let begun = read.started.as_ref().filter(|_| was.is_some());
        let day = days.pop_if(|day| begun.is_none_or(|begun| begun <= day));
        let mut change = json!({ "finished_at": day });
        if day.is_some() {
            change["finished_at_precision"] = json!(1);
        }
        if was.is_none() {
            change["started_at"] = Value::Null;
        }
        told(http, token, again, CHANGE_READ, "update_user_book_read", json!({ "id": read.id, "read": change }))?;
    }
    Ok(())
}

/// Ends a writing that was cut before the day Hardcover gave by itself was put right; `by_itself`
/// says whether a day may be that one. What else the member did there since is left as it is.
/// (`http` is the client of a look, which has its own patience.)
pub fn end(http: &Http, token: &str, written: &Written, by_itself: &dyn Fn(&str) -> bool) -> AppResult<()> {
    let entry = now(http, token, false, written.me, written.book, written.seen.as_ref().map(|seen| seen.id))?;
    let Some(entry) = entry.filter(|entry| entry.status == READ) else { return Ok(()) };
    let reads = entry.reads.iter().filter(|read| read.finished.as_deref().is_some_and(by_itself));
    put_right(http, token, false, written.seen.as_ref().map(|seen| seen.reads.as_slice()).unwrap_or_default(), reads, &mut written.finished.clone())
}

/// Why a book was not written, or not wholly.
#[derive(Debug)]
pub struct Unwritten {
    pub error: AppError,
    /// It may be shown there as finished on the day it was sent.
    pub dated: bool,
}

impl From<AppError> for Unwritten {
    fn from(error: AppError) -> Self {
        Self { error, dated: false }
    }
}

/// Writes these marks on the member's shelves: how far the book is and its stars first, then its
/// days. Nothing when the book is not there as it was shown.
///
/// Told that a book is read, Hardcover ends the reading under way, or makes one, by itself, and
/// dates it. That reading is given the day the library has; or no day, when the library has none: a
/// book read ten years ago was not finished today. So `http` is not to be stopped in the middle, and
/// `note` is called just before the first of these requests (nothing is written when it fails).
pub fn write(http: &Http, token: &str, written: &Written, note: &dyn Fn() -> AppResult<()>) -> Result<(), Unwritten> {
    let known = now(http, token, true, written.me, written.book, written.seen.as_ref().map(|seen| seen.id))?;
    if !unchanged(known.as_ref(), written.seen.as_ref()) {
        return Err(AppError::new("source", "hardcover: the book has changed there since it was shown").into());
    }
    let mut object = serde_json::Map::new();
    if let Some(status) = written.status {
        object.insert("status_id".into(), json!(status));
    }
    if let Some(rating) = written.rating {
        object.insert("rating".into(), json!(rating));
    }
    let (id, reads, status) = if let Some(known) = known.as_ref().filter(|_| object.is_empty()) {
        (known.id, known.reads.clone(), known.status)
    } else {
        note()?;
        let done = match &known {
            // (the values are the same the second time, but the day it dates by itself might not be)
            Some(known) => told(http, token, false, CHANGE, "update_user_book", json!({ "id": known.id, "object": object })),
            None => {
                object.insert("book_id".into(), json!(written.book));
                told(http, token, false, ADD, "insert_user_book", json!({ "object": object }))
            }
        };
        let status = written.status.or(known.as_ref().map(|known| known.status)).unwrap_or(0);
        match done {
            Ok(done) if done["id"].is_i64() && done["user_book"]["user_book_reads"].is_array() => (done["id"].as_i64().unwrap_or(0), readings(&done["user_book"]), status),
            Err(error) if !lost(&error) => return Err(error.into()),
            // the answer was lost, and perhaps it alone: what is there says it
            done => {
                let entry = now(http, token, true, written.me, written.book, known.as_ref().map(|known| known.id)).map_err(|error| Unwritten { error, dated: written.status == Some(READ) })?;
                match entry {
                    Some(entry) if !unchanged(known.as_ref(), Some(&entry)) => (entry.id, entry.reads, status),
                    _ => return Err(done.err().unwrap_or_else(|| AppError::new("source", "hardcover: the book was not written")).into()),
                }
            }
        }
    };
    let mut days = written.finished.clone();
    let seen = written.seen.as_ref().map(|seen| seen.reads.as_slice()).unwrap_or_default();
    if written.status == Some(READ) {
        put_right(http, token, true, seen, reads.iter(), &mut days).map_err(|error| Unwritten { error, dated: true })?;
    } else if status == READ {
        // a reading said there without its day gets it, rather than one reading more (of a book that
        // is not read there, one without its day is under way, or was left)
        for read in seen.iter().filter(|read| read.finished.is_none()) {
            let Some(day) = days.pop_if(|day| read.started.as_ref().is_none_or(|started| started <= day)) else { continue };
            told(http, token, true, CHANGE_READ, "update_user_book_read", json!({ "id": read.id, "read": { "finished_at": day, "finished_at_precision": 1 } }))?;
        }
    }
    for day in days {
        told(http, token, false, ADD_READ, "insert_user_book_read", json!({ "id": id, "read": { "finished_at": day, "finished_at_precision": 1 } }))?;
    }
    Ok(())
}
