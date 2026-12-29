//! A saga put in order by an assistant (docs/CONNECTOR.md, decision 13): a batch of "To organize"
//! made without asking the sources about each book. Of a book only the series, the cycle and their
//! numbers are proposed, each as the assistant's with its reason, beside the place every source's
//! list gives it (`series_search`). It is reviewed, written and taken back as any batch is.
//!
//! One field of the card holds the saga's number, the same for every book: the cycle's when the
//! books keep their sub-series, else the series'. Its name there is the saga's.

use super::evidence::{Evidence, Override};
use super::proposal::{self, Proposal};
use super::{Decision, ListPlace, Message, Proposed, SortConfig, arbitrate};
use crate::error::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap};

pub const CYCLE: &str = "cycle";
pub const SERIES: &str = "series";
/// What an order's numbers may be: the order of publication, the story's, a list's own.
const NUMBERS: [&str; 3] = ["published", "story", "listed"];
/// The fields of a card an order touches.
const FIELDS: [&str; 4] = ["series", "seriesIndex", "cycle", "cycleIndex"];
/// What an assistant says it read: so many texts, each of a length.
pub(super) const READ: usize = 40;
const READ_LENGTH: usize = 300;

/// The order a batch proposes.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Order {
    /// The saga's name, as the card's field has it.
    pub name: String,
    /// Which field of the card holds the saga's number: `cycle` or `series`.
    pub field: String,
    /// `published`, `story` or `listed`.
    pub numbers: String,
    /// What the assistant says it read. Shown, never opened.
    pub read: Vec<String>,
    /// The sources' lists it is set beside.
    pub lists: Vec<OrderList>,
    /// The names these lists were read under, when they are not the saga's.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub listed_as: Vec<String>,
}

/// A source's list, as the review names it: by its source and its name.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct OrderList {
    pub source: String,
    pub name: String,
    /// `listed`, or `none` when it numbers nothing.
    pub numbers: String,
    /// How many works it has.
    pub works: usize,
}

/// An order as an assistant proposes it, in one call or in several (`batch`).
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct OrderProposed {
    pub name: String,
    pub numbers: String,
    /// By the books' numbers in the library: `series`, `seriesIndex`, `cycle`, `cycleIndex` and
    /// `reason`. As they were said, so that what is wrong is refused by its field, for its book alone.
    pub books: BTreeMap<i64, Map<String, Value>>,
    pub read: Vec<String>,
    /// A batch of the same order, to add to.
    pub batch: Option<String>,
    /// The names the sources' lists were read under, when they are not the saga's (its name in
    /// another language, the world it is part of).
    pub listed_as: Vec<String>,
}

fn refused(what: &str, why: impl std::fmt::Display) -> AppError {
    AppError::new("proposalRefused", format!("{what}: {why}"))
}

/// The order said, checked but for its lists: its name, what its numbers are, the field that holds
/// them, what was read. A call where some books have a cycle and others none is refused whole: the
/// saga's number would be in one field here and in another there.
pub fn checked(said: &OrderProposed, config: &SortConfig) -> AppResult<Order> {
    let has = |book: &Map<String, Value>| ["cycle", "cycleIndex"].iter().any(|field| book.get(*field).is_some_and(|value| !value.is_null()));
    let with = said.books.values().filter(|book| has(book)).count();
    if with != 0 && with != said.books.len() {
        return Err(refused(
            "books",
            format!("{with} have a cycle and {} have none: the saga's number goes in one field, the cycle's for every book or the series' for every book", said.books.len() - with),
        ));
    }
    let field = if with > 0 { CYCLE } else { SERIES };
    let name = proposal::name("name", &said.name)?;
    if !NUMBERS.contains(&said.numbers.as_str()) {
        return Err(refused("numbers", format!("must be one of {}", NUMBERS.join(", "))));
    }
    let read = said.read.iter().map(|text| proposal::cut(text, READ_LENGTH)).filter(|text| !text.is_empty()).take(READ).collect();
    Ok(Order {
        // (a series' name goes by the user's rules, as it will in each book)
        name: if field == SERIES { arbitrate::own_name(config, &name).unwrap_or(name) } else { name },
        field: field.into(),
        numbers: said.numbers.clone(),
        read,
        lists: Vec::new(),
        listed_as: said.listed_as.iter().map(|name| proposal::cut(name, READ_LENGTH)).filter(|name| !name.is_empty()).take(READ).collect(),
    })
}

/// What is said of one book of an order, as a proposal: its reason stands for each of its fields,
/// and the saga's name is given to one that says only its number.
pub fn proposal_of(order: &Order, said: &Map<String, Value>) -> AppResult<Proposal> {
    if let Some(odd) = said.keys().find(|key| *key != "reason" && !FIELDS.contains(&key.as_str())) {
        return Err(refused(&proposal::cut(odd, 40), format!("not a field of an order, which has: {}, reason", FIELDS.join(", "))));
    }
    let reason = said.get("reason").and_then(Value::as_str).map(proposal::reason).filter(|reason| !reason.is_empty()).ok_or_else(|| refused("reason", "each book needs one"))?;
    let mut proposed: Map<String, Value> = said.iter().filter(|(key, value)| *key != "reason" && !value.is_null()).map(|(key, value)| (key.clone(), value.clone())).collect();
    proposed.entry(order.field.clone()).or_insert_with(|| json!(order.name));
    let reasons: HashMap<String, String> = proposed.keys().map(|field| (field.clone(), reason.clone())).collect();
    Ok(Proposal { proposed, reasons, ..Default::default() })
}

/// The words of an assistant about a book of an order, as the batch keeps them. No other field of
/// the book may be among them: the review of an order does not show it.
pub fn checked_words(order: &Order, words: &Proposal, evidence: &Evidence) -> AppResult<Value> {
    if let Some(odd) = words.proposed.keys().find(|field| !FIELDS.contains(&field.as_str())) {
        return Err(refused(&proposal::cut(odd, 40), format!("an order can only propose {}", FIELDS.join(", "))));
    }
    let other = if order.field == CYCLE { None } else { words.proposed.get("cycle").or(words.proposed.get("cycleIndex")).filter(|value| !value.is_null()) };
    if other.is_some() {
        return Err(refused("cycle", "this order's numbers are the series'"));
    }
    if let Some(named) = words.proposed.get(&order.field)
        && named.as_str().map(proposal::plain).as_deref() != Some(order.name.as_str())
    {
        return Err(refused(&order.field, format!("the order is \"{}\"'s, and so is the name to give here", order.name)));
    }
    proposal::checked(words, evidence, &as_the_card(evidence))
}

/// The book as its card has it: what an order proposes of every field it says nothing of.
fn as_the_card(evidence: &Evidence) -> Proposed {
    let card = &evidence.current;
    Proposed {
        title: card.title.clone(),
        authors: card.authors.clone(),
        series: card.series.clone(),
        series_index: card.series_index,
        pubdate: card.pubdate.clone(),
        cycle: card.cycle.clone(),
        cycle_index: card.cycle_index,
        has_cycle: card.cycle.is_some(),
        languages: card.languages.clone(),
        ..Default::default()
    }
}

/// A book of an order: its card, and on it the assistant's words alone.
pub fn decide(evidence: &Evidence, words: &Override, places: Vec<ListPlace>, config: &SortConfig) -> Decision {
    let card = as_the_card(evidence);
    let mut proposed = card.clone();
    let mut sources = BTreeMap::new();
    let mut flags = Vec::new();
    if words.assistant {
        arbitrate::take_words(&mut proposed, &mut sources, &card, words, evidence, config);
        flags.push(Message::new("aiPlacement").with("note", words.said()));
    }
    // (a series given without a number is written without one, not as its first)
    proposed.unnumbered = proposed.series.is_some() && proposed.series_index.is_none();
    Decision { id: evidence.id, path: evidence.current.path.clone(), current: arbitrate::current_view(&evidence.current), proposed, sources, flags, places, ..Default::default() }
}

/// The fields of a book of an order that keeping it does not write: all those the assistant said
/// nothing of. They are proposed as the card had them when the order was made; the user may have
/// changed one since, and the review would not show it going back.
pub fn left_alone(decision: &Decision) -> Vec<String> {
    let said = |fields: [&str; 2]| fields.iter().any(|field| decision.sources.contains_key(*field));
    let mut out: Vec<String> = ["title", "authors", "pubdate", "comments", "tags", "languages"].map(String::from).into();
    out.extend([(SERIES, ["series", "seriesIndex"]), (CYCLE, ["cycle", "cycleIndex"])].into_iter().filter(|(_, fields)| !said(*fields)).map(|(field, _)| field.to_string()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(books: Value) -> OrderProposed {
        serde_json::from_value(json!({ "name": " The  Estuary ", "numbers": "story", "books": books, "read": ["ISFDB", " ", "https://books.example/estuary"] })).unwrap()
    }

    fn evidence(current: Value) -> Evidence {
        serde_json::from_value(json!({ "id": 4, "current": current })).unwrap()
    }

    fn words(order: &Order, said: Value, of: &Evidence) -> AppResult<Override> {
        let kept = checked_words(order, &proposal_of(order, said.as_object().unwrap())?, of)?;
        Ok(serde_json::from_value(kept).unwrap())
    }

    #[test]
    fn one_field_holds_the_sagas_number_for_every_book() {
        let config = SortConfig::default();
        let cycle = checked(&said(json!({ "1": { "cycleIndex": 1 }, "2": { "cycle": "The Estuary", "cycleIndex": 2, "series": "Tides" } })), &config).unwrap();
        assert_eq!((cycle.name.as_str(), cycle.field.as_str(), cycle.read.len()), ("The Estuary", CYCLE, 2));
        assert_eq!(checked(&said(json!({ "1": { "seriesIndex": 1 }, "2": { "series": "The Estuary", "cycle": null } })), &config).unwrap().field, SERIES);
        let mixed = checked(&said(json!({ "1": { "cycleIndex": 1 }, "2": { "seriesIndex": 2 }, "3": { "seriesIndex": 3 } })), &config).unwrap_err();
        assert!(mixed.code == "proposalRefused" && mixed.detail.starts_with("books: 1 have a cycle and 2 have none"), "{}", mixed.detail);
        let mut odd = said(json!({ "1": { "seriesIndex": 1 } }));
        odd.numbers = "chronological".into();
        assert_eq!(checked(&odd, &config).unwrap_err().detail, "numbers: must be one of published, story, listed");
        odd = said(json!({}));
        odd.name = " ".into();
        assert!(checked(&odd, &config).unwrap_err().detail.starts_with("name: "));
        // the user's own name for the series is the order's
        let mine = SortConfig { own_rules: true, series_aliases: HashMap::from([("the estuary".to_string(), "L'Estuaire".to_string())]), ..Default::default() };
        assert_eq!(checked(&said(json!({ "1": { "seriesIndex": 1 } })), &mine).unwrap().name, "L'Estuaire");
    }

    #[test]
    fn what_is_wrong_of_a_book_is_refused_by_its_field() {
        let order = Order { name: "The Estuary".into(), field: CYCLE.into(), numbers: "story".into(), ..Default::default() };
        let card = evidence(json!({ "title": "Low Water" }));
        for (said, field) in [
            (json!({ "cycleIndex": "third", "reason": "Why." }), "cycleIndex: "),
            (json!({ "cycleIndex": -1, "reason": "Why." }), "cycleIndex: "),
            (json!({ "cycle": "Elsewhere", "cycleIndex": 1, "reason": "Why." }), "cycle: "),
            (json!({ "cycleIndex": 1 }), "reason: "),
            (json!({ "cycleIndex": 1, "seriesIndex": 1, "reason": "Why." }), "seriesIndex: a number without its series"),
            (json!({ "cycleIndex": 1, "title": "High Water", "reason": "Why." }), "title: "),
        ] {
            let error = words(&order, said, &card).unwrap_err();
            assert!(error.code == "proposalRefused" && error.detail.starts_with(field), "{field}: {}", error.detail);
        }
        let of_series = Order { field: SERIES.into(), ..order };
        assert!(words(&of_series, json!({ "seriesIndex": 1, "cycleIndex": 2, "reason": "Why." }), &card).unwrap_err().detail.starts_with("cycle: "));
    }

    /// C15's [thought], tried first: decided from its card alone, a book comes out with every other
    /// field as it was, whatever the engine would have made of it (a number in the title, a series
    /// named after its world, no summary, no tag, no language).
    #[test]
    fn every_other_field_is_as_the_card_has_it() {
        let order = Order { name: "The Estuary".into(), field: CYCLE.into(), numbers: "story".into(), ..Default::default() };
        let card = evidence(
            json!({ "title": "Low Water [3]", "authors": ["Vale, Ada"], "series": "The Estuary: Tides", "series_index": 3, "pubdate": "1990", "tags": ["Mine"], "languages": ["xx"], "comments_len": 0, "path": "A/L" }),
        );
        let config = SortConfig { own_rules: true, tags: Some(Default::default()), today: Some("2026-12-23".into()), ..Default::default() };
        let words = words(&order, json!({ "cycleIndex": 2.5, "reason": "Between the second and the third." }), &card).unwrap();
        let d = decide(&card, &words, vec![], &config);
        let p = &d.proposed;
        assert_eq!((p.title.as_str(), &p.authors, p.series.as_deref(), p.series_index), ("Low Water [3]", &vec!["Vale, Ada".to_string()], Some("The Estuary: Tides"), Some(3.0)));
        assert_eq!((p.pubdate.as_deref(), p.comments_html.is_none(), p.tags.is_none(), &p.languages), (Some("1990"), true, true, &vec!["xx".to_string()]));
        assert_eq!((p.cycle.as_deref(), p.cycle_index), (Some("The Estuary"), Some(2.5)));
        let why = vec![Message::assistant("Between the second and the third.")];
        assert_eq!(d.sources, BTreeMap::from([("cycle".to_string(), why)]));
        assert_eq!(d.flags.iter().map(|f| f.code.as_str()).collect::<Vec<_>>(), ["aiPlacement"]);
        assert!(d.notes.is_empty() && !d.tags_replace && d.covers.is_empty());
        assert_eq!(left_alone(&d), ["title", "authors", "pubdate", "comments", "tags", "languages", "series"]);
    }
}
