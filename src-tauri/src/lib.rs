pub mod calibre;
pub mod error;
pub mod library;

use error::{AppError, AppResult};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter, Manager};

/// Librarian's data folder. The LIBRARIAN_DATA_DIR variable selects another one
/// (tests, portable mode); otherwise the system's application data folder.
fn data_dir(app: &AppHandle) -> AppResult<PathBuf> {
    if let Some(dir) = std::env::var_os("LIBRARIAN_DATA_DIR").filter(|d| !d.is_empty()) {
        return Ok(PathBuf::from(dir));
    }
    app.path().app_data_dir().map_err(AppError::io)
}

/// Lets the interface display the thumbnails of this folder, and only those.
fn allow_thumbs(app: &AppHandle, data: &Path) {
    let _ = app.asset_protocol_scope().allow_directory(library::thumbs_dir(data), false);
}

fn join_error(e: impl std::fmt::Display) -> AppError {
    AppError::new("internal", e)
}

/// The library imported earlier, or nothing on first launch.
#[tauri::command]
async fn get_library(app: AppHandle) -> AppResult<Option<library::LibraryView>> {
    let data = data_dir(&app)?;
    allow_thumbs(&app, &data);
    tauri::async_runtime::spawn_blocking(move || library::load(&data))
        .await
        .map_err(join_error)?
}

/// Imports (or re-imports) a calibre library, read-only.
#[tauri::command]
async fn import_calibre(app: AppHandle, path: String) -> AppResult<library::ImportReport> {
    let data = data_dir(&app)?;
    allow_thumbs(&app, &data);
    let emitter = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        library::import(&PathBuf::from(path), &data, |p| {
            let _ = emitter.emit("import-progress", p);
        })
    })
    .await
    .map_err(join_error)?
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![get_library, import_calibre])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
