//! Sorting engine: crosses what the sources say about a book and proposes clean metadata,
//! field by field, each with its source, plus alerts for what a person should look at.
//!
//! Port of the reference Python scripts (`calibre-librarian/arbitrate.py` and `genres.py`). The
//! check tool `examples/sort_check.rs` runs it on batches prepared by those scripts and compares
//! every decision with theirs.
//!
//! Nothing here writes anything: the engine only proposes.

pub mod arbitrate;
pub mod bn_pl;
pub mod bne;
pub mod bnf;
pub mod catalogue;
pub mod collect;
pub mod dnb;
pub mod evidence;
pub mod isfdb;
pub mod legacy;
mod marc21;
pub mod order;
mod pages;
pub mod proposal;
pub mod review;
pub mod sbn;
pub mod summaries;
pub mod tags;
pub(crate) mod text;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap};

pub use arbitrate::{arbitrate, arbitrate_batch};

/// A sentence for the user, as a code plus parameters; the interface translates it.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Message {
    pub code: String,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub params: Map<String, Value>,
}

impl Message {
    pub fn new(code: &str) -> Self {
        Message { code: code.to_string(), params: Map::new() }
    }

    /// Free text written by the AI or the user (already in the user's language).
    pub fn text(text: &str) -> Self {
        Message::new("text").with("text", text)
    }

    /// A value an assistant proposed, with its reason in its own words.
    pub fn assistant(reason: &str) -> Self {
        Message::new("assistant").with("reason", reason)
    }

    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.params.insert(key.to_string(), value.into());
        self
    }

    pub fn str(&self, key: &str) -> &str {
        self.params.get(key).and_then(Value::as_str).unwrap_or("")
    }
}

/// Where a value comes from: one or several sources ("ISFDB + Wikipedia (month)").
pub type Source = Vec<Message>;

/// User settings the engine follows.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SortConfig {
    /// Tags from a fixed list of genres and forms; None leaves tags alone.
    pub tags: Option<TagsConfig>,
    /// Series names as the sources spell them → name kept in the library.
    pub series_aliases: HashMap<String, String>,
    /// Rules the reference scripts did not have (a one-book series is no series; the first
    /// publication of a book known under another title is the work's). Off for batches the
    /// scripts prepared, so that their decisions stay the scripts' own.
    pub own_rules: bool,
    /// Today (`YYYY-MM-DD`), for rules about recent books; None where time must not matter.
    pub today: Option<String>,
    /// Sagas the user keeps an order of (the library's rules): no source numbers their books.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sagas: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TagsConfig {
    /// Replace the book's other tags (true) or add to them (false).
    pub replace: bool,
    /// Tags always kept.
    pub protected: Vec<String>,
}

/// Proposed metadata for one book.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Proposed {
    pub title: String,
    pub authors: Vec<String>,
    pub series: Option<String>,
    pub series_index: Option<f64>,
    pub pubdate: Option<String>,
    /// New summary (HTML); None keeps the current one.
    pub comments_html: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cycle: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cycle_index: Option<f64>,
    /// True when the proposal sets the cycle (even to nothing).
    #[serde(skip)]
    pub has_cycle: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    pub languages: Vec<String>,
    /// The card's summary is another book's, by an assistant's word, and nothing takes its place: the
    /// book is left without one. (With a `comments_html`, that one takes its place.)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub summary_removed: bool,
    /// Identifiers of the card that are another book's, by an assistant's word: their kind and the
    /// very value the card has. Taken away; none is ever put in their place.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub identifiers_removed: BTreeMap<String, String>,
    /// The series is proposed without a number because the user keeps the order of its saga: the
    /// book has no place in it until they give it one. (Any series proposed without a number is
    /// written without one; this says why this one has none.)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unnumbered: bool,
}

/// The place a source's list gives a book, in a saga's order.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ListPlace {
    /// The list, by its source and its name.
    pub source: String,
    pub name: String,
    /// None when the list has the book and gives it no number.
    pub place: Option<f64>,
    /// The sub-series the number is of.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CurrentView {
    pub title: String,
    pub authors: Vec<String>,
    pub series: Option<String>,
    pub series_index: Option<f64>,
    pub pubdate: Option<String>,
    pub comments_len: usize,
    pub cover: Option<evidence::CoverSize>,
    pub formats: Vec<String>,
    pub cycle: Option<String>,
    pub cycle_index: Option<f64>,
    pub tags: Vec<String>,
    pub languages: Vec<String>,
}

/// A cover image found in a source.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Cover {
    pub key: String,
    pub w: u32,
    pub h: u32,
    /// apple, ol, gbooks, hardcover
    pub kind: String,
    /// A library scan (archive.org): quality varies.
    pub scan: bool,
    /// Same edition as the user's file (ISBN read in the file).
    pub mine: bool,
    pub thumb: String,
    pub full: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub store: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub publisher: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    /// Same ISBN as the user's file.
    pub same_isbn: bool,
}

/// A cover that cannot be downloaded automatically: a link for the user to open.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CoverLink {
    pub w: u32,
    pub h: u32,
    pub label: Option<Message>,
    pub url: String,
}

/// A book published under several titles: the user picks one.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TitleQuestion {
    pub reason: Message,
    pub options: Vec<TitleOption>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decided: Option<bool>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TitleOption {
    pub title: String,
    pub label: Message,
}

/// The engine's proposal for one book.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Decision {
    pub id: i64,
    pub path: String,
    pub current: CurrentView,
    pub tags_replace: bool,
    pub kind: Option<String>,
    pub wookieepedia: Option<String>,
    pub wook_links: Vec<CoverLink>,
    pub proposed: Proposed,
    /// Field → where the proposed value comes from (only fields that change or need a word).
    pub sources: BTreeMap<String, Source>,
    /// To look at before validating.
    pub flags: Vec<Message>,
    /// For information.
    pub notes: Vec<Message>,
    pub covers: Vec<Cover>,
    pub cover_recommended: Option<String>,
    pub title_question: Option<TitleQuestion>,
    pub cover_brief: Option<Value>,
    /// In a saga's order: the place each source's list gives the book, of those that have it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub places: Vec<ListPlace>,
}

/// Minimum height of a "high definition" cover, and of an acceptable one.
pub const MIN_H: u32 = 1500;
pub const MID_H: u32 = 1000;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Batch {
    pub min_cover_height: u32,
    pub mid_cover_height: u32,
    /// The calibre column for cycles, when a proposal uses it.
    pub cycle_column: Option<String>,
    pub books: Vec<Decision>,
}
