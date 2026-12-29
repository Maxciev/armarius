//! The library given to the house: its settings and its state (docs/NETWORK.md, "The contract
//! between the Rust and the window"). The server itself is in `served`.

use crate::error::AppResult;
use crate::folder::index::{self, Changed};
use crate::served::{ServedState, Server, Told};
use crate::{data_dir, in_turn, settings};
use std::path::Path;
use std::sync::OnceLock;
use tauri::{AppHandle, Emitter, Manager, State};

/// The application's server, made the first time it is asked for: by the application's start, or by
/// the window when it is quicker.
#[derive(Default)]
pub struct ServedHeld(OnceLock<Server>);

/// The server of this data folder. What it says goes to the window as the event "served-state"; the
/// books whose card it wrote, as "library-changed".
fn server_of<'a>(app: &AppHandle, held: &'a ServedHeld, data: &Path) -> &'a Server {
    held.0.get_or_init(|| {
        let window = app.clone();
        let only_at = std::env::var("ARMARIUS_SERVE_AT").ok().filter(|at| !at.is_empty());
        let of = data.to_path_buf();
        Server::new(data, only_at, move |told| {
            let _ = match told {
                Told::State(state) => window.emit("served-state", state),
                Told::Books(ids) => window.emit("library-changed", Changed { books: index::books(&of, &ids).unwrap_or_default(), ..Default::default() }),
            };
        })
    })
}

/// At the application's start: the server, when the user turned it on. (The secure store is asked
/// for the password only then.)
pub(crate) fn start(app: &AppHandle) {
    let handle = app.clone();
    drop(tauri::async_runtime::spawn(in_turn(data_dir(app), move |data| {
        if settings::load_file(data).served.on {
            let current = settings::load(data);
            server_of(&handle, &handle.state::<ServedHeld>(), data).follow(&current.served, current.served_password.as_deref());
        }
        Ok(())
    })));
}

/// At its end.
pub(crate) fn stop(app: &AppHandle) {
    if let Some(server) = app.state::<ServedHeld>().0.get() {
        server.stop();
    }
}

/// Saves what is given, to whom, and the password (`null` keeps the one saved, an empty one removes
/// it), then opens or closes the port. Turned off, it is closed before anything else, whatever
/// becomes of the settings' file. `servedNoPassword`: turned on without one, nothing being changed.
#[tauri::command]
pub async fn set_served(app: AppHandle, served: settings::Served, password: Option<String>) -> AppResult<settings::PublicSettings> {
    in_turn(data_dir(&app), move |data| {
        let held = app.state::<ServedHeld>();
        let server = server_of(&app, &held, data);
        if !served.on {
            server.stop();
        }
        let current = settings::set_served(data, served, password)?;
        server.follow(&current.served, current.served_password.as_deref());
        Ok(settings::public(&current))
    })
    .await
}

/// Whether the port is open, where it is reached, and who called today.
#[tauri::command]
pub async fn served_state(app: AppHandle, held: State<'_, ServedHeld>) -> AppResult<ServedState> {
    Ok(server_of(&app, &held, &data_dir(&app)?).state())
}
