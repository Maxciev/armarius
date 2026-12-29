//! The four tools of the layout: how the window is laid out, a layout tried, asked to be kept,
//! dropped. The window does all of it (`src/layoutTools.ts`): the settings of the look and of the
//! layout, what each may be and what refuses one are its own (`src/windowSettings.ts`), so none of
//! them is written here a second time. A trial is what `trial` says: nothing of it is kept but by
//! the user's press.

use super::caller::Caller;
use super::tools::{Effect, LONGEST_ANSWER, Tool, bad, length, tidy};
use super::trial::{Trial, WEARS};
use super::written::EVERY_WORD;
use super::{Answer, Area};
use crate::error::AppResult;
use crate::folder::fields::NAME_LENGTH;
use serde_json::{Map, Value, json};

pub static TOOLS: [Tool; 4] = [
    Tool {
        name: "layout_get",
        title: "How the window is laid out",
        description: "The settings of the window's look and layout: covers, columns, order, groups, sizes, evening. `values`: what each is now. `schema` (JSON Schema): what each may be. `trying`: what is being tried, if anything is. \
                      `fields`: the fields the user added to their books, if any: `column` is how a setting names one (columns, widths, order), `name` how the user does. Read it before layout_try.",
        area: Area::Layout,
        effect: Effect::READS,
        takes: || json!({}),
        required: &[],
        // (each setting is one of a list, a number or a time; a field's name is somebody's word)
        ours: &["values", "schema", "trying", "fields.column", "fields.kind"],
        run: |shared, _| {
            let mut value = shared.ask_window("layoutGet", json!({}))?;
            for field in value.get_mut("fields").and_then(Value::as_array_mut).into_iter().flatten() {
                field["name"] = tidy(field["name"].as_str().unwrap_or_default(), NAME_LENGTH).into();
            }
            Ok(Answer { value, summary: String::new(), books: None })
        },
    },
    Tool {
        name: "layout_try",
        title: "Try a layout",
        description: "Shows the library's page with these settings, on made-up books, without keeping them, and gives its picture (1280 x 820). \
                      `ok` false: not shown; `problems` names each setting at fault, with the bounds `wanted` and what it `got`. `changed`: what differs from the user's own. `notSeen`: what this page cannot show. \
                      Each trial starts from the user's own settings: give every setting you change, again. The user keeps or drops it with the buttons of the window.",
        area: Area::Layout,
        effect: WEARS,
        takes: || json!({ "values": { "type": "object", "description": "The settings to change, by name, as layout_get's schema says; {} shows the layout as it is" } }),
        required: &["values"],
        ours: &["problems.wanted", "changed", "notSeen", "noPicture", "picture"],
        run: layout_try,
    },
    Tool {
        name: "layout_keep",
        title: "Ask to keep the layout being tried",
        description: "Asks the user, in the window, to keep the layout being tried. It keeps nothing: `waiting` is true until they press \"Keep this layout\" there; tell them so. \
                      Once they have, layout_get has it in `values`. The trial ends if you disconnect before that.",
        area: Area::Layout,
        effect: WEARS,
        takes: || json!({}),
        required: &[],
        ours: EVERY_WORD,
        run: |shared, _| {
            shared.its_own(Trial::Layout)?;
            let value = shared.ask_window("layoutKeep", json!({}))?;
            Ok(Answer { value, summary: String::new(), books: None })
        },
    },
    Tool {
        name: "layout_drop",
        title: "Drop the layout being tried",
        description: "Gives the window back as it was before the trial. `dropped` false: no layout was being tried.",
        area: Area::Layout,
        effect: WEARS,
        takes: || json!({}),
        required: &[],
        ours: EVERY_WORD,
        run: |shared, _| shared.dropped(Trial::Layout),
    },
];

fn layout_try(shared: &Caller, given: &Map<String, Value>) -> AppResult<Answer> {
    // (some assistants write an object as a text)
    let values = match &given["values"] {
        Value::String(text) if text.len() <= LONGEST_ANSWER => serde_json::from_str(text).map_err(|e| bad(format!("`values` is not JSON: {e}")))?,
        other => other.clone(),
    };
    if !values.is_object() || length(&values) > LONGEST_ANSWER {
        return Err(bad(format!("`values` must be an object, each setting by its name, of {LONGEST_ANSWER} characters at most")));
    }
    let mut value = shared.ask_window("layoutTry", json!({ "values": values }))?;
    // (all the page is drawn from: the settings and the theme under them)
    let look = value.as_object_mut().and_then(|value| value.remove("look")).unwrap_or_default();
    if value["ok"] == true {
        value = shared.tried(Trial::Layout, value, look)?;
    }
    Ok(Answer { value, summary: String::new(), books: None })
}
