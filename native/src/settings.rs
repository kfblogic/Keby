//! User preferences. Port of src-tauri/src/settings.rs: one JSON row (`settings.app`) in the
//! shared `keby.db`, validated, with the same field names so the Tauri app and this one read
//! each other's row. Every field is kept even when no native feature reads it yet, so saving
//! (feature 5b) never drops a setting the Tauri app wrote.

use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};

use crate::db::Db;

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

/// Island colour when no song colour applies (src/lib/palette.ts).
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
    /// None = auto (resolved per monitor, see `layout::auto_factor`).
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

/// The Tauri app's two looks. Only V2 exists natively, so this is read and written back as is.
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

/// Conversion target for files dropped on the notch (src-tauri/src/convert.rs `Target`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConvertTarget {
    Png,
    #[default]
    Jpg,
    Bmp,
    Tiff,
    Pdf,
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

#[allow(dead_code)] // most fields are read by features that come later
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub scale: Scale,
    pub notch_style: NotchStyle,
    /// Liquid-glass look: see-through fill with light edges instead of a solid colour.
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
    pub clipboard_enabled: bool,
    pub clipboard_images: bool,
    pub clipboard_max_items: u32,
    pub music_enabled: bool,
    pub weather_enabled: bool,
    pub weather_unit: TempUnit,
    pub weather_auto_location: bool,
    pub weather_place: Option<Place>,
    pub language: Language,
    pub hud_enabled: bool,
    pub mascot_enabled: bool,
    pub color_follow_music: bool,
    pub color_preset: ColorPreset,
    /// Colour stops for `ColorPreset::Custom`, "#rrggbb".
    pub color_custom: (String, String),
    pub lyrics_enabled: bool,
    /// Monitor the island sits on, by name; empty = primary.
    pub monitor: String,
    /// Horizontal position: -1 far left, 0 centre, 1 far right.
    pub position_offset: f64,
    pub convert_enabled: bool,
    pub convert_target: ConvertTarget,
    pub notify_enabled: bool,
    pub notify_hide_body: bool,
    pub notify_muted_apps: Vec<String>,
    pub ui_version: UiVersion,
    /// At rest the island shrinks to a thin tab at the screen edge and opens on hover.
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
            convert_target: ConvertTarget::Jpg,
            notify_enabled: true,
            notify_hide_body: false,
            notify_muted_apps: Vec::new(),
            ui_version: UiVersion::V2,
            auto_hide: false,
        }
    }
}

/// Allowed ranges.
const GLASS_TINT: (f64, f64) = (0.0, 1.0);
const RADIUS: (f64, f64) = (8.0, 40.0);
const OPACITY: (f64, f64) = (0.4, 1.0);
const CLIPBOARD_MAX_ITEMS: (u32, u32) = (20, 1000);

impl Settings {
    /// Clamp numbers into range (sliders can't produce invalid values, but a hand-edited row can).
    pub(crate) fn clamped(mut self) -> Self {
        let c = |v: f64, (lo, hi): (f64, f64)| if v.is_finite() { v.clamp(lo, hi) } else { lo };
        self.glass_tint = c(self.glass_tint, GLASS_TINT);
        self.radius = c(self.radius, RADIUS);
        self.opacity = c(self.opacity, OPACITY);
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
        self.clipboard_max_items = self.clipboard_max_items.clamp(CLIPBOARD_MAX_ITEMS.0, CLIPBOARD_MAX_ITEMS.1);
        self.weather_place = self.weather_place.take().filter(|p| {
            p.lat.is_finite() && p.lon.is_finite() && p.lat.abs() <= 90.0 && p.lon.abs() <= 180.0 && !p.name.trim().is_empty()
        });
        if let Some(p) = &mut self.weather_place {
            p.name = p.name.trim().chars().take(120).collect();
            p.region = p.region.trim().chars().take(160).collect();
        }
        self.shortcut = self.shortcut.trim().to_string();
        self.quick_paste_shortcut = self.quick_paste_shortcut.trim().to_string();
        self
    }

    /// `clamped`, and a shortcut that can't be parsed is an error: for values the user is about
    /// to save, not for a row that is already stored.
    #[allow(dead_code)] // 5b checks what the user saves with it
    pub fn validated(self) -> Result<Self, String> {
        let s = self.clamped();
        for shortcut in [&s.shortcut, &s.quick_paste_shortcut] {
            crate::hotkey::parse(shortcut).map_err(|e| format!("shortcut {shortcut:?}: {e}"))?;
        }
        Ok(s)
    }
}

/// The saved settings, or the defaults when the row is missing or unreadable.
pub fn load(db: &Db) -> Settings {
    let row: Option<String> = db
        .conn()
        .query_row("SELECT value FROM settings WHERE key = ?1", [KEY], |r| r.get(0))
        .optional()
        .unwrap_or_else(|e| {
            log::warn!("settings read failed, using defaults: {e}");
            None
        });
    from_row(row.as_deref())
}

/// Store `s` as the one JSON row, the way the Tauri app does (same key and format).
pub fn save(db: &Db, s: &Settings) -> Result<(), String> {
    let json = serde_json::to_string(s).map_err(|e| e.to_string())?;
    db.conn()
        .execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [KEY, &json],
        )
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn from_row(row: Option<&str>) -> Settings {
    row.and_then(|json| match serde_json::from_str::<Settings>(json) {
        Ok(s) => Some(s),
        Err(e) => {
            log::warn!("settings row unreadable, using defaults: {e}");
            None
        }
    })
    .map(|s| {
        let s = s.clamped();
        // A shortcut this parser doesn't know is kept as saved (the Tauri app may have accepted it)
        // and simply not registered: it must never cost the user the rest of the row.
        for shortcut in [&s.shortcut, &s.quick_paste_shortcut] {
            if let Err(e) = crate::hotkey::parse(shortcut) {
                log::warn!("saved shortcut kept but not registered: {e}");
            }
        }
        s
    })
    .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shaped like the row the Tauri app writes (camelCase, tuple colours, scale as a string).
    const TAURI_ROW: &str = r##"{"scale":"auto","notchStyle":"notch","glass":false,"glassTint":0.67,"radius":24.0,"opacity":1.0,"theme":"dark","animations":true,"shortcut":"Ctrl+Alt+K","quickPasteShortcut":"Ctrl+Alt+V","launchAtStartup":true,"clipboardEnabled":true,"clipboardImages":true,"clipboardMaxItems":200,"musicEnabled":true,"weatherEnabled":true,"weatherUnit":"c","weatherAutoLocation":true,"weatherPlace":null,"language":"en","hudEnabled":true,"mascotEnabled":true,"colorFollowMusic":true,"colorPreset":"mint","colorCustom":["#7c3aed","#0ea5e9"],"lyricsEnabled":true,"monitor":"","positionOffset":0.0,"convertEnabled":true,"convertTarget":"pdf","notifyEnabled":true,"notifyHideBody":false,"notifyMutedApps":[],"uiVersion":"v2","autoHide":false}"##;

    #[test]
    fn reads_the_row_the_tauri_app_wrote() {
        let s = from_row(Some(TAURI_ROW));
        assert_eq!(s.color_preset, ColorPreset::Mint);
        assert_eq!(s.convert_target, ConvertTarget::Pdf);
        assert!(s.launch_at_startup && s.lyrics_enabled && s.convert_enabled);
        assert_eq!(s.glass_tint, 0.67);
        // Writing it back keeps every field the Tauri app knows.
        let back: serde_json::Value = serde_json::to_value(&s).unwrap();
        let orig: serde_json::Value = serde_json::from_str(TAURI_ROW).unwrap();
        assert_eq!(back.as_object().unwrap().keys().collect::<std::collections::BTreeSet<_>>(), orig.as_object().unwrap().keys().collect::<std::collections::BTreeSet<_>>());
        assert_eq!(back, orig);
    }

    #[test]
    fn missing_or_broken_rows_fall_back_to_defaults() {
        assert_eq!(from_row(None), Settings::default());
        assert_eq!(from_row(Some("not json")), Settings::default());
        // Missing fields take their default; unknown ones are ignored.
        let s = from_row(Some(r#"{"radius":12,"somethingNew":1}"#));
        assert_eq!(s.radius, 12.0);
        assert_eq!(s.shortcut, "Ctrl+Alt+K");
    }

    #[test]
    fn out_of_range_values_are_clamped() {
        let s = Settings { glass_tint: 9.0, opacity: 0.0, radius: f64::NAN, position_offset: 5.0, clipboard_max_items: 1, ..Default::default() }
            .validated()
            .unwrap();
        assert_eq!((s.glass_tint, s.opacity, s.radius, s.position_offset, s.clipboard_max_items), (1.0, 0.4, 8.0, 1.0, 20));
        let bad = Settings { color_custom: ("red".into(), "#ABCDEF".into()), ..Default::default() }.validated().unwrap();
        assert_eq!(bad.color_custom, ("#7c3aed".to_string(), "#abcdef".to_string()));
    }

    #[test]
    fn a_shortcut_this_parser_lacks_never_costs_the_rest_of_the_row() {
        // Written by the Tauri app's recorder: keypad and bracket keys.
        let row = TAURI_ROW.replace(r#""shortcut":"Ctrl+Alt+K""#, r#""shortcut":"Ctrl+Alt+Numpad1""#).replace(r#""quickPasteShortcut":"Ctrl+Alt+V""#, r#""quickPasteShortcut":"Ctrl+]""#);
        let s = from_row(Some(&row));
        assert_eq!((s.shortcut.as_str(), s.quick_paste_shortcut.as_str()), ("Ctrl+Alt+Numpad1", "Ctrl+]"));
        assert_eq!(s.color_preset, ColorPreset::Mint);
        // Even a key nobody here knows: the row loads as it was, the shortcut just isn't registered.
        let odd = TAURI_ROW.replace(r#""shortcut":"Ctrl+Alt+K""#, r#""shortcut":"Ctrl+Alt+Wizard""#);
        let s = from_row(Some(&odd));
        assert_eq!(s.shortcut, "Ctrl+Alt+Wizard");
        assert_eq!(s.color_preset, ColorPreset::Mint);
        // But a value the user is about to save is still checked.
        assert!(s.validated().is_err());
    }

    #[test]
    fn shortcuts_are_checked_and_may_be_off() {
        assert!(Settings { quick_paste_shortcut: "Banana+".into(), ..Default::default() }.validated().is_err());
        assert!(Settings { quick_paste_shortcut: "".into(), ..Default::default() }.validated().is_ok());
    }

    #[test]
    fn save_then_load_keeps_everything_and_overwrites_the_row() {
        let db = crate::db::memory();
        let s = Settings { color_preset: ColorPreset::Sunset, radius: 31.0, shortcut: "Ctrl+Alt+Numpad1".into(), ..Settings::default() };
        save(&db, &s).unwrap();
        assert_eq!(load(&db), s);
        let t = Settings { theme: Theme::Light, ..s.clone() };
        save(&db, &t).unwrap();
        assert_eq!(load(&db), t);
        let rows: i64 = db.conn().query_row("SELECT COUNT(*) FROM settings", [], |r| r.get(0)).unwrap();
        assert_eq!(rows, 1);
    }

    #[test]
    fn load_reads_the_settings_table() {
        let db = crate::db::memory();
        assert_eq!(load(&db), Settings::default());
        db.conn().execute("INSERT INTO settings (key, value) VALUES ('app', ?1)", [TAURI_ROW]).unwrap();
        assert_eq!(load(&db).color_preset, ColorPreset::Mint);
    }
}
