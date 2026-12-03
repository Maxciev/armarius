//! Every book file in a folder through the whole converter: read, written as AZW3 and KEPUB,
//! the AZW3 read back by Armarius's own reader, and its words compared with the book's.
//!
//! `cargo run --release --example chain_check -- <folder of book files> <scratch folder>`
//!
//! The folder given is only read.

use armarius_lib::bookfile;
use armarius_lib::convert::{self, kepub, kf8, mobi};
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Instant;

fn words(book: &convert::book::Book) -> Vec<String> {
    book.plain_text().split_whitespace().map(|w| w.to_lowercase()).collect()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (inbox, scratch) = (PathBuf::from(&args[1]), PathBuf::from(&args[2]));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).unwrap();
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&inbox).unwrap().flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
    paths.sort();
    let (mut ok, mut bad) = (0, 0);
    for path in paths {
        let Some((format, _)) = bookfile::format_of(&path) else { continue };
        let name: String = path.file_stem().unwrap().to_string_lossy().chars().take(40).collect();
        let started = Instant::now();
        let book = match convert::read(&path, &format) {
            Ok(b) => b,
            Err(e) => {
                println!("{name:<40} {format:<6} cannot read: {} {}", e.code, e.detail.chars().take(80).collect::<String>());
                bad += 1;
                continue;
            }
        };
        let read = started.elapsed().as_secs_f32();
        let azw3 = scratch.join(format!("{name}.{format}.azw3"));
        let epub = scratch.join(format!("{name}.{format}.epub"));
        let kepub_path = scratch.join(format!("{name}.{format}.kepub.epub"));
        let started = Instant::now();
        let written = kf8::write(&book, &azw3).and_then(|_| book.write_epub(&epub)).and_then(|_| kepub::convert(&epub, &kepub_path, kepub::Way::ToKepub));
        let write = started.elapsed().as_secs_f32();
        if let Err(e) = written {
            println!("{name:<40} {format:<6} cannot write: {} {}", e.code, e.detail.chars().take(80).collect::<String>());
            bad += 1;
            continue;
        }
        let back = mobi::read(&azw3).map(|b| words(&b));
        let w0 = words(&book);
        let grams = |w: &[String]| -> HashSet<String> { w.windows(5).map(|g| g.join(" ")).collect() };
        let kept = match &back {
            Ok(w1) => {
                let (a, b) = (grams(&w0), grams(w1));
                if a.is_empty() { 100.0 } else { a.iter().filter(|g| b.contains(*g)).count() as f64 * 100.0 / a.len() as f64 }
            }
            Err(_) => -1.0,
        };
        if kept >= 99.5 {
            ok += 1
        } else {
            bad += 1
        }
        println!("{name:<40} {format:<6} read {read:>5.2}s write {write:>5.2}s  words {:>7}  AZW3 back {kept:>5.1}%", w0.len());
    }
    println!("\n{ok} whole, {bad} not");
}
