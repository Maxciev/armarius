//! What the first lines of a book's file cost: read from its first pages, as an assistant asks for
//! them, or from the whole of it, as they were before. The first forty lines are given so that the
//! two can be compared; the memory is measured from outside.
//!
//!   cargo run --release --example first_lines_check -- <whole|beginning> <how many at once> "<a book file>"

use armarius_lib::bookfile;
use std::path::{Path, PathBuf};

fn lines(whole: bool, path: &Path) -> (Vec<String>, Vec<String>) {
    let (text, languages) =
        if whole { (bookfile::text(path).unwrap_or_default(), bookfile::read(path).languages) } else { bookfile::beginning(path).map(|b| (b.text, b.languages)).unwrap_or_default() };
    (text.lines().map(str::trim).filter(|l| !l.is_empty()).take(40).map(str::to_string).collect(), languages)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [how, at_once, path] = &args[..] else { panic!("whole or beginning, how many at once, a book file") };
    let (whole, path) = (how == "whole", PathBuf::from(path));
    let from = std::time::Instant::now();
    let given: Vec<_> = std::thread::scope(|scope| {
        let asked: Vec<_> = (0..at_once.parse().expect("a number")).map(|_| scope.spawn(|| lines(whole, &path))).collect();
        asked.into_iter().map(|one| one.join().expect("read")).collect()
    });
    let (lines, languages) = &given[0];
    println!("{} ms; {} lines, languages {languages:?}", from.elapsed().as_millis(), lines.len());
    for line in lines {
        println!("| {}", line.chars().take(200).collect::<String>());
    }
}
