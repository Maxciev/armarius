//! Release watch: for every series in the library, the volumes that exist, which
//! ones the user owns, which ones are missing and which ones are coming.
//!
//! Large sagas tracked by cycle (a calibre custom series column such as #cycle) are
//! checked cycle by cycle when the saga as a whole would drown the real gaps.

pub mod hardcover;
pub mod http;
pub mod wikidata;

use crate::calibre::Book;
use crate::error::{AppError, AppResult};
use crate::settings::{self, Settings};
use crate::titles::{norm, omnibus, same_work, Omnibus};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const DAY: u64 = 24 * 3600;
/// A saga is checked cycle by cycle when its catalog lists this many unowned volumes or more.
const FLOOD_MISSING: usize = 25;

// ---------------------------------------------------------------- Types

/// A book the user owns, as seen by the watch.
#[derive(Clone, Debug)]
pub struct OwnedBook {
    pub id: i64,
    pub title: String,
    /// Position in this series (or cycle).
    pub index: Option<f64>,
    pub year: Option<i32>,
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
}

pub struct Catalog {
    pub source: &'static str,
    pub name: String,
    pub url: String,
    pub volumes: Vec<RawVolume>,
    /// Released volumes with fewer readers than this are left out (little-known editions).
    pub min_readers: Option<i64>,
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

fn is_upcoming(volume: &RawVolume, today: &str) -> bool {
    if volume.title.to_lowercase().starts_with("untitled") {
        return true;
    }
    match (&volume.date, volume.year) {
        (Some(date), _) if date.len() >= 10 => date.as_str() > today,
        (_, Some(year)) => year > today[..4].parse::<i32>().unwrap_or(0),
        _ => false,
    }
}

// ---------------------------------------------------------------- Units

fn year_of(book: &Book) -> Option<i32> {
    book.pubdate.as_deref().and_then(|d| d.get(..4)).and_then(|y| y.parse().ok())
}

fn main_authors(books: &[&Book]) -> Vec<String> {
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

fn main_language(books: &[&Book]) -> String {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for book in books {
        if let Some(code) = book.languages.first() {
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

fn as_owned(book: &Book, index: Option<f64>) -> OwnedBook {
    OwnedBook { id: book.id, title: book.title.clone(), index, year: year_of(book) }
}

/// One unit per series, plus one per cycle (used only when the saga is too large).
pub fn units(books: &[Book]) -> (Vec<WatchUnit>, HashMap<String, Vec<WatchUnit>>) {
    let mut by_series: BTreeMap<&str, Vec<&Book>> = BTreeMap::new();
    let mut by_author: HashMap<&str, Vec<&Book>> = HashMap::new();
    for book in books {
        if let Some(series) = &book.series {
            by_series.entry(series.as_str()).or_default().push(book);
        }
        for author in &book.authors {
            by_author.entry(author.as_str()).or_default().push(book);
        }
    }
    // The other books of the main authors, outside the given books.
    let elsewhere = |authors: &[String], inside: &[&Book]| -> Vec<OwnedBook> {
        let inside: HashSet<i64> = inside.iter().map(|b| b.id).collect();
        let mut seen = HashSet::new();
        authors
            .iter()
            .flat_map(|a| by_author.get(a.as_str()).cloned().unwrap_or_default())
            .filter(|b| !inside.contains(&b.id) && seen.insert(b.id))
            .map(|b| as_owned(b, None))
            .collect()
    };
    let mut series_units = Vec::new();
    let mut cycles: HashMap<String, Vec<WatchUnit>> = HashMap::new();
    for (series, list) in by_series {
        let owned = list.iter().map(|b| as_owned(b, Some(b.series_index))).collect();
        let authors = main_authors(&list);
        series_units.push(WatchUnit {
            key: series_key(series),
            series: series.to_string(),
            cycle: None,
            elsewhere: elsewhere(&authors, &list),
            authors,
            language: main_language(&list),
            owned,
        });
        let mut by_cycle: BTreeMap<&str, Vec<&Book>> = BTreeMap::new();
        for book in &list {
            if let Some(cycle) = book.custom_series.first() {
                by_cycle.entry(cycle.value.as_str()).or_default().push(book);
            }
        }
        let cycle_units = by_cycle
            .into_iter()
            .map(|(cycle, cbooks)| {
                let authors = main_authors(&cbooks);
                WatchUnit {
                    key: cycle_key(series, cycle),
                    series: series.to_string(),
                    cycle: Some(cycle.to_string()),
                    elsewhere: elsewhere(&authors, &cbooks),
                    authors,
                    language: main_language(&cbooks),
                    owned: cbooks.iter().map(|b| as_owned(b, b.custom_series.first().and_then(|c| c.index))).collect(),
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
fn owned_match<'a>(volume: &RawVolume, owned: &'a [OwnedBook], elsewhere: &'a [OwnedBook], by_title_only: &HashSet<i64>) -> Option<&'a OwnedBook> {
    owned
        .iter()
        .find(|o| same_work(&volume.title, &o.title))
        .or_else(|| {
            owned.iter().find(|o| {
                !by_title_only.contains(&o.id)
                    && o.index.map(|i| (i - volume.position).abs() < 1e-6).unwrap_or(false)
                    && matches!((o.year, volume.year), (Some(a), Some(b)) if (a - b).abs() <= 1)
            })
        })
        .or_else(|| elsewhere.iter().find(|o| same_work(&volume.title, &o.title)))
}

/// The volumes a book holding several of them holds: (book, first number, last number).
/// A whole-series book holds every number up to the last volume out by its own date (a
/// volume's listed year may be a later reprint's).
fn omnibus_spans<'a>(owned: &'a [OwnedBook], catalog: &Catalog) -> Vec<(&'a OwnedBook, f64, f64)> {
    owned
        .iter()
        .filter_map(|book| match omnibus(&book.title)? {
            Omnibus::Range(from, to) => Some((book, from, to)),
            Omnibus::Whole => {
                let last = catalog
                    .volumes
                    .iter()
                    .filter(|v| match (book.year, v.year) {
                        (Some(book_year), Some(year)) => year <= book_year,
                        _ => true,
                    })
                    .map(|v| v.position)
                    .fold(f64::NAN, f64::max);
                (!last.is_nan()).then_some((book, 0.0, last))
            }
        })
        .collect()
}

/// The owned book holding several volumes that holds this one; side volumes (novellas at
/// 2.5…) are not counted in.
fn omnibus_holding<'a>(volume: &RawVolume, spans: &[(&'a OwnedBook, f64, f64)]) -> Option<&'a OwnedBook> {
    if volume.position.fract().abs() > 1e-6 {
        return None;
    }
    spans
        .iter()
        .find(|(_, from, to)| volume.position >= *from - 1e-6 && volume.position <= *to + 1e-6)
        .map(|(book, _, _)| *book)
}

pub fn classify(catalog: &Catalog, owned: &[OwnedBook], elsewhere: &[OwnedBook], previous: Option<&UnitResult>, today: &str, now: u64) -> Vec<Volume> {
    let seen: HashMap<String, u64> = previous
        .map(|p| p.volumes.iter().map(|v| (norm(&v.title), v.first_seen)).collect())
        .unwrap_or_default();
    let current_year: i32 = today[..4].parse().unwrap_or(0);
    // Split editions ("The Way of Kings, Part 1" at 1.1) when the whole work is listed at
    // the same whole number. A real volume called "Part 1" at its own number is kept.
    let whole_titles: HashSet<(String, i64)> = catalog.volumes.iter().map(|v| (norm(&v.title), v.position.floor() as i64)).collect();
    let omnibuses = omnibus_spans(owned, catalog);
    // The books found by title tell whether the user numbers the series as the source does.
    // When they mostly disagree (story order against publication order), a number says nothing.
    let (mut named, mut same_number) = (0, 0);
    let mut by_title_only: HashSet<i64> = HashSet::new();
    for o in owned {
        if omnibuses.iter().any(|(b, _, _)| b.id == o.id) {
            by_title_only.insert(o.id);
        } else if let Some(v) = catalog.volumes.iter().find(|v| same_work(&v.title, &o.title)) {
            by_title_only.insert(o.id);
            if let Some(index) = o.index {
                named += 1;
                same_number += usize::from((index - v.position).abs() < 1e-6);
            }
        }
    }
    if named > 0 && same_number * 2 < named {
        by_title_only.extend(owned.iter().map(|o| o.id));
    }
    let mut volumes: Vec<Volume> = Vec::new();
    for raw in &catalog.volumes {
        let split = crate::titles::split_edition_base(&raw.title)
            .map(|base| whole_titles.contains(&(base, raw.position.floor() as i64)))
            .unwrap_or(false);
        if split {
            continue;
        }
        let upcoming = is_upcoming(raw, today);
        // A book holding several volumes stands for each of them (even one few readers list).
        let owned_book = owned_match(raw, owned, elsewhere, &by_title_only).or_else(|| (!upcoming).then(|| omnibus_holding(raw, &omnibuses)).flatten());
        let status = match (owned_book, upcoming) {
            (Some(_), _) => VolumeStatus::Owned,
            (None, true) => VolumeStatus::Upcoming,
            (None, false) => VolumeStatus::Missing,
        };
        // Little-known editions are left out, unless the book is new or announced.
        if status == VolumeStatus::Missing
            && let (Some(min), Some(readers)) = (catalog.min_readers, raw.readers) {
                let recent = raw.year.map(|y| y >= current_year - 1).unwrap_or(false);
                if readers < min && !recent {
                    continue;
                }
            }
        volumes.push(Volume {
            position: raw.position,
            title: raw.title.clone(),
            date: raw.date.clone(),
            year: raw.year,
            url: raw.url.clone(),
            status,
            owned_book_id: owned_book.map(|o| o.id),
            first_seen: seen.get(&norm(&raw.title)).copied().unwrap_or(now),
            extra: raw.position.fract().abs() > 1e-6,
            publisher: raw.publisher.clone(),
            isbn: raw.isbn.clone(),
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
        if omnibuses.iter().any(|(b, _, _)| b.id == book) {
            continue;
        }
        let rank = |v: &Volume| {
            let at_index = owned_index.get(&book).copied().flatten().map(|ix| (ix - v.position).abs() < 1e-6).unwrap_or(false);
            (!at_index, v.extra)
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
    volumes.into_iter().zip(keep).filter_map(|(v, k)| k.then_some(v)).collect()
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
    // results kept by an earlier version may hold something that is not a date
    for unit in store.units.values_mut() {
        for volume in &mut unit.volumes {
            volume.date = clean_date(volume.date.take());
        }
    }
    store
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
const FRANCHISE_PREFIXES: &[&str] = &[
    "warhammer 40k ",
    "warhammer 40,000 ",
    "warhammer ",
    "star wars ",
    "forgotten realms ",
    "dungeons & dragons ",
    "dragonlance ",
    "star trek ",
];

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
    names
}

fn check_unit(http: &http::Http, token: Option<&str>, unit: &WatchUnit, previous: Option<&UnitResult>, now: u64) -> AppResult<UnitResult> {
    let query = unit.cycle.as_deref().unwrap_or(&unit.series);
    let mut catalog = None;
    if let Some(token) = token {
        for name in search_names(query) {
            catalog = hardcover::find(http, token, &name, &unit.authors, &unit.owned)?;
            if catalog.is_some() {
                break;
            }
        }
    }
    if catalog.is_none() {
        catalog = wikidata::find(http, query, &unit.language, &unit.owned)?;
    }
    let today = ymd(now);
    let first_checked_at = previous.map(|p| p.first_checked_at).unwrap_or(now);
    Ok(match catalog {
        Some(catalog) => UnitResult {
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
            volumes: classify(&catalog, &unit.owned, &unit.elsewhere, previous, &today, now),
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
        },
    })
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
    });
    result.status = UnitStatus::Error;
    result.error = Some(error.to_string());
    result
}

/// Checks the series that are due (or all of them with `force`, or only those named in `only`).
pub fn run<F>(data: &Path, books: &[Book], settings: &Settings, force: bool, only: Option<HashSet<String>>, cancel: &AtomicBool, emit: F) -> AppResult<RunSummary>
where
    F: Fn(Event),
{
    let mut token = settings::hardcover_token(settings);
    let interval = settings.watch_frequency.interval();
    let mut store = load(data);
    let (series_units, cycles) = units(books);
    let started_at = now();
    let mut summary = RunSummary { started_at, ..Default::default() };

    // Forget series that are no longer in the library.
    let live: HashSet<String> = series_units
        .iter()
        .map(|u| u.key.clone())
        .chain(cycles.values().flatten().map(|u| u.key.clone()))
        .collect();
    store.units.retain(|key, _| live.contains(key));

    let selected = |unit: &WatchUnit| only.as_ref().map(|names| names.contains(&unit.series)).unwrap_or(true);
    let forced = force || only.is_some();
    let mut queue: Vec<WatchUnit> = series_units
        .into_iter()
        .filter(|u| selected(u))
        .filter(|u| {
            // A saga already followed by cycle: its cycles are what is due.
            let previous = store.units.get(&u.key);
            if previous.map(|p| p.by_cycle).unwrap_or(false) && !forced {
                cycles.get(&u.key).map(|cs| cs.iter().any(|c| is_due(store.units.get(&c.key), interval, now(), false))).unwrap_or(false)
                    || is_due(previous, interval.map(|i| i * 4), now(), false)
            } else {
                is_due(previous, interval, now(), forced)
            }
        })
        .collect();
    let http = http::Http::new();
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
        let mut result = match check_unit(&http, token.as_deref(), &unit, previous.as_ref(), at) {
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
        if unit.cycle.is_none() && result.status != UnitStatus::Error
            && let Some(cycle_units) = cycles.get(&unit.key) {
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
            }
        if result.status == UnitStatus::NotFound {
            summary.not_found += 1;
        }
        summary.checked += 1;
        done += 1;
        store.units.insert(unit.key.clone(), result.clone());
        save(data, &store)?;
        emit(Event::Unit { unit: result });
    }
    summary.finished_at = now();
    store.last_run = Some(summary.clone());
    save(data, &store)?;
    emit(Event::Progress { done, total, current: String::new() });
    emit(Event::Done { summary: summary.clone() });
    Ok(summary)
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
        };
        let owned = vec![
            OwnedBook { id: 1, title: "The Colour of Magic".into(), index: Some(1.0), year: Some(1983) },
            // A translated title is recognized by its position and year.
            OwnedBook { id: 4, title: "Mortimer".into(), index: Some(4.0), year: Some(1987) },
        ];
        let volumes = classify(&catalog, &owned, &[], None, "2026-11-22", 100);
        let status: Vec<(f64, VolumeStatus)> = volumes.iter().map(|v| (v.position, v.status)).collect();
        assert_eq!(
            status,
            vec![(1.0, VolumeStatus::Owned), (4.0, VolumeStatus::Owned), (41.0, VolumeStatus::Missing), (42.0, VolumeStatus::Upcoming)]
        );
        assert_eq!(volumes[1].owned_book_id, Some(4));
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
        };
        let owned = vec![
            // Not in the list, and its own number 6 is the source's 6: still not "Imaginary Friends".
            OwnedBook { id: 6, title: "Genesis of Shannara 3_Gypsy Morph [6]".into(), index: Some(6.0), year: Some(2010) },
            OwnedBook { id: 17, title: "Voyage of Jerle Shannara 3_Morgawr [17]".into(), index: Some(17.0), year: Some(2002) },
        ];
        let volumes = classify(&catalog, &owned, &[], None, "2026-11-28", 100);
        let summary: Vec<(f64, VolumeStatus, Option<i64>)> = volumes.iter().map(|v| (v.position, v.status, v.owned_book_id)).collect();
        assert_eq!(
            summary,
            vec![
                (6.0, VolumeStatus::Missing, None),
                (14.0, VolumeStatus::Owned, Some(17)),
                (17.0, VolumeStatus::Missing, None),
                (21.0, VolumeStatus::Missing, None),
            ]
        );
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
        };
        let owned = vec![OwnedBook { id: 717, title: "The Malazan Empire [Complete Malazan Book Of The Fallen Series]".into(), index: Some(1.0), year: Some(2013) }];
        let volumes = classify(&catalog, &owned, &[], None, "2026-11-28", 100);
        let summary: Vec<(f64, VolumeStatus)> = volumes.iter().map(|v| (v.position, v.status)).collect();
        assert_eq!(
            summary,
            vec![
                (1.0, VolumeStatus::Owned),
                (1.5, VolumeStatus::Missing),
                (2.0, VolumeStatus::Owned),
                (5.0, VolumeStatus::Owned),
                (10.0, VolumeStatus::Owned),
                (11.0, VolumeStatus::Missing)
            ]
        );

        let ranged = vec![OwnedBook { id: 5, title: "Malazan: Books 1-2".into(), index: Some(1.0), year: Some(2013) }];
        let volumes = classify(&catalog, &ranged, &[], None, "2026-11-28", 100);
        let owned_positions: Vec<f64> = volumes.iter().filter(|v| v.status == VolumeStatus::Owned).map(|v| v.position).collect();
        assert_eq!(owned_positions, vec![1.0, 2.0]);
    }

    #[test]
    fn keeps_first_seen_dates() {
        let catalog = Catalog {
            source: "wikidata",
            name: "S".into(),
            url: String::new(),
            volumes: vec![raw(1.0, "Book One", Some("2030-01-01"), Some(2030), 0)],
            min_readers: None,
        };
        let first = classify(&catalog, &[], &[], None, "2026-11-22", 100);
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
        };
        let second = classify(&catalog, &[], &[], Some(&previous), "2026-11-23", 200);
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
        });
        assert!(is_due(Some(&previous), week, 1000 + 2 * DAY, false));
    }

    #[test]
    fn simplifies_series_names_for_search() {
        assert_eq!(search_names("Warhammer 40k Ciaphas Cain"), vec!["Warhammer 40k Ciaphas Cain", "Ciaphas Cain"]);
        assert_eq!(search_names("Darksun series"), vec!["Darksun series", "Darksun"]);
        assert_eq!(search_names("Discworld"), vec!["Discworld"]);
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
        };
        let owned = vec![OwnedBook { id: 11, title: "The Way of Kings".into(), index: Some(1.0), year: Some(2010) }];
        let elsewhere = vec![OwnedBook { id: 99, title: "Elsecaller".into(), index: None, year: Some(2025) }];
        let volumes = classify(&catalog, &owned, &elsewhere, None, "2026-11-22", 100);
        let summary: Vec<(f64, VolumeStatus, bool)> = volumes.iter().map(|v| (v.position, v.status, v.extra)).collect();
        assert_eq!(
            summary,
            vec![
                (0.1, VolumeStatus::Missing, true),
                (1.0, VolumeStatus::Owned, false),
                (2.5, VolumeStatus::Missing, true),
                (2.6, VolumeStatus::Owned, true),
            ]
        );
    }
}
