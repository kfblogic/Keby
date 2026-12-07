use serde::{Deserialize, Serialize};
use std::sync::{Mutex, RwLock};

use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewWindow, WindowEvent};

use crate::error::{AppError, AppResult};

pub const LABEL: &str = "island";
/// Width of the concave "ear" fillets that blend the island into the screen's
/// top edge. The window is this much wider on each side than the pill.
pub const EAR: f64 = 10.0;
pub const HOVER_EVENT: &str = "island://hover";
/// Gap above the pill in the floating style.
pub const FLOAT_TOP: f64 = 8.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IslandMode {
    Compact,
    Expanded,
    Drop,
    /// Auto-hide at rest: only a thin tab at the screen edge, so the user sees the island is there.
    Hidden,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Layout {
    pub ear: f64,
    /// Added to the expanded width while the full lyrics are open.
    pub lyrics: f64,
    /// Space above the pill: 0 for the notch, FLOAT_TOP when floating.
    pub top: f64,
    pub compact: Size,
    pub expanded: Size,
    /// The expanded panel while the Calendar tab is open.
    pub calendar: Size,
    pub drop: Size,
    pub hidden: Size,
}

impl Layout {
    fn size(&self, mode: IslandMode) -> Size {
        match mode {
            IslandMode::Compact => self.compact,
            IslandMode::Expanded => self.expanded,
            IslandMode::Drop => self.drop,
            IslandMode::Hidden => self.hidden,
        }
    }
}

// Geometry from Settings (`settings::apply` keeps it current).
static LAYOUT: RwLock<Option<Layout>> = RwLock::new(None);

pub fn set_layout(l: Layout) {
    *LAYOUT.write().unwrap_or_else(|e| e.into_inner()) = Some(l);
}

/// Where on screen the island sits: monitor name ("" = primary) and a
/// horizontal shift from -1 (far left) to 1 (far right), 0 = centred.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Placement {
    pub monitor: String,
    pub offset: f64,
}

static PLACEMENT: RwLock<Placement> = RwLock::new(Placement { monitor: String::new(), offset: 0.0 });

pub fn set_placement(p: Placement) {
    *PLACEMENT.write().unwrap_or_else(|e| e.into_inner()) = p;
}

fn placement() -> Placement {
    PLACEMENT.read().unwrap_or_else(|e| e.into_inner()).clone()
}

fn layout() -> Layout {
    LAYOUT
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .unwrap_or_else(|| crate::settings::Settings::default().layout(1.0))
}

/// The native window never resizes (WebView2 resizes are what made animations
/// stutter, and resizing while a Settings slider is dragged made the notch
/// jitter): it is always big enough for the *largest allowed* settings, the
/// pill animates in CSS, and the transparent rest is click-through (see
/// `track_cursor`).
fn window_size() -> Size {
    let (w, h) = crate::settings::MAX_ISLAND;
    Size { width: w + 2.0 * EAR, height: h + FLOAT_TOP }
}

/// Cursor position in logical px from the island window's top-left corner (V2 only).
const CURSOR_EVENT: &str = "island://cursor";
static STREAM_CURSOR: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_stream_cursor(on: bool) {
    STREAM_CURSOR.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Top anchor (flush with the monitor's top edge) in physical pixels for a
/// window `width` logical px wide whose pill is centred in it. `offset` (-1..1)
/// slides the pill sideways, as far as keeps a pill reaching `reach` logical px
/// from its centre (largest panel) on screen.
fn anchor(monitor_x: i32, monitor_y: i32, monitor_w: u32, scale: f64, width: f64, reach: f64, offset: f64) -> (i32, i32) {
    let w = (width * scale).round() as i32;
    let travel = (monitor_w as f64 / 2.0 - reach * scale).max(0.0);
    let shift = (offset.clamp(-1.0, 1.0) * travel).round() as i32;
    (monitor_x + (monitor_w as i32 - w) / 2 + shift, monitor_y)
}

/// Names of the connected monitors, for the Settings picker.
#[tauri::command]
pub fn list_monitors(app: AppHandle) -> AppResult<Vec<String>> {
    Ok(app.available_monitors()?.into_iter().filter_map(|m| m.name().cloned()).collect())
}

/// Whether physical point (x, y) is on the pill, which is centered at the top of
/// a window whose left/top/width are physical px.
fn pill_contains(win_left: i32, win_top: i32, win_width: i32, scale: f64, pill: Size, x: i32, y: i32) -> bool {
    let px = |v: f64| (v * scale).round() as i32;
    let (w, h) = (px(pill.width), px(pill.height));
    let left = win_left + (win_width - w) / 2;
    x >= left && x < left + w && y >= win_top && y < win_top + h
}

// Full lyrics open beside the player: the expanded panel is `Layout::lyrics` wider.
static LYRICS_OPEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[tauri::command]
pub fn set_lyrics_open(on: bool) {
    LYRICS_OPEN.store(on, std::sync::atomic::Ordering::Relaxed);
}

// Calendar tab open: the expanded panel is `Layout::calendar`.
static CALENDAR_OPEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[tauri::command]
pub fn set_calendar_open(on: bool) {
    CALENDAR_OPEN.store(on, std::sync::atomic::Ordering::Relaxed);
}

fn pill_size(mode: IslandMode) -> Size {
    let l = layout();
    if mode == IslandMode::Expanded && CALENDAR_OPEN.load(std::sync::atomic::Ordering::Relaxed) {
        return l.calendar;
    }
    let mut s = l.size(mode);
    if mode == IslandMode::Expanded && LYRICS_OPEN.load(std::sync::atomic::Ordering::Relaxed) {
        s.width += l.lyrics;
    }
    s
}

pub fn window(app: &AppHandle) -> AppResult<WebviewWindow> {
    app.get_webview_window(LABEL).ok_or(AppError::WindowMissing)
}

// Current mode: decides the pill's hit area for `track_cursor`.
static CURRENT: Mutex<IslandMode> = Mutex::new(IslandMode::Compact);

fn current() -> IslandMode {
    *CURRENT.lock().unwrap_or_else(|e| e.into_inner())
}

fn monitor(win: &WebviewWindow) -> AppResult<tauri::Monitor> {
    let p = placement();
    // The chosen monitor; if it's unplugged (or none chosen), the primary one.
    let chosen = if p.monitor.is_empty() {
        None
    } else {
        win.available_monitors()?.into_iter().find(|m| m.name() == Some(&p.monitor))
    };
    let monitor = match chosen {
        Some(m) => m,
        None => match win.primary_monitor()? {
            Some(m) => m,
            None => win.current_monitor()?.ok_or(AppError::NoMonitor)?,
        },
    };
    Ok(monitor)
}

/// "Auto" size: bigger steps on wider screens (logical px, so DPI scaling is already counted).
pub fn auto_scale(win: &WebviewWindow) -> f64 {
    monitor(win).map_or(1.0, |m| auto_factor(m.size().width as f64 / m.scale_factor()))
}

fn auto_factor(logical_width: f64) -> f64 {
    match logical_width {
        w if w < 2000.0 => 1.0,
        w if w < 2800.0 => 1.15,
        w if w < 3600.0 => 1.3,
        _ => 1.5,
    }
}

fn expected_position(win: &WebviewWindow) -> AppResult<PhysicalPosition<i32>> {
    let p = placement();
    let monitor = monitor(win)?;
    let reach = (layout().expanded.width + layout().lyrics) / 2.0 + EAR + 8.0;
    let (x, y) = anchor(
        monitor.position().x,
        monitor.position().y,
        monitor.size().width,
        monitor.scale_factor(),
        window_size().width,
        reach,
        p.offset,
    );
    Ok(PhysicalPosition::new(x, y))
}

/// Size and anchor the window. Called at startup and on DPI changes only.
pub fn place(win: &WebviewWindow) -> AppResult<()> {
    let s = window_size();
    win.set_size(LogicalSize::new(s.width, s.height))?;
    win.set_position(expected_position(win)?)?;
    Ok(())
}

/// Windows nudges the window down (~30px) on its first show, and monitor/DPI
/// changes move it too. Snap back whenever it drifts from the anchor.
pub fn keep_anchored(win: &WebviewWindow, event: &WindowEvent) {
    let result = match event {
        WindowEvent::Moved(pos) => match expected_position(win) {
            Ok(want) if want != *pos => win.set_position(want).map_err(Into::into),
            Ok(_) => Ok(()),
            Err(e) => Err(e),
        },
        WindowEvent::ScaleFactorChanged { .. } => place(win),
        _ => Ok(()),
    };
    if let Err(e) = result {
        log::warn!("re-anchor failed: {e}");
    }
}

/// `[left, top, right, bottom]`
fn covers_monitor(window: [i32; 4], monitor: [i32; 4]) -> bool {
    window[0] <= monitor[0] && window[1] <= monitor[1] && window[2] >= monitor[2] && window[3] >= monitor[3]
}

/// Is `fg` fullscreen on the island's monitor? Maximized windows with a title bar don't
/// count (they cover the monitor when the taskbar auto-hides), nor does the desktop.
#[cfg(windows)]
fn fullscreen_over_island(fg: windows::Win32::Foundation::HWND, island: windows::Win32::Foundation::HWND) -> bool {
    use windows::Win32::{
        Foundation::RECT,
        Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL},
        UI::WindowsAndMessaging::{GetClassNameW, GetWindowLongW, GetWindowRect, IsZoomed, GWL_STYLE, WS_CAPTION},
    };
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

#[cfg(windows)]
fn foreground_is_snip_overlay(h: windows::Win32::Foundation::HWND) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowLongW, GWL_STYLE};
    let Some(exe) = crate::shell::window_exe(h) else {
        return false;
    };
    unsafe {
        let style = GetWindowLongW(h, GWL_STYLE) as u32;
        // ponytail: window-style heuristic, match the overlay's window class if Snipping Tool changes its styles.
        if is_snip_exe(&exe) {
            log::info!("snipping tool foreground: style={style:#x}");
        }
        is_snip_overlay(&exe, style)
    }
}

/// Polls the cursor (~60 Hz). Over the pill: the window takes mouse input and
/// the frontend gets `island://hover true`. Elsewhere: clicks pass through the
/// transparent area to the apps below. Also lets OLE drags find the island,
/// since click-through windows are skipped by drag hit-testing.
#[cfg(windows)]
pub fn track_cursor(win: WebviewWindow) -> AppResult<()> {
    use windows::Win32::{
        Foundation::{HWND, POINT, RECT},
        UI::{
            HiDpi::GetDpiForWindow,
            WindowsAndMessaging::{
                GetCursorPos, GetForegroundWindow, GetWindowRect, SetWindowPos, ShowWindowAsync, HWND_TOPMOST,
                SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SW_HIDE, SW_SHOWNA,
            },
        },
    };
    let hwnd = win.hwnd()?.0 as isize;
    std::thread::spawn(move || {
        let mut was_inside: Option<bool> = None;
        let mut tick: u32 = 0;
        let mut last_cursor = (i32::MIN, i32::MIN);
        let mut last_fg: isize = 0;
        let mut snip = false;
        let mut hidden = false;
        loop {
            // Other topmost bars (e.g. MyDockFinder's menu bar) cover the notch
            // when they're raised later; re-assert topmost every ~0.5s.
            // ponytail: blind re-raise, check z-order first if another app fights back (flicker).
            tick = tick.wrapping_add(1);
            if tick % 30 == 0 {
                unsafe {
                    // Async: this thread never waits on the UI thread (busy at startup).
                    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS;
                    let _ = SetWindowPos(HWND(hwnd as _), Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
                }
            }
            // Step aside for fullscreen apps and Win+Shift+S (its toolbar sits right under the notch).
            if tick % 6 == 0 {
                let fg = unsafe { GetForegroundWindow() };
                if !fg.is_invalid() {
                    if fg.0 as isize != last_fg {
                        last_fg = fg.0 as isize;
                        snip = foreground_is_snip_overlay(fg);
                    }
                    // Checked every time: F11 goes fullscreen without changing the window.
                    let hide = snip || fullscreen_over_island(fg, HWND(hwnd as _));
                    if hide != hidden {
                        hidden = hide;
                        // Async: same reason as above. NA: coming back must not take focus.
                        let cmd = if hide { SW_HIDE } else { SW_SHOWNA };
                        let _ = unsafe { ShowWindowAsync(HWND(hwnd as _), cmd) };
                    }
                }
            }
            // V2: Keby's eyes follow the cursor anywhere on screen (the window is click-through,
            // so the page can't see it). ~20 times a second, and only when it moved.
            if tick % 3 == 0 && STREAM_CURSOR.load(std::sync::atomic::Ordering::Relaxed) {
                let (mut pt, mut r) = (POINT::default(), RECT::default());
                let scale = unsafe { GetDpiForWindow(HWND(hwnd as _)) } as f64 / 96.0;
                if unsafe { GetCursorPos(&mut pt).is_ok() && GetWindowRect(HWND(hwnd as _), &mut r).is_ok() } && scale > 0.0 && last_cursor != (pt.x, pt.y) {
                    last_cursor = (pt.x, pt.y);
                    let p = (pt.x as f64 / scale - r.left as f64 / scale, pt.y as f64 / scale - r.top as f64 / scale);
                    let _ = win.emit_to(LABEL, CURSOR_EVENT, p);
                }
            }
            let inside = !hidden && unsafe {
                let h = HWND(hwnd as _);
                let (mut pt, mut r) = (POINT::default(), RECT::default());
                let scale = GetDpiForWindow(h) as f64 / 96.0;
                GetCursorPos(&mut pt).is_ok()
                    && GetWindowRect(h, &mut r).is_ok()
                    && scale > 0.0
                    && {
                        let mode = current();
                        // The floating gap above the pill counts too: the screen edge stays a target.
                        let mut pill = pill_size(mode);
                        pill.height += layout().top;
                        pill_contains(r.left, r.top, r.right - r.left, scale, pill, pt.x, pt.y)
                    }
            };
            if was_inside != Some(inside) {
                if win.set_ignore_cursor_events(!inside).is_err() {
                    break; // window gone: shutting down
                }
                let _ = win.emit_to(LABEL, HOVER_EVENT, inside);
                was_inside = Some(inside);
            }
            std::thread::sleep(std::time::Duration::from_millis(16));
        }
    });
    Ok(())
}

#[tauri::command]
pub fn get_island_layout() -> Layout {
    layout()
}

/// Only updates the hit area; the visual change is pure CSS on the frontend.
/// No set_focus: opening on hover must not steal focus from the user's app.
#[tauri::command]
pub fn set_island_mode(app: AppHandle, mode: IslandMode) {
    *CURRENT.lock().unwrap_or_else(|e| e.into_inner()) = mode;
    log::debug!("island mode -> {mode:?}");
    #[cfg(windows)]
    memory_saver(&app, mode);
}

/// Compact for a while → ask WebView2 to keep its memory low (it trims caches
/// and idle renderer memory); opening the panel goes back to normal at once.
#[cfg(windows)]
fn memory_saver(app: &AppHandle, mode: IslandMode) {
    use std::sync::atomic::{AtomicU64, Ordering};
    const IDLE: std::time::Duration = std::time::Duration::from_secs(15);
    // Bumped on every mode change, so a stale timer never lowers an open panel.
    static GEN: AtomicU64 = AtomicU64::new(0);
    let generation = GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let Ok(win) = window(app) else { return };
    if matches!(mode, IslandMode::Expanded | IslandMode::Drop) {
        set_memory_low(&win, false);
        return;
    }
    std::thread::spawn(move || {
        std::thread::sleep(IDLE);
        if GEN.load(Ordering::SeqCst) == generation && matches!(current(), IslandMode::Compact | IslandMode::Hidden) {
            set_memory_low(&win, true);
        }
    });
}

#[cfg(windows)]
fn set_memory_low(win: &WebviewWindow, low: bool) {
    let _ = win.with_webview(move |w| unsafe {
        use webview2_com::Microsoft::Web::WebView2::Win32::{
            ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        };
        use windows::core::Interface;
        // ICoreWebView2_19 needs WebView2 runtime 114+; older runtimes just skip this.
        let Ok(core) = w.controller().CoreWebView2() else { return };
        if let Ok(core) = core.cast::<ICoreWebView2_19>() {
            let level = if low { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW } else { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL };
            let _ = core.SetMemoryUsageTargetLevel(level);
        }
    });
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

    #[test]
    fn anchors_top_center_with_dpi() {
        // 1920px monitor at 100%: 220px window centered, flush with top.
        assert_eq!(anchor(0, 0, 1920, 1.0, 220.0, 300.0, 0.0), (850, 0));
        // 3840px monitor at 200%: 220 logical = 440 physical.
        assert_eq!(anchor(0, 0, 3840, 2.0, 220.0, 300.0, 0.0), (1700, 0));
        // Secondary monitor left of / above primary.
        assert_eq!(anchor(-1920, -200, 1920, 1.0, 220.0, 300.0, 0.0), (-1070, -200));
    }

    #[test]
    fn offset_slides_but_keeps_pill_on_screen() {
        // 1920 wide, reach 300: travel 660 each way.
        assert_eq!(anchor(0, 0, 1920, 1.0, 220.0, 300.0, 1.0), (850 + 660, 0));
        assert_eq!(anchor(0, 0, 1920, 1.0, 220.0, 300.0, -0.5), (850 - 330, 0));
        // Out-of-range offset is clamped; a monitor narrower than the reach can't slide.
        assert_eq!(anchor(0, 0, 1920, 1.0, 220.0, 300.0, 9.0), (850 + 660, 0));
        assert_eq!(anchor(0, 0, 500, 1.0, 220.0, 300.0, 1.0), (140, 0));
    }

    #[test]
    fn window_fits_largest_allowed_settings() {
        let floating = crate::settings::Settings { notch_style: crate::settings::NotchStyle::Floating, ..Default::default() };
        let max = floating.layout(99.0);
        let w = window_size();
        let wide = Size { width: max.expanded.width + max.lyrics, ..max.expanded };
        for s in [max.compact, max.expanded, max.calendar, max.drop, wide] {
            assert!(s.width + 2.0 * EAR <= w.width && s.height + max.top <= w.height, "{s:?} doesn't fit {w:?}");
        }
    }

    #[test]
    fn hit_area_follows_pill_not_window() {
        let compact = Size { width: 220.0, height: 44.0 }; // in a 460-wide window
        // At 125%: window 575px wide at x=100, pill 275px wide centered -> x 250..525.
        assert!(pill_contains(100, 0, 575, 1.25, compact, 300, 10));
        assert!(!pill_contains(100, 0, 575, 1.25, compact, 120, 10)); // transparent side
        assert!(!pill_contains(100, 0, 575, 1.25, compact, 300, 60)); // below pill (55px tall)
        assert!(pill_contains(100, 0, 575, 1.25, Size { width: 440.0, height: 220.0 }, 120, 200));
    }

    #[test]
    fn auto_scale_grows_with_screen_width() {
        assert_eq!(auto_factor(1366.0), 1.0);
        assert_eq!(auto_factor(1920.0), 1.0);
        assert_eq!(auto_factor(2560.0), 1.15);
        assert_eq!(auto_factor(3440.0), 1.3);
        assert_eq!(auto_factor(3840.0), 1.5);
    }

    #[test]
    fn mode_parses_from_frontend_strings() {
        let m: IslandMode = serde_json::from_str("\"drop\"").unwrap();
        assert_eq!(m, IslandMode::Drop);
        assert!(serde_json::from_str::<IslandMode>("\"huge\"").is_err());
        assert_eq!(serde_json::from_str::<IslandMode>("\"hidden\"").unwrap(), IslandMode::Hidden);
    }
}
