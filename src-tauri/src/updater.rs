//! Update check against the GitHub releases repo (`plugins.updater` in tauri.conf.json).
//! Downloads are verified against the public key before anything runs, and only
//! installed when the user asks. The check itself tells GitHub only the usual request data.

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::UpdaterExt;

use crate::error::{tr, AppError, AppResult};

pub const EVENT: &str = "update://available";
const STARTUP_DELAY: std::time::Duration = std::time::Duration::from_secs(30);

#[derive(Debug, Clone, Serialize)]
pub struct Available {
    pub version: String,
}

fn failed(e: tauri_plugin_updater::Error) -> AppError {
    AppError::Invalid(format!("{}: {e}", tr("Update failed", "Update gagal")))
}

async fn check(app: &AppHandle) -> AppResult<Option<tauri_plugin_updater::Update>> {
    app.updater().map_err(failed)?.check().await.map_err(failed)
}

#[tauri::command]
pub async fn update_check(app: AppHandle) -> AppResult<Option<Available>> {
    Ok(check(&app).await?.map(|u| Available { version: u.version }))
}

/// Windows: the installer takes over and closes the app, then reopens it.
#[tauri::command]
pub async fn update_install(app: AppHandle) -> AppResult<()> {
    let update = check(&app).await?.ok_or(AppError::NotFound)?;
    update.download_and_install(|_, _| {}, || {}).await.map_err(failed)
}

/// Quiet check after startup; only the pill mentions a new version, nothing installs by itself.
/// Skipped in dev builds. A failure (offline, no release yet) is only logged.
pub fn check_on_startup(app: AppHandle) {
    if cfg!(debug_assertions) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(STARTUP_DELAY).await;
        match check(&app).await {
            Ok(Some(u)) => {
                let _ = app.emit_to(crate::island::LABEL, EVENT, Available { version: u.version });
            }
            Ok(None) => {}
            Err(e) => log::info!("update check: {e}"),
        }
    });
}
