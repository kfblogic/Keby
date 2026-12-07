//! Where Keby keeps its files. Same folder as the Tauri app (the identifier is kept), so logs and,
//! later, data carry over.

use std::path::PathBuf;

/// `%LOCALAPPDATA%\com.keby.island\logs`
pub fn logs_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("com.keby.island").join("logs")
}

/// `%APPDATA%\com.keby.island`, where the Tauri app keeps `keby.db` (its `app_data_dir`).
pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("com.keby.island")
}
