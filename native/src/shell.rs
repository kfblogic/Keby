//! Windows Shell helpers for the Shelf: revealing files in Explorer, rendering
//! Shell / PDF thumbnails off the UI thread, and dragging files out to other apps.
//!
//! Shelf files are never opened or executed; the Shell only reads them to render
//! thumbnails/icons, and drag-out offers COPY/LINK only so targets cannot move
//! (or delete) the originals.

use std::{
    iter::once,
    os::windows::process::CommandExt,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
use windows::{
    core::{HSTRING, PCWSTR},
    Data::Pdf::{PdfDocument, PdfPageRenderOptions},
    Graphics::Imaging::{
        BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, BitmapTransform, ColorManagementMode,
        ExifOrientationMode,
    },
    Storage::{
        StorageFile,
        Streams::InMemoryRandomAccessStream,
    },
    Win32::{
        Foundation::{HWND, SIZE},
        Graphics::Gdi::{
            DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO,
            BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HGDIOBJ,
        },
        System::{
            Com::{CoInitializeEx, IDataObject, COINIT_APARTMENTTHREADED},
            Ole::{DROPEFFECT_COPY, DROPEFFECT_LINK},
        },
        UI::Shell::{
            BHID_DataObject, Common::ITEMIDLIST, ILCreateFromPathW, ILFree, IShellItemArray,
            IShellItemImageFactory, SHCreateItemFromParsingName,
            SHCreateShellItemArrayFromIDLists, SHDoDragDrop, SIIGBF_ICONONLY, SIIGBF_RESIZETOFIT,
        },
    },
};

/// True while the shelf is the active OLE drag source, so our own drop target
/// and hover-leave handler ignore the drag passing over the island.
pub static DRAGGING_OUT: AtomicBool = AtomicBool::new(false);

/// True while either the shelf or the clipboard is dragging an item out.
pub fn is_dragging_out() -> bool {
    DRAGGING_OUT.load(Ordering::SeqCst) || crate::clipboard::DRAGGING_OUT.load(Ordering::SeqCst)
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(once(0)).collect()
}

/// Opens Windows Explorer with `path` selected. Never opens or executes the file.
pub fn reveal_in_explorer(path: &str) -> Result<(), String> {
    if path.is_empty() || !Path::new(path).exists() {
        return Err("file not found".into());
    }
    // explorer.exe parses /select, itself: the path must stay quoted inside the arg.
    std::process::Command::new("explorer.exe")
        .raw_arg(format!("/select,\"{path}\""))
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Explorer-style thumbnail (or icon for files without a preview) as straight RGBA8.
/// Blocking: call from a worker thread.
pub fn thumbnail_rgba(path: &str, px: i32) -> Result<(u32, u32, Vec<u8>), String> {
    let px = px.clamp(16, 256);
    unsafe {
        // Per-thread COM init; S_FALSE (already initialized) is fine.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let w = wide(path);
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(PCWSTR(w.as_ptr()), None).map_err(|e| e.to_string())?;
        let hbmp = factory
            .GetImage(SIZE { cx: px, cy: px }, SIIGBF_RESIZETOFIT)
            .or_else(|_| factory.GetImage(SIZE { cx: px, cy: px }, SIIGBF_RESIZETOFIT | SIIGBF_ICONONLY))
            .map_err(|e| e.to_string())?;
        let obj = HGDIOBJ(hbmp.0);

        let mut bm = BITMAP::default();
        GetObjectW(obj, size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as *mut _));
        let (width, height) = (bm.bmWidth, bm.bmHeight);
        if width <= 0 || height <= 0 {
            let _ = DeleteObject(obj);
            return Err("empty thumbnail bitmap".into());
        }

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
        let rows = GetDIBits(
            hdc,
            hbmp,
            0,
            height as u32,
            Some(px_buf.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, hdc);
        let _ = DeleteObject(obj);
        if rows == 0 {
            return Err("thumbnail unavailable".into());
        }

        bgra_premultiplied_to_rgba(&mut px_buf);
        Ok((width as u32, height as u32, px_buf))
    }
}

/// First page of a PDF rendered via `Windows.Data.Pdf` into straight RGBA8.
/// Explorer often has no PDF thumbnail handler, so we try Windows' own PDF engine first.
/// Blocking: call from a worker thread.
pub fn pdf_thumbnail_rgba(path: &str, px: u32) -> Result<(u32, u32, Vec<u8>), String> {
    let path = path.to_string();
    let px = px.clamp(16, 256);
    // WinRT `IAsyncOperation::join()` requires an MTA thread; running in a fresh
    // thread avoids `E_PENDING` (0x8000000A) if the caller thread initialized STA for Shell COM.
    std::thread::spawn(move || pdf_thumbnail_rgba_mta(&path, px))
        .join()
        .map_err(|_| "pdf thumbnail thread panicked".to_string())?
}

fn pdf_thumbnail_rgba_mta(path: &str, px: u32) -> Result<(u32, u32, Vec<u8>), String> {
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path))
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|e| e.to_string())?;
    let doc = PdfDocument::LoadFromFileAsync(&file)
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|e| e.to_string())?;
    if doc.PageCount().map_err(|e| e.to_string())? == 0 {
        return Err("pdf has no pages".into());
    }
    let page = doc.GetPage(0).map_err(|e| e.to_string())?;
    let size = page.Size().map_err(|e| e.to_string())?;
    let opts = PdfPageRenderOptions::new().map_err(|e| e.to_string())?;
    if size.Height > size.Width {
        opts.SetDestinationHeight(px).map_err(|e| e.to_string())?;
    } else {
        opts.SetDestinationWidth(px).map_err(|e| e.to_string())?;
    }
    let stream = InMemoryRandomAccessStream::new().map_err(|e| e.to_string())?;
    page.RenderWithOptionsToStreamAsync(&stream, &opts)
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|e| e.to_string())?;
    stream.Seek(0).map_err(|e| e.to_string())?;

    let decoder = BitmapDecoder::CreateAsync(&stream)
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|e| e.to_string())?;
    let w = decoder.PixelWidth().map_err(|e| e.to_string())?;
    let h = decoder.PixelHeight().map_err(|e| e.to_string())?;
    if w == 0 || h == 0 {
        return Err("empty pdf render".into());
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
    let rgba = data.DetachPixelData().map_err(|e| e.to_string())?.to_vec();
    if rgba.len() != (w * h * 4) as usize {
        return Err("pdf pixel buffer size mismatch".into());
    }
    Ok((w, h, rgba))
}

/// Renders a thumbnail for any file: PDFs try `Windows.Data.Pdf` first and fall
/// back to the Shell thumbnail/icon; everything else uses the Shell directly.
pub fn file_thumbnail_rgba(path: &str, px: i32) -> Result<(u32, u32, Vec<u8>), String> {
    if !Path::new(path).exists() {
        return Err("file not found".into());
    }
    let px = px.clamp(16, 256);
    if path.to_ascii_lowercase().ends_with(".pdf") {
        if let Ok(img) = pdf_thumbnail_rgba(path, px as u32) {
            return Ok(img);
        }
    }
    thumbnail_rgba(path, px)
}

/// Converts a straight RGBA8 buffer into a Slint `Image` (call on UI thread).
pub fn rgba_to_image(width: u32, height: u32, rgba: &[u8]) -> Option<Image> {
    if width == 0 || height == 0 || rgba.len() != (width as usize) * (height as usize) * 4 {
        return None;
    }
    Some(Image::from_rgba8(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(rgba, width, height)))
}

/// Shell bitmaps are BGRA with premultiplied alpha; images without an alpha
/// channel (such as JPEG thumbnails) come back with alpha = 0 everywhere.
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

/// Start an Explorer-style drag of `paths` out to another app (blocks until drop).
/// Must run on the UI thread while the left mouse button is held.
/// Only COPY/LINK are offered: the target can never move (and delete) the originals.
pub fn drag_out_files(hwnd: isize, paths: &[String]) -> Result<(), String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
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
            let items: IShellItemArray =
                SHCreateShellItemArrayFromIDLists(&ids).map_err(|e| e.to_string())?;
            let data: IDataObject =
                items.BindToHandler(None, &BHID_DataObject).map_err(|e| e.to_string())?;
            DRAGGING_OUT.store(true, Ordering::SeqCst);
            let r = SHDoDragDrop(
                Some(HWND(hwnd as _)),
                &data,
                None,
                DROPEFFECT_COPY | DROPEFFECT_LINK,
            );
            DRAGGING_OUT.store(false, Ordering::SeqCst);
            r.map_err(|e| e.to_string())?;
            Ok(())
        })();
        for p in pidls {
            ILFree(Some(p));
        }
        result
    }
}

/// Human-readable file size (empty for folders or unknown sizes).
pub fn format_size(size: Option<u64>, is_dir: bool) -> String {
    if is_dir {
        return String::new();
    }
    let Some(b) = size else {
        return String::new();
    };
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let f = b as f64;
    if b < 1024 {
        format!("{b} B")
    } else if f < MB {
        format!("{:.1} KB", f / KB)
    } else if f < GB {
        format!("{:.1} MB", f / MB)
    } else {
        format!("{:.1} GB", f / GB)
    }
}

/// Short uppercase extension badge (up to 4 ASCII chars) for fallback tiles.
pub fn file_ext(name: &str, is_dir: bool) -> String {
    if is_dir {
        return String::new();
    }
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    let clean: String = ext
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(4)
        .collect();
    clean.to_ascii_uppercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Minimal valid 1-page PDF (100x100 pt blank page) with accurate xref offsets.
    fn minimal_pdf() -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"%PDF-1.4\n");
        let objs: &[&[u8]] = &[
            b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n",
            b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n",
            b"3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>\nendobj\n",
        ];
        let mut offsets = Vec::new();
        for obj in objs {
            offsets.push(out.len());
            out.extend_from_slice(obj);
        }
        let xref = out.len();
        out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
        for off in offsets {
            out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(
            format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1)
                .as_bytes(),
        );
        out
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
    fn formats_file_sizes_and_extensions() {
        assert_eq!(format_size(Some(0), false), "0 B");
        assert_eq!(format_size(Some(512), false), "512 B");
        assert_eq!(format_size(Some(1536), false), "1.5 KB");
        assert_eq!(format_size(Some(2 * 1024 * 1024), false), "2.0 MB");
        assert_eq!(format_size(Some(3 * 1024 * 1024 * 1024), false), "3.0 GB");
        assert_eq!(format_size(Some(4096), true), "");
        assert_eq!(format_size(None, false), "");

        assert_eq!(file_ext("report.pdf", false), "PDF");
        assert_eq!(file_ext("archive.tar.gz", false), "GZ");
        assert_eq!(file_ext("photo.jpeg", false), "JPEG");
        assert_eq!(file_ext("long.extension", false), "EXTE");
        assert_eq!(file_ext("folder.d", true), "");
        assert_eq!(file_ext("README", false), "");
    }

    #[test]
    fn thumbnail_of_real_file_returns_valid_rgba() {
        let exe = std::env::current_exe().unwrap();
        let (w, h, rgba) = file_thumbnail_rgba(exe.to_str().unwrap(), 64).unwrap();
        assert!(w > 0 && h > 0);
        assert_eq!(rgba.len(), (w * h * 4) as usize);
    }

    #[test]
    fn pdf_thumbnail_renders_first_page_and_missing_file_fails_cleanly() {
        let dir = std::env::temp_dir().join(format!("keby-shell-pdf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let pdf = dir.join("sample.pdf");
        std::fs::write(&pdf, minimal_pdf()).unwrap();

        let (w, h, rgba) = file_thumbnail_rgba(pdf.to_str().unwrap(), 96).unwrap();
        assert!(w > 0 && h > 0);
        assert_eq!(rgba.len(), (w * h * 4) as usize);

        // Corrupt PDF fails WinRT PDF rendering and either falls back to a Shell icon
        // or returns an Err cleanly (so the UI shows the extension badge without crashing).
        let bad_pdf = dir.join("corrupt.pdf");
        std::fs::write(&bad_pdf, b"not a pdf").unwrap();
        assert!(pdf_thumbnail_rgba(bad_pdf.to_str().unwrap(), 96).is_err());
        if let Ok((bw, bh, brgba)) = file_thumbnail_rgba(bad_pdf.to_str().unwrap(), 64) {
            assert!(bw > 0 && bh > 0 && brgba.len() == (bw * bh * 4) as usize);
        }

        // Missing file returns Err cleanly.
        let missing = dir.join("nope.png");
        assert!(file_thumbnail_rgba(missing.to_str().unwrap(), 64).is_err());
        assert!(reveal_in_explorer(missing.to_str().unwrap()).is_err());

        let _ = std::fs::remove_dir_all(dir);
    }
}
