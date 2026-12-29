//! "To organize", as tools: an assistant has the sources asked about books, reads what they answered
//! and what the engine makes of it, and proposes, each value with its reason. What it says goes into
//! a batch, where the user reads it, accepts it and writes it, in the window: no tool here accepts a
//! book, writes a batch into the library or takes back what was written.
//!
//! The sources are asked on a thread of its own (`search`), since a batch takes minutes and a call
//! seconds: a tool gives the batch's name at once, and `organize_status` says where it is. They are
//! asked in the window's own turn, one asking at a time, told by the window's own events. Turned off
//! while they are asked, the area stops them: the batch holds the books already done.
//!
//! A book is named by its card's id, here as everywhere in the connector: the number it has in its
//! batch stays within Armarius.

use super::asked::{enough, guess_may_be_asked};
use super::caller::Caller;
use super::library::{INDEX_READY, of_the_index};
use super::tools::{Effect, LONGEST_ANSWER, Tool, bad, fit, length, listed, text, tidied, tidy, truth};
use super::{Answer, Area, Shared, Told, evidence, lock};
use crate::error::{AppError, AppResult};
use crate::folder::{card, gather, index, rules};
use crate::sorting::evidence::{Evidence, Guess};
use crate::sorting::proposal::Proposal;
use crate::sorting::review::{self, BatchSummary, ReviewBatch};
use crate::sorting::{Decision, Message};
use crate::{faults, settings};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// The most books a call takes.
const MOST: usize = 50;
/// Books a page, batches listed, and rules given.
const PAGE: usize = 25;
const BATCHES: usize = 50;
/// The batches an assistant may have made that the user has written nothing of yet: fifteen hundred
/// books to review.
const MOST_WAITING: usize = 30;
/// The askings remembered, for `organize_status`.
const REMEMBERED: usize = 20;
/// Flags that only say what the sources did not have, as `SAID_ONLY` of `src/sorting.ts` has them:
/// nothing proposed is in doubt.
const SAID_ONLY: [&str; 7] = ["noSummary", "noSummaryInLanguage", "noBetterCover", "noHdBest", "noHdSmall", "wookCoversOnly", "wookHd"];
/// The flag of a book an assistant spoke of: for the user to look at, not for it.
const BY_AN_ASSISTANT: &str = "aiPlacement";
/// Why it stays when an assistant names it in `dropFlags`: no other flag does.
const NOT_DROPPED: &str = "aiPlacement stays: it tells the user that an assistant worked on the book. There is nothing more for you to do about it.";

/// Asks the sources, or changes a batch; what it changes is not the library.
const ASKS: Effect = Effect { read_only: false, idempotent: false, open_world: true };
pub(super) const PROPOSES: Effect = Effect { read_only: false, idempotent: true, open_world: false };

pub static TOOLS: [Tool; 8] = [
    Tool {
        name: "organize_batches",
        title: "List the batches to organize",
        description: "The batches of \"To organize\", the newest first: books the sources were asked about, which the user reviews. \
                      `pending` books wait for the user's decision, `validated` ones are accepted, `written` ones are in the library. When `next` is in the answer, call again with `cursor` set to it.",
        area: Area::Organize,
        effect: Effect::READS,
        takes: || json!({ "cursor": { "type": "string", "description": "`next` of the page before" } }),
        required: &[],
        ours: &["next"],
        run: batches,
    },
    Tool {
        name: "organize_start",
        title: "Ask the sources about books",
        description: "Asks the online sources (ISFDB, BnF, Open Library, Apple Books...) about books of the library and makes a batch of their answers. \
                      Returns the batch at once; the search goes on for some seconds a book: follow it with organize_status. One at a time. Nothing is written in the library.",
        area: Area::Organize,
        effect: ASKS,
        takes: || {
            json!({
                "books": { "type": "array", "items": { "type": "string" }, "minItems": 1, "maxItems": MOST, "description": "The books' `id`, as books_find gives them; fifty at most" },
                "name": { "type": "string", "description": "A name for the batch, which the user sees" },
                "guesses": {
                    "type": "object",
                    "additionalProperties": guess_schema(),
                    "description": "By book `id`: what the book really is, when its details do not say it (a file's name for a title, no author). The sources are asked under that name"
                }
            })
        },
        required: &["books"],
        ours: &["batch", "sameId.why"],
        run: start,
    },
    Tool {
        name: "organize_status",
        title: "Check a batch's progress",
        description: "How far the search in the sources has got (`done` of `total`, `finished`; while it runs the call waits, fifteen seconds at most), then the books of the batch to read with organize_book: those with a flag that puts what is proposed in doubt, and those no source knew (`nothingFound`), 25 a page. `warnings` names the sources that refused or did not answer. \
                      When `next` is in the answer, call again with `cursor` set to it.",
        area: Area::Organize,
        effect: Effect::READS,
        takes: || {
            json!({
                "batch": batch_schema(),
                "all": { "type": "boolean", "description": "true: every book of the batch, not only those to read" },
                "cursor": { "type": "string", "description": "`next` of the page before" }
            })
        },
        required: &["batch"],
        ours: &["next", "failed", "books.state", "books.flags"],
        run: status,
    },
    Tool {
        name: "organize_book",
        title: "Read a book in a batch",
        description: "One book of a batch: its details in the library (`current`), what Armarius proposes from the sources (`proposed`, with where each value comes from), \
                      its flags, and `evidence`: what each source answered and the first lines of its own file (title page, copyright page), for you to weigh. \
                      `current` has its identifiers and whether it has a summary (`hasSummary`: book_get gives it whole); a source's summary has a `summaryKey`, by which organize_propose picks it.",
        area: Area::Organize,
        effect: Effect::READS,
        takes: || json!({ "batch": batch_schema(), "book": book_schema() }),
        required: &["batch", "book"],
        ours: &["state", "flags.code", "leftOut", "evidence.note", "evidence.failed", "evidence.leftOut"],
        run: book,
    },
    Tool {
        name: "organize_propose",
        title: "Propose details for books",
        description: "Proposes values for books of a batch, fifty at most, each with a reason the user will read. Armarius checks them and answers in `books`, for each `id`, what it now proposes, or why it refused. \
                      What you say of a book replaces what you said of it before. Nothing is written in the library: the user accepts or not.",
        area: Area::Organize,
        effect: PROPOSES,
        takes: || {
            json!({
                "batch": batch_schema(),
                "books": { "type": "object", "additionalProperties": proposal_schema(), "description": "By book `id`: what you propose" }
            })
        },
        required: &["batch", "books"],
        ours: &["books.code", "books.detail", "books.flags", "books.notDropped", "books.leftOut", "whyNotDropped"],
        run: propose,
    },
    Tool {
        name: "organize_ask_again",
        title: "Ask the sources again",
        description: "Asks the sources again about one book of a batch, under the title and author you give, when they were asked under a wrong one, or under a translation's when its pages give the original's. Returns at once: follow it with organize_status, then read organize_book.",
        area: Area::Organize,
        effect: ASKS,
        takes: || json!({ "batch": batch_schema(), "book": book_schema(), "guess": guess_schema() }),
        required: &["batch", "book", "guess"],
        ours: &["batch"],
        run: ask_again,
    },
    Tool {
        name: "rules_get",
        title: "Read the user's rules",
        description: "The user's own rules for organizing: the series' names they keep (`from` another name, `to` theirs), the tags never replaced, the sagas whose order they keep (`sagas`, with what its numbers are). `waiting` is how many proposed rules wait for their decision.",
        area: Area::Organize,
        effect: Effect::READS,
        takes: || json!({}),
        required: &[],
        ours: &[],
        run: rules_get,
    },
    Tool {
        name: "rules_propose",
        title: "Propose a rule",
        description: "Proposes rules for every batch to come: another name of a series and the one to keep, a tag never to replace. They wait in Armarius until the user keeps or drops them.",
        area: Area::Organize,
        effect: PROPOSES,
        takes: || {
            json!({
                "seriesAliases": { "type": "object", "additionalProperties": { "type": "string" }, "description": "A series' other name: the name to keep" },
                "tagsProtected": { "type": "array", "items": { "type": "string" }, "description": "Tags never to replace" },
                "reason": { "type": "string", "description": "Why, in one or two sentences the user will read" }
            })
        },
        required: &[],
        ours: &[],
        run: rules_propose,
    },
];

// ---------------------------------------------------------------- What the tools take

fn batch_schema() -> Value {
    json!({ "type": "string", "description": "The `batch`, as organize_start or organize_batches gives it" })
}

fn book_schema() -> Value {
    json!({ "type": "string", "description": "The book's `id`" })
}

const GUESS: [&str; 10] = ["title", "authors", "series", "seriesIndex", "cycle", "cycleIndex", "kind", "note", "pubdate", "tags"];

fn guess_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "title": { "type": "string" },
            "authors": { "type": "array", "items": { "type": "string" } },
            "series": { "type": "string" },
            "seriesIndex": { "type": "number" },
            "cycle": { "type": "string", "description": "A saga above the series" },
            "cycleIndex": { "type": "number" },
            "kind": { "enum": ["novel", "short", "junior", "anthology", "fanfic", "script"] },
            "pubdate": { "type": "string", "description": "First publication: 1987, 1987-11 or 1987-11-12" },
            "tags": { "type": "array", "items": { "type": "string" }, "description": "Added to the book's own, with those the sources find" },
            "note": { "type": "string", "description": "How you know, for the user" }
        },
        "required": ["title", "authors"],
        "additionalProperties": false,
        "description": "What the book is: its title and authors, and the rest if you know it"
    })
}

const PROPOSAL: [&str; 4] = ["proposed", "reasons", "note", "dropFlags"];

fn proposal_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "proposed": {
                "type": "object",
                "properties": {
                    "title": { "type": "string" },
                    "authors": { "type": "array", "items": { "type": "string" } },
                    "series": { "type": ["string", "null"], "description": "null: the book is in no series" },
                    "seriesIndex": { "type": ["number", "null"], "description": "null: the book is in the series and has no number there (an omnibus, a companion). Never 1 for want of a number: 1 is the first book" },
                    "cycle": { "type": ["string", "null"] },
                    "cycleIndex": { "type": ["number", "null"], "description": "null: in the cycle, without a number" },
                    "pubdate": { "type": "string", "description": "First publication: 1987, 1987-11 or 1987-11-12" },
                    "tags": { "type": "array", "items": { "type": "string" }, "description": "The book's whole list: a tag it has that you leave out is removed, except those the user never wants replaced (`rules_get`)" },
                    "languages": { "type": "array", "items": { "type": "string" } },
                    "summary": { "type": ["string", "null"], "description": "Only when the book's summary in the library is another book's, or a better one was found. A `summaryKey` of `evidence.read`: that source's. null: the library's is wrong, Armarius takes the sources' best, or leaves none (organize_book then says which). \"none\": the sources' are wrong too. Never a text of yours" },
                    "wrongIdentifiers": { "type": "object", "additionalProperties": { "type": "string" }, "description": "Identifiers that are another book's, to remove: their kind and the value the library has (`current.identifiers`), { \"isbn\": \"978...\" }. Nothing is put in their place" }
                },
                "additionalProperties": false
            },
            "reasons": { "type": "object", "additionalProperties": { "type": "string" }, "description": "For each field proposed: why, in one or two sentences the user will read" },
            "note": { "type": "string" },
            "dropFlags": { "type": "array", "items": { "type": "string" }, "description": "Codes, among the book's `flags`, of those your proposal answers. Any but `aiPlacement`, which tells the user that an assistant worked on the book" }
        },
        "additionalProperties": false
    })
}

/// An object of an argument, with no key but these: one it does not know would be believed heard.
fn known<'a>(what: &str, value: &'a Value, keys: &[&str]) -> AppResult<&'a Map<String, Value>> {
    let given = value.as_object().ok_or_else(|| bad(format!("{what} must be an object with: {}", keys.join(", "))))?;
    match given.keys().find(|key| !keys.contains(&key.as_str())) {
        Some(odd) => Err(bad(format!("`{}` is not in {what}, which takes: {}", tidy(odd, 40), keys.join(", ")))),
        None => Ok(given),
    }
}

/// A value read as the engine has it, those that are null left out.
fn read_as<T: serde::de::DeserializeOwned>(what: &str, given: &Map<String, Value>) -> AppResult<T> {
    let given: Map<String, Value> = given.iter().filter(|(_, value)| !value.is_null()).map(|(key, value)| (key.clone(), value.clone())).collect();
    serde_json::from_value(given.into()).map_err(|error| bad(format!("{what}: {}", tidy(&error.to_string(), 200))))
}

fn guess(what: &str, value: &Value) -> AppResult<Guess> {
    let guess = read_as(what, known(what, value, &GUESS)?)?;
    guess_may_be_asked(what, &guess)?;
    Ok(guess)
}

fn proposal(value: &Value) -> AppResult<Proposal> {
    read_as("a proposal", known("a proposal", value, &PROPOSAL)?)
}

pub(super) fn needed<'a>(given: &'a Map<String, Value>, name: &str) -> AppResult<&'a str> {
    text(given, name)?.ok_or_else(|| bad(format!("`{name}` is empty")))
}

fn too_many() -> AppError {
    AppError::new("connectorTooMany", MOST)
}

// ---------------------------------------------------------------- A batch, by its books' cards

/// The library, there to be read.
pub(super) fn library_of(shared: &Shared) -> AppResult<PathBuf> {
    let library = crate::library_folder(&shared.data)?;
    if library.is_dir() { Ok(library) } else { Err(AppError::new("libraryUnreachable", library.display())) }
}

/// A batch whose books are named by their cards: one made in Armarius, since it notes them. While its
/// sources are still asked it is not there yet, which is said.
pub(super) fn opened(shared: &Shared, id: &str) -> AppResult<ReviewBatch> {
    let batch = review::load(&shared.data, id).map_err(|error| match shared.searches.of(id) {
        Some(search) if !search.finished => AppError::new("alreadyRunning", "the sources are still being asked for this batch"),
        _ => error,
    })?;
    if !batch.library_ids || batch.cards.is_empty() {
        return Err(AppError::new("proposalRefused", "batch: it was made by an earlier Armarius or by the reference scripts, and does not name its books"));
    }
    let cards: Vec<&str> = batch.cards.values().map(String::as_str).collect();
    if !is_of(shared, &rules::library_id(&library_of(shared)?)?, batch.library.as_deref(), &cards)? {
        return Err(AppError::new("notFound", tidy(id, 200)));
    }
    Ok(batch)
}

/// Whether a batch is of the library whose id this is. One made before a batch noted its library is
/// the one's that has a book of it.
fn is_of(shared: &Shared, library: &str, noted: Option<&str>, cards: &[&str]) -> AppResult<bool> {
    if let Some(noted) = noted {
        return Ok(noted == library);
    }
    for card in cards {
        if of_the_index(&shared.data, INDEX_READY, || index::by_card_id(&shared.data, card))?.is_some() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The batches of the library that is open, the newest first. (The window lists every one: the
/// user knows whose each is.)
pub(super) fn of_this_library(shared: &Shared, library: &Path) -> AppResult<Vec<BatchSummary>> {
    let library = rules::library_id(library)?;
    let mut all = Vec::new();
    // (one prepared by the reference scripts names its books by calibre's numbers: it is the user's)
    for batch in review::list(&shared.data).into_iter().filter(|batch| batch.source.is_empty()) {
        let cards: Vec<&str> = batch.cards.iter().map(String::as_str).collect();
        if is_of(shared, &library, batch.library.as_deref(), &cards)? {
            all.push(batch);
        }
    }
    Ok(all)
}

/// The number a book has in a batch, by its card's id.
fn number_of(batch: &ReviewBatch, book: &str) -> Option<i64> {
    batch.cards.iter().find(|(_, card)| *card == book).map(|(number, _)| *number)
}

/// Where the user is with a book: "pending", "validated" or "written".
fn state_of(batch: &ReviewBatch, number: i64) -> &'static str {
    match batch.choices.get(&number).map_or("", |choice| choice.status.as_str()) {
        "validated" => "validated",
        "applied" => "written",
        _ => "pending",
    }
}

fn codes(flags: &[Message]) -> Vec<String> {
    flags.iter().take(20).map(|flag| tidy(&flag.code, 40)).collect()
}

/// Whether an assistant has something to look at in a book: a flag that puts what is proposed in
/// doubt, or a title to choose; not one the user has settled.
/// (Those no source knew are read too, whatever their flags: `unknown`.)
fn to_read(batch: &ReviewBatch, d: &Decision) -> bool {
    let open = d.title_question.as_ref().is_some_and(|question| question.decided != Some(true));
    state_of(batch, d.id) == "pending" && (open || d.flags.iter().any(|flag| flag.code != BY_AN_ASSISTANT && !SAID_ONLY.contains(&flag.code.as_str())))
}

/// The sources' answers about a book of a batch, as they are kept and as the engine reads them.
fn answers(shared: &Shared, id: &str, number: i64) -> AppResult<(Value, Evidence)> {
    let file = review::cand_dir(&shared.data, id).join(format!("{number}.json"));
    let bad_file = |error: serde_json::Error| AppError::new("badBatchFile", format!("{}: {error}", file.display()));
    let raw: Value = serde_json::from_slice(&std::fs::read(&file)?).map_err(bad_file)?;
    let read = serde_json::from_value(raw.clone()).map_err(bad_file)?;
    Ok((raw, read))
}

/// The books of a batch that wait for the user, that no assistant spoke of, and that no source knew.
fn unknown(shared: &Shared, id: &str, batch: &ReviewBatch) -> BTreeSet<i64> {
    let waiting = batch.batch.books.iter().filter(|d| state_of(batch, d.id) == "pending" && !d.flags.iter().any(|flag| flag.code == BY_AN_ASSISTANT));
    waiting.filter(|d| answers(shared, id, d.id).is_ok_and(|(_, read)| !read.known())).map(|d| d.id).collect()
}

/// A card's identifiers, or some of them, as `book_get` gives them.
fn identifiers(of: &BTreeMap<String, String>) -> Value {
    listed(of.iter().take(20).map(|(kind, id)| (kind, tidy(id, 120).into())), "kind", "id")
}

/// What the engine proposes, without the summary's text: it is a source's, and its first lines are
/// in the evidence.
fn proposed(d: &Decision) -> Value {
    let mut out = tidied(&json!(d.proposed));
    if let Some(fields) = out.as_object_mut() {
        fields.remove("commentsHtml");
        fields.remove("identifiersRemoved");
        fields.retain(|_, value| !value.is_null());
        if !d.proposed.identifiers_removed.is_empty() {
            fields.insert("identifiersRemoved".into(), identifiers(&d.proposed.identifiers_removed));
        }
        // (in a series without a number: said, where a number left out would read as one forgotten)
        if d.proposed.series.as_deref().is_some_and(|s| !s.trim().is_empty()) && d.proposed.series_index.is_none() {
            fields.insert("seriesIndex".into(), Value::Null);
        }
        if d.proposed.comments_html.is_some() {
            fields.insert("newSummary".into(), true.into());
        }
    }
    out
}

// ---------------------------------------------------------------- Asking the sources, in the background

/// An asking of the sources, as it stands.
#[derive(Clone, Default)]
pub(super) struct Search {
    batch: String,
    pub(super) done: usize,
    pub(super) total: usize,
    /// The book that last moved, and the source asked: "Mort · ISFDB".
    pub(super) title: String,
    pub(super) finished: bool,
    pub(super) failed: Option<&'static str>,
    pub(super) ended: Option<Instant>,
}

/// The askings an assistant started, the last ones, by their batch.
#[derive(Default)]
pub(super) struct Searches(Mutex<Vec<Arc<Mutex<Search>>>>);

impl Searches {
    fn begin(&self, batch: &str, total: usize) -> Arc<Mutex<Search>> {
        let search = Arc::new(Mutex::new(Search { batch: batch.into(), total, ..Default::default() }));
        let mut all = lock(&self.0);
        // (a batch asked about again: its last asking is the one that counts)
        all.retain(|one| lock(one).batch != batch);
        let over = (all.len() + 1).saturating_sub(REMEMBERED);
        all.drain(..over);
        all.push(search.clone());
        search
    }

    pub(super) fn of(&self, batch: &str) -> Option<Search> {
        lock(&self.0).iter().map(|one| lock(one).clone()).find(|one| one.batch == batch)
    }

    fn running(&self) -> Option<Search> {
        lock(&self.0).iter().map(|one| lock(one).clone()).find(|one| !one.finished)
    }
}

/// Starts asking the sources for a batch, on a thread of its own: `work` is given what to call as it
/// goes. `turn` is held until it ends. For the tools of a whole series too, whose batches are asked
/// about the same way.
pub(super) fn search(
    shared: &Shared,
    turn: crate::Running,
    batch: &str,
    total: usize,
    work: impl FnOnce(&Shared, &(dyn Fn(usize, usize, &str) + Sync)) -> AppResult<()> + Send + 'static,
) -> AppResult<()> {
    let shared = shared.me.upgrade().ok_or_else(|| AppError::new("internal", "the connector is gone"))?;
    let search = shared.searches.begin(batch, total);
    let at = search.clone();
    let started = std::thread::Builder::new().name("organize".into()).spawn(move || {
        #[cfg(test)]
        let _standing = crate::net::testing::searching_for(&shared.data);
        let progress = |done: usize, total: usize, title: &str| {
            {
                let mut at = lock(&at);
                (at.done, at.total) = (at.done.max(done), total);
                if !title.is_empty() {
                    at.title = title.into();
                }
            }
            shared.tell_in_order(Told::Asking { done, total, title: title.into() });
            // turned off by the user on the way: nothing goes on for an assistant that may not
            if shared.allowed(Area::Organize).is_err() {
                shared.collect.cancel.store(true, Ordering::SeqCst);
            }
        };
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&shared, &progress))).unwrap_or_else(|_| Err(AppError::new("internal", "the search in the sources")));
        // (stopped on the way, a batch may still have been made, of the books already done)
        let stopped = shared.collect.cancel.load(Ordering::SeqCst);
        if let Err(error) = &result
            && error.code != "cancelled"
        {
            faults::note_error("connector", error);
        }
        // the turn given back before the end is said: whoever hears of it may ask again at once
        drop(turn);
        let mut at = lock(&at);
        at.failed = result.err().map(|error| error.code).or(stopped.then_some("cancelled"));
        at.ended = Some(Instant::now());
        at.finished = true;
    });
    started.map(drop).map_err(|error| {
        let mut search = lock(&search);
        (search.finished, search.failed) = (true, Some("internal"));
        AppError::new("internal", error)
    })
}

/// The user's own keys for the sources that ask for one.
pub(super) fn keys(data: &Path) -> (Option<String>, Option<String>) {
    let saved = settings::load_for_sources(data);
    (settings::hardcover_token(&saved), settings::google_books_key(&saved))
}

/// What is said of a book, with its id in it.
pub(super) fn named(id: &str, mut said: Value) -> Value {
    said["id"] = id.into();
    said
}

fn start(shared: &Caller, given: &Map<String, Value>) -> AppResult<Answer> {
    let data = &shared.data;
    let library = library_of(shared)?;
    let listed = given.get("books").and_then(Value::as_array).ok_or_else(|| bad("`books` must be a list of books' `id`"))?;
    if listed.len() > MOST {
        return Err(too_many());
    }
    let mut numbers: Vec<i64> = Vec::new();
    let mut by_card: HashMap<&str, i64> = HashMap::new();
    let mut unknown: Vec<String> = Vec::new();
    for book in listed {
        let book = book.as_str().ok_or_else(|| bad("`books` must be a list of books' `id`"))?;
        match of_the_index(data, INDEX_READY, || index::by_card_id(data, book))? {
            Some(place) => {
                if by_card.insert(book, place.id).is_none() {
                    numbers.push(place.id);
                }
            }
            None => unknown.push(tidy(book, 60)),
        }
    }
    if !unknown.is_empty() {
        return Err(AppError::new("bookNotInLibrary", tidy(&unknown.join(", "), 500)));
    }
    if numbers.is_empty() {
        return Err(bad("`books` is empty"));
    }
    let mut guesses: HashMap<i64, Guess> = HashMap::new();
    if let Some(said) = given.get("guesses") {
        for (book, said) in said.as_object().ok_or_else(|| bad("`guesses` must be an object: a book's `id`, then its guess"))? {
            let number = by_card.get(book.as_str()).ok_or_else(|| bad(format!("`guesses` has `{}`, which is not in `books`", plain_id(book))))?;
            guesses.insert(*number, guess(&format!("the guess of {}", plain_id(book)), said)?);
        }
    }
    let now = crate::now_secs();
    let name = text(given, "name")?.map(|name| tidy(name, 100)).filter(|name| !name.is_empty()).unwrap_or_else(|| format!("Assistant {}", &card::iso(now)[..10]));
    let same = super::library::same_ids(&library, data, &by_card.keys().copied().collect::<Vec<_>>())?;
    let turn = shared.collect.take()?;
    let waits = |batch: &&BatchSummary| batch.assistant && batch.applied == 0;
    if of_this_library(shared, &library)?.iter().filter(waits).count() >= MOST_WAITING {
        return Err(enough(format!("{MOST_WAITING} batches you made are already waiting for the user: ask them to review some in \"To organize\", then write or delete them")));
    }
    let mut prepared = gather::prepare(&library, data, &name, &numbers, &guesses).map_err(|error| named_by_card(error, &by_card))?;
    prepared.assistant = true;
    let batch = prepared.id.clone();
    let books = numbers.len();
    search(shared, turn, &batch, books, move |shared, progress| {
        let data = &shared.data;
        let made = gather::collect(&library, data, &prepared, keys(data), now, shared.collect.cancel.clone(), progress)?;
        // (one word for the whole batch: the window then lists it)
        if let Some(first) = made.batch.books.first() {
            shared.tell_in_order(Told::BatchChanged { batch: made.id.clone(), book: first.id });
        }
        Ok(())
    })?;
    let mut value = json!({ "batch": batch });
    if !same.is_empty() {
        // (a list: an id is a card's word, never the name of a field)
        value["sameId"] = same.into_iter().map(|(id, said)| named(&id, said)).collect::<Vec<_>>().into();
    }
    Ok(Answer { value, summary: name, books: Some(books) })
}

/// A book's id, in a sentence of Armarius's: a card may have another word for one, which is not said.
fn plain_id(id: &str) -> String {
    let plain = id.len() <= 60 && !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
    if plain { id.into() } else { "one of the books".into() }
}

/// A guess refused names its book by its number, "(book 12)": here by its card.
fn named_by_card(error: AppError, by_card: &HashMap<&str, i64>) -> AppError {
    let named = by_card.iter().find_map(|(card, number)| Some(format!("{}(book {})", error.detail.strip_suffix(&format!("(book {number})"))?, plain_id(card))));
    AppError { detail: named.unwrap_or(error.detail), ..error }
}

fn ask_again(shared: &Caller, given: &Map<String, Value>) -> AppResult<Answer> {
    let data = &shared.data;
    let library = library_of(shared)?;
    let id = needed(given, "batch")?.to_string();
    let batch = opened(shared, &id)?;
    let number = number_of(&batch, needed(given, "book")?).ok_or_else(|| AppError::new("notFound", "book"))?;
    let guess = guess("`guess`", &given["guess"])?;
    shared.words_asked.may_ask_again(&id)?;
    let turn = shared.collect.take()?;
    // what is refused is refused now, not once the sources were asked
    of_the_index(data, INDEX_READY, || gather::ready_to_ask_again(&library, data, &id, number, &guess)).map_err(|error| match error.code {
        // (its detail is the book's title, which others wrote)
        "bookNotInLibrary" => AppError::new(error.code, tidy(batch.cards.get(&number).map_or("", String::as_str), 60)),
        _ => error,
    })?;
    let summary = tidy(&guess.title, 300);
    let asked = id.clone();
    search(shared, turn, &id, 1, move |shared, progress| {
        let data = &shared.data;
        let said = |title: &str| progress(0, 1, title);
        if gather::ask_again(&library, data, &asked, number, &guess, keys(data), crate::now_secs(), shared.collect.cancel.clone(), &said)? {
            shared.tell_in_order(Told::BatchChanged { batch: asked, book: number });
        }
        progress(1, 1, "");
        Ok(())
    })?;
    shared.words_asked.again(&id);
    Ok(Answer { value: json!({ "batch": id }), summary, books: Some(1) })
}

// ---------------------------------------------------------------- Reading

fn batches(shared: &Caller, given: &Map<String, Value>) -> AppResult<Answer> {
    let all = of_this_library(shared, &library_of(shared)?)?;
    // (a page ends by the name of its last batch: one made since moves none)
    let from = match text(given, "cursor")? {
        None => 0,
        Some(last) => 1 + all.iter().position(|batch| batch.id == last).ok_or_else(|| bad("`cursor` is not one that organize_batches gave, or its batch was deleted: start again without it"))?,
    };
    let mut value = json!({ "total": all.len() });
    // (one whose sources are still asked is in no list yet; a saga's lists are no batch)
    if let Some(search) = shared.searches.running().filter(|search| !search.batch.contains(':')) {
        value["asking"] = search.batch.into();
    }
    let mut room = LONGEST_ANSWER.saturating_sub(length(&value) + 300);
    let mut page: Vec<Value> = Vec::new();
    for (at, batch) in all.iter().enumerate().skip(from) {
        let pending = batch.books.saturating_sub(batch.validated + batch.applied);
        let line = json!({ "batch": batch.id, "name": tidy(&batch.name, 100), "books": batch.books, "pending": pending, "validated": batch.validated, "written": batch.applied });
        let long = length(&line) + 1;
        if page.len() == BATCHES || (long > room && !page.is_empty()) {
            value["next"] = all[at - 1].id.clone().into();
            break;
        }
        room = room.saturating_sub(long);
        page.push(line);
    }
    value["batches"] = page.into();
    Ok(Answer { value, summary: String::new(), books: None })
}

fn status(shared: &Caller, given: &Map<String, Value>) -> AppResult<Answer> {
    let id = needed(given, "batch")?;
    let all = truth(given, "all")?.unwrap_or(false);
    let from = match text(given, "cursor")? {
        None => 0,
        Some(cursor) => cursor.parse::<usize>().map_err(|_| bad("`cursor` is not one that organize_status gave"))?,
    };
    let search = shared.searches.of(id);
    if let Some(search) = search.as_ref().filter(|search| !search.finished) {
        shared.come_back(id);
        let mut value = json!({ "done": search.done, "total": search.total, "finished": false, "warnings": [] });
        if !search.title.is_empty() {
            value["title"] = tidy(&search.title, 200).into();
        }
        return Ok(Answer { value, summary: String::new(), books: None });
    }
    let failed = search.as_ref().and_then(|search| search.failed).map(|code| json!({ "code": code, "message": super::tools::advice(&AppError::new(code, "")) }));
    let batch = match opened(shared, id) {
        Ok(batch) => batch,
        // nothing came of it: no batch, and why
        Err(error) => {
            let (Some(search), Some(failed)) = (search, failed) else { return Err(error) };
            let value = json!({ "done": search.done, "total": search.total, "finished": true, "failed": failed, "warnings": [], "books": [], "toRead": 0 });
            return Ok(Answer { value, summary: String::new(), books: None });
        }
    };
    let books = &batch.batch.books;
    let unknown = unknown(shared, id, &batch);
    let listed = |d: &Decision| to_read(&batch, d) || unknown.contains(&d.id);
    let (done, total) = search.map_or((books.len(), books.len()), |search| (search.done, search.total));
    let mut value = json!({
        "done": done, "total": total, "finished": true, "warnings": tidied(&json!(batch.warnings)),
        "toRead": books.iter().filter(|d| listed(d)).count(),
    });
    if let Some(failed) = failed {
        value["failed"] = failed;
    }
    let mut room = LONGEST_ANSWER.saturating_sub(length(&value) + 100);
    let mut page: Vec<Value> = Vec::new();
    for (at, d) in books.iter().enumerate().skip(from).filter(|(_, d)| all || listed(d)) {
        let Some(card) = batch.cards.get(&d.id) else { continue };
        let mut line = json!({ "id": card, "title": tidy(&d.current.title, 200), "state": state_of(&batch, d.id), "flags": codes(&d.flags) });
        if unknown.contains(&d.id) {
            line["nothingFound"] = true.into();
        }
        let long = length(&line) + 1;
        if page.len() == PAGE || (long > room && !page.is_empty()) {
            // (the books of a batch keep their places: the next page starts at this one)
            value["next"] = at.to_string().into();
            break;
        }
        room = room.saturating_sub(long);
        page.push(line);
    }
    let given = page.len();
    value["books"] = page.into();
    Ok(Answer { value, summary: tidy(&batch.name, 100), books: Some(given) })
}

fn book(shared: &Caller, given: &Map<String, Value>) -> AppResult<Answer> {
    let id = needed(given, "batch")?;
    let batch = opened(shared, id)?;
    let number = number_of(&batch, needed(given, "book")?).ok_or_else(|| AppError::new("notFound", "book"))?;
    let d = batch.batch.books.iter().find(|d| d.id == number).ok_or_else(|| AppError::new("notFound", "book"))?;
    let (raw, read) = answers(shared, id, number)?;
    let mut current = tidied(&json!(d.current));
    if let Some(fields) = current.as_object_mut() {
        fields.remove("cover");
        fields.retain(|_, value| !value.is_null());
        let summary = fields.remove("commentsLen").and_then(|long| long.as_u64()).unwrap_or(0) > 0;
        fields.insert("hasSummary".into(), summary.into());
        if !read.current.identifiers.is_empty() {
            fields.insert("identifiers".into(), identifiers(&read.current.identifiers));
        }
    }
    let mut value = json!({
        "id": batch.cards[&number], "state": state_of(&batch, number), "current": current, "proposed": proposed(d),
        "sources": tidied(&json!(d.sources)), "flags": tidied(&json!(d.flags)), "notes": tidied(&json!(d.notes)),
        "evidence": evidence::cut(&raw, &read, shared.allowed(Area::FirstLines).is_ok()),
    });
    // in a saga's order: what each source's list says of its place
    if !d.places.is_empty() {
        value["places"] = tidied(&json!(d.places));
    }
    if let Some(question) = &d.title_question {
        value["titleQuestion"] = tidied(&json!(question));
    }
    fit(&mut value, &["notes", "sources", "titleQuestion", "current", "flags", "proposed"]);
    Ok(Answer { value, summary: tidy(&d.current.title, 300), books: Some(1) })
}

// ---------------------------------------------------------------- Proposing

/// Why what was said of one book was not taken.
pub(super) fn refused(error: &AppError) -> Value {
    let detail = if super::tools::detail_is_ours(error.code) { tidy(&error.detail, 300) } else { String::new() };
    json!({ "code": error.code, "detail": detail })
}

fn propose(shared: &Caller, given: &Map<String, Value>) -> AppResult<Answer> {
    let data = &shared.data;
    let library = library_of(shared)?;
    let id = needed(given, "batch")?;
    let said = given["books"].as_object().filter(|said| !said.is_empty()).ok_or_else(|| bad("`books` must be an object: a book's `id`, then its proposal"))?;
    if said.len() > MOST {
        return Err(too_many());
    }
    let batch = opened(shared, id)?;
    let mut answers: Vec<Value> = Vec::new();
    let mut not_dropped = false;
    let mut proposals: BTreeMap<i64, Proposal> = BTreeMap::new();
    for (book, said) in said {
        let one = number_of(&batch, book).ok_or_else(|| AppError::new("notFound", "book")).and_then(|number| Ok((number, proposal(said)?)));
        match one {
            Ok((number, proposal)) => drop(proposals.insert(number, proposal)),
            Err(error) => answers.push(named(&tidy(book, 100), refused(&error))),
        }
    }
    if !proposals.is_empty() {
        let decided = {
            // (in its turn among what reads and writes the small files, as the window's own is)
            let _turn = lock(&crate::SMALL_FILES);
            review::propose(data, id, &proposals, &rules::for_a_book(&library)?)?
        };
        for (number, answer) in decided {
            let answer = match answer {
                review::Answer::Kept { changed, decision } => {
                    if changed {
                        shared.tell_in_order(Told::BatchChanged { batch: id.into(), book: number });
                    }
                    let mut answer = json!({ "changed": changed, "proposed": proposed(&decision), "flags": codes(&decision.flags) });
                    // (a flag named and still there: said, or the assistant believes it dropped)
                    let named = &proposals[&number].drop_flags;
                    let stay: Vec<String> = codes(&decision.flags).into_iter().filter(|code| named.contains(code)).collect();
                    if !stay.is_empty() {
                        answer["notDropped"] = stay.into();
                        not_dropped = true;
                    }
                    answer
                }
                review::Answer::Refused { code, detail } => refused(&AppError { code, detail }),
            };
            answers.push(named(&batch.cards[&number], answer));
        }
    }
    let mut value = json!({ "books": answers });
    if not_dropped {
        // (once for the fifty)
        value["whyNotDropped"] = NOT_DROPPED.into();
    }
    if length(&value) > LONGEST_ANSWER {
        for answer in value["books"].as_array_mut().into_iter().flatten() {
            if answer.as_object_mut().is_some_and(|answer| answer.remove("proposed").is_some()) {
                answer["leftOut"] = json!(["proposed"]);
            }
        }
    }
    Ok(Answer { value, summary: tidy(&batch.name, 100), books: Some(said.len()) })
}

// ---------------------------------------------------------------- The user's rules

fn rules_get(shared: &Caller, _: &Map<String, Value>) -> AppResult<Answer> {
    let library = library_of(shared)?;
    let kept = rules::read(&library)?;
    let waiting = rules::waiting(&library, &shared.data)?.len();
    let mut value = json!({ "seriesAliases": [], "tagsProtected": [], "waiting": waiting });
    // (thousands may be kept: as many as an answer holds, and how many were left out)
    let mut room = LONGEST_ANSWER - 300;
    let mut left_out = 0;
    let mut fits = |long: usize| {
        let fits = long <= room;
        room = room.saturating_sub(if fits { long } else { 0 });
        left_out += usize::from(!fits);
        fits
    };
    let tags: Vec<String> = kept.tags_protected.iter().map(|tag| tidy(tag, 60)).filter(|tag| fits(length(&json!(tag)) + 1)).collect();
    let aliases: Vec<(String, Value)> =
        kept.series_aliases.iter().map(|(from, to)| (tidy(from, 200), Value::from(tidy(to, 200)))).filter(|(from, to)| fits(length(&json!(from)) + length(to) + 20)).collect();
    value["seriesAliases"] = listed(aliases, "from", "to");
    value["tagsProtected"] = json!(tags);
    // (as many as fit too, after the rest)
    let sagas: Vec<(String, Value)> =
        kept.sagas.iter().map(|(name, saga)| (tidy(name, 200), Value::from(tidy(&saga.numbers, 20)))).filter(|(name, numbers)| fits(length(&json!(name)) + length(numbers) + 25)).collect();
    if !sagas.is_empty() {
        value["sagas"] = listed(sagas, "name", "numbers");
    }
    if left_out > 0 {
        value["leftOut"] = left_out.into();
    }
    Ok(Answer { value, summary: String::new(), books: None })
}

fn rules_propose(shared: &Caller, given: &Map<String, Value>) -> AppResult<Answer> {
    let library = library_of(shared)?;
    let proposed: rules::RulesProposed = read_as("the rules", given)?;
    let about: Vec<String> = proposed.series_aliases.keys().chain(&proposed.tags_protected).take(5).map(|name| tidy(name, 60)).collect();
    if about.is_empty() {
        return Err(bad("give `seriesAliases` or `tagsProtected`"));
    }
    let waiting = {
        let _turn = lock(&crate::SMALL_FILES);
        rules::propose(&library, &shared.data, &proposed)?.len()
    };
    Ok(Answer { value: json!({ "waiting": waiting }), summary: tidy(&about.join(", "), 150), books: None })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The window's own list of the flags that put nothing in doubt.
    #[test]
    fn what_is_only_said_is_the_same_here_and_in_the_window() {
        let window = include_str!("../../../src/sorting.ts");
        let list = window.split("SAID_ONLY: readonly string[] = [").nth(1).and_then(|rest| rest.split(']').next()).unwrap();
        let codes: Vec<&str> = list.split(',').map(|code| code.trim().trim_matches('"')).filter(|code| !code.is_empty()).collect();
        assert_eq!(codes, SAID_ONLY);
    }

    #[test]
    fn an_assistant_reads_the_books_in_doubt_the_user_has_not_settled() {
        let book = |id: i64, flags: &[&str]| Decision { id, flags: flags.iter().map(|code| Message::new(code)).collect(), ..Default::default() };
        let mut batch = ReviewBatch::default();
        assert!(!to_read(&batch, &book(1, &[])) && !to_read(&batch, &book(1, &["noBetterCover", "noSummary"])));
        assert!(to_read(&batch, &book(1, &["noBetterCover", "noGenre"])));
        // its own words are for the user to look at
        assert!(!to_read(&batch, &book(1, &["aiPlacement"])));
        let mut titles = book(1, &[]);
        titles.title_question = Some(Default::default());
        assert!(to_read(&batch, &titles));
        batch.choices.insert(1, review::BookChoice { status: "validated".into(), ..Default::default() });
        assert!(!to_read(&batch, &titles) && state_of(&batch, 1) == "validated");
    }

    #[test]
    fn what_is_said_of_a_book_is_read_to_the_letter() {
        let said = |value: Value| proposal(&value).map_err(|error| (error.code, error.detail));
        assert!(said(json!({ "proposed": { "series": null }, "reasons": { "series": "Alone." }, "note": null })).unwrap().proposed["series"].is_null());
        for (wrong, says) in [(json!({ "title": "Mort" }), "`title` is not in a proposal"), (json!([]), "a proposal must be an object"), (json!({ "reasons": { "title": 3 } }), "a proposal: ")] {
            let (code, detail) = said(wrong).unwrap_err();
            assert!(code == "connectorBadArgument" && detail.starts_with(says), "{detail}");
        }
        assert_eq!(guess("`guess`", &json!({ "title": "Mort", "authors": ["Terry Pratchett"], "seriesIndex": 4 })).unwrap().series_index, Some(4.0));
        assert!(guess("`guess`", &json!({ "title": "Mort", "author": "Terry Pratchett" })).unwrap_err().detail.contains("`author`"));
        assert!(guess("`guess`", &json!({ "title": "Mort", "seriesIndex": "4" })).is_err());
    }

    #[test]
    fn the_askings_remembered_are_the_last_ones() {
        let searches = Searches::default();
        for n in 0..REMEMBERED + 5 {
            lock(&searches.begin(&format!("batch-{n}"), 1)).finished = true;
        }
        assert!(searches.of("batch-4").is_none() && searches.of("batch-5").is_some() && searches.running().is_none());
        searches.begin("batch-9", 3);
        assert_eq!((searches.running().map(|one| one.total), lock(&searches.0).len()), (Some(3), REMEMBERED));
    }
}
