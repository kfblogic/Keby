# Panduan Development

AI agent: baca [`AGENTS.md`](../AGENTS.md) dulu. Aturan di sana (satu fitur → langsung test → fitur berikutnya; agent tidak menjalankan app) mengikat.

## Prasyarat (Windows 10/11)

- MSVC C++ Build Tools + Windows SDK
- Rust toolchain `stable-msvc` (minimal 1.89)
- Node.js 22 atau lebih baru
- WebView2 (bawaan Windows 11)

Perintah instalasinya ada di [README → Prasyarat](../README.md#prasyarat-windows-1011).

## Perintah

| Perintah | Fungsi | Siapa yang menjalankan |
|---|---|---|
| `npm install` | Pasang dependency | Siapa saja |
| `npm test` | Test frontend (Vitest) | Agent, setiap selesai satu fitur |
| `npm run build` | `tsc --noEmit` + build Vite | Agent, setiap selesai satu fitur |
| `cargo test --lib` (di `src-tauri`, dengan `CARGO_TARGET_DIR` terpisah) | Test backend | Agent, setiap selesai satu fitur |
| `npm run tauri dev` | Jalankan app (hot reload) | **User saja** |
| `npm run tauri build` | Buat installer NSIS | **User saja** |

Test backend selalu pakai folder target terpisah supaya tidak bentrok dengan `tauri dev` yang sedang jalan:

```powershell
cd src-tauri
$env:CARGO_TARGET_DIR = "$env:LOCALAPPDATA\Temp\keby-test-target"
cargo test --lib
```

## Alur kerja banyak fitur

Ringkasan dari `AGENTS.md` Aturan 1:

```
pecah jadi daftar fitur
└─ untuk tiap fitur, berurutan:
     1. kerjakan fitur itu saja
     2. npm test + npm run build + cargo test --lib (yang relevan)
     3. gagal? perbaiki sampai lulus, jangan lanjut
     4. laporkan hasil + beri langkah test manual
     5. tunggu konfirmasi user
```

Tidak boleh mengerjakan semua fitur dulu baru test di akhir.

## Menambah fitur

Urutan yang biasa dipakai untuk fitur baru yang punya backend dan tab sendiri:

1. **Backend**: buat `src-tauri/src/<fitur>.rs`. Command memakai `#[tauri::command]` dan mengembalikan `AppResult<T>`.
2. **Daftarkan** di `src-tauri/src/lib.rs`: `mod <fitur>;`, command di `generate_handler![...]`, dan watcher di `setup` kalau ada. Beri `#[cfg(windows)]` kalau memakai Windows API.
3. **Windows API baru**: tambah nama fiturnya di daftar `features` crate `windows` dalam `src-tauri/Cargo.toml`.
4. **Database**: tambah migrasi baru di akhir daftar dalam `db.rs`. Jangan ubah migrasi lama.
5. **Setting baru**: tambah field di struct `Settings` (`settings.rs`, dengan default + validasi) dan di tipe `Settings` (`src/lib/ipc.ts`). Nama field Rust snake_case, sampai di frontend camelCase.
6. **IPC**: tambah wrapper bertipe, tipe data, dan nama event di `src/lib/ipc.ts`.
7. **Teks**: tambah semua teks UI di `src/lib/i18n.ts`, Inggris dan Indonesia.
8. **UI**: buat `src/<fitur>/<Fitur>.tsx`, pasang tabnya di `src/island/Rail.tsx` dan `src/island/Island.tsx`. Pengaturannya di `src/settings/SettingsApp.tsx`.
9. **V2**: cek tampilannya juga di V2; gaya khusus V2 masuk `src/v2/v2.css` di bawah `[data-ui="v2"]`.
10. **Test**: logika murni (parser, state, format) ditaruh di fungsi terpisah dan diberi test.
11. **Dokumen**: perbarui tabel di `README.md` dan `docs/ARCHITECTURE.md`.

Window atau izin event baru perlu ditambahkan di `src-tauri/capabilities/`.

## Test

- Frontend: file `*.test.ts` di sebelah kode yang dites, environment `node` (tanpa DOM). Yang dites adalah logika murni: state machine mode, palet warna, lirik, cuaca, shortcut, timer, kalender.
- Backend: `#[cfg(test)]` di dalam modulnya. Test yang butuh file contoh memakai `src-tauri/src/testdata/`.
- GUI tidak dites otomatis. Setiap fitur diakhiri daftar langkah test manual untuk user.

## Masalah yang sering muncul

| Gejala | Penyebab dan solusi |
|---|---|
| `Access is denied` pada `target\debug\keby-island.exe` | Instance dev lama masih hidup dan mengunci exe. Cek dengan `Get-CimInstance Win32_Process -Filter "Name='keby-island.exe'"`. User yang memutuskan untuk mematikannya (`taskkill /IM keby-island.exe /F`) |
| `tauri dev` user berhenti saat agent menjalankan `cargo test` | Agent memakai `src-tauri/target`. Pakai `CARGO_TARGET_DIR` terpisah |
| `Are you sure you have RC.EXE in your $PATH` saat build | Set `$env:RC` ke `rc.exe` dari Windows SDK (lihat README) |
| Island macet di `about:blank` saat dev | Vite ikut memantau `src-tauri/target`. Sudah diabaikan di `vite.config.ts`, jangan dihapus |
| Tab Notifikasi berstatus "tanpa identitas" | Sparse package belum terdaftar. Lihat [README → Notifikasi live](../README.md#notifikasi-live) |
| Build gagal karena butuh CMake/NASM | `reqwest`/updater harus tetap `native-tls`, jangan kembali ke rustls default (aws-lc) |

## UI native (`native/`, dalam pengerjaan)

Crate terpisah dari `src-tauri/` (satu fitur per langkah, lihat [rancangan](superpowers/specs/2026-11-30-native-ui-design.md)).

| Perintah | Fungsi | Siapa yang menjalankan |
|---|---|---|
| `cargo test` (di `native`, `CARGO_TARGET_DIR` terpisah) | Test native | Agent |
| `cargo run --release` (di `native`) | Jalankan notch native. Keluar: Ctrl+C di terminal, menu tray (klik kanan **ikon di tray taskbar**, bukan notch) atau tombol "Keluar" di panel. Log: `%LOCALAPPDATA%\com.keby.island\logs\keby-native.log`. Tutup instance lama dan app Tauri dulu (shortcut Ctrl+Alt+K dan file exe dipakai bersama) | **User saja** |
| `KEBY_RENDER_OUT=<folder> cargo test render -- --ignored` (di `native`) | Gambar island ke PNG tanpa menjalankan app (untuk memeriksa tampilan) | Agent |
