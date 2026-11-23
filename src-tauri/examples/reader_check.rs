//! Reads what an e-reader holds and ties it to a library, then says what Librarian would do.
//!
//!   LIBRARIAN_DEVICE_DIR="<folder standing for the reader>" \
//!   cargo run --release --example reader_check -- "<data folder>" [--write]
//!
//! The folder standing for the reader is a COPY of a reader's lists (`metadata.calibre`,
//! `.kobo/KoboReader.sqlite`, `.kobo/version`…), never the reader itself. The data folder names
//! the library (its `config.json`). Without `--write`, nothing is written anywhere; with it, what
//! was read is written into the library's cards and the library notes what the reader holds.

use librarian_lib::device::{self, shelf};
use librarian_lib::library;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("usage: reader_check <data folder> [--write]");
        std::process::exit(2);
    }
    let data = PathBuf::from(&args[0]);
    let write = args.iter().any(|a| a == "--write");
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let library = PathBuf::from(library::read_config(&data).and_then(|c| c.library_folder).expect("a library folder in the data folder's configuration"));
    let pretend = std::env::var_os("LIBRARIAN_DEVICE_DIR").map(PathBuf::from).expect("LIBRARIAN_DEVICE_DIR");
    let reader = device::detect(&data).into_iter().find(|d| Path::new(&d.root) == pretend).expect("the folder standing for the reader is not seen as one");
    println!("reader: {} ({}), software {:?}, books go to {:?}", reader.name, reader.profile, reader.firmware, reader.books_folder);

    let started = Instant::now();
    let books = shelf::shelf(&library, &data, &reader).expect("shelf");
    println!("read in {:.1} s: {} books on the reader", started.elapsed().as_secs_f64(), books.len());
    let mut by_source: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for b in &books {
        let entry = by_source.entry(b.source).or_default();
        entry.0 += 1;
        entry.1 += usize::from(b.book.is_some());
    }
    for (source, (all, tied)) in &by_source {
        println!("  put there by {source}: {all}, of which {tied} are books of the library");
    }
    let read = books.iter().filter(|b| b.read.as_ref().is_some_and(|r| r.status == "read")).count();
    let reading = books.iter().filter(|b| b.read.as_ref().is_some_and(|r| r.status == "reading")).count();
    println!("  read: {read} (of the library: {}), being read: {reading}", books.iter().filter(|b| b.book.is_some() && b.read.as_ref().is_some_and(|r| r.status == "read")).count());
    let outdated: Vec<&shelf::ReaderBook> = books.iter().filter(|b| !b.outdated.is_empty()).collect();
    let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
    for b in &outdated {
        for kind in &b.outdated {
            *kinds.entry(kind).or_default() += 1;
        }
    }
    println!("  changed in the library since: {} books {kinds:?}", outdated.len());
    for b in outdated.iter().take(12) {
        println!("    {:?} — on the reader: {} / {}", b.outdated, b.title, b.authors.join(", "));
    }
    for b in books.iter().filter(|b| b.book.is_none()).take(8) {
        println!("    not in the library: {} / {} ({})", b.title, b.authors.join(", "), b.source);
    }
    println!("  latest software published: {:?}", if reader.profile == "kobo" { shelf::latest_kobo_firmware(&pretend) } else { None });

    if write {
        let marked = shelf::sync_reading(&library, &data, &reader, &books, now).expect("reading");
        shelf::remember(&library, &data, &reader, &books, now).expect("remember");
        println!("written: {} books marked read; the library remembers {:?}", marked.len(), shelf::known(&library, &data).iter().map(|r| (r.name.clone(), r.books.len())).collect::<Vec<_>>());
        let again = shelf::sync_reading(&library, &data, &reader, &books, now).expect("reading");
        println!("a second time: {} more marked (0 expected)", again.len());
    }
}
