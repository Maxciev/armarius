//! Check tool for ISFDB in the release watch: asks ISFDB about every series of a library
//! saved as JSON (the dev library, public/dev/library.json) and prints what it finds, next to
//! what an earlier check without Hardcover kept (Wikidata, public/dev/releases.json).
//!
//! cargo run --release --example isfdb_check -- <library.json> [<releases.json>] [series…]

use armarius_lib::calibre::Book;
use armarius_lib::releases::{self, VolumeStatus, http::Http, isfdb};
use serde_json::Value;
use std::io::Write;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let books: Vec<Book> = serde_json::from_str(
        &std::fs::read_to_string(
            args.first()
                .expect("usage: isfdb_check <library.json> [releases.json] [series…]"),
        )
        .expect("library"),
    )
    .expect("books");
    let before: Value = args
        .get(1)
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null);
    let only: Vec<&String> = args.iter().skip(2).collect();
    let (units, cycles) = releases::units(&books);
    let http = Http::new();
    // the authors' pages, kept a few hours from one check to the next, as the app does
    isfdb::keep_pages_in(std::env::temp_dir().join("armarius-isfdb-check"));
    let shelf = releases::Shelf::new(&books);
    let today = releases::ymd(releases::now());
    let (mut gained, mut both, mut lost, mut neither, mut unreachable) =
        (Vec::new(), 0, Vec::new(), 0, Vec::new());
    for unit in units
        .iter()
        .filter(|u| only.is_empty() || only.contains(&&u.series))
    {
        let old = &before["units"][&unit.key];
        let wikidata = old["status"].as_str() == Some("ok");
        let old_owned = old["volumes"]
            .as_array()
            .map(|v| v.iter().filter(|v| v["status"] == "owned").count())
            .unwrap_or(0);
        let old_all = old["volumes"].as_array().map(|v| v.len()).unwrap_or(0);
        let found = isfdb::find(
            &http,
            &unit.series,
            &unit.authors,
            &unit.language,
            &unit.owned,
        );
        let line = match &found {
            Some(catalog) => {
                let volumes = releases::classify(
                    catalog,
                    &unit.owned,
                    &unit.elsewhere,
                    &shelf,
                    None,
                    &today,
                    releases::now(),
                );
                let count = |s: VolumeStatus| volumes.iter().filter(|v| v.status == s).count();
                let not_owned: Vec<String> = volumes
                    .iter()
                    .filter(|v| v.status != VolumeStatus::Owned)
                    .take(6)
                    .map(|v| {
                        format!(
                            "{}{} {}",
                            if v.status == VolumeStatus::Upcoming {
                                "+"
                            } else {
                                ""
                            },
                            v.position,
                            v.title
                        )
                    })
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
                    if wikidata {
                        format!("owned {old_owned}/{old_all} listed")
                    } else {
                        "not found".into()
                    },
                    not_owned.join(" · ")
                )
            }
            None if isfdb::resting() => format!(
                "{} [ISFDB: unreachable, resting] | Wikidata: {}",
                unit.series,
                if wikidata {
                    format!("owned {old_owned}/{old_all} listed")
                } else {
                    "not found".into()
                }
            ),
            None => format!(
                "{} [ISFDB: not found] | Wikidata: {}",
                unit.series,
                if wikidata {
                    format!("owned {old_owned}/{old_all} listed")
                } else {
                    "not found".into()
                }
            ),
        };
        if found.is_none() && isfdb::resting() {
            unreachable.push(unit.series.clone());
        } else {
            match (found.is_some(), wikidata) {
                (true, false) => gained.push(unit.series.clone()),
                (true, true) => both += 1,
                (false, true) => lost.push(unit.series.clone()),
                (false, false) => neither += 1,
            }
        }
        println!("{line}");
        let _ = std::io::stdout().flush();
    }
    println!(
        "\nfound by ISFDB, not by Wikidata: {} · by both: {both} · by Wikidata only: {} · by neither: {neither}",
        gained.len(),
        lost.len()
    );
    println!("ISFDB only: {}", gained.join(", "));
    println!("Wikidata only: {}", lost.join(", "));
    println!(
        "ISFDB unreachable (not counted): {}",
        unreachable.join(", ")
    );
}
