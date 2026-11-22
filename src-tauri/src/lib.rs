pub mod calibre;
pub mod error;
pub mod library;
pub mod releases;
pub mod settings;
pub mod sorting;
pub mod stores;
pub mod titles;

use error::{AppError, AppResult};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};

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

// ---------------------------------------------------------------- Settings

#[tauri::command]
fn get_settings(app: AppHandle) -> AppResult<settings::PublicSettings> {
    let data = data_dir(&app)?;
    Ok(settings::public(&settings::load(&data)))
}

/// Saves (or removes, with an empty value) the Hardcover key. The key never goes back to the interface.
#[tauri::command]
fn set_hardcover_token(app: AppHandle, token: Option<String>) -> AppResult<settings::PublicSettings> {
    let data = data_dir(&app)?;
    let mut current = settings::load(&data);
    current.hardcover_token = token.map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
    settings::save(&data, &current)?;
    Ok(settings::public(&current))
}

#[tauri::command]
fn set_watch_frequency(app: AppHandle, frequency: settings::WatchFrequency) -> AppResult<settings::PublicSettings> {
    let data = data_dir(&app)?;
    let mut current = settings::load(&data);
    current.watch_frequency = frequency;
    settings::save(&data, &current)?;
    Ok(settings::public(&current))
}

// ---------------------------------------------------------------- Release watch

#[derive(Default)]
struct WatchState {
    running: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
}

#[tauri::command]
fn get_releases(app: AppHandle) -> AppResult<releases::Store> {
    Ok(releases::load(&data_dir(&app)?))
}

/// Starts checking the series that are due, in the background. Returns false when a
/// check is already running. Progress arrives as "releases" events.
#[tauri::command]
fn check_releases(app: AppHandle, state: State<'_, WatchState>, force: bool, series: Option<Vec<String>>) -> AppResult<bool> {
    if state.running.swap(true, Ordering::SeqCst) {
        return Ok(false);
    }
    state.cancel.store(false, Ordering::SeqCst);
    let data = data_dir(&app)?;
    let running = state.running.clone();
    let cancel = state.cancel.clone();
    std::thread::spawn(move || {
        let outcome = (|| -> AppResult<()> {
            let Some(view) = library::load(&data)? else {
                return Ok(());
            };
            let current = settings::load(&data);
            let only = series.map(|names| names.into_iter().collect::<HashSet<String>>());
            releases::run(&data, &view.books, &current, force, only, &cancel, |event| {
                let _ = app.emit("releases", &event);
            })?;
            Ok(())
        })();
        if let Err(error) = outcome {
            let _ = app.emit("releases-error", &error);
        }
        running.store(false, Ordering::SeqCst);
    });
    Ok(true)
}

#[tauri::command]
fn cancel_releases(state: State<'_, WatchState>) {
    state.cancel.store(true, Ordering::SeqCst);
}

// ---------------------------------------------------------------- Stores

/// The Apple Books edition of a missing book, with its price, in the given storefront.
#[tauri::command]
async fn apple_offer(title: String, authors: Vec<String>, storefront: String) -> AppResult<Option<stores::Offer>> {
    tauri::async_runtime::spawn_blocking(move || {
        let http = releases::http::Http::new();
        stores::apple(&http, &title, &authors, &storefront)
    })
    .await
    .map_err(join_error)?
}

#[tauri::command]
fn set_preferred_store(app: AppHandle, store: Option<String>) -> AppResult<settings::PublicSettings> {
    let data = data_dir(&app)?;
    let mut current = settings::load(&data);
    current.preferred_store = store.filter(|s| !s.is_empty());
    settings::save(&data, &current)?;
    Ok(settings::public(&current))
}

// ---------------------------------------------------------------- Sorting (review batches)

fn now_secs() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Batches under review, most recent first.
#[tauri::command]
fn sort_batches(app: AppHandle) -> AppResult<Vec<sorting::review::BatchSummary>> {
    Ok(sorting::review::list(&data_dir(&app)?))
}

/// Opens a batch prepared by the reference scripts (folder with `cand/`), read-only.
#[tauri::command]
async fn sort_open_batch(app: AppHandle, folder: String) -> AppResult<sorting::review::ReviewBatch> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || sorting::review::open_scripts_batch(&data, Path::new(&folder), now_secs()))
        .await
        .map_err(join_error)?
}

#[tauri::command]
async fn sort_batch(app: AppHandle, id: String) -> AppResult<sorting::review::ReviewBatch> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || sorting::review::load(&data, &id)).await.map_err(join_error)?
}

#[tauri::command]
fn sort_set_choice(app: AppHandle, id: String, book: i64, choice: sorting::review::BookChoice) -> AppResult<()> {
    sorting::review::set_choice(&data_dir(&app)?, &id, book, choice)
}

#[tauri::command]
fn sort_remove_batch(app: AppHandle, id: String) -> AppResult<()> {
    sorting::review::remove(&data_dir(&app)?, &id)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(WatchState::default())
        .invoke_handler(tauri::generate_handler![
            get_library,
            import_calibre,
            get_settings,
            set_hardcover_token,
            set_watch_frequency,
            get_releases,
            check_releases,
            cancel_releases,
            apple_offer,
            set_preferred_store,
            sort_batches,
            sort_open_batch,
            sort_batch,
            sort_set_choice,
            sort_remove_batch
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
