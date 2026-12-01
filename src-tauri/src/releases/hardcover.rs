//! Hardcover (https://hardcover.app): series and their books, with release dates,
//! through its GraphQL API and a personal key.

use super::http::{Body, Http};
use super::{Catalog, OwnedBook, RawVolume};
use crate::error::AppResult;
use crate::titles::{norm, same_work};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::time::Duration;

const URL: &str = "https://api.hardcover.app/v1/graphql";
const INTERVAL: Duration = Duration::from_millis(1100);

const SEARCH: &str = r#"query($q: String!) { search(query: $q, query_type: "Series", per_page: 8, page: 1) { results } }"#;

const SERIES: &str = r#"query($id: Int!) {
  series_by_pk(id: $id) {
    id name slug
    book_series(order_by: {position: asc}, where: {book: {compilation: {_eq: false}}}) {
      position
      book {
        title slug release_date release_year users_count
        contributions(limit: 6) { contribution author { name } }
        default_ebook_edition { isbn_13 publisher { name } }
        default_physical_edition { publisher { name } }
      }
    }
  }
}"#;

/// Titles that are not the work itself: split editions, adaptations, box sets.
fn is_side_edition(title: &str) -> bool {
    let t = title.to_lowercase();
    ["dramatized", "dramatised", "adaptation", "graphic novel", "box set", "boxed set", "omnibus", "collection", "bundle", "audio drama", "screenplay"]
        .iter()
        .any(|w| t.contains(w))
        || {
            // "(1 of 2)", "(2 of 3)"…
            let bytes = t.as_bytes();
            t.contains(" of ") && t.contains('(') && bytes.iter().filter(|b| b.is_ascii_digit()).count() >= 2 && t.contains(" of ") && t.ends_with(')')
        }
}

fn gql(http: &Http, token: &str, query: &str, variables: Value) -> AppResult<Value> {
    let auth = format!("Bearer {token}");
    let body = json!({ "query": query, "variables": variables });
    let answer = http.json(
        "hardcover",
        INTERVAL,
        "POST",
        URL,
        &[],
        &[("Authorization", &auth), ("Content-Type", "application/json")],
        Body::Json(&body),
        "hardcoverToken",
    )?;
    if let Some(error) = answer.get("errors").and_then(|e| e.get(0)) {
        let message = error.get("message").and_then(Value::as_str).unwrap_or("unknown error");
        return Err(crate::error::AppError::new("source", format!("hardcover: {message}")));
    }
    Ok(answer["data"].clone())
}

/// Asks Hardcover whose key this is: an error ("hardcoverToken") when the key is refused.
pub fn check(http: &Http, token: &str) -> AppResult<()> {
    gql(http, token, "query { me { id } }", json!({})).map(|_| ())
}

/// The name of the reader this key or connection belongs to. Hardcover answers `me` as a list.
pub fn username(http: &Http, token: &str) -> AppResult<Option<String>> {
    let data = gql(http, token, "query { me { username } }", json!({}))?;
    let me = if data["me"].is_array() { &data["me"][0] } else { &data["me"] };
    Ok(me["username"].as_str().map(str::to_string).filter(|name| !name.is_empty()))
}

fn last_name(author: &str) -> String {
    super::surname(author)
}

struct Candidate {
    id: i64,
    /// How many of the user's books the series lists (each book counted once).
    overlap: usize,
    exact_name: bool,
    author_match: bool,
    name_match: bool,
    readers: i64,
}

/// Finds the Hardcover series that is the user's series: the one sharing the most
/// titles with the books they own, then by author, name and popularity.
pub fn find(http: &Http, token: &str, query: &str, authors: &[String], owned: &[OwnedBook]) -> AppResult<Option<Catalog>> {
    let data = gql(http, token, SEARCH, json!({ "q": query }))?;
    let hits = data["search"]["results"]["hits"].as_array().cloned().unwrap_or_default();
    let wanted_name = norm(query);
    let last_names: Vec<String> = authors.iter().map(|a| last_name(a)).filter(|n| !n.is_empty()).collect();
    let mut candidates: Vec<Candidate> = hits
        .iter()
        .filter_map(|hit| {
            let doc = &hit["document"];
            let id = doc["id"].as_str().and_then(|s| s.parse().ok()).or_else(|| doc["id"].as_i64())?;
            let titles: Vec<&str> = doc["books"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
            let overlap = owned.iter().filter(|o| titles.iter().any(|t| same_work(t, &o.title))).count();
            let author = norm(doc["author_name"].as_str().unwrap_or(""));
            let author_match = last_names.iter().any(|n| author.split(' ').any(|w| w == n));
            let name = norm(doc["name"].as_str().unwrap_or(""));
            // "Star Wars: X-Wing" is the series the user calls "X-Wing".
            let exact_name = name == wanted_name || name.ends_with(&format!(" {wanted_name}"));
            let name_match = exact_name || name.starts_with(&format!("{wanted_name} "));
            let readers = doc["readers_count"].as_i64().unwrap_or(0);
            let books = doc["books_count"].as_i64().unwrap_or(0);
            if books == 0 {
                return None;
            }
            Some(Candidate { id, overlap, exact_name, author_match, name_match, readers })
        })
        .filter(|c| c.overlap > 0 || (c.name_match && c.author_match))
        .collect();
    candidates.sort_by_key(|c| std::cmp::Reverse((c.overlap, c.exact_name, c.author_match, c.name_match, c.readers)));
    let Some(best) = candidates.first() else {
        return Ok(None);
    };
    series(http, token, best.id).map(Some)
}

/// The writers among a book's contributors (not its translator, narrator or illustrator).
fn writers(contributions: &Value) -> Vec<String> {
    contributions
        .as_array()
        .map(|list| {
            list.iter()
                .filter(|c| c["contribution"].as_str().map(|role| role.eq_ignore_ascii_case("author")).unwrap_or(true))
                .filter_map(|c| c["author"]["name"].as_str())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn series(http: &Http, token: &str, id: i64) -> AppResult<Catalog> {
    let data = gql(http, token, SERIES, json!({ "id": id }))?;
    let s = &data["series_by_pk"];
    let slug = s["slug"].as_str().unwrap_or_default();
    // One edition per position: the most read one (translations and split editions have few readers).
    let mut best: BTreeMap<i64, RawVolume> = BTreeMap::new();
    for row in s["book_series"].as_array().cloned().unwrap_or_default() {
        let Some(position) = row["position"].as_f64().filter(|p| *p > 0.0) else {
            continue;
        };
        let book = &row["book"];
        let title = book["title"].as_str().unwrap_or("").trim().to_string();
        if title.is_empty() || is_side_edition(&title) {
            continue;
        }
        let readers = book["users_count"].as_i64().unwrap_or(0);
        let volume = RawVolume {
            position,
            title,
            date: super::clean_date(book["release_date"].as_str().map(str::to_string)),
            year: book["release_year"].as_i64().map(|y| y as i32),
            readers: Some(readers),
            url: book["slug"].as_str().map(|slug| format!("https://hardcover.app/books/{slug}")),
            // The ebook edition's publisher decides about DRM; the print one is a fallback.
            publisher: book["default_ebook_edition"]["publisher"]["name"]
                .as_str()
                .or_else(|| book["default_physical_edition"]["publisher"]["name"].as_str())
                .map(str::to_string),
            isbn: book["default_ebook_edition"]["isbn_13"].as_str().map(str::to_string),
            authors: writers(&book["contributions"]),
        };
        let key = (position * 1000.0).round() as i64;
        match best.get(&key) {
            Some(existing) if existing.readers.unwrap_or(0) >= readers => {}
            _ => {
                best.insert(key, volume);
            }
        }
    }
    Ok(Catalog {
        source: "hardcover",
        name: s["name"].as_str().unwrap_or_default().to_string(),
        url: format!("https://hardcover.app/series/{slug}"),
        volumes: best.into_values().collect(),
        // Hardcover lists little-known editions too: confidential released books are filtered out.
        min_readers: Some(20),
    })
}

#[cfg(test)]
mod tests {
    use super::is_side_edition;

    #[test]
    fn spots_side_editions() {
        assert!(is_side_edition("The Way of Kings (1 of 2)"));
        assert!(is_side_edition("Star Wars Omnibus: X-Wing Rogue Squadron"));
        assert!(is_side_edition("Mistborn: The Graphic Novel"));
        assert!(!is_side_edition("Words of Radiance"));
        assert!(!is_side_edition("The Hero of Ages"));
    }
}
