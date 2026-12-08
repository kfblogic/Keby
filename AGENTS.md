# AGENTS.md — Keby Island

Aturan untuk semua AI coding agent (Claude Code, Codex, Cursor, Gemini CLI, Copilot, dan lainnya) yang bekerja di repo ini. Baca file ini dulu sebelum mengubah apa pun.

Keby Island = Dynamic Island untuk Windows. Aplikasi native murni Rust + Slint (renderer software, tanpa WebView/Node/Tauri) di `native/`.

## Dokumentasi

| File | Isi |
|---|---|
| [docs/README.md](docs/README.md) | Indeks dokumentasi |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | Arsitektur native Slint + Rust, thread model, modul, database |
| [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) | Setup, perintah build/test, cara menambah fitur |
| [README.md](README.md) | Fitur dari sisi pengguna, struktur file, izin Windows |
| [PROGRESS.md](PROGRESS.md) | Status fitur, riwayat migrasi, kendala yang sudah diatasi |
| [PRODUCT.md](PRODUCT.md), [DESIGN.md](DESIGN.md) | Arah produk dan sistem desain |

## Aturan 1 (WAJIB): satu fitur, langsung test, baru fitur berikutnya

Kalau satu permintaan berisi lebih dari satu fitur, perbaikan, atau perubahan:

1. **Pecah dulu** jadi daftar fitur bernomor dan tunjukkan urutannya ke user.
2. **Kerjakan fitur nomor 1 saja.** Jangan menyentuh kode untuk fitur lain.
3. **Langsung test fitur itu** dengan pemeriksaan otomatis di bawah. Semua harus lulus.
4. **Laporkan** hasilnya (perintah yang dijalankan + lulus/gagal) dan beri **langkah test manual bernomor** untuk fitur itu, lengkap dengan hasil yang diharapkan.
5. **Tunggu user mengonfirmasi** test manualnya, kecuali user sudah bilang boleh lanjut tanpa menunggu.
6. Baru ulangi dari langkah 2 untuk fitur berikutnya.

Dilarang:

- Mengerjakan semua fitur dulu lalu test sekali di akhir.
- Lanjut ke fitur berikutnya saat test fitur sekarang masih gagal. Perbaiki dulu sampai lulus.
- Mencampur perubahan dua fitur dalam satu langkah, supaya kalau ada yang rusak langsung jelas fitur mana penyebabnya.

Aturan ini juga berlaku kalau pekerjaan dibagi ke subagent: tiap fitur tetap selesai dan lulus test satu per satu, bukan dikerjakan paralel lalu digabung.

### Pemeriksaan otomatis per fitur

WAJIB pakai folder target terpisah supaya tidak bentrok dengan binary yang sedang dijalankan user:

```powershell
$env:CARGO_TARGET_DIR = "$env:LOCALAPPDATA\Temp\keby-native-test"
cargo test --manifest-path native/Cargo.toml
$env:RUSTFLAGS = "-D warnings"
cargo check --manifest-path native/Cargo.toml --tests
```

Logika baru yang tidak sepele (cabang, parser, state machine) harus meninggalkan minimal satu unit test (`#[cfg(test)]`) di modul Rust-nya.

## Aturan 2: agent tidak menjalankan aplikasinya

- Jangan jalankan `keby-island.exe` atau `cargo run`, jangan simulasi mouse/drag, jangan ambil screenshot app. Test GUI dilakukan user sendiri; tugas agent adalah memberi langkah test manual yang jelas.
- Jangan pakai `native/target` untuk `cargo test`/`cargo check`. Folder itu dipakai build/run milik user dan akan bentrok (`Access is denied` di `keby-island.exe`).
- Jangan `taskkill` proses `keby-island.exe` tanpa diminta.

## Aturan 3: konvensi kode

- Semua teks UI lewat `native/src/strings.rs`, selalu dua bahasa (Inggris + Indonesia).
- Semua permintaan HTTP memakai `native/src/http.rs` (WinHTTP bawaan Windows) tanpa menambah crate HTTP/TLS baru.
- Migrasi database di `native/src/db.rs` bersifat append-only: tambah entri baru di akhir, jangan ubah yang sudah ada.
- Window island tidak pernah di-resize (tetap `1130×632` logical); animasi pill murni Slint di dalam window.
- Data user tetap lokal. Jangan menambah pengiriman data ke luar, API key, atau akun.
- Jangan menambah dependency untuk hal yang bisa dikerjakan beberapa baris kode atau fitur Windows bawaan.
- Komentar kode dalam Bahasa Inggris (mengikuti kode yang ada), singkat, hanya menjelaskan "kenapa".

## Aturan 4: setelah selesai

- Kalau menambah/menghapus file, modul, atau fitur: perbarui `README.md` dan `docs/ARCHITECTURE.md`.
- Kalau status sebuah tahap berubah: perbarui `PROGRESS.md`.
- Setelah satu fitur selesai dan semua pemeriksaan otomatis lulus (beserta pembaruan dokumen terkait), otomatis jalankan `git add`, `git commit` dengan pesan singkat sesuai fitur, dan `git push` ke remote.
- Laporkan apa adanya: test yang gagal atau langkah yang dilewati harus disebut.
