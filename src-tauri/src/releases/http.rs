//! A small HTTP client shared by the sources: one request at a time per service,
//! with a minimum interval, and patience when a service asks us to slow down.

use crate::error::{AppError, AppResult};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Mutex;
use std::thread::sleep;
use std::time::{Duration, Instant};

pub const USER_AGENT: &str = concat!("Armarius/", env!("CARGO_PKG_VERSION"), " (https://armarius.app)");

pub struct Http {
    agent: ureq::Agent,
    last: Mutex<HashMap<&'static str, Instant>>,
}

pub enum Body<'a> {
    None,
    Json(&'a Value),
}

impl Http {
    pub fn new() -> Self {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(45)))
            .build()
            .into();
        Self { agent, last: Mutex::new(HashMap::new()) }
    }

    fn wait_turn(&self, service: &'static str, interval: Duration) {
        let mut last = self.last.lock().expect("http lock");
        if let Some(previous) = last.get(service) {
            let elapsed = previous.elapsed();
            if elapsed < interval {
                sleep(interval - elapsed);
            }
        }
        last.insert(service, Instant::now());
    }

    /// Sends a request and returns the JSON answer. Retries on "too many requests" and
    /// server errors; a 401 or 403 becomes the error code given in `auth_error`.
    #[allow(clippy::too_many_arguments)]
    pub fn json(
        &self,
        service: &'static str,
        interval: Duration,
        method: &str,
        url: &str,
        query: &[(&str, &str)],
        headers: &[(&str, &str)],
        body: Body,
        auth_error: &'static str,
    ) -> AppResult<Value> {
        self.send(service, interval, method, url, query, headers, body, auth_error, None, |response| {
            response.body_mut().read_json::<Value>().map_err(|e| AppError::new("source", format!("{service}: {e}")))
        })
    }

    /// GET of a page, as bytes (the caller knows its encoding), with the same patience as
    /// `json`, and as long as `timeout` for each try (a slow site's large pages). The address
    /// is sent as it is written: no query is added to it.
    pub fn bytes(&self, service: &'static str, interval: Duration, timeout: Duration, url: &str) -> AppResult<Vec<u8>> {
        self.send(service, interval, "GET", url, &[], &[], Body::None, "source", Some(timeout), |response| {
            response.body_mut().with_config().limit(16 << 20).read_to_vec().map_err(|e| AppError::new("source", format!("{service}: {e}")))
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
        let mut attempt = 0;
        loop {
            attempt += 1;
            self.wait_turn(service, interval);
            let result = match (method, &body) {
                ("POST", Body::Json(value)) => {
                    let mut request = self.agent.post(url).header("User-Agent", USER_AGENT);
                    for (k, v) in query {
                        request = request.query(*k, *v);
                    }
                    for (k, v) in headers {
                        request = request.header(*k, *v);
                    }
                    request.send_json(*value)
                }
                _ => {
                    let mut request = self.agent.get(url).header("User-Agent", USER_AGENT);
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
            let mut response = match result {
                Ok(response) => response,
                Err(e) if attempt < 3 => {
                    sleep(Duration::from_secs(3 * attempt));
                    let _ = e;
                    continue;
                }
                Err(e) => return Err(AppError::new("network", e)),
            };
            let status = response.status().as_u16();
            match status {
                200..=299 => return read(&mut response),
                401 | 403 => return Err(AppError::new(auth_error, format!("{service}: HTTP {status}"))),
                429 | 500..=599 if attempt < 4 => {
                    let wait = response
                        .headers()
                        .get("retry-after")
                        .and_then(|v| v.to_str().ok())
                        .and_then(|v| v.trim().parse::<u64>().ok())
                        .unwrap_or(5 * attempt)
                        .min(60);
                    sleep(Duration::from_secs(wait));
                }
                _ => return Err(AppError::new("source", format!("{service}: HTTP {status}"))),
            }
        }
    }
}

impl Default for Http {
    fn default() -> Self {
        Self::new()
    }
}
