//! Check tool for ISFDB in the release watch: looks in ISFDB's file for every series of a library
//! saved as JSON (the dev library, public/dev/library.json) and prints what it finds, next to
//! what an earlier check without Hardcover kept (Wikidata, public/dev/releases.json).
//!
//! cargo run --release --example isfdb_check -- <isfdb.db> <library.json> [<releases.json>] [series…]

use armarius_lib::calibre::Book;
use armarius_lib::releases::{self, VolumeStatus, isfdb};
use serde_json::Value;
use std::io::Write;

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let usage = "usage: isfdb_check <isfdb.db> <library.json> [releases.json] [series…]";
    assert!(args.len() >= 2, "{usage}");
    let file = isfdb::Isfdb::open(std::path::Path::new(&args.remove(0))).expect("ISFDB's file");
    let books: Vec<Book> = serde_json::from_str(&std::fs::read_to_string(&args[0]).expect("library")).expect("books");
    let books: Vec<releases::WatchedBook> = books.iter().map(releases::WatchedBook::from).collect();
    let before: Value = args.get(1).and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
    let only: Vec<&String> = args.iter().skip(2).collect();
    let (units, cycles) = releases::units(&books);
    let shelf = releases::Shelf::new(&books);
    let today = releases::ymd(releases::now());
    let (mut gained, mut both, mut lost, mut neither) = (Vec::new(), 0, Vec::new(), 0);
    for unit in units.iter().filter(|u| only.is_empty() || only.contains(&&u.series)) {
        let old = &before["units"][&unit.key];
        let wikidata = old["status"].as_str() == Some("ok");
        let old_owned = old["volumes"].as_array().map(|v| v.iter().filter(|v| v["status"] == "owned").count()).unwrap_or(0);
        let old_all = old["volumes"].as_array().map(|v| v.len()).unwrap_or(0);
        let found = isfdb::find(&file, &unit.series, &unit.authors, &unit.language, &unit.owned).expect("ISFDB's file");
        let line = match &found {
            Some(catalog) => {
                let volumes = releases::classify(catalog, &unit.owned, &unit.elsewhere, &shelf, None, &today, releases::now());
                let count = |s: VolumeStatus| volumes.iter().filter(|v| v.status == s).count();
                let not_owned: Vec<String> = volumes
                    .iter()
                    .filter(|v| v.status != VolumeStatus::Owned)
                    .take(6)
                    .map(|v| format!("{}{} {}", if v.status == VolumeStatus::Upcoming { "+" } else { "" }, v.position, v.title))
                    .collect();
                // as the watch does: a list recognizing fewer than half the books owned is not
                // the series; a saga is then followed cycle by cycle
                let weak = unit.owned.len() >= 3 && count(VolumeStatus::Owned) * 2 < unit.owned.len();
                let verdict = match (weak, cycles.contains_key(&unit.key)) {
                    (false, _) => "",
                    (true, true) => " (too few recognized: followed cycle by cycle)",
                    (true, false) => " (too few recognized: not this series)",
                };
                format!(
                    "{} [ISFDB: {}]{verdict} owned {}/{} · missing {} · upcoming {} | Wikidata: {}  {}",
                    unit.series,
                    catalog.name,
                    count(VolumeStatus::Owned),
                    unit.owned.len(),
                    count(VolumeStatus::Missing),
                    count(VolumeStatus::Upcoming),
                    if wikidata { format!("owned {old_owned}/{old_all} listed") } else { "not found".into() },
                    not_owned.join(" · ")
                )
            }
            None => format!("{} [ISFDB: not found] | Wikidata: {}", unit.series, if wikidata { format!("owned {old_owned}/{old_all} listed") } else { "not found".into() }),
        };
        match (found.is_some(), wikidata) {
            (true, false) => gained.push(unit.series.clone()),
            (true, true) => both += 1,
            (false, true) => lost.push(unit.series.clone()),
            (false, false) => neither += 1,
        }
        println!("{line}");
        let _ = std::io::stdout().flush();
    }
    println!("\nfound by ISFDB, not by Wikidata: {} · by both: {both} · by Wikidata only: {} · by neither: {neither}", gained.len(), lost.len());
    println!("ISFDB only: {}", gained.join(", "));
    println!("Wikidata only: {}", lost.join(", "));
}
