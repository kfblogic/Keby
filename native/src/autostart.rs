//! "Launch at startup": a value under HKCU\...\Run, like the Tauri autostart plugin.

use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{
        Foundation::ERROR_FILE_NOT_FOUND,
        System::Registry::{
            RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
            KEY_SET_VALUE, REG_SZ,
        },
    },
};

const VALUE: &str = "KebyIslandNative";

struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}

fn open(access: windows::Win32::System::Registry::REG_SAM_FLAGS) -> Result<Key, String> {
    let mut key = HKEY::default();
    unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"), None, access, &mut key) }
        .ok()
        .map_err(|e| e.to_string())?;
    Ok(Key(key))
}

fn enabled_as(name: &str) -> bool {
    let Ok(key) = open(KEY_READ) else { return false };
    unsafe { RegQueryValueExW(key.0, &HSTRING::from(name), None, None, None, None) }.is_ok()
}

fn set_as(name: &str, on: bool) -> Result<(), String> {
    let key = open(KEY_SET_VALUE)?;
    let name = HSTRING::from(name);
    if on {
        // Quoted, so a path with spaces still launches.
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let value: Vec<u8> = format!("\"{}\"", exe.display()).encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        unsafe { RegSetValueExW(key.0, PCWSTR(name.as_ptr()), None, REG_SZ, Some(&value)) }.ok().map_err(|e| e.to_string())
    } else {
        // Already absent is the goal state.
        match unsafe { RegDeleteValueW(key.0, PCWSTR(name.as_ptr())) } {
            e if e == ERROR_FILE_NOT_FOUND => Ok(()),
            e => e.ok().map_err(|e| e.to_string()),
        }
    }
}

pub fn is_enabled() -> bool {
    enabled_as(VALUE)
}

pub fn set_enabled(on: bool) -> Result<(), String> {
    set_as(VALUE, on)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn value_appears_and_disappears() {
        let name = "KebyIslandNativeTest";
        assert!(!enabled_as(name));
        set_as(name, true).unwrap();
        assert!(enabled_as(name));
        set_as(name, true).unwrap(); // idempotent
        set_as(name, false).unwrap();
        assert!(!enabled_as(name));
        set_as(name, false).unwrap(); // removing twice is fine
    }
}
