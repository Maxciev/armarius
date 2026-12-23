//! Converts real books the way Armarius does, and says what came out.
//!
//! `cargo run --example convert_check -- <folder of book files> <scratch folder>`
//!
//! The books are copied into a new library in the scratch folder (the folder given is only
//! read). For each book, the format a Kindle and a Kobo would get is made, a PDF is made into an
//! EPUB, and a CBR into a CBZ; each result is timed, checked, and its text compared with the
//! source's (a comic has none).

use armarius_lib::bookfile;
use armarius_lib::convert::{self, plan};
use armarius_lib::folder::{self, add, card::Card, index};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

fn words(text: &Option<String>) -> usize {
    text.as_ref().map_or(0, |t| t.split_whitespace().count())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (inbox, scratch) = (PathBuf::from(&args[1]), PathBuf::from(&args[2]));
    println!("engine: {}", convert::engine_name());
    let _ = std::fs::remove_dir_all(&scratch);
    let (library, data) = (scratch.join("library"), scratch.join("data"));
    folder::open(&data, &library, 0).unwrap();
    let added = add::add(&library, &data, std::slice::from_ref(&inbox), 0, |_, _| {}).unwrap();
    let books = added.books;
    println!("{} books\n", books.len());
    let kindle = armarius_lib::device::profile("kindle").unwrap();
    let kobo = armarius_lib::device::profile("kobo").unwrap();
    for book in &books {
        let mut wanted: Vec<String> = Vec::new();
        for reader in [kindle, kobo] {
            if let plan::Plan::Convert { to, .. } = plan::plan(reader.id, reader.formats, &book.formats, None) {
                wanted.push(to);
            }
        }
        if book.formats.iter().any(|f| f == "PDF") {
            wanted.push("EPUB".into());
        }
        if book.formats.iter().any(|f| f == "CBR") {
            wanted.push("CBZ".into());
        }
        wanted.dedup();
        for to in wanted {
            let started = Instant::now();
            let done = convert::convert(&library, &data, book.id, None, &to, 1, &AtomicBool::new(false), &|_| {});
            let seconds = started.elapsed().as_secs_f32();
            let dir = library.join(index::by_id(&data, book.id).unwrap().unwrap().folder);
            match done {
                Ok(done) => {
                    let card = Card::read(&dir).unwrap();
                    let source = card.files.iter().find(|f| f.converted.is_none()).unwrap();
                    let (before, after) = (bookfile::text(&dir.join(&source.name)), bookfile::text(&dir.join(&done.file.name)));
                    println!(
                        "{:<45} {:>5} → {:<5} {:>6.1}s {:>9} B   words {:>7} → {:>7}",
                        book.title.chars().take(45).collect::<String>(),
                        source.format,
                        to,
                        seconds,
                        done.file.size,
                        words(&before),
                        words(&after)
                    );
                }
                Err(e) => println!(
                    "{:<45} {:>5} → {:<5} {:>6.1}s FAILED {}: {}",
                    book.title.chars().take(45).collect::<String>(),
                    book.formats.join("+"),
                    to,
                    seconds,
                    e.code,
                    e.detail.chars().take(160).collect::<String>()
                ),
            }
        }
    }
}
