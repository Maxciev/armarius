//! What a national catalogue (`sorting::catalogue`: the BnF, OPAC SBN) adds to books in its
//! language: collects the sources about each book of a list, and prints what Armarius would propose,
//! how long the catalogue took and what it said. Nothing is written to a library.
//!
//!   cargo run --example catalogue_check -- <data folder> <list.json> [--only-catalogue] [--json <folder>]
//!
//! The list: `[{ "title": …, "authors": […], "languages": ["ita"], "isbn": …, "file": "<an EPUB>" }]`,
//! all but the title left out at will. With `--only-catalogue`, the other sources are not asked.
//! The Hardcover and Google Books keys of the data folder are used when there are some (they are
//! never printed): give it a copy, never the real one.

use armarius_lib::settings;
use armarius_lib::sorting::collect::{Net, book_language, collect_book, search_authors, search_titles};
use armarius_lib::sorting::evidence::{Evidence, Override};
use armarius_lib::sorting::isfdb::Authors;
use armarius_lib::sorting::{SortConfig, TagsConfig, arbitrate, catalogue};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let keep = args.iter().position(|a| a == "--json").map(|at| {
        let folder = PathBuf::from(args.remove(at + 1));
        args.remove(at);
        std::fs::create_dir_all(&folder).expect("json folder");
        folder
    });
    let alone = args.iter().position(|a| a == "--only-catalogue").map(|at| args.remove(at)).is_some();
    let [data, list] = args.as_slice() else {
        eprintln!("catalogue_check <data folder> <list.json> [--only-catalogue] [--json <folder>]");
        return;
    };
    let data = PathBuf::from(data);
    let books: Vec<Value> = serde_json::from_slice(&std::fs::read(list).expect("the list")).expect("a list of books");
    let saved = settings::load(&data);
    let net = Net::new(Arc::new(AtomicBool::new(false)), settings::hardcover_token(&saved), settings::google_books_key(&saved));
    let known = Authors::kept_in(data, Default::default());
    let config = SortConfig { own_rules: true, tags: Some(TagsConfig { replace: false, protected: Vec::new() }), ..Default::default() };
    for (n, book) in books.iter().enumerate() {
        let current = json!({ "id": n, "title": book["title"], "authors": book["authors"], "languages": book["languages"], "series": book["series"], "series_index": book["series_index"],
            "pubdate": book["pubdate"], "comments_len": 0, "identifiers": { "isbn": book["isbn"] } });
        let started = Instant::now();
        // (when each source begins to be asked)
        let steps: RefCell<Vec<(String, f64)>> = RefCell::default();
        let found = if alone {
            let strings = |value: &Value| value.as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect::<Vec<_>>();
            let language = book_language(&current, &Value::Null);
            let isbns: Vec<String> = book["isbn"].as_str().map(String::from).into_iter().collect();
            let titles = search_titles(book["title"].as_str().unwrap_or(""));
            let answer = catalogue::of_language(&language).map_or(Value::Null, |national| national.ask(&net, &titles, &search_authors(&strings(&book["authors"])), &isbns));
            json!({ "id": n, "current": current, "language": language, "catalogue": answer })
        } else {
            collect_book(&net, &known, &current, book["file"].as_str().map(std::path::Path::new), &|name| steps.borrow_mut().push((name.to_string(), started.elapsed().as_secs_f64())))
        };
        let whole = started.elapsed().as_secs_f64();
        if let Some(folder) = &keep {
            let _ = std::fs::write(folder.join(format!("{n:02}.json")), serde_json::to_vec_pretty(&found).unwrap_or_default());
        }
        let steps = steps.into_inner();
        let took = |name: &str| steps.iter().position(|(step, _)| step == name).map(|at| steps.get(at + 1).map_or(whole, |(_, next)| *next) - steps[at].1);
        let evidence: Evidence = serde_json::from_value(found.clone()).expect("evidence");
        let d = arbitrate(&evidence, &Override::default(), &config);
        let p = &d.proposed;
        let from = |key: &str| d.sources.get(key).map(|s| s.iter().map(|m| format!("{} {}{}", m.code, m.str("name"), m.str("store"))).collect::<Vec<_>>().join("+")).unwrap_or_default();
        let answer = &found["catalogue"];
        let name = answer["catalogue"].as_str().map(|id| catalogue::of_answer(id).name);
        println!(
            "#{n} {} [{}] {whole:.1} s, {} {:.1} s: {}",
            book["title"].as_str().unwrap_or(""),
            found["language"].as_str().unwrap_or("?"),
            name.unwrap_or("no catalogue"),
            name.and_then(took).unwrap_or(if alone { whole } else { 0.0 }),
            answer["editions"].as_array().map_or(answer["error"].as_str().unwrap_or("not asked").to_string(), |e| format!("{} editions", e.len()))
        );
        println!("    series {:?} {:?} ({})", p.series, p.series_index, from("series"));
        println!("    date {:?} ({}), title {:?} ({})", p.pubdate, from("pubdate"), p.title, from("title"));
        println!("    original {:?}, summary {} ({})", evidence.catalogue.as_ref().and_then(|c| c.original_title()), p.comments_html.as_deref().map_or(0, |c| c.chars().count()), from("comments"));
        let answered = |key: &str| found[key].as_array().map_or(found[key].is_object() && found[key]["error"].is_null(), |list| list.iter().any(|one| one["error"].is_null()));
        println!("    known by {}", ["catalogue", "isfdb", "apple", "ol", "gbooks", "wiki", "hardcover"].into_iter().filter(|key| answered(key)).collect::<Vec<_>>().join(", "));
    }
}
