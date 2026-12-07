//! Weather from Open-Meteo (no API key, CC BY 4.0, attributed in the UI).
//!
//! Location is either automatic, from Windows' location service (needs
//! "Let desktop apps access your location" in Windows privacy settings), or a
//! city the user picked via Open-Meteo's geocoding. Automatic coordinates are
//! rounded to ~1 km before leaving the PC, and their place name comes from
//! OpenStreetMap Nominatim, asked once per location and remembered.
//!
//! The last good report is cached in SQLite (`cache` table, key `"weather"`)
//! and shown (marked stale) when the network or location is unavailable.

use std::{
    collections::HashMap,
    sync::{Arc, Condvar, Mutex, OnceLock},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};

use crate::{
    db::Db,
    http::{self, HttpError},
    island::Island,
    settings::{Language, Place, Settings, TempUnit},
    settings_window,
    strings::{t, tv},
    RailTab, WeatherBadge, WeatherCityOption, WeatherDay, WeatherSettingsView, WeatherView,
};

const REFRESH_EVERY: Duration = Duration::from_secs(30 * 60);
const TIMEOUT_MS: i32 = 10_000;
const CACHE_KEY: &str = "weather";
const USER_AGENT: &str = concat!("KebyIsland/", env!("CARGO_PKG_VERSION"), " (Windows desktop app)");

pub const RAIL_ICON: &str =
    "M12 3v1.5M5.6 5.6l1 1M3 12h1.5M17.4 6.6l1-1M8.5 11.5a3.5 3.5 0 0 1 6.6-1.6M17 20a3.5 3.5 0 0 0 0-7 4.6 4.6 0 0 0-8.7 1.5A2.8 2.8 0 0 0 8.6 20z";

const WEEKDAYS_EN: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const WEEKDAYS_ID: [&str; 7] = ["Min", "Sen", "Sel", "Rab", "Kam", "Jum", "Sab"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Current {
    pub temp_c: f64,
    pub feels_c: f64,
    /// WMO weather code.
    pub code: u8,
    pub is_day: bool,
    pub wind_kmh: f64,
    pub humidity: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Day {
    /// Local date, "YYYY-MM-DD".
    pub date: String,
    pub code: u8,
    pub max_c: f64,
    pub min_c: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub place: Place,
    pub auto: bool,
    pub current: Current,
    pub daily: Vec<Day>,
    /// Unix seconds.
    pub fetched_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    Disabled,
    /// Windows location is off or denied for desktop apps.
    LocationOff,
    LocationFailed { message: String },
    /// Manual mode without a chosen city.
    NeedsPlace,
    Network { message: String },
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct WeatherState {
    pub report: Option<Report>,
    pub problem: Option<Problem>,
    pub refreshing: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sky {
    Clear,
    Partly,
    Cloudy,
    Fog,
    Drizzle,
    Rain,
    Snow,
    Storm,
}

impl Sky {
    pub fn as_str(self) -> &'static str {
        match self {
            Sky::Clear => "clear",
            Sky::Partly => "partly",
            Sky::Cloudy => "cloudy",
            Sky::Fog => "fog",
            Sky::Drizzle => "drizzle",
            Sky::Rain => "rain",
            Sky::Snow => "snow",
            Sky::Storm => "storm",
        }
    }
}

/// WMO weather interpretation codes (as used by Open-Meteo).
pub fn describe(code: u8) -> (&'static str, Sky) {
    match code {
        0 => ("sky.0", Sky::Clear),
        1 => ("sky.1", Sky::Clear),
        2 => ("sky.2", Sky::Partly),
        3 => ("sky.3", Sky::Cloudy),
        45 | 48 => ("sky.fog", Sky::Fog),
        51..=57 => ("sky.drizzle", Sky::Drizzle),
        61..=67 => ("sky.rain", Sky::Rain),
        80..=82 => ("sky.showers", Sky::Rain),
        71..=77 | 85 | 86 => ("sky.snow", Sky::Snow),
        95..=u8::MAX => ("sky.storm", Sky::Storm),
        _ => ("sky.unknown", Sky::Cloudy),
    }
}

pub fn to_unit(c: f64, unit: TempUnit) -> f64 {
    match unit {
        TempUnit::C => c,
        TempUnit::F => c * 1.8 + 32.0,
    }
}

/// "27°", or "27°C" / "81°F" with `with_unit` (headline values, so the unit is never ambiguous).
pub fn format_temp(c: f64, unit: TempUnit, with_unit: bool) -> String {
    let val = to_unit(c, unit).round() as i64;
    if with_unit {
        let suffix = match unit {
            TempUnit::C => "C",
            TempUnit::F => "F",
        };
        format!("{val}°{suffix}")
    } else {
        format!("{val}°")
    }
}

/// "Today" / "Hari ini" for index 0, otherwise short weekday name ("Mon", "Sen") from "YYYY-MM-DD".
pub fn weekday_label(iso_date: &str, index: usize, lang: Language) -> String {
    if index == 0 {
        return t(lang, "weather.today").to_string();
    }
    if let Some(dow) = parse_iso_weekday(iso_date) {
        let names = if lang == Language::En { &WEEKDAYS_EN } else { &WEEKDAYS_ID };
        return names[dow].to_string();
    }
    iso_date.to_string()
}

fn parse_iso_weekday(iso_date: &str) -> Option<usize> {
    let mut parts = iso_date.split('-');
    let y: i32 = parts.next()?.parse().ok()?;
    let m: u32 = parts.next()?.parse().ok()?;
    let d: u32 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // Tomohiko Sakamoto's algorithm: 0 = Sunday .. 6 = Saturday.
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if m < 3 { y - 1 } else { y };
    let w = (y + y / 4 - y / 100 + y / 400 + T[(m - 1) as usize] + d as i32).rem_euclid(7);
    Some(w as usize)
}

pub fn updated_ago(unix_seconds: i64, lang: Language, now_seconds: i64) -> String {
    let min = ((now_seconds - unix_seconds).max(0)) / 60;
    if min < 1 {
        return t(lang, "weather.updated.now").to_string();
    }
    if min < 60 {
        return tv(lang, "weather.updated.min", &[("n", &min.to_string())]);
    }
    let h = ((min as f64) / 60.0).round() as i64;
    if h < 24 {
        return tv(lang, "weather.updated.h", &[("n", &h.to_string())]);
    }
    let d = ((h as f64) / 24.0).round() as i64;
    tv(lang, "weather.updated.d", &[("n", &d.to_string())])
}

/// Returns `(text, fix_in_windows)` for a problem.
pub fn explain(problem: &Problem, lang: Language) -> (String, bool) {
    match problem {
        Problem::Disabled => (t(lang, "weather.off").to_string(), false),
        Problem::LocationOff => (t(lang, "weather.locationOff").to_string(), true),
        Problem::LocationFailed { message } => (tv(lang, "weather.locationFailed", &[("message", message)]), false),
        Problem::NeedsPlace => (t(lang, "weather.needsPlace").to_string(), false),
        Problem::Network { message } => (tv(lang, "weather.offline", &[("message", message)]), false),
    }
}

/// True when weather is enabled and currently reporting an error (not merely disabled).
pub fn is_failed(s: &Settings, w: &WeatherState) -> bool {
    s.weather_enabled && w.problem.as_ref().is_some_and(|p| *p != Problem::Disabled)
}

/// True when weather is enabled and still waiting on its first report without a failure.
pub fn is_loading(s: &Settings, w: &WeatherState) -> bool {
    s.weather_enabled && w.report.is_none() && !is_failed(s, w)
}

// ---------- providers ----------

#[derive(Deserialize)]
struct ForecastResponse {
    current: ForecastCurrent,
    daily: ForecastDaily,
}

#[derive(Deserialize)]
struct ForecastCurrent {
    temperature_2m: f64,
    apparent_temperature: f64,
    weather_code: u8,
    is_day: u8,
    wind_speed_10m: f64,
    relative_humidity_2m: f64,
}

#[derive(Deserialize)]
struct ForecastDaily {
    time: Vec<String>,
    weather_code: Vec<u8>,
    temperature_2m_max: Vec<f64>,
    temperature_2m_min: Vec<f64>,
}

pub fn parse_forecast(json: &str, place: Place, auto: bool, fetched_at: i64, lang: Language) -> Result<Report, String> {
    let r: ForecastResponse =
        serde_json::from_str(json).map_err(|e| format!("{}: {e}", t(lang, "weather.errBadData")))?;
    let d = r.daily;
    let daily = (0..d.time.len())
        .filter_map(|i| {
            Some(Day {
                date: d.time.get(i)?.clone(),
                code: *d.weather_code.get(i)?,
                max_c: *d.temperature_2m_max.get(i)?,
                min_c: *d.temperature_2m_min.get(i)?,
            })
        })
        .collect();
    let c = r.current;
    Ok(Report {
        place,
        auto,
        current: Current {
            temp_c: c.temperature_2m,
            feels_c: c.apparent_temperature,
            code: c.weather_code,
            is_day: c.is_day == 1,
            wind_kmh: c.wind_speed_10m,
            humidity: c.relative_humidity_2m,
        },
        daily,
        fetched_at,
    })
}

fn http_err_text(err: HttpError, lang: Language) -> String {
    match err {
        HttpError::Timeout => t(lang, "weather.errTimeout").to_string(),
        HttpError::Network(_) => t(lang, "weather.errNet").to_string(),
    }
}

fn get_text(host: &str, path: &str, params: &[(&str, &str)], lang: Language) -> Result<String, String> {
    let pq = if params.is_empty() { path.to_string() } else { format!("{path}?{}", http::encode_query(params)) };
    let res = http::get_https(host, &pq, USER_AGENT, TIMEOUT_MS).map_err(|e| http_err_text(e, lang))?;
    if !(200..300).contains(&res.status) {
        return Err(format!("{} ({})", t(lang, "weather.errService"), res.status));
    }
    String::from_utf8(res.body).map_err(|e| e.to_string())
}

fn fetch_forecast(place: &Place, auto: bool, lang: Language) -> Result<Report, String> {
    let lat = format!("{:.4}", place.lat);
    let lon = format!("{:.4}", place.lon);
    let q = [
        ("latitude", lat.as_str()),
        ("longitude", lon.as_str()),
        ("current", "temperature_2m,apparent_temperature,weather_code,is_day,wind_speed_10m,relative_humidity_2m"),
        ("daily", "weather_code,temperature_2m_max,temperature_2m_min"),
        ("timezone", "auto"),
        ("forecast_days", "5"),
    ];
    let body = get_text("api.open-meteo.com", "/v1/forecast", &q, lang)?;
    parse_forecast(&body, place.clone(), auto, now_secs(), lang)
}

#[derive(Deserialize)]
struct GeoResponse {
    #[serde(default)]
    results: Vec<GeoResult>,
}

#[derive(Deserialize)]
struct GeoResult {
    name: String,
    latitude: f64,
    longitude: f64,
    #[serde(default)]
    admin1: Option<String>,
    #[serde(default)]
    country: Option<String>,
}

pub fn parse_geocoding(json: &str, lang: Language) -> Result<Vec<Place>, String> {
    let r: GeoResponse =
        serde_json::from_str(json).map_err(|e| format!("{}: {e}", t(lang, "weather.errBadData")))?;
    Ok(r.results
        .into_iter()
        .map(|g| Place {
            name: g.name,
            region: [g.admin1, g.country].into_iter().flatten().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", "),
            lat: g.latitude,
            lon: g.longitude,
        })
        .collect())
}

pub fn search_cities(query: &str, lang: Language) -> Result<Vec<Place>, String> {
    let q = query.trim();
    if q.chars().count() < 2 {
        return Ok(Vec::new());
    }
    let params = [("name", q), ("count", "6"), ("language", "en"), ("format", "json")];
    let body = get_text("geocoding-api.open-meteo.com", "/v1/search", &params, lang)?;
    parse_geocoding(&body, lang)
}

#[derive(Deserialize)]
struct Reverse {
    #[serde(default)]
    name: String,
    #[serde(default)]
    address: HashMap<String, String>,
}

/// Best city-level name from a Nominatim reverse response.
pub fn parse_reverse(json: &str) -> Option<(String, String)> {
    let r: Reverse = serde_json::from_str(json).ok()?;
    let a = &r.address;
    let name = ["city", "town", "village", "municipality", "suburb", "county", "state"]
        .iter()
        .find_map(|k| a.get(*k).cloned())
        .or_else(|| (!r.name.is_empty()).then(|| r.name.clone()))?;
    let region = [a.get("state"), a.get("country")]
        .into_iter()
        .flatten()
        .filter(|s| **s != name)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    Some((name, region))
}

/// ~1.1 km grid: enough for weather, avoids sending an exact position anywhere.
pub fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn name_place(named: &mut Option<((i32, i32), Place)>, lat: f64, lon: f64, lang: Language) -> Place {
    let key = ((lat * 100.0).round() as i32, (lon * 100.0).round() as i32);
    if let Some((k, p)) = named.as_ref() {
        if *k == key {
            return p.clone();
        }
    }
    let lat_s = format!("{lat:.2}");
    let lon_s = format!("{lon:.2}");
    let q = [
        ("format", "jsonv2"),
        ("lat", lat_s.as_str()),
        ("lon", lon_s.as_str()),
        ("zoom", "10"),
        ("accept-language", "en"),
    ];
    let fallback = || (t(lang, "weather.currentLocation").to_string(), String::new());
    let (name, region) = match get_text("nominatim.openstreetmap.org", "/reverse", &q, lang) {
        Ok(body) => parse_reverse(&body).unwrap_or_else(fallback),
        Err(e) => {
            log::warn!("place name lookup failed: {e}");
            fallback()
        }
    };
    let place = Place { name, region, lat, lon };
    *named = Some((key, place.clone()));
    place
}

pub fn now_secs() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

// ---------- Windows location ----------

#[cfg(windows)]
fn locate_blocking() -> Result<(f64, f64), Problem> {
    use windows::{
        Devices::Geolocation::Geolocator,
        Foundation::TimeSpan,
        Win32::{
            Foundation::E_ACCESSDENIED,
            System::Com::{CoInitializeEx, COINIT_MULTITHREADED},
        },
    };
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let fail = |e: windows::core::Error| {
        if e.code() == E_ACCESSDENIED {
            Problem::LocationOff
        } else {
            Problem::LocationFailed { message: e.message().to_string() }
        }
    };
    let ticks = |d: Duration| TimeSpan { Duration: (d.as_millis() as i64) * 10_000 };
    let pos = Geolocator::new()
        .and_then(|g| g.GetGeopositionAsyncWithAgeAndTimeout(ticks(Duration::from_secs(30 * 60)), ticks(Duration::from_secs(15))))
        .and_then(|op| op.join())
        .map_err(fail)?;
    let p = pos.Coordinate().and_then(|c| c.Point()).and_then(|p| p.Position()).map_err(fail)?;
    Ok((p.Latitude, p.Longitude))
}

#[cfg(not(windows))]
fn locate_blocking() -> Result<(f64, f64), Problem> {
    Err(Problem::LocationOff)
}

/// Windows Settings > Privacy & security > Location.
pub fn open_location_settings() -> Result<(), String> {
    std::process::Command::new("explorer.exe")
        .arg("ms-settings:privacy-location")
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

// ---------- SQLite cache ----------

pub fn load_cache(db: &Db) -> Option<Report> {
    let json: Option<String> = db
        .conn()
        .query_row("SELECT value FROM cache WHERE key = ?1", [CACHE_KEY], |r| r.get(0))
        .optional()
        .ok()
        .flatten();
    json.and_then(|j| serde_json::from_str(&j).ok())
}

pub fn save_cache(db: &Db, r: &Report) {
    let Ok(json) = serde_json::to_string(r) else { return };
    if let Err(e) = db.conn().execute(
        "INSERT INTO cache (key, value, fetched_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, fetched_at = excluded.fetched_at",
        rusqlite::params![CACHE_KEY, json, r.fetched_at],
    ) {
        log::warn!("weather cache write failed: {e}");
    }
}

// ---------- background worker & async search ----------

#[derive(Clone, PartialEq)]
struct WorkerPrefs {
    enabled: bool,
    auto_location: bool,
    place: Option<Place>,
    language: Language,
}

impl From<&Settings> for WorkerPrefs {
    fn from(s: &Settings) -> Self {
        Self {
            enabled: s.weather_enabled,
            auto_location: s.weather_auto_location,
            place: s.weather_place.clone(),
            language: s.language,
        }
    }
}

struct WorkerSignal {
    prefs: WorkerPrefs,
    gen: u64,
}

struct Worker {
    lock: Mutex<WorkerSignal>,
    cvar: Condvar,
}

static WORKER: OnceLock<Arc<Worker>> = OnceLock::new();

pub fn start(db: Option<Arc<Db>>, settings: &Settings) {
    let worker = Arc::new(Worker {
        lock: Mutex::new(WorkerSignal { prefs: WorkerPrefs::from(settings), gen: 1 }),
        cvar: Condvar::new(),
    });
    if WORKER.set(worker.clone()).is_err() {
        wake(settings);
        return;
    }
    std::thread::Builder::new()
        .name("weather".into())
        .spawn(move || run_worker(worker, db))
        .ok();
}

/// Wake the background refresh loop immediately (after settings change or user Refresh).
pub fn wake(settings: &Settings) {
    let Some(worker) = WORKER.get() else { return };
    {
        let mut sig = worker.lock.lock().unwrap_or_else(|e| e.into_inner());
        sig.prefs = WorkerPrefs::from(settings);
        sig.gen = sig.gen.wrapping_add(1);
    }
    worker.cvar.notify_all();
}

/// True when a settings update changes what forecast should be fetched.
pub fn needs_refetch(old: &Settings, new: &Settings) -> bool {
    old.weather_enabled != new.weather_enabled
        || old.weather_auto_location != new.weather_auto_location
        || old.weather_place != new.weather_place
}

fn run_worker(worker: Arc<Worker>, db: Option<Arc<Db>>) {
    let mut named: Option<((i32, i32), Place)> = None;
    loop {
        let (prefs, gen) = {
            let sig = worker.lock.lock().unwrap_or_else(|e| e.into_inner());
            (sig.prefs.clone(), sig.gen)
        };

        if !prefs.enabled {
            let _ = slint::invoke_from_event_loop(|| {
                Island::with(|i| i.weather_disabled());
                settings_window::weather_changed();
            });
        } else {
            let _ = slint::invoke_from_event_loop(|| {
                Island::with(|i| i.weather_refreshing());
                settings_window::weather_changed();
            });
            let res = refresh_once(&prefs, &mut named);
            // Only apply if settings didn't change mid-flight (otherwise we immediately re-run).
            let current_gen = worker.lock.lock().unwrap_or_else(|e| e.into_inner()).gen;
            if current_gen == gen {
                match res {
                    Ok(report) => {
                        if let Some(db) = db.as_deref() {
                            save_cache(db, &report);
                        }
                        let _ = slint::invoke_from_event_loop(move || {
                            Island::with(|i| i.weather_loaded(Ok(report)));
                            settings_window::weather_changed();
                        });
                    }
                    Err(problem) => {
                        log::info!("weather refresh: {problem:?}");
                        let _ = slint::invoke_from_event_loop(move || {
                            Island::with(|i| i.weather_loaded(Err(problem)));
                            settings_window::weather_changed();
                        });
                    }
                }
            }
        }

        let sig = worker.lock.lock().unwrap_or_else(|e| e.into_inner());
        if sig.gen != gen {
            continue;
        }
        let _guard = worker.cvar.wait_timeout_while(sig, REFRESH_EVERY, |s| s.gen == gen);
    }
}

fn refresh_once(prefs: &WorkerPrefs, named: &mut Option<((i32, i32), Place)>) -> Result<Report, Problem> {
    let (place, auto) = if prefs.auto_location {
        let (lat, lon) = locate_blocking()?;
        (name_place(named, round2(lat), round2(lon), prefs.language), true)
    } else {
        (prefs.place.clone().ok_or(Problem::NeedsPlace)?, false)
    };
    fetch_forecast(&place, auto, prefs.language).map_err(|message| Problem::Network { message })
}

/// Search Open-Meteo geocoding on a background thread and report back to `settings_window`.
pub fn search_async(query: String, lang: Language, gen: u64) {
    std::thread::spawn(move || {
        let res = search_cities(&query, lang);
        let _ = slint::invoke_from_event_loop(move || settings_window::weather_search_loaded(gen, res));
    });
}

// ---------- UI view builders ----------

pub fn rail_tab(lang: Language, id: i32) -> RailTab {
    RailTab {
        id,
        label: t(lang, "island.tab.weather").into(),
        icon: RAIL_ICON.into(),
    }
}

pub fn badge(s: &Settings, w: &WeatherState) -> WeatherBadge {
    if !s.weather_enabled {
        return WeatherBadge::default();
    }
    let Some(r) = &w.report else {
        return WeatherBadge::default();
    };
    let (label_key, sky) = describe(r.current.code);
    WeatherBadge {
        active: true,
        sky: sky.as_str().into(),
        is_day: r.current.is_day,
        temp: format_temp(r.current.temp_c, s.weather_unit, true).into(),
        label: t(s.language, label_key).into(),
    }
}

pub fn view(s: &Settings, w: &WeatherState, now_seconds: i64) -> WeatherView {
    let lang = s.language;
    let unit = s.weather_unit;
    let mut v = WeatherView {
        source: t(lang, "weather.source").into(),
        refreshing: w.refreshing,
        l_location_btn: t(lang, "weather.turnOnLocation").into(),
        l_settings_btn: t(lang, "weather.chooseCity").into(),
        l_refresh: t(lang, if w.refreshing { "weather.updating" } else { "weather.refresh" }).into(),
        l_refresh_label: t(lang, "weather.refreshLabel").into(),
        ..WeatherView::default()
    };

    if !s.weather_enabled || matches!(w.problem, Some(Problem::Disabled)) {
        v.state = "off".into();
        v.empty_title = t(lang, "weather.off").into();
        v.empty_mood = "hmm".into();
        v.show_settings_btn = true;
        v.l_settings_btn = t(lang, "common.turnOnInSettings").into();
        return v;
    }

    let Some(r) = &w.report else {
        if let Some(prob) = &w.problem {
            let (text, fix) = explain(prob, lang);
            v.state = "error".into();
            v.empty_title = text.into();
            v.empty_mood = "oops".into();
            v.show_location_btn = fix;
            v.show_settings_btn = true;
        } else {
            v.state = if w.refreshing { "locating" } else { "loading" }.into();
            v.empty_title = t(lang, if w.refreshing { "weather.locating" } else { "weather.loading" }).into();
        }
        return v;
    };

    let c = &r.current;
    let (label_key, sky) = describe(c.code);
    let place_full = if r.place.region.is_empty() {
        r.place.name.clone()
    } else {
        format!("{}, {}", r.place.name, r.place.region)
    };
    let feels = format_temp(c.feels_c, unit, true);
    let details = format!(
        "{} · {} · {}% · {} km/h",
        r.place.name,
        tv(lang, "weather.feels", &[("t", &feels)]),
        c.humidity.round() as i64,
        c.wind_kmh.round() as i64,
    );
    let (status, status_warn) = match &w.problem {
        Some(prob) => (explain(prob, lang).0, true),
        None => (updated_ago(r.fetched_at, lang, now_seconds), false),
    };
    let days: Vec<WeatherDay> = r
        .daily
        .iter()
        .take(5)
        .enumerate()
        .map(|(i, day)| {
            let (dkey, dsky) = describe(day.code);
            WeatherDay {
                weekday: weekday_label(&day.date, i, lang).into(),
                sky: dsky.as_str().into(),
                label: t(lang, dkey).into(),
                max: format_temp(day.max_c, unit, false).into(),
                min: format_temp(day.min_c, unit, false).into(),
            }
        })
        .collect();

    v.state = "ready".into();
    v.temp = format_temp(c.temp_c, unit, true).into();
    v.condition = t(lang, label_key).into();
    v.sky = sky.as_str().into();
    v.is_day = c.is_day;
    v.place = r.place.name.as_str().into();
    v.place_full = place_full.into();
    v.auto = r.auto;
    v.details = details.into();
    v.status = status.into();
    v.status_warn = status_warn;
    v.days = slint::ModelRc::new(slint::VecModel::from(days));
    v
}

pub fn settings_view(
    s: &Settings,
    w: &WeatherState,
    search_query: &str,
    search_results: Option<&[Place]>,
    search_error: Option<&str>,
    now_seconds: i64,
) -> WeatherSettingsView {
    let lang = s.language;

    let (location_failed, location_title, location_hint, show_windows_btn, locating) = match &w.problem {
        Some(p) if *p != Problem::Disabled && !matches!(p, Problem::Network { .. }) => {
            let (text, fix) = explain(p, lang);
            let hint = if fix { t(lang, "set.locationOffHint").to_string() } else { text };
            (true, t(lang, "set.locationFailed").to_string(), hint, fix, false)
        }
        _ => {
            let hint = match &w.report {
                Some(r) if r.auto => format_place(&r.place),
                _ if w.refreshing => t(lang, "weather.locating").to_string(),
                _ => t(lang, "set.notDetected").to_string(),
            };
            (false, t(lang, "set.detected").to_string(), hint, false, w.refreshing)
        }
    };

    let city_hint = match &s.weather_place {
        Some(p) => format_place(p),
        None => t(lang, "set.noCity").to_string(),
    };

    let trimmed = search_query.trim();
    let results_vec: Vec<WeatherCityOption> = search_results
        .unwrap_or(&[])
        .iter()
        .map(|p| WeatherCityOption { name: p.name.as_str().into(), region: p.region.as_str().into() })
        .collect();
    let search_empty = if search_results.is_some_and(|r| r.is_empty()) && trimmed.chars().count() >= 2 {
        tv(lang, "set.noCityMatch", &[("q", trimmed)])
    } else {
        String::new()
    };

    let last_update_hint = match &w.problem {
        Some(p @ Problem::Network { .. }) => {
            let (msg, _) = explain(p, lang);
            match &w.report {
                Some(r) => format!("{msg} {} {}.", t(lang, "set.showingFrom"), updated_ago(r.fetched_at, lang, now_seconds)),
                None => msg,
            }
        }
        _ => match &w.report {
            Some(r) => updated_ago(r.fetched_at, lang, now_seconds),
            None => t(lang, "set.notUpdated").to_string(),
        },
    };

    WeatherSettingsView {
        enabled: s.weather_enabled,
        auto_location: s.weather_auto_location,
        unit_index: if s.weather_unit == TempUnit::F { 1 } else { 0 },
        location_failed,
        location_title: location_title.into(),
        location_hint: location_hint.into(),
        show_windows_btn,
        locating,
        city_hint: city_hint.into(),
        search_results: slint::ModelRc::new(slint::VecModel::from(results_vec)),
        search_empty: search_empty.into(),
        search_error: search_error.unwrap_or("").into(),
        last_update_hint: last_update_hint.into(),
        refreshing: w.refreshing,
        refresh_label: t(lang, if w.refreshing { "weather.updating" } else { "set.refreshNow" }).into(),
    }
}

fn format_place(p: &Place) -> String {
    if p.region.is_empty() {
        p.name.clone()
    } else {
        format!("{}, {}", p.name, p.region)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Language::{En, Id};
    use slint::Model;

    const FORECAST: &str = r#"{"latitude":-6.2,"longitude":106.8,
      "current":{"time":"2026-10-27T21:00","interval":900,"temperature_2m":27.4,"apparent_temperature":31.2,"weather_code":80,"is_day":0,"wind_speed_10m":6.1,"relative_humidity_2m":84},
      "daily":{"time":["2026-10-27","2026-10-28","2026-10-29","2026-10-30","2026-10-31"],"weather_code":[95,3,2,1,0],"temperature_2m_max":[32.1,31.0,30.2,33.0,32.5],"temperature_2m_min":[24.9,25.2,24.0,25.1,24.8]}}"#;

    fn jakarta() -> Place {
        Place { name: "Jakarta".into(), region: "Indonesia".into(), lat: -6.2, lon: 106.8 }
    }

    #[test]
    fn parses_open_meteo_forecast() {
        let r = parse_forecast(FORECAST, jakarta(), true, 100, En).unwrap();
        assert_eq!(r.current.temp_c, 27.4);
        assert_eq!(r.current.feels_c, 31.2);
        assert_eq!(r.current.code, 80);
        assert!(!r.current.is_day);
        assert_eq!(r.current.wind_kmh, 6.1);
        assert_eq!(r.current.humidity, 84.0);
        assert_eq!(r.daily.len(), 5);
        assert_eq!(r.daily[0], Day { date: "2026-10-27".into(), code: 95, max_c: 32.1, min_c: 24.9 });
        assert!(parse_forecast(r#"{"error":true}"#, jakarta(), true, 0, En).is_err());
    }

    #[test]
    fn parses_geocoding_and_empty_results() {
        let json = r#"{"results":[{"name":"Bandung","latitude":-6.92,"longitude":107.61,"admin1":"West Java","country":"Indonesia"}]}"#;
        let p = parse_geocoding(json, En).unwrap();
        assert_eq!(p.len(), 1);
        assert_eq!((p[0].name.as_str(), p[0].region.as_str()), ("Bandung", "West Java, Indonesia"));
        assert!(parse_geocoding(r#"{"generationtime_ms":0.3}"#, En).unwrap().is_empty());
        assert!(parse_geocoding("not json", Id).is_err());
    }

    #[test]
    fn picks_city_name_from_reverse_lookup() {
        let json = r#"{"name":"Gambir","address":{"city":"Jakarta","state":"Special Capital Region of Jakarta","country":"Indonesia"}}"#;
        assert_eq!(
            parse_reverse(json),
            Some(("Jakarta".into(), "Special Capital Region of Jakarta, Indonesia".into()))
        );
        let village = r#"{"name":"","address":{"village":"Ubud","country":"Indonesia"}}"#;
        assert_eq!(parse_reverse(village), Some(("Ubud".into(), "Indonesia".into())));
        assert_eq!(parse_reverse("not json"), None);
    }

    #[test]
    fn rounds_coordinates_before_sending() {
        assert_eq!(round2(-6.208_763), -6.21);
        assert_eq!(round2(106.845_599), 106.85);
    }

    #[test]
    fn maps_wmo_codes_and_descriptions_in_both_languages() {
        assert_eq!(describe(0), ("sky.0", Sky::Clear));
        assert_eq!(t(En, describe(3).0), "Overcast");
        assert_eq!(t(Id, describe(3).0), "Mendung");
        assert_eq!(describe(63).1, Sky::Rain);
        assert_eq!(t(En, describe(81).0), "Showers");
        assert_eq!(t(Id, describe(81).0), "Hujan sebentar");
        assert_eq!(describe(75).1, Sky::Snow);
        assert_eq!(describe(96).1, Sky::Storm);
        assert_eq!(t(Id, describe(42).0), "Nggak diketahui");
    }

    #[test]
    fn converts_and_formats_temperatures() {
        assert_eq!(format_temp(27.4, TempUnit::C, false), "27°");
        assert_eq!(format_temp(0.0, TempUnit::F, false), "32°");
        assert_eq!(format_temp(-40.0, TempUnit::F, false), "-40°");
        assert_eq!(format_temp(27.4, TempUnit::C, true), "27°C");
        assert_eq!(format_temp(27.4, TempUnit::F, true), "81°F");
    }

    #[test]
    fn formats_weekdays_and_updated_ago_in_both_languages() {
        assert_eq!(weekday_label("2026-10-27", 0, Id), "Hari ini");
        assert_eq!(weekday_label("2026-10-27", 0, En), "Today");
        assert_eq!(weekday_label("2026-10-28", 1, En), "Wed");
        assert_eq!(weekday_label("2026-10-28", 1, Id), "Rab");
        assert_eq!(updated_ago(1000, En, 1030), "Updated just now");
        assert_eq!(updated_ago(1000, Id, 1000 + 300), "Diperbarui 5 menit lalu");
        assert_eq!(updated_ago(1000, Id, 1000 + 7200), "Diperbarui 2 jam lalu");
        assert_eq!(updated_ago(1000, En, 1000 + 48 * 3600), "Updated 2 d ago");
    }

    #[test]
    fn sqlite_cache_roundtrip_matches_tauri_schema() {
        let db = crate::db::memory();
        let report = parse_forecast(FORECAST, jakarta(), true, 123_456, En).unwrap();
        save_cache(&db, &report);
        assert_eq!(load_cache(&db), Some(report));
        let raw: String = db
            .conn()
            .query_row("SELECT value FROM cache WHERE key = ?1", [CACHE_KEY], |r| r.get(0))
            .unwrap();
        assert!(raw.contains(r#""tempC":27.4"#) && raw.contains(r#""fetchedAt":123456"#));
    }

    #[test]
    fn builds_weather_view_and_badge_for_every_state() {
        let off = Settings { weather_enabled: false, ..Settings::default() };
        let v_off = view(&off, &WeatherState::default(), 0);
        assert_eq!((v_off.state.as_str(), v_off.empty_title.as_str(), v_off.show_settings_btn), ("off", "Weather is off.", true));
        assert!(!badge(&off, &WeatherState::default()).active);

        let on = Settings::default();
        let v_load = view(&on, &WeatherState { refreshing: true, ..WeatherState::default() }, 0);
        assert_eq!((v_load.state.as_str(), v_load.empty_title.as_str()), ("locating", "Finding your location…"));

        let err_state = WeatherState { problem: Some(Problem::LocationOff), ..WeatherState::default() };
        let v_err = view(&on, &err_state, 0);
        assert_eq!(v_err.state, "error");
        assert!(v_err.show_location_btn && v_err.show_settings_btn);
        assert!(is_failed(&on, &err_state));

        let report = parse_forecast(FORECAST, jakarta(), true, 1000, En).unwrap();
        let ready = WeatherState {
            report: Some(report),
            problem: Some(Problem::Network { message: "no internet connection".into() }),
            refreshing: false,
        };
        let v_ready = view(&Settings { weather_unit: TempUnit::F, ..on.clone() }, &ready, 1300);
        assert_eq!(v_ready.state, "ready");
        assert_eq!(v_ready.temp, "81°F");
        assert_eq!(v_ready.days.row_count(), 5);
        assert!(v_ready.status_warn && v_ready.status.contains("Offline:"));
        let b = badge(&on, &ready);
        assert!(b.active && b.temp == "27°C" && b.sky == "rain" && !b.is_day);
    }

    #[test]
    fn builds_weather_settings_view() {
        let mut s = Settings::default();
        let w = WeatherState { problem: Some(Problem::LocationOff), ..WeatherState::default() };
        let sv = settings_view(&s, &w, "", None, None, 0);
        assert!(sv.enabled && sv.auto_location && sv.location_failed && sv.show_windows_btn);

        s.weather_auto_location = false;
        s.weather_place = Some(jakarta());
        s.weather_unit = TempUnit::F;
        let report = parse_forecast(FORECAST, jakarta(), false, 1000, En).unwrap();
        let w_ok = WeatherState { report: Some(report), problem: None, refreshing: false };
        let sv2 = settings_view(&s, &w_ok, "zzz", Some(&[]), None, 1300);
        assert_eq!(sv2.unit_index, 1);
        assert_eq!(sv2.city_hint, "Jakarta, Indonesia");
        assert_eq!(sv2.search_empty, "No cities match “zzz”.");
        assert_eq!(sv2.last_update_hint, "Updated 5 min ago");
    }
}
