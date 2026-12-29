//! Hardcover, both ways: the member's shelves there compared with the library as a file is, and
//! what the library says of its books, to be written there when the user presses for it
//! (READING-LIFE.md, decisions 10 to 12; the site's own side is `releases/hardcover_shelf.rs`).
//!
//! What is written there only adds: a book never goes back, stars given there stay, and a day it
//! has already is not written again. A book is told of only when it is surely the one: found on the
//! member's shelves without a doubt, or by its ISBN. One of the volumes a work was cut into is not.

use super::compare::{self, Owned, Shelf, compare, with_isbn};
use super::{Left, Line, Look, Service, Status, table};
use crate::error::{AppError, AppResult};
use crate::folder::card::Card;
use crate::folder::{days, marks};
use crate::releases::hardcover_shelf::{self as site, Entry, Written};
use crate::releases::http::Http;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// How far the book is there; None for a book the member wants to see no more.
fn status(entry: &Entry) -> Option<Status> {
    match entry.status {
        site::WANTED => Some(Status::ToRead),
        site::READING => Some(Status::Reading),
        site::READ => Some(Status::Read),
        site::PAUSED | site::GIVEN_UP => Some(Status::Aside),
        _ => None,
    }
}

/// The days it was finished, those the site has to the day.
fn finished(entry: &Entry) -> Vec<String> {
    entry.reads.iter().filter_map(|read| read.finished.clone()).filter(|day| days::is_day(day)).collect()
}

/// The shelves as the lines of a file: each book under the title of the edition the member chose,
/// and the work's own title beside, by the edition's ISBN.
fn lines(entries: &[Entry]) -> (Vec<Line>, HashMap<String, Vec<String>>) {
    let mut originals: HashMap<String, Vec<String>> = HashMap::new();
    let line = |entry: &Entry| {
        let isbn = entry.isbn.as_deref().and_then(table::isbn);
        // (without an ISBN, nothing would tie the two titles)
        let title = entry.edition.clone().filter(|_| isbn.is_some()).unwrap_or_else(|| entry.title.clone());
        if let Some(isbn) = &isbn {
            originals.entry(isbn.clone()).or_default().push(entry.title.clone());
        }
        let status = status(entry);
        let mut line = Line::new(isbn, title, entry.authors.first().cloned().unwrap_or_default(), status).rated(entry.rating);
        line.people.extend(entry.authors.iter().skip(1).map(|name| compare::words(name)));
        if status == Some(Status::Read) {
            line.finished = finished(entry);
        }
        line
    };
    (entries.iter().map(line).collect(), originals)
}

/// Asks Hardcover what is on the member's shelves, and says what it would change here; writes
/// nothing. `progress`: books read, in all.
pub fn look(library: &Path, data: &Path, http: &Http, token: &str, now: i64, progress: &dyn Fn(usize, usize)) -> AppResult<Look> {
    let entries = site::mine(http, token, site::me(http, token)?, progress)?;
    let (lines, originals) = lines(&entries);
    // (its lists are not counted: that asks for a leave of its own)
    let left = Left { reviews: entries.iter().filter(|entry| entry.review).count(), shelves: 0 };
    let shelf = Shelf::read(library, data)?;
    let by_isbn = with_isbn(data, &lines.iter().map(|line| line.isbn.clone()).collect::<Vec<_>>())?;
    Ok(Look { left, ..compare(&shelf, Service::Hardcover, &lines, &by_isbn, &originals, now) })
}

/// A book Hardcover would be told of, as it is shown.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Sent {
    pub id: i64,
    pub title: String,
    /// How far it is here; None when that is not what is new.
    pub status: Option<Status>,
    pub rating: Option<f64>,
    /// The days it was finished that are not there.
    pub finished: Vec<String>,
    /// How far it is there; None for a book not on the member's shelves.
    pub there: Option<Status>,
}

/// What Hardcover would be told, before anything is written.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ToSend {
    pub books: Vec<Sent>,
    /// Books that are there as they are here.
    pub same: usize,
    /// Books with a mark here that Hardcover does not know by their ISBN, or that have none.
    pub missing: usize,
    /// What is written for each of `books` (kept on this side, not sent to the window).
    #[serde(skip)]
    pub written: Vec<(i64, Written)>,
}

/// What the library says of a book: how far it is, None when it says nothing of that.
fn here(book: &Owned) -> Option<Status> {
    book.read.or(book.wanted.then_some(Status::ToRead))
}

/// Whether the member is reading there once more, or means to, a book the library knows of an
/// earlier reading alone: "read" here says nothing then of the reading there, and does not end it.
/// `days`: those the library has and the site has not, the oldest first.
fn read_again_there(entry: &Entry, days: &[String]) -> bool {
    let newest = days.last();
    let last = entry.reads.iter().filter_map(|read| read.finished.as_ref()).max();
    let begun = entry.reads.iter().filter(|read| read.finished.is_none()).filter_map(|read| read.started.as_ref()).max();
    // (a day before the one that was begun there)
    let earlier = newest.zip(begun).is_some_and(|(newest, begun)| newest < begun);
    earlier || last.is_some_and(|last| newest.is_none_or(|newest| newest < last))
}

/// What is new of the book for the site, given what it has there; None when nothing is. `me`: whose
/// shelves they are.
fn news(book: &Owned, me: i64, number: i64, there: Option<&Entry>, now: i64) -> Option<(Sent, Written)> {
    let ours = here(book);
    let theirs = there.and_then(status);
    // (a book given up here that is being read there: the user says so by the tick)
    let forward = |ours: &Status| theirs.is_none_or(|theirs| *ours > theirs || (*ours == Status::Aside && theirs == Status::Reading));
    let rating = book.rated.filter(|_| there.is_none_or(|entry| entry.rating.is_none()));
    let known = there.map(finished).unwrap_or_default();
    // a month or a year there says it already
    let said = |day: &String| there.is_some_and(|entry| entry.reads.iter().filter_map(|read| read.finished.as_ref()).any(|when| when.len() < 10 && day.starts_with(when)));
    let mut days = if ours.is_some_and(|ours| ours >= Status::Reading) { marks::more_days(&known, &book.finished, now) } else { Vec::new() };
    days.retain(|day| !said(day));
    let new = ours.filter(forward).filter(|ours| *ours != Status::Read || !there.is_some_and(|entry| read_again_there(entry, &days)));
    if new.is_none() && rating.is_none() && days.is_empty() {
        return None;
    }
    let number_of = |status: Status| match status {
        Status::ToRead => site::WANTED,
        Status::Aside => site::PAUSED,
        Status::Reading => site::READING,
        Status::Read => site::READ,
    };
    let written = Written { me, title: book.title.clone(), book: number, seen: there.cloned(), status: new.map(number_of), rating, finished: days.clone() };
    Some((Sent { id: book.id, title: book.title.clone(), status: new, rating, finished: days, there: theirs }, written))
}

/// Says what Hardcover would be told of the library's books: those read, being read, set aside, to
/// read or given stars. The site is only read.
pub fn to_send(library: &Path, data: &Path, http: &Http, token: &str, now: i64, progress: &dyn Fn(usize, usize)) -> AppResult<ToSend> {
    let me = site::me(http, token)?;
    let entries = site::mine(http, token, me, progress)?;
    let (lines, originals) = lines(&entries);
    let shelf = Shelf::read(library, data)?;
    let by_isbn = with_isbn(data, &lines.iter().map(|line| line.isbn.clone()).collect::<Vec<_>>())?;
    let mut there: HashMap<usize, usize> = HashMap::new();
    for (n, places) in compare::surely(&shelf, &lines, &by_isbn, &originals).into_iter().enumerate() {
        for at in places {
            // (the same book twice on the shelves: the one that is the furthest)
            let known = there.entry(at).or_insert(n);
            if status(&entries[n]) > status(&entries[*known]) {
                *known = n;
            }
        }
    }
    let mut to_send = ToSend::default();
    let told: Vec<(usize, &Owned)> = shelf.books.iter().enumerate().filter(|(_, book)| book.whole() && (here(book).is_some() || book.rated.is_some())).collect();
    // those not on the shelves there are looked for by their ISBN
    let isbn = |book: &Owned| Card::read(&library.join(&book.folder)).ok().and_then(|card| table::isbn(card.identifiers.get("isbn")?));
    let isbns: HashMap<usize, String> = told.iter().filter(|(at, book)| !there.contains_key(at) && here(book).is_some()).filter_map(|(at, book)| Some((*at, isbn(book)?))).collect();
    let mut asked: Vec<String> = isbns.values().cloned().collect();
    asked.sort();
    asked.dedup();
    let numbers = if asked.is_empty() { HashMap::new() } else { site::books_of(http, token, &asked)? };
    let by_number: HashMap<i64, usize> = entries.iter().enumerate().map(|(n, entry)| (entry.book, n)).collect();
    let mut done: HashSet<i64> = HashSet::new();
    for (at, book) in told {
        let entry = there.get(&at).copied();
        // (stars alone put no book on the shelves there: how far it is would be made up)
        if entry.is_none() && here(book).is_none() {
            continue;
        }
        let Some(number) = entry.map(|n| entries[n].book).or_else(|| numbers.get(isbns.get(&at)?).copied()) else {
            to_send.missing += 1;
            continue;
        };
        let entry = entry.or_else(|| by_number.get(&number).copied()).map(|n| &entries[n]);
        // two books here that are one there: the first; and one the member put out of sight stays so
        if !done.insert(number) || entry.is_some_and(|entry| status(entry).is_none()) {
            to_send.same += 1;
            continue;
        }
        match news(book, me, number, entry, now) {
            Some((sent, written)) => {
                to_send.written.push((sent.id, written));
                to_send.books.push(sent);
            }
            None => to_send.same += 1,
        }
    }
    Ok(to_send)
}

/// What became of what was sent.
#[derive(Serialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Told {
    pub sent: usize,
    /// Books that were not written, or not wholly, those not tried among them.
    pub failed: usize,
    pub stopped: bool,
    /// The titles of those that may be shown there as finished today, which could not be put right.
    pub dated: Vec<String>,
}

/// Writes these books on the member's shelves, one after the other; `progress`: books done, in all.
/// `stop` is looked at between two books: `http` has to be one that nothing stops in the middle of
/// one. When Hardcover refuses all of it (the leave, the key, the network), it is not asked again for
/// the rest; that is the error when nothing was written.
pub fn send(http: &Http, stop: &AtomicBool, token: &str, written: &[Written], progress: &dyn Fn(usize, usize)) -> AppResult<Told> {
    let mut told = Told::default();
    let stopped = || stop.load(Ordering::SeqCst);
    if !written.is_empty() && !stopped() {
        let me = site::me(http, token)?;
        if written.iter().any(|one| one.me != me) {
            return Err(AppError::new("source", "hardcover: these were the shelves of another account"));
        }
    }
    for (at, one) in written.iter().enumerate() {
        progress(at, written.len());
        if stopped() {
            told.stopped = true;
            break;
        }
        let Err(site::Unwritten { error, dated }) = site::write(http, token, one) else {
            told.sent += 1;
            continue;
        };
        told.failed += 1;
        if dated {
            told.dated.push(one.title.clone());
        }
        // (asked too much: it would say so of the rest)
        if error.code == "source" && !error.detail.ends_with("HTTP 429") {
            continue;
        }
        if told.sent == 0 && told.dated.is_empty() {
            return Err(error);
        }
        told.failed = written.len() - told.sent;
        break;
    }
    Ok(told)
}
