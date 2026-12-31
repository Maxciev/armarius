//! What the user's own fields hold (docs/OWN-FIELDS.md), which an assistant is given by `book_get`
//! once a switch of its own is on, and not before.

use super::*;
use crate::folder::fields::{self, Kind};

/// `made`, with a field of each kind; the book `card-20` has them all, and one of a field removed.
fn with_fields(name: &str) -> Made {
    let made = made(name);
    let make = |name: &str, kind: Kind, choices: Option<&[String]>| fields::create(&made.library, name, kind, choices, 0).unwrap().pop().unwrap().id;
    let filled = [
        (make("Pages", Kind::Number, None), json!(312)),
        (make("Lent on", Kind::Date, None), json!("2026-11-03")),
        (make("Signed", Kind::YesNo, None), json!(false)),
        (make("Moods", Kind::List, None), json!(["wistful", "slow"])),
        (make("Binding", Kind::Choice, Some(&["Clothbound".into(), "Paper".into()])), json!("Clothbound")),
        (make("Secret", Kind::Text, None), json!("under the stairs")),
        ("f-00000000".into(), json!("of no field known here")),
    ];
    let dir = made.library.join("Ada Lune").join("Lantern 20");
    let mut card = Card::read(&dir).unwrap();
    card.fields.extend(filled.clone());
    card.write(&dir).unwrap();
    fields::remove(&made.library, &filled[5].0, 0).unwrap();
    crate::folder::index::scan(&made.library, &made.data, |_, _| {}).unwrap();
    made
}

/// The words the fields of `card-20` hold.
const HELD: [&str; 9] = ["attic", "312", "2026-11-03", "wistful", "Clothbound", "under the stairs", "of no field", "Shelf", "Moods"];

#[test]
fn what_the_fields_hold_is_given_only_while_its_switch_is_on() {
    let made = with_fields("own-fields");
    let (connector, _) = connector(&made.data);
    connector.follow(&everything_on());
    let mut assistant = Assistant::at(&made.data, Revision::Of2025);
    let book = json!({ "book": "card-20" });

    // turned on as the connector comes, then with every other switch on: nothing of them, by any tool that reads the library
    let but_it = ConnectorSettings { areas: ConnectorAreas { fields: false, ..everything_on().areas }, ..everything_on() };
    for off in [ConnectorSettings { on: true, ..Default::default() }, but_it.clone()] {
        connector.follow(&off);
        let card = assistant.call("book_get", book.clone()).unwrap();
        assert!(card.get("fields").is_none() && card.get("leftOut").is_none(), "{card}");
        for (tool, asked) in [("book_get", book.clone()), ("book_first_lines", book.clone()), ("library_overview", json!({})), ("books_find", json!({ "text": "shelf:attic pages:>300" }))] {
            let said = assistant.call(tool, asked).unwrap().to_string();
            assert!(HELD.iter().all(|held| !said.contains(held)), "{tool}: {said}");
        }
        // (that a book answers is said, as in the search box: a guess is confirmed, and no value is given)
        assert_eq!(assistant.call("books_find", json!({ "text": "pages:>311 pages:<313" })).unwrap()["total"], 1);
    }

    // on: each field the library has, in its order; not one removed, nor one it does not know
    connector.follow(&everything_on());
    let raw = assistant.ask("tools/call", json!({ "name": "book_get", "arguments": book }))["result"]["structuredContent"].take();
    assert_eq!(
        raw["fields"],
        json!([
            { "name": "Shelf", "kind": "text", "value": "The attic" },
            { "name": "Pages", "kind": "number", "value": 312 },
            { "name": "Lent on", "kind": "date", "value": "2026-11-03" },
            { "name": "Signed", "kind": "yesNo", "value": false },
            { "name": "Moods", "kind": "list", "value": ["wistful", "slow"] },
            { "name": "Binding", "kind": "choice", "value": "Clothbound" },
        ])
    );
    let others = raw[written::FIELD]["fields"].as_array().unwrap();
    assert!(others.contains(&json!("fields.name")) && others.contains(&json!("fields.value")) && !others.contains(&json!("fields")), "{others:?}");
    // a book that has none of them says so, and is not taken for a refusal
    assert_eq!(assistant.call("book_get", json!({ "book": "card-07" })).unwrap()["fields"], json!([]));

    // off again, from the next call; and with everything
    connector.follow(&but_it);
    assert!(assistant.call("book_get", book.clone()).unwrap().get("fields").is_none());
    connector.follow(&everything_on());
    *connector.shared.settings.write().unwrap() = ConnectorSettings { on: false, ..everything_on() };
    assert_eq!(assistant.refusal("book_get", book).0, "connectorClosed");
}

#[test]
fn a_list_of_fields_that_cannot_be_read_hides_no_book() {
    let made = with_fields("own-fields-damaged");
    std::fs::write(fields::path(&made.library), "{ \"version\": 1, \"fie").unwrap();
    let (connector, _) = connector(&made.data);
    connector.follow(&everything_on());
    let mut assistant = Assistant::at(&made.data, Revision::Of2026);
    let card = assistant.call("book_get", json!({ "book": "card-20" })).unwrap();
    assert_eq!((&card["title"], &card["leftOut"], card.get("fields")), (&json!("Lantern 20"), &json!(["fields"]), None));
    connector.follow(&ConnectorSettings { on: true, ..Default::default() });
    assert!(assistant.call("book_get", json!({ "book": "card-20" })).unwrap().get("leftOut").is_none());
}
