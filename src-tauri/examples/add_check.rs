//! Adds book files to a TEST Armarius library and shows what was read from them.
//!
//!   cargo run --release --example add_check -- "<data folder>" "<library folder>" [--move] <files or folders…>
//!
//! The library folder is created when it does not exist. The files given are only read, unless
//! `--move` is given: they are then moved in as the application does it (copied, checked, and the
//! originals sent to the system's recycle bin). Only ever give `--move` copies made for the test.

use armarius_lib::folder::{self, add, card::Card};
use std::path::PathBuf;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 3 {
        eprintln!("usage: add_check <data folder> <library folder> [--move] <files or folders…>");
        std::process::exit(2);
    }
    let (data, target) = (PathBuf::from(&args[0]), PathBuf::from(&args[1]));
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    std::fs::create_dir_all(&target).expect("library folder");
    folder::open(&data, &target, now).expect("library");

    let moving = args[2..].iter().any(|a| a == "--move");
    let paths: Vec<PathBuf> = args[2..].iter().filter(|a| *a != "--move").map(PathBuf::from).collect();
    println!("before: {:?}", add::look(&target, &paths, &[]));
    let started = Instant::now();
    let report = if moving { add::add_moving(&target, &data, &paths, &[], now, |_, _| {}) } else { add::add(&target, &data, &paths, now, |_, _| {}) }.expect("add");
    println!("{} originals taken away, {} still where they were", report.moved, report.left.len());
    for l in report.left.iter().take(10) {
        println!("  LEFT {} ({}): {}", l.file, l.reason, l.detail);
    }
    println!(
        "{} added, {} already there, {} failed, {} other files ignored, in {:.1} s",
        report.added.len(),
        report.duplicates.len(),
        report.failed.len(),
        report.ignored,
        started.elapsed().as_secs_f64()
    );
    for p in report.failed.iter().take(10) {
        println!("  FAILED {}: {}", p.file, p.detail);
    }
    let view = &report;
    let (mut covers, mut series, mut authors, mut languages, mut summaries) = (0, 0, 0, 0, 0);
    for (n, book) in view.books.iter().filter(|b| report.added.contains(&b.id)).enumerate() {
        let card = Card::read(&target.join(&book.path)).expect("card");
        covers += usize::from(book.has_cover);
        series += usize::from(book.series.is_some());
        authors += usize::from(!book.authors.is_empty());
        languages += usize::from(!book.languages.is_empty());
        summaries += usize::from(book.has_comments);
        if n < 12 {
            println!(
                "  {} | {} | {} | {} | {} | {}",
                book.path,
                book.series.as_ref().map(|s| book.series_index.map_or(s.clone(), |n| format!("{s} #{n}"))).unwrap_or_else(|| "-".into()),
                book.languages.join(","),
                card.published.as_deref().unwrap_or("-"),
                book.formats.join("+"),
                if book.has_cover { "cover" } else { "no cover" }
            );
        }
    }
    let n = report.added.len();
    println!("of {n} added: {authors} with an author, {covers} with a cover, {series} with a series, {languages} with a language, {summaries} with a summary");
}
