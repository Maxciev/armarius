//! A theme and a layout tried through the door, as an assistant makes them: the format, a refusal with
//! its figures, a trial with its picture, kept by the user or dropped; and the window given back when
//! the assistant goes.

use super::*;

/// What the window was told, in order.
type Heard = Arc<Mutex<Vec<Told>>>;

/// A connector on this data folder, and what it told the window; the window stood in for by
/// `Window`, which answers at once.
fn connector(data: &Path) -> (Arc<Connector>, Heard, Arc<Mutex<Window>>) {
    let told = Arc::new(Mutex::new(Vec::new()));
    let heard = told.clone();
    let window = Arc::new(Mutex::new(Window::default()));
    let stands = window.clone();
    let connector = Arc::new_cyclic(|me: &std::sync::Weak<Connector>| {
        let me = me.clone();
        Connector::new(data, move |what| {
            if let (Told::Ask { id, kind, payload }, Some(connector)) = (&what, me.upgrade()) {
                let answer = stands.lock().unwrap().answers(kind, payload);
                let id = *id;
                // (as the window's: another thread than the one that asks)
                std::thread::spawn(move || connector.answer(id, answer));
            }
            heard.lock().unwrap().push(what);
        })
    });
    (connector, told, window)
}

/// The window's side of the themes and of the layout (`src/themeTools.ts`, `src/layoutTools.ts`), in
/// small: a theme holds when its ink is far from its ground, a layout when its size is one of three.
#[derive(Default)]
struct Window {
    tried: Option<String>,
    kept: Vec<String>,
    turn: u64,
    layout: Map<String, Value>,
    trying: Option<Map<String, Value>>,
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
            "themeKeep" if self.tried.is_some() => {
                self.tried = payload["name"].as_str().map(String::from).or(self.tried.take());
                ok(json!({ "waiting": true, "name": self.tried }))
            }
            "themeKeep" => no_trial,
            "themeDrop" => ok(json!({ "dropped": self.tried.take().is_some() })),
            "layoutGet" => {
                let mut value = json!({ "values": self.layout, "schema": { "properties": { "size": { "enum": [90, 100, 115] } } } });
                if let Some(trying) = &self.trying {
                    value["trying"] = trying.clone().into();
                }
                ok(value)
            }
            "layoutTry" if payload["values"].get("size").is_none_or(|size| [90, 100, 115].iter().any(|one| size == one)) => {
                let values = payload["values"].as_object().unwrap().clone();
                (self.tried, self.trying) = (None, Some(values.clone()));
                self.turn += 1;
                ok(json!({ "ok": true, "problems": [], "changed": values.keys().collect::<Vec<_>>(), "notSeen": [], "look": payload["values"].to_string() }))
            }
            "layoutTry" => ok(json!({ "ok": false, "problems": [{ "key": "size", "wanted": { "enum": [90, 100, 115] }, "got": payload["values"]["size"] }], "changed": [], "notSeen": [] })),
            "layoutKeep" if self.trying.is_some() => ok(json!({ "waiting": true })),
            "layoutKeep" => no_trial,
            "layoutDrop" => ok(json!({ "dropped": self.trying.take().is_some() })),
            "picture" if self.tried.is_some() || self.trying.is_some() => ok(json!({ "turn": self.turn, "zoom": 1.25 })),
            "picture" => no_trial,
            "pictured" => ok(json!({ "whole": (self.tried.is_some() || self.trying.is_some()) && payload["turn"] == self.turn })),
            _ => json!({ "error": { "code": "connectorUnknownKind", "detail": kind } }),
        }
    }

    /// The user presses "Keep this theme", or "Keep this layout".
    fn keep(&mut self) {
        self.kept.extend(self.tried.take());
        self.layout.extend(self.trying.take().unwrap_or_default());
    }
}

fn a_theme(name: &str, ink: &str) -> Value {
    json!({ "armariusTheme": 1, "name": name, "colors": { "bg": "#000000", "ink": ink } })
}

/// What the window was asked, by kind.
fn asked(told: &Mutex<Vec<Told>>) -> Vec<String> {
    told.lock().unwrap().iter().filter_map(|told| if let Told::Ask { kind, .. } = told { Some(kind.clone()) } else { None }).collect()
}

/// A PNG of the size asked, of two colours.
fn a_picture() -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_fn(super::super::picture::WIDTH, super::super::picture::HEIGHT, |x, _| image::Rgb(if x < 600 { [0, 0, 0] } else { [252, 238, 10] }))
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
    out.into_inner()
}

/// An assistant makes a theme: the format, one refused with its figures, one taken with its
/// picture, asked to be kept, kept by the user's press alone, and found among theirs.
#[test]
fn a_theme_is_tried_seen_and_kept() {
    let made = made("themes");
    for revision in BOTH {
        let (connector, _, window) = connector(&made.data);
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
        // (the same theme again: its picture is the same, and the window is not pictured again)
        for _ in 0..50 {
            assert_eq!(assistant.call("theme_try", json!({ "file": a_theme("Night", "#ffffff") })).unwrap()["picture"]["width"], 1280);
        }
        assert_eq!(*zooms.lock().unwrap(), [1.25]);
        assistant.call("theme_try", json!({ "file": a_theme("Dusk", "#ffffff") })).unwrap();
        assert_eq!(*zooms.lock().unwrap(), [1.25, 1.25]);

        let before = assistant.call("themes_list", json!({})).unwrap();
        for _ in 0..3 {
            assert_eq!(assistant.call("theme_keep", json!({ "name": " My\u{200B} night " })).unwrap(), json!({ "waiting": true, "name": "My night" }));
        }
        // (the assistant's word keeps nothing)
        assert_eq!(assistant.call("themes_list", json!({})).unwrap(), before);
        window.lock().unwrap().keep();
        let listed = assistant.call("themes_list", json!({})).unwrap();
        assert!(listed["themes"].as_array().unwrap().contains(&json!({ "id": "custom:My night", "name": "My night", "kept": true })), "{listed}");
        assert_eq!(assistant.refusal("theme_keep", json!({})), ("connectorNoTrial".into(), "it was dropped".into()));
        assert_eq!(assistant.call("theme_drop", json!({})).unwrap()["dropped"], false);
        for wrong in [json!({}), json!({ "file": "not a theme" }), json!({ "file": [1] }), json!({ "file": { "name": "x".repeat(30_000) } })] {
            assert_eq!(assistant.refusal("theme_try", wrong).0, "connectorBadArgument");
        }
        assert_eq!(connector.state().calls.iter().filter(|call| call.tool == "theme_try" && call.summary == "Night").count(), 52);
        // (a thread that answers may hold the connector a moment longer: its door is closed now)
        connector.follow(&ConnectorSettings::default());
    }
}

/// An assistant reads the layout, tries smaller covers and three columns less, sees the picture and
/// asks to keep it; the user's press keeps. A value out of bounds is refused with its bounds.
#[test]
fn a_layout_is_read_tried_seen_and_kept() {
    let made = made("layouts");
    for revision in BOTH {
        let (connector, _, window) = connector(&made.data);
        window.lock().unwrap().layout = json!({ "density": "medium", "columns": ["title", "authors", "series", "tags", "formats"], "size": 100 }).as_object().unwrap().clone();
        connector.follow(&everything_on());
        let taken = Arc::new(Mutex::new(0));
        let count = taken.clone();
        connector.pictured_by(move |_| {
            *count.lock().unwrap() += 1;
            Ok(a_picture())
        });
        let mut assistant = Assistant::at(&made.data, revision);
        let before = assistant.call("layout_get", json!({})).unwrap();
        assert!(before["schema"]["properties"]["size"].is_object() && before["values"]["columns"].as_array().unwrap().len() == 5);

        let refused = assistant.call("layout_try", json!({ "values": { "density": "small", "size": 300 } })).unwrap();
        assert_eq!(refused, json!({ "ok": false, "problems": [{ "key": "size", "wanted": { "enum": [90, 100, 115] }, "got": 300 }], "changed": [], "notSeen": [] }));

        let fewer = json!({ "density": "small", "columns": ["title", "authors"] });
        for values in [fewer.clone(), fewer.to_string().into(), fewer.clone()] {
            let result = assistant.ask("tools/call", json!({ "name": "layout_try", "arguments": { "values": values } }))["result"].clone();
            // (what the picture is known by is not the assistant's)
            let picture = json!({ "mimeType": "image/png", "width": 1280, "height": 820 });
            assert_eq!(result["structuredContent"], json!({ "ok": true, "problems": [], "changed": ["columns", "density"], "notSeen": [], "picture": picture }));
            assert_eq!((&result["content"][1]["type"], result["content"].as_array().unwrap().len()), (&json!("image"), 2));
        }
        assert_eq!(*taken.lock().unwrap(), 1);
        for _ in 0..3 {
            assert_eq!(assistant.call("layout_keep", json!({})).unwrap(), json!({ "waiting": true }));
        }
        let asked = assistant.call("layout_get", json!({})).unwrap();
        assert_eq!((&asked["values"], &asked["trying"]), (&before["values"], &fewer));
        window.lock().unwrap().keep();
        let kept = assistant.call("layout_get", json!({})).unwrap();
        assert_eq!(kept, json!({ "values": { "density": "small", "columns": ["title", "authors"], "size": 100 }, "schema": before["schema"] }));
        assert_eq!(assistant.refusal("layout_keep", json!({})).0, "connectorNoTrial");
        assert_eq!(assistant.call("layout_drop", json!({})).unwrap(), json!({ "dropped": false }));
        for wrong in [json!({}), json!({ "values": "small" }), json!({ "values": ["small"] }), json!({ "values": { "columns": vec!["title"; 5_000] } })] {
            assert_eq!(assistant.refusal("layout_try", wrong).0, "connectorBadArgument");
        }
    }
}

/// A picture is given only of the page of made-up books: one that was not there to the end is
/// thrown away, and one that fails leaves the trial as it is.
#[test]
fn a_picture_that_may_show_something_else_is_not_given() {
    let made = made("pictures");
    let (connector, ..) = connector(&made.data);
    connector.follow(&everything_on());
    let mut assistant = Assistant::at(&made.data, Revision::Of2026);
    let turn = Arc::new(Mutex::new(0));
    let (shared, turns) = (Arc::downgrade(&connector.shared), turn.clone());
    connector.pictured_by(move |_| {
        let mut turn = turns.lock().unwrap();
        *turn += 1;
        match *turn {
            // (the user presses "Drop" while the picture is taken)
            1 => shared.upgrade().unwrap().ask_window("themeDrop", json!({}), None).map(|_| a_picture()),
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
    let (connector, told, _) = connector(&made.data);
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

    // one dropped is nobody's any more; one asked to be kept, and not kept, goes with its assistant
    connector.follow(&everything_on());
    let mut fourth = Assistant::at(&made.data, Revision::Of2025);
    fourth.call("theme_try", night()).unwrap();
    fourth.call("theme_drop", json!({})).unwrap();
    drop(fourth);
    while !connector.state().hosts.is_empty() {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(drops(), 4);
    let mut fifth = Assistant::at(&made.data, Revision::Of2026);
    fifth.call("theme_try", night()).unwrap();
    fifth.call("theme_keep", json!({})).unwrap();
    drop(fifth);
    dropped(5);
}

/// The same of a layout: it goes with its assistant, and with its own switch, not with the
/// themes'. A layout tried in the place of another assistant's theme is its own's to give back.
#[test]
fn a_layout_tried_does_not_outlast_its_assistant() {
    let made = made("layout-trials");
    let (connector, told, _) = connector(&made.data);
    let left = || asked(&told).into_iter().filter(|kind| kind.ends_with("Drop")).collect::<Vec<_>>();
    let ended = |wanted: &[&str]| {
        let until = Instant::now() + Duration::from_secs(5);
        while left().len() < wanted.len() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(left(), wanted);
    };
    let small = || json!({ "values": { "density": "small" } });
    connector.follow(&everything_on());
    let (mut one, mut two) = (Assistant::at(&made.data, Revision::Of2025), Assistant::at(&made.data, Revision::Of2026));
    one.call("theme_try", json!({ "file": a_theme("Night", "#ffffff") })).unwrap();
    two.call("layout_try", small()).unwrap();
    two.call("layout_keep", json!({})).unwrap();
    drop(one);
    while connector.state().hosts.len() > 1 {
        std::thread::sleep(Duration::from_millis(10));
    }
    ended(&[]);
    drop(two);
    ended(&["layoutDrop"]);

    let mut three = Assistant::at(&made.data, Revision::Of2026);
    three.call("layout_try", small()).unwrap();
    let mut off = everything_on();
    off.areas.themes = false;
    connector.follow(&off);
    assert_eq!(left().len(), 1);
    off.areas.layout = false;
    connector.follow(&off);
    ended(&["layoutDrop", "layoutDrop"]);
    for (tool, arguments) in [("layout_get", json!({})), ("layout_try", small()), ("layout_keep", json!({})), ("layout_drop", json!({}))] {
        assert_eq!(three.refusal(tool, arguments), ("connectorAreaOff".into(), "layout".into()));
    }
    // (one refused by its switch is nobody's trial)
    drop(three);
    while !connector.state().hosts.is_empty() {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(left().len(), 2);
}

/// What is tried is asked to be kept, and dropped, by the assistant that tried it alone; a trial that
/// is refused takes nobody's place.
#[test]
fn a_trial_is_its_assistants() {
    let made = made("trial-owned");
    let (connector, told, _) = connector(&made.data);
    connector.follow(&everything_on());
    let (mut one, mut two) = (Assistant::at(&made.data, Revision::Of2025), Assistant::at(&made.data, Revision::Of2026));
    let another = |refusal: (String, String)| assert_eq!(refusal, ("connectorNoTrial".into(), "what is being tried is another assistant's".into()));
    one.call("theme_try", json!({ "file": a_theme("Night", "#ffffff") })).unwrap();
    assert_eq!(two.call("theme_try", json!({ "file": a_theme("Grey", "#777777") })).unwrap()["ok"], false);
    another(two.refusal("theme_keep", json!({})));
    another(two.refusal("theme_drop", json!({})));
    // (of a layout there is no trial, and the window says so)
    assert_eq!(two.refusal("layout_keep", json!({})).1, "it was dropped");
    assert!(!asked(&told).iter().any(|kind| kind == "themeKeep" || kind == "themeDrop"));
    assert_eq!(one.call("theme_keep", json!({})).unwrap()["waiting"], true);

    // tried by the other in its place, it is the other's
    two.call("layout_try", json!({ "values": { "density": "small" } })).unwrap();
    another(one.refusal("layout_drop", json!({})));
    another(one.refusal("layout_keep", json!({})));
    assert_eq!(two.call("layout_keep", json!({})).unwrap()["waiting"], true);
    assert_eq!(two.call("layout_drop", json!({})).unwrap()["dropped"], true);
}

/// An assistant that tries fifty looks at once is refused all but a few of them; the others are
/// tried one after the other while another assistant is answered as ever, and none once it is gone.
#[test]
fn a_flood_of_trials_holds_nobody() {
    let made = made("trial-flood");
    let (connector, told, _) = connector(&made.data);
    connector.follow(&everything_on());
    connector.pictured_by(|_| {
        std::thread::sleep(Duration::from_millis(500));
        Ok(a_picture())
    });
    let (mut one, mut two) = (Assistant::at(&made.data, Revision::Of2025), Assistant::at(&made.data, Revision::Of2026));
    for n in 0..50 {
        one.send("theme_try", json!({ "file": a_theme(&format!("Night {n}"), "#ffffff") }));
    }
    let most = super::super::caller::TRIALS;
    for _ in most..50 {
        let refused = one.read().unwrap()["result"]["structuredContent"].clone();
        assert_eq!((&refused["code"], &refused["detail"]), (&json!("connectorBusy"), &json!("4 trials of a look at a time")), "{refused}");
    }
    let tries = || asked(&told).iter().filter(|kind| *kind == "themeTry").count();
    assert!(tries() < most, "{} tried already", tries());
    for _ in 0..5 {
        let from = Instant::now();
        two.call("library_overview", json!({})).unwrap();
        assert!(from.elapsed() < Duration::from_secs(1), "{:?}", from.elapsed());
    }
    // (those refused are not said one by one in Settings)
    assert!(connector.state().calls.iter().all(|call| call.error.is_none()));
    let done = tries();
    drop(one);
    while connector.state().hosts.len() > 1 {
        std::thread::sleep(Duration::from_millis(10));
    }
    std::thread::sleep(Duration::from_millis(1_200));
    assert!(tries() <= done + 1, "{} tried after it was gone", tries() - done);
    // (the window is given back after the last it was shown)
    let last = |kind: &str| asked(&told).iter().rposition(|one| one == kind);
    assert!(last("themeDrop") > last("themeTry"), "{:?}", asked(&told));
}

/// A trial is the window's: nothing of it is written in the library nor in the data folder.
#[test]
fn a_trial_writes_nothing_here() {
    let made = made("trial-written");
    let before = files_of([&made.library, &made.data]);
    let (connector, ..) = connector(&made.data);
    connector.follow(&everything_on());
    let mut assistant = Assistant::at(&made.data, Revision::Of2026);
    for (tool, arguments) in
        [("theme_format", json!({})), ("themes_list", json!({})), ("theme_try", json!({ "file": a_theme("Night", "#ffffff") })), ("theme_keep", json!({})), ("theme_drop", json!({}))]
            .into_iter()
            .chain([("layout_get", json!({})), ("layout_try", json!({ "values": { "density": "small" } })), ("layout_keep", json!({})), ("layout_drop", json!({}))])
    {
        assistant.call(tool, arguments).unwrap();
    }
    connector.follow(&ConnectorSettings::default());
    assert_eq!(files_of([&made.library, &made.data]), before);
}
