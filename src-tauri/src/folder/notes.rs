//! A book's highlights, notes and bookmarks: `notes.json` in the book's folder, beside its card
//! (READER.md, decisions 2 to 4). It follows the book wherever its folder goes: renamed, in the
//! bin, brought to another computer.
//!
//! ```text
//! { "version": 1, "notes": [ { "id", "kind", "format", "cfi", "fraction", … }, … ] }
//! ```
//!
//! Several computers write this file. It is written as a shelf is (`shelves.rs`): under the book's
//! lock, only if it is still as it was read, else read again and the change made on it, three
//! times at most. What this version does not know (a key, a kind of note, a note of another shape)
//! is kept as it is and written back: the file is held here as the JSON it is, and a note is read
//! out of it only to be shown.
//!
//! A note removed stays in the file with the mark `gone`, so that another computer's file put
//! together with this one does not bring it back; each note says when it last changed, and of two
//! versions of one note the later is kept (`merged`).

use super::card::{self, Open};
use super::{cut_point, index, people};
use crate::durable;
use crate::error::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

pub const NOTES_FILE: &str = "notes.json";
/// The version of the file's layout this version writes. A file of a later one is read as well as
/// it can be, and never written.
const VERSION: u64 = 1;
/// How many times a change is made again on a file another program changed under it.
const TRIES: usize = 3;
/// The most a passage holds, in characters; what the reader wrote; a place in a file.
pub const TEXT_MOST: usize = 2_000;
pub const WORDS_MOST: usize = 20_000;
const CFI_MOST: usize = 4_000;
/// What is kept of the text on each side of the passage, and of a chapter's name.
const AROUND: usize = 40;
const CHAPTER_MOST: usize = 300;
/// The kinds of note this version knows: another is kept in the file and not shown.
const KINDS: [&str; 3] = ["highlight", "note", "bookmark"];

/// A note as the window shows it.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Note {
    pub id: String,
    /// "highlight", "note" or "bookmark".
    pub kind: String,
    /// The format of the file the place was taken in ("EPUB").
    pub format: String,
    /// The place in that file; absent when it is known by its text and its part of the book alone.
    pub cfi: Option<String>,
    /// The part of the book before it, 0 to 1.
    pub fraction: f64,
    pub chapter: Option<String>,
    /// The passage, and what is on each side of it.
    pub text: String,
    pub before: String,
    pub after: String,
    pub colour: Option<String>,
    /// What the reader wrote.
    pub words: String,
    pub made: String,
    pub changed: String,
    /// The person; None is the library's first.
    pub by: Option<String>,
    /// What it was made with: "armarius", "kobo", "koreader".
    pub from: String,
    pub gone: bool,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Highlight,
    Note,
    Bookmark,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Colour {
    Yellow,
    Green,
    Blue,
    Pink,
    Violet,
}

/// A note as the window gives it: with `id`, one of the book's, changed; without, a new one.
#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct NoteDraft {
    #[serde(default)]
    pub id: Option<String>,
    pub kind: Kind,
    pub format: String,
    #[serde(default)]
    pub cfi: Option<String>,
    pub fraction: f64,
    #[serde(default)]
    pub chapter: Option<String>,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub before: String,
    #[serde(default)]
    pub after: String,
    #[serde(default)]
    pub colour: Option<Colour>,
    #[serde(default)]
    pub words: String,
    #[serde(default)]
    pub by: Option<String>,
}

fn first(text: &str, most: usize) -> String {
    text.chars().take(most).collect()
}

fn last(text: &str, most: usize) -> String {
    text.chars().skip(text.chars().count().saturating_sub(most)).collect()
}

impl NoteDraft {
    /// The fields of the note, as the file holds them.
    fn fields(&self) -> AppResult<Map<String, Value>> {
        for (what, text, most) in [("text", self.text.as_str(), TEXT_MOST), ("words", &self.words, WORDS_MOST), ("cfi", self.cfi.as_deref().unwrap_or_default(), CFI_MOST)] {
            let long = text.chars().count();
            if long > most {
                return Err(AppError::new("noteTooLong", format!("{what}: {long} characters, {most} at most")));
            }
        }
        if !self.fraction.is_finite() {
            return Err(AppError::new("internal", "a note's place"));
        }
        let fields = json!({
            "kind": self.kind,
            "format": first(&self.format, 20).to_uppercase(),
            "cfi": self.cfi,
            "fraction": self.fraction.clamp(0.0, 1.0),
            "chapter": self.chapter.as_deref().map(|name| first(name, CHAPTER_MOST)),
            "text": self.text,
            "before": last(&self.before, AROUND),
            "after": first(&self.after, AROUND),
            "colour": self.colour,
            "words": self.words,
            "by": self.by,
        });
        match fields {
            Value::Object(fields) => Ok(fields),
            _ => Err(AppError::new("internal", "a note that is no object")),
        }
    }
}

// ---------------------------------------------------------------- The file

fn id_of(note: &Value) -> Option<&str> {
    note.get("id")?.as_str().filter(|id| !id.is_empty())
}

fn is_gone(note: &Value) -> bool {
    note.get("gone").and_then(Value::as_bool).unwrap_or(false)
}

fn changed_of(note: &Value) -> &str {
    note.get("changed").and_then(Value::as_str).unwrap_or_default()
}

/// The date of a change made now to a version changed at `then`: after it whatever the clocks
/// say, so that the change is the later of the two on every computer.
fn after(then: &str, now: i64) -> String {
    card::iso(card::secs_of(then).map_or(now, |then| now.max(then.saturating_add(1))))
}

/// Which of two versions of one note is kept: the one changed later; of two changed in the same
/// second, the one removed, then the one that has its exact place; else either, but the same one
/// on every computer.
fn later(a: &Value, b: &Value) -> Ordering {
    let when = |note: &Value| card::secs_of(changed_of(note));
    let placed = |note: &Value| note.get("cfi").is_some_and(Value::is_string);
    when(a).cmp(&when(b)).then_with(|| is_gone(a).cmp(&is_gone(b))).then_with(|| placed(a).cmp(&placed(b))).then_with(|| a.to_string().cmp(&b.to_string()))
}

/// The marks `gone` and `changed` of a note, set now.
fn set_gone(note: &mut Value, gone: bool, now: i64) {
    let when = after(changed_of(note), now);
    if let Some(fields) = note.as_object_mut() {
        fields.insert("gone".into(), gone.into());
        fields.insert("changed".into(), when.into());
    }
}

/// A `notes.json`, as it is: every key of it, known here or not.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Notes {
    /// The file but its notes.
    rest: Map<String, Value>,
    list: Vec<Value>,
}

impl Notes {
    /// The notes in the bytes of a file; "badNotes" when they are none. `what` names the file.
    pub fn parse(bytes: &[u8], what: &Path) -> AppResult<Notes> {
        let bad = |why: &dyn std::fmt::Display| AppError::new("badNotes", format!("{}: {why}", what.display()));
        let mut rest: Map<String, Value> = serde_json::from_slice(bytes).map_err(|e| bad(&e))?;
        let list = match rest.remove("notes") {
            Some(Value::Array(list)) => list,
            None => Vec::new(),
            Some(_) => return Err(bad(&"its notes are no list")),
        };
        Ok(Notes { rest, list })
    }

    /// The bytes of the file, as Armarius writes them.
    pub fn bytes(&self) -> AppResult<Vec<u8>> {
        let mut file = self.rest.clone();
        file.entry("version").or_insert_with(|| VERSION.into());
        file.insert("notes".into(), Value::Array(self.list.clone()));
        card::json_bytes(&file)
    }

    /// Refuses a file of a later version, whose layout may be another: writing it back could lose
    /// what it says.
    fn known(self, what: &Path) -> AppResult<Notes> {
        match self.rest.get("version") {
            Some(version) if version.as_u64().is_none_or(|version| version > VERSION) => Err(AppError::new("newerLibrary", what.display())),
            _ => Ok(self),
        }
    }

    fn find(&mut self, id: &str) -> Option<&mut Value> {
        self.list.iter_mut().find(|note| id_of(note) == Some(id))
    }

    /// The notes to show: those not gone, of a kind and a shape this version knows, in the order
    /// of the book; those of this person (None: the library's first), as each has their own.
    fn shown(&self, person: Option<&str>) -> Vec<Note> {
        let mut notes: Vec<Note> = self.list.iter().filter(|note| !is_gone(note)).filter_map(read_note).filter(|note| note.by.as_deref() == person).collect();
        notes.sort_by(|a, b| a.fraction.total_cmp(&b.fraction).then_with(|| a.made.cmp(&b.made)).then_with(|| a.id.cmp(&b.id)));
        notes
    }
}

/// A note of the file as the window shows it; None when this version does not know it.
fn read_note(note: &Value) -> Option<Note> {
    id_of(note)?;
    Note::deserialize(note).ok().filter(|note| KINDS.contains(&note.kind.as_str()))
}

/// Two versions of one book's notes put together: every note of both, of one that both have the
/// version changed later (`later`), a note removed staying removed. A key of the file only one of
/// them has is kept. The same whichever of the two is given first, so that two computers putting
/// the same files together write the same file.
pub fn merged(mine: &Notes, theirs: &Notes) -> Notes {
    let mut rest = mine.rest.clone();
    for (key, value) in &theirs.rest {
        let (own, other) = (rest.get(key).map(Value::to_string), value.to_string());
        if own.is_none_or(|own| own < other) {
            rest.insert(key.clone(), value.clone());
        }
    }
    let mut by_id: BTreeMap<&str, &Value> = BTreeMap::new();
    let mut unnamed: Vec<&Value> = Vec::new();
    for note in mine.list.iter().chain(&theirs.list) {
        match id_of(note) {
            Some(id) => {
                let kept = by_id.entry(id).or_insert(note);
                if later(note, kept) == Ordering::Greater {
                    *kept = note;
                }
            }
            None if !unnamed.contains(&note) => unnamed.push(note),
            None => {}
        }
    }
    let made = |note: &Value| note.get("made").and_then(Value::as_str).unwrap_or_default().to_string();
    let mut list: Vec<Value> = by_id.into_values().cloned().collect();
    list.sort_by_cached_key(made);
    unnamed.sort_by_cached_key(|note| note.to_string());
    list.extend(unnamed.into_iter().cloned());
    Notes { rest, list }
}

/// The file's bytes; None when there is none. A file that is there and cannot be read (held by
/// another program) is an error, never "none": it would be written over.
fn on_disk(path: &Path) -> AppResult<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(AppError::io(format!("{}: {e}", path.display()))),
    }
}

/// The notes of the book in `dir`; none when it has no file.
fn read(dir: &Path) -> AppResult<Notes> {
    let path = dir.join(NOTES_FILE);
    on_disk(&path)?.map_or(Ok(Notes::default()), |bytes| Notes::parse(&bytes, &path))
}

/// Puts with the notes of the book in `dir`, whose lock the caller holds, another version of the
/// file (`theirs`, read from `from`): both versions are in `history/` first. The entry that holds
/// this one as it was; None when the other had nothing more to say. An error when either is no
/// notes, or of a later version: nothing is written then.
pub(super) fn put_version(dir: &Path, theirs: &[u8], from: &Path, now: i64) -> AppResult<Option<String>> {
    let path = dir.join(NOTES_FILE);
    let other = Notes::parse(theirs, from)?.known(from)?;
    for _ in 0..TRIES {
        let seen = on_disk(&path)?.ok_or_else(|| AppError::new("noOriginal", path.display()))?;
        let mine = Notes::parse(&seen, &path)?.known(&path)?;
        let made = merged(&mine, &other);
        let [own, _] = card::keep_versions(dir, NOTES_FILE, &seen, theirs, now)?;
        if made == mine {
            return Ok(None);
        }
        if replace(&path, &seen, &made.bytes()?)? {
            return Ok(Some(own));
        }
    }
    Err(AppError::new("notesChanged", path.display()))
}

/// Writes the file whole, only if it still holds `seen`.
fn replace(path: &Path, seen: &[u8], bytes: &[u8]) -> AppResult<bool> {
    let written = durable::write_unless_changed(path, bytes, || {
        cut_point();
        on_disk(path).is_ok_and(|now| now.as_deref() == Some(seen))
    })?;
    if written {
        wrote(path, false, Some(seen), bytes);
        cut_point();
    }
    Ok(written)
}

/// Puts back the notes the entry `kept` of `history/` holds, in the book in `dir`, whose lock the
/// caller holds: only if the file is still as it was then (`is`). The entry that holds what they
/// were until now, told to `about_to` with the notes just before these are written.
pub(super) fn put_back(dir: &Path, kept: &str, is: impl Fn(&[u8]) -> bool, about_to: impl FnOnce(&str, &[u8]), now: i64) -> AppResult<String> {
    let path = dir.join(NOTES_FILE);
    let changed = || AppError::new("changedSince", path.display());
    let seen = on_disk(&path)?.filter(|seen| is(seen)).ok_or_else(changed)?;
    let before = on_disk(&dir.join(card::HISTORY_DIR).join(format!("{kept}-{NOTES_FILE}")))?.ok_or_else(|| AppError::new("historyGone", path.display()))?;
    Notes::parse(&before, &path)?.known(&path)?;
    let [again, _] = card::keep_versions(dir, NOTES_FILE, &seen, &before, now)?;
    about_to(&again, &before);
    if replace(&path, &seen, &before)? { Ok(again) } else { Err(changed()) }
}

/// Changes the notes of the book in `dir`, whose lock the caller holds. A file another program
/// changed between the reading and the writing is not written over: it is read again and `change`
/// made on it. Nothing is written when `change` changes nothing. `by_window` says the window asked
/// for the change, and so knows of it (see `KNOWN`).
fn rewrite<T>(dir: &Path, by_window: bool, change: impl Fn(&mut Notes) -> AppResult<T>) -> AppResult<T> {
    let path = dir.join(NOTES_FILE);
    for _ in 0..TRIES {
        let seen = on_disk(&path)?;
        let before = seen.as_deref().map_or(Ok(Notes::default()), |bytes| Notes::parse(bytes, &path))?.known(&path)?;
        let mut notes = before.clone();
        let done = change(&mut notes)?;
        if notes == before {
            return Ok(done);
        }
        let bytes = notes.bytes()?;
        let written = durable::write_unless_changed(&path, &bytes, || {
            cut_point();
            on_disk(&path).is_ok_and(|now| now == seen)
        })?;
        if written {
            wrote(&path, by_window, seen.as_deref(), &bytes);
            cut_point();
            return Ok(done);
        }
    }
    Err(AppError::new("notesChanged", path.display()))
}

// ---------------------------------------------------------------- What the window knows

/// A book's `notes.json` → what it held when the window last read it, or wrote it itself. The
/// folder's watcher tells the window of a file that holds something else (`told_already`).
static KNOWN: Mutex<Option<HashMap<PathBuf, u64>>> = Mutex::new(None);

fn known() -> MutexGuard<'static, Option<HashMap<PathBuf, u64>>> {
    KNOWN.lock().unwrap_or_else(PoisonError::into_inner)
}

fn mark(bytes: Option<&[u8]>) -> u64 {
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish()
}

/// The window's own change leaves it knowing the file, if it knew what the change was made on:
/// a note another computer brought a moment before is in the file now, and the window has not
/// heard of it.
fn wrote(path: &Path, by_window: bool, seen: Option<&[u8]>, bytes: &[u8]) {
    let mut known = known();
    let known = known.get_or_insert_default();
    if by_window && known.get(path) == Some(&mark(seen)) {
        known.insert(path.to_path_buf(), mark(Some(bytes)));
    } else {
        known.remove(path);
    }
}

/// Whether the window knows the notes of the book in `dir` as they are on the disk now.
pub fn told_already(dir: &Path) -> bool {
    let path = dir.join(NOTES_FILE);
    let Ok(bytes) = on_disk(&path) else { return false };
    known().as_ref().and_then(|known| known.get(&path)) == Some(&mark(bytes.as_deref()))
}

// ---------------------------------------------------------------- The window's gestures

/// The book's notes, in its order, those removed left out: those of who is at the window.
pub fn get(library: &Path, data: &Path, id: i64) -> AppResult<Vec<Note>> {
    let location = index::by_id(data, id)?.ok_or_else(|| AppError::new("bookNotInLibrary", id))?;
    let path = library.join(&location.folder).join(NOTES_FILE);
    let bytes = on_disk(&path)?;
    let notes = bytes.as_deref().map_or(Ok(Notes::default()), |bytes| Notes::parse(bytes, &path))?;
    known().get_or_insert_default().insert(path, mark(bytes.as_deref()));
    Ok(notes.shown(index::shown(data)?.as_deref()))
}

/// How many notes `get` would show this person of the book in `dir`; none when they cannot be read.
pub fn count(dir: &Path, person: Option<&str>) -> usize {
    read(dir).map_or(0, |notes| notes.shown(person).len())
}

fn one(library: &Path, data: &Path, id: i64, change: impl Fn(&mut Notes) -> AppResult<Value>) -> AppResult<Note> {
    let (_, open) = Open::book(library, data, id)?;
    let note = rewrite(&open.dir, true, change)?;
    Note::deserialize(&note).map_err(|e| AppError::new("internal", e))
}

/// Puts a note in the book: a new one, or one it has, changed. One removed meanwhile (on another
/// computer) comes back with the change, which is the later of the two.
pub fn put(library: &Path, data: &Path, id: i64, draft: &NoteDraft, now: i64) -> AppResult<Note> {
    let mut fields = draft.fields()?;
    // (it is of who is at the window, whom the window does not name)
    if let Some(person) = people::at_window(library, data)? {
        fields.insert("by".into(), person.into());
    }
    let new = new_id();
    one(library, data, id, |notes| {
        let Some(id) = &draft.id else {
            let mut note = fields.clone();
            for (key, value) in [("id", Value::from(new.as_str())), ("made", card::iso(now).into()), ("changed", card::iso(now).into()), ("from", "armarius".into()), ("gone", false.into())] {
                note.insert(key.into(), value);
            }
            notes.list.push(Value::Object(note.clone()));
            return Ok(Value::Object(note));
        };
        let note = notes.find(id).ok_or_else(|| AppError::new("noteNotFound", id))?;
        let kept = note.as_object_mut().ok_or_else(|| AppError::new("noteNotFound", id))?;
        let same = !kept.get("gone").and_then(Value::as_bool).unwrap_or(false) && fields.iter().all(|(key, value)| kept.get(key).unwrap_or(&Value::Null) == value);
        if !same {
            kept.extend(fields.clone());
            set_gone(note, false, now);
        }
        Ok(note.clone())
    })
}

/// Removes a note: it stays in the file, marked `gone`.
pub fn remove(library: &Path, data: &Path, id: i64, note: &str, now: i64) -> AppResult<()> {
    turn(library, data, id, note, true, now).map(drop)
}

/// Brings back a note removed.
pub fn restore(library: &Path, data: &Path, id: i64, note: &str, now: i64) -> AppResult<Note> {
    turn(library, data, id, note, false, now)
}

fn turn(library: &Path, data: &Path, id: i64, note: &str, gone: bool, now: i64) -> AppResult<Note> {
    one(library, data, id, |notes| {
        let found = notes.find(note).filter(|found| read_note(found).is_some()).ok_or_else(|| AppError::new("noteNotFound", note))?;
        if is_gone(found) != gone {
            set_gone(found, gone, now);
        }
        Ok(found.clone())
    })
}

// ---------------------------------------------------------------- Two books made one

/// The notes a merge brought into a book: each one's id → when the book's file says it last
/// changed, as the merge left it. One changed since is the user's (`take_back`).
pub type Brought = BTreeMap<String, String>;

/// Whether the notes of the book in `from` can go with it into the book in `dir`: asked before
/// anything of a merge is written, since the other book is not to leave with notes not brought.
pub(super) fn can_bring(dir: &Path, from: &Path) -> AppResult<()> {
    let theirs = read(from)?.known(&from.join(NOTES_FILE))?;
    if !theirs.list.is_empty() {
        read(dir)?.known(&dir.join(NOTES_FILE))?;
    }
    Ok(())
}

/// The key a note has when a merge made it of another (`bring`): the id of that one, so that the
/// versions of one note are known as such.
const TWIN_OF: &str = "twinOf";

/// The note this one is a version of: the one a merge made it of, else itself.
fn root(note: &Value) -> Option<&str> {
    note.get(TWIN_OF).and_then(Value::as_str).or_else(|| id_of(note))
}

/// What a note says beside its passage, its words, its exact place, and what the file keeps of it.
fn rest_of(note: &Value) -> BTreeMap<&str, &Value> {
    let apart = ["id", TWIN_OF, "changed", "gone", "cfi", "text", "words"];
    note.as_object().into_iter().flatten().filter(|(key, value)| !apart.contains(&key.as_str()) && !value.is_null()).map(|(key, value)| (key.as_str(), value)).collect()
}

/// The keys of `rest_of` this version knows, for the kinds of note it knows.
const KNOWN_KEYS: [&str; 10] = ["kind", "format", "fraction", "chapter", "before", "after", "colour", "made", "by", "from"];

/// Whether `kept`, another version of `note`, shows all that it says: the same passage, with every
/// word. For the rest (a colour) the version changed later is right, as everywhere; but what this
/// version does not know must be the same in both.
fn says(kept: &Value, note: &Value) -> bool {
    let text = |note: &Value, key: &str| match note.get(key) {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.trim().to_string(),
        Some(other) => other.to_string(),
    };
    if is_gone(kept) || text(kept, "text") != text(note, "text") || !text(kept, "words").contains(&text(note, "words")) {
        return false;
    }
    let (own, other) = (rest_of(kept), rest_of(note));
    let known = |note: &Value| note.get("kind").and_then(Value::as_str).is_some_and(|kind| KINDS.contains(&kind));
    let unknown =
        |rest: &BTreeMap<&str, &Value>| -> Vec<(String, Value)> { rest.iter().filter(|(key, _)| !KNOWN_KEYS.contains(key)).map(|(key, value)| (key.to_string(), (*value).clone())).collect() };
    own == other || (known(kept) && known(note) && unknown(&own) == unknown(&other) && card::secs_of(changed_of(kept)) >= card::secs_of(changed_of(note)))
}

/// Whether `mine` shows this note: a version of it with all that it says.
fn holds(mine: &Notes, note: &Value) -> bool {
    match root(note) {
        Some(of) => mine.list.iter().any(|own| root(own) == Some(of) && says(own, note)),
        None => mine.list.contains(note),
    }
}

/// Whether every note the book in `from` has, but those removed, is in the book in `dir` (None:
/// no book is known to have them): asked last, before the first goes.
pub(super) fn all_in(dir: Option<&Path>, from: &Path) -> AppResult<bool> {
    let theirs = read(from)?.known(&from.join(NOTES_FILE))?;
    // (nothing to look for: the kept one's file, which may not read, is not asked for)
    if theirs.list.iter().all(is_gone) {
        return Ok(true);
    }
    Ok(all_shown(&dir.map_or(Ok(Notes::default()), read)?, &theirs))
}

/// Whether every note `theirs` shows is in `mine`.
fn all_shown(mine: &Notes, theirs: &Notes) -> bool {
    theirs.list.iter().filter(|note| !is_gone(note)).all(|note| holds(mine, note))
}

/// Puts the notes of the book in `from` with those of the book in `dir`, whose lock the caller
/// holds. Nothing either book shows is lost, whatever was done to the two since an earlier merge
/// that was taken back:
/// - a note the book kept shows stays as it is. When the other's version of it says something that
///   one does not (`says`), that version is added beside it, as a note of its own (`TWIN_OF`);
/// - a note the other shows and the kept one has as removed comes back;
/// - a removal in the other takes nothing from the book kept.
///
/// A place is exact in the file it was taken in: where the book kept has another file of that
/// format (`another_file` names those), the place is let go, and the note is found by its text and
/// its part of the book. `again` is what an earlier merge had brought and "Undo" took back: a note
/// of it the other book has no more in any form comes back too. The notes brought, those of `again`
/// that are there still included, and those of it a turn that was killed brought already (`cut`).
pub(super) fn bring(dir: &Path, from: Option<&Path>, another_file: &[String], again: &Brought, cut: bool, now: i64) -> AppResult<Brought> {
    let theirs = match from {
        Some(from) => read(from)?.known(&from.join(NOTES_FILE))?,
        None => Notes::default(),
    };
    if theirs.list.is_empty() && again.is_empty() {
        return Ok(Brought::new());
    }
    rewrite(dir, false, |mine| Ok(put_together(mine, &theirs, another_file, again, cut, now)))
}

/// The notes shown: each one's id → when it last changed.
fn live(notes: &Notes) -> BTreeMap<String, String> {
    notes.list.iter().filter(|note| !is_gone(note)).filter_map(|note| Some((id_of(note)?.to_string(), changed_of(note).to_string()))).collect()
}

/// What `bring` does, on the notes themselves.
fn put_together(mine: &mut Notes, theirs: &Notes, another_file: &[String], again: &Brought, cut: bool, now: i64) -> Brought {
    let had = live(mine);
    for own in &mut mine.list {
        let taken_back = is_gone(own) && id_of(own).is_some_and(|id| again.get(id).is_some_and(|when| when == changed_of(own)));
        if taken_back && !theirs.list.iter().any(|note| root(note) == root(own)) {
            set_gone(own, false, now);
        }
    }
    // no two notes that come have one id, and none has that of a note shown here: `merged` would
    // keep only one of them
    let mut coming: BTreeMap<String, Value> = BTreeMap::new();
    let mut unnamed = Vec::new();
    for note in theirs.list.iter().filter(|note| is_gone(note)) {
        if let Some(id) = id_of(note).filter(|id| !had.contains_key(*id)) {
            coming.insert(id.to_string(), note.clone());
        }
    }
    for note in theirs.list.iter().filter(|note| !is_gone(note)) {
        let Some(id) = id_of(note) else {
            unnamed.push(note.clone());
            continue;
        };
        if holds(mine, note) || coming.values().any(|own| root(own) == root(note) && says(own, note)) {
            continue;
        }
        let of = root(note).unwrap_or(id).to_string();
        let free = |id: &str| !had.contains_key(id) && !coming.contains_key(id);
        // its own id; else that of the same note, brought by an earlier merge and taken back; else a new one
        let earlier = || {
            let same = |own: &&Value| is_gone(own) && root(own) == Some(&of) && says(&shown_again(own), note) && says(note, &shown_again(own));
            mine.list.iter().filter(same).filter_map(id_of).find(|id| free(id) && !theirs.list.iter().any(|note| id_of(note) == Some(id))).map(str::to_string)
        };
        let named = if free(id) { id.to_string() } else { earlier().unwrap_or_else(new_id) };
        let removed = mine.list.iter().find(|own| id_of(own) == Some(&named)).map(|own| changed_of(own).to_string());
        let mut note = note.clone();
        let format = note.get("format").and_then(Value::as_str).unwrap_or_default();
        let elsewhere = another_file.iter().any(|other| other.eq_ignore_ascii_case(format));
        if let Some(fields) = note.as_object_mut() {
            if elsewhere {
                fields.insert("cfi".into(), Value::Null);
            }
            if named != of {
                fields.insert(TWIN_OF.into(), of.into());
            }
            fields.insert("id".into(), named.as_str().into());
            // (it comes, later than the removal the taking back of an earlier merge left)
            if let Some(removed) = removed {
                fields.insert("changed".into(), after(&removed, now).into());
            }
        }
        coming.insert(named, note);
    }
    if !coming.is_empty() || !unnamed.is_empty() {
        *mine = merged(mine, &Notes { rest: theirs.rest.clone(), list: coming.into_values().chain(unnamed).collect() });
    }
    live(mine).into_iter().filter(|(id, when)| !had.contains_key(id) || again.get(id) == Some(when) || (cut && again.contains_key(id))).collect()
}

/// A note removed, as it was before.
fn shown_again(note: &Value) -> Value {
    let mut note = note.clone();
    if let Some(fields) = note.as_object_mut() {
        fields.insert("gone".into(), false.into());
    }
    note
}

/// Sixteen hexadecimal characters no other note has.
fn new_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()[16..].to_string()
}

/// Takes out of the book in `dir`, whose lock the caller holds, the notes a merge brought (they
/// are `gone`, as a note removed is), but those changed since. Only those the other book, back in
/// `other`, shows again with all that they say: one that did not come back (its bin was emptied),
/// or came back without them, leaves them here, their only place. Those taken out; those a turn that
/// was killed took out already included (`cut`).
pub(super) fn take_back(dir: &Path, other: Option<&Path>, brought: &Brought, cut: bool, now: i64) -> AppResult<Brought> {
    if brought.is_empty() {
        return Ok(Brought::new());
    }
    let theirs = other.map_or(Ok(Notes::default()), read)?;
    rewrite(dir, false, |mine| Ok(take_out(mine, &theirs, brought, cut, now)))
}

/// What `take_back` does, on the notes themselves.
fn take_out(mine: &mut Notes, theirs: &Notes, brought: &Brought, cut: bool, now: i64) -> Brought {
    let mut out = Brought::new();
    for note in &mut mine.list {
        let Some(id) = id_of(note).map(str::to_string) else { continue };
        if !is_gone(note) && brought.get(&id).is_some_and(|when| when == changed_of(note)) && holds(theirs, note) {
            set_gone(note, true, now);
            out.insert(id, changed_of(note).to_string());
        } else if cut && is_gone(note) && brought.contains_key(&id) {
            out.insert(id, changed_of(note).to_string());
        }
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::folder::card::Card;
    use std::fs;

    const NOW: i64 = 1_795_500_000;

    fn count(dir: &Path) -> usize {
        super::count(dir, None)
    }

    struct Place {
        tmp: PathBuf,
        library: PathBuf,
        data: PathBuf,
        id: i64,
    }

    impl Drop for Place {
        fn drop(&mut self) {
            index::close(&self.data);
            let _ = fs::remove_dir_all(&self.tmp);
        }
    }

    impl Place {
        fn file(&self) -> PathBuf {
            self.library.join("Terry Pratchett/Mort").join(NOTES_FILE)
        }

        fn put(&self, draft: &NoteDraft, now: i64) -> AppResult<Note> {
            put(&self.library, &self.data, self.id, draft, now)
        }

        fn get(&self) -> AppResult<Vec<Note>> {
            get(&self.library, &self.data, self.id)
        }
    }

    /// A library of one book.
    fn one_book(name: &str) -> Place {
        let tmp = std::env::temp_dir().join(format!("armarius-notes-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data) = (tmp.join("library"), tmp.join("data"));
        crate::folder::ensure_marker(&library, 0).unwrap();
        let dir = library.join("Terry Pratchett/Mort");
        fs::create_dir_all(&dir).unwrap();
        Card { format: card::CARD_FORMAT, id: "mort".into(), title: "Mort".into(), authors: vec!["Terry Pratchett".into()], ..Default::default() }.write(&dir).unwrap();
        index::scan(&library, &data, |_, _| {}).unwrap();
        let id = index::by_card_id(&data, "mort").unwrap().unwrap().id;
        Place { tmp, library, data, id }
    }

    /// A highlight of this passage at this part of the book.
    pub(crate) fn highlight(text: &str, fraction: f64) -> NoteDraft {
        NoteDraft {
            id: None,
            kind: Kind::Highlight,
            format: "epub".into(),
            cfi: Some("epubcfi(/6/4!/4/2)".into()),
            fraction,
            chapter: Some("One".into()),
            text: text.into(),
            before: String::new(),
            after: String::new(),
            colour: Some(Colour::Yellow),
            words: String::new(),
            by: None,
        }
    }

    fn texts(notes: &[Note]) -> Vec<&str> {
        notes.iter().map(|note| note.text.as_str()).collect()
    }

    fn json_of(path: &Path) -> Value {
        serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
    }

    #[test]
    fn a_note_is_made_changed_removed_and_restored() {
        let place = one_book("life");
        assert_eq!(place.get().unwrap(), []);
        assert!(!place.file().exists(), "asking writes nothing");

        let second = place.put(&highlight("the second", 0.6), NOW).unwrap();
        let first = place.put(&NoteDraft { before: "x".repeat(50) + "end", after: "start".to_string() + &"y".repeat(50), ..highlight("the first", 0.2) }, NOW).unwrap();
        assert_eq!((first.id.len(), first.kind.as_str(), first.format.as_str(), first.from.as_str(), first.colour.as_deref()), (16, "highlight", "EPUB", "armarius", Some("yellow")));
        assert_eq!((first.made.as_str(), &first.changed), (card::iso(NOW).as_str(), &first.made));
        assert_eq!((first.before.len(), first.before.ends_with("xend"), first.after.len(), first.after.starts_with("starty")), (40, true, 40, true));
        assert_eq!(texts(&place.get().unwrap()), ["the first", "the second"], "in the order of the book");
        assert_eq!(count(place.file().parent().unwrap()), 2);

        // changed, in the same second: later than it was all the same
        let changed = place.put(&NoteDraft { id: Some(first.id.clone()), kind: Kind::Note, words: "so true".into(), colour: None, ..highlight("the first", 0.2) }, NOW).unwrap();
        assert_eq!((changed.id.as_str(), changed.kind.as_str(), changed.words.as_str(), &changed.colour), (first.id.as_str(), "note", "so true", &None));
        assert_eq!((changed.made.as_str(), changed.changed), (first.made.as_str(), card::iso(NOW + 1)));

        remove(&place.library, &place.data, place.id, &second.id, NOW + 10).unwrap();
        assert_eq!(texts(&place.get().unwrap()), ["the first"]);
        assert_eq!(json_of(&place.file())["notes"].as_array().unwrap().len(), 2, "it stays in the file, gone");
        // (removed twice: nothing more is written)
        let bytes = fs::read(place.file()).unwrap();
        remove(&place.library, &place.data, place.id, &second.id, NOW + 20).unwrap();
        assert_eq!(fs::read(place.file()).unwrap(), bytes);
        let back = restore(&place.library, &place.data, place.id, &second.id, NOW + 30).unwrap();
        assert_eq!((back.text.as_str(), back.gone, back.changed), ("the second", false, card::iso(NOW + 30)));
        assert_eq!(place.get().unwrap().len(), 2);

        // words typed on a note another computer removed meanwhile are not lost
        remove(&place.library, &place.data, place.id, &second.id, NOW + 40).unwrap();
        let kept = place.put(&NoteDraft { id: Some(second.id.clone()), words: "wait".into(), ..highlight("the second", 0.6) }, NOW + 50).unwrap();
        assert!(!kept.gone);
        assert_eq!(place.get().unwrap().len(), 2);
    }

    #[test]
    fn what_cannot_be_a_note_is_refused_and_nothing_written() {
        let place = one_book("refused");
        let code = |draft: NoteDraft| place.put(&draft, NOW).unwrap_err().code;
        assert_eq!(code(highlight(&"é".repeat(TEXT_MOST + 1), 0.1)), "noteTooLong");
        assert_eq!(code(NoteDraft { words: "w".repeat(WORDS_MOST + 1), ..highlight("a", 0.1) }), "noteTooLong");
        assert_eq!(code(highlight("a", f64::NAN)), "internal");
        assert_eq!(code(NoteDraft { id: Some("0123456789abcdef".into()), ..highlight("a", 0.1) }), "noteNotFound");
        assert_eq!(remove(&place.library, &place.data, place.id, "0123456789abcdef", NOW).unwrap_err().code, "noteNotFound");
        assert_eq!(get(&place.library, &place.data, 999).unwrap_err().code, "bookNotInLibrary");
        assert!(!place.file().exists());
        // two thousand characters are not two thousand bytes
        assert_eq!(place.put(&highlight(&"é".repeat(TEXT_MOST), 7.0), NOW).unwrap().fraction, 1.0);
    }

    #[test]
    fn what_this_version_does_not_know_is_written_back_whole() {
        let place = one_book("unknown");
        let theirs = json!({
            "version": 1,
            "palette": { "mine": "#123456" },
            "notes": [
                { "id": "00000000000000aa", "kind": "drawing", "strokes": [[1, 2], [3, 4]], "fraction": 0.1, "changed": "2026-12-01T00:00:00Z" },
                { "id": "00000000000000bb", "kind": "highlight", "text": "known", "fraction": 0.5, "changed": "2026-12-01T00:00:00Z", "tags": ["later"], "colour": "teal" },
                { "id": "00000000000000cc", "kind": "highlight", "text": ["not", "a", "text"] },
                "not even an object",
            ],
        });
        fs::write(place.file(), theirs.to_string()).unwrap();
        assert_eq!(texts(&place.get().unwrap()), ["known"]);
        assert_eq!(count(place.file().parent().unwrap()), 1, "the book's page counts what the reader shows");

        place.put(&highlight("mine", 0.9), NOW).unwrap();
        place.put(&NoteDraft { id: Some("00000000000000bb".into()), words: "changed".into(), ..highlight("known", 0.5) }, NOW).unwrap();
        let now = json_of(&place.file());
        assert_eq!(now["palette"], theirs["palette"]);
        for at in [0, 2, 3] {
            assert_eq!(now["notes"][at], theirs["notes"][at]);
        }
        assert_eq!((&now["notes"][1]["tags"], &now["notes"][1]["words"]), (&json!(["later"]), &json!("changed")));
        assert_eq!(remove(&place.library, &place.data, place.id, "00000000000000aa", NOW).unwrap_err().code, "noteNotFound", "a note not shown is not removed");
    }

    #[test]
    fn a_file_that_does_not_read_or_is_of_a_later_version_is_never_written_over() {
        let place = one_book("unread");
        for (bytes, code) in [("{ \"notes\": [", "badNotes"), ("[]", "badNotes"), ("", "badNotes"), ("{ \"notes\": 3 }", "badNotes"), ("{ \"version\": 2, \"notes\": [] }", "newerLibrary")] {
            fs::write(place.file(), bytes).unwrap();
            assert_eq!(place.put(&highlight("a", 0.1), NOW).unwrap_err().code, code, "{bytes}");
            assert_eq!(fs::read_to_string(place.file()).unwrap(), bytes);
            assert_eq!(count(place.file().parent().unwrap()), 0);
        }
        // what a later version wrote is shown as far as it is understood
        fs::write(place.file(), r#"{ "version": 2, "notes": [{ "id": "a", "kind": "note", "words": "later" }] }"#).unwrap();
        assert_eq!(place.get().unwrap()[0].words, "later");
    }

    #[test]
    fn a_file_changed_meanwhile_is_read_again_and_not_written_over() {
        let place = one_book("meanwhile");
        place.put(&highlight("mine", 0.5), NOW).unwrap();
        let dir = place.file().parent().unwrap().to_path_buf();
        // another computer's note comes between the reading and the writing, the first time
        let theirs = json!({ "id": "00000000000000ff", "kind": "highlight", "text": "theirs", "fraction": 0.1, "changed": "2026-12-01T00:00:00Z" });
        let turns = std::cell::Cell::new(0);
        rewrite(&dir, true, |notes| {
            turns.set(turns.get() + 1);
            if turns.get() == 1 {
                let mut there = read(&dir)?;
                there.list.push(theirs.clone());
                fs::write(place.file(), there.bytes()?)?;
            }
            let id = notes.shown(None).last().unwrap().id.clone();
            set_gone(notes.find(&id).unwrap(), true, NOW + 1);
            Ok(())
        })
        .unwrap();
        assert_eq!(turns.get(), 2);
        assert_eq!(texts(&place.get().unwrap()), ["theirs"]);

        // one that never stops changing is said, and left as the other program wrote it
        let wrote = std::cell::Cell::new(0);
        let failed = rewrite(&dir, true, |notes| {
            wrote.set(wrote.get() + 1);
            fs::write(place.file(), format!("{{ \"notes\": [], \"turn\": {} }}", wrote.get()))?;
            notes.list.push(theirs.clone());
            Ok(())
        });
        assert_eq!((failed.unwrap_err().code, wrote.get()), ("notesChanged", TRIES as i32));
        assert_eq!(json_of(&place.file())["turn"], 3);
    }

    #[test]
    fn two_versions_of_a_file_are_put_together_the_same_way_on_each_side() {
        let note = |id: &str, words: &str, changed: &str, gone: bool| json!({ "id": id, "kind": "note", "words": words, "made": "2026-12-01T00:00:00Z", "changed": changed, "gone": gone });
        let file = |notes: Vec<Value>, key: &str| Notes::parse(json!({ "version": 1, "notes": notes, key: true }).to_string().as_bytes(), Path::new("test")).unwrap();
        let mine = file(
            vec![
                note("a", "changed here", "2026-12-03T00:00:00Z", false),
                note("b", "old", "2026-12-01T00:00:00Z", false),
                note("c", "removed there", "2026-12-01T00:00:00Z", false),
                note("d", "mine alone", "2026-12-01T00:00:00Z", false),
                note("f", "both at once, kept", "2026-12-05T00:00:00Z", false),
            ],
            "here",
        );
        let theirs = file(
            vec![
                note("a", "old", "2026-12-02T00:00:00Z", false),
                // (later, though its letters come first: another offset)
                note("b", "changed there", "2026-12-01T01:30:00+01:00", false),
                note("c", "removed there", "2026-12-02T00:00:00Z", true),
                note("e", "theirs alone", "2026-12-01T00:00:00Z", false),
                note("f", "both at once, removed", "2026-12-05T00:00:00Z", true),
                json!("no note"),
            ],
            "there",
        );
        let together = merged(&mine, &theirs);
        assert_eq!(together.bytes().unwrap(), merged(&theirs, &mine).bytes().unwrap(), "whichever side does it");
        assert_eq!(merged(&together, &mine), together, "and again changes nothing");
        let said: Vec<(&str, &str, bool)> = together.list.iter().filter_map(|n| Some((id_of(n)?, n["words"].as_str()?, is_gone(n)))).collect();
        assert_eq!(
            said,
            [("a", "changed here", false), ("b", "changed there", false), ("c", "removed there", true), ("d", "mine alone", false), ("e", "theirs alone", false), ("f", "both at once, removed", true)]
        );
        assert_eq!(together.list.last(), Some(&json!("no note")));
        assert!(together.rest.contains_key("here") && together.rest.contains_key("there"));
    }

    #[test]
    fn the_window_is_told_of_what_it_did_not_write_itself() {
        let place = one_book("told");
        let dir = place.file().parent().unwrap().to_path_buf();
        place.get().unwrap();
        assert!(told_already(&dir), "a book with no notes, known to have none");
        place.put(&highlight("mine", 0.5), NOW).unwrap();
        assert!(told_already(&dir));
        // another program's note, then the window's own on top of it: still to be told
        let mut there = read(&dir).unwrap();
        there.list.push(json!({ "id": "x", "kind": "note", "words": "theirs" }));
        fs::write(place.file(), there.bytes().unwrap()).unwrap();
        assert!(!told_already(&dir));
        place.put(&highlight("mine again", 0.6), NOW).unwrap();
        assert!(!told_already(&dir));
        assert_eq!(place.get().unwrap().len(), 3);
        assert!(told_already(&dir));
    }

    // ------------------------------------------------ Any order of gestures

    /// The same numbers for the same seed.
    struct Dice(u64);

    impl Dice {
        fn below(&mut self, most: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 11) as usize % most
        }
    }

    /// A book that a merge sent away: which, what was brought of it, whether it is away now, and
    /// the notes the book kept showed before.
    struct Away {
        book: usize,
        brought: Brought,
        away: bool,
        shown_before: Vec<Value>,
    }

    struct Merge {
        keep: usize,
        others: Vec<Away>,
        /// Nothing was written since.
        fresh: bool,
    }

    fn shown_of(notes: &Notes) -> Vec<Value> {
        let mut shown: Vec<Value> = notes.list.iter().filter(|note| !is_gone(note)).cloned().collect();
        shown.sort_by_key(|note| note["id"].to_string());
        shown
    }

    /// Whether one of these has the passage and every word of this note.
    fn read_in(notes: &[Value], note: &Value) -> bool {
        let said = |note: &Value, key: &str| note[key].as_str().unwrap_or_default().to_string();
        notes.iter().any(|own| said(own, "text") == said(note, "text") && said(own, "words").contains(&said(note, "words")))
    }

    fn a_life(seed: u64) {
        let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut books = vec![Notes::default(); 3];
        let mut there = [true; 3];
        let mut merges: Vec<Merge> = Vec::new();
        let mut story = Vec::new();
        for step in 0..40i64 {
            // (two gestures in the same second now and then)
            let now = NOW + step / 2 * 10;
            let book = dice.below(3);
            match dice.below(10) {
                0..=4 if there[book] => {
                    let count = books[book].list.len();
                    let what = dice.below(6);
                    if count == 0 || what == 0 {
                        let id = format!("{seed:x}-{step}");
                        books[book]
                            .list
                            .push(json!({ "id": id, "kind": "note", "text": format!("passage {step}"), "words": format!("w{step};"), "colour": "yellow", "changed": card::iso(now), "gone": false }));
                    } else {
                        let at = dice.below(count);
                        let note = &mut books[book].list[at];
                        let gone = is_gone(note);
                        match what {
                            1 => set_gone(note, !gone, now),
                            _ if gone => continue,
                            2 => note["colour"] = "green".into(),
                            3 => note["words"] = format!("{}w{step};", note["words"].as_str().unwrap()).into(),
                            _ => note["words"] = format!("w{step};").into(),
                        }
                        if what != 1 {
                            set_gone(note, false, now);
                        }
                    }
                    merges.iter_mut().for_each(|merge| merge.fresh = false);
                    story.push(format!("write in {book}"));
                }
                5 | 6 if there[book] => {
                    let others: Vec<usize> = [(book + 1) % 3, (book + 2) % 3].into_iter().filter(|other| there[*other]).collect();
                    let others: Vec<usize> = if dice.below(2) == 0 { others } else { others.into_iter().rev().take(1).collect() };
                    if others.is_empty() {
                        continue;
                    }
                    // (what was taken back whole can no longer be done again)
                    merges.retain(|merge| merge.others.iter().any(|other| other.away));
                    let others = others.into_iter().map(|book| Away { book, brought: Brought::new(), away: false, shown_before: Vec::new() }).collect();
                    merges.push(Merge { keep: book, others, fresh: true });
                    story.push(format!("merge into {book}"));
                    forth(merges.last_mut().unwrap(), &mut books, &mut there, now, &story);
                }
                7 | 8 => {
                    // the last one with a book away, taken back; its steps may fail, or be stopped
                    let Some(merge) = merges.iter_mut().rev().find(|merge| merge.others.iter().any(|other| other.away)) else { continue };
                    story.push(format!("back from {}", merge.keep));
                    let mut whole = true;
                    for other in merge.others.iter_mut().rev().filter(|other| other.away) {
                        let before = shown_of(&books[merge.keep]);
                        (other.away, there[other.book]) = (false, true);
                        if dice.below(6) == 0 {
                            story.push("(its notes left)".into());
                            whole = false;
                            continue;
                        }
                        let theirs = books[other.book].clone();
                        other.brought = take_out(&mut books[merge.keep], &theirs, &other.brought, false, now);
                        let after = shown_of(&books[merge.keep]);
                        let both: Vec<Value> = after.iter().cloned().chain(shown_of(&theirs)).collect();
                        assert!(before.iter().all(|note| read_in(&both, note)), "seed {seed}, taken back: {story:?}");
                        if merge.fresh && whole {
                            assert_eq!(after, other.shown_before, "seed {seed}, as it was: {story:?}");
                        }
                        if dice.below(8) == 0 {
                            story.push("(stopped)".into());
                            whole = false;
                            break;
                        }
                    }
                    // (notes left in the book kept are there for the merges before it too)
                    if !whole {
                        merges.iter_mut().for_each(|merge| merge.fresh = false);
                    }
                }
                _ => {
                    // the last one with a book back, done again
                    let Some(merge) =
                        merges.last_mut().filter(|merge| there[merge.keep] && merge.others.iter().all(|other| other.away != there[other.book]) && merge.others.iter().any(|other| !other.away))
                    else {
                        continue;
                    };
                    story.push(format!("again into {}", merge.keep));
                    forth(merge, &mut books, &mut there, now, &story);
                }
            }
        }
    }

    /// The books of a merge that are there go, their notes brought: nothing shown is lost.
    fn forth(merge: &mut Merge, books: &mut [Notes], there: &mut [bool], now: i64, story: &[String]) {
        for other in merge.others.iter_mut().filter(|other| !other.away) {
            let theirs = books[other.book].clone();
            let mine = &mut books[merge.keep];
            other.shown_before = shown_of(mine);
            other.brought = put_together(mine, &theirs, &[], &other.brought, false, now);
            let after = shown_of(mine);
            assert!(shown_of(&theirs).iter().all(|note| read_in(&after, note)), "a text of {} is lost: {story:?}", other.book);
            assert!(other.shown_before.iter().all(|note| after.contains(note)), "a note of the book kept changed: {story:?}");
            assert!(all_shown(mine, &theirs), "the last look refuses: {story:?}");
            (other.away, there[other.book]) = (true, false);
        }
    }

    #[test]
    fn what_a_note_says_beside_its_words_is_not_lost_without_a_reason() {
        let note = |kind: &str, more: Value, changed: i64| {
            let mut note = json!({ "id": "0123456789abcdef", "kind": kind, "text": "a passage", "words": "", "changed": card::iso(changed), "gone": false });
            note.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            Notes { list: vec![note], ..Default::default() }
        };
        let together = |mine: &Notes, theirs: &Notes| {
            let mut mine = mine.clone();
            put_together(&mut mine, theirs, &[], &Brought::new(), false, NOW + 100);
            assert!(all_shown(&mine, theirs));
            mine.list.len()
        };
        let (yellow, green) = (note("highlight", json!({ "colour": "yellow" }), NOW), note("highlight", json!({ "colour": "green" }), NOW + 10));
        assert_eq!(together(&green, &yellow), 1, "the colour given later is right");
        assert_eq!(together(&yellow, &green), 2, "and is not lost with the book that goes");
        // what this version does not know is never judged by its date
        for (kind, one, other) in [("drawing", json!({ "strokes": [1] }), json!({ "strokes": [2] })), ("highlight", json!({ "tags": "a" }), json!({ "tags": "b" }))] {
            let (one, other) = (note(kind, one, NOW), note(kind, other, NOW + 10));
            assert_eq!((together(&one, &other), together(&other, &one), together(&one, &one)), (2, 2, 1));
        }
        // two entries of one id in the file that comes, and one with none: all are brought
        let mut twice = note("note", json!({ "words": "one" }), NOW);
        twice.list.extend(note("note", json!({ "words": "two" }), NOW + 10).list);
        twice.list.push(json!({ "kind": "note", "text": "no id" }));
        assert_eq!(together(&Notes::default(), &twice), 3);
    }

    /// `ARMARIUS_LIVES` plays another number of them.
    #[test]
    fn no_order_of_merges_and_of_their_undoing_loses_a_text() {
        let lives = std::env::var("ARMARIUS_LIVES").ok().and_then(|n| n.parse().ok()).unwrap_or(4_000);
        (1..=lives).for_each(a_life);
    }
}
