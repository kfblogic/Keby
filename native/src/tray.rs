//! Tray icon and menu. Left click opens Settings.

use std::{cell::RefCell, sync::atomic::Ordering};

use tray_icon::{
    menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem},
    Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
};

use crate::{autostart, settings::Language, settings_window, watch::USER_HIDDEN};

/// Menu labels: (settings, hide, show, launch at startup, quit).
fn labels(lang: Language) -> (&'static str, &'static str, &'static str, &'static str, &'static str) {
    match lang {
        Language::En => ("Settings…", "Hide island", "Show island", "Launch at startup", "Quit Keby Island"),
        Language::Id => ("Pengaturan…", "Sembunyikan island", "Tampilkan island", "Mulai bersama Windows", "Keluar dari Keby Island"),
    }
}

struct Tray {
    _icon: TrayIcon,
    lang: Language,
    settings: MenuItem,
    quit: MenuItem,
    toggle: MenuItem,
    autostart: CheckMenuItem,
}

thread_local! {
    static TRAY: RefCell<Option<Tray>> = const { RefCell::new(None) };
}

fn toggle_text(lang: Language, hidden: bool) -> &'static str {
    let (_, hide, show, ..) = labels(lang);
    if hidden { show } else { hide }
}

/// Create the tray icon on this (the UI) thread, which must keep pumping messages.
pub fn install(lang: Language) -> Result<(), Box<dyn std::error::Error>> {
    let (settings_label, _, _, startup, quit) = labels(lang);
    let settings = MenuItem::with_id("settings", settings_label, true, None);
    let toggle = MenuItem::with_id("toggle", toggle_text(lang, false), true, None);
    let autostart = CheckMenuItem::with_id("autostart", startup, true, autostart::is_enabled(), None);
    let quit = MenuItem::with_id("quit", quit, true, None);
    let menu = Menu::new();
    menu.append_items(&[&settings, &toggle, &autostart, &PredefinedMenuItem::separator(), &quit])?;
    let icon = TrayIconBuilder::new()
        .with_tooltip("Keby Island")
        .with_icon(Icon::from_resource(1, Some((32, 32)))?)
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .build()?;
    TRAY.with(|t| *t.borrow_mut() = Some(Tray { _icon: icon, lang, settings, toggle, autostart, quit }));
    // The handler may run on any thread; the menu items only live on the UI thread.
    // Logged so "the tray doesn't react" can be told apart from "the clicks never arrive".
    TrayIconEvent::set_event_handler(Some(|e: TrayIconEvent| {
        log::info!("tray event: {e:?}");
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
            let _ = slint::invoke_from_event_loop(settings_window::open);
        }
    }));
    MenuEvent::set_event_handler(Some(|e: MenuEvent| {
        let id = e.id.0;
        let _ = slint::invoke_from_event_loop(move || match id.as_str() {
            "settings" => settings_window::open(),
            "toggle" => set_hidden(!USER_HIDDEN.load(Ordering::Relaxed)),
            "autostart" => toggle_autostart(),
            // Normal exit path: the event loop returns and `main` drops the tray icon.
            "quit" => {
                log::info!("quit requested from tray");
                let _ = slint::quit_event_loop();
            }
            _ => {}
        });
    }));
    Ok(())
}

pub fn set_hidden(hidden: bool) {
    USER_HIDDEN.store(hidden, Ordering::Relaxed);
    TRAY.with(|t| {
        if let Some(t) = t.borrow().as_ref() {
            t.toggle.set_text(toggle_text(t.lang, hidden));
        }
    });
}

/// The language changed in Settings: every menu label follows.
pub fn relabel(lang: Language) {
    TRAY.with(|t| {
        if let Some(t) = t.borrow_mut().as_mut() {
            let (settings, _, _, startup, quit) = labels(lang);
            t.lang = lang;
            t.settings.set_text(settings);
            t.toggle.set_text(toggle_text(lang, USER_HIDDEN.load(Ordering::Relaxed)));
            t.autostart.set_text(startup);
            t.quit.set_text(quit);
        }
    });
}

/// A second launch (the running instance is told to come forward): show the island if hidden and
/// open Settings, as the Tauri app does.
pub fn activate() {
    set_hidden(false);
    settings_window::open();
}

/// Drop the icon explicitly: the process may exit without running thread-local destructors,
/// which would leave a ghost icon in the tray until the mouse passes over it.
pub fn remove() {
    TRAY.with(|t| *t.borrow_mut() = None);
}

fn toggle_autostart() {
    let want = !autostart::is_enabled();
    if let Err(e) = autostart::set_enabled(want) {
        log::warn!("launch at startup: {e}");
    }
    // Show what the registry says, not what the click assumed.
    TRAY.with(|t| {
        if let Some(t) = t.borrow().as_ref() {
            t.autostart.set_checked(autostart::is_enabled());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hide_item_follows_state_and_language() {
        assert_eq!(toggle_text(Language::En, false), "Hide island");
        assert_eq!(toggle_text(Language::En, true), "Show island");
        assert_eq!(toggle_text(Language::Id, true), "Tampilkan island");
    }
}
