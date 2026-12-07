//! System indicators shown in the notch: Caps Lock, output volume, (laptop) brightness,
//! Bluetooth power & devices, and Wi-Fi power & network. Port of `src-tauri/src/hud.rs`.

use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

use windows::{
    core::{w, BSTR, HSTRING},
    Devices::{
        Bluetooth::{BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice},
        Enumeration::DeviceInformation,
        Radios::{Radio, RadioKind, RadioState},
    },
    Networking::Connectivity::{NetworkConnectivityLevel, NetworkInformation},
    Win32::{
        System::{
            Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED},
            Variant::VARIANT,
            Wmi::{IWbemClassObject, IWbemLocator, IWbemServices, WbemLocator, WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY},
        },
        UI::Input::KeyboardAndMouse::{GetKeyState, VK_CAPITAL},
    },
};

use crate::{
    island::Island,
    settings::Language,
    strings::{t, tv},
    volume::Volume,
    HudView,
};

const POLL: Duration = Duration::from_millis(150);
const BRIGHTNESS_EVERY: Duration = Duration::from_millis(450);
const RADIO_EVERY: Duration = Duration::from_millis(1000);
const DEVICES_EVERY: Duration = Duration::from_millis(2000);

#[derive(Debug, Clone, PartialEq)]
pub enum Hud {
    CapsLock { on: bool },
    Volume { level: f32, muted: bool },
    Brightness { level: u8 },
    BluetoothPower { on: bool },
    BluetoothDevice { name: String, connected: bool },
    WifiPower { on: bool },
    WifiNetwork { connected: bool, ssid: String },
}

impl Hud {
    pub fn is_named(&self) -> bool {
        matches!(self, Hud::BluetoothDevice { .. } | Hud::WifiNetwork { .. })
    }
}

fn caps_lock() -> bool {
    unsafe { GetKeyState(VK_CAPITAL.0 as i32) & 1 == 1 }
}

fn connect_wmi() -> Option<IWbemServices> {
    unsafe {
        let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER).ok()?;
        let empty = BSTR::new();
        locator.ConnectServer(&BSTR::from("ROOT\\WMI"), &empty, &empty, &empty, 0, &empty, None).ok()
    }
}

fn brightness(svc: &IWbemServices) -> Option<u8> {
    unsafe {
        let rows = svc
            .ExecQuery(
                &BSTR::from("WQL"),
                &BSTR::from("SELECT CurrentBrightness FROM WmiMonitorBrightness"),
                WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                None,
            )
            .ok()?;
        let mut objs: [Option<IWbemClassObject>; 1] = [None];
        let mut n = 0u32;
        let _ = rows.Next(2000, &mut objs, &mut n);
        let obj = objs[0].take()?;
        let mut v = VARIANT::default();
        obj.Get(w!("CurrentBrightness"), 0, &mut v, None, None).ok()?;
        u32::try_from(&v).ok().map(|b| b.min(100) as u8)
    }
}

fn radio_power(radios: &[Radio], kind: RadioKind) -> Option<bool> {
    radios
        .iter()
        .filter(|r| r.Kind().ok() == Some(kind))
        .map(|r| r.State().ok() == Some(RadioState::On))
        .reduce(|a, b| a || b)
}

fn list_radios() -> Vec<Radio> {
    Radio::GetRadiosAsync()
        .and_then(|op| op.join())
        .map(|v| (0..v.Size().unwrap_or(0)).filter_map(|i| v.GetAt(i).ok()).collect())
        .unwrap_or_default()
}

fn connected_bluetooth() -> Option<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    let selectors = [
        BluetoothDevice::GetDeviceSelectorFromConnectionStatus(BluetoothConnectionStatus::Connected),
        BluetoothLEDevice::GetDeviceSelectorFromConnectionStatus(BluetoothConnectionStatus::Connected),
    ];
    for sel in selectors {
        let sel: HSTRING = sel.ok()?;
        let found = DeviceInformation::FindAllAsyncAqsFilter(&sel).and_then(|op| op.join()).ok()?;
        for i in 0..found.Size().unwrap_or(0) {
            let Ok(d) = found.GetAt(i) else { continue };
            let (Ok(id), Ok(name)) = (d.Id(), d.Name()) else { continue };
            let name = name.to_string_lossy();
            if !name.trim().is_empty() {
                out.insert(id.to_string_lossy(), name);
            }
        }
    }
    Some(out)
}

fn wifi_network() -> Option<String> {
    let profiles = NetworkInformation::GetConnectionProfiles().ok()?;
    (0..profiles.Size().unwrap_or(0)).filter_map(|i| profiles.GetAt(i).ok()).find_map(|p| {
        let wlan = p.IsWlanConnectionProfile().unwrap_or(false);
        let level = p.GetNetworkConnectivityLevel().unwrap_or(NetworkConnectivityLevel::None);
        (wlan && level != NetworkConnectivityLevel::None).then(|| {
            p.WlanConnectionProfileDetails().and_then(|d| d.GetConnectedSsid()).map(|s| s.to_string_lossy()).unwrap_or_default()
        })
    })
}

/// Devices that appeared/disappeared between two snapshots: (name, connected).
pub fn device_changes(before: &BTreeMap<String, String>, after: &BTreeMap<String, String>) -> Vec<(String, bool)> {
    let added = after.iter().filter(|(id, _)| !before.contains_key(*id)).map(|(_, n)| (n.clone(), true));
    let removed = before.iter().filter(|(id, _)| !after.contains_key(*id)).map(|(_, n)| (n.clone(), false));
    added.chain(removed).collect()
}

/// Emit changes only; the first reading of each value is the baseline.
pub struct Watch<T: PartialEq + Copy> {
    last: Option<T>,
}

impl<T: PartialEq + Copy> Watch<T> {
    pub fn new() -> Self {
        Self { last: None }
    }
    pub fn changed(&mut self, now: Option<T>) -> Option<T> {
        let now = now?;
        let prev = self.last.replace(now);
        (prev.is_some() && prev != Some(now)).then_some(now)
    }
}

pub fn start(enabled: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let wmi = connect_wmi();
        if wmi.is_none() {
            log::info!("brightness indicator unavailable (no WMI)");
        }
        let (mut caps, mut vol, mut bright) = (Watch::new(), Watch::new(), Watch::new());
        let mut last_bright = Instant::now() - BRIGHTNESS_EVERY;
        let mut radios = list_radios();
        let (mut bt_power, mut wifi_power) = (Watch::new(), Watch::new());
        let mut wifi: Option<Option<String>> = None;
        let mut devices: Option<BTreeMap<String, String>> = None;
        let (mut last_radio, mut last_devices) = (Instant::now() - RADIO_EVERY, Instant::now() - DEVICES_EVERY);
        loop {
            std::thread::sleep(POLL);
            let on = enabled.load(Ordering::Relaxed);
            let emit = |h: Hud| -> bool {
                if on {
                    slint::invoke_from_event_loop(move || Island::with(|i| i.hud_changed(h))).is_ok()
                } else {
                    true
                }
            };

            if let Some(c) = caps.changed(Some(caps_lock())) {
                if !emit(Hud::CapsLock { on: c }) {
                    return;
                }
            }
            let v = crate::volume::read_now().ok().map(|v| ((v.level * 100.0).round() as u8, v.muted));
            if let Some((level, muted)) = vol.changed(v) {
                let level_f = level as f32 / 100.0;
                // Keep the Music panel slider synced with keyboard volume keys even if HUD is off.
                if slint::invoke_from_event_loop(move || Island::with(|i| i.volume_updated(Ok(Volume { level: level_f, muted })))).is_err() {
                    return;
                }
                if !emit(Hud::Volume { level: level_f, muted }) {
                    return;
                }
            }
            if last_radio.elapsed() >= RADIO_EVERY {
                last_radio = Instant::now();
                if radios.is_empty() {
                    radios = list_radios();
                }
                if let Some(bt_on) = bt_power.changed(radio_power(&radios, RadioKind::Bluetooth)) {
                    if !emit(Hud::BluetoothPower { on: bt_on }) {
                        return;
                    }
                }
                let wifi_on = radio_power(&radios, RadioKind::WiFi);
                if let Some(w_on) = wifi_power.changed(wifi_on) {
                    if !emit(Hud::WifiPower { on: w_on }) {
                        return;
                    }
                }
                let now = wifi_network();
                if let Some(prev) = wifi.replace(now.clone()) {
                    if prev != now {
                        let msg = match now {
                            Some(ssid) => Some(Hud::WifiNetwork { connected: true, ssid }),
                            None if wifi_on == Some(false) => None,
                            None => Some(Hud::WifiNetwork { connected: false, ssid: prev.unwrap_or_default() }),
                        };
                        if let Some(m) = msg {
                            if !emit(m) {
                                return;
                            }
                        }
                    }
                }
            }
            if last_devices.elapsed() >= DEVICES_EVERY {
                last_devices = Instant::now();
                if let Some(now) = connected_bluetooth() {
                    let bt_off = radio_power(&radios, RadioKind::Bluetooth) == Some(false);
                    if let Some(prev) = devices.replace(now.clone()) {
                        for (name, connected) in device_changes(&prev, &now) {
                            if (connected || !bt_off) && !emit(Hud::BluetoothDevice { name, connected }) {
                                return;
                            }
                        }
                    }
                }
            }
            if let Some(svc) = &wmi {
                if last_bright.elapsed() >= BRIGHTNESS_EVERY {
                    last_bright = Instant::now();
                    if let Some(level) = bright.changed(brightness(svc)) {
                        if !emit(Hud::Brightness { level }) {
                            return;
                        }
                    }
                }
            }
        }
    });
}

pub fn view(lang: Language, hud: Option<&Hud>) -> HudView {
    let Some(h) = hud else {
        return HudView::default();
    };
    match h {
        Hud::Volume { level, muted } => {
            let shown = if *muted { 0.0 } else { *level };
            HudView {
                active: true,
                mode: "bar".into(),
                icon: if *muted || shown == 0.0 { "mute" } else { "volume" }.into(),
                accent: true,
                level: shown.clamp(0.0, 1.0),
                percent: format!("{}", (shown * 100.0).round() as i32).into(),
                ..HudView::default()
            }
        }
        Hud::Brightness { level } => {
            let shown = (*level as f32 / 100.0).clamp(0.0, 1.0);
            HudView {
                active: true,
                mode: "bar".into(),
                icon: "sun".into(),
                accent: true,
                level: shown,
                percent: format!("{level}").into(),
                ..HudView::default()
            }
        }
        Hud::CapsLock { on } => HudView {
            active: true,
            mode: "toggle".into(),
            icon: "caps".into(),
            accent: *on,
            title: t(lang, if *on { "hud.capsOn" } else { "hud.capsOff" }).into(),
            ..HudView::default()
        },
        Hud::BluetoothPower { on } => HudView {
            active: true,
            mode: "toggle".into(),
            icon: "bluetooth".into(),
            accent: *on,
            title: t(lang, if *on { "hud.btOn" } else { "hud.btOff" }).into(),
            ..HudView::default()
        },
        Hud::WifiPower { on } => HudView {
            active: true,
            mode: "toggle".into(),
            icon: if *on { "wifi" } else { "wifiOff" }.into(),
            accent: *on,
            title: t(lang, if *on { "hud.wifiOn" } else { "hud.wifiOff" }).into(),
            ..HudView::default()
        },
        Hud::BluetoothDevice { name, connected } => HudView {
            active: true,
            mode: "named".into(),
            icon: "bluetooth".into(),
            accent: *connected,
            title: name.as_str().into(),
            sub: t(lang, if *connected { "hud.btConnected" } else { "hud.btDisconnected" }).into(),
            ..HudView::default()
        },
        Hud::WifiNetwork { connected, ssid } => {
            let title = if *connected {
                if ssid.is_empty() {
                    t(lang, "hud.wifiConnected").to_string()
                } else {
                    tv(lang, "hud.wifiConnectedTo", &[("ssid", ssid)])
                }
            } else {
                t(lang, "hud.wifiDisconnected").to_string()
            };
            HudView {
                active: true,
                mode: "named".into(),
                icon: if *connected { "wifi" } else { "wifiOff" }.into(),
                accent: *connected,
                title: title.into(),
                ..HudView::default()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Language::{En, Id};

    #[test]
    fn reports_connected_and_disconnected_devices() {
        let m = |v: &[(&str, &str)]| v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<BTreeMap<_, _>>();
        let before = m(&[("a", "Buds"), ("b", "Mouse")]);
        let after = m(&[("b", "Mouse"), ("c", "Keyboard")]);
        assert_eq!(device_changes(&before, &after), vec![("Keyboard".into(), true), ("Buds".into(), false)]);
        assert!(device_changes(&after, &after).is_empty());
    }

    #[test]
    fn first_reading_is_baseline_then_changes_only() {
        let mut w = Watch::new();
        assert_eq!(w.changed(Some(40)), None, "startup must not pop a HUD");
        assert_eq!(w.changed(Some(40)), None);
        assert_eq!(w.changed(Some(55)), Some(55));
        assert_eq!(w.changed(None), None, "failed reads are ignored");
        assert_eq!(w.changed(Some(55)), None);
    }

    #[test]
    fn hud_view_formats_all_variants_in_both_languages() {
        assert!(!view(En, None).active);

        let v = view(En, Some(&Hud::Volume { level: 0.42, muted: false }));
        assert_eq!((v.active, v.mode.as_str(), v.icon.as_str(), v.percent.as_str()), (true, "bar", "volume", "42"));
        let vm = view(En, Some(&Hud::Volume { level: 0.42, muted: true }));
        assert_eq!((vm.icon.as_str(), vm.percent.as_str(), vm.level), ("mute", "0", 0.0));

        let br = view(En, Some(&Hud::Brightness { level: 75 }));
        assert_eq!((br.mode.as_str(), br.icon.as_str(), br.percent.as_str()), ("bar", "sun", "75"));

        let caps = view(Id, Some(&Hud::CapsLock { on: true }));
        assert_eq!((caps.mode.as_str(), caps.title.as_str(), caps.accent), ("toggle", "Caps Lock nyala", true));

        let bt = view(Id, Some(&Hud::BluetoothDevice { name: "WH-1000XM5".into(), connected: true }));
        assert_eq!((bt.mode.as_str(), bt.title.as_str(), bt.sub.as_str()), ("named", "WH-1000XM5", "Terhubung"));

        let wifi = view(Id, Some(&Hud::WifiNetwork { connected: true, ssid: "Home".into() }));
        assert_eq!((wifi.mode.as_str(), wifi.title.as_str()), ("named", "Nyambung ke Home"));
        assert_eq!(view(En, Some(&Hud::WifiNetwork { connected: false, ssid: "Home".into() })).icon, "wifiOff");
    }
}
