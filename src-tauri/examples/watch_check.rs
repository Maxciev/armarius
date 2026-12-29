//! Check tool for the release watch: checks the named series of an imported library
//! and prints what was found. The Hardcover key comes from HARDCOVER_API_TOKEN.
//!
//! cargo run --release --example watch_check -- "<data folder>" "Series one" "Series two"…

use armarius_lib::{library, releases, settings};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let data = PathBuf::from(args.first().expect("usage: watch_check <data folder> [series…]"));
    let books = library::watched_books(&data).expect("library").expect("an imported library");
    let only: Option<HashSet<String>> = if args.len() > 1 { Some(args[1..].iter().cloned().collect()) } else { None };
    let current = settings::load(&data);
    let summary = releases::run(&data, &books, &current, true, only, &Arc::new(AtomicBool::new(false)), |event| {
        if let releases::Event::Unit { unit } = event {
            let count = |s: releases::VolumeStatus| unit.volumes.iter().filter(|v| v.status == s).count();
            println!(
                "{}{} [{:?}, {}] owned {} · missing {} · upcoming {}{}",
                unit.series,
                unit.cycle.as_deref().map(|c| format!(" › {c}")).unwrap_or_default(),
                unit.status,
                unit.source_name.as_deref().unwrap_or("-"),
                count(releases::VolumeStatus::Owned),
                count(releases::VolumeStatus::Missing),
                count(releases::VolumeStatus::Upcoming),
                if unit.by_cycle { " (followed by cycle)" } else { "" }
            );
            if std::env::var_os("WATCH_VERBOSE").is_some() {
                for v in unit.volumes.iter().filter(|v| v.status == releases::VolumeStatus::Owned) {
                    println!("      owned #{} {} -> book {:?}", v.position, v.title, v.owned_book_id);
                }
            }
            if !unit.by_cycle {
                for v in unit.volumes.iter().filter(|v| v.status != releases::VolumeStatus::Owned).take(8) {
                    println!(
                        "      {:?} #{} {} ({})",
                        v.status,
                        v.position,
                        v.title,
                        v.date.as_deref().or(v.year.map(|_| "").filter(|_| false)).unwrap_or(&v.year.map(|y| y.to_string()).unwrap_or_default())
                    );
                }
            }
            // what a second source added to the list, and what the two say otherwise
            if let Some(second) = &unit.second {
                println!("      second: {} [{}], answered {}", second.source, second.name, releases::ymd(second.answered_at));
                for v in unit.volumes.iter().filter(|v| v.added_by.is_some() || v.other_title.is_some()) {
                    println!("        volume #{} {}{}", v.position, v.title, v.other_title.as_deref().map(|t| format!(" (owned as {t})")).unwrap_or_default());
                }
                for b in unit.bundles.iter().filter(|b| b.added_by.is_some()) {
                    println!("        holds {:?} {}", b.positions, b.title);
                }
                for d in &second.disputes {
                    println!("        {:?} {} (first {:?}, second {:?})", d.about, d.title, d.first, d.second);
                }
            }
            if let Some(error) = &unit.error {
                println!("      error: {error}");
            }
        }
    })
    .unwrap_or_else(|e| {
        eprintln!("failed: {e}");
        std::process::exit(1);
    });
    println!("checked {} · not found {} · errors {}", summary.checked, summary.not_found, summary.errors);
}
