//! Records in MARC 21, the format of most national libraries, as their services write it in XML
//! (`http://www.loc.gov/MARC21/slim`): read into fields, and the few things that are written alike
//! in every one of them. What a library means by its fields is in its own module (`dnb`, `bn_pl`).

use super::catalogue::{Field, sub};
use super::collect::{part_number, person, same_person};
use regex::Regex;
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;

/// A record: its leader, its control fields (001 to 009), its other fields in order.
pub(super) struct Record {
    pub leader: String,
    controls: Vec<(String, String)>,
    fields: Vec<(String, Field)>,
}

impl Record {
    /// The record a node holds.
    pub fn of(node: roxmltree::Node) -> Self {
        let named = |kind: &'static str| node.children().filter(move |n| n.tag_name().name() == kind);
        let tag = |n: &roxmltree::Node| n.attribute("tag").unwrap_or("").to_string();
        let fields = named("datafield").map(|n| {
            let subfields = n.children().filter(|s| s.tag_name().name() == "subfield");
            (tag(&n), subfields.filter_map(|s| Some((s.attribute("code")?.chars().next()?, s.text().unwrap_or("").trim().to_string()))).collect())
        });
        Record {
            leader: named("leader").next().and_then(|n| n.text()).unwrap_or("").to_string(),
            controls: named("controlfield").map(|n| (tag(&n), n.text().unwrap_or("").to_string())).collect(),
            fields: fields.collect(),
        }
    }

    pub fn control(&self, tag: &str) -> Option<&str> {
        self.controls.iter().find(|(t, _)| t == tag).map(|(_, text)| text.as_str())
    }

    pub fn all<'a>(&'a self, tag: &'a str) -> impl Iterator<Item = &'a Field> {
        self.fields.iter().filter(move |(t, _)| t == tag).map(|(_, field)| field)
    }

    pub fn first(&self, tag: &str) -> Option<&Field> {
        self.fields.iter().find(|(t, _)| t == tag).map(|(_, field)| field)
    }
}

/// A text as it is read: without the signs around the article that is not sorted by, nor the space
/// they leave after an Italian or a French one ("L' amica geniale").
pub(super) fn tidy(text: &str) -> String {
    static ELIDED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b([LlDd]['’]) ").expect("regex"));
    let plain: String = text.nfc().filter(|c| !c.is_control()).collect();
    let plain = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    ELIDED.replace_all(&plain, "$1").trim_end_matches([',', ';', ':', '/', '=', ' ']).to_string()
}

/// "Rothfuss, Patrick" → "Patrick Rothfuss".
pub(super) fn name(field: &Field) -> Option<String> {
    let written = tidy(sub(field, 'a')?);
    Some(match written.split_once(", ") {
        Some((last, first)) => format!("{first} {last}"),
        None => written,
    })
}

/// "1. Tag", "Bd. 1", "[Band] 1", "t. 1", "Teil II" → the number. "Bd. 1/2" is two volumes: none.
pub(super) fn figure(text: &str) -> Option<String> {
    static FIGURE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b\d{1,3}(?:[.,]\d{1,2})?\b").expect("regex"));
    static SEVERAL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d\s*[-–/+&]\s*\d").expect("regex"));
    static ROMAN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:(?i:Band|Bd\.?|Teil|Buch|tom|t\.|część|cz\.|księga|ks\.)\s*)?([IVX]+)\.?$").expect("regex"));
    if SEVERAL.is_match(text) {
        return None;
    }
    FIGURE.find(text).map(|m| m.as_str().replace(',', ".")).or_else(|| part_number(&format!("vol {}", &ROMAN.captures(text.trim())?[1])).map(|n| n.to_string()))
}

/// The same person, or the same single name ("Janosch").
pub(super) fn same_author(ours: &str, theirs: &str) -> bool {
    let (o, t) = (person(ours), person(theirs));
    same_person(ours, theirs) || (o.len() == 1 && o == t)
}
