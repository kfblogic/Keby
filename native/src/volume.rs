//! System output volume (the default playback device) via Core Audio. Port of
//! `src-tauri/src/volume.rs`.

use windows::Win32::{
    Media::Audio::{eConsole, eRender, Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator, MMDeviceEnumerator},
    System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED},
};

use crate::island::Island;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Volume {
    /// 0.0..=1.0
    pub level: f32,
    pub muted: bool,
}

pub fn clamp_level(level: f32) -> f32 {
    if level.is_finite() { level.clamp(0.0, 1.0) } else { 0.0 }
}

fn endpoint() -> Result<IAudioEndpointVolume, String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(|e| e.to_string())?;
        let device = devices.GetDefaultAudioEndpoint(eRender, eConsole).map_err(|e| e.to_string())?;
        device.Activate(CLSCTX_ALL, None).map_err(|e| e.to_string())
    }
}

fn read_ep(ep: &IAudioEndpointVolume) -> Result<Volume, String> {
    unsafe {
        Ok(Volume {
            level: ep.GetMasterVolumeLevelScalar().map_err(|e| e.to_string())?,
            muted: ep.GetMute().map_err(|e| e.to_string())?.as_bool(),
        })
    }
}

pub fn read_now() -> Result<Volume, String> {
    read_ep(&endpoint()?)
}

/// Set level and/or mute. Raising the level from 0 also unmutes, like Windows does.
pub fn set(level: Option<f32>, muted: Option<bool>) -> Result<Volume, String> {
    let ep = endpoint()?;
    unsafe {
        if let Some(l) = level {
            let l = clamp_level(l);
            ep.SetMasterVolumeLevelScalar(l, std::ptr::null()).map_err(|e| e.to_string())?;
            if l > 0.0 && muted.is_none() {
                ep.SetMute(false, std::ptr::null()).map_err(|e| e.to_string())?;
            }
        }
        if let Some(m) = muted {
            ep.SetMute(m, std::ptr::null()).map_err(|e| e.to_string())?;
        }
    }
    read_ep(&ep)
}

pub fn refresh_async() {
    std::thread::spawn(|| {
        let res = read_now();
        let _ = slint::invoke_from_event_loop(move || Island::with(|i| i.volume_updated(res)));
    });
}

pub fn set_async(level: Option<f32>, muted: Option<bool>) {
    std::thread::spawn(move || {
        let res = set(level, muted);
        let _ = slint::invoke_from_event_loop(move || Island::with(|i| i.volume_updated(res)));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_level_including_non_finite() {
        assert_eq!(clamp_level(0.5), 0.5);
        assert_eq!(clamp_level(-0.2), 0.0);
        assert_eq!(clamp_level(1.8), 1.0);
        assert_eq!(clamp_level(f32::NAN), 0.0);
        assert_eq!(clamp_level(f32::INFINITY), 0.0);
    }
}
