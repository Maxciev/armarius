//! What the sources found for one book ("evidence"), as collected before arbitration.
//!
//! The shape follows the candidate files of the reference Python scripts (`cand/<id>.json`), so
//! batches prepared by those scripts can be read as they are. Every source is lenient: a source
//! that failed (`{"error": …}`) or has an unexpected shape reads as empty instead of failing the book.

use serde::Deserialize;
use serde::de::{DeserializeOwned, Deserializer};
use serde_json::Value;
use std::collections::BTreeMap;

/// Reads a field and falls back to its default when the value has another shape.
fn lenient<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned + Default,
{
    let v = Value::deserialize(d)?;
    Ok(serde_json::from_value(v).unwrap_or_default())
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Evidence {
    pub id: i64,
    pub current: Current,
    #[serde(deserialize_with = "lenient")]
    pub isfdb: Vec<IsfdbEntry>,
    #[serde(deserialize_with = "lenient")]
    pub apple: Vec<AppleEntry>,
    #[serde(deserialize_with = "lenient")]
    pub ol: Option<OpenLibrary>,
    #[serde(deserialize_with = "lenient")]
    pub file: Option<FileInfo>,
    #[serde(deserialize_with = "lenient")]
    pub calibre_fetch: Option<CalibreFetch>,
    #[serde(deserialize_with = "lenient")]
    pub title_variants: Option<TitleVariants>,
    #[serde(deserialize_with = "lenient")]
    pub gbooks: Vec<GoogleBook>,
    #[serde(deserialize_with = "lenient")]
    pub hardcover: Option<HardcoverWork>,
    #[serde(deserialize_with = "lenient")]
    pub wiki: Option<Wikipedia>,
    #[serde(deserialize_with = "lenient")]
    pub wook: Option<Wookieepedia>,
    /// The national catalogue of the book's language (`super::catalogue`). The batches made when the
    /// BnF was the only one call it by that name.
    #[serde(deserialize_with = "lenient", alias = "bnf")]
    pub catalogue: Option<Catalogue>,
}

impl Evidence {
    /// Whether ISFDB was asked and gave nothing but errors: what it has of the book is not known.
    pub fn isfdb_failed(&self) -> bool {
        !self.isfdb.is_empty() && self.isfdb.iter().all(|e| e.error.is_some())
    }

    /// Whether a source has the book. When none has, what is proposed is its card, unchecked. Its own
    /// file is no source, nor is a work Open Library gives under another title.
    pub fn known(&self) -> bool {
        self.isfdb.iter().any(|e| e.error.is_none() && e.title.as_deref().is_some_and(|t| !t.is_empty()))
            || self.catalogue.as_ref().is_some_and(|b| !b.editions.is_empty())
            || self.ol.as_ref().is_some_and(|o| o.exact_title_match)
            || self.hardcover.as_ref().is_some_and(|h| h.error.is_none())
            || self.wiki.as_ref().is_some_and(|w| w.error.is_none() && w.year.is_some())
            || self.wook.as_ref().is_some_and(|w| w.error.is_none() && w.page.is_some())
            || !self.gbooks.is_empty()
            || self.apple.iter().any(|a| a.art_base.is_some() || a.description.is_some() || a.release_date.is_some())
    }
}

impl Catalogue {
    /// The series the catalogue says the book is of.
    pub fn series(&self) -> Option<&EditionSeries> {
        self.series.iter().chain(self.editions.iter().flat_map(|e| e.series.iter())).find(|s| !s.name.trim().is_empty())
    }

    /// The title a translation has in its first language.
    pub fn original_title(&self) -> Option<&str> {
        self.original_title.iter().chain(self.editions.iter().flat_map(|e| e.original_titles.iter())).next().map(String::as_str)
    }
}

/// The book as it is in the library today.
#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Current {
    pub id: i64,
    pub title: String,
    pub authors: Vec<String>,
    pub series: Option<String>,
    pub series_index: Option<f64>,
    /// The cycle the book already has, and its place in it.
    pub cycle: Option<String>,
    pub cycle_index: Option<f64>,
    pub pubdate: Option<String>,
    pub comments_len: usize,
    /// By kind ("isbn"), as the card has them.
    #[serde(deserialize_with = "lenient")]
    pub identifiers: BTreeMap<String, String>,
    #[serde(deserialize_with = "lenient")]
    pub cover: Option<CoverSize>,
    pub formats: Vec<FileFormat>,
    pub tags: Vec<String>,
    pub languages: Vec<String>,
    pub path: String,
    /// Identification of the book (by the AI, or a saga table): title, authors, series and kind.
    #[serde(deserialize_with = "lenient")]
    pub guess: Option<Guess>,
    /// Place of the book in a saga's reading order.
    #[serde(deserialize_with = "lenient")]
    pub timeline: Option<Timeline>,
}

#[derive(Deserialize, serde::Serialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct CoverSize {
    pub w: u32,
    pub h: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bytes: Option<u64>,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct FileFormat {
    pub fmt: String,
}

/// Who a book is, said before the sources are asked: by a saga's table (the scripts), or by an
/// assistant for a batch made in the application. Read as the scripts write it, and as the window
/// and the connector do (`seriesIndex`).
#[derive(Deserialize, serde::Serialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Guess {
    pub title: String,
    pub authors: Vec<String>,
    pub series: Option<String>,
    #[serde(alias = "seriesIndex")]
    pub series_index: Option<f64>,
    pub cycle: Option<String>,
    #[serde(alias = "cycleIndex")]
    pub cycle_index: Option<f64>,
    /// novel, short, junior, anthology, fanfic, script…
    pub kind: String,
    pub note: Option<String>,
    pub pubdate: Option<String>,
    pub tags: Vec<String>,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Timeline {
    pub year: Option<String>,
    pub era: Option<String>,
    pub manual: bool,
    pub note: Option<String>,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct IsfdbEntry {
    pub id: Option<String>,
    pub title: Option<String>,
    pub authors: Vec<String>,
    pub date: Option<String>,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub series: Option<String>,
    pub series_number: Option<String>,
    pub variant_of: Option<String>,
    pub language: Option<String>,
    /// How many books of the series are by this book's authors (from the series' page).
    pub series_count: Option<u32>,
    /// The sagas the series is part of, the nearest first, and the book's place in each.
    pub saga: Vec<SagaPlace>,
    pub error: Option<Value>,
}

/// A book's place in a saga, among all the saga's books on ISFDB in the order they came out.
#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct SagaPlace {
    pub name: String,
    pub position: u32,
    pub total: u32,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct AppleEntry {
    pub art_base: Option<String>,
    pub dims: Option<(u32, u32)>,
    pub store: String,
    #[serde(rename = "trackId")]
    pub track_id: i64,
    pub isbn_in_art: Option<String>,
    pub description: Option<String>,
    #[serde(rename = "releaseDate")]
    pub release_date: Option<String>,
    pub genres: Vec<String>,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct OpenLibrary {
    pub first_publish_year: Option<i64>,
    pub exact_title_match: bool,
    pub covers: Vec<OlCover>,
    pub subjects: Vec<String>,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct OlCover {
    pub id: i64,
    pub w: Option<u32>,
    pub h: Option<u32>,
    pub source_url: Option<String>,
    pub publish_date: Option<String>,
    pub publisher: Option<String>,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct FileInfo {
    pub isbns: Vec<String>,
    pub text_language: Option<String>,
    pub declared_languages: Vec<String>,
    pub chars: Option<u64>,
    /// Its first lines.
    #[serde(deserialize_with = "lenient")]
    pub head: String,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct CalibreFetch {
    pub title: Option<String>,
    pub comments: Option<String>,
    pub creators: Vec<String>,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct TitleVariants {
    pub canonical: Option<CanonicalTitle>,
    pub variants: Vec<TitleVariant>,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct CanonicalTitle {
    pub title: Option<String>,
    pub date: Option<String>,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct TitleVariant {
    pub title: String,
    pub year: Option<String>,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct GoogleBook {
    pub id: String,
    pub description: Option<String>,
    pub language: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub cover: Option<GoogleCover>,
    pub publisher: Option<String>,
    pub categories: Vec<String>,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct GoogleCover {
    pub w: u32,
    pub h: u32,
    pub url: String,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct HardcoverWork {
    pub series: Vec<HardcoverSeries>,
    pub release_year: Option<i64>,
    pub description: Option<String>,
    pub covers: Vec<HardcoverCover>,
    pub genres: Vec<String>,
    pub error: Option<Value>,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct HardcoverSeries {
    pub name: String,
    pub position: Option<f64>,
    pub featured: bool,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct HardcoverCover {
    pub edition: i64,
    pub w: u32,
    pub h: u32,
    pub url: String,
    pub date: Option<String>,
    pub format: Option<String>,
    pub publisher: Option<String>,
    pub isbn: Option<String>,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Wikipedia {
    pub year: Option<String>,
    pub month: Option<u32>,
    pub date_raw: Option<String>,
    pub error: Option<Value>,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Catalogue {
    /// Which one (`super::catalogue::of_answer`).
    pub catalogue: String,
    /// The book's edition first (same ISBN), then the others from the oldest.
    #[serde(deserialize_with = "lenient")]
    pub editions: Vec<Edition>,
    /// The series and the original title most of its editions agree on, for a catalogue that weighs
    /// them; else the first edition that has one says it.
    #[serde(deserialize_with = "lenient")]
    pub series: Option<EditionSeries>,
    pub original_title: Option<String>,
    pub error: Option<Value>,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Edition {
    /// The record's own number in the catalogue.
    #[serde(alias = "ark")]
    pub id: Option<String>,
    pub title: String,
    pub isbns: Vec<String>,
    pub authors: Vec<String>,
    pub translators: Vec<String>,
    /// Said to be a translation, though not whose nor of what.
    pub translated: bool,
    pub year: Option<String>,
    pub publisher: Option<String>,
    pub language: Option<String>,
    pub original_language: Option<String>,
    pub original_titles: Vec<String>,
    #[serde(deserialize_with = "lenient")]
    pub series: Vec<EditionSeries>,
    pub collections: Vec<String>,
    pub summary: Option<String>,
    /// The edition with the very ISBN of the book.
    pub mine: bool,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct EditionSeries {
    pub name: String,
    pub number: Option<String>,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Wookieepedia {
    pub page: Option<String>,
    pub release_date: Option<String>,
    pub publisher_summary: Option<String>,
    pub covers: Vec<WookCover>,
    pub error: Option<Value>,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct WookCover {
    pub file: String,
    pub w: u32,
    pub h: u32,
    pub caption: Option<String>,
    pub main: bool,
}

/// Decisions taken book by book (by the AI after reading the sources, or by the user), applied
/// on top of the general rules. Same format as the reference scripts' `overrides.json`.
#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Override {
    /// Field → value, replacing the proposal (title, authors, series, series_index, pubdate,
    /// cycle, cycle_index, tags, languages). An assistant's may hold two more, which are no value of
    /// its own: `summary` (see `summary`) and `wrong_identifiers`.
    pub proposed: serde_json::Map<String, Value>,
    /// Field → where the value comes from, in plain words.
    pub sources: serde_json::Map<String, Value>,
    pub notes: Vec<String>,
    pub flags: Vec<String>,
    /// Alerts to drop, by code or by their text in the reference scripts.
    pub drop_flags: Vec<String>,
    pub drop_all_flags: bool,
    pub title_question: Option<TitleQuestionOverride>,
    pub cover_brief: Option<Value>,
    #[serde(deserialize_with = "present")]
    pub cover_recommended: Option<Option<String>>,
    /// The words are an assistant's, said of a batch made in the application (`sorting::proposal`):
    /// each value is marked as its own, `sources` holds its reasons, and the book is flagged.
    /// Absent from the scripts' files.
    pub assistant: bool,
}

impl Override {
    /// An assistant gave the book's tags: its list is the whole of them, and takes the place of the
    /// book's own. (The scripts' file says by `mode` whether its tags do.)
    pub fn whole_tags(&self) -> bool {
        self.assistant && self.proposed.contains_key("tags")
    }

    /// What an assistant says of the card's summary; None when it says nothing of it.
    pub fn summary(&self) -> Option<SummarySaid<'_>> {
        match self.proposed.get("summary").filter(|_| self.assistant)? {
            Value::Null => Some(SummarySaid::Wrong),
            Value::String(key) if key == NO_SUMMARY => Some(SummarySaid::NoneRight),
            Value::String(key) => Some(SummarySaid::Is(key)),
            _ => None,
        }
    }

    /// The identifiers an assistant says are another book's, by kind, with the value they had.
    pub fn wrong_identifiers(&self) -> BTreeMap<String, String> {
        let said = self.proposed.get("wrong_identifiers").filter(|_| self.assistant);
        said.and_then(|said| serde_json::from_value(said.clone()).ok()).unwrap_or_default()
    }

    /// What an assistant says of the book, in one text: its note, else its reasons, each once.
    pub fn said(&self) -> String {
        if !self.notes.is_empty() {
            return self.notes.join(" ");
        }
        let mut reasons: Vec<&str> = Vec::new();
        for reason in self.sources.values().filter_map(Value::as_str).filter(|r| !r.is_empty()) {
            if !reasons.contains(&reason) {
                reasons.push(reason);
            }
        }
        reasons.join(" · ")
    }
}

/// The word for "neither the card's summary nor any of the sources'", where a key is given.
pub const NO_SUMMARY: &str = "none";

/// What an assistant says of a book's summary: it never writes one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SummarySaid<'a> {
    /// The card's is another book's: the engine decides as if there were none.
    Wrong,
    /// The card's is another book's, and so are the sources'.
    NoneRight,
    /// The book's is this one of the sources', by its key (`summaries::given`).
    Is(&'a str),
}

/// Tells "absent" (None) from "null" (Some(None)).
fn present<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Option<String>>, D::Error> {
    Ok(Some(Option::<String>::deserialize(d)?))
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct TitleQuestionOverride {
    pub reason: Option<String>,
    pub options: Option<Vec<(String, String)>>,
    pub decided: Option<bool>,
}

/// Reads a file of decisions keyed by book id; entries that are not decisions (comments) are skipped.
pub fn read_overrides(v: Value) -> std::collections::HashMap<i64, Override> {
    let mut out = std::collections::HashMap::new();
    if let Value::Object(map) = v {
        for (k, v) in map {
            if let (Ok(id), Ok(o)) = (k.parse::<i64>(), serde_json::from_value::<Override>(v)) {
                out.insert(id, o);
            }
        }
    }
    out
}
