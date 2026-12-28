//! Every message here goes to a mail server started by the test, on this computer.

use super::*;
use crate::device::shelf;
use crate::folder::{add, index};
use crate::settings::MailAccount;
use crate::{convert, folder};
use lettre::transport::smtp::client::Certificate;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

mod signed_in;

// ---------------------------------------------------------------- the server

/// What the server heard.
#[derive(Default)]
struct Heard {
    /// How many times it was called.
    calls: usize,
    /// The lines received, a sign-in's among them.
    lines: Vec<String>,
    /// Those of them received before TLS.
    in_clear: Vec<String>,
    /// The messages taken, as they travelled.
    letters: Vec<Vec<u8>>,
}

impl Heard {
    fn count(&self, command: &str) -> usize {
        self.lines.iter().filter(|line| line.starts_with(command)).count()
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Speaks {
    Clear,
    Tls,
    Starttls,
}

/// An answer that is none: the server says nothing more, and leaves the call open.
const SILENT: &str = "";
/// The server hangs up in place of answering.
const HANGS_UP: &str = "-";
/// The server answers as usual, but only after `LATE_BY`.
const LATE: &str = "+";
/// Longer than `PATIENCE`: a server this late is one gone silent, but for a whole message.
const LATE_BY: Duration = Duration::from_millis(3500);
/// The silence a test gives up at when it needs the answers before it: it is given to each of them,
/// the handshake first, and 300 ms were too few on a computer kept busy by the tests beside.
const PATIENCE: Duration = Duration::from_secs(2);

struct Fake {
    port: u16,
    certificate: Certificate,
    heard: Arc<Mutex<Heard>>,
}

/// What the server does: its features, and its answers where they are not the usual ones ("HELLO"
/// is its greeting, "." the answer to a whole message).
#[derive(Clone)]
struct Manner {
    speaks: Speaks,
    offers: Vec<&'static str>,
    answers: Vec<(&'static str, &'static str)>,
    /// The name its certificate is made for.
    name: &'static str,
}

impl Default for Manner {
    fn default() -> Self {
        Manner { speaks: Speaks::Tls, offers: vec!["SIZE 35882577", "8BITMIME", "AUTH PLAIN LOGIN"], answers: vec![], name: "127.0.0.1" }
    }
}

fn starts(manner: Manner) -> Fake {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let made = rcgen::generate_simple_self_signed(vec![manner.name.to_string()]).unwrap();
    let certificate = Certificate::from_der(made.cert.der().to_vec()).unwrap();
    let key = rustls::pki_types::PrivatePkcs8KeyDer::from(made.signing_key.serialize_der());
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![made.cert.der().clone()], key.into())
        .unwrap();
    let config = Arc::new(config);
    let heard = Arc::new(Mutex::new(Heard::default()));
    let kept = heard.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (manner, heard, config) = (manner.clone(), kept.clone(), config.clone());
            heard.lock().unwrap().calls += 1;
            std::thread::spawn(move || {
                let secured = |stream: TcpStream| rustls::StreamOwned::new(rustls::ServerConnection::new(config).unwrap(), stream);
                if manner.speaks == Speaks::Tls {
                    answers(secured(stream), &manner, &heard, true, true);
                } else if let Some(stream) = answers(stream, &manner, &heard, true, false) {
                    answers(secured(stream), &manner, &heard, false, true);
                }
            });
        }
    });
    Fake { port, certificate, heard }
}

/// One call answered. Gives the stream back when the other side asked for TLS.
fn answers<S: Read + Write>(stream: S, manner: &Manner, heard: &Mutex<Heard>, greets: bool, secure: bool) -> Option<S> {
    let mut stream = BufReader::new(stream);
    // (false: the call is over)
    let say = |stream: &mut BufReader<S>, at: &str, usual: &str| -> bool {
        let answer = manner.answers.iter().find(|(when, _)| *when == at).map_or(usual, |(_, answer)| *answer);
        match answer {
            HANGS_UP => false,
            LATE => {
                std::thread::sleep(LATE_BY);
                stream.get_mut().write_all(format!("{usual}\r\n").as_bytes()).and_then(|()| stream.get_mut().flush()).is_ok()
            }
            SILENT => {
                let _ = std::io::copy(stream, &mut std::io::sink());
                false
            }
            answer => stream.get_mut().write_all(format!("{answer}\r\n").as_bytes()).and_then(|()| stream.get_mut().flush()).is_ok(),
        }
    };
    if greets && !say(&mut stream, "HELLO", "220 mail.test ready") {
        return None;
    }
    loop {
        let mut line = String::new();
        if stream.read_line(&mut line).unwrap_or(0) == 0 {
            return None;
        }
        let line = line.trim_end().to_string();
        {
            let mut heard = heard.lock().unwrap();
            if !secure {
                heard.in_clear.push(line.clone());
            }
            heard.lines.push(line.clone());
        }
        let command = line.split([' ', ':']).next().unwrap_or("").to_uppercase();
        let offers = {
            let starttls = (manner.speaks == Speaks::Starttls && !secure).then_some("STARTTLS");
            let mut all: Vec<&str> = manner.offers.iter().copied().chain(starttls).collect();
            let last = all.pop().unwrap_or("HELP");
            let mut said = String::from("250-mail.test\r\n");
            all.iter().for_each(|offer| said += &format!("250-{offer}\r\n"));
            said + &format!("250 {last}")
        };
        let usual = match command.as_str() {
            "EHLO" => offers.as_str(),
            "AUTH" => "235 2.7.0 Accepted",
            "STARTTLS" => "220 2.0.0 Ready",
            "DATA" => "354 Go ahead",
            "QUIT" => "221 2.0.0 Bye",
            _ => "250 2.0.0 OK",
        };
        if !say(&mut stream, &command, usual) || command == "QUIT" {
            return None;
        }
        let refused = manner.answers.iter().any(|(when, _)| *when == command);
        if command == "STARTTLS" && !refused {
            return Some(stream.into_inner());
        }
        if command == "DATA" && !refused {
            let mut letter = Vec::new();
            while !letter.ends_with(b"\r\n.\r\n") {
                if stream.read_until(b'\n', &mut letter).unwrap_or(0) == 0 {
                    return None;
                }
            }
            letter.truncate(letter.len() - 3);
            heard.lock().unwrap().letters.push(letter);
            if !say(&mut stream, ".", "250 2.0.0 Taken") {
                return None;
            }
        }
    }
}

impl Fake {
    fn carrier(&self, way: Way) -> Carrier {
        let server = Server {
            host: "127.0.0.1".into(),
            port: self.port,
            way,
            username: "ada".into(),
            password: "made-up-word".into(),
            silence: Duration::from_secs(20),
            taking: Duration::from_secs(20),
            trusted: Some(self.certificate.clone()),
        };
        Carrier { server, from: "ada@example.org".parse().unwrap(), call: None, leave: None, by_gmail: false }
    }

    /// What it heard so far (held once at a time).
    fn heard(&self) -> std::sync::MutexGuard<'_, Heard> {
        self.heard.lock().unwrap()
    }

    /// The calls it had, and the messages it took.
    fn counts(&self) -> (usize, usize) {
        let heard = self.heard();
        (heard.calls, heard.letters.len())
    }
}

impl Carrier {
    /// A message given as a book's is, by a user who does not stop it.
    fn post(&mut self, letter: Letter) -> AppResult<()> {
        self.deliver(letter, self.server.taking, &AtomicBool::new(false))
    }
}

const TLS: Way = Way::Over(MailSecurity::Tls);
const STARTTLS: Way = Way::Over(MailSecurity::Starttls);

// ---------------------------------------------------------------- reading a message

fn from_base64(text: &str) -> Vec<u8> {
    const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let (mut out, mut held, mut bits) = (Vec::new(), 0u32, 0);
    for letter in text.bytes().filter(|b| !b.is_ascii_whitespace() && *b != b'=' && *b != b'-') {
        held = (held << 6) | LETTERS.iter().position(|l| *l == letter).expect("base64") as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((held >> bits) as u8);
            held &= (1 << bits) - 1;
        }
    }
    out
}

fn from_percent(text: &str) -> String {
    let mut out = Vec::new();
    let mut bytes = text.bytes();
    while let Some(byte) = bytes.next() {
        out.push(if byte == b'%' { u8::from_str_radix(&format!("{}{}", bytes.next().unwrap() as char, bytes.next().unwrap() as char), 16).unwrap() } else { byte });
    }
    String::from_utf8(out).unwrap()
}

/// A message as a mail program reads it.
struct Opened {
    headers: Vec<(String, String)>,
    /// The attached file: its name, its kind, its bytes.
    file: Option<(String, String, Vec<u8>)>,
}

fn headers(text: &str) -> Vec<(String, String)> {
    let unfolded = text.replace("\r\n ", " ").replace("\r\n\t", " ");
    unfolded.lines().filter_map(|line| line.split_once(": ")).map(|(name, value)| (name.to_lowercase(), value.to_string())).collect()
}

fn header<'a>(headers: &'a [(String, String)], name: &str) -> &'a str {
    &headers.iter().find(|(n, _)| n == name).unwrap_or_else(|| panic!("no {name}")).1
}

/// The words of a header, some of them written "=?utf-8?b?…?=" (no space between two of those).
fn words(value: &str) -> String {
    let mut out = String::new();
    let mut after_encoded = false;
    for (n, word) in value.split(' ').filter(|w| !w.is_empty()).enumerate() {
        let encoded = word.strip_prefix("=?utf-8?b?").and_then(|w| w.strip_suffix("?="));
        if n > 0 && !(after_encoded && encoded.is_some()) {
            out.push(' ');
        }
        after_encoded = encoded.is_some();
        out += &encoded.map_or(word.to_string(), |encoded| String::from_utf8(from_base64(encoded)).unwrap());
    }
    out
}

/// The name of an attached file, plain or in the pieces of RFC 2231.
fn file_name(disposition: &str) -> String {
    let fields: Vec<(&str, &str)> = disposition.split(';').filter_map(|field| field.trim().split_once('=')).collect();
    if let Some((_, plain)) = fields.iter().find(|(name, _)| *name == "filename") {
        return plain.trim_matches('"').to_string();
    }
    let mut pieces = String::new();
    for n in 0.. {
        let Some((_, piece)) = fields.iter().find(|(name, _)| *name == format!("filename*{n}*") || (n == 0 && *name == "filename*")) else { break };
        pieces += piece.trim_matches('"');
    }
    from_percent(pieces.strip_prefix("utf-8''").unwrap_or_else(|| panic!("no name in {disposition}")))
}

fn open(letter: &[u8]) -> Opened {
    let text = std::str::from_utf8(letter).unwrap();
    assert!(text.is_ascii() && text.lines().all(|line| line.len() <= 998), "a message every server carries");
    // (a line that begins with a dot travels with one more)
    let text = text.replace("\r\n..", "\r\n.");
    let (head, body) = text.split_once("\r\n\r\n").unwrap();
    let headers = headers(head);
    let file = header(&headers, "content-type").split_once("boundary=\"").map(|(_, rest)| {
        let boundary = format!("--{}", rest.split('"').next().unwrap());
        let parts: Vec<&str> = body.split(boundary.as_str()).filter(|part| part.contains("\r\n\r\n")).collect();
        assert_eq!(parts.len(), 2, "a line of text and the file");
        let (head, held) = parts[1].split_once("\r\n\r\n").unwrap();
        let head = self::headers(head);
        assert_eq!(header(&head, "content-transfer-encoding"), "base64");
        (file_name(header(&head, "content-disposition")), header(&head, "content-type").to_string(), from_base64(held))
    });
    Opened { headers, file }
}

fn letter(bytes: Vec<u8>) -> Letter {
    Letter {
        to: "ada_1@kindle.com".parse().unwrap(),
        subject: "Mort".into(),
        text: "Mort, Terry Pratchett. Sent by Armarius.".into(),
        file: Some(Attached { name: "Mort - Terry Pratchett.epub".into(), kind: kind_of("EPUB"), bytes }),
    }
}

/// Bytes of every value, in no order.
fn bytes(count: usize) -> Vec<u8> {
    let mut held = 7u32;
    (0..count)
        .map(|_| {
            held = held.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (held >> 24) as u8
        })
        .collect()
}

// ---------------------------------------------------------------- the message and the server

#[test]
fn a_message_arrives_with_the_file_whole_its_name_its_sender_and_its_recipient() {
    for (speaks, way) in [(Speaks::Tls, TLS), (Speaks::Starttls, STARTTLS)] {
        let server = starts(Manner { speaks, ..Manner::default() });
        let mut carrier = server.carrier(way);
        let sent = bytes(200_000);
        for (name, title) in [("Mort - Terry Pratchett.epub", "Mort"), ("Éloge de l'ombre, 陰翳礼讃 - 谷崎潤一郎 (Jun'ichirō Tanizaki).epub", "Éloge de l'ombre, 陰翳礼讃")] {
            let mut letter = letter(sent.clone());
            letter.subject = title.into();
            letter.file.as_mut().unwrap().name = name.into();
            carrier.post(letter).unwrap();
            let opened = open(server.heard().letters.last().unwrap());
            assert_eq!((header(&opened.headers, "from"), header(&opened.headers, "to")), ("ada@example.org", "ada_1@kindle.com"));
            assert_eq!(words(header(&opened.headers, "subject")), title);
            assert!(header(&opened.headers, "message-id").ends_with("@example.org>"));
            assert!(!header(&opened.headers, "date").is_empty());
            let (file, kind, held) = opened.file.unwrap();
            assert_eq!((file.as_str(), kind.as_str()), (name, "application/epub+zip"));
            assert!(held == sent, "the same bytes");
        }
        drop(carrier);
        let heard = server.heard();
        // one call and one sign-in for the two
        assert_eq!((heard.calls, heard.count("AUTH"), heard.letters.len()), (1, 1, 2));
        assert!(heard.lines.iter().any(|l| l.starts_with("MAIL FROM:<ada@example.org> SIZE=")), "{:?}", heard.lines);
        assert_eq!(heard.count("RCPT TO:<ada_1@kindle.com>"), 2);
        let sign_in = heard.lines.iter().find_map(|l| l.strip_prefix("AUTH PLAIN ")).unwrap();
        assert_eq!(from_base64(sign_in), b"\0ada\0made-up-word");
        // nothing but the asking for TLS ever travelled in clear, and never the computer's name
        let clear: Vec<&str> = if speaks == Speaks::Starttls { vec!["EHLO [127.0.0.1]", "STARTTLS"] } else { vec![] };
        assert_eq!(heard.in_clear, clear);
    }
}

#[test]
fn the_check_is_a_message_from_the_account_to_itself() {
    let server = starts(Manner::default());
    server.carrier(TLS).check().unwrap();
    let opened = open(&server.heard().letters[0]);
    assert_eq!((header(&opened.headers, "from"), header(&opened.headers, "to")), ("ada@example.org", "ada@example.org"));
    assert!(opened.file.is_none());
}

#[test]
fn a_server_that_only_knows_the_older_sign_in_is_given_it() {
    // (it asks for the name, then for the password)
    let server = starts(Manner { offers: vec!["AUTH LOGIN"], answers: vec![("AUTH", "334 VXNlcm5hbWU6"), ("YWRH", "334 UGFzc3dvcmQ6"), ("BWFKZS11CC13B3JK", "235 OK")], ..Manner::default() });
    server.carrier(TLS).check().unwrap();
    let heard = server.heard();
    assert_eq!(heard.letters.len(), 1);
    // it says nothing of sizes, and is told none
    assert!(heard.lines.iter().any(|l| l == "MAIL FROM:<ada@example.org>"), "{:?}", heard.lines);
}

#[test]
fn no_password_travels_unless_the_call_is_secure() {
    let manner = |speaks, answers| Manner { speaks, answers, ..Manner::default() };
    for (what, manner, way, trusted) in [
        ("no TLS offered", manner(Speaks::Clear, vec![]), STARTTLS, true),
        ("TLS refused", manner(Speaks::Starttls, vec![("STARTTLS", "454 4.7.0 TLS not available")]), STARTTLS, true),
        ("no TLS where it was expected", manner(Speaks::Clear, vec![]), TLS, true),
        ("a certificate nobody vouches for", manner(Speaks::Tls, vec![]), TLS, false),
        ("the same, asked for", manner(Speaks::Starttls, vec![]), STARTTLS, false),
        ("the certificate of another server", Manner { name: "mail.example.org", ..Manner::default() }, TLS, true),
    ] {
        let server = starts(manner);
        let mut carrier = server.carrier(way);
        if !trusted {
            carrier.server.trusted = None;
        }
        let e = carrier.post(letter(bytes(100))).unwrap_err();
        assert_eq!(e.code, "mailNotSecure", "{what}: {e:?}");
        let heard = server.heard();
        assert_eq!((heard.count("AUTH"), heard.count("MAIL"), heard.letters.len()), (0, 0, 0), "{what}");
    }
}

#[test]
fn each_refusal_is_told_for_what_it_is() {
    for (at, answer, code) in [
        ("AUTH", "535 5.7.8 Username and Password not accepted", "mailRefused"),
        ("AUTH", "534 5.7.9 Application-specific password required", "mailRefused"),
        ("AUTH", "454 4.7.0 Temporary authentication failure", "mailFailed"),
        ("MAIL", "530 5.7.0 Authentication required", "mailRefused"),
        ("MAIL", "553 5.7.1 Sender address rejected: not owned by user", "mailSenderRefused"),
        ("MAIL", "552 5.3.4 Message size exceeds fixed limit", "mailTooLarge"),
        ("MAIL", "552 Message too big", "mailTooLarge"),
        ("MAIL", "451 4.3.0 Try again later", "mailFailed"),
        ("RCPT", "550 5.1.1 No such user", "mailRecipientRefused"),
        ("RCPT", "553 5.7.1 <ada@example.org>: Sender address rejected: not owned by user", "mailSenderRefused"),
        ("RCPT", "452 4.2.2 Mailbox full", "mailFailed"),
        ("DATA", "554 5.5.1 No valid recipients", "mailFailed"),
        (".", "552 5.3.4 Message too big", "mailTooLarge"),
        // a file Gmail does not carry, and a full mailbox, are not a matter of size
        (".", "552 5.7.0 This message was blocked because its content presents a potential security issue", "mailFailed"),
        (".", "552 5.2.2 Over quota", "mailFailed"),
        (".", "554 5.7.1 Spam message rejected", "mailFailed"),
        ("HELLO", "554 No service here", "mailFailed"),
    ] {
        // (it says no size, so that its own line is the detail)
        let server = starts(Manner { offers: vec!["AUTH PLAIN"], answers: vec![(at, answer)], ..Manner::default() });
        let e = server.carrier(TLS).post(letter(bytes(100))).unwrap_err();
        assert_eq!((e.code, e.detail.as_str()), (code, answer), "{at}");
    }
    // a server that takes no password
    let server = starts(Manner { offers: vec!["AUTH XOAUTH2"], ..Manner::default() });
    assert_eq!(server.carrier(TLS).post(letter(bytes(100))).unwrap_err().code, "mailRefused");
    // an answer to something else is not taken for a message sent
    let server = starts(Manner { answers: vec![("DATA", "250 2.0.0 OK")], ..Manner::default() });
    assert_eq!(server.carrier(TLS).post(letter(bytes(100))).unwrap_err().code, "mailFailed");
}

#[test]
fn a_server_that_is_not_there_is_unreachable() {
    let server = starts(Manner::default());
    let mut carrier = server.carrier(TLS);
    // a port nobody listens to (one just given up could be taken by the test beside)
    carrier.server.port = 1;
    let e = carrier.check().unwrap_err();
    assert_eq!(e.code, "mailUnreachable", "{e:?}");
    assert!(e.detail.starts_with("127.0.0.1:1: "), "{}", e.detail);
}

#[test]
fn a_server_gone_silent_is_given_up() {
    for (speaks, way) in [(Speaks::Tls, TLS), (Speaks::Starttls, STARTTLS)] {
        for at in ["HELLO", "EHLO", "STARTTLS", "AUTH", "MAIL", "RCPT", "DATA", "."] {
            if at == "STARTTLS" && speaks == Speaks::Tls {
                continue;
            }
            for answer in [SILENT, HANGS_UP] {
                let server = starts(Manner { speaks, answers: vec![(at, answer)], ..Manner::default() });
                let mut carrier = server.carrier(way);
                // (given up before its step, it is told the same, but for the last: that one has to be reached)
                carrier.server.silence = if at == "." { PATIENCE } else { Duration::from_millis(500) };
                carrier.server.taking = carrier.server.silence + Duration::from_millis(200);
                let began = Instant::now();
                let e = carrier.post(letter(bytes(100))).unwrap_err();
                // (once it has the whole message, it may have taken it)
                assert_eq!(e.code, if at == "." { "mailUnsure" } else { "mailSilent" }, "{at}: {e:?}");
                assert!(began.elapsed() < Duration::from_secs(15), "{at}: {:?}", began.elapsed());
            }
        }
    }
}

/// A server slower than `silence` to take a large file is waited for: given up, the book would be
/// sent a second time.
#[test]
fn a_server_slow_to_take_the_whole_message_is_waited_for() {
    std::thread::scope(|scope| {
        for (speaks, way) in [(Speaks::Tls, TLS), (Speaks::Starttls, STARTTLS)] {
            scope.spawn(move || {
                let server = starts(Manner { speaks, answers: vec![(".", LATE)], ..Manner::default() });
                let mut carrier = server.carrier(way);
                carrier.server.silence = PATIENCE;
                carrier.post(letter(bytes(300_000))).unwrap();
                // the call is still good for the next book
                carrier.post(letter(bytes(100))).unwrap();
                assert_eq!(server.counts(), (1, 2));
            });
        }
    });
    // a server late before it has the message is given up, as it was: nothing left
    let server = starts(Manner { answers: vec![("DATA", LATE)], ..Manner::default() });
    let mut carrier = server.carrier(TLS);
    carrier.server.silence = Duration::from_millis(300);
    assert_eq!(carrier.post(letter(bytes(100))).unwrap_err().code, "mailSilent");
    // and the check of the account does not wait longer than for any other answer
    let server = starts(Manner { answers: vec![(".", SILENT)], ..Manner::default() });
    let mut carrier = server.carrier(TLS);
    carrier.server.silence = Duration::from_millis(300);
    let began = Instant::now();
    assert_eq!(carrier.check().unwrap_err().code, "mailSilent");
    assert!(began.elapsed() < Duration::from_secs(15), "{:?}", began.elapsed());
}

#[test]
fn a_message_larger_than_the_server_takes_is_not_offered() {
    let server = starts(Manner { offers: vec!["SIZE 100000", "AUTH PLAIN"], ..Manner::default() });
    let mut carrier = server.carrier(TLS);
    let e = carrier.post(letter(bytes(100_000))).unwrap_err();
    assert_eq!(e.code, "mailTooLarge");
    assert_eq!(server.heard().count("MAIL"), 0);
    // what is said is the largest file that goes, and it does
    let largest: usize = e.detail.parse().unwrap();
    assert!((70_000..74_000).contains(&largest), "{largest}");
    carrier.post(letter(bytes(largest))).unwrap();
    assert_eq!(carrier.post(letter(bytes(largest + 200))).unwrap_err().code, "mailTooLarge");
    assert_eq!(server.counts(), (1, 1));
    // no limit said, or none at all
    for offers in [vec!["AUTH PLAIN"], vec!["SIZE 0", "AUTH PLAIN"], vec!["SIZE", "AUTH PLAIN"]] {
        starts(Manner { offers, ..Manner::default() }).carrier(TLS).post(letter(bytes(100_000))).unwrap();
    }
}

#[test]
fn a_call_the_server_ended_between_two_books_is_made_again() {
    let server = starts(Manner { answers: vec![("NOOP", "421 4.4.2 Idle for too long")], ..Manner::default() });
    let mut carrier = server.carrier(TLS);
    carrier.post(letter(bytes(100))).unwrap();
    carrier.post(letter(bytes(100))).unwrap();
    assert_eq!(server.counts(), (2, 2));
}

#[test]
fn an_address_is_one_address_alone() {
    assert_eq!(address("  ada_1@kindle.com ").unwrap(), "ada_1@kindle.com");
    for wrong in ["", "ada", "@example.org", "ada@", "Ada <ada@example.org>", "a@example.org, b@example.org", "ada@example.org\r\nRCPT TO:<b@example.org>", "é@example.org"] {
        assert_eq!(address(wrong).unwrap_err().code, "mailBadAddress", "{wrong}");
    }
}

fn account(port: u16) -> Settings {
    let account = MailAccount { address: "ada@example.org".into(), host: "smtp.example.org".into(), port, security: MailSecurity::Tls, username: "ada".into(), sign_in: None };
    Settings { mail: Some(account), mail_password: Some("made-up-word".into()), ..Settings::default() }
}

#[test]
fn a_trial_sends_to_this_computer_or_nowhere() {
    let server = starts(Manner { speaks: Speaks::Clear, offers: vec!["SIZE 0"], ..Manner::default() });
    let mut carrier = Carrier::through(Path::new("nowhere"), &account(465), Some(&format!("127.0.0.1:{}", server.port))).unwrap();
    carrier.check().unwrap();
    // neither TLS nor sign-in: the password is not told
    assert_eq!((server.counts(), server.heard().count("AUTH")), ((1, 1), 0));
    assert_eq!(Carrier::through(Path::new("nowhere"), &account(465), Some("[::1]:2525")).unwrap().server.way, Way::InClear);
    for elsewhere in ["192.168.1.10:25", "8.8.8.8:25", "0.0.0.0:25", "smtp.example.org:465", "localhost:25", "127.0.0.1", "127.0.0.1:0", "nonsense"] {
        let e = Carrier::through(Path::new("nowhere"), &account(465), Some(elsewhere)).err().unwrap_or_else(|| panic!("{elsewhere} was taken"));
        assert_eq!(e.code, "mailUnreachable", "{elsewhere}");
    }
    // without it, the account's own server, over TLS
    let carrier = Carrier::through(Path::new("nowhere"), &account(465), None).unwrap();
    assert_eq!((carrier.server.host.as_str(), carrier.server.port, carrier.server.way, carrier.server.silence), ("smtp.example.org", 465, TLS, Duration::from_secs(45)));
}

#[test]
fn no_account_and_no_password_are_said_before_any_call() {
    let code = |settings: &Settings| Carrier::through(Path::new("nowhere"), settings, Some("127.0.0.1:9")).err().unwrap().code;
    assert_eq!(code(&Settings::default()), "mailNoAccount");
    assert_eq!(code(&Settings { mail_password: None, ..account(465) }), "mailNoPassword");
    assert_eq!(code(&Settings { mail_password: Some(" ".into()), ..account(465) }), "mailNoPassword");
}

// ---------------------------------------------------------------- the books

const NOW: i64 = 1_795_429_900;

/// A library made for one test, removed at its end.
struct Shelf {
    tmp: PathBuf,
    library: PathBuf,
    data: PathBuf,
}

impl Shelf {
    fn new(name: &str) -> Shelf {
        let tmp = std::env::temp_dir().join(format!("armarius-by-mail-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let shelf = Shelf { library: tmp.join("library"), data: tmp.join("data"), tmp };
        fs::create_dir_all(shelf.tmp.join("inbox")).unwrap();
        folder::open(&shelf.data, &shelf.library, 0).unwrap();
        shelf
    }

    fn epub(&self, title: &str) -> i64 {
        let file = self.tmp.join("inbox").join(format!("{title}.epub"));
        convert::tests::titled_epub(&file, title);
        self.add(&file)
    }

    fn add(&self, file: &Path) -> i64 {
        add::add(&self.library, &self.data, &[file.to_path_buf()], 0, |_, _| {}).unwrap().books[0].id
    }

    fn dir(&self, id: i64) -> PathBuf {
        self.library.join(index::by_id(&self.data, id).unwrap().unwrap().folder)
    }

    fn azw3(&self, id: i64) -> PathBuf {
        let made = convert::convert(&self.library, &self.data, id, None, "AZW3", NOW, &AtomicBool::new(false), &|_| {}).unwrap();
        self.dir(id).join(made.file.name)
    }

    fn kindle(&self) -> Remembered {
        let added = shelf::add_by_mail(&self.library, "Ada's Kindle", "kindle", "ada_1@kindle.com").unwrap();
        shelf::remembered(&self.library, &added.key).unwrap()
    }

    fn send(&self, carrier: &mut Carrier, books: &[i64], chosen: Option<&str>, allowed: Converting) -> SendReport {
        send(&self.library, &self.data, &self.kindle(), carrier, books, chosen, allowed, NOW, &AtomicBool::new(false), |_, _, _| {}, &|_, _, _| {}).unwrap()
    }
}

impl Drop for Shelf {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.tmp);
    }
}

const CONVERTED: Converting = Converting { better: true, needed: true, pages: false };
const AS_IT_IS: Converting = Converting { better: true, needed: false, pages: false };

#[test]
fn a_kindle_is_sent_the_epub_with_the_cards_details_and_not_the_azw3() {
    let shelf = Shelf::new("epub");
    let id = shelf.epub("Mort");
    shelf.azw3(id);
    let mut card = Card::read(&shelf.dir(id)).unwrap();
    assert_eq!(card.files.len(), 2);
    card.title = "Mort, 死神の弟子".into();
    card.write(&shelf.dir(id)).unwrap();
    let own = shelf.dir(id).join(&card.files.iter().find(|f| f.format == "EPUB").unwrap().name);
    let before = fs::read(&own).unwrap();

    let server = starts(Manner::default());
    let report = shelf.send(&mut server.carrier(TLS), &[id], None, CONVERTED);
    assert_eq!((report.sent.clone(), report.converted.len(), report.failed.len(), report.no_format.len()), (vec![id], 0, 0, 0));
    let opened = open(&server.heard().letters[0]);
    assert_eq!(words(header(&opened.headers, "subject")), "Mort, 死神の弟子");
    assert_eq!(header(&opened.headers, "to"), "ada_1@kindle.com");
    let (name, _, held) = opened.file.unwrap();
    assert_eq!(name, "Mort, 死神の弟子 - Terry Pratchett.epub");
    assert_eq!(report.bytes, held.len() as u64);
    let arrived = shelf.tmp.join("arrived.epub");
    fs::write(&arrived, held).unwrap();
    assert_eq!(bookfile::read(&arrived).title, "Mort, 死神の弟子");
    // the library's own file is not touched
    assert_eq!(fs::read(&own).unwrap(), before);

    // the file picked by hand is that one or none
    let report = shelf.send(&mut server.carrier(TLS), &[id], Some("AZW3"), CONVERTED);
    assert_eq!((report.sent.len(), report.no_format.len(), report.no_format[0].code), (0, 1, "noReaderFormat"));
    let report = shelf.send(&mut server.carrier(TLS), &[id], Some("epub"), AS_IT_IS);
    assert_eq!(report.sent, [id]);
    assert_eq!(server.counts(), (2, 2));
}

#[test]
fn a_book_with_only_an_azw3_is_converted_before_it_goes_to_a_kindle() {
    let maker = Shelf::new("maker");
    let made = maker.azw3(maker.epub("Mort"));
    let shelf = Shelf::new("azw3");
    let id = shelf.add(&made);
    let server = starts(Manner::default());
    // said before, as the window asks
    let formats = index::books(&shelf.data, &[id]).unwrap()[0].formats.clone();
    assert!(matches!(plan("kindle", &formats, None), Plan::Convert { ref from, ref to, .. } if from == "AZW3" && to == "EPUB"));
    // without the yes, it does not go, and nobody is called
    let report = shelf.send(&mut server.carrier(TLS), &[id], None, AS_IT_IS);
    assert_eq!((report.sent.len(), report.no_format.len(), server.counts()), (0, 1, (0, 0)));
    let report = shelf.send(&mut server.carrier(TLS), &[id], None, CONVERTED);
    assert_eq!((report.sent.clone(), report.converted.clone(), report.failed.len()), (vec![id], vec![id], 0));
    let (name, kind, held) = open(&server.heard().letters[0]).file.unwrap();
    assert!(name.ends_with(".epub") && held.starts_with(b"PK"), "{name}");
    assert_eq!(kind, "application/epub+zip");
    // the EPUB made stays in the library
    assert_eq!(Card::read(&shelf.dir(id)).unwrap().files.len(), 2);
}

#[test]
fn a_book_renamed_while_it_was_converted_goes_under_its_new_name() {
    let maker = Shelf::new("maker-renamed");
    let made = maker.azw3(maker.epub("Mort"));
    let shelf = Shelf::new("renamed");
    let id = shelf.add(&made);
    let server = starts(Manner::default());
    let done = std::cell::Cell::new(false);
    let before = shelf.dir(id);
    let report = send(&shelf.library, &shelf.data, &shelf.kindle(), &mut server.carrier(TLS), &[id], None, CONVERTED, NOW, &AtomicBool::new(false), |_, _, _| {}, &|_, _, percent| {
        if percent == 50.0 && !done.replace(true) {
            let authors = folder::edit::details(&shelf.library, &shelf.data, id).unwrap().book.authors;
            let edit = folder::edit::Edit { title: "Mortimer".into(), authors, ..Default::default() };
            folder::edit::update_noted(&shelf.library, &shelf.data, id, &edit, NOW + 50, &mut Vec::new()).unwrap();
        }
    })
    .unwrap();
    assert!(done.get() && shelf.dir(id) != before);
    assert_eq!((report.sent, report.converted, report.no_format.len(), report.failed.len()), (vec![id], vec![id], 0, 0));
    let opened = open(&server.heard().letters[0]);
    assert_eq!(words(header(&opened.headers, "subject")), "Mortimer");
    assert!(opened.file.unwrap().0.starts_with("Mortimer - "));
}

#[test]
fn a_book_removed_while_another_was_converted_is_said() {
    let maker = Shelf::new("maker-removed");
    let made = maker.azw3(maker.epub("Mort"));
    let shelf = Shelf::new("removed");
    let (first, second) = (shelf.add(&made), shelf.epub("Eric"));
    let server = starts(Manner::default());
    let done = std::cell::Cell::new(false);
    let report = send(&shelf.library, &shelf.data, &shelf.kindle(), &mut server.carrier(TLS), &[first, second], None, CONVERTED, NOW, &AtomicBool::new(false), |_, _, _| {}, &|_, _, percent| {
        if percent == 50.0 && !done.replace(true) {
            // (into the made-up library's own bin, never the system's)
            folder::edit::remove_with(&shelf.library, &shelf.data, second, &|_| Err("no bin".into())).unwrap();
        }
    })
    .unwrap();
    let failed: Vec<_> = report.failed.iter().map(|p| (p.book, p.code, p.detail.as_str())).collect();
    assert_eq!((report.sent, failed, server.counts().1), (vec![first], vec![(second, "bookNotInLibrary", "Eric")], 1));
}

/// The same when the server takes nothing: its turn never comes, and it is still said not sent.
#[test]
fn a_book_removed_meanwhile_is_said_with_those_a_fault_of_the_account_left() {
    let maker = Shelf::new("maker-refused");
    let made = maker.azw3(maker.epub("Mort"));
    let shelf = Shelf::new("refused");
    let (first, second) = (shelf.add(&made), shelf.epub("Eric"));
    let server = starts(Manner { answers: vec![("AUTH", "535 5.7.8 Not accepted")], ..Manner::default() });
    let done = std::cell::Cell::new(false);
    let report = send(&shelf.library, &shelf.data, &shelf.kindle(), &mut server.carrier(TLS), &[first, second], None, CONVERTED, NOW, &AtomicBool::new(false), |_, _, _| {}, &|_, _, percent| {
        if percent == 50.0 && !done.replace(true) {
            // (into the made-up library's own bin, never the system's)
            folder::edit::remove_with(&shelf.library, &shelf.data, second, &|_| Err("no bin".into())).unwrap();
        }
    })
    .unwrap();
    let failed: Vec<_> = report.failed.iter().map(|p| (p.book, p.code, p.title.as_str())).collect();
    assert_eq!(failed, [(first, "mailRefused", "Mort"), (second, "mailRefused", "Eric")]);
}

#[test]
fn the_file_picked_by_hand_is_planned_as_it_is_or_not_at_all() {
    let formats = ["EPUB".to_string(), "AZW3".to_string()];
    assert_eq!(plan("kindle", &formats, None), Plan::Send { format: "EPUB".into() });
    assert_eq!(plan("kindle", &formats, Some("epub")), Plan::Send { format: "EPUB".into() });
    assert_eq!(plan("kindle", &formats, Some("AZW3")), Plan::Impossible { why: Blocked::NoTarget });
    assert_eq!(plan("kindle", &formats, Some("PDF")), Plan::Impossible { why: Blocked::NoSource });
}

#[test]
fn a_file_over_what_the_reader_takes_is_refused_before_any_call() {
    let shelf = Shelf::new("large");
    let (large, small) = (shelf.epub("Mort"), shelf.epub("Sourcery"));
    let card = Card::read(&shelf.dir(large)).unwrap();
    let limit = by_mail("kindle").limit.unwrap();
    fs::OpenOptions::new().write(true).open(shelf.dir(large).join(&card.files[0].name)).unwrap().set_len(limit + 1).unwrap();
    let server = starts(Manner::default());
    let report = shelf.send(&mut server.carrier(TLS), &[large], None, CONVERTED);
    assert_eq!((report.failed[0].code.to_string(), report.failed[0].detail.clone()), ("mailTooLarge".to_string(), limit.to_string()));
    assert_eq!(server.counts(), (0, 0));
    // and the next book goes
    let report = shelf.send(&mut server.carrier(TLS), &[large, small], None, CONVERTED);
    assert_eq!((report.sent, report.failed.len()), (vec![small], 1));
}

#[test]
fn a_fault_of_the_account_is_not_met_again_for_each_book() {
    let shelf = Shelf::new("fault");
    let books = [shelf.epub("Mort"), shelf.epub("Sourcery"), shelf.epub("Pyramids")];
    let server = starts(Manner { answers: vec![("AUTH", "535 5.7.8 Not accepted")], ..Manner::default() });
    let report = shelf.send(&mut server.carrier(TLS), &books, None, CONVERTED);
    assert_eq!((report.sent.len(), server.counts()), (0, (1, 0)));
    let mut failed: Vec<i64> = report.failed.iter().filter(|p| p.code == "mailRefused" && !p.title.is_empty()).map(|p| p.book).collect();
    failed.sort_unstable();
    let mut all = books.to_vec();
    all.sort_unstable();
    assert_eq!(failed, all);
    // a message refused for itself does not stop the others
    let server = starts(Manner { answers: vec![(".", "554 5.7.1 Refused")], ..Manner::default() });
    let report = shelf.send(&mut server.carrier(TLS), &books, None, CONVERTED);
    assert_eq!((report.failed.len(), server.counts().1), (3, 3));
    assert!(report.failed.iter().all(|p| p.code == "mailFailed" && p.detail == "554 5.7.1 Refused"));
}

#[test]
fn a_sending_stopped_goes_no_further_than_its_book() {
    let shelf = Shelf::new("stopped");
    let books = [shelf.epub("Mort"), shelf.epub("Sourcery")];
    let server = starts(Manner::default());
    let cancel = AtomicBool::new(false);
    let told = Mutex::new(Vec::new());
    let progress = |done, total, title: &str| {
        told.lock().unwrap().push((done, total, title.to_string()));
        cancel.store(true, Ordering::Relaxed);
    };
    let report = send(&shelf.library, &shelf.data, &shelf.kindle(), &mut server.carrier(TLS), &books, None, CONVERTED, NOW, &cancel, progress, &|_, _, _| {}).unwrap();
    assert_eq!((report.sent, report.cancelled, server.counts().1), (vec![books[0]], true, 1));
    assert_eq!(told.lock().unwrap()[0], (0, 2, "Mort".to_string()));
}

/// The one book the server was given whole may have left; those after it did not.
#[test]
fn a_book_that_may_have_left_is_told_apart_from_those_that_did_not() {
    let shelf = Shelf::new("unsure");
    let books = [shelf.epub("Mort"), shelf.epub("Sourcery"), shelf.epub("Pyramids")];
    let server = starts(Manner { answers: vec![(".", SILENT)], ..Manner::default() });
    let mut carrier = server.carrier(TLS);
    (carrier.server.silence, carrier.server.taking) = (PATIENCE, PATIENCE + Duration::from_millis(200));
    let report = shelf.send(&mut carrier, &books, None, CONVERTED);
    assert_eq!((report.sent.len(), report.cancelled, server.counts()), (0, false, (1, 1)));
    let mut told: Vec<(i64, &str)> = report.failed.iter().map(|p| (p.book, p.code)).collect();
    assert_eq!(told.remove(0), (books[0], "mailUnsure"));
    told.sort_unstable();
    let mut after = vec![(books[1], "mailSilent"), (books[2], "mailSilent")];
    after.sort_unstable();
    assert_eq!(told, after);
}

/// "Stop" pressed while the server takes its time over a message: it is not waited for to the end.
#[test]
fn a_sending_stopped_while_the_server_takes_the_message_ends_there() {
    let shelf = Shelf::new("stopped-late");
    let books = [shelf.epub("Mort"), shelf.epub("Sourcery")];
    let server = starts(Manner { answers: vec![(".", SILENT)], ..Manner::default() });
    let mut carrier = server.carrier(TLS);
    (carrier.server.silence, carrier.server.taking) = (PATIENCE, Duration::from_secs(60));
    let cancel = AtomicBool::new(false);
    let began = Instant::now();
    let report = std::thread::scope(|scope| {
        scope.spawn(|| {
            // (once the message is with the server)
            while server.counts().1 == 0 && began.elapsed() < Duration::from_secs(20) {
                std::thread::sleep(Duration::from_millis(50));
            }
            cancel.store(true, Ordering::Relaxed);
        });
        send(&shelf.library, &shelf.data, &shelf.kindle(), &mut carrier, &books, None, CONVERTED, NOW, &cancel, |_, _, _| {}, &|_, _, _| {}).unwrap()
    });
    assert!(began.elapsed() < Duration::from_secs(25), "{:?}", began.elapsed());
    let told: Vec<(i64, &str)> = report.failed.iter().map(|p| (p.book, p.code)).collect();
    assert_eq!((report.cancelled, told, server.counts().1), (true, vec![(books[0], "mailUnsure")], 1));
}

#[test]
fn a_reader_without_an_address_is_sent_nothing() {
    let shelf = Shelf::new("nowhere");
    let id = shelf.epub("Mort");
    let reader = shelf.kindle();
    shelf::set_address(&shelf.library, &reader.key, None).unwrap();
    let reader = shelf::remembered(&shelf.library, &reader.key).unwrap();
    let server = starts(Manner::default());
    let sent = send(&shelf.library, &shelf.data, &reader, &mut server.carrier(TLS), &[id], None, CONVERTED, NOW, &AtomicBool::new(false), |_, _, _| {}, &|_, _, _| {});
    assert_eq!(sent.err().unwrap().code, "mailNoAddress");
    assert_eq!(server.counts(), (0, 0));
}

/// A reader plugged in and read again keeps the address given to it, and the library what it sent
/// it by mail: a Kindle's disk says nothing of those books.
#[test]
fn an_address_and_the_books_mailed_stay_when_the_reader_is_read_again() {
    let shelf = Shelf::new("again");
    let (mailed, by_cable) = (shelf.epub("Mort"), shelf.epub("Sourcery"));
    let device = crate::device::Device {
        root: "nowhere".into(),
        transport: "disk",
        fixed: false,
        key: "kindle-1".into(),
        name: "Kindle".into(),
        profile: "kindle".into(),
        recognised: "auto",
        formats: vec!["AZW3"],
        books_folder: "documents".into(),
        firmware: None,
        free_bytes: None,
        total_bytes: None,
    };
    shelf::remember(&shelf.library, &shelf.data, &device, &[], NOW).unwrap();
    shelf::set_address(&shelf.library, "kindle-1", Some("ada_1@kindle.com")).unwrap();
    shelf::remember_mailed(&shelf.library, &shelf.data, "kindle-1", &[mailed]).unwrap();
    shelf::remember_mailed(&shelf.library, &shelf.data, "kindle-1", &[mailed]).unwrap();
    shelf::remember_sent(&shelf.library, &shelf.data, &device, &[by_cable], NOW).unwrap();
    let known = || shelf::known(&shelf.library, &shelf.data).remove(0);
    let (mut both, seen) = (vec![mailed, by_cable], known());
    both.sort_unstable();
    assert_eq!((seen.books, seen.address.as_deref()), (both, Some("ada_1@kindle.com")));
    // read again, with nothing of the library on it
    shelf::remember(&shelf.library, &shelf.data, &device, &[], NOW + 60).unwrap();
    let seen = known();
    assert_eq!((seen.books, seen.address.as_deref()), (vec![mailed], Some("ada_1@kindle.com")));
    assert_eq!(seen.mail_formats, by_mail("kindle").formats);
}

/// A card that names a file outside its book's folder (session CR1 of the audit): it is not there,
/// and nothing of it leaves by mail.
#[test]
fn a_file_outside_the_book_s_folder_is_not_attached() {
    let tmp = std::env::temp_dir().join(format!("armarius-mail-outside-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let dir = tmp.join("library/Ann Author/Alpha");
    fs::create_dir_all(&dir).unwrap();
    let secret = tmp.join("secret.txt");
    fs::write(&secret, "nobody was to read this").unwrap();
    fs::write(dir.join("Alpha.txt"), "Alpha's own words").unwrap();
    let card = |name: &str| Card { files: vec![folder::card::BookFile { name: name.into(), format: "TXT".into(), size: 23, sha256: None, converted: None }], ..Default::default() };
    for name in ["../../../secret.txt", r"..\..\..\secret.txt", secret.to_str().unwrap()] {
        assert_eq!(attachment(&dir, &card(name), &["TXT"], &by_mail("kindle")).err().map(|e| e.code), Some("noReaderFormat"), "{name}");
    }
    assert_eq!(attachment(&dir, &card("Alpha.txt"), &["TXT"], &by_mail("kindle")).unwrap().bytes, b"Alpha's own words");
    let _ = fs::remove_dir_all(&tmp);
}
