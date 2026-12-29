//! The member's shelves at Hardcover, both ways (session RL4): asked for, compared with the
//! library, and told what is read here. Hardcover is a small server on this computer that keeps
//! its shelves as the published schema says it does; no account of anybody is asked anything.

use super::scratch;
use crate::error::AppError;
use crate::folder::card::{CARD_FORMAT, Card, Reading};
use crate::folder::readings::hardcover::{Told, look, send, to_send};
use crate::folder::readings::{By, Service, Status};
use crate::folder::{index, shelves};
use crate::net::testing::{Standing, searching_for, stand_in_for_searches_of};
use crate::releases::hardcover_shelf::Written;
use crate::releases::http::Http;
use serde_json::{Value, json};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

/// 2026-11-23, 10:30 UTC.
const NOW: i64 = 1_795_429_800;
/// The day the stand-in dates by itself.
const TODAY: &str = "2026-11-23";

/// What the stand-in keeps, and what it was asked to write.
#[derive(Default)]
struct Shelves {
    books: Vec<Value>,
    /// ISBN → the number of its book.
    editions: Vec<(String, i64)>,
    /// The writings asked for, in order: the mutation's name and its variables.
    written: Vec<(String, Value)>,
    /// The key has not this leave: "read" or "write". "dates": no reading is changed, for a fault of the site.
    refuses: Option<&'static str>,
    /// The books it refuses, by their number.
    broken: Vec<i64>,
    /// How many more writings are answered "too many requests".
    busy: usize,
    /// The writings, by their name, whose answer is lost once they are done: how many more times.
    lost: Vec<(&'static str, usize)>,
    /// The next page of the shelves is empty.
    cut: bool,
    /// How many answers more, of those that write, are cut in the middle.
    halved: usize,
    /// Nothing is answered any more once this writing was done, by its name.
    dies_after: Option<&'static str>,
    dead: bool,
    /// Raised by the first writing: the user presses "Stop" at that moment.
    stop: Arc<AtomicBool>,
    asked: usize,
    next: i64,
}

impl Shelves {
    fn number(&mut self) -> i64 {
        self.next += 1;
        1000 + self.next
    }

    /// What Hardcover does by itself when a book's status changes.
    fn turned(&mut self, at: usize, status: i64) {
        let id = self.number();
        self.books[at]["status_id"] = json!(status);
        let reads = self.books[at]["user_book_reads"].as_array_mut().unwrap();
        let open = reads.iter().position(|read| read["finished_at"].is_null());
        match (status, open) {
            (2, None) => reads.push(json!({ "id": id, "started_at": TODAY, "finished_at": null, "finished_at_precision": null })),
            (3, Some(open)) => reads[open]["finished_at"] = json!(TODAY),
            (3, None) => reads.push(json!({ "id": id, "started_at": null, "finished_at": TODAY, "finished_at_precision": 1 })),
            _ => {}
        }
    }

    fn answer(&mut self, query: &str, v: &Value) -> (u16, Value) {
        if self.dead {
            return (503, json!({ "error": "gone" }));
        }
        let answer = self.answered(query, v);
        if self.dies_after.is_some_and(|name| query.contains(&format!("{name}("))) {
            self.dead = true;
            return (502, json!({ "error": "gone" }));
        }
        if let Some((name, times)) = self.lost.iter_mut().find(|(name, times)| *times > 0 && query.contains(&format!("{name}("))) {
            *times -= 1;
            return (502, json!({ "error": format!("{name}: the answer was lost") }));
        }
        answer
    }

    fn answered(&mut self, query: &str, v: &Value) -> (u16, Value) {
        self.asked += 1;
        let writes = query.trim_start().starts_with("mutation");
        if self.refuses == Some("dates") {
            if query.contains("update_user_book_read(") {
                return (500, json!({ "error": "not done" }));
            }
        } else if self.refuses == Some("read") || (writes && self.refuses.is_some()) {
            return (403, json!({ "error": "insufficient_scope", "error_description": "This token has not the scope", "scope": "write:library" }));
        }
        if !writes {
            let data = if query.contains("me { id }") {
                json!({ "me": [{ "id": 7 }] })
            } else if query.contains("user_books_aggregate") {
                assert_eq!(v["me"], 7);
                json!({ "user_books_aggregate": { "aggregate": { "count": self.books.len() } } })
            } else if query.contains("user_books(") {
                assert_eq!(v["me"], 7);
                // (a page is never longer than two here, whatever is asked)
                let asked = |book: &&Value| v["book"].as_i64().map_or_else(|| book["id"].as_i64() > v["after"].as_i64(), |number| book["book_id"] == number);
                let page: Vec<Value> = if self.cut { vec![] } else { self.books.iter().filter(asked).take(2).cloned().collect() };
                json!({ "user_books": page })
            } else {
                let asked: Vec<&str> = v["isbns"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
                let found: Vec<Value> = self.editions.iter().filter(|(isbn, _)| asked.contains(&isbn.as_str())).map(|(isbn, book)| json!({ "isbn_13": isbn, "book_id": book })).collect();
                json!({ "editions": found })
            };
            return (200, json!({ "data": data }));
        }
        if self.busy > 0 {
            self.busy -= 1;
            return (429, json!({ "error": "Throttled" }));
        }
        let name = ["insert_user_book_read(", "update_user_book_read(", "insert_user_book(", "update_user_book("].into_iter().find(|name| query.contains(name)).unwrap().trim_end_matches('(');
        self.written.push((name.into(), v.clone()));
        self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        let done = |value: Value| (200, json!({ "data": { name: value } }));
        let entry = |shelves: &Shelves, id: &Value| shelves.books.iter().position(|book| book["id"] == *id).expect("an entry of the shelves");
        let read_at = |shelves: &Shelves| {
            let places = shelves.books.iter().enumerate();
            places
                .flat_map(|(at, book)| book["user_book_reads"].as_array().unwrap().iter().enumerate().map(move |(n, read)| (at, n, read["id"].clone())))
                .find(|(_, _, id)| *id == v["id"])
                .map(|(at, n, _)| (at, n))
                .expect("a reading of the shelves")
        };
        match name {
            "insert_user_book" => {
                let object = &v["object"];
                if self.broken.contains(&object["book_id"].as_i64().unwrap()) {
                    return done(json!({ "id": null, "error": "Something went wrong", "user_book": null }));
                }
                assert!(self.books.iter().all(|book| book["book_id"] != object["book_id"]), "put twice on the shelves");
                let id = self.number();
                self.books.push(json!({ "id": id, "book_id": object["book_id"], "status_id": null, "rating": object["rating"], "has_review": false, "user_book_reads": [], "edition": null, "book": { "title": "Put here", "contributions": [] } }));
                let at = self.books.len() - 1;
                self.turned(at, object["status_id"].as_i64().unwrap());
                done(json!({ "id": id, "error": null, "user_book": self.books[at] }))
            }
            "update_user_book" => {
                let at = entry(self, &v["id"]);
                if !v["object"]["rating"].is_null() {
                    self.books[at]["rating"] = v["object"]["rating"].clone();
                }
                if let Some(status) = v["object"]["status_id"].as_i64() {
                    self.turned(at, status);
                }
                done(json!({ "id": v["id"], "error": null, "user_book": self.books[at] }))
            }
            "insert_user_book_read" => {
                let (at, id) = (entry(self, &v["id"]), self.number());
                let read = &v["read"];
                self.books[at]["user_book_reads"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({ "id": id, "started_at": null, "finished_at": read["finished_at"], "finished_at_precision": read["finished_at_precision"] }));
                done(json!({ "id": id, "error": null }))
            }
            _ => {
                let (at, n) = read_at(self);
                for (key, value) in v["read"].as_object().unwrap() {
                    self.books[at]["user_book_reads"][n][key] = value.clone();
                }
                done(json!({ "id": v["id"], "error": null }))
            }
        }
    }
}

/// The stand-in, its address given to what is asked on this thread.
fn hardcover(place: &Place, shelves: Shelves) -> (Arc<Mutex<Shelves>>, Standing) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let at = format!("http://{}", listener.local_addr().unwrap());
    let kept = Arc::new(Mutex::new(shelves));
    let shelves = kept.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let (mut line, mut length, mut key) = (String::new(), 0, String::new());
            let _ = reader.read_line(&mut line);
            loop {
                let mut header = String::new();
                if reader.read_line(&mut header).is_err() || header.trim().is_empty() {
                    break;
                }
                let (name, value) = header.split_once(':').unwrap_or_default();
                match name.to_lowercase().as_str() {
                    "content-length" => length = value.trim().parse().unwrap(),
                    "authorization" => key = value.trim().to_string(),
                    _ => {}
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let (status, answer) = if !line.starts_with("POST /api.hardcover.app/v1/graphql ") || key != "Bearer the-key" {
                (401, json!({ "error": "Unable to verify token" }))
            } else {
                let asked: Value = serde_json::from_slice(&body).unwrap();
                shelves.lock().unwrap_or_else(std::sync::PoisonError::into_inner).answer(asked["query"].as_str().unwrap(), &asked["variables"])
            };
            let answer = answer.to_string();
            let half = {
                let mut shelves = shelves.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                let half = shelves.halved > 0 && String::from_utf8_lossy(&body).contains("mutation");
                shelves.halved -= usize::from(half);
                half
            };
            let said = if half { &answer[..answer.len() / 2] } else { answer.as_str() };
            let _ = write!(stream, "HTTP/1.1 {status} Answer\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{said}", answer.len());
        }
    });
    stand_in_for_searches_of(&place.data, &at);
    (kept, searching_for(&place.data))
}

struct Place {
    library: PathBuf,
    data: PathBuf,
}

/// A book here: its title, its ISBN, how far it is, its stars and the days it was finished.
type Here<'a> = (&'a str, &'a str, &'a str, Option<f64>, &'a [&'a str]);

impl Place {
    fn new(name: &str, books: &[Here]) -> Place {
        let root = scratch(name);
        let place = Place { library: root.join("library"), data: root.join("data") };
        crate::folder::ensure_marker(&place.library, 0).unwrap();
        for (title, isbn, how, rating, finished) in books {
            let dir = place.library.join("Terry Pratchett").join(title);
            fs::create_dir_all(&dir).unwrap();
            let mut card = Card { format: CARD_FORMAT, id: format!("card-{title}"), title: title.to_string(), authors: vec!["Terry Pratchett".into()], rating: *rating, ..Default::default() };
            if !isbn.is_empty() {
                card.identifiers.insert("isbn".into(), isbn.to_string());
            }
            match *how {
                "read" | "reading" => card.reading = Some(Reading { status: how.to_string(), ..Default::default() }),
                "aside" => card.aside = Some("2026-10-01T10:00:00Z".into()),
                _ => {}
            }
            card.finished = finished.iter().map(|day| day.to_string()).collect();
            card.write(&dir).unwrap();
        }
        index::scan(&place.library, &place.data, |_, _| {}).unwrap();
        let wanted: Vec<i64> = books.iter().filter(|book| book.2 == "to-read").map(|book| place.id(book.0)).collect();
        if !wanted.is_empty() {
            shelves::put(&place.library, &place.data, shelves::TO_READ, &wanted, true, NOW).unwrap();
        }
        place
    }

    fn id(&self, title: &str) -> i64 {
        index::by_card_id(&self.data, &format!("card-{title}")).unwrap().unwrap().id
    }

    fn to_send(&self) -> crate::folder::readings::hardcover::ToSend {
        to_send(&self.library, &self.data, &http(), "the-key", NOW, &|_, _| {}).unwrap()
    }
}

fn http() -> Http {
    Http::with_cancel(Arc::new(AtomicBool::new(false)))
}

fn once() -> Http {
    Http::once(Arc::new(AtomicBool::new(false)))
}

fn tell(place: &Place, written: &[(i64, Written)]) -> Result<Told, AppError> {
    send(&place.data, &once(), &AtomicBool::new(false), "the-key", &written.iter().map(|(_, one)| one.clone()).collect::<Vec<_>>(), NOW, &|_, _| {})
}

/// What became of books that were all written.
fn all(sent: usize) -> Told {
    Told { sent, ..Default::default() }
}

/// The readings of a book of the shelves there: begun, finished.
fn reads(kept: &Mutex<Shelves>, at: usize) -> Vec<(Option<String>, Option<String>)> {
    let day = |value: &Value| value.as_str().map(str::to_string);
    let shelves = kept.lock().unwrap();
    let mut reads: Vec<_> = shelves.books[at]["user_book_reads"].as_array().unwrap().iter().map(|read| (day(&read["started_at"]), day(&read["finished_at"]))).collect();
    reads.sort();
    reads
}

fn one(started: &str, finished: &str) -> (Option<String>, Option<String>) {
    let day = |day: &str| Some(day.to_string()).filter(|day| !day.is_empty());
    (day(started), day(finished))
}

/// A book of the shelves there. `days`: the readings, as the site writes them, with their precision.
fn there(id: i64, title: &str, edition: Value, status: i64, rating: Value, days: &[(Value, i64)]) -> Value {
    let reads: Vec<Value> =
        days.iter().enumerate().map(|(n, (day, precision))| json!({ "id": id * 10 + n as i64, "started_at": null, "finished_at": day, "finished_at_precision": precision })).collect();
    let by = json!([{ "contribution": null, "author": { "name": "Terry Pratchett" } }]);
    json!({ "id": id, "book_id": id + 100, "status_id": status, "rating": rating, "has_review": false, "user_book_reads": reads, "edition": edition, "book": { "title": title, "contributions": by } })
}

#[test]
fn the_shelves_there_are_compared_with_the_library() {
    let place = Place::new(
        "hardcover-look",
        &[
            ("Mort", "9780552131063", "", None, &[]),
            ("Le Huitième Sortilège", "", "", None, &[]),
            ("Sourcery", "", "", None, &[]),
            ("Eric", "", "", None, &[]),
            ("Pyramids", "", "read", Some(3.0), &[]),
            ("Jingo", "", "", None, &[]),
        ],
    );
    let mut reviewed =
        there(1, "Mort: a novel of Discworld", json!({ "title": "Mort", "isbn_13": "9780552131063", "isbn_10": null }), 3, json!("4.5"), &[(json!("2024-08-02"), 1), (json!("2019-01-01"), 3)]);
    reviewed["has_review"] = json!(true);
    let french = json!({ "title": "Le Huitième Sortilège", "isbn_13": "9782266071451", "isbn_10": null });
    let shelves = vec![
        reviewed,
        there(2, "The Light Fantastic", french, 2, json!(null), &[(json!(null), 1)]),
        there(3, "Sourcery", json!(null), 1, json!(null), &[]),
        there(4, "Eric", json!(null), 5, json!(null), &[]),
        there(5, "Pyramids", json!(null), 3, json!(5), &[]),
        there(6, "Jingo", json!(null), 6, json!(null), &[]),
        there(7, "Not here", json!(null), 3, json!(null), &[]),
    ];
    let (kept, _standing) = hardcover(&place, Shelves { books: shelves, ..Default::default() });
    let steps = Mutex::new(Vec::new());
    let look = look(&place.library, &place.data, &http(), "the-key", NOW, &|done, all| steps.lock().unwrap().push((done, all))).unwrap();
    assert_eq!((look.kind, look.lines, look.left.reviews, look.askable), (Service::Hardcover, 7, 1, 0));
    assert_eq!(steps.into_inner().unwrap(), [(0, 7), (2, 7), (4, 7), (6, 7)]);
    let of = |title: &str| look.found.iter().find(|found| found.id == place.id(title));
    let mort = of("Mort").unwrap();
    // a year alone is no day
    assert_eq!((mort.status, mort.rating, mort.finished.as_slice(), mort.by, mort.sure), (Some(Status::Read), Some(4.5), ["2024-08-02".to_string()].as_slice(), By::Isbn, true));
    assert_eq!(of("Le Huitième Sortilège").map(|found| (found.status, found.sure)), Some((Some(Status::Reading), true)));
    assert!(of("Sourcery").unwrap().to_read && of("Eric").unwrap().aside);
    // read and given stars here already; put out of sight there
    assert!(of("Pyramids").is_none() && of("Jingo").is_none());
    assert_eq!(look.missing.iter().map(|missing| missing.title.as_str()).collect::<Vec<_>>(), ["Not here"]);
    assert_eq!(kept.lock().unwrap().written, []);
}

#[test]
fn what_is_read_here_is_told_there_once() {
    let place = Place::new(
        "hardcover-send",
        &[
            ("Mort", "9780552131063", "read", Some(4.5), &["2015-03-01", "2024-08-02"]),
            ("Eric", "", "read", Some(2.0), &[]),
            ("Sourcery", "", "to-read", None, &[]),
            ("Jingo", "", "aside", None, &[]),
            ("Pyramids", "", "read", Some(3.0), &["2020-05-06"]),
            ("Hogfather", "9780552145428", "read", None, &[]),
            ("Unknown", "9780000000002", "reading", None, &[]),
            ("Stars alone", "", "", Some(4.0), &[]),
            ("Thud!", "", "reading", None, &[]),
        ],
    );
    let shelves = vec![
        there(2, "Eric", json!(null), 2, json!(4), &[(json!(null), 1)]),
        there(3, "Sourcery", json!(null), 3, json!(null), &[]),
        there(4, "Jingo", json!(null), 5, json!(null), &[]),
        there(5, "Pyramids", json!(null), 3, json!(null), &[(json!("2020-05-01"), 2)]),
        there(6, "Thud!", json!(null), 6, json!(null), &[]),
    ];
    let editions = vec![("9780552131063".to_string(), 50), ("9780552145428".to_string(), 60)];
    let (kept, _standing) = hardcover(&place, Shelves { books: shelves, editions, ..Default::default() });
    let found = place.to_send();
    assert_eq!(kept.lock().unwrap().written, [], "looking writes nothing");
    let said: Vec<_> = found.books.iter().map(|one| (one.title.as_str(), one.status, one.rating, one.finished.join(" "), one.there)).collect();
    // Sourcery is read there: it does not go back. Jingo is given up on both sides. The month there says Pyramids' day.
    let expected = [
        ("Eric", Some(Status::Read), None, String::new(), Some(Status::Reading)),
        ("Hogfather", Some(Status::Read), None, String::new(), None),
        ("Mort", Some(Status::Read), Some(4.5), "2015-03-01 2024-08-02".to_string(), None),
        ("Pyramids", None, Some(3.0), String::new(), Some(Status::Read)),
    ];
    let mut sorted = said.clone();
    sorted.sort_by_key(|one| one.0);
    assert_eq!(sorted, expected);
    assert_eq!((found.same, found.missing), (3, 1));

    assert_eq!(tell(&place, &found.written).unwrap(), all(4));
    let there_now = kept.lock().unwrap();
    let of = |book: i64| there_now.books.iter().find(|one| one["book_id"] == book).unwrap().clone();
    let days = |book: i64| of(book)["user_book_reads"].as_array().unwrap().iter().map(|read| read["finished_at"].as_str().unwrap_or("none").to_string()).collect::<Vec<_>>();
    // the day Hardcover puts by itself is replaced by ours, or by none
    let mut mort = days(50);
    mort.sort();
    assert_eq!((mort, of(50)["rating"].clone(), of(50)["status_id"].clone()), (vec!["2015-03-01".to_string(), "2024-08-02".into()], json!(4.5), json!(3)));
    assert_eq!((days(60), days(102)), (vec!["none".to_string()], vec!["none".to_string()]));
    // the stars given there stay
    assert_eq!((of(102)["rating"].clone(), of(105)["rating"].clone(), days(105)), (json!(4), json!(3.0), vec!["2020-05-01".to_string()]));
    drop(there_now);

    // a second look has nothing more to say
    let again = place.to_send();
    assert_eq!((again.books, again.missing), (vec![], 1));
}

#[test]
fn a_reading_without_its_day_gets_it() {
    let place = Place::new("hardcover-days", &[("Mort", "", "read", None, &["2020-05-06"]), ("Eric", "", "read", None, &["2021-02-03"])]);
    let shelves = vec![there(1, "Mort", json!(null), 1, json!(null), &[(json!("2020-05-06"), 1)]), there(2, "Eric", json!(null), 3, json!(null), &[(json!(null), 1)])];
    let (kept, _standing) = hardcover(&place, Shelves { books: shelves, ..Default::default() });
    let found = place.to_send();
    // (Mort is to be read again there, and what is known here is its first reading)
    assert_eq!(found.books.iter().map(|one| one.title.as_str()).collect::<Vec<_>>(), ["Eric"]);
    assert_eq!(tell(&place, &found.written).unwrap(), all(1));
    let there_now = kept.lock().unwrap();
    for (at, day) in [(0, "2020-05-06"), (1, "2021-02-03")] {
        let reads = there_now.books[at]["user_book_reads"].as_array().unwrap();
        assert_eq!(reads.iter().map(|read| read["finished_at"].as_str()).collect::<Vec<_>>(), [Some(day)]);
    }
}

#[test]
fn a_refusal_is_said_and_what_failed_is_proposed_again() {
    let books: Vec<Here> = vec![("Mort", "9780552131063", "read", None, &[]), ("Eric", "9780552145428", "read", None, &[])];
    let place = Place::new("hardcover-refused", &books);
    let editions = vec![("9780552131063".to_string(), 50), ("9780552145428".to_string(), 60)];
    let (kept, _standing) = hardcover(&place, Shelves { editions, refuses: Some("read"), ..Default::default() });
    let refused = to_send(&place.library, &place.data, &http(), "the-key", NOW, &|_, _| {}).unwrap_err();
    assert_eq!(refused.code, "hardcoverNoLeave");
    let unknown = to_send(&place.library, &place.data, &http(), "another", NOW, &|_, _| {}).unwrap_err();
    assert_eq!(unknown.code, "hardcoverToken");

    // the leave to read alone: seen, and not written; the second book is not tried (asked: whose key it is, the book as it is, the writing)
    kept.lock().unwrap().refuses = Some("write");
    let found = place.to_send();
    let asked = kept.lock().unwrap().asked;
    assert_eq!(tell(&place, &found.written).unwrap_err().code, "hardcoverNoLeave");
    assert_eq!(kept.lock().unwrap().asked, asked + 3);

    // one book refused, the other written; asked too much, it is sent again
    {
        let mut shelves = kept.lock().unwrap();
        (shelves.refuses, shelves.broken, shelves.busy) = (None, vec![50], 2);
    }
    assert_eq!(tell(&place, &found.written).unwrap(), Told { failed: 1, ..all(1) });
    let again = place.to_send();
    assert_eq!(again.books.iter().map(|one| one.title.as_str()).collect::<Vec<_>>(), ["Mort"]);

    // stopped before the first: nothing more is asked
    let asked = kept.lock().unwrap().asked;
    let told = send(&place.data, &once(), &AtomicBool::new(true), "the-key", &[again.written[0].1.clone()], NOW, &|_, _| {}).unwrap();
    assert_eq!((told, kept.lock().unwrap().asked), (Told { stopped: true, ..all(0) }, asked));
}

/// A reading there, as the site writes it.
fn reading(id: i64, started: Option<&str>, finished: Option<&str>) -> Value {
    json!({ "id": id, "started_at": started, "finished_at": finished, "finished_at_precision": finished.map(|_| 1) })
}

fn there_with(id: i64, title: &str, status: i64, reads: &[Value]) -> Value {
    let mut book = there(id, title, json!(null), status, json!(null), &[]);
    book["user_book_reads"] = json!(reads);
    book
}

#[test]
fn a_reading_under_way_there_keeps_what_is_its_own() {
    let place = Place::new(
        "hardcover-again",
        &[
            ("Mort", "", "read", None, &[]),
            ("Eric", "", "read", None, &["2015-03-01"]),
            ("Sourcery", "", "reading", None, &["2015-03-01"]),
            ("Pyramids", "", "read", None, &["2015-03-01"]),
            ("Jingo", "", "read", None, &["2026-11-02"]),
        ],
    );
    let shelves = vec![
        // read here, no day known: it is ended there, and its beginning stays
        there_with(1, "Mort", 2, &[reading(11, Some("2026-10-01"), None)]),
        // read once, and being read again there: nothing to say
        there_with(2, "Eric", 2, &[reading(21, None, Some("2015-03-01")), reading(22, Some("2026-10-01"), None)]),
        // being read on both sides: the old day is a reading of its own
        there_with(3, "Sourcery", 2, &[reading(31, Some("2026-11-01"), None)]),
        // the same, read here long before it was begun there
        there_with(4, "Pyramids", 2, &[reading(41, Some("2026-11-01"), None)]),
        // finished here since it was begun there
        there_with(5, "Jingo", 2, &[reading(51, Some("2026-10-01"), None)]),
    ];
    let (kept, _standing) = hardcover(&place, Shelves { books: shelves, ..Default::default() });
    let found = place.to_send();
    let mut said: Vec<_> = found.books.iter().map(|one| (one.title.as_str(), one.status, one.finished.join(" "))).collect();
    said.sort_by_key(|one| one.0);
    let expected =
        [("Jingo", Some(Status::Read), "2026-11-02".to_string()), ("Mort", Some(Status::Read), String::new()), ("Pyramids", None, "2015-03-01".into()), ("Sourcery", None, "2015-03-01".into())];
    assert_eq!(said, expected);
    assert_eq!(tell(&place, &found.written).unwrap(), all(4));
    assert_eq!(reads(&kept, 0), [one("2026-10-01", "")]);
    assert_eq!(reads(&kept, 1), [one("", "2015-03-01"), one("2026-10-01", "")]);
    for at in [2, 3] {
        assert_eq!(reads(&kept, at), [one("", "2015-03-01"), one("2026-11-01", "")]);
        assert_eq!(kept.lock().unwrap().books[at]["status_id"], 2);
    }
    assert_eq!(reads(&kept, 4), [one("2026-10-01", "2026-11-02")]);
    assert_eq!(place.to_send().books, []);
}

#[test]
fn a_book_is_never_left_as_finished_today() {
    let books: Vec<Here> = vec![("Mort", "9780552131063", "read", None, &["2015-03-01"]), ("Eric", "", "read", None, &[])];
    let place = Place::new("hardcover-lost", &books);
    let shelves = Shelves { books: vec![there(1, "Eric", json!(null), 1, json!(null), &[])], editions: vec![("9780552131063".to_string(), 50)], ..Default::default() };
    let (kept, _standing) = hardcover(&place, shelves);
    let found = place.to_send();
    // stopped while the first is being written: it is written to its end, and the second is not begun
    let stop = kept.lock().unwrap().stop.clone();
    let written: Vec<Written> = found.written.iter().map(|(_, one)| one.clone()).collect();
    let told = send(&place.data, &once(), &stop, "the-key", &written, NOW, &|_, _| {}).unwrap();
    assert_eq!(told, Told { stopped: true, ..all(1) });
    // the answers are lost, each after its writing was done: what is there is looked at, and the day put right
    kept.lock().unwrap().lost = vec![("insert_user_book", 1), ("update_user_book", 1), ("update_user_book_read", 2)];
    assert_eq!(tell(&place, &found.written[1..]).unwrap(), all(1));
    let all_reads: Vec<_> = (0..2).flat_map(|at| reads(&kept, at)).collect();
    assert_eq!(all_reads.len(), 2);
    assert!(all_reads.contains(&one("", "")) && all_reads.contains(&one("", "2015-03-01")), "{all_reads:?}");
    assert_eq!(place.to_send().books, []);
}

#[test]
fn a_day_that_could_not_be_put_right_is_named() {
    let place = Place::new("hardcover-dated", &[("Mort", "", "read", None, &[])]);
    let (kept, _standing) = hardcover(&place, Shelves { books: vec![there(1, "Mort", json!(null), 1, json!(null), &[])], ..Default::default() });
    let found = place.to_send();
    kept.lock().unwrap().lost = vec![("update_user_book_read", 9)];
    assert_eq!(tell(&place, &found.written).unwrap(), Told { failed: 1, dated: vec!["Mort".into()], ..all(0) });
}

#[test]
fn what_changed_there_since_it_was_shown_is_left_alone() {
    let place = Place::new("hardcover-since", &[("Mort", "", "read", None, &["2020-05-06"]), ("Eric", "9780552145428", "read", None, &[])]);
    let shelves = Shelves { books: vec![there(1, "Mort", json!(null), 1, json!(null), &[])], editions: vec![("9780552145428".to_string(), 60)], ..Default::default() };
    let (kept, _standing) = hardcover(&place, shelves);
    let found = place.to_send();
    let mut put = there_with(9, "Eric", 1, &[]);
    put["book_id"] = json!(60);
    {
        let mut shelves = kept.lock().unwrap();
        shelves.books[0]["user_book_reads"] = json!([reading(11, None, Some("2026-11-22"))]);
        shelves.books.push(put);
    }
    assert_eq!(tell(&place, &found.written).unwrap(), Told { failed: 2, ..all(0) });
    assert_eq!(kept.lock().unwrap().written, []);
    assert!(!place.data.join("hardcover-telling.json").exists(), "nothing was begun: nothing is noted");
    // shown on one account, sent with the key of another
    let mut other = found.written.clone();
    other[0].1.me = 8;
    assert_eq!(tell(&place, &other).unwrap_err().code, "source");
    assert_eq!(kept.lock().unwrap().written, []);
}

#[test]
fn shelves_read_in_part_are_not_taken_for_the_whole() {
    let place = Place::new("hardcover-part", &[("Mort", "", "read", None, &[])]);
    let (_kept, _standing) = hardcover(&place, Shelves { books: vec![there(1, "Mort", json!(null), 3, json!(null), &[])], cut: true, ..Default::default() });
    let error = to_send(&place.library, &place.data, &http(), "the-key", NOW, &|_, _| {}).unwrap_err();
    assert_eq!((error.code, error.detail.contains("0 books of 1")), ("source", true));
}

#[test]
fn a_sending_cut_in_the_middle_of_a_book_is_ended_at_the_next_look() {
    for (name, days, given) in [("hardcover-closed", &[][..], ""), ("hardcover-closed-day", &["2015-03-01"][..], "2015-03-01")] {
        let place = Place::new(name, &[("Mort", "", "read", None, days)]);
        let shelves = vec![there(1, "Mort", json!(null), 1, json!(null), &[])];
        let (kept, _standing) = hardcover(&place, Shelves { books: shelves, dies_after: Some("update_user_book"), ..Default::default() });
        let found = place.to_send();
        // Armarius closed there, or the network cut: Hardcover has put its day, and nothing more is heard
        let cut = tell(&place, &found.written).unwrap();
        assert_eq!((cut.sent, cut.dated.as_slice()), (0, ["Mort".to_string()].as_slice()));
        assert_eq!(reads(&kept, 0), [one("", TODAY)]);
        {
            let mut shelves = kept.lock().unwrap();
            (shelves.dies_after, shelves.dead) = (None, false);
        }
        // the shelves are read, by either way in: the day is put right first, and is not brought here
        let looked = look(&place.library, &place.data, &http(), "the-key", NOW, &|_, _| {}).unwrap();
        assert_eq!(looked.found, []);
        assert_eq!(reads(&kept, 0), [one("", given)]);
        assert_eq!(place.to_send().books, []);
        assert!(!place.data.join("hardcover-telling.json").exists());
    }
}

#[test]
fn a_day_that_is_still_not_right_is_not_brought_here() {
    let place = Place::new("hardcover-still", &[("Mort", "", "read", None, &[])]);
    let (kept, _standing) = hardcover(&place, Shelves { books: vec![there(1, "Mort", json!(null), 1, json!(null), &[])], refuses: Some("dates"), ..Default::default() });
    assert_eq!(tell(&place, &place.to_send().written).unwrap().dated, ["Mort"]);
    let looked = look(&place.library, &place.data, &once(), "the-key", NOW, &|_, _| {}).unwrap();
    assert_eq!((looked.found, looked.lines), (vec![], 0));
    let again = to_send(&place.library, &place.data, &once(), "the-key", NOW, &|_, _| {}).unwrap();
    assert_eq!((again.books, place.data.join("hardcover-telling.json").exists()), (vec![], true));
    // what the member notes there since is theirs
    assert_eq!(reads(&kept, 0), [one("", TODAY)]);
    kept.lock().unwrap().refuses = None;
    kept.lock().unwrap().books[0]["user_book_reads"] = json!([reading(99, Some("2026-11-01"), Some("2026-11-10"))]);
    assert_eq!(place.to_send().books, []);
    assert_eq!(reads(&kept, 0), [one("2026-11-01", "2026-11-10")]);
    assert!(!place.data.join("hardcover-telling.json").exists());
}

#[test]
fn an_answer_cut_in_the_middle_is_no_refusal() {
    let place = Place::new("hardcover-half", &[("Mort", "", "read", None, &[])]);
    let (kept, _standing) = hardcover(&place, Shelves { books: vec![there(1, "Mort", json!(null), 1, json!(null), &[])], halved: 2, ..Default::default() });
    assert_eq!(tell(&place, &place.to_send().written).unwrap(), all(1));
    assert_eq!((reads(&kept, 0), kept.lock().unwrap().halved), (vec![one("", "")], 0));
}

#[test]
fn a_book_without_a_title_is_on_the_shelves() {
    let place = Place::new("hardcover-untitled", &[("Mort", "9780552131063", "read", None, &[])]);
    let mut untitled = there(1, "Mort", json!(null), 3, json!(null), &[]);
    untitled["book"]["title"] = json!(null);
    let editions = vec![("9780552131063".to_string(), 101)];
    let (_kept, _standing) = hardcover(&place, Shelves { books: vec![untitled], editions, ..Default::default() });
    let found = place.to_send();
    assert_eq!((found.books, found.same), (vec![], 1));
}

#[test]
fn a_note_that_cannot_be_kept_or_read_stops_the_rest() {
    let place = Place::new("hardcover-note", &[("Mort", "", "read", None, &[])]);
    let (kept, _standing) = hardcover(&place, Shelves { books: vec![there(1, "Mort", json!(null), 1, json!(null), &[])], ..Default::default() });
    let found = place.to_send();
    fs::create_dir_all(place.data.join("hardcover-telling.json")).unwrap();
    assert!(tell(&place, &found.written).is_err());
    assert!(look(&place.library, &place.data, &http(), "the-key", NOW, &|_, _| {}).is_err());
    assert_eq!(kept.lock().unwrap().written, []);
}
