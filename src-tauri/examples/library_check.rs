//! Creates an Armarius library from a calibre library and checks the result against calibre.
//!
//!   cargo run --release --example library_check -- "<calibre library>" "<data folder>" "<target folder>"
//!
//! The calibre library is only read. The data folder and the target folder are written: use
//! folders made for the test.

use armarius_lib::folder::{card::Card, create, index};
use armarius_lib::{calibre, library};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 3 {
        eprintln!("usage: library_check <calibre library> <data folder> <target folder>");
        std::process::exit(2);
    }
    let (source, data, target) = (PathBuf::from(&args[0]), PathBuf::from(&args[1]), PathBuf::from(&args[2]));
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);

    if library::read_config(&data).is_none() {
        let report = library::import(&source, &data, |_| {}).expect("import");
        println!("imported {} books in {:.1} s", report.view.books.len(), report.seconds);
    }
    let plan = create::plan(&source, &data, &target).expect("plan");
    println!(
        "plan: {} — {} books, {} files, {:.2} GB to copy, {} free",
        plan.state,
        plan.books,
        plan.files,
        plan.bytes as f64 / 1e9,
        plan.free_bytes.map(|b| format!("{:.1} GB", b as f64 / 1e9)).unwrap_or_else(|| "?".into())
    );

    let cancel = AtomicBool::new(false);
    let last = AtomicUsize::new(0);
    let started = Instant::now();
    let report = create::create(&source, &data, &target, now, &cancel, |p| {
        let step = p.done * 10 / p.total.max(1);
        if p.step == "copy" && last.swap(step, Ordering::Relaxed) != step {
            println!("  {} / {} books, {:.2} GB, {:.0} s", p.done, p.total, p.bytes_done as f64 / 1e9, started.elapsed().as_secs_f64());
        }
    })
    .expect("create");
    println!(
        "created in {:.1} s: {} books ({} already there), {} files copied ({:.2} GB), {} verified, {} missing files, {} failed",
        report.seconds,
        report.books,
        report.books_kept,
        report.files_copied,
        report.bytes_copied as f64 / 1e9,
        report.verified,
        report.missing_files.len(),
        report.failed.len()
    );
    for p in report.missing_files.iter().chain(report.failed.iter()).take(20) {
        println!("  [{}] {}: {}", p.book, p.title, p.detail);
    }

    // Field by field: what Armarius now shows against what calibre holds.
    let original = calibre::read_books(&library::snapshot_path(&data)).expect("calibre");
    let details = calibre::read_details(&library::snapshot_path(&data)).expect("details");
    let started = Instant::now();
    let ours: HashMap<i64, calibre::Book> = index::load(&data).expect("index").into_iter().map(|b| (b.id, b)).collect();
    println!("index read in {} ms: {} books", started.elapsed().as_millis(), ours.len());
    let mut differences = 0;
    for book in &original {
        let Some(mine) = ours.get(&book.id) else {
            differences += 1;
            println!("  [{}] {}: not in the library", book.id, book.title);
            continue;
        };
        let mut expected = book.clone();
        // the thumbnail's file name is Armarius's own (calibre has none)
        expected.thumb = mine.thumb.clone();
        expected.path = mine.path.clone();
        if expected.uuid.is_none() {
            expected.uuid = mine.uuid.clone();
        }
        // calibre keeps a number even for a book without a series; it means nothing
        if expected.series.is_none() {
            expected.series_index = 1.0;
        }
        // files calibre lists but does not have
        let listed = details.get(&book.id).cloned().unwrap_or_default();
        let lost: Vec<String> = listed.files.iter().filter(|f| !source.join(&book.path).join(f.file_name()).is_file()).map(|f| f.format.to_uppercase()).collect();
        expected.formats.retain(|f| !lost.contains(f));
        if &expected != mine {
            differences += 1;
            if differences <= 20 {
                println!("  [{}] {}:\n    calibre   {:?}\n    armarius {:?}", book.id, book.title, expected, mine);
            }
            continue;
        }
        // the card holds what the wall does not show
        let card = Card::read(&target.join(&mine.path)).expect("card");
        let d = details.get(&book.id).cloned().unwrap_or_default();
        // each file is the size of calibre's own file (the size calibre has on record can be stale)
        let sizes_ok = card.files.len() + lost.len() == d.files.len()
            && card.files.iter().all(|f| {
                d.files.iter().any(|o| o.format == f.format && std::fs::metadata(source.join(&book.path).join(o.file_name())).is_ok_and(|m| m.len() == f.size))
                    && std::fs::metadata(target.join(&mine.path).join(&f.name)).is_ok_and(|m| m.len() == f.size)
            });
        let mut parts = Vec::new();
        if card.description != d.comments {
            parts.push("summary");
        }
        if card.publisher != d.publisher {
            parts.push("publisher");
        }
        if card.identifiers != d.identifiers {
            parts.push("identifiers");
        }
        if !sizes_ok {
            parts.push("files");
        }
        if !parts.is_empty() {
            differences += 1;
            if differences <= 20 {
                println!("  [{}] {}: card differs ({})", book.id, book.title, parts.join(", "));
            }
        }
    }
    let thumbs = ours.values().filter(|b| b.thumb.as_ref().is_some_and(|name| library::thumbs_dir(&data).join(name).is_file())).count();
    println!("{} books compared, {} differences, {} thumbnails", original.len(), differences, thumbs);
    std::process::exit(if differences == 0 && report.failed.is_empty() { 0 } else { 1 });
}
