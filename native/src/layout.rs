//! Island geometry. Port of the constants in src-tauri/src/settings.rs and island.rs.

use crate::mode::IslandMode;

/// Width of the concave fillets that blend the notch into the screen's top edge.
pub const EAR: f64 = 10.0;
/// Gap above the pill in the floating style.
pub const FLOAT_TOP: f64 = 8.0;
pub const MAX_FACTOR: f64 = 1.5;


#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

pub const COMPACT: Size = Size { width: 280.0, height: 44.0 };
pub const EXPANDED: Size = Size { width: 460.0, height: 266.0 };
pub const DROP_SCALE: (f64, f64) = (0.86, 0.55);
/// The tab left at the screen edge while auto-hidden; also its hover area.
pub const HIDDEN: Size = Size { width: 140.0, height: 8.0 };
pub const LYRICS: f64 = 280.0;
const CALENDAR: Size = Size { width: 620.0, height: 416.0 };

pub fn lyrics_width(k: f64) -> f64 {
    (LYRICS * k).round()
}

pub fn calendar_size(k: f64) -> Size {
    Size { width: (CALENDAR.width * k).round(), height: (CALENDAR.height * k).round() }
}

/// The window is always big enough for the largest panel at the largest scale.
pub fn window_size() -> Size {
    Size {
        width: (EXPANDED.width + LYRICS) * MAX_FACTOR + 2.0 * EAR,
        height: CALENDAR.height * MAX_FACTOR + FLOAT_TOP,
    }
}

/// Pill size for a mode at scale `k` (logical px).
pub fn pill_size(mode: IslandMode, k: f64) -> Size {
    let scaled = |s: Size| Size { width: (s.width * k).round(), height: (s.height * k).round() };
    let (compact, expanded) = (scaled(COMPACT), scaled(EXPANDED));
    match mode {
        IslandMode::Compact => compact,
        IslandMode::Expanded => expanded,
        IslandMode::Drop => Size {
            width: (expanded.width * DROP_SCALE.0).max(compact.width),
            height: (expanded.height * DROP_SCALE.1).max(compact.height),
        },
    }
}

/// The shape on screen: the resting pill shrinks to a thin tab when auto-hide is on.
pub fn shape_size(mode: IslandMode, k: f64, concealed: bool) -> Size {
    if concealed && mode == IslandMode::Compact {
        Size { width: (HIDDEN.width * k).round(), height: (HIDDEN.height * k).round() }
    } else {
        pill_size(mode, k)
    }
}

/// Bottom corner radius: the compact pill and the tab are fully round, the panels use the setting.
pub fn shape_radius(mode: IslandMode, k: f64, concealed: bool, radius: f64) -> f64 {
    match mode {
        IslandMode::Compact => shape_size(mode, k, concealed).height / 2.0,
        _ => radius,
    }
}

/// "Auto" size: bigger steps on wider screens (logical px, so DPI scaling is already counted).
pub fn auto_factor(logical_width: f64) -> f64 {
    match logical_width {
        w if w < 2000.0 => 1.0,
        w if w < 2800.0 => 1.15,
        w if w < 3600.0 => 1.3,
        _ => 1.5,
    }
}

/// Top-left of a window `width` logical px wide, flush with the monitor's top edge and
/// centred on it. `offset` (-1..1) slides it sideways, as far as keeps a panel reaching
/// `reach` logical px from the centre on screen.
pub fn anchor(monitor_x: i32, monitor_y: i32, monitor_w: u32, scale: f64, width: f64, reach: f64, offset: f64) -> (i32, i32) {
    let w = (width * scale).round() as i32;
    let travel = (monitor_w as f64 / 2.0 - reach * scale).max(0.0);
    let shift = (offset.clamp(-1.0, 1.0) * travel).round() as i32;
    (monitor_x + (monitor_w as i32 - w) / 2 + shift, monitor_y)
}

/// Logical px from the window's centre that the widest panel reaches (a sideways shift stops there).
pub fn reach(k: f64) -> f64 {
    (EXPANDED.width + LYRICS) / 2.0 * k + EAR + 8.0
}

/// Whether physical point (x, y) is on the pill, which is centred at the top of a window whose
/// left/top/width are physical px.
pub fn pill_contains(win_left: i32, win_top: i32, win_width: i32, scale: f64, pill: Size, x: i32, y: i32) -> bool {
    let px = |v: f64| (v * scale).round() as i32;
    let (w, h) = (px(pill.width), px(pill.height));
    let left = win_left + (win_width - w) / 2;
    x >= left && x < left + w && y >= win_top && y < win_top + h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_fits_largest_panel() {
        let w = window_size();
        let big = pill_size(IslandMode::Expanded, MAX_FACTOR);
        assert!(w.width >= big.width + 280.0 * MAX_FACTOR + 2.0 * EAR - 1.0);
        assert_eq!((w.width, w.height), (1130.0, 632.0));
    }

    #[test]
    fn compact_is_a_full_pill_and_scales() {
        assert_eq!(pill_size(IslandMode::Compact, 1.0), COMPACT);
        assert_eq!(shape_radius(IslandMode::Compact, 1.0, false, 24.0), 22.0);
        assert_eq!(pill_size(IslandMode::Compact, 1.5).width, 420.0);
        assert_eq!(shape_radius(IslandMode::Expanded, 1.5, false, 30.0), 30.0);
    }

    #[test]
    fn auto_hide_shrinks_only_the_resting_pill_to_a_tab() {
        assert_eq!(shape_size(IslandMode::Compact, 1.0, true), HIDDEN);
        assert_eq!(shape_size(IslandMode::Compact, 1.5, true), Size { width: 210.0, height: 12.0 });
        assert_eq!(shape_size(IslandMode::Compact, 1.0, false), COMPACT);
        // Opened, the panel is what it always was.
        assert_eq!(shape_size(IslandMode::Expanded, 1.0, true), EXPANDED);
        assert_eq!(shape_radius(IslandMode::Compact, 1.0, true, 24.0), 4.0);
    }

    #[test]
    fn drop_is_between_compact_and_expanded() {
        let d = pill_size(IslandMode::Drop, 1.0);
        assert!(d.width > COMPACT.width && d.width < EXPANDED.width);
        assert!(d.height > COMPACT.height && d.height < EXPANDED.height);
    }

    #[test]
    fn auto_factor_steps() {
        assert_eq!(auto_factor(1536.0), 1.0);
        assert_eq!(auto_factor(2560.0), 1.15);
        assert_eq!(auto_factor(3000.0), 1.3);
        assert_eq!(auto_factor(3840.0), 1.5);
    }

    #[test]
    fn anchor_centres_and_clamps_offset() {
        // 1920 px monitor at 100%, window 1130 wide: centred -> x = 395.
        assert_eq!(anchor(0, 0, 1920, 1.0, 1130.0, 400.0, 0.0), (395, 0));
        // Second monitor at x = 1920, 125% scale: window is 1413 px wide.
        assert_eq!(anchor(1920, 0, 2400, 1.25, 1130.0, 400.0, 0.0), (1920 + (2400 - 1413) / 2, 0));
        // Far right never pushes the panel off screen: travel = 960 - 400.
        assert_eq!(anchor(0, 0, 1920, 1.0, 1130.0, 400.0, 5.0).0, 395 + 560);
    }

    #[test]
    fn hit_area_follows_pill_not_window() {
        let compact = Size { width: 220.0, height: 44.0 };
        // At 125%: window 575px wide at x=100, pill 275px wide centred -> x 250..525.
        assert!(pill_contains(100, 0, 575, 1.25, compact, 300, 10));
        assert!(!pill_contains(100, 0, 575, 1.25, compact, 120, 10)); // transparent side
        assert!(!pill_contains(100, 0, 575, 1.25, compact, 300, 60)); // below the pill (55px tall)
        assert!(pill_contains(100, 0, 575, 1.25, Size { width: 440.0, height: 220.0 }, 120, 200));
    }

    #[test]
    fn reach_grows_with_scale() {
        assert_eq!(reach(1.0), 388.0);
        assert!(reach(1.5) > reach(1.0));
    }
}
