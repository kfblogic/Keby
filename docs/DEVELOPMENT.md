# Panduan Development

AI agent: baca [`AGENTS.md`](../AGENTS.md) dulu. Aturan di sana (satu fitur → langsung test → fitur berikutnya; agent tidak menjalankan app) mengikat.

## Prasyarat (Windows 10/11)

- MSVC C++ Build Tools + Windows SDK
- Rust toolchain `stable-msvc` (minimal 1.89)
- Opsional untuk rilis: `cargo-packager` (`cargo install cargo-packager --locked`), `minisign`, dan GitHub CLI (`gh`)

Perintah instalasinya ada di [README → Prasyarat](../README.md#prasyarat-windows-1011).

## Perintah

| Perintah | Fungsi | Siapa yang menjalankan |
|---|---|---|
| `cargo test --manifest-path native/Cargo.toml` (dengan `CARGO_TARGET_DIR` terpisah) | Test unit & integrasi Rust | Agent, setiap selesai satu fitur |
| `RUSTFLAGS="-D warnings" cargo check --manifest-path native/Cargo.toml --tests` | Cek kompilasi + Slint tanpa warning | Agent, setiap selesai satu fitur |
| `KEBY_RENDER_OUT=<dir> cargo test --manifest-path native/Cargo.toml render -- --ignored` | Render PNG headless lewat software renderer Slint | Agent (opsional) |
| `cargo build --release --manifest-path native/Cargo.toml` | Build binary rilis (`native/target/release/keby-island.exe`) | **User saja** |
| `cargo run --release --manifest-path native/Cargo.toml` | Jalankan Keby Island | **User saja** |
| `powershell -ExecutionPolicy Bypass -File native\packaging\release.ps1 -Notes "..."` | Build installer NSIS + tanda tangan Minisign + publish ke `kfblogic/Keby` | **User saja** |

Test selalu pakai folder target terpisah supaya tidak bentrok dengan binary yang sedang dijalankan user:

```powershell
$env:CARGO_TARGET_DIR = "$env:LOCALAPPDATA\Temp\keby-native-test"
cargo test --manifest-path native/Cargo.toml
$env:RUSTFLAGS = "-D warnings"
cargo check --manifest-path native/Cargo.toml --tests
```

## Alur kerja banyak fitur

Ringkasan dari `AGENTS.md` Aturan 1:

```
pecah jadi daftar fitur
└─ untuk tiap fitur, berurutan:
     1. kerjakan fitur itu saja
     2. cargo test + cargo check (-D warnings)
     3. gagal? perbaiki sampai lulus, jangan lanjut
     4. laporkan hasil + beri langkah test manual
     5. tunggu konfirmasi user
```

## Menambah fitur

1. **Logika & Windows API**: buat `native/src/<fitur>.rs`, daftarkan `mod <fitur>;` di `native/src/main.rs`.
2. **Windows API baru**: tambah nama fiturnya di daftar `features` crate `windows` dalam `native/Cargo.toml`.
3. **Jaringan**: pakai `native/src/http.rs` (WinHTTP), jangan tambah crate HTTP/TLS baru.
4. **Database**: tambah migrasi baru di akhir daftar dalam `native/src/db.rs` (append-only).
5. **Pengaturan**: tambah field di `Settings` (`native/src/settings.rs`, dengan default + validasi) dan tampilkan di `native/src/settings_window.rs` + `native/ui/settings.slint`.
6. **Teks**: tambah semua teks UI di `native/src/strings.rs` (Inggris + Indonesia).
7. **UI Slint**: buat `native/ui/<fitur>.slint`, impor di `native/ui/app.slint` & `native/ui/pill.slint`, hubungkan callback di `native/src/island.rs`.
8. **Test**: logika murni (parser, state machine, format) ditaruh di fungsi terpisah dengan `#[cfg(test)]`.
9. **Dokumen**: perbarui `README.md` dan `docs/ARCHITECTURE.md`.

## Masalah yang sering muncul

| Gejala | Penyebab dan solusi |
|---|---|
| `Access is denied` pada `keby-island.exe` saat build | Instance lama masih hidup dan mengunci exe. Tutup lewat klik kanan ikon tray → Keluar, atau `taskkill /IM keby-island.exe /F` |
| `cargo test` bentrok dengan build user | Pakai `$env:CARGO_TARGET_DIR = "$env:LOCALAPPDATA\Temp\keby-native-test"` |
| Tab Notifikasi berstatus "tanpa identitas" | Sparse package belum terdaftar. Lihat [README → Notifikasi live](../README.md#notifikasi-live) |
| Top bar eksternal (mis. MyDockFinder) mendorong notch | `win.rs` memasang subclass `WM_WINDOWPOSCHANGING` (`anchor_wnd_proc`) untuk mengunci posisi di tepi atas |
