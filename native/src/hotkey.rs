//! Global hotkeys (`RegisterHotKey`). Accelerators use the format the Settings recorder
//! produces ("Ctrl+Alt+K", "Shift+F5", "Ctrl+Space", "Ctrl+Alt+ArrowUp").
//!
//! `WM_HOTKEY` goes to the thread that registered, and the UI event loop never dispatches
//! thread messages, so a thread of its own registers and waits.

use std::{
    sync::{
        atomic::{AtomicU32, Ordering},
        mpsc, Mutex,
    },
    time::Duration,
};

use windows::Win32::{
    Foundation::{LPARAM, WPARAM},
    System::Threading::GetCurrentThreadId,
    UI::{
        Input::KeyboardAndMouse::{
            RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN,
        },
        WindowsAndMessaging::{GetMessageW, PeekMessageW, PostThreadMessageW, MSG, PM_NOREMOVE, WM_APP, WM_HOTKEY, WM_USER},
    },
};

/// `Ok(None)` is "off" (an empty accelerator).
pub fn parse(accel: &str) -> Result<Option<(HOT_KEY_MODIFIERS, u32)>, String> {
    let accel = accel.trim();
    if accel.is_empty() {
        return Ok(None);
    }
    let mut parts: Vec<&str> = accel.split('+').map(str::trim).collect();
    let key = parts.pop().filter(|k| !k.is_empty()).ok_or_else(|| format!("no key in {accel:?}"))?;
    let mut mods = HOT_KEY_MODIFIERS(0);
    for m in parts {
        mods |= match m.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => MOD_CONTROL,
            "alt" | "option" => MOD_ALT,
            "shift" => MOD_SHIFT,
            "super" | "win" | "meta" | "cmd" | "command" => MOD_WIN,
            other => return Err(format!("unknown modifier {other:?} in {accel:?}")),
        };
    }
    let vk = vk_of(key).ok_or_else(|| format!("unknown key {key:?} in {accel:?}"))?;
    // A bare letter would hijack normal typing everywhere in Windows.
    let is_fn = (0x70..=0x87).contains(&vk);
    if !is_fn && mods.0 & !MOD_SHIFT.0 == 0 {
        return Err(format!("{accel:?} needs a modifier besides Shift"));
    }
    Ok(Some((mods, vk)))
}

fn vk_of(key: &str) -> Option<u32> {
    let k = key.to_ascii_lowercase();
    if let [c @ b'a'..=b'z'] | [c @ b'0'..=b'9'] = k.as_bytes() {
        return Some(c.to_ascii_uppercase() as u32);
    }
    if let Some(n) = k.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()).filter(|n| (1..=24).contains(n)) {
        return Some(0x70 + n - 1);
    }
    Some(match k.as_str() {
        "space" => 0x20,
        "enter" | "return" => 0x0D,
        "tab" => 0x09,
        "escape" | "esc" => 0x1B,
        "backspace" => 0x08,
        "delete" | "del" => 0x2E,
        "insert" => 0x2D,
        "home" => 0x24,
        "end" => 0x23,
        "pageup" => 0x21,
        "pagedown" => 0x22,
        "arrowleft" | "left" => 0x25,
        "arrowup" | "up" => 0x26,
        "arrowright" | "right" => 0x27,
        "arrowdown" | "down" => 0x28,
        "backquote" | "`" => 0xC0,
        "minus" | "-" => 0xBD,
        "equal" | "=" => 0xBB,
        "bracketleft" | "[" => 0xDB,
        "bracketright" | "]" => 0xDD,
        "backslash" | "\\" => 0xDC,
        "intlbackslash" => 0xE2,
        "semicolon" | ";" => 0xBA,
        "quote" | "'" => 0xDE,
        "comma" | "," => 0xBC,
        "period" | "." => 0xBE,
        "slash" | "/" => 0xBF,
        // The numeric keypad: Windows tells the digits apart from the main row by their own codes.
        "numpad0" => 0x60,
        "numpad1" => 0x61,
        "numpad2" => 0x62,
        "numpad3" => 0x63,
        "numpad4" => 0x64,
        "numpad5" => 0x65,
        "numpad6" => 0x66,
        "numpad7" => 0x67,
        "numpad8" => 0x68,
        "numpad9" => 0x69,
        "numpadmultiply" => 0x6A,
        "numpadadd" => 0x6B,
        "numpadcomma" => 0x6C,
        "numpadsubtract" => 0x6D,
        "numpaddecimal" => 0x6E,
        "numpaddivide" => 0x6F,
        // RegisterHotKey can't tell the keypad's Enter from the main one.
        "numpadenter" => 0x0D,
        "capslock" => 0x14,
        "numlock" => 0x90,
        "scrolllock" => 0x91,
        "pause" => 0x13,
        "printscreen" => 0x2C,
        "contextmenu" => 0x5D,
        "audiovolumemute" => 0xAD,
        "audiovolumedown" => 0xAE,
        "audiovolumeup" => 0xAF,
        "mediatracknext" => 0xB0,
        "mediatrackprevious" => 0xB1,
        "mediastop" => 0xB2,
        "mediaplaypause" => 0xB3,
        _ => return None,
    })
}

type Bindings = Vec<(String, fn())>;

struct Request {
    bindings: Bindings,
    reply: mpsc::Sender<Result<(), String>>,
}

static REQUEST: Mutex<Option<Request>> = Mutex::new(None);
/// The hotkey thread's id, 0 until it runs: `replace` posts its request to it.
static THREAD: AtomicU32 = AtomicU32::new(0);

/// Register the bindings. The actions come back by hotkey id (index + 1); a binding that cannot be
/// registered (another app owns the key) stops there and its accelerator is the error.
fn register(bindings: &Bindings) -> (Vec<fn()>, Result<(), String>) {
    let mut actions = Vec::new();
    for (accel, action) in bindings {
        let (mods, vk) = match parse(accel) {
            Ok(Some(hot)) => hot,
            Ok(None) => continue,
            Err(e) => {
                log::warn!("hotkey ignored: {e}");
                continue;
            }
        };
        let id = actions.len() as i32 + 1;
        if let Err(e) = unsafe { RegisterHotKey(None, id, mods | MOD_NOREPEAT, vk) } {
            log::warn!("couldn't register {accel}, another app may be using it: {e}");
            return (actions, Err(accel.clone()));
        }
        actions.push(*action);
    }
    (actions, Ok(()))
}

fn unregister(count: usize) {
    for id in 1..=count {
        let _ = unsafe { UnregisterHotKey(None, id as i32) };
    }
}

/// Register every binding and run `action` (on the UI thread) when its key is pressed. A key
/// another app already owns is logged and skipped: it must not stop the rest of startup.
pub fn start(bindings: Bindings) {
    std::thread::spawn(move || {
        let mut msg = MSG::default();
        // Calling a message function creates this thread's queue, so `replace` can post to it.
        let _ = unsafe { PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE) };
        THREAD.store(unsafe { GetCurrentThreadId() }, Ordering::SeqCst);
        let mut current = bindings;
        let (mut actions, _) = register(&current);
        while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
            match msg.message {
                WM_HOTKEY => {
                    if let Some(action) = actions.get((msg.wParam.0 as usize).wrapping_sub(1)) {
                        if slint::invoke_from_event_loop(*action).is_err() {
                            return;
                        }
                    }
                }
                WM_APP => {
                    let Some(request) = REQUEST.lock().unwrap_or_else(|e| e.into_inner()).take() else { continue };
                    unregister(actions.len());
                    let (new_actions, result) = register(&request.bindings);
                    if result.is_ok() {
                        (current, actions) = (request.bindings, new_actions);
                    } else {
                        // The new key is taken: keep working with the old ones.
                        unregister(new_actions.len());
                        actions = register(&current).0;
                    }
                    let _ = request.reply.send(result);
                }
                _ => {}
            }
        }
    });
}

/// Swap the registered shortcuts for `bindings`. `Err` is the accelerator another app already
/// owns (empty when the hotkey thread isn't running); the old shortcuts stay registered then.
pub fn replace(bindings: Bindings) -> Result<(), String> {
    let thread = THREAD.load(Ordering::SeqCst);
    if thread == 0 {
        return Err(String::new());
    }
    let (reply, wait) = mpsc::channel();
    *REQUEST.lock().unwrap_or_else(|e| e.into_inner()) = Some(Request { bindings, reply });
    if unsafe { PostThreadMessageW(thread, WM_APP, WPARAM(0), LPARAM(0)) }.is_err() {
        return Err(String::new());
    }
    wait.recv_timeout(Duration::from_secs(2)).unwrap_or_else(|_| Err(String::new()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noop() {}

    /// Whether this test thread can take the key now (so nobody else holds it).
    fn free(vk: u32) -> bool {
        let got = unsafe { RegisterHotKey(None, 900, MOD_CONTROL | MOD_ALT | MOD_SHIFT, vk) }.is_ok();
        if got {
            let _ = unsafe { UnregisterHotKey(None, 900) };
        }
        got
    }

    #[test]
    fn replace_swaps_the_registered_keys_and_keeps_the_old_ones_when_the_new_is_taken() {
        // Ctrl+Alt+Shift+F10/F11/F12: keys nobody binds.
        start(vec![("Ctrl+Alt+Shift+F11".into(), noop as fn())]);
        while THREAD.load(Ordering::SeqCst) == 0 {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!free(0x7A), "start registered F11");
        assert_eq!(replace(vec![("Ctrl+Alt+Shift+F12".into(), noop as fn())]), Ok(()));
        assert!(free(0x7A), "F11 was released");
        assert!(!free(0x7B), "F12 is held now");

        // Another party holds F10: the swap fails and F12 stays.
        assert!(unsafe { RegisterHotKey(None, 901, MOD_CONTROL | MOD_ALT | MOD_SHIFT, 0x79) }.is_ok());
        assert_eq!(replace(vec![("Ctrl+Alt+Shift+F10".into(), noop as fn())]), Err("Ctrl+Alt+Shift+F10".to_string()));
        assert!(!free(0x7B), "F12 is still held after the failed swap");
        let _ = unsafe { UnregisterHotKey(None, 901) };
        // Off: every key is released.
        assert_eq!(replace(vec![(String::new(), noop as fn())]), Ok(()));
        assert!(free(0x7B));
    }

    #[test]
    fn parses_what_the_recorder_produces() {
        assert_eq!(parse("Ctrl+Alt+K").unwrap(), Some((MOD_CONTROL | MOD_ALT, 0x4B)));
        assert_eq!(parse("Shift+F5").unwrap(), Some((MOD_SHIFT, 0x74)));
        assert_eq!(parse("F5").unwrap(), Some((HOT_KEY_MODIFIERS(0), 0x74))); // a function key needs no modifier
        assert_eq!(parse("Ctrl+Space").unwrap(), Some((MOD_CONTROL, 0x20)));
        assert_eq!(parse("Super+Ctrl+ArrowUp").unwrap(), Some((MOD_WIN | MOD_CONTROL, 0x26)));
        assert_eq!(parse("ctrl + alt + 7").unwrap(), Some((MOD_CONTROL | MOD_ALT, 0x37)));
        assert_eq!(parse("").unwrap(), None); // off
    }

    #[test]
    fn knows_the_keys_the_tauri_recorder_writes() {
        // The recorder writes `KeyboardEvent.code` without its Key/Digit prefix.
        assert_eq!(parse("Ctrl+Alt+Numpad1").unwrap(), Some((MOD_CONTROL | MOD_ALT, 0x61)));
        assert_eq!(parse("Ctrl+NumpadAdd").unwrap(), Some((MOD_CONTROL, 0x6B)));
        assert_eq!(parse("Ctrl+BracketLeft").unwrap(), Some((MOD_CONTROL, 0xDB)));
        assert_eq!(parse("Ctrl+]").unwrap(), Some((MOD_CONTROL, 0xDD)));
        assert_eq!(parse("Ctrl+Semicolon").unwrap(), Some((MOD_CONTROL, 0xBA)));
        assert_eq!(parse("Alt+PageUp").unwrap(), Some((MOD_ALT, 0x21)));
        assert_eq!(parse("Ctrl+Delete").unwrap(), Some((MOD_CONTROL, 0x2E)));
        assert_eq!(parse("Ctrl+Alt+MediaPlayPause").unwrap(), Some((MOD_CONTROL | MOD_ALT, 0xB3)));
    }

    #[test]
    fn rejects_what_would_hijack_typing_or_cannot_be_bound() {
        assert!(parse("K").is_err());
        assert!(parse("Shift+K").is_err());
        assert!(parse("Banana+").is_err());
        assert!(parse("Ctrl+Hyper").is_err());
        assert!(parse("Ctrl+F25").is_err());
        assert!(parse("Wizard+K").is_err());
    }
}
