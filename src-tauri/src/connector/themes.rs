//! The five tools of the themes: how one is written, those there are, one tried, asked to be kept, dropped.
//! The window does all of it (`src/themeTools.ts`): a theme is the window's own. One tried is worn
//! on a page of made-up books and written nowhere, as `trial` says; the library is never touched.

use super::caller::Caller;
use super::tools::{Effect, LONGEST_ANSWER, Tool, bad, length, text, tidy};
use super::trial::{Trial, WEARS};
use super::written::EVERY_WORD;
use super::{Answer, Area};
use crate::error::AppResult;
use serde_json::{Map, Value, json};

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
        title: "List the themes",
        description: "Every theme of Armarius by `id` and `name` (`kept`: one of the user's own), the one in use (`worn`), and the name of the one being tried, if any (`trying`).",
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
                      `ok` false: not shown, and `problems` names each key at fault, with the contrast `wanted` and `got`. A file that holds an address is refused. `dropped`: keys not understood. `moved`: colours changed until they were readable. \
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
        title: "Ask to keep the theme being tried",
        description: "Asks the user, in the window, to keep the theme being tried, under this name. It keeps nothing: `waiting` is true until they press \"Keep this theme\" there; tell them so. \
                      Once they have, themes_list has it with `kept` true. The trial ends if you disconnect before that.",
        area: Area::Themes,
        effect: WEARS,
        takes: || json!({ "name": { "type": "string", "description": "Its name, 60 characters at most; without it, the name in its file" } }),
        required: &[],
        ours: &[],
        run: |shared, given| {
            shared.its_own(Trial::Theme)?;
            let name = text(given, "name")?.map(|name| tidy(name, 60));
            let mut value = shared.ask_window("themeKeep", json!({ "name": name }))?;
            let name = tidy(value["name"].as_str().unwrap_or_default(), 60);
            value["name"] = name.as_str().into();
            Ok(Answer { value, summary: name, books: None })
        },
    },
    Tool {
        name: "theme_drop",
        title: "Drop the theme being tried",
        description: "Gives the window back as it was before the trial. `dropped` false: no theme was being tried.",
        area: Area::Themes,
        effect: WEARS,
        takes: || json!({}),
        required: &[],
        ours: &[],
        run: |shared, _| shared.dropped(Trial::Theme),
    },
];

fn theme_try(shared: &Caller, given: &Map<String, Value>) -> AppResult<Answer> {
    // (some assistants write an object as a text)
    let file = match &given["file"] {
        Value::String(text) if text.len() <= LONGEST_ANSWER => serde_json::from_str(text).map_err(|e| bad(format!("`file` is not JSON: {e}")))?,
        other => other.clone(),
    };
    if !file.is_object() || length(&file) > LONGEST_ANSWER {
        return Err(bad(format!("`file` must be the theme itself, an object of {LONGEST_ANSWER} characters at most")));
    }
    let name = tidy(file["name"].as_str().unwrap_or_default(), 60);
    let mut value = shared.ask_window("themeTry", json!({ "file": &file }))?;
    if value["ok"] == true {
        value = shared.tried(Trial::Theme, value, file)?;
    }
    Ok(Answer { value, summary: name, books: None })
}
