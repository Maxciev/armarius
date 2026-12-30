//! A library taken from another Armarius over the house's network: what a phone's window asks
//! (docs/NETWORK.md, "Another Armarius"). The taking itself is in `taking`.

use crate::error::{AppError, AppResult};
use crate::settings::{self, Secret};
use crate::taking::{self, Came, Kept, Offer, Report};
use crate::{Running, SMALL_FILES, allow_thumbs, data_dir, folder, in_turn, join_error, now_secs};
use serde::Serialize;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, PoisonError};
use tauri::{AppHandle, Emitter, State};

#[derive(Default)]
pub struct TakingHeld {
    running: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
}

/// Where this Armarius takes its books.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct TakingState {
    /// False when another library is open here: books are taken into one of their own.
    possible: bool,
    /// The computer they come from; absent until some were taken.
    from: Option<Kept>,
    /// Whether its password is saved: never the password.
    has_password: bool,
    /// Whether the system's secure store keeps it; a phone has none (docs/EVERYWHERE.md).
    keys_in_vault: bool,
}

fn state_of(data: &Path) -> TakingState {
    let has_password = settings::load(data).taking_password.is_some_and(|password| !password.is_empty());
    TakingState { possible: taking::possible(data), from: taking::kept(data), has_password, keys_in_vault: settings::keys_in_vault() }
}

#[tauri::command]
pub async fn taking_state(app: AppHandle) -> AppResult<TakingState> {
    in_turn(data_dir(&app), |data| Ok(state_of(data))).await
}

/// The password typed, else the one saved, which is for the computer it was saved with alone.
fn password_for(data: &Path, address: &str, typed: Option<String>) -> AppResult<String> {
    if let Some(typed) = typed.filter(|typed| !typed.trim().is_empty()) {
        return Ok(typed.trim().to_string());
    }
    let saved = taking::kept(data).filter(|kept| taking::same_address(&kept.address, address)).and_then(|_| settings::load(data).taking_password);
    saved.ok_or_else(|| AppError::new("takingPassword", ""))
}

/// What the computer at this address has to give. Nothing is kept of it.
#[tauri::command]
pub async fn taking_look(app: AppHandle, address: String, password: Option<String>) -> AppResult<Offer> {
    let (asked, typed) = (address.clone(), password);
    let password = in_turn(data_dir(&app), move |data| password_for(data, &asked, typed)).await?;
    tauri::async_runtime::spawn_blocking(move || taking::look(&address, &password)).await.map_err(join_error)?
}

/// Takes the books of these shelves (`null`: the whole library). The library, open, comes as a
/// "taking-view" event, its books as "library-changed" events, how far it is as "taking-progress".
/// The address, the choice and the password are kept once the computer answered.
#[tauri::command]
pub async fn taking_start(app: AppHandle, held: State<'_, TakingHeld>, address: String, password: Option<String>, shelves: Option<Vec<String>>) -> AppResult<Report> {
    let Some(running) = Running::start(&held.running) else {
        return Err(AppError::new("alreadyRunning", ""));
    };
    held.cancel.store(false, Ordering::SeqCst);
    let cancel = held.cancel.clone();
    let data = data_dir(&app)?;
    allow_thumbs(&app, &data);
    let window = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _running = running;
        // (what this writes in the folder is not read again by the watcher meanwhile)
        let _held = folder::watch::hold();
        let password = password_for(&data, &address, password)?;
        taking::take(&data, &address, &password, shelves.as_deref(), now_secs(), &cancel, &|came| {
            let _ = match came {
                Came::Library(view) => {
                    let _turn = SMALL_FILES.lock().unwrap_or_else(PoisonError::into_inner);
                    if let Err(error) = settings::set_secret(&data, Secret::TakingPassword, Some(password.clone())) {
                        crate::faults::note_error("taking", &error);
                    }
                    window.emit("taking-view", view)
                }
                Came::Books(changed) => window.emit("library-changed", changed),
                Came::Progress(progress) => window.emit("taking-progress", progress),
            };
        })
    })
    .await
    .map_err(join_error)?
}

#[tauri::command]
pub fn taking_cancel(held: State<'_, TakingHeld>) {
    held.cancel.store(true, Ordering::SeqCst);
}

/// Forgets the computer and its password. The books stay.
#[tauri::command]
pub async fn taking_forget(app: AppHandle) -> AppResult<TakingState> {
    in_turn(data_dir(&app), |data| {
        settings::set_secret(data, Secret::TakingPassword, None)?;
        taking::forget(data)?;
        Ok(state_of(data))
    })
    .await
}
