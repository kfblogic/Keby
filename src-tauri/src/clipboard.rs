//! Local clipboard history (Windows). Text, links and images are stored only in
//! the app's SQLite database and data folder; nothing is ever sent anywhere.
//!
//! Privacy: content that password managers and other apps mark as private
//! (`ExcludeClipboardContentFromMonitorProcessing`, `Clipboard Viewer Ignore`,
//! or `CanIncludeInClipboardHistory` = 0, the same signals Windows' own Win+V
//! history honours) is never recorded.

use std::{
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
    sync::atomic::{AtomicIsize, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use base64::Engine;
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use windows::{
    core::w,
    Win32::{
        Foundation::{HANDLE, HGLOBAL, HWND},
        System::{
            DataExchange::{
                CloseClipboard, GetClipboardData, GetClipboardSequenceNumber, IsClipboardFormatAvailable,
                OpenClipboard, RegisterClipboardFormatW,
            },
            Memory::{GlobalLock, GlobalSize, GlobalUnlock},
        },
        UI::WindowsAndMessaging::{GetForegroundWindow, SetForegroundWindow},
    },
};

use crate::{
    db::Db,
    error::{AppError, AppResult},
    settings::SettingsState,
};

pub const EVENT: &str = "clipboard://changed";
/// Longer text is skipped rather than truncated: a partial paste is worse than none.
const MAX_TEXT_BYTES: usize = 256 * 1024;
const MAX_IMAGE_PIXELS: usize = 24_000_000;
const POLL: Duration = Duration::from_millis(400);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Text,
    Url,
    Image,
}

impl Kind {
    fn as_str(self) -> &'static str {
        match self {
            Kind::Text => "text",
            Kind::Url => "url",
            Kind::Image => "image",
        }
    }
    fn parse(s: &str) -> Self {
        match s {
            "url" => Kind::Url,
            "image" => Kind::Image,
            _ => Kind::Text,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipItem {
    pub id: i64,
    pub kind: Kind,
    /// Text/URL content; for images, "W×H".
    pub text: String,
    pub pinned: bool,
    pub created_at: i64,
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn hash_of(kind: Kind, bytes: &[u8]) -> String {
    let mut h = DefaultHasher::new();
    kind.as_str().hash(&mut h);
    bytes.hash(&mut h);
    format!("{:016x}", h.finish())
}

/// A single-line http(s) link is shown and opened as a URL; anything else is text.
pub fn classify(text: &str) -> Kind {
    let t = text.trim();
    let is_url = !t.contains(char::is_whitespace)
        && (t.starts_with("https://") || t.starts_with("http://"))
        && t.len() > "https://".len();
    if is_url { Kind::Url } else { Kind::Text }
}

// ---------- storage ----------

pub struct ClipStore {
    pub images_dir: PathBuf,
}

/// Insert, or for content already in history move it to the top.
pub fn record(db: &Db, kind: Kind, text: &str, hash: &str, image_path: Option<&Path>) -> AppResult<()> {
    db.conn().execute(
        "INSERT INTO clipboard_items (kind, text, image_path, hash, pinned, created_at)
         VALUES (?1, ?2, ?3, ?4, 0, ?5)
         ON CONFLICT(hash) DO UPDATE SET created_at = excluded.created_at",
        params![kind.as_str(), text, image_path.map(|p| p.to_string_lossy().into_owned()), hash, now()],
    )?;
    Ok(())
}

/// Keep the newest `max` unpinned items; pinned items are never trimmed.
/// Returns image files that belonged to removed rows so the caller can delete them.
pub fn trim(db: &Db, max: u32) -> AppResult<Vec<PathBuf>> {
    let conn = db.conn();
    let mut stmt = conn.prepare(
        "SELECT id, image_path FROM clipboard_items WHERE pinned = 0
         ORDER BY created_at DESC, id DESC LIMIT -1 OFFSET ?1",
    )?;
    let doomed: Vec<(i64, Option<String>)> =
        stmt.query_map([max], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    for (id, _) in &doomed {
        conn.execute("DELETE FROM clipboard_items WHERE id = ?1", [id])?;
    }
    Ok(doomed.into_iter().filter_map(|(_, p)| p.map(PathBuf::from)).collect())
}

pub fn list(db: &Db, query: &str) -> AppResult<Vec<ClipItem>> {
    let conn = db.conn();
    // Images have no searchable text, so a query shows text and links only.
    let like = format!("%{}%", query.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
    let mut stmt = conn.prepare(
        "SELECT id, kind, text, pinned, created_at FROM clipboard_items
         WHERE ?1 = '' OR (kind != 'image' AND text LIKE ?2 ESCAPE '\\')
         ORDER BY pinned DESC, created_at DESC, id DESC LIMIT 300",
    )?;
    let rows = stmt.query_map(params![query.trim(), like], |r| {
        Ok(ClipItem {
            id: r.get(0)?,
            kind: Kind::parse(&r.get::<_, String>(1)?),
            text: r.get(2)?,
            pinned: r.get(3)?,
            created_at: r.get(4)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn get(db: &Db, id: i64) -> AppResult<(Kind, String, Option<String>)> {
    db.conn()
        .query_row("SELECT kind, text, image_path FROM clipboard_items WHERE id = ?1", [id], |r| {
            Ok((Kind::parse(&r.get::<_, String>(0)?), r.get(1)?, r.get(2)?))
        })
        .optional()?
        .ok_or(AppError::NotFound)
}

fn remove_files(paths: impl IntoIterator<Item = PathBuf>) {
    for p in paths {
        if let Err(e) = std::fs::remove_file(&p) {
            log::warn!("couldn't delete {}: {e}", p.display());
        }
    }
}

// ---------- capture ----------

/// True when the current clipboard content asks not to be recorded.
fn is_private() -> bool {
    unsafe {
        let exclude = RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"));
        let ignore = RegisterClipboardFormatW(w!("Clipboard Viewer Ignore"));
        if IsClipboardFormatAvailable(exclude).is_ok() || IsClipboardFormatAvailable(ignore).is_ok() {
            return true;
        }
        let history = RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory"));
        if IsClipboardFormatAvailable(history).is_err() {
            return false;
        }
        // The flag is a DWORD; 0 means "keep out of history". Fail closed if unreadable.
        if OpenClipboard(None).is_err() {
            return true;
        }
        let mut private = true;
        if let Ok(HANDLE(h)) = GetClipboardData(history) {
            let mem = HGLOBAL(h);
            let p = GlobalLock(mem) as *const u32;
            if !p.is_null() && GlobalSize(mem) >= 4 {
                private = *p == 0;
            }
            let _ = GlobalUnlock(mem);
        }
        let _ = CloseClipboard();
        private
    }
}

/// What the island shows briefly after a copy.
#[derive(Debug, Clone, Serialize)]
pub struct Captured {
    pub kind: Kind,
    /// First line of text (at most 80 chars), or "WxH" for images.
    pub preview: String,
}

fn preview(text: &str) -> String {
    let line = text.trim().lines().next().unwrap_or("").trim();
    let mut p: String = line.chars().take(80).collect();
    if line.chars().count() > 80 {
        p.push('\u{2026}');
    }
    p
}

fn capture(app: &AppHandle, cb: &mut arboard::Clipboard, store: &ClipStore) -> AppResult<Option<Captured>> {
    let prefs = app.state::<SettingsState>().get();
    if !prefs.clipboard_enabled || is_private() {
        return Ok(None);
    }
    let db = app.state::<Db>();

    let captured = if let Ok(text) = cb.get_text() {
        if text.trim().is_empty() || text.len() > MAX_TEXT_BYTES {
            return Ok(None);
        }
        let kind = classify(&text);
        record(&db, kind, &text, &hash_of(kind, text.as_bytes()), None)?;
        Captured { kind, preview: preview(&text) }
    } else if prefs.clipboard_images {
        let Ok(img) = cb.get_image() else { return Ok(None) };
        if img.width * img.height > MAX_IMAGE_PIXELS {
            return Ok(None);
        }
        let hash = hash_of(Kind::Image, &img.bytes);
        let path = store.images_dir.join(format!("{hash}.png"));
        if !path.exists() {
            let png = crate::shell::encode_png(&img.bytes, img.width as u32, img.height as u32)?;
            std::fs::write(&path, png)?;
        }
        let size = format!("{}×{}", img.width, img.height);
        record(&db, Kind::Image, &size, &hash, Some(&path))?;
        Captured { kind: Kind::Image, preview: size }
    } else {
        return Ok(None);
    };
    remove_files(trim(&db, prefs.clipboard_max_items)?);
    Ok(Some(captured))
}

/// Background watcher: reads the clipboard only when its sequence number changes.
pub fn watch(app: AppHandle) -> AppResult<()> {
    let images_dir = app.path().app_data_dir()?.join("clipboard");
    std::fs::create_dir_all(&images_dir)?;
    let store = ClipStore { images_dir };
    std::thread::spawn(move || {
        let mut cb = match arboard::Clipboard::new() {
            Ok(c) => c,
            Err(e) => return log::error!("clipboard unavailable: {e}"),
        };
        let mut last = unsafe { GetClipboardSequenceNumber() };
        loop {
            std::thread::sleep(POLL);
            let seq = unsafe { GetClipboardSequenceNumber() };
            if seq == last {
                continue;
            }
            last = seq;
            match capture(&app, &mut cb, &store) {
                // Payload = what was copied (the island shows it briefly);
                // list edits emit `null`.
                Ok(Some(c)) => {
                    let _ = app.emit(EVENT, Some(c));
                }
                Ok(None) => {}
                // Another app holding the clipboard open is routine; try the next change.
                Err(e) => log::debug!("clipboard capture skipped: {e}"),
            }
        }
    });
    Ok(())
}

// ---------- commands ----------

#[tauri::command]
pub fn clipboard_list(db: State<Db>, query: Option<String>) -> AppResult<Vec<ClipItem>> {
    list(&db, query.as_deref().unwrap_or(""))
}

/// Put an item back on the clipboard (it then moves to the top of history).
#[tauri::command]
pub fn clipboard_copy(db: State<Db>, id: i64) -> AppResult<()> {
    put_on_clipboard(&db, id)
}

/// The window that was active when the quick-paste shortcut was pressed.
static QUICK_TARGET: AtomicIsize = AtomicIsize::new(0);

/// Quick-paste shortcut: remember the active window, then take the keyboard so 1-9 reach the panel.
pub fn quick_open(app: &AppHandle) {
    let Ok(win) = crate::island::window(app) else { return };
    // Hidden for a fullscreen app or the tray: don't pull focus out of it for an invisible panel.
    if !win.is_visible().unwrap_or(false) {
        return;
    }
    let Ok(own) = win.hwnd() else { return };
    let active = unsafe { GetForegroundWindow() }.0 as isize;
    if active != own.0 as isize {
        QUICK_TARGET.store(active, Ordering::SeqCst);
    }
    let _ = win.set_focus();
    let _ = app.emit_to(crate::island::LABEL, "island://quick-paste", ());
}

/// Paste an item into the window remembered by `quick_open`.
#[tauri::command]
pub fn clipboard_quick_paste(db: State<Db>, id: i64) -> AppResult<()> {
    put_on_clipboard(&db, id)?;
    crate::shell::paste_back(HWND(QUICK_TARGET.load(Ordering::SeqCst) as _))
}

/// Closed without pasting: hand the keyboard back, unless the user already moved on.
#[tauri::command]
pub fn clipboard_quick_cancel(app: AppHandle) -> AppResult<()> {
    let own = crate::island::window(&app)?.hwnd()?.0 as isize;
    unsafe {
        if GetForegroundWindow().0 as isize == own {
            let _ = SetForegroundWindow(HWND(QUICK_TARGET.load(Ordering::SeqCst) as _));
        }
    }
    Ok(())
}

fn put_on_clipboard(db: &Db, id: i64) -> AppResult<()> {
    let (kind, text, image) = get(db, id)?;
    let mut cb = arboard::Clipboard::new().map_err(|e| AppError::Invalid(e.to_string()))?;
    let err = |e: arboard::Error| AppError::Invalid(format!("{}: {e}", crate::error::tr("Clipboard busy, try again", "Clipboard lagi sibuk, coba lagi")));
    match (kind, image) {
        (Kind::Image, Some(path)) => {
            let decoded = crate::shell::decode_png(&std::fs::read(path)?)?;
            cb.set_image(arboard::ImageData {
                width: decoded.0 as usize,
                height: decoded.1 as usize,
                bytes: decoded.2.into(),
            })
            .map_err(err)
        }
        _ => cb.set_text(text).map_err(err),
    }
}

/// Drag an item into another app (sync command = runs on the UI thread).
/// Text goes as text; images go as their stored PNG file. Apps that ignore dropped
/// text (WhatsApp, Discord) get it pasted instead, which overwrites the clipboard.
#[tauri::command]
pub fn clipboard_drag_out(app: AppHandle, db: State<Db>, id: i64) -> AppResult<()> {
    let (kind, text, image) = get(&db, id)?;
    let hwnd = crate::island::window(&app)?.hwnd()?.0 as isize;
    match (kind, image) {
        (Kind::Image, Some(path)) => crate::shell::drag_out(hwnd, &[path]),
        _ => {
            if !crate::shell::drag_text(hwnd, &text)? {
                return Ok(());
            }
            let Some(target) = crate::shell::paste_target() else {
                return Ok(());
            };
            arboard::Clipboard::new()
                .and_then(|mut cb| cb.set_text(text))
                .map_err(|e| AppError::Invalid(format!("{}: {e}", crate::error::tr("Clipboard busy, try again", "Clipboard lagi sibuk, coba lagi"))))?;
            crate::shell::paste_into(target)
        }
    }
}

#[tauri::command]
pub fn clipboard_pin(app: AppHandle, db: State<Db>, id: i64, pinned: bool) -> AppResult<()> {
    db.conn().execute("UPDATE clipboard_items SET pinned = ?2 WHERE id = ?1", params![id, pinned])?;
    let _ = app.emit(EVENT, None::<Captured>);
    Ok(())
}

#[tauri::command]
pub fn clipboard_delete(app: AppHandle, db: State<Db>, id: i64) -> AppResult<()> {
    let (_, _, image) = get(&db, id)?;
    db.conn().execute("DELETE FROM clipboard_items WHERE id = ?1", [id])?;
    remove_files(image.map(PathBuf::from));
    let _ = app.emit(EVENT, None::<Captured>);
    Ok(())
}

/// Clears history. Pinned items are kept unless `include_pinned`.
#[tauri::command]
pub fn clipboard_clear(app: AppHandle, db: State<Db>, include_pinned: bool) -> AppResult<()> {
    let images: Vec<String> = {
        let conn = db.conn();
        let filter = if include_pinned { "" } else { " WHERE pinned = 0" };
        let mut stmt = conn.prepare(&format!("SELECT image_path FROM clipboard_items{filter}"))?;
        let images = stmt.query_map([], |r| r.get::<_, Option<String>>(0))?.filter_map(|r| r.ok().flatten()).collect();
        conn.execute(&format!("DELETE FROM clipboard_items{filter}"), [])?;
        images
    };
    remove_files(images.into_iter().map(PathBuf::from));
    let _ = app.emit(EVENT, None::<Captured>);
    Ok(())
}

/// Copy the text found in an image item; the watcher then lists it like any other copy.
#[tauri::command]
pub async fn clipboard_ocr(db: State<'_, Db>, id: i64) -> AppResult<()> {
    let (_, _, image) = get(&db, id)?;
    let path = image.ok_or(AppError::NotFound)?;
    tauri::async_runtime::spawn_blocking(move || -> AppResult<()> {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        let text = crate::shell::ocr_png(&path)?;
        if text.trim().is_empty() {
            return Err(AppError::Invalid(crate::error::tr("No text found in this image", "Tidak ada teks di gambar ini")));
        }
        arboard::Clipboard::new()
            .and_then(|mut cb| cb.set_text(text))
            .map_err(|e| AppError::Invalid(format!("{}: {e}", crate::error::tr("Clipboard busy, try again", "Clipboard lagi sibuk, coba lagi"))))
    })
    .await
    .map_err(|e| AppError::Invalid(e.to_string()))?
}

/// Image item as a data URL for display.
#[tauri::command]
pub async fn clipboard_image(db: State<'_, Db>, id: i64) -> AppResult<String> {
    let (_, _, image) = get(&db, id)?;
    let path = image.ok_or(AppError::NotFound)?;
    let bytes = tauri::async_runtime::spawn_blocking(move || std::fs::read(path))
        .await
        .map_err(|e| AppError::Invalid(e.to_string()))??;
    Ok(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_is_first_line_capped() {
        assert_eq!(preview("  hello\nworld"), "hello");
        let long = "x".repeat(100);
        assert_eq!(preview(&long).chars().count(), 81);
    }

    #[test]
    fn classifies_links_only_when_unambiguous() {
        assert_eq!(classify("https://example.com/a?b=1"), Kind::Url);
        assert_eq!(classify("  http://x.io  "), Kind::Url);
        assert_eq!(classify("see https://example.com"), Kind::Text);
        assert_eq!(classify("https://"), Kind::Text);
        assert_eq!(classify("ftp://example.com"), Kind::Text);
    }

    #[test]
    fn dedupes_trims_unpinned_and_searches() {
        let db = crate::db::memory();
        for i in 0..5 {
            let t = format!("item {i}");
            record(&db, Kind::Text, &t, &hash_of(Kind::Text, t.as_bytes()), None).unwrap();
        }
        // Copying the same text again moves it up instead of duplicating.
        record(&db, Kind::Text, "item 0", &hash_of(Kind::Text, b"item 0"), None).unwrap();
        assert_eq!(list(&db, "").unwrap().len(), 5);

        let first = list(&db, "item 1").unwrap()[0].id;
        db.conn().execute("UPDATE clipboard_items SET pinned = 1 WHERE id = ?1", [first]).unwrap();
        trim(&db, 2).unwrap();
        let left = list(&db, "").unwrap();
        assert_eq!(left.len(), 3, "2 newest unpinned + 1 pinned");
        assert!(left[0].pinned);

        // LIKE wildcards in the query are literal.
        assert!(list(&db, "%").unwrap().is_empty());
    }
}
