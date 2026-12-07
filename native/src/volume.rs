//! System output volume (the default playback device) via Core Audio. Port of
//! `src-tauri/src/volume.rs`.

use std::sync::{Arc, Condvar, Mutex, OnceLock};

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

fn apply_ep(ep: &IAudioEndpointVolume, level: Option<f32>, muted: Option<bool>) -> Result<Volume, String> {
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
    read_ep(ep)
}

/// Set level and/or mute. Raising the level from 0 also unmutes, like Windows does.
pub fn set(level: Option<f32>, muted: Option<bool>) -> Result<Volume, String> {
    apply_ep(&endpoint()?, level, muted)
}

pub fn refresh_async() {
    std::thread::spawn(|| {
        let res = read_now();
        let _ = slint::invoke_from_event_loop(move || Island::with(|i| i.volume_updated(res)));
    });
}

#[derive(Default)]
struct Pending {
    level: Option<f32>,
    muted: Option<bool>,
    dirty: bool,
    seq: u64,
}

impl Pending {
    fn merge(&mut self, level: Option<f32>, muted: Option<bool>) {
        if let Some(l) = level {
            self.level = Some(l);
        }
        if let Some(m) = muted {
            self.muted = Some(m);
        }
        self.dirty = true;
        self.seq = self.seq.wrapping_add(1);
    }

    fn take(&mut self) -> Option<(Option<f32>, Option<bool>, u64)> {
        if !self.dirty {
            return None;
        }
        self.dirty = false;
        Some((self.level.take(), self.muted.take(), self.seq))
    }
}

fn writer() -> &'static Arc<(Mutex<Pending>, Condvar)> {
    static WRITER: OnceLock<Arc<(Mutex<Pending>, Condvar)>> = OnceLock::new();
    WRITER.get_or_init(|| {
        let shared = Arc::new((Mutex::new(Pending::default()), Condvar::new()));
        let bg = shared.clone();
        std::thread::spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            loop {
                let (level, muted, seq) = {
                    let mut guard = bg.0.lock().unwrap_or_else(|e| e.into_inner());
                    loop {
                        if let Some(job) = guard.take() {
                            break job;
                        }
                        guard = bg.1.wait(guard).unwrap_or_else(|e| e.into_inner());
                    }
                };
                let res = set(level, muted);
                // Skip stale UI notifications when the user is still dragging and already sent a newer value.
                let latest = bg.0.lock().unwrap_or_else(|e| e.into_inner()).seq == seq;
                if latest {
                    let _ = slint::invoke_from_event_loop(move || Island::with(|i| i.volume_updated(res)));
                }
            }
        });
        shared
    })
}

/// Coalesces rapid slider drags onto one worker thread (latest-wins).
pub fn set_async(level: Option<f32>, muted: Option<bool>) {
    let w = writer();
    w.0.lock().unwrap_or_else(|e| e.into_inner()).merge(level, muted);
    w.1.notify_one();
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

    #[test]
    fn pending_coalesces_to_latest_values() {
        let mut p = Pending::default();
        assert_eq!(p.take(), None);
        p.merge(Some(0.2), None);
        p.merge(Some(0.6), None);
        p.merge(None, Some(true));
        let job = p.take().unwrap();
        assert_eq!((job.0, job.1, job.2), (Some(0.6), Some(true), 3));
        assert_eq!(p.take(), None);
    }
}
