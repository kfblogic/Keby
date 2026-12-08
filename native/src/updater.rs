//! Native auto-updater backed by GitHub Releases (`latest.json`) and Minisign verification.
//!
//! Downloads are fetched over HTTPS via Windows' WinHTTP and verified against the embedded
//! Minisign public key BEFORE a single byte is written to disk or executed. Nothing installs
//! automatically: the startup check only notifies the pill, and installation runs only when the
//! user explicitly clicks "Install and restart" in Settings -> About.

use std::{
    collections::HashMap,
    ffi::c_void,
    path::{Path, PathBuf},
    time::Duration,
};

use minisign_verify::{PublicKey, Signature};
use serde::Deserialize;
use windows::{
    core::{w, PCWSTR},
    Win32::Networking::WinHttp::{
        WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData,
        WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts, ERROR_WINHTTP_TIMEOUT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
        WINHTTP_FLAG_SECURE, WINHTTP_QUERY_CONTENT_LENGTH, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
    },
};

use crate::{
    settings::Language,
    strings::{t, tv},
    UpdaterView,
};

/// Same release endpoint and Minisign public key as `src-tauri/tauri.conf.json`, so existing
/// releases published to `kfblogic/Keby` work seamlessly across the migration.
pub const ENDPOINT: &str = "https://github.com/kfblogic/Keby/releases/latest/download/latest.json";
pub const PUBKEY_B64: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDM1OUQ2MTc1MjdDRUM2QTkKUldTcHhzNG5kV0dkTlJOSWI2ajNMOTNwRUhGWFZ4OVVabTVEWW03Nnh3SWltNG1rYkhnZW1EYVgK";
pub const PLATFORM_KEY: &str = "windows-x86_64";

const STARTUP_DELAY: Duration = Duration::from_secs(30);
const USER_AGENT: &str = concat!("KebyIsland/", env!("CARGO_PKG_VERSION"));
const MANIFEST_TIMEOUT_MS: i32 = 15_000;
const DOWNLOAD_TIMEOUT_MS: i32 = 120_000;
const MAX_MANIFEST_BYTES: usize = 256 * 1024;
const MAX_INSTALLER_BYTES: usize = 128 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Manifest {
    pub version: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub pub_date: String,
    pub platforms: HashMap<String, PlatformAsset>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PlatformAsset {
    pub signature: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub notes: String,
    pub pub_date: String,
    pub url: String,
    pub signature: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Phase {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(Release),
    Downloading {
        version: String,
        percent: Option<u8>,
    },
    Installing {
        version: String,
    },
    Error(String),
}

#[derive(Debug, Clone)]
pub enum UpdaterMsg {
    CheckResult { silent: bool, result: Result<Option<Release>, String> },
    DownloadProgress { version: String, percent: Option<u8> },
    ReadyToInstall { version: String, installer_path: PathBuf },
    InstallFailed(String),
}

#[derive(Debug, Clone, Default)]
pub struct UpdaterState {
    pub phase: Phase,
}

impl UpdaterState {
    /// Transitions to `Checking`. Returns `false` if a check or install is already in flight.
    pub fn begin_check(&mut self) -> bool {
        if matches!(self.phase, Phase::Checking | Phase::Downloading { .. } | Phase::Installing { .. }) {
            return false;
        }
        self.phase = Phase::Checking;
        true
    }

    /// Transitions from `Available` to `Downloading` and returns the release to download.
    pub fn begin_install(&mut self) -> Option<Release> {
        let release = match &self.phase {
            Phase::Available(r) => r.clone(),
            _ => return None,
        };
        self.phase = Phase::Downloading { version: release.version.clone(), percent: Some(0) };
        Some(release)
    }

    /// Applies a background message. Returns a pill toast text when a quiet startup check discovers
    /// a newer release.
    pub fn apply(&mut self, msg: UpdaterMsg, lang: Language) -> Option<String> {
        match msg {
            UpdaterMsg::CheckResult { silent, result } => match result {
                Ok(Some(release)) => {
                    let version = release.version.clone();
                    self.phase = Phase::Available(release);
                    silent.then(|| tv(lang, "toast.update", &[("version", &version)]))
                }
                Ok(None) => {
                    if !silent {
                        self.phase = Phase::UpToDate;
                    }
                    None
                }
                Err(err) => {
                    if silent {
                        log::info!("update check: {err}");
                    } else {
                        self.phase = Phase::Error(err);
                    }
                    None
                }
            },
            UpdaterMsg::DownloadProgress { version, percent } => {
                self.phase = Phase::Downloading { version, percent };
                None
            }
            UpdaterMsg::ReadyToInstall { version, .. } => {
                self.phase = Phase::Installing { version };
                None
            }
            UpdaterMsg::InstallFailed(err) => {
                self.phase = Phase::Error(err);
                None
            }
        }
    }

    /// Renders the Settings -> About updater card view for `lang`.
    pub fn view(&self, lang: Language) -> UpdaterView {
        let title = t(lang, "set.update").into();
        match &self.phase {
            Phase::Idle => UpdaterView {
                phase: "idle".into(),
                title,
                hint: t(lang, "set.updateHint").into(),
                button_label: t(lang, "set.updateCheck").into(),
                can_check: true,
                can_install: false,
                error: "".into(),
                notes: "".into(),
            },
            Phase::Checking => UpdaterView {
                phase: "checking".into(),
                title,
                hint: t(lang, "set.updateHint").into(),
                button_label: t(lang, "set.updateChecking").into(),
                can_check: false,
                can_install: false,
                error: "".into(),
                notes: "".into(),
            },
            Phase::UpToDate => UpdaterView {
                phase: "up-to-date".into(),
                title,
                hint: t(lang, "set.updateNone").into(),
                button_label: t(lang, "set.updateCheck").into(),
                can_check: true,
                can_install: false,
                error: "".into(),
                notes: "".into(),
            },
            Phase::Available(rel) => UpdaterView {
                phase: "available".into(),
                title,
                hint: tv(lang, "set.updateAvailable", &[("version", &rel.version)]).into(),
                button_label: t(lang, "set.updateInstall").into(),
                can_check: false,
                can_install: true,
                error: "".into(),
                notes: rel.notes.trim().into(),
            },
            Phase::Downloading { percent, .. } => {
                let label = match percent {
                    Some(p) => tv(lang, "set.updateDownloadingPct", &[("pct", &p.to_string())]),
                    None => t(lang, "set.updateDownloading").to_string(),
                };
                UpdaterView {
                    phase: "downloading".into(),
                    title,
                    hint: t(lang, "set.updateHint").into(),
                    button_label: label.into(),
                    can_check: false,
                    can_install: false,
                    error: "".into(),
                    notes: "".into(),
                }
            }
            Phase::Installing { .. } => UpdaterView {
                phase: "installing".into(),
                title,
                hint: t(lang, "set.updateHint").into(),
                button_label: t(lang, "set.updateInstalling").into(),
                can_check: false,
                can_install: false,
                error: "".into(),
                notes: "".into(),
            },
            Phase::Error(err) => UpdaterView {
                phase: "error".into(),
                title,
                hint: t(lang, "set.updateHint").into(),
                button_label: t(lang, "set.updateCheck").into(),
                can_check: true,
                can_install: false,
                error: tv(lang, "set.updateFailed", &[("error", err)]).into(),
                notes: "".into(),
            },
        }
    }
}

/// Quiet startup check: waits 30 s, skipped in debug builds, never installs automatically.
pub fn start(on_msg: fn(UpdaterMsg)) {
    if cfg!(debug_assertions) {
        return;
    }
    let _ = std::thread::Builder::new().name("keby-updater-startup".into()).spawn(move || {
        std::thread::sleep(STARTUP_DELAY);
        let result = check_for_update(env!("CARGO_PKG_VERSION"));
        let _ = slint::invoke_from_event_loop(move || on_msg(UpdaterMsg::CheckResult { silent: true, result }));
    });
}

/// User-triggered update check from Settings -> About.
pub fn check_async(on_msg: fn(UpdaterMsg)) {
    let _ = std::thread::Builder::new().name("keby-updater-check".into()).spawn(move || {
        let result = check_for_update(env!("CARGO_PKG_VERSION"));
        let _ = slint::invoke_from_event_loop(move || on_msg(UpdaterMsg::CheckResult { silent: false, result }));
    });
}

/// User-triggered download, signature verification, and staging to `%TEMP%`.
/// On success, delivers `ReadyToInstall` so the UI thread can launch the installer and exit cleanly.
pub fn install_async(release: Release, on_msg: fn(UpdaterMsg)) {
    let _ = std::thread::Builder::new().name("keby-updater-install".into()).spawn(move || {
        let version = release.version.clone();
        let mut last_pct: Option<u8> = None;
        let downloaded = download_https(&release.url, DOWNLOAD_TIMEOUT_MS, MAX_INSTALLER_BYTES, |got, total| {
            let pct = total.and_then(|t| if t > 0 { Some(((got.saturating_mul(100)) / t).min(100) as u8) } else { None });
            let should_send = match (last_pct, pct) {
                (None, Some(_)) => true,
                (Some(prev), Some(curr)) => curr >= prev.saturating_add(5) || curr == 100,
                _ => false,
            };
            if should_send {
                last_pct = pct;
                let v = version.clone();
                let _ = slint::invoke_from_event_loop(move || on_msg(UpdaterMsg::DownloadProgress { version: v, percent: pct }));
            }
        });
        let bytes = match downloaded {
            Ok(b) => b,
            Err(e) => {
                let _ = slint::invoke_from_event_loop(move || on_msg(UpdaterMsg::InstallFailed(e)));
                return;
            }
        };
        let dir = std::env::temp_dir();
        match write_verified_installer(&dir, &release.version, PUBKEY_B64, &release.signature, &bytes) {
            Ok(installer_path) => {
                let _ = slint::invoke_from_event_loop(move || on_msg(UpdaterMsg::ReadyToInstall { version, installer_path }));
            }
            Err(e) => {
                let _ = slint::invoke_from_event_loop(move || on_msg(UpdaterMsg::InstallFailed(e)));
            }
        }
    });
}

/// Fetches `ENDPOINT` and returns `Some(Release)` if the remote version is newer than `current_version`.
pub fn check_for_update(current_version: &str) -> Result<Option<Release>, String> {
    let bytes = match download_https(ENDPOINT, MANIFEST_TIMEOUT_MS, MAX_MANIFEST_BYTES, |_, _| {}) {
        Ok(b) => b,
        // Repo has no published GitHub Release yet: treat 404 as up to date instead of an error.
        Err(e) if is_no_release_error(&e) => return Ok(None),
        Err(e) => return Err(e),
    };
    let release = parse_manifest(&bytes)?;
    if is_newer(&release.version, current_version)? {
        Ok(Some(release))
    } else {
        Ok(None)
    }
}

fn is_no_release_error(err: &str) -> bool {
    err.trim() == "HTTP 404"
}

/// Parses a Tauri-compatible `latest.json` manifest and extracts the `windows-x86_64` release asset.
pub fn parse_manifest(bytes: &[u8]) -> Result<Release, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "manifest is not valid UTF-8".to_string())?;
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let manifest: Manifest = serde_json::from_str(text).map_err(|e| format!("invalid update manifest: {e}"))?;
    // Validate semver early so malformed manifests fail cleanly.
    SemVer::parse(&manifest.version)?;
    let asset = manifest
        .platforms
        .get(PLATFORM_KEY)
        .ok_or_else(|| format!("manifest has no asset for {PLATFORM_KEY}"))?;
    parse_https_url(&asset.url)?;
    if asset.signature.trim().is_empty() {
        return Err("manifest signature is empty".into());
    }
    Ok(Release {
        version: manifest.version.trim().trim_start_matches(['v', 'V']).to_string(),
        notes: manifest.notes,
        pub_date: manifest.pub_date,
        url: asset.url.trim().to_string(),
        signature: asset.signature.trim().to_string(),
    })
}

/// Verifies `bytes` against `pubkey_input` and `signature_input` BEFORE writing to `dir`.
pub fn write_verified_installer(dir: &Path, version: &str, pubkey_input: &str, signature_input: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    verify_bytes(pubkey_input, signature_input, bytes)?;
    let path = dir.join(installer_filename(version));
    std::fs::write(&path, bytes).map_err(|e| format!("couldn't write installer: {e}"))?;
    Ok(path)
}

/// Launches the verified installer. Call only after explicit user action; caller should then exit.
pub fn launch_installer(path: &Path) -> Result<(), String> {
    std::process::Command::new(path).spawn().map_err(|e| format!("couldn't launch installer: {e}"))?;
    Ok(())
}

/// Produces a safe filename like `keby-island_0.2.0_x64-setup.exe`.
pub fn installer_filename(version: &str) -> String {
    let clean: String = version
        .trim()
        .trim_start_matches(['v', 'V'])
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect();
    let clean = if clean.is_empty() { "latest".to_string() } else { clean };
    format!("keby-island_{clean}_x64-setup.exe")
}

// --- SemVer 2.0.0 parsing & comparison ---

#[derive(Debug, Clone, PartialEq, Eq)]
enum PreIdent {
    Num(u64),
    Alpha(String),
}

impl Ord for PreIdent {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        match (self, other) {
            (PreIdent::Num(a), PreIdent::Num(b)) => a.cmp(b),
            (PreIdent::Alpha(a), PreIdent::Alpha(b)) => a.cmp(b),
            // Per SemVer 2.0.0: numeric identifiers always have lower precedence than non-numeric.
            (PreIdent::Num(_), PreIdent::Alpha(_)) => Ordering::Less,
            (PreIdent::Alpha(_), PreIdent::Num(_)) => Ordering::Greater,
        }
    }
}

impl PartialOrd for PreIdent {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pre: Vec<PreIdent>,
}

impl SemVer {
    pub fn parse(raw: &str) -> Result<Self, String> {
        let s = raw.trim().trim_start_matches(['v', 'V']);
        let (without_build, _) = s.split_once('+').unwrap_or((s, ""));
        let (core, pre_str) = match without_build.split_once('-') {
            Some((c, p)) => (c, Some(p)),
            None => (without_build, None),
        };
        let mut parts = core.split('.');
        let major = parts.next().ok_or_else(|| format!("invalid version: {raw}"))?.parse::<u64>().map_err(|_| format!("invalid version: {raw}"))?;
        let minor = parts.next().ok_or_else(|| format!("invalid version: {raw}"))?.parse::<u64>().map_err(|_| format!("invalid version: {raw}"))?;
        let patch = parts.next().ok_or_else(|| format!("invalid version: {raw}"))?.parse::<u64>().map_err(|_| format!("invalid version: {raw}"))?;
        if parts.next().is_some() {
            return Err(format!("invalid version: {raw}"));
        }
        let mut pre = Vec::new();
        if let Some(p) = pre_str {
            if p.is_empty() {
                return Err(format!("invalid version: {raw}"));
            }
            for ident in p.split('.') {
                if ident.is_empty() {
                    return Err(format!("invalid version: {raw}"));
                }
                if ident.bytes().all(|b| b.is_ascii_digit()) {
                    pre.push(PreIdent::Num(ident.parse::<u64>().map_err(|_| format!("invalid version: {raw}"))?));
                } else {
                    pre.push(PreIdent::Alpha(ident.to_string()));
                }
            }
        }
        Ok(Self { major, minor, patch, pre })
    }
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        match (self.major, self.minor, self.patch).cmp(&(other.major, other.minor, other.patch)) {
            Ordering::Equal => match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                // A normal release has higher precedence than a pre-release.
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => self.pre.cmp(&other.pre),
            },
            ord => ord,
        }
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// Returns `true` when `remote` is strictly newer than `current` according to SemVer 2.0.0.
pub fn is_newer(remote: &str, current: &str) -> Result<bool, String> {
    Ok(SemVer::parse(remote)? > SemVer::parse(current)?)
}

// --- Minisign verification & Base64 decoding ---

/// Decodes standard Base64 (ignoring ASCII whitespace), without adding a base64 crate.
pub fn decode_base64(input: &str) -> Result<Vec<u8>, String> {
    fn val(b: u8) -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let clean: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if clean.is_empty() || clean.len() % 4 != 0 {
        return Err("invalid base64 length".into());
    }
    let mut out = Vec::with_capacity((clean.len() / 4) * 3);
    for (idx, chunk) in clean.chunks_exact(4).enumerate() {
        let is_last = idx + 1 == clean.len() / 4;
        let a = val(chunk[0]).ok_or_else(|| "invalid base64 character".to_string())?;
        let b = val(chunk[1]).ok_or_else(|| "invalid base64 character".to_string())?;
        out.push((a << 2) | (b >> 4));
        if chunk[2] == b'=' {
            if !is_last || chunk[3] != b'=' {
                return Err("invalid base64 padding".into());
            }
            break;
        }
        let c = val(chunk[2]).ok_or_else(|| "invalid base64 character".to_string())?;
        out.push((b << 4) | (c >> 2));
        if chunk[3] == b'=' {
            if !is_last {
                return Err("invalid base64 padding".into());
            }
            break;
        }
        let d = val(chunk[3]).ok_or_else(|| "invalid base64 character".to_string())?;
        out.push((c << 6) | d);
    }
    Ok(out)
}

/// Decodes a Minisign public key from either Tauri's base64-wrapped box, a raw 2-line `.pub`
/// string, or a single-line base64 key.
pub fn decode_pubkey(input: &str) -> Result<PublicKey, String> {
    let trimmed = input.trim();
    if trimmed.contains('\n') {
        return PublicKey::decode(trimmed).map_err(|e| format!("invalid public key: {e}"));
    }
    if let Ok(pk) = PublicKey::from_base64(trimmed) {
        return Ok(pk);
    }
    let decoded = decode_base64(trimmed)?;
    let text = String::from_utf8(decoded).map_err(|_| "public key is not valid UTF-8".to_string())?;
    PublicKey::decode(&text).map_err(|e| format!("invalid public key: {e}"))
}

/// Decodes a Minisign signature from either Tauri's base64-wrapped `.sig` string or a raw 4-line
/// `.minisig` string.
pub fn decode_signature(input: &str) -> Result<Signature, String> {
    let trimmed = input.trim();
    if trimmed.contains('\n') {
        return Signature::decode(trimmed).map_err(|e| format!("invalid signature: {e}"));
    }
    let decoded = decode_base64(trimmed)?;
    let text = String::from_utf8(decoded).map_err(|_| "signature is not valid UTF-8".to_string())?;
    Signature::decode(&text).map_err(|e| format!("invalid signature: {e}"))
}

/// Verifies `data` against `pubkey_input` and `signature_input`. Accepts both prehashed (`ED`) and
/// legacy (`Ed`) Minisign signatures for compatibility with Tauri's signing keys.
pub fn verify_bytes(pubkey_input: &str, signature_input: &str, data: &[u8]) -> Result<(), String> {
    let pk = decode_pubkey(pubkey_input)?;
    let sig = decode_signature(signature_input)?;
    pk.verify(data, &sig, true).map_err(|e| format!("signature verification failed: {e}"))
}

// --- HTTPS URL parser & WinHTTP downloader ---

/// Parses an `https://host[:port][/path[?query]]` URL. Rejects non-HTTPS schemes.
pub fn parse_https_url(url: &str) -> Result<(String, u16, String), String> {
    let rest = url.trim().strip_prefix("https://").ok_or_else(|| "update URL must use https://".to_string())?;
    if rest.is_empty() {
        return Err("update URL has no host".into());
    }
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    if authority.is_empty() || authority.contains('@') {
        return Err("invalid update URL host".into());
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => {
            let port = p.parse::<u16>().map_err(|_| "invalid update URL port".to_string())?;
            (h, port)
        }
        None => (authority, 443),
    };
    if host.is_empty() {
        return Err("update URL has no host".into());
    }
    Ok((host.to_string(), port, path.to_string()))
}

struct WinHttpHandle(*mut c_void);

impl Drop for WinHttpHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

fn wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn winhttp_error(ctx: &str) -> String {
    let err = windows::core::Error::from_thread();
    if err.code().0 as u32 == ERROR_WINHTTP_TIMEOUT || (err.code().0 as u32 & 0xFFFF) == ERROR_WINHTTP_TIMEOUT {
        "request timed out".into()
    } else {
        format!("{ctx}: {err}")
    }
}

/// Synchronous HTTPS GET via Windows WinHTTP with streaming progress and a hard byte cap.
/// WinHTTP follows HTTPS->HTTPS redirects automatically (e.g. GitHub `/releases/latest/download/`)
/// and refuses HTTPS->HTTP downgrades by default.
fn download_https(url: &str, timeout_ms: i32, max_bytes: usize, mut on_progress: impl FnMut(u64, Option<u64>)) -> Result<Vec<u8>, String> {
    let (host, port, path) = parse_https_url(url)?;
    let ua_w = wide_null(USER_AGENT);
    let host_w = wide_null(&host);
    let path_w = wide_null(&path);

    let session = unsafe { WinHttpOpen(PCWSTR(ua_w.as_ptr()), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0) };
    if session.is_null() {
        return Err(winhttp_error("WinHttpOpen"));
    }
    let session = WinHttpHandle(session);

    unsafe { WinHttpSetTimeouts(session.0, timeout_ms, timeout_ms, timeout_ms, timeout_ms) }.map_err(|e| e.to_string())?;

    let conn = unsafe { WinHttpConnect(session.0, PCWSTR(host_w.as_ptr()), port, 0) };
    if conn.is_null() {
        return Err(winhttp_error("WinHttpConnect"));
    }
    let conn = WinHttpHandle(conn);

    let req = unsafe {
        WinHttpOpenRequest(
            conn.0,
            w!("GET"),
            PCWSTR(path_w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        )
    };
    if req.is_null() {
        return Err(winhttp_error("WinHttpOpenRequest"));
    }
    let req = WinHttpHandle(req);

    unsafe { WinHttpSendRequest(req.0, None, None, 0, 0, 0) }.map_err(|_| winhttp_error("WinHttpSendRequest"))?;
    unsafe { WinHttpReceiveResponse(req.0, std::ptr::null_mut()) }.map_err(|_| winhttp_error("WinHttpReceiveResponse"))?;

    let mut status: u32 = 0;
    let mut len: u32 = std::mem::size_of::<u32>() as u32;
    unsafe {
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&mut status as *mut u32).cast()),
            &mut len,
            std::ptr::null_mut(),
        )
    }
    .map_err(|e| e.to_string())?;

    if status != 200 {
        return Err(format!("HTTP {status}"));
    }

    let mut content_len: u32 = 0;
    let mut cl_len: u32 = std::mem::size_of::<u32>() as u32;
    let total = unsafe {
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_CONTENT_LENGTH | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&mut content_len as *mut u32).cast()),
            &mut cl_len,
            std::ptr::null_mut(),
        )
    }
    .ok()
    .map(|_| content_len as u64);

    if let Some(t) = total {
        if t as usize > max_bytes {
            return Err("download exceeds maximum allowed size".into());
        }
    }

    let mut body = Vec::new();
    loop {
        let mut avail: u32 = 0;
        unsafe { WinHttpQueryDataAvailable(req.0, &mut avail) }.map_err(|_| winhttp_error("WinHttpQueryDataAvailable"))?;
        if avail == 0 {
            break;
        }
        let next_size = body.len().saturating_add(avail as usize);
        if next_size > max_bytes {
            return Err("download exceeds maximum allowed size".into());
        }
        let start = body.len();
        body.resize(next_size, 0);
        let mut read: u32 = 0;
        unsafe { WinHttpReadData(req.0, body[start..].as_mut_ptr().cast(), avail, &mut read) }.map_err(|_| winhttp_error("WinHttpReadData"))?;
        body.truncate(start + read as usize);
        on_progress(body.len() as u64, total);
        if read == 0 {
            break;
        }
    }

    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Language::{En, Id};

    // Official Minisign test vector (Frank Denis / minisign-verify) signing b"test".
    const TEST_PUBKEY_RAW: &str = "RWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3";
    const TEST_SIG_RAW: &str = concat!(
        "untrusted comment: signature from minisign secret key\n",
        "RUQf6LRCGA9i559r3g7V1qNyJDApGip8MfqcadIgT9CuhV3EMhHoN1mGTkUidF/z7SrlQgXdy8ofjb7bNJJylDOocrCo8KLzZwo=\n",
        "trusted comment: timestamp:1633700835\tfile:test\tprehashed\n",
        "wLMDjy9FLAuxZ3q4NlEvkgtyhrr0gtTu6KC4KBJdITbbOeAi1zBIYo0v4iTgt8jJpIidRJnp94ABQkJAgAooBQ=="
    );

    fn encode_base64(input: &[u8]) -> String {
        const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
        for chunk in input.chunks(3) {
            let b0 = chunk[0] as u32;
            let b1 = *chunk.get(1).unwrap_or(&0) as u32;
            let b2 = *chunk.get(2).unwrap_or(&0) as u32;
            let n = (b0 << 16) | (b1 << 8) | b2;
            out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
            out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
            out.push(if chunk.len() > 1 { TABLE[((n >> 6) & 0x3f) as usize] as char } else { '=' });
            out.push(if chunk.len() > 2 { TABLE[(n & 0x3f) as usize] as char } else { '=' });
        }
        out
    }

    #[test]
    fn semver_compares_versions_prefixes_and_prereleases() {
        assert!(is_newer("0.2.0", "0.1.0").unwrap());
        assert!(is_newer("v0.2.0", "0.1.0").unwrap());
        assert!(is_newer("1.0.0", "0.9.9").unwrap());
        assert!(!is_newer("0.1.0", "0.1.0").unwrap());
        assert!(!is_newer("0.1.0", "0.2.0").unwrap());
        // Pre-release has lower precedence than final release; numeric pre-release compares numerically.
        assert!(is_newer("0.2.0", "0.2.0-rc.1").unwrap());
        assert!(!is_newer("0.2.0-rc.1", "0.2.0").unwrap());
        assert!(is_newer("0.2.0-rc.10", "0.2.0-rc.2").unwrap());
        assert!(is_newer("0.2.0-beta.1", "0.2.0-alpha.9").unwrap());
        // Build metadata is ignored for precedence.
        assert!(!is_newer("0.2.0+build.5", "0.2.0+build.1").unwrap());
        assert!(SemVer::parse("not-a-version").is_err());
        assert!(SemVer::parse("1.2").is_err());
        assert!(SemVer::parse("1.2.3-").is_err());
    }

    #[test]
    fn parses_tauri_latest_json_and_rejects_missing_platform_or_http() {
        let json = br#"{
            "version": "v0.3.0",
            "notes": "Native Slint release",
            "pub_date": "2026-12-07T00:00:00Z",
            "platforms": {
                "windows-x86_64": {
                    "signature": "dW50cnVzdGVk",
                    "url": "https://github.com/kfblogic/Keby/releases/download/v0.3.0/keby-island_0.3.0_x64-setup.exe"
                }
            }
        }"#;
        let rel = parse_manifest(json).unwrap();
        assert_eq!(rel.version, "0.3.0");
        assert_eq!(rel.notes, "Native Slint release");
        assert_eq!(rel.signature, "dW50cnVzdGVk");

        // UTF-8 BOM is tolerated cleanly.
        let mut with_bom = b"\xEF\xBB\xBF".to_vec();
        with_bom.extend_from_slice(json);
        assert_eq!(parse_manifest(&with_bom).unwrap().version, "0.3.0");

        // Missing windows-x86_64 platform is rejected.
        let missing = br#"{"version":"0.3.0","platforms":{"darwin-aarch64":{"signature":"abc","url":"https://example.com/app.dmg"}}}"#;
        assert!(parse_manifest(missing).unwrap_err().contains(PLATFORM_KEY));

        // Non-HTTPS download URL is rejected.
        let insecure = br#"{"version":"0.3.0","platforms":{"windows-x86_64":{"signature":"abc","url":"http://example.com/setup.exe"}}}"#;
        assert!(parse_manifest(insecure).unwrap_err().contains("https://"));
    }

    #[test]
    fn embedded_keby_pubkey_decodes_cleanly() {
        let pk = decode_pubkey(PUBKEY_B64).expect("embedded Keby minisign public key must decode");
        assert!(pk.untrusted_comment().unwrap_or_default().contains("359D617527CEC6A9"));
        assert!(parse_https_url(ENDPOINT).is_ok());
    }

    #[test]
    fn verifies_genuine_minisign_signature_and_rejects_tampering_or_wrong_key() {
        // Both raw minisign strings and Tauri's base64-wrapped format must pass.
        assert!(verify_bytes(TEST_PUBKEY_RAW, TEST_SIG_RAW, b"test").is_ok());

        let pubkey_box = format!("untrusted comment: minisign public key\n{TEST_PUBKEY_RAW}\n");
        let pubkey_b64 = encode_base64(pubkey_box.as_bytes());
        let sig_b64 = encode_base64(TEST_SIG_RAW.as_bytes());
        assert!(verify_bytes(&pubkey_b64, &sig_b64, b"test").is_ok());

        // Tampered payload must fail.
        assert!(verify_bytes(&pubkey_b64, &sig_b64, b"tampered").is_err());

        // Wrong public key (Keby's production key against test signature) must fail.
        assert!(verify_bytes(PUBKEY_B64, &sig_b64, b"test").is_err());

        // Invalid base64 must fail cleanly.
        assert!(verify_bytes(&pubkey_b64, "!!!not-base64!!!", b"test").is_err());
    }

    #[test]
    fn write_verified_installer_refuses_to_write_tampered_bytes() {
        let dir = std::env::temp_dir().join(format!("keby-updater-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let sig_b64 = encode_base64(TEST_SIG_RAW.as_bytes());

        // Tampered bytes must not create a file on disk.
        let expected_path = dir.join(installer_filename("0.9.9"));
        let _ = std::fs::remove_file(&expected_path);
        assert!(write_verified_installer(&dir, "0.9.9", TEST_PUBKEY_RAW, &sig_b64, b"tampered").is_err());
        assert!(!expected_path.exists(), "unverified installer must never be written to disk");

        // Verified bytes are written with the expected filename.
        let written = write_verified_installer(&dir, "v0.9.9", TEST_PUBKEY_RAW, &sig_b64, b"test").unwrap();
        assert_eq!(written, expected_path);
        assert_eq!(std::fs::read(&written).unwrap(), b"test");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn updater_state_transitions_and_views_in_both_languages() {
        let mut st = UpdaterState::default();
        assert_eq!(st.view(En).phase, "idle");
        assert!(st.view(En).can_check);
        assert_eq!(st.view(En).button_label, "Check now");
        assert_eq!(st.view(Id).button_label, "Cek sekarang");

        // Silent startup error does not scare the user or leave Idle.
        assert!(st.apply(UpdaterMsg::CheckResult { silent: true, result: Err("offline".into()) }, En).is_none());
        assert_eq!(st.phase, Phase::Idle);

        // User-triggered check -> Checking -> UpToDate.
        assert!(st.begin_check());
        assert!(!st.begin_check(), "duplicate check while checking is ignored");
        assert_eq!(st.view(En).phase, "checking");
        assert_eq!(st.view(Id).button_label, "Lagi ngecek…");

        assert!(st.apply(UpdaterMsg::CheckResult { silent: false, result: Ok(None) }, En).is_none());
        assert_eq!(st.view(En).phase, "up-to-date");
        assert_eq!(st.view(En).hint, "You're on the latest version");
        assert_eq!(st.view(Id).hint, "Kamu sudah pakai versi terbaru");

        // Silent startup check finds a release -> returns pill toast + transitions to Available.
        let rel = Release {
            version: "0.3.0".into(),
            notes: "Faster native UI".into(),
            pub_date: "2026-12-07T00:00:00Z".into(),
            url: "https://github.com/kfblogic/Keby/releases/download/v0.3.0/keby-island_0.3.0_x64-setup.exe".into(),
            signature: "sig".into(),
        };
        let toast_en = st.apply(UpdaterMsg::CheckResult { silent: true, result: Ok(Some(rel.clone())) }, En);
        assert_eq!(toast_en.as_deref(), Some("Keby 0.3.0 is ready. Install it in Settings → About"));
        let toast_id = st.apply(UpdaterMsg::CheckResult { silent: true, result: Ok(Some(rel.clone())) }, Id);
        assert_eq!(toast_id.as_deref(), Some("Keby 0.3.0 sudah siap. Pasang di Pengaturan → Tentang"));

        let v_en = st.view(En);
        assert_eq!(v_en.phase, "available");
        assert!(v_en.can_install && !v_en.can_check);
        assert_eq!(v_en.hint, "Version 0.3.0 is ready");
        assert_eq!(v_en.button_label, "Install and restart");
        assert_eq!(st.view(Id).button_label, "Pasang dan mulai ulang");

        // Install flow -> Downloading -> ReadyToInstall -> Error recovery.
        assert_eq!(st.begin_install(), Some(rel));
        assert_eq!(st.view(En).phase, "downloading");
        st.apply(UpdaterMsg::DownloadProgress { version: "0.3.0".into(), percent: Some(45) }, En);
        assert_eq!(st.view(En).button_label, "Downloading 45%…");
        assert_eq!(st.view(Id).button_label, "Mengunduh 45%…");

        st.apply(UpdaterMsg::ReadyToInstall { version: "0.3.0".into(), installer_path: PathBuf::from("setup.exe") }, En);
        assert_eq!(st.view(En).phase, "installing");
        assert_eq!(st.view(En).button_label, "Installing…");
        assert_eq!(st.view(Id).button_label, "Lagi dipasang…");

        st.apply(UpdaterMsg::InstallFailed("signature mismatch".into()), En);
        let err_view = st.view(En);
        assert_eq!(err_view.phase, "error");
        assert!(err_view.can_check);
        assert!(err_view.error.contains("signature mismatch"));
    }

    #[test]
    fn packaging_configs_exist_and_match_cargo_metadata() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("packaging");
        let packager = std::fs::read_to_string(root.join("Packager.toml")).expect("Packager.toml exists");
        assert!(packager.contains("identifier = \"com.keby.island\""));
        assert!(packager.contains(&format!("version = \"{}\"", env!("CARGO_PKG_VERSION"))));
        assert!(packager.contains("formats = [\"nsis\"]"));
        assert!(packager.contains("installer-mode = \"currentUser\""));
        assert!(packager.contains("./build-sparse.ps1"));

        let manifest = std::fs::read_to_string(root.join("sparse/AppxManifest.xml")).expect("AppxManifest.xml exists");
        assert!(manifest.contains("Name=\"Keby.Island\""));
        assert!(manifest.contains("userNotificationListener"));

        for script in ["build-sparse.ps1", "make-cert.ps1", "nsis-hooks.nsh", "release.ps1"] {
            assert!(root.join(script).exists(), "missing packaging/{script}");
        }
    }

    #[test]
    fn http_404_is_treated_as_no_published_release() {
        assert!(is_no_release_error("HTTP 404"));
        assert!(!is_no_release_error("HTTP 500"));
        assert!(!is_no_release_error("timed out"));
    }
}
