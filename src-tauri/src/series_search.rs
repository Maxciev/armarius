//! "Look for the series online", in "To organize": the books a source lists under a series,
//! universe or franchise name ("Dragonlance", "Discworld", "Very Short Introductions"), found
//! in the library whatever their cards say, so that a whole series can be organized at once
//! even when its books carry neither its name nor a tag.
//!
//! Two sources, both for every kind of book (ISFDB, which the organizing itself asks, knows
//! only science fiction, fantasy and horror):
//! - Wikidata, free and without a key: the written works that belong to the item named, through
//!   "part of the series" or "part of" (at any depth, so a universe brings its sub-series),
//!   "fictional universe" and "media franchise";
//! - Hardcover, with the reader's connection or key: the series whose name holds the name asked
//!   for ("Dragonlance Chronicles", "Dragonlance: Legends"…) and their books.
//!
//! A book of the library is found when its title is the title of one of those works, and its
//! author one of the work's authors; a long, distinctive title is enough on its own, since the
//! books looked for are often the ones whose card is wrong.

use crate::calibre::Book;
use crate::error::{AppError, AppResult};
use crate::releases::http::{Body, Http};
use crate::sorting::collect::same_person;
use crate::titles::{norm, same_work, strip_bracket_number};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};
use std::time::Duration;

const WIKIDATA_API: &str = "https://www.wikidata.org/w/api.php";
const WIKIDATA_SPARQL: &str = "https://query.wikidata.org/sparql";
const WIKIDATA_INTERVAL: Duration = Duration::from_millis(1600);
const HARDCOVER_URL: &str = "https://api.hardcover.app/v1/graphql";
const HARDCOVER_INTERVAL: Duration = Duration::from_millis(1100);
/// Hardcover series read for one name, the most read first.
const HARDCOVER_MAX_SERIES: usize = 12;
/// Wikidata items asked about for one name (in one query).
const WIKIDATA_MAX_ITEMS: usize = 12;

/// A work as a source lists it.
#[derive(Clone, Debug, Default)]
pub struct Work {
    /// Its title, and its title in the interface's language when the source has one.
    pub titles: Vec<String>,
    pub authors: Vec<String>,
}

/// What one source gave.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SourceHit {
    pub source: &'static str,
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
    pub source: &'static str,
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
    let title = work.titles.iter().find(|t| same_work(t, &book.title))?;
    let ours: Vec<String> = book.authors.iter().map(|a| natural_order(a)).collect();
    let same_author = work.authors.iter().any(|theirs| ours.iter().any(|o| same_person(o, theirs)));
    let same_title = norm(&strip_bracket_number(title)) == norm(&strip_bracket_number(&book.title));
    (same_author || (same_title && distinctive(title))).then(|| title.clone())
}

/// The books of the library found among the works, each book once.
pub fn match_books(source: &'static str, works: &[Work], books: &[Book], seen: &mut HashSet<i64>) -> Vec<Match> {
    let mut out = Vec::new();
    for book in books {
        if seen.contains(&book.id) {
            continue;
        }
        if let Some(title) = works.iter().find_map(|w| is_work(w, book)) {
            seen.insert(book.id);
            out.push(Match { book: book.id, source, title });
        }
    }
    out
}

// ---------------------------------------------------------------- Wikidata

/// An interface language as Wikidata writes it ("fr", "pt-br"); "en" for anything else.
fn wikidata_language(language: &str) -> String {
    let l = language.trim().to_lowercase();
    if (2..=8).contains(&l.len()) && l.chars().all(|c| c.is_ascii_lowercase() || c == '-') {
        l
    } else {
        "en".into()
    }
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

fn wikidata_query(qids: &[String], language: &str) -> String {
    let roots: Vec<String> = qids.iter().map(|q| format!("wd:{q}")).collect();
    // Classes of written works: literary work, written work, book, novel, short story, short
    // story collection, novella, anthology. A direct "instance of" is enough, and much faster
    // than following subclasses.
    format!(
        r#"SELECT ?root ?book ?bookLabel ?localLabel (GROUP_CONCAT(DISTINCT ?authorLabel; separator="|") AS ?authors) WHERE {{
  VALUES ?root {{ {roots} }}
  {{ ?book (wdt:P179|wdt:P361)+ ?root }} UNION {{ ?book wdt:P1434 ?root }} UNION {{ ?book wdt:P8345 ?root }}
  VALUES ?type {{ wd:Q7725634 wd:Q47461344 wd:Q571 wd:Q8261 wd:Q49084 wd:Q1279564 wd:Q17518461 wd:Q2831984 }}
  ?book wdt:P31 ?type .
  OPTIONAL {{ ?book rdfs:label ?localLabel . FILTER(LANG(?localLabel) = "{language}") }}
  OPTIONAL {{ ?book wdt:P50 ?author }}
  SERVICE wikibase:label {{ bd:serviceParam wikibase:language "en,mul". ?book rdfs:label ?bookLabel . ?author rdfs:label ?authorLabel . }}
}} GROUP BY ?root ?book ?bookLabel ?localLabel LIMIT 5000"#,
        roots = roots.join(" ")
    )
}

fn is_qid(text: &str) -> bool {
    text.starts_with('Q') && text.len() > 1 && text[1..].chars().all(|c| c.is_ascii_digit())
}

/// The works Wikidata puts under these items, for each item (in one query).
fn wikidata_works(http: &Http, qids: &[String], language: &str) -> AppResult<BTreeMap<String, Vec<Work>>> {
    let answer = http.json(
        "wikidata-sparql",
        WIKIDATA_INTERVAL,
        "GET",
        WIKIDATA_SPARQL,
        &[("query", &wikidata_query(qids, language)), ("format", "json")],
        &[("Accept", "application/sparql-results+json")],
        Body::None,
        "source",
    )?;
    let mut by_root: BTreeMap<String, BTreeMap<String, Work>> = BTreeMap::new();
    for row in answer["results"]["bindings"].as_array().cloned().unwrap_or_default() {
        let value = |key: &str| row[key]["value"].as_str().map(str::to_string).filter(|v| !v.is_empty());
        let (Some(root), Some(id)) = (value("root"), value("book")) else {
            continue;
        };
        let root = root.rsplit('/').next().unwrap_or_default().to_string();
        let work = by_root.entry(root).or_default().entry(id).or_default();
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
    }
    Ok(by_root.into_iter().map(|(root, works)| (root, works.into_values().filter(|w| !w.titles.is_empty()).collect())).collect())
}

fn ask_wikidata(http: &Http, name: &str, language: &str, books: &[Book], seen: &mut HashSet<i64>, found: &mut Found) -> AppResult<()> {
    let language = wikidata_language(language);
    let items = wikidata_items(http, name, &language)?;
    if items.is_empty() {
        return Ok(());
    }
    let qids: Vec<String> = items.iter().map(|(q, _)| q.clone()).collect();
    let mut by_root = wikidata_works(http, &qids, &language)?;
    // the item listing the most works first: a universe before its series
    let mut listed: Vec<(String, String, Vec<Work>)> = items.into_iter().filter_map(|(q, label)| by_root.remove(&q).map(|works| (q, label, works))).filter(|(_, _, w)| !w.is_empty()).collect();
    listed.sort_by_key(|(_, _, works)| std::cmp::Reverse(works.len()));
    for (qid, label, works) in listed {
        found.sources.push(SourceHit { source: "wikidata", name: label, url: format!("https://www.wikidata.org/wiki/{qid}"), listed: works.len() });
        found.matches.extend(match_books("wikidata", &works, books, seen));
    }
    Ok(())
}

// ---------------------------------------------------------------- Hardcover

const HARDCOVER_SEARCH: &str = r#"query($q: String!) { search(query: $q, query_type: "Series", per_page: 25, page: 1) { results } }"#;

const HARDCOVER_SERIES: &str = r#"query($id: Int!) {
  series_by_pk(id: $id) {
    id name slug
    book_series { book { title cached_contributors } }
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

fn hardcover_works(series: &Value) -> Vec<Work> {
    series["book_series"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter_map(|row| {
            let book = &row["book"];
            let title = book["title"].as_str().filter(|t| !t.trim().is_empty())?.to_string();
            let authors = book["cached_contributors"]
                .as_array()
                .map(|people| {
                    people
                        .iter()
                        .filter(|p| matches!(p["contribution"].as_str(), None | Some("Author") | Some("")))
                        .filter_map(|p| p["author"]["name"].as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            Some(Work { titles: vec![title], authors })
        })
        .collect()
}

fn ask_hardcover(http: &Http, token: &str, name: &str, books: &[Book], seen: &mut HashSet<i64>, found: &mut Found) -> AppResult<()> {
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
    hits.sort_by_key(|(_, readers)| std::cmp::Reverse(*readers));
    for (id, _) in hits.into_iter().take(HARDCOVER_MAX_SERIES) {
        let data = hardcover(http, token, HARDCOVER_SERIES, json!({ "id": id }))?;
        let series = &data["series_by_pk"];
        let works = hardcover_works(series);
        if works.is_empty() {
            continue;
        }
        let slug = series["slug"].as_str().unwrap_or_default();
        found.sources.push(SourceHit {
            source: "hardcover",
            name: series["name"].as_str().unwrap_or(name).to_string(),
            url: format!("https://hardcover.app/series/{slug}"),
            listed: works.len(),
        });
        found.matches.extend(match_books("hardcover", &works, books, seen));
    }
    Ok(())
}

// ---------------------------------------------------------------- Both

/// Asks the sources about a series name and finds their books in the library. A source that
/// cannot be asked is named in `failed`; an error only when none could be.
pub fn find(http: &Http, name: &str, language: &str, hardcover_token: Option<&str>, books: &[Book]) -> AppResult<Found> {
    let name = name.trim();
    let mut found = Found::default();
    if compact(name).chars().count() < 3 {
        return Ok(found);
    }
    let mut seen: HashSet<i64> = HashSet::new();
    let mut errors: Vec<AppError> = Vec::new();
    if let Some(token) = hardcover_token
        && let Err(error) = ask_hardcover(http, token, name, books, &mut seen, &mut found)
    {
        found.failed.push("hardcover".into());
        errors.push(error);
    }
    if let Err(error) = ask_wikidata(http, name, language, books, &mut seen, &mut found) {
        found.failed.push("wikidata".into());
        errors.push(error);
    }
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
        Work { titles: vec![title.into()], authors: authors.iter().map(|a| a.to_string()).collect() }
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
        let found: Vec<i64> = match_books("wikidata", &works, &books, &mut seen).iter().map(|m| m.book).collect();
        assert_eq!(found, vec![1, 2, 4, 8]);
        // each book once, whichever source finds it first
        assert!(match_books("hardcover", &works, &books, &mut seen).is_empty());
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
    }

    #[test]
    fn languages_for_wikidata() {
        assert_eq!(wikidata_language("fr"), "fr");
        assert_eq!(wikidata_language("pt-BR"), "pt-br");
        assert_eq!(wikidata_language("fr\" . }"), "en");
    }
}
