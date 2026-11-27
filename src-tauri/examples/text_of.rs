//! Says what Librarian reads of the text of one book file.
//!
//!   cargo run --release --example text_of -- "<a book file>"

use librarian_lib::bookfile;
use librarian_lib::folder::overlap;
use std::path::PathBuf;

fn main() {
    let path = PathBuf::from(std::env::args().nth(1).expect("a book file"));
    match bookfile::text(&path) {
        Some(text) => {
            let start: String = text.chars().filter(|c| *c != '\r').take(400).collect();
            println!("{} characters, {} sentences kept\n{}", text.chars().count(), overlap::print(&text).len(), start.trim());
        }
        None => println!("no text read from this file"),
    }
}
