use serde::{Serialize, Serializer};

/// Errors returned to the UI. Messages are written for humans: they say what
/// went wrong and, where possible, what to do next.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("DDEV isn't installed, or Portside can't find it. Install DDEV or set its location in Settings.")]
    DdevNotFound,

    #[error("\"{0}\" isn't a valid project name.")]
    InvalidProjectName(String),

    #[error("Invalid settings: {0}")]
    InvalidSettings(String),

    #[error("This file isn't a Portside settings export.")]
    NotASettingsFile,

    #[error("DDEV returned something Portside couldn't read: {0}")]
    UnexpectedOutput(String),

    #[error("{0}")]
    Fix(String),

    #[error("{0}")]
    Io(#[from] std::io::Error),

    #[error("{0}")]
    Json(#[from] serde_json::Error),

    #[error("{0}")]
    Tauri(#[from] tauri::Error),
}

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

pub type AppResult<T> = Result<T, AppError>;
