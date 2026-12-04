//! The network client of the sources (`releases::http`): what it does with an answer, and what it
//! tells of a failure. Asked of a small server on this computer, which answers what each test
//! says and notes what it was asked. How many times a failure is asked again, and how long it
//! waits, are left out: they are the client's own choice, and are to change.

use crate::releases::http::{Body, Http, USER_AGENT};
use serde_json::json;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::mpsc;
use std::time::Duration;

/// What the server was asked: the first line, the headers, the body.
struct Asked {
    line: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Asked {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

/// A server that answers every request with this status line and this body, and sends each
/// request it gets to the receiver. Its address.
fn server(status: &'static str, body: Vec<u8>) -> (String, mpsc::Receiver<Asked>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let (send, asked) = mpsc::channel();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            if reader.read_line(&mut line).is_err() {
                continue;
            }
            let mut headers = Vec::new();
            loop {
                let mut header = String::new();
                if reader.read_line(&mut header).is_err() || header.trim().is_empty() {
                    break;
                }
                if let Some((k, v)) = header.trim().split_once(':') {
                    headers.push((k.trim().to_string(), v.trim().to_string()));
                }
            }
            let length = headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("content-length")).and_then(|(_, v)| v.parse::<usize>().ok()).unwrap_or(0);
            let mut sent = vec![0; length];
            let _ = reader.read_exact(&mut sent);
            let _ = send.send(Asked { line: line.trim().to_string(), headers, body: sent });
            let head = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n", body.len());
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&body);
            let _ = stream.flush();
        }
    });
    (address, asked)
}

const NO_WAIT: Duration = Duration::ZERO;

fn get(http: &Http, url: &str, query: &[(&str, &str)]) -> crate::error::AppResult<serde_json::Value> {
    http.json("test", NO_WAIT, "GET", url, query, &[("Accept", "application/json")], Body::None, "testKeyRefused")
}

#[test]
fn an_answer_is_read_and_the_request_says_who_asks() {
    let (address, asked) = server("200 OK", br#"{"series":[{"name":"Lanterns","volumes":3}]}"#.to_vec());
    let answer = get(&Http::new(), &format!("{address}/search"), &[("q", "the salt roads & more")]).unwrap();
    assert_eq!(answer, json!({ "series": [{ "name": "Lanterns", "volumes": 3 }] }));
    let request = asked.recv_timeout(Duration::from_secs(10)).unwrap();
    // the words asked reach the service as they were typed, whatever they hold
    assert!(request.line.starts_with("GET /search?q=the"), "{}", request.line);
    assert!(request.line.contains("%26"), "the & is not taken for the start of another field: {}", request.line);
    assert_eq!(request.header("user-agent"), Some(USER_AGENT));
    assert_eq!(request.header("accept"), Some("application/json"));
}

#[test]
fn a_question_sent_as_json_reaches_the_service_whole() {
    // (Hardcover is asked that way)
    let (address, asked) = server("200 OK", br#"{"data":{"me":[{"username":"reader"}]}}"#.to_vec());
    let question = json!({ "query": "query { me { username } }", "variables": { "title": "Mort — « a novel »" } });
    let answer = Http::new().json("test", NO_WAIT, "POST", &address, &[], &[("authorization", "Bearer key")], Body::Json(&question), "testKeyRefused").unwrap();
    assert_eq!(answer["data"]["me"][0]["username"], "reader");
    let request = asked.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(request.line.starts_with("POST "));
    assert_eq!(request.header("authorization"), Some("Bearer key"));
    assert_eq!(serde_json::from_slice::<serde_json::Value>(&request.body).unwrap(), question);
}

#[test]
fn a_key_refused_is_told_as_the_caller_named_it() {
    // the window says "your key was refused" and opens Settings on that code
    for status in ["401 Unauthorized", "403 Forbidden"] {
        let (address, _asked) = server(status, b"{}".to_vec());
        let error = get(&Http::new(), &address, &[]).unwrap_err();
        assert_eq!(error.code, "testKeyRefused", "{status}");
        assert!(error.detail.contains("test") && error.detail.contains(&status[..3]), "{}", error.detail);
    }
}

#[test]
fn a_page_not_found_is_told_with_the_service_that_said_it() {
    let (address, _asked) = server("404 Not Found", b"{}".to_vec());
    let error = get(&Http::new(), &address, &[]).unwrap_err();
    assert_eq!(error.code, "source");
    assert_eq!(error.detail, "test: HTTP 404");
}

#[test]
fn an_answer_that_is_not_what_was_asked_is_told() {
    // a service down for maintenance answers a page instead of its data
    let (address, _asked) = server("200 OK", b"<html><body>Back soon</body></html>".to_vec());
    let error = get(&Http::new(), &address, &[]).unwrap_err();
    assert_eq!(error.code, "source");
    assert!(error.detail.starts_with("test: "), "{}", error.detail);
}

#[test]
fn a_page_is_read_as_its_bytes_and_one_too_large_is_refused() {
    let page = "<html><body>Pages of ISFDB are Latin-1: \u{e9}</body></html>".as_bytes().to_vec();
    let (address, _asked) = server("200 OK", page.clone());
    assert_eq!(Http::new().bytes("test", NO_WAIT, Duration::from_secs(20), &address).unwrap(), page);
    // a page of more than 16 MB is not read into memory whole
    let (address, _asked) = server("200 OK", vec![b' '; (16 << 20) + 1]);
    let error = Http::new().bytes("test", NO_WAIT, Duration::from_secs(20), &address).unwrap_err();
    assert_eq!(error.code, "source");
}
