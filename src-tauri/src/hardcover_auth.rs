//! Signing in to Hardcover without a key to copy: OAuth for an application installed on the
//! reader's own computer (authorization code with PKCE, RFC 6749 and RFC 7636; no secret).
//!
//! Armarius opens the browser on Hardcover's consent page and listens on a local address for
//! the reader coming back. The code they bring back is exchanged for an access token, which
//! works like a personal key, and a refresh token, which renews it. Both are kept with the
//! user's keys (`settings`), in the system's secure store.
//!
//! Hardcover's own guide: <https://docs.hardcover.app/api/oauth/getting-started-device/>.
//! The application has to be registered once on Hardcover ("Mobile, desktop, or CLI", redirect
//! address `http://127.0.0.1/callback`, the scopes of [`SCOPE`]); what it gets is [`CLIENT_ID`].

use crate::error::{AppError, AppResult};
use crate::net::{self, Client, Failure, Reply, Retry, USER_AGENT, Unread};
use crate::settings;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::sleep;
use std::time::{Duration, Instant};

/// Armarius's public identifier at Hardcover. It is not a secret: anyone can read it in the
/// installed application, which is why the flow relies on PKCE. Were it empty, signing in would
/// not be offered and the personal key would stay the only way. Registered on 2026-11-27 under
/// the name "Armarium".
const CLIENT_ID: &str = "653f06ac-2b9f-4c88-b9d2-a3a6af69670c";

/// What Armarius asks for: the public catalogue (series, books, editions, search), the reader's
/// public profile (their name, to show who is signed in), and renewing the access in the
/// background, for the check of new releases at startup.
pub const SCOPE: &str = "read:catalog read:me:content offline_access";

const CALLBACK_PATH: &str = "/callback";

/// An access token is renewed when it has less than this left.
const MARGIN: u64 = 120;

/// The identifier in use: the ARMARIUS_HARDCOVER_CLIENT_ID variable (trying a registration
/// before it is built in), then the one built in. None when Armarius is not registered.
pub fn client_id() -> Option<String> {
    std::env::var("ARMARIUS_HARDCOVER_CLIENT_ID").ok().map(|id| id.trim().to_string()).filter(|id| !id.is_empty()).or_else(|| Some(CLIENT_ID.to_string()).filter(|id| !id.is_empty()))
}

/// Where Hardcover answers. A struct so that the tests can stand in for it.
#[derive(Clone, Debug)]
pub struct Endpoints {
    pub authorize: String,
    pub token: String,
    pub revoke: String,
    /// Who must have issued the code the reader brings back (RFC 9207).
    pub issuer: String,
}

impl Endpoints {
    pub fn hardcover() -> Self {
        Self {
            authorize: "https://hardcover.app/oauth2/authorize".into(),
            token: "https://api.hardcover.app/oauth2/token".into(),
            revoke: "https://api.hardcover.app/oauth2/revoke".into(),
            issuer: "https://api.hardcover.app".into(),
        }
    }
}

/// The reader's connection to Hardcover.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub access_token: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    /// Unix time after which Hardcover no longer takes the access token.
    pub expires_at: u64,
    /// The reader's name at Hardcover, shown in the settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    /// Hardcover no longer renews this connection: the reader has to sign in again.
    #[serde(default)]
    pub ended: bool,
}

impl Session {
    /// Whether the access token can be sent to Hardcover now.
    pub fn usable(&self, now: u64) -> bool {
        !self.ended && !self.access_token.is_empty() && now < self.expires_at
    }

    fn due(&self, now: u64) -> bool {
        now + MARGIN >= self.expires_at
    }
}

/// Why Hardcover gave no token.
#[derive(Debug, PartialEq, Eq)]
pub enum TokenError {
    /// Hardcover said no (what it answered): asking again would not help.
    Refused(String),
    /// Hardcover could not be reached, or was unwell: worth another try later.
    Unreachable(String),
}

fn connect_error(detail: impl std::fmt::Display) -> AppError {
    AppError::new("hardcoverConnect", detail)
}

// ---------------------------------------------------------------- Small tools

fn base64url(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (chunk[0] as u32) << 16 | (*chunk.get(1).unwrap_or(&0) as u32) << 8 | *chunk.get(2).unwrap_or(&0) as u32;
        let chars = [n >> 18, n >> 12, n >> 6, n].map(|v| ALPHABET[(v & 63) as usize] as char);
        out.extend(&chars[..chunk.len() + 1]);
    }
    out
}

/// A random string from the system's generator: 122 random bits for each 22 characters or so.
fn random(blocks: usize) -> String {
    let bytes: Vec<u8> = (0..blocks).flat_map(|_| *uuid::Uuid::new_v4().as_bytes()).collect();
    base64url(&bytes)
}

fn challenge(verifier: &str) -> String {
    base64url(Sha256::digest(verifier.as_bytes()).as_slice())
}

fn percent_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => out.push(byte as char),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' => {
                let hex = bytes.get(i + 1..i + 3).filter(|hex| hex.iter().all(u8::is_ascii_hexdigit)).and_then(|hex| std::str::from_utf8(hex).ok());
                match hex.and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
                    Some(byte) => {
                        out.push(byte);
                        i += 2;
                    }
                    None => out.push(b'%'),
                }
            }
            other => out.push(other),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn parse_query(query: &str) -> Vec<(String, String)> {
    query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            (percent_decode(key), percent_decode(value))
        })
        .collect()
}

fn param<'a>(params: &'a [(String, String)], name: &str) -> Option<&'a str> {
    params.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str()).filter(|value| !value.is_empty())
}

// ---------------------------------------------------------------- Signing in

/// A sign-in that has started: the local address is listening and `url` is where the reader
/// has to go.
pub struct Pending {
    listener: TcpListener,
    state: String,
    verifier: String,
    redirect_uri: String,
    /// Hardcover's consent page for this sign-in. Shown to the reader too, in case their browser
    /// does not open by itself.
    pub url: String,
}

/// What the browser tab shows once the reader is back: one sentence each, already in their
/// language.
pub struct Page<'a> {
    pub done: &'a str,
    pub failed: &'a str,
}

/// Starts a sign-in: listens on a free local port and builds the address of the consent page.
pub fn begin(endpoints: &Endpoints, client_id: &str) -> AppResult<Pending> {
    // Hardcover matches a local redirect address by scheme, host and path: any port will do
    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(connect_error)?;
    let port = listener.local_addr().map_err(connect_error)?.port();
    let redirect_uri = format!("http://127.0.0.1:{port}{CALLBACK_PATH}");
    let (state, verifier) = (random(2), random(3));
    let query = [
        ("response_type", "code"),
        ("client_id", client_id),
        ("redirect_uri", redirect_uri.as_str()),
        ("state", state.as_str()),
        ("code_challenge", &challenge(&verifier)),
        ("code_challenge_method", "S256"),
        ("scope", SCOPE),
    ]
    .map(|(key, value)| format!("{key}={}", percent_encode(value)))
    .join("&");
    let url = format!("{}?{query}", endpoints.authorize);
    Ok(Pending { listener, state, verifier, redirect_uri, url })
}

/// Waits for the reader to come back from Hardcover, checks what they bring and exchanges it for
/// the connection. Nothing (and no error) when the reader gave up in Armarius.
pub fn finish(endpoints: &Endpoints, client_id: &str, pending: Pending, cancel: &AtomicBool, patience: Duration, page: &Page, now: u64) -> AppResult<Option<Session>> {
    let Some((params, mut tab)) = wait_for_reader(&pending.listener, cancel, patience)? else {
        return Ok(None);
    };
    let outcome = (|| -> AppResult<Session> {
        if let Some(error) = param(&params, "error") {
            // "access_denied" when the reader said no on Hardcover's page
            return Err(connect_error(param(&params, "error_description").unwrap_or(error)));
        }
        // the state proves this answer belongs to the sign-in Armarius started
        let code = param(&params, "code").filter(|_| param(&params, "state") == Some(pending.state.as_str())).ok_or_else(|| connect_error("unexpected answer"))?;
        if param(&params, "iss") != Some(endpoints.issuer.as_str()) {
            return Err(connect_error("the answer does not come from Hardcover"));
        }
        let form = [("grant_type", "authorization_code"), ("code", code), ("redirect_uri", pending.redirect_uri.as_str()), ("code_verifier", pending.verifier.as_str()), ("client_id", client_id)];
        let answer = ask_token(endpoints, &form).map_err(|error| match error {
            TokenError::Refused(said) => connect_error(said),
            TokenError::Unreachable(said) => AppError::new("network", said),
        })?;
        session_from(&answer, None, now).ok_or_else(|| connect_error("no access token in Hardcover's answer"))
    })();
    respond(&mut tab, "200 OK", &tab_page(if outcome.is_ok() { page.done } else { page.failed }));
    outcome.map(Some)
}

/// What the reader brings back (the query of their return to the local address) and their
/// browser's connection, which still expects its page.
type Returned = (Vec<(String, String)>, TcpStream);

fn wait_for_reader(listener: &TcpListener, cancel: &AtomicBool, patience: Duration) -> AppResult<Option<Returned>> {
    listener.set_nonblocking(true).map_err(connect_error)?;
    let deadline = Instant::now() + patience;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Ok(None);
        }
        if Instant::now() >= deadline {
            return Err(AppError::new("hardcoverConnectTimeout", ""));
        }
        match listener.accept() {
            Ok((mut stream, _)) => {
                let _ = stream.set_nonblocking(false);
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
                let Some(target) = request_target(&mut stream) else { continue };
                let (path, query) = target.split_once('?').unwrap_or((target.as_str(), ""));
                if path != CALLBACK_PATH {
                    // the browser also asks for an icon
                    respond(&mut stream, "404 Not Found", "");
                    continue;
                }
                return Ok(Some((parse_query(query), stream)));
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => sleep(Duration::from_millis(100)),
            Err(error) => return Err(connect_error(error)),
        }
    }
}

/// What a GET request asks for ("/callback?code=…"), None for anything else.
fn request_target(stream: &mut TcpStream) -> Option<String> {
    let mut head = Vec::new();
    let mut buffer = [0u8; 1024];
    while !head.windows(4).any(|w| w == b"\r\n\r\n") && head.len() < 16 * 1024 {
        match stream.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(read) => head.extend_from_slice(&buffer[..read]),
        }
    }
    let head = String::from_utf8_lossy(&head);
    let mut words = head.lines().next()?.split_whitespace();
    match (words.next()?, words.next()?) {
        ("GET", target) => Some(target.to_string()),
        _ => None,
    }
}

fn respond(stream: &mut TcpStream, status: &str, body: &str) {
    let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}", body.len());
    let _ = stream.flush();
}

fn tab_page(sentence: &str) -> String {
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>Armarius</title>\
         <style>body{{font:1.05rem/1.5 system-ui,sans-serif;margin:18vh auto 0;max-width:30em;padding:0 1.5em;text-align:center;color:#2a2622;background:#f7f3ea}}\
         h1{{font-size:1.4rem}}@media(prefers-color-scheme:dark){{body{{color:#ece7dc;background:#1d1b18}}}}</style></head>\
         <body><h1>Armarius</h1><p>{}</p></body></html>",
        html_escape::encode_text(sentence)
    )
}

// ---------------------------------------------------------------- Tokens

/// The most an answer of Hardcover's sign-in may weigh: its tokens, a few kilobytes of JSON.
const ANSWER_BYTES: u64 = 1 << 20;

fn ask(url: &str, form: &[(&str, &str)]) -> Result<(u16, Value), String> {
    let client = Client::<&'static str>::new(Duration::from_secs(30), None);
    let asked = client.ask("hardcover", Duration::ZERO, &Retry::ONCE, |agent| {
        let mut response = agent.post(url).header("User-Agent", USER_AGENT).header("Accept", "application/json").send_form(form.iter().copied()).map_err(|e| e.to_string())?;
        let body = match net::read_json::<Value>(&mut response, ANSWER_BYTES) {
            Ok(answer) => answer,
            // (an answer that is not JSON says nothing more than its status)
            Err(Unread::Broken(_)) => Value::Null,
            Err(too_large) => return Err(too_large.to_string()),
        };
        Ok(Reply { status: response.status().as_u16(), retry_after: None, body })
    });
    match asked {
        Ok(reply) => Ok((reply.status, reply.body)),
        Err(Failure::Stopped) => Err("cancelled".into()),
        Err(Failure::Failed(e)) => Err(e),
    }
}

fn ask_token(endpoints: &Endpoints, form: &[(&str, &str)]) -> Result<Value, TokenError> {
    let (status, answer) = ask(&endpoints.token, form).map_err(TokenError::Unreachable)?;
    match status {
        200..=299 => Ok(answer),
        400..=499 if status != 429 => {
            let said = answer.get("error_description").or_else(|| answer.get("error")).and_then(Value::as_str).map(str::to_string);
            Err(TokenError::Refused(said.unwrap_or_else(|| format!("HTTP {status}"))))
        }
        _ => Err(TokenError::Unreachable(format!("HTTP {status}"))),
    }
}

fn session_from(answer: &Value, earlier: Option<&Session>, now: u64) -> Option<Session> {
    let text = |name: &str| answer.get(name).and_then(Value::as_str).map(str::to_string).filter(|v| !v.is_empty());
    Some(Session {
        access_token: text("access_token")?,
        // Hardcover gives a new refresh token each time; an answer without one keeps the earlier
        refresh_token: text("refresh_token").or_else(|| earlier.and_then(|s| s.refresh_token.clone())),
        expires_at: now + answer.get("expires_in").and_then(Value::as_u64).unwrap_or(3600),
        username: earlier.and_then(|s| s.username.clone()),
        ended: false,
    })
}

/// A new access token for a connection, from its refresh token.
pub fn renew(endpoints: &Endpoints, client_id: &str, session: &Session, now: u64) -> Result<Session, TokenError> {
    let refresh = session.refresh_token.as_deref().ok_or_else(|| TokenError::Refused("no refresh token".into()))?;
    let form = [("grant_type", "refresh_token"), ("refresh_token", refresh), ("client_id", client_id)];
    let answer = ask_token(endpoints, &form)?;
    session_from(&answer, Some(session), now).ok_or_else(|| TokenError::Unreachable("no access token in Hardcover's answer".into()))
}

/// Tells Hardcover the connection is over, so that it leaves the reader's list of authorised
/// applications. Hardcover not answering does not keep the reader signed in here.
pub fn revoke(endpoints: &Endpoints, client_id: &str, session: &Session) {
    // both, each by name: revoking the refresh token alone was seen to leave the access token
    // accepted (2026-11-27)
    let tokens = [(session.refresh_token.as_deref(), "refresh_token"), (Some(session.access_token.as_str()), "access_token")];
    for (token, hint) in tokens {
        if let Some(token) = token.filter(|token| !token.is_empty()) {
            let _ = ask(&endpoints.revoke, &[("token", token), ("token_type_hint", hint), ("client_id", client_id)]);
        }
    }
}

/// One renewal at a time: a refresh token is good for one use.
static RENEWING: Mutex<()> = Mutex::new(());

/// Renews the saved connection when its access token is about to run out. Called before a job
/// that asks Hardcover; it can take the time of one request.
pub fn keep_fresh(data: &Path, now: u64) {
    let Some(client_id) = client_id() else { return };
    let _one = RENEWING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let Some(session) = settings::load(data).hardcover_session.filter(|s| !s.ended && s.due(now)) else {
        return;
    };
    let renewed = match renew(&Endpoints::hardcover(), &client_id, &session, now) {
        Ok(renewed) => renewed,
        // Hardcover will not renew it (signed out there, or left unused too long)
        Err(TokenError::Refused(_)) => Session { ended: true, ..session },
        // no network: the access token may still be good for a moment, and there will be another try
        Err(TokenError::Unreachable(_)) => return,
    };
    let _ = settings::set_session(data, Some(renewed));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// What the stand-in for Hardcover does when the reader reaches its consent page.
    #[derive(Clone, Copy, PartialEq)]
    enum Reader {
        Approves,
        Refuses,
        /// An answer that belongs to another sign-in.
        WrongState,
        /// An answer issued by someone else.
        WrongIssuer,
    }

    #[derive(Default)]
    struct Seen {
        challenge: String,
        redirect_uri: String,
        revoked: Vec<String>,
    }

    fn read_request(stream: &mut TcpStream) -> (String, String, String) {
        let mut raw = Vec::new();
        let mut buffer = [0u8; 2048];
        loop {
            let text = String::from_utf8_lossy(&raw).into_owned();
            if let Some((head, body)) = text.split_once("\r\n\r\n") {
                let length = head.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap_or(0))).unwrap_or(0);
                if body.len() >= length {
                    let mut words = head.lines().next().unwrap_or_default().split_whitespace();
                    return (words.next().unwrap_or_default().to_string(), words.next().unwrap_or_default().to_string(), body.to_string());
                }
            }
            match stream.read(&mut buffer) {
                Ok(0) | Err(_) => return (String::new(), String::new(), String::new()),
                Ok(read) => raw.extend_from_slice(&buffer[..read]),
            }
        }
    }

    fn reply(stream: &mut TcpStream, status: &str, extra: &str, body: &str) {
        let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n{extra}\r\n{body}", body.len());
    }

    /// A stand-in for Hardcover on a local port: consent page, tokens, revocation.
    fn hardcover(reader: Reader) -> (Endpoints, Arc<Mutex<Seen>>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let seen = Arc::new(Mutex::new(Seen::default()));
        let (issuer, record) = (base.clone(), seen.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let (method, target, body) = read_request(&mut stream);
                let (path, query) = target.split_once('?').unwrap_or((target.as_str(), ""));
                match (method.as_str(), path) {
                    ("GET", "/oauth2/authorize") => {
                        let asked = parse_query(query);
                        let get = |name: &str| param(&asked, name).unwrap_or_default().to_string();
                        assert_eq!((get("response_type"), get("client_id"), get("code_challenge_method"), get("scope")), ("code".into(), "armarius-test".into(), "S256".into(), SCOPE.to_string()));
                        let mut seen = record.lock().unwrap();
                        seen.challenge = get("code_challenge");
                        seen.redirect_uri = get("redirect_uri");
                        let state = if reader == Reader::WrongState { "someone-else".to_string() } else { get("state") };
                        let iss = if reader == Reader::WrongIssuer { "https://elsewhere.example".to_string() } else { issuer.clone() };
                        let back = if reader == Reader::Refuses {
                            format!("{}?error=access_denied&error_description=The+reader+said+no&state={state}&iss={}", seen.redirect_uri, percent_encode(&iss))
                        } else {
                            format!("{}?code=the-code&state={state}&iss={}", seen.redirect_uri, percent_encode(&iss))
                        };
                        reply(&mut stream, "302 Found", &format!("Location: {back}\r\n"), "");
                    }
                    ("POST", "/oauth2/token") => {
                        let form = parse_query(&body);
                        let get = |name: &str| param(&form, name).unwrap_or_default().to_string();
                        let seen = record.lock().unwrap();
                        let granted = match get("grant_type").as_str() {
                            "authorization_code" => {
                                (get("code") == "the-code" && challenge(&get("code_verifier")) == seen.challenge && get("redirect_uri") == seen.redirect_uri && get("client_id") == "armarius-test")
                                    .then_some(1)
                            }
                            "refresh_token" => (get("refresh_token") == "hc_rt_1" && get("client_id") == "armarius-test").then_some(2),
                            _ => None,
                        };
                        match granted {
                            Some(n) => reply(&mut stream, "200 OK", "", &format!(r#"{{"access_token":"hc_at_{n}","refresh_token":"hc_rt_{n}","expires_in":3600}}"#)),
                            None => reply(&mut stream, "400 Bad Request", "", r#"{"error":"invalid_grant","error_description":"That grant is not valid"}"#),
                        }
                    }
                    ("POST", "/oauth2/revoke") => {
                        record.lock().unwrap().revoked.push(param(&parse_query(&body), "token").unwrap_or_default().to_string());
                        reply(&mut stream, "200 OK", "", "{}");
                    }
                    _ => reply(&mut stream, "404 Not Found", "", "{}"),
                }
            }
        });
        let endpoints = Endpoints { authorize: format!("{base}/oauth2/authorize"), token: format!("{base}/oauth2/token"), revoke: format!("{base}/oauth2/revoke"), issuer: base };
        (endpoints, seen)
    }

    /// The reader's browser: goes to the consent page, is sent back to Armarius's local
    /// address, and returns the page it ends on.
    fn browser(url: String) -> std::thread::JoinHandle<String> {
        std::thread::spawn(move || ureq::get(&url).call().ok().and_then(|mut r| r.body_mut().read_to_string().ok()).unwrap_or_default())
    }

    const PAGE: Page = Page { done: "Signed in <ok>", failed: "Not signed in" };

    #[test]
    fn an_answer_that_never_ends_is_stopped_at_its_limit() {
        let (url, _) = crate::net::testing::endless();
        assert_eq!(ask(&url, &[("grant_type", "refresh_token")]), Err("the answer is larger than 1 MB: the download was stopped there".to_string()));
        // and a token asked there is not reached
        let endpoints = Endpoints { authorize: url.clone(), token: url.clone(), revoke: url.clone(), issuer: url };
        assert!(matches!(ask_token(&endpoints, &[]), Err(TokenError::Unreachable(_))));
    }

    fn sign_in(reader: Reader) -> (AppResult<Option<Session>>, String, Endpoints, Arc<Mutex<Seen>>) {
        let (endpoints, seen) = hardcover(reader);
        let pending = begin(&endpoints, "armarius-test").unwrap();
        let tab = browser(pending.url.clone());
        let outcome = finish(&endpoints, "armarius-test", pending, &AtomicBool::new(false), Duration::from_secs(20), &PAGE, 1_000);
        (outcome, tab.join().unwrap(), endpoints, seen)
    }

    #[test]
    fn a_reader_who_approves_is_signed_in() {
        let (outcome, tab, endpoints, seen) = sign_in(Reader::Approves);
        let session = outcome.unwrap().unwrap();
        assert_eq!((session.access_token.as_str(), session.refresh_token.as_deref(), session.expires_at, session.ended), ("hc_at_1", Some("hc_rt_1"), 4_600, false));
        // the tab says so, in the words given, safely
        assert!(tab.contains("Signed in &lt;ok&gt;") && !tab.contains("<ok>"));
        // the local address is the one Hardcover is told to register, whatever the port
        let redirect = seen.lock().unwrap().redirect_uri.clone();
        assert!(redirect.starts_with("http://127.0.0.1:") && redirect.ends_with("/callback"));

        // usable until it expires, renewed shortly before
        assert!(session.usable(4_599) && !session.usable(4_600));
        assert!(!session.due(4_000) && session.due(4_600 - MARGIN));
        let named = Session { username: Some("maxime".into()), ..session.clone() };
        let renewed = renew(&endpoints, "armarius-test", &named, 5_000).unwrap();
        assert_eq!((renewed.access_token.as_str(), renewed.refresh_token.as_deref(), renewed.expires_at, renewed.username.as_deref()), ("hc_at_2", Some("hc_rt_2"), 8_600, Some("maxime")));
        // a refresh token Hardcover no longer knows is refused, which is not a network failure
        assert_eq!(renew(&endpoints, "armarius-test", &renewed, 5_000), Err(TokenError::Refused("That grant is not valid".into())));
        assert_eq!(renew(&endpoints, "armarius-test", &Session { refresh_token: None, ..session.clone() }, 5_000), Err(TokenError::Refused("no refresh token".into())));

        // signing out tells Hardcover
        revoke(&endpoints, "armarius-test", &session);
        assert_eq!(seen.lock().unwrap().revoked, vec!["hc_rt_1".to_string(), "hc_at_1".to_string()]);
    }

    #[test]
    fn a_reader_who_refuses_is_not() {
        let (outcome, tab, _, _) = sign_in(Reader::Refuses);
        let error = outcome.unwrap_err();
        assert_eq!((error.code, error.detail.as_str()), ("hardcoverConnect", "The reader said no"));
        assert!(tab.contains("Not signed in"));
    }

    #[test]
    fn an_answer_from_elsewhere_is_not_taken() {
        for reader in [Reader::WrongState, Reader::WrongIssuer] {
            let (outcome, tab, _, _) = sign_in(reader);
            assert_eq!(outcome.unwrap_err().code, "hardcoverConnect");
            assert!(tab.contains("Not signed in"));
        }
    }

    #[test]
    fn giving_up_and_never_coming_back() {
        let (endpoints, _) = hardcover(Reader::Approves);
        // the reader pressed Cancel in Armarius
        let pending = begin(&endpoints, "armarius-test").unwrap();
        assert_eq!(finish(&endpoints, "armarius-test", pending, &AtomicBool::new(true), Duration::from_secs(20), &PAGE, 0).unwrap(), None);
        // the reader never came back
        let pending = begin(&endpoints, "armarius-test").unwrap();
        let error = finish(&endpoints, "armarius-test", pending, &AtomicBool::new(false), Duration::from_millis(250), &PAGE, 0).unwrap_err();
        assert_eq!(error.code, "hardcoverConnectTimeout");
    }

    #[test]
    fn hardcover_out_of_reach_is_not_a_refusal() {
        // a port nothing listens on
        let port = TcpListener::bind(("127.0.0.1", 0)).unwrap().local_addr().unwrap().port();
        let base = format!("http://127.0.0.1:{port}");
        let endpoints = Endpoints { authorize: base.clone(), token: format!("{base}/token"), revoke: format!("{base}/revoke"), issuer: base };
        let session = Session { access_token: "a".into(), refresh_token: Some("r".into()), expires_at: 10, ..Default::default() };
        assert!(matches!(renew(&endpoints, "armarius-test", &session, 0), Err(TokenError::Unreachable(_))));
    }

    #[test]
    fn the_small_tools() {
        // RFC 4648 test vectors, without padding
        assert_eq!([base64url(b""), base64url(b"f"), base64url(b"fo"), base64url(b"foo"), base64url(b"foob")], ["", "Zg", "Zm8", "Zm9v", "Zm9vYg"].map(String::from));
        assert_eq!(base64url(&[0xfb, 0xff]), "-_8");
        // RFC 7636, appendix B
        assert_eq!(challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        // long enough for PKCE (43 to 128 characters), and never twice the same
        let verifier = random(3);
        assert!((43..=128).contains(&verifier.len()) && verifier != random(3));
        assert_eq!(percent_encode("http://127.0.0.1:5/callback a"), "http%3A%2F%2F127.0.0.1%3A5%2Fcallback%20a");
        assert_eq!(
            parse_query("code=a%2Fb&state=x+y&bad=%zz&empty="),
            vec![("code".to_string(), "a/b".to_string()), ("state".into(), "x y".into()), ("bad".into(), "%zz".into()), ("empty".into(), String::new())]
        );
    }
}
