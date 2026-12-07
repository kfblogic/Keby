# Keby Island

Dynamic Island untuk Windows: notch berwarna yang menempel di tepi atas layar dan terbuka saat di-hover. Isinya musik (dengan lirik yang jalan bareng lagu), shelf file, riwayat clipboard, dan cuaca. Maskotnya, **Keby**, jalan-jalan di notch saat idle dan ikut bereaksi: pakai headphone saat lagu diputar, "makan" file yang diseret, hore saat ada yang di-copy, kaget saat indikator berubah, mikir saat loading, waduh saat error, dan tidur kalau kelamaan sepi. Notch juga memberi tahu kalau Caps Lock, volume, kecerahan, Bluetooth, atau Wi-Fi berubah.

Dibangun dengan Tauri 2 + Rust (backend) dan React + TypeScript + Tailwind (UI). UI tersedia dalam Bahasa Inggris dan Indonesia.

## Fitur

| Bagian | Isi |
|---|---|
| **Notch (compact)** | Cuaca + jam dan Keby yang jalan-jalan · lagu yang sedang diputar (cover, baris lirik atau judul, equalizer) · toast "ke-copy" / "masuk shelf" · indikator Caps Lock, volume, kecerahan, Bluetooth, Wi-Fi |
| **Panel (hover)** | Musik (cover besar, progress, prev/play/next, volume, baris lirik yang sedang dinyanyikan) · Clipboard (klik untuk copy, seret ke app lain, salin teks dari gambar) · Shelf · Konversi · Cuaca. Menu tab berupa baris ikon di bagian atas panel (satu container dengan isinya) |
| **Konversi** | Tab Konversi: nyalakan "Zona konversi saat drop" dan pilih format (JPG, PNG, BMP, TIFF, PDF). Saat file diseret, notch terbagi dua: lepas di **kiri** = masuk shelf seperti biasa, di **kanan** = dikonversi. Gambar (PNG/JPG/BMP/GIF/TIFF, plus HEIC/WebP/AVIF kalau codec Windows-nya terpasang) diubah lewat Windows Imaging Component, orientasi foto ikut dibetulkan. Tiap gambar ke PDF jadi PDF sendiri. Dokumen Word (DOC/DOCX/RTF/ODT) ke PDF memakai Microsoft Word kalau terpasang, kalau tidak LibreOffice. Hasilnya **nunggu dulu di notch** (folder sementara): tiap hasil bisa dihapus atau disimpan, ada juga "Simpan semua". Saat disimpan, file ditaruh di sebelah file asli dengan nama baru (tidak pernah menimpa) dan masuk shelf. Hasil yang tidak disimpan hilang saat app ditutup. File asli tidak diubah |
| **Notifikasi live** | Notifikasi Windows dari app lain (WhatsApp, Teams, Discord, Outlook, notifikasi browser) membuka notch otomatis ke kartu detailnya (ikon app, judul, isi lengkap; Tutup / Bisukan / Lihat semua) selama 5–12 detik tergantung panjang pesan (tetap terbuka selama di-hover; panel yang sedang kamu buka tidak dipindah), dengan ikon app-nya; yang datang beruntun antre. Tab Notifikasi: daftar terbaru, tutup (ikut hilang dari Pusat Notifikasi), bisukan per app, sembunyikan isi pesan. Notifikasi WhatsApp: tombol **Buka chat** / klik barisnya langsung membuka room chat atau grupnya. Butuh paket identitas Keby, lihat [Notifikasi live](#notifikasi-live) |
| **Kalender & task** | Tab Kalender di rail: kalender bulanan di kiri, task tanggal yang dipilih di kanan. Tambah, ceklis selesai, hapus. Isi jam untuk pengingat: saat waktunya ada bunyi dan notch terbuka ke task hari itu. Titik di tanggal menandai ada task (redup kalau semua selesai). Tersimpan lokal di SQLite |
| **Tampilan V2** | Pengaturan → Tampilan → Versi tampilan: V2 tampilan utama, V1 tetap bisa dipilih kapan saja (data dan fitur sama). V2: ruangan gelap polos yang disinari Keby si lampu tidur silikon; warna cahayanya ikut lagu atau preset; matanya mengikuti kursor dan berubah sesuai mood; font bulat M PLUS Rounded 1c (lisensi OFL, dibundel di `src/v2/fonts`) |
| **Warna** | Gradien gelap dari cover album saat lagu diputar; selain itu preset (Malam, Aurora, Senja, Samudra, Anggur, Hutan). Tema terang memakai versi pastel |
| **Pengaturan** | Window gaya macOS: ukuran, warna, transparansi, tema, animasi, bahasa, indikator, maskot, shortcut global, startup, dan pengaturan tiap fitur |
| **Claude** | Tab Claude di menu: status tiap sesi Claude Code yang jalan (lagi kerja + tool-nya / nunggu kamu / selesai, prompt terakhir). Kalau Claude minta izin, notch terbuka dengan Izinkan / Tolak / Di terminal. Lewat hooks Claude Code (Pengaturan → Claude Code, atau tombol di tab Claude) yang menjalankan `curl` ke server lokal Keby `127.0.0.1:47823`; Keby mati = Claude Code jalan seperti biasa |
| **Timer** | Tab Timer di menu: Fokus 25 menit, Istirahat 5 menit, atau menit sendiri. Hitung mundur tampil di notch; saat habis ada bunyi dan notch terbuka |
| **Paste cepat** | `Ctrl+Alt+V` membuka Clipboard dengan nomor; tekan `1`–`9` untuk paste ke app yang tadi aktif, `Esc` untuk balik. Menimpa clipboard. Bisa diganti atau dimatikan di Pengaturan → Shortcut |
| **Update** | Saat app dibuka, Keby mengecek versi baru ke GitHub (`kfblogic/keby-island-releases`) dan memberi tahu di notch. Pasang lewat Pengaturan → Tentang; tidak ada yang terpasang tanpa persetujuan, dan file update diverifikasi tanda tangannya |
| **Sistem** | Notch minggir saat ada app fullscreen di monitornya (notifikasi dan indikator ikut tidak terlihat sampai app itu keluar fullscreen) · **Sembunyikan otomatis** (Pengaturan → Tampilan): saat diam island mengecil jadi tab tipis di tepi atas layar, terbuka saat di-hover dan menyembunyi lagi saat kursor pergi; notifikasi, indikator, dan toast tetap memunculkannya sementara · ikon tray (Sembunyikan/Tampilkan island untuk menyembunyikan total), start bersama Windows, shortcut global (`Ctrl+Alt+K`), single-instance |

## Prasyarat (Windows 10/11)

```powershell
# 1. MSVC C++ Build Tools + Windows SDK (wajib untuk linker Rust)
winget install --id Microsoft.VisualStudio.2022.BuildTools -e --override "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"

# 2. Rust (toolchain stable-msvc), lalu buka terminal BARU
winget install --id Rustlang.Rustup -e
rustup default stable-msvc

# 3. Node.js >= 22. WebView2 sudah bawaan Windows 11.
```

## Menjalankan

```powershell
npm install
npm run tauri dev        # development (hot reload); kalau "Access is denied" di keby-island.exe: taskkill /IM keby-island.exe /F
npm test                 # test frontend (Vitest)
cd src-tauri; cargo test # test backend (Rust)
npm run tauri build      # installer NSIS -> src-tauri/target/release/bundle/nsis/ (butuh kunci update, lihat packaging/release.ps1)
```

Kalau `tauri build` gagal dengan `Are you sure you have RC.EXE in your $PATH`, arahkan ke `rc.exe` dari Windows SDK dulu (sesuaikan versi SDK-nya):

```powershell
$env:RC = "C:\Program Files (x86)\Windows Kits\10\bin\10.0.26100.0\x64\rc.exe"
npm run tauri build
```

## Notifikasi live

Windows cuma mengizinkan app yang punya **identitas paket** membaca notifikasi app lain. Keby memakai *sparse package*: paket MSIX kecil (cuma manifest + logo, di `src-tauri/packaging/`) yang menempelkan identitas ke `keby-island.exe` hasil install NSIS. Paket itu harus ditandatangani; untuk pemakaian pribadi dipakai sertifikat self-signed.

Sekali per komputer:

```powershell
# 1. Buat sertifikat (masuk store user kamu + src-tauri/packaging/cert/, tidak ikut git)
powershell -ExecutionPolicy Bypass -File src-tauri\packaging\make-cert.ps1

# 2. Percayakan sertifikatnya (PowerShell sebagai Administrator)
Import-Certificate -FilePath "src-tauri\packaging\cert\keby-dev.cer" -CertStoreLocation Cert:\LocalMachine\TrustedPeople
```

Lalu:

- **Versi install:** `npm run tauri build` (otomatis membuat + menandatangani `keby-sparse.msix` lewat `packaging/build-sparse.ps1`), jalankan installer. Installer mendaftarkan paket ke folder instalasi dan menghapusnya saat uninstall.
- **Versi dev:** `powershell -ExecutionPolicy Bypass -File src-tauri\packaging\register-dev.ps1` sekali (mendaftarkan paket ke `target\debug`), lalu `npm run tauri dev`.

Saat pertama dibuka, tab Notifikasi meminta izin akses ("Izinkan akses"). Kalau ditolak, nyalakan lagi di Pengaturan Windows → Privasi → Notifikasi. Batasan: klik di notch tidak bisa menjalankan tombol aksi notifikasi (misal "Balas"), karena Windows tidak menyediakan API untuk itu. Lepas paket: `Get-AppxPackage Keby.Island | Remove-AppxPackage`.

## Konfigurasi & izin

Tidak ada API key, akun, atau login yang perlu diisi.

| Fitur | Sumber | Yang mungkin perlu kamu atur |
|---|---|---|
| Musik | Windows Media Session (GSMTC) | Tidak ada. Jalan untuk Spotify desktop (Free/Premium), browser, dan pemutar lain |
| Volume | Windows Core Audio | Tidak ada |
| Cuaca | Open-Meteo (CC BY 4.0) | Lokasi otomatis butuh **Windows Settings → Privacy & security → Location → "Let desktop apps access your location"**. Kalau mati, pilih kota manual di Pengaturan |
| Nama kota | OpenStreetMap Nominatim | Tidak ada (dipanggil sekali per lokasi; koordinat dibulatkan ~1 km) |
| Update | GitHub Releases | Permintaan biasa ke GitHub (alamat IP) saat app dibuka atau saat dicek manual |
| Clipboard | Clipboard Windows | Tidak ada. Konten bertanda privat (password manager) otomatis dilewati |
| Lirik | File `.lrc` kamu sendiri, lalu LRCLIB (lrclib.net) | **Mati secara default**, nyalakan di Pengaturan → Lirik. Spotify tidak menyediakan lirik untuk app lain. Lirik LRCLIB dari komunitas, jadi untuk pemakaian pribadi. Folder lirik lokal: `%APPDATA%\com.keby.island\lyrics\` (nama file `Artis - Judul.lrc`) |
| Kecerahan | WMI | Cuma layar laptop; monitor eksternal tidak melaporkan kecerahan |
| Bluetooth & Wi-Fi | Windows Radios / Bluetooth / Connectivity | Tidak ada. Di Windows 11 24H2+, **nama** Wi-Fi cuma terbaca kalau izin lokasi di atas nyala; kalau tidak, notifikasinya "Wi-Fi nyambung" saja |

Data aplikasi: `%APPDATA%\com.keby.island\` (`keby.db`, folder `clipboard\` dan `lyrics\`). Log: `%LOCALAPPDATA%\com.keby.island\logs\`.

## Cara kerja singkat

```
 React (UI)                          Rust (sistem)
 ──────────                          ─────────────
 invoke("command")   ───────────▶   #[tauri::command]  → SQLite / Windows API / HTTP
 listen("x://...")   ◀───────────   app.emit(...)      ← watcher di background thread
```

- **Dua window, satu bundle:** `index.html` = island; `index.html#settings` = window Pengaturan (`src/main.tsx` yang memilih).
- **Window island tidak pernah di-resize.** Ukurannya tetap: pengaturan terbesar. Pill dianimasikan murni lewat CSS. Area transparan dibuat click-through, dan Rust melacak kursor ±60×/detik untuk tahu kapan kursor ada di atas pill.
- **Watcher di Rust** (clipboard, musik, cuaca, indikator) hanya mengirim event saat ada perubahan.
- **Semua teks UI** ada di `src/lib/i18n.ts`.

| Event | Dari | Isi |
|---|---|---|
| `island://hover`, `island://drag`, `island://toggle` | `island.rs`, `dropzone.rs`, shortcut global | Kursor masuk/keluar, file diseret/di-drop, buka/tutup |
| `settings://changed` | `settings.rs` | Settings baru (semua window ikut berubah) |
| `clipboard://changed` | `clipboard.rs` | Pratinjau yang baru di-copy, atau `null` kalau daftar diubah |
| `media://changed` | `media.rs` | Lagu yang sedang diputar |
| `weather://changed` | `weather.rs` | Laporan cuaca + status/error |
| `hud://changed` | `hud.rs` | Caps Lock, volume, kecerahan, Bluetooth, Wi-Fi |

## Struktur & fungsi tiap file

### UI native (dalam pengerjaan): `native/`

Pengganti WebView berbasis Slint (renderer software). **Yang dirilis tetap app Tauri di `src/` + `src-tauri/`**; `native/` belum punya fitur pengguna dan baru menggantikan app Tauri saat paritas fitur tercapai (lihat [rancangan](docs/superpowers/specs/2026-11-30-native-ui-design.md) dan [PROGRESS.md](PROGRESS.md)).

| File | Fungsi |
|---|---|
| `Cargo.toml`, `build.rs` | Crate `keby-native` (Slint + windows-rs + tray-icon + rusqlite); `build.rs` mengompilasi `ui/app.slint` dan menyematkan ikon exe (`winresource`, juga ikon tray) |
| `ui/island.slint` | Window island (1130x632, tidak pernah di-resize): hanya `PillView` di tengah atas |
| `ui/lamp.slint` | Keby lampu malam V2 (port `v2/KebyLamp.tsx`): badan, wajah idle, sleep, vibe (headphone) dan hmm, kedip, mata mengikuti kursor |
| `ui/pill.slint` | `PillStyle` dan `PillView`: pill island dengan ears, animasi, baris idle, baris lagu, glow Keby, liquid glass (tint, kilau, tepi; desktop tidak diburamkan), panel terbuka (baris tab + panel Musik, ditata pada ukuran penuh supaya tidak terjepit saat pill beranimasi); dipakai island dan pratinjau Pengaturan |
| `ui/music.slint` | Bagian fitur Musik: baris lagu di pill (cover, judul/artis bergulir, bar, Keby berheadphone), panel Musik (cover + cahaya, progres, kontrol, keadaan kosong/mati), baris tab dengan tooltip. Judul panjang dan bar bergerak lewat timer beberapa kali per detik, bukan animasi tanpa henti |
| `ui/controls.slint` | Kontrol Pengaturan gaya V2: kartu, baris, segmented, saklar, slider, tile preset, tombol, perekam shortcut |
| `ui/settings.slint` | Jendela Pengaturan: sidebar + pencarian, halaman Tampilan, Perilaku, Shortcut, Tentang, teks lewat global `Tr` |
| `ui/app.slint` | Akar kompilasi: semua window dan tipe yang dipakai Rust |
| `src/main.rs` | Entry: log, satu instance (peluncuran kedua membuka Pengaturan), buka `keby.db`, pilih renderer software, buat window, pasang island, watcher, tray, hotkey, Pengaturan. Masih aplikasi konsol (Ctrl+C jalan); jendela konsol disembunyikan saat pengemasan (fitur 16) |
| `src/mode.rs` | Mesin mode compact/expanded/drop (port `island/mode.ts`) + test |
| `src/layout.rs` | Ukuran pill, ukuran window, auto-scale, anchor di monitor (port konstanta `settings.rs`/`island.rs`) + test |
| `src/win.rs` | Win32: monitor utama + DPI, style window (tanpa taskbar/fokus, topmost), posisi, click-through, kursor, show/hide |
| `src/island.rs` | State island (mode, skala, mood, jam, pengaturan, musik, tab) di thread UI; `pill_style` membangun tampilan pill dari pengaturan dan lagu (dipakai island dan pratinjau Pengaturan); `update` menerapkan pengaturan baru langsung; ticker progres 0,5 detik hanya saat panel terbuka dan lagu diputar; mengirim area hit pill ke watcher lewat atomic |
| `src/watch.rs` | Thread pemantau ~60 Hz (port `track_cursor`): click-through di luar pill, topmost berkala, anchor ulang (monitor pilihan, geser kiri/kanan, skala tetap) saat monitor/DPI berubah, sembunyi saat fullscreen/Snipping Tool, mata Keby |
| `src/foreground.rs` | Deteksi aplikasi fullscreen dan overlay Win+Shift+S (port dari `island.rs`), plus log jendela yang hampir menutupi monitor (`window filling the monitor`) + test |
| `src/logger.rs` | Log ke `%LOCALAPPDATA%\com.keby.island\logs\keby-native.log` (format sama dengan log Tauri, UTC) + test cap waktu |
| `src/paths.rs` | Lokasi folder log (identifier `com.keby.island` dipakai bersama app Tauri) |
| `src/instance.rs` | Satu instance saja: mutex bernama + event; peluncuran kedua mengabari yang pertama lalu keluar |
| `src/tray.rs` | Ikon tray dan menu: Pengaturan, Sembunyikan/Tampilkan island, Mulai bersama Windows, Keluar; klik kiri ikon membuka Pengaturan; label ikut bahasa (`relabel`) |
| `src/autostart.rs` | "Mulai bersama Windows": nilai `KebyIslandNative` di `HKCU\...\Run` + test |
| `src/hotkey.rs` | Shortcut global (`RegisterHotKey`) di thread sendiri: parser accelerator (`Ctrl+Alt+K`, dst.), pendaftaran ulang saat shortcut diganti (`replace`; yang lama tetap kalau tombol baru dipakai app lain) + test |
| `src/clock.rs` | Tanggal dan jam lokal (`GetLocalTime`) untuk pill idle, format sama dengan `en-GB`/`id-ID` di WebView, bahasa dari pengaturan + test |
| `src/mood.rs` | Ekspresi Keby per keadaan island (port `island/mood.ts`) + test urutan prioritas |
| `src/db.rs` | `keby.db` bersama app Tauri (`%APPDATA%\com.keby.island`): migrasi identik dengan `src-tauri/src/db.rs` (append-only, harus tetap sama sampai cutover) + test |
| `src/settings.rs` | Pengaturan (port `settings.rs`): semua field dipertahankan agar baris JSON `settings.app` saling terbaca dengan app Tauri; validasi + muat dari DB + test dengan baris berbentuk Tauri |
| `src/palette.rs` | Warna V2 dari preset: cahaya lampu, lantai island (gelap/krem), tinta; warna dari cover (aksen, dua stop yang menodai lantai, cahaya lampu terangkat) (port `lib/palette.ts`, `lib/useCoverTint.ts`, `v2/lamp.ts`) + test |
| `src/render.rs` | Test `#[ignore]` yang menggambar island dan jendela Pengaturan ke PNG lewat renderer software Slint, tanpa jendela (`KEBY_RENDER_OUT=<folder>`) |
| `src/settings_window.rs` | Jendela Pengaturan: dibuat saat dibuka, dibuang saat ditutup (tanpa memori saat tertutup). Halaman Tampilan, Perilaku, Shortcut, Musik, Tentang. Perubahan langsung diterapkan ke island, ke thread watcher, ke label tray (bahasa), ke shortcut global dan ke entri startup; tulis ke `keby.db` 0,3 detik setelah perubahan terakhir dan saat keluar. Reset dengan dua klik. Pratinjau memakai tampilan island sungguhan (termasuk lagu yang sedang diputar). Hal yang menyentuh Windows (entri startup, shortcut) disuntikkan lewat `Deps` supaya test memakai tiruan |
| `src/strings.rs` | Teks UI dua bahasa dengan kunci dan kalimat sama seperti `lib/i18n.ts` (hanya kunci yang dipakai layar native) + test |
| `src/media.rs` | Now playing lewat Windows media session (GSMTC) di thread sendiri: poll 1 detik hanya saat fitur nyala, cover didekode dan diperkecil oleh Windows (`BitmapDecoder`, maks 400 px), warna cover, putar/jeda/next/previous di thread pekerja + test |
| `src/music.rs` | Apa yang diketahui island tentang musik dan tampilannya: `MediaState`, teks dan angka panel Musik (`view`), ikon baris tab, baris "Terdeteksi" di Pengaturan + test |
| `src/recorder.rs` | Tombol yang ditekan di perekam shortcut menjadi accelerator ("Ctrl+Alt+K"), seperti `lib/shortcut.ts` + test |

### Frontend: `src/`

| File | Fungsi |
|---|---|
| `main.tsx` | Entry. Render `Island` atau `SettingsApp` tergantung hash URL |
| `styles.css` | Tailwind, background transparan, animasi (masuk, fade+blur konten, equalizer, rail, Keby), gradien notch (`@property --c1/--c2`), ukuran responsif tab Musik/Shelf, slider island, bar indikator |
| **`island/`** | |
| `Island.tsx` | Komponen utama. Pill compact menampilkan isi dengan urutan prioritas: indikator → toast → lagu yang diputar → Keby + cuaca + jam. Juga mode drop, panel expanded, warna notch, dan `HudView` untuk indikator |
| `IslandShape.tsx` | Bentuk notch (atas lurus, bawah bulat, "telinga" cekung) dengan gradien dua warna. Dipakai island asli dan preview Pengaturan |
| `Rail.tsx` | Baris ikon menu di bagian atas panel, semua tab langsung tampil (Musik, Clipboard, Notifikasi, Kalender, Shelf, Claude, Timer, Konversi, Cuaca; lalu Pengaturan). Label muncul di bawah ikon saat hover; panah kiri/kanan untuk pindah |
| `Keby.tsx` | Maskot Keby (SVG, 8 ekspresi dari `assets/mascot/keby.mjs`, warna ikut tint): `KebyFace`, `KebyBadge` (Keby diam untuk toast/HUD/drop/now playing/empty state), `WanderingKeby` (jalan bolak-balik, tidur setelah 2 menit sepi) |
| `mood.ts` | `pickMood()`: ekspresi Keby dari state island (drop > HUD > toast > error > loading > musik > tidur > idle) |
| `useIsland.ts` | Hook state island: pindah mode, hover dari Rust (dengan jeda buka/tutup), blur, Escape, shortcut global, event drag-drop file |
| `mode.ts` | State machine murni: event (hover, drag, blur, dll.) → mode berikutnya, plus tipe `Layout` |
| `mode.test.ts` | Test state machine |
| **`music/`** | |
| `Music.tsx` | Tab Musik (cover mengikuti tinggi panel, glow warna lagu, progress, prev/play/next, volume + mute, tombol lirik di samping judul; saat aktif, di bawah judul muncul **kata demi kata yang sedang dinyanyikan**) dan tampilan compact saat lagu diputar (baris lirik yang sedang dinyanyikan, atau judul) |
| **`shelf/`** | |
| `Notifications.tsx` | Tab Notifikasi (status izin + tombolnya, daftar, tutup, bisukan, sembunyikan isi) dan `NoticePill` di notch |
| `useNotify.ts` | Notifikasi baru dari Rust, antrean tampil di pill (4,5 detik per notifikasi), status akses |
| `Convert.tsx` | Tab Konversi: saklar "Zona konversi saat drop", pilihan format, daftar hasil yang menunggu (Simpan / Hapus / Simpan semua), alasan gagal |
| `Shelf.tsx` | Tab Shelf: thumbnail yang mengikuti tinggi panel, drag-out ke app lain, buka folder, hapus, kosongkan. Juga hook `useShelf` |
| **`v2/`** | Tampilan V2: `KebyLamp.tsx` (maskot + mata), `lamp.ts` (warna lampu dan ruangan), `v2.css` (semua aturan di bawah `[data-ui="v2"]`), `fonts/` |
| **`calendar/`** (pemilih jam) | `TimePicker.tsx`: kolom Jam/Menit di dalam panel |
| **`timer/`** | |
| `useTimer.ts` | Logika hitung mundur, bunyi selesai, hook `useTimer` |
| `Timer.tsx` | Tab Timer |
| **`clipboard/`** | |
| `Clipboard.tsx` | Tab Clipboard: cari, klik untuk copy lagi, seret ke aplikasi lain (WhatsApp/Discord: lewat paste otomatis, jadi menimpa clipboard), salin teks dari gambar (OCR Windows, lokal), pin, hapus, bersihkan, thumbnail gambar, `ago()` waktu relatif |
| `ago.test.ts` | Test waktu relatif (dua bahasa) |
| **`weather/`** | |
| `Weather.tsx` | Tab Cuaca (suhu + satuan, kondisi, ramalan 5 hari, status update/offline, tombol lokasi) |
| `WeatherIcon.tsx` | Ikon cuaca SVG (cerah/malam, berawan, kabut, gerimis, hujan, salju, petir) |
| **`settings/`** | |
| `SettingsApp.tsx` | Window Pengaturan gaya macOS: traffic lights, sidebar + search dua bahasa, pane Tampilan · Perilaku · Shortcut · Musik · Cuaca · Clipboard · Lirik · Tentang |
| `controls.tsx` | Kontrol: `Row`, `SliderRow`, `Switch`, `Segmented`, `ThemeTiles`, `PresetTiles` (contoh warna), `ShortcutRecorder`, `Keys` |
| `Stage.tsx` | Preview notch ukuran asli di pane Tampilan (ikut warna preset) |
| `icons.tsx` | Ikon SVG sidebar + tombol jendela |
| `settings.css` | Gaya window Pengaturan (sidebar, kartu, slider, switch, segmented, contoh warna, traffic lights) |
| **`lib/`** | |
| `ipc.ts` | Wrapper bertipe untuk semua Tauri command, plus tipe data dan nama event bersama |
| `i18n.ts` | Kamus Inggris + Indonesia (santai), `useT()`, `useLocale()`, `plural()` |
| `palette.ts` | Warna notch: preset, gradien dari cover (kiri/kanan), versi pastel, cek kontras |
| `useCoverTint.ts` | Ambil dari cover album: warna aksen + dua warna gradien |
| `useSettings.ts` | Settings live untuk semua window; simpan ke Rust dengan pola latest-wins |
| `useMedia.ts` | Lagu yang sedang diputar, cover, kontrol; `livePosition()`, `formatTime()`, `useTick()` |
| `useVolume.ts` | Volume sistem: baca berkala, tulis latest-wins |
| `useWeather.ts` | Data cuaca + refresh |
| `useLyrics.ts` | Ambil lirik sekali per lagu; `currentLine()` mencari baris aktif, `sungWords()` kata yang sudah diucapkan (persis kalau ada timing per kata, diperkirakan kalau tidak), `tailWords()` untuk ruang sempit |
| `weather.ts` | Helper cuaca: kode WMO → label/ikon, °C/°F, "diperbarui X lalu", penjelasan error |
| `shortcut.ts` | Ubah tombol yang ditekan jadi format shortcut (`Ctrl+Alt+K`), tolak yang mengganggu ketikan |
| `palette.test.ts` | Kontras semua warna notch, gradien dari cover, fallback preset, pastel |
| `useCoverTint.test.ts` | Warna aksen dari cover |
| `useMedia.test.ts` | Posisi lagu live + format durasi |
| `weather.test.ts` | Helper cuaca dua bahasa + kelengkapan kamus Indonesia |
| `shortcut.test.ts` | Perekam shortcut |
| `useLyrics.test.ts` | Baris lirik aktif, kata demi kata (perkiraan & timing persis), potong kata untuk pill |

### Backend: `src-tauri/`

| File | Fungsi |
|---|---|
| `tauri.conf.json` | Window island (transparan, tanpa dekorasi, always-on-top, skip taskbar, 1000×400), CSP, bundle NSIS |
| `Cargo.toml` | Dependency Rust + fitur Windows API yang dipakai |
| `capabilities/default.json` | Izin event untuk window island + Pengaturan |
| `capabilities/settings.json` | Izin tombol close/minimize/maximize/drag, khusus window Pengaturan |
| `icons/keby.svg` | Sumber vektor logo/ikon app (Keby). Ikon lain di `icons/` dibuat dari sini lewat `npx tauri icon` |
| `src/main.rs` | Entry exe |
| `src/lib.rs` | Merakit app: plugin (single-instance, log, autostart, global shortcut), setup (DB, island, watcher), daftar command |
| `src/island.rs` | Mode hemat memori WebView2 saat notch compact 15 detik. Geometri island dari settings, posisi atas per monitor (pilih layar + geser kiri/kanan, DPI-aware, tetap di dalam layar), kunci posisi, pelacak kursor + click-through (termasuk area rail), sembunyikan notch selama app fullscreen di monitor yang sama atau overlay Snipping Tool aktif |
| `src/dropzone.rs` | Drop target OLE sendiri supaya drag file dari Explorer bisa masuk (fix bug WebView2, wry#1639) |
| `src/shell.rs` | Thumbnail ala Explorer, encode/decode PNG, drag-out file (cuma copy/link, tidak pernah move), drag-out teks, paste ke WhatsApp/Discord saat item dilepas, OCR gambar |
| `src/notify.rs` | Notifikasi live: `UserNotificationListener` (butuh identitas paket), cek Pusat Notifikasi tiap 1,5 detik, ambil nama app + logo + judul/isi (ToastGeneric), filter app yang dibisukan, minta izin (UI thread), tutup notifikasi. Buka chat WhatsApp: argumen `launch` toast dibaca read-only dari `wpndatabase.db` Windows (API listener menyembunyikannya; hanya di memori), lalu diserahkan ke COM toast activator WhatsApp, sama seperti saat toast diklik; kalau tidak ketemu, WhatsApp dibuka tanpa chat. Tidak menyimpan ke disk |
| `src/island.rs` (V2) | Saat V2 aktif, posisi kursor dikirim lewat `island://cursor` (~20x/detik, hanya kalau bergerak) untuk mata Keby |
| `src/tasks.rs` | Task kalender per tanggal (`YYYY-MM-DD`): list/tambah/ceklis/hapus di SQLite |
| `packaging/` | Sparse package: `sparse/AppxManifest.xml`, `make-cert.ps1`, `build-sparse.ps1` (makeappx + signtool), `register-dev.ps1`, `nsis-hooks.nsh` (daftar/hapus paket saat install/uninstall). `windows-app.manifest` menempelkan identitasnya ke exe |
| `src/convert.rs` | Konversi file yang di-drop: gambar lewat WIC (decode + orientasi EXIF + encode JPG/BMP/TIFF, PNG lewat crate `png`), gambar → PDF (ditulis sendiri, halaman JPEG), Word → PDF lewat Word (PowerShell + COM, path lewat env var) atau LibreOffice headless, timeout 2 menit. Hasil ditahan di `%TEMP%\keby-convert-pending\` (dibersihkan saat start) sampai `convert_save` (salin + `create_new` ke sebelah file asli) atau `convert_discard`; dua-duanya menolak path di luar folder itu. Nama hasil tidak pernah menimpa file lain |
| `src/shelf.rs` | Shelf: simpan alamat file di SQLite, list/tambah/hapus/kosongkan, buka di Explorer, thumbnail (PDF dirender halaman pertamanya lewat `Windows.Data.Pdf`, sisanya thumbnail Shell), drag-out |
| `src/clipboard.rs` | Pantau clipboard (cuma saat isinya berubah), simpan teks/URL/gambar, dedupe, batas item, cek privasi, pratinjau untuk toast, command cari/copy/pin/hapus |
| `src/media.rs` | Lagu yang diputar dari Windows Media Session, cover, play/pause/next/previous |
| `src/volume.rs` | Baca/atur volume sistem + mute (Core Audio) |
| `src/hud.rs` | Indikator: Caps Lock, volume, kecerahan laptop (WMI), Bluetooth & Wi-Fi nyala/mati, perangkat Bluetooth terhubung/terputus, jaringan Wi-Fi. Kirim event cuma saat berubah, tanpa notifikasi ganda saat radio dimatikan |
| `src/lyrics.rs` | Lirik: file `.lrc` lokal → LRCLIB (`/api/get`, cadangan `/api/search`), parser LRC (beberapa stamp per baris, `[offset]`, timing per kata `<mm:ss.xx>`), cache SQLite (termasuk "tidak ketemu", dicoba lagi setelah 7 hari), buka folder lirik |
| `src/weather.rs` | Lokasi Windows, nama kota (Nominatim), cuaca (Open-Meteo), cache SQLite, refresh 30 menit, pencarian kota |
| `src/settings.rs` | Struct `Settings` + default + validasi, simpan/muat SQLite, terapkan perubahan (shortcut, startup, layout, tray, cuaca), buka window Pengaturan |
| `src/claude.rs` | Server hook lokal (127.0.0.1:47823, cuma POST JSON tanpa Origin), status sesi dari hook SessionStart/UserPromptSubmit/PreToolUse/Notification/Stop/SessionEnd, PermissionRequest ditahan sampai dijawab di notch (5 menit → balik ke prompt terminal), pasang/lepas hooks di `~/.claude/settings.json` (cadangan `settings.json.keby-backup`) |
| `src/tray.rs` | Ikon tray + menu (Pengaturan, sembunyikan island, keluar); label ikut bahasa |
| `src/db.rs` | SQLite (WAL) + migrasi berurutan via `PRAGMA user_version` (v1 shelf, v2 settings, v3 clipboard, v4 cache cuaca & lirik, v5 task, v6 pengingat task) |
| `src/error.rs` | `AppError`: jenis error yang jelas, dikirim ke UI sebagai teks |

### Dokumen & desain

| File | Isi |
|---|---|
| `PROGRESS.md` | Status tiap tahap/requirement PRD, yang belum selesai, kendala yang sudah diatasi, hasil test |
| `PRODUCT.md` | Ringkasan produk (pengguna, tujuan, batasan, komitmen brand) untuk alur desain `/impeccable` |
| `.impeccable/` | Brief desain island & Pengaturan (direction contract), sketsa keputusan layout, config detector |

## Status

Lihat [PROGRESS.md](PROGRESS.md).
