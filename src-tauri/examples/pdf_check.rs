//! Reads real PDFs the way Librarian does, makes EPUBs of them, and scores their text against
//! the books the PDFs were made from, side by side with another converter's EPUBs of the same
//! PDFs.
//!
//! `cargo run --release --example pdf_check -- <PDFs> <original EPUBs> <other EPUBs> <scratch>`
//!
//! For `book.pdf`, the original is `book.epub` in the second folder (or, for `book-x.pdf`,
//! `book.epub`), the other converter's EPUB `book.epub` in the third; either may be missing. The
//! EPUB made is written into the scratch folder and read back. The folders given are only read.
//!
//! The scores, each against the original's text:
//! - words: how many words, the original's in brackets;
//! - 5-grams: the share of the original's runs of five words found in the EPUB (words lost,
//!   or put out of order, lower it), and the share of the EPUB's found in the original (words
//!   added: running heads, page numbers, words cut in two);
//! - paragraphs: the share of the original's paragraphs that start where one starts in the EPUB,
//!   and of the EPUB's that start where one does in the original;
//! - extra numbers, extra titles: numbers standing alone, and the book's title, more often in
//!   the EPUB than in the original (page numbers and running heads left in);
//! - hyphens: words the EPUB writes with a hyphen the original does not have, or without one
//!   it has.

use librarian_lib::convert::book::Book;
use librarian_lib::convert::pdf;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !(c.is_alphanumeric() || c == '-'))
        .map(|w| w.trim_matches('-').to_lowercase())
        .filter(|w| !w.is_empty())
        .collect()
}

/// Words without their hyphens, for the runs of five words: a kept or lost hyphen is counted
/// on its own.
fn plain_words(text: &str) -> Vec<String> {
    // soft hyphens, which some originals have inside their words, are not breaks
    text.replace('\u{AD}', "").split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect()
}

fn grams(words: &[String]) -> HashSet<&[String]> {
    words.windows(5).collect()
}

fn share(of: &[String], within: &HashSet<&[String]>) -> f64 {
    let all = of.windows(5).count().max(1);
    100.0 * of.windows(5).filter(|g| within.contains(g)).count() as f64 / all as f64
}

/// The book's paragraphs and headings, as text.
fn paragraphs(book: &Book) -> Vec<String> {
    let blocks = regex::Regex::new(r"(?is)<head.*?</head>|</?(p|h[1-6]|div|li|blockquote|tr|br|section|body)\b[^>]*>").unwrap();
    let tags = regex::Regex::new(r"<[^>]*>").unwrap();
    let mut out = Vec::new();
    for (_, page) in book.pages() {
        for part in blocks.split(&page) {
            let text = html_escape::decode_html_entities(&tags.replace_all(part, "")).into_owned();
            if text.chars().any(char::is_alphanumeric) {
                out.push(text);
            }
        }
    }
    out
}

/// Where paragraphs start: the first five words of each.
fn starts(book: &Book) -> HashSet<String> {
    paragraphs(book).iter().map(|p| plain_words(p).into_iter().take(5).collect::<Vec<_>>().join(" ")).filter(|s| !s.is_empty()).collect()
}

/// Words written with a hyphen here and without in the original, or the other way, with how
/// often.
fn hyphen_errors(text: &str, orig: &str) -> Vec<(String, usize)> {
    let count = |t: &str| -> HashMap<String, usize> {
        let mut m = HashMap::new();
        for word in words(t) {
            *m.entry(word).or_insert(0) += 1;
        }
        m
    };
    let (hw, ho) = (count(text), count(orig));
    let joined: HashSet<String> = ho.keys().filter(|k| k.contains('-')).map(|k| k.replace('-', "")).collect();
    let mut out: Vec<(String, usize)> = hw
        .into_iter()
        .filter(|(word, _)| !ho.contains_key(word) && if word.contains('-') { ho.contains_key(&word.replace('-', "")) } else { joined.contains(word) })
        .collect();
    out.sort();
    out
}

struct Score {
    words: usize,
    recall: f64,
    precision: f64,
    para_recall: f64,
    para_precision: f64,
    numbers: i64,
    titles: i64,
    hyphens: usize,
}

fn score(book: &Book, original: &Book) -> Score {
    let (text, orig) = (book.plain_text(), original.plain_text());
    let (w, o) = (plain_words(&text), plain_words(&orig));
    let (gw, go) = (grams(&w), grams(&o));
    let (sb, so) = (starts(book), starts(original));
    let common = sb.intersection(&so).count() as f64;
    let count_numbers = |ws: &[String]| ws.iter().filter(|w| w.chars().all(|c| c.is_ascii_digit())).count() as i64;
    let title = plain_words(&original.meta.title).join(" ");
    let count_title = |ws: &[String]| if title.is_empty() { 0 } else { ws.join(" ").matches(&title).count() as i64 };
    let hyphens = hyphen_errors(&text, &orig).iter().map(|(_, n)| n).sum();
    Score {
        words: w.len(),
        recall: share(&o, &gw),
        precision: share(&w, &go),
        para_recall: 100.0 * common / so.len().max(1) as f64,
        para_precision: 100.0 * common / sb.len().max(1) as f64,
        numbers: count_numbers(&w) - count_numbers(&o),
        titles: count_title(&w) - count_title(&o),
        hyphens,
    }
}

fn chapters(book: &Book) -> usize {
    fn count(entries: &[librarian_lib::convert::book::Toc]) -> usize {
        entries.iter().map(|e| 1 + count(&e.children)).sum()
    }
    count(&book.toc)
}

fn row(who: &str, s: &Score, original_words: usize, toc: usize, original_toc: usize) {
    println!(
        "  {who:<9} words {:>7} ({original_words:>7})  5-grams {:>5.1}% / {:>5.1}%  paragraphs {:>5.1}% / {:>5.1}%  extra numbers {:>5}  extra titles {:>4}  hyphens {:>4}  toc {:>3} ({original_toc})",
        s.words, s.recall, s.precision, s.para_recall, s.para_precision, s.numbers, s.titles, s.hyphens, toc
    );
}

fn original_of(folder: &Path, stem: &str) -> Option<PathBuf> {
    let exact = folder.join(format!("{stem}.epub"));
    if exact.exists() {
        return Some(exact);
    }
    let base = stem.rsplit_once('-')?.0;
    let shorter = folder.join(format!("{base}.epub"));
    shorter.exists().then_some(shorter)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (pdfs, originals, others, scratch) = (PathBuf::from(&args[1]), PathBuf::from(&args[2]), PathBuf::from(&args[3]), PathBuf::from(&args[4]));
    fs::create_dir_all(&scratch).unwrap();
    let mut entries: Vec<PathBuf> = fs::read_dir(&pdfs).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"))).collect();
    entries.sort();
    for path in entries {
        let stem = path.file_stem().unwrap().to_string_lossy().to_string();
        let size = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let started = Instant::now();
        let book = pdf::read(&path);
        let seconds = started.elapsed().as_secs_f64();
        let book = match book {
            Ok(b) => b,
            Err(e) => {
                println!("{stem}: {:.2}s, {} KB: {} {}", seconds, size / 1024, e.code, e.detail);
                continue;
            }
        };
        let out = scratch.join(format!("{stem}.epub"));
        let written = Instant::now();
        book.write_epub(&out).unwrap();
        let write_seconds = written.elapsed().as_secs_f64();
        let back = Book::read_epub(&out).expect("the EPUB made reads back");
        println!(
            "{stem}: read in {seconds:.2}s, written in {write_seconds:.2}s, {} KB; \"{}\" by {:?} ({}); {} pages, {} in the table of contents{}",
            size / 1024,
            back.meta.title,
            back.meta.authors,
            back.meta.language.as_deref().unwrap_or("?"),
            back.spine.len(),
            chapters(&back),
            if back.cover.is_some() { ", a cover" } else { "" }
        );
        let Some(original) = original_of(&originals, &stem).and_then(|p| Book::read_epub(&p).ok()) else { continue };
        let original_words = plain_words(&original.plain_text()).len();
        let original_toc = chapters(&original);
        row("Librarian", &score(&back, &original), original_words, chapters(&back), original_toc);
        // PDF_SHOW=<name> shows where the paragraphs differ from the original's
        if std::env::var("PDF_SHOW").is_ok_and(|s| s == stem) {
            let (ours, theirs) = (starts(&back), starts(&original));
            let show = |title: &str, book: &Book, other: &HashSet<String>| {
                println!("  -- {title}");
                for p in paragraphs(book).iter().filter(|p| !other.contains(&plain_words(p).into_iter().take(5).collect::<Vec<_>>().join(" "))).take(25) {
                    println!("     | {}", p.trim().chars().take(160).collect::<String>());
                }
            };
            show("paragraphs of the EPUB made that the original does not start", &back, &theirs);
            show("paragraphs of the original the EPUB made does not start", &original, &ours);
            println!("  -- hyphens: {:?}", hyphen_errors(&back.plain_text(), &original.plain_text()));
        }
        if let Some(other) = Some(others.join(format!("{stem}.epub"))).filter(|p| p.exists()).and_then(|p| Book::read_epub(&p).ok()) {
            row("other", &score(&other, &original), original_words, chapters(&other), original_toc);
        }
    }
}
