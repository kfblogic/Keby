//! Win32 helpers: monitor geometry and the island window's style/placement.

use std::{
    ffi::c_void,
    sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, Ordering},
};

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::core::BOOL;
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, MonitorFromPoint, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
        MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY,
    },
    System::Threading::{AttachThreadInput, GetCurrentThreadId},
    UI::{
        HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI},
        WindowsAndMessaging::{
            BringWindowToTop, CallWindowProcW, DefWindowProcW, GetCursorPos, GetForegroundWindow,
            GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
            SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, ShowWindow, ShowWindowAsync,
            GWLP_WNDPROC, GWL_EXSTYLE, HWND_NOTOPMOST, HWND_TOPMOST, SWP_ASYNCWINDOWPOS, SWP_HIDEWINDOW,
            SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSENDCHANGING, SWP_NOSIZE, SWP_NOZORDER,
            SW_HIDE, SW_RESTORE, SW_SHOW, SW_SHOWNA, WINDOWPOS, WM_CLOSE, WM_DESTROY,
            WM_WINDOWPOSCHANGING, WNDPROC, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
            WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
        },
    },
};

static ANCHOR_X: AtomicI32 = AtomicI32::new(0);
static ANCHOR_Y: AtomicI32 = AtomicI32::new(0);
static ANCHOR_LOCKED: AtomicBool = AtomicBool::new(false);
static EXPECTED_HIDDEN: AtomicBool = AtomicBool::new(false);
static ORIG_WNDPROC: AtomicIsize = AtomicIsize::new(0);

/// Rewrites external `SetWindowPos` moves (e.g. top menu bars like MyDockFinder pushing windows
/// below their 30px bar) back to Keby's locked top-edge anchor before DWM moves a pixel.
fn clamp_windowpos(locked: bool, expected_hidden: bool, target: (i32, i32), flags: &mut u32, x: &mut i32, y: &mut i32) {
    if locked && !expected_hidden {
        *flags &= !SWP_HIDEWINDOW.0;
    }
    if locked && (*flags & SWP_NOMOVE.0) == 0 {
        *x = target.0;
        *y = target.1;
    }
}

fn should_force_topmost(locked: bool, flags: u32) -> bool {
    locked && (flags & (SWP_NOZORDER.0 | SWP_HIDEWINDOW.0)) == 0
}

/// The island only quits from the tray menu or updater; ignore external `WM_CLOSE` messages.
fn should_block_close(locked: bool, msg: u32) -> bool {
    locked && msg == WM_CLOSE
}

unsafe extern "system" fn anchor_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if should_block_close(ANCHOR_LOCKED.load(Ordering::Acquire), msg) {
        log::warn!("island window received WM_CLOSE; ignoring");
        return LRESULT(0);
    }
    if msg == WM_DESTROY {
        log::info!("island window received WM_DESTROY");
    }
    let orig = ORIG_WNDPROC.load(Ordering::Acquire);
    let res = if orig != 0 {
        let proc: WNDPROC = unsafe { std::mem::transmute(orig) };
        unsafe { CallWindowProcW(proc, hwnd, msg, wparam, lparam) }
    } else {
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    };
    if msg == WM_WINDOWPOSCHANGING && lparam.0 != 0 {
        let wp = unsafe { &mut *(lparam.0 as *mut WINDOWPOS) };
        let locked = ANCHOR_LOCKED.load(Ordering::Acquire);
        let expected_hidden = EXPECTED_HIDDEN.load(Ordering::Acquire);
        let target = (ANCHOR_X.load(Ordering::Relaxed), ANCHOR_Y.load(Ordering::Relaxed));
        clamp_windowpos(locked, expected_hidden, target, &mut wp.flags.0, &mut wp.x, &mut wp.y);
        if should_force_topmost(locked, wp.flags.0) {
            wp.hwndInsertAfter = HWND_TOPMOST;
        }
    }
    res
}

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

/// The monitor currently containing the mouse cursor, falling back to the primary monitor.
pub fn active_monitor() -> Option<Monitor> {
    let mut pt = POINT::default();
    if unsafe { GetCursorPos(&mut pt) }.is_ok() {
        if let Some(m) = describe(unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) }) {
            return Some(m);
        }
    }
    primary_monitor()
}

/// The monitor called `name`; the active monitor (under the cursor) when `name` is empty,
/// or the primary monitor if a named screen is unplugged.
pub fn monitor_named(name: &str) -> Option<Monitor> {
    if name.is_empty() {
        return active_monitor();
    }
    let mut list: Vec<(String, HMONITOR)> = Vec::new();
    unsafe { EnumDisplayMonitors(None, None, Some(collect), LPARAM(&mut list as *mut _ as isize)) }.ok().ok();
    list.iter()
        .find(|(n, _)| n == name)
        .and_then(|(_, h)| describe(*h))
        .or_else(primary_monitor)
}

pub fn hwnd_of(window: &slint::Window) -> Option<HWND> {
    match window.window_handle().window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(HWND(h.hwnd.get() as *mut c_void)),
        _ => None,
    }
}

/// Hide from the taskbar and Alt+Tab, never take focus, lock the anchor against external top
/// bars (e.g. MyDockFinder), stay on top, and snap to (x, y).
pub fn tune(hwnd: HWND, x: i32, y: i32) -> windows::core::Result<()> {
    ANCHOR_X.store(x, Ordering::Relaxed);
    ANCHOR_Y.store(y, Ordering::Relaxed);
    ANCHOR_LOCKED.store(true, Ordering::Release);
    unsafe {
        let ex = (GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & !(WS_EX_APPWINDOW.0 as isize))
            | (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) as isize;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex);
        if ORIG_WNDPROC.load(Ordering::Acquire) == 0 {
            let prev = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, anchor_wnd_proc as *const () as isize);
            if prev != 0 {
                ORIG_WNDPROC.store(prev, Ordering::Release);
            }
        }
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

/// Async, like `raise`. Updates the locked anchor before moving and re-asserts topmost so the
/// notch stays flush at the top edge above external bars even after switching monitors.
pub fn move_to(hwnd: HWND, x: i32, y: i32) {
    ANCHOR_X.store(x, Ordering::Relaxed);
    ANCHOR_Y.store(y, Ordering::Relaxed);
    ANCHOR_LOCKED.store(true, Ordering::Release);
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOSENDCHANGING | SWP_ASYNCWINDOWPOS,
        );
    }
}

/// Async: called from the watcher thread, which never waits on the UI thread. NA: coming back
/// must not take focus.
pub fn show(hwnd: HWND, visible: bool) {
    EXPECTED_HIDDEN.store(!visible, Ordering::Release);
    unsafe {
        let _ = ShowWindowAsync(hwnd, if visible { SW_SHOWNA } else { SW_HIDE });
    }
}

pub fn is_visible(hwnd: HWND) -> bool {
    unsafe { IsWindowVisible(hwnd).as_bool() }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_windowpos_locks_external_moves_and_blocks_external_hide() {
        let (mut x, mut y, mut flags) = (253, 30, SWP_HIDEWINDOW.0);
        clamp_windowpos(true, false, (253, 0), &mut flags, &mut x, &mut y);
        assert_eq!((x, y), (253, 0));
        assert_eq!(flags & SWP_HIDEWINDOW.0, 0);

        // Allows intentional hide (fullscreen / user hidden).
        let (mut hx, mut hy, mut hflags) = (253, 0, SWP_HIDEWINDOW.0 | SWP_NOMOVE.0);
        clamp_windowpos(true, true, (253, 0), &mut hflags, &mut hx, &mut hy);
        assert_ne!(hflags & SWP_HIDEWINDOW.0, 0);

        // Respects SWP_NOMOVE and unlocked state.
        let (mut x2, mut y2, mut f2) = (253, 30, SWP_NOMOVE.0);
        clamp_windowpos(true, false, (253, 0), &mut f2, &mut x2, &mut y2);
        assert_eq!((x2, y2), (253, 30));

        let mut f3 = 0;
        clamp_windowpos(false, false, (253, 0), &mut f3, &mut x2, &mut y2);
        assert_eq!((x2, y2), (253, 30));
    }

    #[test]
    fn force_topmost_skips_hide_and_nozorder() {
        assert!(should_force_topmost(true, 0));
        assert!(!should_force_topmost(true, SWP_NOZORDER.0));
        assert!(!should_force_topmost(true, SWP_HIDEWINDOW.0));
        assert!(!should_force_topmost(false, 0));
    }

    #[test]
    fn block_close_only_blocks_wm_close_when_locked() {
        assert!(should_block_close(true, WM_CLOSE));
        assert!(!should_block_close(false, WM_CLOSE));
        assert!(!should_block_close(true, WM_DESTROY));
        assert!(!should_block_close(true, WM_WINDOWPOSCHANGING));
    }
}
