//! The five tools of the themes: how one is written, those there are, one tried, asked to be kept, dropped.
//! The window does all of it (`src/themeTools.ts`): a theme is the window's own. One tried is worn
//! on a page of made-up books and written nowhere; the library is never touched. No tool keeps one:
//! `theme_keep` asks, and the user's press in the window keeps (docs/CONNECTOR.md, decision 5).
//!
//! A trial does not outlast the assistant that made it: `Shared` knows whose it is, and has the
//! window drop it when that assistant goes, or when the themes are turned off.

use super::tools::{Effect, LONGEST_ANSWER, Tool, bad, length, text, tidy};
use super::written::EVERY_WORD;
use super::{Answer, Area, Shared, Told, lock};
use crate::error::{AppError, AppResult};
use serde_json::{Map, Value, json};
use std::time::{Duration, Instant};

/// What changes the window's look: nothing is lost by it, nor asked of the network.
const WEARS: Effect = Effect { read_only: false, idempotent: true, open_world: false };

/// How long the picture of a theme does for the same theme tried again: an assistant that asks a
/// thousand times has the window pictured once a minute.
const SAME_PICTURE: Duration = Duration::from_secs(60);

pub static TOOLS: [Tool; 5] = [
    Tool {
        name: "theme_format",
        title: "How a theme is written",
        description: "The format of an Armarius theme (colours, materials, typefaces, a scene): `schema` (JSON Schema), `rules` (what makes a theme hold here, contrasts included) and `examples` (complete themes). \
                      Read it once before making a theme.",
        area: Area::Themes,
        effect: Effect::READS,
        takes: || json!({}),
        required: &[],
        ours: EVERY_WORD,
        run: |shared, _| {
            let value = shared.ask_window("themeFormat", json!({}))?;
            Ok(Answer { value, summary: String::new(), books: None })
        },
    },
    Tool {
        name: "themes_list",
        title: "The themes there are",
        description: "Every theme of Armarius by `id` and `name` (`kept`: one of the user's own), the one worn now (`worn`), and the name of the one being tried, if any (`trying`).",
        area: Area::Themes,
        effect: Effect::READS,
        takes: || json!({}),
        required: &[],
        ours: &[],
        run: |shared, _| {
            let mut value = shared.ask_window("themesList", json!({}))?;
            for theme in value["themes"].as_array_mut().into_iter().flatten() {
                theme["name"] = tidy(theme["name"].as_str().unwrap_or_default(), 60).into();
            }
            Ok(Answer { value, summary: String::new(), books: None })
        },
    },
    Tool {
        name: "theme_try",
        title: "Try a theme",
        description: "Shows a theme in the user's window, on a page of made-up books, without keeping it, and gives its picture (1280 x 820). \
                      `ok` false: not shown, and `problems` says each key at fault, with the contrast `wanted` and `got`. A file that holds an address is refused. `dropped`: keys not understood. `moved`: colours changed until they read. \
                      Look at the picture, correct the whole theme and try again. The user keeps or drops it with the buttons of the window.",
        area: Area::Themes,
        effect: WEARS,
        takes: || json!({ "file": { "type": "object", "description": "The whole theme, as theme_format says" } }),
        required: &["file"],
        ours: &["problems.kind", "noPicture", "picture"],
        run: theme_try,
    },
    Tool {
        name: "theme_keep",
        title: "Ask to keep the theme tried",
        description: "Asks the user, in the window, to keep the theme being tried, under this name. It keeps nothing: `waiting` is true until they press \"Keep this theme\" there; tell them so. \
                      Once they did, themes_list has it with `kept` true. The trial ends if you disconnect before that.",
        area: Area::Themes,
        effect: WEARS,
        takes: || json!({ "name": { "type": "string", "description": "Its name, 60 characters at most; without it, the name in its file" } }),
        required: &[],
        ours: &[],
        run: |shared, given| {
            let name = text(given, "name")?.map(|name| tidy(name, 60));
            let mut value = shared.ask_window("themeKeep", json!({ "name": name }))?;
            let name = tidy(value["name"].as_str().unwrap_or_default(), 60);
            value["name"] = name.as_str().into();
            Ok(Answer { value, summary: name, books: None })
        },
    },
    Tool {
        name: "theme_drop",
        title: "Drop the theme tried",
        description: "Gives the window back as it was before the trial. `dropped` false: no theme was being tried.",
        area: Area::Themes,
        effect: WEARS,
        takes: || json!({}),
        required: &[],
        ours: &[],
        run: |shared, _| {
            let value = shared.ask_window("themeDrop", json!({}))?;
            lock(&shared.trying).take();
            Ok(Answer { value, summary: String::new(), books: None })
        },
    },
];

fn theme_try(shared: &Shared, given: &Map<String, Value>) -> AppResult<Answer> {
    // (some assistants write an object as a text)
    let file = match &given["file"] {
        Value::String(text) if text.len() <= LONGEST_ANSWER => serde_json::from_str(text).map_err(|e| bad(format!("`file` is not JSON: {e}")))?,
        other => other.clone(),
    };
    if !file.is_object() || length(&file) > LONGEST_ANSWER {
        return Err(bad(format!("`file` is the theme itself, an object of {LONGEST_ANSWER} characters at most")));
    }
    let name = tidy(file["name"].as_str().unwrap_or_default(), 60);
    let mut value = shared.ask_window("themeTry", json!({ "file": &file }))?;
    if value["ok"] == true {
        match shared.picture_of(file) {
            Ok(picture) => value["picture"] = picture,
            Err(why) => value["noPicture"] = why.into(),
        }
        // (the assistant went while its theme was being shown: nobody would drop it)
        if lock(&shared.trying).is_none() {
            shared.drop_trial();
            return Err(AppError::new("connectorNoTrial", "the assistant was gone"));
        }
    }
    Ok(Answer { value, summary: name, books: None })
}

impl Shared {
    /// This connection calls this tool: a theme tried from now on is its own.
    pub(super) fn called_by(&self, connection: u64, tool: &Tool) {
        if tool.name == "theme_try" && self.allowed(tool.area).is_ok() {
            *lock(&self.trying) = Some(connection);
        }
    }

    /// The picture of the theme being tried: the last one, when it is of this very theme and of a
    /// moment ago. One is taken at a time, whoever asks.
    fn picture_of(&self, file: Value) -> Result<Value, String> {
        let mut last = lock(&self.pictured);
        if let Some((of, picture, taken)) = &*last
            && *of == file
            && taken.elapsed() < SAME_PICTURE
        {
            return Ok(picture.clone());
        }
        let picture = self.picture()?;
        *last = Some((file, picture.clone(), Instant::now()));
        Ok(picture)
    }

    /// The window is given back when its assistant (`Some`), or whichever tried a theme (`None`),
    /// is no longer there to do it. Not waited for: the window may be closing too.
    pub(super) fn trial_left(&self, connection: Option<u64>) {
        let mut trying = lock(&self.trying);
        if trying.is_some() && (connection.is_none() || *trying == connection) {
            trying.take();
            drop(trying);
            self.drop_trial();
        }
    }

    fn drop_trial(&self) {
        (self.tell)(Told::Ask { id: self.next_number(), kind: "themeDrop".into(), payload: json!({ "left": true }) });
    }
}
