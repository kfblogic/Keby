//! Turns a key press in the shortcut recorder into an accelerator string, the way
//! src/lib/shortcut.ts does for the Tauri app ("Ctrl+Alt+K", "Shift+F5", "Ctrl+ArrowUp").
//!
//! Slint reports the key as text: letters and digits as themselves, the others as private-use
//! characters (see `i_slint_common::key_codes`).

use crate::hotkey;

#[derive(Debug, PartialEq, Eq)]
pub enum Recorded {
    /// Only modifiers held so far: show them while the user finishes the combination.
    Pending(String),
    /// A key that can't be bound; the string is the strings.rs key of the reason.
    Invalid(&'static str),
    Ok(String),
    /// Backspace on its own: turn the shortcut off.
    Off,
    /// Escape: leave the recorder as it was.
    Cancel,
}

fn is_modifier(c: char) -> bool {
    matches!(c, '\u{10}'..='\u{18}')
}

/// The accelerator name of the key, or None when it can't be used.
fn key_name(c: char, ctrl: bool) -> Option<String> {
    Some(match c {
        'a'..='z' | 'A'..='Z' => c.to_ascii_uppercase().to_string(),
        '0'..='9' => c.to_string(),
        // Windows turns Ctrl+letter into a control code: Ctrl+A is U+0001 and so on.
        '\u{1}'..='\u{1a}' if ctrl && !matches!(c, '\u{8}' | '\u{9}' | '\u{a}') => ((c as u8 + 64) as char).to_string(),
        ' ' => "Space".into(),
        '\u{8}' => "Backspace".into(),
        '\u{9}' => "Tab".into(),
        '\u{a}' | '\r' => "Enter".into(),
        '\u{7f}' => "Delete".into(),
        '`' => "Backquote".into(),
        '-' => "Minus".into(),
        '=' => "Equal".into(),
        '[' => "BracketLeft".into(),
        ']' => "BracketRight".into(),
        '\\' => "Backslash".into(),
        ';' => "Semicolon".into(),
        '\'' => "Quote".into(),
        ',' => "Comma".into(),
        '.' => "Period".into(),
        '/' => "Slash".into(),
        '\u{F700}' => "ArrowUp".into(),
        '\u{F701}' => "ArrowDown".into(),
        '\u{F702}' => "ArrowLeft".into(),
        '\u{F703}' => "ArrowRight".into(),
        '\u{F704}'..='\u{F71B}' => format!("F{}", c as u32 - 0xF704 + 1),
        '\u{F727}' => "Insert".into(),
        '\u{F729}' => "Home".into(),
        '\u{F72B}' => "End".into(),
        '\u{F72C}' => "PageUp".into(),
        '\u{F72D}' => "PageDown".into(),
        '\u{F72F}' => "ScrollLock".into(),
        '\u{F730}' => "Pause".into(),
        '\u{F731}' => "PrintScreen".into(),
        '\u{F735}' => "ContextMenu".into(),
        _ => return None,
    })
}

fn modifiers(ctrl: bool, alt: bool, shift: bool, meta: bool) -> Vec<&'static str> {
    [(ctrl, "Ctrl"), (alt, "Alt"), (shift, "Shift"), (meta, "Super")].into_iter().filter(|(on, _)| *on).map(|(_, name)| name).collect()
}

pub fn record(text: &str, ctrl: bool, alt: bool, shift: bool, meta: bool) -> Recorded {
    let mods = modifiers(ctrl, alt, shift, meta);
    let mut chars = text.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else { return Recorded::Invalid("rec.badKey") };
    if c == '\u{1b}' {
        return Recorded::Cancel;
    }
    if c == '\u{8}' && mods.is_empty() {
        return Recorded::Off;
    }
    if is_modifier(c) {
        return Recorded::Pending(mods.join("+"));
    }
    let Some(key) = key_name(c, ctrl) else { return Recorded::Invalid("rec.badKey") };
    // A bare letter would hijack normal typing everywhere in Windows (function keys are fine).
    let is_fn = key.strip_prefix('F').is_some_and(|n| n.parse::<u32>().is_ok());
    if !is_fn && !mods.iter().any(|m| *m != "Shift") {
        return Recorded::Invalid("rec.needModifier");
    }
    let accel = mods.iter().copied().chain([key.as_str()]).collect::<Vec<_>>().join("+");
    // Only what the hotkey parser can register is offered.
    if hotkey::parse(&accel).is_err() {
        return Recorded::Invalid("rec.badKey");
    }
    Recorded::Ok(accel)
}

/// "Ctrl+Alt+K" -> ["Ctrl", "Alt", "K"] for the keycaps.
pub fn keys(accel: &str) -> Vec<String> {
    if accel.is_empty() { Vec::new() } else { accel.split('+').map(str::to_string).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_combination_becomes_an_accelerator() {
        assert_eq!(record("k", true, true, false, false), Recorded::Ok("Ctrl+Alt+K".into()));
        assert_eq!(record("\u{F708}", false, false, true, false), Recorded::Ok("Shift+F5".into()));
        assert_eq!(record("\u{F708}", false, false, false, false), Recorded::Ok("F5".into())); // a function key needs no modifier
        assert_eq!(record(" ", true, false, false, false), Recorded::Ok("Ctrl+Space".into()));
        assert_eq!(record("\u{F700}", true, false, false, true), Recorded::Ok("Ctrl+Super+ArrowUp".into()));
        assert_eq!(record("]", true, false, false, false), Recorded::Ok("Ctrl+BracketRight".into()));
        // Ctrl+K as Windows may report it: control code 0x0B.
        assert_eq!(record("\u{b}", true, true, false, false), Recorded::Ok("Ctrl+Alt+K".into()));
    }

    #[test]
    fn modifiers_alone_wait_and_a_bare_key_is_refused() {
        assert_eq!(record("\u{11}", true, false, false, false), Recorded::Pending("Ctrl".into()));
        assert_eq!(record("\u{10}", true, false, true, false), Recorded::Pending("Ctrl+Shift".into()));
        assert_eq!(record("k", false, false, false, false), Recorded::Invalid("rec.needModifier"));
        assert_eq!(record("k", false, false, true, false), Recorded::Invalid("rec.needModifier")); // Shift alone doesn't count
        assert_eq!(record("é", true, false, false, false), Recorded::Invalid("rec.badKey"));
        assert_eq!(record("", true, false, false, false), Recorded::Invalid("rec.badKey"));
    }

    #[test]
    fn escape_cancels_and_backspace_turns_it_off() {
        assert_eq!(record("\u{1b}", false, false, false, false), Recorded::Cancel);
        assert_eq!(record("\u{8}", false, false, false, false), Recorded::Off);
        // With a modifier Backspace is just a key.
        assert_eq!(record("\u{8}", true, false, false, false), Recorded::Ok("Ctrl+Backspace".into()));
    }

    #[test]
    fn everything_offered_can_be_registered_and_keycaps_split() {
        for (text, ctrl) in [("1", true), ("\u{F72C}", true), ("\u{7f}", true), ("-", true), ("\u{F731}", true)] {
            assert!(matches!(record(text, ctrl, false, false, false), Recorded::Ok(_)), "{text:?}");
        }
        assert_eq!(keys("Ctrl+Alt+K"), ["Ctrl", "Alt", "K"]);
        assert!(keys("").is_empty());
    }
}
