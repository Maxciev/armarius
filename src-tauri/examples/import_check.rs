//! Check tool: imports a calibre library into a data folder and writes the list
//! of books read as JSON, to compare it with calibre.
//!
//! cargo run --release --example import_check -- "<calibre library>" "<data folder>" [books.json]

use librarian_lib::library;
use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!("usage: import_check <calibre library> <data folder> [books.json]");
        std::process::exit(2);
    }
    let library = PathBuf::from(&args[0]);
    let data = PathBuf::from(&args[1]);
    let report = library::import(&library, &data, |p| {
        if p.done == p.total {
            eprintln!("{}: {}/{}", p.step, p.done, p.total);
        }
    })
    .unwrap_or_else(|e| {
        eprintln!("failed: {e}");
        std::process::exit(1);
    });
    println!(
        "{} books · thumbnails made {} · reused {} · unreadable covers {:?} · import {:.1} s · database read {} ms",
        report.view.books.len(),
        report.thumbs_made,
        report.thumbs_reused,
        report.covers_failed,
        report.seconds,
        report.view.load_ms
    );
    let reload = library::load(&data).expect("reload").expect("imported library");
    println!("reopened: {} books in {} ms", reload.books.len(), reload.load_ms);
    if let Some(out) = args.get(2) {
        std::fs::write(out, serde_json::to_string(&reload.books).unwrap()).unwrap();
        println!("list written to {out}");
    }
}
