//! Books sent to an e-reader by mail: one message a book, the file attached, from the user's own
//! mail account to the address its maker gave the reader. What it is, what is known of each maker
//! and what Armarius cannot know are in `docs/MAIL.md`.
//!
//! The account's server is spoken to over SMTP by the `lettre` crate, step by step rather than
//! through its transport: each refusal is told for the step it was met at (the call, the sign-in,
//! the sender, the reader's address, the message). The password and the message only ever travel
//! over TLS, whose certificate is checked: a server that offers none is refused before the
//! password is sent.
//!
//! An account signed in to without a password (`sign_in`) sends with the leave its provider gave: at
//! Microsoft over SMTP as well, the token in the password's place (`XOAUTH2`); at Google through
//! Gmail's own interface (`gmail`).
//!
//! With `ARMARIUS_MAIL_AT` set to an address of this computer (`127.0.0.1:<port>`), every message
//! goes there, in clear and without sign-in, in place of the account's server. Set to anything
//! else, nothing is sent at all: a trial never writes to a real address by a slip of the hand. With
//! `ARMARIUS_SOURCES_AT` (`net`), Gmail's interface is that server's, and Microsoft's server is not
//! called.

use crate::bookfile::{self, embed};
use crate::convert::plan::{self, Blocked, Plan};
use crate::device::shelf::Remembered;
use crate::device::{ByMail, Converting, Problem, Ready, SendReport, by_mail, make_ready};
use crate::error::{AppError, AppResult};
use crate::folder::card::{COVER_FILE, Card, own_file};
use crate::folder::{index, names};
use crate::net;
use crate::settings::{self, MailSecurity, MailSignIn, Settings};
use lettre::Address;
use lettre::message::header::{ContentTransferEncoding, ContentType};
use lettre::message::{Attachment, Body, Mailbox, Message, MultiPart, SinglePart};
use lettre::transport::smtp::Error as SmtpError;
use lettre::transport::smtp::authentication::{Credentials, Mechanism};
use lettre::transport::smtp::client::{SmtpConnection, TlsParameters};
use lettre::transport::smtp::commands::{Auth, Data, Ehlo, Mail, Rcpt};
use lettre::transport::smtp::extension::{ClientId, MailParameter};
use lettre::transport::smtp::response::{Response, Severity};
use std::cell::Cell;
use std::error::Error as _;
use std::fs;
use std::net::{Ipv4Addr, SocketAddr, ToSocketAddrs};
use std::path::Path;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

mod gmail;
pub mod sign_in;
#[cfg(test)]
mod tests;

use sign_in::Leave;

/// A server that says nothing for this long is given up, as a reader that speaks MTP is.
const SILENCE: Duration = Duration::from_secs(45);
/// How long a server may take to answer once it has the whole message: the ten minutes the standard
/// asks for (RFC 5321, 4.5.3.2.6), so that a message it took is not sent a second time. A large file
/// is still leaving the computer in part of them, and may be looked at for viruses in the others.
const TAKING: Duration = Duration::from_secs(600);
/// How often a sending stopped by the user is looked at during that wait.
const LOOK: Duration = Duration::from_secs(1);
/// How long the goodbye may take, once there is nothing more to learn from the server.
const GOODBYE: Duration = Duration::from_secs(5);
/// A call left without a word for longer than this (a book was being converted) is made again.
const IDLE: Duration = Duration::from_secs(60);

/// A mail address as typed, its spaces taken away; `mailBadAddress` for anything that is not one
/// address alone ("Ada <ada@example.org>" is not). An address with letters outside ASCII is not
/// taken: few servers carry one.
pub fn address(typed: &str) -> AppResult<String> {
    let address = typed.trim();
    match address.parse::<Address>() {
        Ok(_) if address.is_ascii() => Ok(address.to_string()),
        _ => Err(AppError::new("mailBadAddress", address)),
    }
}

fn parsed(address: &str) -> AppResult<Address> {
    address.parse().map_err(|_| AppError::new("mailBadAddress", address))
}

// ---------------------------------------------------------------- the server

/// What stands in for the account's server in a trial (`ARMARIUS_MAIL_AT`), read once.
static STAND_IN: LazyLock<Option<String>> = LazyLock::new(|| std::env::var("ARMARIUS_MAIL_AT").ok().filter(|at| !at.trim().is_empty()));

/// `at` when it is an address of this computer with a port; anything else is refused.
fn stand_in_of(at: &str) -> AppResult<SocketAddr> {
    at.trim()
        .parse::<SocketAddr>()
        .ok()
        .filter(|at| at.ip().is_loopback() && at.port() != 0)
        .ok_or_else(|| AppError::new("mailUnreachable", format!("ARMARIUS_MAIL_AT is not an address of this computer: {at}")))
}

/// How the server is spoken to.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    Over(MailSecurity),
    /// The server of a trial, on this computer: neither TLS nor sign-in.
    InClear,
}

struct Server {
    host: String,
    port: u16,
    way: Way,
    username: String,
    password: String,
    silence: Duration,
    /// How long it may take to answer a book's whole message (`TAKING`).
    taking: Duration,
    /// The certificate of a test's own server.
    #[cfg(test)]
    trusted: Option<lettre::transport::smtp::client::Certificate>,
}

/// A call to the server, open and signed in.
struct Call {
    conn: SmtpConnection,
    /// Whether the server says how large a message may be, and its limit when it has one.
    sizes: bool,
    limit: Option<u64>,
    /// When it last answered.
    heard: Instant,
}

/// The steps of a sending, for what a refusal at each means.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Calling,
    Securing,
    SigningIn,
    Sender,
    Recipient,
    Message,
}

impl Server {
    fn tls(&self) -> AppResult<TlsParameters> {
        let builder = TlsParameters::builder(self.host.clone());
        #[cfg(test)]
        let builder = self.trusted.iter().fold(builder, |b, certificate| b.add_root_certificate(certificate.clone()));
        builder.build().map_err(|e| AppError::new("mailNotSecure", e))
    }

    /// Calls the server and signs in: with the password, or with a provider's `token`.
    fn call(&self, token: Option<&str>) -> AppResult<Call> {
        // (the computer's own name is not told: the address every program may give)
        let hello = ClientId::Ipv4(Ipv4Addr::LOCALHOST);
        let tls = if self.way == Way::InClear { None } else { Some(self.tls()?) };
        let mut conn = self.connect(&hello, tls.as_ref().filter(|_| self.way == Way::Over(MailSecurity::Tls)))?;
        if let (Way::Over(MailSecurity::Starttls), Some(tls)) = (self.way, &tls) {
            if !conn.can_starttls() {
                goodbye(conn);
                return Err(AppError::new("mailNotSecure", "the server offers no TLS (STARTTLS)"));
            }
            conn.starttls(tls, &hello).map_err(|e| told(&e, Step::Securing))?;
        }
        // asked again for the largest message it takes, which lettre does not keep
        let answer = conn.command(Ehlo::new(hello)).map_err(|e| told(&e, Step::Calling))?;
        let size = answer.message().find_map(|line| {
            let mut words = line.split_whitespace();
            words.next().filter(|word| word.eq_ignore_ascii_case("SIZE")).map(|_| words.next().and_then(|n| n.parse::<u64>().ok()))
        });
        if self.way != Way::InClear {
            let (ways, none): (&[Mechanism], _) = match token {
                None => (&[Mechanism::Plain, Mechanism::Login], AppError::new("mailRefused", "the server takes no password (it offers neither PLAIN nor LOGIN)")),
                Some(_) => (&[Mechanism::Xoauth2], AppError::new("mailFailed", "the server takes no sign-in without a password (it does not offer XOAUTH2)")),
            };
            if conn.server_info().get_auth_mechanism(ways).is_none() {
                goodbye(conn);
                return Err(none);
            }
            let signed_in = match token {
                None => conn.auth(ways, &Credentials::new(self.username.clone(), self.password.clone())),
                Some(token) => with_token(&mut conn, Credentials::new(self.username.clone(), token.to_string())),
            };
            if let Err(e) = signed_in {
                return Err(hung_up(conn, &e, Step::SigningIn));
            }
        }
        // (a limit of 0 is no limit)
        Ok(Call { conn, sizes: size.is_some(), limit: size.flatten().filter(|n| *n > 0), heard: Instant::now() })
    }

    /// The first of the server's addresses that answers the call. Each is given `silence`, and no
    /// other is tried once that much has gone by.
    fn connect(&self, hello: &ClientId, tls: Option<&TlsParameters>) -> AppResult<SmtpConnection> {
        let began = Instant::now();
        let unreachable = |e: &dyn std::fmt::Display| AppError::new("mailUnreachable", format!("{}:{}: {e}", self.host, self.port));
        let addresses = (self.host.as_str(), self.port).to_socket_addrs().map_err(|e| unreachable(&e))?;
        let mut last = unreachable(&"no address");
        for address in addresses {
            match SmtpConnection::connect(address, Some(self.silence), hello, tls, None) {
                Ok(conn) => return Ok(conn),
                Err(e) => last = told(&e, Step::Calling),
            }
            if last.code != "mailUnreachable" || began.elapsed() >= self.silence {
                break;
            }
        }
        if last.code == "mailUnreachable" { Err(unreachable(&last.detail)) } else { Err(last) }
    }
}

/// Signs in with a token. A server may tell its refusal as a question first (334, the reason in it):
/// an empty line has it say the refusal itself.
fn with_token(conn: &mut SmtpConnection, credentials: Credentials) -> Result<Response, SmtpError> {
    let answer = conn.command(Auth::new(Mechanism::Xoauth2, credentials, None)?)?;
    if answer.has_code(334) { conn.command("\r\n") } else { Ok(answer) }
}

/// Ends a call politely, without waiting long for the answer.
fn goodbye(mut conn: SmtpConnection) {
    let _ = conn.set_timeout(Some(GOODBYE));
    conn.abort();
}

/// What the error means, the call ended: politely when the server is still there to hear it.
fn hung_up(conn: SmtpConnection, error: &SmtpError, step: Step) -> AppError {
    if error.status().is_some() {
        goodbye(conn);
    }
    told(error, step)
}

/// Whether an error says only that nothing came in the time given: the call is still open.
fn waited_in_vain(error: &SmtpError) -> bool {
    let io = error.source().and_then(|e| e.downcast_ref::<std::io::Error>());
    io.is_some_and(|io| matches!(io.kind(), std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock))
}

/// What an error met at `step` is told as.
fn told(error: &SmtpError, step: Step) -> AppError {
    let said = error.source().map(|e| e.to_string()).unwrap_or_else(|| error.to_string());
    if let Some(code) = error.status() {
        return refused(&code.to_string(), &said, step);
    }
    let mut source = error.source();
    let mut of_the_network = false;
    while let Some(e) = source {
        let io = e.downcast_ref::<std::io::Error>();
        let tls = e.downcast_ref::<rustls::Error>().or_else(|| io.and_then(|io| io.get_ref()).and_then(|inner| inner.downcast_ref::<rustls::Error>()));
        if let Some(tls) = tls {
            // a certificate refused, or a server that does not speak TLS where it was expected to
            return AppError::new("mailNotSecure", tls);
        }
        of_the_network |= io.is_some();
        source = e.source();
    }
    let whole = error.to_string();
    if whole.starts_with("Connection error") {
        // (lettre has no other way of saying that the server was never reached; the tests hold it)
        AppError::new("mailUnreachable", said)
    } else if of_the_network || said == "incomplete response" {
        // it said nothing in time, or hung up in the middle
        AppError::new("mailSilent", said)
    } else if step == Step::Securing {
        AppError::new("mailNotSecure", said)
    } else {
        AppError::new("mailFailed", said)
    }
}

/// What a refusal of the server means, from its code ("535"), its words and the step.
fn refused(code: &str, words: &str, step: Step) -> AppError {
    let line = format!("{code} {words}");
    // the finer code many servers put first ("5.7.8 Username and Password not accepted")
    let finer = words.split_whitespace().next().filter(|word| word.split('.').count() == 3 && word.chars().all(|c| c.is_ascii_digit() || c == '.')).unwrap_or("");
    let for_good = code.starts_with('5');
    let too_large = matches!(finer, "5.3.4" | "5.2.3") || (code == "552" && finer.is_empty());
    let what = match step {
        Step::Securing => "mailNotSecure",
        Step::Calling => "mailFailed",
        // "later" at the sign-in is no refusal of the password
        Step::SigningIn if for_good => "mailRefused",
        _ if code == "530" || code == "535" => "mailRefused",
        _ if too_large => "mailTooLarge",
        // some servers judge the sender only once they are told who the message is for
        _ if matches!(finer, "5.1.7" | "5.1.8") || (for_good && words.to_lowercase().contains("sender address rejected")) => "mailSenderRefused",
        Step::Sender if for_good => "mailSenderRefused",
        Step::Recipient if for_good => "mailRecipientRefused",
        _ => "mailFailed",
    };
    AppError::new(what, line)
}

// ---------------------------------------------------------------- the message

/// A file to attach.
struct Attached {
    name: String,
    kind: &'static str,
    bytes: Vec<u8>,
}

/// One message, from the account to one address.
struct Letter {
    to: Address,
    subject: String,
    /// One line.
    text: String,
    file: Option<Attached>,
}

/// The kind of file a format is, as mail says it.
fn kind_of(format: &str) -> &'static str {
    match format {
        "EPUB" | "KEPUB" => "application/epub+zip",
        "PDF" => "application/pdf",
        "TXT" => "text/plain",
        "RTF" => "application/rtf",
        "HTML" => "text/html",
        "MOBI" | "PRC" => "application/x-mobipocket-ebook",
        "AZW" | "AZW3" => "application/vnd.amazon.ebook",
        "CBZ" => "application/vnd.comicbook+zip",
        "DOCX" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        _ => "application/octet-stream",
    }
}

/// The message as it travels: letters of ASCII only, whatever the title and the file hold.
fn compose(from: &Address, letter: Letter) -> AppResult<Vec<u8>> {
    let failed = |e: &dyn std::fmt::Display| AppError::new("mailFailed", e);
    let one_line = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let encoded = |bytes: Vec<u8>, encoding| Body::new_with_encoding(bytes, encoding).map_err(|_| failed(&"the message could not be written"));
    let builder = Message::builder()
        .from(Mailbox::new(None, from.clone()))
        .to(Mailbox::new(None, letter.to))
        .subject(one_line(&letter.subject))
        // (named after the account's own domain: neither this computer's name nor "localhost")
        .message_id(Some(format!("<{}@{}>", uuid::Uuid::new_v4(), from.domain())));
    let text = SinglePart::plain(encoded(one_line(&letter.text).into_bytes(), ContentTransferEncoding::QuotedPrintable)?);
    let message = match letter.file {
        None => builder.singlepart(text),
        Some(file) => {
            let kind = ContentType::parse(file.kind).map_err(|e| failed(&e))?;
            // always in base64: a text file sent as text would have its line ends changed
            let attached = Attachment::new(file.name).body(encoded(file.bytes, ContentTransferEncoding::Base64)?, kind);
            builder.multipart(MultiPart::mixed().singlepart(text).singlepart(attached))
        }
    };
    Ok(message.map_err(|e| failed(&e))?.formatted())
}

/// The largest file a server takes in a message of at most `limit` bytes, from a message of
/// `message` bytes made around a file of `file`: attached, 57 bytes of a file become 78.
fn largest_file(limit: u64, message: u64, file: u64) -> u64 {
    let around = message.saturating_sub(file.div_ceil(57) * 78);
    limit.saturating_sub(around) / 78 * 57
}

// ---------------------------------------------------------------- the carrier

/// What carries the messages of one sending: the account's server, called once for several books, or
/// Gmail's own interface.
pub struct Carrier {
    server: Server,
    from: Address,
    call: Option<Call>,
    /// The leave to send, for an account signed in to without a password.
    leave: Option<Leave>,
    /// Whether the messages go through Gmail's interface and not to the server.
    by_gmail: bool,
}

impl Carrier {
    /// The carrier of the account saved in this data folder. The leave of an account signed in to is
    /// renewed first when it has little time left; one no longer taken is said here, before anything
    /// is converted or sent.
    pub fn of(data: &Path) -> AppResult<Carrier> {
        Carrier::ready(data, STAND_IN.as_deref())
    }

    fn ready(data: &Path, stand_in: Option<&str>) -> AppResult<Carrier> {
        let mut carrier = Carrier::through(data, &settings::load(data), stand_in)?;
        match carrier.leave.as_mut().map(Leave::token) {
            // (a provider out of reach is met again, and told, at the first message)
            Some(Err(e)) if e.code != "mailUnreachable" => Err(e),
            _ => Ok(carrier),
        }
    }

    fn through(data: &Path, settings: &Settings, stand_in: Option<&str>) -> AppResult<Carrier> {
        let account = settings.mail.as_ref().ok_or_else(|| AppError::new("mailNoAccount", ""))?;
        let leave = account.sign_in.map(|with| Leave::of(data, settings, account, with)).transpose()?;
        let password = settings.mail_password.clone().filter(|p| !p.trim().is_empty());
        if leave.is_none() && password.is_none() {
            return Err(AppError::new("mailNoPassword", &account.address));
        }
        let trial = net::stands_in();
        if trial && stand_in.is_none() && account.sign_in == Some(MailSignIn::Microsoft) {
            return Err(AppError::new("mailUnreachable", "a trial (ARMARIUS_SOURCES_AT) without a mail server of its own (ARMARIUS_MAIL_AT)"));
        }
        let mut server = Server {
            host: account.host.clone(),
            port: account.port,
            way: Way::Over(account.security),
            username: account.username.clone(),
            password: password.unwrap_or_default(),
            silence: SILENCE,
            taking: TAKING,
            #[cfg(test)]
            trusted: None,
        };
        if let Some(at) = stand_in.map(stand_in_of).transpose()? {
            server = Server { host: at.ip().to_string(), port: at.port(), way: Way::InClear, ..server };
        }
        // (in a trial with a mail server alone, Gmail's messages go there like the others)
        let by_gmail = account.sign_in == Some(MailSignIn::Google) && (trial || server.way != Way::InClear);
        Ok(Carrier { server, from: parsed(&account.address)?, call: None, leave, by_gmail })
    }

    /// The call already open when it still answers, else a new one.
    fn call(&mut self) -> AppResult<Call> {
        if let Some(mut call) = self.call.take() {
            let _ = call.conn.set_timeout(Some(GOODBYE));
            if call.heard.elapsed() < IDLE && call.conn.test_connected() && call.conn.set_timeout(Some(self.server.silence)).is_ok() {
                return Ok(call);
            }
        }
        let Some(leave) = self.leave.as_mut().filter(|_| self.server.way != Way::InClear) else {
            return self.server.call(None);
        };
        match self.server.call(Some(&leave.token()?)) {
            // the token may have been ended before its time: another is asked for, once
            Err(e) if e.code == "mailRefused" => self.server.call(Some(&leave.another()?)),
            called => called,
        }
    }

    /// Sends one message. When this returns without an error, the server has taken it; with
    /// `mailUnsure`, it was given the whole of it and did not say, within `taking` or before
    /// `cancel`, whether it took it. Any other error: it did not.
    fn deliver(&mut self, letter: Letter, taking: Duration, cancel: &AtomicBool) -> AppResult<()> {
        let to = letter.to.clone();
        let file = letter.file.as_ref().map_or(0, |f| f.bytes.len() as u64);
        let message = compose(&self.from, letter)?;
        let Some(leave) = &mut self.leave else { return self.give(to, file, &message, taking, cancel) };
        if self.by_gmail {
            if message.len() as u64 > gmail::MOST {
                return Err(AppError::new("mailTooLarge", largest_file(gmail::MOST, message.len() as u64, file)));
            }
            return gmail::deliver(leave, message, self.server.silence, taking.max(self.server.silence), cancel);
        }
        // (there is no password to refuse: it is the leave that is no longer taken)
        match (self.give(to, file, &message, taking, cancel), &mut self.leave) {
            (Err(e), Some(leave)) if e.code == "mailRefused" => Err(leave.refused(e.detail)),
            (outcome, _) => outcome,
        }
    }

    /// Gives the server one message, made around a file of `file` bytes: see `deliver`.
    fn give(&mut self, to: Address, file: u64, message: &[u8], taking: Duration, cancel: &AtomicBool) -> AppResult<()> {
        let size = message.len() as u64;
        let mut call = self.call()?;
        let largest = call.limit.map(|limit| largest_file(limit, size, file));
        // the limit is said in what the user can compare: the size of a file, not of its message
        let too_large = |e: AppError| match largest {
            Some(largest) if e.code == "mailTooLarge" => AppError::new(e.code, largest),
            _ => e,
        };
        if call.limit.is_some_and(|limit| size > limit) {
            self.call = Some(call);
            return Err(too_large(AppError::new("mailTooLarge", "")));
        }
        let announced = if call.sizes { vec![MailParameter::Size(message.len())] } else { Vec::new() };
        if let Err(e) = call.conn.command(Mail::new(Some(self.from.clone()), announced)) {
            return Err(too_large(hung_up(call.conn, &e, Step::Sender)));
        }
        if let Err(e) = call.conn.command(Rcpt::new(to, Vec::new())) {
            return Err(too_large(hung_up(call.conn, &e, Step::Recipient)));
        }
        // the answers must be the ones to these questions: a "250" where "354" is expected means
        // the two no longer follow each other, and a message not taken could be told as sent
        let out_of_step = |answer: String| AppError::new("mailFailed", format!("{answer} (not an answer to the message)"));
        match call.conn.command(Data) {
            Ok(answer) if answer.has_code(354) => {}
            Ok(answer) => return Err(out_of_step(answer.code().to_string())),
            Err(e) => return Err(too_large(hung_up(call.conn, &e, Step::Message))),
        }
        // (noted once every part of the message is written: only its end is left to send)
        let given = Cell::new(false);
        let parts = message.chunks(1 << 16).chain(std::iter::from_fn(|| {
            given.set(true);
            None
        }));
        let mut answer = call.conn.message_iter(parts);
        let since = Instant::now();
        while given.get() && answer.as_ref().is_err_and(waited_in_vain) && since.elapsed() < taking && !cancel.load(Ordering::Relaxed) {
            if call.conn.set_timeout(Some(LOOK.min(taking))).is_err() {
                break;
            }
            answer = call.conn.read_response();
        }
        match answer {
            Ok(answer) if answer.code().severity == Severity::PositiveCompletion => {}
            Ok(answer) => return Err(out_of_step(answer.code().to_string())),
            // the server has the whole message and refused nothing: it may be on its way
            Err(e) if given.get() && e.status().is_none() => return Err(AppError::new("mailUnsure", told(&e, Step::Message).detail)),
            Err(e) => return Err(too_large(hung_up(call.conn, &e, Step::Message))),
        }
        call.heard = Instant::now();
        self.call = Some(call);
        Ok(())
    }

    /// Sends a short message from the account to its own address.
    pub fn check(&mut self) -> AppResult<()> {
        let letter = Letter {
            to: self.from.clone(),
            subject: "Armarius can send from this address".into(),
            text: "Armarius sent this message to check your mail account. Books can now be sent to your e-reader by mail.".into(),
            file: None,
        };
        // (sent twice, it does no harm: it is waited for no longer than any other answer)
        let taken = self.deliver(letter, Duration::ZERO, &AtomicBool::new(false));
        taken.map_err(|e| if e.code == "mailUnsure" { AppError::new("mailSilent", e.detail) } else { e })
    }
}

impl Drop for Carrier {
    fn drop(&mut self) {
        if let Some(call) = self.call.take() {
            goodbye(call.conn);
        }
    }
}

// ---------------------------------------------------------------- the books

/// The plan for a book (its formats) sent by mail to a reader of this family. `chosen`: the one
/// file the user picked, sent as it is or not at all.
pub fn plan(family: &str, formats: &[String], chosen: Option<&str>) -> Plan {
    let taken = by_mail(family).formats;
    match chosen.map(str::to_uppercase) {
        None => plan::plan(family, taken, formats, None),
        Some(chosen) if !formats.iter().any(|f| f.eq_ignore_ascii_case(&chosen)) => Plan::Impossible { why: Blocked::NoSource },
        Some(chosen) if taken.contains(&chosen.as_str()) => Plan::Send { format: chosen },
        Some(_) => Plan::Impossible { why: Blocked::NoTarget },
    }
}

/// The faults that every other book of the same sending would meet too: the rest is not tried (a
/// server gone silent would be waited for at each book).
const FOR_ALL: [&str; 9] = ["mailUnreachable", "mailNotSecure", "mailRefused", "mailSenderRefused", "mailRecipientRefused", "mailSilent", "mailUnsure", "mailSignInLost", "mailSignInUnavailable"];

/// Sends books of the library (index ids) to a reader by mail, one message a book, converting
/// first those that have nothing the reader takes by mail, as far as `allowed` goes. `chosen`: the
/// one file picked by hand. Everything else is as `device::send_converting` does it by the cable.
#[allow(clippy::too_many_arguments)]
pub fn send<F>(
    library: &Path,
    data: &Path,
    reader: &Remembered,
    carrier: &mut Carrier,
    books: &[i64],
    chosen: Option<&str>,
    allowed: Converting,
    now: i64,
    cancel: &AtomicBool,
    progress: F,
    converting: &dyn Fn(&str, &str, f32),
) -> AppResult<SendReport>
where
    F: Fn(usize, usize, &str),
{
    let to = to_address(reader)?;
    let taken = by_mail(&reader.profile);
    let taking = carrier.server.taking;
    let mut report = SendReport::default();
    for (n, id) in books.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            report.cancelled = true;
            break;
        }
        let Some(mut location) = index::by_id(data, *id)? else { continue };
        let dir = library.join(&location.folder);
        let mut card = match Card::read(&dir) {
            Ok(card) => card,
            Err(e) => {
                report.failed.push(Problem { book: *id, title: location.folder.clone(), code: e.code, detail: e.detail });
                continue;
            }
        };
        progress(n, books.len(), &card.title);
        let formats: Vec<String> = card.files.iter().filter(|f| own_file(&dir, &f.name).is_some()).map(|f| f.format.clone()).collect();
        let plan = plan(&reader.profile, &formats, chosen);
        let prefer = match make_ready(library, data, *id, &mut location.folder, &mut card, plan, allowed, now, cancel, &mut report, converting) {
            Ready::Go(prefer) => prefer,
            Ready::Left => continue,
            Ready::Stopped => {
                report.cancelled = true;
                break;
            }
        };
        // (converted first, it may have been renamed meanwhile)
        let dir = library.join(&location.folder);
        // (a file picked by hand is that one or none)
        let wanted: Vec<&str> = prefer.as_deref().into_iter().chain(taken.formats.iter().copied().filter(|_| chosen.is_none())).collect();
        let sent = attachment(&dir, &card, &wanted, &taken).and_then(|file| {
            let bytes = file.bytes.len() as u64;
            let author = card.authors.first().map(|a| format!(", {a}")).unwrap_or_default();
            carrier.deliver(Letter { to: to.clone(), subject: card.title.clone(), text: format!("{}{author}. Sent by Armarius.", card.title), file: Some(file) }, taking, cancel).map(|()| bytes)
        });
        match sent {
            Ok(bytes) => {
                report.sent.push(*id);
                report.bytes += bytes;
            }
            Err(e) if e.code == "noReaderFormat" => report.no_format.push(Problem { book: *id, title: card.title.clone(), code: e.code, detail: e.detail }),
            // nothing left: the sending is stopped whole, as it is without a password
            Err(e) if e.code == "mailSignInLost" && report.sent.is_empty() => return Err(e),
            Err(e) => {
                report.failed.push(Problem { book: *id, title: card.title.clone(), code: e.code, detail: e.detail.clone() });
                if e.code == "mailUnsure" && cancel.load(Ordering::Relaxed) {
                    report.cancelled = true;
                    break;
                }
                if FOR_ALL.contains(&e.code) {
                    // each book not sent is said, with why: of this one alone it is not known
                    let code = if e.code == "mailUnsure" { "mailSilent" } else { e.code };
                    let rest = index::books(data, &books[n + 1..])?;
                    report.failed.extend(rest.into_iter().map(|b| Problem { book: b.id, title: b.title, code, detail: e.detail.clone() }));
                    break;
                }
            }
        }
    }
    progress(books.len(), books.len(), "");
    Ok(report)
}

/// The address books are sent to for this reader.
fn to_address(reader: &Remembered) -> AppResult<Address> {
    let address = reader.address.as_deref().filter(|a| !a.trim().is_empty()).ok_or_else(|| AppError::new("mailNoAddress", &reader.name))?;
    parsed(address.trim())
}

/// The book's file to attach, the first of `wanted` it has: under the name it would have on a
/// reader, an EPUB with the card's title, authors, series and cover written in (`embed`). Refused
/// when it is larger than the family takes, before the server is called.
fn attachment(dir: &Path, card: &Card, wanted: &[&str], taken: &ByMail) -> AppResult<Attached> {
    let (file, source) = wanted
        .iter()
        .find_map(|format| card.files.iter().filter(|f| f.format.eq_ignore_ascii_case(format)).find_map(|f| Some((f, own_file(dir, &f.name)?))))
        .ok_or_else(|| AppError::new("noReaderFormat", card.files.iter().map(|f| f.format.as_str()).collect::<Vec<_>>().join(", ")))?;
    let (format, extension) = bookfile::format_of(&source).unwrap_or_else(|| (file.format.clone(), file.format.to_lowercase()));
    let within = |path: &Path| match taken.limit {
        Some(limit) if fs::metadata(path)?.len() > limit => Err(AppError::new("mailTooLarge", limit)),
        _ => Ok(()),
    };
    within(&source)?;
    let name = format!("{}.{extension}", names::file_stem(&card.authors, &card.title));
    let bytes = match with_details(dir, card, &source, &format) {
        Some(staged) => {
            let read = within(&staged).and_then(|()| Ok(fs::read(&staged)?));
            let _ = fs::remove_file(&staged);
            read?
        }
        None => fs::read(&source)?,
    };
    Ok(Attached { name, kind: kind_of(&format), bytes })
}

/// A copy of an EPUB that says what the card says, in the computer's temporary folder; None when
/// the file says it already, or cannot be written so (it then goes as it is).
fn with_details(dir: &Path, card: &Card, source: &Path, format: &str) -> Option<std::path::PathBuf> {
    if format != "EPUB" && format != "KEPUB" {
        return None;
    }
    let cover = fs::read(dir.join(COVER_FILE)).ok();
    let meta = embed::Embed { title: &card.title, authors: &card.authors, series: card.series.as_ref().map(|s| (s.name.as_str(), s.index)), cover: cover.as_deref() };
    if embed::already_says(source, &meta) {
        return None;
    }
    let staged = std::env::temp_dir().join(format!("armarius-mail-{}.epub", uuid::Uuid::new_v4()));
    if embed::write_copy(source, &staged, &meta).is_err() {
        let _ = fs::remove_file(&staged);
        return None;
    }
    Some(staged)
}
