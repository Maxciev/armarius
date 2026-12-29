//! Hardcover (https://hardcover.app): series and their books, with release dates,
//! through its GraphQL API and a personal key.

use super::http::{Body, Http};
use super::{Bundle, Catalog, OwnedBook, RawVolume};
use crate::error::AppResult;
use crate::titles::{Omnibus, norm, omnibus, same_work, whole};
use serde_json::{Value, json};
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashSet};
use std::time::Duration;

const URL: &str = "https://api.hardcover.app/v1/graphql";
const INTERVAL: Duration = Duration::from_millis(1100);

const SEARCH: &str = r#"query($q: String!) { search(query: $q, query_type: "Series", per_page: 8, page: 1) { results } }"#;

/// Every row of a list: its volumes in each edition, and the books holding several of them,
/// whose `details` says which ("1-3").
const SERIES: &str = r#"query($id: Int!) {
  series_by_pk(id: $id) {
    id name slug
    book_series(order_by: {position: asc}) {
      position details
      book {
        title slug release_date release_year users_count compilation
        contributions(limit: 6) { contribution author { name } }
        default_ebook_edition { isbn_13 publisher { name } }
        default_physical_edition { publisher { name } }
      }
    }
  }
}"#;

/// The lists read whole before one is chosen: the search tells too little of each to choose.
const MAX_LISTS: usize = 3;

/// Titles that are not the work itself: split editions, adaptations, box sets.
pub(crate) fn is_side_edition(title: &str) -> bool {
    let t = title.to_lowercase();
    ["dramatized", "dramatised", "adaptation", "graphic novel", "box set", "boxed set", "omnibus", "collection", "bundle", "audio drama", "screenplay"].iter().any(|w| t.contains(w)) || {
        // "(1 of 2)", "(2 of 3)"…
        let bytes = t.as_bytes();
        t.contains(" of ") && t.contains('(') && bytes.iter().filter(|b| b.is_ascii_digit()).count() >= 2 && t.contains(" of ") && t.ends_with(')')
    }
}

pub(super) fn gql(http: &Http, token: &str, query: &str, variables: Value) -> AppResult<Value> {
    let auth = format!("Bearer {token}");
    let body = json!({ "query": query, "variables": variables });
    let answer = http.json("hardcover", INTERVAL, "POST", URL, &[], &[("Authorization", &auth), ("Content-Type", "application/json")], Body::Json(&body), "hardcoverToken")?;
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
    /// How many of the user's books the search names for the series (each book counted once).
    /// The search names five titles a list, whatever its length: a first sorting, no more.
    overlap: usize,
    exact_name: bool,
    author_match: bool,
    name_match: bool,
    readers: i64,
}

/// The lists the search proposes that may be the user's series, the likeliest first: the one
/// sharing the most titles with the books they own, then by author, name and popularity.
fn candidates(hits: &[Value], query: &str, authors: &[String], owned: &[OwnedBook]) -> Vec<Candidate> {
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
    candidates.sort_by_key(|c| Reverse((c.overlap, c.exact_name, c.author_match, c.name_match, c.readers)));
    candidates
}

/// Among lists read whole, the user's series. `standings`: for each, in the search's order, how
/// many of the books owned it names, and whether it bears the name asked.
///
/// The list naming the most books wins; one naming nearly as many (all but one in ten) and
/// bearing the name asked wins over it: the world around a series ("Sabbat Worlds" around
/// "Gaunt's Ghosts") names all its books and one more, filed there by the user.
fn best(standings: &[(usize, bool)]) -> Option<usize> {
    let most = standings.iter().map(|(recognized, _)| *recognized).max()?;
    let within_reach = most - most / 10;
    (0..standings.len()).filter(|&i| standings[i].0 >= within_reach).min_by_key(|&i| (Reverse(standings[i].1), Reverse(standings[i].0), i))
}

/// Finds the Hardcover series that is the user's series. The search proposes lists, and names
/// five titles of each: lists that share their first books (a saga, its first part, its edition
/// in another language cut otherwise) cannot be told apart from that. The likeliest are read
/// whole, and the one that names the most of the books owned is kept.
pub fn find(http: &Http, token: &str, query: &str, authors: &[String], owned: &[OwnedBook]) -> AppResult<Option<Catalog>> {
    let data = gql(http, token, SEARCH, json!({ "q": query }))?;
    let hits = data["search"]["results"]["hits"].as_array().cloned().unwrap_or_default();
    let candidates: Vec<Candidate> = candidates(&hits, query, authors, owned).into_iter().take(MAX_LISTS).collect();
    let mut lists: Vec<Listing> = Vec::new();
    let mut standings: Vec<(usize, bool)> = Vec::new();
    for (i, candidate) in candidates.iter().enumerate() {
        let data = gql(http, token, SERIES, json!({ "id": candidate.id }))?;
        let listing = read(&data["series_by_pk"]);
        let recognized = listing.recognized(owned);
        lists.push(listing);
        standings.push((recognized, candidate.exact_name));
        // every book owned is named: no list after this one can win over it, unless it bears
        // the name asked and this one does not
        if recognized == owned.len() && (candidate.exact_name || !candidates[i + 1..].iter().any(|c| c.exact_name)) {
            break;
        }
    }
    Ok(best(&standings).map(|i| lists.swap_remove(i).catalog))
}

/// The writers among a book's contributors (not its translator, narrator or illustrator).
pub(super) fn writers(contributions: &Value) -> Vec<String> {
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

/// The numbers a row's `details` names when it names several: "1-3" (1, 2 and 3), "3.5-5"
/// (3.5, 4 and 5), "1,2,3". Nothing for one number, or for words ("1.2 - Tides Elba").
fn several(details: &str) -> Option<Vec<f64>> {
    let text = details.trim().replace(['–', '—'], "-");
    let number = |text: &str| text.trim().parse::<f64>().ok().filter(|n| n.is_finite() && *n >= 0.0);
    if text.contains(',') {
        let numbers: Option<Vec<f64>> = text.split(',').map(number).collect();
        return numbers.filter(|numbers| numbers.len() >= 2);
    }
    let (from, to) = text.split_once('-')?;
    let (from, to) = (number(from)?, number(to)?);
    if to <= from || to - from > 30.0 {
        return None;
    }
    let mut numbers = vec![from];
    let mut between = from.floor() + 1.0;
    while between < to {
        numbers.push(between);
        between += 1.0;
    }
    numbers.push(to);
    Some(numbers)
}

/// A list as Hardcover gives it, and every title it names (each edition of a volume is a row).
struct Listing {
    catalog: Catalog,
    titles: Vec<String>,
}

impl Listing {
    /// How many of the books owned the list names, each counted once.
    fn recognized(&self, owned: &[OwnedBook]) -> usize {
        owned.iter().filter(|o| self.titles.iter().any(|title| same_work(title, &o.title))).count()
    }
}

/// Reads a list. A row is a volume, or a book holding several volumes, or neither:
/// - its `details` names several numbers, or its title or `details` says "omnibus": it holds
///   those volumes, or the series;
/// - `compilation` and anything else than its own number in `details`: an anthology holding a
///   story of the series ("Swords & Dark Magic", "1.2 - Tides Elba"), left out;
/// - else a volume. `compilation` alone does not make a book holding several: "An Autumn War",
///   third of four, bears it, with "3" as `details`.
fn read(s: &Value) -> Listing {
    let slug = s["slug"].as_str().unwrap_or_default();
    // One edition per position: the most read one (translations and split editions have few readers).
    let mut most_read: BTreeMap<i64, RawVolume> = BTreeMap::new();
    let mut bundles: Vec<Bundle> = Vec::new();
    let mut titles: Vec<String> = Vec::new();
    let mut volume_titles: HashSet<String> = HashSet::new();
    for row in s["book_series"].as_array().cloned().unwrap_or_default() {
        let book = &row["book"];
        let title = book["title"].as_str().unwrap_or("").trim().to_string();
        if title.is_empty() {
            continue;
        }
        let position = row["position"].as_f64();
        let details = row["details"].as_str().unwrap_or("").trim();
        let held = several(details).or_else(|| match omnibus(&title) {
            Some(Omnibus::Range(from, to)) => several(&format!("{from}-{to}")),
            Some(Omnibus::Whole) => Some(Vec::new()),
            None => details.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|word| word == "omnibus").then(Vec::new),
        });
        if let Some(positions) = held {
            titles.push(title.clone());
            bundles.push(Bundle { title, positions, authors: writers(&book["contributions"]), added_by: None });
            continue;
        }
        let own_number = position.is_some_and(|p| details.parse::<f64>().is_ok_and(|n| (n - p).abs() < 1e-6));
        if book["compilation"].as_bool().unwrap_or(false) && !own_number {
            continue;
        }
        let Some(position) = position.filter(|p| *p > 0.0) else {
            continue;
        };
        if is_side_edition(&title) {
            continue;
        }
        titles.push(title.clone());
        volume_titles.insert(whole(&title));
        let readers = book["users_count"].as_i64().unwrap_or(0);
        let volume = RawVolume {
            position,
            title,
            date: super::clean_date(book["release_date"].as_str().map(str::to_string)),
            year: book["release_year"].as_i64().map(|y| y as i32),
            readers: Some(readers),
            url: book["slug"].as_str().map(|slug| format!("https://hardcover.app/books/{slug}")),
            // The ebook edition's publisher decides about DRM; the print one is a fallback.
            publisher: book["default_ebook_edition"]["publisher"]["name"].as_str().or_else(|| book["default_physical_edition"]["publisher"]["name"].as_str()).map(str::to_string),
            isbn: book["default_ebook_edition"]["isbn_13"].as_str().map(str::to_string),
            authors: writers(&book["contributions"]),
            other_titles: Vec::new(),
            added_by: None,
        };
        let key = (position * 1000.0).round() as i64;
        match most_read.get(&key) {
            Some(existing) if existing.readers.unwrap_or(0) >= readers => {}
            _ => {
                most_read.insert(key, volume);
            }
        }
    }
    // a row of a volume's own title that names several numbers is that volume, wrongly noted
    // ("A Shadow in Summer", "1-2", beside the volume itself)
    bundles.retain(|bundle| !volume_titles.contains(&whole(&bundle.title)));
    let catalog = Catalog {
        source: "hardcover",
        name: s["name"].as_str().unwrap_or_default().to_string(),
        url: format!("https://hardcover.app/series/{slug}"),
        volumes: most_read.into_values().collect(),
        // Hardcover lists little-known editions too: confidential released books are filtered out.
        min_readers: Some(20),
        bundles,
    };
    Listing { catalog, titles }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owned(titles: &[&str]) -> Vec<OwnedBook> {
        titles.iter().enumerate().map(|(i, title)| OwnedBook { id: i as i64 + 1, title: title.to_string(), index: None, year: None, authors: vec!["Glen Cook".into()] }).collect()
    }

    /// A row of a list, as Hardcover answers it.
    fn row(position: Option<f64>, details: &str, compilation: bool, readers: i64, year: i32, title: &str) -> Value {
        json!({ "position": position, "details": details, "book": { "title": title, "compilation": compilation, "users_count": readers, "release_year": year } })
    }

    fn list(name: &str, rows: Vec<Value>) -> Value {
        json!({ "name": name, "slug": "a-list", "book_series": rows })
    }

    /// What the search answered on 2026-12-28 for "The Chronicles of the Black Company": five
    /// titles a list, whatever its length.
    fn black_company_hits() -> Vec<Value> {
        let hit = |id: &str, name: &str, books: i64, readers: i64, titles: &[&str]| json!({ "document": { "id": id, "name": name, "author_name": "Glen Cook", "books_count": books, "readers_count": readers, "books": titles } });
        vec![
            hit("316846", "Chronicles of the Black Company", 0, 0, &[]),
            hit("4910", "The Chronicles of the Black Company", 29, 2717, &["The Black Company", "Shadows Linger", "The White Rose", "Chronicles of the Black Company", "Shadow Games"]),
            hit(
                "12607",
                "The Books of the North",
                7,
                1400,
                &["The Black Company", "Shadows Linger", "The White Rose", "Chronicles of the Black Company", "Les annales de la Compagnie noire - L'Intégrale 1"],
            ),
            hit("12606", "Les Annales de la Compagnie Noire", 17, 1614, &["Shadows Linger", "The White Rose", "Chronicles of the Black Company", "Shadow Games", "Dreams of Steel"]),
        ]
    }

    const BLACK_COMPANY: [&str; 12] = [
        "The Black Company",
        "Shadows Linger",
        "The White Rose",
        "The Silver Spike",
        "Shadow Games",
        "Dreams of Steel",
        "Bleak Seasons",
        "She Is the Darkness",
        "Water Sleeps",
        "Soldiers Live",
        "Port of Shadows",
        "Lies Weeping",
    ];

    /// The French edition's list, cut otherwise: thirteen volumes, the last six under their
    /// French titles.
    fn french_list() -> Value {
        list(
            "Les Annales de la Compagnie Noire",
            vec![
                row(Some(1.0), "1", false, 2, 1984, "The Black Company: Seelenfänger"),
                row(Some(1.0), "1-3", true, 373, 1986, "Chronicles of the Black Company"),
                row(Some(2.0), "2", false, 465, 1984, "Shadows Linger"),
                row(Some(3.0), "3", false, 433, 1985, "The White Rose"),
                row(Some(4.0), "4", false, 311, 1989, "Shadow Games"),
                row(Some(5.0), "5", false, 275, 1990, "Dreams of Steel"),
                row(Some(6.0), "6", false, 210, 1989, "The Silver Spike"),
                row(Some(7.0), "7", false, 258, 1996, "Bleak Seasons"),
                row(Some(8.0), "8", false, 3, 2004, "Elle est les ténèbres, Première partie"),
                row(Some(9.0), "9", false, 3, 2004, "Elle est les ténèbres, deuxième partie"),
                row(Some(10.0), "10", false, 3, 2005, "L'eau dort, Tome 1"),
                row(Some(11.0), "11", false, 3, 2005, "L'eau dort, Tome 2"),
                row(Some(12.0), "12", false, 3, 2000, "Soldats de pierre, Tome 1"),
                row(Some(13.0), "13", false, 2, 2006, "Soldats de pierre, Tome 2"),
            ],
        )
    }

    fn english_list() -> Value {
        list(
            "The Chronicles of the Black Company",
            vec![
                row(Some(0.5), "0.5 - Smelling Danger", true, 4, 2011, "Subterranean"),
                row(Some(1.0), "1", false, 1647, 1984, "The Black Company"),
                row(Some(1.0), "1-3", true, 373, 1986, "Chronicles of the Black Company"),
                row(Some(1.0), "1,2,3,3.5,4,5,6,7,8,9", true, 7, 2018, "Annals of the Black Company"),
                row(Some(1.5), "1.5", false, 5, 2018, "Port of Shadows: A Chronicle of the Black Company"),
                row(Some(2.0), "2", false, 465, 1984, "Shadows Linger"),
                row(Some(3.0), "3", false, 433, 1985, "The White Rose"),
                row(Some(3.5), "3.5", false, 210, 1989, "The Silver Spike"),
                row(Some(3.5), "3.5-5", true, 109, 2002, "The Books of the South: Tales of the Black Company"),
                row(Some(4.0), "4", false, 311, 1989, "Shadow Games"),
                row(Some(5.0), "5", false, 275, 1990, "Dreams of Steel"),
                row(Some(6.0), "6", false, 258, 1996, "Bleak Seasons"),
                row(Some(7.0), "7", false, 244, 1997, "She Is the Darkness"),
                row(Some(8.0), "8", false, 237, 1999, "Water Sleeps"),
                row(Some(9.0), "9", false, 232, 2000, "Soldiers Live"),
                row(Some(11.0), "11", false, 103, 2025, "Lies Weeping: A Chronicle of the Black Company: The First Book of a Pitiless Rain"),
                row(Some(12.0), "12", false, 37, 2026, "They Cry"),
            ],
        )
    }

    #[test]
    fn the_list_is_chosen_on_its_whole_content_not_on_the_five_titles_of_the_search() {
        let books = owned(&BLACK_COMPANY);
        // the search alone puts the French list first: its five titles name five of the books
        // owned ("Chronicles of the Black Company" counts as "The Black Company"), those of the
        // list of the name asked name four
        let proposed = candidates(&black_company_hits(), "The Chronicles of the Black Company", &["Glen Cook".to_string()], &books);
        assert_eq!(proposed.iter().map(|c| (c.id, c.overlap, c.exact_name)).collect::<Vec<_>>(), vec![(12606, 5, false), (4910, 4, true), (12607, 3, false)]);
        // read whole, the list of the name asked names the twelve, the French one seven
        let (french, english) = (read(&french_list()), read(&english_list()));
        assert_eq!((french.recognized(&books), english.recognized(&books)), (7, 12));
        assert_eq!(best(&[(french.recognized(&books), false), (english.recognized(&books), true)]), Some(1));
        // and the volume not owned is in it
        assert!(english.catalog.volumes.iter().any(|v| v.title == "They Cry" && v.position == 12.0));
    }

    #[test]
    fn chooses_between_lists_read_whole() {
        // the most books named
        assert_eq!(best(&[(7, false), (12, true), (3, false)]), Some(1));
        assert_eq!(best(&[(3, true), (12, false)]), Some(1));
        // nearly as many under the name asked: the series, not the world around it
        assert_eq!(best(&[(11, false), (10, true)]), Some(1));
        assert_eq!(best(&[(12, false), (10, true)]), Some(0));
        // fewer than ten: one book more decides
        assert_eq!(best(&[(5, false), (4, true)]), Some(0));
        // as many: the name asked, then the search's order
        assert_eq!(best(&[(3, false), (3, true)]), Some(1));
        assert_eq!(best(&[(0, false), (0, false)]), Some(0));
        assert_eq!(best(&[]), None);
    }

    #[test]
    fn reads_the_numbers_a_row_names() {
        assert_eq!(several("1-3"), Some(vec![1.0, 2.0, 3.0]));
        assert_eq!(several("3.5-5"), Some(vec![3.5, 4.0, 5.0]));
        assert_eq!(several("1,2,3,3.5"), Some(vec![1.0, 2.0, 3.0, 3.5]));
        assert_eq!(several("6–7"), Some(vec![6.0, 7.0]));
        for one in ["3", "", "Omnibus", "Novella", "0.5 - Smelling Danger", "1.2 - Tides Elba", "3-1", "1-900"] {
            assert_eq!(several(one), None, "{one}");
        }
    }

    #[test]
    fn reads_the_books_holding_several_volumes() {
        // The Long Price Quartet, as Hardcover listed it on 2026-12-28
        let quartet = read(&list(
            "Long Price Quartet",
            vec![
                row(Some(1.0), "1-2", true, 15, 2007, "Shadow and Betrayal"),
                row(Some(1.0), "1-4", true, 46, 2018, "The Long Price Quartet: The Complete Quartet"),
                row(Some(1.0), "1", false, 617, 2006, "A Shadow in Summer"),
                row(Some(2.0), "2", false, 148, 2007, "A Betrayal in Winter"),
                // a volume wrongly said to be a compilation: its own number says it is one book
                row(Some(3.0), "3", true, 159, 2008, "An Autumn War"),
                row(Some(3.0), "3-4", true, 8, 2008, "The Price of War"),
                row(Some(4.0), "4", false, 127, 2009, "The Price of Spring"),
                // the first volume once more, wrongly said to hold two
                row(None, "1-2", false, 399, 2006, "A Shadow in Summer"),
            ],
        ));
        assert_eq!(
            quartet.catalog.volumes.iter().map(|v| (v.position, v.title.as_str())).collect::<Vec<_>>(),
            vec![(1.0, "A Shadow in Summer"), (2.0, "A Betrayal in Winter"), (3.0, "An Autumn War"), (4.0, "The Price of Spring")]
        );
        assert_eq!(
            quartet.catalog.bundles.iter().map(|b| (b.title.as_str(), b.positions.clone())).collect::<Vec<_>>(),
            vec![("Shadow and Betrayal", vec![1.0, 2.0]), ("The Long Price Quartet: The Complete Quartet", vec![1.0, 2.0, 3.0, 4.0]), ("The Price of War", vec![3.0, 4.0])]
        );
        // an omnibus the source gives no numbers for, at "0" with the novellas
        let knights = read(&list(
            "Knights of Bretonnia",
            vec![
                row(Some(0.0), "Omnibus", false, 3, 2011, "Knights Of Bretonnia: The Omnibus"),
                row(Some(0.0), "Novella", false, 1, 2010, "Questing Knight"),
                row(Some(1.0), "1", false, 5, 2008, "Knight Errant"),
                row(Some(2.0), "2", false, 3, 2009, "Knight of the Realm"),
            ],
        ));
        assert_eq!(knights.catalog.volumes.iter().map(|v| v.position).collect::<Vec<_>>(), vec![1.0, 2.0]);
        assert_eq!(knights.catalog.bundles, vec![Bundle { title: "Knights Of Bretonnia: The Omnibus".into(), positions: vec![], authors: vec![], added_by: None }]);
        // an anthology holding a story of the series is neither
        let english = read(&english_list());
        assert!(!english.titles.iter().any(|t| t == "Subterranean"));
        assert_eq!(english.catalog.bundles.iter().find(|b| b.title.starts_with("The Books of the South")).map(|b| b.positions.clone()), Some(vec![3.5, 4.0, 5.0]));
    }

    #[test]
    fn spots_side_editions() {
        assert!(is_side_edition("The Way of Kings (1 of 2)"));
        assert!(is_side_edition("Star Wars Omnibus: X-Wing Rogue Squadron"));
        assert!(is_side_edition("Mistborn: The Graphic Novel"));
        assert!(!is_side_edition("Words of Radiance"));
        assert!(!is_side_edition("The Hero of Ages"));
    }
}
