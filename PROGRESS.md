# Keby Island — Progress PRD

Terakhir diperbarui: 2026-12-07 · Versi: 0.2.0

Legenda: ✅ selesai & dicek user · 🟡 sudah dibangun, tinggal dicek manual / sebagian · ⬜ belum dikerjakan

## Ringkasan tahap (Development Workflow)

| # | Tahap | Status |
|---|---|---|
| 1 | Periksa environment, dokumentasi Tauri 2, batasan API | ✅ |
| 2 | Project skeleton yang dapat dijalankan | ✅ |
| 3 | Island core (transparan, always-on-top, sizing, focus, drag-and-drop) | ✅ |
| 4 | Settings Dashboard + penyimpanan konfigurasi | ✅ (finish review desain + `DESIGN.md` masih tertunda) |
| 5 | Clipboard + shelf | ✅ |
| 6 | Spotify, lyrics provider, weather | 🟡 Musik + volume + cuaca ✅; lirik dibangun, tinggal dicek |
| 7 | Pengujian, installer, dokumentasi setup & panduan API | 🟡 Test + README lengkap; installer di-build agent, **tinggal dites install oleh user** |
| 8 | Build + test setiap tahap | ✅ |
| 9 | Catatan fitur jalan / belum / kendala API | ✅ dokumen ini |

## Yang BELUM selesai

1. **Lirik (Req 7)** sudah dibangun, tinggal dicek user. Kalau app dirilis publik, sebaiknya pindah ke penyedia lirik berlisensi (modulnya terpisah, tinggal ganti sumber).
2. **Installer NSIS** sudah di-build (`npm run tauri build`, butuh `RC` diarahkan ke `rc.exe` Windows SDK, lihat README). Tinggal dites user: installer jalan, app hasil install bisa start, dan "Start with Windows" mendaftarkan exe hasil install (bukan exe debug).
3. **Setting posisi island (Req 1)** sudah dibangun (Pengaturan → Tampilan → Posisi): pilih layar (muncul kalau ada >1 monitor) + geser kiri/kanan, panel + rail tetap di dalam layar. Tinggal dicek user.
4. **Finish review desain + `DESIGN.md`** (alur `/impeccable`). Butuh screenshot lengkap dari user (compact, panel musik, rail, Pengaturan).
5. **Pesan error backend Rust** yang tampil ke user (speaker, pemutar, lirik, cuaca, shortcut, startup, clipboard, thumbnail) sekarang ikut bahasa. Sisa: error teknis mentah (database/IO/Windows) masih Bahasa Inggris, sengaja, buat debugging.
6. **Notifikasi live di notch** sudah dibangun (sparse package + `notify.rs` + tab Notifikasi). Tinggal user: buat + percayakan sertifikat (perintah di README → Notifikasi live; agent tidak diizinkan menjalankan skrip sertifikat), build + install, beri izin, lalu cek. Belum pernah dites dengan identitas paket sungguhan.
7. **Kecerahan monitor eksternal** tidak terbaca (WMI cuma melaporkan layar laptop). Bisa ditambah lewat DDC/CI kalau perlu.
8. **Opsional, sengaja tidak dibuat:** OAuth Spotify Web API (cuma perlu kalau mau queue/playlist/like).

## Core Requirements

| # | Requirement | Status | Catatan |
|---|---|---|---|
| 1 | Island tanpa title bar, transparan, sudut membulat, animasi ekspansi, pengaturan posisi | 🟡 | Menempel di tepi atas (gaya notch + "telinga"), slide-in dan expand halus (CSS di window ukuran tetap, area transparan click-through). Tetap di posisinya walau monitor/DPI berubah. Setting posisi: pilih layar + geser kiri/kanan (layar dicabut → pindah ke layar utama). **Setting posisi tinggal dicek.** |
| 2 | Compact, expanded, drop mode | ✅ | Hover = buka, kursor pergi = tutup, Escape/klik di luar = tutup, seret file = drop. Hover tidak merebut focus. |
| 3 | Settings Dashboard | ✅ | Window gaya macOS (traffic lights, sidebar + search, kartu). Ukuran, warna, transparansi, tema, animasi, bahasa, indikator, maskot, shortcut, startup, plus pane tiap fitur. Live + autosave, reset 2 langkah. |
| 4 | Clipboard history | ✅ | Teks/URL/gambar, dedupe, batas item (yang di-pin tidak terhapus), cari, pin, hapus, bersihkan, toast di notch saat copy. Konten privat (password manager) dilewati. 100% lokal. |
| 5 | Universal file shelf | ✅ | Semua jenis file, simpan alamat saja, hapus tidak menyentuh file asli, thumbnail, buka folder, drag-out (copy/link, tidak pernah move), toast saat file masuk. |
| 6 | Spotify | ✅ | Lewat Windows Media Session (disetujui user): judul, artis, cover, status, posisi, prev/play/next, volume sistem. Tanpa login; Spotify Free juga jalan. Lagu yang di-pause tidak menutupi Keby di notch. |
| 7 | Lyrics provider terpisah | 🟡 | Modul `lyrics.rs` terpisah. Sumber (dipilih user): file `.lrc` lokal → LRCLIB, tanpa API key. **Mati secara default**, dengan atribusi + catatan hak cipta di Pengaturan dan di tab Musik. Lirik sinkron **kata demi kata**: persis kalau sumbernya punya timing per kata (enhanced LRC), diperkirakan dari panjang kata kalau cuma timing per baris (di tab Musik di bawah judul + di pill). Lirik tanpa timing tidak ditampilkan semuanya. Cache SQLite (offline). Lirik dari Spotify tidak dipakai: tidak ada API resmi, jalur tidak resmi melanggar ketentuan + butuh cookie login. Tinggal dicek. |
| 8 | Weather widget | ✅ | Open-Meteo. Lokasi otomatis (Windows Location) + kota manual. °C/°F dengan satuan jelas, 5 hari, "diperbarui X lalu", refresh 30 menit, cache offline, error yang jelas. |
| 9 | Tray, startup, shortcut global, shutdown | ✅ | Tray (label ikut bahasa), autostart, `Ctrl+Alt+K`, single-instance, Quit = keluar normal. |
| 10 | SQLite + migrasi | ✅ | v1 `shelf_items`, v2 `settings`, v3 `clipboard_items`, v4 `cache` (cuaca), v5 `tasks`, v6 pengingat task. Teruji. |

## Tambahan di luar PRD

| Item | Status |
|---|---|
| **Tampilan island (via `/impeccable`):** rail ikon melayang di samping panel (label saat hover), panel tanpa header, tab Musik/Shelf mengikuti ukuran panel, kontrol musik lebih besar, bayangan + transisi blur | ✅ dicek user |
| **Warna notch (via `/impeccable colorize`):** gradien gelap dari cover album saat lagu diputar, selain itu preset (Malam/Aurora/Senja/Samudra/Anggur/Hutan); warna berganti halus; tema terang versi pastel; kontras teks dijamin oleh test | ✅ dicek user |
| **Maskot Keby** + logo/ikon app baru: jalan-jalan di notch saat idle, tidur setelah 2 menit; bisa dimatikan | ✅ dicek user |
| **Hemat RAM WebView2 (2026-10-28):** `MemoryUsageTargetLevel = Low` setelah notch compact 15 detik (normal lagi saat dibuka); tanpa renderer cadangan Chromium, maksimal 1 renderer (island + Pengaturan berbagi), fitur Translate/Autofill mati; proses GPU + jaringan digabung ke proses browser | 🟡 tinggal diukur user (sebelum langkah terakhir: total 90,3 MB) |
| **Notifikasi live (2026-10-28):** sparse package bertanda tangan self-signed (identitas `Keby.Island`, capability `userNotificationListener`), didaftarkan installer NSIS; `notify.rs` membaca Pusat Notifikasi tiap 1,5 detik; notifikasi baru membuka notch ke kartu detailnya 5–12 detik (isi lengkap, Tutup/Bisukan/Lihat semua; hover = tetap terbuka), pill notifikasi (ikon app, antre), tab Notifikasi (izin, daftar, tutup, bisukan, sembunyikan isi), saklar di Pengaturan → Indikator | 🟡 tinggal setup sertifikat + dicek user |
| **Konversi saat drop (2026-10-28):** tab Konversi di rail; saat menyeret, notch dibagi dua (kiri shelf, kanan konversi, posisi kursor dari `dropzone.rs`); gambar ↔ JPG/PNG/BMP/TIFF (WIC, orientasi EXIF dibetulkan), tiap gambar → PDF sendiri, Word (DOC/DOCX/RTF/ODT) → PDF lewat Microsoft Word atau LibreOffice; hasil nunggu di notch dulu (Simpan / Hapus / Simpan semua), baru saat disimpan ditaruh di sebelah file asli + masuk shelf | 🟡 tinggal dicek (Word → PDF belum pernah dicoba agent) |
| **Preview PDF di shelf:** halaman pertama dirender `Windows.Data.Pdf` (thumbnail Shell sering kosong untuk PDF); thumbnail gagal → ikon file, bukan shimmer terus | 🟡 tinggal dicek |
| **Maskot Keby v2 (2026-10-28):** 8 ekspresi (idle/vibe/nom/yay/whoa/hmm/oops/sleep) dari `assets/mascot/keby.mjs`, warna ikut tint; `pickMood()` + test; Keby di toast, HUD (Caps/Bluetooth/Wi-Fi), drop, now playing (pill ≥200px), empty/error state panel; animasi langkah kaki, goyang, lompat, pop, melirik; ikon app + tray baru; installer NSIS dengan ikon + sidebar/header Keby | 🟡 tinggal dicek |
| **Indikator sistem di notch:** Caps Lock, volume, kecerahan (laptop), Bluetooth & Wi-Fi nyala/mati, perangkat Bluetooth terhubung/terputus, jaringan Wi-Fi tersambung/putus; bisa dimatikan | ✅ dicek user |
| **Volume sistem** (slider + mute) di tab Musik | ✅ dicek user |
| **Rapikan panel (2026-10-28):** tombol play di tengah, slider volume lebih panjang, scrollbar shelf/clipboard transparan (muncul saat hover), label "Keby Island" di panel (kecuali tab Shelf), preview shelf kotak seragam + nama item tidak kepotong | 🟡 tinggal dicek |
| **Tampilan & Claude (2026-10-30):** gaya notch / floating, liquid glass + tint (tanpa blur desktop asli: WebView2 tidak bisa), ukuran jadi Auto/100/115/130/150% (slider lebar/tinggi dihapus), idle menampilkan hari-tanggal-bulan-tahun, now playing judul + artis, tab Claude jadi status sesi Claude Code + izin di notch lewat hooks (chat lama dihapus) | 🟡 tinggal dicek |
| **Buka chat WhatsApp dari notifikasi (2026-11-02):** klik baris / tombol Buka chat memanggil COM toast activator WhatsApp dengan argumen `launch` toast dari `wpndatabase.db` | ✅ dicek user |
| **Kalender & task (2026-11-02):** tab Kalender (migrasi v5 `tasks`), task per tanggal: tambah, ceklis, hapus | ✅ dicek user |
| **Pengingat task (2026-11-05):** jam opsional di task (migrasi v6). Saat waktunya: bunyi, toast, notch terbuka ke Kalender hari ini. Sekali per task, task selesai tidak berbunyi, terlewat saat app mati menyusul hanya kalau masih hari yang sama. Jam dipilih dari kolom Jam/Menit di dalam panel (bukan popup native, yang berisiko menutup panel). Panel Kalender diperbesar jadi 620×380 (panel lain tetap 460×230) dengan teks lebih besar | ✅ dicek user |
| **Tampilan V2 (2026-11-02, via `/impeccable`):** tampilan utama (default), V1 tetap bisa dipilih di saklar Versi tampilan. Lampu tidur + mata hidup: dasar polos tanpa gradien, cahaya dari Keby, mata mengikuti kursor (stream dari Rust), panel tanpa label header, kontrol kenyal, Pengaturan ikut (tombol Mac dipertahankan atas permintaan user). | ✅ dicek user |
| **Rail & seret dari Clipboard (2026-11-05):** Clipboard tukar posisi dengan Claude (Claude sekarang di balik Lainnya). Item bisa diseret ke app lain: teks sebagai teks, gambar sebagai file PNG. WhatsApp dan Discord mengabaikan teks yang di-drop, jadi di sana Keby menyalin teks lalu klik titik lepas + `Ctrl+V` (menimpa clipboard; `Esc` membatalkan) | ✅ dicek user |
| **Notch minggir saat `Win+Shift+S` (2026-11-05):** notch disembunyikan selama overlay Snipping Tool jadi jendela aktif, muncul lagi tanpa merebut fokus. Jendela Snipping Tool biasa tidak memengaruhi notch | ✅ dicek user |
| **Minggir saat fullscreen (2026-11-05):** notch disembunyikan selama app fullscreen (game, video, presentasi) aktif di monitor yang sama, tanpa hover; muncul lagi tanpa merebut fokus. Maximized biasa dan desktop tidak dihitung | ✅ dicek user |
| **Salin teks dari gambar (2026-11-05):** tombol di item gambar Clipboard, OCR lokal lewat `Windows.Media.Ocr`, tanpa jaringan dan tanpa library baru. Hasilnya masuk clipboard + riwayat. Bahasa mengikuti bahasa Windows yang punya OCR | ✅ dicek user |
| **Paste cepat (2026-11-05):** `Ctrl+Alt+V` (bisa diganti/dimatikan di Pengaturan → Shortcut) membuka Clipboard dengan nomor, `1`–`9` paste ke app yang tadi aktif, `Esc` balik tanpa paste. Menimpa clipboard | ✅ dicek user |
| **Timer & Pomodoro (2026-11-05):** tab Timer (di balik Lainnya): Fokus 25, Istirahat 5, atau menit sendiri (1–600); jeda, lanjut, berhenti. Hitung mundur tampil di pill, mendahului lagu. Saat habis: bunyi, toast, notch terbuka ke tab Timer. Timer hilang kalau app ditutup | ✅ dicek user |
| **Bahasa Indonesia (santai) / Inggris,** termasuk menu tray dan format tanggal | ✅ dicek user |

## Architecture / Security

| Item | Status |
|---|---|
| Modul terpisah per tanggung jawab (lihat README) | ✅ |
| Command untuk request, event untuk update (`island://*`, `settings://`, `clipboard://`, `media://`, `weather://`, `hud://`) | ✅ |
| Error type jelas (`AppError`) + logging ke file | ✅ |
| Permission Tauri minimal (event; tombol jendela hanya di window Pengaturan) | ✅ |
| Validasi input (path shelf, settings di-clamp, koordinat, shortcut) | ✅ |
| File shelf tidak pernah dieksekusi | ✅ |
| Clipboard tidak diunggah ke server | ✅ (tidak ada kode jaringan di clipboard) |
| Timeout jaringan | ✅ 10 detik untuk Open-Meteo/Nominatim |
| Token/secret tidak plaintext | ✅ tidak ada secret sama sekali (tanpa OAuth) |
| Privasi lokasi | ✅ koordinat dibulatkan ~1 km sebelum dikirim |

## Kendala teknis yang sudah diatasi

1. **Drag-and-drop tidak jalan di Windows.** WebView2 merender di proses lain; OLE cuma mencari drop target di proses yang sama ([wry#1639](https://github.com/tauri-apps/wry/issues/1639)). Solusi: `dropzone.rs` memasang `IDropTarget` sendiri di semua window di bawah island dan mengecek ulang tiap 2 detik.
2. **Island turun ~30px saat pertama tampil.** Solusi: island mengunci posisinya sendiri di event `Moved`/`ScaleFactorChanged`.
3. **Animasi expand patah-patah & notch ikut goyang saat slider Pengaturan digeser.** Solusi: window island ukuran tetap (sekarang 1000×400 termasuk ruang rail), animasi murni CSS, area transparan click-through, kursor dilacak Rust.
4. **Window Pengaturan putih kosong.** Window dibuat dari *sync command* bikin WebView2 macet. Solusi: `open_settings` jadi async.
5. **reqwest 0.13 default pakai aws-lc (butuh CMake/NASM).** Solusi: pakai `native-tls` (schannel Windows).
6. **Gradien CSS tidak bisa dianimasikan.** Solusi: dua warna didaftarkan sebagai `@property --c1/--c2`, jadi pergantian warna antar lagu bisa halus.
7. **Notifikasi ganda saat radio dimatikan** (misal "Bluetooth mati" lalu "Buds terputus"). Solusi: notifikasi terputus disembunyikan kalau radionya sendiri yang mati.
8. **Nama item shelf kepotong.** Kotak preview pakai `aspect-ratio`, jadi foto portrait memanjangkan kotaknya dan nama terdorong keluar. Solusi: tinggi kotak dikunci sama dengan lebar, foto `object-cover`.
9. **`tauri build` gagal: RC.EXE tidak ada di PATH.** Solusi: set `RC` ke `rc.exe` di Windows Kits (lihat README).
10. **Tombol Pengaturan di rail tidak bisa diklik + notch menutup saat di-hover.** Rail (7 tombol) lebih tinggi dari panel yang pendek, padahal area hover Rust cuma setinggi panel. Solusi: Rail mengukur tinggi aslinya dan mengirimnya ke Rust (`set_rail_bottom`); area hover = panel + kolom rail setinggi rail.
11. **`tauri dev` berhenti dengan `Access is denied` pada `target\debug\keby-island.exe`.** Keby dev lama masih hidup setelah rebuild dan mengunci exe, lalu tetap jalan tanpa induk. Penyebab kenapa tidak tertutup belum diketahui. Solusi sementara: `taskkill /IM keby-island.exe /F`, lalu jalankan dev lagi.
12. **Notch menutupi menu `Win+Shift+S`.** Notch dinaikkan ke topmost tiap ~0,5 detik. Deteksi pertama (overlay tanpa title bar) salah: log menunjukkan overlay punya `WS_CAPTION` (`0x14c00000`). Solusi: kenali lewat exe Snipping Tool + tanpa `WS_THICKFRAME`.

## Verifikasi terakhir

- `cargo test`: **56 test lolos** (termasuk area hover rail yang lebih tinggi dari panel) (termasuk parsing judul/isi notifikasi, deteksi notifikasi baru, bisukan app, geser posisi island tetap di dalam layar, konversi PNG → JPG/BMP/TIFF/PDF lewat WIC sungguhan, struktur xref PDF + dirender `Windows.Data.Pdf`, hasil ditahan lalu disimpan/dihapus, nama hasil tidak menimpa) (termasuk parser LRC + timing per kata, pemilihan hasil LRCLIB, file lirik lokal). Mencakup geometri & DPI, hit-area pill + rail, migrasi DB, shelf (file asli aman), clipboard (URL, dedupe, trim, pratinjau), PNG, settings (clamp, shortcut, row lama), nama player, waktu WinRT, parsing cuaca/geocoding/Nominatim, pembulatan koordinat, indikator (cuma muncul saat berubah, diff perangkat Bluetooth).
- `npm run build` (tsc strict + vite): lolos.
- `npm test` (Vitest): **50 test lolos** (termasuk `mood.test.ts`) (termasuk lirik kata demi kata). Mencakup state machine, perekam shortcut, waktu relatif, posisi lagu, helper cuaca dua bahasa, kelengkapan kamus Indonesia, warna aksen dari cover, palet notch (kontras, gradien, fallback, pastel).
- `impeccable detect`: 0 temuan.
- `cargo test --manifest-path native/Cargo.toml`: **190 test lolos** (1 di-ignore: render PNG).

## Berikutnya

0. Update otomatis: kode terpasang, repo rilis `kfblogic/keby-island-releases` sudah dibuat. Rilis v0.1.2 sudah terbit. Sisa: user pasang manual sekali, unduh dan pasang update baru teruji saat rilis 0.1.3.
1. User cek: konversi saat drop (gambar + Word → PDF), maskot Keby v2 (tiap ekspresi), setting posisi, perubahan panel 2026-10-28, lirik.
2. User tes installer NSIS (install, start, Start with Windows).
3. Kirim screenshot island + Pengaturan untuk finish review + `DESIGN.md`.
4. Setup sertifikat + tes notifikasi live (README → Notifikasi live).
5. User cek tab Claude (2026-10-29): chat, model, folder proyek, riwayat, sesi terminal, resize panel; rail ringkas (Lainnya); icon taskbar/Task Manager setelah Assets + resources.pri ditaruh di samping exe.

## Migrasi UI native (Slint, tanpa WebView)

Rancangan: [`docs/superpowers/specs/2026-11-30-native-ui-design.md`](docs/superpowers/specs/2026-11-30-native-ui-design.md). Kode di `native/`; app Tauri di `src-tauri/` tetap jalan sampai paritas fitur.

| # | Fitur | Status |
|---|---|---|
| 1 | Fondasi + notch compact (window Slint transparan, anchor, hover buka/tutup, data statis) | ✅ dicek user |
| 2 | Perilaku window (click-through, fullscreen, topmost, anchor ulang saat monitor/DPI berubah). Pilihan monitor menunggu Pengaturan (fitur 5) | 🟡 fullscreen dicek user ✅; click-through, Snipping Tool, topmost, ganti monitor belum dikonfirmasi |
| 3 | Siklus hidup (single-instance, tray, autostart, hotkey buka/tutup). Shortcut quick paste menyusul di fitur 11; pembukaan Pengaturan dari tray di fitur 5 | ✅ dicek user |
| 4 | Idle: Keby (wajah idle/sleep, kedip, mata mengikuti kursor), titik, tanggal, jam. Cuaca di fitur 10 | ✅ dicek user |
| 5a | Pengaturan: model + muat dari `keby.db` bersama dan diterapkan: bahasa, tema, preset warna, skala, radius, opacity, animasi, gaya notch/floating, auto-hide, maskot, monitor + geser, shortcut | ✅ dicek user |
| 5b | Jendela Pengaturan native (sidebar, pencarian) + halaman Tampilan, simpan ke `keby.db`. Dibuka dari tray dan peluncuran kedua | ✅ dicek user |
| 5c | Halaman Perilaku (bahasa, animasi, maskot, mulai bersama Windows), Shortcut (perekam + daftar ulang shortcut global), Tentang (versi, data, reset), glass di Tampilan. Opsi HUD, notifikasi dan quick paste datang bersama fiturnya | ✅ dicek user |
| 6a | Musik: now playing lewat Windows media session, cover (didekode Windows), baris lagu di pill, panel Musik (cover, judul, progres, putar/jeda/next/previous), warna island ikut lagu, halaman Pengaturan Musik, baris tab (rail). Volume sistem di fitur 7 | 🟡 test otomatis lulus; tinggal dicek manual |
| 6b | Lirik: `lyrics.rs`, baris yang dinyanyikan di pill, daftar lirik di panel, halaman Pengaturan Lirik | 🟡 test otomatis lulus; tinggal dicek manual |
| 7 | HUD + volume (`hud.rs`, `volume.rs`, kontrol volume di panel Musik, saklar Indikator sistem di Pengaturan → Perilaku) | 🟡 test otomatis lulus; tinggal dicek manual |
| 8 | Notifikasi (`notify.rs`, `notify.slint`, toast WinRT, WhatsApp deep-link, Pengaturan Notifikasi) | 🟡 test otomatis lulus; tinggal dicek manual |
| 9 | Kalender + Timer (`tasks.rs`, `calendar.slint`, pengingat task + Pomodoro/countdown) | 🟡 test otomatis lulus; tinggal dicek manual |
| 10 | Cuaca (`weather.rs` WinHTTP + `cache`, lokasi otomatis/kota manual, UI + Pengaturan Cuaca) | 🟡 test otomatis lulus; tinggal dicek manual |
| 11 | Clipboard + Quick Paste (`clipboard.rs`, `clipboard.slint`, OCR `Windows.Media.Ocr`, `Ctrl+Alt+V`, drag-out, Pengaturan Clipboard) | 🟡 test otomatis lulus; tinggal dicek manual |
| 12 | Shelf + Drop Zone (`shell.rs`, `dropzone.rs`, `shelf.rs`, `shelf.slint`, thumbnail Shell/PDF, drag-out) | 🟡 test otomatis lulus; tinggal dicek manual |
| 13 | Konversi File (`convert.rs`, `convert.slint`, WIC EXIF/format + image/Word/LibreOffice → PDF + PDF → gambar via `Windows.Data.Pdf`, drop zone terbelah, Pengaturan Konversi) | 🟡 test otomatis lulus; tinggal dicek manual |
| 14 | Claude (`claude.rs`, `claude.slint`, hooks + izin di notch + Pengaturan Claude) | 🟡 test otomatis lulus; tinggal dicek manual |
| 15 | Terjemah (`translate.rs`, `translate.slint`, murni Slint + WinHTTP, 0 WebView) | 🟡 test otomatis lulus; tinggal dicek manual |
| 16 | Pengemasan + Updater (`updater.rs`, `updater.slint`, `cargo-packager`, Minisign, sparse package) | 🟡 test otomatis lulus; tinggal dicek manual |
| 17 | Cutover | ⬜ |

Keputusan: V2 saja, renderer software, updater diganti, installer `cargo-packager`, Terjemah murni native Slint + WinHTTP (tanpa WebView2), Pengaturan native, lisensi Slint belum dipilih (repo belum punya lisensi).
