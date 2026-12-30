//! What `text_language` says of texts whose language is known: a folder of `<code>-<name>.txt`
//! ("nld-max-havelaar.txt"; a code of ISO 639-2, or "none" for a text that must be told as
//! nothing), UTF-8, one text a file. Each is asked whole, and in pieces of 20,000 characters (a
//! short book, a book that quotes another language): what a whole novel hides shows there.
//! Reads the files, asks no source, writes nothing.
//!
//!   cargo run --example text_language_check -- <folder> [--all]
//!
//! With `--all`, the texts told right are listed too.

use armarius_lib::sorting::collect::text_language;
use std::collections::BTreeMap;

const PIECE: usize = 20_000;

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let all = args.iter().position(|a| a == "--all").map(|at| args.remove(at)).is_some();
    let [folder] = args.as_slice() else {
        eprintln!("text_language_check <folder> [--all]");
        return;
    };
    let mut files: Vec<_> = std::fs::read_dir(folder).expect("the folder").flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "txt")).collect();
    files.sort();
    // for each language: texts told right, told as nothing, told wrong; then the same for the pieces
    let mut sums: BTreeMap<String, [usize; 6]> = BTreeMap::new();
    for path in files {
        let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let code = name.split('-').next().unwrap_or("").to_string();
        let text = String::from_utf8_lossy(&std::fs::read(&path).expect("a text")).into_owned();
        let sum = sums.entry(code.clone()).or_default();
        let place = |told: Option<&str>| {
            if told.unwrap_or("none") == code {
                0
            } else if told.is_none() {
                1
            } else {
                2
            }
        };
        let whole = text_language(&text);
        sum[place(whole)] += 1;
        let chars: Vec<char> = text.chars().collect();
        let mut wrong: BTreeMap<&str, usize> = BTreeMap::new();
        let mut pieces = 0;
        for piece in chars.chunks(PIECE).filter(|piece| piece.len() == PIECE) {
            let told = text_language(&piece.iter().collect::<String>());
            pieces += 1;
            sum[3 + place(told)] += 1;
            if place(told) != 0 {
                *wrong.entry(told.unwrap_or("nothing")).or_default() += 1;
            }
        }
        if all || place(whole) != 0 || !wrong.is_empty() {
            println!("{name}: {} ({} characters); of {pieces} pieces, not right: {wrong:?}", whole.unwrap_or("nothing"), chars.len());
        }
    }
    println!("\nlanguage  texts: right, nothing, wrong   pieces: right, nothing, wrong");
    for (code, s) in sums {
        println!("{code:8}  {:12} {:8} {:6}   {:13} {:8} {:6}", s[0], s[1], s[2], s[3], s[4], s[5]);
    }
}
