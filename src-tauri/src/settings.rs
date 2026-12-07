//! User preferences: validated, persisted as one JSON row in SQLite, applied
//! live (island geometry, global shortcut, Windows startup) and broadcast to
//! every window as `settings://changed`.

use std::{str::FromStr, sync::RwLock};

use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_autostart::ManagerExt as _;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};

use crate::{
    db::Db,
    error::{AppError, AppResult},
    island::{self, Layout, Size},
};

pub const EVENT: &str = "settings://changed";
pub const WINDOW: &str = "settings";
const KEY: &str = "app";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    En,
    Id,
}

/// Island gradient when no song colour applies (see src/lib/palette.ts).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ColorPreset {
    Midnight,
    #[default]
    Aurora,
    Sunset,
    Ocean,
    Grape,
    Forest,
    Rose,
    Crimson,
    Ember,
    Gold,
    Olive,
    Mint,
    Lagoon,
    Sky,
    Indigo,
    Violet,
    Neon,
    Candy,
    Mocha,
    Slate,
    /// The user's own pair (`color_custom`).
    Custom,
}

/// Island size: a fixed step, or picked from the monitor's width.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Scale {
    #[default]
    #[serde(rename = "auto")]
    Auto,
    #[serde(rename = "100")]
    S100,
    #[serde(rename = "115")]
    S115,
    #[serde(rename = "130")]
    S130,
    #[serde(rename = "150")]
    S150,
}

impl Scale {
    /// None = auto (resolved per monitor, see `island::auto_scale`).
    pub fn factor(self) -> Option<f64> {
        match self {
            Scale::Auto => None,
            Scale::S100 => Some(1.0),
            Scale::S115 => Some(1.15),
            Scale::S130 => Some(1.3),
            Scale::S150 => Some(1.5),
        }
    }
}

/// Which look the island and Settings use. V2 is the main one; V1 stays selectable.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UiVersion {
    V1,
    #[default]
    V2,
}

/// Notch: flush with the top edge, with "ears". Floating: a detached pill below it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NotchStyle {
    #[default]
    Notch,
    Floating,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TempUnit {
    #[default]
    C,
    F,
}

/// A weather location: a searched city, or the named automatic position.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub name: String,
    /// "West Java, Indonesia"
    #[serde(default)]
    pub region: String,
    pub lat: f64,
    pub lon: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub scale: Scale,
    pub notch_style: NotchStyle,
    /// Liquid-glass look: see-through fill with light edges instead of a solid gradient.
    pub glass: bool,
    /// How strongly the glass is tinted with the island colour, 0..1.
    pub glass_tint: f64,
    /// Bottom corner radius of the expanded/drop island (compact is always a full pill).
    pub radius: f64,
    pub opacity: f64,
    pub theme: Theme,
    pub animations: bool,
    /// Global shortcut that toggles the island, e.g. "Ctrl+Alt+K". Empty = off.
    pub shortcut: String,
    /// Global shortcut that opens the clipboard for pasting with 1-9. Empty = off.
    pub quick_paste_shortcut: String,
    pub launch_at_startup: bool,
    /// Record clipboard history (local only).
    pub clipboard_enabled: bool,
    pub clipboard_images: bool,
    /// Unpinned items kept; older ones are deleted.
    pub clipboard_max_items: u32,
    /// Show now playing from Windows' media session.
    pub music_enabled: bool,
    pub weather_enabled: bool,
    pub weather_unit: TempUnit,
    /// Use Windows' location service; otherwise `weather_place`.
    pub weather_auto_location: bool,
    pub weather_place: Option<Place>,
    /// UI language for every window and the tray menu.
    pub language: Language,
    /// Caps Lock / volume / brightness indicators in the notch.
    pub hud_enabled: bool,
    /// Keby, the mascot, wanders in the idle notch.
    pub mascot_enabled: bool,
    /// While a song plays, colour the island from its cover.
    pub color_follow_music: bool,
    pub color_preset: ColorPreset,
    /// Gradient stops for `ColorPreset::Custom`, "#rrggbb".
    pub color_custom: (String, String),
    /// Lyrics from local .lrc files + LRCLIB. Off until the user opts in.
    pub lyrics_enabled: bool,
    /// Monitor the island sits on, by name; empty = primary.
    pub monitor: String,
    /// Horizontal position: -1 far left, 0 centre, 1 far right.
    pub position_offset: f64,
    /// Files dropped on the notch are converted to `convert_target` instead of shelved as-is.
    pub convert_enabled: bool,
    pub convert_target: crate::convert::Target,
    /// Other apps' Windows notifications in the notch (needs the sparse package).
    pub notify_enabled: bool,
    /// Show only "New notification from X", not the text.
    pub notify_hide_body: bool,
    /// Apps whose notifications are ignored (display names).
    pub notify_muted_apps: Vec<String>,
    pub ui_version: UiVersion,
    /// Auto-hide: at rest the island shrinks to a thin tab at the screen edge and opens on hover.
    pub auto_hide: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            scale: Scale::Auto,
            notch_style: NotchStyle::Notch,
            glass: false,
            glass_tint: 0.35,
            radius: 24.0,
            opacity: 1.0,
            theme: Theme::Dark,
            animations: true,
            shortcut: "Ctrl+Alt+K".into(),
            quick_paste_shortcut: "Ctrl+Alt+V".into(),
            launch_at_startup: false,
            clipboard_enabled: true,
            clipboard_images: true,
            clipboard_max_items: 200,
            music_enabled: true,
            weather_enabled: true,
            weather_unit: TempUnit::C,
            weather_auto_location: true,
            weather_place: None,
            language: Language::En,
            hud_enabled: true,
            mascot_enabled: true,
            color_follow_music: true,
            color_preset: ColorPreset::Aurora,
            color_custom: ("#7c3aed".into(), "#0ea5e9".into()),
            lyrics_enabled: false,
            monitor: String::new(),
            position_offset: 0.0,
            convert_enabled: false,
            convert_target: crate::convert::Target::Jpg,
            notify_enabled: true,
            notify_hide_body: false,
            notify_muted_apps: Vec::new(),
            ui_version: UiVersion::V2,
            auto_hide: false,
        }
    }
}

/// Allowed ranges, shared with the frontend via `get_settings_limits`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Limits {
    glass_tint: (f64, f64),
    radius: (f64, f64),
    opacity: (f64, f64),
    clipboard_max_items: (u32, u32),
}

const LIMITS: Limits = Limits {
    glass_tint: (0.0, 1.0),
    radius: (8.0, 40.0),
    opacity: (0.4, 1.0),
    clipboard_max_items: (20, 1000),
};

/// Island sizes at 100%.
const COMPACT: Size = Size { width: 280.0, height: 44.0 };
/// The tab left at the screen edge while auto-hidden; also its hover area.
const HIDDEN: Size = Size { width: 140.0, height: 8.0 };
const EXPANDED: Size = Size { width: 460.0, height: 266.0 };
/// Extra width of the expanded panel while the full lyrics are open beside the player.
const LYRICS: f64 = 280.0;
/// The expanded panel on the Calendar tab: a month and a day's tasks need the room.
const CALENDAR: Size = Size { width: 620.0, height: 416.0 };
const MAX_FACTOR: f64 = 1.5;
/// Largest island any valid settings can produce (widest: lyrics open; tallest: calendar);
/// the island window is this big.
pub const MAX_ISLAND: (f64, f64) = ((EXPANDED.width + LYRICS) * MAX_FACTOR, CALENDAR.height * MAX_FACTOR);

impl Settings {
    /// Clamp numbers into range (sliders can't produce invalid values, but a
    /// hand-edited DB row can) and reject an unparseable shortcut.
    pub fn validated(mut self) -> AppResult<Self> {
        let c = |v: f64, (lo, hi): (f64, f64)| if v.is_finite() { v.clamp(lo, hi) } else { lo };
        self.glass_tint = c(self.glass_tint, LIMITS.glass_tint);
        self.radius = c(self.radius, LIMITS.radius);
        self.opacity = c(self.opacity, LIMITS.opacity);
        self.position_offset = if self.position_offset.is_finite() { self.position_offset.clamp(-1.0, 1.0) } else { 0.0 };
        let hex = |c: &str, fallback: &str| {
            let ok = c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|x| x.is_ascii_hexdigit());
            if ok { c.to_ascii_lowercase() } else { fallback.into() }
        };
        let d = Settings::default().color_custom;
        self.color_custom = (hex(&self.color_custom.0, &d.0), hex(&self.color_custom.1, &d.1));
        self.monitor = self.monitor.trim().chars().take(260).collect();
        self.notify_muted_apps = std::mem::take(&mut self.notify_muted_apps)
            .into_iter()
            .map(|a| a.trim().chars().take(120).collect::<String>())
            .filter(|a| !a.is_empty())
            .take(100)
            .collect();
        self.clipboard_max_items = self.clipboard_max_items.clamp(LIMITS.clipboard_max_items.0, LIMITS.clipboard_max_items.1);
        self.weather_place = self.weather_place.take().filter(|p| {
            p.lat.is_finite() && p.lon.is_finite() && p.lat.abs() <= 90.0 && p.lon.abs() <= 180.0 && !p.name.trim().is_empty()
        });
        if let Some(p) = &mut self.weather_place {
            p.name = p.name.trim().chars().take(120).collect();
            p.region = p.region.trim().chars().take(160).collect();
        }
        self.shortcut = self.shortcut.trim().to_string();
        self.quick_paste_shortcut = self.quick_paste_shortcut.trim().to_string();
        for shortcut in [&self.shortcut, &self.quick_paste_shortcut] {
            if !shortcut.is_empty() {
                Shortcut::from_str(shortcut).map_err(|e| AppError::Invalid(format!("shortcut \"{shortcut}\": {e}")))?;
            }
        }
        Ok(self)
    }

    pub fn placement(&self) -> island::Placement {
        island::Placement { monitor: self.monitor.clone(), offset: self.position_offset }
    }

    /// Geometry at `factor` (1.0 = 100%).
    pub fn layout(&self, factor: f64) -> Layout {
        let k = factor.clamp(1.0, MAX_FACTOR);
        let scaled = |s: Size| Size { width: (s.width * k).round(), height: (s.height * k).round() };
        let (compact, expanded) = (scaled(COMPACT), scaled(EXPANDED));
        Layout {
            ear: island::EAR,
            lyrics: (LYRICS * k).round(),
            top: if self.notch_style == NotchStyle::Floating { island::FLOAT_TOP } else { 0.0 },
            compact,
            expanded,
            calendar: scaled(CALENDAR),
            hidden: scaled(HIDDEN),
            // The drop target stays a calm mid-size between compact and expanded.
            drop: Size {
                width: (expanded.width * 0.86).max(compact.width),
                height: (expanded.height * 0.55).max(compact.height),
            },
        }
    }

    /// Layout with "auto" resolved against the monitor the island sits on.
    pub fn resolved_layout(&self, app: &AppHandle) -> Layout {
        let factor = self.scale.factor().unwrap_or_else(|| island::window(app).ok().map_or(1.0, |w| island::auto_scale(&w)));
        self.layout(factor)
    }
}

pub struct SettingsState(pub RwLock<Settings>);

impl SettingsState {
    pub fn get(&self) -> Settings {
        self.0.read().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

pub fn load(db: &Db) -> Settings {
    let row: Option<String> = db
        .conn()
        .query_row("SELECT value FROM settings WHERE key = ?1", [KEY], |r| r.get(0))
        .optional()
        .unwrap_or_else(|e| {
            log::warn!("settings read failed, using defaults: {e}");
            None
        });
    row.and_then(|json| match serde_json::from_str::<Settings>(&json) {
        Ok(s) => Some(s),
        Err(e) => {
            log::warn!("settings row unreadable, using defaults: {e}");
            None
        }
    })
    .and_then(|s| s.validated().ok())
    .unwrap_or_default()
}

fn save(db: &Db, s: &Settings) -> AppResult<()> {
    let json = serde_json::to_string(s).map_err(|e| AppError::Invalid(e.to_string()))?;
    db.conn().execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [KEY, &json],
    )?;
    Ok(())
}

fn register_shortcuts(app: &AppHandle, shortcuts: [&str; 2]) -> AppResult<()> {
    let gs = app.global_shortcut();
    gs.unregister_all().map_err(|e| AppError::Invalid(e.to_string()))?;
    for shortcut in shortcuts {
        if !shortcut.is_empty() {
            gs.register(shortcut).map_err(|e| {
                AppError::Invalid(format!(
                    "{} ({e})",
                    crate::error::tr(
                        &format!("Couldn't register {shortcut}, another app may be using it"),
                        &format!("{shortcut} nggak bisa dipakai, mungkin sudah dipakai app lain"),
                    )
                ))
            })?;
        }
    }
    Ok(())
}

fn sync_autostart(app: &AppHandle, enabled: bool) -> AppResult<()> {
    let al = app.autolaunch();
    let map = |e: tauri_plugin_autostart::Error| AppError::Invalid(format!("{}: {e}", crate::error::tr("Startup setting", "Pengaturan startup")));
    if al.is_enabled().map_err(map)? != enabled {
        if enabled { al.enable() } else { al.disable() }.map_err(map)?;
    }
    Ok(())
}

/// Apply side effects that differ from `prev` (all of them when `prev` is None).
/// The shortcut goes first: it is the step most likely to fail (taken by another app).
pub fn apply(app: &AppHandle, s: &Settings, prev: Option<&Settings>) -> AppResult<()> {
    if prev.is_none_or(|p| p.shortcut != s.shortcut || p.quick_paste_shortcut != s.quick_paste_shortcut) {
        match register_shortcuts(app, [&s.shortcut, &s.quick_paste_shortcut]) {
            // At startup a taken shortcut must not cancel the rest of the settings below.
            Err(e) if prev.is_none() => log::warn!("{e}"),
            r => r?,
        }
    }
    if prev.is_none_or(|p| p.launch_at_startup != s.launch_at_startup) {
        sync_autostart(app, s.launch_at_startup)?;
    }
    // Geometry is pure CSS inside a fixed-size window: no native resize here.
    crate::error::set_indonesian(s.language == Language::Id);
    island::set_placement(s.placement());
    island::set_layout(s.resolved_layout(app));
    island::set_stream_cursor(s.ui_version == UiVersion::V2);
    let spot = |x: &Settings| (x.monitor.clone(), x.position_offset, x.scale, x.notch_style);
    if prev.is_some_and(|p| spot(p) != spot(s)) {
        island::place(&island::window(app)?)?;
    }
    if prev.is_some_and(|p| p.language != s.language) {
        crate::tray::relabel(app, s.language);
    }
    let weather_key = |x: &Settings| (x.weather_enabled, x.weather_auto_location, x.weather_place.clone());
    if prev.is_some_and(|p| weather_key(p) != weather_key(s)) {
        crate::weather::wake(app);
    }
    app.emit(EVENT, s)?;
    Ok(())
}

#[tauri::command]
pub fn get_settings(state: State<SettingsState>) -> Settings {
    state.get()
}

#[tauri::command]
pub fn get_settings_limits() -> &'static Limits {
    &LIMITS
}

#[tauri::command]
pub fn update_settings(app: AppHandle, db: State<Db>, state: State<SettingsState>, settings: Settings) -> AppResult<Settings> {
    let next = settings.validated()?;
    let prev = state.get();
    if let Err(e) = apply(&app, &next, Some(&prev)) {
        // Put back whatever the failed step may have half-changed.
        let _ = apply(&app, &prev, None);
        return Err(e);
    }
    save(&db, &next)?;
    *state.0.write().unwrap_or_else(|e| e.into_inner()) = next.clone();
    Ok(next)
}

#[tauri::command]
pub fn reset_settings(app: AppHandle, db: State<Db>, state: State<SettingsState>) -> AppResult<Settings> {
    update_settings(app, db, state, Settings::default())
}

/// Show the Settings window, creating it on first use.
pub fn open_window(app: &AppHandle) -> AppResult<()> {
    if let Some(w) = app.get_webview_window(WINDOW) {
        let _ = w.unminimize();
        w.show()?;
        w.set_focus()?;
        return Ok(());
    }
    // Same browser args as the island (tauri.conf.json): WebView2 refuses a second
    // webview with different args in the same data folder.
    let args = app.config().app.windows.first().and_then(|w| w.additional_browser_args.clone());
    let builder = WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::App("index.html#settings".into()));
    let builder = match args {
        Some(a) => builder.additional_browser_args(&a),
        None => builder,
    };
    builder
        .title("Keby Island Settings")
        .inner_size(960.0, 680.0)
        .min_inner_size(760.0, 560.0)
        .theme(Some(tauri::Theme::Dark))
        // Mac-style window: the page draws its own traffic lights and drag strip.
        // `shadow` keeps the Windows 11 drop shadow and rounded corners.
        .decorations(false)
        .shadow(true)
        // Mica on Windows 11; the page paints a tinted ground over it (and a solid one where Mica is unavailable).
        .transparent(true)
        .effects(tauri::window::EffectsBuilder::new().effect(tauri::window::Effect::MicaDark).build())
        .center()
        .build()?;
    Ok(())
}

/// Must be async: on Windows, creating a webview inside a *sync* command blocks
/// the main thread WebView2 needs, and the new window stays blank white.
#[tauri::command]
pub async fn open_settings(app: AppHandle) -> AppResult<()> {
    open_window(&app)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validation_clamps_and_rejects_bad_shortcuts() {
        let s = Settings { glass_tint: 9.0, opacity: 0.0, radius: f64::NAN, ..Default::default() }
            .validated()
            .unwrap();
        assert_eq!(s.glass_tint, 1.0);
        let bad = Settings { color_custom: ("red".into(), "#00FF00".into()), ..Default::default() }.validated().unwrap();
        assert_eq!(bad.color_custom, (Settings::default().color_custom.0, "#00ff00".into()));
        assert_eq!(s.opacity, 0.4);
        assert_eq!(s.radius, 8.0);

        assert!(Settings { shortcut: "Banana+".into(), ..Default::default() }.validated().is_err());
        assert!(Settings { shortcut: "  ".into(), ..Default::default() }.validated().is_ok()); // off
        assert!(Settings { quick_paste_shortcut: "Banana+".into(), ..Default::default() }.validated().is_err());
        assert!(Settings { quick_paste_shortcut: "".into(), ..Default::default() }.validated().is_ok()); // off
        assert!(Settings::default().validated().is_ok());
    }

    #[test]
    fn rejects_impossible_weather_places() {
        let bad = Place { name: "X".into(), region: String::new(), lat: 123.0, lon: 0.0 };
        let s = Settings { weather_place: Some(bad), ..Default::default() }.validated().unwrap();
        assert_eq!(s.weather_place, None);
        let ok = Place { name: "  Bandung ".into(), region: "Indonesia".into(), lat: -6.9, lon: 107.6 };
        let s = Settings { weather_place: Some(ok), ..Default::default() }.validated().unwrap();
        assert_eq!(s.weather_place.unwrap().name, "Bandung");
    }

    #[test]
    fn scale_steps_and_floating_offset() {
        let s = Settings::default();
        assert_eq!(s.layout(1.0).compact, COMPACT);
        assert!(s.layout(1.0).hidden.width < COMPACT.width && s.layout(1.0).hidden.height < COMPACT.height);
        let max = s.layout(1.5);
        assert_eq!(max.expanded.width + max.lyrics, MAX_ISLAND.0);
        assert_eq!(max.calendar.height, MAX_ISLAND.1);
        assert_eq!(s.layout(9.0), max); // clamped
        assert_eq!(s.layout(1.0).top, 0.0);
        let f = Settings { notch_style: NotchStyle::Floating, ..Default::default() };
        assert_eq!(f.layout(1.0).top, island::FLOAT_TOP);
        assert_eq!(serde_json::from_str::<Scale>("\"115\"").unwrap().factor(), Some(1.15));
    }

    #[test]
    fn persists_and_tolerates_old_or_partial_rows() {
        let db = crate::db::memory();
        assert_eq!(load(&db), Settings::default()); // empty table
        let custom = Settings { radius: 30.0, theme: Theme::Light, ..Default::default() };
        save(&db, &custom).unwrap();
        assert_eq!(load(&db), custom);
        // A row written by an older version lacks newer fields: defaults fill them.
        db.conn().execute("UPDATE settings SET value = '{\"radius\":12}'", []).unwrap();
        assert_eq!(load(&db).radius, 12.0);
        assert_eq!(load(&db).shortcut, Settings::default().shortcut);
    }
}
