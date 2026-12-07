//! The ~60 Hz watcher, a port of `track_cursor` in src-tauri/src/island.rs. Over the pill the
//! window takes mouse input; elsewhere clicks pass through the transparent area to the apps
//! below. It also keeps the island on top, steps aside for fullscreen apps and the capture
//! overlay, and keeps it anchored after monitor or DPI changes.
//!
//! It runs on its own thread so the UI event loop stays asleep while nothing changes (a 60 Hz
//! UI timer cost ~1.5% of a core). The thread only calls Win32 functions that are safe from
//! any thread, and hands every UI change to the UI thread with `invoke_from_event_loop`.

use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, RwLock,
    },
    time::Duration,
};

use slint::{ComponentHandle, Timer};
use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::GetForegroundWindow};

use crate::{
    foreground,
    island::{unpack, Island, SharedPill},
    layout::{self, auto_factor, pill_contains},
    win, IslandWindow,
};

const TICK: Duration = Duration::from_millis(16);

/// The tray's "Hide island": the watcher keeps the window hidden while this is set.
pub static USER_HIDDEN: AtomicBool = AtomicBool::new(false);

/// Where the island sits (from Settings): the monitor by name ("" = primary), a sideways shift
/// from -1 to 1, and a fixed scale instead of the one picked from the monitor.
#[derive(Debug, Clone, Default)]
pub struct Placement {
    pub monitor: String,
    pub offset: f64,
    pub scale: Option<f64>,
}

/// The placement Settings can change while the island runs; the watcher reads it every ~0.1 s.
pub type SharedPlacement = Arc<RwLock<Placement>>;

/// The auto scale for a monitor, and where the window anchors on it.
fn target(m: win::Monitor, p: &Placement) -> (f64, (i32, i32)) {
    let auto = auto_factor(m.width as f64 / m.scale);
    let k = p.scale.unwrap_or(auto);
    (auto, layout::anchor(m.x, m.y, m.width, m.scale, layout::window_size().width, layout::reach(k), p.offset))
}

/// Slint creates the OS window only once the event loop runs, so poll for its HWND, place it
/// once, then hand over to the watcher thread.
pub fn start(ui: &IslandWindow, pill: SharedPill, placement: SharedPlacement) {
    find_window(ui.as_weak(), pill, placement, 200);
}

fn find_window(ui: slint::Weak<IslandWindow>, pill: SharedPill, placement: SharedPlacement, tries: u32) {
    let Some(hwnd) = ui.upgrade().and_then(|ui| win::hwnd_of(ui.window())) else {
        if tries == 0 {
            log::warn!("island window never appeared; not placed");
        } else {
            Timer::single_shot(Duration::from_millis(10), move || find_window(ui, pill, placement, tries - 1));
        }
        return;
    };
    let current = placement.read().unwrap_or_else(|e| e.into_inner()).clone();
    let monitor = win::monitor_named(&current.monitor);
    if let Some(m) = monitor {
        let (k, (x, y)) = target(m, &current);
        Island::with(|i| i.set_auto_k(k));
        // Starts click-through; the cursor entering the pill turns that off.
        if let Err(e) = win::tune(hwnd, x, y) {
            log::warn!("placing the island failed: {e}");
        }
        log::info!("monitor {m:?}, auto factor {k}, wanted ({x}, {y}), window at {:?}", win::rect_of(hwnd));
    }
    win::set_click_through(hwnd, true);
    Island::with(|i| i.arm_dropzone(hwnd));
    let raw = hwnd.0 as isize;
    std::thread::spawn(move || run(raw, pill, placement, monitor));
}

fn run(raw: isize, pill: SharedPill, placement: SharedPlacement, mut monitor: Option<win::Monitor>) {
    let hwnd = HWND(raw as _);
    let (mut tick, mut last_fg, mut snip, mut hidden) = (0u32, 0isize, false, false);
    let mut last_cover = String::new();
    let mut was_inside: Option<bool> = None;
    let mut last_cursor = (i32::MIN, i32::MIN);
    loop {
        std::thread::sleep(TICK);
        tick = tick.wrapping_add(1);
        // Other topmost bars cover the notch when they're raised later: re-assert every ~0.5 s.
        // shortcut: blind re-raise, check z-order first if another app fights back (flicker).
        if tick % 30 == 0 {
            win::raise(hwnd);
        }
        if tick % 6 == 0 {
            // Windows nudges the window down on its first show, and monitor/DPI changes move it.
            let p = placement.read().unwrap_or_else(|e| e.into_inner()).clone();
            if let Some(m) = win::monitor_named(&p.monitor) {
                let (k, (x, y)) = target(m, &p);
                if monitor != Some(m) {
                    monitor = Some(m);
                    log::info!("monitor {m:?}, auto factor {k}");
                    if slint::invoke_from_event_loop(move || Island::with(|i| i.set_auto_k(k))).is_err() {
                        return;
                    }
                }
                if let Some(r) = win::rect_of(hwnd) {
                    if (r.left, r.top) != (x, y) {
                        log::info!("re-anchoring from ({}, {}) to ({x}, {y})", r.left, r.top);
                        win::move_to(hwnd, x, y);
                    }
                }
            }
            // Step aside for fullscreen apps and Win+Shift+S (its toolbar sits right under the notch).
            let fg = unsafe { GetForegroundWindow() };
            if !fg.is_invalid() {
                if fg.0 as isize != last_fg {
                    last_fg = fg.0 as isize;
                    snip = foreground::snip_overlay(fg);
                }
                // Checked every time: F11 goes fullscreen without changing the window.
                let hide = USER_HIDDEN.load(Ordering::Relaxed) || snip || foreground::fullscreen_over(fg, hwnd);
                // Log each change of what a window that fills the monitor looks like to us.
                let cover = foreground::describe_cover(fg, hwnd).unwrap_or_default();
                if cover != last_cover {
                    if !cover.is_empty() {
                        log::info!("window filling the monitor: {cover}");
                    }
                    last_cover = cover;
                }
                if hide != hidden {
                    hidden = hide;
                    win::show(hwnd, !hide);
                }
            }
        }
        let cursor = win::cursor_state(hwnd);
        let inside = !hidden
            && cursor.is_some_and(|(pt, r, scale)| {
                scale > 0.0 && pill_contains(r.left, r.top, r.right - r.left, scale, unpack(pill.load(Ordering::Relaxed)), pt.x, pt.y)
            });
        // Keby's eyes follow the cursor anywhere on screen (the window is click-through, so Slint
        // can't see it): ~20 times a second, and only when it moved.
        if tick % 3 == 0 && !hidden {
            if let Some((pt, r, scale)) = cursor.filter(|c| c.2 > 0.0 && (c.0.x, c.0.y) != last_cursor) {
                last_cursor = (pt.x, pt.y);
                let (x, y) = ((pt.x - r.left) as f64 / scale, (pt.y - r.top) as f64 / scale);
                if slint::invoke_from_event_loop(move || Island::with(|i| i.look(x, y))).is_err() {
                    return;
                }
            }
        }
        if was_inside != Some(inside) {
            was_inside = Some(inside);
            // The style change goes through the UI thread: it is the window's own thread.
            let apply = move || {
                win::set_click_through(HWND(raw as _), !inside);
                Island::with(|i| i.hover(inside));
            };
            if slint::invoke_from_event_loop(apply).is_err() {
                return;
            }
        }
    }
}
