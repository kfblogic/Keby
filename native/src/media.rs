//! Now playing + transport controls through Windows' media session (GSMTC), the same source as
//! the volume flyout's media panel. Works with the Spotify desktop app (free or Premium),
//! browsers and other players, with no account or API key. Port of src-tauri/src/media.rs; the
//! cover is decoded to pixels here (Windows' own decoder), so Slint needs no image crate.

use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use windows::{
    Graphics::Imaging::{BitmapAlphaMode, BitmapDecoder, BitmapInterpolationMode, BitmapPixelFormat, BitmapTransform, ColorManagementMode, ExifOrientationMode},
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as SessionManager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
    Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED},
};

use crate::{island::Island, palette, settings::Language, strings::t};

const POLL: Duration = Duration::from_millis(1000);
const MAX_COVER_BYTES: u64 = 4 * 1024 * 1024;
/// The longest side of the decoded cover: the biggest it is drawn is 180 logical px at 150%, on
/// a screen scaled up to ~150% as well.
const COVER_SIDE: u32 = 400;
/// The coarse copy the colours are taken from (useCoverTint.ts draws a 24x24 canvas).
const COARSE: usize = 24;
/// Players like Bitchord or browsers often publish title/artist before downloading the cover.
const MAX_COVER_TRIES: u8 = 8;

#[derive(Default)]
struct CoverTracker {
    key: String,
    done: bool,
    tries: u8,
}

impl CoverTracker {
    fn reset(&mut self) {
        self.key.clear();
        self.done = false;
        self.tries = 0;
    }

    fn should_fetch(&mut self, track_key: &str) -> bool {
        if self.key != track_key {
            self.key = track_key.to_string();
            self.done = false;
            self.tries = 0;
            return true;
        }
        !self.done && self.tries < MAX_COVER_TRIES
    }

    fn record(&mut self, got_cover: bool) {
        if got_cover {
            self.done = true;
        } else {
            self.tries = self.tries.saturating_add(1);
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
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

/// A decoded cover and the colours taken from it.
pub struct Cover {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub song: palette::Song,
}

/// What the poller found out about the cover, with each announcement.
pub enum CoverUpdate {
    /// Same track as before.
    Keep,
    /// A new track without a (usable) cover.
    None,
    Set(Cover),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    Toggle,
    Next,
    Previous,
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
fn unix_ms(ticks: i64) -> i64 {
    (ticks - 116_444_736_000_000_000) / 10_000
}

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// Position now, advancing from the player's last report while playing.
pub fn live_position(np: &NowPlaying, now_ms: i64) -> i64 {
    let p = if np.playing { np.position_ms + (now_ms - np.position_at) } else { np.position_ms };
    if np.duration_ms > 0 { p.clamp(0, np.duration_ms) } else { p.max(0) }
}

/// "3:07", or "1:02:03" past an hour.
pub fn format_time(ms: i64) -> String {
    let s = ms.max(0) / 1000;
    let (h, m, ss) = (s / 3600, s % 3600 / 60, s % 60);
    if h > 0 { format!("{h}:{m:02}:{ss:02}") } else { format!("{m}:{ss:02}") }
}

fn init_com() {
    // WinRT needs an apartment on this thread; S_FALSE (already) is fine.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
}

fn manager() -> windows::core::Result<SessionManager> {
    SessionManager::RequestAsync()?.join()
}

fn snapshot(session: &Session) -> windows::core::Result<Option<NowPlaying>> {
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

/// `n` x `n` box-averaged copy of an RGBA picture: the coarse view the colours are read from.
fn downsample(rgba: &[u8], w: usize, h: usize, n: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(n * n * 4);
    for cy in 0..n {
        let (y0, y1) = (cy * h / n, ((cy + 1) * h / n).max(cy * h / n + 1).min(h));
        for cx in 0..n {
            let (x0, x1) = (cx * w / n, ((cx + 1) * w / n).max(cx * w / n + 1).min(w));
            let (mut sum, mut count) = ([0u32; 4], 0u32);
            for y in y0..y1 {
                for x in x0..x1 {
                    let p = &rgba[(y * w + x) * 4..][..4];
                    (0..4).for_each(|i| sum[i] += p[i] as u32);
                    count += 1;
                }
            }
            out.extend(sum.map(|s| (s / count.max(1)) as u8));
        }
    }
    out
}

fn cover(session: &Session, first_try: bool) -> windows::core::Result<Option<Cover>> {
    let props = session.TryGetMediaPropertiesAsync()?.join()?;
    let Ok(thumb) = props.Thumbnail() else {
        if first_try {
            log::info!("media cover: player offers no thumbnail");
        } else {
            log::debug!("media cover: still no thumbnail");
        }
        return Ok(None);
    };
    let stream = thumb.OpenReadAsync()?.join()?;
    let size = stream.Size()?;
    if size == 0 || size > MAX_COVER_BYTES {
        if first_try {
            log::info!("media cover: thumbnail stream size {size} unusable");
        } else {
            log::debug!("media cover: thumbnail stream size {size} unusable");
        }
        return Ok(None);
    }
    // Windows decodes (JPEG, PNG, ... whatever the player sends) and scales it down in one step.
    let decoder = BitmapDecoder::CreateAsync(&stream)?.join()?;
    let (w, h) = (decoder.PixelWidth()?, decoder.PixelHeight()?);
    if w == 0 || h == 0 {
        return Ok(None);
    }
    let k = (COVER_SIDE as f64 / w.max(h) as f64).min(1.0);
    let (sw, sh) = (((w as f64 * k).round() as u32).max(1), ((h as f64 * k).round() as u32).max(1));
    let transform = BitmapTransform::new()?;
    transform.SetScaledWidth(sw)?;
    transform.SetScaledHeight(sh)?;
    transform.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
    let data = decoder
        .GetPixelDataTransformedAsync(BitmapPixelFormat::Rgba8, BitmapAlphaMode::Straight, &transform, ExifOrientationMode::RespectExifOrientation, ColorManagementMode::DoNotColorManage)?
        .join()?;
    let rgba = data.DetachPixelData()?.to_vec();
    if rgba.len() != (sw * sh * 4) as usize {
        log::warn!("media cover: decoded {} bytes for {sw}x{sh}", rgba.len());
        return Ok(None);
    }
    let song = palette::song_from_pixels(&downsample(&rgba, sw as usize, sh as usize, COARSE), COARSE);
    Ok(Some(Cover { width: sw, height: sh, rgba, song }))
}

/// Background poller: tells the UI thread whenever what's playing changes. `enabled` follows the
/// "Show now playing" setting; while it is off nothing is asked of Windows.
pub fn start(enabled: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        init_com();
        let mut mgr: Option<SessionManager> = None;
        // None until the first announcement: the UI needs to hear "nothing" once, too.
        let mut last: Option<Option<NowPlaying>> = None;
        let mut covers = CoverTracker::default();
        loop {
            let on = enabled.load(Ordering::Relaxed);
            if on && mgr.is_none() {
                mgr = manager().map_err(|e| log::warn!("media session unavailable: {e}")).ok();
            }
            let session = mgr.as_ref().filter(|_| on).and_then(|m| m.GetCurrentSession().ok());
            let next = session.as_ref().and_then(|s| {
                snapshot(s).unwrap_or_else(|e| {
                    log::debug!("media snapshot failed: {e}");
                    None
                })
            });
            let changed = last.as_ref() != Some(&next);
            let update = match (&next, &session) {
                (Some(n), Some(s)) if covers.should_fetch(&n.track_key) => {
                    let first_try = covers.tries == 0;
                    match cover(s, first_try) {
                        Ok(Some(c)) => {
                            covers.record(true);
                            Some(CoverUpdate::Set(c))
                        }
                        Ok(None) => {
                            covers.record(false);
                            changed.then_some(CoverUpdate::None)
                        }
                        Err(e) => {
                            if first_try {
                                log::warn!("media cover failed: {e}");
                            } else {
                                log::debug!("media cover retry failed: {e}");
                            }
                            covers.record(false);
                            changed.then_some(CoverUpdate::None)
                        }
                    }
                }
                (Some(_), _) => changed.then_some(CoverUpdate::Keep),
                (None, _) => {
                    covers.reset();
                    changed.then_some(CoverUpdate::None)
                }
            };
            if let Some(update) = update {
                last = Some(next.clone());
                if slint::invoke_from_event_loop(move || Island::with(|i| i.media_changed(next, update))).is_err() {
                    return; // the event loop is gone: the app is closing
                }
            }
            std::thread::sleep(POLL);
        }
    });
}

fn run(action: Action, lang: Language) -> Result<(), String> {
    init_com();
    let session = manager()
        .and_then(|m| m.GetCurrentSession())
        .map_err(|_| t(lang, "music.errNothing").to_string())?;
    let accepted = match action {
        Action::Toggle => session.TryTogglePlayPauseAsync(),
        Action::Next => session.TrySkipNextAsync(),
        Action::Previous => session.TrySkipPreviousAsync(),
    }
    .and_then(|op| op.join())
    .map_err(|e| e.to_string())?;
    if accepted { Ok(()) } else { Err(t(lang, "music.errRefused").to_string()) }
}

/// Play/pause, next or previous on the current session. Asks Windows on a worker thread (it can
/// take a moment); a refusal comes back to the island as a message.
pub fn control(action: Action, lang: Language) {
    std::thread::spawn(move || {
        if let Err(e) = run(action, lang) {
            let _ = slint::invoke_from_event_loop(move || Island::with(|i| i.media_error(e)));
        }
    });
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

    fn track(playing: bool) -> NowPlaying {
        NowPlaying {
            app: "Spotify".into(),
            title: "t".into(),
            artist: "a".into(),
            album: String::new(),
            playing,
            can_play_pause: true,
            can_next: true,
            can_previous: true,
            position_ms: 10_000,
            duration_ms: 200_000,
            position_at: 1_000_000,
            track_key: "k".into(),
        }
    }

    #[test]
    fn the_position_advances_only_while_playing_and_stays_in_the_song() {
        assert_eq!(live_position(&track(true), 1_005_000), 15_000);
        assert_eq!(live_position(&track(false), 1_005_000), 10_000);
        assert_eq!(live_position(&track(true), 9_000_000), 200_000, "never past the end");
        assert_eq!(live_position(&track(true), 0), 0, "a clock behind the report never goes negative");
        let live = NowPlaying { duration_ms: 0, ..track(true) };
        assert_eq!(live_position(&live, 1_005_000), 15_000, "a stream without a length just counts");
    }

    #[test]
    fn times_read_as_minutes_and_hours() {
        assert_eq!(format_time(0), "0:00");
        assert_eq!(format_time(187_000), "3:07");
        assert_eq!(format_time(3_723_000), "1:02:03");
        assert_eq!(format_time(-5), "0:00");
    }

    #[test]
    fn the_coarse_copy_averages_each_cell() {
        // 4x2: red | blue halves, reduced to 2x2 cells.
        let px: Vec<u8> = (0..8).flat_map(|i| if i % 4 < 2 { [200, 0, 0, 255] } else { [0, 0, 100, 255] }).collect();
        assert_eq!(downsample(&px, 4, 2, 2), [200, 0, 0, 255, 0, 0, 100, 255, 200, 0, 0, 255, 0, 0, 100, 255]);
        // Smaller than the grid: cells repeat pixels instead of reading past the picture.
        assert_eq!(downsample(&[9, 8, 7, 255], 1, 1, 2).len(), 16);
    }

    #[test]
    fn cover_tracker_retries_until_cover_arrives_or_limit_reached() {
        let mut c = CoverTracker::default();
        assert!(c.should_fetch("a"));
        c.record(true);
        assert!(!c.should_fetch("a"), "already got cover for track a");

        // Track b misses twice, then arrives on try #3.
        assert!(c.should_fetch("b"));
        c.record(false);
        assert!(c.should_fetch("b"));
        c.record(false);
        assert!(c.should_fetch("b"));
        c.record(true);
        assert!(!c.should_fetch("b"));

        // Track c keeps missing and stops after MAX_COVER_TRIES.
        for _ in 0..MAX_COVER_TRIES {
            assert!(c.should_fetch("c"));
            c.record(false);
        }
        assert!(!c.should_fetch("c"));

        // Reset allows re-fetching the same track after playback stops and resumes.
        c.reset();
        assert!(c.should_fetch("c"));
    }
}
