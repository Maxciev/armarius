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

use crate::error::AppResult;
use crate::oauth::{self, Codes, Provider};
use crate::settings;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

pub use crate::oauth::{Endpoints, Page, Pending, Session, TokenError};

/// Armarius's public identifier at Hardcover. It is not a secret: anyone can read it in the
/// installed application, which is why the flow relies on PKCE. Were it empty, signing in would
/// not be offered and the personal key would stay the only way. Registered on 2026-11-27 under
/// the name "Armarium".
const CLIENT_ID: &str = "653f06ac-2b9f-4c88-b9d2-a3a6af69670c";

/// What Armarius asks for: the public catalogue (series, books, editions, search), the reader's
/// public profile (their name, to show who is signed in), and renewing the access in the
/// background, for the check of new releases at startup; and the member's own shelves
/// ([`READ_SHELVES`], [`WRITE_SHELVES`]), read and written only when they press for it.
///
/// Hardcover lets an application ask no more than it was registered for, and refuses the whole sign-in
/// otherwise: a leave is added to the registration first, here after. These five were seen on its
/// consent page on 2026-12-31. Whoever signed in before has the first three until they sign in again.
pub const SCOPE: &str = "read:catalog read:me:content read:library write:library offline_access";

/// The leave to read the member's shelves, and the one to write there.
pub const READ_SHELVES: &str = "read:library";
pub const WRITE_SHELVES: &str = "write:library";

/// What is asked for: the ARMARIUS_HARDCOVER_SCOPE variable (trying a registration before it is
/// built in, as [`client_id`]), then what is built in.
pub fn scope() -> &'static str {
    static ASKED: std::sync::LazyLock<Option<String>> =
        std::sync::LazyLock::new(|| std::env::var("ARMARIUS_HARDCOVER_SCOPE").ok().map(|scope| scope.trim().to_string()).filter(|scope| !scope.is_empty()));
    ASKED.as_deref().unwrap_or(SCOPE)
}

const CALLBACK_PATH: &str = "/callback";

/// The identifier in use: the ARMARIUS_HARDCOVER_CLIENT_ID variable (trying a registration
/// before it is built in), then the one built in. None when Armarius is not registered.
pub fn client_id() -> Option<String> {
    std::env::var("ARMARIUS_HARDCOVER_CLIENT_ID").ok().map(|id| id.trim().to_string()).filter(|id| !id.is_empty()).or_else(|| Some(CLIENT_ID.to_string()).filter(|id| !id.is_empty()))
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

/// Hardcover, as it wants to be asked. It names itself in its answer, and one that does not is not
/// taken.
fn provider(endpoints: &Endpoints, client_id: &str) -> Provider {
    Provider {
        name: "Hardcover",
        endpoints: endpoints.clone(),
        client_id: client_id.to_string(),
        client_secret: None,
        scope: scope(),
        host: "127.0.0.1",
        path: CALLBACK_PATH,
        also: &[],
        names_itself: true,
        scope_again: false,
        codes: Codes { refused: "hardcoverConnect", timeout: "hardcoverConnectTimeout", network: "network", failed: "hardcoverConnect" },
    }
}

/// Starts a sign-in: listens on a free local port and builds the address of the consent page.
pub fn begin(endpoints: &Endpoints, client_id: &str) -> AppResult<Pending> {
    oauth::begin(&provider(endpoints, client_id))
}

/// Waits for the reader to come back from Hardcover, checks what they bring and exchanges it for
/// the connection. Nothing (and no error) when the reader gave up in Armarius.
pub fn finish(endpoints: &Endpoints, client_id: &str, pending: Pending, cancel: &AtomicBool, patience: Duration, page: &Page, now: u64) -> AppResult<Option<Session>> {
    oauth::finish(&provider(endpoints, client_id), pending, cancel, patience, page, now, |session, _| Ok(session))
}

/// A new access token for a connection, from its refresh token.
pub fn renew(endpoints: &Endpoints, client_id: &str, session: &Session, now: u64) -> Result<Session, TokenError> {
    oauth::renew(&provider(endpoints, client_id), session, now)
}

/// Tells Hardcover the connection is over, so that it leaves the reader's list of authorised
/// applications. Hardcover not answering does not keep the reader signed in here.
pub fn revoke(endpoints: &Endpoints, client_id: &str, session: &Session) {
    oauth::revoke(&provider(endpoints, client_id), session);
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

// What the tests below look at, which is the shared sign-in's (`oauth`).
#[cfg(test)]
use crate::oauth::{MARGIN, ask, base64url, challenge, param, parse_query, percent_encode, random};
#[cfg(test)]
use std::io::{Read, Write};
#[cfg(test)]
use std::net::{TcpListener, TcpStream};

#[cfg(test)]
fn ask_token(endpoints: &Endpoints, form: &[(&str, &str)]) -> Result<serde_json::Value, TokenError> {
    oauth::ask_token(&provider(endpoints, "armarius-test"), form)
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
        // what they allowed is kept, renewed or not
        assert!(session.allows("read:catalog") && session.allows(READ_SHELVES) && session.allows(WRITE_SHELVES) && !session.allows("read"));
        assert!(!Session { scope: None, ..session.clone() }.allows("read:catalog"));
        // the local address is the one Hardcover is told to register, whatever the port
        let redirect = seen.lock().unwrap().redirect_uri.clone();
        assert!(redirect.starts_with("http://127.0.0.1:") && redirect.ends_with("/callback"));

        // usable until it expires, renewed shortly before
        assert!(session.usable(4_599) && !session.usable(4_600));
        assert!(!session.due(4_000) && session.due(4_600 - MARGIN));
        let named = Session { username: Some("maxime".into()), ..session.clone() };
        let renewed = renew(&endpoints, "armarius-test", &named, 5_000).unwrap();
        assert_eq!((renewed.access_token.as_str(), renewed.refresh_token.as_deref(), renewed.expires_at, renewed.username.as_deref()), ("hc_at_2", Some("hc_rt_2"), 8_600, Some("maxime")));
        assert_eq!(renewed.scope.as_deref(), Some(SCOPE));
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
