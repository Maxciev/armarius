//! Starting a "To sort" batch from books of the library: the sources are asked about each book
//! (`sorting::collect`), and what they answer is kept in Armarius's data folder, where the
//! arbitration engine reads it. The library itself is only read.

use super::card::{COVER_FILE, Card, own_file};
use super::{apply, index, rules};
use crate::error::{AppError, AppResult};
use crate::series_search::{self, Lists};
use crate::sorting::collect::{Net, collect_book};
use crate::sorting::evidence::{Current, Guess};
use crate::sorting::isfdb::Authors;
use crate::sorting::order::{self, OrderList, OrderProposed};
use crate::sorting::proposal::checked_guess;
use crate::sorting::review::{self, Answer, Ordered, ReviewBatch, ToOrder, Whose};
use crate::sorting::{ListPlace, Message};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// How many books are searched at the same time. The pauses each source asks for are shared
/// between them, so more would not go faster.
const WORKERS: usize = 3;

/// The book as the sources need to know it (the shape of the reference scripts' book list),
/// and the file whose text can be read. `guess`: who an assistant says the book is.
pub fn describe(library: &Path, id: i64, folder: &str, card: &Card, guess: Option<&Guess>) -> (Value, Option<PathBuf>) {
    let dir = library.join(folder);
    let cover = dir.join(COVER_FILE);
    let size = image::ImageReader::open(&cover).ok().and_then(|r| r.with_guessed_format().ok()).and_then(|r| r.into_dimensions().ok());
    let formats: Vec<Value> = card.files.iter().map(|f| json!({ "fmt": f.format, "name": f.name.rsplit_once('.').map(|(stem, _)| stem).unwrap_or(&f.name) })).collect();
    let mut current = json!({
        "id": id,
        "title": card.title,
        "authors": card.authors,
        "series": card.series.as_ref().map(|s| s.name.clone()),
        "series_index": card.series.as_ref().and_then(|s| s.index),
        "cycle": card.cycle.as_ref().map(|c| c.name.clone()),
        "cycle_index": card.cycle.as_ref().and_then(|c| c.index),
        "pubdate": card.published,
        "publisher": card.publisher,
        "tags": card.tags,
        "languages": card.languages,
        "identifiers": card.identifiers,
        "comments_len": card.description.as_ref().map_or(0, |d| d.chars().count()),
        "formats": formats,
        "path": folder,
        "has_cover": cover.is_file(),
        "cover": size.map(|(w, h)| json!({ "w": w, "h": h, "bytes": fs::metadata(&cover).map(|m| m.len()).unwrap_or(0) })),
    });
    if let Some(guess) = guess {
        current["guess"] = json!(guess);
    }
    // the surest of its files whose text is read (an EPUB first, a PDF last): its first pages
    // give the ISBN and the language
    let readable = crate::bookfile::TEXT_FORMATS.iter().filter_map(|format| card.files.iter().find(|f| f.format.eq_ignore_ascii_case(format))).find_map(|f| own_file(&dir, &f.name));
    (current, readable)
}

/// The most books of a saga put in order in one call.
pub const MOST_IN_ORDER: usize = 200;

/// Puts books of the library (by their numbers there) in a saga's order, as an assistant says it: a
/// batch to review, or more books in one (`sorting::order`). No source is asked: the places are those
/// of the lists read before (`series_search::ask`), without which an order is refused.
pub fn put_in_order(library: &Path, data: &Path, said: &OrderProposed, now: i64) -> AppResult<Ordered> {
    let refused = |why: String| AppError::new("proposalRefused", why);
    if said.books.is_empty() || said.books.len() > MOST_IN_ORDER {
        return Err(refused(format!("books: {}, from 1 to {MOST_IN_ORDER} a call", said.books.len())));
    }
    let rules = rules::for_a_book(library)?;
    let mut order = order::checked(said, &review::own_config(&rules, now))?;
    if order.listed_as.is_empty()
        && let Some(batch) = &said.batch
    {
        order.listed_as = review::load(data, batch)?.order.map(|order| order.listed_as).unwrap_or_default();
    }
    let names = if order.listed_as.is_empty() { vec![order.name.clone()] } else { order.listed_as.clone() };
    let Lists { lists, failed } = series_search::read_under(data, &names, now)
        .map_err(|name| refused(format!("listedAs: no source was asked about \"{name}\" these last days: read the lists of the series first, and say here the name they were read under")))?;
    order.lists = lists.iter().map(|list| OrderList { source: list.source.clone(), name: list.name.clone(), numbers: list.numbers.clone(), works: list.works.len() }).collect();

    let numbers: Vec<i64> = said.books.keys().copied().collect();
    let books = index::books(data, &numbers)?;
    let finder = series_search::Finder::new(&books);
    let placed: Vec<_> = lists.iter().map(|list| (list, series_search::works_of(list, &finder))).collect();
    let (mut to_order, mut answers) = (BTreeMap::new(), BTreeMap::new());
    for (book, words) in &said.books {
        let found = (|| -> AppResult<ToOrder> {
            let location = index::by_id(data, *book)?.ok_or_else(|| AppError::new("bookNotInLibrary", book))?;
            let card = Card::read(&library.join(&location.folder))?;
            let (current, _) = describe(library, *book, &location.folder, &card, None);
            let places = placed
                .iter()
                .filter_map(|(list, works)| works.get(book).map(|work| ListPlace { source: list.source.clone(), name: list.name.clone(), place: work.place, part: work.part.clone() }))
                .collect();
            Ok(ToOrder { found: json!({ "id": book, "card": card.id, "current": current }), places, said: words.clone() })
        })();
        match found {
            Ok(found) => drop(to_order.insert(*book, found)),
            Err(e) => drop(answers.insert(*book, Answer::Refused { code: e.code, detail: e.detail })),
        }
    }
    // (a list that could not be read is missing beside the others, which the review says)
    let warnings = failed.iter().map(|source| Message::new("sourceFailed").with("source", series_search::shown(source))).collect();
    review::put_in_order(data, order, warnings, said.batch.as_deref(), to_order, answers, &rules, rules::library_id(library)?, now)
}

/// The log of times is held to so many bytes, some ten thousand books: past it, the oldest lines go,
/// down to three quarters of it.
const TIMES: u64 = 2 * 1024 * 1024;

fn forget_the_oldest(path: &Path) -> std::io::Result<()> {
    let text = fs::read(path)?;
    let head = text.iter().position(|b| *b == b'\n').map_or(0, |at| at + 1);
    let from = text.len().saturating_sub((TIMES * 3 / 4) as usize).max(head);
    // (from the start of a line)
    let from = text[from - 1..].iter().position(|b| *b == b'\n').map_or(text.len(), |at| from + at);
    crate::durable::write(path, &[&text[..head], &text[from..]].concat())
}

/// The log of how long organizing each book took, kept from one version to the next so that
/// they can be compared: one line per book in `organize-times.csv`, in the data folder.
fn log_time(data: &Path, title: &str, seconds: f64, sources: &[(String, f64)], now: i64) {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let path = data.join("organize-times.csv");
    if fs::metadata(&path).is_ok_and(|file| file.len() > TIMES) {
        let _ = forget_the_oldest(&path);
    }
    let fresh = !path.is_file();
    let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(&path) else { return };
    if fresh {
        let _ = writeln!(file, "date;version;book;seconds;sources");
    }
    let detail: Vec<String> = sources.iter().map(|(name, s)| format!("{name}={s}")).collect();
    let _ = writeln!(file, "{};{};{};{seconds};{}", super::card::iso(now), env!("CARGO_PKG_VERSION"), title.replace([';', '\n', '\r'], ","), detail.join("|"));
}

/// Asks the sources about one book, called `book` in its batch, and returns what they answered, with
/// how long each took. `progress` is given the book's title, then the source being asked with it.
/// `wrong`: identifiers of its card that are another book's, by which no source is asked.
#[allow(clippy::too_many_arguments)]
fn ask(
    library: &Path,
    data: &Path,
    net: &Net,
    authors: &Authors,
    book: i64,
    folder: &str,
    guess: Option<&Guess>,
    wrong: &BTreeMap<String, String>,
    now: i64,
    progress: &dyn Fn(&str),
) -> AppResult<Value> {
    let card = Card::read(&library.join(folder))?;
    progress(&card.title);
    let (current, file) = describe(library, book, folder, &card, guess);
    // the progress line names the source being asked: "1984 · Apple Books"
    let started = Instant::now();
    let asked: Mutex<Vec<(String, f64)>> = Mutex::new(Vec::new());
    let asking = |source: &str| {
        asked.lock().expect("asked").push((source.to_string(), started.elapsed().as_secs_f64()));
        progress(&format!("{} · {source}", card.title));
    };
    let mut searched = current.clone();
    if let Some(identifiers) = searched["identifiers"].as_object_mut() {
        identifiers.retain(|kind, value| !wrong.get(kind).is_some_and(|wrong| value == wrong));
    }
    let mut found = collect_book(net, authors, &searched, file.as_deref(), &asking);
    // how long each source took (what comes before the first one named, the reading of the book's
    // own file, is counted with it)
    let total = started.elapsed().as_secs_f64();
    let marks = asked.into_inner().expect("asked");
    let tenth = |seconds: f64| (seconds * 10.0).round() / 10.0;
    let sources: Vec<(String, f64)> = marks.iter().enumerate().map(|(n, (name, at))| (name.clone(), tenth(marks.get(n + 1).map_or(total, |next| next.1) - if n == 0 { 0.0 } else { *at }))).collect();
    if let Some(answers) = found.as_object_mut() {
        answers.insert("timing".into(), json!({ "seconds": tenth(total), "sources": sources }));
        // (the card as it is, what was not asked by included)
        answers.insert("current".into(), current);
        // which book this is, in a way that holds when the index gives it another number
        answers.insert("card".into(), json!(card.id));
    }
    log_time(data, &card.title, tenth(total), &sources, now);
    Ok(found)
}

/// The guesses for these books, checked before any source is asked; one refused refuses them all,
/// by its field, then its book.
fn checked_guesses(library: &Path, data: &Path, books: &[i64], guesses: &HashMap<i64, Guess>) -> AppResult<HashMap<i64, Guess>> {
    let mut out = HashMap::new();
    for book in books {
        let Some(guess) = guesses.get(book) else { continue };
        let Some(location) = index::by_id(data, *book)? else { continue };
        let guess = checked_guess_for(library, *book, &location.folder, guess).map_err(|e| AppError::new(e.code, format!("{} (book {book})", e.detail)))?;
        out.insert(*book, guess);
    }
    Ok(out)
}

fn checked_guess_for(library: &Path, book: i64, folder: &str, guess: &Guess) -> AppResult<Guess> {
    let (current, _) = describe(library, book, folder, &Card::read(&library.join(folder))?, None);
    let current: Current = serde_json::from_value(current).map_err(|e| AppError::new("internal", e))?;
    checked_guess(guess, &current)
}

/// Where the book of a batch is now, and the guess checked for it: what is refused before the
/// sources are asked again (a book already written, a batch being written, a value not taken).
pub fn ready_to_ask_again(library: &Path, data: &Path, batch_id: &str, book: i64, guess: &Guess) -> AppResult<(String, Guess)> {
    let batch = review::to_ask_again(data, batch_id, book)?;
    let d = batch.batch.books.iter().find(|d| d.id == book).ok_or_else(|| AppError::new("notFound", book))?;
    let location = apply::locate(library, data, &batch, d)?.ok_or_else(|| AppError::new("bookNotInLibrary", &d.proposed.title))?;
    let guess = checked_guess_for(library, book, &location.folder, guess)?;
    Ok((location.folder, guess))
}

/// Asks the sources again about one book of a batch, under the title and authors of `guess`, and
/// decides it again on what they answer. The book keeps its number and its place in the batch, and
/// the user what they chose for it. Says whether the proposal changed. Stopped on the way, or
/// failed, the batch is as it was.
#[allow(clippy::too_many_arguments)]
pub fn ask_again(
    library: &Path,
    data: &Path,
    batch_id: &str,
    book: i64,
    guess: &Guess,
    keys: (Option<String>, Option<String>),
    now: i64,
    cancel: Arc<AtomicBool>,
    progress: &dyn Fn(&str),
) -> AppResult<bool> {
    let (folder, guess) = ready_to_ask_again(library, data, batch_id, book, guess)?;
    let net = Net::new(cancel.clone(), keys.0, keys.1);
    let wrong = review::wrong_identifiers(data, batch_id, book)?;
    let found = ask(library, data, &net, &Authors::kept_in(data.to_path_buf(), cancel.clone()), book, &folder, Some(&guess), &wrong, now, progress)?;
    if cancel.load(Ordering::Relaxed) {
        return Err(AppError::new("cancelled", ""));
    }
    review::answered_again(data, batch_id, book, &found, &rules::for_a_batch(library))
}

/// A batch about to be made: the name it will have, its books (index ids), and who an assistant says
/// some of them are, checked. No source is asked yet.
pub struct Prepared {
    pub id: String,
    name: String,
    books: Vec<i64>,
    guesses: HashMap<i64, Guess>,
    /// Whether an assistant has it made, and not the user.
    pub assistant: bool,
}

/// Prepares a batch: refused here when a guess is not one the engine takes.
pub fn prepare(library: &Path, data: &Path, name: &str, books: &[i64], guesses: &HashMap<i64, Guess>) -> AppResult<Prepared> {
    let guesses = checked_guesses(library, data, books, guesses)?;
    Ok(Prepared { id: review::new_id(data, name), name: name.to_string(), books: books.to_vec(), guesses, assistant: false })
}

/// Asks the sources about the given books (index ids) and makes a batch of their answers.
/// `guesses`: who an assistant says some of them are, which they are then searched by.
#[allow(clippy::too_many_arguments)]
pub fn run<F>(
    library: &Path,
    data: &Path,
    name: &str,
    books: &[i64],
    guesses: &HashMap<i64, Guess>,
    keys: (Option<String>, Option<String>),
    now: i64,
    cancel: Arc<AtomicBool>,
    progress: F,
) -> AppResult<ReviewBatch>
where
    F: Fn(usize, usize, &str) + Sync,
{
    collect(library, data, &prepare(library, data, name, books, guesses)?, keys, now, cancel, progress)
}

/// Asks the sources about the books of a batch prepared, and makes it of their answers.
/// `keys` are the user's own Hardcover and Google Books keys, when they have some.
/// Stopped before the end, the batch holds the books already done; with none done, nothing is kept.
pub fn collect<F>(library: &Path, data: &Path, prepared: &Prepared, keys: (Option<String>, Option<String>), now: i64, cancel: Arc<AtomicBool>, progress: F) -> AppResult<ReviewBatch>
where
    F: Fn(usize, usize, &str) + Sync,
{
    let Prepared { id, name, books, guesses, assistant } = prepared;
    let cand = review::cand_dir(data, id);
    fs::create_dir_all(&cand)?;
    let (hardcover_token, google_books_key) = keys;
    let net = Net::new(cancel.clone(), hardcover_token, google_books_key);
    let authors = Authors::kept_in(data.to_path_buf(), cancel.clone());
    let (next, done) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let failure: Mutex<Option<AppError>> = Mutex::new(None);
    progress(0, books.len(), "");
    std::thread::scope(|scope| {
        for _ in 0..WORKERS.min(books.len()) {
            scope.spawn(|| {
                loop {
                    let n = next.fetch_add(1, Ordering::SeqCst);
                    let Some(book) = books.get(n) else { break };
                    if cancel.load(Ordering::Relaxed) {
                        break;
                    }
                    let outcome = (|| -> AppResult<()> {
                        let Some(location) = index::by_id(data, *book)? else { return Ok(()) };
                        let said = |text: &str| progress(done.load(Ordering::Relaxed), books.len(), text);
                        let found = ask(library, data, &net, &authors, *book, &location.folder, guesses.get(book), &BTreeMap::new(), now, &said)?;
                        // a book the search was stopped in the middle of is not kept: its answers are incomplete
                        if !cancel.load(Ordering::Relaxed) {
                            fs::write(cand.join(format!("{book}.json")), serde_json::to_vec(&found).map_err(|e| AppError::new("internal", e))?)?;
                        }
                        Ok(())
                    })();
                    if let Err(error) = outcome {
                        failure.lock().expect("failure").get_or_insert(error);
                    }
                    progress(done.fetch_add(1, Ordering::Relaxed) + 1, books.len(), "");
                }
            });
        }
    });
    let whose = Whose { library: rules::library_id(library).ok(), assistant: *assistant };
    match review::create_collected(data, id, name, now, &rules::for_a_batch(library), whose) {
        Ok(batch) => Ok(batch),
        Err(error) => {
            // nothing was collected: leave no empty batch behind
            let _ = review::remove(data, id);
            Err(failure.into_inner().expect("failure").unwrap_or(if cancel.load(Ordering::Relaxed) { AppError::new("cancelled", "") } else { error }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_of_times_is_held_to_a_size() {
        let data = std::env::temp_dir().join(format!("armarius-times-{}", std::process::id()));
        fs::create_dir_all(&data).unwrap();
        let path = data.join("organize-times.csv");
        let sources = [("Open Library".to_string(), 0.5)];
        log_time(&data, "First", 1.0, &sources, 0);
        let line = format!("2026-12-23;1.0.0;{};1.5;ISFDB=1.5\n", "Lantern ".repeat(20));
        fs::write(&path, format!("date;version;book;seconds;sources\nthe oldest\n{}", line.repeat(TIMES as usize / line.len() + 1))).unwrap();
        log_time(&data, "Last", 1.0, &sources, 0);
        let kept = fs::read_to_string(&path).unwrap();
        assert!(kept.len() as u64 <= TIMES * 3 / 4 + 200, "{}", kept.len());
        let lines: Vec<&str> = kept.lines().collect();
        assert_eq!((lines[0], lines[1]), ("date;version;book;seconds;sources", line.trim_end()));
        assert!(!kept.contains("the oldest") && lines.last().unwrap().contains(";Last;"));
        fs::remove_dir_all(&data).unwrap();
    }
}
