//! "You might like": books the library does not have, proposed by the assistant the user connected
//! (docs/CONNECTOR.md, "You might like"). Here is what is kept of them, `discover.json` in the data
//! folder, and the check of each before it is shown: an assistant invents books, so one is shown
//! only when a source knows its title and one of its authors.
//!
//! The sources asked are those "To organize" asks for a title and its authors, less the two that
//! cannot serve here: Hardcover, which needs an account, and ISFDB, whose site refuses
//! programs (its file, `releases::isfdb`, is not read here yet). The first that knows the book ends the check. Google Books comes last: it
//! mostly answers "too many requests" without the user's own key.
//!
//! Nothing here writes the library. The tools and the check's thread are in `connector::discover`.

use crate::bookfile::language_code;
use crate::calibre::Book;
use crate::error::{AppError, AppResult};
use crate::folder::find::{self, language_key};
use crate::series_search::{Finder, Work, natural_order, numbered_apart};
use crate::sorting::catalogue;
use crate::sorting::collect::{Net, Service, apple_lookup, encode, gbooks_lookup, last_name, ol_language, person, query, same_part, search_authors, search_titles};
use crate::sorting::isfdb::IsfdbIndex;
use crate::titles::{norm, same_work, strip_bracket_number};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::PoisonError;
use std::time::{Duration, Instant};

/// The books shown at once, at most, those being checked counted in.
pub const MOST: usize = 50;
/// The refusals of the check that are kept, at most.
const REFUSALS: usize = 40;
/// The titles kept of a book, at most: a classic has hundreds of editions.
const TITLES: usize = 60;
/// A source that did not answer so many times in a row is asked nothing more in this run.
const GIVEN_UP: u32 = 2;
/// A national catalogue takes up to a minute a book on some days (the BnF): once it took longer than this, the others are
/// asked before it.
const SLOW: Duration = Duration::from_secs(12);

// ---------------------------------------------------------------- What is kept

/// A book as an assistant proposes it.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Suggestion {
    pub title: String,
    pub authors: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub series: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub series_index: Option<f64>,
    /// Two letters where the language has them ("fr").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// A year.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub published: Option<i32>,
    /// The assistant's own sentence.
    pub reason: String,
    /// The library's books it comes from, by their cards' ids.
    pub because: Vec<String>,
}

/// One that a source knows, shown to the user.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Kept {
    pub id: String,
    /// The library it was proposed for, by its id.
    pub library: String,
    pub book: Suggestion,
    /// The assistant's name, as it said it.
    pub by: String,
    /// When it was proposed, in seconds since 1970.
    pub at: i64,
    pub known: Known,
}

/// What the source that knew the book gave.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Known {
    /// Its name, as it is written ("Open Library").
    pub source: String,
    /// The book's other titles: in translation, the original's, of another edition.
    pub titles: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub publisher: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub isbn: Option<String>,
    /// The year it first came out, as far as the source says.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub published: Option<i32>,
}

/// A book the user said was not for them: whichever library is open, it is not proposed again.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct NotForMe {
    pub title: String,
    pub authors: Vec<String>,
    pub titles: Vec<String>,
    pub at: i64,
}

/// A book the check did not take.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Refusal {
    pub title: String,
    pub code: String,
    pub detail: String,
}

/// `discover.json`.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Store {
    /// The oldest first.
    pub suggestions: Vec<Kept>,
    pub not_for_me: Vec<NotForMe>,
    /// Those of the last check.
    pub refused: Vec<Refusal>,
}

pub fn file(data: &Path) -> PathBuf {
    data.join("discover.json")
}

/// What is kept; nothing when there is no file, or a damaged one. A file that is there and cannot be
/// read is an error: written over, what the user said "not for me" would be lost.
pub fn load(data: &Path) -> AppResult<Store> {
    match std::fs::read(file(data)) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes).unwrap_or_default()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Store::default()),
        Err(error) => Err(error.into()),
    }
}

/// Changes what is kept, in its turn among the small files; written only when `work` changed it.
pub fn change<T>(data: &Path, work: impl FnOnce(&mut Store) -> T) -> AppResult<T> {
    let _turn = crate::SMALL_FILES.lock().unwrap_or_else(PoisonError::into_inner);
    let before = load(data)?;
    let mut store = before.clone();
    let out = work(&mut store);
    if store != before {
        let over = store.refused.len().saturating_sub(REFUSALS);
        store.refused.drain(..over);
        let bytes = serde_json::to_vec(&store).map_err(|error| AppError::new("internal", error))?;
        crate::durable::write(&file(data), &bytes)?;
    }
    Ok(out)
}

impl Store {
    /// The user's word on a book: it leaves the list, and is remembered.
    pub fn not_for_me(&mut self, id: &str, now: i64) {
        let Some(at) = self.suggestions.iter().position(|kept| kept.id == id) else { return };
        let Kept { book, known, .. } = self.suggestions.remove(at);
        self.not_for_me.push(NotForMe { title: book.title, authors: book.authors, titles: known.titles, at: now });
    }

    /// Why a book is not taken, when the user said it was not for them or has it before them already
    /// in this library.
    pub fn refuses(&self, library: &str, titles: &[String], authors: &[String]) -> Option<(&'static str, String)> {
        let is = |title: &String, others: &[String], by: &[String]| same_book(titles, authors, std::iter::once(title).chain(others), by);
        if let Some(said) = self.not_for_me.iter().find(|said| is(&said.title, &said.titles, &said.authors)) {
            return Some(("discoverNotForMe", said.title.clone()));
        }
        let shown = self.suggestions.iter().find(|kept| kept.library == library && is(&kept.book.title, &kept.known.titles, &kept.book.authors))?;
        Some(("discoverShown", shown.book.title.clone()))
    }
}

// ---------------------------------------------------------------- Whether two books are one

/// "Star Wars: Heir to the Empire" and "Star Wars: Dark Force Rising": what they share is a series.
fn alike_by_series(a: &str, b: &str) -> bool {
    let (Some((a, of_a)), Some((b, of_b))) = (a.split_once(':'), b.split_once(':')) else { return false };
    norm(a) == norm(b) && norm(of_a) != norm(of_b)
}

/// Two titles of one work, as the watch of missing books tells it, less those that share a series or
/// differ by a number.
fn one_work(a: &str, b: &str) -> bool {
    same_work(a, b) && !numbered_apart(a, b) && !alike_by_series(a, b)
}

/// `collect::same_person`, less strict of what is between: either may leave a middle name out ("Ursula
/// Le Guin", "Ursula K. Le Guin"). Two titles are held to be the same beside it.
fn same_name(a: &[String], b: &[String]) -> bool {
    let ([first_a, between_a @ .., last_a], [first_b, between_b @ .., last_b]) = (a, b) else { return false };
    let firsts = first_a == first_b || ((first_a.len() == 1 || first_b.len() == 1) && first_a.chars().next() == first_b.chars().next());
    let (short, long) = if between_a.len() < between_b.len() { (between_a, between_b) } else { (between_b, between_a) };
    let mut long = long.iter().map(|word| word.chars().next());
    last_a == last_b && firsts && short.iter().all(|word| long.any(|initial| initial == word.chars().next()))
}

/// One person: by family name and first name, else by the same letters (a name in one word, or in
/// another script than ours).
fn same_author(a: &str, b: &str) -> bool {
    let (a, b) = (natural_order(a), natural_order(b));
    find::person(&a) == find::person(&b) || same_name(&person(&a), &person(&b))
}

fn share_an_author(a: &[String], b: &[String]) -> bool {
    a.iter().any(|a| b.iter().any(|b| same_author(a, b)))
}

pub fn same_book<'a>(titles: &[String], authors: &[String], others: impl Iterator<Item = &'a String> + Clone, by: &[String]) -> bool {
    share_an_author(authors, by) && titles.iter().any(|title| others.clone().any(|other| one_work(title, other)))
}

/// The library's books, to be asked for one by its titles.
pub struct Shelf<'a> {
    books: &'a [Book],
    finder: Finder<'a>,
    by_title: HashMap<String, Vec<usize>>,
}

impl<'a> Shelf<'a> {
    pub fn new(books: &'a [Book]) -> Shelf<'a> {
        let mut by_title: HashMap<String, Vec<usize>> = HashMap::new();
        for (at, book) in books.iter().enumerate() {
            let title = norm(&strip_bracket_number(&book.title));
            // (a title of nothing but signs is no title to compare)
            if !title.is_empty() {
                by_title.entry(title).or_default().push(at);
            }
        }
        Shelf { books, finder: Finder::new(books), by_title }
    }

    /// The library's book this one is: by its title, as the engine finds a listed work among the
    /// library's books; by its other titles (in translation), when they are the same to the letter.
    pub fn has(&self, title: &str, others: &[String], authors: &[String]) -> Option<&'a Book> {
        let work = Work { titles: vec![title.into()], authors: authors.iter().map(|name| natural_order(name)).collect(), ..Default::default() };
        if let Some((book, _)) = self.finder.books_of(&work).into_iter().find(|(book, _)| !alike_by_series(title, &book.title)) {
            return Some(book);
        }
        let same = std::iter::once(title).chain(others.iter().map(String::as_str)).filter_map(|title| self.by_title.get(&norm(&strip_bracket_number(title)))).flatten();
        same.copied().map(|at| &self.books[at]).find(|book| share_an_author(authors, &book.authors))
    }
}

// ---------------------------------------------------------------- The check

/// What the sources said of a book.
#[derive(Debug, PartialEq)]
pub enum Checked {
    Known(Known),
    /// None knew it: those that said so, and those that did not answer.
    Unknown {
        asked: Vec<&'static str>,
        silent: Vec<&'static str>,
    },
    Stopped,
}

const OPEN_LIBRARY: &str = "Open Library";
const APPLE: &str = "Apple Books";
const GOOGLE: &str = "Google Books";

/// The sources, asked about one book after the other: their pauses are kept from one to the next.
pub struct Sources {
    net: Net,
    /// How many times in a row each did not answer.
    failed: HashMap<&'static str, u32>,
    catalogue_is_slow: bool,
}

/// What is asked about: the titles to search, and who wrote it.
struct Asked {
    titles: Vec<String>,
    authors: Vec<String>,
    /// The first author's family name.
    last: String,
    /// "fra".
    language: String,
}

impl Asked {
    /// Whether a source's title is the book's: the same, or one of the two with its series or its
    /// subtitle and the other without. Two that share what is before the colon alone are two books.
    fn is_titled(&self, theirs: &str) -> bool {
        let plain = |title: &str| {
            let title = strip_bracket_number(title);
            let bare = title.split('(').next().unwrap_or("").trim();
            if bare.is_empty() { title.clone() } else { bare.to_string() }
        };
        // (seen: the only "Star Wars Heir to the Empire" of Open Library is the comic made of it)
        let drawn = |title: &str| title.to_lowercase().contains("graphic novel");
        if drawn(theirs) && !self.titles.iter().any(|ours| drawn(ours)) {
            return false;
        }
        let theirs = plain(theirs);
        self.titles.iter().any(|ours| {
            let ours = plain(ours);
            if norm(&ours).is_empty() || numbered_apart(&ours, &theirs) || !same_part(&ours, &theirs) {
                return false;
            }
            let halves = |title: &str| title.split_once(':').map(|(head, tail)| (norm(head), norm(tail)));
            let (a, b) = (norm(&ours), norm(&theirs));
            a == b
                || match (halves(&ours), halves(&theirs)) {
                    (Some((head, tail)), None) => b == head || b == tail,
                    (None, Some((head, tail))) => a == head || a == tail,
                    (Some((head, tail)), Some((of_head, of_tail))) => head == of_tail || tail == of_head,
                    (None, None) => false,
                }
        })
    }

    /// The same of a title and its subtitle, given apart.
    fn is_named(&self, entry: &Value) -> bool {
        let title = entry["title"].as_str().unwrap_or("");
        match entry["subtitle"].as_str().filter(|subtitle| !subtitle.is_empty()) {
            // (the title alone is a series', when ours has another subtitle)
            Some(subtitle) => self.is_titled(&format!("{title}: {subtitle}")) || (!self.titles.iter().any(|title| title.contains(':')) && self.is_titled(title)),
            None => self.is_titled(title),
        }
    }
}

/// The year in a date as a source writes it: "2009-10-13T07:00:00Z", "March 1987", "1998".
fn year(text: &str) -> Option<i32> {
    text.split(|c: char| !c.is_ascii_digit()).filter(|part| part.len() == 4).filter_map(|part| part.parse().ok()).find(|year| (1400..2200).contains(year))
}

fn texts(value: &Value) -> impl Iterator<Item = &str> {
    value.as_array().into_iter().flatten().filter_map(Value::as_str)
}

/// The ISBN of a list to keep, one of thirteen figures first, as figures alone.
fn isbn<'a>(all: impl Iterator<Item = &'a str>) -> Option<String> {
    let written = all.map(|isbn| isbn.chars().filter(|c| c.is_ascii_digit() || *c == 'X').collect::<String>()).filter(|isbn| matches!(isbn.len(), 10 | 13));
    written.max_by_key(String::len)
}

/// Titles, each once however it is written.
fn each_once(titles: impl Iterator<Item = String>) -> Vec<String> {
    let mut seen = HashSet::new();
    titles.filter(|title| seen.insert(norm(title))).take(TITLES).collect()
}

fn text_of(value: &Value) -> Option<String> {
    value.as_str().map(str::trim).filter(|text| !text.is_empty()).map(String::from)
}

impl Sources {
    pub fn new(net: Net) -> Sources {
        Sources { net, failed: HashMap::new(), catalogue_is_slow: false }
    }

    /// Asks the sources about a book, one after the other, until one knows it.
    pub fn check(&mut self, book: &Suggestion) -> Checked {
        let authors = search_authors(&book.authors.iter().map(|name| natural_order(name)).collect::<Vec<_>>());
        let language = book.language.as_deref().and_then(language_code).unwrap_or_else(|| "eng".into());
        let asked = Asked { titles: search_titles(&book.title), last: last_name(&authors), authors, language };
        type Source = fn(&Net, &Asked) -> Result<Option<Known>, String>;
        let national = catalogue::of_language(&asked.language).map(|national| national.name);
        let mut sources: Vec<(&'static str, Source)> = vec![(OPEN_LIBRARY, open_library_knows), (APPLE, apple_knows), (GOOGLE, google_knows)];
        if let Some(name) = national {
            // (when it is slow, only Google Books is asked after it)
            sources.insert(if self.catalogue_is_slow { 2 } else { 0 }, (name, catalogue_knows));
        }
        let (mut answered, mut silent) = (Vec::new(), Vec::new());
        for (name, ask) in sources {
            if self.failed.get(name).is_some_and(|times| *times >= GIVEN_UP) {
                silent.push(name);
                continue;
            }
            let from = Instant::now();
            let answer = ask(&self.net, &asked);
            self.catalogue_is_slow |= Some(name) == national && from.elapsed() > SLOW;
            if self.net.cancelled() {
                return Checked::Stopped;
            }
            match answer {
                Ok(Some(known)) => return Checked::Known(Known { source: name.into(), ..known }),
                Ok(None) => {
                    self.failed.remove(name);
                    answered.push(name);
                }
                Err(_) => {
                    *self.failed.entry(name).or_default() += 1;
                    silent.push(name);
                }
            }
        }
        Checked::Unknown { asked: answered, silent }
    }
}

/// The national catalogue of the book's language: the editions with their ISBN, and a translation's
/// original title.
fn catalogue_knows(net: &Net, asked: &Asked) -> Result<Option<Known>, String> {
    let Some(national) = catalogue::of_language(&asked.language) else { return Ok(None) };
    let answer = national.ask(net, &asked.titles, &asked.authors, &[]);
    let editions: Vec<&Value> = answer["editions"].as_array().into_iter().flatten().filter(|edition| asked.is_named(edition)).collect();
    if editions.is_empty() {
        // (what `lookup` says when it was answered, and found nothing)
        let nothing = answer["asked"].is_number() || answer["editions"].is_array();
        return if nothing { Ok(None) } else { Err(answer["error"].as_str().unwrap_or("").into()) };
    }
    let when = |edition: &Value| edition["year"].as_str().and_then(year);
    // the last to come out is the likeliest to be sold
    let sold = editions.iter().filter(|edition| isbn(texts(&edition["isbns"])).is_some()).max_by_key(|edition| when(edition));
    Ok(Some(Known {
        titles: each_once(editions.iter().flat_map(|edition| texts(&edition["original_titles"])).map(String::from)),
        publisher: sold.or(editions.first()).and_then(|edition| text_of(&edition["publisher"])),
        isbn: sold.and_then(|edition| isbn(texts(&edition["isbns"]))),
        published: editions.iter().filter_map(|edition| when(edition)).min(),
        ..Default::default()
    }))
}

/// Open Library: the work by its title and author, then its editions, which say the ISBN and the
/// publisher in the book's language, and the titles it has in the others.
fn open_library_knows(net: &Net, asked: &Asked) -> Result<Option<Known>, String> {
    for title in &asked.titles {
        // (a colon or a slash is a sign of its own search language)
        let words = title.replace([':', ';', ',', '/'], " ");
        let fields = "key,title,author_name,first_publish_year";
        let url = format!("https://openlibrary.org/search.json?{}", query(&[("title", &words), ("author", &asked.last), ("limit", "5"), ("fields", fields)]));
        let found = net.get_json(Service::OpenLibrary, &url)?;
        let theirs = |work: &&Value| {
            let writers: Vec<String> = texts(&work["author_name"]).map(String::from).collect();
            share_an_author(&asked.authors, &writers)
        };
        let works: Vec<&Value> = found["docs"].as_array().into_iter().flatten().filter(theirs).collect();
        // (the title itself before one with a note: "Heir to the Empire (Graphic Novel)" is not the novel)
        let title_of = |work: &Value| work["title"].as_str().unwrap_or("").to_string();
        let far = |title: String| if norm(&title) == norm(&words) { 0 } else { 1 + usize::from(title.contains('(')) };
        let named = works.iter().filter(|work| asked.is_titled(&title_of(work))).min_by_key(|work| far(title_of(work)));
        // (a work is listed under one title, and found by the titles of its editions too)
        for work in named.map_or(works.iter().take(2).collect::<Vec<_>>(), |work| vec![work]) {
            let key = work["key"].as_str().filter(|key| key.starts_with("/works/")).unwrap_or("");
            if key.is_empty() {
                continue;
            }
            let url = format!("https://openlibrary.org/works/{}/editions.json?limit=200", encode(key.trim_start_matches("/works/")));
            let editions = match net.get_json(Service::OpenLibrary, &url) {
                Ok(answer) => answer["entries"].as_array().cloned().unwrap_or_default(),
                // (the work is known all the same)
                Err(_) if named.is_some() => Vec::new(),
                Err(why) => return Err(why),
            };
            if let Some(known) = of_the_editions(asked, work, &editions, named.is_some()) {
                return Ok(Some(known));
            }
        }
    }
    Ok(None)
}

/// A work of Open Library by its editions; None when neither it (`named`) nor any of them has the
/// book's title.
fn of_the_editions(asked: &Asked, work: &Value, editions: &[Value], named: bool) -> Option<Known> {
    let ours = ol_language(&asked.language);
    let written_in = |edition: &Value, language: &str| edition["languages"].as_array().is_some_and(|all| all.iter().any(|one| one["key"] == language));
    let titled: Vec<&Value> = editions.iter().filter(|edition| asked.is_named(edition)).collect();
    if !named && titled.is_empty() {
        return None;
    }
    let isbn_of = |edition: &Value| isbn(texts(&edition["isbn_13"]).chain(texts(&edition["isbn_10"])));
    let when = |edition: &Value| edition["publish_date"].as_str().and_then(year);
    let sold = titled.iter().filter(|edition| written_in(edition, &ours) && isbn_of(edition).is_some()).max_by_key(|edition| when(edition));
    // The other titles: an edition of another volume is sometimes filed under the work, so one in our
    // language, or in none that is said, counts when two editions have it.
    let mut titles: Vec<String> = text_of(&work["title"]).into_iter().collect();
    let mut seen: HashMap<String, usize> = HashMap::new();
    for edition in editions {
        let Some(title) = text_of(&edition["title"]) else { continue };
        let times = seen.entry(norm(&title)).or_default();
        *times += 1;
        let translated = edition["languages"].as_array().is_some_and(|all| !all.is_empty()) && !written_in(edition, &ours);
        if (translated || *times > 1) && titles.len() < TITLES && !titles.iter().any(|known| norm(known) == norm(&title)) {
            titles.push(title);
        }
    }
    let first = work["first_publish_year"].as_i64().and_then(|year| i32::try_from(year).ok()).filter(|year| (1400..2200).contains(year));
    Some(Known { titles, publisher: sold.and_then(|edition| edition["publishers"].get(0)).and_then(text_of), isbn: sold.and_then(|edition| isbn_of(edition)), published: first, ..Default::default() })
}

/// Apple's stores of the book's language.
fn apple_knows(net: &Net, asked: &Asked) -> Result<Option<Known>, String> {
    let sold = apple_lookup(net, &asked.titles, &asked.authors, &IsfdbIndex::default(), &asked.language, false);
    if let Some(book) = sold.iter().find(|book| asked.is_named(book)) {
        return Ok(Some(Known { isbn: isbn(book["isbn_in_art"].as_str().into_iter()), published: book["releaseDate"].as_str().and_then(year), ..Default::default() }));
    }
    sold.iter().find_map(|answer| answer["error"].as_str()).map_or(Ok(None), |why| Err(why.into()))
}

fn google_knows(net: &Net, asked: &Asked) -> Result<Option<Known>, String> {
    let answer = gbooks_lookup(net, &asked.titles, &asked.last, &asked.language, false);
    if let Some(why) = answer["error"].as_str() {
        return Err(why.into());
    }
    let theirs = |volume: &&Value| {
        let writers: Vec<String> = texts(&volume["authors"]).map(String::from).collect();
        asked.is_named(volume) && share_an_author(&asked.authors, &writers)
    };
    let volumes: Vec<&Value> = answer.as_array().into_iter().flatten().filter(theirs).collect();
    let ours = language_key(&asked.language);
    let in_ours = |volume: &&&Value| volume["language"].as_str().and_then(language_key) == ours;
    let Some(first) = volumes.iter().find(|volume| in_ours(volume) && isbn(texts(&volume["isbns"])).is_some()).or(volumes.first()) else { return Ok(None) };
    let own = in_ours(&first);
    Ok(Some(Known {
        publisher: text_of(&first["publisher"]).filter(|_| own),
        isbn: isbn(texts(&first["isbns"])).filter(|_| own),
        published: volumes.iter().filter_map(|volume| volume["publishedDate"].as_str().and_then(year)).min(),
        ..Default::default()
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn texts(all: &[&str]) -> Vec<String> {
        all.iter().map(|one| one.to_string()).collect()
    }

    fn asked(title: &str, author: &str) -> Asked {
        let authors = texts(&[author]);
        Asked { titles: search_titles(title), last: last_name(&authors), authors, language: "eng".into() }
    }

    #[test]
    fn a_source_s_title_is_the_book_s_or_another_s() {
        for (ours, theirs) in [
            ("The Left Hand of Darkness", "Left Hand of Darkness"),
            ("Mistborn: The Final Empire", "The Final Empire"),
            ("The Final Empire", "Mistborn: The Final Empire"),
            ("Sapiens", "Sapiens: A Brief History of Humankind"),
            ("Kindred (Anniversary Edition)", "Kindred"),
            ("三体", "三体"),
            ("Troy 01 - Lord of the Silver Bow", "Lord of the Silver Bow"),
        ] {
            assert!(asked(ours, "A B").is_titled(theirs), "{ours} / {theirs}");
        }
        for (ours, theirs) in [
            ("Star Wars: Heir to the Empire", "Star Wars: Dark Force Rising"),
            ("One Piece, Vol. 101", "One Piece, Vol. 102"),
            ("The Way of Kings, Part 2", "The Way of Kings"),
            ("Star Wars: Heir to the Empire", "Star Wars Heir To The Empire (The Thrawn Trilogy Graphic Novel)"),
            ("The Lantern of the Deep", "The Lantern"),
            ("?!", "..."),
        ] {
            assert!(!asked(ours, "A B").is_titled(theirs), "{ours} / {theirs}");
        }
        // a subtitle given apart: a series' name alone does not make the book
        assert!(asked("Sapiens", "A B").is_named(&json!({ "title": "Sapiens", "subtitle": "A Brief History" })));
        assert!(!asked("Star Wars: Heir to the Empire", "A B").is_named(&json!({ "title": "Star Wars", "subtitle": "Dark Force Rising" })));
    }

    #[test]
    fn the_library_s_book_is_known_by_its_title_or_another_it_has() {
        let book = |title: &str, author: &str| Book { title: title.into(), authors: texts(&[author]), uuid: Some(title.into()), ..Default::default() };
        let books = [book("Star Wars: Heir to the Empire", "Timothy Zahn"), book("Les Dépossédés", "Ursula K. Le Guin"), book("!?", "A B"), book("三体", "刘慈欣")];
        let shelf = Shelf::new(&books);
        let has = |title: &str, others: &[&str], author: &str| shelf.has(title, &texts(others), &texts(&[author])).map(|book| book.title.as_str());
        assert_eq!(has("Heir to the Empire", &[], "Zahn, Timothy"), Some("Star Wars: Heir to the Empire"));
        assert_eq!(has("Star Wars: Dark Force Rising", &[], "Timothy Zahn"), None);
        // in translation: known by the titles a source gives, and by the same person
        assert_eq!(has("The Dispossessed", &[], "Ursula K. Le Guin"), None);
        assert_eq!(has("The Dispossessed", &["Planet der Habenichtse", "Les dépossédés"], "Ursula Le Guin"), Some("Les Dépossédés"));
        assert_eq!(has("The Dispossessed", &["Les dépossédés"], "Mira Sol"), None);
        assert_eq!(has("...", &[], "A B"), None);
        assert_eq!(has("三体", &[], "刘慈欣"), Some("三体"));
    }

    #[test]
    fn what_a_work_s_editions_say() {
        let edition = |title: &str, language: &str, date: &str, isbn: &str| json!({ "title": title, "languages": [{ "key": format!("/languages/{language}") }], "publish_date": date, "isbn_13": [isbn], "publishers": ["P"] });
        let work = json!({ "title": "Kindred", "first_publish_year": 1979 });
        let editions = [
            edition("Kindred", "eng", "1979", "978-0-306-40615-7"),
            edition("Kindred", "eng", "March 2003", "9783161484100"),
            edition("Liens de sang", "fre", "2000", "9782070360024"),
            // another book, filed there by mistake
            edition("Kindred Spirits", "eng", "2010", "9780000000002"),
        ];
        let known = of_the_editions(&asked("Kindred", "Octavia Butler"), &work, &editions, true).unwrap();
        assert_eq!((known.isbn.as_deref(), known.publisher.as_deref(), known.published), (Some("9783161484100"), Some("P"), Some(1979)));
        assert_eq!(known.titles, ["Kindred", "Liens de sang"]);
        // asked in English of a work listed under its French title, found by its editions; or by none
        let work = json!({ "title": "Liens de sang" });
        assert!(of_the_editions(&asked("Kindred", "Octavia Butler"), &work, &editions, false).is_some());
        assert!(of_the_editions(&asked("Fledgling", "Octavia Butler"), &work, &editions, false).is_none());
        assert_eq!((year("2009-10-13T07:00:00Z"), year("March 1987"), year("[19--]"), year("9999")), (Some(2009), Some(1987), None, None));
    }

    #[test]
    fn a_damaged_file_is_an_empty_list_and_what_was_said_is_kept() {
        let data = std::env::temp_dir().join(format!("armarius-discover-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(&data).unwrap();
        assert_eq!(load(&data).unwrap(), Store::default());
        // (nothing changed: nothing written)
        change(&data, |_| ()).unwrap();
        assert!(!file(&data).exists());
        let kept = Kept {
            id: "one".into(),
            library: "l".into(),
            book: Suggestion { title: "Kindred".into(), authors: texts(&["Octavia E. Butler"]), ..Default::default() },
            known: Known { titles: texts(&["Liens de sang"]), ..Default::default() },
            ..Default::default()
        };
        change(&data, |store| store.suggestions.push(kept.clone())).unwrap();
        let refuses = |library: &str, title: &str, author: &str| load(&data).unwrap().refuses(library, &texts(&[title]), &texts(&[author])).map(|(code, _)| code);
        assert_eq!(refuses("l", "Kindred", "Octavia Butler"), Some("discoverShown"));
        assert_eq!((refuses("l", "Liens de sang", "Octavia Butler"), refuses("l", "Kindred", "Mira Sol")), (Some("discoverShown"), None));
        assert_eq!(refuses("another", "Kindred", "Octavia Butler"), None);
        change(&data, |store| store.not_for_me("one", 5)).unwrap();
        // (whichever library is open)
        assert_eq!(refuses("another", "Liens de sang", "Octavia Butler"), Some("discoverNotForMe"));
        assert!(load(&data).unwrap().suggestions.is_empty());
        std::fs::write(file(&data), b"{ \"suggestions\": [").unwrap();
        assert_eq!(load(&data).unwrap(), Store::default());
        // (a folder in its place cannot be read: nothing is written over it)
        std::fs::remove_file(file(&data)).unwrap();
        std::fs::create_dir(file(&data)).unwrap();
        assert!(change(&data, |store| store.refused.push(Refusal::default())).is_err());
        let _ = std::fs::remove_dir_all(&data);
    }
}
