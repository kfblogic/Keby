//! The Settings window: built when it is opened and dropped when it is closed, so it costs no
//! memory while shut. Every change applies to the island at once; the write to `keby.db` follows
//! 0.3 s after the last change, so dragging a slider is not a stream of disk writes.
//!
//! Pages: Appearance, Behavior, Shortcuts and About. The pages of the other features (music,
//! weather, clipboard, ...) arrive with those features.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use slint::{CloseRequestResponse, Color, ComponentHandle, Model, ModelRc, Timer, TimerMode, VecModel};

use crate::{
    autostart, clipboard, clock, convert,
    db::Db,
    hotkey,
    island::{quick_paste_island, toggle_island, Island},
    mode::IslandMode,
    notify, palette,
    recorder::{self, Recorded},
    settings,
    settings::{ColorPreset, Language, NotchStyle, Place, Scale, Settings, TempUnit, Theme},
    strings::{t, tv},
    tray,
    watch::{Placement, SharedPlacement},
    weather,
    win, ConvertSettingsView, Look, NavGroup, NavItem, NotifySettingsView, SettingsWindow, Swatch, Tr, UpdaterView, WeatherSettingsView,
};

const SAVE_DELAY: Duration = Duration::from_millis(300);
/// How long "Click again to reset" waits before it backs off.
const RESET_ARMED: Duration = Duration::from_secs(4);

/// A sidebar page. Keywords are in both languages so the search works in either.
struct Pane {
    id: i32,
    title: &'static str,
    group: &'static str,
    /// SVG path commands on a 24-unit grid (icons.tsx).
    icon: &'static str,
    keywords: &'static str,
}

const PANES: [Pane; 11] = [
    Pane {
        id: 0,
        title: "set.pane.appearance",
        group: "set.group.island",
        icon: "M3 4h18M7 4v3a4 4 0 0 0 4 4h2a4 4 0 0 0 4-4V4M5 16h14M8 20h8",
        keywords: "version v1 v2 versi tampilan look size scale auto radius corner opacity theme dark light preview colour color gradient preset position monitor screen left right notch floating glass liquid tint ukuran skala sudut tema gelap terang warna gradien posisi layar kiri kanan melayang kaca",
    },
    Pane {
        id: 1,
        title: "set.pane.behavior",
        group: "set.group.island",
        icon: "M5 12h4l2-6 2 12 2-6h4",
        keywords: "animation motion startup windows login language bahasa indonesia english animasi caps lock volume brightness kecerahan indikator hud mascot maskot keby",
    },
    Pane {
        id: 2,
        title: "set.pane.shortcuts",
        group: "set.group.island",
        icon: "M5 6h14a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2zM7 10h.01M11 10h.01M15 10h.01M8 14h8",
        keywords: "keyboard hotkey global key esc hover pintasan tombol",
    },
    Pane {
        id: 4,
        title: "set.pane.music",
        group: "set.group.features",
        icon: "M9 18V5l11-2v13M3 18a3 3 0 1 0 6 0a3 3 0 1 0 -6 0M14 16a3 3 0 1 0 6 0a3 3 0 1 0 -6 0",
        keywords: "spotify now playing media next previous song cover player volume follow colour color musik lagu warna ikut",
    },
    Pane {
        id: 5,
        title: "set.pane.lyrics",
        group: "set.group.features",
        icon: "M4 6h16M4 11h11M4 16h7M17 14v6M14 20a1.5 1.5 0 1 0 3 0a1.5 1.5 0 1 0 -3 0",
        keywords: "song words provider lrclib lrc karaoke lirik lagu",
    },
    Pane {
        id: 6,
        title: "set.pane.weather",
        group: "set.group.features",
        icon: weather::RAIL_ICON,
        keywords: "weather forecast temperature celsius fahrenheit city location open-meteo nominatim cuaca suhu kota lokasi ramalan",
    },
    Pane {
        id: 7,
        title: "set.pane.clipboard",
        group: "set.group.features",
        icon: "M8 4h8a1 1 0 0 1 1 1v2a1 1 0 0 1-1 1H8a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1zM7 6H6a2 2 0 0 0-2 2v11a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-1",
        keywords: "clipboard history copy paste quick image ocr pin clear riwayat salin tempel cepat gambar bersihin",
    },
    Pane {
        id: 8,
        title: "set.pane.claude",
        group: "set.group.features",
        icon: "M12 3.5L13.6 9a2 2 0 0 0 1.4 1.4L20.5 12l-5.5 1.6a2 2 0 0 0-1.4 1.4L12 20.5L10.1 15a2 2 0 0 0-1.2-1.2L3.5 12L9 10.4A2 2 0 0 0 10.4 9z",
        keywords: "claude code ai hooks permission prompt session izin sesi",
    },
    Pane {
        id: 9,
        title: "set.pane.notify",
        group: "set.group.features",
        icon: notify::RAIL_ICON,
        keywords: "notifications toast alert whatsapp mute hide body privacy notifikasi pesan bisukan sembunyikan privasi",
    },
    Pane {
        id: 10,
        title: "set.pane.convert",
        group: "set.group.features",
        icon: convert::RAIL_ICON,
        keywords: "convert file image jpg png bmp tiff pdf word docx libreoffice drop konversi gambar dokumen ubah",
    },
    Pane {
        id: 3,
        title: "set.pane.about",
        group: "set.group.keby",
        icon: "M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18M12 11v5M12 8h.01",
        keywords: "version data reset defaults update check pembaruan versi atur ulang",
    },
];

const SCALES: [(Scale, &str); 5] = [(Scale::Auto, ""), (Scale::S100, "100%"), (Scale::S115, "115%"), (Scale::S130, "130%"), (Scale::S150, "150%")];

const PRESETS: [(ColorPreset, &str); 21] = [
    (ColorPreset::Midnight, "midnight"),
    (ColorPreset::Aurora, "aurora"),
    (ColorPreset::Sunset, "sunset"),
    (ColorPreset::Ocean, "ocean"),
    (ColorPreset::Grape, "grape"),
    (ColorPreset::Forest, "forest"),
    (ColorPreset::Rose, "rose"),
    (ColorPreset::Crimson, "crimson"),
    (ColorPreset::Ember, "ember"),
    (ColorPreset::Gold, "gold"),
    (ColorPreset::Olive, "olive"),
    (ColorPreset::Mint, "mint"),
    (ColorPreset::Lagoon, "lagoon"),
    (ColorPreset::Sky, "sky"),
    (ColorPreset::Indigo, "indigo"),
    (ColorPreset::Violet, "violet"),
    (ColorPreset::Neon, "neon"),
    (ColorPreset::Candy, "candy"),
    (ColorPreset::Mocha, "mocha"),
    (ColorPreset::Slate, "slate"),
    (ColorPreset::Custom, "custom"),
];

/// What the window needs from outside: the database, the watcher's placement and the three things
/// that touch Windows (startup entry, global shortcut), so tests can stand in for them.
pub struct Deps {
    /// None when `keby.db` could not be opened: changes still apply, they just aren't kept.
    pub db: Option<Arc<Db>>,
    pub placement: SharedPlacement,
    pub startup_is_on: fn() -> bool,
    pub set_startup: fn(bool) -> Result<(), String>,
    /// `Err` is the accelerator another app already owns (empty when unknown).
    pub set_shortcut: fn(&str) -> Result<(), String>,
    pub set_quick_shortcut: fn(&str) -> Result<(), String>,
}

fn real_set_shortcut(accel: &str) -> Result<(), String> {
    let quick = current().map(|s| s.quick_paste_shortcut).unwrap_or_default();
    hotkey::replace(vec![(accel.to_string(), toggle_island as fn()), (quick, quick_paste_island as fn())])
}

fn real_set_quick_shortcut(accel: &str) -> Result<(), String> {
    let toggle = current().map(|s| s.shortcut).unwrap_or_default();
    hotkey::replace(vec![(toggle, toggle_island as fn()), (accel.to_string(), quick_paste_island as fn())])
}

struct Window {
    ui: SettingsWindow,
    pane: Cell<i32>,
    query: RefCell<String>,
    /// The radius slider is held: the preview shows the opened island, where the radius shows.
    engaged: Cell<bool>,
    error: RefCell<String>,
    /// While the shortcut recorder is open: the modifiers held, and why the last key was refused.
    preview: RefCell<String>,
    problem: RefCell<String>,
    quick_preview: RefCell<String>,
    quick_problem: RefCell<String>,
    reset_armed: Cell<bool>,
    clip_cleared: Cell<bool>,
    clip_clear_armed: Cell<bool>,
    save_timer: Timer,
    reset_timer: Timer,
    clip_clear_timer: Timer,
    clip_cleared_timer: Timer,
    weather_query: RefCell<String>,
    weather_results: RefCell<Option<Vec<Place>>>,
    weather_search_error: RefCell<Option<String>>,
    weather_search_gen: Cell<u64>,
    weather_search_timer: Timer,
}

thread_local! {
    static DEPS: RefCell<Option<Rc<Deps>>> = const { RefCell::new(None) };
    static WINDOW: RefCell<Option<Rc<Window>>> = const { RefCell::new(None) };
    static DIRTY: Cell<bool> = const { Cell::new(false) };
}

pub fn init(db: Option<Arc<Db>>, placement: SharedPlacement) {
    init_with(Deps {
        db,
        placement,
        startup_is_on: autostart::is_enabled,
        set_startup: autostart::set_enabled,
        set_shortcut: real_set_shortcut,
        set_quick_shortcut: real_set_quick_shortcut,
    });
}

pub fn init_with(deps: Deps) {
    DEPS.with(|d| *d.borrow_mut() = Some(Rc::new(deps)));
}

fn deps() -> Option<Rc<Deps>> {
    DEPS.with(|d| d.borrow().clone())
}

/// Brings the Settings HWND to the foreground once Slint has created it.
fn focus_when_ready(ui: slint::Weak<SettingsWindow>, tries: u32) {
    let Some(ui_strong) = ui.upgrade() else { return };
    if let Some(hwnd) = win::hwnd_of(ui_strong.window()) {
        win::bring_to_front(hwnd);
    } else if tries > 0 {
        Timer::single_shot(Duration::from_millis(10), move || focus_when_ready(ui, tries - 1));
    }
}

/// Show the window, creating it the first time (and again after it was closed).
pub fn open() {
    if let Some(w) = WINDOW.with(|w| w.borrow().clone()) {
        w.refresh();
        w.ui.window().set_minimized(false);
        let _ = w.ui.show();
        focus_when_ready(w.ui.as_weak(), 20);
        return;
    }
    match build() {
        Ok(w) => {
            w.refresh();
            let _ = w.ui.show();
            focus_when_ready(w.ui.as_weak(), 20);
            WINDOW.with(|slot| *slot.borrow_mut() = Some(w));
        }
        Err(e) => log::error!("couldn't open Settings: {e}"),
    }
}

/// What is playing changed: the "Detected" row and the preview follow it.
pub fn media_changed() {
    with(|w| w.refresh());
}

/// Weather state changed: refresh Settings > Weather and the island preview.
pub fn weather_changed() {
    with(|w| w.refresh());
}

/// Claude hooks changed: refresh Settings > Claude Code.
pub fn claude_changed() {
    with(|w| w.refresh());
}

/// Notifications state or mute list changed: refresh Settings > Notifications.
pub fn notify_changed() {
    with(|w| w.refresh());
}

/// Convert settings or pending list changed: refresh Settings > Convert.
pub fn convert_changed() {
    with(|w| w.refresh());
}

/// Updater state changed: refresh Settings > About.
pub fn updater_changed() {
    with(|w| w.refresh());
}

pub fn weather_search_loaded(gen: u64, res: Result<Vec<Place>, String>) {
    with(|w| {
        if w.weather_search_gen.get() != gen {
            return;
        }
        match res {
            Ok(list) => {
                *w.weather_results.borrow_mut() = Some(list);
                *w.weather_search_error.borrow_mut() = None;
            }
            Err(e) => {
                *w.weather_results.borrow_mut() = None;
                *w.weather_search_error.borrow_mut() = Some(e);
            }
        }
        w.refresh();
    });
}

/// Write any change still waiting for its 0.3 s: called when the window closes and at exit.
pub fn flush() {
    save_now();
}

fn with(f: impl FnOnce(&Rc<Window>)) {
    if let Some(w) = WINDOW.with(|w| w.borrow().clone()) {
        f(&w);
    }
}

fn current() -> Option<Settings> {
    let mut out = None;
    Island::with(|i| out = Some(i.settings()));
    out
}

/// Show `message` (already translated) at the top of the page.
fn fail(message: String) {
    with(|w| {
        *w.error.borrow_mut() = message;
        w.refresh();
    });
}

fn save_now() {
    if !DIRTY.with(|d| d.replace(false)) {
        return;
    }
    let (Some(s), Some(deps)) = (current(), deps()) else { return };
    let result = match &deps.db {
        Some(db) => settings::save(db, &s),
        None => Err("keby.db is not available".into()),
    };
    if let Err(e) = result {
        log::warn!("saving settings failed: {e}");
        fail(tv(s.language, "set.applyFailed", &[("error", &e)]));
    }
}

/// Apply a change to the island now, and keep it a moment later.
fn commit(change: impl FnOnce(&mut Settings)) {
    let Some(mut s) = current() else { return };
    let before = s.language;
    change(&mut s);
    let s = s.clamped();
    if let Some(d) = deps() {
        *d.placement.write().unwrap_or_else(|e| e.into_inner()) = Placement { monitor: s.monitor.clone(), offset: s.position_offset, scale: s.scale.factor() };
    }
    if s.language != before {
        tray::relabel(s.language);
    }
    Island::with(|i| i.update(s));
    DIRTY.with(|d| d.set(true));
    with(|w| {
        w.error.borrow_mut().clear();
        w.save_timer.start(TimerMode::SingleShot, SAVE_DELAY, save_now);
        w.refresh();
    });
}

fn color(hex: &str) -> Color {
    let [r, g, b] = palette::parse(hex);
    Color::from_rgb_u8(r, g, b)
}

/// Switch to a page, as a click in the sidebar does (for the render test).
#[cfg(test)]
pub fn pick_pane(id: i32) {
    with(|w| w.ui.invoke_nav_picked(id));
}

fn rgb(c: palette::Rgb) -> Color {
    Color::from_rgb_u8(c[0], c[1], c[2])
}

/// A slider value (f32) as the setting it sets: on the slider's step, so the row stores 0.8, not
/// 0.800000011920929.
fn to_step(v: f32, step: f64) -> f64 {
    (v as f64 / step).round() * step
}

fn is_hex(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|x| x.is_ascii_hexdigit())
}

/// A key pressed in a shortcut recorder. True when the recording is over.
fn record_shortcut(quick: bool, text: &str, ctrl: bool, alt: bool, shift: bool, meta: bool) -> bool {
    let Some(deps) = deps() else { return true };
    let lang = current().map_or(Language::En, |s| s.language);
    let set = |preview: &str, problem: &str| {
        with(|w| {
            if quick {
                *w.quick_preview.borrow_mut() = preview.to_string();
                *w.quick_problem.borrow_mut() = problem.to_string();
            } else {
                *w.preview.borrow_mut() = preview.to_string();
                *w.problem.borrow_mut() = problem.to_string();
            }
            w.refresh();
        })
    };
    match recorder::record(text, ctrl, alt, shift, meta) {
        Recorded::Pending(mods) => {
            set(&mods, "");
            false
        }
        Recorded::Invalid(reason) => {
            set("", t(lang, reason));
            false
        }
        Recorded::Cancel => {
            set("", "");
            true
        }
        outcome @ (Recorded::Ok(_) | Recorded::Off) => {
            let accel = if let Recorded::Ok(a) = outcome { a } else { String::new() };
            let res = if quick { (deps.set_quick_shortcut)(&accel) } else { (deps.set_shortcut)(&accel) };
            match res {
                Ok(()) => {
                    set("", "");
                    commit(|s| {
                        if quick {
                            s.quick_paste_shortcut = accel;
                        } else {
                            s.shortcut = accel;
                        }
                    });
                }
                Err(taken) => {
                    let name = if taken.is_empty() { accel } else { taken };
                    set("", &tv(lang, "set.shortcutTaken", &[("shortcut", &name)]));
                }
            }
            true
        }
    }
}

fn shortcut_key(text: &str, ctrl: bool, alt: bool, shift: bool, meta: bool) -> bool {
    record_shortcut(false, text, ctrl, alt, shift, meta)
}

fn quick_shortcut_key(text: &str, ctrl: bool, alt: bool, shift: bool, meta: bool) -> bool {
    record_shortcut(true, text, ctrl, alt, shift, meta)
}

fn clip_clear_clicked(include_pinned: bool) {
    let Some(deps) = deps() else { return };
    let armed = WINDOW.with(|w| w.borrow().as_ref().is_some_and(|w| w.clip_clear_armed.get()));
    if include_pinned && !armed {
        with(|w| {
            w.clip_clear_armed.set(true);
            w.clip_clear_timer.start(TimerMode::SingleShot, RESET_ARMED, || {
                with(|w| {
                    w.clip_clear_armed.set(false);
                    w.refresh();
                })
            });
            w.refresh();
        });
        return;
    }
    with(|w| {
        w.clip_clear_armed.set(false);
        w.clip_clear_timer.stop();
    });
    if let Some(db) = deps.db.as_deref() {
        if let Err(e) = clipboard::clear(db, include_pinned) {
            let lang = current().map_or(Language::En, |s| s.language);
            fail(tv(lang, "set.applyFailed", &[("error", &e)]));
            return;
        }
    }
    Island::with(|i| i.clipboard_reload());
    with(|w| {
        w.clip_cleared.set(true);
        w.clip_cleared_timer.start(TimerMode::SingleShot, Duration::from_secs(2), || {
            with(|w| {
                w.clip_cleared.set(false);
                w.refresh();
            })
        });
        w.refresh();
    });
}

/// The startup switch: the Run entry first, and the setting only when that worked.
fn set_startup(on: bool) {
    let Some(deps) = deps() else { return };
    match (deps.set_startup)(on) {
        Ok(()) => commit(|s| s.launch_at_startup = on),
        Err(e) => {
            log::warn!("launch at startup: {e}");
            fail(tv(current().map_or(Language::En, |s| s.language), "set.applyFailed", &[("error", &e)]));
        }
    }
}

/// "Reset…" asks for a second click within 4 s; then every setting goes back to its default.
fn reset_clicked() {
    let armed = WINDOW.with(|w| w.borrow().as_ref().map(|w| w.reset_armed.get())).unwrap_or(false);
    if !armed {
        with(|w| {
            w.reset_armed.set(true);
            w.reset_timer.start(TimerMode::SingleShot, RESET_ARMED, || {
                with(|w| {
                    w.reset_armed.set(false);
                    w.refresh();
                })
            });
            w.refresh();
        });
        return;
    }
    let Some(deps) = deps() else { return };
    let defaults = Settings::default();
    // Like the Tauri app's reset: the shortcut and the startup entry follow the defaults too.
    if let Err(taken) = (deps.set_shortcut)(&defaults.shortcut) {
        log::warn!("reset: couldn't register {} ({taken})", defaults.shortcut);
    }
    if let Err(taken) = (deps.set_quick_shortcut)(&defaults.quick_paste_shortcut) {
        log::warn!("reset: couldn't register {} ({taken})", defaults.quick_paste_shortcut);
    }
    if let Err(e) = (deps.set_startup)(defaults.launch_at_startup) {
        log::warn!("reset: startup entry: {e}");
    }
    with(|w| {
        w.reset_armed.set(false);
        w.reset_timer.stop();
    });
    commit(|s| *s = defaults);
}

fn build() -> Result<Rc<Window>, slint::PlatformError> {
    let ui = SettingsWindow::new()?;
    ui.set_radius_min(8.0);
    ui.set_radius_max(40.0);
    ui.set_opacity_min(0.4);
    ui.set_opacity_max(1.0);

    ui.on_search_edited(|q| {
        with(|w| {
            *w.query.borrow_mut() = q.to_string();
            w.refresh();
        })
    });
    ui.on_nav_picked(|id| {
        with(|w| {
            w.pane.set(id);
            w.refresh();
        })
    });

    // Appearance
    ui.on_auto_hide_toggled(|v| commit(|s| s.auto_hide = v));
    ui.on_scale_picked(|i| commit(|s| s.scale = SCALES[(i as usize).min(SCALES.len() - 1)].0));
    ui.on_style_picked(|i| commit(|s| s.notch_style = if i == 1 { NotchStyle::Floating } else { NotchStyle::Notch }));
    ui.on_radius_changed(|v| commit(|s| s.radius = to_step(v, 1.0)));
    ui.on_radius_engaged(|on| {
        with(|w| {
            w.engaged.set(on);
            w.refresh();
        })
    });
    ui.on_monitor_picked(|i| {
        commit(|s| {
            let names = win::monitor_names();
            s.monitor = if i <= 0 { String::new() } else { names.get(i as usize - 1).cloned().unwrap_or_default() };
        })
    });
    // A hair either side of the middle snaps to the middle.
    ui.on_offset_changed(|v| commit(|s| s.position_offset = if v.abs() < 0.03 { 0.0 } else { to_step(v, 0.01) }));
    ui.on_preset_picked(|i| commit(|s| s.color_preset = PRESETS[(i as usize).min(PRESETS.len() - 1)].0));
    ui.on_custom_edited(|which, text| {
        // Typing "#12" on the way to "#123456" must not change anything yet.
        if is_hex(&text) {
            commit(|s| {
                let hex = text.to_ascii_lowercase();
                if which == 0 { s.color_custom.0 = hex } else { s.color_custom.1 = hex }
            })
        }
    });
    ui.on_glass_toggled(|v| commit(|s| s.glass = v));
    ui.on_glass_tint_changed(|v| commit(|s| s.glass_tint = to_step(v, 0.01)));
    ui.on_opacity_changed(|v| commit(|s| s.opacity = to_step(v, 0.01)));
    ui.on_theme_picked(|i| commit(|s| s.theme = if i == 1 { Theme::Light } else { Theme::Dark }));

    // Behavior
    ui.on_language_picked(|i| commit(|s| s.language = if i == 1 { Language::Id } else { Language::En }));
    ui.on_animations_toggled(|v| commit(|s| s.animations = v));
    ui.on_hud_toggled(|v| commit(|s| s.hud_enabled = v));
    ui.on_mascot_toggled(|v| commit(|s| s.mascot_enabled = v));
    ui.on_startup_toggled(set_startup);

    // Music
    ui.on_music_toggled(|v| commit(|s| s.music_enabled = v));
    ui.on_follow_music_toggled(|v| commit(|s| s.color_follow_music = v));

    // Lyrics
    ui.on_lyrics_toggled(|v| commit(|s| s.lyrics_enabled = v));
    ui.on_open_lyrics_folder(|| {
        if let Err(e) = crate::lyrics::open_folder() {
            let lang = current().map_or(Language::En, |s| s.language);
            fail(tv(lang, "set.applyFailed", &[("error", &e)]));
        }
    });

    // Weather
    ui.on_weather_enabled_toggled(|v| commit(|s| s.weather_enabled = v));
    ui.on_weather_auto_location_toggled(|v| commit(|s| s.weather_auto_location = v));
    ui.on_weather_open_location_settings(|| {
        let _ = weather::open_location_settings();
    });
    ui.on_weather_unit_picked(|i| commit(|s| s.weather_unit = if i == 1 { TempUnit::F } else { TempUnit::C }));
    ui.on_weather_refresh(|| Island::with(|i| i.refresh_weather()));
    ui.on_weather_city_picked(|idx| {
        let picked = WINDOW.with(|w| {
            w.borrow().as_ref().and_then(|win| {
                let place = win.weather_results.borrow().as_ref().and_then(|r| r.get(idx as usize)).cloned();
                if place.is_some() {
                    win.weather_query.borrow_mut().clear();
                    *win.weather_results.borrow_mut() = None;
                    *win.weather_search_error.borrow_mut() = None;
                    win.weather_search_gen.set(win.weather_search_gen.get().wrapping_add(1));
                    win.weather_search_timer.stop();
                }
                place
            })
        });
        if let Some(place) = picked {
            commit(|s| {
                s.weather_auto_location = false;
                s.weather_place = Some(place);
            });
        }
    });
    ui.on_weather_search_edited(|q| {
        with(|w| {
            let q = q.to_string();
            *w.weather_query.borrow_mut() = q.clone();
            let gen = w.weather_search_gen.get().wrapping_add(1);
            w.weather_search_gen.set(gen);
            if q.trim().chars().count() < 2 {
                w.weather_search_timer.stop();
                *w.weather_results.borrow_mut() = None;
                *w.weather_search_error.borrow_mut() = None;
                w.refresh();
                return;
            }
            let lang = current().map_or(Language::En, |s| s.language);
            w.weather_search_timer.start(TimerMode::SingleShot, Duration::from_millis(300), move || {
                weather::search_async(q.clone(), lang, gen);
            });
        });
    });

    // Clipboard
    ui.on_clip_enabled_toggled(|v| commit(|s| s.clipboard_enabled = v));
    ui.on_clip_images_toggled(|v| commit(|s| s.clipboard_images = v));
    ui.on_clip_max_changed(|v| commit(|s| s.clipboard_max_items = to_step(v, 10.0) as u32));
    ui.on_clip_clear(clip_clear_clicked);

    // Claude
    ui.on_claude_hooks_toggled(|on| Island::with(|i| i.claude_install_hooks(on)));

    // Notifications
    ui.on_notify_enabled_toggled(|v| commit(|s| s.notify_enabled = v));
    ui.on_notify_hide_body_toggled(|v| commit(|s| s.notify_hide_body = v));
    ui.on_notify_status_action(|| Island::with(|i| i.notify_status_action()));
    ui.on_notify_unmute_app(|app| Island::with(|i| i.notify_unmute(&app)));

    // Convert
    ui.on_convert_enabled_toggled(|v| commit(|s| s.convert_enabled = v));
    ui.on_convert_target_picked(|i| commit(|s| s.convert_target = convert::target_from_index(i)));
    ui.on_convert_clear(|| Island::with(|i| i.convert_clear()));

    // Shortcuts, About
    ui.on_shortcut_key(|text, ctrl, alt, shift, meta| shortcut_key(&text, ctrl, alt, shift, meta));
    ui.on_quick_shortcut_key(|text, ctrl, alt, shift, meta| quick_shortcut_key(&text, ctrl, alt, shift, meta));
    ui.on_update_check(|| Island::with(|i| i.updater_check()));
    ui.on_update_install(|| Island::with(|i| i.updater_install()));
    ui.on_reset_clicked(reset_clicked);

    ui.window().on_close_requested(|| {
        save_now();
        // Dropped after the close finishes, so a shut Settings window holds no memory.
        let _ = slint::invoke_from_event_loop(|| WINDOW.with(|w| *w.borrow_mut() = None));
        CloseRequestResponse::HideWindow
    });

    Ok(Rc::new(Window {
        ui,
        pane: Cell::new(0),
        query: RefCell::new(String::new()),
        engaged: Cell::new(false),
        error: RefCell::new(String::new()),
        preview: RefCell::new(String::new()),
        problem: RefCell::new(String::new()),
        quick_preview: RefCell::new(String::new()),
        quick_problem: RefCell::new(String::new()),
        reset_armed: Cell::new(false),
        clip_cleared: Cell::new(false),
        clip_clear_armed: Cell::new(false),
        save_timer: Timer::default(),
        reset_timer: Timer::default(),
        clip_clear_timer: Timer::default(),
        clip_cleared_timer: Timer::default(),
        weather_query: RefCell::new(String::new()),
        weather_results: RefCell::new(None),
        weather_search_error: RefCell::new(None),
        weather_search_gen: Cell::new(0),
        weather_search_timer: Timer::default(),
    }))
}

impl Window {
    /// Put every control in line with the island's settings.
    fn refresh(&self) {
        let Some(s) = current() else { return };
        let lang = s.language;
        let ui = &self.ui;

        ui.global::<Look>().set_accent(rgb(palette::lamp_tint(s.color_preset, &s.color_custom)));
        self.strings(lang);

        // Sidebar: the pages that match the search, grouped.
        let q = self.query.borrow().trim().to_lowercase();
        let shown: Vec<&Pane> = PANES.iter().filter(|p| q.is_empty() || format!("{} {}", t(lang, p.title), p.keywords).to_lowercase().contains(&q)).collect();
        let mut groups: Vec<NavGroup> = Vec::new();
        for pane in &shown {
            let item = NavItem { id: pane.id, title: t(lang, pane.title).into(), icon: pane.icon.into() };
            match groups.iter().position(|g| g.title.as_str() == t(lang, pane.group)) {
                Some(i) => {
                    let mut items: Vec<NavItem> = groups[i].items.iter().collect();
                    items.push(item);
                    groups[i].items = ModelRc::new(VecModel::from(items));
                }
                None => groups.push(NavGroup { title: t(lang, pane.group).into(), items: ModelRc::new(VecModel::from(vec![item])) }),
            }
        }
        ui.set_nav(ModelRc::new(VecModel::from(groups)));
        let pane = self.pane.get();
        ui.set_pane(pane);
        ui.set_pane_title(t(lang, PANES.iter().find(|p| p.id == pane).map_or("set.pane.appearance", |p| p.title)).into());
        ui.set_no_match(tv(lang, "set.noMatch", &[("q", &self.query.borrow())]).into());
        ui.set_error(self.error.borrow().as_str().into());

        // Appearance
        ui.set_auto_hide(s.auto_hide);
        let options = |items: Vec<String>| ModelRc::new(VecModel::from(items.into_iter().map(Into::into).collect::<Vec<slint::SharedString>>()));
        ui.set_scale_options(options(SCALES.iter().map(|(sc, label)| if *sc == Scale::Auto { t(lang, "set.sizeAuto").into() } else { label.to_string() }).collect()));
        ui.set_scale_index(SCALES.iter().position(|(sc, _)| *sc == s.scale).unwrap_or(0) as i32);
        ui.set_style_options(options(vec![t(lang, "set.styleNotch").into(), t(lang, "set.styleFloating").into()]));
        ui.set_style_index((s.notch_style == NotchStyle::Floating) as i32);
        ui.set_radius_value(s.radius as f32);
        ui.set_radius_text(format!("{} px", s.radius.round()).into());

        let names = win::monitor_names();
        let monitors: Vec<String> = if names.len() > 1 {
            std::iter::once(t(lang, "set.monitorPrimary").to_string()).chain((1..=names.len()).map(|n| tv(lang, "set.monitorN", &[("n", &n.to_string())]))).collect()
        } else {
            Vec::new()
        };
        ui.set_monitors(options(monitors));
        ui.set_monitor_index(names.iter().position(|n| *n == s.monitor).map_or(0, |i| i as i32 + 1));
        ui.set_offset_value(s.position_offset as f32);
        ui.set_offset_text(offset_text(lang, s.position_offset).into());

        let swatches: Vec<Swatch> = PRESETS
            .iter()
            .map(|(preset, id)| {
                let (c1, c2) = palette::island_colors(s.theme, *preset, &s.color_custom);
                Swatch { name: t(lang, &format!("preset.{id}")).into(), c1: color(&c1), c2: color(&c2), selected: *preset == s.color_preset }
            })
            .collect();
        ui.set_swatches(ModelRc::new(VecModel::from(swatches)));
        ui.set_custom_selected(s.color_preset == ColorPreset::Custom);
        ui.set_custom_start(s.color_custom.0.as_str().into());
        ui.set_custom_end(s.color_custom.1.as_str().into());
        ui.set_custom_start_color(color(&s.color_custom.0));
        ui.set_custom_end_color(color(&s.color_custom.1));
        ui.set_glass(s.glass);
        ui.set_glass_tint_value(s.glass_tint as f32);
        ui.set_glass_tint_text(format!("{}%", (s.glass_tint * 100.0).round()).into());
        ui.set_opacity_value(s.opacity as f32);
        ui.set_opacity_text(format!("{}%", (s.opacity * 100.0).round()).into());
        ui.set_theme_options(options(vec![t(lang, "set.theme.dark").into(), t(lang, "set.theme.light").into()]));
        ui.set_theme_index((s.theme == Theme::Light) as i32);

        // Behavior
        ui.set_language_index((lang == Language::Id) as i32);
        ui.set_animations(s.animations);
        ui.set_hud(s.hud_enabled);
        ui.set_mascot(s.mascot_enabled);
        // The switch shows the Run entry itself: that is what decides whether Keby starts.
        ui.set_startup(deps().is_some_and(|d| (d.startup_is_on)()));

        // Shortcuts
        ui.set_shortcut_keys(options(recorder::keys(&s.shortcut)));
        ui.set_shortcut_preview(self.preview.borrow().as_str().into());
        ui.set_shortcut_problem(self.problem.borrow().as_str().into());
        ui.set_quick_keys(options(recorder::keys(&s.quick_paste_shortcut)));
        ui.set_quick_preview(self.quick_preview.borrow().as_str().into());
        ui.set_quick_problem(self.quick_problem.borrow().as_str().into());

        // Music
        ui.set_music_on(s.music_enabled);
        ui.set_follow_music(s.color_follow_music);
        let mut detected = Default::default();
        Island::with(|i| detected = i.detected());
        ui.set_detected_hint(detected.0.into());
        ui.set_detected_value(detected.1.into());

        // Lyrics
        ui.set_lyrics_on(s.lyrics_enabled);

        // Weather
        let mut w_view = WeatherSettingsView::default();
        Island::with(|i| {
            let q = self.weather_query.borrow();
            let res = self.weather_results.borrow();
            let err = self.weather_search_error.borrow();
            w_view = i.weather_settings_view(&q, res.as_deref(), err.as_deref());
        });
        ui.set_weather(w_view);

        // Clipboard
        ui.set_clip_enabled(s.clipboard_enabled);
        ui.set_clip_images(s.clipboard_images);
        ui.set_clip_max_value(s.clipboard_max_items as f32);
        ui.set_clip_max_text(tv(lang, "set.items", &[("n", &s.clipboard_max_items.to_string())]).into());
        ui.set_clip_cleared(self.clip_cleared.get());
        ui.set_clip_clear_armed(self.clip_clear_armed.get());

        // Claude
        let mut claude_status = (false, String::new());
        Island::with(|i| claude_status = i.claude_status());
        ui.set_claude_hooks_installed(claude_status.0);
        ui.set_claude_error(claude_status.1.into());

        // Notifications
        let mut n_view = NotifySettingsView::default();
        Island::with(|i| n_view = i.notify_settings_view());
        ui.set_notify(n_view);

        // Convert
        let mut c_view = ConvertSettingsView::default();
        Island::with(|i| c_view = i.convert_settings_view());
        ui.set_convert(c_view);

        // About
        ui.set_version(env!("CARGO_PKG_VERSION").into());
        let mut u_view = UpdaterView::default();
        Island::with(|i| u_view = i.updater_view());
        ui.set_updater(u_view);
        ui.set_reset_armed(self.reset_armed.get());
        ui.set_reset_label(t(lang, if self.reset_armed.get() { "set.resetConfirm" } else { "set.reset" }).into());

        // The preview: the island as it is now, at its real size.
        let mode = if self.engaged.get() { IslandMode::Expanded } else { IslandMode::Compact };
        let mut stage = None;
        Island::with(|i| stage = Some(i.stage(mode)));
        let Some(stage) = stage else { return };
        ui.set_stage_height((stage.style.height + stage.style.top + 52.0).max(150.0));
        ui.set_stage(stage.style);
        ui.set_stage_music(stage.music);
        ui.set_stage_weather(stage.weather);
        ui.set_stage_weather_badge(stage.weather_badge);
        ui.set_stage_clipboard(stage.clipboard);
        ui.set_stage_tabs(stage.tabs);
        ui.set_stage_settings_label(stage.settings_label);
        let now = clock::now();
        ui.set_stage_date(clock::date(lang, now).into());
        ui.set_stage_time(clock::time(lang, now).into());
    }

    fn strings(&self, lang: Language) {
        let tr = self.ui.global::<Tr>();
        tr.set_window_title("Keby Island Settings".into());
        tr.set_search(t(lang, "set.search").into());
        tr.set_auto_hide(t(lang, "set.autoHide").into());
        tr.set_auto_hide_hint(t(lang, "set.autoHideHint").into());
        tr.set_shape(t(lang, "set.shape").into());
        tr.set_size(t(lang, "set.size").into());
        tr.set_size_hint(t(lang, "set.sizeHint").into());
        tr.set_style(t(lang, "set.style").into());
        tr.set_style_hint(t(lang, "set.styleHint").into());
        tr.set_radius(t(lang, "set.radius").into());
        tr.set_position(t(lang, "set.position").into());
        tr.set_monitor(t(lang, "set.monitor").into());
        tr.set_monitor_hint(t(lang, "set.monitorHint").into());
        tr.set_offset(t(lang, "set.offset").into());
        tr.set_color(t(lang, "set.color").into());
        tr.set_presets(t(lang, "set.presets").into());
        tr.set_custom_colors(t(lang, "set.customColors").into());
        tr.set_custom_colors_hint(t(lang, "set.customColorsHint").into());
        tr.set_custom_start(t(lang, "set.customStart").into());
        tr.set_custom_end(t(lang, "set.customEnd").into());
        tr.set_look(t(lang, "set.look").into());
        tr.set_opacity(t(lang, "set.opacity").into());
        tr.set_island_color(t(lang, "set.islandColor").into());
        tr.set_stage_compact(t(lang, "stage.compact").into());
        tr.set_stage_expanded(t(lang, "stage.expanded").into());
        tr.set_language(t(lang, "set.language").into());
        tr.set_language_hint(t(lang, "set.languageHint").into());
        tr.set_motion(t(lang, "set.motion").into());
        tr.set_animations(t(lang, "set.animations").into());
        tr.set_animations_hint(t(lang, "set.animationsHint").into());
        tr.set_indicators(t(lang, "set.indicators").into());
        tr.set_hud(t(lang, "set.hud").into());
        tr.set_hud_hint(t(lang, "set.hudHint").into());
        tr.set_mascot(t(lang, "set.mascot").into());
        tr.set_mascot_hint(t(lang, "set.mascotHint").into());
        tr.set_startup(t(lang, "set.startup").into());
        tr.set_start_with_windows(t(lang, "set.startWithWindows").into());
        tr.set_start_with_windows_hint(t(lang, "set.startWithWindowsHint").into());
        tr.set_global_group(t(lang, "set.global").into());
        tr.set_toggle_shortcut(t(lang, "set.toggleShortcut").into());
        tr.set_toggle_shortcut_hint(t(lang, "set.toggleShortcutHint").into());
        tr.set_glass(t(lang, "set.glass").into());
        tr.set_glass_hint(t(lang, "set.glassHint").into());
        tr.set_glass_tint(t(lang, "set.glassTint").into());
        tr.set_your_data(t(lang, "set.yourData").into());
        tr.set_your_data_hint(t(lang, "set.yourDataHint").into());
        tr.set_reset_all(t(lang, "set.resetAll").into());
        tr.set_reset_hint(t(lang, "set.resetHint").into());
        tr.set_rec_press(t(lang, "rec.press").into());
        tr.set_rec_off(t(lang, "rec.off").into());
        tr.set_music_show(t(lang, "set.showNowPlaying").into());
        tr.set_music_show_hint(t(lang, "set.showNowPlayingHint").into());
        tr.set_how_it_works(t(lang, "set.howItWorks").into());
        tr.set_media_source(t(lang, "set.mediaSource").into());
        tr.set_media_source_hint(t(lang, "set.mediaSourceHint").into());
        tr.set_detected(t(lang, "set.detected").into());
        tr.set_follow_music(t(lang, "set.followMusic").into());
        tr.set_follow_music_hint(t(lang, "set.followMusicHint").into());
        tr.set_lyrics(t(lang, "set.lyrics").into());
        tr.set_lyrics_hint(t(lang, "set.lyricsHint").into());
        tr.set_lyrics_source(t(lang, "set.lyricsSource").into());
        tr.set_lyrics_source_hint(t(lang, "set.lyricsSourceHint").into());
        tr.set_lyrics_folder(t(lang, "set.lyricsFolder").into());
        tr.set_lyrics_folder_hint(t(lang, "set.lyricsFolderHint").into());
        tr.set_open_folder(t(lang, "set.openFolder").into());
        tr.set_show_weather(t(lang, "set.showWeather").into());
        tr.set_show_weather_hint(t(lang, "set.showWeatherHint").into());
        tr.set_location(t(lang, "set.location").into());
        tr.set_auto_location(t(lang, "set.autoLocation").into());
        tr.set_auto_location_hint(t(lang, "set.autoLocationHint").into());
        tr.set_open_windows_settings(t(lang, "set.openWindowsSettings").into());
        tr.set_locating(t(lang, "set.locating").into());
        tr.set_city(t(lang, "set.city").into());
        tr.set_search_city(t(lang, "set.searchCity").into());
        tr.set_units(t(lang, "set.units").into());
        tr.set_temperature(t(lang, "set.temperature").into());
        tr.set_last_update(t(lang, "set.lastUpdate").into());
        tr.set_sources(t(lang, "set.sources").into());
        tr.set_sources_hint(t(lang, "set.sourcesHint").into());
        tr.set_clip_history(t(lang, "set.clipHistory").into());
        tr.set_clip_history_hint(t(lang, "set.clipHistoryHint").into());
        tr.set_clip_images(t(lang, "set.clipImages").into());
        tr.set_clip_images_hint(t(lang, "set.clipImagesHint").into());
        tr.set_clip_keep(t(lang, "set.keep").into());
        tr.set_clip_privacy(t(lang, "set.privacy").into());
        tr.set_clip_private(t(lang, "set.private").into());
        tr.set_clip_private_hint(t(lang, "set.privateHint").into());
        tr.set_clip_clear_history(t(lang, "set.clearHistory").into());
        tr.set_clip_clear_hint(t(lang, "set.clearHint").into());
        tr.set_clip_cleared(t(lang, "set.cleared").into());
        tr.set_clip_clear_btn(t(lang, "set.clear").into());
        tr.set_clip_clear_all(t(lang, "set.clearAll").into());
        tr.set_clip_click_again(t(lang, "set.clickAgain").into());
        tr.set_quick_paste(t(lang, "set.quickPaste").into());
        tr.set_quick_paste_hint(t(lang, "set.quickPasteHint").into());
        tr.set_claude_hooks(t(lang, "set.claudeHooks").into());
        tr.set_claude_hooks_hint(t(lang, "set.claudeHooksHint").into());
        tr.set_claude_how(t(lang, "set.claudeHow").into());
        tr.set_claude_how_hint(t(lang, "set.claudeHowHint").into());
    }
}

/// "Centre", "30% left" or "30% right".
fn offset_text(lang: Language, v: f64) -> String {
    if v.abs() < 0.005 {
        t(lang, "set.offsetCenter").to_string()
    } else {
        let key = if v < 0.0 { "set.offsetLeft" } else { "set.offsetRight" };
        tv(lang, key, &[("n", &((v.abs() * 100.0).round() as i32).to_string())])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Language::{En, Id};
    use slint::Model;
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    };

    /// The fake startup entry and shortcut below are shared, so the tests that use them take turns.
    static LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn offset_reads_as_a_side_and_a_percentage() {
        assert_eq!(offset_text(En, 0.0), "Centre");
        assert_eq!(offset_text(En, -0.3), "30% left");
        assert_eq!(offset_text(Id, 0.5), "50% ke kanan");
    }

    #[test]
    fn only_complete_hex_colours_are_taken() {
        assert!(is_hex("#7c3aed") && is_hex("#ABCDEF"));
        assert!(!is_hex("#7c3a") && !is_hex("7c3aed") && !is_hex("#7c3aeg") && !is_hex("#7c3aedd"));
    }

    #[test]
    fn every_preset_has_a_name_in_both_languages() {
        for (_, id) in PRESETS {
            for lang in [En, Id] {
                assert_ne!(t(lang, &format!("preset.{id}")), "?", "{id}");
            }
        }
        assert_eq!(SCALES.len(), 5);
    }

    #[test]
    fn every_page_has_titles_icons_and_a_group_in_both_languages() {
        for p in &PANES {
            for lang in [En, Id] {
                assert_ne!(t(lang, p.title), "?", "{}", p.title);
                assert_ne!(t(lang, p.group), "?", "{}", p.group);
            }
            assert!(!p.icon.is_empty() && !p.keywords.is_empty());
        }
        assert_eq!(PANES.iter().map(|p| p.id).collect::<Vec<_>>(), [0, 1, 2, 4, 5, 6, 7, 8, 9, 10, 3]);
    }

    // The three things that touch Windows, replaced for the tests.
    static STARTUP: AtomicBool = AtomicBool::new(false);
    static TAKEN: AtomicBool = AtomicBool::new(false);
    fn startup_is_on() -> bool {
        STARTUP.load(Ordering::SeqCst)
    }
    fn set_startup(on: bool) -> Result<(), String> {
        STARTUP.store(on, Ordering::SeqCst);
        Ok(())
    }
    fn set_shortcut(accel: &str) -> Result<(), String> {
        if TAKEN.load(Ordering::SeqCst) { Err(accel.to_string()) } else { Ok(()) }
    }

    /// A window system of plain software windows, the island and a Settings window on in-memory data.
    fn start() -> (Arc<Db>, SharedPlacement) {
        use slint::platform::{
            software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
            Platform, WindowAdapter,
        };
        struct Plain;
        impl Platform for Plain {
            fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
                Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
            }
        }
        slint::platform::set_platform(Box::new(Plain)).unwrap();
        let island = crate::IslandWindow::new().unwrap();
        let db = Arc::new(crate::db::memory());
        Island::install(&island, Settings::default(), Some(db.clone()));
        // Kept alive for the whole test: the island holds only a weak handle.
        std::mem::forget(island);
        let placement: SharedPlacement = Default::default();
        init_with(Deps { db: Some(db.clone()), placement: placement.clone(), startup_is_on, set_startup, set_shortcut, set_quick_shortcut: set_shortcut });
        open();
        (db, placement)
    }

    #[test]
    fn a_change_applies_to_the_island_at_once_and_is_saved_after_the_delay() {
        let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (db, placement) = start();

        // What the controls do when the user uses them.
        with(|w| {
            w.ui.invoke_preset_picked(11);
            w.ui.invoke_theme_picked(1);
            w.ui.invoke_offset_changed(0.5);
            w.ui.invoke_scale_picked(3);
            w.ui.invoke_style_picked(1);
            w.ui.invoke_radius_changed(33.0);
            w.ui.invoke_glass_toggled(true);
            w.ui.invoke_glass_tint_changed(0.8);
            w.ui.invoke_custom_edited(0, "#12".into()); // half-typed: ignored
            w.ui.invoke_custom_edited(1, "#ABCDEF".into());
        });
        let now = current().unwrap();
        assert_eq!((now.color_preset, now.theme, now.scale, now.notch_style), (ColorPreset::Mint, Theme::Light, Scale::S130, NotchStyle::Floating));
        assert_eq!((now.position_offset, now.radius, now.glass, now.glass_tint), (0.5, 33.0, true, 0.8));
        assert_eq!(now.color_custom, (Settings::default().color_custom.0, "#abcdef".to_string()));
        // The watcher thread is told where to sit.
        let p = placement.read().unwrap().clone();
        assert_eq!((p.monitor.as_str(), p.offset, p.scale), ("", 0.5, Some(1.3)));

        // Written after the delay (or at exit), not on every change.
        assert_eq!(settings::load(&db), Settings::default());
        flush();
        assert_eq!(settings::load(&db), now);
        // The preview and controls follow the island's settings.
        with(|w| {
            assert_eq!(w.ui.get_theme_index(), 1);
            assert!(w.ui.get_stage().floating && w.ui.get_stage().glass);
            assert_eq!(w.ui.get_radius_text(), "33 px");
            assert_eq!(w.ui.get_glass_tint_text(), "80%");
        });
    }

    #[test]
    fn language_pages_search_and_the_startup_switch() {
        let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (_db, _) = start();
        with(|w| {
            assert_eq!(w.ui.get_pane_title(), "Appearance");
            // The sidebar: Island has three pages, Features five (Music, Lyrics, Weather, Clipboard, Claude), Keby one.
            assert_eq!(w.ui.get_nav().iter().map(|g| g.items.row_count()).collect::<Vec<_>>(), [3, 7, 1]);
            w.ui.invoke_nav_picked(1);
            assert_eq!((w.ui.get_pane(), w.ui.get_pane_title().as_str()), (1, "Behavior"));
            w.ui.invoke_language_picked(1);
            assert_eq!(w.ui.get_pane_title(), "Perilaku");
            assert_eq!(w.ui.global::<Tr>().get_animations(), "Animasi");
            w.ui.invoke_animations_toggled(false);
            w.ui.invoke_hud_toggled(false);
            w.ui.invoke_mascot_toggled(false);
            // Search in either language narrows the sidebar.
            w.ui.invoke_search_edited("hotkey".into());
            assert_eq!(w.ui.get_nav().iter().map(|g| g.items.row_count()).sum::<usize>(), 1);
            w.ui.invoke_search_edited("zzz".into());
            assert_eq!(w.ui.get_nav().row_count(), 0);
            assert!(w.ui.get_no_match().contains("zzz"));
            w.ui.invoke_search_edited("".into());
            // The switch drives the startup entry, and the setting follows it.
            w.ui.invoke_startup_toggled(true);
            assert!(STARTUP.load(Ordering::SeqCst) && w.ui.get_startup());
        });
        let s = current().unwrap();
        assert_eq!((s.language, s.animations, s.hud_enabled, s.mascot_enabled, s.launch_at_startup), (Id, false, false, false, true));
        STARTUP.store(false, Ordering::SeqCst);
    }

    #[test]
    fn the_music_page_switches_the_feature_and_follows_what_plays() {
        use crate::media::{CoverUpdate, NowPlaying};
        let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (_db, _) = start();
        with(|w| {
            w.ui.invoke_nav_picked(4);
            assert_eq!(w.ui.get_pane_title(), "Music");
            assert_eq!((w.ui.get_detected_value().as_str(), w.ui.get_detected_hint().as_str()), ("None", "Looking for a player…"));
            assert_eq!(w.ui.get_stage_music().state, "looking");
        });
        // The poller reports a song: the row and the preview follow.
        let song = NowPlaying {
            app: "Spotify".into(),
            title: "Netes".into(),
            artist: "Hindia".into(),
            album: String::new(),
            playing: true,
            can_play_pause: true,
            can_next: true,
            can_previous: true,
            position_ms: 0,
            duration_ms: 180_000,
            position_at: crate::media::now_ms(),
            track_key: "k".into(),
        };
        Island::with(|i| i.media_changed(Some(song), CoverUpdate::None));
        with(|w| {
            assert_eq!((w.ui.get_detected_value().as_str(), w.ui.get_detected_hint().as_str()), ("Spotify · Playing", "Netes — Hindia"));
            let m = w.ui.get_stage_music();
            assert_eq!((m.state.as_str(), m.title.as_str(), m.can_prev), ("playing", "Netes", true));
            assert!(w.ui.get_stage().playing);
            // The follow switch and the feature switch go to the settings.
            w.ui.invoke_follow_music_toggled(false);
            w.ui.invoke_music_toggled(false);
            assert_eq!(w.ui.get_stage_music().state, "off");
            assert!(!w.ui.get_stage().playing, "the feature is off: the pill is idle again");
            assert!(!w.ui.get_music_on() && !w.ui.get_follow_music());
        });
        let s = current().unwrap();
        assert_eq!((s.music_enabled, s.color_follow_music), (false, false));
    }

    #[test]
    fn the_lyrics_page_toggles_lyrics_enabled() {
        let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (_db, _) = start();
        with(|w| {
            w.ui.invoke_nav_picked(5);
            assert_eq!(w.ui.get_pane_title(), "Lyrics");
            assert!(!w.ui.get_lyrics_on());
            w.ui.invoke_lyrics_toggled(true);
            assert!(w.ui.get_lyrics_on());
        });
        assert!(current().unwrap().lyrics_enabled);
    }

    #[test]
    fn the_weather_page_switches_options_and_picks_a_city() {
        let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (_db, _) = start();
        with(|w| {
            w.ui.invoke_nav_picked(6);
            assert_eq!(w.ui.get_pane_title(), "Weather");
            w.ui.invoke_weather_unit_picked(1);
            w.ui.invoke_weather_auto_location_toggled(false);
            let gen = w.weather_search_gen.get();
            let place = Place { name: "Bandung".into(), region: "West Java, Indonesia".into(), lat: -6.92, lon: 107.61 };
            weather_search_loaded(gen, Ok(vec![place]));
            assert_eq!(w.ui.get_weather().search_results.row_count(), 1);
            w.ui.invoke_weather_city_picked(0);
            w.ui.invoke_weather_enabled_toggled(false);
        });
        let s = current().unwrap();
        assert_eq!(s.weather_unit, TempUnit::F);
        assert!(!s.weather_auto_location && !s.weather_enabled);
        assert_eq!(s.weather_place.as_ref().map(|p| p.name.as_str()), Some("Bandung"));
    }

    #[test]
    fn the_clipboard_page_updates_options_and_clears_history() {
        let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (db, _) = start();
        clipboard::record(&db, clipboard::Kind::Text, "keep me", "h-keep", None).unwrap();
        let id_keep = clipboard::list(&db, "").unwrap()[0].id;
        clipboard::set_pinned(&db, id_keep, true).unwrap();
        clipboard::record(&db, clipboard::Kind::Text, "drop me", "h-drop", None).unwrap();

        with(|w| {
            w.ui.invoke_nav_picked(7);
            assert_eq!(w.ui.get_pane_title(), "Clipboard");
            w.ui.invoke_clip_enabled_toggled(false);
            w.ui.invoke_clip_images_toggled(false);
            w.ui.invoke_clip_max_changed(120.0);
            assert_eq!(w.ui.get_clip_max_text(), "120 items");

            w.ui.invoke_clip_clear(false);
            assert_eq!(clipboard::list(&db, "").unwrap().len(), 1);

            w.ui.invoke_clip_clear(true);
            assert!(w.ui.get_clip_clear_armed());
            assert_eq!(clipboard::list(&db, "").unwrap().len(), 1);
            w.ui.invoke_clip_clear(true);
            assert!(!w.ui.get_clip_clear_armed());
            assert!(clipboard::list(&db, "").unwrap().is_empty());

            assert!(w.ui.invoke_quick_shortcut_key("b".into(), true, true, false, false));
        });
        let s = current().unwrap();
        assert!(!s.clipboard_enabled && !s.clipboard_images);
        assert_eq!(s.clipboard_max_items, 120);
        assert_eq!(s.quick_paste_shortcut, "Ctrl+Alt+B");
    }

    #[test]
    fn the_shortcut_recorder_sets_turns_off_and_reports_a_taken_key() {
        let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (_db, _) = start();
        TAKEN.store(false, Ordering::SeqCst);
        with(|w| {
            // Modifiers alone wait; a bare letter is refused; Ctrl+Alt+J is taken.
            assert!(!w.ui.invoke_shortcut_key("\u{11}".into(), true, false, false, false));
            assert_eq!(w.ui.get_shortcut_preview(), "Ctrl");
            assert!(!w.ui.invoke_shortcut_key("j".into(), false, false, false, false));
            assert_eq!(w.ui.get_shortcut_problem(), "Add Ctrl, Alt or Win so it doesn't block normal typing.");
            assert!(w.ui.invoke_shortcut_key("j".into(), true, true, false, false));
            assert_eq!(current().unwrap().shortcut, "Ctrl+Alt+J");
            assert_eq!(w.ui.get_shortcut_keys().iter().map(|k| k.to_string()).collect::<Vec<_>>(), ["Ctrl", "Alt", "J"]);
            TAKEN.store(true, Ordering::SeqCst);
            assert!(w.ui.invoke_shortcut_key("k".into(), true, true, false, false));
            assert_eq!(current().unwrap().shortcut, "Ctrl+Alt+J", "a taken key changes nothing");
            assert_eq!(w.ui.get_shortcut_problem(), "Couldn't register Ctrl+Alt+K, another app may be using it");
            TAKEN.store(false, Ordering::SeqCst);
            // Backspace turns it off; Escape leaves it.
            assert!(w.ui.invoke_shortcut_key("\u{1b}".into(), false, false, false, false));
            assert_eq!(current().unwrap().shortcut, "Ctrl+Alt+J");
            assert!(w.ui.invoke_shortcut_key("\u{8}".into(), false, false, false, false));
            assert_eq!(current().unwrap().shortcut, "");
            assert!(w.ui.get_shortcut_keys().row_count() == 0);
        });
    }

    #[test]
    fn reset_needs_a_second_click_and_restores_the_defaults() {
        let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (_db, placement) = start();
        STARTUP.store(true, Ordering::SeqCst);
        with(|w| {
            w.ui.invoke_theme_picked(1);
            w.ui.invoke_scale_picked(4);
            w.ui.invoke_offset_changed(-0.6);
            w.ui.invoke_reset_clicked();
            assert!(w.ui.get_reset_armed());
            assert_eq!(w.ui.get_reset_label(), "Click again to reset");
            assert_eq!(current().unwrap().theme, Theme::Light, "one click changes nothing");
            w.ui.invoke_reset_clicked();
            assert!(!w.ui.get_reset_armed());
        });
        assert_eq!(current().unwrap(), Settings::default());
        let p = placement.read().unwrap().clone();
        assert_eq!((p.offset, p.scale), (0.0, None));
        assert!(!STARTUP.load(Ordering::SeqCst), "the startup entry follows the default (off)");
    }
}
