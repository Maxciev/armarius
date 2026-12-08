//! Errors sent to the interface as a stable code plus a technical detail.
//! The interface translates the code into the user's language.
//!
//! A command that fails answers the window with its error, `{ code, detail }`, and the error is
//! written in the journal of faults on the way (`From<AppError> for InvokeError`, the one door by
//! which a command's failure leaves the Rust side). An error kept in what is sent otherwise (a
//! library whose reading failed, the watcher's state) is written as it is with `as_said`.

use serde::{Serialize, Serializer};
use std::fmt::Display;

#[derive(Debug, Clone)]
pub struct AppError {
    /// Stable identifier, translated by the interface (`errors.<code>`).
    pub code: &'static str,
    /// Technical detail (path, system message); shown as is.
    pub detail: String,
}

impl AppError {
    pub fn new(code: &'static str, detail: impl Display) -> Self {
        Self { code, detail: detail.to_string() }
    }

    pub fn database(detail: impl Display) -> Self {
        Self::new("database", detail)
    }

    pub fn io(detail: impl Display) -> Self {
        Self::new("io", detail)
    }
}

/// What the window receives of an error.
#[derive(Serialize, Clone, Copy)]
pub struct Said<'a> {
    pub code: &'a str,
    pub detail: &'a str,
}

impl AppError {
    /// The error as the window receives it.
    pub fn said(&self) -> Said<'_> {
        Said { code: self.code, detail: &self.detail }
    }

    /// The error as a command's answer, without a line in the journal of faults (one was
    /// written already: a panic).
    pub fn to_window(&self) -> tauri::ipc::InvokeError {
        tauri::ipc::InvokeError(serde_json::to_value(self.said()).unwrap_or_default())
    }
}

/// A command that fails: its error goes to the window, and into the journal of faults.
impl From<AppError> for tauri::ipc::InvokeError {
    fn from(error: AppError) -> Self {
        crate::faults::note_error("command", &error);
        error.to_window()
    }
}

/// For a field that holds an error: `#[serde(serialize_with = "crate::error::as_said")]`.
pub fn as_said<S: Serializer>(error: &AppError, to: S) -> Result<S::Ok, S::Error> {
    error.said().serialize(to)
}

/// For a field that may hold an error: `#[serde(serialize_with = "crate::error::as_said_maybe")]`.
pub fn as_said_maybe<S: Serializer>(error: &Option<AppError>, to: S) -> Result<S::Ok, S::Error> {
    error.as_ref().map(AppError::said).serialize(to)
}

impl Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.detail)
    }
}

impl From<rusqlite::Error> for AppError {
    fn from(e: rusqlite::Error) -> Self {
        Self::database(e)
    }
}

impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        Self::io(e)
    }
}

pub type AppResult<T> = Result<T, AppError>;
