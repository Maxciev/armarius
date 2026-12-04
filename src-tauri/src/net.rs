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

use std::collections::HashMap;
use std::hash::Hash;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant};

pub const USER_AGENT: &str = concat!("Armarius/", env!("CARGO_PKG_VERSION"), " (https://armarius.app)");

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

/// A client: one agent, one pace per service (`K` names the services), an optional cancel flag.
pub struct Client<K> {
    agent: ureq::Agent,
    /// The start reserved last for each service.
    starts: Mutex<HashMap<K, Instant>>,
    cancel: Option<Arc<AtomicBool>>,
}

impl<K: Eq + Hash + Copy> Client<K> {
    /// A client whose requests give up after `timeout`. Statuses are answers, not errors.
    pub fn new(timeout: Duration, cancel: Option<Arc<AtomicBool>>) -> Self {
        let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).timeout_global(Some(timeout)).build().into();
        Client { agent, starts: Mutex::new(HashMap::new()), cancel }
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
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};
    use std::time::Instant;

    pub struct Server {
        pub url: String,
        pub hits: Arc<Mutex<Vec<Instant>>>,
    }

    impl Server {
        pub fn count(&self) -> usize {
            self.hits.lock().unwrap().len()
        }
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

    fn get(client: &Client<&'static str>, service: &'static str, pause: Duration, retry: &Retry, url: &str) -> Result<u16, Failure<String>> {
        client.ask(service, pause, retry, |agent| agent.get(url).call().map(Reply::of).map_err(|e| e.to_string())).map(|reply| reply.status)
    }

    fn cancel_in(flag: &Arc<AtomicBool>, after: Duration) {
        let flag = flag.clone();
        std::thread::spawn(move || {
            sleep(after);
            flag.store(true, Ordering::Relaxed);
        });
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
