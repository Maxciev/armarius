//! Two versions of one thing, left apart by a sync tool, put together without asking
//! (EVERYWHERE.md, decisions 2 to 4).
//!
//! Two computers change one file before the tool carried either change to the other: the tool
//! keeps one under the file's name and leaves the other beside it (`book (conflicted copy).json`).
//! The two are put together here:
//!
//! - a card, field by field, each from the computer that changed it. Which one did is **proven**,
//!   not guessed ([`Past`]): every change of a field keeps the card as it was in `history/`, under
//!   the moment the field is dated by, so that the values a field had can be followed back, one by
//!   one, to the one both computers had. A field both changed, or one nothing proves, leaves the
//!   whole copy for the user ("My library", `found.rs`);
//! - inside a field, where there is no doubt: tags added and removed, the days finished, the
//!   reading, aside;
//! - a book's notes (`notes::merged`), a shelf, the fields of one's own, the goals, what is
//!   remembered of an e-reader: entry by entry, the later change.
//!
//! **Two folders of one book are not.** A change of title or of author gives the book's folder
//! another name on one computer, and the other's card may be left alone in a folder of the old name.
//! A folder left so and a folder still coming, its card before its book, cannot be told apart from
//! what the disk holds: the one that was coming went to the bin, and the book had no card (two
//! readings, 2026-12-29). They stay the user's, shown in "My library".
//!
//! In this order: the two versions are in `history/`, the one put together is written if the file
//! is still as it was read, and only then the copy goes to the bin. A cut anywhere leaves both,
//! and the next pass does the same again. Every date written is one the two versions had, never
//! the present: two computers that each put the same two together write the same file.

use super::card::{self, CARD_FILE, COVER_FILE, Card, Open};
use super::found::Side;
use super::index::{self, Changed};
use super::notes::{self, NOTES_FILE};
use super::undo::{self, Way};
use super::{bin, cut_point, edit, fields, goals, lock, marks, shelves};
use crate::device::shelf as readers;
use crate::error::{AppError, AppResult};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

type Fields = Map<String, Value>;
type Bin<'a> = &'a dyn Fn(&Path) -> Result<(), String>;

const OWN: &str = ".armarius";
const SHELVES: &str = ".armarius/shelves";
/// Where the two versions of one of the library's own small files are kept.
const OWN_HISTORY: &str = ".armarius/history";
/// How many files are kept there.
const OWN_KEPT: usize = 60;
/// How many times two versions are put together again when one changed meanwhile.
const TRIES: usize = 3;

// ---------------------------------------------------------------- What each side changed

/// What a card says of a field: its value, and when it changed.
type Said<'a> = (Option<&'a Value>, Option<&'a str>);

fn said<'a>(card: &'a Fields, field: &str) -> Said<'a> {
    (card.get(field), super::found::when_changed(card, field))
}

struct Entry {
    /// The moment it was kept, as the stamps write it (`20261201T100000Z`).
    at: String,
    /// One of two versions kept before they were put together.
    version: bool,
    card: Fields,
}

/// The earlier versions of a card, from the book's `history/`, the oldest first.
pub(super) struct Past {
    entries: Vec<Entry>,
}

/// Which side changed a field where the two differ.
#[derive(Debug, PartialEq)]
pub(super) enum Who<'a> {
    One(Side),
    /// Both did, from this value.
    Both(Option<&'a Value>),
    /// Nothing proves it.
    Unknown,
}

impl Past {
    /// The earlier versions of the book `id` kept in its folder.
    pub(super) fn of(dir: &Path, id: &Value) -> Past {
        let mut entries: Vec<Entry> = card::history(dir)
            .into_iter()
            .filter_map(|entry| {
                let card = super::found::card_fields(&fs::read(&entry.card).ok()?)?;
                let at = entry.stamp.split('-').next().unwrap_or_default().to_string();
                (card.get("id") == Some(id)).then(|| Entry { at, version: card::is_a_version(&entry.stamp), card })
            })
            .collect();
        entries.sort_by(|a, b| a.at.cmp(&b.at));
        Past { entries }
    }

    /// What a field said, from the card now back to the first version kept, and the entries that
    /// say so: a change made at a moment kept the card as it was before under that moment.
    fn line<'a>(&'a self, card: &'a Fields, field: &str) -> (Vec<Said<'a>>, Vec<usize>) {
        let mut line = vec![said(card, field)];
        let mut used = Vec::new();
        while let Some(date) = line.last().and_then(|(_, date)| *date) {
            let at = date.replace(['-', ':'], "");
            let before = self.entries.iter().enumerate().rev().find(|(_, entry)| !entry.version && entry.at == at && Some(&said(&entry.card, field)) != line.last());
            let Some((n, entry)) = before else { break };
            let then = said(&entry.card, field);
            if line.contains(&then) {
                break;
            }
            line.push(then);
            used.push(n);
        }
        (line, used)
    }

    /// The entries that are there because a field of one of the two cards changed.
    pub(super) fn explained(&self, mine: &Fields, theirs: &Fields) -> HashSet<usize> {
        let dated = |card: &Fields| -> BTreeSet<String> { card.get("changed").and_then(Value::as_object).into_iter().flat_map(|changed| changed.keys().cloned()).collect() };
        [mine, theirs].into_iter().flat_map(|card| dated(card).into_iter().flat_map(|field| self.line(card, &field).1)).collect()
    }

    /// Which of the two changed `field`, where they differ.
    ///
    /// A change taken back leaves the card dated as before it, as if it had never been made; what
    /// tells is the entry the taking back kept, which holds the change and which no change of a
    /// field explains (`explained`). A value found in one is never taken again without asking.
    pub(super) fn who<'a>(&'a self, mine: &'a Fields, theirs: &'a Fields, field: &str, explained: &HashSet<usize>) -> Who<'a> {
        let (own, other) = (self.line(mine, field).0, self.line(theirs, field).0);
        let met = own.iter().enumerate().find_map(|(i, said)| other.iter().position(|then| then == said).map(|j| (i, j)));
        // (a field one side has and the other never had is no proof either: a change taken back in
        // "To organize" leaves nothing of it, not even an entry)
        let Some((i, j)) = met else { return Who::Unknown };
        let taken_back = |said: &Said| self.entries.iter().enumerate().any(|(n, entry)| !entry.version && !explained.contains(&n) && self::said(&entry.card, field) == *said);
        if own[..i].iter().chain(&other[..j]).any(taken_back) {
            return Who::Unknown;
        }
        match (i, j) {
            (0, 0) => Who::Unknown,
            (0, _) => Who::One(Side::Copy),
            (_, 0) => Who::One(Side::Original),
            _ => Who::Both(own.get(i).and_then(|(value, _)| *value)),
        }
    }
}

// ---------------------------------------------------------------- A card

/// The names of fields that keep a copy for the user.
type Doubt = Vec<String>;

/// How a field of the card put together was decided: taken from one side, date and all; or made
/// of the two, its date the later of theirs and where it comes from as this side says.
enum Took {
    From(Side),
    Made(Side),
}

fn keys<'a>(a: &'a Fields, b: &'a Fields) -> BTreeSet<&'a String> {
    a.keys().chain(b.keys()).collect()
}

fn texts(value: Option<&Value>) -> Vec<String> {
    value.and_then(Value::as_array).into_iter().flatten().filter_map(|text| text.as_str().map(str::to_string)).collect()
}

/// Two lists of tags made from one: those either added, without those either removed.
fn tags_of(first: &[String], second: &[String], base: &[String]) -> Vec<String> {
    let mut out: Vec<String> = first.iter().filter(|tag| second.contains(tag) || !base.contains(tag)).cloned().collect();
    out.extend(second.iter().filter(|tag| !base.contains(tag) && !first.contains(tag)).cloned());
    edit::tidy_list(&out)
}

/// Two versions of a card put together, or the fields where they leave a doubt. `there` says
/// whether the files a card names (its `files`) are all in the book's folder, and whether its
/// cover is. The same whichever of the two is given first.
fn card_of(mine: &Fields, theirs: &Fields, past: &Past, files_there: &dyn Fn(&Value) -> bool, cover_there: bool) -> Result<Fields, Doubt> {
    let explained = past.explained(mine, theirs);
    let who = |field: &str| past.who(mine, theirs, field, &explained);
    let of = |side: Side| if side == Side::Original { mine } else { theirs };
    let date = |side: Side, field: &str| super::found::when_changed(of(side), field).unwrap_or_default().to_string();
    // the side that changed a field last; of two dates that are the same, the same on every computer
    let later = |field: &str| {
        let rank = |side: Side| (date(side, field), of(side).get(field).map(Value::to_string).unwrap_or_default());
        if rank(Side::Copy) > rank(Side::Original) { Side::Copy } else { Side::Original }
    };
    let differs = |field: &str| mine.get(field) != theirs.get(field);

    let mut out = mine.clone();
    let mut took: BTreeMap<String, Took> = BTreeMap::new();
    let mut doubt = Doubt::new();
    let put = |out: &mut Fields, field: &str, value: Option<Value>| match value {
        Some(value) => drop(out.insert(field.to_string(), value)),
        None => drop(out.remove(field)),
    };
    for field in keys(mine, theirs).into_iter().filter(|field| differs(field)) {
        match field.as_str() {
            "changed" | "sources" | "sortTitle" | "authorSort" | "aside" => {}
            // (said validated on either: it was; of the two moments, the later)
            "organized" => {
                let last = [mine, theirs].into_iter().filter_map(|card| card.get(field)).max_by_key(|when| when.to_string()).cloned();
                put(&mut out, field, last);
            }
            "tags" => match who(field) {
                Who::One(side) => {
                    put(&mut out, field, of(side).get(field).cloned());
                    took.insert(field.clone(), Took::From(side));
                }
                Who::Both(base) => {
                    let last = later(field);
                    let first = if last == Side::Copy { Side::Original } else { Side::Copy };
                    let made = tags_of(&texts(of(last).get(field)), &texts(of(first).get(field)), &texts(base));
                    put(&mut out, field, Some(made.into()));
                    took.insert(field.clone(), Took::Made(last));
                }
                Who::Unknown => doubt.push(field.clone()),
            },
            "finished" => {
                if let Who::One(side) = who(field) {
                    put(&mut out, field, of(side).get(field).cloned());
                    took.insert(field.clone(), Took::From(side));
                } else {
                    let days = marks::days_of([mine, theirs].into_iter().flat_map(|card| texts(card.get(field))));
                    put(&mut out, field, (!days.is_empty()).then(|| days.into()));
                    took.insert(field.clone(), Took::Made(later(field)));
                }
            }
            "reading" => {
                if let Who::One(side) = who(field) {
                    put(&mut out, field, of(side).get(field).cloned());
                    took.insert(field.clone(), Took::From(side));
                    continue;
                }
                let read = |side: Side| of(side).get(field).and_then(|reading| reading.get("status")).and_then(Value::as_str) == Some("read");
                let none = |side: Side| of(side).get(field).is_none();
                let last = later(field);
                let side = match (none(Side::Original) || none(Side::Copy), read(Side::Original), read(Side::Copy)) {
                    // (one has no mark: it was taken off, if that is the later change)
                    (true, ..) if none(last) && date(Side::Original, field) != date(Side::Copy, field) => last,
                    (true, ..) => {
                        if none(Side::Original) {
                            Side::Copy
                        } else {
                            Side::Original
                        }
                    }
                    (false, true, false) => Side::Original,
                    (false, false, true) => Side::Copy,
                    _ => last,
                };
                put(&mut out, field, of(side).get(field).cloned());
                took.insert(field.clone(), Took::Made(side));
            }
            // who the book is, the layout of its card, files on their way to another name
            "id" | "format" | "renaming" => doubt.push(field.clone()),
            _ => match who(field) {
                Who::One(side) if (field != "files" || of(side).get(field).is_some_and(files_there)) && (field != "cover" || of(side).get(field).is_some() == cover_there) => {
                    put(&mut out, field, of(side).get(field).cloned());
                    took.insert(field.clone(), Took::From(side));
                }
                _ => doubt.push(field.clone()),
            },
        }
    }
    // set aside: as the later change says, and never a book that is read
    if differs("aside") {
        let last = later("aside");
        put(&mut out, "aside", of(last).get("aside").cloned());
        took.insert("aside".into(), Took::Made(last));
    }
    if out.get("reading").and_then(|reading| reading.get("status")).and_then(Value::as_str) == Some("read") && out.remove("aside").is_some() {
        took.insert("aside".into(), Took::Made(later("aside")));
    }
    // the keys of order go with what they are made of
    let side_of = |field: &str| match took.get(field) {
        Some(Took::From(side)) => Some(*side),
        _ => None,
    };
    for (key, from) in [("sortTitle", ["title", "languages"].as_slice()), ("authorSort", ["authors"].as_slice())] {
        if !differs(key) {
            continue;
        }
        let sides: Vec<Side> = from.iter().filter_map(|field| side_of(field)).collect();
        match sides.as_slice() {
            [] => doubt.push(key.into()),
            [side, rest @ ..] if rest.iter().all(|other| other == side) => put(&mut out, key, of(*side).get(key).cloned()),
            // (the title of one and the language of the other: made again, if both keys were made)
            _ => {
                let made = |card: &Fields| {
                    let language = texts(card.get("languages")).first().cloned().unwrap_or_default();
                    Value::from(card::title_sort(card.get("title").and_then(Value::as_str).unwrap_or_default(), &language))
                };
                if [mine, theirs].into_iter().all(|card| card.get(key).is_none_or(|kept| *kept == made(card))) {
                    let value = made(&out);
                    put(&mut out, key, Some(value));
                } else {
                    doubt.push(key.into());
                }
            }
        }
    }
    if !doubt.is_empty() {
        return Err(doubt);
    }
    // when each field changed, and where its value comes from
    let entry = |side: Side, keeping: &str, field: &str| of(side).get(keeping).and_then(|kept| kept.get(field)).cloned();
    let kept = |card: &Fields, keeping: &str| -> BTreeSet<String> { card.get(keeping).and_then(Value::as_object).into_iter().flat_map(|kept| kept.keys().cloned()).collect() };
    let named: BTreeSet<String> = [mine, theirs].into_iter().flat_map(|card| ["changed", "sources"].into_iter().flat_map(|keeping| kept(card, keeping)).collect::<Vec<_>>()).collect();
    let (mut changed, mut sources) = (Map::new(), Map::new());
    for field in &named {
        let other = |side: Side| if side == Side::Original { Side::Copy } else { Side::Original };
        let (when, from) = match took.get(field) {
            Some(Took::From(side)) => (entry(*side, "changed", field), entry(*side, "sources", field)),
            took => {
                let when = [Side::Original, Side::Copy].into_iter().filter_map(|side| entry(side, "changed", field)).max_by_key(Value::to_string);
                let side = match took {
                    Some(Took::Made(side)) => *side,
                    // (the same value in both: as the one that dated it last says)
                    _ => {
                        let rank = |side: Side| [entry(side, "changed", field), entry(side, "sources", field)].map(|value| value.map(|value| value.to_string()).unwrap_or_default());
                        if rank(Side::Copy) > rank(Side::Original) { Side::Copy } else { Side::Original }
                    }
                };
                (when, entry(side, "sources", field).or_else(|| entry(other(side), "sources", field)))
            }
        };
        when.map(|when| changed.insert(field.clone(), when));
        from.map(|from| sources.insert(field.clone(), from));
    }
    for (keeping, entries) in [("changed", changed), ("sources", sources)] {
        put(&mut out, keeping, (!entries.is_empty()).then_some(Value::Object(entries)));
    }
    Ok(out)
}

/// The files a card names (`files`) are all in the book's folder, of the size it says.
fn files_there(dir: &Path, files: &Value) -> bool {
    let named: Vec<card::BookFile> = serde_json::from_value(files.clone()).unwrap_or_default();
    files.as_array().is_some_and(|all| all.len() == named.len()) && named.iter().all(|file| holds(dir, file))
}

fn holds(dir: &Path, file: &card::BookFile) -> bool {
    card::own_file(dir, &file.name).and_then(|path| super::stat(&path)).is_some_and(|(_, size)| size == file.size)
}

/// A card as its file's bytes say it, field by field; None when they are no card this version
/// may write, or when its files are on their way to another name.
fn whole_card(dir: &Path, bytes: &[u8]) -> Option<Fields> {
    Card::parse(dir, bytes).ok()?;
    super::found::card_fields(bytes).filter(|card| !card.contains_key("renaming"))
}

fn made_card(made: Fields) -> AppResult<Card> {
    serde_json::from_value(Value::Object(fields::together(made))).map_err(|e| AppError::new("internal", e))
}

// ---------------------------------------------------------------- What is a copy

/// Whether `name` is what a sync tool calls the other version of the file `own`: that name and,
/// before its extension, the tool's words (`index::CONFLICT_MARKS`), a number (" (1)", " 2") or a
/// computer's name ("-LAPTOP"). Stricter than what "My library" lists: a copy made by hand
/// ("book - Copy.json", "book-old.json") is the user's.
pub(super) fn is_version_of(name: &str, own: &str) -> bool {
    let (Some((stem, extension)), Some((own_stem, own_extension))) = (name.rsplit_once('.'), own.rsplit_once('.')) else { return false };
    if !extension.eq_ignore_ascii_case(own_extension) || !stem.get(..own_stem.len()).is_some_and(|start| start.eq_ignore_ascii_case(own_stem)) {
        return false;
    }
    let rest = &stem[own_stem.len()..];
    let digits = |text: &str| !text.is_empty() && text.len() <= 3 && text.bytes().all(|b| b.is_ascii_digit());
    let lower = rest.to_lowercase();
    if index::CONFLICT_MARKS.iter().any(|mark| lower.contains(mark)) {
        return true;
    }
    if let Some(number) = rest.strip_prefix(" (").and_then(|rest| rest.strip_suffix(')')).or_else(|| rest.strip_prefix(' ')) {
        return digits(number);
    }
    let computer = rest.strip_prefix('-').unwrap_or_default();
    computer.chars().any(|c| c.is_ascii_uppercase()) && computer.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-')
}

/// What a copy is another version of.
#[derive(Debug, PartialEq)]
enum What {
    Card(String),
    Notes(String),
    Fields,
    Goals,
    /// The name of the file it is another version of.
    Shelf(String),
    Reader(String),
}

/// What the file at `path` (in the library, with `/`) is another version of, by its name and its
/// place; None for one that is not put together here.
fn what(library: &Path, path: &str) -> Option<What> {
    let parts: Vec<&str> = path.split('/').collect();
    match parts.as_slice() {
        [OWN, name] if is_version_of(name, fields::FIELDS_FILE) => Some(What::Fields),
        [OWN, name] if is_version_of(name, goals::GOALS_FILE) => Some(What::Goals),
        [OWN, "shelves", name] => {
            let id = shelves::id_in(&fs::read(library.join(path)).ok()?)?;
            let own = format!("{id}.json");
            (is_version_of(name, &own) && library.join(SHELVES).join(&own).is_file()).then_some(What::Shelf(own))
        }
        [OWN, "readers", name] => {
            let own = readers::file_of(&fs::read(library.join(path)).ok()?)?;
            (is_version_of(name, &own) && library.join(readers::READERS_DIR).join(&own).is_file()).then_some(What::Reader(own))
        }
        [author, title, name] if !author.starts_with('.') && !title.starts_with('.') => {
            let book = format!("{author}/{title}");
            if is_version_of(name, CARD_FILE) { Some(What::Card(book)) } else { is_version_of(name, NOTES_FILE).then_some(What::Notes(book)) }
        }
        _ => None,
    }
}

/// The copies among Armarius's own small files in the library.
fn own_copies(library: &Path) -> Vec<String> {
    let names = |folder: &str| -> Vec<String> {
        let found = fs::read_dir(library.join(folder)).into_iter().flatten().flatten();
        found
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
            .map(|entry| format!("{folder}/{}", entry.file_name().to_string_lossy()))
            .filter(|path| path.ends_with(".json"))
            .collect()
    };
    let mut out: Vec<String> = [OWN, SHELVES, readers::READERS_DIR].into_iter().flat_map(names).filter(|path| what(library, path).is_some()).collect();
    out.sort();
    out
}

// ---------------------------------------------------------------- Those left

/// The copies looked at and left, by library: looked at again when their book changes.
static LEFT: Mutex<Option<HashMap<PathBuf, BTreeSet<String>>>> = Mutex::new(None);

/// Whether a copy of something of the book in `folder` was left.
pub(super) fn waits(library: &Path, folder: &str) -> bool {
    let left = LEFT.lock().unwrap_or_else(PoisonError::into_inner);
    left.as_ref().and_then(|left| left.get(library)).is_some_and(|left| left.iter().any(|path| path.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'))))
}

/// The copies left of the books in these folders.
fn left_of(library: &Path, folders: &BTreeSet<String>) -> Vec<String> {
    let left = LEFT.lock().unwrap_or_else(PoisonError::into_inner);
    let of = |path: &&String| path.split('/').count() > 2 && folders.iter().any(|folder| path.strip_prefix(folder.as_str()).is_some_and(|rest| rest.starts_with('/')));
    left.as_ref().and_then(|left| left.get(library)).into_iter().flatten().filter(of).cloned().collect()
}

fn set_left(library: &Path, looked_at: &[String], left: &[String]) {
    let mut all = LEFT.lock().unwrap_or_else(PoisonError::into_inner);
    // (under the folder's real name too: the system may give that one, see `watch::follow`)
    for name in [Some(library.to_path_buf()), fs::canonicalize(library).ok()].into_iter().flatten().collect::<BTreeSet<_>>() {
        let kept = all.get_or_insert_default().entry(name).or_default();
        kept.retain(|path| !looked_at.contains(path));
        kept.extend(left.iter().cloned());
    }
}

// ---------------------------------------------------------------- The pass

/// What a pass did.
#[derive(Debug, Default)]
pub struct Done {
    /// The books as the index has them now, how many were put together, and how many copies are
    /// newly left for the user.
    pub changed: Changed,
    /// The books whose notes were put together (index ids).
    pub notes: Vec<i64>,
    pub shelves: bool,
    pub fields: bool,
}

/// What became of one copy.
enum Became {
    /// Put together, or the same: the copy is gone. The way back, when the book changed.
    Together(Option<Box<Way>>),
    /// Left as it is.
    Left,
}

/// One pass at a time: two would put the same two versions together at once.
static TURN: Mutex<()> = Mutex::new(());

/// Everything a reading of the whole folder found that can be put together, and what is of
/// Armarius's own files.
pub fn put_all(library: &Path, data: &Path, now: i64, system: Bin) -> AppResult<Done> {
    let strays = index::strays_found(data)?;
    let copies: Vec<String> = strays.conflicts.into_iter().chain(own_copies(library)).collect();
    put(library, data, copies, now, system)
}

/// What changed in the folder, that the watching gathered: the copies that came (`copies`), the
/// books that changed (`books`), of which one may have a copy left before, and whether one of
/// Armarius's own files did (`own`).
pub(super) fn put_these(library: &Path, data: &Path, copies: &BTreeSet<String>, books: &BTreeSet<String>, own: bool, now: i64, system: Bin) -> AppResult<Done> {
    let mut all: BTreeSet<String> = copies.iter().cloned().chain(left_of(library, books)).collect();
    if own {
        all.extend(own_copies(library));
    }
    put(library, data, all.into_iter().collect(), now, system)
}

fn put(library: &Path, data: &Path, copies: Vec<String>, now: i64, system: Bin) -> AppResult<Done> {
    let mut done = Done::default();
    let copies: Vec<(String, What)> = copies.into_iter().filter(|path| library.join(path).is_file()).filter_map(|path| what(library, &path).map(|what| (path, what))).collect();
    if copies.is_empty() {
        return Ok(done);
    }
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut ways: Vec<Way> = Vec::new();
    let mut touched: BTreeSet<String> = BTreeSet::new();
    let (mut left, mut gone) = (Vec::new(), Vec::new());
    for (path, what) in &copies {
        let (book, became) = match what {
            What::Card(book) => (Some(book), card_copy(library, data, book, path, now, system)),
            What::Notes(book) => (Some(book), notes_copy(library, data, book, path, now, system)),
            What::Fields => (None, own_copy(library, path, fields::FIELDS_FILE, now, system, |theirs, keep| fields::put_version(library, theirs, keep))),
            What::Goals => (None, own_copy(library, path, goals::GOALS_FILE, now, system, |theirs, keep| goals::put_version(library, theirs, keep))),
            What::Shelf(own) => (None, own_copy(library, path, own, now, system, |theirs, keep| shelves::put_version(library, theirs, keep))),
            What::Reader(own) => (None, own_copy(library, path, own, now, system, |theirs, keep| readers::put_version(library, own, theirs, keep))),
        };
        let became = became.unwrap_or_else(|error| {
            crate::faults::note("together", &format!("{path}: {}: {}", error.code, error.detail));
            Became::Left
        });
        let Became::Together(way) = became else {
            left.push(path.clone());
            continue;
        };
        // (put together, and the copy could not be taken away: the next pass tries again)
        if library.join(path).is_file() { &mut left } else { &mut gone }.push(path.clone());
        done.shelves |= matches!(what, What::Shelf(_));
        done.fields |= *what == What::Fields;
        if let (Some(book), Some(way)) = (book, way) {
            if let (What::Notes(_), Way::Together { id, .. }) = (what, &*way) {
                done.notes.push(*id);
            }
            touched.insert(book.clone());
            ways.push(*way);
        }
    }
    set_left(library, &copies.iter().map(|(path, _)| path.clone()).collect::<Vec<_>>(), &left);
    // (those "My library" can settle: it knows a copy by its name)
    let shown: Vec<String> = left.iter().filter(|path| is_shown(path)).cloned().collect();
    let left = index::set_conflicts(data, &gone, &shown)?;
    if done.fields {
        index::fields_changed(library, data)?;
    }
    if !touched.is_empty() {
        done.changed = index::read_places(library, data, &touched.into_iter().collect::<Vec<_>>(), &[])?;
    }
    done.changed.merged = Way::books_of(&ways);
    done.changed.left = left;
    if !ways.is_empty() {
        let name = if done.changed.merged == 1 { title_of(&ways) } else { String::new() };
        let what = undo::What { kind: undo::Kind::Merged, count: done.changed.merged, name };
        if let Err(fault) = undo::record(data, library, what, ways, now) {
            crate::faults::note_error("gestures", &fault);
        }
    }
    Ok(done)
}

fn title_of(ways: &[Way]) -> String {
    ways.iter().find_map(|way| if let Way::Together { title, .. } = way { Some(title.clone()) } else { None }).unwrap_or_default()
}

fn is_shown(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    index::is_conflict_copy(name, path.split('/').count() == 3 && !path.starts_with('.'))
}

/// Takes the copy away, once what it says is elsewhere: only if it still says it. One another
/// program holds stays, and is put together again (nothing changes) at the next pass.
fn copy_away(library: &Path, path: &str, bytes: &[u8], system: Bin) -> bool {
    let at = library.join(path);
    let name = path.rsplit('/').next().unwrap_or(path);
    cut_point();
    fs::read(&at).is_ok_and(|now| now == bytes) && bin::away(library, &at, bin::Kind::File, name, system).is_ok()
}

fn number_of(data: &Path, card_id: &str) -> AppResult<i64> {
    Ok(index::by_card_id(data, card_id)?.ok_or_else(|| AppError::new("bookNotInLibrary", card_id))?.id)
}

/// The other version of the card of the book in `book`, put with it.
fn card_copy(library: &Path, data: &Path, book: &str, path: &str, now: i64, system: Bin) -> AppResult<Became> {
    let dir = library.join(book);
    for _ in 0..TRIES {
        // (looked at before the book is opened: opening ends a renaming, which writes)
        if whole_card(&dir, &fs::read(dir.join(CARD_FILE))?).is_none() {
            return Ok(Became::Left);
        }
        let mut open = Open::at(&dir)?;
        let theirs_bytes = fs::read(library.join(path))?;
        if theirs_bytes == open.bytes() {
            copy_away(library, path, &theirs_bytes, system);
            return Ok(Became::Together(None));
        }
        let (Some(mine), Some(theirs)) = (whole_card(&dir, open.bytes()), whole_card(&dir, &theirs_bytes)) else { return Ok(Became::Left) };
        // (the same card, written otherwise)
        if mine == theirs {
            copy_away(library, path, &theirs_bytes, system);
            return Ok(Became::Together(None));
        }
        let past = Past::of(&dir, &mine["id"]);
        let Ok(made) = card_of(&mine, &theirs, &past, &|files| files_there(&dir, files), dir.join(COVER_FILE).is_file()) else { return Ok(Became::Left) };
        let made = made_card(made)?;
        if made == open.card {
            // It brings nothing: put together before, and it could not be taken away then. If not,
            // it differs all the same, and may be a change taken back on the other computer whose
            // earlier versions are not here yet: it is not made to go without a word.
            if !card::was_put_together(&dir, &theirs_bytes) {
                return Ok(Became::Left);
            }
            copy_away(library, path, &theirs_bytes, system);
            return Ok(Became::Together(None));
        }
        let id = number_of(data, &open.card.id)?;
        let seen = open.bytes().to_vec();
        let way = card::keeping_versions(&dir, &seen, || {
            let [own, _] = card::keep_versions(&dir, CARD_FILE, &seen, &theirs_bytes, now)?;
            cut_point();
            let before = open.card.clone();
            Ok(open.replace(&made)?.then(|| Way::together(id, &before, CARD_FILE, own, open.bytes())))
        })?;
        let Some(way) = way else { continue };
        copy_away(library, path, &theirs_bytes, system);
        return Ok(Became::Together(Some(Box::new(way))));
    }
    Err(AppError::new("cardChanged", dir.display()))
}

/// The other version of the notes of the book in `book`, put with them.
fn notes_copy(library: &Path, data: &Path, book: &str, path: &str, now: i64, system: Bin) -> AppResult<Became> {
    let dir = library.join(book);
    let at = library.join(path);
    let card = Card::read(&dir)?;
    let _held = lock::hold([lock::book(&card.id)]);
    let theirs = fs::read(&at)?;
    if !dir.join(NOTES_FILE).is_file() {
        return Ok(Became::Left);
    }
    let id = number_of(data, &card.id)?;
    let own = notes::put_version(&dir, &theirs, &at, now)?;
    let way = own.map(|own| Ok::<_, AppError>(Way::together(id, &card, NOTES_FILE, own, &fs::read(dir.join(NOTES_FILE))?))).transpose()?;
    copy_away(library, path, &theirs, system);
    Ok(Became::Together(way.map(Box::new)))
}

/// The other version of one of Armarius's own files, put with it by `put`, which is given what
/// keeps the version there as it is before it writes.
fn own_copy(library: &Path, path: &str, own: &str, now: i64, system: Bin, put: impl FnOnce(&[u8], &dyn Fn(&[u8]) -> AppResult<()>) -> AppResult<bool>) -> AppResult<Became> {
    let theirs = fs::read(library.join(path))?;
    // (under the file's own name: the tool's would be found as a copy again)
    let keep = |bytes: &[u8]| keep_own(library, own, bytes, &theirs, now);
    if !put(&theirs, &keep)? {
        return Ok(Became::Left);
    }
    copy_away(library, path, &theirs, system);
    Ok(Became::Together(None))
}

/// Keeps the two versions of one of Armarius's own files in `.armarius/history/`; the oldest
/// beyond `OWN_KEPT` go.
fn keep_own(library: &Path, name: &str, own: &[u8], copy: &[u8], now: i64) -> AppResult<()> {
    let history = library.join(OWN_HISTORY);
    fs::create_dir_all(&history)?;
    let all = || -> Vec<PathBuf> {
        let mut all: Vec<PathBuf> = fs::read_dir(&history).into_iter().flatten().flatten().map(|entry| entry.path()).collect();
        all.sort();
        all
    };
    let there = all();
    let mut kept = Vec::new();
    for (which, bytes) in [("own", own), ("copy", copy)] {
        if let Some(same) = there.iter().find(|path| path.to_string_lossy().ends_with(name) && fs::read(path).is_ok_and(|there| there == bytes)) {
            kept.push(same.clone());
            continue;
        }
        let at = (1..).map(|n| history.join(format!("{}-{which}{n}-{name}", card::stamp(now)))).find(|at| !at.exists()).unwrap_or_default();
        crate::durable::write(&at, bytes)?;
        kept.push(at);
    }
    let there = all();
    for old in there.iter().take(there.len().saturating_sub(OWN_KEPT)).filter(|path| !kept.contains(path)) {
        let _ = fs::remove_file(old);
    }
    cut_point();
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::folder::bin::Kind;
    use crate::folder::card::{HISTORY_DIR, HistoryEntry};
    use crate::folder::edit::Edit;
    use crate::folder::undo::{Bins, Turned};
    use serde_json::json;
    use std::sync::atomic::AtomicBool;

    const DAY: i64 = 86_400;
    /// 2026-12-11.
    const NOW: i64 = 1_797_000_000;
    const EPUB: &[u8] = b"a book, as far as this is concerned";

    pub(crate) fn no_bin(_: &Path) -> Result<(), String> {
        Err("no recycle bin on this disk".into())
    }

    type Tree = BTreeMap<String, Vec<u8>>;

    fn tree(library: &Path) -> Tree {
        fn walk(root: &Path, dir: &Path, out: &mut Tree) {
            for entry in fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(root, &path, out);
                } else {
                    out.insert(path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"), fs::read(&path).unwrap());
                }
            }
        }
        let mut out = Tree::new();
        walk(library, library, &mut out);
        out
    }

    struct Computer {
        library: PathBuf,
        data: PathBuf,
    }

    impl Computer {
        fn id(&self) -> i64 {
            index::by_card_id(&self.data, "mort").unwrap().unwrap().id
        }

        fn dir(&self) -> PathBuf {
            self.library.join(index::by_card_id(&self.data, "mort").unwrap().unwrap().folder)
        }

        fn card(&self) -> Fields {
            super::super::found::card_fields(&fs::read(self.dir().join(CARD_FILE)).unwrap()).unwrap()
        }

        /// A change made by hand, as the edit form sends it.
        fn edit(&self, now: i64, change: impl Fn(&mut Edit)) {
            let card = Card::read(&self.dir()).unwrap();
            let mut edit = Edit {
                title: card.title,
                authors: card.authors,
                series: card.series,
                cycle: card.cycle,
                tags: card.tags,
                languages: card.languages,
                published: card.published,
                publisher: card.publisher,
                description: None,
                rating: card.rating,
                fields: BTreeMap::new(),
            };
            change(&mut edit);
            edit::update(&self.library, &self.data, self.id(), &edit, now).unwrap();
        }

        fn scan(&self) {
            index::scan(&self.library, &self.data, |_, _| {}).unwrap();
        }

        /// The whole folder read, then what can be put together.
        fn put_all(&self, now: i64) -> Done {
            self.scan();
            put_all(&self.library, &self.data, now, &no_bin).unwrap()
        }

        fn turn(&self, back: bool) -> Turned {
            let bins = Bins { take: &no_bin, restore: &no_bin };
            undo::turn(&self.library, &self.data, None, back, NOW + 90 * DAY, &AtomicBool::new(false), &|_, _| {}, &bins).unwrap()
        }

        /// The versions of a file kept before they were put together.
        fn versions(&self, name: &str) -> Vec<Vec<u8>> {
            let mut all: Vec<_> = fs::read_dir(self.dir().join(HISTORY_DIR))
                .unwrap()
                .flatten()
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .filter(|entry| entry.strip_suffix(&format!("-{name}")).is_some_and(card::is_a_version))
                .collect();
            all.sort();
            all.iter().map(|entry| fs::read(self.dir().join(HISTORY_DIR).join(entry)).unwrap()).collect()
        }

        fn conflicts(&self) -> Vec<String> {
            index::strays_found(&self.data).unwrap().conflicts
        }
    }

    /// A library of one book on two computers, that a sync tool keeps the same.
    struct Two {
        tmp: PathBuf,
        a: Computer,
        b: Computer,
        base: Tree,
    }

    /// What the tool names the other version.
    fn copy_name(path: &str) -> String {
        let (stem, extension) = path.rsplit_once('.').unwrap();
        format!("{stem} (conflicted copy 2026-12-12).{extension}")
    }

    fn two(name: &str) -> Two {
        let tmp = std::env::temp_dir().join(format!("armarius-together-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let computer = |which: &str| Computer { library: tmp.join(which).join("library"), data: tmp.join(which).join("data") };
        let (a, b) = (computer("a"), computer("b"));
        for computer in [&a, &b] {
            fs::create_dir_all(&computer.data).unwrap();
            crate::folder::ensure_marker(&computer.library, 0).unwrap();
            let dir = computer.library.join("Terry Pratchett/Mort");
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("Mort - Terry Pratchett.epub"), EPUB).unwrap();
            let card = json!({
                "format": 1, "id": "mort", "title": "Mort", "sortTitle": "Mort", "authors": ["Terry Pratchett"], "authorSort": "Pratchett, Terry",
                "tags": ["fantasy", "humour"], "languages": ["eng"], "added": "2026-01-01T00:00:00Z",
                "files": [{ "name": "Mort - Terry Pratchett.epub", "format": "EPUB", "size": EPUB.len(), "sha256": "5e", "originalName": "mort.epub" }],
            });
            fs::write(dir.join(CARD_FILE), card::json_bytes(&serde_json::from_value::<Card>(card).unwrap()).unwrap()).unwrap();
            computer.scan();
        }
        let base = tree(&a.library);
        let mut two = Two { tmp, a, b, base };
        two.base.retain(|path, _| path != "armarius.json");
        two
    }

    impl Two {
        /// The tool carries to `to` what the other computer changed: a file only that one changed
        /// is taken, one both changed is left beside under the tool's name, one that one removed
        /// goes unless it changed here.
        fn carry(&self, from: &Computer, to: &Computer) {
            let (theirs, mine) = (tree(&from.library), tree(&to.library));
            let paths: BTreeSet<&String> = theirs.keys().chain(self.base.keys()).filter(|path| *path != "armarius.json").collect();
            for path in paths {
                let (base, own, other) = (self.base.get(path), mine.get(path), theirs.get(path));
                if other == base || other == own {
                    continue;
                }
                let at = to.library.join(path);
                match other {
                    Some(bytes) => {
                        let at = if own == base || own.is_none() { at } else { to.library.join(copy_name(path)) };
                        fs::create_dir_all(at.parent().unwrap()).unwrap();
                        fs::write(at, bytes).unwrap();
                    }
                    None if own == base => {
                        fs::remove_file(&at).unwrap();
                        for folder in at.ancestors().skip(1).take_while(|folder| *folder != to.library) {
                            if fs::remove_dir(folder).is_err() {
                                break;
                            }
                        }
                    }
                    None => {}
                }
            }
        }

        fn end(self) {
            for computer in [&self.a, &self.b] {
                index::close(&computer.data);
            }
            let _ = fs::remove_dir_all(&self.tmp);
        }
    }

    fn tags(card: &Fields) -> Vec<String> {
        texts(card.get("tags"))
    }

    fn stamps(dir: &Path) -> Vec<String> {
        card::history(dir).into_iter().map(|HistoryEntry { stamp, .. }| stamp).collect()
    }

    /// Two fields, one on each computer: both are in the card, the two versions in `history/`,
    /// the copy in the bin, and Ctrl+Z puts back the card as it was.
    #[test]
    fn a_field_changed_on_each_side_and_all_of_it_taken_back() {
        let two = two("fields");
        two.a.edit(NOW, |edit| edit.publisher = Some("Gollancz".into()));
        two.b.edit(NOW + 60, |edit| edit.tags = vec!["fantasy".into(), "death".into()]);
        let (mine, theirs) = (fs::read(two.a.dir().join(CARD_FILE)).unwrap(), fs::read(two.b.dir().join(CARD_FILE)).unwrap());
        two.carry(&two.b, &two.a);
        let copy = two.a.dir().join(copy_name(CARD_FILE));
        assert!(copy.is_file());

        let done = two.a.put_all(NOW + DAY);
        assert_eq!((done.changed.merged, done.changed.left, done.changed.books.len()), (1, 0, 1));
        assert_eq!(done.changed.books[0].tags, ["fantasy", "death"]);
        let card = two.a.card();
        assert_eq!((card["publisher"].as_str(), tags(&card)), (Some("Gollancz"), vec!["fantasy".to_string(), "death".into()]));
        assert_eq!((card["changed"]["publisher"].as_str(), card["changed"]["tags"].as_str()), (Some(card::iso(NOW).as_str()), Some(card::iso(NOW + 60).as_str())));
        assert_eq!(two.a.versions(CARD_FILE), [theirs.clone(), mine.clone()]);
        assert!(!copy.exists());
        let binned = bin::list(&two.a.library).unwrap();
        assert_eq!((binned.len(), binned[0].kind), (1, Kind::File));
        assert!(two.a.conflicts().is_empty());

        // taken back: the card byte for byte, and the copy does not come back
        let turned = two.a.turn(true);
        assert_eq!((turned.count, turned.what.unwrap().kind, turned.left.len()), (1, undo::Kind::Merged, 0));
        assert_eq!(fs::read(two.a.dir().join(CARD_FILE)).unwrap(), mine);
        assert!(two.a.versions(CARD_FILE).contains(&theirs), "the other version is still there");
        // and done again
        assert_eq!(two.a.turn(false).count, 1);
        assert_eq!(two.a.card(), card);
        // a card changed since is left alone
        two.a.edit(NOW + 2 * DAY, |edit| edit.rating = Some(3.0));
        let since = fs::read(two.a.dir().join(CARD_FILE)).unwrap();
        assert_eq!(two.a.turn(true).left[0].error.code, "changedSince");
        assert_eq!(fs::read(two.a.dir().join(CARD_FILE)).unwrap(), since);
        two.end();
    }

    /// The two computers put the same two together, each on its side: the same file, byte for byte.
    #[test]
    fn both_computers_write_the_same_card() {
        let two = two("same");
        two.a.edit(NOW, |edit| {
            edit.publisher = Some("Gollancz".into());
            edit.tags = vec!["fantasy".into(), "humour".into(), "discworld".into()];
        });
        two.b.edit(NOW + 60, |edit| {
            edit.rating = Some(4.0);
            edit.tags = vec!["humour".into(), "death".into()];
        });
        let (a, b) = (tree(&two.a.library), tree(&two.b.library));
        two.carry(&two.b, &two.a);
        // (what A had before the tool gave it B's, given to B)
        for (path, bytes) in &a {
            let at = two.b.library.join(path);
            if b.get(path) == Some(bytes) || path == "armarius.json" {
                continue;
            }
            let at = if b.contains_key(path) { two.b.library.join(copy_name(path)) } else { at };
            fs::write(at, bytes).unwrap();
        }
        assert_eq!((two.a.put_all(NOW + DAY).changed.merged, two.b.put_all(NOW + 3 * DAY).changed.merged), (1, 1));
        let (on_a, on_b) = (fs::read(two.a.dir().join(CARD_FILE)).unwrap(), fs::read(two.b.dir().join(CARD_FILE)).unwrap());
        assert_eq!(String::from_utf8(on_a).unwrap(), String::from_utf8(on_b).unwrap());
        // the tag one removed is gone, those either added are there
        assert_eq!(tags(&two.a.card()), ["humour", "death", "discworld"]);
        assert_eq!((two.a.card()["rating"].as_f64(), two.a.card()["publisher"].as_str()), (Some(4.0), Some("Gollancz")));
        two.end();
    }

    /// The card that is in the folder the index has holds every file it names.
    fn has_its_file(computer: &Computer) -> bool {
        let card = Card::read(&computer.dir()).unwrap();
        !card.files.is_empty() && card.files.iter().all(|file| holds(&computer.dir(), file))
    }

    /// Nothing of `computer`'s library moves: when the whole folder is read, and as the watching
    /// gathers what came.
    fn nothing_moves(computer: &Computer, case: &str) {
        computer.scan();
        let before = tree(&computer.library);
        let folders: BTreeSet<String> = before.keys().filter_map(|path| path.strip_suffix("/book.json")).map(str::to_string).collect();
        let watched = put_these(&computer.library, &computer.data, &BTreeSet::new(), &folders, true, NOW + DAY, &no_bin).unwrap();
        let read = computer.put_all(NOW + DAY);
        assert_eq!((watched.changed.merged, read.changed.merged), (0, 0), "{case}");
        assert_eq!(tree(&computer.library), before, "{case}");
    }

    /// The title changed on one computer renames the folder there: the other's card, changed
    /// meanwhile, is left alone in a folder of the old name. Both folders stay as they are, and
    /// "My library" shows them.
    #[test]
    fn two_folders_of_one_book_are_left_to_the_user() {
        for (n, name) in ["title-there", "title-here"].into_iter().enumerate() {
            let two = two(name);
            let (titled, tagged) = if n == 0 { (&two.b, &two.a) } else { (&two.a, &two.b) };
            titled.edit(NOW, |edit| edit.title = "Mort, a Discworld novel".into());
            tagged.edit(NOW + 60, |edit| edit.tags = vec!["fantasy".into(), "death".into()]);
            two.carry(&two.b, &two.a);
            assert!(two.a.library.join("Terry Pratchett/Mort").join(CARD_FILE).is_file(), "the old folder is still there");
            nothing_moves(&two.a, name);
            assert_eq!(index::strays_found(&two.a.data).unwrap().copies.len(), 1, "{name}: shown");
            two.end();
        }
    }

    /// The folder of a new name whose card and history came before its book, the folder of the old
    /// name still whole: nothing is touched, and the book has its file once all has come. (The first
    /// reading, 2026-12-29: the new folder went to the bin, and its book came after with no card.)
    #[test]
    fn a_folder_still_coming_is_left_alone() {
        for case in ["nothing-here", "tags-here"] {
            let two = two(&format!("coming-{case}"));
            two.b.edit(NOW, |edit| edit.title = "Mort, a Discworld novel".into());
            if case == "tags-here" {
                two.a.edit(NOW + 60, |edit| edit.tags = vec!["death".into()]);
            }
            let new = two.b.dir().strip_prefix(&two.b.library).unwrap().to_path_buf();
            for (path, bytes) in tree(&two.b.library.join(&new)).iter().filter(|(path, _)| !path.ends_with(".epub")) {
                let at = two.a.library.join(&new).join(path);
                fs::create_dir_all(at.parent().unwrap()).unwrap();
                fs::write(at, bytes).unwrap();
            }
            nothing_moves(&two.a, case);
            if case == "nothing-here" {
                // the rest comes
                two.carry(&two.b, &two.a);
                two.a.put_all(NOW + DAY);
                let books = index::load(&two.a.data).unwrap();
                assert_eq!((books.len(), books[0].title.as_str()), (1, "Mort, a Discworld novel"));
                assert!(has_its_file(&two.a));
            }
            two.end();
        }
    }

    /// A renaming that both have, taken back on one: the card of the old name comes to the other
    /// before its book. Nothing is touched, and both have the book with its file at the end. (The
    /// second reading, 2026-12-29: neither had.)
    #[test]
    fn a_renaming_taken_back_and_still_coming_is_left_alone() {
        for case in ["last-change", "ctrl-z"] {
            let mut two = two(&format!("renaming-{case}"));
            let mut noted = Vec::new();
            let card = Card::read(&two.b.dir()).unwrap();
            let edit = Edit { title: "Mort, a Discworld novel".into(), authors: card.authors, tags: card.tags, languages: card.languages, ..Default::default() };
            edit::update_noted(&two.b.library, &two.b.data, two.b.id(), &edit, NOW, &mut noted).unwrap();
            undo::record(&two.b.data, &two.b.library, undo::What { kind: undo::Kind::Edit, count: 1, name: "Mort".into() }, noted, NOW).unwrap();
            two.carry(&two.b, &two.a);
            two.a.put_all(NOW + 60);
            assert_eq!(tree(&two.a.library.join("Terry Pratchett")), tree(&two.b.library.join("Terry Pratchett")));
            two.base = tree(&two.b.library);
            two.base.retain(|path, _| path != "armarius.json");

            if case == "last-change" {
                edit::undo(&two.b.library, &two.b.data, two.b.id()).unwrap();
            } else {
                assert_eq!(two.b.turn(true).count, 1);
            }
            let path = "Terry Pratchett/Mort/book.json";
            let bytes = fs::read(two.b.library.join(path)).unwrap();
            fs::create_dir_all(two.a.library.join("Terry Pratchett/Mort")).unwrap();
            fs::write(two.a.library.join(path), &bytes).unwrap();
            two.base.insert(path.into(), bytes);
            nothing_moves(&two.a, case);
            // the rest crosses, both ways
            two.carry(&two.a, &two.b);
            two.carry(&two.b, &two.a);
            two.a.put_all(NOW + DAY);
            two.b.put_all(NOW + DAY);
            for computer in [&two.a, &two.b] {
                let books = index::load(&computer.data).unwrap();
                assert_eq!((books.len(), books[0].title.as_str()), (1, "Mort"), "{case}");
                assert!(has_its_file(computer), "{case}");
            }
            two.end();
        }
    }

    /// Two versions put together are taken back by Ctrl+Z only: "Undo the last change", and a
    /// change of "To organize" taken back, stop there, since what came before cannot be told
    /// from what the other computer changed. What was changed since is taken back as ever.
    #[test]
    fn an_undo_does_not_go_past_two_versions_put_together() {
        for (n, name) in ["here-first", "there-first", "slow-clock"].into_iter().enumerate() {
            let two = two(&format!("past-{name}"));
            let (here, there) = if n == 1 { (NOW + 60, NOW) } else { (NOW, NOW + 60) };
            two.a.edit(here, |edit| edit.publisher = Some("Gollancz".into()));
            two.b.edit(there, |edit| edit.tags = vec!["death".into()]);
            two.carry(&two.b, &two.a);
            // (this computer's clock may be behind the other's)
            assert_eq!(two.a.put_all(if n == 2 { NOW + 30 } else { NOW + DAY }).changed.merged, 1);
            let before = tree(&two.a.library);
            let revert = |stamp: &str| super::super::apply::revert_entry(&two.a.library, &two.a.data, two.a.id(), Some(stamp)).unwrap_err().code;
            let undo = || edit::undo(&two.a.library, &two.a.data, two.a.id());
            assert_eq!((revert(&card::stamp(here)), revert(&card::stamp(there)), undo().unwrap_err().code), ("changedSince", "changedSince", "changedSince"), "{name}");
            assert_eq!(edit::details(&two.a.library, &two.a.data, two.a.id()).unwrap().history, 0, "nothing offered to undo");
            assert_eq!(tree(&two.a.library), before);

            let merged = two.a.card();
            two.a.edit(NOW + 2 * DAY, |edit| edit.publisher = Some("Corgi".into()));
            assert_eq!(edit::details(&two.a.library, &two.a.data, two.a.id()).unwrap().history, 1);
            undo().unwrap();
            assert_eq!(two.a.card(), merged, "{name}");
            assert_eq!(tree(&two.a.library), before);
            two.end();
        }
    }

    /// A book changed many times: its earlier versions beyond what the library keeps go, never the
    /// two that were just put together.
    #[test]
    fn a_long_history_keeps_the_two_versions() {
        let two = two("long");
        crate::folder::set_history_kept(&two.a.library, 30).unwrap();
        for n in 0..25 {
            two.a.edit(NOW + n, |edit| edit.tags = vec![format!("tag {n}")]);
        }
        crate::folder::set_history_kept(&two.a.library, 5).unwrap();
        two.b.edit(NOW + 60, |edit| edit.publisher = Some("Gollancz".into()));
        two.carry(&two.b, &two.a);
        assert_eq!(two.a.put_all(NOW + DAY).changed.merged, 1);
        assert_eq!((stamps(&two.a.dir()).len(), two.a.versions(CARD_FILE).len()), (5, 2));
        two.end();
    }

    /// Fields of one's own, the title of one and the language of the other, and what no version of
    /// Armarius knows yet.
    #[test]
    fn a_value_of_ones_own_a_key_of_order_and_an_unknown_field() {
        let (a, b) = ("2026-12-01T10:00:00Z", "2026-12-02T10:00:00Z");
        let base = json!({ "title": "The Colour", "sortTitle": card::title_sort("The Colour", ""), "languages": [] });
        let entries = [("20261201T100000Z", base.clone()), ("20261202T100000Z", base)];
        let mine = json!({ "title": "The Light", "sortTitle": card::title_sort("The Light", ""), "languages": [], "fields.f-1": "lent", "changed": { "title": a, "fields.f-1": a }, "sources": { "title": [{ "code": "manual" }] } });
        let theirs = json!({ "title": "The Colour", "sortTitle": card::title_sort("The Colour", "fre"), "languages": ["fre"], "fields.f-2": 3, "changed": { "languages": b, "fields.f-2": b } });
        let (mine, theirs, past) = who_case(&entries, mine, theirs);
        let made = card_of(&mine, &theirs, &past, &|_| true, false).unwrap();
        assert_eq!((&made["title"], &made["sortTitle"], &made["fields.f-1"], &made["fields.f-2"]), (&json!("The Light"), &json!(card::title_sort("The Light", "fre")), &json!("lent"), &json!(3)));
        assert_eq!(made["sources"], json!({ "title": [{ "code": "manual" }] }));
        assert_eq!(card_of(&theirs, &mine, &past, &|_| true, false).unwrap(), made);
        // a field of a later version, with no date: which side is right is not known
        let mut newer = theirs.clone();
        newer.insert("future".into(), json!(1));
        assert_eq!(card_of(&mine, &newer, &past, &|_| true, false), Err(vec!["future".to_string()]));
        // files brought in on one side, that are not here yet
        let mut files = theirs.clone();
        files.insert("files".into(), json!([{ "name": "x.pdf" }]));
        files["changed"]["files"] = json!(b);
        assert_eq!(card_of(&mine, &files, &past, &|_| false, false), Err(vec!["files".to_string()]));
    }

    /// The same field on both sides is the user's to choose, and nothing else of the card moves
    /// meanwhile.
    #[test]
    fn a_field_changed_on_both_sides_is_left_to_the_user() {
        let two = two("both");
        two.a.edit(NOW, |edit| {
            edit.publisher = Some("Gollancz".into());
            edit.rating = Some(4.0);
        });
        two.b.edit(NOW + 60, |edit| {
            edit.publisher = Some("Corgi".into());
            edit.tags = vec!["death".into()];
        });
        two.carry(&two.b, &two.a);
        let before = tree(&two.a.library);
        let done = two.a.put_all(NOW + DAY);
        assert_eq!((done.changed.merged, two.a.conflicts().len()), (0, 1));
        assert_eq!(tree(&two.a.library), before, "nothing written");
        assert_eq!(two.a.conflicts().len(), 1);
        assert!(undo::last(&two.a.data, &two.a.library, true).unwrap().is_none());
        // the page shows who changed what, and the one choice settles it
        let shown = super::super::found::found(&two.a.library, &two.a.data).unwrap();
        let by: BTreeMap<&str, Option<Side>> = shown.conflicts[0].fields.iter().map(|field| (field.name.as_str(), field.changed_by)).collect();
        assert_eq!(by, BTreeMap::from([("publisher", None), ("rating", Some(Side::Original)), ("tags", Some(Side::Copy))]));
        two.end();
    }

    /// Tags changed on both sides, one of which changed something else after: the page asks which,
    /// and does not take the later version of one side for the one both came from.
    #[test]
    fn the_page_asks_for_what_both_changed_whatever_came_after() {
        let two = two("page");
        two.a.edit(NOW, |edit| {
            edit.tags = vec!["fantasy".into()];
            edit.publisher = Some("Gollancz".into());
        });
        two.a.edit(NOW + 120, |edit| edit.series = Some(card::SeriesRef { name: "Discworld".into(), index: Some(4.0) }));
        two.b.edit(NOW + 60, |edit| {
            edit.tags = vec!["death".into()];
            edit.publisher = Some("Corgi".into());
        });
        two.carry(&two.b, &two.a);
        two.a.put_all(NOW + DAY);
        let shown = super::super::found::found(&two.a.library, &two.a.data).unwrap();
        let by: BTreeMap<&str, Option<Side>> = shown.conflicts[0].fields.iter().map(|field| (field.name.as_str(), field.changed_by)).collect();
        assert_eq!(by, BTreeMap::from([("publisher", None), ("series", Some(Side::Original)), ("tags", None)]));
        two.end();
    }

    /// The title changed on both: two folders of other names, both left.
    #[test]
    fn a_title_changed_on_both_sides_is_left_to_the_user() {
        let two = two("titles");
        two.a.edit(NOW, |edit| edit.title = "Mort (Discworld 4)".into());
        two.b.edit(NOW + 60, |edit| edit.title = "Mortimer".into());
        two.carry(&two.b, &two.a);
        let before = tree(&two.a.library);
        assert_eq!(two.a.put_all(NOW + DAY).changed.merged, 0);
        assert_eq!(tree(&two.a.library), before);
        two.end();

        // and a title changed on both sides in one folder (a name that gives the same folder)
        let two = self::two("titles-one-folder");
        for (computer, title, now) in [(&two.a, "Mort?", NOW), (&two.b, "Mort:", NOW + 60)] {
            let mut card = Card::read(&computer.dir()).unwrap();
            card::backup(&computer.dir(), now, false).unwrap();
            card.title = title.into();
            card.changed.insert("title".into(), card::iso(now));
            card.write(&computer.dir()).unwrap();
        }
        two.carry(&two.b, &two.a);
        let before = tree(&two.a.library);
        let done = two.a.put_all(NOW + DAY);
        assert_eq!((done.changed.merged, two.a.conflicts().len()), (0, 1));
        assert_eq!(tree(&two.a.library), before);
        two.end();
    }

    /// A change taken back on one computer is not brought in again as if the other had it wrong.
    #[test]
    fn a_change_taken_back_leaves_the_copy_to_the_user() {
        let two = two("undone");
        let mut noted = Vec::new();
        let id = two.a.id();
        let card = Card::read(&two.a.dir()).unwrap();
        let edit = Edit { title: card.title, authors: card.authors, tags: card.tags, languages: card.languages, publisher: Some("Gollancz".into()), ..Default::default() };
        edit::update_noted(&two.a.library, &two.a.data, id, &edit, NOW, &mut noted).unwrap();
        undo::record(&two.a.data, &two.a.library, undo::What { kind: undo::Kind::Edit, count: 1, name: "Mort".into() }, noted, NOW).unwrap();
        // the other computer has it, and goes on from there
        fs::remove_dir_all(two.b.dir()).unwrap();
        copy_tree(&two.a.dir(), &two.b.library.join("Terry Pratchett/Mort"));
        two.b.scan();
        let base = tree(&two.a.library);
        two.b.edit(NOW + 60, |edit| edit.rating = Some(4.0));
        assert_eq!(two.a.turn(true).count, 1);
        let two = Two { base, ..two };
        two.carry(&two.b, &two.a);
        let before = tree(&two.a.library);
        let done = two.a.put_all(NOW + DAY);
        assert_eq!((done.changed.merged, two.a.conflicts().len()), (0, 1), "the publisher was taken off here");
        assert_eq!(tree(&two.a.library), before);
        two.end();
    }

    fn copy_tree(from: &Path, to: &Path) {
        for (path, bytes) in tree(from) {
            let at = to.join(path);
            fs::create_dir_all(at.parent().unwrap()).unwrap();
            fs::write(at, bytes).unwrap();
        }
    }

    /// The copy came before the earlier versions that prove who changed what: it waits for them.
    #[test]
    fn a_copy_waits_for_the_history_that_proves_it() {
        let two = two("waits");
        two.a.edit(NOW, |edit| edit.publisher = Some("Gollancz".into()));
        two.b.edit(NOW + 60, |edit| edit.tags = vec!["death".into()]);
        two.carry(&two.b, &two.a);
        let entry = two.a.dir().join(HISTORY_DIR).join(format!("{}-{CARD_FILE}", card::stamp(NOW + 60)));
        fs::rename(&entry, two.tmp.join("coming")).unwrap();
        assert_eq!((two.a.put_all(NOW + DAY).changed.merged, two.a.conflicts().len()), (0, 1));
        assert!(waits(&two.a.library, "Terry Pratchett/Mort"));
        assert!(!waits(&two.a.library, "Terry Pratchett/Mor"));
        fs::rename(two.tmp.join("coming"), &entry).unwrap();
        let books = BTreeSet::from(["Terry Pratchett/Mort".to_string()]);
        let done = put_these(&two.a.library, &two.a.data, &BTreeSet::new(), &books, false, NOW + DAY, &no_bin).unwrap();
        assert_eq!((done.changed.merged, two.a.conflicts().len()), (1, 0));
        assert!(!waits(&two.a.library, "Terry Pratchett/Mort"));
        two.end();
    }

    fn who_case(entries: &[(&str, Value)], mine: Value, theirs: Value) -> (Fields, Fields, Past) {
        let map = |value: Value| value.as_object().unwrap().clone();
        let entries = entries.iter().map(|(stamp, card)| Entry { at: stamp.split('-').next().unwrap().into(), version: card::is_a_version(stamp), card: map(card.clone()) }).collect();
        (map(mine), map(theirs), Past { entries })
    }

    /// Reading, days finished, aside: put together without a proof, each by its rule.
    #[test]
    fn the_marks_of_reading_are_put_together() {
        let one = |mine: Value, theirs: Value| {
            let (mine, theirs, past) = who_case(&[], mine, theirs);
            let made = card_of(&mine, &theirs, &past, &|_| true, false).unwrap();
            assert_eq!(card_of(&theirs, &mine, &past, &|_| true, false).unwrap(), made, "the same whichever is first");
            assert_eq!(card_of(&made, &theirs, &past, &|_| true, false).unwrap(), made, "and once more changes nothing");
            made
        };
        let at = |day: u32| format!("2026-12-{day:02}T10:00:00Z");
        // days of both; read wins over a place, and over aside
        let made = one(
            json!({ "finished": ["2026-01-02"], "reading": { "status": "read" }, "changed": { "finished": at(1), "reading": at(1) } }),
            json!({ "finished": ["2025-05-05"], "reading": { "status": "reading", "percent": 40 }, "aside": at(2), "changed": { "finished": at(2), "reading": at(2), "aside": at(2) } }),
        );
        assert_eq!((texts(made.get("finished")), made["reading"]["status"].as_str(), made.get("aside")), (vec!["2025-05-05".to_string(), "2026-01-02".into()], Some("read"), None));
        assert_eq!(made["changed"]["finished"], json!(at(2)));
        // two places: the later; a mark taken off last stays off
        let made = one(
            json!({ "reading": { "status": "reading", "percent": 70 }, "changed": { "reading": at(1) } }),
            json!({ "reading": { "status": "reading", "percent": 40 }, "changed": { "reading": at(2) } }),
        );
        assert_eq!(made["reading"]["percent"], json!(40));
        assert_eq!(one(json!({ "changed": { "reading": at(3) } }), json!({ "reading": { "status": "read" }, "changed": { "reading": at(2) } })).get("reading"), None);
        assert_eq!(one(json!({ "changed": { "reading": at(1) } }), json!({ "reading": { "status": "read" }, "changed": { "reading": at(2) } }))["reading"]["status"], json!("read"));
    }

    /// What proves a change, and what does not.
    #[test]
    fn who_changed_a_field_is_proven_or_unknown() {
        let (a, b) = ("2026-12-01T10:00:00Z", "2026-12-02T10:00:00Z");
        let who = |entries: &[(&str, Value)], mine: Value, theirs: Value| {
            let (mine, theirs, past) = who_case(entries, mine, theirs);
            let explained = past.explained(&mine, &theirs);
            match past.who(&mine, &theirs, "publisher", &explained) {
                Who::One(Side::Original) => "mine",
                Who::One(Side::Copy) => "theirs",
                Who::Both(_) => "both",
                Who::Unknown => "unknown",
            }
        };
        let card = |publisher: &str, date: &str| json!({ "publisher": publisher, "changed": { "publisher": date } });
        let none = json!({});
        // one never had it, and the other gave it: only the entry of that change says so
        assert_eq!((who(&[], card("X", a), none.clone()), who(&[], none.clone(), card("X", a))), ("unknown", "unknown"));
        let given = [("20261201T100000Z", none.clone())];
        assert_eq!((who(&given, card("X", a), none.clone()), who(&given, none.clone(), card("X", a))), ("mine", "theirs"));
        // a value with no date on either side proves nothing, dates alone neither
        assert_eq!(who(&[], json!({ "publisher": "X" }), none.clone()), "unknown");
        assert_eq!(who(&[], card("X", a), card("Y", b)), "unknown");
        // the entry of the change holds what the other still says
        assert_eq!(who(&[("20261202T100000Z", card("X", a))], card("Y", b), card("X", a)), "mine");
        assert_eq!(who(&[("20261202T100000Z", card("X", a)), ("20261201T100000Z", none.clone())], card("Y", b), none.clone()), "mine", "two changes back");
        assert_eq!(who(&[("20261202T100000Z", none.clone()), ("20261201T100000Z", none.clone())], card("X", a), card("Y", b)), "both");
        // an entry that holds the value and that no change explains: it was taken back
        assert_eq!(who(&[("20261205T000000Z", card("X", a))], none.clone(), card("X", a)), "unknown");
        // one kept before two versions were put together says nothing
        assert_eq!(who(&[("20261201T100000Z", none.clone()), ("20261205T000000Z-copy", card("X", a))], none, card("X", a)), "theirs");
    }

    /// The names of the tools, and not those of a copy made by hand.
    #[test]
    fn what_is_taken_for_another_version() {
        for name in ["book (conflicted copy 2026-12-12).json", "book-LAPTOP.json", "book-DESKTOP-4F2.json", "book (1).json", "book 2.json", "book.sync-conflict-20261212-101112-ABCDEFG.json"] {
            assert!(is_version_of(name, CARD_FILE), "{name}");
        }
        for name in ["book.json", "book - Copy.json", "book-old.json", "book old.json", "book (mine).json", "book2.json", "book-1.json", "notes (1).json", "book (1).txt", "bookmarks (1).json"] {
            assert!(!is_version_of(name, CARD_FILE), "{name}");
        }
    }

    /// The notes of both computers, one removed on one side; taken back.
    #[test]
    fn the_notes_of_a_book_are_put_together() {
        let two = two("notes");
        let put = |on: &Computer, text: &str, now: i64| notes::put(&on.library, &on.data, on.id(), &notes::tests::highlight(text, 0.3), now).unwrap();
        let first = put(&two.a, "the first", NOW - DAY);
        copy_tree(&two.a.library, &two.b.library);
        let base = tree(&two.a.library);
        put(&two.a, "of A", NOW);
        notes::remove(&two.b.library, &two.b.data, two.b.id(), &first.id, NOW + 10).unwrap();
        put(&two.b, "of B", NOW + 60);
        let two = Two { base, ..two };
        let (mine, theirs) = (fs::read(two.a.dir().join(NOTES_FILE)).unwrap(), fs::read(two.b.dir().join(NOTES_FILE)).unwrap());
        two.carry(&two.b, &two.a);
        let done = two.a.put_all(NOW + DAY);
        assert_eq!((done.changed.merged, done.notes.as_slice()), (1, [two.a.id()].as_slice()));
        let texts = |on: &Computer| -> BTreeSet<String> { notes::get(&on.library, &on.data, on.id()).unwrap().into_iter().map(|note| note.text).collect() };
        assert_eq!(texts(&two.a), BTreeSet::from(["of A".to_string(), "of B".into()]));
        assert_eq!(two.a.versions(NOTES_FILE), [theirs, mine.clone()]);
        assert_eq!(two.a.turn(true).count, 1);
        assert_eq!(fs::read(two.a.dir().join(NOTES_FILE)).unwrap(), mine);
        assert_eq!(two.a.turn(false).count, 1);
        assert_eq!(texts(&two.a), BTreeSet::from(["of A".to_string(), "of B".into()]));
        two.end();
    }

    /// A shelf, a field of one's own, a goal and what is remembered of a reader, all at once.
    #[test]
    fn the_small_files_of_the_library_are_put_together() {
        let two = two("own");
        let write = |on: &Computer, path: &str, value: Value| {
            let at = on.library.join(path);
            fs::create_dir_all(at.parent().unwrap()).unwrap();
            fs::write(at, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
        };
        let shelf = |books: &[&str], name: &str, day: u32| json!({ "id": "s1", "name": name, "kind": "", "books": books, "pinned": false, "created": "2026-01-01T00:00:00Z", "changed": format!("2026-12-{day:02}T00:00:00Z") });
        write(&two.a, ".armarius/shelves/s1.json", shelf(&["mort", "x"], "Old name", 1));
        write(&two.a, ".armarius/shelves/s1 (1).json", shelf(&["y", "mort"], "New name", 2));
        // (a shelf duplicated by hand under a name of its own is no copy)
        write(&two.a, ".armarius/shelves/mine.json", shelf(&["z"], "Mine", 3));
        write(&two.a, ".armarius/readers/k1.json", json!({ "key": "k1", "name": "Kobo", "profile": "kobo", "seenAt": "2026-12-02T00:00:00Z", "books": ["x"], "mailed": ["a"] }));
        write(
            &two.a,
            ".armarius/readers/k1-LAPTOP.json",
            json!({ "key": "k1", "name": "Kobo", "profile": "kobo", "seenAt": "2026-12-01T00:00:00Z", "books": ["y"], "owner": "Someone", "mailed": ["b"] }),
        );
        let done = two.a.put_all(NOW);
        assert!(done.shelves && done.changed.is_empty());
        let read = |path: &str| -> Value { serde_json::from_slice(&fs::read(two.a.library.join(path)).unwrap()).unwrap() };
        let made = read(".armarius/shelves/s1.json");
        assert_eq!((&made["name"], &made["books"]), (&json!("New name"), &json!(["y", "mort", "x"])));
        assert!(!two.a.library.join(".armarius/shelves/s1 (1).json").exists() && two.a.library.join(".armarius/shelves/mine.json").exists());
        let reader = read(".armarius/readers/k1.json");
        assert_eq!((&reader["books"], &reader["owner"], &reader["mailed"]), (&json!(["x"]), &json!("Someone"), &json!(["a", "b"])));
        assert_eq!(fs::read_dir(two.a.library.join(OWN_HISTORY)).unwrap().count(), 4, "both versions of both");
        assert!(undo::last(&two.a.data, &two.a.library, true).unwrap().is_none(), "not a gesture");
        // two owners given to one reader, or two colours: nothing says which came last
        write(&two.a, ".armarius/readers/k1 (1).json", json!({ "key": "k1", "name": "Kobo", "profile": "kobo", "seenAt": "2026-12-05T00:00:00Z", "books": ["x"], "owner": "Someone else" }));
        // a shelf filled by a search and one filled by hand: left
        write(
            &two.a,
            ".armarius/shelves/s1 (1).json",
            json!({ "id": "s1", "name": "S", "kind": "", "books": [], "search": { "words": "x" }, "pinned": false, "created": "", "changed": "2026-12-09T00:00:00Z" }),
        );
        let before = tree(&two.a.library);
        two.a.put_all(NOW);
        assert_eq!(tree(&two.a.library), before);
        two.end();
    }

    /// Two cards that say the same, byte for byte or written otherwise: the copy goes, nothing is
    /// said.
    #[test]
    fn a_copy_that_says_the_same_goes() {
        let two = two("identical");
        let dir = two.a.dir();
        fs::copy(dir.join(CARD_FILE), dir.join("book (1).json")).unwrap();
        fs::write(dir.join("book (3).json"), serde_json::to_vec(&serde_json::from_slice::<Value>(&fs::read(dir.join(CARD_FILE)).unwrap()).unwrap()).unwrap()).unwrap();
        // (another book's card is not a version of this one)
        let mut other = Card::read(&dir).unwrap();
        other.id = "another".into();
        fs::write(dir.join("book (2).json"), card::json_bytes(&other).unwrap()).unwrap();
        let done = two.a.put_all(NOW);
        assert_eq!((done.changed.merged, two.a.conflicts().len()), (0, 1));
        assert!(!dir.join("book (1).json").exists() && !dir.join("book (3).json").exists() && dir.join("book (2).json").exists() && !dir.join(HISTORY_DIR).exists());
        two.end();
    }

    /// A change both computers have, taken back on one: its card comes to the other before the
    /// earlier versions that say so, and seems older only. It is not made to go without a word.
    #[test]
    fn a_change_taken_back_whose_history_is_late_is_left() {
        let mut two = two("late");
        two.b.edit(NOW, |edit| edit.publisher = Some("Gollancz".into()));
        two.carry(&two.b, &two.a);
        two.a.scan();
        two.base = tree(&two.a.library);
        two.b.edit(NOW + 60, |edit| edit.tags = vec!["death".into()]);
        edit::undo(&two.a.library, &two.a.data, two.a.id()).unwrap();
        assert_eq!(two.a.card().get("publisher"), None);
        fs::write(two.b.dir().join(copy_name(CARD_FILE)), fs::read(two.a.dir().join(CARD_FILE)).unwrap()).unwrap();
        let before = tree(&two.b.library);
        let done = two.b.put_all(NOW + DAY);
        assert_eq!((done.changed.merged, two.b.conflicts().len()), (0, 1));
        assert_eq!(tree(&two.b.library), before);
        two.end();
    }

    /// One put together before that the tool brings again goes, and what was changed since can
    /// still be taken back.
    #[test]
    fn a_copy_that_comes_again_goes_and_stops_no_undo() {
        let two = two("again");
        two.a.edit(NOW, |edit| edit.publisher = Some("Gollancz".into()));
        two.b.edit(NOW + 60, |edit| edit.tags = vec!["death".into()]);
        two.carry(&two.b, &two.a);
        let copy = two.a.dir().join(copy_name(CARD_FILE));
        let bytes = fs::read(&copy).unwrap();
        assert_eq!(two.a.put_all(NOW + DAY).changed.merged, 1);
        two.a.edit(NOW + 2 * DAY, |edit| edit.rating = Some(4.0));
        let before = tree(&two.a.dir());
        fs::write(&copy, &bytes).unwrap();
        let done = two.a.put_all(NOW + 3 * DAY);
        assert_eq!((done.changed.merged, two.a.conflicts().len(), copy.exists()), (0, 0, false));
        assert_eq!(tree(&two.a.dir()), before);
        assert_eq!(edit::details(&two.a.library, &two.a.data, two.a.id()).unwrap().history, 1);
        two.end();
    }

    /// The card cannot be written: nothing was put together, and the last change can be undone.
    #[test]
    fn a_card_that_cannot_be_written_stops_no_undo() {
        let two = two("refused");
        two.a.edit(NOW, |edit| edit.publisher = Some("Gollancz".into()));
        let dir = two.a.dir();
        let own = fs::read(dir.join(CARD_FILE)).unwrap();
        let refused = |written: &[u8]| {
            let refused: AppResult<Option<()>> = card::keeping_versions(&dir, &own, || {
                card::keep_versions(&dir, CARD_FILE, &own, b"{ }", NOW + DAY)?;
                fs::write(dir.join(CARD_FILE), written).unwrap();
                Err(AppError::new("cardChanged", ""))
            });
            assert_eq!(refused.unwrap_err().code, "cardChanged");
        };
        // (said to have failed, and written all the same: the card as it was is kept)
        refused(b"{}");
        assert!(two.a.versions(CARD_FILE).contains(&own));
        for stamp in stamps(&dir).iter().filter(|stamp| card::is_a_version(stamp)) {
            card::forget_entry(&dir, stamp);
        }
        fs::write(dir.join(CARD_FILE), &own).unwrap();
        refused(&own);
        assert_eq!((stamps(&dir), two.a.versions(CARD_FILE).len()), (vec![card::stamp(NOW)], 0));
        edit::undo(&two.a.library, &two.a.data, two.a.id()).unwrap();
        assert_eq!(two.a.card().get("publisher"), None);
        two.end();
    }

    const CUT_ROOT: &str = "ARMARIUS_TOGETHER_ROOT";
    const CUT_BACK: &str = "ARMARIUS_TOGETHER_BACK";

    /// What the test below runs in another process, ended at the `ARMARIUS_CUT_AT`-th step.
    #[test]
    #[ignore = "run by a_process_killed_at_each_step_loses_neither_version"]
    fn cut_worker() {
        let Some(root) = std::env::var_os(CUT_ROOT).map(PathBuf::from) else { return };
        put_all(&root.join("library"), &root.join("data"), NOW + DAY, &no_bin).unwrap();
    }

    /// What the test below runs in another process: the last gesture turned, ended at the
    /// `ARMARIUS_CUT_AT`-th step.
    #[test]
    #[ignore = "run by two_versions_killed_are_known_by_either_key"]
    fn turn_worker() {
        let Some(root) = std::env::var_os(CUT_ROOT).map(PathBuf::from) else { return };
        let computer = Computer { library: root.join("library"), data: root.join("data") };
        computer.turn(std::env::var_os(CUT_BACK).is_some());
    }

    /// A card and notes put together, then taken back or done again by a program killed at any step;
    /// then either key. The two files are as if it had not been killed, both versions of each are in
    /// `history/` still, and nothing says "changed since". A third version of the card too, put together at
    /// the same time: two steps of the gesture on one file.
    #[test]
    fn two_versions_killed_are_known_by_either_key() {
        let mut wrong = Vec::new();
        for (copies, back) in [(1, true), (1, false), (2, true), (2, false)] {
            for at in 1.. {
                let mut ended = false;
                for other_key in [false, true] {
                    let two = two(&format!("turned-cut-{copies}-{back}-{other_key}"));
                    let put = |on: &Computer, text: &str| notes::put(&on.library, &on.data, on.id(), &notes::tests::highlight(text, 0.3), NOW).unwrap();
                    let base = fs::read(two.a.dir().join(CARD_FILE)).unwrap();
                    two.a.edit(NOW, |edit| edit.publisher = Some("Gollancz".into()));
                    two.b.edit(NOW + 60, |edit| edit.tags = vec!["death".into()]);
                    put(&two.a, "of A");
                    put(&two.b, "of B");
                    let files = || [CARD_FILE, NOTES_FILE].map(|file| fs::read(two.a.dir().join(file)).unwrap());
                    let (mine, theirs) = (files(), [CARD_FILE, NOTES_FILE].map(|file| fs::read(two.b.dir().join(file)).unwrap()));
                    two.carry(&two.b, &two.a);
                    let mut third = theirs[0].clone();
                    if copies == 2 {
                        // (of a third computer, which changed the language alone, and kept the card as it was)
                        let mut card = Card::parse(&two.a.dir(), &base).unwrap();
                        card.languages = vec!["fra".into()];
                        card.changed.insert("languages".into(), card::iso(NOW + 120));
                        third = card::json_bytes(&card).unwrap();
                        fs::write(two.a.dir().join("book (conflicted copy 2026-12-13).json"), &third).unwrap();
                        fs::write(two.a.dir().join(HISTORY_DIR).join(format!("{}-{CARD_FILE}", card::stamp(NOW + 120))), &base).unwrap();
                    }
                    assert!(two.a.put_all(NOW + DAY).changed.merged > 0);
                    let both = files();
                    let card = Card::parse(&two.a.dir(), &both[0]).unwrap();
                    assert_eq!((card.publisher.as_deref(), &card.tags[..]), (Some("Gollancz"), &["death".to_string()][..]));
                    assert_eq!(card.languages, [if copies == 1 { "eng" } else { "fra" }]);
                    assert!(both.iter().zip(&mine).all(|(both, mine)| both != mine));
                    if !back {
                        assert!(two.a.turn(true).left.is_empty());
                        assert_eq!(files(), mine);
                    }
                    index::close(&two.a.data);
                    let mut program = std::process::Command::new(std::env::current_exe().unwrap());
                    program.args(["--exact", "folder::together::tests::turn_worker", "--ignored", "--test-threads=1", "--quiet"]);
                    program.env(CUT_ROOT, two.a.library.parent().unwrap()).env("ARMARIUS_CUT_AT", at.to_string());
                    if back {
                        program.env(CUT_BACK, "1");
                    }
                    if program.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().unwrap().success() {
                        assert_eq!(files(), if back { mine } else { both });
                        ended = true;
                        two.end();
                        break;
                    }
                    two.a.scan();
                    let first = if other_key { !back } else { back };
                    for (n, key) in [first, !first, first].into_iter().enumerate() {
                        let left: Vec<&str> = two.a.turn(key).left.iter().map(|left| left.error.code).collect();
                        let now = files();
                        let wanted = if key { &mine } else { &both };
                        let kept = (0..2).all(|file| {
                            let versions = two.a.versions([CARD_FILE, NOTES_FILE][file]);
                            versions.contains(&mine[file]) && versions.contains(&theirs[file]) && (file == 1 || versions.contains(&third))
                        });
                        if !left.is_empty() || now != *wanted || !kept {
                            wrong.push(format!(
                                "{copies}, back: {back}, other key: {other_key}, cut at {at}, turn {n}: card {}, notes {}, kept {kept}, left {left:?}",
                                now[0] == wanted[0],
                                now[1] == wanted[1]
                            ));
                        }
                    }
                    two.end();
                }
                if ended {
                    assert!(at > 5, "{at} steps to be cut at");
                    break;
                }
            }
        }
        assert!(wrong.is_empty(), "{} wrong\n{}", wrong.len(), wrong.join("\n"));
    }

    /// Killed at each step of the putting together of two cards and of two files of notes: what either version said is still in the library, and the next pass ends the
    /// work as if nothing had happened.
    #[test]
    fn a_process_killed_at_each_step_loses_neither_version() {
        for case in ["card", "notes"] {
            let mut ended = false;
            let mut cuts = 0;
            for at in 1..30 {
                let two = two(&format!("cut-{case}-{at}"));
                let put = |on: &Computer, text: &str| notes::put(&on.library, &on.data, on.id(), &notes::tests::highlight(text, 0.3), NOW).unwrap();
                match case {
                    "card" => {
                        two.a.edit(NOW, |edit| edit.publisher = Some("Gollancz".into()));
                        two.b.edit(NOW + 60, |edit| edit.tags = vec!["death".into()]);
                    }
                    _ => {
                        put(&two.a, "of A");
                        put(&two.b, "of B");
                    }
                }
                let file = if case == "notes" { NOTES_FILE } else { CARD_FILE };
                let versions = [fs::read(two.a.dir().join(file)).unwrap(), fs::read(two.b.dir().join(file)).unwrap()];
                two.carry(&two.b, &two.a);
                two.a.scan();
                index::close(&two.a.data);
                let status = std::process::Command::new(std::env::current_exe().unwrap())
                    .args(["--exact", "folder::together::tests::cut_worker", "--ignored", "--test-threads=1", "--quiet"])
                    .env(CUT_ROOT, two.a.library.parent().unwrap())
                    .env("ARMARIUS_CUT_AT", at.to_string())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status()
                    .unwrap();
                ended = status.success();
                cuts += usize::from(!ended);
                let after = tree(&two.a.library);
                for version in &versions {
                    assert!(after.values().any(|bytes| bytes == version), "{case} cut at {at}: a version is lost: {:?}", after.keys());
                }
                assert!(after.iter().any(|(_, bytes)| bytes == EPUB), "{case} cut at {at}: the book is lost");
                // the next opening
                two.a.put_all(NOW + 2 * DAY);
                let books = index::load(&two.a.data).unwrap();
                assert_eq!((books.len(), two.a.conflicts().len()), (1, 0), "{case} cut at {at}");
                if case == "card" {
                    assert_eq!((two.a.card()["publisher"].as_str(), tags(&two.a.card())), (Some("Gollancz"), vec!["death".to_string()]), "cut at {at}");
                } else {
                    let texts: BTreeSet<String> = notes::get(&two.a.library, &two.a.data, two.a.id()).unwrap().into_iter().map(|note| note.text).collect();
                    assert_eq!(texts, BTreeSet::from(["of A".into(), "of B".into()]), "cut at {at}");
                }
                two.end();
                if ended {
                    break;
                }
            }
            assert!(ended && cuts >= 4, "{case}: {cuts} cuts");
        }
    }
}
