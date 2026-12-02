//! A book's card: `book.json` in the book's folder. It holds everything Armarius knows about the
//! book, in a form a person can read and another program can use.
//!
//! Fields this version does not know are kept as they are when a card is rewritten, so that a
//! card written by a newer version on another device loses nothing here.

use crate::durable;
pub use crate::durable::tmp_path;
use crate::error::{AppError, AppResult};
use crate::sorting::Message;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const CARD_FILE: &str = "book.json";
pub const COVER_FILE: &str = "cover.jpg";
pub const HISTORY_DIR: &str = "history";
pub const EXTRAS_DIR: &str = "extras";
pub const CARD_FORMAT: u32 = 1;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SeriesRef {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<f64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BookFile {
    pub name: String,
    /// EPUB, PDF… in upper case.
    pub format: String,
    pub size: u64,
    /// SHA-256 of the file: tells whether a file is already in the library, or was damaged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    /// Set when Armarius made this file from another of the book's files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub converted: Option<Converted>,
}

/// What a file Armarius converted was made from, and how.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Converted {
    /// The format it was made from ("EPUB").
    pub from: String,
    /// SHA-256 of the file it was made from: when that file changes, this one is out of date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_sha256: Option<String>,
    /// The program that made it ("calibre 9.19.0").
    pub engine: String,
    /// When (ISO).
    pub date: String,
}

/// The calibre library a book was copied from.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CalibreOrigin {
    pub id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Origin {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calibre: Option<CalibreOrigin>,
}

/// Where the reader of a book is in it.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Reading {
    /// "reading" or "read".
    pub status: String,
    /// Part read, 0 to 100, as an e-reader last said.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub percent: Option<u8>,
    /// When it was last read (ISO).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    /// Who said so: an e-reader's name; absent when the user did.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Card {
    /// Version of this file's layout.
    pub format: u32,
    /// The book's identity, the same on every device. Folder and file names are only for people.
    pub id: String,
    pub title: String,
    /// Sorting key ("White Dragon, The"); worked out from the title when absent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sort_title: Option<String>,
    pub authors: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author_sort: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub series: Option<SeriesRef>,
    /// A cycle inside a large saga.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cycle: Option<SeriesRef>,
    pub tags: Vec<String>,
    /// ISO 639 codes, as calibre writes them ("eng", "fra").
    pub languages: Vec<String>,
    /// First publication, `YYYY-MM-DD`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub published: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub publisher: Option<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub identifiers: BTreeMap<String, String>,
    /// The summary, as HTML.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Stars, from 0.5 to 5.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rating: Option<f64>,
    /// When the book entered the library.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub added: Option<String>,
    pub files: Vec<BookFile>,
    /// The cover's file name in the book's folder.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    /// Field → where its value comes from, when Armarius set it.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub sources: BTreeMap<String, Vec<Message>>,
    /// Field → when it was last changed. Lets two versions of a card be merged field by field.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub changed: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin: Option<Origin>,
    /// When the user last validated this book's details in "To organize"; absent for a book
    /// never gone through.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub organized: Option<String>,
    /// Whether the book is being read or was read, and how that is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reading: Option<Reading>,
    /// Anything else found in the file.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Card {
    pub fn calibre_id(&self) -> Option<i64> {
        self.origin.as_ref()?.calibre.as_ref().map(|c| c.id)
    }

    /// The first language, for the rules that depend on it (articles in sorting keys).
    pub fn language(&self) -> &str {
        self.languages.first().map(String::as_str).unwrap_or("")
    }

    pub fn read(dir: &Path) -> AppResult<Card> {
        let path = dir.join(CARD_FILE);
        let bytes = fs::read(&path).map_err(|e| AppError::new("badCard", format!("{}: {e}", path.display())))?;
        let card: Card = serde_json::from_slice(&bytes).map_err(|e| AppError::new("badCard", format!("{}: {e}", path.display())))?;
        if card.id.is_empty() {
            return Err(AppError::new("badCard", format!("{}: no id", path.display())));
        }
        if card.format > CARD_FORMAT {
            return Err(AppError::new("newerLibrary", path.display()));
        }
        Ok(card)
    }

    /// Writes the card through a temporary file, forced onto the disk before it takes the card's
    /// name: a half-written card is never left behind, even by a power cut.
    pub fn write(&self, dir: &Path) -> AppResult<()> {
        write_json(&dir.join(CARD_FILE), self)
    }
}

/// Writes a value as JSON, on the disk before it takes its name (see [`crate::durable`]).
pub fn write_json<T: Serialize>(path: &Path, value: &T) -> AppResult<()> {
    let mut text = serde_json::to_string_pretty(value).map_err(|e| AppError::new("internal", e))?;
    text.push('\n');
    durable::write(path, text.as_bytes())?;
    Ok(())
}

// ---------------------------------------------------------------- History

/// A version of the card (and of the cover, when it changed) kept before a change.
#[derive(Clone, Debug, PartialEq)]
pub struct HistoryEntry {
    pub stamp: String,
    pub card: PathBuf,
    pub cover: Option<PathBuf>,
}

/// Keeps the current card in `history/` before it is changed, and the current cover too when
/// `with_cover` says it is about to be replaced. Returns the entry's stamp.
pub fn backup(dir: &Path, now: i64, with_cover: bool) -> AppResult<String> {
    let history = dir.join(HISTORY_DIR);
    fs::create_dir_all(&history)?;
    let base = stamp(now);
    let mut name = base.clone();
    let mut n = 2;
    while history.join(format!("{name}-book.json")).exists() {
        name = format!("{base}-{n}");
        n += 1;
    }
    // what is kept must be on the disk before the card and the cover it was copied from are replaced
    durable::write(&history.join(format!("{name}-book.json")), &fs::read(dir.join(CARD_FILE))?)?;
    let cover = dir.join(COVER_FILE);
    if with_cover && cover.is_file() {
        durable::write(&history.join(format!("{name}-cover.jpg")), &fs::read(&cover)?)?;
    }
    Ok(name)
}

/// The versions kept for a book, oldest first.
pub fn history(dir: &Path) -> Vec<HistoryEntry> {
    let folder = dir.join(HISTORY_DIR);
    let Ok(entries) = fs::read_dir(&folder) else { return vec![] };
    let mut out: Vec<HistoryEntry> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let stamp = name.strip_suffix("-book.json")?.to_string();
            let cover = folder.join(format!("{stamp}-cover.jpg"));
            Some(HistoryEntry { card: e.path(), cover: cover.is_file().then_some(cover), stamp })
        })
        .collect();
    out.sort_by(|a, b| a.stamp.cmp(&b.stamp));
    out
}

// ---------------------------------------------------------------- Dates

/// Days since 1970-01-01 → (year, month, day).
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

/// (year, month, day) → days since 1970-01-01.
fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// A date as calibre stores it (`1987-10-31 23:00:00+00:00`) → the day it means (`1987-11-01`).
/// calibre writes a date typed by the user as midnight in their time zone, which in UTC is the
/// evening before for everyone east of Greenwich: an evening hour means the next day.
pub fn calibre_date(raw: &str) -> Option<String> {
    let num = |range: std::ops::Range<usize>| raw.get(range).and_then(|t| t.parse::<i64>().ok());
    let (y, m, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let hour = num(11..13).unwrap_or(0);
    let (y, m, d) = if hour > 12 { civil(days(y, m, d) + 1) } else { (y, m, d) };
    Some(format!("{y:04}-{m:02}-{d:02}"))
}

/// Seconds since 1970 → `2026-11-23T10:15:00Z`.
pub fn iso(secs: i64) -> String {
    let (y, m, d) = civil(secs.div_euclid(86_400));
    let t = secs.rem_euclid(86_400);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", t / 3600, t % 3600 / 60, t % 60)
}

/// Seconds since 1970 → `20261123T101500Z`, for file names.
pub fn stamp(secs: i64) -> String {
    iso(secs).replace(['-', ':'], "")
}

// ---------------------------------------------------------------- Sorting keys

const ARTICLES: [(&str, &[&str]); 7] = [
    ("eng", &["the ", "a ", "an "]),
    ("fra", &["le ", "la ", "les ", "l'", "l\u{2019}", "un ", "une ", "des "]),
    ("spa", &["el ", "la ", "lo ", "los ", "las ", "un ", "una ", "unos ", "unas "]),
    ("deu", &["der ", "die ", "das ", "den ", "dem ", "des ", "ein ", "eine ", "einen ", "einem ", "eines "]),
    ("ita", &["il ", "lo ", "la ", "gli ", "le ", "l'", "l\u{2019}", "un ", "uno ", "una ", "un'", "un\u{2019}", "i "]),
    ("por", &["o ", "a ", "os ", "as ", "um ", "uma ", "uns ", "umas "]),
    ("nld", &["de ", "het ", "een "]),
];

/// "The White Dragon" → "White Dragon, The", with the articles of the book's language.
pub fn title_sort(title: &str, language: &str) -> String {
    let title = title.trim();
    let lang = match language {
        "fre" => "fra",
        "ger" => "deu",
        "dut" => "nld",
        "" => "eng",
        other => other,
    };
    let Some((_, articles)) = ARTICLES.iter().find(|(code, _)| *code == lang) else {
        return title.to_string();
    };
    let lower = title.to_lowercase();
    for article in *articles {
        if lower.starts_with(article) && title.is_char_boundary(article.len()) {
            let (head, rest) = title.split_at(article.len());
            let rest = rest.trim();
            if rest.is_empty() {
                break;
            }
            return format!("{rest}, {}", head.trim());
        }
    }
    title.to_string()
}

const NAME_PREFIXES: [&str; 5] = ["mr", "mrs", "ms", "dr", "prof"];
const NAME_SUFFIXES: [&str; 13] = ["jr", "sr", "inc", "ph.d", "phd", "md", "m.d", "i", "ii", "iii", "iv", "junior", "senior"];

/// "Terry Pratchett" → "Pratchett, Terry" (calibre's default rule).
fn one_author_sort(author: &str) -> String {
    if author.contains(',') {
        return author.to_string();
    }
    let bare = |t: &str| t.trim_end_matches('.').to_lowercase();
    let mut tokens: Vec<&str> = author.split_whitespace().collect();
    if tokens.len() < 2 {
        return author.to_string();
    }
    while tokens.first().is_some_and(|t| NAME_PREFIXES.contains(&bare(t).as_str())) {
        tokens.remove(0);
    }
    if tokens.is_empty() {
        return author.to_string();
    }
    let mut suffix: Vec<&str> = Vec::new();
    while tokens.len() > 1 && tokens.last().is_some_and(|t| NAME_SUFFIXES.contains(&bare(t).as_str())) {
        suffix.insert(0, tokens.pop().expect("token"));
    }
    let last = tokens.pop().expect("token");
    let mut out = if tokens.is_empty() { last.to_string() } else { format!("{last}, {}", tokens.join(" ")) };
    if !suffix.is_empty() {
        out.push(' ');
        out.push_str(&suffix.join(" "));
    }
    out
}

pub fn author_sort(authors: &[String]) -> String {
    authors.iter().map(|a| one_author_sort(a)).collect::<Vec<_>>().join(" & ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_dates() {
        assert_eq!(iso(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso(1_795_429_800), "2026-11-23T10:30:00Z");
        assert_eq!(iso(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(stamp(1_795_429_800), "20261123T103000Z");
        assert_eq!(calibre_date("1987-10-31 23:00:00+00:00").as_deref(), Some("1987-11-01"));
        assert_eq!(calibre_date("1986-12-31T22:00:00+00:00").as_deref(), Some("1987-01-01"));
        assert_eq!(calibre_date("1987-11-15T12:00:00+00:00").as_deref(), Some("1987-11-15"));
        assert_eq!(calibre_date("2024-02-28 16:00:00+00:00").as_deref(), Some("2024-02-29"));
        assert_eq!(calibre_date("1987-11-01").as_deref(), Some("1987-11-01"));
        assert_eq!(calibre_date("soon"), None);
    }

    #[test]
    fn makes_sorting_keys() {
        assert_eq!(title_sort("The White Dragon", "eng"), "White Dragon, The");
        assert_eq!(title_sort("A Game of Thrones", ""), "Game of Thrones, A");
        assert_eq!(title_sort("Les Annales du Disque-monde", "fra"), "Annales du Disque-monde, Les");
        assert_eq!(title_sort("L'Assassin royal", "fra"), "Assassin royal, L'");
        assert_eq!(title_sort("The", "eng"), "The");
        assert_eq!(title_sort("Theatre", "eng"), "Theatre");
        assert_eq!(title_sort("Die Stadt", "jpn"), "Die Stadt");
        assert_eq!(author_sort(&["Terry Pratchett".into(), "Neil Gaiman".into()]), "Pratchett, Terry & Gaiman, Neil");
        assert_eq!(author_sort(&["Dr. Martin Luther King Jr.".into()]), "King, Martin Luther Jr.");
        assert_eq!(author_sort(&["Homer".into()]), "Homer");
        assert_eq!(author_sort(&["Le Guin, Ursula K.".into()]), "Le Guin, Ursula K.");
    }

    #[test]
    fn keeps_unknown_fields_and_history() {
        let dir = std::env::temp_dir().join(format!("armarius-card-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(CARD_FILE), r#"{"format": 1, "id": "abc", "title": "Mort", "futureField": {"x": 1}}"#).unwrap();
        let mut card = Card::read(&dir).unwrap();
        assert_eq!(card.title, "Mort");
        fs::write(dir.join(COVER_FILE), b"old cover").unwrap();
        let first = backup(&dir, 1_795_429_800, true).unwrap();
        let second = backup(&dir, 1_795_429_800, false).unwrap();
        assert_eq!((first.as_str(), second.as_str()), ("20261123T103000Z", "20261123T103000Z-2"));
        card.title = "Mort (new)".into();
        card.write(&dir).unwrap();
        let text = fs::read_to_string(dir.join(CARD_FILE)).unwrap();
        assert!(text.contains("\"futureField\"") && text.contains("Mort (new)"));
        let entries = history(&dir);
        assert_eq!(entries.len(), 2);
        assert!(entries[0].cover.is_some() && entries[1].cover.is_none());
        // a card from a newer version is refused rather than rewritten
        fs::write(dir.join(CARD_FILE), r#"{"format": 99, "id": "abc", "title": "Mort"}"#).unwrap();
        assert_eq!(Card::read(&dir).unwrap_err().code, "newerLibrary");
        let _ = fs::remove_dir_all(&dir);
    }
}
