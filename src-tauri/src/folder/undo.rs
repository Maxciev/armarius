//! The journal of gestures: what Ctrl+Z takes back, and Ctrl+Shift+Z does again.
//!
//! Each book keeps its earlier cards (`history/`), a book removed is in a bin, a shelf is a small
//! file: this journal joins them under one key. It is kept on this computer, in the data folder,
//! one small file per gesture, the last fifty:
//!
//! ```text
//! <data>/gestures/<number>[-d][-u].json
//! ```
//!
//! `-d`: something of the gesture is still done, and can be taken back; `-u`: something of it was
//! taken back, and can be done again. The names alone say which gesture Ctrl+Z or Ctrl+Shift+Z
//! takes, so that noting a gesture reads no other file and writes one (but for a gesture half taken
//! back, whose part taken back is given up: see [`record`]).
//!
//! A gesture names each book it touched and how that book is taken back (a [`Way`]): a card put
//! back from its `history/`, a mark of reading put back, a book out of the bin, books off a shelf
//! or back on it. One gesture on 300 books is one entry, taken back whole. A book is taken back
//! only if it is as the gesture left it: a card changed since (by hand, by a sync tool, by
//! another computer) is left alone, and said. What cannot be taken back (a book sent to an
//! e-reader, a conversion, a bin emptied) is noted too, so that Ctrl+Z says so instead of
//! reaching past it in silence.
//!
//! How a command notes a gesture (session 34's write of several books is one):
//! 1. its writers push a [`Way`] for each book they change (`edit::update_noted` and the other
//!    `_noted` writers, or [`Way::card`] after an `Open::keep` and a write);
//! 2. once done, the command calls [`record`] once with what it was ([`What`]) and all the ways.
//!
//! Session 39 added three gestures on files and folders, each taken back here: two books made one
//! (`merge.rs`: the formats brought in go to the library's bin, the card is put back, the other
//! book comes out of the bin), a file attached as a format (it goes to the library's bin, or the
//! file it replaced comes back), and every folder renamed (`names::rename_all`: each folder takes
//! its earlier name again, where that name is still free).

use super::apply::{Names, room_for, tidy_back, write_cover};
use super::card::{self, BookFile, COVER_FILE, Card, Open, Reading, forget_entry, history};
use super::create::hash_file;
use super::marks::{Held, Holds};
use super::waiting::{self, Called};
use super::{bin, edit, fields, find, index, lock, names, notes, people, shelves};
use crate::calibre::Book;
use crate::error::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

const DIR: &str = "gestures";

/// How many gestures the journal keeps.
pub const KEPT: usize = 50;

/// One writer of the journal's files at a time.
static JOURNAL: Mutex<()> = Mutex::new(());

/// How one book (or one shelf) touched by a gesture is taken back, and done again.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "how", rename_all = "camelCase")]
pub enum Way {
    /// A card put back: the entry `kept` of the book's `history/` holds the card (and the cover,
    /// when it changed) as it was; `seen` is the card as the gesture left it. Taking it back
    /// keeps the card as it is in a new entry, so that doing it again is the same way back.
    /// `folder` is where the book's folder was before the card was written, when writing it
    /// renamed the folder (a title changed, or calibre's number taken from `Title (901)`): taking
    /// it back gives the folder that name again. (None in the gestures noted before 0.8.0.)
    #[serde(rename_all = "camelCase")]
    Card {
        id: i64,
        book: String,
        title: String,
        kept: String,
        seen: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        folder: Option<String>,
        /// The names the files should have had then, when a program that held one had kept them from it
        /// (`waiting.rs`): the card in `history/` has those they had.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        files: Vec<String>,
    },
    /// A mark of reading put back (no entry of `history/` is kept for one), and the stars when
    /// the gesture gave some with it (`rated`: a rating brought from another service, which has its
    /// entry). The card is not put back whole, as `Card` does: that may rename the folder and files.
    /// `marks` is what a card says beside it: absent in a gesture of an earlier version, which wrote
    /// none of it.
    #[serde(rename_all = "camelCase")]
    Reading {
        id: i64,
        book: String,
        title: String,
        back: Option<Reading>,
        back_changed: Option<String>,
        seen: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rated: Option<Rated>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        marks: Option<Box<Marks>>,
        /// Whose mark it is: a person of `people.rs`, None for the library's first, whose are on the
        /// card. It is taken back where it was written, whoever is at the window by then.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        person: Option<String>,
        /// Of another person's, whose mark no entry of `history/` holds: the mark as the last turn left
        /// it. A turn killed after it wrote what was there before is known by it (`mark_turned`), and
        /// what it wrote over is found again. Noted for a merge, whose turns go on after a kill.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        left: Option<Box<people::Mark>>,
    },
    /// A book removed: in the library's bin (`entry`), or the system's (None), from `folder`.
    #[serde(rename_all = "camelCase")]
    Bin { id: i64, book: String, title: String, folder: String, entry: Option<String> },
    /// Books (their cards' ids) put on a shelf made by hand (`on`), or taken off it.
    #[serde(rename_all = "camelCase")]
    Shelf { shelf: String, name: String, books: Vec<String>, on: bool },
    /// Files of a book that the gesture brought into it (`on`: a format attached, those a merge
    /// brought) or took out of it (a format replaced). Out, a file is in the library's bin
    /// (`entries`, one for each file of `files`, in that order; back in, the entries they came out
    /// of, empty for one that came back to the card alone), and `at` is the place each had among the
    /// card's files, which it takes again (empty when a version before noted the gesture: it comes last); in, it
    /// is in the book's folder
    /// and on its card (known there by its SHA-256, whatever its name). `back_changed` is when
    /// the card said its files changed before the last turn. The rest of the card is not looked
    /// at: a file brought in leaves (but not another that has taken its place, and its name), and
    /// one taken out comes back, whatever was changed since.
    #[serde(rename_all = "camelCase")]
    Files {
        id: i64,
        book: String,
        title: String,
        files: Vec<BookFile>,
        on: bool,
        entries: Vec<String>,
        #[serde(default)]
        at: Vec<usize>,
        back_changed: Option<String>,
        /// When the card says its files changed as long as this is not turned (empty: it does not
        /// say): what a turn begun and killed may have changed on the card already.
        #[serde(default)]
        left_changed: Option<String>,
    },
    /// A book's folder renamed (`from` → `to`, paths in the library).
    #[serde(rename_all = "camelCase")]
    Folder { id: i64, book: String, title: String, from: String, to: String },
    /// The notes a merge brought into a book from the book `other` (their cards' ids); see
    /// `notes::bring` for `brought` and `another_file`. Noted for every merge, one that brought
    /// none too: the other book may have some when the merge is done again. Taken back, those not
    /// changed since are removed as a note is; done again, they come back (`to_turn`).
    #[serde(rename_all = "camelCase")]
    Notes { id: i64, book: String, title: String, other: String, another_file: Vec<String>, brought: notes::Brought },
    /// A cover of the book's reserve deleted (`name`, relative to the book's folder): in the
    /// library's bin (`entry`), or the system's (None). Taken back, it comes out of the bin to
    /// where it was; done again, it goes to the bin again. `seen`: the picture, by which a turn
    /// killed halfway is known (`spare_moved`); not said by a version that knew nothing of it.
    #[serde(rename_all = "camelCase")]
    Spare {
        id: i64,
        book: String,
        title: String,
        name: String,
        entry: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        seen: Option<String>,
    },
    /// Values of fields of one's own given to a book (`edit::give_each`): each field as it was, and
    /// the entry of `history/` that holds the card before. The card is not put back whole, as
    /// `Card` does: a value of the user's own renames neither the folder nor the files.
    #[serde(rename_all = "camelCase")]
    Values { id: i64, book: String, title: String, back: Vec<OwnValue>, seen: String, kept: String },
    /// Two versions of a file of the book (`file`: its card, its notes) put together without asking
    /// (`together.rs`): the entry `kept` of `history/` holds the one that was under its name, `seen`
    /// is the file as it was left. Neither the folder nor the files are renamed, whatever the card
    /// says; the other version stays in `history/`.
    #[serde(rename_all = "camelCase")]
    Together { id: i64, book: String, title: String, file: String, kept: String, seen: String },
    /// A field of one's own the gesture made or brought back (`on`), or removed. Its values are on
    /// the books' cards, each with its own way. One made goes only once no book has a value in it:
    /// a value typed since keeps it.
    #[serde(rename_all = "camelCase")]
    Field { field: String, name: String, on: bool },
}

/// The stars a card had, when it said they changed, and the entry of `history/` that holds it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Rated {
    back: Option<f64>,
    back_changed: Option<String>,
    kept: String,
    /// Where they came from (nothing: not said); None in a gesture that did not change it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sources: Option<Vec<crate::sorting::Message>>,
}

/// What a card said of its reading beside the mark itself (`marks.rs`): set aside or not, and the
/// days it was finished.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Marks {
    aside: Option<String>,
    aside_changed: Option<String>,
    finished: Vec<String>,
    finished_changed: Option<String>,
    /// The place the book had on the shelf "To read", which the gesture took it off.
    #[serde(skip_serializing_if = "Option::is_none")]
    to_read: Option<usize>,
    /// The gesture took days off the card: the entry of `history/` that holds them, while they are
    /// off. (Ctrl+Z is refused once the card changed again: they would be nowhere.)
    #[serde(skip_serializing_if = "Option::is_none")]
    kept: Option<String>,
    /// It keeps such an entry each time it is done.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    keeps: bool,
}

/// What a card said of one field of one's own: its value, when it changed and where it came from.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OwnValue {
    field: String,
    value: Option<serde_json::Value>,
    changed: Option<String>,
    sources: Option<Vec<crate::sorting::Message>>,
}

impl OwnValue {
    fn on(card: &Card, field: &str) -> OwnValue {
        let name = fields::on_card(field);
        OwnValue { field: field.into(), value: card.fields.get(field).cloned(), changed: card.changed.get(&name).cloned(), sources: card.sources.get(&name).cloned() }
    }

    fn put_back(&self, card: &mut Card) {
        let name = fields::on_card(&self.field);
        match &self.value {
            Some(value) => card.fields.insert(self.field.clone(), value.clone()),
            None => card.fields.remove(&self.field),
        };
        match &self.sources {
            Some(sources) => card.sources.insert(name.clone(), sources.clone()),
            None => card.sources.remove(&name),
        };
        changed_back(card, &name, &self.changed);
    }
}

/// Puts back when the card said the field changed.
pub(super) fn changed_back(card: &mut Card, field: &str, when: &Option<String>) {
    match when {
        Some(when) => card.changed.insert(field.into(), when.clone()),
        None => card.changed.remove(field),
    };
}

impl Way {
    /// A card changed: `kept` is the entry the writer put in `history/`, `card` the card as written.
    /// The book is `called` as before: the card kept may name a file as a program held it.
    pub fn card(id: i64, card: &Card, kept: String, called: Called) -> Way {
        Way::Card { id, book: card.id.clone(), title: card.title.clone(), kept, seen: seen(card), folder: None, files: called.files }
    }

    /// A card changed whose writing gave the book's folder and files other names: called `before`, then
    /// `after`. Taking it back gives them those of `before` again.
    pub fn card_moved(id: i64, card: &Card, kept: String, before: Called, after: &Called) -> Way {
        let folder = (names::key(&before.folder) != names::key(&after.folder)).then_some(before.folder);
        Way::Card { id, book: card.id.clone(), title: card.title.clone(), kept, seen: seen(card), folder, files: before.files }
    }

    /// A mark of reading changed, from the card `before` to the card `after`.
    pub fn reading(id: i64, before: &Card, after: &Card) -> Way {
        let when = |field: &str| before.changed.get(field).cloned();
        let marks = Marks { aside: before.aside.clone(), aside_changed: when("aside"), finished: before.finished.clone(), finished_changed: when("finished"), ..Default::default() };
        Way::Reading {
            id,
            book: after.id.clone(),
            title: after.title.clone(),
            back: before.reading.clone(),
            back_changed: when("reading"),
            seen: seen(after),
            rated: None,
            marks: Some(Box::new(marks)),
            person: None,
            left: None,
        }
    }

    /// A mark this person set (the cards it was made from were theirs, which bear no title).
    pub fn said_by(mut self, whose: &str, book: &str) -> Way {
        if let Way::Reading { person, title, .. } = &mut self {
            (*person, *title) = (Some(whose.into()), book.into());
        }
        self
    }

    /// The mark is this one now: what a turn killed halfway is told by.
    pub(super) fn leaving(mut self, now: &Card) -> Way {
        if let Way::Reading { left, .. } = &mut self {
            *left = Some(Box::new(people::Mark::of(now)));
        }
        self
    }

    /// The gesture took days off the card, which this entry of `history/` holds.
    pub fn kept_days(&mut self, entry: Option<String>) {
        if let Way::Reading { marks: Some(marks), .. } = self {
            marks.keeps |= entry.is_some();
            marks.kept = entry;
        }
    }

    /// The gesture took the book off the shelf "To read", where it had this place.
    pub fn left_to_read(&mut self, place: Option<usize>) {
        if let Way::Reading { marks: Some(marks), .. } = self {
            marks.to_read = place;
        }
    }

    /// A rating brought in, with a mark of reading or without, from the card `before`, which the
    /// entry `kept` of `history/` holds, to the card `after`.
    pub fn rated(id: i64, before: &Card, after: &Card, kept: String) -> Way {
        let mut way = Way::reading(id, before, after);
        if let Way::Reading { rated, .. } = &mut way {
            let sources = Some(before.sources.get("rating").cloned().unwrap_or_default());
            *rated = Some(Rated { back: before.rating, back_changed: before.changed.get("rating").cloned(), kept, sources });
        }
        way
    }

    /// Values given to these fields of one's own, from the card `before`, which the entry `kept` of
    /// `history/` holds, to the card `after`.
    pub fn values<'a>(id: i64, before: &Card, after: &Card, kept: String, of: impl Iterator<Item = &'a str>) -> Way {
        Way::Values { id, book: after.id.clone(), title: after.title.clone(), back: of.map(|field| OwnValue::on(before, field)).collect(), seen: seen(after), kept }
    }

    /// Two versions of `file` put together in the book of this card: the entry of `history/` that
    /// holds the one that was there, and the bytes now.
    pub(super) fn together(id: i64, card: &Card, file: &str, kept: String, now: &[u8]) -> Way {
        Way::Together { id, book: card.id.clone(), title: card.title.clone(), file: file.into(), kept, seen: letters_of(now) }
    }

    /// A cover of the reserve of this card's book gone to a bin (`entry`: see `Way::Spare`).
    pub(super) fn spare(id: i64, card: &Card, name: &str, entry: Option<String>, picture: Option<&[u8]>) -> Way {
        Way::Spare { id, book: card.id.clone(), title: card.title.clone(), name: name.into(), entry, seen: picture.map(letters_of) }
    }

    /// The book it touches (its card's id), or those of a shelf.
    fn of(&self) -> &[String] {
        match self {
            Way::Shelf { books, .. } => books,
            Way::Field { .. } => &[],
            Way::Card { book, .. }
            | Way::Reading { book, .. }
            | Way::Bin { book, .. }
            | Way::Files { book, .. }
            | Way::Folder { book, .. }
            | Way::Spare { book, .. }
            | Way::Values { book, .. }
            | Way::Together { book, .. }
            | Way::Notes { book, .. } => std::slice::from_ref(book),
        }
    }

    /// How many books a gesture touched: one marked and put on a shelf is one.
    pub fn books_of(ways: &[Way]) -> usize {
        ways.iter().flat_map(Way::of).collect::<HashSet<_>>().len()
    }

    /// How many books it touches.
    pub fn books(&self) -> usize {
        match self {
            Way::Shelf { books, .. } => books.len(),
            Way::Field { .. } => 0,
            _ => 1,
        }
    }
}

/// What a card is, in a few letters: the same card gives the same letters on every run and
/// every version (FNV-1a over its bytes as Armarius writes them). The names of its files are left
/// out: a program that holds one open keeps it from the name it should have, or lets it have it later.
pub fn seen(card: &Card) -> String {
    let mut card = card.clone();
    card.files.iter_mut().for_each(|file| file.name.clear());
    letters_of(&card::json_bytes(&card).unwrap_or_default())
}

/// Whether the card is the one `seen` said, or said before 1.0, when the files' names were in it.
fn is_as(card: &Card, seen_then: &str) -> bool {
    seen(card) == seen_then || letters_of(&card::json_bytes(card).unwrap_or_default()) == seen_then
}

fn letters_of(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// What a gesture was, for what the window says of it.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Edit,
    /// The same change written into several books chosen (`edit::edit_each`).
    EditMany,
    /// A tag renamed, or made one with another, on every book that had it (`edit::rename_tag`);
    /// the gesture's name is the tag's new one.
    TagRenamed,
    Cover,
    /// A cover deleted: the book's own, or one of its reserve (`edit::delete_cover_noted`).
    CoverDeleted,
    Read,
    Unread,
    /// A book set aside, and one taken up again (`marks.rs`).
    Aside,
    NotAside,
    /// The days a book was finished, written by hand.
    Finished,
    /// The stars alone.
    Rated,
    Remove,
    ShelfOn,
    ShelfOff,
    /// Not taken back: books sent to an e-reader.
    Sent,
    /// Not taken back: a book converted into another format.
    Converted,
    /// Not taken back: the library's bin emptied.
    BinEmptied,
    /// Two books made one (`merge.rs`).
    Merge,
    /// A file attached to a book as a format, or in place of one.
    Attach,
    /// Every folder of the library renamed `Author/Title` (`names::rename_all`).
    Rename,
    /// What was read, brought from the file of another service (`readings/`).
    Readings,
    /// calibre's columns made fields of one's own, with their values (`columns.rs`).
    ColumnsBrought,
    /// A field of one's own removed.
    FieldRemoved,
    /// Two versions of a book, or of several, that two computers changed at once, put together
    /// without asking (`together.rs`).
    Merged,
}

impl Kind {
    /// Whether a gesture of this kind can be taken back at all.
    fn kept(self) -> bool {
        matches!(self, Kind::Sent | Kind::Converted | Kind::BinEmptied)
    }
}

/// A gesture, as the window says it: what it was, on how many books, and the book's title (or
/// the shelf's, the reader's name) when it was about one.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct What {
    pub kind: Kind,
    pub count: usize,
    pub name: String,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
enum State {
    /// As the gesture left it: Ctrl+Z takes it back.
    Done,
    /// Taken back: Ctrl+Shift+Z does it again.
    Undone,
    /// Changed since (or gone), or taken back before a new gesture was made: left alone, for good.
    Left,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Step {
    way: Way,
    state: State,
}

/// A gesture in the journal.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Entry {
    /// The library it was made in: a gesture of another library is never taken back here.
    library: String,
    /// When it was made.
    at: String,
    what: What,
    steps: Vec<Step>,
    /// A gesture that cannot be taken back, which Ctrl+Z already said and passed.
    #[serde(default)]
    passed: bool,
    /// Its turn among those taken back: the highest is the last one. 0 when it was not, or was by
    /// a version that did not note it.
    #[serde(default)]
    back_as: u64,
    /// Begun and not ended: a program killed while it took the gesture back (true), or did it again.
    /// In the file's name alone, which changes at once and leaves what is in the file as it was.
    /// What was turned of it is not known: either key finds it, and ends it first (`turn`).
    #[serde(skip)]
    begun: Option<bool>,
    /// A gesture was made since it was begun: what was taken back of it is not done again.
    #[serde(default)]
    given_up: bool,
}

impl Entry {
    fn done(&self) -> bool {
        self.steps.iter().any(|s| s.state == State::Done) || (self.what.kind.kept() && !self.passed)
    }

    fn undone(&self) -> bool {
        self.steps.iter().any(|s| s.state == State::Undone)
    }

    fn file_name(&self, number: u64) -> String {
        let begun = self.begun.map_or("", |back| if back { "-back" } else { "-again" });
        let done = self.done() || (self.begun == Some(false) && self.undone());
        let undone = self.undone() || (self.begun == Some(true) && self.done() && !self.given_up);
        format!("{number:010}{}{}{begun}.json", if done { "-d" } else { "" }, if undone { "-u" } else { "" })
    }
}

/// A gesture's file, as its name says it.
struct Named {
    number: u64,
    done: bool,
    undone: bool,
    path: PathBuf,
}

fn journal(data: &Path) -> PathBuf {
    data.join(DIR)
}

/// The gestures of the journal, oldest first, by their files' names alone.
fn named(data: &Path) -> Vec<Named> {
    let mut out: Vec<Named> = fs::read_dir(journal(data))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|found| {
            let name = found.file_name().to_string_lossy().into_owned();
            let stem = name.strip_suffix(".json")?;
            let mut parts = stem.split('-');
            let number = parts.next()?.parse().ok()?;
            let flags: Vec<&str> = parts.collect();
            Some(Named { number, done: flags.contains(&"d"), undone: flags.contains(&"u"), path: found.path() })
        })
        .collect();
    out.sort_by_key(|n| n.number);
    out
}

/// A gesture's file, read. One that cannot be read (cut while it was written) is taken away:
/// the gesture loses its Ctrl+Z, and Ctrl+Z goes on to the one before.
fn read_entry(path: &Path) -> Option<Entry> {
    let entry: Option<Entry> = fs::read(path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok());
    let Some(mut entry) = entry else {
        let _ = fs::remove_file(path);
        return None;
    };
    let name = path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    entry.begun = name.split('-').find_map(|flag| match flag {
        "back" => Some(true),
        "again" => Some(false),
        _ => None,
    });
    Some(entry)
}

/// Writes the entry under the name its state calls for, and takes away the file it had.
///
/// Written as it is, not made sure on the disk first (`durable`): the journal is this computer's
/// convenience, and a gesture whose file a cut leaves half written loses its Ctrl+Z, never a
/// book. A book changed keeps its budget so (see `measure`'s "book-changed").
fn write_entry(data: &Path, number: u64, entry: &Entry, was: Option<&Path>) -> AppResult<()> {
    let path = journal(data).join(entry.file_name(number));
    fs::write(&path, card::json_bytes(entry)?)?;
    if let Some(was) = was.filter(|was| *was != path) {
        let _ = fs::remove_file(was);
    }
    Ok(())
}

/// What the steps of the gesture being turned are about to make of their books, written down one by
/// one before each card is (`N.doing`, beside the journal). A mark of reading, a value of one's own
/// field, which of two versions put together is there, are kept nowhere once their card is written, and the journal is noted at the gesture's end,
/// which may be a thousand books: the program killed before it, this says which were turned, and how
/// they are turned the other way (`marked_already`).
///
/// One line a step, added to the file: what a cut leaves half written is a line not read. Not made
/// sure on the disk, as the journal is not (`write_entry`).
struct Doing {
    path: PathBuf,
    back: bool,
    /// What was written there by the turn that was killed, by the step's place.
    known: HashMap<usize, Way>,
}

/// A line of it.
#[derive(Serialize, Deserialize)]
struct Planned {
    step: usize,
    back: bool,
    way: Way,
}

impl Doing {
    fn path(data: &Path, number: u64) -> PathBuf {
        journal(data).join(format!("{number:010}{DOING}"))
    }

    /// For a turn that begins (`cut`: that ends what a turn killed in this direction began).
    fn begin(data: &Path, number: u64, back: bool, cut: bool) -> Doing {
        let path = Doing::path(data, number);
        let mut known = HashMap::new();
        if cut {
            let lines = fs::read(&path).unwrap_or_default();
            let lines = lines.split(|byte| *byte == b'\n').filter_map(|line| serde_json::from_slice::<Planned>(line).ok());
            // (the last of a step is the one its card was written from)
            known.extend(lines.filter(|line| line.back == back).map(|line| (line.step, line.way)));
        } else {
            let _ = fs::remove_file(&path);
        }
        Doing { path, back, known }
    }

    /// The step is about to be turned; `way` is how it is turned the other way. (Not written: after a
    /// kill just then the step is not known for turned, and says "changed since".)
    fn note(&self, step: usize, way: &Way) {
        use std::io::Write;
        let Ok(mut line) = serde_json::to_vec(&Planned { step, back: self.back, way: way.clone() }) else { return };
        // (first, for a line a kill cut short before it)
        line.insert(0, b'\n');
        line.push(b'\n');
        let _ = fs::OpenOptions::new().create(true).append(true).open(&self.path).and_then(|mut file| file.write_all(&line));
        super::cut_point();
    }

    /// Those of gestures no longer in the journal.
    fn tidy(data: &Path, all: &[Named]) {
        for found in fs::read_dir(journal(data)).into_iter().flatten().flatten() {
            let name = found.file_name().to_string_lossy().into_owned();
            if name.strip_suffix(DOING).is_some_and(|number| !all.iter().any(|n| number.parse() == Ok(n.number))) {
                let _ = fs::remove_file(found.path());
            }
        }
    }
}

/// What the name of such a file ends with.
const DOING: &str = ".doing";

pub(super) fn library_key(library: &Path) -> String {
    library.to_string_lossy().into_owned()
}

/// Notes a gesture made in the library at `library`: what it was, and how each book it touched
/// is taken back. Nothing is noted for a gesture that changed nothing (no way, and one that can
/// be taken back). What was taken back is not done again on top of a new gesture: the gestures
/// taken back wholly go, and of one taken back in part (stopped halfway) only the rest stays, for
/// Ctrl+Z. The oldest beyond `KEPT` go too. The gesture's number, or None.
pub fn record(data: &Path, library: &Path, what: What, ways: Vec<Way>, now: i64) -> AppResult<Option<u64>> {
    if ways.is_empty() && !what.kind.kept() {
        return Ok(None);
    }
    let _turn = JOURNAL.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    fs::create_dir_all(journal(data))?;
    let mut all = named(data);
    let number = all.last().map_or(1, |n| n.number + 1);
    all.retain_mut(|n| {
        if !n.undone {
            return true;
        }
        let mut entry = if n.done { read_entry(&n.path) } else { None };
        if let Some(entry) = &mut entry {
            give_up(entry);
        }
        // (nothing left to turn: a merge killed at the first step of its doing again is such a one)
        let Some(entry) = entry.filter(Entry::done) else {
            let _ = fs::remove_file(&n.path);
            return false;
        };
        // (not written: the new gesture is noted all the same)
        if write_entry(data, n.number, &entry, Some(&n.path)).is_ok() {
            n.path = journal(data).join(entry.file_name(n.number));
        }
        true
    });
    Doing::tidy(data, &all);
    let entry = Entry {
        library: library_key(library),
        at: card::iso(now),
        what,
        steps: ways.into_iter().map(|way| Step { way, state: State::Done }).collect(),
        passed: false,
        back_as: 0,
        begun: None,
        given_up: false,
    };
    write_entry(data, number, &entry, None)?;
    for old in all.iter().take((all.len() + 1).saturating_sub(KEPT)) {
        let _ = fs::remove_file(&old.path);
    }
    Ok(Some(number))
}

/// What was taken back of the gesture is not to be done again: a new one was made since.
fn give_up(entry: &mut Entry) {
    for step in entry.steps.iter_mut().filter(|s| s.state == State::Undone) {
        step.state = State::Left;
    }
    entry.given_up = true;
}

/// The newest gesture Ctrl+Z would take back, as the window offers it.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Last {
    pub number: u64,
    pub what: What,
}

/// The gesture that comes next: the newest still done, to take one back; the last one taken back,
/// to do one again. Not the newest of those: several gestures on one book are each a change of the
/// card the one before left, and taken back one by one, the oldest is the first done again. Nor the
/// oldest: "Undo" on an earlier message takes a gesture back before those made since.
/// (Taken back in another library, a gesture waits for that library. One being taken back when the
/// program was killed, before its turn was noted, is the last one.)
fn next(all: Vec<Named>, library: &Path, back: bool) -> Option<Named> {
    if back {
        return all.into_iter().rev().find(|n| n.done);
    }
    let library = library_key(library);
    let undone = all.into_iter().filter(|n| n.undone).filter_map(|n| Some((read_entry(&n.path)?, n)));
    undone.filter(|(entry, _)| entry.library == library).max_by_key(|(entry, n)| (!entry.undone(), entry.back_as, n.number)).map(|(_, n)| n)
}

/// The gesture Ctrl+Z would take back now (`back`), or Ctrl+Shift+Z do again; None when there is
/// none in this library.
pub fn last(data: &Path, library: &Path, back: bool) -> AppResult<Option<Last>> {
    let Some(found) = next(named(data), library, back) else { return Ok(None) };
    let Some(entry) = read_entry(&found.path) else { return Ok(None) };
    Ok((entry.library == library_key(library)).then_some(Last { number: found.number, what: entry.what }))
}

/// A book left alone when its gesture was taken back, and why.
#[derive(Serialize, Debug)]
pub struct LeftAlone {
    pub title: String,
    #[serde(serialize_with = "crate::error::as_said")]
    pub error: AppError,
}

/// What taking a gesture back, or doing it again, did.
#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Turned {
    /// The gesture: None when there was none to take back (or to do again).
    pub number: Option<u64>,
    pub what: Option<What>,
    /// Books taken back (or done again).
    pub count: usize,
    /// The books as they are now, for the window (a book out of the bin has a new number).
    pub changed: Vec<Book>,
    /// Books that left the library (a removal done again).
    pub gone: Vec<i64>,
    /// A shelf changed: the window asks for the shelves again.
    pub shelves: bool,
    /// The library's fields changed: the window asks for them again.
    pub fields: bool,
    /// The books left alone, changed since the gesture (or gone).
    pub left: Vec<LeftAlone>,
    /// A gesture that cannot be taken back: said, and passed.
    pub kept: bool,
    /// Stopped before the last book: Ctrl+Z again takes back the rest.
    pub stopped: bool,
}

impl Turned {
    /// Notes what a step changed, for the window.
    fn tell(&mut self, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::Changed(book) => self.changed.push(*book),
                Effect::Gone(id) => self.gone.push(id),
                Effect::Shelf => self.shelves = true,
                Effect::Field => self.fields = true,
            }
        }
    }
}

/// How a gesture is turned.
#[derive(Clone, Copy)]
struct Turning<'a> {
    /// It is the next one: none made since is in its way.
    in_turn: bool,
    /// In its turn, and begun already by a program killed before the journal said what it had done:
    /// the book may be as any of its steps leaves it.
    cut: bool,
    /// Where the step turned, at this place, says what it is about to do.
    doing: Option<(&'a Doing, usize)>,
}

impl Turning<'_> {
    fn note(&self, way: &Way) {
        if let Some((doing, step)) = self.doing {
            doing.note(step, way);
        }
    }

    /// What the turn that was killed was about to make of this step.
    fn planned(&self) -> Option<&Way> {
        self.doing.filter(|_| self.cut).and_then(|(doing, step)| doing.known.get(&step))
    }
}

/// What a step done or taken back changed.
enum Effect {
    Changed(Box<Book>),
    Gone(i64),
    Shelf,
    Field,
}

/// What turning a step gives: the way to turn it the other way next time, what changed, and (for a
/// shelf) the books left alone.
type StepTurned = (Way, Vec<Effect>, Vec<LeftAlone>);

/// What the system's recycle bin is asked to do: put back the folder that was at a path, or take
/// a folder away (the real bin, or a test's).
pub struct Bins<'a> {
    pub take: &'a dyn Fn(&Path) -> Result<(), String>,
    pub restore: &'a dyn Fn(&Path) -> Result<(), String>,
}

/// The real ones.
pub const SYSTEM: Bins<'static> = Bins { take: &bin::system, restore: &from_system_bin };

/// Takes back the gesture `number` (the newest one still done when None), `back`; or does again
/// the gesture `number` (the last one taken back when None: see `next`). `cancel` stops it between two
/// books; `progress` is told after each (books done, books in all).
///
/// A gesture asked for by its number (the button of its message) may not be the next one. A book it
/// cannot turn then keeps its turn: another gesture on that book, which comes first, may be all that
/// is in the way. Given up only when refused in its turn, it does not hold back the others.
#[allow(clippy::too_many_arguments)]
pub fn turn(library: &Path, data: &Path, number: Option<u64>, back: bool, now: i64, cancel: &AtomicBool, progress: &dyn Fn(usize, usize), bins: &Bins) -> AppResult<Turned> {
    let (number, newest, in_turn, path, mut entry) = {
        let _turn = JOURNAL.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let all = named(data);
        let newest = all.last().map_or(0, |n| n.number);
        let found = match number {
            Some(number) => all.into_iter().find(|n| n.number == number && if back { n.done } else { n.undone }),
            None => next(all, library, back),
        };
        let Some(found) = found else { return Ok(Turned::default()) };
        let Some(entry) = read_entry(&found.path) else { return Ok(Turned::default()) };
        let in_turn = number.is_none() || next(named(data), library, back).is_some_and(|n| n.number == found.number);
        (found.number, newest, in_turn, found.path, entry)
    };
    let mut turned = Turned { number: Some(number), what: Some(entry.what.clone()), ..Default::default() };
    if entry.library != library_key(library) {
        return Ok(Turned::default());
    }
    if entry.what.kind.kept() {
        if back {
            entry.passed = true;
            turned.kept = true;
            let _turn = JOURNAL.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            write_entry(data, number, &entry, Some(&path))?;
        }
        return Ok(turned);
    }
    let merge = entry.what.kind == Kind::Merge;
    // (few steps, each resting on what the one before left: a file known by its name alone may have
    // had it given to another since)
    let noted_each = merge || entry.what.kind == Kind::Attach;
    if merge && in_turn && entry.begun == Some(!back) {
        match settled(library, data, &mut entry, !back, now, bins) {
            Ok(()) => {
                keep_so_far(data, number, &entry);
                entry.begun = None;
            }
            // (nothing else to turn: said, and the next key goes to another gesture)
            Err(left) if to_turn_in_order(&entry.steps, back).is_empty() => {
                turned.left.push(left);
                entry.begun = None;
            }
            Err(_) => {}
        }
    } else if in_turn && entry.begun == Some(!back) {
        let doing = Doing::begin(data, number, !back, true);
        turned.stopped = ended(library, data, &mut entry, !back, now, cancel, bins, &doing, &mut turned.left);
        if !back {
            entry.back_as = next_back(data);
        }
        keep_so_far(data, number, &entry);
        if !turned.stopped {
            entry.begun = None;
        }
    }
    let begun = entry.begun;
    // (what a kill left and this does not end is still to be known: nothing is noted over it)
    let doing = (begun.is_none() || (in_turn && begun == Some(back))).then(|| Doing::begin(data, number, back, begun.is_some()));
    let turning = Turning { in_turn, cut: in_turn && begun == Some(back), doing: doing.as_ref().map(|doing| (doing, 0)) };
    {
        // (its name not changed: turned all the same, a kill then is not known for one)
        let _turn = JOURNAL.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        entry.begun = Some(back);
        entry.given_up = false;
        if back && noted_each {
            entry.back_as = next_back(data);
        }
        // (its name may be another by now)
        if let Some(path) = named(data).into_iter().find(|n| n.number == number).map(|n| n.path) {
            let _ = fs::rename(&path, journal(data).join(entry.file_name(number)));
        }
    }
    if merge && !back {
        with_their_notes(library, data, &mut entry.steps);
    }
    let total: usize = (0..entry.steps.len()).filter(|at| to_turn(&entry.steps, *at, back)).map(|at| entry.steps[at].way.books()).sum();
    let mut done = 0;
    // taken back newest first, done again in the order it was done
    for at in to_turn_in_order(&entry.steps, back) {
        if cancel.load(Ordering::SeqCst) {
            turned.stopped = true;
            break;
        }
        let way = entry.steps[at].way.clone();
        done += way.books();
        match turn_step(library, data, &entry.steps, at, merge, back, turning, now, bins) {
            Ok((next, effects, left)) => {
                entry.steps[at] = Step { way: next, state: if back { State::Undone } else { State::Done } };
                turned.count += way.books().saturating_sub(left.len());
                turned.left.extend(left);
                turned.tell(effects);
            }
            // (a merge done again whose notes cannot be brought just now stops there: the other
            // book stays, with its notes, and the rest can be done again)
            Err(error) if !back && matches!(way, Way::Notes { .. } | Way::Bin { .. }) && NOTES_WAIT.contains(&error.code) => {
                turned.left.push(LeftAlone { title: title_of(&way), error });
                turned.stopped = true;
                break;
            }
            Err(error) => {
                if in_turn {
                    entry.steps[at].state = State::Left;
                }
                turned.left.push(LeftAlone { title: title_of(&way), error });
                // (the file that was to replace another did not come: that one comes back, or the book
                // would have neither)
                if entry.what.kind == Kind::Attach && !back && matches!(way, Way::Files { on: true, .. }) {
                    let state = entry.steps[at].state;
                    for step in entry.steps[..at].iter_mut().filter(|step| step.state == State::Done && matches!(step.way, Way::Files { on: false, .. })) {
                        if let Ok((next, effects, _)) = turn_way(library, data, &step.way, true, Turning { in_turn: true, cut: false, doing: None }, now, bins) {
                            *step = Step { way: next, state };
                            turned.count = turned.count.saturating_sub(1);
                            turned.tell(effects);
                        }
                    }
                }
            }
        }
        if noted_each {
            keep_so_far(data, number, &entry);
        }
        progress(done, total);
    }
    // (out of its turn it left alone what it could not turn, and stopped it did not come to all of it:
    // what a kill left is still to be known; so is the step of a merge that could not be settled)
    let known = in_turn && !(begun.is_some() && turned.stopped) && !(merge && begun == Some(!back));
    entry.begun = if known { None } else { begun };
    let _turn = JOURNAL.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    // A gesture noted meanwhile may have dropped this one (too old, or wholly taken back), or given
    // its file another name. What is taken back is not done again on top of it (see `record`).
    let all = named(data);
    if all.last().is_some_and(|n| n.number > newest) {
        give_up(&mut entry);
    }
    let path = all.iter().find(|n| n.number == number).map(|n| n.path.clone());
    // One wholly taken back, dropped while it was being done again, is noted again under its number:
    // its Ctrl+Z is the only one those books have. (Not one too old: fifty were noted since.)
    let again = path.is_none() && entry.done() && all.iter().filter(|n| n.number > number).count() < KEPT;
    if path.is_some() || again {
        if back {
            entry.back_as = next_back(data);
        }
        write_entry(data, number, &entry, path.as_deref())?;
        if entry.begun.is_none() {
            let _ = fs::remove_file(Doing::path(data, number));
        }
    }
    if again && all.len() >= KEPT {
        let _ = fs::remove_file(&all[0].path);
    }
    Ok(turned)
}

/// The turn of the next gesture taken back (`Entry::back_as`).
fn next_back(data: &Path) -> u64 {
    let taken = named(data).into_iter().filter(|n| n.undone).filter_map(|n| read_entry(&n.path));
    1 + taken.map(|e| e.back_as).max().unwrap_or(0)
}

pub fn title_of(way: &Way) -> String {
    match way {
        Way::Card { title, .. }
        | Way::Reading { title, .. }
        | Way::Bin { title, .. }
        | Way::Files { title, .. }
        | Way::Folder { title, .. }
        | Way::Notes { title, .. }
        | Way::Spare { title, .. }
        | Way::Together { title, .. }
        | Way::Values { title, .. } => title.clone(),
        Way::Shelf { name, .. } | Way::Field { name, .. } => name.clone(),
    }
}

/// Why the notes of a book cannot be brought now, and may be another time.
const NOTES_WAIT: [&str; 4] = ["badNotes", "notesChanged", "newerLibrary", "io"];

/// Whether this step is to be turned: one done, to take it back; one taken back, to do it again.
/// The notes of a book a merge sends away again are brought again whatever became of their step:
/// it may not have been taken back (it failed, or the taking back was stopped before it) while the
/// book is there, and was given notes since.
fn to_turn(steps: &[Step], at: usize, back: bool) -> bool {
    let state = |step: &Step| step.state == if back { State::Done } else { State::Undone };
    state(&steps[at])
        || match &steps[at].way {
            Way::Notes { other, .. } if !back => steps.iter().any(|step| state(step) && matches!(&step.way, Way::Bin { book, .. } if book == other)),
            _ => false,
        }
}

/// Gives each book a merge is to send away again the step that brings its notes, when it has none:
/// a version that knew nothing of notes noted the merge. The book kept is the one its other steps
/// are on; when nothing says which it is, there is no step (see `notes_are_kept`).
fn with_their_notes(library: &Path, data: &Path, steps: &mut Vec<Step>) {
    let gone: Vec<String> = steps.iter().filter_map(|step| if let Way::Bin { book, .. } = &step.way { Some(book.clone()) } else { None }).collect();
    let kept = steps.iter().find_map(|step| match &step.way {
        Way::Files { id, book, title, .. } | Way::Card { id, book, title, .. } if !gone.contains(book) => Some((*id, book.clone(), title.clone())),
        _ => None,
    });
    let Some((id, book, title)) = kept else { return };
    let card = |uuid: &str| Card::read(&library.join(index::by_card_id(data, uuid).ok()??.folder)).ok();
    let Some(mine) = card(&book) else { return };
    let several = gone.len() > 1;
    for other in gone {
        if steps.iter().any(|step| matches!(&step.way, Way::Notes { other: of, .. } if *of == other)) {
            continue;
        }
        let Some(theirs) = card(&other) else { continue };
        let Some(at) = steps.iter().position(|step| step.state == State::Undone && matches!(&step.way, Way::Bin { book, .. } if *book == other)) else { continue };
        // (of several books, one may have brought its file of a format before another: no place is
        // taken for exact)
        let another_file = if several { theirs.files.iter().map(|file| file.format.clone()).collect() } else { super::merge::another_file(&mine, &theirs) };
        let way = Way::Notes { id, book: book.clone(), title: title.clone(), other, another_file, brought: notes::Brought::new() };
        steps.insert(at, Step { way, state: State::Undone });
    }
}

/// The book kept by the merge that sends the book `other` away, as the step of its notes says it.
fn kept_from<'a>(steps: &'a [Step], other: &str) -> Option<&'a str> {
    steps.iter().find_map(|step| match &step.way {
        Way::Notes { book, other: of, .. } if of == other => Some(book.as_str()),
        _ => None,
    })
}

/// The card of the book `uuid` of the library, and its folder.
fn card_of(library: &Path, data: &Path, uuid: &str) -> Option<(Card, PathBuf)> {
    let dir = library.join(index::by_card_id(data, uuid).ok()??.folder);
    let card = Card::read(&dir).ok().filter(|card| card.id == uuid)?;
    Some((card, dir))
}

/// Whether the book has a file of this format, on its card and in its folder.
fn has_format((card, dir): &(Card, PathBuf), format: &str) -> bool {
    card.files.iter().any(|f| f.format.eq_ignore_ascii_case(format) && card::own_file(dir, &f.name).is_some())
}

/// Whether the book has this very file, on its card and in its folder.
fn has_file((card, dir): &(Card, PathBuf), file: &BookFile) -> bool {
    card.files.iter().any(|f| same_file(f, file) && card::own_file(dir, &f.name).is_some())
}

/// The name of this file in the book's folder when the card names no such file: a program killed
/// between the card and the folder left it so. Known by its content, for another file may have its
/// name; when the card did not give the content, by its name and its size.
fn unnamed(dir: &Path, card: &Card, file: &BookFile) -> Option<String> {
    let names = fs::read_dir(dir).ok()?.flatten().map(|e| e.file_name().to_string_lossy().into_owned());
    names.filter(|name| !card.files.iter().any(|f| card::one_file(dir, &f.name, name))).find(|name| {
        let Some(path) = card::own_file(dir, name).filter(|path| fs::metadata(path).is_ok_and(|m| m.len() == file.size)) else { return false };
        match &file.sha256 {
            Some(sha256) => hash_file(&path).is_ok_and(|(hash, _)| hash == *sha256),
            None => *name == file.name,
        }
    })
}

/// The last look before a merge done again sends the book `other` away: every note it shows is in
/// the book kept. Both are held until what is answered is dropped: no note is written in between.
fn notes_are_kept(library: &Path, data: &Path, steps: &[Step], other: &str) -> AppResult<super::lock::Held> {
    let kept = kept_from(steps, other);
    let held = super::lock::hold(kept.into_iter().chain([other]).map(super::lock::book));
    let dir = |uuid: &str| Ok::<_, AppError>(library.join(index::by_card_id(data, uuid)?.ok_or_else(|| AppError::new("bookNotInLibrary", uuid))?.folder));
    let (from, dir) = (dir(other)?, kept.map(dir).transpose()?);
    if notes::all_in(dir.as_deref(), &from)? {
        Ok(held)
    } else if dir.is_some() {
        Err(AppError::new("notesChanged", from.display()))
    } else {
        Err(AppError::new("changedSince", from.display()))
    }
}

/// Whether the book kept by a merge has all the formats brought from the other book, before that one
/// goes to the bin again: they would be in the bin alone. `before`: the steps of the merge before
/// that book's own; those of the books merged earlier end at their own going.
///
/// The book is asked, not the state of the steps: one given up may have been done, or not. And it is
/// asked for every format of the book `other`: of several books, one that was not brought because
/// another book had given it has no step that says so.
fn formats_are_kept(library: &Path, data: &Path, before: &[Step], other: &str) -> bool {
    let all_there = kept_from(before, other).is_none_or(|kept| {
        let (Some(kept), Some((theirs, _))) = (card_of(library, data, kept), card_of(library, data, other)) else { return false };
        theirs.files.iter().all(|file| has_format(&kept, &file.format))
    });
    all_there
        && before.iter().rev().map(|step| &step.way).take_while(|way| !matches!(way, Way::Bin { .. })).all(|way| {
            let Way::Files { book, files, on: true, .. } = way else { return true };
            card_of(library, data, book).is_some_and(|book| files.iter().all(|file| has_file(&book, file)))
        })
}

/// Whether the book these files were brought from by a merge has those formats, in the library: they
/// leave the book kept only then. `from`: the steps of the merge from theirs on; the next book sent
/// away is the one they came from (when there is none, the merge stopped before, and it never left).
fn other_has_them(library: &Path, data: &Path, from: &[Step], files: &[BookFile]) -> bool {
    let Some(other) = from.iter().find_map(|step| if let Way::Bin { book, .. } = &step.way { Some(book) } else { None }) else { return true };
    card_of(library, data, other).is_some_and(|other| files.iter().all(|file| has_format(&other, &file.format)))
}

/// Whether the file that replaces another is there to take its place, before that one goes to the
/// bin again: in the book, or to come out of the library's bin by a step that is still to be done
/// (one given up brings nothing). `from`: the steps of the gesture from the one of the file replaced
/// on. (One that was not in the folder when it was taken off the card comes back to the card alone,
/// as it was.)
fn replacement_comes(library: &Path, data: &Path, from: &[Step]) -> bool {
    from.iter().all(|step| {
        let Way::Files { book, files, on: true, entries, .. } = &step.way else { return true };
        let Some(book) = card_of(library, data, book) else { return false };
        files.iter().enumerate().all(|(n, file)| {
            let comes = |entry: &String| entry.is_empty() || bin::holds(library, entry) || unnamed(&book.1, &book.0, file).is_some();
            has_file(&book, file) || (step.state == State::Undone && entries.get(n).is_some_and(comes))
        })
    })
}

/// What sending a book away, or bringing it back, did, when a turn that was killed did it: the book is
/// in the library, and no longer in its bin (`back`), or the other way round. None when it did not.
fn moved_already(library: &Path, data: &Path, way: &Way, back: bool) -> Option<StepTurned> {
    if let Way::Spare { .. } = way {
        return spare_moved(library, data, way, back);
    }
    let Way::Bin { id, book, title, folder, entry } = way else { return None };
    let there = index::by_card_id(data, book).ok()?.filter(|at| library.join(&at.folder).join(card::CARD_FILE).is_file());
    let way = |id: i64, folder: String, entry: Option<String>| Way::Bin { id, book: book.clone(), title: title.clone(), folder, entry };
    if back {
        let there = there.filter(|_| !entry.as_ref().is_some_and(|entry| bin::holds(library, entry)))?;
        let found = index::books(data, &[there.id]).ok()?.pop()?;
        return Some((way(there.id, there.folder, None), vec![Effect::Changed(Box::new(found))], vec![]));
    }
    // (its folder still there: it did not go, whatever keeps the index or its card from being read)
    if there.is_some() || library.join(folder).is_dir() {
        return None;
    }
    // (in neither: the system's bin took it)
    let next = match bin::holding_book(library, book) {
        Some((entry, from)) => way(*id, from, Some(entry)),
        None => way(*id, folder.clone(), None),
    };
    Some((next, vec![Effect::Gone(*id)], vec![]))
}

/// The same of a cover of the reserve: the picture is where it was, and no longer in its bin (`back`),
/// or the other way round.
fn spare_moved(library: &Path, data: &Path, way: &Way, back: bool) -> Option<StepTurned> {
    // (not said by an earlier version: another picture may have the name)
    let Way::Spare { id, book, title, name, entry, seen: Some(seen) } = way else { return None };
    let location = still_named(library, data, *id, book).ok()?;
    let at = library.join(&location.folder).join(name);
    let is_it = |path: &Path| fs::read(path).is_ok_and(|bytes| letters_of(&bytes) == *seen);
    let entry = if back {
        if !is_it(&at) || entry.as_ref().is_some_and(|entry| bin::holds(library, entry)) {
            return None;
        }
        None
    } else {
        if at.exists() {
            return None;
        }
        // (in the library's bin, or else the system's took it)
        bin::holding_file(library, &format!("{}/{name}", location.folder), is_it)
    };
    let next = Way::Spare { id: *id, book: book.clone(), title: title.clone(), name: name.clone(), entry, seen: Some(seen.clone()) };
    Some((next, vec![Effect::Changed(Box::new(index::refresh(library, data, *id, &location.folder).ok()?))], vec![]))
}

/// Whether a cover of the reserve is where the journal says before a turn `back` (or done again): its
/// place is free, or holds it (any picture, when an earlier version did not say which). Not one: no.
fn spare_is_as_noted(library: &Path, data: &Path, way: &Way, back: bool) -> bool {
    let Way::Spare { id, book, name, seen, .. } = way else { return false };
    let Ok(location) = still_named(library, data, *id, book) else { return false };
    let at = library.join(&location.folder).join(name);
    if back { !at.exists() } else { fs::read(at).is_ok_and(|bytes| seen.as_ref().is_none_or(|seen| letters_of(&bytes) == *seen)) }
}

/// What turning a mark of reading, a value of one's own field, or a version put back, did, when a turn that was killed did
/// it: the card is the one it was about to write (`planned`). What was left to do is done. None when
/// the card is not that one; what that turn kept of it in `history/`, for nothing, is taken away.
fn marked_already(library: &Path, data: &Path, way: &Way, planned: &Way, back: bool, turning: &Turning, now: i64) -> AppResult<Option<StepTurned>> {
    if let (Way::Together { book, file, kept, seen: seen_then, .. }, Way::Together { kept: kept_after, seen: seen_after, .. }) = (way, planned) {
        // (three versions put together: that turn wrote the file again, for a step it came to after this one)
        let over = |now: &String| {
            turning.doing.is_some_and(|(doing, step)| {
                let after = |other: usize| if back { other < step } else { other > step };
                doing.known.iter().any(|(other, way)| after(*other) && matches!(way, Way::Together { book: its, file: of, seen, .. } if (its, of, seen) == (book, file, now)))
            })
        };
        return version_already(library, data, (book, file), [kept, kept_after], [seen_then, seen_after], planned, over);
    }
    let person = if let Way::Reading { person, .. } = way { person.as_deref() } else { None };
    let of = |way: &Way| match way {
        Way::Reading { id, book, seen, rated, marks, .. } => {
            let kept: Vec<String> = rated.iter().map(|rated| rated.kept.clone()).chain(marks.iter().filter_map(|marks| marks.kept.clone())).collect();
            Some((*id, book.clone(), seen.clone(), kept))
        }
        Way::Values { id, book, seen, kept, .. } => Some((*id, book.clone(), seen.clone(), vec![kept.clone()])),
        _ => None,
    };
    let (Some((id, book, seen_then, kept)), Some((.., seen_after, kept_after))) = (of(way), of(planned)) else { return Ok(None) };
    let (location, open) = Open::book(library, data, id)?;
    if open.card.id != book {
        return Ok(None);
    }
    let open = Held::of(open, library, person)?;
    if !is_as(open.card(), &seen_after) || seen_after == seen_then {
        if is_as(open.card(), &seen_then) {
            kept_after.iter().filter(|entry| !kept.contains(entry)).for_each(|entry| open.forget(entry));
        }
        return Ok(None);
    }
    kept.iter().for_each(|entry| open.forget(entry));
    drop(open);
    let mut next = planned.clone();
    let mut effects = to_read_too(library, way, &mut next, back, now);
    effects.push(Effect::Changed(Box::new(index::refresh(library, data, id, &location.folder)?)));
    Ok(Some((next, effects, vec![])))
}

/// The same of a version of a file of the book put back (`version_back`): the file is what that turn
/// was about to write, or what it wrote `over` that. `kept`, `seen`: before that turn, and after it.
fn version_already(library: &Path, data: &Path, (book, file): (&str, &str), kept: [&String; 2], seen: [&String; 2], planned: &Way, over: impl Fn(&String) -> bool) -> AppResult<Option<StepTurned>> {
    let Some(at) = index::by_card_id(data, book)? else { return Ok(None) };
    let (location, open) = Open::book(library, data, at.id)?;
    let now = if file == notes::NOTES_FILE { fs::read(open.dir.join(file)).ok().map(|bytes| letters_of(&bytes)) } else { Some(letters_of(open.bytes())) };
    if !now.as_ref().is_some_and(|now| now == seen[1] || over(now)) || seen[0] == seen[1] {
        // (of the notes, the same version is never kept twice: that entry is the one to come)
        if now.as_ref() == Some(seen[0]) && file != notes::NOTES_FILE && kept[0] != kept[1] {
            forget_entry(&open.dir, kept[1]);
        }
        return Ok(None);
    }
    drop(open);
    Ok(Some((planned.clone(), vec![Effect::Changed(Box::new(index::refresh(library, data, at.id, &location.folder)?))], vec![])))
}

/// Whether this mark of reading, value or version is still as the gesture left it. Not one of them, or
/// not to be read: no.
fn is_as_left(library: &Path, data: &Path, way: &Way) -> bool {
    let as_left = || -> AppResult<bool> {
        Ok(match way {
            Way::Reading { id, book, person, seen: then, .. } => {
                let open = Held::of(Open::book(library, data, *id)?.1, library, person.as_deref())?;
                open.book().id == *book && is_as(open.card(), then)
            }
            Way::Values { id, book, seen: then, .. } => {
                let open = Open::book(library, data, *id)?.1;
                open.card.id == *book && is_as(&open.card, then)
            }
            Way::Together { book, file, seen: then, .. } => match index::by_card_id(data, book)? {
                Some(at) => letters_of(&fs::read(library.join(at.folder).join(file))?) == *then,
                None => false,
            },
            _ => false,
        })
    };
    as_left().unwrap_or(false)
}

/// Whether the library has this field now: one taken away is kept, and is not one of them.
fn is_field(library: &Path, id: &str) -> AppResult<bool> {
    Ok(fields::list(library)?.iter().any(|field| field.id == id))
}

/// The book back on the shelf "To read", or off it again, when the mark of reading `way` took it off.
fn to_read_too(library: &Path, way: &Way, next: &mut Way, back: bool, now: i64) -> Vec<Effect> {
    let Way::Reading { book, marks: Some(marks), person, .. } = way else { return vec![] };
    let Some(place) = marks.to_read else { return vec![] };
    // (the shelf gone since, or changed at that moment: the mark is taken back all the same)
    let again = if back { shelves::back_to_read(library, person.as_deref(), book, place, now).then_some(place) } else { shelves::leave_to_read(library, person.as_deref(), book, now) };
    next.left_to_read(Some(again.unwrap_or(place)));
    again.map(|_| Effect::Shelf).into_iter().collect()
}

/// The steps to turn, in their order: taken back newest first, done again in the order they were done.
fn to_turn_in_order(steps: &[Step], back: bool) -> Vec<usize> {
    let mut order: Vec<usize> = (0..steps.len()).filter(|at| to_turn(steps, *at, back)).collect();
    if back {
        order.reverse();
    }
    order
}

/// Turns the step `at` of these, if the others allow it: a merge sends no book away, nor takes a
/// format back, while the other book has not what goes.
#[allow(clippy::too_many_arguments)]
fn turn_step(library: &Path, data: &Path, steps: &[Step], at: usize, merge: bool, back: bool, turning: Turning, now: i64, bins: &Bins) -> AppResult<StepTurned> {
    let way = &steps[at].way;
    let turning = Turning { doing: turning.doing.map(|(doing, _)| (doing, at)), ..turning };
    if turning.cut
        && let Some(already) = moved_already(library, data, way, back)
    {
        return Ok(already);
    }
    if let Some(planned) = turning.planned()
        && let Some(already) = marked_already(library, data, way, planned, back, &turning, now)?
    {
        return Ok(already);
    }
    match way {
        // (a book a merge sends away is held, with the one kept, from that last look at its notes)
        Way::Bin { book, .. } if merge && !back => notes_are_kept(library, data, steps, book).and_then(|_held| {
            if !formats_are_kept(library, data, &steps[..at], book) {
                return Err(AppError::new("changedSince", title_of(way)));
            }
            turn_way(library, data, way, back, turning, now, bins)
        }),
        // (the formats a merge brought stay while the book they came from is not back)
        Way::Files { files, on: true, .. } if merge && back && !other_has_them(library, data, &steps[at..], files) => Err(AppError::new("changedSince", title_of(way))),
        // (a file replaced stays when the one that took its place cannot come back)
        Way::Files { on: false, .. } if !back && !replacement_comes(library, data, &steps[at..]) => Err(AppError::new("notInBin", title_of(way))),
        _ => turn_way(library, data, way, back, turning, now, bins),
    }
}

/// A merge killed while it was turned `back` (or done again), and now asked for the other way: the
/// one step the journal may not know of (see `keep_so_far`) is ended first, so that every step is
/// where the journal says. What could not be ended, and why.
fn settled(library: &Path, data: &Path, entry: &mut Entry, back: bool, now: i64, bins: &Bins) -> Result<(), LeftAlone> {
    if !back {
        with_their_notes(library, data, &mut entry.steps);
    }
    // (of the notes, turned again whatever became of them, nothing is unknown: `to_turn`)
    let waits = if back { State::Done } else { State::Undone };
    let Some(at) = to_turn_in_order(&entry.steps, back).into_iter().find(|at| entry.steps[*at].state == waits) else { return Ok(()) };
    match turn_step(library, data, &entry.steps, at, true, back, Turning { in_turn: true, cut: true, doing: None }, now, bins) {
        // (what it changed is not told: the step is turned the other way at once, and tells it)
        Ok((way, ..)) => {
            entry.steps[at] = Step { way, state: if back { State::Undone } else { State::Done } };
            Ok(())
        }
        Err(error) => Err(LeftAlone { title: title_of(&entry.steps[at].way), error }),
    }
}

/// A gesture other than a merge killed while it was turned `back` (or done again), and now asked for
/// the other way. The journal may not know of its steps, noted at its end (two at most are noted one
/// by one, those of a file attached): each it does not say turned is ended first,
/// whether the killed turn did it or not (but for a book's move, known for done or not), so that all
/// are where the journal says. One that cannot be
/// stays as noted, and is told in `left`. Whether it was stopped (`cancel`) before the last.
#[allow(clippy::too_many_arguments)]
fn ended(library: &Path, data: &Path, entry: &mut Entry, back: bool, now: i64, cancel: &AtomicBool, bins: &Bins, doing: &Doing, left: &mut Vec<LeftAlone>) -> bool {
    let mut not_come_to: HashSet<(String, String)> = HashSet::new();
    for at in to_turn_in_order(&entry.steps, back) {
        if cancel.load(Ordering::SeqCst) {
            return true;
        }
        // (a book, or a cover, the killed turn did not move is where the journal says: moved now, it
        // would only be moved back at once, and the system's bin may not give it back)
        if matches!(entry.steps[at].way, Way::Bin { .. }) && moved_already(library, data, &entry.steps[at].way, back).is_none() {
            continue;
        }
        // (of a cover, its place is looked at: neither there nor gone as the journal says, it is asked,
        // refused, and so said)
        if spare_is_as_noted(library, data, &entry.steps[at].way, back) {
            continue;
        }
        // (nor a field it did not take away, or bring back)
        if let Way::Field { field, on, .. } = &entry.steps[at].way
            && is_field(library, field).is_ok_and(|there| there != if back { !on } else { *on })
        {
            continue;
        }
        // (nor a mark, a value or a version the killed turn had not come to. Not written down, and no
        // longer as left: that turn did it, or something since; it is asked, refused, and so said)
        // (three versions of a card put together are two steps on one file: that turn had not come to the
        // second when it had not to the first, and the file is as the first left it)
        let on_file = if let Way::Together { book, file, .. } = &entry.steps[at].way { Some((book.clone(), file.clone())) } else { None };
        let after_another = on_file.as_ref().is_some_and(|on| not_come_to.contains(on));
        if !doing.known.contains_key(&at) && (after_another || is_as_left(library, data, &entry.steps[at].way)) {
            not_come_to.extend(on_file);
            continue;
        }
        match turn_step(library, data, &entry.steps, at, false, back, Turning { in_turn: true, cut: true, doing: Some((doing, at)) }, now, bins) {
            // (what it changed is not told: the step is turned the other way at once, and tells it)
            Ok((way, ..)) => entry.steps[at] = Step { way, state: if back { State::Undone } else { State::Done } },
            Err(error) => left.push(LeftAlone { title: title_of(&entry.steps[at].way), error }),
        }
    }
    false
}

/// Notes in the journal how far a gesture is turned, after each step of a merge or of a file attached
/// (the others are noted at their end, for they may be a thousand books): a program killed leaves one
/// at most that the journal does not know of. Each of its steps rests on what the one before left.
fn keep_so_far(data: &Path, number: u64, entry: &Entry) {
    super::cut_point();
    let _turn = JOURNAL.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(at) = named(data).into_iter().find(|n| n.number == number).map(|n| n.path) else { return };
    // (whole or not at all, and before its name: the name alone never says more than what is in it)
    if card::json_bytes(entry).is_ok_and(|bytes| crate::durable::write(&at, &bytes).is_ok()) {
        super::cut_point();
        let _ = fs::rename(&at, journal(data).join(entry.file_name(number)));
    }
    super::cut_point();
}

/// Takes one book back (`back`), or does it again. The way to turn it the other way next time,
/// what changed, and (for a shelf) the books left alone.
fn turn_way(library: &Path, data: &Path, way: &Way, back: bool, turning: Turning, now: i64, bins: &Bins) -> AppResult<StepTurned> {
    match way {
        Way::Card { id, book, title: _, kept, seen, folder, files } => {
            let (next, book) = swap_card(library, data, *id, book, kept, seen, (folder.as_deref(), files), turning, now)?;
            Ok((next, vec![Effect::Changed(Box::new(book))], vec![]))
        }
        Way::Reading { id, book, title: _, back: mark, back_changed, seen, rated, marks, person, left: as_left } => {
            if turning.cut
                && let Some((next, book)) = mark_turned(library, data, way)?
            {
                return Ok((next, vec![Effect::Changed(Box::new(book))], vec![]));
            }
            let (location, mut open) = mark_held(library, data, *id, book, person.as_deref(), seen)?;
            let mut next = mark_back(&mut open, *id, mark, back_changed, marks.as_deref(), rated.as_ref(), as_left.is_some(), turning, now)?;
            drop(open);
            super::cut_point();
            let mut effects = to_read_too(library, way, &mut next, back, now);
            super::cut_point();
            effects.push(Effect::Changed(Box::new(index::refresh(library, data, *id, &location.folder)?)));
            Ok((next, effects, vec![]))
        }
        Way::Bin { id, book, title, folder, entry } if back => {
            let changed = match entry {
                Some(entry) => bin::put_back(library, data, entry)?.changed,
                None => {
                    let _held = lock::hold([lock::book(book)]);
                    bin::not_there_again(library, data, book)?;
                    if let Some(author) = library.join(folder).parent() {
                        fs::create_dir_all(author)?;
                    }
                    (bins.restore)(&library.join(folder)).map_err(out_of_system_bin)?;
                    index::read_places(library, data, std::slice::from_ref(folder), &[])?
                }
            };
            let found = changed.books.into_iter().find(|b| b.uuid.as_deref() == Some(book.as_str())).ok_or_else(|| AppError::new("notInBin", title))?;
            let next = Way::Bin { id: found.id, book: book.clone(), title: title.clone(), folder: found.path.clone(), entry: None };
            let _ = id;
            Ok((next, vec![Effect::Changed(Box::new(found))], vec![]))
        }
        Way::Bin { id, book, .. } => {
            still_named(library, data, *id, book)?;
            let mut noted = Vec::new();
            edit::remove_noted(library, data, *id, bins.take, &mut noted)?;
            let next = noted.pop().ok_or_else(|| AppError::new("internal", "a removal not noted"))?;
            Ok((next, vec![Effect::Gone(*id)], vec![]))
        }
        Way::Shelf { shelf, name, books, on } => {
            // back: what was put on comes off (and the other way round), for the books still as left
            let target = if back { !on } else { *on };
            let there: HashSet<String> = shelves::hand_books(library, shelf)?.into_iter().collect();
            let ids = index::ids_by_uuid(data)?;
            let mut moved = Vec::new();
            let mut left = Vec::new();
            for uuid in books {
                match ids.get(uuid) {
                    Some(id) if there.contains(uuid) != target => moved.push(*id),
                    // (the turn that was killed did it)
                    Some(_) if turning.cut => {}
                    Some(_) => left.push(LeftAlone { title: name.clone(), error: AppError::new("changedSince", name) }),
                    None => left.push(LeftAlone { title: name.clone(), error: AppError::new("bookNotInLibrary", name) }),
                }
            }
            super::cut_point();
            if !moved.is_empty() {
                shelves::put(library, data, shelf, &moved, target, now)?;
            }
            super::cut_point();
            Ok((way.clone(), vec![Effect::Shelf], left))
        }
        Way::Values { id, book, title: _, back: were, seen, kept } => {
            let (location, mut open) = held(library, data, *id, book, seen)?;
            let next = values_back(&mut open, *id, were, kept, turning, now)?;
            drop(open);
            Ok((next, vec![Effect::Changed(Box::new(index::refresh(library, data, *id, &location.folder)?))], vec![]))
        }
        Way::Together { book, title, file, kept, seen, .. } => {
            let (next, book) = version_back(library, data, book, title, file, kept, seen, turning, now)?;
            Ok((next, vec![Effect::Changed(Box::new(book))], vec![]))
        }
        Way::Field { field, name, on } => {
            let present = if back { !on } else { *on };
            // (the turn that was killed did it)
            if turning.cut && is_field(library, field)? == present {
                index::fields_changed(library, data)?;
                return Ok((way.clone(), vec![Effect::Field], vec![]));
            }
            // (the books are taken back before it: a value still there was typed since)
            if *on && !present && find::field_books(data, field)? > 0 {
                return Err(AppError::new("changedSince", name));
            }
            super::cut_point();
            fields::turn(library, field, present, now)?;
            super::cut_point();
            index::fields_changed(library, data)?;
            Ok((way.clone(), vec![Effect::Field], vec![]))
        }
        Way::Files { id, book, title, files, on, entries, at, back_changed, left_changed } => {
            let (location, mut open) = Open::book(library, data, *id)?;
            if open.card.id != *book {
                return Err(AppError::new("bookNotInLibrary", id));
            }
            let dir = open.dir.clone();
            let changed_now = match left_changed {
                Some(when) if turning.cut => Some(when.clone()).filter(|when| !when.is_empty()),
                _ => open.card.changed.get("files").cloned(),
            };
            let present = if back { !on } else { *on };
            // (one in the library's bin is not the one that has its name on the card now: the name says
            // which file it is when the card does not give the content)
            let in_bin: Vec<bool> = (0..files.len()).map(|n| present && entries.get(n).is_some_and(|entry| !entry.is_empty() && bin::holds(library, entry))).collect();
            let own = |f: &BookFile| files.iter().zip(&in_bin).any(|(file, in_bin)| !(*in_bin && file.sha256.is_none()) && same_file(f, file));
            // Another file of the format may have taken its place, and its name, since: that one does
            // not leave. Nor is it given a second beside it, when the gesture is asked for before its
            // turn: it keeps it. In its turn it comes back all the same, for it has no other way back.
            let other = |file: &BookFile| open.card.files.iter().any(|f| f.format.eq_ignore_ascii_case(&file.format) && !own(f));
            let named_now = |file: &BookFile| open.card.files.iter().any(|f| own(f) && same_file(f, file));
            // (one the card no longer names, taken off it by a turn that was killed, had no other take its
            // place: the other is the second file of its format this book has)
            if files.iter().any(|file| if present { !turning.in_turn && other(file) } else { !turning.cut && !named_now(file) && other(file) }) {
                return Err(AppError::new("changedSince", title));
            }
            let mut next_entries = Vec::new();
            // the place of each among the card's files (as noted, for one a killed turn took off it)
            let place = |(n, file): (usize, &BookFile)| open.card.files.iter().position(|f| own(f) && same_file(f, file)).or(at.get(n).copied()).unwrap_or(usize::MAX);
            let places: Vec<usize> = files.iter().enumerate().map(place).collect();
            // the files as the card names them now (a renaming since may have changed their names)
            let mut named: Vec<BookFile> = files.iter().map(|file| open.card.files.iter().find(|f| own(f) && same_file(f, file)).cloned().unwrap_or_else(|| file.clone())).collect();
            if present {
                // out of the library's bin, back into the folder, then on the card
                // (one that was not there when it was taken off comes back to the card alone)
                if let Some((file, _)) = named.iter().zip(entries).find(|(file, entry)| !entry.is_empty() && !card::plain_name(&file.name)) {
                    return Err(AppError::new("notInBin", &file.name));
                }
                // (nor to the card, when the card gives its name to another now)
                let taken = |file: &BookFile| open.card.files.iter().any(|f| !same_file(f, file) && names::key(&f.name) == names::key(&file.name));
                if named.iter().zip(entries).any(|(file, entry)| entry.is_empty() && taken(file)) {
                    return Err(AppError::new("changedSince", title));
                }
                // Another file may have its name since: a title taken back names the files of one
                // format in the card's order. That one gives it back, for the name its place calls
                // for once this one is before it. (When it cannot, this one stays in the bin.)
                for n in (0..named.len()).filter(|n| in_bin[*n]) {
                    room_for(&mut open, &named[n], places[n])?;
                }
                let mut out: Vec<(&str, PathBuf)> = Vec::new();
                for (file, entry) in named.iter_mut().zip(entries).filter(|(_, entry)| !entry.is_empty()) {
                    // (out already, by a program killed before it wrote the card)
                    // (or on the card too, killed before it wrote the journal)
                    let back_whole = turning.cut && open.card.files.iter().any(|f| same_file(f, file)) && card::own_file(&dir, &file.name).is_some();
                    let already = if bin::holds(library, entry) {
                        None
                    } else if back_whole {
                        Some(file.name.clone())
                    } else {
                        unnamed(&dir, &open.card, file)
                    };
                    match already {
                        Some(name) => file.name = name,
                        None => out.push((entry.as_str(), dir.join(&file.name))),
                    }
                }
                bin::take_out_all(library, &out).map_err(|e| AppError::new("notInBin", e))?;
                next_entries.clone_from(entries);
                let mut in_order: Vec<(usize, &BookFile)> = places.iter().copied().zip(&named).collect();
                in_order.sort_by_key(|(place, _)| *place);
                open.write(|card| {
                    for (place, file) in &in_order {
                        if !card.files.iter().any(|f| same_file(f, file)) {
                            card.files.insert((*place).min(card.files.len()), (*file).clone());
                        }
                    }
                    changed_back(card, "files", back_changed);
                })?;
                super::cut_point();
            } else {
                let mut had = open.card.files.clone();
                // One the card does not name was taken off it already, by a program killed before the
                // journal said so: it is in the folder still, or in the bin, or it could not come back.
                // (Under the name it had last: an attached file is noted under its first one.)
                let mut away: Vec<Option<String>> = Vec::new();
                for (n, file) in named.iter_mut().enumerate() {
                    let was_missing = entries.get(n).is_some_and(String::is_empty);
                    let (entry, name) = if named_now(file) {
                        (None, file.name.clone())
                    } else if let Some(name) = unnamed(&dir, &open.card, file) {
                        // (in the folder still if it cannot leave: the card names it again)
                        had.push(BookFile { name: name.clone(), ..file.clone() });
                        (None, name)
                    } else {
                        match bin::holding(library, &dir, file) {
                            Some((entry, name)) => (Some(entry), name),
                            // (one that was missing already, off the card when the turn was killed)
                            None if turning.cut && was_missing => (Some(String::new()), file.name.clone()),
                            None => return Err(AppError::new("notInBin", &file.name)),
                        }
                    };
                    file.name = name;
                    away.push(entry);
                }
                // off the card first (a cut then leaves a file the card does not name, never a
                // card naming a file that is gone), then to the library's bin, to be put back
                open.write(|card| {
                    card.files.retain(|f| !files.iter().any(|file| same_file(f, file)));
                    changed_back(card, "files", back_changed);
                })?;
                super::cut_point();
                for (file, left) in named.iter().zip(&away) {
                    if let Some(entry) = left {
                        next_entries.push(entry.clone());
                        continue;
                    }
                    match bin::file_away(library, &dir, &open.card, file, title) {
                        Ok(entry) => {
                            next_entries.push(entry);
                            super::cut_point();
                        }
                        Err(error) => {
                            // one is open in another program: all stay, those gone come back
                            let back = |(file, entry): (&BookFile, &String)| entry.is_empty() || bin::take_out(library, entry, &dir.join(&file.name)).is_ok();
                            let just_gone = named.iter().zip(&next_entries).zip(&away).filter(|(_, left)| left.is_none()).map(|(gone, _)| gone);
                            let lost: Vec<&BookFile> = just_gone.filter(|gone| !back(*gone)).map(|(file, _)| file).collect();
                            open.write(|card| {
                                files_back(card, &had);
                                card.files.retain(|f| !lost.iter().any(|file| same_file(f, file)));
                                changed_back(card, "files", &changed_now);
                            })?;
                            let _ = index::refresh(library, data, *id, &location.folder);
                            return Err(error);
                        }
                    }
                }
            }
            let left_changed = Some(back_changed.clone().unwrap_or_default());
            let next = Way::Files { id: *id, book: book.clone(), title: title.clone(), files: named, on: *on, entries: next_entries, at: places, back_changed: changed_now, left_changed };
            drop(open);
            Ok((next, vec![Effect::Changed(Box::new(index::refresh(library, data, *id, &location.folder)?))], vec![]))
        }
        Way::Folder { id, book, title, from, to } => {
            // back: from where the gesture put it to where it was; again, the other way
            let (here, there) = if back { (to, from) } else { (from, to) };
            let location = still_named(library, data, *id, book)?;
            // (there already, by a turn that was killed)
            if turning.cut
                && location.folder == *there
                && let Some(now_there) = index::book_at(data, there)?
            {
                return Ok((way.clone(), vec![Effect::Changed(Box::new(now_there))], vec![]));
            }
            if names::key(&location.folder) != names::key(here) {
                return Err(AppError::new("changedSince", title));
            }
            names::move_book(library, data, *id, book, &location.folder, there).map_err(|why| AppError::new(if why == names::SAME_NAME { "folderTaken" } else { "renameFailed" }, title))?;
            super::cut_point();
            let now_there = index::book_at(data, there)?.ok_or_else(|| AppError::new("bookNotInLibrary", title))?;
            Ok((way.clone(), vec![Effect::Changed(Box::new(now_there))], vec![]))
        }
        Way::Notes { id, book, title, other, another_file, brought } => {
            // (by its card: its number is another when the index was made again since)
            let id = index::by_card_id(data, book)?.ok_or_else(|| AppError::new("bookNotInLibrary", id))?.id;
            let (location, open) = Open::book(library, data, id)?;
            // (the other book: back by now, unless its bin was emptied or it was removed since)
            let from = index::by_card_id(data, other)?.map(|other| library.join(other.folder));
            let brought =
                if back { notes::take_back(&open.dir, from.as_deref(), brought, turning.cut, now)? } else { notes::bring(&open.dir, from.as_deref(), another_file, brought, turning.cut, now)? };
            drop(open);
            let next = Way::Notes { id, book: book.clone(), title: title.clone(), other: other.clone(), another_file: another_file.clone(), brought };
            Ok((next, vec![Effect::Changed(Box::new(index::refresh(library, data, id, &location.folder)?))], vec![]))
        }
        Way::Spare { id, book, title, name, entry, seen } => {
            let location = still_named(library, data, *id, book)?;
            let dir = library.join(&location.folder);
            // only ever a cover of the reserve, in the book's folder
            let at = dir.join(name);
            if name.contains("..") || at.parent().is_none_or(|parent| !parent.starts_with(&dir)) {
                return Err(AppError::new("notFound", name));
            }
            super::cut_point();
            let next_entry = if back {
                // out of the bin, to where it was
                if let Some(parent) = at.parent() {
                    fs::create_dir_all(parent)?;
                }
                match entry {
                    Some(entry) => bin::take_out(library, entry, &at).map_err(|e| AppError::new("notInBin", e))?,
                    None => (bins.restore)(&at).map_err(out_of_system_bin)?,
                }
                None
            } else {
                // (another picture may have its name since)
                let is_it = fs::read(&at).is_ok_and(|bytes| seen.as_ref().is_none_or(|seen| letters_of(&bytes) == *seen));
                if !is_it {
                    return Err(AppError::new("changedSince", title));
                }
                bin::away_noted(library, &at, None, bin::Kind::File, title, bins.take).map_err(|e| AppError::new("trashFailed", e))?.1
            };
            super::cut_point();
            // (not said by an earlier version: from now on it is)
            let seen = seen.clone().or_else(|| fs::read(&at).ok().map(|bytes| letters_of(&bytes)));
            let next = Way::Spare { id: *id, book: book.clone(), title: title.clone(), name: name.clone(), entry: next_entry, seen };
            Ok((next, vec![Effect::Changed(Box::new(index::refresh(library, data, *id, &location.folder)?))], vec![]))
        }
    }
}

/// What turning another person's mark did, when a turn killed after it wrote it did it: the mark is
/// what that turn makes of the one left before it (`Way::Reading`'s `left`). None when it is not so.
fn mark_turned(library: &Path, data: &Path, way: &Way) -> AppResult<Option<(Way, Book)>> {
    let Way::Reading { id, book, title, back, back_changed, seen: seen_then, rated, marks, person: Some(person), left: Some(left) } = way else { return Ok(None) };
    let (location, open) = Open::book(library, data, *id)?;
    if open.card.id != *book {
        return Ok(None);
    }
    let open = Held::of(open, library, Some(person))?;
    let left = left.as_card(book);
    let mut turned = left.clone();
    put_mark_back(&mut turned, &left, back, back_changed, marks.as_deref(), rated.as_ref());
    if is_as(open.card(), seen_then) || seen(&people::Mark::of(&turned).as_card(book)) != seen(open.card()) {
        return Ok(None);
    }
    let next = if rated.is_some() { Way::rated(*id, &left, open.card(), String::new()) } else { Way::reading(*id, &left, open.card()) };
    let next = next.said_by(person, title).leaving(open.card());
    drop(open);
    Ok(Some((next, index::refresh(library, data, *id, &location.folder)?)))
}

/// Puts back the mark of reading of the card held, and its stars when the gesture gave some.
/// What another program wrote in their place while the card was held is left. Returns the way to
/// turn it the other way.
///
/// `leaves`: the way says the mark as left (`Way::Reading`'s `left`).
#[allow(clippy::too_many_arguments)]
fn mark_back(
    open: &mut impl Holds,
    id: i64,
    mark: &Option<Reading>,
    back_changed: &Option<String>,
    marks: Option<&Marks>,
    rated: Option<&Rated>,
    leaves: bool,
    turning: Turning,
    now: i64,
) -> AppResult<Way> {
    let again = rated.map(|_| open.keep(now)).transpose()?;
    let days_off = marks.is_some_and(|marks| marks.keeps && open.card().finished.iter().any(|day| !marks.finished.contains(day)));
    let days_kept = days_off.then(|| open.keep(now)).transpose()?;
    let whose = open.whose();
    let way = |before: &Card, after: &Card| {
        // (another person's mark is known by what their file says of it, which is not all a card can)
        let theirs = whose.as_ref().map(|_| people::Mark::of(after).as_card(&after.id));
        let after = theirs.as_ref().unwrap_or(after);
        let mut next = match &again {
            Some(again) => Way::rated(id, before, after, again.clone()),
            None => Way::reading(id, before, after),
        };
        if let Some((person, title)) = &whose {
            next = next.said_by(person, title);
        }
        next.kept_days(days_kept.clone());
        if let (Way::Reading { marks: Some(next), .. }, Some(marks)) = (&mut next, marks) {
            next.keeps = marks.keeps;
            next.to_read = marks.to_read;
        }
        if leaves { next.leaving(after) } else { next }
    };
    let left = open.card().clone();
    let before = std::cell::RefCell::new(left.clone());
    super::cut_point();
    open.write(now, &|card| {
        before.replace(card.clone());
        put_mark_back(card, &left, mark, back_changed, marks, rated);
        turning.note(&way(&before.borrow(), card));
    })?;
    super::cut_point();
    if let Some(rated) = rated {
        open.forget(&rated.kept);
    }
    if let Some(kept) = marks.and_then(|marks| marks.kept.as_ref()) {
        open.forget(kept);
    }
    Ok(way(&before.borrow(), open.card()))
}

/// Puts back on `card` what it said of its reading, where it says still what `left` does.
fn put_mark_back(card: &mut Card, left: &Card, mark: &Option<Reading>, back_changed: &Option<String>, marks: Option<&Marks>, rated: Option<&Rated>) {
    if card.reading == left.reading {
        card.reading = mark.clone();
        changed_back(card, "reading", back_changed);
    }
    if let Some(marks) = marks {
        if card.aside == left.aside {
            card.aside = marks.aside.clone();
            changed_back(card, "aside", &marks.aside_changed);
        }
        if card.finished == left.finished {
            card.finished = marks.finished.clone();
            changed_back(card, "finished", &marks.finished_changed);
        }
    }
    if let Some(rated) = rated.filter(|_| card.rating == left.rating) {
        card.rating = rated.back;
        changed_back(card, "rating", &rated.back_changed);
        match rated.sources.as_deref() {
            Some([]) => drop(card.sources.remove("rating")),
            Some(sources) => drop(card.sources.insert("rating".into(), sources.to_vec())),
            None => {}
        }
    }
}

/// Puts back these fields of one's own on the card held, as `mark_back` does a mark of reading.
fn values_back(open: &mut Open, id: i64, were: &[OwnValue], kept: &str, turning: Turning, now: i64) -> AppResult<Way> {
    let again = open.keep(now, false)?;
    let way = |before: &Card, after: &Card| Way::values(id, before, after, again.clone(), were.iter().map(|was| was.field.as_str()));
    let left = open.card.clone();
    let before = std::cell::RefCell::new(left.clone());
    super::cut_point();
    open.write(|card| {
        before.replace(card.clone());
        for was in were.iter().filter(|was| card.fields.get(&was.field) == left.fields.get(&was.field)).cloned().collect::<Vec<_>>() {
            was.put_back(card);
        }
        turning.note(&way(&before.borrow(), card));
    })?;
    super::cut_point();
    forget_entry(&open.dir, kept);
    Ok(way(&before.borrow(), &open.card))
}

/// Two entries of a card's files that are one file: the same content, else the same name; and the
/// same size when one of them alone gives its content (a file replaced and the one that took its
/// name are two).
fn same_file(a: &BookFile, b: &BookFile) -> bool {
    match (&a.sha256, &b.sha256) {
        (Some(x), Some(y)) => x == y,
        (None, None) => a.name == b.name,
        _ => a.name == b.name && a.size == b.size,
    }
}

/// Puts back on the card the files of `had` it no longer names, each at its place.
pub(super) fn files_back(card: &mut Card, had: &[BookFile]) {
    for (at, file) in had.iter().enumerate() {
        if !card.files.iter().any(|f| same_file(f, file)) {
            card.files.insert(at.min(card.files.len()), file.clone());
        }
    }
}

/// Whether the number `id` still names the book whose card's id is `book`.
fn still_named(library: &Path, data: &Path, id: i64, book: &str) -> AppResult<index::Location> {
    let location = index::by_id(data, id)?.ok_or_else(|| AppError::new("bookNotInLibrary", id))?;
    match Card::read(&library.join(&location.folder)) {
        Ok(card) if card.id == book => Ok(location),
        _ => Err(AppError::new("bookNotInLibrary", id)),
    }
}

/// The book held for writing, if it is still as the gesture left it: the same book, and a card
/// that has not changed since (`seen`).
fn held(library: &Path, data: &Path, id: i64, book: &str, seen_then: &str) -> AppResult<(index::Location, Open)> {
    let (location, open) = Open::book(library, data, id)?;
    if open.card.id != book {
        return Err(AppError::new("bookNotInLibrary", id));
    }
    if !is_as(&open.card, seen_then) {
        return Err(AppError::new("changedSince", &open.card.title));
    }
    Ok((location, open))
}

/// The same for a mark of reading: what has to be as it was left is what this person says of the
/// book, the rest of its card being nothing of theirs. (The first's are the card's: it is looked at
/// whole, as before there were others.)
fn mark_held(library: &Path, data: &Path, id: i64, book: &str, person: Option<&str>, seen_then: &str) -> AppResult<(index::Location, Held)> {
    if person.is_none() {
        let (location, open) = held(library, data, id, book, seen_then)?;
        return Ok((location, Held::of(open, library, None)?));
    }
    let (location, open) = Open::book(library, data, id)?;
    if open.card.id != book {
        return Err(AppError::new("bookNotInLibrary", id));
    }
    let open = Held::of(open, library, person)?;
    if !is_as(open.card(), seen_then) {
        return Err(AppError::new("changedSince", &open.book().title));
    }
    Ok((location, open))
}

/// Puts back the version of `file` the entry `kept` holds, if the file is still as it was left
/// (`seen_then`). The files of the book stay as the card says now, and nothing is renamed.
#[allow(clippy::too_many_arguments)]
fn version_back(library: &Path, data: &Path, book: &str, title: &str, file: &str, kept: &str, seen_then: &str, turning: Turning, now: i64) -> AppResult<(Way, Book)> {
    let id = index::by_card_id(data, book)?.ok_or_else(|| AppError::new("bookNotInLibrary", title))?.id;
    let (location, mut open) = Open::book(library, data, id)?;
    let next = if file == notes::NOTES_FILE {
        let about_to = |again: &str, notes: &[u8]| turning.note(&Way::together(id, &open.card, file, again.into(), notes));
        let again = notes::put_back(&open.dir, kept, |bytes| letters_of(bytes) == seen_then, about_to, now)?;
        Way::together(id, &open.card, file, again, &fs::read(open.dir.join(file))?)
    } else {
        let changed = || AppError::new("changedSince", title);
        if letters_of(open.bytes()) != seen_then {
            return Err(changed());
        }
        let entry = history(&open.dir).into_iter().find(|e| e.stamp == kept).ok_or_else(|| AppError::new("historyGone", title))?;
        let before = Card::parse(&open.dir, &fs::read(&entry.card)?)?;
        if before.id != open.card.id {
            return Err(AppError::new("badCard", entry.card.display()));
        }
        let mut back = Card { files: open.card.files.clone(), renaming: open.card.renaming.clone(), ..before };
        changed_back(&mut back, "files", &open.card.changed.get("files").cloned());
        let again = open.keep(now, false)?;
        super::cut_point();
        turning.note(&Way::together(id, &back, file, again.clone(), &card::json_bytes(&back)?));
        if !open.replace(&back)? {
            return Err(changed());
        }
        Way::together(id, &open.card, file, again, open.bytes())
    };
    drop(open);
    super::cut_point();
    Ok((next, index::refresh(library, data, id, &location.folder)?))
}

/// Puts back the card (and the cover) the entry `kept` of the book's `history/` holds, keeping
/// the card as it is now in a new entry, which the next turn puts back in its turn. The folder
/// goes back to `folder_then` when the gesture moved it from there (and that name is free), else
/// is named as the card put back calls for.
#[allow(clippy::too_many_arguments)]
fn swap_card(
    library: &Path,
    data: &Path,
    id: i64,
    book: &str,
    kept: &str,
    seen_then: &str,
    (folder_then, files_then): (Option<&str>, &[String]),
    turning: Turning,
    now: i64,
) -> AppResult<(Way, Book)> {
    let cut = turning.cut;
    if cut && let Some(done) = swapped(library, data, id, book, kept, seen_then, (folder_then, files_then), turning.planned())? {
        return Ok(done);
    }
    // (a file held open the last time may not be any more)
    let _ = waiting::again(library, data, id, true);
    let (location, mut open) = held(library, data, id, book, seen_then)?;
    let mut called = waiting::called(library, data, &open.card, &location.folder);
    let dir = open.dir.clone();
    let entry = history(&dir).into_iter().find(|e| e.stamp == kept).ok_or_else(|| AppError::new("historyGone", &open.card.title))?;
    let before = Card::parse(&dir, &fs::read(&entry.card)?)?;
    if before.id != open.card.id {
        return Err(AppError::new("badCard", entry.card.display()));
    }
    let cover = entry.cover.as_deref().map(fs::read).transpose()?;
    // (read before the new entry is kept: keeping it may take the oldest entries away)
    let cover_now = dir.join(COVER_FILE).is_file();
    // (a cover the card does not name, put in the folder by hand, goes only with a gesture that
    // was about the cover: not with a title)
    let of_the_cover = before.cover != open.card.cover || before.changed.get("cover") != open.card.changed.get("cover");
    let drop_cover = before.cover.is_none() && cover_now && of_the_cover;
    let with_cover = cover.is_some() || drop_cover;
    // (kept by a turn killed after it: the cover it kept is the one here, or that turn changed it
    // already, and that entry alone still has it)
    let kept_already = |entry: &card::HistoryEntry| {
        let here = fs::read(dir.join(COVER_FILE)).ok();
        let changed = if cover.is_some() { here == cover } else { here.is_none() && before.cover.is_none() && of_the_cover };
        changed || if with_cover { entry.cover.as_deref().and_then(|cover| fs::read(cover).ok()) == here } else { entry.cover.is_none() }
    };
    let kept_already = if cut { entry_of(&dir, kept, seen_then).filter(kept_already) } else { None };
    let again = match kept_already {
        Some(entry) => {
            // (its files may have had their names since that entry was kept)
            if called.files.is_empty() {
                called.files = open.card.files.iter().map(|file| file.name.clone()).collect();
            }
            entry.stamp
        }
        None => open.keep(now, with_cover)?,
    };
    super::cut_point();
    if let Some(cover) = &cover {
        write_cover(&dir, cover)?;
    } else if drop_cover {
        fs::remove_file(dir.join(COVER_FILE))?;
    }
    // who the book is and its files stay as they are now (given back the names they had: `tidy_back`)
    let change = |card: &mut Card| *card = with_its_files(&before, card);
    super::cut_point();
    let had = Called { folder: String::new(), files: files_then.to_vec() }.name(&before.files);
    // (what the book was called is kept nowhere else once the card is written: for `swapped`)
    turning.note(&Way::Card { id, book: book.into(), title: open.card.title.clone(), kept: again.clone(), seen: seen(&open.card), folder: Some(called.folder.clone()), files: called.files.clone() });
    let folder = tidy_back(library, data, &location.folder, &mut open, change, &Names { folder: folder_then, files: &had, wait: true })?;
    super::cut_point();
    forget_entry(&library.join(&folder), kept);
    super::cut_point();
    let next = Way::card_moved(id, &open.card, again, called, &waiting::called(library, data, &open.card, &folder));
    drop(open);
    Ok((next, index::refresh(library, data, id, &folder)?))
}

/// The card `then`, but who the book is and its files, which stay as `card` says.
fn with_its_files(then: &Card, card: &Card) -> Card {
    Card { format: card.format, id: card.id.clone(), files: card.files.clone(), renaming: card.renaming.clone(), ..then.clone() }
}

/// The newest entry of the `history/` of the book in `dir`, but `kept`, that holds the card `seen_then`.
fn entry_of(dir: &Path, kept: &str, seen_then: &str) -> Option<card::HistoryEntry> {
    let holds = |entry: &card::HistoryEntry| fs::read(&entry.card).ok().and_then(|bytes| Card::parse(dir, &bytes).ok()).is_some_and(|card| is_as(&card, seen_then));
    history(dir).into_iter().rev().find(|entry| entry.stamp != kept && holds(entry))
}

/// What `swap_card` did, when a turn killed after it wrote the card did it: the entry `kept` is gone
/// from `history/`, or its card is the book's now. What was left to do (its files' names, its
/// folder's) is done. None when the card is not such a one. `planned`: what that turn wrote down, which
/// says what the book was called before it.
#[allow(clippy::too_many_arguments)]
fn swapped(
    library: &Path,
    data: &Path,
    id: i64,
    book: &str,
    kept: &str,
    seen_then: &str,
    (folder_then, files_then): (Option<&str>, &[String]),
    planned: Option<&Way>,
) -> AppResult<Option<(Way, Book)>> {
    let (location, mut open) = Open::book(library, data, id)?;
    if open.card.id != book || is_as(&open.card, seen_then) {
        return Ok(None);
    }
    // (its files' names are on the card as that turn wrote it, those they had: see `tidy_back`. Read,
    // the card names by the old one a file not renamed yet)
    let mut named = serde_json::from_slice::<Card>(open.bytes()).map(|card| card.files).unwrap_or_default();
    let mut called = waiting::called(library, data, &open.card, &location.folder);
    named = called.name(&named);
    if let Some(entry) = history(&open.dir).into_iter().find(|entry| entry.stamp == kept) {
        let before = Card::parse(&open.dir, &fs::read(&entry.card)?)?;
        if with_its_files(&before, &open.card) != open.card {
            return Ok(None);
        }
        // (that turn may have written the card again, with the names a program let it give no other)
        let content = |file: &card::BookFile| (file.format.clone(), file.size, file.sha256.clone());
        if before.files.iter().map(content).eq(named.iter().map(content)) {
            named = Called { folder: String::new(), files: files_then.to_vec() }.name(&before.files);
        }
    }
    let Some(again) = entry_of(&open.dir, kept, seen_then) else { return Ok(None) };
    if let Some(Way::Card { kept, folder, files, .. }) = planned
        && *kept == again.stamp
    {
        called = Called { folder: folder.clone().unwrap_or_else(|| location.folder.clone()), files: files.clone() };
    }
    let folder = tidy_back(library, data, &location.folder, &mut open, |_| {}, &Names { folder: folder_then, files: &named, wait: true })?;
    forget_entry(&library.join(&folder), kept);
    let next = Way::card_moved(id, &open.card, again.stamp, called, &waiting::called(library, data, &open.card, &folder));
    drop(open);
    Ok(Some((next, index::refresh(library, data, id, &folder)?)))
}

/// `path` made whole by the system (`canonicalize`: a `subst` drive, a link or a short name gives
/// the folder it stands for), as far as it exists; what does not exist (yet, or any more) is
/// joined to that as it is written.
#[cfg_attr(not(any(windows, all(unix, not(target_os = "macos"), not(target_os = "ios"), not(target_os = "android")))), allow(dead_code))]
fn whole(path: &Path) -> PathBuf {
    let mut rest = vec![];
    let mut at = path;
    loop {
        if let Ok(found) = fs::canonicalize(at) {
            return rest.iter().rev().fold(found, |whole, part| whole.join(part));
        }
        match (at.parent(), at.file_name()) {
            (Some(parent), Some(name)) => {
                rest.push(name.to_os_string());
                at = parent;
            }
            _ => return path.to_path_buf(),
        }
    }
}

/// Whether two paths name the same folder: as they are written (the case aside on Windows), or
/// once made whole. The system's bin notes the folder where it really is: a library opened
/// through a `subst` drive (`Q:` for a folder of `D:`) had its removed books found nowhere there,
/// and "it is no longer in the recycle bin" said (session 74; 75d of the audit).
#[cfg_attr(not(any(windows, all(unix, not(target_os = "macos"), not(target_os = "ios"), not(target_os = "android")))), allow(dead_code))]
fn same_place(a: &Path, b: &Path) -> bool {
    let same = |a: &Path, b: &Path| {
        let key = |p: &Path| p.to_string_lossy().trim_start_matches(r"\\?\").trim_end_matches(['/', '\\']).replace('\\', "/");
        if cfg!(windows) { key(a).to_lowercase() == key(b).to_lowercase() } else { key(a) == key(b) }
    };
    same(a, b) || same(&whole(a), &whole(b))
}

/// What the system's bin answers when it gives nothing back, each said in the user's language by
/// `out_of_system_bin` (they were said in English in every language, under "notInBin": session
/// 75g of the audit).
pub const NOT_IN_SYSTEM_BIN: &str = "it is no longer in the recycle bin";
pub const SYSTEM_BIN_CLOSED: &str = "this system lets no program take a folder out of its bin";
const PLACE_TAKEN: &str = " is taken";

/// The error of a folder the system's bin did not give back: one of the answers above, with its
/// own sentence, or the system's own words.
fn out_of_system_bin(error: String) -> AppError {
    match error.as_str() {
        NOT_IN_SYSTEM_BIN => AppError::new("notInSystemBin", error),
        SYSTEM_BIN_CLOSED => AppError::new("systemBinClosed", error),
        _ => match error.strip_suffix(PLACE_TAKEN) {
            Some(place) => AppError::new("binPlaceTaken", place),
            None => AppError::new("notInBin", error),
        },
    }
}

/// Puts back from the system's recycle bin the folder that was at `path` (the newest of that
/// name). Where the system lets nothing be put back by a program (macOS), an error.
pub fn from_system_bin(path: &Path) -> Result<(), String> {
    #[cfg(any(windows, all(unix, not(target_os = "macos"), not(target_os = "ios"), not(target_os = "android"))))]
    {
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else { return Err(format!("{} has no name", path.display())) };
        if path.exists() {
            return Err(format!("{}{PLACE_TAKEN}", path.display()));
        }
        let item = trash::os_limited::list()
            .map_err(|e| e.to_string())?
            .into_iter()
            .filter(|item| item.name == name && same_place(&item.original_parent, parent))
            .max_by_key(|item| item.time_deleted)
            .ok_or_else(|| NOT_IN_SYSTEM_BIN.to_string())?;
        trash::os_limited::restore_all([item]).map_err(|e| {
            // (on Linux the crate makes the folder before it moves the book into its place: left
            // there, it would take the book's name from the next try. Only an empty one goes.)
            let _ = fs::remove_dir(path);
            e.to_string()
        })
    }
    #[cfg(not(any(windows, all(unix, not(target_os = "macos"), not(target_os = "ios"), not(target_os = "android")))))]
    {
        let _ = path;
        Err(SYSTEM_BIN_CLOSED.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bookfile::tests::{MORT_OPF, png, write_epub};
    use crate::folder::edit::{Chosen, ToEach};
    use crate::folder::{self, add, find};

    struct Place {
        tmp: PathBuf,
        library: PathBuf,
        data: PathBuf,
    }

    impl Drop for Place {
        fn drop(&mut self) {
            crate::folder::index::close(&self.data);
            let _ = fs::remove_dir_all(&self.tmp);
        }
    }

    /// Session 75d of the audit, point 6: a removed book is found in the system's bin whatever way
    /// the library's path goes to its folder (session 74 opened it through a `subst` drive).
    #[test]
    fn a_folder_is_the_same_whatever_way_its_path_goes() {
        let tmp = std::env::temp_dir().join(format!("armarius-undo-same-place-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let real = tmp.join("real");
        fs::create_dir_all(real.join("Author")).unwrap();
        fs::create_dir_all(tmp.join("other").join("Author")).unwrap();
        // written alike (a last separator aside)
        assert!(same_place(&real.join("Author"), &tmp.join("real").join("Author").join("")));
        assert!(!same_place(&real.join("Author"), &tmp.join("other").join("Author")));
        // another way to the same folder: a `subst` drive on Windows, a link elsewhere
        let way = OtherWay::to(&real);
        match &way.root {
            Some(through) => {
                assert!(same_place(&through.join("Author"), &real.join("Author")), "{} and {}", whole(&through.join("Author")).display(), whole(&real.join("Author")).display());
                // an author's folder gone with its last book: made whole as far as it exists
                assert!(same_place(&through.join("Gone").join("Author"), &real.join("Gone").join("Author")));
                assert!(!same_place(&through.join("Author"), &tmp.join("other").join("Author")));
            }
            None => eprintln!("no other way to the folder could be made here: only the paths as written were compared"),
        }
        drop(way);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// Another way to a folder, taken away at the end.
    struct OtherWay {
        root: Option<PathBuf>,
        #[cfg(windows)]
        drive: Option<String>,
    }

    impl OtherWay {
        #[cfg(windows)]
        fn to(folder: &Path) -> OtherWay {
            // a free letter, never H: (an e-reader may be there)
            let free = ('M'..='Z').rev().filter(|l| *l != 'H').map(|l| format!("{l}:")).find(|d| !Path::new(&format!("{d}\\")).exists());
            let made = free.filter(|d| std::process::Command::new("subst").arg(d).arg(folder).status().is_ok_and(|s| s.success()));
            OtherWay { root: made.as_ref().map(|d| PathBuf::from(format!("{d}\\"))), drive: made }
        }

        #[cfg(unix)]
        fn to(folder: &Path) -> OtherWay {
            let link = folder.with_file_name("link");
            OtherWay { root: std::os::unix::fs::symlink(folder, &link).is_ok().then_some(link) }
        }
    }

    #[cfg(windows)]
    impl Drop for OtherWay {
        fn drop(&mut self) {
            if let Some(drive) = &self.drive {
                let _ = std::process::Command::new("subst").arg(drive).arg("/d").status();
            }
        }
    }

    /// A library of `count` books (Mort, under other titles), and their numbers.
    fn library(name: &str, count: usize) -> (Place, Vec<i64>) {
        let tmp = std::env::temp_dir().join(format!("armarius-undo-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data, inbox) = (tmp.join("library"), tmp.join("data"), tmp.join("inbox"));
        fs::create_dir_all(&inbox).unwrap();
        folder::open(&data, &library, 0).unwrap();
        for n in 0..count {
            let opf = MORT_OPF.replace("<dc:title>Mort</dc:title>", &format!("<dc:title>Mort {n}</dc:title>"));
            write_epub(&inbox.join(format!("Mort {n}.epub")), &opf, Some(("images/the cover.png", &png(80, 120))));
        }
        let mut added = add::add(&library, &data, std::slice::from_ref(&inbox), 0, |_, _| {}).unwrap().added;
        added.sort();
        (Place { tmp, library, data }, added)
    }

    fn chosen(place: &Place, ids: &[i64]) -> Vec<Chosen> {
        ids.iter().map(|id| Chosen { id: *id, uuid: edit::details(&place.library, &place.data, *id).unwrap().book.uuid.unwrap() }).collect()
    }

    fn quiet() -> (AtomicBool, impl Fn(usize, usize)) {
        (AtomicBool::new(false), |_: usize, _: usize| {})
    }

    /// A system's bin that refuses: everything goes to the library's.
    fn refusing() -> Bins<'static> {
        Bins { take: &|_| Err("no bin here".into()), restore: &|_| Err("no bin here".into()) }
    }

    fn what(kind: Kind, count: usize) -> What {
        What { kind, count, name: String::new() }
    }

    fn form(place: &Place, id: i64) -> edit::Edit {
        let d = edit::details(&place.library, &place.data, id).unwrap();
        edit::Edit {
            title: d.book.title.clone(),
            authors: d.book.authors.clone(),
            tags: d.book.tags.clone(),
            languages: d.book.languages.clone(),
            published: d.book.pubdate.clone(),
            publisher: d.publisher.clone(),
            ..Default::default()
        }
    }

    fn back(place: &Place) -> Turned {
        let (cancel, progress) = quiet();
        turn(&place.library, &place.data, None, true, 2_000_000_000, &cancel, &progress, &refusing()).unwrap()
    }

    fn again(place: &Place) -> Turned {
        let (cancel, progress) = quiet();
        turn(&place.library, &place.data, None, false, 2_000_000_100, &cancel, &progress, &refusing()).unwrap()
    }

    #[test]
    fn takes_back_a_card_changed_and_does_it_again() {
        let (place, ids) = library("card", 1);
        let id = ids[0];
        let mut ways = Vec::new();
        let edit = edit::Edit { title: "Mortality".into(), tags: vec!["Death".into()], ..form(&place, id) };
        edit::update_noted(&place.library, &place.data, id, &edit, 1_795_429_800, &mut ways).unwrap();
        assert_eq!(ways.len(), 1);
        record(&place.data, &place.library, What { kind: Kind::Edit, count: 1, name: "Mortality".into() }, ways, 1_795_429_800).unwrap();
        assert_eq!(last(&place.data, &place.library, true).unwrap().unwrap().what.name, "Mortality");

        let turned = back(&place);
        assert_eq!((turned.count, turned.left.len()), (1, 0));
        let now = edit::details(&place.library, &place.data, id).unwrap();
        assert_eq!(now.book.title, "Mort 0");
        assert!(now.book.tags.iter().all(|t| t != "Death"));
        assert!(last(&place.data, &place.library, true).unwrap().is_none());

        let turned = again(&place);
        assert_eq!(turned.count, 1);
        assert_eq!(edit::details(&place.library, &place.data, id).unwrap().book.title, "Mortality");
        // and back once more: the way back is the same each time
        back(&place);
        assert_eq!(edit::details(&place.library, &place.data, id).unwrap().book.title, "Mort 0");
    }

    #[test]
    fn several_gestures_on_one_book_come_back_in_their_order() {
        use folder::marks;
        let (place, ids) = library("in-order", 1);
        let id = ids[0];
        let day = "2026-11-20".to_string();
        let note = |kind, now, write: &dyn Fn(&mut Vec<Way>)| {
            let mut ways = Vec::new();
            write(&mut ways);
            record(&place.data, &place.library, what(kind, 1), ways, now).unwrap();
        };
        note(Kind::Read, 1_795_429_800, &|ways| drop(marks::set_read(&place.library, &place.data, id, true, None, 1_795_429_800, ways).unwrap()));
        note(Kind::Finished, 1_795_429_810, &|ways| drop(marks::set_finished(&place.library, &place.data, id, std::slice::from_ref(&day), 1_795_429_810, ways).unwrap()));
        note(Kind::Rated, 1_795_429_820, &|ways| drop(marks::rate(&place.library, &place.data, id, Some(4.0), 1_795_429_820, ways).unwrap()));
        let now = || {
            let card = Card::read(&place.library.join(index::by_id(&place.data, id).unwrap().unwrap().folder)).unwrap();
            (card.reading.is_some_and(|r| r.status == "read"), card.finished, card.rating)
        };
        let made = [(false, vec![], None), (true, vec![], None), (true, vec![day.clone()], None), (true, vec![day.clone()], Some(4.0))];
        assert_eq!(now(), made[3]);
        // (twice: each way back is written again by the one before)
        for _ in 0..2 {
            for was in made[..3].iter().rev() {
                assert_eq!(back(&place).left.len(), 0);
                assert_eq!(&now(), was);
            }
            for is in &made[1..] {
                assert_eq!(again(&place).left.len(), 0);
                assert_eq!(&now(), is);
            }
        }
        assert!(last(&place.data, &place.library, false).unwrap().is_none());
    }

    /// Book `id` removed, as a gesture of its own (into the library's bin).
    fn removed(place: &Place, id: i64) -> u64 {
        let (cancel, progress) = quiet();
        let done = edit::to_each(&place.library, &place.data, &chosen(place, &[id]), ToEach::Remove, 1_795_429_800, &cancel, &progress, &|_| Err("no bin".into()));
        record(&place.data, &place.library, what(Kind::Remove, 1), done.ways, 1_795_429_800).unwrap().unwrap()
    }

    fn renamed(place: &Place, id: i64, title: &str) {
        let mut ways = Vec::new();
        edit::update_noted(&place.library, &place.data, id, &edit::Edit { title: title.into(), ..form(place, id) }, 1_795_429_900, &mut ways).unwrap();
        record(&place.data, &place.library, what(Kind::Edit, 1), ways, 1_795_429_900).unwrap();
    }

    #[test]
    fn a_removal_taken_back_by_its_message_is_not_what_is_done_again() {
        let (place, ids) = library("by-its-message", 2);
        let gone = removed(&place, ids[0]);
        renamed(&place, ids[1], "Mortality");
        // "Undo" on the message of the removal, then Ctrl+Z on the edit
        let (cancel, progress) = quiet();
        let turned = turn(&place.library, &place.data, Some(gone), true, 2_000_000_000, &cancel, &progress, &refusing()).unwrap();
        assert_eq!(turned.count, 1);
        assert_eq!(back(&place).what.unwrap().kind, Kind::Edit);
        assert_eq!(last(&place.data, &place.library, false).unwrap().unwrap().what.kind, Kind::Edit);
        assert_eq!(again(&place).what.unwrap().kind, Kind::Edit);
        assert_eq!(edit::details(&place.library, &place.data, ids[1]).unwrap().book.title, "Mortality");
        assert!(bin::list(&place.library).unwrap().is_empty());
    }

    #[test]
    fn a_removal_half_taken_back_is_not_what_is_done_again() {
        let (place, ids) = library("half-back", 3);
        let (cancel, progress) = quiet();
        let done = edit::to_each(&place.library, &place.data, &chosen(&place, &ids[..2]), ToEach::Remove, 1_795_429_800, &cancel, &progress, &|_| Err("no bin".into()));
        record(&place.data, &place.library, what(Kind::Remove, 2), done.ways, 1_795_429_800).unwrap();
        let stop = |_: usize, _: usize| cancel.store(true, Ordering::SeqCst);
        assert!(turn(&place.library, &place.data, None, true, 2_000_000_000, &cancel, &stop, &refusing()).unwrap().stopped);
        assert_eq!(bin::list(&place.library).unwrap().len(), 1);
        renamed(&place, ids[2], "Mortality");
        assert_eq!(back(&place).what.unwrap().kind, Kind::Edit);
        assert_eq!(again(&place).what.unwrap().kind, Kind::Edit);
        assert_eq!(bin::list(&place.library).unwrap().len(), 1);
        // the edit ended the "do again" of the book already back: it does not go to the bin again
        assert_eq!(again(&place).number, None);
        assert_eq!(bin::list(&place.library).unwrap().len(), 1);
        // and Ctrl+Z still takes back the rest of the removal, once past the edit
        assert_eq!(back(&place).what.unwrap().kind, Kind::Edit);
        let turned = back(&place);
        assert_eq!((turned.what.unwrap().kind, turned.count, turned.left.len()), (Kind::Remove, 1, 0));
        assert!(bin::list(&place.library).unwrap().is_empty());
    }

    #[test]
    fn a_gesture_noted_while_the_rest_is_taken_back_loses_neither() {
        let (place, ids) = library("noted-meanwhile", 4);
        let (cancel, progress) = quiet();
        let done = edit::to_each(&place.library, &place.data, &chosen(&place, &ids[..3]), ToEach::Remove, 1_795_429_800, &cancel, &progress, &|_| Err("no bin".into()));
        let removal = record(&place.data, &place.library, what(Kind::Remove, 3), done.ways, 1_795_429_800).unwrap().unwrap();
        let stop = |_: usize, _: usize| cancel.store(true, Ordering::SeqCst);
        assert!(turn(&place.library, &place.data, None, true, 2_000_000_000, &cancel, &stop, &refusing()).unwrap().stopped);
        // Ctrl+Z again, for the two left; a title is edited once the first of them is back
        cancel.store(false, Ordering::SeqCst);
        let edited = |done: usize, _: usize| {
            if done == 1 {
                renamed(&place, ids[3], "Mortality");
            }
        };
        let turned = turn(&place.library, &place.data, None, true, 2_000_000_000, &cancel, &edited, &refusing()).unwrap();
        assert_eq!((turned.count, turned.left.len()), (2, 0));
        assert!(bin::list(&place.library).unwrap().is_empty());
        // the removal is wholly taken back in the journal too: one file, nothing more to take back
        let kept: Vec<Named> = named(&place.data).into_iter().filter(|n| n.number == removal).collect();
        assert_eq!(kept.len(), 1);
        assert!(!kept[0].done);
        assert_eq!(back(&place).what.unwrap().kind, Kind::Edit);
        assert_eq!(back(&place).number, None);
        // and no book goes to the bin again: the edit was made since
        assert_eq!(again(&place).what.unwrap().kind, Kind::Edit);
        assert_eq!(again(&place).number, None);
        assert!(bin::list(&place.library).unwrap().is_empty());
    }

    /// Found by the reader of #308: a gesture noted while a removal is done again dropped the
    /// removal, wholly taken back until then, and its books were in the bin with no Ctrl+Z.
    #[test]
    fn a_gesture_noted_while_a_removal_is_done_again_leaves_it_its_ctrl_z() {
        let (place, ids) = library("noted-while-again", 3);
        let (cancel, progress) = quiet();
        let done = edit::to_each(&place.library, &place.data, &chosen(&place, &ids[..2]), ToEach::Remove, 1_795_429_800, &cancel, &progress, &|_| Err("no bin".into()));
        record(&place.data, &place.library, what(Kind::Remove, 2), done.ways, 1_795_429_800).unwrap();
        assert_eq!(back(&place).count, 2);
        // Ctrl+Shift+Z; a title is edited once the first of the two is in the bin again
        let edited = |done: usize, _: usize| {
            if done == 1 {
                renamed(&place, ids[2], "Mortality");
            }
        };
        let turned = turn(&place.library, &place.data, None, false, 2_000_000_100, &cancel, &edited, &refusing()).unwrap();
        assert_eq!((turned.count, turned.left.len()), (2, 0));
        assert_eq!(bin::list(&place.library).unwrap().len(), 2);
        // Ctrl+Z: the edit, made last, then the removal
        assert_eq!(back(&place).what.unwrap().kind, Kind::Edit);
        let turned = back(&place);
        assert_eq!((turned.what.map(|w| w.kind), turned.count, turned.left.len()), (Some(Kind::Remove), 2, 0));
        assert!(bin::list(&place.library).unwrap().is_empty());
        // and both are done again, the removal first
        assert_eq!(again(&place).what.unwrap().kind, Kind::Remove);
        assert_eq!(again(&place).what.unwrap().kind, Kind::Edit);
    }

    /// The journal keeps its last fifty all the same: a removal done again meanwhile takes the place
    /// of the oldest, and does not come back once fifty others were noted after it.
    #[test]
    fn a_removal_done_again_while_others_are_noted_stays_among_the_last_fifty() {
        for (before, meanwhile, stays) in [(KEPT - 1, 1, true), (0, KEPT - 1, true), (0, KEPT, false)] {
            let (place, ids) = library(&format!("again-among-{before}-{meanwhile}"), 1);
            let sent = || _ = record(&place.data, &place.library, what(Kind::Sent, 1), vec![], 1_795_429_700).unwrap();
            (0..before).for_each(|_| sent());
            let removal = removed(&place, ids[0]);
            assert_eq!(back(&place).count, 1);
            let cancel = AtomicBool::new(false);
            let turned = turn(&place.library, &place.data, None, false, 2_000_000_100, &cancel, &|_, _| (0..meanwhile).for_each(|_| sent()), &refusing()).unwrap();
            assert_eq!(turned.count, 1);
            let kept = named(&place.data);
            assert_eq!(kept.len(), KEPT, "{before} before, {meanwhile} meanwhile");
            assert_eq!(kept.iter().any(|n| n.number == removal && n.done), stays, "{before} before, {meanwhile} meanwhile");
        }
    }

    /// A library of one book, its title changed three times ("One", "Two", "Three"), and the
    /// numbers of the three gestures.
    fn three_titles(name: &str) -> (Place, i64, Vec<u64>) {
        let (place, ids) = library(name, 1);
        for title in ["One", "Two", "Three"] {
            renamed(&place, ids[0], title);
        }
        let numbers = named(&place.data).iter().map(|n| n.number).collect();
        (place, ids[0], numbers)
    }

    fn title(place: &Place, id: i64) -> String {
        edit::details(&place.library, &place.data, id).unwrap().book.title
    }

    fn turn_one(place: &Place, number: u64, back: bool) -> Turned {
        let (cancel, progress) = quiet();
        turn(&place.library, &place.data, Some(number), back, 2_000_000_050, &cancel, &progress, &refusing()).unwrap()
    }

    #[test]
    fn redo_on_an_older_message_is_refused_and_not_lost() {
        let (place, id, numbers) = three_titles("redo-early");
        back(&place);
        back(&place);
        assert_eq!(title(&place, id), "One");
        // "Redo" on the message of the third, the second still taken back (pressed twice)
        for _ in 0..2 {
            let turned = turn_one(&place, numbers[2], false);
            assert_eq!((turned.count, turned.left.len()), (0, 1));
            assert_eq!(turned.left[0].error.code, "changedSince");
            assert_eq!(title(&place, id), "One");
        }
        // the third comes in its turn
        for is in ["Two", "Three"] {
            assert_eq!(again(&place).left.len(), 0);
            assert_eq!(title(&place, id), is);
        }
        assert!(named(&place.data).iter().all(|n| n.done && !n.undone));
        assert_eq!(again(&place).number, None);
    }

    #[test]
    fn undo_on_an_older_message_is_refused_and_not_lost() {
        let (place, id, numbers) = three_titles("undo-early");
        let turned = turn_one(&place, numbers[1], true);
        assert_eq!((turned.count, turned.left.len()), (0, 1));
        assert_eq!(title(&place, id), "Three");
        for was in ["Two", "One", "Mort 0"] {
            assert_eq!(back(&place).left.len(), 0);
            assert_eq!(title(&place, id), was);
        }
        for is in ["One", "Two", "Three"] {
            assert_eq!(again(&place).left.len(), 0);
            assert_eq!(title(&place, id), is);
        }
    }

    #[test]
    fn a_book_changed_since_does_not_hold_back_what_is_done_again() {
        let (place, id, numbers) = three_titles("given-up");
        back(&place);
        back(&place);
        // another program changes the card: neither can be done again any more
        let dir = place.library.join(index::by_id(&place.data, id).unwrap().unwrap().folder);
        let mut card = Card::read(&dir).unwrap();
        card.publisher = Some("Another house".into());
        card.write(&dir).unwrap();
        assert_eq!(turn_one(&place, numbers[2], false).left.len(), 1);
        // each is given up in its turn, and nothing is left to do again
        assert_eq!(again(&place).number, Some(numbers[1]));
        assert_eq!(again(&place).number, Some(numbers[2]));
        assert_eq!(again(&place).number, None);
        assert_eq!(title(&place, id), "One");
    }

    /// What tells a card changed no longer holds the names of its files: a gesture an earlier version
    /// kept, where it does, is taken back and done again all the same; and a card changed since still
    /// is not, by either.
    #[test]
    fn a_gesture_kept_by_an_earlier_version_is_known() {
        for (n, (earlier, changed)) in [(true, false), (true, true), (false, true)].into_iter().enumerate() {
            let (place, ids) = library(&format!("earlier-seen-{n}"), 1);
            let id = ids[0];
            let mut ways = Vec::new();
            edit::update_noted(&place.library, &place.data, id, &edit::Edit { title: "Mortality".into(), ..form(&place, id) }, 1_795_429_800, &mut ways).unwrap();
            let dir = place.library.join(index::by_id(&place.data, id).unwrap().unwrap().folder);
            let mut card = Card::read(&dir).unwrap();
            let Way::Card { seen: kept, .. } = &mut ways[0] else { panic!("{ways:?}") };
            let whole = letters_of(&card::json_bytes(&card).unwrap());
            assert_ne!(*kept, whole);
            if earlier {
                *kept = whole;
            }
            record(&place.data, &place.library, what(Kind::Edit, 1), ways, 1_795_429_800).unwrap();
            if changed {
                card.files[0].size += 1;
                card.write(&dir).unwrap();
            }
            assert_eq!(back(&place).left.iter().map(|left| left.error.code).collect::<Vec<_>>(), if changed { vec!["changedSince"] } else { vec![] });
            let title = || edit::details(&place.library, &place.data, id).unwrap().book.title;
            assert_eq!(title(), if changed { "Mortality" } else { "Mort 0" });
            if !changed {
                assert_eq!(again(&place).count, 1);
                assert_eq!(title(), "Mortality");
            }
        }
    }

    #[test]
    fn a_gesture_taken_back_in_another_library_does_not_stand_in_the_way() {
        let (place, ids) = library("two-libraries", 1);
        let id = ids[0];
        let mut ways = Vec::new();
        edit::update_noted(&place.library, &place.data, id, &edit::Edit { title: "Mortality".into(), ..form(&place, id) }, 1_795_429_800, &mut ways).unwrap();
        record(&place.data, &place.library, what(Kind::Edit, 1), ways, 1_795_429_800).unwrap();
        back(&place);
        // another, taken back since, of a library somewhere else
        let mine = named(&place.data).remove(0);
        let mut other = read_entry(&mine.path).unwrap();
        other.library = library_key(&place.tmp.join("elsewhere"));
        other.back_as += 1;
        write_entry(&place.data, mine.number - 1, &other, None).unwrap();
        assert_eq!(last(&place.data, &place.library, false).unwrap().unwrap().number, mine.number);
        assert_eq!(again(&place).count, 1);
        assert_eq!(edit::details(&place.library, &place.data, id).unwrap().book.title, "Mortality");
    }

    #[test]
    fn a_cover_comes_back_with_its_card() {
        let (place, ids) = library("cover", 1);
        let id = ids[0];
        let before = edit::cover(&place.library, &place.data, id).unwrap();
        let picked = place.tmp.join("picked.png");
        fs::write(&picked, png(60, 90)).unwrap();
        let mut ways = Vec::new();
        edit::set_cover_noted(&place.library, &place.data, id, &picked, 1_795_429_800, &mut ways).unwrap();
        let new = edit::cover(&place.library, &place.data, id).unwrap();
        record(&place.data, &place.library, what(Kind::Cover, 1), ways, 1_795_429_800).unwrap();
        back(&place);
        assert_eq!(edit::cover(&place.library, &place.data, id).unwrap(), before);
        again(&place);
        assert_eq!(edit::cover(&place.library, &place.data, id).unwrap(), new);
    }

    #[test]
    fn a_cover_deleted_goes_to_the_bin_and_comes_back() {
        let (place, ids) = library("cover-deleted", 1);
        let id = ids[0];
        let before = edit::cover(&place.library, &place.data, id).unwrap();
        let mut ways = Vec::new();
        // a disk with no recycle bin: the cover goes to the library's
        let (book, gone) = edit::delete_cover_noted(&place.library, &place.data, id, None, 1_795_429_800, &|_| Err("no bin".into()), &mut ways).unwrap();
        assert_eq!(gone, bin::Gone::LibraryBin);
        assert!(!book.has_cover);
        assert!(edit::own_covers(&place.library, &place.data, id).unwrap().cover.is_none());
        assert_eq!(bin::list(&place.library).unwrap().len(), 1);
        // the reserve was empty, and nothing is put in use without being asked
        assert!(edit::spares(&place.library, &place.data, id).unwrap().is_empty());
        record(&place.data, &place.library, what(Kind::CoverDeleted, 1), ways, 1_795_429_800).unwrap();

        let turned = back(&place);
        assert_eq!((turned.count, turned.left.len()), (1, 0));
        assert!(turned.changed[0].has_cover);
        assert_eq!(edit::cover(&place.library, &place.data, id).unwrap(), before);
        again(&place);
        assert!(edit::own_covers(&place.library, &place.data, id).unwrap().cover.is_none());
        back(&place);
        assert_eq!(edit::cover(&place.library, &place.data, id).unwrap(), before);
    }

    #[test]
    fn a_cover_of_the_reserve_deleted_comes_back_from_either_bin() {
        let (place, ids) = library("spare-deleted", 1);
        let id = ids[0];
        let dir = place.library.join(index::by_id(&place.data, id).unwrap().unwrap().folder);
        let spare = crate::bookfile::to_jpeg(&png(70, 100)).unwrap();
        folder::apply::save_spare(&dir, &spare).unwrap();
        let name = edit::spares(&place.library, &place.data, id).unwrap()[0].name.clone();
        let cover = edit::cover(&place.library, &place.data, id).unwrap();

        // the system's bin, a folder of the test's
        let elsewhere = place.tmp.join("system-bin");
        fs::create_dir_all(&elsewhere).unwrap();
        let take = |path: &Path| fs::rename(path, elsewhere.join("spare")).map_err(|e| e.to_string());
        let restore = |path: &Path| fs::rename(elsewhere.join("spare"), path).map_err(|e| e.to_string());
        let bins = Bins { take: &take, restore: &restore };
        let mut ways = Vec::new();
        let (book, gone) = edit::delete_cover_noted(&place.library, &place.data, id, Some(&name), 1_795_429_800, bins.take, &mut ways).unwrap();
        assert_eq!(gone, bin::Gone::SystemBin);
        assert!(book.has_cover, "the cover in use is not touched");
        assert!(matches!(&ways[0], Way::Spare { entry: None, .. }));
        assert!(edit::spares(&place.library, &place.data, id).unwrap().is_empty());
        record(&place.data, &place.library, what(Kind::CoverDeleted, 1), ways, 1_795_429_800).unwrap();

        let (cancel, progress) = quiet();
        let turned = turn(&place.library, &place.data, None, true, 2_000_000_000, &cancel, &progress, &bins).unwrap();
        assert_eq!((turned.count, turned.left.len()), (1, 0));
        assert_eq!(fs::read(dir.join(&name)).unwrap(), spare);
        assert_eq!(edit::cover(&place.library, &place.data, id).unwrap(), cover);
        // done again with a bin that refuses: into the library's, and back from there
        let turned = again(&place);
        assert_eq!(turned.count, 1);
        assert!(!dir.join(&name).exists());
        assert_eq!(bin::list(&place.library).unwrap().len(), 1);
        back(&place);
        assert_eq!(fs::read(dir.join(&name)).unwrap(), spare);
        assert!(bin::list(&place.library).unwrap().is_empty());
        // a name from outside the reserve is refused
        let mut ways = Vec::new();
        assert!(edit::delete_cover_noted(&place.library, &place.data, id, Some("../../elsewhere.jpg"), 1, bins.take, &mut ways).is_err());
        assert!(ways.is_empty());
    }

    #[test]
    fn refuses_a_card_changed_since_and_says_so() {
        let (place, ids) = library("changed", 1);
        let id = ids[0];
        let mut ways = Vec::new();
        edit::update_noted(&place.library, &place.data, id, &edit::Edit { title: "Mortality".into(), ..form(&place, id) }, 1_795_429_800, &mut ways).unwrap();
        record(&place.data, &place.library, what(Kind::Edit, 1), ways, 1_795_429_800).unwrap();
        // another program (a sync tool, another computer) changes the card since
        let dir = place.library.join(index::by_id(&place.data, id).unwrap().unwrap().folder);
        let mut card = Card::read(&dir).unwrap();
        card.publisher = Some("Another house".into());
        card.write(&dir).unwrap();

        let turned = back(&place);
        assert_eq!(turned.count, 0);
        assert_eq!(turned.left.len(), 1);
        assert_eq!(turned.left[0].error.code, "changedSince");
        let now = edit::details(&place.library, &place.data, id).unwrap();
        assert_eq!((now.book.title.as_str(), now.publisher.as_deref()), ("Mortality", Some("Another house")));
        // left alone for good: nothing more to take back, nothing to do again
        assert!(last(&place.data, &place.library, true).unwrap().is_none());
        assert!(last(&place.data, &place.library, false).unwrap().is_none());
    }

    #[test]
    fn fifty_books_marked_read_come_back_in_one_gesture() {
        let (place, ids) = library("read", 50);
        // one of them was read already, by an e-reader: it is that again once taken back
        let mut ways = Vec::new();
        edit::set_read_noted(&place.library, &place.data, ids[0], true, 1_795_000_000, &mut ways).unwrap();
        let (cancel, progress) = quiet();
        let done = edit::to_each(&place.library, &place.data, &chosen(&place, &ids), ToEach::Read, 1_795_429_800, &cancel, &progress, &|_| Err("no".into()));
        assert_eq!((done.changed.len(), done.ways.len()), (50, 50));
        record(&place.data, &place.library, what(Kind::Read, 50), done.ways, 1_795_429_800).unwrap();

        let told = std::cell::RefCell::new(Vec::new());
        let progress = |done: usize, total: usize| told.borrow_mut().push((done, total));
        let turned = turn(&place.library, &place.data, None, true, 2_000_000_000, &cancel, &progress, &refusing()).unwrap();
        assert_eq!((turned.count, turned.changed.len()), (50, 50));
        assert_eq!(told.borrow().last(), Some(&(50, 50)));
        let read: Vec<bool> = ids.iter().map(|id| edit::details(&place.library, &place.data, *id).unwrap().book.read.as_deref() == Some("read")).collect();
        assert!(read[0], "the book read before stays read");
        assert!(read[1..].iter().all(|r| !r));
        again(&place);
        assert!(ids.iter().all(|id| edit::details(&place.library, &place.data, *id).unwrap().book.read.as_deref() == Some("read")));
    }

    #[test]
    fn stopped_halfway_the_rest_is_taken_back_next() {
        let (place, ids) = library("stop", 4);
        let (cancel, progress) = quiet();
        let done = edit::to_each(&place.library, &place.data, &chosen(&place, &ids), ToEach::Read, 1_795_429_800, &cancel, &progress, &|_| Err("no".into()));
        record(&place.data, &place.library, what(Kind::Read, 4), done.ways, 1_795_429_800).unwrap();
        let stop = |done: usize, _: usize| {
            if done == 2 {
                cancel.store(true, Ordering::SeqCst);
            }
        };
        let turned = turn(&place.library, &place.data, None, true, 2_000_000_000, &cancel, &stop, &refusing()).unwrap();
        assert!(turned.stopped);
        assert_eq!(turned.count, 2);
        let unread = || ids.iter().filter(|id| edit::details(&place.library, &place.data, **id).unwrap().book.read.is_none()).count();
        assert_eq!(unread(), 2);
        cancel.store(false, Ordering::SeqCst);
        assert_eq!(back(&place).count, 2);
        assert_eq!(unread(), 4);
    }

    #[test]
    fn a_book_removed_comes_back_from_the_bin() {
        let (place, ids) = library("bin", 2);
        let titles: Vec<String> = ids.iter().map(|id| edit::details(&place.library, &place.data, *id).unwrap().book.title).collect();
        let (cancel, progress) = quiet();
        let done = edit::to_each(&place.library, &place.data, &chosen(&place, &ids), ToEach::Remove, 1_795_429_800, &cancel, &progress, &|_| Err("no bin".into()));
        assert_eq!(done.removed.len(), 2);
        record(&place.data, &place.library, what(Kind::Remove, 2), done.ways, 1_795_429_800).unwrap();
        assert_eq!(bin::list(&place.library).unwrap().len(), 2);

        let turned = back(&place);
        assert_eq!((turned.count, turned.changed.len()), (2, 2));
        let mut back_titles: Vec<String> = turned.changed.iter().map(|b| b.title.clone()).collect();
        back_titles.sort();
        assert_eq!(back_titles, titles);
        assert!(bin::list(&place.library).unwrap().is_empty());
        // done again: removed again, by their new numbers
        let turned = again(&place);
        assert_eq!(turned.gone.len(), 2);
        assert_eq!(bin::list(&place.library).unwrap().len(), 2);
        assert_eq!(back(&place).count, 2);
    }

    #[test]
    fn a_book_taken_from_the_systems_bin_comes_back() {
        let (place, ids) = library("system-bin", 1);
        let id = ids[0];
        let elsewhere = place.tmp.join("system-bin");
        fs::create_dir_all(&elsewhere).unwrap();
        let take = |dir: &Path| fs::rename(dir, elsewhere.join("book")).map_err(|e| e.to_string());
        let restore = |dir: &Path| fs::rename(elsewhere.join("book"), dir).map_err(|e| e.to_string());
        let bins = Bins { take: &take, restore: &restore };
        let mut ways = Vec::new();
        edit::remove_noted(&place.library, &place.data, id, bins.take, &mut ways).unwrap();
        assert!(matches!(&ways[0], Way::Bin { entry: None, .. }));
        record(&place.data, &place.library, what(Kind::Remove, 1), ways, 1_795_429_800).unwrap();
        let (cancel, progress) = quiet();
        let turned = turn(&place.library, &place.data, None, true, 2_000_000_000, &cancel, &progress, &bins).unwrap();
        assert_eq!(turned.count, 1);
        assert_eq!(turned.changed[0].title, "Mort 0");
    }

    /// Session 75g of the audit: what the system's bin answers is said in the user's language,
    /// each answer by its own sentence (the three were "It could not be taken out of the bin" and
    /// the English of this file).
    #[test]
    fn what_the_systems_bin_answers_has_its_own_sentence() {
        for (answer, code) in [(NOT_IN_SYSTEM_BIN, "notInSystemBin"), (SYSTEM_BIN_CLOSED, "systemBinClosed")] {
            let (place, ids) = library(code, 1);
            let elsewhere = place.tmp.join("system-bin");
            fs::create_dir_all(&elsewhere).unwrap();
            let take = |dir: &Path| fs::rename(dir, elsewhere.join("book")).map_err(|e| e.to_string());
            let restore = |_: &Path| Err(answer.to_string());
            let bins = Bins { take: &take, restore: &restore };
            let mut ways = Vec::new();
            edit::remove_noted(&place.library, &place.data, ids[0], bins.take, &mut ways).unwrap();
            record(&place.data, &place.library, what(Kind::Remove, 1), ways, 1_795_429_800).unwrap();
            let (cancel, progress) = quiet();
            let turned = turn(&place.library, &place.data, None, true, 2_000_000_000, &cancel, &progress, &bins).unwrap();
            assert_eq!((turned.count, turned.left[0].error.code), (0, code));
        }
        let taken = out_of_system_bin(format!("{}{PLACE_TAKEN}", Path::new("Author").join("Title").display()));
        assert_eq!((taken.code, taken.detail), ("binPlaceTaken", Path::new("Author").join("Title").display().to_string()));
        assert_eq!(out_of_system_bin("Access is denied. (os error 5)".into()).code, "notInBin");
    }

    #[test]
    fn books_put_on_a_shelf_come_off_and_only_those() {
        let (place, ids) = library("shelf", 3);
        let shelf = shelves::create(&place.library, &place.data, "Summer", None, &ids[..1], 0).unwrap();
        let before: Vec<String> = shelves::hand_books(&place.library, &shelf.id).unwrap();
        // put on: the first was there already, the two others come
        let uuids: Vec<String> = chosen(&place, &ids).into_iter().map(|c| c.uuid).collect();
        let added: Vec<String> = uuids.iter().filter(|u| !before.contains(u)).cloned().collect();
        shelves::put(&place.library, &place.data, &shelf.id, &ids, true, 1).unwrap();
        let way = Way::Shelf { shelf: shelf.id.clone(), name: "Summer".into(), books: added, on: true };
        record(&place.data, &place.library, what(Kind::ShelfOn, 2), vec![way], 1).unwrap();

        let turned = back(&place);
        assert!(turned.shelves);
        assert_eq!(turned.count, 2);
        assert_eq!(shelves::hand_books(&place.library, &shelf.id).unwrap(), before);
        again(&place);
        assert_eq!(shelves::hand_books(&place.library, &shelf.id).unwrap().len(), 3);
    }

    #[test]
    fn what_is_not_taken_back_is_said_and_passed() {
        let (place, ids) = library("kept", 1);
        let mut ways = Vec::new();
        edit::set_read_noted(&place.library, &place.data, ids[0], true, 1_795_429_800, &mut ways).unwrap();
        record(&place.data, &place.library, what(Kind::Read, 1), ways, 1_795_429_800).unwrap();
        record(&place.data, &place.library, What { kind: Kind::Sent, count: 1, name: "Kobo".into() }, vec![], 1_795_429_900).unwrap();

        let turned = back(&place);
        assert!(turned.kept);
        assert_eq!(turned.what.unwrap().kind, Kind::Sent);
        assert_eq!(edit::details(&place.library, &place.data, ids[0]).unwrap().book.read.as_deref(), Some("read"));
        // the next Ctrl+Z reaches the gesture before it
        assert_eq!(back(&place).count, 1);
        assert!(edit::details(&place.library, &place.data, ids[0]).unwrap().book.read.is_none());
    }

    #[test]
    fn keeps_the_last_fifty_and_a_new_gesture_drops_what_was_taken_back() {
        let (place, _) = library("fifty", 0);
        for n in 0..60 {
            record(&place.data, &place.library, What { kind: Kind::Sent, count: 1, name: format!("{n}") }, vec![], n).unwrap();
        }
        assert_eq!(named(&place.data).len(), KEPT);
        assert_eq!(named(&place.data)[0].number, 11);
        // nothing changed: nothing noted
        assert_eq!(record(&place.data, &place.library, what(Kind::Edit, 1), vec![], 0).unwrap(), None);
        // a gesture of another library is not taken back here
        assert!(last(&place.data, Path::new("elsewhere"), true).unwrap().is_none());
    }

    /// Session 34's change: a tag added and one taken, a series numbered from 1, the publisher.
    fn change() -> edit::Change {
        edit::Change {
            tags_added: vec!["Death".into()],
            tags_removed: vec!["Humour".into()],
            series: Some(edit::SeriesFrom { name: "Discworld: Death".into(), start: 1.0 }),
            publisher: Some("Corgi".into()),
            ..Default::default()
        }
    }

    #[test]
    fn several_books_edited_at_once_come_back_in_one_gesture() {
        let (place, ids) = library("many", 5);
        let before: Vec<edit::Details> = ids.iter().map(|id| edit::details(&place.library, &place.data, *id).unwrap()).collect();
        let (cancel, progress) = quiet();
        let done = edit::edit_each(&place.library, &place.data, &chosen(&place, &ids), &change(), 1_795_429_800, &cancel, &progress);
        assert_eq!((done.changed.len(), done.ways.len(), done.failed.len(), done.stopped), (5, 5, 0, false));
        for (n, id) in ids.iter().enumerate() {
            let d = edit::details(&place.library, &place.data, *id).unwrap();
            assert_eq!(d.book.tags, vec!["Fantasy".to_string(), "Death".to_string()]);
            #[allow(clippy::cast_precision_loss)]
            let number = (n + 1) as f64;
            assert_eq!((d.book.series.as_deref(), d.book.series_index), (Some("Discworld: Death"), Some(number)));
            assert_eq!(d.publisher.as_deref(), Some("Corgi"));
            // the fields left alone are as they were, and one entry of `history/` was kept
            assert_eq!((&d.book.title, &d.book.authors, &d.book.languages, d.book.rating), (&before[n].book.title, &before[n].book.authors, &before[n].book.languages, before[n].book.rating));
            assert_eq!(d.history, before[n].history + 1);
        }
        record(&place.data, &place.library, what(Kind::EditMany, 5), done.ways, 1_795_429_800).unwrap();
        assert_eq!(last(&place.data, &place.library, true).unwrap().map(|l| l.what.kind), Some(Kind::EditMany));

        let turned = back(&place);
        assert_eq!((turned.count, turned.changed.len(), turned.left.len()), (5, 5, 0));
        for (n, id) in ids.iter().enumerate() {
            let d = edit::details(&place.library, &place.data, *id).unwrap();
            assert_eq!((&d.book.tags, &d.book.series, d.book.series_index, &d.publisher), (&before[n].book.tags, &before[n].book.series, before[n].book.series_index, &before[n].publisher));
        }
        assert_eq!(again(&place).count, 5);
        assert!(ids.iter().all(|id| edit::details(&place.library, &place.data, *id).unwrap().publisher.as_deref() == Some("Corgi")));
    }

    /// What another service says of the books read: written, then taken back whole (`readings/`).
    #[test]
    fn readings_brought_are_written_once_and_come_back_in_one_gesture() {
        let (place, ids) = library("readings", 3);
        let card = |id: i64| Card::read(&place.library.join(&edit::details(&place.library, &place.data, id).unwrap().book.path)).unwrap();
        edit::set_read(&place.library, &place.data, ids[2], true, 1_795_429_700).unwrap();
        let before: Vec<Card> = ids.iter().map(|id| card(*id)).collect();
        // by the ISBN alone, which the three cards have: under a title no book has
        let by_isbn = place.tmp.join("by-isbn.csv");
        fs::write(&by_isbn, "ISBN;Titre;Auteur;Statut\n9780552131063;Mortimer;Quelqu'un;Lu\n").unwrap();
        let found = crate::folder::readings::look(&place.library, &place.data, &by_isbn, None, 1_795_429_800, &|_, _| {}).unwrap().found;
        assert_eq!(found.iter().map(|f| (f.id, f.by)).collect::<Vec<_>>(), [(ids[0], crate::folder::readings::By::Isbn), (ids[1], crate::folder::readings::By::Isbn)]);
        // the file names the books by title
        let mut text = "ISBN;Titre;Auteur;Statut;Note\n".to_string();
        for (at, of) in before.iter().enumerate() {
            text.push_str(&format!(";{};{};{};{}\n", of.title, of.authors[0], ["Lu", "En cours", "En cours"][at], ["0.0", "3.5", "0.0"][at]));
        }
        let file = place.tmp.join("Biblio_export.csv");
        fs::write(&file, text).unwrap();
        let look = crate::folder::readings::look(&place.library, &place.data, &file, None, 1_795_429_800, &|_, _| {}).unwrap();
        // (the third is read already: being read says nothing new)
        assert_eq!((look.lines, look.same, look.missing.len()), (3, 1, 0));
        assert_eq!(look.found.iter().map(|f| (f.id, f.rating, f.sure)).collect::<Vec<_>>(), [(ids[0], None, true), (ids[1], Some(3.5), true)]);

        let chosen = |id: i64, status: Option<&'static str>, rating: Option<f64>| (edit::Chosen { id, uuid: card(id).id }, edit::Brought { status, rating, ..Default::default() });
        let books = [chosen(ids[0], Some("read"), None), chosen(ids[1], Some("reading"), Some(3.5)), chosen(ids[2], Some("reading"), None)];
        let (cancel, progress) = quiet();
        let done = edit::bring_each(&place.library, &place.data, &books, "Babelio", 1_795_429_800, &cancel, &progress);
        assert_eq!((done.changed.len(), done.ways.len(), done.failed.len()), (2, 2, 0));
        let said = |id: i64| card(id).reading.map(|r| (r.status, r.date, r.source));
        assert_eq!(said(ids[0]), Some(("read".into(), None, Some("Babelio".into()))));
        assert_eq!((said(ids[1]).map(|r| r.0), card(ids[1]).rating), (Some("reading".into()), Some(3.5)));
        assert_eq!(card(ids[2]), before[2]);
        // the same file again: nothing new
        assert_eq!(crate::folder::readings::look(&place.library, &place.data, &file, None, 1_795_429_800, &|_, _| {}).unwrap().found, []);

        record(&place.data, &place.library, What { kind: Kind::Readings, count: 2, name: String::new() }, done.ways, 1_795_429_800).unwrap();
        let turned = back(&place);
        assert_eq!((turned.count, turned.left.len()), (2, 0));
        for (id, was) in ids.iter().zip(&before) {
            assert_eq!((card(*id).reading, card(*id).rating), (was.reading.clone(), was.rating));
        }
    }

    /// What Goodreads' file says beside: the day a book was finished, one given up, those to read.
    #[test]
    fn days_books_set_aside_and_books_to_read_are_brought_and_come_back() {
        let (place, ids) = library("readings-marks", 5);
        let card = |id: i64| Card::read(&place.library.join(&edit::details(&place.library, &place.data, id).unwrap().book.path)).unwrap();
        let wanted = || shelves::hand_books(&place.library, shelves::TO_READ).unwrap();
        let uuids: Vec<String> = ids.iter().map(|id| card(*id).id).collect();
        // the second is on "To read", between two others; the fifth is begun
        shelves::put(&place.library, &place.data, shelves::TO_READ, &[ids[4], ids[1]], true, 1_795_429_700).unwrap();
        edit::mark_reading(&place.library, &place.data, ids[4], 30, 1_795_429_700).unwrap();
        let (before, shelf) = (ids.iter().map(|id| card(*id)).collect::<Vec<_>>(), wanted());
        let mut text = "Title,Author,My Rating,Date Read,Exclusive Shelf\n".to_string();
        // (in the order of the file: the fourth is to be read before the third)
        for (at, stars, day, mark) in [(1, "4", "2026/03/14", "read"), (0, "0", "", "did-not-finish"), (3, "0", "", "to-read"), (2, "3", "", "to-read"), (4, "0", "", "to-read")] {
            text.push_str(&format!("{},{},{stars},{day},{mark}\n", before[at].title, before[at].authors[0]));
        }
        let file = place.tmp.join("goodreads_library_export.csv");
        fs::write(&file, text).unwrap();
        let look = || crate::folder::readings::look(&place.library, &place.data, &file, None, 1_795_429_800, &|_, _| {}).unwrap();
        let seen = look();
        assert_eq!((seen.kind.name(), seen.found.iter().map(|f| f.id).collect::<Vec<_>>(), seen.same), ("Goodreads", vec![ids[1], ids[0], ids[3], ids[2]], 1));

        // as the window sends them back; the fifth too, were it begun since it was shown
        let brought = |f: &crate::folder::readings::Found| edit::Brought { status: f.status.map(|_| "read"), rating: f.rating, finished: f.finished.clone(), to_read: f.to_read, aside: f.aside };
        let mut books: Vec<_> = seen.found.iter().map(|f| (edit::Chosen { id: f.id, uuid: f.uuid.clone() }, brought(f))).collect();
        books.push((edit::Chosen { id: ids[4], uuid: uuids[4].clone() }, edit::Brought { to_read: true, ..Default::default() }));
        let (cancel, progress) = quiet();
        let done = edit::bring_each(&place.library, &place.data, &books, "Goodreads", 1_795_429_800, &cancel, &progress);
        assert_eq!((done.changed.len(), done.failed.len(), Way::books_of(&done.ways)), (4, 0, 4));
        let read = card(ids[1]);
        assert_eq!(read.reading, Some(Reading { status: "read".into(), percent: None, date: Some("2026-03-14T12:00:00Z".into()), source: Some("Goodreads".into()) }));
        assert_eq!((read.finished.as_slice(), read.rating), (&["2026-03-14".to_string()][..], Some(4.0)));
        assert!(card(ids[0]).aside.is_some() && card(ids[0]).reading.is_none());
        assert_eq!((card(ids[2]).rating, card(ids[2]).reading, card(ids[3])), (Some(3.0), None, before[3].clone()));
        // the one read left the shelf, those to read are after the others, in the file's order
        let after = vec![uuids[4].clone(), uuids[3].clone(), uuids[2].clone()];
        assert_eq!(wanted(), after);
        assert_eq!((look().found, look().same), (vec![], 5), "nothing new the second time");

        record(&place.data, &place.library, what(Kind::Readings, 4), done.ways, 1_795_429_800).unwrap();
        let turned = back(&place);
        assert_eq!((turned.left.len(), turned.shelves), (0, true));
        for (id, was) in ids.iter().zip(&before) {
            assert_eq!(card(*id), *was);
        }
        assert_eq!(wanted(), shelf);
        assert!(again(&place).left.is_empty());
        assert_eq!((card(ids[1]).finished, card(ids[0]).aside.is_some()), (read.finished, true));
        assert_eq!(wanted().iter().collect::<HashSet<_>>(), after.iter().collect::<HashSet<_>>());
    }

    /// A day of long ago is no reason to leave "To read", nor to stop reading a book begun again; and
    /// one begun while the others were written is not put on the shelf.
    #[test]
    fn an_old_reading_leaves_a_book_to_read_again_where_it_is() {
        let (place, ids) = library("readings-again", 3);
        let card = |id: i64| Card::read(&place.library.join(&edit::details(&place.library, &place.data, id).unwrap().book.path)).unwrap();
        let wanted = || shelves::hand_books(&place.library, shelves::TO_READ).unwrap();
        crate::folder::marks::set_read(&place.library, &place.data, ids[0], true, None, 1_795_429_700, &mut Vec::new()).unwrap();
        shelves::put(&place.library, &place.data, shelves::TO_READ, &[ids[0]], true, 1_795_429_700).unwrap();
        edit::mark_reading(&place.library, &place.data, ids[1], 40, 1_795_429_700).unwrap();
        let (shelf, reading) = (wanted(), card(ids[1]).reading);
        let lines = [0, 1].map(|at| format!("{},{},0,2015/03/14,read\n", card(ids[at]).title, card(ids[at]).authors[0])).concat();
        let file = place.tmp.join("goodreads_library_export.csv");
        fs::write(&file, format!("Title,Author,My Rating,Date Read,Exclusive Shelf\n{lines}")).unwrap();
        let seen = crate::folder::readings::look(&place.library, &place.data, &file, None, 1_795_429_800, &|_, _| {}).unwrap();
        assert_eq!(seen.found.iter().map(|f| (f.status, f.finished.join(" "), f.sure)).collect::<Vec<_>>(), [(None, "2015-03-14".into(), true), (None, "2015-03-14".into(), true)]);

        let brought = edit::Brought { finished: vec!["2015-03-14".into()], ..Default::default() };
        let mut books: Vec<_> = seen.found.iter().map(|f| (edit::Chosen { id: f.id, uuid: f.uuid.clone() }, brought.clone())).collect();
        books.insert(0, (edit::Chosen { id: ids[2], uuid: card(ids[2]).id }, edit::Brought { to_read: true, ..Default::default() }));
        let (cancel, _) = quiet();
        // the third is begun in the reader once its turn has passed
        let done = edit::bring_each(&place.library, &place.data, &books, "Goodreads", 1_795_429_800, &cancel, &|done, _| {
            if done == 2 {
                edit::mark_reading(&place.library, &place.data, ids[2], 5, 1_795_429_800).unwrap();
            }
        });
        assert_eq!((done.failed.len(), done.ways.len()), (0, 2));
        assert_eq!(wanted(), shelf, "the first keeps its place, the third is not put there");
        assert_eq!((card(ids[1]).reading, card(ids[1]).finished), (reading.clone(), vec!["2015-03-14".to_string()]));

        record(&place.data, &place.library, what(Kind::Readings, 2), done.ways, 1_795_429_800).unwrap();
        assert!(back(&place).left.is_empty());
        assert_eq!((card(ids[0]).finished, card(ids[1]).finished, card(ids[1]).reading), (vec![], vec![], reading));
    }

    /// A rating brought in is no change of title: the folder and the files keep the names they have,
    /// when it is written, taken back and done again.
    #[test]
    fn a_rating_brought_renames_nothing() {
        let (place, ids) = library("readings-names", 1);
        let id = ids[0];
        let folder = || index::by_id(&place.data, id).unwrap().unwrap().folder;
        // names Armarius would not give: calibre's number on the folder, a file named by its owner
        let from = folder();
        let numbered = format!("{from} (901)");
        let uuid = edit::details(&place.library, &place.data, id).unwrap().book.uuid.unwrap();
        names::move_book(&place.library, &place.data, id, &uuid, &from, &numbered).unwrap();
        {
            let (_, mut open) = Open::book(&place.library, &place.data, id).unwrap();
            fs::rename(open.dir.join(&open.card.files[0].name), open.dir.join("my own name.epub")).unwrap();
            open.write(|card| card.files[0].name = "my own name.epub".into()).unwrap();
        }
        index::refresh(&place.library, &place.data, id, &numbered).unwrap();
        let card = || Card::read(&place.library.join(folder())).unwrap();
        let named = || (folder(), card().files[0].name.clone(), place.library.join(folder()).join("my own name.epub").is_file());
        let as_it_was = (numbered.clone(), "my own name.epub".to_string(), true);
        assert_eq!(named(), as_it_was);
        let before = card();

        let books = [(chosen(&place, &ids).remove(0), edit::Brought { status: Some("read"), rating: Some(3.5), ..Default::default() })];
        let (cancel, progress) = quiet();
        let done = edit::bring_each(&place.library, &place.data, &books, "Babelio", 1_795_429_800, &cancel, &progress);
        assert_eq!((done.changed.len(), done.ways.len(), done.failed.len()), (1, 1, 0));
        assert_eq!((card().rating, card().reading.map(|r| r.status)), (Some(3.5), Some("read".into())));
        assert_eq!(named(), as_it_was, "brought");

        record(&place.data, &place.library, what(Kind::Readings, 1), done.ways, 1_795_429_800).unwrap();
        assert_eq!(back(&place).count, 1);
        assert_eq!(named(), as_it_was, "taken back");
        assert_eq!(card(), before);
        assert_eq!(again(&place).count, 1);
        assert_eq!((card().rating, card().reading.map(|r| r.status)), (Some(3.5), Some("read".into())));
        assert_eq!(named(), as_it_was, "done again");
        assert_eq!(back(&place).count, 1);
        assert_eq!(card(), before);
    }

    /// A rating brought in has its entry in `history/`: the book's page takes it back by itself,
    /// the gesture noted or not (a cut), and leaves the edit made before it.
    #[test]
    fn a_rating_brought_is_taken_back_apart_from_the_edit_before_it() {
        let (place, ids) = library("readings-older", 1);
        let id = ids[0];
        let details = || edit::details(&place.library, &place.data, id).unwrap();
        let bring = || {
            let books = [(chosen(&place, &ids).remove(0), edit::Brought { status: Some("read"), rating: Some(3.5), ..Default::default() })];
            let (cancel, progress) = quiet();
            edit::bring_each(&place.library, &place.data, &books, "Babelio", 1_795_429_900, &cancel, &progress).ways
        };
        edit::update(&place.library, &place.data, id, &edit::Edit { publisher: Some("Corgi".into()), ..form(&place, id) }, 1_795_429_800).unwrap();
        let older = details().history;
        // taken back on the book's page: the rating first, then the edit
        bring();
        assert_eq!(details().history, older + 1);
        edit::undo(&place.library, &place.data, id).unwrap();
        assert_eq!((details().book.rating, details().book.read, details().publisher.as_deref()), (None, None, Some("Corgi")));
        // by Ctrl+Z, and done again: one entry each time, never one more
        record(&place.data, &place.library, what(Kind::Readings, 1), bring(), 1_795_429_900).unwrap();
        for _ in 0..2 {
            assert_eq!(back(&place).count, 1);
            assert_eq!((details().book.rating, details().history), (None, older + 1));
            assert_eq!(again(&place).count, 1);
            assert_eq!((details().book.rating.is_some(), details().history), (true, older + 1));
        }
    }

    /// Another computer rates the book while Ctrl+Z is under way: its stars stay, and only the mark
    /// the gesture gave goes.
    #[test]
    fn taking_back_leaves_what_another_computer_writes_meanwhile() {
        let (place, ids) = library("readings-back-meanwhile", 1);
        let (_, mut open) = Open::book(&place.library, &place.data, ids[0]).unwrap();
        let brought = edit::Brought { status: Some("read"), rating: Some(4.5), ..Default::default() };
        let Some(Way::Reading { back, back_changed, rated, marks, .. }) = edit::bring(&mut open, ids[0], &brought, "Babelio", 1_795_429_800).unwrap() else { panic!("a mark") };
        let mut other = open.card.clone();
        other.rating = Some(1.0);
        other.write(&open.dir).unwrap();
        mark_back(&mut open, ids[0], &back, &back_changed, marks.as_deref(), rated.as_ref(), false, Turning { in_turn: true, cut: false, doing: None }, 1_795_429_900).unwrap();
        assert_eq!((open.card.reading.clone(), open.card.rating), (None, Some(1.0)));
    }

    /// Another computer writes the card between its reading and its writing here: what it wrote is
    /// not this gesture's, and Ctrl+Z leaves it.
    #[test]
    fn what_another_computer_wrote_meanwhile_is_not_taken_back() {
        let theirs = |status: &str| Some(Reading { status: status.into(), percent: None, date: Some("2026-12-01T00:00:00Z".into()), source: None });
        // it marked the book read: there is nothing left to write, so nothing to take back
        let (place, ids) = library("readings-meanwhile", 1);
        let (_, mut open) = Open::book(&place.library, &place.data, ids[0]).unwrap();
        let mut other = open.card.clone();
        other.reading = theirs("read");
        other.write(&open.dir).unwrap();
        let brought = edit::Brought { status: Some("read"), rating: None, ..Default::default() };
        assert_eq!(edit::bring(&mut open, ids[0], &brought, "Babelio", 1_795_429_800).unwrap(), None);
        assert_eq!(open.card.reading, theirs("read"));
        drop(open);

        // it began the book and rated it: the mark goes forward, and comes back to theirs
        let (place, ids) = library("readings-meanwhile-begun", 1);
        let (_, mut open) = Open::book(&place.library, &place.data, ids[0]).unwrap();
        let dir = open.dir.clone();
        let mut other = open.card.clone();
        other.reading = theirs("reading");
        other.rating = Some(2.0);
        other.write(&dir).unwrap();
        let brought = edit::Brought { status: Some("read"), rating: Some(4.5), ..Default::default() };
        let way = edit::bring(&mut open, ids[0], &brought, "Babelio", 1_795_429_800).unwrap().unwrap();
        assert_eq!((open.card.reading.as_ref().map(|r| r.status.as_str()), open.card.rating), (Some("read"), Some(2.0)));
        drop(open);
        record(&place.data, &place.library, what(Kind::Readings, 1), vec![way], 1_795_429_800).unwrap();
        assert_eq!(back(&place).count, 1);
        assert_eq!(Card::read(&dir).unwrap(), other);
    }

    #[test]
    fn a_tag_renamed_and_two_made_one_come_back_in_one_gesture() {
        let (place, ids) = library("tag-renamed", 4);
        let tags = |id: i64| edit::details(&place.library, &place.data, id).unwrap().book.tags;
        // (one book has its tags the other way round, one has another tag besides)
        let mut ways = Vec::new();
        edit::update_noted(&place.library, &place.data, ids[0], &edit::Edit { tags: vec!["Humour".into(), "Fantasy".into()], ..form(&place, ids[0]) }, 1_795_429_800, &mut ways).unwrap();
        edit::update_noted(&place.library, &place.data, ids[3], &edit::Edit { tags: vec!["Fantasy".into(), "Death".into()], ..form(&place, ids[3]) }, 1_795_429_800, &mut ways).unwrap();
        let before: Vec<Vec<String>> = ids.iter().map(|id| tags(*id)).collect();
        assert_eq!(before, [vec!["Humour", "Fantasy"], vec!["Fantasy", "Humour"], vec!["Fantasy", "Humour"], vec!["Fantasy", "Death"]]);
        let (cancel, progress) = quiet();

        // renamed: said first, then each book given the new name in the old one's place
        assert_eq!(edit::tag_renaming(&place.data, "Humour", " Comedy ").unwrap(), edit::TagRenaming { books: 3, joins: 0 });
        let done = edit::rename_tag(&place.library, &place.data, "Humour", "Comedy", 1_795_429_800, &cancel, &progress).unwrap();
        assert_eq!((done.changed.len(), done.ways.len(), done.failed.len(), done.stopped), (3, 3, 0, false));
        assert_eq!(ids.iter().map(|id| tags(*id)).collect::<Vec<_>>(), [vec!["Comedy", "Fantasy"], vec!["Fantasy", "Comedy"], vec!["Fantasy", "Comedy"], vec!["Fantasy", "Death"]]);
        assert_eq!((find::tag_count(&place.data, "Humour").unwrap(), find::tag_count(&place.data, "Comedy").unwrap()), (0, 3));
        record(&place.data, &place.library, What { kind: Kind::TagRenamed, count: 3, name: "Comedy".into() }, done.ways, 1_795_429_800).unwrap();
        // one Ctrl+Z takes it all back
        let turned = back(&place);
        assert_eq!((turned.count, turned.left.len(), turned.what.map(|w| w.kind)), (3, 0, Some(Kind::TagRenamed)));
        assert_eq!(ids.iter().map(|id| tags(*id)).collect::<Vec<_>>(), before);

        // made one: "Humour" renamed "Fantasy", which every book has already: each only loses "Humour"
        assert_eq!(edit::tag_renaming(&place.data, "Humour", "Fantasy").unwrap(), edit::TagRenaming { books: 3, joins: 4 });
        let done = edit::rename_tag(&place.library, &place.data, "Humour", "Fantasy", 1_795_429_800, &cancel, &progress).unwrap();
        assert_eq!(done.changed.len(), 3);
        assert!(ids[..3].iter().all(|id| tags(*id) == ["Fantasy"]));
        assert_eq!((find::tag_count(&place.data, "Humour").unwrap(), find::tag_count(&place.data, "Fantasy").unwrap()), (0, 4));
        record(&place.data, &place.library, What { kind: Kind::TagRenamed, count: 3, name: "Fantasy".into() }, done.ways, 1_795_429_800).unwrap();
        assert_eq!(back(&place).count, 3);
        assert_eq!(ids.iter().map(|id| tags(*id)).collect::<Vec<_>>(), before);
        assert_eq!(find::tag_count(&place.data, "Humour").unwrap(), 3);

        // no name, or the same one: nothing to do, and nothing written
        for (from, to) in [("Humour", "  "), ("Humour", " Humour ")] {
            assert!(edit::tag_renaming(&place.data, from, to).is_err());
            assert!(edit::rename_tag(&place.library, &place.data, from, to, 1_795_429_800, &cancel, &progress).is_err());
        }
        // a tag no book has: no book written
        assert_eq!(edit::rename_tag(&place.library, &place.data, "Nothing", "Something", 1_795_429_800, &cancel, &progress).unwrap().ways.len(), 0);
    }

    /// `window-run pages` (session 45, the audit): five books edited at once, taken back, done
    /// again and taken back, then a tag of every book renamed: the five were left with the old tag.
    #[test]
    fn a_tag_renamed_after_an_edit_taken_back_reaches_every_book() {
        let (place, ids) = library("renamed-after-undo", 6);
        let (cancel, progress) = quiet();
        let five = chosen(&place, &ids[1..]);
        let added = edit::Change { tags_added: vec!["run-forty".into()], ..Default::default() };
        let done = edit::edit_each(&place.library, &place.data, &five, &added, 1_795_429_800, &cancel, &progress);
        assert_eq!((done.changed.len(), done.failed.len()), (5, 0));
        record(&place.data, &place.library, what(Kind::EditMany, 5), done.ways, 1_795_429_800).unwrap();
        assert_eq!(back(&place).count, 5);
        assert_eq!(again(&place).count, 5);
        assert_eq!(back(&place).count, 5);
        assert_eq!(find::tag_count(&place.data, "run-forty").unwrap(), 0);

        assert_eq!(edit::tag_renaming(&place.data, "Humour", "Comedy").unwrap().books, 6);
        let done = edit::rename_tag(&place.library, &place.data, "Humour", "Comedy", 2_000_000_200, &cancel, &progress).unwrap();
        let failed: Vec<String> = done.failed.iter().map(|f| format!("{}: {:?}", f.id, f.error)).collect();
        assert_eq!((done.changed.len(), failed), (6, Vec::<String>::new()));
        assert_eq!((find::tag_count(&place.data, "Humour").unwrap(), find::tag_count(&place.data, "Comedy").unwrap()), (0, 6));
    }

    #[test]
    fn a_folder_numbered_by_calibre_gets_its_number_back() {
        let (place, ids) = library("calibre-number", 3);
        let folder = |id: i64| index::by_id(&place.data, id).unwrap().unwrap().folder;
        // the folders numbered as calibre numbers them: `Title (901)`
        let mut numbered = Vec::new();
        for (n, id) in ids.iter().enumerate() {
            let from = folder(*id);
            let to = format!("{from} ({})", 901 + n);
            let uuid = edit::details(&place.library, &place.data, *id).unwrap().book.uuid.unwrap();
            names::move_book(&place.library, &place.data, *id, &uuid, &from, &to).unwrap();
            numbered.push(to);
        }
        let (cancel, progress) = quiet();

        // a tag renamed writes every card, and takes calibre's number away from each folder…
        let done = edit::rename_tag(&place.library, &place.data, "Humour", "Comedy", 1_795_429_800, &cancel, &progress).unwrap();
        assert_eq!(done.changed.len(), 3);
        let unnumbered: Vec<String> = ids.iter().map(|id| folder(*id)).collect();
        assert!(unnumbered.iter().zip(&numbered).all(|(now, then)| now != then && !now.contains("(90")));
        record(&place.data, &place.library, what(Kind::TagRenamed, 3), done.ways, 1_795_429_800).unwrap();

        // … and Ctrl+Z gives it back, the index and the disk alike; Ctrl+Shift+Z takes it again
        assert_eq!(back(&place).count, 3);
        assert_eq!(ids.iter().map(|id| folder(*id)).collect::<Vec<_>>(), numbered);
        assert!(numbered.iter().all(|f| place.library.join(f).join(card::CARD_FILE).is_file()));
        assert!(unnumbered.iter().all(|f| !place.library.join(f).exists()));
        assert_eq!(again(&place).count, 3);
        assert_eq!(ids.iter().map(|id| folder(*id)).collect::<Vec<_>>(), unnumbered);
        assert_eq!(back(&place).count, 3);
        assert_eq!(ids.iter().map(|id| folder(*id)).collect::<Vec<_>>(), numbered);

        // an edit by hand of one book: the same; its name taken meanwhile, it is named by its card
        let id = ids[0];
        let mut ways = Vec::new();
        edit::update_noted(&place.library, &place.data, id, &edit::Edit { tags: vec!["Death".into()], ..form(&place, id) }, 1_795_429_900, &mut ways).unwrap();
        record(&place.data, &place.library, what(Kind::Edit, 1), ways, 1_795_429_900).unwrap();
        let edited = folder(id);
        fs::create_dir_all(place.library.join(&numbered[0])).unwrap();
        assert_eq!(back(&place).count, 1);
        assert_eq!(folder(id), edited);
        assert!(edit::details(&place.library, &place.data, id).unwrap().book.tags.iter().all(|t| t != "Death"));
    }

    #[test]
    fn several_books_edited_stopped_halfway_the_half_done_is_taken_back() {
        let (place, ids) = library("many-stop", 6);
        let tagged = || ids.iter().filter(|id| edit::details(&place.library, &place.data, **id).unwrap().book.tags.contains(&"Death".to_string())).count();
        let cancel = AtomicBool::new(false);
        let stop = |done: usize, _: usize| {
            if done == 3 {
                cancel.store(true, Ordering::SeqCst);
            }
        };
        let done = edit::edit_each(&place.library, &place.data, &chosen(&place, &ids), &change(), 1_795_429_800, &cancel, &stop);
        // stopped between two books: three written, three not touched
        assert!(done.stopped);
        assert_eq!((done.changed.len(), done.ways.len()), (3, 3));
        assert_eq!(tagged(), 3);
        record(&place.data, &place.library, what(Kind::EditMany, 3), done.ways, 1_795_429_800).unwrap();
        // one Ctrl+Z takes back the half done, and nothing else
        let turned = back(&place);
        assert_eq!((turned.count, turned.left.len(), turned.stopped), (3, 0, false));
        assert_eq!(tagged(), 0);
        assert!(ids.iter().all(|id| edit::details(&place.library, &place.data, *id).unwrap().publisher.as_deref() == Some("Gollancz")));
        assert!(last(&place.data, &place.library, true).unwrap().is_none());
    }

    #[test]
    fn a_field_left_alone_is_not_written() {
        let (place, ids) = library("many-alone", 2);
        let before = edit::details(&place.library, &place.data, ids[0]).unwrap();
        let rated = edit::Change { rating: Some(4.0), ..Default::default() };
        let (cancel, progress) = quiet();
        let done = edit::edit_each(&place.library, &place.data, &chosen(&place, &ids), &rated, 1_795_429_800, &cancel, &progress);
        assert_eq!(done.ways.len(), 2);
        let after = edit::details(&place.library, &place.data, ids[0]).unwrap();
        assert_eq!(after.book.rating, Some(8), "four stars, as the index counts them");
        assert_eq!((&after.book.tags, &after.book.series, &after.publisher, &after.book.languages), (&before.book.tags, &before.book.series, &before.publisher, &before.book.languages));
        let dir = place.library.join(index::by_id(&place.data, ids[0]).unwrap().unwrap().folder);
        let card = Card::read(&dir).unwrap();
        assert!(card.changed.contains_key("rating") && !card.changed.contains_key("tags") && !card.changed.contains_key("publisher"));
        // a book that has the change already is not written again, and gives no way back
        let done = edit::edit_each(&place.library, &place.data, &chosen(&place, &ids), &rated, 1_795_429_900, &cancel, &progress);
        assert_eq!((done.changed.len(), done.ways.len(), done.failed.len()), (0, 0, 0));
        assert_eq!(edit::details(&place.library, &place.data, ids[0]).unwrap().history, after.history);
        // a series taken away, and authors left empty, which is not written
        let out = edit::Change { series: Some(edit::SeriesFrom { name: " ".into(), start: 1.0 }), authors: Some(vec![String::new()]), ..Default::default() };
        edit::edit_each(&place.library, &place.data, &chosen(&place, &ids), &out, 1_795_430_000, &cancel, &progress);
        let d = edit::details(&place.library, &place.data, ids[1]).unwrap();
        assert_eq!((d.book.series, d.book.authors), (None, before.book.authors.clone()));
    }

    /// The review of 2026-12-28: a `cover.jpg` put in the folder by hand, which the card does not
    /// name, went away with a title taken back. One the gesture itself gave still does.
    #[test]
    fn a_title_taken_back_leaves_a_cover_its_card_does_not_name() {
        let (place, ids) = library("cover-unnamed", 1);
        let id = ids[0];
        let dir = || place.library.join(index::by_id(&place.data, id).unwrap().unwrap().folder);
        let mut card = Card::read(&dir()).unwrap();
        card.cover = None;
        card.write(&dir()).unwrap();
        let cover = fs::read(dir().join(COVER_FILE)).unwrap();
        let there = || fs::read(dir().join(COVER_FILE)).ok();
        let gesture = |kind: Kind, ways: Vec<Way>| {
            record(&place.data, &place.library, what(kind, 1), ways, 1_795_429_800).unwrap();
        };
        let mut ways = Vec::new();
        edit::update_noted(&place.library, &place.data, id, &edit::Edit { title: "Mortality".into(), ..form(&place, id) }, 1_795_429_800, &mut ways).unwrap();
        gesture(Kind::Edit, ways);
        for turned in [back(&place), again(&place), back(&place)] {
            assert_eq!((turned.count, turned.left.len()), (1, 0));
            assert!(there().as_ref() == Some(&cover), "the cover put there by hand is gone");
        }

        // that very cover deleted, put back, deleted again
        let mut ways = Vec::new();
        edit::delete_cover_noted(&place.library, &place.data, id, None, 1_795_430_000, &|_| Err("no bin".into()), &mut ways).unwrap();
        gesture(Kind::CoverDeleted, ways);
        assert_eq!(there(), None);
        for expected in [Some(&cover), None, Some(&cover)] {
            let turned = if expected.is_some() { back(&place) } else { again(&place) };
            assert!(turned.count == 1 && there().as_ref() == expected, "deleted: {}", expected.is_none());
        }

        // a first cover given by hand goes with its gesture, and comes back with it
        fs::remove_file(dir().join(COVER_FILE)).unwrap();
        let picture = place.tmp.join("mine.png");
        fs::write(&picture, png(90, 130)).unwrap();
        let mut ways = Vec::new();
        edit::set_cover_noted(&place.library, &place.data, id, &picture, 1_795_430_100, &mut ways).unwrap();
        gesture(Kind::Cover, ways);
        let mine = there();
        assert!(mine.is_some());
        assert!(back(&place).count == 1 && there().is_none());
        assert!(again(&place).count == 1 && there() == mine);
    }
}
