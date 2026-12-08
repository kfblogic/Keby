# Keby Island — Progress

Terakhir diperbarui: 2026-12-08 · Arsitektur: **Native Rust + Slint (tanpa WebView2)** · Repo rilis: `kfblogic/Keby`

Legenda: ✅ selesai & dicek user · 🟡 sudah dibangun, tinggal dicek manual · ⬜ belum dikerjakan

## Status migrasi UI native (Slint) — Selesai (Cutover)

Rancangan: [`docs/superpowers/specs/2026-11-30-native-ui-design.md`](docs/superpowers/specs/2026-11-30-native-ui-design.md). Seluruh fitur (1–17) telah selesai dimigrasikan ke `native/`, dicek manual oleh user, dan kode legacy Tauri/React (`src/`, `src-tauri/`) telah dihapus.

| # | Fitur | Status |
|---|---|---|
| 1 | Fondasi + notch compact (window Slint transparan, anchor, hover buka/tutup) | ✅ |
| 2 | Perilaku window (click-through, fullscreen, Snipping Tool, topmost, anchor lock `WM_WINDOWPOSCHANGING` di atas MyDockFinder, ikuti monitor aktif) | ✅ |
| 3 | Siklus hidup (single-instance, tray, autostart, hotkey global) | ✅ |
| 4 | Idle: Keby (ekspresi, kedip, mata ikuti kursor), tanggal, jam, cuaca | ✅ |
| 5 | Pengaturan native (sidebar, pencarian, pratinjau langsung, ikon window + auto focus, simpan ke `keby.db`) | ✅ |
| 6 | Musik + Lirik (`media.rs`, `music.rs`, `lyrics.rs`, cover rasio asli, warna island ikut lagu, lirik kata demi kata) | ✅ |
| 7 | HUD + Volume (`hud.rs`, `volume.rs`, kontrol volume di panel Musik, saklar indikator) | ✅ |
| 8 | Notifikasi live (`notify.rs`, `notify.slint`, toast WinRT, deep-link WhatsApp, Pengaturan Notifikasi) | ✅ |
| 9 | Kalender + Timer (`tasks.rs`, `calendar.slint`, pengingat task + Pomodoro/countdown) | ✅ |
| 10 | Cuaca (`weather.rs` WinHTTP + `cache`, lokasi otomatis/kota manual, UI + Pengaturan Cuaca) | ✅ |
| 11 | Clipboard + Quick Paste (`clipboard.rs`, `clipboard.slint`, preview 1 baris rapi & thumbnail rasio asli, OCR `Windows.Media.Ocr`, `Ctrl+Alt+V`, drag-out) | ✅ |
| 12 | Shelf + Drop Zone (`shell.rs`, `dropzone.rs`, `shelf.rs`, `shelf.slint`, thumbnail Shell/PDF rasio asli, drag-out) | ✅ |
| 13 | Konversi File (`convert.rs`, `convert.slint`, WIC EXIF/format + gambar/Word/LibreOffice → PDF + PDF → gambar via `Windows.Data.Pdf`) | ✅ |
| 14 | Claude (`claude.rs`, `claude.slint`, hooks + izin di notch + Pengaturan Claude) | ✅ |
| 15 | Terjemah (`translate.rs`, `translate.slint`, murni Slint + WinHTTP, 0 WebView) | ✅ |
| 16 | Pengemasan + Updater (`updater.rs`, `updater.slint`, `cargo-packager`, Minisign, sparse package, endpoint disatukan ke `kfblogic/Keby`) | ✅ |
| 17 | Cutover (hapus `src/`, `src-tauri/`, Node/Vite/Tailwind; pindahkan `icons/` & `testdata/` ke `native/`; rename binary `keby-island`; perbarui semua dokumentasi) | ✅ |

## Kendala teknis yang sudah diatasi

1. **Migrasi penuh dari Tauri/WebView2 ke Slint native (renderer software):** menghilangkan overhead proses Chromium/WebView2 dan seluruh toolchain Node/React/Tailwind.
2. **Drag-and-drop Windows:** `dropzone.rs` memasang `IDropTarget` OLE langsung pada HWND island dan membagi zona kiri (Shelf) / kanan (Konversi).
3. **Top bar eksternal (MyDockFinder) mendorong notch & spam re-anchoring:** `win.rs` memasang subclass `WM_WINDOWPOSCHANGING` (`anchor_wnd_proc`) untuk mengunci posisi di tepi atas layar, dan `watch.rs` memiliki `AnchorTracker` anti-spam + deteksi monitor aktif berbasis kursor.
4. **Konversi PDF → gambar (PNG/JPG/BMP/TIFF):** memakai `Windows.Data.Pdf` (halaman PDF → RGBA) lalu encode via WIC tanpa dependency eksternal.
5. **Terjemah tanpa WebView2:** diganti total menjadi UI native Slint + WinHTTP (`translate.rs`, `translate.slint`), `webview2-com` dihapus dari `Cargo.toml`.
6. **Thumbnail preview terpotong:** semua preview (Shelf, Music cover, Clipboard) memakai `image-fit: contain` dengan ukuran frame mengikuti rasio asli gambar.
7. **Window Pengaturan tanpa ikon & muncul di belakang:** menambahkan ikon window di `settings.slint` dan `win::bring_to_front` di `settings_window.rs`.
8. **Satukan repo rilis:** endpoint updater dan `release.ps1` disatukan ke `kfblogic/Keby`.

## Verifikasi terakhir

- `cargo test --manifest-path native/Cargo.toml` (target terpisah): **193 passed, 0 failed, 1 ignored** (`render.rs` PNG headless juga lolos saat dijalankan eksplisit).
- `RUSTFLAGS="-D warnings" cargo check --manifest-path native/Cargo.toml --tests`: **0 error, 0 warning**.

## Catatan lanjutan (opsional)

- Kecerahan monitor eksternal belum terbaca (WMI hanya melaporkan layar laptop; butuh DDC/CI jika diinginkan).
- Untuk rilis publik pertama versi native, bump versi di `native/Cargo.toml` + `native/packaging/Packager.toml` lalu jalankan `native\packaging\release.ps1` untuk memublikasikan installer + `latest.json` ke `kfblogic/Keby`.
