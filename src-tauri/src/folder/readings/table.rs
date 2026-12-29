//! A file of readings as a table: its text, its rows, and what its cells say (an ISBN, a day, stars).

use crate::folder::days;
use crate::titles::norm;

/// The rows of the file under the names of its columns, as compared.
pub struct Table {
    names: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

impl Table {
    pub fn read(bytes: &[u8]) -> Table {
        let text = text_of(bytes);
        let head = text.lines().next().unwrap_or("");
        let separator = if head.matches(';').count() >= head.matches(',').count() { ';' } else { ',' };
        let mut rows = rows(&text, separator);
        let names = if rows.is_empty() { Vec::new() } else { rows.remove(0).iter().map(|name| norm(name)).collect() };
        Table { names, rows }
    }

    pub fn column(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|n| n == name)
    }
}

/// What a row has in this column, its spaces made one; nothing for a column that is not there.
pub fn cell(row: &[String], at: Option<usize>) -> String {
    at.and_then(|at| row.get(at)).map(|field| field.split_whitespace().collect::<Vec<_>>().join(" ")).unwrap_or_default()
}

/// The names of a list ("one, two"), without the empty ones.
pub fn names(text: &str) -> impl Iterator<Item = &str> {
    text.split(',').map(str::trim).filter(|name| !name.is_empty())
}

/// The stars of a cell, out of five; None for none ("0").
pub fn stars(text: &str) -> Option<f64> {
    text.replace(',', ".").parse::<f64>().ok().filter(|n| *n > 0.0 && *n <= 5.0)
}

/// A day written `2026/03/14`, or `2026-03-14` once a spreadsheet saved the file; None for what is
/// no whole day (StoryGraph's members may give the month alone).
pub fn day(text: &str) -> Option<String> {
    let text = text.split_whitespace().next()?;
    let mut parts = text.split(if text.contains('/') { '/' } else { '-' }).map(|part| part.parse::<u32>().ok());
    let (Some(Some(year)), Some(Some(month)), Some(Some(day)), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else { return None };
    Some(format!("{year:04}-{month:02}-{day:02}")).filter(|day| days::is_day(day))
}

/// The file's text: UTF-8 when it is, else the Windows code page (Babelio's).
fn text_of(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => encoding_rs::WINDOWS_1252.decode_without_bom_handling(bytes).0.into_owned(),
    }
}

/// The rows of the file. A quote ends its field only before a separator or the line's end: one
/// left alone inside a title is a part of it.
fn rows(text: &str, separator: char) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut field) = (Vec::new(), Vec::new(), String::new());
    // `alone`: a quote was found by itself inside this field, so whoever wrote it doubles none
    let (mut quoted, mut alone) = (false, false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c != '"' {
                field.push(c);
            } else if chars.peek() == Some(&'"') && !alone {
                chars.next();
                field.push('"');
            } else if chars.peek().is_none_or(|next| *next == separator || matches!(next, '\r' | '\n')) {
                quoted = false;
            } else {
                alone = true;
                field.push('"');
            }
        } else if c == '"' && field.is_empty() {
            (quoted, alone) = (true, false);
        } else if c == separator {
            row.push(std::mem::take(&mut field));
        } else if c == '\n' {
            row.push(std::mem::take(&mut field));
            rows.push(std::mem::take(&mut row));
        } else if c != '\r' {
            field.push(c);
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows.retain(|row| row.iter().any(|field| !field.trim().is_empty()));
    rows
}

/// The ISBN as thirteen digits; None when it is none. Goodreads writes `="9780552131063"`, for a
/// spreadsheet to keep it as text; StoryGraph a name of its own for a book that has none.
pub fn isbn(text: &str) -> Option<String> {
    let text = text.trim_matches(['=', '"', ' ']);
    if !text.chars().all(|c| c.is_ascii_digit() || matches!(c, 'x' | 'X' | '-' | ' ')) {
        return None;
    }
    let kept: String = text.chars().filter(|c| !matches!(c, '-' | ' ')).collect();
    match kept.len() {
        13 if kept.bytes().all(|b| b.is_ascii_digit()) => Some(kept),
        10 if kept.bytes().take(9).all(|b| b.is_ascii_digit()) => {
            let head = format!("978{}", &kept[..9]);
            let sum: u32 = head.bytes().enumerate().map(|(at, b)| u32::from(b - b'0') * if at % 2 == 0 { 1 } else { 3 }).sum();
            Some(format!("{head}{}", (10 - sum % 10) % 10))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_an_isbn_however_it_is_written() {
        assert_eq!(isbn("2-266-08068-7").as_deref(), Some("9782266080682"));
        assert_eq!(isbn("=\"9780552131063\"").as_deref(), Some("9780552131063"));
        // (nothing, too short, and StoryGraph's own name of a book, whose figures alone would make one)
        for none in ["", "=\"\"", "12345", "6f2b8c1d-9a73-4e05-8b64-1c0d9e7f3a52", "97805a52131063"] {
            assert_eq!(isbn(none), None, "{none}");
        }
    }

    #[test]
    fn reads_whole_days_only() {
        for (text, expected) in [("2020/10/25", Some("2020-10-25")), ("2020-10-25", Some("2020-10-25")), ("2020/1/5", Some("2020-01-05"))] {
            assert_eq!(day(text).as_deref(), expected, "{text}");
        }
        for none in ["", "2024/11", "2024", "25/10/2020", "2023/02/30", "yesterday", "2024/11/23/1"] {
            assert_eq!(day(none), None, "{none}");
        }
    }
}
