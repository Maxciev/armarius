//! A message sent through Gmail's own interface, with the leave to send Google gave (`sign_in`): the
//! message goes whole, as it would over SMTP, to the upload address of `users.messages.send`.
//!
//! In two requests, as Google asks for a large file ("resumable"): the first says how long the
//! message is, and is refused when the leave is no longer taken, before the book has left the
//! computer; it answers the address the second one gives the message to.
//!
//! What Google answers is told with the codes SMTP's refusals have. Its page on errors
//! (<https://developers.google.com/workspace/gmail/api/guides/handle-errors>) says what each status
//! means; the words a refused address is told with are not on it.

use super::sign_in::Leave;
use super::{LOOK, Step};
use crate::error::{AppError, AppResult};
use crate::net::{self, Client, Failure, Reply, Retry, USER_AGENT};
use serde_json::Value;
use std::io::{ErrorKind, Read};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

/// The largest message it takes, 35 MB (`maxSize`, in the description Google publishes of the
/// interface): a file of some 25 MB, which is what Gmail says it carries.
pub const MOST: u64 = 36_700_160;

const SEND: &str = "https://gmail.googleapis.com/upload/gmail/v1/users/me/messages/send?uploadType=resumable";

/// A whole message is given up after this long, however slowly it still leaves.
const WHOLE: Duration = Duration::from_secs(2 * 3600);

/// The most of a refusal that is read.
const REFUSAL_BYTES: u64 = 1 << 16;

/// Why a message was not sent.
enum Refusal {
    /// The leave is not taken, in Google's words: another token may be.
    Leave(String),
    Said(AppError),
}

/// Sends one message. As over SMTP, `mailUnsure` when Google was given the whole of it and did not
/// say, within `taking` or before `cancel`, whether it took it.
pub fn deliver(leave: &mut Leave, message: Vec<u8>, silence: Duration, taking: Duration, cancel: &AtomicBool) -> AppResult<()> {
    let message = Arc::new(message);
    let mut token = leave.token()?;
    let mut again = true;
    loop {
        return match upload(&token, &message, silence, taking, cancel) {
            Ok(()) => Ok(()),
            // the token may have been ended before its time: another is asked for, once
            Err(Refusal::Leave(_)) if again => {
                token = leave.another()?;
                again = false;
                continue;
            }
            Err(Refusal::Leave(said)) => Err(AppError::new("mailSignInLost", said)),
            Err(Refusal::Said(e)) => Err(e),
        };
    }
}

fn upload(token: &str, message: &Arc<Vec<u8>>, silence: Duration, taking: Duration, cancel: &AtomicBool) -> Result<(), Refusal> {
    let client = Client::<&'static str>::with_timeouts(silence, silence, WHOLE, None);
    let bearer = format!("Bearer {token}");
    let size = message.len();
    let opened = ask(&client, |agent| {
        let request = agent.post(SEND).header("User-Agent", USER_AGENT).header("Authorization", &bearer);
        request.header("X-Upload-Content-Type", "message/rfc822").header("X-Upload-Content-Length", size.to_string()).send_empty()
    });
    let answer = opened.map_err(|e| Refusal::Said(told(&e, Step::Calling)))?;
    if !answer.is_yes() {
        return Err(refused(&answer));
    }
    // (the message and the leave are given to Google and to nobody else)
    let to = answer.location.filter(|to| of_google(to)).ok_or_else(|| Refusal::Said(AppError::new("mailFailed", "Google gave no address to send the message to")))?;

    // given on a thread of its own, so that a silence is seen, and Stop heard, whatever it waits for
    let (given, left) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicBool::new(false)));
    let (tell, answers) = mpsc::channel();
    let mut body = Some(Leaving { message: message.clone(), given: given.clone(), left: left.clone() });
    std::thread::spawn(move || {
        let answer = ask(&client, |agent| {
            let request = agent.put(&to).header("User-Agent", USER_AGENT).header("Authorization", &bearer);
            let request = request.header("Content-Type", "message/rfc822").header("Content-Length", size.to_string());
            // (asked once: there is one body to give)
            let body = body.take().map_or_else(ureq::SendBody::none, ureq::SendBody::from_owned_reader);
            request.config().timeout_recv_response(Some(taking + silence + LOOK)).build().send(body)
        });
        let _ = tell.send(answer);
    });
    let unsure = |detail: &str| Refusal::Said(AppError::new("mailUnsure", detail));
    let (mut gone, mut since) = (0, Instant::now());
    loop {
        let answer = answers.recv_timeout(LOOK.min(silence).min(taking));
        let now_gone = given.load(Ordering::SeqCst);
        if now_gone != gone {
            (gone, since) = (now_gone, Instant::now());
        }
        let whole = gone == size;
        match answer {
            Ok(Ok(answer)) if answer.is_yes() => return Ok(()),
            // something between Google and here gave up waiting: Google itself said nothing
            Ok(Ok(answer)) if matches!(answer.status, 502 | 504) => return Err(unsure(&answer.said())),
            Ok(Ok(answer)) => return Err(refused(&answer)),
            Ok(Err(e)) if whole => return Err(unsure(&told(&e, Step::Message).detail)),
            Ok(Err(e)) => return Err(Refusal::Said(told(&e, Step::Message))),
            Err(RecvTimeoutError::Disconnected) => return Err(unsure("the sending ended without an answer")),
            Err(RecvTimeoutError::Timeout) if whole && (cancel.load(Ordering::Relaxed) || since.elapsed() >= taking) => return Err(unsure("no answer from Google")),
            Err(RecvTimeoutError::Timeout) if !whole && since.elapsed() >= silence => {
                left.store(true, Ordering::SeqCst);
                return Err(Refusal::Said(AppError::new("mailSilent", "Google took no more of the message")));
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

/// The message on its way out: how much of it is gone, and whether it was given up.
struct Leaving {
    message: Arc<Vec<u8>>,
    given: Arc<AtomicUsize>,
    left: Arc<AtomicBool>,
}

impl Read for Leaving {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        if self.left.load(Ordering::SeqCst) {
            return Err(std::io::Error::other("given up"));
        }
        let from = self.given.load(Ordering::SeqCst);
        let read = (&self.message[from..]).read(out)?;
        self.given.store(from + read, Ordering::SeqCst);
        Ok(read)
    }
}

/// What Google answered: its status, where the message is to be given, and its words.
struct Answer {
    status: u16,
    location: Option<String>,
    body: Value,
}

impl Answer {
    fn is_yes(&self) -> bool {
        (200..300).contains(&self.status)
    }

    fn text(&self, at: &str) -> &str {
        self.body.pointer(at).and_then(Value::as_str).unwrap_or_default()
    }

    /// Its status and its words, as a mail server's line is given.
    fn said(&self) -> String {
        format!("{} {}", self.status, self.text("/error/message")).trim_end().to_string()
    }
}

fn ask(client: &Client<&'static str>, mut request: impl FnMut(&ureq::Agent) -> Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Result<Answer, ureq::Error> {
    let asked = client.ask("gmail", Duration::ZERO, &Retry::ONCE, |agent| {
        let mut response = request(agent)?;
        let status = response.status().as_u16();
        let location = response.headers().get("location").and_then(|to| to.to_str().ok()).map(str::to_string);
        // (of a message taken, the status says all there is to know)
        let body = if status < 300 { Value::Null } else { net::read_json(&mut response, REFUSAL_BYTES).unwrap_or(Value::Null) };
        Ok(Reply { status, retry_after: None, body: Answer { status, location, body } })
    });
    match asked {
        Ok(reply) => Ok(reply.body),
        Err(Failure::Failed(e)) => Err(e),
        // (this client has no cancel of its own)
        Err(Failure::Stopped) => Err(ureq::Error::ConnectionFailed),
    }
}

fn of_google(address: &str) -> bool {
    let Ok(uri) = address.parse::<ureq::http::Uri>() else { return false };
    uri.scheme_str() == Some("https") && uri.host().is_some_and(|host| host.ends_with(".googleapis.com"))
}

/// What a refusal of Google's means.
fn refused(answer: &Answer) -> Refusal {
    let words = answer.text("/error/message").to_lowercase();
    let what = match answer.status {
        401 => return Refusal::Leave(answer.said()),
        403 if answer.text("/error/errors/0/reason") == "insufficientPermissions" => return Refusal::Leave(answer.said()),
        413 => "mailTooLarge",
        400 if words.contains("too large") => "mailTooLarge",
        400 if words.contains("to header") || words.contains("recipient") => "mailRecipientRefused",
        400 if words.contains("from header") => "mailSenderRefused",
        _ => "mailFailed",
    };
    Refusal::Said(AppError::new(what, answer.said()))
}

/// What an error of the network is told as.
fn told(error: &ureq::Error, step: Step) -> AppError {
    use ureq::{Error, Timeout};
    let of_tls = |e: &std::io::Error| e.get_ref().is_some_and(|inner| inner.is::<rustls::Error>());
    let cut = |e: &std::io::Error| matches!(e.kind(), ErrorKind::UnexpectedEof | ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted | ErrorKind::BrokenPipe);
    let code = match error {
        Error::Tls(_) | Error::Rustls(_) | Error::TlsRequired => "mailNotSecure",
        Error::Io(e) if of_tls(e) => "mailNotSecure",
        Error::HostNotFound | Error::ConnectionFailed | Error::Timeout(Timeout::Resolve | Timeout::Connect) => "mailUnreachable",
        Error::Io(e) if step == Step::Calling && !cut(e) => "mailUnreachable",
        Error::Io(_) | Error::Timeout(_) => "mailSilent",
        _ => "mailFailed",
    };
    AppError::new(code, error)
}
