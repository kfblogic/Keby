//! Synced and plain lyrics, separate from Spotify.
//!
//! Order: a local `.lrc` file in `%APPDATA%\com.keby.island\lyrics` (never cached), then the
//! shared SQLite `cache` table, then LRCLIB (`lrclib.net`). Port of `src-tauri/src/lyrics.rs`
//! and `src/lib/useLyrics.ts`.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};

use crate::{
    db::Db,
    http::{self, HttpError},
    island::Island,
    settings::Language,
    strings::t,
};

const USER_AGENT: &str = concat!("KebyIsland/", env!("CARGO_PKG_VERSION"), " (Windows desktop app)");
const HOST: &str = "lrclib.net";
const TIMEOUT_MS: i32 = 10_000;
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
    /// Per-word timing from enhanced LRC (`<mm:ss.xx>word`); empty when the source only times whole lines.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<Word>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Local,
    Lrclib,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum Lyrics {
    Found { source: Source, synced: Vec<Line>, plain: String },
    Instrumental { source: Source },
    NotFound,
    Disabled,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub enum LyricsState {
    #[default]
    Idle,
    Loading,
    Error(String),
    Loaded(Lyrics),
}

// ---------- LRC ----------

/// Split enhanced-LRC text into plain text + timed words. Text without `<mm:ss.xx>` stamps comes
/// back unchanged with no words.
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
            None => plain.push_str(&rest[open..=open + close]),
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

/// Parse LRC text: `[mm:ss.xx]` stamps (several per line allowed), `[offset:±ms]`, metadata tags
/// ignored. Returns lines sorted by time.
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

pub fn folder() -> PathBuf {
    crate::paths::data_dir().join("lyrics")
}

pub fn open_folder() -> Result<(), String> {
    let dir = folder();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::process::Command::new("explorer.exe").arg(&dir).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

pub fn local(folder: &Path, artist: &str, title: &str) -> Option<Lyrics> {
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

fn lrclib(title: &str, artist: &str, album: &str, duration_s: f64, lang: Language) -> Result<Lyrics, String> {
    let net = |e: HttpError| match e {
        HttpError::Timeout => t(lang, "lyrics.errTimeout").to_string(),
        HttpError::Network(_) => t(lang, "lyrics.errNet").to_string(),
    };
    let dur;
    let mut q = vec![("track_name", title), ("artist_name", artist)];
    if !album.is_empty() {
        q.push(("album_name", album));
    }
    if (1.0..=3600.0).contains(&duration_s) {
        dur = format!("{}", duration_s.round());
        q.push(("duration", &dur));
    }
    let res = http::get_https(HOST, &format!("/api/get?{}", http::encode_query(&q)), USER_AGENT, TIMEOUT_MS).map_err(net)?;
    if (200..300).contains(&res.status) {
        let track: LrclibTrack = serde_json::from_slice(&res.body).map_err(|e| e.to_string())?;
        return Ok(from_lrclib(&track).unwrap_or(Lyrics::NotFound));
    }
    if res.status != 404 {
        return Err(format!("{} ({})", t(lang, "lyrics.errService"), res.status));
    }
    let search_q = http::encode_query(&[("track_name", title), ("artist_name", artist)]);
    let res = http::get_https(HOST, &format!("/api/search?{search_q}"), USER_AGENT, TIMEOUT_MS).map_err(net)?;
    if !(200..300).contains(&res.status) {
        return Ok(Lyrics::NotFound);
    }
    let hits: Vec<LrclibTrack> = serde_json::from_slice(&res.body).unwrap_or_default();
    Ok(pick(&hits, duration_s).and_then(from_lrclib).unwrap_or(Lyrics::NotFound))
}

// ---------- cache ----------

fn cache_key(artist: &str, title: &str, duration_s: f64) -> String {
    format!("lyrics:{}|{}|{}", artist.to_lowercase(), title.to_lowercase(), duration_s.round())
}

fn now_secs() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn cached(db: &Db, key: &str) -> Option<Lyrics> {
    let (json, at): (String, i64) = db
        .conn()
        .query_row("SELECT value, fetched_at FROM cache WHERE key = ?1", [key], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()
        .ok()
        .flatten()?;
    let l: Lyrics = serde_json::from_str(&json).ok()?;
    (l != Lyrics::NotFound || now_secs() - at < RETRY_MISSING_SECS).then_some(l)
}

fn store(db: &Db, key: &str, l: &Lyrics) {
    let Ok(json) = serde_json::to_string(l) else { return };
    if let Err(e) = db.conn().execute(
        "INSERT INTO cache (key, value, fetched_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, fetched_at = excluded.fetched_at",
        rusqlite::params![key, json, now_secs()],
    ) {
        log::warn!("lyrics cache write failed: {e}");
    }
}

pub fn fetch(folder: &Path, db: Option<&Db>, title: &str, artist: &str, album: &str, duration_ms: i64, lang: Language) -> Result<Lyrics, String> {
    let (title, artist) = (title.trim(), artist.trim());
    if title.is_empty() || artist.is_empty() {
        return Ok(Lyrics::NotFound);
    }
    if let Some(l) = local(folder, artist, title) {
        return Ok(l);
    }
    let duration_s = duration_ms as f64 / 1000.0;
    let key = cache_key(artist, title, duration_s);
    if let Some(l) = db.and_then(|db| cached(db, &key)) {
        return Ok(l);
    }
    let l = lrclib(title, artist, album.trim(), duration_s, lang)?;
    if let Some(db) = db {
        store(db, &key, &l);
    }
    Ok(l)
}

#[allow(clippy::too_many_arguments)]
pub fn fetch_async(
    db: Option<Arc<Db>>,
    track_key: String,
    title: String,
    artist: String,
    album: String,
    duration_ms: i64,
    lang: Language,
    gen: u64,
) {
    std::thread::spawn(move || {
        let res = fetch(&folder(), db.as_deref(), &title, &artist, &album, duration_ms, lang);
        let _ = slint::invoke_from_event_loop(move || Island::with(|i| i.lyrics_loaded(track_key, gen, res)));
    });
}

// ---------- timing & karaoke ----------

/// Index of the line being sung at `pos_ms` (`None` before the first line).
pub fn current_line(lines: &[Line], pos_ms: i64) -> Option<usize> {
    if lines.is_empty() {
        return None;
    }
    let mut lo = 0usize;
    let mut hi = lines.len() - 1;
    let mut ans = None;
    while lo <= hi {
        let mid = (lo + hi) >> 1;
        if lines[mid].time_ms <= pos_ms {
            ans = Some(mid);
            lo = mid + 1;
        } else if mid == 0 {
            break;
        } else {
            hi = mid - 1;
        }
    }
    ans
}

pub fn line_words(lines: &[Line], i: usize) -> Vec<&str> {
    let Some(line) = lines.get(i) else { return Vec::new() };
    if line.words.is_empty() {
        line.text.split_whitespace().collect()
    } else {
        line.words.iter().map(|w| w.text.as_str()).collect()
    }
}

/// Number of words in `lines[i]` already sung at `pos_ms`. Exact when `words` has timestamps,
/// otherwise spread across the line by word character count (`src/lib/useLyrics.ts`).
pub fn sung_count(lines: &[Line], i: usize, pos_ms: i64) -> usize {
    let Some(line) = lines.get(i) else { return 0 };
    if !line.words.is_empty() {
        return line.words.iter().filter(|w| w.time_ms <= pos_ms).count();
    }
    let words: Vec<&str> = line.text.split_whitespace().collect();
    let chars: usize = words.iter().map(|w| w.chars().count()).sum();
    if chars == 0 {
        return 0;
    }
    let next = lines.get(i + 1).map_or(line.time_ms + 6000, |l| l.time_ms);
    let gap = (next - line.time_ms).max(0) as f64;
    let sing_ms = (gap * 0.85).min((chars as f64 * 140.0).max(900.0));
    let elapsed = (pos_ms - line.time_ms) as f64;
    let mut count = 0usize;
    let mut before = 0usize;
    for w in words {
        if elapsed >= (before as f64 / chars as f64) * sing_ms {
            count += 1;
        }
        before += w.chars().count();
    }
    count
}

/// Splits line `i` into `(sung, rest)`. When both parts are non-empty, `rest` starts with a space
/// so adjacent `Text` spans read as one continuous sentence.
pub fn split_sung(lines: &[Line], i: usize, pos_ms: i64) -> (String, String) {
    let words = line_words(lines, i);
    if words.is_empty() {
        return (String::new(), String::new());
    }
    let n = sung_count(lines, i, pos_ms).min(words.len());
    let sung = words[..n].join(" ");
    let rest_raw = words[n..].join(" ");
    let rest = if !sung.is_empty() && !rest_raw.is_empty() { format!(" {rest_raw}") } else { rest_raw };
    (sung, rest)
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
    fn local_file_names_are_windows_safe_and_priority_works() {
        assert_eq!(file_part("AC/DC: Live?"), "AC_DC_ Live_");
        assert_eq!(file_part("Song. "), "Song");
        let dir = std::env::temp_dir().join(format!("keby-native-lyrics-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Artist - Title.lrc"), "[00:01.00]First\n[00:03.00]Second").unwrap();
        match local(&dir, "Artist", "Title") {
            Some(Lyrics::Found { source: Source::Local, synced, .. }) => assert_eq!(synced.len(), 2),
            other => panic!("unexpected {other:?}"),
        }
        assert!(local(&dir, "Nobody", "Nothing").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn karaoke_timing_handles_exact_and_estimated_words() {
        let enhanced = parse_lrc("[00:10.00]<00:10.00>netes <00:10.60>eluhku <00:11.40>mili");
        assert_eq!(current_line(&enhanced, 9999), None);
        assert_eq!(current_line(&enhanced, 10000), Some(0));
        assert_eq!(split_sung(&enhanced, 0, 10000), ("netes".into(), " eluhku mili".into()));
        assert_eq!(split_sung(&enhanced, 0, 10700), ("netes eluhku".into(), " mili".into()));
        assert_eq!(split_sung(&enhanced, 0, 12000), ("netes eluhku mili".into(), String::new()));

        let plain = parse_lrc("[00:00.00]one two three\n[00:05.00]next");
        assert_eq!(sung_count(&plain, 0, 0), 1);
        assert_eq!(sung_count(&plain, 0, 2000), 3);
    }

    #[test]
    fn sqlite_cache_roundtrip_matches_tauri_schema() {
        let db = crate::db::memory();
        let l = Lyrics::Found {
            source: Source::Lrclib,
            synced: parse_lrc("[00:01.00]Hello world"),
            plain: "Hello world".into(),
        };
        let key = cache_key("Hindia", "Netes", 214.0);
        store(&db, &key, &l);
        assert_eq!(cached(&db, &key), Some(l));
        // Exact JSON shape matches Tauri's `#[serde(tag = "status", rename_all = "camelCase")]`.
        let raw: String = db.conn().query_row("SELECT value FROM cache WHERE key = ?1", [&key], |r| r.get(0)).unwrap();
        assert!(raw.contains(r#""status":"found""#) && raw.contains(r#""source":"lrclib""#));
    }
}
