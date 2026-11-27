//! Makes AZW3s of real EPUBs with Librarian's own writer and checks them with calibre.
//!
//! `cargo run --release --example kf8_check -- <folder of EPUBs> <scratch folder>`
//!
//! calibre is only a test tool here (it must be installed): it reads each AZW3 back into an
//! EPUB, and the words and the table of contents are compared with the original's; its
//! `--inspect-mobi` is run on the file and any error it reports is shown. The folder given is
//! only read.

use librarian_lib::convert::book::{Book, Toc};
use librarian_lib::convert::{kf8, mobi};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

const CALIBRE: &str = r"C:\Program Files\Calibre2";

fn words(book: &Book) -> Vec<String> {
    book.plain_text().split_whitespace().map(|w| w.to_lowercase()).collect()
}

fn toc_count(toc: &[Toc]) -> usize {
    toc.iter().map(|t| 1 + toc_count(&t.children)).sum()
}

/// Share of the original's 5-word sequences found in the copy.
fn kept(original: &[String], copy: &[String]) -> f64 {
    use std::collections::HashSet;
    let grams = |w: &[String]| -> HashSet<String> { w.windows(5).map(|g| g.join(" ")).collect() };
    let (a, b) = (grams(original), grams(copy));
    if a.is_empty() {
        return 1.0;
    }
    a.iter().filter(|g| b.contains(*g)).count() as f64 / a.len() as f64
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (inbox, scratch) = (PathBuf::from(&args[1]), PathBuf::from(&args[2]));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).unwrap();
    println!("{:<44} {:>7} {:>9} {:>9} {:>8} {:>8} {:>7}  inspect", "book", "ours s", "calibre s", "size", "words", "5-grams", "toc");
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&inbox).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("epub"))).collect();
    paths.sort();
    for path in paths {
        let name: String = path.file_stem().unwrap().to_string_lossy().chars().take(44).collect();
        let original = match Book::read_epub(&path) {
            Ok(b) => b,
            Err(e) => {
                println!("{name:<44} cannot read: {}", e.detail);
                continue;
            }
        };
        let azw3 = scratch.join(format!("{name}.azw3"));
        let started = Instant::now();
        if let Err(e) = kf8::write(&original, &azw3) {
            println!("{name:<44} FAILED: {}", e.detail);
            continue;
        }
        let ours = started.elapsed().as_secs_f32();
        // calibre's own AZW3 of the same EPUB, for the time it takes
        let theirs_path = scratch.join(format!("{name}.calibre.azw3"));
        let started = Instant::now();
        let _ = Command::new(Path::new(CALIBRE).join("ebook-convert.exe")).arg(&path).arg(&theirs_path).output();
        let theirs = started.elapsed().as_secs_f32();
        // read back by calibre
        let back_path = scratch.join(format!("{name}.back.epub"));
        let out = Command::new(Path::new(CALIBRE).join("ebook-convert.exe")).arg(&azw3).arg(&back_path).args(["--flow-size", "0"]).output().unwrap();
        if !out.status.success() {
            let log = String::from_utf8_lossy(&out.stdout);
            println!("{name:<44} calibre cannot read it: {}", log.lines().rev().take(3).collect::<Vec<_>>().join(" | "));
            continue;
        }
        let back = Book::read_epub(&back_path).unwrap();
        let (w0, w1) = (words(&original), words(&back));
        if std::env::var("KF8_MISSING").is_ok() {
            let grams: std::collections::HashSet<String> = w1.windows(5).map(|g| g.join(" ")).collect();
            for g in w0.windows(5).map(|g| g.join(" ")).filter(|g| !grams.contains(g)).take(6) {
                println!("    missing: {g}");
            }
        }
        // read back by Librarian's own reader
        let own = mobi::read(&azw3).map(|b| kept(&w0, &words(&b)) * 100.0).unwrap_or(-1.0);
        let inspect = Command::new(Path::new(CALIBRE).join("calibre-debug.exe")).arg("--inspect-mobi").arg(&azw3).current_dir(&scratch).output().unwrap();
        let said = format!("{}{}", String::from_utf8_lossy(&inspect.stdout), String::from_utf8_lossy(&inspect.stderr));
        let problems: Vec<&str> = said.lines().filter(|l| l.contains("Traceback") || l.contains("Error") || l.contains("error") || l.contains("Warning")).take(2).collect();
        println!(
            "{name:<44} {ours:>7.2} {theirs:>9.2} {:>9} {:>4}/{:<4} {:>7.1}% {:>3}/{:<3} own {own:>5.1}%  {}",
            std::fs::metadata(&azw3).unwrap().len(),
            w1.len() * 100 / w0.len().max(1),
            100,
            kept(&w0, &w1) * 100.0,
            toc_count(&back.toc),
            toc_count(&original.toc_or_pages()),
            if inspect.status.success() && problems.is_empty() { "ok".to_string() } else { problems.join(" | ") }
        );
    }
}
