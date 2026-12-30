//! The one way Armarius asks the network services it reads (the releases check, the series
//! search, the stores, the organizing's sources): one agent, a pace per service, a few more tries
//! when a service is busy or the network fails, and waits that a cancel cuts short.
//!
//! `releases::http::Http` and `sorting::collect::Net` are the two faces of it that their callers
//! use; each keeps its own errors and its own patience (`Retry`).
//!
//! The pace is a minimum time between the STARTS of two requests to one service. A request
//! reserves its start under the lock, then waits with the lock released: a request to another
//! service never waits behind it, and two requests to one service still start the pause apart.
//! A "not found" (or any refusal that a second try cannot change) is answered at once.
//!
//! The body of an answer is read up to a limit that the one who asks sets (a cover, a page of a
//! catalogue, the cover engine's archive): past it the download stops, and says so (`Unread`). An
//! answer that never ends is cut there, long before its time runs out.
//!
//! With `ARMARIUS_SOURCES_AT` set to an address of this computer (`http://127.0.0.1:<port>`),
//! every request goes there in place of the internet, `https://host/path` asked as
//! `http://127.0.0.1:<port>/host/path`: `window-run pages` organizes a book with a server of its
//! own standing for the sources. Any other address is not taken.

use crate::error::{AppError, AppResult};
use std::collections::HashMap;
use std::hash::Hash;
use std::io::{Read, Write};
use std::net::{IpAddr, TcpStream, ToSocketAddrs};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant};

pub const USER_AGENT: &str = concat!("Armarius/", env!("CARGO_PKG_VERSION"), " (https://armarius.app)");

/// Whether this address is this computer's own, or of the kind a house's network gives (RFC 1918),
/// two computers without a box (169.254), or a private network laid over the Web's (100.64, what
/// Tailscale gives). One of the Web itself is never answered, even through a box told to let it in.
pub fn of_the_house(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local() || (v4.octets()[0] == 100 && v4.octets()[1] & 0xC0 == 64),
        IpAddr::V6(v6) => v6.is_loopback() || v6.to_ipv4_mapped().is_some_and(|v4| of_the_house(IpAddr::V4(v4))),
    }
}

/// A wait looks at the cancel flag this often.
const SLICE: Duration = Duration::from_millis(50);

/// How patient a client is: how many tries in all, and how long it waits before the next.
/// One counter of tries serves both cases: a try that failed on the network counts as one.
#[derive(Clone, Copy)]
pub struct Retry {
    /// Tries in all when the network fails (no answer, a broken answer).
    pub after_error: u32,
    /// Tries in all when the service answers "later" (408, 429, 5xx).
    pub after_status: u32,
    /// The wait after the try numbered `attempt` (from 1) failed on the network.
    pub error_wait: fn(attempt: u32) -> Duration,
    /// The wait after the try numbered `attempt` was answered "later", with the seconds the
    /// service asked for in `Retry-After`, if it did.
    pub status_wait: fn(attempt: u32, retry_after: Option<u64>) -> Duration,
}

impl Retry {
    /// One try, whatever comes back.
    pub const ONCE: Retry = Retry { after_error: 1, after_status: 1, error_wait: |_| Duration::ZERO, status_wait: |_, _| Duration::ZERO };
}

/// Whether another try may get another answer: a timeout, "too many requests", a server error.
/// Any other refusal (404, 410, 400, 401…) would be given again.
pub fn worth_another_try(status: u16) -> bool {
    matches!(status, 408 | 429 | 500..=599)
}

/// What a service answered: its status, the seconds it asked us to wait, and the body (or the
/// response itself, for a caller that reads it after).
pub struct Reply<R> {
    pub status: u16,
    pub retry_after: Option<u64>,
    pub body: R,
}

impl Reply<ureq::http::Response<ureq::Body>> {
    /// The response kept whole, its body still to read.
    pub fn of(response: ureq::http::Response<ureq::Body>) -> Self {
        Reply { status: response.status().as_u16(), retry_after: retry_after(&response), body: response }
    }
}

/// The seconds a service asks us to wait (`Retry-After`), when it gives a number.
pub fn retry_after(response: &ureq::http::Response<ureq::Body>) -> Option<u64> {
    response.headers().get("retry-after").and_then(|v| v.to_str().ok()).and_then(|v| v.trim().parse::<u64>().ok())
}

/// Why no answer came.
#[derive(Debug, PartialEq)]
pub enum Failure<E> {
    /// The client was cancelled: nothing more was sent.
    Stopped,
    /// The network failed at the last try.
    Failed(E),
}

/// Why the body of an answer was not read whole.
#[derive(Debug, PartialEq)]
pub enum Unread {
    /// It went past the limit the one who asked set, in bytes: the download stopped there.
    TooLarge(u64),
    /// The network failed while it was read, or it is not what was expected (JSON).
    Broken(String),
}

impl std::fmt::Display for Unread {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Unread::TooLarge(limit) => write!(f, "the answer is larger than {}: the download was stopped there", size(*limit)),
            Unread::Broken(e) => f.write_str(e),
        }
    }
}

/// "60 MB", "64 KB", "14 bytes".
fn size(bytes: u64) -> String {
    match bytes {
        _ if bytes >= 1 << 20 => format!("{} MB", bytes >> 20),
        _ if bytes >= 1 << 10 => format!("{} KB", bytes >> 10),
        _ => format!("{bytes} bytes"),
    }
}

/// What an error of the network says, once read: a limit passed is `TooLarge`.
pub fn unread(e: impl Into<ureq::Error>) -> Unread {
    match e.into() {
        ureq::Error::BodyExceedsLimit(limit) => Unread::TooLarge(limit),
        e => Unread::Broken(e.to_string()),
    }
}

/// The body of an answer, up to `limit` bytes.
pub fn read_body(response: &mut ureq::http::Response<ureq::Body>, limit: u64) -> Result<Vec<u8>, Unread> {
    response.body_mut().with_config().limit(limit).read_to_vec().map_err(unread)
}

/// The body of an answer as JSON, up to `limit` bytes.
pub fn read_json<T: serde::de::DeserializeOwned>(response: &mut ureq::http::Response<ureq::Body>, limit: u64) -> Result<T, Unread> {
    serde_json::from_slice(&read_body(response, limit)?).map_err(|e| Unread::Broken(e.to_string()))
}

/// The body of an answer to read as it comes, up to `limit` bytes: past it, the reader fails with
/// an error that `unread` reads as `TooLarge`.
pub fn body_reader(response: &mut ureq::http::Response<ureq::Body>, limit: u64) -> ureq::BodyReader<'_> {
    response.body_mut().with_config().limit(limit).reader()
}

/// Downloads a file, `url`, which weighs `bytes`, to `target`; `failed` is the error's code.
pub fn fetch_to(url: &str, bytes: u64, target: &Path, failed: &'static str, cancel: &AtomicBool, progress: &dyn Fn(u64, u64)) -> AppResult<()> {
    let failed = |e: &dyn std::fmt::Display| AppError::new(failed, e);
    let client = Client::<&'static str>::with_timeouts(Duration::from_secs(30), Duration::from_secs(60), Duration::from_secs(45 * 60), None);
    let asked = client.ask("file", Duration::ZERO, &Retry::ONCE, |agent| agent.get(url).header("User-Agent", USER_AGENT).call().map(Reply::of));
    let mut response = match asked {
        Ok(reply) if (200..=299).contains(&reply.status) => reply.body,
        Ok(reply) => return Err(failed(&format!("HTTP {}", reply.status))),
        Err(Failure::Stopped) => return Err(AppError::new("cancelled", "")),
        Err(Failure::Failed(e)) => return Err(failed(&e)),
    };
    // never more than the file is known to weigh: anything longer is not it
    let mut body = body_reader(&mut response, bytes);
    let mut file = std::fs::File::create(target)?;
    let mut buffer = vec![0u8; 1 << 16];
    let (mut done, mut told) = (0u64, 0u64);
    progress(0, bytes);
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(AppError::new("cancelled", ""));
        }
        let n = body.read(&mut buffer).map_err(|e| failed(&unread(e)))?;
        if n == 0 {
            break;
        }
        file.write_all(&buffer[..n])?;
        done += n as u64;
        if done - told >= 1 << 18 {
            told = done;
            progress(done, bytes);
        }
    }
    file.flush()?;
    progress(done, bytes);
    Ok(())
}

/// The server standing for the internet (`ARMARIUS_SOURCES_AT`), read once: only an address of
/// this computer, without a path.
static STAND_IN: LazyLock<Option<String>> = LazyLock::new(|| std::env::var("ARMARIUS_SOURCES_AT").ok().and_then(|at| stand_in_of(&at)));

/// The server the clients made now ask in place of the internet, if there is one: in a test, the
/// one it put there for its own thread.
fn stand_in() -> Option<String> {
    #[cfg(test)]
    if let Some(at) = testing::standing() {
        return Some(at);
    }
    STAND_IN.clone()
}

/// Whether a server of this computer stands for the internet: in such a trial no browser is opened,
/// and nothing goes to a real service by another way.
pub fn stands_in() -> bool {
    stand_in().is_some()
}

/// The address a person or a run opens for `url`: the stand-in's own when there is one.
pub fn opened_at(url: &str) -> String {
    let stood_in = stand_in().and_then(|at| stand_in_uri(&at, &url.parse().ok()?));
    stood_in.map_or_else(|| url.to_string(), |uri| uri.to_string())
}

/// `at` when it is `http://` and a loopback address with a port, without the last slash.
fn stand_in_of(at: &str) -> Option<String> {
    let uri: ureq::http::Uri = at.trim().parse().ok()?;
    let local = matches!(uri.host()?, "127.0.0.1" | "localhost" | "[::1]");
    (uri.scheme_str() == Some("http") && local && uri.port().is_some() && matches!(uri.path(), "" | "/") && uri.query().is_none()).then(|| at.trim().trim_end_matches('/').to_string())
}

/// Where a request for `uri` goes when `at` stands for the internet: `at/host/path?query`.
fn stand_in_uri(at: &str, uri: &ureq::http::Uri) -> Option<ureq::http::Uri> {
    let host = uri.host()?;
    let rest = uri.path_and_query().map_or("/", |p| p.as_str());
    format!("{at}/{host}{rest}").parse().ok()
}

/// A line to a service that is not asked by HTTP (`z3950`), each of its addresses given `timeout`.
/// The stand-in answers for this one too, when there is one.
pub fn connect(host: &str, port: u16, timeout: Duration) -> std::io::Result<TcpStream> {
    let at = match stand_in() {
        Some(at) => at.trim_start_matches("http://").to_string(),
        None => format!("{host}:{port}"),
    };
    #[cfg(test)]
    if !at.starts_with("127.0.0.1:") {
        return Err(std::io::Error::other(format!("a test does not reach the internet: {host}")));
    }
    let mut last = std::io::Error::other(format!("no address for {host}"));
    for address in at.to_socket_addrs()? {
        match TcpStream::connect_timeout(&address, timeout) {
            Ok(line) => return Ok(line),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// An agent of `config`, its requests sent to `stand_in` when there is one.
fn agent_of(config: ureq::config::ConfigBuilder<ureq::typestate::AgentScope>, stand_in: Option<String>) -> ureq::Agent {
    match stand_in {
        #[cfg(test)]
        None => config.middleware(testing::this_computer_alone).build().into(),
        #[cfg(not(test))]
        None => config.build().into(),
        Some(at) => config
            .middleware(move |mut request: ureq::http::Request<ureq::SendBody>, next: ureq::middleware::MiddlewareNext| {
                if let Some(uri) = stand_in_uri(&at, request.uri()) {
                    *request.uri_mut() = uri;
                }
                next.handle(request)
            })
            .build()
            .into(),
    }
}

/// A client: one agent, one pace per service (`K` names the services), an optional cancel flag.
pub struct Client<K> {
    agent: ureq::Agent,
    /// The start reserved last for each service.
    starts: Mutex<HashMap<K, Instant>>,
    cancel: Option<Arc<AtomicBool>>,
    /// In a test whose many requests would wait minutes: no pause between two of them.
    #[cfg(test)]
    hurried: bool,
}

impl<K: Eq + Hash + Copy> Client<K> {
    /// A client whose requests give up after `timeout`. Statuses are answers, not errors.
    pub fn new(timeout: Duration, cancel: Option<Arc<AtomicBool>>) -> Self {
        let agent = agent_of(ureq::Agent::config_builder().http_status_as_error(false).timeout_global(Some(timeout)), stand_in());
        Client {
            agent,
            starts: Mutex::new(HashMap::new()),
            cancel,
            #[cfg(test)]
            hurried: testing::hurried(),
        }
    }

    /// A client for a long download: `connect` to reach the server, `answer` for its first
    /// answer, `whole` for all of it.
    pub fn with_timeouts(connect: Duration, answer: Duration, whole: Duration, cancel: Option<Arc<AtomicBool>>) -> Self {
        let config = ureq::Agent::config_builder().http_status_as_error(false).timeout_connect(Some(connect)).timeout_recv_response(Some(answer)).timeout_global(Some(whole));
        let agent = agent_of(config, stand_in());
        Client {
            agent,
            starts: Mutex::new(HashMap::new()),
            cancel,
            #[cfg(test)]
            hurried: testing::hurried(),
        }
    }

    /// One GET, asked once: the status and the body, read up to `limit` bytes. The error is a
    /// sentence: the network's, or the limit passed.
    pub fn get(&self, service: K, url: &str, headers: &[(&str, &str)], limit: u64) -> Result<(u16, Vec<u8>), String> {
        let asked = self.ask(service, Duration::ZERO, &Retry::ONCE, |agent| {
            let mut request = agent.get(url).header("User-Agent", USER_AGENT);
            for (name, value) in headers {
                request = request.header(*name, *value);
            }
            let mut response = request.call().map_err(|e| e.to_string())?;
            let body = read_body(&mut response, limit).map_err(|e| e.to_string())?;
            Ok(Reply { status: response.status().as_u16(), retry_after: None, body })
        });
        match asked {
            Ok(reply) => Ok((reply.status, reply.body)),
            Err(Failure::Stopped) => Err("cancelled".into()),
            Err(Failure::Failed(e)) => Err(e),
        }
    }

    /// Its cancel flag, for work that is not a request of its own.
    pub fn cancel_flag(&self) -> Arc<AtomicBool> {
        self.cancel.clone().unwrap_or_default()
    }

    pub fn cancelled(&self) -> bool {
        self.cancel.as_ref().is_some_and(|c| c.load(Ordering::Relaxed))
    }

    /// Waits `length`, in short slices so that a cancel is seen at once. False when cancelled.
    pub fn wait(&self, length: Duration) -> bool {
        self.wait_until(Instant::now() + length)
    }

    fn wait_until(&self, until: Instant) -> bool {
        loop {
            if self.cancelled() {
                return false;
            }
            let now = Instant::now();
            if now >= until {
                return true;
            }
            sleep((until - now).min(SLICE));
        }
    }

    /// Waits for this service's turn: at least `pause` between the starts of two requests to it.
    /// The start is reserved under the lock and waited for without it. False when cancelled.
    pub fn turn(&self, service: K, pause: Duration) -> bool {
        if self.cancelled() {
            return false;
        }
        #[cfg(test)]
        let pause = if self.hurried { Duration::ZERO } else { pause };
        let start = {
            let mut starts = self.starts.lock().expect("net starts");
            let now = Instant::now();
            let start = starts.get(&service).map_or(now, |last| (*last + pause).max(now));
            starts.insert(service, start);
            start
        };
        self.wait_until(start)
    }

    /// Asks a service: `once` sends one request (and reads what it needs of the answer); a
    /// network error or a "later" is tried again as `retry` says. Any other answer is returned
    /// as it is, at once.
    pub fn ask<R, E>(&self, service: K, pause: Duration, retry: &Retry, mut once: impl FnMut(&ureq::Agent) -> Result<Reply<R>, E>) -> Result<Reply<R>, Failure<E>> {
        let mut attempt = 0;
        loop {
            attempt += 1;
            if !self.turn(service, pause) {
                return Err(Failure::Stopped);
            }
            let wait = match once(&self.agent) {
                Err(_) if attempt < retry.after_error => (retry.error_wait)(attempt),
                Err(e) => return Err(Failure::Failed(e)),
                Ok(reply) if worth_another_try(reply.status) && attempt < retry.after_status => (retry.status_wait)(attempt, reply.retry_after),
                Ok(reply) => return Ok(reply),
            };
            if !self.wait(wait) {
                return Err(Failure::Stopped);
            }
        }
    }
}

/// A tiny HTTP server for the tests: it answers each request with what `answer` says for its
/// number (from 1), and keeps the moment each request came.
#[cfg(test)]
pub(crate) mod testing {
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, LazyLock, Mutex};
    use std::time::Instant;

    thread_local! {
        static STANDING: RefCell<Option<String>> = const { RefCell::new(None) };
        static HURRIED: Cell<bool> = const { Cell::new(false) };
    }

    /// The servers standing for the internet in the searches an assistant starts, by data folder:
    /// such a search runs on a thread of its own, which the test does not make.
    static OF_SEARCHES: LazyLock<Mutex<HashMap<PathBuf, String>>> = LazyLock::new(Mutex::default);

    pub fn stand_in_for_searches_of(data: &Path, at: &str) {
        OF_SEARCHES.lock().unwrap().insert(data.to_path_buf(), at.to_string());
    }

    /// For the thread of such a search: its test's server, asked without a pause. A test that gave
    /// none does not reach the internet.
    pub fn searching_for(data: &Path) -> Standing {
        let at = OF_SEARCHES.lock().unwrap().get(data).cloned().expect("a test's search has a server of the test to ask");
        HURRIED.with(|hurried| hurried.set(true));
        stand_in_for_the_internet(&at)
    }

    pub(super) fn hurried() -> bool {
        HURRIED.with(Cell::get)
    }

    /// While it lives, the clients made on this thread ask a server of the test in place of the
    /// internet, as `ARMARIUS_SOURCES_AT` has the whole program do (the environment is every
    /// test's, and they run at once).
    pub struct Standing;

    /// `at`: the address of the server, one `ARMARIUS_SOURCES_AT` would take.
    pub fn stand_in_for_the_internet(at: &str) -> Standing {
        let at = super::stand_in_of(at).expect("an address of this computer");
        STANDING.with(|standing| standing.replace(Some(at)));
        Standing
    }

    impl Drop for Standing {
        fn drop(&mut self) {
            STANDING.with(|standing| standing.replace(None));
        }
    }

    /// What a client with no server standing for the internet may ask in a test: this computer. A
    /// thread the test did not make has no such server, and asked the real one unseen: on 2026-12-29
    /// two tests failed the evening ISFDB's file was published, each fetching its 25 MB.
    pub(super) fn this_computer_alone(request: ureq::http::Request<ureq::SendBody>, next: ureq::middleware::MiddlewareNext) -> Result<ureq::http::Response<ureq::Body>, ureq::Error> {
        let host = request.uri().host().unwrap_or_default();
        if !matches!(host, "127.0.0.1" | "localhost" | "[::1]") {
            return Err(ureq::Error::Io(std::io::Error::other(format!("a test does not reach the internet: {host}"))));
        }
        next.handle(request)
    }

    pub(super) fn standing() -> Option<String> {
        STANDING.with(|standing| standing.borrow().clone())
    }

    pub struct Server {
        pub url: String,
        pub hits: Arc<Mutex<Vec<Instant>>>,
    }

    impl Server {
        pub fn count(&self) -> usize {
            self.hits.lock().unwrap().len()
        }
    }

    /// A server whose every answer never ends: a status of 200, no length, and bytes for as long as
    /// the one who asked reads them. Its address, and the bytes it has sent in all.
    pub fn endless() -> (String, Arc<std::sync::atomic::AtomicU64>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let sent = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let counted = sent.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let counted = counted.clone();
                std::thread::spawn(move || {
                    let mut request = Vec::new();
                    let mut byte = [0u8; 1];
                    while !request.ends_with(b"\r\n\r\n") && stream.read(&mut byte).map(|n| n == 1).unwrap_or(false) {
                        request.push(byte[0]);
                    }
                    let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nConnection: close\r\n\r\n");
                    let chunk = [b'x'; 1 << 16];
                    // until the one who asked hangs up
                    while stream.write_all(&chunk).is_ok() {
                        counted.fetch_add(chunk.len() as u64, std::sync::atomic::Ordering::Relaxed);
                    }
                });
            }
        });
        (url, sent)
    }

    /// `answer` gives the status and the body of the request numbered `n`.
    pub fn serve(answer: fn(n: usize) -> (u16, &'static str)) -> Server {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let hits = Arc::new(Mutex::new(Vec::new()));
        let seen = hits.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                // the head, then as much body as it announces
                let mut request = Vec::new();
                let mut byte = [0u8; 1];
                while !request.ends_with(b"\r\n\r\n") && stream.read(&mut byte).map(|n| n == 1).unwrap_or(false) {
                    request.push(byte[0]);
                }
                let head = String::from_utf8_lossy(&request).to_lowercase();
                let length = head.lines().find_map(|l| l.strip_prefix("content-length:")).and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(0);
                let mut body = vec![0u8; length];
                let _ = stream.read_exact(&mut body);
                let n = {
                    let mut hits = seen.lock().unwrap();
                    hits.push(Instant::now());
                    hits.len()
                };
                let (status, text) = answer(n);
                let _ = write!(stream, "HTTP/1.1 {status} Answer\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}", text.len());
            }
        });
        Server { url, hits }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::serve;
    use super::*;

    const QUICK: Retry = Retry { after_error: 3, after_status: 3, error_wait: |_| Duration::from_millis(10), status_wait: |_, _| Duration::from_millis(10) };

    #[test]
    fn only_the_house_is_answered() {
        for (address, answered) in [
            ("127.0.0.1", true),
            ("192.168.1.20", true),
            ("10.1.2.3", true),
            ("172.16.0.1", true),
            ("172.32.0.1", false),
            ("169.254.7.7", true),
            ("100.64.0.1", true),
            ("100.128.0.1", false),
            ("8.8.8.8", false),
            ("0.0.0.0", false),
            ("::1", true),
            ("::ffff:192.168.1.20", true),
            ("::ffff:8.8.8.8", false),
            ("2001:db8::1", false),
        ] {
            assert_eq!(of_the_house(address.parse().unwrap()), answered, "{address}");
        }
    }

    fn get(client: &Client<&'static str>, service: &'static str, pause: Duration, retry: &Retry, url: &str) -> Result<u16, Failure<String>> {
        client.ask(service, pause, retry, |agent| agent.get(url).call().map(Reply::of).map_err(|e| e.to_string())).map(|reply| reply.status)
    }

    #[test]
    fn a_test_asks_this_computer_alone() {
        let server = serve(|_| (200, "{}"));
        let client = Client::<&'static str>::new(Duration::from_secs(5), None);
        assert_eq!(client.get("here", &server.url, &[], 1 << 10).unwrap().0, 200);
        let refused = client.get("there", "https://armarius.app/", &[], 1 << 10).unwrap_err();
        assert!(refused.contains("a test does not reach the internet: armarius.app"), "{refused}");
    }

    fn cancel_in(flag: &Arc<AtomicBool>, after: Duration) {
        let flag = flag.clone();
        std::thread::spawn(move || {
            sleep(after);
            flag.store(true, Ordering::Relaxed);
        });
    }

    #[test]
    fn an_answer_that_never_ends_is_stopped_at_its_limit() {
        let (url, sent) = super::testing::endless();
        let client = Client::<&'static str>::new(Duration::from_secs(60), None);
        let began = Instant::now();
        let error = client.get("s", &url, &[], 1 << 20).unwrap_err();
        // stopped by its limit, not by its time (a minute)
        assert_eq!(error, "the answer is larger than 1 MB: the download was stopped there");
        assert!(began.elapsed() < Duration::from_secs(20), "{:?}", began.elapsed());
        // the same read as it comes, as the engine's archive is
        let mut response = client.agent.get(&url).call().unwrap();
        let mut reader = body_reader(&mut response, 1 << 20);
        let mut kept = Vec::new();
        let failed = std::io::Read::read_to_end(&mut reader, &mut kept).unwrap_err();
        assert_eq!(unread(failed), Unread::TooLarge(1 << 20));
        assert_eq!(kept.len(), 1 << 20);
        // the server sent what was read, and what its buffers held: no more
        drop(reader);
        drop(response);
        let at_most = 64 << 20;
        assert!(sent.load(Ordering::Relaxed) < at_most, "{}", sent.load(Ordering::Relaxed));
    }

    #[test]
    fn an_answer_within_its_limit_is_read_whole() {
        let server = serve(|_| (200, "{\"version\": 1}"));
        let client = Client::<&'static str>::new(Duration::from_secs(5), None);
        // (14 bytes)
        assert_eq!(client.get("s", &server.url, &[], 14), Ok((200, b"{\"version\": 1}".to_vec())));
        assert_eq!(client.get("s", &server.url, &[], 13).unwrap_err(), "the answer is larger than 13 bytes: the download was stopped there");
        let mut response = client.agent.get(&server.url).call().unwrap();
        assert_eq!(read_json::<serde_json::Value>(&mut response, 1 << 10).unwrap()["version"], 1);
    }

    #[test]
    fn only_an_address_of_this_computer_stands_for_the_internet() {
        assert_eq!(stand_in_of("http://127.0.0.1:8123"), Some("http://127.0.0.1:8123".into()));
        assert_eq!(stand_in_of(" http://localhost:8123/ "), Some("http://localhost:8123".into()));
        assert_eq!(stand_in_of("http://[::1]:8123"), Some("http://[::1]:8123".into()));
        for refused in ["http://example.org:8123", "https://127.0.0.1:8123", "http://127.0.0.1", "http://127.0.0.1:8123/sources", "http://10.0.0.1:80", "127.0.0.1:8123", ""] {
            assert_eq!(stand_in_of(refused), None, "{refused}");
        }
    }

    #[test]
    fn a_request_goes_to_the_server_standing_for_the_internet() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let at = format!("http://{}", listener.local_addr().unwrap());
        let asked = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut head = Vec::new();
            let mut byte = [0u8; 1];
            while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).map(|n| n == 1).unwrap_or(false) {
                head.push(byte[0]);
            }
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}");
            String::from_utf8_lossy(&head).lines().next().unwrap_or("").to_string()
        });
        let client: Client<&str> = Client { agent: agent_of(ureq::Agent::config_builder().http_status_as_error(false), Some(at)), starts: Mutex::new(HashMap::new()), cancel: None, hurried: false };
        assert_eq!(client.get("s", "https://openlibrary.org/search.json?q=Mort&limit=5", &[], 1024), Ok((200, b"{}".to_vec())));
        assert_eq!(asked.join().unwrap(), "GET /openlibrary.org/search.json?q=Mort&limit=5 HTTP/1.1");
    }

    #[test]
    fn a_not_found_is_asked_once() {
        let server = serve(|_| (404, "{}"));
        let client = Client::new(Duration::from_secs(5), None);
        assert_eq!(get(&client, "s", Duration::ZERO, &QUICK, &server.url), Ok(404));
        assert_eq!(server.count(), 1);
        let gone = serve(|_| (410, "{}"));
        assert_eq!(get(&client, "s", Duration::ZERO, &QUICK, &gone.url), Ok(410));
        assert_eq!(gone.count(), 1);
    }

    #[test]
    fn a_busy_service_is_asked_again() {
        let server = serve(|n| if n < 3 { (503, "{}") } else { (200, "{}") });
        let client = Client::new(Duration::from_secs(5), None);
        assert_eq!(get(&client, "s", Duration::ZERO, &QUICK, &server.url), Ok(200));
        assert_eq!(server.count(), 3);
        // and given up after the tries allowed
        let always = serve(|_| (429, "{}"));
        assert_eq!(get(&client, "s", Duration::ZERO, &QUICK, &always.url), Ok(429));
        assert_eq!(always.count(), 3);
    }

    #[test]
    fn two_starts_on_one_service_keep_the_pause_apart() {
        let client = Arc::new(Client::<&'static str>::new(Duration::from_secs(5), None));
        let pause = Duration::from_millis(150);
        let began = Instant::now();
        let threads: Vec<_> = (0..3)
            .map(|_| {
                let client = client.clone();
                std::thread::spawn(move || {
                    assert!(client.turn("s", pause));
                    Instant::now()
                })
            })
            .collect();
        let mut starts: Vec<Instant> = threads.into_iter().map(|t| t.join().unwrap()).collect();
        starts.sort();
        // each one reserved a start one pause after the one before: the k-th cannot begin sooner
        for (k, start) in starts.iter().enumerate() {
            assert!(*start - began >= pause * k as u32, "start {k} after {:?}", *start - began);
        }
    }

    #[test]
    fn a_cancel_stops_the_pace() {
        let cancel = Arc::new(AtomicBool::new(false));
        let client = Client::<&'static str>::new(Duration::from_secs(5), Some(cancel.clone()));
        assert!(client.turn("s", Duration::from_secs(30)));
        cancel_in(&cancel, Duration::from_millis(100));
        let began = Instant::now();
        assert!(!client.turn("s", Duration::from_secs(30)));
        assert!(began.elapsed() < Duration::from_secs(1), "{:?}", began.elapsed());
    }

    #[test]
    fn a_cancel_stops_the_wait_before_another_try() {
        let server = serve(|_| (503, "{}"));
        let cancel = Arc::new(AtomicBool::new(false));
        let client = Client::new(Duration::from_secs(5), Some(cancel.clone()));
        let patient = Retry { status_wait: |_, _| Duration::from_secs(30), ..QUICK };
        cancel_in(&cancel, Duration::from_millis(100));
        let began = Instant::now();
        assert_eq!(get(&client, "s", Duration::ZERO, &patient, &server.url), Err(Failure::Stopped));
        assert!(began.elapsed() < Duration::from_secs(1), "{:?}", began.elapsed());
        assert_eq!(server.count(), 1);
    }

    #[test]
    fn a_service_waiting_holds_up_no_other() {
        let server = serve(|_| (200, "{}"));
        let cancel = Arc::new(AtomicBool::new(false));
        let client = Arc::new(Client::new(Duration::from_secs(5), Some(cancel.clone())));
        let slow = Duration::from_secs(30);
        assert_eq!(get(&client, "slow", slow, &QUICK, &server.url), Ok(200));
        // a second request to the slow service waits its turn, in a thread of its own
        let waiting = {
            let (client, url) = (client.clone(), server.url.clone());
            std::thread::spawn(move || get(&client, "slow", slow, &QUICK, &url))
        };
        sleep(Duration::from_millis(100));
        let began = Instant::now();
        assert_eq!(get(&client, "quick", Duration::ZERO, &QUICK, &server.url), Ok(200));
        assert!(began.elapsed() < Duration::from_secs(1), "{:?}", began.elapsed());
        cancel.store(true, Ordering::Relaxed);
        assert_eq!(waiting.join().unwrap(), Err(Failure::Stopped));
        assert_eq!(server.count(), 2);
    }
}
