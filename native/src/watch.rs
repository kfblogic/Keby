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
/// Stop retrying `SetWindowPos` after this many consecutive misses on the same target (OS clamped it).
const MAX_ANCHOR_RETRIES: u8 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AnchorAction {
    /// Already at target or settled at an OS-clamped position.
    None,
    /// Move the window; `log` is true only on the first attempt for a target or after genuine drift.
    Move { log: bool },
    /// Retries exhausted while OS held the window at `actual`; stop until target or position changes.
    Settled,
}

/// Stabilizes `SetWindowPos` re-anchoring so async moves and OS rect clamping never spam moves or logs.
#[derive(Debug, Default)]
struct AnchorTracker {
    last_wanted: Option<(i32, i32)>,
    settled_at: Option<(i32, i32)>,
    attempts: u8,
}

impl AnchorTracker {
    fn check(&mut self, actual: (i32, i32), wanted: (i32, i32)) -> AnchorAction {
        if self.last_wanted != Some(wanted) {
            self.last_wanted = Some(wanted);
            self.settled_at = None;
            self.attempts = 0;
        }
        if actual == wanted {
            self.settled_at = None;
            self.attempts = 0;
            return AnchorAction::None;
        }
        if let Some(settled) = self.settled_at {
            if (actual.0 - settled.0).abs() <= 1 && (actual.1 - settled.1).abs() <= 1 {
                return AnchorAction::None;
            }
            // Genuine external drift away from the previously settled position.
            self.settled_at = None;
            self.attempts = 0;
        }
        if self.attempts >= MAX_ANCHOR_RETRIES {
            self.settled_at = Some(actual);
            return AnchorAction::Settled;
        }
        let first = self.attempts == 0;
        self.attempts += 1;
        AnchorAction::Move { log: first }
    }
}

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
    let mut anchor = AnchorTracker::default();
    loop {
        std::thread::sleep(TICK);
        tick = tick.wrapping_add(1);
        // Other topmost bars cover the notch when they're raised later: re-assert every ~0.5 s.
        // shortcut: blind re-raise, check z-order first if another app fights back (flicker).
        if tick % 30 == 0 {
            win::raise(hwnd);
        }
        if tick % 6 == 0 {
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
                if !hidden {
                    if let Some(r) = win::rect_of(hwnd) {
                        match anchor.check((r.left, r.top), (x, y)) {
                            AnchorAction::None => {}
                            AnchorAction::Move { log } => {
                                if log {
                                    log::info!("re-anchoring from ({}, {}) to ({x}, {y})", r.left, r.top);
                                }
                                win::move_to(hwnd, x, y);
                            }
                            AnchorAction::Settled => {
                                log::debug!("anchor settled at ({}, {}) (wanted ({x}, {y})); stopping retries", r.left, r.top);
                            }
                        }
                    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anchor_does_nothing_when_already_placed() {
        let mut t = AnchorTracker::default();
        assert_eq!(t.check((395, 0), (395, 0)), AnchorAction::None);
        assert_eq!(t.check((395, 0), (395, 0)), AnchorAction::None);
    }

    #[test]
    fn anchor_logs_once_across_async_retries_and_resets_when_reached() {
        let mut t = AnchorTracker::default();
        assert_eq!(t.check((395, 8), (395, 0)), AnchorAction::Move { log: true });
        // Async SetWindowPos still pending on the next tick: retry silently without info log spam.
        assert_eq!(t.check((395, 8), (395, 0)), AnchorAction::Move { log: false });
        // Window arrives at target.
        assert_eq!(t.check((395, 0), (395, 0)), AnchorAction::None);
        // A later external nudge logs again cleanly.
        assert_eq!(t.check((395, 12), (395, 0)), AnchorAction::Move { log: true });
    }

    #[test]
    fn anchor_settles_and_stops_spam_when_os_clamps_rect() {
        let mut t = AnchorTracker::default();
        assert_eq!(t.check((0, 0), (-29, 0)), AnchorAction::Move { log: true });
        assert_eq!(t.check((0, 0), (-29, 0)), AnchorAction::Move { log: false });
        assert_eq!(t.check((0, 0), (-29, 0)), AnchorAction::Move { log: false });
        assert_eq!(t.check((0, 0), (-29, 0)), AnchorAction::Settled);
        // Subsequent ticks stay quiet, including +/-1px frame jitter.
        assert_eq!(t.check((0, 0), (-29, 0)), AnchorAction::None);
        assert_eq!(t.check((1, 0), (-29, 0)), AnchorAction::None);
    }

    #[test]
    fn anchor_retries_on_target_change_or_genuine_drift() {
        let mut t = AnchorTracker::default();
        for _ in 0..MAX_ANCHOR_RETRIES {
            let _ = t.check((0, 0), (-29, 0));
        }
        assert_eq!(t.check((0, 0), (-29, 0)), AnchorAction::Settled);
        // Changing monitor/offset resets the settled state.
        assert_eq!(t.check((0, 0), (120, 0)), AnchorAction::Move { log: true });
        // Settle again at (0, 0), then simulate genuine external drift (>1px).
        for _ in 1..MAX_ANCHOR_RETRIES {
            let _ = t.check((0, 0), (120, 0));
        }
        assert_eq!(t.check((0, 0), (120, 0)), AnchorAction::Settled);
        assert_eq!(t.check((0, 24), (120, 0)), AnchorAction::Move { log: true });
    }
}
