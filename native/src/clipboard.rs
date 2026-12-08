//! Local clipboard history, OCR, quick paste, and drag-out (Windows).
//! Text, links and images are stored only in `keby.db` and `%APPDATA%\com.keby.island\clipboard`.
//!
//! Privacy: content that password managers and other apps mark as private
//! (`ExcludeClipboardContentFromMonitorProcessing`, `Clipboard Viewer Ignore`,
//! or `CanIncludeInClipboardHistory` = 0, the same signals Windows' Win+V history honours)
//! is never recorded.

use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    hash::{DefaultHasher, Hash, Hasher},
    iter::once,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering},
        Arc,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use rusqlite::{params, OptionalExtension};
use slint::{Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, VecModel};
use windows::{
    core::{implement, w, BOOL, HRESULT, PCWSTR, PWSTR},
    Graphics::Imaging::{
        BitmapAlphaMode, BitmapDecoder, BitmapEncoder, BitmapInterpolationMode, BitmapPixelFormat, BitmapTransform,
        ColorManagementMode, ExifOrientationMode, SoftwareBitmap,
    },
    Media::Ocr::OcrEngine,
    Storage::Streams::{DataReader, DataWriter, InMemoryRandomAccessStream},
    Win32::{
        Foundation::{
            CloseHandle, GlobalFree, DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, HANDLE,
            HGLOBAL, HWND, POINT, S_OK,
        },
        System::{
            Com::{
                CoInitializeEx, IDataObject, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, DVASPECT_CONTENT,
                FORMATETC, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL,
            },
            DataExchange::{
                CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber,
                IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
            },
            Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE},
            Ole::{
                IDropSource, IDropSource_Impl, CF_DIB, CF_UNICODETEXT, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK,
            },
            SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS},
            Threading::{
                OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            },
        },
        UI::{
            Input::KeyboardAndMouse::{
                SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYBD_EVENT_FLAGS,
                KEYEVENTF_KEYUP, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEINPUT, MOUSE_EVENT_FLAGS,
                VIRTUAL_KEY, VK_CONTROL, VK_V,
            },
            Shell::{
                BHID_DataObject, Common::ITEMIDLIST, ILCreateFromPathW, ILFree, IShellItemArray,
                SHCreateDataObject, SHCreateShellItemArrayFromIDLists, SHDoDragDrop,
            },
            WindowsAndMessaging::{
                GetAncestor, GetCursorPos, GetForegroundWindow, GetWindowLongPtrW, GetWindowThreadProcessId,
                SetForegroundWindow, SetWindowLongPtrW, WindowFromPoint, GA_ROOT, GWL_EXSTYLE, WS_EX_NOACTIVATE,
            },
        },
    },
};

use crate::{
    db::Db,
    island::Island,
    paths,
    settings::{Language, Settings},
    strings::{t, tv},
    ClipRow, ClipboardView, ToastView,
};

/// Longer text is skipped rather than truncated: a partial paste is worse than none.
const MAX_TEXT_BYTES: usize = 256 * 1024;
const MAX_IMAGE_PIXELS: usize = 24_000_000;
const POLL: Duration = Duration::from_millis(400);
const THUMB_SIDE: u32 = 128;

/// The window that was active when the quick-paste shortcut was pressed.
static QUICK_TARGET: AtomicIsize = AtomicIsize::new(0);
/// True while dragging an item out to another app, so hover-leave does not collapse the island.
pub static DRAGGING_OUT: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Url,
    Image,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Text => "text",
            Kind::Url => "url",
            Kind::Image => "image",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "url" => Kind::Url,
            "image" => Kind::Image,
            _ => Kind::Text,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipItem {
    pub id: i64,
    pub kind: Kind,
    /// Text/URL content; for images, "W×H".
    pub text: String,
    pub image_path: Option<String>,
    pub pinned: bool,
    pub created_at: i64,
}

/// What the island shows briefly in the compact pill after a copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Captured {
    pub kind: Kind,
    /// Single-line preview of text (at most 80 chars), or "W×H" for images.
    pub preview: String,
}

/// Live configuration shared between the UI thread and the clipboard watcher thread.
#[derive(Clone)]
pub struct Config {
    pub enabled: Arc<AtomicBool>,
    pub images: Arc<AtomicBool>,
    pub max_items: Arc<AtomicU32>,
}

impl Config {
    pub fn from_settings(s: &Settings) -> Self {
        Self {
            enabled: Arc::new(AtomicBool::new(s.clipboard_enabled)),
            images: Arc::new(AtomicBool::new(s.clipboard_images)),
            max_items: Arc::new(AtomicU32::new(s.clipboard_max_items)),
        }
    }

    pub fn apply(&self, s: &Settings) {
        self.enabled.store(s.clipboard_enabled, Ordering::Relaxed);
        self.images.store(s.clipboard_images, Ordering::Relaxed);
        self.max_items.store(s.clipboard_max_items, Ordering::Relaxed);
    }
}

#[derive(Default)]
pub struct ClipboardState {
    pub items: Vec<ClipItem>,
    pub query: String,
    pub quick: bool,
    pub copied_id: Option<i64>,
    pub reading_id: Option<i64>,
    pub error: String,
    pub thumbs: HashMap<String, Image>,
}

pub fn now_secs() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

pub fn images_dir() -> PathBuf {
    paths::data_dir().join("clipboard")
}

pub fn hash_of(kind: Kind, bytes: &[u8]) -> String {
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

const ROW_PREVIEW_CHARS: usize = 160;

/// Collapse line breaks, tabs, and repeated whitespace into single spaces, capped at `max_chars`.
fn collapse_single_line(text: &str, max_chars: usize) -> String {
    let mut out = String::new();
    let mut count = 0usize;
    let mut truncated = false;
    for word in text.split_whitespace() {
        if count > 0 {
            if count >= max_chars {
                truncated = true;
                break;
            }
            out.push(' ');
            count += 1;
        }
        for ch in word.chars() {
            if count >= max_chars {
                truncated = true;
                break;
            }
            out.push(ch);
            count += 1;
        }
        if truncated {
            break;
        }
    }
    if truncated {
        while out.ends_with(' ') {
            out.pop();
        }
        out.push('\u{2026}');
    }
    out
}

pub fn preview(text: &str) -> String {
    collapse_single_line(text, 80)
}

/// Compact relative timestamp ("now"/"barusan", "2m", "2h"/"2j", "3d"/"3h").
pub fn ago(unix_secs: i64, lang: Language, now: i64) -> String {
    let s = (now - unix_secs).max(0);
    if s < 60 {
        t(lang, "time.now").to_string()
    } else if s < 3600 {
        tv(lang, "time.m", &[("n", &(s / 60).to_string())])
    } else if s < 86400 {
        tv(lang, "time.h", &[("n", &(s / 3600).to_string())])
    } else {
        tv(lang, "time.d", &[("n", &(s / 86400).to_string())])
    }
}

/// Which list row (0..8) a key press picks in quick paste. Held modifiers return None.
pub fn quick_index(text: &str, ctrl: bool, alt: bool, meta: bool) -> Option<usize> {
    if ctrl || alt || meta {
        return None;
    }
    let b = text.as_bytes();
    if b.len() == 1 && (b'1'..=b'9').contains(&b[0]) {
        Some((b[0] - b'1') as usize)
    } else {
        None
    }
}

pub fn is_escape(text: &str) -> bool {
    text == "\u{1b}"
}

// ---------- storage ----------

/// Insert, or for content already in history move it to the top.
pub fn record(db: &Db, kind: Kind, text: &str, hash: &str, image_path: Option<&Path>) -> Result<(), String> {
    db.conn()
        .execute(
            "INSERT INTO clipboard_items (kind, text, image_path, hash, pinned, created_at)
             VALUES (?1, ?2, ?3, ?4, 0, ?5)
             ON CONFLICT(hash) DO UPDATE SET created_at = excluded.created_at",
            params![kind.as_str(), text, image_path.map(|p| p.to_string_lossy().into_owned()), hash, now_secs()],
        )
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Keep the newest `max` unpinned items; pinned items are never trimmed.
/// Returns image files that belonged to removed rows so the caller can delete them.
pub fn trim(db: &Db, max: u32) -> Result<Vec<PathBuf>, String> {
    let conn = db.conn();
    let mut stmt = conn
        .prepare(
            "SELECT id, image_path FROM clipboard_items WHERE pinned = 0
             ORDER BY created_at DESC, id DESC LIMIT -1 OFFSET ?1",
        )
        .map_err(|e| e.to_string())?;
    let doomed: Vec<(i64, Option<String>)> = stmt
        .query_map([max], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(|e| e.to_string())?
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    for (id, _) in &doomed {
        conn.execute("DELETE FROM clipboard_items WHERE id = ?1", [id]).map_err(|e| e.to_string())?;
    }
    Ok(doomed.into_iter().filter_map(|(_, p)| p.map(PathBuf::from)).collect())
}

pub fn list(db: &Db, query: &str) -> Result<Vec<ClipItem>, String> {
    let conn = db.conn();
    let trimmed = query.trim();
    // Images have no searchable text, so a query shows text and links only.
    let like = format!("%{}%", trimmed.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
    let mut stmt = conn
        .prepare(
            "SELECT id, kind, text, image_path, pinned, created_at FROM clipboard_items
             WHERE ?1 = '' OR (kind != 'image' AND text LIKE ?2 ESCAPE '\\')
             ORDER BY pinned DESC, created_at DESC, id DESC LIMIT 300",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![trimmed, like], |r| {
            Ok(ClipItem {
                id: r.get(0)?,
                kind: Kind::parse(&r.get::<_, String>(1)?),
                text: r.get(2)?,
                image_path: r.get(3)?,
                pinned: r.get(4)?,
                created_at: r.get(5)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<_, _>>().map_err(|e| e.to_string())
}

pub fn get(db: &Db, id: i64) -> Result<(Kind, String, Option<String>), String> {
    db.conn()
        .query_row("SELECT kind, text, image_path FROM clipboard_items WHERE id = ?1", [id], |r| {
            Ok((Kind::parse(&r.get::<_, String>(0)?), r.get(1)?, r.get(2)?))
        })
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "item not found".to_string())
}

pub fn set_pinned(db: &Db, id: i64, pinned: bool) -> Result<(), String> {
    db.conn()
        .execute("UPDATE clipboard_items SET pinned = ?2 WHERE id = ?1", params![id, pinned])
        .map(|_| ())
        .map_err(|e| e.to_string())
}

pub fn delete(db: &Db, id: i64) -> Result<(), String> {
    let (_, _, image) = get(db, id)?;
    db.conn().execute("DELETE FROM clipboard_items WHERE id = ?1", [id]).map_err(|e| e.to_string())?;
    remove_files(image.map(PathBuf::from));
    Ok(())
}

/// Clears history. Pinned items are kept unless `include_pinned`.
pub fn clear(db: &Db, include_pinned: bool) -> Result<(), String> {
    let images: Vec<String> = {
        let conn = db.conn();
        let filter = if include_pinned { "" } else { " WHERE pinned = 0" };
        let mut stmt = conn.prepare(&format!("SELECT image_path FROM clipboard_items{filter}")).map_err(|e| e.to_string())?;
        let images = stmt
            .query_map([], |r| r.get::<_, Option<String>>(0))
            .map_err(|e| e.to_string())?
            .filter_map(|r| r.ok().flatten())
            .collect();
        conn.execute(&format!("DELETE FROM clipboard_items{filter}"), []).map_err(|e| e.to_string())?;
        images
    };
    remove_files(images.into_iter().map(PathBuf::from));
    Ok(())
}

fn remove_files(paths: impl IntoIterator<Item = PathBuf>) {
    for p in paths {
        if let Err(e) = std::fs::remove_file(&p) {
            log::warn!("couldn't delete {}: {e}", p.display());
        }
    }
}

// ---------- WIC image & OCR helpers ----------

fn bytes_to_stream(bytes: &[u8]) -> Result<InMemoryRandomAccessStream, String> {
    let stream = InMemoryRandomAccessStream::new().map_err(|e| e.to_string())?;
    let writer = DataWriter::CreateDataWriter(&stream).map_err(|e| e.to_string())?;
    writer.WriteBytes(bytes).map_err(|e| e.to_string())?;
    writer.StoreAsync().map_err(|e| e.to_string())?.join().map_err(|e| e.to_string())?;
    writer.FlushAsync().map_err(|e| e.to_string())?.join().map_err(|e| e.to_string())?;
    let _ = writer.DetachStream();
    stream.Seek(0).map_err(|e| e.to_string())?;
    Ok(stream)
}

fn stream_to_bytes(stream: &InMemoryRandomAccessStream) -> Result<Vec<u8>, String> {
    let len = stream.Size().map_err(|e| e.to_string())? as u32;
    let input = stream.GetInputStreamAt(0).map_err(|e| e.to_string())?;
    let reader = DataReader::CreateDataReader(&input).map_err(|e| e.to_string())?;
    reader.LoadAsync(len).map_err(|e| e.to_string())?.join().map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; len as usize];
    reader.ReadBytes(&mut buf).map_err(|e| e.to_string())?;
    Ok(buf)
}

/// Encode RGBA8 pixels to PNG bytes using Windows Imaging Component (`BitmapEncoder`).
pub fn encode_png(rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>, String> {
    if rgba.len() != (width as usize) * (height as usize) * 4 {
        return Err("pixel buffer size mismatch".into());
    }
    let mut bgra = rgba.to_vec();
    for px in bgra.chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    let stream = InMemoryRandomAccessStream::new().map_err(|e| e.to_string())?;
    let encoder_id = BitmapEncoder::PngEncoderId().map_err(|e| e.to_string())?;
    let enc = BitmapEncoder::CreateAsync(encoder_id, &stream)
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|e| e.to_string())?;
    enc.SetPixelData(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Straight, width, height, 96.0, 96.0, &bgra)
        .map_err(|e| e.to_string())?;
    enc.FlushAsync().map_err(|e| e.to_string())?.join().map_err(|e| e.to_string())?;
    stream_to_bytes(&stream)
}

/// Decode an image (PNG, BMP, etc.) to `(width, height, rgba8)` via Windows `BitmapDecoder`.
fn decode_rgba(bytes: &[u8], fix_zero_alpha: bool) -> Result<(u32, u32, Vec<u8>), String> {
    let stream = bytes_to_stream(bytes)?;
    let decoder = BitmapDecoder::CreateAsync(&stream).map_err(|e| e.to_string())?.join().map_err(|e| e.to_string())?;
    let (w, h) = (decoder.PixelWidth().map_err(|e| e.to_string())?, decoder.PixelHeight().map_err(|e| e.to_string())?);
    if w == 0 || h == 0 || (w as usize).saturating_mul(h as usize) > MAX_IMAGE_PIXELS {
        return Err("image dimensions out of bounds".into());
    }
    let transform = BitmapTransform::new().map_err(|e| e.to_string())?;
    let data = decoder
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Rgba8,
            BitmapAlphaMode::Straight,
            &transform,
            ExifOrientationMode::RespectExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|e| e.to_string())?;
    let mut rgba = data.DetachPixelData().map_err(|e| e.to_string())?.to_vec();
    if fix_zero_alpha && rgba.chunks_exact(4).all(|p| p[3] == 0) {
        for p in rgba.chunks_exact_mut(4) {
            p[3] = 255;
        }
    }
    Ok((w, h, rgba))
}

fn decode_bgra_for_dib(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    let stream = bytes_to_stream(bytes)?;
    let decoder = BitmapDecoder::CreateAsync(&stream).map_err(|e| e.to_string())?.join().map_err(|e| e.to_string())?;
    let (w, h) = (decoder.PixelWidth().map_err(|e| e.to_string())?, decoder.PixelHeight().map_err(|e| e.to_string())?);
    let transform = BitmapTransform::new().map_err(|e| e.to_string())?;
    let data = decoder
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Straight,
            &transform,
            ExifOrientationMode::RespectExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|e| e.to_string())?;
    let bgra = data.DetachPixelData().map_err(|e| e.to_string())?.to_vec();
    Ok((w, h, bgra))
}

fn load_thumb_image(path: &Path) -> Option<Image> {
    let bytes = std::fs::read(path).ok()?;
    let stream = bytes_to_stream(&bytes).ok()?;
    let decoder = BitmapDecoder::CreateAsync(&stream).ok()?.join().ok()?;
    let (w, h) = (decoder.PixelWidth().ok()?, decoder.PixelHeight().ok()?);
    if w == 0 || h == 0 {
        return None;
    }
    let k = (THUMB_SIDE as f64 / w.max(h) as f64).min(1.0);
    let (sw, sh) = (((w as f64 * k).round() as u32).max(1), ((h as f64 * k).round() as u32).max(1));
    let transform = BitmapTransform::new().ok()?;
    transform.SetScaledWidth(sw).ok()?;
    transform.SetScaledHeight(sh).ok()?;
    transform.SetInterpolationMode(BitmapInterpolationMode::Fant).ok()?;
    let data = decoder
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Rgba8,
            BitmapAlphaMode::Straight,
            &transform,
            ExifOrientationMode::RespectExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )
        .ok()?
        .join()
        .ok()?;
    let rgba = data.DetachPixelData().ok()?.to_vec();
    if rgba.len() != (sw * sh * 4) as usize {
        return None;
    }
    Some(Image::from_rgba8(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(&rgba, sw, sh)))
}

/// Text in an image, line by line, using Windows' built-in local OCR (`Windows.Media.Ocr`).
/// Blocks: call from a worker thread with COM initialized.
pub fn ocr_bytes(bytes: &[u8], lang: Language) -> Result<String, String> {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let engine = OcrEngine::TryCreateFromUserProfileLanguages().map_err(|_| t(lang, "clip.ocrNoLang").to_string())?;
    let stream = bytes_to_stream(bytes)?;
    let decoder = BitmapDecoder::CreateAsync(&stream).map_err(|e| e.to_string())?.join().map_err(|e| e.to_string())?;
    let max = OcrEngine::MaxImageDimension().map_err(|e| e.to_string())?;
    if decoder.PixelWidth().map_err(|e| e.to_string())? > max || decoder.PixelHeight().map_err(|e| e.to_string())? > max {
        return Err(t(lang, "clip.ocrTooBig").to_string());
    }
    let software = decoder.GetSoftwareBitmapAsync().map_err(|e| e.to_string())?.join().map_err(|e| e.to_string())?;
    let bitmap = SoftwareBitmap::Convert(&software, BitmapPixelFormat::Bgra8).map_err(|e| e.to_string())?;
    let lines = engine
        .RecognizeAsync(&bitmap)
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|e| e.to_string())?
        .Lines()
        .map_err(|e| e.to_string())?;
    let out: Vec<String> = lines.into_iter().filter_map(|l| l.Text().ok().map(|s| s.to_string_lossy())).collect();
    Ok(out.join("\n"))
}

pub fn ocr_png(path: &Path, lang: Language) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    ocr_bytes(&bytes, lang)
}

// ---------- Win32 clipboard ----------

struct ClipboardGuard;

impl ClipboardGuard {
    fn open(lang: Language) -> Result<Self, String> {
        for i in 0..5 {
            if unsafe { OpenClipboard(None) }.is_ok() {
                return Ok(Self);
            }
            if i < 4 {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        Err(t(lang, "clip.busy").to_string())
    }
}

impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

/// True when the current clipboard content asks not to be recorded.
pub fn is_private() -> bool {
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

unsafe fn read_global_bytes(mem: HGLOBAL) -> Option<Vec<u8>> {
    let size = unsafe { GlobalSize(mem) };
    if size == 0 {
        return None;
    }
    let ptr = unsafe { GlobalLock(mem) } as *const u8;
    if ptr.is_null() {
        return None;
    }
    let slice = unsafe { std::slice::from_raw_parts(ptr, size) }.to_vec();
    let _ = unsafe { GlobalUnlock(mem) };
    Some(slice)
}

unsafe fn alloc_and_set(format: u32, bytes: &[u8]) -> Result<(), String> {
    let mem = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len()) }.map_err(|e| e.to_string())?;
    let dst = unsafe { GlobalLock(mem) } as *mut u8;
    if dst.is_null() {
        let _ = unsafe { GlobalFree(Some(mem)) };
        return Err("GlobalLock failed".into());
    }
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), dst, bytes.len());
        let _ = GlobalUnlock(mem);
    }
    if let Err(e) = unsafe { SetClipboardData(format, Some(HANDLE(mem.0))) } {
        let _ = unsafe { GlobalFree(Some(mem)) };
        return Err(e.to_string());
    }
    Ok(())
}

/// Prepend a 14-byte `BITMAPFILEHEADER` to raw `CF_DIB` bytes so Windows WIC can decode any DIB variant.
fn dib_to_bmp(dib: &[u8]) -> Option<Vec<u8>> {
    if dib.len() < 40 {
        return None;
    }
    let header_size = u32::from_le_bytes(dib[0..4].try_into().ok()?) as usize;
    if header_size < 40 || dib.len() < header_size {
        return None;
    }
    let bpp = u16::from_le_bytes(dib[14..16].try_into().ok()?);
    let compression = u32::from_le_bytes(dib[16..20].try_into().ok()?);
    let clr_used = u32::from_le_bytes(dib[32..36].try_into().ok()?);
    let palette_entries = if clr_used > 0 {
        clr_used as usize
    } else if bpp <= 8 {
        1usize << bpp
    } else if header_size == 40 && compression == 3 {
        // BI_BITFIELDS appends 3 DWORD masks after the 40-byte BITMAPINFOHEADER.
        3
    } else {
        0
    };
    let offset = 14usize.checked_add(header_size)?.checked_add(palette_entries.checked_mul(4)?)?;
    let total = 14usize.checked_add(dib.len())?;
    let mut bmp = Vec::with_capacity(total);
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&(total as u32).to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(&(offset as u32).to_le_bytes());
    bmp.extend_from_slice(dib);
    Some(bmp)
}

/// Build a bottom-up 32bpp `CF_DIB` from top-down BGRA8 pixels.
fn bgra_to_dib(bgra: &[u8], width: u32, height: u32) -> Vec<u8> {
    let row_bytes = width as usize * 4;
    let image_size = row_bytes * height as usize;
    let mut dib = Vec::with_capacity(40 + image_size);
    dib.extend_from_slice(&40u32.to_le_bytes()); // biSize
    dib.extend_from_slice(&(width as i32).to_le_bytes());
    dib.extend_from_slice(&(height as i32).to_le_bytes()); // positive = bottom-up
    dib.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
    dib.extend_from_slice(&32u16.to_le_bytes()); // biBitCount
    dib.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    dib.extend_from_slice(&(image_size as u32).to_le_bytes());
    dib.extend_from_slice(&[0u8; 16]); // pelsPerMeter + clrUsed + clrImportant
    for y in (0..height as usize).rev() {
        dib.extend_from_slice(&bgra[y * row_bytes..(y + 1) * row_bytes]);
    }
    dib
}

enum ClipContent {
    Text(String),
    Image { width: u32, height: u32, rgba: Vec<u8>, png: Option<Vec<u8>> },
}

fn read_clipboard(want_images: bool) -> Result<Option<ClipContent>, String> {
    let _guard = ClipboardGuard::open(Language::En)?;
    unsafe {
        if IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32).is_ok() {
            if let Ok(HANDLE(h)) = GetClipboardData(CF_UNICODETEXT.0 as u32) {
                let mem = HGLOBAL(h);
                let size = GlobalSize(mem);
                let ptr = GlobalLock(mem) as *const u16;
                if !ptr.is_null() && size >= 2 {
                    let slice = std::slice::from_raw_parts(ptr, size / 2);
                    let len = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
                    let text = String::from_utf16_lossy(&slice[..len]);
                    let _ = GlobalUnlock(mem);
                    return Ok(Some(ClipContent::Text(text)));
                }
                let _ = GlobalUnlock(mem);
            }
        }
        if !want_images {
            return Ok(None);
        }
        let png_fmt = RegisterClipboardFormatW(w!("PNG"));
        if png_fmt != 0 && IsClipboardFormatAvailable(png_fmt).is_ok() {
            if let Ok(HANDLE(h)) = GetClipboardData(png_fmt) {
                if let Some(png) = read_global_bytes(HGLOBAL(h)) {
                    if let Ok((width, height, rgba)) = decode_rgba(&png, false) {
                        return Ok(Some(ClipContent::Image { width, height, rgba, png: Some(png) }));
                    }
                }
            }
        }
        if IsClipboardFormatAvailable(CF_DIB.0 as u32).is_ok() {
            if let Ok(HANDLE(h)) = GetClipboardData(CF_DIB.0 as u32) {
                if let Some(dib) = read_global_bytes(HGLOBAL(h)) {
                    if let Some(bmp) = dib_to_bmp(&dib) {
                        if let Ok((width, height, rgba)) = decode_rgba(&bmp, true) {
                            return Ok(Some(ClipContent::Image { width, height, rgba, png: None }));
                        }
                    }
                }
            }
        }
    }
    Ok(None)
}

pub fn write_clipboard_text(text: &str, lang: Language) -> Result<(), String> {
    let wide: Vec<u16> = text.encode_utf16().chain(once(0)).collect();
    let bytes = unsafe { std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2) };
    let _guard = ClipboardGuard::open(lang)?;
    unsafe {
        EmptyClipboard().map_err(|e| e.to_string())?;
        alloc_and_set(CF_UNICODETEXT.0 as u32, bytes)
    }
}

pub fn write_clipboard_image(path: &Path, lang: Language) -> Result<(), String> {
    let png = std::fs::read(path).map_err(|e| e.to_string())?;
    let (w, h, bgra) = decode_bgra_for_dib(&png)?;
    let dib = bgra_to_dib(&bgra, w, h);
    let _guard = ClipboardGuard::open(lang)?;
    unsafe {
        EmptyClipboard().map_err(|e| e.to_string())?;
        alloc_and_set(CF_DIB.0 as u32, &dib)?;
        let png_fmt = RegisterClipboardFormatW(w!("PNG"));
        if png_fmt != 0 {
            let _ = alloc_and_set(png_fmt, &png);
        }
    }
    Ok(())
}

pub fn put_on_clipboard(db: &Db, id: i64, lang: Language) -> Result<(), String> {
    let (kind, text, image) = get(db, id)?;
    match (kind, image) {
        (Kind::Image, Some(path)) => write_clipboard_image(Path::new(&path), lang),
        _ => write_clipboard_text(&text, lang),
    }
}

// ---------- capture & watcher ----------

fn capture(db: &Db, dir: &Path, want_images: bool, max_items: u32) -> Result<Option<Captured>, String> {
    if is_private() {
        return Ok(None);
    }
    let Some(content) = read_clipboard(want_images)? else {
        return Ok(None);
    };
    let captured = match content {
        ClipContent::Text(text) => {
            if text.trim().is_empty() || text.len() > MAX_TEXT_BYTES {
                return Ok(None);
            }
            let kind = classify(&text);
            record(db, kind, &text, &hash_of(kind, text.as_bytes()), None)?;
            Captured { kind, preview: preview(&text) }
        }
        ClipContent::Image { width, height, rgba, png } => {
            let hash = hash_of(Kind::Image, &rgba);
            let path = dir.join(format!("{hash}.png"));
            if !path.exists() {
                let bytes = match png {
                    Some(b) => b,
                    None => encode_png(&rgba, width, height)?,
                };
                std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
            }
            let size = format!("{width}×{height}");
            record(db, Kind::Image, &size, &hash, Some(&path))?;
            Captured { kind: Kind::Image, preview: size }
        }
    };
    remove_files(trim(db, max_items)?);
    Ok(Some(captured))
}

/// Background watcher: reads the clipboard only when its sequence number changes.
pub fn start(db: Option<Arc<Db>>, config: Config) {
    let Some(db) = db else { return };
    let dir = images_dir();
    if let Err(e) = std::fs::create_dir_all(&dir) {
        log::warn!("clipboard folder unavailable: {e}");
    }
    std::thread::spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let mut last = unsafe { GetClipboardSequenceNumber() };
        loop {
            std::thread::sleep(POLL);
            let seq = unsafe { GetClipboardSequenceNumber() };
            if seq == last {
                continue;
            }
            last = seq;
            if !config.enabled.load(Ordering::Relaxed) {
                continue;
            }
            let want_images = config.images.load(Ordering::Relaxed);
            let max_items = config.max_items.load(Ordering::Relaxed);
            match capture(&db, &dir, want_images, max_items) {
                Ok(Some(c)) => {
                    if slint::invoke_from_event_loop(move || Island::with(|i| i.clipboard_captured(c))).is_err() {
                        return;
                    }
                }
                Ok(None) => {}
                Err(e) => log::debug!("clipboard capture skipped: {e}"),
            }
        }
    });
}

/// Run local Windows OCR on an image item in a worker thread, then copy recognized text to clipboard.
pub fn ocr_async(db: Arc<Db>, id: i64, lang: Language) {
    std::thread::spawn(move || {
        let res = (|| -> Result<String, String> {
            let (_, _, image) = get(&db, id)?;
            let path = image.ok_or_else(|| "item has no image".to_string())?;
            let text = ocr_png(Path::new(&path), lang)?;
            if text.trim().is_empty() {
                return Err(t(lang, "clip.ocrEmpty").to_string());
            }
            write_clipboard_text(&text, lang)?;
            Ok(text)
        })();
        let _ = slint::invoke_from_event_loop(move || Island::with(|i| i.clipboard_ocr_done(id, res)));
    });
}

// ---------- quick paste & drag-out ----------

/// Remember the active window before opening Quick Paste so `1`–`9` pastes into it.
pub fn remember_target(island: HWND) {
    let active = unsafe { GetForegroundWindow() };
    if !active.is_invalid() && active != island {
        QUICK_TARGET.store(active.0 as isize, Ordering::SeqCst);
    }
}

/// Allow or disallow the island window to take keyboard focus (toggles `WS_EX_NOACTIVATE`).
/// Hovering must keep `WS_EX_NOACTIVATE` on; Quick Paste and typing in Search turn it off briefly.
pub fn set_activatable(island: HWND, on: bool) {
    unsafe {
        let ex = GetWindowLongPtrW(island, GWL_EXSTYLE);
        let bit = WS_EX_NOACTIVATE.0 as isize;
        let want = if on { ex & !bit } else { ex | bit };
        if want != ex {
            SetWindowLongPtrW(island, GWL_EXSTYLE, want);
        }
        if on {
            let _ = SetForegroundWindow(island);
        }
    }
}

/// Closed Quick Paste without pasting: restore `WS_EX_NOACTIVATE` and hand keyboard back if still focused.
pub fn quick_cancel(island: HWND) {
    set_activatable(island, false);
    unsafe {
        if GetForegroundWindow() == island {
            let target = QUICK_TARGET.load(Ordering::SeqCst);
            if target != 0 {
                let _ = SetForegroundWindow(HWND(target as _));
            }
        }
    }
}

/// Copy `id` to the clipboard and paste (`Ctrl+V`) into the window remembered by `remember_target`.
pub fn quick_paste(db: Arc<Db>, island: HWND, id: i64, lang: Language) -> Result<(), String> {
    put_on_clipboard(&db, id, lang)?;
    set_activatable(island, false);
    let target = QUICK_TARGET.load(Ordering::SeqCst);
    std::thread::spawn(move || {
        if let Err(e) = paste_back(HWND(target as _), lang) {
            let _ = slint::invoke_from_event_loop(move || Island::with(|i| i.clipboard_error(e)));
        }
    });
    Ok(())
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(once(0)).collect()
}

fn mouse_input(flags: MOUSE_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT { dx: 0, dy: 0, mouseData: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 },
        },
    }
}

fn key_input(vk: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 },
        },
    }
}

fn paste_back(target: HWND, lang: Language) -> Result<(), String> {
    if !target.is_invalid() {
        let _ = unsafe { SetForegroundWindow(target) };
    }
    ctrl_v_once_active(target, lang)
}

fn paste_into(target: HWND, lang: Language) -> Result<(), String> {
    unsafe {
        SendInput(&[mouse_input(MOUSEEVENTF_LEFTDOWN), mouse_input(MOUSEEVENTF_LEFTUP)], size_of::<INPUT>() as i32);
    }
    ctrl_v_once_active(target, lang)
}

fn ctrl_v_once_active(target: HWND, lang: Language) -> Result<(), String> {
    const SETTLE: Duration = Duration::from_millis(120);
    let size = size_of::<INPUT>() as i32;
    let down = KEYBD_EVENT_FLAGS(0);
    unsafe {
        std::thread::sleep(SETTLE);
        if GetAncestor(GetForegroundWindow(), GA_ROOT) != target {
            return Err(t(lang, "clip.pasteFallback").to_string());
        }
        SendInput(
            &[
                key_input(VK_CONTROL, down),
                key_input(VK_V, down),
                key_input(VK_V, KEYEVENTF_KEYUP),
                key_input(VK_CONTROL, KEYEVENTF_KEYUP),
            ],
            size,
        );
    }
    Ok(())
}

fn window_exe(h: HWND) -> Option<String> {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let named = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(process);
        named.ok()?;
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }
}

fn ignores_dropped_text(exe: &str) -> bool {
    let name = exe.rsplit(['\\', '/']).next().unwrap_or(exe).to_ascii_lowercase();
    name.starts_with("whatsapp") || name.starts_with("discord")
}

fn paste_target() -> Option<HWND> {
    unsafe {
        let mut pt = POINT::default();
        GetCursorPos(&mut pt).ok()?;
        let root = GetAncestor(WindowFromPoint(pt), GA_ROOT);
        window_exe(root).filter(|e| ignores_dropped_text(e)).map(|_| root)
    }
}

#[implement(IDropSource)]
struct TextDragSource {
    cancelled: Rc<Cell<bool>>,
}

#[allow(non_snake_case)]
impl IDropSource_Impl for TextDragSource_Impl {
    fn QueryContinueDrag(&self, escape: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
        if escape.as_bool() {
            self.cancelled.set(true);
            DRAGDROP_S_CANCEL
        } else if keys.0 & MK_LBUTTON.0 == 0 {
            DRAGDROP_S_DROP
        } else {
            S_OK
        }
    }

    fn GiveFeedback(&self, _effect: DROPEFFECT) -> HRESULT {
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

unsafe fn run_drag(hwnd: isize, data: &IDataObject, source: Option<&IDropSource>, effects: DROPEFFECT) -> Result<(), String> {
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    DRAGGING_OUT.store(true, Ordering::SeqCst);
    let r = unsafe { SHDoDragDrop(Some(HWND(hwnd as _)), data, source, effects) };
    DRAGGING_OUT.store(false, Ordering::SeqCst);
    r.map_err(|e| e.to_string())?;
    Ok(())
}

fn drag_text(hwnd: isize, text: &str) -> Result<bool, String> {
    let utf16 = wide(text);
    unsafe {
        let bytes = utf16.len() * size_of::<u16>();
        let mem = GlobalAlloc(GMEM_MOVEABLE, bytes).map_err(|e| e.to_string())?;
        let dst = GlobalLock(mem) as *mut u16;
        if dst.is_null() {
            let _ = GlobalFree(Some(mem));
            return Err("GlobalLock failed".into());
        }
        std::ptr::copy_nonoverlapping(utf16.as_ptr(), dst, utf16.len());
        let _ = GlobalUnlock(mem);

        let data: IDataObject = match SHCreateDataObject(None, None, None::<&IDataObject>) {
            Ok(d) => d,
            Err(e) => {
                let _ = GlobalFree(Some(mem));
                return Err(e.to_string());
            }
        };
        let format = FORMATETC {
            cfFormat: CF_UNICODETEXT.0,
            ptd: std::ptr::null_mut(),
            dwAspect: DVASPECT_CONTENT.0,
            lindex: -1,
            tymed: TYMED_HGLOBAL.0 as u32,
        };
        let medium = STGMEDIUM {
            tymed: TYMED_HGLOBAL.0 as u32,
            u: STGMEDIUM_0 { hGlobal: mem },
            pUnkForRelease: std::mem::ManuallyDrop::new(None),
        };
        if let Err(e) = data.SetData(&format, &medium, true) {
            let _ = GlobalFree(Some(mem));
            return Err(e.to_string());
        }
        let cancelled = Rc::new(Cell::new(false));
        let source: IDropSource = TextDragSource { cancelled: cancelled.clone() }.into();
        run_drag(hwnd, &data, Some(&source), DROPEFFECT_COPY)?;
        Ok(!cancelled.get())
    }
}

fn drag_files(hwnd: isize, paths: &[String]) -> Result<(), String> {
    unsafe {
        let pidls: Vec<*mut ITEMIDLIST> = paths
            .iter()
            .map(|p| ILCreateFromPathW(PCWSTR(wide(p).as_ptr())))
            .filter(|p| !p.is_null())
            .collect();
        if pidls.is_empty() {
            return Err("file not found".into());
        }
        let ids: Vec<*const ITEMIDLIST> = pidls.iter().map(|p| *p as *const _).collect();
        let result = (|| -> Result<(), String> {
            let items: IShellItemArray = SHCreateShellItemArrayFromIDLists(&ids).map_err(|e| e.to_string())?;
            let data: IDataObject = items.BindToHandler(None, &BHID_DataObject).map_err(|e| e.to_string())?;
            run_drag(hwnd, &data, None, DROPEFFECT_COPY | DROPEFFECT_LINK)
        })();
        for p in pidls {
            ILFree(Some(p));
        }
        result
    }
}

/// Drag an item into another app (runs on the UI thread while the mouse button is held).
/// Text goes as `CF_UNICODETEXT`; images go as their stored PNG file.
pub fn drag_out(hwnd: isize, db: &Db, id: i64, lang: Language) -> Result<(), String> {
    let (kind, text, image) = get(db, id)?;
    match (kind, image) {
        (Kind::Image, Some(path)) => drag_files(hwnd, &[path]),
        _ => {
            if !drag_text(hwnd, &text)? {
                return Ok(());
            }
            let Some(target) = paste_target() else {
                return Ok(());
            };
            write_clipboard_text(&text, lang)?;
            paste_into(target, lang)
        }
    }
}

// ---------- UI view builders ----------

/// Load/cache thumbnails for any image items currently in `state.items` and drop stale entries.
pub fn sync_thumbs(state: &mut ClipboardState) {
    let keep: HashSet<String> = state.items.iter().filter_map(|i| i.image_path.clone()).collect();
    state.thumbs.retain(|k, _| keep.contains(k));
    for item in &state.items {
        if item.kind == Kind::Image {
            if let Some(path) = &item.image_path {
                if !state.thumbs.contains_key(path) {
                    if let Some(img) = load_thumb_image(Path::new(path)) {
                        state.thumbs.insert(path.clone(), img);
                    }
                }
            }
        }
    }
}

pub fn view(s: &Settings, state: &ClipboardState, now: i64) -> ClipboardView {
    let lang = s.language;
    let rows: Vec<ClipRow> = state
        .items
        .iter()
        .enumerate()
        .map(|(idx, item)| {
            let thumb = item.image_path.as_ref().and_then(|p| state.thumbs.get(p).cloned());
            ClipRow {
                id: item.id as i32,
                kind: item.kind.as_str().into(),
                text: if item.kind == Kind::Image {
                    item.text.clone()
                } else {
                    collapse_single_line(&item.text, ROW_PREVIEW_CHARS)
                }
                .into(),
                has_thumb: thumb.is_some(),
                thumb: thumb.unwrap_or_default(),
                pinned: item.pinned,
                ago: ago(item.created_at, lang, now).into(),
                copied: state.copied_id == Some(item.id),
                reading: state.reading_id == Some(item.id),
                quick_num: if state.quick && idx < 9 { (idx + 1) as i32 } else { 0 },
            }
        })
        .collect();
    let has_unpinned = state.items.iter().any(|i| !i.pinned);
    let empty = state.items.is_empty();
    let q = state.query.trim();
    ClipboardView {
        enabled: s.clipboard_enabled,
        quick: state.quick,
        has_unpinned,
        empty,
        has_query: !q.is_empty(),
        error: state.error.as_str().into(),
        items: ModelRc::new(VecModel::from(rows)),
        l_off: t(lang, "clip.off").into(),
        l_turn_on: t(lang, "common.turnOnInSettings").into(),
        l_search: t(lang, "clip.search").into(),
        l_clear: t(lang, "clip.clear").into(),
        l_clear_hint: t(lang, "clip.clearHint").into(),
        l_empty: t(lang, "clip.empty").into(),
        l_no_match: tv(lang, "clip.noMatch", &[("q", q)]).into(),
        l_copied: t(lang, "clip.copied").into(),
        l_pinned: t(lang, "clip.pinned").into(),
        l_pin: t(lang, "clip.pin").into(),
        l_unpin: t(lang, "clip.unpin").into(),
        l_ocr: t(lang, "clip.ocr").into(),
        l_delete: t(lang, "clip.delete").into(),
        l_quick_hint: t(lang, "clip.quickHint").into(),
    }
}

pub fn toast_view(lang: Language, c: Option<&Captured>) -> ToastView {
    let Some(c) = c else {
        return ToastView::default();
    };
    let (icon, text) = match c.kind {
        Kind::Image => ("image", tv(lang, "toast.copiedImage", &[("size", &c.preview)])),
        Kind::Text | Kind::Url => (
            "copy",
            if c.preview.is_empty() { t(lang, "toast.copied").to_string() } else { c.preview.clone() },
        ),
    };
    ToastView { active: true, icon: icon.into(), text: text.into() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Language::{En, Id};
    use slint::Model;

    #[test]
    fn preview_collapses_whitespace_and_caps_length() {
        assert_eq!(preview("  hello\nworld"), "hello world");
        assert_eq!(preview("Line 1\nLine 2\nLine 3"), "Line 1 Line 2 Line 3");
        assert_eq!(preview("  a\r\n\t\tb   \n  c\t "), "a b c");
        assert_eq!(preview("   \r\n\t  "), "");
        let exact = "x".repeat(80);
        assert_eq!(preview(&exact), exact);
        let long = "x".repeat(100);
        assert_eq!(preview(&long).chars().count(), 81);
        assert!(preview(&long).ends_with('\u{2026}'));
        // Never leave a trailing space right before the ellipsis.
        let boundary = format!("{} next", "a".repeat(79));
        assert_eq!(preview(&boundary), format!("{}\u{2026}", "a".repeat(79)));
    }

    #[test]
    fn multiline_item_displays_single_line_while_db_keeps_raw_text() {
        let db = crate::db::memory();
        let raw = "Line 1\r\n\tLine 2\n\n  Line 3";
        record(&db, Kind::Text, raw, &hash_of(Kind::Text, raw.as_bytes()), None).unwrap();

        let items = list(&db, "").unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].text, raw);
        let (_, stored, _) = get(&db, items[0].id).unwrap();
        assert_eq!(stored, raw);

        let st = ClipboardState { items, ..ClipboardState::default() };
        let v = view(&Settings::default(), &st, 1_000_000);
        let row = v.items.row_data(0).unwrap();
        assert_eq!(row.text.as_str(), "Line 1 Line 2 Line 3");
        assert!(!row.text.contains('\n') && !row.text.contains('\r') && !row.text.contains('\t'));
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
    fn quick_index_maps_1_to_9_and_rejects_modifiers() {
        assert_eq!(quick_index("1", false, false, false), Some(0));
        assert_eq!(quick_index("9", false, false, false), Some(8));
        assert_eq!(quick_index("0", false, false, false), None);
        assert_eq!(quick_index("a", false, false, false), None);
        assert_eq!(quick_index("1", true, true, false), None);
        assert_eq!(quick_index("2", false, false, true), None);
    }

    #[test]
    fn ago_formats_compact_times_in_both_languages() {
        let now = 1_000_000;
        assert_eq!(ago(now - 5, En, now), "now");
        assert_eq!(ago(now - 5, Id, now), "barusan");
        assert_eq!(ago(now - 120, En, now), "2m");
        assert_eq!(ago(now - 7200, Id, now), "2j");
        assert_eq!(ago(now - 7200, En, now), "2h");
        assert_eq!(ago(now - 3 * 86400, En, now), "3d");
        assert_eq!(ago(now - 3 * 86400, Id, now), "3h");
        // Clock skew (item from the "future") never shows a negative.
        assert_eq!(ago(now + 50, En, now), "now");
    }

    #[test]
    fn dedupes_trims_unpinned_pins_deletes_and_clears() {
        let db = crate::db::memory();
        for i in 0..5 {
            let t = format!("item {i}");
            record(&db, Kind::Text, &t, &hash_of(Kind::Text, t.as_bytes()), None).unwrap();
        }
        // Copying the same text again moves it up instead of duplicating.
        record(&db, Kind::Text, "item 0", &hash_of(Kind::Text, b"item 0"), None).unwrap();
        assert_eq!(list(&db, "").unwrap().len(), 5);

        let item1_id = list(&db, "item 1").unwrap()[0].id;
        set_pinned(&db, item1_id, true).unwrap();
        trim(&db, 2).unwrap();
        let left = list(&db, "").unwrap();
        assert_eq!(left.len(), 3, "2 newest unpinned + 1 pinned");
        assert!(left[0].pinned);
        assert_eq!(left[0].id, item1_id);

        // LIKE wildcards in the query are literal.
        assert!(list(&db, "%").unwrap().is_empty());

        // Clear unpinned keeps pinned items.
        clear(&db, false).unwrap();
        let after_clear = list(&db, "").unwrap();
        assert_eq!(after_clear.len(), 1);
        assert_eq!(after_clear[0].id, item1_id);

        // Delete removes the pinned item too.
        delete(&db, item1_id).unwrap();
        assert!(list(&db, "").unwrap().is_empty());
    }

    #[test]
    fn clear_with_include_pinned_removes_image_files() {
        let dir = std::env::temp_dir().join(format!("keby-clip-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p1 = dir.join("a.png");
        let p2 = dir.join("b.png");
        std::fs::write(&p1, b"x").unwrap();
        std::fs::write(&p2, b"y").unwrap();

        let db = crate::db::memory();
        record(&db, Kind::Image, "10×10", "h1", Some(&p1)).unwrap();
        record(&db, Kind::Image, "20×20", "h2", Some(&p2)).unwrap();
        let id1 = list(&db, "").unwrap().into_iter().find(|i| i.text == "10×10").unwrap().id;
        set_pinned(&db, id1, true).unwrap();

        clear(&db, false).unwrap();
        assert!(p1.exists(), "pinned image file stays");
        assert!(!p2.exists(), "unpinned image file removed");

        clear(&db, true).unwrap();
        assert!(!p1.exists(), "include_pinned removes pinned image file too");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn ignores_dropped_text_only_for_whatsapp_and_discord() {
        assert!(ignores_dropped_text(r"C:\Program Files\WindowsApps\5319275A.WhatsAppDesktop\WhatsApp.Root.exe"));
        assert!(ignores_dropped_text(r"C:\Users\x\AppData\Local\Discord\app-1.0\Discord.exe"));
        assert!(ignores_dropped_text("DiscordPTB.exe"));
        assert!(!ignores_dropped_text(r"C:\Windows\notepad.exe"));
        assert!(!ignores_dropped_text(r"C:\Discord\chrome.exe"));
    }

    #[test]
    fn wic_png_roundtrip_and_dib_conversion() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let px = vec![10, 20, 30, 255, 40, 50, 60, 128];
        let png = encode_png(&px, 2, 1).unwrap();
        assert_eq!(&png[1..4], b"PNG");
        let (w, h, back) = decode_rgba(&png, false).unwrap();
        assert_eq!((w, h, back), (2, 1, px));

        // 2x2 BGRA -> bottom-up DIB -> BMP -> decode back matches.
        let bgra = vec![
            1, 2, 3, 0, 4, 5, 6, 0, // top row
            7, 8, 9, 0, 10, 11, 12, 0, // bottom row
        ];
        let dib = bgra_to_dib(&bgra, 2, 2);
        let bmp = dib_to_bmp(&dib).unwrap();
        let (dw, dh, decoded) = decode_rgba(&bmp, true).unwrap();
        assert_eq!((dw, dh), (2, 2));
        // Zeroed alpha on CF_DIB is lifted to 255, and B/R channels are swapped to RGBA.
        assert_eq!(&decoded[0..4], &[3, 2, 1, 255]);
        assert_eq!(&decoded[8..12], &[9, 8, 7, 255]);
    }

    #[test]
    fn ocr_reads_text_and_finds_none_in_a_blank_image() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let sample = include_bytes!("../../src-tauri/src/testdata/ocr-hello.png");
        let read = ocr_bytes(sample, En).unwrap();
        assert!(read.contains("Keby Island"), "{read:?}");
        assert!(read.contains('\n'), "{read:?}");

        let blank = encode_png(&vec![255; 200 * 100 * 4], 200, 100).unwrap();
        assert!(ocr_bytes(&blank, En).unwrap().trim().is_empty());
    }

    #[test]
    fn view_populates_quick_numbers_and_toast_in_both_languages() {
        let s = Settings { language: Id, ..Settings::default() };
        let mut st = ClipboardState::default();
        for i in 1..=11 {
            st.items.push(ClipItem {
                id: i,
                kind: if i == 1 { Kind::Url } else { Kind::Text },
                text: if i == 1 { "https://keby.dev".into() } else { format!("clip {i}") },
                image_path: None,
                pinned: i == 1,
                created_at: 1_000_000,
            });
        }
        st.quick = true;
        st.copied_id = Some(2);
        let v = view(&s, &st, 1_000_060);
        assert!(v.enabled && v.quick && v.has_unpinned && !v.empty);
        assert_eq!(v.items.row_count(), 11);
        assert_eq!(v.items.row_data(0).unwrap().quick_num, 1);
        assert_eq!(v.items.row_data(0).unwrap().kind, "url");
        assert_eq!(v.items.row_data(1).unwrap().copied, true);
        assert_eq!(v.items.row_data(8).unwrap().quick_num, 9);
        assert_eq!(v.items.row_data(9).unwrap().quick_num, 0);

        let img_toast = toast_view(Id, Some(&Captured { kind: Kind::Image, preview: "800×600".into() }));
        assert!(img_toast.active);
        assert_eq!(img_toast.icon, "image");
        assert_eq!(img_toast.text, "Gambar ke-copy · 800×600");

        let txt_toast = toast_view(En, Some(&Captured { kind: Kind::Text, preview: "hello".into() }));
        assert!(txt_toast.active && txt_toast.icon == "copy" && txt_toast.text == "hello");
    }
}
