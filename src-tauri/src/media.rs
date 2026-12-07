//! Now playing + transport controls through Windows' media session (GSMTC), the
//! same source as the volume flyout's media panel. Works with the Spotify
//! desktop app (free or Premium), browsers and other players, with no account
//! or API key. Lyrics are not available here; see the separate lyrics module.

use std::{
    sync::Mutex,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use base64::Engine;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use windows::{
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as SessionManager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
    Storage::Streams::DataReader,
    Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED},
};

use crate::{
    error::{AppError, AppResult},
    settings::SettingsState,
};

pub const EVENT: &str = "media://changed";
const POLL: Duration = Duration::from_millis(1000);
const MAX_COVER_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NowPlaying {
    /// Friendly player name, e.g. "Spotify".
    pub app: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    pub can_play_pause: bool,
    pub can_next: bool,
    pub can_previous: bool,
    pub position_ms: i64,
    pub duration_ms: i64,
    /// Unix ms when `position_ms` was measured; the UI advances it while playing.
    pub position_at: i64,
    /// Changes when the track changes (cover cache key).
    pub track_key: String,
}

#[derive(Default)]
pub struct MediaState {
    now: Mutex<Option<NowPlaying>>,
    cover: Mutex<(String, Option<String>)>,
}

/// "Spotify.exe" -> "Spotify"; "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify" -> "Spotify";
/// "MSEdge" -> "Edge"; "Chrome" -> "Chrome".
pub fn app_name(id: &str) -> String {
    let tail = id.rsplit('!').next().unwrap_or(id);
    let tail = tail.rsplit(['\\', '/']).next().unwrap_or(tail);
    let tail = tail.strip_suffix(".exe").or_else(|| tail.strip_suffix(".EXE")).unwrap_or(tail);
    match tail.to_ascii_lowercase().as_str() {
        "msedge" => "Edge".into(),
        "" => "Media".into(),
        _ => {
            let mut c = tail.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
        }
    }
}

/// WinRT DateTime (100 ns ticks since 1601) -> Unix ms.
pub(crate) fn unix_ms(ticks: i64) -> i64 {
    (ticks - 116_444_736_000_000_000) / 10_000
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn init_com() {
    // WinRT needs an apartment on this thread; S_FALSE (already) is fine.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
}

fn manager() -> AppResult<SessionManager> {
    Ok(SessionManager::RequestAsync()?.join()?)
}

fn snapshot(session: &Session) -> AppResult<Option<NowPlaying>> {
    let props = session.TryGetMediaPropertiesAsync()?.join()?;
    let title = props.Title()?.to_string_lossy();
    if title.trim().is_empty() {
        return Ok(None);
    }
    let artist = props.Artist()?.to_string_lossy();
    let album = props.AlbumTitle()?.to_string_lossy();
    let info = session.GetPlaybackInfo()?;
    let controls = info.Controls()?;
    let timeline = session.GetTimelineProperties()?;
    let app = app_name(&session.SourceAppUserModelId()?.to_string_lossy());
    let playing = info.PlaybackStatus()? == Status::Playing;
    let measured = unix_ms(timeline.LastUpdatedTime()?.UniversalTime);
    Ok(Some(NowPlaying {
        track_key: format!("{app}\u{1f}{title}\u{1f}{artist}\u{1f}{album}"),
        app,
        title,
        artist,
        album,
        playing,
        can_play_pause: controls.IsPlayEnabled()? || controls.IsPauseEnabled()?,
        can_next: controls.IsNextEnabled()?,
        can_previous: controls.IsPreviousEnabled()?,
        position_ms: timeline.Position()?.Duration / 10_000,
        duration_ms: timeline.EndTime()?.Duration / 10_000,
        // Some players report a zero timestamp; then treat the position as fresh.
        position_at: if measured > 0 { measured } else { now_ms() },
    }))
}

/// Players may report several types ("image/jpeg,image/jpe,image/jpg"); a data URL takes exactly one.
fn cover_mime(content_type: &str) -> &str {
    let first = content_type.split(',').next().unwrap_or("").trim();
    if first.starts_with("image/") { first } else { "image/png" }
}

fn cover(session: &Session) -> AppResult<Option<String>> {
    let props = session.TryGetMediaPropertiesAsync()?.join()?;
    let Ok(thumb) = props.Thumbnail() else {
        log::info!("media cover: player offers no thumbnail");
        return Ok(None);
    };
    let stream = thumb.OpenReadAsync()?.join()?;
    let size = stream.Size()?;
    if size == 0 || size > MAX_COVER_BYTES {
        log::info!("media cover: thumbnail stream size {size} unusable");
        return Ok(None);
    }
    let mime = stream.ContentType().map(|t| t.to_string_lossy()).unwrap_or_default();
    let reader = DataReader::CreateDataReader(&stream)?;
    let n = reader.LoadAsync(size as u32)?.join()?;
    let mut buf = vec![0u8; n as usize];
    reader.ReadBytes(&mut buf)?;
    let mime = cover_mime(&mime);
    Ok(Some(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(buf))))
}

/// Background poller: emits `media://changed` with the new state whenever it differs.
pub fn watch(app: AppHandle) {
    app.manage(MediaState::default());
    std::thread::spawn(move || {
        init_com();
        let mut mgr: Option<SessionManager> = None;
        loop {
            let enabled = app.state::<SettingsState>().get().music_enabled;
            if enabled && mgr.is_none() {
                mgr = manager().map_err(|e| log::warn!("media session unavailable: {e}")).ok();
            }
            let session = mgr.as_ref().filter(|_| enabled).and_then(|m| m.GetCurrentSession().ok());
            let next = match &session {
                Some(s) => snapshot(s).unwrap_or_else(|e| {
                    log::debug!("media snapshot failed: {e}");
                    None
                }),
                None => None,
            };

            let state = app.state::<MediaState>();
            let changed = *state.now.lock().unwrap_or_else(|e| e.into_inner()) != next;
            if changed {
                // Fetch the cover before announcing a new track, so the UI can show it at once.
                if let (Some(n), Some(s)) = (&next, &session) {
                    let mut c = state.cover.lock().unwrap_or_else(|e| e.into_inner());
                    if c.0 != n.track_key {
                        *c = (
                            n.track_key.clone(),
                            cover(s).unwrap_or_else(|e| {
                                log::warn!("media cover failed: {e}");
                                None
                            }),
                        );
                    }
                }
                *state.now.lock().unwrap_or_else(|e| e.into_inner()) = next.clone();
                let _ = app.emit(EVENT, next);
            }
            std::thread::sleep(POLL);
        }
    });
}

#[tauri::command]
pub fn media_get(state: State<MediaState>) -> Option<NowPlaying> {
    state.now.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Cover art (data URL) for the current track, if the player provides one.
#[tauri::command]
pub fn media_cover(state: State<MediaState>, track_key: String) -> Option<String> {
    let c = state.cover.lock().unwrap_or_else(|e| e.into_inner());
    (c.0 == track_key).then(|| c.1.clone()).flatten()
}

#[tauri::command]
pub async fn media_control(action: String) -> AppResult<()> {
    tauri::async_runtime::spawn_blocking(move || -> AppResult<()> {
        init_com();
        let session = manager()?
            .GetCurrentSession()
            .map_err(|_| AppError::Invalid(crate::error::tr("Nothing is playing.", "Lagi nggak ada yang diputar.")))?;
        let accepted = match action.as_str() {
            "toggle" => session.TryTogglePlayPauseAsync()?.join()?,
            "next" => session.TrySkipNextAsync()?.join()?,
            "previous" => session.TrySkipPreviousAsync()?.join()?,
            other => return Err(AppError::Invalid(format!("unknown media action {other}"))),
        };
        if accepted {
            Ok(())
        } else {
            Err(AppError::Invalid(crate::error::tr("The player didn't accept that command.", "Pemutar musiknya nolak perintah itu.")))
        }
    })
    .await
    .map_err(|e| AppError::Invalid(e.to_string()))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn friendly_app_names() {
        assert_eq!(app_name("Spotify.exe"), "Spotify");
        assert_eq!(app_name("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"), "Spotify");
        assert_eq!(app_name("MSEdge"), "Edge");
        assert_eq!(app_name("chrome"), "Chrome");
        assert_eq!(app_name(r"C:\Program Files\foobar2000\foobar2000.exe"), "Foobar2000");
        assert_eq!(app_name(""), "Media");
    }

    #[test]
    fn winrt_time_to_unix() {
        // 2026-01-01T00:00:00Z
        assert_eq!(unix_ms(134_116_992_000_000_000), 1_767_225_600_000);
    }

    #[test]
    fn cover_mime_takes_first_of_comma_list() {
        // bitchord reports "image/jpeg,image/jpe,image/jpg"; a comma would end the data URL's media type.
        assert_eq!(cover_mime("image/jpeg,image/jpe,image/jpg"), "image/jpeg");
        assert_eq!(cover_mime("image/png"), "image/png");
        assert_eq!(cover_mime(""), "image/png");
        assert_eq!(cover_mime("application/octet-stream"), "image/png");
    }
}
