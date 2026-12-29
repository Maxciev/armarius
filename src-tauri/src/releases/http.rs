//! A small HTTP client shared by the sources: one request at a time per service,
//! with a minimum interval, and patience when a service asks us to slow down.
//!
//! It is a face of `crate::net`, which does the asking; here are its errors and its patience.

use crate::error::{AppError, AppResult};
use crate::net::{Client, Failure, Reply, Retry};
use serde_json::Value;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

pub use crate::net::USER_AGENT;

/// Three tries when the network fails, a few seconds apart; four when a service is busy, as
/// long apart as it asks (a minute at most).
const RETRY: Retry = Retry {
    after_error: 3,
    after_status: 4,
    error_wait: |attempt| Duration::from_secs(3 * u64::from(attempt)),
    status_wait: |attempt, retry_after| Duration::from_secs(retry_after.unwrap_or(5 * u64::from(attempt)).min(60)),
};

/// The most an answer in JSON may weigh (the largest, a list of a series' books, is some hundreds
/// of kilobytes).
const ANSWER_BYTES: u64 = 16 << 20;
/// The most a page of a catalogue may weigh.
const PAGE_BYTES: u64 = 16 << 20;

pub struct Http {
    client: Client<&'static str>,
    retry: Retry,
}

pub enum Body<'a> {
    None,
    Json(&'a Value),
}

impl Http {
    pub fn new() -> Self {
        Self { client: Client::new(Duration::from_secs(45), None), retry: RETRY }
    }

    /// A client that stops when `cancel` is set: its waits end at once and its requests answer
    /// the error code "cancelled".
    pub fn with_cancel(cancel: Arc<AtomicBool>) -> Self {
        Self { client: Client::new(Duration::from_secs(45), Some(cancel)), retry: RETRY }
    }

    /// The same, for requests that write: each is sent once, whatever comes back.
    pub fn once(cancel: Arc<AtomicBool>) -> Self {
        Self { retry: Retry::ONCE, ..Self::with_cancel(cancel) }
    }

    /// Waits `length`, or less when it is cancelled. False when it was.
    pub fn wait(&self, length: Duration) -> bool {
        self.client.wait(length)
    }

    /// Its cancel flag, for a file it does not bring itself.
    pub fn cancel_flag(&self) -> Arc<AtomicBool> {
        self.client.cancel_flag()
    }

    pub fn cancelled(&self) -> bool {
        self.client.cancelled()
    }

    /// Sends a request and returns the JSON answer. Retries on "too many requests" and
    /// server errors; a 401 or 403 becomes the error code given in `auth_error`.
    #[allow(clippy::too_many_arguments)]
    pub fn json(&self, service: &'static str, interval: Duration, method: &str, url: &str, query: &[(&str, &str)], headers: &[(&str, &str)], body: Body, auth_error: &'static str) -> AppResult<Value> {
        self.send(service, interval, method, url, query, headers, body, auth_error, None, |response| {
            crate::net::read_json::<Value>(response, ANSWER_BYTES).map_err(|e| AppError::new("source", format!("{service}: {e}")))
        })
    }

    /// GET of a page, as bytes (the caller knows its encoding), with the same patience as
    /// `json`, and as long as `timeout` for each try (a slow site's large pages). The address
    /// is sent as it is written: no query is added to it.
    pub fn bytes(&self, service: &'static str, interval: Duration, timeout: Duration, url: &str) -> AppResult<Vec<u8>> {
        self.send(service, interval, "GET", url, &[], &[], Body::None, "source", Some(timeout), |response| {
            crate::net::read_body(response, PAGE_BYTES).map_err(|e| AppError::new("source", format!("{service}: {e}")))
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn send<T>(
        &self,
        service: &'static str,
        interval: Duration,
        method: &str,
        url: &str,
        query: &[(&str, &str)],
        headers: &[(&str, &str)],
        body: Body,
        auth_error: &'static str,
        timeout: Option<Duration>,
        read: impl Fn(&mut ureq::http::Response<ureq::Body>) -> AppResult<T>,
    ) -> AppResult<T> {
        let asked = self.client.ask(service, interval, &self.retry, |agent| {
            let result = match (method, &body) {
                ("POST", Body::Json(value)) => {
                    let mut request = agent.post(url).header("User-Agent", USER_AGENT);
                    for (k, v) in query {
                        request = request.query(*k, *v);
                    }
                    for (k, v) in headers {
                        request = request.header(*k, *v);
                    }
                    request.send_json(*value)
                }
                _ => {
                    let mut request = agent.get(url).header("User-Agent", USER_AGENT);
                    for (k, v) in query {
                        request = request.query(*k, *v);
                    }
                    for (k, v) in headers {
                        request = request.header(*k, *v);
                    }
                    if let Some(timeout) = timeout {
                        request = request.config().timeout_global(Some(timeout)).build();
                    }
                    request.call()
                }
            };
            result.map(Reply::of)
        });
        let mut response = match asked {
            Ok(reply) => reply.body,
            Err(Failure::Stopped) => return Err(AppError::new("cancelled", "")),
            Err(Failure::Failed(e)) => return Err(AppError::new("network", e)),
        };
        let status = response.status().as_u16();
        match status {
            200..=299 => read(&mut response),
            401 | 403 => Err(AppError::new(auth_error, format!("{service}: HTTP {status}"))),
            _ => Err(AppError::new("source", format!("{service}: HTTP {status}"))),
        }
    }
}

impl Default for Http {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::testing::serve;
    use std::sync::atomic::Ordering;
    use std::time::Instant;

    fn quick(cancel: Option<Arc<AtomicBool>>) -> Http {
        let mut http = match cancel {
            Some(cancel) => Http::with_cancel(cancel),
            None => Http::new(),
        };
        http.retry = Retry { error_wait: |_| Duration::from_millis(10), status_wait: |_, _| Duration::from_millis(10), ..RETRY };
        http
    }

    fn get(http: &Http, url: &str) -> AppResult<Value> {
        http.json("test", Duration::ZERO, "GET", url, &[], &[], Body::None, "testAuth")
    }

    #[test]
    fn a_not_found_is_asked_once() {
        let server = serve(|_| (404, "{}"));
        let error = get(&quick(None), &server.url).unwrap_err();
        assert_eq!((error.code, error.detail.as_str()), ("source", "test: HTTP 404"));
        assert_eq!(server.count(), 1);
    }

    #[test]
    fn a_refused_key_is_asked_once() {
        let server = serve(|_| (401, "{}"));
        assert_eq!(get(&quick(None), &server.url).unwrap_err().code, "testAuth");
        assert_eq!(server.count(), 1);
    }

    #[test]
    fn a_busy_service_is_asked_again() {
        let server = serve(|n| if n < 3 { (503, "{}") } else { (200, r#"{"found": true}"#) });
        assert_eq!(get(&quick(None), &server.url).unwrap(), serde_json::json!({ "found": true }));
        assert_eq!(server.count(), 3);
        // four tries in all, then the service's error
        let always = serve(|_| (503, "{}"));
        assert_eq!(get(&quick(None), &always.url).unwrap_err().code, "source");
        assert_eq!(always.count(), 4);
    }

    #[test]
    fn a_cancel_stops_the_wait_before_another_try() {
        let server = serve(|_| (503, "{}"));
        let cancel = Arc::new(AtomicBool::new(false));
        // the real patience: five seconds before the second try
        let http = Http::with_cancel(cancel.clone());
        let flag = cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            flag.store(true, Ordering::Relaxed);
        });
        let began = Instant::now();
        assert_eq!(get(&http, &server.url).unwrap_err().code, "cancelled");
        assert!(began.elapsed() < Duration::from_secs(1), "{:?}", began.elapsed());
        assert_eq!(server.count(), 1);
    }
}
