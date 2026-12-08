//! Win32 helpers: monitor geometry and the island window's style/placement.

use std::ffi::c_void;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::core::BOOL;
use windows::Win32::{
    Foundation::{HWND, LPARAM, POINT, RECT},
    Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, MonitorFromPoint, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW, MONITOR_DEFAULTTOPRIMARY,
    },
    System::Threading::{AttachThreadInput, GetCurrentThreadId},
    UI::{
        HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI},
        WindowsAndMessaging::{
            BringWindowToTop, GetCursorPos, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect,
            GetWindowThreadProcessId, IsIconic, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos,
            ShowWindow, ShowWindowAsync, GWL_EXSTYLE, HWND_NOTOPMOST, HWND_TOPMOST, SWP_ASYNCWINDOWPOS,
            SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSENDCHANGING, SWP_NOSIZE, SWP_NOZORDER,
            SW_HIDE, SW_RESTORE, SW_SHOW, SW_SHOWNA, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
            WS_EX_TRANSPARENT,
        },
    },
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Monitor {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub scale: f64,
}

fn describe(hmon: HMONITOR) -> Option<Monitor> {
    unsafe {
        let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(hmon, &mut info).as_bool() {
            return None;
        }
        let (mut dpi_x, mut dpi_y) = (96u32, 96u32);
        // Falls back to 100% if the DPI query fails.
        let _ = GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
        let r = info.rcMonitor;
        Some(Monitor { x: r.left, y: r.top, width: (r.right - r.left) as u32, scale: dpi_x as f64 / 96.0 })
    }
}

/// The primary monitor's top-left, width (physical px) and DPI scale.
pub fn primary_monitor() -> Option<Monitor> {
    describe(unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) })
}

unsafe extern "system" fn collect(hmon: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
    unsafe { (*(list.0 as *mut Vec<(String, HMONITOR)>)).push((device_name(hmon), hmon)) };
    true.into()
}

/// The display's device name ("\\.\DISPLAY1"), which is what the Settings picker stores.
fn device_name(hmon: HMONITOR) -> String {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    if !unsafe { GetMonitorInfoW(hmon, &mut info as *mut MONITORINFOEXW as *mut MONITORINFO) }.as_bool() {
        return String::new();
    }
    let len = info.szDevice.iter().position(|&c| c == 0).unwrap_or(info.szDevice.len());
    String::from_utf16_lossy(&info.szDevice[..len])
}

/// The connected displays' device names, for the Settings picker.
pub fn monitor_names() -> Vec<String> {
    let mut list: Vec<(String, HMONITOR)> = Vec::new();
    unsafe { EnumDisplayMonitors(None, None, Some(collect), LPARAM(&mut list as *mut _ as isize)) }.ok().ok();
    list.into_iter().map(|(name, _)| name).collect()
}

/// The monitor called `name`; the primary one when the name is empty or that screen is unplugged.
pub fn monitor_named(name: &str) -> Option<Monitor> {
    if !name.is_empty() {
        let mut list: Vec<(String, HMONITOR)> = Vec::new();
        unsafe { EnumDisplayMonitors(None, None, Some(collect), LPARAM(&mut list as *mut _ as isize)) }.ok().ok();
        if let Some(m) = list.iter().find(|(n, _)| n == name).and_then(|(_, h)| describe(*h)) {
            return Some(m);
        }
    }
    primary_monitor()
}

pub fn hwnd_of(window: &slint::Window) -> Option<HWND> {
    match window.window_handle().window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(HWND(h.hwnd.get() as *mut c_void)),
        _ => None,
    }
}

/// Hide from the taskbar and Alt+Tab, never take focus, stay on top, and snap to (x, y).
pub fn tune(hwnd: HWND, x: i32, y: i32) -> windows::core::Result<()> {
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) | (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) as isize;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex);
        SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOSENDCHANGING)
    }
}

pub fn rect_of(hwnd: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut r).ok()? };
    Some(r)
}

/// Click-through (the cursor falls to the app below) while the cursor is off the pill.
/// WS_EX_TRANSPARENT only lets hits fall through on a layered window, so both bits go together
/// (what winit's `set_cursor_hittest` does). The pill stays visible: checked by sampling pixels.
pub fn set_click_through(hwnd: HWND, on: bool) {
    let bits = (WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0) as isize;
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let want = if on { ex | bits } else { ex & !bits };
        if want != ex {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, want);
        }
    }
}

/// Re-assert topmost. Async: the caller never waits on the window's thread.
pub fn raise(hwnd: HWND) {
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS;
    unsafe {
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
    }
}

/// Async, like `raise`. `SWP_NOSENDCHANGING` stops Windows/winit from clamping flush-top or overhanging coordinates.
pub fn move_to(hwnd: HWND, x: i32, y: i32) {
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            None,
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOSENDCHANGING | SWP_ASYNCWINDOWPOS,
        );
    }
}

/// Async: called from the watcher thread, which never waits on the UI thread. NA: coming back
/// must not take focus.
pub fn show(hwnd: HWND, visible: bool) {
    unsafe {
        let _ = ShowWindowAsync(hwnd, if visible { SW_SHOWNA } else { SW_HIDE });
    }
}

/// Brings a normal app window (e.g. Settings) to the foreground even when opened from a
/// no-activate overlay or the system tray while another app owns foreground focus.
pub fn bring_to_front(hwnd: HWND) {
    unsafe {
        let _ = ShowWindow(hwnd, if IsIconic(hwnd).as_bool() { SW_RESTORE } else { SW_SHOW });
        let fg = GetForegroundWindow();
        let cur_tid = GetCurrentThreadId();
        let fg_tid = if fg.is_invalid() { 0 } else { GetWindowThreadProcessId(fg, None) };
        let attached = fg_tid != 0 && fg_tid != cur_tid && AttachThreadInput(cur_tid, fg_tid, true).as_bool();
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
        let _ = SetWindowPos(hwnd, Some(HWND_NOTOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);
        if attached {
            let _ = AttachThreadInput(cur_tid, fg_tid, false);
        }
    }
}

/// Cursor position, the window's physical rectangle and its DPI scale.
pub fn cursor_state(hwnd: HWND) -> Option<(POINT, RECT, f64)> {
    let (mut pt, mut r) = (POINT::default(), RECT::default());
    unsafe {
        GetCursorPos(&mut pt).ok()?;
        GetWindowRect(hwnd, &mut r).ok()?;
        Some((pt, r, GetDpiForWindow(hwnd) as f64 / 96.0))
    }
}
