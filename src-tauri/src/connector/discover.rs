//! "You might like", as tools (docs/CONNECTOR.md): an assistant reads what is shown to the user and
//! what they said was not for them, then proposes books the library does not have. What is kept, and
//! how a book is checked, is `crate::discover`.
//!
//! What can be told from the library and the list is told at once: a book it has, one said "not for
//! me", one shown already. The others are checked behind the call, one after the other, on a thread
//! that ends with the last: a source takes some seconds a book, twenty books a minute or two. What
//! waits is in memory: Armarius closed, or the area turned off, it is dropped.
//!
//! The window's three commands are here too: they are the user's, and work with the area off.

use super::asked::{enough, has_an_address, may_be_asked};
use super::caller::Caller;
use super::library::{INDEX_READY, of_the_index};
use super::organize::{keys, library_of, refused};
use super::tools::{Effect, LONGEST_ANSWER, Tool, bad, length, tidy};
use super::{Answer, Area, Connector, Shared, Told, lock};
use crate::calibre::Book;
use crate::discover::{self, Checked, Kept, MOST, Refusal, Shelf, Sources, Store, Suggestion, same_book};
use crate::error::{AppError, AppResult};
use crate::faults;
use crate::folder::find::language_key;
use crate::folder::{index, rules};
use crate::sorting::collect::Net;
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The books a call takes, and those checked in an hour for every assistant together.
const A_CALL: usize = 20;
pub(super) const AN_HOUR: usize = 100;
const HOUR: Duration = Duration::from_secs(3_600);
/// The longest title, name, series and sentence, in characters, and the most names and books.
const TITLE: usize = 200;
const NAME: usize = 100;
const SERIES: usize = 120;
const REASON: usize = 300;
const FEW: usize = 5;
/// What a call that waits for the end of the checks waits for (`Caller::come_back`): no batch has
/// this name.
pub(super) const CHECKS: &str = "discover: checks";
/// How long the changes of the library are let come before the list is looked through again.
const SETTLES: Duration = if cfg!(test) { Duration::from_millis(20) } else { Duration::from_secs(1) };
/// Has the sources asked, and adds to a list; twice the same is refused the second time.
const PROPOSES: Effect = Effect { read_only: false, idempotent: false, open_world: true };

pub static TOOLS: [Tool; 2] = [
    Tool {
        name: "discover_get",
        title: "What \"You might like\" shows",
        description: "The books already suggested to the user, which the library does not have (`shown`, `most` at once), those they said were not for them (`notForMe`: never propose one again), and those the last check refused (`refused`; `discoverUnknown`: no source knows such a book). \
                      Read it before discover_propose, and again after until `checking` is 0: the call itself waits, and twenty books can take minutes. Do not propose them again meanwhile.",
        area: Area::Discover,
        effect: Effect::READS,
        takes: || json!({}),
        required: &[],
        ours: &["refused.code"],
        run: get,
    },
    Tool {
        name: "discover_propose",
        title: "Suggest books the user might like",
        description: "Suggests books the library does not have, twenty a call, each from one to five books it has. Only books that exist: each is then looked up in online catalogues, and one that none knows is not shown. \
                      Refused at once, by `code`: discoverOwned (the library has it), discoverNotForMe, discoverShown. No address, price or shop: Armarius finds those. Nothing is written in the library.",
        area: Area::Discover,
        effect: PROPOSES,
        takes: || {
            json!({
                "books": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "title": { "type": "string", "description": "As on the cover, in the language to read it in" },
                            "authors": { "type": "array", "items": { "type": "string" } },
                            "series": { "type": "string" },
                            "seriesIndex": { "type": "number" },
                            "language": { "type": "string", "description": "The language of that edition (fr, en...); if left out, that of the first book in `because`" },
                            "published": { "type": "integer", "description": "The year" },
                            "reason": { "type": "string", "description": "Why this user might like it, in their language: 300 characters at most, shown to them" },
                            "because": { "type": "array", "items": { "type": "string" }, "description": "The `id` of each library book it comes from, one to five" }
                        },
                        "required": ["title", "authors", "reason", "because"],
                        "additionalProperties": false
                    },
                    "description": "Twenty at most"
                }
            })
        },
        required: &["books"],
        ours: &["refused.code"],
        run: propose,
    },
];

// ---------------------------------------------------------------- What is being checked

struct Waiting {
    library: String,
    book: Suggestion,
    by: String,
}

/// The checks under way. Its lock is held while the list's file is changed, so that a book is
/// always either being checked or on the list for who looks at both.
#[derive(Default)]
pub(super) struct Discover(Mutex<Checks>, Asking);

/// Held by the thread that checks for as long as it lives: one that starts while a stopped one
/// still waits for a source's answer waits for it to end, so that one client asks at a time.
#[derive(Default)]
struct Asking(Mutex<()>);

#[derive(Default)]
struct Checks {
    waiting: VecDeque<Waiting>,
    /// The one the sources are asked about now.
    now: Option<(String, Suggestion)>,
    /// Stops the thread that checks; None when there is none.
    running: Option<Arc<AtomicBool>>,
    /// When a book was taken, for the hour's bound.
    taken: Vec<Instant>,
    /// The library changed: a thread is to look through the list (`Shared::books_came`).
    came: bool,
}

impl Checks {
    fn count(&self) -> usize {
        self.waiting.len() + usize::from(self.now.is_some())
    }

    /// Drops all that is being checked.
    fn stop(&mut self) {
        if let Some(running) = self.running.take() {
            running.store(true, Ordering::SeqCst);
        }
        self.waiting.clear();
        self.now = None;
    }

    /// Drops what is being checked for this library. The thread goes on with what waits for the
    /// others; what it is asking about for this one is not kept (`check_all`).
    fn forget(&mut self, library: &str) {
        self.waiting.retain(|one| one.library != library);
        if self.now.as_ref().is_some_and(|(of, _)| of == library) {
            self.now = None;
        }
    }

    /// Whether this one is being checked.
    fn holds(&self, library: &str, book: &Suggestion) -> bool {
        let titles = std::slice::from_ref(&book.title);
        let all = self.waiting.iter().map(|one| (&one.library, &one.book)).chain(self.now.iter().map(|(of, one)| (of, one)));
        all.filter(|(of, _)| *of == library).any(|(_, one)| same_book(titles, &book.authors, std::iter::once(&one.title), &one.authors))
    }
}

impl Discover {
    pub(super) fn checking(&self) -> usize {
        lock(&self.0).count()
    }
}

fn is_running(stop: &AtomicBool) -> bool {
    !stop.load(Ordering::SeqCst)
}

/// The library's id, and its books, once the index is that library's.
fn books_of(shared: &Shared) -> AppResult<(String, Vec<Book>)> {
    let library = rules::library_id(&library_of(shared)?)?;
    let data = &shared.data;
    let books = of_the_index(data, INDEX_READY, || if index::holds(data, &library) { index::slim(data) } else { Err(AppError::new("searchNotReady", "")) })?;
    Ok((library, books))
}

// ---------------------------------------------------------------- The tools

/// As many of these as there is room for, and how many are left.
fn some(lines: impl Iterator<Item = Value>, room: &mut usize) -> (Vec<Value>, usize) {
    let (mut given, mut left) = (Vec::new(), 0);
    for line in lines {
        let long = length(&line) + 1;
        if left > 0 || long > *room {
            left += 1;
        } else {
            *room -= long;
            given.push(line);
        }
    }
    (given, left)
}

fn names(authors: &[String]) -> Vec<String> {
    authors.iter().take(FEW).map(|name| tidy(name, NAME)).collect()
}

fn get(shared: &Caller, _: &Map<String, Value>) -> AppResult<Answer> {
    let library = rules::library_id(&library_of(shared)?)?;
    let (checking, store) = {
        let checks = lock(&shared.discover.0);
        (checks.count(), discover::load(&shared.data)?)
    };
    if checking > 0 {
        shared.come_back(CHECKS);
    }
    let shown = store.suggestions.iter().filter(|kept| kept.library == library).map(|kept| {
        let mut line = json!({ "id": kept.id, "title": tidy(&kept.book.title, TITLE), "authors": names(&kept.book.authors) });
        if let Some(series) = &kept.book.series {
            line["series"] = tidy(series, SERIES).into();
        }
        if let Some(index) = kept.book.series_index {
            line["seriesIndex"] = index.into();
        }
        line
    });
    let refused = store.refused.iter().rev().map(|one| json!({ "title": tidy(&one.title, TITLE), "code": one.code, "detail": tidy(&one.detail, 300) }));
    // (the last said first: a list of years does not fit in one answer, and is held to all the same)
    let not_for_me = store.not_for_me.iter().rev().map(|one| json!({ "title": tidy(&one.title, TITLE), "authors": names(&one.authors) }));
    // (each list has a share kept for it, and what those before it left)
    let share = (LONGEST_ANSWER - 300) / 3;
    let mut room = share;
    let (shown, shown_left) = some(shown, &mut room);
    room += share;
    let (refused, refused_left) = some(refused, &mut room);
    room += share;
    let (not_for_me, not_for_me_left) = some(not_for_me, &mut room);
    let books = shown.len();
    let mut value = json!({ "checking": checking, "shown": shown, "notForMe": not_for_me, "refused": refused, "most": MOST });
    if shown_left + refused_left + not_for_me_left > 0 {
        value["leftOut"] = json!({ "shown": shown_left, "refused": refused_left, "notForMe": not_for_me_left });
    }
    Ok(Answer { value, summary: String::new(), books: Some(books) })
}

/// A text of a suggestion, on one line.
fn text_of(given: &Map<String, Value>, field: &str, longest: usize) -> AppResult<Option<String>> {
    match given.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) if text.trim().chars().count() > longest => Err(bad(format!("`{field}` is too long: {longest} characters at most"))),
        Some(Value::String(text)) => Ok(Some(text.trim().to_string()).filter(|text| !text.is_empty())),
        Some(_) => Err(bad(format!("`{field}` must be a text"))),
    }
}

fn texts_of(given: &Map<String, Value>, field: &str, longest: usize) -> AppResult<Vec<String>> {
    let listed: Option<Vec<&str>> = given.get(field).and_then(Value::as_array).and_then(|list| list.iter().map(Value::as_str).collect());
    let mut listed: Vec<String> = listed.unwrap_or_default().into_iter().map(|text| text.trim().to_string()).filter(|text| !text.is_empty()).collect();
    let mut seen = HashSet::new();
    listed.retain(|text| seen.insert(text.clone()));
    if listed.is_empty() || listed.len() > FEW || listed.iter().any(|text| text.chars().count() > longest) {
        return Err(bad(format!("`{field}` must be a list of one to {FEW} texts, {longest} characters each at most")));
    }
    Ok(listed)
}

/// A suggestion as it was given, held to its bounds. The title, the authors and the series are words
/// an assistant chooses, and the first two leave the computer: they are held as a guess's are.
fn suggestion(given: &Value) -> AppResult<Suggestion> {
    const FIELDS: [&str; 8] = ["title", "authors", "series", "seriesIndex", "language", "published", "reason", "because"];
    let given = given.as_object().ok_or_else(|| bad("each book must be an object with `title`, `authors`, `reason` and `because`"))?;
    if let Some(field) = given.keys().find(|field| !FIELDS.contains(&field.as_str())) {
        return Err(bad(format!("`{}` is not a field of a book, which has: {}", tidy(field, 40), FIELDS.join(", "))));
    }
    let needed = |field: &str, longest: usize| text_of(given, field, longest)?.ok_or_else(|| bad(format!("`{field}` is missing")));
    let title = needed("title", TITLE)?;
    may_be_asked("`title`", &title)?;
    let authors = texts_of(given, "authors", NAME)?;
    authors.iter().try_for_each(|author| may_be_asked("`authors`", author))?;
    let series = text_of(given, "series", SERIES)?;
    if let Some(series) = &series {
        may_be_asked("`series`", series)?;
    }
    let reason = needed("reason", REASON)?;
    if has_an_address(&reason) {
        return Err(bad("`reason` holds an address: write a sentence for the user, Armarius finds the shops itself"));
    }
    let series_index = match given.get("seriesIndex") {
        None | Some(Value::Null) => None,
        Some(index) => Some(index.as_f64().filter(|index| (0.0..100_000.0).contains(index)).ok_or_else(|| bad("`seriesIndex` must be a number"))?),
    };
    let published = match given.get("published") {
        None | Some(Value::Null) => None,
        Some(year) => Some(year.as_i64().filter(|year| (-3_000..3_000).contains(year)).and_then(|year| i32::try_from(year).ok()).ok_or_else(|| bad("`published` must be a year, as a number"))?),
    };
    let language = match text_of(given, "language", 35)? {
        None => None,
        // (a code: what the sources are asked with, and the window knows)
        Some(language) => {
            Some(language_key(&language).filter(|code| code.len() <= 3 && code.bytes().all(|b| b.is_ascii_lowercase())).ok_or_else(|| bad("`language` must be a code, such as fr or en"))?)
        }
    };
    Ok(Suggestion { title: tidy(&title, TITLE), authors: names(&authors), series, series_index, language, published, reason: tidy(&reason, REASON), because: texts_of(given, "because", 100)? })
}

fn propose(shared: &Caller, given: &Map<String, Value>) -> AppResult<Answer> {
    let said = given["books"].as_array().filter(|said| !said.is_empty()).ok_or_else(|| bad("`books` must be a list of books, each an object"))?;
    if said.len() > A_CALL {
        return Err(AppError::new("connectorTooMany", A_CALL));
    }
    let (library, books) = books_of(shared)?;
    let numbers: HashMap<&str, i64> = books.iter().filter_map(|book| Some((book.uuid.as_deref()?, book.id))).collect();
    let shelf = Shelf::new(&books);
    // each as it is said, and why it is not taken when the library alone tells it
    let mut read: Vec<(String, AppResult<Suggestion>)> = Vec::new();
    for one in said {
        let title = tidy(one["title"].as_str().unwrap_or(""), 100);
        let book = suggestion(one).and_then(|mut book| {
            if let Some(unknown) = book.because.iter().find(|id| !numbers.contains_key(id.as_str())) {
                return Err(AppError::new("bookNotInLibrary", tidy(unknown, 100)));
            }
            if let Some(owned) = shelf.has(&book.title, &[], &book.authors) {
                return Err(AppError::new("discoverOwned", tidy(&owned.title, 200)));
            }
            if book.language.is_none() {
                let first = index::books(&shared.data, &[numbers[book.because[0].as_str()]])?;
                let language = first.first().and_then(|book| book.languages.first()).and_then(|language| language_key(language));
                book.language = Some(language.unwrap_or_else(|| "en".into()));
            }
            Ok(book)
        });
        read.push((title, book));
    }
    let by = lock(&shared.hosts).iter().find(|(number, _)| *number == shared.connection).map(|(_, host)| host.name.clone()).unwrap_or_default();
    let (taken, refusals, checking) = {
        let mut checks = lock(&shared.discover.0);
        shared.awaited()?;
        shared.allowed(Area::Discover)?;
        let store = discover::load(&shared.data)?;
        let shown = store.suggestions.iter().filter(|kept| kept.library == library).count();
        checks.taken.retain(|at| at.elapsed() < HOUR);
        let (mut taken, mut refusals) = (Vec::new(), Vec::new());
        for (title, book) in read {
            let book = book.and_then(|book| {
                if let Some((code, detail)) = store.refuses(&library, std::slice::from_ref(&book.title), &book.authors) {
                    return Err(AppError::new(code, detail));
                }
                let earlier = |one: &Suggestion| same_book(std::slice::from_ref(&one.title), &one.authors, std::iter::once(&book.title), &book.authors);
                if checks.holds(&library, &book) || taken.iter().any(earlier) {
                    return Err(AppError::new("discoverShown", "already being checked"));
                }
                if shown + checks.count() + taken.len() >= MOST {
                    return Err(enough(format!("{MOST} books are shown or being checked, which is the limit: the user makes room with \"Not for me\" or by emptying the list")));
                }
                if checks.taken.len() + taken.len() >= AN_HOUR {
                    let left = checks.taken.first().map_or(60, |first| (HOUR.saturating_sub(first.elapsed())).as_secs() / 60 + 1);
                    return Err(enough(format!("the sources are asked about {AN_HOUR} suggestions an hour at most: the next one in {left} min")));
                }
                Ok(book)
            });
            match book {
                Ok(book) => taken.push(book),
                Err(error) => refusals.push((title, error)),
            }
        }
        let count = taken.len();
        if count > 0 {
            if checks.count() == 0 {
                discover::change(&shared.data, |store| store.refused.clear())?;
            }
            checks.taken.extend(std::iter::repeat_n(Instant::now(), count));
            checks.waiting.extend(taken.into_iter().map(|book| Waiting { library: library.clone(), book, by: by.clone() }));
            if checks.running.is_none() {
                let stop = Arc::new(AtomicBool::new(false));
                checks.running = Some(stop.clone());
                let shared = shared.shared.clone();
                if let Err(error) = std::thread::Builder::new().name("discover".into()).spawn(move || check_all(&shared, &stop)) {
                    checks.stop();
                    return Err(error.into());
                }
            }
        }
        (count, refusals, checks.count())
    };
    if taken > 0 {
        shared.tell_in_order(Told::DiscoverChanged);
    }
    let refusals: Vec<Value> = refusals
        .into_iter()
        .map(|(title, error)| {
            let mut line = refused(&error);
            line["title"] = title.into();
            line
        })
        .collect();
    let value = json!({ "taken": taken, "refused": refusals, "checking": checking });
    Ok(Answer { value, summary: String::new(), books: Some(taken) })
}

// ---------------------------------------------------------------- The thread that checks

/// Checks what waits, one book after the other, until nothing does or it is stopped.
fn check_all(shared: &Shared, stop: &Arc<AtomicBool>) {
    #[cfg(test)]
    let _standing = crate::net::testing::searching_for(&shared.data);
    // (one client for them all: it keeps to each source's pause)
    let _asking = lock(&shared.discover.1.0);
    let mut sources = Sources::new(Net::new(stop.clone(), None, keys(&shared.data).1));
    loop {
        let next = {
            let mut checks = lock(&shared.discover.0);
            if !is_running(stop) {
                return;
            }
            let Some(next) = checks.waiting.pop_front() else {
                checks.running = None;
                return;
            };
            checks.now = Some((next.library.clone(), next.book.clone()));
            next
        };
        // (while "To organize" asks the same sources, it is let finish: their pauses are its own)
        while is_running(stop) && shared.collect.running.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(200));
        }
        let checked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check(shared, &mut sources, &next)));
        let checked = checked.unwrap_or_else(|_| Err(AppError::new("internal", "the check of a suggestion")));
        {
            let mut checks = lock(&shared.discover.0);
            if !is_running(stop) {
                return;
            }
            // (forgotten meanwhile, it is not kept)
            if checks.now.take().is_some()
                && let Err(error) = keep(shared, next, checked)
            {
                faults::note_error("discover", &error);
            }
        }
        shared.tell_in_order(Told::DiscoverChanged);
    }
}

/// What the sources gave of it; an error is why it is not shown.
fn check(shared: &Shared, sources: &mut Sources, next: &Waiting) -> AppResult<discover::Known> {
    let still = |library: &str| if library == next.library { Ok(()) } else { Err(AppError::new("cancelled", "another library was opened")) };
    // (no source is asked for a library that is no longer open: what waits for it goes at once)
    still(&rules::library_id(&library_of(shared)?)?)?;
    let known = match sources.check(&next.book) {
        Checked::Known(known) => known,
        Checked::Stopped => return Err(AppError::new("cancelled", "")),
        Checked::Unknown { asked, silent } => {
            let mut said = Vec::new();
            if !asked.is_empty() {
                said.push(format!("asked: {}", asked.join(", ")));
            }
            if !silent.is_empty() {
                said.push(format!("did not answer: {}", silent.join(", ")));
            }
            return Err(AppError::new("discoverUnknown", said.join("; ")));
        }
    };
    // (under the titles it has elsewhere too: the library may have it in another language)
    let (library, books) = books_of(shared)?;
    still(&library)?;
    if let Some(owned) = Shelf::new(&books).has(&next.book.title, &known.titles, &next.book.authors) {
        return Err(AppError::new("discoverOwned", tidy(&owned.title, 200)));
    }
    Ok(known)
}

/// Puts it on the list, or among those refused.
fn keep(shared: &Shared, next: Waiting, checked: AppResult<discover::Known>) -> AppResult<()> {
    discover::change(&shared.data, |store: &mut Store| {
        let Waiting { library, book, by } = next;
        let checked = checked.and_then(|known| {
            let titles: Vec<String> = std::iter::once(&book.title).chain(&known.titles).cloned().collect();
            store.refuses(&library, &titles, &book.authors).map_or(Ok(known), |(code, detail)| Err(AppError::new(code, detail)))
        });
        match checked {
            Ok(known) => store.suggestions.push(Kept { id: uuid::Uuid::new_v4().to_string(), library, book, by, at: crate::now_secs(), known }),
            Err(error) if error.code == "cancelled" => {}
            Err(error) => {
                if !super::tools::detail_is_ours(error.code) {
                    faults::note_error("discover", &error);
                }
                let said = refused(&error);
                store.refused.push(Refusal { title: book.title, code: error.code.into(), detail: said["detail"].as_str().unwrap_or("").into() });
            }
        }
    })
}

// ---------------------------------------------------------------- The window's

/// A book the suggestion comes from.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Because {
    /// Its number in the index, by which the window opens a book (an assistant gave its card's id).
    pub id: i64,
    pub title: String,
}

/// A suggestion as the window shows it.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Shown {
    pub id: String,
    pub title: String,
    pub authors: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub series: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub series_index: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub published: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub publisher: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub isbn: Option<String>,
    pub reason: String,
    pub because: Vec<Because>,
    pub by: String,
    pub at: i64,
    pub source: String,
}

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Discovered {
    /// How many are being checked.
    pub checking: usize,
    /// The newest first.
    pub suggestions: Vec<Shown>,
}

impl Shared {
    /// The area as it now is: turned off, nothing more is checked for an assistant.
    pub(super) fn discover_allowed(&self) {
        if self.allowed(Area::Discover).is_err() {
            let stopped = {
                let mut checks = lock(&self.discover.0);
                let stopped = checks.count() > 0;
                checks.stop();
                stopped
            };
            if stopped {
                self.tell_in_order(Told::DiscoverChanged);
            }
        }
    }

    fn discovered(&self) -> AppResult<Discovered> {
        let library = match library_of(self).and_then(|library| rules::library_id(&library)) {
            Ok(library) => library,
            // (the window says that by itself)
            Err(error) if matches!(error.code, "noLibraryFolder" | "libraryUnreachable") => return Ok(Discovered::default()),
            Err(error) => return Err(error),
        };
        let (checking, store) = {
            let checks = lock(&self.discover.0);
            (checks.count(), discover::load(&self.data)?)
        };
        let of_it: Vec<Kept> = store.suggestions.into_iter().filter(|kept| kept.library == library).collect();
        if of_it.is_empty() {
            return Ok(Discovered { checking, suggestions: Vec::new() });
        }
        // (while the library is read again, no title is known: the window is told once it is)
        let numbers = index::ids_by_uuid(&self.data).unwrap_or_default();
        let named: HashSet<i64> = of_it.iter().flat_map(|kept| &kept.book.because).filter_map(|id| numbers.get(id).copied()).collect();
        let books = index::books(&self.data, &named.into_iter().collect::<Vec<_>>()).unwrap_or_default();
        let titles: HashMap<String, (i64, String)> = books.into_iter().filter_map(|book| Some((book.uuid?, (book.id, book.title)))).collect();
        let shown = of_it.into_iter().rev().map(|Kept { id, book, by, at, known, .. }| Shown {
            id,
            title: book.title,
            authors: book.authors,
            series: book.series,
            series_index: book.series_index,
            language: book.language,
            published: known.published.or(book.published),
            publisher: known.publisher,
            isbn: known.isbn,
            reason: book.reason,
            because: book.because.into_iter().filter_map(|id| titles.get(&id).map(|(id, title)| Because { id: *id, title: title.clone() })).collect(),
            by,
            at,
            source: known.source,
        });
        Ok(Discovered { checking, suggestions: shown.collect() })
    }

    /// Takes the books the library now has off the list. True when there is a list: what it says of
    /// the library's books may have changed too.
    fn look_through(&self) -> AppResult<bool> {
        let listed = {
            let _checks = lock(&self.discover.0);
            discover::load(&self.data)?
        };
        if listed.suggestions.is_empty() {
            return Ok(false);
        }
        let (library, books) = books_of(self)?;
        let shelf = Shelf::new(&books);
        let _checks = lock(&self.discover.0);
        discover::change(&self.data, |store| {
            store.suggestions.retain(|kept| kept.library != library || shelf.has(&kept.book.title, &kept.known.titles, &kept.book.authors).is_none());
        })?;
        Ok(true)
    }
}

impl Connector {
    pub fn discover_list(&self) -> AppResult<Discovered> {
        self.shared.discovered()
    }

    /// The user's word: it leaves the list, and no assistant proposes it again. One that left it
    /// meanwhile is no error.
    pub fn discover_not_for_me(&self, id: &str) -> AppResult<Discovered> {
        {
            let _checks = lock(&self.shared.discover.0);
            discover::change(&self.shared.data, |store| store.not_for_me(id, crate::now_secs()))?;
        }
        self.shared.tell_in_order(Told::DiscoverChanged);
        self.shared.discovered()
    }

    /// Empties the list of this library, what is being checked with it; what was said "not for me"
    /// is kept.
    pub fn discover_forget(&self) -> AppResult<Discovered> {
        let library = rules::library_id(&library_of(&self.shared)?)?;
        {
            let mut checks = lock(&self.shared.discover.0);
            checks.forget(&library);
            discover::change(&self.shared.data, |store| {
                store.suggestions.retain(|kept| kept.library != library);
                store.refused.clear();
            })?;
        }
        self.shared.tell_in_order(Told::DiscoverChanged);
        self.shared.discovered()
    }

    /// The library's books changed: those of the list it now has leave it. On a thread of its own,
    /// once for all that changes within a moment (a folder taken in changes the index at each book).
    pub fn books_came(&self) {
        if std::mem::replace(&mut lock(&self.shared.discover.0).came, true) {
            return;
        }
        let shared = self.shared.clone();
        let started = std::thread::Builder::new().name("discover".into()).spawn(move || {
            std::thread::sleep(SETTLES);
            // (before the look: what changes during it is looked at again)
            lock(&shared.discover.0).came = false;
            match shared.look_through() {
                Ok(true) => shared.tell_in_order(Told::DiscoverChanged),
                Ok(false) => {}
                // (no library, or one still being read: the end of its reading comes here again)
                Err(error) if matches!(error.code, "noLibraryFolder" | "libraryUnreachable" | "searchNotReady") => {}
                Err(error) => faults::note_error("discover", &error),
            }
        });
        if started.is_err() {
            lock(&self.shared.discover.0).came = false;
        }
    }
}
