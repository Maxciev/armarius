//! Fields of one's own: what the user adds to their books beside what Armarius knows of one (a
//! place bought, a loan, a mood, a number of pages). See docs/OWN-FIELDS.md.
//!
//! The fields are the library's, in one small file (`.armarius/fields.json`) that every computer
//! opening the library reads and writes, as a shelf's file is: read, changed, and written unless
//! another program changed it meanwhile. A field has an identity made once, a name the user can
//! change and a kind that never changes. One removed is marked (`gone`), so that putting two
//! versions of the file together does not bring it back.
//!
//! The values are on the books' cards (`Card::fields`), by the field's identity: a field removed
//! leaves its values there.

use super::card;
use super::find;
use super::lock;
use crate::error::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

const DIR: &str = ".armarius";
pub const FIELDS_FILE: &str = "fields.json";
/// The version of the file's layout. A file of a later one is read as far as it is understood,
/// and never written.
const VERSION: u32 = 1;

/// How many fields a library has at most (those removed not counted).
pub const MOST_FIELDS: usize = 50;
/// The most letters a field's name has.
pub const NAME_LENGTH: usize = 40;
/// The most letters a text has, and each value of a list, and each choice.
pub const TEXT_LENGTH: usize = 2_000;
/// The most values a list has.
pub const LIST_LENGTH: usize = 50;
/// The most values a choice offers.
pub const MOST_CHOICES: usize = 200;

/// How many times a change is made again on a file another program changed under it.
const TRIES: usize = 3;

/// What a field's values are.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Text,
    Number,
    /// A day, `YYYY-MM-DD`.
    Date,
    YesNo,
    /// Several values, as tags are.
    List,
    /// One value among those the user lists.
    Choice,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Text => "text",
            Kind::Number => "number",
            Kind::Date => "date",
            Kind::YesNo => "yesNo",
            Kind::List => "list",
            Kind::Choice => "choice",
        }
    }

    fn of(name: &str) -> Option<Kind> {
        [Kind::Text, Kind::Number, Kind::Date, Kind::YesNo, Kind::List, Kind::Choice].into_iter().find(|kind| kind.name() == name)
    }

    /// Its values are words: found by a word typed anywhere, listed with their counts.
    pub fn is_words(self) -> bool {
        matches!(self, Kind::Text | Kind::List | Kind::Choice)
    }
}

/// A field, as the window has it.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Field {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    /// What a choice offers; absent for the other kinds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub choices: Option<Vec<String>>,
    /// A number shown as stars (calibre's ratings).
    pub stars: bool,
    /// The label of calibre's column it was brought from ("#bought").
    pub calibre: Option<String>,
    pub made: String,
    pub changed: String,
    pub gone: bool,
}

/// A field as the file holds it. Its kind is a word, so that one of a later version, whose kind
/// is not known here, is kept as it is (and not shown).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct KeptField {
    pub id: String,
    pub name: String,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub choices: Option<Vec<String>>,
    pub stars: bool,
    pub calibre: Option<String>,
    pub made: String,
    pub changed: String,
    pub gone: bool,
    /// Anything else found in the file (a later version's): kept as it is.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl KeptField {
    /// The field, unless its kind is not known here.
    fn shown(&self) -> Option<Field> {
        let kind = Kind::of(&self.kind)?;
        Some(Field {
            id: self.id.clone(),
            name: self.name.clone(),
            kind,
            choices: (kind == Kind::Choice).then(|| self.choices.clone().unwrap_or_default()),
            stars: self.stars,
            calibre: self.calibre.clone(),
            made: self.made.clone(),
            changed: self.changed.clone(),
            gone: self.gone,
        })
    }
}

/// The file: the fields in the order they are shown in.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Kept {
    pub version: u32,
    pub fields: Vec<KeptField>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for Kept {
    fn default() -> Self {
        Kept { version: VERSION, fields: Vec::new(), extra: Map::new() }
    }
}

pub fn path(library: &Path) -> PathBuf {
    library.join(DIR).join(FIELDS_FILE)
}

/// The file, and its bytes as they were read (None: there is no file, the library has no field).
fn read_as_is(library: &Path) -> AppResult<(Kept, Option<Vec<u8>>)> {
    let path = path(library);
    let unreadable = |why: String| AppError::new("fieldsUnreadable", format!("{}: {why}", path.display()));
    match fs::read(&path) {
        Ok(bytes) => {
            let kept = serde_json::from_slice(&bytes).map_err(|e| unreadable(e.to_string()))?;
            Ok((kept, Some(bytes)))
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok((Kept::default(), None)),
        Err(e) => Err(unreadable(e.to_string())),
    }
}

/// The library's fields as the file has them, those removed among them.
pub fn read(library: &Path) -> AppResult<Kept> {
    read_as_is(library).map(|(kept, _)| kept)
}

/// The library's fields, in order: those not removed, and whose kind is known here.
pub fn list(library: &Path) -> AppResult<Vec<Field>> {
    read(library).map(|kept| shown(&kept))
}

fn shown(kept: &Kept) -> Vec<Field> {
    kept.fields.iter().filter(|f| !f.gone).filter_map(KeptField::shown).collect()
}

/// Changes the file: one writer at a time inside Armarius, and what another program wrote between
/// the reading and the writing (a sync tool bringing another computer's change) is read again and
/// the change made on it. A file that cannot be read, or of a later version, is left as it is.
fn rewrite<T>(library: &Path, change: impl Fn(&mut Kept) -> AppResult<T>) -> AppResult<(Kept, T)> {
    let _held = lock::hold([lock::fields(library)]);
    let path = path(library);
    for _ in 0..TRIES {
        let (mut kept, seen) = read_as_is(library)?;
        if kept.version > VERSION {
            return Err(AppError::new("newerLibrary", path.display()));
        }
        let before = kept.clone();
        let out = change(&mut kept)?;
        if kept == before {
            return Ok((kept, out));
        }
        fs::create_dir_all(library.join(DIR))?;
        if card::write_json_unless_changed(&path, &kept, seen.as_deref())? {
            told(library, fs::read(&path).ok());
            return Ok((kept, out));
        }
    }
    Err(AppError::new("fieldsChanged", path.display()))
}

// ---------------------------------------------------------------- What changed from outside

/// The file's bytes as this Armarius last wrote them, or last said they changed: what the watching
/// of the folder sees that differs came from elsewhere.
static TOLD: Mutex<Option<HashMap<PathBuf, Option<Vec<u8>>>>> = Mutex::new(None);

fn told(library: &Path, bytes: Option<Vec<u8>>) {
    TOLD.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_default().insert(library.to_path_buf(), bytes);
}

/// Whether the file is another than the one this Armarius wrote or already said: true once for
/// each change that came from outside.
pub fn news(library: &Path) -> bool {
    // (a file Armarius is writing has its new name before `told` is said of it: on a Mac, the time
    // its disk takes. Looked at in between, it would be taken for another's)
    let _held = lock::hold([lock::fields(library)]);
    let bytes = fs::read(path(library)).ok();
    let mut known = TOLD.lock().unwrap_or_else(PoisonError::into_inner);
    let known = known.get_or_insert_default();
    if known.get(library).is_some_and(|told| *told == bytes) {
        return false;
    }
    known.insert(library.to_path_buf(), bytes);
    true
}

// ---------------------------------------------------------------- The fields changed

fn field_id() -> String {
    format!("f-{}", &uuid::Uuid::new_v4().simple().to_string()[..8])
}

/// What a name is asked by in the search box, and what two fields cannot share: its letters and
/// digits, in lower case and without accents.
pub fn key(name: &str) -> String {
    find::person(name)
}

fn clean_name(name: &str) -> AppResult<String> {
    let name: String = name.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(NAME_LENGTH).collect();
    let name = name.trim_end().to_string();
    if name.is_empty() { Err(AppError::new("fieldName", "")) } else { Ok(name) }
}

/// Another field shown has this name (`but` left aside).
fn is_taken(kept: &Kept, name: &str, but: Option<&str>) -> bool {
    kept.fields.iter().any(|f| !f.gone && Some(f.id.as_str()) != but && key(&f.name) == key(name))
}

fn clean_choices(name: &str, choices: &[String]) -> AppResult<Vec<String>> {
    let choices = super::edit::tidy_list(choices);
    if choices.len() > MOST_CHOICES || choices.iter().any(|c| c.chars().count() > TEXT_LENGTH) {
        return Err(AppError::new("fieldBadValue", name));
    }
    Ok(choices)
}

/// One more field is not one too many.
fn room(kept: &Kept) -> AppResult<()> {
    if kept.fields.iter().filter(|f| !f.gone).count() >= MOST_FIELDS { Err(AppError::new("fieldTooMany", MOST_FIELDS)) } else { Ok(()) }
}

/// The field `id`, if it is not removed.
fn at<'a>(kept: &'a mut Kept, id: &str) -> AppResult<&'a mut KeptField> {
    kept.fields.iter_mut().find(|f| f.id == id && !f.gone).ok_or_else(|| AppError::new("fieldNotFound", id))
}

/// A new field, after the others. (`choices` is looked at for a choice alone.)
pub fn create(library: &Path, name: &str, kind: Kind, choices: Option<&[String]>, now: i64) -> AppResult<Vec<Field>> {
    let name = clean_name(name)?;
    let choices = (kind == Kind::Choice).then(|| clean_choices(&name, choices.unwrap_or_default())).transpose()?;
    let id = field_id();
    let (kept, ()) = rewrite(library, |kept| {
        room(kept)?;
        if is_taken(kept, &name, None) {
            return Err(AppError::new("fieldNameTaken", &name));
        }
        let when = card::iso(now);
        kept.fields.push(KeptField { id: id.clone(), name: name.clone(), kind: kind.name().into(), choices: choices.clone(), made: when.clone(), changed: when, ..Default::default() });
        Ok(())
    })?;
    Ok(shown(&kept))
}

/// What can be changed of a field; what is absent stays as it is.
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Change {
    pub name: Option<String>,
    /// What a choice offers. A value no longer offered stays on the books that have it.
    pub choices: Option<Vec<String>>,
    pub stars: Option<bool>,
    /// The field it is put in front of; null, after every other. Absent: it stays where it is.
    #[serde(deserialize_with = "given")]
    pub before: Option<Option<String>>,
}

/// A key given, `null` among what can be given: told apart from a key that is not there.
fn given<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Option<Option<String>>, D::Error> {
    Option::<String>::deserialize(from).map(Some)
}

pub fn change(library: &Path, id: &str, change: &Change, now: i64) -> AppResult<Vec<Field>> {
    let name = change.name.as_deref().map(clean_name).transpose()?;
    let (kept, ()) = rewrite(library, |kept| {
        if let Some(name) = &name
            && is_taken(kept, name, Some(id))
        {
            return Err(AppError::new("fieldNameTaken", name));
        }
        let field = at(kept, id)?;
        let before = field.clone();
        if let Some(name) = &name {
            field.name = name.clone();
        }
        if let Some(choices) = change.choices.as_deref().filter(|_| field.kind == Kind::Choice.name()) {
            field.choices = Some(clean_choices(&field.name, choices)?);
        }
        if let Some(stars) = change.stars.filter(|_| field.kind == Kind::Number.name()) {
            field.stars = stars;
        }
        if *field != before {
            field.changed = card::iso(now);
        }
        if let Some(before) = &change.before
            && before.as_deref() != Some(id)
        {
            if let Some(other) = before.as_deref() {
                at(kept, other)?;
            }
            let was: Vec<String> = kept.fields.iter().map(|f| f.id.clone()).collect();
            let from = kept.fields.iter().position(|f| f.id == id).unwrap_or_default();
            let mut moved = kept.fields.remove(from);
            let to = before.as_deref().and_then(|other| kept.fields.iter().position(|f| f.id == other)).unwrap_or(kept.fields.len());
            moved.changed = if to == from { moved.changed } else { card::iso(now) };
            kept.fields.insert(to, moved);
            debug_assert_eq!(was.len(), kept.fields.len());
        }
        Ok(())
    })?;
    Ok(shown(&kept))
}

/// Removes a field: marked, its values staying on the books' cards. The fields left, and the one
/// removed.
pub fn remove(library: &Path, id: &str, now: i64) -> AppResult<(Vec<Field>, Field)> {
    let (kept, field) = rewrite(library, |kept| {
        let field = at(kept, id)?;
        field.gone = true;
        field.changed = card::iso(now);
        field.shown().ok_or_else(|| AppError::new("fieldNotFound", id))
    })?;
    Ok((shown(&kept), field))
}

/// Removes a field, or brings back one that was removed, for the journal of gestures (`undo.rs`):
/// refused when it is so already, or when another field took its name or its place meanwhile.
pub fn turn(library: &Path, id: &str, present: bool, now: i64) -> AppResult<()> {
    rewrite(library, |kept| {
        let field = kept.fields.iter().find(|f| f.id == id).cloned().ok_or_else(|| AppError::new("fieldNotFound", id))?;
        if field.gone != present {
            return Err(AppError::new("changedSince", &field.name));
        }
        if present {
            room(kept)?;
            if is_taken(kept, &field.name, Some(id)) {
                return Err(AppError::new("fieldNameTaken", &field.name));
            }
        }
        for field in kept.fields.iter_mut().filter(|f| f.id == id) {
            field.gone = !present;
            field.changed = card::iso(now);
        }
        Ok(())
    })
    .map(|_| ())
}

/// A column of calibre's to be made a field (`columns.rs`).
#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    /// calibre's label, with its `#`.
    pub label: String,
    pub name: String,
    pub kind: Kind,
    /// For a choice: what calibre offers, and what its books have.
    pub choices: Vec<String>,
    pub stars: bool,
}

/// The field a column became: its identity, and whether it was made or brought back now.
pub type Became = (String, bool);

/// The fields calibre's columns become, in the order given: the one each became already (a column
/// is never brought twice; a field removed since comes back), else a new one, of calibre's name
/// or, when another field has it, that name and a number. For each, its identity and whether it
/// was made or brought back now. All of them, or none when there would be too many.
pub fn of_columns(library: &Path, columns: &[Column], now: i64) -> AppResult<(Vec<Field>, Vec<Became>)> {
    let ids: Vec<String> = columns.iter().map(|_| field_id()).collect();
    let (kept, made) = rewrite(library, |kept| {
        let mut made = Vec::new();
        for (column, id) in columns.iter().zip(&ids) {
            let when = card::iso(now);
            // (one still shown rather than one removed)
            let there = |gone: bool| kept.fields.iter().position(|f| f.gone == gone && f.kind == column.kind.name() && f.calibre.as_deref() == Some(&column.label));
            let found = there(false).or_else(|| there(true));
            let new = found.is_none_or(|at| kept.fields[at].gone);
            if new {
                room(kept)?;
            }
            let field = match found {
                Some(at) => {
                    let mut field = kept.fields[at].clone();
                    if new {
                        field.name = free_name(kept, &field.name, Some(&field.id));
                        field.gone = false;
                    }
                    if column.kind == Kind::Choice {
                        let mut choices = field.choices.clone().unwrap_or_default();
                        choices.extend(column.choices.iter().filter(|c| !choices.contains(c)).cloned().collect::<Vec<_>>());
                        choices.truncate(MOST_CHOICES);
                        field.choices = Some(choices);
                    }
                    if field != kept.fields[at] {
                        field.changed = when;
                    }
                    kept.fields[at] = field.clone();
                    field
                }
                None => {
                    let name = clean_name(&column.name).or_else(|_| clean_name(column.label.trim_start_matches('#')))?;
                    let choices = (column.kind == Kind::Choice).then(|| column.choices.iter().take(MOST_CHOICES).cloned().collect());
                    let field = KeptField {
                        id: id.clone(),
                        name: free_name(kept, &name, None),
                        kind: column.kind.name().into(),
                        choices,
                        stars: column.stars,
                        calibre: Some(column.label.clone()),
                        made: when.clone(),
                        changed: when,
                        ..Default::default()
                    };
                    kept.fields.push(field.clone());
                    field
                }
            };
            made.push((field.id, new));
        }
        Ok(made)
    })?;
    Ok((shown(&kept), made))
}

/// The name, or the first "name 2", "name 3"… no other field has.
fn free_name(kept: &Kept, name: &str, but: Option<&str>) -> String {
    if !is_taken(kept, name, but) {
        return name.to_string();
    }
    let mut number = 2;
    loop {
        let end = format!(" {number}");
        let begun: String = name.chars().take(NAME_LENGTH - end.len()).collect();
        let tried = format!("{}{end}", begun.trim_end());
        if !is_taken(kept, &tried, but) {
            return tried;
        }
        number += 1;
    }
}

// ---------------------------------------------------------------- Two versions of the file

/// Adds to the library's fields those of another version of the file it does not have: whichever
/// version the user keeps of two (`found.rs`), a field only the other had is still shown, and its
/// values with it. A version that does not read has none to add.
pub fn add_missing(library: &Path, other: &[u8]) -> AppResult<()> {
    let Ok(other) = serde_json::from_slice::<Kept>(other) else { return Ok(()) };
    // (held to the end: `news` in between would find nothing new, and nothing would ask it again)
    let _held = lock::hold([lock::fields(library)]);
    rewrite(library, |kept| {
        for field in &other.fields {
            if kept.fields.iter().any(|f| f.id == field.id) {
                continue;
            }
            let mut field = field.clone();
            if !field.gone {
                field.name = free_name(kept, &field.name, None);
            }
            kept.fields.push(field);
        }
        Ok(())
    })?;
    // (the window did not ask for these: the watching of the folder tells it)
    TOLD.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_default().remove(library);
    Ok(())
}

/// Puts another version of the file (`theirs`) with this one, once `keep` kept this one as it is.
/// False when either is no fields, or of a later version: nothing is written then.
pub(super) fn put_version(library: &Path, theirs: &[u8], keep: impl Fn(&[u8]) -> AppResult<()>) -> AppResult<bool> {
    let Ok(theirs) = serde_json::from_slice::<Kept>(theirs) else { return Ok(false) };
    let _held = lock::hold([lock::fields(library)]);
    for _ in 0..TRIES {
        let (mine, seen) = read_as_is(library)?;
        let Some(seen) = seen.filter(|_| mine.version.max(theirs.version) <= VERSION) else { return Ok(false) };
        let made = merged(&mine, &theirs);
        keep(&seen)?;
        // (`told` is not said: the watching of the folder tells the window)
        if made == mine || card::write_json_unless_changed(&path(library), &made, Some(&seen))? {
            return Ok(true);
        }
    }
    Err(AppError::new("fieldsChanged", path(library).display()))
}

/// Two versions of the file put together (two computers changed it apart): field by field, each
/// as it was changed last, one removed staying removed unless it was changed after. The order is
/// that of the version whose fields changed last; a field it does not have comes after those it
/// has. The same whichever is given first, unless the two dates of a field are the same (then the
/// one removed, else the first given).
pub fn merged(ours: &Kept, theirs: &Kept) -> Kept {
    let last = |kept: &Kept| kept.fields.iter().map(|f| f.changed.clone()).max().unwrap_or_default();
    let (first, second) = if last(theirs) > last(ours) { (theirs, ours) } else { (ours, theirs) };
    let others: HashMap<&str, &KeptField> = second.fields.iter().map(|f| (f.id.as_str(), f)).collect();
    let mut fields: Vec<KeptField> = first
        .fields
        .iter()
        .map(|field| match others.get(field.id.as_str()) {
            Some(other) if other.changed > field.changed || (other.changed == field.changed && other.gone && !field.gone) => (*other).clone(),
            _ => field.clone(),
        })
        .collect();
    let has: HashSet<&str> = first.fields.iter().map(|f| f.id.as_str()).collect();
    fields.extend(second.fields.iter().filter(|f| !has.contains(f.id.as_str())).cloned());
    // (two computers that each made a field of one name: both are kept, the later one numbered)
    for at in 0..fields.len() {
        if fields[at].gone {
            continue;
        }
        let before = Kept { fields: fields[..at].to_vec(), ..Kept::default() };
        fields[at].name = free_name(&before, &fields[at].name.clone(), None);
    }
    let mut extra = second.extra.clone();
    extra.extend(first.extra.clone());
    Kept { version: ours.version.max(theirs.version), fields, extra }
}

// ---------------------------------------------------------------- The values

/// The fields' values a card has or is given, by the field's identity.
pub type Values = Map<String, Value>;

/// The name under which a card dates a field's value and says where it comes from
/// (`Card::changed`, `Card::sources`).
pub fn on_card(id: &str) -> String {
    format!("{CARD_KEY}.{id}")
}

/// The key of a card that holds the fields' values.
pub const CARD_KEY: &str = "fields";

/// A value as a card keeps it, from one typed or brought: None empties the field. An error naming
/// the field when the value is not one of its kind, or is too long.
pub fn clean_value(field: &Field, value: &Value) -> AppResult<Option<Value>> {
    let bad = || AppError::new("fieldBadValue", &field.name);
    let text = |raw: &str| if raw.chars().count() > TEXT_LENGTH { Err(bad()) } else { Ok(Value::from(raw)) };
    Ok(match (field.kind, value) {
        (_, Value::Null) => None,
        (Kind::Text, Value::String(raw)) => {
            let raw = raw.replace("\r\n", "\n");
            let raw = raw.trim();
            if raw.is_empty() { None } else { Some(text(raw)?) }
        }
        (Kind::Number, Value::Number(raw)) => {
            let number = raw.as_f64().filter(|n| n.is_finite()).ok_or_else(bad)?;
            if field.stars && !(0.0..=5.0).contains(&number) {
                return Err(bad());
            }
            Some(number_value(number))
        }
        (Kind::Date, Value::String(raw)) => super::edit::tidy_date(&Some(raw.clone())).map_err(|_| bad())?.map(Value::from),
        (Kind::YesNo, Value::Bool(yes)) => Some(Value::Bool(*yes)),
        (Kind::List, Value::Array(raw)) => {
            let raw: Vec<String> = raw.iter().map(|v| v.as_str().map(str::to_string).ok_or_else(bad)).collect::<AppResult<_>>()?;
            let values = super::edit::tidy_list(&raw);
            if values.len() > LIST_LENGTH {
                return Err(bad());
            }
            let values: Vec<Value> = values.iter().map(|v| text(v)).collect::<AppResult<_>>()?;
            (!values.is_empty()).then_some(Value::Array(values))
        }
        (Kind::Choice, Value::String(raw)) => {
            let raw = super::edit::tidy_text(raw);
            if raw.is_empty() {
                None
            } else if field.choices.as_ref().is_some_and(|choices| choices.contains(&raw)) {
                Some(Value::from(raw))
            } else {
                return Err(bad());
            }
        }
        _ => return Err(bad()),
    })
}

/// A number as a card writes it: a whole one without its ".0", so that 3 and 3.0 are one value,
/// and of fifteen digits at most. (A sixteenth or a seventeenth, left by a sum, is not always read
/// back from the file as it was written: the card would seem changed since, and Ctrl+Z refused.)
pub fn number_value(number: f64) -> Value {
    let number = format!("{number:.14e}").parse().unwrap_or(number);
    #[allow(clippy::cast_possible_truncation)]
    if number.fract() == 0.0 && number.abs() < 9e15 { Value::from(number as i64) } else { Value::from(number) }
}

/// Two values are the same: a number whichever way it is written.
pub fn same_value(a: Option<&Value>, b: Option<&Value>) -> bool {
    match (a, b) {
        (Some(Value::Number(a)), Some(Value::Number(b))) => a.as_f64() == b.as_f64(),
        (a, b) => a.filter(|v| !v.is_null()) == b.filter(|v| !v.is_null()),
    }
}

/// The values given to a book or to several, as they are written: each of a field the library has
/// (`fieldNotFound` else) and of its kind (`fieldBadValue`). One `there` already is kept as it is,
/// whatever its field accepts now (a choice no longer offered, a text brought from elsewhere). A
/// field removed meanwhile by another computer takes its value all the same: it stays on the card,
/// as those it had.
pub fn checked(library: &Path, given: &BTreeMap<String, Option<Value>>, there: Option<&Values>) -> AppResult<BTreeMap<String, Option<Value>>> {
    if given.is_empty() {
        return Ok(BTreeMap::new());
    }
    let kept = read(library)?;
    given
        .iter()
        .map(|(id, value)| {
            if let Some(value) = value
                && there.is_some_and(|there| same_value(there.get(id), Some(value)))
            {
                return Ok((id.clone(), Some(value.clone())));
            }
            let field = kept.fields.iter().find(|f| f.id == *id).and_then(KeptField::shown).ok_or_else(|| AppError::new("fieldNotFound", id))?;
            Ok((id.clone(), clean_value(&field, value.as_ref().unwrap_or(&Value::Null))?))
        })
        .collect()
}

/// Puts these values on a card (None empties a field); the names (`on_card`) of those that changed.
pub fn put(on: &mut Values, given: &BTreeMap<String, Option<Value>>) -> Vec<String> {
    let mut changed = Vec::new();
    for (id, value) in given {
        if same_value(on.get(id), value.as_ref()) {
            continue;
        }
        match value {
            Some(value) => on.insert(id.clone(), value.clone()),
            None => on.remove(id),
        };
        changed.push(on_card(id));
    }
    changed
}

/// A card's keys with each field of one's own as one of them, under the name the card dates it by
/// (`on_card`), so that two versions of a card are compared and put together field by field
/// (`found.rs`, `merge.rs`), not all of one's own at once.
pub fn apart(mut card: Map<String, Value>) -> Map<String, Value> {
    match card.remove(CARD_KEY) {
        Some(Value::Object(own)) => card.extend(own.into_iter().map(|(id, value)| (on_card(&id), value))),
        Some(other) => drop(card.insert(CARD_KEY.into(), other)),
        None => {}
    }
    card
}

/// The card's keys again, from what `apart` made of them.
pub fn together(card: Map<String, Value>) -> Map<String, Value> {
    let (mut out, mut own) = (Map::new(), Map::new());
    for (name, value) in card {
        match name.strip_prefix(CARD_KEY).and_then(|rest| rest.strip_prefix('.')) {
            Some(id) => drop(own.insert(id.to_string(), value)),
            None => drop(out.insert(name, value)),
        }
    }
    if !own.is_empty() {
        out.insert(CARD_KEY.into(), Value::Object(own));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn tmp(name: &str) -> PathBuf {
        let tmp = std::env::temp_dir().join(format!("armarius-fields-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        tmp
    }

    fn names(fields: &[Field]) -> Vec<&str> {
        fields.iter().map(|f| f.name.as_str()).collect()
    }

    #[test]
    fn fields_are_made_changed_moved_and_removed() {
        let library = tmp("made");
        assert!(list(&library).unwrap().is_empty());
        assert!(!path(&library).exists(), "asking writes nothing");
        create(&library, "  Bought   at ", Kind::Text, None, 100).unwrap();
        create(&library, "Pages", Kind::Number, Some(&["ignored".into()]), 100).unwrap();
        let all = create(&library, "Mood", Kind::Choice, Some(&["Sad".into(), " Sad ".into(), "Happy".into(), "".into()]), 100).unwrap();
        assert_eq!(names(&all), ["Bought at", "Pages", "Mood"]);
        assert!(all[0].id.len() == 10 && all[0].id.starts_with("f-") && all[0].id[2..].chars().all(|c| c.is_ascii_hexdigit()), "{}", all[0].id);
        assert_eq!((all[1].choices.clone(), all[2].choices.clone()), (None, Some(vec!["Sad".to_string(), "Happy".to_string()])));

        // a name is taken whatever its accents, its capitals and its spaces: the search box tells
        // fields apart by their letters alone
        for taken in ["bought at", "Bôughtat", "BOUGHT-AT"] {
            assert_eq!(create(&library, taken, Kind::Date, None, 0).unwrap_err().code, "fieldNameTaken", "{taken}");
        }
        assert_eq!(create(&library, "  ", Kind::Date, None, 0).unwrap_err().code, "fieldName");
        let (bought, pages, mood) = (all[0].id.clone(), all[1].id.clone(), all[2].id.clone());

        // changed: what is absent stays; its own name written otherwise is not taken
        let all = change(&library, &bought, &Change { name: Some("BOUGHT AT".into()), ..Default::default() }, 200).unwrap();
        assert_eq!((all[0].name.as_str(), all[0].changed.as_str(), all[1].changed.as_str()), ("BOUGHT AT", "1970-01-01T00:03:20Z", "1970-01-01T00:01:40Z"));
        assert_eq!(change(&library, &bought, &Change { name: Some("pages".into()), ..Default::default() }, 200).unwrap_err().code, "fieldNameTaken");
        let all = change(&library, &mood, &Change { choices: Some(vec!["Calm".into()]), stars: Some(true), ..Default::default() }, 200).unwrap();
        assert_eq!((all[2].choices.clone(), all[2].stars), (Some(vec!["Calm".to_string()]), false));
        assert!(change(&library, &pages, &Change { stars: Some(true), ..Default::default() }, 200).unwrap()[1].stars);

        // moved in front of another, or after every other
        let to = |before: Value| serde_json::from_value::<Change>(json!({ "before": before })).unwrap();
        assert_eq!(names(&change(&library, &mood, &to(json!(bought)), 300).unwrap()), ["Mood", "BOUGHT AT", "Pages"]);
        assert_eq!(names(&change(&library, &mood, &to(Value::Null), 300).unwrap()), ["BOUGHT AT", "Pages", "Mood"]);
        assert_eq!(names(&change(&library, &mood, &to(json!(mood)), 300).unwrap()), ["BOUGHT AT", "Pages", "Mood"]);
        assert_eq!(change(&library, &mood, &to(json!("f-nothing")), 300).unwrap_err().code, "fieldNotFound");
        assert!(serde_json::from_value::<Change>(json!({ "name": "x" })).unwrap().before.is_none());

        // removed: marked in the file, its name free again; it comes back only while that name is
        let (left, gone) = remove(&library, &pages, 400).unwrap();
        assert_eq!((names(&left), gone.name.as_str(), gone.gone), (vec!["BOUGHT AT", "Mood"], "Pages", true));
        assert!(read(&library).unwrap().fields.iter().any(|f| f.id == pages && f.gone));
        for error in [remove(&library, &pages, 400).unwrap_err(), change(&library, &pages, &Change::default(), 400).unwrap_err()] {
            assert_eq!(error.code, "fieldNotFound");
        }
        turn(&library, &pages, true, 500).unwrap();
        assert_eq!(turn(&library, &pages, true, 500).unwrap_err().code, "changedSince");
        turn(&library, &pages, false, 500).unwrap();
        create(&library, "Pages", Kind::Number, None, 600).unwrap();
        assert_eq!(turn(&library, &pages, true, 700).unwrap_err().code, "fieldNameTaken");

        // fifty at most, those removed not counted
        for n in list(&library).unwrap().len()..MOST_FIELDS {
            create(&library, &format!("Field {n}"), Kind::Text, None, 0).unwrap();
        }
        assert_eq!(create(&library, "One more", Kind::Text, None, 0).unwrap_err().code, "fieldTooMany");
        let _ = fs::remove_dir_all(&library);
    }

    #[test]
    fn what_a_later_version_wrote_is_kept() {
        let library = tmp("later");
        fs::create_dir_all(library.join(DIR)).unwrap();
        let written = json!({ "version": 1, "shared": true, "fields": [
            { "id": "f-00000001", "name": "Bought", "kind": "text", "stars": false, "calibre": null, "made": "a", "changed": "a", "gone": false, "colour": "green" },
            { "id": "f-00000002", "name": "Seen from", "kind": "place", "changed": "a" },
        ] });
        fs::write(path(&library), written.to_string()).unwrap();
        // a kind not known here is not shown, and not lost
        assert_eq!(names(&list(&library).unwrap()), ["Bought"]);
        create(&library, "Pages", Kind::Number, None, 100).unwrap();
        let raw: Value = serde_json::from_slice(&fs::read(path(&library)).unwrap()).unwrap();
        assert_eq!((&raw["shared"], &raw["fields"][0]["colour"], &raw["fields"][1]["kind"], &raw["fields"][2]["name"]), (&json!(true), &json!("green"), &json!("place"), &json!("Pages")));

        // a file of a later layout, or one that cannot be read, is never written over
        for (bytes, code) in [(r#"{"version": 2, "fields": []}"#, "newerLibrary"), (r#"{"version": 1, "fie"#, "fieldsUnreadable")] {
            fs::write(path(&library), bytes).unwrap();
            assert_eq!(create(&library, "Mood", Kind::Text, None, 0).unwrap_err().code, code);
            assert_eq!(fs::read(path(&library)).unwrap(), bytes.as_bytes());
        }
        let _ = fs::remove_dir_all(&library);
    }

    #[test]
    fn a_file_another_computer_changed_meanwhile_keeps_both_changes() {
        let library = tmp("crossed");
        create(&library, "Bought", Kind::Text, None, 100).unwrap();
        let tries = std::cell::Cell::new(0);
        let (kept, ()) = rewrite(&library, |kept| {
            tries.set(tries.get() + 1);
            if tries.get() == 1 {
                let mut theirs = kept.clone();
                theirs.fields.push(KeptField { id: "f-0000000a".into(), name: "Lent".into(), kind: "yesNo".into(), ..Default::default() });
                fs::write(path(&library), serde_json::to_vec(&theirs).unwrap()).unwrap();
            }
            kept.fields[0].name = "Bought at".into();
            Ok(())
        })
        .unwrap();
        assert_eq!((tries.get(), names(&shown(&kept))), (2, vec!["Bought at", "Lent"]));
        assert_eq!(names(&list(&library).unwrap()), ["Bought at", "Lent"]);

        // what this Armarius wrote is no news; what came from elsewhere is, once
        assert!(!news(&library));
        fs::write(path(&library), r#"{"version":1,"fields":[]}"#).unwrap();
        assert_eq!((news(&library), news(&library)), (true, false));
        let _ = fs::remove_dir_all(&library);
    }

    /// The new file has its name a moment before Armarius notes that it wrote it (a Mac first waits
    /// for its disk): the watching of the folder that looks then waits for the writer.
    #[test]
    fn a_change_armarius_is_still_writing_is_no_news() {
        let library = tmp("writing");
        create(&library, "Bought", Kind::Text, None, 100).unwrap();
        let (send, looked) = std::sync::mpsc::channel();
        std::thread::scope(|s| {
            let writing = lock::hold([lock::fields(&library)]);
            fs::write(path(&library), r#"{"version":1,"fields":[]}"#).unwrap();
            let library = &library;
            s.spawn(move || send.send(news(library)));
            let early = looked.recv_timeout(std::time::Duration::from_millis(300));
            told(library, fs::read(path(library)).ok());
            drop(writing);
            assert!(early.is_err(), "answered while the file was being written: {early:?}");
            assert_eq!(looked.recv(), Ok(false));
        });
        let _ = fs::remove_dir_all(&library);
    }

    #[test]
    fn two_versions_are_put_together_field_by_field() {
        let field = |id: &str, name: &str, changed: &str, gone: bool| KeptField { id: id.into(), name: name.into(), kind: "text".into(), changed: changed.into(), gone, ..Default::default() };
        let version = |fields: Vec<KeptField>| Kept { fields, ..Default::default() };
        let said = |kept: &Kept| kept.fields.iter().map(|f| (f.id.clone(), f.name.clone(), f.gone)).collect::<Vec<_>>();
        let ours = version(vec![field("a", "Bought at", "2026-02", false), field("b", "Lent", "2026-01", false), field("c", "Mood", "2026-01", false), field("d", "Ours", "2026-01", false)]);
        let theirs = version(vec![field("c", "Mood", "2026-04", true), field("a", "Bought", "2026-01", false), field("b", "Lent to", "2026-03", false), field("e", "Theirs", "2026-01", false)]);
        let expected =
            [("c", "Mood", true), ("a", "Bought at", false), ("b", "Lent to", false), ("e", "Theirs", false), ("d", "Ours", false)].map(|(id, name, gone)| (id.to_string(), name.to_string(), gone));
        for (one, other) in [(&ours, &theirs), (&theirs, &ours)] {
            assert_eq!(said(&merged(one, other)), expected);
        }
        assert_eq!(merged(&ours, &ours), ours);

        // a field removed here and left alone there stays removed; one changed after comes back
        let removed = version(vec![field("a", "Bought", "2026-02", true)]);
        assert!(merged(&removed, &version(vec![field("a", "Bought", "2026-01", false)])).fields[0].gone);
        assert!(!merged(&removed, &version(vec![field("a", "Bought", "2026-03", false)])).fields[0].gone);
        // the same name given on two computers: both kept, told apart
        let both = merged(&version(vec![field("a", "Lent", "2026-01", false)]), &version(vec![field("b", "lent", "2026-01", false)]));
        assert_eq!(both.fields.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["Lent", "lent 2"]);
        // what neither knows is kept, of both
        let mut one = version(vec![]);
        one.extra.insert("one".into(), json!(1));
        let mut other = version(vec![]);
        other.extra.insert("two".into(), json!(2));
        assert_eq!(merged(&one, &other).extra.len(), 2);
    }

    #[test]
    fn a_value_is_of_its_fields_kind() {
        let library = tmp("values");
        let kinds = [("Text", Kind::Text), ("Number", Kind::Number), ("Date", Kind::Date), ("Yes", Kind::YesNo), ("List", Kind::List), ("Choice", Kind::Choice)];
        for (name, kind) in kinds {
            create(&library, name, kind, Some(&["Sad".into()]), 0).unwrap();
        }
        let all = list(&library).unwrap();
        let clean = |at: usize, value: Value| clean_value(&all[at], &value).map_err(|e| (e.code, e.detail));
        assert_eq!(clean(0, json!("  Paris,\r\nrue X ")), Ok(Some(json!("Paris,\nrue X"))));
        assert_eq!(clean(1, json!(3.0)), Ok(Some(json!(3))));
        assert_eq!(clean(1, json!(2.5)), Ok(Some(json!(2.5))));
        assert_eq!(clean(2, json!("2026-11")), Ok(Some(json!("2026-11-01"))));
        assert_eq!(clean(3, json!(false)), Ok(Some(json!(false))));
        assert_eq!(clean(4, json!([" a ", "b", "a", ""])), Ok(Some(json!(["a", "b"]))));
        assert_eq!(clean(5, json!("Sad")), Ok(Some(json!("Sad"))));
        for (at, empty) in [(0, json!("  ")), (1, Value::Null), (2, json!("")), (4, json!([])), (5, json!(""))] {
            assert_eq!(clean(at, empty), Ok(None));
        }
        let long = "é".repeat(TEXT_LENGTH + 1);
        let many: Vec<String> = (0..=LIST_LENGTH).map(|n| n.to_string()).collect();
        for (at, bad) in [(0, json!(1)), (0, json!(long)), (1, json!("3")), (2, json!("yesterday")), (3, json!("yes")), (4, json!("a")), (4, json!([1])), (4, json!(many)), (5, json!("Happy"))] {
            assert_eq!(clean(at, bad).unwrap_err(), ("fieldBadValue", all[at].name.clone()));
        }

        // a value the card has already is not refused, whatever the field accepts now
        let choice = &all[5].id;
        let given = BTreeMap::from([(choice.clone(), Some(json!("Happy")))]);
        assert_eq!(checked(&library, &given, None).unwrap_err().code, "fieldBadValue");
        let there: Values = Map::from_iter([(choice.clone(), json!("Happy"))]);
        assert_eq!(checked(&library, &given, Some(&there)).unwrap(), given);
        assert_eq!(checked(&library, &BTreeMap::from([("f-nothing".into(), None)]), None).unwrap_err().code, "fieldNotFound");
        let _ = fs::remove_dir_all(&library);
    }
}
