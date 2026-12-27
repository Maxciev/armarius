//! Says what a file exported from Babelio would change in a library (folder/readings.rs), without
//! changing anything: the file is only read, and the index is a copy.
//!
//!   cargo run --example readings_check -- "<a folder with a copy of index.db>" "<Biblio_export….csv>" [--online]
//!
//! `--online` asks the BnF for the original titles of the books not found.

use armarius_lib::folder::readings;
use armarius_lib::sorting::collect::Net;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (data, file) = (PathBuf::from(&args[0]), PathBuf::from(&args[1]));
    let net = args.iter().any(|a| a == "--online").then(|| Net::new(Arc::new(AtomicBool::new(false)), None, None));
    let look = readings::look(&data, &file, net.as_ref(), &|done, total| eprintln!("{done} / {total}")).expect("the file compared");
    println!("{} in the file, {} nothing new, {} not in the library ({} to ask), unanswered: {}", look.lines, look.same, look.missing.len(), look.askable, look.unanswered);
    for f in &look.found {
        println!("  {:?} {:?} {:?} sure={} | {} <- {}", f.status, f.rating, f.by, f.sure, f.title, f.from.join(" + "));
    }
    for m in &look.missing {
        println!("  missing: {} ({})", m.title, m.author);
    }
}
