//! Shelves: books gathered by the user under a name. A shelf is made by hand (books put on it
//! one by one) or smart (a search that is kept: the shelf fills by itself with what it finds).
//!
//! Shelves are kept with the library, one small file per shelf (`.armarius/shelves/<id>.json`),
//! so that every computer sharing the folder has them. A book is named there by its identity
//! (the `id` of its card), which is the same on every device.

use super::bin::{self, Gone};
use super::card;
use super::find::{self, Filters};
use super::people::{self, Whose};
use super::{index, lock};
use crate::error::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

pub(super) const SHELVES_DIR: &str = ".armarius/shelves";
const NAME_LENGTH: usize = 80;

/// The shelf "To read" (READING-LIFE.md, decision 3): the library's own, an ordered list, made the
/// first time a book is put on it. Its identity is its name, so that two computers that each make it
/// make the same one.
///
/// Each person has theirs (EVERYWHERE.md, decision 8). This one's file is the library's first
/// person's; another's is `to-read-<person>` ([`to_read_of`]) and says whose it is. To who asks for
/// a person's shelves (the window, an e-reader), theirs is named `to-read` as well, and the others'
/// are not there.
pub const TO_READ: &str = "to-read";
/// What its file says it is, for the window to name it in the user's language.
const TO_READ_KIND: &str = "toRead";
/// Its name in the file, for an Armarius that does not know the kind.
const TO_READ_NAME: &str = "To read";

/// The search a smart shelf keeps.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Search {
    pub query: String,
    pub filters: Filters,
}

/// A shelf as its file holds it.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
struct Kept {
    id: String,
    name: String,
    /// "toRead" for the shelf of the books to read; absent for the user's own.
    #[serde(skip_serializing_if = "Option::is_none")]
    kind: Option<String>,
    /// The person it is of; absent for a shelf of everyone's, and for the first's "To read".
    #[serde(skip_serializing_if = "Option::is_none")]
    of: Option<String>,
    /// The books put on the shelf by hand (their cards' ids), in the order they were put.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    books: Vec<String>,
    /// A smart shelf: the search that fills it.
    #[serde(skip_serializing_if = "Option::is_none")]
    search: Option<Search>,
    /// Shown in the menu.
    pinned: bool,
    created: String,
    changed: String,
    /// Anything else found in the file (a newer version's): kept as it is.
    #[serde(flatten)]
    extra: serde_json::Map<String, serde_json::Value>,
}

/// A shelf as the window shows it.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Shelf {
    pub id: String,
    pub name: String,
    /// "toRead" for the shelf of the books to read; absent for the user's own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// The person it is of (`people.rs`); absent for a shelf of everyone's, and for the first's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub of: Option<String>,
    /// The search of a smart shelf; absent for a shelf made by hand.
    pub search: Option<Search>,
    pub pinned: bool,
    /// The books on it now (index ids): in the order they were put, or as the search finds them.
    pub books: Vec<i64>,
    pub created: String,
}

/// The shelf "To read" of this person (None: the library's first).
pub fn to_read_of(person: Option<&str>) -> String {
    person.map_or_else(|| TO_READ.to_string(), |person| format!("{TO_READ}-{person}"))
}

/// The shelf the window names so: "to-read" is that of who is there.
pub fn at_window(library: &Path, data: &Path, id: &str) -> AppResult<String> {
    if id == TO_READ { Ok(to_read_of(people::at_window(library, data)?.as_deref())) } else { Ok(id.to_string()) }
}

/// Whose shelf "To read" it is, None for the first's; None when it is another shelf.
fn to_read_owner(id: &str) -> Option<Option<&str>> {
    match id.strip_prefix(TO_READ)? {
        "" => Some(None),
        rest => rest.strip_prefix('-').filter(|person| people::is_id(person)).map(Some),
    }
}

/// The people who have a shelf "To read" of their own, by the names of the files.
pub(super) fn with_to_read(library: &Path) -> Vec<String> {
    let names = fs::read_dir(library.join(SHELVES_DIR)).into_iter().flatten().flatten().map(|entry| entry.file_name().to_string_lossy().into_owned());
    names.filter_map(|name| Some(to_read_owner(name.strip_suffix(".json")?)??.to_string())).collect()
}

fn path(library: &Path, id: &str) -> AppResult<PathBuf> {
    // (an id comes back from the window: it never names a file outside the shelves' folder)
    if id.is_empty() || id.len() > 64 || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(AppError::new("shelfMissing", id));
    }
    Ok(library.join(SHELVES_DIR).join(format!("{id}.json")))
}

fn read(library: &Path, id: &str) -> AppResult<Kept> {
    read_as_is(library, id).map(|(kept, _)| kept)
}

/// The shelf, and the bytes of its file as they were read.
fn read_as_is(library: &Path, id: &str) -> AppResult<(Kept, Vec<u8>)> {
    let bytes = fs::read(path(library, id)?).map_err(|_| AppError::new("shelfMissing", id))?;
    let kept: Kept = serde_json::from_slice(&bytes).map_err(|_| AppError::new("shelfMissing", id))?;
    Ok((Kept { id: id.to_string(), ..kept }, bytes))
}

fn write(library: &Path, kept: &Kept) -> AppResult<()> {
    fs::create_dir_all(library.join(SHELVES_DIR))?;
    let _writing = lock::hold([lock::shelves(library)]);
    card::write_json(&path(library, &kept.id)?, kept)?;
    told(library, &kept.id);
    Ok(())
}

/// How many times a change of a shelf is made again on a file another program changed under it.
const TRIES: usize = 3;

/// Changes a shelf's file: one writer at a time inside Armarius, and a file another program
/// changed between the reading and the writing (a sync tool bringing another device's change) is
/// not written over: it is read again and `change` made on it, so that both changes are kept.
fn rewrite(library: &Path, id: &str, now: i64, change: impl Fn(&mut Kept) -> AppResult<()>) -> AppResult<Kept> {
    let _held = lock::hold([lock::shelf(id)]);
    for _ in 0..TRIES {
        let (mut kept, seen) = read_as_is(library, id)?;
        change(&mut kept)?;
        kept.changed = card::iso(now);
        let _writing = lock::hold([lock::shelves(library)]);
        if card::write_json_unless_changed(&path(library, id)?, &kept, Some(&seen))? {
            told(library, id);
            return Ok(kept);
        }
    }
    Err(AppError::new("shelfChanged", id))
}

/// Two versions of a shelf's file put together (EVERYWHERE.md, decision 2): every book of both, in
/// the order of the one changed last, then those only the other has; its name, its search and the
/// rest as that one says. None when one is filled by a search and the other by hand: there is no
/// shelf that is both. The same whichever is given first.
fn merged(mine: &Kept, theirs: &Kept) -> Option<Kept> {
    if mine.id != theirs.id || mine.search.is_some() != theirs.search.is_some() {
        return None;
    }
    let order = |kept: &Kept| (kept.changed.clone(), serde_json::to_string(kept).unwrap_or_default());
    let (last, first) = if order(theirs) > order(mine) { (theirs, mine) } else { (mine, theirs) };
    let mut out = last.clone();
    let mut there: HashSet<&String> = last.books.iter().collect();
    out.books.extend(first.books.iter().filter(|uuid| there.insert(uuid)).cloned());
    for (key, value) in &first.extra {
        out.extra.entry(key.clone()).or_insert_with(|| value.clone());
    }
    Some(out)
}

/// Puts another version of a shelf's file (`theirs`) with the shelf of the same identity, once
/// `keep` kept the two as they are. False when the two cannot be put together, and nothing is
/// written.
pub(super) fn put_version(library: &Path, theirs: &[u8], keep: impl Fn(&[u8]) -> AppResult<()>) -> AppResult<bool> {
    let Ok(theirs) = serde_json::from_slice::<Kept>(theirs) else { return Ok(false) };
    let _held = lock::hold([lock::shelf(&theirs.id)]);
    for _ in 0..TRIES {
        let (mine, seen) = read_as_is(library, &theirs.id)?;
        let Some(made) = merged(&mine, &theirs) else { return Ok(false) };
        keep(&seen)?;
        if made == mine || card::write_json_unless_changed(&path(library, &mine.id)?, &made, Some(&seen))? {
            return Ok(true);
        }
    }
    Err(AppError::new("shelfChanged", &theirs.id))
}

/// The identity a shelf's file says it has.
pub(super) fn id_in(bytes: &[u8]) -> Option<String> {
    serde_json::from_slice::<Kept>(bytes).ok().map(|kept| kept.id).filter(|id| !id.is_empty())
}

/// The shelves' files, by name, and what each holds.
type Files = BTreeMap<String, Vec<u8>>;

/// What the shelves' files held when the window was last told of them, or gave them itself, by
/// library: what the watching sees that differs came from elsewhere.
static TOLD: Mutex<Option<HashMap<PathBuf, Files>>> = Mutex::new(None);

fn files(library: &Path) -> Files {
    let there = fs::read_dir(library.join(SHELVES_DIR)).into_iter().flatten().flatten();
    there
        .map(|entry| (entry.file_name().to_string_lossy().into_owned(), entry.path()))
        .filter(|(name, _)| name.ends_with(".json"))
        .filter_map(|(name, path)| Some((name, fs::read(path).ok()?)))
        .collect()
}

/// The shelf's file is as this Armarius left it: the window knows.
fn told(library: &Path, id: &str) {
    let bytes = path(library, id).ok().and_then(|path| fs::read(path).ok());
    let mut told = TOLD.lock().unwrap_or_else(PoisonError::into_inner);
    // (a library whose shelves were never listed: the first look at them says so)
    let Some(known) = told.get_or_insert_default().get_mut(library) else { return };
    match bytes {
        Some(bytes) => known.insert(format!("{id}.json"), bytes),
        None => known.remove(&format!("{id}.json")),
    };
}

/// Whether the shelves are not as the window knows them: true once for each change that came from
/// outside.
pub(super) fn news(library: &Path) -> bool {
    // (what Armarius is writing is looked at once `told` is said of it, as in `fields::news`)
    let _written = lock::hold([lock::shelves(library)]);
    let now = files(library);
    let mut told = TOLD.lock().unwrap_or_else(PoisonError::into_inner);
    told.get_or_insert_default().insert(library.to_path_buf(), now.clone()).as_ref() != Some(&now)
}

fn clean_name(name: &str) -> AppResult<String> {
    let name: String = name.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(NAME_LENGTH).collect();
    if name.is_empty() {
        return Err(AppError::new("shelfName", ""));
    }
    Ok(name)
}

/// The shelf with its books as they are in the library now.
fn shown(library: &Path, data: &Path, kept: Kept, ids: &HashMap<String, i64>, now: i64) -> Shelf {
    let books = match &kept.search {
        // (a search that cannot be answered now shows an empty shelf, not an error for every shelf)
        Some(search) => find::find(data, Some(library), &search.query, &search.filters, now).map(|found| found.ids).unwrap_or_default(),
        None => kept.books.iter().filter_map(|uuid| ids.get(uuid).copied()).collect(),
    };
    named(kept, books)
}

fn named(kept: Kept, books: Vec<i64>) -> Shelf {
    // (a person's own "To read" is named as the first's is: the name of its file is for an Armarius
    // that knows of no people, and would show two)
    let theirs = to_read_owner(&kept.id).flatten().is_some();
    let id = if theirs { TO_READ.into() } else { kept.id };
    let name = if theirs && kept.name.starts_with(&format!("{TO_READ_NAME} (")) { TO_READ_NAME.into() } else { kept.name };
    Shelf { id, name, kind: kept.kind, of: kept.of, search: kept.search, pinned: kept.pinned, books, created: kept.created }
}

fn show(library: &Path, data: &Path, kept: Kept, now: i64) -> AppResult<Shelf> {
    Ok(shown(library, data, kept, &index::ids_by_uuid(data)?, now))
}

/// Whether a person has this shelf in their list: everyone's, and their own.
fn is_shown_to(kept: &Kept, person: Option<&str>) -> bool {
    match to_read_owner(&kept.id) {
        Some(owner) => owner == person,
        None => kept.of.is_none() || kept.of.as_deref() == person,
    }
}

/// Every shelf of the library the person at the window has, by name.
pub fn list(library: &Path, data: &Path, now: i64) -> AppResult<Vec<Shelf>> {
    let person = index::shown(data)?;
    let ids = index::ids_by_uuid(data)?;
    // (what the window is given it knows: another person's list, asked by an e-reader, tells it nothing)
    let files = files(library);
    TOLD.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_default().insert(library.to_path_buf(), files.clone());
    Ok(every(library, &files, |kept| is_shown_to(kept, person.as_deref()), |kept| shown(library, data, kept, &ids, now)))
}

/// `list`, as this person has it whoever is at the window; everyone's shelves alone for nobody.
pub fn list_of(library: &Path, data: &Path, whose: &Whose, now: i64) -> AppResult<Vec<Shelf>> {
    let (person, own) = match whose {
        Whose::First => (None, true),
        Whose::Other(person) => (Some(person.as_str()), true),
        Whose::Nobody => (None, false),
    };
    if own && index::shown(data)?.as_deref() == person {
        return list(library, data, now);
    }
    let ids = index::ids_by_uuid(data)?;
    let is_theirs = |kept: &Kept| if own { is_shown_to(kept, person) } else { to_read_owner(&kept.id).is_none() && kept.of.is_none() };
    Ok(every(library, &files(library), is_theirs, |kept| {
        let books = match &kept.search {
            Some(search) => find::find_for(data, library, person, &search.query, &search.filters, now).map(|found| found.ids).unwrap_or_default(),
            None => kept.books.iter().filter_map(|uuid| ids.get(uuid).copied()).collect(),
        };
        named(kept, books)
    }))
}

fn every(library: &Path, files: &Files, is_wanted: impl Fn(&Kept) -> bool, show: impl Fn(Kept) -> Shelf) -> Vec<Shelf> {
    let mut shelves: Vec<Shelf> = files
        .iter()
        .filter_map(|(name, bytes)| {
            let id = name.strip_suffix(".json")?;
            path(library, id).ok()?;
            Some(Kept { id: id.to_string(), ..serde_json::from_slice(bytes).ok()? })
        })
        .filter(is_wanted)
        .map(show)
        .collect();
    shelves.sort_by(|a, b| find::fold(&a.name).cmp(&find::fold(&b.name)).then(a.id.cmp(&b.id)));
    shelves
}

/// The books on a shelf now (index ids), as this person has it: their own "To read", and a search by
/// what they read; for nobody, only a shelf that is everyone's and no search. None when there is no such shelf, or its file cannot be read.
/// A search that cannot be answered now is an error here, where `list` shows an empty shelf: who asks
/// takes books away by the answer.
pub fn books_on(library: &Path, data: &Path, whose: &Whose, id: &str, now: i64) -> AppResult<Option<Vec<i64>>> {
    let person = match whose {
        Whose::First => None,
        Whose::Other(person) => Some(person.as_str()),
        Whose::Nobody if id == TO_READ => return Err(AppError::new("personMissing", id)),
        Whose::Nobody => None,
    };
    let id = if id == TO_READ { to_read_of(person) } else { id.to_string() };
    let Ok(kept) = read(library, &id) else { return Ok(None) };
    if *whose == Whose::Nobody && kept.search.is_some() {
        return Err(AppError::new("personMissing", id));
    }
    Ok(Some(match &kept.search {
        Some(search) => find::find_for(data, library, person, &search.query, &search.filters, now)?.ids,
        None => {
            let ids = index::ids_by_uuid(data)?;
            kept.books.iter().filter_map(|uuid| ids.get(uuid).copied()).collect()
        }
    }))
}

/// A new shelf: smart when a search is given, else made by hand, with these books on it.
pub fn create(library: &Path, data: &Path, name: &str, search: Option<Search>, books: &[i64], now: i64) -> AppResult<Shelf> {
    let uuids: HashMap<i64, String> = index::ids_by_uuid(data)?.into_iter().map(|(uuid, id)| (id, uuid)).collect();
    let kept = Kept {
        id: uuid::Uuid::new_v4().to_string(),
        name: clean_name(name)?,
        kind: None,
        of: None,
        books: if search.is_some() { Vec::new() } else { books.iter().filter_map(|id| uuids.get(id).cloned()).collect() },
        search,
        pinned: true,
        created: card::iso(now),
        changed: card::iso(now),
        extra: Default::default(),
    };
    write(library, &kept)?;
    show(library, data, kept, now)
}

/// What can be changed of a shelf; what is absent stays as it is.
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Change {
    pub name: Option<String>,
    pub pinned: Option<bool>,
    /// Another search for a smart shelf.
    pub search: Option<Search>,
}

pub fn change(library: &Path, data: &Path, id: &str, change: Change, now: i64) -> AppResult<Shelf> {
    let name = change.name.as_deref().map(clean_name).transpose()?;
    let kept = rewrite(library, id, now, |kept| {
        if let Some(name) = &name {
            kept.name = name.clone();
        }
        if let Some(pinned) = change.pinned {
            kept.pinned = pinned;
        }
        // (a shelf made by hand stays one: its books would be lost)
        if let Some(search) = change.search.clone().filter(|_| kept.search.is_some()) {
            kept.search = Some(search);
        }
        Ok(())
    })?;
    show(library, data, kept, now)
}

/// Makes the shelf "To read" of this person, empty, unless there is one.
fn make_to_read(library: &Path, person: Option<&str>, now: i64) -> AppResult<()> {
    let id = to_read_of(person);
    let _held = lock::hold([lock::shelf(&id)]);
    let file = path(library, &id)?;
    if file.exists() {
        return Ok(());
    }
    let when = card::iso(now);
    let name = match person {
        Some(_) => format!("{TO_READ_NAME} ({})", people::name_of(library, person)?),
        None => TO_READ_NAME.into(),
    };
    let kept = Kept { id, name, kind: Some(TO_READ_KIND.into()), of: person.map(str::to_string), pinned: true, created: when.clone(), changed: when, ..Default::default() };
    fs::create_dir_all(library.join(SHELVES_DIR))?;
    // (one a sync tool brings at this moment is not written over)
    let _writing = lock::hold([lock::shelves(library)]);
    if card::write_json_unless_changed(&file, &kept, None)? {
        told(library, &kept.id);
    }
    Ok(())
}

/// Takes a book (its card's id) off this person's shelf "To read", since they read it: the place it
/// had there; None when it was not on it, or the shelf could not be written.
pub fn leave_to_read(library: &Path, person: Option<&str>, book: &str, now: i64) -> Option<usize> {
    let id = to_read_of(person);
    // (looked at first: most books read are on no such shelf, and its file is then left alone)
    read(library, &id).ok()?.books.iter().position(|uuid| uuid == book)?;
    let place = Cell::new(None);
    rewrite(library, &id, now, |kept| {
        place.set(kept.books.iter().position(|uuid| uuid == book));
        kept.books.retain(|uuid| uuid != book);
        Ok(())
    })
    .ok()?;
    place.get()
}

/// Puts a book back on this person's shelf "To read" where it was; false when there is no such shelf
/// any more, or the book is on it already.
pub fn back_to_read(library: &Path, person: Option<&str>, book: &str, place: usize, now: i64) -> bool {
    let put = Cell::new(false);
    let written = rewrite(library, &to_read_of(person), now, |kept| {
        put.set(!kept.books.iter().any(|uuid| uuid == book));
        if put.get() {
            kept.books.insert(place.min(kept.books.len()), book.to_string());
        }
        Ok(())
    });
    written.is_ok() && put.get()
}

/// Puts the books of a shelf made by hand in this order. A book of the shelf not named here (put on
/// it since the window read it, or whose folder is not there now) keeps its place, and one named
/// that is not on the shelf is not put on it.
pub fn order(library: &Path, data: &Path, id: &str, books: &[i64], now: i64) -> AppResult<Shelf> {
    let uuids: HashMap<i64, String> = index::ids_by_uuid(data)?.into_iter().map(|(uuid, id)| (id, uuid)).collect();
    let mut seen = HashSet::new();
    let wanted: Vec<&String> = books.iter().filter_map(|id| uuids.get(id)).filter(|uuid| seen.insert(*uuid)).collect();
    let kept = rewrite(library, id, now, |kept| {
        if kept.search.is_some() {
            return Err(AppError::new("shelfSmart", &kept.name));
        }
        let there: HashSet<&String> = kept.books.iter().collect();
        let mut next = wanted.iter().filter(|uuid| there.contains(**uuid)).map(|uuid| (*uuid).clone());
        let named: HashSet<&String> = wanted.iter().copied().collect();
        kept.books = kept.books.iter().map(|uuid| if named.contains(uuid) { next.next().unwrap_or_else(|| uuid.clone()) } else { uuid.clone() }).collect();
        Ok(())
    })?;
    show(library, data, kept, now)
}

/// Puts books on a shelf made by hand, or takes them off it. The shelf "To read" is made when it is
/// not there.
pub fn put(library: &Path, data: &Path, id: &str, books: &[i64], on: bool, now: i64) -> AppResult<Shelf> {
    let uuids: HashMap<i64, String> = index::ids_by_uuid(data)?.into_iter().map(|(uuid, id)| (id, uuid)).collect();
    let chosen: Vec<&String> = books.iter().filter_map(|id| uuids.get(id)).collect();
    if on && let Some(person) = to_read_owner(id) {
        make_to_read(library, person, now)?;
    }
    let kept = rewrite(library, id, now, |kept| {
        if kept.search.is_some() {
            return Err(AppError::new("shelfSmart", &kept.name));
        }
        if on {
            let mut there: HashSet<String> = kept.books.iter().cloned().collect();
            for uuid in &chosen {
                if there.insert((*uuid).clone()) {
                    kept.books.push((*uuid).clone());
                }
            }
        } else {
            let off: HashSet<&String> = chosen.iter().copied().collect();
            kept.books.retain(|uuid| !off.contains(uuid));
        }
        Ok(())
    })?;
    show(library, data, kept, now)
}

/// The books put by hand on a shelf (their cards' ids), as its file holds them now: what the
/// journal of gestures looks at before books are put on it or taken off (`undo.rs`).
pub fn hand_books(library: &Path, id: &str) -> AppResult<Vec<String>> {
    // (not made yet: it has none)
    if to_read_owner(id).is_some() && !path(library, id)?.exists() {
        return Ok(Vec::new());
    }
    read(library, id).map(|kept| kept.books)
}

/// Removes a shelf, as a book: its file goes to the system's recycle bin, or to the library's
/// own where the disk has none. Its books stay in the library. Where it went; None when it was
/// gone already.
pub fn remove(library: &Path, id: &str) -> AppResult<Option<Gone>> {
    remove_with(library, id, &bin::system)
}

/// Removes a shelf, its file being offered first to `system` (the system's recycle bin, or a
/// test's), then to the library's bin.
pub(crate) fn remove_with(library: &Path, id: &str, system: &dyn Fn(&Path) -> Result<(), String>) -> AppResult<Option<Gone>> {
    let _held = lock::hold([lock::shelf(id)]);
    let file = path(library, id)?;
    if !file.exists() {
        return Ok(None);
    }
    let name = read(library, id).map(|kept| kept.name).unwrap_or_default();
    // (not under the shelves' lock: a system can take seconds to answer, and every shelf would wait.
    // The watching that looks before `told` then has the window ask for its shelves once more)
    let gone = bin::away(library, &file, bin::Kind::Shelf, &name, system).map(Some).map_err(|e| AppError::new("shelfRemoveFailed", e))?;
    told(library, id);
    Ok(gone)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folder::card::{CARD_FORMAT, Card};
    use crate::folder::ensure_marker;

    /// The watching of the folder may look at any moment, between the new name of a shelf's file and
    /// the note of who wrote it too: a shelf Armarius writes is no news. (One it removes may be.)
    #[test]
    fn a_shelf_armarius_writes_is_no_news() {
        let library = std::env::temp_dir().join(format!("armarius-shelves-writing-{}", std::process::id()));
        let _ = fs::remove_dir_all(&library);
        let kept = |n: i64| Kept { id: format!("s{n}"), name: format!("Shelf {n}"), ..Default::default() };
        write(&library, &kept(0)).unwrap();
        assert_eq!((news(&library), news(&library)), (true, false));
        let taken = std::thread::scope(|s| {
            let writing = s.spawn(|| {
                for n in 1..60 {
                    write(&library, &kept(n)).unwrap();
                    rewrite(&library, "s0", n, |kept| {
                        kept.name = format!("Renamed {n}");
                        Ok(())
                    })
                    .unwrap();
                }
                make_to_read(&library, None, 60).unwrap();
            });
            let mut taken = 0;
            while !writing.is_finished() {
                taken += usize::from(news(&library));
                // (the lock has no queue: the writer is given its turn)
                std::thread::sleep(std::time::Duration::from_micros(200));
            }
            taken
        });
        assert_eq!(taken, 0, "times Armarius's own writing was taken for another program's");
        assert!(!news(&library));
        fs::write(path(&library, "s1").unwrap(), "{}").unwrap();
        assert!(news(&library), "another program's is news");
        let _ = fs::remove_dir_all(&library);
    }

    #[test]
    fn keeps_shelves_with_the_library() {
        let tmp = std::env::temp_dir().join(format!("armarius-shelves-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data) = (tmp.join("library"), tmp.join("data"));
        ensure_marker(&library, 0).unwrap();
        for (id, title, tag) in [("a", "Mort", "Fantasy"), ("b", "Sourcery", "Fantasy"), ("c", "Dune", "Science fiction")] {
            let dir = library.join("Author").join(title);
            fs::create_dir_all(&dir).unwrap();
            Card { format: CARD_FORMAT, id: id.into(), title: title.into(), authors: vec!["Author".into()], tags: vec![tag.into()], ..Default::default() }.write(&dir).unwrap();
        }
        index::scan(&library, &data, |_, _| {}).unwrap();
        let id_of = |title: &str| index::load(&data).unwrap().into_iter().find(|b| b.title == title).unwrap().id;
        let (mort, sourcery, dune) = (id_of("Mort"), id_of("Sourcery"), id_of("Dune"));
        assert!(list(&library, &data, 0).unwrap().is_empty());

        // by hand: the books in the order they were put, none twice
        let summer = create(&library, &data, "  For the   summer ", None, &[dune], 100).unwrap();
        assert_eq!((summer.name.as_str(), summer.books.clone(), summer.pinned, summer.search.is_none()), ("For the summer", vec![dune], true, true));
        let summer = put(&library, &data, &summer.id, &[mort, dune, 999], true, 200).unwrap();
        assert_eq!(summer.books, vec![dune, mort]);
        assert_eq!(put(&library, &data, &summer.id, &[dune], false, 300).unwrap().books, vec![mort]);
        assert_eq!(create(&library, &data, "   ", None, &[], 0).unwrap_err().code, "shelfName");

        // smart: it holds what its search finds now
        let fantasy = Search { query: "tag:fantasy".into(), filters: Filters::default() };
        let smart = create(&library, &data, "Fantasy", Some(fantasy.clone()), &[dune], 400).unwrap();
        assert_eq!((smart.books.clone(), smart.search.clone()), (vec![mort, sourcery], Some(fantasy)));
        assert_eq!(put(&library, &data, &smart.id, &[dune], true, 0).unwrap_err().code, "shelfSmart");
        let narrowed = Search { query: String::new(), filters: Filters { tags: vec!["Science fiction".into()], ..Default::default() } };
        let smart = change(&library, &data, &smart.id, Change { name: Some("SF".into()), pinned: Some(false), search: Some(narrowed) }, 500).unwrap();
        assert_eq!((smart.name.as_str(), smart.pinned, smart.books.clone()), ("SF", false, vec![dune]));
        // a shelf made by hand does not become a search
        let renamed = change(&library, &data, &summer.id, Change { name: Some("Été".into()), search: Some(Search::default()), ..Default::default() }, 600).unwrap();
        assert_eq!((renamed.name.as_str(), renamed.books.clone(), renamed.search.is_none()), ("Été", vec![mort], true));

        // by name, accents not counting; kept in the library's folder, one file per shelf
        assert_eq!(list(&library, &data, 0).unwrap().iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Été", "SF"]);
        assert_eq!(fs::read_dir(library.join(SHELVES_DIR)).unwrap().count(), 2);

        // a book that leaves the library leaves the shelf shown; a newer version's fields stay in the file
        let file = path(&library, &summer.id).unwrap();
        let mut raw: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        raw["colour"] = "green".into();
        fs::write(&file, raw.to_string()).unwrap();
        index::forget(&data, mort).unwrap();
        assert!(put(&library, &data, &summer.id, &[sourcery], true, 700).unwrap().books == vec![sourcery]);
        let raw: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        assert_eq!((raw["colour"].as_str(), raw["books"].as_array().unwrap().len()), (Some("green"), 2));

        // an id that is not one never reaches a file
        assert_eq!(read(&library, "../armarius").unwrap_err().code, "shelfMissing");
        assert_eq!(change(&library, &data, "nothing-here", Change::default(), 0).unwrap_err().code, "shelfMissing");

        // removed on a disk without a recycle bin: the shelf goes to the library's bin, whole
        let before = fs::read(&file).unwrap();
        let refuses = |_: &Path| Err("this disk has no recycle bin".to_string());
        assert_eq!(remove_with(&library, &summer.id, &refuses).unwrap(), Some(Gone::LibraryBin));
        assert_eq!(remove_with(&library, &summer.id, &refuses).unwrap(), None);
        assert_eq!(list(&library, &data, 0).unwrap().len(), 1);
        let binned = bin::list(&library).unwrap();
        assert_eq!(binned.iter().map(|b| (b.kind, b.name.as_str())).collect::<Vec<_>>(), [(bin::Kind::Shelf, "Été")]);
        // and comes back as it was, books and all
        let back = bin::put_back(&library, &data, &binned[0].entry).unwrap();
        assert_eq!((back.kind, back.place), (bin::Kind::Shelf, format!(".armarius/shelves/{}.json", summer.id)));
        assert_eq!(fs::read(&file).unwrap(), before);
        assert_eq!(list(&library, &data, 0).unwrap().len(), 2);
        assert_eq!(read(&library, &summer.id).unwrap().books.len(), 2);
        // a shelf back in its place meanwhile is not written over: the one in the bin stays there
        assert_eq!(remove_with(&library, &summer.id, &refuses).unwrap(), Some(Gone::LibraryBin));
        fs::write(&file, &before).unwrap();
        let entry = bin::list(&library).unwrap()[0].entry.clone();
        assert_eq!(bin::put_back(&library, &data, &entry).unwrap_err().code, "binPlaceTaken");
        assert_eq!(bin::list(&library).unwrap().len(), 1);
        // the system's bin takes it: nothing more in the library's
        // (the test deletes for good, to leave nothing in the real recycle bin)
        let deletes = |f: &Path| fs::remove_file(f).map_err(|e| e.to_string());
        assert_eq!(remove_with(&library, &summer.id, &deletes).unwrap(), Some(Gone::SystemBin));
        assert_eq!(list(&library, &data, 0).unwrap().len(), 1);
        assert_eq!(bin::list(&library).unwrap().len(), 1);
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_shelf_changed_by_another_device_meanwhile_keeps_both_changes() {
        let tmp = std::env::temp_dir().join(format!("armarius-shelves-crossed-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data) = (tmp.join("library"), tmp.join("data"));
        ensure_marker(&library, 0).unwrap();
        index::scan(&library, &data, |_, _| {}).unwrap();
        let shelf = create(&library, &data, "Summer", None, &[], 100).unwrap();
        let file = path(&library, &shelf.id).unwrap();
        // between the reading and the writing, a sync tool brings the other device's change: a book put there
        let tries = std::cell::Cell::new(0);
        let kept = rewrite(&library, &shelf.id, 200, |kept| {
            tries.set(tries.get() + 1);
            if tries.get() == 1 {
                let mut theirs = kept.clone();
                theirs.books.push("card-from-the-other-device".into());
                fs::write(&file, serde_json::to_vec(&theirs).unwrap()).unwrap();
            }
            kept.name = "Summer reading".into();
            Ok(())
        })
        .unwrap();
        assert_eq!(tries.get(), 2);
        assert_eq!((kept.name.as_str(), kept.books.clone()), ("Summer reading", vec!["card-from-the-other-device".to_string()]));
        let on_disk = read(&library, &shelf.id).unwrap();
        assert_eq!((on_disk.name.as_str(), on_disk.books.len()), ("Summer reading", 1));
        crate::folder::index::close(&data);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// What the window sends (see `finding.ts`) is read as it is written there.
    #[test]
    fn reads_what_the_window_sends() {
        let search: Search = serde_json::from_value(serde_json::json!({
            "query": "tag:fantasy tolkien",
            "filters": { "read": "unread", "languages": ["fr", "und"], "tags": ["Fantasy"], "formats": ["EPUB"], "rating": 4, "publishers": ["Gollancz"], "yearFrom": 1970, "yearTo": 1990, "addedDays": 30, "organized": false, "reader": "none" }
        }))
        .unwrap();
        let f = &search.filters;
        assert_eq!(search.query, "tag:fantasy tolkien");
        assert_eq!(
            (f.read.as_deref(), f.rating, f.year_from, f.year_to, f.added_days, f.organized, f.reader.as_deref()),
            (Some("unread"), Some(4), Some(1970), Some(1990), Some(30), Some(false), Some("none"))
        );
        assert_eq!((f.languages.len(), f.tags.len(), f.formats.len(), f.publishers.len()), (2, 1, 1, 1));
        // written back the same, without what is not set
        assert_eq!(
            serde_json::to_value(Search { query: "mort".into(), filters: Filters { rating: Some(0), ..Filters::default() } }).unwrap(),
            serde_json::json!({ "query": "mort", "filters": { "rating": 0 } })
        );
        let change: Change = serde_json::from_value(serde_json::json!({ "pinned": false })).unwrap();
        assert_eq!((change.name, change.pinned, change.search.is_none()), (None, Some(false), true));
    }
}
