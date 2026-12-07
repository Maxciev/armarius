//! Times the first opening of a library made of book folders: the books read into an index of
//! its own, then the thumbnails made afterwards, as the window gets them.
//!
//!   cargo run --release --example opening_steps -- "<library>" "<empty work folder>"
//!
//! The library is only read (nothing in it is written: a real library in use can be measured,
//! one in a synced folder too). The work folder takes the index and the thumbnails: give an
//! empty one made for it, never Armarius's own data folder. Run it twice: the second run says
//! what a disk that has its files in memory, or a synced folder that keeps them on this
//! computer, takes; the first, what one that does not takes.

use armarius_lib::folder::index;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!("usage: opening_steps <library> <empty work folder>");
        std::process::exit(2);
    }
    let (target, data) = (std::path::PathBuf::from(&args[0]), std::path::PathBuf::from(&args[1]));
    std::fs::create_dir_all(&data).expect("work folder");
    let started = Instant::now();
    let report = index::scan_leaving_thumbs(&target, &data, |_, _| {}).expect("reading");
    println!("{:7.2} s  library open: {} books, {} thumbnails left", started.elapsed().as_secs_f64(), report.books, report.thumbs_left);
    index::resume_thumbs(&target, &data);
    index::wait_for_thumbs(&data);
    let made = std::fs::read_dir(data.join("thumbs")).map(|d| d.count()).unwrap_or(0);
    println!("{:7.2} s  thumbnails made: {made}", started.elapsed().as_secs_f64());
    index::close(&data);
}
