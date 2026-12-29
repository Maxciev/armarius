//! What the reader asks for (docs/READER.md, "The contract between the Rust and the window").

use crate::dictionary::{Definition, Dictionary};
use crate::error::{AppError, AppResult};
use crate::{data_dir, in_turn, join_error, settings};
use std::path::Path;
use std::sync::LazyLock;
use tauri::AppHandle;

// ---------------------------------------------------------------- The dictionary

/// What the dictionary says of a word, once the user turned it on.
fn defined(data: &Path, dictionary: &Dictionary, word: &str, language: &str) -> AppResult<Vec<Definition>> {
    if !settings::load_file(data).dictionary {
        return Err(AppError::new("dictionaryOff", ""));
    }
    dictionary.define(word, language)
}

/// The meanings of a word of a book in `language`: the word alone leaves the computer.
#[tauri::command]
pub async fn define(app: AppHandle, word: String, language: String) -> AppResult<Vec<Definition>> {
    static DICTIONARY: LazyLock<Dictionary> = LazyLock::new(Dictionary::default);
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || defined(&data, &DICTIONARY, &word, &language)).await.map_err(join_error)?
}

/// Turns the dictionary on or off.
#[tauri::command]
pub async fn set_dictionary(app: AppHandle, on: bool) -> AppResult<settings::PublicSettings> {
    in_turn(data_dir(&app), move |data| turn(data, on)).await
}

fn turn(data: &Path, on: bool) -> AppResult<settings::PublicSettings> {
    let mut current = settings::load(data);
    current.dictionary = on;
    settings::save(data, &current)?;
    Ok(settings::public(&current))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::testing::{serve, stand_in_for_the_internet};

    #[test]
    fn nothing_is_asked_until_the_dictionary_is_turned_on() {
        let data = std::env::temp_dir().join(format!("armarius-dictionary-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(&data).unwrap();
        let wiktionary = serve(|_| (200, r#"{"en":[{"partOfSpeech":"Noun","definitions":[{"definition":"What gives light."}]}]}"#));
        let _standing = stand_in_for_the_internet(&wiktionary.url);
        let dictionary = Dictionary::default();
        let ask = || defined(&data, &dictionary, "lamp", "en");
        // off as it comes, whatever an earlier version wrote
        assert_eq!(ask().unwrap_err().code, "dictionaryOff");
        std::fs::write(data.join("settings.json"), r#"{"watchFrequency":"daily"}"#).unwrap();
        assert_eq!(ask().unwrap_err().code, "dictionaryOff");
        assert_eq!(wiktionary.count(), 0);
        let mut chosen = settings::load_file(&data);
        chosen.dictionary = true;
        std::fs::write(data.join("settings.json"), serde_json::to_string(&chosen).unwrap()).unwrap();
        assert!(settings::public(&chosen).dictionary);
        assert_eq!(ask().unwrap()[0].meanings, ["What gives light."]);
        assert_eq!(wiktionary.count(), 1);
        let _ = std::fs::remove_dir_all(&data);
    }
}
