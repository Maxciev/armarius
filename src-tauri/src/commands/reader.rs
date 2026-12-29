//! What the reader keeps (docs/READER.md): the tabs and the look, the place reached, with the
//! library's other computers', what was chosen for one book, its highlights and notes, this
//! computer's name, the typefaces the system has; what a book's file says of the way it is to be
//! shown; and the dictionary.

use crate::dictionary::{Definition, Dictionary};
use crate::error::{AppError, AppResult};
use crate::folder::{self, computers, notes};
use crate::{data_dir, faults, fonts, in_time, in_turn, join_error, library_folder, now_secs, reading, settings};
use std::path::Path;
use std::sync::LazyLock;
use std::time::Duration;
use tauri::AppHandle;

/// How long the reader's memory waits for what the other computers left in the library, and
/// Armarius for the library when it closes: a share that does not answer holds neither.
const LIBRARY_WAIT: Duration = Duration::from_secs(2);

/// The places changed since the library was last told (`reading::ToLibrary`).
static TO_LIBRARY: LazyLock<reading::ToLibrary> = LazyLock::new(Default::default);

/// Runs `work` on the library folder and the data folder, off the window's thread.
async fn on_library<T: Send + 'static>(app: &AppHandle, work: impl FnOnce(&Path, &Path) -> AppResult<T> + Send + 'static) -> AppResult<T> {
    let data = data_dir(app)?;
    tauri::async_runtime::spawn_blocking(move || work(&library_folder(&data)?, &data)).await.map_err(join_error)?
}

// ---------------------------------------------------------------- The place, the tabs, the look

/// What Armarius remembers about reading: the tabs, the place reached in each book (the latest of
/// all the library's computers), the page.
#[tauri::command]
pub async fn reading_memory(app: AppHandle) -> AppResult<reading::Everywhere> {
    let data = data_dir(&app)?;
    let memory = in_turn(Ok(data.clone()), |data| Ok(reading::load(data))).await?;
    let others = tauri::async_runtime::spawn_blocking(move || {
        let read = move || library_folder(&data).map(|library| computers::others(&library, computers::own_id(&data).as_deref())).unwrap_or_default();
        in_time(LIBRARY_WAIT, "places-read", read, |_| {}).unwrap_or_default()
    })
    .await
    .map_err(join_error)?;
    Ok(reading::everywhere(memory, &others, now_secs()))
}

#[tauri::command]
pub async fn reading_save_tabs(app: AppHandle, tabs: Vec<String>, active: Option<String>) -> AppResult<()> {
    let data = data_dir(&app)?;
    in_turn(Ok(data.clone()), move |data| reading::save_tabs(data, tabs, active)).await?;
    // a book closed, or left for another: its place is given to the library, and nobody waits
    // for it (nothing is written when no place changed)
    drop(tauri::async_runtime::spawn_blocking(move || tell_library(&data)));
    Ok(())
}

#[tauri::command]
pub async fn reading_save_place(app: AppHandle, book: String, place: reading::Place) -> AppResult<()> {
    let data = data_dir(&app)?;
    in_turn(Ok(data.clone()), move |data| reading::save_place(data, &book, place, now_secs())).await?;
    if TO_LIBRARY.changed() {
        let waiting = std::thread::Builder::new().name("places-to-library".into()).spawn(move || {
            std::thread::sleep(reading::TO_LIBRARY);
            TO_LIBRARY.due();
            tell_library(&data);
        });
        if waiting.is_err() {
            TO_LIBRARY.due();
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn reading_save_look(app: AppHandle, look: serde_json::Value) -> AppResult<()> {
    in_turn(data_dir(&app), move |data| reading::save_look(data, look)).await
}

/// What "Display" chose for this book alone.
#[tauri::command]
pub async fn reading_save_book(app: AppHandle, key: String, book: reading::BookLook) -> AppResult<()> {
    in_turn(data_dir(&app), move |data| reading::save_book(data, &key, &book)).await
}

/// Writes in the library the places changed since the last time, if any.
fn tell_library(data: &Path) {
    let told = TO_LIBRARY.flush(|| match library_folder(data) {
        Ok(library) => computers::write_places(&library, data, &reading::load(data).places, now_secs()).map(drop),
        // (no library to tell)
        Err(_) => Ok(()),
    });
    if let Err(error) = told {
        faults::note_error("places", &error);
    }
}

/// Armarius closes: the places not in the library yet are written, if it answers in time. (Told by
/// the system on a computer only.)
#[cfg(desktop)]
pub fn leave_places(app: &AppHandle) {
    if let Ok(data) = data_dir(app) {
        in_time(LIBRARY_WAIT, "places-left", move || tell_library(&data), |()| {});
    }
}

// ---------------------------------------------------------------- Notes

/// The book's highlights, notes and bookmarks, in its order.
#[tauri::command]
pub async fn notes_get(app: AppHandle, id: i64) -> AppResult<Vec<notes::Note>> {
    on_library(&app, move |library, data| notes::get(library, data, id)).await
}

/// Puts a note in the book: a new one without `id`, else the one it names, changed.
#[tauri::command]
pub async fn note_put(app: AppHandle, id: i64, note: notes::NoteDraft) -> AppResult<notes::Note> {
    on_library(&app, move |library, data| notes::put(library, data, id, &note, now_secs())).await
}

#[tauri::command]
pub async fn note_remove(app: AppHandle, id: i64, note: String) -> AppResult<()> {
    on_library(&app, move |library, data| notes::remove(library, data, id, &note, now_secs())).await
}

/// Brings back a note removed.
#[tauri::command]
pub async fn note_restore(app: AppHandle, id: i64, note: String) -> AppResult<notes::Note> {
    on_library(&app, move |library, data| notes::restore(library, data, id, &note, now_secs())).await
}

// ---------------------------------------------------------------- This computer

/// This computer, as the library's others see it.
#[tauri::command]
pub async fn computer(app: AppHandle) -> AppResult<computers::Computer> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || computers::this(&data)).await.map_err(join_error)?
}

/// Names this computer; an empty name gives it the system's again.
#[tauri::command]
pub async fn set_computer_name(app: AppHandle, name: String) -> AppResult<computers::Computer> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || computers::set_name(&data, library_folder(&data).ok().as_deref(), &name, now_secs())).await.map_err(join_error)?
}

/// The families of typefaces the system has, in the alphabet's order.
#[tauri::command]
pub async fn system_fonts() -> AppResult<Vec<String>> {
    tauri::async_runtime::spawn_blocking(fonts::families).await.map_err(|e| AppError::new("internal", e))
}

/// What the book's file in this format says of the way it is to be shown.
#[tauri::command]
pub async fn reading_hints(app: AppHandle, id: i64, format: String) -> AppResult<reading::Hints> {
    on_library(&app, move |library, data| {
        let details = folder::edit::details(library, data, id)?;
        reading::hints(Path::new(&details.folder), &details.files, &format)
    })
    .await
}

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
