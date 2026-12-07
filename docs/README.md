# Dokumentasi Keby Island

Keby Island adalah Dynamic Island untuk Windows 10/11: notch di tepi atas layar yang terbuka saat di-hover, berisi musik + lirik, clipboard, shelf file, notifikasi, kalender, konversi file, cuaca, timer, dan status sesi Claude Code. Versi saat ini: 0.2.0.

| Dokumen | Untuk apa |
|---|---|
| [ARCHITECTURE.md](ARCHITECTURE.md) | Cara kerja app: dua window, alur IPC, modul Rust, daftar command dan event, database, lokasi data |
| [DEVELOPMENT.md](DEVELOPMENT.md) | Setup, perintah build/test, langkah menambah fitur, masalah yang sering muncul |
| [../AGENTS.md](../AGENTS.md) | **Aturan kerja untuk AI agent** (termasuk aturan "satu fitur, langsung test") |
| [../README.md](../README.md) | Fitur dari sisi pengguna, fungsi tiap file, izin Windows, notifikasi live |
| [../PROGRESS.md](../PROGRESS.md) | Status tiap tahap dan kendala yang sudah diatasi |
| [../PRODUCT.md](../PRODUCT.md) | Pengguna, tujuan, batasan produk |
| [../DESIGN.md](../DESIGN.md) | Sistem desain |

## Untuk AI agent

Aturan ada di [`AGENTS.md`](../AGENTS.md) di root repo, format yang dibaca langsung oleh Codex, Cursor, Copilot, dan harness lain. `CLAUDE.md` dan `GEMINI.md` hanya mengimpor file itu, jadi sumber aturannya satu. Kalau harness kamu tidak memuatnya otomatis, baca `AGENTS.md` secara manual sebelum mulai.

## Stack

| Lapisan | Teknologi |
|---|---|
| Shell desktop | Tauri 2 (WebView2), installer NSIS, updater bertanda tangan |
| Backend | Rust 1.89+, crate `windows` 0.62 (WinRT + Win32), `rusqlite` (SQLite bundled), `reqwest`, `tokio` |
| Frontend | React 19, TypeScript 7, Tailwind 4, Vite 8 |
| Test | Vitest (frontend), `cargo test` (backend) |
