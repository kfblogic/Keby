# Arsitektur

> **Dalam migrasi:** crate `native/` (Slint, tanpa WebView) sedang dibangun untuk menggantikan UI React + Tauri, fitur demi fitur. Dokumen ini masih menggambarkan app yang dirilis (Tauri); `native/` belum punya command/event/DB. Lihat [rancangan](superpowers/specs/2026-11-30-native-ui-design.md).

## Gambaran besar

```
 React (src/)                         Rust (src-tauri/src/)
 ────────────                         ─────────────────────
 src/lib/ipc.ts
   invoke("command")   ───────────▶   #[tauri::command]  → SQLite / Windows API / HTTP
   listen("x://...")   ◀───────────   app.emit(...)      ← watcher di background thread
```

- **Rust memegang semua akses sistem**: Windows API, SQLite, jaringan, file. React hanya menampilkan dan mengirim perintah.
- **Watcher** di Rust (clipboard, musik, cuaca, indikator, notifikasi) mengirim event hanya saat ada perubahan. Frontend tidak polling, kecuali volume.
- **Satu bundle, dua window.** `index.html` = island; `index.html#settings` = window Pengaturan. `src/main.tsx` memilih komponen dari hash URL.

## Window island

- Ukuran window tetap 1000×400 logical dan **tidak pernah di-resize**. Pill (notch) dianimasikan dengan CSS di dalamnya.
- Window transparan, tanpa dekorasi, always-on-top, tidak muncul di taskbar (`src-tauri/tauri.conf.json`).
- Area transparan dibuat click-through. `island.rs` melacak kursor sekitar 60×/detik untuk tahu kapan kursor di atas pill, lalu mengirim `island://hover`. Menu tab ada di dalam panel (baris atas), jadi tidak ada area hover terpisah.
- Drop file dari Explorer ditangani drop target OLE sendiri di `dropzone.rs`, karena drop bawaan WebView2 tidak sampai ke window host (wry#1639).
- Notch disembunyikan saat ada app fullscreen di monitor yang sama.

### Mode island

State machine murni di `src/island/mode.ts` (`nextMode(mode, event)`), dites di `mode.test.ts`.

| Mode | Arti | Masuk lewat |
|---|---|---|
| `compact` | Pill kecil | `hoverLeave`, `blur`, `escape`, `dragLeave`, `toggle` |
| `expanded` | Panel terbuka dengan rail tab | `hoverEnter`, `toggle`, `dropped` |
| `drop` | File sedang diseret di atas notch | `dragEnter` |
| `hidden` (hanya di Rust dan hit area) | Auto-hide: `compact` yang diam jadi tab tipis di tepi atas layar. Diturunkan di frontend (`shapeOf`) dari `compact` + `Settings.autoHide` + tidak ada HUD/toast/notifikasi/izin Claude; Rust diberi tahu lewat `set_island_mode` supaya area hover-nya sebesar tab | `compact` saat `autoHide` menyala |

Isi pill compact dipilih berdasarkan prioritas: indikator (HUD) → toast → lagu yang diputar → Keby + cuaca + jam.

## Startup (`src-tauri/src/lib.rs`)

1. Plugin: single-instance (peluncuran kedua hanya membuka Pengaturan), log, updater, autostart, global shortcut.
2. `setup`: buka `keby.db` + migrasi → muat settings → posisikan dan tampilkan window island → pelacak kursor + drop target.
3. Terapkan settings (shortcut, autostart, tray). Kegagalan di sini tidak menghentikan startup.
4. Nyalakan watcher: clipboard, media, cuaca, lirik, HUD, notifikasi, server hook Claude, tray, cek update.

## Modul Rust

| Modul | Tanggung jawab |
|---|---|
| `lib.rs` | Merakit app: plugin, setup, daftar command |
| `island.rs` | Geometri dan posisi notch, pelacak kursor, click-through, sembunyi saat fullscreen, hemat memori WebView2 |
| `dropzone.rs` | Drop target OLE untuk file dari Explorer |
| `settings.rs` | Struct `Settings`, validasi, simpan/muat, terapkan perubahan, window Pengaturan |
| `db.rs` | Koneksi SQLite (WAL) + migrasi |
| `error.rs` | `AppError`, `AppResult<T>`, `tr(en, id)` untuk pesan dua bahasa |
| `clipboard.rs` | Riwayat clipboard, cek privasi, paste cepat |
| `shelf.rs` | Shelf file (hanya menyimpan path), thumbnail |
| `shell.rs` | Helper Windows Shell: thumbnail, drag-out file/teks, OCR |
| `convert.rs` | Konversi gambar (WIC), gambar → PDF, Word → PDF |
| `media.rs` | Lagu yang diputar + kontrol (GSMTC) |
| `volume.rs` | Volume sistem (Core Audio) |
| `lyrics.rs` | Lirik: `.lrc` lokal → LRCLIB, parser LRC, cache |
| `weather.rs` | Lokasi, Open-Meteo, Nominatim, cache |
| `hud.rs` | Indikator Caps Lock, volume, kecerahan, Bluetooth, Wi-Fi |
| `notify.rs` | Notifikasi app lain (`UserNotificationListener`, butuh identitas paket) |
| `tasks.rs` | Task kalender + pengingat |
| `claude.rs` | Server hook lokal `127.0.0.1:47823` untuk sesi Claude Code |
| `tray.rs` | Ikon tray + menu |
| `updater.rs` | Cek dan pasang update dari GitHub Releases |

Modul yang hanya jalan di Windows diberi `#[cfg(windows)]` di `lib.rs`.

## Command (frontend → Rust)

Semua command dibungkus wrapper bertipe di `src/lib/ipc.ts`. Nama di bawah adalah nama command Rust.

| Area | Command |
|---|---|
| Island | `get_island_layout`, `set_island_mode`, `list_monitors`, `set_lyrics_open`, `set_calendar_open` |
| Settings | `get_settings`, `get_settings_limits`, `update_settings`, `reset_settings`, `open_settings` |
| Clipboard | `clipboard_list`, `clipboard_copy`, `clipboard_drag_out`, `clipboard_ocr`, `clipboard_quick_paste`, `clipboard_quick_cancel`, `clipboard_pin`, `clipboard_delete`, `clipboard_clear`, `clipboard_image` |
| Shelf | `shelf_add`, `shelf_list`, `shelf_remove`, `shelf_clear`, `shelf_reveal`, `shelf_thumbnail`, `shelf_drag_out` |
| Konversi | `convert_files` (progress lewat `Channel`), `convert_save`, `convert_discard` |
| Musik | `media_get`, `media_cover`, `media_control`, `volume_get`, `volume_set` |
| Lirik | `lyrics_get`, `open_lyrics_folder` |
| Cuaca | `weather_get`, `weather_refresh`, `weather_search`, `open_location_settings` |
| Notifikasi | `notify_get`, `notify_request_access`, `notify_dismiss`, `notify_open`, `notify_clear`, `open_notification_settings` |
| Kalender | `tasks_list`, `tasks_add`, `tasks_take_due`, `tasks_set_done`, `tasks_delete` |
| Claude | `claude_state`, `claude_decide`, `claude_answer`, `claude_hooks_installed`, `claude_hooks_install` |
| Update | `update_check`, `update_install` |

Error dari command sampai ke frontend sebagai string (`AppError` di-serialize jadi teks).

## Event (Rust → frontend)

| Event | Dari | Isi |
|---|---|---|
| `island://hover` | `island.rs` | Kursor masuk/keluar pill atau rail |
| `island://cursor` | `island.rs` | Posisi kursor untuk mata Keby (hanya saat V2 aktif, ±20×/detik) |
| `island://drag` | `dropzone.rs` | File diseret masuk/keluar/di-drop |
| `island://toggle` | `lib.rs` (shortcut global) | Buka/tutup panel |
| `island://quick-paste` | `clipboard.rs` | Buka Clipboard dalam mode paste cepat |
| `settings://changed` | `settings.rs` | Settings baru, semua window ikut berubah |
| `clipboard://changed` | `clipboard.rs` | Pratinjau yang baru di-copy, atau `null` kalau daftar diubah |
| `media://changed` | `media.rs` | Lagu yang sedang diputar |
| `weather://changed` | `weather.rs` | Laporan cuaca + status/error |
| `hud://changed` | `hud.rs` | Caps Lock, volume, kecerahan, Bluetooth, Wi-Fi |
| `notify://new`, `notify://status` | `notify.rs` | Notifikasi baru; status izin akses |
| `claude://changed` | `claude.rs` | Status sesi dan permintaan izin Claude Code |
| `update://available` | `updater.rs` | Versi baru tersedia |

## Frontend

| Folder | Isi |
|---|---|
| `src/island/` | Komponen utama `Island.tsx`, bentuk notch, rail tab, maskot Keby, state machine mode, `useIsland` |
| `src/music/`, `clipboard/`, `shelf/`, `convert/`, `notify/`, `calendar/`, `timer/`, `weather/`, `claude/` | Satu folder per tab |
| `src/settings/` | Window Pengaturan (`SettingsApp.tsx`, kontrol, preview notch) |
| `src/v2/` | Tampilan V2: `KebyLamp.tsx`, `lamp.ts`, `v2.css`, font |
| `src/lib/` | `ipc.ts` (wrapper command + tipe + nama event), `i18n.ts` (kamus EN/ID), hook data (`useSettings`, `useMedia`, `useWeather`, `useLyrics`, `useVolume`, `useNotify`), `palette.ts` |

Pola hook data: ambil nilai awal lewat command, lalu dengarkan event-nya. Penulisan settings dan volume memakai pola latest-wins.

Tampilan V1/V2 dipilih lewat `Settings.uiVersion`; aturan CSS V2 semuanya di bawah `[data-ui="v2"]`, jadi V1 tidak terpengaruh.

## Data dan penyimpanan

| Lokasi | Isi |
|---|---|
| `%APPDATA%\com.keby.island\keby.db` | SQLite: shelf, settings (satu baris JSON), clipboard, cache cuaca dan lirik, task |
| `%APPDATA%\com.keby.island\clipboard\` | Gambar clipboard |
| `%APPDATA%\com.keby.island\lyrics\` | File `.lrc` milik user (`Artis - Judul.lrc`) |
| `%TEMP%\keby-convert-pending\` | Hasil konversi yang belum disimpan (dibersihkan saat start) |
| `%LOCALAPPDATA%\com.keby.island\logs\` | Log |

Migrasi (`db.rs`) berurutan dan append-only; indeks + 1 = `PRAGMA user_version`. Saat ini: v1 shelf, v2 settings, v3 clipboard, v4 cache cuaca dan lirik, v5 task, v6 pengingat task.

## Jaringan

App hanya menghubungi: Open-Meteo (cuaca), Nominatim (nama kota, koordinat dibulatkan ±1 km), LRCLIB (lirik, mati secara default), GitHub Releases (update). Tidak ada akun atau API key. Server hook Claude hanya mendengarkan di `127.0.0.1`.

## Packaging

- Installer NSIS: `npm run tauri build` → `src-tauri/target/release/bundle/nsis/`.
- Sparse package MSIX (`src-tauri/packaging/`) memberi `keby-island.exe` identitas paket, syarat Windows untuk membaca notifikasi app lain. Detail di [README → Notifikasi live](../README.md#notifikasi-live).
- Update diverifikasi dengan kunci publik di `tauri.conf.json`; rilis lewat `src-tauri/packaging/release.ps1`.
