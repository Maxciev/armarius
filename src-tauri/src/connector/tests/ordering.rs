//! A whole saga put in order through the door, as an assistant does it: 120 works in three
//! sub-series, on sources stood in for that do not agree; one order for the 80 books the library
//! has; then the user's own word, by what the window's commands call.

use super::*;
use crate::folder::rules::{self, Rules, Saga};
use crate::folder::{apply, gather, index};
use crate::net::testing::stand_in_for_searches_of;
use crate::sorting::review::{self, BookChoice, ReviewBatch};
use std::net::TcpListener;

const SAGA: &str = "The Lantern Estuary";
const PARTS: [&str; 3] = ["The Keepers", "The Tides", "The Far Shore"];
const NOW: i64 = 1_798_000_000;

/// The title of the saga's nth work (from 1), like no other's.
fn title(n: usize) -> String {
    const FIRST: [&str; 12] = ["Amber", "Broken", "Crimson", "Drowned", "Endless", "Forgotten", "Gilded", "Hollow", "Ivory", "Jagged", "Kindled", "Luminous"];
    const THEN: [&str; 10] = ["Harbour", "Promise", "Cathedral", "Voyage", "Sentinel", "Orchard", "Mirror", "Winter", "Compass", "Kingdom"];
    format!("{} {}", FIRST[(n - 1) / 10], THEN[(n - 1) % 10])
}

fn part(n: usize) -> &'static str {
    PARTS[(n - 1) / 40]
}

/// Two of three works are in the library: eighty.
fn owned() -> impl Iterator<Item = usize> {
    (1..=120).filter(|n| n % 3 != 0)
}

fn card(n: usize) -> String {
    format!("saga-{n:03}")
}

/// The works in the order a source puts them: the story's, but for two of them.
fn listed(swapped: usize) -> Vec<usize> {
    let mut order: Vec<usize> = (1..=120).collect();
    order.swap(swapped - 1, swapped);
    order
}

/// ISFDB's page of the saga: each sub-series numbered by itself, 4 and 5 the other way round.
fn isfdb() -> String {
    let link = |kind: &str, id: usize, name: &str| format!(r#"<a class = "italic" href="https://www.isfdb.org/cgi-bin/{kind}.cgi?{id}" dir="ltr">{name}</a>"#);
    let mut page =
        format!("<html><head><title>Series: {SAGA}</title></head><body>\n<div class=\"ContentBox\">\n<ul>\n<li> <a href=\"https://www.isfdb.org/cgi-bin/pe.cgi?900\" dir=\"ltr\">{SAGA}</a>\n<ul>\n");
    let order = listed(4);
    for (at, works) in order.chunks(40).enumerate() {
        page += &format!("<li> <a href=\"https://www.isfdb.org/cgi-bin/pe.cgi?{}\" dir=\"ltr\">{}</a>\n<ul>\n", 901 + at, PARTS[at]);
        for (place, n) in works.iter().enumerate() {
            page += &format!(
                "<li>{}\n {} (<b>{}</b>)\n <b>by</b>\n<a href=\"https://www.isfdb.org/cgi-bin/ea.cgi?1\" dir=\"ltr\">Ada Vale</a>\n",
                place + 1,
                link("title", 5000 + n, &title(*n)),
                1900 + n
            );
        }
        page += "</ul>\n";
    }
    page + "</ul>\n</ul>\n</div>\n<div id=\"bottom\">\n</body></html>"
}

/// Wikidata numbers the whole, 50 and 51 the other way round.
fn wikidata() -> Value {
    let row = |(place, n): (usize, &usize)| {
        json!({
            "root": { "value": "http://www.wikidata.org/entity/Q900" }, "book": { "value": format!("http://www.wikidata.org/entity/Q{}", 5000 + n) },
            "bookLabel": { "value": title(*n) }, "authors": { "value": "Ada Vale" },
            "direct": { "value": "http://www.wikidata.org/entity/Q900" }, "directLabel": { "value": SAGA },
            "ordinal": { "value": (place + 1).to_string() }, "published": { "value": format!("{}-03-01T00:00:00Z", 1900 + n) },
        })
    };
    json!({ "results": { "bindings": listed(50).iter().enumerate().map(row).collect::<Vec<_>>() } })
}

/// Two series of Hardcover's: one numbers the whole, 100 and 101 the other way round; the other
/// numbers nothing.
fn hardcover(asked: &Value) -> Value {
    let book = |n: usize, position: Value| json!({ "position": position, "book": { "slug": format!("work-{n}"), "title": title(n), "release_date": null, "release_year": 1900 + n, "users_count": 10, "cached_contributors": [{ "author": { "name": "Ada Vale" }, "contribution": null }] } });
    let series = |name: &str, slug: &str, books: Vec<Value>| json!({ "data": { "series_by_pk": { "id": 1, "name": name, "slug": slug, "book_series": books } } });
    match asked["variables"]["id"].as_i64() {
        None => json!({ "data": { "search": { "results": { "hits": [
            { "document": { "id": "1", "name": SAGA, "books_count": 120, "readers_count": 900 } },
            { "document": { "id": "2", "name": format!("{SAGA}: Collected"), "books_count": 30, "readers_count": 5 } },
        ] } } } }),
        Some(1) => series(SAGA, "estuary", listed(100).into_iter().enumerate().map(|(at, n)| book(n, json!(at + 1))).collect()),
        Some(_) => series(&format!("{SAGA}: Collected"), "estuary-collected", (1..=30).map(|n| book(n, Value::Null)).collect()),
    }
}

/// A server standing for the three sources, and what it was asked. While `held` is true, it answers
/// nobody.
fn sources(held: Arc<Mutex<()>>) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let at = format!("http://{}", listener.local_addr().unwrap());
    let asked = Arc::new(Mutex::new(Vec::new()));
    let noted = asked.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let (mut line, mut header, mut long) = (String::new(), String::new(), 0);
            let _ = reader.read_line(&mut line);
            while reader.read_line(&mut header).is_ok_and(|n| n > 2) {
                if let Some(length) = header.to_lowercase().strip_prefix("content-length:") {
                    long = length.trim().parse().unwrap();
                }
                header.clear();
            }
            let mut body = vec![0; long];
            reader.read_exact(&mut body).unwrap();
            drop(held.lock().unwrap());
            let address = line.split(' ').nth(1).unwrap_or("").trim_start_matches('/').to_string();
            let answer = match address.split('?').next().unwrap() {
                "www.wikidata.org/w/api.php" => json!({ "search": [{ "id": "Q900", "label": SAGA, "description": "book series" }] }).to_string(),
                "query.wikidata.org/sparql" => wikidata().to_string(),
                "api.hardcover.app/v1/graphql" => hardcover(&serde_json::from_slice(&body).unwrap()).to_string(),
                "www.isfdb.org/cgi-bin/se.cgi" => isfdb(),
                _ => String::new(),
            };
            let status = if answer.is_empty() { 404 } else { 200 };
            noted.lock().unwrap().push(address);
            let _ = write!(stream, "HTTP/1.1 {status} Answer\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}", answer.len());
        }
    });
    (at, asked)
}

/// Eighty books of the saga: a third of them numbered on their cards, by another count; some with a
/// field "To organize" would propose to change (a number in the title, no language, an odd date).
fn library(name: &str) -> Made {
    let root = std::env::temp_dir().join(format!("armarius-connector-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (library, data) = (root.join("library"), root.join("data"));
    crate::folder::ensure_marker(&library, 0).unwrap();
    for n in owned() {
        let dir = library.join("Ada Vale").join(title(n));
        std::fs::create_dir_all(&dir).unwrap();
        Card {
            format: CARD_FORMAT,
            id: card(n),
            title: if n % 10 == 1 { format!("{} [{n}]", title(n)) } else { title(n) },
            authors: vec!["Ada Vale".into()],
            series: (n % 4 != 0).then(|| SeriesRef { name: part(n).into(), index: (n % 5 != 0).then_some(n as f64) }),
            cycle: (n % 7 == 0).then(|| SeriesRef { name: SAGA.into(), index: Some(1.0) }),
            tags: vec!["Mine".into()],
            languages: if n % 8 == 0 { vec![] } else { vec!["eng".into()] },
            published: Some("2011-01-01".into()),
            ..Default::default()
        }
        .write(&dir)
        .unwrap();
    }
    std::fs::create_dir_all(&data).unwrap();
    // (the tests have no secure store: a key of theirs stays in the file)
    std::fs::write(data.join("settings.json"), json!({ "hardcoverToken": "made-up" }).to_string()).unwrap();
    let config = crate::library::Config { calibre_library: String::new(), imported_at: 0, library_folder: Some(library.to_string_lossy().into_owned()) };
    crate::library::write_config(&data, &config).unwrap();
    index::scan(&library, &data, |_, _| {}).unwrap();
    index::wait_for_thumbs(&data);
    Made { root, library, data }
}

/// Every card, by its id.
fn cards(made: &Made) -> BTreeMap<String, Card> {
    let read = |book: crate::calibre::Book| Card::read(&made.library.join(book.path)).unwrap();
    index::load(&made.data).unwrap().into_iter().map(read).map(|card| (card.id.clone(), card)).collect()
}

/// The lists' pages, one after the other: by source and name, each work's title, place, part and book.
type Lists = BTreeMap<(String, String), Vec<Value>>;

fn read_lists(assistant: &mut Assistant, arguments: Value) -> (Lists, usize) {
    let mut arguments = arguments;
    let (mut read, mut pages): (Lists, usize) = (BTreeMap::new(), 0);
    let until = Instant::now() + Duration::from_secs(60);
    loop {
        let from = Instant::now();
        let page = assistant.call("series_lists", arguments.clone()).unwrap();
        assert!(from.elapsed() < Duration::from_secs(10), "{:?}", from.elapsed());
        if page["finished"] == false {
            assert!(page["done"].as_u64() <= page["total"].as_u64() && Instant::now() < until, "{page}");
            continue;
        }
        pages += 1;
        assert_eq!(page["failed"], json!([]));
        for list in page["lists"].as_array().unwrap() {
            let key = (list["source"].as_str().unwrap().to_string(), list["name"].as_str().unwrap().to_string());
            read.entry(key).or_default().extend(list["works"].as_array().unwrap().iter().cloned());
        }
        match page["next"].as_str() {
            Some(next) => arguments["cursor"] = next.into(),
            None => return (read, pages),
        }
    }
}

fn held(data: &Path, batch: &str) -> ReviewBatch {
    review::load(data, batch).unwrap()
}

/// The word of the user: every book of the batch accepted, then the batch written, as the window's
/// "Keep this order" does.
fn keep(made: &Made, batch: &str) -> apply::BatchOutcome {
    for d in held(&made.data, batch).batch.books {
        let revision = held(&made.data, batch).revisions.get(&d.id).copied().unwrap_or(0);
        review::set_choice_seen(&made.data, batch, d.id, BookChoice { status: "validated".into(), ..Default::default() }, Some(revision)).unwrap();
    }
    apply::apply_batch(&made.library, &made.data, batch, NOW, &|_| panic!("an order has no cover"), |_, _| {}).unwrap()
}

#[test]
fn an_assistant_puts_a_saga_in_order_and_the_user_keeps_it() {
    let made = library("saga");
    let (at, asked) = sources(Arc::default());
    stand_in_for_searches_of(&made.data, &at);
    let (connector, told) = connector(&made.data);
    connector.follow(&everything_on());
    let (files, before) = (files_of([&made.library, &made.library]), cards(&made));
    let mut assistant = Assistant::at(&made.data, Revision::Of2026);

    // --- The lists, read to their end; asked once, however many pages
    let (read, pages) = read_lists(&mut assistant, json!({ "name": SAGA }));
    let requests = asked.lock().unwrap().len();
    assert!(pages >= 4, "{pages}");
    let list = |source: &str, name: &str| read.get(&(source.to_string(), name.to_string())).unwrap_or_else(|| panic!("{source} {name}: {:?}", read.keys()));
    let (isfdb, wikidata, whole, collected) = (list("isfdb", SAGA), list("wikidata", SAGA), list("hardcover", SAGA), list("hardcover", &format!("{SAGA}: Collected")));
    assert_eq!((isfdb.len(), wikidata.len(), whole.len()), (120, 120, 120));
    // (one that numbers nothing: only what the library has of it is told)
    assert!(collected.len() == 20 && collected.iter().all(|work| work["place"].is_null() && work["book"].is_string()), "{collected:?}");
    let place =
        |works: &[Value], n: usize| works.iter().find(|work| work["title"] == title(n)).map(|work| (work["place"].as_f64().unwrap() as usize, work["part"].clone(), work["book"].clone())).unwrap();
    assert_eq!(place(isfdb, 4), (5, json!(PARTS[0]), json!(card(4))));
    assert_eq!(place(isfdb, 41), (1, json!(PARTS[1]), json!(card(41))));
    assert_eq!((place(wikidata, 50), place(wikidata, 51)), ((51, Value::Null, json!(card(50))), (50, Value::Null, Value::Null)));
    assert_eq!(place(whole, 101), (100, Value::Null, json!(card(101))));
    let differ: usize = [4, 5, 50, 51, 100, 101].iter().filter(|n| place(wikidata, **n).0 != place(whole, **n).0 || place(isfdb, **n).0 != (**n - 1) % 40 + 1).count();
    assert_eq!(differ, 6);
    // the library's alone, without asking again
    let (mine, _) = read_lists(&mut assistant, json!({ "name": "the lantern estuary", "mine": true }));
    assert!(mine.values().take(1).all(|works| works.len() == 80), "{:?}", mine.iter().map(|(name, works)| (name, works.len())).collect::<Vec<_>>());
    assert_eq!(asked.lock().unwrap().len(), requests, "a page was asked of the sources again");

    // --- One order for the eighty, in two calls; one number that is none refused by its field
    let words = |n: usize| (card(n), json!({ "series": part(n), "seriesIndex": (n - 1) % 40 + 1, "cycle": SAGA, "cycleIndex": n, "reason": format!("Two lists of three put it {n}th.") }));
    let mut first: Map<String, Value> = owned().take(60).map(words).collect();
    first[&card(11)]["cycleIndex"] = "eleventh".into();
    first.insert("nobody".into(), json!({ "cycleIndex": 3, "reason": "No such book." }));
    let order = |books: Map<String, Value>| json!({ "name": SAGA, "numbers": "story", "read": ["ISFDB", "https://books.example/the-estuary"], "books": books });
    told.lock().unwrap().clear();
    let answer = assistant.call("series_propose", order(first)).unwrap();
    let batch = answer["batch"].as_str().unwrap().to_string();
    assert_eq!((&answer["taken"], answer["refused"].as_array().unwrap().len()), (&json!(59), 2), "{answer}");
    let of = |id: &str| answer["refused"].as_array().unwrap().iter().find(|one| one["id"] == id).unwrap();
    let refused = of(&card(11));
    assert!(refused["code"] == "proposalRefused" && refused["detail"].as_str().unwrap().starts_with("cycleIndex: "), "{answer}");
    assert_eq!(of("nobody")["code"], "bookNotInLibrary");
    assert!(told.lock().unwrap().iter().any(|told| matches!(told, Told::BatchChanged { batch: changed, .. } if *changed == batch)));
    let mut rest = order(owned().skip(60).chain([11]).map(words).collect());
    rest["batch"] = batch.as_str().into();
    // (one text for a list of them: Claude Code wrote it so, and its forty places again for it)
    rest["read"] = "ISFDB".into();
    let mut other = rest.clone();
    other["numbers"] = "published".into();
    let (code, detail) = assistant.refusal("series_propose", other);
    assert!(code == "proposalRefused" && detail.starts_with("batch: its numbers are \"story\""), "{detail}");
    assert_eq!(assistant.call("series_propose", rest).unwrap(), json!({ "batch": batch, "taken": 21, "refused": [] }));

    // --- The batch: each book's place before and after, and what every list says of it
    let review = held(&made.data, &batch);
    let said = review.order.clone().unwrap();
    assert_eq!((review.kind.as_deref(), said.name.as_str(), said.field.as_str(), said.numbers.as_str(), said.read.len()), (Some("order"), SAGA, "cycle", "story", 2));
    assert_eq!(
        said.lists.iter().map(|list| (list.source.as_str(), list.numbers.as_str(), list.works)).collect::<Vec<_>>(),
        [("isfdb", "listed", 120), ("hardcover", "listed", 120), ("hardcover", "none", 30), ("wikidata", "listed", 120)]
    );
    assert_eq!(review.batch.books.len(), 80);
    for d in &review.batch.books {
        let n: usize = review.cards[&d.id].strip_prefix("saga-").unwrap().parse().unwrap();
        let was = &before[&card(n)];
        assert_eq!((d.current.cycle_index, d.proposed.cycle.as_deref(), d.proposed.cycle_index), (was.cycle.as_ref().and_then(|c| c.index), Some(SAGA), Some(n as f64)));
        assert_eq!((d.current.series_index, d.proposed.series_index), (was.series.as_ref().and_then(|s| s.index), Some(((n - 1) % 40 + 1) as f64)));
        assert_eq!((&d.proposed.title, &d.proposed.languages, d.proposed.pubdate.as_deref()), (&was.title, &was.languages, was.published.as_deref()));
        assert_eq!(d.places.len(), if n <= 30 { 4 } else { 3 }, "{n}: {:?}", d.places);
        assert!(d.places.iter().find(|p| p.source == "isfdb").is_some_and(|p| p.part.as_deref() == Some(part(n))));
        assert!(d.sources["cycle"][0].code == "assistant" && d.flags.iter().any(|flag| flag.code == "aiPlacement"));
    }
    let shown = assistant.call("organize_book", json!({ "batch": batch, "book": card(4) })).unwrap();
    assert_eq!(shown["places"][0], json!({ "source": "isfdb", "name": SAGA, "place": 5.0, "part": PARTS[0] }));
    assert_eq!(assistant.refusal("organize_ask_again", json!({ "batch": batch, "book": card(4), "guess": { "title": "x", "authors": ["y"] } })).0, "proposalRefused");
    let status = assistant.call("organize_status", json!({ "batch": batch })).unwrap();
    assert_eq!((&status["finished"], &status["toRead"], &status["total"]), (&json!(true), &json!(0), &json!(80)));
    assert_eq!(review::list(&made.data)[0].kind.as_deref(), Some("order"));

    // --- Nothing in the library until the window's own command writes the batch
    assert!(files_of([&made.library, &made.library]) == files, "a tool wrote in the library");
    // (what the user changed on a card meanwhile, which the order says nothing of, stays)
    let place = index::by_card_id(&made.data, &card(1)).unwrap().unwrap();
    crate::folder::card::Open::book(&made.library, &made.data, place.id).unwrap().1.write(|card| card.published = Some("1931-05-01".into())).unwrap();
    let outcome = keep(&made, &batch);
    assert_eq!((outcome.applied.len(), outcome.failed.len()), (80, 0), "{:?}", outcome.failed);
    let written = cards(&made);
    for (id, was) in &before {
        let (card, n) = (&written[id], id.strip_prefix("saga-").unwrap().parse::<usize>().unwrap());
        assert_eq!(card.cycle, Some(SeriesRef { name: SAGA.into(), index: Some(n as f64) }));
        assert_eq!(card.series, Some(SeriesRef { name: part(n).into(), index: Some(((n - 1) % 40 + 1) as f64) }));
        let same = |card: &Card| (card.title.clone(), card.authors.clone(), card.tags.clone(), card.languages.clone(), card.organized.clone());
        assert_eq!(same(card), same(was));
        assert_eq!(card.published.as_deref(), Some(if n == 1 { "1931-05-01" } else { "2011-01-01" }));
    }
    let kept = rules::read(&made.library).unwrap();
    assert_eq!(kept.sagas, BTreeMap::from([(SAGA.to_string(), Saga { numbers: "story".into(), read: vec!["ISFDB".into(), "https://books.example/the-estuary".into()] })]));
    assert_eq!(assistant.call("rules_get", json!({})).unwrap()["sagas"], json!([{ "name": SAGA, "numbers": "story" }]));

    // --- The next batch, whose sources number the saga another way, renumbers none of them
    let again = as_collected(&made, "next", &kept, &[2, 7, 40]);
    for d in &again.batch.books {
        let card = &written[&again.cards[&d.id]];
        assert_eq!((d.proposed.series.clone(), d.proposed.series_index), (card.series.as_ref().map(|s| s.name.clone()), card.series.as_ref().and_then(|s| s.index)));
        assert!(d.proposed.cycle.is_none() && !d.sources.contains_key("cycle"), "{:?}", d.proposed);
    }
    keep(&made, "next");
    let after = cards(&made);
    assert!(written.iter().all(|(id, card)| (&after[id].series, &after[id].cycle) == (&card.series, &card.cycle)));

    // --- Taken back: each card's place as it was, and the saga no longer kept once the last is
    let books = held(&made.data, &batch).batch.books;
    for (at, d) in books.iter().enumerate() {
        assert_eq!(rules::read(&made.library).unwrap().sagas.len(), 1, "after {at} taken back");
        apply::revert_in_batch(&made.library, &made.data, &batch, d.id).unwrap();
    }
    assert!(rules::read(&made.library).unwrap().sagas.is_empty());
    let back = cards(&made);
    assert!(before.iter().all(|(id, card)| (&back[id].series, &back[id].cycle) == (&card.series, &card.cycle)));
    // and the sources number them again
    let free = as_collected(&made, "free", &Rules::default(), &[2]);
    assert_eq!((free.batch.books[0].proposed.cycle.as_deref(), free.batch.books[0].proposed.cycle_index), (Some(SAGA), Some(77.0)));
}

/// A batch of these works as if the sources had been asked: ISFDB puts each 77th of the saga, and 9th
/// of its series.
fn as_collected(made: &Made, id: &str, rules: &Rules, works: &[usize]) -> ReviewBatch {
    let folder = review::cand_dir(&made.data, id);
    std::fs::create_dir_all(&folder).unwrap();
    for n in works {
        let place = index::by_card_id(&made.data, &card(*n)).unwrap().unwrap();
        let read = Card::read(&made.library.join(&place.folder)).unwrap();
        let (current, _) = gather::describe(&made.library, place.id, &place.folder, &read, None);
        let isfdb = json!([{ "title": title(*n), "authors": ["Ada Vale"], "date": "1950-01-00", "type": "NOVEL", "series": part(*n), "series_number": "9", "series_count": 40, "saga": [{ "name": SAGA, "position": 77, "total": 120 }] }]);
        std::fs::write(folder.join(format!("{}.json", place.id)), json!({ "id": place.id, "card": read.id, "current": current, "isfdb": isfdb }).to_string()).unwrap();
    }
    review::create_collected(&made.data, id, id, NOW, rules, Default::default()).unwrap()
}

#[test]
fn a_new_book_of_a_saga_in_order_is_left_without_a_place() {
    let made = library("saga-new");
    // (book 4 is in the saga by no card yet; book 7 is, with a number of the user's)
    let kept = |name: &str| Rules { sagas: BTreeMap::from([(name.to_string(), Saga { numbers: "story".into(), read: vec![] })]), ..Default::default() };
    let batch = as_collected(&made, "cycle", &kept("the lantern estuary"), &[4, 7]);
    let book = |batch: &ReviewBatch, n: usize| batch.batch.books.iter().find(|d| batch.cards[&d.id] == card(n)).unwrap().clone();
    let (new, had) = (book(&batch, 4), book(&batch, 7));
    assert_eq!((new.proposed.cycle.as_deref(), new.proposed.cycle_index), (Some(SAGA), None));
    let note = new.notes.iter().find(|note| note.code == "sagaOrderKept").unwrap();
    assert_eq!(note.str("name"), SAGA);
    assert!(!new.sources["cycle"].iter().any(|word| word.code == "isfdbSagaPlace"), "{:?}", new.sources);
    assert!(had.proposed.cycle.is_none() && !had.notes.iter().any(|note| note.code == "sagaOrderKept"));
    assert_eq!(had.proposed.series_index, Some(7.0));

    // the saga numbered in the series' own field: the book is written without a number, not as the first
    let batch = as_collected(&made, "series", &kept(PARTS[0]), &[4, 7]);
    let new = book(&batch, 4);
    assert_eq!((new.proposed.series.as_deref(), new.proposed.series_index, new.proposed.unnumbered), (Some(PARTS[0]), None, true));
    keep(&made, "series");
    let written = cards(&made);
    assert_eq!(written[&card(4)].series, Some(SeriesRef { name: PARTS[0].into(), index: None }));
    assert_eq!(written[&card(7)].series, Some(SeriesRef { name: PARTS[0].into(), index: Some(7.0) }));
}

/// Two calls about one same saga that nobody asked the sources about yet, both of them running: one
/// asking begins, and each is told where it is. (Until 2026-12-28 the second was now and then
/// refused by `alreadyRunning`, beside the very asking it was about.)
#[test]
fn two_calls_at_once_begin_one_asking() {
    let made = library("saga-at-once");
    let gate = Arc::new(Mutex::new(()));
    let (at, asked) = sources(gate.clone());
    stand_in_for_searches_of(&made.data, &at);
    let (connector, _) = connector(&made.data);
    connector.follow(&everything_on());
    let mut assistant = Assistant::at(&made.data, Revision::Of2025);
    let shut = gate.lock().unwrap();
    // each has seen that nothing is asked, and goes no further, when the other looks: if it may
    let count = connector.shared.words_asked.held();
    for _ in 0..2 {
        assistant.send("series_lists", json!({ "name": SAGA }));
    }
    std::thread::sleep(Duration::from_millis(500));
    drop(count);
    for _ in 0..2 {
        let answer = assistant.read().unwrap();
        assert_eq!(answer["result"]["structuredContent"]["finished"], false, "{answer}");
    }
    drop(shut);
    let until = Instant::now() + Duration::from_secs(30);
    while assistant.call("series_lists", json!({ "name": SAGA })).unwrap()["finished"] == false {
        assert!(Instant::now() < until, "the sources are still asked");
    }
    let asked = asked.lock().unwrap();
    // (each source is asked once: ISFDB for its page, by one request)
    assert_eq!(asked.iter().filter(|address| address.starts_with("www.isfdb.org/cgi-bin/se.cgi")).count(), 1, "{asked:?}");
}

#[test]
fn what_cannot_be_put_in_order_is_said() {
    let made = library("saga-refused");
    let gate = Arc::new(Mutex::new(()));
    let (at, asked) = sources(gate.clone());
    stand_in_for_searches_of(&made.data, &at);
    let (connector, _) = connector(&made.data);
    connector.follow(&everything_on());
    let mut assistant = Assistant::at(&made.data, Revision::Of2025);
    let order = |books: Value| json!({ "name": SAGA, "numbers": "listed", "read": [], "books": books });
    let many: Map<String, Value> = (0..201).map(|n| (format!("saga-{n}"), json!({}))).collect();
    let first = json!({ card(1): { "cycleIndex": 1, "reason": "First." } });
    for (tool, wrong, code, says) in [
        ("series_lists", json!({ "name": "it" }), "connectorBadArgument", "`name` is too short"),
        ("series_lists", json!({ "name": SAGA, "cursor": "100" }), "connectorBadArgument", "`cursor` goes on"),
        ("series_lists", json!({ "name": SAGA, "url": "https://books.example" }), "connectorBadArgument", "`url` is not an argument"),
        ("series_propose", order(many.into()), "connectorTooMany", "200"),
        ("series_propose", order(json!({})), "connectorBadArgument", "`books` must be an object"),
        // nothing to set it beside
        ("series_propose", order(first.clone()), "proposalRefused", "listedAs: no source was asked about \"The Lantern Estuary\""),
    ] {
        let (is, detail) = assistant.refusal(tool, wrong);
        assert!(is == code && detail.starts_with(says), "{tool}: {is} {detail}");
    }
    assert!(asked.lock().unwrap().is_empty());

    // --- While the lists are asked, a call says where they are and no other asking begins
    let shut = gate.lock().unwrap();
    let at = assistant.call("series_lists", json!({ "name": SAGA })).unwrap();
    assert!(at["finished"] == false && at["total"] == 3 && at["asking"].as_str().unwrap().ends_with("Wikidata"), "{at}");
    assert_eq!(assistant.refusal("organize_start", json!({ "books": [card(1)] })).0, "alreadyRunning");
    assert_eq!(assistant.call("organize_batches", json!({})).unwrap(), json!({ "batches": [], "total": 0 }));
    // stopped by the user: what is missing is said, and nothing is asked again behind their back
    connector.shared.collect.cancel.store(true, std::sync::atomic::Ordering::SeqCst);
    drop(shut);
    let until = Instant::now() + Duration::from_secs(30);
    let stopped = loop {
        let at = assistant.call("series_lists", json!({ "name": SAGA })).unwrap();
        if at["finished"] == true {
            break at;
        }
        assert!(Instant::now() < until, "{at}");
    };
    assert_eq!((&stopped["lists"], &stopped["failed"]), (&json!([]), &json!(["hardcover", "isfdb", "wikidata"])), "{stopped}");

    // --- With the lists read by the window's own command, or earlier: a mixed order, an order by names
    // (the client made after the stand-in: one made before would ask the real sources)
    let _standing = crate::net::testing::searching_for(&made.data);
    let http = crate::releases::http::Http::new();
    let errors = crate::series_search::ask(&http, &made.data, SAGA, "en", None, &["wikidata"], crate::now_secs(), &|_, _| {}).unwrap();
    assert!(errors.is_empty(), "{errors:?}");
    let mixed = json!({ card(1): { "cycleIndex": 1, "reason": "First." }, card(2): { "seriesIndex": 2, "reason": "Second." } });
    let (code, detail) = assistant.refusal("series_propose", order(mixed));
    assert!(code == "proposalRefused" && detail.starts_with("books: 1 have a cycle and 1 have none"), "{detail}");
    // every book refused, no batch is made
    let none = assistant.call("series_propose", order(json!({ card(1): { "cycleIndex": 1 }, card(2): 2 }))).unwrap();
    assert_eq!((&none["batch"], &none["taken"], &none["refused"][1]["detail"]), (&Value::Null, &json!(0), &json!("reason: one is asked for each book")), "{none}");
    assert!(review::list(&made.data).is_empty());
    // the saga under the user's own name, its lists read under another
    let mut french = order(first);
    french["name"] = "L'Estuaire aux lanternes".into();
    assert_eq!(assistant.refusal("series_propose", french.clone()).0, "proposalRefused");
    french["listedAs"] = json!([SAGA]);
    let made_so = assistant.call("series_propose", french.clone()).unwrap();
    let batch = held(&made.data, made_so["batch"].as_str().unwrap());
    assert_eq!((batch.batch.books[0].proposed.cycle.as_deref(), batch.batch.books[0].places.len()), (Some("L'Estuaire aux lanternes"), 1));

    // --- Ten orders that wait, and no more: one of them still takes books, and one kept makes room
    let id = made_so["batch"].as_str().unwrap();
    let sorting = made.data.join("sorting");
    for n in 0..9 {
        let copy = sorting.join(format!("waits-{n}"));
        std::fs::create_dir(&copy).unwrap();
        for file in std::fs::read_dir(sorting.join(id)).unwrap().flatten().filter(|file| file.path().is_file()) {
            std::fs::copy(file.path(), copy.join(file.file_name())).unwrap();
        }
    }
    let (code, detail) = assistant.refusal("series_propose", french.clone());
    assert!(code == "proposalRefused" && detail.starts_with("batch: 10 orders are already waiting"), "{detail}");
    assert_eq!(review::list(&made.data).len(), 10);
    french["batch"] = id.into();
    assert_eq!(assistant.call("series_propose", french.clone()).unwrap()["batch"], id);
    review::remove(&made.data, "waits-0").unwrap();
    french.as_object_mut().unwrap().remove("batch");
    assert_eq!(assistant.call("series_propose", french).unwrap()["taken"], 1);

    // --- The area turned off: neither answers
    let mut off = everything_on();
    off.areas.organize = false;
    connector.follow(&off);
    for (tool, given) in [("series_lists", json!({ "name": SAGA })), ("series_propose", json!({ "name": SAGA, "numbers": "story", "read": [], "books": {} }))] {
        assert_eq!(assistant.refusal(tool, given).0, "connectorAreaOff");
    }
}
