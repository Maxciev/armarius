//! What KOReader remembers of the books read with it.
//!
//! KOReader is a free reading program people install beside a reader's own (on a Kobo, a Kindle,
//! a PocketBook, a Boox…). It writes nothing into the reader's database: for every book opened it
//! keeps a small file of its own, a Lua table (`metadata.epub.lua`), in a folder named after the
//! book (`Mort.sdr`, next to `Mort.epub`), or, when the user chose so in KOReader's settings, in
//! KOReader's own folder (`koreader/docsettings/…` by the book's path, `koreader/hashdocsettings/…`
//! by a checksum of the file). That file says how far the book was read, its status (reading,
//! finished, set aside), the stars given, and the highlights and notes.
//!
//! These files are only read, never written. The book a file speaks of is the one next to it,
//! else the one at the path KOReader wrote in it (`doc_path`, as the reader's system names it:
//! `/mnt/onboard/…` on a Kobo, `/mnt/us/…` on a Kindle, `/mnt/ext1/…` on a PocketBook).

use super::shelf::ReadState;
use super::store::Store;
use crate::folder::card;
use serde_json::Value;
use std::collections::BTreeMap;

/// Folders never looked into: the reader's own pictures and lists, and the systems' own.
const SKIPPED: [&str; 7] = [".kobo", ".kobo-images", "$RECYCLE.BIN", "System Volume Information", ".Trashes", ".Spotlight-V100", ".fseventsd"];
/// On an MTP device (an Android reader or phone, a recent Kindle), where each folder is a trip
/// over USB: also the folders of pictures, music and apps, and the Kindle's own.
const SKIPPED_MTP: [&str; 13] = ["Android", "DCIM", "Pictures", "Movies", "Music", "Podcasts", "Ringtones", "Alarms", "Notifications", "Recordings", "Audiobooks", ".trash-storage", "system"];
const MAX_DEPTH: usize = 12;
const MAX_DEPTH_MTP: usize = 6;
/// A file bigger than this is not KOReader's (its notes on a long book are a few hundred KB).
const MAX_SIZE: u64 = 16 << 20;

/// What KOReader says of one book of the reader.
#[derive(Clone, Debug, PartialEq)]
pub struct Sidecar {
    /// The book's path on the reader, relative to its root, with `/`.
    pub path: String,
    /// Title, authors and series as KOReader read them in the book's file.
    pub title: String,
    pub authors: Vec<String>,
    pub series: Option<(String, Option<f64>)>,
    pub read: Option<ReadState>,
    /// Stars given in KOReader, 1 to 5.
    pub rating: Option<u8>,
}

/// Every book of the reader KOReader has notes on. When two of its files speak of the same book
/// (one next to the book, an older one in its own folder), the one written last is taken.
pub fn sidecars(store: &Store) -> Vec<Sidecar> {
    let mut files = Vec::new();
    find(store, "", 0, &mut files);
    let mut read: Vec<(Option<i64>, Sidecar)> = files.iter().filter_map(|found| Some((found.modified, sidecar(store, found)?))).collect();
    read.sort_by_key(|(when, _)| *when);
    let mut by_path: BTreeMap<String, Sidecar> = BTreeMap::new();
    for (_, side) in read {
        by_path.insert(side.path.to_lowercase(), side);
    }
    by_path.into_values().collect()
}

/// One of KOReader's files: its `.sdr` folder and itself, from the reader's root, with `/`.
struct Found {
    sdr: String,
    file: String,
    size: u64,
    modified: Option<i64>,
}

fn under(dir: &str, name: &str) -> String {
    if dir.is_empty() { name.to_string() } else { format!("{dir}/{name}") }
}

/// The `metadata.*.lua` files under `dir`.
fn find(store: &Store, dir: &str, depth: usize, out: &mut Vec<Found>) {
    let mtp = store.disk().is_none();
    // (a link is not listed: it could lead out of the reader, or round in circles)
    for entry in store.list(dir).into_iter().filter(|e| e.is_dir) {
        let path = under(dir, &entry.name);
        if entry.name.ends_with(".sdr") {
            for file in store.list(&path) {
                // (`metadata.epub.lua.old` is KOReader's previous copy)
                if !file.is_dir && file.name.starts_with("metadata.") && file.name.ends_with(".lua") {
                    out.push(Found { sdr: path.clone(), file: under(&path, &file.name), size: file.size, modified: file.modified });
                }
            }
        } else if depth < if mtp { MAX_DEPTH_MTP } else { MAX_DEPTH }
            && !SKIPPED.iter().any(|s| s.eq_ignore_ascii_case(&entry.name))
            && !(mtp && depth == 0 && SKIPPED_MTP.iter().any(|s| s.eq_ignore_ascii_case(&entry.name)))
        {
            find(store, &path, depth + 1, out);
        }
    }
}

/// The book next to its `.sdr` folder: `Mort.sdr/metadata.epub.lua` speaks of `Mort.epub`.
fn beside(store: &Store, sdr: &str, extension: &str) -> Option<String> {
    let (folder, name) = sdr.rsplit_once('/').unwrap_or(("", sdr));
    let stem = name.strip_suffix(".sdr")?;
    let book = under(folder, &format!("{stem}.{extension}"));
    store.is_file(&book).then_some(book)
}

/// The book at the path KOReader wrote, as the reader's system names it: the longest end of that
/// path that is a file of this reader (`/mnt/onboard/Books/Mort.epub` → `Books/Mort.epub`).
fn at_doc_path(store: &Store, doc_path: &str) -> Option<String> {
    let parts: Vec<&str> = doc_path.split(['/', '\\']).filter(|p| !p.is_empty() && *p != "." && *p != "..").collect();
    (0..parts.len()).find_map(|from| {
        let book = parts[from..].join("/");
        store.is_file(&book).then_some(book)
    })
}

fn text(value: &Value) -> Option<String> {
    value.as_str().map(str::trim).filter(|t| !t.is_empty()).map(str::to_string)
}

fn number(value: &Value) -> Option<f64> {
    value.as_f64().or_else(|| value.as_str().and_then(|s| s.trim().parse().ok()))
}

/// "Discworld #4" as some versions of KOReader give a series → the name and its number.
fn series_of(props: &Value) -> Option<(String, Option<f64>)> {
    let name = text(&props["series"])?;
    let index = number(&props["series_index"]);
    if index.is_none()
        && let Some((series, n)) = name.rsplit_once(" #")
        && let Ok(n) = n.trim().parse::<f64>()
    {
        return Some((series.trim().to_string(), Some(n)));
    }
    Some((name, index))
}

/// What one of KOReader's files says, and the book it speaks of.
fn sidecar(store: &Store, found: &Found) -> Option<Sidecar> {
    if found.size > MAX_SIZE {
        return None;
    }
    let table = lua::parse(&store.read(&found.file)?)?;
    let extension = found.file.rsplit('/').next()?.strip_prefix("metadata.")?.strip_suffix(".lua")?;
    let path = beside(store, &found.sdr, extension).or_else(|| at_doc_path(store, table["doc_path"].as_str()?))?;

    let props = &table["doc_props"];
    let stem = path.rsplit('/').next().unwrap_or(&path);
    let stem = stem.rsplit_once('.').map_or(stem, |(s, _)| s);
    let title = text(&props["title"]).unwrap_or_else(|| stem.to_string());
    // several authors are written one per line
    let authors: Vec<String> = text(&props["authors"]).map(|a| a.lines().map(str::trim).filter(|a| !a.is_empty()).map(str::to_string).collect()).unwrap_or_default();

    let summary = &table["summary"];
    let percent = number(&table["percent_finished"]).filter(|p| p.is_finite()).map(|p| (p * 100.0).round().clamp(0.0, 100.0) as u8);
    // the file is written each time the book is closed: when it was last read
    let last_read = found.modified.map(card::iso);
    // the day it was said finished (noon, so that no time zone moves it to another day)
    let finished = text(&summary["modified"])
        .filter(|d| d.len() == 10 && d.as_bytes()[4] == b'-' && d.as_bytes()[7] == b'-' && d.bytes().filter(u8::is_ascii_digit).count() == 8)
        .map(|d| format!("{d}T12:00:00Z"));
    let read = match summary["status"].as_str().unwrap_or("") {
        "complete" => Some(ReadState { status: "read", percent: Some(100), date: finished.or(last_read) }),
        "reading" => Some(ReadState { status: "reading", percent, date: last_read }),
        // (set aside; dated by the file, written as the book was closed: the day alone would come
        // before the hours it was read that day)
        "abandoned" | "on hold" => Some(ReadState { status: "aside", percent, date: last_read.or(finished) }),
        // to be read: the shelf "To read" is the user's own
        "tbr" => None,
        // opened, and no status given: being read once a page was turned
        _ => percent.filter(|p| *p > 0).map(|p| ReadState { status: "reading", percent: Some(p), date: last_read }),
    };
    let rating = number(&summary["rating"]).filter(|r| (1.0..=5.0).contains(r)).map(|r| r.round() as u8);
    Some(Sidecar { path, title, authors, series: series_of(props), read, rating })
}

/// Reading the Lua tables KOReader writes (`return { ["key"] = value, … }`) into JSON values: a
/// table of the keys 1 to n becomes an array, any other an object (number keys as text). Only
/// what a table literal can hold is read: strings, numbers, true, false, nil, tables. A name that
/// is not one of those (`math.huge`) is read as nothing.
pub mod lua {
    use serde_json::{Map, Number, Value};

    /// Tables inside tables, at most: deeper is not a file of KOReader's.
    const MAX_DEPTH: usize = 64;

    pub fn parse(bytes: &[u8]) -> Option<Value> {
        let mut p = Parser { s: bytes, i: 0, depth: 0 };
        // (a byte order mark, as some editors leave)
        if p.s.starts_with(b"\xEF\xBB\xBF") {
            p.i = 3;
        }
        p.space();
        p.word("return");
        let value = p.value()?;
        p.space();
        (p.i == p.s.len()).then_some(value)
    }

    struct Parser<'a> {
        s: &'a [u8],
        i: usize,
        depth: usize,
    }

    enum Key {
        Int(i64),
        Text(String),
    }

    fn is_name_start(c: u8) -> bool {
        c.is_ascii_alphabetic() || c == b'_'
    }

    fn is_name(c: u8) -> bool {
        c.is_ascii_alphanumeric() || c == b'_'
    }

    impl Parser<'_> {
        fn peek(&self) -> Option<u8> {
            self.s.get(self.i).copied()
        }

        fn at(&self, j: usize) -> Option<u8> {
            self.s.get(self.i + j).copied()
        }

        /// Spaces and comments.
        fn space(&mut self) {
            loop {
                while self.peek().is_some_and(|c| c.is_ascii_whitespace()) {
                    self.i += 1;
                }
                if self.s[self.i..].starts_with(b"--") {
                    self.i += 2;
                    if let Some(level) = self.long_open() {
                        let _ = self.long_body(level);
                    } else {
                        while !matches!(self.peek(), None | Some(b'\n')) {
                            self.i += 1;
                        }
                    }
                } else {
                    return;
                }
            }
        }

        /// The word `w`, alone (not the start of a longer name).
        fn word(&mut self, w: &str) -> bool {
            let found = self.s[self.i..].starts_with(w.as_bytes()) && !self.at(w.len()).is_some_and(is_name);
            if found {
                self.i += w.len();
                self.space();
            }
            found
        }

        fn name(&mut self) -> String {
            let start = self.i;
            while self.peek().is_some_and(is_name) {
                self.i += 1;
            }
            String::from_utf8_lossy(&self.s[start..self.i]).into_owned()
        }

        /// `[[` or `[==[` here: how many `=`, and moves past it.
        fn long_open(&mut self) -> Option<usize> {
            if self.peek() != Some(b'[') {
                return None;
            }
            let mut level = 0;
            while self.at(1 + level) == Some(b'=') {
                level += 1;
            }
            (self.at(1 + level) == Some(b'[')).then(|| {
                self.i += level + 2;
                level
            })
        }

        /// What follows a long bracket, up to its closing one.
        fn long_body(&mut self, level: usize) -> Option<Vec<u8>> {
            let close = [b"]".as_slice(), &vec![b'='; level], b"]"].concat();
            let rest = &self.s[self.i..];
            let end = rest.windows(close.len()).position(|w| w == close.as_slice());
            let Some(end) = end else {
                self.i = self.s.len();
                return None;
            };
            let mut body = &rest[..end];
            // a first line break is not part of the text
            if body.starts_with(b"\r\n") {
                body = &body[2..];
            } else if body.starts_with(b"\n") {
                body = &body[1..];
            }
            let body = body.to_vec();
            self.i += end + close.len();
            Some(body)
        }

        fn value(&mut self) -> Option<Value> {
            self.space();
            let value = match self.peek()? {
                b'{' => self.table()?,
                b'"' | b'\'' => Value::String(self.string()?),
                b'[' => {
                    let level = self.long_open()?;
                    Value::String(String::from_utf8_lossy(&self.long_body(level)?).into_owned())
                }
                b'-' | b'.' | b'0'..=b'9' => self.number()?,
                c if is_name_start(c) => match self.name().as_str() {
                    "true" => Value::Bool(true),
                    "false" => Value::Bool(false),
                    // nil, or a name such as math.huge
                    _ => {
                        while self.peek() == Some(b'.') && self.at(1).is_some_and(is_name_start) {
                            self.i += 1;
                            self.name();
                        }
                        Value::Null
                    }
                },
                _ => return None,
            };
            self.space();
            Some(value)
        }

        fn number(&mut self) -> Option<Value> {
            let negative = self.peek() == Some(b'-');
            if negative {
                self.i += 1;
                self.space();
                // -math.huge
                if self.peek().is_some_and(is_name_start) {
                    return self.value().map(|_| Value::Null);
                }
            }
            let sign = if negative { -1.0 } else { 1.0 };
            if self.peek() == Some(b'0') && matches!(self.at(1), Some(b'x' | b'X')) {
                self.i += 2;
                let start = self.i;
                while self.peek().is_some_and(|c| c.is_ascii_hexdigit()) {
                    self.i += 1;
                }
                let digits = std::str::from_utf8(&self.s[start..self.i]).ok()?;
                let n = i64::from_str_radix(digits, 16).ok()?;
                return Some(Value::Number(Number::from(if negative { -n } else { n })));
            }
            let start = self.i;
            while self.peek().is_some_and(|c| c.is_ascii_digit() || c == b'.') {
                self.i += 1;
            }
            if matches!(self.peek(), Some(b'e' | b'E')) {
                self.i += 1;
                if matches!(self.peek(), Some(b'+' | b'-')) {
                    self.i += 1;
                }
                while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                    self.i += 1;
                }
            }
            let digits = std::str::from_utf8(&self.s[start..self.i]).ok()?;
            if !digits.contains(['.', 'e', 'E'])
                && let Ok(n) = digits.parse::<i64>()
            {
                return Some(Value::Number(Number::from(if negative { -n } else { n })));
            }
            let n: f64 = digits.parse().ok()?;
            Some(Number::from_f64(sign * n).map_or(Value::Null, Value::Number))
        }

        fn string(&mut self) -> Option<String> {
            let quote = self.peek()?;
            self.i += 1;
            let mut out = Vec::new();
            loop {
                let c = self.peek()?;
                self.i += 1;
                match c {
                    _ if c == quote => break,
                    // a line break must be escaped inside quotes
                    b'\n' => return None,
                    b'\\' => {
                        let e = self.peek()?;
                        self.i += 1;
                        match e {
                            b'n' => out.push(b'\n'),
                            b't' => out.push(b'\t'),
                            b'r' => out.push(b'\r'),
                            b'a' => out.push(7),
                            b'b' => out.push(8),
                            b'f' => out.push(12),
                            b'v' => out.push(11),
                            b'\\' | b'"' | b'\'' => out.push(e),
                            // `\` then a line break (as KOReader writes one): a line break
                            b'\n' | b'\r' => {
                                out.push(b'\n');
                                if matches!((e, self.peek()), (b'\n', Some(b'\r')) | (b'\r', Some(b'\n'))) {
                                    self.i += 1;
                                }
                            }
                            b'x' => {
                                let hex = std::str::from_utf8(self.s.get(self.i..self.i + 2)?).ok()?;
                                out.push(u8::from_str_radix(hex, 16).ok()?);
                                self.i += 2;
                            }
                            b'z' => {
                                while self.peek().is_some_and(|c| c.is_ascii_whitespace()) {
                                    self.i += 1;
                                }
                            }
                            b'u' => {
                                if self.peek() != Some(b'{') {
                                    return None;
                                }
                                let end = self.s[self.i..].iter().position(|&c| c == b'}')?;
                                let hex = std::str::from_utf8(&self.s[self.i + 1..self.i + end]).ok()?;
                                let c = char::from_u32(u32::from_str_radix(hex, 16).ok()?)?;
                                out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
                                self.i += end + 1;
                            }
                            b'0'..=b'9' => {
                                let mut n = u32::from(e - b'0');
                                for _ in 0..2 {
                                    match self.peek() {
                                        Some(d @ b'0'..=b'9') => {
                                            n = n * 10 + u32::from(d - b'0');
                                            self.i += 1;
                                        }
                                        _ => break,
                                    }
                                }
                                out.push(u8::try_from(n).ok()?);
                            }
                            _ => return None,
                        }
                    }
                    _ => out.push(c),
                }
            }
            Some(String::from_utf8_lossy(&out).into_owned())
        }

        fn table(&mut self) -> Option<Value> {
            self.depth += 1;
            if self.depth > MAX_DEPTH {
                return None;
            }
            self.i += 1;
            let mut fields: Vec<(Key, Value)> = Vec::new();
            let mut next = 1;
            loop {
                self.space();
                match self.peek()? {
                    b'}' => {
                        self.i += 1;
                        break;
                    }
                    // `[key] = value` (and not a `[[long string]]` given as a value)
                    b'[' if !matches!(self.at(1), Some(b'[' | b'=')) => {
                        self.i += 1;
                        let key = match self.value()? {
                            Value::String(s) => Key::Text(s),
                            Value::Number(n) if n.as_i64().is_some() => Key::Int(n.as_i64().unwrap_or_default()),
                            Value::Number(n) => Key::Text(n.to_string()),
                            _ => return None,
                        };
                        if self.peek() != Some(b']') {
                            return None;
                        }
                        self.i += 1;
                        self.space();
                        if self.peek() != Some(b'=') {
                            return None;
                        }
                        self.i += 1;
                        let value = self.value()?;
                        fields.push((key, value));
                    }
                    c if is_name_start(c) => {
                        let start = self.i;
                        let name = self.name();
                        self.space();
                        if self.peek() == Some(b'=') && self.at(1) != Some(b'=') {
                            self.i += 1;
                            let value = self.value()?;
                            fields.push((Key::Text(name), value));
                        } else {
                            self.i = start;
                            let value = self.value()?;
                            fields.push((Key::Int(next), value));
                            next += 1;
                        }
                    }
                    _ => {
                        let value = self.value()?;
                        fields.push((Key::Int(next), value));
                        next += 1;
                    }
                }
                self.space();
                match self.peek()? {
                    b',' | b';' => self.i += 1,
                    b'}' => {}
                    _ => return None,
                }
            }
            self.depth -= 1;
            Some(into_value(fields))
        }
    }

    fn into_value(fields: Vec<(Key, Value)>) -> Value {
        let n = fields.len() as i64;
        let mut seen = vec![false; fields.len()];
        let is_array = !fields.is_empty()
            && fields.iter().all(|(key, _)| match key {
                Key::Int(k) if (1..=n).contains(k) && !seen[(*k - 1) as usize] => {
                    seen[(*k - 1) as usize] = true;
                    true
                }
                _ => false,
            });
        if is_array {
            let mut items: Vec<(i64, Value)> = fields.into_iter().map(|(key, value)| (if let Key::Int(k) = key { k } else { 0 }, value)).collect();
            items.sort_by_key(|(k, _)| *k);
            return Value::Array(items.into_iter().map(|(_, v)| v).collect());
        }
        let mut map = Map::new();
        for (key, value) in fields {
            let key = match key {
                Key::Int(k) => k.to_string(),
                Key::Text(t) => t,
            };
            map.insert(key, value);
        }
        Value::Object(map)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;

    /// A file as KOReader 2025 writes one (its `dump`): sorted keys, `%q` strings, a line break
    /// in a string written as `\` and a line break.
    pub const MORT: &str = r#"-- we can read Lua syntax here!
return {
    ["annotations"] = {
        [1] = {
            ["chapter"] = "Chapter 1",
            ["datetime"] = "2026-11-02 21:14:03",
            ["note"] = "Death's \"apprentice\"\
second line",
            ["page"] = "/body/DocFragment[3]/body/p[2]/text().0",
            ["pos0"] = "/body/DocFragment[3]/body/p[2]/text().0",
            ["text"] = "THIS IS A TALE",
        },
    },
    ["cre_dom_version"] = 20240114,
    ["doc_pages"] = 312,
    ["doc_path"] = "/mnt/onboard/Books/Mort.epub",
    ["doc_props"] = {
        ["authors"] = "Terry Pratchett\
Josh Kirby",
        ["description"] = "<p>Death takes an apprentice.</p>",
        ["language"] = "en",
        ["series"] = "Discworld",
        ["series_index"] = 4,
        ["title"] = "Mort",
    },
    ["last_xpointer"] = "/body/DocFragment[40]/body/p[12]/text().3",
    ["percent_finished"] = 1,
    ["stats"] = {
        ["highlights"] = 1,
        ["notes"] = 1,
        ["pages"] = 312,
        ["performance_in_pages"] = {},
    },
    ["summary"] = {
        ["modified"] = "2026-11-20",
        ["rating"] = 4,
        ["status"] = "complete",
    },
}
"#;

    #[test]
    fn reads_the_lua_tables_koreader_writes() {
        let v = lua::parse(MORT.as_bytes()).unwrap();
        assert_eq!(v["doc_props"]["authors"], "Terry Pratchett\nJosh Kirby");
        assert_eq!(v["annotations"][0]["note"], "Death's \"apprentice\"\nsecond line");
        assert_eq!(v["annotations"][0]["page"], "/body/DocFragment[3]/body/p[2]/text().0");
        assert_eq!((v["percent_finished"].as_f64(), v["doc_props"]["series_index"].as_i64()), (Some(1.0), Some(4)));
        assert_eq!(v["stats"]["performance_in_pages"], serde_json::json!({}));

        // what Lua allows besides: names as keys, positional values, other quotes and escapes,
        // long strings, comments of all kinds, numbers of all kinds
        let v = lua::parse(
            br#"return { a = 1, 'two', [3] = -2.5e1, ["x"] = 0x1F, s = '\65\u{E9}\x21\z
                   end', long = [==[
line ]] still]==], --[[ a comment
 on two lines ]] t = true, f = false, n = nil, h = math.huge, m = -math.huge; [2.5] = "half" }"#,
        )
        .unwrap();
        assert_eq!(v["a"], 1);
        assert_eq!(v["1"], "two");
        assert_eq!(v["3"].as_f64(), Some(-25.0));
        assert_eq!(v["x"], 31);
        assert_eq!(v["s"], "Aé!end");
        assert_eq!(v["long"], "line ]] still");
        assert_eq!((v["t"].as_bool(), v["f"].as_bool()), (Some(true), Some(false)));
        assert!(v["n"].is_null() && v["h"].is_null() && v["m"].is_null());
        assert_eq!(v["2.5"], "half");
        assert_eq!(lua::parse(b"return { 'a', 'b', [3] = 'c' }").unwrap(), serde_json::json!(["a", "b", "c"]));
        assert_eq!(lua::parse(b"return { [2] = 'b', [1] = 'a' }").unwrap(), serde_json::json!(["a", "b"]));
        assert_eq!(lua::parse("\u{FEFF}return {}".as_bytes()).unwrap(), serde_json::json!({}));

        // not a table KOReader wrote: nothing, never a panic
        for bad in [
            &b"return { ["[..],
            b"return { a = 'unfinished }",
            b"return { a = 1 } trailing",
            b"os.execute('x')",
            b"return { a = \"line\nbreak\" }",
            b"",
            b"return { ['a'] 1 }",
            b"return { a = '\\q' }",
        ] {
            assert_eq!(lua::parse(bad), None, "{}", String::from_utf8_lossy(bad));
        }
        let deep = format!("return {}{}", "{".repeat(200), "}".repeat(200));
        assert_eq!(lua::parse(deep.as_bytes()), None);
    }

    fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    #[test]
    fn finds_what_was_read_wherever_koreader_keeps_it() {
        let root = std::env::temp_dir().join(format!("armarius-koreader-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        // next to the book (KOReader's default)
        write(&root.join("Books/Mort.epub"), "a book");
        write(&root.join("Books/Mort.sdr/metadata.epub.lua"), MORT);
        write(&root.join("Books/Mort.sdr/metadata.epub.lua.old"), "return { [\"summary\"] = { [\"status\"] = \"reading\" } }");
        // in KOReader's own folder, by the book's path on the reader (a Kobo's, here)
        write(&root.join("Pratchett/Sourcery.kepub.epub"), "a book");
        write(
            &root.join(".adds/koreader/docsettings/mnt/onboard/Pratchett/Sourcery.kepub.sdr/metadata.epub.lua"),
            "return {\n    [\"doc_path\"] = \"/mnt/onboard/Pratchett/Sourcery.kepub.epub\",\n    [\"doc_props\"] = { [\"authors\"] = \"Terry Pratchett\", [\"title\"] = \"Sourcery\", [\"series\"] = \"Discworld #5\" },\n    [\"percent_finished\"] = 0.4237,\n}\n",
        );
        // by a checksum of the file (a Kindle's path): found by the end of the path
        write(&root.join("documents/Eric.azw3"), "a book");
        write(
            &root.join("koreader/hashdocsettings/3f/3f0c9e6b1d2a4c5e8f7a6b5c4d3e2f1a.sdr/metadata.azw3.lua"),
            "return { [\"doc_path\"] = \"/mnt/us/documents/Eric.azw3\", [\"summary\"] = { [\"status\"] = \"reading\", [\"rating\"] = 9 }, [\"percent_finished\"] = 0.05 }",
        );
        // set aside; opened but never begun; a book since removed; a file that is not KOReader's
        write(&root.join("Books/Dull.pdf"), "a book");
        write(&root.join("Books/Dull.sdr/metadata.pdf.lua"), "return { [\"summary\"] = { [\"status\"] = \"abandoned\" }, [\"percent_finished\"] = 0.3 }");
        write(&root.join("Books/Unread.epub"), "a book");
        write(&root.join("Books/Unread.sdr/metadata.epub.lua"), "return { [\"percent_finished\"] = 0 }");
        write(&root.join("Books/Gone.sdr/metadata.epub.lua"), "return { [\"doc_path\"] = \"/mnt/onboard/Books/Gone.epub\", [\"percent_finished\"] = 0.5 }");
        write(&root.join("Books/Odd.epub"), "a book");
        write(&root.join("Books/Odd.sdr/metadata.epub.lua"), "print('hello')");
        // inside the Kobo's own folders: never looked at
        write(&root.join(".kobo/Hidden.sdr/metadata.epub.lua"), MORT);

        let found = sidecars(&Store::Disk(root.clone()));
        let paths: Vec<&str> = found.iter().map(|s| s.path.as_str()).collect();
        assert_eq!(paths, vec!["Books/Dull.pdf", "Books/Mort.epub", "Books/Unread.epub", "documents/Eric.azw3", "Pratchett/Sourcery.kepub.epub"]);

        let mort = &found[1];
        assert_eq!(
            (mort.title.as_str(), &mort.authors, &mort.series, mort.rating),
            ("Mort", &vec!["Terry Pratchett".to_string(), "Josh Kirby".to_string()], &Some(("Discworld".to_string(), Some(4.0))), Some(4))
        );
        assert_eq!(mort.read, Some(ReadState { status: "read", percent: Some(100), date: Some("2026-11-20T12:00:00Z".into()) }));

        let sourcery = &found[4];
        assert_eq!((&sourcery.series, sourcery.read.as_ref().map(|r| (r.status, r.percent))), (&Some(("Discworld".to_string(), Some(5.0))), Some(("reading", Some(42)))));
        // the date is when KOReader last wrote the file
        assert!(sourcery.read.as_ref().unwrap().date.as_ref().is_some_and(|d| d.len() == 20 && d.ends_with('Z')));

        let eric = &found[3];
        // no title in the file: the file's name; stars out of 1 to 5 are not stars
        assert_eq!((eric.title.as_str(), eric.read.as_ref().map(|r| (r.status, r.percent)), eric.rating), ("Eric", Some(("reading", Some(5))), None));
        // set aside there: dated by the file, which KOReader writes as the book is closed
        assert_eq!((found[0].read.as_ref().map(|r| (r.status, r.percent, r.date.is_some())), found[2].read.as_ref()), (Some(("aside", Some(30), true)), None));
        let _ = fs::remove_dir_all(&root);
    }
}
