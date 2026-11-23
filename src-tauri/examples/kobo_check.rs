//! E-readers: lists the readers found, or sends the books of a TEST library to a reader folder
//! and reads every sent file back.
//!
//!   cargo run --release --example kobo_check -- "<data folder>"
//!   cargo run --release --example kobo_check -- "<data folder>" "<reader folder>" [number of books]
//!
//! The reader folder is a real reader or a folder made for the test (with ".kobo" inside for a
//! Kobo, "documents" and "system" for a Kindle…); it is passed to Librarian as LIBRARIAN_DEVICE_DIR.
//! The first five books get a changed title and series in their card first, so that the copies
//! sent must be rewritten: use a test library.

use librarian_lib::bookfile;
use librarian_lib::device;
use librarian_lib::folder::{card::Card, index};
use librarian_lib::library;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Instant;

/// Reads every part of an EPUB: a damaged archive fails here.
fn whole(path: &Path) -> bool {
    let Ok(file) = std::fs::File::open(path) else { return false };
    let Ok(mut archive) = zip::ZipArchive::new(file) else { return false };
    (0..archive.len()).all(|i| archive.by_index(i).is_ok_and(|mut entry| std::io::copy(&mut entry.by_ref(), &mut std::io::sink()).is_ok()))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        let data = PathBuf::from(args.first().map(String::as_str).unwrap_or("."));
        let found = device::detect(&data);
        println!("{} reader(s) or removable disk(s) found", found.len());
        for d in found {
            println!(
                "  {} at {} — family {} ({}), books in \"{}\", {:?} bytes free, {} book(s) sent by Librarian",
                d.name,
                d.root,
                d.profile,
                d.recognised,
                d.books_folder,
                d.free_bytes,
                device::on_device(&d).books.len()
            );
        }
        return;
    }
    let (data, reader) = (PathBuf::from(&args[0]), PathBuf::from(&args[1]));
    // SAFETY: set before any other thread exists.
    unsafe { std::env::set_var("LIBRARIAN_DEVICE_DIR", &reader) };
    let library = PathBuf::from(library::read_config(&data).and_then(|c| c.library_folder).expect("a data folder with a Librarian library"));
    let device = device::at(&data, &reader).expect("a reader folder");
    let mut books = index::load(&data).expect("index");
    if let Some(n) = args.get(2).and_then(|n| n.parse::<usize>().ok()) {
        books.truncate(n);
    }
    // change a few cards, so that their copies must be rewritten
    for book in books.iter().filter(|b| b.formats.iter().any(|f| f == "EPUB")).take(5) {
        let dir = library.join(&book.path);
        let mut card = Card::read(&dir).expect("card");
        card.title = format!("{} (test)", card.title.split(" [").next().unwrap_or(&card.title));
        card.series = Some(librarian_lib::folder::card::SeriesRef { name: "Test series".into(), index: Some(2.5) });
        card.write(&dir).expect("write card");
    }
    let ids: Vec<i64> = books.iter().map(|b| b.id).collect();
    let started = Instant::now();
    let report = device::send(&library, &data, &device, &ids, 0, &AtomicBool::new(false), |_, _, _| {}).expect("send");
    println!(
        "{}: {} sent ({:.1} MB) in {:.1} s, {} without a readable format, {} failed",
        device.name,
        report.sent.len(),
        report.bytes as f64 / 1e6,
        started.elapsed().as_secs_f64(),
        report.no_format.len(),
        report.failed.len()
    );
    for p in report.failed.iter().chain(report.no_format.iter()).take(10) {
        println!("  [{}] {}: {} {}", p.book, p.title, p.code, p.detail);
    }
    // every file on the reader must be a whole book that says what its card says
    let manifest = device::on_device(&device);
    let (mut same, mut rewritten, mut wrong) = (0, 0, 0);
    for book in books.iter().filter(|b| report.sent.contains(&b.id)) {
        let card = Card::read(&library.join(&book.path)).expect("card");
        let sent = reader.join(&manifest.books[&card.id].path);
        if !sent.to_string_lossy().to_lowercase().ends_with(".epub") {
            same += 1;
            continue;
        }
        let said = bookfile::read(&sent);
        let series = card.series.as_ref().map(|s| s.name.clone());
        let Some(original) = card.files.iter().find(|f| f.format == "EPUB" || f.format == "KEPUB") else { continue };
        let source = library.join(&book.path).join(&original.name);
        let identical = std::fs::read(&sent).ok() == std::fs::read(&source).ok();
        if !whole(&sent) || (!identical && (said.title != card.title || said.authors != card.authors || said.series != series)) {
            wrong += 1;
            println!("  WRONG {}: says {:?} / {:?} / {:?}", sent.display(), said.title, said.authors, said.series);
        } else if identical {
            same += 1;
        } else {
            rewritten += 1;
        }
    }
    println!("{same} copied as they are, {rewritten} rewritten to say what the card says, {wrong} wrong");
}
