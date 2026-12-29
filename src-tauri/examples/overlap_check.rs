//! Says which books of a library are found in others, without changing anything.
//!
//!   cargo run --release --example overlap_check -- "<copy of the data folder>"
//!
//! The data folder is a COPY (its `index.db` is opened, its `config.json` names the library, and
//! `texts.db` is written into it); the library itself is only read: cards and EPUB files.

use armarius_lib::folder::overlap;
use armarius_lib::library;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;

fn main() {
    let data = PathBuf::from(std::env::args().nth(1).expect("the copy of the data folder"));
    let folder = library::read_config(&data).and_then(|c| c.library_folder).expect("a library folder in config.json");
    let started = Instant::now();
    let said = AtomicUsize::new(0);
    let found = overlap::find(&PathBuf::from(folder), &data, &AtomicBool::new(false), &|done, total| {
        if done >= said.load(Ordering::Relaxed) + 100 || done == total {
            said.store(done, Ordering::Relaxed);
            eprintln!("  read {done} of {total} ({:.0} s)", started.elapsed().as_secs_f64());
        }
    })
    .expect("find");
    println!("{} book(s) hold others; {} compared, {} skipped; {:.1} s", found.wholes.len(), found.compared, found.skipped, started.elapsed().as_secs_f64());
    for whole in &found.wholes {
        println!("\n#{} {} | {}", whole.book.id, whole.book.title, whole.book.authors.join(" & "));
        for part in &whole.parts {
            println!(
                "    {:>3.0} % of #{} {} | {}{} (it is {:.0} % of the whole)",
                part.share * 100.0,
                part.book.id,
                part.book.title,
                part.book.authors.join(" & "),
                if part.same_text { " [same text]" } else { "" },
                part.of_whole * 100.0
            );
            if !part.names.is_empty() {
                println!("          named: {}", part.names.join(" | "));
            }
        }
    }
}
