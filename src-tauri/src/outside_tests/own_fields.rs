//! The fields of one's own, through what the window calls: a value of each kind written, read,
//! filtered, searched and put in order; a field removed and brought back; a card written by an
//! Armarius that does not know them; two versions of a card; calibre's columns taken in and
//! brought later (docs/OWN-FIELDS.md).

use super::{Made, library_of, scratch};
use crate::calibre;
use crate::error::AppResult;
use crate::folder::card::{CARD_FILE, Card};
use crate::folder::create::tests::calibre_library;
use crate::folder::edit::{self, Chosen, Edit};
use crate::folder::fields::{self, Kind};
use crate::folder::find::{self, Filters, Question};
use crate::folder::undo::{self, Turned, Way, What};
use crate::folder::{adopt, columns, found, index};
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

const NOW: i64 = 1_797_000_000;

struct Place {
    root: PathBuf,
    library: PathBuf,
    data: PathBuf,
}

impl Drop for Place {
    fn drop(&mut self) {
        index::close(&self.data);
        let _ = fs::remove_dir_all(&self.root);
    }
}

impl Place {
    /// Four books, scanned: Alpha, Beta, Delta, Gamma.
    fn new(name: &str) -> Place {
        let root = scratch(&format!("own-{name}"));
        let made = |id, title| Made { id, title, author: "Ann Author", cover: None };
        let (library, data) = library_of(&root, &[made("a", "Alpha"), made("b", "Beta"), made("d", "Delta"), made("g", "Gamma")]);
        index::scan(&library, &data, |_, _| {}).unwrap();
        Place { root, library, data }
    }

    /// Makes a field, the index told as the commands tell it.
    fn field(&self, name: &str, kind: Kind, choices: &[&str]) -> String {
        let choices: Vec<String> = choices.iter().map(|c| c.to_string()).collect();
        let all = fields::create(&self.library, name, kind, Some(&choices), NOW).unwrap();
        index::fields_changed(&self.library, &self.data).unwrap();
        all.last().unwrap().id.clone()
    }

    fn id(&self, title: &str) -> i64 {
        index::load(&self.data).unwrap().iter().find(|b| b.title == title).unwrap().id
    }

    fn chosen(&self, title: &str) -> Chosen {
        let id = self.id(title);
        Chosen { id, uuid: edit::details(&self.library, &self.data, id).unwrap().book.uuid.unwrap() }
    }

    fn card(&self, title: &str) -> Card {
        Card::read(&self.library.join(index::by_id(&self.data, self.id(title)).unwrap().unwrap().folder)).unwrap()
    }

    /// Writes values into a book through the edit form, the rest as it is.
    fn write(&self, title: &str, values: &[(&str, Value)]) -> AppResult<calibre::Book> {
        let mut noted = Vec::new();
        self.write_noted(title, values, &mut noted)
    }

    fn write_noted(&self, title: &str, values: &[(&str, Value)], noted: &mut Vec<Way>) -> AppResult<calibre::Book> {
        let card = self.card(title);
        let own: Map<String, Value> = values.iter().map(|(id, value)| (id.to_string(), value.clone())).collect();
        let mut form = serde_json::to_value(&card).unwrap();
        form["fields"] = Value::Object(own);
        let form: Edit = serde_json::from_value(form).unwrap();
        edit::update_noted(&self.library, &self.data, self.id(title), &form, NOW, noted)
    }

    fn titles(&self, ids: &[i64]) -> Vec<String> {
        let books = index::load(&self.data).unwrap();
        ids.iter().map(|id| books.iter().find(|b| b.id == *id).unwrap().title.clone()).collect()
    }

    /// The titles found by what is typed.
    fn typed(&self, query: &str) -> Vec<String> {
        self.titles(&find::find(&self.data, Some(&self.library), query, &Filters::default(), NOW).unwrap().ids)
    }

    /// The titles a filter of one field keeps, as the window asks it.
    fn filtered(&self, field: &str, filter: Value) -> Vec<String> {
        let question: Question = serde_json::from_value(json!({ "order": "title", "filters": { "fields": { field: filter } } })).unwrap();
        self.titles(&find::ask(&self.data, Some(&self.library), &question, NOW).unwrap().ids)
    }

    fn ordered(&self, field: &str, descending: bool, query: &str) -> Vec<String> {
        let question = Question { query: query.into(), order: format!("field:{field}"), descending, ..Default::default() };
        self.titles(&find::ask(&self.data, Some(&self.library), &question, NOW).unwrap().ids)
    }

    fn note(&self, kind: undo::Kind, ways: Vec<Way>) {
        undo::record(&self.data, &self.library, What { kind, count: 1, name: String::new() }, ways, NOW).unwrap();
    }

    /// Ctrl+Z (`back`), or its contrary.
    fn turn(&self, back: bool) -> Turned {
        undo::turn(&self.library, &self.data, None, back, NOW + 60, &AtomicBool::new(false), &|_, _| {}, &undo::SYSTEM).unwrap()
    }
}

#[test]
fn a_value_of_each_kind_is_written_read_filtered_searched_and_ordered() {
    let at = Place::new("kinds");
    let bought = at.field("Bought at", Kind::Text, &[]);
    let pages = at.field("Pages", Kind::Number, &[]);
    let lent = at.field("Lent on", Kind::Date, &[]);
    let signed = at.field("Signed", Kind::YesNo, &[]);
    let moods = at.field("Moods", Kind::List, &[]);
    let place = at.field("Place", Kind::Choice, &["Attic", "Bedside"]);

    let alpha = at
        .write(
            "Alpha",
            &[
                (&bought, json!("  Librairie de l'Été, Paris ")),
                (&pages, json!(300.0)),
                (&lent, json!("2026-11")),
                (&signed, json!(true)),
                (&moods, json!(["Calm", "Rainy day", "Calm"])),
                (&place, json!("Bedside")),
            ],
        )
        .unwrap();
    at.write("Beta", &[(&bought, json!("Zurich")), (&pages, json!(99.5)), (&lent, json!("2025-02-03")), (&signed, json!(false)), (&moods, json!(["Dark"])), (&place, json!("Attic"))]).unwrap();
    at.write("Gamma", &[(&bought, json!("été")), (&pages, json!(1200))]).unwrap();

    // written tidied on the card, dated and said by hand; the same in the window's line
    let card = at.card("Alpha");
    let expected = json!({ &bought: "Librairie de l'Été, Paris", &pages: 300, &lent: "2026-11-01", &signed: true, &moods: ["Calm", "Rainy day"], &place: "Bedside" });
    assert_eq!(Value::Object(card.fields.clone()), expected);
    assert_eq!(Value::Object(alpha.fields.clone()), expected);
    for id in [&bought, &pages, &lent, &signed, &moods, &place] {
        let name = format!("fields.{id}");
        assert_eq!((card.changed.contains_key(&name), card.sources[&name][0].code.as_str()), (true, "manual"));
    }
    let lines = find::lines(&at.data, Some(&at.library), &[at.id("Alpha"), at.id("Delta")]).unwrap();
    assert_eq!(serde_json::to_value(&lines[0]).unwrap()["fields"], expected);
    assert!(serde_json::to_value(&lines[1]).unwrap().get("fields").is_none(), "absent for a book without any");

    // refused, naming the field: nothing is written
    for (field, value) in [(&pages, json!("many")), (&lent, json!("soon")), (&signed, json!("yes")), (&moods, json!("Calm")), (&place, json!("Cellar")), (&bought, json!("x".repeat(2001)))] {
        assert_eq!(at.write("Delta", &[(field, value.clone())]).unwrap_err().code, "fieldBadValue", "{value}");
    }
    assert_eq!(at.write("Delta", &[("f-00000000", json!("x"))]).unwrap_err().code, "fieldNotFound");
    assert!(at.card("Delta").fields.is_empty());

    // filters
    assert_eq!(at.filtered(&bought, json!({ "is": ["Zurich", "été"] })), ["Beta", "Gamma"]);
    assert_eq!(at.filtered(&moods, json!({ "is": ["Rainy day"] })), ["Alpha"]);
    assert_eq!(at.filtered(&place, json!({ "is": ["Attic"] })), ["Beta"]);
    assert_eq!(at.filtered(&pages, json!({ "from": 300 })), ["Alpha", "Gamma"]);
    assert_eq!(at.filtered(&pages, json!({ "from": 99.5, "to": 300 })), ["Alpha", "Beta"]);
    assert_eq!(at.filtered(&lent, json!({ "to": "2025" })), ["Beta"]);
    assert_eq!(at.filtered(&lent, json!({ "from": "2025-02-04", "to": "2026-11" })), ["Alpha"]);
    assert_eq!(at.filtered(&signed, json!({ "yes": true })), ["Alpha"]);
    assert_eq!(at.filtered(&signed, json!({ "yes": false })), ["Beta"]);
    assert_eq!(at.filtered(&signed, json!({ "filled": false })), ["Delta", "Gamma"]);
    assert_eq!(at.filtered(&pages, json!({ "filled": true })), ["Alpha", "Beta", "Gamma"]);
    assert_eq!(at.filtered(&pages, json!({ "later": "than this version" })).len(), 4);

    // orders: by value, then those without one by title, whichever the way
    assert_eq!(at.ordered(&pages, false, ""), ["Beta", "Alpha", "Gamma", "Delta"]);
    assert_eq!(at.ordered(&pages, true, ""), ["Gamma", "Alpha", "Beta", "Delta"]);
    assert_eq!(at.ordered(&bought, false, ""), ["Gamma", "Alpha", "Beta", "Delta"]);
    assert_eq!(at.ordered(&lent, false, ""), ["Beta", "Alpha", "Delta", "Gamma"]);
    assert_eq!(at.ordered(&lent, true, ""), ["Alpha", "Beta", "Delta", "Gamma"]);
    assert_eq!(at.ordered(&signed, true, ""), ["Alpha", "Beta", "Delta", "Gamma"]);
    assert_eq!(at.ordered(&moods, true, "")[..2], ["Beta", "Alpha"]);
    assert_eq!(at.ordered(&place, false, ""), ["Beta", "Alpha", "Delta", "Gamma"]);
    assert_eq!(at.ordered(&pages, true, "pages:>100"), ["Gamma", "Alpha"]);

    // the search box
    for (query, found) in [
        ("paris", vec!["Alpha"]),
        ("rainy", vec!["Alpha"]),
        ("boughtat:ete", vec!["Alpha", "Gamma"]),
        ("BoughtAt:par", vec!["Alpha"]),
        ("boughtat:rainy", vec![]),
        ("moods:\"rainy day\"", vec!["Alpha"]),
        ("moods:\"day rainy\"", vec![]),
        ("moods:dar", vec!["Beta"]),
        ("place:attic", vec!["Beta"]),
        ("pages:300", vec!["Alpha"]),
        ("pages:>300", vec!["Gamma"]),
        ("pages:300+", vec!["Alpha", "Gamma"]),
        ("pages:<=99.5", vec!["Beta"]),
        ("pages:300..90", vec!["Alpha", "Beta"]),
        ("pages:none", vec!["Delta"]),
        ("-pages:any", vec!["Delta"]),
        ("lenton:2026", vec!["Alpha"]),
        ("lenton:2025-02", vec!["Beta"]),
        ("lenton:>2025", vec!["Alpha"]),
        ("lenton:>=2025", vec!["Alpha", "Beta"]),
        ("lenton:<2026-11-01", vec!["Beta"]),
        ("lenton:2025..2026-11", vec!["Alpha", "Beta"]),
        ("signed:yes", vec!["Alpha"]),
        ("signed:no", vec!["Beta"]),
        ("-signed:yes", vec!["Beta", "Delta", "Gamma"]),
        ("signed:none", vec!["Delta", "Gamma"]),
        ("#signed:yes pages:any", vec!["Alpha"]),
    ] {
        let mut titles = at.typed(query);
        titles.sort();
        assert_eq!(titles, found, "{query}");
    }

    // a field named as one of Armarius's own words is asked with the sign before it
    let rating = at.field("Rating", Kind::Number, &[]);
    at.write("Delta", &[(&rating, json!(17))]).unwrap();
    assert_eq!((at.typed("rating:17").len(), at.typed("#rating:17")), (0, vec!["Delta".to_string()]));

    // what there is to filter by
    let facets = serde_json::to_value(find::facets(&at.data).unwrap()).unwrap();
    assert_eq!(facets["fields"][&moods], json!([{ "value": "Calm", "books": 1 }, { "value": "Dark", "books": 1 }, { "value": "Rainy day", "books": 1 }]));
    assert_eq!(facets["fields"][&signed], json!([{ "value": "no", "books": 1 }, { "value": "yes", "books": 1 }]));
    assert!(facets["fields"].get(&pages).is_none() && facets["fields"].get(&lent).is_none());
    assert_eq!(facets["tags"], json!([]), "the values are no tags");

    // the same in the lists of series, authors and tags
    let list = |query: &str| find::author_list(&at.data, Some(&at.library), &find::GroupQuestion { query: query.into(), order: "name".into(), ..Default::default() }, NOW).unwrap().total;
    assert_eq!((list("pages:300"), list("pages:301")), (1, 0));

    // an index made again from the folder answers the same
    index::close(&at.data);
    fs::remove_file(at.data.join("index.db")).unwrap();
    index::scan(&at.library, &at.data, |_, _| {}).unwrap();
    assert_eq!((at.typed("rainy"), at.ordered(&pages, false, "")), (vec!["Alpha".to_string()], ["Beta", "Alpha", "Gamma", "Delta"].map(String::from).to_vec()));

    // emptied, each in its way
    at.write("Alpha", &[(&bought, json!("  ")), (&pages, Value::Null), (&lent, json!("")), (&signed, Value::Null), (&moods, json!([])), (&place, json!(""))]).unwrap();
    assert!(at.card("Alpha").fields.is_empty());
    assert_eq!((at.typed("rainy").len(), at.filtered(&pages, json!({ "filled": true }))), (0, vec!["Beta".to_string(), "Gamma".to_string()]));
}

#[test]
fn several_books_are_given_one_value_and_ctrl_z_takes_each_back() {
    let at = Place::new("many");
    let lent = at.field("Lent", Kind::YesNo, &[]);
    let place = at.field("Place", Kind::Choice, &["Attic"]);
    at.write("Beta", &[(&place, json!("Attic"))]).unwrap();

    // one book, taken back, done again
    let mut ways = Vec::new();
    at.write_noted("Alpha", &[(&lent, json!(true))], &mut ways).unwrap();
    at.note(undo::Kind::Edit, ways);
    assert_eq!((at.turn(true).count, at.card("Alpha").fields.len(), at.typed("lent:yes").len()), (1, 0, 0));
    assert_eq!((at.turn(false).count, at.typed("lent:yes")), (1, vec!["Alpha".to_string()]));

    // several, one of them emptied at once
    let books = [at.chosen("Alpha"), at.chosen("Beta"), at.chosen("Gamma")];
    let change: edit::Change = serde_json::from_value(json!({ "fields": { &lent: true, &place: null } })).unwrap();
    let done = edit::edit_each(&at.library, &at.data, &books, &change, NOW, &AtomicBool::new(false), &|_, _| {});
    // (Alpha says it already)
    assert_eq!((done.changed.len(), done.failed.len(), done.ways.len()), (2, 0, 2));
    assert!(at.card("Beta").fields.get(&place).is_none());
    at.note(undo::Kind::EditMany, done.ways);
    assert_eq!(at.turn(true).count, 2);
    assert_eq!(Value::Object(at.card("Beta").fields), json!({ &place: "Attic" }));
    assert!(at.card("Gamma").fields.is_empty());

    // a value refused is refused for each book
    let change: edit::Change = serde_json::from_value(json!({ "fields": { &place: "Cellar" } })).unwrap();
    let done = edit::edit_each(&at.library, &at.data, &books, &change, NOW, &AtomicBool::new(false), &|_, _| {});
    assert_eq!((done.changed.len(), done.failed.iter().map(|f| f.error.code).collect::<Vec<_>>()), (0, vec!["fieldBadValue"; 3]));

    // a choice no longer offered stays on the book that has it, whatever else is written there
    fields::change(&at.library, &place, &fields::Change { choices: Some(vec!["Cellar".into()]), ..Default::default() }, NOW).unwrap();
    at.write("Beta", &[(&place, json!("Attic")), (&lent, json!(false))]).unwrap();
    assert_eq!(Value::Object(at.card("Beta").fields), json!({ &place: "Attic", &lent: false }));
}

#[test]
fn a_field_removed_leaves_its_values_on_the_cards_and_comes_back() {
    let at = Place::new("removed");
    let bought = at.field("Bought", Kind::Text, &[]);
    let mood = at.field("Mood", Kind::Text, &[]);
    at.write("Alpha", &[(&bought, json!("Lisbonne")), (&mood, json!("Calm"))]).unwrap();
    assert_eq!(find::field_books(&at.data, &bought).unwrap(), 1);
    let card = at.card("Alpha");

    let (left, gone) = fields::remove(&at.library, &bought, NOW).unwrap();
    assert_eq!((left.len(), gone.id.as_str()), (1, bought.as_str()));
    at.note(undo::Kind::FieldRemoved, vec![Way::Field { field: bought.clone(), name: gone.name, on: false }]);
    index::fields_changed(&at.library, &at.data).unwrap();
    // the value stays on the card, written again with another change too; the search forgets it
    assert_eq!(at.card("Alpha"), card);
    assert_eq!((at.typed("lisbonne").len(), at.typed("calm")), (0, vec!["Alpha".to_string()]));
    assert!(find::facets(&at.data).unwrap().fields.keys().eq([&mood]));
    at.write("Alpha", &[(&mood, json!("Dark"))]).unwrap();
    assert_eq!((at.card("Alpha").fields[&bought].clone(), at.typed("lisbonne").len()), (json!("Lisbonne"), 0));
    assert_eq!(at.typed("bought:lisbonne").len(), 0, "a name no field has is a word");
    // a form sent with the value it had, by a window that was not told yet, is no error
    at.write("Alpha", &[(&bought, json!("Lisbonne")), (&mood, json!("Darker"))]).unwrap();

    // Ctrl+Z brings the field back, and its words
    let turned = at.turn(true);
    assert!(turned.fields && turned.left.is_empty() && turned.count == 0, "{turned:?}");
    assert_eq!((fields::list(&at.library).unwrap().len(), at.typed("lisbonne"), at.typed("bought:lis")), (2, vec!["Alpha".to_string()], vec!["Alpha".to_string()]));
    assert!(at.turn(false).fields);
    assert_eq!((fields::list(&at.library).unwrap().len(), at.typed("lisbonne").len()), (1, 0));

    // removed on another computer: the next reading of the folder says it
    at.turn(true);
    let text = fs::read_to_string(fields::path(&at.library)).unwrap();
    let mut file: Value = serde_json::from_str(&text).unwrap();
    file["fields"][1]["gone"] = json!(true);
    fs::write(fields::path(&at.library), file.to_string()).unwrap();
    index::scan(&at.library, &at.data, |_, _| {}).unwrap();
    assert_eq!((at.typed("darker").len(), at.typed("lisbonne")), (0, vec!["Alpha".to_string()]));
    // a file half written changes nothing of what is found
    fs::write(fields::path(&at.library), "{").unwrap();
    index::scan(&at.library, &at.data, |_, _| {}).unwrap();
    assert_eq!(at.typed("lisbonne"), ["Alpha"]);
}

/// A card as an Armarius from before the fields reads it: what it does not know is kept beside.
#[derive(serde::Serialize, serde::Deserialize)]
struct EarlierCard {
    title: String,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

#[test]
fn a_card_written_back_by_code_that_does_not_know_the_fields_keeps_them() {
    let at = Place::new("earlier");
    let bought = at.field("Bought", Kind::Text, &[]);
    at.write("Alpha", &[(&bought, json!("Lisbonne"))]).unwrap();
    let path = at.library.join("Ann Author/Alpha").join(CARD_FILE);
    let path = if path.is_file() { path } else { at.library.join(index::by_id(&at.data, at.id("Alpha")).unwrap().unwrap().folder).join(CARD_FILE) };
    let mut earlier: EarlierCard = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    earlier.tags.push("From before".into());
    fs::write(&path, serde_json::to_vec_pretty(&earlier).unwrap()).unwrap();
    index::scan(&at.library, &at.data, |_, _| {}).unwrap();
    let card = at.card("Alpha");
    assert_eq!((Value::Object(card.fields), card.tags), (json!({ &bought: "Lisbonne" }), vec!["From before".to_string()]));
    assert_eq!(at.typed("lisbonne"), ["Alpha"]);

    // a value of a shape not known here (a later version's) stays on the card, and is not shown
    let mut raw: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    raw["fields"]["f-0000000b"] = json!({ "later": [1] });
    fs::write(&path, raw.to_string()).unwrap();
    index::scan(&at.library, &at.data, |_, _| {}).unwrap();
    let book = at.write("Alpha", &[(&bought, json!("Porto"))]).unwrap();
    assert_eq!(Value::Object(book.fields), json!({ &bought: "Porto" }));
    assert_eq!(at.card("Alpha").fields["f-0000000b"], json!({ "later": [1] }));
}

#[test]
fn two_versions_of_a_card_are_put_together_field_by_field() {
    let at = Place::new("conflict");
    let bought = at.field("Bought", Kind::Text, &[]);
    let pages = at.field("Pages", Kind::Number, &[]);
    at.write("Alpha", &[(&bought, json!("Lisbonne")), (&pages, json!(100))]).unwrap();
    let dir = at.library.join(index::by_id(&at.data, at.id("Alpha")).unwrap().unwrap().folder);
    let base: Value = serde_json::from_slice(&fs::read(dir.join(CARD_FILE)).unwrap()).unwrap();
    // this computer changes the place, and keeps the card before; another one changed the pages
    at.write("Alpha", &[(&bought, json!("Porto"))]).unwrap();
    let mut theirs = base.clone();
    theirs["fields"][&pages] = json!(200);
    theirs["changed"][format!("fields.{pages}")] = json!("2026-12-19T10:00:00Z");
    let copy = "book (Maxime's conflicted copy 2026-12-20).json";
    fs::write(dir.join(copy), theirs.to_string()).unwrap();
    index::scan(&at.library, &at.data, |_, _| {}).unwrap();
    let relative = format!("{}/{copy}", dir.strip_prefix(&at.library).unwrap().to_string_lossy().replace('\\', "/"));
    let refuses = |_: &Path| Err("no recycle bin here".to_string());
    found::settle(&at.library, &at.data, &relative, found::Keep::Both, &BTreeMap::new(), NOW, &refuses).unwrap();
    let card = at.card("Alpha");
    assert_eq!(Value::Object(card.fields.clone()), json!({ &bought: "Porto", &pages: 200 }));
    assert_eq!(card.changed[&format!("fields.{pages}")], "2026-12-19T10:00:00Z", "the date goes with the value");
    assert_eq!(json!(card.changed[&format!("fields.{bought}")]), base["changed"][format!("fields.{bought}")]);
    assert!(card.extra.is_empty(), "{:?}", card.extra);
}

#[test]
fn whichever_version_of_the_fields_is_kept_none_is_lost() {
    for keep in [found::Keep::Original, found::Keep::Copy] {
        let at = Place::new(if keep == found::Keep::Copy { "file-copy" } else { "file-own" });
        let bought = at.field("Bought", Kind::Text, &[]);
        let mut theirs: Value = serde_json::from_slice(&fs::read(fields::path(&at.library)).unwrap()).unwrap();
        // another computer made a field of its own, of a name this one gives to another
        let mut other = theirs["fields"][0].clone();
        (other["id"], other["name"]) = (json!("f-0000000c"), json!("Lent"));
        theirs["fields"].as_array_mut().unwrap().push(other);
        let lent = at.field("Lent", Kind::YesNo, &[]);
        let copy = ".armarius/fields (Maxime's conflicted copy 2026-12-20).json";
        fs::write(at.library.join(copy), theirs.to_string()).unwrap();
        let binned = |path: &Path| fs::remove_file(path).map_err(|e| e.to_string());
        found::settle(&at.library, &at.data, copy, keep, &BTreeMap::new(), NOW, &binned).unwrap();
        let mut ids: Vec<String> = fields::list(&at.library).unwrap().into_iter().map(|f| f.id).collect();
        ids.sort();
        let mut expected = vec![bought, "f-0000000c".to_string(), lent];
        expected.sort();
        assert_eq!(ids, expected);
        assert!(!at.library.join(copy).exists());
        assert!(fields::news(&at.library), "the window is told");
    }
}

/// The made-up calibre library with a column of each kind.
fn with_columns(root: &Path) {
    calibre_library(root);
    let conn = Connection::open(root.join("metadata.db")).unwrap();
    conn.execute_batch(
        "ALTER TABLE custom_columns ADD COLUMN mark_for_delete BOOL DEFAULT 0;
         ALTER TABLE custom_columns ADD COLUMN is_multiple BOOL DEFAULT 0;
         ALTER TABLE custom_columns ADD COLUMN display TEXT DEFAULT '{}';",
    )
    .unwrap();
    let column = |id: i64, label: &str, name: &str, kind: &str, several: bool, display: &str| {
        conn.execute("INSERT INTO custom_columns (id, label, name, datatype, is_multiple, display) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", rusqlite::params![id, label, name, kind, several, display])
            .unwrap();
        if matches!(kind, "text" | "series" | "rating" | "enumeration") {
            conn.execute_batch(&format!(
                "CREATE TABLE custom_column_{id} (id INTEGER PRIMARY KEY, value);
                 CREATE TABLE books_custom_column_{id}_link (id INTEGER PRIMARY KEY, book INTEGER, value INTEGER, extra REAL);"
            ))
            .unwrap();
        } else if kind != "composite" {
            conn.execute_batch(&format!("CREATE TABLE custom_column_{id} (id INTEGER PRIMARY KEY, book INTEGER, value);")).unwrap();
        }
    };
    column(1, "cycle", "Cycle", "series", false, "{}");
    column(2, "bought", "Bought", "text", false, "{}");
    column(3, "moods", "Moods", "text", true, "{}");
    column(4, "readers", "Read by", "text", true, r#"{"is_names": true}"#);
    column(5, "notes", "Notes", "comments", false, r#"{"interpret_as": "html"}"#);
    column(6, "pages", "Pages", "int", false, "{}");
    column(7, "price", "Price", "float", false, "{}");
    column(8, "signed", "Signed", "bool", false, "{}");
    column(9, "lent", "Lent on", "datetime", false, "{}");
    column(10, "stars", "Their stars", "rating", false, "{}");
    column(11, "place", "Place", "enumeration", false, r#"{"enum_values": ["Attic", "Bedside"]}"#);
    column(12, "saga", "Saga", "series", false, "{}");
    column(13, "shown", "Shown as", "composite", false, "{}");
    conn.execute_batch(
        "INSERT INTO custom_column_1 VALUES (1, 'Death');
         INSERT INTO books_custom_column_1_link (book, value, extra) VALUES (7, 1, 1.0);
         INSERT INTO custom_column_2 VALUES (1, 'Paris'), (2, 'Lyon');
         INSERT INTO books_custom_column_2_link (book, value) VALUES (7, 1), (8, 2);
         INSERT INTO custom_column_3 VALUES (1, 'Dark'), (2, 'Calm');
         INSERT INTO books_custom_column_3_link (book, value) VALUES (7, 2), (7, 1), (9, 1);
         INSERT INTO custom_column_4 VALUES (1, 'Author| Ann');
         INSERT INTO books_custom_column_4_link (book, value) VALUES (7, 1);
         INSERT INTO custom_column_5 (book, value) VALUES (7, '<div><p>A <b>first</b> line.</p><p>A second.</p></div>');
         INSERT INTO custom_column_6 (book, value) VALUES (7, 300), (8, 0);
         INSERT INTO custom_column_7 (book, value) VALUES (7, 9.5);
         INSERT INTO custom_column_8 (book, value) VALUES (7, 1), (9, 0);
         INSERT INTO custom_column_9 (book, value) VALUES (7, '2024-03-01 11:00:00+00:00'), (8, '0101-01-01 00:00:00+00:00');
         INSERT INTO custom_column_10 VALUES (1, 7), (2, 0);
         INSERT INTO books_custom_column_10_link (book, value) VALUES (7, 1), (8, 2);
         INSERT INTO custom_column_11 VALUES (1, 'Bedside'), (2, 'Garden');
         INSERT INTO books_custom_column_11_link (book, value) VALUES (7, 1), (8, 2);
         INSERT INTO custom_column_12 VALUES (1, 'The Watch');
         INSERT INTO books_custom_column_12_link (book, value, extra) VALUES (7, 1, 2.0), (8, 1, 1.5);",
    )
    .unwrap();
}

const LABELS: [&str; 11] = ["#bought", "#moods", "#readers", "#notes", "#pages", "#price", "#signed", "#lent", "#stars", "#place", "#saga"];

fn labels() -> Vec<String> {
    LABELS.iter().map(|l| l.to_string()).collect()
}

/// A card's values, by their fields' names.
fn named(library: &Path, card: &Card) -> Value {
    let names: BTreeMap<String, String> = fields::read(library).unwrap().fields.into_iter().map(|f| (f.id, f.name)).collect();
    Value::Object(card.fields.iter().map(|(id, value)| (names[id].clone(), value.clone())).collect())
}

/// What books 7, 8 and 9 have in the columns.
fn expected() -> [Value; 3] {
    [
        json!({
            "Bought": "Paris", "Moods": ["Calm", "Dark"], "Read by": ["Author, Ann"], "Notes": "A first line.\nA second.", "Pages": 300, "Price": 9.5, "Signed": true,
            "Lent on": "2024-03-01", "Their stars": 3.5, "Place": "Bedside", "Saga": "The Watch [2]",
        }),
        json!({ "Bought": "Lyon", "Pages": 0, "Place": "Garden", "Saga": "The Watch [1.5]" }),
        json!({ "Moods": ["Dark"], "Signed": false }),
    ]
}

fn cards(place: &Place) -> [Card; 3] {
    [7, 8, 9].map(|id| Card::read(&place.library.join(index::by_id(&place.data, id).unwrap().unwrap().folder)).unwrap())
}

/// The folders and the files of the library, but Armarius's own.
fn names(library: &Path) -> Vec<String> {
    fn walk(dir: &Path, out: &mut Vec<String>) {
        for entry in fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if entry.file_name().to_string_lossy() == "history" {
                continue;
            }
            out.push(path.to_string_lossy().into_owned());
            if path.is_dir() {
                walk(&path, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(library, &mut out);
    out.retain(|path| !path.contains(".armarius"));
    out.sort();
    out
}

fn adopted(name: &str, labels: &[String]) -> Place {
    let root = scratch(&format!("own-{name}"));
    let (library, data) = (root.join("Calibre Library"), root.join("data"));
    with_columns(&library);
    let report = adopt::adopt_with(&data, &library, labels, NOW, &AtomicBool::new(false), |_| {}, |_| {}).unwrap();
    assert_eq!((report.books, report.failed.len(), report.cut), (3, 0, 0));
    Place { root, library, data }
}

fn bring(place: &Place) -> columns::Brought {
    columns::bring(&place.library, &place.data, &labels(), NOW, &AtomicBool::new(false), &|_, _| {}).unwrap()
}

#[test]
fn calibres_columns_come_in_with_its_books() {
    let at = adopted("adopted", &labels());
    let all = fields::list(&at.library).unwrap();
    let said: Vec<(&str, &str, bool, Option<&str>)> = all.iter().map(|f| (f.name.as_str(), f.kind.name(), f.stars, f.calibre.as_deref())).collect();
    assert_eq!(
        said,
        [
            ("Bought", "text", false, Some("#bought")),
            ("Moods", "list", false, Some("#moods")),
            ("Read by", "list", false, Some("#readers")),
            ("Notes", "text", false, Some("#notes")),
            ("Pages", "number", false, Some("#pages")),
            ("Price", "number", false, Some("#price")),
            ("Signed", "yesNo", false, Some("#signed")),
            ("Lent on", "date", false, Some("#lent")),
            ("Their stars", "number", true, Some("#stars")),
            ("Place", "choice", false, Some("#place")),
            ("Saga", "text", false, Some("#saga")),
        ]
    );
    // (calibre's own choices, and one its books have beside)
    assert_eq!(all[9].choices, Some(vec!["Attic".to_string(), "Bedside".to_string(), "Garden".to_string()]));
    assert_eq!(cards(&at).each_ref().map(|card| named(&at.library, card)), expected());
    assert_eq!(cards(&at)[0].cycle.as_ref().map(|c| c.name.as_str()), Some("Death"), "the cycle is still the cycle");
    assert_eq!((at.typed("paris").len(), at.typed("pages:300").len()), (1, 1));

    // each column says what it is now; brought later, twice, nothing doubles nor changes
    let columns = columns::list(&at.library);
    assert_eq!(columns.len(), 12);
    assert!(columns.iter().all(|c| if c.kind == "composite" { c.becomes.is_none() && c.field.is_none() } else { c.becomes.is_some() && c.field.is_some() }), "{columns:?}");
    let before = cards(&at);
    for _ in 0..2 {
        let again = bring(&at);
        assert_eq!((again.fields.len(), again.books, again.failed, again.ways.len()), (11, 0, 0, 0));
        assert_eq!(cards(&at), before);
    }

    // taken in without its columns, as before: none is made
    let plain = adopted("adopted-plain", &[]);
    assert!(fields::list(&plain.library).unwrap().is_empty() && !fields::path(&plain.library).exists());
    assert!(cards(&plain).iter().all(|card| card.fields.is_empty()));
}

#[test]
fn calibres_columns_are_brought_later_and_ctrl_z_takes_them_back() {
    let at = adopted("brought", &[]);
    let (cards_before, names_before, database) = (cards(&at), names(&at.library), fs::read(at.library.join("metadata.db")).unwrap());
    let done = bring(&at);
    assert_eq!((done.fields.len(), done.books, done.failed, done.cut, done.stopped), (11, 3, 0, 0, false));
    assert_eq!(cards(&at).each_ref().map(|card| named(&at.library, card)), expected());
    let source = &cards(&at)[0].sources[&format!("fields.{}", done.fields[0].id)][0];
    assert_eq!((source.code.as_str(), source.str("column")), ("calibreColumn", "#bought"));
    assert_eq!(names(&at.library), names_before, "no folder nor file renamed");
    assert_eq!(fs::read(at.library.join("metadata.db")).unwrap(), database, "calibre's database is only read");

    // twice: nothing doubles
    let again = bring(&at);
    assert_eq!((again.fields.len(), again.books, again.ways.len()), (11, 0, 0));

    // one Ctrl+Z: the cards as they were, the fields gone; and done again
    at.note(undo::Kind::ColumnsBrought, done.ways);
    let turned = at.turn(true);
    assert!(turned.fields && turned.left.is_empty(), "{turned:?}");
    assert_eq!((turned.count, fields::list(&at.library).unwrap().len()), (3, 0));
    assert_eq!(cards(&at), cards_before);
    assert_eq!((names(&at.library), at.typed("paris").len()), (names_before.clone(), 0));
    let turned = at.turn(false);
    assert_eq!((turned.count, turned.left.len(), fields::list(&at.library).unwrap().len()), (3, 0, 11));
    assert_eq!(cards(&at).each_ref().map(|card| named(&at.library, card)), expected());
    assert_eq!((names(&at.library), at.typed("paris").len()), (names_before.clone(), 1));

    // taken back after a value was typed: that book and its field stay
    let bought = fields::list(&at.library).unwrap()[0].id.clone();
    let (_, mut open) = crate::folder::card::Open::book(&at.library, &at.data, 9).unwrap();
    open.write(|card| drop(card.fields.insert(bought.clone(), json!("Nice")))).unwrap();
    let folder = index::by_id(&at.data, 9).unwrap().unwrap().folder;
    drop(open);
    index::refresh(&at.library, &at.data, 9, &folder).unwrap();
    let turned = at.turn(true);
    assert_eq!(turned.count, 2);
    let left: Vec<String> = fields::list(&at.library).unwrap().into_iter().map(|f| f.name).collect();
    assert_eq!(left, ["Bought", "Moods", "Signed"]);
    // brought once more: the fields come back, not others; the value typed stays
    let done = bring(&at);
    assert_eq!((done.fields.len(), done.books), (11, 2));
    assert_eq!(fields::read(&at.library).unwrap().fields.len(), 11);
    assert_eq!(cards(&at)[2].fields[&bought], json!("Nice"));
}

#[test]
fn a_number_of_seventeen_digits_is_taken_back_as_any_other() {
    let at = adopted("digits", &[]);
    let conn = Connection::open(at.library.join("metadata.db")).unwrap();
    conn.execute_batch("UPDATE custom_column_7 SET value = 1.4000000000000001; INSERT INTO custom_column_7 (book, value) VALUES (8, 0.1 + 0.2), (9, 1.0 / 3.0);").unwrap();
    drop(conn);
    let before = cards(&at);
    let done = bring(&at);
    at.note(undo::Kind::ColumnsBrought, done.ways);
    let turned = at.turn(true);
    assert_eq!((turned.count, turned.left.len()), (3, 0), "{turned:?}");
    assert_eq!(cards(&at), before);
}

#[test]
fn a_taking_in_taken_up_again_with_columns_says_when_it_was_stopped() {
    let at = adopted("again", &[]);
    index::close(&at.data);
    // as after a taking in that was stopped: the books have their cards, the folder no mark
    let again = |stop: bool| {
        fs::remove_file(at.library.join(crate::folder::MARKER_FILE)).unwrap();
        let (cancel, carded) = (AtomicBool::new(false), AtomicBool::new(false));
        let progress = |p: crate::library::Progress| match p.step {
            "cards" if p.total > 0 && p.done == p.total => carded.store(true, Ordering::Relaxed),
            // (every card gone through: the reading of the folder, then the values)
            "folders" | "books" if stop && carded.load(Ordering::Relaxed) => cancel.store(true, Ordering::Relaxed),
            _ => {}
        };
        let report = adopt::adopt_with(&at.data, &at.library, &labels(), NOW, &cancel, progress, |_| {}).unwrap();
        index::close(&at.data);
        report
    };
    let report = again(true);
    assert_eq!((report.kept, report.cancelled), (3, true));
    assert!(cards(&at).iter().all(|card| card.fields.is_empty()));
    let report = again(false);
    assert_eq!((report.kept, report.cancelled, report.failed.len()), (3, false, 0));
    assert_eq!(cards(&at).each_ref().map(|card| named(&at.library, card)), expected());
}

#[test]
fn a_column_brought_again_leaves_what_the_user_changed() {
    let at = adopted("changed", &labels());
    let id = |name: &str| fields::list(&at.library).unwrap().into_iter().find(|f| f.name == name).unwrap().id;
    let (bought, pages) = (id("Bought"), id("Pages"));
    let own = edit::Change { fields: [(bought.clone(), Some(json!("Rouen"))), (pages.clone(), None)].into(), ..Default::default() };
    let seven = Chosen { id: 7, uuid: cards(&at)[0].id.clone() };
    let done = edit::edit_each(&at.library, &at.data, &[seven], &own, NOW, &AtomicBool::new(false), &|_, _| {});
    assert_eq!((done.changed.len(), done.failed.len()), (1, 0));
    assert_eq!(bring(&at).books, 0);
    let card = &cards(&at)[0];
    assert_eq!((card.fields[&bought].clone(), card.fields.get(&pages)), (json!("Rouen"), None));

    // a field removed says so; brought again, the same comes back with the values the cards kept
    fields::remove(&at.library, &bought, NOW).unwrap();
    assert!(columns::list(&at.library)[0].field.is_none());
    let done = bring(&at);
    assert_eq!((done.books, done.fields.iter().filter(|f| f.id == bought).count()), (0, 1));
    assert_eq!(cards(&at)[0].fields[&bought], json!("Rouen"));

    // no calibre database: said
    fs::remove_file(at.library.join("metadata.db")).unwrap();
    let gone = columns::bring(&at.library, &at.data, &labels(), NOW, &AtomicBool::new(false), &|_, _| {}).unwrap_err();
    assert_eq!((gone.code, columns::list(&at.library).len()), ("notCalibreLibrary", 0));
}
