//! Says how many covers of a library would gain from being enlarged, without changing anything.
//!
//!   cargo run --release --example covers_check -- "<copy of the data folder>"
//!
//! The data folder is a COPY (its `index.db` is opened, its `config.json` names the library); of
//! the library itself only the first bytes of each cover are read.

use librarian_lib::folder::enhance;
use librarian_lib::library;
use std::path::PathBuf;
use std::time::Instant;

fn main() {
    let data = PathBuf::from(std::env::args().nth(1).expect("the copy of the data folder"));
    let folder = library::read_config(&data).and_then(|c| c.library_folder).expect("a library folder in config.json");
    let started = Instant::now();
    let small = enhance::small_covers(&PathBuf::from(folder), &data, None).expect("covers");
    println!("{} small cover(s), found in {:.1} s", small.len(), started.elapsed().as_secs_f64());
}
