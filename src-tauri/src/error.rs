use serde::{Serialize, Serializer};

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("island window not found")]
    WindowMissing,
    #[error("no monitor available")]
    NoMonitor,
    #[error("invalid input: {0}")]
    Invalid(String),
    #[error("not found")]
    NotFound,
    #[error("database error: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[cfg(windows)]
    #[error("windows error: {0}")]
    Win(#[from] windows::core::Error),
    #[error(transparent)]
    Tauri(#[from] tauri::Error),
}

// Commands send errors to the frontend as plain strings.
impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

pub type AppResult<T> = Result<T, AppError>;

// UI language for user-facing errors (set from Settings).
static INDONESIAN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_indonesian(on: bool) {
    INDONESIAN.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Picks the message for the current UI language.
pub fn tr(en: &str, id: &str) -> String {
    if INDONESIAN.load(std::sync::atomic::Ordering::Relaxed) { id } else { en }.to_string()
}
