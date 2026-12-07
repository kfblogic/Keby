//! UI text in both languages, with the same keys and wording as src/lib/i18n.ts. Only the keys a
//! native screen uses are here; each screen's feature brings its own.

use crate::settings::Language;

/// (English, Indonesian)
fn pair(key: &str) -> Option<(&'static str, &'static str)> {
    Some(match key {
        "set.group.island" => ("Island", "Island"),
        "set.pane.appearance" => ("Appearance", "Tampilan"),
        "set.search" => ("Search", "Cari"),
        "set.noMatch" => ("No settings match “{q}”.", "Nggak ada pengaturan yang cocok sama “{q}”."),
        "set.applyFailed" => ("Couldn't apply that change: {error}", "Perubahannya gagal dipakai: {error}"),
        "set.autoHide" => ("Auto-hide", "Sembunyikan otomatis"),
        "set.autoHideHint" => (
            "At rest the island shrinks to a thin tab at the top of the screen. Hover it to open, move away and it tucks back. Notifications and indicators still pop out.",
            "Saat diam, island mengecil jadi tab tipis di atas layar. Arahkan kursor untuk membukanya, jauhkan dan dia menyembunyi lagi. Notifikasi dan indikator tetap muncul.",
        ),
        "set.shape" => ("Size and shape", "Ukuran dan bentuk"),
        "set.size" => ("Size", "Ukuran"),
        "set.sizeHint" => ("Auto picks a size from your screen's width.", "Auto memilih ukuran dari lebar layarmu."),
        "set.sizeAuto" => ("Auto", "Auto"),
        "set.style" => ("Style", "Gaya"),
        "set.styleHint" => (
            "Notch hangs from the top edge; floating sits just below it as a separate pill.",
            "Notch menempel di tepi atas; floating melayang sedikit di bawahnya sebagai pill terpisah.",
        ),
        "set.styleNotch" => ("Notch", "Notch"),
        "set.styleFloating" => ("Floating", "Floating"),
        "set.radius" => ("Corner radius", "Lengkungan sudut"),
        "set.position" => ("Position", "Posisi"),
        "set.monitor" => ("Screen", "Layar"),
        "set.monitorHint" => (
            "If the chosen screen is unplugged, the island moves to the primary one.",
            "Kalau layar yang dipilih dicabut, island pindah ke layar utama.",
        ),
        "set.monitorPrimary" => ("Primary", "Utama"),
        "set.monitorN" => ("Screen {n}", "Layar {n}"),
        "set.offset" => ("Horizontal position", "Posisi horizontal"),
        "set.offsetCenter" => ("Centre", "Tengah"),
        "set.offsetLeft" => ("{n}% left", "{n}% ke kiri"),
        "set.offsetRight" => ("{n}% right", "{n}% ke kanan"),
        "set.color" => ("Colour", "Warna"),
        "set.presets" => ("Island colours", "Warna island"),
        "set.customColors" => ("Your colours", "Warnamu sendiri"),
        "set.customColorsHint" => (
            "Any two colours as #rrggbb; they're deepened a little so text stays readable.",
            "Bebas dua warna dalam #rrggbb; sedikit digelapkan supaya teks tetap terbaca.",
        ),
        "set.customStart" => ("Left colour", "Warna kiri"),
        "set.customEnd" => ("Right colour", "Warna kanan"),
        "set.look" => ("Look", "Gaya"),
        "set.opacity" => ("Opacity", "Transparansi"),
        "set.islandColor" => ("Island color", "Warna island"),
        "set.theme.dark" => ("Dark", "Gelap"),
        "set.theme.light" => ("Light", "Terang"),
        "stage.compact" => ("Compact · resting", "Kecil · lagi diam"),
        "stage.expanded" => ("Expanded · on hover", "Terbuka · pas di-hover"),
        "preset.midnight" => ("Midnight", "Malam"),
        "preset.aurora" => ("Aurora", "Aurora"),
        "preset.sunset" => ("Sunset", "Senja"),
        "preset.ocean" => ("Ocean", "Samudra"),
        "preset.grape" => ("Grape", "Anggur"),
        "preset.forest" => ("Forest", "Hutan"),
        "preset.rose" => ("Rose", "Mawar"),
        "preset.crimson" => ("Crimson", "Merah tua"),
        "preset.ember" => ("Ember", "Bara"),
        "preset.gold" => ("Gold", "Emas"),
        "preset.olive" => ("Olive", "Zaitun"),
        "preset.mint" => ("Mint", "Mint"),
        "preset.lagoon" => ("Lagoon", "Laguna"),
        "preset.sky" => ("Sky", "Langit"),
        "preset.indigo" => ("Indigo", "Nila"),
        "preset.violet" => ("Violet", "Ungu"),
        "preset.neon" => ("Neon", "Neon"),
        "preset.candy" => ("Candy", "Permen"),
        "preset.mocha" => ("Mocha", "Moka"),
        "preset.slate" => ("Slate", "Batu"),
        "preset.custom" => ("Custom", "Kustom"),
        "set.group.keby" => ("Keby", "Keby"),
        "set.pane.behavior" => ("Behavior", "Perilaku"),
        "set.pane.shortcuts" => ("Shortcuts", "Shortcut"),
        "set.pane.about" => ("About", "Tentang"),
        "set.language" => ("Language", "Bahasa"),
        "set.languageHint" => ("Used by the island, Settings and the tray menu.", "Dipakai di island, Pengaturan, sama menu tray."),
        "set.motion" => ("Motion", "Gerakan"),
        "set.animations" => ("Animations", "Animasi"),
        "set.animationsHint" => (
            "Expand, collapse and slide-in. Windows' reduce-motion setting is always respected.",
            "Animasi buka, tutup, sama pas muncul. Kalau Windows diatur buat kurangin animasi, itu tetap diikutin.",
        ),
        "set.indicators" => ("Indicators", "Indikator"),
        "set.hud" => ("System indicators", "Indikator sistem"),
        "set.hudHint" => (
            "Show Caps Lock, volume, brightness, Bluetooth and Wi-Fi changes in the notch. Brightness works on laptop screens.",
            "Tampilin perubahan Caps Lock, volume, kecerahan, Bluetooth, sama Wi-Fi di notch. Kecerahan cuma jalan di layar laptop.",
        ),
        "set.mascot" => ("Keby the mascot", "Maskot Keby"),
        "set.mascotHint" => (
            "Keby wanders in the notch and reacts: music, files, copies, indicators, loading and errors. Naps after a while.",
            "Keby jalan-jalan di notch dan ikut bereaksi: musik, file, copy, indikator, loading, error. Ketiduran kalau kelamaan.",
        ),
        "set.startup" => ("Startup", "Startup"),
        "set.startWithWindows" => ("Start with Windows", "Jalan pas Windows nyala"),
        "set.startWithWindowsHint" => ("Launch Keby Island when you sign in", "Keby Island langsung jalan pas kamu login"),
        "set.global" => ("Global", "Global"),
        "set.toggleShortcut" => ("Open or close the island", "Buka atau tutup island"),
        "set.toggleShortcutHint" => (
            "Works from any app. Click, then press the keys. Backspace turns it off.",
            "Bisa dipakai dari aplikasi mana aja. Klik, terus tekan tombolnya. Backspace buat matiin.",
        ),
        "set.shortcutTaken" => (
            "Couldn't register {shortcut}, another app may be using it",
            "{shortcut} nggak bisa dipakai, mungkin sudah dipakai app lain",
        ),
        "set.glass" => ("Liquid glass", "Liquid glass"),
        "set.glassHint" => (
            "Clear, iOS-style glass with a glowing rim instead of a solid colour. The desktop behind isn't blurred.",
            "Kaca bening ala iOS dengan tepi berkilau, bukan warna solid. Desktop di belakangnya tidak diburamkan.",
        ),
        "set.glassTint" => ("Glass tint", "Tint kaca"),
        "set.yourData" => ("Your data", "Data kamu"),
        "set.yourDataHint" => (
            "Settings, shelf references, clipboard history and the weather cache stay on this PC. Shelf files are never moved, changed or deleted.",
            "Pengaturan, daftar shelf, riwayat clipboard, sama cache cuaca semuanya cuma ada di PC ini. File di shelf nggak pernah dipindah, diubah, atau dihapus.",
        ),
        "set.resetAll" => ("Reset all settings", "Reset semua pengaturan"),
        "set.resetHint" => (
            "Size, look, motion, shortcut, startup and features go back to defaults. Your shelf and clipboard are kept.",
            "Ukuran, gaya, animasi, shortcut, startup, dan fitur balik ke awal. Shelf sama clipboard tetap aman.",
        ),
        "set.reset" => ("Reset…", "Reset…"),
        "set.resetConfirm" => ("Click again to reset", "Klik sekali lagi buat reset"),
        "rec.press" => ("Press keys…", "Tekan tombolnya…"),
        "rec.off" => ("Off · click to set", "Mati · klik buat ngatur"),
        "rec.badKey" => ("That key can't be used.", "Tombol itu nggak bisa dipakai."),
        "rec.needModifier" => (
            "Add Ctrl, Alt or Win so it doesn't block normal typing.",
            "Tambahin Ctrl, Alt, atau Win biar nggak ganggu pas ngetik.",
        ),
        "set.group.features" => ("Features", "Fitur"),
        "set.pane.music" => ("Music", "Musik"),
        "set.showNowPlaying" => ("Show now playing", "Tampilin lagu yang diputar"),
        "set.showNowPlayingHint" => (
            "Song, cover, play/pause, next, previous and volume on the island.",
            "Lagu, cover, putar/jeda, next, previous, sama volume langsung di island.",
        ),
        "set.howItWorks" => ("How it works", "Cara kerjanya"),
        "set.mediaSource" => ("Uses Windows media controls", "Pakai kontrol media Windows"),
        "set.mediaSourceHint" => (
            "The same source as the media panel in Windows' volume flyout. Works with the Spotify app (Free or Premium), browsers and other players. No account, login or API key. The volume slider controls your speakers or headphones.",
            "Sumbernya sama kayak panel media di pop-up volume Windows. Bisa buat aplikasi Spotify (Free atau Premium), browser, dan pemutar lain. Nggak perlu akun, login, atau API key. Slider volume ngatur speaker atau headset kamu.",
        ),
        "set.detected" => ("Detected", "Kedeteksi"),
        "set.lookingPlayer" => ("Looking for a player…", "Lagi nyari pemutar musik…"),
        "set.nothingPlaying" => ("Nothing playing right now. Start music in any app.", "Lagi nggak ada yang diputar. Coba putar lagu di aplikasi apa aja."),
        "set.playing" => ("Playing", "Lagi diputar"),
        "set.paused" => ("Paused", "Dijeda"),
        "set.none" => ("None", "Nggak ada"),
        "set.followMusic" => ("Follow the song", "Ikut warna lagu"),
        "set.followMusicHint" => (
            "While music plays, the island takes its colours from the album cover.",
            "Pas musik diputar, warna island diambil dari cover albumnya.",
        ),
        "island.tab.music" => ("Music", "Musik"),
        "island.settings" => ("Settings", "Pengaturan"),
        "common.turnOnInSettings" => ("Turn on in Settings", "Nyalain di Pengaturan"),
        "music.off" => ("Now playing is off", "Now playing lagi mati"),
        "music.looking" => ("Looking for a player…", "Lagi nyari pemutar musik…"),
        "music.nothing" => ("Nothing playing", "Nggak ada yang diputar"),
        "music.nothingHint" => (
            "Play something in Spotify, your browser or any media app and it shows up here.",
            "Putar lagu di Spotify, browser, atau aplikasi musik apa aja, nanti muncul di sini.",
        ),
        "music.unknownArtist" => ("Unknown artist", "Artis nggak diketahui"),
        "music.previous" => ("Previous", "Sebelumnya"),
        "music.next" => ("Next", "Selanjutnya"),
        "music.play" => ("Play", "Putar"),
        "music.pause" => ("Pause", "Jeda"),
        "music.volume" => ("Volume", "Volume"),
        "music.mute" => ("Mute", "Matiin suara"),
        "music.unmute" => ("Unmute", "Nyalain suara"),
        "music.noAudio" => ("No audio device", "Nggak ada speaker atau headset"),
        // HUD
        "hud.capsOn" => ("Caps Lock on", "Caps Lock nyala"),
        "hud.capsOff" => ("Caps Lock off", "Caps Lock mati"),
        "hud.volume" => ("Volume", "Volume"),
        "hud.muted" => ("Muted", "Suara mati"),
        "hud.brightness" => ("Brightness", "Kecerahan"),
        "hud.btOn" => ("Bluetooth on", "Bluetooth nyala"),
        "hud.btOff" => ("Bluetooth off", "Bluetooth mati"),
        "hud.btConnected" => ("Connected", "Terhubung"),
        "hud.btDisconnected" => ("Disconnected", "Terputus"),
        "hud.wifiOn" => ("Wi-Fi on", "Wi-Fi nyala"),
        "hud.wifiOff" => ("Wi-Fi off", "Wi-Fi mati"),
        "hud.wifiConnectedTo" => ("Connected to {ssid}", "Nyambung ke {ssid}"),
        "hud.wifiConnected" => ("Wi-Fi connected", "Wi-Fi nyambung"),
        "hud.wifiDisconnected" => ("Wi-Fi disconnected", "Wi-Fi putus"),
        // From Rust (error::tr in the Tauri app), shown under the controls.
        "music.errNothing" => ("Nothing is playing.", "Lagi nggak ada yang diputar."),
        "music.errRefused" => ("The player didn't accept that command.", "Pemutar musiknya nolak perintah itu."),
        // Lyrics + Settings > Lyrics
        "set.pane.lyrics" => ("Lyrics", "Lirik"),
        "set.lyrics" => ("Lyrics", "Lirik"),
        "set.lyricsHint" => (
            "Synced lyrics in the Music view and the notch while a song plays.",
            "Lirik yang jalan bareng lagu, di tab Musik dan di notch.",
        ),
        "set.lyricsSource" => ("Where lyrics come from", "Liriknya dari mana"),
        "set.lyricsSourceHint" => (
            "First your own .lrc files in the lyrics folder, then LRCLIB (lrclib.net), a free community database. Spotify doesn't offer lyrics to other apps. Lyrics are copyrighted by their owners; LRCLIB's are community-contributed, so use them for personal listening.",
            "Pertama dari file .lrc kamu sendiri di folder lirik, terus dari LRCLIB (lrclib.net), database lirik gratis dari komunitas. Spotify nggak ngasih lirik ke aplikasi lain. Hak cipta lirik punya pemiliknya; lirik LRCLIB dikumpulin komunitas, jadi pakai buat dengerin pribadi aja ya.",
        ),
        "set.lyricsFolder" => ("Your lyrics folder", "Folder lirik kamu"),
        "set.lyricsFolderHint" => (
            "Drop files named “Artist - Title.lrc” here. They always take priority and never leave your PC.",
            "Taruh file bernama “Artis - Judul.lrc” di sini. File ini selalu dipakai duluan dan nggak pernah keluar dari PC kamu.",
        ),
        "set.openFolder" => ("Open folder", "Buka folder"),
        "lyrics.show" => ("Show lyrics", "Tampilin lirik"),
        "lyrics.hide" => ("Hide lyrics", "Sembunyiin lirik"),
        "lyrics.loading" => ("Finding lyrics…", "Lagi nyari lirik…"),
        "lyrics.notFound" => ("No lyrics found for this song", "Lirik lagu ini nggak ketemu"),
        "lyrics.instrumental" => ("Instrumental", "Instrumental"),
        "lyrics.noSync" => ("These lyrics have no timing, so they can't follow the song", "Lirik ini nggak ada timing-nya, jadi nggak bisa ngikutin lagu"),
        "lyrics.error" => ("Couldn't load lyrics: {message}", "Lirik gagal dimuat: {message}"),
        "lyrics.fromLrclib" => ("Lyrics from LRCLIB", "Lirik dari LRCLIB"),
        "lyrics.fromLocal" => ("Lyrics from your .lrc file", "Lirik dari file .lrc kamu"),
        "lyrics.errTimeout" => ("lyrics service didn't answer in time", "layanan lirik nggak merespons"),
        "lyrics.errNet" => ("no internet connection", "nggak ada koneksi internet"),
        "lyrics.errService" => ("lyrics service error", "layanan lirik error"),
        // Calendar + Tasks + Timer (Feature 9)
        "island.tab.calendar" => ("Calendar", "Kalender"),
        "island.tab.timer" => ("Timer", "Timer"),
        "cal.prev" => ("Previous month", "Bulan sebelumnya"),
        "cal.next" => ("Next month", "Bulan berikutnya"),
        "cal.empty" => ("No tasks yet for this day", "Belum ada task buat hari ini"),
        "cal.add" => ("Add task…", "Tambah task…"),
        "cal.time" => ("Remind at", "Ingatkan jam"),
        "cal.timeClear" => ("Clear", "Hapus"),
        "cal.timeDone" => ("Done", "Selesai"),
        "cal.hour" => ("Hour", "Jam"),
        "cal.minute" => ("Minute", "Menit"),
        "cal.errEmpty" => ("Write a task title first.", "Tulis judul task dulu ya."),
        "cal.errNotFound" => ("That task wasn't found.", "Task-nya nggak ketemu."),
        "cal.errInvalid" => ("Invalid date or time.", "Tanggal atau jam nggak valid."),
        "clip.delete" => ("Delete", "Hapus"),
        "toast.taskDue" => ("Reminder: {title}", "Pengingat: {title}"),
        "toast.tasksDue" => ("{n} tasks due now", "{n} task waktunya sekarang"),
        "timer.focus" => ("Focus", "Fokus"),
        "timer.break" => ("Break", "Istirahat"),
        "timer.custom" => ("Timer", "Timer"),
        "timer.preset" => ("{label} {n} min", "{label} {n} mnt"),
        "timer.minutes" => ("min", "mnt"),
        "timer.start" => ("Start", "Mulai"),
        "timer.pause" => ("Pause", "Jeda"),
        "timer.resume" => ("Resume", "Lanjut"),
        "timer.stop" => ("Stop", "Berhenti"),
        "timer.focusDone" => ("Focus done, time for a break", "Fokus selesai, waktunya istirahat"),
        "timer.breakDone" => ("Break's over", "Istirahat selesai"),
        "timer.customDone" => ("Time's up", "Waktu habis"),
        _ => return None,
    })
}

/// The text for `key`; an unknown key shows itself, so a typo is visible rather than blank.
pub fn t(lang: Language, key: &str) -> &'static str {
    match pair(key) {
        Some((en, id)) => if lang == Language::En { en } else { id },
        None => {
            log::warn!("no text for key {key:?}");
            "?"
        }
    }
}

/// `t` with `{name}` placeholders filled in.
pub fn tv(lang: Language, key: &str, vars: &[(&str, &str)]) -> String {
    vars.iter().fold(t(lang, key).to_string(), |s, (name, value)| s.replace(&format!("{{{name}}}"), value))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Language::{En, Id};

    #[test]
    fn placeholders_are_filled() {
        assert_eq!(tv(En, "set.offsetLeft", &[("n", "30")]), "30% left");
        assert_eq!(tv(Id, "set.monitorN", &[("n", "2")]), "Layar 2");
        assert_eq!(tv(Id, "set.noMatch", &[("q", "zz")]), "Nggak ada pengaturan yang cocok sama “zz”.");
    }

    #[test]
    fn both_languages_have_text_and_keep_their_placeholders() {
        for key in [
            "set.pane.appearance", "set.autoHideHint", "set.customColorsHint", "stage.compact", "preset.crimson", "set.offsetRight", "set.shortcutTaken", "set.glassHint", "rec.needModifier",
            "set.mediaSourceHint", "set.followMusicHint", "music.nothingHint", "music.errRefused", "common.turnOnInSettings",
            "set.pane.lyrics", "set.lyricsHint", "set.lyricsSourceHint", "set.lyricsFolderHint", "set.openFolder",
            "lyrics.show", "lyrics.hide", "lyrics.loading", "lyrics.notFound", "lyrics.instrumental",
            "lyrics.noSync", "lyrics.error", "lyrics.fromLrclib", "lyrics.fromLocal", "lyrics.errTimeout", "lyrics.errNet", "lyrics.errService",
            "set.hudHint", "music.volume", "music.mute", "music.unmute", "music.noAudio",
            "hud.capsOn", "hud.capsOff", "hud.btOn", "hud.btOff", "hud.btConnected", "hud.btDisconnected",
            "hud.wifiOn", "hud.wifiOff", "hud.wifiConnectedTo", "hud.wifiConnected", "hud.wifiDisconnected",
            "island.tab.calendar", "island.tab.timer", "cal.prev", "cal.next", "cal.empty", "cal.add",
            "cal.time", "cal.timeClear", "cal.timeDone", "cal.hour", "cal.minute", "cal.errEmpty",
            "cal.errNotFound", "cal.errInvalid", "clip.delete", "toast.taskDue", "toast.tasksDue",
            "timer.focus", "timer.break", "timer.custom", "timer.preset", "timer.minutes",
            "timer.start", "timer.pause", "timer.resume", "timer.stop",
            "timer.focusDone", "timer.breakDone", "timer.customDone",
        ] {
            let (en, id) = pair(key).unwrap();
            assert!(!en.is_empty() && !id.is_empty(), "{key}");
            for ph in ["{n}", "{q}", "{error}", "{shortcut}", "{message}", "{ssid}", "{title}", "{label}"] {
                assert_eq!(en.contains(ph), id.contains(ph), "{key} {ph}");
            }
        }
        assert_eq!(t(En, "nope"), "?");
    }
}
