//! Names of folders and files in a library: readable, and valid on every system and sync service.

use std::collections::HashSet;
use unicode_normalization::UnicodeNormalization;

/// Longest author folder, book folder and file name (in characters). Short enough for the whole
/// path to stay under the 260 characters some Windows tools and sync services still require.
pub const MAX_AUTHOR: usize = 40;
pub const MAX_TITLE: usize = 60;
const MAX_FILE_TITLE: usize = 50;
const MAX_FILE_AUTHOR: usize = 30;

const RESERVED: [&str; 22] = [
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8", "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6",
    "lpt7", "lpt8", "lpt9",
];

/// One path component: no character a file system or a sync service refuses, no trailing dot or
/// space, never empty. Letters of every script are kept as they are.
pub fn clean(text: &str, max: usize) -> String {
    let mut out = String::new();
    let mut space = false;
    for c in text.nfc() {
        let c = match c {
            '<' | '>' | '"' | '|' | '?' | '*' => continue,
            ':' | '/' | '\\' => ' ',
            c if c.is_control() => ' ',
            c => c,
        };
        if c.is_whitespace() {
            space = !out.is_empty();
            continue;
        }
        if space {
            out.push(' ');
            space = false;
        }
        out.push(c);
    }
    let mut out: String = out.chars().take(max).collect();
    while out.ends_with(['.', ' ']) {
        out.pop();
    }
    let out = out.trim_start_matches(['.', ' ']).to_string();
    if out.is_empty() {
        return "Unknown".to_string();
    }
    // "CON", "NUL.txt"… are devices on Windows, not files
    let stem = out.split('.').next().unwrap_or("").to_lowercase();
    if RESERVED.contains(&stem.as_str()) {
        return format!("{out}_");
    }
    out
}

/// Two names that the same folder cannot both hold on Windows or macOS.
pub fn key(path: &str) -> String {
    path.nfc().collect::<String>().to_lowercase().replace('\\', "/")
}

pub fn author_dir(authors: &[String]) -> String {
    clean(authors.first().map(String::as_str).unwrap_or(""), MAX_AUTHOR)
}

/// The book's folder, relative to the library (`Author/Title`), not yet in `taken`.
/// A second book with the same author and title gets `Title (2)`.
pub fn book_dir(authors: &[String], title: &str, taken: &HashSet<String>) -> String {
    let author = author_dir(authors);
    let title = clean(title, MAX_TITLE);
    let mut rel = format!("{author}/{title}");
    let mut n = 2;
    while taken.contains(&key(&rel)) {
        rel = format!("{author}/{title} ({n})");
        n += 1;
    }
    rel
}

/// A book file's name without its extension: `Title - Author`.
pub fn file_stem(authors: &[String], title: &str) -> String {
    let title = clean(title, MAX_FILE_TITLE);
    match authors.first() {
        Some(author) if !author.trim().is_empty() => format!("{title} - {}", clean(author, MAX_FILE_AUTHOR)),
        _ => title,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_names_for_every_system() {
        assert_eq!(clean("Mort: a novel?", 60), "Mort a novel");
        assert_eq!(clean("  What / If\\ ", 60), "What If");
        assert_eq!(clean("Vol. 1...", 60), "Vol. 1");
        assert_eq!(clean("...", 60), "Unknown");
        assert_eq!(clean("CON", 60), "CON_");
        assert_eq!(clean("銀河英雄伝説", 60), "銀河英雄伝説");
        assert_eq!(clean("abcdef. ghi", 7), "abcdef");
        // decomposed accents are stored composed, so the same name is the same folder everywhere
        assert_eq!(clean("Be\u{301}lial", 60), "B\u{e9}lial");
    }

    #[test]
    fn numbers_books_with_the_same_name() {
        let authors = vec!["Terry Pratchett".to_string()];
        let mut taken = HashSet::new();
        let first = book_dir(&authors, "Mort", &taken);
        assert_eq!(first, "Terry Pratchett/Mort");
        taken.insert(key(&first));
        // case does not make a different folder on Windows
        assert_eq!(book_dir(&authors, "MORT", &taken), "Terry Pratchett/MORT (2)");
        assert_eq!(file_stem(&authors, "Mort"), "Mort - Terry Pratchett");
        assert_eq!(file_stem(&[], "Mort"), "Mort");
    }
}
