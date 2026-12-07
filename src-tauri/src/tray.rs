use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, Wry,
};

use crate::{
    error::AppResult,
    island,
    settings::{self, Language, SettingsState},
};

fn open_settings(app: &AppHandle) {
    if let Err(e) = settings::open_window(app) {
        log::error!("open settings failed: {e}");
    }
}

/// Menu labels per language: (settings, hide, show, quit).
fn labels(lang: Language) -> (&'static str, &'static str, &'static str, &'static str) {
    match lang {
        Language::En => ("Settings…", "Hide island", "Show island", "Quit Keby Island"),
        Language::Id => ("Pengaturan…", "Sembunyikan island", "Tampilkan island", "Keluar dari Keby Island"),
    }
}

/// Kept so the labels can follow the language setting.
pub struct TrayItems {
    open: MenuItem<Wry>,
    toggle: MenuItem<Wry>,
    quit: MenuItem<Wry>,
}

/// Re-label the menu (called when the language changes).
pub fn relabel(app: &AppHandle, lang: Language) {
    let Some(items) = app.try_state::<TrayItems>() else { return };
    let (open, hide, show, quit) = labels(lang);
    let visible = island::window(app).and_then(|w| Ok(w.is_visible()?)).unwrap_or(true);
    let _ = items.open.set_text(open);
    let _ = items.toggle.set_text(if visible { hide } else { show });
    let _ = items.quit.set_text(quit);
}

pub fn init(app: &AppHandle) -> AppResult<()> {
    let (open_l, hide_l, _, quit_l) = labels(app.state::<SettingsState>().get().language);
    let open = MenuItem::with_id(app, "settings", open_l, true, None::<&str>)?;
    let toggle = MenuItem::with_id(app, "toggle", hide_l, true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", quit_l, true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &toggle, &PredefinedMenuItem::separator(app)?, &quit])?;
    app.manage(TrayItems { open, toggle, quit });

    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip("Keby Island")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, e| match e.id.as_ref() {
            "settings" => open_settings(app),
            "toggle" => {
                if let Ok(win) = island::window(app) {
                    let _ = if win.is_visible().unwrap_or(true) { win.hide() } else { win.show() };
                }
                relabel(app, app.state::<SettingsState>().get().language);
            }
            // Normal exit path: runs RunEvent::Exit, SQLite closes cleanly on drop.
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                open_settings(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}
