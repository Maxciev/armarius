//! MARC 21, the format the records of most national catalogues come in, as their SRU services write
//! it. What each field holds is the same everywhere; how a library fills them is its own: that is in
//! the catalogue's module (`dnb`, `bne`, `bn_pl`).

use super::catalogue::{Field, sub};
use regex::Regex;
use serde_json::Value;
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;

pub(super) struct Record<'a> {
    /// Its sixth and seventh signs say what is described: "am", a printed text that is one book.
    pub leader: &'a str,
    controls: Vec<(&'a str, &'a str)>,
    /// Each with its tag and its first mark.
    fields: Vec<(&'a str, char, Field)>,
}

impl<'a> Record<'a> {
    pub fn of(record: roxmltree::Node<'a, 'a>) -> Self {
        let of = |kind: &'static str| record.children().filter(move |n| n.tag_name().name() == kind);
        let field = |node: roxmltree::Node<'a, 'a>| {
            let subfields = node.children().filter(|n| n.tag_name().name() == "subfield");
            subfields.filter_map(|n| Some((n.attribute("code")?.chars().next()?, n.text().unwrap_or("").trim().to_string()))).collect()
        };
        Record {
            leader: of("leader").next().and_then(|n| n.text()).unwrap_or(""),
            controls: of("controlfield").filter_map(|n| Some((n.attribute("tag")?, n.text()?))).collect(),
            fields: of("datafield").map(|n| (n.attribute("tag").unwrap_or(""), n.attribute("ind1").and_then(|mark| mark.chars().next()).unwrap_or(' '), field(n))).collect(),
        }
    }

    /// A field without subfields: "001", the record's number; "008", its coded facts.
    pub fn control(&self, tag: &str) -> Option<&'a str> {
        self.controls.iter().find(|(t, _)| *t == tag).map(|(_, text)| *text)
    }

    pub fn all(&self, tag: &'static str) -> impl Iterator<Item = &Field> {
        self.fields.iter().filter(move |(t, _, _)| *t == tag).map(|(_, _, field)| field)
    }

    /// The fields of this tag, each with whether it has this first mark.
    pub fn marked(&self, tag: &'static str, mark: char) -> impl Iterator<Item = (bool, &Field)> {
        self.fields.iter().filter(move |(t, _, _)| *t == tag).map(move |(_, m, field)| (*m == mark, field))
    }

    pub fn first(&self, tag: &'static str) -> Option<&Field> {
        self.all(tag).next()
    }
}

/// How many records an answer counts, and those it gives, as `read` reads them.
pub(super) fn answer(xml: &str, read: impl Fn(&Record) -> Option<Value>) -> Result<(usize, Vec<Value>), String> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| e.to_string())?;
    let count = doc.descendants().find(|n| n.tag_name().name() == "numberOfRecords").and_then(|n| n.text()).and_then(|n| n.trim().parse().ok());
    // (what it refuses comes without a count, as a page of excuses does)
    let count = count.ok_or("no answer to the question")?;
    // (the envelope of each is a "record" too; Germany's says of its own whether it describes a book)
    let is_one =
        |n: &roxmltree::Node| n.tag_name().name() == "record" && n.children().any(|child| child.tag_name().name() == "leader") && n.attribute("type").is_none_or(|kind| kind == "Bibliographic");
    Ok((count, doc.descendants().filter(is_one).filter_map(|n| read(&Record::of(n))).collect()))
}

/// Words in quotation marks, as a question wants them: without the signs of its own language.
pub(super) fn quoted(text: &str) -> String {
    let plain: String = text.nfc().map(|c| if matches!(c, '"' | '\\' | '*' | '?') { ' ' } else { c }).collect();
    plain.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A text as it is read: without the signs around the article that is not sorted by, nor the space
/// they leave after an Italian or a French one ("L' amica geniale").
pub(super) fn tidy(text: &str) -> String {
    static ELIDED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b([LlDd]['’]) ").expect("regex"));
    let plain: String = text.nfc().filter(|c| !c.is_control()).collect();
    let plain = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    ELIDED.replace_all(&plain, "$1").trim_end_matches([',', ';', ':', '/', '=']).trim_end().to_string()
}

/// "Rothfuss, Patrick" → "Patrick Rothfuss".
pub(super) fn name(field: &Field) -> Option<String> {
    let written = tidy(sub(field, 'a')?);
    Some(match written.split_once(", ") {
        Some((last, first)) => format!("{first} {last}"),
        None => written,
    })
}

/// The title of a part of a whole and its number, as `figure` reads it: the fields after the whole's
/// name. None for a book that is no such part, or something that goes with it ("Teil 1. Die
/// Gefährten. Begleitbuch").
pub(super) fn part(head: &Field, figure: fn(&str) -> Option<String>) -> Option<(String, Option<String>)> {
    let at = head.iter().rposition(|(code, _)| *code == 'p')?;
    if head[at..].iter().any(|(code, _)| *code == 'n') {
        return None;
    }
    // ("Die Herren von Winterfell / [aus dem Amerikan. von …]", "Rubinrot : mit Bonusszene")
    let title = head[at].1.split(" / ").next().and_then(|t| t.split(" : ").next()).map(tidy)?;
    let number = head[..at].iter().rev().find(|(code, _)| *code == 'n').and_then(|(_, n)| figure(n));
    Some((title, number)).filter(|(title, _)| !title.is_empty())
}
