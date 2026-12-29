//! The few lines of HTTP the server asks (RFC 9110 and 9112), on `std::net`. One question a
//! connection: an answer says "Connection: close", so nothing of a question is ever read as the
//! next one, and a caller that says nothing more holds nothing. A question has a size and a time,
//! an answer has a length said before it and a time to be taken in.
//!
//! (`tiny_http` was read first, 0.12.2: no time nor size on a question, no way to reach its
//! connections to give them one, and those open go on once it is stopped: docs/NETWORK.md.)

use std::fs::File;
use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::time::{Duration, Instant};

/// The most a question's first line and headers hold, all together, and how many headers.
const HEAD: usize = 16 * 1024;
const HEADERS: usize = 100;
/// The most a question brings with it.
const BODY: usize = 64 * 1024;
/// How long a caller has to say its whole question, then what comes with it.
const ASKS: Duration = Duration::from_secs(10);
/// How long a caller has to take an answer in: this, and a second more for so many bytes of it. An
/// e-reader far from the box of the house still takes in ten times that.
const TAKES: Duration = Duration::from_secs(60);
const SLOWEST: u64 = 20 * 1024;
/// How long one piece of an answer may wait for a caller that takes nothing.
const STALLS: Duration = Duration::from_secs(20);
const PIECE: usize = 64 * 1024;

/// A question, its head read.
#[derive(Debug, Default)]
pub struct Request {
    /// "GET", "HEAD", "PUT"…
    pub method: String,
    /// The address's parts between its slashes, each decoded: a name with a slash in it is one part.
    pub path: Vec<String>,
    pub query: Vec<(String, String)>,
    /// The names in lower case.
    headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Request {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(said, _)| said == name).map(|(_, value)| value.as_str())
    }

    #[cfg(test)]
    pub fn with_headers(headers: &[(&str, &str)]) -> Request {
        Request { headers: headers.iter().map(|(name, value)| (name.to_string(), value.to_string())).collect(), ..Default::default() }
    }

    pub fn param(&self, name: &str) -> Option<&str> {
        self.query.iter().find(|(said, _)| said == name).map(|(_, value)| value.as_str())
    }

    /// The address's parts, to be told apart by a `match`.
    pub fn parts(&self) -> Vec<&str> {
        self.path.iter().map(String::as_str).collect()
    }
}

/// Reads until the head of a question is whole; an answer when it is not one to be taken, None when
/// the caller left or said nothing.
pub fn read_head(stream: &mut TcpStream) -> Result<Request, Option<Response>> {
    read_head_before(stream, Instant::now() + ASKS)
}

fn read_head_before(stream: &mut TcpStream, until: Instant) -> Result<Request, Option<Response>> {
    let mut read: Vec<u8> = Vec::with_capacity(1024);
    let mut piece = [0u8; 2048];
    let end = loop {
        if let Some(end) = read.windows(4).position(|four| four == b"\r\n\r\n") {
            break end;
        }
        if read.len() > HEAD {
            return Err(Some(Response::says(431, "This question is too long.")));
        }
        match some(stream, &mut piece, until) {
            0 if read.is_empty() => return Err(None),
            0 if Instant::now() >= until => return Err(Some(Response::says(408, "This question took too long."))),
            0 => return Err(None),
            n => read.extend_from_slice(&piece[..n]),
        }
    };
    let mut request = head(&read[..end]).map_err(Some)?;
    request.body = read.split_off(end + 4);
    Ok(request)
}

/// Reads what comes with a question, its caller being one to answer.
pub fn read_body(stream: &mut TcpStream, request: &mut Request) -> Result<(), Option<Response>> {
    let until = Instant::now() + ASKS;
    let length = request.header("content-length").map_or(0, |said| said.parse::<usize>().unwrap_or(usize::MAX));
    if length > BODY {
        return Err(Some(Response::says(413, "This is too much.")));
    }
    if length > request.body.len() && request.header("expect").is_some_and(|said| said.eq_ignore_ascii_case("100-continue")) {
        stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n").map_err(|_| None)?;
    }
    let mut piece = [0u8; 4096];
    while request.body.len() < length {
        match some(stream, &mut piece, until) {
            0 => return Err(None),
            n => request.body.extend_from_slice(&piece[..n]),
        }
    }
    request.body.truncate(length);
    Ok(())
}

/// Some bytes, waited for until then at most; 0 when none came.
fn some(stream: &mut TcpStream, piece: &mut [u8], until: Instant) -> usize {
    loop {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() || stream.set_read_timeout(Some(left)).is_err() {
            return 0;
        }
        match stream.read(piece) {
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            read => return read.unwrap_or(0),
        }
    }
}

/// The head of a question, taken only when there is one way to read it.
fn head(bytes: &[u8]) -> Result<Request, Response> {
    let wrong = || Response::says(400, "This is not a question this server reads.");
    // (a value may be in any letters; what is looked at here is not)
    let text = String::from_utf8_lossy(bytes);
    let mut lines = text.split("\r\n");
    let first = lines.next().unwrap_or_default();
    let mut words = first.split(' ');
    let (Some(method), Some(target), Some(version), None) = (words.next(), words.next(), words.next(), words.next()) else { return Err(wrong()) };
    if method.is_empty() || method.len() > 20 || !method.bytes().all(|b| b.is_ascii_uppercase()) || !target.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(wrong());
    }
    if !matches!(version, "HTTP/1.1" | "HTTP/1.0") {
        return Err(if version.starts_with("HTTP/") { Response::says(505, "This server speaks HTTP/1.1.") } else { wrong() });
    }
    let mut headers: Vec<(String, String)> = Vec::new();
    for line in lines {
        // (a line that begins with a space went on with the one before, long ago: two ways to read it)
        let Some((name, value)) = line.split_once(':') else { return Err(wrong()) };
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.!#$%&'*+^`|~".contains(&b)) || value.contains(|c: char| c.is_control() && c != '\t') || headers.len() == HEADERS {
            return Err(wrong());
        }
        headers.push((name.to_ascii_lowercase(), value.trim_matches([' ', '\t']).to_string()));
    }
    let said = |name: &str| headers.iter().filter(|(said, _)| said == name).count();
    if said("host") != 1 || said("content-length") > 1 || said("authorization") > 1 {
        return Err(wrong());
    }
    if said("transfer-encoding") > 0 {
        return Err(Response::says(411, "The length has to be said before."));
    }
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let path = path.strip_prefix('/').ok_or_else(wrong)?;
    let mut path = path.split('/').map(decoded).collect::<Option<Vec<_>>>().ok_or_else(wrong)?;
    // ("/opds/" is "/opds")
    if path.last().is_some_and(String::is_empty) {
        path.pop();
    }
    Ok(Request { method: method.into(), path, query: crate::oauth::parse_query(query), headers, body: Vec::new() })
}

/// A part of an address without its "%"; None when it is no text. (A "+" is a "+" there.)
fn decoded(part: &str) -> Option<String> {
    let bytes = part.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        if byte == b'%' {
            let hex = part.get(at + 1..at + 3).filter(|hex| hex.bytes().all(|b| b.is_ascii_hexdigit()))?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            at += 3;
        } else {
            out.push(byte);
            at += 1;
        }
    }
    String::from_utf8(out).ok().filter(|text| !text.contains('\0'))
}

// ---------------------------------------------------------------- An answer

enum Body {
    Bytes(Vec<u8>),
    /// So many bytes of a file, from where it stands.
    File(File, u64),
}

pub struct Response {
    pub status: u16,
    headers: Vec<(&'static str, String)>,
    body: Body,
    /// The book whose card the call wrote (its number in the index): for the window, never for the caller.
    pub wrote: Option<i64>,
}

impl std::fmt::Debug for Response {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {:?}", self.status, self.headers)
    }
}

impl Response {
    pub fn new(kind: &str, bytes: Vec<u8>) -> Response {
        Response { status: 200, headers: vec![("Content-Type", kind.into())], body: Body::Bytes(bytes), wrote: None }
    }

    /// A sentence, for whoever reads what a program was refused. Never what an error says of itself:
    /// it may hold a path of the disk.
    pub fn says(status: u16, sentence: &'static str) -> Response {
        Response { status, ..Response::new("text/plain; charset=utf-8", sentence.into()) }
    }

    pub fn with(mut self, name: &'static str, value: impl Into<String>) -> Response {
        self.headers.push((name, value.into()));
        self
    }

    /// A file, whole, or the part of it asked for (one range: several are answered with the whole),
    /// or nothing when the caller has it already.
    pub fn file(mut file: File, kind: &str, request: &Request) -> std::io::Result<Response> {
        let about = file.metadata()?;
        let size = about.len();
        let time = about.modified().ok().and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |since| since.as_millis());
        let tag = format!("\"{time:x}-{size:x}\"");
        let answer = |status, body| Response { status, headers: vec![("Content-Type", kind.to_string()), ("ETag", tag.clone()), ("Accept-Ranges", "bytes".into())], body, wrote: None };
        if request.header("if-none-match").is_some_and(|known| known.split(',').any(|one| one.trim().trim_start_matches("W/") == tag)) {
            return Ok(answer(304, Body::Bytes(Vec::new())));
        }
        // (a part of a file that changed since is no use: the whole is given)
        let same = request.header("if-range").is_none_or(|known| known == tag);
        Ok(match request.header("range").filter(|_| same).and_then(|asked| range(asked, size)) {
            Some(Some((from, to))) => {
                std::io::Seek::seek(&mut file, std::io::SeekFrom::Start(from))?;
                answer(206, Body::File(file, to - from + 1)).with("Content-Range", format!("bytes {from}-{to}/{size}"))
            }
            Some(None) => answer(416, Body::Bytes(Vec::new())).with("Content-Range", format!("bytes */{size}")),
            None => answer(200, Body::File(file, size)),
        })
    }

    fn length(&self) -> u64 {
        match &self.body {
            Body::Bytes(bytes) => bytes.len() as u64,
            Body::File(_, length) => *length,
        }
    }

    /// Gives the answer. `whole`: false for "HEAD", which is told what a "GET" would be, without it.
    pub fn write(self, stream: &mut TcpStream, whole: bool) -> std::io::Result<()> {
        let until = Instant::now() + TAKES + Duration::from_secs(self.length() / SLOWEST);
        self.write_before(stream, whole, until)
    }

    fn write_before(mut self, stream: &mut TcpStream, whole: bool, until: Instant) -> std::io::Result<()> {
        let length = self.length();
        let mut head = format!("HTTP/1.1 {} {}\r\n", self.status, reason(self.status));
        self.headers.push(("Connection", "close".into()));
        // (a page of the Web may neither show what is given here nor guess what it is)
        self.headers.push(("X-Content-Type-Options", "nosniff".into()));
        self.headers.push(("Cross-Origin-Resource-Policy", "same-origin".into()));
        self.headers.push(("Referrer-Policy", "no-referrer".into()));
        if !matches!(self.status, 204 | 304) {
            self.headers.push(("Content-Length", length.to_string()));
        }
        for (name, value) in &self.headers {
            // (nothing a book is called ends a header and begins another)
            let value: String = value.chars().map(|c| if c == ' ' || c.is_ascii_graphic() { c } else { '?' }).collect();
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        head.push_str("\r\n");
        give(stream, head.as_bytes(), until)?;
        if !whole {
            return Ok(());
        }
        match &mut self.body {
            Body::Bytes(bytes) => bytes.chunks(PIECE).try_for_each(|piece| give(stream, piece, until)),
            Body::File(file, length) => {
                let mut piece = vec![0u8; PIECE];
                let mut left = *length;
                while left > 0 {
                    let most = piece.len().min(usize::try_from(left).unwrap_or(usize::MAX));
                    let read = file.read(&mut piece[..most])?;
                    if read == 0 {
                        // (cut short meanwhile: the caller sees by the length that some is missing)
                        return Err(ErrorKind::UnexpectedEof.into());
                    }
                    give(stream, &piece[..read], until)?;
                    left -= read as u64;
                }
                Ok(())
            }
        }
    }
}

/// Gives these bytes, before then.
fn give(stream: &mut TcpStream, bytes: &[u8], until: Instant) -> std::io::Result<()> {
    let mut given = 0;
    while given < bytes.len() {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(ErrorKind::TimedOut.into());
        }
        stream.set_write_timeout(Some(left.min(STALLS)))?;
        match stream.write(&bytes[given..]) {
            Ok(0) => return Err(ErrorKind::WriteZero.into()),
            Ok(n) => given += n,
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

/// Ends a connection: the caller is told there is no more, and may finish what it was saying. Closed
/// at once with something of it not read, the system would throw the answer away.
pub fn leave(stream: &mut TcpStream) {
    let until = Instant::now() + Duration::from_secs(1);
    let _ = stream.shutdown(Shutdown::Write);
    let mut piece = [0u8; 4096];
    let mut left = 4 * BODY;
    while left > 0 {
        match some(stream, &mut piece, until) {
            0 => return,
            n => left = left.saturating_sub(n),
        }
    }
}

/// The part of a file of this size a caller asks for: None when it asks for none this server gives,
/// `Some(None)` when it is past the end.
#[allow(clippy::option_option)]
fn range(asked: &str, size: u64) -> Option<Option<(u64, u64)>> {
    let (from, to) = asked.strip_prefix("bytes=")?.split_once('-')?;
    let number = |text: &str| -> Option<Option<u64>> {
        if text.is_empty() {
            return Some(None);
        }
        text.bytes().all(|b| b.is_ascii_digit()).then(|| text.parse().ok()).flatten().map(Some)
    };
    match (number(from.trim())?, number(to.trim())?) {
        (None, None) => None,
        (Some(from), Some(to)) if to < from => None,
        (Some(from), _) if from >= size => Some(None),
        (Some(from), to) => Some(Some((from, to.unwrap_or(u64::MAX).min(size - 1)))),
        (None, Some(0)) => Some(None),
        (None, Some(_)) if size == 0 => Some(None),
        (None, Some(last)) => Some(Some((size.saturating_sub(last), size - 1))),
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        204 => "No Content",
        206 => "Partial Content",
        304 => "Not Modified",
        400 => "Bad Request",
        401 => "Unauthorized",
        402 => "Payment Required",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        411 => "Length Required",
        413 => "Content Too Large",
        416 => "Range Not Satisfiable",
        421 => "Misdirected Request",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        505 => "HTTP Version Not Supported",
        _ => "Answer",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_is_read_one_way_or_not_at_all() {
        let asked = |text: &str| head(text.as_bytes()).map_err(|refused| refused.status);
        let read = asked("GET /opds/author/Le%20Guin%2F%C3%89+x/?q=a+b%26c&page=2 HTTP/1.1\r\nHost: localhost:80\r\nX-Name:  \tvalue ").unwrap();
        assert_eq!((read.method.as_str(), read.parts()), ("GET", vec!["opds", "author", "Le Guin/É+x"]));
        assert_eq!((read.param("q"), read.param("page"), read.param("none")), (Some("a b&c"), Some("2"), None));
        assert_eq!((read.header("host"), read.header("x-name")), (Some("localhost:80"), Some("value")));
        assert_eq!(asked("GET / HTTP/1.1\r\nHost: x").unwrap().parts(), Vec::<&str>::new());

        for (wrong, status) in [
            ("GET / HTTP/1.1", 400),                                                                // no name called
            ("GET / HTTP/1.1\r\nHost: a\r\nHost: b", 400),                                          // two
            ("GET / HTTP/2.0\r\nHost: a", 505),                                                     // another protocol
            ("GET  / HTTP/1.1\r\nHost: a", 400),                                                    // a space too many
            ("GET http://a/ HTTP/1.1\r\nHost: a", 400),                                             // as to a proxy
            ("get / HTTP/1.1\r\nHost: a", 400),                                                     // no method
            ("GET /%zz HTTP/1.1\r\nHost: a", 400),                                                  // a "%" of nothing
            ("GET /%ff HTTP/1.1\r\nHost: a", 400),                                                  // no text
            ("GET /%00 HTTP/1.1\r\nHost: a", 400),                                                  // nor this
            ("GET / HTTP/1.1\r\nHost: a\r\n and more", 400),                                        // a line that goes on
            ("GET / HTTP/1.1\r\nHost: a\nX: b", 400),                                               // half an end of line
            ("GET / HTTP/1.1\r\nHost : a", 400),                                                    // a name with a space
            ("PUT / HTTP/1.1\r\nHost: a\r\nTransfer-Encoding: chunked", 411),                       // no length
            ("PUT / HTTP/1.1\r\nHost: a\r\nContent-Length: 1\r\nContent-Length: 2", 400),           // two lengths
            ("GET / HTTP/1.1\r\nHost: a\r\nAuthorization: Basic x\r\nAuthorization: Basic y", 400), // two passwords
        ] {
            assert_eq!(asked(wrong).map(|_| ()), Err(status), "{wrong}");
        }
        let many = format!("GET / HTTP/1.1\r\nHost: a{}", "\r\nX: y".repeat(HEADERS));
        assert_eq!(asked(&many).map(|_| ()), Err(400));
    }

    #[test]
    fn a_part_of_a_file_is_asked_for_by_its_first_and_last_byte() {
        let part = |from, to| Some(Some((from, to)));
        for (asked, answer) in [
            ("bytes=0-9", part(0, 9)),
            ("bytes=90-", part(90, 99)),
            ("bytes=90-500", part(90, 99)),
            ("bytes=-10", part(90, 99)),
            ("bytes=-500", part(0, 99)),
            ("bytes=100-", Some(None)),
            ("bytes=-0", Some(None)),
            // (what is not one part is answered with the whole)
            ("bytes=9-0", None),
            ("bytes=0-1,5-6", None),
            ("bytes=-", None),
            ("bytes=+1-2", None),
            ("bytes=99999999999999999999999-", None),
            ("pages=1-2", None),
        ] {
            assert_eq!(range(asked, 100), answer, "{asked}");
        }
        assert_eq!((range("bytes=0-", 0), range("bytes=-5", 0)), (Some(None), Some(None)));
    }

    /// Two ends of a connection on this computer.
    fn ends() -> (TcpStream, TcpStream) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let caller = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        (caller, listener.accept().unwrap().0)
    }

    #[test]
    fn a_question_has_a_size_and_a_time() {
        // a caller that says a letter now and then holds nothing past its time
        let (mut caller, mut here) = ends();
        let dribbles = std::thread::spawn(move || {
            while caller.write_all(b"G").is_ok() {
                std::thread::sleep(Duration::from_millis(20))
            }
        });
        let begun = Instant::now();
        let refused = read_head_before(&mut here, begun + Duration::from_millis(300)).unwrap_err().unwrap();
        assert_eq!(refused.status, 408);
        assert!(begun.elapsed() < Duration::from_secs(5));
        drop(here);
        dribbles.join().unwrap();

        // nor one that never ends its question
        let (mut caller, mut here) = ends();
        let talks = std::thread::spawn(move || caller.write_all(&vec![b'a'; 40 * HEAD]));
        assert_eq!(read_head(&mut here).unwrap_err().unwrap().status, 431);
        drop(here);
        let _ = talks.join().unwrap();

        // one that says nothing and leaves is answered nothing
        let (caller, mut here) = ends();
        drop(caller);
        assert!(read_head(&mut here).unwrap_err().is_none());
    }

    #[test]
    fn an_answer_nobody_takes_is_given_up() {
        let (_caller, mut here) = ends();
        let begun = Instant::now();
        let given = Response::new("text/plain", vec![0; 64 << 20]).write_before(&mut here, true, begun + Duration::from_millis(300));
        assert!(given.is_err() && begun.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn no_value_ends_a_header() {
        let (mut caller, mut here) = ends();
        Response::says(200, "yes").with("X-Name", "a\r\nSet-Cookie: b\u{e9}").write(&mut here, true).unwrap();
        drop(here);
        let mut said = String::new();
        caller.read_to_string(&mut said).unwrap();
        assert!(said.contains("X-Name: a??Set-Cookie: b?\r\n") && said.ends_with("\r\n\r\nyes"), "{said}");
    }
}
