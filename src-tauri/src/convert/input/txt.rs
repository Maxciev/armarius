//! Plain text (`.txt`): its encoding guessed, its paragraphs found, chapters recognised.
//!
//! Text files are written in three ways, and the reader looks which one this is: a paragraph on
//! each line (long lines), paragraphs separated by blank lines and wrapped at some width, or
//! wrapped paragraphs that begin with an indented line, with no blank line between them. Lines
//! that say "Chapter 12", "PART TWO", "Prologue"… alone become headings, which make the table of
//! contents and start new pages. Nothing else is guessed (no Markdown, no capitals taken for
//! titles), so that no text is ever lost or mistaken: every word of the file is in the book.

use super::{BASE_CSS, Block, Layout, assemble, decode, finish_meta};
use crate::convert::book::{Book, escape};
use crate::error::AppResult;
use regex::Regex;
use std::path::Path;
use std::sync::LazyLock;

const CSS: &str = "p { margin: 0; text-indent: 1.5em; }
h1 + p, h2 + p, p.center + p { text-indent: 0; }
p.center { text-align: center; text-indent: 0; margin: 0.5em 0; }
";

const NUMBERS: &str = "one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen|twenty|thirty|forty|fifty|sixty|seventy|eighty|ninety|hundred|first|second|third|fourth|fifth|sixth|seventh|eighth|ninth|tenth|last|final|un|une|deux|trois|quatre|cinq|sept|huit|neuf|dix|onze|douze|treize|quatorze|quinze|seize|vingt|trente|quarante|cinquante|premier|première|premiere|dernier|dernière|eins|zwei|drei|vier|fünf|sechs|sieben|acht|neun|zehn|uno|dos|tres|cuatro|cinco|seis|siete|ocho|nueve|diez";

/// "Chapter 12", "CHAPTER TWENTY-ONE: Home", "Part II", "Livre premier", "Prologue"…
static HEADING: LazyLock<Regex> = LazyLock::new(|| {
    let number = format!(r"(?:\d+|[ivxlcdm]+|(?:{NUMBERS})(?:[\s-](?:{NUMBERS}))*)");
    Regex::new(&format!(
        r"(?i)^(?:(?P<major>part|book|volume|partie|livre|tome|teil|buch|libro|parte|часть|книга)|(?P<minor>chapter|chap\.|chapitre|kapitel|cap[ií]tulo|capitolo|глава))\s+{number}\.?(?:\s*[:.\-–—]?\s+\S.{{0,70}})?$|^(?P<alone>prologue|epilogue|épilogue|prolog|epilog|pr[oó]logo|ep[ií]logo|introduction|preface|préface|foreword|afterword|postface|interlude|appendix|annexe|пролог|эпилог)(?:\s*[:.\-–—]\s*\S.{{0,70}})?$"
    ))
    .expect("a pattern")
});

/// A line that only separates scenes: `* * *`, `***`, `#`, `~~~`.
static SCENE_BREAK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[\s*#~=_-]{1,20}$").expect("a pattern"));

/// The heading level of a line, if it is a chapter's (1 for parts and books, 2 for the rest).
fn heading_level(line: &str) -> Option<u8> {
    let line = line.trim();
    if line.chars().count() > 80 || line.ends_with(',') || line.ends_with(';') {
        return None;
    }
    // a sentence that only begins like a heading
    if line.ends_with('.') && line.split_whitespace().count() > 4 {
        return None;
    }
    let found = HEADING.captures(line)?;
    Some(if found.name("major").is_some() { 1 } else { 2 })
}

/// Text from the bytes of a text file: UTF-16 without a mark is recognised by its zero bytes.
fn text_of_bytes(bytes: &[u8]) -> String {
    if encoding_rs::Encoding::for_bom(bytes).is_none() && bytes.len() >= 4 {
        let head = &bytes[..bytes.len().min(4000)];
        let zeros_odd = head.iter().skip(1).step_by(2).filter(|b| **b == 0).count();
        let zeros_even = head.iter().step_by(2).filter(|b| **b == 0).count();
        let half = head.len() / 2;
        if zeros_odd * 10 > half * 3 && zeros_even * 10 < half {
            return encoding_rs::UTF_16LE.decode_without_bom_handling(bytes).0.into_owned();
        }
        if zeros_even * 10 > half * 3 && zeros_odd * 10 < half {
            return encoding_rs::UTF_16BE.decode_without_bom_handling(bytes).0.into_owned();
        }
    }
    decode(bytes, None)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Shape {
    /// one paragraph per line
    Lines,
    /// paragraphs separated by blank lines
    Blocks,
    /// paragraphs starting at indented lines
    Indented,
}

fn shape(lines: &[&str]) -> (Shape, bool) {
    let filled: Vec<&str> = lines.iter().copied().filter(|l| !l.trim().is_empty()).collect();
    if filled.is_empty() {
        return (Shape::Lines, false);
    }
    let mut lengths: Vec<usize> = filled.iter().map(|l| l.trim().chars().count()).collect();
    lengths.sort_unstable();
    let median = lengths[lengths.len() / 2];
    let blank = lines.len() - filled.len();
    let indented = filled.iter().filter(|l| l.starts_with([' ', '\t', '\u{3000}'])).count();
    // indented lines start paragraphs only when a fair share of the lines are, not all
    let split_indented = indented * 20 >= filled.len() && indented * 10 < filled.len() * 9;
    if median > 110 {
        (Shape::Lines, false)
    } else if blank * 25 >= filled.len() {
        (Shape::Blocks, split_indented)
    } else if split_indented {
        (Shape::Indented, true)
    } else {
        (Shape::Lines, false)
    }
}

/// The paragraphs of a text, and where pages break (form feeds), as `None`.
fn paragraphs(text: &str) -> Vec<Option<String>> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = text.split('\n').map(|l| l.trim_end()).collect();
    let (shape, split_indented) = shape(&lines);
    let mut out: Vec<Option<String>> = Vec::new();
    let mut current = String::new();
    let flush = |current: &mut String, out: &mut Vec<Option<String>>| {
        if !current.trim().is_empty() {
            out.push(Some(std::mem::take(current)));
        }
        current.clear();
    };
    for line in lines {
        let (line, page_break) = match line.strip_prefix('\u{c}') {
            Some(rest) => (rest, true),
            None => (line, false),
        };
        if page_break {
            flush(&mut current, &mut out);
            out.push(None);
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if shape != Shape::Indented {
                flush(&mut current, &mut out);
            }
            continue;
        }
        let alone = shape == Shape::Lines || heading_level(trimmed).is_some() || SCENE_BREAK.is_match(trimmed);
        let starts = alone || (split_indented && line.starts_with([' ', '\t', '\u{3000}']));
        if starts {
            flush(&mut current, &mut out);
        }
        if current.is_empty() {
            current.push_str(trimmed);
        } else {
            // a word cut at the end of the line is joined again, its hyphen kept
            let cut = current.ends_with('-') && current[..current.len() - 1].chars().last().is_some_and(char::is_alphabetic) && trimmed.chars().next().is_some_and(char::is_lowercase);
            if !cut {
                current.push(' ');
            }
            current.push_str(trimmed);
        }
        if alone {
            flush(&mut current, &mut out);
        }
    }
    flush(&mut current, &mut out);
    out
}

/// Reads a text file.
pub fn read(path: &Path) -> AppResult<Book> {
    let bytes = std::fs::read(path)?;
    let mut book = Book::default();
    finish_meta(&mut book, path);
    from_text(&mut book, &text_of_bytes(&bytes));
    Ok(book)
}

fn from_text(book: &mut Book, text: &str) {
    let paragraphs = paragraphs(text);
    let count = paragraphs.iter().flatten().count();
    let headings = paragraphs.iter().flatten().filter(|p| heading_level(p).is_some()).count();
    // so many "headings" are not chapters (a list, a play's speakers…)
    let use_headings = headings * 3 <= count;
    let mut blocks = Vec::with_capacity(count);
    for paragraph in paragraphs {
        let Some(p) = paragraph else {
            blocks.push(Block::Break);
            continue;
        };
        let p = p.trim();
        match heading_level(p).filter(|_| use_headings) {
            Some(level) => blocks.push(Block::Heading { level, html: escape(p), id: None }),
            None if SCENE_BREAK.is_match(p) => blocks.push(Block::Html(format!("<p class=\"center\">{}</p>", escape(p)))),
            None => blocks.push(Block::Html(format!("<p>{}</p>", escape(p)))),
        }
    }
    let css = format!("{BASE_CSS}{CSS}");
    assemble(book, blocks, &Layout { css: Some(&css), ..Layout::default() });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert::input::check_book;

    fn words(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_string).collect()
    }

    #[test]
    fn recognises_chapters_conservatively() {
        for yes in ["Chapter 1", "CHAPTER TWENTY-ONE", "Chapter 3: The Road", "Part II", "BOOK ONE", "Prologue", "Epilogue: After", "Chapitre premier", "Chapter 12.", "Глава 5"] {
            assert!(heading_level(yes).is_some(), "{yes}");
        }
        for no in ["Part of the problem was the rain.", "Chapter and verse, he said,", "Book it now", "The chapter 1", "Introduction to the house was brief and he left the room."] {
            assert!(heading_level(no).is_none(), "{no}");
        }
        assert_eq!(heading_level("PART ONE"), Some(1));
        assert_eq!(heading_level("Chapter 7"), Some(2));
    }

    #[test]
    fn finds_paragraphs_in_each_shape() {
        let blocks = "CHAPTER ONE\n\nIt was a dark\nand stormy night; the rain\nfell in torrents.\n\nExcept at occasional inter-\nvals, when it was checked.\n";
        let p: Vec<String> = paragraphs(blocks).into_iter().flatten().collect();
        assert_eq!(p, ["CHAPTER ONE", "It was a dark and stormy night; the rain fell in torrents.", "Except at occasional inter-vals, when it was checked."]);

        let indented = "Chapter 1\n    It was a dark\nand stormy night.\n    The rain fell\nin torrents.\nChapter 2\n    Next.\n";
        let p: Vec<String> = paragraphs(indented).into_iter().flatten().collect();
        assert_eq!(p, ["Chapter 1", "It was a dark and stormy night.", "The rain fell in torrents.", "Chapter 2", "Next."]);

        let lines = "One line is one paragraph here.\nAnother one.\n\u{c}After a page break.";
        let p = paragraphs(lines);
        assert_eq!(p, [Some("One line is one paragraph here.".into()), Some("Another one.".into()), None, Some("After a page break.".into())]);
    }

    #[test]
    fn makes_a_book_without_losing_a_word() {
        let mut text = String::from("THE BOOK\n\n");
        for c in 1..=3 {
            text.push_str(&format!("Chapter {c}\n\n"));
            for _ in 0..30 {
                text.push_str("Tom & Jerry <ran> far,\nvery far away from home.\n\n");
            }
            text.push_str("* * *\n\n");
        }
        let (cp1252, _, _) = encoding_rs::WINDOWS_1252.encode("Café crème — fin.");
        let mut bytes = text.clone().into_bytes();
        bytes.extend_from_slice(&cp1252);
        let mut book = Book::default();
        book.meta.title = "T".into();
        from_text(&mut book, &text_of_bytes(&bytes));
        check_book(&book);
        assert_eq!(book.toc.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["Chapter 1", "Chapter 2", "Chapter 3"]);
        assert_eq!(book.spine.len(), 3);
        let mut expected = words(&text);
        expected.extend(words("Café crème — fin."));
        assert_eq!(words(&book.plain_text()), expected);

        let utf16: Vec<u8> = "Hello wörld".encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
        assert_eq!(text_of_bytes(&utf16), "Hello wörld");
    }
}
