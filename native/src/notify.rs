//! Live notifications: other apps' Windows toasts shown in the island.
//!
//! Port of `src-tauri/src/notify.rs` + `src/lib/useNotify.ts` + `src/notify/Notifications.tsx`.
//! `UserNotificationListener` requires package identity (sparse package in `packaging/`) and
//! Windows notification access. Toasts are kept only in memory, never stored on disk.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use rusqlite::{Connection, OpenFlags};
use slint::{Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, VecModel};
use windows::{
    core::{GUID, HSTRING},
    Data::Xml::Dom::XmlDocument,
    Foundation::Size,
    Graphics::Imaging::{
        BitmapAlphaMode, BitmapDecoder, BitmapInterpolationMode, BitmapPixelFormat, BitmapTransform,
        ColorManagementMode, ExifOrientationMode,
    },
    UI::Notifications::{
        KnownNotificationBindings,
        Management::{UserNotificationListener, UserNotificationListenerAccessStatus},
        NotificationKinds, UserNotification,
    },
    Win32::{
        System::{
            Com::{CoCreateInstance, CoInitializeEx, CLSCTX_LOCAL_SERVER, COINIT_MULTITHREADED},
            SystemInformation::{GetLocalTime, GetSystemTime},
        },
        UI::{
            Notifications::INotificationActivationCallback,
            WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY},
        },
    },
};

use crate::{
    island::Island,
    settings::{Language, Settings},
    strings::{t, tv},
    NotifyDetailView, NotifyPillView, NotifyRow, NotifySettingsView, NotifyView, RailTab,
};

pub const TAB_NOTIFY: i32 = 5;
pub const RAIL_ICON: &str = "M6 16V11a6 6 0 0 1 12 0v5l1.5 2h-15zM10 20.5a2 2 0 0 0 4 0";

/// How long a queued notification stays in the compact pill before advancing.
pub const PILL_SHOW_MS: u64 = 4_500;
/// Auto-open detail card duration bounds (scales with body length; stays open while hovered).
pub const NOTICE_OPEN_MS: u64 = 5_000;
pub const NOTICE_OPEN_MAX_MS: u64 = 12_000;

const POLL: Duration = Duration::from_millis(1500);
const KEEP: usize = 30;
const ICON_SIDE: u32 = 64;
const MAX_ICON_BYTES: u64 = 2 * 1024 * 1024;
/// WhatsApp can post an unread message again under a new toast id.
const REPEAT_WINDOW: Duration = Duration::from_secs(30 * 60);
const WHATSAPP_AUMID: &str = "5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App";
/// WhatsApp's toast activator (its AppxManifest): the COM class Windows calls when its toast is clicked.
const WHATSAPP_ACTIVATOR: GUID = GUID::from_u128(0xbebd6a5e_1b14_4a57_a195_c772d28b6d15);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Turned off in Settings.
    Off,
    /// No package identity: the sparse package isn't registered for this exe.
    NoIdentity,
    /// The user hasn't answered the access prompt yet.
    Unknown,
    /// Access refused (Settings -> Privacy -> Notifications).
    Denied,
    Allowed,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Off => "off",
            Status::NoIdentity => "noIdentity",
            Status::Unknown => "unknown",
            Status::Denied => "denied",
            Status::Allowed => "allowed",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconPixels {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl IconPixels {
    fn to_image(&self) -> Image {
        if self.width == 0 || self.height == 0 || self.rgba.len() != (self.width * self.height * 4) as usize {
            return Image::default();
        }
        let buf = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(&self.rgba, self.width, self.height);
        Image::from_rgba8(buf)
    }
}

#[derive(Debug, Clone)]
pub struct Notice {
    pub id: u32,
    pub app: String,
    pub title: String,
    pub body: String,
    pub icon: Option<IconPixels>,
    /// Unix milliseconds when the toast was created.
    pub at_ms: i64,
    /// From WhatsApp Desktop: `open_whatsapp` can jump directly to its chat.
    pub whatsapp: bool,
    /// The toast's launch argument (identifies the chat; kept only in memory, never logged).
    launch: Option<String>,
}

/// UI-thread state for live notifications, compact pill queue, and detail focus.
pub struct NotifyState {
    pub status: Status,
    pub recent: Vec<Notice>,
    pub queue: VecDeque<Notice>,
    pub current: Option<Notice>,
    pub focus_id: Option<u32>,
    pub revealed_id: Option<u32>,
}

impl NotifyState {
    pub fn new(enabled: bool) -> Self {
        Self {
            status: if enabled { Status::Unknown } else { Status::Off },
            recent: Vec::new(),
            queue: VecDeque::new(),
            current: None,
            focus_id: None,
            revealed_id: None,
        }
    }

    /// Records a newly arrived notification and queues it for the compact pill.
    /// Returns `true` if it became the active `current` notification immediately.
    pub fn push(&mut self, notice: Notice) -> bool {
        self.recent.insert(0, notice.clone());
        self.recent.truncate(KEEP);
        self.queue.push_back(notice);
        if self.current.is_none() {
            self.advance_queue();
            true
        } else {
            false
        }
    }

    /// Moves the next queued notification into `current` (or clears `current` if empty).
    pub fn advance_queue(&mut self) -> Option<&Notice> {
        self.current = self.queue.pop_front();
        self.current.as_ref()
    }

    pub fn queue_len(&self) -> i32 {
        (usize::from(self.current.is_some()) + self.queue.len()) as i32
    }

    pub fn focus_notice(&mut self, id: u32) {
        self.focus_id = Some(id);
        self.revealed_id = None;
    }

    pub fn unfocus(&mut self) {
        self.focus_id = None;
        self.revealed_id = None;
    }

    pub fn reveal_detail(&mut self) {
        self.revealed_id = self.focus_id;
    }

    /// Removes a notification from Keby's in-memory list, queue, and focus state.
    pub fn remove(&mut self, id: u32) -> Option<Notice> {
        let pos = self.recent.iter().position(|n| n.id == id);
        let removed = pos.map(|idx| self.recent.remove(idx));
        self.queue.retain(|n| n.id != id);
        if self.current.as_ref().is_some_and(|n| n.id == id) {
            self.current = None;
        }
        if self.focus_id == Some(id) {
            self.unfocus();
        }
        removed
    }

    /// Clears Keby's in-memory list (Action Center keeps its toasts).
    pub fn clear(&mut self) {
        self.recent.clear();
        self.queue.clear();
        self.current = None;
        self.unfocus();
    }
}

/// Auto-open duration in ms for a notification's detail card: 5s base + 40ms/char, capped at 12s.
pub fn peek_duration_ms(body: &str) -> u64 {
    let extra = (body.chars().count() as u64).saturating_mul(40);
    NOTICE_OPEN_MS.saturating_add(extra).min(NOTICE_OPEN_MAX_MS)
}

/// First non-empty text line is the title; the rest join into the body (ToastGeneric layout).
pub fn split_texts(texts: Vec<String>) -> (String, String) {
    let mut it = texts.into_iter().map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
    let title = it.next().unwrap_or_default();
    (title, it.collect::<Vec<_>>().join("\n"))
}

/// Ids in `now` that weren't in `seen`, preserving order.
pub fn fresh(seen: &HashSet<u32>, now: &[u32]) -> Vec<u32> {
    now.iter().copied().filter(|id| !seen.contains(id)).collect()
}

/// Was this same WhatsApp message posted within `REPEAT_WINDOW`? Each repeat restarts the window.
fn repeated(last: &mut HashMap<(String, String), Instant>, key: (String, String), now: Instant) -> bool {
    last.retain(|_, at| now.duration_since(*at) < REPEAT_WINDOW);
    last.insert(key, now).is_some()
}

pub fn is_muted(app: &str, list: &[String]) -> bool {
    let needle = app.trim();
    !needle.is_empty() && list.iter().any(|m| m.trim().eq_ignore_ascii_case(needle))
}

/// Adds `app` to `list` if not already muted (case-insensitive). Returns `true` if added.
pub fn mute_app(list: &mut Vec<String>, app: &str) -> bool {
    let clean = app.trim();
    if clean.is_empty() || is_muted(clean, list) {
        return false;
    }
    list.push(clean.to_string());
    true
}

/// Removes `app` from `list` (case-insensitive). Returns `true` if removed.
pub fn unmute_app(list: &mut Vec<String>, app: &str) -> bool {
    let clean = app.trim();
    let before = list.len();
    list.retain(|m| !m.trim().eq_ignore_ascii_case(clean));
    list.len() != before
}

/// Title and body shown for a notification, honouring "Hide message text".
pub fn display_text(n: &Notice, hide_body: bool, lang: Language) -> (String, String) {
    if hide_body {
        return (n.app.clone(), tv(lang, "notify.newFrom", &[("app", &n.app)]));
    }
    let title = if n.title.is_empty() { n.app.clone() } else { n.title.clone() };
    (title, n.body.clone())
}

/// WinRT DateTime (100 ns ticks since 1601-01-01 UTC) -> Unix ms.
fn unix_ms(ticks: i64) -> i64 {
    (ticks - 116_444_736_000_000_000) / 10_000
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// Local timezone offset in milliseconds (`local - utc`), computed via Win32 system/local clocks.
fn local_tz_offset_ms() -> i64 {
    let (local, utc) = unsafe { (GetLocalTime(), GetSystemTime()) };
    let to_min = |st: &windows::Win32::Foundation::SYSTEMTIME| -> i64 {
        let days = civil_days(st.wYear as i64, st.wMonth as i64, st.wDay as i64);
        days * 1440 + st.wHour as i64 * 60 + st.wMinute as i64
    };
    (to_min(&local) - to_min(&utc)) * 60_000
}

/// Howard Hinnant's civil-from-days inverse: days since 1970-01-01.
fn civil_days(year: i64, month: i64, day: i64) -> i64 {
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let m = month + if month > 2 { -3 } else { 9 };
    let doy = (153 * m + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Formats a Unix-ms timestamp into local 24h `"HH:MM"` (EN) or `"HH.MM"` (ID).
pub fn format_time(at_ms: i64, tz_offset_ms: i64, lang: Language) -> String {
    let local_sec = (at_ms + tz_offset_ms).div_euclid(1000);
    let day_sec = local_sec.rem_euclid(86_400);
    let hour = day_sec / 3600;
    let minute = (day_sec % 3600) / 60;
    let sep = if lang == Language::En { ':' } else { '.' };
    format!("{hour:02}{sep}{minute:02}")
}

fn init_com() {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
}

fn listener() -> Option<UserNotificationListener> {
    // Fails (or returns an unusable object) without package identity.
    UserNotificationListener::Current().ok()
}

fn read_status(l: Option<&UserNotificationListener>) -> Status {
    let Some(l) = l else { return Status::NoIdentity };
    match l.GetAccessStatus() {
        Ok(UserNotificationListenerAccessStatus::Allowed) => Status::Allowed,
        Ok(UserNotificationListenerAccessStatus::Denied) => Status::Denied,
        Ok(_) => Status::Unknown,
        Err(_) => Status::NoIdentity,
    }
}

fn decode_logo(n: &UserNotification) -> Option<IconPixels> {
    let info = n.AppInfo().ok()?.DisplayInfo().ok()?;
    let stream = info
        .GetLogo(Size { Width: ICON_SIDE as f32, Height: ICON_SIDE as f32 })
        .ok()?
        .OpenReadAsync()
        .ok()?
        .join()
        .ok()?;
    let size = stream.Size().ok()?;
    if size == 0 || size > MAX_ICON_BYTES {
        return None;
    }
    let decoder = BitmapDecoder::CreateAsync(&stream).ok()?.join().ok()?;
    let (w, h) = (decoder.PixelWidth().ok()?, decoder.PixelHeight().ok()?);
    if w == 0 || h == 0 {
        return None;
    }
    let k = (ICON_SIDE as f64 / w.max(h) as f64).min(1.0);
    let (sw, sh) = (((w as f64 * k).round() as u32).max(1), ((h as f64 * k).round() as u32).max(1));
    let transform = BitmapTransform::new().ok()?;
    transform.SetScaledWidth(sw).ok()?;
    transform.SetScaledHeight(sh).ok()?;
    transform.SetInterpolationMode(BitmapInterpolationMode::Fant).ok()?;
    let data = decoder
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Rgba8,
            BitmapAlphaMode::Straight,
            &transform,
            ExifOrientationMode::RespectExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )
        .ok()?
        .join()
        .ok()?;
    let rgba = data.DetachPixelData().ok()?.to_vec();
    if rgba.len() != (sw * sh * 4) as usize {
        return None;
    }
    Some(IconPixels { width: sw, height: sh, rgba })
}

fn read_notice(n: &UserNotification, icons: &mut HashMap<String, Option<IconPixels>>) -> Option<Notice> {
    let app = n.AppInfo().ok()?.DisplayInfo().ok()?.DisplayName().ok()?.to_string();
    let binding = n
        .Notification()
        .ok()?
        .Visual()
        .ok()?
        .GetBinding(&KnownNotificationBindings::ToastGeneric().ok()?)
        .ok()?;
    let texts = binding
        .GetTextElements()
        .ok()?
        .into_iter()
        .filter_map(|t| t.Text().ok().map(|s| s.to_string()))
        .collect();
    let (title, body) = split_texts(texts);
    let icon = icons.entry(app.clone()).or_insert_with(|| decode_logo(n)).clone();
    let at_ms = n.CreationTime().map(|t| unix_ms(t.UniversalTime)).unwrap_or_else(|_| now_ms());
    let whatsapp = n.AppInfo().ok()?.AppUserModelId().is_ok_and(|id| id == WHATSAPP_AUMID);
    // Capture now: WhatsApp may withdraw the toast before it's clicked in Keby.
    let launch = if whatsapp { whatsapp_launch(&title) } else { None };
    Some(Notice { id: n.Id().ok()?, app, title, body, icon, at_ms, whatsapp, launch })
}

/// A toast's text lines and `launch` attribute, from its XML payload.
fn parse_toast(xml: &str) -> Option<(Vec<String>, String)> {
    let doc = XmlDocument::new().ok()?;
    doc.LoadXml(&HSTRING::from(xml)).ok()?;
    let launch = doc.DocumentElement().ok()?.GetAttribute(&HSTRING::from("launch")).ok()?.to_string();
    let texts = doc
        .GetElementsByTagName(&HSTRING::from("text"))
        .ok()?
        .into_iter()
        .filter_map(|t| t.InnerText().ok().map(|s| s.to_string()))
        .collect();
    Some((texts, launch))
}

/// The launch argument of WhatsApp's newest toast for this chat title, read-only from Windows'
/// own notification database (`wpndatabase.db`).
fn whatsapp_launch(title: &str) -> Option<String> {
    let path = std::path::Path::new(&std::env::var_os("LOCALAPPDATA")?)
        .join(r"Microsoft\Windows\Notifications\wpndatabase.db");
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    let mut stmt = conn
        .prepare(
            "SELECT n.Payload FROM Notification n JOIN NotificationHandler h ON h.RecordId = n.HandlerId
             WHERE h.PrimaryId = ?1 AND n.Type = 'toast' ORDER BY n.ArrivalTime DESC",
        )
        .ok()?;
    let rows = stmt
        .query_map([WHATSAPP_AUMID], |r| {
            Ok(String::from_utf8_lossy(r.get_ref(0)?.as_bytes()?).into_owned())
        })
        .ok()?;
    let found = rows.flatten().find_map(|xml| launch_for(&xml, title));
    found
}

pub fn launch_for(xml: &str, title: &str) -> Option<String> {
    let (texts, launch) = parse_toast(xml)?;
    (split_texts(texts).0 == title && !launch.is_empty()).then_some(launch)
}

/// Hands the toast's launch argument to WhatsApp's COM activator so WhatsApp opens that chat.
fn activate_whatsapp(launch: &str) -> windows::core::Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let activator: INotificationActivationCallback =
            CoCreateInstance(&WHATSAPP_ACTIVATOR, None, CLSCTX_LOCAL_SERVER)?;
        activator.Activate(&HSTRING::from(WHATSAPP_AUMID), &HSTRING::from(launch), &[])
    }
}

#[derive(Clone)]
struct WorkerPrefs {
    enabled: bool,
    muted_apps: Vec<String>,
}

static WORKER: OnceLock<Arc<Mutex<WorkerPrefs>>> = OnceLock::new();

/// Starts the background notification poller (1.5 s interval). Existing toasts at startup are
/// recorded as seen and not replayed.
pub fn start(settings: &Settings) {
    let prefs = WorkerPrefs {
        enabled: settings.notify_enabled,
        muted_apps: settings.notify_muted_apps.clone(),
    };
    let mut should_spawn = false;
    let shared = WORKER
        .get_or_init(|| {
            should_spawn = true;
            Arc::new(Mutex::new(prefs.clone()))
        })
        .clone();
    if !should_spawn {
        if let Ok(mut guard) = shared.lock() {
            *guard = prefs;
        }
        return;
    }
    std::thread::spawn(move || {
        init_com();
        let mut seen: Option<HashSet<u32>> = None;
        let mut last_status: Option<Status> = None;
        let mut icons: HashMap<String, Option<IconPixels>> = HashMap::new();
        let mut whatsapp_last: HashMap<(String, String), Instant> = HashMap::new();
        loop {
            let prefs = shared.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let l = listener();
            let status = if prefs.enabled { read_status(l.as_ref()) } else { Status::Off };
            if last_status != Some(status) {
                last_status = Some(status);
                if slint::invoke_from_event_loop(move || {
                    Island::with(|i| i.notify_status_changed(status));
                })
                .is_err()
                {
                    return;
                }
            }
            if status != Status::Allowed {
                seen = None;
                std::thread::sleep(POLL * 2);
                continue;
            }
            let list = l
                .and_then(|l| l.GetNotificationsAsync(NotificationKinds::Toast).ok())
                .and_then(|op| op.join().ok());
            if let Some(list) = list {
                let all: Vec<UserNotification> = list.into_iter().collect();
                let ids: Vec<u32> = all.iter().filter_map(|n| n.Id().ok()).collect();
                if let Some(prev) = &seen {
                    for id in fresh(prev, &ids) {
                        let Some(n) = all.iter().find(|n| n.Id().ok() == Some(id)) else { continue };
                        let Some(notice) = read_notice(n, &mut icons) else { continue };
                        if is_muted(&notice.app, &prefs.muted_apps) {
                            continue;
                        }
                        if notice.whatsapp
                            && repeated(
                                &mut whatsapp_last,
                                (notice.title.clone(), notice.body.clone()),
                                Instant::now(),
                            )
                        {
                            continue;
                        }
                        if slint::invoke_from_event_loop(move || {
                            Island::with(|i| i.notify_arrived(notice));
                        })
                        .is_err()
                        {
                            return;
                        }
                    }
                }
                seen = Some(ids.into_iter().collect());
            }
            std::thread::sleep(POLL);
        }
    });
}

/// Pushes updated notification settings to the background poller.
pub fn sync_settings(settings: &Settings) {
    if let Some(shared) = WORKER.get() {
        if let Ok(mut guard) = shared.lock() {
            guard.enabled = settings.notify_enabled;
            guard.muted_apps = settings.notify_muted_apps.clone();
        }
    }
}

/// Shows Windows' notification-access consent prompt. Must be called on the UI thread; the
/// updated status arrives back on the event loop.
pub fn request_access() {
    let Some(l) = listener() else { return };
    let Ok(op) = l.RequestAccessAsync() else { return };
    let _ = op.when(move |_| {
        let status = read_status(listener().as_ref());
        let _ = slint::invoke_from_event_loop(move || {
            Island::with(|i| i.notify_status_changed(status));
        });
    });
}

/// Removes a toast from Windows' Action Center on a background thread.
pub fn dismiss_in_windows(id: u32) {
    std::thread::spawn(move || {
        init_com();
        if let Some(l) = listener() {
            if let Err(e) = l.RemoveNotification(id) {
                log::debug!("notify remove failed for {id}: {e}");
            }
        }
    });
}

/// Opens the WhatsApp chat or group a notification came from (or just WhatsApp if the launch
/// argument isn't available), then removes the toast from Action Center.
pub fn open_whatsapp(notice: Notice) {
    std::thread::spawn(move || {
        let launch = notice.launch.clone().or_else(|| whatsapp_launch(&notice.title));
        let opened = launch.as_deref().is_some_and(|l| {
            activate_whatsapp(l)
                .inspect_err(|e| log::warn!("whatsapp activation failed: {e}"))
                .is_ok()
        });
        if !opened {
            log::info!("opening WhatsApp without a chat");
            let _ = std::process::Command::new("explorer.exe")
                .arg(format!(r"shell:AppsFolder\{WHATSAPP_AUMID}"))
                .spawn();
        }
        init_com();
        if let Some(l) = listener() {
            let _ = l.RemoveNotification(notice.id);
        }
    });
}

/// Opens Windows Settings -> Privacy -> Notifications.
pub fn open_notification_settings() -> Result<(), String> {
    std::process::Command::new("explorer.exe")
        .arg("ms-settings:privacy-notifications")
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

pub fn rail_tab(lang: Language) -> RailTab {
    RailTab {
        id: TAB_NOTIFY,
        label: t(lang, "island.tab.notify").into(),
        icon: RAIL_ICON.into(),
    }
}

fn status_copy(status: Status, lang: Language) -> (&'static str, &'static str, &'static str) {
    match status {
        Status::Off => (t(lang, "notify.status.off"), t(lang, "notify.turnOn"), "hmm"),
        Status::NoIdentity => (t(lang, "notify.status.noIdentity"), "", "oops"),
        Status::Unknown => (t(lang, "notify.status.unknown"), t(lang, "notify.allow"), "hmm"),
        Status::Denied => (t(lang, "notify.status.denied"), t(lang, "notify.openPrivacy"), "oops"),
        Status::Allowed => ("", "", "idle"),
    }
}

/// Compact pill view for the currently displayed notification in the queue.
pub fn pill_view(s: &Settings, st: &NotifyState) -> NotifyPillView {
    let Some(n) = st.current.as_ref() else {
        return NotifyPillView::default();
    };
    let (title, body) = display_text(n, s.notify_hide_body, s.language);
    let single_line_body = body.replace('\n', " ");
    let (icon, has_icon) = match &n.icon {
        Some(px) => (px.to_image(), true),
        None => (Image::default(), false),
    };
    NotifyPillView {
        active: true,
        title: title.into(),
        body: single_line_body.into(),
        icon,
        has_icon,
        queue_count: st.queue_len(),
    }
}

/// Expanded Notifications panel view (permission prompt, detail card, or recent list).
pub fn view(s: &Settings, st: &NotifyState) -> NotifyView {
    let lang = s.language;
    let tz = local_tz_offset_ms();
    let (status_text, status_action, status_mood) = status_copy(st.status, lang);

    let detail = st
        .focus_id
        .and_then(|id| st.recent.iter().find(|n| n.id == id))
        .map(|n| {
            let hidden = s.notify_hide_body && st.revealed_id != Some(n.id);
            let time = format_time(if n.at_ms > 0 { n.at_ms } else { now_ms() }, tz, lang);
            let title = if hidden {
                tv(lang, "notify.newFrom", &[("app", &n.app)])
            } else if n.title.is_empty() {
                n.app.clone()
            } else {
                n.title.clone()
            };
            let (icon, has_icon) = match &n.icon {
                Some(px) => (px.to_image(), true),
                None => (Image::default(), false),
            };
            NotifyDetailView {
                active: true,
                id: n.id as i32,
                app: n.app.as_str().into(),
                meta: format!("{} · {}", n.app, time).into(),
                title: title.into(),
                body: if hidden { SharedString::default() } else { n.body.as_str().into() },
                hidden,
                icon,
                has_icon,
                whatsapp: n.whatsapp,
                l_mute: tv(lang, "notify.mute", &[("app", &n.app)]).into(),
            }
        })
        .unwrap_or_default();

    let rows: Vec<NotifyRow> = st
        .recent
        .iter()
        .map(|n| {
            let (title, body) = display_text(n, s.notify_hide_body, lang);
            let time = format_time(if n.at_ms > 0 { n.at_ms } else { now_ms() }, tz, lang);
            let (icon, has_icon) = match &n.icon {
                Some(px) => (px.to_image(), true),
                None => (Image::default(), false),
            };
            NotifyRow {
                id: n.id as i32,
                app: n.app.as_str().into(),
                title: title.into(),
                body: body.replace('\n', " ").into(),
                time: time.into(),
                icon,
                has_icon,
                whatsapp: n.whatsapp,
                l_mute: tv(lang, "notify.mute", &[("app", &n.app)]).into(),
            }
        })
        .collect();

    let muted: Vec<SharedString> = s.notify_muted_apps.iter().map(|a| a.as_str().into()).collect();

    NotifyView {
        status: st.status.as_str().into(),
        status_text: status_text.into(),
        status_action: status_action.into(),
        status_mood: status_mood.into(),
        hide_body: s.notify_hide_body,
        detail,
        items: ModelRc::new(VecModel::from(rows)),
        muted: ModelRc::new(VecModel::from(muted)),
        l_hide_body: t(lang, "notify.hideBody").into(),
        l_clear: t(lang, "notify.clear").into(),
        l_empty: t(lang, "notify.empty").into(),
        l_reveal: t(lang, "notify.reveal").into(),
        l_see_all: t(lang, "notify.seeAll").into(),
        l_close: t(lang, "notify.close").into(),
        l_open_chat: t(lang, "notify.openChat").into(),
        l_dismiss: t(lang, "notify.dismiss").into(),
        l_muted: t(lang, "notify.muted").into(),
    }
}

/// Settings > Notifications pane view.
pub fn settings_view(s: &Settings, st: &NotifyState) -> NotifySettingsView {
    let lang = s.language;
    let effective_status = if !s.notify_enabled { Status::Off } else { st.status };
    let (status_text, status_action, _) = status_copy(effective_status, lang);
    let muted: Vec<SharedString> = s.notify_muted_apps.iter().map(|a| a.as_str().into()).collect();

    NotifySettingsView {
        enabled: s.notify_enabled,
        hide_body: s.notify_hide_body,
        status: effective_status.as_str().into(),
        status_text: status_text.into(),
        status_action: status_action.into(),
        muted: ModelRc::new(VecModel::from(muted)),
        l_notify: t(lang, "set.notify").into(),
        l_notify_hint: t(lang, "set.notifyHint").into(),
        l_hide_body: t(lang, "notify.hideBody").into(),
        l_status_label: t(lang, "set.notifyAccess").into(),
        l_muted_section: t(lang, "set.notifyMutedApps").into(),
        l_muted_empty: t(lang, "set.notifyNoMuted").into(),
        l_unmute: t(lang, "set.notifyUnmute").into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slint::Model;

    fn sample_notice(id: u32, app: &str, title: &str, body: &str, whatsapp: bool) -> Notice {
        Notice {
            id,
            app: app.into(),
            title: title.into(),
            body: body.into(),
            icon: None,
            at_ms: 1_764_500_000_000, // 2025-11-30 10:53:20 UTC
            whatsapp,
            launch: None,
        }
    }

    #[test]
    fn split_texts_extracts_title_and_joins_body() {
        let t = |v: &[&str]| split_texts(v.iter().map(|s| s.to_string()).collect());
        assert_eq!(t(&["Ani", "Halo!", "Lagi di mana?"]), ("Ani".into(), "Halo!\nLagi di mana?".into()));
        assert_eq!(t(&["  ", "Only line "]), ("Only line".into(), String::new()));
        assert_eq!(t(&[]), (String::new(), String::new()));
    }

    #[test]
    fn launch_for_matches_toast_title() {
        let xml = r#"<toast launch="action=viewMessage&amp;chat=1"><visual><binding template="ToastGeneric"><text>Ani &amp; Budi</text><text>Halo</text></binding></visual></toast>"#;
        assert_eq!(launch_for(xml, "Ani & Budi").as_deref(), Some("action=viewMessage&chat=1"));
        assert_eq!(launch_for(xml, "Grup lain"), None);
        assert_eq!(
            launch_for(r#"<toast><visual><binding template="ToastGeneric"><text>Ani</text></binding></visual></toast>"#, "Ani"),
            None
        );
        assert_eq!(launch_for("not xml", "Ani"), None);
    }

    #[test]
    fn fresh_returns_only_unseen_ids_in_order() {
        let seen: HashSet<u32> = [1, 2, 3].into();
        assert_eq!(fresh(&seen, &[2, 3, 5, 4]), vec![5, 4]);
        assert!(fresh(&seen, &[1, 2]).is_empty());
    }

    #[test]
    fn repeated_whatsapp_message_suppressed_within_window() {
        let mut last = HashMap::new();
        let key = || ("Ani".to_string(), "Halo".to_string());
        let t0 = Instant::now();
        let min = |m: u64| t0 + Duration::from_secs(m * 60);
        assert!(!repeated(&mut last, key(), t0));
        assert!(repeated(&mut last, key(), min(20)));
        // Repeat at 20m restarts the 30m window.
        assert!(repeated(&mut last, key(), min(45)));
        assert!(!repeated(&mut last, ("Ani".to_string(), "Lagi apa".to_string()), min(45)));
        assert!(!repeated(&mut last, key(), min(76)));
    }

    #[test]
    fn mute_filtering_and_mutators_are_case_insensitive() {
        let mut list = vec![" WhatsApp ".to_string()];
        assert!(is_muted("whatsapp", &list));
        assert!(!is_muted("Teams", &list));
        assert!(!mute_app(&mut list, "WHATSAPP"));
        assert!(mute_app(&mut list, "Discord"));
        assert_eq!(list.len(), 2);
        assert!(unmute_app(&mut list, "discord"));
        assert!(!unmute_app(&mut list, "Slack"));
        assert_eq!(list, vec![" WhatsApp ".to_string()]);
    }

    #[test]
    fn peek_duration_scales_and_clamps_between_5s_and_12s() {
        assert_eq!(peek_duration_ms(""), 5_000);
        assert_eq!(peek_duration_ms("1234567890"), 5_400);
        assert_eq!(peek_duration_ms(&"a".repeat(500)), 12_000);
    }

    #[test]
    fn queue_advances_fifo_and_respects_keep_limit() {
        let mut st = NotifyState::new(true);
        st.status = Status::Allowed;
        assert!(st.push(sample_notice(1, "Slack", "First", "Hi", false)));
        assert!(!st.push(sample_notice(2, "Slack", "Second", "Hello", false)));
        assert_eq!(st.current.as_ref().map(|n| n.id), Some(1));
        assert_eq!(st.queue_len(), 2);
        assert_eq!(st.advance_queue().map(|n| n.id), Some(2));
        assert_eq!(st.queue_len(), 1);
        assert!(st.advance_queue().is_none());
        assert_eq!(st.queue_len(), 0);

        for id in 3..=40 {
            st.push(sample_notice(id, "App", "T", "B", false));
        }
        assert_eq!(st.recent.len(), KEEP);
        assert_eq!(st.recent[0].id, 40);
    }

    #[test]
    fn hide_body_redacts_pill_list_and_detail_until_revealed() {
        let mut s = Settings::default();
        s.language = Language::En;
        s.notify_hide_body = true;

        let mut st = NotifyState::new(true);
        st.status = Status::Allowed;
        st.push(sample_notice(10, "WhatsApp", "Budi", "Secret code 1234", true));
        st.focus_notice(10);

        let pv = pill_view(&s, &st);
        assert!(pv.active);
        assert_eq!(pv.title.as_str(), "WhatsApp");
        assert_eq!(pv.body.as_str(), "New notification from WhatsApp");

        let v = view(&s, &st);
        assert!(v.detail.active);
        assert!(v.detail.hidden);
        assert_eq!(v.detail.title.as_str(), "New notification from WhatsApp");
        assert!(v.detail.body.is_empty());

        // Revealing shows the real title & body for this focused notice.
        st.reveal_detail();
        let v2 = view(&s, &st);
        assert!(!v2.detail.hidden);
        assert_eq!(v2.detail.title.as_str(), "Budi");
        assert_eq!(v2.detail.body.as_str(), "Secret code 1234");
    }

    #[test]
    fn format_time_uses_locale_separator() {
        // 2025-11-30 10:53:20 UTC -> +07:00 = 17:53
        let ms = 1_764_500_000_000;
        let wib = 7 * 3600 * 1000;
        assert_eq!(format_time(ms, wib, Language::En), "17:53");
        assert_eq!(format_time(ms, wib, Language::Id), "17.53");
    }

    #[test]
    fn settings_view_reflects_enabled_hide_body_status_and_muted_apps() {
        let mut s = Settings::default();
        s.language = Language::Id;
        s.notify_enabled = true;
        s.notify_hide_body = true;
        s.notify_muted_apps = vec!["Discord".into(), "Teams".into()];

        let mut st = NotifyState::new(true);
        st.status = Status::Denied;

        let sv = settings_view(&s, &st);
        assert!(sv.enabled);
        assert!(sv.hide_body);
        assert_eq!(sv.status.as_str(), "denied");
        assert!(!sv.status_text.is_empty());
        assert!(!sv.status_action.is_empty());
        assert_eq!(sv.muted.row_count(), 2);
        assert_eq!(sv.muted.row_data(0).unwrap().as_str(), "Discord");
    }
}
