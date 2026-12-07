//! System output volume (the default playback device), via Core Audio: the same
//! level as the slider in Windows' volume flyout. Windows' media session has no
//! volume control, so this is the honest equivalent.

use serde::Serialize;
use windows::Win32::{
    Media::Audio::{eConsole, eRender, Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator, MMDeviceEnumerator},
    System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED},
};

use crate::error::{AppError, AppResult};

#[derive(Debug, Serialize)]
pub struct Volume {
    /// 0.0..=1.0
    pub level: f32,
    pub muted: bool,
}

fn endpoint() -> AppResult<IAudioEndpointVolume> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = devices
            .GetDefaultAudioEndpoint(eRender, eConsole)
            .map_err(|_| AppError::Invalid(crate::error::tr("No speakers or headphones are connected.", "Nggak ada speaker atau headphone yang tersambung.")))?;
        Ok(device.Activate(CLSCTX_ALL, None)?)
    }
}

fn read(ep: &IAudioEndpointVolume) -> AppResult<Volume> {
    unsafe { Ok(Volume { level: ep.GetMasterVolumeLevelScalar()?, muted: ep.GetMute()?.as_bool() }) }
}

/// Current volume, for the HUD poller (caller's thread must have COM initialised).
pub fn read_now() -> AppResult<Volume> {
    read(&endpoint()?)
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> AppResult<T> + Send + 'static) -> AppResult<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| AppError::Invalid(e.to_string()))?
}

#[tauri::command]
pub async fn volume_get() -> AppResult<Volume> {
    blocking(|| read(&endpoint()?)).await
}

/// Set level and/or mute. Raising the level from 0 also unmutes, like Windows does.
#[tauri::command]
pub async fn volume_set(level: Option<f32>, muted: Option<bool>) -> AppResult<Volume> {
    blocking(move || {
        let ep = endpoint()?;
        unsafe {
            if let Some(l) = level {
                let l = if l.is_finite() { l.clamp(0.0, 1.0) } else { 0.0 };
                ep.SetMasterVolumeLevelScalar(l, std::ptr::null())?;
                if l > 0.0 && muted.is_none() {
                    ep.SetMute(false, std::ptr::null())?;
                }
            }
            if let Some(m) = muted {
                ep.SetMute(m, std::ptr::null())?;
            }
        }
        read(&ep)
    })
    .await
}
