//! Converts files dropped on the notch: images between formats (Windows
//! Imaging Component), each image → its own PDF (written here, one JPEG page), and Word
//! documents → PDF (Microsoft Word, else LibreOffice). Results wait in a
//! private temp folder ("in the notch") until the user saves them next to the
//! original under a fresh name, or deletes them. Originals are never touched.

use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use serde::{Deserialize, Serialize};

use crate::error::{tr, AppError, AppResult};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Target {
    Png,
    #[default]
    Jpg,
    Bmp,
    Tiff,
    Pdf,
}

impl Target {
    fn ext(self) -> &'static str {
        match self {
            Target::Png => "png",
            Target::Jpg => "jpg",
            Target::Bmp => "bmp",
            Target::Tiff => "tiff",
            Target::Pdf => "pdf",
        }
    }
    /// Extensions that already are this format.
    fn same(self, ext: &str) -> bool {
        match self {
            Target::Jpg => matches!(ext, "jpg" | "jpeg"),
            Target::Tiff => matches!(ext, "tif" | "tiff"),
            t => t.ext() == ext,
        }
    }
}

const IMAGES: &[&str] = &["png", "jpg", "jpeg", "bmp", "gif", "tif", "tiff", "heic", "heif", "webp", "ico", "jxr", "avif"];
const DOCUMENTS: &[&str] = &["doc", "docx", "rtf", "odt"];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub source: String,
    pub output: Option<String>,
    pub error: Option<String>,
}

fn ext_of(p: &Path) -> String {
    p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase()
}

/// `dir/stem.ext`, or `dir/stem (2).ext` … if taken: never overwrites.
fn free_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let first = dir.join(format!("{stem}.{ext}"));
    if !first.exists() {
        return first;
    }
    (2..).map(|n| dir.join(format!("{stem} ({n}).{ext}"))).find(|p| !p.exists()).unwrap()
}

/// Converted files wait here until saved or deleted from the notch.
fn pending_root() -> PathBuf {
    std::env::temp_dir().join("keby-convert-pending")
}

/// Leftovers from a previous run (the notch forgot them): delete at startup.
pub fn clear_pending() {
    let _ = std::fs::remove_dir_all(pending_root());
}

static NEXT: AtomicU64 = AtomicU64::new(0);

/// `stem.ext` in a fresh private folder of the pending area, so names never collide.
fn output_for(src: &Path, target: Target) -> AppResult<PathBuf> {
    let dir = pending_root().join(format!("{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&dir)?;
    let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("converted");
    Ok(dir.join(format!("{stem}.{}", target.ext())))
}

/// A path the frontend says is pending, checked to really be inside the pending area.
fn pending_file(p: &str) -> AppResult<PathBuf> {
    let not_pending = || AppError::Invalid(tr("That converted file is gone", "File hasil konversinya sudah nggak ada"));
    let file = std::fs::canonicalize(p).map_err(|_| not_pending())?;
    let root = std::fs::canonicalize(pending_root()).map_err(|_| not_pending())?;
    if !file.starts_with(&root) || !file.is_file() {
        return Err(not_pending());
    }
    Ok(file)
}

fn drop_pending(file: &Path) -> AppResult<()> {
    std::fs::remove_file(file)?;
    if let Some(dir) = file.parent() {
        let _ = std::fs::remove_dir(dir); // only if empty
    }
    Ok(())
}

/// Move a pending result next to `source` under a free name; returns where it went.
pub fn save(pending: &str, source: &str) -> AppResult<PathBuf> {
    let file = pending_file(pending)?;
    let dir = Path::new(source).parent().filter(|d| d.is_dir()).ok_or_else(|| {
        AppError::Invalid(tr("The original's folder is gone", "Folder file aslinya sudah nggak ada"))
    })?;
    let stem = file.file_stem().and_then(|s| s.to_str()).unwrap_or("converted");
    let ext = ext_of(&file);
    // Copy + create_new instead of rename: rename would replace a file that appeared meanwhile.
    let dest = write_new(&free_path(dir, stem, &ext), &std::fs::read(&file)?)?;
    drop_pending(&file)?;
    Ok(dest)
}

/// Delete a pending result without saving it.
pub fn discard(pending: &str) -> AppResult<()> {
    drop_pending(&pending_file(pending)?)
}

/// How far file `index` (into the dropped paths) is: 0..=1, or None = working, amount unknown.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Progress {
    pub index: usize,
    pub progress: Option<f32>,
}

/// Convert every path to `target`, one result per file.
pub fn convert(paths: &[String], target: Target, report: &dyn Fn(Progress)) -> Vec<Outcome> {
    let at = |index: usize, progress: Option<f32>| report(Progress { index, progress });
    let mut out = Vec::new();
    for (i, p) in paths.iter().enumerate() {
        let path = Path::new(p);
        let ext = ext_of(path);
        let fail = |e: String| Outcome { source: p.clone(), output: None, error: Some(e) };
        if !path.is_absolute() || !path.is_file() {
            out.push(fail(tr("Not a file", "Bukan file")));
        } else if target.same(&ext) {
            out.push(fail(tr(&format!("Already {}", target.ext().to_uppercase()), &format!("Sudah {}", target.ext().to_uppercase()))));
        } else if IMAGES.contains(&ext.as_str()) {
            out.push(done(p, image_to(path, target, &|f| at(i, Some(f)))));
        } else if DOCUMENTS.contains(&ext.as_str()) && target == Target::Pdf {
            at(i, None); // Word / LibreOffice don't say how far they are
            out.push(done(p, document_to_pdf(path)));
        } else if DOCUMENTS.contains(&ext.as_str()) {
            out.push(fail(tr("Documents convert to PDF only", "Dokumen cuma bisa jadi PDF")));
        } else {
            out.push(fail(tr("This file type can't be converted", "Jenis file ini nggak bisa dikonversi")));
        }
        at(i, Some(1.0));
    }
    out
}

fn done(source: &str, r: AppResult<PathBuf>) -> Outcome {
    match r {
        Ok(p) => Outcome { source: source.into(), output: Some(p.to_string_lossy().into_owned()), error: None },
        Err(e) => Outcome { source: source.into(), output: None, error: Some(e.to_string()) },
    }
}

fn image_to(src: &Path, target: Target, report: &dyn Fn(f32)) -> AppResult<PathBuf> {
    report(0.1);
    let img = wic::decode(src)?;
    report(0.5);
    let bytes = match target {
        Target::Png => crate::shell::encode_png(&img.rgba(), img.w, img.h)?,
        Target::Jpg => wic::encode(wic::Format::Jpeg, &img)?,
        Target::Bmp => wic::encode(wic::Format::Bmp, &img)?,
        Target::Tiff => wic::encode(wic::Format::Tiff, &img)?,
        Target::Pdf => pdf(&[Page { w: img.w, h: img.h, jpeg: wic::encode(wic::Format::Jpeg, &img)? }]),
    };
    report(0.9);
    write_new(&output_for(src, target)?, &bytes)
}

fn write_new(path: &Path, bytes: &[u8]) -> AppResult<PathBuf> {
    use std::io::Write;
    // create_new: fail instead of overwriting something that appeared meanwhile.
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    f.write_all(bytes)?;
    Ok(path.to_path_buf())
}

/// Decoded image: straight (not premultiplied) BGRA rows, upright (EXIF orientation applied).
pub struct Image {
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
}

impl Image {
    fn rgba(&self) -> Vec<u8> {
        let mut v = self.bgra.clone();
        v.chunks_exact_mut(4).for_each(|p| p.swap(0, 2));
        v
    }
    /// 24-bit BGR over white, for formats without alpha (JPEG, BMP).
    fn bgr_on_white(&self) -> (Vec<u8>, u32) {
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
    obj(&mut b, &mut offsets, format!("<< /Type /Pages /Kids [{}] /Count {n} >>", kids.join(" ")).as_bytes());
    for (i, p) in pages.iter().enumerate() {
        let (pw, ph) = (p.w as f64 * 0.75, p.h as f64 * 0.75);
        let (img, content) = (4 + i * 3, 5 + i * 3);
        obj(
            &mut b,
            &mut offsets,
            format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {pw:.2} {ph:.2}] /Resources << /XObject << /Im{i} {img} 0 R >> >> /Contents {content} 0 R >>").as_bytes(),
        );
        let mut im = format!(
            "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n",
            p.w, p.h, p.jpeg.len()
        )
        .into_bytes();
        im.extend_from_slice(&p.jpeg);
        im.extend_from_slice(b"\nendstream");
        obj(&mut b, &mut offsets, &im);
        let draw = format!("q {pw:.2} 0 0 {ph:.2} 0 0 cm /Im{i} Do Q");
        obj(&mut b, &mut offsets, format!("<< /Length {} >>\nstream\n{draw}\nendstream", draw.len()).as_bytes());
    }
    let xref = b.len();
    b.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).as_bytes());
    for o in &offsets {
        b.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    b.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", offsets.len() + 1).as_bytes());
    b
}

/// Word → PDF with Microsoft Word if installed, else LibreOffice.
fn document_to_pdf(src: &Path) -> AppResult<PathBuf> {
    let out = output_for(src, Target::Pdf)?;
    let word = word_to_pdf(src, &out);
    if word.is_ok() && out.is_file() {
        return Ok(out);
    }
    if soffice().is_none() && matches!(word, Err(Office::Failed)) {
        return Err(AppError::Invalid(tr("Word couldn't convert this document", "Word gagal mengonversi dokumen ini")));
    }
    libreoffice_to_pdf(src, &out)?;
    Ok(out)
}

enum Office {
    Missing,
    Failed,
}

const OFFICE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(120);

/// Runs `cmd` hidden, killing it after OFFICE_TIMEOUT. Ok = exit code.
fn run_hidden(mut cmd: std::process::Command) -> AppResult<i32> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn()?;
    let start = std::time::Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status.code().unwrap_or(-1));
        }
        if start.elapsed() > OFFICE_TIMEOUT {
            let _ = child.kill();
            return Err(AppError::Invalid(tr("Conversion took too long", "Konversi kelamaan")));
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
}

fn word_to_pdf(src: &Path, out: &Path) -> Result<(), Office> {
    // Paths go through environment variables, never into the script text. Exit 3 = no Word.
    const SCRIPT: &str = "$ErrorActionPreference='Stop'; try { $w=New-Object -ComObject Word.Application } catch { exit 3 }; \
        try { $w.Visible=$false; $w.DisplayAlerts=0; \
        $d=$w.Documents.Open($env:KEBY_IN, $false, $true, $false); \
        $d.ExportAsFixedFormat($env:KEBY_OUT, 17); $d.Close(0) } catch { exit 2 } finally { $w.Quit() }";
    let mut cmd = std::process::Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", SCRIPT])
        .env("KEBY_IN", src)
        .env("KEBY_OUT", out);
    match run_hidden(cmd) {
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

fn libreoffice_to_pdf(src: &Path, out: &Path) -> AppResult<()> {
    let soffice = soffice()
        .ok_or_else(|| AppError::Invalid(tr("Word to PDF needs Microsoft Word or LibreOffice", "Word ke PDF butuh Microsoft Word atau LibreOffice")))?;
    // LibreOffice names the result after the source, so convert in a private temp dir, then move.
    let tmp = std::env::temp_dir().join(format!("keby-convert-{}", std::process::id()));
    std::fs::create_dir_all(&tmp)?;
    let mut cmd = std::process::Command::new(soffice);
    cmd.arg("--headless").arg("--convert-to").arg("pdf").arg("--outdir").arg(&tmp).arg(src);
    let result = run_hidden(cmd).and_then(|code| {
        if code != 0 {
            return Err(AppError::Invalid(tr("LibreOffice couldn't convert this document", "LibreOffice gagal mengonversi dokumen ini")));
        }
        let made = tmp.join(format!("{}.pdf", src.file_stem().and_then(|s| s.to_str()).unwrap_or("")));
        std::fs::copy(&made, out).map(|_| ()).map_err(AppError::from)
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
            System::Com::{CoCreateInstance, CoInitializeEx, IStream, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, STREAM_SEEK_END, STREAM_SEEK_SET},
            System::Variant::VT_UI2,
            UI::Shell::SHCreateMemStream,
        },
    };

    use super::Image;
    use crate::error::{tr, AppError, AppResult};

    #[derive(Clone, Copy)]
    pub enum Format {
        Jpeg,
        Bmp,
        Tiff,
    }

    fn factory() -> AppResult<IWICImagingFactory> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            Ok(CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?)
        }
    }

    /// EXIF orientation (1..8) → the flip/rotate that makes the image upright.
    fn transform(orientation: u16) -> WICBitmapTransformOptions {
        match orientation {
            2 => WICBitmapTransformFlipHorizontal,
            3 => WICBitmapTransformRotate180,
            4 => WICBitmapTransformFlipVertical,
            5 => WICBitmapTransformOptions(WICBitmapTransformRotate90.0 | WICBitmapTransformFlipHorizontal.0),
            6 => WICBitmapTransformRotate90,
            7 => WICBitmapTransformOptions(WICBitmapTransformRotate270.0 | WICBitmapTransformFlipHorizontal.0),
            8 => WICBitmapTransformRotate270,
            _ => WICBitmapTransformRotate0,
        }
    }

    fn orientation(frame: &IWICBitmapFrameDecode) -> u16 {
        unsafe {
            let Ok(q) = frame.GetMetadataQueryReader() else { return 1 };
            for name in ["/app1/ifd/{ushort=274}", "/ifd/{ushort=274}", "/heifProps/Orientation"] {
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

    pub fn decode(path: &Path) -> AppResult<Image> {
        let bad = || AppError::Invalid(tr("Image unreadable (missing codec?)", "Gambar nggak kebaca (codec belum terpasang?)"));
        unsafe {
            let f = factory()?;
            let wide = HSTRING::from(path.as_os_str());
            let decoder = f
                .CreateDecoderFromFilename(PCWSTR(wide.as_ptr()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)
                .map_err(|_| bad())?;
            let frame = decoder.GetFrame(0).map_err(|_| bad())?;
            let rot = f.CreateBitmapFlipRotator()?;
            rot.Initialize(&frame, transform(orientation(&frame)))?;
            let conv = f.CreateFormatConverter()?;
            conv.Initialize(&rot, &GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
            let (mut w, mut h) = (0, 0);
            conv.GetSize(&mut w, &mut h)?;
            if w == 0 || h == 0 || (w as u64) * (h as u64) > 200_000_000 {
                return Err(bad());
            }
            let mut bgra = vec![0u8; (w * h * 4) as usize];
            conv.CopyPixels(std::ptr::null(), w * 4, &mut bgra)?;
            Ok(Image { w, h, bgra })
        }
    }

    pub fn encode(format: Format, img: &Image) -> AppResult<Vec<u8>> {
        let (container, pixel): (GUID, GUID) = match format {
            Format::Jpeg => (GUID_ContainerFormatJpeg, GUID_WICPixelFormat24bppBGR),
            Format::Bmp => (GUID_ContainerFormatBmp, GUID_WICPixelFormat24bppBGR),
            Format::Tiff => (GUID_ContainerFormatTiff, GUID_WICPixelFormat32bppBGRA),
        };
        let (buf, stride) = if pixel == GUID_WICPixelFormat24bppBGR { img.bgr_on_white() } else { (img.bgra.clone(), img.w * 4) };
        unsafe {
            let f = factory()?;
            let stream: IStream = SHCreateMemStream(None).ok_or_else(|| AppError::Invalid("memory stream".into()))?;
            let enc = f.CreateEncoder(&container, std::ptr::null())?;
            enc.Initialize(&stream, WICBitmapEncoderNoCache)?;
            let mut frame = None;
            let mut props = None;
            enc.CreateNewFrame(&mut frame, &mut props)?;
            let frame = frame.ok_or_else(|| AppError::Invalid("encoder frame".into()))?;
            frame.Initialize(props.as_ref())?;
            frame.SetSize(img.w, img.h)?;
            let mut fmt = pixel;
            frame.SetPixelFormat(&mut fmt)?;
            if fmt != pixel {
                return Err(AppError::Invalid("encoder pixel format".into()));
            }
            frame.WritePixels(img.h, stride, &buf)?;
            frame.Commit()?;
            enc.Commit()?;

            let mut len = 0u64;
            stream.Seek(0, STREAM_SEEK_END, Some(&mut len))?;
            stream.Seek(0, STREAM_SEEK_SET, None)?;
            let mut out = vec![0u8; len as usize];
            let mut read = 0u32;
            stream.Read(out.as_mut_ptr().cast(), len as u32, Some(&mut read)).ok()?;
            out.truncate(read as usize);
            Ok(out)
        }
    }
}

#[tauri::command]
pub async fn convert_files(paths: Vec<String>, target: Target, on_progress: tauri::ipc::Channel<Progress>) -> AppResult<Vec<Outcome>> {
    tauri::async_runtime::spawn_blocking(move || convert(&paths, target, &|p| drop(on_progress.send(p))))
        .await
        .map_err(|e| AppError::Invalid(e.to_string()))
}

#[tauri::command]
pub fn convert_save(pending: String, source: String) -> AppResult<String> {
    Ok(save(&pending, &source)?.to_string_lossy().into_owned())
}

#[tauri::command]
pub fn convert_discard(pending: String) -> AppResult<()> {
    discard(&pending)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pdf_xref_points_at_objects() {
        let pages = [Page { w: 4, h: 2, jpeg: vec![0xFF, 0xD8, 0xFF, 0xD9] }, Page { w: 8, h: 8, jpeg: vec![1, 2, 3] }];
        let b = pdf(&pages);
        let s = String::from_utf8_lossy(&b);
        assert!(s.starts_with("%PDF-1.4"));
        assert!(s.contains("/Count 2"));
        assert!(s.contains("/MediaBox [0 0 3.00 1.50]"));
        // Every xref entry must land exactly on "N 0 obj".
        let xref_at: usize = s.rsplit("startxref\n").next().unwrap().lines().next().unwrap().parse().unwrap();
        // Byte offsets: the binary header comment makes `s` (lossy) longer than `b`.
        let table = String::from_utf8(b[xref_at..].to_vec()).unwrap();
        let entries: Vec<usize> = table.lines().skip(3).take_while(|l| l.ends_with(" n ")).map(|l| l[..10].parse().unwrap()).collect();
        assert_eq!(entries.len(), 2 + 3 * pages.len());
        for (i, off) in entries.iter().enumerate() {
            assert!(b[*off..].starts_with(format!("{} 0 obj", i + 1).as_bytes()), "object {} misplaced", i + 1);
        }
    }

    #[test]
    fn free_path_never_overwrites() {
        let dir = std::env::temp_dir().join(format!("keby-free-{}", std::process::id()));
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
        let img = Image { w: 2, h: 1, bgra: vec![0, 0, 255, 0, 0, 0, 255, 255] };
        let (bgr, stride) = img.bgr_on_white();
        assert_eq!(stride, 8);
        assert_eq!(&bgr[..6], &[255, 255, 255, 0, 0, 255]);
    }

    #[test]
    fn converts_png_through_wic_and_into_pdf() {
        let dir = std::env::temp_dir().join(format!("keby-wic-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("pic.png");
        // 3x2 RGBA: red, green, blue / transparent row.
        let rgba = [255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        std::fs::write(&src, crate::shell::encode_png(&rgba, 3, 2).unwrap()).unwrap();
        let src = src.to_string_lossy().into_owned();

        for t in [Target::Jpg, Target::Bmp, Target::Tiff] {
            let r = convert(std::slice::from_ref(&src), t, &|_| {});
            let out = r[0].output.clone().unwrap_or_else(|| panic!("{t:?}: {:?}", r[0].error));
            let back = wic::decode(Path::new(&out)).unwrap();
            assert_eq!((back.w, back.h), (3, 2), "{t:?}");
            // Exact formats keep the red pixel exactly.
            if t != Target::Jpg {
                assert_eq!(&back.bgra[..4], &[0, 0, 255, 255], "{t:?}");
            }
        }
        // Nothing lands next to the original until it's saved.
        assert!(!dir.join("pic.jpg").exists());
        let a = convert(std::slice::from_ref(&src), Target::Jpg, &|_| {});
        let b = convert(std::slice::from_ref(&src), Target::Jpg, &|_| {});
        let (a, b) = (a[0].output.clone().unwrap(), b[0].output.clone().unwrap());
        assert_ne!(a, b);
        assert_eq!(save(&a, &src).unwrap(), dir.join("pic.jpg"));
        // Saving another with the same name never overwrites the first.
        assert_eq!(save(&b, &src).unwrap(), dir.join("pic (2).jpg"));
        assert!(!Path::new(&a).exists() && !Path::new(&b).exists());
        // Delete without saving; files outside the pending area are refused.
        let c = convert(std::slice::from_ref(&src), Target::Bmp, &|_| {})[0].output.clone().unwrap();
        discard(&c).unwrap();
        assert!(!Path::new(&c).exists());
        assert!(discard(&src).is_err() && save(&src, &src).is_err());
        assert!(Path::new(&src).exists());

        // Every dropped file climbs to 1.0 and gets its own one-page PDF.
        let seen = std::cell::RefCell::new(vec![0.0f32; 3]);
        let pdf = convert(&[src.clone(), src.clone(), "C:\\missing.png".into()], Target::Pdf, &|p| {
            let f = p.progress.unwrap();
            assert!(f >= seen.borrow()[p.index], "progress went backwards");
            seen.borrow_mut()[p.index] = f;
        });
        assert_eq!(*seen.borrow(), vec![1.0; 3]);
        assert_eq!(pdf.len(), 3);
        let pdf: Vec<_> = pdf.into_iter().filter(|o| o.output.is_some()).collect();
        assert_eq!(pdf.len(), 2);
        assert_ne!(pdf[0].output, pdf[1].output);
        let bytes = std::fs::read(pdf[0].output.as_deref().unwrap()).unwrap();
        assert!(bytes.starts_with(b"%PDF") && String::from_utf8_lossy(&bytes).contains("/Count 1"));
        // Windows' own PDF engine opens it (same path as the shelf preview).
        let thumb = crate::shell::pdf_thumbnail_png(pdf[0].output.as_deref().unwrap(), 64).unwrap();
        assert!(thumb.starts_with(b"\x89PNG"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rejects_unsupported_and_same_format() {
        let r = convert(&["C:\\definitely\\missing.docx".into()], Target::Pdf, &|_| {});
        assert!(r[0].error.is_some() && r[0].output.is_none());
        assert!(Target::Jpg.same("jpeg") && Target::Tiff.same("tif") && !Target::Png.same("jpg"));
    }
}
