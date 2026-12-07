Pasang maskot Keby versi baru (8 ekspresi) ke dalam app, ganti ikon app, dan pastikan ikon installer NSIS terpakai. Semua aset sudah ada di repo, jangan gambar ulang dari nol.

## Sumber aset (baca dulu)
- `assets/mascot/README.md` berisi tabel ekspresi ↔ state dan palet warna.
- `assets/mascot/keby.mjs` adalah generator SVG. Ini SUMBER KEBENARAN geometri tiap ekspresi: objek `MOODS` (bentuk mata, mulut, alis, headphone, tunas `up`/`droop`, posisi telinga, opasitas pipi) dan fungsi `base()` (kaki, tunas, telinga + dalam telinga, badan, kilau, pipi). Salin path/koordinatnya apa adanya ke JSX.
- `assets/mascot/keby-<mood>-plain.svg` dipakai sebagai referensi visual, viewBox `0 0 32 28`.
- `assets/mascot/png/keby-icon-aurora.png` (1024 px) adalah ikon app baru.
- `src-tauri/icons/installer/` berisi `installer.ico`, `header.bmp`, `sidebar.bmp`. Ketiganya sudah dipasang di `src-tauri/tauri.conf.json` → `bundle.windows.nsis`.

## 1. `src/island/Keby.tsx`: 8 ekspresi
- Perluas `Mood` menjadi `"idle" | "vibe" | "nom" | "yay" | "whoa" | "hmm" | "oops" | "sleep"`.
- `KebyFace` menggambar ekspresi itu persis seperti `keby.mjs` (versi plain, TANPA properti seperti not balok, bintang, file, tanda seru, titik tiga, tetes keringat, dan z). ViewBox tetap `0 0 32 28` supaya ukuran 28px di notch tidak berubah.
- Warna mengikuti tint, jangan hardcode hijau:
  - badan + telinga: `rgb(var(--tint, 52 211 153))`
  - kaki + dalam telinga (shade): `color-mix(in srgb, rgb(var(--tint, 52 211 153)) 62%, black)`
  - daun tunas: `color-mix(in srgb, rgb(var(--tint, 52 211 153)) 40%, white)`; batang: `color-mix(in srgb, rgb(var(--tint, 52 211 153)) 75%, black)`
  - tinta `#0b0b0c`, pipi `#ffa3bd` (opasitas per mood dari `keby.mjs`), lidah `#ff6f96`, highlight putih.
  - Pakai `style={{ fill: ... }}`, bukan atribut `fill`, supaya `color-mix` dan CSS var jalan.
- Pertahankan class animasi yang sudah ada (`keby-body`, `keby-eyes`) dan tambah `keby-feet`/`keby-foot-l`/`keby-foot-r` + `keby-sprout`.
- Tambah komponen kecil `KebyBadge({ mood, size })` untuk Keby yang diam (tanpa jalan-jalan) di toast, HUD, drop, dan now-playing.
- `WanderingKeby` tetap seperti sekarang, tapi menerima semua mood. Hanya `sleep` yang membuatnya diam (`keby-lane-still`) dan menampilkan z.

## 2. Animasi (`src/styles.css`, blok `.keby-*`)
Semua animasi pendek dan halus:
- kaki melangkah bergantian saat jalan (`keby-foot-l`/`r`, translateY -0.6px, selaras `keby-walk`)
- `vibe`: badan goyang kiri-kanan ±4° mengikuti ketukan (~0.5s)
- `yay`: satu lompatan kecil saat muncul
- `whoa`: satu "pop" (scale 1 → 1.12 → 1)
- `hmm`: mata melirik pelan
- `sleep` dan `oops`: tanpa bob

Hormati `prefers-reduced-motion` dan `.no-motion` seperti aturan yang sudah ada. Tambahkan class baru ke daftar itu.

## 3. Logika mood: fungsi murni + test
Buat `src/island/mood.ts` berisi `pickMood(input): Mood`. Input yang dibutuhkan: `mode`, `hud`, `toast`, `playing`, `loading`, `error`, `asleep`. Urutan prioritas:
1. `mode === "drop"` → `nom`
2. ada `hud` → `whoa`
3. ada `toast` → `yay`
4. ada error (error IPC `useIsland`, `weather.error`, atau lirik `status: "error"` saat lirik aktif) → `oops`
5. loading (cuaca aktif tapi belum ada report dan belum error, atau lirik `status: "loading"` saat lagu diputar dan lirik aktif) → `hmm`
6. `playing` → `vibe`
7. `asleep` (timer `SLEEP_AFTER_MS` yang sudah ada) → `sleep`
8. selain itu → `idle`

Ubah `useMood` di `Island.tsx` supaya hanya mengurus timer tidur (boolean `asleep`), lalu panggil `pickMood`. Tulis `src/island/mood.test.ts` (Vitest, gaya seperti `mode.test.ts`) yang menguji setiap cabang dan urutan prioritasnya.

## 4. Tempatkan Keby di `Island.tsx`
Semua penempatan di bawah hanya berlaku saat `settings.mascotEnabled`. Kalau mati, tampilan sekarang tidak berubah sama sekali.
- **Idle compact**: `WanderingKeby` memakai mood dari `pickMood`. Kalau error, Keby `oops` boleh menggantikan titik merah, tapi pesan error di panel expanded tetap ada.
- **Toast**: `KebyBadge mood="yay"` (24px) di kiri teks menggantikan `ToastIcon`. Ikon tetap dipakai kalau maskot mati.
- **HUD**: `KebyBadge mood="whoa"` kecil di kiri. Ikon HUD (caps/volume/wifi/dll.) tetap ada karena itu informasinya, jadi jangan dihapus. Kalau lebar pill sempit, Keby boleh hanya muncul untuk Caps Lock, Bluetooth, dan Wi-Fi, tidak untuk bar volume/kecerahan.
- **Drop**: `KebyBadge mood="nom"` (~32px) menggantikan `ToastIcon icon="shelf"`.
- **Now playing compact** (`CompactNowPlaying` di `src/music/Music.tsx`): tambahkan `KebyBadge mood="vibe"` di ujung kanan HANYA kalau ada ruang. Jangan mendorong judul atau lirik sampai terpotong lebih parah. Kalau sempit, lewati saja.
- **Panel expanded**: di empty/error state yang sudah ada (shelf kosong, clipboard kosong, cuaca gagal, musik tidak ada), boleh tampilkan Keby 40–48px dengan mood yang cocok (`hmm` untuk kosong/loading, `oops` untuk error). Teks petunjuk yang sudah ada tetap dipertahankan (prinsip "Honest states").

Jangan pernah me-resize window island. Ukuran pill tetap dari `layout`.

## 5. Ikon app
- Ganti semua ikon app dengan menjalankan `npx tauri icon assets/mascot/png/keby-icon-aurora.png` dari root repo. Ini menulis ulang `src-tauri/icons/*` (png, ico, icns, Square*Logo).
- Pastikan folder `src-tauri/icons/installer/` TIDAK terhapus atau tertimpa.
- Salin `assets/mascot/keby-icon-aurora.svg` ke `src-tauri/icons/keby.svg` sebagai sumber ikon.
- Cek ikon tray. Kalau tray memakai ikon terpisah di Rust (`src-tauri/src`), pastikan ikon itu ikut memakai ikon baru.

## 6. Installer NSIS
- Pastikan `src-tauri/tauri.conf.json` berisi:
  ```json
  "windows": { "nsis": {
    "installerIcon": "icons/installer/installer.ico",
    "headerImage": "icons/installer/header.bmp",
    "sidebarImage": "icons/installer/sidebar.bmp"
  } }
  ```
  di dalam `bundle`, dengan path relatif ke `src-tauri/`.
- Build: `npm run tauri build`. Kalau muncul error `RC.EXE`, set `$env:RC` ke `rc.exe` Windows SDK seperti di README.
- Pastikan installer di `src-tauri/target/release/bundle/nsis/` memakai ikon Keby + panah, dan halaman Welcome/Finish menampilkan sidebar Keby.

## 7. Teks & dokumen
- Perbarui `set.mascotHint` di `src/lib/i18n.ts` (EN dan ID) supaya menyebut Keby ikut bereaksi: musik, file, copy, indikator, loading, error. Tetap singkat.
- Perbarui baris Mascot di `PRODUCT.md`, bagian fitur di `README.md`, dan `PROGRESS.md`.

## Batasan
- Jangan tambah dependency baru.
- Jangan ubah perilaku hover, click-through, atau focus island.
- Ikuti gaya kode yang sudah ada (komentar singkat, Tailwind, `useT()` untuk teks).

## Cek sebelum selesai
1. `npm test` lulus, termasuk `mood.test.ts`.
2. `npm run build` lulus tanpa error TypeScript.
3. `npm run tauri dev`: cek tiap state dan pastikan Keby tetap terbaca di 28px.
   - idle: jalan-jalan
   - putar lagu: `vibe`
   - copy teks: `yay`
   - nyalakan Caps Lock: `whoa`
   - seret file ke notch: `nom`
   - matikan internet lalu refresh cuaca: `oops`
   - tunggu 2 menit: `sleep`
   - ganti warna preset atau putar lagu dengan cover lain: badan Keby ikut tint
   - matikan maskot di Pengaturan: tampilan kembali ke ikon lama
4. `npm run tauri build`, lalu install dan cek ikon serta gambar installer.

Laporkan file yang diubah dan hal yang tidak bisa dicek sendiri.
