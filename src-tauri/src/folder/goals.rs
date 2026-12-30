//! The goals of reading its user set themselves (READING-LIFE.md, decision 9): books a year, minutes
//! a week, pages a week, each or none. Kept with the library:
//!
//! ```text
//! <library>/.armarius/goals.json
//! { "version": 1, "goals": { "first": { "booksAYear": 24, "minutesAWeek": null, "pagesAWeek": 150, "changed": "…" } } }
//! ```
//!
//! by person: `first` is the library's first, another is named by their identity (`people.rs`). Every computer may write the file, as `fields.json`: what another wrote in the
//! meantime is read again, and what is not known here is kept.

use super::people::FIRST;
use super::{card, lock};
use crate::error::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

const DIR: &str = ".armarius";
pub(super) const GOALS_FILE: &str = "goals.json";
const VERSION: u32 = 1;
const TRIES: usize = 3;
/// More is a slip of the keyboard: there are 10,080 minutes in a week.
const MOST: f64 = 99_999.0;

/// The goals, as the window has them.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Goals {
    pub books_a_year: Option<f64>,
    pub minutes_a_week: Option<f64>,
    pub pages_a_week: Option<f64>,
}

/// One person's, as the file holds them.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Kept {
    books_a_year: Option<Value>,
    minutes_a_week: Option<Value>,
    pages_a_week: Option<Value>,
    changed: String,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct File {
    version: u32,
    goals: BTreeMap<String, Kept>,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

impl Default for File {
    fn default() -> Self {
        File { version: VERSION, goals: BTreeMap::new(), extra: Map::new() }
    }
}

/// A goal is a whole number, one at least; anything else is none.
fn goal(number: Option<f64>) -> Option<f64> {
    number.filter(|n| n.is_finite()).map(|n| n.round().min(MOST)).filter(|n| *n >= 1.0)
}

fn path(library: &Path) -> PathBuf {
    library.join(DIR).join(GOALS_FILE)
}

fn read(library: &Path) -> AppResult<(File, Option<Vec<u8>>)> {
    let path = path(library);
    let unreadable = |why: String| AppError::new("goalsUnreadable", format!("{}: {why}", path.display()));
    match fs::read(&path) {
        Ok(bytes) => Ok((serde_json::from_slice(&bytes).map_err(|e| unreadable(e.to_string()))?, Some(bytes))),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok((File::default(), None)),
        Err(e) => Err(unreadable(e.to_string())),
    }
}

fn shown(file: &File, person: Option<&str>) -> Goals {
    let Some(kept) = file.goals.get(person.unwrap_or(FIRST)) else { return Goals::default() };
    let of = |value: &Option<Value>| goal(value.as_ref().and_then(Value::as_f64));
    Goals { books_a_year: of(&kept.books_a_year), minutes_a_week: of(&kept.minutes_a_week), pages_a_week: of(&kept.pages_a_week) }
}

/// The goals this person set (None: the library's first); none when the library has no such file.
pub fn get_of(library: &Path, person: Option<&str>) -> AppResult<Goals> {
    read(library).map(|(file, _)| shown(&file, person))
}

/// Sets this person's goals, in place of those there were. A file that cannot be read, or of a later version,
/// is left as it is.
pub fn set_of(library: &Path, person: Option<&str>, goals: Goals, now: i64) -> AppResult<Goals> {
    let _held = lock::hold([lock::goals(library)]);
    let path = path(library);
    for _ in 0..TRIES {
        let (mut file, seen) = read(library)?;
        if file.version > VERSION {
            return Err(AppError::new("newerLibrary", path.display()));
        }
        let wanted = Goals { books_a_year: goal(goals.books_a_year), minutes_a_week: goal(goals.minutes_a_week), pages_a_week: goal(goals.pages_a_week) };
        if shown(&file, person) == wanted {
            return Ok(wanted);
        }
        let kept = file.goals.entry(person.unwrap_or(FIRST).into()).or_default();
        let value = |goal: Option<f64>| goal.map(super::fields::number_value);
        (kept.books_a_year, kept.minutes_a_week, kept.pages_a_week) = (value(wanted.books_a_year), value(wanted.minutes_a_week), value(wanted.pages_a_week));
        kept.changed = card::iso(now);
        fs::create_dir_all(library.join(DIR))?;
        if card::write_json_unless_changed(&path, &file, seen.as_deref())? {
            return Ok(wanted);
        }
    }
    Err(AppError::new("goalsChanged", path.display()))
}

/// Puts another version of the file (`theirs`) with this one, once `keep` kept this one as it is.
/// False when either is no goals, or of a later version: nothing is written then.
pub(super) fn put_version(library: &Path, theirs: &[u8], keep: impl Fn(&[u8]) -> AppResult<()>) -> AppResult<bool> {
    let _held = lock::hold([lock::goals(library)]);
    let path = path(library);
    let Ok(theirs) = serde_json::from_slice::<File>(theirs) else { return Ok(false) };
    for _ in 0..TRIES {
        let (mine, seen) = read(library)?;
        let Some(seen) = seen.filter(|_| mine.version.max(theirs.version) <= VERSION) else { return Ok(false) };
        let made = merged(&mine, &theirs);
        keep(&seen)?;
        if made == mine || card::write_json_unless_changed(&path, &made, Some(&seen))? {
            return Ok(true);
        }
    }
    Err(AppError::new("goalsChanged", path.display()))
}

/// Two versions of the file made one: each person's goals from the one that changed them last
/// (EVERYWHERE.md, decision 2). The same whichever is given first.
fn merged(mine: &File, theirs: &File) -> File {
    let mut out = mine.clone();
    out.version = mine.version.max(theirs.version);
    for (key, value) in &theirs.extra {
        out.extra.entry(key.clone()).or_insert_with(|| value.clone());
    }
    for (person, their_goals) in &theirs.goals {
        let kept = out.goals.entry(person.clone()).or_insert_with(|| their_goals.clone());
        // (of two of the same second, the same one on both computers)
        let order = |goals: &Kept| (goals.changed.clone(), serde_json::to_string(goals).unwrap_or_default());
        if order(their_goals) > order(kept) {
            *kept = their_goals.clone();
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folder::ensure_marker;

    fn get(library: &Path) -> AppResult<Goals> {
        get_of(library, None)
    }

    fn set(library: &Path, goals: Goals, now: i64) -> AppResult<Goals> {
        set_of(library, None, goals, now)
    }

    fn shown(file: &File) -> Goals {
        super::shown(file, None)
    }

    fn library(name: &str) -> PathBuf {
        let library = std::env::temp_dir().join(format!("armarius-goals-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&library);
        ensure_marker(&library, 0).unwrap();
        library
    }

    #[test]
    fn goals_are_set_and_taken_away() {
        let library = library("set");
        assert_eq!(get(&library).unwrap(), Goals::default());
        assert_eq!(set(&library, Goals::default(), 1).unwrap(), Goals::default());
        assert!(!path(&library).exists(), "no goal, no file");

        // zero, less than one, and what is no number are no goal
        let asked = Goals { books_a_year: Some(24.0), minutes_a_week: Some(0.0), pages_a_week: Some(f64::NAN) };
        let set24 = Goals { books_a_year: Some(24.0), ..Default::default() };
        assert_eq!(set(&library, asked, 1_795_429_800).unwrap(), set24);
        let text = fs::read_to_string(path(&library)).unwrap();
        assert!(text.contains("\"booksAYear\": 24,") && text.contains("\"minutesAWeek\": null") && text.contains("2026-11-23"), "{text}");

        // what a later version, or another person's Armarius, wrote is kept
        fs::write(path(&library), text.replace("\"first\": {", "\"p-2\": { \"booksAYear\": 5, \"changed\": \"x\" }, \"first\": { \"streak\": true,")).unwrap();
        assert_eq!(set(&library, Goals { pages_a_week: Some(150.0), ..Default::default() }, 1_795_429_900).unwrap().books_a_year, None);
        let text = fs::read_to_string(path(&library)).unwrap();
        assert!(text.contains("p-2") && text.contains("streak") && text.contains("\"pagesAWeek\": 150"), "{text}");
        let _ = fs::remove_dir_all(&library);
    }

    #[test]
    fn a_file_not_understood_is_left_as_it_is() {
        let library = library("left");
        fs::create_dir_all(library.join(DIR)).unwrap();
        for (text, code) in [("{ \"version\": 1, \"goals\"", "goalsUnreadable"), ("{ \"version\": 2, \"goals\": {} }", "newerLibrary")] {
            fs::write(path(&library), text).unwrap();
            assert_eq!(set(&library, Goals { books_a_year: Some(3.0), ..Default::default() }, 1).unwrap_err().code, code);
            assert_eq!(fs::read_to_string(path(&library)).unwrap(), text);
        }
        let _ = fs::remove_dir_all(&library);
    }

    #[test]
    fn two_versions_are_put_together() {
        let file = |text: &str| serde_json::from_str::<File>(text).unwrap();
        let here = file(r#"{"version":1,"goals":{"first":{"booksAYear":24,"changed":"2026-12-28T10:00:00Z"},"p-2":{"booksAYear":5,"changed":"2026-12-28T10:00:00Z"}}}"#);
        let there =
            file(r#"{"version":1,"later":1,"goals":{"first":{"booksAYear":30,"changed":"2026-12-29T10:00:00Z"},"p-2":{"booksAYear":4,"changed":"2026-12-01T10:00:00Z"},"p-3":{"pagesAWeek":9}}}"#);
        let made = merged(&here, &there);
        assert_eq!(shown(&made).books_a_year, Some(30.0));
        assert_eq!((made.goals["p-2"].books_a_year.clone(), made.goals.len(), made.extra.len()), (Some(5.into()), 3, 1));
        assert_eq!(merged(&there, &here), made, "the same on both computers");
    }
}
