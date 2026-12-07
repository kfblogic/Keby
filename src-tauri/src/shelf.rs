//! Universal file shelf. Stores *references* (paths) only: any file type is
//! accepted, nothing is copied, and removing an item never touches the file.

use std::{
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

use base64::Engine;
use rusqlite::params;
use serde::Serialize;
use tauri::State;

use crate::{
    db::Db,
    error::{AppError, AppResult},
};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShelfItem {
    pub id: i64,
    pub path: String,
    pub name: String,
    pub size: Option<u64>,
    pub is_dir: bool,
    pub added_at: i64,
    /// False when the original was moved/deleted outside the app.
    pub exists: bool,
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

pub fn add(db: &Db, paths: &[String]) -> AppResult<usize> {
    let conn = db.conn();
    let mut added = 0;
    for p in paths {
        let path = Path::new(p);
        if !path.is_absolute() {
            return Err(AppError::Invalid(format!("not an absolute path: {p}")));
        }
        let meta = std::fs::metadata(path)?; // also proves it exists
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.clone());
        // Re-dropping a file moves it to the top instead of duplicating.
        added += conn.execute(
            "INSERT INTO shelf_items (path, name, size, is_dir, added_at) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(path) DO UPDATE SET added_at = excluded.added_at, size = excluded.size",
            params![p, name, (!meta.is_dir()).then(|| meta.len() as i64), meta.is_dir(), now()],
        )?;
    }
    Ok(added)
}

pub fn list(db: &Db) -> AppResult<Vec<ShelfItem>> {
    let conn = db.conn();
    let mut stmt = conn.prepare(
        "SELECT id, path, name, size, is_dir, added_at FROM shelf_items ORDER BY added_at DESC, id DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        let path: String = r.get(1)?;
        Ok(ShelfItem {
            id: r.get(0)?,
            exists: Path::new(&path).exists(),
            path,
            name: r.get(2)?,
            size: r.get::<_, Option<i64>>(3)?.map(|s| s as u64),
            is_dir: r.get(4)?,
            added_at: r.get(5)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn path_of(db: &Db, id: i64) -> AppResult<String> {
    db.conn()
        .query_row("SELECT path FROM shelf_items WHERE id = ?1", [id], |r| r.get(0))
        .map_err(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => AppError::NotFound,
            e => e.into(),
        })
}

/// Deletes the shelf *reference* only.
pub fn remove(db: &Db, id: i64) -> AppResult<()> {
    db.conn().execute("DELETE FROM shelf_items WHERE id = ?1", [id])?;
    Ok(())
}

pub fn clear(db: &Db) -> AppResult<()> {
    db.conn().execute("DELETE FROM shelf_items", [])?;
    Ok(())
}

#[tauri::command]
pub fn shelf_add(db: State<Db>, paths: Vec<String>) -> AppResult<Vec<ShelfItem>> {
    add(&db, &paths)?;
    list(&db)
}

#[tauri::command]
pub fn shelf_list(db: State<Db>) -> AppResult<Vec<ShelfItem>> {
    list(&db)
}

#[tauri::command]
pub fn shelf_remove(db: State<Db>, id: i64) -> AppResult<Vec<ShelfItem>> {
    remove(&db, id)?;
    list(&db)
}

#[tauri::command]
pub fn shelf_clear(db: State<Db>) -> AppResult<Vec<ShelfItem>> {
    clear(&db)?;
    list(&db)
}

/// Opens Explorer with the file selected. The file itself is not opened.
#[tauri::command]
pub fn shelf_reveal(db: State<Db>, id: i64) -> AppResult<()> {
    let path = path_of(&db, id)?;
    use std::os::windows::process::CommandExt;
    // explorer.exe has its own parser: the path must be quoted inside the /select, arg.
    std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{path}\"")).spawn()?;
    Ok(())
}

/// PNG thumbnail as a data URL, rendered by the Windows Shell off the UI thread.
#[tauri::command]
pub async fn shelf_thumbnail(db: State<'_, Db>, id: i64, size: i32) -> AppResult<String> {
    let path = path_of(&db, id)?;
    let size = size.clamp(16, 256);
    let png = tauri::async_runtime::spawn_blocking(move || {
        let pdf = path.to_ascii_lowercase().ends_with(".pdf");
        // PDFs: Windows' PDF renderer first, the Shell thumbnail/icon if that fails.
        pdf.then(|| crate::shell::pdf_thumbnail_png(&path, size as u32).ok())
            .flatten()
            .map_or_else(|| crate::shell::thumbnail_png(&path, size), Ok)
    })
        .await
        .map_err(|e| AppError::Invalid(e.to_string()))??;
    Ok(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png)))
}

/// Drag shelf items out to another app (sync command = runs on the UI thread).
#[tauri::command]
pub fn shelf_drag_out(app: tauri::AppHandle, db: State<Db>, ids: Vec<i64>) -> AppResult<()> {
    let paths = ids.iter().map(|id| path_of(&db, *id)).collect::<AppResult<Vec<_>>>()?;
    let hwnd = crate::island::window(&app)?.hwnd()?.0 as isize;
    crate::shell::drag_out(hwnd, &paths)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_dedupes_and_remove_keeps_original_file() {
        let db = crate::db::memory();
        let dir = std::env::temp_dir().join("keby-shelf-test");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.weird-ext");
        std::fs::write(&file, b"x").unwrap();
        let p = file.to_string_lossy().into_owned();

        add(&db, &[p.clone(), p.clone()]).unwrap();
        let items = list(&db).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "a.weird-ext");
        assert_eq!(items[0].size, Some(1));

        remove(&db, items[0].id).unwrap();
        assert!(list(&db).unwrap().is_empty());
        assert!(file.exists(), "original must survive shelf removal");
    }

    #[test]
    fn rejects_relative_and_missing_paths() {
        let db = crate::db::memory();
        assert!(add(&db, &["relative.txt".into()]).is_err());
        assert!(add(&db, &["C:\\definitely\\missing\\x.bin".into()]).is_err());
    }
}
