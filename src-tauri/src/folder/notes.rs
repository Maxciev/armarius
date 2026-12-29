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
use super::{cut_point, index};
use crate::durable;
use crate::error::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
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
    /// of the book.
    fn shown(&self) -> Vec<Note> {
        let mut notes: Vec<Note> = self.list.iter().filter(|note| !is_gone(note)).filter_map(read_note).collect();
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

/// The book's notes, in its order, those removed left out.
pub fn get(library: &Path, data: &Path, id: i64) -> AppResult<Vec<Note>> {
    let location = index::by_id(data, id)?.ok_or_else(|| AppError::new("bookNotInLibrary", id))?;
    let path = library.join(&location.folder).join(NOTES_FILE);
    let bytes = on_disk(&path)?;
    let notes = bytes.as_deref().map_or(Ok(Notes::default()), |bytes| Notes::parse(bytes, &path))?;
    known().get_or_insert_default().insert(path, mark(bytes.as_deref()));
    Ok(notes.shown())
}

/// How many notes `get` would show of the book in `dir`; none when they cannot be read.
pub fn count(dir: &Path) -> usize {
    read(dir).map_or(0, |notes| notes.shown().len())
}

fn one(library: &Path, data: &Path, id: i64, change: impl Fn(&mut Notes) -> AppResult<Value>) -> AppResult<Note> {
    let (_, open) = Open::book(library, data, id)?;
    let note = rewrite(&open.dir, true, change)?;
    Note::deserialize(&note).map_err(|e| AppError::new("internal", e))
}

/// Puts a note in the book: a new one, or one it has, changed. One removed meanwhile (on another
/// computer) comes back with the change, which is the later of the two.
pub fn put(library: &Path, data: &Path, id: i64, draft: &NoteDraft, now: i64) -> AppResult<Note> {
    let fields = draft.fields()?;
    let new = uuid::Uuid::new_v4().simple().to_string()[16..].to_string();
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

/// The id of the `n`th note a merge makes of the note `id` when both books show it and the words of
/// the other are not in the kept one's (`bring`): always the same one, so that the merge taken back
/// and done again finds it.
fn twin(id: &str, n: u32) -> String {
    Sha256::digest(format!("{id}/{n}")).iter().take(8).map(|byte| format!("{byte:02x}")).collect()
}

/// The most twins of one note looked for.
const TWINS: u32 = 9;

/// The note of these from which a merge made the note `id`: itself, or the one it is a twin of.
fn source<'a>(notes: &'a Notes, id: &str) -> Option<&'a Value> {
    let itself = notes.list.iter().find(|note| id_of(note) == Some(id));
    itself.or_else(|| notes.list.iter().find(|note| id_of(note).is_some_and(|of| (1..=TWINS).any(|n| twin(of, n) == id))))
}

/// Whether what `note` holds of the reader's is in `kept`, another version of it: the same passage,
/// and all its words.
fn says(kept: &Value, note: &Value) -> bool {
    let text = |note: &Value, key: &str| note.get(key).and_then(Value::as_str).unwrap_or_default().trim().to_string();
    !is_gone(kept) && text(kept, "text") == text(note, "text") && text(kept, "words").contains(&text(note, "words"))
}

/// Whether `mine` shows this note, or a twin of it, with all that it says.
fn holds(mine: &Notes, note: &Value) -> bool {
    let Some(id) = id_of(note) else { return mine.list.contains(note) };
    let says = |id: &str| mine.list.iter().any(|own| id_of(own) == Some(id) && says(own, note));
    says(id) || (1..=TWINS).any(|n| says(&twin(id, n)))
}

/// Whether every note the book in `from` has, but those removed, is in the book in `dir` (None:
/// no book is known to have them): asked last, before the first goes.
pub(super) fn all_in(dir: Option<&Path>, from: &Path) -> AppResult<bool> {
    let theirs = read(from)?.known(&from.join(NOTES_FILE))?;
    let mine = dir.map_or(Ok(Notes::default()), read)?;
    Ok(theirs.list.iter().filter(|note| !is_gone(note)).all(|note| holds(&mine, note)))
}

/// Puts the notes of the book in `from` with those of the book in `dir`, whose lock the caller
/// holds. Nothing either book shows is lost, whatever was done to the two since an earlier merge
/// that was taken back:
/// - a note the book kept shows stays as it is. When the other's version of it has words that are
///   not in it, that version is added beside it, as a note of its own (`twin`);
/// - a note the other shows and the kept one has as removed comes back;
/// - a removal in the other takes nothing from the book kept.
///
/// A place is exact in the file it was taken in: where the book kept has another file of that
/// format (`another_file` names those), the place is let go, and the note is found by its text and
/// its part of the book. `again` is what an earlier merge had brought and "Undo" took back: a note
/// of it the other book has no more in any form comes back too. The notes brought, those of `again`
/// that are there still included.
pub(super) fn bring(dir: &Path, from: Option<&Path>, another_file: &[String], again: &Brought, now: i64) -> AppResult<Brought> {
    let theirs = match from {
        Some(from) => read(from)?.known(&from.join(NOTES_FILE))?,
        None => Notes::default(),
    };
    if theirs.list.is_empty() && again.is_empty() {
        return Ok(Brought::new());
    }
    let live =
        |notes: &Notes| -> BTreeMap<String, String> { notes.list.iter().filter(|note| !is_gone(note)).filter_map(|note| Some((id_of(note)?.to_string(), changed_of(note).to_string()))).collect() };
    rewrite(dir, false, |mine| {
        let had = live(mine);
        for (id, when) in again {
            if let Some(own) = mine.find(id).filter(|own| is_gone(own) && changed_of(own) == when && source(&theirs, id).is_none()) {
                set_gone(own, false, now);
            }
        }
        let mut coming = Notes { rest: theirs.rest.clone(), list: Vec::new() };
        for note in &theirs.list {
            let mut note = note.clone();
            let id = id_of(&note).map(str::to_string);
            let kept = id.as_ref().is_some_and(|id| had.contains_key(id));
            if holds(mine, &note) || (is_gone(&note) && kept) {
                continue;
            }
            // under its own id, or beside the one the book kept shows
            let id = match id {
                Some(id) if kept => (1..).map(|n| twin(&id, n)).find(|id| !had.contains_key(id)),
                id => id,
            };
            let removed = id.as_ref().and_then(|id| mine.find(id)).map(|own| changed_of(own).to_string());
            let format = note.get("format").and_then(Value::as_str).unwrap_or_default();
            let elsewhere = another_file.iter().any(|other| other.eq_ignore_ascii_case(format));
            let gone = is_gone(&note);
            if let Some(fields) = note.as_object_mut() {
                if elsewhere {
                    fields.insert("cfi".into(), Value::Null);
                }
                if let Some(id) = id {
                    fields.insert("id".into(), id.into());
                }
                // (it comes, later than the removal the taking back of an earlier merge left)
                if let Some(removed) = removed.filter(|_| !gone) {
                    fields.insert("changed".into(), after(&removed, now).into());
                }
            }
            coming.list.push(note);
        }
        if !coming.list.is_empty() {
            *mine = merged(mine, &coming);
        }
        Ok(live(mine).into_iter().filter(|(id, when)| !had.contains_key(id) || again.get(id) == Some(when)).collect())
    })
}

/// Takes out of the book in `dir`, whose lock the caller holds, the notes a merge brought (they
/// are `gone`, as a note removed is), but those changed since. Only those the other book, back in
/// `other`, shows again: one that did not come back (its bin was emptied), or came back without
/// them, leaves them here, their only place. Those taken out.
pub(super) fn take_back(dir: &Path, other: Option<&Path>, brought: &Brought, now: i64) -> AppResult<Brought> {
    if brought.is_empty() {
        return Ok(Brought::new());
    }
    let theirs = other.map_or(Ok(Notes::default()), read)?;
    let there = |id: &String| source(&theirs, id).is_some_and(|note| !is_gone(note));
    rewrite(dir, false, |notes| {
        let mut out = Brought::new();
        for (id, when) in brought.iter().filter(|(id, _)| there(id)) {
            if let Some(note) = notes.find(id).filter(|note| !is_gone(note) && changed_of(note) == when) {
                set_gone(note, true, now);
                out.insert(id.clone(), changed_of(note).to_string());
            }
        }
        Ok(out)
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::folder::card::Card;
    use std::fs;

    const NOW: i64 = 1_795_500_000;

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
            let id = notes.shown().last().unwrap().id.clone();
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
}
