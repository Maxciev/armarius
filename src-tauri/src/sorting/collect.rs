//! Collecting what the sources say about a book: ISFDB (its file, `super::isfdb`), Apple Books, Open Library, Google Books,
//! Wikipedia, Hardcover, the national catalogue of the book's language and the book's own file.
//!
//! The book's language is read first (its text, else its file, else its card) and decides where
//! to look: Apple's store of that language, Google Books and Open Library editions in it, the
//! national catalogue (`super::catalogue`: the BnF for French, OPAC SBN for Italian, the DNB for German, the BNE for Spanish, the Biblioteka Narodowa for Polish). Sources in English (ISFDB, Wikipedia, Hardcover) are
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

use super::isfdb::{Authors, IsfdbIndex};
use super::text::{head, norm as base_norm};
use crate::bookfile;
use crate::net::{Client, Failure, Reply, Retry, USER_AGENT};
use crate::z3950::{self, Door, Patience, Query, Session};
use fancy_regex::Regex as FancyRegex;
use regex::Regex;
use serde_json::{Map, Value, json};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::Duration;
use unicode_normalization::UnicodeNormalization;

/// The services asked, each with the shortest pause between two requests it tolerates.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Service {
    Apple,
    OpenLibrary,
    OpenLibraryCovers,
    GoogleBooks,
    Wikipedia,
    Hardcover,
    AppleImages,
    GoogleImages,
    Bnf,
    Sbn,
    Dnb,
    Bne,
    BnPl,
}

impl Service {
    fn pause(self) -> Duration {
        Duration::from_millis(match self {
            Service::Apple => 3300, // the iTunes Search API tolerates about 20 calls a minute
            Service::OpenLibrary => 600,
            Service::OpenLibraryCovers => 150,
            Service::GoogleBooks => 1000,
            Service::Wikipedia => 1500, // beyond that Wikipedia answers "too many requests"
            Service::Hardcover => 1200, // announced limit: 60 requests a minute
            Service::Bnf => 1000,       // no limit published: one request a second at most
            Service::Sbn => 1000,       // the same
            Service::Dnb => 2000,       // none published, but it says "too many requests" now and then
            Service::Bne => 10_000,     // what its robots.txt asks: hence one question a book
            Service::BnPl => 1000,      // none published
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
    /// The line kept open to a catalogue asked by Z39.50, from one book to the next.
    line: Mutex<Line>,
    /// A service asked by `get_soon` did not answer the last time: the next question waits less.
    silent: AtomicBool,
}

#[derive(Default)]
struct Line {
    session: Option<Session>,
    /// It did not answer the last time, after every try: the next question waits less.
    silent: bool,
}

/// How long a catalogue asked by Z39.50 is given to send something, and how many tries it has.
/// OPAC SBN answers in a tenth of a second or not at all: the first search after a rest is often
/// lost, and the same one on a new line answered (measured on 2026-12-30).
const LINE_SILENCE: Duration = Duration::from_secs(5);
const LINE_TRIES: usize = 4;

/// How long a catalogue asked by `get_soon` is given to answer, and once it was silent. The BNE takes
/// 0.2 to 4 seconds, the Biblioteka Narodowa 0.2 to 3 (measured on 2026-12-30).
const SOON: Duration = Duration::from_secs(8);
const SOONER: Duration = Duration::from_secs(5);
/// One more try, when it says "later" alone: a silence is not waited for twice.
const RETRY_SOON: Retry = Retry { after_error: 1, after_status: 2, error_wait: |_| Duration::ZERO, status_wait: |_, asked| Duration::from_secs(asked.unwrap_or(5).clamp(2, 20)) };

impl Net {
    pub fn new(cancel: Arc<AtomicBool>, hardcover_token: Option<String>, google_books_key: Option<String>) -> Self {
        Net {
            client: Client::new(Duration::from_secs(30), Some(cancel)),
            retry: RETRY,
            hardcover_token,
            google_books_key: google_books_key.filter(|k| !k.trim().is_empty()),
            line: Mutex::default(),
            silent: AtomicBool::new(false),
        }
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
        self.ask_within(service, url, max_bytes, retry, None)
    }

    /// The same, each try given `within` in place of the client's own patience.
    fn ask_within(&self, service: Service, url: &str, max_bytes: Option<u64>, retry: &Retry, within: Option<Duration>) -> Result<(u16, Vec<u8>, Option<u64>), String> {
        let asked = self.client.ask(service, service.pause(), retry, |agent| {
            let request = agent.get(url);
            let request = match within {
                Some(_) => request.config().timeout_global(within).build(),
                None => request,
            };
            let mut response = request.header("User-Agent", USER_AGENT).header("Accept", "*/*").call().map_err(|e| e.to_string())?;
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

    /// GET from a service a book does not wait long for: when it does not answer, the book goes on
    /// with the other sources.
    pub(super) fn get_soon(&self, service: Service, url: &str) -> Result<Vec<u8>, String> {
        let within = if self.silent.load(Ordering::Relaxed) { SOONER } else { SOON };
        let asked = self.ask_within(service, url, None, &RETRY_SOON, Some(within));
        if !self.cancelled() {
            self.silent.store(asked.is_err(), Ordering::Relaxed);
        }
        match asked? {
            (200..=299, bytes, _) => Ok(bytes),
            (status, _, _) => Err(format!("HTTP {status}")),
        }
    }

    pub fn get_json(&self, service: Service, url: &str) -> Result<Value, String> {
        serde_json::from_slice(&self.get(service, url)?).map_err(|e| e.to_string())
    }

    /// The records a catalogue asked by Z39.50 finds, `most` at most: on the line kept, else on a new
    /// one, by another of its ports at each try. And how many there are.
    pub(super) fn records(&self, service: Service, door: &Door, query: &Query, most: u32) -> Result<(u32, Vec<Vec<u8>>), String> {
        let mut line = self.line.lock().unwrap_or_else(PoisonError::into_inner);
        let patience = Patience { silence: LINE_SILENCE, cancelled: &|| self.cancelled() };
        let mut why = String::new();
        for n in 0..if line.silent { 1 } else { LINE_TRIES } {
            if !self.client.turn(service, service.pause()) {
                return Err(z3950::CANCELLED.into());
            }
            let session = line.session.take().map_or_else(|| Session::open(door, n, &patience), Ok);
            match session.and_then(|mut session| session.records(query, most, 20, &patience).map(|records| (session, records))) {
                Ok((session, records)) => {
                    *line = Line { session: Some(session), silent: false };
                    return Ok(records);
                }
                Err(e) if e == z3950::CANCELLED => return Err(e),
                Err(e) => why = e,
            }
        }
        line.silent = true;
        Err(why)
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
        "pol" => &["pl"],
        // Not Russia's, Ukraine's, Turkey's, Korea's, Taiwan's, the Emirates' nor Israel's: they
        // answer, but sell next to nothing in their language, where the American one has it
        // (measured on 2026-12-30, docs/CATALOGUES.md)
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

/// The languages written in Latin letters this can tell: the most frequent small words of each,
/// enough to tell the language of a whole novel; and, where a neighbour has many of the same,
/// some that are its own ("" when no neighbour was taken for it). Without them Catalan is taken
/// for Spanish, Galician for Portuguese or Spanish, Afrikaans for Dutch.
const SMALL_WORDS: [(&str, &str, &str); 9] = [
    ("eng", "the and of to was he that it his her you she had with for not but they said", ""),
    ("fra", "le la les et de des un une est que il elle pas dans qui pour sur avec était", ""),
    ("spa", "el la los las y de que en un una no se por con para era", "con su más"),
    ("deu", "der die das und ist nicht ich sie er es ein eine mit zu den sich war", ""),
    ("ita", "il la che di e non un una per è del della con sono era", ""),
    ("pol", "i w nie na się że z to jest do jak ale co", "się nie"),
    // (not "a", "o" and "e": Czech and Hungarian have them too)
    ("por", "de que não um uma do da em os as se com por para no na mais como ao eu", "não uma em ao"),
    // (not "die", German's and Afrikaans's)
    ("nld", "de het een en van ik niet dat hij was in te zijn is op met voor er ze maar", "een niet zijn voor"),
    ("tur", "ve bir bu da de için çok ne o gibi daha sonra kadar var yok ben mi ki değil diye her", "ve için gibi çok"),
];

/// How much of the text its language's small words are at least, how many times those of the
/// second language, and how much of it are the words no neighbour has. On the texts of
/// docs/CATALOGUES.md, a true language had 8.3 % at the least, and 1.35 times the second (verse
/// of the thirteenth century; 1.58 for the others).
const FLOOR: f64 = 0.08;
const LEAD: f64 = 1.3;
const OWN_FLOOR: f64 = 0.01;

/// The language the text is written in, from the heart of the book (past the front matter): its
/// script says it, or its small words. None when it is not sure, or not a language known here:
/// what the file declares is then believed.
pub fn text_language(text: &str) -> Option<&'static str> {
    let start = text.chars().count() / 10;
    let sample = text.chars().skip(start).take(200_000).collect::<String>().to_lowercase();
    match Letters::of(&sample).language(&sample) {
        Script::Says(language) => language,
        Script::Latin => language_of_words(&sample),
    }
}

fn language_of_words(sample: &str) -> Option<&'static str> {
    let words: Vec<&str> = re!(r"\w+").find_iter(sample).map(|m| m.as_str()).collect();
    if words.len() < 500 {
        return None;
    }
    let share = |list: &str| {
        let small: Vec<&str> = list.split(' ').collect();
        words.iter().filter(|w| small.contains(w)).count() as f64 / words.len() as f64
    };
    let mut shares: Vec<(f64, &str, &str)> = SMALL_WORDS.iter().map(|(language, small, own)| (share(small), *language, *own)).collect();
    shares.sort_by(|a, b| b.0.total_cmp(&a.0));
    let (first, language, own) = shares[0];
    (first >= FLOOR && first >= LEAD * shares[1].0 && (own.is_empty() || share(own) >= OWN_FLOOR)).then_some(language)
}

/// What the letters of a text say of its language.
enum Script {
    /// This one, or one not known here (Persian, Bulgarian).
    Says(Option<&'static str>),
    /// Latin letters, or too few of any: the words are to be read.
    Latin,
}

/// How many letters of each script a text has.
#[derive(Default)]
struct Letters {
    all: usize,
    hebrew: usize,
    arabic: usize,
    /// Of the Arabic script, letters Arabic does not write: Persian's, Urdu's, Kurdish's.
    not_arabic: usize,
    han: usize,
    kana: usize,
    hangul: usize,
    cyrillic: usize,
    /// і, ї, є, ґ: Ukrainian. (Russian had і too, before 1918.)
    ukrainian: usize,
    /// ї, є, ґ, and those of neither Russian nor Ukrainian: Belarusian, Serbian, Kazakh.
    not_russian: usize,
    /// ы, э, ъ, ё: Russian, not Ukrainian.
    russian: usize,
    /// ы alone, which Bulgarian lacks.
    yery: usize,
}

/// Fewer letters than this say nothing (a file that holds a title and pictures).
const LEAST_LETTERS: usize = 300;

impl Letters {
    fn of(sample: &str) -> Letters {
        let mut n = Letters::default();
        for c in sample.chars().filter(|c| c.is_alphabetic()) {
            n.all += 1;
            match c {
                '\u{0590}'..='\u{05FF}' | '\u{FB1D}'..='\u{FB4F}' => n.hebrew += 1,
                '\u{0600}'..='\u{06FF}' | '\u{0750}'..='\u{077F}' | '\u{FB50}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFE}' => {
                    n.arabic += 1;
                    n.not_arabic += usize::from("پچژگٹڈڑںےەێۆۇۈې".contains(c));
                }
                '\u{3041}'..='\u{30FF}' | '\u{31F0}'..='\u{31FF}' | '\u{FF66}'..='\u{FF9F}' => n.kana += 1,
                '\u{1100}'..='\u{11FF}' | '\u{3131}'..='\u{318E}' | '\u{AC00}'..='\u{D7A3}' => n.hangul += 1,
                '\u{3005}' | '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}' | '\u{20000}'..='\u{3FFFF}' => n.han += 1,
                '\u{0400}'..='\u{052F}' => {
                    n.cyrillic += 1;
                    n.ukrainian += usize::from("іїєґ".contains(c));
                    n.russian += usize::from("ыэъё".contains(c));
                    n.yery += usize::from(c == 'ы');
                    n.not_russian += usize::from(!matches!(c, 'а'..='я' | 'ё' | 'і' | 'ѣ' | 'ѳ' | 'ѵ'));
                }
                _ => {}
            }
        }
        n
    }

    fn language(&self, sample: &str) -> Script {
        let most = |letters: usize| letters >= LEAST_LETTERS && 2 * letters > self.all;
        let asian = self.han + self.kana + self.hangul;
        // `part` is at least so many thousandths of `whole`
        let at_least = |part: usize, thousandths: usize, whole: usize| 1000 * part >= thousandths * whole;
        let told = if most(self.hebrew) {
            // (Yiddish has the same letters: "and", "is", "of", "the")
            let words: Vec<&str> = re!(r"\w+").find_iter(sample).map(|m| m.as_str()).collect();
            let yiddish = words.iter().filter(|w| ["און", "איז", "פון", "די", "דער"].contains(w)).count();
            (!at_least(yiddish, 30, words.len())).then_some("heb")
        } else if most(self.arabic) {
            (!at_least(self.not_arabic, 5, self.arabic)).then_some("ara")
        } else if most(asian) {
            // Japanese and older Korean are written with Han characters too, Chinese with nothing else
            if at_least(self.hangul, 100, asian) && self.hangul > self.kana {
                Some("kor")
            } else if at_least(self.kana, 100, asian) {
                Some("jpn")
            } else {
                Some("zho")
            }
        } else if most(self.cyrillic) {
            if at_least(self.ukrainian, 30, self.cyrillic) && self.ukrainian > 5 * self.russian {
                Some("ukr")
            } else {
                (at_least(self.yery, 5, self.cyrillic) && !at_least(self.not_russian, 5, self.cyrillic)).then_some("rus")
            }
        } else {
            return Script::Latin;
        };
        Script::Says(told)
    }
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
    if let Some(national) = super::catalogue::of_language(&lang).filter(|_| !net.cancelled()) {
        asking(national.name);
        let mut isbns: Vec<String> = read["isbns"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
        if let Some(isbn) = current["identifiers"]["isbn"].as_str() {
            let isbn: String = isbn.chars().filter(|c| c.is_ascii_digit() || *c == 'X').collect();
            if !isbns.contains(&isbn) {
                isbns.insert(0, isbn);
            }
        }
        let found = national.ask(net, &own, &authors, &isbns);
        // (the original title most of its editions agree on, first)
        add(&mut originals, found["original_title"].as_str().unwrap_or(""));
        for edition in found["editions"].as_array().into_iter().flatten() {
            add(&mut own, edition["title"].as_str().unwrap_or(""));
            for original in edition["original_titles"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                add(&mut originals, original);
            }
        }
        out.insert("catalogue".into(), found);
    }
    out.insert("file".into(), read);
    if foreign {
        out.insert("own_variants".into(), json!(own));
        out.insert("original_variants".into(), json!(originals));
    }

    // the bibliography of the first author ISFDB knows (a cookbook's co-author may not be there)
    asking("ISFDB");
    let index = authors_known.index(&authors);
    // a translation is found on ISFDB under its original title
    let isfdb_variants: Vec<String> = if foreign { originals.iter().chain(own.iter()).cloned().collect() } else { variants.clone() };
    let isfdb = authors_known.records(&index, &authors, &isfdb_variants);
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
    if !foreign {
        out.insert("title_variants".into(), authors_known.title_variants(&isfdb));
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
        let index = IsfdbIndex::of_titles(&["Lowball"]);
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

    /// A few plain sentences in each language, said again until they are as long as a book.
    fn told(sentences: &str) -> Option<&'static str> {
        text_language(&format!("{sentences}\n").repeat(60))
    }

    #[test]
    fn tells_dutch_from_spanish_and_portuguese_from_nothing() {
        // "de" and "en", two of Dutch's commonest words, are Spanish ones
        assert_eq!(
            told(
                "De stad ligt aan de monding van de rivier en telt een miljoen inwoners. In de middeleeuwen kwamen de kooplieden uit de steden van de kust en de dorpen van de vlakte naar de markt, en de haven werd een van de grootste van Europa. Het oude centrum is niet groot, maar de kerken en de pakhuizen zijn beroemd."
            ),
            Some("nld")
        );
        assert_eq!(
            told(
                "O velho não respondeu logo. Olhou para o mar, que estava calmo, e disse que uma tempestade viria antes da noite. A mulher ficou em silêncio; não sabia se devia acreditar, mas foi com ele até ao porto, onde os barcos dos pescadores já tinham voltado."
            ),
            Some("por")
        );
    }

    #[test]
    fn tells_the_seventeen_languages_of_the_window() {
        for (language, sentences) in [
            ("eng", "The old man did not answer at once. He looked at the sea, and said that it was calm, but that they had to go before the night. She was not sure that he was right."),
            (
                "fra",
                "Le vieil homme ne répondit pas tout de suite. Il regarda la mer, qui était calme, et dit que la tempête viendrait avant la nuit. Elle ne savait pas si elle devait le croire, et le suivit sur le port.",
            ),
            (
                "deu",
                "Der alte Mann antwortete nicht sofort. Er sah auf das Meer, das ruhig war, und sagte, die Nacht werde einen Sturm bringen. Sie wusste nicht, ob sie ihm glauben sollte, und ging mit ihm zu den Booten.",
            ),
            (
                "spa",
                "El viejo no respondió enseguida. Miró el mar, que estaba en calma, y dijo que una tormenta llegaría antes de la noche. La mujer no sabía si creerle, pero fue con su hijo por las calles del puerto.",
            ),
            (
                "ita",
                "Il vecchio non rispose subito. Guardò il mare, che era calmo, e disse che la tempesta sarebbe arrivata prima della notte. La donna non sapeva se credergli, e andò con lui per le vie del porto.",
            ),
            (
                "pol",
                "Stary człowiek nie odpowiedział od razu. Spojrzał na morze i powiedział, że to jest cisza, ale że w nocy przyjdzie burza. Kobieta nie wiedziała, co myśleć, i poszła z nim do portu, jak się umówili.",
            ),
            (
                "tur",
                "Yaşlı adam hemen cevap vermedi. Denize baktı ve bu gece bir fırtına çıkacağını söyledi. Kadın ne diyeceğini bilmiyordu, ama onun için çok korkuyordu; sonra o da limana gitti ve bir daha konuşmadı.",
            ),
            (
                "rus",
                "Старик ответил не сразу. Он посмотрел на море, которое было спокойным, и сказал, что буря придёт к ночи. Женщина не знала, верить ли ему, и пошла с ним в порт, где были рыбаки. Это был обычный вечер.",
            ),
            (
                "ukr",
                "Старий відповів не одразу. Він подивився на море, яке було спокійне, і сказав, що буря прийде до ночі. Жінка не знала, чи вірити йому, і пішла з ним до порту, де вже стояли човни її синів.",
            ),
            ("ara", "لم يجب الرجل العجوز على الفور. نظر إلى البحر الهادئ وقال إن العاصفة ستأتي قبل الليل. لم تعرف المرأة هل تصدقه، فذهبت معه إلى الميناء."),
            ("heb", "הזקן לא ענה מיד. הוא הביט אל הים השקט ואמר שהסערה תבוא לפני הלילה. האישה לא ידעה אם להאמין לו, והלכה איתו אל הנמל."),
            ("jpn", "老人はすぐには答えなかった。静かな海を見て、夜になる前に嵐が来ると言った。女は信じてよいのか分からず、彼と一緒に港へ行った。"),
            ("kor", "노인은 바로 대답하지 않았다. 고요한 바다를 바라보며 밤이 되기 전에 폭풍이 올 것이라고 말했다. 여자는 그를 믿어야 할지 몰라 함께 항구로 갔다."),
            ("zho", "老人沒有馬上回答。他看著平靜的大海，說暴風雨會在天黑以前到來。女人不知道該不該相信他，就跟他一起去了港口。"),
            ("zho", "老人没有马上回答。他看着平静的大海，说暴风雨会在天黑以前到来。女人不知道该不该相信他，就跟他一起去了港口。"),
        ] {
            assert_eq!(told(sentences), Some(language), "{sentences}");
        }
    }

    /// Languages Armarius does not know are told as nothing, never as their neighbour: what the
    /// file declares is then believed.
    #[test]
    fn a_neighbour_is_not_taken_for_a_language_of_the_window() {
        for (language, sentences) in [
            ("Persian", "پیرمرد فوراً پاسخ نداد. به دریای آرام نگاه کرد و گفت که پیش از شب طوفان می‌آید. زن نمی‌دانست باور کند یا نه، پس چیزی نگفت و با او به بندر رفت."),
            ("Yiddish", "דער אַלטער האָט ניט געענטפֿערט. ער האָט געקוקט אויף דעם ים און געזאָגט, אַז די נאַכט וועט ברענגען אַ שטורעם. די פרוי איז געגאַנגען מיט אים, און דער ווינט איז שטיל."),
            (
                "Bulgarian",
                "Старецът не отговори веднага. Той погледна към морето, което беше спокойно, и каза, че бурята ще дойде преди нощта. Жената не знаеше дали да му вярва и отиде с него на пристанището.",
            ),
            ("Belarusian", "Стары адказаў не адразу. Ён паглядзеў на мора, якое было спакойнае, і сказаў, што бура прыйдзе да ночы. Жанчына не ведала, ці верыць яму, і пайшла з ім у порт."),
            (
                "Catalan",
                "El vell no va respondre de seguida. Va mirar la mar, que era en calma, i va dir que la tempesta arribaria abans de la nit. La dona no sabia si se'l podia creure, i va anar amb ell fins al port de la vila.",
            ),
            (
                "Galician",
                "O vello non respondeu de contado. Mirou o mar, que estaba en calma, e dixo que unha treboada viría antes da noite. A muller non sabía se debía crer nel, e foi canda el ata o porto da vila.",
            ),
            (
                "Afrikaans",
                "Die ou man het nie dadelik geantwoord nie. Hy het na die see gekyk en gesê dat daar in die nag 'n storm sou kom. Die vrou het nie geweet of sy hom moes glo nie, en is saam met hom na die hawe.",
            ),
            (
                "Hungarian",
                "Az öreg nem felelt azonnal. A tengerre nézett, a nyugodt vízre, és azt mondta, hogy a vihar még az éjszaka előtt megérkezik. A nő nem tudta, higgyen-e neki, de elment vele a kikötőbe.",
            ),
        ] {
            assert_eq!(told(sentences), None, "{language}");
        }
    }

    #[test]
    fn a_text_in_two_languages_is_not_told() {
        let french = "Le vieil homme répondit lentement. Quelques nuages gris couvraient le port, des barques rentraient déjà, et plusieurs enfants couraient ensemble vers les maisons éclairées. ";
        let english = "The old man answered slowly. Grey clouds gathered above the harbour, boats came home early, and children ran along the quay towards the lighted windows. ";
        assert_eq!(told(&format!("{french}{english}")), None);
        // a novel that quotes another language is still in its own
        assert_eq!(told(&format!("{}{english}", french.repeat(5))), Some("fra"));
        // letters too few to say anything: a title, then pictures
        assert_eq!(text_language("進撃の巨人"), None);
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
        // the stores that sell books in the language: Russia's and Korea's have next to none
        assert_eq!((apple_stores("pol"), apple_stores("rus"), apple_stores("kor")), (&["pl"][..], &["us", "gb"][..], &["us", "gb"][..]));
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
    fn a_service_a_book_does_not_wait_long_for() {
        // "later" is asked once more, after the time it says
        let server = crate::net::testing::serve(|n| if n < 2 { (503, "{}") } else { (200, "[1]") });
        let net = Net::new(Arc::default(), None, None);
        let began = std::time::Instant::now();
        assert_eq!(net.get_soon(Service::Bnf, &server.url), Ok(b"[1]".to_vec()));
        assert!(server.count() == 2 && began.elapsed() < Duration::from_secs(8), "{:?}", began.elapsed());
        assert!(!net.silent.load(Ordering::Relaxed));
        // one that takes the question and says nothing is left after some seconds, less the next time
        let quiet = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", quiet.local_addr().unwrap());
        for (least, most) in [(SOON, SOON + Duration::from_secs(3)), (SOONER, SOONER + Duration::from_secs(3))] {
            let began = std::time::Instant::now();
            assert!(net.get_soon(Service::Bnf, &url).is_err());
            assert!((least..most).contains(&began.elapsed()), "{:?}", began.elapsed());
        }
        // and one that answers again gets its time back
        let back = crate::net::testing::serve(|_| (200, "[2]"));
        assert!(net.get_soon(Service::Bnf, &back.url).is_ok() && !net.silent.load(Ordering::Relaxed));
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
