# Rancangan: UI native Rust (tanpa WebView) untuk Keby Island

Status: **disetujui 2026-11-30; fitur 1 dikerjakan.** Spike pengukuran sudah dibuat di `D:\Projek\keby-spike-slint` (throwaway, di luar repo).

## Tujuan

Menurunkan pemakaian RAM Keby Island dengan menghapus WebView2 dari jalur idle dan jalur pakai sehari-hari.

Bukan tujuan: fitur baru, perubahan desain, dukungan platform selain Windows.
Anti-tujuan: UI yang lebih lambat atau patah dari sekarang, atau RAM akhir yang ternyata tidak lebih kecil.

## Keputusan user (2026-11-30)

| Hal | Keputusan |
|---|---|
| Arah | Opsi B: UI native penuh |
| Validasi | Spike dulu (sudah dikerjakan) |
| Framework | Slint |
| Terjemah | Tetap, lewat WebView yang dibuat hanya saat tab dibuka |
| Tampilan | V2 saja (V1 dan aturan "dua-duanya jalan" dicabut saat cutover) |
| Updater | Diganti, bukan dihapus |
| Installer | `cargo-packager` |
| Lisensi Keby | Belum ada |
| Pengaturan | Ditulis native |

## Hasil spike

Jendela 1000x400 transparan, tanpa frame, topmost, pill melebar saat hover:

| Renderer | Private working set | Working set | Commit |
|---|---|---|---|
| software | 5 MB | ~22 MB | 6 MB |
| femtovg (OpenGL) | ~34 MB | ~105 MB | ~55 MB |

Transparansi terverifikasi lewat sampel piksel layar untuk kedua renderer. **Keputusan: renderer software.**
Belum terukur: CPU saat animasi, teks CJK, input teks, glass/tint, drag-drop, click-through, dan RAM app penuh. Angka spike bukan prediksi RAM akhir.

## Kendala utama: Tauri tidak bisa dipertahankan

Tauri memakai event loop `tao`, Slint (`backend-winit`) memakai `winit`. Keduanya ingin memiliki thread utama Windows dan tidak bisa berjalan berdampingan. Jadi **Tauri dilepas sepenuhnya** dan semua yang dipinjam dari Tauri diganti.

### Inventaris yang harus diganti

| Dipakai sekarang | Pengganti native |
|---|---|
| `tauri_plugin_single_instance` (`lib.rs`: launch kedua membuka Pengaturan) | Named mutex + kanal ke instance pertama (named pipe / pesan window) |
| `tauri_plugin_autostart` | Kunci registri `HKCU\...\Run` |
| `tauri_plugin_global_shortcut` (shortcut quick paste) | `RegisterHotKey` + parser shortcut sendiri (`src/lib/shortcut.ts` hari ini) |
| `tray.rs` (`tray-icon` lewat Tauri) | crate `tray-icon` langsung, atau `Shell_NotifyIcon` |
| `tauri_plugin_updater` + `updater.rs` + `latest.json` bertanda tangan | **Diganti** (keputusan user): cek GitHub release, verifikasi minisign, jalankan installer. Detail di fitur 16 |
| `tauri_plugin_log` | `log` + `fern`/`simplelog` ke `%LOCALAPPDATA%\com.keby.island\logs` (lokasi sama, supaya log lama tetap dikenali) |
| `app_data_dir`, `State<T>`, `Manager` | Struct state biasa + path lewat `dirs`/`SHGetKnownFolderPath` (identifier `com.keby.island` dipertahankan agar DB dan pengaturan lama terbaca) |
| 59 `#[tauri::command]` di 13 modul | Fungsi biasa, dipanggil dari callback Slint |
| `app.emit(EVENT, payload)` di media, hud, notify, claude, tasks, weather, dropzone, clipboard, shelf, settings | `std::sync::mpsc`/`tokio` channel ke thread UI, diterapkan lewat `slint::invoke_from_event_loop` |
| `WebviewWindow` di `island.rs`, `settings.rs` | HWND milik Slint (`raw-window-handle`) + `windows-rs` untuk posisi, topmost, click-through (`WS_EX_TRANSPARENT`), sembunyi saat fullscreen |
| Window Pengaturan berbasis WebView (`settings.rs`) | Window Slint kedua |
| Jendela Terjemah (tidak ada sekarang) | WebView2 dibuat langsung lewat `webview2-com`/`wry` di HWND mentah, dihancurkan saat tab ditutup. Bukan jendela Tauri |
| Bundler Tauri: NSIS, `build-sparse.ps1` (paket sparse), `createUpdaterArtifacts`, `installerHooks` | `cargo-packager` (keputusan user). Paket sparse dan hook installer perlu dibawa; apakah paket sparse dipertahankan diputuskan di fitur 16 |
| Konfigurasi tauri.conf.json: ikon, jendela 1000x400, CSP | Ikon dan ukuran dipindah ke kode/`build.rs` (`winres` untuk ikon exe) |

Yang bisa dipakai ulang hampir apa adanya: logika bersih di `media.rs`, `lyrics.rs`, `weather.rs`, `clipboard.rs`, `convert.rs`, `shell.rs`, `dropzone.rs` (sudah OLE native), `claude.rs`, `tasks.rs`, `db.rs`, `error.rs`. Yang berubah hanya sambungannya ke Tauri (command, `State`, `emit`).

### Pola sambungan backend → UI

```
thread backend (media::watch, hud, ...)
   └─ kirim UiMsg lewat channel ──► slint::invoke_from_event_loop(|| ui.set_xxx(...))
callback Slint (klik, hover) ──► fungsi backend langsung (spawn_blocking bila lama)
```

Satu enum `UiMsg` per domain, bukan satu enum global, supaya modul tetap terpisah.

## Pendekatan pengerjaan

Binary baru di folder `native/` (workspace Cargo terpisah dari `src-tauri/`). Aplikasi Tauri lama **tetap jalan dan tetap bisa dibuild** sampai paritas fitur tercapai; tidak ada fase di mana app rusak. Modul backend disalin lalu dilepas dari Tauri di sisi `native/`, bukan dikerjakan di tempat, karena dua event loop tidak bisa hidup di satu binary. Konsekuensinya ada duplikasi sementara; dihapus saat cutover.

Cutover (langkah terakhir): hapus `src/`, `src-tauri/`, `package.json`, `vite`/`vitest`/Tailwind, lalu perbarui `AGENTS.md`, `README.md`, `docs/ARCHITECTURE.md`, `docs/DEVELOPMENT.md`, `PROGRESS.md`. Aturan 3 di `AGENTS.md` (i18n.ts, ipc.ts, generate_handler, V1/V2, jendela 1000x400 tidak di-resize, animasi pill CSS) menjadi usang dan harus ditulis ulang.

## Urutan fitur (Aturan 1: satu fitur, test, konfirmasi)

Tiap nomor selesai, lulus tes, dan dikonfirmasi user sebelum nomor berikutnya.

1. **Fondasi + notch compact**: crate `native/`, window Slint transparan topmost, posisi/anchor notch, DPI/auto-scale, hover membuka/menutup dengan data statik. Ukur RAM dan CPU idle. Logging ke file dan path data ditunda ke fitur 3 (belum dibutuhkan; log ke stderr dulu).
2. **Perilaku window**: click-through di luar pill, sembunyi saat fullscreen, naik ke topmost (kasus Snipping Tool), multi-monitor (`island.rs`).
3. **Siklus hidup app**: single-instance, tray, autostart, hotkey global.
4. **Idle**: jam/tanggal, mood, bentuk pill sesuai pengaturan.
5. **Pengaturan**, dipecah: **5a** model + muat dari `keby.db` + penerapan ke island (tanpa jendela, tanpa menulis); **5b** jendela Pengaturan native + halaman Tampilan + simpan; **5c** halaman Perilaku, Shortcut, Startup, Bahasa, Tentang, dan glass. Halaman modul lain (musik, clipboard, dst.) datang bersama fitur modulnya. Peluncuran kedua dan ikon tray membuka Pengaturan mulai 5b. `launch_at_startup` dari DB tidak disinkronkan ke registri saat start: dua app (Tauri dan native) akan sama-sama menjalankan diri saat login; kotak centang di Pengaturan 5c yang mengatur nilai registri native.
6. **Musik**: `media.rs` + cover + tint, lalu lirik (`lyrics.rs`).
7. **HUD + volume** (`hud.rs`, `volume.rs`).
8. **Notifikasi** (`notify.rs`).
9. **Kalender + timer**.
10. **Cuaca**.
11. **Clipboard** (`clipboard.rs`, quick paste).
12. **Shelf + drop zone** (`shelf.rs`, `dropzone.rs`, thumbnail shell).
13. **Konversi file** (`convert.rs`).
14. **Claude** (`claude.rs` + hooks).
15. **Terjemah** lewat WebView sesaat.
16. **Pengemasan + updater**: installer, paket sparse, mekanisme update.
17. **Cutover**: hapus Tauri/React, perbarui semua dokumen.

Urutan 3 sebelum fitur isi sengaja: app tanpa tray/single-instance tidak bisa dipakai harian saat mulai diuji user.

## Risiko

- RAM app penuh bisa mendekati angka lama. Mitigasi: ukur di akhir fitur 1, 6, 11, dan 12; berhenti dan lapor kalau tidak lebih kecil.
- Renderer software memakai CPU saat animasi. Mitigasi: ukur di fitur 1; layout dibuat statis kecuali pill.
- Glass/tint ala CSS tidak ada padanan langsung. Tampilan akan berbeda sedikit; blur kaca asli Windows (acrylic) bisa dicoba lewat DWM.
- Teks (CJK, emoji, IME) di Slint belum diuji. Mitigasi: uji judul lagu Jepang di fitur 6.
- Lisensi Slint: `GPL-3.0-only OR Royalty-free-2.0 OR Software-3.0`. Repo tidak punya file lisensi. Royalty-free-2.0 diperkirakan mensyaratkan atribusi; **teksnya belum dibaca**.
- Dua tampilan (V1/V2) menjadi satu: fitur V2 yang dibuang (lamp, font di `src/v2/fonts`) hilang.

## Terbuka (butuh keputusan user)

1. Lisensi Keby (menentukan jalur lisensi Slint). Tidak menghalangi fitur 1-15.
2. Paket sparse (`build-sparse.ps1`): dipertahankan atau tidak (fitur 16).

## Diserahkan ke pembangun

Struktur modul di `native/`, pilihan `fern` vs `simplelog`, format pesan antar thread, dan detail `.slint` per layar.
