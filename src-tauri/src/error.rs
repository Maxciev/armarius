//! Errors sent to the interface as a stable code plus a technical detail.
//! The interface translates the code into the user's language.

use serde::Serialize;
use std::fmt::Display;

#[derive(Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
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
