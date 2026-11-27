//! Checks the reading of text in the formats other than EPUB against a real library, without
//! changing anything: for every book that has an EPUB file and a file in another format whose
//! text is read, the two texts are compared. They should be almost the same.
//!
//!   cargo run --release --example text_check -- "<copy of the data folder>"
//!
//! The data folder is a COPY (its `index.db` is opened, its `config.json` names the library); the
//! library itself is only read.

use librarian_lib::bookfile;
use librarian_lib::folder::card::Card;
use librarian_lib::folder::{index, overlap};
use librarian_lib::library;
use std::collections::HashSet;
use std::path::PathBuf;

fn main() {
    let data = PathBuf::from(std::env::args().nth(1).expect("the copy of the data folder"));
    let library = PathBuf::from(library::read_config(&data).and_then(|c| c.library_folder).expect("a library folder in config.json"));
    let (mut pairs, mut low, mut silent) = (0, 0, 0);
    for book in index::load(&data).expect("index") {
        let dir = library.join(&book.path);
        let Ok(card) = Card::read(&dir) else { continue };
        let Some(epub) = card.files.iter().find(|f| f.format == "EPUB") else {
            // no EPUB to compare with: say whether its text is read at all
            for file in card.files.iter().filter(|f| bookfile::TEXT_FORMATS.contains(&f.format.as_str())) {
                let read = bookfile::text(&dir.join(&file.name)).map(|text| overlap::print(&text).len()).unwrap_or(0);
                if read == 0 {
                    silent += 1;
                    println!("NOTHING READ  #{} {} [{}]", book.id, book.title, file.format);
                }
            }
            continue;
        };
        let reference: HashSet<u64> = bookfile::text(&dir.join(&epub.name)).map(|text| overlap::print(&text)).unwrap_or_default().into_iter().collect();
        for file in card.files.iter().filter(|f| f.format != "EPUB" && bookfile::TEXT_FORMATS.contains(&f.format.as_str())) {
            let other: HashSet<u64> = bookfile::text(&dir.join(&file.name)).map(|text| overlap::print(&text)).unwrap_or_default().into_iter().collect();
            let shared = reference.intersection(&other).count();
            let (of_other, of_epub) = (shared as f64 / other.len().max(1) as f64, shared as f64 / reference.len().max(1) as f64);
            pairs += 1;
            if of_other < 0.85 || of_epub < 0.85 {
                low += 1;
                println!("{:>3.0} % / {:>3.0} %  #{} {} [{} {} sentences, EPUB {}]", of_other * 100.0, of_epub * 100.0, book.id, book.title, file.format, other.len(), reference.len());
            }
        }
    }
    println!("{pairs} book(s) compared with their EPUB, {low} under 85 %; {silent} file(s) without EPUB gave no text");
}
