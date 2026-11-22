pub mod calibre;
pub mod library;

use std::path::PathBuf;
use tauri::{AppHandle, Emitter, Manager};

/// Dossier des données de Librarian. La variable LIBRARIAN_DATA_DIR permet d'en utiliser
/// un autre (essais, version portable) ; sinon, le dossier de l'application du système.
fn data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    if let Some(dir) = std::env::var_os("LIBRARIAN_DATA_DIR").filter(|d| !d.is_empty()) {
        return Ok(PathBuf::from(dir));
    }
    app.path().app_data_dir().map_err(|e| e.to_string())
}

/// Autorise l'interface à afficher les vignettes de ce dossier, et seulement celles-là.
fn allow_thumbs(app: &AppHandle, data: &std::path::Path) {
    let _ = app
        .asset_protocol_scope()
        .allow_directory(library::thumbs_dir(data), false);
}

/// La bibliothèque déjà importée, ou rien au premier lancement.
#[tauri::command]
async fn get_library(app: AppHandle) -> Result<Option<library::LibraryView>, String> {
    let data = data_dir(&app)?;
    allow_thumbs(&app, &data);
    tauri::async_runtime::spawn_blocking(move || library::load(&data))
        .await
        .map_err(|e| e.to_string())?
}

/// Importe (ou réimporte) une bibliothèque calibre, en lecture seule.
#[tauri::command]
async fn import_calibre(app: AppHandle, path: String) -> Result<library::ImportReport, String> {
    let data = data_dir(&app)?;
    allow_thumbs(&app, &data);
    let emitter = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        library::import(&PathBuf::from(path), &data, |p| {
            let _ = emitter.emit("import-progress", p);
        })
    })
    .await
    .map_err(|e| e.to_string())?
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
