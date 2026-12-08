# Keby Island

Dynamic Island untuk Windows 10/11: notch berwarna yang menempel di tepi atas layar dan terbuka saat di-hover. Isinya musik + lirik sinkron, clipboard + OCR + paste cepat, file shelf, konversi file (gambar, PDF, Word), notifikasi live, kalender + pengingat, timer/Pomodoro, cuaca, terjemah native, dan status sesi Claude Code. Maskotnya, **Keby**, jalan-jalan di notch saat idle, matanya mengikuti kursor, dan bereaksi terhadap setiap aktivitas.

Dibangun 100% native dengan **Rust + Slint** (renderer software, **tanpa WebView2 / Node / Tauri**). UI tersedia dalam Bahasa Inggris dan Indonesia.

## Fitur

| Bagian | Isi |
|---|---|
| **Notch (compact)** | Keby + cuaca + tanggal/jam · lagu yang sedang diputar (cover rasio asli, baris lirik atau judul, equalizer) · hitung mundur timer · notifikasi live · izin Claude · toast · indikator Caps Lock, volume, kecerahan, Bluetooth, Wi-Fi · mengikuti monitor aktif pada multi-monitor dan terkunci di tepi atas (menyatu dengan top bar seperti MyDockFinder) |
| **Musik & Lirik** | Windows Media Session (Spotify desktop, browser, pemutar lain tanpa login): cover rasio asli, progress, prev/play/next, volume sistem + mute, warna notch ikut cover album. Lirik sinkron kata demi kata dari `.lrc` lokal atau LRCLIB (mati secara default, cache SQLite) |
| **Clipboard & Paste cepat** | Riwayat teks, URL, dan gambar (preview rasio asli, 100% lokal, skip password manager), cari, pin, seret ke app lain, salin teks dari gambar (OCR lokal `Windows.Media.Ocr`), dan paste cepat (`Ctrl+Alt+V` → tekan `1`–`9`) |
| **File Shelf** | Simpan alamat file/folder tanpa memindahkan file asli, thumbnail Shell & PDF rasio asli, buka folder, drag-out (copy/link) |
| **Konversi File** | Drop file di sisi kanan notch: gambar ↔ PNG/JPG/BMP/TIFF (WIC + EXIF), gambar → PDF, Word (DOC/DOCX/RTF/ODT) → PDF (Word/LibreOffice), dan **PDF → PNG/JPG/BMP/TIFF** (`Windows.Data.Pdf` + WIC). Hasil menunggu di notch (Simpan / Hapus / Simpan semua) |
| **Notifikasi live** | Membaca Pusat Notifikasi Windows (`UserNotificationListener`, butuh sparse package): kartu detail di notch, antrean, tab Notifikasi, bisukan per app, sembunyikan isi, dan buka chat WhatsApp langsung |
| **Kalender & Timer** | Kalender bulanan + task per tanggal + pengingat jam (SQLite lokal), plus Timer & Pomodoro (Fokus 25, Istirahat 5, atau menit sendiri) |
| **Cuaca** | Open-Meteo (lokasi otomatis Windows Location atau kota manual), °C/°F, ramalan 5 hari, cache offline |
| **Terjemah** | Penerjemah murni native di dalam panel (Slint + WinHTTP, tanpa WebView2), auto-deteksi bahasa, tukar bahasa, salin hasil |
| **Claude Code** | Status sesi & permintaan izin (Izinkan / Tolak / Di terminal) lewat hooks ke server lokal `127.0.0.1:47823` |
| **Pengaturan & Update** | Jendela Pengaturan native (sidebar, pencarian, pratinjau notch langsung). Cek update dari GitHub Releases (`kfblogic/Keby`) dengan verifikasi tanda tangan Minisign |
| **Sistem** | Minggir otomatis saat fullscreen & `Win+Shift+S`, auto-hide, tray icon, start bersama Windows, shortcut global (`Ctrl+Alt+K`), single-instance |

## Prasyarat (Windows 10/11)

```powershell
# 1. MSVC C++ Build Tools + Windows SDK (wajib untuk linker Rust)
winget install --id Microsoft.VisualStudio.2022.BuildTools -e --override "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"

# 2. Rust (toolchain stable-msvc, minimal 1.89), lalu buka terminal BARU
winget install --id Rustlang.Rustup -e
rustup default stable-msvc
```

## Menjalankan & Build

```powershell
# Jalankan langsung (dev / release)
cargo run --release --manifest-path native/Cargo.toml

# Build binary rilis -> native/target/release/keby-island.exe
cargo build --release --manifest-path native/Cargo.toml

# Test otomatis (pakai target dir terpisah agar tidak bentrok dengan app yang berjalan)
$env:CARGO_TARGET_DIR = "$env:LOCALAPPDATA\Temp\keby-native-test"
cargo test --manifest-path native/Cargo.toml
```

Untuk membuat installer NSIS bertanda tangan dan rilis ke `kfblogic/Keby`, lihat [`native/packaging/README.md`](native/packaging/README.md) dan jalankan:

```powershell
powershell -ExecutionPolicy Bypass -File native\packaging\release.ps1 -Notes "Catatan rilis"
```

## Notifikasi live

Windows hanya mengizinkan app dengan **identitas paket** membaca notifikasi app lain. Keby memakai *sparse package* MSIX (`native/packaging/sparse/AppxManifest.xml`) yang ditempelkan ke `keby-island.exe`.

Sekali per komputer:

```powershell
# 1. Buat sertifikat (masuk store user + native/packaging/cert/, tidak ikut git)
powershell -ExecutionPolicy Bypass -File native\packaging\make-cert.ps1

# 2. Percayakan sertifikatnya (PowerShell sebagai Administrator)
Import-Certificate -FilePath "native\packaging\cert\keby-dev.cer" -CertStoreLocation Cert:\LocalMachine\TrustedPeople
```

Installer NSIS mendaftarkan paket secara otomatis saat instalasi dan menghapusnya saat uninstall. Untuk development, jalankan `native\packaging\register-dev.ps1`.

## Konfigurasi & izin

Tidak ada API key, akun, atau login yang perlu diisi.

| Fitur | Sumber | Catatan |
|---|---|---|
| Musik & Volume | Windows Media Session (GSMTC) & Core Audio | Jalan otomatis untuk Spotify desktop, browser, dan pemutar lain |
| Cuaca & Nama kota | Open-Meteo & Nominatim | Lokasi otomatis butuh **Windows Settings → Privacy & security → Location**; koordinat dibulatkan ~1 km |
| Lirik | `.lrc` lokal (`%APPDATA%\com.keby.island\lyrics\`) & LRCLIB | Mati secara default; nyalakan di Pengaturan → Lirik |
| Clipboard & OCR | Clipboard Windows & `Windows.Media.Ocr` | 100% lokal; konten privat dilewati |
| Kecerahan | WMI | Layar laptop saja |
| Bluetooth & Wi-Fi | Windows Radios / Connectivity | Di Windows 11 24H2+, nama Wi-Fi butuh izin lokasi |
| Update | GitHub Releases (`kfblogic/Keby`) | Diverifikasi tanda tangan Minisign; tidak terpasang tanpa persetujuan |

Data aplikasi: `%APPDATA%\com.keby.island\` (`keby.db`, `clipboard\`, `lyrics\`). Log: `%LOCALAPPDATA%\com.keby.island\logs\keby-native.log`.

## Struktur proyek

- `native/src/`: seluruh kode backend, integrasi Windows, dan state UI Rust (daftar lengkap modul di [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)).
- `native/ui/`: seluruh komponen UI Slint (`.slint`).
- `native/icons/`: ikon aplikasi, tray, dan installer NSIS.
- `native/packaging/`: konfigurasi `cargo-packager`, sparse package MSIX, dan skrip rilis.
- `assets/mascot/`: sumber SVG/PNG maskot Keby.
- `docs/`: dokumentasi arsitektur, panduan development, dan spesifikasi desain.
