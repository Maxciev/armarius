//! Reads real FB2, TXT, HTML, HTMLZ, DOCX, ODT and RTF files with Armarius's own readers, writes
//! each as an EPUB, and compares it with calibre's conversion of the same file (calibre is only
//! the yardstick here; Armarius never runs it for these formats).
//!
//! `cargo run --release --example inputs_check -- <folder> <scratch folder> [<folder of the
//! original EPUBs>]`
//!
//! For each file: the time Armarius takes, the words of text (and how many of calibre's are
//! missing from ours, or of ours missing from calibre's), the entries of the table of contents,
//! the pictures, the title and authors, and pages that are not well-formed XHTML or links that
//! lead nowhere. When a folder of original EPUBs is given, the words are also compared with the
//! EPUB the file was made from (same name). The folder given is only read; calibre's EPUBs are
//! kept in the scratch folder and made again only when missing.

use armarius_lib::convert::book::{Book, Toc, resolve};
use armarius_lib::convert::input;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

const CALIBRE: &str = r"C:\Program Files\Calibre2\ebook-convert.exe";

fn format_of(name: &str) -> Option<&'static str> {
    let lower = name.to_lowercase();
    [
        (".fb2.zip", "FB2"),
        (".fbz", "FB2"),
        (".fb2", "FB2"),
        (".txt", "TXT"),
        (".htmlz", "HTMLZ"),
        (".html", "HTML"),
        (".htm", "HTML"),
        (".xhtml", "HTML"),
        (".docx", "DOCX"),
        (".odt", "ODT"),
        (".rtf", "RTF"),
    ]
    .iter()
    .find(|(ext, _)| lower.ends_with(ext))
    .map(|(_, f)| *f)
}

fn words(book: &Book) -> HashMap<String, usize> {
    let mut counts = HashMap::new();
    for word in book.plain_text().split_whitespace() {
        let w: String = word.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
        if !w.is_empty() {
            *counts.entry(w).or_insert(0) += 1;
        }
    }
    counts
}

/// How many words of `of` are not in `against`, as a share of `of`'s.
fn missing(of: &HashMap<String, usize>, against: &HashMap<String, usize>) -> f64 {
    let total: usize = of.values().sum();
    let lost: usize = of.iter().map(|(w, n)| n.saturating_sub(*against.get(w).unwrap_or(&0))).sum();
    if total == 0 { 0.0 } else { 100.0 * lost as f64 / total as f64 }
}

fn toc_len(toc: &[Toc]) -> usize {
    toc.iter().map(|t| 1 + toc_len(&t.children)).sum()
}

fn pictures(book: &Book) -> usize {
    book.items.iter().filter(|i| i.media_type.starts_with("image/")).count()
}

/// Pages that are not well-formed, and links (`href`, `src`) to files or anchors the book lacks.
fn faults(book: &Book) -> (usize, usize) {
    let mut bad_pages = 0;
    let mut ids: HashMap<&str, HashSet<String>> = HashMap::new();
    let mut parsed = Vec::new();
    for href in &book.spine {
        let Some(item) = book.item(href) else { continue };
        let text = String::from_utf8_lossy(&item.data).into_owned();
        match roxmltree::Document::parse(&text) {
            Ok(doc) => {
                ids.insert(href, doc.descendants().filter_map(|n| n.attribute("id").map(str::to_string)).collect());
                parsed.push((href.as_str(), text));
            }
            Err(e) => {
                bad_pages += 1;
                eprintln!("    {href}: {e}");
            }
        }
    }
    let mut bad_links = 0;
    for (href, text) in &parsed {
        let doc = roxmltree::Document::parse(text).expect("parsed above");
        for node in doc.descendants() {
            for name in ["href", "src"] {
                let Some(link) = node.attribute(name) else { continue };
                let Some((target, fragment)) = resolve(href, link) else { continue };
                let ok = book.item(&target).is_some() && fragment.is_none_or(|f| ids.get(target.as_str()).is_none_or(|s| s.contains(&f)));
                if !ok {
                    bad_links += 1;
                    if bad_links <= 3 {
                        eprintln!("    {href}: {link} leads nowhere");
                    }
                }
            }
        }
    }
    (bad_pages, bad_links)
}

fn calibre_epub(path: &Path, scratch: &Path) -> Option<(PathBuf, Option<f32>)> {
    let name = path.file_name()?.to_string_lossy().to_string();
    let out = scratch.join(format!("{name}.calibre.epub"));
    if out.exists() {
        return Some((out, None));
    }
    let started = Instant::now();
    let status = Command::new(CALIBRE).arg(path).arg(&out).output().ok()?;
    status.status.success().then(|| (out, Some(started.elapsed().as_secs_f32())))
}

fn short(s: &str, n: usize) -> String {
    if s.chars().count() <= n { s.to_string() } else { format!("{}…", s.chars().take(n - 1).collect::<String>()) }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (folder, scratch) = (PathBuf::from(&args[1]), PathBuf::from(&args[2]));
    let originals = args.get(3).map(PathBuf::from);
    fs::create_dir_all(&scratch).unwrap();
    let mut files: Vec<PathBuf> = fs::read_dir(&folder).unwrap().flatten().map(|e| e.path()).filter(|p| p.is_file() && format_of(&p.to_string_lossy()).is_some()).collect();
    files.sort_by_key(|p| (format_of(&p.to_string_lossy()), p.clone()));
    println!(
        "{:<44} {:>5} {:>7} {:>8} {:>8} {:>6} {:>6} {:>6} {:>9} {:>7} {:>7} {:>5}  title / authors",
        "file", "fmt", "ours s", "words", "calibre", "miss%", "extra%", "orig%", "toc", "pics", "calib s", "bad"
    );
    for path in files {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let format = format_of(&name).unwrap();
        let started = Instant::now();
        let book = match input::read(&path, format) {
            Ok(b) => b,
            Err(e) => {
                println!("{:<44} {format:>5} FAILED {} {}", short(&name, 44), e.code, e.detail);
                continue;
            }
        };
        let ours_path = scratch.join(format!("{name}.ours.epub"));
        if let Err(e) = book.write_epub(&ours_path) {
            println!("{:<44} {format:>5} WRITE FAILED {}", short(&name, 44), e.detail);
            continue;
        }
        let seconds = started.elapsed().as_secs_f32();
        let ours = Book::read_epub(&ours_path).expect("our EPUB reads back");
        let (bad_pages, bad_links) = faults(&ours);
        let our_words = words(&ours);
        let (theirs, calibre_seconds) = match calibre_epub(&path, &scratch) {
            Some((p, s)) => (Book::read_epub(&p).ok(), s),
            None => (None, None),
        };
        let their_words = theirs.as_ref().map(words).unwrap_or_default();
        let original = originals.as_ref().and_then(|dir| {
            // test files made from an EPUB are named after it, with what was made of it after
            let stem = name.rsplit_once('.').map_or(name.as_str(), |(s, _)| s);
            let stem = [".word", " wrapped", " indented"].iter().fold(stem, |s, suffix| s.trim_end_matches(suffix));
            Book::read_epub(&dir.join(format!("{stem}.epub"))).ok()
        });
        let orig = original.as_ref().map(|o| format!("{:.2}", missing(&words(o), &our_words))).unwrap_or_else(|| "-".into());
        println!(
            "{:<44} {format:>5} {seconds:>7.3} {:>8} {:>8} {:>6.2} {:>6.2} {:>6} {:>4}/{:<4} {:>3}/{:<3} {:>7} {:>2}/{:<2}  {} / {}{}",
            short(&name, 44),
            our_words.values().sum::<usize>(),
            their_words.values().sum::<usize>(),
            missing(&their_words, &our_words),
            missing(&our_words, &their_words),
            orig,
            toc_len(&ours.toc),
            theirs.as_ref().map_or(0, |t| toc_len(&t.toc)),
            pictures(&ours),
            theirs.as_ref().map_or(0, pictures),
            calibre_seconds.map_or("-".into(), |s| format!("{s:.1}")),
            bad_pages,
            bad_links,
            short(&ours.meta.title, 30),
            short(&ours.meta.authors.join(", "), 25),
            theirs
                .as_ref()
                .filter(|t| t.meta.title != ours.meta.title || t.meta.authors != ours.meta.authors)
                .map(|t| format!("  (calibre: {} / {})", short(&t.meta.title, 30), short(&t.meta.authors.join(", "), 25)))
                .unwrap_or_default()
        );
    }
}
