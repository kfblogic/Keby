//! Converts files dropped on the notch: images between formats (Windows
//! Imaging Component), each image -> its own PDF (written here, one JPEG page),
//! PDF -> PNG/JPG/BMP/TIFF (Windows.Data.Pdf + WIC, one image per page), and
//! Word documents -> PDF (Microsoft Word, else LibreOffice).
//!
//! Results wait in a private temp folder (`pending_root()`) until the user
//! saves them next to the original under a fresh name, drags them out, reveals
//! them, or discards them. Originals are never touched.

use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
};

use slint::{ModelRc, SharedString, VecModel};

use crate::{
    settings::{ConvertTarget, Language, Settings},
    shell,
    strings::{t, tv},
    ConvertRow, ConvertSettingsView, ConvertView, RailTab,
};

pub const TAB_CONVERT: i32 = 7;

/// Rail and Settings sidebar icon (24x24 viewBox, matches `shelf.slint` drop zone).
pub const RAIL_ICON: &str =
    "M4 12a8 8 0 0 1 13.7-5.6L20 9M20 4v5h-5M20 12a8 8 0 0 1-13.7 5.6L4 15M4 20v-5h5";

/// Target formats in UI display order (matches `src/convert/Convert.tsx`).
pub const TARGETS: [ConvertTarget; 5] = [
    ConvertTarget::Jpg,
    ConvertTarget::Png,
    ConvertTarget::Bmp,
    ConvertTarget::Tiff,
    ConvertTarget::Pdf,
];

/// How long the island peeks open after a convert drop or batch completion.
pub const PEEK_MS: u64 = 6000;

const IMAGES: &[&str] = &[
    "png", "jpg", "jpeg", "bmp", "gif", "tif", "tiff", "heic", "heif", "webp", "ico", "jxr", "avif",
];
const DOCUMENTS: &[&str] = &["doc", "docx", "rtf", "odt"];

pub fn target_ext(target: ConvertTarget) -> &'static str {
    match target {
        ConvertTarget::Png => "png",
        ConvertTarget::Jpg => "jpg",
        ConvertTarget::Bmp => "bmp",
        ConvertTarget::Tiff => "tiff",
        ConvertTarget::Pdf => "pdf",
    }
}

pub fn target_label(target: ConvertTarget) -> &'static str {
    match target {
        ConvertTarget::Png => "PNG",
        ConvertTarget::Jpg => "JPG",
        ConvertTarget::Bmp => "BMP",
        ConvertTarget::Tiff => "TIFF",
        ConvertTarget::Pdf => "PDF",
    }
}

/// Extensions that already represent this target format.
pub fn target_same(target: ConvertTarget, ext: &str) -> bool {
    match target {
        ConvertTarget::Jpg => matches!(ext, "jpg" | "jpeg"),
        ConvertTarget::Tiff => matches!(ext, "tif" | "tiff"),
        t => target_ext(t) == ext,
    }
}

pub fn target_index(target: ConvertTarget) -> i32 {
    TARGETS.iter().position(|t| *t == target).unwrap_or(0) as i32
}

pub fn target_from_index(idx: i32) -> ConvertTarget {
    TARGETS.get(idx.max(0) as usize).copied().unwrap_or(ConvertTarget::Jpg)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub source: String,
    pub output: Option<String>,
    /// Additional outputs when one source produces multiple files (e.g. multi-page PDF).
    pub extra_outputs: Vec<String>,
    pub error: Option<String>,
}

#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Progress {
    pub index: usize,
    pub progress: Option<f32>,
}

/// Lifecycle state for a single item in the Convert tab.
#[derive(Debug, Clone, PartialEq)]
pub enum ItemStatus {
    /// `Some(0.0..=1.0)` or `None` for indeterminate (Word/LibreOffice).
    Converting(Option<f32>),
    /// Waiting in `pending_root()` until saved or discarded.
    Pending(String),
    /// Saved next to the original at this path.
    Saved(String),
    /// Conversion or save error.
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct ConvertItem {
    pub id: i32,
    pub source: String,
    pub status: ItemStatus,
}

/// Messages posted from background conversion threads back to the Slint UI event loop.
#[derive(Debug, Clone)]
pub enum ConvertMsg {
    Progress { id: i32, progress: Option<f32> },
    ItemDone { id: i32, outcome: Outcome },
    BatchDone { ready_names: Vec<String>, first_error: Option<String> },
}

#[derive(Default)]
pub struct ConvertState {
    next_id: i32,
    pub items: Vec<ConvertItem>,
    pub active_jobs: usize,
}

impl ConvertState {
    /// Adds a batch of dropped paths at the top of the list (newest first) in `Converting` state.
    /// Returns `(id, source_path)` pairs for the background worker.
    pub fn enqueue(&mut self, paths: &[String]) -> Vec<(i32, String)> {
        if paths.is_empty() {
            return Vec::new();
        }
        self.active_jobs += 1;
        let mut batch = Vec::with_capacity(paths.len());
        let mut new_items = Vec::with_capacity(paths.len());
        for p in paths {
            self.next_id = self.next_id.wrapping_add(1);
            let id = self.next_id;
            batch.push((id, p.clone()));
            new_items.push(ConvertItem {
                id,
                source: p.clone(),
                status: ItemStatus::Converting(Some(0.0)),
            });
        }
        new_items.append(&mut self.items);
        self.items = new_items;
        batch
    }

    pub fn is_busy(&self) -> bool {
        self.active_jobs > 0
    }

    pub fn pending_count(&self) -> usize {
        self.items
            .iter()
            .filter(|it| matches!(it.status, ItemStatus::Pending(_)))
            .count()
    }

    pub fn apply_progress(&mut self, id: i32, progress: Option<f32>) {
        if let Some(it) = self.items.iter_mut().find(|x| x.id == id) {
            if matches!(it.status, ItemStatus::Converting(_)) {
                it.status = ItemStatus::Converting(progress);
            }
        }
    }

    pub fn apply_outcome(&mut self, id: i32, outcome: Outcome) {
        if let Some(pos) = self.items.iter().position(|x| x.id == id) {
            let source = self.items[pos].source.clone();
            self.items[pos].status = match (outcome.output, outcome.error) {
                (Some(out), _) => ItemStatus::Pending(out),
                (None, Some(err)) => ItemStatus::Failed(err),
                (None, None) => ItemStatus::Failed("conversion failed".into()),
            };
            if !outcome.extra_outputs.is_empty() {
                let mut extras = Vec::with_capacity(outcome.extra_outputs.len());
                for out in outcome.extra_outputs {
                    self.next_id = self.next_id.wrapping_add(1);
                    extras.push(ConvertItem {
                        id: self.next_id,
                        source: source.clone(),
                        status: ItemStatus::Pending(out),
                    });
                }
                self.items.splice(pos + 1..pos + 1, extras);
            }
        }
    }

    pub fn finish_job(&mut self) {
        self.active_jobs = self.active_jobs.saturating_sub(1);
    }

    /// Saves a pending item next to its original; returns the saved path on success.
    pub fn save_item(&mut self, id: i32, lang: Language) -> Result<String, String> {
        let Some(it) = self.items.iter_mut().find(|x| x.id == id) else {
            return Err(t(lang, "convert.errGone").into());
        };
        let ItemStatus::Pending(pending) = &it.status else {
            return Err(t(lang, "convert.errGone").into());
        };
        match save(pending, &it.source, lang) {
            Ok(dest) => {
                let dest_str = dest.to_string_lossy().into_owned();
                it.status = ItemStatus::Saved(dest_str.clone());
                Ok(dest_str)
            }
            Err(e) => {
                it.status = ItemStatus::Failed(e.clone());
                Err(e)
            }
        }
    }

    /// Saves every pending item; returns all successfully saved paths.
    pub fn save_all(&mut self, lang: Language) -> Vec<String> {
        let ids: Vec<i32> = self
            .items
            .iter()
            .filter(|it| matches!(it.status, ItemStatus::Pending(_)))
            .map(|it| it.id)
            .collect();
        let mut saved = Vec::new();
        for id in ids {
            if let Ok(path) = self.save_item(id, lang) {
                saved.push(path);
            }
        }
        saved
    }

    /// Discards a pending file (if any) and removes the row from the list.
    /// Saved files stay on disk; only the row is dismissed.
    pub fn remove_item(&mut self, id: i32, lang: Language) {
        if let Some(pos) = self.items.iter().position(|x| x.id == id) {
            let removed = self.items.remove(pos);
            if let ItemStatus::Pending(p) = removed.status {
                let _ = discard(&p, lang);
            }
        }
    }

    /// Discards all pending files and clears the non-converting rows.
    pub fn clear(&mut self, lang: Language) {
        let mut keep = Vec::new();
        for it in self.items.drain(..) {
            match it.status {
                ItemStatus::Converting(_) => keep.push(it),
                ItemStatus::Pending(p) => {
                    let _ = discard(&p, lang);
                }
                ItemStatus::Saved(_) | ItemStatus::Failed(_) => {}
            }
        }
        self.items = keep;
    }

    /// Returns the on-disk path for a pending or saved item (for reveal or drag-out).
    pub fn path_for_action(&self, id: i32) -> Option<String> {
        self.items.iter().find(|x| x.id == id).and_then(|it| match &it.status {
            ItemStatus::Pending(p) | ItemStatus::Saved(p) => Some(p.clone()),
            _ => None,
        })
    }
}

fn file_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string())
}

fn ext_of(p: &Path) -> String {
    p.extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

/// `dir/stem.ext`, or `dir/stem (2).ext` ... if taken: never overwrites.
fn free_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let first = dir.join(format!("{stem}.{ext}"));
    if !first.exists() {
        return first;
    }
    (2..)
        .map(|n| dir.join(format!("{stem} ({n}).{ext}")))
        .find(|p| !p.exists())
        .unwrap()
}

/// Converted files wait here until saved or deleted from the notch.
pub fn pending_root() -> PathBuf {
    std::env::temp_dir().join("keby-convert-pending")
}

/// Leftovers from a previous run (the notch forgot them): delete at startup.
pub fn clear_pending() {
    let _ = std::fs::remove_dir_all(pending_root());
}

static NEXT: AtomicU64 = AtomicU64::new(0);

/// `stem.ext` in a fresh private folder of the pending area, so names never collide.
fn output_for(src: &Path, target: ConvertTarget) -> Result<PathBuf, String> {
    let stem = src
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("converted");
    output_for_stem(stem, target)
}

fn output_for_stem(stem: &str, target: ConvertTarget) -> Result<PathBuf, String> {
    let dir = pending_root().join(format!(
        "{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.join(format!("{stem}.{}", target_ext(target))))
}

/// Output path for a rendered PDF page: `<stem>.<ext>` for 1-page PDFs, `<stem> (pN).<ext>` for multi-page.
fn output_for_page(
    src: &Path,
    target: ConvertTarget,
    page_index: usize,
    page_count: usize,
) -> Result<PathBuf, String> {
    if page_count <= 1 {
        return output_for(src, target);
    }
    let stem = src
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("converted");
    output_for_stem(&format!("{stem} (p{})", page_index + 1), target)
}

/// Verifies `p` is an existing regular file strictly inside `pending_root()`.
fn pending_file(p: &str, lang: Language) -> Result<PathBuf, String> {
    let gone = || t(lang, "convert.errGone").to_string();
    let file = std::fs::canonicalize(p).map_err(|_| gone())?;
    let root = std::fs::canonicalize(pending_root()).map_err(|_| gone())?;
    if !file.starts_with(&root) || !file.is_file() {
        return Err(gone());
    }
    Ok(file)
}

fn drop_pending(file: &Path) -> Result<(), String> {
    std::fs::remove_file(file).map_err(|e| e.to_string())?;
    if let Some(dir) = file.parent() {
        let _ = std::fs::remove_dir(dir); // only succeeds when empty
    }
    Ok(())
}

/// Moves a pending result next to `source` under a free name; returns where it went.
pub fn save(pending: &str, source: &str, lang: Language) -> Result<PathBuf, String> {
    let file = pending_file(pending, lang)?;
    let dir = Path::new(source)
        .parent()
        .filter(|d| d.is_dir())
        .ok_or_else(|| t(lang, "convert.errDirGone").to_string())?;
    let stem = file
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("converted");
    let ext = ext_of(&file);
    let bytes = std::fs::read(&file).map_err(|e| e.to_string())?;
    // Copy + create_new instead of rename: rename could replace a file that appeared meanwhile.
    let dest = write_new(&free_path(dir, stem, &ext), &bytes)?;
    drop_pending(&file)?;
    Ok(dest)
}

/// Deletes a pending result without saving it. Rejects any path outside `pending_root()`.
pub fn discard(pending: &str, lang: Language) -> Result<(), String> {
    drop_pending(&pending_file(pending, lang)?)
}

/// Reveals a pending or saved converted file in Explorer (never executes it).
pub fn reveal(path: &str) -> Result<(), String> {
    shell::reveal_in_explorer(path)
}

/// Starts an OLE drag-out of a pending or saved converted file (COPY/LINK only).
pub fn drag_out(hwnd: isize, path: &str) -> Result<(), String> {
    shell::drag_out_files(hwnd, &[path.to_string()])
}

/// Converts a single path to `target`, reporting progress via `report`.
pub fn convert_one(
    source: &str,
    target: ConvertTarget,
    lang: Language,
    report: &dyn Fn(Option<f32>),
) -> Outcome {
    let path = Path::new(source);
    let ext = ext_of(path);
    let fail = |e: String| Outcome {
        source: source.to_string(),
        output: None,
        extra_outputs: Vec::new(),
        error: Some(e),
    };
    let res = if !path.is_absolute() || !path.is_file() {
        fail(t(lang, "convert.errNotFile").into())
    } else if target_same(target, &ext) {
        fail(tv(lang, "convert.errSame", &[("f", target_label(target))]))
    } else if IMAGES.contains(&ext.as_str()) {
        done(source, image_to(path, target, lang, &|f| report(Some(f))))
    } else if ext == "pdf" {
        done_many(source, pdf_to_images(path, target, lang, &|f| report(Some(f))))
    } else if DOCUMENTS.contains(&ext.as_str()) && target == ConvertTarget::Pdf {
        report(None); // Word / LibreOffice don't report percentage progress
        done(source, document_to_pdf(path, lang))
    } else if DOCUMENTS.contains(&ext.as_str()) {
        fail(t(lang, "convert.errDocPdfOnly").into())
    } else {
        fail(t(lang, "convert.errUnsupported").into())
    };
    report(Some(1.0));
    res
}

/// Converts every path in `paths` to `target`, one `Outcome` per file.
#[cfg(test)]
pub fn convert(
    paths: &[String],
    target: ConvertTarget,
    lang: Language,
    report: &dyn Fn(Progress),
) -> Vec<Outcome> {
    let mut out = Vec::with_capacity(paths.len());
    for (i, p) in paths.iter().enumerate() {
        out.push(convert_one(p, target, lang, &|progress| {
            report(Progress { index: i, progress });
        }));
    }
    out
}

/// Spawns a background thread to convert `batch` (`(item_id, source_path)`), posting
/// `ConvertMsg` updates onto the Slint UI event loop via `slint::invoke_from_event_loop`.
pub fn start_async(
    batch: Vec<(i32, String)>,
    target: ConvertTarget,
    lang: Language,
    on_msg: impl Fn(ConvertMsg) + Send + Sync + 'static,
) {
    if batch.is_empty() {
        return;
    }
    let on_msg = Arc::new(on_msg);
    std::thread::Builder::new()
        .name("keby-convert".into())
        .spawn(move || {
            let mut ready_names = Vec::new();
            let mut first_error = None;
            for (id, source) in batch {
                let cb_prog = on_msg.clone();
                let outcome = convert_one(&source, target, lang, &|progress| {
                    let cb = cb_prog.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        cb(ConvertMsg::Progress { id, progress });
                    });
                });
                if let Some(ref out) = outcome.output {
                    ready_names.push(file_name(out));
                    for extra in &outcome.extra_outputs {
                        ready_names.push(file_name(extra));
                    }
                } else if first_error.is_none() {
                    first_error = outcome.error.clone();
                }
                let cb_done = on_msg.clone();
                if slint::invoke_from_event_loop(move || {
                    cb_done(ConvertMsg::ItemDone { id, outcome });
                })
                .is_err()
                {
                    return;
                }
            }
            let cb_fin = on_msg.clone();
            let _ = slint::invoke_from_event_loop(move || {
                cb_fin(ConvertMsg::BatchDone {
                    ready_names,
                    first_error,
                });
            });
        })
        .ok();
}

/// Toast text shown in the compact pill when conversion starts.
pub fn start_toast(lang: Language, count: usize) -> String {
    tv(lang, "toast.converting", &[("n", &count.to_string())])
}

/// Toast text shown in the compact pill when a conversion batch finishes.
pub fn done_toast(lang: Language, ready_names: &[String], first_error: Option<&str>) -> String {
    match ready_names.len() {
        0 => tv(lang, "toast.convertFailed", &[("reason", first_error.unwrap_or(""))]),
        1 => tv(lang, "toast.convertedOne", &[("name", &ready_names[0])]),
        n => tv(lang, "toast.convertedMany", &[("n", &n.to_string())]),
    }
}

/// Rail tab definition for the Convert view (`TAB_CONVERT = 7`).
pub fn rail_tab(lang: Language) -> RailTab {
    RailTab {
        id: TAB_CONVERT,
        label: t(lang, "island.tab.convert").into(),
        icon: RAIL_ICON.into(),
    }
}

/// Builds the Slint `ConvertView` model for the expanded Convert panel.
pub fn view(s: &Settings, state: &ConvertState) -> ConvertView {
    let lang = s.language;
    let waiting = state.pending_count();
    let busy = state.is_busy();
    let fmt = target_label(s.convert_target);
    let rows: Vec<ConvertRow> = state
        .items
        .iter()
        .map(|it| match &it.status {
            ItemStatus::Converting(p) => ConvertRow {
                id: it.id,
                name: file_name(&it.source).into(),
                status: "converting".into(),
                progress: p.unwrap_or(-1.0),
                error: SharedString::new(),
                can_save: false,
                can_drag: false,
                can_reveal: false,
                l_remove: t(lang, "convert.dismiss").into(),
            },
            ItemStatus::Pending(path) => ConvertRow {
                id: it.id,
                name: file_name(path).into(),
                status: "pending".into(),
                progress: 1.0,
                error: SharedString::new(),
                can_save: true,
                can_drag: true,
                can_reveal: true,
                l_remove: t(lang, "convert.delete").into(),
            },
            ItemStatus::Saved(path) => ConvertRow {
                id: it.id,
                name: file_name(path).into(),
                status: "saved".into(),
                progress: 1.0,
                error: SharedString::new(),
                can_save: false,
                can_drag: true,
                can_reveal: true,
                l_remove: t(lang, "convert.dismiss").into(),
            },
            ItemStatus::Failed(err) => ConvertRow {
                id: it.id,
                name: file_name(&it.source).into(),
                status: "error".into(),
                progress: 0.0,
                error: err.as_str().into(),
                can_save: false,
                can_drag: false,
                can_reveal: false,
                l_remove: t(lang, "convert.dismiss").into(),
            },
        })
        .collect();

    let empty_hint = if busy {
        t(lang, "convert.busy").to_string()
    } else if s.convert_enabled {
        tv(lang, "convert.hintOn", &[("f", fmt)])
    } else {
        t(lang, "convert.hintOff").to_string()
    };

    let save_all_label = if waiting > 1 {
        tv(lang, "convert.saveAll", &[("n", &waiting.to_string())])
    } else {
        t(lang, "convert.save").to_string()
    };

    ConvertView {
        enabled: s.convert_enabled,
        target_index: target_index(s.convert_target),
        busy,
        items: ModelRc::new(VecModel::from(rows)),
        waiting_count: waiting as i32,
        l_auto: t(lang, "convert.auto").into(),
        l_busy: t(lang, "convert.busy").into(),
        l_empty_hint: empty_hint.into(),
        l_waiting: t(lang, "convert.waiting").into(),
        l_save: t(lang, "convert.save").into(),
        l_save_all: save_all_label.into(),
        l_saved: t(lang, "convert.saved").into(),
        l_reveal: t(lang, "shelf.reveal").into(),
    }
}

/// Builds the Slint `ConvertSettingsView` model for Settings > Convert (pane id 10).
pub fn settings_view(s: &Settings, state: &ConvertState) -> ConvertSettingsView {
    let lang = s.language;
    let options: Vec<SharedString> = TARGETS.iter().map(|t| target_label(*t).into()).collect();
    ConvertSettingsView {
        enabled: s.convert_enabled,
        target_index: target_index(s.convert_target),
        target_options: ModelRc::new(VecModel::from(options)),
        item_count: state.items.len() as i32,
        pending_count: state.pending_count() as i32,
        l_enable: t(lang, "set.convertEnable").into(),
        l_enable_hint: t(lang, "set.convertEnableHint").into(),
        l_target: t(lang, "convert.target").into(),
        l_target_hint: t(lang, "set.convertTargetHint").into(),
        l_clear_label: t(lang, "set.convertClear").into(),
        l_clear_hint: t(lang, "set.convertClearHint").into(),
        l_clear_btn: t(lang, "set.clear").into(),
        l_how_section: t(lang, "set.howItWorks").into(),
        l_how_title: t(lang, "set.convertHow").into(),
        l_how_hint: t(lang, "set.convertHowHint").into(),
    }
}

fn done(source: &str, r: Result<PathBuf, String>) -> Outcome {
    match r {
        Ok(p) => Outcome {
            source: source.into(),
            output: Some(p.to_string_lossy().into_owned()),
            extra_outputs: Vec::new(),
            error: None,
        },
        Err(e) => Outcome {
            source: source.into(),
            output: None,
            extra_outputs: Vec::new(),
            error: Some(e),
        },
    }
}

fn done_many(source: &str, r: Result<Vec<PathBuf>, String>) -> Outcome {
    match r {
        Ok(paths) => {
            let mut iter = paths.into_iter().map(|p| p.to_string_lossy().into_owned());
            let output = iter.next();
            let extra_outputs = iter.collect();
            Outcome {
                source: source.into(),
                output,
                extra_outputs,
                error: None,
            }
        }
        Err(e) => Outcome {
            source: source.into(),
            output: None,
            extra_outputs: Vec::new(),
            error: Some(e),
        },
    }
}

/// Render scale (2x of 96 DIPs = ~192 DPI) and max side cap to prevent OOM on poster-sized PDFs.
const PDF_RENDER_SCALE: f32 = 2.0;
const PDF_MAX_DIMENSION: u32 = 4096;

fn pdf_render_size(width: f32, height: f32) -> (u32, u32) {
    let w = width.max(1.0) * PDF_RENDER_SCALE;
    let h = height.max(1.0) * PDF_RENDER_SCALE;
    let max_side = w.max(h);
    let scale = if max_side > PDF_MAX_DIMENSION as f32 {
        PDF_MAX_DIMENSION as f32 / max_side
    } else {
        1.0
    };
    (
        (w * scale).round().max(1.0) as u32,
        (h * scale).round().max(1.0) as u32,
    )
}

fn wic_format(target: ConvertTarget) -> Option<wic::Format> {
    match target {
        ConvertTarget::Png => Some(wic::Format::Png),
        ConvertTarget::Jpg => Some(wic::Format::Jpeg),
        ConvertTarget::Bmp => Some(wic::Format::Bmp),
        ConvertTarget::Tiff => Some(wic::Format::Tiff),
        ConvertTarget::Pdf => None,
    }
}

/// Renders every page of a PDF via `Windows.Data.Pdf` and encodes each page with WIC.
fn pdf_to_images(
    src: &Path,
    target: ConvertTarget,
    lang: Language,
    report: &dyn Fn(f32),
) -> Result<Vec<PathBuf>, String> {
    let fmt = wic_format(target).ok_or_else(|| t(lang, "convert.errUnsupported").to_string())?;
    let src_owned = src.to_path_buf();
    let (tx, rx) = std::sync::mpsc::channel::<f32>();
    // WinRT `IAsyncOperation::join()` requires an MTA thread; spawning a fresh
    // thread avoids `E_PENDING` if the caller thread initialized STA for WIC/Shell COM.
    let handle = std::thread::spawn(move || pdf_to_images_mta(&src_owned, target, fmt, lang, tx));
    for p in rx {
        report(p);
    }
    handle
        .join()
        .map_err(|_| t(lang, "convert.errPdfFailed").to_string())?
}

fn pdf_to_images_mta(
    src: &Path,
    target: ConvertTarget,
    fmt: wic::Format,
    lang: Language,
    progress: std::sync::mpsc::Sender<f32>,
) -> Result<Vec<PathBuf>, String> {
    use windows::{
        core::HSTRING,
        Data::Pdf::{PdfDocument, PdfPageRenderOptions},
        Graphics::Imaging::{
            BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, BitmapTransform,
            ColorManagementMode, ExifOrientationMode,
        },
        Storage::{StorageFile, Streams::InMemoryRandomAccessStream},
    };

    let pdf_err = || t(lang, "convert.errPdfFailed").to_string();
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(src.as_os_str()))
        .map_err(|_| pdf_err())?
        .join()
        .map_err(|_| pdf_err())?;
    let doc = PdfDocument::LoadFromFileAsync(&file)
        .map_err(|_| pdf_err())?
        .join()
        .map_err(|_| pdf_err())?;
    let count = doc.PageCount().map_err(|_| pdf_err())?;
    if count == 0 {
        return Err(pdf_err());
    }

    let _ = progress.send(0.05);
    let mut outputs: Vec<PathBuf> = Vec::with_capacity(count as usize);

    let result = (|| -> Result<(), String> {
        for idx in 0..count {
            let page = doc.GetPage(idx).map_err(|_| pdf_err())?;
            let size = page.Size().map_err(|_| pdf_err())?;
            let (dw, dh) = pdf_render_size(size.Width, size.Height);
            let opts = PdfPageRenderOptions::new().map_err(|_| pdf_err())?;
            opts.SetDestinationWidth(dw).map_err(|_| pdf_err())?;
            opts.SetDestinationHeight(dh).map_err(|_| pdf_err())?;

            let stream = InMemoryRandomAccessStream::new().map_err(|_| pdf_err())?;
            page.RenderWithOptionsToStreamAsync(&stream, &opts)
                .map_err(|_| pdf_err())?
                .join()
                .map_err(|_| pdf_err())?;
            stream.Seek(0).map_err(|_| pdf_err())?;

            let decoder = BitmapDecoder::CreateAsync(&stream)
                .map_err(|_| pdf_err())?
                .join()
                .map_err(|_| pdf_err())?;
            let w = decoder.PixelWidth().map_err(|_| pdf_err())?;
            let h = decoder.PixelHeight().map_err(|_| pdf_err())?;
            if w == 0 || h == 0 {
                return Err(pdf_err());
            }
            let transform = BitmapTransform::new().map_err(|_| pdf_err())?;
            let data = decoder
                .GetPixelDataTransformedAsync(
                    BitmapPixelFormat::Bgra8,
                    BitmapAlphaMode::Straight,
                    &transform,
                    ExifOrientationMode::RespectExifOrientation,
                    ColorManagementMode::DoNotColorManage,
                )
                .map_err(|_| pdf_err())?
                .join()
                .map_err(|_| pdf_err())?;
            let bgra = data.DetachPixelData().map_err(|_| pdf_err())?.to_vec();
            if bgra.len() != (w * h * 4) as usize {
                return Err(pdf_err());
            }

            let bytes = wic::encode(fmt, &Image { w, h, bgra })?;
            let out = output_for_page(src, target, idx as usize, count as usize)?;
            write_new(&out, &bytes)?;
            outputs.push(out);

            let _ = progress.send(0.05 + 0.90 * ((idx + 1) as f32 / count as f32));
        }
        Ok(())
    })();

    if let Err(e) = result {
        for p in outputs {
            let _ = drop_pending(&p);
        }
        return Err(e);
    }
    Ok(outputs)
}

fn image_to(
    src: &Path,
    target: ConvertTarget,
    lang: Language,
    report: &dyn Fn(f32),
) -> Result<PathBuf, String> {
    report(0.1);
    let img = wic::decode(src, lang)?;
    report(0.5);
    let bytes = match target {
        ConvertTarget::Png => wic::encode(wic::Format::Png, &img)?,
        ConvertTarget::Jpg => wic::encode(wic::Format::Jpeg, &img)?,
        ConvertTarget::Bmp => wic::encode(wic::Format::Bmp, &img)?,
        ConvertTarget::Tiff => wic::encode(wic::Format::Tiff, &img)?,
        ConvertTarget::Pdf => pdf(&[Page {
            w: img.w,
            h: img.h,
            jpeg: wic::encode(wic::Format::Jpeg, &img)?,
        }]),
    };
    report(0.9);
    write_new(&output_for(src, target)?, &bytes)
}

fn write_new(path: &Path, bytes: &[u8]) -> Result<PathBuf, String> {
    use std::io::Write;
    // create_new: fail instead of overwriting something that appeared meanwhile.
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    f.write_all(bytes).map_err(|e| e.to_string())?;
    Ok(path.to_path_buf())
}

/// Decoded image: straight (not premultiplied) BGRA rows, upright (EXIF orientation applied).
pub struct Image {
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
}

impl Image {
    /// 24-bit BGR over white, for formats without alpha (JPEG, BMP, PDF).
    pub fn bgr_on_white(&self) -> (Vec<u8>, u32) {
        let stride = (self.w * 3).div_ceil(4) * 4;
        let mut out = vec![0u8; (stride * self.h) as usize];
        for y in 0..self.h as usize {
            for x in 0..self.w as usize {
                let s = &self.bgra[(y * self.w as usize + x) * 4..][..4];
                let a = s[3] as u32;
                let d = &mut out[y * stride as usize + x * 3..][..3];
                for c in 0..3 {
                    d[c] = ((s[c] as u32 * a + 255 * (255 - a) + 127) / 255) as u8;
                }
            }
        }
        (out, stride)
    }
}

struct Page {
    w: u32,
    h: u32,
    jpeg: Vec<u8>,
}

/// Minimal PDF: one page per JPEG, sized at 96 dpi (1 px = 0.75 pt).
fn pdf(pages: &[Page]) -> Vec<u8> {
    let mut b: Vec<u8> = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut offsets = Vec::new();
    let n = pages.len();
    // Objects: 1 catalog, 2 pages, then per page: page, image, content.
    let obj = |b: &mut Vec<u8>, offsets: &mut Vec<usize>, body: &[u8]| {
        offsets.push(b.len());
        b.extend_from_slice(format!("{} 0 obj\n", offsets.len()).as_bytes());
        b.extend_from_slice(body);
        b.extend_from_slice(b"\nendobj\n");
    };
    obj(&mut b, &mut offsets, b"<< /Type /Catalog /Pages 2 0 R >>");
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 3 + i * 3)).collect();
    obj(
        &mut b,
        &mut offsets,
        format!("<< /Type /Pages /Kids [{}] /Count {n} >>", kids.join(" ")).as_bytes(),
    );
    for (i, p) in pages.iter().enumerate() {
        let (pw, ph) = (p.w as f64 * 0.75, p.h as f64 * 0.75);
        let (img, content) = (4 + i * 3, 5 + i * 3);
        obj(
            &mut b,
            &mut offsets,
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {pw:.2} {ph:.2}] /Resources << /XObject << /Im{i} {img} 0 R >> >> /Contents {content} 0 R >>"
            )
            .as_bytes(),
        );
        let mut im = format!(
            "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n",
            p.w,
            p.h,
            p.jpeg.len()
        )
        .into_bytes();
        im.extend_from_slice(&p.jpeg);
        im.extend_from_slice(b"\nendstream");
        obj(&mut b, &mut offsets, &im);
        let draw = format!("q {pw:.2} 0 0 {ph:.2} 0 0 cm /Im{i} Do Q");
        obj(
            &mut b,
            &mut offsets,
            format!("<< /Length {} >>\nstream\n{draw}\nendstream", draw.len()).as_bytes(),
        );
    }
    let xref = b.len();
    b.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).as_bytes(),
    );
    for o in &offsets {
        b.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    b.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            offsets.len() + 1
        )
        .as_bytes(),
    );
    b
}

/// Word -> PDF with Microsoft Word if installed, else LibreOffice.
fn document_to_pdf(src: &Path, lang: Language) -> Result<PathBuf, String> {
    let out = output_for(src, ConvertTarget::Pdf)?;
    let word = word_to_pdf(src, &out, lang);
    if word.is_ok() && out.is_file() {
        return Ok(out);
    }
    if soffice().is_none() && matches!(word, Err(Office::Failed)) {
        return Err(t(lang, "convert.errWordFailed").into());
    }
    libreoffice_to_pdf(src, &out, lang)?;
    Ok(out)
}

enum Office {
    Missing,
    Failed,
}

const OFFICE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(120);

/// Runs `cmd` hidden, killing it after `OFFICE_TIMEOUT`. `Ok` = exit code.
fn run_hidden(mut cmd: std::process::Command, lang: Language) -> Result<i32, String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let start = std::time::Instant::now();
    loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            return Ok(status.code().unwrap_or(-1));
        }
        if start.elapsed() > OFFICE_TIMEOUT {
            let _ = child.kill();
            return Err(t(lang, "convert.errTimeout").into());
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
}

fn word_to_pdf(src: &Path, out: &Path, lang: Language) -> Result<(), Office> {
    // Paths go through environment variables, never into the script text. Exit 3 = no Word.
    const SCRIPT: &str = "$ErrorActionPreference='Stop'; try { $w=New-Object -ComObject Word.Application } catch { exit 3 }; \
        try { $w.Visible=$false; $w.DisplayAlerts=0; \
        $d=$w.Documents.Open($env:KEBY_IN, $false, $true, $false); \
        $d.ExportAsFixedFormat($env:KEBY_OUT, 17); $d.Close(0) } catch { exit 2 } finally { $w.Quit() }";
    let mut cmd = std::process::Command::new("powershell.exe");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-Command",
        SCRIPT,
    ])
    .env("KEBY_IN", src)
    .env("KEBY_OUT", out);
    match run_hidden(cmd, lang) {
        Ok(0) => Ok(()),
        Ok(3) => Err(Office::Missing),
        _ => Err(Office::Failed),
    }
}

fn soffice() -> Option<PathBuf> {
    ["ProgramFiles", "ProgramFiles(x86)"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|d| PathBuf::from(d).join(r"LibreOffice\program\soffice.exe"))
        .find(|p| p.is_file())
}

fn libreoffice_to_pdf(src: &Path, out: &Path, lang: Language) -> Result<(), String> {
    let soffice = soffice().ok_or_else(|| t(lang, "convert.errNeedOffice").to_string())?;
    // LibreOffice names the result after the source, so convert in a private temp dir, then copy.
    let tmp = std::env::temp_dir().join(format!(
        "keby-convert-lo-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let mut cmd = std::process::Command::new(soffice);
    cmd.arg("--headless")
        .arg("--convert-to")
        .arg("pdf")
        .arg("--outdir")
        .arg(&tmp)
        .arg(src);
    let result = run_hidden(cmd, lang).and_then(|code| {
        if code != 0 {
            return Err(t(lang, "convert.errLibreFailed").into());
        }
        let made = tmp.join(format!(
            "{}.pdf",
            src.file_stem().and_then(|s| s.to_str()).unwrap_or("")
        ));
        std::fs::copy(&made, out)
            .map(|_| ())
            .map_err(|e| e.to_string())
    });
    let _ = std::fs::remove_dir_all(&tmp);
    result
}

#[cfg(windows)]
mod wic {
    use std::path::Path;

    use windows::{
        core::{GUID, HSTRING, PCWSTR},
        Win32::{
            Foundation::GENERIC_READ,
            Graphics::Imaging::*,
            System::{
                Com::{
                    CoCreateInstance, CoInitializeEx, IStream, CLSCTX_INPROC_SERVER,
                    COINIT_APARTMENTTHREADED, STREAM_SEEK_END, STREAM_SEEK_SET,
                },
                Variant::VT_UI2,
            },
            UI::Shell::SHCreateMemStream,
        },
    };

    use super::Image;
    use crate::{settings::Language, strings::t};

    #[derive(Clone, Copy)]
    pub enum Format {
        Png,
        Jpeg,
        Bmp,
        Tiff,
    }

    fn factory() -> Result<IWICImagingFactory, String> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| e.to_string())
        }
    }

    /// EXIF orientation (1..=8) -> the flip/rotate that makes the image upright.
    fn transform(orientation: u16) -> WICBitmapTransformOptions {
        match orientation {
            2 => WICBitmapTransformFlipHorizontal,
            3 => WICBitmapTransformRotate180,
            4 => WICBitmapTransformFlipVertical,
            5 => WICBitmapTransformOptions(
                WICBitmapTransformRotate90.0 | WICBitmapTransformFlipHorizontal.0,
            ),
            6 => WICBitmapTransformRotate90,
            7 => WICBitmapTransformOptions(
                WICBitmapTransformRotate270.0 | WICBitmapTransformFlipHorizontal.0,
            ),
            8 => WICBitmapTransformRotate270,
            _ => WICBitmapTransformRotate0,
        }
    }

    fn orientation(frame: &IWICBitmapFrameDecode) -> u16 {
        unsafe {
            let Ok(q) = frame.GetMetadataQueryReader() else {
                return 1;
            };
            for name in [
                "/app1/ifd/{ushort=274}",
                "/ifd/{ushort=274}",
                "/heifProps/Orientation",
            ] {
                let mut v = Default::default();
                if q.GetMetadataByName(&HSTRING::from(name), &mut v).is_ok() {
                    let raw: &windows::Win32::System::Com::StructuredStorage::PROPVARIANT = &v;
                    let inner = &raw.Anonymous.Anonymous;
                    if inner.vt == VT_UI2 {
                        return inner.Anonymous.uiVal;
                    }
                }
            }
            1
        }
    }

    pub fn decode(path: &Path, lang: Language) -> Result<Image, String> {
        let bad = || t(lang, "convert.errUnreadable").to_string();
        unsafe {
            let f = factory()?;
            let wide = HSTRING::from(path.as_os_str());
            let decoder = f
                .CreateDecoderFromFilename(
                    PCWSTR(wide.as_ptr()),
                    None,
                    GENERIC_READ,
                    WICDecodeMetadataCacheOnDemand,
                )
                .map_err(|_| bad())?;
            let frame = decoder.GetFrame(0).map_err(|_| bad())?;
            let rot = f.CreateBitmapFlipRotator().map_err(|e| e.to_string())?;
            rot.Initialize(&frame, transform(orientation(&frame)))
                .map_err(|e| e.to_string())?;
            let conv = f.CreateFormatConverter().map_err(|e| e.to_string())?;
            conv.Initialize(
                &rot,
                &GUID_WICPixelFormat32bppBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
            .map_err(|e| e.to_string())?;
            let (mut w, mut h) = (0, 0);
            conv.GetSize(&mut w, &mut h).map_err(|e| e.to_string())?;
            if w == 0 || h == 0 || (w as u64) * (h as u64) > 200_000_000 {
                return Err(bad());
            }
            let mut bgra = vec![0u8; (w * h * 4) as usize];
            conv.CopyPixels(std::ptr::null(), w * 4, &mut bgra)
                .map_err(|e| e.to_string())?;
            Ok(Image { w, h, bgra })
        }
    }

    pub fn encode(format: Format, img: &Image) -> Result<Vec<u8>, String> {
        let (container, pixel): (GUID, GUID) = match format {
            Format::Png => (GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA),
            Format::Jpeg => (GUID_ContainerFormatJpeg, GUID_WICPixelFormat24bppBGR),
            Format::Bmp => (GUID_ContainerFormatBmp, GUID_WICPixelFormat24bppBGR),
            Format::Tiff => (GUID_ContainerFormatTiff, GUID_WICPixelFormat32bppBGRA),
        };
        let (buf, stride) = if pixel == GUID_WICPixelFormat24bppBGR {
            img.bgr_on_white()
        } else {
            (img.bgra.clone(), img.w * 4)
        };
        unsafe {
            let f = factory()?;
            let stream: IStream =
                SHCreateMemStream(None).ok_or_else(|| "memory stream".to_string())?;
            let enc = f
                .CreateEncoder(&container, std::ptr::null())
                .map_err(|e| e.to_string())?;
            enc.Initialize(&stream, WICBitmapEncoderNoCache)
                .map_err(|e| e.to_string())?;
            let mut frame = None;
            let mut props = None;
            enc.CreateNewFrame(&mut frame, &mut props)
                .map_err(|e| e.to_string())?;
            let frame = frame.ok_or_else(|| "encoder frame".to_string())?;
            frame.Initialize(props.as_ref()).map_err(|e| e.to_string())?;
            frame.SetSize(img.w, img.h).map_err(|e| e.to_string())?;
            let mut fmt = pixel;
            frame.SetPixelFormat(&mut fmt).map_err(|e| e.to_string())?;
            if fmt != pixel {
                return Err("encoder pixel format".into());
            }
            frame
                .WritePixels(img.h, stride, &buf)
                .map_err(|e| e.to_string())?;
            frame.Commit().map_err(|e| e.to_string())?;
            enc.Commit().map_err(|e| e.to_string())?;

            let mut len = 0u64;
            stream
                .Seek(0, STREAM_SEEK_END, Some(&mut len))
                .map_err(|e| e.to_string())?;
            stream
                .Seek(0, STREAM_SEEK_SET, None)
                .map_err(|e| e.to_string())?;
            let mut out = vec![0u8; len as usize];
            let mut read = 0u32;
            stream
                .Read(out.as_mut_ptr().cast(), len as u32, Some(&mut read))
                .ok()
                .map_err(|e| e.to_string())?;
            out.truncate(read as usize);
            Ok(out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Language::{En, Id};
    use slint::Model;

    fn sample_bgra_image() -> Image {
        // 3x2 BGRA: row 0 = red, green, blue (opaque); row 1 = transparent.
        Image {
            w: 3,
            h: 2,
            bgra: vec![
                0, 0, 255, 255, 0, 255, 0, 255, 255, 0, 0, 255, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
        }
    }

    #[test]
    fn pdf_xref_points_at_objects() {
        let pages = [
            Page {
                w: 4,
                h: 2,
                jpeg: vec![0xFF, 0xD8, 0xFF, 0xD9],
            },
            Page {
                w: 8,
                h: 8,
                jpeg: vec![1, 2, 3],
            },
        ];
        let b = pdf(&pages);
        let s = String::from_utf8_lossy(&b);
        assert!(s.starts_with("%PDF-1.4"));
        assert!(s.contains("/Count 2"));
        assert!(s.contains("/MediaBox [0 0 3.00 1.50]"));
        let xref_at: usize = s
            .rsplit("startxref\n")
            .next()
            .unwrap()
            .lines()
            .next()
            .unwrap()
            .parse()
            .unwrap();
        let table = String::from_utf8(b[xref_at..].to_vec()).unwrap();
        let entries: Vec<usize> = table
            .lines()
            .skip(3)
            .take_while(|l| l.ends_with(" n "))
            .map(|l| l[..10].parse().unwrap())
            .collect();
        assert_eq!(entries.len(), 2 + 3 * pages.len());
        for (i, off) in entries.iter().enumerate() {
            assert!(
                b[*off..].starts_with(format!("{} 0 obj", i + 1).as_bytes()),
                "object {} misplaced",
                i + 1
            );
        }
    }

    #[test]
    fn free_path_never_overwrites() {
        let dir = std::env::temp_dir().join(format!("keby-native-free-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(free_path(&dir, "a", "jpg"), dir.join("a.jpg"));
        std::fs::write(dir.join("a.jpg"), b"x").unwrap();
        std::fs::write(dir.join("a (2).jpg"), b"x").unwrap();
        assert_eq!(free_path(&dir, "a", "jpg"), dir.join("a (3).jpg"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn alpha_flattens_onto_white() {
        // Transparent red pixel -> white; opaque red stays red (BGR order).
        let img = Image {
            w: 2,
            h: 1,
            bgra: vec![0, 0, 255, 0, 0, 0, 255, 255],
        };
        let (bgr, stride) = img.bgr_on_white();
        assert_eq!(stride, 8);
        assert_eq!(&bgr[..6], &[255, 255, 255, 0, 0, 255]);
    }

    static PENDING_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn converts_png_through_wic_and_into_pdf_with_save_discard_and_security() {
        let _guard = PENDING_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("keby-native-wic-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("pic.png");
        let png_bytes = wic::encode(wic::Format::Png, &sample_bgra_image()).unwrap();
        assert!(png_bytes.starts_with(b"\x89PNG"));
        std::fs::write(&src, png_bytes).unwrap();
        let src_str = src.to_string_lossy().into_owned();

        // PNG -> JPG, BMP, TIFF through real WIC.
        for t in [ConvertTarget::Jpg, ConvertTarget::Bmp, ConvertTarget::Tiff] {
            let r = convert(std::slice::from_ref(&src_str), t, En, &|_| {});
            let out = r[0]
                .output
                .clone()
                .unwrap_or_else(|| panic!("{t:?}: {:?}", r[0].error));
            let back = wic::decode(Path::new(&out), En).unwrap();
            assert_eq!((back.w, back.h), (3, 2), "{t:?}");
            if t != ConvertTarget::Jpg {
                assert_eq!(&back.bgra[..4], &[0, 0, 255, 255], "{t:?}");
            }
            // BMP -> PNG roundtrip too.
            if t == ConvertTarget::Bmp {
                let back_png = convert(std::slice::from_ref(&out), ConvertTarget::Png, En, &|_| {});
                let png_out = back_png[0].output.as_deref().unwrap();
                assert!(std::fs::read(png_out).unwrap().starts_with(b"\x89PNG"));
                discard(png_out, En).unwrap();
            }
            discard(&out, En).unwrap();
        }

        // Nothing lands next to the original until saved.
        assert!(!dir.join("pic.jpg").exists());
        let a = convert(std::slice::from_ref(&src_str), ConvertTarget::Jpg, En, &|_| {})[0]
            .output
            .clone()
            .unwrap();
        let b = convert(std::slice::from_ref(&src_str), ConvertTarget::Jpg, En, &|_| {})[0]
            .output
            .clone()
            .unwrap();
        assert_ne!(a, b);
        assert_eq!(save(&a, &src_str, En).unwrap(), dir.join("pic.jpg"));
        // Saving a second one never overwrites the first.
        assert_eq!(save(&b, &src_str, En).unwrap(), dir.join("pic (2).jpg"));
        assert!(!Path::new(&a).exists() && !Path::new(&b).exists());

        // Discard deletes pending; paths outside pending_root are refused for both save & discard.
        let c = convert(std::slice::from_ref(&src_str), ConvertTarget::Bmp, En, &|_| {})[0]
            .output
            .clone()
            .unwrap();
        discard(&c, En).unwrap();
        assert!(!Path::new(&c).exists());
        assert!(discard(&src_str, En).is_err());
        assert!(save(&src_str, &src_str, En).is_err());
        let traversal = pending_root()
            .join("..")
            .join(src.file_name().unwrap())
            .to_string_lossy()
            .into_owned();
        assert!(discard(&traversal, En).is_err());
        assert!(Path::new(&src_str).exists());

        // Every dropped file climbs monotonically to 1.0 and gets its own 1-page PDF.
        let seen = std::cell::RefCell::new(vec![0.0f32; 3]);
        let pdfs = convert(
            &[src_str.clone(), src_str.clone(), r"C:\missing.png".into()],
            ConvertTarget::Pdf,
            En,
            &|p| {
                let f = p.progress.unwrap();
                assert!(f >= seen.borrow()[p.index], "progress went backwards");
                seen.borrow_mut()[p.index] = f;
            },
        );
        assert_eq!(*seen.borrow(), vec![1.0; 3]);
        assert_eq!(pdfs.len(), 3);
        let ok_pdfs: Vec<_> = pdfs.into_iter().filter_map(|o| o.output).collect();
        assert_eq!(ok_pdfs.len(), 2);
        assert_ne!(ok_pdfs[0], ok_pdfs[1]);
        let bytes = std::fs::read(&ok_pdfs[0]).unwrap();
        assert!(bytes.starts_with(b"%PDF") && String::from_utf8_lossy(&bytes).contains("/Count 1"));
        // Windows' own PDF engine renders it (same path as Shelf previews).
        let (tw, th, trgba) = shell::file_thumbnail_rgba(&ok_pdfs[0], 64).unwrap();
        assert!(tw > 0 && th > 0 && trgba.len() == (tw * th * 4) as usize);
        for p in ok_pdfs {
            discard(&p, En).unwrap();
        }

        // clear_pending removes leftovers inside pending_root.
        let leftover = convert(std::slice::from_ref(&src_str), ConvertTarget::Bmp, En, &|_| {})[0]
            .output
            .clone()
            .unwrap();
        assert!(Path::new(&leftover).exists());
        clear_pending();
        assert!(!Path::new(&leftover).exists());

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rejects_unsupported_same_format_and_doc_to_image() {
        let dir = std::env::temp_dir().join(format!("keby-native-err-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let jpg = dir.join("photo.jpeg");
        let doc = dir.join("note.docx");
        let bin = dir.join("blob.xyz");
        std::fs::write(&jpg, b"x").unwrap();
        std::fs::write(&doc, b"x").unwrap();
        std::fs::write(&bin, b"x").unwrap();

        let r_missing = convert(&[r"C:\definitely\missing.docx".into()], ConvertTarget::Pdf, En, &|_| {});
        assert_eq!(r_missing[0].error.as_deref(), Some("Not a file"));
        assert!(r_missing[0].output.is_none());

        let r_same = convert(&[jpg.to_string_lossy().into_owned()], ConvertTarget::Jpg, En, &|_| {});
        assert_eq!(r_same[0].error.as_deref(), Some("Already JPG"));

        let r_doc_img = convert(&[doc.to_string_lossy().into_owned()], ConvertTarget::Png, Id, &|_| {});
        assert_eq!(r_doc_img[0].error.as_deref(), Some("Dokumen cuma bisa jadi PDF"));

        let r_unsup = convert(&[bin.to_string_lossy().into_owned()], ConvertTarget::Pdf, Id, &|_| {});
        assert_eq!(r_unsup[0].error.as_deref(), Some("Jenis file ini nggak bisa dikonversi"));

        assert!(target_same(ConvertTarget::Jpg, "jpeg"));
        assert!(target_same(ConvertTarget::Tiff, "tif"));
        assert!(!target_same(ConvertTarget::Png, "jpg"));
        assert_eq!(target_from_index(target_index(ConvertTarget::Pdf)), ConvertTarget::Pdf);

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn queue_view_settings_view_and_toasts_work_in_en_and_id() {
        let mut s = Settings::default();
        s.convert_enabled = true;
        s.convert_target = ConvertTarget::Pdf;
        let mut st = ConvertState::default();

        // Empty state EN & ID
        let v_empty_en = view(&s, &st);
        assert!(v_empty_en.enabled && !v_empty_en.busy && v_empty_en.waiting_count == 0);
        assert!(v_empty_en.l_empty_hint.contains("PDF"));
        assert_eq!(v_empty_en.target_index, 4);

        s.language = Id;
        let v_empty_id = view(&s, &st);
        assert!(v_empty_id.l_empty_hint.contains("PDF"));
        assert_eq!(rail_tab(Id).id, TAB_CONVERT);
        assert_eq!(rail_tab(Id).label.as_str(), "Konversi");

        // Enqueue, progress, complete, remove
        let batch = st.enqueue(&[r"C:\tmp\a.png".into(), r"C:\tmp\b.txt".into()]);
        assert_eq!(batch.len(), 2);
        assert!(st.is_busy());
        st.apply_progress(batch[0].0, Some(0.5));
        st.apply_progress(batch[1].0, None);
        let v_prog = view(&s, &st);
        assert_eq!(v_prog.items.row_count(), 2);
        assert_eq!(v_prog.items.row_data(0).unwrap().status.as_str(), "converting");
        assert!((v_prog.items.row_data(0).unwrap().progress - 0.5).abs() < 1e-6);
        assert!(v_prog.items.row_data(1).unwrap().progress < 0.0);

        st.apply_outcome(
            batch[0].0,
            Outcome {
                source: batch[0].1.clone(),
                output: Some(r"C:\temp\a.pdf".into()),
                extra_outputs: Vec::new(),
                error: None,
            },
        );
        st.apply_outcome(
            batch[1].0,
            Outcome {
                source: batch[1].1.clone(),
                output: None,
                extra_outputs: Vec::new(),
                error: Some("Unsupported".into()),
            },
        );
        st.finish_job();
        assert!(!st.is_busy());
        assert_eq!(st.pending_count(), 1);
        assert_eq!(st.path_for_action(batch[0].0).as_deref(), Some(r"C:\temp\a.pdf"));
        assert_eq!(st.path_for_action(batch[1].0), None);

        s.language = En;
        let v_done = view(&s, &st);
        assert_eq!(v_done.waiting_count, 1);
        assert_eq!(v_done.l_save_all.as_str(), "Save");
        assert!(v_done.items.row_data(0).unwrap().can_save);
        assert_eq!(v_done.items.row_data(1).unwrap().status.as_str(), "error");

        let sv = settings_view(&s, &st);
        assert!(sv.enabled && sv.item_count == 2 && sv.pending_count == 1);
        assert_eq!(sv.target_options.row_count(), 5);
        assert_eq!(sv.target_options.row_data(4).unwrap().as_str(), "PDF");

        // Toasts
        assert_eq!(start_toast(En, 2), "Converting 2 file(s)…");
        assert_eq!(start_toast(Id, 2), "Mengonversi 2 file…");
        assert_eq!(done_toast(En, &["a.pdf".into()], None), "Ready to save · a.pdf");
        assert_eq!(done_toast(Id, &["a.pdf".into(), "b.pdf".into()], None), "2 file siap disimpan");
        assert_eq!(done_toast(En, &[], Some("Not a file")), "Couldn't convert · Not a file");

        st.clear(En);
        assert!(st.items.is_empty());
    }

    #[test]
    fn pdf_render_size_scales_and_caps() {
        // Normal US Letter (816x1056 DIPs) scales 2x cleanly.
        assert_eq!(pdf_render_size(816.0, 1056.0), (1632, 2112));
        // Poster-sized PDF caps longest side at PDF_MAX_DIMENSION preserving aspect ratio.
        assert_eq!(pdf_render_size(4000.0, 2000.0), (4096, 2048));
        assert_eq!(pdf_render_size(1000.0, 5000.0), (819, 4096));
        // Tiny/degenerate dimensions never produce 0.
        assert_eq!(pdf_render_size(0.0, 0.0), (2, 2));
    }

    #[test]
    fn converts_single_and_multipage_pdf_to_images_and_handles_errors() {
        let _guard = PENDING_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("keby-native-pdf2img-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();

        // Build real 1-page and 2-page PDFs via WIC JPEG + pdf().
        let img1 = Image {
            w: 40,
            h: 20,
            bgra: vec![0, 0, 255, 255].repeat(40 * 20), // solid red
        };
        let img2 = Image {
            w: 30,
            h: 30,
            bgra: vec![255, 0, 0, 255].repeat(30 * 30), // solid blue
        };
        let jpg1 = wic::encode(wic::Format::Jpeg, &img1).unwrap();
        let jpg2 = wic::encode(wic::Format::Jpeg, &img2).unwrap();

        let one_pdf = dir.join("single.pdf");
        std::fs::write(
            &one_pdf,
            pdf(&[Page {
                w: img1.w,
                h: img1.h,
                jpeg: jpg1.clone(),
            }]),
        )
        .unwrap();
        let one_str = one_pdf.to_string_lossy().into_owned();

        let two_pdf = dir.join("deck.pdf");
        std::fs::write(
            &two_pdf,
            pdf(&[
                Page {
                    w: img1.w,
                    h: img1.h,
                    jpeg: jpg1,
                },
                Page {
                    w: img2.w,
                    h: img2.h,
                    jpeg: jpg2,
                },
            ]),
        )
        .unwrap();
        let two_str = two_pdf.to_string_lossy().into_owned();

        // 1-page PDF -> PNG, JPG, BMP, TIFF (after WIC has already initialized STA on this thread).
        for target in [
            ConvertTarget::Png,
            ConvertTarget::Jpg,
            ConvertTarget::Bmp,
            ConvertTarget::Tiff,
        ] {
            let last = std::cell::Cell::new(0.0f32);
            let r = convert(std::slice::from_ref(&one_str), target, En, &|p| {
                let f = p.progress.unwrap();
                assert!(f >= last.get(), "progress went backwards for {target:?}");
                last.set(f);
            });
            assert_eq!(last.get(), 1.0);
            assert!(r[0].extra_outputs.is_empty(), "{target:?}");
            let out = r[0]
                .output
                .clone()
                .unwrap_or_else(|| panic!("{target:?}: {:?}", r[0].error));
            assert_eq!(file_name(&out), format!("single.{}", target_ext(target)));
            let decoded = wic::decode(Path::new(&out), En).unwrap();
            assert_eq!((decoded.w, decoded.h), (80, 40), "{target:?}");
            discard(&out, En).unwrap();
        }

        // 2-page PDF -> PNG and JPG: produces `(p1)` and `(p2)` and expands in ConvertState.
        let r_multi = convert(std::slice::from_ref(&two_str), ConvertTarget::Png, En, &|_| {});
        let p1 = r_multi[0]
            .output
            .clone()
            .unwrap_or_else(|| panic!("multi-page PNG failed: {:?}", r_multi[0].error));
        assert_eq!(r_multi[0].extra_outputs.len(), 1);
        let p2 = r_multi[0].extra_outputs[0].clone();
        assert_eq!(file_name(&p1), "deck (p1).png");
        assert_eq!(file_name(&p2), "deck (p2).png");
        let d1 = wic::decode(Path::new(&p1), En).unwrap();
        let d2 = wic::decode(Path::new(&p2), En).unwrap();
        assert_eq!((d1.w, d1.h), (80, 40));
        assert_eq!((d2.w, d2.h), (60, 60));

        // ConvertState expands multi-page outcome into 2 pending items and saves both next to original.
        let mut st = ConvertState::default();
        let batch = st.enqueue(std::slice::from_ref(&two_str));
        st.apply_outcome(batch[0].0, r_multi[0].clone());
        st.finish_job();
        assert_eq!(st.pending_count(), 2);
        assert_eq!(st.items.len(), 2);
        assert_ne!(st.items[0].id, st.items[1].id);
        let saved = st.save_all(En);
        assert_eq!(saved.len(), 2);
        assert!(dir.join("deck (p1).png").is_file());
        assert!(dir.join("deck (p2).png").is_file());
        assert_eq!(st.pending_count(), 0);

        // 2-page PDF -> JPG works too.
        let r_jpg = convert(std::slice::from_ref(&two_str), ConvertTarget::Jpg, En, &|_| {});
        let j1 = r_jpg[0].output.as_deref().unwrap();
        let j2 = r_jpg[0].extra_outputs[0].as_str();
        assert_eq!(file_name(j1), "deck (p1).jpg");
        assert_eq!(file_name(j2), "deck (p2).jpg");
        assert!(wic::decode(Path::new(j1), En).is_ok());
        assert!(wic::decode(Path::new(j2), En).is_ok());
        discard(j1, En).unwrap();
        discard(j2, En).unwrap();

        // PDF -> PDF rejected as Already PDF (EN & ID).
        let r_same_en = convert(std::slice::from_ref(&one_str), ConvertTarget::Pdf, En, &|_| {});
        assert_eq!(r_same_en[0].error.as_deref(), Some("Already PDF"));
        assert!(r_same_en[0].output.is_none());
        let r_same_id = convert(std::slice::from_ref(&one_str), ConvertTarget::Pdf, Id, &|_| {});
        assert_eq!(r_same_id[0].error.as_deref(), Some("Sudah PDF"));

        // Corrupt PDF fails cleanly in EN & ID.
        let bad_pdf = dir.join("corrupt.pdf");
        std::fs::write(&bad_pdf, b"not a valid pdf file").unwrap();
        let bad_str = bad_pdf.to_string_lossy().into_owned();
        let r_bad_en = convert(std::slice::from_ref(&bad_str), ConvertTarget::Png, En, &|_| {});
        assert_eq!(r_bad_en[0].error.as_deref(), Some("Couldn't read this PDF"));
        assert!(r_bad_en[0].output.is_none());
        let r_bad_id = convert(std::slice::from_ref(&bad_str), ConvertTarget::Jpg, Id, &|_| {});
        assert_eq!(r_bad_id[0].error.as_deref(), Some("PDF ini nggak bisa dibaca"));

        // Missing PDF fails cleanly as Not a file.
        let r_miss = convert(&[r"C:\definitely\missing.pdf".into()], ConvertTarget::Png, En, &|_| {});
        assert_eq!(r_miss[0].error.as_deref(), Some("Not a file"));

        std::fs::remove_dir_all(&dir).unwrap();
    }
}
