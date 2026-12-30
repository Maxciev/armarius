//! Asking a library's catalogue by Z39.50 (ISO 23950), the protocol libraries gave programs before
//! the Web: a connection kept open, a search, then the records found, a few at a time.
//!
//! Only what Armarius asks is here: a search by terms joined with "and" and "or" (the attribute set
//! Bib-1), and the records whole, in UNIMARC (ISO 2709). Messages are written in BER; both ways of
//! giving a length are read. What a server sends is bounded: its size, and how deep it nests.
//!
//! It is a line of its own, not HTTP, and is not encrypted: the protocol has no other way, and who
//! carries the line can read what is asked. The pace and the tries are the caller's
//! (`sorting::collect::Net`).

use crate::net::{USER_AGENT, connect};
use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

/// Where a catalogue answers. Several ports are several ways to the same one.
pub struct Door {
    pub host: &'static str,
    pub ports: &'static [u16],
    pub database: &'static str,
}

/// The attributes of a term, by their type and value in Bib-1: (1, 4) a title, (1, 1003) an author,
/// (1, 7) an ISBN, (1, 31) a date of publication; (4, 1) the words as a phrase, (4, 4) a year;
/// (2, 2) at most.
pub type Attributes = &'static [(u32, u32)];

pub enum Query {
    Term(Attributes, String),
    And(Box<Query>, Box<Query>),
    Or(Box<Query>, Box<Query>),
}

impl Query {
    /// Any of them; None of an empty list.
    pub fn any(queries: impl IntoIterator<Item = Query>) -> Option<Query> {
        queries.into_iter().reduce(|a, b| Query::Or(Box::new(a), Box::new(b)))
    }

    pub fn and(self, other: Query) -> Query {
        Query::And(Box::new(self), Box::new(other))
    }
}

/// Bib-1 (1.2.840.10003.3.1) and UNIMARC (1.2.840.10003.5.1), as BER writes their numbers.
const BIB_1: [u8; 7] = [0x2A, 0x86, 0x48, 0xCE, 0x13, 3, 1];
const UNIMARC: [u8; 7] = [0x2A, 0x86, 0x48, 0xCE, 0x13, 5, 1];
/// The largest message read, and how deep one may nest.
const LARGEST: usize = 8 << 20;
const DEEPEST: usize = 40;
/// How often a wait looks whether it was cancelled.
const SLICE: Duration = Duration::from_millis(100);

// ---------------------------------------------------------------- BER

const CONTEXT: u8 = 2;
const UNIVERSAL: u8 = 0;

/// Seven bits a byte, the highest bit saying that more follow.
fn base_128(mut n: u32) -> Vec<u8> {
    let mut out = vec![(n & 0x7F) as u8];
    while n > 0x7F {
        n >>= 7;
        out.insert(0, (n & 0x7F) as u8 | 0x80);
    }
    out
}

fn element(class: u8, tag: u32, nested: bool, body: &[u8]) -> Vec<u8> {
    let first = class << 6 | if nested { 0x20 } else { 0 };
    let mut out = Vec::with_capacity(body.len() + 8);
    if tag < 31 {
        out.push(first | tag as u8);
    } else {
        out.push(first | 31);
        out.extend(base_128(tag));
    }
    if body.len() < 128 {
        out.push(body.len() as u8);
    } else {
        let length: Vec<u8> = body.len().to_be_bytes().into_iter().skip_while(|b| *b == 0).collect();
        out.push(0x80 | length.len() as u8);
        out.extend(length);
    }
    out.extend_from_slice(body);
    out
}

fn plain(tag: u32, body: &[u8]) -> Vec<u8> {
    element(CONTEXT, tag, false, body)
}

fn nested(tag: u32, parts: &[Vec<u8>]) -> Vec<u8> {
    element(CONTEXT, tag, true, &parts.concat())
}

/// A whole number that is not negative, as BER has it: its first bit is a sign.
fn number(tag: u32, n: u32) -> Vec<u8> {
    let mut bytes: Vec<u8> = n.to_be_bytes().into_iter().skip_while(|b| *b == 0).collect();
    if bytes.first().is_none_or(|b| b & 0x80 != 0) {
        bytes.insert(0, 0);
    }
    plain(tag, &bytes)
}

struct Element<'a> {
    class: u8,
    tag: u32,
    nested: bool,
    body: &'a [u8],
}

#[derive(Debug, PartialEq)]
enum Cut {
    /// The bytes end before the element does.
    Short,
    Broken,
}

/// The element `bytes` begin with, and how many bytes it takes.
fn first_of(bytes: &[u8], depth: usize) -> Result<(Element<'_>, usize), Cut> {
    if depth > DEEPEST {
        return Err(Cut::Broken);
    }
    let byte = |at: usize| bytes.get(at).copied().ok_or(Cut::Short);
    let first = byte(0)?;
    let (mut at, mut tag) = (1, u32::from(first & 31));
    if tag == 31 {
        tag = 0;
        loop {
            let b = byte(at)?;
            at += 1;
            tag = tag.checked_mul(128).ok_or(Cut::Broken)? | u32::from(b & 0x7F);
            if b & 0x80 == 0 {
                break;
            }
        }
    }
    let length = byte(at)?;
    at += 1;
    let (class, nested) = (first >> 6, first & 0x20 != 0);
    let (body, taken) = match length {
        // no length given: the elements in it, then two zeros
        0x80 => {
            let mut end = at;
            while !(byte(end)? == 0 && byte(end + 1)? == 0) {
                end += first_of(&bytes[end..], depth + 1)?.1;
            }
            (at..end, end + 2)
        }
        _ => {
            let mut size = usize::from(length);
            if length & 0x80 != 0 {
                let count = usize::from(length & 0x7F);
                if count > 4 {
                    return Err(Cut::Broken);
                }
                size = 0;
                for _ in 0..count {
                    size = size << 8 | usize::from(byte(at)?);
                    at += 1;
                }
            }
            if size > LARGEST {
                return Err(Cut::Broken);
            }
            (at..at + size, at + size)
        }
    };
    let body = bytes.get(body).ok_or(Cut::Short)?;
    Ok((Element { class, tag, nested, body }, taken))
}

/// The elements in a body, one after the other; what cannot be read ends them.
fn elements(mut bytes: &[u8]) -> impl Iterator<Item = Element<'_>> {
    std::iter::from_fn(move || {
        let (element, taken) = first_of(bytes, 0).ok()?;
        bytes = &bytes[taken..];
        Some(element)
    })
}

/// Every element of `body`, however deep, that `keep` takes something of.
fn gather<'a, T>(body: &'a [u8], depth: usize, keep: &dyn Fn(&Element<'a>) -> Option<T>, out: &mut Vec<T>) {
    for element in elements(body) {
        if let Some(kept) = keep(&element) {
            out.push(kept);
        } else if element.nested && depth < DEEPEST {
            gather(element.body, depth + 1, keep, out);
        }
    }
}

// ---------------------------------------------------------------- The messages

const INIT: u32 = 20;
const SEARCH: u32 = 22;
const PRESENT: u32 = 24;

fn structure(query: &Query) -> Vec<u8> {
    let joined = |a: &Query, b: &Query, operator: u32| nested(1, &[structure(a), structure(b), nested(46, &[plain(operator, &[])])]);
    match query {
        Query::Term(attributes, text) => {
            let attributes: Vec<Vec<u8>> = attributes.iter().map(|(kind, value)| element(UNIVERSAL, 16, true, &[number(120, *kind), number(121, *value)].concat())).collect();
            nested(0, &[nested(102, &[nested(44, &attributes), plain(45, text.as_bytes())])])
        }
        Query::And(a, b) => joined(a, b, 0),
        Query::Or(a, b) => joined(a, b, 1),
    }
}

fn hello() -> Vec<u8> {
    // versions 1 to 3; searching and presenting; messages of a megabyte at most
    let (name, version) = USER_AGENT.split_once('/').unwrap_or((USER_AGENT, ""));
    nested(INIT, &[plain(3, &[5, 0xE0]), plain(4, &[5, 0xE0]), number(5, 1 << 20), number(6, 1 << 20), plain(110, name.as_bytes()), plain(111, name.as_bytes()), plain(112, version.as_bytes())])
}

fn search(database: &str, query: &Query) -> Vec<u8> {
    let query = nested(1, &[element(UNIVERSAL, 6, false, &BIB_1), structure(query)]);
    // (0, 1, 0: how many are found is said, no record is sent with it)
    nested(SEARCH, &[number(13, 0), number(14, 1), number(15, 0), plain(16, &[0xFF]), plain(17, b"default"), nested(18, &[plain(105, database.as_bytes())]), nested(21, &[query])])
}

fn present(from: u32, count: u32) -> Vec<u8> {
    nested(PRESENT, &[plain(31, b"default"), number(30, from), number(29, count), plain(104, &UNIMARC)])
}

/// What a server says went wrong, if it does.
fn complaint(body: &[u8]) -> Option<String> {
    let mut said = Vec::new();
    for diagnostic in elements(body).filter(|e| e.class == CONTEXT && matches!(e.tag, 130 | 205)) {
        // (VisibleString or GeneralString)
        gather(diagnostic.body, 0, &|e| (e.class == UNIVERSAL && matches!(e.tag, 26 | 27)).then(|| String::from_utf8_lossy(e.body).into_owned()), &mut said);
        said.insert(0, "the catalogue refused the question:".into());
    }
    (!said.is_empty()).then(|| said.join(" ").trim().chars().take(200).collect())
}

/// How long a caller waits, and whether it still does.
pub struct Patience<'a> {
    /// Without a byte for so long, the server is taken as silent.
    pub silence: Duration,
    pub cancelled: &'a dyn Fn() -> bool,
}

pub const CANCELLED: &str = "cancelled";
pub const TIMED_OUT: &str = "timed out";

/// A conversation with one catalogue.
pub struct Session {
    line: TcpStream,
    database: &'static str,
}

impl Session {
    /// Opens the line by the door's port numbered `way`, and says hello.
    pub fn open(door: &Door, way: usize, patience: &Patience) -> Result<Session, String> {
        let port = door.ports[way % door.ports.len()];
        let line = connect(door.host, port, patience.silence).map_err(|e| said(&e))?;
        line.set_read_timeout(Some(SLICE)).and_then(|()| line.set_write_timeout(Some(patience.silence))).map_err(|e| said(&e))?;
        let mut session = Session { line, database: door.database };
        let answer = session.exchange(&hello(), INIT + 1, patience)?;
        // (its field 12: whether it takes the conversation)
        let taken = elements(&answer).find(|e| e.tag == 12).is_none_or(|e| e.body != [0]);
        if taken { Ok(session) } else { Err("the catalogue refused the conversation".into()) }
    }

    /// The records a search finds, `most` at most, asked for `page` at a time; and how many there are.
    pub fn records(&mut self, query: &Query, most: u32, page: u32, patience: &Patience) -> Result<(u32, Vec<Vec<u8>>), String> {
        let answer = self.exchange(&search(self.database, query), SEARCH + 1, patience)?;
        if let Some(why) = complaint(&answer) {
            return Err(why);
        }
        let count = elements(&answer).find(|e| e.tag == 23).map_or(0, |e| e.body.iter().take(4).fold(0u32, |n, b| n << 8 | u32::from(*b)));
        let wanted = count.min(most);
        let mut out = Vec::new();
        let mut from = 1;
        while from <= wanted {
            let answer = self.exchange(&present(from, page.min(wanted - from + 1)), PRESENT + 1, patience)?;
            let before = out.len();
            // a record is an EXTERNAL whose octets are the record's own
            gather(&answer, 0, &|e| (e.class == UNIVERSAL && e.tag == 8).then(|| elements(e.body).find(|part| part.class == CONTEXT && part.tag == 1).map(|part| part.body.to_vec())), &mut out);
            if out.len() == before {
                // (nothing came: what was read already stands)
                return match complaint(&answer) {
                    Some(why) if out.is_empty() => Err(why),
                    _ => Ok((count, out.into_iter().flatten().collect())),
                };
            }
            from += (out.len() - before) as u32;
        }
        Ok((count, out.into_iter().flatten().collect()))
    }

    /// Sends a message, and reads its answer: the body of the one element it is.
    fn exchange(&mut self, message: &[u8], answer: u32, patience: &Patience) -> Result<Vec<u8>, String> {
        self.line.write_all(message).map_err(|e| said(&e))?;
        let mut read = Vec::new();
        let mut buffer = vec![0u8; 1 << 16];
        let mut heard = Instant::now();
        loop {
            if (patience.cancelled)() {
                return Err(CANCELLED.into());
            }
            match self.line.read(&mut buffer) {
                Ok(0) => return Err("the catalogue closed the line".into()),
                Ok(n) => {
                    heard = Instant::now();
                    read.extend_from_slice(&buffer[..n]);
                    match first_of(&read, 0) {
                        Ok((element, _)) if element.class == CONTEXT && element.tag == answer => return Ok(element.body.to_vec()),
                        Err(Cut::Short) if read.len() <= LARGEST => {}
                        _ => return Err("the catalogue's answer cannot be read".into()),
                    }
                }
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted) => {
                    if heard.elapsed() >= patience.silence {
                        return Err(TIMED_OUT.into());
                    }
                }
                Err(e) => return Err(said(&e)),
            }
        }
    }
}

fn said(e: &std::io::Error) -> String {
    if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) { TIMED_OUT.into() } else { e.to_string() }
}

// ---------------------------------------------------------------- For the tests

/// A catalogue on this computer, for the tests: it answers a search with the records `found` gives
/// for its terms, a "ISO 2709" record each.
#[cfg(test)]
pub(crate) mod testing {
    use super::*;

    /// A record of ISO 2709 from its kind ("nam0") and its fields, subfields written "$a…".
    pub fn record(kind: &str, fields: &[(&str, &str)]) -> Vec<u8> {
        let (mut directory, mut data) = (String::new(), Vec::new());
        for (tag, text) in fields {
            let from = data.len();
            data.extend_from_slice(text.replace('$', "\u{1f}").as_bytes());
            data.push(0x1E);
            directory.push_str(&format!("{tag}{:04}{from:05}", data.len() - from));
        }
        let base = 24 + directory.len() + 1;
        let mut out = format!("{:05}{kind} 22{base:05}   450 {directory}\u{1e}", base + data.len() + 1).into_bytes();
        out.extend(data);
        out.push(0x1D);
        out
    }

    /// Answers one line as a catalogue does, `begun` being what was read of it already. `asked` is
    /// told the terms of each search, and gives its records; None: it stays silent, as the real one
    /// does at times.
    pub fn answer(mut line: TcpStream, mut begun: Vec<u8>, asked: &dyn Fn(Vec<String>) -> Option<Vec<Vec<u8>>>) {
        let mut found: Vec<Vec<u8>> = Vec::new();
        let mut buffer = [0u8; 4096];
        loop {
            let (tag, body, taken) = match first_of(&begun, 0) {
                Ok((element, taken)) => (element.tag, element.body.to_vec(), taken),
                Err(_) => match line.read(&mut buffer) {
                    Ok(n) if n > 0 => {
                        begun.extend_from_slice(&buffer[..n]);
                        continue;
                    }
                    _ => return,
                },
            };
            begun.drain(..taken);
            let reply = match tag {
                INIT => nested(INIT + 1, &[plain(12, &[1])]),
                SEARCH => {
                    let mut terms = Vec::new();
                    gather(&body, 0, &|e| (e.class == CONTEXT && e.tag == 45).then(|| String::from_utf8_lossy(e.body).into_owned()), &mut terms);
                    match asked(terms) {
                        Some(records) => found = records,
                        None => continue,
                    }
                    nested(SEARCH + 1, &[number(23, found.len() as u32), plain(22, &[1])])
                }
                _ => {
                    let asked_for = |tag: u32| elements(&body).find(|e| e.tag == tag).map_or(0, |e| e.body.iter().fold(0usize, |n, b| n << 8 | usize::from(*b)));
                    let records: Vec<Vec<u8>> = found
                        .iter()
                        .skip(asked_for(30) - 1)
                        .take(asked_for(29))
                        .map(|record| {
                            let external = element(UNIVERSAL, 8, true, &[element(UNIVERSAL, 6, false, &UNIMARC), plain(1, record)].concat());
                            element(UNIVERSAL, 16, true, &nested(1, &[nested(1, &[external])]))
                        })
                        .collect();
                    // (no length given, as the real one does)
                    let mut open = vec![0xB9, 0x80];
                    open.extend(nested(28, &records));
                    open.extend([0, 0]);
                    open
                }
            };
            if line.write_all(&reply).is_err() {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::{answer, record};
    use super::*;
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    const PATIENCE: Patience = Patience { silence: Duration::from_secs(5), cancelled: &|| false };

    /// A catalogue of this computer: its door, and the terms it was asked.
    fn catalogue(asked: impl Fn(Vec<String>) -> Option<Vec<Vec<u8>>> + Send + 'static) -> Door {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let ports: &'static [u16] = Box::leak(Box::new([listener.local_addr().unwrap().port()]));
        std::thread::spawn(move || {
            for line in listener.incoming().flatten() {
                answer(line, Vec::new(), &asked);
            }
        });
        Door { host: "127.0.0.1", ports, database: "nopac" }
    }

    #[test]
    fn a_search_is_written_as_the_protocol_has_it() {
        let query = Query::Term(&[(1, 7)], "88".into());
        // what the real catalogue answered to on 2026-12-30, byte for byte
        let expected = [
            0xB6, 0x40, 0x8D, 1, 0, 0x8E, 1, 1, 0x8F, 1, 0, 0x90, 1, 0xFF, 0x91, 7, b'd', b'e', b'f', b'a', b'u', b'l', b't', 0xB2, 8, 0x9F, 0x69, 5, b'n', b'o', b'p', b'a', b'c', 0xB5, 0x22, 0xA1,
            0x20, 6, 7, 0x2A, 0x86, 0x48, 0xCE, 0x13, 3, 1, 0xA0, 0x15, 0xBF, 0x66, 0x12, 0xBF, 0x2C, 0x0A, 0x30, 8, 0x9F, 0x78, 1, 1, 0x9F, 0x79,
        ];
        let written = search("nopac", &query);
        assert_eq!(&written[2..expected.len()], &expected[2..], "{written:02X?}");
        assert!(written.ends_with(&[1, 7, 0x9F, 0x2D, 2, b'8', b'8']), "{written:02X?}");
        assert_eq!(usize::from(written[1]), written.len() - 2);
        // a number whose first bit is set is not a negative one
        assert_eq!((number(5, 0), number(5, 127), number(5, 200)), (vec![0x85, 1, 0], vec![0x85, 1, 127], vec![0x85, 2, 0, 200]));
    }

    #[test]
    fn records_come_page_after_page_on_one_line() {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let noted = asked.clone();
        let door = catalogue(move |terms| {
            noted.lock().unwrap().push(terms.join("+"));
            Some((0..7).map(|n| record("nam0", &[("001", &format!("record {n}"))])).collect())
        });
        let mut session = Session::open(&door, 3, &PATIENCE).unwrap();
        let query = || Query::Term(&[(1, 4)], "la luna".into()).and(Query::Term(&[(1, 1003)], "pavese".into()));
        let (count, found) = session.records(&query(), 5, 2, &PATIENCE).unwrap();
        assert_eq!((count, found.len()), (7, 5));
        assert_eq!(found[4], record("nam0", &[("001", "record 4")]));
        assert_eq!(session.records(&query(), 50, 20, &PATIENCE).unwrap().1.len(), 7);
        assert_eq!(*asked.lock().unwrap(), ["la luna+pavese", "la luna+pavese"]);
    }

    #[test]
    fn a_silent_catalogue_is_left_and_a_cancel_is_heard() {
        let door = catalogue(|_| None);
        let short = Patience { silence: Duration::from_millis(300), cancelled: &|| false };
        let query = Query::Term(&[(1, 4)], "la luna".into());
        assert_eq!(Session::open(&door, 0, &short).unwrap().records(&query, 5, 5, &short).unwrap_err(), TIMED_OUT);
        // (one line at a time: the one above is closed)
        let from = Instant::now();
        let stopped = Patience { silence: Duration::from_secs(30), cancelled: &|| from.elapsed() > Duration::from_millis(400) };
        assert_eq!(Session::open(&door, 0, &stopped).unwrap().records(&query, 5, 5, &stopped).unwrap_err(), CANCELLED);
        assert!(from.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn what_a_server_sends_cannot_run_away() {
        // nested without end, a length of gigabytes, a tag that overflows, and an end cut
        assert_eq!(first_of(&[0xA0, 0x80].repeat(5000), 0).err(), Some(Cut::Broken));
        assert_eq!(first_of(&[0xA0, 0x84, 0xFF, 0xFF, 0xFF, 0xFF], 0).err(), Some(Cut::Broken));
        assert_eq!(first_of(&[0xBF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x7F, 1], 0).err(), Some(Cut::Broken));
        assert_eq!(first_of(&[0xB7, 5, 1, 2], 0).err(), Some(Cut::Short));
        assert_eq!(elements(&[0x97]).count(), 0);
        // a refusal is said in the server's words
        let refused = nested(130, &[element(UNIVERSAL, 6, false, &BIB_1), element(UNIVERSAL, 26, false, b"Unsupported attribute")]);
        assert_eq!(complaint(&refused).as_deref(), Some("the catalogue refused the question: Unsupported attribute"));
        assert_eq!(complaint(&number(23, 4)), None);
    }
}
