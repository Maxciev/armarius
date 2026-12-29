//! Says what a file exported from Babelio, Goodreads or The StoryGraph would change in a library
//! (folder/readings/), without changing anything: the file is only read, and the index is a copy.
//!
//!   cargo run --example readings_check -- "<the library>" "<a folder with a copy of index.db>" "<the file>" [--online]
//!
//! `--online` asks the BnF for the original titles of the books not found.

use armarius_lib::folder::readings;
use armarius_lib::sorting::collect::Net;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{SystemTime, UNIX_EPOCH};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (library, data, file) = (PathBuf::from(&args[0]), PathBuf::from(&args[1]), PathBuf::from(&args[2]));
    let net = args.iter().any(|a| a == "--online").then(|| Net::new(Arc::new(AtomicBool::new(false)), None, None));
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs().cast_signed());
    let look = readings::look(&library, &data, &file, net.as_ref(), now, &|done, total| eprintln!("{done} / {total}")).expect("the file compared");
    println!("{:?}: {} in the file, {} nothing new, {} not in the library ({} to ask), unanswered: {}", look.kind, look.lines, look.same, look.missing.len(), look.askable, look.unanswered);
    for f in &look.found {
        println!("  {:?} aside={} to read={} {:?} {:?} {:?} sure={} | {} <- {}", f.status, f.aside, f.to_read, f.finished, f.rating, f.by, f.sure, f.title, f.from.join(" + "));
    }
    for m in &look.missing {
        println!("  missing: {} ({})", m.title, m.author);
    }
}
