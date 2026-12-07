//! System indicators shown in the notch, like macOS HUDs: Caps Lock, output
//! volume and (laptop) display brightness. A background thread polls cheap
//! system state and emits `hud://changed` only when something changes, so the
//! island can show it briefly.
//!
//! - Caps Lock: toggle bit of `GetKeyState(VK_CAPITAL)`.
//! - Volume: default playback device via Core Audio (see `volume.rs`).
//! - Brightness: WMI `WmiMonitorBrightness` (internal laptop panels only;
//!   external monitors don't report through WMI, so nothing is shown for them).
//! - Bluetooth / Wi-Fi power: `Windows.Devices.Radios` (the Quick Settings toggles).
//! - Bluetooth devices: connected classic + LE devices, diffed every 2 s.
//! - Wi-Fi network: connected WLAN profile. Windows 11 24H2+ only reveals the
//!   network name to apps with location access; without it we say "connected".

use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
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

use crate::settings::SettingsState;

pub const EVENT: &str = "hud://changed";
const POLL: Duration = Duration::from_millis(150);
/// WMI queries cost more than the other reads; brightness keys still feel instant.
const BRIGHTNESS_EVERY: Duration = Duration::from_millis(450);
const RADIO_EVERY: Duration = Duration::from_millis(1000);
const DEVICES_EVERY: Duration = Duration::from_millis(2000);

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Hud {
    CapsLock { on: bool },
    Volume { level: f32, muted: bool },
    /// 0..=100
    Brightness { level: u8 },
    BluetoothPower { on: bool },
    BluetoothDevice { name: String, connected: bool },
    WifiPower { on: bool },
    /// `ssid` empty when Windows hides the name (no location access).
    WifiNetwork { connected: bool, ssid: String },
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

/// Power state per radio kind, from the radios found at startup (re-listed if none).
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

/// Connected Bluetooth devices (classic + LE) as id -> name.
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

/// Connected Wi-Fi network: Some(ssid) (maybe empty if hidden), None when not on Wi-Fi.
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
    /// Returns the new value when it differs from the previous reading.
    pub fn changed(&mut self, now: Option<T>) -> Option<T> {
        let now = now?;
        let prev = self.last.replace(now);
        (prev.is_some() && prev != Some(now)).then_some(now)
    }
}

pub fn watch(app: AppHandle) {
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
        let mut wifi: Option<Option<String>> = None; // None = not read yet
        let mut devices: Option<BTreeMap<String, String>> = None;
        let (mut last_radio, mut last_devices) = (Instant::now() - RADIO_EVERY, Instant::now() - DEVICES_EVERY);
        loop {
            std::thread::sleep(POLL);
            let enabled = app.state::<SettingsState>().get().hud_enabled;
            let emit = |h: Hud| {
                if enabled {
                    let _ = app.emit(EVENT, h);
                }
            };

            if let Some(on) = caps.changed(Some(caps_lock())) {
                emit(Hud::CapsLock { on });
            }
            let v = crate::volume::read_now().ok().map(|v| ((v.level * 100.0).round() as u8, v.muted));
            if let Some((level, muted)) = vol.changed(v) {
                emit(Hud::Volume { level: level as f32 / 100.0, muted });
            }
            if last_radio.elapsed() >= RADIO_EVERY {
                last_radio = Instant::now();
                if radios.is_empty() {
                    radios = list_radios(); // adapter may appear after startup
                }
                if let Some(on) = bt_power.changed(radio_power(&radios, RadioKind::Bluetooth)) {
                    emit(Hud::BluetoothPower { on });
                }
                let wifi_on = radio_power(&radios, RadioKind::WiFi);
                if let Some(on) = wifi_power.changed(wifi_on) {
                    emit(Hud::WifiPower { on });
                }
                let now = wifi_network();
                if let Some(prev) = wifi.replace(now.clone()) {
                    if prev != now {
                        match now {
                            Some(ssid) => emit(Hud::WifiNetwork { connected: true, ssid }),
                            // Turning Wi-Fi off already said so; don't follow it with "disconnected".
                            None if wifi_on == Some(false) => {}
                            None => emit(Hud::WifiNetwork { connected: false, ssid: prev.unwrap_or_default() }),
                        }
                    }
                }
            }
            if last_devices.elapsed() >= DEVICES_EVERY {
                last_devices = Instant::now();
                if let Some(now) = connected_bluetooth() {
                    // With Bluetooth switched off, every device "disconnects": stay quiet.
                    let bt_off = radio_power(&radios, RadioKind::Bluetooth) == Some(false);
                    if let Some(prev) = devices.replace(now.clone()) {
                        for (name, connected) in device_changes(&prev, &now) {
                            if connected || !bt_off {
                                emit(Hud::BluetoothDevice { name, connected });
                            }
                        }
                    }
                }
            }
            if let Some(svc) = &wmi {
                if last_bright.elapsed() >= BRIGHTNESS_EVERY {
                    last_bright = Instant::now();
                    if let Some(level) = bright.changed(brightness(svc)) {
                        emit(Hud::Brightness { level });
                    }
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
