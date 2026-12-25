//! Says which books a library holds twice, without changing anything.
//!
//!   cargo run --example duplicates_check -- "<copy of the data folder>"
//!
//! The data folder is a COPY (its `index.db` is opened, its `config.json` names the library); the
//! library itself is only read: cards and cover sizes of the books found.

use armarius_lib::folder::duplicates;
use armarius_lib::library;
use std::path::PathBuf;
use std::time::Instant;

fn main() {
    let data = PathBuf::from(std::env::args().nth(1).expect("the copy of the data folder"));
    let folder = library::read_config(&data).and_then(|c| c.library_folder).expect("a library folder in config.json");
    let started = Instant::now();
    let groups = duplicates::find(&PathBuf::from(folder), &data).expect("find");
    println!("{} group(s) in {:.1} s", groups.len(), started.elapsed().as_secs_f64());
    for group in &groups {
        println!("\n{} {}  keep: {} ({})", group.reasons.join("+"), group.cautions.join("+"), group.keep, group.keep_why.join(", "));
        for twin in &group.books {
            let b = &twin.book;
            let files: Vec<String> = twin.files.iter().map(|f| format!("{} {} kB", f.format, f.size / 1000)).collect();
            println!(
                "  #{} {} | {} | {} {} | {} | cover {} | {}{}{}",
                b.id,
                b.title,
                b.authors.join(" & "),
                b.series.as_deref().unwrap_or("-"),
                b.series_index.map(|n| n.to_string()).unwrap_or_default(),
                files.join(", "),
                twin.cover.as_ref().map_or("none".to_string(), |c| format!("{}x{}", c.w, c.h)),
                twin.isbn.as_deref().unwrap_or("no isbn"),
                if b.organized { " | organized" } else { "" },
                if b.read.is_some() { " | read" } else { "" },
            );
        }
    }
}
