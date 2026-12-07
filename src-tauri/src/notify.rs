//! Live notifications: other apps' Windows toasts shown in the notch.
//!
//! `UserNotificationListener` only works for an app with package identity
//! (the sparse package in packaging/) and after the user allows notification
//! access. Without either, the status says so and nothing else happens.
//! Toasts are read, never stored on disk and never sent anywhere.

use std::{
    collections::{HashMap, HashSet},
    sync::Mutex,
    time::{Duration, Instant},
};

use base64::Engine as _;
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use windows::{
    core::{GUID, HSTRING},
    Data::Xml::Dom::XmlDocument,
    Foundation::Size,
    Storage::Streams::DataReader,
    UI::Notifications::{
        KnownNotificationBindings,
        Management::{UserNotificationListener, UserNotificationListenerAccessStatus},
        NotificationKinds, UserNotification,
    },
    Win32::{
        System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_LOCAL_SERVER, COINIT_MULTITHREADED},
        UI::{
            Notifications::INotificationActivationCallback,
            WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY},
        },
    },
};

use crate::{
    error::{AppError, AppResult},
    settings::SettingsState,
};

pub const EVENT: &str = "notify://new";
pub const STATUS_EVENT: &str = "notify://status";
const POLL: Duration = Duration::from_millis(1500);
const KEEP: usize = 30;
/// WhatsApp can post an unread message again under a new toast id.
const REPEAT_WINDOW: Duration = Duration::from_secs(30 * 60);
const WHATSAPP_AUMID: &str = "5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App";
/// WhatsApp's toast activator (its AppxManifest): the COM class Windows calls when its toast is clicked.
const WHATSAPP_ACTIVATOR: GUID = GUID::from_u128(0xbebd6a5e_1b14_4a57_a195_c772d28b6d15);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    /// Turned off in Settings.
    Off,
    /// No package identity: the sparse package isn't registered for this exe.
    NoIdentity,
    /// The user hasn't answered the access prompt yet.
    Unknown,
    /// Access refused (Settings → Privacy → Notifications).
    Denied,
    Allowed,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
    pub id: u32,
    pub app: String,
    pub title: String,
    pub body: String,
    /// App logo as a PNG data URL, when Windows has one.
    pub icon: Option<String>,
    pub at: i64,
    /// From WhatsApp Desktop: `notify_open` can jump to its chat.
    pub whatsapp: bool,
    /// The toast's launch argument. Identifies the chat, so it stays in Rust and is never logged.
    #[serde(skip)]
    launch: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct View {
    pub status: Status,
    pub items: Vec<Notice>,
}

struct State {
    status: Status,
    recent: Vec<Notice>,
}

static STATE: Mutex<State> = Mutex::new(State { status: Status::Unknown, recent: Vec::new() });

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// First text line is the title, the rest the body (ToastGeneric layout).
fn split_texts(texts: Vec<String>) -> (String, String) {
    let mut it = texts.into_iter().map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
    let title = it.next().unwrap_or_default();
    (title, it.collect::<Vec<_>>().join("\n"))
}

/// Ids in `now` that weren't there last time, oldest first.
fn fresh(seen: &HashSet<u32>, now: &[u32]) -> Vec<u32> {
    now.iter().copied().filter(|id| !seen.contains(id)).collect()
}

/// Was this same message posted within the window? Each repeat restarts the window.
// ponytail: an identical message sent on purpose inside the window is skipped too (Windows still shows it). A per-message id from WhatsApp would fix that; the listener API has none.
fn repeated(last: &mut HashMap<(String, String), Instant>, key: (String, String), now: Instant) -> bool {
    last.retain(|_, at| now.duration_since(*at) < REPEAT_WINDOW);
    last.insert(key, now).is_some()
}

fn muted(app: &str, list: &[String]) -> bool {
    list.iter().any(|m| m.trim().eq_ignore_ascii_case(app.trim()))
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

fn logo(n: &UserNotification) -> Option<String> {
    let info = n.AppInfo().ok()?.DisplayInfo().ok()?;
    let stream = info.GetLogo(Size { Width: 64.0, Height: 64.0 }).ok()?.OpenReadAsync().ok()?.join().ok()?;
    let len = stream.Size().ok()? as u32;
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).ok()?).ok()?;
    reader.LoadAsync(len).ok()?.join().ok()?;
    let mut bytes = vec![0u8; len as usize];
    reader.ReadBytes(&mut bytes).ok()?;
    let mime = if bytes.starts_with(b"\x89PNG") { "image/png" } else { "image/jpeg" };
    Some(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

fn read_notice(n: &UserNotification, icons: &mut HashMap<String, Option<String>>) -> Option<Notice> {
    let app = n.AppInfo().ok()?.DisplayInfo().ok()?.DisplayName().ok()?.to_string();
    let binding = n.Notification().ok()?.Visual().ok()?.GetBinding(&KnownNotificationBindings::ToastGeneric().ok()?).ok()?;
    let texts = binding.GetTextElements().ok()?.into_iter().filter_map(|t| t.Text().ok().map(|s| s.to_string())).collect();
    let (title, body) = split_texts(texts);
    let icon = icons.entry(app.clone()).or_insert_with(|| logo(n)).clone();
    let at = n.CreationTime().map(|t| crate::media::unix_ms(t.UniversalTime)).unwrap_or(0);
    let whatsapp = n.AppInfo().ok()?.AppUserModelId().is_ok_and(|id| id == WHATSAPP_AUMID);
    // Read now: WhatsApp may withdraw the toast before it's clicked in Keby.
    let launch = if whatsapp { whatsapp_launch(&title) } else { None };
    Some(Notice { id: n.Id().ok()?, app, title, body, icon, at, whatsapp, launch })
}

/// A toast's text lines and `launch` attribute, from its XML payload.
fn parse_toast(xml: &str) -> Option<(Vec<String>, String)> {
    let doc = XmlDocument::new().ok()?;
    doc.LoadXml(&HSTRING::from(xml)).ok()?;
    let launch = doc.DocumentElement().ok()?.GetAttribute(&HSTRING::from("launch")).ok()?.to_string();
    let texts = doc.GetElementsByTagName(&HSTRING::from("text")).ok()?.into_iter().filter_map(|t| t.InnerText().ok().map(|s| s.to_string())).collect();
    Some((texts, launch))
}

/// The launch argument of WhatsApp's newest toast for this chat title. Windows'
/// listener API hides it, so it's read from Windows' own notification database:
/// read-only, kept in memory, message text ignored.
// ponytail: undocumented table layout; if Windows changes it this returns None and the app opens without the chat.
fn whatsapp_launch(title: &str) -> Option<String> {
    let path = std::path::Path::new(&std::env::var_os("LOCALAPPDATA")?).join(r"Microsoft\Windows\Notifications\wpndatabase.db");
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    let mut stmt = conn
        .prepare(
            "SELECT n.Payload FROM Notification n JOIN NotificationHandler h ON h.RecordId = n.HandlerId
             WHERE h.PrimaryId = ?1 AND n.Type = 'toast' ORDER BY n.ArrivalTime DESC",
        )
        .ok()?;
    let rows = stmt.query_map([WHATSAPP_AUMID], |r| Ok(String::from_utf8_lossy(r.get_ref(0)?.as_bytes()?).into_owned())).ok()?;
    let found = rows.flatten().find_map(|xml| launch_for(&xml, title));
    found
}

fn launch_for(xml: &str, title: &str) -> Option<String> {
    let (texts, launch) = parse_toast(xml)?;
    (split_texts(texts).0 == title && !launch.is_empty()).then_some(launch)
}

/// Does what Windows does when the toast is clicked: hands its launch argument
/// to the app's activator, and the app opens that chat or group.
fn activate_whatsapp(launch: &str) -> windows::core::Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        // Keby holds the user's click; pass the right to come to the front along.
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let activator: INotificationActivationCallback = CoCreateInstance(&WHATSAPP_ACTIVATOR, None, CLSCTX_LOCAL_SERVER)?;
        activator.Activate(&HSTRING::from(WHATSAPP_AUMID), &HSTRING::from(launch), &[])
    }
}

fn set_status(app: &AppHandle, s: Status) {
    let changed = {
        let mut st = state();
        std::mem::replace(&mut st.status, s) != s
    };
    if changed {
        let _ = app.emit(STATUS_EVENT, s);
    }
}

/// Polls the Action Center for new toasts (the change event isn't reliable for
/// desktop apps). Existing toasts at start are not replayed.
pub fn watch(app: AppHandle) {
    std::thread::spawn(move || {
        let mut seen: Option<HashSet<u32>> = None;
        let mut icons = HashMap::new();
        let mut whatsapp_last = HashMap::new();
        loop {
            let prefs = app.state::<SettingsState>().get();
            let l = listener();
            let status = if prefs.notify_enabled { read_status(l.as_ref()) } else { Status::Off };
            set_status(&app, status);
            if status != Status::Allowed {
                seen = None;
                std::thread::sleep(POLL * 2);
                continue;
            }
            let list = l.and_then(|l| l.GetNotificationsAsync(NotificationKinds::Toast).ok()).and_then(|op| op.join().ok());
            if let Some(list) = list {
                let all: Vec<UserNotification> = list.into_iter().collect();
                let ids: Vec<u32> = all.iter().filter_map(|n| n.Id().ok()).collect();
                if let Some(prev) = &seen {
                    for id in fresh(prev, &ids) {
                        let Some(n) = all.iter().find(|n| n.Id().ok() == Some(id)) else { continue };
                        let Some(notice) = read_notice(n, &mut icons) else { continue };
                        if muted(&notice.app, &prefs.notify_muted_apps) {
                            continue;
                        }
                        if notice.whatsapp && repeated(&mut whatsapp_last, (notice.title.clone(), notice.body.clone()), Instant::now()) {
                            continue;
                        }
                        {
                            let mut st = state();
                            st.recent.insert(0, notice.clone());
                            st.recent.truncate(KEEP);
                        }
                        let _ = app.emit(EVENT, notice);
                    }
                }
                seen = Some(ids.into_iter().collect());
            }
            std::thread::sleep(POLL);
        }
    });
}

#[tauri::command]
pub fn notify_get() -> View {
    let st = state();
    View { status: st.status, items: st.recent.clone() }
}

/// Shows Windows' consent prompt. Must start on the UI thread; the answer
/// arrives as a status event.
#[tauri::command]
pub fn notify_request_access(app: AppHandle) -> AppResult<()> {
    let handle = app.clone();
    app.run_on_main_thread(move || {
        let Some(l) = listener() else { return };
        let Ok(op) = l.RequestAccessAsync() else { return };
        let h = handle.clone();
        let _ = op.when(move |_| set_status(&h, read_status(listener().as_ref())));
    })?;
    Ok(())
}

/// Removes the toast from Keby's list and from the Action Center.
#[tauri::command]
pub fn notify_dismiss(id: u32) -> AppResult<()> {
    state().recent.retain(|n| n.id != id);
    if let Some(l) = listener() {
        l.RemoveNotification(id).map_err(AppError::from)?;
    }
    Ok(())
}

/// Opens the WhatsApp chat or group a notification came from (or just WhatsApp,
/// when the toast's launch argument can't be found). Like clicking the toast, it
/// also leaves the list and the Action Center.
#[tauri::command]
pub fn notify_open(id: u32) -> AppResult<()> {
    let notice = {
        let mut st = state();
        let at = st.recent.iter().position(|n| n.id == id && n.whatsapp).ok_or(AppError::NotFound)?;
        st.recent.remove(at)
    };
    // COM can wait on WhatsApp starting up; not on the UI thread.
    std::thread::spawn(move || {
        let launch = notice.launch.clone().or_else(|| whatsapp_launch(&notice.title));
        let opened = launch.as_deref().is_some_and(|l| {
            activate_whatsapp(l).inspect_err(|e| log::warn!("whatsapp activation failed: {e}")).is_ok()
        });
        if !opened {
            log::info!("opening WhatsApp without a chat");
            let _ = std::process::Command::new("explorer.exe").arg(format!(r"shell:AppsFolder\{WHATSAPP_AUMID}")).spawn();
        }
        if let Some(l) = listener() {
            let _ = l.RemoveNotification(id);
        }
    });
    Ok(())
}

/// Clears Keby's list only; the Action Center keeps its toasts.
#[tauri::command]
pub fn notify_clear() {
    state().recent.clear();
}

#[tauri::command]
pub fn open_notification_settings() -> AppResult<()> {
    std::process::Command::new("explorer.exe").arg("ms-settings:privacy-notifications").spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_then_body() {
        let t = |v: &[&str]| split_texts(v.iter().map(|s| s.to_string()).collect());
        assert_eq!(t(&["Ani", "Halo!", "Lagi di mana?"]), ("Ani".into(), "Halo!\nLagi di mana?".into()));
        assert_eq!(t(&["  ", "Only line "]), ("Only line".into(), String::new()));
        assert_eq!(t(&[]), (String::new(), String::new()));
    }

    #[test]
    fn launch_comes_from_the_toast_with_this_title() {
        let xml = r#"<toast launch="action=viewMessage&amp;chat=1"><visual><binding template="ToastGeneric"><text>Ani &amp; Budi</text><text>Halo</text></binding></visual></toast>"#;
        assert_eq!(launch_for(xml, "Ani & Budi").as_deref(), Some("action=viewMessage&chat=1"));
        assert_eq!(launch_for(xml, "Grup lain"), None);
        assert_eq!(launch_for(r#"<toast><visual><binding template="ToastGeneric"><text>Ani</text></binding></visual></toast>"#, "Ani"), None);
        assert_eq!(launch_for("not xml", "Ani"), None);
    }

    #[test]
    fn only_new_ids_are_fresh() {
        let seen: HashSet<u32> = [1, 2, 3].into();
        assert_eq!(fresh(&seen, &[2, 3, 4, 5]), vec![4, 5]);
        assert!(fresh(&seen, &[1, 2]).is_empty());
    }

    #[test]
    fn same_message_only_counts_as_new_again_after_the_window() {
        let mut last = HashMap::new();
        let key = || ("Ani".to_string(), "Halo".to_string());
        let t0 = Instant::now();
        let min = |m: u64| t0 + Duration::from_secs(m * 60);
        assert!(!repeated(&mut last, key(), t0));
        assert!(repeated(&mut last, key(), min(20)));
        // The repeat at 20 restarted the window.
        assert!(repeated(&mut last, key(), min(45)));
        assert!(!repeated(&mut last, ("Ani".to_string(), "Lagi apa".to_string()), min(45)));
        assert!(!repeated(&mut last, key(), min(76)));
    }

    #[test]
    fn mute_ignores_case_and_spaces() {
        let list = vec![" WhatsApp ".to_string()];
        assert!(muted("whatsapp", &list));
        assert!(!muted("Teams", &list));
    }
}
