//! What the reader keeps for one book, and what a book's file says of the way it is to be shown
//! (docs/READER.md).

use crate::error::AppResult;
use crate::{data_dir, folder, in_turn, join_error, library_folder, reading};
use std::path::Path;
use tauri::AppHandle;

/// Runs `work` on the library folder and the data folder, off the window's thread.
async fn on_library<T: Send + 'static>(app: &AppHandle, work: impl FnOnce(&Path, &Path) -> AppResult<T> + Send + 'static) -> AppResult<T> {
    let data = data_dir(app)?;
    tauri::async_runtime::spawn_blocking(move || work(&library_folder(&data)?, &data)).await.map_err(join_error)?
}

/// What "Display" chose for this book alone.
#[tauri::command]
pub async fn reading_save_book(app: AppHandle, key: String, book: reading::BookLook) -> AppResult<()> {
    in_turn(data_dir(&app), move |data| reading::save_book(data, &key, &book)).await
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
