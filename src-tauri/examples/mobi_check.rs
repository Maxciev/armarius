//! Reads real MOBI, AZW, AZW3 and PRC books with Armarius's own reader, writes them as EPUB, and
//! compares them with calibre's conversion of the same files (calibre is only the yardstick
//! here: Armarius itself never calls it for these formats).
//!
//! `cargo run --release --example mobi_check -- <folder of books> <scratch folder>`
//!
//! For each book: the time taken, the words of text, the entries of the table of contents, the
//! pictures, whether a cover was found, the title and authors, on both sides; and, on ours,
//! pages that are not well-formed XHTML and links that lead nowhere. calibre's EPUBs are kept
//! in `<scratch>/calibre` and made again only when missing. The folder given is only read.

use armarius_lib::convert::book::{Book, Toc, XHTML, resolve, strip_doctype};
use armarius_lib::convert::mobi;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

const CALIBRE: &str = r"C:\Program Files\Calibre2\ebook-convert.exe";

fn count(toc: &[Toc]) -> usize {
    toc.iter().map(|t| 1 + count(&t.children)).sum()
}

fn words(book: &Book) -> usize {
    book.plain_text().split_whitespace().count()
}

/// Distinct pictures (calibre sometimes keeps the cover twice).
fn pictures(book: &Book) -> usize {
    book.items.iter().filter(|i| i.media_type.starts_with("image/")).map(|i| &i.data).collect::<HashSet<_>>().len()
}

/// What kind of MOBI file it is, from its headers.
fn kind(data: &[u8]) -> String {
    let be32 = |at: usize| data.get(at..at + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
    if data.len() < 86 {
        return "?".into();
    }
    let ident = String::from_utf8_lossy(&data[60..68]).to_string();
    if ident != "BOOKMOBI" {
        return ident;
    }
    let count = u16::from_be_bytes([data[76], data[77]]) as usize;
    let offset = |n: usize| be32(78 + 8 * n).unwrap_or(0) as usize;
    let r0 = offset(0);
    let compression = data.get(r0..r0 + 2).map(|b| u16::from_be_bytes([b[0], b[1]])).unwrap_or(0);
    let version = be32(r0 + 0x68).unwrap_or(0);
    let huff = if compression == 0x4448 { "+HUFF" } else { "" };
    if version == 8 {
        return format!("KF8{huff}");
    }
    // a joint file has a BOUNDARY record
    let joint = (1..count).any(|n| data.get(offset(n)..offset(n) + 8) == Some(b"BOUNDARY"));
    format!("{}{huff}", if joint { "joint" } else { "MOBI6" })
}

/// Pages that are not well-formed, links to files or places not in the book.
fn problems(book: &Book) -> Vec<String> {
    let href = regex::Regex::new(r#"(?:href|src)="([^"]*)""#).unwrap();
    let mut out = Vec::new();
    let mut ids: HashMap<String, HashSet<String>> = HashMap::new();
    for item in book.items.iter().filter(|i| i.media_type == XHTML) {
        let text = String::from_utf8_lossy(&item.data).into_owned();
        match roxmltree::Document::parse(&strip_doctype(&text)) {
            Ok(doc) => {
                ids.insert(item.href.clone(), doc.descendants().filter_map(|n| n.attribute("id").map(str::to_string)).collect());
            }
            Err(e) => out.push(format!("{}: {e}", item.href)),
        }
    }
    for page in &book.spine {
        let text = String::from_utf8_lossy(&book.item(page).map(|i| i.data.clone()).unwrap_or_default()).into_owned();
        for c in href.captures_iter(&text) {
            let link = html_escape::decode_html_entities(&c[1]).into_owned();
            let Some((target, fragment)) = resolve(page, &link) else { continue };
            if book.item(&target).is_none() {
                out.push(format!("{page}: {link} missing"));
            } else if let Some(f) = fragment.filter(|f| !f.is_empty())
                && ids.get(&target).is_some_and(|i| !i.contains(&f))
            {
                out.push(format!("{page}: {link} no such id"));
            }
        }
    }
    fn walk(toc: &[Toc], book: &Book, ids: &HashMap<String, HashSet<String>>, out: &mut Vec<String>) {
        for t in toc {
            let (path, fragment) = t.href.split_once('#').unwrap_or((&t.href, ""));
            if book.item(path).is_none() || (!fragment.is_empty() && ids.get(path).is_some_and(|i| !i.contains(fragment))) {
                out.push(format!("contents: {} leads nowhere", t.href));
            }
            walk(&t.children, book, ids, out);
        }
    }
    walk(&book.toc, book, &ids, &mut out);
    out
}

fn short(s: &str, n: usize) -> String {
    let s: String = s.chars().take(n).collect();
    format!("{s:<n$}")
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (inbox, scratch) = (PathBuf::from(&args[1]), PathBuf::from(&args[2]));
    let ours_dir = scratch.join("ours");
    let calibre_dir = scratch.join("calibre");
    fs::create_dir_all(&ours_dir).unwrap();
    fs::create_dir_all(&calibre_dir).unwrap();
    let mut files: Vec<PathBuf> = fs::read_dir(&inbox)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()).is_some_and(|e| ["mobi", "azw", "azw3", "prc", "pdb"].contains(&e.to_lowercase().as_str())))
        .collect();
    files.sort();
    println!("{} {:<9} {:>7} {:>6}  {:>7} {:>7} {:>6}  {:>9}  {:>7}  {:>5}  {:<5} problems", short("book", 38), "kind", "ours ms", "cal s", "words", "calibre", "diff", "toc", "pics", "cover", "meta");
    for path in files {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let stem = path.file_stem().unwrap().to_string_lossy().to_string();
        let data = fs::read(&path).unwrap();
        let started = Instant::now();
        let ours = match mobi::read(&path) {
            Ok(b) => b,
            Err(e) => {
                println!("{} {:<9} FAILED {} {}", short(&name, 38), kind(&data), e.code, e.detail);
                continue;
            }
        };
        let read_ms = started.elapsed().as_secs_f64() * 1000.0;
        let ours_epub = ours_dir.join(format!("{stem}.epub"));
        ours.write_epub(&ours_epub).unwrap();
        let ours_back = Book::read_epub(&ours_epub).unwrap();

        let calibre_epub = calibre_dir.join(format!("{stem}.epub"));
        let mut calibre_s = f64::NAN;
        if !calibre_epub.exists() {
            let started = Instant::now();
            let status = Command::new(CALIBRE).arg(&path).arg(&calibre_epub).output();
            calibre_s = started.elapsed().as_secs_f64();
            if !status.as_ref().is_ok_and(|o| o.status.success()) {
                let _ = fs::write(calibre_dir.join(format!("{stem}.log")), status.map(|o| o.stderr).unwrap_or_default());
            } else {
                let _ = fs::write(calibre_dir.join(format!("{stem}.seconds")), format!("{calibre_s:.1}"));
            }
        } else if let Ok(s) = fs::read_to_string(calibre_dir.join(format!("{stem}.seconds"))) {
            calibre_s = s.trim().parse().unwrap_or(f64::NAN);
        }
        let theirs = Book::read_epub(Path::new(&calibre_epub)).ok();
        let problems = problems(&ours);
        // the contents as read (an EPUB written without one gets a list of its pages)
        let (w_ours, toc_ours, pics_ours, cover_ours) = (words(&ours_back), count(&ours.toc), pictures(&ours_back), ours_back.cover.is_some());
        match theirs {
            Some(theirs) => {
                let w_theirs = words(&theirs);
                let diff = if w_theirs > 0 { (w_ours as f64 - w_theirs as f64) / w_theirs as f64 * 100.0 } else { 0.0 };
                let meta = if ours.meta.title == theirs.meta.title && ours.meta.authors == theirs.meta.authors {
                    "same".to_string()
                } else {
                    format!("{:?}/{:?} vs {:?}/{:?}", ours.meta.title, ours.meta.authors, theirs.meta.title, theirs.meta.authors)
                };
                println!(
                    "{} {:<9} {:>7.0} {:>6.1}  {:>7} {:>7} {:>5.2}%  {:>4}/{:<4}  {:>3}/{:<3}  {}/{}    {:<5} {}",
                    short(&name, 38),
                    kind(&data),
                    read_ms,
                    calibre_s,
                    w_ours,
                    w_theirs,
                    diff,
                    toc_ours,
                    count(&theirs.toc),
                    pics_ours,
                    pictures(&theirs),
                    if cover_ours { "y" } else { "n" },
                    if theirs.cover.is_some() { "y" } else { "n" },
                    meta,
                    problems.len()
                );
            }
            None => println!(
                "{} {:<9} {:>7.0} calibre failed; ours: {} words, toc {}, pics {}, cover {}, problems {}",
                short(&name, 38),
                kind(&data),
                read_ms,
                w_ours,
                toc_ours,
                pics_ours,
                cover_ours,
                problems.len()
            ),
        }
        for p in problems.iter().take(5) {
            println!("    ! {p}");
        }
    }
}
