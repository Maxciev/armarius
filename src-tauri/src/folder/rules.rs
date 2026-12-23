//! The user's own rules for "To organize", kept with the library (`.armarius/rules.json`), so that
//! every computer sharing the folder organizes by them: a series' other names, and the tags never
//! replaced. Each batch reads them when it is made; no card changes until a batch is written.
//!
//! An assistant proposes a rule and writes none: what it proposes waits in Armarius's data folder
//! (`rules-waiting.json`), not in the library, until the user keeps it or drops it.
//!
//! What the file holds that this version does not know stays in it.

use super::{card, lock, read_marker};
use crate::error::{AppError, AppResult};
use crate::sorting::proposal::{plain, reason};
use crate::titles::norm;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

const RULES_FILE: &str = ".armarius/rules.json";
const WAITING_FILE: &str = "rules-waiting.json";
const NAME: usize = 200;
const TAG: usize = 60;
/// The most rules of a kind, and the most waiting for the user's word.
const MOST: usize = 2_000;
const MOST_WAITING: usize = 200;
/// How many times a change is made again on a file another program changed under it.
const TRIES: usize = 3;

/// The rules, as the window and the engine have them.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Rules {
    /// A series' name as a source or a book spells it → the name the user keeps.
    pub series_aliases: BTreeMap<String, String>,
    /// Tags a proposal never leaves out.
    pub tags_protected: Vec<String>,
    /// The sagas whose order the user kept (a batch of `sorting::order` written), by their names:
    /// no source numbers their books any more.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub sagas: BTreeMap<String, Saga>,
}

/// The order kept of a saga.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Saga {
    /// What its numbers are: `published`, `story` or `listed`.
    pub numbers: String,
    /// What the assistant that proposed it said it read.
    pub read: Vec<String>,
}

/// The file: the rules, and whatever else it holds (a newer version's), kept as it is.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
struct Kept {
    #[serde(flatten)]
    rules: Rules,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

/// One rule an assistant proposes.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Rule {
    /// `from` is another name of the series `to`.
    SeriesAlias {
        from: String,
        to: String,
    },
    TagProtected {
        tag: String,
    },
}

/// A rule that waits for the user's word.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Waiting {
    pub id: String,
    pub rule: Rule,
    /// Why, in the assistant's own words.
    #[serde(default)]
    pub reason: String,
    /// The library it was proposed for (its marker's id): another library does not show it.
    #[serde(default)]
    pub library: String,
}

/// What an assistant proposes in one call.
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct RulesProposed {
    pub series_aliases: BTreeMap<String, String>,
    pub tags_protected: Vec<String>,
    pub reason: Option<String>,
}

fn path(library: &Path) -> PathBuf {
    library.join(RULES_FILE)
}

/// The file and its bytes; none when there is no file. A file that cannot be read as rules is an
/// error, never "no rules": they would be written over at the next change. So is a library that is
/// not there (a drive unplugged), whose folder would be made again for the rules alone.
fn read_as_is(library: &Path) -> AppResult<(Kept, Option<Vec<u8>>)> {
    library_id(library)?;
    let bytes = match fs::read(path(library)) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Default::default()),
        Err(e) => return Err(e.into()),
    };
    let kept = serde_json::from_slice(&bytes).map_err(|e| AppError::io(format!("{}: {e}", path(library).display())))?;
    Ok((kept, Some(bytes)))
}

pub fn read(library: &Path) -> AppResult<Rules> {
    read_as_is(library).map(|(kept, _)| kept.rules)
}

/// The rules for a batch: a file that cannot be read is noted in the journal of faults, and the
/// batch made without them. Half an hour of asking the sources is not lost for it.
pub fn for_a_batch(library: &Path) -> Rules {
    read(library).unwrap_or_else(|error| {
        crate::faults::note_error("rules", &error);
        Rules::default()
    })
}

/// The rules for a book decided again at the user's or an assistant's asking: with a library that is
/// not there, it is not decided without them.
pub fn for_a_book(library: &Path) -> AppResult<Rules> {
    library_id(library)?;
    Ok(for_a_batch(library))
}

/// The rules changed by `change`: one writer at a time, and a file another program changed in the
/// meantime (a sync tool) read again and changed again.
fn rewrite(library: &Path, change: impl Fn(&mut Rules)) -> AppResult<Rules> {
    let _held = lock::hold([lock::rules(library)]);
    for _ in 0..TRIES {
        let (mut kept, seen) = read_as_is(library)?;
        let before = kept.rules.clone();
        change(&mut kept.rules);
        kept.rules = tidy(&kept.rules)?;
        if kept.rules == before {
            return Ok(before);
        }
        if let Some(dir) = path(library).parent() {
            fs::create_dir_all(dir)?;
        }
        if card::write_json_unless_changed(&path(library), &kept, seen.as_deref())? {
            return Ok(kept.rules);
        }
    }
    Err(AppError::io(format!("{}: changed by another program", path(library).display())))
}

fn within(field: &str, text: &str, most: usize) -> AppResult<()> {
    match text.chars().count() {
        n if n > most => Err(AppError::new("proposalRefused", format!("{field}: {n} characters, {most} at most"))),
        _ => Ok(()),
    }
}

/// The rules made plain: the empty ones, those that rename a series to its own name and the doubles
/// left out. The name one rule keeps is not another name in the next.
fn tidy(rules: &Rules) -> AppResult<Rules> {
    let mut out = Rules::default();
    for (from, to) in &rules.series_aliases {
        let (from, to) = (plain(from), plain(to));
        if !from.is_empty() && !to.is_empty() && from != to {
            within("seriesAliases", &from, NAME)?;
            within("seriesAliases", &to, NAME)?;
            out.series_aliases.insert(from, to);
        }
    }
    if let Some(from) = out.series_aliases.keys().find(|from| out.series_aliases.values().any(|to| to == *from)) {
        return Err(AppError::new("proposalRefused", format!("seriesAliases: \"{from}\" is the name another rule keeps")));
    }
    for tag in rules.tags_protected.iter().map(|tag| plain(tag)).filter(|tag| !tag.is_empty()) {
        within("tagsProtected", &tag, TAG)?;
        if !out.tags_protected.contains(&tag) {
            out.tags_protected.push(tag);
        }
    }
    for (name, saga) in &rules.sagas {
        let name = plain(name);
        if !name.is_empty() {
            within("sagas", &name, NAME)?;
            out.sagas.insert(name, saga.clone());
        }
    }
    for (field, count) in [("seriesAliases", out.series_aliases.len()), ("tagsProtected", out.tags_protected.len()), ("sagas", out.sagas.len())] {
        if count > MOST {
            return Err(AppError::new("proposalRefused", format!("{field}: {count} rules, {MOST} at most")));
        }
    }
    Ok(out)
}

/// The rules as the user has them now, in place of those there were.
pub fn set(library: &Path, rules: &Rules) -> AppResult<Rules> {
    rewrite(library, |kept| *kept = rules.clone())
}

/// Keeps the order of a saga, or with none forgets it, unless `only` says no of the one there is.
/// Returns the one there was.
pub fn keep_saga(library: &Path, name: &str, saga: Option<&Saga>, only: impl Fn(Option<&Saga>) -> bool) -> AppResult<Option<Saga>> {
    let before = std::cell::RefCell::new(None);
    rewrite(library, |rules| {
        let there = rules.sagas.iter().find(|(kept, _)| norm(kept) == norm(name)).map(|(kept, saga)| (kept.clone(), saga.clone()));
        if only(there.as_ref().map(|(_, saga)| saga)) {
            if let Some((kept, _)) = &there {
                rules.sagas.remove(kept);
            }
            if let Some(saga) = saga {
                rules.sagas.insert(name.to_string(), saga.clone());
            }
        }
        *before.borrow_mut() = there.map(|(_, saga)| saga);
    })?;
    Ok(before.into_inner())
}

/// One more name for a series. The rules that kept the name now set aside follow to the new one, so
/// that no name is sent to another that is itself sent elsewhere.
fn name_series(aliases: &mut BTreeMap<String, String>, from: &str, to: &str) {
    aliases.remove(to);
    for kept in aliases.values_mut().filter(|kept| *kept == from) {
        *kept = to.to_string();
    }
    aliases.insert(from.to_string(), to.to_string());
}

// ---------------------------------------------------------------- Waiting for the user's word

fn waiting_file(data: &Path) -> PathBuf {
    data.join(WAITING_FILE)
}

/// Every library's (a damaged file is no rule waiting: an assistant can propose them again).
fn all_waiting(data: &Path) -> Vec<Waiting> {
    fs::read(waiting_file(data)).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

pub(crate) fn library_id(library: &Path) -> AppResult<String> {
    read_marker(library).map(|marker| marker.id).ok_or_else(|| AppError::new("libraryUnreachable", library.display()))
}

/// The library's rules, and the file of those that wait, which every library shares.
fn both(library: &Path) -> lock::Held {
    lock::hold([lock::rules(library), WAITING_FILE.to_string()])
}

/// The rules proposed for this library that the user has not answered yet, the oldest first.
pub fn waiting(library: &Path, data: &Path) -> AppResult<Vec<Waiting>> {
    let id = library_id(library)?;
    Ok(all_waiting(data).into_iter().filter(|w| w.library == id).collect())
}

/// Puts the rules an assistant proposes with those that wait. A rule already kept, or already
/// waiting, is not asked twice. Nothing is written in the library.
pub fn propose(library: &Path, data: &Path, proposed: &RulesProposed) -> AppResult<Vec<Waiting>> {
    let id = library_id(library)?;
    let asked = tidy(&Rules { series_aliases: proposed.series_aliases.clone(), tags_protected: proposed.tags_protected.clone(), ..Default::default() })?;
    let why = reason(proposed.reason.as_deref().unwrap_or(""));
    let _held = both(library);
    let kept = read(library)?;
    let mut all = all_waiting(data);
    let aliases = asked.series_aliases.into_iter().filter(|(from, to)| kept.series_aliases.get(from) != Some(to)).map(|(from, to)| Rule::SeriesAlias { from, to });
    let tags = asked.tags_protected.into_iter().filter(|tag| !kept.tags_protected.contains(tag)).map(|tag| Rule::TagProtected { tag });
    let before = all.len();
    for rule in aliases.chain(tags) {
        if !all.iter().any(|w| w.library == id && w.rule == rule) {
            all.push(Waiting { id: uuid::Uuid::new_v4().to_string(), rule, reason: why.clone(), library: id.clone() });
        }
    }
    let mine: Vec<Waiting> = all.iter().filter(|w| w.library == id).cloned().collect();
    if all.len() > before {
        if mine.len() > MOST_WAITING {
            return Err(AppError::new("proposalRefused", format!("rules: {MOST_WAITING} wait for the user's word at most")));
        }
        card::write_json(&waiting_file(data), &all)?;
    }
    Ok(mine)
}

/// The user's word on a rule that waits: kept, it is one of the library's; dropped, it is
/// forgotten. The rules as they are after.
pub fn settle(library: &Path, data: &Path, id: &str, keep: bool) -> AppResult<Rules> {
    let of = library_id(library)?;
    let _held = both(library);
    let mut all = all_waiting(data);
    let at = all.iter().position(|w| w.library == of && w.id == id).ok_or_else(|| AppError::new("notFound", id))?;
    let answered = all.remove(at);
    // (the rule first: cut between the two, it waits still, and keeping it again changes nothing)
    let rules = if keep {
        rewrite(library, |rules| match &answered.rule {
            Rule::SeriesAlias { from, to } => name_series(&mut rules.series_aliases, from, to),
            Rule::TagProtected { tag } => rules.tags_protected.push(tag.clone()),
        })?
    } else {
        read(library)?
    };
    card::write_json(&waiting_file(data), &all)?;
    Ok(rules)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn folders(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let tmp = std::env::temp_dir().join(format!("armarius-rules-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let (library, data) = (tmp.join("library"), tmp.join("data"));
        crate::folder::ensure_marker(&library, 0).unwrap();
        fs::create_dir_all(&data).unwrap();
        (tmp, library, data)
    }

    fn aliases(of: &[(&str, &str)]) -> BTreeMap<String, String> {
        of.iter().map(|(from, to)| (from.to_string(), to.to_string())).collect()
    }

    fn file(library: &Path) -> Value {
        serde_json::from_slice(&fs::read(path(library)).unwrap()).unwrap()
    }

    #[test]
    fn the_rules_are_kept_with_the_library_and_what_is_not_known_stays() {
        let (tmp, library, _) = folders("kept");
        assert_eq!(read(&library).unwrap(), Rules::default());
        // nothing to keep, no file made
        set(&library, &Rules::default()).unwrap();
        assert!(!path(&library).exists());

        let mine = Rules {
            series_aliases: aliases(&[(" The  Discworld ", "Discworld"), ("Same", "Same"), ("", "x")]),
            tags_protected: vec!["To keep".into(), " ".into(), "To keep".into()],
            ..Default::default()
        };
        let kept = set(&library, &mine).unwrap();
        assert_eq!(kept, Rules { series_aliases: aliases(&[("The Discworld", "Discworld")]), tags_protected: vec!["To keep".into()], ..Default::default() });
        assert_eq!(read(&library).unwrap(), kept);

        // what a later version keeps in the same file is left there
        let shelves = json!({ "Pern": { "color": "green" } });
        let mut later = file(&library);
        later["shelves"] = shelves.clone();
        fs::write(path(&library), later.to_string()).unwrap();
        set(&library, &Rules { tags_protected: vec!["Another".into()], ..Default::default() }).unwrap();
        assert_eq!(file(&library), json!({ "seriesAliases": {}, "tagsProtected": ["Another"], "shelves": shelves }));

        // the order of a saga, kept beside the rest, then forgotten by whoever sends the rules without it
        let story = Saga { numbers: "story".into(), read: vec!["ISFDB".into()] };
        assert_eq!(keep_saga(&library, "Pern", Some(&story), |_| true).unwrap(), None);
        assert_eq!(file(&library)["sagas"], json!({ "Pern": { "numbers": "story", "read": ["ISFDB"] } }));
        let published = Saga { numbers: "published".into(), read: vec![] };
        assert_eq!(keep_saga(&library, "PERN", Some(&published), |_| true).unwrap(), Some(story.clone()));
        assert_eq!(read(&library).unwrap().sagas, BTreeMap::from([("PERN".to_string(), published.clone())]));
        // one another order took the place of is not taken away with the first
        assert_eq!(keep_saga(&library, "Pern", None, |there| there == Some(&story)).unwrap(), Some(published));
        assert_eq!((read(&library).unwrap().sagas.len(), read(&library).unwrap().tags_protected.len()), (1, 1));
        set(&library, &Rules { tags_protected: vec!["Another".into()], ..Default::default() }).unwrap();
        assert_eq!(file(&library), json!({ "seriesAliases": {}, "tagsProtected": ["Another"], "shelves": shelves }));

        // a library that is not there has no rules to read, and none is made for them
        let gone = tmp.join("unplugged");
        assert_eq!((set(&gone, &mine).unwrap_err().code, for_a_book(&gone).unwrap_err().code), ("libraryUnreachable", "libraryUnreachable"));
        assert!(!gone.exists());

        // two names that send to each other are refused, and nothing is written
        let round = Rules { series_aliases: aliases(&[("A", "B"), ("B", "A")]), ..Default::default() };
        assert_eq!(set(&library, &round).unwrap_err().code, "proposalRefused");
        assert_eq!(read(&library).unwrap().tags_protected, vec!["Another"]);

        // a file that is not rules is not taken for none, nor written over; a batch goes on without
        fs::write(path(&library), "{ half").unwrap();
        assert_eq!((read(&library).unwrap_err().code, set(&library, &mine).unwrap_err().code), ("io", "io"));
        assert_eq!(fs::read(path(&library)).unwrap(), b"{ half");
        assert_eq!(for_a_batch(&library), Rules::default());
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_rule_proposed_waits_outside_the_library_for_the_users_word() {
        let (tmp, library, data) = folders("waiting");
        set(&library, &Rules { tags_protected: vec!["Mine".into()], ..Default::default() }).unwrap();
        let before = fs::read(path(&library)).unwrap();
        let proposed =
            RulesProposed { series_aliases: aliases(&[("The Discworld", "Discworld")]), tags_protected: vec!["Mine".into(), "Signed".into()], reason: Some("Two spellings\nof one series.".into()) };
        let waits = propose(&library, &data, &proposed).unwrap();
        // the tag kept already is not asked; said again, nothing waits twice
        let expected = vec![Rule::SeriesAlias { from: "The Discworld".into(), to: "Discworld".into() }, Rule::TagProtected { tag: "Signed".into() }];
        assert_eq!(waits.iter().map(|w| w.rule.clone()).collect::<Vec<_>>(), expected);
        assert_eq!(propose(&library, &data, &proposed).unwrap(), waits);
        assert_eq!(waiting(&library, &data).unwrap(), waits);
        assert_eq!(serde_json::to_value(&waits[0].rule).unwrap(), json!({ "kind": "seriesAlias", "from": "The Discworld", "to": "Discworld" }));
        assert_eq!(waits[0].reason, "Two spellings of one series.");
        assert_eq!(fs::read(path(&library)).unwrap(), before, "a rule proposed was written in the library");

        // another library of the same computer is not asked about it
        let other = tmp.join("other");
        crate::folder::ensure_marker(&other, 0).unwrap();
        assert_eq!(waiting(&other, &data).unwrap(), vec![]);
        assert_eq!(settle(&other, &data, &waits[0].id, true).unwrap_err().code, "notFound");

        // kept, it is a rule; dropped, it is forgotten; answered, it waits no more
        let rules = settle(&library, &data, &waits[0].id, true).unwrap();
        assert_eq!(rules, Rules { series_aliases: aliases(&[("The Discworld", "Discworld")]), tags_protected: vec!["Mine".into()], ..Default::default() });
        assert_eq!(settle(&library, &data, &waits[1].id, false).unwrap(), rules);
        assert_eq!((waiting(&library, &data).unwrap(), read(&library).unwrap()), (vec![], rules));
        assert_eq!(settle(&library, &data, &waits[0].id, true).unwrap_err().code, "notFound");

        // a second word on the same series: the first name follows it, no name sends to a name sent
        let again = RulesProposed { series_aliases: aliases(&[("Discworld", "Les Annales du Disque-monde")]), ..Default::default() };
        let waits = propose(&library, &data, &again).unwrap();
        let rules = settle(&library, &data, &waits[0].id, true).unwrap();
        assert_eq!(rules.series_aliases, aliases(&[("Discworld", "Les Annales du Disque-monde"), ("The Discworld", "Les Annales du Disque-monde")]));
        let _ = fs::remove_dir_all(&tmp);
    }
}
