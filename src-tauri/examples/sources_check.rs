//! Check tool for the release watch: asks every source (Hardcover when a key is saved, ISFDB,
//! Wikidata) about the named series of the library, and prints each list found, then what the
//! watch keeps. Nothing is written but ISFDB's file, brought in the data folder.
//!
//! cargo run --release --example sources_check -- "<data folder>" <series>…

use armarius_lib::releases::{self, VolumeStatus, hardcover, http::Http, isfdb, wikidata};
use armarius_lib::{library, settings};
use std::path::PathBuf;

fn show(label: &str, catalog: &releases::Catalog) {
    println!("  {label}: {} ({}) — {} volumes", catalog.name, catalog.url, catalog.volumes.len());
    for v in &catalog.volumes {
        println!("      {:>5} {} ({:?}) readers {:?}", v.position, v.title, v.year, v.readers);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let data = PathBuf::from(args.first().expect("usage: sources_check <data folder> <series>…"));
    let books = library::watched_books(&data).expect("library").expect("an imported library");
    let token = settings::hardcover_token(&settings::load(&data));
    let (units, _) = releases::units(&books);
    let shelf = releases::Shelf::new(&books);
    let http = Http::new();
    let file = isfdb::Isfdb::brought(&data, &Default::default());
    if file.is_none() {
        println!("(no file of ISFDB's)");
    }
    for unit in units.iter().filter(|u| args[1..].contains(&u.series)) {
        println!("{} — {:?}, {}, {} owned", unit.series, unit.authors, unit.language, unit.owned.len());
        if let Some(token) = &token {
            for name in releases::search_names(&unit.series) {
                match hardcover::find(&http, token, &name, &unit.authors, &unit.owned) {
                    Ok(Some(c)) => show(&format!("Hardcover «{name}»"), &c),
                    Ok(None) => println!("  Hardcover «{name}»: nothing"),
                    Err(e) => println!("  Hardcover «{name}»: {e}"),
                }
            }
        } else {
            println!("  (no Hardcover key)");
        }
        match file.as_ref().and_then(|file| isfdb::find(file, &unit.series, &unit.authors, &unit.language, &unit.owned).expect("ISFDB's file")) {
            Some(c) => show("ISFDB", &c),
            None => println!("  ISFDB: nothing"),
        }
        match wikidata::find(&http, &unit.series, &unit.language, &unit.owned) {
            Ok(Some(c)) => show("Wikidata", &c),
            Ok(None) => println!("  Wikidata: nothing"),
            Err(e) => println!("  Wikidata: {e}"),
        }
        match releases::check_one(&http, file.as_ref(), token.as_deref(), unit, &shelf) {
            Ok(result) => {
                println!("  kept: {:?} {:?}", result.source, result.source_name);
                for v in &result.volumes {
                    println!("      {:>5} {} {}", v.position, v.title, if v.status == VolumeStatus::Owned { "(owned)" } else { "" });
                }
            }
            Err(e) => println!("  kept: error {e}"),
        }
    }
}
