//! The people of a library, and what each says of its books (EVERYWHERE.md, decisions 6 to 10).
//!
//! ```text
//! <library>/.armarius/people.json                  { version, people: [ { id, name, colour, changed, gone, marks } ] }
//! <library>/.armarius/people/<person>/marks.json   { version, marks: { <card's id>: Mark } }
//! ```
//!
//! The library's first person has no such file of marks: theirs are on the cards, as they always
//! were, so that an earlier Armarius reads them right. Each other person's are here, by book. Until
//! a second person is added neither file is there, and nothing is asked of either.
//!
//! From then on the library's own marker says that it has several people (`armarius.json`, without
//! which no library is opened), as does any other file that names one ([`were_any`]), and nothing is the first person's for want of saying whose it is: an
//! e-reader is of whom its record names (`device/shelf.rs`), a name is of who has it, and the rest is
//! nobody's. What cannot be known now, a file being away, is an error, and is not "nobody".
//!
//! Several computers may write these files, as they do a shelf: under a lock here, only if the file
//! is still as it was read, else read again and the change made on it. What is not known here is
//! kept, and a person removed stays, marked `gone`, with their marks: added again by the same name,
//! they find them.
//!
//! Who is at the window is this computer's to say (`settings.json`), and the index shows their marks
//! (`index::show`). Whoever writes a mark asks [`at_window`], which has the two agree first: what is
//! written is said by the one whose marks are on the screen.

use super::card::{self, Card, Reading};
use super::{find, index, lock, marks};
use crate::error::{AppError, AppResult};
use crate::settings;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

const DIR: &str = ".armarius";
const PEOPLE_FILE: &str = "people.json";
/// Where each other person's folder is.
pub const PEOPLE_DIR: &str = ".armarius/people";
const MARKS_FILE: &str = "marks.json";
const VERSION: u32 = 1;
const TRIES: usize = 3;
/// As long as the first name an e-reader has.
const NAME_LENGTH: usize = 40;
/// The library's first person, where a name is needed for them (`goals.json` has it too).
pub const FIRST: &str = "first";

/// A person, as the window shows them.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    /// "first" for the library's first.
    pub id: String,
    /// Empty for the first, until they are given one.
    pub name: String,
    pub colour: Option<String>,
}

/// A person, as the file holds them.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
struct Kept {
    id: String,
    name: String,
    colour: Option<String>,
    changed: String,
    gone: bool,
    /// The names they had before: a KOReader still signs in with the one it was given.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    formerly: Vec<String>,
    /// Whether they have a file of marks: one that is not there is then awaited, and is not nothing
    /// said. (Written after the file is; the person removed while it is away, it is awaited no more.)
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    marks: bool,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

impl File {
    /// This name is this person's from now on: it says nobody who had it before. (So whoever has it
    /// among the former names of the file had it last.)
    fn takes(&mut self, id: &str, name: &str) {
        for other in self.people.iter_mut().filter(|other| other.id != id) {
            other.formerly.retain(|former| !same_name(former, name));
        }
    }
}

impl Kept {
    /// Gives them this name; the one they had is still theirs for who says it.
    fn call(&mut self, name: &str) {
        let before = std::mem::replace(&mut self.name, name.into());
        self.formerly.retain(|former| !same_name(former, name) && !same_name(former, &before));
        if !before.is_empty() && !same_name(&before, name) {
            self.formerly.push(before);
        }
    }

    fn was_called(&self, name: &str) -> bool {
        same_name(&self.name, name) || self.formerly.iter().any(|former| same_name(former, name))
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
struct File {
    version: u32,
    people: Vec<Kept>,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

impl Default for File {
    fn default() -> Self {
        File { version: VERSION, people: Vec::new(), extra: Map::new() }
    }
}

/// Whose marks these are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Whose {
    /// The library's first person's: on the cards.
    First,
    /// Another's, in the file of this person.
    Other(String),
    /// Nobody's: of an e-reader of someone who is no longer among the people, or that nobody said the
    /// owner of. What it says is written nowhere, rather than among another's.
    Nobody,
}

impl Whose {
    /// The person of this identity; None is the first.
    pub fn of(person: Option<String>) -> Whose {
        person.map_or(Whose::First, Whose::Other)
    }
}

/// An identity made here: lower-case letters, digits and dashes. It names a folder.
pub fn is_id(id: &str) -> bool {
    (1..=48).contains(&id.len()) && id != FIRST && id.bytes().all(|b| b.is_ascii_digit() || b.is_ascii_lowercase() || b == b'-')
}

/// Whether this file, a path in the library, is one that says who there is or what they said of the
/// books, or a copy of one.
pub(super) fn is_of_people(path: &str) -> bool {
    path.starts_with(PEOPLE_DIR)
}

fn path(library: &Path) -> PathBuf {
    library.join(DIR).join(PEOPLE_FILE)
}

fn unreadable(path: &Path, why: impl std::fmt::Display) -> AppError {
    AppError::new("peopleUnreadable", format!("{}: {why}", path.display()))
}

/// The bytes of one of these files; None when it is not there. One that cannot be opened is an
/// error: it is not "nobody".
fn bytes_of(path: &Path) -> AppResult<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => Ok(None),
        Err(e) => Err(unreadable(path, e)),
    }
}

/// The field of the library's marker that says it has, or had, several people.
const SEVERAL: &str = "people";

/// Whether the library itself says that it has, or had, several people.
fn is_said(library: &Path) -> AppResult<bool> {
    let marker = super::read_marker(library).ok_or_else(|| unreadable(&library.join(super::MARKER_FILE), "it cannot be read"))?;
    Ok(marker.extra.get(SEVERAL).is_some_and(|said| !matches!(said, Value::Null | Value::Bool(false))))
}

/// Has the library say so: once, and for good.
fn say_several(library: &Path) -> AppResult<()> {
    let _held = lock::hold([lock::people(library)]);
    let path = library.join(super::MARKER_FILE);
    for _ in 0..TRIES {
        if is_said(library)? {
            return Ok(());
        }
        let seen = fs::read(&path)?;
        let mut marker: super::Marker = serde_json::from_slice(&seen).map_err(|e| unreadable(&path, e))?;
        marker.extra.insert(SEVERAL.into(), true.into());
        if card::write_json_unless_changed(&path, &marker, Some(&seen))? {
            return Ok(());
        }
    }
    Err(AppError::new("peopleChanged", path.display()))
}

/// Whether the list names another person than the first, there or gone.
fn has_others(file: &File) -> bool {
    file.people.iter().any(|kept| is_id(&kept.id))
}

/// Every other person than the first that something else than the list names: who has a folder of
/// theirs (each has one from the day they are added), a shelf "To read", an e-reader. The list and the
/// marker may both be those of a computer that had not heard of them.
fn traces(library: &Path) -> AppResult<BTreeSet<String>> {
    let mut named = folders(library)?;
    named.extend(super::shelves::with_to_read(library));
    named.extend(crate::device::shelf::with_readers(library).filter(|person| is_id(person)));
    Ok(named)
}

/// The list of people. One that is not there when the library says it has several, when something else
/// names someone, or when it was read since Armarius was opened, is away: that is an error, and is not
/// "nobody but the first". Whatever asks who there is asks here.
fn read(library: &Path) -> AppResult<(File, Option<Vec<u8>>)> {
    let path = path(library);
    let Some(bytes) = bytes_of(&path)? else {
        if held(&path) || is_said(library)? || !traces(library)?.is_empty() {
            return Err(unreadable(&path, AWAY));
        }
        return Ok((File::default(), None));
    };
    let file: File = serde_json::from_slice(&bytes).map_err(|e| unreadable(&path, e))?;
    if has_others(&file) {
        hold(path);
    }
    Ok((file, Some(bytes)))
}

fn is_color(text: &str) -> bool {
    text.len() == 7 && text.starts_with('#') && text[1..].chars().all(|c| c.is_ascii_hexdigit())
}

/// The people there are, the first always, before the others.
fn shown(file: &File) -> Vec<Person> {
    let person = |kept: &Kept| Person { id: kept.id.clone(), name: kept.name.clone(), colour: kept.colour.clone().filter(|c| is_color(c)) };
    let first = file.people.iter().find(|kept| kept.id == FIRST).map_or_else(|| Person { id: FIRST.into(), name: String::new(), colour: None }, person);
    let mut out = vec![first];
    for kept in file.people.iter().filter(|kept| is_id(&kept.id) && !kept.gone) {
        if !out.iter().any(|known| known.id == kept.id) {
            out.push(person(kept));
        }
    }
    out
}

/// The people of the library: one, until a second is added.
pub fn list(library: &Path) -> AppResult<Vec<Person>> {
    read(library).map(|(file, _)| shown(&file))
}

/// Begins the list again when it is lost for good, which only the user can say: with whoever
/// something else here names (`traces`), under the name their e-readers have. Who has none there is
/// without a name until they are given one, and who had been removed is there again. What could not be
/// read is kept beside. A list that can be read keeps what it says, and is given whoever it does not
/// name; that is all that is done unless the user said that it is `lost`.
pub fn begin_again(library: &Path, lost: bool, now: i64) -> AppResult<Vec<Person>> {
    let held = lock::hold([lock::people(library)]);
    if !lost || read(library).is_ok() {
        drop(held);
        // (whoever it does not name is put back in it: their folder came after it was begun again)
        return rewrite(library, |file| {
            let new = left_out(library, file)?;
            put_back(library, file, new, now);
            Ok(())
        });
    }
    let path = path(library);
    let seen = bytes_of(&path)?;
    if let Some(damaged) = &seen {
        fs::write(path.with_file_name(format!("people-damaged-{now}.json")), damaged)?;
    }
    let mut file = File::default();
    let all = std::iter::once(FIRST.to_string()).chain(traces(library)?).collect();
    put_back(library, &mut file, all, now);
    if !card::write_json_unless_changed(&path, &file, seen.as_deref())? {
        return Err(AppError::new("peopleChanged", path.display()));
    }
    Ok(shown(&file))
}

/// Names these people in the list, as far as their e-readers say how they are called.
fn put_back(library: &Path, file: &mut File, people: Vec<String>, now: i64) {
    let mut names = crate::device::shelf::names_with_readers(library);
    for id in people {
        let name = names.remove(&id).and_then(|name| clean(&name).ok()).filter(|name| free(file, name, None).is_ok()).unwrap_or_default();
        // (each has a file from the day they are added: one that is not there is awaited, and is not
        // nothing said)
        let marks = id != FIRST;
        file.people.push(Kept { id, name, marks, changed: card::iso(now), ..Default::default() });
    }
}

/// Those something else than the list names, and the list does not, not even as someone removed.
fn left_out(library: &Path, file: &File) -> AppResult<Vec<String>> {
    Ok(traces(library)?.into_iter().filter(|id| file.people.iter().all(|kept| kept.id != *id)).collect())
}

/// How many people have something in the library's folder and are not in its list.
pub fn how_many_left_out(library: &Path) -> AppResult<usize> {
    Ok(left_out(library, &read(library)?.0)?.len())
}

/// Changes the file, as a shelf's is changed (`shelves::rewrite`).
fn rewrite(library: &Path, change: impl Fn(&mut File) -> AppResult<()>) -> AppResult<Vec<Person>> {
    let _held = lock::hold([lock::people(library)]);
    let path = path(library);
    for _ in 0..TRIES {
        let (mut file, seen) = read(library)?;
        if file.version > VERSION {
            return Err(AppError::new("newerLibrary", path.display()));
        }
        let before = file.clone();
        change(&mut file)?;
        if file == before {
            return Ok(shown(&file));
        }
        fs::create_dir_all(library.join(DIR))?;
        if card::write_json_unless_changed(&path, &file, seen.as_deref())? {
            if has_others(&file) {
                // (after the list: a library that says it has several people waits for one. When it
                // cannot be said now, `follow` does)
                let _ = say_several(library);
            }
            return Ok(shown(&file));
        }
    }
    Err(AppError::new("peopleChanged", path.display()))
}

/// A first name as it is kept: its spaces tidied, forty characters at most.
pub(crate) fn clean(name: &str) -> AppResult<String> {
    let name: String = name.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(NAME_LENGTH).collect();
    if find::fold(&name).trim().is_empty() { Err(AppError::new("personName", "")) } else { Ok(name) }
}

/// Whether two names are one person's: neither the capitals nor the accents count, which an
/// e-reader's keyboard may not have.
fn same_name(a: &str, b: &str) -> bool {
    let a = find::fold(a);
    !a.trim().is_empty() && a.trim() == find::fold(b).trim()
}

/// Refuses a name another person has: an e-reader and KOReader say a person by it.
fn free(file: &File, name: &str, but: Option<&str>) -> AppResult<()> {
    match shown(file).iter().find(|person| Some(person.id.as_str()) != but && same_name(&person.name, name)) {
        Some(taken) => Err(AppError::new("personTaken", &taken.name)),
        None => Ok(()),
    }
}

/// Adds a person. One removed who had this name comes back, with their marks. Each has a file of
/// marks from that day on, empty as it is: it says that there is someone when the list is away.
pub fn add(library: &Path, name: &str, now: i64) -> AppResult<Vec<Person>> {
    let name = clean(name)?;
    let id = uuid::Uuid::new_v4().simple().to_string()[..16].to_string();
    let added = std::cell::RefCell::new(String::new());
    let people = rewrite(library, |file| {
        free(file, &name, None)?;
        let was = file.people.iter_mut().filter(|kept| kept.gone && is_id(&kept.id) && same_name(&kept.name, &name)).max_by(|a, b| a.changed.cmp(&b.changed));
        let id = match was {
            Some(was) => {
                (was.gone, was.name, was.changed) = (false, name.clone(), card::iso(now));
                was.marks |= has_file(library, &was.id);
                was.id.clone()
            }
            None => {
                file.people.push(Kept { id: id.clone(), name: name.clone(), changed: card::iso(now), ..Default::default() });
                id.clone()
            }
        };
        file.takes(&id, &name);
        added.replace(id);
        Ok(())
    })?;
    // (after the list: a folder of nobody's would make a library of one person wait for a list. One
    // that cannot be made now is with the first mark)
    let _ = begin(library, &added.into_inner());
    Ok(people)
}

/// Gives this person their file, when they have none.
fn begin(library: &Path, person: &str) -> AppResult<()> {
    let path = marks_path(library, person)?;
    let _held = lock::hold([lock::marks(&path)]);
    if parsed(library, person)?.1.is_none() {
        fs::create_dir_all(path.parent().expect("a person's folder"))?;
        card::write_json_unless_changed(&path, &Marks::default(), None)?;
    }
    has_marks(library, person)
}

/// What can be changed of a person; what is absent stays as it is.
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Change {
    pub name: Option<String>,
    /// Some(None), a null: none.
    #[serde(deserialize_with = "given")]
    pub colour: Option<Option<String>>,
}

fn given<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Option<String>>, D::Error> {
    Option::deserialize(from).map(Some)
}

pub fn change(library: &Path, id: &str, change: &Change, now: i64) -> AppResult<Vec<Person>> {
    let name = change.name.as_deref().map(clean).transpose()?;
    rewrite(library, |file| {
        if let Some(name) = &name {
            free(file, name, Some(id))?;
        }
        if id == FIRST && !file.people.iter().any(|kept| kept.id == FIRST) {
            file.people.insert(0, Kept { id: FIRST.into(), ..Default::default() });
        }
        let kept = file.people.iter_mut().find(|kept| kept.id == id && !kept.gone).ok_or_else(|| AppError::new("personMissing", id))?;
        let before = kept.clone();
        if let Some(name) = &name {
            kept.call(name);
        }
        if let Some(colour) = &change.colour {
            kept.colour = colour.as_ref().filter(|c| is_color(c)).map(|c| c.to_lowercase());
        }
        if *kept != before {
            kept.changed = card::iso(now);
        }
        if let Some(name) = &name {
            file.takes(id, name);
        }
        Ok(())
    })
}

/// Removes a person: they leave the lists, and their marks stay in their folder. (A file of marks
/// that is not there by then is awaited no more: one lost for good would hold the library for ever.)
/// The library's first cannot be: their marks are the cards'.
pub fn remove(library: &Path, id: &str, now: i64) -> AppResult<Vec<Person>> {
    rewrite(library, |file| {
        let kept = file.people.iter_mut().find(|kept| kept.id == id && is_id(id) && !kept.gone).ok_or_else(|| AppError::new("personMissing", id))?;
        (kept.gone, kept.changed, kept.marks) = (true, card::iso(now), has_file(library, id));
        if !kept.marks {
            forget(&marks_path(library, id)?);
        }
        Ok(())
    })
}

/// Says in the list that this person has a file of marks.
fn has_marks(library: &Path, id: &str) -> AppResult<()> {
    rewrite(library, |file| {
        if let Some(kept) = file.people.iter_mut().find(|kept| kept.id == id) {
            kept.marks = true;
        }
        Ok(())
    })
    .map(drop)
}

// ---------------------------------------------------------------- Who is it

/// Whether two first names are one person's (`same_name`), for who keeps names elsewhere.
pub fn is_name_of(one: &str, other: &str) -> bool {
    same_name(one, other)
}

/// Whether this person is one of the library's others, there now.
fn is_there(file: &File, id: &str) -> bool {
    is_id(id) && file.people.iter().any(|kept| kept.id == id && !kept.gone)
}

/// Whose marks are to be shown on this computer: the person chosen here, if this library has them;
/// else its first. None is the first. What cannot be read is an error, and no answer.
pub fn chosen(library: &Path, data: &Path) -> AppResult<Option<String>> {
    let said = settings::person(data);
    if let Ok(None) = said {
        // (whoever there is, the first is who is here when nobody else was chosen)
        return Ok(None);
    }
    let file = read(library)?.0;
    let person = match said {
        Ok(Some(person)) => person,
        Ok(None) => return Ok(None),
        // (alone, whoever this computer's settings name is not asked: they may be damaged)
        Err(_) if !file.people.iter().any(|kept| is_there(&file, &kept.id)) => return Ok(None),
        Err(error) => return Err(error),
    };
    if is_there(&file, &person) {
        return Ok(Some(person));
    }
    // (who left was marked so. Of whom the list says nothing, one whom something else here names is of
    // another version of it; one whom nothing does is of another library)
    if !file.people.iter().any(|kept| kept.id == person) && traces(library)?.contains(&person) {
        return Err(unreadable(&path(library), "it does not name who was chosen on this computer"));
    }
    Ok(None)
}

/// Who is at the window, and so who says the next mark: None for the library's first. An error when
/// the marks shown are someone else's (a person removed on another computer, their list not there
/// for a moment, settings begun again): what is said by who looks at one person's marks is not
/// written as another's. It is so until `follow` shows those of who was chosen.
pub fn at_window(library: &Path, data: &Path) -> AppResult<Option<String>> {
    let person = chosen(library, data)?;
    let (shown, unread) = index::shown_how(data)?;
    if shown != person {
        // (why they are not shown, when it is that they cannot be read)
        person.as_deref().map(|person| marks_of(library, person)).transpose()?;
        return Err(AppError::new("personChanged", person.or(shown).unwrap_or_default()));
    }
    if unread {
        index::show(library, data, person.as_deref())?;
    }
    Ok(person)
}

/// Brings what the index shows in line with who was chosen on this computer, and with what another
/// computer wrote of them. Nothing is read when it is the library's first, and was. The books
/// (their numbers) that are not shown as they were.
pub fn follow(library: &Path, data: &Path) -> AppResult<Vec<i64>> {
    // (a marker of another computer's, or written before the list was, may not say it)
    if were_any(library).unwrap_or(false) {
        let _ = say_several(library);
    }
    let person = chosen(library, data)?;
    if person.is_none() && index::shown(data)?.is_none() {
        return Ok(Vec::new());
    }
    index::show(library, data, person.as_deref())
}

/// The person of this first name, or who had it before they were given another; nobody when it is no
/// one's, or someone's who was removed. In a library of one person, every name is theirs, as it always
/// was.
pub fn named(library: &Path, name: &str) -> AppResult<Whose> {
    let (file, there) = read(library)?;
    Ok(if several(library, &file, there.as_deref())? { of_name(&file, name) } else { Whose::First })
}

fn of_name(file: &File, name: &str) -> Whose {
    let of = |id: &str| if id == FIRST { Whose::First } else { Whose::Other(id.into()) };
    if let Some(person) = shown(file).into_iter().find(|person| same_name(&person.name, name)) {
        return of(&person.id);
    }
    let had = |kept: &&Kept| !kept.gone && (kept.id == FIRST || is_id(&kept.id)) && kept.was_called(name);
    file.people.iter().find(had).map_or(Whose::Nobody, |kept| of(&kept.id))
}

/// Whose an e-reader is whose record names this person: nobody's once they were removed. None when
/// the list does not know them, or none is named: nothing says whose it is.
pub fn of_reader(library: &Path, person: Option<&str>) -> AppResult<Option<Whose>> {
    let Some(id) = person else { return Ok(None) };
    if id == FIRST {
        return Ok(Some(Whose::First));
    }
    let known = read(library)?.0.people.into_iter().find(|kept| kept.id == id && is_id(id));
    Ok(known.map(|kept| if kept.gone { Whose::Nobody } else { Whose::Other(kept.id) }))
}

/// Whether this library has, or ever had, another person than its first: until then, nothing asks
/// whose anything is. The list, the marker or any file that names someone is enough to say it.
pub fn were_any(library: &Path) -> AppResult<bool> {
    let (file, there) = read(library)?;
    several(library, &file, there.as_deref())
}

/// The same, of a list just read (`there`: its bytes). Without one, `read` has looked at the marker and
/// at the files already, and nothing said it: they are not looked at twice, at each opening of a
/// library of one person.
fn several(library: &Path, file: &File, there: Option<&[u8]>) -> AppResult<bool> {
    Ok(there.is_some() && (has_others(file) || is_said(library)? || !traces(library)?.is_empty()))
}

/// Puts what each person but the first said of the book `gone` with what they said of `kept`, the
/// two being made one: the days of both, and of the rest the further reading and the stars given, those
/// of the book kept first. (`merge.rs` holds the two books, and asked `can_join`.)
pub(super) fn join(library: &Path, id: i64, kept: &Card, gone: &str, now: i64, noted: &mut Vec<super::undo::Way>) -> AppResult<()> {
    use super::undo::Way;
    for person in with_marks(library)? {
        let theirs = marks_of(library, &person)?;
        if !theirs.marks.contains_key(gone) {
            continue;
        }
        let other = theirs.card(gone);
        let mut open = OpenMark::open(library, &person, &kept.id)?;
        let before = std::cell::RefCell::new(open.card.clone());
        let wrote = open.write(now, &|card| {
            before.replace(card.clone());
            joined(card, &other, now);
        })?;
        if wrote {
            noted.push(Way::rated(id, &before.into_inner(), &open.card, String::new()).said_by(&person, &kept.title).leaving(&open.card));
        }
    }
    Ok(())
}

fn joined(card: &mut Card, other: &Card, now: i64) {
    let rank = |card: &Card| match marks::state(card) {
        Some("read") => 2,
        Some(_) => 1,
        None => 0,
    };
    let take = |card: &mut Card, field: &str| match other.changed.get(field) {
        Some(when) => drop(card.changed.insert(field.into(), when.clone())),
        None => drop(card.changed.remove(field)),
    };
    if rank(other) > rank(card) {
        (card.reading, card.aside) = (other.reading.clone(), other.aside.clone());
        take(card, "reading");
        take(card, "aside");
    }
    marks::add_days(card, other.finished.iter().cloned(), now);
    if card.rating.is_none() && other.rating.is_some() {
        card.rating = other.rating;
        take(card, "rating");
    }
}

/// Whether every person's marks can be read: asked before anything of two books is made one, so that
/// none of them is lost with the book that goes.
pub(super) fn can_join(library: &Path) -> AppResult<()> {
    with_marks(library)?.iter().try_for_each(|person| {
        if marks_of(library, person)?.version > VERSION {
            return Err(AppError::new("newerLibrary", marks_path(library, person)?.display()));
        }
        Ok(())
    })
}

/// The name of a person there now, None for the library's first; an error when there is none such.
pub fn name_of(library: &Path, person: Option<&str>) -> AppResult<String> {
    let id = person.unwrap_or(FIRST);
    list(library)?.into_iter().find(|known| known.id == id).map(|known| known.name).ok_or_else(|| AppError::new("personMissing", id))
}

// ---------------------------------------------------------------- What a person says of a book

/// What one person says of one book, as their file holds it.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Mark {
    /// "reading", "read" or "aside"; None when nothing is said of it.
    status: Option<String>,
    percent: Option<u8>,
    /// When it was last read.
    date: Option<String>,
    /// Who said so: an e-reader's name.
    #[serde(skip_serializing_if = "Option::is_none")]
    source: Option<String>,
    /// When it was set aside.
    #[serde(skip_serializing_if = "Option::is_none")]
    aside: Option<String>,
    finished: Vec<String>,
    rating: Option<f64>,
    /// When any of it was last written.
    changed: String,
    /// When each part of it was, as a card's `changed` says it.
    #[serde(skip_serializing_if = "Option::is_none")]
    changes: Option<BTreeMap<String, String>>,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

/// The fields of a card that are a person's.
const SAID: [&str; 4] = ["reading", "aside", "finished", "rating"];

impl Mark {
    /// What this card says for the person it is of.
    pub(super) fn of(card: &Card) -> Mark {
        Mark { changed: String::new(), ..Mark::default().saying(card, 0) }
    }

    /// The mark as a card with nothing else on it: what changes a card's marks (`marks.rs`) changes
    /// a person's so, and the two follow the same rules.
    pub(super) fn as_card(&self, book: &str) -> Card {
        let aside = self.aside.clone().or_else(|| (self.status.as_deref() == Some("aside")).then(|| self.changed.clone()));
        // (one set aside keeps how far it was read)
        let begun = self.percent.is_some() || self.date.is_some() || self.source.is_some();
        let status = match self.status.as_deref() {
            Some("aside") => begun.then_some("reading"),
            status => status,
        };
        let when = |field: &str| (field.to_string(), self.changed.clone());
        Card {
            id: book.into(),
            reading: status.map(|status| Reading { status: status.into(), percent: self.percent, date: self.date.clone(), source: self.source.clone() }),
            aside,
            finished: self.finished.clone(),
            rating: self.rating,
            changed: self.changes.clone().unwrap_or_else(|| if self.changed.is_empty() { BTreeMap::new() } else { SAID.map(when).into() }),
            ..Default::default()
        }
    }

    /// This mark, saying what the card says; what is not known here is kept.
    fn saying(&self, card: &Card, now: i64) -> Mark {
        let reading = card.reading.as_ref();
        Mark {
            status: if marks::state(card) == Some("aside") { Some("aside".into()) } else { reading.map(|r| r.status.clone()) },
            percent: reading.and_then(|r| r.percent),
            date: reading.and_then(|r| r.date.clone()),
            source: reading.and_then(|r| r.source.clone()),
            aside: card.aside.clone(),
            finished: card.finished.clone(),
            rating: card.rating,
            changed: card::iso(now),
            changes: Some(card.changed.iter().filter(|(field, _)| SAID.contains(&field.as_str())).map(|(field, when)| (field.clone(), when.clone())).collect()),
            extra: self.extra.clone(),
        }
    }
}

/// What one person says of every book.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Marks {
    version: u32,
    /// By the card's id.
    marks: BTreeMap<String, Mark>,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

impl Default for Marks {
    fn default() -> Self {
        Marks { version: VERSION, marks: BTreeMap::new(), extra: Map::new() }
    }
}

impl Marks {
    /// What they say of this book, as a card with nothing else on it.
    pub fn card(&self, book: &str) -> Card {
        self.marks.get(book).map_or_else(|| Card { id: book.into(), ..Default::default() }, |mark| mark.as_card(book))
    }

    /// A few letters that change when what is said of this book does; none when nothing ever was.
    pub fn print(&self, book: &str) -> String {
        self.marks.get(book).map(|_| super::undo::seen(&self.card(book))).unwrap_or_default()
    }
}

fn marks_path(library: &Path, person: &str) -> AppResult<PathBuf> {
    if !is_id(person) {
        return Err(AppError::new("personMissing", person));
    }
    Ok(library.join(PEOPLE_DIR).join(person).join(MARKS_FILE))
}

/// The files read, as they were last: a book put in the index asks for its own mark, and a hundred
/// of them written one after the other would read the whole file a hundred times.
type Read = HashMap<PathBuf, ((SystemTime, u64), Arc<Marks>)>;
static READ: Mutex<Option<Read>> = Mutex::new(None);

fn stat(path: &Path) -> Option<(SystemTime, u64)> {
    let about = fs::metadata(path).ok()?;
    Some((about.modified().ok()?, about.len()))
}

fn remember(path: &Path, stat: Option<(SystemTime, u64)>, marks: &Arc<Marks>) {
    let mut read = READ.lock().unwrap_or_else(PoisonError::into_inner);
    let read = read.get_or_insert_default();
    match stat {
        Some(stat) => drop(read.insert(path.to_path_buf(), (stat, marks.clone()))),
        None => drop(read.remove(path)),
    }
}

/// The files where marks, or people, were read or written since Armarius was opened.
static HELD: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

fn held(path: &Path) -> bool {
    HELD.lock().unwrap_or_else(PoisonError::into_inner).contains(path)
}

fn hold(path: PathBuf) {
    HELD.lock().unwrap_or_else(PoisonError::into_inner).insert(path);
}

/// Forgets what this file held.
fn forget(path: &Path) {
    HELD.lock().unwrap_or_else(PoisonError::into_inner).remove(path);
    if let Some(read) = READ.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
        read.remove(path);
    }
}

const AWAY: &str = "it is not there any more";

/// Whether this person has a file of marks, there now. (One that cannot be looked at is there.)
fn has_file(library: &Path, person: &str) -> bool {
    marks_path(library, person).is_ok_and(|path| path.try_exists().unwrap_or(true))
}

/// The file; empty when they never had one. One that held marks and is not there is an error, as one
/// that cannot be read is: a tool that brings it from another computer may take it away first, and
/// nobody took back all they ever said. The list of people says who has one (`Kept::marks`),
/// to an Armarius just opened too; what was seen here is asked first, for the list may not have
/// been written.
fn parsed(library: &Path, person: &str) -> AppResult<(Marks, Option<Vec<u8>>)> {
    let path = marks_path(library, person)?;
    let Some(bytes) = bytes_of(&path)? else {
        if held(&path) || read(library)?.0.people.iter().any(|kept| kept.id == person && kept.marks) {
            return Err(unreadable(&path, AWAY));
        }
        return Ok((Marks::default(), None));
    };
    let marks: Marks = serde_json::from_slice(&bytes).map_err(|e| unreadable(&path, e))?;
    if !marks.marks.is_empty() {
        hold(path);
    }
    Ok((marks, Some(bytes)))
}

/// What this person says of the books; nothing when they have no file yet.
pub fn marks_of(library: &Path, person: &str) -> AppResult<Arc<Marks>> {
    let path = marks_path(library, person)?;
    let now = stat(&path);
    if let Some(now) = now
        && let Some((then, marks)) = READ.lock().unwrap_or_else(PoisonError::into_inner).as_ref().and_then(|read| read.get(&path))
        && *then == now
    {
        return Ok(marks.clone());
    }
    let marks = Arc::new(parsed(library, person)?.0);
    remember(&path, now, &marks);
    Ok(marks)
}

/// The card with the marks the lists show: those of who is at the window. Like the lists, it says
/// what it last knew when their file cannot be read now, rather than not show the book.
pub fn as_shown(library: &Path, data: &Path, card: Card) -> AppResult<Card> {
    let Some(person) = index::shown(data)? else { return Ok(card) };
    let said = match marks_of(library, &person) {
        Ok(marks) => marks.card(&card.id),
        Err(_) => index::marks_shown(data, &card.id)?,
    };
    Ok(put_on(card, said))
}

/// The card with what this person says of the book in the place of what the first does: for who
/// shows it, or tells an e-reader of it, never for who writes it.
pub fn said_by(library: &Path, whose: &Whose, card: Card) -> AppResult<Card> {
    let said = match whose {
        Whose::First => return Ok(card),
        Whose::Other(person) => marks_of(library, person)?.card(&card.id),
        Whose::Nobody => Card::default(),
    };
    Ok(put_on(card, said))
}

/// The marks of `said` on `card`.
pub(super) fn put_on(mut card: Card, said: Card) -> Card {
    (card.reading, card.aside, card.finished, card.rating) = (said.reading, said.aside, said.finished, said.rating);
    for field in SAID {
        match said.changed.get(field) {
            Some(when) => drop(card.changed.insert(field.into(), when.clone())),
            None => drop(card.changed.remove(field)),
        }
    }
    card.sources.remove("rating");
    card
}

/// The people who have a folder of their own.
fn folders(library: &Path) -> AppResult<BTreeSet<String>> {
    let dir = library.join(PEOPLE_DIR);
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(BTreeSet::new()),
        Err(e) => return Err(unreadable(&dir, e)),
    };
    let names = entries.map(|entry| entry.map(|entry| entry.file_name().to_string_lossy().into_owned()).map_err(|e| unreadable(&dir, e)));
    names.filter(|name| name.as_ref().map_or(true, |name| is_id(name))).collect()
}

/// Every person but the first who has marks, those removed too: they may come back. Those whose file
/// or whose folder is away are among them (`parsed` then says so).
fn with_marks(library: &Path) -> AppResult<BTreeSet<String>> {
    let mut people = folders(library)?;
    people.extend(read(library)?.0.people.into_iter().filter(|kept| kept.marks && is_id(&kept.id)).map(|kept| kept.id));
    Ok(people)
}

/// What a person says of a book, held for writing: no other writer here changes that person's file
/// while it lives. (The book is held too, by who opens this: `marks::Held`.)
pub(super) struct OpenMark {
    library: PathBuf,
    person: String,
    /// The mark as it is on the disk: as read, or as this writer last wrote it.
    pub card: Card,
    _held: lock::Held,
}

impl OpenMark {
    pub fn open(library: &Path, person: &str, book: &str) -> AppResult<OpenMark> {
        let path = marks_path(library, person)?;
        let held = lock::hold([lock::marks(&path)]);
        let card = parsed(library, person)?.0.card(book);
        Ok(OpenMark { library: library.into(), person: person.into(), card, _held: held })
    }

    /// Writes the mark `change` makes of the one on the disk; nothing when it changes none. Whether
    /// it wrote. The file is read again first, and again when another program wrote it meanwhile.
    pub fn write(&mut self, now: i64, change: &dyn Fn(&mut Card)) -> AppResult<bool> {
        let book = self.card.id.clone();
        let path = marks_path(&self.library, &self.person)?;
        for _ in 0..TRIES {
            let (mut marks, seen) = parsed(&self.library, &self.person)?;
            let was = marks.card(&book);
            let mut card = was.clone();
            change(&mut card);
            let mark = marks.marks.get(&book).cloned().unwrap_or_default().saying(&card, now);
            card = mark.as_card(&book);
            if card == was {
                self.card = was;
                return Ok(false);
            }
            if marks.version > VERSION {
                return Err(AppError::new("newerLibrary", path.display()));
            }
            marks.marks.insert(book.clone(), mark);
            fs::create_dir_all(path.parent().expect("a person's folder"))?;
            super::cut_point();
            if card::write_json_unless_changed(&path, &marks, seen.as_deref())? {
                super::cut_point();
                hold(path.clone());
                remember(&path, stat(&path), &Arc::new(marks));
                // (the mark is written: a list that cannot be now says it at the next one)
                let _ = has_marks(&self.library, &self.person);
                self.card = card;
                return Ok(true);
            }
        }
        Err(AppError::new("peopleChanged", path.display()))
    }
}

/// As when Armarius is opened again: nothing is remembered of what this library's files held.
#[cfg(test)]
pub(crate) fn opened_again(library: &Path) {
    HELD.lock().unwrap_or_else(PoisonError::into_inner).retain(|path| !path.starts_with(library));
    if let Some(read) = READ.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
        read.retain(|path, _| !path.starts_with(library));
    }
}

#[cfg(test)]
mod tests {
    use super::super::undo::{self, Bins, Kind, Way, What};
    use super::super::{edit, ensure_marker, goals, journal, merge, notes, shelves};
    use super::*;
    use crate::calibre::Book;
    use crate::folder::find::Filters;
    use std::sync::atomic::AtomicBool;

    /// 2026-11-23, at 10:30.
    const NOW: i64 = 1_795_429_800;

    struct Place {
        tmp: PathBuf,
        library: PathBuf,
        data: PathBuf,
    }

    impl Drop for Place {
        fn drop(&mut self) {
            index::close(&self.data);
            let _ = fs::remove_dir_all(&self.tmp);
        }
    }

    /// A library of these books, by one author.
    fn place(name: &str, titles: &[&str]) -> Place {
        let tmp = std::env::temp_dir().join(format!("armarius-people-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let place = Place { library: tmp.join("library"), data: tmp.join("data"), tmp };
        ensure_marker(&place.library, 0).unwrap();
        for title in titles {
            let dir = place.library.join("Author").join(title);
            fs::create_dir_all(&dir).unwrap();
            Card { format: card::CARD_FORMAT, id: title.to_lowercase(), title: (*title).into(), authors: vec!["Author".into()], ..Default::default() }.write(&dir).unwrap();
        }
        index::scan(&place.library, &place.data, |_, _| {}).unwrap();
        place
    }

    impl Place {
        /// Adds a person; their identity.
        fn person(&self, name: &str) -> String {
            add(&self.library, name, NOW).unwrap().into_iter().find(|person| person.name == name).unwrap().id
        }

        /// Puts them at the window.
        fn sits(&self, person: Option<&str>) {
            let settings = settings::Settings { person: person.map(str::to_string), ..Default::default() };
            fs::create_dir_all(&self.data).unwrap();
            card::write_json(&self.data.join("settings.json"), &settings).unwrap();
            follow(&self.library, &self.data).unwrap();
        }

        fn id(&self, title: &str) -> i64 {
            index::load(&self.data).unwrap().iter().find(|book| book.title == title).unwrap().id
        }

        fn card(&self, title: &str) -> Card {
            Card::read(&self.library.join("Author").join(title)).unwrap()
        }

        fn mark(&self, person: &str, title: &str) -> Card {
            marks_of(&self.library, person).unwrap().card(&title.to_lowercase())
        }

        /// Read, stars in halves, the last day, as the lists show them.
        fn shown(&self, title: &str) -> (Option<String>, Option<i64>, Option<String>) {
            let book = index::load(&self.data).unwrap().into_iter().find(|book| book.title == title).unwrap();
            (book.read, book.rating, book.finished)
        }

        fn found(&self, query: &str) -> Vec<String> {
            let ids = find::find(&self.data, Some(&self.library), query, &Filters::default(), NOW).unwrap().ids;
            let mut titles: Vec<String> = index::books(&self.data, &ids).unwrap().into_iter().map(|book| book.title).collect();
            titles.sort();
            titles
        }

        fn read(&self, title: &str, day: &str) -> Book {
            marks::set_read(&self.library, &self.data, self.id(title), true, Some(day), NOW, &mut Vec::new()).unwrap()
        }

        fn rate(&self, title: &str, stars: f64) -> Book {
            marks::rate(&self.library, &self.data, self.id(title), Some(stars), NOW, &mut Vec::new()).unwrap()
        }

        /// Everything the library's folder holds.
        fn files(&self) -> BTreeMap<PathBuf, Vec<u8>> {
            fn into(dir: &Path, all: &mut BTreeMap<PathBuf, Vec<u8>>) {
                for path in fs::read_dir(dir).unwrap().map(|entry| entry.unwrap().path()) {
                    if path.is_dir() { into(&path, all) } else { drop(all.insert(path.clone(), fs::read(&path).unwrap())) }
                }
            }
            let mut all = BTreeMap::new();
            into(&self.library, &mut all);
            all
        }

        fn note(&self, ways: Vec<Way>) {
            undo::record(&self.data, &self.library, What { kind: Kind::Read, count: 1, name: String::new() }, ways, NOW).unwrap();
        }

        fn turn(&self, back: bool) -> undo::Turned {
            let bins = Bins { take: &|_| Err("no bin here".into()), restore: &|_| Err("no bin here".into()) };
            undo::turn(&self.library, &self.data, None, back, NOW + 60, &AtomicBool::new(false), &|_, _| {}, &bins).unwrap()
        }

        fn to_read(&self) -> Vec<i64> {
            shelves::list(&self.library, &self.data, 0).unwrap().into_iter().find(|s| s.id == shelves::TO_READ).map(|s| s.books).unwrap_or_default()
        }
    }

    fn names(people: &[Person]) -> Vec<&str> {
        people.iter().map(|person| person.name.as_str()).collect()
    }

    #[test]
    fn people_are_added_named_and_removed() {
        let place = place("list", &[]);
        let library = &place.library;
        let alone = list(library).unwrap();
        assert_eq!(alone, [Person { id: FIRST.into(), name: String::new(), colour: None }]);
        assert!(!path(library).exists() && !were_any(library).unwrap());

        let zoe = place.person("Zoé");
        assert!(is_id(&zoe), "{zoe}");
        assert_eq!(names(&add(library, "  Léa   Marie ", NOW).unwrap()), ["", "Zoé", "Léa Marie"]);
        for (name, code) in [("zoe", "personTaken"), (" ", "personName"), ("\u{301}", "personName")] {
            assert_eq!(add(library, name, NOW).unwrap_err().code, code, "{name:?}");
        }

        let colour = |colour: Option<&str>| Change { colour: Some(colour.map(str::to_string)), ..Default::default() };
        let named = |name: &str| Change { name: Some(name.into()), ..Default::default() };
        assert_eq!(change(library, &zoe, &colour(Some("#AABBCC")), NOW).unwrap()[1].colour.as_deref(), Some("#aabbcc"));
        assert_eq!(change(library, &zoe, &colour(Some("red")), NOW).unwrap()[1].colour, None);
        // the first is given a name as any other, and stays the first
        assert_eq!(names(&change(library, FIRST, &named("Max"), NOW).unwrap()), ["Max", "Zoé", "Léa Marie"]);
        assert_eq!(change(library, &zoe, &named("MAX"), NOW).unwrap_err().code, "personTaken");
        assert_eq!(names(&change(library, &zoe, &named("zoé"), NOW).unwrap()), ["Max", "zoé", "Léa Marie"], "their own name, written otherwise");
        for (id, code) in [("nobody", "personMissing"), ("../x", "personMissing")] {
            assert_eq!(change(library, id, &named("Else"), NOW).unwrap_err().code, code);
            assert_eq!(remove(library, id, NOW).unwrap_err().code, code);
        }
        assert_eq!(remove(library, FIRST, NOW).unwrap_err().code, "personMissing");

        // removed, they stay in the file; the same name brings them back
        assert_eq!(names(&remove(library, &zoe, NOW).unwrap()), ["Max", "Léa Marie"]);
        assert_eq!(change(library, &zoe, &named("Else"), NOW).unwrap_err().code, "personMissing");
        assert!(fs::read_to_string(path(library)).unwrap().contains(&zoe) && were_any(library).unwrap());
        assert_eq!(add(library, "Zoe", NOW).unwrap()[1].id, zoe);
    }

    #[test]
    fn what_a_later_version_wrote_is_kept_and_a_damaged_file_is_not_written_over() {
        let place = place("file", &["Mort"]);
        let library = &place.library;
        let file = path(library);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, r#"{"version":1,"later":[1],"people":[{"id":"zoe","name":"Zoé","colour":null,"changed":"","gone":false,"photo":"x"}]}"#).unwrap();
        change(library, "zoe", &Change { name: Some("Zoë".into()), ..Default::default() }, NOW).unwrap();
        let said: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        assert_eq!((&said["later"], &said["people"][0]["photo"], &said["people"][0]["changed"]), (&serde_json::json!([1]), &"x".into(), &card::iso(NOW).into()));

        fs::write(&file, r#"{"version":2,"people":[{"id":"zoe","name":"Zoé"}]}"#).unwrap();
        assert_eq!(add(library, "Léa", NOW).unwrap_err().code, "newerLibrary");

        place.sits(Some("zoe"));
        let marks = marks_path(library, "zoe").unwrap();
        fs::create_dir_all(marks.parent().unwrap()).unwrap();
        fs::write(
            &marks,
            r#"{"version":1,"later":1,"marks":{"mort":{"status":"reading","percent":40,"date":"2026-11-01T10:00:00Z","finished":[],"rating":4.5,"changed":"2026-11-01T10:00:00Z","mood":"calm"}}}"#,
        )
        .unwrap();
        follow(library, &place.data).unwrap();
        assert_eq!(place.shown("Mort"), (Some("reading".into()), Some(9), None));
        place.rate("Mort", 3.0);
        let said: Value = serde_json::from_slice(&fs::read(&marks).unwrap()).unwrap();
        let mort = &said["marks"]["mort"];
        assert_eq!((&said["later"], &mort["mood"], &mort["percent"], &mort["rating"], &mort["status"]), (&1.into(), &"calm".into(), &40.into(), &3.0.into(), &"reading".into()));

        // neither file is written over when it does not read, nor are the marks taken for the first's
        let before = place.card("Mort");
        for damaged in [&marks, &file] {
            let was = fs::read(damaged).unwrap();
            fs::write(damaged, "{ \"version\": 1, ").unwrap();
            let (id, mut ways) = (place.id("Mort"), Vec::new());
            let refused = [
                marks::set_read(library, &place.data, id, true, None, NOW, &mut ways).unwrap_err().code,
                marks::rate(library, &place.data, id, Some(5.0), NOW, &mut ways).unwrap_err().code,
                edit::update_noted(library, &place.data, id, &edit::Edit { title: "Other".into(), rating: Some(1.0), ..Default::default() }, NOW, &mut ways).unwrap_err().code,
                follow(library, &place.data).unwrap_err().code,
            ];
            assert!(refused.iter().all(|code| *code == "peopleUnreadable"), "{refused:?}");
            assert_eq!((fs::read_to_string(damaged).unwrap().as_str(), ways.len(), place.card("Mort")), ("{ \"version\": 1, ", 0, before.clone()));
            // (the book is shown all the same)
            assert_eq!(edit::details(library, &place.data, id).unwrap().book.title, "Mort");
            fs::write(damaged, was).unwrap();
        }
    }

    #[test]
    fn alone_nothing_is_written_nor_asked() {
        let place = place("alone", &["Mort"]);
        // (neither who is named in the settings, nor settings that cannot be read, change anything)
        fs::create_dir_all(&place.data).unwrap();
        for settings in [r#"{"person":"zoe"}"#, "{ damaged"] {
            fs::write(place.data.join("settings.json"), settings).unwrap();
            assert_eq!(at_window(&place.library, &place.data).unwrap(), None);
            assert!(follow(&place.library, &place.data).unwrap().is_empty());
        }
        place.read("Mort", "2026-03-14");
        assert_eq!(place.card("Mort").finished, ["2026-03-14"]);
        assert!(!path(&place.library).exists() && !place.library.join(PEOPLE_DIR).exists());
    }

    #[test]
    fn each_person_has_their_own_marks_and_the_card_keeps_the_firsts() {
        let place = place("marks", &["Dune", "Emma", "Mort"]);
        place.read("Mort", "2026-03-14");
        place.rate("Mort", 5.0);
        place.rate("Dune", 2.0);
        let (mort, first) = (place.card("Mort"), ["Dune", "Emma", "Mort"].map(|title| place.shown(title)));
        let facets = |place: &Place| serde_json::to_value(find::facets(&place.data).unwrap()).unwrap();
        let firsts = facets(&place);
        let zoe = place.person("Zoé");

        place.sits(Some(&zoe));
        assert_eq!(place.shown("Mort"), (None, None, None));
        assert!(place.found("read:yes").is_empty());
        assert_eq!(place.read("Emma", "2026-02-02").finished.as_deref(), Some("2026-02-02"));
        assert_eq!(place.rate("Mort", 1.0).rating, Some(2));
        edit::mark_reading(&place.library, &place.data, place.id("Dune"), 30, NOW).unwrap();
        assert_eq!((place.found("read:yes"), place.found("read:reading")), (vec!["Emma".to_string()], vec!["Dune".to_string()]));
        assert_eq!((place.card("Mort"), place.card("Emma").reading, place.card("Dune").reading), (mort, None, None), "nothing of it on a card");
        assert_eq!(place.mark(&zoe, "Emma").finished, ["2026-02-02"]);
        let hers = facets(&place);

        // what is read again of the folder shows hers still; the whole index made anew, the first's
        let dir = place.library.join("Author/Mort");
        let mut card = Card::read(&dir).unwrap();
        card.tags = vec!["fantasy".into()];
        card.write(&dir).unwrap();
        index::refresh(&place.library, &place.data, place.id("Mort"), "Author/Mort").unwrap();
        assert_eq!(place.shown("Mort"), (None, Some(2), None));
        index::close(&place.data);
        fs::remove_file(index::index_path(&place.data)).unwrap();
        index::scan(&place.library, &place.data, |_, _| {}).unwrap();
        assert_eq!(place.shown("Mort"), first[2]);
        // (hers again before a mark is written, or none is)
        let refused = marks::rate(&place.library, &place.data, place.id("Emma"), Some(3.0), NOW, &mut Vec::new());
        assert_eq!(refused.unwrap_err().code, "personChanged");
        follow(&place.library, &place.data).unwrap();
        place.rate("Emma", 3.0);
        assert_eq!((place.shown("Mort").1, place.mark(&zoe, "Emma").rating, place.card("Emma").rating), (Some(2), Some(3.0), None));

        // back to the first: as it was, and so is an index made from the cards alone
        place.sits(None);
        assert_eq!(["Dune", "Emma", "Mort"].map(|title| place.shown(title)), first);
        assert_eq!(place.found("read:yes"), ["Mort"]);
        let said = |facets: &Value| ["read", "reading", "rated", "aside"].map(|name| facets[name].clone());
        assert_eq!(said(&facets(&place)), said(&firsts));
        assert_ne!(said(&hers), said(&firsts));
    }

    #[test]
    fn what_is_said_of_one_persons_marks_is_never_written_as_anothers() {
        let place = place("changed", &["Mort"]);
        place.rate("Mort", 5.0);
        let zoe = place.person("Zoé");
        place.sits(Some(&zoe));
        place.rate("Mort", 1.0);
        let (library, data, id) = (&place.library, &place.data, place.id("Mort"));
        let (before, list) = (place.files(), fs::read(path(library)).unwrap());
        let refused = |why: &str| {
            let mut ways = Vec::new();
            let edited = edit::Edit { title: "Mort!".into(), rating: Some(1.0), ..Default::default() };
            let codes = [
                marks::set_read(library, data, id, true, None, NOW, &mut ways).unwrap_err().code,
                marks::rate(library, data, id, Some(2.0), NOW, &mut ways).unwrap_err().code,
                edit::update_noted(library, data, id, &edited, NOW, &mut ways).unwrap_err().code,
                goals::set_of(library, at_window(library, data).map_err(|e| assert_eq!(e.code, why)).ok().flatten().as_deref(), goals::Goals::default(), NOW).map(|_| why).unwrap(),
            ];
            assert_eq!((codes, ways.len()), ([why; 4], 0));
        };
        // removed on another computer, then not there for a moment, then the settings begun again
        remove(library, &zoe, NOW).unwrap();
        refused("personChanged");
        fs::remove_file(path(library)).unwrap();
        refused("peopleUnreadable");
        fs::write(path(library), &list).unwrap();
        fs::write(data.join("settings.json"), "{}").unwrap();
        refused("personChanged");
        assert_eq!(place.card("Mort").rating, Some(5.0));
        let _ = fs::remove_file(library.join(".armarius/goals.json"));
        assert!(place.files() == before, "nothing written");
        // read again, it is the first's that are shown, and said
        follow(library, data).unwrap();
        assert_eq!(place.shown("Mort").1, Some(10));
        assert_eq!(place.rate("Mort", 4.0).rating, Some(8));
    }

    #[test]
    fn a_file_not_read_for_a_moment_takes_no_book_off_a_reader() {
        let place = place("moment", &["Dune", "Mort"]);
        let zoe = place.person("Zoé");
        place.sits(Some(&zoe));
        place.rate("Mort", 5.0);
        let (library, data, mort) = (&place.library, &place.data, place.id("Mort"));
        let four = shelves::Search { query: "rating:>=4".into(), ..Default::default() };
        let smart = shelves::create(library, data, "Loved", Some(four), &[], NOW).unwrap().id;
        let on = || shelves::books_on(library, data, &Whose::Other(zoe.clone()), &smart, NOW);
        assert_eq!(on().unwrap(), Some(vec![mort]));
        // a card changed while her file is half written, the index made anew the second time
        let marks = marks_path(library, &zoe).unwrap();
        let was = fs::read(&marks).unwrap();
        for anew in [false, true] {
            fs::write(&marks, "{ \"version\"").unwrap();
            if anew {
                index::close(data);
                fs::remove_file(index::index_path(data)).unwrap();
                index::scan(library, data, |_, _| {}).unwrap();
                assert!(follow(library, data).is_err());
            } else {
                index::refresh(library, data, mort, "Author/Mort").unwrap();
                assert_eq!(place.shown("Mort").1, Some(10), "as it was last known");
                assert_eq!(edit::details(library, data, mort).unwrap().book.rating, Some(10));
            }
            assert_eq!(on().unwrap_err().code, "peopleUnreadable");
            fs::write(&marks, &was).unwrap();
            assert_eq!(on().unwrap(), Some(vec![mort]));
        }
        // the same when it is taken away before the one that replaces it comes: no mark is written
        // beside it, and no two books are made one without hers
        fs::remove_file(&marks).unwrap();
        assert_eq!(on().unwrap_err().code, "peopleUnreadable");
        assert_eq!(marks::rate(library, data, place.id("Dune"), Some(3.0), NOW, &mut Vec::new()).unwrap_err().code, "peopleUnreadable");
        assert_eq!((marks.exists(), can_join(library).unwrap_err().code), (false, "peopleUnreadable"));
        fs::write(&marks, &was).unwrap();
        assert_eq!(on().unwrap(), Some(vec![mort]));
        // rows written blank for a moment: the form that shows no stars takes none away
        follow(library, data).unwrap();
        fs::write(&marks, "{").unwrap();
        index::close(data);
        let conn = rusqlite::Connection::open(index::index_path(data)).unwrap();
        conn.execute("UPDATE facts SET rating = NULL", []).unwrap();
        drop(conn);
        index::refresh(library, data, mort, "Author/Mort").unwrap();
        assert_eq!(edit::details(library, data, mort).unwrap().book.rating, None);
        fs::write(&marks, &was).unwrap();
        let edited = edit::Edit { title: "Mort".into(), authors: vec!["Author".into()], publisher: Some("Corgi".into()), ..Default::default() };
        edit::update_noted(library, data, mort, &edited, NOW, &mut Vec::new()).unwrap();
        assert_eq!((place.mark(&zoe, "Mort").rating, place.shown("Mort").1), (Some(5.0), Some(10)));
        // (known again, none given takes them away)
        edit::update_noted(library, data, mort, &edited, NOW, &mut Vec::new()).unwrap();
        assert_eq!(place.mark(&zoe, "Mort").rating, None);
    }

    #[test]
    fn an_edit_by_hand_gives_the_stars_to_who_makes_it() {
        let place = place("edit", &["Mort", "Emma"]);
        place.rate("Mort", 5.0);
        let zoe = place.person("Zoé");
        place.sits(Some(&zoe));
        let (id, mut ways) = (place.id("Mort"), Vec::new());
        let edited = edit::Edit { title: "Mort".into(), authors: vec!["Author".into()], publisher: Some("Corgi".into()), rating: Some(2.0), ..Default::default() };
        let book = edit::update_noted(&place.library, &place.data, id, &edited, NOW, &mut ways).unwrap();
        assert_eq!((book.rating, ways.len()), (Some(4), 2));
        assert_eq!((place.card("Mort").rating, place.card("Mort").publisher.as_deref(), place.mark(&zoe, "Mort").rating), (Some(5.0), Some("Corgi"), Some(2.0)));
        // one gesture takes back the two
        place.note(ways);
        place.turn(true);
        assert_eq!((place.card("Mort").publisher, place.mark(&zoe, "Mort").rating, place.shown("Mort").1), (None, None, None));

        // several at once
        let mut ways = Vec::new();
        let change = edit::Change { rating: Some(4.0), ..Default::default() };
        edit::change_noted(&place.library, &place.data, place.id("Emma"), &change, 0, NOW, &mut ways).unwrap();
        assert_eq!((ways.len(), place.card("Emma").rating, place.mark(&zoe, "Emma").rating), (1, None, Some(4.0)));
    }

    #[test]
    fn a_mark_is_taken_back_where_it_was_written() {
        let place = place("undo", &["Mort"]);
        let zoe = place.person("Zoé");
        place.sits(Some(&zoe));
        let (library, data, id) = (&place.library, &place.data, place.id("Mort"));
        shelves::put(library, data, &shelves::to_read_of(Some(&zoe)), &[id], true, NOW).unwrap();
        assert_eq!(place.to_read(), [id]);
        let mut ways = Vec::new();
        marks::set_read(library, data, id, true, Some("2026-03-14"), NOW, &mut ways).unwrap();
        assert!(place.to_read().is_empty());
        place.note(ways);

        // someone else is at the window by then
        place.sits(None);
        place.rate("Mort", 4.0);
        let card = place.card("Mort");
        place.turn(true);
        assert_eq!((place.mark(&zoe, "Mort").reading, place.card("Mort"), place.shown("Mort").1), (None, card.clone(), Some(8)));
        place.sits(Some(&zoe));
        assert_eq!((place.shown("Mort"), place.to_read()), ((None, None, None), vec![id]));
        place.turn(false);
        assert_eq!((place.shown("Mort").2.as_deref(), place.to_read().len(), place.card("Mort")), (Some("2026-03-14"), 0, card));

        // what they said since is not lost
        place.rate("Mort", 1.0);
        let bins = Bins { take: &|_| Err(String::new()), restore: &|_| Err(String::new()) };
        let refused = undo::turn(library, data, None, true, NOW + 90, &AtomicBool::new(false), &|_, _| {}, &bins);
        assert!(refused.map_or(true, |turned| turned.count == 0 || !turned.left.is_empty()));
        assert_eq!(place.shown("Mort").2.as_deref(), Some("2026-03-14"));
    }

    #[test]
    fn to_read_is_each_persons_and_the_other_shelves_are_everyones() {
        let place = place("shelves", &["Dune", "Emma", "Mort"]);
        let (library, data) = (&place.library, &place.data);
        let [dune, emma, mort] = ["Dune", "Emma", "Mort"].map(|title| place.id(title));
        shelves::put(library, data, shelves::TO_READ, &[dune], true, NOW).unwrap();
        shelves::create(library, data, "Lent", None, &[emma], NOW).unwrap();
        let unread = shelves::Search { query: "read:no".into(), ..Default::default() };
        let smart = shelves::create(library, data, "Not read", Some(unread), &[], NOW).unwrap().id;
        place.read("Dune", "2026-03-14");
        assert!(place.to_read().is_empty());
        shelves::put(library, data, shelves::TO_READ, &[dune], true, NOW).unwrap();
        let zoe = place.person("Zoé");
        place.sits(Some(&zoe));

        let named = |place: &Place| shelves::list(&place.library, &place.data, NOW).unwrap().into_iter().map(|shelf| (shelf.name, shelf.books.len())).collect::<Vec<_>>();
        assert_eq!(named(&place), [("Lent".to_string(), 1), ("Not read".to_string(), 3)]);
        // (what the window calls "to-read" is hers)
        let id = shelves::at_window(library, data, shelves::TO_READ).unwrap();
        let hers = shelves::put(library, data, &id, &[mort, dune], true, NOW).unwrap();
        assert_eq!((hers.id.as_str(), hers.name.as_str(), hers.books), (shelves::TO_READ, "To read", vec![mort, dune]));
        assert_eq!(named(&place).len(), 3);
        place.read("Mort", "2026-03-14");
        assert_eq!(place.to_read(), [dune]);

        // for an e-reader, by whose it is, whoever is at the window
        let on = |whose: &Whose, id: &str| shelves::books_on(library, data, whose, id, NOW).unwrap();
        let her = Whose::Other(zoe.clone());
        for at_window in [Some(zoe.as_str()), None] {
            place.sits(at_window);
            let before = ["Dune", "Emma", "Mort"].map(|title| place.shown(title));
            assert_eq!((on(&Whose::First, shelves::TO_READ), on(&her, shelves::TO_READ)), (Some(vec![dune]), Some(vec![dune])));
            assert_eq!((on(&Whose::First, &smart), on(&her, &smart)), (Some(vec![emma, mort]), Some(vec![dune, emma])));
            assert_eq!(shelves::books_on(library, data, &Whose::Nobody, &smart, NOW).unwrap_err().code, "personMissing");
            let all = |whose: &Whose| shelves::list_of(library, data, whose, NOW).unwrap().into_iter().map(|shelf| (shelf.name, shelf.books)).collect::<Vec<_>>();
            let these = |unread: Vec<i64>| vec![("Lent".to_string(), vec![emma]), ("Not read".to_string(), unread), ("To read".to_string(), vec![dune])];
            assert_eq!((all(&Whose::First), all(&her)), (these(vec![emma, mort]), these(vec![dune, emma])));
            assert_eq!(all(&Whose::Nobody).len(), 2);
            assert_eq!(["Dune", "Emma", "Mort"].map(|title| place.shown(title)), before, "asked, not changed");
        }
        assert_eq!(place.to_read(), [dune]);
        // an earlier Armarius lists the two shelves by names that tell them apart
        let file: Value = serde_json::from_slice(&fs::read(library.join(format!(".armarius/shelves/to-read-{zoe}.json"))).unwrap()).unwrap();
        assert_eq!(file["name"], "To read (Zoé)");
    }

    #[test]
    fn the_notes_the_journal_and_the_goals_are_each_persons() {
        let place = place("life", &["Mort"]);
        let (library, data, id) = (&place.library, &place.data, place.id("Mort"));
        let draft = |words: &str| {
            serde_json::from_value::<notes::NoteDraft>(serde_json::json!({ "kind": "note", "format": "EPUB", "cfi": "epubcfi(/6/2!/4/2)", "fraction": 0.1, "text": "x", "words": words })).unwrap()
        };
        let stretch = |seconds: f64| journal::Stretch { from: 0.1, to: 0.2, seconds, pages: 10.0 };
        let texts = || notes::get(library, data, id).unwrap().into_iter().map(|note| note.words).collect::<Vec<_>>();
        let pages = |year| journal::year(library, data, year, NOW).unwrap();
        let goal = |books: f64| goals::Goals { books_a_year: Some(books), ..Default::default() };

        notes::put(library, data, id, &draft("the first's"), NOW).unwrap();
        journal::note(library, data, "mort", stretch(600.0), NOW).unwrap();
        goals::set_of(library, None, goal(24.0), NOW).unwrap();
        let alone = pages(Some(2026));

        let zoe = place.person("Zoé");
        place.sits(Some(&zoe));
        assert!(texts().is_empty());
        assert_eq!((edit::details(library, data, id).unwrap().notes, goals::get_of(library, Some(&zoe)).unwrap()), (0, goals::Goals::default()));
        let hers = notes::put(library, data, id, &draft("hers"), NOW).unwrap();
        assert_eq!((hers.by.as_deref(), texts()), (Some(zoe.as_str()), vec!["hers".to_string()]));
        // (changed, a note stays its writer's)
        let changed = notes::NoteDraft { id: Some(hers.id), ..draft("hers, again") };
        assert_eq!(notes::put(library, data, id, &changed, NOW).unwrap().by.as_deref(), Some(zoe.as_str()));
        journal::note(library, data, "mort", stretch(1200.0), NOW).unwrap();
        journal::note(library, data, "mort", stretch(1200.0), NOW).unwrap();
        goals::set_of(library, Some(&zoe), goal(5.0), NOW).unwrap();
        assert_ne!(serde_json::to_value(pages(Some(2026))).unwrap(), serde_json::to_value(&alone).unwrap());

        place.sits(None);
        assert_eq!(texts(), ["the first's"]);
        assert_eq!(serde_json::to_value(pages(Some(2026))).unwrap(), serde_json::to_value(&alone).unwrap(), "the first's year is as it was");
        assert_eq!((goals::get_of(library, None).unwrap().books_a_year, goals::get_of(library, Some(&zoe)).unwrap().books_a_year), (Some(24.0), Some(5.0)));
    }

    #[test]
    fn two_books_made_one_keep_what_each_person_said_of_both() {
        let place = place("merge", &["Mort", "Mort again"]);
        let (library, data) = (&place.library, &place.data);
        let (zoe, lea) = (place.person("Zoé"), place.person("Léa"));
        place.sits(Some(&zoe));
        place.read("Mort again", "2025-01-02");
        place.rate("Mort again", 4.0);
        place.sits(Some(&lea));
        place.read("Mort", "2026-03-14");
        place.rate("Mort", 2.0);
        place.read("Mort again", "2024-08-02");
        place.rate("Mort again", 5.0);
        let (keep, other) = (place.id("Mort"), place.id("Mort again"));
        // (the marks compared are hers, and are no choice between two cards)
        let compared = merge::compare(library, data, keep, other).unwrap();
        assert_eq!((compared.keep.rating, compared.other.rating), (Some(4), Some(10)));
        assert!(compared.fields.iter().all(|field| !["reading", "rating"].contains(&field.name.as_str())));

        let system = |_: &Path| Err("no bin here".to_string());
        // a file that cannot be read stops all of it
        let hers = marks_path(library, &zoe).unwrap();
        let was = fs::read(&hers).unwrap();
        for (written, code) in [("{", "peopleUnreadable"), (r#"{"version":2,"marks":{"mort again":{"rating":3.0}}}"#, "newerLibrary")] {
            fs::write(&hers, written).unwrap();
            let before = place.files();
            assert_eq!(merge::merge_noted(library, data, keep, other, &merge::Picks::default(), NOW, &system, &mut Vec::new()).unwrap_err().code, code);
            assert!(place.files() == before, "nothing written");
        }
        fs::write(&hers, was).unwrap();

        let mut ways = Vec::new();
        merge::merge_noted(library, data, keep, other, &merge::Picks::default(), NOW, &system, &mut ways).unwrap();
        let said = |person: &str| (marks::is_read(&place.mark(person, "Mort")), place.mark(person, "Mort").finished, place.mark(person, "Mort").rating);
        assert_eq!(said(&zoe), (true, vec!["2025-01-02".to_string()], Some(4.0)));
        assert_eq!(said(&lea), (true, vec!["2024-08-02".to_string(), "2026-03-14".to_string()], Some(2.0)));
        assert_eq!(place.shown("Mort").2.as_deref(), Some("2026-03-14"));
        place.note(ways);
        place.turn(true);
        assert_eq!((said(&zoe), said(&lea)), ((false, vec![], None), (true, vec!["2026-03-14".to_string()], Some(2.0))));
        assert_eq!(place.shown("Mort again"), (Some("read".into()), Some(10), Some("2024-08-02".into())));
    }

    /// Whoever had a name last is who it says, even once they are removed: an e-reader of theirs is
    /// not given to who had the name before them.
    #[test]
    fn a_name_is_of_who_had_it_last() {
        let place = place("last", &[]);
        let library = &place.library;
        let call = |id: &str, name: &str| change(library, id, &Change { name: Some(name.into()), ..Default::default() }, NOW).map(drop).unwrap();
        let is = |name: &str| named(library, name).unwrap();
        // Zoé is called Zélie, another Zoé comes and goes
        let zelie = place.person("Zoé");
        call(&zelie, "Zélie");
        let zoe = place.person("Zoé");
        remove(library, &zoe, NOW).unwrap();
        assert_eq!((is("Zoé"), is("Zélie")), (Whose::Nobody, Whose::Other(zelie.clone())));
        // two who had it one after the other, and are there still
        let lea = place.person("Léa");
        call(&lea, "Zoé");
        assert_eq!(is("Zoé"), Whose::Other(lea.clone()));
        call(&lea, "Léa");
        assert_eq!(is("Zoé"), Whose::Other(lea.clone()));
        call(&zelie, "Zoé");
        call(&zelie, "Zélie");
        assert_eq!(is("Zoé"), Whose::Other(zelie.clone()));
        // who comes back by it takes it again
        assert!(add(library, "Zoé", NOW).unwrap().iter().any(|person| person.id == zoe));
        remove(library, &zoe, NOW).unwrap();
        assert_eq!(is("Zoé"), Whose::Nobody);
        // the first's is no different
        call(FIRST, "Max");
        call(FIRST, "Maxence");
        assert_eq!(is("Max"), Whose::First);
        let max = place.person("Max");
        remove(library, &max, NOW).unwrap();
        assert_eq!((is("Max"), is("Maxence")), (Whose::Nobody, Whose::First));
    }

    #[test]
    fn a_file_that_goes_between_the_reading_and_the_writing_is_not_begun_again() {
        let place = place("between", &["Dune", "Mort"]);
        let zoe = place.person("Zoé");
        place.sits(Some(&zoe));
        place.rate("Mort", 5.0);
        let (library, marks) = (&place.library, marks_path(&place.library, &zoe).unwrap());
        opened_again(library);
        let stars = |card: &mut Card| card.rating = Some(3.0);
        // gone before the mark is written, then while it is
        let mut open = OpenMark::open(library, &zoe, "dune").unwrap();
        let was = fs::read(&marks).unwrap();
        fs::remove_file(&marks).unwrap();
        assert_eq!(open.write(NOW, &stars).unwrap_err().code, "peopleUnreadable");
        fs::write(&marks, &was).unwrap();
        let taken = open.write(NOW, &|card| {
            let _ = fs::remove_file(&marks);
            stars(card);
        });
        assert_eq!((taken.unwrap_err().code, marks.exists()), ("peopleUnreadable", false));
        fs::write(&marks, &was).unwrap();
        assert!(open.write(NOW, &stars).unwrap());
        drop(open);
        assert_eq!((place.mark(&zoe, "Mort").rating, place.mark(&zoe, "Dune").rating), (Some(5.0), Some(3.0)));
    }

    /// Her file, then her folder, then everyone's, not there when Armarius is opened.
    #[test]
    fn marks_away_when_armarius_opens_are_not_nothing_said() {
        let place = place("away", &["Dune", "Mort"]);
        let zoe = place.person("Zoé");
        place.sits(Some(&zoe));
        place.rate("Mort", 5.0);
        let (library, data, mort) = (&place.library, &place.data, place.id("Mort"));
        let four = shelves::Search { query: "rating:>=4".into(), ..Default::default() };
        let smart = shelves::create(library, data, "Loved", Some(four), &[], NOW).unwrap().id;
        let on = || shelves::books_on(library, data, &Whose::Other(zoe.clone()), &smart, NOW);
        let aside = place.tmp.join("aside");
        let hers = marks_path(library, &zoe).unwrap();
        for away in [hers.clone(), hers.parent().unwrap().to_path_buf(), library.join(PEOPLE_DIR)] {
            fs::rename(&away, &aside).unwrap();
            opened_again(library);
            assert_eq!(on().unwrap_err().code, "peopleUnreadable", "{}", away.display());
            assert_eq!(marks::rate(library, data, place.id("Dune"), Some(3.0), NOW, &mut Vec::new()).unwrap_err().code, "peopleUnreadable");
            let system = |_: &Path| Err("no bin here".to_string());
            let before = place.files();
            let merged = merge::merge_noted(library, data, place.id("Dune"), mort, &merge::Picks::default(), NOW, &system, &mut Vec::new());
            assert_eq!(merged.unwrap_err().code, "peopleUnreadable");
            assert!(place.files() == before && !away.exists(), "nothing written");
            fs::rename(&aside, &away).unwrap();
            assert_eq!(on().unwrap(), Some(vec![mort]));
        }
    }

    /// The list of people away, whoever was added: a person who said nothing yet is not nobody. Every
    /// question that reads the list fails, and nothing begins it again without them.
    #[test]
    fn a_list_away_is_not_a_library_with_nobody_else() {
        let place = place("list-away", &["Dune", "Mort"]);
        let (library, data) = (&place.library, &place.data);
        let zoe = place.person("Zoé");
        let aside = place.tmp.join("aside");
        // the list alone, then with everyone's folder: the library itself says that there are people
        for both in [false, true] {
            place.sits(Some(&zoe));
            fs::rename(path(library), &aside).unwrap();
            if both {
                fs::rename(library.join(PEOPLE_DIR), place.tmp.join("folders")).unwrap();
            }
            opened_again(library);
            let files = place.files();
            let name = |name: &str| Change { name: Some(name.into()), ..Default::default() };
            let refused = [
                list(library).unwrap_err().code,
                were_any(library).unwrap_err().code,
                name_of(library, Some(&zoe)).unwrap_err().code,
                add(library, "Léa", NOW).unwrap_err().code,
                change(library, FIRST, &name("Max"), NOW).unwrap_err().code,
                remove(library, &zoe, NOW).unwrap_err().code,
                can_join(library).unwrap_err().code,
                named(library, "Zoé").unwrap_err().code,
                of_reader(library, Some(&zoe)).unwrap_err().code,
                chosen(library, data).unwrap_err().code,
                at_window(library, data).unwrap_err().code,
                follow(library, data).unwrap_err().code,
                marks::rate(library, data, place.id("Mort"), Some(3.0), NOW, &mut Vec::new()).unwrap_err().code,
            ];
            assert!(refused.iter().all(|code| *code == "peopleUnreadable"), "{both} {refused:?}");
            assert_eq!(index::shown(data).unwrap().as_deref(), Some(zoe.as_str()), "her marks stay on the screen");
            assert!(place.files() == files && !path(library).exists(), "nothing written");
            fs::rename(&aside, path(library)).unwrap();
            if both {
                fs::rename(place.tmp.join("folders"), library.join(PEOPLE_DIR)).unwrap();
            }
            assert_eq!(names(&list(library).unwrap()), ["", "Zoé"]);
        }
        // the first at the window goes on: their marks are the cards', whoever else there is
        place.sits(None);
        fs::rename(path(library), &aside).unwrap();
        assert_eq!(place.rate("Mort", 4.0).rating, Some(8));
        assert_eq!(place.card("Mort").rating, Some(4.0));
        fs::rename(&aside, path(library)).unwrap();
        // and her file is awaited though she said nothing yet
        let hers = marks_path(library, &zoe).unwrap();
        fs::remove_file(&hers).unwrap();
        opened_again(library);
        assert_eq!(marks_of(library, &zoe).unwrap_err().code, "peopleUnreadable");
    }

    /// A file lost for good does not hold the library for ever: the person removed, then added again,
    /// begins anew.
    #[test]
    fn marks_lost_for_good_are_let_go_with_who_said_them() {
        let place = place("lost", &["Mort"]);
        let zoe = place.person("Zoé");
        place.sits(Some(&zoe));
        place.rate("Mort", 5.0);
        let (library, hers) = (&place.library, marks_path(&place.library, &zoe).unwrap());
        // (there when they are removed, it is awaited)
        remove(library, &zoe, NOW).unwrap();
        let was = fs::read(&hers).unwrap();
        fs::remove_file(&hers).unwrap();
        assert_eq!(can_join(library).unwrap_err().code, "peopleUnreadable");
        fs::write(&hers, &was).unwrap();
        assert_eq!(place.person("Zoé"), zoe);
        assert_eq!(place.mark(&zoe, "Mort").rating, Some(5.0));
        fs::remove_file(&hers).unwrap();
        assert_eq!(marks_of(library, &zoe).unwrap_err().code, "peopleUnreadable");
        remove(library, &zoe, NOW).unwrap();
        can_join(library).unwrap();
        assert_eq!(place.person("Zoé"), zoe);
        place.sits(Some(&zoe));
        assert_eq!(place.rate("Mort", 2.0).rating, Some(4));
        // the file found again on the way back is awaited as before
        remove(library, &zoe, NOW).unwrap();
        assert_eq!(place.person("Zoé"), zoe);
        fs::remove_file(&hers).unwrap();
        opened_again(library);
        assert_eq!(marks_of(library, &zoe).unwrap_err().code, "peopleUnreadable");
    }

    /// The library says it has several people, once and for good; and nothing else of its marker changes.
    #[test]
    fn a_library_says_that_it_has_several_people() {
        let place = place("several", &["Mort"]);
        let (library, data) = (&place.library, &place.data);
        crate::folder::set_history_kept(library, 7).unwrap();
        let marker = || crate::folder::read_marker(library).unwrap();
        let before = marker();
        change(library, FIRST, &Change { name: Some("Max".into()), ..Default::default() }, NOW).unwrap();
        assert_eq!((marker(), were_any(library).unwrap()), (before.clone(), false), "a name is not someone else");
        let zoe = place.person("Zoé");
        let mut said = marker();
        assert_eq!((said.extra.remove(SEVERAL), &said), (Some(true.into()), &before));
        // another computer's, that does not say it, is put right when the library is opened
        card::write_json(&library.join(crate::folder::MARKER_FILE), &before).unwrap();
        assert!(were_any(library).unwrap());
        follow(library, data).unwrap();
        assert!(is_said(library).unwrap());
        // it still does once she is gone, and when the list is another's
        remove(library, &zoe, NOW).unwrap();
        assert!(were_any(library).unwrap());
        fs::write(path(library), r#"{"version":1,"people":[]}"#).unwrap();
        assert!(were_any(library).unwrap());
    }

    /// The list and the marker are both those of a computer that had not heard of her: any other file
    /// that names her says that the first is not alone.
    #[test]
    fn whatever_names_someone_says_that_the_first_is_not_alone() {
        let named_by = |what: &str, list: Option<&str>| {
            let place = place(&format!("traces-{what}-{}", list.is_some()), &["Mort"]);
            let (library, data) = (&place.library, &place.data);
            let marker = fs::read(library.join(crate::folder::MARKER_FILE)).unwrap();
            let zoe = place.person("Zoé");
            place.sits(Some(&zoe));
            let folder = library.join(PEOPLE_DIR);
            if what != "folder" {
                fs::remove_dir_all(&folder).unwrap();
            }
            if what == "shelf" {
                let shelves = library.join(".armarius/shelves");
                fs::create_dir_all(&shelves).unwrap();
                fs::write(shelves.join(format!("{}.json", shelves::to_read_of(Some(&zoe)))), "{}").unwrap();
            }
            if what == "reader" {
                let readers = library.join(crate::device::shelf::READERS_DIR);
                fs::create_dir_all(&readers).unwrap();
                fs::write(readers.join("kobo-1.json"), format!(r#"{{"key":"kobo-1","person":"{zoe}"}}"#)).unwrap();
            }
            if what != "folder" {
                let _ = fs::remove_dir_all(&folder);
            }
            fs::write(library.join(crate::folder::MARKER_FILE), &marker).unwrap();
            match list {
                Some(list) => fs::write(path(library), list).unwrap(),
                None => fs::remove_file(path(library)).unwrap(),
            }
            opened_again(library);
            let stars = marks::rate(library, data, place.id("Mort"), Some(5.0), NOW, &mut Vec::new()).map(drop).map_err(|e| e.code);
            let said = (named(library, "Zoé").map_err(|e| e.code), stars, follow(library, data).map(drop).map_err(|e| e.code), place.card("Mort").rating);
            (said, is_said(library).unwrap())
        };
        let away = Err("peopleUnreadable");
        for what in ["folder", "shelf", "reader"] {
            assert_eq!(named_by(what, Some(r#"{"version":1,"people":[{"id":"first","name":"Max"}]}"#)), ((Ok(Whose::Nobody), away, away, None), true), "{what}");
            assert_eq!(named_by(what, None).0, (Err("peopleUnreadable"), away, away, None), "{what}, no list");
        }
        // nothing does: the library is one person's, as far as can be known
        assert_eq!(named_by("nothing", Some(r#"{"version":1,"people":[]}"#)).0.0, Ok(Whose::First));
    }

    /// The list lost for good is begun again, when the user says so, with whoever something else names:
    /// their marks are theirs again, and their names those their e-readers say.
    #[test]
    fn a_list_lost_for_good_is_begun_again() {
        let place = place("list-lost", &["Mort"]);
        let (library, data) = (&place.library, &place.data);
        assert_eq!(begin_again(library, true, NOW).unwrap().len(), 1);
        assert!(!path(library).exists(), "nothing was lost: nothing is written");
        change(library, FIRST, &Change { name: Some("Max".into()), ..Default::default() }, NOW).unwrap();
        let (zoe, lea) = (place.person("Zoé"), place.person("Léa"));
        place.sits(Some(&zoe));
        marks::rate(library, data, place.id("Mort"), Some(4.0), NOW, &mut Vec::new()).unwrap();
        let readers = library.join(crate::device::shelf::READERS_DIR);
        fs::create_dir_all(&readers).unwrap();
        for (key, person, owner) in [("kobo-1", zoe.as_str(), "Zoé"), ("kobo-2", FIRST, "Max"), ("kobo-3", "0123456789abcdef", "Léo")] {
            fs::write(readers.join(format!("{key}.json")), format!(r#"{{"key":"{key}","person":"{person}","owner":"{owner}"}}"#)).unwrap();
        }
        assert_eq!(begin_again(library, true, NOW).unwrap(), list(library).unwrap(), "a list that is there stays as it is");
        for lost in [None, Some("{")] {
            match lost {
                None => fs::remove_file(path(library)).unwrap(),
                Some(text) => fs::write(path(library), text).unwrap(),
            }
            opened_again(library);
            assert_eq!(list(library).unwrap_err().code, "peopleUnreadable");
            let mut people: Vec<(String, String)> = begin_again(library, true, NOW).unwrap().into_iter().map(|person| (person.id, person.name)).collect();
            assert_eq!(people.remove(0), (FIRST.to_string(), "Max".to_string()));
            // (nothing says Léa's name: she is given it again)
            let mut expected = [("0123456789abcdef", "Léo"), (&zoe, "Zoé"), (&lea, "")].map(|(id, name)| (id.to_string(), name.to_string()));
            expected.sort();
            assert_eq!(people, expected);
            opened_again(library);
            follow(library, data).unwrap();
            assert_eq!(marks_of(library, &zoe).unwrap().card("mort").rating, Some(4.0));
            assert_eq!((at_window(library, data).unwrap(), place.card("Mort").rating), (Some(zoe.clone()), None));
            change(library, &lea, &Change { name: Some("Léa".into()), ..Default::default() }, NOW).unwrap();
        }
        // someone whose folder comes once the list was begun again is put back by the same gesture, and
        // so is who was removed only when the list does not say it
        let folder = |id: &str| library.join(PEOPLE_DIR).join(id);
        fs::rename(folder(&lea), library.join("aside")).unwrap();
        fs::remove_file(path(library)).unwrap();
        opened_again(library);
        assert!(begin_again(library, true, NOW).unwrap().iter().all(|person| person.id != lea));
        assert_eq!(how_many_left_out(library).unwrap(), 0);
        fs::rename(library.join("aside"), folder(&lea)).unwrap();
        assert_eq!(how_many_left_out(library).unwrap(), 1);
        remove(library, "0123456789abcdef", NOW).unwrap();
        let ids = |people: Vec<Person>| people.into_iter().map(|person| person.id).collect::<BTreeSet<_>>();
        assert_eq!(ids(begin_again(library, true, NOW).unwrap()), BTreeSet::from([FIRST.to_string(), zoe.clone(), lea.clone()]));
        assert_eq!(how_many_left_out(library).unwrap(), 0);
        // (that gesture alone begins no list again: the user was not told that it is lost)
        let there = fs::read(path(library)).unwrap();
        fs::remove_file(path(library)).unwrap();
        opened_again(library);
        assert_eq!(begin_again(library, false, NOW).unwrap_err().code, "peopleUnreadable");
        assert!(!path(library).exists());
        fs::write(path(library), there).unwrap();
        fs::rename(folder(&lea), library.join("aside")).unwrap();
        fs::write(path(library), r#"{"version":1,"people":[{"id":"first","name":"Max"}]}"#).unwrap();
        assert!(begin_again(library, false, NOW).unwrap().iter().any(|person| person.id == zoe));
        // what could not be read is kept beside
        let kept = fs::read_dir(library.join(DIR)).unwrap().flatten().find(|entry| entry.file_name().to_string_lossy().starts_with("people-damaged-")).unwrap();
        assert_eq!(fs::read(kept.path()).unwrap(), b"{");
    }

    /// Two versions of the marks of who is at the window: once the copy is kept, it is what is shown.
    #[test]
    fn marks_kept_from_a_conflict_copy_are_shown_at_once() {
        use crate::folder::found::{Keep, settle};
        let place = place("marks-conflict", &["Mort"]);
        let (library, data) = (&place.library, &place.data);
        let zoe = place.person("Zoé");
        place.sits(Some(&zoe));
        marks::rate(library, data, place.id("Mort"), Some(4.0), NOW, &mut Vec::new()).unwrap();
        let own = marks_path(library, &zoe).unwrap();
        let copy = own.with_file_name("marks (conflicted copy 2026-12-30).json");
        fs::copy(&own, &copy).unwrap();
        marks::rate(library, data, place.id("Mort"), Some(2.0), NOW + 1, &mut Vec::new()).unwrap();
        let named = format!("{PEOPLE_DIR}/{zoe}/marks (conflicted copy 2026-12-30).json");
        let done = settle(library, data, &named, Keep::Copy, &Default::default(), NOW + 2, &|_| Err("no bin".into())).unwrap();
        assert!(done.changed.whole, "the window asks for the books again");
        assert_eq!(index::load(data).unwrap()[0].rating, Some(8));
    }

    /// The list there is another computer's, which does not know who is at the window: what they say is
    /// not the first person's for that. In another library, it is.
    #[test]
    fn a_list_that_does_not_know_who_is_at_the_window_makes_them_nobody_else() {
        let ours = place("other-list", &["Mort"]);
        let zoe = ours.person("Zoé");
        ours.sits(Some(&zoe));
        for list in [r#"{"version":1,"people":[]}"#, r#"{"version":1,"people":[{"id":"0123456789abcdef","name":"Léa"}]}"#] {
            fs::write(path(&ours.library), list).unwrap();
            opened_again(&ours.library);
            assert_eq!(follow(&ours.library, &ours.data).unwrap_err().code, "peopleUnreadable");
            assert_eq!(marks::rate(&ours.library, &ours.data, ours.id("Mort"), Some(4.0), NOW, &mut Vec::new()).unwrap_err().code, "peopleUnreadable");
            assert_eq!(ours.card("Mort").rating, None);
        }
        let other = place("other-library", &["Mort"]);
        other.person("Léa");
        other.sits(Some(&zoe));
        assert_eq!(at_window(&other.library, &other.data).unwrap(), None);
    }

    #[test]
    fn a_name_says_a_person() {
        let place = place("named", &[]);
        let library = &place.library;
        let is = |name: &str| named(library, name).unwrap();
        let of = |person: Option<&str>| of_reader(library, person).unwrap();
        assert_eq!((is("Zoé"), is("")), (Whose::First, Whose::First), "alone, any name is the first's");
        let (zoe, lea) = (place.person("Zoé"), place.person("Léa"));
        assert_eq!(is("max"), Whose::Nobody, "nobody said that it is the first's");
        change(library, FIRST, &Change { name: Some("Max".into()), ..Default::default() }, NOW).unwrap();
        remove(library, &lea, NOW).unwrap();
        for (name, whose) in [("zoe", Whose::Other(zoe.clone())), ("max", Whose::First), ("somebody", Whose::Nobody), ("", Whose::Nobody), ("LEA", Whose::Nobody)] {
            assert_eq!(is(name), whose, "{name}");
        }
        for (person, whose) in
            [(Some(zoe.as_str()), Some(Whose::Other(zoe.clone()))), (Some(FIRST), Some(Whose::First)), (Some(lea.as_str()), Some(Whose::Nobody)), (Some("0123456789abcdef"), None), (None, None)]
        {
            assert_eq!(of(person), whose, "{person:?}");
        }
        // a name given before is still theirs, until someone else takes it
        let call = |id: &str, name: &str| change(library, id, &Change { name: Some(name.into()), ..Default::default() }, NOW).map(drop);
        call(&zoe, "Zélie").unwrap();
        call(FIRST, "Maxence").unwrap();
        for (name, whose) in [("zoe", Whose::Other(zoe.clone())), ("Zélie", Whose::Other(zoe.clone())), ("max", Whose::First)] {
            assert_eq!(is(name), whose, "{name}");
        }
        let new = place.person("Zoé");
        assert_eq!((is("zoe"), is("zelie")), (Whose::Other(new.clone()), Whose::Other(zoe.clone())));
        remove(library, &new, NOW).unwrap();
        remove(library, &zoe, NOW).unwrap();
        assert_eq!((is("zoe"), is("zelie")), (Whose::Nobody, Whose::Nobody));
        fs::write(path(library), "{").unwrap();
        assert_eq!((named(library, "Max").unwrap_err().code, of_reader(library, Some(&zoe)).unwrap_err().code), ("peopleUnreadable", "peopleUnreadable"));
        assert_eq!(of(Some(FIRST)), Some(Whose::First));
    }
}
