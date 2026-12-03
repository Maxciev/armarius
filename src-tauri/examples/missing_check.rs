//! Check tool for "Missing books": the last results of the release watch, matched again
//! against the library as it is now (what the page shows), without asking the sources and
//! without writing anything. Prints what is missing, series by series.
//!
//! cargo run --release --example missing_check -- "<data folder>" [series…]

use armarius_lib::{library, releases};
use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let data = PathBuf::from(args.first().expect("usage: missing_check <data folder> [series…]"));
    let only = &args[1..];
    let view = library::load(&data).expect("library").expect("an imported library");
    let mut store = releases::load(&data);
    let started = std::time::Instant::now();
    releases::refresh(&mut store, &view.books, releases::now());
    eprintln!("matched again in {} ms", started.elapsed().as_millis());
    let (series_units, cycles) = releases::units(&view.books);
    let owned_count: std::collections::HashMap<String, usize> = series_units.iter().chain(cycles.values().flatten()).map(|u| (u.key.clone(), u.owned.len())).collect();
    let sagas: std::collections::HashSet<&str> = store.units.values().filter(|u| u.cycle.is_none() && u.by_cycle).map(|u| u.series.as_str()).collect();
    for unit in store.units.values() {
        let shown = if unit.cycle.is_some() { sagas.contains(unit.series.as_str()) } else { !unit.by_cycle };
        if !shown || (!only.is_empty() && !only.contains(&unit.series)) {
            continue;
        }
        let missing: Vec<&releases::Volume> = unit.volumes.iter().filter(|v| v.status != releases::VolumeStatus::Owned).collect();
        if missing.is_empty() {
            continue;
        }
        let owned = unit.volumes.iter().filter(|v| v.status == releases::VolumeStatus::Owned && !v.extra).count();
        let books = owned_count.get(&unit.key).copied().unwrap_or(0);
        let poor = books >= 3 && unit.volumes.iter().filter(|v| v.status == releases::VolumeStatus::Owned).count() * 2 < books;
        println!(
            "{}{} — {} owned of {} books{} · {}",
            unit.series,
            unit.cycle.as_deref().map(|c| format!(" › {c}")).unwrap_or_default(),
            owned,
            books,
            if poor { " · RECOGNIZES TOO FEW" } else { "" },
            unit.source_name.as_deref().unwrap_or("-")
        );
        for v in missing {
            println!(
                "    {:?}{} #{} {} ({})",
                v.status,
                if v.extra { " extra" } else { "" },
                v.position,
                v.title,
                v.date.as_deref().map(str::to_string).or(v.year.map(|y| y.to_string())).unwrap_or_default()
            );
        }
    }
}
