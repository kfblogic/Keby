//! What the island knows about the music, and how it reads on screen: the Music view's texts and
//! numbers (`view`), the rail's icons (`tabs`) and the Settings page's "Detected" row.

use slint::{Image, ModelRc, SharedString, VecModel};

use crate::{
    layout,
    lyrics::{self, Lyrics, LyricsState, Source},
    media::{format_time, live_position, NowPlaying},
    palette::Song,
    settings::{Language, Settings},
    strings::{t, tv},
    volume::Volume,
    LyricRow, MusicView, RailTab,
};

/// The latest word from the media poller.
#[derive(Default)]
pub struct MediaState {
    pub now: Option<NowPlaying>,
    pub cover: Option<Image>,
    /// The cover's colours (None without a cover).
    pub song: Option<Song>,
    /// The poller has reported at least once; before that the view says it is looking.
    pub loaded: bool,
    /// The last refusal from the player, shown under the controls.
    pub error: String,
    pub lyrics: LyricsState,
    pub lyrics_track: String,
    pub lyrics_gen: u64,
    pub volume: Option<Volume>,
    pub volume_err: bool,
}

impl MediaState {
    /// A song is playing and the feature is on: the resting pill shows it.
    pub fn playing(&self, s: &Settings) -> bool {
        s.music_enabled && self.now.as_ref().is_some_and(|n| n.playing)
    }

    /// The song's colours, while the island follows them.
    pub fn followed(&self, s: &Settings) -> Option<&Song> {
        if s.color_follow_music && self.playing(s) { self.song.as_ref() } else { None }
    }

    pub fn has_synced_lyrics(&self, s: &Settings) -> bool {
        s.lyrics_enabled && matches!(&self.lyrics, LyricsState::Loaded(Lyrics::Found { synced, .. }) if !synced.is_empty())
    }
}

/// "Artist", else the album, else `last`.
fn byline<'a>(n: &'a NowPlaying, last: &'a str) -> &'a str {
    [n.artist.as_str(), n.album.as_str(), last].into_iter().find(|s| !s.is_empty()).unwrap_or("")
}

fn fill_lyrics(v: &mut MusicView, lang: Language, m: &MediaState, n: &NowPlaying, pos: i64) {
    match &m.lyrics {
        LyricsState::Idle => {}
        LyricsState::Loading => {
            v.lyrics_status = "loading".into();
            v.lyrics_note = t(lang, "lyrics.loading").into();
        }
        LyricsState::Error(msg) => {
            v.lyrics_status = "error".into();
            v.lyrics_note = tv(lang, "lyrics.error", &[("message", msg)]).into();
        }
        LyricsState::Loaded(Lyrics::NotFound | Lyrics::Disabled) => {
            v.lyrics_status = "notFound".into();
            v.lyrics_note = t(lang, "lyrics.notFound").into();
        }
        LyricsState::Loaded(Lyrics::Instrumental { .. }) => {
            v.lyrics_status = "instrumental".into();
            v.lyrics_note = t(lang, "lyrics.instrumental").into();
        }
        LyricsState::Loaded(Lyrics::Found { source, synced, plain }) => {
            v.lyrics_status = "found".into();
            let mut rows = Vec::new();
            let mut active = -1i32;
            if synced.is_empty() {
                rows.push(LyricRow { text: t(lang, "lyrics.noSync").into(), kind: "meta".into(), ..LyricRow::default() });
                for line in plain.lines() {
                    let trimmed = line.trim();
                    let kind = if trimmed.is_empty() { "note" } else { "next" };
                    rows.push(LyricRow { text: trimmed.into(), kind: kind.into(), ..LyricRow::default() });
                }
            } else {
                let cur = lyrics::current_line(synced, pos);
                for (idx, line) in synced.iter().enumerate() {
                    let trimmed = line.text.trim();
                    if Some(idx) == cur {
                        active = idx as i32;
                        if trimmed.is_empty() {
                            rows.push(LyricRow { kind: "note".into(), ..LyricRow::default() });
                        } else {
                            let (sung, rest) = lyrics::split_sung(synced, idx, pos);
                            v.has_lyric_line = true;
                            v.lyric_sung = sung.clone().into();
                            v.lyric_rest = rest.clone().into();
                            v.lyric_sub = format!("{} · {}", byline(n, &n.app), n.title).into();
                            rows.push(LyricRow {
                                text: trimmed.into(),
                                sung: sung.into(),
                                rest: rest.into(),
                                kind: "current".into(),
                            });
                        }
                    } else if trimmed.is_empty() {
                        rows.push(LyricRow { kind: "note".into(), ..LyricRow::default() });
                    } else {
                        let kind = if cur.is_some_and(|c| idx < c) { "past" } else { "next" };
                        rows.push(LyricRow { text: trimmed.into(), kind: kind.into(), ..LyricRow::default() });
                    }
                }
            }
            let credit = t(lang, if *source == Source::Lrclib { "lyrics.fromLrclib" } else { "lyrics.fromLocal" });
            rows.push(LyricRow { text: credit.into(), kind: "meta".into(), ..LyricRow::default() });
            v.lyrics_rows = ModelRc::new(VecModel::from(rows));
            v.lyrics_active = active;
        }
    }
}

/// The Music view for the current state of things.
pub fn view(s: &Settings, m: &MediaState, now_ms: i64, lyrics_open: bool, k: f64) -> MusicView {
    let lang = s.language;
    let open = s.lyrics_enabled && lyrics_open;
    let mut v = MusicView {
        l_prev: t(lang, "music.previous").into(),
        l_toggle: String::new().into(),
        l_next: t(lang, "music.next").into(),
        l_lyrics_toggle: t(lang, if open { "lyrics.hide" } else { "lyrics.show" }).into(),
        lyrics_enabled: s.lyrics_enabled,
        lyrics_open: open,
        lyrics_width: layout::lyrics_width(k) as f32,
        lyrics_active: -1,
        ..MusicView::default()
    };
    let say = |key: &str| SharedString::from(t(lang, key));
    if !s.music_enabled {
        v.state = "off".into();
        v.empty_title = say("music.off");
        v.empty_action = say("common.turnOnInSettings");
        return v;
    }
    if !m.loaded {
        v.state = "looking".into();
        v.empty_title = say("music.looking");
        return v;
    }
    let Some(n) = &m.now else {
        v.state = "nothing".into();
        v.empty_title = say("music.nothing");
        v.empty_hint = say("music.nothingHint");
        return v;
    };
    let pos = live_position(n, now_ms);
    v.state = "playing".into();
    v.title = n.title.as_str().into();
    v.artist_line = format!("{} · {}", byline(n, t(lang, "music.unknownArtist")), n.app).into();
    v.sub = byline(n, &n.app).into();
    v.has_cover = m.cover.is_some();
    v.cover = m.cover.clone().unwrap_or_default();
    v.playing = n.playing;
    (v.can_toggle, v.can_prev, v.can_next) = (n.can_play_pause, n.can_previous, n.can_next);
    v.l_toggle = say(if n.playing { "music.pause" } else { "music.play" });
    if n.duration_ms > 0 {
        v.has_duration = true;
        v.progress = (pos as f64 / n.duration_ms as f64) as f32;
        v.position = format_time(pos).into();
        v.remaining = format!("-{}", format_time(n.duration_ms - pos)).into();
    }
    if s.lyrics_enabled {
        fill_lyrics(&mut v, lang, m, n, pos);
    }
    if let Some(vol) = m.volume {
        v.has_volume = true;
        v.volume_muted = vol.muted;
        v.volume = if vol.muted { 0.0 } else { vol.level.clamp(0.0, 1.0) };
        v.l_volume = t(lang, "music.volume").into();
        v.l_mute = t(lang, if vol.muted { "music.unmute" } else { "music.mute" }).into();
    } else if m.volume_err {
        v.volume_err = t(lang, "music.noAudio").into();
    }
    v.error = m.error.as_str().into();
    v
}

/// The views in the rail. Each feature adds its own.
pub fn tabs(lang: Language) -> ModelRc<RailTab> {
    let music = RailTab {
        id: 0,
        label: t(lang, "island.tab.music").into(),
        icon: "M9 18V5l11-2v13M3 18a3 3 0 1 0 6 0a3 3 0 1 0 -6 0M14 16a3 3 0 1 0 6 0a3 3 0 1 0 -6 0".into(),
    };
    let clipboard = RailTab {
        id: 1,
        label: t(lang, "island.tab.clipboard").into(),
        icon: "M8 4h8a1 1 0 0 1 1 1v2a1 1 0 0 1-1 1H8a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1zM7 6H6a2 2 0 0 0-2 2v11a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-1".into(),
    };
    let shelf = crate::shelf::rail_tab(lang);
    let calendar = RailTab {
        id: crate::tasks::TAB_CALENDAR,
        label: t(lang, "island.tab.calendar").into(),
        icon: "M6 5h12a2 2 0 0 1 2 2v11a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2zM4 10h16M8.5 3v4M15.5 3v4".into(),
    };
    let weather = crate::weather::rail_tab(lang, 4);
    let notify = crate::notify::rail_tab(lang);
    let timer = RailTab {
        id: crate::tasks::TAB_TIMER,
        label: t(lang, "island.tab.timer").into(),
        icon: "M12 6a7.5 7.5 0 1 0 0 15a7.5 7.5 0 1 0 0-15M12 9.5v4l2.5 1.5M9.5 2.5h5".into(),
    };
    let convert = crate::convert::rail_tab(lang);
    let claude = crate::claude::rail_tab(lang);
    let translate = crate::translate::rail_tab(lang);
    ModelRc::new(VecModel::from(vec![music, clipboard, shelf, calendar, weather, notify, timer, convert, claude, translate]))
}

/// Settings > Music > "Detected": what is playing (the hint) and where (the value).
pub fn detected(lang: Language, m: &MediaState) -> (String, String) {
    let Some(n) = &m.now else {
        let hint = t(lang, if m.loaded { "set.nothingPlaying" } else { "set.lookingPlayer" });
        return (hint.into(), t(lang, "set.none").into());
    };
    let hint = if n.artist.is_empty() { n.title.clone() } else { format!("{} — {}", n.title, n.artist) };
    let state = t(lang, if n.playing { "set.playing" } else { "set.paused" });
    (hint, format!("{} · {}", n.app, state))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Language::{En, Id};
    use slint::Model;

    fn track(playing: bool) -> NowPlaying {
        NowPlaying {
            app: "Spotify".into(),
            title: "Netes".into(),
            artist: "Hindia".into(),
            album: "Menari".into(),
            playing,
            can_play_pause: true,
            can_next: true,
            can_previous: false,
            position_ms: 60_000,
            duration_ms: 240_000,
            position_at: 5_000,
            track_key: "k".into(),
        }
    }

    fn state(now: Option<NowPlaying>) -> MediaState {
        MediaState { now, loaded: true, ..MediaState::default() }
    }

    #[test]
    fn the_view_says_why_there_is_nothing_to_show() {
        let on = Settings::default();
        let off = Settings { music_enabled: false, ..on.clone() };
        let v = view(&off, &state(None), 0, false, 1.0);
        assert_eq!((v.state.as_str(), v.empty_title.as_str(), v.empty_action.as_str()), ("off", "Now playing is off", "Turn on in Settings"));
        assert_eq!(view(&on, &MediaState::default(), 0, false, 1.0).state, "looking");
        let v = view(&on, &state(None), 0, false, 1.0);
        assert_eq!((v.state.as_str(), v.empty_title.as_str()), ("nothing", "Nothing playing"));
        assert!(v.empty_hint.contains("Spotify") && v.empty_action.is_empty());
        // In Indonesian too.
        assert_eq!(view(&Settings { language: Id, ..on }, &state(None), 0, false, 1.0).empty_title, "Nggak ada yang diputar");
    }

    #[test]
    fn a_song_shows_its_lines_progress_and_what_the_player_allows() {
        let s = Settings::default();
        let v = view(&s, &state(Some(track(true))), 15_000, false, 1.0);
        assert_eq!((v.state.as_str(), v.title.as_str(), v.artist_line.as_str(), v.sub.as_str()), ("playing", "Netes", "Hindia · Spotify", "Hindia"));
        // Position 60 s + 10 s since the report = 70 s of 240 s.
        assert_eq!((v.position.as_str(), v.remaining.as_str()), ("1:10", "-2:50"));
        assert!((v.progress - 70.0 / 240.0).abs() < 1e-6 && v.has_duration);
        assert_eq!((v.can_toggle, v.can_prev, v.can_next, v.l_toggle.as_str()), (true, false, true, "Pause"));
        // Paused: the position stays where the player left it.
        let v = view(&s, &state(Some(track(false))), 15_000, false, 1.0);
        assert_eq!((v.position.as_str(), v.l_toggle.as_str()), ("1:00", "Play"));
    }

    #[test]
    fn the_byline_falls_back_to_the_album_then_the_player() {
        let s = Settings::default();
        let no_artist = NowPlaying { artist: String::new(), ..track(true) };
        assert_eq!(view(&s, &state(Some(no_artist.clone())), 0, false, 1.0).sub, "Menari");
        let bare = NowPlaying { album: String::new(), ..no_artist };
        let v = view(&s, &state(Some(bare)), 0, false, 1.0);
        assert_eq!((v.sub.as_str(), v.artist_line.as_str()), ("Spotify", "Unknown artist · Spotify"));
        let live = NowPlaying { duration_ms: 0, ..track(true) };
        assert!(!view(&s, &state(Some(live)), 0, false, 1.0).has_duration, "no length, no progress row");
    }

    #[test]
    fn synced_lyrics_drive_the_pill_and_panel_rows() {
        let s = Settings { lyrics_enabled: true, ..Settings::default() };
        let mut m = state(Some(track(true)));
        m.lyrics = LyricsState::Loaded(Lyrics::Found {
            source: Source::Lrclib,
            synced: lyrics::parse_lrc("[00:50.00]First line\n[01:05.00]<01:05.00>Netes <01:08.00>eluhku\n[01:20.00]Third line"),
            plain: String::new(),
        });
        assert!(m.has_synced_lyrics(&s));
        // At 15_000 (5_000 + 10_000), pos is 70_000 ms (01:10.00): row 1 is current, both words sung.
        let v = view(&s, &m, 15_000, true, 1.0);
        assert!(v.lyrics_enabled && v.lyrics_open && v.has_lyric_line);
        assert_eq!(v.lyric_sung, "Netes eluhku");
        assert_eq!(v.lyric_rest, "");
        assert_eq!(v.lyric_sub, "Hindia · Netes");
        assert_eq!(v.lyrics_active, 1);
        assert_eq!(v.lyrics_rows.row_count(), 4);
        assert_eq!(v.lyrics_rows.row_data(0).unwrap().kind, "past");
        assert_eq!(v.lyrics_rows.row_data(1).unwrap().kind, "current");
        assert_eq!(v.lyrics_rows.row_data(2).unwrap().kind, "next");
        assert_eq!((v.lyrics_rows.row_data(3).unwrap().kind.as_str(), v.lyrics_rows.row_data(3).unwrap().text.as_str()), ("meta", "Lyrics from LRCLIB"));
    }

    #[test]
    fn untimed_and_status_lyrics_states_show_notes() {
        let s = Settings { lyrics_enabled: true, ..Settings::default() };
        let mut m = state(Some(track(true)));
        m.lyrics = LyricsState::Loading;
        assert_eq!(view(&s, &m, 5_000, true, 1.0).lyrics_status, "loading");

        m.lyrics = LyricsState::Error("timeout".into());
        let err = view(&s, &m, 5_000, true, 1.0);
        assert_eq!(err.lyrics_status, "error");
        assert!(err.lyrics_note.contains("timeout"));

        m.lyrics = LyricsState::Loaded(Lyrics::Instrumental { source: Source::Lrclib });
        assert_eq!(view(&s, &m, 5_000, true, 1.0).lyrics_status, "instrumental");

        m.lyrics = LyricsState::Loaded(Lyrics::NotFound);
        assert_eq!(view(&s, &m, 5_000, true, 1.0).lyrics_status, "notFound");

        m.lyrics = LyricsState::Loaded(Lyrics::Found { source: Source::Local, synced: vec![], plain: "Line A\nLine B".into() });
        let untimed = view(&s, &m, 5_000, true, 1.0);
        assert_eq!(untimed.lyrics_status, "found");
        assert!(!untimed.has_lyric_line);
        assert_eq!(untimed.lyrics_rows.row_data(0).unwrap().kind, "meta");
        assert_eq!(untimed.lyrics_rows.row_data(3).unwrap().text, "Lyrics from your .lrc file");
    }

    #[test]
    fn the_pill_shows_a_song_only_while_it_plays_and_the_feature_is_on() {
        let s = Settings::default();
        assert!(state(Some(track(true))).playing(&s));
        assert!(!state(Some(track(false))).playing(&s));
        assert!(!state(Some(track(true))).playing(&Settings { music_enabled: false, ..s.clone() }));
        // The song's colours are followed only while it plays and the setting is on.
        let mut m = state(Some(track(true)));
        m.song = Some(Song { tint: [1, 2, 3], pair: None });
        assert!(m.followed(&s).is_some());
        assert!(m.followed(&Settings { color_follow_music: false, ..s.clone() }).is_none());
        m.now = Some(track(false));
        assert!(m.followed(&s).is_none());
    }

    #[test]
    fn the_detected_row_reads_in_both_languages() {
        assert_eq!(detected(En, &MediaState::default()), ("Looking for a player…".into(), "None".into()));
        assert_eq!(detected(En, &state(None)).0, "Nothing playing right now. Start music in any app.");
        assert_eq!(detected(En, &state(Some(track(true)))), ("Netes — Hindia".into(), "Spotify · Playing".into()));
        assert_eq!(detected(Id, &state(Some(track(false)))).1, "Spotify · Dijeda");
    }

    #[test]
    fn the_rail_has_the_music_tab_with_its_label() {
        let tabs = tabs(Id);
        assert_eq!(tabs.row_count(), 10);
        assert_eq!(tabs.row_data(0).unwrap().label.as_str(), "Musik");
        assert_eq!(tabs.row_data(1).unwrap().label.as_str(), "Clipboard");
        assert_eq!(tabs.row_data(2).unwrap().label.as_str(), "Shelf");
        assert_eq!(tabs.row_data(3).unwrap().label.as_str(), "Kalender");
        assert_eq!(tabs.row_data(4).unwrap().label.as_str(), "Cuaca");
        assert_eq!(tabs.row_data(5).unwrap().label.as_str(), "Notifikasi");
        assert_eq!(tabs.row_data(6).unwrap().label.as_str(), "Timer");
        assert_eq!(tabs.row_data(7).unwrap().label.as_str(), "Konversi");
        assert_eq!(tabs.row_data(8).unwrap().label.as_str(), "Claude");
        assert_eq!(tabs.row_data(9).unwrap().label.as_str(), "Terjemah");
    }

    #[test]
    fn volume_fields_reflect_level_mute_and_missing_device() {
        let s = Settings::default();
        let mut m = state(Some(track(true)));
        m.volume = Some(Volume { level: 0.65, muted: false });
        let v = view(&s, &m, 5_000, false, 1.0);
        assert!(v.has_volume && !v.volume_muted);
        assert!((v.volume - 0.65).abs() < 1e-6);
        assert_eq!(v.l_mute, "Mute");

        m.volume = Some(Volume { level: 0.65, muted: true });
        let vm = view(&Settings { language: Id, ..s.clone() }, &m, 5_000, false, 1.0);
        assert!(vm.has_volume && vm.volume_muted && vm.volume == 0.0);
        assert_eq!(vm.l_mute, "Nyalain suara");

        m.volume = None;
        m.volume_err = true;
        let ve = view(&s, &m, 5_000, false, 1.0);
        assert!(!ve.has_volume && ve.volume_err == "No audio device");
    }
}
