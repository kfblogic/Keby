#[cfg(windows)]
mod clipboard;
mod claude;
mod convert;
mod db;
#[cfg(windows)]
mod dropzone;
mod error;
#[cfg(windows)]
mod hud;
mod island;
mod lyrics;
#[cfg(windows)]
mod media;
mod notify;
mod settings;
#[cfg(windows)]
mod shelf;
#[cfg(windows)]
mod shell;
mod tasks;
mod tray;
mod updater;
#[cfg(windows)]
mod volume;
mod weather;

use std::sync::RwLock;

use tauri::{Emitter, Manager};
use tauri_plugin_global_shortcut::ShortcutState;

pub fn run() {
    tauri::Builder::default()
        // Must be first: a second launch just opens Settings in the running instance.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Err(e) = settings::open_window(app) {
                log::error!("open settings failed: {e}");
            }
        }))
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .build(),
        )
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, None))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state == ShortcutState::Pressed {
                        let quick = app.state::<settings::SettingsState>().get().quick_paste_shortcut;
                        if quick.parse::<tauri_plugin_global_shortcut::Shortcut>().is_ok_and(|q| q == *shortcut) {
                            clipboard::quick_open(app);
                        } else {
                            let _ = app.emit_to(island::LABEL, "island://toggle", ());
                        }
                    }
                })
                .build(),
        )
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let db = db::Db::open(&dir.join("keby.db"))?;
            let prefs = settings::load(&db);
            app.manage(db);

            let win = island::window(app.handle())?;
            island::set_placement(prefs.placement());
            island::set_layout(prefs.resolved_layout(app.handle()));
            convert::clear_pending();
            // Position before showing to avoid a flash at the default spot.
            island::place(&win)?;
            // Before show: Windows nudges the window on its first show, catch that move too.
            let anchored = win.clone();
            win.on_window_event(move |e| island::keep_anchored(&anchored, e));
            win.show()?;
            #[cfg(windows)]
            island::track_cursor(win.clone())?;
            #[cfg(windows)]
            dropzone::watch(app.handle().clone(), win.hwnd()?.0 as isize);

            // A failing side effect (shortcut taken by another app) must not stop startup.
            if let Err(e) = settings::apply(app.handle(), &prefs, None) {
                log::warn!("applying saved settings: {e}");
            }
            app.manage(settings::SettingsState(RwLock::new(prefs)));
            #[cfg(windows)]
            clipboard::watch(app.handle().clone())?;
            #[cfg(windows)]
            media::watch(app.handle().clone());
            weather::watch(app.handle().clone())?;
            lyrics::init(app.handle())?;
            #[cfg(windows)]
            hud::watch(app.handle().clone());
            #[cfg(windows)]
            notify::watch(app.handle().clone());
            claude::serve(app.handle().clone());
            tray::init(app.handle())?;
            updater::check_on_startup(app.handle().clone());
            log::info!("Keby Island started");
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            updater::update_check,
            updater::update_install,
            claude::claude_state,
            claude::claude_decide,
            claude::claude_answer,
            claude::claude_hooks_installed,
            claude::claude_hooks_install,
            island::get_island_layout,
            island::set_island_mode,
            island::list_monitors,
            island::set_lyrics_open,
            settings::get_settings,
            settings::get_settings_limits,
            settings::update_settings,
            settings::reset_settings,
            settings::open_settings,
            lyrics::lyrics_get,
            lyrics::open_lyrics_folder,
            weather::weather_get,
            weather::weather_refresh,
            weather::weather_search,
            weather::open_location_settings,
            volume::volume_get,
            volume::volume_set,
            media::media_get,
            media::media_cover,
            media::media_control,
            clipboard::clipboard_list,
            clipboard::clipboard_copy,
            clipboard::clipboard_drag_out,
            clipboard::clipboard_ocr,
            clipboard::clipboard_quick_paste,
            clipboard::clipboard_quick_cancel,
            clipboard::clipboard_pin,
            clipboard::clipboard_delete,
            clipboard::clipboard_clear,
            clipboard::clipboard_image,
            shelf::shelf_add,
            shelf::shelf_list,
            shelf::shelf_remove,
            shelf::shelf_clear,
            shelf::shelf_reveal,
            shelf::shelf_thumbnail,
            shelf::shelf_drag_out,
            convert::convert_files,
            convert::convert_save,
            convert::convert_discard,
            notify::notify_get,
            notify::notify_request_access,
            notify::notify_dismiss,
            notify::notify_open,
            notify::notify_clear,
            notify::open_notification_settings,
            island::set_calendar_open,
            tasks::tasks_list,
            tasks::tasks_add,
            tasks::tasks_take_due,
            tasks::tasks_set_done,
            tasks::tasks_delete,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Keby Island");
}
