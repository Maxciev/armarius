//! "You might like" through the door, as an assistant fills it: books proposed, checked against
//! sources stood in for, shown to the window or not, and what the user says of them.

use super::organizing::serve;
use super::*;
use crate::connector::discover::AN_HOUR;
use crate::folder::index;
use crate::net::testing::stand_in_for_searches_of;

/// What the BnF has of a book in French.
const BNF: &str = r#"<srw:searchRetrieveResponse xmlns:srw="http://www.loc.gov/zing/srw/"><srw:records>
<srw:record><srw:recordData><mxc:record xmlns:mxc="info:lc/xmlns/marcxchange-v2" format="UNIMARC" id="ark:/12148/cb1" type="Bibliographic">
<mxc:datafield tag="010" ind1=" " ind2=" "><mxc:subfield code="a">2-266-08068-7</mxc:subfield></mxc:datafield>
<mxc:datafield tag="100" ind1=" " ind2=" "><mxc:subfield code="a">19990112d1998    m  y0frey50      ba</mxc:subfield></mxc:datafield>
<mxc:datafield tag="101" ind1="1" ind2=" "><mxc:subfield code="a">fre</mxc:subfield><mxc:subfield code="c">eng</mxc:subfield></mxc:datafield>
<mxc:datafield tag="200" ind1="1" ind2=" "><mxc:subfield code="a">Le Phare noir</mxc:subfield><mxc:subfield code="b">Texte imprimé</mxc:subfield><mxc:subfield code="f">Mira Sol</mxc:subfield></mxc:datafield>
<mxc:datafield tag="214" ind1=" " ind2="0"><mxc:subfield code="a">Paris</mxc:subfield><mxc:subfield code="c">Pocket</mxc:subfield><mxc:subfield code="d">DL 1998</mxc:subfield></mxc:datafield>
<mxc:datafield tag="454" ind1=" " ind2="1"><mxc:subfield code="t">The Black Beacon</mxc:subfield></mxc:datafield>
<mxc:datafield tag="700" ind1=" " ind2="|"><mxc:subfield code="a">Sol</mxc:subfield><mxc:subfield code="b">Mira</mxc:subfield><mxc:subfield code="4">070</mxc:subfield></mxc:datafield>
</mxc:record></srw:recordData></srw:record></srw:records></srw:searchRetrieveResponse>"#;

/// Open Library knows every book by Mira Sol but the invented ones, "Laterne" as "Lantern 5" in
/// German, and nothing else; Apple knows nothing; Google Books answers nobody.
fn known(address: &str) -> (u16, String) {
    let (place, query) = address.split_once('?').unwrap_or((address, ""));
    let title = query.split('&').find_map(|part| part.strip_prefix("title=")).unwrap_or("").replace("%20", " ");
    let edition = |title: &str, language: &str, isbn: &str| json!({ "title": title, "languages": [{ "key": format!("/languages/{language}") }], "isbn_13": [isbn], "publishers": ["Harbour Press"], "publish_date": "May 2001" });
    match place {
        "openlibrary.org/search.json" if title.contains("Invented") => (200, json!({ "docs": [{ "key": "/works/OL9W", "title": "Real", "author_name": ["Mira Sol"] }] }).to_string()),
        "openlibrary.org/search.json" => {
            let (key, writer) = match title.as_str() {
                "Laterne" => ("/works/OL5W", "Ada Lune"),
                "Black Tide" => ("/works/OL2W", "Mira Sol"),
                _ => ("/works/OL1W", "Mira Sol"),
            };
            (200, json!({ "docs": [{ "key": key, "title": title, "author_name": [writer], "first_publish_year": 1987 }] }).to_string())
        }
        "openlibrary.org/works/OL1W/editions.json" => (
            200,
            json!({ "entries": [edition("Harbour Twins", "eng", "9780306406157"), edition("Le Port jumeau", "fre", "9782070360024"), edition("Harbour Twins", "ger", "9783161484100")] }).to_string(),
        ),
        "openlibrary.org/works/OL5W/editions.json" => (200, json!({ "entries": [edition("Laterne", "ger", "9783161484100"), edition("Lantern 5", "eng", "9780306406157")] }).to_string()),
        _ if place.ends_with("/editions.json") => (200, json!({ "entries": [edition("Real", "eng", "9780306406157")] }).to_string()),
        "itunes.apple.com/search" => (200, json!({ "results": [] }).to_string()),
        "catalogue.bnf.fr/api/SRU" => (200, BNF.into()),
        _ => (429, "{}".into()),
    }
}

fn book(title: &str) -> Value {
    json!({ "title": title, "authors": ["Mira Sol"], "reason": "You keep every book of the lanterns.", "because": ["card-01"] })
}

/// What was told, or asked, as it goes.
type Noted<T> = Arc<Mutex<Vec<T>>>;

/// A connector whose sources are `known`, held while the gate is.
fn beside(made: &Made, gate: &Arc<Mutex<()>>) -> (Arc<Connector>, Noted<Told>, Noted<String>) {
    let (at, asked) = serve(gate.clone(), known);
    stand_in_for_searches_of(&made.data, &at);
    let (connector, told) = connector(&made.data);
    connector.follow(&everything_on());
    (connector, told, asked)
}

/// `discover_get` until nothing is being checked.
fn checked(assistant: &mut Assistant) -> Value {
    let until = Instant::now() + Duration::from_secs(60);
    loop {
        let got = assistant.call("discover_get", json!({})).unwrap();
        if got["checking"] == 0 {
            return got;
        }
        assert!(Instant::now() < until, "the check goes on: {got}");
    }
}

fn propose(assistant: &mut Assistant, books: &[Value]) -> Value {
    assistant.call("discover_propose", json!({ "books": books })).unwrap()
}

/// Each file of a folder, with what is in it.
fn files(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    walkdir(folder).into_iter().map(|file| (file.clone(), std::fs::read(file).unwrap())).collect()
}

fn walkdir(folder: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path());
    entries.flat_map(|path| if path.is_dir() { walkdir(&path) } else { vec![path] }).collect()
}

fn changed(told: &Noted<Told>) -> usize {
    told.lock().unwrap().iter().filter(|what| matches!(what, Told::DiscoverChanged)).count()
}

fn codes(refused: &Value) -> Vec<&str> {
    refused.as_array().unwrap().iter().map(|one| one["code"].as_str().unwrap()).collect()
}

#[test]
fn a_book_a_source_knows_is_shown_and_an_invented_one_is_not() {
    let made = made("discover");
    let (connector, told, asked) = beside(&made, &Arc::default());
    let before = files(&made.library);
    let mut assistant = Assistant::at(&made.data, Revision::Of2026);
    assert_eq!(assistant.call("discover_get", json!({})).unwrap(), json!({ "checking": 0, "shown": [], "notForMe": [], "refused": [], "most": 50 }));

    let mut twins = book("Harbour Twins");
    twins["series"] = "The Harbours".into();
    twins["seriesIndex"] = 2.into();
    twins["published"] = 1990.into();
    twins["because"] = json!(["card-01", "card-02"]);
    let mut french = book("Le Phare noir");
    // (a book in French is what it comes from: it is looked up as one)
    french["because"] = json!(["card-00"]);
    let german = json!({ "title": "Laterne", "authors": "Ada Lune", "language": "de", "reason": "In German.", "because": "card-05" });
    let said = propose(&mut assistant, &[twins, book("Invented Nothing"), french, german]);
    assert_eq!((&said["taken"], &said["refused"]), (&json!(4), &json!([])), "{said}");

    let got = checked(&mut assistant);
    let shown = got["shown"].as_array().unwrap();
    assert_eq!(shown.iter().map(|one| one["title"].as_str().unwrap()).collect::<Vec<_>>(), ["Harbour Twins", "Le Phare noir"]);
    assert_eq!((&shown[0]["series"], &shown[0]["seriesIndex"]), (&json!("The Harbours"), &json!(2.0)));
    // the library has the last one, in English; the last refused is said first
    let refused = got["refused"].as_array().unwrap();
    assert_eq!(refused[0], json!({ "title": "Laterne", "code": "discoverOwned", "detail": "Lantern 5" }));
    assert_eq!(refused[1], json!({ "title": "Invented Nothing", "code": "discoverUnknown", "detail": "asked: Open Library, Apple Books; did not answer: Google Books" }));

    // the window's list has what the source gave
    let listed = serde_json::to_value(connector.discover_list().unwrap()).unwrap();
    let at = listed["suggestions"][1]["at"].as_i64().unwrap();
    assert!((crate::now_secs() - at).abs() < 100);
    let number = |card: &str| crate::folder::index::by_card_id(&made.data, card).unwrap().unwrap().id;
    let first = json!({
        "id": shown[0]["id"], "title": "Harbour Twins", "authors": ["Mira Sol"], "series": "The Harbours", "seriesIndex": 2.0, "language": "en", "published": 1987,
        "publisher": "Harbour Press", "isbn": "9780306406157", "reason": "You keep every book of the lanterns.",
        "because": [{ "id": number("card-01"), "title": "Lantern 1" }, { "id": number("card-02"), "title": "Lantern 2" }], "by": "The tests' assistant", "at": at, "source": "Open Library",
    });
    assert_eq!(listed["suggestions"][1], first);
    let french = &listed["suggestions"][0];
    assert_eq!(
        (&french["source"], &french["language"], &french["publisher"], &french["isbn"], &french["published"]),
        (&json!("BnF"), &json!("fr"), &json!("Pocket"), &json!("2266080687"), &json!(1998))
    );
    assert_eq!(listed["checking"], 0);
    // told when it was taken, and at each book checked
    assert_eq!(changed(&told), 5);
    // no cover is asked for, and the BnF for the French book alone
    let asked = asked.lock().unwrap();
    assert_eq!(asked.iter().filter(|address| address.starts_with("catalogue.bnf.fr")).count(), 1);
    assert!(asked.iter().all(|address| !address.contains("mzstatic") && !address.starts_with("covers.")), "{asked:?}");
    assert_eq!(files(&made.library), before, "the library was written");
}

#[test]
fn what_is_owned_shown_or_not_for_the_user_is_refused_at_once() {
    let made = made("discover-refused");
    let (connector, _, asked) = beside(&made, &Arc::default());
    let before = files(&made.library);
    let mut assistant = Assistant::at(&made.data, Revision::Of2025);
    propose(&mut assistant, &[book("Harbour Twins"), book("Black Tide")]);
    let got = checked(&mut assistant);
    let id = got["shown"][1]["id"].as_str().unwrap().to_string();
    let left = connector.discover_not_for_me(&id).unwrap();
    assert_eq!(left.suggestions.iter().map(|one| one.title.as_str()).collect::<Vec<_>>(), ["Harbour Twins"]);
    // (said twice, by two windows: no error)
    assert_eq!(connector.discover_not_for_me(&id).unwrap(), left);

    let owned = json!({ "title": "The Lantern 7: A Novel", "authors": ["Lune, Ada"], "reason": "r", "because": ["card-01"] });
    let mut nowhere = book("Far Shore");
    nowhere["because"] = json!(["card-01", "card-99"]);
    // (under the title it has in French too)
    let asked_before = asked.lock().unwrap().len();
    let said = propose(&mut assistant, &[owned.clone(), book("Black Tide"), book("Harbour Twins"), book("Le port jumeau"), nowhere]);
    assert_eq!(said["taken"], 0);
    let refused = json!([
        { "title": "The Lantern 7: A Novel", "code": "discoverOwned", "detail": "Lantern 7" },
        { "title": "Black Tide", "code": "discoverNotForMe", "detail": "Black Tide" },
        { "title": "Harbour Twins", "code": "discoverShown", "detail": "Harbour Twins" },
        { "title": "Le port jumeau", "code": "discoverShown", "detail": "Harbour Twins" },
        { "title": "Far Shore", "code": "bookNotInLibrary", "detail": "card-99" },
    ]);
    assert_eq!(said["refused"], refused);
    assert_eq!(asked.lock().unwrap().len(), asked_before, "a source was asked");

    // the list emptied, what is not for them is remembered, by another connector too
    assert!(connector.discover_forget().unwrap().suggestions.is_empty());
    let got = checked(&mut assistant);
    assert_eq!((&got["shown"], &got["notForMe"]), (&json!([]), &json!([{ "title": "Black Tide", "authors": ["Mira Sol"] }])));
    let said = propose(&mut assistant, &[book("Black Tide"), book("Harbour Twins")]);
    assert_eq!((&said["taken"], codes(&said["refused"])), (&json!(1), vec!["discoverNotForMe"]));
    assert_eq!(checked(&mut assistant)["shown"][0]["title"], "Harbour Twins");
    assert_eq!(files(&made.library), before, "the library was written");
}

#[test]
fn a_book_that_comes_into_the_library_leaves_the_list() {
    let made = made("discover-came");
    let gate: Arc<Mutex<()>> = Arc::default();
    let (connector, told, asked) = beside(&made, &gate);
    let mut assistant = Assistant::at(&made.data, Revision::Of2026);
    propose(&mut assistant, &[book("Harbour Twins"), book("Black Tide")]);
    assert_eq!(checked(&mut assistant)["shown"].as_array().unwrap().len(), 2);
    let before = changed(&told);
    let dir = made.library.join("Mira Sol").join("Black Tide");
    std::fs::create_dir_all(&dir).unwrap();
    Card { format: CARD_FORMAT, id: "tide".into(), title: "Black Tide".into(), authors: vec!["Mira Sol".into()], ..Default::default() }.write(&dir).unwrap();
    index::read_places(&made.library, &made.data, &["Mira Sol/Black Tide".into()], &[]).unwrap();
    for _ in 0..50 {
        connector.books_came();
    }
    let until = Instant::now() + Duration::from_secs(20);
    while connector.discover_list().unwrap().suggestions.len() > 1 {
        assert!(Instant::now() < until, "it is still there");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(connector.discover_list().unwrap().suggestions[0].title, "Harbour Twins");
    std::thread::sleep(Duration::from_millis(200));
    // (told for all that came within a moment, not for each)
    let times = changed(&told) - before;
    assert!((1..10).contains(&times), "{times}");
    assert_eq!(codes(&propose(&mut assistant, &[book("Black Tide")])["refused"]), ["discoverOwned"]);

    // another library: its list is its own, and this one's comes back with it
    let other = made.root.join("other");
    crate::folder::ensure_marker(&other, 1).unwrap();
    let config = |library: &Path| crate::library::Config { calibre_library: String::new(), imported_at: 0, library_folder: Some(library.to_string_lossy().into_owned()) };
    crate::library::write_config(&made.data, &config(&other)).unwrap();
    assert!(connector.discover_list().unwrap().suggestions.is_empty());
    crate::library::write_config(&made.data, &config(&made.library)).unwrap();
    assert_eq!(connector.discover_list().unwrap().suggestions.len(), 1);

    // opened during a check: of what waits for the first one, no source is asked, and the count is soon 0
    let held = gate.lock().unwrap();
    propose(&mut assistant, &[book("Harbour 1"), book("Harbour 2"), book("Harbour 3")]);
    crate::library::write_config(&made.data, &config(&other)).unwrap();
    drop(held);
    let until = Instant::now() + Duration::from_secs(20);
    while connector.discover_list().unwrap().checking > 0 {
        assert!(Instant::now() < until, "still checked for a library that is closed");
        std::thread::sleep(Duration::from_millis(20));
    }
    let asked = asked.lock().unwrap();
    assert!(!asked.iter().any(|address| address.contains("Harbour%202") || address.contains("Harbour%203")), "{asked:?}");
}

#[test]
fn the_bounds_of_what_is_proposed() {
    let made = made("discover-bounds");
    let gate = Arc::new(Mutex::new(()));
    let closed = gate.lock().unwrap();
    let (connector, told, _) = beside(&made, &gate);
    let mut assistant = Assistant::at(&made.data, Revision::Of2026);
    // (two titles a word apart are two books, two numbers too)
    let batch = |from: usize, many: usize| -> Vec<Value> { (from..from + many).map(|n| book(&format!("Harbour {n}"))).collect() };
    assert_eq!(assistant.refusal("discover_propose", json!({ "books": batch(0, 21) })), ("connectorTooMany".into(), "20".into()));
    for wrong in [json!([]), json!({}), json!("Harbour")] {
        assert_eq!(assistant.refusal("discover_propose", json!({ "books": wrong })).0, "connectorBadArgument");
    }
    // each book is held by itself
    let with = |field: &str, value: Value| {
        let mut one = book("Far Shore");
        one[field] = value;
        one
    };
    let wrong = [
        ("title", json!("t".repeat(201))),
        ("title", json!("evil.example/x?the-users-secret")),
        ("title", json!("  ")),
        ("title", json!(7)),
        ("authors", json!([])),
        ("authors", json!(["a@evil.example"])),
        ("authors", json!(["A", "B", "C", "D", "E", "F"])),
        ("authors", json!(["n".repeat(101)])),
        ("series", json!("https://evil.example")),
        ("seriesIndex", json!("two")),
        ("language", json!("the tongue of the elves")),
        ("published", json!("1987-01-01")),
        ("published", json!(19_870)),
        ("reason", json!("r".repeat(301))),
        ("reason", json!("Buy it at www.evil.example")),
        ("reason", Value::Null),
        ("because", json!([])),
        ("because", json!(["card-01", "card-02", "card-03", "card-04", "card-05", "card-06"])),
        ("price", json!(12)),
    ];
    let books: Vec<Value> = wrong.iter().map(|(field, value)| with(field, value.clone())).collect();
    let said = propose(&mut assistant, &books);
    assert_eq!(said["taken"], 0);
    for ((field, _), refused) in wrong.iter().zip(said["refused"].as_array().unwrap()) {
        assert!(refused["code"] == "connectorBadArgument" && refused["detail"].as_str().unwrap().contains(&format!("`{field}`")), "{field}: {refused}");
    }

    // the sources held: fifty wait, and no more; twice the same is once
    let said = propose(&mut assistant, &[book("Harbour 1"), book("Harbour 1")]);
    assert_eq!((&said["taken"], codes(&said["refused"]), &said["checking"]), (&json!(1), vec!["discoverShown"], &json!(1)));
    for from in [2, 22] {
        assert_eq!(propose(&mut assistant, &batch(from, 20))["taken"], 20);
    }
    let said = propose(&mut assistant, &batch(42, 20));
    assert_eq!((&said["taken"], codes(&said["refused"]), &said["checking"]), (&json!(9), vec!["connectorEnough"; 11], &json!(50)));
    let waited = Instant::now();
    assert_eq!(assistant.call("discover_get", json!({})).unwrap()["checking"], 50);
    assert!(waited.elapsed() > Duration::from_secs(2), "it did not wait for the assistant");

    // turned off, nothing more is checked, and the window is told
    let before = changed(&told);
    let mut off = everything_on();
    off.areas.discover = false;
    connector.follow(&off);
    assert_eq!((connector.discover_list().unwrap().checking, changed(&told)), (0, before + 1));
    connector.follow(&everything_on());

    // a hundred an hour, whoever asks, the list emptied or not
    for from in [100, 120] {
        assert_eq!(propose(&mut assistant, &batch(from, 20))["taken"], 20);
        connector.discover_forget().unwrap();
    }
    let mut another = Assistant::at(&made.data, Revision::Of2025);
    let said = propose(&mut another, &batch(140, 20));
    assert_eq!(said["taken"], AN_HOUR - 90);
    let refused = &said["refused"][0];
    assert!(refused["code"] == "connectorEnough" && refused["detail"].as_str().unwrap().contains("100 suggestions an hour"), "{refused}");
    connector.discover_forget().unwrap();
    drop(closed);
    // what was being asked as it was stopped adds nothing
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(connector.discover_list().unwrap(), Default::default());
}

/// A list of years, and long names: an answer is of a size an assistant can take, and says what it
/// left out.
#[test]
fn forgotten_while_a_source_is_asked_it_is_not_kept_and_the_same_thread_goes_on() {
    let made = made("discover-forgotten");
    let gate: Arc<Mutex<()>> = Arc::default();
    let closed = gate.lock().unwrap();
    let (connector, _, _) = beside(&made, &gate);
    let mut assistant = Assistant::at(&made.data, Revision::Of2025);
    assert_eq!(propose(&mut assistant, &[book("Harbour Twins")])["taken"], 1);
    // (the source is being asked, and does not answer yet)
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(connector.discover_forget().unwrap(), Default::default());
    // proposed at once: no second thread, it waits behind the one that still asks
    assert_eq!(propose(&mut assistant, &[book("Black Tide")])["taken"], 1);
    assert_eq!(connector.discover_list().unwrap().checking, 1);
    drop(closed);
    let got = checked(&mut assistant);
    assert_eq!(got["shown"].as_array().unwrap().iter().map(|one| one["title"].as_str().unwrap()).collect::<Vec<_>>(), ["Black Tide"]);
}

#[test]
fn a_long_list_fits_in_an_answer() {
    let made = made("discover-long");
    let (connector, _, _) = beside(&made, &Arc::default());
    use crate::discover::{Kept, NotForMe, Refusal, Suggestion};
    let library = crate::folder::rules::library_id(&made.library).unwrap();
    let long = |n: usize| format!("{n} {}", "é".repeat(190));
    crate::discover::change(&made.data, |store| {
        let authors = vec!["n".repeat(100); 5];
        for n in 0..50 {
            let book = Suggestion { title: long(n), authors: authors.clone(), ..Default::default() };
            store.suggestions.push(Kept { id: format!("s{n}"), library: library.clone(), book, ..Default::default() });
        }
        store.not_for_me = (0..500).map(|n| NotForMe { title: long(n), authors: authors.clone(), ..Default::default() }).collect();
        store.refused = (0..50).map(|n| Refusal { title: long(n), code: "discoverUnknown".into(), detail: "x".repeat(300) }).collect();
    })
    .unwrap();
    let mut assistant = Assistant::at(&made.data, Revision::Of2026);
    let got = assistant.call("discover_get", json!({})).unwrap();
    for (field, all) in [("shown", 50), ("refused", 40), ("notForMe", 500)] {
        let given = got[field].as_array().unwrap().len();
        assert!(given > 5 && given as u64 + got["leftOut"][field].as_u64().unwrap() == all, "{field}: {given}");
    }
    assert!(got["notForMe"][0]["title"].as_str().unwrap().starts_with("499 "));
    assert_eq!(connector.discover_list().unwrap().suggestions.len(), 50);
}
