//! An assistant's words about a book of a batch, checked before the engine takes them: a date is a
//! date, a number a number, a language one the engine knows, a text of a length. What it says before
//! the sources are asked is a `Guess`; what it says after them, a `Proposal`, kept beside the batch
//! as the reference scripts keep their decisions (`overrides.json`, see `evidence::Override`).
//!
//! A value the engine does not take refuses the whole of what was said of that book, by the error
//! `proposalRefused`, whose detail names the field first ("pubdate: …"). Nothing is taken in part:
//! the assistant is told, and says it again.

use super::Proposed;
use super::evidence::{Current, Evidence, Guess, NO_SUMMARY};
use super::summaries;
use crate::bookfile;
use crate::error::{AppError, AppResult};
use crate::folder::edit;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::HashMap;

const TITLE: usize = 300;
const NAME: usize = 200;
const TAG: usize = 60;
/// The most authors, tags, languages or flags in one list.
const LIST: usize = 30;
/// A reason or a note is cut there: what is longer is not read on a review screen.
const REASON: usize = 600;
const HIGHEST: f64 = 99_999.0;
const KINDS: [&str; 6] = ["novel", "short", "junior", "anthology", "fanfic", "script"];

/// What an assistant proposes for one book, once it has read what the sources answered. It is the
/// whole of what it says of that book: said again, it takes the place of what was said before, and
/// an empty one takes it back.
#[derive(Deserialize, Default, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Proposal {
    /// Field → value: title, authors, series, seriesIndex, cycle, cycleIndex, pubdate, tags,
    /// languages. `null` for a series: the book is in none. `null` for a number: the book is in
    /// the series, or the cycle, and has no number there. Two more, which take away or pick and hold
    /// no word of its own: `summary` (`null`: the card's is another book's; the key of one of the
    /// sources': that one; "none": none of them) and `wrongIdentifiers` (kind → the card's value).
    pub proposed: Map<String, Value>,
    /// Field → why, in the assistant's own words. One is asked for every field proposed; a number
    /// may go by its series' reason, and a series by its number's.
    pub reasons: HashMap<String, String>,
    pub note: Option<String>,
    /// Alerts it has an answer to, by their codes. The one that says an assistant spoke stays.
    pub drop_flags: Vec<String>,
}

impl Proposal {
    pub fn is_empty(&self) -> bool {
        self.proposed.is_empty() && self.drop_flags.is_empty() && self.note.as_deref().is_none_or(|n| n.trim().is_empty())
    }
}

fn refused(field: &str, why: impl std::fmt::Display) -> AppError {
    AppError::new("proposalRefused", format!("{field}: {why}"))
}

/// One line of text: no control character, none that turns the way a line is written, no space
/// more than one.
pub(crate) fn plain(text: &str) -> String {
    let turns = |c: char| matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    let kept: String = text.chars().filter(|c| !turns(*c)).map(|c| if c.is_control() { ' ' } else { c }).collect();
    edit::tidy_text(&kept)
}

/// A reason, in one line and of a length.
pub(crate) fn reason(text: &str) -> String {
    let text = plain(text);
    if text.chars().count() <= REASON { text } else { format!("{}…", super::text::head(&text, REASON - 1).trim_end()) }
}

fn shown(value: &str) -> String {
    cut(value, 40)
}

/// A text made plain and cut at so many characters.
pub(super) fn cut(value: &str, most: usize) -> String {
    super::text::head(&plain(value), most).trim_end().to_string()
}

/// A name of a series or of a saga, checked.
pub(super) fn name(field: &str, value: &str) -> AppResult<String> {
    text(field, value, NAME)
}

fn text(field: &str, value: &str, most: usize) -> AppResult<String> {
    let value = plain(value);
    match value.chars().count() {
        0 => Err(refused(field, "empty")),
        n if n > most => Err(refused(field, format!("{n} characters, {most} at most"))),
        _ => Ok(value),
    }
}

fn texts(field: &str, values: &[String], most: usize) -> AppResult<Vec<String>> {
    if values.len() > LIST {
        return Err(refused(field, format!("{} values, {LIST} at most", values.len())));
    }
    let mut out: Vec<String> = Vec::new();
    for value in values {
        let value = text(field, value, most)?;
        if !out.contains(&value) {
            out.push(value);
        }
    }
    Ok(out)
}

fn number(field: &str, value: f64) -> AppResult<f64> {
    if value.is_finite() && (0.0..=HIGHEST).contains(&value) { Ok(value) } else { Err(refused(field, format!("{value} is not a number from 0 to {HIGHEST}"))) }
}

/// "1987", "1987-11" or "1987-11-12" → a day there is in the calendar, whole.
fn date(field: &str, value: &str) -> AppResult<String> {
    let bad = || refused(field, format!("\"{}\" is not a date (1987, 1987-11 or 1987-11-12)", shown(value)));
    let date = edit::tidy_date(&Some(value.to_string())).ok().flatten().ok_or_else(bad)?;
    let part = |from: usize, to: usize| date[from..to].parse::<u32>().unwrap_or(0);
    let (year, month, day) = (part(0, 4), part(5, 7), part(8, 10));
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let days = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    if day <= days { Ok(date) } else { Err(bad()) }
}

/// A language as the cards hold it ("fr", "fre" → "fra"), one Armarius knows.
fn language(field: &str, value: &str) -> AppResult<String> {
    let known = bookfile::language_code(value).filter(|code| bookfile::language_short(code).is_some());
    known.ok_or_else(|| refused(field, format!("\"{}\" is not the code of a language known here (eng, fra…)", shown(value))))
}

fn none(s: &Option<String>) -> bool {
    s.as_deref().is_none_or(|s| s.trim().is_empty())
}

/// A guess, checked, and its texts made plain. A title and an author are asked for: they are what
/// the sources are searched by.
pub fn checked_guess(guess: &Guess, current: &Current) -> AppResult<Guess> {
    let authors = texts("authors", &guess.authors, NAME)?;
    if authors.is_empty() {
        return Err(refused("authors", "empty"));
    }
    let name = |field: &str, value: &Option<String>| value.as_deref().filter(|v| !v.trim().is_empty()).map(|v| text(field, v, NAME)).transpose();
    let (series, cycle) = (name("series", &guess.series)?, name("cycle", &guess.cycle)?);
    let series_index = guess.series_index.map(|n| number("seriesIndex", n)).transpose()?;
    let cycle_index = guess.cycle_index.map(|n| number("cycleIndex", n)).transpose()?;
    if series_index.is_some() && series.is_none() && none(&current.series) {
        return Err(refused("seriesIndex", "a number without its series"));
    }
    if cycle_index.is_some() && cycle.is_none() && none(&current.cycle) {
        return Err(refused("cycleIndex", "a number without its cycle"));
    }
    if !guess.kind.is_empty() && !KINDS.contains(&guess.kind.as_str()) {
        return Err(refused("kind", format!("one of {}", KINDS.join(", "))));
    }
    Ok(Guess {
        title: text("title", &guess.title, TITLE)?,
        authors,
        series,
        series_index,
        cycle,
        cycle_index,
        kind: guess.kind.clone(),
        note: guess.note.as_deref().map(reason).filter(|n| !n.is_empty()),
        pubdate: guess.pubdate.as_deref().filter(|d| !d.trim().is_empty()).map(|d| date("pubdate", d)).transpose()?,
        tags: texts("tags", &guess.tags, TAG)?,
    })
}

/// A field an assistant proposes, the name it has in the scripts' file, and the field whose reason
/// may stand for its own.
const FIELDS: [(&str, &str, Option<&str>); 11] = [
    ("title", "title", None),
    ("authors", "authors", None),
    ("series", "series", Some("seriesIndex")),
    ("seriesIndex", "series_index", Some("series")),
    ("cycle", "cycle", Some("cycleIndex")),
    ("cycleIndex", "cycle_index", Some("cycle")),
    ("pubdate", "pubdate", None),
    ("tags", "tags", None),
    ("languages", "languages", None),
    ("summary", "summary", None),
    ("wrongIdentifiers", "wrong_identifiers", None),
];

/// What is said of the summary: nothing but which one it is, if any. Its text is never taken.
fn checked_summary(field: &str, value: &Value, evidence: &Evidence) -> AppResult<Value> {
    let Some(key) = value.as_str() else {
        return match (value.is_null(), evidence.current.comments_len) {
            (true, 0) => Err(refused(field, "the card has none")),
            (true, _) => Ok(Value::Null),
            _ => Err(refused(field, "null, \"none\" or a `summaryKey` is asked for")),
        };
    };
    match key == NO_SUMMARY || summaries::given(evidence).iter().any(|s| s.key == key) {
        true => Ok(json!(key)),
        false => Err(refused(field, "not a `summaryKey` of what the sources gave for this book: a summary's text is never taken from an assistant")),
    }
}

/// The identifiers said to be another book's: each one the card has, by its kind and its value.
fn checked_identifiers(field: &str, value: &Value, current: &Current) -> AppResult<Value> {
    let said = value.as_object().filter(|said| !said.is_empty()).ok_or_else(|| refused(field, "an object is asked for: a kind, then the value the card has"))?;
    let mut out = Map::new();
    for (kind, value) in said {
        let value = plain(value.as_str().unwrap_or(""));
        // (as the assistant was given them: made plain)
        let known = current.identifiers.iter().find(|(has, is)| plain(has) == plain(kind) && plain(is) == value);
        let (kind, value) = known.ok_or_else(|| refused(field, format!("the card has no \"{}\" that is \"{}\"", shown(kind), shown(&value))))?;
        out.insert(kind.clone(), json!(value));
    }
    Ok(out.into())
}

/// The value of one field, checked, as the scripts' file holds it.
fn checked_value(field: &str, value: &Value, evidence: &Evidence) -> AppResult<Value> {
    let current = &evidence.current;
    let string = || value.as_str().ok_or_else(|| refused(field, "a text is asked for"));
    let list = |most: usize| -> AppResult<Vec<String>> {
        let values: Option<Vec<String>> = value.as_array().and_then(|a| a.iter().map(|v| v.as_str().map(String::from)).collect());
        texts(field, &values.ok_or_else(|| refused(field, "a list of texts is asked for"))?, most)
    };
    let filled = |values: Vec<String>| if values.is_empty() { Err(refused(field, "empty")) } else { Ok(json!(values)) };
    match field {
        "title" => Ok(json!(text(field, string()?, TITLE)?)),
        "summary" => checked_summary(field, value, evidence),
        "wrongIdentifiers" => checked_identifiers(field, value, current),
        "authors" => filled(list(NAME)?),
        "series" if value.is_null() => Ok(Value::Null),
        // (writing a batch leaves the cycle of a book that has one: only the user takes it away)
        "cycle" if value.is_null() && none(&current.cycle) => Ok(Value::Null),
        "cycle" if value.is_null() => Err(refused(field, "the book has one, which only the user takes away")),
        "series" | "cycle" => Ok(json!(text(field, string()?, NAME)?)),
        // (no number: in the series all the same, which is not being its first)
        "seriesIndex" | "cycleIndex" if value.is_null() => Ok(Value::Null),
        "seriesIndex" | "cycleIndex" => Ok(json!(number(field, value.as_f64().ok_or_else(|| refused(field, "a number is asked for"))?)?)),
        "pubdate" => Ok(json!(date(field, string()?)?)),
        "tags" => Ok(json!(list(TAG)?)),
        _ => {
            let mut codes: Vec<String> = Vec::new();
            for code in list(TAG)? {
                let code = language(field, &code)?;
                if !codes.contains(&code) {
                    codes.push(code);
                }
            }
            filled(codes)
        }
    }
}

/// A proposal, checked, as the batch keeps it (an entry of `overrides.json`). `engine` is what the
/// engine proposes without it: a number alone goes with the series it found.
pub fn checked(proposal: &Proposal, evidence: &Evidence, engine: &Proposed) -> AppResult<Value> {
    let current = &evidence.current;
    let mut proposed = Map::new();
    let mut sources = Map::new();
    for (field, value) in &proposal.proposed {
        let Some((_, name, stand_in)) = FIELDS.iter().find(|(known, _, _)| known == field) else {
            return Err(refused(&shown(field), "not a field an assistant proposes"));
        };
        let kept = checked_value(field, value, evidence)?;
        let why = [Some(field.as_str()), *stand_in].into_iter().flatten().filter_map(|k| proposal.reasons.get(k)).map(|r| reason(r)).find(|r| !r.is_empty());
        sources.insert(name.to_string(), json!(why.ok_or_else(|| refused(field, "a reason is asked for (reasons)"))?));
        proposed.insert(name.to_string(), kept);
    }
    // a number goes with a name: the one proposed, else the one the engine found, else the book's
    // (and so does saying that there is none)
    let named = |field: &str, found: bool| proposed.get(field).map_or(found, |v| !v.is_null());
    if proposed.contains_key("series_index") && !named("series", !none(&engine.series)) {
        return Err(refused("seriesIndex", "a number without its series"));
    }
    if proposed.contains_key("cycle_index") && !named("cycle", !none(&engine.cycle) || !none(&current.cycle)) {
        return Err(refused("cycleIndex", "a number without its cycle"));
    }
    if proposal.drop_flags.len() > LIST {
        return Err(refused("dropFlags", format!("{LIST} at most")));
    }
    if let Some(odd) = proposal.drop_flags.iter().find(|code| code.is_empty() || code.len() > TAG || !code.chars().all(|c| c.is_ascii_alphanumeric())) {
        return Err(refused("dropFlags", format!("\"{}\" is not a flag's code", shown(odd))));
    }
    let notes: Vec<String> = proposal.note.as_deref().map(reason).filter(|n| !n.is_empty()).into_iter().collect();
    Ok(json!({ "assistant": true, "proposed": proposed, "sources": sources, "notes": notes, "drop_flags": proposal.drop_flags }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (what the sources gave does not matter to most fields)
    fn checked(proposal: &Proposal, current: &Current, engine: &Proposed) -> AppResult<Value> {
        super::checked(proposal, &Evidence { current: current.clone(), ..Default::default() }, engine)
    }

    fn said(proposed: Value) -> Proposal {
        let reasons = FIELDS.iter().map(|(field, _, _)| (field.to_string(), format!("why {field}"))).collect();
        Proposal { proposed: proposed.as_object().unwrap().clone(), reasons, ..Default::default() }
    }

    fn detail(proposal: &Proposal, current: &Current, engine: &Proposed) -> String {
        let error = checked(proposal, current, engine).unwrap_err();
        assert_eq!(error.code, "proposalRefused");
        error.detail
    }

    #[test]
    fn a_value_the_engine_does_not_take_is_refused_by_its_field() {
        let (current, engine) = (Current::default(), Proposed::default());
        for (value, field) in [
            (json!({ "title": "  " }), "title"),
            (json!({ "title": 4 }), "title"),
            (json!({ "title": null }), "title"),
            (json!({ "title": "x".repeat(301) }), "title"),
            (json!({ "authors": "Terry Pratchett" }), "authors"),
            (json!({ "authors": [] }), "authors"),
            (json!({ "authors": ["Terry Pratchett", 3] }), "authors"),
            (json!({ "series": ["Discworld"] }), "series"),
            (json!({ "series": "Discworld", "seriesIndex": "4" }), "seriesIndex"),
            (json!({ "series": "Discworld", "seriesIndex": -1 }), "seriesIndex"),
            (json!({ "series": "Discworld", "seriesIndex": 1e9 }), "seriesIndex"),
            (json!({ "seriesIndex": 4 }), "seriesIndex"),
            (json!({ "series": null, "seriesIndex": 4 }), "seriesIndex"),
            (json!({ "cycleIndex": 4 }), "cycleIndex"),
            (json!({ "pubdate": "soon" }), "pubdate"),
            (json!({ "pubdate": 1987 }), "pubdate"),
            (json!({ "pubdate": "1987-13" }), "pubdate"),
            (json!({ "pubdate": "1987-02-29" }), "pubdate"),
            (json!({ "pubdate": null }), "pubdate"),
            (json!({ "tags": ["x".repeat(61)] }), "tags"),
            (json!({ "tags": vec!["Fantasy"; 31] }), "tags"),
            (json!({ "languages": ["klingon"] }), "languages"),
            (json!({ "languages": ["xqz"] }), "languages"),
            (json!({ "languages": [] }), "languages"),
            (json!({ "publisher": "Gollancz" }), "publisher"),
            (json!({ "commentsHtml": "<b>x</b>" }), "commentsHtml"),
        ] {
            let detail = detail(&said(value.clone()), &current, &engine);
            assert!(detail.starts_with(&format!("{field}: ")), "{value}: {detail}");
        }
        // a reason for each field; a number goes by its series' reason
        let only = HashMap::from([("series".to_string(), "the title page says so".to_string())]);
        let silent = Proposal { reasons: only.clone(), ..said(json!({ "title": "Mort" })) };
        assert!(detail(&silent, &current, &engine).starts_with("title: "));
        let by_series = Proposal { reasons: only, ..said(json!({ "series": "Discworld", "seriesIndex": 4 })) };
        assert_eq!(checked(&by_series, &current, &engine).unwrap()["sources"], json!({ "series": "the title page says so", "series_index": "the title page says so" }));
        let odd = Proposal { drop_flags: vec!["not a code".into()], ..Default::default() };
        assert!(detail(&odd, &current, &engine).starts_with("dropFlags: "));
        // the cycle a book has is not taken away by a proposal, which writing it would not do
        let has = Current { cycle: Some("Death".into()), ..Default::default() };
        assert!(detail(&said(json!({ "cycle": null })), &has, &engine).starts_with("cycle: "));
        assert!(checked(&said(json!({ "cycle": null })), &current, &engine).is_ok());
        assert!(checked(&said(json!({ "cycleIndex": 4 })), &has, &engine).is_ok());
        assert!(checked(&said(json!({ "pubdate": "2000-02-29" })), &current, &engine).is_ok());
    }

    #[test]
    fn a_number_may_be_said_absent_and_nought_is_a_number() {
        let (current, engine) = (Current::default(), Proposed::default());
        // in the series, without a number: kept as said, by the series' reason
        let only = HashMap::from([("series".to_string(), "Hardcover lists it there without a number".to_string())]);
        let unnumbered = Proposal { reasons: only, ..said(json!({ "series": "Warhammer Chronicles", "seriesIndex": null })) };
        let kept = checked(&unnumbered, &current, &engine).unwrap();
        assert_eq!(kept["proposed"], json!({ "series": "Warhammer Chronicles", "series_index": null }));
        assert_eq!(kept["sources"]["series_index"], json!("Hardcover lists it there without a number"));
        // read back as the engine reads the scripts' decisions: said, and said to be none
        let read = super::super::evidence::read_overrides(json!({ "7": kept }));
        assert!(read[&7].proposed.contains_key("series_index") && read[&7].proposed["series_index"].is_null());
        // nought is a number like another, and stays one
        let prequel = checked(&said(json!({ "series": "Discworld", "seriesIndex": 0 })), &current, &engine).unwrap();
        assert_eq!(prequel["proposed"]["series_index"], json!(0.0));
        // "no number" goes with a series too: the one proposed, the engine's, or (a cycle) the book's
        assert!(detail(&said(json!({ "seriesIndex": null })), &current, &engine).starts_with("seriesIndex: "));
        assert!(detail(&said(json!({ "series": null, "seriesIndex": null })), &current, &engine).starts_with("seriesIndex: "));
        let found = Proposed { series: Some("Discworld".into()), series_index: Some(1.0), ..Default::default() };
        assert!(checked(&said(json!({ "seriesIndex": null })), &current, &found).is_ok());
        let has = Current { cycle: Some("Death".into()), ..Default::default() };
        assert_eq!(checked(&said(json!({ "cycleIndex": null })), &has, &engine).unwrap()["proposed"], json!({ "cycle_index": null }));
        assert!(detail(&said(json!({ "cycleIndex": null })), &current, &engine).starts_with("cycleIndex: "));
    }

    #[test]
    fn a_value_taken_is_made_plain_and_kept_as_the_scripts_keep_theirs() {
        let reasons = [("title", "x".repeat(2_000)), ("pubdate", "a".into()), ("languages", "b".into()), ("series", "c".into())];
        let proposal = Proposal {
            note: Some("  From the\u{202e} copyright\npage. ".into()),
            drop_flags: vec!["notInIsfdb".into()],
            reasons: reasons.into_iter().map(|(field, why)| (field.to_string(), why)).collect(),
            ..said(json!({ "title": "  Le  phare\tdes sables ", "pubdate": "1979-02", "languages": ["fre", "fr", "en-US"], "series": null }))
        };
        let kept = checked(&proposal, &Current::default(), &Proposed::default()).unwrap();
        assert_eq!(kept["proposed"], json!({ "title": "Le phare des sables", "pubdate": "1979-02-01", "languages": ["fra", "eng"], "series": null }));
        assert_eq!((&kept["assistant"], &kept["notes"], &kept["drop_flags"]), (&json!(true), &json!(["From the copyright page."]), &json!(["notInIsfdb"])));
        assert_eq!(kept["sources"]["title"].as_str().unwrap().chars().count(), REASON);
        // read back as the engine reads the scripts' decisions
        let read = super::super::evidence::read_overrides(json!({ "7": kept }));
        assert!(read[&7].assistant && read[&7].proposed["series"].is_null());
    }

    #[test]
    fn a_summary_is_picked_or_taken_away_and_never_written() {
        let long = "The keeper went down to the estuary. ".repeat(6);
        let evidence = |summary: usize| -> Evidence {
            serde_json::from_value(json!({
                "id": 7, "current": { "id": 7, "languages": ["eng"], "comments_len": summary },
                "apple": [{ "store": "us", "trackId": 3, "description": long }, { "store": "gb", "trackId": 4, "description": "Too short." }],
            }))
            .unwrap()
        };
        let engine = Proposed::default();
        let kept = |value: Value, card: usize| super::checked(&said(json!({ "summary": value })), &evidence(card), &engine);
        for (value, card) in [(Value::Null, 640), (json!("none"), 640), (json!("none"), 0), (json!("apple:us:3"), 640), (json!("apple:us:3"), 0)] {
            assert_eq!(kept(value.clone(), card).unwrap()["proposed"], json!({ "summary": value }), "{value} {card}");
        }
        // a text, the source's own included; a key of nothing, or of what is no summary; none to take away
        for (value, card) in
            [(json!("A keeper and a lamp."), 640), (json!(long), 640), (json!("apple:us:9"), 640), (json!("apple:gb:4"), 640), (json!(""), 640), (json!(["none"]), 640), (Value::Null, 0)]
        {
            let error = kept(value.clone(), card).unwrap_err();
            assert!(error.code == "proposalRefused" && error.detail.starts_with("summary: "), "{value}: {}", error.detail);
        }
        let silent = Proposal { reasons: HashMap::new(), ..said(json!({ "summary": null })) };
        assert!(super::checked(&silent, &evidence(640), &engine).unwrap_err().detail.contains("a reason is asked for"));
    }

    #[test]
    fn an_identifier_said_wrong_is_the_card_s_very_own() {
        let identifiers = [("isbn", "9780306406157"), ("goodreads", "12\u{202e}3")].map(|(kind, id)| (kind.to_string(), id.to_string())).into();
        let current = Current { identifiers, ..Default::default() };
        let engine = Proposed::default();
        let kept = |value: Value| checked(&said(json!({ "wrongIdentifiers": value })), &current, &engine);
        assert_eq!(kept(json!({ "isbn": " 9780306406157 " })).unwrap()["proposed"], json!({ "wrong_identifiers": { "isbn": "9780306406157" } }));
        // as it was given to the assistant, kept as the card has it
        assert_eq!(kept(json!({ "goodreads": "123" })).unwrap()["proposed"], json!({ "wrong_identifiers": { "goodreads": "12\u{202e}3" } }));
        // another value is no new one to put there; one the card does not have; nothing said
        for wrong in [json!({ "isbn": "9780552131063" }), json!({ "isbn": "9780306406157", "asin": "B000" }), json!({ "isbn": null }), json!({}), json!("isbn"), json!(["isbn"]), Value::Null] {
            let error = kept(wrong.clone()).unwrap_err();
            assert!(error.code == "proposalRefused" && error.detail.starts_with("wrongIdentifiers: "), "{wrong}: {}", error.detail);
        }
    }

    #[test]
    fn a_guess_is_checked_as_a_proposal_is() {
        let guess: Guess = serde_json::from_value(json!({ "title": " Mort ", "authors": ["Terry Pratchett"], "series": "Discworld", "seriesIndex": 4, "kind": "novel", "pubdate": "1987" })).unwrap();
        let kept = checked_guess(&guess, &Current::default()).unwrap();
        assert_eq!((kept.title.as_str(), kept.series_index, kept.pubdate.as_deref()), ("Mort", Some(4.0), Some("1987-01-01")));
        // written for the engine as the scripts write it
        assert_eq!(serde_json::to_value(&kept).unwrap()["series_index"], json!(4.0));
        for (bad, field) in [
            (Guess { title: " ".into(), ..guess.clone() }, "title"),
            (Guess { authors: vec![], ..guess.clone() }, "authors"),
            (Guess { series: None, ..guess.clone() }, "seriesIndex"),
            (Guess { cycle_index: Some(2.0), ..guess.clone() }, "cycleIndex"),
            (Guess { series_index: Some(f64::NAN), ..guess.clone() }, "seriesIndex"),
            (Guess { pubdate: Some("soon".into()), ..guess.clone() }, "pubdate"),
            (Guess { kind: "poem".into(), ..guess.clone() }, "kind"),
            (Guess { tags: vec!["x".repeat(61)], ..guess.clone() }, "tags"),
        ] {
            let error = checked_guess(&bad, &Current::default()).unwrap_err();
            assert_eq!((error.code, error.detail.split(':').next()), ("proposalRefused", Some(field)), "{}", error.detail);
        }
    }
}
