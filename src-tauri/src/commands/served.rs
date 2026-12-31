//! The library given to the house: its settings and its state (docs/NETWORK.md, "The contract
//! between the Rust and the window"). The server itself is in `served`.

use crate::device::shelf::{self, KnownReader};
use crate::device::{self, Device, kobo_sync};
use crate::error::{AppError, AppResult};
use crate::folder::index::{self, Changed};
use crate::served::{ServedState, Server, Told};
use crate::{data_dir, folder, in_turn, library_folder, now_secs, settings};
use std::path::Path;
use std::sync::OnceLock;
use tauri::{AppHandle, Emitter, Manager, State};

/// The application's server, made the first time it is asked for: by the application's start, or by
/// the window when it is quicker.
#[derive(Default)]
pub struct ServedHeld(OnceLock<Server>);

/// The server of this data folder. What it says goes to the window as the event "served-state"; the
/// books whose card it wrote, as "library-changed"; an e-reader that synced, as "readers-changed".
fn server_of<'a>(app: &AppHandle, held: &'a ServedHeld, data: &Path) -> &'a Server {
    held.0.get_or_init(|| {
        let window = app.clone();
        let only_at = std::env::var("ARMARIUS_SERVE_AT").ok().filter(|at| !at.is_empty());
        let of = data.to_path_buf();
        Server::new(data, only_at, move |told| {
            let _ = match told {
                Told::State(state) => window.emit("served-state", state),
                Told::Readers => window.emit("readers-changed", ()),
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
            follow(server_of(&handle, &handle.state::<ServedHeld>(), data), &settings::load(data));
        }
        Ok(())
    })));
}

/// The server as the settings now say.
fn follow(server: &Server, current: &settings::Settings) {
    server.allow(&current.served_networks);
    server.follow(&current.served, current.served_password.as_deref());
}

/// At its end.
pub(crate) fn stop(app: &AppHandle) {
    if let Some(server) = app.state::<ServedHeld>().0.get() {
        server.stop();
    }
}

/// Saves what is given, to whom, and the password (`null` keeps the one saved, an empty one removes
/// it), then opens or closes the port. Turned off, it is closed before anything else, whatever
/// becomes of the settings' file. Turned on for the house's network, or that reach chosen while it is
/// on, it is given on the network this computer is then on, and on no other (`served_here` adds one).
/// `servedNoPassword`: turned on without one, nothing being changed.
#[tauri::command]
pub async fn set_served(app: AppHandle, served: settings::Served, password: Option<String>) -> AppResult<settings::PublicSettings> {
    in_turn(data_dir(&app), move |data| {
        let held = app.state::<ServedHeld>();
        let server = server_of(&app, &held, data);
        if !served.on {
            server.stop();
        }
        let begins = served.on_a_network() && !settings::load_file(data).served.on_a_network();
        let mut current = settings::set_served(data, served, password)?;
        if begins {
            current = settings::set_served_network(data, server.network_here(), false)?;
        }
        follow(server, &current);
        Ok(settings::public(&current))
    })
    .await
}

/// The library given on the network this computer is on now, too: the user says so in the window.
/// `servedNoNetwork`: Armarius recognises none.
#[tauri::command]
pub async fn served_here(app: AppHandle) -> AppResult<ServedState> {
    in_turn(data_dir(&app), move |data| {
        let held = app.state::<ServedHeld>();
        let server = server_of(&app, &held, data);
        let here = server.network_here().ok_or_else(|| AppError::new("servedNoNetwork", ""))?;
        follow(server, &settings::set_served_network(data, Some(here), true)?);
        Ok(server.state())
    })
    .await
}

/// Makes a Kobo sync with Armarius, with the books of this shelf (`null`: the whole library), or puts
/// its settings back. Either writes the reader's settings file, so the reader has to be plugged in;
/// another shelf alone does not. Turned on again, plugged in, it is given the address of today.
#[tauri::command]
pub async fn reader_sync(app: AppHandle, key: String, on: bool, shelf: Option<String>) -> AppResult<KnownReader> {
    in_turn(data_dir(&app), move |data| {
        let address = app.state::<ServedHeld>().0.get().and_then(Server::for_a_reader);
        let plugged = device::detect(data).into_iter().find(|device| device.key == key);
        sync_reader(data, &key, on, shelf.as_deref(), address.as_deref(), plugged.as_ref(), now_secs())
    })
    .await
}

fn sync_reader(data: &Path, key: &str, on: bool, shelf: Option<&str>, address: Option<&str>, plugged: Option<&Device>, now: i64) -> AppResult<KnownReader> {
    let library = library_folder(data)?;
    let known = || shelf::known(&library, data).into_iter().find(|reader| reader.key == key).ok_or_else(|| AppError::new("readerNotThere", key));
    let reader = known()?;
    let not_there = || AppError::new("readerNotThere", &reader.name);
    let was = reader.sync.as_ref().ok_or_else(|| AppError::new("readerNotKobo", &reader.name))?;
    match (on, plugged, address) {
        (false, Some(device), _) => kobo_sync::turn_off(data, device, now)?,
        (false, None, _) if kobo_sync::all(data)?.contains_key(key) => return Err(not_there()),
        (false, None, _) => {}
        (true, Some(device), Some(address)) => {
            let marker = folder::read_marker(&library).ok_or_else(|| AppError::new("noLibrary", ""))?;
            kobo_sync::turn_on(data, device, address, &marker.id, shelf, now)?;
        }
        // (the same shelf asked again is the address written anew: that needs the reader)
        (true, ..) if was.on && was.shelf.as_deref() != shelf => {
            kobo_sync::set_shelf(data, key, shelf)?;
        }
        (true, _, None) => return Err(AppError::new("servedOff", "")),
        (true, None, _) => return Err(not_there()),
    }
    known()
}

/// Whether the port is open, where it is reached, and who called today.
#[tauri::command]
pub async fn served_state(app: AppHandle, held: State<'_, ServedHeld>) -> AppResult<ServedState> {
    Ok(server_of(&app, &held, &data_dir(&app)?).state())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::kobo_sync::tests::{SETTINGS, kobo, settings_of};
    use crate::folder::index;
    use std::fs;

    const HERE: Option<&str> = Some("http://127.0.0.1:8380");

    #[test]
    fn a_kobo_is_turned_on_plugged_in_and_its_shelf_changed_without_it() {
        let (root, device) = kobo("command");
        let (library, data) = (root.join("library"), root.join("data"));
        folder::ensure_marker(&library, 0).unwrap();
        crate::library::write_config(&data, &crate::library::Config { calibre_library: String::new(), imported_at: 0, library_folder: Some(library.to_string_lossy().into_owned()) }).unwrap();
        index::scan(&library, &data, |_, _| {}).unwrap();
        let readers = library.join(".armarius").join("readers");
        fs::create_dir_all(&readers).unwrap();
        for (key, profile) in [(device.key.as_str(), "kobo"), ("k", "kindle")] {
            fs::write(readers.join(format!("{key}.json")), format!("{{\"key\":\"{key}\",\"name\":\"One\",\"profile\":\"{profile}\"}}")).unwrap();
        }
        let ask = |key: &str, on: bool, shelf: Option<&str>, address: Option<&str>, plugged: bool| sync_reader(&data, key, on, shelf, address, plugged.then_some(&device), 0);
        let how = |reader: AppResult<KnownReader>| reader.map(|reader| reader.sync.map(|sync| (sync.on, sync.shelf))).map_err(|error| error.code);
        let key = device.key.as_str();

        assert_eq!(how(ask("nobody", true, None, HERE, true)), Err("readerNotThere"));
        assert_eq!(how(ask("k", true, None, HERE, true)), Err("readerNotKobo"));
        assert_eq!(how(ask(key, true, None, None, true)), Err("servedOff"));
        assert_eq!(how(ask(key, true, None, HERE, false)), Err("readerNotThere"));
        assert_eq!(how(ask(key, false, None, None, false)), Ok(Some((false, None))));
        assert_eq!(settings_of(&device), SETTINGS);

        assert_eq!(how(ask(key, true, Some("s"), HERE, true)), Ok(Some((true, Some("s".into())))));
        assert_ne!(settings_of(&device), SETTINGS);
        // another shelf, the reader away and the server off
        assert_eq!(how(ask(key, true, None, None, false)), Ok(Some((true, None))));
        // the address written anew is never said done when it was not
        assert_eq!(how(ask(key, true, None, HERE, false)), Err("readerNotThere"));
        assert_eq!(how(ask(key, true, None, None, true)), Err("servedOff"));
        assert_eq!(how(ask(key, false, None, None, false)), Err("readerNotThere"));
        assert_eq!(how(ask(key, false, None, None, true)), Ok(Some((false, None))));
        assert_eq!(settings_of(&device), SETTINGS);
        index::close(&data);
        let _ = fs::remove_dir_all(&root);
    }
}
