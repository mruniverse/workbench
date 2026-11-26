use std::fmt;

use serde::Serialize;

/// Stable error codes for the IPC boundary. They never carry user content or SQL details.
///
/// Serializes as `{"code": "validation" | "not_found" | "storage"}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum CoreError {
    /// Input broke a documented rule (required text, character limit); nothing was written.
    Validation,
    /// The referenced project does not exist.
    NotFound,
    /// SQLite or the filesystem failed; any open transaction was rolled back.
    Storage,
}

pub type Result<T> = std::result::Result<T, CoreError>;

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Validation => "validation",
            Self::NotFound => "not_found",
            Self::Storage => "storage",
        })
    }
}

impl std::error::Error for CoreError {}

impl From<rusqlite::Error> for CoreError {
    fn from(_: rusqlite::Error) -> Self {
        Self::Storage
    }
}

impl From<std::io::Error> for CoreError {
    fn from(_: std::io::Error) -> Self {
        Self::Storage
    }
}
