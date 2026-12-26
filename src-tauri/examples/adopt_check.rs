//! Makes a folder of books Armarius's library where it is, and checks that nothing in it was
//! moved or changed.
//!
//!   cargo run --release --example adopt_check -- "<folder>" "<data folder>"
//!
//! The folder is written to (cards are added, loose book files are moved into folders of their
//! own): give it a COPY made for the test, never a library in use. For a calibre library, what
//! Armarius then shows is compared with what calibre holds, field by field.

use armarius_lib::folder::{adopt, card::Card, index};
use armarius_lib::{calibre, library};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Every file of the folder: size and date of last change.
fn listing(root: &Path) -> BTreeMap<String, (u64, SystemTime)> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, (u64, SystemTime)>) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(root, &path, out);
            } else if let Ok(meta) = entry.metadata() {
                out.insert(path.strip_prefix(root).unwrap_or(&path).to_string_lossy().replace('\\', "/"), (meta.len(), meta.modified().unwrap_or(UNIX_EPOCH)));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!("usage: adopt_check <folder (a copy made for the test)> <data folder>");
        std::process::exit(2);
    }
    let (target, data) = (PathBuf::from(&args[0]), PathBuf::from(&args[1]));
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);

    let started = Instant::now();
    let before = listing(&target);
    let found = adopt::inspect(&target).expect("inspect");
    println!("found in {} ms: {} — {} books, {} files, {:.2} GB, {} to move", started.elapsed().as_millis(), found.kind, found.books, found.files, found.bytes as f64 / 1e9, found.to_move);
    if listing(&target) != before {
        println!("LOOKING CHANGED THE FOLDER");
        std::process::exit(1);
    }

    let last = AtomicUsize::new(0);
    let started = Instant::now();
    let report = adopt::adopt(
        &data,
        &target,
        now,
        &AtomicBool::new(false),
        |p| {
            let step = p.done * 10 / p.total.max(1);
            if p.step == "cards" && last.swap(step, Ordering::Relaxed) != step {
                println!("  {} / {} books, {:.0} s", p.done, p.total, started.elapsed().as_secs_f64());
            }
        },
        |_| {},
    )
    .expect("adopt");
    println!(
        "taken in {:.1} s: {} books ({} already had a card), {} moved, {} missing files, {} failed, {} copies left aside",
        report.seconds,
        report.books,
        report.kept,
        report.moved,
        report.missing_files.len(),
        report.failed.len(),
        report.duplicates.len()
    );
    for p in report.missing_files.iter().chain(report.failed.iter()).chain(report.duplicates.iter()).take(20) {
        println!("  [{}] {}: {}", p.book, p.title, p.detail);
    }

    // What changed in the folder.
    let after = listing(&target);
    let gone: Vec<&String> = before.keys().filter(|name| !after.contains_key(*name)).collect();
    let changed: Vec<&String> = before.iter().filter(|(name, was)| after.get(*name).is_some_and(|is| is != *was)).map(|(name, _)| name).collect();
    let added: Vec<&String> = after.keys().filter(|name| !before.contains_key(*name)).collect();
    let cards = added.iter().filter(|name| name.ends_with("/book.json")).count();
    println!("folder: {} files before, {} after; {} cards added, {} other files added, {} gone or moved, {} changed", before.len(), after.len(), cards, added.len() - cards, gone.len(), changed.len());
    for name in added.iter().filter(|name| !name.ends_with("/book.json")).take(10) {
        println!("  added: {name}");
    }
    for name in gone.iter().take(10) {
        println!("  gone or moved: {name}");
    }
    for name in changed.iter().take(10) {
        println!("  changed: {name}");
    }

    let mut differences = 0;
    if report.kind == "calibre" {
        if !gone.is_empty() || !changed.is_empty() {
            println!("A FILE OF THE CALIBRE LIBRARY MOVED OR CHANGED");
            differences += 1;
        }
        // Field by field: what Armarius now shows against what calibre holds.
        let original = calibre::read_books(&library::snapshot_path(&data)).expect("calibre");
        let details = calibre::read_details(&library::snapshot_path(&data)).expect("details");
        let started = Instant::now();
        let ours: HashMap<i64, calibre::Book> = index::load(&data).expect("index").into_iter().map(|b| (b.id, b)).collect();
        println!("index read in {} ms: {} books", started.elapsed().as_millis(), ours.len());
        for book in &original {
            let Some(mine) = ours.get(&book.id) else {
                differences += 1;
                println!("  [{}] {}: not in the library", book.id, book.title);
                continue;
            };
            let mut expected = book.clone();
            // the thumbnail's file name is Armarius's own (calibre has none)
            expected.thumb = mine.thumb.clone();
            if expected.uuid.is_none() {
                expected.uuid = mine.uuid.clone();
            }
            // calibre keeps a number even for a book without a series; it means nothing
            if expected.series.is_none() {
                expected.series_index = None;
            }
            // files calibre lists but does not have
            let listed = details.get(&book.id).cloned().unwrap_or_default();
            let lost: Vec<String> = listed.files.iter().filter(|f| !target.join(&book.path).join(f.file_name()).is_file()).map(|f| f.format.to_uppercase()).collect();
            expected.formats.retain(|f| !lost.contains(f));
            if &expected != mine {
                differences += 1;
                if differences <= 20 {
                    println!("  [{}] {}:\n    calibre   {:?}\n    armarius {:?}", book.id, book.title, expected, mine);
                }
                continue;
            }
            let card = Card::read(&target.join(&mine.path)).expect("card");
            let mut parts = Vec::new();
            if card.description != listed.comments {
                parts.push("summary");
            }
            if card.publisher != listed.publisher {
                parts.push("publisher");
            }
            if card.identifiers != listed.identifiers {
                parts.push("identifiers");
            }
            if card.files.len() + lost.len() != listed.files.len() || !card.files.iter().all(|f| std::fs::metadata(target.join(&mine.path).join(&f.name)).is_ok_and(|m| m.len() == f.size)) {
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
    } else if let Some(view) = &report.view {
        println!("the library now shows {} books", view.books);
    }
    std::process::exit(if differences == 0 && report.failed.is_empty() { 0 } else { 1 });
}
