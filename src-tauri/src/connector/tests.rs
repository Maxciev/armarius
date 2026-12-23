//! The connector through its door, as an assistant meets it: a client of the tests' own that writes
//! the protocol's messages itself, in both its revisions, on a made-up library; then the relay
//! started as a program, with an Armarius of the tests' at the other end.

use super::door::{Knocked, Name, knock};
use super::{Call, Connector, Told, relay, tools};
use crate::folder::card::{BookFile, CARD_FORMAT, Card, SeriesRef};
use crate::settings::{ConnectorAreas, ConnectorSettings};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt};

fn everything_on() -> ConnectorSettings {
    ConnectorSettings { on: true, areas: ConnectorAreas { library: true, first_lines: true, organize: true, themes: true, layout: true } }
}

/// A library of the tests' own in a temporary folder, removed at the end.
struct Made {
    root: PathBuf,
    library: PathBuf,
    data: PathBuf,
}

impl Drop for Made {
    fn drop(&mut self) {
        crate::folder::index::close(&self.data);
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// Sixty books: a saga of three series, in English and in French, one of them with a file whose
/// text is read, one with a number missing.
fn made(name: &str) -> Made {
    let root = std::env::temp_dir().join(format!("armarius-connector-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (library, data) = (root.join("library"), root.join("data"));
    crate::folder::ensure_marker(&library, 0).unwrap();
    for n in 0..60 {
        let dir = library.join("Ada Lune").join(format!("Lantern {n}"));
        std::fs::create_dir_all(&dir).unwrap();
        let mut card = Card {
            format: CARD_FORMAT,
            id: format!("card-{n:02}"),
            title: format!("Lantern {n}"),
            authors: vec!["Ada Lune".into()],
            series: Some(SeriesRef { name: format!("The Lanterns {}", n % 3), index: (n != 0).then_some(f64::from(n)) }),
            cycle: Some(SeriesRef { name: "The Estuary".into(), index: Some(f64::from(n) + 0.5) }),
            tags: vec!["Fantasy".into(), format!("Tag {}", n % 2)],
            languages: vec![if n % 4 == 0 { "fra" } else { "eng" }.into()],
            published: Some(format!("19{:02}-01-01", n + 20)),
            description: Some(format!("<p>The keeper of lantern {n}.</p>")),
            organized: (n < 10).then(|| "2026-12-01T00:00:00Z".into()),
            ..Default::default()
        };
        if n == 7 {
            let lines: String = (1..=60).map(|line| format!("Line {line} of the keeper and the lantern of the estuary\n\n")).collect();
            let text = format!("LANTERN SEVEN\n\nAda Lune\n\nCopyright 1927 Ada Lune\n\nISBN 978-0-306-40615-7\n\n{lines}");
            std::fs::write(dir.join("Lantern 7.txt"), &text).unwrap();
            card.files.push(BookFile { name: "Lantern 7.txt".into(), format: "TXT".into(), size: text.len() as u64, sha256: Some("c0ffee".into()), converted: None });
        }
        card.write(&dir).unwrap();
    }
    std::fs::create_dir_all(&data).unwrap();
    let config = crate::library::Config { calibre_library: String::new(), imported_at: 0, library_folder: Some(library.to_string_lossy().into_owned()) };
    crate::library::write_config(&data, &config).unwrap();
    crate::folder::index::scan(&library, &data, |_, _| {}).unwrap();
    crate::folder::index::wait_for_thumbs(&data);
    Made { root, library, data }
}

/// A connector on this data folder, and what it told the window; the window stood in for by
/// `Window`, which answers at once.
fn connector(data: &Path) -> (Arc<Connector>, Arc<Mutex<Vec<Told>>>) {
    let told = Arc::new(Mutex::new(Vec::new()));
    let heard = told.clone();
    let connector = Arc::new_cyclic(|me: &std::sync::Weak<Connector>| {
        let (me, window) = (me.clone(), Mutex::new(Window::default()));
        Connector::new(data, move |what| {
            if let (Told::Ask { id, kind, payload }, Some(connector)) = (&what, me.upgrade()) {
                let answer = window.lock().unwrap().answers(kind, payload);
                let id = *id;
                // (as the window's: another thread than the one that asks)
                std::thread::spawn(move || connector.answer(id, answer));
            }
            heard.lock().unwrap().push(what);
        })
    });
    (connector, told)
}

/// The window's side of the themes (`src/themeTools.ts`), in small: a theme holds when its ink is
/// far from its ground.
#[derive(Default)]
struct Window {
    tried: Option<String>,
    kept: Vec<String>,
    turn: u64,
}

impl Window {
    fn answers(&mut self, kind: &str, payload: &Value) -> Value {
        let no_trial = json!({ "error": { "code": "connectorNoTrial", "detail": "it was dropped" } });
        let ok = |value: Value| json!({ "ok": value });
        match kind {
            "themeFormat" => ok(json!({ "schema": { "type": "object" }, "rules": ["Contrast"], "examples": [] })),
            "themesList" => {
                let mut themes = vec![json!({ "id": "light", "name": "Light", "kept": false })];
                themes.extend(self.kept.iter().map(|name| json!({ "id": format!("custom:{name}"), "name": format!("{name}\u{202E}"), "kept": true })));
                ok(json!({ "themes": themes, "worn": "light" }))
            }
            "themeTry" if payload["file"]["colors"]["ink"] == "#ffffff" => {
                self.tried = payload["file"]["name"].as_str().map(String::from);
                self.turn += 1;
                ok(json!({ "ok": true, "problems": [], "dropped": [], "moved": [] }))
            }
            "themeTry" => ok(json!({ "ok": false, "problems": [{ "kind": "contrast", "key": "colors.ink", "on": "colors.bg", "wanted": 7, "got": 5.2 }], "dropped": [], "moved": [] })),
            "themeKeep" => match self.tried.take() {
                Some(name) => {
                    let name = payload["name"].as_str().map_or(name, String::from);
                    self.kept.push(name.clone());
                    ok(json!({ "id": format!("custom:{name}"), "name": name }))
                }
                None => no_trial,
            },
            "themeDrop" => ok(json!({ "dropped": self.tried.take().is_some() })),
            "picture" if self.tried.is_some() => ok(json!({ "turn": self.turn, "zoom": 1.25 })),
            "picture" => no_trial,
            "pictured" => ok(json!({ "whole": self.tried.is_some() && payload["turn"] == self.turn })),
            _ => json!({ "error": { "code": "connectorUnknownKind", "detail": kind } }),
        }
    }
}

fn a_theme(name: &str, ink: &str) -> Value {
    json!({ "armariusTheme": 1, "name": name, "colors": { "bg": "#000000", "ink": ink } })
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Revision {
    /// Opens with `initialize`.
    Of2025,
    /// Says its version in each request.
    Of2026,
}

const BOTH: [Revision; 2] = [Revision::Of2025, Revision::Of2026];

/// An assistant of the tests' own.
struct Assistant {
    runtime: tokio::runtime::Runtime,
    lines: tokio::io::Lines<tokio::io::BufReader<tokio::io::ReadHalf<Knocked>>>,
    write: tokio::io::WriteHalf<Knocked>,
    revision: Revision,
    asked: u64,
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap()
}

/// A request, as this revision writes it.
fn request(revision: Revision, id: u64, method: &str, mut params: Value) -> Value {
    if revision == Revision::Of2026 {
        params["_meta"] = json!({
            "io.modelcontextprotocol/protocolVersion": "2026-07-28",
            "io.modelcontextprotocol/clientInfo": { "name": "tester", "title": "The tests' assistant", "version": "1.2" },
            "io.modelcontextprotocol/clientCapabilities": {},
        });
    }
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
}

fn hello() -> Value {
    json!({ "protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": { "name": "tester", "title": "The tests' assistant", "version": "1.2" } })
}

impl Assistant {
    fn at(data: &Path, revision: Revision) -> Assistant {
        let runtime = runtime();
        let door = runtime.block_on(knock(&Name::of(data))).unwrap();
        let (read, write) = tokio::io::split(door);
        let mut assistant = Assistant { runtime, lines: tokio::io::BufReader::new(read).lines(), write, revision, asked: 0 };
        if revision == Revision::Of2025 {
            let answer = assistant.ask("initialize", hello());
            assert_eq!((&answer["result"]["protocolVersion"], &answer["result"]["serverInfo"]["name"]), (&json!("2025-11-25"), &json!("armarius")));
            assistant.write(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
        }
        assistant
    }

    fn write(&mut self, message: &Value) {
        self.runtime.block_on(self.write.write_all(format!("{message}\n").as_bytes())).unwrap();
    }

    /// The next message; None once the door is closed.
    fn read(&mut self) -> Option<Value> {
        let line = self.runtime.block_on(async { tokio::time::timeout(Duration::from_secs(30), self.lines.next_line()).await }).expect("an answer in time");
        line.ok().flatten().map(|line| serde_json::from_str(&line).unwrap())
    }

    fn ask(&mut self, method: &str, params: Value) -> Value {
        self.asked += 1;
        self.write(&request(self.revision, self.asked, method, params));
        let answer = self.read().expect("the door is open");
        assert_eq!(answer["id"], self.asked, "{answer}");
        answer
    }

    /// What a tool answers: its value, or the error it says.
    fn call(&mut self, tool: &str, arguments: Value) -> Result<Value, Value> {
        let answer = self.ask("tools/call", json!({ "name": tool, "arguments": arguments }));
        let result = &answer["result"];
        let value = result["structuredContent"].clone();
        // the same as text, and of a size an assistant can take
        let text = result["content"][0]["text"].as_str().unwrap_or_else(|| panic!("{answer}"));
        assert_eq!(serde_json::from_str::<Value>(text).unwrap(), value);
        assert!(text.chars().count() <= tools::LONGEST_ANSWER);
        if result["isError"] == true { Err(value) } else { Ok(value) }
    }

    fn refusal(&mut self, tool: &str, arguments: Value) -> (String, String) {
        let error = self.call(tool, arguments).unwrap_err();
        assert!(error["message"].as_str().is_some_and(|message| !message.is_empty()), "{error}");
        (error["code"].as_str().unwrap().into(), error["detail"].as_str().unwrap().into())
    }
}

/// Each tool, with arguments it answers.
fn each_tool() -> [(&'static str, Value); 9] {
    [
        ("library_overview", json!({})),
        ("books_find", json!({ "text": "lantern" })),
        ("book_get", json!({ "book": "card-07" })),
        ("book_first_lines", json!({ "book": "card-07" })),
        ("theme_format", json!({})),
        ("themes_list", json!({})),
        ("theme_try", json!({ "file": a_theme("Tried", "#ffffff") })),
        ("theme_keep", json!({ "name": "Kept" })),
        ("theme_drop", json!({})),
    ]
}

#[test]
fn each_tool_answers_in_both_revisions() {
    let made = made("tools");
    let (connector, _) = connector(&made.data);
    connector.follow(&everything_on());
    assert_eq!(each_tool().map(|(name, _)| name).to_vec(), tools::all().map(|tool| tool.name).collect::<Vec<_>>());
    for revision in BOTH {
        let mut assistant = Assistant::at(&made.data, revision);
        if revision == Revision::Of2026 {
            let discovered = &assistant.ask("server/discover", json!({}))["result"];
            assert!(discovered["supportedVersions"].as_array().unwrap().contains(&json!("2026-07-28")) && discovered["capabilities"]["tools"].is_object(), "{discovered}");
            assert!(discovered["instructions"].as_str().unwrap().contains("books_find"));
        }
        let listed = &assistant.ask("tools/list", json!({}))["result"];
        assert_eq!(listed["tools"].as_array().unwrap().len(), each_tool().len());
        // (what each revision asks of a list)
        let new = revision == Revision::Of2026;
        assert_eq!((listed["resultType"] == "complete", listed["ttlMs"].is_u64()), (new, new), "{listed}");
        for tool in listed["tools"].as_array().unwrap() {
            assert!(tool["title"].is_string() && tool["description"].is_string() && tool["inputSchema"]["type"] == "object", "{tool}");
            let wears = ["theme_try", "theme_keep", "theme_drop"].iter().any(|name| tool["name"] == *name);
            assert_eq!((&tool["annotations"]["readOnlyHint"], &tool["annotations"]["destructiveHint"]), (&json!(!wears), &json!(false)), "{tool}");
        }

        let overview = assistant.call("library_overview", json!({})).unwrap();
        assert_eq!(overview, json!({ "books": 60, "notOrganized": 50, "series": 3, "authors": 1, "languages": [["en", 45], ["fr", 15]], "formats": [["TXT", 1]] }));

        // a saga, in its order
        let found = assistant.call("books_find", json!({ "cycle": "The Estuary", "language": "fr", "organized": false })).unwrap();
        assert_eq!((&found["total"], found["books"].as_array().unwrap().len(), &found["next"]), (&json!(12), 12, &Value::Null));
        assert_eq!(
            found["books"][0],
            json!({
                "id": "card-12", "title": "Lantern 12", "authors": ["Ada Lune"], "series": "The Lanterns 0", "index": 12.0, "cycle": "The Estuary", "cycleIndex": 12.5,
                "published": "1932-01-01", "languages": ["fra"], "tags": ["Fantasy", "Tag 0"], "organized": false,
            })
        );
        // a number the card does not have is not made up
        let first = assistant.call("books_find", json!({ "text": "\"Lantern 0\"" })).unwrap();
        assert_eq!((&first["books"][0]["id"], &first["books"][0]["index"]), (&json!("card-00"), &Value::Null), "{first}");
        for (filter, books) in [
            (json!({ "series": "The Lanterns 1" }), 20),
            (json!({ "author": "ada lune", "tag": "Tag 1" }), 30),
            (json!({ "language": "eng" }), 45),
            (json!({ "series": null, "text": "nothing of the kind" }), 0),
        ] {
            assert_eq!(assistant.call("books_find", filter.clone()).unwrap()["total"], books, "{filter}");
        }

        let card = assistant.call("book_get", json!({ "book": "card-07" })).unwrap();
        assert_eq!(
            (&card["description"], &card["cycle"]["index"], &card["files"]),
            (&json!("The keeper of lantern 7."), &json!(7.5), &json!([{ "name": "Lantern 7.txt", "format": "TXT", "size": card["files"][0]["size"] }]))
        );

        let read = assistant.call("book_first_lines", json!({ "book": "card-07" })).unwrap();
        let lines = read["lines"].as_array().unwrap();
        assert_eq!((lines.len(), &lines[0], &lines[39]), (40, &json!("LANTERN SEVEN"), &json!("Line 36 of the keeper and the lantern of the estuary")));
        assert_eq!((&read["isbns"], &read["languages"]), (&json!(["9780306406157"]), &json!(["en"])));
        // a book without a file whose text is read
        let bare = assistant.call("book_first_lines", json!({ "book": "card-08" })).unwrap();
        assert!(bare["lines"].as_array().unwrap().is_empty() && bare["note"].is_string(), "{bare}");

        // nothing of the computer's folders in all this
        for (tool, arguments) in each_tool() {
            let said = assistant.call(tool, arguments).unwrap().to_string();
            assert!(!said.contains("c0ffee") && !said.contains("armarius-connector-"), "{said}");
        }

        // what is wrong is said so that it can be put right
        assert_eq!(assistant.refusal("book_get", json!({ "book": "7" })), ("bookNotInLibrary".into(), "".into()));
        for (tool, wrong, says) in [
            ("book_get", json!({}), "`book` is missing"),
            ("books_find", json!({ "title": "x" }), "`title` is not an argument"),
            ("books_find", json!({ "organized": "yes" }), "`organized` is true or false"),
            ("books_find", json!({ "cursor": "7" }), "`cursor` is not one"),
        ] {
            let (code, detail) = assistant.refusal(tool, wrong);
            assert!(code == "connectorBadArgument" && detail.contains(says), "{detail}");
        }
        assert_eq!(assistant.ask("tools/call", json!({ "name": "book_edit", "arguments": {} }))["error"]["code"], -32602);
    }
}

#[test]
fn a_list_is_read_to_its_end_by_its_cursor() {
    let made = made("cursor");
    let (connector, _) = connector(&made.data);
    connector.follow(&everything_on());
    let mut assistant = Assistant::at(&made.data, Revision::Of2026);
    let (mut pages, mut seen, mut cursor) = (Vec::new(), HashSet::new(), Value::Null);
    loop {
        let page = assistant.call("books_find", json!({ "author": "Ada Lune", "cursor": cursor })).unwrap();
        assert_eq!(page["total"], 60);
        let books = page["books"].as_array().unwrap();
        pages.push(books.len());
        assert!(books.iter().all(|book| seen.insert(book["id"].as_str().unwrap().to_string())), "a book given twice");
        cursor = page["next"].clone();
        if cursor.is_null() {
            break;
        }
        assert_eq!(assistant.refusal("books_find", json!({ "text": "lantern", "cursor": cursor })).0, "connectorBadArgument");
    }
    assert_eq!((pages, seen.len()), (vec![25, 25, 10], 60));
}

/// Books with as much in their cards as a person never writes: a page ends before it is too long,
/// and the list is still read whole.
#[test]
fn a_page_ends_before_it_is_too_long() {
    let made = made("long");
    for n in 0..60 {
        let dir = made.library.join("Ada Lune").join(format!("Lantern {n}"));
        let mut card = Card::read(&dir).unwrap();
        card.tags = (0..60).map(|tag| format!("Tag {tag} \"{}\"", "long ".repeat(20))).collect();
        card.write(&dir).unwrap();
    }
    crate::folder::index::scan(&made.library, &made.data, |_, _| {}).unwrap();
    let (connector, _) = connector(&made.data);
    connector.follow(&everything_on());
    let mut assistant = Assistant::at(&made.data, Revision::Of2025);
    let (mut books, mut pages, mut cursor) = (0, 0, Value::Null);
    while pages == 0 || !cursor.is_null() {
        let page = assistant.call("books_find", json!({ "cursor": cursor })).unwrap();
        books += page["books"].as_array().unwrap().len();
        cursor = page["next"].clone();
        pages += 1;
        assert!(pages <= 60);
    }
    assert!(books == 60 && pages > 3, "{books} books in {pages} pages");
}

#[test]
fn a_tool_is_refused_while_its_area_or_the_connector_is_off() {
    let made = made("areas");
    let (connector, _) = connector(&made.data);
    // turned on as it comes: the library and a book's first lines
    connector.follow(&ConnectorSettings { on: true, ..Default::default() });
    let mut assistant = Assistant::at(&made.data, Revision::Of2026);
    for (tool, arguments) in each_tool() {
        let area = tools::all().find(|known| known.name == tool).unwrap().area.name();
        if ["library", "firstLines"].contains(&area) {
            assistant.call(tool, arguments).unwrap();
        } else {
            assert_eq!(assistant.refusal(tool, arguments), ("connectorAreaOff".into(), area.into()));
        }
    }
    for tool in tools::all() {
        let area = tool.area.name();
        let mut off = everything_on();
        match area {
            "library" => off.areas.library = false,
            "firstLines" => off.areas.first_lines = false,
            "themes" => off.areas.themes = false,
            other => panic!("an area without its switch here: {other}"),
        }
        connector.follow(&off);
        // (refused before its arguments are looked at, and still in the list, which does not change)
        assert_eq!(assistant.refusal(tool.name, json!({ "nonsense": 1 })), ("connectorAreaOff".into(), area.into()));
        assert_eq!(assistant.ask("tools/list", json!({}))["result"]["tools"].as_array().unwrap().len(), each_tool().len());
        connector.follow(&everything_on());
    }
    // the connector itself: whoever is still within when it is turned off is refused too
    *connector.shared.settings.write().unwrap() = ConnectorSettings { on: false, ..everything_on() };
    for (tool, arguments) in each_tool() {
        assert_eq!(assistant.refusal(tool, arguments).0, "connectorOff");
    }
}

#[test]
fn turned_off_the_door_closes_at_once() {
    let made = made("off");
    let (connector, told) = connector(&made.data);
    let there = || runtime().block_on(knock(&Name::of(&made.data))).is_ok();
    // off until it is turned on
    assert!(!there() && !connector.state().listening);
    connector.follow(&everything_on());
    assert!(there() && connector.state().listening);
    let mut assistant = Assistant::at(&made.data, Revision::Of2025);
    assistant.call("library_overview", json!({})).unwrap();
    assert_eq!(connector.state().hosts.iter().map(|host| (host.name.as_str(), host.version.as_str())).collect::<Vec<_>>(), [("The tests' assistant", "1.2")]);

    let closing = Instant::now();
    connector.follow(&ConnectorSettings { on: false, ..everything_on() });
    assert!(closing.elapsed() < Duration::from_secs(2), "{:?}", closing.elapsed());
    assert!(!there());
    assert_eq!(assistant.read(), None, "the assistant's connection is closed");
    let state = connector.state();
    assert!(!state.listening && state.hosts.is_empty() && state.calls.len() == 1);
    // and the window was told each time
    let states: Vec<(bool, usize)> = told.lock().unwrap().iter().filter_map(|told| if let Told::State(state) = told { Some((state.listening, state.hosts.len())) } else { None }).collect();
    assert_eq!((states.first(), states.contains(&(true, 1)), states.last()), (Some(&(true, 0)), true, Some(&(false, 0))));
    // on again, it answers again
    connector.follow(&everything_on());
    Assistant::at(&made.data, Revision::Of2026).call("library_overview", json!({})).unwrap();
}

#[test]
fn what_was_asked_is_kept_for_the_day_and_told() {
    let made = made("calls");
    let (connector, told) = connector(&made.data);
    connector.follow(&everything_on());
    let mut assistant = Assistant::at(&made.data, Revision::Of2026);
    assistant.call("library_overview", json!({})).unwrap();
    assistant.call("books_find", json!({ "text": "keeper", "tag": "Tag 1" })).unwrap();
    assistant.call("book_first_lines", json!({ "book": "card-07" })).unwrap();
    assistant.call("book_get", json!({ "book": "nobody" })).unwrap_err();
    let calls = connector.state().calls;
    let said = |calls: &[Call]| calls.iter().map(|call| (call.tool.clone(), call.summary.clone(), call.books, call.error.clone())).collect::<Vec<_>>();
    assert_eq!(
        said(&calls),
        [
            ("library_overview".into(), "".into(), Some(60), None),
            ("books_find".into(), "keeper, Tag 1".into(), Some(25), None),
            ("book_first_lines".into(), "Lantern 7".into(), Some(1), None),
            ("book_get".into(), "".into(), None, Some("bookNotInLibrary".into())),
        ]
    );
    let events: Vec<Call> = told.lock().unwrap().iter().filter_map(|told| if let Told::Call(call) = told { Some(call.clone()) } else { None }).collect();
    assert_eq!(events, calls);
    // yesterday's are forgotten, and never more than a day of a busy assistant is held
    {
        let mut kept = connector.shared.calls.lock().unwrap();
        kept[0].at -= 25 * 3600;
        let one = kept[1].clone();
        kept.extend(std::iter::repeat_n(one, super::KEPT));
    }
    let calls = connector.state().calls;
    assert!(calls.len() == super::KEPT && calls.iter().all(|call| call.tool != "library_overview"));
    // the assistant goes, and is no longer listed
    drop(assistant);
    let until = Instant::now() + Duration::from_secs(5);
    while !connector.state().hosts.is_empty() {
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// What the window was asked, by kind.
fn asked(told: &Mutex<Vec<Told>>) -> Vec<String> {
    told.lock().unwrap().iter().filter_map(|told| if let Told::Ask { kind, .. } = told { Some(kind.clone()) } else { None }).collect()
}

/// A PNG of the size asked, of two colours.
fn a_picture() -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_fn(super::picture::WIDTH, super::picture::HEIGHT, |x, _| image::Rgb(if x < 600 { [0, 0, 0] } else { [252, 238, 10] })).write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

/// An assistant makes a theme: the format, one refused with its figures, one taken with its
/// picture, kept, and found among the user's.
#[test]
fn a_theme_is_tried_seen_and_kept() {
    let made = made("themes");
    for revision in BOTH {
        let (connector, _) = connector(&made.data);
        connector.follow(&everything_on());
        let mut assistant = Assistant::at(&made.data, revision);
        assert!(assistant.call("theme_format", json!({})).unwrap()["schema"].is_object());

        let refused = assistant.call("theme_try", json!({ "file": a_theme("Grey", "#777777") })).unwrap();
        assert_eq!((&refused["ok"], &refused["problems"][0]["wanted"], &refused["problems"][0]["got"], &refused["picture"]), (&json!(false), &json!(7), &json!(5.2), &Value::Null));

        // where nothing takes a picture, the trial holds and says there is none
        let taken = assistant.call("theme_try", json!({ "file": a_theme("Blind", "#ffffff") })).unwrap();
        assert!(taken["ok"] == true && taken["picture"].is_null() && taken["noPicture"].as_str().unwrap().contains("on this system"), "{taken}");

        let zooms = Arc::new(Mutex::new(Vec::new()));
        let seen = zooms.clone();
        connector.pictured_by(move |zoom| {
            seen.lock().unwrap().push(zoom);
            Ok(a_picture())
        });
        // (a theme given as a text is the same theme)
        for file in [a_theme("Night", "#ffffff"), a_theme("Night", "#ffffff").to_string().into()] {
            let answer = assistant.ask("tools/call", json!({ "name": "theme_try", "arguments": { "file": file } }));
            let result = &answer["result"];
            assert_eq!(result["structuredContent"]["picture"], json!({ "mimeType": "image/png", "width": 1280, "height": 820 }), "{result}");
            assert_eq!(serde_json::from_str::<Value>(result["content"][0]["text"].as_str().unwrap()).unwrap(), result["structuredContent"]);
            assert_eq!((&result["content"][1]["type"], &result["content"][1]["mimeType"], result["content"].as_array().unwrap().len()), (&json!("image"), &json!("image/png"), 2));
            use base64::Engine as _;
            let given = base64::prelude::BASE64_STANDARD.decode(result["content"][1]["data"].as_str().unwrap()).unwrap();
            assert_eq!(image::load_from_memory(&given).unwrap().into_rgb8(), image::load_from_memory(&a_picture()).unwrap().into_rgb8());
        }
        assert_eq!(*zooms.lock().unwrap(), [1.25, 1.25]);

        assert_eq!(assistant.call("theme_keep", json!({ "name": " My\u{200B} night " })).unwrap()["name"], "My night");
        let listed = assistant.call("themes_list", json!({})).unwrap();
        assert!(listed["themes"].as_array().unwrap().contains(&json!({ "id": "custom:My night", "name": "My night", "kept": true })), "{listed}");
        assert_eq!(assistant.refusal("theme_keep", json!({})), ("connectorNoTrial".into(), "it was dropped".into()));
        assert_eq!(assistant.call("theme_drop", json!({})).unwrap()["dropped"], false);
        for wrong in [json!({}), json!({ "file": "not a theme" }), json!({ "file": [1] }), json!({ "file": { "name": "x".repeat(30_000) } })] {
            assert_eq!(assistant.refusal("theme_try", wrong).0, "connectorBadArgument");
        }
        assert_eq!(connector.state().calls.iter().filter(|call| call.tool == "theme_try" && call.summary == "Night").count(), 2);
    }
}

/// A picture is given only of the page of made-up books: one that was not there to the end is
/// thrown away, and one that fails leaves the trial as it is.
#[test]
fn a_picture_that_may_show_something_else_is_not_given() {
    let made = made("pictures");
    let (connector, _) = connector(&made.data);
    connector.follow(&everything_on());
    let mut assistant = Assistant::at(&made.data, Revision::Of2026);
    let turn = Arc::new(Mutex::new(0));
    let (shared, turns) = (Arc::downgrade(&connector.shared), turn.clone());
    connector.pictured_by(move |_| {
        let mut turn = turns.lock().unwrap();
        *turn += 1;
        match *turn {
            // (the user presses "Drop" while the picture is taken)
            1 => shared.upgrade().unwrap().ask_window("themeDrop", json!({})).map(|_| a_picture()),
            2 => Err(crate::error::AppError::new("internal", "no answer")),
            _ => Ok(b"not a picture".to_vec()),
        }
    });
    for why in ["dropped or changed", "could not be taken", "could not be taken"] {
        let answer = assistant.ask("tools/call", json!({ "name": "theme_try", "arguments": { "file": a_theme("Night", "#ffffff") } }))["result"].clone();
        assert_eq!((answer["content"].as_array().unwrap().len(), &answer["structuredContent"]["ok"]), (1, &json!(true)), "{answer}");
        assert!(answer["structuredContent"]["noPicture"].as_str().unwrap().contains(why), "{answer}");
    }
}

/// The window is given back when the assistant that tried a theme goes, when the themes are turned
/// off, and when the connector is; not when another assistant goes.
#[test]
fn a_trial_does_not_outlast_its_assistant() {
    let made = made("trials");
    let (connector, told) = connector(&made.data);
    let drops = || asked(&told).iter().filter(|kind| *kind == "themeDrop").count();
    let dropped = |times: usize| {
        let until = Instant::now() + Duration::from_secs(5);
        while drops() < times && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(drops(), times);
    };
    connector.follow(&everything_on());
    let night = || json!({ "file": a_theme("Night", "#ffffff") });
    let (mut first, mut other) = (Assistant::at(&made.data, Revision::Of2025), Assistant::at(&made.data, Revision::Of2026));
    other.call("theme_format", json!({})).unwrap();
    first.call("theme_try", night()).unwrap();
    drop(other);
    while connector.state().hosts.len() > 1 {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(drops(), 0);
    drop(first);
    dropped(1);

    let mut third = Assistant::at(&made.data, Revision::Of2026);
    third.call("theme_try", night()).unwrap();
    let mut off = everything_on();
    off.areas.themes = false;
    connector.follow(&off);
    dropped(2);
    connector.follow(&everything_on());
    third.call("theme_try", night()).unwrap();
    connector.follow(&ConnectorSettings { on: false, ..everything_on() });
    dropped(3);

    // one kept, or dropped, is nobody's any more
    connector.follow(&everything_on());
    let mut fourth = Assistant::at(&made.data, Revision::Of2025);
    fourth.call("theme_try", night()).unwrap();
    fourth.call("theme_keep", json!({})).unwrap();
    drop(fourth);
    while !connector.state().hosts.is_empty() {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(drops(), 3);
}

/// Every file under these folders, with what it holds.
fn files_of(folders: [&Path; 2]) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut left: Vec<PathBuf> = folders.map(PathBuf::from).into();
    while let Some(folder) = left.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if path.is_dir() {
                left.push(path);
            } else if !name.ends_with("-shm") && !name.ends_with(".sock") {
                // (SQLite's shared memory holds its readers' marks, and the socket is the door)
                out.insert(path.clone(), std::fs::read(&path).unwrap());
            }
        }
    }
    out
}

/// The window keeps what it is told: a state takes the place of what it knew, a call is added to
/// it (`src/connector.ts`). Told in another order than things happened, it would lose a call or
/// show one twice.
#[test]
fn the_window_is_told_in_the_order_things_happened() {
    let shown = Arc::new(Mutex::new(Vec::<Call>::new()));
    let twice = Arc::new(Mutex::new(Vec::new()));
    let (window, seen_twice) = (shown.clone(), twice.clone());
    let connector = Connector::new(Path::new("nowhere"), move |told| match told {
        Told::State(state) => *window.lock().unwrap() = state.calls,
        Told::Call(call) => {
            // (an event takes a moment to be sent)
            std::thread::sleep(Duration::from_millis(1));
            let mut shown = window.lock().unwrap();
            if shown.contains(&call) {
                seen_twice.lock().unwrap().push(call.tool.clone());
            }
            shown.push(call);
        }
        Told::Ask { .. } => {}
    });
    std::thread::scope(|scope| {
        for assistant in 0..4 {
            let shared = &connector.shared;
            scope.spawn(move || {
                for n in 0..25 {
                    shared.seen(assistant, &format!("assistant {n}"), "1");
                    shared.note(&format!("tool {assistant} {n}"), Err(&crate::error::AppError::new("connectorOff", "")));
                }
                shared.gone(assistant);
            });
        }
    });
    let kept = connector.state().calls;
    assert_eq!(kept.len(), 100);
    assert_eq!(*shown.lock().unwrap(), kept);
    assert_eq!(*twice.lock().unwrap(), Vec::<String>::new());
}

#[test]
fn no_tool_writes_in_the_library_nor_in_the_data_folder() {
    let made = made("written");
    let (connector, _) = connector(&made.data);
    let before = files_of([&made.library, &made.data]);
    assert!(before.len() > 60, "the comparison looks at the books");
    connector.follow(&everything_on());
    for revision in BOTH {
        let mut assistant = Assistant::at(&made.data, revision);
        for (tool, arguments) in each_tool() {
            assistant.call(tool, arguments).unwrap();
        }
        assistant.call("books_find", json!({ "cycle": "The Estuary", "language": "fr", "organized": true, "author": "Ada Lune" })).unwrap();
        assistant.call("book_get", json!({ "book": "nobody" })).unwrap_err();
    }
    connector.follow(&ConnectorSettings::default());
    let after = files_of([&made.library, &made.data]);
    let changed: Vec<_> = before.keys().chain(after.keys()).filter(|path| before.get(*path) != after.get(*path)).collect();
    assert!(changed.is_empty(), "{changed:?}");
}

/// The bridge: what only the window can do is asked of it by an event, and its answer waited for.
#[test]
fn the_window_is_asked_and_answers_or_is_not_there() {
    let data = std::env::temp_dir();
    let told: Arc<Mutex<Vec<(u64, String, Value)>>> = Arc::default();
    let heard = told.clone();
    let connector = Arc::new(Connector::new(&data, move |what| {
        if let Told::Ask { id, kind, payload } = what {
            heard.lock().unwrap().push((id, kind, payload));
        }
    }));
    let ask = |answer: Value| {
        let (told, window) = (told.clone(), connector.clone());
        let answering = std::thread::spawn(move || {
            let until = Instant::now() + Duration::from_secs(5);
            while Instant::now() < until {
                if let Some((id, _, _)) = told.lock().unwrap().pop() {
                    // (an answer to something else is nobody's)
                    window.answer(id + 1_000, json!({ "ok": "another" }));
                    return window.answer(id, answer);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        let result = connector.shared.ask_window_for("picture", json!({ "of": "the wall" }), Duration::from_secs(5));
        answering.join().unwrap();
        result.map_err(|error| (error.code, error.detail))
    };
    assert_eq!(ask(json!({ "ok": { "png": "…" } })), Ok(json!({ "png": "…" })));
    assert_eq!(ask(json!({ "ok": null })), Ok(Value::Null));
    assert_eq!(ask(json!({ "error": { "code": "connectorNotYet", "detail": "picture" } })), Err(("connectorNotYet", "picture".into())));
    assert_eq!(ask(json!({ "error": { "code": "ofTomorrow", "detail": "x" } })), Err(("internal", "the window: ofTomorrow x".into())));
    // no window: said after the wait, and an answer that comes later is dropped
    let result = connector.shared.ask_window_for("picture", json!({ "of": "the wall" }), Duration::from_millis(50));
    assert_eq!(result.unwrap_err().code, "connectorNoWindow");
    let (id, kind, payload) = told.lock().unwrap().pop().unwrap();
    assert_eq!((kind.as_str(), payload), ("picture", json!({ "of": "the wall" })));
    connector.answer(id, json!({ "ok": 1 }));
    assert!(connector.shared.asked.lock().unwrap().is_empty());
}

// ---------------------------------------------------------------- The relay, as a program

const ROLE: &str = "ARMARIUS_TEST_CONNECTOR_ROLE";
const WHERE: &str = "ARMARIUS_TEST_CONNECTOR_DATA";

/// This program, started again to be the relay or the Armarius at its other end: the tests'
/// executable is the only one they have (`the_program_started`).
fn program(role: &str, data: &Path) -> Command {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command.args(["--quiet", "--exact", "connector::tests::the_program_started"]).env(ROLE, role).env(WHERE, data);
    command
}

/// Not a test when the tests are run: what the program started by them does (see `program`).
#[test]
fn the_program_started() {
    let (Ok(role), Some(data)) = (std::env::var(ROLE), std::env::var_os(WHERE).map(PathBuf::from)) else { return };
    match role.as_str() {
        // the relay as `main` runs it, but for what it starts: an Armarius of the tests'
        "relay" => {
            std::process::exit(relay::run(&data, Duration::from_secs(30), || relay::apart(program("armarius", &data).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())).map(drop)))
        }
        // an Armarius without a window, until the test is over
        _ => {
            let (connector, _) = connector(&data);
            connector.follow(&crate::settings::load_file(&data).connector);
            std::fs::write(data.join("started"), "").unwrap();
            let until = Instant::now() + Duration::from_secs(60);
            while Instant::now() < until && !data.join("stop").exists() {
                std::thread::sleep(Duration::from_millis(50));
            }
            drop(connector);
            std::process::exit(0);
        }
    }
}

struct Relay(Child, BufReader<std::process::ChildStdout>);

impl Relay {
    fn of(data: &Path) -> Relay {
        let mut child = program("relay", data).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        Relay(child, output)
    }

    fn ask(&mut self, message: &Value) -> Value {
        writeln!(self.0.stdin.as_mut().unwrap(), "{message}").unwrap();
        self.next().expect("an answer")
    }

    /// The next message (the tests' own words, "running 1 test", are left out).
    fn next(&mut self) -> Option<Value> {
        loop {
            let mut line = String::new();
            if self.1.read_line(&mut line).unwrap() == 0 {
                return None;
            }
            if line.starts_with('{') {
                return Some(serde_json::from_str(&line).unwrap());
            }
        }
    }

    /// Its exit code and what it said of its end, once its input is closed.
    fn ended(mut self) -> (Option<i32>, String) {
        drop(self.0.stdin.take());
        let until = Instant::now() + Duration::from_secs(40);
        let code = loop {
            if let Some(status) = self.0.try_wait().unwrap() {
                break status.code();
            }
            if Instant::now() > until {
                let _ = self.0.kill();
                break None;
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        let mut said = String::new();
        self.0.stderr.take().unwrap().read_to_string(&mut said).unwrap();
        (code, said)
    }
}

fn settings_say(data: &Path, connector: ConnectorSettings) {
    std::fs::write(data.join("settings.json"), json!({ "connector": connector }).to_string()).unwrap();
}

#[test]
fn the_relay_carries_a_call_to_the_armarius_that_is_open() {
    let made = made("relay");
    settings_say(&made.data, everything_on());
    let (connector, _) = connector(&made.data);
    connector.follow(&everything_on());
    for revision in BOTH {
        let mut relay = Relay::of(&made.data);
        if revision == Revision::Of2025 {
            assert_eq!(relay.ask(&request(revision, 1, "initialize", hello()))["result"]["serverInfo"]["name"], "armarius");
            writeln!(relay.0.stdin.as_mut().unwrap(), "{}", json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).unwrap();
        }
        let answer = relay.ask(&request(revision, 2, "tools/call", json!({ "name": "library_overview", "arguments": {} })));
        assert_eq!((&answer["id"], &answer["result"]["structuredContent"]["books"]), (&json!(2), &json!(60)));
        assert_eq!(connector.state().hosts.len(), 1);
        assert_eq!(relay.ended(), (Some(0), String::new()));
    }
    assert!(!made.data.join("started").exists(), "no other Armarius was started");
    // the connector turned off, the relay ends by itself and says why
    let mut relay = Relay::of(&made.data);
    relay.ask(&request(Revision::Of2026, 1, "tools/list", json!({})));
    connector.follow(&ConnectorSettings::default());
    assert_eq!(relay.next(), None);
    let (code, said) = relay.ended();
    assert!(code == Some(0) && said.contains("closed the door"), "{code:?} {said}");
}

#[test]
fn the_relay_starts_an_armarius_when_none_is_open_and_the_connector_is_on() {
    let made = made("relay-starts");
    // off: it says so in one line, and starts nothing
    for settings in [None, Some(ConnectorSettings { on: false, ..everything_on() })] {
        if let Some(settings) = settings {
            settings_say(&made.data, settings);
        }
        let (code, said) = Relay::of(&made.data).ended();
        assert!(code == Some(1) && said.starts_with("connectorOff: ") && said.lines().count() == 1, "{code:?} {said}");
    }
    assert!(!made.data.join("started").exists());

    settings_say(&made.data, everything_on());
    let mut relay = Relay::of(&made.data);
    let answer = relay.ask(&request(Revision::Of2026, 1, "tools/call", json!({ "name": "book_get", "arguments": { "book": "card-07" } })));
    assert_eq!(answer["result"]["structuredContent"]["title"], "Lantern 7", "{answer}");
    assert!(made.data.join("started").exists());
    // a second assistant finds the same one
    let mut other = Relay::of(&made.data);
    assert_eq!(other.ask(&request(Revision::Of2026, 1, "tools/list", json!({})))["result"]["tools"].as_array().unwrap().len(), each_tool().len());
    assert_eq!((relay.ended().0, other.ended().0), (Some(0), Some(0)));
    // it lives on without them, until it is told to stop
    assert!(runtime().block_on(knock(&Name::of(&made.data))).is_ok());
    std::fs::write(made.data.join("stop"), "").unwrap();
    let until = Instant::now() + Duration::from_secs(20);
    while runtime().block_on(knock(&Name::of(&made.data))).is_ok() {
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(50));
    }
}
