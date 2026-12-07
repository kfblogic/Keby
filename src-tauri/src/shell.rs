//! Windows Shell helpers: thumbnails and dragging files or text out to other apps.
//! Files are never opened or executed; the Shell reads them only to render
//! the same thumbnail/icon Explorer shows.

use std::{
    cell::Cell,
    iter::once,
    rc::Rc,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use windows::{
    core::{implement, BOOL, HRESULT, PCWSTR, PWSTR},
    Win32::{
        Foundation::{
            CloseHandle, GlobalFree, DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, HWND, POINT,
            S_OK, SIZE,
        },
        Graphics::Gdi::{
            DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO,
            BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HGDIOBJ,
        },
        System::{
            Com::{
                CoInitializeEx, IDataObject, COINIT_APARTMENTTHREADED, DVASPECT_CONTENT, FORMATETC,
                STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL,
            },
            Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE},
            Ole::{
                IDropSource, IDropSource_Impl, CF_UNICODETEXT, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK,
            },
            SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS},
            Threading::{
                OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            },
        },
        UI::Input::KeyboardAndMouse::{
            SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
            MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEINPUT, MOUSE_EVENT_FLAGS, VIRTUAL_KEY, VK_CONTROL, VK_V,
        },
        UI::WindowsAndMessaging::{
            GetAncestor, GetCursorPos, GetForegroundWindow, GetWindowThreadProcessId, SetForegroundWindow,
            WindowFromPoint, GA_ROOT,
        },
        UI::Shell::{
            BHID_DataObject, Common::ITEMIDLIST, ILCreateFromPathW, ILFree, IShellItemArray,
            IShellItemImageFactory, SHCreateItemFromParsingName,
            SHCreateDataObject, SHCreateShellItemArrayFromIDLists, SHDoDragDrop,
            SIIGBF_RESIZETOFIT,
        },
    },
};

use crate::error::{AppError, AppResult};

/// True while we are the drag source, so our own drop target ignores it.
pub static DRAGGING_OUT: AtomicBool = AtomicBool::new(false);

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(once(0)).collect()
}

/// Explorer-style thumbnail (or icon for files without one) as PNG bytes.
/// Call from a worker thread: extraction of large videos/PDFs can be slow.
pub fn thumbnail_png(path: &str, px: i32) -> AppResult<Vec<u8>> {
    unsafe {
        // Per-thread COM init; S_FALSE (already initialized) is fine.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let w = wide(path);
        let factory: IShellItemImageFactory = SHCreateItemFromParsingName(PCWSTR(w.as_ptr()), None)?;
        let hbmp = factory.GetImage(SIZE { cx: px, cy: px }, SIIGBF_RESIZETOFIT)?;
        let obj = HGDIOBJ(hbmp.0);

        let mut bm = BITMAP::default();
        GetObjectW(obj, size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as *mut _));
        let (width, height) = (bm.bmWidth, bm.bmHeight);

        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height, // top-down rows
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut px_buf = vec![0u8; (width * height * 4) as usize];
        let hdc = GetDC(None);
        let rows = GetDIBits(hdc, hbmp, 0, height as u32, Some(px_buf.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
        ReleaseDC(None, hdc);
        let _ = DeleteObject(obj);
        if rows == 0 {
            return Err(AppError::Invalid(crate::error::tr("thumbnail unavailable", "thumbnail nggak tersedia")));
        }

        bgra_premultiplied_to_rgba(&mut px_buf);
        encode_png(&px_buf, width as u32, height as u32)
    }
}

/// First page of a PDF as PNG bytes, rendered by Windows' own PDF engine
/// (Explorer often has no PDF thumbnail handler, so the Shell gives up).
/// Blocking: call from a worker thread.
pub fn pdf_thumbnail_png(path: &str, px: u32) -> AppResult<Vec<u8>> {
    use windows::{
        core::HSTRING,
        Data::Pdf::{PdfDocument, PdfPageRenderOptions},
        Storage::{
            StorageFile,
            Streams::{DataReader, InMemoryRandomAccessStream},
        },
    };
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path))?.join()?;
    let doc = PdfDocument::LoadFromFileAsync(&file)?.join()?;
    if doc.PageCount()? == 0 {
        return Err(AppError::NotFound);
    }
    let page = doc.GetPage(0)?;
    let size = page.Size()?;
    let opts = PdfPageRenderOptions::new()?;
    // Fit the longer side to `px`; the other follows the page's aspect.
    if size.Height > size.Width {
        opts.SetDestinationHeight(px)?;
    } else {
        opts.SetDestinationWidth(px)?;
    }
    let stream = InMemoryRandomAccessStream::new()?;
    page.RenderWithOptionsToStreamAsync(&stream, &opts)?.join()?; // PNG by default
    let len = stream.Size()? as u32;
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    reader.LoadAsync(len)?.join()?;
    let mut png = vec![0u8; len as usize];
    reader.ReadBytes(&mut png)?;
    Ok(png)
}

/// Text in a PNG, line by line, using Windows' built-in OCR (local; nothing leaves the PC).
/// Empty when the image has no text. Blocks: call from a worker thread.
pub fn ocr_png(path: &str) -> AppResult<String> {
    use windows::{
        core::HSTRING,
        Graphics::Imaging::{BitmapDecoder, BitmapPixelFormat, SoftwareBitmap},
        Media::Ocr::OcrEngine,
        Storage::{FileAccessMode, StorageFile},
    };
    let engine = OcrEngine::TryCreateFromUserProfileLanguages().map_err(|_| {
        AppError::Invalid(crate::error::tr(
            "Windows has no text recognition for your languages. Add a language with OCR in Windows Settings",
            "Windows belum punya pengenal teks untuk bahasamu. Tambahkan bahasa dengan OCR di Pengaturan Windows",
        ))
    })?;
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path))?.join()?;
    let stream = file.OpenAsync(FileAccessMode::Read)?.join()?;
    let decoder = BitmapDecoder::CreateAsync(&stream)?.join()?;
    let max = OcrEngine::MaxImageDimension()?;
    if decoder.PixelWidth()? > max || decoder.PixelHeight()? > max {
        return Err(AppError::Invalid(crate::error::tr(
            "This image is too big to read",
            "Gambar ini terlalu besar buat dibaca",
        )));
    }
    let bitmap = SoftwareBitmap::Convert(&decoder.GetSoftwareBitmapAsync()?.join()?, BitmapPixelFormat::Bgra8)?;
    let lines = engine.RecognizeAsync(&bitmap)?.join()?.Lines()?;
    let lines = lines.into_iter().map(|l| Ok(l.Text()?.to_string())).collect::<AppResult<Vec<_>>>()?;
    Ok(lines.join("\n"))
}

/// Shell bitmaps are BGRA with premultiplied alpha; images without an alpha
/// channel (JPEG thumbnails) come back with alpha = 0 everywhere.
fn bgra_premultiplied_to_rgba(buf: &mut [u8]) {
    let opaque = buf.chunks_exact(4).all(|p| p[3] == 0);
    for p in buf.chunks_exact_mut(4) {
        p.swap(0, 2);
        if opaque {
            p[3] = 255;
        } else if p[3] > 0 && p[3] < 255 {
            let a = p[3] as u32;
            for c in &mut p[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
}

pub fn encode_png(rgba: &[u8], w: u32, h: u32) -> AppResult<Vec<u8>> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().map_err(|e| AppError::Invalid(e.to_string()))?;
    writer.write_image_data(rgba).map_err(|e| AppError::Invalid(e.to_string()))?;
    writer.finish().map_err(|e| AppError::Invalid(e.to_string()))?;
    Ok(out)
}

/// Decode one of our own RGBA8 PNGs back to (width, height, rgba).
pub fn decode_png(bytes: &[u8]) -> AppResult<(u32, u32, Vec<u8>)> {
    let bad = |e: String| AppError::Invalid(format!("image unreadable: {e}"));
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes)).read_info().map_err(|e| bad(e.to_string()))?;
    let mut buf = vec![0; reader.output_buffer_size().ok_or_else(|| bad("too large".into()))?];
    let info = reader.next_frame(&mut buf).map_err(|e| bad(e.to_string()))?;
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return Err(bad(format!("unexpected format {:?}/{:?}", info.color_type, info.bit_depth)));
    }
    buf.truncate(info.buffer_size());
    Ok((info.width, info.height, buf))
}

unsafe fn run_drag(hwnd: isize, data: &IDataObject, source: Option<&IDropSource>, effects: DROPEFFECT) -> AppResult<()> {
    DRAGGING_OUT.store(true, Ordering::SeqCst);
    let r = unsafe { SHDoDragDrop(Some(HWND(hwnd as _)), data, source, effects) };
    DRAGGING_OUT.store(false, Ordering::SeqCst);
    r?;
    Ok(())
}

/// Standard drag loop that also remembers Esc, so a cancel can be told from a drop.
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

/// Full path of the program that owns `h`.
pub fn window_exe(h: HWND) -> Option<String> {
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

/// These accept the drop but ignore outside text, so the text has to be pasted instead.
fn ignores_dropped_text(exe: &str) -> bool {
    let name = exe.rsplit(['\\', '/']).next().unwrap_or(exe).to_ascii_lowercase();
    name.starts_with("whatsapp") || name.starts_with("discord")
}

/// The window under the cursor, when it needs `paste_into`.
pub fn paste_target() -> Option<HWND> {
    unsafe {
        let mut pt = POINT::default();
        GetCursorPos(&mut pt).ok()?;
        let root = GetAncestor(WindowFromPoint(pt), GA_ROOT);
        window_exe(root).filter(|e| ignores_dropped_text(e)).map(|_| root)
    }
}

fn mouse(flags: MOUSE_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT { dx: 0, dy: 0, mouseData: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 },
        },
    }
}

fn key(vk: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 },
        },
    }
}

/// Click where the item was dropped (activates `target` and focuses its text box), then Ctrl+V.
/// The clipboard must already hold the text. Never types into any window but `target`.
pub fn paste_into(target: HWND) -> AppResult<()> {
    unsafe {
        SendInput(&[mouse(MOUSEEVENTF_LEFTDOWN), mouse(MOUSEEVENTF_LEFTUP)], size_of::<INPUT>() as i32);
    }
    ctrl_v_once_active(target)
}

/// Give `target` the keyboard back and Ctrl+V. Same clipboard rule as `paste_into`.
pub fn paste_back(target: HWND) -> AppResult<()> {
    let _ = unsafe { SetForegroundWindow(target) };
    ctrl_v_once_active(target)
}

fn ctrl_v_once_active(target: HWND) -> AppResult<()> {
    const SETTLE: Duration = Duration::from_millis(120);
    let size = size_of::<INPUT>() as i32;
    let down = KEYBD_EVENT_FLAGS(0);
    unsafe {
        std::thread::sleep(SETTLE);
        if GetAncestor(GetForegroundWindow(), GA_ROOT) != target {
            return Err(AppError::Invalid(crate::error::tr(
                "Text copied, press Ctrl+V to paste",
                "Teks sudah disalin, tekan Ctrl+V buat paste",
            ).to_string()));
        }
        SendInput(
            &[key(VK_CONTROL, down), key(VK_V, down), key(VK_V, KEYEVENTF_KEYUP), key(VK_CONTROL, KEYEVENTF_KEYUP)],
            size,
        );
    }
    Ok(())
}

/// Drag `text` into another app as CF_UNICODETEXT (blocks until the user drops).
/// Must run on the UI thread while the mouse button is held.
/// Returns false if the drag was cancelled with Esc.
pub fn drag_text(hwnd: isize, text: &str) -> AppResult<bool> {
    let utf16 = wide(text);
    unsafe {
        let bytes = utf16.len() * size_of::<u16>();
        let mem = GlobalAlloc(GMEM_MOVEABLE, bytes)?;
        let dst = GlobalLock(mem) as *mut u16;
        if dst.is_null() {
            let _ = GlobalFree(Some(mem));
            return Err(windows::core::Error::from_thread().into());
        }
        std::ptr::copy_nonoverlapping(utf16.as_ptr(), dst, utf16.len());
        let _ = GlobalUnlock(mem);

        let data: IDataObject = match SHCreateDataObject(None, None, None::<&IDataObject>) {
            Ok(d) => d,
            Err(e) => {
                let _ = GlobalFree(Some(mem));
                return Err(e.into());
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
        // fRelease = true: the data object owns `mem` once this succeeds.
        if let Err(e) = data.SetData(&format, &medium, true) {
            let _ = GlobalFree(Some(mem));
            return Err(e.into());
        }
        let cancelled = Rc::new(Cell::new(false));
        let source: IDropSource = TextDragSource { cancelled: cancelled.clone() }.into();
        run_drag(hwnd, &data, Some(&source), DROPEFFECT_COPY)?;
        Ok(!cancelled.get())
    }
}

/// Start an Explorer-style drag of `paths` (blocks until the user drops).
/// Must run on the UI thread while the mouse button is held.
/// Only COPY/LINK are offered: the target can never move (and so delete) the originals.
pub fn drag_out(hwnd: isize, paths: &[String]) -> AppResult<()> {
    unsafe {
        let pidls: Vec<*mut ITEMIDLIST> = paths
            .iter()
            .map(|p| ILCreateFromPathW(PCWSTR(wide(p).as_ptr())))
            .filter(|p| !p.is_null())
            .collect();
        if pidls.is_empty() {
            return Err(AppError::NotFound);
        }
        let ids: Vec<*const ITEMIDLIST> = pidls.iter().map(|p| *p as *const _).collect();
        let result = (|| -> AppResult<()> {
            let items: IShellItemArray = SHCreateShellItemArrayFromIDLists(&ids)?;
            let data: IDataObject = items.BindToHandler(None, &BHID_DataObject)?;
            run_drag(hwnd, &data, None, DROPEFFECT_COPY | DROPEFFECT_LINK)
        })();
        for p in pidls {
            ILFree(Some(p));
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_whatsapp_and_discord_get_pasted() {
        assert!(ignores_dropped_text(r"C:\Program Files\WindowsApps\5319275A.WhatsAppDesktop\WhatsApp.Root.exe"));
        assert!(ignores_dropped_text(r"C:\Users\x\AppData\Local\Discord\app-1.0\Discord.exe"));
        assert!(ignores_dropped_text("DiscordPTB.exe"));
        assert!(!ignores_dropped_text(r"C:\Windows\notepad.exe"));
        assert!(!ignores_dropped_text(r"C:\Discord\chrome.exe"));
    }

    #[test]
    fn converts_bgra_and_fixes_alphaless_bitmaps() {
        let mut opaque = vec![10, 20, 30, 0];
        bgra_premultiplied_to_rgba(&mut opaque);
        assert_eq!(opaque, vec![30, 20, 10, 255]);

        // 50% alpha, premultiplied: 64 -> 128.
        let mut half = vec![64, 64, 64, 128];
        bgra_premultiplied_to_rgba(&mut half);
        assert_eq!(half, vec![128, 128, 128, 128]);
    }

    #[test]
    fn png_roundtrip() {
        let px = vec![1, 2, 3, 255, 4, 5, 6, 128];
        let (w, h, back) = decode_png(&encode_png(&px, 2, 1).unwrap()).unwrap();
        assert_eq!((w, h, back), (2, 1, px));
    }

    #[test]
    fn ocr_reads_text_and_finds_none_in_a_blank_image() {
        let dir = std::env::temp_dir().join(format!("keby-ocr-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let text = dir.join("text.png");
        std::fs::write(&text, include_bytes!("testdata/ocr-hello.png")).unwrap();
        let blank = dir.join("blank.png");
        std::fs::write(&blank, encode_png(&[255; 200 * 100 * 4], 200, 100).unwrap()).unwrap();

        let read = ocr_png(text.to_str().unwrap()).unwrap();
        assert!(read.contains("Keby Island"), "{read:?}");
        assert!(read.contains('\n'), "{read:?}"); // lines stay separate
        assert!(ocr_png(blank.to_str().unwrap()).unwrap().trim().is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn thumbnail_of_real_file_is_png() {
        let exe = std::env::current_exe().unwrap();
        let png = thumbnail_png(exe.to_str().unwrap(), 64).unwrap();
        assert_eq!(&png[1..4], b"PNG");
    }
}
