//! Release watch: for every series in the library, the volumes that exist, which
//! ones the user owns, which ones are missing and which ones are coming.
//!
//! Large sagas tracked by cycle (a calibre custom series column such as #cycle) are
//! checked cycle by cycle when the saga as a whole would drown the real gaps.

pub mod hardcover;
pub mod hardcover_shelf;
pub mod http;
pub mod isfdb;
mod second;
pub mod wikidata;

use crate::calibre::Book;
use crate::error::{AppError, AppResult};
use crate::settings::{self, Settings};
use crate::titles::{BookTitle, Omnibus, norm, omnibus, same_work, title_keys, whole};
use isfdb::Isfdb;
pub use second::{Disagreement, Dispute, Second};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const DAY: u64 = 24 * 3600;
/// A saga is checked cycle by cycle when its catalog lists this many unowned volumes or more.
const FLOOD_MISSING: usize = 25;
/// The date of a volume a source announces without a day (ISFDB's "forthcoming"): it is
/// coming, and it has no date to show.
pub(crate) const FORTHCOMING: &str = "forthcoming";

// ---------------------------------------------------------------- Types

/// Of a book of the library, what the watch compares and nothing else: read from the index alone
/// (`folder::index::watched`), not the whole book, so that a large library is not held in memory
/// for the watch.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WatchedBook {
    pub id: i64,
    pub title: String,
    pub authors: Vec<String>,
    pub series: Option<String>,
    pub series_index: Option<f64>,
    /// The first of its custom series (calibre's #cycle): the cycle, or the saga, it is part of.
    pub cycle: Option<String>,
    /// Its place in that cycle.
    pub cycle_index: Option<f64>,
    /// The first of its languages (calibre's code).
    pub language: Option<String>,
    /// The year it was published.
    pub year: Option<i32>,
}

impl From<&Book> for WatchedBook {
    fn from(book: &Book) -> WatchedBook {
        WatchedBook {
            id: book.id,
            title: book.title.clone(),
            authors: book.authors.clone(),
            series: book.series.clone(),
            series_index: book.series_index,
            cycle: book.custom_series.first().map(|c| c.value.clone()),
            cycle_index: book.custom_series.first().and_then(|c| c.index),
            language: book.languages.first().cloned(),
            year: year_of(book.pubdate.as_deref()),
        }
    }
}

/// A book the user owns, as seen by the watch.
#[derive(Clone, Debug)]
pub struct OwnedBook {
    pub id: i64,
    pub title: String,
    /// Position in this series (or cycle).
    pub index: Option<f64>,
    pub year: Option<i32>,
    pub authors: Vec<String>,
}

/// A volume as a source lists it.
#[derive(Clone, Debug)]
pub struct RawVolume {
    pub position: f64,
    pub title: String,
    pub date: Option<String>,
    pub year: Option<i32>,
    pub readers: Option<i64>,
    pub url: Option<String>,
    pub publisher: Option<String>,
    /// ISBN-13 of the ebook edition, when the source knows it.
    pub isbn: Option<String>,
    /// Who wrote it, when the source says.
    pub authors: Vec<String>,
    /// The other titles a second source knows it under (`second`).
    pub other_titles: Vec<String>,
    /// The second source that lists it, when the first does not (`second`).
    pub added_by: Option<String>,
}

/// A book holding several volumes of a series, as a source lists it ("Chronicles of the Black
/// Company", volumes 1 to 3): who owns it owns them.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Bundle {
    pub title: String,
    /// The numbers of the volumes it holds. None when the source only says that it holds
    /// several ("Omnibus"): it is taken to hold the series as it was when the book came out.
    pub positions: Vec<f64>,
    #[serde(default)]
    pub authors: Vec<String>,
    /// The second source that says so, when the first does not (`second`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub added_by: Option<String>,
}

pub struct Catalog {
    pub source: &'static str,
    pub name: String,
    pub url: String,
    pub volumes: Vec<RawVolume>,
    /// Released volumes with fewer readers than this are left out (little-known editions).
    pub min_readers: Option<i64>,
    /// The books holding several volumes that the source lists with the series.
    pub bundles: Vec<Bundle>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum VolumeStatus {
    Owned,
    Missing,
    Upcoming,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Volume {
    pub position: f64,
    pub title: String,
    pub date: Option<String>,
    pub year: Option<i32>,
    pub url: Option<String>,
    pub status: VolumeStatus,
    pub owned_book_id: Option<i64>,
    /// When the watch first saw this volume (seconds since 1970).
    pub first_seen: u64,
    /// A side volume between two numbers (novella, short story, companion: 2.5, 14.5…).
    #[serde(default)]
    pub extra: bool,
    #[serde(default)]
    pub publisher: Option<String>,
    #[serde(default)]
    pub isbn: Option<String>,
    #[serde(default)]
    pub authors: Vec<String>,
    /// The second source that lists it, when the first does not (`second`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub added_by: Option<String>,
    /// The title the book owned bears, when only a second source knows this volume under it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other_title: Option<String>,
}

impl Volume {
    /// This volume as its source listed it, to be matched again against the library.
    fn listed(&self) -> RawVolume {
        RawVolume {
            position: self.position,
            title: self.title.clone(),
            // one announced without a day keeps no date: it is still coming
            date: self.date.clone().or_else(|| (self.status == VolumeStatus::Upcoming && self.year.is_none()).then(|| FORTHCOMING.to_string())),
            year: self.year,
            readers: None,
            url: self.url.clone(),
            publisher: self.publisher.clone(),
            isbn: self.isbn.clone(),
            authors: self.authors.clone(),
            other_titles: self.other_title.iter().cloned().collect(),
            added_by: self.added_by.clone(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum UnitStatus {
    Ok,
    NotFound,
    Error,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct UnitResult {
    pub key: String,
    pub series: String,
    pub cycle: Option<String>,
    pub status: UnitStatus,
    pub source: Option<String>,
    pub source_name: Option<String>,
    pub source_url: Option<String>,
    pub error: Option<String>,
    pub checked_at: u64,
    pub first_checked_at: u64,
    /// The saga as a whole lists too many volumes: it is followed cycle by cycle.
    pub by_cycle: bool,
    pub volumes: Vec<Volume>,
    /// The books holding several volumes the source lists: kept so that the results matched
    /// again against the library (`refresh`) still know what such a book holds.
    #[serde(default)]
    pub bundles: Vec<Bundle>,
    /// The second source asked, and what it says otherwise than the first (`second`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub second: Option<Box<Second>>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct RunSummary {
    pub started_at: u64,
    pub finished_at: u64,
    pub checked: usize,
    pub not_found: usize,
    pub errors: usize,
    pub cancelled: bool,
    /// Volumes not owned that this check saw for the first time, in series checked before: what
    /// the window tells of (a check that found nothing new says nothing).
    #[serde(default)]
    pub found: usize,
    /// Hardcover refused the key (what it answered): the check went on without Hardcover.
    #[serde(default)]
    pub key_refused: Option<String>,
}

/// Asks Hardcover whether it accepts this key.
pub fn check_key(token: &str) -> AppResult<()> {
    hardcover::check(&http::Http::new(), token)
}

/// The Hardcover name of the reader who signed in, when Hardcover gives it.
pub fn hardcover_username(token: &str) -> AppResult<Option<String>> {
    hardcover::username(&http::Http::new(), token)
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Store {
    pub units: BTreeMap<String, UnitResult>,
    pub last_run: Option<RunSummary>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Event {
    Progress { done: usize, total: usize, current: String },
    Unit { unit: UnitResult },
    Done { summary: RunSummary },
}

/// One series, or one cycle of a saga, to check.
#[derive(Clone, Debug)]
pub struct WatchUnit {
    pub key: String,
    pub series: String,
    pub cycle: Option<String>,
    pub authors: Vec<String>,
    pub language: String,
    pub owned: Vec<OwnedBook>,
    /// The same authors' other books: a volume may sit outside the series in calibre.
    pub elsewhere: Vec<OwnedBook>,
    /// The saga around the series, when its books name one ("Forgotten Realms" around
    /// The Wilds): sources often call the series by it ("Forgotten Realms: The Wilds").
    pub saga: Option<String>,
}

// ---------------------------------------------------------------- Dates

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// "YYYY-MM-DD" for a time in seconds since 1970 (UTC).
pub fn ymd(seconds: u64) -> String {
    // Civil-from-days algorithm (Howard Hinnant).
    let days = (seconds / DAY) as i64 + 719_468;
    let era = days.div_euclid(146_097);
    let doe = days - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}")
}

/// Not out yet. `undated_is_upcoming`: the source gives every released book a date
/// (Hardcover), so a book without any is one not announced yet ("The Winds of Winter").
fn is_upcoming(volume: &RawVolume, today: &str, undated_is_upcoming: bool) -> bool {
    if volume.title.to_lowercase().starts_with("untitled") || volume.date.as_deref() == Some(FORTHCOMING) {
        return true;
    }
    match (&volume.date, volume.year) {
        (Some(date), _) if date.len() >= 10 => date.as_str() > today,
        (_, Some(year)) => year > today[..4].parse::<i32>().unwrap_or(0),
        _ => undated_is_upcoming,
    }
}

// ---------------------------------------------------------------- Authors

/// The name an author is compared by: the last name, lower case, without accents
/// ("Ursula K. le Guin" and "Le Guin, Ursula" → "guin").
pub(crate) fn surname(author: &str) -> String {
    let name = match author.split_once(',') {
        Some((last, first)) if !first.trim().is_empty() && !["jr", "sr", "jr.", "sr."].contains(&first.trim().to_lowercase().as_str()) => last,
        _ => author,
    };
    norm(name).rsplit(' ').next().unwrap_or_default().to_string()
}

/// Two last names of one person, allowing a small spelling slip ("Gemmel" / "Gemmell").
fn same_surname(a: &str, b: &str) -> bool {
    if a.is_empty() || b.is_empty() {
        return false;
    }
    a == b || (a.chars().count() >= 5 && b.chars().count() >= 5 && a.chars().take(4).eq(b.chars().take(4)) && strsim::normalized_levenshtein(a, b) >= 0.83)
}

fn shares_author(a: &[String], b: &[String]) -> bool {
    a.iter().any(|x| {
        let x = surname(x);
        b.iter().any(|y| same_surname(&x, &surname(y)))
    })
}

/// Every book of the library, found by title: a volume may sit in another series of the
/// library ("Crown of Fire" in Shandril's Saga, listed in The Harpers too) or in none.
#[derive(Default)]
pub struct Shelf {
    books: Vec<OwnedBook>,
    /// Each book's series, normalized, with spaces around: " warhammer space wolf ".
    series: Vec<String>,
    by_key: HashMap<String, Vec<usize>>,
}

impl Shelf {
    pub fn new(books: &[WatchedBook]) -> Shelf {
        let mut shelf = Shelf::default();
        for book in books {
            let index = shelf.books.len();
            for key in title_keys(&book.title) {
                shelf.by_key.entry(key).or_default().push(index);
            }
            shelf.books.push(as_owned(book, None));
            shelf.series.push(book.series.as_deref().map(|s| format!(" {} ", norm(s))).unwrap_or_default());
        }
        shelf
    }

    /// The book of the library with this volume's title and, to be sure it is this work, one
    /// of the authors the source names, or a series named like the source's list (an import
    /// files "Sons of Fenris" under "Warhammer.Space Wolf.Warhammer.1._.ICBF" and under
    /// another name than the source's author). A title alone is too common.
    fn find(&self, volume: &RawVolume, list: &str) -> Option<&OwnedBook> {
        self.titled(&volume.title, &volume.authors, list).into_iter().next()
    }

    /// The books of the library with this title and one of these authors, or in a series named
    /// like the list.
    fn titled(&self, title: &str, authors: &[String], list: &str) -> Vec<&OwnedBook> {
        let list_names: Vec<String> = crate::titles::forms(list).into_iter().filter(|n| n.chars().count() >= 6).map(|n| format!(" {n} ")).collect();
        title_keys(title)
            .iter()
            .filter_map(|key| self.by_key.get(key))
            .flatten()
            .filter(|&&i| (!authors.is_empty() && shares_author(authors, &self.books[i].authors)) || list_names.iter().any(|name| self.series[i].contains(name.as_str())))
            .map(|&i| &self.books[i])
            .collect()
    }
}

// ---------------------------------------------------------------- Units

/// The year of a publication day (`YYYY-MM-DD`).
pub fn year_of(pubdate: Option<&str>) -> Option<i32> {
    pubdate.and_then(|d| d.get(..4)).and_then(|y| y.parse().ok())
}

fn main_authors(books: &[&WatchedBook]) -> Vec<String> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for book in books {
        for author in &book.authors {
            *counts.entry(author.as_str()).or_default() += 1;
        }
    }
    let mut authors: Vec<(&str, usize)> = counts.into_iter().collect();
    authors.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    authors.into_iter().take(3).map(|(a, _)| a.to_string()).collect()
}

fn main_language(books: &[&WatchedBook]) -> String {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for book in books {
        if let Some(code) = &book.language {
            *counts.entry(code.clone()).or_default() += 1;
        }
    }
    let code = counts.into_iter().max_by_key(|(_, n)| *n).map(|(c, _)| c).unwrap_or_default();
    // calibre stores ISO 639-2 codes; the sources want two letters.
    match code.as_str() {
        "fra" | "fre" => "fr",
        "deu" | "ger" => "de",
        "spa" => "es",
        "ita" => "it",
        "por" => "pt",
        "rus" => "ru",
        "jpn" => "ja",
        "zho" | "chi" => "zh",
        _ => "en",
    }
    .to_string()
}

pub fn series_key(series: &str) -> String {
    format!("s:{series}")
}

pub fn cycle_key(series: &str, cycle: &str) -> String {
    format!("c:{series}\u{1f}{cycle}")
}

fn as_owned(book: &WatchedBook, index: Option<f64>) -> OwnedBook {
    OwnedBook { id: book.id, title: book.title.clone(), index, year: book.year, authors: book.authors.clone() }
}

/// One unit per series, plus one per cycle (used only when the saga is too large).
///
/// A cycle is a part of its series ("Darth Bane" in Star Wars Legends) only when all its
/// books are in that series. A cycle spread over several series is the saga around them
/// ("Forgotten Realms" around The Druidhome Trilogy, The Harpers…): it is no cycle to check.
pub fn units(books: &[WatchedBook]) -> (Vec<WatchUnit>, HashMap<String, Vec<WatchUnit>>) {
    let mut by_series: BTreeMap<&str, Vec<&WatchedBook>> = BTreeMap::new();
    let mut by_surname: HashMap<String, Vec<&WatchedBook>> = HashMap::new();
    let mut cycle_series: HashMap<&str, HashSet<Option<&str>>> = HashMap::new();
    for book in books {
        if let Some(series) = &book.series {
            by_series.entry(series.as_str()).or_default().push(book);
        }
        for author in &book.authors {
            by_surname.entry(surname(author)).or_default().push(book);
        }
        if let Some(cycle) = &book.cycle {
            cycle_series.entry(cycle.as_str()).or_default().insert(book.series.as_deref());
        }
    }
    // The last names written a little differently ("Gemmel" for "Gemmell"), by their first letters.
    let mut by_prefix: HashMap<String, Vec<&str>> = HashMap::new();
    for name in by_surname.keys() {
        by_prefix.entry(name.chars().take(4).collect()).or_default().push(name.as_str());
    }
    // The other books of the authors of the given books (all of them, not only the main
    // ones), outside those books.
    let elsewhere = |inside: &[&WatchedBook]| -> Vec<OwnedBook> {
        let ids: HashSet<i64> = inside.iter().map(|b| b.id).collect();
        let names: HashSet<String> = inside.iter().flat_map(|b| b.authors.iter().map(|a| surname(a))).collect();
        let mut seen = HashSet::new();
        names
            .iter()
            .flat_map(|name| {
                let prefix: String = name.chars().take(4).collect();
                by_prefix.get(&prefix).into_iter().flatten().filter(|other| same_surname(name, other)).collect::<Vec<_>>()
            })
            .flat_map(|name| by_surname.get(*name).into_iter().flatten())
            .filter(|b| !ids.contains(&b.id) && seen.insert(b.id))
            .map(|b| as_owned(b, None))
            .collect()
    };
    let mut series_units = Vec::new();
    let mut cycles: HashMap<String, Vec<WatchUnit>> = HashMap::new();
    for (series, list) in by_series {
        let owned = list.iter().map(|b| as_owned(b, b.series_index)).collect();
        let mut sagas: HashMap<&str, usize> = HashMap::new();
        for book in &list {
            if let Some(cycle) = &book.cycle
                && cycle_series.get(cycle.as_str()).map(|s| s.len() > 1).unwrap_or(false)
            {
                *sagas.entry(cycle.as_str()).or_default() += 1;
            }
        }
        let saga = sagas.into_iter().filter(|(_, n)| n * 2 >= list.len()).max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(a.0))).map(|(name, _)| name.to_string());
        series_units.push(WatchUnit {
            key: series_key(series),
            series: series.to_string(),
            cycle: None,
            saga,
            elsewhere: elsewhere(&list),
            authors: main_authors(&list),
            language: main_language(&list),
            owned,
        });
        let mut by_cycle: BTreeMap<&str, Vec<&WatchedBook>> = BTreeMap::new();
        for book in &list {
            if let Some(cycle) = &book.cycle
                && cycle_series.get(cycle.as_str()).map(|s| s.len() == 1).unwrap_or(false)
            {
                by_cycle.entry(cycle.as_str()).or_default().push(book);
            }
        }
        let cycle_units = by_cycle
            .into_iter()
            .map(|(cycle, cbooks)| {
                // The rest of the saga first: "Tales from the Empire", in Star Wars Legends
                // without a cycle, is a volume of the "Star Wars Tales" cycle.
                let in_cycle: HashSet<i64> = cbooks.iter().map(|b| b.id).collect();
                let mut around: Vec<OwnedBook> = list.iter().filter(|b| !in_cycle.contains(&b.id)).map(|b| as_owned(b, None)).collect();
                let around_ids: HashSet<i64> = around.iter().map(|b| b.id).collect();
                around.extend(elsewhere(&cbooks).into_iter().filter(|b| !around_ids.contains(&b.id)));
                WatchUnit {
                    key: cycle_key(series, cycle),
                    series: series.to_string(),
                    cycle: Some(cycle.to_string()),
                    saga: None,
                    elsewhere: around,
                    authors: main_authors(&cbooks),
                    language: main_language(&cbooks),
                    owned: cbooks.iter().map(|b| as_owned(b, b.cycle_index)).collect(),
                }
            })
            .collect::<Vec<_>>();
        if !cycle_units.is_empty() {
            cycles.insert(series_key(series), cycle_units);
        }
    }
    (series_units, cycles)
}

// ---------------------------------------------------------------- Classification

/// The owned book matching a volume: same title, or same position and same year
/// (a translated title). Books outside the series are matched by title only.
/// `by_title_only` holds the books never matched by position: their title already names
/// another volume of the list, they hold several volumes, or the user numbers the series
/// otherwise ("Gypsy Morph", the user's 6, is not the source's 6 "Imaginary Friends").
/// `numbering_agrees`: the user numbers the series as the source does (every book found by
/// title sits at the source's number): a book at the volume's number is that volume even in a
/// later edition under another title ("Suldrun's Garden", 2016, for "Lyonesse", 1983).
#[allow(clippy::too_many_arguments)]
fn owned_match<'a>(
    volume: &RawVolume,
    list: &str,
    owned: &'a [OwnedBook],
    elsewhere: &'a [OwnedBook],
    shelf: &'a Shelf,
    by_title_only: &HashSet<i64>,
    numbering_agrees: bool,
) -> Option<&'a OwnedBook> {
    owned
        .iter()
        .find(|o| same_work(&volume.title, &o.title))
        .or_else(|| {
            owned.iter().find(|o| {
                !by_title_only.contains(&o.id)
                    && o.index.map(|i| (i - volume.position).abs() < 1e-6).unwrap_or(false)
                    && match (o.year, volume.year) {
                        (Some(a), Some(b)) => (a - b).abs() <= 1 || (numbering_agrees && a > b),
                        _ => numbering_agrees,
                    }
            })
        })
        .or_else(|| elsewhere.iter().find(|o| same_work(&volume.title, &o.title)))
        .or_else(|| shelf.find(volume, list))
}

/// One title is the other followed by a dash and more: an edition that adds its title in another
/// language ("Sunrise on the Reaping - Fajar di Hari Pemungutan").
fn longer_by_a_dash(a: &str, b: &str) -> bool {
    let (a, b) = (a.trim().to_lowercase(), b.trim().to_lowercase());
    let follows = |long: &str, short: &str| !short.is_empty() && long.strip_prefix(short).is_some_and(|rest| rest.starts_with(" - "));
    follows(&a, &b) || follows(&b, &a)
}

/// The volumes listed twice under two numbers ("George R. R. Martin Presents Wild Cards: House
/// Rules" at 33, "House Rules: A Novel in Stories" at 34; a translation of "Sunrise on the
/// Reaping" at 0.5, the book at 5): same work, same year. The most read one is kept, then the
/// first.
fn listed_twice(volumes: &[RawVolume]) -> HashSet<usize> {
    let mut drop = HashSet::new();
    for i in 0..volumes.len() {
        for j in i + 1..volumes.len() {
            let (a, b) = (&volumes[i], &volumes[j]);
            if drop.contains(&i) || drop.contains(&j) || a.year.is_none() || a.year != b.year || (a.position - b.position).abs() < 1e-6 {
                continue;
            }
            if same_work(&a.title, &b.title) || longer_by_a_dash(&a.title, &b.title) {
                // a volume a second source added never takes the place of one of the list
                let rank = |v: &RawVolume| (v.added_by.is_none(), v.readers.unwrap_or(0));
                drop.insert(if rank(b) > rank(a) { i } else { j });
            }
        }
    }
    drop
}

/// The volumes a book holding several of them holds.
enum Held {
    /// Every whole number from the first to the last: what a title says ("Books 1-3"), or a
    /// whole series. Side volumes (a novella at 2.5) are not counted in.
    Range(f64, f64),
    /// These numbers, as a source lists them (3.5, 4 and 5).
    Numbers(Vec<f64>),
}

/// The books of the library that hold several volumes of this list, with what each holds.
/// - A book of the series whose title says so: "Books 1-3", "[1, 2]", "Omnibus".
/// - A book the source lists as holding several volumes, found by its whole title in the
///   series, among its authors' other books, or anywhere in the library with one of the
///   authors the source names: an omnibus is often filed under its publisher's own series
///   ("Warhammer Chronicles"), and its title may say nothing ("Shadow and Betrayal").
/// - Among the authors' other books, one whose title says "omnibus" after the list's name
///   ("Knights of Bretonnia: The Omnibus").
///
/// A book whose title is that of a volume of the list is that volume, never more. A whole-series
/// book holds every number up to the last volume out by its own date (a volume's listed year may
/// be a later reprint's).
fn holdings<'a>(catalog: &Catalog, owned: &'a [OwnedBook], elsewhere: &'a [OwnedBook], shelf: &'a Shelf) -> Vec<(&'a OwnedBook, Held)> {
    let whole_series = |book: &OwnedBook| {
        let last = catalog
            .volumes
            .iter()
            .filter(|v| match (book.year, v.year) {
                (Some(book_year), Some(year)) => year <= book_year,
                _ => true,
            })
            .map(|v| v.position)
            .fold(f64::NAN, f64::max);
        (!last.is_nan()).then_some(Held::Range(0.0, last))
    };
    let said = |book: &OwnedBook, whole_too: bool| match omnibus(&book.title)? {
        Omnibus::Range(from, to) => Some(Held::Range(from, to)),
        Omnibus::Whole if whole_too => whole_series(book),
        Omnibus::Whole => None,
    };
    // each title of the list made ready once: a prolific author's other books are many
    let bundle_titles: Vec<BookTitle> = catalog.bundles.iter().map(|bundle| BookTitle::of(&bundle.title)).collect();
    let volume_titles: Vec<BookTitle> = if bundle_titles.is_empty() { Vec::new() } else { catalog.volumes.iter().map(|v| BookTitle::of(&v.title)).collect() };
    // by its whole title: "Chronicles of the Black Company" is not the volume "The Black Company"
    let is_volume = |title: &BookTitle| volume_titles.iter().any(|volume| volume.same(title));
    let listed = |book: &OwnedBook| {
        if bundle_titles.is_empty() {
            return None;
        }
        let title = BookTitle::of(&book.title);
        let bundle = &catalog.bundles[bundle_titles.iter().position(|bundle| bundle.same(&title))?];
        if is_volume(&title) {
            return None;
        }
        if bundle.positions.is_empty() { whole_series(book) } else { Some(Held::Numbers(bundle.positions.clone())) }
    };
    let list_name = whole(&catalog.name);
    let names_the_list =
        |book: &OwnedBook| !list_name.is_empty() && crate::titles::forms(&book.title).contains(&list_name) && !catalog.volumes.iter().any(|v| crate::titles::same_book(&v.title, &book.title));
    let mut found: Vec<(&OwnedBook, Held)> = Vec::new();
    for book in owned {
        // what the title numbers first, then what the source lists, then a title's "omnibus"
        if let Some(held) = said(book, false).or_else(|| listed(book)).or_else(|| said(book, true)) {
            found.push((book, held));
        }
    }
    let mut seen: HashSet<i64> = found.iter().map(|(book, _)| book.id).collect();
    for book in elsewhere {
        if seen.contains(&book.id) {
            continue;
        }
        // (the title is asked first: few books say "omnibus", and it costs less than their forms)
        if let Some(held) = listed(book).or_else(|| said(book, true).filter(|_| names_the_list(book))) {
            seen.insert(book.id);
            found.push((book, held));
        }
    }
    for bundle in &catalog.bundles {
        for book in shelf.titled(&bundle.title, &bundle.authors, &catalog.name) {
            if seen.contains(&book.id) {
                continue;
            }
            if let Some(held) = listed(book) {
                seen.insert(book.id);
                found.push((book, held));
            }
        }
    }
    found
}

/// The owned book holding several volumes that holds this one.
fn holding<'a>(volume: &RawVolume, holdings: &[(&'a OwnedBook, Held)]) -> Option<&'a OwnedBook> {
    let at = |number: f64| (volume.position - number).abs() < 1e-6;
    holdings
        .iter()
        .find(|(_, held)| match held {
            Held::Range(from, to) => volume.position.fract().abs() < 1e-6 && volume.position >= *from - 1e-6 && volume.position <= *to + 1e-6,
            Held::Numbers(numbers) => numbers.iter().any(|number| at(*number)),
        })
        .map(|(book, _)| *book)
}

#[allow(clippy::too_many_arguments)]
pub fn classify(catalog: &Catalog, owned: &[OwnedBook], elsewhere: &[OwnedBook], shelf: &Shelf, previous: Option<&UnitResult>, today: &str, now: u64) -> Vec<Volume> {
    let seen: HashMap<String, u64> = previous.map(|p| p.volumes.iter().map(|v| (norm(&v.title), v.first_seen)).collect()).unwrap_or_default();
    let current_year: i32 = today[..4].parse().unwrap_or(0);
    // Split editions ("The Way of Kings, Part 1" at 1.1) when the whole work is listed at
    // the same whole number. A real volume called "Part 1" at its own number is kept.
    let whole_titles: HashSet<(String, i64)> = catalog.volumes.iter().filter(|v| v.added_by.is_none()).map(|v| (norm(&v.title), v.position.floor() as i64)).collect();
    let omnibuses = holdings(catalog, owned, elsewhere, shelf);
    // The books found by title tell whether the user numbers the series as the source does.
    // When they mostly disagree (story order against publication order), a number says nothing.
    let (mut named, mut same_number) = (0, 0);
    let mut by_title_only: HashSet<i64> = HashSet::new();
    for o in owned {
        if omnibuses.iter().any(|(b, _)| b.id == o.id) {
            by_title_only.insert(o.id);
        } else if let Some(v) = catalog.volumes.iter().find(|v| same_work(&v.title, &o.title)) {
            by_title_only.insert(o.id);
            if let Some(index) = o.index.filter(|_| v.added_by.is_none()) {
                named += 1;
                same_number += usize::from((index - v.position).abs() < 1e-6);
            }
        }
    }
    if named > 0 && same_number * 2 < named {
        by_title_only.extend(owned.iter().map(|o| o.id));
    }
    let numbering_agrees = named >= 2 && same_number == named;
    let twice = listed_twice(&catalog.volumes);
    // Little-known next to the series' best-known volume: a series little read on the source
    // (a French saga on Hardcover, 5 readers at most) keeps all its volumes.
    let best_read = catalog.volumes.iter().filter_map(|v| v.readers).max().unwrap_or(0);
    let min_readers = catalog.min_readers.map(|min| min.min(best_read / 10));
    let mut volumes: Vec<Volume> = Vec::new();
    for (i, raw) in catalog.volumes.iter().enumerate() {
        let split = crate::titles::split_edition_base(&raw.title).map(|base| whole_titles.contains(&(base, raw.position.floor() as i64))).unwrap_or(false);
        if split || twice.contains(&i) {
            continue;
        }
        // Hardcover dates every released book; a side volume (2.5) may still lack a date.
        let undated = raw.date.is_none() && raw.year.is_none() && !raw.title.to_lowercase().starts_with("untitled");
        let upcoming = is_upcoming(raw, today, catalog.source == "hardcover" && raw.added_by.is_none() && raw.position.fract().abs() < 1e-6);
        // A book holding several volumes stands for each of them (even one few readers list).
        let owned_book = owned_match(raw, &catalog.name, owned, elsewhere, shelf, &by_title_only, numbering_agrees).or_else(|| (!upcoming).then(|| holding(raw, &omnibuses)).flatten());
        let status = match (owned_book, upcoming) {
            (Some(_), _) => VolumeStatus::Owned,
            (None, true) => VolumeStatus::Upcoming,
            (None, false) => VolumeStatus::Missing,
        };
        // Little-known editions are left out, unless the book is new or announced (a book
        // only known as not out yet must be awaited by enough readers).
        if (status == VolumeStatus::Missing || (status == VolumeStatus::Upcoming && undated))
            && let (Some(min), Some(readers)) = (min_readers, raw.readers)
        {
            let recent = raw.year.map(|y| y >= current_year - 1).unwrap_or(false);
            if readers < min && !recent {
                continue;
            }
        }
        volumes.push(Volume {
            position: raw.position,
            title: raw.title.clone(),
            date: raw.date.clone().filter(|d| d != FORTHCOMING),
            year: raw.year,
            url: raw.url.clone(),
            status,
            owned_book_id: owned_book.map(|o| o.id),
            first_seen: seen.get(&norm(&raw.title)).copied().unwrap_or(now),
            extra: raw.position.fract().abs() > 1e-6,
            publisher: raw.publisher.clone(),
            isbn: raw.isbn.clone(),
            authors: raw.authors.clone(),
            added_by: raw.added_by.clone(),
            other_title: None,
        });
    }
    // One owned book stands for one volume: other editions it matches are left out
    // (the volume at the book's own position wins, then a whole number, then the first).
    // A book holding several volumes is left to stand for all of them.
    let mut claimed: HashMap<i64, usize> = HashMap::new();
    let owned_index: HashMap<i64, Option<f64>> = owned.iter().map(|o| (o.id, o.index)).collect();
    let mut keep = vec![true; volumes.len()];
    for (i, volume) in volumes.iter().enumerate() {
        let Some(book) = volume.owned_book_id else { continue };
        if omnibuses.iter().any(|(b, _)| b.id == book) {
            continue;
        }
        let rank = |v: &Volume| {
            let at_index = owned_index.get(&book).copied().flatten().map(|ix| (ix - v.position).abs() < 1e-6).unwrap_or(false);
            (v.added_by.is_some(), !at_index, v.extra)
        };
        match claimed.get(&book) {
            None => {
                claimed.insert(book, i);
            }
            Some(&j) if rank(volume) < rank(&volumes[j]) => {
                keep[j] = false;
                claimed.insert(book, i);
            }
            Some(_) => keep[i] = false,
        }
    }
    let mut volumes: Vec<Volume> = volumes.into_iter().zip(keep).filter_map(|(v, k)| k.then_some(v)).collect();
    own_under_other_titles(&mut volumes, catalog, owned, elsewhere, &omnibuses);
    volumes
}

/// A volume told missing whose work a second source knows under the very title of a book of the
/// series, or of its authors, that stands for nothing else: it is owned.
fn own_under_other_titles(volumes: &mut [Volume], catalog: &Catalog, owned: &[OwnedBook], elsewhere: &[OwnedBook], omnibuses: &[(&OwnedBook, Held)]) {
    if catalog.volumes.iter().all(|raw| raw.other_titles.is_empty()) {
        return;
    }
    let mut taken: HashSet<i64> = volumes.iter().filter_map(|v| v.owned_book_id).chain(omnibuses.iter().map(|(book, _)| book.id)).collect();
    let mut books: HashMap<String, &OwnedBook> = HashMap::new();
    for book in owned.iter().chain(elsewhere) {
        books.entry(whole(&book.title)).or_insert(book);
    }
    for volume in volumes.iter_mut().filter(|v| v.status == VolumeStatus::Missing) {
        let Some(raw) = catalog.volumes.iter().find(|raw| raw.position == volume.position && raw.title == volume.title) else { continue };
        let found = raw.other_titles.iter().find_map(|title| books.get(&whole(title)).filter(|book| !taken.contains(&book.id)).map(|book| (title, book.id)));
        if let Some((title, id)) = found {
            taken.insert(id);
            volume.status = VolumeStatus::Owned;
            volume.owned_book_id = Some(id);
            volume.other_title = Some(title.clone());
        }
    }
}

// ---------------------------------------------------------------- Store

fn store_path(data: &Path) -> PathBuf {
    data.join("releases.json")
}

/// A release date as a source gives it → `YYYY-MM-DD`, or nothing when it is not a date.
/// (Wikidata answers with an address, not a date, for a book whose date is "unknown".)
pub(crate) fn clean_date(raw: Option<String>) -> Option<String> {
    let raw = raw?;
    let date = raw.trim().get(..10)?;
    let bytes = date.as_bytes();
    let digits = |range: std::ops::Range<usize>| date.get(range).filter(|t| t.bytes().all(|b| b.is_ascii_digit())).and_then(|t| t.parse::<u32>().ok());
    let (year, month, day) = (digits(0..4)?, digits(5..7)?, digits(8..10)?);
    (bytes[4] == b'-' && bytes[7] == b'-' && year >= 1 && (1..=12).contains(&month) && (1..=31).contains(&day)).then(|| date.to_string())
}

pub fn load(data: &Path) -> Store {
    let mut store: Store = fs::read_to_string(store_path(data)).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
    // versions up to 0.7 kept as the last check one that checked nothing (nothing was due), and the
    // window said "0 checked" of it: it is no check
    if store.last_run.as_ref().is_some_and(|run| run.checked == 0) {
        store.last_run = None;
    }
    // results kept by an earlier version may hold something that is not a date
    for unit in store.units.values_mut() {
        for volume in &mut unit.volumes {
            volume.date = clean_date(volume.date.take());
        }
    }
    store
}

/// The last results against the library as it is now, without asking the sources again: a
/// book added or renamed since the check stops being missing, a volume whose day has come
/// stops being upcoming, and the matching rules of this version apply to older results.
pub fn refresh(store: &mut Store, books: &[WatchedBook], now: u64) {
    let (series_units, cycles) = units(books);
    let shelf = Shelf::new(books);
    let all: HashMap<&str, &WatchUnit> = series_units.iter().chain(cycles.values().flatten()).map(|u| (u.key.as_str(), u)).collect();
    // The cycles that are no longer checked (a saga around several series is no cycle) go,
    // and a series without cycles left is shown for itself.
    store.units.retain(|key, unit| unit.cycle.is_none() || all.contains_key(key.as_str()));
    let today = ymd(now);
    for result in store.units.values_mut() {
        if result.cycle.is_none() && result.by_cycle && !cycles.contains_key(&result.key) {
            result.by_cycle = false;
        }
        let Some(unit) = all.get(result.key.as_str()) else { continue };
        if result.volumes.is_empty() {
            continue;
        }
        let source = match result.source.as_deref() {
            Some("hardcover") => "hardcover",
            Some("wikidata") => "wikidata",
            _ => "",
        };
        let catalog = Catalog {
            source,
            name: result.source_name.clone().unwrap_or_default(),
            url: result.source_url.clone().unwrap_or_default(),
            volumes: result.volumes.iter().map(Volume::listed).collect(),
            // the little-known editions were left out when the results were made
            min_readers: None,
            bundles: result.bundles.clone(),
        };
        let previous = result.clone();
        result.volumes = classify(&catalog, &unit.owned, &unit.elsewhere, &shelf, Some(&previous), &today, now);
        if result.cycle.is_none() && !cycles.contains_key(&result.key) && recognizes_too_few(&result.volumes, unit.owned.len()) {
            not_this_series(result);
        }
    }
}

fn save(data: &Path, store: &Store) -> AppResult<()> {
    let tmp = store_path(data).with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_string(store).map_err(AppError::io)?)?;
    fs::rename(&tmp, store_path(data))?;
    Ok(())
}

// ---------------------------------------------------------------- Checking

fn is_due(previous: Option<&UnitResult>, interval: Option<u64>, now: u64, force: bool) -> bool {
    if force {
        return true;
    }
    let Some(interval) = interval else {
        return false;
    };
    let Some(previous) = previous else {
        return true;
    };
    let has_upcoming = previous.volumes.iter().any(|v| v.status == VolumeStatus::Upcoming);
    let wait = if has_upcoming { interval.min(DAY) } else { interval };
    now.saturating_sub(previous.checked_at) >= wait
}

/// Franchise names often glued in front of a series name by imports ("Warhammer 40k Ciaphas Cain").
const FRANCHISE_PREFIXES: &[&str] = &["warhammer 40k ", "warhammer 40,000 ", "warhammer ", "star wars ", "forgotten realms ", "dungeons & dragons ", "dragonlance ", "star trek "];

/// The names to search for a series: as written, then without a franchise prefix or a
/// trailing "series" / "saga".
pub fn search_names(name: &str) -> Vec<String> {
    let mut names = vec![name.trim().to_string()];
    let lower = name.to_lowercase();
    let mut simpler = name.trim().to_string();
    for prefix in FRANCHISE_PREFIXES {
        if lower.starts_with(prefix) && name.len() > prefix.len() + 3 {
            simpler = name[prefix.len()..].trim_start_matches([':', '-', ' ']).to_string();
            break;
        }
    }
    for suffix in [" series", " saga", " cycle"] {
        if simpler.to_lowercase().ends_with(suffix) && simpler.len() > suffix.len() + 3 {
            simpler.truncate(simpler.len() - suffix.len());
        }
    }
    if norm(&simpler) != norm(name) && !simpler.trim().is_empty() {
        names.push(simpler.trim().to_string());
    }
    // The bare name: "The Druidhome Trilogy" is "Forgotten Realms: Druidhome" on Hardcover.
    let mut bare = simpler.trim().to_string();
    if bare.to_lowercase().starts_with("the ") && bare.len() > 7 {
        bare = bare[4..].to_string();
    }
    for suffix in [" trilogy", " duology", " quartet", " quintet", " sequence", " omnibus"] {
        if bare.to_lowercase().ends_with(suffix) && bare.len() > suffix.len() + 3 {
            bare.truncate(bare.len() - suffix.len());
        }
    }
    let bare = bare.trim().to_string();
    if !bare.is_empty() && names.iter().all(|n| n.to_lowercase() != bare.to_lowercase()) {
        names.push(bare);
    }
    names
}

/// A list that recognizes fewer than half of the books owned (three or more) is another
/// series of the same name, or a poor list: "The Wilds" of Vita Ayala for the Forgotten
/// Realms one.
fn recognizes_too_few(volumes: &[Volume], owned: usize) -> bool {
    owned >= 3 && volumes.iter().filter(|v| v.status == VolumeStatus::Owned).count() * 2 < owned
}

/// The list found is not the user's series: the series counts as not found.
fn not_this_series(result: &mut UnitResult) {
    result.status = UnitStatus::NotFound;
    result.source = None;
    result.source_name = None;
    result.source_url = None;
    result.volumes.clear();
    result.bundles.clear();
    result.second = None;
}

/// ISFDB's opinion on Hardcover's list of a series, joined to it (`second`), and the volumes
/// matched again. Nothing changes when it is not worth asking, or does not know the series.
#[allow(clippy::too_many_arguments)]
fn second_opinion(
    isfdb: Option<&Isfdb>,
    mut names: Vec<String>,
    catalog: &mut Catalog,
    volumes: &mut Vec<Volume>,
    unit: &WatchUnit,
    shelf: &Shelf,
    previous: Option<&UnitResult>,
    now: u64,
) -> Option<Second> {
    if !second::may_help(catalog, volumes, unit, previous) {
        return None;
    }
    names.push(catalog.name.clone());
    // the series is found by the volumes of the first list, not by the books owned: they may all
    // be omnibus volumes
    let reference: Vec<OwnedBook> =
        catalog.volumes.iter().filter(|v| v.position.fract().abs() < 1e-6).map(|v| OwnedBook { id: 0, title: v.title.clone(), index: None, year: v.year, authors: v.authors.clone() }).collect();
    let mut unsaid = Vec::new();
    let mut second = match isfdb.map(|file| isfdb::second(file, &names, &unit.authors, &unit.language, &reference, &unit.owned)) {
        Some(Ok(Some(list))) => {
            let second = second::cross(catalog, &list, now);
            unsaid = list.unsaid;
            second
        }
        Some(Ok(None)) => None,
        // no file of ISFDB's, or one that cannot be read, is not an error of the check
        None | Some(Err(_)) => second::carry(catalog, previous),
    }?;
    let matched = |catalog: &Catalog| classify(catalog, &unit.owned, &unit.elsewhere, shelf, previous, &ymd(now), now);
    *volumes = matched(catalog);
    if second.leave_out(catalog, volumes, &unsaid, unit) {
        *volumes = matched(catalog);
    }
    Some(second.settled(volumes))
}

#[allow(clippy::too_many_arguments)]
fn check_unit(http: &http::Http, isfdb: Option<&Isfdb>, token: Option<&str>, unit: &WatchUnit, shelf: &Shelf, previous: Option<&UnitResult>, now: u64) -> AppResult<UnitResult> {
    let query = unit.cycle.as_deref().unwrap_or(&unit.series);
    let today = ymd(now);
    let mut names = search_names(query);
    let asked = names.clone();
    if let Some(saga) = &unit.saga {
        names.insert(1, format!("{saga}: {query}"));
    }
    // The first list that recognizes the books owned; else the first list found.
    let mut found: Option<(Catalog, Vec<Volume>)> = None;
    if let Some(token) = token {
        for name in names {
            if let Some(catalog) = hardcover::find(http, token, &name, &unit.authors, &unit.owned)? {
                let volumes = classify(&catalog, &unit.owned, &unit.elsewhere, shelf, previous, &today, now);
                let trusted = !recognizes_too_few(&volumes, unit.owned.len());
                if found.is_none() || trusted {
                    found = Some((catalog, volumes));
                }
                if trusted {
                    break;
                }
            }
        }
    }
    // Without an account: ISFDB (science fiction, fantasy, horror), then Wikidata, also asked
    // when the ISFDB list recognizes too few of the books owned.
    if found.is_none()
        && let Some(catalog) = isfdb.and_then(|file| isfdb::find(file, query, &unit.authors, &unit.language, &unit.owned).unwrap_or_default())
    {
        let volumes = classify(&catalog, &unit.owned, &unit.elsewhere, shelf, previous, &today, now);
        found = Some((catalog, volumes));
    }
    if found.as_ref().is_none_or(|(catalog, volumes)| catalog.source == "isfdb" && recognizes_too_few(volumes, unit.owned.len()))
        && let Some(catalog) = wikidata::find(http, query, &unit.language, &unit.owned)?
    {
        let volumes = classify(&catalog, &unit.owned, &unit.elsewhere, shelf, previous, &today, now);
        found = Some((catalog, volumes));
    }
    // With one: ISFDB is asked too when it can change the answer.
    let second = match &mut found {
        Some((catalog, volumes)) if catalog.source == "hardcover" => second_opinion(isfdb, asked, catalog, volumes, unit, shelf, previous, now),
        _ => None,
    };
    let first_checked_at = previous.map(|p| p.first_checked_at).unwrap_or(now);
    Ok(match found {
        Some((catalog, volumes)) => UnitResult {
            key: unit.key.clone(),
            series: unit.series.clone(),
            cycle: unit.cycle.clone(),
            status: UnitStatus::Ok,
            source: Some(catalog.source.to_string()),
            source_name: Some(catalog.name.clone()),
            source_url: Some(catalog.url.clone()),
            error: None,
            checked_at: now,
            first_checked_at,
            by_cycle: false,
            volumes,
            bundles: catalog.bundles,
            second: second.map(Box::new),
        },
        None => UnitResult {
            key: unit.key.clone(),
            series: unit.series.clone(),
            cycle: unit.cycle.clone(),
            status: UnitStatus::NotFound,
            source: None,
            source_name: None,
            source_url: None,
            error: None,
            checked_at: now,
            first_checked_at,
            by_cycle: false,
            volumes: Vec::new(),
            bundles: Vec::new(),
            second: None,
        },
    })
}

/// One series checked now, as a check would, without what an earlier check kept (check tools).
pub fn check_one(http: &http::Http, isfdb: Option<&Isfdb>, token: Option<&str>, unit: &WatchUnit, shelf: &Shelf) -> AppResult<UnitResult> {
    check_unit(http, isfdb, token, unit, shelf, None, now())
}

fn failed(unit: &WatchUnit, previous: Option<&UnitResult>, error: &AppError, now: u64) -> UnitResult {
    // Keep what was known before; only record the failure.
    let mut result = previous.cloned().unwrap_or(UnitResult {
        key: unit.key.clone(),
        series: unit.series.clone(),
        cycle: unit.cycle.clone(),
        status: UnitStatus::Error,
        source: None,
        source_name: None,
        source_url: None,
        error: None,
        checked_at: 0,
        first_checked_at: now,
        by_cycle: false,
        volumes: Vec::new(),
        bundles: Vec::new(),
        second: None,
    });
    result.status = UnitStatus::Error;
    result.error = Some(error.to_string());
    result
}

/// Checks the series that are due (or all of them with `force`, or only those named in `only`).
/// `cancel` stops the check, and cuts short the waits between two requests.
pub fn run<F>(data: &Path, books: &[WatchedBook], settings: &Settings, force: bool, only: Option<HashSet<String>>, cancel: &Arc<AtomicBool>, emit: F) -> AppResult<RunSummary>
where
    F: Fn(Event),
{
    let mut token = settings::hardcover_token(settings);
    let interval = settings.watch_frequency.interval();
    let mut store = load(data);
    let (series_units, cycles) = units(books);
    let shelf = Shelf::new(books);
    let started_at = now();
    let mut summary = RunSummary { started_at, ..Default::default() };

    // Forget series that are no longer in the library.
    let live: HashSet<String> = series_units.iter().map(|u| u.key.clone()).chain(cycles.values().flatten().map(|u| u.key.clone())).collect();
    store.units.retain(|key, _| live.contains(key));

    let selected = |unit: &WatchUnit| only.as_ref().map(|names| names.contains(&unit.series)).unwrap_or(true);
    let forced = force || only.is_some();
    let mut queue: Vec<WatchUnit> = series_units
        .into_iter()
        .filter(|u| selected(u))
        .filter(|u| {
            // A saga already followed by cycle: its cycles are what is due.
            let previous = store.units.get(&u.key);
            if previous.map(|p| p.by_cycle).unwrap_or(false) && cycles.contains_key(&u.key) && !forced {
                cycles.get(&u.key).map(|cs| cs.iter().any(|c| is_due(store.units.get(&c.key), interval, now(), false))).unwrap_or(false) || is_due(previous, interval.map(|i| i * 4), now(), false)
            } else {
                is_due(previous, interval, now(), forced)
            }
        })
        .collect();
    let http = http::Http::with_cancel(cancel.clone());
    let isfdb = if queue.is_empty() { None } else { Isfdb::brought(data, cancel) };
    let mut done = 0usize;
    let mut total = queue.len();
    let mut consecutive_errors = 0;
    let mut index = 0;
    while index < queue.len() {
        if cancel.load(Ordering::Relaxed) {
            summary.cancelled = true;
            break;
        }
        let unit = queue[index].clone();
        index += 1;
        emit(Event::Progress { done, total, current: unit.cycle.clone().unwrap_or_else(|| unit.series.clone()) });
        let previous = store.units.get(&unit.key).cloned();
        let at = now();
        let checked = check_unit(&http, isfdb.as_ref(), token.as_deref(), &unit, &shelf, previous.as_ref(), at);
        // a series whose waits were cut short may lack a source that would have answered: what
        // was known of it stays, and it is checked again next time
        if cancel.load(Ordering::Relaxed) {
            summary.cancelled = true;
            break;
        }
        let mut result = match checked {
            Ok(result) => {
                consecutive_errors = 0;
                result
            }
            Err(error) if error.code == "hardcoverToken" && token.is_some() => {
                // a refused key must not stop the check: this series again, and the others,
                // with the sources that need no key
                summary.key_refused = Some(error.detail);
                token = None;
                index -= 1;
                continue;
            }
            Err(error) => {
                consecutive_errors += 1;
                summary.errors += 1;
                if consecutive_errors >= 5 {
                    save(data, &store)?;
                    return Err(error);
                }
                failed(&unit, previous.as_ref(), &error, at)
            }
        };
        // A saga whose catalog would drown the real gaps, or does not recognize half of
        // the books owned, is followed cycle by cycle.
        if unit.cycle.is_none() && result.status != UnitStatus::Error {
            if let Some(cycle_units) = cycles.get(&unit.key) {
                let missing = result.volumes.iter().filter(|v| v.status == VolumeStatus::Missing && !v.extra).count();
                let recognized = result.volumes.iter().filter(|v| v.status == VolumeStatus::Owned).count();
                if missing >= FLOOD_MISSING || recognized * 2 < unit.owned.len() {
                    result.by_cycle = true;
                    for c in cycle_units {
                        if forced || is_due(store.units.get(&c.key), interval, at, false) {
                            queue.push(c.clone());
                            total += 1;
                        }
                    }
                }
            } else if recognizes_too_few(&result.volumes, unit.owned.len()) {
                not_this_series(&mut result);
            }
        }
        if result.status == UnitStatus::NotFound {
            summary.not_found += 1;
        }
        summary.found += came_now(&result, at);
        summary.checked += 1;
        done += 1;
        store.units.insert(unit.key.clone(), result.clone());
        save(data, &store)?;
        emit(Event::Unit { unit: result });
    }
    summary.finished_at = now();
    // A check that checked nothing (nothing was due, or it was stopped before its first series)
    // is not the last check: the one before stays, with what it said.
    if summary.checked > 0 {
        store.last_run = Some(summary.clone());
        save(data, &store)?;
    }
    if total > 0 {
        emit(Event::Progress { done, total, current: String::new() });
    }
    emit(Event::Done { summary: summary.clone() });
    Ok(summary)
}

/// The volumes of this result not owned that its check saw for the first time, in a series
/// checked before (on a first check every volume is seen for the first time: none is new).
fn came_now(result: &UnitResult, at: u64) -> usize {
    if result.status != UnitStatus::Ok {
        return 0;
    }
    result.volumes.iter().filter(|v| v.status != VolumeStatus::Owned && !v.extra && v.first_seen >= at && v.first_seen > result.first_checked_at).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(position: f64, title: &str, date: Option<&str>, year: Option<i32>, readers: i64) -> RawVolume {
        RawVolume {
            position,
            title: title.into(),
            date: date.map(str::to_string),
            year,
            readers: Some(readers),
            url: None,
            publisher: None,
            isbn: None,
            authors: Vec::new(),
            other_titles: Vec::new(),
            added_by: None,
        }
    }

    #[test]
    fn keeps_only_real_dates() {
        assert_eq!(clean_date(Some("2011-07-12".into())).as_deref(), Some("2011-07-12"));
        assert_eq!(clean_date(Some("2011-07-12T00:00:00Z".into())).as_deref(), Some("2011-07-12"));
        for bad in ["http://www.wikidata.org/.well-known/genid/abc", "2011", "2011-13-01", "2011-00-00", "soon", ""] {
            assert_eq!(clean_date(Some(bad.into())), None, "{bad}");
        }
        assert_eq!(clean_date(None), None);
    }

    #[test]
    fn formats_dates() {
        assert_eq!(ymd(0), "1970-01-01");
        assert_eq!(ymd(1_795_363_200), "2026-11-22");
        assert_eq!(ymd(951_782_400), "2000-02-29");
    }

    #[test]
    fn classifies_owned_missing_and_upcoming() {
        let catalog = Catalog {
            source: "hardcover",
            name: "Discworld".into(),
            url: String::new(),
            volumes: vec![
                raw(1.0, "The Colour of Magic", Some("1983-11-24"), Some(1983), 5000),
                raw(4.0, "Mort", Some("1987-11-12"), Some(1987), 4000),
                raw(41.0, "The Shepherd's Crown", Some("2015-08-27"), Some(2015), 3000),
                raw(42.0, "Untitled Discworld Novel", None, None, 0),
                raw(43.0, "An Obscure Reprint", Some("2001-01-01"), Some(2001), 3),
            ],
            min_readers: Some(20),
            bundles: Vec::new(),
        };
        let owned = vec![
            OwnedBook { id: 1, title: "The Colour of Magic".into(), index: Some(1.0), year: Some(1983), authors: vec![] },
            // A translated title is recognized by its position and year.
            OwnedBook { id: 4, title: "Mortimer".into(), index: Some(4.0), year: Some(1987), authors: vec![] },
        ];
        let volumes = classify(&catalog, &owned, &[], &Shelf::default(), None, "2026-11-22", 100);
        let status: Vec<(f64, VolumeStatus)> = volumes.iter().map(|v| (v.position, v.status)).collect();
        assert_eq!(status, vec![(1.0, VolumeStatus::Owned), (4.0, VolumeStatus::Owned), (41.0, VolumeStatus::Missing), (42.0, VolumeStatus::Upcoming)]);
        assert_eq!(volumes[1].owned_book_id, Some(4));
    }

    #[test]
    fn a_little_read_series_keeps_its_volumes() {
        // A French saga on Hardcover: five readers at most, and every volume is a real one.
        let catalog = Catalog {
            source: "hardcover",
            name: "Les Dieux Sauvages".into(),
            url: String::new(),
            volumes: vec![
                raw(1.0, "La Messagère du ciel", Some("2017-03-15"), Some(2017), 5),
                raw(2.0, "Le Verrou du fleuve", Some("2018-03-15"), Some(2018), 1),
                raw(3.0, "La Fureur de la Terre", Some("2019-03-15"), Some(2019), 1),
                raw(4.0, "L'Héritage de l'empire", Some("2020-03-15"), Some(2020), 0),
            ],
            min_readers: Some(20),
            bundles: Vec::new(),
        };
        let owned = vec![OwnedBook { id: 1971, title: "Le verrou du fleuve".into(), index: Some(2.0), year: Some(2018), authors: vec![] }];
        let volumes = classify(&catalog, &owned, &[], &Shelf::default(), None, "2026-12-07", 100);
        let status: Vec<(f64, VolumeStatus)> = volumes.iter().map(|v| (v.position, v.status)).collect();
        assert_eq!(status, vec![(1.0, VolumeStatus::Missing), (2.0, VolumeStatus::Owned), (3.0, VolumeStatus::Missing), (4.0, VolumeStatus::Missing)]);
    }

    #[test]
    fn a_book_named_in_the_list_is_not_matched_by_its_number() {
        // The user numbers the saga in story order, the source in publication order.
        let catalog = Catalog {
            source: "hardcover",
            name: "Shannara (Publication Order)".into(),
            url: String::new(),
            volumes: vec![
                raw(6.0, "Imaginary Friends", Some("2011-01-01"), Some(2011), 46),
                raw(14.0, "Morgawr", Some("2002-08-01"), Some(2002), 177),
                raw(17.0, "Indomitable", Some("2003-01-01"), Some(2003), 75),
                raw(21.0, "Bearers of the Black Staff", Some("2010-08-24"), Some(2010), 153),
            ],
            min_readers: Some(20),
            bundles: Vec::new(),
        };
        let owned = vec![
            // Not in the list, and its own number 6 is the source's 6: still not "Imaginary Friends".
            OwnedBook { id: 6, title: "Genesis of Shannara 3_Gypsy Morph [6]".into(), index: Some(6.0), year: Some(2010), authors: vec![] },
            OwnedBook { id: 17, title: "Voyage of Jerle Shannara 3_Morgawr [17]".into(), index: Some(17.0), year: Some(2002), authors: vec![] },
        ];
        let volumes = classify(&catalog, &owned, &[], &Shelf::default(), None, "2026-11-28", 100);
        let summary: Vec<(f64, VolumeStatus, Option<i64>)> = volumes.iter().map(|v| (v.position, v.status, v.owned_book_id)).collect();
        assert_eq!(summary, vec![(6.0, VolumeStatus::Missing, None), (14.0, VolumeStatus::Owned, Some(17)), (17.0, VolumeStatus::Missing, None), (21.0, VolumeStatus::Missing, None),]);
    }

    #[test]
    fn a_book_holding_the_series_owns_its_volumes() {
        let catalog = Catalog {
            source: "hardcover",
            name: "Malazan Book of the Fallen".into(),
            url: String::new(),
            volumes: vec![
                raw(1.0, "Gardens of the Moon", Some("1999-04-01"), Some(1999), 3000),
                raw(1.5, "A Side Novella", Some("2005-01-01"), Some(2005), 300),
                raw(2.0, "Deadhouse Gates", Some("2000-01-01"), Some(2000), 2000),
                // Few readers on the source: still a volume the book holds.
                raw(5.0, "Midnight Tides", Some("2004-03-01"), Some(2004), 0),
                raw(10.0, "The Crippled God", Some("2011-02-01"), Some(2011), 840),
                raw(11.0, "A Sequel After The Omnibus", Some("2020-01-01"), Some(2020), 500),
            ],
            min_readers: Some(20),
            bundles: Vec::new(),
        };
        let owned = vec![OwnedBook { id: 717, title: "The Malazan Empire [Complete Malazan Book Of The Fallen Series]".into(), index: Some(1.0), year: Some(2013), authors: vec![] }];
        let volumes = classify(&catalog, &owned, &[], &Shelf::default(), None, "2026-11-28", 100);
        let summary: Vec<(f64, VolumeStatus)> = volumes.iter().map(|v| (v.position, v.status)).collect();
        assert_eq!(
            summary,
            vec![(1.0, VolumeStatus::Owned), (1.5, VolumeStatus::Missing), (2.0, VolumeStatus::Owned), (5.0, VolumeStatus::Owned), (10.0, VolumeStatus::Owned), (11.0, VolumeStatus::Missing)]
        );

        let ranged = vec![OwnedBook { id: 5, title: "Malazan: Books 1-2".into(), index: Some(1.0), year: Some(2013), authors: vec![] }];
        let volumes = classify(&catalog, &ranged, &[], &Shelf::default(), None, "2026-11-28", 100);
        let owned_positions: Vec<f64> = volumes.iter().filter(|v| v.status == VolumeStatus::Owned).map(|v| v.position).collect();
        assert_eq!(owned_positions, vec![1.0, 2.0]);
    }

    #[test]
    fn keeps_first_seen_dates() {
        let catalog =
            Catalog { source: "wikidata", name: "S".into(), url: String::new(), volumes: vec![raw(1.0, "Book One", Some("2030-01-01"), Some(2030), 0)], min_readers: None, bundles: Vec::new() };
        let first = classify(&catalog, &[], &[], &Shelf::default(), None, "2026-11-22", 100);
        let previous = UnitResult {
            key: "s:S".into(),
            series: "S".into(),
            cycle: None,
            status: UnitStatus::Ok,
            source: None,
            source_name: None,
            source_url: None,
            error: None,
            checked_at: 100,
            first_checked_at: 100,
            by_cycle: false,
            volumes: first,
            bundles: Vec::new(),
            second: None,
        };
        let second = classify(&catalog, &[], &[], &Shelf::default(), Some(&previous), "2026-11-23", 200);
        assert_eq!(second[0].first_seen, 100);
        assert_eq!(second[0].status, VolumeStatus::Upcoming);
    }

    #[test]
    fn due_rules() {
        let mut previous = UnitResult {
            key: "s:S".into(),
            series: "S".into(),
            cycle: None,
            status: UnitStatus::Ok,
            source: None,
            source_name: None,
            source_url: None,
            error: None,
            checked_at: 1000,
            first_checked_at: 1000,
            by_cycle: false,
            volumes: vec![],
            bundles: Vec::new(),
            second: None,
        };
        let week = Some(7 * DAY);
        assert!(!is_due(Some(&previous), week, 1000 + 2 * DAY, false));
        assert!(is_due(Some(&previous), week, 1000 + 8 * DAY, false));
        assert!(is_due(Some(&previous), None, 1000, true));
        assert!(!is_due(None, None, 1000, false));
        previous.volumes.push(Volume {
            position: 1.0,
            title: "Soon".into(),
            date: None,
            year: None,
            url: None,
            status: VolumeStatus::Upcoming,
            owned_book_id: None,
            first_seen: 0,
            extra: false,
            publisher: None,
            isbn: None,
            authors: Vec::new(),
            added_by: None,
            other_title: None,
        });
        assert!(is_due(Some(&previous), week, 1000 + 2 * DAY, false));
    }

    #[test]
    fn simplifies_series_names_for_search() {
        assert_eq!(search_names("Warhammer 40k Ciaphas Cain"), vec!["Warhammer 40k Ciaphas Cain", "Ciaphas Cain"]);
        assert_eq!(search_names("Darksun series"), vec!["Darksun series", "Darksun"]);
        assert_eq!(search_names("Discworld"), vec!["Discworld"]);
        assert_eq!(search_names("The Druidhome Trilogy"), vec!["The Druidhome Trilogy", "Druidhome"]);
        assert_eq!(search_names("The Wilds"), vec!["The Wilds", "Wilds"]);
    }

    #[test]
    fn the_saga_around_a_series_is_known() {
        let books = vec![
            book(1, "The Fanged Crown", "Jenna Helland", Some("The Wilds"), 1.0, Some(("Forgotten Realms", 218.0)), "2009-01-01"),
            book(2, "The Restless Shore", "James P. Davis", Some("The Wilds"), 2.0, Some(("Forgotten Realms", 222.0)), "2009-01-01"),
            book(3, "Whisper of Waves", "Philip Athans", Some("The Watercourse Trilogy"), 1.0, Some(("Forgotten Realms", 173.0)), "2005-01-01"),
            book(4, "Path of Destruction", "Drew Karpyshyn", Some("Star Wars Legends"), 1.0, Some(("Darth Bane", 1.0)), "2006-01-01"),
        ];
        let (series, _) = units(&books);
        let saga = |name: &str| series.iter().find(|u| u.series == name).unwrap().saga.clone();
        assert_eq!(saga("The Wilds").as_deref(), Some("Forgotten Realms"));
        assert_eq!(saga("Star Wars Legends"), None);
    }

    #[test]
    fn a_volume_filed_under_a_series_named_like_the_list() {
        let books = vec![
            book(5, "Sons of Fenris", "Lee Lightner", Some("Warhammer.Space Wolf.Warhammer.1._.ICBF"), 5.0, None, "2002-01-01"),
            book(6, "Sons of Fenris", "Lee Lightner", Some("Unrelated"), 1.0, None, "2002-01-01"),
        ];
        let shelf = Shelf::new(&books);
        let catalog = Catalog {
            source: "hardcover",
            name: "Space Wolf".into(),
            url: String::new(),
            volumes: vec![with_authors(raw(5.0, "Sons of Fenris", Some("2002-05-21"), Some(2002), 200), &["William King"])],
            min_readers: Some(20),
            bundles: Vec::new(),
        };
        let volumes = classify(&catalog, &[], &[], &shelf, None, "2026-12-01", 100);
        assert_eq!(volumes[0].owned_book_id, Some(5));
    }

    #[test]
    fn a_list_recognizing_few_of_the_books_is_another_series() {
        let volume = |status| Volume {
            position: 1.0,
            title: "x".into(),
            date: None,
            year: None,
            url: None,
            status,
            owned_book_id: None,
            first_seen: 0,
            extra: false,
            publisher: None,
            isbn: None,
            authors: Vec::new(),
            added_by: None,
            other_title: None,
        };
        let one_of_four = vec![volume(VolumeStatus::Owned), volume(VolumeStatus::Missing)];
        assert!(recognizes_too_few(&one_of_four, 4));
        assert!(!recognizes_too_few(&one_of_four, 2));
        assert!(!recognizes_too_few(&[volume(VolumeStatus::Owned), volume(VolumeStatus::Owned)], 4));
    }

    #[test]
    fn one_owned_book_stands_for_one_volume() {
        let catalog = Catalog {
            source: "hardcover",
            name: "The Stormlight Archive".into(),
            url: String::new(),
            volumes: vec![
                raw(0.1, "The Way of Kings Prime", Some("2020-06-01"), Some(2020), 300),
                raw(1.0, "The Way of Kings", Some("2010-08-31"), Some(2010), 9000),
                raw(1.1, "The Way of Kings, Part 1", Some("2011-01-01"), Some(2011), 100),
                raw(2.5, "Edgedancer", Some("2016-10-04"), Some(2016), 3000),
                raw(2.6, "Elsecaller", Some("2025-12-01"), Some(2025), 50),
            ],
            min_readers: Some(20),
            bundles: Vec::new(),
        };
        let owned = vec![OwnedBook { id: 11, title: "The Way of Kings".into(), index: Some(1.0), year: Some(2010), authors: vec![] }];
        let elsewhere = vec![OwnedBook { id: 99, title: "Elsecaller".into(), index: None, year: Some(2025), authors: vec![] }];
        let volumes = classify(&catalog, &owned, &elsewhere, &Shelf::default(), None, "2026-11-22", 100);
        let summary: Vec<(f64, VolumeStatus, bool)> = volumes.iter().map(|v| (v.position, v.status, v.extra)).collect();
        assert_eq!(summary, vec![(0.1, VolumeStatus::Missing, true), (1.0, VolumeStatus::Owned, false), (2.5, VolumeStatus::Missing, true), (2.6, VolumeStatus::Owned, true),]);
    }

    fn book(id: i64, title: &str, author: &str, series: Option<&str>, index: f64, cycle: Option<(&str, f64)>, pubdate: &str) -> WatchedBook {
        WatchedBook::from(&Book {
            id,
            title: title.into(),
            authors: vec![author.into()],
            series: series.map(str::to_string),
            series_index: series.map(|_| index),
            custom_series: cycle.map(|(value, index)| vec![crate::calibre::CustomSeries { label: "cycle".into(), name: "Cycle".into(), value: value.into(), index: Some(index) }]).unwrap_or_default(),
            pubdate: Some(pubdate.into()),
            ..Book::default()
        })
    }

    #[test]
    fn a_check_with_nothing_due_says_nothing_and_keeps_the_last_one() {
        let data = std::env::temp_dir().join(format!("armarius-releases-nothing-due-{}", std::process::id()));
        let _ = fs::remove_dir_all(&data);
        fs::create_dir_all(&data).unwrap();
        let before = RunSummary { started_at: 10, finished_at: 20, checked: 3, ..Default::default() };
        save(&data, &Store { units: BTreeMap::new(), last_run: Some(before) }).unwrap();
        let books = vec![book(1, "Mort", "Terry Pratchett", Some("Discworld"), 4.0, None, "1987-11-12")];
        // the watch "on request": no series is due unless asked
        let current = Settings { watch_frequency: settings::WatchFrequency::Off, ..Settings::default() };
        let events = std::sync::Mutex::new(Vec::new());
        let summary = run(&data, &books, &current, false, None, &Arc::new(AtomicBool::new(false)), |event| events.lock().unwrap().push(event)).unwrap();
        assert_eq!((summary.checked, summary.found), (0, 0));
        // no progress, which the window would show as a check under way: only its end
        let events = events.into_inner().unwrap();
        assert!(matches!(events.as_slice(), [Event::Done { summary }] if summary.checked == 0), "{events:?}");
        // the last check is still the one that checked something
        assert_eq!(load(&data).last_run.map(|r| r.checked), Some(3));
        // one that checked nothing, as versions up to 0.7 kept it, is no last check
        save(&data, &Store { units: BTreeMap::new(), last_run: Some(RunSummary { started_at: 30, finished_at: 30, ..Default::default() }) }).unwrap();
        assert!(load(&data).last_run.is_none());
        let _ = fs::remove_dir_all(&data);
    }

    #[test]
    fn counts_the_volumes_seen_for_the_first_time() {
        let volume = |title: &str, status, first_seen, extra| Volume {
            position: 1.0,
            title: title.into(),
            date: None,
            year: None,
            url: None,
            status,
            owned_book_id: None,
            first_seen,
            extra,
            publisher: None,
            isbn: None,
            authors: Vec::new(),
            added_by: None,
            other_title: None,
        };
        let result = |first_checked_at, volumes| UnitResult {
            key: "discworld".into(),
            series: "Discworld".into(),
            cycle: None,
            status: UnitStatus::Ok,
            source: None,
            source_name: None,
            source_url: None,
            error: None,
            checked_at: 500,
            first_checked_at,
            by_cycle: false,
            volumes,
            bundles: Vec::new(),
            second: None,
        };
        let volumes = vec![
            volume("Mort", VolumeStatus::Owned, 500, false),
            volume("Missing since before", VolumeStatus::Missing, 100, false),
            volume("Missing now", VolumeStatus::Missing, 500, false),
            volume("Announced now", VolumeStatus::Upcoming, 500, false),
            volume("A novella now", VolumeStatus::Missing, 500, true),
        ];
        assert_eq!(came_now(&result(100, volumes.clone()), 500), 2);
        // a series checked for the first time: everything is seen for the first time, nothing is new
        assert_eq!(came_now(&result(500, volumes), 500), 0);
    }

    fn with_authors(mut volume: RawVolume, authors: &[&str]) -> RawVolume {
        volume.authors = authors.iter().map(|a| a.to_string()).collect();
        volume
    }

    #[test]
    fn a_saga_around_several_series_is_no_cycle() {
        let books = vec![
            book(1, "Prophet of Moonshae", "Douglas Niles", Some("The Druidhome Trilogy"), 1.0, Some(("Forgotten Realms", 32.0)), "1992-01-01"),
            book(2, "The Coral Kingdom", "Douglas Niles", Some("The Druidhome Trilogy"), 2.0, Some(("Forgotten Realms", 28.0)), "1992-01-01"),
            book(3, "Whisper of Waves", "Philip Athans", Some("The Watercourse Trilogy"), 1.0, Some(("Forgotten Realms", 173.0)), "2005-01-01"),
            book(4, "Path of Destruction", "Drew Karpyshyn", Some("Star Wars Legends"), 1.0, Some(("Darth Bane", 1.0)), "2006-01-01"),
            book(5, "Tales from the Empire", "Peter Schweighofer", Some("Star Wars Legends"), 127.0, None, "1997-01-01"),
            book(6, "Tales from Jabba's Palace", "Kevin J. Anderson", Some("Star Wars Legends"), 126.0, Some(("Star Wars Tales", 2.0)), "1996-01-01"),
        ];
        let (_, cycles) = units(&books);
        assert!(!cycles.contains_key(&series_key("The Druidhome Trilogy")));
        assert!(!cycles.contains_key(&series_key("The Watercourse Trilogy")));
        let legends = &cycles[&series_key("Star Wars Legends")];
        assert_eq!(legends.iter().map(|u| u.cycle.clone().unwrap()).collect::<Vec<_>>(), vec!["Darth Bane", "Star Wars Tales"]);
        // The rest of the saga is looked at for a cycle's volumes.
        let tales = legends.iter().find(|u| u.cycle.as_deref() == Some("Star Wars Tales")).unwrap();
        assert!(tales.elsewhere.iter().any(|b| b.title == "Tales from the Empire"));
    }

    #[test]
    fn other_books_of_the_authors_include_a_misspelt_name() {
        let books = vec![
            book(1, "Legend", "David Gemmell", Some("The Drenai Saga"), 1.0, None, "1984-01-01"),
            book(2, "White Wolf", "David Gemmel", Some("Skilgannon the Damned"), 1.0, None, "2003-01-01"),
            book(3, "The White Wolf: The Elric Saga Part 3", "Michael Moorcock", Some("The Elric Saga"), 3.0, None, "2022-01-01"),
        ];
        let (series, _) = units(&books);
        let drenai = series.iter().find(|u| u.series == "The Drenai Saga").unwrap();
        assert_eq!(drenai.elsewhere.iter().map(|b| b.id).collect::<Vec<_>>(), vec![2]);
    }

    #[test]
    fn a_volume_owned_in_another_series_by_its_author() {
        let books = vec![
            book(43, "Crown of Fire", "Ed Greenwood", Some("Shandril's Saga"), 2.0, None, "1994-01-01"),
            book(27, "The Companions", "R. A. Salvatore", Some("The Legend of Drizzt"), 27.0, None, "2013-01-01"),
            book(99, "The Companions", "Tina Daniel", None, 1.0, None, "1999-01-01"),
        ];
        let shelf = Shelf::new(&books);
        let catalog = Catalog {
            source: "hardcover",
            name: "The Sundering".into(),
            url: String::new(),
            volumes: vec![
                with_authors(raw(1.0, "The Companions", Some("2013-08-06"), Some(2013), 900), &["R.A. Salvatore"]),
                with_authors(raw(2.0, "The Godborn", Some("2013-10-01"), Some(2013), 300), &["Paul S. Kemp"]),
                // Same title, another author: not this book.
                with_authors(raw(9.0, "Crown of Fire", Some("1994-04-01"), Some(1994), 300), &["Someone Else"]),
            ],
            min_readers: Some(20),
            bundles: Vec::new(),
        };
        let volumes = classify(&catalog, &[], &[], &shelf, None, "2026-12-01", 100);
        let summary: Vec<(f64, VolumeStatus, Option<i64>)> = volumes.iter().map(|v| (v.position, v.status, v.owned_book_id)).collect();
        assert_eq!(summary, vec![(1.0, VolumeStatus::Owned, Some(27)), (2.0, VolumeStatus::Missing, None), (9.0, VolumeStatus::Missing, None)]);
    }

    #[test]
    fn an_undated_book_on_hardcover_is_not_out_yet() {
        let catalog = Catalog {
            source: "hardcover",
            name: "A Song of Ice and Fire".into(),
            url: String::new(),
            volumes: vec![raw(5.0, "A Dance with Dragons", Some("2011-07-12"), Some(2011), 9000), raw(6.0, "The Winds of Winter", None, None, 5000)],
            min_readers: Some(20),
            bundles: Vec::new(),
        };
        let volumes = classify(&catalog, &[], &[], &Shelf::default(), None, "2026-12-01", 100);
        assert_eq!(volumes.iter().map(|v| v.status).collect::<Vec<_>>(), vec![VolumeStatus::Missing, VolumeStatus::Upcoming]);
        // Wikidata often has no date for old books: they stay missing.
        let wikidata = Catalog { source: "wikidata", min_readers: None, ..catalog };
        let volumes = classify(&wikidata, &[], &[], &Shelf::default(), None, "2026-12-01", 100);
        assert_eq!(volumes[1].status, VolumeStatus::Missing);
    }

    #[test]
    fn a_book_listed_under_two_numbers_is_shown_once() {
        let catalog = Catalog {
            source: "hardcover",
            name: "Wild Cards".into(),
            url: String::new(),
            volumes: vec![
                raw(8.0, "Ace in the Hole", Some("1990-01-01"), Some(1990), 400),
                raw(33.0, "George R. R. Martin Presents Wild Cards: House Rules", Some("2025-02-25"), Some(2025), 40),
                raw(34.0, "House Rules : A Novel in Stories", Some("2025-02-25"), Some(2025), 90),
            ],
            min_readers: Some(20),
            bundles: Vec::new(),
        };
        let volumes = classify(&catalog, &[], &[], &Shelf::default(), None, "2026-12-01", 100);
        assert_eq!(volumes.iter().map(|v| v.position).collect::<Vec<_>>(), vec![8.0, 34.0]);
        // a translation listed by itself at another number, new enough not to be left out as
        // little read: it is the book owned at 5, not a volume to buy
        let catalog = Catalog {
            source: "hardcover",
            name: "The Hunger Games".into(),
            url: String::new(),
            volumes: vec![
                raw(0.5, "Sunrise on the Reaping - Fajar di Hari Pemungutan", Some("2025-01-01"), Some(2025), 1),
                raw(1.0, "The Hunger Games", Some("2008-09-14"), Some(2008), 15942),
                raw(5.0, "Sunrise on the Reaping", Some("2025-03-18"), Some(2025), 5396),
            ],
            min_readers: Some(20),
            bundles: Vec::new(),
        };
        let owned = vec![OwnedBook { id: 5, title: "Sunrise on the Reaping".into(), index: Some(5.0), year: Some(2025), authors: vec![] }];
        let volumes = classify(&catalog, &owned, &[], &Shelf::default(), None, "2026-12-28", 100);
        assert_eq!(statuses(&volumes), vec![(1.0, VolumeStatus::Missing, None), (5.0, VolumeStatus::Owned, Some(5))]);
    }

    #[test]
    fn a_later_edition_at_the_same_number_when_the_numbering_agrees() {
        let catalog = Catalog {
            source: "wikidata",
            name: "Lyonesse Trilogy".into(),
            url: String::new(),
            volumes: vec![
                raw(1.0, "Lyonesse", Some("1983-04-01"), Some(1983), 0),
                raw(2.0, "The Green Pearl", Some("1985-01-01"), Some(1985), 0),
                raw(3.0, "Madouc", Some("1989-01-01"), Some(1989), 0),
            ],
            min_readers: None,
            bundles: Vec::new(),
        };
        let owned = vec![
            OwnedBook { id: 1, title: "Suldrun's Garden".into(), index: Some(1.0), year: Some(2016), authors: vec![] },
            OwnedBook { id: 2, title: "The Green Pearl".into(), index: Some(2.0), year: Some(2012), authors: vec![] },
            OwnedBook { id: 3, title: "Madouc".into(), index: Some(3.0), year: Some(1992), authors: vec![] },
        ];
        let volumes = classify(&catalog, &owned, &[], &Shelf::default(), None, "2026-12-01", 100);
        assert!(volumes.iter().all(|v| v.status == VolumeStatus::Owned));
        assert_eq!(volumes[0].owned_book_id, Some(1));
    }

    #[test]
    fn books_holding_numbered_volumes_own_them() {
        let catalog = Catalog {
            source: "hardcover",
            name: "Long Price Quartet".into(),
            url: String::new(),
            volumes: vec![
                raw(1.0, "A Shadow in Summer", Some("2006-03-07"), Some(2006), 900),
                raw(2.0, "A Betrayal in Winter", Some("2007-01-01"), Some(2007), 600),
                raw(3.0, "An Autumn War", Some("2008-01-01"), Some(2008), 500),
                raw(4.0, "The Price of Spring", Some("2009-01-01"), Some(2009), 500),
            ],
            min_readers: Some(20),
            bundles: Vec::new(),
        };
        let owned = vec![
            OwnedBook { id: 1, title: "Shadow and Betrayal [1, 2]".into(), index: Some(1.2), year: Some(2010), authors: vec![] },
            OwnedBook { id: 2, title: "Seasons of War [3, 4]".into(), index: Some(3.4), year: Some(2010), authors: vec![] },
        ];
        let volumes = classify(&catalog, &owned, &[], &Shelf::default(), None, "2026-12-01", 100);
        assert!(volumes.iter().all(|v| v.status == VolumeStatus::Owned), "{volumes:?}");
    }

    fn bundle(title: &str, positions: &[f64]) -> Bundle {
        Bundle { title: title.into(), positions: positions.to_vec(), authors: Vec::new(), added_by: None }
    }

    fn statuses(volumes: &[Volume]) -> Vec<(f64, VolumeStatus, Option<i64>)> {
        volumes.iter().map(|v| (v.position, v.status, v.owned_book_id)).collect()
    }

    #[test]
    fn a_book_the_source_lists_as_holding_volumes_owns_them() {
        // its title says nothing, and the library numbers it as a volume
        let catalog = Catalog {
            source: "hardcover",
            name: "Long Price Quartet".into(),
            url: String::new(),
            volumes: vec![
                raw(1.0, "A Shadow in Summer", Some("2006-03-07"), Some(2006), 617),
                raw(2.0, "A Betrayal in Winter", Some("2007-01-01"), Some(2007), 148),
                raw(3.0, "An Autumn War", Some("2008-01-01"), Some(2008), 159),
                raw(4.0, "The Price of Spring", Some("2009-07-01"), Some(2009), 127),
            ],
            min_readers: Some(20),
            bundles: vec![bundle("Shadow and Betrayal", &[1.0, 2.0]), bundle("The Price of War", &[3.0, 4.0])],
        };
        let owned = vec![
            OwnedBook { id: 1, title: "Shadow and Betrayal".into(), index: Some(1.0), year: Some(2007), authors: vec![] },
            // the source does not know this title of the second half: nothing is said of it
            OwnedBook { id: 2, title: "Seasons of War".into(), index: Some(2.0), year: Some(2010), authors: vec![] },
        ];
        let volumes = classify(&catalog, &owned, &[], &Shelf::default(), None, "2026-12-28", 100);
        assert_eq!(statuses(&volumes), vec![(1.0, VolumeStatus::Owned, Some(1)), (2.0, VolumeStatus::Owned, Some(1)), (3.0, VolumeStatus::Missing, None), (4.0, VolumeStatus::Missing, None)]);
    }

    #[test]
    fn an_omnibus_filed_in_another_series_owns_its_volumes() {
        // "Warhammer Chronicles" is the publisher's series of omnibus volumes
        let books = vec![
            book(1, "The Blood Price", "Dan Abnett", Some("Darkblade"), 0.1, None, "2008-01-01"),
            book(2, "The Chronicles of Malus Darkblade: Volume One", "Dan Abnett", Some("Warhammer Chronicles"), 1.0, None, "2021-07-06"),
            book(3, "The Chronicles of Malus Darkblade: Volume Two", "Dan Abnett", Some("Warhammer Chronicles"), 2.0, None, "2022-05-24"),
        ];
        let (series, _) = units(&books);
        let unit = series.iter().find(|u| u.series == "Darkblade").unwrap();
        let catalog = Catalog {
            source: "hardcover",
            name: "Darkblade".into(),
            url: String::new(),
            volumes: vec![
                raw(0.1, "The Blood Price", Some("2008-01-01"), Some(2008), 1),
                raw(1.0, "The Daemon's Curse", Some("2005-01-01"), Some(2005), 51),
                raw(2.0, "Bloodstorm", Some("2005-01-01"), Some(2005), 24),
                raw(3.0, "Reaper of Souls", Some("2006-08-08"), Some(2006), 34),
                raw(4.0, "Warpsword", Some("2007-01-01"), Some(2007), 30),
            ],
            min_readers: Some(20),
            bundles: vec![bundle("The Chronicles of Malus Darkblade Volume One", &[1.0, 2.0, 3.0])],
        };
        let volumes = classify(&catalog, &unit.owned, &unit.elsewhere, &Shelf::new(&books), None, "2026-12-28", 100);
        // the second volume is not the first one, whatever their titles share
        assert_eq!(
            statuses(&volumes),
            vec![
                (0.1, VolumeStatus::Owned, Some(1)),
                (1.0, VolumeStatus::Owned, Some(2)),
                (2.0, VolumeStatus::Owned, Some(2)),
                (3.0, VolumeStatus::Owned, Some(2)),
                (4.0, VolumeStatus::Missing, None)
            ]
        );
    }

    #[test]
    fn an_omnibus_of_the_whole_series_among_the_authors_other_books() {
        let books = vec![
            book(1, "Rest Eternal", "Anthony Reynolds", Some("Knights of Bretonnia"), 2.1, None, "2010-01-01"),
            book(2, "Knights of Bretonnia: The Omnibus", "Anthony Reynolds", Some("Warhammer Chronicles"), 1.0, None, "2021-08-02"),
        ];
        let (series, _) = units(&books);
        let unit = series.iter().find(|u| u.series == "Knights of Bretonnia").unwrap();
        let volumes = vec![raw(1.0, "Knight Errant", Some("2008-01-01"), Some(2008), 5), raw(2.0, "Knight of the Realm", Some("2009-01-01"), Some(2009), 3)];
        // the source lists it, without numbers
        let listed = Catalog {
            source: "hardcover",
            name: "Knights of Bretonnia".into(),
            url: String::new(),
            volumes: volumes.clone(),
            min_readers: Some(20),
            bundles: vec![bundle("Knights Of Bretonnia: The Omnibus", &[])],
        };
        let found = classify(&listed, &unit.owned, &unit.elsewhere, &Shelf::new(&books), None, "2026-12-28", 100);
        assert_eq!(statuses(&found), vec![(1.0, VolumeStatus::Owned, Some(2)), (2.0, VolumeStatus::Owned, Some(2))]);
        // the source does not list it: its title names the list, and says "omnibus"
        let unlisted = Catalog { bundles: Vec::new(), ..listed };
        let found = classify(&unlisted, &unit.owned, &unit.elsewhere, &Shelf::new(&books), None, "2026-12-28", 100);
        assert_eq!(statuses(&found), vec![(1.0, VolumeStatus::Owned, Some(2)), (2.0, VolumeStatus::Owned, Some(2))]);
        // an omnibus of another series of the author's owns nothing here
        let other = vec![books[0].clone(), book(2, "Elves: The Omnibus", "Anthony Reynolds", Some("Warhammer Chronicles"), 1.0, None, "2020-04-07")];
        let (series, _) = units(&other);
        let unit = series.iter().find(|u| u.series == "Knights of Bretonnia").unwrap();
        let found = classify(&unlisted, &unit.owned, &unit.elsewhere, &Shelf::new(&other), None, "2026-12-28", 100);
        assert_eq!(statuses(&found), vec![(1.0, VolumeStatus::Missing, None), (2.0, VolumeStatus::Missing, None)]);
    }

    #[test]
    fn a_volume_is_not_the_omnibus_its_title_ends() {
        // "The Black Company" is the first volume, not "Chronicles of the Black Company" (1 to 3)
        let catalog = Catalog {
            source: "hardcover",
            name: "The Chronicles of the Black Company".into(),
            url: String::new(),
            volumes: vec![
                raw(1.0, "The Black Company", Some("1984-05-15"), Some(1984), 1647),
                raw(2.0, "Shadows Linger", Some("1984-10-01"), Some(1984), 465),
                raw(3.0, "The White Rose", Some("1985-04-01"), Some(1985), 433),
            ],
            min_readers: Some(20),
            bundles: vec![bundle("Chronicles of the Black Company", &[1.0, 2.0, 3.0]), bundle("The Black Company", &[1.0, 2.0, 3.0])],
        };
        let owned = vec![OwnedBook { id: 1, title: "The Black Company".into(), index: Some(1.0), year: Some(1984), authors: vec![] }];
        let volumes = classify(&catalog, &owned, &[], &Shelf::default(), None, "2026-12-28", 100);
        assert_eq!(statuses(&volumes), vec![(1.0, VolumeStatus::Owned, Some(1)), (2.0, VolumeStatus::Missing, None), (3.0, VolumeStatus::Missing, None)]);
        // the omnibus itself owns the three
        let owned = vec![OwnedBook { id: 2, title: "Chronicles of the Black Company".into(), index: None, year: Some(1986), authors: vec![] }];
        let volumes = classify(&catalog, &owned, &[], &Shelf::default(), None, "2026-12-28", 100);
        assert!(volumes.iter().all(|v| v.owned_book_id == Some(2)), "{volumes:?}");
    }

    #[test]
    fn results_matched_again_keep_what_an_omnibus_holds() {
        let volume = |position: f64, title: &str| Volume {
            position,
            title: title.into(),
            date: Some("2008-01-01".into()),
            year: Some(2008),
            url: None,
            status: VolumeStatus::Owned,
            owned_book_id: Some(2),
            first_seen: 50,
            extra: false,
            publisher: None,
            isbn: None,
            authors: Vec::new(),
            added_by: None,
            other_title: None,
        };
        let mut store = Store::default();
        store.units.insert(
            "s:Knights of Bretonnia".into(),
            UnitResult {
                key: "s:Knights of Bretonnia".into(),
                series: "Knights of Bretonnia".into(),
                cycle: None,
                status: UnitStatus::Ok,
                source: Some("hardcover".into()),
                source_name: Some("Knights of Bretonnia".into()),
                source_url: None,
                error: None,
                checked_at: 50,
                first_checked_at: 50,
                by_cycle: false,
                volumes: vec![volume(1.0, "Knight Errant"), volume(2.0, "Knight of the Realm")],
                bundles: vec![bundle("Knights Errant and Realm", &[1.0, 2.0])],
                second: None,
            },
        );
        let books = vec![
            book(1, "Rest Eternal", "Anthony Reynolds", Some("Knights of Bretonnia"), 2.1, None, "2010-01-01"),
            book(2, "Knights Errant and Realm", "Anthony Reynolds", Some("Warhammer Chronicles"), 1.0, None, "2021-08-02"),
        ];
        refresh(&mut store, &books, 1_796_000_000);
        let unit = &store.units["s:Knights of Bretonnia"];
        assert_eq!(statuses(&unit.volumes), vec![(1.0, VolumeStatus::Owned, Some(2)), (2.0, VolumeStatus::Owned, Some(2))]);
        // and what was kept by a version that knew no such book still reads
        let old: UnitResult = serde_json::from_str(
            r#"{"key":"s:S","series":"S","cycle":null,"status":"ok","source":null,"sourceName":null,"sourceUrl":null,"error":null,"checkedAt":1,"firstCheckedAt":1,"byCycle":false,"volumes":[]}"#,
        )
        .unwrap();
        assert!(old.bundles.is_empty());
    }

    #[test]
    fn refresh_follows_the_library_and_drops_saga_cycles() {
        let catalog_volume = |position: f64, title: &str, year: i32, status: VolumeStatus| Volume {
            position,
            title: title.into(),
            date: Some(format!("{year}-06-01")),
            year: Some(year),
            url: None,
            status,
            owned_book_id: None,
            first_seen: 50,
            extra: false,
            publisher: None,
            isbn: None,
            authors: Vec::new(),
            added_by: None,
            other_title: None,
        };
        let result = |key: &str, series: &str, cycle: Option<&str>, by_cycle: bool, volumes: Vec<Volume>| UnitResult {
            key: key.into(),
            series: series.into(),
            cycle: cycle.map(str::to_string),
            status: if volumes.is_empty() { UnitStatus::NotFound } else { UnitStatus::Ok },
            source: Some("hardcover".into()),
            source_name: Some(series.into()),
            source_url: None,
            error: None,
            checked_at: 50,
            first_checked_at: 50,
            by_cycle,
            volumes,
            bundles: Vec::new(),
            second: None,
        };
        let mut store = Store::default();
        for unit in [
            result(
                "s:Sword of Truth",
                "Sword of Truth",
                None,
                false,
                vec![catalog_volume(1.0, "Wizard's First Rule", 1994, VolumeStatus::Missing), catalog_volume(2.0, "Stone of Tears", 1995, VolumeStatus::Missing)],
            ),
            result("s:The Druidhome Trilogy", "The Druidhome Trilogy", None, true, vec![]),
            result(
                &cycle_key("The Druidhome Trilogy", "Forgotten Realms"),
                "The Druidhome Trilogy",
                Some("Forgotten Realms"),
                false,
                vec![catalog_volume(1.0, "Waterdeep and the North", 1987, VolumeStatus::Missing)],
            ),
        ] {
            store.units.insert(unit.key.clone(), unit);
        }
        let books = vec![
            // Added after the check.
            book(1969, "Wizard's First Rule", "Terry Goodkind", Some("Sword of Truth"), 1.0, None, "1994-08-15"),
            book(1, "Prophet of Moonshae", "Douglas Niles", Some("The Druidhome Trilogy"), 1.0, Some(("Forgotten Realms", 32.0)), "1992-01-01"),
            book(2, "Whisper of Waves", "Philip Athans", Some("The Watercourse Trilogy"), 1.0, Some(("Forgotten Realms", 173.0)), "2005-01-01"),
        ];
        refresh(&mut store, &books, 1_796_000_000);
        let sword = &store.units["s:Sword of Truth"];
        assert_eq!(sword.volumes.iter().map(|v| v.status).collect::<Vec<_>>(), vec![VolumeStatus::Owned, VolumeStatus::Missing]);
        assert_eq!(sword.volumes[0].owned_book_id, Some(1969));
        assert_eq!(sword.volumes[1].first_seen, 50);
        assert!(!store.units.contains_key(&cycle_key("The Druidhome Trilogy", "Forgotten Realms")));
        assert!(!store.units["s:The Druidhome Trilogy"].by_cycle);
    }

    #[test]
    fn compares_authors_by_last_name() {
        assert_eq!(surname("Ursula K. le Guin"), "guin");
        assert_eq!(surname("Le Guin, Ursula"), "guin");
        assert_eq!(surname("Thompson, Paul"), "thompson");
        assert!(shares_author(&["R.A. Salvatore".into()], &["R. A. Salvatore".into()]));
        assert!(shares_author(&["David Gemmell".into()], &["David Gemmel".into()]));
        assert!(!shares_author(&["Paul S. Kemp".into()], &["Ed Greenwood".into()]));
    }
}
