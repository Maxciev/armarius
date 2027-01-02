/// The allocator of the whole program, the window's side and the examples' alike: mimalloc keeps
/// what a thread frees for its next allocation. With the system's, each thumbnail took the buffers
/// of its decoded cover from the system and gave them back (some 1.5 MB), which spent a third of
/// the thumbnails' time in the system's own code, more as the process aged: at 100,000 books a
/// reading after the first made its thumbnails three times slower than the first.
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// Gives the system back what was freed and mimalloc keeps for the next allocations: after a large
/// work done once, which would leave it held while the program stays open. The release watch's
/// results measured against 100,000 books take some 240 MB on their way (the series and their
/// authors' other books), and a first reading of the folder more: mimalloc kept them, and the
/// program held 160 to 370 MB once open instead of 50 (session 44). mimalloc gives back only the
/// pages of the thread that asks: this one at once, and each of rayon's threads, where the
/// readings do most of their work, when it is free (this thread does not wait for them).
pub(crate) fn give_back() {
    give_back_here();
    rayon::spawn_broadcast(|_| give_back_here());
}

/// `give_back`, of this thread's pages alone.
pub(crate) fn give_back_here() {
    unsafe extern "C" {
        fn mi_collect(force: bool);
    }
    // SAFETY: mimalloc's own function, which only gives back pages no allocation holds
    unsafe { mi_collect(true) }
}

pub mod avif;
pub mod bookfile;
pub mod calibre;
mod commands;
#[cfg(desktop)]
pub mod connector;
pub mod convert;
#[cfg(desktop)]
pub mod desktop;
pub mod device;
pub mod dictionary;
pub mod discover;
pub mod durable;
pub mod error;
pub mod faults;
pub mod folder;
pub mod fonts;
pub mod hardcover_auth;
pub mod library;
pub mod mail;
#[cfg(desktop)]
pub mod migrate;
#[cfg(any(target_os = "linux", test))]
pub mod mounts;
pub mod net;
pub mod oauth;
#[cfg(desktop)]
pub mod profile;
pub mod reading;
pub mod releases;
pub mod series_search;
#[cfg(desktop)]
pub mod served;
pub mod settings;
pub mod setup;
pub mod sorting;
pub mod stores;
pub mod taking;
pub mod titles;
pub mod vault;
#[cfg(windows)]
mod window_picture;
#[cfg(windows)]
mod window_pinch;
#[cfg(desktop)]
pub mod window_place;
pub mod z3950;

use error::{AppError, AppResult};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use tauri::{AppHandle, Emitter, Manager, State};

/// Armarius's data folder. The ARMARIUS_DATA_DIR variable selects another one
/// (tests, portable mode); otherwise the system's application data folder.
fn data_dir(app: &AppHandle) -> AppResult<PathBuf> {
    if let Some(dir) = std::env::var_os("ARMARIUS_DATA_DIR").filter(|d| !d.is_empty()) {
        return Ok(PathBuf::from(dir));
    }
    app.path().app_data_dir().map_err(AppError::io)
}

/// Lets the interface display the thumbnails of this folder, and only those.
fn allow_thumbs(app: &AppHandle, data: &Path) {
    let scope = app.asset_protocol_scope();
    let _ = scope.allow_directory(library::thumbs_dir(data), false);
    // (and the sharp thumbnails, in their folder within it)
    let _ = scope.allow_directory(library::sharp_dir(data), false);
}

fn join_error(e: impl std::fmt::Display) -> AppError {
    AppError::new("internal", e)
}

/// Held by the commands that read and write the small files the window changes as the reader goes
/// (the settings and the keys, the reading's notes, a batch's choices, the readers and devices
/// known): they run off the window's thread, and one at a time among themselves, as they did on
/// it, so that two of them never read the same file and write it over each other.
static SMALL_FILES: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Runs `work` on the data folder off the window's thread, in its turn among the commands of the
/// small files (`SMALL_FILES`). The command returns at once to the window's thread while the disk,
/// or the system's secure store, is busy.
async fn in_turn<T: Send + 'static>(data: AppResult<PathBuf>, work: impl FnOnce(&Path) -> AppResult<T> + Send + 'static) -> AppResult<T> {
    let data = data?;
    tauri::async_runtime::spawn_blocking(move || {
        let _turn = SMALL_FILES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        work(&data)
    })
    .await
    .map_err(join_error)?
}

/// A job's "running" mark, up for as long as this lives. It comes down when this is dropped,
/// whatever ends the job: its end, an early return, a failure or a panic (the release is built to
/// unwind). Each job moves it into the work it starts, so the mark is up exactly while that work
/// runs, even if the window stops waiting for it.
struct Running(Arc<AtomicBool>);

impl Running {
    /// Puts the mark up; None when it is up already (the job is running).
    fn start(mark: &Arc<AtomicBool>) -> Option<Running> {
        (!mark.swap(true, Ordering::SeqCst)).then(|| Running(mark.clone()))
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// The library imported earlier, or nothing on first launch: its folder, how many books it holds,
/// whether its folder is watched. Not its books: the window asks the index for the numbers of
/// what it shows (`library_ask`) and the lines of what it draws (`library_lines`).
#[tauri::command]
async fn get_library(app: AppHandle) -> AppResult<Option<library::LibraryView>> {
    let data = data_dir(&app)?;
    allow_thumbs(&app, &data);
    let opened = data.clone();
    let mut view = tauri::async_runtime::spawn_blocking(move || library::load(&opened)).await.map_err(join_error)??;
    if let Some(failed) = view.as_ref().and_then(|view| view.reading_failed.as_ref()) {
        faults::note_error("reading", failed);
    }
    if let Some(view) = view.as_mut() {
        view.watch = if view.folder_reachable { start_watching(&app, &data).await? } else { Some(folder::watch::WatchState::not_watched(AppError::new("libraryUnreachable", &view.folder))) };
    }
    Ok(view)
}

/// How long the opening of the library waits for its watching to start.
const WATCH_WAIT: std::time::Duration = std::time::Duration::from_millis(500);

/// Watches the library folder (`watch_folder`) out of the way of the window: Linux is told each
/// folder one by one, which takes half a minute for 100,000 books on a computer just started. A
/// start that takes longer than `WATCH_WAIT` gives nothing here, and its end is told to the window
/// ("library-watch").
async fn start_watching(app: &AppHandle, data: &Path) -> AppResult<Option<folder::watch::WatchState>> {
    // (a phone's books are in Armarius's own folder, where no one else writes: it is not watched)
    if cfg!(mobile) {
        return Ok(None);
    }
    let (app, data) = (app.clone(), data.to_path_buf());
    let emitter = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        in_time(
            WATCH_WAIT,
            "library-watch-start",
            move || watch_folder(&app, &data),
            move |state| {
                let _ = emitter.emit("library-watch", state);
            },
        )
    })
    .await
    .map_err(join_error)
}

/// What `work` gives, when it is done within `wait`; else nothing, and `late` is given it once it
/// is. One of the two, never both.
fn in_time<T: Send + 'static>(wait: std::time::Duration, name: &str, work: impl FnOnce() -> T + Send + 'static, late: impl FnOnce(T) + Send + 'static) -> Option<T> {
    // (with no room in the channel, what is sent has been taken, or comes back)
    let (send, done) = std::sync::mpsc::sync_channel(0);
    let started = std::thread::Builder::new().name(name.into()).spawn(move || {
        if let Err(std::sync::mpsc::SendError(given)) = send.send(work()) {
            late(given);
        }
    });
    started.ok()?;
    done.recv_timeout(wait).ok()
}

/// The release watch's results that a check measured against the books it went through, kept for
/// the window, which asks them once told the check is over: the library is not read again for
/// them. Taken by that question. Only the results are kept: the books read for them go with the
/// thread that read them, and the memory with them (`give_back`).
#[derive(Default)]
struct ResultsKept(std::sync::Mutex<Option<releases::Store>>);

impl ResultsKept {
    fn keep(&self, results: Option<releases::Store>) {
        *self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = results;
    }

    fn take(&self) -> Option<releases::Store> {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take()
    }
}

/// The library folder watched (see `folder::watch`), when it can be.
#[derive(Default)]
struct FolderWatch(std::sync::Mutex<Option<folder::watch::Watching>>);

/// Watches the library folder, if it is not watched already: what comes, changes or goes in it
/// from outside reaches the window as "library-changed" events (the fields of one's own as
/// "fields-changed"), and the watching's state as
/// "library-watch" events each time it changes (a reading failed, the folder went). Another
/// library stops the watching of the one before; a folder that cannot be watched is tried again
/// at the next opening of the library. Says whether the folder is watched, and if not why.
fn watch_folder(app: &AppHandle, data: &Path) -> folder::watch::WatchState {
    use folder::watch::{Told, WatchState};
    let folder = match library_folder(data) {
        Ok(folder) => folder,
        Err(why) => return WatchState::not_watched(why),
    };
    let state = app.state::<FolderWatch>();
    let mut watching = state.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(watched) = watching.as_ref().filter(|w| w.folder() == folder && !w.broken()) {
        return watched.state();
    }
    *watching = None;
    let emitter = app.clone();
    let started = folder::watch::watch(&folder, data, folder::watch::Timing::default(), move |told| {
        let _ = match told {
            Told::Changed(changed) => emitter.emit("library-changed", changed),
            Told::Notes(books) => emitter.emit("notes-changed", books),
            Told::Reached => emitter.emit("places-changed", ()),
            Told::Fields => emitter.emit("fields-changed", ()),
            Told::Shelves => emitter.emit("shelves-changed", ()),
            Told::State(state) => {
                for fault in [&state.not_watched, &state.reading_failed].into_iter().flatten() {
                    faults::note_error("watch", fault);
                }
                emitter.emit("library-watch", state)
            }
        };
    });
    match started {
        Ok(watched) => watching.insert(watched).state(),
        Err(error) => {
            let refused = AppError::new("watchRefused", format!("{}: {error}", folder.display()));
            faults::note_error("watch", &refused);
            WatchState::not_watched(refused)
        }
    }
}

// ---------------------------------------------------------------- Updates

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AppInfo {
    version: String,
    /// False for a build that does not know where its updates are published, or how to check
    /// that they are genuine (a development build): it never looks for one.
    updates: bool,
    /// On a phone, which opens no folder: its library is taken from a computer (`taking`).
    /// `ARMARIUS_AS_PHONE` says so on a computer, for a run to show what a phone does.
    phone: bool,
}

#[tauri::command]
fn app_info(app: AppHandle) -> AppInfo {
    let updater = app.config().plugins.0.get("updater");
    let known = |key: &str| updater.and_then(|u| u.get(key));
    let updates = cfg!(desktop) && known("pubkey").and_then(|k| k.as_str()).is_some_and(|k| !k.trim().is_empty()) && known("endpoints").and_then(|e| e.as_array()).is_some_and(|e| !e.is_empty());
    AppInfo { version: app.package_info().version.to_string(), updates, phone: cfg!(mobile) || std::env::var_os("ARMARIUS_AS_PHONE").is_some_and(|said| said == "1") }
}

// ---------------------------------------------------------------- The journal of faults

/// The journal of faults as it is (see `faults`), for the user to copy and send if they choose.
#[tauri::command]
async fn faults_text(app: AppHandle) -> AppResult<String> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || faults::read(&data)).await.map_err(join_error)
}

/// Shows the journal of faults in the system's file manager: the file chosen in its folder, or
/// the data folder while the journal has nothing in it.
#[tauri::command]
fn open_faults_folder(app: AppHandle) -> AppResult<()> {
    use tauri_plugin_opener::OpenerExt;
    let data = data_dir(&app)?;
    let journal = faults::file(&data);
    let shown = if journal.is_file() { app.opener().reveal_item_in_dir(&journal) } else { app.opener().open_path(data.to_string_lossy(), None::<&str>) };
    shown.map_err(AppError::io)
}

/// What Armarius ships with and under what licence: `LICENCES.txt`, written by
/// `scripts/licences.mjs`, read from the program's resources (beside it on Windows, in
/// `Contents/Resources` on a Mac), or from the source tree while developing. Settings › About.
#[tauri::command]
async fn licences_text<R: tauri::Runtime>(app: AppHandle<R>) -> AppResult<String> {
    let mut places = Vec::new();
    if let Ok(dir) = app.path().resource_dir() {
        places.push(dir.join("LICENCES.txt"));
    }
    if cfg!(any(debug_assertions, test)) {
        places.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("LICENCES.txt"));
    }
    tauri::async_runtime::spawn_blocking(move || {
        let file = places.iter().find(|p| p.is_file()).ok_or_else(|| AppError::io("LICENCES.txt is not beside the program"))?;
        std::fs::read_to_string(file).map_err(AppError::from)
    })
    .await
    .map_err(join_error)?
}

/// The window's setup written where the user said in the system's dialog (see `setup`); answers the file.
#[tauri::command]
async fn setup_save(path: PathBuf, text: String) -> AppResult<PathBuf> {
    tauri::async_runtime::spawn_blocking(move || setup::save(&path, &text)).await.map_err(join_error)?
}

// ---------------------------------------------------------------- Armarius's own library

/// What the configuration says of the library.
fn configured(data: &Path) -> AppResult<library::Config> {
    library::read_config(data).ok_or_else(|| AppError::new("noLibrary", ""))
}

fn library_folder(data: &Path) -> AppResult<PathBuf> {
    configured(data)?.library_folder.map(PathBuf::from).ok_or_else(|| AppError::new("noLibraryFolder", ""))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Rescan {
    view: library::LibraryView,
    report: folder::index::ScanReport,
}

/// Reads the library folder again: books added, changed or removed by another device or by hand.
/// How far it is goes to the window as the opening's reading does ("library-reading" events).
#[tauri::command]
async fn rescan_library(app: AppHandle) -> AppResult<Rescan> {
    let data = data_dir(&app)?;
    let read = data.clone();
    let emitter = app.clone();
    let mut rescan = tauri::async_runtime::spawn_blocking(move || {
        let (rescan, done) = rescan(&read, |step| {
            let _ = emitter.emit("library-reading", step);
        })?;
        tell_together(&emitter, done);
        Ok::<_, AppError>(rescan)
    })
    .await
    .map_err(join_error)??;
    // (a folder that came back, a disk plugged in again, is watched again)
    rescan.view.watch = start_watching(&app, &data).await?;
    Ok(rescan)
}

/// The work of "Read the folder again": the whole folder read (thumbnails made before it ends),
/// each step told to `progress`, what it found two versions of put together, then the library as
/// the window shows it.
fn rescan(data: &Path, progress: impl Fn(library::Progress) + Sync) -> AppResult<(Rescan, folder::together::Done)> {
    let library = library_folder(data)?;
    let mut report = folder::index::scan_in_steps(&library, data, folder::index::Thumbs::Now, progress)?;
    let done = put_together(data, &library);
    report.conflicts.retain(|path| library.join(path).is_file());
    let view = library::load(data)?.ok_or_else(|| AppError::new("noLibrary", ""))?;
    Ok((Rescan { view, report }, done))
}

#[cfg(desktop)]
#[derive(Default)]
struct AdoptState {
    running: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
}

/// What the folder chosen as the library holds: a calibre library, book files, an Armarius
/// library, nothing. Nothing is changed.
#[cfg(desktop)]
#[tauri::command]
async fn library_inspect(target: String) -> AppResult<folder::adopt::Found> {
    tauri::async_runtime::spawn_blocking(move || folder::adopt::inspect(Path::new(&target))).await.map_err(join_error)?
}

/// The custom columns of calibre's that are not the cycle, each with the field it becomes or became,
/// for as long as calibre's database is in the library's folder (Settings › My library); none
/// otherwise. Nothing is changed.
#[cfg(desktop)]
#[tauri::command]
async fn calibre_columns(app: AppHandle) -> AppResult<Vec<calibre::Column>> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || Ok(folder::columns::list(&library_folder(&data)?))).await.map_err(join_error)?
}

/// The folders likely to hold a library, proposed at the first opening: calibre's first, then
/// the folders of books and the Armarius libraries near the user's own folders. Nothing is changed.
#[cfg(desktop)]
#[tauri::command]
async fn library_proposed(app: AppHandle) -> AppResult<Vec<folder::proposed::Proposed>> {
    let path = app.path();
    let places = folder::proposed::Places::of_this_computer(path.home_dir().ok(), path.document_dir().ok(), path.config_dir().ok());
    tauri::async_runtime::spawn_blocking(move || folder::proposed::proposed(&places)).await.map_err(join_error)
}

/// Makes the folder this device's library, where it is: cards are written next to the books of
/// a calibre library, loose book files get a folder of their own. Nothing is copied or deleted.
/// Progress arrives as "library-adopt" events; the library, before its first card is written, as
/// a "library-adopt-view" event, and its books as they are taken in as "library-changed" events,
/// as changes from outside do (session N3 of the audit). `columns`: the labels of calibre's custom
/// columns to bring in with the books, as fields of one's own; none when absent.
#[cfg(desktop)]
#[tauri::command]
async fn library_adopt(app: AppHandle, state: State<'_, AdoptState>, target: String, columns: Option<Vec<String>>) -> AppResult<folder::adopt::Report> {
    let Some(running) = Running::start(&state.running) else {
        return Err(AppError::new("alreadyRunning", ""));
    };
    state.cancel.store(false, Ordering::SeqCst);
    let data = data_dir(&app)?;
    allow_thumbs(&app, &data);
    let cancel = state.cancel.clone();
    let emitter = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let _running = running;
        // (what this writes in the folder is not read again by the watcher meanwhile)
        let _held = folder::watch::hold();
        folder::adopt::adopt_with(
            &data,
            Path::new(&target),
            &columns.unwrap_or_default(),
            now_secs(),
            &cancel,
            |p| {
                let _ = emitter.emit("library-adopt", p);
            },
            |came| {
                let _ = match came {
                    folder::adopt::Came::Library(view) => emitter.emit("library-adopt-view", view),
                    folder::adopt::Came::Books(books) => emitter.emit("library-changed", folder::index::Changed { books, ..Default::default() }),
                };
            },
        )
    })
    .await
    .map_err(join_error);
    result?
}

#[cfg(desktop)]
#[tauri::command]
fn cancel_library_adopt(state: State<'_, AdoptState>) {
    state.cancel.store(true, Ordering::SeqCst);
}

/// Counts the books among the paths given (files, or folders searched for books), touching
/// nothing: the window asks before a whole folder is moved into the library.
#[tauri::command]
async fn library_add_look(app: AppHandle, paths: Vec<String>) -> AppResult<folder::add::Look> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
        Ok(folder::add::look(&library_folder(&data)?, &paths, &device::keeping(&data)))
    })
    .await
    .map_err(join_error)?
}

/// Moves book files (or the books found in folders) into the library: each is copied to its
/// place, checked, and only then taken away from where it was. Files on an e-reader stay on it.
/// Progress arrives as "library-add" events.
#[tauri::command]
async fn library_add(app: AppHandle, paths: Vec<String>) -> AppResult<folder::add::AddReport> {
    let data = data_dir(&app)?;
    let emitter = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
        // (what this writes in the folder is not read again by the watcher meanwhile)
        let _held = folder::watch::hold();
        let readers = device::keeping(&data);
        folder::add::add_moving(&library_folder(&data)?, &data, &paths, &readers, now_secs(), |done, total| {
            let _ = emitter.emit("library-add", (done, total));
        })
    })
    .await
    .map_err(join_error)?
}

// ---------------------------------------------------------------- Books opened with Armarius

/// Book files the system gave Armarius ("Open with", a double click): they wait here until the
/// window asks for them, and nothing is done with them before the user says so.
#[derive(Default)]
struct OpenedState {
    files: std::sync::Mutex<Vec<String>>,
}

/// The book files among the arguments Armarius was started with.
fn book_arguments(args: impl IntoIterator<Item = String>) -> Vec<String> {
    args.into_iter().filter(|arg| !arg.starts_with('-') && Path::new(arg).is_file() && bookfile::format_of(Path::new(arg)).is_some()).collect()
}

/// The book files opened with Armarius since the window last asked.
#[tauri::command]
fn opened_files(state: State<'_, OpenedState>) -> Vec<String> {
    std::mem::take(&mut *state.files.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
}

// ---------------------------------------------------------------- One book

/// Everything known about one book.
#[tauri::command]
async fn book_details(app: AppHandle, id: i64) -> AppResult<folder::edit::Details> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || folder::edit::details(&library_folder(&data)?, &data, id)).await.map_err(join_error)?
}

/// The book's cover at full size, as the bytes of the image file.
#[tauri::command]
async fn book_cover(app: AppHandle, id: i64) -> AppResult<tauri::ipc::Response> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || Ok(tauri::ipc::Response::new(folder::edit::cover(&library_folder(&data)?, &data, id)?))).await.map_err(join_error)?
}

/// The sharp thumbnails of the covers the window draws taller than their first thumbnail, asked
/// once the wall stopped (see `library::sharp_thumbs`). A question supersedes the one before: what
/// that one had still to make is not made (its books are answered `height: null`).
#[tauri::command]
async fn covers_sharp(app: AppHandle, asks: Vec<library::SharpAsk>) -> AppResult<Vec<library::Sharp>> {
    static ASKED: AtomicU64 = AtomicU64::new(0);
    let this = ASKED.fetch_add(1, Ordering::SeqCst) + 1;
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || library::sharp_thumbs(&library_folder(&data)?, &data, &asks, &|| ASKED.load(Ordering::SeqCst) == this)).await.map_err(join_error)?
}

/// Notes a gesture in the journal of gestures (`folder/undo.rs`), what Ctrl+Z takes back. A
/// journal that cannot be written loses the gesture's Ctrl+Z, never the gesture: the fault is
/// noted, and the command's answer stands.
fn note_gesture(data: &Path, library: &Path, kind: folder::undo::Kind, count: usize, name: &str, ways: Vec<folder::undo::Way>) {
    let what = folder::undo::What { kind, count, name: name.to_string() };
    if let Err(fault) = folder::undo::record(data, library, what, ways, now_secs()) {
        faults::note_error("gestures", &fault);
    }
}

/// Runs a writer of one book that notes how its change is taken back, and notes it as a gesture
/// of `kind`, named by the book's title.
async fn one_gesture(
    app: &AppHandle,
    kind: folder::undo::Kind,
    write: impl FnOnce(&Path, &Path, &mut Vec<folder::undo::Way>) -> AppResult<calibre::Book> + Send + 'static,
) -> AppResult<calibre::Book> {
    let data = data_dir(app)?;
    tauri::async_runtime::spawn_blocking(move || noted(&library_folder(&data)?, &data, kind, write)).await.map_err(join_error)?
}

/// Writes, and notes what was written: of a gesture that failed too, when it had written something
/// before it did.
fn noted(library: &Path, data: &Path, kind: folder::undo::Kind, write: impl FnOnce(&Path, &Path, &mut Vec<folder::undo::Way>) -> AppResult<calibre::Book>) -> AppResult<calibre::Book> {
    let mut ways = Vec::new();
    let written = write(library, data, &mut ways);
    match (&written, ways.first().map(folder::undo::title_of)) {
        (Ok(book), _) => note_gesture(data, library, kind, 1, &book.title, ways),
        (Err(_), Some(title)) => note_gesture(data, library, kind, 1, &title, ways),
        (Err(_), None) => {}
    }
    written
}

/// Writes an edit made by hand into the book's card; the earlier card is kept.
#[tauri::command]
async fn book_update(app: AppHandle, id: i64, edit: folder::edit::Edit) -> AppResult<calibre::Book> {
    one_gesture(&app, folder::undo::Kind::Edit, move |library, data, ways| folder::edit::update_noted(library, data, id, &edit, now_secs(), ways)).await
}

/// Gives the book an image picked by the user as its cover; the earlier cover is kept.
#[tauri::command]
async fn book_set_cover(app: AppHandle, id: i64, path: String) -> AppResult<calibre::Book> {
    one_gesture(&app, folder::undo::Kind::Cover, move |library, data, ways| folder::edit::set_cover_noted(library, data, id, Path::new(&path), now_secs(), ways)).await
}

/// The file of an AVIF picture that waits to be decoded, for the window: an "avif-decode" event
/// gave it the number (see `avif.rs`).
#[tauri::command]
async fn avif_picture(id: u64) -> AppResult<tauri::ipc::Response> {
    avif::picture(id).map(tauri::ipc::Response::new).ok_or_else(|| AppError::new("internal", "no picture waits under this number"))
}

/// The window's answer for a picture it was asked to decode: the JPEG is the request's body, as
/// bytes, and the picture's number its `picture` header. An empty body: it could not decode it.
#[tauri::command]
async fn avif_decoded(request: tauri::ipc::Request<'_>) -> AppResult<()> {
    let id = request.headers().get("picture").and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok()).ok_or_else(|| AppError::new("internal", "no picture named"))?;
    let jpeg = match request.body() {
        tauri::ipc::InvokeBody::Raw(bytes) => bytes.clone(),
        // (where the web view cannot send bytes as they are, they come as a list of numbers)
        tauri::ipc::InvokeBody::Json(numbers) => serde_json::from_value(numbers.clone()).unwrap_or_default(),
    };
    avif::answer(id, Some(jpeg).filter(|jpeg| !jpeg.is_empty()));
    Ok(())
}

/// Whether the book's cover can be sharpened here: its size, and whether the engine is on this
/// computer or would have to be downloaded first.
#[cfg(desktop)]
#[tauri::command]
async fn book_enhance_status(app: AppHandle, id: i64) -> AppResult<folder::enhance::Status> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || folder::enhance::status(&library_folder(&data)?, &data, id)).await.map_err(join_error)?
}

/// Whether a cover found online, large in pixels, is worth improving all the same: blurry
/// (enlarged before it got there), or on a white page. It is downloaded to be read.
#[cfg(desktop)]
#[tauri::command]
async fn enhance_candidate_blurry(cover: sorting::Cover) -> AppResult<folder::enhance::Candidate> {
    tauri::async_runtime::spawn_blocking(move || folder::enhance::candidate_worth(&cover, &folder::apply::download_cover)).await.map_err(join_error)?
}

/// The covers being enhanced in the background (see `folder::enhance_queue`).
#[cfg(desktop)]
#[derive(Default)]
struct EnhanceLine(Arc<folder::enhance_queue::Queue>);

/// The line as it is now: what is being done, what waits, what was done.
#[cfg(desktop)]
#[tauri::command]
fn enhance_queue(state: State<'_, EnhanceLine>) -> folder::enhance_queue::View {
    state.0.view()
}

/// Puts covers in the line: each is enlarged four times with Real-ESRGAN, the earlier cover
/// being kept, while the user goes on. With `only_small`, books whose own cover is already large
/// are left out. The engine is downloaded first when it is not here yet, and only when a job
/// says the user agreed; a job that needs it without that fails, and one that does not need it
/// (a cover only taken out of its white page) is done without. The line is told as "enhance-queue" events each time it changes.
#[cfg(desktop)]
#[tauri::command]
async fn enhance_add(app: AppHandle, state: State<'_, EnhanceLine>, jobs: Vec<folder::enhance_queue::Job>, only_small: bool) -> AppResult<folder::enhance_queue::View> {
    let data = data_dir(&app)?;
    let library = library_folder(&data)?;
    let jobs = if only_small {
        let (library, data) = (library.clone(), data.clone());
        tauri::async_runtime::spawn_blocking(move || {
            let ids: Vec<i64> = jobs.iter().map(|job| job.book).collect();
            let small = folder::enhance::small_covers(&library, &data, Some(&ids))?;
            Ok::<_, AppError>(jobs.into_iter().filter(|job| job.cover.is_some() || small.contains(&job.book)).collect::<Vec<_>>())
        })
        .await
        .map_err(join_error)??
    } else {
        jobs
    };
    let queue = state.0.clone();
    for _ in 0..queue.add(folder::enhance_queue::named(&data, jobs)) {
        let (queue, emitter, library, data) = (queue.clone(), app.clone(), library.clone(), data.clone());
        std::thread::spawn(move || {
            let enhance = |job: &folder::enhance_queue::Job, cancel: &AtomicBool, progress: &dyn Fn(folder::enhance::Progress)| {
                let done = folder::enhance::run_job(&library, &data, job, now_secs(), cancel, progress, &folder::apply::download_cover);
                if let Err(error) = &done {
                    faults::note_error("job", &AppError::new(error.code, format!("a cover enlarged (book {}): {}", job.book, error.detail)));
                }
                done
            };
            queue.work(&enhance, &|view| {
                let _ = emitter.emit("enhance-queue", view);
            })
        });
    }
    let view = queue.view();
    let _ = app.emit("enhance-queue", view.clone());
    Ok(view)
}

/// Stops one book's cover, or the whole line when no book is given.
#[cfg(desktop)]
#[tauri::command]
fn enhance_cancel(app: AppHandle, state: State<'_, EnhanceLine>, book: Option<i64>) -> folder::enhance_queue::View {
    state.0.cancel(book);
    let view = state.0.view();
    let _ = app.emit("enhance-queue", view.clone());
    view
}

/// Forgets what the line did, once it is empty.
#[cfg(desktop)]
#[tauri::command]
fn enhance_clear(app: AppHandle, state: State<'_, EnhanceLine>) -> folder::enhance_queue::View {
    state.0.clear();
    let view = state.0.view();
    let _ = app.emit("enhance-queue", view.clone());
    view
}

/// The books of the library whose cover would gain from being enlarged.
#[cfg(desktop)]
#[tauri::command]
async fn enhance_small_covers(app: AppHandle) -> AppResult<Vec<i64>> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || folder::enhance::small_covers(&library_folder(&data)?, &data, None)).await.map_err(join_error)?
}

#[derive(Default)]
struct CoverSearchState {
    /// What stops the search in progress, when there is one.
    cancel: std::sync::Mutex<Option<Arc<AtomicBool>>>,
}

/// Asks the sources that hold cover images about one book. The source being asked arrives as
/// "book-cover-search" events.
#[tauri::command]
async fn book_cover_search(app: AppHandle, state: State<'_, CoverSearchState>, id: i64) -> AppResult<folder::edit::CoverSearch> {
    let cancel = Arc::new(AtomicBool::new(false));
    // a search still running (for another book, or closed) is stopped: only the latest matters
    if let Some(earlier) = state.cancel.lock().unwrap_or_else(std::sync::PoisonError::into_inner).replace(cancel.clone()) {
        earlier.store(true, Ordering::SeqCst);
    }
    let data = data_dir(&app)?;
    let emitter = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let saved = settings::load_for_sources(&data);
        let net = sorting::collect::Net::new(cancel, settings::hardcover_token(&saved), settings::google_books_key(&saved));
        folder::edit::search_covers(&library_folder(&data)?, &data, id, &net, &|source| {
            let _ = emitter.emit("book-cover-search", source);
        })
    })
    .await
    .map_err(join_error)?
}

#[tauri::command]
fn cancel_book_cover_search(state: State<'_, CoverSearchState>) {
    if let Some(cancel) = state.cancel.lock().unwrap_or_else(std::sync::PoisonError::into_inner).as_ref() {
        cancel.store(true, Ordering::SeqCst);
    }
}

/// Gives the book a cover found online; the earlier cover is kept.
#[tauri::command]
async fn book_cover_from_web(app: AppHandle, id: i64, cover: sorting::Cover) -> AppResult<calibre::Book> {
    one_gesture(&app, folder::undo::Kind::Cover, move |library, data, ways| folder::edit::set_cover_from_noted(library, data, id, &cover, now_secs(), &folder::apply::download_cover, ways)).await
}

/// The covers a book has of its own: the one in use, and those kept in reserve.
#[tauri::command]
async fn book_own_covers(app: AppHandle, id: i64) -> AppResult<folder::edit::OwnCovers> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || folder::edit::own_covers(&library_folder(&data)?, &data, id)).await.map_err(join_error)?
}

/// A cover of the reserve at full size, as the bytes of the image file.
#[tauri::command]
async fn book_spare_cover(app: AppHandle, id: i64, name: String) -> AppResult<tauri::ipc::Response> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || Ok(tauri::ipc::Response::new(folder::edit::spare_cover(&library_folder(&data)?, &data, id, &name)?))).await.map_err(join_error)?
}

/// Keeps a cover found online in reserve for a book.
#[tauri::command]
async fn book_cover_reserve(app: AppHandle, id: i64, cover: sorting::Cover) -> AppResult<()> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || folder::edit::reserve_cover(&library_folder(&data)?, &data, id, &cover, &folder::apply::download_cover)).await.map_err(join_error)?
}

/// Makes a cover of the reserve the book's cover; the one it replaces goes into the reserve.
#[tauri::command]
async fn book_use_spare(app: AppHandle, id: i64, name: String) -> AppResult<calibre::Book> {
    one_gesture(&app, folder::undo::Kind::Cover, move |library, data, ways| folder::edit::use_spare_noted(library, data, id, &name, now_secs(), ways)).await
}

/// A cover deleted: the book as it is now, and where the picture went.
#[derive(serde::Serialize)]
struct CoverDeleted {
    book: calibre::Book,
    gone: folder::bin::Gone,
}

/// Deletes the book's cover (`spare` None) or one of its reserve: the picture goes to the recycle
/// bin, or to the library's own, and Ctrl+Z brings it back.
#[tauri::command]
async fn book_delete_cover(app: AppHandle, id: i64, spare: Option<String>) -> AppResult<CoverDeleted> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let library = library_folder(&data)?;
        let mut ways = Vec::new();
        let (book, gone) = folder::edit::delete_cover_noted(&library, &data, id, spare.as_deref(), now_secs(), &folder::bin::system, &mut ways)?;
        note_gesture(&data, &library, folder::undo::Kind::CoverDeleted, 1, &book.title, ways);
        Ok(CoverDeleted { book, gone })
    })
    .await
    .map_err(join_error)?
}

/// Undoes the last change made to the book.
#[tauri::command]
async fn book_undo(app: AppHandle, id: i64) -> AppResult<calibre::Book> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || folder::edit::undo(&library_folder(&data)?, &data, id)).await.map_err(join_error)?
}

/// Removes the book from the library: its folder goes to the system's recycle bin, or to the
/// library's own where the disk has none. Where it went.
#[tauri::command]
async fn book_remove(app: AppHandle, id: i64) -> AppResult<folder::bin::Gone> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let library = library_folder(&data)?;
        let mut ways = Vec::new();
        let gone = folder::edit::remove_noted(&library, &data, id, &folder::bin::system, &mut ways)?;
        let title = match ways.first() {
            Some(folder::undo::Way::Bin { title, .. }) => title.clone(),
            _ => String::new(),
        };
        note_gesture(&data, &library, folder::undo::Kind::Remove, 1, &title, ways);
        Ok(gone)
    })
    .await
    .map_err(join_error)?
}

/// Several books being marked or removed, so that the reader can stop it.
#[derive(Default)]
struct EachState {
    cancel: std::sync::Mutex<Option<Arc<AtomicBool>>>,
}

/// Runs a change of several books chosen in one command that can be stopped between two books
/// (`cancel_books_to_each`; one such change runs at a time, whichever it is), then notes it as
/// one gesture of `kind` in the journal: Ctrl+Z takes back every book it changed, or the part
/// done when it was stopped. How far it is arrives as "books-each" events (books done, books in
/// all), a few times a second.
async fn several_books(
    app: AppHandle,
    state: State<'_, EachState>,
    kind: folder::undo::Kind,
    name: Option<String>,
    run: impl FnOnce(&Path, &Path, &AtomicBool, &dyn Fn(usize, usize)) -> AppResult<folder::edit::EachDone> + Send + 'static,
) -> AppResult<folder::edit::EachDone> {
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut slot = state.cancel.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if slot.is_some() {
            return Err(AppError::new("alreadyRunning", ""));
        }
        *slot = Some(cancel.clone());
    }
    let emitter = app.clone();
    let result = match data_dir(&app) {
        Ok(data) => tauri::async_runtime::spawn_blocking(move || {
            let library = library_folder(&data)?;
            let _held = folder::watch::hold();
            let told = std::sync::Mutex::new(std::time::Instant::now());
            let progress = |done: usize, total: usize| {
                let mut last = told.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                if done == total || last.elapsed() >= std::time::Duration::from_millis(150) {
                    *last = std::time::Instant::now();
                    let _ = emitter.emit("books-each", (done, total));
                }
            };
            let mut done = run(&library, &data, &cancel, &progress)?;
            let title = done.changed.first().map(|b| b.title.clone()).unwrap_or_default();
            let ways = std::mem::take(&mut done.ways);
            let count = folder::undo::Way::books_of(&ways);
            let named = name.unwrap_or_else(|| if count == 1 { title } else { String::new() });
            note_gesture(&data, &library, kind, count, &named, ways);
            Ok(done)
        })
        .await
        .map_err(join_error)
        .and_then(|r| r),
        Err(e) => Err(e),
    };
    *state.cancel.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    result
}

/// Marks the books chosen as read or not read, or removes them (their folders go to the recycle
/// bin, or the library's): see `several_books`.
#[tauri::command]
async fn books_to_each(app: AppHandle, state: State<'_, EachState>, books: Vec<folder::edit::Chosen>, what: folder::edit::ToEach) -> AppResult<folder::edit::EachDone> {
    let kind = match what {
        folder::edit::ToEach::Read => folder::undo::Kind::Read,
        folder::edit::ToEach::Unread => folder::undo::Kind::Unread,
        folder::edit::ToEach::Remove => folder::undo::Kind::Remove,
    };
    several_books(app, state, kind, None, move |library, data, cancel, progress| Ok(folder::edit::to_each(library, data, &books, what, now_secs(), cancel, progress, &folder::bin::system))).await
}

/// Writes the same change into each of the books given, in their order (a series is numbered so),
/// one write a book by the path of an edit by hand: the dialog of the books chosen. Stopped,
/// noted and told as `several_books` says.
#[tauri::command]
async fn books_edit(app: AppHandle, state: State<'_, EachState>, books: Vec<folder::edit::Chosen>, change: folder::edit::Change) -> AppResult<folder::edit::EachDone> {
    several_books(app, state, folder::undo::Kind::EditMany, None, move |library, data, cancel, progress| Ok(folder::edit::edit_each(library, data, &books, &change, now_secs(), cancel, progress)))
        .await
}

/// What renaming the tag `from` to `to` would do: how many books have it, and how many have the new
/// name already (the two tags are then made one). Said before anything is written.
#[tauri::command]
async fn tag_renaming(app: AppHandle, from: String, to: String) -> AppResult<folder::edit::TagRenaming> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || folder::edit::tag_renaming(&data, &from, &to)).await.map_err(join_error)?
}

/// Renames a tag on every book that has it, or makes it one with the tag `to` names: one write a
/// book by the path of an edit by hand, one gesture that Ctrl+Z takes back. Stopped, noted and
/// told as `several_books` says.
#[tauri::command]
async fn tag_rename(app: AppHandle, state: State<'_, EachState>, from: String, to: String) -> AppResult<folder::edit::EachDone> {
    let name = folder::edit::tidy_text(&to);
    several_books(app, state, folder::undo::Kind::TagRenamed, Some(name), move |library, data, cancel, progress| folder::edit::rename_tag(library, data, &from, &to, now_secs(), cancel, progress))
        .await
}

/// Readings being looked at with the BnF's help, or asked of Hardcover or told to it, so that the
/// reader can stop it.
#[derive(Default)]
struct ReadingsState {
    cancel: std::sync::Mutex<Option<Arc<AtomicBool>>>,
    /// What Hardcover would be told, as it was last shown: what is written there is that, and
    /// nothing else (`readings_send`).
    to_send: Arc<std::sync::Mutex<Vec<(i64, releases::hardcover_shelf::Written)>>>,
}

/// Runs a long job on readings, one at a time: it is given its data folder and what stops it.
async fn on_readings<T: Send + 'static>(app: &AppHandle, state: &State<'_, ReadingsState>, job: impl FnOnce(&Path, Arc<AtomicBool>) -> AppResult<T> + Send + 'static) -> AppResult<T> {
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut slot = state.cancel.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if slot.is_some() {
            return Err(AppError::new("alreadyRunning", ""));
        }
        *slot = Some(cancel.clone());
    }
    let result = match data_dir(app) {
        Ok(data) => tauri::async_runtime::spawn_blocking(move || job(&data, cancel)).await.map_err(join_error).and_then(|r| r),
        Err(e) => Err(e),
    };
    *state.cancel.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    result
}

/// What the file another service gives its members would change in the library (`folder/readings/`);
/// nothing is written. `online`: the BnF is asked for the original titles of the books not found;
/// how far it is arrives as "readings-look" events (ISBNs done, in all), and it can be stopped.
/// Without a file, Hardcover is asked for the member's own shelves, through their account
/// ("readings-look": books read, in all).
#[tauri::command]
async fn readings_look(app: AppHandle, state: State<'_, ReadingsState>, path: Option<String>, online: bool) -> AppResult<folder::readings::Look> {
    let emitter = app.clone();
    let progress = move |done: usize, total: usize| {
        let _ = emitter.emit("readings-look", (done, total));
    };
    on_readings(&app, &state, move |data, cancel| {
        let library = library_folder(data)?;
        let Some(path) = path else {
            let token = settings::hardcover_shelves_token(&settings::load_for_sources(data))?;
            return folder::readings::hardcover::look(&library, data, &releases::http::Http::with_cancel(cancel), &token, now_secs(), &progress);
        };
        let net = online.then(|| sorting::collect::Net::new(cancel, None, None));
        folder::readings::look(&library, data, Path::new(&path), net.as_ref(), now_secs(), &progress)
    })
    .await
}

/// What Hardcover would be told of the library's books; it is asked what it has, and nothing is
/// written there ("readings-look" events: books read, in all).
#[tauri::command]
async fn readings_send_look(app: AppHandle, state: State<'_, ReadingsState>) -> AppResult<folder::readings::hardcover::ToSend> {
    let (emitter, shown) = (app.clone(), state.to_send.clone());
    on_readings(&app, &state, move |data, cancel| {
        let token = settings::hardcover_shelves_token(&settings::load_for_sources(data))?;
        let http = releases::http::Http::with_cancel(cancel);
        let mut found = folder::readings::hardcover::to_send(&library_folder(data)?, data, &http, &token, now_secs(), &|done, total| {
            let _ = emitter.emit("readings-look", (done, total));
        })?;
        *shown.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = std::mem::take(&mut found.written);
        Ok(found)
    })
    .await
}

/// One of the books `readings_send_look` showed, chosen.
#[derive(serde::Deserialize)]
struct ToTell {
    id: i64,
}

/// Writes on the member's shelves at Hardcover what `readings_send_look` last showed of these
/// books. How far it is arrives as "readings-send" events (books done, in all); it can be stopped
/// between two books. Nothing of it is taken back by Ctrl+Z.
#[tauri::command]
async fn readings_send(app: AppHandle, state: State<'_, ReadingsState>, books: Vec<ToTell>) -> AppResult<folder::readings::hardcover::Told> {
    let (emitter, shown) = (app.clone(), state.to_send.clone());
    on_readings(&app, &state, move |data, cancel| {
        let token = settings::hardcover_shelves_token(&settings::load_for_sources(data))?;
        // (shown once, sent once: what is there has changed since)
        let shown = std::mem::take(&mut *shown.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
        let chosen: std::collections::HashSet<i64> = books.iter().map(|book| book.id).collect();
        let written: Vec<_> = shown.into_iter().filter(|(id, _)| chosen.contains(id)).map(|(_, written)| written).collect();
        // (a book half told would be shown as finished today: nothing stops it but between two)
        let http = releases::http::Http::once(Arc::new(AtomicBool::new(false)));
        folder::readings::hardcover::send(data, &http, &cancel, &token, &written, now_secs(), &|done, total| {
            let _ = emitter.emit("readings-send", (done, total));
        })
    })
    .await
}

/// Stops asking the BnF (what it said until then is used), or Hardcover, or telling it.
#[tauri::command]
fn cancel_readings_look(state: State<'_, ReadingsState>) {
    if let Some(cancel) = state.cancel.lock().unwrap_or_else(std::sync::PoisonError::into_inner).as_ref() {
        cancel.store(true, Ordering::SeqCst);
    }
}

/// Writes what was chosen among what `readings_look` found, said by the service `kind`: one gesture,
/// which Ctrl+Z takes back. Stopped, noted and told as `several_books` says.
#[tauri::command]
async fn readings_bring(app: AppHandle, state: State<'_, EachState>, books: Vec<folder::readings::Chosen>, kind: folder::readings::Service) -> AppResult<folder::edit::EachDone> {
    let books: Vec<_> = books.iter().map(|b| (folder::edit::Chosen { id: b.id, uuid: b.uuid.clone() }, b.brought())).collect();
    several_books(app, state, folder::undo::Kind::Readings, None, move |library, data, cancel, progress| Ok(folder::edit::bring_each(library, data, &books, kind.name(), now_secs(), cancel, progress)))
        .await
}

/// Stops the books being marked, removed or edited, after the book being done.
#[tauri::command]
fn cancel_books_to_each(state: State<'_, EachState>) {
    if let Some(cancel) = state.cancel.lock().unwrap_or_else(std::sync::PoisonError::into_inner).as_ref() {
        cancel.store(true, Ordering::SeqCst);
    }
}

// ---------------------------------------------------------------- Books found in others

#[derive(Default)]
struct OverlapState {
    running: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
}

/// The books whose text is found in another book (a collection and its stories, the same book
/// under two titles). Books not read yet are read first: how far that is arrives as "overlaps"
/// events (books read, books to read).
#[tauri::command]
async fn overlaps_find(app: AppHandle, state: State<'_, OverlapState>) -> AppResult<folder::overlap::Found> {
    let Some(running) = Running::start(&state.running) else {
        return Err(AppError::new("alreadyRunning", ""));
    };
    state.cancel.store(false, Ordering::SeqCst);
    let cancel = state.cancel.clone();
    let emitter = app.clone();
    let result = match data_dir(&app) {
        Ok(data) => tauri::async_runtime::spawn_blocking(move || {
            let _running = running;
            let last = std::sync::atomic::AtomicUsize::new(0);
            folder::overlap::find(&library_folder(&data)?, &data, &cancel, &|done, total| {
                // (told now and then: thousands of books are read)
                if done == total || done == 0 || done >= last.load(Ordering::Relaxed) + total.div_ceil(200).max(1) {
                    last.store(done, Ordering::Relaxed);
                    let _ = emitter.emit("overlaps", (done, total));
                }
            })
        })
        .await
        .map_err(join_error),
        Err(e) => Ok(Err(e)),
    };
    result?
}

#[tauri::command]
fn cancel_overlaps(state: State<'_, OverlapState>) {
    state.cancel.store(true, Ordering::SeqCst);
}

// ---------------------------------------------------------------- Reading

/// The book's file in this format, as bytes, for the reading engine.
#[tauri::command]
async fn book_file(app: AppHandle, id: i64, format: String) -> AppResult<tauri::ipc::Response> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let details = folder::edit::details(&library_folder(&data)?, &data, id)?;
        Ok(tauri::ipc::Response::new(reading::file(Path::new(&details.folder), &details.files, &format)?))
    })
    .await
    .map_err(join_error)?
}

/// Notes on the book's card how far it was read in Armarius.
#[tauri::command]
async fn book_mark_reading(app: AppHandle, id: i64, percent: u8) -> AppResult<calibre::Book> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || folder::edit::mark_reading(&library_folder(&data)?, &data, id, percent, now_secs())).await.map_err(join_error)?
}

// ---------------------------------------------------------------- Duplicates

/// The books the library holds twice.
#[tauri::command]
async fn duplicates_find(app: AppHandle) -> AppResult<Vec<folder::duplicates::Group>> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || folder::duplicates::find(&library_folder(&data)?, &data)).await.map_err(join_error)?
}

/// The user says these books are not the same one.
#[tauri::command]
async fn duplicates_apart(app: AppHandle, ids: Vec<i64>) -> AppResult<()> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || folder::duplicates::set_apart(&library_folder(&data)?, &data, &ids)).await.map_err(join_error)?
}

// ---------------------------------------------------------------- One book, its files, its folder

/// Two books side by side, before they are made one: where their cards differ, field by field,
/// with the choice Armarius would make (`folder/merge.rs`).
#[tauri::command]
async fn books_compare(app: AppHandle, keep: i64, other: i64) -> AppResult<folder::merge::Comparison> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || folder::merge::compare(&library_folder(&data)?, &data, keep, other)).await.map_err(join_error)?
}

/// Makes the others one with the book kept: it receives the formats it lacks and, on its card,
/// what the user chose of each other's field by field; the others go to the recycle bin (the
/// library's where the disk has none). One gesture: Ctrl+Z takes it all back.
#[tauri::command]
async fn books_merge(app: AppHandle, keep: i64, others: Vec<folder::duplicates::Other>) -> AppResult<folder::duplicates::Merged> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let library = library_folder(&data)?;
        let _held = folder::watch::hold();
        let mut ways = Vec::new();
        let done = folder::duplicates::merge_noted(&library, &data, keep, &others, now_secs(), &folder::bin::system, &mut ways);
        // (a merge stopped by a failure halfway keeps what it did, and its Ctrl+Z)
        let name = done.as_ref().map(|d| d.book.title.clone()).unwrap_or_default();
        note_gesture(&data, &library, folder::undo::Kind::Merge, others.len() + 1, &name, ways);
        done
    })
    .await
    .map_err(join_error)?
}

/// Attaches a book file to a book as a format, copied into its folder (the file given stays where
/// it is). A format the book has is replaced only when `replace` says so; else the error
/// "formatThere", which the window asks about. One gesture.
#[tauri::command]
async fn book_attach(app: AppHandle, id: i64, path: String, replace: bool) -> AppResult<folder::merge::Attached> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let library = library_folder(&data)?;
        let mut ways = Vec::new();
        let done = folder::merge::attach_noted(&library, &data, id, Path::new(&path), replace, now_secs(), &mut ways);
        // (one stopped by a failure halfway keeps what it did, and its Ctrl+Z)
        let name = done.as_ref().map(|d| d.book.title.clone()).unwrap_or_default();
        note_gesture(&data, &library, folder::undo::Kind::Attach, 1, &name, ways);
        done
    })
    .await
    .map_err(join_error)?
}

/// What renaming every folder `Author/Title` would do: how many, ten of them, those that cannot
/// be renamed and why. Nothing is changed.
#[tauri::command]
async fn folders_rename_plan(app: AppHandle) -> AppResult<folder::names::Plan> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || folder::names::plan(&library_folder(&data)?, &data)).await.map_err(join_error)?
}

/// The renaming of every folder, so that it can be stopped.
#[derive(Default)]
struct RenameState {
    cancel: std::sync::Mutex<Option<Arc<AtomicBool>>>,
}

/// Renames every folder `Author/Title` (`folder::names::rename_all`), the reading of the folder's
/// changes held meanwhile; how far it is arrives as "folders-rename" events (folders done, in
/// all). One gesture: Ctrl+Z gives each folder its earlier name again.
#[tauri::command]
async fn folders_rename(app: AppHandle, state: State<'_, RenameState>) -> AppResult<folder::names::Renamed> {
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut slot = state.cancel.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if slot.is_some() {
            return Err(AppError::new("alreadyRunning", ""));
        }
        *slot = Some(cancel.clone());
    }
    let emitter = app.clone();
    let result = match data_dir(&app) {
        Ok(data) => tauri::async_runtime::spawn_blocking(move || {
            let library = library_folder(&data)?;
            let _held = folder::watch::hold();
            let told = std::sync::Mutex::new(std::time::Instant::now());
            let progress = |done: usize, total: usize| {
                let mut last = told.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                if done == total || last.elapsed() >= std::time::Duration::from_millis(150) {
                    *last = std::time::Instant::now();
                    let _ = emitter.emit("folders-rename", (done, total));
                }
            };
            let mut ways = Vec::new();
            let done = folder::names::rename_all(&library, &data, &cancel, &progress, &mut ways);
            let count = ways.len();
            note_gesture(&data, &library, folder::undo::Kind::Rename, count, "", ways);
            done
        })
        .await
        .map_err(join_error)
        .and_then(|r| r),
        Err(e) => Err(e),
    };
    *state.cancel.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    result
}

/// Stops the renaming of every folder, after the folder being renamed.
#[tauri::command]
fn cancel_folders_rename(state: State<'_, RenameState>) {
    if let Some(cancel) = state.cancel.lock().unwrap_or_else(std::sync::PoisonError::into_inner).as_ref() {
        cancel.store(true, Ordering::SeqCst);
    }
}

// ---------------------------------------------------------------- Finding

/// The books that answer what is typed and the filters, in an order: how many and their numbers,
/// as bytes (`folder::find::Asked::to_bytes` says how they are laid out). The window asks for
/// the lines of those it draws (`library_lines`). In the language the window says: the index is
/// ordered in it first when it is not, unless a reading of the folder is writing it (the order the
/// index has is then answered, and the next question orders it).
#[tauri::command]
async fn library_ask(app: AppHandle, question: folder::find::Question) -> AppResult<tauri::ipc::Response> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let asked = folder::find::ask(&data, Some(&library_folder(&data)?), &question, now_secs())?;
        Ok(tauri::ipc::Response::new(asked.to_bytes()?))
    })
    .await
    .map_err(join_error)?
}

/// The books of the wall grouped (`by`: "series", "author", "tag" or "year"), for what is typed,
/// the filters and an order: the groups in order with each one's count, then the books' numbers
/// group after group, as bytes (see `Grouped::to_bytes`).
#[tauri::command]
async fn library_groups(app: AppHandle, question: folder::find::Question, by: String) -> AppResult<tauri::ipc::Response> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let grouped = folder::find::groups(&data, Some(&library_folder(&data)?), &question, &by, now_secs())?;
        Ok(tauri::ipc::Response::new(grouped.to_bytes()?))
    })
    .await
    .map_err(join_error)?
}

/// What the wall and the table draw of these books, in the order asked: a few hundred at a time.
#[tauri::command]
async fn library_lines(app: AppHandle, ids: Vec<i64>) -> AppResult<Vec<folder::find::Line>> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || folder::find::lines(&data, Some(&library_folder(&data)?), &ids)).await.map_err(join_error)?
}

/// The numbers of the books with these uuids (a reading tab keeps the uuid of its book), each
/// with its uuid; a uuid the library does not hold is left out.
#[tauri::command]
async fn library_numbers(app: AppHandle, uuids: Vec<String>) -> AppResult<Vec<(String, i64)>> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || folder::find::numbers_of(&data, &uuids)).await.map_err(join_error)?
}

/// The library's series, those found by what is typed, in an order: some rows of them.
#[tauri::command]
async fn library_series(app: AppHandle, question: folder::find::GroupQuestion) -> AppResult<folder::find::Listed<folder::find::SeriesLine>> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || folder::find::series_list(&data, Some(&library_folder(&data)?), &question, now_secs())).await.map_err(join_error)?
}

/// The library's authors, those found by what is typed, in an order: some rows of them.
#[tauri::command]
async fn library_authors(app: AppHandle, question: folder::find::GroupQuestion) -> AppResult<folder::find::Listed<folder::find::AuthorLine>> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || folder::find::author_list(&data, Some(&library_folder(&data)?), &question, now_secs())).await.map_err(join_error)?
}

/// The library's tags, those found by what is typed, in an order: some rows of them.
#[tauri::command]
async fn library_tags(app: AppHandle, question: folder::find::GroupQuestion) -> AppResult<folder::find::Listed<folder::find::TagLine>> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || folder::find::tag_list(&data, Some(&library_folder(&data)?), &question, now_secs())).await.map_err(join_error)?
}

/// What the library holds that a filter can go by (tags, formats, languages, publishers, years),
/// each with its number of books.
#[tauri::command]
async fn library_facets(app: AppHandle) -> AppResult<folder::find::Facets> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || folder::find::facets(&data)).await.map_err(join_error)?
}

/// The names of one kind the library's books carry, the most books first: what the boxes typed by
/// hand complete themselves with (see `folder::find::names`).
#[tauri::command]
async fn library_names(app: AppHandle, kind: String) -> AppResult<Vec<folder::find::Count>> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || folder::find::names(&data, &kind)).await.map_err(join_error)?
}

/// The library's shelves, each with the books on it now.
#[tauri::command]
async fn shelves(app: AppHandle) -> AppResult<Vec<folder::shelves::Shelf>> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || folder::shelves::list(&library_folder(&data)?, &data, now_secs())).await.map_err(join_error)?
}

/// Makes a shelf: a smart one when a search is given (it fills by itself), else one made by
/// hand, with these books on it.
#[tauri::command]
async fn shelf_create(app: AppHandle, name: String, search: Option<folder::shelves::Search>, books: Vec<i64>) -> AppResult<folder::shelves::Shelf> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || folder::shelves::create(&library_folder(&data)?, &data, &name, search, &books, now_secs())).await.map_err(join_error)?
}

/// Renames a shelf, pins it in the menu or takes it out, or gives a smart shelf another search.
#[tauri::command]
async fn shelf_change(app: AppHandle, id: String, change: folder::shelves::Change) -> AppResult<folder::shelves::Shelf> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let library = library_folder(&data)?;
        folder::shelves::change(&library, &data, &folder::shelves::at_window(&library, &data, &id)?, change, now_secs())
    })
    .await
    .map_err(join_error)?
}

/// Puts books on a shelf made by hand, or takes them off it.
#[tauri::command]
async fn shelf_put(app: AppHandle, id: String, books: Vec<i64>, on: bool) -> AppResult<folder::shelves::Shelf> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let library = library_folder(&data)?;
        let id = folder::shelves::at_window(&library, &data, &id)?;
        // the gesture is the books it moved: those already where they were put are not its own
        let before: std::collections::HashSet<String> = folder::shelves::hand_books(&library, &id)?.into_iter().collect();
        let shelf = folder::shelves::put(&library, &data, &id, &books, on, now_secs())?;
        let after: std::collections::HashSet<String> = folder::shelves::hand_books(&library, &id)?.into_iter().collect();
        let moved: Vec<String> = if on { after.difference(&before) } else { before.difference(&after) }.cloned().collect();
        if !moved.is_empty() {
            let count = moved.len();
            let way = folder::undo::Way::Shelf { shelf: id.clone(), name: shelf.name.clone(), books: moved, on };
            note_gesture(&data, &library, if on { folder::undo::Kind::ShelfOn } else { folder::undo::Kind::ShelfOff }, count, &shelf.name, vec![way]);
        }
        Ok(shelf)
    })
    .await
    .map_err(join_error)?
}

/// Removes a shelf; its books stay in the library. Its file goes where a book's would: where it
/// went, or nothing when it was gone already.
#[tauri::command]
async fn shelf_remove(app: AppHandle, id: String) -> AppResult<Option<folder::bin::Gone>> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let library = library_folder(&data)?;
        folder::shelves::remove(&library, &folder::shelves::at_window(&library, &data, &id)?)
    })
    .await
    .map_err(join_error)?
}

// ---------------------------------------------------------------- The library's bin

/// What the library's own bin holds (books and shelves removed on a disk without a recycle
/// bin), the newest first.
#[tauri::command]
async fn library_bin_list(app: AppHandle) -> AppResult<Vec<folder::bin::Binned>> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || folder::bin::list(&library_folder(&data)?)).await.map_err(join_error)?
}

/// Puts a book or a shelf of the library's bin back where it was.
#[tauri::command]
async fn library_bin_put_back(app: AppHandle, entry: String) -> AppResult<folder::bin::Back> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || folder::bin::put_back(&library_folder(&data)?, &data, &entry)).await.map_err(join_error)?
}

/// Deletes for good the entries of the library's bin named: only those the window showed, once
/// the user said yes. How many went.
#[tauri::command]
async fn library_bin_empty(app: AppHandle, entries: Vec<String>) -> AppResult<usize> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let library = library_folder(&data)?;
        let gone = folder::bin::empty(&library, &entries)?;
        // (not taken back: the journal says so when Ctrl+Z reaches it)
        if gone > 0 {
            note_gesture(&data, &library, folder::undo::Kind::BinEmptied, gone, "", vec![]);
        }
        Ok(gone)
    })
    .await
    .map_err(join_error)?
}

// ---------------------------------------------------------------- Ctrl+Z

/// A gesture being taken back or done again, so that the reader can stop it.
#[derive(Default)]
struct GestureState {
    cancel: std::sync::Mutex<Option<Arc<AtomicBool>>>,
}

/// The gesture Ctrl+Z would take back now (`back`), or Ctrl+Shift+Z do again; None when there is
/// none.
#[tauri::command]
async fn gesture_last(app: AppHandle, back: bool) -> AppResult<Option<folder::undo::Last>> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || folder::undo::last(&data, &library_folder(&data)?, back)).await.map_err(join_error)?
}

/// Takes back a gesture (`back`: the one numbered, else the newest still done), or does one
/// again (the last one taken back). How far it is arrives as "gesture-turning" events (books done,
/// books in all), a few times a second; it can be stopped between two books.
#[tauri::command]
async fn gesture_turn(app: AppHandle, state: State<'_, GestureState>, back: bool, number: Option<u64>) -> AppResult<folder::undo::Turned> {
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut slot = state.cancel.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if slot.is_some() {
            return Err(AppError::new("alreadyRunning", ""));
        }
        *slot = Some(cancel.clone());
    }
    let emitter = app.clone();
    let result = match data_dir(&app) {
        Ok(data) => tauri::async_runtime::spawn_blocking(move || {
            let library = library_folder(&data)?;
            let _held = folder::watch::hold();
            let told = std::sync::Mutex::new(std::time::Instant::now());
            let progress = |done: usize, total: usize| {
                let mut last = told.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                if done == total || last.elapsed() >= std::time::Duration::from_millis(150) {
                    *last = std::time::Instant::now();
                    let _ = emitter.emit("gesture-turning", (done, total));
                }
            };
            folder::undo::turn(&library, &data, number, back, now_secs(), &cancel, &progress, &folder::undo::SYSTEM)
        })
        .await
        .map_err(join_error)
        .and_then(|r| r),
        Err(e) => Err(e),
    };
    *state.cancel.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    result
}

/// Stops the gesture being taken back, after the book being done: Ctrl+Z again takes back the rest.
#[tauri::command]
fn cancel_gesture_turn(state: State<'_, GestureState>) {
    if let Some(cancel) = state.cancel.lock().unwrap_or_else(std::sync::PoisonError::into_inner).as_ref() {
        cancel.store(true, Ordering::SeqCst);
    }
}

// ---------------------------------------------------------------- What a reading found

/// What the last reading of the whole folder found that is no book (conflict copies, files a cut
/// left half written, books' folders with no card, cards that cannot be read), as it is now. The
/// window asks once the library is open: the versions two computers left apart that can be put
/// together without asking are first (`folder::together`), and what is answered is the rest.
#[tauri::command]
async fn library_found(app: AppHandle) -> AppResult<folder::found::Found> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let library = library_folder(&data)?;
        let done = put_together(&data, &library);
        tell_together(&app, done);
        folder::found::found(&library, &data)
    })
    .await
    .map_err(join_error)?
}

/// Puts together what the last reading of the folder found two versions of. A failure is noted in
/// the journal of faults: the versions are where they were.
fn put_together(data: &Path, library: &Path) -> folder::together::Done {
    let _held = folder::watch::hold();
    folder::together::put_all(library, data, now_secs(), &folder::bin::system).unwrap_or_else(|error| {
        faults::note_error("together", &error);
        folder::together::Done::default()
    })
}

/// Tells the window what was put together, as the watching of the folder does.
fn tell_together(app: &AppHandle, done: folder::together::Done) {
    if !done.changed.is_empty() {
        let _ = app.emit("library-changed", done.changed);
    }
    if !done.notes.is_empty() {
        let _ = app.emit("notes-changed", done.notes);
    }
    if done.fields {
        let _ = app.emit("fields-changed", ());
    }
    if done.shelves {
        let _ = app.emit("shelves-changed", ());
    }
}

/// Settles a conflict copy as the user chose: one of the two kept, or both changes of a card;
/// the file not kept goes to the recycle bin, or the library's.
#[tauri::command]
async fn library_settle_conflict(app: AppHandle, copy: String, keep: folder::found::Keep, picks: std::collections::BTreeMap<String, folder::found::Side>) -> AppResult<folder::found::Settled> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let _held = folder::watch::hold();
        folder::found::settle(&library_folder(&data)?, &data, &copy, keep, &picks, now_secs(), &folder::bin::system)
    })
    .await
    .map_err(join_error)?
}

/// Takes to the recycle bin, or the library's, a file a cut left half written, a book's folder
/// with no card, or a conflict copy.
#[tauri::command]
async fn library_take_away(app: AppHandle, path: String) -> AppResult<folder::found::Settled> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let _held = folder::watch::hold();
        folder::found::take_away(&library_folder(&data)?, &data, &path, &folder::bin::system)
    })
    .await
    .map_err(join_error)?
}

/// Adds as a book what a book's folder with no card holds, by the adding's own way; the folder
/// then goes to the recycle bin, or the library's.
#[tauri::command]
async fn library_add_left(app: AppHandle, folder: String) -> AppResult<folder::found::AddedLeft> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let _held = folder::watch::hold();
        folder::found::add_left(&library_folder(&data)?, &data, &folder, now_secs(), &folder::bin::system)
    })
    .await
    .map_err(join_error)?
}

/// How many entries `history/` keeps for each book of the library.
#[tauri::command]
async fn library_history_kept(app: AppHandle) -> AppResult<usize> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || Ok(folder::card::history_kept(&library_folder(&data)?))).await.map_err(join_error)?
}

/// Sets how many entries `history/` keeps for each book; nothing is taken away before the next
/// change of each book. What it keeps now.
#[tauri::command]
async fn library_history_set(app: AppHandle, kept: usize) -> AppResult<usize> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || folder::set_history_kept(&library_folder(&data)?, kept)).await.map_err(join_error)?
}

// ---------------------------------------------------------------- E-readers

#[cfg(desktop)]
#[derive(Default)]
struct SendState {
    running: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
}

#[cfg(desktop)]
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DeviceView {
    #[serde(flatten)]
    device: device::Device,
    /// Books of the library that Armarius sent to this reader (index ids).
    on_device: Vec<i64>,
}

/// The e-readers plugged in now, with the books of the library each one holds.
#[cfg(desktop)]
#[tauri::command]
async fn devices(app: AppHandle) -> AppResult<Vec<DeviceView>> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let found = device::detect(&data);
        let ids = if found.is_empty() { Default::default() } else { folder::index::ids_by_uuid(&data).unwrap_or_default() };
        Ok(found
            .into_iter()
            .map(|d| {
                let sent = device::on_device(&d);
                let mut on_device: Vec<i64> = sent.books.keys().filter_map(|uuid| ids.get(uuid).copied()).collect();
                on_device.sort_unstable();
                DeviceView { device: d, on_device }
            })
            .collect())
    })
    .await
    .map_err(join_error)?
}

#[cfg(desktop)]
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ShelfView {
    books: Vec<device::shelf::ReaderBook>,
    /// Books just marked read in the library, because the reader says they were finished.
    marked_read: Vec<i64>,
    /// The latest software its maker publishes for this reader, when that can be known.
    latest_firmware: Option<String>,
    /// The books just marked read, as the library holds them now.
    marked: Vec<calibre::Book>,
    /// The reader takes files: books can be removed from it (see `shelf::writable`).
    writable: bool,
}

/// Everything a reader holds, tied to the library: which books are there (whoever put them),
/// which were read, which the library has changed since. What was read is written into the
/// library, and the library notes what this reader holds.
#[cfg(desktop)]
#[tauri::command]
async fn device_shelf(app: AppHandle, root: String) -> AppResult<ShelfView> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let reader = device::at(&data, Path::new(&root))?;
        let library = library_folder(&data)?;
        if reader.profile == "kindle" {
            // the cover pictures Amazon's bug took from the Kindle are put back
            let _ = device::store::Store::of(&reader).map(|store| device::kindle::restore(&store));
        }
        let books = device::shelf::shelf(&library, &data, &reader)?;
        let marked_read = device::shelf::sync_reading(&library, &data, &reader, &books, now_secs())?;
        device::shelf::remember(&library, &data, &reader, &books, now_secs())?;
        let latest_firmware = if reader.profile == "kobo" { device::shelf::latest_kobo_firmware(Path::new(&reader.root)) } else { None };
        // (the window learns of the books marked as of any change: their lines, read again)
        let marked = folder::index::books(&data, &marked_read)?;
        let writable = device::shelf::writable(&reader);
        Ok(ShelfView { books, marked_read, latest_firmware, marked, writable })
    })
    .await
    .map_err(join_error)?
}

/// The readers this library knows, with the books each held when last seen.
#[tauri::command]
async fn readers_known(app: AppHandle) -> AppResult<Vec<device::shelf::KnownReader>> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || Ok(library_folder(&data).map(|library| device::shelf::known(&library, &data)).unwrap_or_default())).await.map_err(join_error)?
}

/// Makes the library forget a reader.
#[tauri::command]
async fn reader_forget(app: AppHandle, key: String) -> AppResult<()> {
    in_turn(data_dir(&app), move |data| {
        // (a Kobo that syncs has its settings put back when it is here; one that was sold, say, calls
        // for nothing from now on)
        if device::kobo_sync::all(data)?.contains_key(&key) {
            if let Some(plugged) = device::detect(data).into_iter().find(|device| device.key == key) {
                device::kobo_sync::turn_off(data, &plugged, now_secs())?;
            }
            device::kobo_sync::forget(data, &key)?;
        }
        device::shelf::forget(&library_folder(data)?, &key)
    })
    .await
}

/// Chooses the colour of a reader's mark on the covers (None: the one the app gives).
#[tauri::command]
async fn reader_set_color(app: AppHandle, key: String, color: Option<String>) -> AppResult<()> {
    in_turn(data_dir(&app), move |data| device::shelf::set_color(&library_folder(data)?, &key, color.as_deref())).await
}

/// Gives a reader a first name (empty: none); among several people, it is that person's.
#[tauri::command]
async fn reader_set_owner(app: AppHandle, key: String, owner: String) -> AppResult<()> {
    in_turn(data_dir(&app), move |data| device::shelf::set_owner(&library_folder(data)?, &key, &owner)).await
}

/// Removes one book from a reader (the file is deleted from the reader; the library is not touched).
#[cfg(desktop)]
#[tauri::command]
async fn device_remove(app: AppHandle, root: String, path: String) -> AppResult<()> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let reader = device::at(&data, Path::new(&root))?;
        device::shelf::remove_book(&library_folder(&data)?, &data, &reader, &path)
    })
    .await
    .map_err(join_error)?
}

/// Removes several books from a reader, for good (the window asked the user first, saying how many
/// and which are not in the library); the library is not touched.
#[cfg(desktop)]
#[tauri::command]
async fn device_remove_books(app: AppHandle, root: String, paths: Vec<String>) -> AppResult<device::shelf::Removed> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let reader = device::at(&data, Path::new(&root))?;
        device::shelf::remove_books(&library_folder(&data)?, &data, &reader, &paths)
    })
    .await
    .map_err(join_error)?
}

/// What adding books from a reader did: the library's report, and the files the reader did not give.
#[cfg(desktop)]
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AddedFromReader {
    report: folder::add::AddReport,
    missing: Vec<device::shelf::NotDone>,
}

/// Adds books of a reader to the library: their files are copied, the reader keeps them.
#[cfg(desktop)]
#[tauri::command]
async fn device_add_books(app: AppHandle, root: String, paths: Vec<String>) -> AppResult<AddedFromReader> {
    let data = data_dir(&app)?;
    let emitter = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let reader = device::at(&data, Path::new(&root))?;
        // (what this writes in the folder is not read again by the watcher meanwhile)
        let _held = folder::watch::hold();
        let (report, missing) = device::shelf::add_books(&library_folder(&data)?, &data, &reader, &paths, now_secs(), |done, total| {
            let _ = emitter.emit("library-add", (done, total));
        })?;
        Ok(AddedFromReader { report, missing })
    })
    .await
    .map_err(join_error)?
}

/// Ejects a reader, so that it can be unplugged.
#[cfg(desktop)]
#[tauri::command]
async fn device_eject(app: AppHandle, root: String) -> AppResult<()> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        // only a reader found by Armarius itself, never a disk named from outside
        let reader = device::at(&data, Path::new(&root))?;
        if reader.transport == "mtp" {
            // nothing to eject: once Armarius lets go of it, it can be unplugged
            device::mtp::release(&reader.root);
            return Ok(());
        }
        device::eject::eject(Path::new(&reader.root))
    })
    .await
    .map_err(join_error)?
}

/// Sends books to a reader. Progress arrives as "device-send" events (done, total, title).
/// `convert`: books the reader cannot open, or opens poorly, are converted first;
/// `convert_pages`: books whose only text is a PDF are sent as a flowing copy rather than the PDF.
#[cfg(desktop)]
#[tauri::command]
async fn device_send(app: AppHandle, state: State<'_, SendState>, root: String, books: Vec<i64>, convert: Option<bool>, convert_pages: Option<bool>) -> AppResult<device::SendReport> {
    let Some(running) = Running::start(&state.running) else {
        return Err(AppError::new("alreadyRunning", ""));
    };
    state.cancel.store(false, Ordering::SeqCst);
    let data = data_dir(&app)?;
    let cancel = state.cancel.clone();
    let emitter = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let _running = running;
        // only a reader found by Armarius itself is written to, never a path given from outside
        let reader = device::at(&data, Path::new(&root))?;
        let library = library_folder(&data)?;
        // a KEPUB for a Kobo is made without asking; books the reader cannot open when the user said so
        let converting = |title: &str, to: &str, percent: f32| {
            let _ = emitter.emit("device-convert", (title, to, percent));
        };
        let report = device::send_converting(
            &library,
            &data,
            &reader,
            &books,
            device::Converting { better: true, needed: convert == Some(true), pages: convert_pages == Some(true) },
            now_secs(),
            &cancel,
            |done, total, title| {
                let _ = emitter.emit("device-send", (done, total, title));
            },
            &converting,
        )?;
        // the library remembers what it put on this reader
        let _ = device::shelf::remember_sent(&library, &data, &reader, &report.sent, now_secs());
        // (not taken back: the journal says so when Ctrl+Z reaches it)
        if !report.sent.is_empty() {
            note_gesture(&data, &library, folder::undo::Kind::Sent, report.sent.len(), "", vec![]);
        }
        Ok(report)
    })
    .await
    .map_err(join_error);
    result?
}

/// Brings the books of a reader that the library changed since in line with the library (on a
/// Kobo, through the reader's own database: what was read there is kept). Progress arrives as
/// "device-send" events.
#[cfg(desktop)]
#[tauri::command]
async fn device_refresh(app: AppHandle, state: State<'_, SendState>, root: String) -> AppResult<device::SendReport> {
    let Some(running) = Running::start(&state.running) else {
        return Err(AppError::new("alreadyRunning", ""));
    };
    state.cancel.store(false, Ordering::SeqCst);
    let data = data_dir(&app)?;
    let cancel = state.cancel.clone();
    let emitter = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let _running = running;
        let reader = device::at(&data, Path::new(&root))?;
        let library = library_folder(&data)?;
        let report = device::refresh(&library, &data, &reader, now_secs(), &cancel, |done, total, title| {
            let _ = emitter.emit("device-send", (done, total, title));
        })?;
        let _ = device::shelf::remember_sent(&library, &data, &reader, &report.sent, now_secs());
        Ok(report)
    })
    .await
    .map_err(join_error);
    result?
}

/// The families of e-readers Armarius knows, for a disk it did not recognise.
#[tauri::command]
fn device_profiles() -> Vec<device::ProfileView> {
    device::profiles()
}

/// The devices plugged in that may not be e-readers (phones, tablets…): offered, not used.
#[cfg(desktop)]
#[tauri::command]
async fn devices_other(app: AppHandle) -> AppResult<Vec<device::Device>> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || Ok(device::others(&data))).await.map_err(join_error)?
}

/// The devices plugged in that stopped answering: to be unplugged and plugged in again. (Off the
/// window's thread: the list waits while a device is being opened, which can take seconds.)
#[cfg(desktop)]
#[tauri::command]
async fn devices_stuck() -> AppResult<Vec<String>> {
    tauri::async_runtime::spawn_blocking(device::stuck).await.map_err(join_error)
}

/// The devices plugged in that could not be opened, and why: the system does not let the user open
/// them, or another program holds them (Linux, macOS). Off the window's thread, as above.
#[cfg(desktop)]
#[tauri::command]
async fn devices_refused() -> AppResult<Vec<device::mtp::Refused>> {
    tauri::async_runtime::spawn_blocking(device::mtp::refused).await.map_err(join_error)
}

/// Uses a device that may not be an e-reader as one, or stops using it as one.
#[cfg(desktop)]
#[tauri::command]
async fn device_allow(app: AppHandle, key: String, allowed: bool) -> AppResult<()> {
    in_turn(data_dir(&app), move |data| device::allow(data, &key, allowed)).await
}

/// Remembers which family of e-reader a disk is (an empty family forgets it).
#[cfg(desktop)]
#[tauri::command]
async fn device_set_profile(app: AppHandle, key: String, profile: String) -> AppResult<()> {
    in_turn(data_dir(&app), move |data| device::set_profile(data, &key, &profile)).await
}

#[cfg(desktop)]
#[tauri::command]
fn cancel_device_send(state: State<'_, SendState>) {
    state.cancel.store(true, Ordering::SeqCst);
}

// ---------------------------------------------------------------- Books sent by mail

/// Saves the mail account books are sent from, or removes it with its password (no account).
/// Without a password, the one saved stays. It never goes back to the window. Either way the user is
/// signed out of an account signed in to at a provider (`mail_sign_in`).
#[tauri::command]
async fn set_mail_account(app: AppHandle, account: Option<settings::MailAccount>, password: Option<String>) -> AppResult<settings::PublicSettings> {
    let data = data_dir(&app)?;
    // (it takes its turn by itself, and tells the provider once that is over)
    tauri::async_runtime::spawn_blocking(move || Ok(settings::public(&mail::sign_in::set_account(&data, account, password)?))).await.map_err(join_error)?
}

/// A sign-in to the mail account in progress, so that the user can give it up.
#[derive(Default)]
struct MailSignInState {
    cancel: std::sync::Mutex<Option<Arc<AtomicBool>>>,
}

/// Signs the user in to their mail account at Google or at Microsoft, as `hardcover_sign_in` does at
/// Hardcover: opens their browser on the provider's page, waits for them to come back, and saves the
/// account and the leave to send. The address of that page arrives as a "mail-sign-in" event; in a
/// trial (`ARMARIUS_SOURCES_AT`) no browser is opened. None when it was given up.
#[tauri::command]
async fn mail_sign_in(app: AppHandle, state: State<'_, MailSignInState>, provider: settings::MailSignIn, done: String, failed: String) -> AppResult<Option<settings::PublicSettings>> {
    use tauri_plugin_opener::OpenerExt;
    let data = data_dir(&app)?;
    let pending = mail::sign_in::begin(provider)?;
    let cancel = Arc::new(AtomicBool::new(false));
    // a sign-in started earlier and left waiting gives way to this one
    if let Some(earlier) = state.cancel.lock().unwrap_or_else(std::sync::PoisonError::into_inner).replace(cancel.clone()) {
        earlier.store(true, Ordering::SeqCst);
    }
    let _ = app.emit("mail-sign-in", &pending.url);
    if !net::stands_in() {
        let _ = app.opener().open_url(&pending.url, None::<&str>);
    }
    tauri::async_runtime::spawn_blocking(move || {
        let page = oauth::Page { done: &done, failed: &failed };
        let signed_in = mail::sign_in::finish(&data, provider, pending, &cancel, std::time::Duration::from_secs(10 * 60), &page)?;
        Ok(signed_in.map(|settings| settings::public(&settings)))
    })
    .await
    .map_err(join_error)?
}

#[tauri::command]
fn cancel_mail_sign_in(state: State<'_, MailSignInState>) {
    if let Some(cancel) = state.cancel.lock().unwrap_or_else(std::sync::PoisonError::into_inner).as_ref() {
        cancel.store(true, Ordering::SeqCst);
    }
}

/// Sends a short message from the mail account to its own address.
#[tauri::command]
async fn check_mail_account(app: AppHandle) -> AppResult<()> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || mail::Carrier::of(&data)?.check()).await.map_err(join_error)?
}

/// Gives a reader the address books are sent to by mail (None, or an empty one: none).
#[tauri::command]
async fn reader_set_address(app: AppHandle, key: String, address: Option<String>) -> AppResult<()> {
    in_turn(data_dir(&app), move |data| device::shelf::set_address(&library_folder(data)?, &key, address.as_deref())).await
}

/// Adds a reader that was never plugged in, sent to by mail only.
#[tauri::command]
async fn reader_add(app: AppHandle, name: String, profile: String, address: String) -> AppResult<device::shelf::KnownReader> {
    in_turn(data_dir(&app), move |data| device::shelf::add_by_mail(&library_folder(data)?, &name, &profile, &address)).await
}

/// For these books, what sending them to this reader by mail takes, as `convert_plans` says it for
/// the cable: only the books that need converting, or that cannot be sent at all, are listed.
/// `format`: the one file chosen by hand.
#[tauri::command]
async fn mail_plans(app: AppHandle, reader: String, books: Vec<i64>, format: Option<String>) -> AppResult<Vec<Planned>> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let reader = device::shelf::remembered(&library_folder(&data)?, &reader)?;
        Ok(folder::index::books(&data, &books)?
            .into_iter()
            .map(|b| Planned { book: b.id, plan: mail::plan(&reader.profile, &b.formats, format.as_deref()), title: b.title })
            .filter(|planned| !matches!(planned.plan, convert::plan::Plan::Send { .. }))
            .collect())
    })
    .await
    .map_err(join_error)?
}

/// A sending by mail under way; one by the cable may run beside it.
#[derive(Default)]
struct MailState {
    running: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
}

/// Sends books to a reader by mail, one message a book. Progress arrives as "mail-send" events
/// (done, total, title), a conversion's as "mail-convert" (title, format made, percent). `convert`
/// and `convert_pages`: see `device_send`. `format`: the one file chosen by hand.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn mail_send(
    app: AppHandle,
    state: State<'_, MailState>,
    reader: String,
    books: Vec<i64>,
    convert: Option<bool>,
    convert_pages: Option<bool>,
    format: Option<String>,
) -> AppResult<device::SendReport> {
    let Some(running) = Running::start(&state.running) else {
        return Err(AppError::new("alreadyRunning", ""));
    };
    state.cancel.store(false, Ordering::SeqCst);
    let data = data_dir(&app)?;
    let cancel = state.cancel.clone();
    let emitter = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let _running = running;
        let library = library_folder(&data)?;
        let reader = device::shelf::remembered(&library, &reader)?;
        let mut carrier = mail::Carrier::of(&data)?;
        let report = mail::send(
            &library,
            &data,
            &reader,
            &mut carrier,
            &books,
            format.as_deref(),
            device::Converting { better: true, needed: convert == Some(true), pages: convert_pages == Some(true) },
            now_secs(),
            &cancel,
            |done, total, title| {
                let _ = emitter.emit("mail-send", (done, total, title));
            },
            &|title, to, percent| {
                let _ = emitter.emit("mail-convert", (title, to, percent));
            },
        )?;
        if !report.sent.is_empty() {
            // the library remembers what was sent to this reader
            let _ = device::shelf::remember_mailed(&library, &data, &reader.key, &report.sent);
            // (not taken back: the journal says so when Ctrl+Z reaches it)
            note_gesture(&data, &library, folder::undo::Kind::Sent, report.sent.len(), "", vec![]);
        }
        Ok(report)
    })
    .await
    .map_err(join_error);
    result?
}

/// Stops a sending by mail before its next book.
#[tauri::command]
fn cancel_mail_send(state: State<'_, MailState>) {
    state.cancel.store(true, Ordering::SeqCst);
}

// ---------------------------------------------------------------- Converting books

#[derive(Default)]
struct ConvertState {
    running: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Planned {
    book: i64,
    title: String,
    #[serde(flatten)]
    plan: convert::plan::Plan,
}

/// For books of the library (all of them when `books` is None), what sending them to this reader
/// takes: only the books that need converting, or that cannot be sent at all, are listed.
#[cfg(desktop)]
#[tauri::command]
async fn convert_plans(app: AppHandle, root: String, books: Option<Vec<i64>>) -> AppResult<Vec<Planned>> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let reader = device::at(&data, Path::new(&root))?;
        // (only the books asked are read; all of them, with only what a plan needs of each)
        let all = match books {
            Some(ids) => folder::index::books(&data, &ids)?,
            None => folder::index::slim(&data)?,
        };
        let (held, elsewhere) = device::held(&reader);
        Ok(all
            .into_iter()
            .filter_map(|b| {
                let kept = b.uuid.as_deref().and_then(|id| device::kept_format(&reader, &held, &elsewhere, id));
                let plan = convert::plan::plan(&reader.profile, &reader.formats, &b.formats, kept.as_deref());
                (!matches!(plan, convert::plan::Plan::Send { .. })).then(|| Planned { book: b.id, title: b.title.clone(), plan })
            })
            .collect())
    })
    .await
    .map_err(join_error)?
}

/// The formats a book can be given, each with the format it would be made from.
#[tauri::command]
async fn convert_offers(app: AppHandle, id: i64) -> AppResult<Vec<(String, String)>> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let location = folder::index::by_id(&data, id)?.ok_or_else(|| AppError::new("bookNotInLibrary", id))?;
        let dir = library_folder(&data)?.join(&location.folder);
        let card = folder::card::Card::read(&dir)?;
        let formats: Vec<String> = card.files.iter().filter(|f| folder::card::own_file(&dir, &f.name).is_some()).map(|f| f.format.to_uppercase()).collect();
        Ok(convert::plan::offers(&formats))
    })
    .await
    .map_err(join_error)?
}

/// Converts a book into `to` (from its `from` file, or its best one). Progress arrives as
/// "book-convert" events (book, percent).
#[tauri::command]
async fn convert_book(app: AppHandle, state: State<'_, ConvertState>, id: i64, from: Option<String>, to: String) -> AppResult<convert::Done> {
    let Some(running) = Running::start(&state.running) else {
        return Err(AppError::new("alreadyRunning", ""));
    };
    state.cancel.store(false, Ordering::SeqCst);
    let data = data_dir(&app)?;
    let cancel = state.cancel.clone();
    let emitter = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let _running = running;
        // (what this writes in the folder is not read again by the watcher meanwhile)
        let _held = folder::watch::hold();
        let library = library_folder(&data)?;
        let done = convert::convert(&library, &data, id, from.as_deref(), &to, now_secs(), &cancel, &|percent| {
            let _ = emitter.emit("book-convert", (id, percent));
        })?;
        // (not taken back: the journal says so when Ctrl+Z reaches it)
        note_gesture(&data, &library, folder::undo::Kind::Converted, 1, &to, vec![]);
        Ok(done)
    })
    .await
    .map_err(join_error);
    result?
}

/// Converts the books chosen into `to`, one after the other (see `convert::convert_each`); stopped
/// by `cancel_convert`. Progress arrives as "books-convert" events (books done, total, title of the
/// one being made, percent). One gesture in the journal, which is not taken back.
#[tauri::command]
async fn convert_books(app: AppHandle, state: State<'_, ConvertState>, books: Vec<folder::edit::Chosen>, to: String) -> AppResult<convert::EachConverted> {
    let Some(running) = Running::start(&state.running) else {
        return Err(AppError::new("alreadyRunning", ""));
    };
    state.cancel.store(false, Ordering::SeqCst);
    let data = data_dir(&app)?;
    let cancel = state.cancel.clone();
    let emitter = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let _running = running;
        let _held = folder::watch::hold();
        let library = library_folder(&data)?;
        let done = convert::convert_each(&library, &data, &books, &to, now_secs(), &cancel, &|at, total, title, percent| {
            let _ = emitter.emit("books-convert", (at, total, title, percent));
        });
        // (not taken back: the journal says so when Ctrl+Z reaches it)
        if !done.changed.is_empty() {
            note_gesture(&data, &library, folder::undo::Kind::Converted, done.changed.len(), &to.to_uppercase(), vec![]);
        }
        Ok(done)
    })
    .await
    .map_err(join_error);
    result?
}

#[tauri::command]
fn cancel_convert(state: State<'_, ConvertState>) {
    state.cancel.store(true, Ordering::SeqCst);
}

// ---------------------------------------------------------------- Settings

/// The settings, the keys read from the system's secure store (they never go to the window: only
/// whether there are some).
#[tauri::command]
async fn get_settings(app: AppHandle) -> AppResult<settings::PublicSettings> {
    in_turn(data_dir(&app), |data| Ok(settings::public(&settings::load(data)))).await
}

/// Saves (or removes, with an empty value) the Hardcover key. The key never goes back to the interface.
#[tauri::command]
async fn set_hardcover_token(app: AppHandle, token: Option<String>) -> AppResult<settings::PublicSettings> {
    in_turn(data_dir(&app), move |data| Ok(settings::public(&settings::set_secret(data, settings::Secret::Hardcover, token)?))).await
}

/// Asks Hardcover whether it accepts the personal key, just saved, or the connection in use when
/// there is none. False when there is neither.
#[tauri::command]
async fn check_hardcover_token(app: AppHandle) -> AppResult<bool> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || match settings::hardcover_key(&settings::load_for_sources(&data)) {
        Some(token) => releases::check_key(&token).map(|_| true),
        None => Ok(false),
    })
    .await
    .map_err(join_error)?
}

/// A sign-in to Hardcover in progress, so that the reader can give it up.
#[derive(Default)]
struct SignInState {
    cancel: std::sync::Mutex<Option<Arc<AtomicBool>>>,
}

/// Signs the reader in to Hardcover: opens their browser on Hardcover's consent page and waits
/// for them to come back. `done` and `failed` are what the browser tab then says, in the
/// reader's language. The address of the consent page arrives as a "hardcover-sign-in" event,
/// for a browser that did not open by itself. Giving up returns the settings unchanged.
#[tauri::command]
async fn hardcover_sign_in(app: AppHandle, state: State<'_, SignInState>, done: String, failed: String) -> AppResult<settings::PublicSettings> {
    use tauri_plugin_opener::OpenerExt;
    let data = data_dir(&app)?;
    let client = hardcover_auth::client_id().ok_or_else(|| AppError::new("hardcoverConnect", "Armarius is not registered at Hardcover"))?;
    let endpoints = hardcover_auth::Endpoints::hardcover();
    let pending = hardcover_auth::begin(&endpoints, &client)?;
    let cancel = Arc::new(AtomicBool::new(false));
    // a sign-in started earlier and left waiting gives way to this one
    if let Some(earlier) = state.cancel.lock().unwrap_or_else(std::sync::PoisonError::into_inner).replace(cancel.clone()) {
        earlier.store(true, Ordering::SeqCst);
    }
    let _ = app.emit("hardcover-sign-in", &pending.url);
    let _ = app.opener().open_url(&pending.url, None::<&str>);
    tauri::async_runtime::spawn_blocking(move || {
        let page = hardcover_auth::Page { done: &done, failed: &failed };
        let patience = std::time::Duration::from_secs(10 * 60);
        let Some(mut session) = hardcover_auth::finish(&endpoints, &client, pending, &cancel, patience, &page, now_secs().max(0) as u64)? else {
            return Ok(settings::public(&settings::load(&data)));
        };
        // who signed in, to say so in the settings; the connection is good without it
        session.username = releases::hardcover_username(&session.access_token).ok().flatten();
        Ok(settings::public(&settings::set_session(&data, Some(session))?))
    })
    .await
    .map_err(join_error)?
}

#[tauri::command]
fn cancel_hardcover_sign_in(state: State<'_, SignInState>) {
    if let Some(cancel) = state.cancel.lock().unwrap_or_else(std::sync::PoisonError::into_inner).as_ref() {
        cancel.store(true, Ordering::SeqCst);
    }
}

/// Signs the reader out of Hardcover: tells Hardcover, then forgets the connection.
#[tauri::command]
async fn hardcover_sign_out(app: AppHandle) -> AppResult<settings::PublicSettings> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        if let (Some(session), Some(client)) = (settings::load(&data).hardcover_session, hardcover_auth::client_id()) {
            hardcover_auth::revoke(&hardcover_auth::Endpoints::hardcover(), &client, &session);
        }
        Ok(settings::public(&settings::set_session(&data, None)?))
    })
    .await
    .map_err(join_error)?
}

/// Asks Google Books whether it accepts the key in use. False when there is no key.
#[tauri::command]
async fn check_google_books_key(app: AppHandle) -> AppResult<bool> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || match settings::google_books_key(&settings::load(&data)) {
        Some(key) => sorting::collect::check_google_key(&key).map(|_| true).map_err(|said| AppError::new("source", format!("Google Books: {said}"))),
        None => Ok(false),
    })
    .await
    .map_err(join_error)?
}

/// Saves (or removes, with an empty value) the Google Books key. The key never goes back to the interface.
#[tauri::command]
async fn set_google_books_key(app: AppHandle, key: Option<String>) -> AppResult<settings::PublicSettings> {
    in_turn(data_dir(&app), move |data| Ok(settings::public(&settings::set_secret(data, settings::Secret::GoogleBooks, key)?))).await
}

#[tauri::command]
async fn set_watch_frequency(app: AppHandle, frequency: settings::WatchFrequency) -> AppResult<settings::PublicSettings> {
    in_turn(data_dir(&app), move |data| {
        let mut current = settings::load(data);
        current.watch_frequency = frequency;
        settings::save(data, &current)?;
        Ok(settings::public(&current))
    })
    .await
}

// ---------------------------------------------------------------- The connector for an assistant

/// The application's connector, made the first time it is asked for: by the application's start,
/// or by the window when it is quicker.
#[cfg(desktop)]
#[derive(Default)]
struct ConnectorHeld(std::sync::OnceLock<connector::Connector>);

/// The connector of this data folder. What it says goes to the window as events:
/// "connector-state", "connector-call" and "connector-ask" (docs/CONNECTOR.md, "The bridge"), and
/// those of "To organize", which an assistant's asking and words are told by as the window's own.
#[cfg(desktop)]
fn connector_of<'a>(app: &AppHandle, held: &'a ConnectorHeld, data: &Path) -> &'a connector::Connector {
    use connector::Told;
    held.0.get_or_init(|| {
        let window = app.clone();
        let made = connector::Connector::beside(data, app.state::<CollectState>().inner().clone(), move |told| {
            let _ = match told {
                Told::State(state) => window.emit("connector-state", state),
                Told::Call(call) => window.emit("connector-call", call),
                Told::Ask { id, kind, payload } => window.emit("connector-ask", serde_json::json!({ "id": id, "kind": kind, "payload": payload })),
                Told::Asking { done, total, title } => window.emit("sort-collect", (done, total, title)),
                Told::BatchChanged { batch, book } => window.emit("sort-batch-changed", (batch, book)),
                Told::DiscoverChanged => window.emit("discover-changed", ()),
            };
        });
        #[cfg(windows)]
        {
            let window = app.clone();
            made.pictured_by(move |zoom| {
                let main = window.get_webview_window("main").ok_or_else(|| AppError::new("connectorNoWindow", "picture"))?;
                window_picture::take(&main, zoom)
            });
        }
        made
    })
}

/// Turns the connector or one of its areas on or off. Turned off, its door is closed before
/// anything else, whatever becomes of the settings' file.
#[cfg(desktop)]
#[tauri::command]
async fn set_connector(app: AppHandle, connector: settings::ConnectorSettings) -> AppResult<settings::PublicSettings> {
    in_turn(data_dir(&app), move |data| {
        let held = app.state::<ConnectorHeld>();
        let door = connector_of(&app, &held, data);
        if !connector.on {
            door.follow(&connector);
        }
        let mut current = settings::load(data);
        current.connector = connector;
        settings::save(data, &current)?;
        door.follow_chosen(&current.connector);
        Ok(settings::public(&current))
    })
    .await
}

/// Whether the door is open, the assistants connected now, and what was asked today.
#[cfg(desktop)]
#[tauri::command]
fn connector_state(app: AppHandle, held: State<ConnectorHeld>) -> AppResult<connector::ConnectorState> {
    Ok(connector_of(&app, &held, &data_dir(&app)?).state())
}

/// What to give an assistant of this kind ("claudeDesktop", "claudeCode"…) so that it starts
/// Armarius.
#[cfg(desktop)]
#[tauri::command]
fn connector_host(kind: String) -> connector::hosts::Launch {
    let chosen = std::env::var_os("ARMARIUS_DATA_DIR").filter(|folder| !folder.is_empty()).map(PathBuf::from);
    connector::hosts::launch(&kind, chosen.as_deref())
}

/// The file Claude Desktop opens to be connected, made where the user said in the system's dialog;
/// answers the file.
#[cfg(desktop)]
#[tauri::command]
async fn connector_bundle(path: PathBuf) -> AppResult<PathBuf> {
    tauri::async_runtime::spawn_blocking(move || connector::bundle::save(&path, &connector_host("claudeDesktop".into()))).await.map_err(join_error)?
}

/// The window's page listens to "connector-ask" from now on: what was asked before it did. `page`
/// is a name it gave itself, another each time it is loaded.
#[cfg(desktop)]
#[tauri::command]
async fn connector_listening(app: AppHandle, held: State<'_, ConnectorHeld>, page: String) -> AppResult<Vec<connector::Asked>> {
    Ok(connector_of(&app, &held, &data_dir(&app)?).page_listens(&page))
}

/// The window's answer to "connector-ask": `{ ok }`, or `{ error: { code, detail } }`.
#[cfg(desktop)]
#[tauri::command]
fn connector_answer(app: AppHandle, held: State<ConnectorHeld>, id: u64, result: serde_json::Value) -> AppResult<()> {
    connector_of(&app, &held, &data_dir(&app)?).answer(id, result);
    Ok(())
}

/// Runs `work` on the connector, off the window's thread: what "You might like" keeps is read and
/// written there (the connector takes the turn of the small files itself).
#[cfg(desktop)]
async fn on_connector<T: Send + 'static>(app: AppHandle, work: impl FnOnce(&connector::Connector) -> AppResult<T> + Send + 'static) -> AppResult<T> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || work(connector_of(&app, &app.state::<ConnectorHeld>(), &data))).await.map_err(join_error)?
}

/// "You might like": the books an assistant suggested for this library, and how many are still being
/// checked. "discover-changed" says when to ask again.
#[cfg(desktop)]
#[tauri::command]
async fn discover_list(app: AppHandle) -> AppResult<connector::Discovered> {
    on_connector(app, |connector| connector.discover_list()).await
}

/// One of them is not for the user: taken out, and never suggested again.
#[cfg(desktop)]
#[tauri::command]
async fn discover_not_for_me(app: AppHandle, id: String) -> AppResult<connector::Discovered> {
    on_connector(app, move |connector| connector.discover_not_for_me(&id)).await
}

/// Empties the list; what was said "not for me" is kept.
#[cfg(desktop)]
#[tauri::command]
async fn discover_forget(app: AppHandle) -> AppResult<connector::Discovered> {
    on_connector(app, |connector| connector.discover_forget()).await
}

// ---------------------------------------------------------------- Release watch

#[derive(Default)]
struct WatchState {
    running: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
}

/// What the release watch found, against the books as they are now: the results the check just
/// over measured against the books it went through (`ResultsKept`), else a reading of the library
/// of their own. Never on the window's thread.
#[tauri::command]
async fn get_releases(app: AppHandle, kept: State<'_, ResultsKept>) -> AppResult<releases::Store> {
    if let Some(store) = kept.take() {
        return Ok(store);
    }
    releases_now(data_dir(&app)?).await
}

/// The release watch's results measured against what the watch compares of every book of the
/// library (the folder read first when it has to be, a reading under way waited for). With no
/// result kept there is nothing to measure, and nothing is read. What the measure took on its way
/// is given back before the answer.
async fn releases_now(data: PathBuf) -> AppResult<releases::Store> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut store = releases::load(&data);
        if store.units.is_empty() {
            return Ok(store);
        }
        if let Some(books) = library::watched_books(&data)? {
            releases::refresh(&mut store, &books, releases::now());
        }
        give_back();
        Ok(store)
    })
    .await
    .map_err(join_error)?
}

/// Starts checking the series that are due, in the background. Returns false when a
/// check is already running. Progress arrives as "releases" events.
#[tauri::command]
fn check_releases(app: AppHandle, state: State<'_, WatchState>, force: bool, series: Option<Vec<String>>) -> AppResult<bool> {
    let Some(running) = Running::start(&state.running) else {
        return Ok(false);
    };
    state.cancel.store(false, Ordering::SeqCst);
    let data = data_dir(&app)?;
    let cancel = state.cancel.clone();
    // A check asked for is under way at once, before the books are read. One started by itself
    // shows nothing until a series is checked: with the watch "on request" none is due, and the
    // window shows no check that does not happen. (The window takes this from the events, never
    // from this command's answer, which may come after the check's end.)
    let asked = force || series.is_some();
    if asked {
        let _ = app.emit("releases", releases::Event::Progress { done: 0, total: 0, current: String::new() });
    }
    std::thread::spawn(move || {
        let _running = running;
        let outcome = (|| -> AppResult<()> {
            let current = settings::load_for_sources(&data);
            let books = if !asked && current.watch_frequency.interval().is_none() && releases::load(&data).units.is_empty() {
                // the watch "on request", not asked, with no result kept: no series is due and none
                // is to be forgotten, so the library is not read for nothing
                Vec::new()
            } else {
                match library::watched_books(&data)? {
                    Some(books) => books,
                    None => {
                        // (no library: the check is over, which the window is told)
                        let _ = app.emit("releases", releases::Event::Done { summary: releases::RunSummary::default() });
                        return Ok(());
                    }
                }
            };
            let only = series.map(|names| names.into_iter().collect::<HashSet<String>>());
            let summary = releases::run(&data, &books, &current, force, only, &cancel, |event| {
                // the results the window asks for once the check is over, measured against these
                // books before it is told (they are saved by then), so that it reads nothing again
                if let releases::Event::Done { .. } = &event {
                    let mut store = releases::load(&data);
                    releases::refresh(&mut store, &books, releases::now());
                    app.state::<ResultsKept>().keep(Some(store));
                }
                let _ = app.emit("releases", &event);
            })?;
            // the books, and what the check took on its way, go with it (on this thread, which
            // took them: mimalloc gives back a thread's own pages)
            drop(books);
            give_back();

            // the check went to its end without Hardcover: say that its key was refused
            if let Some(detail) = summary.key_refused {
                // when it was the reader's connection, Hardcover ended it: they have to sign in again
                if let Some(session) = current.hardcover_session.filter(|s| settings::hardcover_token(&settings::load(&data)).as_deref() == Some(s.access_token.as_str())) {
                    let _ = settings::set_session(&data, Some(hardcover_auth::Session { ended: true, ..session }));
                }
                let refused = AppError::new("hardcoverToken", detail);
                faults::note_error("job", &refused);
                let _ = app.emit("releases-error", refused.said());
            }
            Ok(())
        })();
        if let Err(error) = outcome {
            give_back();
            app.state::<ResultsKept>().keep(None);
            faults::note_error("job", &AppError::new(error.code, format!("the releases' check: {}", error.detail)));
            let _ = app.emit("releases-error", error.said());
        }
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
async fn set_preferred_store(app: AppHandle, store: Option<String>) -> AppResult<settings::PublicSettings> {
    in_turn(data_dir(&app), move |data| {
        let mut current = settings::load(data);
        current.preferred_store = store.filter(|s| !s.is_empty());
        settings::save(data, &current)?;
        Ok(settings::public(&current))
    })
    .await
}

// ---------------------------------------------------------------- Sorting (review batches)

fn now_secs() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Batches under review, most recent first.
#[tauri::command]
async fn sort_batches(app: AppHandle) -> AppResult<Vec<sorting::review::BatchSummary>> {
    in_turn(data_dir(&app), |data| Ok(sorting::review::list(data))).await
}

/// Opens a batch prepared by the reference scripts (folder with `cand/`), read-only.
#[tauri::command]
async fn sort_open_batch(app: AppHandle, folder: String) -> AppResult<sorting::review::ReviewBatch> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || sorting::review::open_scripts_batch(&data, Path::new(&folder), now_secs())).await.map_err(join_error)?
}

#[tauri::command]
async fn sort_batch(app: AppHandle, id: String) -> AppResult<sorting::review::ReviewBatch> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || sorting::review::load(&data, &id).map(|batch| folder::apply::placed(&data, batch))).await.map_err(join_error)?
}

/// Records the user's choice for a book. `revision`: how many times the batch it was made on said the
/// book had been decided again (`revisions`, 0 when it is not there); one decided again since is
/// refused (`batchChanged`), so that nothing is validated unseen. Not given, it is not looked at.
#[tauri::command]
async fn sort_set_choice(app: AppHandle, id: String, book: i64, choice: sorting::review::BookChoice, revision: Option<u32>) -> AppResult<()> {
    in_turn(data_dir(&app), move |data| sorting::review::set_choice_seen(data, &id, book, choice, revision)).await
}

/// Says to the window that an assistant's words changed a book of a batch it may be showing.
fn say_batch_changed(app: &AppHandle, id: &str, book: i64) {
    let _ = app.emit("sort-batch-changed", (id, book));
}

/// Decides books of a batch again with an assistant's words, each value checked, the user's own
/// choices kept (`sorting::review::propose`). Each book has its own answer. Nothing is written in the
/// library: the batch is still written by the user's "Write".
#[tauri::command]
async fn sort_propose(app: AppHandle, id: String, proposals: std::collections::BTreeMap<i64, sorting::proposal::Proposal>) -> AppResult<std::collections::BTreeMap<i64, sorting::review::Answer>> {
    let emitter = app.clone();
    in_turn(data_dir(&app), move |data| {
        let rules = folder::rules::for_a_book(&library_folder(data)?)?;
        let answers = sorting::review::propose(data, &id, &proposals, &rules)?;
        for (book, answer) in &answers {
            if matches!(answer, sorting::review::Answer::Kept { changed: true, .. }) {
                say_batch_changed(&emitter, &id, *book);
            }
        }
        Ok(answers)
    })
    .await
}

/// Asks the sources again about one book of a batch, under the name an assistant gives it, and
/// decides it again. It takes its turn with `sort_collect` (`alreadyRunning`), is stopped by the same
/// `cancel_sort_collect`, and says where it is by the same "sort-collect" events. Returns the book as
/// it is proposed now.
#[tauri::command]
async fn sort_ask_again(app: AppHandle, state: State<'_, CollectState>, id: String, book: i64, guess: sorting::evidence::Guess) -> AppResult<sorting::Decision> {
    let running = state.take()?;
    let data = data_dir(&app)?;
    let cancel = state.cancel.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _running = running;
        let saved = settings::load_for_sources(&data);
        let keys = (settings::hardcover_token(&saved), settings::google_books_key(&saved));
        let progress = |title: &str| {
            let _ = app.emit("sort-collect", (0, 1, title));
        };
        if folder::gather::ask_again(&library_folder(&data)?, &data, &id, book, &guess, keys, now_secs(), cancel, &progress)? {
            say_batch_changed(&app, &id, book);
        }
        let batch = sorting::review::load(&data, &id)?.batch;
        batch.books.into_iter().find(|d| d.id == book).ok_or_else(|| AppError::new("notFound", book))
    })
    .await
    .map_err(join_error)?
}

/// The user's own rules for "To organize", kept with the library.
#[tauri::command]
async fn rules_get(app: AppHandle) -> AppResult<folder::rules::Rules> {
    in_turn(data_dir(&app), |data| folder::rules::read(&library_folder(data)?)).await
}

/// The rules as the user has them now, in place of those there were; as they are kept.
#[tauri::command]
async fn rules_set(app: AppHandle, rules: folder::rules::Rules) -> AppResult<folder::rules::Rules> {
    in_turn(data_dir(&app), move |data| folder::rules::set(&library_folder(data)?, &rules)).await
}

/// Rules an assistant proposes: they wait for the user's word, and nothing is written in the library.
/// Returns all those that wait.
#[tauri::command]
async fn rules_propose(app: AppHandle, proposed: folder::rules::RulesProposed) -> AppResult<Vec<folder::rules::Waiting>> {
    in_turn(data_dir(&app), move |data| folder::rules::propose(&library_folder(data)?, data, &proposed)).await
}

#[tauri::command]
async fn rules_waiting(app: AppHandle) -> AppResult<Vec<folder::rules::Waiting>> {
    in_turn(data_dir(&app), |data| folder::rules::waiting(&library_folder(data)?, data)).await
}

/// The user's word on a rule that waits: kept, or dropped.
#[tauri::command]
async fn rules_settle(app: AppHandle, id: String, keep: bool) -> AppResult<folder::rules::Rules> {
    in_turn(data_dir(&app), move |data| folder::rules::settle(&library_folder(data)?, data, &id, keep)).await
}

#[tauri::command]
async fn sort_remove_batch(app: AppHandle, id: String) -> AppResult<()> {
    in_turn(data_dir(&app), move |data| sorting::review::remove(data, &id)).await
}

/// The asking of the sources: one at a time, whether the window or an assistant asks (its copies
/// are one and the same turn).
#[derive(Default, Clone)]
pub(crate) struct CollectState {
    running: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
}

impl CollectState {
    /// Takes the turn, for as long as what is returned lives: `alreadyRunning` when it is taken.
    fn take(&self) -> AppResult<Running> {
        let running = Running::start(&self.running).ok_or_else(|| AppError::new("alreadyRunning", ""))?;
        self.cancel.store(false, Ordering::SeqCst);
        Ok(running)
    }
}

/// Asks the sources about books of the library and makes a batch of their answers, to review.
/// Progress arrives as "sort-collect" events (done, total, title). `guesses`: who an assistant says
/// some of these books are, by their numbers; the sources are asked under those names.
#[tauri::command]
async fn sort_collect(
    app: AppHandle,
    state: State<'_, CollectState>,
    name: String,
    books: Vec<i64>,
    guesses: Option<HashMap<i64, sorting::evidence::Guess>>,
) -> AppResult<sorting::review::ReviewBatch> {
    let running = state.take()?;
    let data = data_dir(&app)?;
    let cancel = state.cancel.clone();
    let emitter = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let _running = running;
        let saved = settings::load_for_sources(&data);
        let keys = (settings::hardcover_token(&saved), settings::google_books_key(&saved));
        folder::gather::run(&library_folder(&data)?, &data, &name, &books, &guesses.unwrap_or_default(), keys, now_secs(), cancel, |done, total, title| {
            let _ = emitter.emit("sort-collect", (done, total, title));
        })
        .map(|batch| folder::apply::placed(&data, batch))
    })
    .await
    .map_err(join_error);
    result?
}

/// Each book's summary as plain text, for the search of "To organize" (book id → text).
#[tauri::command]
async fn book_about_texts(app: AppHandle) -> AppResult<HashMap<i64, String>> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || library::about_texts(&data)).await.map_err(join_error)?
}

/// What the sources list under the name of a series, a saga or a universe, work by work: the same
/// lists "Look for the series online" finds its books by, ISFDB's too, which takes a minute or two.
/// Those answered that day are not asked again. In the turn of `sort_collect`, with its events.
#[tauri::command]
async fn series_lists(app: AppHandle, state: State<'_, CollectState>, name: String, language: String) -> AppResult<series_search::Lists> {
    let running = state.take()?;
    let data = data_dir(&app)?;
    let cancel = state.cancel.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _running = running;
        if !series_search::enough(&name) {
            return Ok(series_search::Lists::default());
        }
        let token = settings::hardcover_token(&settings::load_for_sources(&data));
        let which = series_search::to_ask(&data, &name, &language, token.is_some(), true, now_secs(), 0);
        let http = releases::http::Http::with_cancel(cancel);
        series_search::ask(&http, &data, &name, &language, token.as_deref(), &which, now_secs(), &|done, source| {
            let _ = app.emit("sort-collect", (done, which.len(), series_search::shown(source)));
        })?;
        Ok(series_search::kept(&data, &name, &language).unwrap_or_default())
    })
    .await
    .map_err(join_error)?
}

/// Puts books of the library in a saga's order, as an assistant says it: a batch to review, beside
/// what the lists read under its name say (`folder::gather::put_in_order`). Nothing is written in the
/// library: the user keeps the order, by "sort_apply".
#[tauri::command]
async fn sort_order(app: AppHandle, order: sorting::order::OrderProposed) -> AppResult<sorting::review::Ordered> {
    let emitter = app.clone();
    in_turn(data_dir(&app), move |data| {
        let made = folder::gather::put_in_order(&library_folder(data)?, data, &order, now_secs())?;
        if let Some(id) = &made.batch
            && let Some(first) = sorting::review::load(data, id)?.batch.books.first()
        {
            say_batch_changed(&emitter, id, first.id);
        }
        Ok(made)
    })
    .await
}

/// The books of the library that Wikidata and Hardcover list under a series or universe name.
#[tauri::command]
async fn find_series_online(app: AppHandle, name: String, language: String) -> AppResult<series_search::Found> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        if library::read_config(&data).and_then(|c| c.library_folder).is_none() {
            return Ok(series_search::Found::default());
        }
        // (the titles and authors of every book, the rest of them not read)
        let books = folder::index::slim(&data)?;
        let token = settings::hardcover_token(&settings::load_for_sources(&data));
        series_search::find(&releases::http::Http::new(), &data, &name, &language, token.as_deref(), &books, now_secs())
    })
    .await
    .map_err(join_error)?
}

#[tauri::command]
fn cancel_sort_collect(state: State<'_, CollectState>) {
    state.cancel.store(true, Ordering::SeqCst);
}

/// Writes the validated books of a batch into Armarius's library (cards and covers), keeping
/// the earlier version of each. Progress arrives as "sort-apply" events.
#[tauri::command]
async fn sort_apply(app: AppHandle, id: String) -> AppResult<folder::apply::BatchOutcome> {
    let data = data_dir(&app)?;
    let emitter = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let library = library_folder(&data)?;
        // (what this writes in the folder is not read again by the watcher meanwhile)
        let _held = folder::watch::hold();
        folder::apply::apply_batch(&library, &data, &id, now_secs(), &folder::apply::download_cover, |done, total| {
            let _ = emitter.emit("sort-apply", (done, total));
        })
    })
    .await
    .map_err(join_error)?
}

/// Undoes what was written for one book of a batch.
#[tauri::command]
async fn sort_revert(app: AppHandle, id: String, book: i64) -> AppResult<calibre::Book> {
    let data = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || folder::apply::revert_in_batch(&library_folder(&data)?, &data, &id, book)).await.map_err(join_error)?
}

/// In an AppImage, what Armarius starts (the browser for an address, the desktop's own ejecting) is
/// started as the computer has it, without the AppImage's own libraries: by the files of a folder
/// put first in `PATH`, which say why (`src-tauri/linux/of-the-computer.sh`). To be called before
/// any thread.
#[cfg(target_os = "linux")]
fn programs_of_the_computer() {
    let Some(appdir) = std::env::var_os("APPDIR").map(PathBuf::from) else {
        return;
    };
    let programs = appdir.join("usr/lib/Armarius/of-the-computer");
    if !programs.is_dir() {
        return;
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    if let Ok(path) = std::env::join_paths(std::iter::once(programs).chain(std::env::split_paths(&path))) {
        // SAFETY: no other thread runs yet: this is called first in `run`.
        unsafe { std::env::set_var("PATH", path) };
    }
}

/// What an AppImage set in its own environment, taken out of it: for each variable that names a
/// folder of `appdir`, what is left of it once those folders are gone, or nothing.
#[cfg(any(target_os = "linux", test))]
fn without_the_appimage(variables: impl IntoIterator<Item = (String, String)>, appdir: &str) -> Vec<(String, Option<String>)> {
    let own = |folder: &str| folder.strip_prefix(appdir).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));
    variables
        .into_iter()
        .filter(|(_, value)| value.split(':').any(own))
        .map(|(name, value)| {
            let left: Vec<&str> = value.split(':').filter(|folder| !folder.is_empty() && !own(folder)).collect();
            (name, (!left.is_empty()).then(|| left.join(":")))
        })
        .collect()
}

/// Before Armarius starts again after its update: the new AppImage is started by this one, and
/// must not be given this one's libraries. The first thing it runs is the computer's own `env`,
/// which on Ubuntu 26.04 then refused to start: the update was in place, and Armarius was gone
/// (seen in the workflow, 2026-12-21).
#[cfg(target_os = "linux")]
fn leave_the_appimage() {
    let Ok(appdir) = std::env::var("APPDIR") else { return };
    let variables = std::env::vars_os().filter_map(|(name, value)| Some((name.into_string().ok()?, value.into_string().ok()?)));
    for (name, left) in without_the_appimage(variables, &appdir) {
        // SAFETY: called as the program ends, its windows closed and its work stopped.
        match left {
            Some(left) => unsafe { std::env::set_var(name, left) },
            None => unsafe { std::env::remove_var(name) },
        }
    }
}

/// What the build wrote of the application: its identifier, its window, its pages.
pub(crate) fn context() -> tauri::Context {
    tauri::generate_context!()
}

// (only registered outside development: see `as_a_computer`)
#[cfg(all(desktop, debug_assertions))]
use tauri_plugin_single_instance as _;

/// What a computer alone asks of the window before there is one; and the data folder Armarius was
/// given, when it was given one (`setup` then opens the window itself, on that folder's profile).
#[cfg(desktop)]
fn before_the_window(mut context: tauri::Context) -> (tauri::Context, Option<PathBuf>) {
    // the data of the builds named Librarian moves to Armarius's folders
    migrate::move_old_data();
    let own_folder = profile::chosen();
    if own_folder.is_some() {
        context.config_mut().app.windows.iter_mut().for_each(|window| window.create = false);
    }
    // a desktop that lays its windows out gives the window its place: no smallest size there,
    // which the window would keep drawing at in a smaller place (see `desktop`)
    if desktop::lays_windows_out() {
        context.config_mut().app.windows.iter_mut().for_each(|window| (window.min_width, window.min_height) = (None, None));
    }
    (context, own_folder)
}

/// What a computer has and a phone does not: its desktop's look, one window at a time, the update,
/// a calibre library taken in, e-readers by the cable, the cover engine, the door for an assistant, the library given to the house.
#[cfg(desktop)]
fn as_a_computer(builder: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    // the desktop's name, where it has a look of its own, read by the pages before their scripts
    let builder = match desktop::script() {
        Some(script) => builder.plugin(tauri::plugin::Builder::<tauri::Wry>::new("desktop").js_init_script(script).build()),
        None => builder,
    };
    // One window only (not while developing, where a second copy is wanted): a book opened with
    // Armarius while it is running goes to the window already there.
    #[cfg(not(debug_assertions))]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
        let files = book_arguments(argv.into_iter().skip(1));
        if !files.is_empty() {
            app.state::<OpenedState>().files.lock().unwrap_or_else(std::sync::PoisonError::into_inner).extend(files);
            let _ = app.emit("open-files", ());
        }
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.unminimize();
            let _ = window.set_focus();
        }
    }));
    builder
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(AdoptState::default())
        .manage(SendState::default())
        .manage(EnhanceLine::default())
        .manage(ConnectorHeld::default())
        .manage(commands::served::ServedHeld::default())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // a panic, wherever it happens from now on, is written in the journal of faults
    faults::watch_panics();
    #[cfg(target_os = "linux")]
    programs_of_the_computer();
    // before any window
    let context = context();
    #[cfg(desktop)]
    let (context, own_folder) = before_the_window(context);
    let builder = tauri::Builder::default();
    #[cfg(desktop)]
    let builder = as_a_computer(builder);
    builder
        .setup(move |app| {
            // the journal of faults is kept in the data folder (what was noted before is written now)
            if let Ok(data) = data_dir(app.handle()) {
                faults::start(&data);
            }
            #[cfg(desktop)]
            if let Some(data) = own_folder {
                let usual = app.path().app_local_data_dir()?;
                let folder = profile::of(&data, &usual).unwrap_or(usual);
                for window in &app.config().app.windows {
                    tauri::WebviewWindowBuilder::from_config(app.handle(), window)?.data_directory(folder.clone()).build()?;
                }
            }
            // the window, made unseen, is put where it was left (the first time, in the middle of
            // its screen, at a share of it), then shown
            #[cfg(desktop)]
            if let Some(window) = app.get_webview_window("main") {
                #[cfg(windows)]
                window_pinch::let_through(&window);
                window_place::open(&window, data_dir(app.handle()).ok());
            }
            // a reading of the library folder made to open it (the first opening after an update)
            // tells the window how far it has gone
            let window = app.handle().clone();
            library::report_readings(move |step| {
                let _ = window.emit("library-reading", step);
            });
            // a cover in AVIF is decoded by the window: it is told the number of each one that waits
            let window = app.handle().clone();
            avif::decoded_by_window(move |id| {
                let _ = window.emit("avif-decode", id);
            });
            // the thumbnails made once the library is open, now and then and at the end
            let window = app.handle().clone();
            folder::index::report_thumbs(move |_, made| {
                let _ = window.emit("thumbnails-made", made);
            });
            // a book that comes into the library leaves the list of "You might like"
            #[cfg(desktop)]
            let books = app.handle().clone();
            folder::index::report_books(move |_| {
                #[cfg(desktop)]
                if let Some(connector) = books.state::<ConnectorHeld>().0.get() {
                    connector.books_came();
                }
                commands::text::library_changed();
            });
            // the index of the library's text goes on being made, when the user turned it on
            commands::text::start(app.handle());
            // an assistant's relay that finds no door sees by this that Armarius is open
            #[cfg(desktop)]
            if let Ok(data) = data_dir(app.handle()) {
                connector::presence::say(app.config().identifier.clone(), data);
            }
            // the door for an assistant, when the user turned it on (off the window's thread, and
            // in turn with a change of the settings)
            #[cfg(desktop)]
            let door = app.handle().clone();
            #[cfg(desktop)]
            drop(tauri::async_runtime::spawn(in_turn(data_dir(app.handle()), move |data| {
                connector_of(&door, &door.state::<ConnectorHeld>(), data).follow_chosen(&settings::load_file(data).connector);
                Ok(())
            })));
            // the library given to the house, when the user turned it on
            #[cfg(desktop)]
            commands::served::start(app.handle());
            Ok(())
        })
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(WatchState::default())
        .manage(FolderWatch::default())
        .manage(ResultsKept::default())
        .manage(MailState::default())
        .manage(MailSignInState::default())
        .manage(ConvertState::default())
        .manage(CollectState::default())
        .manage(CoverSearchState::default())
        .manage(SignInState::default())
        .manage(OverlapState::default())
        .manage(EachState::default())
        .manage(GestureState::default())
        .manage(RenameState::default())
        .manage(ReadingsState::default())
        .manage(commands::taking::TakingHeld::default())
        .manage(OpenedState { files: std::sync::Mutex::new(book_arguments(std::env::args().skip(1))) })
        // (a command a phone does not have says so here: docs/EVERYWHERE.md, "What a phone does not have")
        // (a command that panics on the window's thread answers it with a failure: see `faults::guarded`)
        .invoke_handler(faults::guarded(tauri::generate_handler![
            get_library,
            faults_text,
            open_faults_folder,
            licences_text,
            setup_save,
            rescan_library,
            library_add_look,
            library_add,
            opened_files,
            book_details,
            book_cover,
            covers_sharp,
            book_update,
            book_set_cover,
            avif_picture,
            avif_decoded,
            book_undo,
            book_remove,
            books_to_each,
            books_edit,
            // the fields of one's own (`commands/fields.rs`)
            commands::fields::fields,
            commands::fields::field_create,
            commands::fields::field_change,
            commands::fields::field_remove,
            commands::fields::field_books,
            #[cfg(desktop)]
            commands::calibre_columns::calibre_columns_bring,
            commands::reader::reading_hints,
            commands::reading_life::book_set_read,
            commands::reading_life::book_set_aside,
            commands::reading_life::book_finished,
            commands::reading_life::book_rate,
            commands::reading_life::shelf_order,
            commands::reading_life::reading_note,
            commands::reading_life::reading_year,
            commands::reading_life::goals,
            commands::reading_life::set_goals,
            commands::reading_life::goals_now,
            tag_renaming,
            tag_rename,
            cancel_books_to_each,
            readings_look,
            readings_send_look,
            readings_send,
            cancel_readings_look,
            readings_bring,
            gesture_last,
            gesture_turn,
            cancel_gesture_turn,
            duplicates_find,
            duplicates_apart,
            books_compare,
            books_merge,
            book_attach,
            folders_rename_plan,
            folders_rename,
            cancel_folders_rename,
            library_numbers,
            library_ask,
            library_groups,
            library_lines,
            library_series,
            library_authors,
            library_tags,
            library_facets,
            library_names,
            shelves,
            shelf_create,
            shelf_change,
            shelf_put,
            shelf_remove,
            library_bin_list,
            library_bin_put_back,
            library_bin_empty,
            library_found,
            library_settle_conflict,
            library_take_away,
            library_add_left,
            library_history_kept,
            library_history_set,
            overlaps_find,
            cancel_overlaps,
            book_file,
            book_mark_reading,
            app_info,
            #[cfg(desktop)]
            library_inspect,
            #[cfg(desktop)]
            calibre_columns,
            #[cfg(desktop)]
            library_proposed,
            #[cfg(desktop)]
            library_adopt,
            #[cfg(desktop)]
            cancel_library_adopt,
            book_cover_search,
            cancel_book_cover_search,
            #[cfg(desktop)]
            book_enhance_status,
            #[cfg(desktop)]
            enhance_candidate_blurry,
            #[cfg(desktop)]
            enhance_queue,
            #[cfg(desktop)]
            enhance_add,
            #[cfg(desktop)]
            enhance_cancel,
            #[cfg(desktop)]
            enhance_clear,
            #[cfg(desktop)]
            enhance_small_covers,
            book_cover_from_web,
            book_own_covers,
            book_spare_cover,
            book_cover_reserve,
            book_use_spare,
            book_delete_cover,
            #[cfg(desktop)]
            devices,
            device_profiles,
            #[cfg(desktop)]
            device_set_profile,
            #[cfg(desktop)]
            devices_other,
            #[cfg(desktop)]
            devices_stuck,
            #[cfg(desktop)]
            devices_refused,
            #[cfg(desktop)]
            device_allow,
            #[cfg(desktop)]
            device_send,
            #[cfg(desktop)]
            device_shelf,
            #[cfg(desktop)]
            device_eject,
            #[cfg(desktop)]
            device_remove,
            #[cfg(desktop)]
            device_remove_books,
            #[cfg(desktop)]
            device_add_books,
            #[cfg(desktop)]
            device_refresh,
            readers_known,
            reader_forget,
            reader_set_color,
            reader_set_owner,
            commands::people::reader_set_person,
            commands::people::people,
            commands::people::people_begin_again,
            commands::people::people_left_out,
            commands::people::person_add,
            commands::people::person_change,
            commands::people::person_remove,
            commands::people::set_person,
            reader_set_address,
            reader_add,
            set_mail_account,
            check_mail_account,
            mail_plans,
            mail_send,
            cancel_mail_send,
            mail_sign_in,
            cancel_mail_sign_in,
            #[cfg(desktop)]
            cancel_device_send,
            #[cfg(desktop)]
            convert_plans,
            convert_offers,
            convert_book,
            convert_books,
            cancel_convert,
            get_settings,
            set_hardcover_token,
            check_hardcover_token,
            hardcover_sign_in,
            cancel_hardcover_sign_in,
            hardcover_sign_out,
            check_google_books_key,
            set_google_books_key,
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
            sort_propose,
            sort_ask_again,
            rules_get,
            rules_set,
            rules_propose,
            rules_waiting,
            rules_settle,
            sort_remove_batch,
            sort_collect,
            cancel_sort_collect,
            book_about_texts,
            find_series_online,
            series_lists,
            sort_order,
            sort_apply,
            sort_revert,
            #[cfg(desktop)]
            set_connector,
            #[cfg(desktop)]
            connector_state,
            #[cfg(desktop)]
            connector_host,
            #[cfg(desktop)]
            connector_bundle,
            #[cfg(desktop)]
            connector_listening,
            #[cfg(desktop)]
            connector_answer,
            #[cfg(desktop)]
            discover_list,
            #[cfg(desktop)]
            discover_not_for_me,
            #[cfg(desktop)]
            discover_forget,
            // what the reader keeps (commands/reader.rs)
            commands::reader::reading_memory,
            commands::reader::reading_save_tabs,
            commands::reader::reading_save_place,
            commands::reader::reading_save_look,
            commands::reader::reading_save_book,
            commands::reader::notes_get,
            commands::reader::note_put,
            commands::reader::note_remove,
            commands::reader::note_restore,
            commands::reader::computer,
            commands::reader::set_computer_name,
            commands::reader::system_fonts,
            // the text of the whole library
            commands::reader::define,
            commands::reader::set_dictionary,
            commands::text::text_index,
            commands::text::set_text_index,
            commands::text::text_index_pause,
            commands::text::text_find,
            commands::text::text_places,
            // the books taken from a computer (`commands/taking.rs`)
            commands::taking::taking_state,
            commands::taking::taking_look,
            commands::taking::taking_start,
            commands::taking::taking_cancel,
            commands::taking::taking_forget,
            #[cfg(desktop)]
            commands::served::set_served,
            #[cfg(desktop)]
            commands::served::served_state,
            #[cfg(desktop)]
            commands::served::served_here,
            #[cfg(desktop)]
            commands::served::reader_sync
        ]))
        .build(context)
        .expect("error while running tauri application")
        .run(|app, event| {
            // (a phone has nothing to open here, nor to close)
            #[cfg(mobile)]
            let _ = (app, event);
            // macOS gives the files of "Open with" and of a double click as an event, not as
            // arguments, whether Armarius was already running or not.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Opened { urls } = &event {
                let files = book_arguments(urls.iter().filter_map(|url| url.to_file_path().ok()).map(|path| path.to_string_lossy().into_owned()));
                if !files.is_empty() {
                    app.state::<OpenedState>().files.lock().unwrap_or_else(std::sync::PoisonError::into_inner).extend(files);
                    let _ = app.emit("open-files", ());
                }
            }
            // an assistant is not left talking to an Armarius that is closing
            #[cfg(desktop)]
            if matches!(event, tauri::RunEvent::Exit)
                && let Some(connector) = app.state::<ConnectorHeld>().0.get()
            {
                connector.follow(&settings::ConnectorSettings::default());
            }
            #[cfg(desktop)]
            if matches!(event, tauri::RunEvent::Exit) {
                // the place reached is left for the user's other computers
                commands::reader::leave_places(app);
                commands::served::stop(app);
            }
            // (what starts Armarius again, when it is to be, comes right after this event)
            #[cfg(target_os = "linux")]
            if matches!(event, tauri::RunEvent::Exit) {
                leave_the_appimage();
            }
        });
}

mod outside_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::Future;
    use std::sync::mpsc;
    use std::task::{Context, Poll, Waker};

    #[test]
    fn a_second_sending_by_mail_is_refused_while_the_first_runs() {
        let state = MailState::default();
        let first = Running::start(&state.running);
        assert!(first.is_some() && Running::start(&state.running).is_none());
        // one by the cable is another matter
        assert!(Running::start(&SendState::default().running).is_some());
        drop(first);
        assert!(Running::start(&state.running).is_some());
    }

    /// The variables as AppImage's tools set them (its `AppRun`), the computer's own put after.
    #[test]
    fn a_program_started_by_the_appimage_is_given_none_of_its_folders() {
        let appdir = "/tmp/.mount_ArmariogFGpf";
        let set = [
            ("PATH", "/tmp/.mount_ArmariogFGpf/usr/bin/:/tmp/.mount_ArmariogFGpf/sbin/:/usr/local/bin:/usr/bin"),
            ("LD_LIBRARY_PATH", "/tmp/.mount_ArmariogFGpf/usr/lib/:/tmp/.mount_ArmariogFGpf/lib64/:"),
            ("GTK_PATH", "/tmp/.mount_ArmariogFGpf//usr/lib/gtk-3.0:/usr/lib64/gtk-3.0"),
            ("APPDIR", appdir),
            ("APPIMAGE", "/home/ada/Armarius.AppImage"),
            ("HOME", "/home/ada"),
            ("ELSEWHERE", "/tmp/.mount_ArmariogFGpf2/usr:/x"),
        ];
        let left = super::without_the_appimage(set.map(|(name, value)| (name.to_string(), value.to_string())), appdir);
        let said: Vec<(&str, Option<&str>)> = left.iter().map(|(name, value)| (name.as_str(), value.as_deref())).collect();
        assert_eq!(said, [("PATH", Some("/usr/local/bin:/usr/bin")), ("LD_LIBRARY_PATH", None), ("GTK_PATH", Some("/usr/lib64/gtk-3.0")), ("APPDIR", None)]);
    }

    #[test]
    fn what_takes_too_long_is_told_after_and_what_does_not_is_given_at_once() {
        use std::time::Duration;
        let (late, told) = mpsc::channel();
        let tell = late.clone();
        assert_eq!(in_time(Duration::from_secs(20), "quick", || 1, move |n| tell.send(n).unwrap()), Some(1));
        let (go_on, gate) = mpsc::channel::<()>();
        let work = move || {
            let _ = gate.recv();
            2
        };
        assert_eq!(in_time(Duration::from_millis(50), "slow", work, move |n| late.send(n).unwrap()), None);
        assert!(told.try_recv().is_err(), "nothing told before it is done, nor of the quick one");
        go_on.send(()).unwrap();
        assert_eq!(told.recv_timeout(Duration::from_secs(20)), Ok(2));
    }

    #[test]
    fn the_releases_do_not_hold_the_window_while_the_folder_is_read() {
        let (tmp, data, before) = library::tests::older_library("releases", 5);
        // the window opens the library; the test holds that reading at its first step
        let (begun, wait_begun) = mpsc::channel::<()>();
        let (go_on, gate) = mpsc::channel::<()>();
        let opening = {
            let data = data.clone();
            let (begun, gate) = (std::sync::Mutex::new(begun), std::sync::Mutex::new(gate));
            std::thread::spawn(move || {
                library::load_reporting(&data, &|_| {
                    if let Ok(begun) = begun.lock() {
                        let _ = begun.send(());
                    }
                    if let Ok(gate) = gate.lock() {
                        let _ = gate.recv();
                    }
                })
            })
        };
        wait_begun.recv_timeout(std::time::Duration::from_secs(20)).unwrap();
        let readings = library::tests::readings_started(&data);
        // (a result kept from an earlier check, which the books are read to measure)
        let kept = releases::cycle_key("Kept", "Cycle");
        let unit = serde_json::json!({ "key": kept, "series": "Kept", "cycle": "Cycle", "status": "ok", "checkedAt": 1, "firstCheckedAt": 1, "byCycle": false, "volumes": [] });
        std::fs::write(data.join("releases.json"), serde_json::json!({ "units": { kept: unit } }).to_string()).unwrap();

        // … and asks for the releases at the same instant: the command returns at once, while the
        // folder is still being read, and its work waits for that reading instead of starting one
        let mut releases = Box::pin(releases_now(data.clone()));
        assert!(matches!(releases.as_mut().poll(&mut Context::from_waker(Waker::noop())), Poll::Pending));
        assert!(library::tests::eventually(|| library::tests::waiting(&data) == 1));
        assert!(matches!(releases.as_mut().poll(&mut Context::from_waker(Waker::noop())), Poll::Pending));

        // (the reading goes on to its end: every later step finds the gate open)
        drop(go_on);
        let view = opening.join().unwrap().unwrap().unwrap();
        assert_eq!(view.books, before.len());
        let store = tauri::async_runtime::block_on(releases).unwrap();
        // (measured against the books as the reading left them: none is in the cycle kept)
        assert!(store.units.is_empty());
        assert_eq!(library::tests::readings_started(&data), readings);
        crate::folder::index::close(&data);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn reading_the_folder_again_tells_how_far_it_is() {
        // 30 books whose cards are all to be read again, and whose thumbnails are to be made
        let (tmp, data, books) = library::tests::older_library("rescan", 30);
        let told = std::sync::Mutex::new(Vec::new());
        let (done, _) = rescan(&data, |step| told.lock().unwrap().push((step.step, step.done, step.total))).unwrap();
        let told = told.into_inner().unwrap();
        // what the opening's reading sends the window, from its start to its end: the index opened,
        // the authors' folders listed (one here), the folders found, the cards read, the books
        // written, the index put in order, the covers made
        assert_eq!(told.first(), Some(&("opening", 0, 0)));
        assert!(told.contains(&("folders", 0, 1)) && told.contains(&("folders", 1, 1)), "{told:?}");
        assert!(told.contains(&("books", 0, 30)), "{told:?}");
        assert!(told.contains(&("cards", 0, 30)) && told.contains(&("cards", 30, 30)), "{told:?}");
        assert!(told.contains(&("writing", 0, 30)) && told.contains(&("writing", 30, 30)), "{told:?}");
        assert!(told.contains(&("order", 0, 0)), "{told:?}");
        assert_eq!(told.last(), Some(&("covers", 30, 30)));
        let order: Vec<&str> = told.iter().map(|(step, _, _)| *step).collect();
        let steps = ["opening", "folders", "books", "cards", "writing", "order", "covers"];
        assert!(order.is_sorted_by_key(|step| steps.iter().position(|s| s == step)), "{order:?}");
        assert!(told.iter().all(|(_, n, total)| n <= total));
        assert_eq!((done.report.books, done.report.updated, done.report.thumbs_made), (30, 30, 30));
        assert_eq!(done.view.books, books.len());
        assert_eq!(crate::folder::index::load(&data).unwrap().iter().map(|b| (b.id, b.title.clone())).collect::<Vec<_>>(), books);
        crate::folder::index::close(&data);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn the_releases_are_read_only_to_measure_something_and_kept_once_for_the_window() {
        let (tmp, data, _) = library::tests::older_library("releases-kept", 3);
        // the window's opening reads the library: its books are not kept, only counted
        assert_eq!(library::load(&data).unwrap().unwrap().books, 3);
        let readings = library::tests::readings_started(&data);
        // no result kept yet: nothing to measure
        assert!(tauri::async_runtime::block_on(releases_now(data.clone())).unwrap().units.is_empty());
        // a result kept from an earlier check, about a cycle none of these books is in: the books
        // are read, from the index already read, and the cycle is gone from the results
        let gone = releases::cycle_key("Gone", "Cycle");
        let unit = serde_json::json!({ "key": gone, "series": "Gone", "cycle": "Cycle", "status": "ok", "checkedAt": 1, "firstCheckedAt": 1, "byCycle": false, "volumes": [] });
        std::fs::write(data.join("releases.json"), serde_json::json!({ "units": { gone.clone(): unit } }).to_string()).unwrap();
        assert!(releases::load(&data).units.contains_key(&gone));
        assert!(tauri::async_runtime::block_on(releases_now(data.clone())).unwrap().units.is_empty());
        assert_eq!(library::tests::readings_started(&data), readings);
        // the results a check measured are given to the window's next question, once
        let kept = ResultsKept::default();
        let mut measured = releases::Store::default();
        measured.units.insert(gone.clone(), releases::load(&data).units[&gone].clone());
        kept.keep(Some(measured));
        assert!(kept.take().unwrap().units.contains_key(&gone));
        assert!(kept.take().is_none());
        crate::folder::index::close(&data);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_command_of_the_small_files_returns_while_the_disk_is_busy() {
        let data = std::env::temp_dir().join(format!("armarius-small-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        // another command of the small files holds them: a slow disk, the secure store asking the
        // system, as the window's thread used to wait for them
        let busy = SMALL_FILES.lock().unwrap();
        let place = reading::Place { format: "EPUB".into(), cfi: None, fraction: 0.4, ..Default::default() };
        let mut saving = Box::pin(in_turn(Ok(data.clone()), move |data| reading::save_place(data, "card-1", place, 0)));
        // the command gives the thread that called it back at once, and waits for its turn
        assert!(matches!(saving.as_mut().poll(&mut Context::from_waker(Waker::noop())), Poll::Pending));
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(matches!(saving.as_mut().poll(&mut Context::from_waker(Waker::noop())), Poll::Pending));
        assert!(reading::load(&data).places.is_empty(), "nothing written before its turn");
        drop(busy);
        tauri::async_runtime::block_on(saving).unwrap();
        assert_eq!(reading::load(&data).places.get("card-1").map(|p| p.fraction), Some(0.4));

        // one at a time among themselves: none reads the file another is writing, and no change
        // is lost
        let both: Vec<_> = (0..20)
            .map(|n| {
                let data = data.clone();
                std::thread::spawn(move || {
                    let place = reading::Place { format: "EPUB".into(), cfi: None, fraction: f64::from(n) / 100.0, ..Default::default() };
                    tauri::async_runtime::block_on(in_turn(Ok(data), move |data| reading::save_place(data, &format!("card-{n}"), place, 0)))
                })
            })
            .collect();
        for saved in both {
            saved.join().unwrap().unwrap();
        }
        assert_eq!(reading::load(&data).places.len(), 20);
        // (a command whose data folder cannot be found fails before it waits)
        assert_eq!(tauri::async_runtime::block_on(in_turn(Err(AppError::io("no data folder")), |_| Ok(()))).unwrap_err().code, "io");
        let _ = std::fs::remove_dir_all(&data);
    }

    // ---------------------------------------------------------------- Through the window

    /// What the window is given: the commands behind `faults::guarded`, as in `run`, in Tauri's
    /// own test double (the commands that need the real runtime's handle cannot be reached here).
    fn window_with(builder: tauri::Builder<tauri::test::MockRuntime>) -> (tauri::App<tauri::test::MockRuntime>, tauri::WebviewWindow<tauri::test::MockRuntime>) {
        let app = builder.build(tauri::test::mock_context(tauri::test::noop_assets())).unwrap();
        let window = tauri::WebviewWindowBuilder::new(&app, "main", Default::default()).build().unwrap();
        (app, window)
    }

    /// Asks a command as the window does, and gives its answer.
    fn ask(window: &tauri::WebviewWindow<tauri::test::MockRuntime>, command: &str, args: serde_json::Value) -> Result<serde_json::Value, serde_json::Value> {
        let request = tauri::webview::InvokeRequest {
            cmd: command.into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            url: if cfg!(windows) { "http://tauri.localhost" } else { "tauri://localhost" }.parse().unwrap(),
            body: tauri::ipc::InvokeBody::Json(args),
            headers: Default::default(),
            invoke_key: tauri::test::INVOKE_KEY.to_string(),
        };
        tauri::test::get_ipc_response(window, request).map(|body| body.deserialize::<serde_json::Value>().unwrap())
    }

    #[tauri::command]
    fn made_to_panic() -> AppResult<()> {
        panic!("a command made to harm")
    }

    #[test]
    fn a_command_that_fails_is_written_in_the_journal_of_faults() {
        let turn = faults::tests::journal_in("command");
        let (_app, window) = window_with(tauri::test::mock_builder().invoke_handler(faults::guarded(tauri::generate_handler![enhance_candidate_blurry])));
        // a large cover from a place covers are not taken from: refused before anything is asked
        let cover = sorting::Cover { w: 2000, h: 3000, full: "https://nowhere.invalid/cover.jpg".into(), ..Default::default() };
        let failure = ask(&window, "enhance_candidate_blurry", serde_json::json!({ "cover": cover })).unwrap_err();
        assert_eq!(failure, serde_json::json!({ "code": "coverUnavailable", "detail": "https://nowhere.invalid/cover.jpg" }));
        let journal = faults::read(&turn.data);
        let line = journal.lines().find(|l| l.contains(" command: coverUnavailable: ")).expect("the failure is in the journal");
        assert!(line.ends_with(&format!(" {} command: coverUnavailable: https://nowhere.invalid/cover.jpg", env!("CARGO_PKG_VERSION"))), "{line}");
    }

    #[test]
    fn the_licences_are_given_to_the_window() {
        let (_app, window) = window_with(tauri::test::mock_builder().invoke_handler(tauri::generate_handler![licences_text]));
        let text = ask(&window, "licences_text", serde_json::json!({})).expect("LICENCES.txt is read");
        let text = text.as_str().expect("a text");
        assert!(text.starts_with("Armarius: licences and notices"), "{}", &text[..80.min(text.len())]);
        // the program's own licence, and a crate it is compiled with
        assert!(text.contains("GNU GENERAL PUBLIC LICENSE") && text.contains("- rusqlite "));
    }

    #[test]
    fn a_command_that_panics_answers_the_window_with_a_failure() {
        faults::watch_panics();
        let turn = faults::tests::journal_in("panic");
        let opened = OpenedState { files: std::sync::Mutex::new(vec!["a.epub".into()]) };
        let (_app, window) = window_with(tauri::test::mock_builder().manage(opened).invoke_handler(faults::guarded(tauri::generate_handler![made_to_panic, opened_files])));
        let failure = ask(&window, "made_to_panic", serde_json::json!({})).unwrap_err();
        assert_eq!(failure, serde_json::json!({ "code": "panic", "detail": "made_to_panic: a command made to harm" }));
        let journal = faults::read(&turn.data);
        assert!(journal.lines().any(|l| l.contains(" panic: a command made to harm at src")), "{journal}");
        // (written once: as a panic, not again as a command that failed)
        assert!(!journal.contains(" command: panic"), "{journal}");
        // the window goes on being answered
        assert_eq!(ask(&window, "opened_files", serde_json::json!({})), Ok(serde_json::json!(["a.epub"])));
    }

    #[test]
    fn a_lock_left_poisoned_by_a_panic_does_not_stop_the_next_command() {
        let opened = OpenedState { files: std::sync::Mutex::new(vec!["a.epub".into()]) };
        let (app, window) = window_with(
            tauri::test::mock_builder().manage(opened).manage(CoverSearchState::default()).invoke_handler(faults::guarded(tauri::generate_handler![opened_files, cancel_book_cover_search])),
        );
        let files = &app.state::<OpenedState>().inner().files;
        let search = &app.state::<CoverSearchState>().inner().cancel;
        *search.lock().unwrap() = Some(Arc::new(AtomicBool::new(false)));
        // a panic while each lock is held leaves it poisoned
        std::thread::scope(|threads| {
            let held = threads.spawn(|| {
                let _files = files.lock().unwrap();
                let _search = search.lock().unwrap();
                panic!("a lock poisoned on purpose");
            });
            assert!(held.join().is_err());
        });
        assert!(files.is_poisoned() && search.is_poisoned());
        // the next commands take the lock back and answer
        assert_eq!(ask(&window, "opened_files", serde_json::json!({})), Ok(serde_json::json!(["a.epub"])));
        assert_eq!(ask(&window, "opened_files", serde_json::json!({})), Ok(serde_json::json!([])));
        assert_eq!(ask(&window, "cancel_book_cover_search", serde_json::json!({})), Ok(serde_json::Value::Null));
        assert!(search.lock().unwrap_or_else(std::sync::PoisonError::into_inner).as_ref().unwrap().load(Ordering::SeqCst), "the search was stopped");
    }

    /// The title of a book and its stars are written one after the other when the stars are another
    /// person's than the first: the stars refused, the title that was written is taken back.
    #[test]
    fn what_a_gesture_wrote_before_it_failed_can_be_taken_back() {
        use folder::{card::Card, edit, index, people, undo};
        let tmp = std::env::temp_dir().join(format!("armarius-half-a-gesture-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let (library, data) = (tmp.join("library"), tmp.join("data"));
        folder::ensure_marker(&library, 0).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        let dir = library.join("Author/Mort");
        std::fs::create_dir_all(&dir).unwrap();
        Card { format: folder::card::CARD_FORMAT, id: "mort".into(), title: "Mort".into(), authors: vec!["Author".into()], ..Default::default() }.write(&dir).unwrap();
        index::scan(&library, &data, |_, _| {}).unwrap();
        let zoe = people::add(&library, "Zoé", 0).unwrap()[1].id.clone();
        std::fs::write(data.join("settings.json"), serde_json::json!({ "person": zoe }).to_string()).unwrap();
        people::follow(&library, &data).unwrap();
        // (her marks are read, and cannot be written: a later version's)
        std::fs::write(library.join(people::PEOPLE_DIR).join(&zoe).join("marks.json"), r#"{"version":99,"marks":{}}"#).unwrap();
        let title = || index::load(&data).unwrap()[0].title.clone();
        let id = index::load(&data).unwrap()[0].id;
        let write = |title: &'static str, rating: Option<f64>| {
            noted(&library, &data, undo::Kind::Edit, move |library, data, ways| {
                edit::update_noted(library, data, id, &edit::Edit { title: title.into(), authors: vec!["Author".into()], rating, ..Default::default() }, 1_795_429_800, ways)
            })
        };
        assert_eq!(write("Mortality", Some(4.0)).unwrap_err().code, "newerLibrary");
        assert_eq!(title(), "Mortality");
        let last = undo::last(&data, &library, true).unwrap().expect("a gesture to take back");
        assert_eq!((last.what.name.as_str(), last.what.count), ("Mortality", 1));
        undo::turn(&library, &data, None, true, 1_795_429_900, &AtomicBool::new(false), &|_, _| {}, &undo::SYSTEM).unwrap();
        assert_eq!(title(), "Mort");
        // one that wrote nothing is no gesture
        assert!(write("", None).is_err());
        assert!(undo::last(&data, &library, true).unwrap().is_none());
        index::close(&data);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn a_job_that_panics_can_be_started_again() {
        let mark = Arc::new(AtomicBool::new(false));
        // as the commands do: the mark put up, then moved into the work they start
        let running = Running::start(&mark).unwrap();
        assert!(Running::start(&mark).is_none(), "one job of a kind at a time");
        let work = tauri::async_runtime::spawn_blocking(move || {
            let _running = running;
            panic!("a book made to harm");
        });
        assert!(tauri::async_runtime::block_on(work).is_err());
        let again = Running::start(&mark);
        assert!(again.is_some(), "the job can be started again");
        drop(again);

        // the releases are checked on a thread of their own
        let running = Running::start(&mark).unwrap();
        assert!(
            std::thread::spawn(move || {
                let _running = running;
                panic!("an answer made to harm");
            })
            .join()
            .is_err()
        );
        assert!(!mark.load(Ordering::SeqCst));

        // a command that returns before its work starts (no data folder, say)
        let early = |mark: &Arc<AtomicBool>| -> AppResult<()> {
            let _running = Running::start(mark).ok_or_else(|| AppError::new("alreadyRunning", ""))?;
            Err(AppError::io("no data folder"))
        };
        assert_eq!(early(&mark).unwrap_err().code, "io");
        assert_eq!(early(&mark).unwrap_err().code, "io", "not alreadyRunning");
    }
}
