//! Universal file shelf (Windows).
//!
//! Stores file *references* (absolute paths) in `keby.db`'s `shelf_items` table.
//! Any file or folder is accepted; originals are never moved, modified, or deleted
//! when removing an item or clearing the shelf.

use std::{
    collections::{HashMap, HashSet},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

use rusqlite::params;
use slint::{Image, ModelRc, VecModel};

use crate::{
    db::Db,
    dropzone::DropZone,
    settings::{Language, Settings},
    shell,
    strings::{t, tv},
    DropView, RailTab, ShelfRow, ShelfView,
};

pub const TAB_SHELF: i32 = 2;

/// Requested thumbnail dimension (2× the 68 px tile box for crisp HiDPI rendering).
const THUMB_PX: i32 = 136;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShelfItem {
    pub id: i64,
    pub path: String,
    pub name: String,
    pub size: Option<u64>,
    pub is_dir: bool,
    pub added_at: i64,
    /// False when the original was moved or deleted outside Keby.
    pub exists: bool,
}

#[derive(Clone)]
pub enum ThumbState {
    Loading,
    Ready(Image),
    Failed,
}

#[derive(Default)]
pub struct ShelfState {
    pub items: Vec<ShelfItem>,
    pub thumbs: HashMap<String, ThumbState>,
    pub error: String,
    pub drop_zone: DropZone,
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Add absolute paths to the shelf. Re-dropping an existing path refreshes its timestamp
/// and moves it to the front instead of duplicating.
pub fn add(db: &Db, paths: &[String]) -> Result<usize, String> {
    let conn = db.conn();
    let mut added = 0usize;
    let ts = now_secs();
    for p in paths {
        let path = Path::new(p);
        if !path.is_absolute() {
            return Err(format!("not an absolute path: {p}"));
        }
        let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| p.clone());
        let is_dir = meta.is_dir();
        let size = (!is_dir).then(|| meta.len() as i64);
        added += conn
            .execute(
                "INSERT INTO shelf_items (path, name, size, is_dir, added_at) VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(path) DO UPDATE SET name = excluded.name, size = excluded.size, is_dir = excluded.is_dir, added_at = excluded.added_at",
                params![p, name, size, is_dir, ts],
            )
            .map_err(|e| e.to_string())?;
    }
    Ok(added)
}

/// List shelf items, newest first.
pub fn list(db: &Db) -> Result<Vec<ShelfItem>, String> {
    let conn = db.conn();
    let mut stmt = conn
        .prepare("SELECT id, path, name, size, is_dir, added_at FROM shelf_items ORDER BY added_at DESC, id DESC")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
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
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

pub fn path_of(db: &Db, id: i64) -> Result<String, String> {
    db.conn()
        .query_row("SELECT path FROM shelf_items WHERE id = ?1", [id], |r| r.get(0))
        .map_err(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => "item not found".into(),
            e => e.to_string(),
        })
}

/// Deletes the shelf reference only; the original file is never touched.
pub fn remove(db: &Db, id: i64) -> Result<(), String> {
    db.conn()
        .execute("DELETE FROM shelf_items WHERE id = ?1", [id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Clears all shelf references; original files are never touched.
pub fn clear(db: &Db) -> Result<(), String> {
    db.conn()
        .execute("DELETE FROM shelf_items", [])
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Opens Explorer with the shelf item selected. Never executes the file.
pub fn reveal(db: &Db, id: i64) -> Result<(), String> {
    let path = path_of(db, id)?;
    shell::reveal_in_explorer(&path)
}

/// Starts an OLE drag-out of a shelf item (COPY/LINK only, never MOVE).
/// Must run on the UI thread while the left mouse button is held.
pub fn drag_out(hwnd: isize, db: &Db, id: i64) -> Result<(), String> {
    let path = path_of(db, id)?;
    shell::drag_out_files(hwnd, &[path])
}

/// Prunes stale cache entries and returns paths that need background thumbnail rendering,
/// marking them as `ThumbState::Loading` so duplicate worker jobs are not spawned.
pub fn collect_missing_thumbs(state: &mut ShelfState) -> Vec<String> {
    let keep: HashSet<String> = state.items.iter().map(|i| i.path.clone()).collect();
    state.thumbs.retain(|k, _| keep.contains(k));
    let mut missing = Vec::new();
    for item in &state.items {
        if item.exists && !state.thumbs.contains_key(&item.path) {
            state.thumbs.insert(item.path.clone(), ThumbState::Loading);
            missing.push(item.path.clone());
        }
    }
    missing
}

/// Renders thumbnails for `paths` on a background thread and invokes `on_ready` on the
/// Slint UI event loop for each finished thumbnail.
pub fn load_thumbs_async(
    paths: Vec<String>,
    on_ready: impl Fn(String, Option<(u32, u32, Vec<u8>)>) + Send + Sync + 'static,
) {
    if paths.is_empty() {
        return;
    }
    let on_ready = std::sync::Arc::new(on_ready);
    std::thread::Builder::new()
        .name("keby-shelf-thumbs".into())
        .spawn(move || {
            for path in paths {
                let res = shell::file_thumbnail_rgba(&path, THUMB_PX).ok();
                let cb = on_ready.clone();
                let p = path.clone();
                if slint::invoke_from_event_loop(move || cb(p, res)).is_err() {
                    break;
                }
            }
        })
        .ok();
}

/// Stores a rendered thumbnail (or marks it failed) in `state.thumbs`. Call on the UI thread.
pub fn apply_thumb(state: &mut ShelfState, path: &str, rgba: Option<(u32, u32, Vec<u8>)>) {
    if !state.thumbs.contains_key(path) {
        return; // item was removed while thumbnail was rendering
    }
    let next = match rgba.and_then(|(w, h, buf)| shell::rgba_to_image(w, h, &buf)) {
        Some(img) => ThumbState::Ready(img),
        None => ThumbState::Failed,
    };
    state.thumbs.insert(path.to_string(), next);
}

/// Toast text shown in the compact pill after dropping files onto the shelf.
pub fn drop_toast(lang: Language, paths: &[String]) -> Option<String> {
    match paths.len() {
        0 => None,
        1 => {
            let name = Path::new(&paths[0])
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| paths[0].clone());
            Some(tv(lang, "toast.shelfOne", &[("name", &name)]))
        }
        n => Some(tv(lang, "toast.shelfMany", &[("n", &n.to_string())])),
    }
}

/// Rail tab definition for the Shelf view (`TAB_SHELF = 2`).
pub fn rail_tab(lang: Language) -> RailTab {
    RailTab {
        id: TAB_SHELF,
        label: t(lang, "island.tab.shelf").into(),
        icon: "M4 8h16v10a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V8zM3 8l2-4h14l2 4M9 13h6".into(),
    }
}

/// Builds the Slint `ShelfView` model from current settings and shelf state.
pub fn view(s: &Settings, state: &ShelfState) -> ShelfView {
    let lang = s.language;
    let count = state.items.len();
    let count_key = if count == 1 { "shelf.count.one" } else { "shelf.count.other" };
    let rows: Vec<ShelfRow> = state
        .items
        .iter()
        .map(|item| {
            let (has_thumb, thumb_failed, thumb) = match state.thumbs.get(&item.path) {
                Some(ThumbState::Ready(img)) => (true, false, img.clone()),
                Some(ThumbState::Failed) => (false, true, Image::default()),
                _ => (false, false, Image::default()),
            };
            ShelfRow {
                id: item.id as i32,
                name: item.name.as_str().into(),
                path: item.path.as_str().into(),
                size_text: shell::format_size(item.size, item.is_dir).into(),
                ext: shell::file_ext(&item.name, item.is_dir).into(),
                is_dir: item.is_dir,
                exists: item.exists,
                has_thumb,
                thumb_failed,
                thumb,
            }
        })
        .collect();

    ShelfView {
        count_label: tv(lang, count_key, &[("n", &count.to_string())]).into(),
        empty: state.items.is_empty(),
        error: state.error.as_str().into(),
        items: ModelRc::new(VecModel::from(rows)),
        l_clear_all: t(lang, "shelf.clearAll").into(),
        l_empty: t(lang, "shelf.empty").into(),
        l_reveal: t(lang, "shelf.reveal").into(),
        l_remove: t(lang, "shelf.remove").into(),
    }
}

/// Builds the Slint `DropView` model for `IslandMode::Drop`.
pub fn drop_view(s: &Settings, zone: DropZone) -> DropView {
    let lang = s.language;
    let fmt = format!("{:?}", s.convert_target).to_ascii_uppercase();
    DropView {
        convert_enabled: s.convert_enabled,
        convert_active: s.convert_enabled && zone == DropZone::Convert,
        title: t(lang, "island.drop.title").into(),
        hint: t(lang, "island.drop.hint").into(),
        shelf_title: t(lang, "island.drop.shelfTitle").into(),
        shelf_hint: t(lang, "island.drop.hint").into(),
        convert_title: tv(lang, "island.drop.convertTitle", &[("f", &fmt)]).into(),
        convert_hint: t(lang, "island.drop.convertHint").into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{ConvertTarget, Language::{En, Id}};

    #[test]
    fn add_dedupes_and_remove_keeps_original_file() {
        let db = crate::db::memory();
        let dir = std::env::temp_dir().join(format!("keby-native-shelf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("note.weird-ext");
        std::fs::write(&file, b"hello").unwrap();
        let p = file.to_string_lossy().into_owned();

        add(&db, &[p.clone(), p.clone()]).unwrap();
        let items = list(&db).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "note.weird-ext");
        assert_eq!(items[0].size, Some(5));
        assert!(!items[0].is_dir);
        assert!(items[0].exists);

        remove(&db, items[0].id).unwrap();
        assert!(list(&db).unwrap().is_empty());
        assert!(file.exists(), "original file must survive shelf removal");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn clear_keeps_original_files_and_supports_folders() {
        let db = crate::db::memory();
        let dir = std::env::temp_dir().join(format!("keby-native-shelf-clear-{}", std::process::id()));
        let sub = dir.join("my-folder");
        std::fs::create_dir_all(&sub).unwrap();
        let f1 = dir.join("one.txt");
        let f2 = dir.join("two.bin");
        std::fs::write(&f1, b"1").unwrap();
        std::fs::write(&f2, b"22").unwrap();

        add(
            &db,
            &[
                f1.to_string_lossy().into_owned(),
                f2.to_string_lossy().into_owned(),
                sub.to_string_lossy().into_owned(),
            ],
        )
        .unwrap();
        let items = list(&db).unwrap();
        assert_eq!(items.len(), 3);
        let folder = items.iter().find(|i| i.name == "my-folder").unwrap();
        assert!(folder.is_dir);
        assert_eq!(folder.size, None);

        clear(&db).unwrap();
        assert!(list(&db).unwrap().is_empty());
        assert!(f1.exists() && f2.exists() && sub.exists(), "clear must never touch originals");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn rejects_relative_and_missing_paths() {
        let db = crate::db::memory();
        assert!(add(&db, &["relative.txt".into()]).is_err());
        assert!(add(&db, &[r"C:\definitely\missing\file.bin".into()]).is_err());
    }

    #[test]
    fn marks_externally_deleted_file_as_not_existing() {
        let db = crate::db::memory();
        let dir = std::env::temp_dir().join(format!("keby-native-shelf-miss-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("temp.txt");
        std::fs::write(&f, b"hi").unwrap();
        add(&db, &[f.to_string_lossy().into_owned()]).unwrap();
        std::fs::remove_file(&f).unwrap();

        let items = list(&db).unwrap();
        assert_eq!(items.len(), 1);
        assert!(!items[0].exists);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn drop_toast_and_views_support_en_and_id() {
        assert_eq!(drop_toast(En, &[]), None);
        assert_eq!(
            drop_toast(En, &[r"C:\tmp\photo.png".into()]).as_deref(),
            Some("Added to shelf · photo.png")
        );
        assert_eq!(
            drop_toast(Id, &[r"C:\tmp\photo.png".into()]).as_deref(),
            Some("Masuk shelf · photo.png")
        );
        assert_eq!(
            drop_toast(En, &[r"C:\a.txt".into(), r"C:\b.txt".into()]).as_deref(),
            Some("2 files added to shelf")
        );
        assert_eq!(
            drop_toast(Id, &[r"C:\a.txt".into(), r"C:\b.txt".into()]).as_deref(),
            Some("2 file masuk shelf")
        );

        let mut s = Settings::default();
        s.convert_enabled = true;
        s.convert_target = ConvertTarget::Pdf;
        let dv_en = drop_view(&s, DropZone::Convert);
        assert!(dv_en.convert_enabled && dv_en.convert_active);
        assert_eq!(dv_en.convert_title.as_str(), "Convert to PDF");

        s.language = Id;
        let dv_id = drop_view(&s, DropZone::Shelf);
        assert!(dv_id.convert_enabled && !dv_id.convert_active);
        assert_eq!(dv_id.convert_title.as_str(), "Ubah jadi PDF");
        assert_eq!(dv_id.shelf_title.as_str(), "Masuk shelf");

        let sv = view(&s, &ShelfState::default());
        assert!(sv.empty);
        assert_eq!(sv.count_label.as_str(), "Shelf · 0 item");
    }
}
