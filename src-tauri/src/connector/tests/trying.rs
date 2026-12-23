//! A theme tried through the door, as an assistant makes one: the format, a refusal with its figures,
//! a trial with its picture, kept by the user or dropped; and the window given back when the assistant goes.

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
            "themeKeep" if self.tried.is_some() => {
                self.tried = payload["name"].as_str().map(String::from).or(self.tried.take());
                ok(json!({ "waiting": true, "name": self.tried }))
            }
            "themeKeep" => no_trial,
            "themeDrop" => ok(json!({ "dropped": self.tried.take().is_some() })),
            "picture" if self.tried.is_some() => ok(json!({ "turn": self.turn, "zoom": 1.25 })),
            "picture" => no_trial,
            "pictured" => ok(json!({ "whole": self.tried.is_some() && payload["turn"] == self.turn })),
            _ => json!({ "error": { "code": "connectorUnknownKind", "detail": kind } }),
        }
    }

    /// The user presses "Keep this theme".
    fn keep(&mut self) {
        self.kept.extend(self.tried.take());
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
    {
        assistant.call(tool, arguments).unwrap();
    }
    connector.follow(&ConnectorSettings::default());
    assert_eq!(files_of([&made.library, &made.data]), before);
}
