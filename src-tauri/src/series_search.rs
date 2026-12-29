//! "Look for the series online", in "To organize": the books a source lists under a series,
//! universe or franchise name ("Dragonlance", "Discworld", "Very Short Introductions"), found
//! in the library whatever their cards say, so that a whole series can be organized at once
//! even when its books carry neither its name nor a tag. And the same lists work by work, each with
//! its place, its sub-series and its date where the source has them, for an assistant to put a saga
//! in order from several of them (docs/CONNECTOR.md, decision 13).
//!
//! Three sources:
//! - Wikidata, free and without a key: the written works that belong to the item named, through
//!   "part of the series" or "part of" (at any depth, so a universe brings its sub-series),
//!   "fictional universe" and "media franchise"; the "series ordinal" is a work's place;
//! - Hardcover, with the reader's connection or key: the series whose name holds the name asked
//!   for ("Dragonlance Chronicles", "Dragonlance: Legends"…), their books and their positions;
//! - ISFDB (`releases::isfdb`), which knows only science fiction, fantasy and horror: the series,
//!   with its sub-series, each numbered by itself, from the file kept of its database. The file may
//!   have to be brought: it is asked for an assistant, which waits; "Look for the series online"
//!   only reads what it answered that day.
//!
//! What a source answered is kept for the day in the data folder (`series-lists`).
//!
//! A book of the library is found when its title is the title of one of those works, and its
//! author one of the work's authors; a long, distinctive title is enough on its own, since the
//! books looked for are often the ones whose card is wrong.

use crate::calibre::Book;
use crate::error::{AppError, AppResult};
use crate::releases::http::{Body, Http};
use crate::releases::isfdb::Isfdb;
use crate::sorting::collect::{person, same_person};
use crate::titles::{norm, same_work, strip_bracket_number};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const WIKIDATA: &str = "wikidata";
pub const HARDCOVER: &str = "hardcover";
pub const ISFDB: &str = "isfdb";
const WIKIDATA_API: &str = "https://www.wikidata.org/w/api.php";
const WIKIDATA_SPARQL: &str = "https://query.wikidata.org/sparql";
const WIKIDATA_INTERVAL: Duration = Duration::from_millis(1600);
const HARDCOVER_URL: &str = "https://api.hardcover.app/v1/graphql";
const HARDCOVER_INTERVAL: Duration = Duration::from_millis(1100);
/// Hardcover series read for one name, the most read first.
const HARDCOVER_MAX_SERIES: usize = 12;
/// Wikidata items asked about for one name (in one query).
const WIKIDATA_MAX_ITEMS: usize = 12;
/// What a source answered is not asked again for this long.
const KEPT_FOR: i64 = 20 * 3600;
/// Its file is thrown away after this long: an order may be put against lists read days before.
const THROWN_AFTER: i64 = 8 * 24 * 3600;
/// Names whose lists are kept: a program that asks for name after name fills no disk.
const MOST_KEPT: usize = 40;

/// A work as a source lists it.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Work {
    /// The source's own number for it.
    pub id: String,
    /// Its title, then its others: in the interface's language, in translation, of an edition.
    pub titles: Vec<String>,
    pub authors: Vec<String>,
    /// Its number in the list, or in `part` when it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<f64>,
    /// The sub-series it is in, when the whole does not number it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
    /// When it came out, as far as the source says: "1987", "1987-11" or "1987-11-12".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub published: Option<String>,
    /// What it is when it is no novel: `short`, `collection`, `anthology`, `omnibus`, `other`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// A short work, a side edition… that the source does not number: only said of a book of the
    /// library. (A saga's page has more of them than of books.)
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub minor: bool,
}

/// What a source lists under one name. Its source and its name together say which list it is.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct List {
    pub source: String,
    /// The name of the series or universe there.
    pub name: String,
    pub url: String,
    /// `listed` when it numbers works, `none` when it numbers none. No source says whether its
    /// numbers are the order of publication or the story's.
    pub numbers: String,
    /// In the source's own order.
    pub works: Vec<Work>,
}

impl List {
    pub fn new(source: &str, name: String, url: String, works: Vec<Work>) -> List {
        let numbers = if works.iter().any(|work| work.place.is_some()) { "listed" } else { "none" };
        List { source: source.into(), name, url, numbers: numbers.into(), works }
    }
}

/// What the sources list under a name.
#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Lists {
    pub lists: Vec<List>,
    /// Sources that could not be asked (no connection, a refused key…).
    pub failed: Vec<String>,
}

/// What one source gave.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SourceHit {
    pub source: String,
    /// The name of the series or universe there.
    pub name: String,
    pub url: String,
    /// Works it lists.
    pub listed: usize,
}

/// A book of the library found in a source's list.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Match {
    pub book: i64,
    pub source: String,
    /// The title as the source writes it.
    pub title: String,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub sources: Vec<SourceHit>,
    pub matches: Vec<Match>,
    /// Sources that could not be asked (no connection, a refused key…).
    pub failed: Vec<String>,
}

/// Letters and digits only, no spaces: "Dragon Lance" and "Dragonlance" are the same name.
fn compact(text: &str) -> String {
    norm(text).chars().filter(|c| c.is_alphanumeric()).collect()
}

/// True when a source's name is the name asked for, or holds it ("Dragonlance Chronicles").
fn name_holds(name: &str, asked: &str) -> bool {
    let (name, asked) = (compact(name), compact(asked));
    !asked.is_empty() && name.contains(&asked)
}

/// "Thompson, Paul" → "Paul Thompson"; other names as they are.
pub(crate) fn natural_order(name: &str) -> String {
    match name.split_once(',') {
        Some((last, first)) if !first.contains(',') && !first.trim().is_empty() => format!("{} {}", first.trim(), last.trim()),
        _ => name.trim().to_string(),
    }
}

/// A title that names one book only: three words or more and fifteen letters or more
/// ("Dragons of Autumn Twilight", not "Betrayal" nor "The Companions").
fn distinctive(title: &str) -> bool {
    let n = norm(title);
    n.split(' ').filter(|w| !w.is_empty()).count() >= 3 && n.chars().filter(|c| c.is_alphanumeric()).count() >= 15
}

/// True when the book is this work: same title and an author in common. Without an author in
/// common (none named, or a wrong card: "Dragon Lance" as the author), the title has to be the
/// same title exactly, and long enough to name one book only.
pub fn is_work(work: &Work, book: &Book) -> Option<String> {
    let title = work.titles.iter().find(|t| same_work(t, &book.title) && !numbered_apart(t, &book.title))?;
    let ours: Vec<String> = book.authors.iter().map(|a| natural_order(a)).collect();
    let same_author = work.authors.iter().any(|theirs| ours.iter().any(|o| same_person(o, theirs)));
    let same_title = norm(&strip_bracket_number(title)) == norm(&strip_bracket_number(&book.title));
    (same_author || (same_title && distinctive(title))).then(|| title.clone())
}

/// Two titles that each say a number, and not the same one: "One Piece, Vol. 101" and "One Piece,
/// Vol. 102" are a letter apart, and two works. (A title may say one the other leaves out.)
pub(crate) fn numbered_apart(a: &str, b: &str) -> bool {
    let numbers =
        |title: &str| -> HashSet<String> { title_key(title).split(' ').filter(|word| word.chars().all(|c| c.is_ascii_digit())).map(|word| word.trim_start_matches('0').to_string()).collect() };
    let (a, b) = (numbers(a), numbers(b));
    !a.is_subset(&b) && !b.is_subset(&a)
}

// ---------------------------------------------------------------- The library's books

/// The library's books, to be found by a work's title and authors without a look at each: a list
/// may hold thousands of works, and the library thousands of books.
pub struct Finder<'a> {
    books: &'a [Book],
    by_title: HashMap<String, Vec<usize>>,
    /// By family name and first letter: two who differ in either are not one person.
    by_person: HashMap<(String, char), Vec<usize>>,
}

fn title_key(title: &str) -> String {
    norm(&strip_bracket_number(title))
}

fn person_key(name: &str) -> Option<(String, char)> {
    let words = person(name);
    Some((words.last()?.clone(), words.first()?.chars().next()?))
}

impl<'a> Finder<'a> {
    pub fn new(books: &'a [Book]) -> Finder<'a> {
        let mut by_title: HashMap<String, Vec<usize>> = HashMap::new();
        let mut by_person: HashMap<(String, char), Vec<usize>> = HashMap::new();
        for (at, book) in books.iter().enumerate() {
            by_title.entry(title_key(&book.title)).or_default().push(at);
            for key in book.authors.iter().filter_map(|author| person_key(&natural_order(author))).collect::<BTreeSet<_>>() {
                by_person.entry(key).or_default().push(at);
            }
        }
        Finder { books, by_title, by_person }
    }

    /// The library's books that are this work, each with the title that says so, in the library's
    /// order.
    pub fn books_of(&self, work: &Work) -> Vec<(&'a Book, String)> {
        let titled = work.titles.iter().filter_map(|title| self.by_title.get(&title_key(title)));
        let written = work.authors.iter().filter_map(|author| self.by_person.get(&person_key(author)?));
        let near: BTreeSet<usize> = titled.chain(written).flatten().copied().collect();
        near.into_iter().filter_map(|at| is_work(work, &self.books[at]).map(|title| (&self.books[at], title))).collect()
    }
}

/// The books of the library found among the works, each book once, in the library's order.
fn match_books(source: &str, works: &[Work], library: &Finder, seen: &mut HashSet<i64>) -> Vec<Match> {
    let mut out = Vec::new();
    for work in works {
        for (book, title) in library.books_of(work) {
            if seen.insert(book.id) {
                out.push(Match { book: book.id, source: source.into(), title });
            }
        }
    }
    out.sort_by_key(|found| found.book);
    out
}

/// What a list says of each book of the library it has: the work it is there, the one numbered when
/// it could be several.
pub fn works_of<'l>(list: &'l List, library: &Finder) -> HashMap<i64, &'l Work> {
    let mut out: HashMap<i64, &Work> = HashMap::new();
    let weight = |work: &Work| (work.place.is_some(), !work.minor);
    for work in &list.works {
        for (book, _) in library.books_of(work) {
            if out.get(&book.id).is_none_or(|known| weight(work) > weight(known)) {
                out.insert(book.id, work);
            }
        }
    }
    out
}

// ---------------------------------------------------------------- Wikidata

/// An interface language as Wikidata writes it ("fr", "pt-br"); "en" for anything else.
pub(crate) fn wikidata_language(language: &str) -> String {
    let l = language.trim().to_lowercase();
    if (2..=8).contains(&l.len()) && l.chars().all(|c| c.is_ascii_lowercase() || c == '-') { l } else { "en".into() }
}

/// The items Wikidata finds for this name, in the interface's language then in English: a
/// universe, its series, but also games and films, which hold no books and simply give nothing.
fn wikidata_items(http: &Http, name: &str, language: &str) -> AppResult<Vec<(String, String)>> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut languages = vec![language.to_string()];
    if language != "en" {
        languages.push("en".into());
    }
    for lang in &languages {
        let answer = http.json(
            "wikidata-api",
            WIKIDATA_INTERVAL,
            "GET",
            WIKIDATA_API,
            &[("action", "wbsearchentities"), ("search", name), ("language", lang), ("uselang", lang), ("type", "item"), ("limit", "10"), ("format", "json")],
            &[],
            Body::None,
            "source",
        )?;
        for item in answer["search"].as_array().cloned().unwrap_or_default() {
            let Some(id) = item["id"].as_str().filter(|id| is_qid(id)) else {
                continue;
            };
            let label = item["label"].as_str().unwrap_or_default();
            // the name it was found under: its label, or another name ("Dragonlance" for "Lancedragon")
            let matched = item["match"]["text"].as_str().unwrap_or(label);
            let description = item["description"].as_str().unwrap_or_default().to_lowercase();
            // pages of lists and articles hold no books
            if description.contains("wikimedia") || description.contains("scholarly article") {
                continue;
            }
            let named = [label, matched].iter().any(|n| name_holds(n, name) || name_holds(name, n));
            if named && !out.iter().any(|(known, _)| known == id) {
                out.push((id.to_string(), label.to_string()));
            }
        }
    }
    out.truncate(WIKIDATA_MAX_ITEMS);
    Ok(out)
}

/// The works under these items, a row for each series a work is directly in: that series, and the
/// work's number there when it has one.
fn wikidata_query(qids: &[String], language: &str) -> String {
    let roots: Vec<String> = qids.iter().map(|q| format!("wd:{q}")).collect();
    // Classes of written works: literary work, written work, book, novel, short story, short
    // story collection, novella, anthology. A direct "instance of" is enough, and much faster
    // than following subclasses.
    format!(
        r#"SELECT ?root ?book ?bookLabel ?localLabel ?direct ?directLabel (SAMPLE(?number) AS ?ordinal) (MIN(?date) AS ?published) (GROUP_CONCAT(DISTINCT ?authorLabel; separator="|") AS ?authors) WHERE {{
  VALUES ?root {{ {roots} }}
  {{ ?book (wdt:P179|wdt:P361)+ ?root }} UNION {{ ?book wdt:P1434 ?root }} UNION {{ ?book wdt:P8345 ?root }}
  VALUES ?type {{ wd:Q7725634 wd:Q47461344 wd:Q571 wd:Q8261 wd:Q49084 wd:Q1279564 wd:Q17518461 wd:Q2831984 }}
  ?book wdt:P31 ?type .
  OPTIONAL {{ ?book rdfs:label ?localLabel . FILTER(LANG(?localLabel) = "{language}") }}
  OPTIONAL {{ ?book wdt:P50 ?author }}
  OPTIONAL {{ ?book wdt:P577 ?date }}
  OPTIONAL {{ ?book p:P179 ?in . ?in ps:P179 ?direct . ?direct (wdt:P179|wdt:P361|wdt:P1434|wdt:P8345)* ?root . OPTIONAL {{ ?in pq:P1545 ?number }} }}
  SERVICE wikibase:label {{ bd:serviceParam wikibase:language "en,mul". ?book rdfs:label ?bookLabel . ?author rdfs:label ?authorLabel . ?direct rdfs:label ?directLabel . }}
}} GROUP BY ?root ?book ?bookLabel ?localLabel ?direct ?directLabel LIMIT 5000"#,
        roots = roots.join(" ")
    )
}

fn is_qid(text: &str) -> bool {
    text.starts_with('Q') && text.len() > 1 && text[1..].chars().all(|c| c.is_ascii_digit())
}

/// "2006-09-01T00:00:00Z" → "2006-09": Wikidata writes the first of the month, or of the year, for
/// what it does not know.
fn wikidata_date(text: &str) -> Option<String> {
    let day = text.get(..10).filter(|day| day.starts_with(|c: char| c.is_ascii_digit()))?;
    Some(day.strip_suffix("-01-01").or_else(|| day.strip_suffix("-01")).unwrap_or(day).to_string())
}

/// The series a work is directly in, by their items: their names, and its number there.
type Within = BTreeMap<String, (String, Option<f64>)>;

/// The works Wikidata puts under these items (their numbers and names), for each item: in one query.
fn wikidata_works(http: &Http, items: &[(String, String)], language: &str) -> AppResult<BTreeMap<String, Vec<Work>>> {
    let qids: Vec<String> = items.iter().map(|(qid, _)| qid.clone()).collect();
    let answer = http.json(
        "wikidata-sparql",
        WIKIDATA_INTERVAL,
        "GET",
        WIKIDATA_SPARQL,
        &[("query", &wikidata_query(&qids, language)), ("format", "json")],
        &[("Accept", "application/sparql-results+json")],
        Body::None,
        "source",
    )?;
    Ok(wikidata_read(&answer, items))
}

fn wikidata_read(answer: &Value, items: &[(String, String)]) -> BTreeMap<String, Vec<Work>> {
    let mut by_root: BTreeMap<String, BTreeMap<String, (Work, Within)>> = BTreeMap::new();
    for row in answer["results"]["bindings"].as_array().into_iter().flatten() {
        let value = |key: &str| row[key]["value"].as_str().map(str::to_string).filter(|v| !v.is_empty());
        let item = |key: &str| value(key).map(|address| address.rsplit('/').next().unwrap_or_default().to_string());
        let (Some(root), Some(id)) = (item("root"), item("book")) else {
            continue;
        };
        let (work, within) = by_root.entry(root).or_default().entry(id.clone()).or_default();
        work.id = id;
        for title in [value("bookLabel"), value("localLabel")].into_iter().flatten() {
            if !is_qid(&title) && !work.titles.contains(&title) {
                work.titles.push(title);
            }
        }
        for author in value("authors").unwrap_or_default().split('|').filter(|a| !a.is_empty() && !is_qid(a)) {
            if !work.authors.iter().any(|known| known == author) {
                work.authors.push(author.to_string());
            }
        }
        work.published = work.published.take().or_else(|| value("published").as_deref().and_then(wikidata_date));
        if let Some(direct) = item("direct") {
            let number = value("ordinal").and_then(|n| n.trim().parse::<f64>().ok()).filter(|n| n.is_finite() && *n >= 0.0);
            let known = within.entry(direct).or_insert_with(|| (value("directLabel").filter(|name| !is_qid(name)).unwrap_or_default(), None));
            known.1 = known.1.or(number);
        }
    }
    let named = |root: &str| items.iter().find(|(qid, _)| qid == root).map_or("", |(_, label)| label.as_str());
    by_root
        .into_iter()
        .map(|(root, works)| {
            let works = works.into_values().filter(|(work, _)| !work.titles.is_empty()).collect();
            let placed = wikidata_places(&root, named(&root), works);
            (root, placed)
        })
        .collect()
}

/// Gives each work one place: its number in the series asked about, else in the largest sub-series
/// that numbers it (Discworld's books are numbered in "Discworld", in "Rincewind" and in "Death").
/// Wikidata has no order of its own: the works of the whole come first, then the sub-series, the
/// oldest first; by their numbers, then by their dates.
fn wikidata_places(root: &str, name: &str, works: Vec<(Work, Within)>) -> Vec<Work> {
    let mut sizes: HashMap<String, usize> = HashMap::new();
    for series in works.iter().flat_map(|(_, within)| within.keys()) {
        *sizes.entry(series.clone()).or_default() += 1;
    }
    // (the world named "Discworld" numbers nothing, but the series of that name in it does)
    let whole = |series: &str, label: &str| series == root || (!name.is_empty() && compact(label) == compact(name));
    let mut placed: Vec<Work> = works
        .into_iter()
        .map(|(mut work, within)| {
            let best = within.iter().max_by_key(|(series, (label, number))| (number.is_some(), whole(series, label), sizes[*series], Reverse((*series).clone())));
            if let Some((series, (label, number))) = best {
                work.place = *number;
                work.part = (!whole(series, label) && !label.is_empty()).then(|| label.clone());
            }
            work
        })
        .collect();
    let date = |work: &Work| work.published.clone().unwrap_or_else(|| "9999".into());
    let mut begun: HashMap<Option<String>, String> = HashMap::new();
    for work in &placed {
        let first = begun.entry(work.part.clone()).or_insert_with(|| date(work));
        *first = date(work).min(first.clone());
    }
    placed.sort_by(|a, b| {
        let part = |work: &Work| (work.part.is_some(), begun[&work.part].clone(), work.part.clone());
        let place = |work: &Work| work.place.unwrap_or(f64::INFINITY);
        part(a).cmp(&part(b)).then(place(a).total_cmp(&place(b))).then_with(|| (date(a), &a.titles).cmp(&(date(b), &b.titles)))
    });
    placed
}

/// Two items of one name (a series and the world it is set in) are one list: the works of the
/// larger, then those only the other has. One whose works are all in another says nothing more.
fn wikidata_lists(items: Vec<(String, String)>, mut by_root: BTreeMap<String, Vec<Work>>) -> Vec<List> {
    let mut found: Vec<(String, String, Vec<Work>)> =
        items.into_iter().filter_map(|(qid, label)| by_root.remove(&qid).map(|works| (qid, label, works))).filter(|(_, _, works)| !works.is_empty()).collect();
    // the item listing the most works first: a universe before its series
    found.sort_by_key(|(_, _, works)| Reverse(works.len()));
    let holds = |works: &[Work], id: &str| works.iter().any(|work| work.id == id);
    let mut kept: Vec<(String, String, Vec<Work>)> = Vec::new();
    for (qid, label, works) in found {
        if let Some((_, _, same)) = kept.iter_mut().find(|(_, name, _)| compact(name) == compact(&label)) {
            let more: Vec<Work> = works.into_iter().filter(|work| !holds(same, &work.id)).collect();
            same.extend(more);
        } else if !kept.iter().any(|(_, _, larger)| works.iter().all(|work| holds(larger, &work.id))) {
            kept.push((qid, label, works));
        }
    }
    kept.into_iter().map(|(qid, label, works)| List::new(WIKIDATA, label, format!("https://www.wikidata.org/wiki/{qid}"), works)).collect()
}

fn ask_wikidata(http: &Http, name: &str, language: &str) -> AppResult<Vec<List>> {
    let language = wikidata_language(language);
    let items = wikidata_items(http, name, &language)?;
    if items.is_empty() {
        return Ok(Vec::new());
    }
    let by_root = wikidata_works(http, &items, &language)?;
    Ok(wikidata_lists(items, by_root))
}

// ---------------------------------------------------------------- Hardcover

const HARDCOVER_SEARCH: &str = r#"query($q: String!) { search(query: $q, query_type: "Series", per_page: 25, page: 1) { results } }"#;

const HARDCOVER_SERIES: &str = r#"query($id: Int!) {
  series_by_pk(id: $id) {
    id name slug
    book_series {
      position
      book { slug title release_date release_year users_count cached_contributors }
    }
  }
}"#;

fn hardcover(http: &Http, token: &str, query: &str, variables: Value) -> AppResult<Value> {
    let auth = format!("Bearer {token}");
    let body = json!({ "query": query, "variables": variables });
    let answer = http.json("hardcover", HARDCOVER_INTERVAL, "POST", HARDCOVER_URL, &[], &[("Authorization", &auth), ("Content-Type", "application/json")], Body::Json(&body), "hardcoverToken")?;
    if let Some(error) = answer.get("errors").and_then(|e| e.get(0)) {
        let message = error.get("message").and_then(Value::as_str).unwrap_or("unknown error");
        return Err(AppError::new("source", format!("hardcover: {message}")));
    }
    Ok(answer["data"].clone())
}

/// The series' books, in the order of their positions. Several records may share one (editions,
/// translations): they are one work, under the title most readers have, then its others. A record
/// without a position is mostly a box set or an edition cut in two: a minor one.
fn hardcover_works(series: &Value) -> Vec<Work> {
    let mut rows: Vec<(i64, Work)> = Vec::new();
    for row in series["book_series"].as_array().into_iter().flatten() {
        let book = &row["book"];
        let Some(title) = book["title"].as_str().map(str::trim).filter(|t| !t.is_empty()) else {
            continue;
        };
        let writer = |p: &&Value| matches!(p["contribution"].as_str(), None | Some("Author") | Some(""));
        let authors = book["cached_contributors"].as_array().into_iter().flatten().filter(writer).filter_map(|p| p["author"]["name"].as_str().map(str::to_string)).collect();
        let place = row["position"].as_f64().filter(|p| p.is_finite() && *p >= 0.0 && !crate::releases::hardcover::is_side_edition(title));
        let day = book["release_date"].as_str().filter(|d| d.len() == 10).map(str::to_string);
        let work = Work {
            id: book["slug"].as_str().unwrap_or(title).to_string(),
            titles: vec![title.to_string()],
            authors,
            place,
            published: day.or_else(|| book["release_year"].as_i64().map(|year| year.to_string())),
            minor: place.is_none(),
            ..Work::default()
        };
        rows.push((book["users_count"].as_i64().unwrap_or(0), work));
    }
    // by position, the most read first; then those without one
    let place = |work: &Work| work.place.unwrap_or(f64::INFINITY);
    rows.sort_by(|a, b| place(&a.1).total_cmp(&place(&b.1)).then(b.0.cmp(&a.0)));
    let mut out: Vec<Work> = Vec::new();
    for (_, work) in rows {
        match out.last_mut().filter(|last| work.place.is_some() && last.place == work.place) {
            Some(same) => {
                let titles: Vec<String> = work.titles.into_iter().filter(|title| !same.titles.contains(title)).collect();
                let authors: Vec<String> = work.authors.into_iter().filter(|author| !same.authors.contains(author)).collect();
                same.titles.extend(titles);
                same.authors.extend(authors);
            }
            None => out.push(work),
        }
    }
    out
}

fn ask_hardcover(http: &Http, token: &str, name: &str) -> AppResult<Vec<List>> {
    let data = hardcover(http, token, HARDCOVER_SEARCH, json!({ "q": name }))?;
    let mut hits: Vec<(i64, i64)> = data["search"]["results"]["hits"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter_map(|hit| {
            let doc = &hit["document"];
            let id = doc["id"].as_str().and_then(|s| s.parse().ok()).or_else(|| doc["id"].as_i64())?;
            let holds = name_holds(doc["name"].as_str().unwrap_or_default(), name);
            (holds && doc["books_count"].as_i64().unwrap_or(0) > 0).then(|| (id, doc["readers_count"].as_i64().unwrap_or(0)))
        })
        .collect();
    hits.sort_by_key(|(_, readers)| Reverse(*readers));
    let mut lists = Vec::new();
    for (id, _) in hits.into_iter().take(HARDCOVER_MAX_SERIES) {
        let data = hardcover(http, token, HARDCOVER_SERIES, json!({ "id": id }))?;
        let series = &data["series_by_pk"];
        let works = hardcover_works(series);
        if works.is_empty() {
            continue;
        }
        let slug = series["slug"].as_str().unwrap_or_default();
        lists.push(List::new(HARDCOVER, series["name"].as_str().unwrap_or(name).to_string(), format!("https://hardcover.app/series/{slug}"), works));
    }
    Ok(lists)
}

// ---------------------------------------------------------------- Kept for the day

/// What one source answered.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
struct Asked {
    /// Seconds since 1970.
    at: i64,
    lists: Vec<List>,
    failed: bool,
}

/// What the sources answered about one name, in one language: a file of the data folder.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
struct Kept {
    name: String,
    language: String,
    sources: BTreeMap<String, Asked>,
}

impl Kept {
    fn last(&self) -> i64 {
        self.sources.values().map(|asked| asked.at).max().unwrap_or(0)
    }

    fn lists(&self) -> Lists {
        let mut out = Lists::default();
        for source in [ISFDB, HARDCOVER, WIKIDATA] {
            let Some(asked) = self.sources.get(source) else { continue };
            if asked.failed {
                out.failed.push(source.into());
            }
            out.lists.extend(asked.lists.iter().cloned());
        }
        out
    }
}

fn folder(data: &Path) -> PathBuf {
    data.join("series-lists")
}

fn file_of(data: &Path, name: &str, language: &str) -> PathBuf {
    // FNV-1a: the same file from one version of Armarius to the next
    let key = format!("{}|{}", compact(name), wikidata_language(language));
    let hash = key.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    folder(data).join(format!("{hash:016x}.json"))
}

fn read_kept(file: &Path) -> Option<Kept> {
    serde_json::from_slice(&std::fs::read(file).ok()?).ok()
}

fn kept_as(data: &Path, name: &str, language: &str) -> Kept {
    // (a file that cannot be read is asked again)
    read_kept(&file_of(data, name, language)).filter(|kept| compact(&kept.name) == compact(name)).unwrap_or_else(|| Kept {
        name: name.trim().into(),
        language: wikidata_language(language),
        sources: BTreeMap::new(),
    })
}

/// Every file kept, the last read first; those too old, or one too many, are thrown away.
fn all_kept(data: &Path, now: i64) -> Vec<Kept> {
    let mut out: Vec<Kept> = Vec::new();
    for file in std::fs::read_dir(folder(data)).into_iter().flatten().flatten().map(|entry| entry.path()) {
        match read_kept(&file) {
            Some(kept) if now - kept.last() < THROWN_AFTER => out.push(kept),
            _ => drop(std::fs::remove_file(&file)),
        }
    }
    out.sort_by_key(|kept| Reverse(kept.last()));
    for kept in out.drain(MOST_KEPT.min(out.len())..) {
        drop(std::fs::remove_file(file_of(data, &kept.name, &kept.language)));
    }
    out
}

fn keep(data: &Path, kept: &Kept) -> AppResult<()> {
    std::fs::create_dir_all(folder(data))?;
    let bytes = serde_json::to_vec(kept).map_err(|e| AppError::new("internal", e))?;
    crate::durable::write(&file_of(data, &kept.name, &kept.language), &bytes)?;
    Ok(())
}

/// A source's name, for the user.
pub fn shown(source: &str) -> &str {
    match source {
        WIKIDATA => "Wikidata",
        HARDCOVER => "Hardcover",
        ISFDB => "ISFDB",
        other => other,
    }
}

/// Whether a name says enough to be looked for.
pub fn enough(name: &str) -> bool {
    compact(name).chars().count() >= 3
}

/// The sources that still have to be asked about a name: those that have not answered that day.
/// `rest`: how long one that failed is let alone, in seconds. Hardcover only with the reader's key,
/// ISFDB only for who can wait.
pub fn to_ask(data: &Path, name: &str, language: &str, with_hardcover: bool, with_isfdb: bool, now: i64, rest: i64) -> Vec<&'static str> {
    let kept = kept_as(data, name, language);
    let fresh = |source: &str| kept.sources.get(source).is_some_and(|asked| (0..if asked.failed { rest } else { KEPT_FOR }).contains(&(now - asked.at)));
    [(WIKIDATA, true), (HARDCOVER, with_hardcover), (ISFDB, with_isfdb)].into_iter().filter(|(source, wanted)| *wanted && !fresh(source)).map(|(source, _)| source).collect()
}

/// What was answered about a name, whenever that was; none when it was never asked.
pub fn kept(data: &Path, name: &str, language: &str) -> Option<Lists> {
    let kept = kept_as(data, name, language);
    (!kept.sources.is_empty()).then(|| kept.lists())
}

/// The lists last read under these names, in whichever language: what an order is put against.
/// The error is the first name nothing was asked about.
pub fn read_under(data: &Path, names: &[String], now: i64) -> Result<Lists, String> {
    let all = all_kept(data, now);
    let mut out = Lists::default();
    for name in names {
        let kept = all.iter().find(|kept| compact(&kept.name) == compact(name)).ok_or_else(|| name.clone())?.lists();
        for list in kept.lists {
            if !out.lists.iter().any(|known| known.source == list.source && (known.name == list.name || known.url == list.url)) {
                out.lists.push(list);
            }
        }
        out.failed.extend(kept.failed.into_iter().filter(|source| !out.failed.contains(source)).collect::<Vec<_>>());
    }
    Ok(out)
}

/// Asks these sources about a name, one after the other, and keeps what each answers as it comes.
/// `progress` is given how many have answered, then the one being asked. Returns why those that
/// could not be asked could not; stopped on the way (`cancelled`), what the others said is kept.
#[allow(clippy::too_many_arguments)]
pub fn ask(http: &Http, data: &Path, name: &str, language: &str, hardcover_token: Option<&str>, which: &[&'static str], now: i64, progress: &dyn Fn(usize, &str)) -> AppResult<Vec<AppError>> {
    let name = name.trim();
    let mut errors = Vec::new();
    for (done, source) in which.iter().copied().enumerate() {
        progress(done, source);
        let answer = match (source, hardcover_token) {
            (WIKIDATA, _) => ask_wikidata(http, name, language),
            (HARDCOVER, Some(token)) => ask_hardcover(http, token, name),
            (ISFDB, _) => ask_isfdb(http, data, name),
            _ => continue,
        };
        let (lists, failed) = match answer {
            Ok(lists) => (named_apart(lists), false),
            Err(error) if error.code == "cancelled" => return Err(error),
            Err(error) => {
                errors.push(error);
                (Vec::new(), true)
            }
        };
        // (read again: another asking may have ended meanwhile)
        let mut kept = kept_as(data, name, language);
        kept.sources.insert(source.into(), Asked { at: now, lists, failed });
        keep(data, &kept)?;
    }
    progress(which.len(), "");
    all_kept(data, now);
    Ok(errors)
}

/// ISFDB's lists, from the file kept of it. That there is none is said, unlike in a check: whoever
/// asked is told that a list is missing.
fn ask_isfdb(http: &Http, data: &Path, name: &str) -> AppResult<Vec<List>> {
    let file = Isfdb::brought(data, &http.cancel_flag()).ok_or_else(|| AppError::new("source", "isfdb: no file of it yet"))?;
    crate::releases::isfdb::lists(&file, name)
}

/// A source's lists, no two of the same name: a second "Foundation" is said with its author.
fn named_apart(mut lists: Vec<List>) -> Vec<List> {
    let mut seen: HashSet<String> = HashSet::new();
    for list in &mut lists {
        let plain = list.name.clone();
        if seen.contains(&list.name)
            && let Some(author) = list.works.iter().find_map(|work| work.authors.first())
        {
            list.name = format!("{plain} ({author})");
        }
        let mut n = 2;
        while !seen.insert(list.name.clone()) {
            list.name = format!("{plain} ({n})");
            n += 1;
        }
    }
    lists
}

// ---------------------------------------------------------------- "Look for the series online"

/// Asks the sources about a series name and finds their books in the library. A source that
/// cannot be asked is named in `failed`; an error only when none could be. ISFDB is too slow for a
/// user who waits: its lists count when an assistant had them read that day.
pub fn find(http: &Http, data: &Path, name: &str, language: &str, hardcover_token: Option<&str>, books: &[Book], now: i64) -> AppResult<Found> {
    let name = name.trim();
    let mut found = Found::default();
    if !enough(name) {
        return Ok(found);
    }
    let which = to_ask(data, name, language, hardcover_token.is_some(), false, now, 0);
    let errors = ask(http, data, name, language, hardcover_token, &which, now, &|_, _| {})?;
    let lists = kept(data, name, language).unwrap_or_default();
    let library = Finder::new(books);
    let mut seen: HashSet<i64> = HashSet::new();
    for list in &lists.lists {
        found.sources.push(SourceHit { source: list.source.clone(), name: list.name.clone(), url: list.url.clone(), listed: list.works.len() });
        found.matches.extend(match_books(&list.source, &list.works, &library, &mut seen));
    }
    // (an ISFDB that failed for an assistant is not this search's failure)
    found.failed = lists.failed.into_iter().filter(|source| source != ISFDB).collect();
    if found.sources.is_empty()
        && let Some(error) = errors.into_iter().next()
    {
        return Err(error);
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book(id: i64, title: &str, authors: &[&str]) -> Book {
        Book { id, title: title.into(), authors: authors.iter().map(|a| a.to_string()).collect(), ..Default::default() }
    }

    fn work(title: &str, authors: &[&str]) -> Work {
        Work { titles: vec![title.into()], authors: authors.iter().map(|a| a.to_string()).collect(), ..Work::default() }
    }

    fn data(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("armarius-lists-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn names_hold_one_another_whatever_the_spaces() {
        assert!(name_holds("Dragonlance Chronicles", "Dragon Lance"));
        assert!(name_holds("Dragonlance: Legends", "dragonlance"));
        assert!(!name_holds("Forgotten Realms", "Dragonlance"));
    }

    #[test]
    fn a_book_is_found_by_title_and_author() {
        let works = [
            work("Dragons of Autumn Twilight", &["Margaret Weis", "Tracy Hickman"]),
            work("Betrayal", &["Jean Rabe"]),
            work("Darkness and Light", &["Paul B. Thompson"]),
            // a work whose author the source does not give
            work("Tempest", &[]),
        ];
        let books = [
            book(1, "Dragons of Autumn Twilight", &["Margaret Weis"]),
            book(2, "Betrayal", &["Rabe, Jean"]),
            // another "Betrayal": a short title needs its author
            book(3, "Betrayal", &["Someone Else"]),
            // a title that only ends like a work's, by someone else
            book(6, "Of Darkness and Light [2]", &["Ryan Cahill"]),
            // a long title is enough, the card's author being wrong
            book(4, "Dragons of Autumn Twilight", &["Dragon Lance"]),
            book(5, "The Color of Magic", &["Terry Pratchett"]),
            book(7, "Tempest", &["Troy Denning"]),
            book(8, "Darkness & Light", &["Paul B. Thompson"]),
        ];
        let mut seen = HashSet::new();
        let library = Finder::new(&books);
        let found: Vec<i64> = match_books("wikidata", &works, &library, &mut seen).iter().map(|m| m.book).collect();
        assert_eq!(found, vec![1, 2, 4, 8]);
        // each book once, whichever source finds it first
        assert!(match_books("hardcover", &works, &library, &mut seen).is_empty());
        // the same books as a look at each of them finds
        for work in &works {
            let each: Vec<i64> = books.iter().filter(|b| is_work(work, b).is_some()).map(|b| b.id).collect();
            assert_eq!(library.books_of(work).iter().map(|(b, _)| b.id).collect::<Vec<_>>(), each, "{work:?}");
        }
    }

    #[test]
    fn two_volumes_a_figure_apart_are_two_works() {
        let volume = |n: usize| Work { titles: vec![format!("The Lamplighter Chronicle, Vol. {n}")], authors: vec!["Ada Vale".into()], place: Some(n as f64), ..Default::default() };
        let books: Vec<Book> = [101, 102, 7].map(|n| Book { id: n, title: format!("The Lamplighter Chronicle, Vol. {n:03}"), authors: vec!["Ada Vale".into()], ..Default::default() }).into();
        let list = List::new("isfdb", "The Lamplighter Chronicle".into(), String::new(), (1..=110).map(volume).collect());
        let places: BTreeMap<i64, Option<f64>> = works_of(&list, &Finder::new(&books)).into_iter().map(|(book, work)| (book, work.place)).collect();
        assert_eq!(places, BTreeMap::from([(7, Some(7.0)), (101, Some(101.0)), (102, Some(102.0))]));
        // (a number only one of the two says tells nothing)
        assert!(!numbered_apart("Lamps 3: The Night Watch", "The Night Watch") && !numbered_apart("2001: A Lamp Odyssey", "A Lamp Odyssey [4]"));
    }

    #[test]
    fn reads_hardcover_series() {
        let series = json!({ "book_series": [
            { "book": { "title": "Time of the Twins", "cached_contributors": [{ "author": { "name": "Margaret Weis" }, "contribution": null }, { "author": { "name": "Someone" }, "contribution": "Illustrator" }] } },
            { "book": { "title": "", "cached_contributors": [] } }
        ]});
        let works = hardcover_works(&series);
        assert_eq!(works.len(), 1);
        assert_eq!(works[0].authors, vec!["Margaret Weis".to_string()]);
        // (nothing numbers it)
        assert!(works[0].place.is_none() && works[0].minor);
    }

    #[test]
    fn a_position_of_hardcover_is_one_work_whatever_its_editions() {
        let row = |position: Value, title: &str, users: i64| json!({ "position": position, "book": { "slug": title, "title": title, "release_date": null, "release_year": 1990, "users_count": users, "cached_contributors": [{ "author": { "name": "Ada Vale" }, "contribution": null }] } });
        let works = hardcover_works(&json!({ "book_series": [
            row(json!(2), "The Second Lamp", 40),
            row(json!(1), "Die erste Lampe", 2),
            row(json!(1), "The First Lamp", 90),
            row(json!(1.5), "A Lamp Between", 5),
            row(json!(1), "The Lamps Box Set", 200),
            row(Value::Null, "The First Lamp (1 of 2)", 1),
        ]}));
        let said: Vec<(Option<f64>, Vec<&str>, bool)> = works.iter().map(|w| (w.place, w.titles.iter().map(String::as_str).collect(), w.minor)).collect();
        assert_eq!(said[0], (Some(1.0), vec!["The First Lamp", "Die erste Lampe"], false));
        assert_eq!((said[1].0, said[2].0), (Some(1.5), Some(2.0)));
        assert!(said[3..].iter().all(|(place, _, minor)| place.is_none() && *minor) && said.len() == 5);
        assert_eq!(works[0].published.as_deref(), Some("1990"));
        assert_eq!(List::new(HARDCOVER, "Lamps".into(), String::new(), works).numbers, "listed");
    }

    /// A row of Wikidata's answer: the item asked about, the work, the series it is directly in and
    /// its number there.
    fn row(root: &str, book: &str, title: &str, direct: Option<(&str, &str)>, ordinal: Option<&str>, published: Option<&str>) -> Value {
        let item = |id: &str| json!({ "value": format!("http://www.wikidata.org/entity/{id}") });
        let mut row = json!({ "root": item(root), "book": item(book), "bookLabel": { "value": title }, "authors": { "value": "Ada Vale" } });
        if let Some((id, label)) = direct {
            row["direct"] = item(id);
            row["directLabel"] = json!({ "value": label });
        }
        for (key, value) in [("ordinal", ordinal), ("published", published)] {
            if let Some(value) = value {
                row[key] = json!({ "value": value });
            }
        }
        row
    }

    #[test]
    fn wikidata_places_a_work_in_the_whole_else_in_its_sub_series() {
        let (lamps, keepers, world) = (("Q1", "Lamps"), ("Q2", "Keepers"), ("Q3", "Lamps"));
        let mut rows = vec![
            // numbered in the whole and in a sub-series: the whole's number is its place
            row("Q1", "Q10", "The First Lamp", Some(keepers), Some("1"), Some("1990-03-01T00:00:00Z")),
            row("Q1", "Q10", "The First Lamp", Some(lamps), Some("1"), Some("1990-03-01T00:00:00Z")),
            row("Q1", "Q11", "The Second Lamp", Some(lamps), Some("2"), Some("1991-01-01T00:00:00Z")),
            // in a sub-series alone
            row("Q1", "Q12", "The Keeper", Some(keepers), Some("2"), Some("1995-06-17T00:00:00Z")),
            row("Q1", "Q13", "A Keeper's Tale", Some(keepers), None, None),
            row("Q1", "Q14", "Lamps: a Companion", Some(lamps), None, Some("t1234")),
        ];
        // the world of the same name, whose items say the series they are in, and one more
        rows.push(row("Q3", "Q10", "The First Lamp", Some(lamps), Some("1"), None));
        rows.push(row("Q3", "Q15", "The Lampless", None, None, Some("2001-01-01T00:00:00Z")));
        // an item whose works are all in the larger one
        rows.push(row("Q2", "Q12", "The Keeper", Some(keepers), Some("2"), None));
        let items: Vec<(String, String)> = [world, lamps, keepers].iter().map(|(id, name)| (id.to_string(), name.to_string())).collect();
        let answer = json!({ "results": { "bindings": rows } });
        let lists = wikidata_lists(items.clone(), wikidata_read(&answer, &items));
        assert_eq!(lists.len(), 1, "{lists:?}");
        assert_eq!((lists[0].name.as_str(), lists[0].url.as_str(), lists[0].numbers.as_str()), ("Lamps", "https://www.wikidata.org/wiki/Q1", "listed"));
        type Said<'a> = (&'a str, Option<f64>, Option<&'a str>, Option<&'a str>);
        let said: Vec<Said> = lists[0].works.iter().map(|w| (w.titles[0].as_str(), w.place, w.part.as_deref(), w.published.as_deref())).collect();
        assert_eq!(
            said,
            vec![
                ("The First Lamp", Some(1.0), None, Some("1990-03")),
                ("The Second Lamp", Some(2.0), None, Some("1991")),
                ("Lamps: a Companion", None, None, None),
                ("The Keeper", Some(2.0), Some("Keepers"), Some("1995-06-17")),
                ("A Keeper's Tale", None, Some("Keepers"), None),
                ("The Lampless", None, None, Some("2001")),
            ]
        );
    }

    #[test]
    fn what_a_source_answered_is_kept_for_the_day() {
        let data = data("kept");
        let now = 1_800_000_000;
        assert_eq!(to_ask(&data, "Lamps", "fr", true, true, now, 0), vec![WIKIDATA, HARDCOVER, ISFDB]);
        assert_eq!(to_ask(&data, "Lamps", "fr", false, false, now, 0), vec![WIKIDATA]);
        let list = List::new(WIKIDATA, "Lamps".into(), "https://w/Q1".into(), vec![work("The First Lamp", &["Ada Vale"])]);
        let mut asked = Kept { name: "Lamps".into(), language: "fr".into(), sources: BTreeMap::new() };
        asked.sources.insert(WIKIDATA.into(), Asked { at: now, lists: vec![list.clone()], failed: false });
        asked.sources.insert(ISFDB.into(), Asked { at: now, lists: Vec::new(), failed: true });
        keep(&data, &asked).unwrap();
        // the same name otherwise written; one that failed is asked again, but not at once
        assert_eq!(to_ask(&data, "LAMPS ", "FR", true, true, now + 60, 300), vec![HARDCOVER]);
        assert_eq!(to_ask(&data, "Lamps", "fr", false, true, now + 301, 300), vec![ISFDB]);
        assert_eq!(to_ask(&data, "Lamps", "fr", false, false, now + KEPT_FOR, 0), vec![WIKIDATA]);
        // another language has titles of its own
        assert_eq!(to_ask(&data, "Lamps", "de", false, false, now, 0), vec![WIKIDATA]);
        let read = kept(&data, "Lamps", "fr").unwrap();
        assert_eq!((read.lists, read.failed), (vec![list.clone()], vec!["isfdb".to_string()]));
        // an order is put against them in whichever language they were read, the next day too
        assert_eq!(read_under(&data, &["lamps".into()], now + 2 * KEPT_FOR).unwrap().lists, vec![list]);
        assert_eq!(read_under(&data, &["lamps".into(), "Keepers".into()], now).unwrap_err(), "Keepers");
        assert!(read_under(&data, &["Lamps".into()], now + THROWN_AFTER).is_err());
        assert!(kept(&data, "Lamps", "fr").is_none(), "a file too old is thrown away");
        // and no more names than so many, the last read
        for n in 0..MOST_KEPT as i64 + 3 {
            let sources = BTreeMap::from([(WIKIDATA.to_string(), Asked { at: now + n, lists: Vec::new(), failed: false })]);
            keep(&data, &Kept { name: format!("Saga {n}"), language: "en".into(), sources }).unwrap();
        }
        assert_eq!(all_kept(&data, now + 60).len(), MOST_KEPT);
        assert!(kept(&data, "Saga 2", "en").is_none() && kept(&data, "Saga 3", "en").is_some());
        std::fs::remove_dir_all(&data).unwrap();
    }

    #[test]
    fn two_lists_of_one_name_are_told_apart() {
        let list = |author: &str| List::new(HARDCOVER, "Lamps".into(), String::new(), vec![work("One", &[author])]);
        let names: Vec<String> = named_apart(vec![list("Ada Vale"), list("Bo Reed"), list("Bo Reed")]).into_iter().map(|l| l.name).collect();
        assert_eq!(names, vec!["Lamps", "Lamps (Bo Reed)", "Lamps (2)"]);
    }

    #[test]
    fn languages_for_wikidata() {
        assert_eq!(wikidata_language("fr"), "fr");
        assert_eq!(wikidata_language("pt-BR"), "pt-br");
        assert_eq!(wikidata_language("fr\" . }"), "en");
    }
}
