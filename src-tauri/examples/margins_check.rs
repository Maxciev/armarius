//! Says which covers of a library "Sharper cover" would take out of a white page, or from between
//! two bands (folder/margins.rs), and where the cover is in each, without changing anything: each
//! `cover.jpg` is only read.
//!
//!   cargo run --release --example margins_check -- "<library>"
//!
//! To look at before the rules of `margins.rs` are changed: a cover drawn on white or on black by
//! its publisher must not be in the list.

use armarius_lib::convert::bounds;
use armarius_lib::folder::margins;
use rayon::prelude::*;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// The covers under a folder: `Author/Title/cover.jpg`, wherever the books are.
fn covers(dir: &Path, depth: u32, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if depth < 4 {
                covers(&path, depth + 1, found);
            }
        } else if path.file_name().is_some_and(|name| name == "cover.jpg") {
            found.push(path);
        }
    }
}

fn main() {
    let library = PathBuf::from(std::env::args().nth(1).expect("the library"));
    let started = Instant::now();
    let mut all = Vec::new();
    covers(&library, 0, &mut all);
    all.sort();
    let on_a_page: Vec<String> = all
        .par_iter()
        .filter_map(|path| {
            let picture = bounds::cover_file(path).ok()?.to_rgb8();
            let kept = margins::found(&picture)?;
            let shown = path.strip_prefix(&library).unwrap_or(path).display();
            Some(format!("{shown}\t{} × {}\tthe cover is {} × {} at {}, {}", picture.width(), picture.height(), kept.w, kept.h, kept.x, kept.y))
        })
        .collect();
    for line in &on_a_page {
        println!("{line}");
    }
    println!("{} cover(s) on a page or between two bands, of {} read in {:.0} s", on_a_page.len(), all.len(), started.elapsed().as_secs_f64());
}
