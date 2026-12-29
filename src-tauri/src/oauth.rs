//! Signing in at a service without a password nor a key to copy: OAuth for an application installed
//! on the user's own computer (authorization code with PKCE, RFC 6749 and RFC 7636; no secret of
//! Armarius's own: the "client secret" Google gives such an application is asked for all the same).
//!
//! Armarius opens the browser on the service's own page and listens on a local address for the user
//! coming back. The code they bring back is exchanged for an access token and for a refresh token,
//! which renews it. Three use it, each with its own addresses, scopes and identifier (`Provider`):
//! Hardcover (`hardcover_auth`), and Google and Microsoft for the mail account (`mail::sign_in`).

use crate::error::{AppError, AppResult};
use crate::net::{self, Client, Failure, Reply, Retry, USER_AGENT, Unread};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::sleep;
use std::time::{Duration, Instant};

/// An access token is renewed when it has less than this left.
pub(crate) const MARGIN: u64 = 120;

/// Where a provider answers. A struct so that the tests can stand in for it.
#[derive(Clone, Debug)]
pub struct Endpoints {
    pub authorize: String,
    pub token: String,
    /// Where a sign-in is taken back; empty at a provider that has no such address.
    pub revoke: String,
    /// Who must have issued the code the user brings back (RFC 9207).
    pub issuer: String,
}

/// The codes a sign-in's failures are told with.
#[derive(Clone, Copy, Debug)]
pub struct Codes {
    /// The user said no on the provider's page.
    pub refused: &'static str,
    /// Nobody came back in the time given.
    pub timeout: &'static str,
    /// The provider could not be asked for the tokens.
    pub network: &'static str,
    pub failed: &'static str,
}

/// Who the user signs in at, and how that provider wants to be asked.
#[derive(Clone, Debug)]
pub struct Provider {
    /// Its name, in the sentences of the errors.
    pub name: &'static str,
    pub endpoints: Endpoints,
    /// Armarius's public identifier there.
    pub client_id: String,
    /// What a provider gives beside the identifier and wants said whenever a token is asked for.
    /// None for one that asks an application installed for no such word (Hardcover, Microsoft).
    pub client_secret: Option<String>,
    pub scope: &'static str,
    /// What the user comes back to: this host, at the port of the moment, and this path (empty: the
    /// address without a path). As registered at the provider.
    pub host: &'static str,
    pub path: &'static str,
    /// Said besides in the address of its page.
    pub also: &'static [(&'static str, &'static str)],
    /// Whether it says that it names itself in its answers (RFC 9207): one that does not is then
    /// not its own. A name given is checked in any case.
    pub names_itself: bool,
    /// Whether the scopes are said again when a token is asked for.
    pub scope_again: bool,
    pub codes: Codes,
}

impl Provider {
    fn failed(&self, detail: impl std::fmt::Display) -> AppError {
        AppError::new(self.codes.failed, detail)
    }
}

/// The user's connection to a provider.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub access_token: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    /// Unix time after which the provider no longer takes the access token.
    pub expires_at: u64,
    /// Who signed in, shown in the settings: the reader's name at Hardcover, the address of a mail
    /// account.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    /// The provider no longer renews this connection: the user has to sign in again.
    #[serde(default)]
    pub ended: bool,
    /// What the user let Armarius do, as the provider says it; None for a sign-in of a version that
    /// did not keep it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
}

impl Session {
    /// Whether the user gave this leave when they signed in.
    pub fn allows(&self, leave: &str) -> bool {
        self.scope.as_deref().is_some_and(|scope| scope.split([' ', ',']).any(|one| one == leave))
    }

    /// Whether the access token can be sent now.
    pub fn usable(&self, now: u64) -> bool {
        !self.ended && !self.access_token.is_empty() && now < self.expires_at
    }

    pub(crate) fn due(&self, now: u64) -> bool {
        now + MARGIN >= self.expires_at
    }
}

/// Why a provider gave no token.
#[derive(Debug, PartialEq, Eq)]
pub enum TokenError {
    /// It said no (what it answered): asking again would not help.
    Refused(String),
    /// It could not be reached, or was unwell: worth another try later.
    Unreachable(String),
}

// ---------------------------------------------------------------- Small tools

pub(crate) fn base64url(bytes: &[u8]) -> String {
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
pub(crate) fn random(blocks: usize) -> String {
    let bytes: Vec<u8> = (0..blocks).flat_map(|_| *uuid::Uuid::new_v4().as_bytes()).collect();
    base64url(&bytes)
}

pub(crate) fn challenge(verifier: &str) -> String {
    base64url(Sha256::digest(verifier.as_bytes()).as_slice())
}

pub(crate) fn percent_encode(value: &str) -> String {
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

pub(crate) fn parse_query(query: &str) -> Vec<(String, String)> {
    query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            (percent_decode(key), percent_decode(value))
        })
        .collect()
}

pub(crate) fn param<'a>(params: &'a [(String, String)], name: &str) -> Option<&'a str> {
    params.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str()).filter(|value| !value.is_empty())
}
// ---------------------------------------------------------------- Signing in

/// A sign-in that has started: the local address is listening and `url` is where the user has to
/// go.
pub struct Pending {
    listener: TcpListener,
    state: String,
    verifier: String,
    redirect_uri: String,
    /// The provider's page for this sign-in. Shown to the user too, in case their browser does not
    /// open by itself.
    pub url: String,
}

/// What the browser tab shows once the user is back: one sentence each, already in their language.
pub struct Page<'a> {
    pub done: &'a str,
    pub failed: &'a str,
}

/// Starts a sign-in: listens on a free local port and builds the address of the provider's page.
pub fn begin(provider: &Provider) -> AppResult<Pending> {
    // a local redirect address is matched by scheme, host and path: any port will do
    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| provider.failed(e))?;
    let port = listener.local_addr().map_err(|e| provider.failed(e))?.port();
    let redirect_uri = format!("http://{}:{port}{}", provider.host, provider.path);
    let (state, verifier) = (random(2), random(3));
    let challenge = challenge(&verifier);
    let asked = [
        ("response_type", "code"),
        ("client_id", provider.client_id.as_str()),
        ("redirect_uri", redirect_uri.as_str()),
        ("state", state.as_str()),
        ("code_challenge", challenge.as_str()),
        ("code_challenge_method", "S256"),
        ("scope", provider.scope),
    ];
    let query: Vec<String> = asked.iter().chain(provider.also).map(|(key, value)| format!("{key}={}", percent_encode(value))).collect();
    let url = format!("{}?{}", provider.endpoints.authorize, query.join("&"));
    Ok(Pending { listener, state, verifier, redirect_uri, url })
}

/// Waits for the user to come back from the provider, checks what they bring, exchanges it for the
/// connection, and gives it to `take` with the provider's whole answer: what `take` makes of it is
/// the outcome, which the browser's tab then says. Nothing (and no error) when the user gave up in
/// Armarius.
pub fn finish<T>(provider: &Provider, pending: Pending, cancel: &AtomicBool, patience: Duration, page: &Page, now: u64, take: impl FnOnce(Session, &Value) -> AppResult<T>) -> AppResult<Option<T>> {
    let Some((params, mut tab)) = wait_for_user(provider, &pending.listener, cancel, patience)? else {
        return Ok(None);
    };
    let outcome = (|| {
        if let Some(error) = param(&params, "error") {
            // "access_denied" when the user said no on the provider's page
            let code = if error == "access_denied" { provider.codes.refused } else { provider.codes.failed };
            return Err(AppError::new(code, param(&params, "error_description").unwrap_or(error)));
        }
        // the state proves this answer belongs to the sign-in Armarius started
        let code = param(&params, "code").filter(|_| param(&params, "state") == Some(pending.state.as_str())).ok_or_else(|| provider.failed("unexpected answer"))?;
        let itself = match param(&params, "iss") {
            Some(issuer) => issuer == provider.endpoints.issuer,
            None => !provider.names_itself,
        };
        if !itself {
            return Err(provider.failed(format!("the answer does not come from {}", provider.name)));
        }
        let form = [
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", pending.redirect_uri.as_str()),
            ("code_verifier", pending.verifier.as_str()),
            ("client_id", provider.client_id.as_str()),
        ];
        let answer = ask_token(provider, &form).map_err(|error| match error {
            TokenError::Refused(said) => provider.failed(said),
            TokenError::Unreachable(said) => AppError::new(provider.codes.network, said),
        })?;
        let mut session = session_from(&answer, None, now).ok_or_else(|| provider.failed(no_token(provider)))?;
        // (a provider that says nothing of it gave what was asked: RFC 6749, 5.1)
        session.scope.get_or_insert_with(|| provider.scope.to_string());
        take(session, &answer)
    })();
    respond(&mut tab, "200 OK", &tab_page(if outcome.is_ok() { page.done } else { page.failed }));
    outcome.map(Some)
}

fn no_token(provider: &Provider) -> String {
    format!("no access token in {}'s answer", provider.name)
}

/// What the user brings back (the query of their return to the local address) and their browser's
/// connection, which still expects its page.
type Returned = (Vec<(String, String)>, TcpStream);

fn wait_for_user(provider: &Provider, listener: &TcpListener, cancel: &AtomicBool, patience: Duration) -> AppResult<Option<Returned>> {
    listener.set_nonblocking(true).map_err(|e| provider.failed(e))?;
    let deadline = Instant::now() + patience;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Ok(None);
        }
        if Instant::now() >= deadline {
            return Err(AppError::new(provider.codes.timeout, ""));
        }
        match listener.accept() {
            Ok((mut stream, _)) => {
                let _ = stream.set_nonblocking(false);
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
                let Some(target) = request_target(&mut stream) else { continue };
                let (path, query) = target.split_once('?').unwrap_or((target.as_str(), ""));
                // (an address without a path is asked for as "/", which alone brings nothing back)
                let back = if provider.path.is_empty() { path == "/" && !query.is_empty() } else { path == provider.path };
                if !back {
                    // the browser also asks for an icon
                    respond(&mut stream, "404 Not Found", "");
                    continue;
                }
                return Ok(Some((parse_query(query), stream)));
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => sleep(Duration::from_millis(100)),
            Err(error) => return Err(provider.failed(error)),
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

/// The most an answer of a sign-in may weigh: its tokens, a few kilobytes of JSON.
const ANSWER_BYTES: u64 = 1 << 20;

pub(crate) fn ask(url: &str, form: &[(&str, &str)]) -> Result<(u16, Value), String> {
    let client = Client::<&'static str>::new(Duration::from_secs(30), None);
    let asked = client.ask("sign-in", Duration::ZERO, &Retry::ONCE, |agent| {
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

pub(crate) fn ask_token(provider: &Provider, form: &[(&str, &str)]) -> Result<Value, TokenError> {
    let secret = provider.client_secret.as_deref().map(|secret| ("client_secret", secret));
    let form: Vec<(&str, &str)> = form.iter().copied().chain(provider.scope_again.then_some(("scope", provider.scope))).chain(secret).collect();
    let (status, answer) = ask(&provider.endpoints.token, &form).map_err(TokenError::Unreachable)?;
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
        // most give a new refresh token each time; an answer without one keeps the earlier
        refresh_token: text("refresh_token").or_else(|| earlier.and_then(|s| s.refresh_token.clone())),
        expires_at: now + answer.get("expires_in").and_then(Value::as_u64).unwrap_or(3600),
        username: earlier.and_then(|s| s.username.clone()),
        ended: false,
        scope: text("scope").or_else(|| earlier.and_then(|s| s.scope.clone())),
    })
}

/// A new access token for a connection, from its refresh token.
pub fn renew(provider: &Provider, session: &Session, now: u64) -> Result<Session, TokenError> {
    let refresh = session.refresh_token.as_deref().ok_or_else(|| TokenError::Refused("no refresh token".into()))?;
    let form = [("grant_type", "refresh_token"), ("refresh_token", refresh), ("client_id", provider.client_id.as_str())];
    let answer = ask_token(provider, &form)?;
    session_from(&answer, Some(session), now).ok_or_else(|| TokenError::Unreachable(no_token(provider)))
}

/// Tells the provider the connection is over, so that it leaves the user's list of authorised
/// applications. The provider not answering does not keep the user signed in here.
pub fn revoke(provider: &Provider, session: &Session) {
    if provider.endpoints.revoke.is_empty() {
        return;
    }
    // both, each by name: revoking the refresh token alone was seen to leave the access token
    // accepted (Hardcover, 2026-11-27)
    let tokens = [(session.refresh_token.as_deref(), "refresh_token"), (Some(session.access_token.as_str()), "access_token")];
    for (token, hint) in tokens {
        if let Some(token) = token.filter(|token| !token.is_empty()) {
            let _ = ask(&provider.endpoints.revoke, &[("token", token), ("token_type_hint", hint), ("client_id", provider.client_id.as_str())]);
        }
    }
}
