//! Lyrics, from a provider that is separate from Spotify (Spotify's API has no
//! lyrics, and its in-app lyrics are licensed to Spotify only).
//!
//! Order: a local `.lrc` file in the app's `lyrics` folder (fully the user's
//! own), then LRCLIB (lrclib.net, community-contributed, no API key), then
//! nothing. Off by default; the UI shows attribution and a rights notice.
//! Results (including "not found") are cached in SQLite so a song is looked up
//! once and still shows offline.

use std::path::{Path, PathBuf};

use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};

use crate::{
    db::Db,
    error::{tr, AppError, AppResult},
    settings::SettingsState,
};

const USER_AGENT: &str = concat!("KebyIsland/", env!("CARGO_PKG_VERSION"), " (Windows desktop app)");
const API: &str = "https://lrclib.net/api";
/// "Not found" is remembered this long before asking LRCLIB again.
const RETRY_MISSING_SECS: i64 = 7 * 24 * 3600;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Word {
    pub time_ms: i64,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub time_ms: i64,
    pub text: String,
    /// Per-word timing from enhanced LRC (`<mm:ss.xx>word`); empty when the
    /// source only times whole lines (the UI then estimates word timing).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<Word>,
}

/// Split enhanced-LRC text into plain text + timed words. Text without
/// `<mm:ss.xx>` stamps comes back unchanged with no words.
fn split_words(text: &str) -> (String, Vec<Word>) {
    let mut words = Vec::new();
    let mut plain = String::new();
    let mut rest = text;
    let mut pending: Option<i64> = None;
    while let Some(open) = rest.find('<') {
        let Some(close) = rest[open..].find('>') else { break };
        let chunk = &rest[..open];
        if let Some(t) = pending.take() {
            if !chunk.trim().is_empty() {
                words.push(Word { time_ms: t, text: chunk.trim().to_string() });
            }
        }
        plain.push_str(chunk);
        match stamp_ms(&rest[open + 1..open + close]) {
            Some(t) => pending = Some(t),
            None => plain.push_str(&rest[open..=open + close]), // not a stamp: keep it as text
        }
        rest = &rest[open + close + 1..];
    }
    if let Some(t) = pending {
        if !rest.trim().is_empty() {
            words.push(Word { time_ms: t, text: rest.trim().to_string() });
        }
    }
    plain.push_str(rest);
    (plain.split_whitespace().collect::<Vec<_>>().join(" "), words)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Local,
    Lrclib,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum Lyrics {
    /// `synced` empty means only plain text is available.
    Found { source: Source, synced: Vec<Line>, plain: String },
    Instrumental { source: Source },
    NotFound,
    Disabled,
}

pub struct LyricsState {
    client: reqwest::Client,
    pub folder: PathBuf,
}

// ---------- LRC ----------

/// Parse LRC text: `[mm:ss.xx]` stamps (several per line allowed), `[offset:±ms]`,
/// metadata tags ignored. Returns lines sorted by time.
pub fn parse_lrc(src: &str) -> Vec<Line> {
    let mut offset = 0i64;
    let mut out = Vec::new();
    for raw in src.lines() {
        let mut rest = raw.trim();
        let mut stamps = Vec::new();
        while let Some(end) = rest.strip_prefix('[').and_then(|r| r.find(']')) {
            let tag = &rest[1..=end];
            rest = rest[end + 2..].trim_start();
            if let Some(v) = tag.strip_prefix("offset:") {
                offset = v.trim().parse().unwrap_or(0);
            } else if let Some(ms) = stamp_ms(tag) {
                stamps.push(ms);
            }
        }
        let (text, words) = split_words(rest);
        for ms in stamps {
            out.push(Line { time_ms: ms, text: text.clone(), words: words.clone() });
        }
    }
    // LRC offset: positive means lyrics appear sooner.
    for l in &mut out {
        l.time_ms = (l.time_ms - offset).max(0);
        for w in &mut l.words {
            w.time_ms = (w.time_ms - offset).max(0);
        }
    }
    out.sort_by_key(|l| l.time_ms);
    out
}

/// "mm:ss", "mm:ss.xx" or "mm:ss.xxx" -> milliseconds.
fn stamp_ms(tag: &str) -> Option<i64> {
    let (m, s) = tag.split_once(':')?;
    let m: i64 = m.trim().parse().ok()?;
    let (sec, frac) = s.split_once('.').unwrap_or((s, "0"));
    let sec: i64 = sec.trim().parse().ok()?;
    if sec >= 60 || !frac.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let frac_ms = match frac.len() {
        0 => 0,
        1 => frac.parse::<i64>().ok()? * 100,
        2 => frac.parse::<i64>().ok()? * 10,
        _ => frac[..3].parse::<i64>().ok()?,
    };
    Some(m * 60_000 + sec * 1000 + frac_ms)
}

fn from_lrc_text(source: Source, synced: Option<&str>, plain: Option<&str>) -> Option<Lyrics> {
    let lines = synced.map(parse_lrc).unwrap_or_default();
    let plain = plain.map(str::trim).filter(|p| !p.is_empty()).map(String::from);
    if lines.is_empty() && plain.is_none() {
        return None;
    }
    let plain = plain.unwrap_or_else(|| lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n"));
    Some(Lyrics::Found { source, synced: lines, plain })
}

// ---------- local files ----------

/// Windows-safe file name part.
pub fn file_part(s: &str) -> String {
    s.chars().map(|c| if r#"<>:"/\|?*"#.contains(c) || c.is_control() { '_' } else { c }).collect::<String>().trim().trim_end_matches('.').to_string()
}

fn local(folder: &Path, artist: &str, title: &str) -> Option<Lyrics> {
    let names = [format!("{} - {}.lrc", file_part(artist), file_part(title)), format!("{}.lrc", file_part(title))];
    names.iter().find_map(|n| {
        let text = std::fs::read_to_string(folder.join(n)).ok()?;
        let synced = parse_lrc(&text);
        if synced.is_empty() {
            from_lrc_text(Source::Local, None, Some(&text))
        } else {
            from_lrc_text(Source::Local, Some(&text), None)
        }
    })
}

// ---------- LRCLIB ----------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LrclibTrack {
    #[serde(default)]
    duration: f64,
    #[serde(default)]
    instrumental: bool,
    plain_lyrics: Option<String>,
    synced_lyrics: Option<String>,
}

fn from_lrclib(t: &LrclibTrack) -> Option<Lyrics> {
    if t.instrumental {
        return Some(Lyrics::Instrumental { source: Source::Lrclib });
    }
    from_lrc_text(Source::Lrclib, t.synced_lyrics.as_deref(), t.plain_lyrics.as_deref())
}

/// Best search hit: within 3 s of the song's length, synced lyrics preferred.
fn pick(results: &[LrclibTrack], duration_s: f64) -> Option<&LrclibTrack> {
    let close = |t: &&LrclibTrack| duration_s <= 0.0 || (t.duration - duration_s).abs() <= 3.0;
    let usable = |t: &&LrclibTrack| t.instrumental || t.synced_lyrics.is_some() || t.plain_lyrics.is_some();
    results
        .iter()
        .filter(close)
        .filter(usable)
        .max_by_key(|t| t.synced_lyrics.as_ref().is_some_and(|s| !s.is_empty()))
}

async fn lrclib(client: &reqwest::Client, title: &str, artist: &str, album: &str, duration_s: f64) -> AppResult<Lyrics> {
    let net = |e: reqwest::Error| AppError::Invalid(if e.is_timeout() { tr("lyrics service didn't answer in time", "layanan lirik nggak merespons") } else { tr("no internet connection", "nggak ada koneksi internet") });
    let mut q = vec![("track_name", title.to_string()), ("artist_name", artist.to_string())];
    if !album.is_empty() {
        q.push(("album_name", album.to_string()));
    }
    if (1.0..=3600.0).contains(&duration_s) {
        q.push(("duration", format!("{}", duration_s.round())));
    }
    let res = client.get(format!("{API}/get")).query(&q).send().await.map_err(net)?;
    if res.status().is_success() {
        let t: LrclibTrack = res.json().await.map_err(|e| AppError::Invalid(e.to_string()))?;
        return Ok(from_lrclib(&t).unwrap_or(Lyrics::NotFound));
    }
    if res.status().as_u16() != 404 {
        return Err(AppError::Invalid(format!("{} ({})", tr("lyrics service error", "layanan lirik error"), res.status())));
    }
    // Exact match failed (album or duration differ): fall back to search.
    let res = client
        .get(format!("{API}/search"))
        .query(&[("track_name", title), ("artist_name", artist)])
        .send()
        .await
        .map_err(net)?;
    if !res.status().is_success() {
        return Ok(Lyrics::NotFound);
    }
    let hits: Vec<LrclibTrack> = res.json().await.unwrap_or_default();
    Ok(pick(&hits, duration_s).and_then(from_lrclib).unwrap_or(Lyrics::NotFound))
}

// ---------- cache ----------

fn cache_key(artist: &str, title: &str, duration_s: f64) -> String {
    format!("lyrics:{}|{}|{}", artist.to_lowercase(), title.to_lowercase(), duration_s.round())
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn cached(db: &Db, key: &str) -> Option<Lyrics> {
    let (json, at): (String, i64) = db
        .conn()
        .query_row("SELECT value, fetched_at FROM cache WHERE key = ?1", [key], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()
        .ok()
        .flatten()?;
    let l: Lyrics = serde_json::from_str(&json).ok()?;
    // Re-ask for songs that weren't found a while ago; LRCLIB keeps growing.
    (l != Lyrics::NotFound || now() - at < RETRY_MISSING_SECS).then_some(l)
}

fn store(db: &Db, key: &str, l: &Lyrics) {
    let Ok(json) = serde_json::to_string(l) else { return };
    if let Err(e) = db.conn().execute(
        "INSERT INTO cache (key, value, fetched_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, fetched_at = excluded.fetched_at",
        rusqlite::params![key, json, now()],
    ) {
        log::warn!("lyrics cache write failed: {e}");
    }
}

// ---------- setup + commands ----------

pub fn init(app: &AppHandle) -> AppResult<()> {
    let folder = app.path().app_data_dir()?.join("lyrics");
    std::fs::create_dir_all(&folder)?;
    let client = reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|e| AppError::Invalid(e.to_string()))?;
    app.manage(LyricsState { client, folder });
    Ok(())
}

#[tauri::command]
pub async fn lyrics_get(
    st: State<'_, LyricsState>,
    settings: State<'_, SettingsState>,
    db: State<'_, Db>,
    title: String,
    artist: String,
    album: String,
    duration_ms: i64,
) -> AppResult<Lyrics> {
    if !settings.get().lyrics_enabled {
        return Ok(Lyrics::Disabled);
    }
    let (title, artist) = (title.trim().to_string(), artist.trim().to_string());
    if title.is_empty() || artist.is_empty() {
        return Ok(Lyrics::NotFound);
    }
    // The user's own files always win and are never cached (they may edit them).
    if let Some(l) = local(&st.folder, &artist, &title) {
        return Ok(l);
    }
    let duration_s = duration_ms as f64 / 1000.0;
    let key = cache_key(&artist, &title, duration_s);
    if let Some(l) = cached(&db, &key) {
        return Ok(l);
    }
    let l = lrclib(&st.client, &title, &artist, album.trim(), duration_s).await?;
    store(&db, &key, &l);
    Ok(l)
}

/// Open the folder where the user can drop their own `.lrc` files.
#[tauri::command]
pub fn open_lyrics_folder(st: State<LyricsState>) -> AppResult<()> {
    std::process::Command::new("explorer.exe").arg(&st.folder).spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lrc_with_multi_stamps_offset_and_metadata() {
        let src = "[ar:Someone]\n[offset:500]\n[00:12.30]Hello\n[00:05.00][00:20.5]Chorus\n[01:02.345]  End  \nno stamp";
        let l = parse_lrc(src);
        let pairs: Vec<_> = l.iter().map(|x| (x.time_ms, x.text.as_str())).collect();
        assert_eq!(pairs, vec![(4500, "Chorus"), (11800, "Hello"), (20000, "Chorus"), (61845, "End")]);
        assert!(parse_lrc("[00:99.00]bad seconds\n[xx:10]bad").is_empty());
    }

    #[test]
    fn parses_enhanced_lrc_word_timing() {
        let l = parse_lrc("[00:10.00]<00:10.00>netes <00:10.60>eluhku <00:11.40>mili <00:11.90>deres");
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].text, "netes eluhku mili deres");
        let w: Vec<_> = l[0].words.iter().map(|w| (w.time_ms, w.text.as_str())).collect();
        assert_eq!(w, vec![(10000, "netes"), (10600, "eluhku"), (11400, "mili"), (11900, "deres")]);
        // Ordinary lines have no word timing, and stray "<...>" stays text.
        let plain = parse_lrc("[00:01.00]a <b> c");
        assert_eq!((plain[0].text.as_str(), plain[0].words.len()), ("a <b> c", 0));
    }

    #[test]
    fn plain_only_lyrics_still_found() {
        let l = from_lrc_text(Source::Lrclib, None, Some("line one\nline two")).unwrap();
        assert_eq!(l, Lyrics::Found { source: Source::Lrclib, synced: vec![], plain: "line one\nline two".into() });
        assert_eq!(from_lrc_text(Source::Lrclib, Some(""), Some("  ")), None);
    }

    #[test]
    fn picks_closest_synced_search_hit() {
        let t = |d: f64, synced: bool| LrclibTrack {
            duration: d,
            instrumental: false,
            plain_lyrics: Some("p".into()),
            synced_lyrics: synced.then(|| "[00:01.00]x".into()),
        };
        let hits = vec![t(200.0, true), t(181.0, false), t(182.0, true)];
        assert_eq!(pick(&hits, 180.0).map(|h| h.duration), Some(182.0));
        assert!(pick(&[t(300.0, true)], 180.0).is_none());
    }

    #[test]
    fn local_file_names_are_windows_safe() {
        assert_eq!(file_part("AC/DC: Live?"), "AC_DC_ Live_");
        assert_eq!(file_part("Song. "), "Song");
    }

    #[test]
    fn reads_local_lrc_before_anything_else() {
        let dir = std::env::temp_dir().join("keby-lyrics-test");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Artist - Title.lrc"), "[00:01.00]First\n[00:03.00]Second").unwrap();
        match local(&dir, "Artist", "Title") {
            Some(Lyrics::Found { source: Source::Local, synced, .. }) => assert_eq!(synced.len(), 2),
            other => panic!("unexpected {other:?}"),
        }
        assert!(local(&dir, "Nobody", "Nothing").is_none());
    }
}
