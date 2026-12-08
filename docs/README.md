# Dokumentasi Keby Island

Keby Island adalah Dynamic Island untuk Windows 10/11: notch di tepi atas layar yang terbuka saat di-hover, berisi musik + lirik, clipboard, shelf file, notifikasi, kalender, timer, konversi file, cuaca, terjemah, dan status sesi Claude Code.

| Dokumen | Untuk apa |
|---|---|
| [ARCHITECTURE.md](ARCHITECTURE.md) | Cara kerja app native Slint + Rust: window, thread model, modul, database, packaging |
| [DEVELOPMENT.md](DEVELOPMENT.md) | Setup, perintah build/test, langkah menambah fitur, masalah yang sering muncul |
| [../AGENTS.md](../AGENTS.md) | **Aturan kerja untuk AI agent** (termasuk aturan "satu fitur, langsung test") |
| [../README.md](../README.md) | Fitur dari sisi pengguna, fungsi tiap file, izin Windows, notifikasi live |
| [../PROGRESS.md](../PROGRESS.md) | Status fitur, riwayat migrasi native, kendala yang sudah diatasi |
| [../PRODUCT.md](../PRODUCT.md) | Pengguna, tujuan, batasan produk |
| [../DESIGN.md](../DESIGN.md) | Sistem desain |

## Untuk AI agent

Aturan ada di [`AGENTS.md`](../AGENTS.md) di root repo, format yang dibaca langsung oleh Codex, Cursor, Copilot, dan harness lain. `CLAUDE.md` dan `GEMINI.md` hanya mengimpor file itu, jadi sumber aturannya satu.

## Stack

| Lapisan | Teknologi |
|---|---|
| UI & Window | Slint 1.19 (backend `winit`, renderer software — tanpa WebView2) |
| Backend & OS | Rust 1.89+, crate `windows` 0.62 (WinRT + Win32 + WinHTTP), `rusqlite` (SQLite bundled), `tray-icon`, `minisign-verify` |
| Packaging & Update | `cargo-packager` (installer NSIS), sparse package MSIX (identitas notifikasi), GitHub Releases (`kfblogic/Keby`) |
| Test | `cargo test --manifest-path native/Cargo.toml` + renderer PNG headless (`render.rs`) |
