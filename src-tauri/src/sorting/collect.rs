//! Collecting what the sources say about a book: ISFDB, Apple Books, Open Library, Google Books,
//! Wikipedia, Hardcover, the BnF (books in French) and the book's own file.
//!
//! The book's language is read first (its text, else its file, else its card) and decides where
//! to look: Apple's store of that language, Google Books and Open Library editions in it, the
//! national catalogue (the BnF for French). Sources in English (ISFDB, Wikipedia, Hardcover) are
//! asked about a translated book under its original title. For a book in English nothing changes.
//!
//! Port of the reference script `calibre-librarian/collect.py`, with its matching rules kept as
//! they are (same title, same author, same volume number…), so that the two can be compared book
//! by book (`examples/collect_check.rs`). The result has the shape of the script's candidate
//! files, which the arbitration engine reads.
//!
//! Every source is asked politely: one request at a time per service, with the pause each one
//! tolerates. A source that fails gives `{"error": …}` for that source and the book goes on.
//! Nothing here writes to the library.

use super::text::{head, norm as base_norm};
use crate::bookfile;
use crate::net::{Client, Failure, Reply, Retry, USER_AGENT};
use fancy_regex::Regex as FancyRegex;
use regex::Regex;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;
use unicode_normalization::UnicodeNormalization;

/// The services asked, each with the shortest pause between two requests it tolerates.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Service {
    Isfdb,
    Apple,
    OpenLibrary,
    OpenLibraryCovers,
    GoogleBooks,
    Wikipedia,
    Hardcover,
    AppleImages,
    GoogleImages,
    Bnf,
}

impl Service {
    fn pause(self) -> Duration {
        Duration::from_millis(match self {
            Service::Isfdb => 1200,
            Service::Apple => 3300, // the iTunes Search API tolerates about 20 calls a minute
            Service::OpenLibrary => 600,
            Service::OpenLibraryCovers => 150,
            Service::GoogleBooks => 1000,
            Service::Wikipedia => 1500, // beyond that Wikipedia answers "too many requests"
            Service::Hardcover => 1200, // announced limit: 60 requests a minute
            Service::Bnf => 1000,       // no limit published: one request a second at most
            // images come from the stores' file servers, not from their search services
            Service::AppleImages | Service::GoogleImages => 150,
        })
    }
}

/// Two more tries after a failure, as the script does, 2 then 5 seconds later. A refusal that
/// another try cannot change (a "not found") is not asked again.
const RETRY: Retry = Retry {
    after_error: 3,
    after_status: 3,
    error_wait: |attempt| Duration::from_secs(2 + 3 * (u64::from(attempt) - 1)),
    status_wait: |attempt, _| Duration::from_secs(2 + 3 * (u64::from(attempt) - 1)),
};

/// Network access shared by the collectors of a run: a face of `crate::net`, whose errors are
/// words ("HTTP 404", "cancelled").
pub struct Net {
    client: Client<Service>,
    retry: Retry,
    hardcover_token: Option<String>,
    /// Without a personal key Google Books shares one daily allowance between everybody, and
    /// mostly answers "too many requests".
    google_books_key: Option<String>,
}

impl Net {
    pub fn new(cancel: Arc<AtomicBool>, hardcover_token: Option<String>, google_books_key: Option<String>) -> Self {
        Net { client: Client::new(Duration::from_secs(30), Some(cancel)), retry: RETRY, hardcover_token, google_books_key: google_books_key.filter(|k| !k.trim().is_empty()) }
    }

    pub fn cancelled(&self) -> bool {
        self.client.cancelled()
    }

    /// Waits `length`, or less when the run is cancelled. False when it was.
    pub fn wait(&self, length: Duration) -> bool {
        self.client.wait(length)
    }

    /// Sends one GET with `retry`'s patience: the status, the body and the seconds the service
    /// asked us to wait.
    fn ask(&self, service: Service, url: &str, max_bytes: Option<u64>, retry: &Retry) -> Result<(u16, Vec<u8>, Option<u64>), String> {
        let asked = self.client.ask(service, service.pause(), retry, |agent| {
            let mut response = agent.get(url).header("User-Agent", USER_AGENT).header("Accept", "*/*").call().map_err(|e| e.to_string())?;
            let (status, retry_after) = (response.status().as_u16(), crate::net::retry_after(&response));
            let bytes = response.body_mut().with_config().limit(max_bytes.unwrap_or(64 << 20)).read_to_vec();
            // a size limit reached is what was asked for, not a failure
            let bytes = match (bytes, max_bytes) {
                (Ok(bytes), _) => bytes,
                (Err(_), Some(_)) => return Err("partial".to_string()),
                (Err(e), None) => return Err(e.to_string()),
            };
            Ok(Reply { status, retry_after, body: bytes })
        });
        match asked {
            Ok(reply) => Ok((reply.status, reply.body, reply.retry_after)),
            Err(Failure::Stopped) => Err("cancelled".into()),
            Err(Failure::Failed(e)) => Err(e),
        }
    }

    /// One GET, whatever it answers.
    fn request(&self, service: Service, url: &str) -> Result<(u16, Vec<u8>, Option<u64>), String> {
        self.ask(service, url, None, &Retry::ONCE)
    }

    /// GET with two more tries after a failure, as the script does.
    pub fn get(&self, service: Service, url: &str) -> Result<Vec<u8>, String> {
        match self.ask(service, url, None, &self.retry)? {
            (200..=299, bytes, _) => Ok(bytes),
            (status, _, _) => Err(format!("HTTP {status}")),
        }
    }

    pub fn get_json(&self, service: Service, url: &str) -> Result<Value, String> {
        serde_json::from_slice(&self.get(service, url)?).map_err(|e| e.to_string())
    }

    /// Width and height of an image on the web, reading as little of it as possible.
    pub fn image_dims(&self, service: Service, url: &str) -> Option<(u32, u32)> {
        let reply = self.client.ask(service, service.pause(), &Retry::ONCE, |agent| agent.get(url).header("User-Agent", USER_AGENT).call().map(Reply::of)).ok()?;
        if !(200..=299).contains(&reply.status) {
            return None;
        }
        let mut response = reply.body;
        // the size is in the first bytes of the file
        let mut start = Vec::new();
        let mut reader = response.body_mut().as_reader();
        let _ = std::io::Read::read_to_end(&mut std::io::Read::take(&mut reader, 262_144), &mut start);
        // (an AVIF image says its size in its header too, which the `image` crate does not read)
        let from = |bytes: &[u8]| image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?.into_dimensions().ok().or_else(|| crate::avif::size(bytes));
        if let Some(dims) = from(&start) {
            return Some(dims);
        }
        let mut rest = Vec::new();
        std::io::Read::read_to_end(&mut std::io::Read::take(&mut reader, 64 << 20), &mut rest).ok()?;
        start.extend(rest);
        from(&start)
    }

    fn wikipedia(&self, params: &[(&str, &str)]) -> Result<Value, String> {
        let query: Vec<String> = params.iter().chain([("format", "json")].iter()).map(|(k, v)| format!("{k}={}", encode(v))).collect();
        let url = format!("https://en.wikipedia.org/w/api.php?{}", query.join("&"));
        // someone is waiting in front of the window: one more try after a short wait, not minutes
        for attempt in 0..2u64 {
            match self.request(Service::Wikipedia, &url)? {
                (200..=299, bytes, _) => return serde_json::from_slice(&bytes).map_err(|e| e.to_string()),
                (429, _, retry_after) if attempt < 1 => {
                    if !self.wait(Duration::from_secs(retry_after.filter(|s| *s > 0).unwrap_or(10).min(20))) {
                        return Err("cancelled".into());
                    }
                }
                (status, _, _) => return Err(format!("HTTP {status}")),
            }
        }
        Err("HTTP 429".into())
    }

    fn hardcover(&self, query: &str, variables: Value) -> Result<Value, String> {
        let token = self.hardcover_token.as_deref().ok_or("no token")?;
        let auth = format!("Bearer {}", token.trim().trim_start_matches("Bearer ").trim());
        let body = json!({ "query": query, "variables": variables });
        let asked = self.client.ask(Service::Hardcover, Service::Hardcover.pause(), &Retry::ONCE, |agent| {
            agent.post("https://api.hardcover.app/v1/graphql").header("User-Agent", USER_AGENT).header("Authorization", &auth).send_json(&body).map(Reply::of)
        });
        let mut response = match asked {
            Ok(reply) if (200..=299).contains(&reply.status) => reply.body,
            Ok(reply) => return Err(format!("HTTP {}", reply.status)),
            Err(Failure::Stopped) => return Err("cancelled".into()),
            Err(Failure::Failed(e)) => return Err(e.to_string()),
        };
        let body: Value = response.body_mut().read_json().map_err(|e| e.to_string())?;
        if let Some(errors) = body.get("errors").filter(|e| !e.is_null()) {
            return Err(head(&errors.to_string(), 300).to_string());
        }
        Ok(body.get("data").cloned().unwrap_or(Value::Null))
    }
}

/// Percent-encoding for a query. A space is written "%20", never "+": ISFDB reads its address
/// as it is and takes "Terry+Pratchett" for a name with a plus sign.
pub(crate) fn encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(byte as char),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

pub(crate) fn query(params: &[(&str, &str)]) -> String {
    params.iter().map(|(k, v)| format!("{k}={}", encode(v))).collect::<Vec<_>>().join("&")
}

macro_rules! re {
    ($pattern:expr) => {{
        static RE: LazyLock<Regex> = LazyLock::new(|| Regex::new($pattern).expect("regex"));
        &*RE
    }};
}

// ---------------------------------------------------------------- Titles and names

/// Comparable title: lower case, no punctuation or leading article; "vs." reads "versus".
pub fn norm(text: &str) -> String {
    let lowered = text.to_lowercase().replace('’', "'").replace('&', "and");
    base_norm(&re!(r"\bvs\.?(\s)").replace_all(&lowered, "versus$1"))
}

const NUM_WORDS: [(&str, u32); 20] = [
    ("one", 1),
    ("two", 2),
    ("three", 3),
    ("four", 4),
    ("five", 5),
    ("six", 6),
    ("seven", 7),
    ("eight", 8),
    ("nine", 9),
    ("ten", 10),
    ("i", 1),
    ("ii", 2),
    ("iii", 3),
    ("iv", 4),
    ("v", 5),
    ("vi", 6),
    ("vii", 7),
    ("viii", 8),
    ("ix", 9),
    ("x", 10),
];

/// The volume number in a title: "Part 2", "Part Two", "Part II", "Book 1", "Volume Three".
pub fn part_number(text: &str) -> Option<u32> {
    let m = re!(r"(?i)\b(?:part|book|volume|vol\.?|tome|partie)\s+(\d+|[ivx]+|one|two|three|four|five|six|seven|eight|nine|ten)\b").captures(text)?;
    let word = m[1].to_lowercase();
    word.parse().ok().or_else(|| NUM_WORDS.iter().find(|(w, _)| *w == word).map(|(_, n)| *n))
}

/// A numbered volume must get neither another number nor a record without one.
pub fn same_part(ours: &str, theirs: &str) -> bool {
    part_number(ours).is_none_or(|n| part_number(theirs) == Some(n))
}

/// The titles to search for: without a number in brackets or an edition note; both halves of "A / B".
pub fn title_variants(title: &str) -> Vec<String> {
    // ("|1]": a slip of the key for "[1]", seen in real libraries)
    let t = re!(r"\s*[\[{(|]\d[\d.,; -]*\]\s*$").replace(title, "").trim().to_string();
    let t = strip_leading_number(&t);
    let cut =
        re!(r"(?i)\s*\((?:[^()]*\b(?:edition|illustrated|enhanced|anniversary|deluxe|unabridged|book|part|volume|vol)\b[^()]*|the lord of the rings[^()]*)\)?\s*$").replace(&t, "").trim().to_string();
    let t = if cut.is_empty() { t } else { cut };
    let parts: Vec<String> = re!(r"\s+/\s+").split(&t).map(str::trim).filter(|p| !p.is_empty()).map(str::to_string).collect();
    if parts.is_empty() { vec![t] } else { parts }
}

/// The titles to search for, then, for each one written after its series and number ("Troy 01 -
/// Lord of the Silver Bow", "Skyward 1 - Vers les étoiles"), the title alone: the sources know the
/// book by it, in English as in any other language.
pub fn search_titles(title: &str) -> Vec<String> {
    let mut variants = title_variants(title);
    let alone: Vec<String> = variants.iter().filter_map(|v| after_series_number(v)).collect();
    for v in alone {
        if !variants.iter().any(|known| norm(known) == norm(&v)) {
            variants.push(v);
        }
    }
    variants
}

/// "01 Lord of the Silver Bow", "1 - Mort", "#3 Title", "[02] Title" → the title without the
/// volume number written in front of it, as the files of a series are often named. A number that
/// belongs to the title stays: "1984", "2001: A Space Odyssey", "12 Rules for Life".
pub fn strip_leading_number(title: &str) -> String {
    let front = re!(r"^\s*(?:#\s*\d+(?:[.,]\d+)?\s*[-–—._)]?|[\[(]\s*\d+(?:[.,]\d+)?\s*[\])]|0\d*(?:[.,]\d+)?\s*[-–—._)]?|\d+(?:[.,]\d+)?\s*[-–—_)]|\d+\.\s)\s*[-–—]?\s*(\p{L}.*)$");
    match front.captures(title) {
        Some(m) => m[1].trim().to_string(),
        None => title.to_string(),
    }
}

pub fn strip_tags(html: &str) -> String {
    let text = re!(r"(?i)<br\s*/?>|</p>|</div>|</li>|</tr>").replace_all(html, "\n");
    let mut text = re!(r"<[^>]+>").replace_all(&text, "").into_owned();
    for (from, to) in [("&amp;", "&"), ("&nbsp;", " "), ("&#39;", "'"), ("&quot;", "\""), ("&lt;", "<"), ("&gt;", ">")] {
        text = text.replace(from, to);
    }
    text
}

/// "Skyward 1 - Vers les étoiles" → "Vers les étoiles": the title written after its series and
/// number, as many files of books in French are named.
pub fn after_series_number(title: &str) -> Option<String> {
    let m = re!(r"^(.+?)\s+\d+(?:[.,]\d+)?\s*[-–—:]\s+(\S.*)$").captures(title)?;
    Some(m[2].trim().to_string())
}

/// The part of a title before ":" , "(" or ",".
pub fn before(text: &str, stops: &[char]) -> String {
    text.split(stops).next().unwrap_or("").trim().to_string()
}

/// A person's name as comparable words: no accents, no dots ("R.R." = "r r").
pub(crate) fn person(name: &str) -> Vec<String> {
    let ascii: String = name.nfkd().filter(char::is_ascii).collect::<String>().to_lowercase();
    re!(r"[^a-z]+").split(&ascii).filter(|w| !w.is_empty()).map(str::to_string).collect()
}

/// Same family name, same first name (or initial), and the same middle initials when both have
/// some: "George Martin" (a poker book) is not "George R. R. Martin".
pub fn same_person(ours: &str, theirs: &str) -> bool {
    let (o, t) = (person(ours), person(theirs));
    if o.len() < 2 || t.len() < 2 || o.last() != t.last() || o[0].chars().next() != t[0].chars().next() {
        return false;
    }
    if o[0].len() > 1 && t[0].len() > 1 && o[0] != t[0] {
        return false;
    }
    let (mo, mt) = (&o[1..o.len() - 1], &t[1..t.len() - 1]);
    if !mo.is_empty() && mt.is_empty() {
        return false;
    }
    let initials = |words: &[String]| words.iter().filter_map(|w| w.chars().next()).collect::<Vec<_>>();
    mo.is_empty() || mt.is_empty() || initials(mo) == initials(mt)
}

fn by_author(artist: &str, authors: &[String]) -> bool {
    re!(r"\s*(?:&|,| and )\s*").split(artist).filter(|p| !p.trim().is_empty()).any(|p| authors.iter().any(|a| same_person(a, p)))
}

/// The people to search for. Several authors are sometimes written in one field ("Terry
/// Pratchett| Stephen Briggs", "A & B", "A; B", or "A, B" when each part is a full name): they are
/// told apart here, for searching only. "Pratchett, Terry" is one person, read "Terry Pratchett".
pub fn search_authors(authors: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for author in authors {
        // calibre writes a comma inside a name as "|": "Denning| Troy" is "Denning, Troy"
        let author = match author.split('|').map(str::trim).collect::<Vec<_>>().as_slice() {
            [last, first] if !first.contains(' ') && !first.is_empty() => format!("{last}, {first}"),
            _ => author.clone(),
        };
        let pieces: Vec<&str> = re!(r"\s*(?:\||;|&| and )\s*").split(&author).map(str::trim).filter(|p| !p.is_empty()).collect();
        for piece in pieces {
            let names: Vec<&str> = piece.split(',').map(str::trim).filter(|p| !p.is_empty()).collect();
            let full_names = names.len() > 1 && names.iter().all(|n| n.split_whitespace().count() >= 2);
            let people: Vec<String> = match names.as_slice() {
                _ if full_names => names.iter().map(|n| n.to_string()).collect(),
                // "Pratchett, Terry" → "Terry Pratchett", as the sources write it
                [last, first] if !last.contains(' ') => vec![format!("{first} {last}")],
                _ => vec![piece.to_string()],
            };
            for name in people {
                if !out.contains(&name) {
                    out.push(name);
                }
            }
        }
    }
    out
}

/// The family name used in searches (last word of the first author).
pub(crate) fn last_name(authors: &[String]) -> String {
    authors.first().and_then(|a| a.split_whitespace().last()).unwrap_or("").to_string()
}

// ---------------------------------------------------------------- The book's language

/// The language the book is written in (ISO 639-2: "eng", "fra"): the text's own, else the one
/// its file declares, else the card's; English when nothing says. The same rule as arbitration's.
pub fn book_language(current: &Value, file: &Value) -> String {
    let first = |v: &Value| v.as_array().and_then(|l| l.first()).and_then(Value::as_str).map(str::to_string);
    file["text_language"]
        .as_str()
        .map(str::to_string)
        .or_else(|| first(&file["declared_languages"]))
        .or_else(|| first(&current["languages"]))
        .and_then(|l| bookfile::language_code(&l))
        .unwrap_or_else(|| "eng".into())
}

/// ISO 639-1, as Google Books and Hardcover write a language ("" when not known here).
pub fn two_letters(lang: &str) -> &'static str {
    match lang {
        "eng" => "en",
        "fra" => "fr",
        "deu" => "de",
        "spa" => "es",
        "ita" => "it",
        "por" => "pt",
        "nld" => "nl",
        "rus" => "ru",
        "ukr" => "uk",
        "pol" => "pl",
        "jpn" => "ja",
        "kor" => "ko",
        "zho" => "zh",
        "ara" => "ar",
        "heb" => "he",
        "tur" => "tr",
        "swe" => "sv",
        "dan" => "da",
        "nor" | "nob" => "no",
        "fin" => "fi",
        "ces" => "cs",
        "hun" => "hu",
        "ron" => "ro",
        "ell" => "el",
        "cat" => "ca",
        _ => "",
    }
}

/// The Apple Books stores where editions in this language are sold.
pub fn apple_stores(lang: &str) -> &'static [&'static str] {
    match lang {
        "fra" => &["fr"],
        "deu" => &["de"],
        "spa" => &["es", "mx"],
        "ita" => &["it"],
        "por" => &["br", "pt"],
        "nld" => &["nl"],
        "jpn" => &["jp"],
        _ => &["us", "gb"],
    }
}

/// The language as Open Library names it ("/languages/fre": MARC's codes).
pub(crate) fn ol_language(lang: &str) -> String {
    let marc = match lang {
        "fra" => "fre",
        "deu" => "ger",
        "nld" => "dut",
        "zho" => "chi",
        "ces" => "cze",
        "ell" => "gre",
        "ron" => "rum",
        other => other,
    };
    format!("/languages/{marc}")
}

// ---------------------------------------------------------------- ISFDB

/// The titles of an author on ISFDB: comparable title → record numbers, in the page's order.
#[derive(Default, Debug)]
pub struct IsfdbIndex {
    titles: Vec<(String, Vec<String>)>,
    /// Why the author's page could not be read ("HTTP 403", "timeout: global"), when it was not.
    failed: Option<String>,
}

impl IsfdbIndex {
    pub fn parse(html: &str) -> Self {
        let mut index = IsfdbIndex::default();
        for m in re!(r#"title\.cgi\?(\d+)" dir="ltr">([^<]+)"#).captures_iter(html) {
            let key = norm(&strip_tags(&m[2]));
            let id = m[1].to_string();
            match index.titles.iter_mut().find(|(k, _)| *k == key) {
                Some((_, ids)) if !ids.contains(&id) => ids.push(id),
                Some(_) => {}
                None => index.titles.push((key, vec![id])),
            }
        }
        index
    }

    fn get(&self, key: &str) -> &[String] {
        self.titles.iter().find(|(k, _)| k == key).map(|(_, ids)| ids.as_slice()).unwrap_or(&[])
    }

    fn knows(&self, key: &str) -> bool {
        self.titles.iter().any(|(k, _)| k == key)
    }

    pub fn len(&self) -> usize {
        self.titles.len()
    }

    pub fn is_empty(&self) -> bool {
        self.titles.is_empty()
    }
}

fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|b| *b as char).collect()
}

/// The author's bibliography page on ISFDB, as an index of titles.
pub fn isfdb_author(net: &Net, author: &str) -> IsfdbIndex {
    match net.get(Service::Isfdb, &format!("https://www.isfdb.org/cgi-bin/ea.cgi?{}", encode(author))) {
        Ok(bytes) => IsfdbIndex::parse(&latin1(&bytes)),
        // (no page for that name is an answer: ISFDB does not know them)
        Err(e) if e == "HTTP 404" => IsfdbIndex::default(),
        Err(e) => IsfdbIndex { failed: Some(e), ..Default::default() },
    }
}

/// One ISFDB title page → the record.
pub fn isfdb_record(id: &str, html: &str) -> Value {
    let text = strip_tags(html);
    let start = text.find("Author Directory").and_then(|p| text[p..].find("Title:").map(|i| p + i));
    let block: String = match start {
        Some(i) => text[i..].chars().take(1500).collect(),
        None => text.chars().take(1500).collect(),
    };
    let field = |name: &str| Regex::new(&format!(r"{name}:\s*([^\n]+)")).ok()?.captures(&block).map(|m| m[1].trim().to_string());
    let authors: Vec<String> =
        re!(r"(?s)Authors?:\s*(.*?)\n\s*Date:").captures(&block).map(|m| re!(r"\n|,| and ").split(&m[1]).map(str::trim).filter(|a| !a.is_empty()).map(str::to_string).collect()).unwrap_or_default();
    json!({
        "id": id, "title": field("Title"), "authors": authors, "date": field("Date"), "type": field("Type"),
        "series": field("Series"), "series_number": field("Series Number"), "language": field("Language"),
        "variant_of": field("Variant Title of"),
        "series_id": re!(r#"Series:</b>\s*<a href="[^"]*/pe\.cgi\?(\d+)""#).captures(html).map(|m| m[1].to_string()),
    })
}

fn isfdb_lookup(net: &Net, index: &IsfdbIndex, variants: &[String], pages: &mut HashMap<String, String>) -> Vec<Value> {
    let mut ids: Vec<String> = Vec::new();
    for v in variants {
        let n = norm(v);
        for id in index.get(&n) {
            if !ids.contains(id) {
                ids.push(id.clone());
            }
        }
        if ids.is_empty() {
            // a single partial match, e.g. "First Fall" → "The Chronicles of Pern: First Fall"
            let hits: Vec<&(String, Vec<String>)> = index.titles.iter().filter(|(k, _)| k.ends_with(&format!(" {n}")) || k.starts_with(&format!("{n} "))).collect();
            if let [(_, found)] = hits.as_slice() {
                ids.extend(found.first().cloned());
            }
        }
    }
    let mut records = Vec::new();
    for id in ids.iter().take(4) {
        records.push((|| {
            let mut last = String::new();
            // an overloaded ISFDB sometimes answers with a page that has no record: try again
            for attempt in 0..2u64 {
                match net.get(Service::Isfdb, &format!("https://www.isfdb.org/cgi-bin/title.cgi?{id}")) {
                    Ok(bytes) => {
                        let html = latin1(&bytes);
                        if strip_tags(&html).contains("Title:") {
                            let record = isfdb_record(id, &html);
                            pages.insert(id.clone(), html);
                            return record;
                        }
                        last = "empty ISFDB record (server overloaded)".into();
                    }
                    Err(e) => last = e,
                }
                if attempt == 1 || !net.wait(Duration::from_secs(5)) {
                    break;
                }
            }
            json!({ "id": id, "error": last })
        })());
    }
    records
}

/// How many books of a series are by one of these authors, from the series' page on ISFDB.
/// Translations and other titles of the same book are not counted, nor are short pieces
/// (stories, essays, excerpts), nor books by somebody else (a sequel by another writer).
pub fn isfdb_series_size(html: &str, authors: &[String]) -> u32 {
    let entry = re!(r#"(<b>[A-Za-z ]+:</b>\s*(?:<div[^>]*>)?)?<a class\s*=\s*"italic" href="[^"]*title\.cgi\?\d+""#);
    let starts: Vec<(usize, bool)> = entry.captures_iter(html).map(|m| (m.get(0).expect("match").start(), m.get(1).is_none())).collect();
    let mut count = 0;
    for (n, (start, main)) in starts.iter().enumerate() {
        if !main {
            continue;
        }
        let end = starts.get(n + 1).map(|(next, _)| *next).unwrap_or(html.len());
        let segment = &html[*start..end];
        let before_by = segment.split("<b>by</b>").next().unwrap_or("");
        // "[SF]" short fiction, "[ES]" essay, "[POEM]"… after the date: not a book
        if re!(r"</b>\)\s*<b>\[").is_match(before_by) {
            continue;
        }
        let people: Vec<String> = re!(r#"ea\.cgi\?[^"]*"[^>]*>([^<]+)</a>"#).captures_iter(segment).map(|m| m[1].to_string()).collect();
        if people.iter().any(|p| authors.iter().any(|a| same_person(a, p))) {
            count += 1;
        }
    }
    count
}

/// The series a series page says it belongs to ("Sub-series of: Dragonlance"): its ISFDB number
/// and its name.
pub fn isfdb_parent(html: &str) -> Option<(String, String)> {
    let found = re!(r#"Sub-series of:</b>\s*<a href="[^"]*/pe\.cgi\?(\d+)"[^>]*>([^<]+)</a>"#).captures(html)?;
    Some((found[1].to_string(), cell_text(&found[2])))
}

/// A book of a series page on ISFDB, with those of all its sub-series.
#[derive(Debug, Clone, PartialEq)]
pub struct SeriesTitle {
    pub id: String,
    pub title: String,
    pub year: u32,
}

/// The books on a series page of ISFDB, its sub-series' included, in the order of the page:
/// novels, collections and anthologies. Not short pieces (stories, essays, poems), books about
/// the series, omnibus volumes (books already counted), translations or other titles of a book,
/// nor what has no year. Each book once.
pub fn isfdb_series_titles(html: &str) -> Vec<SeriesTitle> {
    let entry = re!(r#"(<b>[A-Za-z ]+:</b>\s*(?:<div[^>]*>)?)?<a class\s*=\s*"italic" href="[^"]*title\.cgi\?(\d+)"[^>]*>([^<]*)</a>"#);
    let found: Vec<(usize, bool, String, String)> = entry.captures_iter(html).map(|m| (m.get(0).expect("match").start(), m.get(1).is_none(), m[2].to_string(), cell_text(&m[3]))).collect();
    let mut titles: Vec<SeriesTitle> = Vec::new();
    for (n, (start, main, id, title)) in found.iter().enumerate() {
        if !main || titles.iter().any(|t| t.id == *id) {
            continue;
        }
        let end = found.get(n + 1).map(|next| next.0).unwrap_or(html.len());
        let before_by = html[*start..end].split("<b>by</b>").next().unwrap_or("");
        // "[SF]" short fiction, "[O]" omnibus… after the date; "[C]" collection, "[A]" anthology
        if re!(r"</b>\)\s*<b>\[([A-Z]+)\]").captures(before_by).is_some_and(|kind| !matches!(&kind[1], "C" | "A")) {
            continue;
        }
        let Some(year) = re!(r"\(<b>(\d{4})</b>\)").captures(before_by).and_then(|y| y[1].parse().ok()).filter(|y| *y > 0) else { continue };
        titles.push(SeriesTitle { id: id.clone(), title: title.clone(), year });
    }
    titles
}

/// The place of a book among those of a saga, in the order they came out (those of one year in
/// the order of ISFDB's page): its number, and how many there are. The book is found by its
/// ISFDB number, else by its title or the title it is a variant of.
pub fn saga_place(titles: &[SeriesTitle], entry: &Value) -> Option<(usize, usize)> {
    let mut ordered: Vec<&SeriesTitle> = titles.iter().collect();
    ordered.sort_by_key(|t| t.year);
    let names: Vec<String> = ["title", "variant_of"].iter().filter_map(|k| entry[*k].as_str()).map(norm).filter(|n| !n.is_empty()).collect();
    let at = ordered.iter().position(|t| entry["id"].as_str() == Some(t.id.as_str())).or_else(|| ordered.iter().position(|t| names.contains(&norm(&t.title))))?;
    Some((at + 1, ordered.len()))
}

/// One field of an ISFDB title page ("<b>Date:</b> 1987-11-12").
fn isfdb_field(html: &str, name: &str) -> Option<String> {
    let pattern = Regex::new(&format!(r"(?s)<b>{name}:?</b>:?\s*(.*?)(?:<br|</li|<li|\n)")).ok()?;
    let found = pattern.captures(html)?.get(1)?.as_str();
    Some(cell_text(found))
}

/// The text of a piece of an ISFDB page: no tags, entities read ("&amp;" is "&"), spaces tidied.
pub(crate) fn cell_text(html: &str) -> String {
    let plain = re!(r"<[^>]+>").replace_all(html, "");
    re!(r"\s+").replace_all(&html_escape::decode_html_entities(&plain), " ").trim().to_string()
}

/// The work a title page describes: its title and date, the work it is a variant of, and the
/// other titles it was published under (the "Other Titles" table).
pub fn isfdb_work(id: &str, html: &str) -> Value {
    let parent = re!(r"(?s)Variant Title of.*?title\.cgi\?(\d+)").captures(html).map(|m| m[1].to_string());
    let mut variants: Vec<Value> = Vec::new();
    if let Some(start) = html.find("Other Titles") {
        let segment: String = html[start..].chars().take(20_000).collect();
        if let Some(table) = re!(r#"(?s)<td class="variants">(.*?)</table>"#).captures(&segment) {
            for row in re!(r"(?s)<tr.*?</tr>").find_iter(&table[1]) {
                let cells: Vec<String> = re!(r"(?s)<td.*?</td>").find_iter(row.as_str()).map(|c| cell_text(c.as_str())).collect();
                if cells.len() >= 2 && re!(r"^\d{4}").is_match(&cells[0]) {
                    variants.push(json!({ "year": head(&cells[0], 4), "title": re!(r"\s*\[as by .*?\]\s*$").replace(&cells[1], "") }));
                }
            }
        }
    }
    json!({ "id": id, "title": isfdb_field(html, "Title"), "date": isfdb_field(html, "Date"), "parent": parent, "variants": variants })
}

/// The other titles the book was published under (British and American titles, for example),
/// from the ISFDB record of the work.
fn title_variants_lookup(net: &Net, isfdb: &[Value], pages: &HashMap<String, String>) -> Value {
    let entries: Vec<&Value> = isfdb.iter().filter(|e| e.get("error").is_none() && matches!(e["language"].as_str(), None | Some("English"))).collect();
    let big: Vec<&Value> = entries.iter().copied().filter(|e| matches!(e["type"].as_str(), Some("NOVEL" | "COLLECTION" | "OMNIBUS" | "ANTHOLOGY"))).collect();
    let Some(id) = big.first().or(entries.first()).and_then(|e| e["id"].as_str()) else { return json!({}) };
    let read = |id: &str| -> Result<Value, String> {
        let html = match pages.get(id) {
            Some(html) => html.clone(),
            None => latin1(&net.get(Service::Isfdb, &format!("https://www.isfdb.org/cgi-bin/title.cgi?{id}"))?),
        };
        Ok(isfdb_work(id, &html))
    };
    let work = read(id).and_then(|found| match found["parent"].as_str() {
        // the library's title is itself an alternative title: go up to the work
        Some(parent) => read(parent),
        None => Ok(found),
    });
    let work = match work {
        Ok(work) => work,
        Err(e) => return json!({ "error": e }),
    };
    let canonical = norm(work["title"].as_str().unwrap_or(""));
    let mut others: Vec<&Value> = work["variants"].as_array().into_iter().flatten().filter(|v| norm(v["title"].as_str().unwrap_or("")) != canonical).collect();
    others.sort_by_key(|v| v["year"].as_str().unwrap_or("").to_string());
    let mut seen: Vec<String> = Vec::new();
    let unique: Vec<&Value> = others
        .into_iter()
        .filter(|v| {
            let key = norm(v["title"].as_str().unwrap_or(""));
            let new = !seen.contains(&key);
            seen.push(key);
            new
        })
        .collect();
    json!({ "canonical": { "title": work["title"], "date": work["date"], "id": work["id"] }, "variants": unique })
}

// ---------------------------------------------------------------- Apple Books

/// Same title, with or without a subtitle ("Acorna" = "Acorna: The Unicorn Girl"), or the title
/// after the series ("Wild Cards: Aces Abroad").
fn apple_title_ok(v: &str, name: &str, index: &IsfdbIndex, lang: &str) -> bool {
    if lang == "eng" && re!(r"(?i)\((?:tome|band|libro|volume)\b").is_match(name) {
        return false; // translated editions ("Wild Cards (Tome 1)")
    }
    let ours = [norm(v), norm(&before(v, &[':', '(', ',']))];
    let head = norm(&before(name, &[':', '(']));
    let tail = name.rsplit_once(':').map(|(_, t)| norm(t));
    if tail.as_ref().is_some_and(|t| ours.contains(t)) || ours.contains(&norm(name)) {
        return true;
    }
    // "Wild Cards: Lowball" is not volume 1 "Wild Cards": what follows the colon is another known title
    ours.contains(&head) && !tail.is_some_and(|t| index.knows(&t))
}

/// An edition that is not the book itself: a translation, a comic adaptation, a study guide.
/// (For a book in another language than English, the editions in its language are the right ones.)
fn apple_other_work(name: &str, lang: &str) -> bool {
    re!(r"(?i)graphic novel|\bmanga\b|\badaptation\b|study guide|\bsummary\b|sparknotes|cliffsnotes|coloring book|bande dessinée|roman graphique|fiche de lecture|\(bd\)|\(extrait\)").is_match(name)
        || lang == "eng" && re!(r"(?i)\([^)]*(?:deutsch|german|español|espanol|spanish|edición|edicion|français|francais|french|italiano|italian|português|portugues|portuguese|türkçe|turkce|turkish|çeviri|ceviri|traducción|traduccion|traduction|übersetzung|ubersetzung|nederlands|dutch|polski|polish|russian|svenska|swedish)[^)]*\)").is_match(name)
}

/// True when the store names somebody the book does not have: a translator, an illustrator.
fn other_people(artist: &str, authors: &[String]) -> bool {
    re!(r"\s*(?:&|,| and )\s*").split(artist).filter(|p| !p.trim().is_empty()).any(|p| !authors.iter().any(|a| same_person(a, p)))
}

/// How many editions are kept per store: a classic has dozens, all with the same text.
const APPLE_PER_STORE: usize = 6;

/// `measured`: whether each cover's size is asked too, a request a cover.
pub(crate) fn apple_lookup(net: &Net, variants: &[String], authors: &[String], index: &IsfdbIndex, lang: &str, measured: bool) -> Vec<Value> {
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    let author_last = authors.first().and_then(|a| person(a).pop()).unwrap_or_default();
    for &store in apple_stores(lang) {
        // editions by the author alone first; those naming other people only when there is nothing else
        let mut found: Vec<(bool, Value, String)> = Vec::new();
        for v in variants {
            let url = format!("https://itunes.apple.com/search?{}", query(&[("term", &format!("{v} {author_last}")), ("entity", "ebook"), ("country", store), ("limit", "12")]));
            let results = match net.get_json(Service::Apple, &url) {
                Ok(body) => body.get("results").and_then(Value::as_array).cloned().unwrap_or_default(),
                Err(e) => {
                    out.push(json!({ "store": store, "error": e }));
                    continue;
                }
            };
            for r in results {
                let text = |key: &str| r.get(key).and_then(Value::as_str).unwrap_or("");
                let name = text("trackName");
                if !by_author(text("artistName"), authors) || !apple_title_ok(v, name, index, lang) || !same_part(v, name) || apple_other_work(name, lang) {
                    continue;
                }
                let Some((base, _)) = text("artworkUrl100").rsplit_once('/') else { continue };
                if base.is_empty() || seen.iter().any(|s| s == base) {
                    continue;
                }
                seen.push(base.to_string());
                let isbn = re!(r"/(97[89]\d{10})\.").captures(base).map(|m| m[1].to_string());
                let entry = json!({
                    "store": store, "trackId": r.get("trackId"), "title": name, "artist": r.get("artistName"),
                    "releaseDate": head(text("releaseDate"), 10), "description": text("description"),
                    "url": r.get("trackViewUrl"), "art_base": base, "isbn_in_art": isbn,
                    "genres": r.get("genres"),
                });
                found.push((other_people(text("artistName"), authors), entry, base.to_string()));
            }
        }
        let alone = found.iter().any(|(others, _, _)| !others);
        for (_, mut entry, base) in found.into_iter().filter(|(others, _, _)| !(alone && *others)).take(APPLE_PER_STORE) {
            if measured {
                let dims = net.image_dims(Service::AppleImages, &format!("{base}/3000x3000bb.jpg"));
                entry["dims"] = json!(dims.map(|(w, h)| vec![w, h]));
            }
            out.push(entry);
        }
    }
    out
}

// ---------------------------------------------------------------- Open Library

fn ol_lookup(net: &Net, variants: &[String], author_last: &str, lang: &str) -> Value {
    let mut best: Option<(Value, bool)> = None;
    for v in variants {
        let title = re!(r"[:;,/]+").replace_all(v, " ").into_owned();
        let url = format!(
            "https://openlibrary.org/search.json?{}",
            query(&[("title", &title), ("author", author_last), ("limit", "5"), ("fields", "key,title,cover_i,first_publish_year,edition_count,author_name,subject")])
        );
        let docs = match net.get_json(Service::OpenLibrary, &url) {
            Ok(body) => body.get("docs").and_then(Value::as_array).cloned().unwrap_or_default(),
            Err(e) => return json!({ "error": e }),
        };
        let exact: Vec<&Value> = docs.iter().filter(|d| norm(d.get("title").and_then(Value::as_str).unwrap_or("")) == norm(v)).collect();
        let found = exact.first().copied().or(docs.first());
        if let Some(doc) = found
            && (best.is_none() || (!exact.is_empty() && !best.as_ref().is_some_and(|(_, e)| *e)))
        {
            best = Some((doc.clone(), !exact.is_empty()));
        }
        if best.as_ref().is_some_and(|(_, exact)| *exact) {
            break;
        }
    }
    let Some((work, exact)) = best else { return json!({ "error": "no result" }) };
    let key = work.get("key").and_then(Value::as_str).unwrap_or("").to_string();
    let subjects: Vec<Value> = work.get("subject").and_then(Value::as_array).map(|s| s.iter().take(40).cloned().collect()).unwrap_or_default();
    let mut out = json!({
        "work": key, "title": work.get("title"), "exact_title_match": exact, "authors": work.get("author_name"),
        "first_publish_year": work.get("first_publish_year"), "edition_count": work.get("edition_count"),
        "subjects": subjects, "covers": [],
    });
    let editions = match net.get_json(Service::OpenLibrary, &format!("https://openlibrary.org{key}/editions.json?limit=200")) {
        Ok(body) => body.get("entries").and_then(Value::as_array).cloned().unwrap_or_default(),
        Err(e) => {
            out["error"] = json!(e);
            return out;
        }
    };
    let mut wanted: Vec<String> = variants.iter().map(|v| norm(&before(v, &[':', '(']))).collect();
    wanted.extend(variants.iter().map(|v| norm(v)));
    let mut seen: Vec<(i64, &Value)> = Vec::new();
    for edition in &editions {
        let languages: Vec<&str> = edition.get("languages").and_then(Value::as_array).map(|l| l.iter().filter_map(|x| x.get("key").and_then(Value::as_str)).collect()).unwrap_or_default();
        if !languages.is_empty() && !languages.contains(&ol_language(lang).as_str()) {
            continue;
        }
        // Open Library sometimes files editions of another volume under the work: a titled
        // edition must carry the book's title (and the same volume number)
        let title = edition.get("title").and_then(Value::as_str).unwrap_or("");
        let subtitle = edition.get("subtitle").and_then(Value::as_str).unwrap_or("");
        if !title.is_empty() && !((wanted.contains(&norm(title)) || wanted.contains(&norm(&before(title, &[':', '('])))) && same_part(&variants[0], &format!("{title} {subtitle}"))) {
            continue;
        }
        for cover in edition.get("covers").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_i64) {
            if cover > 0 && !seen.iter().any(|(c, _)| *c == cover) {
                seen.push((cover, edition));
            }
        }
    }
    let covers: Vec<Value> = seen
        .iter()
        .take(30)
        .filter_map(|(cover, edition)| {
            let meta = net.get_json(Service::OpenLibraryCovers, &format!("https://covers.openlibrary.org/b/id/{cover}.json")).ok()?;
            Some(json!({
                "id": cover, "w": meta.get("width"), "h": meta.get("height"), "source_url": meta.get("source_url").and_then(Value::as_str).unwrap_or(""),
                "publisher": edition.get("publishers").and_then(Value::as_array).and_then(|p| p.first()), "publish_date": edition.get("publish_date"),
                "edition": edition.get("key"), "lang_known": edition.get("languages").and_then(Value::as_array).is_some_and(|l| !l.is_empty()),
            }))
        })
        .collect();
    out["covers"] = json!(covers);
    out
}

// ---------------------------------------------------------------- Google Books

/// `measured`: whether the covers of the first editions are looked at too.
pub(crate) fn gbooks_lookup(net: &Net, variants: &[String], author_last: &str, lang: &str, measured: bool) -> Value {
    let mut queries: Vec<(String, &String)> = Vec::new();
    for v in variants.iter().take(2) {
        let base = before(v, &[':', '(', ',']);
        let q = format!("intitle:\"{base}\"{}", if author_last.is_empty() { String::new() } else { format!(" inauthor:\"{author_last}\"") });
        let mut wanted: Vec<String> = Vec::new();
        // a numbered volume: the search with the number finds editions the plain search drowns
        // among the other volumes, and the other way round: both are made
        if let Some(n) = part_number(v) {
            let word = NUM_WORDS.iter().find(|(_, k)| *k == n).map(|(w, _)| *w).unwrap_or("");
            wanted.push(format!("{q} intitle:{word}"));
            wanted.push(format!("{base} Part {word} {author_last}").trim().to_string());
        }
        wanted.push(q);
        for q in wanted {
            if !queries.iter().any(|(known, _)| *known == q) {
                queries.push((q, v));
            }
        }
    }
    let mut out: Vec<Value> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for (q, v) in queries {
        let mut url = format!("https://www.googleapis.com/books/v1/volumes?{}", query(&[("q", &q), ("maxResults", "20"), ("printType", "books")]));
        // a book in another language: the editions in its own language only
        if lang != "eng" && !two_letters(lang).is_empty() {
            url.push_str(&format!("&langRestrict={}", two_letters(lang)));
        }
        if let Some(key) = &net.google_books_key {
            url.push_str(&format!("&key={}", encode(key.trim())));
        }
        // (the address holds the key: errors say what happened, never where)
        let items = match net.request(Service::GoogleBooks, &url) {
            Ok((200..=299, bytes, _)) => serde_json::from_slice::<Value>(&bytes).ok().and_then(|body| body.get("items").and_then(Value::as_array).cloned()).unwrap_or_default(),
            Ok((429, _, _)) => return json!({ "error": "HTTP 429: too many requests; a personal key lifts the limit" }),
            Ok((status, bytes, _)) => {
                let said = serde_json::from_slice::<Value>(&bytes).ok().and_then(|body| body["error"]["message"].as_str().map(str::to_string)).unwrap_or_default();
                return json!({ "error": format!("HTTP {status}: {}", head(&said, 200)) });
            }
            Err(e) => return json!({ "error": e.split("http").next().unwrap_or("").trim() }),
        };
        for item in items {
            let Some(id) = item.get("id").and_then(Value::as_str) else { continue };
            let info = item.get("volumeInfo").cloned().unwrap_or(Value::Null);
            let text = |key: &str| info.get(key).and_then(Value::as_str).unwrap_or("");
            let full = [text("title"), text("subtitle")].iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join(" ");
            if seen.iter().any(|s| s == id) || norm(&before(text("title"), &[':', '(', ','])) != norm(&before(v, &[':', '(', ','])) || !same_part(v, &full) {
                continue;
            }
            let authors: Vec<&str> = info.get("authors").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
            if !author_last.is_empty() && !authors.iter().any(|a| a.to_lowercase().contains(&author_last.to_lowercase())) {
                continue;
            }
            seen.push(id.to_string());
            let isbns: Vec<&str> = info
                .get("industryIdentifiers")
                .and_then(Value::as_array)
                .map(|ids| ids.iter().filter(|x| x.get("type").and_then(Value::as_str).unwrap_or("").starts_with("ISBN")).filter_map(|x| x.get("identifier").and_then(Value::as_str)).collect())
                .unwrap_or_default();
            out.push(json!({
                "id": id, "title": info.get("title"), "subtitle": info.get("subtitle"), "authors": info.get("authors"),
                "publisher": info.get("publisher"), "publishedDate": info.get("publishedDate"), "language": info.get("language"),
                "description": text("description"), "pageCount": info.get("pageCount"), "isbns": isbns,
                "categories": info.get("categories").cloned().unwrap_or(json!([])),
                "has_image": info.get("imageLinks").is_some_and(|l| !l.is_null()),
            }));
        }
    }
    // cover: the enlarged version of Google's thumbnail, measured; only for the first illustrated editions
    for entry in out.iter_mut().filter(|e| e["has_image"] == json!(true)).take(if measured { 4 } else { 0 }) {
        let url = format!("https://books.google.com/books/content?id={}&printsec=frontcover&img=1&zoom=0", entry["id"].as_str().unwrap_or(""));
        if let Some((w, h)) = net.image_dims(Service::GoogleImages, &url).filter(|(_, h)| *h >= 300) {
            entry["cover"] = json!({ "url": url, "w": w, "h": h });
        }
    }
    json!(out)
}

// ---------------------------------------------------------------- Wikipedia

/// Wiki markup → plain text.
pub fn wiki_text(text: &str) -> String {
    let s = re!(r"(?s)<ref[^>]*/>|<ref[^>]*>.*?</ref>").replace_all(text, "");
    let s = re!(r"\{\{C\|([^{}]*)\}\}").replace_all(&s, "($1)");
    let s = re!(r"\{\{[^{}]*\}\}").replace_all(&s, "");
    let s = re!(r"\[\[(?:[^\]|]*\|)?([^\]]*)\]\]").replace_all(&s, "$1");
    let s = re!(r"'''?").replace_all(&s, "");
    let s = re!(r"<br\s*/?>").replace_all(&s, "\n");
    re!(r"<[^>]+>").replace_all(&s, "").trim().to_string()
}

/// The year, and the month when given, of a date written in an infobox.
pub fn wiki_date(text: &str) -> (Option<String>, Option<u32>) {
    if let Some(m) = re!(r"(?i)\{\{\s*(?:start date|publication date|release date)[^|]*\|\s*(\d{4})\s*(?:\|\s*(\d{1,2}))?").captures(text) {
        return (Some(m[1].to_string()), m.get(2).and_then(|x| x.as_str().parse().ok()));
    }
    const MONTHS: [&str; 12] = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];
    let plain = wiki_text(text).to_lowercase();
    let year = re!(r"\b(1[89]\d\d|20\d\d)\b").captures(&plain).map(|m| m[1].to_string());
    let month = MONTHS.iter().position(|name| plain.contains(name)).map(|i| i as u32 + 1);
    match year {
        Some(year) => (Some(year), month),
        None => (None, None),
    }
}

/// A field of an infobox ("| publisher = …").
fn infobox_field(infobox: &str, names: &[&str]) -> Option<String> {
    names.iter().find_map(|name| {
        let pattern = FancyRegex::new(&format!(r"(?ms)^\s*\|\s*{name}\s*=(.*?)(?=^\s*\||\z)")).ok()?;
        let found = pattern.captures(infobox).ok()??.get(1)?.as_str().trim().to_string();
        (!found.is_empty()).then_some(found)
    })
}

/// The book's infobox on its Wikipedia page, if the page is the book's.
pub fn wiki_record(page: &str, wikitext: &str, author_last: &str) -> Option<Value> {
    let infobox = re!(r"(?is)\{\{\s*Infobox (?:book|novel)(.*?)\n\}\}").captures(wikitext)?.get(1)?.as_str().to_string();
    let field = |names: &[&str]| infobox_field(&infobox, names);
    let author = field(&["author", "authors"]).unwrap_or_default();
    if !author_last.is_empty() && !author.to_lowercase().contains(&author_last.to_lowercase()) {
        return None;
    }
    let raw_date = field(&["release_date", "pub_date", "published", "publication_date"]).unwrap_or_default();
    let (year, month) = wiki_date(&raw_date);
    let plain = |names: &[&str]| wiki_text(&field(names).unwrap_or_default());
    Some(json!({
        "page": page, "author": wiki_text(&author), "series": plain(&["series"]), "publisher": plain(&["publisher"]),
        "date_raw": wiki_text(&raw_date), "year": year, "month": month,
        "preceded_by": plain(&["preceded_by", "preceded by"]), "followed_by": plain(&["followed_by", "followed by"]), "isbn": plain(&["isbn"]),
    }))
}

fn wiki_lookup(net: &Net, variants: &[String], author_last: &str) -> Value {
    // the page may be under the book's other title ("Nineteen Eighty-Four" for "1984")
    for variant in variants.iter().take(3) {
        let title = before(variant, &[':', '(']);
        let hits = match net.wikipedia(&[("action", "query"), ("list", "search"), ("srsearch", &format!("{title} {author_last} novel")), ("srlimit", "6")]) {
            Ok(body) => body["query"]["search"].as_array().cloned().unwrap_or_default(),
            Err(e) => return json!({ "error": e }),
        };
        for hit in hits {
            let Some(page) = hit.get("title").and_then(Value::as_str) else { continue };
            if !variants.iter().take(3).any(|v| norm(&re!(r"\s*\(.*?\)$").replace(page, "")) == norm(&before(v, &[':', '(']))) {
                continue;
            }
            let wikitext = match net.wikipedia(&[("action", "parse"), ("page", page), ("prop", "wikitext"), ("redirects", "1")]) {
                Ok(body) => body["parse"]["wikitext"]["*"].as_str().unwrap_or("").to_string(),
                Err(e) => return json!({ "error": e }),
            };
            if let Some(record) = wiki_record(page, &wikitext, author_last) {
                return record;
            }
        }
    }
    json!({ "error": "no matching Wikipedia page" })
}

// ---------------------------------------------------------------- Hardcover

const HC_BOOK_QUERY: &str = "query($id: Int!) {
  books(where: {id: {_eq: $id}}) {
    id slug title subtitle release_date release_year description pages
    cached_contributors
    book_series { position details featured series { id name primary_books_count } }
    default_physical_edition { isbn_13 publisher { name } }
  }
  editions(where: {book_id: {_eq: $id}, reading_format_id: {_neq: 2}}, order_by: {users_count: desc}, limit: 40) {
    id edition_format users_count isbn_13 release_date language { code2 } publisher { name } image { url width height }
  }
}";

fn hardcover_lookup(net: &Net, variants: &[String], author_last: &str, lang: &str) -> Value {
    if net.hardcover_token.is_none() {
        return json!({ "error": "no Hardcover key (not searched)" });
    }
    let strings = |d: &Value, key: &str| -> Vec<String> { d.get(key).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default() };
    let mut hit: Option<Value> = None;
    for v in variants.iter().take(3) {
        let title = before(v, &[':', '(']);
        let result = match net.hardcover("query($q: String!) { search(query: $q, query_type: \"Book\", per_page: 8, page: 1) { results } }", json!({ "q": format!("{title} {author_last}").trim() })) {
            Ok(data) => data,
            Err(e) => return json!({ "error": e }),
        };
        let documents: Vec<Value> = result["search"]["results"]["hits"].as_array().map(|h| h.iter().filter_map(|x| x.get("document").cloned()).collect()).unwrap_or_default();
        // the full title; after the colon only when there is one
        let t = if v.contains(':') { norm(v) } else { norm(&title) };
        let mut ours = vec![t.clone()];
        if let Some((_, after)) = v.split_once(':') {
            ours.push(norm(after));
        }
        let same_title = |d: &Value| {
            let main = d.get("title").and_then(Value::as_str).unwrap_or("");
            if re!(r"\(\d+ of \d+\)").is_match(main) {
                return false; // an edition cut into several volumes
            }
            let forms = [norm(main), norm(&before(main, &[':', '('])), norm(main.split_once(':').map(|(_, a)| a).unwrap_or(main))];
            ours.iter().any(|o| forms.contains(o)) || forms.iter().any(|f| f.chars().count() > 6 && ours.iter().any(|o| o.ends_with(&format!(" {f}")) || f.ends_with(&format!(" {o}"))))
        };
        let alt_title = |d: &Value| strings(d, "alternative_titles").iter().any(|x| norm(x) == t);
        let by_author: Vec<&Value> = documents
            .iter()
            .filter(|d| author_last.is_empty() || strings(d, "author_names").iter().any(|a| a.to_lowercase().contains(&author_last.to_lowercase())))
            .filter(|d| same_part(v, d.get("title").and_then(Value::as_str).unwrap_or("")))
            .collect();
        let mut docs: Vec<&Value> = by_author.iter().copied().filter(|d| same_title(d)).collect();
        if docs.is_empty() {
            docs = by_author.iter().copied().filter(|d| alt_title(d)).collect();
        }
        // several records of the same name (play, graphic novel…): the author's alone, then the most read
        let rank = |d: &Value| (strings(d, "author_names").len() == 1, d.get("users_count").and_then(Value::as_i64).unwrap_or(0));
        let mut best: Option<&Value> = None;
        for doc in docs {
            if best.is_none_or(|b| rank(doc) > rank(b)) {
                best = Some(doc);
            }
        }
        if let Some(found) = best {
            hit = Some(found.clone());
            break;
        }
    }
    let Some(hit) = hit else { return json!({ "error": "no matching Hardcover record" }) };
    let id = hit.get("id").and_then(|i| i.as_i64().or_else(|| i.as_str().and_then(|s| s.parse().ok()))).unwrap_or(0);
    let data = match net.hardcover(HC_BOOK_QUERY, json!({ "id": id })) {
        Ok(data) => data,
        Err(e) => return json!({ "error": e }),
    };
    let book = data["books"].get(0).cloned().unwrap_or(json!({}));
    let mut covers: Vec<Value> = Vec::new();
    for edition in data["editions"].as_array().into_iter().flatten() {
        let image = &edition["image"];
        let (w, h) = (image["width"].as_f64().unwrap_or(0.0), image["height"].as_f64().unwrap_or(0.0));
        let language = edition["language"]["code2"].as_str();
        // covers of editions in the book's language (an edition that names none is taken as English)
        let ours = if lang == "eng" { matches!(language, None | Some("en")) } else { language == Some(two_letters(lang)) };
        if image["url"].as_str().is_some_and(|u| !u.is_empty()) && h > 0.0 && ours && (0.56..=0.80).contains(&(w / h)) {
            covers.push(json!({
                "edition": edition["id"], "url": image["url"], "w": w as u32, "h": h as u32, "format": edition["edition_format"],
                "publisher": edition["publisher"]["name"], "date": edition["release_date"], "isbn": edition["isbn_13"],
            }));
        }
    }
    covers.sort_by_key(|c| std::cmp::Reverse(c["h"].as_u64().unwrap_or(0)));
    covers.truncate(6);
    let authors: Vec<Value> = book["cached_contributors"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|x| x["author"]["name"].as_str().is_some_and(|n| !n.is_empty()) && matches!(x["contribution"].as_str(), None | Some("Author")))
        .map(|x| x["author"]["name"].clone())
        .collect();
    let series: Vec<Value> = book["book_series"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|s| !s["series"].is_null())
        .map(|s| json!({ "name": s["series"]["name"], "position": s["position"], "details": s["details"], "featured": s["featured"] }))
        .collect();
    let edition = &book["default_physical_edition"];
    let tags: Vec<Value> = hit["tags"].as_array().map(|t| t.iter().take(15).cloned().collect()).unwrap_or_default();
    json!({
        "id": book["id"], "url": book["slug"].as_str().map(|slug| format!("https://hardcover.app/books/{slug}")),
        "title": book["title"], "subtitle": book["subtitle"], "authors": authors,
        "release_date": book["release_date"], "release_year": book["release_year"], "pages": book["pages"],
        "description": book["description"].as_str().unwrap_or(""), "isbn": edition["isbn_13"], "publisher": edition["publisher"]["name"],
        "series": series, "genres": hit.get("genres").cloned().unwrap_or(json!([])), "tags": tags, "compilation": hit.get("compilation"),
        "covers": covers,
    })
}

// ---------------------------------------------------------------- The book's own file

/// The most frequent small words: enough to tell the language of a whole novel.
const STOPWORDS: [(&str, &str); 7] = [
    ("eng", "the and of to was he that it his her you she had with for not but they said"),
    ("fra", "le la les et de des un une est que il elle pas dans qui pour sur avec était"),
    ("spa", "el la los las y de que en un una no se por con para era"),
    ("deu", "der die das und ist nicht ich sie er es ein eine mit zu den sich war"),
    ("ita", "il la che di e non un una per è del della con sono era"),
    ("rus", "и в не на что он я с как она его это то но"),
    ("pol", "i w nie na się że z to jest do jak ale co"),
];

/// The language the text is written in, from the heart of the book (past the front matter).
pub fn text_language(text: &str) -> Option<&'static str> {
    let chars: Vec<char> = text.chars().collect();
    let start = chars.len() / 10;
    let sample: String = chars[start..(start + 200_000).min(chars.len())].iter().collect::<String>().to_lowercase();
    let words: Vec<&str> = re!(r"\w+").find_iter(&sample).map(|m| m.as_str()).collect();
    if words.len() < 500 {
        return None;
    }
    let (language, count) = STOPWORDS
        .iter()
        .map(|(language, list)| {
            let small: Vec<&str> = list.split(' ').collect();
            (*language, words.iter().filter(|w| small.contains(w)).count())
        })
        .fold(("", 0), |best, next| if next.1 > best.1 { next } else { best });
    (count as f64 > 0.12 * words.len() as f64).then_some(language)
}

/// What the text of the book says: its first lines, the copyright page, the ISBNs printed in it.
pub fn file_excerpt(format: &str, text: &str, declared: &[String]) -> Value {
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let marker = re!(r"(?i)copyright|©|\(c\)\s*\d{4}|isbn|first published|first edition|first printing|published by|originally published|library of congress|ebook edition|e-book edition");
    let mut snippets: Vec<&str> = Vec::new();
    let mut used: Vec<usize> = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if marker.is_match(line) && line.chars().count() < 400 {
            for j in [i.wrapping_sub(1), i, i + 1] {
                if j < lines.len() && !used.contains(&j) && lines[j].chars().count() < 400 {
                    used.push(j);
                    snippets.push(lines[j]);
                }
            }
        }
        if snippets.iter().map(|s| s.chars().count()).sum::<usize>() > 2500 {
            break;
        }
    }
    let joined = snippets.join(" ");
    let mut isbns: Vec<String> = re!(r"97[89][\d\- ]{10,16}\d|\b\d[\d\-]{8,11}[\dXx]\b")
        .find_iter(&joined)
        .map(|m| m.as_str().chars().filter(|c| c.is_ascii_digit() || *c == 'X' || *c == 'x').collect::<String>())
        .filter(|isbn| isbn.len() == 10 || isbn.len() == 13)
        .collect();
    isbns.sort();
    isbns.dedup();
    let first: String = lines.iter().take(40).copied().collect::<Vec<_>>().join("\n");
    json!({
        "format": format, "chars": text.chars().count(), "head": head(&first, 2500), "copyright_snippets": snippets, "isbns": isbns,
        "declared_languages": declared, "text_language": text_language(text),
    })
}

fn file_lookup(file: Option<&Path>) -> Value {
    let Some(path) = file else { return json!({ "error": "no readable format" }) };
    let format = bookfile::format_of(path).map(|(format, _)| format).unwrap_or_default();
    match bookfile::text(path) {
        Some(text) => file_excerpt(&format, &text, &bookfile::read(path).languages),
        None => json!({ "format": format, "error": "the text of this format cannot be read yet" }),
    }
}

// ---------------------------------------------------------------- One book

/// The ISFDB bibliographies already fetched in this run, by author, and the series pages, by
/// series (a saga's page is asked for once for all its books).
#[derive(Default)]
pub struct Authors {
    known: Mutex<HashMap<String, Arc<IsfdbIndex>>>,
    series: Mutex<HashMap<String, Arc<SeriesPage>>>,
}

/// A series page of ISFDB, as read.
pub struct SeriesPage {
    html: String,
    parent: Option<(String, String)>,
    titles: Vec<SeriesTitle>,
}

impl Authors {
    fn series(&self, net: &Net, id: &str) -> Option<Arc<SeriesPage>> {
        if let Some(found) = self.series.lock().expect("series").get(id) {
            return Some(found.clone());
        }
        let html = latin1(&net.get(Service::Isfdb, &format!("https://www.isfdb.org/cgi-bin/pe.cgi?{id}")).ok()?);
        let page = Arc::new(SeriesPage { parent: isfdb_parent(&html), titles: isfdb_series_titles(&html), html });
        self.series.lock().expect("series").insert(id.to_string(), page.clone());
        Some(page)
    }

    fn index(&self, net: &Net, author: &str) -> Arc<IsfdbIndex> {
        if let Some(found) = self.known.lock().expect("authors").get(author) {
            return found.clone();
        }
        let fetched = Arc::new(isfdb_author(net, author));
        self.known.lock().expect("authors").insert(author.to_string(), fetched.clone());
        fetched
    }
}

/// Asks only the sources that hold cover images about one book: what "Change the cover" on a
/// book's page needs. ISFDB, Wikipedia and the book's own text are left out, so it takes seconds.
pub fn collect_covers(net: &Net, current: &Value, asking: &dyn Fn(&str)) -> Value {
    let title = current["title"].as_str().unwrap_or("");
    let listed: Vec<String> = current["authors"].as_array().map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default();
    let authors = search_authors(&listed);
    let variants = search_titles(title);
    let author_last = last_name(&authors);
    let index = IsfdbIndex::default();
    // the covers of the editions in the book's language
    let lang = book_language(current, &Value::Null);
    let mut out = Map::new();
    out.insert("id".into(), current["id"].clone());
    out.insert("current".into(), current.clone());
    out.insert("language".into(), json!(lang));
    out.insert("variants".into(), json!(variants));
    out.insert("web_variants".into(), json!(variants));
    type Lookup<'a> = Box<dyn Fn() -> Value + 'a>;
    let steps: Vec<(&str, &str, Lookup)> = vec![
        ("apple", "Apple Books", Box::new(|| json!(apple_lookup(net, &variants, &authors, &index, &lang, true)))),
        ("ol", "Open Library", Box::new(|| ol_lookup(net, &variants, &author_last, &lang))),
        ("gbooks", "Google Books", Box::new(|| gbooks_lookup(net, &variants, &author_last, &lang, true))),
        ("hardcover", "Hardcover", Box::new(|| hardcover_lookup(net, &variants, &author_last, &lang))),
    ];
    for (key, name, lookup) in steps {
        if net.cancelled() {
            break;
        }
        asking(name);
        out.insert(key.into(), lookup());
    }
    Value::Object(out)
}

/// Asks Google Books one small question with this key: an error says what Google answered.
pub fn check_google_key(key: &str) -> Result<(), String> {
    let net = Net::new(Arc::new(AtomicBool::new(false)), None, None);
    let url = format!("https://www.googleapis.com/books/v1/volumes?{}&key={}", query(&[("q", "isbn:9780441172719"), ("maxResults", "1")]), encode(key.trim()));
    // (the address holds the key: errors say what happened, never where)
    match net.request(Service::GoogleBooks, &url) {
        Ok((200..=299, _, _)) => Ok(()),
        Ok((status, bytes, _)) => {
            let said = serde_json::from_slice::<Value>(&bytes).ok().and_then(|body| body["error"]["message"].as_str().map(str::to_string)).unwrap_or_default();
            Err(format!("HTTP {status}: {}", head(&said, 200)))
        }
        Err(e) => Err(e.split("http").next().unwrap_or("").trim().to_string()),
    }
}

/// Asks every source about one book. `current` describes the book as the library has it (the
/// script's `books.json` entry); `file` is the book's file to read, when there is one. A book an
/// assistant said the name of (`guess`) is searched under that name, not under its card's.
pub fn collect_book(net: &Net, authors_known: &Authors, current: &Value, file: Option<&Path>, asking: &dyn Fn(&str)) -> Value {
    let guess = &current["guess"];
    let title = guess["title"].as_str().filter(|t| !t.is_empty()).or(current["title"].as_str()).unwrap_or("");
    let listed: Vec<String> =
        guess["authors"].as_array().filter(|a| !a.is_empty()).or(current["authors"].as_array()).map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default();
    let authors = search_authors(&listed);
    let variants = search_titles(title);
    let author_last = last_name(&authors);
    let mut out = Map::new();
    out.insert("id".into(), current["id"].clone());
    out.insert("current".into(), current.clone());
    out.insert("variants".into(), json!(variants));

    // the book's own file first: its language decides where to look
    let read = file_lookup(file);
    let lang = book_language(current, &read);
    let foreign = lang != "eng";
    out.insert("language".into(), json!(lang));
    // the titles in the book's language, and, for a translation, the original's
    let mut own = variants.clone();
    let mut originals: Vec<String> = Vec::new();
    let add = |list: &mut Vec<String>, title: &str| {
        if !title.trim().is_empty() && !list.iter().any(|known| norm(known) == norm(title)) {
            list.push(title.trim().to_string());
        }
    };
    if lang == "fra" && !net.cancelled() {
        asking("BnF");
        let mut isbns: Vec<String> = read["isbns"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
        if let Some(isbn) = current["identifiers"]["isbn"].as_str() {
            let isbn: String = isbn.chars().filter(|c| c.is_ascii_digit() || *c == 'X').collect();
            if !isbns.contains(&isbn) {
                isbns.insert(0, isbn);
            }
        }
        let found = super::bnf::lookup(net, &own, &authors, &isbns);
        for edition in found["editions"].as_array().into_iter().flatten() {
            add(&mut own, edition["title"].as_str().unwrap_or(""));
            for original in edition["original_titles"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                add(&mut originals, original);
            }
        }
        out.insert("bnf".into(), found);
    }
    out.insert("file".into(), read);
    if foreign {
        out.insert("own_variants".into(), json!(own));
        out.insert("original_variants".into(), json!(originals));
    }

    // the bibliography of the first author ISFDB knows (a cookbook's co-author may not be there)
    let mut index = Arc::new(IsfdbIndex::default());
    for author in authors.iter().take(3) {
        index = authors_known.index(net, author);
        if !index.is_empty() || index.failed.is_some() {
            break;
        }
    }
    asking("ISFDB");
    let mut pages: HashMap<String, String> = HashMap::new();
    // a translation is found on ISFDB under its original title
    let isfdb_variants: Vec<String> = if foreign { originals.iter().chain(own.iter()).cloned().collect() } else { variants.clone() };
    let mut isfdb = match &index.failed {
        Some(why) => vec![json!({ "error": why })],
        None => isfdb_lookup(net, &index, &isfdb_variants, &mut pages),
    };
    // what to search the web for: the library's title, plus the canonical titles ISFDB gives
    let mut web_variants = variants.clone();
    for entry in &isfdb {
        if matches!(entry["type"].as_str(), Some("ESSAY" | "INTERIORART" | "COVERART" | "REVIEW")) {
            continue;
        }
        for key in ["title", "variant_of"] {
            if let Some(t) = entry[key].as_str().filter(|t| !t.is_empty())
                && !web_variants.iter().any(|known| norm(known) == norm(t))
            {
                web_variants.push(t.to_string());
            }
        }
    }
    // (the other English titles of a book: a question only for a book in English)
    if !net.cancelled() && !foreign {
        out.insert("title_variants".into(), title_variants_lookup(net, &isfdb, &pages));
    }
    // how many books the series really has: a "series" of one book is not kept as a series; and,
    // in the sagas it is part of ("Dragonlance: Raistlin Chronicles" in "Dragonlance"), the
    // book's place in the order they came out
    let series_ids: Vec<String> = isfdb.iter().filter_map(|e| e["series_id"].as_str().map(str::to_string)).fold(Vec::new(), |mut ids, id| {
        if !ids.contains(&id) {
            ids.push(id);
        }
        ids
    });
    for id in series_ids.iter().take(2) {
        if net.cancelled() {
            break;
        }
        let Some(page) = authors_known.series(net, id) else { continue };
        let size = isfdb_series_size(&page.html, &authors);
        let mut sagas: Vec<(String, Arc<SeriesPage>)> = Vec::new();
        let mut parent = page.parent.clone();
        // (a few levels at most: a saga of sagas is rare)
        while let Some((up, name)) = parent.take().filter(|_| sagas.len() < 3 && !net.cancelled()) {
            let Some(saga) = authors_known.series(net, &up) else { break };
            parent = saga.parent.clone();
            sagas.push((name, saga));
        }
        for entry in isfdb.iter_mut().filter(|e| e["series_id"].as_str() == Some(id.as_str())) {
            entry["series_count"] = json!(size);
            let places: Vec<Value> =
                sagas.iter().filter_map(|(name, saga)| saga_place(&saga.titles, entry).map(|(position, total)| json!({ "name": name, "position": position, "total": total }))).collect();
            if !places.is_empty() {
                entry["saga"] = json!(places);
            }
        }
    }
    out.insert("isfdb".into(), json!(isfdb));
    // a book in another language: its editions are searched under its own titles; the sources in
    // English (Wikipedia, Hardcover) under the original title, then its own
    let (editions, english): (Vec<String>, Vec<String>) = if foreign {
        let mut english: Vec<String> = originals.clone();
        for t in web_variants.iter().skip(variants.len()) {
            add(&mut english, t);
        }
        let mut both = english.clone();
        for t in &own {
            add(&mut both, t);
        }
        (own.clone(), if english.is_empty() { own.clone() } else { both })
    } else {
        (web_variants.clone(), web_variants.clone())
    };
    let english_known = !foreign || !originals.is_empty() || web_variants.len() > variants.len();
    out.insert("web_variants".into(), json!(editions));
    type Lookup<'a> = Box<dyn Fn() -> Value + 'a>;
    let steps: Vec<(&str, &str, Lookup)> = vec![
        ("apple", "Apple Books", Box::new(|| json!(apple_lookup(net, &editions, &authors, &index, &lang, true)))),
        ("ol", "Open Library", Box::new(|| ol_lookup(net, &editions, &author_last, &lang))),
        ("gbooks", "Google Books", Box::new(|| gbooks_lookup(net, &editions, &author_last, &lang, true))),
        // (English Wikipedia knows a book in another language by its English title only)
        (
            "wiki",
            if english_known { "Wikipedia" } else { "" },
            Box::new(|| if english_known { wiki_lookup(net, &english, &author_last) } else { json!({ "error": "not searched: no English title" }) }),
        ),
        ("hardcover", "Hardcover", Box::new(|| hardcover_lookup(net, &english, &author_last, &lang))),
    ];
    for (key, name, lookup) in steps {
        if net.cancelled() {
            break;
        }
        if !name.is_empty() {
            asking(name);
        }
        out.insert(key.into(), lookup());
    }
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_titles_and_volumes() {
        assert_eq!(norm("Alcatraz vs. the Evil Librarians"), norm("Alcatraz Versus the Evil Librarians"));
        assert_eq!(norm("The Colour of Magic"), "colour of magic");
        assert_eq!(part_number("The Book of Lost Tales, Part Two"), Some(2));
        assert_eq!(part_number("Vol. iii"), Some(3));
        assert_eq!(part_number("Mort"), None);
        assert!(same_part("Lost Tales, Part 2", "Lost Tales: Part II") && !same_part("Lost Tales, Part 2", "Lost Tales, Part 1") && !same_part("Lost Tales, Part 2", "Lost Tales"));
        assert!(same_part("Mort", "Mort, Part 9"));
        assert_eq!(title_variants("Mort [4]"), vec!["Mort"]);
        assert_eq!(title_variants("Guards! Guards! [8.5; 9]"), vec!["Guards! Guards!"]);
        assert_eq!(title_variants("The Fellowship of the Ring (The Lord of the Rings, Part 1)"), vec!["The Fellowship of the Ring"]);
        assert_eq!(title_variants("Mort (Illustrated Edition)"), vec!["Mort"]);
        assert_eq!(title_variants("Dragonflight / Dragonquest"), vec!["Dragonflight", "Dragonquest"]);
        assert_eq!(title_variants("(Illustrated)"), vec!["(Illustrated)"]);
        // a volume number in front of the title, as series files are often named
        assert_eq!(title_variants("01 Lord of the Silver Bow"), vec!["Lord of the Silver Bow"]);
        assert_eq!(title_variants("02 - Shield of the Sky [2]"), vec!["Shield of the Sky"]);
        // the series and its number in front of the title: the title alone is searched as well,
        // after the library's, for a book in English too
        assert_eq!(search_titles("Troy 01 - Lord of the Silver Bow"), vec!["Troy 01 - Lord of the Silver Bow", "Lord of the Silver Bow"]);
        assert_eq!(search_titles("Troy 03 - Fall of Kings [3]"), vec!["Troy 03 - Fall of Kings", "Fall of Kings"]);
        assert_eq!(search_titles("Lord of the Silver Bow"), vec!["Lord of the Silver Bow"]);
        assert_eq!(search_titles("Fahrenheit 451"), vec!["Fahrenheit 451"]);
        for (raw, title) in [("1 - Mort", "Mort"), ("1. Mort", "Mort"), ("#4 Mort", "Mort"), ("[04] Mort", "Mort"), ("(4) Mort", "Mort"), ("4_Mort", "Mort"), ("3.5 – Mort", "Mort")] {
            assert_eq!(strip_leading_number(raw), title, "{raw}");
        }
        // numbers that belong to the title stay
        for title in ["1984", "2001: A Space Odyssey", "12 Rules for Life", "20,000 Leagues Under the Sea", "11/22/63", "1Q84", "Fahrenheit 451", "01"] {
            assert_eq!(strip_leading_number(title), title);
        }
        assert_eq!(strip_tags("<p>A &amp; B</p><br/>C"), "A & B\n\nC");
    }

    #[test]
    fn compares_people() {
        assert!(same_person("Victor Milán", "Victor Milan"));
        assert!(same_person("George R. R. Martin", "George R.R. Martin"));
        assert!(same_person("G. R. R. Martin", "George R. R. Martin"));
        assert!(!same_person("George R. R. Martin", "George Martin"));
        assert!(!same_person("George R. R. Martin", "Martin Svolgart"));
        assert!(!same_person("Terry Pratchett", "Tony Pratchett"));
        assert!(!same_person("Homer", "Homer"));
        assert!(by_author("Neil Gaiman & Terry Pratchett", &["Terry Pratchett".to_string()]));
        assert!(!by_author("Stephen Briggs", &["Terry Pratchett".to_string()]));
        assert_eq!(last_name(&["Ursula K. Le Guin".to_string()]), "Guin");
        let people = |text: &str| search_authors(&[text.to_string()]);
        assert_eq!(people("Terry Pratchett| Stephen Briggs| Tina Hannan"), vec!["Terry Pratchett", "Stephen Briggs", "Tina Hannan"]);
        assert_eq!(people("Terry Pratchett, Stephen Briggs"), vec!["Terry Pratchett", "Stephen Briggs"]);
        assert_eq!(people("Pratchett, Terry"), vec!["Terry Pratchett"]);
        assert_eq!(people("Denning| Troy"), vec!["Troy Denning"]);
        assert_eq!(people("Le Guin, Ursula"), vec!["Le Guin, Ursula"]);
        assert_eq!(people("Neil Gaiman & Terry Pratchett"), vec!["Neil Gaiman", "Terry Pratchett"]);
        assert_eq!(people("Ursula K. Le Guin"), vec!["Ursula K. Le Guin"]);
        assert_eq!(search_authors(&["Terry Pratchett".to_string(), "Terry Pratchett; Ian Stewart".to_string()]), vec!["Terry Pratchett", "Ian Stewart"]);
    }

    #[test]
    fn reads_isfdb_pages() {
        let page = r#"<a href="https://www.isfdb.org/cgi-bin/title.cgi?1234" dir="ltr">Mort</a> <a href="/cgi-bin/title.cgi?99" dir="ltr">The Chronicles of Pern: First Fall</a>
            <a href="/cgi-bin/title.cgi?1234" dir="ltr">Mort</a> <a href="/cgi-bin/title.cgi?77" dir="ltr">Mort</a>"#;
        let index = IsfdbIndex::parse(page);
        assert_eq!(index.len(), 2);
        assert_eq!(index.get("mort"), ["1234".to_string(), "77".to_string()]);
        assert!(index.knows("chronicles of pern first fall") && !index.knows("sourcery"));
        let record = isfdb_record(
            "1234",
            "<div>Author Directory</div><b>Title:</b> Mort<br><b>Author:</b> <a>Terry Pratchett</a><br><b>Date:</b> 1987-11-12<br><b>Type:</b> NOVEL<br><b>Series:</b> <a>Discworld</a><br><b>Series Number:</b> 4<br><b>Language:</b> English<br>",
        );
        assert_eq!(record["title"], "Mort");
        assert_eq!(record["authors"], json!(["Terry Pratchett"]));
        assert_eq!((record["date"].as_str(), record["type"].as_str(), record["series"].as_str(), record["series_number"].as_str()), (Some("1987-11-12"), Some("NOVEL"), Some("Discworld"), Some("4")));
        assert!(record["variant_of"].is_null());

        // a book published under two titles: the work's page lists the others
        let work = isfdb_work(
            "1653",
            "<li><b>Title:</b> Harry Potter &amp; the Philosopher's Stone\n<li><b>Date:</b> 1997-06-26\n<span>Other Titles</span><table><tr><td class=\"variants\"><table>\
             <tr><td>Date</td><td>Title</td></tr>\
             <tr><td>1998-09-00</td><td><a href=\"x\">Harry Potter and the Sorcerer's Stone</a></td></tr>\
             <tr><td>1999-00-00</td><td>Harry Potter à l'école des sorciers [as by J. K. Rowling]</td></tr></table></td></tr></table>",
        );
        assert_eq!((work["title"].as_str(), work["date"].as_str()), (Some("Harry Potter & the Philosopher's Stone"), Some("1997-06-26")));
        assert!(work["parent"].is_null());
        assert_eq!(work["variants"], json!([{ "year": "1998", "title": "Harry Potter and the Sorcerer's Stone" }, { "year": "1999", "title": "Harry Potter à l'école des sorciers" }]));
        let variant = isfdb_work("9", "<b>Title:</b> The Sorcerer's Stone<br><b>Variant Title of:</b> <a href=\"https://www.isfdb.org/cgi-bin/title.cgi?1653\">x</a><br>");
        assert_eq!(variant["parent"], "1653");
    }

    #[test]
    fn counts_the_books_of_a_series() {
        let authors = vec!["George Orwell".to_string()];
        let page = r#"<ul><li> 1 <a class = "italic" href="https://www.isfdb.org/cgi-bin/title.cgi?15862" dir="ltr">Nineteen Eighty-Four</a> (<b>1949</b>)
 <b>by</b>
 <a href="https://www.isfdb.org/cgi-bin/ea.cgi?221" dir="ltr">George Orwell</a>
 <b>Translation:</b> <a class="italic" href="https://www.isfdb.org/cgi-bin/title.cgi?1581452" dir="ltr">1984</a> [German] (<b>1950</b>)
 <b>Variant:</b> <a class="italic" href="https://www.isfdb.org/cgi-bin/title.cgi?2486" dir="ltr">1984</a> (<b>1950</b>)
<li> <a class = "italic" href="https://www.isfdb.org/cgi-bin/title.cgi?1758016" dir="ltr">Appendix: The Principles of Newspeak</a> (<b>1949</b>) <b>[SF]</b>
 <b>by</b>
 <a href="https://www.isfdb.org/cgi-bin/ea.cgi?221" dir="ltr">George Orwell</a>
<li> <a class = "italic" href="https://www.isfdb.org/cgi-bin/title.cgi?3219547" dir="ltr">Julia</a> (<b>2023</b>)
 <b>by</b>
 <a href="https://www.isfdb.org/cgi-bin/ea.cgi?999" dir="ltr">Sandra Newman</a></ul>"#;
        // one novel by Orwell; the appendix is a short piece, "Julia" is by somebody else
        assert_eq!(isfdb_series_size(page, &authors), 1);
        assert_eq!(isfdb_series_size(page, &["Sandra Newman".to_string()]), 1);
        let two = page.replace("Sandra Newman", "George Orwell");
        assert_eq!(isfdb_series_size(&two, &authors), 2);
        assert_eq!(isfdb_series_size("<p>nothing</p>", &authors), 0);
    }

    #[test]
    fn finds_a_books_place_in_its_saga() {
        // as ISFDB writes a saga's page: its sub-series inside, stories, translations, an omnibus
        let page = r#"<li><b>Sub-series of:</b> <a href="https://www.isfdb.org/cgi-bin/pe.cgi?1" dir="ltr">Krynn &amp; Beyond</a>
<ul><li> <a href="https://www.isfdb.org/cgi-bin/pe.cgi?2169" dir="ltr">Dragonlance</a><ul>
<li> <a class = "italic" href="https://www.isfdb.org/cgi-bin/title.cgi?649825" dir="ltr">The Test of the Twins</a> (<b>1984</b>) <b>[SF]</b> <b>by</b> <a href="https://www.isfdb.org/cgi-bin/ea.cgi?671" dir="ltr">Margaret Weis</a>
<li> 1 <a class = "italic" href="https://www.isfdb.org/cgi-bin/title.cgi?100" dir="ltr">Dragons of Autumn Twilight</a> (<b>1984</b>) <b>by</b> <a href="https://www.isfdb.org/cgi-bin/ea.cgi?671" dir="ltr">Margaret Weis</a>
 also appeared as:<ul><li> <b>Translation:</b> <div class="tooltip tooltipright"><a class="italic" href="https://www.isfdb.org/cgi-bin/title.cgi?101" dir="ltr">L'Automne</a></div> [French] (<b>1990</b>)</ul>
<li> <a href="https://www.isfdb.org/cgi-bin/pe.cgi?7915" dir="ltr">Dragonlance: Raistlin Chronicles</a><ul>
<li> 1 <a class = "italic" href="https://www.isfdb.org/cgi-bin/title.cgi?24000" dir="ltr">The Soulforge</a> (<b>1998</b>) <b>by</b> <a href="https://www.isfdb.org/cgi-bin/ea.cgi?671" dir="ltr">Margaret Weis</a>
<li> 2 <a class = "italic" href="https://www.isfdb.org/cgi-bin/title.cgi?25933" dir="ltr">Brothers in Arms</a> (<b>1999</b>) <b>by</b> <a href="https://www.isfdb.org/cgi-bin/ea.cgi?2" dir="ltr">Don Perrin</a>
<li> <a class = "italic" href="https://www.isfdb.org/cgi-bin/title.cgi?30000" dir="ltr">The Raistlin Chronicles</a> (<b>2010</b>) <b>[O]</b> <b>by</b> <a href="https://www.isfdb.org/cgi-bin/ea.cgi?2" dir="ltr">Don Perrin</a>
</ul>
<li> 2 <a class = "italic" href="https://www.isfdb.org/cgi-bin/title.cgi?200" dir="ltr">Dragons of Winter Night</a> (<b>1985</b>) <b>by</b> <a href="https://www.isfdb.org/cgi-bin/ea.cgi?671" dir="ltr">Margaret Weis</a>
<li> <a class = "italic" href="https://www.isfdb.org/cgi-bin/title.cgi?300" dir="ltr">The Magic of Krynn</a> (<b>1987</b>) <b>[A]</b> <b>by</b> <a href="https://www.isfdb.org/cgi-bin/ea.cgi?671" dir="ltr">Margaret Weis</a>
<li> <a class = "italic" href="https://www.isfdb.org/cgi-bin/title.cgi?400" dir="ltr">Dragons of a Fallen Sun</a> (<b>2000</b>) <b>by</b> <a href="https://www.isfdb.org/cgi-bin/ea.cgi?671" dir="ltr">Margaret Weis</a>
</ul></ul>"#;
        assert_eq!(isfdb_parent(page), Some(("1".to_string(), "Krynn & Beyond".to_string())));
        let titles = isfdb_series_titles(page);
        let years: Vec<(&str, u32)> = titles.iter().map(|t| (t.title.as_str(), t.year)).collect();
        assert_eq!(
            years,
            vec![
                ("Dragons of Autumn Twilight", 1984),
                ("The Soulforge", 1998),
                ("Brothers in Arms", 1999),
                ("Dragons of Winter Night", 1985),
                ("The Magic of Krynn", 1987),
                ("Dragons of a Fallen Sun", 2000)
            ]
        );
        // in the order they came out: 1984, 1985, 1987, 1998, 1999, 2000
        assert_eq!(saga_place(&titles, &json!({ "id": "25933", "title": "Brothers in Arms" })), Some((5, 6)));
        // found by its title when ISFDB gave another number (a variant title)
        assert_eq!(saga_place(&titles, &json!({ "id": "9", "title": "Raistlin's Brother", "variant_of": "The Soulforge" })), Some((4, 6)));
        assert_eq!(saga_place(&titles, &json!({ "id": "9", "title": "Elsewhere" })), None);
        assert_eq!(isfdb_parent("<p>no parent</p>"), None);
    }

    #[test]
    fn leaves_other_works_out_of_apple() {
        assert!(apple_other_work("1984: The Graphic Novel", "eng"));
        assert!(apple_other_work("1984 (Deutsch)", "eng"));
        assert!(apple_other_work("1984 (edición definitiva avalada por The Orwell Estate)", "eng"));
        assert!(apple_other_work("1984 (Resimli Yeni Çeviri)", "eng"));
        assert!(!apple_other_work("1984", "eng"));
        assert!(!apple_other_work("Nineteen Eighty-Four (Penguin Modern Classics)", "eng"));
        let orwell = vec!["George Orwell".to_string()];
        assert!(other_people("George Orwell & Fido Nesti", &orwell));
        assert!(other_people("George Orwell, Batuhan Köse & Özlem Pillik", &orwell));
        assert!(!other_people("George Orwell", &orwell));
    }

    #[test]
    fn matches_apple_titles() {
        let index = IsfdbIndex::parse(r#"<a href="/cgi-bin/title.cgi?1" dir="ltr">Lowball</a>"#);
        assert!(apple_title_ok("Acorna", "Acorna: The Unicorn Girl", &index, "eng"));
        assert!(apple_title_ok("Aces Abroad", "Wild Cards: Aces Abroad", &index, "eng"));
        assert!(apple_title_ok("Mort", "Mort", &index, "eng"));
        assert!(!apple_title_ok("Wild Cards", "Wild Cards: Lowball", &index, "eng"));
        assert!(!apple_title_ok("Wild Cards", "Wild Cards (Tome 1)", &index, "eng"));
        assert!(!apple_title_ok("Mort", "Sourcery", &index, "eng"));
    }

    #[test]
    fn reads_wikipedia_infoboxes() {
        assert_eq!(wiki_date("{{Start date|1987|11|12|df=y}}"), (Some("1987".into()), Some(11)));
        assert_eq!(wiki_date("{{Publication date|2004}}"), (Some("2004".into()), None));
        assert_eq!(wiki_date("12 November 1987 <ref>x</ref>"), (Some("1987".into()), Some(11)));
        assert_eq!(wiki_date("unknown"), (None, None));
        assert_eq!(wiki_text("[[Victor Gollancz Ltd|Gollancz]] '''bold''' {{small|x}}<br/>next"), "Gollancz bold \nnext");
        let wikitext = "{{Short description|x}}\n{{Infobox book\n| name = Mort\n| author = [[Terry Pratchett]]\n| series = ''[[Discworld]]''<br />4th novel\n| publisher = [[Victor Gollancz Ltd|Gollancz]]\n| release_date = 12 November 1987\n| isbn = 0-575-04171-4\n| preceded_by = [[Equal Rites]]\n| followed_by = [[Sourcery]]\n}}\n'''Mort''' is a novel.";
        let record = wiki_record("Mort", wikitext, "Pratchett").unwrap();
        assert_eq!((record["year"].as_str(), record["month"].as_u64(), record["publisher"].as_str()), (Some("1987"), Some(11), Some("Gollancz")));
        assert_eq!((record["followed_by"].as_str(), record["isbn"].as_str()), (Some("Sourcery"), Some("0-575-04171-4")));
        // the page of another author's book of the same name is not ours
        assert!(wiki_record("Mort", wikitext, "Gaiman").is_none());
        assert!(wiki_record("Mort", "'''Mort''' is a town.", "Pratchett").is_none());
    }

    #[test]
    fn reads_the_text_of_a_book() {
        let mut text = String::from("MORT\nTerry Pratchett\n\nFirst published in Great Britain 1987\nCopyright © Terry Pratchett 1987\nISBN 978-0-552-13106-3\nAll rights reserved\n");
        for _ in 0..400 {
            text.push_str("This is the story of the day that he was said to have had it with her and of the things they did not do.\n");
        }
        let excerpt = file_excerpt("EPUB", &text, &["eng".to_string()]);
        assert_eq!(excerpt["isbns"], json!(["9780552131063"]));
        assert_eq!(excerpt["text_language"], "eng");
        assert_eq!(excerpt["declared_languages"], json!(["eng"]));
        assert!(excerpt["head"].as_str().unwrap().starts_with("MORT\nTerry Pratchett"));
        assert!(excerpt["copyright_snippets"].as_array().unwrap().iter().any(|s| s == "Copyright © Terry Pratchett 1987"));
        assert_eq!(text_language("trop court"), None);
        let french = "Il est dans la maison et elle était avec un homme qui pour le dire ne sait pas que les jours sont des nuits. ".repeat(60);
        assert_eq!(text_language(&french), Some("fra"));
    }

    #[test]
    fn books_in_french() {
        assert_eq!(title_variants("Le Roi de fer |1]"), vec!["Le Roi de fer"]);
        assert_eq!(after_series_number("Skyward 1 - Vers les étoiles").as_deref(), Some("Vers les étoiles"));
        assert_eq!(after_series_number("Skyward 2,5 - Missions stellaires").as_deref(), Some("Missions stellaires"));
        assert_eq!(after_series_number("Les Lames du Cardinal"), None);
        assert_eq!(after_series_number("2048"), None);
        let current = json!({ "languages": ["fra"] });
        assert_eq!(book_language(&current, &Value::Null), "fra");
        assert_eq!(book_language(&current, &json!({ "text_language": "eng" })), "eng");
        assert_eq!(book_language(&json!({}), &json!({ "declared_languages": ["fr-FR"] })), "fra");
        assert_eq!(book_language(&json!({}), &Value::Null), "eng");
        assert_eq!((apple_stores("fra"), apple_stores("eng"), two_letters("fra"), ol_language("fra")), (&["fr"][..], &["us", "gb"][..], "fr", "/languages/fre".to_string()));
        // in French, a volume's edition is the book, not a translation
        let index = IsfdbIndex::default();
        assert!(apple_title_ok("Vers les étoiles", "Vers les étoiles (Skyward, Tome 1)", &index, "fra"));
        assert!(!apple_title_ok("Wild Cards", "Wild Cards (Tome 1)", &index, "eng"));
        assert!(!apple_other_work("Mortimer (édition française)", "fra") && apple_other_work("1984 (French Edition)", "eng"));
        assert!(apple_other_work("La Horde du Contrevent (bande dessinée)", "fra"));
    }

    fn quick_net(cancel: Arc<AtomicBool>) -> Net {
        let mut net = Net::new(cancel, None, None);
        net.retry = Retry { error_wait: |_| Duration::from_millis(10), status_wait: |_, _| Duration::from_millis(10), ..RETRY };
        net
    }

    #[test]
    fn a_not_found_is_asked_once() {
        let server = crate::net::testing::serve(|_| (404, "{}"));
        assert_eq!(quick_net(Arc::default()).get(Service::Bnf, &server.url), Err("HTTP 404".to_string()));
        assert_eq!(server.count(), 1);
    }

    // On 2026-12-25 ISFDB answered 403 to every page (a check that a person is there), and the batch
    // kept "site down" of it.
    #[test]
    fn a_refusal_of_isfdb_is_kept_as_it_was_given() {
        let server = crate::net::testing::serve(|_| (403, "<title>Just a moment...</title>"));
        let _standing = crate::net::testing::stand_in_for_the_internet(&server.url);
        let cancel = Arc::new(AtomicBool::new(false));
        // the author's page is asked before ISFDB is named: stopped there, no other source is
        let stop = |source: &str| cancel.store(source == "ISFDB", std::sync::atomic::Ordering::Relaxed);
        let current = json!({ "id": 1, "title": "Mort", "authors": ["Terry Pratchett"], "languages": ["eng"] });
        let found = collect_book(&quick_net(cancel.clone()), &Authors::default(), &current, None, &stop);
        assert_eq!((&found["isfdb"], server.count()), (&json!([{ "error": "HTTP 403" }]), 1));
        // an author it has no page for is no failure
        let unknown = crate::net::testing::serve(|_| (404, "no such author"));
        let _standing = crate::net::testing::stand_in_for_the_internet(&unknown.url);
        assert_eq!(isfdb_author(&quick_net(Arc::default()), "Ada Vale").failed, None);
    }

    #[test]
    fn a_busy_service_is_asked_three_times() {
        let server = crate::net::testing::serve(|n| if n < 3 { (503, "{}") } else { (200, "[1]") });
        assert_eq!(quick_net(Arc::default()).get_json(Service::Bnf, &server.url), Ok(json!([1])));
        assert_eq!(server.count(), 3);
        let always = crate::net::testing::serve(|_| (500, "{}"));
        assert_eq!(quick_net(Arc::default()).get(Service::Bnf, &always.url), Err("HTTP 500".to_string()));
        assert_eq!(always.count(), 3);
    }

    #[test]
    fn a_cancel_stops_the_wait_before_another_try() {
        let server = crate::net::testing::serve(|_| (503, "{}"));
        let cancel = Arc::new(AtomicBool::new(false));
        // the real patience: two seconds before the second try
        let net = Net::new(cancel.clone(), None, None);
        let flag = cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            flag.store(true, std::sync::atomic::Ordering::Relaxed);
        });
        let began = std::time::Instant::now();
        assert_eq!(net.get(Service::Bnf, &server.url), Err("cancelled".to_string()));
        assert!(began.elapsed() < Duration::from_secs(1), "{:?}", began.elapsed());
        assert_eq!(server.count(), 1);
    }
}
