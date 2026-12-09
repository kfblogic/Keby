#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Keby Island — native Dynamic Island for Windows (Slint, no WebView).

use std::sync::{Arc, RwLock};

mod autostart;
mod claude;
mod clipboard;
mod clock;
mod convert;
mod db;
mod dropzone;
mod foreground;
mod hotkey;
mod http;
mod instance;
mod island;
mod layout;
mod logger;
mod lyrics;
mod media;
mod mode;
mod mood;
mod music;
mod notify;
mod palette;
mod paths;
mod recorder;
#[cfg(test)]
mod render;
mod settings;
mod settings_window;
mod shelf;
mod shell;
mod strings;
mod tasks;
mod translate;
mod tray;
mod updater;
mod volume;
mod watch;
mod weather;
mod win;
mod hud;

slint::include_modules!();

fn main() -> Result<(), Box<dyn std::error::Error>> {
    logger::init();
    if let Err(e) = run() {
        log::error!("Keby Island exited with error: {e}");
        return Err(e);
    }
    Ok(())
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    convert::clear_pending();
    // A second launch tells the running one to come forward, then exits.
    if !instance::first(tray::activate) {
        log::info!("Keby is already running; told it to come forward");
        return Ok(());
    }
    slint::BackendSelector::new().backend_name("winit".into()).renderer_name("software".into()).select()?;

    // The shared `keby.db`; without it (or a readable row) everything runs on the defaults.
    let db = match db::Db::open(&paths::data_dir().join("keby.db")) {
        Ok(db) => Some(Arc::new(db)),
        Err(e) => {
            log::warn!("couldn't open keby.db, using default settings: {e}");
            None
        }
    };
    let settings = db.as_deref().map(settings::load).unwrap_or_default();

    let ui = IslandWindow::new()?;
    ui.window().on_close_requested(|| {
        log::warn!("island window close requested; keeping shown");
        slint::CloseRequestResponse::KeepWindowShown
    });
    let win = layout::window_size();
    ui.set_win_width(win.width as f32);
    ui.set_win_height(win.height as f32);

    // The watcher places the window once Slint has created it (only after the loop runs), then
    // keeps it in place and click-through. Settings changes reach it through `placement`.
    let placement: watch::SharedPlacement = Arc::new(RwLock::new(watch::Placement {
        monitor: settings.monitor.clone(),
        offset: settings.position_offset,
        scale: settings.scale.factor(),
    }));
    let (language, shortcut, quick_paste_shortcut) = (settings.language, settings.shortcut.clone(), settings.quick_paste_shortcut.clone());
    let pill = island::Island::install(&ui, settings, db.clone());
    watch::start(&ui, pill, placement.clone());
    settings_window::init(db, placement);
    tray::install(language)?;
    hotkey::start(vec![(shortcut, island::toggle_island), (quick_paste_shortcut, island::quick_paste_island)]);
    island::Island::with(|i| {
        i.start_media();
        i.start_hud();
        i.start_weather();
        i.start_clipboard();
        i.start_claude();
        i.start_notify();
        i.start_updater();
    });
    log::info!("Keby Island (native) started");

    ui.show()?;
    slint::run_event_loop_until_quit()?;
    log::info!("Keby Island event loop exited");
    // A change made in the last 0.3 s before quitting is still kept.
    settings_window::flush();
    tray::remove();
    Ok(())
}
