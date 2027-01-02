//! Times what Armarius does on a library of a given size, outside the window, and prints a table.
//!
//!   cargo run --release --example measure -- "<library>" "<work folder>" [--runs N] [--scan-runs N] [--only fast]
//!                                            [--rename] [--tag-rename] [--text new|kept] [--ceiling <measure>=<limit>]...
//!
//! The library is one made by the example `make_library` (or any library made for the test: one
//! of its cards is changed and put back). The work folder holds the data folder the measures use
//! (index, thumbnails, settings): it is emptied at each first reading, so give a folder made for
//! it, never Armarius's own.
//!
//! Each measure runs several times; the median and the worst are given. Measured, in this order:
//! - the first reading of the folder: `folder::index::scan` on an empty index, thumbnails included,
//!   with the time of each of its steps as the window is told them, and of each silence between,
//!   and the time to the wall (the cards read and the index written: the window shows the wall
//!   then and makes the thumbnails after);
//! - an opening with nothing to do: `library::load`, as `get_library` calls it;
//! - the index opened and asked whether it is up to date (`index::stale`), as every search is;
//! - what `get_library` sends: the `LibraryView` serialized, its size and the time to make it;
//! - searches (`folder::find::find`): one letter, one word, two words, a word with a wrong letter,
//!   `tag:` with a value, and a word typed key by key (one search per key, as the window asks);
//! - the lists of filters (`folder::find::facets`);
//! - every book's number in the order of titles and of authors (`folder::find::in_order`), and
//!   every key of order made again for another language (`folder::find::order_in`, French and
//!   English in turn);
//! - the window's question (`folder::find::ask`, as `library_ask` asks it, its answer made
//!   into bytes): each order, each way, with no word, a word, one letter and two filters (each a
//!   row; a ceiling holds for the slowest of the twenty-six orders and ways);
//! - the wall grouped (`folder::find::groups`, as `library_groups` asks it, its answer made into
//!   bytes): by series, author, tag and year, in each of the wall's orders with no word, and by
//!   title for one word (a ceiling holds for the slowest); and the first time, by title with no
//!   word, nothing kept from the question before, as after a write to the index;
//! - the lines of 300 books (`folder::find::lines`), one book whole (`folder::edit::details`,
//!   what `book_details` answers for a book's page), the list of series and the list of
//!   authors (`series_list`, `author_list`), with no word and with one;
//! - what the pages of session 26 ask: a page of 120 series and of 120 authors, by name and by
//!   size, with no word, a word and a tag (and of 120 tags, session 36); the books of a series'
//!   page, an author's and a cycle's (`find::ask` with their filter); ten books open in tabs found
//!   by their card's id (`find::numbers_of`);
//! - one book changed: its card written again, then `folder::index::refresh` and the gesture noted
//!   in the journal of Ctrl+Z (`folder::undo::record`) timed;
//! - a thousand books given a tag (`folder::edit::edit_each`, as the dialog of the books chosen
//!   writes it: one write a book through the path of an edit by hand, then the gesture noted), and
//!   that gesture taken back by Ctrl+Z (`folder::undo::turn`), three times at most; the books are
//!   spread over the library;
//! - with `--tag-rename` only, since it takes some minutes: a tag given to 5,000 books, renamed
//!   as the Tags page renames it (`folder::edit::rename_tag`), and taken back by Ctrl+Z, once;
//! - one book added: a file of a few bytes, through `folder::add::add` (the book taken away
//!   again after each run, not timed);
//! - with `--rename` only, since it moves the library's folders (give it a copy): every folder
//!   renamed `Author/Title` (`folder::names::rename_all`) after the first 10,000 were given the
//!   number calibre puts after a title (not timed, the folder read again then); what it would do
//!   (`names::plan`) before; what the watcher reads after (`index::read_places` on every author's
//!   folder, which finds nothing to read: the index was told); and the renaming taken back by
//!   Ctrl+Z (`undo::turn`); three times at most, the library left as it was;
//! - the reading after an update: the index marked as made by an earlier version (which marks
//!   every card to be read again, as `open` in `folder/index.rs` does) and the thumbnails removed,
//!   then `scan` again.
//!
//! With `--text`, the index of the library's text alone (`folder::text_index`, docs/TEXT.md), on a
//! library made with `--words`: `new` makes it and times that, `kept` asks the one a run before left
//! in the work folder. What it weighs for the text it holds; a word that is in most books, one in
//! some and one in a single book, a word being typed, two words, a phrase, a word with a wrong
//! letter, a filter crossed, the second page, every place of one book. Each answer is a page as the
//! window gets it, the words around read again from the books' files. The ceilings that can be put
//! on it are the three `text-…`, and only with it.
//!
//! Not measured: anything in the window (drawing, scrolling, typing, the time the window takes to
//! read what it is sent), and a disk whose files are not already in the system's cache.
//!
//! `--only fast` skips the two readings of the whole folder after the first one (the workflow's
//! use: one first reading, then everything that answers in milliseconds).
//!
//! `--ceiling <measure>=<limit>`, as many times as needed: the median of that measure may not pass
//! the limit, in milliseconds (`sent-per-book`: in bytes). The table is printed whole, then each
//! ceiling with its figure; above one, `measure` ends with the code 1 (the workflow's use: a slowdown
//! fails the check). The measures, by name: see `CEILINGS` below; a name it does not know is refused
//! before anything is measured. A measure that did not run (the readings after an update with
//! `--only fast`) fails its ceiling.

use armarius_lib::folder::card::Card;
use armarius_lib::folder::find::{self, Filters};
use armarius_lib::folder::{self, add, edit, index, names, undo, waiting};
use armarius_lib::library;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// The measures a ceiling can be put on, and what each one is.
const CEILINGS: [(&str, &str); 65] = [
    ("first-reading", "the first reading of the folder"),
    ("first-reading-wall", "the first reading of the folder to the wall shown, the thumbnails after"),
    ("opening", "an opening with nothing to do"),
    ("stale", "the index opened and asked whether it is up to date"),
    ("stale-question", "the question \"is the search up to date?\" alone"),
    ("together", "what the window asks after an opening: two versions of anything to put together, none there"),
    ("serialized", "what `get_library` sends, serialized"),
    ("search-letter", "a search for one letter"),
    ("search-word", "a search for one word"),
    ("search-two-words", "a search for two words"),
    ("search-wrong-letter", "a search for a word with a wrong letter"),
    ("search-tag", "a search for the most common tag"),
    ("typed", "a word typed key by key, every search in all"),
    ("facets", "the lists of filters"),
    ("order-title", "every book's number, in the order of titles"),
    ("order-author", "every book's number, in the order of authors"),
    ("order-language", "every key of order made again for another language"),
    ("ask-none", "the window's question with no word nor filter, the slowest order"),
    ("ask-word", "the window's question for one word, the slowest order"),
    ("ask-letter", "the window's question for one letter, the slowest order"),
    ("ask-two-filters", "the window's question with two filters, the slowest order"),
    ("groups-series", "the wall grouped by series, the slowest of the wall's orders"),
    ("groups-author", "the wall grouped by author, the slowest of the wall's orders"),
    ("groups-tag", "the wall grouped by tag, the slowest of the wall's orders"),
    ("groups-year", "the wall grouped by year, the slowest of the wall's orders"),
    ("groups-series-first", "the wall grouped by series the first time, nothing kept (after a write to the index)"),
    ("groups-author-first", "the wall grouped by author the first time, nothing kept (after a write to the index)"),
    ("groups-tag-first", "the wall grouped by tag the first time, nothing kept (after a write to the index)"),
    ("groups-year-first", "the wall grouped by year the first time, nothing kept (after a write to the index)"),
    ("lines", "the lines of 300 books"),
    ("book", "one book whole, for its page"),
    ("series-list", "the list of series"),
    ("series-list-word", "the list of series, for one word"),
    ("authors-list", "the list of authors"),
    ("authors-list-word", "the list of authors, for one word"),
    ("series-page", "a page of 120 series, the slower of the two orders"),
    ("series-page-word", "a page of 120 series for one word, the slower order"),
    ("series-page-tag", "a page of 120 series for the most common tag, the slower order"),
    ("authors-page", "a page of 120 authors, the slower of the two orders"),
    ("authors-page-word", "a page of 120 authors for one word, the slower order"),
    ("authors-page-tag", "a page of 120 authors for the most common tag, the slower order"),
    ("tags-page", "a page of 120 tags, the slower of the two orders"),
    ("tags-page-word", "a page of 120 tags for one word, the slower order"),
    ("tags-page-tag", "a page of 120 tags for the most common tag, the slower order"),
    ("ask-series", "the books of the largest series, for its page"),
    ("ask-author", "the books of the author with the most, for their page"),
    ("ask-cycle", "the books of a cycle, for its page"),
    ("numbers", "ten books open in tabs, by their card's id"),
    ("book-changed", "one book changed"),
    ("books-edited", "a thousand books given a tag, one gesture"),
    ("books-edited-back", "the thousand books' tag taken back by Ctrl+Z"),
    ("tag-renamed", "a tag on 5,000 books renamed, one gesture (with --tag-rename)"),
    ("tag-renamed-back", "the renaming taken back by Ctrl+Z (with --tag-rename)"),
    ("book-added", "one book added"),
    ("folders-rename-plan", "what renaming every folder would do (with --rename)"),
    ("folders-renamed", "every folder renamed Author/Title, 10,000 of them (with --rename)"),
    ("folders-renamed-read", "what the watcher reads after the renaming (with --rename)"),
    ("folders-renamed-back", "the renaming taken back by Ctrl+Z (with --rename)"),
    ("after-update", "the reading after an update"),
    ("opening-after-update", "the first opening after an update"),
    ("sent-per-book", "the bytes `get_library` sends per book (bytes, not milliseconds)"),
    ("sent", "the bytes `get_library` sends in all (bytes)"),
    ("text-word", "one word looked for in the text of every book, the slowest of three (`--text`)"),
    ("text-typed", "a word being typed, looked for in the text of every book (`--text`)"),
    ("text-weight", "what the index of the text weighs, in MB for 100 MB of text (`--text`)"),
];

struct Timing {
    key: &'static str,
    name: String,
    times: Vec<f64>,
    note: String,
}

impl Timing {
    fn median(&self) -> f64 {
        let mut sorted = self.times.clone();
        sorted.sort_by(f64::total_cmp);
        let n = sorted.len();
        if n % 2 == 1 { sorted[n / 2] } else { (sorted[n / 2 - 1] + sorted[n / 2]) / 2.0 }
    }

    fn worst(&self) -> f64 {
        self.times.iter().copied().fold(0.0, f64::max)
    }
}

/// Milliseconds, written as they are best read.
fn shown(ms: f64) -> String {
    if ms >= 10_000.0 {
        format!("{:.1} s", ms / 1000.0)
    } else if ms >= 100.0 {
        format!("{ms:.0} ms")
    } else if ms >= 1.0 {
        format!("{ms:.1} ms")
    } else {
        format!("{ms:.2} ms")
    }
}

fn books_count(n: usize) -> String {
    if n == 1 { "1 book".into() } else { format!("{n} books") }
}

fn megabytes(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1e6)
}

/// Runs `body` `runs` times, each after `setup` (not timed); milliseconds of each run.
fn timed<S, B, T>(runs: usize, mut setup: S, mut body: B) -> (Vec<f64>, T)
where
    S: FnMut(),
    B: FnMut() -> T,
{
    let mut times = Vec::with_capacity(runs);
    let mut last = None;
    for _ in 0..runs {
        setup();
        let started = Instant::now();
        let out = body();
        times.push(started.elapsed().as_secs_f64() * 1000.0);
        last = Some(out);
    }
    (times, last.expect("at least one run"))
}

fn size_of(path: &Path) -> (u64, u64) {
    let Ok(meta) = fs::metadata(path) else { return (0, 0) };
    if meta.is_file() {
        return (meta.len(), 1);
    }
    let mut total = (0, 0);
    for entry in fs::read_dir(path).into_iter().flatten().flatten() {
        let (bytes, files) = size_of(&entry.path());
        total.0 += bytes;
        total.1 += files;
    }
    total
}

/// Makes the index look as one an earlier version left: every card to be read again, and no
/// thumbnail of the names this version gives them (an earlier one named them by number).
fn as_after_an_update(data: &Path) {
    let conn = rusqlite::Connection::open(index::index_path(data)).expect("the index");
    conn.execute("UPDATE meta SET value = '4' WHERE key = 'version'", []).expect("the index's version");
    drop(conn);
    let _ = fs::remove_dir_all(library::thumbs_dir(data));
}

/// When each step of a reading of the folder was said (`index::scan_in_steps`'s progress): its
/// first and its last report, in seconds from the start, and whether it counts (a step said with no
/// count, "order" say, is said until the next one begins).
struct Steps {
    started: Instant,
    said: Mutex<Vec<(&'static str, f64, f64, bool)>>,
}

impl Steps {
    fn new() -> Self {
        Steps { started: Instant::now(), said: Mutex::default() }
    }

    fn said(&self, step: &library::Progress) {
        let at = self.started.elapsed().as_secs_f64();
        let mut said = self.said.lock().expect("the steps");
        match said.last_mut() {
            Some(last) if last.0 == step.step => last.2 = at,
            _ => said.push((step.step, at, at, step.total > 0)),
        }
    }

    /// When the wall could be shown, in seconds from the start: the first thumbnail said, the
    /// index written and put in order (the window shows the wall then, and makes them after).
    fn wall(&self) -> Option<f64> {
        self.said.lock().expect("the steps").iter().find(|s| s.0 == "covers").map(|s| s.1)
    }

    /// Each step's time, and each silence: "cards 40.2 s · unsaid 1.0 s · writing 120.0 s · order
    /// 20.0 s · covers 600.0 s". A step that counts lasts from its first count to its last; from
    /// there to the next step the window shows its last count, said here as "unsaid". A step said
    /// with no count lasts until the next one; one said with a count once alone (the folders found)
    /// is a moment.
    fn shown(&self) -> String {
        let ended = self.started.elapsed().as_secs_f64();
        let said = self.said.lock().expect("the steps");
        let mut parts = Vec::new();
        if let Some(first) = said.first()
            && first.1 >= 0.05
        {
            parts.push(format!("before {:.1} s", first.1));
        }
        for (i, &(step, first, last, counts)) in said.iter().enumerate() {
            let next = said.get(i + 1).map_or(ended, |s| s.1);
            let (lasted, silent) = if counts { (last - first, next - last) } else { (next - first, 0.0) };
            if lasted >= 0.05 {
                parts.push(format!("{step} {lasted:.1} s"));
            }
            if silent >= 0.05 {
                parts.push(format!("{} {silent:.1} s", if i + 1 == said.len() { "after" } else { "unsaid" }));
            }
        }
        parts.join(" · ")
    }
}

/// A reading of the folder as `scan` makes it (the thumbnails made before it ends), when each of
/// its steps was said, and when the wall could have been shown (`Steps::wall`).
fn read_in_steps(library: &Path, data: &Path) -> (index::ScanReport, String, Option<f64>) {
    let steps = Steps::new();
    let report = index::scan_in_steps(library, data, index::Thumbs::Now, |step| steps.said(&step)).expect("scan");
    (report, steps.shown(), steps.wall())
}

/// The author of the books `measure` adds (and takes away): a name no made-up library holds.
const MEASURED_AUTHOR: &str = "Measured Author";

fn usage() -> ! {
    eprintln!("usage: measure <library> <work folder> [--runs N] [--scan-runs N] [--only fast] [--rename] [--tag-rename] [--text new|kept] [--ceiling <measure>=<limit>]...");
    eprintln!("measures a ceiling can be put on:");
    for (key, what) in CEILINGS {
        eprintln!("  {key:<22} {what}");
    }
    std::process::exit(2);
}

/// `<measure>=<limit>`, of a measure `CEILINGS` names.
fn ceiling(text: &str) -> (&'static str, f64) {
    let Some((key, limit)) = text.split_once('=') else { usage() };
    let Some((key, _)) = CEILINGS.iter().find(|(k, _)| *k == key.trim()) else {
        eprintln!("no measure is named \"{}\"", key.trim());
        usage();
    };
    let limit: f64 = limit.trim().replace('_', "").parse().unwrap_or_else(|_| usage());
    (key, limit)
}

/// The index of the library's text (`--text`).
fn measure_text(library_dir: &Path, data: &Path, new: bool, runs: usize, ceilings: &[(&'static str, f64)]) {
    use armarius_lib::bookfile;
    use armarius_lib::folder::text_index::{Pace, State, TextQuestion, Texts, text_index_path};
    use rayon::prelude::*;
    use std::collections::HashMap;
    use std::time::Duration;

    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    folder::open(data, library_dir, now).expect("open");
    let books = index::load(data).expect("the books");

    // the text of some books, spread over the library: how much there is, and which words
    const SAMPLED: usize = 200;
    let sampled: Vec<(String, Vec<bookfile::Part>)> = books
        .par_iter()
        .step_by(books.len().div_ceil(SAMPLED).max(1))
        .filter_map(|book| {
            let dir = library_dir.join(&index::by_id(data, book.id).ok()??.folder);
            let card = Card::read(&dir).ok()?;
            let file = card.files.iter().find(|file| file.format == "EPUB")?;
            Some((card.language().to_string(), bookfile::parts(&dir.join(&file.name))?))
        })
        .collect();
    assert!(!sampled.is_empty(), "no text in this library: make it with --words");
    let bytes = |parts: &[bookfile::Part]| parts.iter().map(|part| part.text.len()).sum::<usize>();
    let text = sampled.iter().map(|(_, parts)| bytes(parts)).sum::<usize>() as f64 / sampled.len() as f64 * books.len() as f64;

    let pace = Pace { opening: Duration::ZERO, settles: Duration::ZERO, ..Pace::default() };
    let texts = Texts::new(data.to_path_buf(), pace, |_| {});
    if new {
        texts.turn(false).expect("removed");
        let guessed = texts.now();
        let started = Instant::now();
        texts.turn(true).expect("turned on");
        texts.wait();
        let seconds = started.elapsed().as_secs_f64();
        println!("Made in {seconds:.1} s with {} readers: {:.1} MB of text a second.", pace.readers, text / 1e6 / seconds);
        println!("Guessed before: {} in {} s.", megabytes(guessed.guess_bytes), guessed.guess_seconds);
    } else {
        texts.open(true, false);
        texts.wait();
    }
    let made = texts.now();
    assert_eq!((made.state, made.done), (State::Ready, books.len()));
    let weight = size_of(&text_index_path(data)).0;
    let share = weight as f64 / text * 100.0;
    println!("{} books, {} of text; the index weighs {}: {share:.1} MB for 100 MB of text.", books.len(), megabytes(text as u64), megabytes(weight));

    // the words looked for, from the English books: how many of those hold each
    let words_of = |text: &str| -> Vec<String> { find::fold(text).split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).map(str::to_string).collect() };
    let english: Vec<&Vec<bookfile::Part>> = sampled.iter().filter(|(language, _)| language.starts_with("en")).map(|(_, parts)| parts).collect();
    let mut held: HashMap<String, usize> = HashMap::new();
    for parts in &english {
        let own: std::collections::HashSet<String> = parts.iter().flat_map(|part| words_of(&part.text)).filter(|word| word.chars().count() >= 5).collect();
        own.into_iter().for_each(|word| *held.entry(word).or_default() += 1);
    }
    let mut held: Vec<(usize, String)> = held.into_iter().map(|(word, books)| (books, word)).collect();
    held.sort_by(|a, b| b.cmp(a));
    let some = |share: f64| held.iter().find(|(books, _)| (*books as f64) <= english.len() as f64 * share).expect("a word").1.clone();
    let (common, middle, other, rare) = (held[0].1.clone(), some(0.3), some(0.2), held.last().expect("a word").1.clone());
    // (the two words of the language that come most often, as "the" and "of")
    let mut often: HashMap<String, usize> = HashMap::new();
    english.iter().flat_map(|parts| parts.iter()).flat_map(|part| words_of(&part.text)).for_each(|word| *often.entry(word).or_default() += 1);
    let mut often: Vec<(usize, String)> = often.into_iter().map(|(word, times)| (times, word)).collect();
    often.sort_by(|a, b| b.cmp(a));
    let (the, of) = (often[0].1.clone(), often[1].1.clone());
    let longest = english[english.len() / 2].iter().max_by_key(|part| part.text.len()).expect("a part");
    let line = words_of(&longest.text);
    let phrase = line[100..103].join(" ");
    let sentence = line[100..105].join(" ");
    let mut wrong: Vec<char> = middle.chars().collect();
    wrong[3] = if wrong[3] == 'q' { 'x' } else { 'q' };
    let wrong: String = wrong.into_iter().collect();
    let begun: String = middle.chars().take(3).collect();

    let plain = |query: String| TextQuestion { query, ..TextQuestion::default() };
    let french = Filters { languages: vec!["fr".into()], ..Filters::default() };
    let asked: Vec<(&str, String, TextQuestion)> = vec![
        ("text-word", format!("One word, in most books (`{common}`)"), plain(format!("{common} "))),
        ("text-word", format!("One word, in some (`{middle}`)"), plain(format!("{middle} "))),
        ("text-word", format!("One word, in few (`{rare}`)"), plain(format!("{rare} "))),
        ("", format!("The most common word there is (`{the}`)"), plain(format!("{the} "))),
        ("", format!("The two most common, as a phrase (`\"{the} {of}\"`)"), plain(format!("\"{the} {of}\""))),
        ("text-typed", format!("A word being typed (`{begun}`)"), plain(begun)),
        ("", format!("Two words (`{middle} {other}`)"), plain(format!("{middle} {other} "))),
        ("", format!("Two words, one in most books (`{common} {middle}`)"), plain(format!("{common} {middle} "))),
        ("", format!("A phrase (`\"{phrase}\"`)"), plain(format!("\"{phrase}\""))),
        ("", format!("The same words, without quotes (`{phrase}`)"), plain(format!("{phrase} "))),
        ("", format!("Five words that follow each other, without quotes (`{sentence}`)"), plain(format!("{sentence} "))),
        ("", format!("The two most common, without quotes (`{the} {of}`)"), plain(format!("{the} {of} "))),
        ("", format!("A word with a wrong letter (`{wrong}`)"), plain(format!("{wrong} "))),
        ("", format!("One word, the French books alone (`{middle}`)"), TextQuestion { filters: french, ..plain(format!("{middle} ")) }),
        ("", format!("The second page (`{common}`)"), TextQuestion { cursor: Some("25".into()), ..plain(format!("{common} ")) }),
    ];
    println!();
    println!("| Search | Median | Worst | |");
    println!("|---|--:|--:|---|");
    let mut table = Vec::new();
    let mut row = |key: &'static str, name: String, times: Vec<f64>, note: String| {
        let timing = Timing { key, name, times, note };
        println!("| {} | {} | {} | {} |", timing.name, shown(timing.median()), shown(timing.worst()), timing.note);
        table.push(timing);
    };
    let mut first = None;
    for (key, name, question) in asked {
        let (times, answer) = timed(runs, || {}, || texts.find(&question, now).expect("an answer"));
        first = first.or(answer.books.first().map(|book| book.id));
        let corrected = answer.corrected.iter().map(|word| format!(", read as {}", word.used.join(", "))).collect::<String>();
        row(key, name, times, format!("{}{corrected}", books_count(answer.total)));
    }
    let id = first.expect("a book found");
    let (times, places) = timed(runs, || {}, || texts.places_of(id, &format!("{common} ")).expect("places"));
    row("", "Every place of one book".into(), times, format!("{} places", places.len()));
    let (times, _) = timed(runs, || {}, || texts.now());
    row("", "The index as it is (`text_index`)".into(), times, String::new());

    hold(ceilings, |key| match key {
        "text-weight" => (Some(share), |v| format!("{v:.1} MB for 100 MB of text")),
        _ => (slowest(&table, key), precise),
    });
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        usage();
    }
    let (library_dir, work) = (PathBuf::from(&args[0]), PathBuf::from(&args[1]));
    let (mut runs, mut scan_runs, mut fast_only) = (11usize, 3usize, false);
    let mut ceilings: Vec<(&'static str, f64)> = Vec::new();
    let (mut rename, mut tag_rename) = (false, false);
    let mut text = None;
    let mut rest = args[2..].iter();
    while let Some(flag) = rest.next() {
        if flag == "--rename" {
            rename = true;
            continue;
        }
        if flag == "--tag-rename" {
            tag_rename = true;
            continue;
        }
        let value = rest.next().unwrap_or_else(|| usage());
        match flag.as_str() {
            "--runs" => runs = value.parse().unwrap_or_else(|_| usage()),
            "--scan-runs" => scan_runs = value.parse().unwrap_or_else(|_| usage()),
            "--only" if value == "fast" => fast_only = true,
            "--text" if matches!(value.as_str(), "new" | "kept") => text = Some(value == "new"),
            "--ceiling" => ceilings.push(ceiling(value)),
            _ => usage(),
        }
    }
    if folder::read_marker(&library_dir).is_none() {
        eprintln!("{} is not an Armarius library", library_dir.display());
        std::process::exit(2);
    }
    if let Some(new) = text {
        return measure_text(&library_dir, &work.join("data"), new, runs, &ceilings);
    }
    let data = work.join("data");
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let mut table: Vec<Timing> = Vec::new();
    let started = Instant::now();

    // ------------------------------------------------ The first reading of the folder
    let scans = if fast_only { 1 } else { scan_runs };
    let mut walls: Vec<f64> = Vec::new();
    let (times, report) = timed(
        scans,
        || {
            // (the index let go first: Windows does not delete a file held open, and a data
            // folder left whole made the runs after the first readings with nothing to do)
            index::close(&data);
            let _ = fs::remove_dir_all(&data);
            assert!(!data.exists(), "the data folder could not be emptied");
        },
        || {
            let (report, steps, wall) = read_in_steps(&library_dir, &data);
            walls.extend(wall.map(|s| s * 1000.0));
            (report, steps)
        },
    );
    let (report, steps) = report;
    let books = report.books;
    println!("{} books; first reading: {} thumbnails made, {} unreadable", books, report.thumbs_made, report.unreadable.len());
    println!("First reading, its steps (the last run): {steps}");
    table.push(Timing { key: "first-reading", name: "First reading of the folder (`scan`, empty index, thumbnails made)".into(), times, note: format!("{} thumbnails; {steps}", report.thumbs_made) });
    if !walls.is_empty() {
        table.push(Timing {
            key: "first-reading-wall",
            name: "…of which the wall shown: the cards read and the index written (the window makes the thumbnails after)".into(),
            times: walls,
            note: format!("{} books", report.books),
        });
    }
    // Armarius's settings name the library, as `folder::open` writes them (its own reading,
    // which finds nothing to do, is not timed)
    folder::open(&data, &library_dir, now).expect("open");

    // ------------------------------------------------ An opening with nothing to do
    let (times, view) = timed(runs, || {}, || library::load(&data).expect("load").expect("a library"));
    table.push(Timing { key: "opening", name: "Opening with nothing to do (`library::load`)".into(), times, note: format!("{} books", view.books) });
    // (the books themselves, read once here for the words looked for and the book changed below)
    let all = index::load(&data).expect("the books");

    // ------------------------------------------------ Opening the index alone
    // what every search, list of filters and opening begins with: the index opened, its tables
    // declared, and "is it up to date?" asked
    let (times, _) = timed(runs, || {}, || index::stale(&data));
    table.push(Timing { key: "stale", name: "Opening the index and asking whether it is up to date (`index::stale`)".into(), times, note: "the start of every search".into() });
    // the question alone, on a connection already open: the query `find::stale` asks before
    // every search and every list of filters, which has no index to answer from
    let conn = rusqlite::Connection::open(index::index_path(&data)).expect("the index");
    let (times, _) = timed(runs, || {}, || conn.query_row("SELECT EXISTS (SELECT 1 FROM books WHERE card_size < 0)", [], |r| r.get::<_, bool>(0)).expect("the question"));
    table.push(Timing { key: "stale-question", name: "…of which the question \"is the search up to date?\" alone (`find::stale`'s query)".into(), times, note: "asked before every search".into() });
    drop(conn);

    // ------------------------------------------------ Two versions put together
    // the pass made once the library is shown, when no sync tool left anything
    let (times, _) = timed(runs, || {}, || folder::together::put_all(&library_dir, &data, now, &|_| Err("nothing goes".into())).expect("put together"));
    table.push(Timing { key: "together", name: "After an opening, two versions looked for (`together::put_all`), none there".into(), times, note: "the wall is shown before".into() });

    // ------------------------------------------------ What `get_library` sends
    let (times, json) = timed(runs, || {}, || serde_json::to_vec(&view).expect("json"));
    let sent = json.len() as u64;
    table.push(Timing { key: "serialized", name: "What `get_library` sends, serialized".into(), times, note: format!("{} ({} bytes a book)", megabytes(sent), sent / books.max(1) as u64) });
    drop(json);

    // ------------------------------------------------ Searching
    // the words looked for are taken from a book of the library: a word of its title of six
    // letters or more, in a script written with spaces, and its author's last word
    let folded = |text: &str| find::fold(text);
    let pick = all
        .iter()
        .skip(books / 3)
        .find_map(|b| {
            let word = folded(&b.title).split_whitespace().find(|w| w.chars().count() >= 6 && w.chars().all(|c| c.is_ascii_lowercase()))?.to_string();
            let author = folded(b.authors.first()?).split_whitespace().last()?.to_string();
            (author.chars().all(|c| c.is_ascii_lowercase()) && author != word).then_some((word, author))
        })
        .expect("a book with a long word in its title");
    let (word, author) = pick;
    let letter: String = word.chars().take(1).collect();
    let none = Filters::default();
    let search = |query: &str| find::find(&data, Some(&library_dir), query, &none, now).expect("find");

    // a wrong letter: one in the middle of the word changed until the word begins nothing
    let mut wrong = None;
    for replacement in ['q', 'x', 'z', 'j', 'w', 'k', 'v'] {
        let mut chars: Vec<char> = word.chars().collect();
        let middle = chars.len() / 2;
        if chars[middle] == replacement {
            continue;
        }
        chars[middle] = replacement;
        let candidate: String = chars.into_iter().collect();
        if !search(&candidate).corrected.is_empty() {
            wrong = Some(candidate);
            break;
        }
    }
    let wrong = wrong.expect("a word with a wrong letter that the search corrects");
    let facets = find::facets(&data).expect("facets");
    let tag = facets.tags.first().map(|c| c.value.clone()).expect("a tag");
    let tag_query = if tag.contains(' ') { format!("tag:\"{tag}\"") } else { format!("tag:{tag}") };
    // (a word of it, its first letters: the Tags page finds a tag by its name, inside a word too)
    let tag_word: String = find::fold(&tag).split_whitespace().next().unwrap_or_default().chars().take(4).collect();

    let queries: Vec<(&'static str, String, String)> = vec![
        ("search-letter", format!("Search, one letter (`{letter}`)"), letter.clone()),
        ("search-word", format!("Search, one word (`{word}`)"), word.clone()),
        ("search-two-words", format!("Search, two words (`{word} {author}`)"), format!("{word} {author}")),
        ("search-wrong-letter", format!("Search, a word with a wrong letter (`{wrong}`)"), wrong.clone()),
        ("search-tag", format!("Search, `{tag_query}` (the most common tag)"), tag_query.clone()),
    ];
    for (key, name, query) in queries {
        let (times, found) = timed(runs, || {}, || search(&query));
        let corrected = found.corrected.iter().map(|c| c.used.join(", ")).collect::<Vec<_>>().join("; ");
        let note = if corrected.is_empty() { books_count(found.ids.len()) } else { format!("{}, read as {corrected}", books_count(found.ids.len())) };
        table.push(Timing { key, name, times, note });
    }
    // typing the word, one search per key
    let prefixes: Vec<String> = (1..=word.chars().count()).map(|n| word.chars().take(n).collect()).collect();
    let (times, _) = timed(
        runs,
        || {},
        || {
            for prefix in &prefixes {
                search(prefix);
            }
        },
    );
    table.push(Timing { key: "typed", name: format!("Search, `{word}` typed key by key ({} searches, in all)", prefixes.len()), times, note: String::new() });

    // ------------------------------------------------ The lists of filters
    let (times, facets) = timed(runs, || {}, || find::facets(&data).expect("facets"));
    table.push(Timing {
        key: "facets",
        name: "Lists of filters (`facets`)".into(),
        times,
        note: format!("{} tags, {} languages, {} publishers", facets.tags.len(), facets.languages.len(), facets.publishers.len()),
    });

    // ------------------------------------------------ The books in order
    for (key, order, name) in [("order-title", "title", "titles"), ("order-author", "author", "authors")] {
        let (times, ids) = timed(runs, || {}, || find::in_order(&data, order, false).expect("in order"));
        table.push(Timing { key, name: format!("Every book's number in the order of {name} (`find::in_order`)"), times, note: books_count(ids.len()) });
    }
    let language = std::cell::Cell::new("en");
    let (times, _) = timed(runs, || language.set(if language.get() == "fr" { "en" } else { "fr" }), || find::order_in(&data, language.get()).expect("order_in"));
    table.push(Timing { key: "order-language", name: "Every key of order made again for another language (`find::order_in`)".into(), times, note: "French and English in turn".into() });
    find::order_in(&data, "en").expect("order_in");

    // ------------------------------------------------ The window's question
    // as `library_ask` asks it (the language said, the answer made into bytes), for each order and
    // each way; the two filters are the most common tag and the most common language
    let common = Filters { tags: vec![tag.clone()], languages: facets.languages.first().map(|c| vec![c.value.clone()]).unwrap_or_default(), ..Default::default() };
    let variants: [(&'static str, &str, &str, &Filters); 4] =
        [("ask-none", "no word", "", &none), ("ask-word", "one word", &word, &none), ("ask-letter", "one letter", &letter, &none), ("ask-two-filters", "two filters", "", &common)];
    for (key, what, query, filters) in variants {
        for order in find::ORDERS {
            for descending in [false, true] {
                let question = find::Question { query: query.into(), filters: filters.clone(), order: order.into(), descending, language: Some("en".into()), ..Default::default() };
                let (times, bytes) = timed(runs, || {}, || find::ask(&data, Some(&library_dir), &question, now).expect("ask").to_bytes().expect("bytes"));
                let way = if descending { "down" } else { "up" };
                table.push(Timing {
                    key,
                    name: format!("The window's question, {what}, by {order} {way} (`find::ask`)"),
                    times,
                    note: format!("{}, {} bytes", books_count((bytes.len() - 12) / 4), bytes.len()),
                });
            }
        }
    }

    // ------------------------------------------------ The wall grouped
    // as `library_groups` asks it, the answer made into bytes, in each of the wall's orders with no
    // word, and for one word (its books found by number, not read from an index whole)
    for (key, first, by) in [
        ("groups-series", "groups-series-first", "series"),
        ("groups-author", "groups-author-first", "author"),
        ("groups-tag", "groups-tag-first", "tag"),
        ("groups-year", "groups-year-first", "year"),
    ] {
        // the first time: every book's groups read from the index, then kept for the next question
        let question = find::Question { order: "title".into(), language: Some("en".into()), ..Default::default() };
        let (times, grouped) = timed(runs, find::forget_groups, || {
            let grouped = find::groups(&data, Some(&library_dir), &question, by, now).expect("groups");
            grouped.to_bytes().expect("bytes");
            grouped
        });
        table.push(Timing {
            key: first,
            name: format!("The wall grouped by {by} the first time, no word, by title up (`find::groups`, nothing kept)"),
            times,
            note: format!("{} groups, {} places for {}", grouped.groups.len(), grouped.ids.len(), books_count(grouped.books)),
        });
        for (order, descending, query) in [("added", true, ""), ("title", false, ""), ("author", false, ""), ("published", false, ""), ("title", false, word.as_str())] {
            let question = find::Question { query: query.into(), order: order.into(), descending, language: Some("en".into()), ..Default::default() };
            let (times, grouped) = timed(
                runs,
                || {},
                || {
                    let grouped = find::groups(&data, Some(&library_dir), &question, by, now).expect("groups");
                    grouped.to_bytes().expect("bytes");
                    grouped
                },
            );
            let way = if descending { "down" } else { "up" };
            table.push(Timing {
                key,
                name: format!("The wall grouped by {by}, {}, by {order} {way} (`find::groups`)", if query.is_empty() { "no word" } else { "one word" }),
                times,
                note: format!("{} groups, {} places for {}", grouped.groups.len(), grouped.ids.len(), books_count(grouped.books)),
            });
        }
    }

    // ------------------------------------------------ What the window draws
    // the lines of 300 books, from the middle of the order of titles
    let titles = find::in_order(&data, "title", false).expect("in order");
    let drawn: Vec<i64> = titles.iter().skip(books / 2).take(300).copied().collect();
    let (times, lines) = timed(runs, || {}, || find::lines(&data, Some(&library_dir), &drawn).expect("lines"));
    let line_bytes = serde_json::to_vec(&lines).expect("json").len();
    table.push(Timing { key: "lines", name: "The lines of 300 books (`find::lines`)".into(), times, note: format!("{} lines, {line_bytes} bytes", lines.len()) });
    let (times, _) = timed(runs, || {}, || folder::edit::details(&library_dir, &data, drawn[0]).expect("details"));
    table.push(Timing { key: "book", name: "One book whole, for its page (`edit::details`)".into(), times, note: String::new() });
    let group = |query: &str| find::GroupQuestion { query: query.into(), order: "size".into(), language: Some("en".into()), ..Default::default() };
    for (key, name, query) in [("series-list", "The list of series".to_string(), String::new()), ("series-list-word", format!("The list of series, for `{word}`"), word.clone())] {
        let (times, listed) = timed(runs, || {}, || find::series_list(&data, Some(&library_dir), &group(&query), now).expect("series"));
        let sent = serde_json::to_vec(&listed).expect("json").len() as u64;
        table.push(Timing { key, name: format!("{name} (`find::series_list`)"), times, note: format!("{} series, {}", listed.total, megabytes(sent)) });
    }
    for (key, name, query) in [("authors-list", "The list of authors".to_string(), String::new()), ("authors-list-word", format!("The list of authors, for `{author}`"), author.clone())] {
        let (times, listed) = timed(runs, || {}, || find::author_list(&data, Some(&library_dir), &group(&query), now).expect("authors"));
        let sent = serde_json::to_vec(&listed).expect("json").len() as u64;
        table.push(Timing { key, name: format!("{name} (`find::author_list`)"), times, note: format!("{} authors, {}", listed.total, megabytes(sent)) });
    }

    // ------------------------------------------------ A page of each list, as the window asks it
    // (session 26: the Series and Authors pages ask 120 rows at a time, in both orders, with no
    // word, with a word, and with a tag)
    let page = |query: &str, order: &str| find::GroupQuestion { query: query.into(), order: order.into(), language: Some("en".into()), from: 0, count: Some(120) };
    let lists: [(&'static str, &'static str, String, String); 9] = [
        ("series-page", "series", "no word".into(), String::new()),
        ("series-page-word", "series", format!("`{word}`"), word.clone()),
        ("series-page-tag", "series", format!("`{tag_query}`"), tag_query.clone()),
        ("authors-page", "authors", "no word".into(), String::new()),
        ("authors-page-word", "authors", format!("`{author}`"), author.clone()),
        ("authors-page-tag", "authors", format!("`{tag_query}`"), tag_query.clone()),
        // (session 36: the Tags page, its word a part of the most common tag's name)
        ("tags-page", "tags", "no word".into(), String::new()),
        ("tags-page-word", "tags", format!("`{tag_word}`"), tag_word.clone()),
        ("tags-page-tag", "tags", format!("`{tag_query}`"), tag_query.clone()),
    ];
    for (key, list, what, query) in lists {
        for order in ["name", "size"] {
            let question = page(&query, order);
            let (times, (total, sent)) = timed(
                runs,
                || {},
                || match list {
                    "series" => {
                        let listed = find::series_list(&data, Some(&library_dir), &question, now).expect("series");
                        (listed.total, serde_json::to_vec(&listed).expect("json").len())
                    }
                    "authors" => {
                        let listed = find::author_list(&data, Some(&library_dir), &question, now).expect("authors");
                        (listed.total, serde_json::to_vec(&listed).expect("json").len())
                    }
                    _ => {
                        let listed = find::tag_list(&data, Some(&library_dir), &question, now).expect("tags");
                        (listed.total, serde_json::to_vec(&listed).expect("json").len())
                    }
                },
            );
            let function = match list {
                "series" => "series_list",
                "authors" => "author_list",
                _ => "tag_list",
            };
            table.push(Timing { key, name: format!("A page of 120 {list}, {what}, by {order} (`find::{function}`, from 0)"), times, note: format!("{total} in all, {sent} bytes sent") });
        }
    }

    // ------------------------------------------------ A series' page, an author's, a cycle's
    // their books, as the window asks them: the series and the author with the most books
    let biggest_series = find::series_list(&data, Some(&library_dir), &page("", "size"), now).expect("series").rows.first().map(|s| s.name.clone());
    let biggest_author = find::author_list(&data, Some(&library_dir), &page("", "size"), now).expect("authors").rows.first().map(|a| a.name.clone());
    let biggest_cycle = all.iter().find_map(|b| b.custom_series.first().map(|c| c.value.clone()));
    let pages: [(&'static str, &str, Option<Filters>, &str); 3] = [
        ("ask-series", "a series' page", biggest_series.map(|name| Filters { series: Some(name), ..Default::default() }), "series"),
        ("ask-author", "an author's page", biggest_author.map(|name| Filters { author: Some(name), ..Default::default() }), "reading"),
        ("ask-cycle", "a cycle's page", biggest_cycle.map(|name| Filters { cycle: Some(name), ..Default::default() }), "cycleIndex"),
    ];
    for (key, what, filters, order) in pages {
        let Some(filters) = filters else { continue };
        let question = find::Question { query: String::new(), filters, order: order.into(), language: Some("en".into()), ..Default::default() };
        let (times, bytes) = timed(runs, || {}, || find::ask(&data, Some(&library_dir), &question, now).expect("ask").to_bytes().expect("bytes"));
        table.push(Timing { key, name: format!("The books of {what}, by {order} (`find::ask` with its filter)"), times, note: books_count((bytes.len() - 12) / 4) });
    }

    // ------------------------------------------------ The reading tabs' books
    // ten books open in tabs, by their card's id (`library_numbers`)
    let uuids: Vec<String> = all.iter().skip(books / 4).filter_map(|b| b.uuid.clone()).take(10).collect();
    let (times, found) = timed(runs, || {}, || find::numbers_of(&data, &uuids).expect("numbers"));
    table.push(Timing { key: "numbers", name: "Ten books open in tabs, by their card's id (`find::numbers_of`)".into(), times, note: books_count(found.len()) });

    // ------------------------------------------------ One book changed
    let book = &all[books / 2];
    let dir = library_dir.join(&book.path);
    let original = fs::read(dir.join("book.json")).expect("the card");
    let mut n = 0;
    // (the card written, kept for the gesture noted in the journal, as `edit::update_noted` notes it)
    let written = std::cell::RefCell::new(None::<Card>);
    let (times, _) = timed(
        runs,
        || {
            n += 1;
            let mut card = Card::read(&dir).expect("the card");
            card.title = format!("{} ({n})", book.title);
            card.write(&dir).expect("the card written");
            *written.borrow_mut() = Some(card);
        },
        || {
            let now = index::refresh(&library_dir, &data, book.id, &book.path).expect("refresh");
            let card = written.borrow_mut().take().expect("the card written");
            let way = undo::Way::card(book.id, &card, "measured".into(), waiting::Called { folder: String::new(), files: Vec::new() });
            undo::record(&data, &library_dir, undo::What { kind: undo::Kind::Edit, count: 1, name: now.title }, vec![way], 0).expect("the gesture noted");
        },
    );
    table.push(Timing { key: "book-changed", name: "One book changed (`refresh` after its card is written, and its gesture noted for Ctrl+Z)".into(), times, note: String::new() });
    fs::write(dir.join("book.json"), &original).expect("the card put back");
    index::refresh(&library_dir, &data, book.id, &book.path).expect("refresh");

    // ------------------------------------------------ A thousand books given a tag
    // as the dialog of the books chosen writes it (`books_edit`), on books spread over the
    // library, then taken back in one Ctrl+Z, which leaves every card as it was
    let step = (books / 1000).max(1);
    let chosen: Vec<edit::Chosen> = all.iter().step_by(step).take(1000).filter_map(|b| Some(edit::Chosen { id: b.id, uuid: b.uuid.clone()? })).collect();
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let (mut edited, mut taken_back) = (Vec::new(), Vec::new());
    let (mut changed, mut back) = (0, 0);
    for m in 0..runs.min(3) {
        let change = edit::Change { tags_added: vec![format!("Measured {m}")], ..Default::default() };
        let started = Instant::now();
        let mut done = edit::edit_each(&library_dir, &data, &chosen, &change, now, &cancel, &|_, _| {});
        let ways = std::mem::take(&mut done.ways);
        changed = ways.len();
        undo::record(&data, &library_dir, undo::What { kind: undo::Kind::EditMany, count: changed, name: String::new() }, ways, now).expect("the gesture noted");
        edited.push(started.elapsed().as_secs_f64() * 1000.0);
        let bins = undo::Bins { take: &|_| Err("not here".into()), restore: &|_| Err("not here".into()) };
        let started = Instant::now();
        back = undo::turn(&library_dir, &data, None, true, now, &cancel, &|_, _| {}, &bins).expect("taken back").count;
        taken_back.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    let mut timing = Timing { key: "books-edited", name: "A thousand books given a tag (`edit::edit_each`, one write a book, the gesture noted)".into(), times: edited, note: String::new() };
    timing.note = format!("{changed} of {} books chosen, {:.1} ms a book", chosen.len(), timing.median() / changed.max(1) as f64);
    table.push(timing);
    table.push(Timing { key: "books-edited-back", name: "…and taken back by Ctrl+Z (`undo::turn`)".into(), times: taken_back, note: books_count(back) });

    // ------------------------------------------------ A tag on 5,000 books renamed (session 36)
    // with `--tag-rename` only (some minutes at 10,000 books): a tag given to 5,000 books spread
    // over the library, as the dialog of the books chosen gives it (not timed); then renamed as
    // the Tags page renames it (`edit::rename_tag`: its books found in the index, each written,
    // the gesture noted), and taken back by Ctrl+Z; then the tag given taken back too (not timed),
    // which leaves every card as it was. Once each: a run is the time of 5,000 books written.
    if tag_rename {
        let step = (books / 5000).max(1);
        let chosen: Vec<edit::Chosen> = all.iter().step_by(step).take(5000).filter_map(|b| Some(edit::Chosen { id: b.id, uuid: b.uuid.clone()? })).collect();
        let bins = undo::Bins { take: &|_| Err("not here".into()), restore: &|_| Err("not here".into()) };
        let (from, to) = ("Measured Tag", "Measured Tag Renamed");
        let given = edit::Change { tags_added: vec![from.into()], ..Default::default() };
        let mut done = edit::edit_each(&library_dir, &data, &chosen, &given, now, &cancel, &|_, _| {});
        let ways = std::mem::take(&mut done.ways);
        let tagged = ways.len();
        undo::record(&data, &library_dir, undo::What { kind: undo::Kind::EditMany, count: tagged, name: String::new() }, ways, now).expect("the gesture noted");
        let renaming = edit::tag_renaming(&data, from, to).expect("what it would do");
        let started = Instant::now();
        let mut done = edit::rename_tag(&library_dir, &data, from, to, now, &cancel, &|_, _| {}).expect("renamed");
        let ways = std::mem::take(&mut done.ways);
        let renamed = ways.len();
        undo::record(&data, &library_dir, undo::What { kind: undo::Kind::TagRenamed, count: renamed, name: to.into() }, ways, now).expect("the gesture noted");
        let renamed_ms = started.elapsed().as_secs_f64() * 1000.0;
        let started = Instant::now();
        let back = undo::turn(&library_dir, &data, None, true, now, &cancel, &|_, _| {}, &bins).expect("taken back").count;
        let back_ms = started.elapsed().as_secs_f64() * 1000.0;
        let left = find::tag_count(&data, from).expect("the count");
        undo::turn(&library_dir, &data, None, true, now, &cancel, &|_, _| {}, &bins).expect("the tag given taken back");
        table.push(Timing {
            key: "tag-renamed",
            name: "A tag on 5,000 books renamed (`edit::rename_tag`, one write a book, the gesture noted)".into(),
            times: vec![renamed_ms],
            note: format!("{renamed} of {} books with the tag, {:.1} ms a book", renaming.books, renamed_ms / renamed.max(1) as f64),
        });
        table.push(Timing {
            key: "tag-renamed-back",
            name: "…and taken back by Ctrl+Z (`undo::turn`)".into(),
            times: vec![back_ms],
            note: format!("{}, the tag on {left} books again", books_count(back)),
        });
    }

    // ------------------------------------------------ One book added
    // A file of a few bytes, another at each run (the same bytes would be found a duplicate),
    // added as the window adds one: `add::add`, from a folder beside the library. The book added
    // at the run before is taken away first (not timed), and the index told, as the watcher
    // tells it of a folder removed by hand.
    let inbox = work.join("inbox");
    let added_folder = |k: usize| format!("{MEASURED_AUTHOR}/Measured Book {k}");
    let take_away = |k: usize| {
        if k > 0 {
            let _ = fs::remove_dir_all(library_dir.join(added_folder(k)));
            index::read_places(&library_dir, &data, &[added_folder(k)], &[]).expect("the index told");
        }
    };
    let mut k = 0;
    let (times, report) = timed(
        runs,
        || {
            take_away(k);
            k += 1;
            let _ = fs::remove_dir_all(&inbox);
            fs::create_dir_all(&inbox).expect("the inbox");
            fs::write(inbox.join(format!("Measured Book {k} - {MEASURED_AUTHOR}.epub")), format!("a book added to be timed, {k} at {now}")).expect("the book's file");
        },
        || add::add(&library_dir, &data, std::slice::from_ref(&inbox), now, |_, _| {}).expect("add"),
    );
    table.push(Timing { key: "book-added", name: "One book added (`add::add`, a file of a few bytes)".into(), times, note: books_count(report.added.len()) });
    take_away(k);
    let _ = fs::remove_dir_all(library_dir.join(MEASURED_AUTHOR));
    let _ = fs::remove_dir_all(&inbox);

    // ------------------------------------------------ Every folder renamed
    if rename {
        let books_now = index::load(&data).expect("the books");
        let authors: Vec<String> = {
            let mut all: Vec<String> = books_now.iter().filter_map(|b| b.path.split_once('/').map(|(a, _)| a.to_string())).collect();
            all.sort();
            all.dedup();
            all
        };
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let bins = undo::Bins { take: &|_| Err("not here".into()), restore: &|_| Err("not here".into()) };
        let (mut planned, mut renamed, mut read, mut back) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let (mut count, mut cannot, mut found, mut stale, mut taken_back) = (0, 0, 0, false, 0);
        for _ in 0..runs.min(3) {
            // the number calibre puts after a title, given by hand, and the folder read (not timed); a
            // book that could not take its name at the run before (two books would take one) is left
            let named = index::load(&data).expect("the books");
            let numbered: Vec<&armarius_lib::calibre::Book> = named.iter().filter(|b| b.path == names::wanted(&b.authors, &b.title)).take(10_000).collect();
            for (n, book) in numbered.iter().enumerate() {
                fs::rename(library_dir.join(&book.path), library_dir.join(format!("{} ({})", book.path, 1 + n))).unwrap_or_else(|e| panic!("{} numbered: {e}", book.path));
            }
            index::scan(&library_dir, &data, |_, _| {}).expect("the folder read");
            let started = Instant::now();
            let plan = names::plan(&library_dir, &data).expect("the plan");
            planned.push(started.elapsed().as_secs_f64() * 1000.0);
            cannot = plan.cannot.len();
            let mut ways = Vec::new();
            let started = Instant::now();
            let done = names::rename_all(&library_dir, &data, &cancel, &|_, _| {}, &mut ways).expect("renamed");
            renamed.push(started.elapsed().as_secs_f64() * 1000.0);
            count = done.renamed;
            undo::record(&data, &library_dir, undo::What { kind: undo::Kind::Rename, count, name: String::new() }, ways, now).expect("the gesture noted");
            stale |= index::stale(&data);
            let started = Instant::now();
            found = index::read_places(&library_dir, &data, &[], &authors).expect("the places read").books.len();
            read.push(started.elapsed().as_secs_f64() * 1000.0);
            let started = Instant::now();
            taken_back = undo::turn(&library_dir, &data, None, true, now, &cancel, &|_, _| {}, &bins).expect("taken back").count;
            back.push(started.elapsed().as_secs_f64() * 1000.0);
            // done again, not timed: the library as it was
            undo::turn(&library_dir, &data, None, false, now, &cancel, &|_, _| {}, &bins).expect("done again");
        }
        table.push(Timing {
            key: "folders-rename-plan",
            name: "What renaming every folder would do (`names::plan`)".into(),
            times: planned,
            note: format!("{} books, {cannot} that cannot be renamed", books_now.len()),
        });
        let mut timing = Timing { key: "folders-renamed", name: "Every folder renamed `Author/Title` (`names::rename_all`, the gesture noted)".into(), times: renamed, note: String::new() };
        timing.note = format!("{count} folders, {:.2} ms a folder; the index marked to be read: {stale}", timing.median() / count.max(1) as f64);
        table.push(timing);
        table.push(Timing {
            key: "folders-renamed-read",
            name: "…what the watcher reads after it (`read_places`, every author's folder)".into(),
            times: read,
            note: format!("{found} cards read, {} authors", authors.len()),
        });
        table.push(Timing { key: "folders-renamed-back", name: "…and taken back by Ctrl+Z (`undo::turn`)".into(), times: back, note: books_count(taken_back) });
    }

    // ------------------------------------------------ The reading after an update
    if !fast_only {
        let (times, (report, steps, _)) = timed(scan_runs, || as_after_an_update(&data), || read_in_steps(&library_dir, &data));
        println!("Reading after an update, its steps (the last run): {steps}");
        table.push(Timing {
            key: "after-update",
            name: "Reading after an update (every card read again, every thumbnail made again)".into(),
            times,
            note: format!("{} cards, {} thumbnails; {steps}", report.updated, report.thumbs_made),
        });
        // the same, as the window meets it: `library::load` finds the index stale and reads the folder
        let (times, _) = timed(scan_runs, || as_after_an_update(&data), || library::load(&data).expect("load"));
        table.push(Timing { key: "opening-after-update", name: "First opening after an update (`library::load` on that index)".into(), times, note: "what the window waits for".into() });
    }

    // ------------------------------------------------ The table
    let (library_bytes, library_files) = size_of(&library_dir);
    let (index_bytes, _) = size_of(&index::index_path(&data));
    let (thumb_bytes, thumbs) = size_of(&library::thumbs_dir(&data));
    println!();
    println!("Library: {} books, {} files, {}; index {}; {} thumbnails, {}.", books, library_files, megabytes(library_bytes), megabytes(index_bytes), thumbs, megabytes(thumb_bytes));
    println!("Runs: {} for each reading of the whole folder, {runs} for each other measure. Measured in {:.0} s.", scans, started.elapsed().as_secs_f64());
    println!();
    println!("| Measure | Median | Worst | |");
    println!("|---|--:|--:|---|");
    for t in &table {
        println!("| {} | {} | {} | {} |", t.name, shown(t.median()), shown(t.worst()), t.note);
    }

    // ------------------------------------------------ The ceilings
    let bytes: fn(f64) -> String = |v| format!("{v:.0} bytes");
    hold(&ceilings, |key| match key {
        "sent-per-book" => (Some((sent / books.max(1) as u64) as f64), bytes),
        "sent" => (Some(sent as f64), bytes),
        _ => (slowest(&table, key), precise),
    });
}

/// The median of a measure; of one of several rows, the slowest.
fn slowest(table: &[Timing], key: &str) -> Option<f64> {
    table.iter().filter(|t| t.key == key).map(Timing::median).reduce(f64::max)
}

/// A time as a ceiling shows it: three figures, one more than the table, as a ceiling is set at
/// twice a figure read here.
fn precise(ms: f64) -> String {
    if ms >= 100.0 {
        format!("{ms:.0} ms")
    } else if ms >= 10.0 {
        format!("{ms:.1} ms")
    } else if ms >= 1.0 {
        format!("{ms:.2} ms")
    } else {
        format!("{ms:.3} ms")
    }
}

/// Each ceiling with its figure, and how that figure is written; above one, or on a measure that
/// was not taken, `measure` ends with the code 1.
fn hold(ceilings: &[(&'static str, f64)], figure_of: impl Fn(&str) -> (Option<f64>, fn(f64) -> String)) {
    if ceilings.is_empty() {
        return;
    }
    println!();
    let mut above = 0;
    for (key, limit) in ceilings {
        let (figure, as_text) = figure_of(key);
        let verdict = match figure {
            Some(figure) if figure <= *limit => "holds",
            Some(_) => {
                above += 1;
                "ABOVE"
            }
            None => {
                above += 1;
                "NOT MEASURED"
            }
        };
        println!("Ceiling {key}: {}, at most {}: {verdict}", figure.map(as_text).unwrap_or_else(|| "—".into()), as_text(*limit));
    }
    if above > 0 {
        eprintln!("{above} of {} ceilings not held", ceilings.len());
        std::process::exit(1);
    }
    println!("Every ceiling holds ({}).", ceilings.len());
}
