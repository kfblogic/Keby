//! The V2 colours: the lamp's light, the flat ground of the island and the tint on a light theme.
//! Port of the preset table in src/lib/palette.ts and of src/v2/lamp.ts (no song colours yet:
//! they arrive with the music feature).

use crate::settings::{ColorPreset, Theme};

/// Preset stops, start → end (the lamp's hue comes from the more colourful one).
fn stops(p: ColorPreset) -> Option<(&'static str, &'static str)> {
    use ColorPreset::*;
    Some(match p {
        Midnight => ("#111113", "#000000"),
        Aurora => ("#0d3b3a", "#1b1f4a"),
        Sunset => ("#3a1230", "#4a1f12"),
        Ocean => ("#0a2342", "#0b3a4a"),
        Grape => ("#2a0f4a", "#4a0f3a"),
        Forest => ("#0f2e1a", "#2a3a10"),
        Rose => ("#4a0f24", "#3a0f40"),
        Crimson => ("#500a10", "#2a0510"),
        Ember => ("#50200a", "#3a0a0a"),
        Gold => ("#4a3a0a", "#40200a"),
        Olive => ("#2e3a0a", "#1a2a10"),
        Mint => ("#0a4a3a", "#0a3a2a"),
        Lagoon => ("#0a3a50", "#0a4a40"),
        Sky => ("#0a2a50", "#1a3a50"),
        Indigo => ("#1a1a50", "#2a1050"),
        Violet => ("#3a1050", "#1a1050"),
        Neon => ("#2a0a50", "#0a3a50"),
        Candy => ("#500a3a", "#0a2a50"),
        Mocha => ("#3a2418", "#24180f"),
        Slate => ("#262c36", "#151a22"),
        Custom => return None,
    })
}

pub type Rgb = [u8; 3];

/// "#rrggbb" -> channels; anything malformed is black.
pub fn parse(h: &str) -> Rgb {
    let c = |i: usize| h.get(i..i + 2).and_then(|s| u8::from_str_radix(s, 16).ok()).unwrap_or(0);
    [c(1), c(3), c(5)]
}

/// "#rrggbb"
pub fn hex(c: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

/// A grey preset (Midnight) still needs a lamp colour.
const AMBER: Rgb = [255, 179, 71];

fn hsl_to_rgb(h: f64, s: f64, l: f64) -> Rgb {
    let f = |n: f64| {
        let k = (n + h / 30.0) % 12.0;
        (255.0 * (l - s * l.min(1.0 - l) * (-1.0f64).max((k - 3.0).min(9.0 - k).min(1.0)))).round() as u8
    };
    [f(0.0), f(8.0), f(4.0)]
}

/// The lamp's light for a preset: its most colourful stop's hue, lit up.
pub fn lamp_tint(preset: ColorPreset, custom: &(String, String)) -> Rgb {
    let pair = stops(preset).unwrap_or((custom.0.as_str(), custom.1.as_str()));
    let (mut hue, mut chroma) = (0.0, 0.0);
    for stop in [pair.0, pair.1] {
        let [r, g, b] = parse(stop).map(f64::from);
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let c = max - min;
        if c <= chroma {
            continue;
        }
        let h = if max == r { ((g - b) / c + 6.0) % 6.0 } else if max == g { (b - r) / c + 2.0 } else { (r - g) / c + 4.0 };
        (hue, chroma) = (h * 60.0, c);
    }
    if chroma < 16.0 { AMBER } else { hsl_to_rgb(hue, 0.85, 0.7) }
}

/// Light theme has no dark room: the tint darkens so it still reads on cream.
pub fn tint_for_theme(tint: Rgb, theme: Theme) -> Rgb {
    if theme == Theme::Light { tint.map(|v| (v as f64 * 0.55).round() as u8) } else { tint }
}

fn mix(a: Rgb, b: Rgb, k: f64) -> Rgb {
    let m = |i: usize| (a[i] as f64 * k + b[i] as f64 * (1.0 - k)).round() as u8;
    [m(0), m(1), m(2)]
}

/// Colours taken from an album cover.
#[derive(Debug, Clone, PartialEq)]
pub struct Song {
    /// The accent: the colourful pixels' average, lifted so it reads on black.
    pub tint: Rgb,
    /// Two deep stops (left and right half) that stain the room; None when the cover is grey.
    pub pair: Option<(Rgb, Rgb)>,
}

/// Emerald-400: the accent when a cover has no colour to take.
pub const FALLBACK_TINT: Rgb = [52, 211, 153];

/// The colours of a cover from its pixels (`px` is RGBA, row-major, `width` wide); port of
/// useCoverTint.ts and `pairFromPixels` in palette.ts. Feed it a coarse (24x24) copy.
pub fn song_from_pixels(px: &[u8], width: usize) -> Song {
    Song { tint: tint_from_pixels(px), pair: pair_from_pixels(px, width) }
}

fn tint_from_pixels(px: &[u8]) -> Rgb {
    let (mut sum, mut n) = ([0u64; 3], 0u64);
    for p in px.chunks_exact(4) {
        let (max, min) = (p[0].max(p[1]).max(p[2]), p[0].min(p[1]).min(p[2]));
        // Transparent, near-grey and near-black pixels make every tint mud.
        if p[3] < 128 || max - min < 40 || max < 60 {
            continue;
        }
        (0..3).for_each(|i| sum[i] += p[i] as u64);
        n += 1;
    }
    if n == 0 {
        return FALLBACK_TINT;
    }
    let avg = sum.map(|s| s as f64 / n as f64);
    // Lift to a minimum brightness so the accent stays visible on a black pill.
    let lift = (170.0 / avg.iter().cloned().fold(0.0, f64::max)).max(1.0);
    avg.map(|c| (c * lift).round().min(255.0) as u8)
}

/// Average of the colourful pixels whose column is in `x0..x1`.
fn average(px: &[u8], width: usize, x0: f64, x1: f64) -> Option<Rgb> {
    let (mut sum, mut n) = ([0u64; 3], 0u64);
    for (i, p) in px.chunks_exact(4).enumerate() {
        let x = (i % width) as f64;
        let (max, min) = (p[0].max(p[1]).max(p[2]), p[0].min(p[1]).min(p[2]));
        if x < x0 || x >= x1 || p[3] < 128 || max - min < 30 || max < 40 {
            continue;
        }
        (0..3).for_each(|k| sum[k] += p[k] as u64);
        n += 1;
    }
    (n > 0).then(|| sum.map(|s| (s as f64 / n as f64).round() as u8))
}

fn pair_from_pixels(px: &[u8], width: usize) -> Option<(Rgb, Rgb)> {
    let half = width as f64 / 2.0;
    let (left, right) = (average(px, width, 0.0, half), average(px, width, half, width as f64));
    let (a, b) = (left.or(right)?, right.or(left)?);
    Some((parse(&deepen(a)), parse(&deepen(b))))
}

/// A cover's accent can be murky; a lamp isn't. Same hue, always lit (dark ink stays readable on it).
pub fn lamp_lift(tint: Rgb) -> Rgb {
    let [r, g, b] = tint.map(|v| v as f64 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let (c, l) = (max - min, (max + min) / 2.0);
    if c < 0.02 {
        return AMBER;
    }
    let hue = if max == r { ((g - b) / c + 6.0) % 6.0 } else if max == g { (b - r) / c + 2.0 } else { (r - g) / c + 4.0 } * 60.0;
    let s = c / (1.0 - (2.0 * l - 1.0).abs());
    hsl_to_rgb(hue, s.max(0.75), l.max(0.7))
}

/// The lamp's light: the song's (lifted) while one is followed, otherwise the preset's.
pub fn lamp_light(theme: Theme, preset: ColorPreset, custom: &(String, String), song: Option<&Song>) -> Rgb {
    tint_for_theme(song.map_or_else(|| lamp_tint(preset, custom), |s| lamp_lift(s.tint)), theme)
}

/// The room: nearly flat plum-black (or cream), faintly stained by the preset's lamp colour, or,
/// while a song is followed, by its cover.
pub fn lamp_ground(theme: Theme, preset: ColorPreset, custom: &(String, String), song: Option<&Song>) -> Rgb {
    let light = theme == Theme::Light;
    let cover = song.and_then(|s| s.pair);
    // Midnight stays plain black.
    if !light && preset == ColorPreset::Midnight && cover.is_none() {
        return [0x0b, 0x0a, 0x0d];
    }
    match cover {
        Some((stain, _)) => {
            let stain = if light { parse(&pastel(&hex(stain))) } else { stain };
            mix(stain, parse(if light { "#fbf3ea" } else { "#120e18" }), if light { 0.25 } else { 0.22 })
        }
        None => mix(lamp_tint(preset, custom), parse(if light { "#fbf3ea" } else { "#16111d" }), 0.05),
    }
}

/// Ink on the island: pale plum on the dark room, near-black plum on cream.
pub fn ink(theme: Theme) -> Rgb {
    if theme == Theme::Light { [0x24, 0x1a, 0x2a] } else { [0xf7, 0xee, 0xf6] }
}

/// Same hue, scaled so the strongest channel is 80 (dim colours are lifted a little too): the
/// "night depth" every preset keeps, so white text stays far above WCAG AA.
pub fn deepen([r, g, b]: Rgb) -> String {
    let k = 80.0 / r.max(g).max(b).max(1) as f64;
    hex([r, g, b].map(|v| (v as f64 * k).round().clamp(0.0, 255.0) as u8))
}

/// Light theme: the same hue as a soft pastel (the strongest channel normalised, ~85% toward white).
fn pastel(c: &str) -> String {
    let rgb = parse(c);
    let max = rgb.iter().copied().max().unwrap_or(0).max(1) as f64;
    hex(rgb.map(|v| (255.0 - (255.0 - v as f64 / max * 255.0) * 0.15).round() as u8))
}

/// The two swatch colours of a preset for the picker (V1's gradient stops, deepened or pastel).
pub fn island_colors(theme: Theme, preset: ColorPreset, custom: &(String, String)) -> (String, String) {
    let base = match stops(preset) {
        Some((a, b)) => (a.to_string(), b.to_string()),
        None => (deepen(parse(&custom.0)), deepen(parse(&custom.1))),
    };
    if theme == Theme::Light { (pastel(&base.0), pastel(&base.1)) } else { base }
}

#[cfg(test)]
mod tests {
    use super::{ColorPreset::*, *};

    const ALL: [ColorPreset; 20] = [
        Midnight, Aurora, Sunset, Ocean, Grape, Forest, Rose, Crimson, Ember, Gold, Olive, Mint, Lagoon, Sky, Indigo, Violet, Neon, Candy, Mocha, Slate,
    ];
    fn custom() -> (String, String) {
        ("#7c3aed".into(), "#0ea5e9".into())
    }

    /// WCAG contrast of near-black ink (#1d1020) on a tint.
    fn ink_contrast(t: Rgb) -> f64 {
        let lum = |c: Rgb| {
            let [r, g, b] = c.map(|v| {
                let s = v as f64 / 255.0;
                if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
            });
            0.2126 * r + 0.7152 * g + 0.0722 * b
        };
        (lum(t) + 0.05) / (lum([0x1d, 0x10, 0x20]) + 0.05)
    }

    #[test]
    fn the_lamp_is_always_bright_enough_for_dark_ink() {
        for p in ALL {
            assert!(ink_contrast(lamp_tint(p, &custom())) >= 4.5, "{p:?}");
        }
    }

    #[test]
    fn known_tints() {
        // The Aurora colour measured from the TypeScript version ("113 125 244").
        assert_eq!(lamp_tint(ColorPreset::Aurora, &custom()), [113, 125, 244]);
        assert_eq!(lamp_tint(ColorPreset::Midnight, &custom()), AMBER); // grey
        assert_ne!(lamp_tint(ColorPreset::Custom, &custom()), lamp_tint(ColorPreset::Aurora, &custom()));
    }

    #[test]
    fn the_default_ground_stays_plum_whatever_the_preset() {
        for p in ALL {
            let [r, g, b] = lamp_ground(Theme::Dark, p, &custom(), None);
            assert!(r.max(g).max(b) < 48, "{p:?}");
            assert!(b >= g, "{p:?}");
        }
        assert_eq!(hex(lamp_ground(Theme::Dark, ColorPreset::Aurora, &custom(), None)), "#1b1628"); // as the TypeScript version
        assert_eq!(hex(lamp_ground(Theme::Dark, ColorPreset::Midnight, &custom(), None)), "#0b0a0d");
    }

    #[test]
    fn the_tint_darkens_only_on_the_light_theme() {
        assert_eq!(tint_for_theme([200, 100, 50], Theme::Dark), [200, 100, 50]);
        assert_eq!(tint_for_theme([200, 100, 50], Theme::Light), [110, 55, 28]);
    }

    #[test]
    fn light_ground_is_cream_with_dark_ink() {
        let [r, g, b] = lamp_ground(Theme::Light, ColorPreset::Aurora, &custom(), None);
        assert!(r > 200 && g > 200 && b > 200);
        assert_eq!(ink(Theme::Light), [0x24, 0x1a, 0x2a]);
    }

    /// WCAG contrast of white on a colour.
    fn contrast_with_white(c: Rgb) -> f64 {
        let [r, g, b] = c.map(|v| {
            let s = v as f64 / 255.0;
            if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
        });
        1.05 / (0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05)
    }

    #[test]
    fn every_preset_and_deepened_colour_keeps_white_text_above_aa() {
        for p in ALL {
            let (a, b) = island_colors(Theme::Dark, p, &custom());
            assert!(contrast_with_white(parse(&a)) > 7.0 && contrast_with_white(parse(&b)) > 7.0, "{p:?}");
        }
        // Worst case: pure green is the brightest hue at a given channel max.
        assert!(contrast_with_white(parse(&deepen([0, 255, 0]))) > 4.5);
    }

    #[test]
    fn custom_colours_come_out_deep_and_light_theme_is_pastel() {
        let own = ("#ff0000".to_string(), "#0000ff".to_string());
        assert_eq!(island_colors(Theme::Dark, ColorPreset::Custom, &own), ("#500000".to_string(), "#000050".to_string()));
        assert_eq!(island_colors(Theme::Dark, ColorPreset::Ocean, &own), ("#0a2342".to_string(), "#0b3a4a".to_string()));
        let (a, b) = island_colors(Theme::Light, ColorPreset::Aurora, &custom());
        for c in [a, b] {
            assert!(contrast_with_white(parse(&c)) < 1.5, "near-white, so black text reads"); // as palette.test.ts
        }
    }

    #[test]
    fn hex_round_trips() {
        assert_eq!(hex(parse("#7c3aed")), "#7c3aed");
        assert_eq!(parse("nope"), [0, 0, 0]);
    }

    /// An RGBA picture: the left half `l`, the right half `r`, 4 px wide and 2 high.
    fn halves(l: [u8; 4], r: [u8; 4]) -> Vec<u8> {
        (0..8).flat_map(|i| if i % 4 < 2 { l } else { r }).collect()
    }

    #[test]
    fn a_cover_gives_an_accent_and_two_deep_stops() {
        let song = song_from_pixels(&halves([200, 50, 50, 255], [50, 50, 200, 255]), 4);
        // Red and blue average to (125, 50, 125), lifted until the strongest channel is 170.
        assert_eq!(song.tint, [170, 68, 170]);
        assert_eq!(song.pair, Some((parse("#501414"), parse("#141450"))));
        // A dim cover is lifted until its strongest channel reads on black.
        assert_eq!(song_from_pixels(&halves([100, 40, 40, 255], [100, 40, 40, 255]), 4).tint, [170, 68, 68]);
    }

    #[test]
    fn a_grey_or_see_through_cover_has_no_colour_to_take() {
        let grey = song_from_pixels(&halves([120, 120, 120, 255], [30, 30, 30, 255]), 4);
        assert_eq!((grey.tint, grey.pair), (FALLBACK_TINT, None));
        let clear = song_from_pixels(&halves([200, 50, 50, 0], [200, 50, 50, 0]), 4);
        assert_eq!((clear.tint, clear.pair), (FALLBACK_TINT, None));
        // One coloured half stands in for the other.
        let one = song_from_pixels(&halves([200, 50, 50, 255], [120, 120, 120, 255]), 4);
        assert_eq!(one.pair, Some((parse("#501414"), parse("#501414"))));
    }

    #[test]
    fn the_lamp_lifts_a_murky_accent_and_a_followed_song_takes_over() {
        assert_eq!(lamp_lift([200, 50, 50]), [236, 121, 121]);
        assert_eq!(lamp_lift([90, 90, 90]), AMBER);
        let song = Song { tint: [200, 50, 50], pair: Some((parse("#501414"), parse("#141450"))) };
        assert_eq!(lamp_light(Theme::Dark, ColorPreset::Aurora, &custom(), Some(&song)), [236, 121, 121]);
        assert_eq!(lamp_light(Theme::Light, ColorPreset::Aurora, &custom(), Some(&song)), [130, 67, 67]);
        assert_eq!(lamp_light(Theme::Dark, ColorPreset::Aurora, &custom(), None), [113, 125, 244]);
        // The room takes the cover's stain, even on Midnight; a grey cover leaves the preset's.
        assert_eq!(hex(lamp_ground(Theme::Dark, ColorPreset::Midnight, &custom(), Some(&song))), "#200f17");
        let grey = Song { tint: FALLBACK_TINT, pair: None };
        assert_eq!(hex(lamp_ground(Theme::Dark, ColorPreset::Midnight, &custom(), Some(&grey))), "#0b0a0d");
        let [r, g, b] = lamp_ground(Theme::Light, ColorPreset::Aurora, &custom(), Some(&song));
        assert!(r > 200 && g > 190 && b > 190, "cream, faintly stained");
    }
}
