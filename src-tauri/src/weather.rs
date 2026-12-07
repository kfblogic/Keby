//! Weather from Open-Meteo (no API key, CC BY 4.0, attributed in the UI).
//!
//! Location is either automatic, from Windows' location service (needs
//! "Let desktop apps access your location" in Windows privacy settings), or a
//! city the user picked via Open-Meteo's geocoding. Automatic coordinates are
//! rounded to ~1 km before leaving the PC, and their place name comes from
//! OpenStreetMap Nominatim, asked once per location and remembered.
//!
//! The last good report is cached in SQLite and shown (marked stale) when the
//! network or location is unavailable.

use std::{sync::Mutex, time::Duration};

use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::Notify;

use crate::{
    db::Db,
    error::{tr, AppError, AppResult},
    settings::{Place, SettingsState},
};

pub const EVENT: &str = "weather://changed";
const REFRESH_EVERY: Duration = Duration::from_secs(30 * 60);
const TIMEOUT: Duration = Duration::from_secs(10);
const CACHE_KEY: &str = "weather";
const USER_AGENT: &str = concat!("KebyIsland/", env!("CARGO_PKG_VERSION"), " (Windows desktop app)");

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

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Problem {
    Disabled,
    /// Windows location is off or denied for desktop apps.
    LocationOff,
    LocationFailed { message: String },
    /// Manual mode without a chosen city.
    NeedsPlace,
    Network { message: String },
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub report: Option<Report>,
    pub problem: Option<Problem>,
    pub refreshing: bool,
}

pub struct WeatherState {
    view: Mutex<View>,
    wake: Notify,
    client: reqwest::Client,
    /// (rounded lat, rounded lon) -> place name, so Nominatim is asked once per spot.
    named: Mutex<Option<((i32, i32), Place)>>,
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

fn parse_forecast(json: &str, place: Place, auto: bool, fetched_at: i64) -> AppResult<Report> {
    let r: ForecastResponse = serde_json::from_str(json).map_err(|e| AppError::Invalid(format!("unexpected weather data: {e}")))?;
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

async fn get_text(client: &reqwest::Client, url: &str, query: &[(&str, String)]) -> AppResult<String> {
    let res = client
        .get(url)
        .query(query)
        .send()
        .await
        .map_err(|e| AppError::Invalid(if e.is_timeout() { tr("the weather service didn't answer in time", "layanan cuaca nggak merespons") } else { tr("no internet connection", "nggak ada koneksi internet") }))?;
    if !res.status().is_success() {
        return Err(AppError::Invalid(format!("{} ({})", tr("weather service error", "layanan cuaca error"), res.status())));
    }
    res.text().await.map_err(|e| AppError::Invalid(e.to_string()))
}

async fn fetch_forecast(client: &reqwest::Client, place: &Place, auto: bool) -> AppResult<Report> {
    let q = [
        ("latitude", format!("{:.4}", place.lat)),
        ("longitude", format!("{:.4}", place.lon)),
        ("current", "temperature_2m,apparent_temperature,weather_code,is_day,wind_speed_10m,relative_humidity_2m".into()),
        ("daily", "weather_code,temperature_2m_max,temperature_2m_min".into()),
        ("timezone", "auto".into()),
        ("forecast_days", "5".into()),
    ];
    let body = get_text(client, "https://api.open-meteo.com/v1/forecast", &q).await?;
    parse_forecast(&body, place.clone(), auto, chrono_now())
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

fn parse_geocoding(json: &str) -> AppResult<Vec<Place>> {
    let r: GeoResponse = serde_json::from_str(json).map_err(|e| AppError::Invalid(format!("unexpected search data: {e}")))?;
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

#[derive(Deserialize)]
struct Reverse {
    #[serde(default)]
    name: String,
    #[serde(default)]
    address: std::collections::HashMap<String, String>,
}

/// Best city-level name from a Nominatim reverse response.
fn parse_reverse(json: &str) -> Option<(String, String)> {
    let r: Reverse = serde_json::from_str(json).ok()?;
    let a = &r.address;
    let name = ["city", "town", "village", "municipality", "suburb", "county", "state"]
        .iter()
        .find_map(|k| a.get(*k).cloned())
        .or_else(|| (!r.name.is_empty()).then(|| r.name.clone()))?;
    let region = [a.get("state"), a.get("country")].into_iter().flatten().filter(|s| **s != name).cloned().collect::<Vec<_>>().join(", ");
    Some((name, region))
}

/// ~1.1 km grid: enough for weather, avoids sending an exact position anywhere.
fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

async fn name_place(st: &WeatherState, lat: f64, lon: f64) -> Place {
    let key = ((lat * 100.0).round() as i32, (lon * 100.0).round() as i32);
    if let Some((k, p)) = st.named.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        if *k == key {
            return p.clone();
        }
    }
    let q = [
        ("format", "jsonv2".to_string()),
        ("lat", format!("{lat:.2}")),
        ("lon", format!("{lon:.2}")),
        ("zoom", "10".into()),
        ("accept-language", "en".into()),
    ];
    let (name, region) = match get_text(&st.client, "https://nominatim.openstreetmap.org/reverse", &q).await {
        Ok(body) => parse_reverse(&body).unwrap_or_else(|| ("Current location".into(), String::new())),
        Err(e) => {
            log::warn!("place name lookup failed: {e}");
            ("Current location".into(), String::new())
        }
    };
    let place = Place { name, region, lat, lon };
    *st.named.lock().unwrap_or_else(|e| e.into_inner()) = Some((key, place.clone()));
    place
}

fn chrono_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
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

async fn locate() -> Result<(f64, f64), Problem> {
    #[cfg(windows)]
    {
        tauri::async_runtime::spawn_blocking(locate_blocking)
            .await
            .map_err(|e| Problem::LocationFailed { message: e.to_string() })?
    }
    #[cfg(not(windows))]
    Err(Problem::LocationOff)
}

// ---------- engine ----------

fn publish(app: &AppHandle, f: impl FnOnce(&mut View)) {
    let st = app.state::<WeatherState>();
    let view = {
        let mut v = st.view.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut v);
        v.clone()
    };
    let _ = app.emit(EVENT, view);
}

fn load_cache(db: &Db) -> Option<Report> {
    let json: Option<String> =
        db.conn().query_row("SELECT value FROM cache WHERE key = ?1", [CACHE_KEY], |r| r.get(0)).optional().ok().flatten();
    json.and_then(|j| serde_json::from_str(&j).ok())
}

fn save_cache(db: &Db, r: &Report) {
    let Ok(json) = serde_json::to_string(r) else { return };
    if let Err(e) = db.conn().execute(
        "INSERT INTO cache (key, value, fetched_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, fetched_at = excluded.fetched_at",
        rusqlite::params![CACHE_KEY, json, r.fetched_at],
    ) {
        log::warn!("weather cache write failed: {e}");
    }
}

pub async fn refresh(app: &AppHandle) {
    let prefs = app.state::<SettingsState>().get();
    if !prefs.weather_enabled {
        return publish(app, |v| (v.problem = Some(Problem::Disabled), v.refreshing = false).1);
    }
    publish(app, |v| v.refreshing = true);

    let st = app.state::<WeatherState>();
    let result: Result<Report, Problem> = async {
        let (place, auto) = if prefs.weather_auto_location {
            let (lat, lon) = locate().await?;
            (name_place(&st, round2(lat), round2(lon)).await, true)
        } else {
            (prefs.weather_place.clone().ok_or(Problem::NeedsPlace)?, false)
        };
        fetch_forecast(&st.client, &place, auto).await.map_err(|e| Problem::Network { message: e.to_string() })
    }
    .await;

    match result {
        Ok(report) => {
            save_cache(&app.state::<Db>(), &report);
            publish(app, |v| *v = View { report: Some(report), problem: None, refreshing: false });
        }
        Err(problem) => {
            log::info!("weather refresh: {problem:?}");
            // Keep showing the last good report, marked stale by the problem.
            publish(app, |v| (v.problem = Some(problem), v.refreshing = false).1);
        }
    }
}

/// Ask the background loop to refresh now (settings changed).
pub fn wake(app: &AppHandle) {
    if let Some(st) = app.try_state::<WeatherState>() {
        st.wake.notify_one();
    }
}

pub fn watch(app: AppHandle) -> AppResult<()> {
    let client = reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(TIMEOUT)
        .build()
        .map_err(|e| AppError::Invalid(e.to_string()))?;
    let cached = load_cache(&app.state::<Db>());
    app.manage(WeatherState {
        view: Mutex::new(View { report: cached, ..Default::default() }),
        wake: Notify::new(),
        client,
        named: Mutex::new(None),
    });
    tauri::async_runtime::spawn(async move {
        loop {
            refresh(&app).await;
            let st = app.state::<WeatherState>();
            tokio::select! {
                _ = tokio::time::sleep(REFRESH_EVERY) => {}
                _ = st.wake.notified() => {}
            }
        }
    });
    Ok(())
}

// ---------- commands ----------

#[tauri::command]
pub fn weather_get(st: State<WeatherState>) -> View {
    st.view.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

#[tauri::command]
pub async fn weather_refresh(app: AppHandle) -> View {
    refresh(&app).await;
    app.state::<WeatherState>().view.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

#[tauri::command]
pub async fn weather_search(st: State<'_, WeatherState>, query: String) -> AppResult<Vec<Place>> {
    let q = query.trim();
    if q.chars().count() < 2 {
        return Ok(vec![]);
    }
    let params = [("name", q.to_string()), ("count", "6".into()), ("language", "en".into()), ("format", "json".into())];
    parse_geocoding(&get_text(&st.client, "https://geocoding-api.open-meteo.com/v1/search", &params).await?)
}

/// Windows Settings > Privacy & security > Location.
#[tauri::command]
pub fn open_location_settings() -> AppResult<()> {
    std::process::Command::new("explorer.exe").arg("ms-settings:privacy-location").spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FORECAST: &str = r#"{"latitude":-6.2,"longitude":106.8,
      "current":{"time":"2026-10-27T21:00","interval":900,"temperature_2m":27.4,"apparent_temperature":31.2,"weather_code":80,"is_day":0,"wind_speed_10m":6.1,"relative_humidity_2m":84},
      "daily":{"time":["2026-10-27","2026-10-28"],"weather_code":[95,3],"temperature_2m_max":[32.1,31.0],"temperature_2m_min":[24.9,25.2]}}"#;

    fn jakarta() -> Place {
        Place { name: "Jakarta".into(), region: "Indonesia".into(), lat: -6.2, lon: 106.8 }
    }

    #[test]
    fn parses_open_meteo_forecast() {
        let r = parse_forecast(FORECAST, jakarta(), true, 100).unwrap();
        assert_eq!(r.current.temp_c, 27.4);
        assert_eq!(r.current.code, 80);
        assert!(!r.current.is_day);
        assert_eq!(r.daily.len(), 2);
        assert_eq!(r.daily[0], Day { date: "2026-10-27".into(), code: 95, max_c: 32.1, min_c: 24.9 });
        assert!(parse_forecast("{\"error\":true}", jakarta(), true, 0).is_err());
    }

    #[test]
    fn parses_geocoding_and_empty_results() {
        let json = r#"{"results":[{"name":"Bandung","latitude":-6.92,"longitude":107.61,"admin1":"West Java","country":"Indonesia"}]}"#;
        let p = parse_geocoding(json).unwrap();
        assert_eq!((p[0].name.as_str(), p[0].region.as_str()), ("Bandung", "West Java, Indonesia"));
        assert!(parse_geocoding(r#"{"generationtime_ms":0.3}"#).unwrap().is_empty());
    }

    #[test]
    fn picks_city_name_from_reverse_lookup() {
        let json = r#"{"name":"Gambir","address":{"city":"Jakarta","state":"Special Capital Region of Jakarta","country":"Indonesia"}}"#;
        assert_eq!(parse_reverse(json), Some(("Jakarta".into(), "Special Capital Region of Jakarta, Indonesia".into())));
        let village = r#"{"name":"","address":{"village":"Ubud","country":"Indonesia"}}"#;
        assert_eq!(parse_reverse(village).unwrap().0, "Ubud");
        assert_eq!(parse_reverse("not json"), None);
    }

    #[test]
    fn rounds_coordinates_before_sending() {
        assert_eq!(round2(-6.208_763), -6.21);
        assert_eq!(round2(106.845_599), 106.85);
    }
}
