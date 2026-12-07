# AGENTS.md — Keby Island

Aturan untuk semua AI coding agent (Claude Code, Codex, Cursor, Gemini CLI, Copilot, dan lainnya) yang bekerja di repo ini. Baca file ini dulu sebelum mengubah apa pun.

Keby Island = Dynamic Island untuk Windows. Tauri 2 + Rust (backend, `src-tauri/`) dan React 19 + TypeScript + Tailwind 4 (UI, `src/`).

## Dokumentasi

| File | Isi |
|---|---|
| [docs/README.md](docs/README.md) | Indeks dokumentasi |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | Arsitektur, alur IPC, daftar command dan event, database |
| [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) | Setup, perintah build/test, cara menambah fitur |
| [README.md](README.md) | Fitur dari sisi pengguna, fungsi tiap file, izin Windows |
| [PROGRESS.md](PROGRESS.md) | Status tiap tahap, kendala yang sudah diatasi |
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

Jalankan yang relevan dengan bagian yang diubah (ubah frontend dan backend = jalankan semuanya):

```powershell
# Frontend
npm test            # Vitest
npm run build       # tsc --noEmit + vite build

# Backend (dari folder src-tauri) — WAJIB pakai folder target terpisah
$env:CARGO_TARGET_DIR = "$env:LOCALAPPDATA\Temp\keby-test-target"
cargo test --lib
```

Versi bash: `CARGO_TARGET_DIR="$LOCALAPPDATA/Temp/keby-test-target" cargo test --lib`

Logika baru yang tidak sepele (cabang, parser, state machine) harus meninggalkan minimal satu test: `*.test.ts` di sebelah filenya, atau `#[cfg(test)]` di modul Rust-nya.

## Aturan 2: agent tidak menjalankan aplikasinya

- Jangan jalankan `npm run tauri dev` atau `npm run tauri build`, jangan simulasi mouse/drag, jangan ambil screenshot app. Test GUI dilakukan user sendiri; tugas agent adalah memberi langkah test manual yang jelas.
- Jangan pakai `src-tauri/target` untuk `cargo test`/`cargo build`. Folder itu dipakai `tauri dev` milik user dan akan bentrok (`Access is denied` di `keby-island.exe`).
- Jangan `taskkill` proses `keby-island.exe` tanpa diminta.

## Aturan 3: konvensi kode

- Semua teks UI lewat `src/lib/i18n.ts`, selalu dua bahasa (Inggris + Indonesia). Pesan error dari Rust yang tampil ke user pakai `error::tr(en, id)`.
- Frontend memanggil Rust hanya lewat wrapper bertipe di `src/lib/ipc.ts`, jangan `invoke()` langsung dari komponen.
- Command Rust mengembalikan `AppResult<T>` (`src-tauri/src/error.rs`) dan harus didaftarkan di `generate_handler!` dalam `src-tauri/src/lib.rs`.
- Migrasi database di `src-tauri/src/db.rs` bersifat append-only: tambah entri baru di akhir, jangan ubah yang sudah ada.
- Window island tidak pernah di-resize (tetap 1000×400 logical); animasi pill murni CSS.
- Tampilan V1 dan V2 dua-duanya harus tetap jalan. Gaya V2 hanya di `src/v2/` di bawah selector `[data-ui="v2"]`.
- Data user tetap lokal. Jangan menambah pengiriman data ke luar, API key, atau akun.
- Jangan menambah dependency untuk hal yang bisa dikerjakan beberapa baris kode atau fitur Windows/browser bawaan.
- Komentar kode dalam Bahasa Inggris (mengikuti kode yang ada), singkat, hanya menjelaskan "kenapa".

## Aturan 4: setelah selesai

- Kalau menambah/menghapus file, command, event, atau fitur: perbarui `README.md` (tabel fitur dan fungsi file) dan `docs/ARCHITECTURE.md` (tabel command/event).
- Kalau status sebuah tahap berubah: perbarui `PROGRESS.md`.
- Setelah satu fitur selesai dan semua pemeriksaan otomatis lulus (beserta pembaruan dokumen terkait), otomatis jalankan `git add`, `git commit` dengan pesan singkat sesuai fitur, dan `git push` ke remote.
- Laporkan apa adanya: test yang gagal atau langkah yang dilewati harus disebut.
