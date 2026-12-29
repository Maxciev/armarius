//! The fields of one's own (`folder/fields.rs`), as the window asks for them: docs/OWN-FIELDS.md,
//! "The contract". Calibre's columns made fields are in `calibre_columns.rs`.

use crate::error::AppResult;
use crate::folder::fields::{self, Change, Field, Kind};
use crate::folder::undo::{self, Way};
use crate::folder::{find, index};
use crate::{data_dir, faults, join_error, library_folder, note_gesture, now_secs};
use std::path::{Path, PathBuf};
use tauri::AppHandle;

/// Runs `work` on the library's folder and the data folder, off the window's thread.
async fn on_library<T: Send + 'static>(app: &AppHandle, work: impl FnOnce(&Path, &Path) -> AppResult<T> + Send + 'static) -> AppResult<T> {
    let data = data_dir(app)?;
    tauri::async_runtime::spawn_blocking(move || work(&library_folder(&data)?, &data)).await.map_err(join_error)?
}

/// Tells the index which fields the library has now, beside the answer to the window: the words of
/// a field removed leave the search, and each book that has a value there is read again for it.
/// What a closing cuts is taken up by the next reading of the folder.
fn tell_index(library: PathBuf, data: PathBuf) {
    std::thread::spawn(move || {
        if let Err(fault) = index::fields_changed(&library, &data) {
            faults::note_error("fields", &fault);
        }
    });
}

/// The library's fields, in order.
#[tauri::command]
pub async fn fields(app: AppHandle) -> AppResult<Vec<Field>> {
    on_library(&app, |library, _| fields::list(library)).await
}

/// A new field, after the others.
#[tauri::command]
pub async fn field_create(app: AppHandle, name: String, kind: Kind, choices: Option<Vec<String>>) -> AppResult<Vec<Field>> {
    on_library(&app, move |library, data| {
        let fields = fields::create(library, &name, kind, choices.as_deref(), now_secs())?;
        tell_index(library.to_path_buf(), data.to_path_buf());
        Ok(fields)
    })
    .await
}

/// Changes a field's name, what it offers, its stars or its place.
#[tauri::command]
pub async fn field_change(app: AppHandle, id: String, change: Change) -> AppResult<Vec<Field>> {
    on_library(&app, move |library, _| fields::change(library, &id, &change, now_secs())).await
}

/// Removes a field; its values stay on the books' cards, and Ctrl+Z brings it back.
#[tauri::command]
pub async fn field_remove(app: AppHandle, id: String) -> AppResult<Vec<Field>> {
    on_library(&app, move |library, data| {
        let (left, gone) = fields::remove(library, &id, now_secs())?;
        note_gesture(data, library, undo::Kind::FieldRemoved, 1, &gone.name, vec![Way::Field { field: gone.id, name: gone.name.clone(), on: false }]);
        tell_index(library.to_path_buf(), data.to_path_buf());
        Ok(left)
    })
    .await
}

/// How many books have a value in a field: said before it is removed.
#[tauri::command]
pub async fn field_books(app: AppHandle, id: String) -> AppResult<usize> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || find::field_books(&data, &id)).await.map_err(join_error)?
}
