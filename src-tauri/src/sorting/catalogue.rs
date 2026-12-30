//! The national catalogues, each asked about the books in its own language.
//!
//! A catalogue is a module (`bnf`, `sbn`, `dnb`, `bne`, `bn_pl`) that gives `lookup`, and one line of `CATALOGUES`: the
//! collection (`collect`), the check of an assistant's suggestions (`discover`), the arbitration and
//! the warnings all read that table. The language a book is in chooses its catalogue; a language
//! without one asks none.
//!
//! What a lookup gives is in one shape, `evidence::Catalogue`: the editions of the book, the user's
//! own first, or an `error`. The rules that say whether a record is the book are here, the same for
//! all: under one of its titles, by one of its authors.

use super::collect::{Net, before, norm};
use super::{Message, bn_pl, bne, bnf, dnb, sbn};
use serde_json::{Value, json};
use std::collections::HashMap;

/// How a catalogue is asked: the titles to search, the authors, the book's ISBNs.
pub type Lookup = fn(&Net, &[String], &[String], &[String]) -> Value;

pub struct Catalogue {
    /// Kept in the batches: it never changes.
    pub id: &'static str,
    /// As the user reads it.
    pub name: &'static str,
    /// The language of the books it is asked about ("fra").
    pub language: &'static str,
    /// Whether its summaries, the publishers' own, go before the short ones of Apple Books and those
    /// of Google Books; else they fill in where no other source has one.
    pub summaries_first: bool,
    pub lookup: Lookup,
}

pub static CATALOGUES: [Catalogue; 5] = [
    Catalogue { id: "bnf", name: "BnF", language: "fra", summaries_first: true, lookup: bnf::lookup },
    Catalogue { id: "sbn", name: "OPAC SBN", language: "ita", summaries_first: false, lookup: sbn::lookup },
    Catalogue { id: "dnb", name: "DNB", language: "deu", summaries_first: false, lookup: dnb::lookup },
    Catalogue { id: "bne", name: "BNE", language: "spa", summaries_first: false, lookup: bne::lookup },
    Catalogue { id: "bn-pl", name: "Biblioteka Narodowa", language: "pol", summaries_first: false, lookup: bn_pl::lookup },
];

/// The catalogue asked about a book in this language.
pub fn of_language(language: &str) -> Option<&'static Catalogue> {
    CATALOGUES.iter().find(|catalogue| catalogue.language == language)
}

/// The catalogue an answer is from. (A batch made before there were two does not say: the BnF.)
pub fn of_answer(id: &str) -> &'static Catalogue {
    CATALOGUES.iter().find(|catalogue| catalogue.id == id).unwrap_or(&CATALOGUES[0])
}

impl Catalogue {
    /// Asks it, its answer signed.
    pub fn ask(&self, net: &Net, titles: &[String], authors: &[String], isbns: &[String]) -> Value {
        let mut found = (self.lookup)(net, titles, authors, isbns);
        found["catalogue"] = json!(self.id);
        found
    }

    /// Where a value comes from, for the user: this catalogue, or (`oldest`) its oldest edition.
    /// The BnF keeps the words it had when it was alone, which the batches made then hold too.
    pub fn source(&self, oldest: bool) -> Message {
        match (self.id, oldest) {
            ("bnf", false) => Message::new("bnf"),
            ("bnf", true) => Message::new("bnfOldest"),
            (_, false) => Message::new("catalogue").with("name", self.name),
            (_, true) => Message::new("catalogueOldest").with("name", self.name),
        }
    }
}

/// The records of a catalogue that are the book's, gathered answer after answer.
pub(super) struct Editions<'a> {
    pub titles: &'a [String],
    pub authors: &'a [String],
    pub isbns: &'a [String],
    pub same_author: fn(&str, &str) -> bool,
    pub found: Vec<Value>,
}

impl Editions<'_> {
    /// Takes the records that are the book, and says how many are, those already known counted. Only
    /// text, by one of the book's authors, under one of its titles: an ISBN that leads to another
    /// title (an omnibus the file was taken from) is not the book.
    pub fn add(&mut self, records: Vec<Value>, by_isbn: bool) -> usize {
        let mut ours = 0;
        for mut e in records {
            if e["text"] != json!(true) || !self.by_author(&e) || !if by_isbn { self.related(&e) } else { self.same_title(&e) } {
                continue;
            }
            ours += 1;
            if self.found.iter().any(|f| f["id"] == e["id"]) {
                continue;
            }
            let mine = e["isbns"].as_array().is_some_and(|ids| ids.iter().filter_map(Value::as_str).any(|i| self.isbns.iter().any(|known| known == i)));
            e["mine"] = json!(mine);
            self.found.push(e);
        }
        ours
    }

    fn by_author(&self, e: &Value) -> bool {
        let theirs = || e["authors"].as_array().into_iter().flatten().filter_map(Value::as_str);
        self.authors.is_empty() || theirs().any(|x| self.authors.iter().any(|ours| (self.same_author)(ours, x)))
    }

    fn same_title(&self, e: &Value) -> bool {
        let t = spelled(e["title"].as_str().unwrap_or(""));
        self.titles.iter().any(|v| spelled(v) == t || spelled(&before(v, &[':', '('])) == t)
    }

    /// The same title, or one held in ours ("Skyward 1 - Vers les étoiles" holds "Vers les étoiles").
    fn related(&self, e: &Value) -> bool {
        let t = spelled(e["title"].as_str().unwrap_or(""));
        t.chars().count() >= 3 && self.titles.iter().any(|v| spelled(v).contains(&t))
    }

    /// The edition with the very ISBN of the book first ("mine"); the others from the oldest.
    pub fn sorted(mut self) -> Vec<Value> {
        self.found.sort_by_key(|e| (e["mine"] != json!(true), e["year"].as_str().unwrap_or("9999").to_string()));
        self.found
    }
}

/// A title to compare: German wrote "Schneewittchen muß sterben" until 1996, "muss" since.
fn spelled(title: &str) -> String {
    norm(&title.replace('ß', "ss"))
}

/// What stands between a series and the title of a volume, for `each_title`.
pub(super) const AFTER_SERIES: [&str; 3] = [" - ", " \u{2013} ", ": "];

/// The titles to look for: "Eragon - Der Auftrag des Ältesten" is filed as "Der Auftrag des
/// Ältesten", of the whole "Eragon". What follows one of `signs` goes first; when it is a
/// subtitle ("Der Schwarm - Roman"), no book has it as its title.
pub(super) fn each_title(titles: &[String], signs: &[&str]) -> Vec<String> {
    let after = |title: &String| signs.iter().filter_map(|sign| title.rsplit_once(sign)).map(|(_, rest)| rest.trim().to_string()).min_by_key(String::len);
    let mut out: Vec<String> = Vec::new();
    for title in titles.iter().filter_map(after).filter(|rest| rest.chars().count() >= 3 && rest.chars().any(char::is_alphanumeric)).chain(titles.iter().cloned()) {
        if !out.contains(&title) {
            out.push(title);
        }
    }
    out
}

/// What most say: the first of those said most often.
pub(super) fn most_said<'a>(said: impl Iterator<Item = &'a str>, same: impl Fn(&str) -> String) -> Option<(&'a str, usize)> {
    let mut counts: Vec<(&str, usize)> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    for one in said {
        let n = *at.entry(same(one)).or_insert_with(|| {
            counts.push((one, 0));
            counts.len() - 1
        });
        counts[n].1 += 1;
    }
    counts.into_iter().rev().max_by_key(|(_, count)| *count)
}

/// An ISBN in its other length too: the catalogue holds the one its book has printed.
pub(super) fn both_lengths(isbn: &str) -> Vec<String> {
    let mut out = vec![isbn.to_string()];
    if let Some(nine) = isbn.strip_prefix("978").filter(|rest| rest.len() == 10).and_then(|rest| rest.get(..9)) {
        let sum: u32 = nine.chars().filter_map(|c| c.to_digit(10)).zip((2..=10).rev()).map(|(d, weight)| d * weight).sum();
        let check = match (11 - sum % 11) % 11 {
            10 => "X".to_string(),
            n => n.to_string(),
        };
        out.push(format!("{nine}{check}"));
    }
    out
}

// ---------------------------------------------------------------- MARC, the libraries' own format

/// A field: its subfields in order.
pub(super) type Field = Vec<(char, String)>;

pub(super) fn sub(field: &Field, code: char) -> Option<&str> {
    field.iter().find(|(c, _)| *c == code).map(|(_, v)| v.as_str()).filter(|v| !v.is_empty())
}

pub(super) fn subs(field: &Field, code: char) -> impl Iterator<Item = &str> {
    field.iter().filter(move |(c, _)| *c == code).map(|(_, v)| v.as_str())
}

/// "Pratchett" + "Terry" → "Terry Pratchett".
pub(super) fn name(field: &Field) -> Option<String> {
    let last = sub(field, 'a')?;
    Some(match sub(field, 'b') {
        Some(first) => format!("{first} {last}"),
        None => last.to_string(),
    })
}

/// The people of `fields` who have one of these roles (UNIMARC's, as the year's field below: 070 author, 730 translator, 440
/// illustrator); one without any is an author.
pub(super) fn people<'a>(fields: impl Iterator<Item = &'a Field>, roles: &[&str]) -> Vec<String> {
    fields
        .filter(|f| {
            let r: Vec<&str> = subs(f, '4').collect();
            roles.iter().any(|x| r.contains(x)) || (roles.contains(&"070") && r.is_empty())
        })
        .filter_map(name)
        .collect()
}

/// The ISBNs written in these fields, without their hyphens.
pub(super) fn isbns<'a>(fields: impl Iterator<Item = &'a Field>) -> Vec<String> {
    let mut isbns: Vec<String> =
        fields.filter_map(|f| sub(f, 'a')).map(|i| i.chars().filter(|c| c.is_ascii_digit() || *c == 'X').collect::<String>()).filter(|i| i.len() == 10 || i.len() == 13).collect();
    isbns.dedup();
    isbns
}

/// The year a record gives (its field 100).
pub(super) fn year(general: Option<&Field>) -> Option<String> {
    general.and_then(|f| sub(f, 'a')).and_then(|a| a.get(9..13)).filter(|y| y.chars().all(|c| c.is_ascii_digit())).map(str::to_string)
}
