//! Calibre's columns made fields (`folder/columns.rs`), as the window asks for it:
//! docs/OWN-FIELDS.md, "The contract". On a computer alone: a phone takes no calibre library in.

use crate::error::AppResult;
use crate::folder::columns::{self, Brought};
use crate::folder::edit::EachDone;
use crate::folder::undo;
use crate::{EachState, now_secs, several_books};
use std::sync::{Arc, Mutex, PoisonError};
use tauri::{AppHandle, State};

/// Brings calibre's columns of these labels in as fields, with their values, for a library whose
/// folder still has calibre's database: stopped (`cancel_books_to_each`), told ("books-each") and
/// noted as one gesture as every change of several books is.
#[tauri::command]
pub async fn calibre_columns_bring(app: AppHandle, state: State<'_, EachState>, labels: Vec<String>) -> AppResult<Brought> {
    let brought: Arc<Mutex<Brought>> = Arc::default();
    let kept = brought.clone();
    // (the gesture is named by the column when there is one, not by a book)
    let done = several_books(app, state, undo::Kind::ColumnsBrought, Some(String::new()), move |library, data, cancel, progress| {
        let mut brought = columns::bring(library, data, &labels, now_secs(), cancel, progress)?;
        let done = EachDone { changed: std::mem::take(&mut brought.changed), ways: std::mem::take(&mut brought.ways), ..Default::default() };
        *kept.lock().unwrap_or_else(PoisonError::into_inner) = brought;
        Ok(done)
    })
    .await?;
    let brought = std::mem::take(&mut *brought.lock().unwrap_or_else(PoisonError::into_inner));
    Ok(Brought { changed: done.changed, ..brought })
}
