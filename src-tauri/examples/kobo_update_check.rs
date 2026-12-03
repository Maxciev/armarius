//! Tries "Update" on a COPY of a Kobo, and says what it wrote into the copy of its database.
//!
//!   ARMARIUS_DEVICE_DIR="<folder standing for the reader>" \
//!   cargo run --example kobo_update_check -- "<copy of the data folder>"
//!
//! The folder standing for the reader holds copies of the reader's lists (`.kobo/KoboReader.sqlite`,
//! `.kobo/version`, `metadata.calibre`, `Armarius/armarius.json`) and a file, even an empty one,
//! at the place of each book. NEVER the reader itself: this example writes into that folder. The
//! data folder is a copy too (its `config.json` names the library, which is only read).

use armarius_lib::device::{self, kobo, shelf};
use armarius_lib::library;
use rusqlite::Connection;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

fn counts(root: &Path) -> (i64, i64, i64, i64, String) {
    let conn = Connection::open(kobo::database(root)).expect("database");
    let one = |sql: &str| conn.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap_or(-1);
    let files = "ContentType = 6 AND ContentID LIKE 'file:///mnt/onboard/%'";
    (
        one(&format!("SELECT COUNT(*) FROM content WHERE {files}")),
        one(&format!("SELECT COUNT(*) FROM content WHERE {files} AND ReadStatus = 2")),
        one(&format!("SELECT COUNT(*) FROM content WHERE {files} AND Series IS NOT NULL AND Series <> ''")),
        one(&format!("SELECT COUNT(*) FROM content WHERE {files} AND Description IS NOT NULL AND Description <> ''")),
        conn.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0)).unwrap_or_else(|e| e.to_string()),
    )
}

fn reasons(books: &[shelf::ReaderBook]) -> BTreeMap<&'static str, usize> {
    let mut out = BTreeMap::new();
    for book in books {
        for reason in &book.outdated {
            *out.entry(*reason).or_default() += 1;
        }
    }
    out
}

fn main() {
    let data = PathBuf::from(std::env::args().nth(1).expect("usage: kobo_update_check <copy of the data folder>"));
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let library = PathBuf::from(library::read_config(&data).and_then(|c| c.library_folder).expect("a library folder in the data folder's configuration"));
    let pretend = std::env::var_os("ARMARIUS_DEVICE_DIR").map(PathBuf::from).expect("ARMARIUS_DEVICE_DIR");
    let reader = device::detect(&data).into_iter().find(|d| Path::new(&d.root) == pretend).expect("the folder standing for the reader is not seen as one");
    println!("reader: {} ({})", reader.name, reader.profile);

    let before = shelf::shelf(&library, &data, &reader).expect("shelf");
    println!(
        "before: {} books, {} of the library, to update {} {:?}",
        before.len(),
        before.iter().filter(|b| b.book.is_some()).count(),
        before.iter().filter(|b| b.book.is_some() && !b.outdated.is_empty()).count(),
        reasons(&before)
    );
    println!("  database (files, read, with a series, with a summary, check): {:?}", counts(&pretend));

    let started = Instant::now();
    let report = device::refresh(&library, &data, &reader, now, &AtomicBool::new(false), |_, _, _| {}).expect("refresh");
    println!(
        "update: {} books in {:.1} s, {} bytes of files copied, {} failed, {} without a format",
        report.sent.len(),
        started.elapsed().as_secs_f64(),
        report.bytes,
        report.failed.len(),
        report.no_format.len()
    );
    for problem in report.failed.iter().take(10) {
        println!("  FAILED {}: {} {}", problem.title, problem.code, problem.detail);
    }

    let after = shelf::shelf(&library, &data, &reader).expect("shelf");
    println!("after: to update {} {:?}", after.iter().filter(|b| b.book.is_some() && !b.outdated.is_empty()).count(), reasons(&after));
    for book in after.iter().filter(|b| b.book.is_some() && !b.outdated.is_empty()).take(10) {
        println!("  still {:?}: {} / {}", book.outdated, book.title, book.authors.join(", "));
    }
    println!("  database (files, read, with a series, with a summary, check): {:?}", counts(&pretend));
}
