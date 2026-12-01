//! Wikidata (https://www.wikidata.org): free, no key. Series are items whose works
//! point to them with "part of the series" (P179) and a position (P1545).

use super::http::{Body, Http};
use super::{Catalog, OwnedBook, RawVolume};
use crate::error::AppResult;
use crate::titles::same_work;
use std::collections::BTreeMap;
use std::time::Duration;

const SEARCH_URL: &str = "https://www.wikidata.org/w/api.php";
const SPARQL_URL: &str = "https://query.wikidata.org/sparql";
const INTERVAL: Duration = Duration::from_millis(1600);

fn parts_query(qid: &str, language: &str) -> String {
    format!(
        r#"SELECT ?book ?bookLabel ?ordinal ?date ?publisherLabel ?authorLabel WHERE {{
  ?book p:P179 ?statement . ?statement ps:P179 wd:{qid} .
  OPTIONAL {{ ?statement pq:P1545 ?ordinal }}
  OPTIONAL {{ ?book wdt:P577 ?date }}
  OPTIONAL {{ ?book wdt:P123 ?publisher }}
  OPTIONAL {{ ?book wdt:P50 ?author }}
  SERVICE wikibase:label {{ bd:serviceParam wikibase:language "{language},en,mul". }}
}} LIMIT 600"#
    )
}

fn candidates(http: &Http, query: &str, language: &str) -> AppResult<Vec<String>> {
    let answer = http.json(
        "wikidata-api",
        INTERVAL,
        "GET",
        SEARCH_URL,
        &[("action", "wbsearchentities"), ("search", query), ("language", language), ("uselang", "en"), ("type", "item"), ("limit", "8"), ("format", "json")],
        &[],
        Body::None,
        "source",
    )?;
    Ok(answer["search"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter(|item| item["description"].as_str().map(|d| d.to_lowercase().contains("series")).unwrap_or(false))
        .filter_map(|item| item["id"].as_str().map(str::to_string))
        .take(3)
        .collect())
}

fn parts(http: &Http, qid: &str, language: &str) -> AppResult<Vec<RawVolume>> {
    let query = parts_query(qid, language);
    let answer = http.json(
        "wikidata-sparql",
        INTERVAL,
        "GET",
        SPARQL_URL,
        &[("query", &query), ("format", "json")],
        &[("Accept", "application/sparql-results+json")],
        Body::None,
        "source",
    )?;
    let mut by_position: BTreeMap<i64, RawVolume> = BTreeMap::new();
    // One row per author (and per date): each book's authors, gathered.
    let mut authors: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for row in answer["results"]["bindings"].as_array().cloned().unwrap_or_default() {
        let value = |key: &str| row[key]["value"].as_str().map(str::to_string);
        let Some(position) = value("ordinal").and_then(|o| o.trim().parse::<f64>().ok()).filter(|p| *p > 0.0) else {
            continue;
        };
        let Some(title) = value("bookLabel").filter(|t| !(t.starts_with('Q') && t[1..].chars().all(|c| c.is_ascii_digit()))) else {
            continue;
        };
        // "+1987-11-01T00:00:00Z" → "1987-11-01"
        let date = super::clean_date(value("date").map(|d| d.trim_start_matches('+').to_string()));
        let year = date.as_deref().and_then(|d| d.get(..4)).and_then(|y| y.parse().ok());
        let url = value("book");
        let publisher = value("publisherLabel").filter(|p| !(p.starts_with('Q') && p[1..].chars().all(|c| c.is_ascii_digit())));
        if let (Some(book), Some(author)) = (&url, value("authorLabel").filter(|a| !(a.starts_with('Q') && a[1..].chars().all(|c| c.is_ascii_digit())))) {
            let list = authors.entry(book.clone()).or_default();
            if !list.contains(&author) {
                list.push(author);
            }
        }
        let volume = RawVolume { position, title, date, year, readers: None, url, publisher, isbn: None, authors: Vec::new() };
        let key = (position * 1000.0).round() as i64;
        match by_position.get(&key) {
            Some(existing) if existing.date <= volume.date || volume.date.is_none() => {}
            _ => {
                by_position.insert(key, volume);
            }
        }
    }
    Ok(by_position
        .into_values()
        .map(|mut volume| {
            volume.authors = volume.url.as_ref().and_then(|u| authors.get(u)).cloned().unwrap_or_default();
            volume
        })
        .collect())
}

/// Finds the Wikidata series matching the user's books (at least one shared title).
pub fn find(http: &Http, query: &str, language: &str, owned: &[OwnedBook]) -> AppResult<Option<Catalog>> {
    for qid in candidates(http, query, language)? {
        let volumes = parts(http, &qid, language)?;
        let shared = volumes.iter().filter(|v| owned.iter().any(|o| same_work(&v.title, &o.title))).count();
        if shared > 0 {
            return Ok(Some(Catalog {
                source: "wikidata",
                name: query.to_string(),
                url: format!("https://www.wikidata.org/wiki/{qid}"),
                volumes,
                min_readers: None,
            }));
        }
    }
    Ok(None)
}
