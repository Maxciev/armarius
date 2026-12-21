//! Review batches: a set of books with the engine's proposals, and the user's choices book by book.
//!
//! For now a batch is opened from a folder prepared by the reference Python scripts (`cand/` with
//! the sources' findings, `overrides.json` with the decisions taken book by book). The batch and
//! the choices are kept in Armarius's data folder (`sorting/<id>/`); the batch's own folder is
//! only read. Nothing here writes to a library: `folder::apply` does, for validated books.

use super::evidence::{Evidence, read_overrides};
use super::{Batch, SortConfig, TagsConfig, arbitrate_batch};
use crate::error::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// What the user decided for one book.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct BookChoice {
    /// "pending", "validated", "skipped", or "applied" once written into the library.
    pub status: String,
    /// Proposed changes the user refused (field names: title, authors, series, cycle, pubdate,
    /// comments, tags, languages).
    pub refused: Vec<String>,
    /// Chosen cover key, "current" to keep the current one, None for the recommended one.
    pub cover: Option<String>,
    /// Title picked when the book was published under several titles.
    pub title: Option<String>,
    /// Other covers (their keys) to keep next to the book, in reserve.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reserve: Vec<String>,
    /// The user agreed to let the book's own cover go when another one replaces it. Without that
    /// word the cover replaced is kept in reserve: no cover is ever lost unasked.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub drop_current: bool,
    /// Values the user typed in place of the proposal's ("My choice"), field by field.
    #[serde(default, skip_serializing_if = "OwnValues::is_empty")]
    pub own: OwnValues,
    /// When the choices were written into the library (seconds since 1970).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub applied_at: Option<i64>,
    /// The entry of the book's `history/` that writing them made, which undoing them takes back;
    /// "" when writing them made none. Absent for a batch written before this was noted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub history: Option<String>,
}

/// Values the user typed on the review page instead of taking the current or the proposed one.
/// A field set here is written as typed, whatever the proposal says.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct OwnValues {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub authors: Option<Vec<String>>,
    /// A name left empty means no series.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub series: Option<OwnSeries>,
    /// A name left empty means no cycle.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cycle: Option<OwnSeries>,
    /// "1987", "1987-11" or "1987-11-12".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pubdate: Option<String>,
    /// The book's whole list of tags (an empty one takes them all away).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    /// The summary, as simple HTML paragraphs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comments: Option<String>,
    /// The book's languages (codes as the cards hold them), the main one first.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub languages: Option<Vec<String>>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct OwnSeries {
    pub name: String,
    pub index: Option<f64>,
}

impl OwnValues {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ReviewBatch {
    pub id: String,
    pub name: String,
    /// Folder the batch was read from.
    pub source: String,
    pub opened_at: i64,
    pub batch: Batch,
    pub choices: BTreeMap<i64, BookChoice>,
    /// True when the books' numbers are the library's own (a batch made in the app); false when
    /// they are calibre's (a batch prepared by the scripts).
    #[serde(default)]
    pub library_ids: bool,
    /// For a batch made in the app: the number each book has in this batch → the id in its card.
    /// A book is found again by its card, whatever number the index gives it by then (the index
    /// can be built again, and the folder be another library's). Empty for a batch made before
    /// this was noted, and for one prepared by the scripts (calibre's number is in the card).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub cards: BTreeMap<i64, String>,
    /// For a batch made in the app, as sent to the interface: the number each book has in this
    /// batch → its number in the library now. A book that is no longer there has none. Worked
    /// out each time the batch is opened (`folder::apply::placed`), never read from the file.
    #[serde(default, skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub in_library: Option<BTreeMap<i64, i64>>,
    /// What went wrong while the sources were asked (a key refused, a source that did not
    /// answer): shown above the batch, because results are missing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<super::Message>,
    /// How long asking the sources took, book by book.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub timings: BTreeMap<i64, Timing>,
}

/// How long the sources took for one book: in all, and source by source, in seconds.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Timing {
    pub seconds: f64,
    pub sources: Vec<(String, f64)>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BatchSummary {
    pub id: String,
    pub name: String,
    pub source: String,
    pub opened_at: i64,
    pub books: usize,
    pub validated: usize,
    /// Books whose choices are written into the library.
    pub applied: usize,
    pub flagged: usize,
}

fn root(data: &Path) -> PathBuf {
    data.join("sorting")
}

/// A batch's folder, from the name the window gives back: never a path outside the batches' folder
/// (session 75b; the review of 2026-12-21 read `data/outside-batch/batch.json` by `../outside-batch`).
/// A batch is named by `slug`, then a number: letters of any script, digits and dashes, nothing else.
fn batch_dir(data: &Path, id: &str) -> AppResult<PathBuf> {
    if id.is_empty() || id.chars().count() > 200 || !id.chars().all(|c| c.is_alphanumeric() || c == '-') {
        return Err(AppError::new("notFound", id));
    }
    Ok(root(data).join(id))
}

fn batch_file(data: &Path, id: &str) -> AppResult<PathBuf> {
    Ok(batch_dir(data, id)?.join("batch.json"))
}

fn choices_file(data: &Path, id: &str) -> AppResult<PathBuf> {
    Ok(batch_dir(data, id)?.join("choices.json"))
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> AppResult<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    // on the disk before it takes its name: these are the choices the user made, book by book
    crate::durable::write(path, &serde_json::to_vec(value).map_err(|e| AppError::new("internal", e))?)?;
    Ok(())
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Option<T> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

/// Folder name → identifier usable as a folder name.
fn slug(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_alphanumeric() || c == '-' { c.to_ascii_lowercase() } else { '-' }).collect();
    let s = s.trim_matches('-').to_string();
    if s.is_empty() { "batch".into() } else { s }
}

/// The scripts' tag settings, read from `librarian_config.json` next to the batch folder.
/// Only the `tags` block is read: that file also holds personal keys.
fn scripts_config(folder: &Path) -> SortConfig {
    let tags = folder
        .parent()
        .map(|p| p.join("librarian_config.json"))
        .and_then(|p| read_json::<serde_json::Value>(&p))
        .and_then(|v| v.get("tags").cloned())
        .filter(|t| t.as_object().is_some_and(|o| !o.is_empty()))
        .map(|t| TagsConfig {
            replace: t.get("mode").and_then(|m| m.as_str()) == Some("replace"),
            protected: t.get("protected").and_then(|p| serde_json::from_value(p.clone()).ok()).unwrap_or_default(),
        });
    SortConfig { tags, ..Default::default() }
}

/// Reads a batch prepared by the reference scripts and arbitrates it. Choices already made for a
/// batch of the same folder are kept.
pub fn open_scripts_batch(data: &Path, folder: &Path, now: i64) -> AppResult<ReviewBatch> {
    let cand = folder.join("cand");
    if !cand.is_dir() {
        return Err(AppError::new("notABatch", folder.display()));
    }
    let mut evidence: Vec<Evidence> = Vec::new();
    for entry in fs::read_dir(&cand)? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "json") {
            let text = fs::read(&path)?;
            let e: Evidence = serde_json::from_slice(&text).map_err(|e| AppError::new("badBatchFile", format!("{}: {e}", path.display())))?;
            evidence.push(e);
        }
    }
    if evidence.is_empty() {
        return Err(AppError::new("notABatch", folder.display()));
    }
    evidence.sort_by_key(|e| e.id);
    let overrides = read_json::<serde_json::Value>(&folder.join("overrides.json")).map(read_overrides).unwrap_or_default();
    let batch = arbitrate_batch(&evidence, &overrides, &scripts_config(folder));
    let name = folder.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let source = folder.display().to_string();
    // same folder opened again: same identifier, choices kept
    let existing = list(data).into_iter().find(|b| b.source == source);
    let id = match &existing {
        Some(b) => b.id.clone(),
        None => {
            let base = slug(&name);
            let mut id = base.clone();
            let mut n = 2;
            while root(data).join(&id).exists() {
                id = format!("{base}-{n}");
                n += 1;
            }
            id
        }
    };
    let mut choices: BTreeMap<i64, BookChoice> = read_json(&choices_file(data, &id)?).unwrap_or_default();
    choices.retain(|book, _| batch.books.iter().any(|b| b.id == *book));
    let review = ReviewBatch { id: id.clone(), name, source, opened_at: now, batch, choices, ..Default::default() };
    write_json(&batch_file(data, &id)?, &ReviewBatch { choices: BTreeMap::new(), ..review.clone() })?;
    Ok(review)
}

/// A new identifier for a batch of this name, not used yet.
pub fn new_id(data: &Path, name: &str) -> String {
    let base = slug(name);
    let mut id = base.clone();
    let mut n = 2;
    while root(data).join(&id).exists() {
        id = format!("{base}-{n}");
        n += 1;
    }
    id
}

/// Where the sources' answers of a batch made in the app are kept.
pub fn cand_dir(data: &Path, id: &str) -> PathBuf {
    root(data).join(id).join("cand")
}

/// What the user should know about a book's collection: a key the service refused, a service
/// that did not answer. "Nothing found" is not a failure and is not reported.
pub(crate) fn source_warnings(found: &serde_json::Value) -> Vec<super::Message> {
    let mut out = Vec::new();
    for (key, name) in [("gbooks", "Google Books"), ("hardcover", "Hardcover"), ("ol", "Open Library"), ("wiki", "Wikipedia"), ("bnf", "BnF")] {
        let Some(error) = found[key]["error"].as_str() else { continue };
        let code = if ["HTTP 400", "HTTP 401", "HTTP 403"].iter().any(|refused| error.starts_with(refused)) && (key == "gbooks" || key == "hardcover") {
            "sourceKeyRefused"
        } else if error.starts_with("HTTP 429") {
            "sourceBusy"
        } else if error.starts_with("HTTP") || error.contains("timed out") || error.contains("timeout") {
            "sourceFailed"
        } else {
            continue;
        };
        out.push(super::Message::new(code).with("source", name));
    }
    out
}

/// Makes the batch of what the sources answered for books of the library (`cand_dir`).
/// Tags found in the sources are proposed in addition to the book's own, never in their place.
pub fn create_collected(data: &Path, id: &str, name: &str, now: i64) -> AppResult<ReviewBatch> {
    let mut evidence: Vec<Evidence> = Vec::new();
    let mut warnings: Vec<super::Message> = Vec::new();
    let mut timings: BTreeMap<i64, Timing> = BTreeMap::new();
    let mut cards: BTreeMap<i64, String> = BTreeMap::new();
    for entry in fs::read_dir(cand_dir(data, id))? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "json") {
            let bytes = fs::read(&path)?;
            let e: Evidence = serde_json::from_slice(&bytes).map_err(|e| AppError::new("badBatchFile", format!("{}: {e}", path.display())))?;
            let book = e.id;
            evidence.push(e);
            if let Ok(raw) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                if let Ok(timing) = serde_json::from_value::<Timing>(raw["timing"].clone()) {
                    timings.insert(book, timing);
                }
                if let Some(card) = raw["card"].as_str().filter(|card| !card.is_empty()) {
                    cards.insert(book, card.to_string());
                }
                for warning in source_warnings(&raw) {
                    if !warnings.contains(&warning) {
                        warnings.push(warning);
                    }
                }
            }
        }
    }
    if evidence.is_empty() {
        return Err(AppError::new("nothingCollected", name));
    }
    evidence.sort_by_key(|e| e.id);
    let today = crate::folder::card::iso(now)[..10].to_string();
    let config = SortConfig { tags: Some(TagsConfig { replace: false, protected: Vec::new() }), own_rules: true, today: Some(today), ..Default::default() };
    let batch = arbitrate_batch(&evidence, &Default::default(), &config);
    let review = ReviewBatch {
        id: id.to_string(),
        name: name.to_string(),
        source: String::new(),
        opened_at: now,
        batch,
        choices: BTreeMap::new(),
        library_ids: true,
        cards,
        in_library: None,
        warnings,
        timings,
    };
    write_json(&batch_file(data, id)?, &review)?;
    Ok(review)
}

pub fn load(data: &Path, id: &str) -> AppResult<ReviewBatch> {
    let mut b: ReviewBatch = read_json(&batch_file(data, id)?).ok_or_else(|| AppError::new("notFound", id))?;
    b.choices = read_json(&choices_file(data, id)?).unwrap_or_default();
    Ok(b)
}

pub fn list(data: &Path) -> Vec<BatchSummary> {
    let Ok(dirs) = fs::read_dir(root(data)) else { return vec![] };
    let mut out: Vec<BatchSummary> = dirs
        .filter_map(|d| d.ok())
        .filter_map(|d| {
            let id = d.file_name().to_string_lossy().to_string();
            let b = load(data, &id).ok()?;
            Some(BatchSummary {
                validated: b.choices.values().filter(|c| c.status == "validated").count(),
                applied: b.choices.values().filter(|c| c.status == "applied").count(),
                flagged: b.batch.books.iter().filter(|d| !d.flags.is_empty()).count(),
                books: b.batch.books.len(),
                id,
                name: b.name,
                source: b.source,
                opened_at: b.opened_at,
            })
        })
        .collect();
    out.sort_by_key(|b| std::cmp::Reverse(b.opened_at));
    out
}

/// Records the user's choice for one book.
pub fn set_choice(data: &Path, id: &str, book: i64, choice: BookChoice) -> AppResult<()> {
    let b = load(data, id)?;
    if !b.batch.books.iter().any(|d| d.id == book) {
        return Err(AppError::new("notFound", book));
    }
    let mut choices = b.choices;
    choices.insert(book, choice);
    write_json(&choices_file(data, id)?, &choices)
}

/// The number a batch gives the book whose card has this id; none when the batch does not hold
/// that book. A batch that did not note its books' cards (made before it did, or prepared by
/// the scripts) knows a book by the number it has in the library, `number`.
pub fn number_in(data: &Path, id: &str, card: Option<&str>, number: i64) -> Option<i64> {
    let cards = read_json::<ReviewBatch>(&batch_file(data, id).ok()?).map(|b| b.cards).unwrap_or_default();
    if cards.is_empty() {
        return Some(number);
    }
    cards.iter().find(|(_, noted)| Some(noted.as_str()) == card).map(|(n, _)| *n)
}

/// The book's cover was just made from the cover chosen in this batch (found online, then
/// enlarged): the choice becomes "the book's own cover", so that writing the batch leaves it.
pub fn keep_current_cover(data: &Path, id: &str, book: i64) -> AppResult<()> {
    let b = load(data, id)?;
    let mut choice = b.choices.get(&book).cloned().unwrap_or_default();
    if choice.status == "applied" {
        return Ok(());
    }
    if choice.status.is_empty() {
        choice.status = "pending".into();
    }
    choice.cover = Some("current".into());
    set_choice(data, id, book, choice)
}

/// Forgets a batch (its proposals and choices); the batch's own folder is untouched.
pub fn remove(data: &Path, id: &str) -> AppResult<()> {
    let dir = batch_dir(data, id)?;
    if dir.exists() {
        fs::remove_dir_all(dir)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_a_batch_and_keeps_choices() {
        let tmp = std::env::temp_dir().join(format!("armarius-review-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let folder = tmp.join("work-test");
        fs::create_dir_all(folder.join("cand")).unwrap();
        fs::write(folder.join("cand/7.json"), r#"{"id": 7, "current": {"id": 7, "title": "Mort [4]", "authors": ["Terry Pratchett"], "pubdate": "1988-02-01", "comments_len": 600, "path": "x"}}"#)
            .unwrap();
        let data = tmp.join("data");
        let b = open_scripts_batch(&data, &folder, 1).unwrap();
        assert_eq!(b.id, "work-test");
        assert_eq!(b.batch.books[0].proposed.title, "Mort");
        set_choice(&data, &b.id, 7, BookChoice { status: "validated".into(), ..Default::default() }).unwrap();
        let again = open_scripts_batch(&data, &folder, 2).unwrap();
        assert_eq!(again.id, "work-test");
        assert_eq!(again.choices[&7].status, "validated");
        assert_eq!(list(&data)[0].validated, 1);

        // a cover found online was made the book's own and enlarged: the choice follows, and
        // what else was chosen stays
        set_choice(&data, &b.id, 7, BookChoice { status: "validated".into(), cover: Some("apple:1".into()), refused: vec!["tags".into()], ..Default::default() }).unwrap();
        keep_current_cover(&data, &b.id, 7).unwrap();
        let kept = load(&data, &b.id).unwrap().choices[&7].clone();
        assert_eq!((kept.status.as_str(), kept.cover.as_deref(), kept.refused.len()), ("validated", Some("current"), 1));
        // (a book already written into the library is left alone)
        set_choice(&data, &b.id, 7, BookChoice { status: "applied".into(), cover: Some("apple:1".into()), ..Default::default() }).unwrap();
        keep_current_cover(&data, &b.id, 7).unwrap();
        assert_eq!(load(&data, &b.id).unwrap().choices[&7].cover.as_deref(), Some("apple:1"));
        set_choice(&data, &b.id, 7, BookChoice { status: "validated".into(), ..Default::default() }).unwrap();

        remove(&data, "work-test").unwrap();
        assert!(list(&data).is_empty());
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_batch_knows_its_books_by_their_cards() {
        let tmp = std::env::temp_dir().join(format!("armarius-review-cards-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let data = tmp.join("data");
        let noted = ReviewBatch { id: "noted".into(), library_ids: true, cards: BTreeMap::from([(7, "card-mort".to_string())]), in_library: Some(BTreeMap::from([(7, 12)])), ..Default::default() };
        write_json(&batch_file(&data, "noted").unwrap(), &noted).unwrap();
        write_json(&batch_file(&data, "number-only").unwrap(), &ReviewBatch { id: "number-only".into(), library_ids: true, ..Default::default() }).unwrap();

        // the book the library now calls 12 is the batch's 7
        assert_eq!(number_in(&data, "noted", Some("card-mort"), 12), Some(7));
        // another book has no number in this batch, whatever its number in the library
        assert_eq!(number_in(&data, "noted", Some("card-other"), 7), None);
        assert_eq!(number_in(&data, "noted", None, 7), None);
        // a batch that noted no card only has the library's number to go by
        assert_eq!(number_in(&data, "number-only", Some("card-mort"), 12), Some(12));

        // the cards are kept with the batch; where its books are now is worked out each time
        let kept = load(&data, "noted").unwrap();
        assert_eq!((kept.cards.get(&7).map(String::as_str), kept.in_library), (Some("card-mort"), None));
        let _ = fs::remove_dir_all(&tmp);
    }

    // The review of 2026-12-21 (session 73) gave `sort_batch` the name `../outside-batch` and was
    // answered with a batch read from the data folder itself; `set_choice` wrote there the same way.
    #[test]
    fn a_batch_is_named_inside_the_batches_folder() {
        let tmp = std::env::temp_dir().join(format!("armarius-review-names-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let data = tmp.join("data");
        let book = crate::sorting::Decision { id: 1, ..Default::default() };
        let outside = ReviewBatch { id: "outside".into(), batch: Batch { books: vec![book.clone()], ..Default::default() }, ..Default::default() };
        let outside_file = data.join("outside-batch").join("batch.json");
        fs::create_dir_all(outside_file.parent().unwrap()).unwrap();
        fs::write(&outside_file, serde_json::to_vec(&outside).unwrap()).unwrap();

        for id in ["../outside-batch", "..\\outside-batch", "sorting/../../outside-batch", "..", ".", "", "a/b", "a\\b", "C:\\outside-batch", "x.json"] {
            assert_eq!(load(&data, id).map(|b| b.id).map_err(|e| e.code), Err("notFound"), "{id}");
            assert_eq!(set_choice(&data, id, 1, BookChoice::default()).map_err(|e| e.code), Err("notFound"), "{id}");
            assert_eq!(number_in(&data, id, None, 1), None, "{id}");
            assert_eq!(remove(&data, id).map_err(|e| e.code), Err("notFound"), "{id}");
        }
        assert!(!data.join("outside-batch").join("choices.json").exists());
        assert!(outside_file.exists());

        // the names Armarius gives batches are still read, whatever the letters of their folder
        for name in ["Été 2026", "Ночь", "Death", "work-test"] {
            let id = new_id(&data, name);
            let mine = ReviewBatch { id: id.clone(), batch: Batch { books: vec![book.clone()], ..Default::default() }, ..Default::default() };
            write_json(&root(&data).join(&id).join("batch.json"), &mine).unwrap();
            set_choice(&data, &id, 1, BookChoice { status: "validated".into(), ..Default::default() }).unwrap();
            assert_eq!(load(&data, &id).unwrap().choices[&1].status, "validated", "{id}");
            assert_eq!(number_in(&data, &id, None, 1), Some(1));
            remove(&data, &id).unwrap();
        }
        let _ = fs::remove_dir_all(&tmp);
    }
}
