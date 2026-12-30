//! Review batches: a set of books with the engine's proposals, and the user's choices book by book.
//!
//! For now a batch is opened from a folder prepared by the reference Python scripts (`cand/` with
//! the sources' findings, `overrides.json` with the decisions taken book by book). The batch and
//! the choices are kept in Armarius's data folder (`sorting/<id>/`); the batch's own folder is
//! only read. Nothing here writes to a library: `folder::apply` does, for validated books.

use super::evidence::{Evidence, Override, read_overrides};
use super::order::{self, Order};
use super::proposal::{self, Proposal};
use super::{Batch, Decision, ListPlace, SortConfig, TagsConfig, arbitrate, arbitrate_batch};
use crate::error::{AppError, AppResult};
use crate::folder::lock;
use crate::folder::rules::Rules;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

/// What the user decided for one book.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct BookChoice {
    /// "pending", "validated", "skipped", or "applied" once written into the library.
    pub status: String,
    /// Proposed changes the user refused (field names: title, authors, series, cycle, pubdate,
    /// comments, tags, languages, identifiers).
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
    /// How many times a book was decided again since the batch was made, by an assistant's words or
    /// by the sources asked again. A choice made on an earlier proposal than the one the batch holds
    /// is told by it (`set_choice`). A book decided once is not in it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub revisions: BTreeMap<i64, u32>,
    /// "order" for a saga put in order by an assistant (`sorting::order`), whose words `order`
    /// holds. Neither for the batches the sources were asked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<Order>,
    /// The library whose books these are (its marker's id): the window lists every batch, an
    /// assistant is given those of the library that is open. None for a batch made before this was
    /// noted, and for one prepared by the scripts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library: Option<String>,
    /// An assistant had it made: so many may wait for the user.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub assistant: bool,
}

/// Whose a batch about to be made is: the library's id, and whether an assistant asked for it.
#[derive(Clone, Debug, Default)]
pub struct Whose {
    pub library: Option<String>,
    pub assistant: bool,
}

/// What a saga's order is called among the kinds of batches.
pub const ORDER: &str = "order";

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
    /// "order" for a saga's order.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// As the batch notes them, for the connector: nothing the window is told.
    #[serde(skip)]
    pub library: Option<String>,
    #[serde(skip)]
    pub assistant: bool,
    /// Its books' cards, for a batch that notes no library.
    #[serde(skip)]
    pub cards: Vec<String>,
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

/// The decisions taken book by book on top of the engine's rules: here, an assistant's words. None
/// for a batch no assistant spoke to.
fn overrides_file(data: &Path, id: &str) -> AppResult<PathBuf> {
    Ok(batch_dir(data, id)?.join("overrides.json"))
}

/// One at a time on a batch: what reads its proposals or its choices, changes them and writes them
/// back does all three in its turn, so that none writes over what another just wrote.
fn turn(data: &Path, id: &str) -> lock::Held {
    lock::hold([lock::batch(data, id)])
}

/// The batches being written into the library, by their locks' names.
static WRITING: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// A batch being written into the library, for as long as this lives. It is not written a second
/// time meanwhile, nor removed, and nothing it proposes changes; the user's choices still do.
#[must_use = "the batch can be written again as soon as this is dropped"]
pub struct Writing(String);

impl Drop for Writing {
    fn drop(&mut self) {
        WRITING.lock().unwrap_or_else(PoisonError::into_inner).remove(&self.0);
    }
}

/// Starts writing a batch: the batch as it is then, and the mark that it is being written.
pub fn start_writing(data: &Path, id: &str) -> AppResult<(Writing, ReviewBatch)> {
    let _turn = turn(data, id);
    let batch = load(data, id)?;
    let name = lock::batch(data, id);
    if !WRITING.lock().unwrap_or_else(PoisonError::into_inner).insert(name.clone()) {
        return Err(AppError::new("alreadyRunning", id));
    }
    Ok((Writing(name), batch))
}

fn not_being_written(data: &Path, id: &str) -> AppResult<()> {
    match WRITING.lock().unwrap_or_else(PoisonError::into_inner).contains(&lock::batch(data, id)) {
        true => Err(AppError::new("alreadyRunning", id)),
        false => Ok(()),
    }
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
    // ISFDB gives a record an author: it failed when nothing but errors came of them (no file of it on
    // this computer). The refusals are of batches made when its site was asked: it takes no key
    let pages = found["isfdb"].as_array().map(Vec::as_slice).unwrap_or_default();
    if let Some(error) = pages.first().and_then(|page| page["error"].as_str()).filter(|error| *error != "cancelled" && pages.iter().all(|page| !page["error"].is_null())) {
        let code = match error {
            "HTTP 401" | "HTTP 403" => "sourceRefused",
            "HTTP 429" => "sourceBusy",
            _ => "sourceFailed",
        };
        out.push(super::Message::new(code).with("source", "ISFDB"));
    }
    let national = super::catalogue::of_answer(found["catalogue"]["catalogue"].as_str().unwrap_or_default()).name;
    for (key, name) in [("gbooks", "Google Books"), ("hardcover", "Hardcover"), ("ol", "Open Library"), ("wiki", "Wikipedia"), ("catalogue", national)] {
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

/// What the engine follows for a batch made in the application at `made`: the user's rules, the
/// library's. Tags found in the sources are proposed in addition to the book's own, never in their
/// place.
pub(crate) fn own_config(rules: &Rules, made: i64) -> SortConfig {
    let today = crate::folder::card::iso(made)[..10].to_string();
    SortConfig {
        tags: Some(TagsConfig { replace: false, protected: rules.tags_protected.clone() }),
        series_aliases: rules.series_aliases.clone().into_iter().collect(),
        own_rules: true,
        today: Some(today),
        sagas: rules.sagas.keys().cloned().collect(),
    }
}

/// Makes the batch of what the sources answered for books of the library (`cand_dir`).
pub fn create_collected(data: &Path, id: &str, name: &str, now: i64, rules: &Rules, whose: Whose) -> AppResult<ReviewBatch> {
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
    let batch = arbitrate_batch(&evidence, &Default::default(), &own_config(rules, now));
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
        library: whose.library,
        assistant: whose.assistant,
        ..Default::default()
    };
    write_json(&batch_file(data, id)?, &review)?;
    Ok(review)
}

// ---------------------------------------------------------------- Decided again

/// What came of an assistant's words about one book.
#[derive(Serialize, Clone, Debug)]
#[serde(untagged)]
pub enum Answer {
    /// The book as the engine now proposes it; `changed` when that is not what it proposed before.
    Kept { changed: bool, decision: Box<Decision> },
    /// Nothing of what was said of this book was taken.
    Refused { code: &'static str, detail: String },
}

/// A batch whose books can be decided again: made in the application, and not being written.
fn to_decide_again(data: &Path, id: &str) -> AppResult<ReviewBatch> {
    not_being_written(data, id)?;
    let batch = load(data, id)?;
    match batch.library_ids {
        true => Ok(batch),
        false => Err(AppError::new("proposalRefused", "batch: made by the reference scripts, not in Armarius")),
    }
}

/// A book of the batch whose proposal can still change: one already written keeps the proposal it
/// was written from.
fn still_to_write(batch: &ReviewBatch, book: i64) -> AppResult<()> {
    if !batch.batch.books.iter().any(|d| d.id == book) {
        return Err(AppError::new("notFound", book));
    }
    match batch.choices.get(&book).is_some_and(|c| c.status == "applied") {
        true => Err(AppError::new("proposalRefused", "book: already written into the library")),
        false => Ok(()),
    }
}

fn evidence_of(data: &Path, id: &str, book: i64) -> AppResult<Evidence> {
    let path = cand_dir(data, id).join(format!("{book}.json"));
    serde_json::from_slice(&fs::read(&path)?).map_err(|e| AppError::new("badBatchFile", format!("{}: {e}", path.display())))
}

/// What the engine alone makes of a batch's books, from the answers kept, without a word of an
/// assistant's or of the scripts': beside what the batch holds, it says what those words changed
/// (`examples/organize_bench.rs`). A book whose sources were asked under a guess is left out: what
/// they would have answered under its card's name is not known.
pub fn decided_alone(data: &Path, id: &str, rules: &Rules) -> AppResult<Vec<Decision>> {
    let batch = load(data, id)?;
    let evidence = batch.batch.books.iter().map(|d| evidence_of(data, id, d.id)).collect::<AppResult<Vec<_>>>()?;
    let asked: Vec<Evidence> = evidence.into_iter().filter(|one| one.current.guess.is_none()).collect();
    Ok(arbitrate_batch(&asked, &Default::default(), &own_config(rules, batch.opened_at)).books)
}

fn all_overrides(data: &Path, id: &str) -> AppResult<Map<String, Value>> {
    let path = overrides_file(data, id)?;
    match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| AppError::new("badBatchFile", format!("{}: {e}", path.display()))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Map::new()),
        Err(e) => Err(e.into()),
    }
}

/// Puts a book's new proposal in the batch, in the place of the one there was: the list does not
/// move under the user's eyes. What the user chose stays (a cover the new answers no longer hold is
/// kept for it), but for the word to write the book: said of another proposal, it is asked again.
/// Says whether the proposal is another one.
fn put_in_place(batch: &mut ReviewBatch, mut decision: Decision) -> bool {
    let book = decision.id;
    let Some(at) = batch.batch.books.iter_mut().find(|d| d.id == book) else { return false };
    if let Some(choice) = batch.choices.get(&book) {
        let chosen = at.covers.iter().filter(|c| choice.cover.as_ref() == Some(&c.key) || choice.reserve.contains(&c.key));
        let missing: Vec<_> = chosen.filter(|c| !decision.covers.iter().any(|d| d.key == c.key)).cloned().collect();
        decision.covers.extend(missing);
    }
    // (as they are written: a field the batch's file does not hold is not a change)
    if serde_json::to_value(&*at).ok() == serde_json::to_value(&decision).ok() {
        return false;
    }
    if decision.proposed.has_cycle {
        batch.batch.cycle_column.get_or_insert_with(|| "#cycle".into());
    }
    *at = decision;
    *batch.revisions.entry(book).or_default() += 1;
    if let Some(choice) = batch.choices.get_mut(&book).filter(|c| c.status == "validated") {
        choice.status = "pending".into();
    }
    true
}

/// Writes a batch whose books were decided again. The choices first: cut between the two, a book
/// asks again for the user's word on a proposal they have seen, never the other way round.
fn write_decided(data: &Path, id: &str, batch: ReviewBatch, chosen_before: &BTreeMap<i64, BookChoice>, overrides: Option<&Map<String, Value>>) -> AppResult<()> {
    if batch.choices != *chosen_before {
        write_json(&choices_file(data, id)?, &batch.choices)?;
    }
    if let Some(overrides) = overrides {
        write_json(&overrides_file(data, id)?, overrides)?;
    }
    write_json(&batch_file(data, id)?, &ReviewBatch { choices: BTreeMap::new(), ..batch })
}

/// Decides books of a batch again with an assistant's words on top of what the sources answered,
/// which are not asked again. Each book has its own answer: what is refused of one changes nothing
/// for the others. What was said before of the same book is replaced by what is said now, and
/// taken back when nothing is.
pub fn propose(data: &Path, id: &str, proposals: &BTreeMap<i64, Proposal>, rules: &Rules) -> AppResult<BTreeMap<i64, Answer>> {
    let _turn = turn(data, id);
    let mut batch = to_decide_again(data, id)?;
    let chosen_before = batch.choices.clone();
    let mut overrides = all_overrides(data, id)?;
    let said_before = overrides.clone();
    let config = own_config(rules, batch.opened_at);
    let mut answers = BTreeMap::new();
    for (book, proposal) in proposals {
        let mut decide = || -> AppResult<Answer> {
            still_to_write(&batch, *book)?;
            let evidence = evidence_of(data, id, *book)?;
            // (a book of an order is its card, with the assistant's words alone; the lists stay)
            let places = batch.batch.books.iter().find(|d| d.id == *book).map(|d| d.places.clone()).unwrap_or_default();
            let decided = |said: &Override| if batch.order.is_some() { order::decide(&evidence, said, places.clone(), &config) } else { arbitrate(&evidence, said, &config) };
            let decision = if proposal.is_empty() {
                overrides.remove(&book.to_string());
                decided(&Override::default())
            } else {
                let kept = match &batch.order {
                    Some(order) => order::checked_words(order, proposal, &evidence)?,
                    None => proposal::checked(proposal, &evidence, &decided(&Override::default()).proposed)?,
                };
                let said: Override = serde_json::from_value(kept.clone()).map_err(|e| AppError::new("internal", e))?;
                overrides.insert(book.to_string(), kept);
                decided(&said)
            };
            let changed = put_in_place(&mut batch, decision);
            let decision = batch.batch.books.iter().find(|d| d.id == *book).cloned().unwrap_or_default();
            Ok(Answer::Kept { changed, decision: Box::new(decision) })
        };
        answers.insert(*book, decide().unwrap_or_else(|e| Answer::Refused { code: e.code, detail: e.detail }));
    }
    let changed = answers.values().any(|a| matches!(a, Answer::Kept { changed: true, .. }));
    if changed || overrides != said_before {
        write_decided(data, id, batch, &chosen_before, (overrides != said_before).then_some(&overrides))?;
    }
    Ok(answers)
}

/// A book for a saga's order: its evidence (its number, its card's id and what the card says), the
/// place each list gives it, and what the assistant says of it.
pub struct ToOrder {
    pub found: Value,
    pub places: Vec<ListPlace>,
    pub said: Map<String, Value>,
}

/// What came of an order proposed: its batch, unless every book was refused, and those refused, by
/// their numbers in the library.
#[derive(Serialize, Clone, Debug, Default)]
pub struct Ordered {
    pub batch: Option<String>,
    pub refused: BTreeMap<i64, Answer>,
}

/// The batch an order adds books to: the same saga, by the same numbers, in the same field.
fn same_order(data: &Path, id: &str, order: &Order) -> AppResult<ReviewBatch> {
    let batch = to_decide_again(data, id)?;
    let refused = |why: String| Err(AppError::new("proposalRefused", format!("batch: {why}")));
    match &batch.order {
        None => refused("not a saga's order".into()),
        Some(had) if had.name != order.name => refused(format!("the order of \"{}\", not of \"{}\"", had.name, order.name)),
        Some(had) if had.numbers != order.numbers => refused(format!("its numbers are \"{}\", not \"{}\"", had.numbers, order.numbers)),
        Some(had) if had.field != order.field => refused(format!("its numbers are the {}'s, not the {}'s", had.field, order.field)),
        Some(_) => Ok(batch),
    }
}

/// Makes the batch of a saga's order, or adds books to it (`batch`): a book said again takes its new
/// words. The books that cannot be taken are refused one by one, those in `refused` already.
#[allow(clippy::too_many_arguments)]
pub fn put_in_order(
    data: &Path,
    mut order: Order,
    warnings: Vec<super::Message>,
    batch: Option<&str>,
    books: BTreeMap<i64, ToOrder>,
    refused: BTreeMap<i64, Answer>,
    rules: &Rules,
    library: String,
    now: i64,
) -> AppResult<Ordered> {
    let id = batch.map_or_else(|| new_id(data, &order.name), String::from);
    let _turn = turn(data, &id);
    let mut review = match batch {
        Some(id) => same_order(data, id, &order)?,
        None => ReviewBatch {
            id: id.clone(),
            name: order.name.clone(),
            opened_at: now,
            batch: Batch { min_cover_height: super::MIN_H, mid_cover_height: super::MID_H, ..Default::default() },
            library_ids: true,
            kind: Some(ORDER.into()),
            library: Some(library),
            assistant: true,
            ..Default::default()
        },
    };
    review.warnings.extend(warnings.into_iter().filter(|warning| !review.warnings.contains(warning)).collect::<Vec<_>>());
    let had = review.order.take().unwrap_or_default();
    let (more_read, more_lists) = (std::mem::replace(&mut order.read, had.read), std::mem::replace(&mut order.lists, had.lists));
    for read in more_read {
        if !order.read.contains(&read) && order.read.len() < order::READ {
            order.read.push(read);
        }
    }
    for list in more_lists {
        match order.lists.iter_mut().find(|l| l.source == list.source && l.name == list.name) {
            Some(known) => *known = list,
            None => order.lists.push(list),
        }
    }
    let config = own_config(rules, review.opened_at);
    let chosen_before = review.choices.clone();
    let mut overrides = all_overrides(data, &id)?;
    let mut added: Vec<Decision> = Vec::new();
    let mut answers = refused;
    let mut taken = false;
    for (book, ToOrder { mut found, places, said }) in books {
        let card = found["card"].as_str().unwrap_or_default().to_string();
        let known = review.cards.iter().find(|(_, c)| **c == card).map(|(number, _)| *number);
        // (a book keeps its number in the batch, whatever the library calls it now)
        let free = |n: &i64| !review.cards.contains_key(n);
        let number = known.or_else(|| Some(book).filter(free)).unwrap_or_else(|| review.cards.keys().max().map_or(1, |last| last + 1));
        let take = || -> AppResult<Decision> {
            if known.is_some() && !added.iter().any(|d| d.id == number) {
                still_to_write(&review, number)?;
            }
            found["id"] = number.into();
            found["current"]["id"] = number.into();
            let evidence: Evidence = serde_json::from_value(found.clone()).map_err(|e| AppError::new("internal", e))?;
            let kept = order::checked_words(&order, &order::proposal_of(&order, &said)?, &evidence)?;
            let words: Override = serde_json::from_value(kept.clone()).map_err(|e| AppError::new("internal", e))?;
            write_json(&cand_dir(data, &id).join(format!("{number}.json")), &found)?;
            overrides.insert(number.to_string(), kept);
            Ok(order::decide(&evidence, &words, places, &config))
        };
        match take() {
            Ok(decision) => {
                taken = true;
                if known.is_some() {
                    put_in_place(&mut review, decision);
                } else {
                    review.cards.insert(number, card);
                    added.push(decision);
                }
            }
            Err(e) => drop(answers.insert(book, Answer::Refused { code: e.code, detail: e.detail })),
        }
    }
    if !taken {
        return Ok(Ordered { batch: batch.map(String::from), refused: answers });
    }
    // in the saga's order, those added to it after those that were there
    let place = |d: &Decision| if order.field == order::CYCLE { d.proposed.cycle_index } else { d.proposed.series_index }.unwrap_or(f64::INFINITY);
    added.sort_by(|a, b| place(a).total_cmp(&place(b)).then_with(|| a.current.title.cmp(&b.current.title)));
    if added.iter().any(|d| d.proposed.has_cycle) {
        review.batch.cycle_column.get_or_insert_with(|| "#cycle".into());
    }
    review.batch.books.extend(added);
    review.order = Some(order);
    write_decided(data, &id, review, &chosen_before, Some(&overrides))?;
    Ok(Ordered { batch: Some(id), refused: answers })
}

/// The batch and the book, when the sources can be asked again about it.
pub fn to_ask_again(data: &Path, id: &str, book: i64) -> AppResult<ReviewBatch> {
    let _turn = turn(data, id);
    let batch = to_decide_again(data, id)?;
    if batch.order.is_some() {
        return Err(AppError::new("proposalRefused", "batch: a saga's order, for which no source is asked about a book"));
    }
    still_to_write(&batch, book)?;
    Ok(batch)
}

/// The identifiers of a book an assistant said are another book's: the sources are not asked by them.
pub fn wrong_identifiers(data: &Path, id: &str, book: i64) -> AppResult<BTreeMap<String, String>> {
    let said = read_overrides(Value::Object(all_overrides(data, id)?)).remove(&book);
    Ok(said.map(|said| said.wrong_identifiers()).unwrap_or_default())
}

/// The sources were asked again about one book: `found` takes the place of what they had answered,
/// and the book is decided again, with what an assistant had said of it. Says whether the proposal
/// changed. The batch may have been written while the sources answered: it is looked at again.
pub fn answered_again(data: &Path, id: &str, book: i64, found: &Value, rules: &Rules) -> AppResult<bool> {
    let _turn = turn(data, id);
    let mut batch = to_decide_again(data, id)?;
    still_to_write(&batch, book)?;
    let chosen_before = batch.choices.clone();
    let evidence: Evidence = serde_json::from_value(found.clone()).map_err(|e| AppError::new("internal", e))?;
    let said = read_overrides(Value::Object(all_overrides(data, id)?)).remove(&book).unwrap_or_default();
    let decision = arbitrate(&evidence, &said, &own_config(rules, batch.opened_at));
    write_json(&cand_dir(data, id).join(format!("{book}.json")), found)?;
    for warning in source_warnings(found) {
        if !batch.warnings.contains(&warning) {
            batch.warnings.push(warning);
        }
    }
    if let Ok(timing) = serde_json::from_value::<Timing>(found["timing"].clone()) {
        batch.timings.insert(book, timing);
    }
    let changed = put_in_place(&mut batch, decision);
    write_decided(data, id, batch, &chosen_before, None)?;
    Ok(changed)
}

pub fn load(data: &Path, id: &str) -> AppResult<ReviewBatch> {
    let mut b: ReviewBatch = read_json(&batch_file(data, id)?).ok_or_else(|| AppError::new("notFound", id))?;
    b.choices = read_json(&choices_file(data, id)?).unwrap_or_default();
    whole_tags(data, id, &mut b);
    Ok(b)
}

/// A batch decided when an assistant's tags were still added to the book's own: its books still to
/// write take them as the whole list, as those decided since do, and the page shows them so. A book
/// already written keeps the proposal it was written from.
fn whole_tags(data: &Path, id: &str, batch: &mut ReviewBatch) {
    // (a saga's order says nothing of a book's tags, and the scripts' batches are the scripts')
    if !batch.library_ids || batch.order.is_some() || batch.batch.books.iter().all(|d| d.tags_replace) {
        return;
    }
    let Ok(overrides) = all_overrides(data, id) else { return };
    for d in batch.batch.books.iter_mut().filter(|d| !d.tags_replace) {
        let written = batch.choices.get(&d.id).is_some_and(|c| c.status == "applied");
        let said = overrides.get(&d.id.to_string()).and_then(|said| serde_json::from_value::<Override>(said.clone()).ok());
        d.tags_replace = !written && said.is_some_and(|said| said.whole_tags());
    }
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
                kind: b.kind,
                assistant: b.assistant,
                cards: if b.library.is_none() { b.cards.into_values().collect() } else { Vec::new() },
                library: b.library,
            })
        })
        .collect();
    out.sort_by_key(|b| std::cmp::Reverse(b.opened_at));
    out
}

/// The user's choices as they are now. A file that cannot be read is an error, never "no choice
/// made": the next one saved would write over them all. (One that is no JSON holds none.)
fn choices_now(data: &Path, id: &str) -> AppResult<BTreeMap<i64, BookChoice>> {
    match fs::read(choices_file(data, id)?) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes).unwrap_or_default()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(e) => Err(e.into()),
    }
}

/// The user's choice for one book as it is now; None when they made none.
pub fn choice_now(data: &Path, id: &str, book: i64) -> AppResult<Option<BookChoice>> {
    Ok(choices_now(data, id)?.remove(&book))
}

/// Changes the choice of one book, from what it is at that moment.
pub fn change_choice(data: &Path, id: &str, book: i64, change: impl FnOnce(&mut BookChoice)) -> AppResult<()> {
    let _turn = turn(data, id);
    let batch = load(data, id)?;
    if !batch.batch.books.iter().any(|d| d.id == book) {
        return Err(AppError::new("notFound", book));
    }
    let mut choices = choices_now(data, id)?;
    change(choices.entry(book).or_default());
    write_json(&choices_file(data, id)?, &choices)
}

/// Records the user's choice for one book.
pub fn set_choice(data: &Path, id: &str, book: i64, choice: BookChoice) -> AppResult<()> {
    change_choice(data, id, book, |kept| {
        // (written into the library since the choice was read: what takes the writing back stays)
        let written = (kept.applied_at, kept.history.take());
        *kept = choice;
        if kept.applied_at.is_none() && kept.history.is_none() {
            (kept.applied_at, kept.history) = written;
        }
    })
}

/// Records the user's choice for one book, made on the proposal `revision` (how many times the
/// batch said the book was decided again): refused (`batchChanged`) when it was decided again
/// since, so that no one validates what they have not seen.
pub fn set_choice_seen(data: &Path, id: &str, book: i64, choice: BookChoice, revision: Option<u32>) -> AppResult<()> {
    let _turn = turn(data, id);
    if let Some(seen) = revision
        && load(data, id)?.revisions.get(&book).copied().unwrap_or(0) != seen
    {
        return Err(AppError::new("batchChanged", book));
    }
    set_choice(data, id, book, choice)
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
    change_choice(data, id, book, |choice| {
        if choice.status == "applied" {
            return;
        }
        if choice.status.is_empty() {
            choice.status = "pending".into();
        }
        choice.cover = Some("current".into());
    })
}

/// Forgets a batch (its proposals and choices); the batch's own folder is untouched.
pub fn remove(data: &Path, id: &str) -> AppResult<()> {
    let dir = batch_dir(data, id)?;
    let _turn = turn(data, id);
    not_being_written(data, id)?;
    if dir.exists() {
        fs::remove_dir_all(dir)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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

    /// Session C4 of the audit, the [thought] tried first: `set_choice` reads the choices, puts one
    /// in and writes them all, and the batch being written did so outside the turn the window's
    /// commands take: of two saved at the same moment, one was lost.
    #[test]
    fn choices_saved_at_the_same_moment_are_all_kept() {
        let tmp = std::env::temp_dir().join(format!("armarius-review-at-once-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let data = tmp.join("data");
        let books: Vec<_> = (1..=80).map(|id| crate::sorting::Decision { id, ..Default::default() }).collect();
        write_json(&batch_file(&data, "many").unwrap(), &ReviewBatch { id: "many".into(), batch: Batch { books, ..Default::default() }, ..Default::default() }).unwrap();
        std::thread::scope(|scope| {
            for from in 0..4 {
                let data = &data;
                scope.spawn(move || {
                    for n in 0..20 {
                        set_choice(data, "many", from * 20 + n + 1, BookChoice { status: "validated".into(), ..Default::default() }).unwrap();
                    }
                });
            }
        });
        assert_eq!(load(&data, "many").unwrap().choices.len(), 80);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// A batch made in the application of three books the sources answered about, the last by no source.
    fn collected(name: &str) -> (PathBuf, PathBuf) {
        let tmp = std::env::temp_dir().join(format!("armarius-review-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let data = tmp.join("data");
        fs::create_dir_all(cand_dir(&data, "mine")).unwrap();
        for (id, title, year) in [(1, "Mort", "1987"), (2, "Sourcery", "1988"), (3, "Pyramids", "")] {
            let isfdb = json!([{ "title": title, "authors": ["Terry Pratchett"], "date": format!("{year}-11-00"), "type": "NOVEL", "series": "Discworld", "series_number": (id + 3).to_string(), "series_count": 41 }]);
            let apple = json!([{ "store": "us", "trackId": id, "art_base": "https://a/x", "dims": [1400, 2100] }]);
            let found = json!({
                "id": id, "card": format!("card-{id}"), "isfdb": if year.is_empty() { json!([]) } else { isfdb }, "apple": apple,
                "current": { "id": id, "title": format!("{title} [{id}]"), "authors": ["Terry Pratchett"], "languages": ["eng"], "comments_len": 500, "path": format!("P/{title}") },
            });
            fs::write(cand_dir(&data, "mine").join(format!("{id}.json")), found.to_string()).unwrap();
        }
        create_collected(&data, "mine", "Mine", 1_795_429_800, &Rules::default(), Whose::default()).unwrap();
        (tmp, data)
    }

    fn proposal(value: Value) -> Proposal {
        serde_json::from_value(value).unwrap()
    }

    fn series(number: f64) -> Proposal {
        proposal(json!({ "proposed": { "series": "Discworld", "seriesIndex": number }, "reasons": { "series": "The list of the author's site." } }))
    }

    #[test]
    fn an_assistants_words_change_the_book_they_speak_of_and_can_be_taken_back() {
        let (tmp, data) = collected("propose");
        let none = Rules::default();
        let file = |name: &str| fs::read(root(&data).join("mine").join(name)).ok();
        let made = file("batch.json").unwrap();
        // no assistant spoke: nothing in the batch says one could have
        assert!(!String::from_utf8_lossy(&made).contains("revisions") && file("overrides.json").is_none());
        let order = |b: &ReviewBatch| b.batch.books.iter().map(|d| d.id).collect::<Vec<_>>();
        let first = load(&data, "mine").unwrap();
        let validated = BookChoice { status: "validated".into(), cover: Some("current".into()), refused: vec!["tags".into()], ..Default::default() };
        for book in [1, 2, 3] {
            set_choice(&data, "mine", book, validated.clone()).unwrap();
        }

        let answers = propose(&data, "mine", &[(3, series(7.0)), (9, series(1.0))].into(), &none).unwrap();
        assert!(matches!(&answers[&3], Answer::Kept { changed: true, decision } if decision.proposed.series_index == Some(7.0)));
        assert!(matches!(&answers[&9], Answer::Refused { code: "notFound", .. }));
        let after = load(&data, "mine").unwrap();
        // the list does not move, the other books neither; the book is to be accepted again
        assert_eq!((order(&after), &after.batch.books[..2], &after.revisions), (order(&first), &first.batch.books[..2], &BTreeMap::from([(3, 1)])));
        assert_eq!((&after.choices[&1], &after.choices[&3]), (&validated, &BookChoice { status: "pending".into(), ..validated.clone() }));

        // said again, it is no change, and what the user accepted since stays accepted
        set_choice(&data, "mine", 3, validated.clone()).unwrap();
        assert!(matches!(&propose(&data, "mine", &[(3, series(7.0))].into(), &none).unwrap()[&3], Answer::Kept { changed: false, .. }));
        assert_eq!(load(&data, "mine").unwrap().choices[&3], validated);
        // refused, nothing changes: what it had said before still holds
        assert!(matches!(&propose(&data, "mine", &[(3, series(-1.0))].into(), &none).unwrap()[&3], Answer::Refused { code: "proposalRefused", .. }));
        assert_eq!(load(&data, "mine").unwrap().batch, after.batch);
        // said otherwise, the whole of what it had said is replaced; and taken back, the book is the
        // sources' again, to the last byte of the batch but for how often it was decided
        propose(&data, "mine", &[(3, proposal(json!({ "proposed": { "pubdate": "1989" }, "reasons": { "pubdate": "The copyright page." } })))].into(), &none).unwrap();
        let other = load(&data, "mine").unwrap().batch.books[2].proposed.clone();
        assert_eq!((other.series, other.pubdate.as_deref()), (None, Some("1989-01-01")));
        propose(&data, "mine", &[(3, Proposal::default())].into(), &none).unwrap();
        let back = ReviewBatch { choices: BTreeMap::new(), revisions: BTreeMap::new(), ..load(&data, "mine").unwrap() };
        assert!(serde_json::to_vec(&back).unwrap() == made, "taken back, the batch is not as it was made");
        assert_eq!(file("overrides.json").unwrap(), b"{}");
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_book_written_or_being_written_is_not_decided_again() {
        let (tmp, data) = collected("written");
        let none = Rules::default();
        set_choice(&data, "mine", 1, BookChoice { status: "applied".into(), applied_at: Some(5), history: Some("entry".into()), ..Default::default() }).unwrap();
        let answers = propose(&data, "mine", &[(1, series(9.0)), (2, series(9.0))].into(), &none).unwrap();
        assert!(matches!(&answers[&1], Answer::Refused { code: "proposalRefused", detail } if detail.starts_with("book: ")));
        assert!(matches!(&answers[&2], Answer::Kept { changed: true, .. }));
        assert_eq!(to_ask_again(&data, "mine", 1).unwrap_err().code, "proposalRefused");
        // a choice sent back by a window that did not see it written keeps what takes it back
        set_choice(&data, "mine", 1, BookChoice { status: "pending".into(), ..Default::default() }).unwrap();
        let kept = load(&data, "mine").unwrap().choices[&1].clone();
        assert_eq!((kept.status.as_str(), kept.applied_at, kept.history.as_deref()), ("pending", Some(5), Some("entry")));

        let (writing, _) = start_writing(&data, "mine").unwrap();
        let busy = "alreadyRunning";
        assert_eq!(start_writing(&data, "mine").map(|_| ()).unwrap_err().code, busy);
        assert_eq!(propose(&data, "mine", &[(2, series(8.0))].into(), &none).unwrap_err().code, busy);
        assert_eq!(answered_again(&data, "mine", 2, &json!({ "id": 2 }), &none).unwrap_err().code, busy);
        assert_eq!(remove(&data, "mine").unwrap_err().code, busy);
        set_choice(&data, "mine", 2, BookChoice { status: "skipped".into(), ..Default::default() }).unwrap();
        drop(writing);
        assert!(propose(&data, "mine", &[(2, series(8.0))].into(), &none).is_ok());

        // the reference scripts' batches are the scripts'
        let folder = tmp.join("work-scripts");
        fs::create_dir_all(folder.join("cand")).unwrap();
        fs::write(folder.join("cand/1.json"), r#"{"id": 1, "current": {"id": 1, "title": "Mort"}}"#).unwrap();
        let scripts = open_scripts_batch(&data, &folder, 1).unwrap().id;
        assert_eq!(propose(&data, &scripts, &[(1, series(1.0))].into(), &none).unwrap_err().code, "proposalRefused");
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_batch_decided_before_takes_an_assistants_tags_as_the_whole_list() {
        let (tmp, data) = collected("older-tags");
        let none = Rules::default();
        let tags = proposal(json!({ "proposed": { "tags": ["Fantasy"] }, "reasons": { "tags": "Its publisher files it so." } }));
        propose(&data, "mine", &[(2, tags.clone()), (3, tags)].into(), &none).unwrap();
        let whole = |batch: &ReviewBatch| [1, 2, 3].map(|book| batch.batch.books.iter().find(|d| d.id == book).unwrap().tags_replace);
        let mut older = load(&data, "mine").unwrap();
        assert_eq!(whole(&older), [false, true, true]);
        // as such a batch was kept until now: the assistant's list was added to the book's own
        older.batch.books.iter_mut().for_each(|d| d.tags_replace = false);
        write_json(&batch_file(&data, "mine").unwrap(), &ReviewBatch { choices: BTreeMap::new(), ..older }).unwrap();
        set_choice(&data, "mine", 2, BookChoice { status: "applied".into(), applied_at: Some(5), ..Default::default() }).unwrap();
        // the book still to write takes the list whole; the one written keeps the proposal it was
        // written from, and the one no assistant spoke of is the sources'
        assert_eq!(whole(&load(&data, "mine").unwrap()), [false, false, true]);
        // (taken back, it is to write again, as today's are)
        set_choice(&data, "mine", 2, BookChoice { status: "pending".into(), ..Default::default() }).unwrap();
        assert_eq!(whole(&load(&data, "mine").unwrap()), [false, true, true]);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn an_isfdb_that_does_not_answer_is_said() {
        let said = |pages: Value| source_warnings(&json!({ "isfdb": pages })).iter().map(|w| (w.code.clone(), w.str("source").to_string())).collect::<Vec<_>>();
        let isfdb = |code: &str| vec![(code.to_string(), "ISFDB".to_string())];
        assert_eq!(said(json!([{ "error": "HTTP 403" }])), isfdb("sourceRefused"));
        assert_eq!(said(json!([{ "error": "HTTP 429" }])), isfdb("sourceBusy"));
        for error in ["HTTP 503", "timeout: global", "empty ISFDB record (server overloaded)"] {
            assert_eq!(said(json!([{ "id": "1", "error": error }, { "id": "2", "error": error }])), isfdb("sourceFailed"), "{error}");
        }
        // one page read is an answer; so is a book it does not have; a stop is the user's own
        for pages in [json!([{ "id": "1", "title": "Mort" }, { "id": "2", "error": "HTTP 503" }]), json!([]), json!([{ "error": "cancelled" }]), Value::Null] {
            assert_eq!(said(pages), []);
        }
    }

    #[test]
    fn new_answers_take_the_place_of_the_old_and_the_cover_chosen_stays() {
        let (tmp, data) = collected("again");
        let none = Rules::default();
        propose(&data, "mine", &[(3, series(7.0))].into(), &none).unwrap();
        set_choice(&data, "mine", 3, BookChoice { status: "validated".into(), cover: Some("apple:us:3".into()), ..Default::default() }).unwrap();
        let found = json!({
            "id": 3, "current": { "id": 3, "title": "Pyramids [3]", "authors": ["Terry Pratchett"], "languages": ["eng"], "comments_len": 500, "path": "P/Pyramids", "guess": { "title": "Pyramids: The Book of Going Forth", "authors": ["Terry Pratchett"] } },
            "gbooks": { "error": "HTTP 403: refused" }, "timing": { "seconds": 2.5, "sources": [["ISFDB", 2.5]] },
        });
        assert!(answered_again(&data, "mine", 3, &found, &none).unwrap());
        let batch = load(&data, "mine").unwrap();
        let d = batch.batch.books.iter().find(|d| d.id == 3).unwrap();
        // what the assistant had said of it still holds, on the new answers
        assert_eq!((d.proposed.title.as_str(), d.proposed.series_index), ("Pyramids: The Book of Going Forth", Some(7.0)));
        assert_eq!(
            (d.covers.iter().map(|c| c.key.as_str()).collect::<Vec<_>>(), batch.choices[&3].cover.as_deref(), batch.choices[&3].status.as_str()),
            (vec!["apple:us:3"], Some("apple:us:3"), "pending")
        );
        assert_eq!((batch.timings[&3].seconds, batch.warnings.len(), batch.revisions[&3]), (2.5, 1, 2));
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
