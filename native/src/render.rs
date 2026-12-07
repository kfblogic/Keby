//! Draws the island to PNG files with Slint's software renderer, no window and no screen
//! capture: `KEBY_RENDER_OUT=<dir> cargo test render -- --ignored`. For checking how a screen
//! looks without running the app.

use std::{cell::RefCell, path::Path, rc::Rc, time::Duration};

use slint::{
    platform::{
        software_renderer::{MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType},
        Platform, WindowAdapter,
    },
    ComponentHandle, PhysicalSize, PlatformError,
};

use crate::IslandWindow;

const W: usize = 1130;
const H: usize = 632;
/// What the island sits on in the PNGs (a dark desktop).
const DESKTOP: [u8; 3] = [48, 48, 48];

/// Every window Slint asks for gets its own software window; the test finds them by order.
struct TestPlatform(Rc<RefCell<Vec<Rc<MinimalSoftwareWindow>>>>);

impl Platform for TestPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        self.0.borrow_mut().push(window.clone());
        Ok(window)
    }
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { 0xEDB8_8320 ^ (crc >> 1) } else { crc >> 1 };
        }
    }
    !crc
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend((data.len() as u32).to_be_bytes());
    let mut body = kind.to_vec();
    body.extend(data);
    out.extend(&body);
    out.extend(crc32(&body).to_be_bytes());
}

/// An RGB PNG with stored (uncompressed) deflate blocks: big, but no dependency.
fn png(w: usize, h: usize, rgb: &[u8]) -> Vec<u8> {
    let mut raw = Vec::with_capacity(h * (w * 3 + 1));
    for row in rgb.chunks(w * 3) {
        raw.push(0);
        raw.extend(row);
    }
    let mut z = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = raw.chunks(65_535).collect();
    for (i, block) in blocks.iter().enumerate() {
        z.push((i + 1 == blocks.len()) as u8);
        z.extend((block.len() as u16).to_le_bytes());
        z.extend((!(block.len() as u16)).to_le_bytes());
        z.extend(*block);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &raw {
        a = (a + x as u32) % 65_521;
        b = (b + a) % 65_521;
    }
    z.extend(((b << 16) | a).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::new();
    ihdr.extend((w as u32).to_be_bytes());
    ihdr.extend((h as u32).to_be_bytes());
    ihdr.extend([8, 2, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}

/// Renders the window, crops (x, y, w, h), enlarges it `zoom` times and writes `<name>.png`.
fn save(win: &MinimalSoftwareWindow, dir: &Path, name: &str, crop: (usize, usize, usize, usize), zoom: usize) {
    let (w, h) = (win.size().width as usize, win.size().height as usize);
    let mut buf = vec![PremultipliedRgbaColor::default(); w * h];
    win.draw_if_needed(|r| {
        r.render(&mut buf, w);
    });
    let (cx, cy, cw, ch) = crop;
    let mut rgb = Vec::with_capacity(cw * ch * zoom * zoom * 3);
    for y in 0..ch * zoom {
        for x in 0..cw * zoom {
            let p = buf[(cy + y / zoom) * w + cx + x / zoom];
            for (c, bg) in [p.red, p.green, p.blue].into_iter().zip(DESKTOP) {
                rgb.push((c as u32 + bg as u32 * (255 - p.alpha as u32) / 255).min(255) as u8);
            }
        }
    }
    std::fs::write(dir.join(format!("{name}.png")), png(cw * zoom, ch * zoom, &rgb)).unwrap();
}

/// Lets 260 ms animations finish.
fn settle() {
    std::thread::sleep(Duration::from_millis(450));
    slint::platform::update_timers_and_animations();
}

#[test]
#[ignore = "writes PNGs; set KEBY_RENDER_OUT"]
fn render_idle_and_expanded() {
    use crate::{
        island::Island,
        media::{Cover, CoverUpdate, NowPlaying},
        palette,
        settings::{ColorPreset, NotchStyle, Scale, Settings, Theme},
    };
    let Some(dir) = std::env::var_os("KEBY_RENDER_OUT") else { return };
    let dir = Path::new(&dir);
    std::fs::create_dir_all(dir).unwrap();

    let windows = Rc::new(RefCell::new(Vec::new()));
    slint::platform::set_platform(Box::new(TestPlatform(windows.clone()))).unwrap();
    let ui = IslandWindow::new().unwrap();
    let win = windows.borrow()[0].clone();
    win.set_size(PhysicalSize::new(W as u32, H as u32));
    ui.set_win_width(W as f32);
    ui.show().unwrap();

    // The island as the settings describe it (Island::install applies them all).
    let look = |name: &str, s: Settings| {
        Island::install(&ui, s, None);
        ui.set_date("Mon, 30 Nov 2026".into());
        ui.set_time("21:21".into());
        settle();
        save(&win, dir, name, (340, 0, 450, 64), 3);
    };
    look("idle-glass", Settings { glass: true, glass_tint: 0.5, ..Settings::default() });
    look("idle-glass-light", Settings { glass: true, theme: Theme::Light, ..Settings::default() });
    look("idle", Settings::default());
    look("idle-mint", Settings { color_preset: ColorPreset::Mint, ..Settings::default() });
    look("idle-light", Settings { theme: Theme::Light, ..Settings::default() });
    look("idle-floating", Settings { notch_style: NotchStyle::Floating, opacity: 0.8, ..Settings::default() });
    look("idle-tab", Settings { auto_hide: true, ..Settings::default() });
    look("idle-no-mascot", Settings { mascot_enabled: false, ..Settings::default() });

    // Eyes toward the cursor, asleep, and the open panel on the default look.
    Island::install(&ui, Settings::default(), None);
    ui.set_date("Mon, 30 Nov 2026".into());
    ui.set_time("21:21".into());
    ui.set_look_x(4.0);
    ui.set_look_y(-1.0);
    settle();
    save(&win, dir, "idle-looking-right", (340, 0, 450, 64), 3);
    ui.set_look_x(0.0);
    ui.set_look_y(0.0);
    ui.set_mood("sleep".into());
    settle();
    save(&win, dir, "sleep", (340, 0, 450, 64), 3);
    // The panel opens like it does for the hotkey.
    Island::install(&ui, Settings::default(), None);
    Island::with(|i| i.toggle());
    settle();
    save(&win, dir, "expanded", (320, 0, 490, 280), 2);

    // Music: the nothing/off views, then a song with a cover (a made-up gradient) in the pill
    // and in the panel, in a few looks.
    for (name, s) in [
        ("music-off", Settings { music_enabled: false, ..Settings::default() }),
        ("music-nothing", Settings::default()),
        ("music-nothing-light", Settings { theme: Theme::Light, mascot_enabled: false, ..Settings::default() }),
    ] {
        Island::install(&ui, s, None);
        Island::with(|i| i.media_changed(None, CoverUpdate::None));
        Island::with(|i| i.toggle());
        settle();
        save(&win, dir, name, (320, 0, 490, 280), 2);
    }
    let song = |title: &str, artist: &str, playing: bool| NowPlaying {
        app: "Spotify".into(),
        title: title.into(),
        artist: artist.into(),
        album: String::new(),
        playing,
        can_play_pause: true,
        can_next: true,
        can_previous: false,
        position_ms: 63_000,
        duration_ms: 214_000,
        position_at: crate::media::now_ms(),
        track_key: title.into(),
    };
    let cover = || {
        let (w, h) = (120u32, 120u32);
        let rgba: Vec<u8> = (0..w * h).flat_map(|i| [(i % w * 255 / w) as u8, 70, (255 - i % w * 255 / w) as u8, 255]).collect();
        let song = palette::song_from_pixels(&rgba, w as usize);
        CoverUpdate::Set(Cover { width: w, height: h, rgba, song })
    };
    // (name, settings, title, panel crop (x, y, w, h, zoom): None is the resting pill)
    let panel = Some((300, 0, 530, 300, 2));
    for (name, s, title, open) in [
        ("playing", Settings::default(), "Netes Eluhku Mili Deres", None),
        ("playing-long", Settings::default(), "A very long title that keeps going and going past the pill", None),
        ("playing-light", Settings { theme: Theme::Light, ..Settings::default() }, "Netes", None),
        ("playing-own-colours", Settings { color_follow_music: false, ..Settings::default() }, "Netes", None),
        ("music", Settings::default(), "Netes Eluhku Mili Deres", panel),
        ("music-light", Settings { theme: Theme::Light, ..Settings::default() }, "Netes Eluhku Mili Deres", panel),
        ("music-no-mascot", Settings { mascot_enabled: false, ..Settings::default() }, "Netes", panel),
        ("music-big", Settings { scale: Scale::S150, ..Settings::default() }, "Netes", Some((200, 0, 730, 420, 1))),
    ] {
        Island::install(&ui, s, None);
        Island::with(|i| i.media_changed(Some(song(title, "Hindia, Matter Mos", true)), cover()));
        if open.is_some() {
            Island::with(|i| i.toggle());
        }
        settle();
        let (x, y, w, h, zoom) = open.unwrap_or((340, 0, 450, 64, 3));
        save(&win, dir, name, (x, y, w, h), zoom);
    }

    // The Settings window, on the mint look the island has now.
    let settings = Settings { color_preset: ColorPreset::Mint, ..Settings::default() };
    Island::install(&ui, settings.clone(), None);
    let placement: crate::watch::SharedPlacement = Default::default();
    crate::settings_window::init(None, placement);
    crate::settings_window::open();
    let sw = windows.borrow()[1].clone();
    sw.set_size(PhysicalSize::new(960, 680));
    settle();
    save(&sw, dir, "settings", (0, 0, 960, 680), 1);
    // Floating, light, with the radius slider held (so the preview shows the opened island).
    let light = Settings { notch_style: NotchStyle::Floating, theme: Theme::Light, color_preset: ColorPreset::Custom, ..Settings::default() };
    Island::install(&ui, light, None);
    sw.set_size(PhysicalSize::new(960, 1500));
    crate::settings_window::open();
    settle();
    save(&sw, dir, "settings-light", (0, 0, 960, 1500), 1);

    // The other pages, on the mint look with liquid glass on.
    Island::install(&ui, Settings { color_preset: ColorPreset::Mint, glass: true, ..Settings::default() }, None);
    sw.set_size(PhysicalSize::new(960, 700));
    crate::settings_window::open();
    for (pane, name) in [(1, "settings-behavior"), (2, "settings-shortcuts"), (3, "settings-about"), (4, "settings-music"), (5, "settings-lyrics")] {
        crate::settings_window::pick_pane(pane);
        settle();
        save(&sw, dir, name, (0, 0, 960, 700), 1);
    }
}
