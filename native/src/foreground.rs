//! When the island should step aside: a fullscreen app, or the Win+Shift+S capture overlay
//! (its toolbar sits right under the notch). Port of the checks in src-tauri/src/island.rs.

use windows::{
    core::PWSTR,
    Win32::{
        Foundation::{CloseHandle, HWND, RECT},
        Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL},
        System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION},
        UI::WindowsAndMessaging::{GetClassNameW, GetWindowLongW, GetWindowRect, GetWindowThreadProcessId, IsZoomed, GWL_STYLE, WS_CAPTION},
    },
};

/// `[left, top, right, bottom]`
fn covers_monitor(window: [i32; 4], monitor: [i32; 4]) -> bool {
    window[0] <= monitor[0] && window[1] <= monitor[1] && window[2] >= monitor[2] && window[3] >= monitor[3]
}

/// Is `fg` fullscreen on the island's monitor? Maximized windows with a title bar don't
/// count (they cover the monitor when the taskbar auto-hides), nor does the desktop.
pub fn fullscreen_over(fg: HWND, island: HWND) -> bool {
    unsafe {
        let monitor = MonitorFromWindow(fg, MONITOR_DEFAULTTONULL);
        if monitor.is_invalid() || monitor != MonitorFromWindow(island, MONITOR_DEFAULTTONEAREST) {
            return false;
        }
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let mut r = RECT::default();
        if !GetMonitorInfoW(monitor, &mut info).as_bool() || GetWindowRect(fg, &mut r).is_err() {
            return false;
        }
        let m = info.rcMonitor;
        if !covers_monitor([r.left, r.top, r.right, r.bottom], [m.left, m.top, m.right, m.bottom]) {
            return false;
        }
        let caption = WS_CAPTION.0;
        if IsZoomed(fg).as_bool() && GetWindowLongW(fg, GWL_STYLE) as u32 & caption == caption {
            return false;
        }
        let mut class = [0u16; 32];
        let n = GetClassNameW(fg, &mut class) as usize;
        let class = String::from_utf16_lossy(&class[..n]);
        class != "Progman" && class != "WorkerW"
    }
}

/// For the log: a foreground window that fills most of its monitor, with everything
/// `fullscreen_over` looks at, so a "the notch didn't hide" report can be read off the log.
pub fn describe_cover(fg: HWND, island: HWND) -> Option<String> {
    unsafe {
        let monitor = MonitorFromWindow(fg, MONITOR_DEFAULTTONULL);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let mut r = RECT::default();
        if monitor.is_invalid() || !GetMonitorInfoW(monitor, &mut info).as_bool() || GetWindowRect(fg, &mut r).is_err() {
            return None;
        }
        let m = info.rcMonitor;
        let overlap = (r.right.min(m.right) - r.left.max(m.left)).max(0) as i64 * (r.bottom.min(m.bottom) - r.top.max(m.top)).max(0) as i64;
        let monitor_area = (m.right - m.left) as i64 * (m.bottom - m.top) as i64;
        if overlap * 10 < monitor_area * 9 {
            return None;
        }
        let mut class = [0u16; 64];
        let n = GetClassNameW(fg, &mut class) as usize;
        Some(format!(
            "exe={:?} class={:?} window=[{},{},{},{}] monitor=[{},{},{},{}] sameMonitorAsIsland={} style={:#x} zoomed={} -> fullscreen={}",
            window_exe(fg).unwrap_or_default(),
            String::from_utf16_lossy(&class[..n]),
            r.left, r.top, r.right, r.bottom,
            m.left, m.top, m.right, m.bottom,
            monitor == MonitorFromWindow(island, MONITOR_DEFAULTTONEAREST),
            GetWindowLongW(fg, GWL_STYLE) as u32,
            IsZoomed(fg).as_bool(),
            fullscreen_over(fg, island),
        ))
    }
}

fn is_snip_exe(exe: &str) -> bool {
    let name = exe.rsplit(['\\', '/']).next().unwrap_or(exe);
    name.eq_ignore_ascii_case("SnippingTool.exe") || name.eq_ignore_ascii_case("ScreenClippingHost.exe")
}

/// The capture overlay can't be resized; Snipping Tool's regular window can and keeps the notch.
/// Seen on 11.2608: overlay style 0x14c00000 (it does have WS_CAPTION).
fn is_snip_overlay(exe: &str, style: u32) -> bool {
    const WS_THICKFRAME: u32 = 0x0004_0000;
    is_snip_exe(exe) && style & WS_THICKFRAME == 0
}

pub fn snip_overlay(h: HWND) -> bool {
    let Some(exe) = window_exe(h) else {
        return false;
    };
    let style = unsafe { GetWindowLongW(h, GWL_STYLE) as u32 };
    // shortcut: window-style heuristic, match the overlay's window class if Snipping Tool changes its styles.
    if is_snip_exe(&exe) {
        log::info!("snipping tool foreground: style={style:#x}");
    }
    is_snip_overlay(&exe, style)
}

/// Full path of the program that owns `h`.
fn window_exe(h: HWND) -> Option<String> {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let named = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(process);
        named.ok()?;
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fullscreen_means_the_whole_monitor() {
        let monitor = [1920, 0, 3840, 1080]; // second monitor
        assert!(covers_monitor(monitor, monitor));
        assert!(covers_monitor([1912, -8, 3848, 1088], monitor)); // overshoots the edges
        assert!(!covers_monitor([1912, -8, 3848, 1040], monitor)); // maximized, taskbar visible
        assert!(!covers_monitor([0, 0, 1920, 1080], monitor)); // fullscreen on the other monitor
    }

    #[test]
    fn hides_only_for_snipping_overlay() {
        let exe = r"C:\Program Files\WindowsApps\Microsoft.ScreenSketch\SnippingTool\SnippingTool.exe";
        assert!(is_snip_overlay(exe, 0x14c0_0000)); // overlay, style taken from the real log
        assert!(is_snip_overlay("ScreenClippingHost.exe", 0));
        assert!(!is_snip_overlay(exe, 0x14cf_0000)); // WS_OVERLAPPEDWINDOW: regular window
        assert!(!is_snip_overlay(r"C:\Windows\explorer.exe", 0));
    }
}
