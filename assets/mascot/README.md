# Keby — maskot Keby Island

Keby adalah pulau kecil yang hidup: badan hijau zamrud (`#34d399`, ikut warna tint/album di app), telinga bulat yang menggemakan lengkungan notch, tunas daun di kepala (dia *pulau*), pipi pink, dan dua kaki kecil untuk jalan-jalan di notch.

## Ekspresi ↔ state aplikasi

| Mood | File | Kapan dipakai |
|---|---|---|
| `idle` — Santai | `keby-idle.svg` | Notch diam (cuaca + jam). Jalan-jalan, kedip, lirik |
| `vibe` — Asyik | `keby-vibe.svg` | Lagu sedang diputar (pakai headphone) |
| `nom` — Lapar | `keby-nom.svg` | File diseret ke notch / mode drop shelf |
| `yay` — Hore | `keby-yay.svg` | Toast "ke-copy" / "masuk shelf" |
| `whoa` — Kaget | `keby-whoa.svg` | Caps Lock, volume, kecerahan, Bluetooth, Wi-Fi berubah |
| `hmm` — Mikir | `keby-hmm.svg` | Loading (cuaca, lirik, thumbnail) |
| `oops` — Waduh | `keby-oops.svg` | Error / offline / butuh setup |
| `sleep` — Tidur | `keby-sleep.svg` | Lama tidak ada aktivitas |

- `keby-<mood>.svg` — versi lengkap dengan properti (not balok, bintang, z, dll.), viewBox diberi padding 2.
- `keby-<mood>-plain.svg` — tanpa properti, viewBox `0 0 32 28` (sama dengan `KebyFace` di `src/island/Keby.tsx`), untuk ukuran 28px di notch.
- **Ikon app sekarang Keby V2:** sumber `v2/keby-icon.png` (dibuat `v2/installer.mjs`), lalu `npx tauri icon assets/mascot/v2/keby-icon.png -o src-tauri/icons`. Ikon V1 disimpan di `v1-app-icons/`.
- `keby-icon-aurora.svg` / `keby-icon-black.svg` — ikon app 1024×1024. PNG siap pakai di `png/`.
- `keby.mjs` — generator sumber semua SVG di atas (warna di objek `C`).

## Palet

| Token | Hex |
|---|---|
| Badan | `#34d399` |
| Bayangan (kaki, dalam telinga) | `#1f9e72` |
| Daun | `#a7f3d0` / batang `#10b981` |
| Tinta (mata, mulut) | `#0b0b0c` |
| Pipi | `#ffa3bd` |
| Lidah | `#ff6f96` |

## Installer (NSIS)

Sudah dipasang di `src-tauri/tauri.conf.json` → `bundle.windows.nsis`:

| File | Ukuran | Dipakai untuk |
|---|---|---|
| `src-tauri/icons/installer/installer.ico` | 16–256 px | Ikon file installer `.exe` dan uninstaller. Keby "Hore" + badge panah unduh (16 & 20 px tanpa badge supaya tetap terbaca) |
| `src-tauri/icons/installer/sidebar.bmp` | 164×314 | Gambar kiri di halaman Welcome dan Finish |
| `src-tauri/icons/installer/header.bmp` | 150×57 | Gambar kanan atas di halaman lainnya (latar putih) |

**Sekarang pakai Keby V2 (lampu tidur):** generator `v2/installer.mjs` menulis ketiga file itu langsung (butuh Playwright, tanpa Pillow; lihat komentar di atas file). Hasil V1 disimpan di `installer/v1-built/`. Sumber V1, SVG/PNG dan generatornya, ada di `installer/` (`node installer.mjs`, butuh Playwright; konversi ke .ico/.bmp pakai Pillow).
