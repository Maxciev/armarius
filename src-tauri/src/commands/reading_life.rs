//! A reading life, as the window asks for it (docs/READING-LIFE.md, "The contract"): the marks of a
//! book beside "read" (`folder/marks.rs`), the order of a shelf, the journal and the year made of it
//! (`folder/journal.rs`), and the goals (`folder/goals.rs`).

use crate::calibre::Book;
use crate::error::AppResult;
use crate::folder::goals::{self, Goals};
use crate::folder::journal::{self, GoalsNow, ReadingYear, Stretch};
use crate::folder::shelves::{self, Shelf};
use crate::folder::undo::Kind;
use crate::folder::{index, marks, people};
use crate::{data_dir, join_error, library_folder, now_secs, one_gesture};
use std::path::Path;
use tauri::AppHandle;

/// Runs `work` on the library's folder and the data folder, off the window's thread.
async fn on_library<T: Send + 'static>(app: &AppHandle, work: impl FnOnce(&Path, &Path) -> AppResult<T> + Send + 'static) -> AppResult<T> {
    let data = data_dir(app)?;
    tauri::async_runtime::spawn_blocking(move || work(&library_folder(&data)?, &data)).await.map_err(join_error)?
}

/// Marks a book as read, on this day when one is given, or as not read.
#[tauri::command]
pub async fn book_set_read(app: AppHandle, id: i64, read: bool, on: Option<String>) -> AppResult<Book> {
    let kind = if read { Kind::Read } else { Kind::Unread };
    one_gesture(&app, kind, move |library, data, ways| marks::set_read(library, data, id, read, on.as_deref(), now_secs(), ways)).await
}

/// Sets a book aside, or takes it up again.
#[tauri::command]
pub async fn book_set_aside(app: AppHandle, id: i64, aside: bool) -> AppResult<Book> {
    let kind = if aside { Kind::Aside } else { Kind::NotAside };
    one_gesture(&app, kind, move |library, data, ways| marks::set_aside(library, data, id, aside, now_secs(), ways)).await
}

/// Writes the days a book was finished.
#[tauri::command]
pub async fn book_finished(app: AppHandle, id: i64, days: Vec<String>) -> AppResult<Book> {
    one_gesture(&app, Kind::Finished, move |library, data, ways| marks::set_finished(library, data, id, &days, now_secs(), ways)).await
}

/// Gives a book its stars alone, or takes them away.
#[tauri::command]
pub async fn book_rate(app: AppHandle, id: i64, rating: Option<f64>) -> AppResult<Book> {
    one_gesture(&app, Kind::Rated, move |library, data, ways| marks::rate(library, data, id, rating, now_secs(), ways)).await
}

/// Puts a shelf's books in the order given.
#[tauri::command]
pub async fn shelf_order(app: AppHandle, id: String, books: Vec<i64>) -> AppResult<Shelf> {
    on_library(&app, move |library, data| shelves::order(library, data, &shelves::at_window(library, data, &id)?, &books, now_secs())).await
}

/// Writes down a stretch read in Armarius's reader.
#[tauri::command]
pub async fn reading_note(app: AppHandle, book: String, stretch: Stretch) -> AppResult<()> {
    on_library(&app, move |library, data| journal::note(library, data, &book, stretch, now_secs())).await
}

/// What was read in a year; this one when none is named.
#[tauri::command]
pub async fn reading_year(app: AppHandle, year: Option<i64>) -> AppResult<ReadingYear> {
    on_library(&app, move |library, data| journal::year(library, data, year, now_secs())).await
}

#[tauri::command]
pub async fn goals(app: AppHandle) -> AppResult<Goals> {
    on_library(&app, |library, data| goals::get_of(library, index::shown(data)?.as_deref())).await
}

#[tauri::command]
pub async fn set_goals(app: AppHandle, goals: Goals) -> AppResult<Goals> {
    on_library(&app, move |library, data| goals::set_of(library, people::at_window(library, data)?.as_deref(), goals, now_secs())).await
}

/// Where the goals stand.
#[tauri::command]
pub async fn goals_now(app: AppHandle) -> AppResult<GoalsNow> {
    on_library(&app, |library, data| journal::goals_now(library, data, now_secs())).await
}
