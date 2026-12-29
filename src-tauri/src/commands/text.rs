//! The text of the whole library: its index and the search in it (docs/TEXT.md, "The contract
//! between the Rust and the window"). The work is `folder::text_index`'s; this keeps the user's
//! choice in the settings, and tells the window ("text-index" events).

use crate::error::{AppError, AppResult};
use crate::folder::text_index::{Pace, TextAnswer, TextIndex, TextPlace, TextQuestion, Texts};
use crate::{SMALL_FILES, data_dir, join_error, settings};
use std::path::Path;
use std::sync::{Mutex, OnceLock, PoisonError};
use tauri::{AppHandle, Emitter};

/// The one of this program: made when it is first asked for.
static TEXTS: OnceLock<Texts> = OnceLock::new();

fn texts(app: &AppHandle) -> AppResult<&'static Texts> {
    let data = data_dir(app)?;
    let window = app.clone();
    Ok(TEXTS.get_or_init(|| {
        Texts::new(data, Pace::default(), move |now| {
            let _ = window.emit("text-index", now);
        })
    }))
}

/// Armarius opens: the index goes on being made, or followed, when the user turned it on.
pub fn start(app: &AppHandle) {
    let app = app.clone();
    drop(tauri::async_runtime::spawn_blocking(move || {
        if let (Ok(data), Ok(texts)) = (data_dir(&app), texts(&app)) {
            let chosen = settings::load_file(&data).text_index;
            texts.open(chosen.on, chosen.paused);
        }
    }));
}

/// Books came into the library, changed or left it.
pub fn library_changed() {
    if let Some(texts) = TEXTS.get() {
        texts.library_changed();
    }
}

/// Runs `work` off the window's thread.
async fn off_the_window<T: Send + 'static>(app: AppHandle, work: impl FnOnce(&'static Texts, &Path) -> AppResult<T> + Send + 'static) -> AppResult<T> {
    tauri::async_runtime::spawn_blocking(move || work(texts(&app)?, &data_dir(&app)?)).await.map_err(join_error)?
}

/// Keeps the user's choice, made from the one before, then does it: two changes one after the
/// other, never crossed.
fn choose(data: &Path, choice: impl FnOnce(settings::TextIndexSettings) -> AppResult<settings::TextIndexSettings>, act: impl FnOnce() -> AppResult<TextIndex>) -> AppResult<TextIndex> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    {
        let _turn = SMALL_FILES.lock().unwrap_or_else(PoisonError::into_inner);
        let mut current = settings::load(data);
        current.text_index = choice(current.text_index)?;
        settings::save(data, &current)?;
    }
    act()
}

/// The index as it is: off, being made, ready, stopped; what it weighs, or would.
#[tauri::command]
pub async fn text_index(app: AppHandle) -> AppResult<TextIndex> {
    off_the_window(app, |texts, _| Ok(texts.now())).await
}

/// Turns the index on, and it is made; or off, and its file is removed.
#[tauri::command]
pub async fn set_text_index(app: AppHandle, on: bool) -> AppResult<TextIndex> {
    off_the_window(app, move |texts, data| choose(data, |_| Ok(settings::TextIndexSettings { on, paused: false }), || texts.turn(on))).await
}

/// Stops the making of the index, or takes it up again.
#[tauri::command]
pub async fn text_index_pause(app: AppHandle, paused: bool) -> AppResult<TextIndex> {
    off_the_window(app, move |texts, data| {
        let choice = |before: settings::TextIndexSettings| if before.on { Ok(settings::TextIndexSettings { on: true, paused }) } else { Err(AppError::new("textOff", "")) };
        choose(data, choice, || Ok(texts.pause(paused)))
    })
    .await
}

/// The books whose text answers, a page at a time.
#[tauri::command]
pub async fn text_find(app: AppHandle, question: TextQuestion) -> AppResult<TextAnswer> {
    off_the_window(app, move |texts, _| texts.find(&question, settings::now() as i64)).await
}

/// Every place of one book, fifty at most.
#[tauri::command]
pub async fn text_places(app: AppHandle, id: i64, query: String) -> AppResult<Vec<TextPlace>> {
    off_the_window(app, move |texts, _| texts.places_of(id, &query)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folder::text_index::State;

    #[test]
    fn the_choice_is_kept_and_nothing_else_is_touched() {
        let data = std::env::temp_dir().join(format!("armarius-text-choice-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(data.join("settings.json"), r#"{"preferredStore": "fnac"}"#).unwrap();
        let kept = || settings::load_file(&data).text_index;
        // off until the user turns it on
        assert_eq!(kept(), settings::TextIndexSettings { on: false, paused: false });
        let now = || Ok(TextIndex { on: true, state: State::Ready, books: 0, done: 0, bytes: 0, guess_bytes: 0, guess_seconds: 0, failed: 0 });
        choose(&data, |_| Ok(settings::TextIndexSettings { on: true, paused: true }), now).unwrap();
        assert_eq!(kept(), settings::TextIndexSettings { on: true, paused: true });
        assert_eq!(settings::load_file(&data).preferred_store.as_deref(), Some("fnac"));
        // a choice refused is not kept, and nothing is done
        let refused = choose(&data, |_| Err(AppError::new("textOff", "")), || panic!("done all the same"));
        assert_eq!(refused.unwrap_err().code, "textOff");
        assert_eq!(kept(), settings::TextIndexSettings { on: true, paused: true });
        let _ = std::fs::remove_dir_all(&data);
    }
}
