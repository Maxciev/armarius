//! Makes KEPUBs of real EPUBs the way Librarian does, without calibre, and checks them.
//!
//! `cargo run --example kepub_check -- <folder of EPUBs> <scratch folder>`
//!
//! For each EPUB: the KEPUB is made and timed, its sentences counted, and it is made back into an
//! EPUB whose pages must be the original's, byte for byte. The folder given is only read.

use librarian_lib::convert::kepub::{self, Way};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Instant;

fn pages(path: &Path) -> Vec<(String, Vec<u8>)> {
    let mut zip = zip::ZipArchive::new(File::open(path).unwrap()).unwrap();
    (0..zip.len())
        .filter_map(|i| {
            let mut entry = zip.by_index(i).unwrap();
            let name = entry.name().unwrap().to_string();
            let lower = name.to_lowercase();
            if !(lower.ends_with(".xhtml") || lower.ends_with(".html") || lower.ends_with(".htm")) {
                return None;
            }
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).unwrap();
            Some((name, bytes))
        })
        .collect()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (inbox, scratch) = (PathBuf::from(&args[1]), PathBuf::from(&args[2]));
    let _ = fs::remove_dir_all(&scratch);
    fs::create_dir_all(&scratch).unwrap();
    for entry in fs::read_dir(&inbox).unwrap().flatten() {
        let path = entry.path();
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        if !name.to_lowercase().ends_with(".epub") || name.to_lowercase().ends_with(".kepub.epub") {
            continue;
        }
        let kepub = scratch.join(name.replace(".epub", ".kepub.epub"));
        let started = Instant::now();
        if let Err(e) = kepub::convert(&path, &kepub, Way::ToKepub) {
            println!("{name}: FAILED {} {}", e.code, e.detail);
            continue;
        }
        let seconds = started.elapsed().as_secs_f32();
        let spans: usize = pages(&kepub).iter().map(|(_, b)| String::from_utf8_lossy(b).matches("class=\"koboSpan\"").count()).sum();
        let back = scratch.join(name.replace(".epub", ".back.epub"));
        kepub::convert(&kepub, &back, Way::ToEpub).unwrap();
        let (before, after) = (pages(&path), pages(&back));
        let same = before.len() == after.len() && before.iter().zip(&after).all(|(a, b)| a == b);
        println!(
            "{:<50} {:>5.2}s  {:>9} → {:>9} B  {:>6} sentences  back to EPUB identical: {}",
            name.chars().take(50).collect::<String>(),
            seconds,
            fs::metadata(&path).unwrap().len(),
            fs::metadata(&kepub).unwrap().len(),
            spans,
            same
        );
    }
}
