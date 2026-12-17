//! Times the taking in of a folder of books never opened (session N3 of the audit): how long
//! until the first books can be shown, and how long until the end.
//!
//!   cargo run --release --example adopt_time -- prepare "<made-up library>" "<folder>" <books>
//!       Makes <folder> a folder of book files never opened, from the first <books> books of a
//!       library made by `make_library` (by author, then title): each book's files and cover in
//!       its `Author/Title` folder, with no card and no `armarius.json`. Nothing is written in the
//!       made-up library: it is only read.
//!
//!   cargo run --release --example adopt_time -- run "<folder>" "<data folder>" [--runs N]
//!       Takes <folder> in, N times (3 by default). Before each run what a run writes is taken
//!       away (the cards, `armarius.json`, `.armarius/`, the data folder), so that each run finds
//!       the folder as `prepare` made it. The folder must have been made by `prepare`: its
//!       `adopt-time.txt` says so, and nothing else is cleared. That file is a book too (a TXT),
//!       moved by each run into `Unknown/adopt-time` and put back before the next: the folders of
//!       2,000 and 10,000 books hold 2,001 and 10,001.
//!
//! The first books are those `adopt` sends to be shown (`Came::Books`), timed from the call, as
//! the window's click starts it; the window's own drawing is not in it (`window-run.mjs adopt`).

use armarius_lib::folder::adopt;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const MADE_HERE: &str = "adopt-time.txt";

fn sorted_dirs(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> =
        fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir() && !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'))).collect();
    out.sort();
    out
}

fn prepare(from: &Path, to: &Path, books: usize) {
    if to.exists() {
        eprintln!("{} exists already: give a new folder", to.display());
        std::process::exit(2);
    }
    fs::create_dir_all(to).expect("folder");
    let mut made = 0;
    'authors: for author in sorted_dirs(from) {
        for book in sorted_dirs(&author) {
            if made == books {
                break 'authors;
            }
            let dir = to.join(author.file_name().unwrap()).join(book.file_name().unwrap());
            fs::create_dir_all(&dir).expect("book folder");
            for entry in fs::read_dir(&book).expect("book").flatten() {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().into_owned();
                if path.is_file() && name != "book.json" {
                    fs::copy(&path, dir.join(&name)).expect("copy");
                }
            }
            made += 1;
        }
    }
    fs::write(to.join(MADE_HERE), format!("{made} books, from {}\n", from.display())).expect("mark");
    println!("{made} books made never opened in {}", to.display());
}

/// Takes away what a run wrote: every card, the library's marker and own folder, the data folder.
/// The mark of `prepare` is a book file too (a TXT): taken in, it was moved into a folder of its
/// own, and is put back.
fn clear(folder: &Path, data: &Path) {
    let moved = folder.join("Unknown").join("adopt-time");
    if moved.join(MADE_HERE).is_file() {
        fs::rename(moved.join(MADE_HERE), folder.join(MADE_HERE)).expect("mark");
        let _ = fs::remove_dir_all(&moved);
        let _ = fs::remove_dir(folder.join("Unknown"));
    }
    fn cards(dir: &Path) {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                cards(&path);
            } else if entry.file_name() == "book.json" {
                fs::remove_file(&path).expect("card");
            }
        }
    }
    cards(folder);
    let _ = fs::remove_file(folder.join("armarius.json"));
    let _ = fs::remove_dir_all(folder.join(".armarius"));
    let _ = fs::remove_dir_all(data);
}

fn run(folder: &Path, data: &Path, runs: usize) {
    if !folder.join(MADE_HERE).is_file() && !folder.join("Unknown/adopt-time").join(MADE_HERE).is_file() {
        eprintln!("{} was not made by `prepare`: nothing is cleared nor taken in", folder.display());
        std::process::exit(2);
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let mut firsts = Vec::new();
    let mut totals = Vec::new();
    for n in 1..=runs {
        clear(folder, data);
        let started = Instant::now();
        // (before session N3 the books were shown with the report alone: the first are those)
        let first: Mutex<Option<f64>> = Mutex::new(None);
        let report = adopt::adopt(
            data,
            folder,
            now,
            &AtomicBool::new(false),
            |_| {},
            |came| {
                if let adopt::Came::Books(books) = came
                    && !books.is_empty()
                {
                    first.lock().unwrap().get_or_insert(started.elapsed().as_secs_f64());
                }
            },
        )
        .expect("adopt");
        let total = started.elapsed().as_secs_f64();
        let first = first.into_inner().unwrap().unwrap_or(total);
        println!("run {n}: first books shown at {first:.2} s, all {} books at {total:.2} s ({} failed)", report.books, report.failed.len());
        firsts.push(first);
        totals.push(total);
        armarius_lib::folder::index::close(data);
    }
    let median = |v: &mut Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    println!("median of {runs}: first books {:.2} s, the end {:.2} s", median(&mut firsts), median(&mut totals));
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("prepare") if args.len() == 4 => prepare(Path::new(&args[1]), Path::new(&args[2]), args[3].parse().expect("books")),
        Some("run") if args.len() >= 3 => {
            let runs = args.iter().position(|a| a == "--runs").and_then(|i| args.get(i + 1)).and_then(|n| n.parse().ok()).unwrap_or(3);
            run(Path::new(&args[1]), Path::new(&args[2]), runs)
        }
        _ => {
            eprintln!("usage: adopt_time prepare <made-up library> <folder> <books> | run <folder> <data folder> [--runs N]");
            std::process::exit(2);
        }
    }
}
