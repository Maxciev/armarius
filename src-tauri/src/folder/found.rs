//! What a reading of the whole folder found that is no book, as "My library" shows it, and what
//! the user does with each:
//!
//! - a copy a sync tool left after a conflict (`book (conflicted copy).json`, `cover-LAPTOP.jpg`,
//!   `Mort.sync-conflict-….epub`…): for a card, the two side by side, field by field, and one of
//!   them kept or both changes where they do not cross; for any other file, which one is kept.
//!   The one not kept goes to the bin;
//! - a file a cut left half written (`….part`): what it was to become, and to the bin;
//! - a book's folder an adding cut before its card (`Author/Title/`): what it holds, and either
//!   added as a book, by the adding's own way, or to the bin.
//!
//! And, named only, the folders whose card has the id of another book: two folders are not one
//! book, and only one of them is shown (session CR1 of the audit).
//!
//! "The bin" is the system's recycle bin, or the library's own where the disk has none (`bin`).
//! Nothing here deletes for good, and nothing is written but by one of these gestures. Each takes
//! a path the window had from `found`, and refuses one that is not of the kind it settles.
//!
//! First, the books a taking in could not take in (another program held their file): named,
//! where they are, and taken in when this is asked, as soon as their files can be read, by the
//! taking in's own way (`adopt::take_in_left`). The window asks this at each start: such a book
//! comes by itself (session 75a of the audit).

use super::bin::{self, Gone, Kind};
use super::card::{self, CARD_FILE, COVER_FILE, Card, HISTORY_DIR, Open};
use super::together::{Past, Who};
use super::{add, index, stat};
use crate::bookfile;
use crate::error::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

/// What the last reading of the whole folder found that is no book, still there.
#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub conflicts: Vec<Conflict>,
    pub unfinished: Vec<Unfinished>,
    /// Books' folders whose card cannot be read.
    pub unreadable: Vec<String>,
    /// Books' folders whose card has the id of another book, the one that is shown.
    pub copies: Vec<Copy>,
    /// The files of the books a taking in could not take in, where they are, once those that
    /// can be read now were taken in (`adopt::take_in_left`).
    pub left: Vec<Seen>,
}

/// A folder whose card has the id of the book in another one.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Copy {
    pub folder: String,
    /// The folder of the book that is shown.
    pub of: String,
    #[serde(skip)]
    pub id: String,
    #[serde(skip)]
    pub title: String,
}

/// The folders whose card has the id of a book in another, as they are now: those of these ids,
/// or all of them.
pub fn copies(library: &Path, data: &Path, ids: Option<&[&str]>) -> AppResult<Vec<Copy>> {
    let mut out = Vec::new();
    for index::Copied { folder, id } in index::strays_found(data)?.copies {
        if ids.is_some_and(|ids| !ids.contains(&id.as_str())) {
            continue;
        }
        let Some(card) = Card::read(&library.join(&folder)).ok().filter(|card| card.id == id) else { continue };
        let Some(shown) = index::by_card_id(data, &id)?.map(|place| place.folder) else { continue };
        if super::names::key(&shown) != super::names::key(&folder) && Card::read(&library.join(&shown)).is_ok_and(|card| card.id == id) {
            out.push(Copy { folder, of: shown, id, title: card.title });
        }
    }
    Ok(out)
}

/// A file as the page shows it.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Seen {
    /// Its path in the library, with `/`.
    pub path: String,
    pub size: u64,
    /// When it last changed, in milliseconds since 1970.
    pub modified: i64,
}

fn seen(library: &Path, path: &str) -> Option<Seen> {
    let (modified, size) = stat(&library.join(path))?;
    Some(Seen { path: path.to_string(), size, modified })
}

/// What a conflict copy is a copy of.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Of {
    /// A book's card.
    Card,
    /// A file of a book that its card names.
    BookFile,
    /// A book's cover.
    Cover,
    /// Anything else: an entry of `history/`, a shelf, a file of `extras/`.
    Other,
}

/// One of the two cards, or files, of a conflict.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Side {
    /// The file under its own name (`book.json`).
    Original,
    /// The copy the sync tool left beside it.
    Copy,
}

/// A field of a card where the two cards differ.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Field {
    /// Its name in the card (`title`, `authors`, `series`…).
    pub name: String,
    /// Its value in each card; absent where the card has none.
    pub original: Option<Value>,
    pub copy: Option<Value>,
    /// The card that changed it, where it can be told (from the version both came from, kept
    /// in `history/`, or else from the dates each card gives its fields): "keep both changes"
    /// takes that one. None where both changed it, or it cannot be told: the user chooses.
    pub changed_by: Option<Side>,
}

/// A copy a sync tool left beside a file it could not reconcile with another device's.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Conflict {
    pub copy: Seen,
    pub of: Of,
    /// The file it is a copy of, when one is beside it.
    pub original: Option<Seen>,
    /// The book's folder it is in (`Author/Title`), when it is in one.
    pub book: Option<String>,
    /// For a card: where the two differ, field by field.
    pub fields: Vec<Field>,
    /// For a card: how many fields are the same in both.
    pub same: usize,
    /// For a card: the copy, or the card under its own name, does not read as a card.
    pub copy_unreadable: bool,
    pub original_unreadable: bool,
}

/// What a file a cut left half written was to become.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Becomes {
    Card,
    Cover,
    BookFile,
    /// An entry of a book's `history/`.
    History,
    /// Another of Armarius's files: a shelf, a reader's, the library's own.
    Other,
}

/// A file a cut left half written, or a book's folder an adding cut before its card.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Unfinished {
    /// As the reading gave it: a file's path, or a folder's ending with `/`.
    pub path: String,
    /// A book's folder with no card.
    pub folder: bool,
    /// For a file: its size and date.
    pub file: Option<Seen>,
    /// For a file: the path of the file it was to become, what that is, and whether that file
    /// is there, whole (the half-written one is then of no use).
    pub becomes: Option<String>,
    pub becomes_what: Option<Becomes>,
    pub whole_there: bool,
    /// For a folder: what it holds (its files, `….part` included, as paths in the library).
    pub holds: Vec<Seen>,
    /// For a folder: whether it holds a book's file whole, which can be added as a book.
    pub addable: bool,
}

/// What the last reading of the whole folder found that is no book, as it is now: what was
/// settled, or went, since is left out. Before it, the books a taking in left are taken in where
/// they can be now, and those still left named (`adopt::take_in_left`).
pub fn found(library: &Path, data: &Path) -> AppResult<Found> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let left = super::adopt::take_in_left(library, now).iter().filter_map(|file| seen(library, &file.path)).collect();
    let strays = index::strays_found(data)?;
    let conflicts = strays.conflicts.iter().filter_map(|path| conflict(library, path)).collect();
    let unfinished = strays.unfinished.iter().filter_map(|path| unfinished(library, path)).collect();
    let unreadable = strays.unreadable.into_iter().filter(|folder| library.join(folder).join(CARD_FILE).is_file() && Card::read(&library.join(folder)).is_err()).collect();
    Ok(Found { conflicts, unfinished, unreadable, copies: copies(library, data, None)?, left })
}

// ---------------------------------------------------------------- Paths

/// A path the window gives back, as a path in the library: never one that leads out of it, nor
/// into the library's bin.
fn inside(library: &Path, path: &str) -> AppResult<PathBuf> {
    let refused = || AppError::new("notAStray", path);
    let trimmed = path.trim_end_matches('/');
    let parts: Vec<&str> = Path::new(trimmed)
        .components()
        .map(|c| match c {
            Component::Normal(name) => name.to_str(),
            _ => None,
        })
        .collect::<Option<_>>()
        .ok_or_else(refused)?;
    if parts.is_empty() || trimmed.replace('\\', "/").starts_with(".armarius/bin") {
        return Err(refused());
    }
    Ok(library.join(trimmed))
}

/// `name` → (its stem, its extension in small letters, or "" when it has none).
fn split(name: &str) -> (String, String) {
    let lower = name.to_lowercase();
    match lower.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => (stem.to_string(), extension.to_string()),
        _ => (lower, String::new()),
    }
}

/// The path in the library of a file of the same folder as `path` named `name`.
fn beside(path: &str, name: &str) -> String {
    match path.rsplit_once('/') {
        Some((folder, _)) => format!("{folder}/{name}"),
        None => name.to_string(),
    }
}

/// The book's folder (`Author/Title`) a path is in, when it is in one: two levels under the
/// library, with a card.
fn book_of(library: &Path, path: &str) -> Option<String> {
    let mut parts = path.split('/');
    let (author, title) = (parts.next()?, parts.next()?);
    parts.next()?;
    (!author.starts_with('.') && library.join(author).join(title).join(CARD_FILE).is_file()).then(|| format!("{author}/{title}"))
}

/// The file a conflict copy is a copy of: in its folder, of the same extension, not a copy
/// itself, the one whose name begins the copy's at most length ("book.json" for "book
/// (conflicted copy).json", "book-LAPTOP.json", "book.sync-conflict-….json").
fn original_of(library: &Path, copy: &str) -> Option<String> {
    let path = library.join(copy);
    let dir = path.parent()?;
    let name = path.file_name()?.to_string_lossy().into_owned();
    let (stem, extension) = split(&name);
    let in_book = dir.join(CARD_FILE).is_file();
    let mut best: Option<(usize, String)> = None;
    for entry in fs::read_dir(dir).ok()?.flatten() {
        let other = entry.file_name().to_string_lossy().into_owned();
        if other == name || other.ends_with(crate::durable::PART) || !entry.file_type().is_ok_and(|t| t.is_file()) || index::is_conflict_copy(&other, in_book) {
            continue;
        }
        let (other_stem, other_extension) = split(&other);
        if other_extension == extension && other_stem.len() < stem.len() && stem.starts_with(&other_stem) && best.as_ref().is_none_or(|(len, _)| other_stem.len() > *len) {
            best = Some((other_stem.len(), other));
        }
    }
    best.map(|(_, other)| beside(copy, &other))
}

fn is_named(name: &str, own: &str) -> bool {
    name.eq_ignore_ascii_case(own)
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

// ---------------------------------------------------------------- Conflict copies

/// What a conflict copy is, as the page shows it; None when it is no longer there.
fn conflict(library: &Path, path: &str) -> Option<Conflict> {
    inside(library, path).ok()?;
    let copy = seen(library, path)?;
    let original = original_of(library, path);
    let book = book_of(library, path);
    let in_own_folder = |own: &str| book.is_some() && original.as_deref().is_some_and(|o| is_named(file_name(o), own) && path.matches('/').count() == 2);
    let of = if in_own_folder(CARD_FILE) {
        Of::Card
    } else if in_own_folder(COVER_FILE) {
        Of::Cover
    } else if let (Some(book), Some(original)) = (&book, &original)
        && path.matches('/').count() == 2
        && Card::read(&library.join(book)).is_ok_and(|card| card.files.iter().any(|f| f.name == file_name(original)))
    {
        Of::BookFile
    } else {
        Of::Other
    };
    let mut conflict = Conflict { copy, of, original: original.as_deref().and_then(|o| seen(library, o)), book, fields: vec![], same: 0, copy_unreadable: false, original_unreadable: false };
    if of == Of::Card {
        let read = |path: &str| fs::read(library.join(path)).ok().and_then(|bytes| card_fields(&bytes));
        let (mine, theirs) = (original.as_deref().and_then(read), read(path));
        conflict.original_unreadable = mine.is_none();
        conflict.copy_unreadable = theirs.is_none();
        if let (Some(mine), Some(theirs)) = (mine, theirs) {
            let (fields, same) = compared(&library.join(conflict.book.as_deref().unwrap_or_default()), &mine, &theirs);
            conflict.fields = fields;
            conflict.same = same;
        }
    }
    Some(conflict)
}

/// A card's fields, as JSON: None when the bytes are not a card (not an object, or no id).
pub(super) fn card_fields(bytes: &[u8]) -> Option<Map<String, Value>> {
    let fields: Map<String, Value> = serde_json::from_slice(bytes).ok()?;
    serde_json::from_value::<Card>(Value::Object(fields.clone())).ok().filter(|card| !card.id.is_empty())?;
    Some(super::fields::apart(fields))
}

/// The fields of a card that say how the others came to be, and are not shown: when each was
/// changed, and where its value comes from. "Keep both changes" takes each one's entry from the
/// card whose value it keeps.
const BOOKKEEPING: [&str; 2] = ["changed", "sources"];

/// The field whose date of change (`changed`) dates this one: the sorting keys go with what they
/// sort.
fn dated_by(field: &str) -> &str {
    match field {
        "sortTitle" => "title",
        "authorSort" => "authors",
        other => other,
    }
}

pub(super) fn when_changed<'a>(card: &'a Map<String, Value>, field: &str) -> Option<&'a str> {
    card.get("changed")?.get(dated_by(field))?.as_str()
}

/// The version both cards came from: among the entries of the book's `history/` of the same
/// book, the one that holds, for the most fields where the two differ, the value of one or the
/// other (a field both changed holds neither); the newest of those. None when none holds any.
fn base_of(dir: &Path, mine: &Map<String, Value>, theirs: &Map<String, Value>) -> Option<Map<String, Value>> {
    let differ: Vec<&String> = mine.keys().chain(theirs.keys()).filter(|k| !BOOKKEEPING.contains(&k.as_str()) && mine.get(*k) != theirs.get(*k)).collect();
    let mut best: Option<(usize, Map<String, Value>)> = None;
    for base in card::history(dir).into_iter().rev().filter(|entry| !card::is_a_version(&entry.stamp)).filter_map(|entry| fs::read(&entry.card).ok().and_then(|bytes| card_fields(&bytes))) {
        if base.get("id") != mine.get("id") {
            continue;
        }
        let holds = differ.iter().filter(|k| base.get(**k) == mine.get(**k) || base.get(**k) == theirs.get(**k)).count();
        if holds > 0 && best.as_ref().is_none_or(|(most, _)| holds > *most) {
            best = Some((holds, base));
        }
    }
    best.map(|(_, base)| base)
}

/// The order the page shows a card's fields in, as a book's page does; the others after, by name.
const ORDER: [&str; 21] = [
    "title", "sortTitle", "authors", "authorSort", "series", "cycle", "tags", "languages", "published", "publisher", "identifiers", "description", "rating", "reading", "aside", "finished", "cover",
    "files", "organized", "added", "origin",
];

/// The fields where the two cards differ, in the order a book's page has them, and how many are
/// the same.
pub(super) fn compare(mine: &Map<String, Value>, theirs: &Map<String, Value>, base: Option<&Map<String, Value>>) -> (Vec<Field>, usize) {
    let mut names: Vec<&String> = mine.keys().collect();
    names.extend(theirs.keys().filter(|k| !mine.contains_key(*k)));
    names.sort_by_key(|name| (ORDER.iter().position(|o| o == name).unwrap_or(ORDER.len()), name.as_str()));
    let (mut fields, mut same) = (Vec::new(), 0);
    for name in names.into_iter().filter(|k| !BOOKKEEPING.contains(&k.as_str())) {
        let (original, copy) = (mine.get(name), theirs.get(name));
        if original == copy {
            same += 1;
            continue;
        }
        let changed_by = match base {
            // the one that kept the value they both came from did not change it
            Some(base) if base.get(name) == original => Some(Side::Copy),
            Some(base) if base.get(name) == copy => Some(Side::Original),
            Some(_) => None,
            // no version both came from: the card that dated its change, if only one did
            None => match (when_changed(mine, name), when_changed(theirs, name)) {
                (Some(_), None) => Some(Side::Original),
                (None, Some(_)) => Some(Side::Copy),
                _ => None,
            },
        };
        fields.push(Field { name: name.clone(), original: original.cloned(), copy: copy.cloned(), changed_by });
    }
    (fields, same)
}

/// `compare`, for two cards of the book in `dir`: who changed each field as its earlier versions
/// prove it (`together::Past`); where they prove nothing, as the version nearest to both says.
fn compared(dir: &Path, mine: &Map<String, Value>, theirs: &Map<String, Value>) -> (Vec<Field>, usize) {
    let (mut fields, same) = compare(mine, theirs, base_of(dir, mine, theirs).as_ref());
    let past = Past::of(dir, mine.get("id").unwrap_or(&Value::Null));
    let explained = past.explained(mine, theirs);
    for field in &mut fields {
        match past.who(mine, theirs, &field.name, &explained) {
            Who::One(side) => field.changed_by = Some(side),
            Who::Both(_) => field.changed_by = None,
            Who::Unknown => {}
        }
    }
    (fields, same)
}

/// How a conflict is settled.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Keep {
    /// The file under its own name; the copy goes to the bin.
    Original,
    /// The copy, which takes the file's name; the file it replaces goes to the bin (a card is
    /// kept in `history/` instead, as before any change).
    Copy,
    /// For a card: each field from the card that changed it, and where both did, from the card
    /// the user chose (`picks`). The copy goes to the bin.
    Both,
}

/// The card "keep both changes" makes: each field where they differ from the card that changed
/// it, or that `picks` names; the others as they are. When each field was changed, and where its
/// value comes from, follow the card each field was taken from. An error naming the fields both
/// changed that `picks` does not settle.
pub(super) fn merged(mine: &Map<String, Value>, theirs: &Map<String, Value>, base: Option<&Map<String, Value>>, picks: &BTreeMap<String, Side>) -> AppResult<Map<String, Value>> {
    merged_as(mine, theirs, &compare(mine, theirs, base).0, picks)
}

/// `merged`, for fields compared already.
fn merged_as(mine: &Map<String, Value>, theirs: &Map<String, Value>, fields: &[Field], picks: &BTreeMap<String, Side>) -> AppResult<Map<String, Value>> {
    let unsettled: Vec<&str> = fields.iter().filter(|f| f.changed_by.is_none() && !picks.contains_key(&f.name)).map(|f| f.name.as_str()).collect();
    if !unsettled.is_empty() {
        return Err(AppError::new("conflictCrossed", unsettled.join(", ")));
    }
    let mut out = mine.clone();
    let mut taken: BTreeMap<&str, Side> = BTreeMap::new();
    for field in fields {
        let side = field.changed_by.or_else(|| picks.get(&field.name).copied()).unwrap_or(Side::Original);
        taken.insert(dated_by(&field.name), side);
        taken.insert(field.name.as_str(), side);
        match if side == Side::Original { &field.original } else { &field.copy } {
            Some(value) => out.insert(field.name.clone(), value.clone()),
            None => out.remove(&field.name),
        };
    }
    // the bookkeeping, entry by entry: from the card each field was taken from; for a field that
    // did not differ, the entry either card has (the original's when both do)
    for keeping in BOOKKEEPING {
        let entries = |card: &Map<String, Value>| card.get(keeping).and_then(Value::as_object).cloned().unwrap_or_default();
        let (ours, other) = (entries(mine), entries(theirs));
        let mut joined = Map::new();
        for key in ours.keys().chain(other.keys()) {
            let from = match taken.get(key.as_str()) {
                Some(Side::Copy) => other.get(key).or_else(|| ours.get(key)),
                Some(Side::Original) => ours.get(key).or_else(|| other.get(key)),
                None => ours.get(key).or_else(|| other.get(key)),
            };
            if let Some(value) = from {
                joined.insert(key.clone(), value.clone());
            }
        }
        if joined.is_empty() {
            out.remove(keeping);
        } else {
            out.insert(keeping.to_string(), Value::Object(joined));
        }
    }
    Ok(out)
}

/// `mine` brought up to `theirs`, both made of `base` (a book taken from another computer,
/// `taking`): each field from the card that changed it, and mine where both did. The files and the
/// cover stay mine: they are the caller's to say.
pub(crate) fn brought_up(mine: &Card, theirs: &Card, base: &Card) -> AppResult<Card> {
    let (mine, theirs, base) = (fields_beside(mine, mine)?, fields_beside(mine, theirs)?, fields_beside(mine, base)?);
    let both = compare(&mine, &theirs, Some(&base)).0.into_iter().filter(|field| field.changed_by.is_none());
    let picks = both.map(|field| (field.name, Side::Original)).collect();
    let card = super::fields::together(merged(&mine, &theirs, Some(&base), &picks)?);
    serde_json::from_value(Value::Object(card)).map_err(|e| AppError::new("badCard", e))
}

/// What `mine` was made of, when a program ended while it was brought up from `last` to `next` and
/// nothing says whether it was written: a field that is as `next` has it came from there.
pub(crate) fn base_of_a_cut(mine: &Card, last: &Card, next: &Card) -> AppResult<Card> {
    let (now, mut base, next) = (fields_beside(mine, mine)?, fields_beside(mine, last)?, fields_beside(mine, next)?);
    for name in now.keys().chain(next.keys()).chain(&base.keys().cloned().collect::<Vec<_>>()).filter(|name| now.get(*name) == next.get(*name)) {
        match next.get(name) {
            Some(value) => base.insert(name.clone(), value.clone()),
            None => base.remove(name),
        };
    }
    let base: Card = serde_json::from_value(Value::Object(super::fields::together(base))).map_err(|e| AppError::new("badCard", e))?;
    Ok(Card { files: last.files.clone(), cover: last.cover.clone(), ..base })
}

/// The fields of a card to be compared with `mine`, whose files and cover it is given: those are
/// not compared.
fn fields_beside(mine: &Card, card: &Card) -> AppResult<Map<String, Value>> {
    let card = Card { files: mine.files.clone(), cover: mine.cover.clone(), ..card.clone() };
    match serde_json::to_value(card).map_err(|e| AppError::new("internal", e))? {
        Value::Object(fields) => Ok(super::fields::apart(fields)),
        _ => Err(AppError::new("internal", "a card that is no object")),
    }
}

/// What a conflict settled did.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Settled {
    /// Where the file not kept went.
    pub gone: Gone,
    /// The book whose folder it was in, as the index has it now.
    pub changed: index::Changed,
}

fn trash_failed(path: &Path, why: String) -> AppError {
    AppError::new("trashFailed", format!("{}: {why}", path.display()))
}

/// Settles a conflict copy the page showed (`copy`, a path in the library) as the user chose.
/// `system` is the system's bin (`bin::system`, or a test's).
pub fn settle(library: &Path, data: &Path, copy: &str, keep: Keep, picks: &BTreeMap<String, Side>, now: i64, system: &dyn Fn(&Path) -> Result<(), String>) -> AppResult<Settled> {
    let copy_path = inside(library, copy)?;
    let name = file_name(copy).to_string();
    if !copy_path.is_file() || !index::is_conflict_copy(&name, book_of(library, copy).is_some()) {
        return Err(AppError::new("notAStray", copy));
    }
    let found = conflict(library, copy).ok_or_else(|| AppError::new("notAStray", copy))?;
    let original = found.original.as_ref().map(|o| o.path.clone());
    let to_bin = |path: &Path, what: &str| bin::away(library, path, Kind::File, what, system).map_err(|why| trash_failed(path, why));
    // the library's fields: whichever version is kept, those only the other has are added to it
    let of_fields = original.as_ref().map(|o| library.join(o)).filter(|path| *path == super::fields::path(library));
    let other_fields = of_fields.as_ref().map(|path| fs::read(if keep == Keep::Copy { path } else { &copy_path })).transpose()?;
    if let (Some(other), Keep::Original) = (&other_fields, keep) {
        super::fields::add_missing(library, other)?;
    }
    let gone = match (found.of, keep) {
        (_, Keep::Original) => to_bin(&copy_path, &name)?,
        (Of::Card, Keep::Copy | Keep::Both) => {
            let dir = library.join(found.book.as_deref().ok_or_else(|| AppError::new("notAStray", copy))?);
            let theirs_bytes = fs::read(&copy_path)?;
            let theirs = card_fields(&theirs_bytes).ok_or_else(|| AppError::new("badCard", copy))?;
            let mine_bytes = fs::read(dir.join(CARD_FILE)).unwrap_or_default();
            let card: Card = match keep {
                Keep::Copy => serde_json::from_value(Value::Object(super::fields::together(theirs))).map_err(|e| AppError::new("badCard", e))?,
                _ => {
                    let mine = card_fields(&mine_bytes).ok_or_else(|| AppError::new("badCard", dir.join(CARD_FILE).display()))?;
                    let (fields, _) = compared(&dir, &mine, &theirs);
                    serde_json::from_value(Value::Object(super::fields::together(merged_as(&mine, &theirs, &fields, picks)?))).map_err(|e| AppError::new("badCard", e))?
                }
            };
            match Open::at(&dir) {
                Ok(mut open) => {
                    // (one changed since it was read, by a sync tool or by the other pass, is
                    // not written over: the page shows the two as they are now)
                    let changed = || AppError::new("cardChanged", dir.join(CARD_FILE).display());
                    if keep == Keep::Both && open.bytes() != mine_bytes {
                        return Err(changed());
                    }
                    open.keep(now, false)?;
                    if !open.replace(&card)? {
                        return Err(changed());
                    }
                }
                // the card under its own name does not read: it is kept in `history/` as it is,
                // and the copy written in its place
                Err(_) if keep == Keep::Copy => {
                    card::backup(&dir, now, false)?;
                    card.write(&dir)?;
                }
                Err(e) => return Err(e),
            }
            to_bin(&copy_path, &name)?
        }
        (_, Keep::Both) => return Err(AppError::new("notAStray", copy)),
        (of, Keep::Copy) => {
            let original = original.ok_or_else(|| AppError::new("noOriginal", copy))?;
            let original_path = library.join(&original);
            let gone = to_bin(&original_path, file_name(&original))?;
            fs::rename(&copy_path, &original_path)?;
            // (a date of its own, so that the thumbnail of a cover is made again)
            if let Ok(file) = fs::File::options().write(true).open(&original_path) {
                let _ = file.set_modified(std::time::SystemTime::now());
            }
            if of == Of::BookFile
                && let Some(book) = &found.book
            {
                let (sha256, size) = super::create::hash_file(&original_path)?;
                let mut open = Open::at(&library.join(book))?;
                open.keep(now, false)?;
                let kept = file_name(&original).to_string();
                open.write(|c| {
                    for file in c.files.iter_mut().filter(|f| f.name == kept) {
                        file.sha256 = Some(sha256.clone());
                        file.size = size;
                    }
                })?;
            }
            gone
        }
    };
    if let (Some(other), Keep::Copy) = (&other_fields, keep) {
        super::fields::add_missing(library, other)?;
    }
    let changed = match &found.book {
        Some(book) => index::read_places(library, data, std::slice::from_ref(book), &[])?,
        // (what a person said of the books, or who there is: the books are shown with it)
        None if keep == Keep::Copy && super::people::is_of_people(copy) => {
            if let Err(error) = super::people::follow(library, data) {
                crate::faults::note_error("people", &error);
            }
            index::Changed { whole: true, ..Default::default() }
        }
        None => index::Changed::default(),
    };
    Ok(Settled { gone, changed })
}

// ---------------------------------------------------------------- Half written, and no card

/// `book.json.1234-7.part` → `book.json`: the name a file written through a temporary one was to
/// take (see `durable::tmp_path`). A name of another form loses its `.part` only.
fn final_name(name: &str) -> &str {
    let Some(stem) = name.strip_suffix(crate::durable::PART) else { return name };
    match stem.rsplit_once('.') {
        Some((before, stamp)) if stamp.split_once('-').is_some_and(|(pid, n)| !pid.is_empty() && !n.is_empty() && pid.bytes().chain(n.bytes()).all(|b| b.is_ascii_digit())) => before,
        _ => stem,
    }
}

/// A book's folder (`Author/Title`, given without its `/`) that holds no card.
fn is_folder_with_no_card(library: &Path, folder: &str) -> bool {
    let parts: Vec<&str> = folder.split('/').collect();
    parts.len() == 2 && !parts[0].starts_with('.') && !parts[1].starts_with('.') && library.join(folder).is_dir() && !library.join(folder).join(CARD_FILE).exists()
}

/// What a half-written file, or a folder with no card, is, as the page shows it; None when it is
/// no longer there (or the folder has a card now).
fn unfinished(library: &Path, path: &str) -> Option<Unfinished> {
    inside(library, path).ok()?;
    if let Some(folder) = path.strip_suffix('/') {
        if !is_folder_with_no_card(library, folder) {
            return None;
        }
        let mut holds: Vec<Seen> = Vec::new();
        let mut walk = vec![folder.to_string()];
        while let Some(at) = walk.pop() {
            for entry in fs::read_dir(library.join(&at)).into_iter().flatten().flatten() {
                let here = format!("{at}/{}", entry.file_name().to_string_lossy());
                if entry.file_type().is_ok_and(|t| t.is_dir()) {
                    walk.push(here);
                } else if let Some(file) = seen(library, &here) {
                    holds.push(file);
                }
            }
        }
        holds.sort_by(|a, b| a.path.cmp(&b.path));
        let addable = holds.iter().any(|f| f.path.matches('/').count() == 2 && bookfile::format_of(&library.join(&f.path)).is_some());
        return Some(Unfinished { path: path.to_string(), folder: true, file: None, becomes: None, becomes_what: None, whole_there: false, holds, addable });
    }
    if !path.ends_with(crate::durable::PART) {
        return None;
    }
    let file = seen(library, path)?;
    let becomes = beside(path, final_name(file_name(path)));
    let target = file_name(&becomes);
    // (in a book's folder, or in one an adding left with no card)
    let in_book = book_of(library, path).is_some() || (path.matches('/').count() >= 2 && is_folder_with_no_card(library, &path.split('/').take(2).collect::<Vec<_>>().join("/")));
    let what = if in_book && path.matches('/').count() == 3 && path.split('/').nth(2) == Some(HISTORY_DIR) {
        Becomes::History
    } else if in_book && path.matches('/').count() == 2 && is_named(target, CARD_FILE) {
        Becomes::Card
    } else if in_book && path.matches('/').count() == 2 && is_named(target, COVER_FILE) {
        Becomes::Cover
    } else if in_book && path.matches('/').count() == 2 && bookfile::format_of(Path::new(target)).is_some() {
        Becomes::BookFile
    } else {
        Becomes::Other
    };
    let whole_there = stat(&library.join(&becomes)).is_some();
    Some(Unfinished { path: path.to_string(), folder: false, file: Some(file), becomes: Some(becomes), becomes_what: Some(what), whole_there, holds: vec![], addable: false })
}

/// Takes away, to the bin, a thing the page showed: a half-written file, a book's folder with no
/// card, or a conflict copy (one with nothing beside it to keep instead). Refuses anything else.
pub fn take_away(library: &Path, data: &Path, path: &str, system: &dyn Fn(&Path) -> Result<(), String>) -> AppResult<Settled> {
    let at = inside(library, path)?;
    let (kind, name) = if let Some(folder) = path.strip_suffix('/') {
        if !is_folder_with_no_card(library, folder) {
            return Err(AppError::new("notAStray", path));
        }
        (Kind::Book, file_name(folder).to_string())
    } else {
        let name = file_name(path).to_string();
        let stray = name.ends_with(crate::durable::PART) || index::is_conflict_copy(&name, book_of(library, path).is_some());
        if !stray || !at.is_file() {
            return Err(AppError::new("notAStray", path));
        }
        (Kind::File, name)
    };
    let gone = bin::away(library, &at, kind, &name, system).map_err(|why| trash_failed(&at, why))?;
    let changed = match book_of(library, path) {
        Some(book) => index::read_places(library, data, &[book], &[])?,
        None => index::Changed::default(),
    };
    Ok(Settled { gone, changed })
}

/// What adding the book of a folder with no card did.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AddedLeft {
    pub report: add::AddReport,
    /// Where the folder went once its book was in the library (or found there already); None
    /// when the adding failed and the folder is where it was.
    pub gone: Option<Gone>,
}

/// Adds the book whose folder an adding cut before its card (`folder`, `Author/Title/`), by the
/// adding's own way: its whole book files are added as a book dropped on the window would be,
/// then the folder, with what it holds, goes to the bin. While the adding runs the folder is set
/// aside under a hidden name beside it, so that the book can take its name; when the adding
/// fails, it comes back.
pub fn add_left(library: &Path, data: &Path, folder: &str, now: i64, system: &dyn Fn(&Path) -> Result<(), String>) -> AppResult<AddedLeft> {
    let plain = folder.strip_suffix('/').unwrap_or(folder);
    inside(library, plain)?;
    if !is_folder_with_no_card(library, plain) {
        return Err(AppError::new("notAStray", folder));
    }
    let dir = library.join(plain);
    let author = dir.parent().ok_or_else(|| AppError::new("notAStray", folder))?.to_path_buf();
    let aside = author.join(format!(".adding-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]));
    fs::rename(&dir, &aside)?;
    let files: Vec<PathBuf> = fs::read_dir(&aside).map(|d| d.flatten().map(|e| e.path()).filter(|p| p.is_file() && bookfile::format_of(p).is_some()).collect()).unwrap_or_default();
    let back = |error: AppError| -> AppError {
        match fs::rename(&aside, &dir) {
            Ok(()) => error,
            Err(e) => AppError::new(error.code, format!("{}; and the folder stayed at {}: {e}", error.detail, aside.display())),
        }
    };
    if files.is_empty() {
        return Err(back(AppError::new("nothingToAdd", folder)));
    }
    let report = match add::add_files(library, data, files, 0, None, now, |_, _| {}) {
        Ok(report) => report,
        Err(e) => return Err(back(e)),
    };
    if !report.failed.is_empty() || (report.added.is_empty() && report.duplicates.is_empty()) {
        fs::rename(&aside, &dir)?;
        return Ok(AddedLeft { report, gone: None });
    }
    // the book is in the library, checked: what the folder held goes to the bin
    let title = file_name(plain).to_string();
    let gone = bin::away_from(library, &aside, Some(plain), Kind::Book, &title, system).map_err(|why| trash_failed(&aside, why))?;
    Ok(AddedLeft { report, gone: Some(gone) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folder::bin::tests::folder_bytes;
    use serde_json::json;

    fn fresh(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let tmp = std::env::temp_dir().join(format!("armarius-found-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data) = (tmp.join("library"), tmp.join("data"));
        fs::create_dir_all(&data).unwrap();
        crate::folder::ensure_marker(&library, 0).unwrap();
        (tmp, library, data)
    }

    /// 2026-12-11: after the dates the cards of the tests give.
    const NOW: i64 = 1_797_000_000;

    fn refuses(_: &Path) -> Result<(), String> {
        Err("no recycle bin on this disk".into())
    }

    /// A book whose card two devices changed at once: the version both came from in `history/`,
    /// this device's card (a new title, an unknown field of its own) and the other's copy (new
    /// tags, a new rating and a field a newer version wrote), both changing the summary.
    fn two_cards(library: &Path) -> (PathBuf, Map<String, Value>, Map<String, Value>) {
        let dir = library.join("Pratchett").join("Mort");
        fs::create_dir_all(dir.join(HISTORY_DIR)).unwrap();
        let base = json!({
            "format": 1, "id": "card-1", "title": "Mort", "authors": ["Terry Pratchett"], "tags": ["fantasy"],
            "languages": ["eng"], "description": "<p>Death takes an apprentice.</p>", "files": [],
            "changed": { "title": "2026-12-01T10:00:00Z" }, "kept": "by both",
        });
        let mut mine = base.clone();
        mine["title"] = json!("Mort (Discworld)");
        mine["sortTitle"] = json!("Mort (Discworld)");
        mine["description"] = json!("<p>Mine.</p>");
        mine["changed"] = json!({ "title": "2026-12-05T10:00:00Z", "description": "2026-12-05T10:00:00Z" });
        mine["sources"] = json!({ "title": [{ "code": "manual" }] });
        mine["mineOnly"] = json!(true);
        let mut theirs = base.clone();
        theirs["tags"] = json!(["fantasy", "death"]);
        theirs["rating"] = json!(4.5);
        theirs["description"] = json!("<p>Theirs.</p>");
        theirs["changed"] = json!({ "title": "2026-12-01T10:00:00Z", "tags": "2026-12-06T09:00:00Z", "rating": "2026-12-06T09:00:00Z", "description": "2026-12-06T09:00:00Z" });
        theirs["sources"] = json!({ "tags": [{ "code": "manual" }] });
        theirs["future"] = json!({ "from": "a newer Armarius" });
        fs::write(dir.join(HISTORY_DIR).join("20261201T100000Z-book.json"), serde_json::to_vec_pretty(&base).unwrap()).unwrap();
        fs::write(dir.join(CARD_FILE), serde_json::to_vec_pretty(&mine).unwrap()).unwrap();
        fs::write(dir.join("book (Maxime's conflicted copy 2026-12-06).json"), serde_json::to_vec_pretty(&theirs).unwrap()).unwrap();
        (dir, mine.as_object().unwrap().clone(), theirs.as_object().unwrap().clone())
    }

    const COPY: &str = "Pratchett/Mort/book (Maxime's conflicted copy 2026-12-06).json";

    fn card_on_disk(dir: &Path) -> Map<String, Value> {
        serde_json::from_slice(&fs::read(dir.join(CARD_FILE)).unwrap()).unwrap()
    }

    /// The fields where the cards differ, and who changed each, as the page shows them.
    #[test]
    fn a_conflict_of_cards_is_shown_field_by_field() {
        let (tmp, library, data) = fresh("shown");
        let (dir, _, _) = two_cards(&library);
        fs::write(dir.join("Mort.epub"), b"book").unwrap();
        index::scan(&library, &data, |_, _| {}).unwrap();
        let found = found(&library, &data).unwrap();
        assert_eq!(found.conflicts.len(), 1);
        let conflict = &found.conflicts[0];
        assert_eq!((conflict.of, conflict.copy.path.as_str(), conflict.original.as_ref().map(|o| o.path.as_str())), (Of::Card, COPY, Some("Pratchett/Mort/book.json")));
        let by: BTreeMap<&str, Option<Side>> = conflict.fields.iter().map(|f| (f.name.as_str(), f.changed_by)).collect();
        assert_eq!(
            by,
            BTreeMap::from([
                ("title", Some(Side::Original)),
                ("sortTitle", Some(Side::Original)),
                ("mineOnly", Some(Side::Original)),
                ("tags", Some(Side::Copy)),
                ("rating", Some(Side::Copy)),
                ("future", Some(Side::Copy)),
                ("description", None),
            ])
        );
        // format, id, authors, languages, files, kept
        assert_eq!(conflict.same, 6);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// The three ways, and no field lost by any of them.
    #[test]
    fn a_conflict_of_cards_is_settled_each_of_three_ways_and_loses_no_field() {
        // this one kept: the copy in the bin, byte for byte, the card untouched
        let (tmp, library, data) = fresh("original");
        let (dir, mine, theirs) = two_cards(&library);
        index::scan(&library, &data, |_, _| {}).unwrap();
        let card_before = fs::read(dir.join(CARD_FILE)).unwrap();
        let settled = settle(&library, &data, COPY, Keep::Original, &BTreeMap::new(), NOW, &refuses).unwrap();
        assert_eq!(settled.gone, Gone::LibraryBin);
        assert_eq!(fs::read(dir.join(CARD_FILE)).unwrap(), card_before);
        assert!(!library.join(COPY).exists());
        let binned = bin::list(&library).unwrap();
        assert_eq!((binned.len(), binned[0].kind, binned[0].from.as_str()), (1, Kind::File, COPY));
        let in_bin: Map<String, Value> =
            serde_json::from_slice(folder_bytes(&bin::dir(&library).join(&binned[0].entry)).iter().find(|(name, _)| name.ends_with("2026-12-06).json")).unwrap().1).unwrap();
        assert_eq!(in_bin, theirs);
        // and put back from there, where it was
        bin::put_back(&library, &data, &binned[0].entry).unwrap();
        assert!(library.join(COPY).is_file());
        let _ = fs::remove_dir_all(&tmp);

        // that one kept: the card is the copy, every field of it; this one in `history/`
        let (tmp, library, data) = fresh("copy");
        let (dir, mine_again, _) = two_cards(&library);
        assert_eq!(mine_again, mine);
        index::scan(&library, &data, |_, _| {}).unwrap();
        settle(&library, &data, COPY, Keep::Copy, &BTreeMap::new(), NOW, &refuses).unwrap();
        assert_eq!(card_on_disk(&dir), theirs);
        let kept = card::history(&dir);
        let last: Map<String, Value> = serde_json::from_slice(&fs::read(&kept.last().unwrap().card).unwrap()).unwrap();
        assert_eq!(last, mine);
        assert!(!library.join(COPY).exists());
        assert_eq!(index::load(&data).unwrap()[0].title, "Mort");
        let _ = fs::remove_dir_all(&tmp);

        // both changes: refused while the summary, which both changed, is not chosen
        let (tmp, library, data) = fresh("both");
        let (dir, mine, theirs) = two_cards(&library);
        index::scan(&library, &data, |_, _| {}).unwrap();
        let refused = settle(&library, &data, COPY, Keep::Both, &BTreeMap::new(), NOW, &refuses).unwrap_err();
        assert_eq!((refused.code, refused.detail.as_str()), ("conflictCrossed", "description"));
        assert!(library.join(COPY).is_file(), "nothing done");
        let picks = BTreeMap::from([("description".to_string(), Side::Copy)]);
        settle(&library, &data, COPY, Keep::Both, &picks, NOW, &refuses).unwrap();
        let card = card_on_disk(&dir);
        // each field from the card that changed it, the summary from the one chosen
        assert_eq!(card["title"], mine["title"]);
        assert_eq!(card["sortTitle"], mine["sortTitle"]);
        assert_eq!(card["mineOnly"], json!(true));
        assert_eq!(card["tags"], theirs["tags"]);
        assert_eq!(card["rating"], theirs["rating"]);
        assert_eq!(card["future"], theirs["future"]);
        assert_eq!(card["description"], theirs["description"]);
        assert_eq!(card["kept"], json!("by both"));
        // no field of either card is lost: each is in the card, with one of its two values
        for name in mine.keys().chain(theirs.keys()) {
            let value = card.get(name).unwrap_or_else(|| panic!("{name} lost"));
            assert!(Some(value) == mine.get(name) || Some(value) == theirs.get(name) || BOOKKEEPING.contains(&name.as_str()), "{name}");
        }
        // the dates and the sources follow the card each field came from
        assert_eq!(card["changed"]["title"], json!("2026-12-05T10:00:00Z"));
        assert_eq!(card["changed"]["tags"], json!("2026-12-06T09:00:00Z"));
        assert_eq!(card["changed"]["description"], json!("2026-12-06T09:00:00Z"));
        assert_eq!(card["sources"], json!({ "title": [{ "code": "manual" }], "tags": [{ "code": "manual" }] }));
        // the merged card reads, and the index has it
        let book = &index::load(&data).unwrap()[0];
        assert_eq!(book.title, "Mort (Discworld)");
        assert!(!library.join(COPY).exists());
        // the copy in the bin, whole
        assert_eq!(bin::list(&library).unwrap().len(), 1);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// With no version both came from, the dates each card gives its fields tell who changed
    /// what; a field both dated is the user's to choose.
    #[test]
    fn without_history_the_dates_tell() {
        let mine = json!({ "id": "x", "title": "A", "tags": ["t"], "changed": { "title": "2026-12-05T10:00:00Z", "tags": "2026-12-01T00:00:00Z" } });
        let theirs = json!({ "id": "x", "title": "B", "tags": ["u"], "rating": 3.0, "changed": { "rating": "2026-12-06T00:00:00Z", "tags": "2026-12-02T00:00:00Z" } });
        let (fields, same) = compare(mine.as_object().unwrap(), theirs.as_object().unwrap(), None);
        let by: Vec<(&str, Option<Side>)> = fields.iter().map(|f| (f.name.as_str(), f.changed_by)).collect();
        assert_eq!(by, vec![("title", Some(Side::Original)), ("tags", None), ("rating", Some(Side::Copy))]);
        assert_eq!(same, 1);
    }

    #[test]
    fn a_conflict_copy_of_a_book_file_or_a_cover_keeps_the_one_chosen() {
        let (tmp, library, data) = fresh("files");
        let dir = library.join("Pratchett").join("Mort");
        fs::create_dir_all(&dir).unwrap();
        let card = json!({ "format": 1, "id": "card-2", "title": "Mort", "authors": ["Terry Pratchett"],
            "files": [{ "name": "Mort.epub", "format": "EPUB", "size": 4, "sha256": "old" }], "cover": "cover.jpg" });
        fs::write(dir.join(CARD_FILE), serde_json::to_vec(&card).unwrap()).unwrap();
        fs::write(dir.join("Mort.epub"), b"mine").unwrap();
        fs::write(dir.join("Mort (conflicted copy 2026-12-06).epub"), b"theirs!").unwrap();
        fs::write(dir.join(COVER_FILE), b"cover mine").unwrap();
        fs::write(dir.join("cover-LAPTOP.jpg"), b"cover theirs").unwrap();
        index::scan(&library, &data, |_, _| {}).unwrap();
        let found = found(&library, &data).unwrap();
        let of: BTreeMap<&str, (Of, Option<&str>)> = found.conflicts.iter().map(|c| (c.copy.path.as_str(), (c.of, c.original.as_ref().map(|o| o.path.as_str())))).collect();
        assert_eq!(
            of,
            BTreeMap::from([
                ("Pratchett/Mort/Mort (conflicted copy 2026-12-06).epub", (Of::BookFile, Some("Pratchett/Mort/Mort.epub"))),
                ("Pratchett/Mort/cover-LAPTOP.jpg", (Of::Cover, Some("Pratchett/Mort/cover.jpg"))),
            ])
        );
        // the copy of the book's file kept: it takes the file's name, the card its size and hash
        settle(&library, &data, "Pratchett/Mort/Mort (conflicted copy 2026-12-06).epub", Keep::Copy, &BTreeMap::new(), NOW, &refuses).unwrap();
        assert_eq!(fs::read(dir.join("Mort.epub")).unwrap(), b"theirs!");
        let read = Card::read(&dir).unwrap();
        assert_eq!((read.files[0].size, read.files[0].sha256.as_ref().is_some_and(|h| h != "old")), (7, true));
        // "both" means nothing for a file
        assert_eq!(settle(&library, &data, "Pratchett/Mort/cover-LAPTOP.jpg", Keep::Both, &BTreeMap::new(), NOW, &refuses).unwrap_err().code, "notAStray");
        // the cover under its own name kept
        settle(&library, &data, "Pratchett/Mort/cover-LAPTOP.jpg", Keep::Original, &BTreeMap::new(), NOW, &refuses).unwrap();
        assert_eq!(fs::read(dir.join(COVER_FILE)).unwrap(), b"cover mine");
        // both files not kept are in the library's bin
        let binned = bin::list(&library).unwrap();
        let mut from: Vec<&str> = binned.iter().map(|b| b.from.as_str()).collect();
        from.sort();
        assert_eq!(from, vec!["Pratchett/Mort/Mort.epub", "Pratchett/Mort/cover-LAPTOP.jpg"]);
        assert!(found_paths(&library, &data).is_empty());
        let _ = fs::remove_dir_all(&tmp);
    }

    fn found_paths(library: &Path, data: &Path) -> Vec<String> {
        let found = found(library, data).unwrap();
        found.conflicts.iter().map(|c| c.copy.path.clone()).chain(found.unfinished.iter().map(|u| u.path.clone())).collect()
    }

    #[test]
    fn what_a_cut_left_is_said_and_taken_away() {
        let (tmp, library, data) = fresh("cut");
        let dir = library.join("Pratchett").join("Mort");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(CARD_FILE), br#"{"format":1,"id":"c","title":"Mort","authors":["Terry Pratchett"],"files":[]}"#).unwrap();
        fs::write(dir.join("book.json.1234-7.part"), b"{").unwrap();
        fs::write(library.join("armarius.json.99-1.part"), b"").unwrap();
        // a folder an adding cut before its card: a whole book in it, the cover half written
        let left = library.join("Pratchett").join("Sourcery");
        fs::create_dir_all(&left).unwrap();
        crate::bookfile::tests::write_epub(&left.join("Sourcery - Terry Pratchett.epub"), &crate::bookfile::tests::MORT_OPF.replace("Mort", "Sourcery"), None);
        fs::write(left.join("cover.jpg.1234-9.part"), b"\xff\xd8").unwrap();
        // and one with only a half-written book
        let empty = library.join("Pratchett").join("Eric");
        fs::create_dir_all(&empty).unwrap();
        fs::write(empty.join("Eric.epub.1234-3.part"), b"PK").unwrap();
        index::scan(&library, &data, |_, _| {}).unwrap();

        let found = found(&library, &data).unwrap();
        let by: BTreeMap<&str, &Unfinished> = found.unfinished.iter().map(|u| (u.path.as_str(), u)).collect();
        let card_part = by["Pratchett/Mort/book.json.1234-7.part"];
        assert_eq!((card_part.becomes.as_deref(), card_part.becomes_what, card_part.whole_there), (Some("Pratchett/Mort/book.json"), Some(Becomes::Card), true));
        assert_eq!(by["armarius.json.99-1.part"].becomes_what, Some(Becomes::Other));
        let sourcery = by["Pratchett/Sourcery/"];
        assert!(sourcery.folder && sourcery.addable);
        assert_eq!(sourcery.holds.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), vec!["Pratchett/Sourcery/Sourcery - Terry Pratchett.epub", "Pratchett/Sourcery/cover.jpg.1234-9.part"]);
        assert!(!by["Pratchett/Eric/"].addable);

        // a book's own file is not taken away by this way, nor a path out of the library
        for bad in ["Pratchett/Mort/book.json", "Pratchett/Mort/", "../x.part", ".armarius/bin/x.part", "Pratchett/Mort/../../x.part"] {
            assert_eq!(take_away(&library, &data, bad, &refuses).unwrap_err().code, "notAStray", "{bad}");
        }
        assert!(dir.join(CARD_FILE).is_file());
        // the half-written card to the bin
        take_away(&library, &data, "Pratchett/Mort/book.json.1234-7.part", &refuses).unwrap();
        assert!(!dir.join("book.json.1234-7.part").exists());
        // nothing to add in a folder with only a half-written book: it stays
        assert_eq!(add_left(&library, &data, "Pratchett/Eric/", NOW, &refuses).unwrap_err().code, "nothingToAdd");
        assert!(empty.join("Eric.epub.1234-3.part").is_file());
        // the folder with a whole book: added as a book, the folder to the bin
        let added = add_left(&library, &data, "Pratchett/Sourcery/", NOW, &refuses).unwrap();
        assert_eq!((added.report.added.len(), added.gone), (1, Some(Gone::LibraryBin)));
        let books = index::load(&data).unwrap();
        let sourcery = books.iter().find(|b| b.title == "Sourcery").unwrap();
        assert!(sourcery.path.ends_with("/Sourcery"), "{}", sourcery.path);
        assert!(Card::read(&library.join(&sourcery.path)).is_ok());
        let binned = bin::list(&library).unwrap();
        let folder = binned.iter().find(|b| b.kind == Kind::Book).unwrap();
        assert_eq!(folder.from, "Pratchett/Sourcery");
        // the folder with no card itself to the bin
        take_away(&library, &data, "Pratchett/Eric/", &refuses).unwrap();
        assert!(!empty.exists());
        assert_eq!(found_paths(&library, &data), vec!["armarius.json.99-1.part".to_string()]);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// What the page of the library's bin does: a book removed where the disk has no bin is put
    /// back, in the index again; removed again, and the bin emptied of it, and of nothing else.
    #[test]
    fn a_book_is_put_back_from_the_library_bin_and_the_bin_emptied() {
        let (tmp, library, data) = fresh("bin");
        let (dir, mine, _) = two_cards(&library);
        index::scan(&library, &data, |_, _| {}).unwrap();
        let id = index::load(&data).unwrap()[0].id;
        assert_eq!(crate::folder::edit::remove_with(&library, &data, id, &refuses).unwrap(), Gone::LibraryBin);
        assert!(!dir.exists() && index::load(&data).unwrap().is_empty());
        let binned = bin::list(&library).unwrap();
        assert_eq!((binned.len(), binned[0].kind, binned[0].name.as_str()), (1, Kind::Book, "Mort (Discworld)"));
        let back = bin::put_back(&library, &data, &binned[0].entry).unwrap();
        assert_eq!((back.place.as_str(), back.changed.books.len()), ("Pratchett/Mort", 1));
        assert_eq!(card_on_disk(&dir), mine);
        assert_eq!(index::load(&data).unwrap().len(), 1);
        assert!(bin::list(&library).unwrap().is_empty());
        // removed again beside the copy of a conflict set aside: emptied of the book alone
        settle(&library, &data, COPY, Keep::Original, &BTreeMap::new(), NOW, &refuses).unwrap();
        let id = index::load(&data).unwrap()[0].id;
        crate::folder::edit::remove_with(&library, &data, id, &refuses).unwrap();
        let binned = bin::list(&library).unwrap();
        let book: Vec<String> = binned.iter().filter(|b| b.kind == Kind::Book).map(|b| b.entry.clone()).collect();
        assert_eq!((binned.len(), book.len()), (2, 1));
        assert_eq!(bin::empty(&library, &book).unwrap(), 1);
        let left = bin::list(&library).unwrap();
        assert_eq!((left.len(), left[0].kind), (1, Kind::File));
        assert!(!dir.exists());
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_name_a_cut_left_says_what_it_was_to_become() {
        assert_eq!(final_name("book.json.1234-7.part"), "book.json");
        assert_eq!(final_name("Mort - Terry Pratchett.epub.88-120.part"), "Mort - Terry Pratchett.epub");
        assert_eq!(final_name("odd.part"), "odd");
        assert_eq!(final_name("a.b-c.part"), "a.b-c");
    }
}
