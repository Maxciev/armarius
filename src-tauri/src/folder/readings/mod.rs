//! What was read, brought from elsewhere (READING-LIFE.md, decision 10): the file another service
//! gives its members of their own books, compared with the library, shown, then written into the
//! books' cards. The file is the member's, exported by them. Hardcover gives none: it is asked,
//! through the member's own account, and is told what they read here when they press for it
//! (`hardcover.rs`).
//!
//! Each service has its file here (`babelio.rs`, `goodreads.rs`, `storygraph.rs`): the names of its
//! columns, the words of its marks, how it writes a title. What they have in common is beside: a
//! table read as text (`table.rs`), its lines looked for among the library's books and compared with
//! what the books' cards say (`compare.rs`). Which service a file is from is found from its first
//! line.
//!
//! A mark only ever goes forward: a book read stays read, one being read here is not begun again,
//! and a rating the book has is kept. What a service has and Armarius does not keep (the text of a
//! review, its shelves and tags) is counted, and said.

mod babelio;
mod compare;
mod goodreads;
pub mod hardcover;
mod storygraph;
mod table;

use super::edit::Brought;
use crate::error::{AppError, AppResult};
use crate::sorting::collect::Net;
use compare::{Named, Shelf, compare, with_isbn};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use table::Table;

/// The largest file read: a shelf of 100,000 books is some 15 MB, and some have long reviews.
const MOST_BYTES: u64 = 64 << 20;

/// Whose file it is.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Service {
    #[default]
    Babelio,
    Goodreads,
    StoryGraph,
    Hardcover,
}

impl Service {
    /// Its name, as a card keeps it.
    pub fn name(self) -> &'static str {
        match self {
            Service::Babelio => "Babelio",
            Service::Goodreads => "Goodreads",
            Service::StoryGraph => "StoryGraph",
            Service::Hardcover => "Hardcover",
        }
    }

    /// Whether the BnF may know the original title of the book its file gives this ISBN: any, for
    /// Babelio's French shelves; of an international service, the editions published in French.
    /// Hardcover gives the work's own title itself.
    fn asks_of(self, isbn: &str) -> bool {
        match self {
            Service::Babelio => true,
            Service::Goodreads | Service::StoryGraph => isbn.starts_with("9782") || isbn.starts_with("97910"),
            Service::Hardcover => false,
        }
    }
}

/// How far a book is, the least first: the furthest of several lines is kept.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    ToRead,
    /// Begun, and given up or left for later.
    Aside,
    Reading,
    Read,
}

/// One line of the file.
#[derive(Clone, Debug, PartialEq)]
struct Line {
    isbn: Option<String>,
    /// The title as the file has it.
    title: String,
    /// The same, taken apart, without the volume it is of a work sold in several, and that volume.
    named: Named,
    part: Option<(u32, u32)>,
    author: String,
    /// The words of the name of each of its authors.
    people: Vec<BTreeSet<String>>,
    /// None for a status that says nothing of a reading (a book lent).
    status: Option<Status>,
    /// Stars, by halves; None for a book not rated.
    rating: Option<f64>,
    /// The file has other stars than those, which had to be rounded.
    rounded: bool,
    /// The days it was finished, for a book read, when the file says them.
    finished: Vec<String>,
}

impl Line {
    fn new(isbn: Option<String>, title: String, author: String, status: Option<Status>) -> Line {
        let (plain, part) = compare::part_of(&title);
        Line { isbn, named: compare::named(&plain), part, people: vec![compare::words(&author)], title, author, status, rating: None, rounded: false, finished: Vec::new() }
    }

    /// Gives it these stars of the file; 0 is none.
    fn rated(mut self, stars: Option<f64>) -> Line {
        self.rating = stars.map(|n| ((n * 2.0).round() / 2.0).max(0.5));
        self.rounded = self.rating != stars;
        self
    }
}

/// What the file has that is not brought.
#[derive(Serialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Left {
    /// Books with a review.
    pub reviews: usize,
    /// The member's own shelves and tags.
    pub shelves: usize,
}

/// How a book of the library was found.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub enum By {
    Isbn,
    Title,
    /// By the title it had in its first language.
    Original,
}

/// A book of the library the file says something new of.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub id: i64,
    pub uuid: String,
    pub title: String,
    pub authors: Vec<String>,
    /// The mark it would be given, being read or read; None when that is not what is new.
    pub status: Option<Status>,
    /// It would be set aside.
    pub aside: bool,
    /// It would be put on the shelf "To read".
    pub to_read: bool,
    /// The days it was finished that its card does not have.
    pub finished: Vec<String>,
    pub rating: Option<f64>,
    pub by: By,
    /// False when only a part of the title is the same, or only the series and the number, or for a
    /// book being read here that the file says is set aside (`begun`): shown, and not chosen unless
    /// the user does. True, all it would be given is of sure lines.
    pub sure: bool,
    /// The file says it was set aside, and it is being read here.
    pub begun: bool,
    /// The titles in the file.
    pub from: Vec<String>,
}

/// A line of the file whose book the library does not have, as far as is known.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Missing {
    pub title: String,
    pub author: String,
}

/// What the file would change, before anything is written.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Look {
    pub kind: Service,
    /// The books of the file.
    pub lines: usize,
    /// In the order of the file.
    pub found: Vec<Found>,
    /// Books of the library that say it already.
    pub same: usize,
    pub missing: Vec<Missing>,
    pub left: Left,
    /// The books found whose new stars had to be rounded to the half.
    pub rounded: usize,
    /// How many ISBNs the BnF was not asked about, of the lines not found or not surely.
    pub askable: usize,
    /// Those ISBNs (not sent to the window).
    #[serde(skip)]
    to_ask: Vec<String>,
    /// The BnF did not answer for some.
    pub unanswered: bool,
    pub stopped: bool,
}

/// The file's lines, whose it is, and what is left in it; `notReadings` for a file of no service
/// known here.
fn parse(bytes: &[u8]) -> AppResult<(Service, Vec<Line>, Left)> {
    let table = Table::read(bytes);
    let read = babelio::lines(&table)
        .map(|lines| (Service::Babelio, lines, Left::default()))
        .or_else(|| goodreads::lines(&table).map(|(lines, left)| (Service::Goodreads, lines, left)))
        .or_else(|| storygraph::lines(&table).map(|(lines, left)| (Service::StoryGraph, lines, left)));
    let (service, mut lines, left) = read.ok_or_else(|| AppError::new("notReadings", ""))?;
    lines.retain(|line| !line.title.is_empty());
    Ok((service, lines, left))
}

/// Reads the file at `path` and says what it would change; writes nothing. With `net`, the BnF is
/// asked for the original titles of the books not found, or not surely (`progress`: ISBNs done, in
/// all).
pub fn look(library: &Path, data: &Path, path: &Path, net: Option<&Net>, now: i64, progress: &dyn Fn(usize, usize)) -> AppResult<Look> {
    if std::fs::metadata(path)?.len() > MOST_BYTES {
        return Err(AppError::new("notReadings", path.display()));
    }
    let (kind, lines, left) = parse(&std::fs::read(path)?).map_err(|e| AppError::new(e.code, path.display()))?;
    let shelf = Shelf::read(library, data)?;
    let by_isbn = with_isbn(data, &lines.iter().map(|line| line.isbn.clone()).collect::<Vec<_>>())?;
    let compared = |known: &HashMap<String, Vec<String>>| Look { left, ..compare(&shelf, kind, &lines, &by_isbn, known, now) };
    let first = compared(&HashMap::new());
    let Some(net) = net.filter(|_| first.askable > 0) else { return Ok(first) };
    let (known, unanswered) = babelio::originals(net, &first.to_ask, progress);
    Ok(Look { unanswered, stopped: net.cancelled(), ..compared(&known) })
}

/// What was chosen among the books of a [`Look`], as the window sends it back.
#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Chosen {
    pub id: i64,
    pub uuid: String,
    #[serde(default)]
    pub status: Option<Status>,
    #[serde(default)]
    pub rating: Option<f64>,
    #[serde(default)]
    pub finished: Vec<String>,
    #[serde(default)]
    pub to_read: bool,
    #[serde(default)]
    pub aside: bool,
}

impl Chosen {
    pub fn brought(&self) -> Brought {
        let status = match self.status {
            Some(Status::Read) => Some("read"),
            Some(Status::Reading) => Some("reading"),
            _ => None,
        };
        Brought { status, rating: self.rating, finished: self.finished.clone(), to_read: self.to_read, aside: self.aside }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_a_file_that_is_no_list_of_readings() {
        for bytes in [&b""[..], b"title;author\nMort;Pratchett", b"Title,Authors,Tags\nMort,Terry Pratchett,", b"\x00\x01\x02\xff"] {
            assert_eq!(parse(bytes).unwrap_err().code, "notReadings");
        }
    }
}
