# Arsitektur

Keby Island adalah aplikasi native Windows murni Rust + Slint (`native/`, renderer software, **tanpa WebView2 / Node / Tauri**).

## Gambaran besar

```
 Slint UI (native/ui/*.slint)        Rust (native/src/*.rs)
 ────────────────────────────        ──────────────────────
 Callback UI          ───────────▶   Island thread-local state (UI thread)
 Properti & model     ◀───────────   slint::invoke_from_event_loop(...)
                                       ▲
                                       │ thread background (Win32 / WinRT / WinHTTP / SQLite)
                                     watch · media · lyrics · hud · notify ·
                                     clipboard · weather · claude · translate · updater
```

- **Satu proses, dua jendela native:**
  - `IslandWindow` (`ui/island.slint`): selalu hidup, ukuran tetap `1130×632` logical, tidak pernah di-resize.
  - `SettingsWindow` (`ui/settings.slint`): dibuat saat dibuka, dibuang saat ditutup (0 RAM saat tertutup).
- **Thread UI tetap tidur saat diam:** watcher (`watch.rs`, `media.rs`, `hud.rs`, `notify.rs`, `clipboard.rs`, `weather.rs`, `claude.rs`) berjalan di thread background masing-masing dan hanya memanggil `slint::invoke_from_event_loop` ketika ada perubahan.

## Window island

- Transparan, tanpa dekorasi, `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` (tanpa `WS_EX_APPWINDOW`), `HWND_TOPMOST`.
- `win.rs` memasang subclass `WM_WINDOWPOSCHANGING` (`anchor_wnd_proc`) untuk menahan dorongan top bar eksternal (mis. MyDockFinder) agar notch tetap menyatu di tepi atas layar (`y = 0`).
- Area di luar pill dibuat click-through (`WS_EX_TRANSPARENT | WS_EX_LAYERED`). `watch.rs` (~60 Hz) menghitung hit-test kursor terhadap area pill aktif (dibagikan lewat atomic `SharedPill`), menggerakkan mata Keby (~20 Hz), mengikuti monitor aktif (kursor) bila layar tidak dikunci, serta menyembunyikan notch saat ada app fullscreen atau overlay `Win+Shift+S`.
- Drop file dari Explorer ditangani drop target OLE sendiri di `dropzone.rs`.

### Mode island

State machine murni di `native/src/mode.rs`:

| Mode | Arti | Masuk lewat |
|---|---|---|
| `Compact` | Pill kecil di tepi atas | `HoverLeave`, `Blur`, `Escape`, `DragLeave`, `Toggle` |
| `Expanded` | Panel terbuka dengan rail tab di atas | `HoverEnter`, `Toggle`, `Dropped` |
| `Drop` | File sedang diseret di atas notch (terbelah: kiri Shelf, kanan Konversi) | `DragEnter` |

Prioritas isi pill compact: HUD → toast → izin Claude → notifikasi live → timer berjalan → lagu (lirik/judul) → Keby + cuaca + tanggal/jam.

## Modul Rust (`native/src/`)

| Modul | Tanggung jawab |
|---|---|
| `main.rs` | Entry: logger, single-instance, buka `keby.db`, renderer software Slint, pasang island + semua watcher + tray + hotkey |
| `island.rs` | State utama island di UI thread, bridge callback Slint ↔ modul fitur, `pill_style`, animasi hover & timer |
| `settings_window.rs` | Jendela Pengaturan native (sidebar, pencarian, pratinjau notch langsung, simpan debounced ke `keby.db`) |
| `mode.rs`, `layout.rs`, `mood.rs`, `palette.rs`, `clock.rs` | Logika murni: state machine mode, geometri/DPI/anchor, ekspresi Keby, palet warna V2 + cover tint, jam/tanggal |
| `win.rs`, `watch.rs`, `foreground.rs` | Win32 window style, subclass anchor lock, monitor aktif, watcher ~60 Hz, deteksi fullscreen & Snipping Tool |
| `db.rs`, `settings.rs`, `paths.rs`, `logger.rs` | SQLite WAL (`keby.db`) + migrasi append-only, model & validasi `Settings`, path data/log |
| `http.rs` | Klien HTTP/HTTPS memakai WinHTTP bawaan Windows (tanpa crate HTTP/TLS eksternal) |
| `strings.rs` | Kamus teks UI dua bahasa (Inggris + Indonesia) |
| `instance.rs`, `tray.rs`, `autostart.rs`, `hotkey.rs`, `recorder.rs` | Single-instance, ikon & menu tray, startup Windows, shortcut global `RegisterHotKey`, perekam shortcut |
| `media.rs`, `music.rs`, `lyrics.rs`, `volume.rs` | GSMTC now playing + cover, panel musik, lirik `.lrc` lokal & LRCLIB + cache, Core Audio volume |
| `hud.rs` | Indikator Caps Lock, volume, kecerahan (WMI), Bluetooth, Wi-Fi |
| `notify.rs` | Notifikasi live (`UserNotificationListener`, butuh sparse package), deep-link chat WhatsApp |
| `tasks.rs` | Kalender bulanan, task per tanggal, pengingat jam + bunyi, timer & Pomodoro |
| `weather.rs` | Lokasi otomatis (Windows Location) / kota manual, Open-Meteo, Nominatim, cache SQLite |
| `clipboard.rs` | Riwayat clipboard teks/URL/gambar, skip privat, OCR lokal (`Windows.Media.Ocr`), paste cepat (`Ctrl+Alt+V`), drag-out |
| `shelf.rs`, `shell.rs`, `dropzone.rs` | Universal file shelf (hanya path), thumbnail Shell & PDF (`Windows.Data.Pdf`), OLE drop target & drag-out |
| `convert.rs` | Konversi gambar (WIC + EXIF), gambar → PDF, Word/LibreOffice → PDF, PDF → gambar (`Windows.Data.Pdf` + WIC) |
| `claude.rs` | Server hook lokal `127.0.0.1:47823` untuk status & izin sesi Claude Code |
| `translate.rs` | Terjemah native murni (WinHTTP, tanpa WebView2), auto-deteksi bahasa, tukar bahasa, salin hasil |
| `updater.rs` | Cek & unduh update dari GitHub Releases (`kfblogic/Keby`), verifikasi tanda tangan Minisign, jalankan installer |
| `render.rs` | Test `#[ignore]` headless software renderer ke PNG untuk pemeriksaan tampilan |

## UI Slint (`native/ui/`)

`app.slint` (akar) · `island.slint` · `pill.slint` · `lamp.slint` · `music.slint` · `clipboard.slint` · `shelf.slint` · `convert.slint` · `notify.slint` · `calendar.slint` · `weather.slint` · `claude.slint` · `translate.slint` · `updater.slint` · `settings.slint` · `controls.slint`.

## Data dan penyimpanan

| Lokasi | Isi |
|---|---|
| `%APPDATA%\com.keby.island\keby.db` | SQLite: `shelf_items`, `settings`, `clipboard_items`, `cache` (cuaca/lirik), `tasks` |
| `%APPDATA%\com.keby.island\clipboard\` | Gambar clipboard |
| `%APPDATA%\com.keby.island\lyrics\` | File `.lrc` lokal milik user (`Artis - Judul.lrc`) |
| `%TEMP%\keby-convert-pending\` | Hasil konversi yang menunggu disimpan/dihapus |
| `%LOCALAPPDATA%\com.keby.island\logs\keby-native.log` | Log aplikasi (UTC) |

## Jaringan

App hanya menghubungi: Open-Meteo (cuaca), Nominatim (nama kota, koordinat dibulatkan ±1 km), LRCLIB (lirik, mati secara default), endpoint terjemahan saat dipakai user di tab Terjemah, dan GitHub Releases (`kfblogic/Keby`, untuk cek update). Tidak ada akun atau API key. Server hook Claude hanya mendengarkan di `127.0.0.1`.

## Packaging

- Installer NSIS: `cargo-packager` (`native/packaging/Packager.toml`), dibangun & ditandatangani Minisign lewat `native/packaging/release.ps1` → rilis ke `kfblogic/Keby`.
- Sparse package MSIX (`native/packaging/sparse/AppxManifest.xml` + `build-sparse.ps1`) memberi `keby-island.exe` identitas paket (`Keby.Island`) agar Windows mengizinkan akses notifikasi live.
