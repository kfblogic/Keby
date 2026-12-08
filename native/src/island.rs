//! The island's state (mode, scale, mood, clock, settings) and how it reaches the Slint window.
//!
//! One `Island` lives on the UI thread; the watcher thread reaches it through `with`, and reads
//! the pill's hit area from the shared atomic (`Island::pill`).

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc,
    },
    time::Duration,
};

use slint::{Color, ComponentHandle, Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, Timer, TimerMode};

use crate::{
    claude::{self, ClaudeMsg, ClaudeState, TAB_CLAUDE},
    clipboard::{self, Captured, ClipboardState},
    clock,
    convert::{self, ConvertMsg, ConvertState, TAB_CONVERT},
    db::Db,
    dropzone::{self, DragMsg, DropZone},
    hud::{self, Hud},
    layout::{calendar_size, lyrics_width, pill_size, shape_radius, shape_size, window_size, Size, FLOAT_TOP},
    lyrics::{self, Lyrics, LyricsState},
    media::{self, live_position, Action, CoverUpdate, NowPlaying},
    mode::{next_mode, IslandEvent, IslandMode},
    mood::{pick_mood, MoodInput},
    music::{self, MediaState},
    notify::{self, Notice, NotifyState, Status as NotifyStatus, PILL_SHOW_MS, TAB_NOTIFY},
    palette, settings_window,
    settings::{NotchStyle, Settings, Theme},
    shelf::{self, ShelfState, TAB_SHELF},
    shell,
    strings::t,
    tasks::{self, CalendarState, Phase, TasksMsg, TimerEngine, BREAK_MIN, FOCUS_MIN, TAB_CALENDAR, TAB_TIMER, TOAST_MS},
    translate::{self, SyncAction as TranslateSync, TranslateState, TAB_TRANSLATE},
    tray,
    updater::{self, UpdaterMsg, UpdaterState},
    volume::{self, Volume},
    weather::{self, WeatherState},
    win, CalendarView, ClaudeView, ClipboardView, ConvertSettingsView, ConvertView, DropView, HudView, IslandWindow, MusicView, NotifyPillView, NotifySettingsView, NotifyView, PillStyle, RailTab, ShelfView, TimerView, ToastView, TranslateView, UpdaterView,
    WeatherBadge, WeatherSettingsView, WeatherView,
};

// Same delays as useIsland.ts: a passing cursor doesn't open it, a brief exit doesn't close it.
const HOVER_OPEN: Duration = Duration::from_millis(120);
const HOVER_CLOSE: Duration = Duration::from_millis(350);
/// How long a system indicator stays in the pill.
const HUD_MS: Duration = Duration::from_millis(1600);
const HUD_NAMED_MS: Duration = Duration::from_millis(2600);
/// Keby naps after this long without the island changing mode (SLEEP_AFTER_MS in Island.tsx).
const SLEEP_AFTER: Duration = Duration::from_secs(2 * 60);
/// The pill's size animation (ANIM_MS in IslandShape.tsx).
const ANIM: Duration = Duration::from_millis(260);
/// The Music view's progress bar and time move this often.
const PROGRESS_TICK: Duration = Duration::from_millis(500);
/// Synced lyrics highlight word-by-word at this cadence while playing.
const LYRICS_TICK: Duration = Duration::from_millis(120);
/// Keby's centre from the pill's left edge: 16 px padding + half of the 32 px lamp.
const LAMP_X: f64 = 32.0;

thread_local! {
    static CURRENT: RefCell<Option<Rc<Island>>> = const { RefCell::new(None) };
}

/// Pill size as two f32 in one atomic, so the watcher thread needs no lock.
pub type SharedPill = Arc<AtomicU64>;

pub fn unpack(bits: u64) -> Size {
    Size { width: f32::from_bits((bits >> 32) as u32) as f64, height: f32::from_bits(bits as u32) as f64 }
}

fn pack(s: Size) -> u64 {
    ((s.width as f32).to_bits() as u64) << 32 | (s.height as f32).to_bits() as u64
}

/// How far Keby's eyes glance toward a cursor `(dx, dy)` logical px away, in lamp viewBox
/// units: up to 4 across and 2.6 down, full strength from 200 px (useLampEyes in KebyLamp.tsx).
fn look_offset(dx: f64, dy: f64) -> (f64, f64) {
    let n = dx.hypot(dy);
    let n = if n == 0.0 { 1.0 } else { n };
    let k = (n / 200.0).min(1.0);
    (dx / n * 4.0 * k, dy / n * 2.6 * k)
}

fn color(c: palette::Rgb) -> Color {
    Color::from_rgb_u8(c[0], c[1], c[2])
}

/// The gap above the pill: the floating style detaches it from the screen's edge.
fn top_gap(s: &Settings) -> f64 {
    if s.notch_style == NotchStyle::Floating { FLOAT_TOP } else { 0.0 }
}

/// The toggle hotkey's action (runs on the UI thread).
pub fn toggle_island() {
    Island::with(|i| i.toggle());
}

/// The quick-paste hotkey's action (runs on the UI thread).
pub fn quick_paste_island() {
    Island::with(|i| i.quick_open());
}

/// What the pill looks like for these settings, in `mode` at scale `k`. The island and the preview
/// in Settings both draw from this, so they cannot drift apart.
pub fn pill_style(
    s: &Settings,
    mode: IslandMode,
    k: f64,
    media: &MediaState,
    lyrics_open: bool,
    hud_active: bool,
    calendar_open: bool,
    toast_active: bool,
    hovered: bool,
) -> PillStyle {
    // Auto-hide: the resting pill is a thin tab unless a HUD indicator or toast pops it out.
    let tab = s.auto_hide && mode == IslandMode::Compact && !hud_active && !toast_active;
    let expanded = if calendar_open { calendar_size(k) } else { pill_size(IslandMode::Expanded, k) };
    let shape = if mode == IslandMode::Expanded && calendar_open { expanded } else { shape_size(mode, k, tab) };
    let extra = if mode == IslandMode::Expanded && lyrics_open && !calendar_open { lyrics_width(k) } else { 0.0 };
    let song = media.followed(s);
    PillStyle {
        width: (shape.width + extra) as f32,
        height: shape.height as f32,
        radius: shape_radius(mode, k, tab, s.radius) as f32,
        head_height: pill_size(IslandMode::Compact, k).height as f32,
        head_width: pill_size(IslandMode::Compact, k).width as f32,
        panel_width: (expanded.width + extra) as f32,
        panel_height: expanded.height as f32,
        top: top_gap(s) as f32,
        floating: s.notch_style == NotchStyle::Floating,
        tab,
        expanded: mode == IslandMode::Expanded,
        dropping: mode == IslandMode::Drop,
        hovered,
        mascot: s.mascot_enabled,
        playing: media.playing(s),
        ground: color(palette::lamp_ground(s.theme, s.color_preset, &s.color_custom, song)),
        ink: color(palette::ink(s.theme)),
        light: color(palette::lamp_light(s.theme, s.color_preset, &s.color_custom, song)),
        // Ink on the accent: dark plum on the dark theme's bright tints, white on the light theme's dark ones.
        on_light: if s.theme == Theme::Light { Color::from_rgb_u8(255, 255, 255) } else { Color::from_rgb_u8(0x1d, 0x10, 0x20) },
        opacity: s.opacity as f32,
        anim: if s.animations { ANIM.as_millis() as i64 } else { 0 },
        glass: s.glass,
        glass_tint: s.glass_tint as f32,
        light_theme: s.theme == Theme::Light,
    }
}

/// The pill, the Music view and the rail as one picture of "now" (the island, and the preview in
/// Settings, draw from it).
pub struct Stage {
    pub style: PillStyle,
    pub music: MusicView,
    pub hud: HudView,
    pub toast: ToastView,
    pub calendar: CalendarView,
    pub timer: TimerView,
    pub weather: WeatherView,
    pub weather_badge: WeatherBadge,
    pub clipboard: ClipboardView,
    pub claude: ClaudeView,
    pub notify_pill: NotifyPillView,
    pub notify: NotifyView,
    pub shelf: ShelfView,
    pub drop_view: DropView,
    pub convert: ConvertView,
    pub translate: TranslateView,
    pub tabs: ModelRc<RailTab>,
    pub settings_label: SharedString,
}

#[derive(Clone)]
struct ToastState {
    icon: &'static str,
    text: String,
}

pub struct Island {
    ui: slint::Weak<IslandWindow>,
    db: Option<Arc<Db>>,
    settings: RefCell<Settings>,
    media: RefCell<MediaState>,
    /// "Show now playing", for the poller's thread.
    media_on: Arc<AtomicBool>,
    /// "System indicators", for the HUD poller's thread.
    hud_on: Arc<AtomicBool>,
    hud: RefCell<Option<Hud>>,
    calendar: RefCell<CalendarState>,
    timer: RefCell<TimerEngine>,
    weather: RefCell<WeatherState>,
    clipboard: RefCell<ClipboardState>,
    clip_config: clipboard::Config,
    claude: RefCell<ClaudeState>,
    notify: RefCell<NotifyState>,
    shelf: RefCell<ShelfState>,
    convert: RefCell<ConvertState>,
    convert_on: Arc<AtomicBool>,
    translate: RefCell<TranslateState>,
    updater: RefCell<UpdaterState>,
    toast: RefCell<Option<ToastState>>,
    clip_search_focused: Cell<bool>,
    /// The view open in the panel (a rail tab's id).
    tab: Cell<i32>,
    mode: Cell<IslandMode>,
    /// Full lyrics pane open beside the player.
    lyrics_open: Cell<bool>,
    /// The scale picked from the monitor's width; used when the setting is "auto".
    auto_k: Cell<f64>,
    asleep: Cell<bool>,
    hovered: Cell<bool>,
    peeking: Cell<bool>,
    hover_timer: Timer,
    hud_timer: Timer,
    toast_timer: Timer,
    notify_pill_timer: Timer,
    peek_timer: Timer,
    copy_flash_timer: Timer,
    sleep_timer: Timer,
    clock_timer: Timer,
    progress_timer: Timer,
    progress_ms: Cell<u64>,
    pill: SharedPill,
}

impl Island {
    /// Creates the island for this thread (the UI thread) and returns the shared hit area.
    pub fn install(ui: &IslandWindow, settings: Settings, db: Option<Arc<Db>>) -> SharedPill {
        let pill = SharedPill::default();
        let mut cal = CalendarState::default();
        cal.load(db.as_deref(), settings.language);
        let weather_state = WeatherState {
            report: db.as_deref().and_then(weather::load_cache),
            problem: (!settings.weather_enabled).then_some(weather::Problem::Disabled),
            refreshing: false,
        };
        let clip_config = clipboard::Config::from_settings(&settings);
        let notify_state = NotifyState::new(settings.notify_enabled);
        let convert_on = Arc::new(AtomicBool::new(settings.convert_enabled));
        let island = Rc::new(Self {
            ui: ui.as_weak(),
            db,
            media_on: Arc::new(AtomicBool::new(settings.music_enabled)),
            hud_on: Arc::new(AtomicBool::new(settings.hud_enabled)),
            hud: RefCell::default(),
            calendar: RefCell::new(cal),
            timer: RefCell::default(),
            weather: RefCell::new(weather_state),
            clipboard: RefCell::default(),
            clip_config,
            claude: RefCell::new(ClaudeState::new()),
            notify: RefCell::new(notify_state),
            shelf: RefCell::default(),
            convert: RefCell::default(),
            convert_on,
            translate: RefCell::default(),
            updater: RefCell::default(),
            toast: RefCell::default(),
            clip_search_focused: Cell::new(false),
            settings: RefCell::new(settings),
            media: RefCell::default(),
            tab: Cell::new(0),
            mode: Cell::new(IslandMode::Compact),
            lyrics_open: Cell::new(false),
            auto_k: Cell::new(1.0),
            asleep: Cell::new(false),
            hovered: Cell::new(false),
            peeking: Cell::new(false),
            hover_timer: Timer::default(),
            hud_timer: Timer::default(),
            toast_timer: Timer::default(),
            notify_pill_timer: Timer::default(),
            peek_timer: Timer::default(),
            copy_flash_timer: Timer::default(),
            sleep_timer: Timer::default(),
            clock_timer: Timer::default(),
            progress_timer: Timer::default(),
            progress_ms: Cell::new(0),
            pill: pill.clone(),
        });
        ui.on_tab_picked(|id| Island::with(|i| i.pick_tab(id)));
        ui.on_music_control(|action| Island::with(|i| i.music_control(&action)));
        ui.on_toggle_lyrics(|| Island::with(|i| i.toggle_lyrics()));
        ui.on_volume_changed(|v| Island::with(|i| i.set_volume(v)));
        ui.on_volume_mute_toggled(|| Island::with(|i| i.toggle_mute()));
        ui.on_open_settings(settings_window::open);
        ui.on_music_action(settings_window::open);
        ui.on_cal_shift_month(|d| Island::with(|i| i.cal_shift_month(d)));
        ui.on_cal_pick_day(|d| Island::with(|i| i.cal_pick_day(&d)));
        ui.on_cal_add_task(|title| Island::with(|i| i.cal_add_task(&title)));
        ui.on_cal_toggle_done(|id, done| Island::with(|i| i.cal_toggle_done(id as i64, done)));
        ui.on_cal_delete_task(|id| Island::with(|i| i.cal_delete_task(id as i64)));
        ui.on_cal_toggle_time_picker(|| Island::with(|i| i.cal_toggle_time_picker()));
        ui.on_cal_close_time_picker(|| Island::with(|i| i.cal_close_time_picker()));
        ui.on_cal_pick_hour(|h| Island::with(|i| i.cal_pick_hour(&h)));
        ui.on_cal_pick_minute(|m| Island::with(|i| i.cal_pick_minute(&m)));
        ui.on_cal_clear_time(|| Island::with(|i| i.cal_clear_time()));
        ui.on_timer_start_focus(|| Island::with(|i| i.timer_start(Phase::Focus, FOCUS_MIN)));
        ui.on_timer_start_break(|| Island::with(|i| i.timer_start(Phase::Break, BREAK_MIN)));
        ui.on_timer_start_custom(|m| Island::with(|i| i.timer_start_custom(&m)));
        ui.on_timer_custom_minutes(|m| Island::with(|i| i.timer_custom_minutes(&m)));
        ui.on_timer_pause(|| Island::with(|i| i.timer_pause()));
        ui.on_timer_resume(|| Island::with(|i| i.timer_resume()));
        ui.on_timer_stop(|| Island::with(|i| i.timer_stop()));
        ui.on_focus_window(|| Island::with(|i| {
            if let Some(ui) = i.ui.upgrade() {
                tasks::focus_window(ui.window());
            }
        }));
        ui.on_weather_refresh(|| Island::with(|i| i.refresh_weather()));
        ui.on_open_location_settings(|| {
            let _ = weather::open_location_settings();
        });
        ui.on_clip_search(|q| Island::with(|i| i.clipboard_search(&q)));
        ui.on_clip_focus_search(|| Island::with(|i| i.clipboard_focus_search()));
        ui.on_clip_copy(|id| Island::with(|i| i.clipboard_copy(id as i64)));
        ui.on_clip_drag(|id| Island::with(|i| i.clipboard_drag(id as i64)));
        ui.on_clip_ocr(|id| Island::with(|i| i.clipboard_ocr(id as i64)));
        ui.on_clip_pin(|id, pinned| Island::with(|i| i.clipboard_pin(id as i64, pinned)));
        ui.on_clip_delete(|id| Island::with(|i| i.clipboard_delete(id as i64)));
        ui.on_clip_clear(|| Island::with(|i| i.clipboard_clear()));
        ui.on_clip_quick_key(|text, ctrl, alt, meta| {
            let mut handled = false;
            Island::with(|i| handled = i.clipboard_quick_key(&text, ctrl, alt, meta));
            handled
        });
        ui.on_claude_decide(|id, decision| Island::with(|i| i.claude_decide(id as u64, &decision)));
        ui.on_claude_toggle_option(|id, qi, lbl| Island::with(|i| i.claude_toggle_option(id as u64, qi as usize, &lbl)));
        ui.on_claude_set_other(|id, qi, txt| Island::with(|i| i.claude_set_other(id as u64, qi as usize, txt.to_string())));
        ui.on_claude_send_answer(|id| Island::with(|i| i.claude_send_answer(id as u64)));
        ui.on_claude_install_hooks(|on| Island::with(|i| i.claude_install_hooks(on)));
        ui.on_notify_status_action(|| Island::with(|i| i.notify_status_action()));
        ui.on_notify_toggle_hide_body(|| Island::with(|i| i.notify_toggle_hide_body()));
        ui.on_notify_clear(|| Island::with(|i| i.notify_clear()));
        ui.on_notify_reveal(|| Island::with(|i| i.notify_reveal()));
        ui.on_notify_unfocus(|| Island::with(|i| i.notify_unfocus()));
        ui.on_notify_focus(|id| Island::with(|i| i.notify_focus(id as u32)));
        ui.on_notify_dismiss(|id| Island::with(|i| i.notify_dismiss(id as u32)));
        ui.on_notify_open(|id| Island::with(|i| i.notify_open(id as u32)));
        ui.on_notify_mute(|app| Island::with(|i| i.notify_mute(&app)));
        ui.on_notify_unmute(|app| Island::with(|i| i.notify_unmute(&app)));
        ui.on_shelf_reveal(|id| Island::with(|i| i.shelf_reveal(id as i64)));
        ui.on_shelf_remove(|id| Island::with(|i| i.shelf_remove(id as i64)));
        ui.on_shelf_drag(|id| Island::with(|i| i.shelf_drag(id as i64)));
        ui.on_shelf_clear(|| Island::with(|i| i.shelf_clear()));
        ui.on_convert_toggle_enabled(|on| Island::with(|i| i.convert_toggle_enabled(on)));
        ui.on_convert_pick_target(|idx| Island::with(|i| i.convert_pick_target(idx)));
        ui.on_convert_save(|id| Island::with(|i| i.convert_save(id)));
        ui.on_convert_save_all(|| Island::with(|i| i.convert_save_all()));
        ui.on_convert_remove(|id| Island::with(|i| i.convert_remove(id)));
        ui.on_convert_reveal(|id| Island::with(|i| i.convert_reveal(id)));
        ui.on_convert_drag(|id| Island::with(|i| i.convert_drag(id)));
        ui.on_translate_pick_engine(|e| Island::with(|i| i.translate_pick_engine(&e)));
        ui.on_translate_reload(|| Island::with(|i| i.translate_reload()));
        ui.on_translate_open_browser(|| Island::with(|i| i.translate_open_browser()));
        island.refresh_clipboard_list();
        island.refresh_shelf();
        island.tick_clock();
        island.clock_timer.start(TimerMode::Repeated, Duration::from_secs(1), || Island::with(|i| i.tick_clock()));
        island.wake();
        island.apply();
        CURRENT.with(|c| *c.borrow_mut() = Some(island));
        pill
    }

    /// Runs `f` on the installed island. Call it on the UI thread only.
    pub fn with(f: impl FnOnce(&Rc<Island>)) {
        if let Some(island) = CURRENT.with(|c| c.borrow().clone()) {
            f(&island);
        }
    }

    /// The settings the island is showing now.
    pub fn settings(&self) -> Settings {
        self.settings.borrow().clone()
    }

    /// New settings from the Settings window: they apply at once.
    pub fn update(&self, settings: Settings) {
        let refetch = {
            let old = self.settings.borrow();
            weather::needs_refetch(&old, &settings)
        };
        self.media_on.store(settings.music_enabled, Ordering::Relaxed);
        self.hud_on.store(settings.hud_enabled, Ordering::Relaxed);
        if !settings.hud_enabled {
            *self.hud.borrow_mut() = None;
            self.hud_timer.stop();
        }
        if !settings.weather_enabled {
            let mut w = self.weather.borrow_mut();
            w.problem = Some(weather::Problem::Disabled);
            w.refreshing = false;
        } else if refetch {
            let mut w = self.weather.borrow_mut();
            if w.problem == Some(weather::Problem::Disabled) {
                w.problem = None;
            }
        }
        *self.settings.borrow_mut() = settings;
        self.clip_config.apply(&self.settings.borrow());
        self.convert_on.store(self.settings.borrow().convert_enabled, Ordering::Relaxed);
        {
            let s = self.settings.borrow();
            notify::sync_settings(&s);
            let mut n = self.notify.borrow_mut();
            if !s.notify_enabled {
                n.status = NotifyStatus::Off;
            } else if n.status == NotifyStatus::Off {
                n.status = NotifyStatus::Unknown;
            }
        }
        if refetch && self.settings.borrow().weather_enabled {
            weather::wake(&self.settings.borrow());
        }
        self.refresh_clipboard_list();
        self.tick_clock();
        self.sync_lyrics();
        self.apply();
    }

    /// The scale in use: the setting, or the one picked from the monitor ("auto").
    pub fn k(&self) -> f64 {
        self.settings.borrow().scale.factor().unwrap_or(self.auto_k.get())
    }

    /// The monitor changed (another screen, a resolution change): the "auto" scale may too.
    pub fn set_auto_k(&self, k: f64) {
        self.auto_k.set(k);
        self.apply();
    }

    /// The toggle hotkey: open when compact, close when expanded.
    pub fn toggle(&self) {
        self.go(next_mode(self.mode.get(), IslandEvent::Toggle));
    }

    fn go(&self, next: IslandMode) {
        if next != self.mode.get() {
            if next == IslandMode::Compact {
                let was_quick = {
                    let mut c = self.clipboard.borrow_mut();
                    let q = c.quick;
                    c.quick = false;
                    q
                };
                let was_search = self.clip_search_focused.replace(false);
                if let Some(hwnd) = self.ui.upgrade().and_then(|u| win::hwnd_of(u.window())) {
                    if was_quick {
                        clipboard::quick_cancel(hwnd);
                    } else if was_search {
                        clipboard::set_activatable(hwnd, false);
                    }
                }
                self.notify.borrow_mut().unfocus();
            }
            self.mode.set(next);
            self.wake();
            self.apply();
        }
    }

    /// Any change of mode wakes Keby and restarts the nap timer.
    fn wake(&self) {
        self.asleep.set(false);
        self.sleep_timer.start(TimerMode::SingleShot, SLEEP_AFTER, || {
            Island::with(|i| {
                i.asleep.set(true);
                i.apply();
            })
        });
    }

    fn tick_clock(&self) {
        let (n, lang) = (clock::now(), self.settings.borrow().language);
        if let Some(ui) = self.ui.upgrade() {
            ui.set_date(clock::date(lang, n).into());
            ui.set_time(clock::time(lang, n).into());
        }
        let timer_running = self.timer.borrow().run.is_some();
        let rem_alert = self.calendar.borrow_mut().tick(self.db.as_deref(), lang, n);
        let timer_alert = self.timer.borrow_mut().tick(tasks::now_ms(), lang);
        if let Some(a) = rem_alert {
            self.handle_tasks_msg(TasksMsg::ReminderDue { toast: a.toast, peek_ms: a.peek_ms });
        } else if let Some(a) = timer_alert {
            self.handle_tasks_msg(TasksMsg::TimerDone { toast: a.toast, peek_ms: a.peek_ms });
        } else if timer_running {
            self.apply();
        }
    }

    pub fn handle_tasks_msg(&self, msg: TasksMsg) {
        tasks::play_alert_sound();
        match msg {
            TasksMsg::ReminderDue { toast, peek_ms } => {
                self.show_toast("bell", toast);
                self.tab.set(TAB_CALENDAR);
                self.peek(peek_ms);
            }
            TasksMsg::TimerDone { toast, peek_ms } => {
                self.show_toast("timer", toast);
                self.tab.set(TAB_TIMER);
                self.peek(peek_ms);
            }
        }
        self.apply();
    }

    fn show_toast(&self, icon: &'static str, text: String) {
        *self.toast.borrow_mut() = Some(ToastState { icon, text });
        self.wake();
        self.toast_timer.start(TimerMode::SingleShot, Duration::from_millis(TOAST_MS), || {
            Island::with(|i| {
                *i.toast.borrow_mut() = None;
                i.apply();
            });
        });
    }

    fn peek(&self, peek_ms: u64) {
        self.peeking.set(true);
        self.go(IslandMode::Expanded);
        self.peek_timer.start(TimerMode::SingleShot, Duration::from_millis(peek_ms), || {
            Island::with(|i| {
                i.peeking.set(false);
                if !i.hovered.get() {
                    i.go(IslandMode::Compact);
                }
            });
        });
    }

    fn cal_shift_month(&self, delta: i32) {
        let lang = self.settings.borrow().language;
        self.calendar.borrow_mut().shift_month(self.db.as_deref(), lang, delta);
        self.apply();
    }

    fn cal_pick_day(&self, date: &str) {
        let lang = self.settings.borrow().language;
        self.calendar.borrow_mut().pick_day(self.db.as_deref(), lang, date);
        self.apply();
    }

    fn cal_add_task(&self, title: &str) {
        let lang = self.settings.borrow().language;
        self.calendar.borrow_mut().add_task(self.db.as_deref(), lang, title);
        self.apply();
    }

    fn cal_toggle_done(&self, id: i64, done: bool) {
        let lang = self.settings.borrow().language;
        self.calendar.borrow_mut().toggle_done(self.db.as_deref(), lang, id, done);
        self.apply();
    }

    fn cal_delete_task(&self, id: i64) {
        let lang = self.settings.borrow().language;
        self.calendar.borrow_mut().delete_task(self.db.as_deref(), lang, id);
        self.apply();
    }

    fn cal_toggle_time_picker(&self) {
        self.calendar.borrow_mut().toggle_time_picker();
        self.apply();
    }

    fn cal_close_time_picker(&self) {
        self.calendar.borrow_mut().close_time_picker();
        self.apply();
    }

    fn cal_pick_hour(&self, hour: &str) {
        self.calendar.borrow_mut().pick_hour(hour);
        self.apply();
    }

    fn cal_pick_minute(&self, minute: &str) {
        self.calendar.borrow_mut().pick_minute(minute, clock::now().hour);
        self.apply();
    }

    fn cal_clear_time(&self) {
        self.calendar.borrow_mut().clear_time();
        self.apply();
    }

    fn timer_start(&self, phase: Phase, minutes: u32) {
        self.timer.borrow_mut().start(phase, minutes, tasks::now_ms());
        self.apply();
    }

    fn timer_start_custom(&self, minutes_text: &str) {
        self.timer.borrow_mut().start_custom(minutes_text, tasks::now_ms());
        self.apply();
    }

    fn timer_custom_minutes(&self, minutes_text: &str) {
        self.timer.borrow_mut().set_custom_minutes(minutes_text);
        self.apply();
    }

    fn timer_pause(&self) {
        self.timer.borrow_mut().pause(tasks::now_ms());
        self.apply();
    }

    fn timer_resume(&self) {
        self.timer.borrow_mut().resume(tasks::now_ms());
        self.apply();
    }

    fn timer_stop(&self) {
        self.timer.borrow_mut().stop();
        self.apply();
    }

    /// The cursor is at (`x`, `y`) logical px from the window's top-left corner: Keby looks at it.
    pub fn look(&self, x: f64, y: f64) {
        let Some(ui) = self.ui.upgrade() else { return };
        let compact = pill_size(IslandMode::Compact, self.k());
        let (cx, cy) = ((window_size().width - compact.width) / 2.0 + LAMP_X, top_gap(&self.settings.borrow()) + compact.height / 2.0);
        let (lx, ly) = look_offset(x - cx, y - cy);
        ui.set_look_x(lx as f32);
        ui.set_look_y(ly as f32);
    }

    fn apply(&self) {
        self.sync_translate();
        let stage = self.stage_with(self.mode.get(), self.hovered.get());
        let (playing, asleep, hud_active, toast_active, weather_err, weather_load, clip_reading, claude_working, convert_busy, tr_err, tr_load) = {
            let s = self.settings.borrow();
            let m = self.media.borrow();
            let w = self.weather.borrow();
            let tr = self.translate.borrow();
            (
                m.playing(&s),
                self.asleep.get(),
                self.hud.borrow().is_some(),
                self.toast.borrow().is_some() || self.notify.borrow().current.is_some(),
                weather::is_failed(&s, &w),
                weather::is_loading(&s, &w),
                self.clipboard.borrow().reading_id.is_some(),
                self.claude.borrow().is_working(),
                self.convert.borrow().is_busy(),
                tr.status == translate::Status::Error,
                tr.status == translate::Status::Loading,
            )
        };
        // The gap above a floating pill counts as part of it for the cursor: the screen edge stays a target.
        let style = &stage.style;
        self.pill.store(pack(Size { width: style.width as f64, height: (style.height + style.top) as f64 }), Ordering::Relaxed);
        self.sync_progress();
        let Some(ui) = self.ui.upgrade() else { return };
        ui.set_pill(stage.style);
        ui.set_music(stage.music);
        ui.set_hud(stage.hud);
        ui.set_toast(stage.toast);
        ui.set_calendar(stage.calendar);
        ui.set_timer(stage.timer);
        ui.set_weather(stage.weather);
        ui.set_weather_badge(stage.weather_badge);
        ui.set_clipboard(stage.clipboard);
        ui.set_claude(stage.claude);
        ui.set_notify_pill(stage.notify_pill);
        ui.set_notify(stage.notify);
        ui.set_shelf(stage.shelf);
        ui.set_drop_view(stage.drop_view);
        ui.set_convert(stage.convert);
        ui.set_translate(stage.translate);
        ui.set_tabs(stage.tabs);
        ui.set_tab(self.tab.get());
        ui.set_settings_label(stage.settings_label);
        ui.set_mood(
            pick_mood(MoodInput {
                playing,
                hud: hud_active,
                toast: toast_active,
                error: weather_err || tr_err,
                loading: weather_load || clip_reading || claude_working || convert_busy || tr_load,
                ..MoodInput::new(self.mode.get(), asleep)
            })
            .name()
            .into(),
        );
    }

    /// The cursor entered or left the pill. Updates hover visual feedback immediately before
    /// starting the open/close timer, and restarting the timer cancels any pending mode change.
    pub fn hover(self: &Rc<Self>, inside: bool) {
        if !inside && (shell::is_dragging_out() || self.translate.borrow().is_focused()) {
            return;
        }
        let changed = self.hovered.replace(inside) != inside;
        if inside {
            self.peeking.set(false);
            self.peek_timer.stop();
        }
        if changed {
            self.apply();
        }
        let (island, event) = (self.clone(), if inside { IslandEvent::HoverEnter } else { IslandEvent::HoverLeave });
        self.hover_timer.start(TimerMode::SingleShot, if inside { HOVER_OPEN } else { HOVER_CLOSE }, move || {
            if !inside && (island.peeking.get() || shell::is_dragging_out() || island.translate.borrow().is_focused()) {
                return;
            }
            island.go(next_mode(island.mode.get(), event));
        });
    }

    pub fn arm_dropzone(&self, hwnd: windows::Win32::Foundation::HWND) {
        dropzone::arm(
            hwnd,
            self.convert_on.clone(),
            Arc::new(|msg| Island::with(|i| i.handle_drag(msg))),
        );
    }

    fn handle_drag(&self, msg: DragMsg) {
        match msg {
            DragMsg::Enter { zone, .. } => {
                self.shelf.borrow_mut().drop_zone = zone;
                self.go(next_mode(self.mode.get(), IslandEvent::DragEnter));
            }
            DragMsg::Over { zone, .. } => {
                if self.shelf.borrow().drop_zone != zone {
                    self.shelf.borrow_mut().drop_zone = zone;
                    self.apply();
                }
            }
            DragMsg::Leave => {
                self.go(next_mode(self.mode.get(), IslandEvent::DragLeave));
            }
            DragMsg::Drop { paths, zone, .. } => {
                if zone == DropZone::Convert && self.settings.borrow().convert_enabled {
                    self.convert_drop(&paths);
                } else {
                    self.shelf_add(&paths);
                }
                self.go(next_mode(self.mode.get(), IslandEvent::Dropped));
            }
        }
    }

    fn refresh_shelf(&self) {
        let Some(db) = self.db.as_deref() else { return };
        match shelf::list(db) {
            Ok(items) => {
                let missing = {
                    let mut st = self.shelf.borrow_mut();
                    st.items = items;
                    st.error.clear();
                    shelf::collect_missing_thumbs(&mut st)
                };
                shelf::load_thumbs_async(missing, |path, rgba| {
                    Island::with(|i| {
                        shelf::apply_thumb(&mut i.shelf.borrow_mut(), &path, rgba);
                        i.apply();
                    });
                });
            }
            Err(e) => {
                self.shelf.borrow_mut().error = e;
            }
        }
    }

    fn shelf_add(&self, paths: &[String]) {
        let Some(db) = self.db.as_deref() else { return };
        match shelf::add(db, paths) {
            Ok(_) => {
                self.tab.set(TAB_SHELF);
                let lang = self.settings.borrow().language;
                if let Some(text) = shelf::drop_toast(lang, paths) {
                    self.show_toast("shelf", text);
                }
                self.refresh_shelf();
                self.apply();
            }
            Err(e) => {
                self.shelf.borrow_mut().error = e;
                self.apply();
            }
        }
    }

    fn shelf_reveal(&self, id: i64) {
        let Some(db) = self.db.as_deref() else { return };
        if let Err(e) = shelf::reveal(db, id) {
            self.shelf.borrow_mut().error = e;
            self.apply();
        }
    }

    fn shelf_remove(&self, id: i64) {
        let Some(db) = self.db.as_deref() else { return };
        if let Err(e) = shelf::remove(db, id) {
            self.shelf.borrow_mut().error = e;
            self.apply();
            return;
        }
        self.refresh_shelf();
        self.apply();
    }

    fn shelf_clear(&self) {
        let Some(db) = self.db.as_deref() else { return };
        if let Err(e) = shelf::clear(db) {
            self.shelf.borrow_mut().error = e;
            self.apply();
            return;
        }
        self.refresh_shelf();
        self.apply();
    }

    fn shelf_drag(&self, id: i64) {
        let Some(db) = self.db.as_deref() else { return };
        let Some(hwnd) = self.ui.upgrade().and_then(|u| win::hwnd_of(u.window())) else { return };
        if let Err(e) = shelf::drag_out(hwnd.0 as isize, db, id) {
            self.shelf.borrow_mut().error = e;
            self.apply();
        }
    }

    fn convert_drop(&self, paths: &[String]) {
        if paths.is_empty() {
            return;
        }
        let (target, lang) = {
            let s = self.settings.borrow();
            (s.convert_target, s.language)
        };
        let batch = self.convert.borrow_mut().enqueue(paths);
        self.tab.set(TAB_CONVERT);
        self.show_toast("convert", convert::start_toast(lang, batch.len()));
        self.peek(convert::PEEK_MS);
        convert::start_async(batch, target, lang, |msg| {
            Island::with(|i| i.handle_convert_msg(msg));
        });
        self.apply();
        settings_window::convert_changed();
    }

    fn handle_convert_msg(&self, msg: ConvertMsg) {
        let lang = self.settings.borrow().language;
        match msg {
            ConvertMsg::Progress { id, progress } => {
                self.convert.borrow_mut().apply_progress(id, progress);
            }
            ConvertMsg::ItemDone { id, outcome } => {
                self.convert.borrow_mut().apply_outcome(id, outcome);
                settings_window::convert_changed();
            }
            ConvertMsg::BatchDone { ready_names, first_error } => {
                self.convert.borrow_mut().finish_job();
                let text = convert::done_toast(lang, &ready_names, first_error.as_deref());
                self.show_toast("convert", text);
                if !ready_names.is_empty() || first_error.is_some() {
                    self.tab.set(TAB_CONVERT);
                    self.peek(convert::PEEK_MS);
                }
                settings_window::convert_changed();
            }
        }
        self.apply();
    }

    fn convert_toggle_enabled(&self, on: bool) {
        self.settings.borrow_mut().convert_enabled = on;
        self.convert_on.store(on, Ordering::Relaxed);
        self.persist_settings();
        self.apply();
        settings_window::convert_changed();
    }

    fn convert_pick_target(&self, idx: i32) {
        self.settings.borrow_mut().convert_target = convert::target_from_index(idx);
        self.persist_settings();
        self.apply();
        settings_window::convert_changed();
    }

    fn convert_save(&self, id: i32) {
        let lang = self.settings.borrow().language;
        if let Ok(dest) = self.convert.borrow_mut().save_item(id, lang) {
            if let Some(db) = self.db.as_deref() {
                let _ = shelf::add(db, &[dest]);
                self.refresh_shelf();
            }
        }
        self.apply();
        settings_window::convert_changed();
    }

    fn convert_save_all(&self) {
        let lang = self.settings.borrow().language;
        let saved = self.convert.borrow_mut().save_all(lang);
        if !saved.is_empty() {
            if let Some(db) = self.db.as_deref() {
                let _ = shelf::add(db, &saved);
                self.refresh_shelf();
            }
        }
        self.apply();
        settings_window::convert_changed();
    }

    fn convert_remove(&self, id: i32) {
        let lang = self.settings.borrow().language;
        self.convert.borrow_mut().remove_item(id, lang);
        self.apply();
        settings_window::convert_changed();
    }

    fn convert_reveal(&self, id: i32) {
        if let Some(path) = self.convert.borrow().path_for_action(id) {
            let _ = convert::reveal(&path);
        }
    }

    fn convert_drag(&self, id: i32) {
        let Some(path) = self.convert.borrow().path_for_action(id) else { return };
        let Some(hwnd) = self.ui.upgrade().and_then(|u| win::hwnd_of(u.window())) else { return };
        let _ = convert::drag_out(hwnd.0 as isize, &path);
    }

    pub fn convert_clear(&self) {
        let lang = self.settings.borrow().language;
        self.convert.borrow_mut().clear(lang);
        self.apply();
        settings_window::convert_changed();
    }

    pub fn convert_settings_view(&self) -> ConvertSettingsView {
        convert::settings_view(&self.settings.borrow(), &self.convert.borrow())
    }

    fn translate_rect(&self) -> Option<(windows::Win32::Foundation::HWND, translate::ChildRect)> {
        let ui = self.ui.upgrade()?;
        let hwnd = win::hwnd_of(ui.window())?;
        let k = self.k();
        let panel = translate::panel_size(k);
        let top = top_gap(&self.settings.borrow());
        let dpi = translate::dpi_scale(hwnd);
        Some((hwnd, translate::viewport_rect(window_size().width, panel, top, dpi)))
    }

    fn sync_translate(&self) {
        let active = self.mode.get() == IslandMode::Expanded && self.tab.get() == TAB_TRANSLATE;
        let rect_info = self.translate_rect();
        let rect = rect_info.map(|(_, r)| r).unwrap_or(translate::ChildRect { x: 0, y: 0, width: 1, height: 1 });
        let action = self.translate.borrow_mut().plan_sync(active, rect);
        match action {
            TranslateSync::None => {}
            TranslateSync::Mount { generation, rect } => {
                let Some((hwnd, _)) = rect_info else { return };
                translate::set_activatable_passive(hwnd, true);
                match translate::mount(hwnd, rect, generation) {
                    Ok(host) => self.translate.borrow_mut().set_host(host),
                    Err((kind, detail)) => {
                        translate::set_activatable_passive(hwnd, false);
                        self.translate.borrow_mut().on_init_failed(generation, kind, detail);
                    }
                }
            }
            TranslateSync::Resize { rect } => {
                if let Some(host) = self.translate.borrow().host() {
                    host.resize(rect);
                }
            }
            TranslateSync::Destroy => {
                if let Some(mut host) = self.translate.borrow_mut().take_host() {
                    host.destroy();
                }
                if !self.clipboard.borrow().quick && !self.clip_search_focused.get() {
                    if let Some(hwnd) = self.ui.upgrade().and_then(|u| win::hwnd_of(u.window())) {
                        translate::set_activatable_passive(hwnd, false);
                    }
                }
            }
        }
    }

    pub fn translate_is_current(&self, generation: u64) -> bool {
        self.translate.borrow().is_current(generation)
    }

    pub fn translate_controller_ready(
        &self,
        generation: u64,
        ctrl: webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller,
    ) {
        if !self.translate.borrow_mut().on_controller_ready(generation) {
            translate::close_stale_controller(ctrl);
            return;
        }
        let rect = self.translate_rect().map(|(_, r)| r).unwrap_or(translate::ChildRect { x: 0, y: 0, width: 1, height: 1 });
        let url = self.translate.borrow().current_url();
        let mut host = self.translate.borrow_mut().take_host();
        let Some(h) = host.as_mut() else {
            translate::close_stale_controller(ctrl);
            return;
        };
        let res = translate::attach_controller(h, ctrl, rect, url, generation);
        {
            let mut tr = self.translate.borrow_mut();
            if tr.is_current(generation) {
                if let Some(h) = host.take() {
                    tr.set_host(h);
                }
                if let Err((kind, detail)) = res {
                    tr.on_init_failed(generation, kind, detail);
                }
            }
        }
        if let Some(mut leftover) = host {
            leftover.destroy();
        }
        self.apply();
    }

    pub fn translate_nav_starting(&self, generation: u64) {
        if self.translate.borrow_mut().on_navigation_starting(generation) {
            self.apply();
        }
    }

    pub fn translate_nav_completed(&self, generation: u64, success: bool, err_code: Option<i32>) {
        if self.translate.borrow_mut().on_navigation_completed(generation, success, err_code) {
            self.apply();
        }
    }

    pub fn translate_init_failed(&self, generation: u64, kind: translate::ErrorKind, detail: String) {
        if self.translate.borrow_mut().on_init_failed(generation, kind, detail) {
            self.apply();
        }
    }

    pub fn translate_focus_changed(&self, generation: u64, focused: bool) {
        if !self.translate.borrow_mut().on_focus_changed(generation, focused) {
            return;
        }
        if !focused && !self.hovered.get() && !self.peeking.get() && self.mode.get() == IslandMode::Expanded {
            self.go(IslandMode::Compact);
        }
    }

    fn translate_pick_engine(&self, id: &str) {
        let Some(engine) = translate::Engine::parse(id) else { return };
        let need_reload = {
            let mut tr = self.translate.borrow_mut();
            if !tr.set_engine(engine) {
                return;
            }
            let url = tr.current_url();
            if let Some(host) = tr.host() {
                let _ = host.navigate(url);
            }
            tr.status == translate::Status::Error
        };
        if need_reload {
            self.translate_reload();
        } else {
            self.apply();
        }
    }

    fn translate_reload(&self) {
        let need_remount = {
            let tr = self.translate.borrow();
            tr.status == translate::Status::Error || !tr.host().is_some_and(|h| h.has_controller())
        };
        if need_remount {
            if let Some((hwnd, rect)) = self.translate_rect() {
                if let Some(mut old) = self.translate.borrow_mut().take_host() {
                    old.destroy();
                }
                let generation = self.translate.borrow_mut().force_remount(rect);
                translate::set_activatable_passive(hwnd, true);
                match translate::mount(hwnd, rect, generation) {
                    Ok(host) => self.translate.borrow_mut().set_host(host),
                    Err((kind, detail)) => {
                        translate::set_activatable_passive(hwnd, false);
                        self.translate.borrow_mut().on_init_failed(generation, kind, detail);
                    }
                }
            }
        } else {
            let mut tr = self.translate.borrow_mut();
            tr.status = translate::Status::Loading;
            tr.error = None;
            tr.error_detail.clear();
            if let Some(host) = tr.host() {
                let _ = host.reload();
            }
        }
        self.apply();
    }

    fn translate_open_browser(&self) {
        let url = self.translate.borrow().current_url();
        let _ = translate::open_external(url);
    }

    /// Start asking Windows what is playing.
    pub fn start_media(&self) {
        media::start(self.media_on.clone());
    }

    /// Start watching system indicators (Caps Lock, volume, brightness, Bluetooth, Wi-Fi).
    pub fn start_hud(&self) {
        hud::start(self.hud_on.clone());
        volume::refresh_async();
    }

    pub fn start_weather(&self) {
        weather::start(self.db.clone(), &self.settings.borrow());
    }

    pub fn start_clipboard(&self) {
        clipboard::start(self.db.clone(), self.clip_config.clone());
    }

    pub fn start_claude(&self) {
        claude::start();
    }

    pub fn start_notify(&self) {
        notify::start(&self.settings.borrow());
    }

    pub fn start_updater(&self) {
        updater::start(|msg| Island::with(|i| i.handle_updater_msg(msg)));
    }

    pub fn updater_view(&self) -> UpdaterView {
        self.updater.borrow().view(self.settings.borrow().language)
    }

    pub fn updater_check(&self) {
        if !self.updater.borrow_mut().begin_check() {
            return;
        }
        settings_window::updater_changed();
        updater::check_async(|msg| Island::with(|i| i.handle_updater_msg(msg)));
    }

    pub fn updater_install(&self) {
        let Some(rel) = self.updater.borrow_mut().begin_install() else { return };
        settings_window::updater_changed();
        updater::install_async(rel, |msg| Island::with(|i| i.handle_updater_msg(msg)));
    }

    fn handle_updater_msg(&self, msg: UpdaterMsg) {
        let lang = self.settings.borrow().language;
        let ready_path = match &msg {
            UpdaterMsg::ReadyToInstall { installer_path, .. } => Some(installer_path.clone()),
            _ => None,
        };
        let toast = self.updater.borrow_mut().apply(msg, lang);
        if let Some(text) = toast {
            self.show_toast("update", text);
            self.apply();
        }
        settings_window::updater_changed();
        if let Some(path) = ready_path {
            match updater::launch_installer(&path) {
                Ok(()) => {
                    settings_window::flush();
                    tray::remove();
                    let _ = slint::quit_event_loop();
                }
                Err(e) => {
                    self.updater.borrow_mut().apply(UpdaterMsg::InstallFailed(e), lang);
                    settings_window::updater_changed();
                }
            }
        }
    }

    fn persist_settings(&self) {
        if let Some(db) = self.db.as_deref() {
            if let Err(e) = crate::settings::save(db, &self.settings.borrow()) {
                log::warn!("couldn't save settings: {e}");
            }
        }
    }

    fn arm_notify_pill_timer(&self) {
        self.notify_pill_timer.start(TimerMode::SingleShot, Duration::from_millis(PILL_SHOW_MS), || {
            Island::with(|i| {
                let has_next = i.notify.borrow_mut().advance_queue().is_some();
                if has_next {
                    i.arm_notify_pill_timer();
                }
                i.apply();
            });
        });
    }

    pub fn notify_status_changed(&self, status: NotifyStatus) {
        let enabled = self.settings.borrow().notify_enabled;
        self.notify.borrow_mut().status = if enabled { status } else { NotifyStatus::Off };
        self.apply();
        settings_window::notify_changed();
    }

    pub fn notify_arrived(&self, notice: Notice) {
        if !self.settings.borrow().notify_enabled {
            return;
        }
        let id = notice.id;
        let peek_ms = notify::peek_duration_ms(&notice.body);
        let first = self.notify.borrow_mut().push(notice);
        if first {
            self.arm_notify_pill_timer();
        }
        if self.mode.get() == IslandMode::Compact {
            self.notify.borrow_mut().focus_notice(id);
            self.tab.set(TAB_NOTIFY);
            self.peek(peek_ms);
        }
        self.apply();
    }

    pub fn notify_status_action(&self) {
        let status = self.notify.borrow().status;
        match status {
            NotifyStatus::Off => {
                self.settings.borrow_mut().notify_enabled = true;
                self.persist_settings();
                let s = self.settings.borrow().clone();
                notify::sync_settings(&s);
                self.notify.borrow_mut().status = NotifyStatus::Unknown;
                self.apply();
                settings_window::notify_changed();
            }
            NotifyStatus::Unknown => notify::request_access(),
            NotifyStatus::Denied => {
                if let Err(e) = notify::open_notification_settings() {
                    log::warn!("couldn't open notification settings: {e}");
                }
            }
            NotifyStatus::NoIdentity | NotifyStatus::Allowed => {}
        }
    }

    fn notify_toggle_hide_body(&self) {
        {
            let mut s = self.settings.borrow_mut();
            s.notify_hide_body = !s.notify_hide_body;
        }
        self.persist_settings();
        self.apply();
        settings_window::notify_changed();
    }

    fn notify_clear(&self) {
        self.notify.borrow_mut().clear();
        self.notify_pill_timer.stop();
        self.apply();
    }

    fn notify_reveal(&self) {
        self.notify.borrow_mut().reveal_detail();
        self.apply();
    }

    fn notify_unfocus(&self) {
        self.notify.borrow_mut().unfocus();
        self.apply();
    }

    fn notify_focus(&self, id: u32) {
        self.notify.borrow_mut().focus_notice(id);
        self.apply();
    }

    fn notify_dismiss(&self, id: u32) {
        if self.notify.borrow_mut().remove(id).is_some() {
            notify::dismiss_in_windows(id);
        }
        self.apply();
    }

    fn notify_open(&self, id: u32) {
        if let Some(n) = self.notify.borrow_mut().remove(id) {
            if n.whatsapp {
                notify::open_whatsapp(n);
            } else {
                notify::dismiss_in_windows(n.id);
            }
        }
        self.apply();
    }

    fn notify_mute(&self, app: &str) {
        let changed = notify::mute_app(&mut self.settings.borrow_mut().notify_muted_apps, app);
        if changed {
            self.persist_settings();
            notify::sync_settings(&self.settings.borrow());
            self.apply();
            settings_window::notify_changed();
        }
    }

    pub fn notify_unmute(&self, app: &str) {
        let changed = notify::unmute_app(&mut self.settings.borrow_mut().notify_muted_apps, app);
        if changed {
            self.persist_settings();
            notify::sync_settings(&self.settings.borrow());
            self.apply();
            settings_window::notify_changed();
        }
    }

    pub fn notify_settings_view(&self) -> NotifySettingsView {
        notify::settings_view(&self.settings.borrow(), &self.notify.borrow())
    }

    pub fn handle_claude_msg(&self, msg: ClaudeMsg) {
        let lang = self.settings.borrow().language;
        let ClaudeMsg::Changed(snap) = msg;
        let upd = self.claude.borrow_mut().apply_snapshot(snap, lang);
        if let Some(peek_ms) = upd.open_tab_peek_ms {
            self.tab.set(TAB_CLAUDE);
            self.peek(peek_ms);
        }
        for toast in upd.done_toasts {
            self.show_toast("claude", toast);
        }
        self.apply();
    }

    fn claude_decide(&self, id: u64, decision: &str) {
        let Some(d) = claude::Decision::parse(decision) else { return };
        let lang = self.settings.borrow().language;
        if let Err(e) = claude::decide(id, d) {
            self.claude.borrow_mut().set_error(e.message(lang));
        } else {
            self.claude.borrow_mut().clear_error();
        }
        self.apply();
    }

    fn claude_toggle_option(&self, req_id: u64, q_idx: usize, label: &str) {
        self.claude.borrow_mut().toggle_option(req_id, q_idx, label);
        self.apply();
    }

    fn claude_set_other(&self, req_id: u64, q_idx: usize, text: String) {
        self.claude.borrow_mut().set_other(req_id, q_idx, text);
        self.apply();
    }

    fn claude_send_answer(&self, req_id: u64) {
        let lang = self.settings.borrow().language;
        let Some(answers) = self.claude.borrow().build_answers(req_id) else {
            self.claude.borrow_mut().set_error(claude::ClaudeError::IncompleteAnswers.message(lang));
            self.apply();
            return;
        };
        if let Err(e) = claude::answer(req_id, answers) {
            self.claude.borrow_mut().set_error(e.message(lang));
        } else {
            self.claude.borrow_mut().clear_error();
        }
        self.apply();
    }

    pub fn claude_install_hooks(&self, on: bool) {
        let lang = self.settings.borrow().language;
        match claude::hooks_install(on) {
            Ok(installed) => self.claude.borrow_mut().set_hooks_installed(installed),
            Err(e) => self.claude.borrow_mut().set_error(e.message(lang)),
        }
        self.apply();
        settings_window::claude_changed();
    }

    pub fn claude_status(&self) -> (bool, String) {
        let c = self.claude.borrow();
        (c.hooks_installed, c.error.clone())
    }

    fn refresh_clipboard_list(&self) {
        let Some(db) = self.db.as_deref() else { return };
        let query = self.clipboard.borrow().query.clone();
        match clipboard::list(db, &query) {
            Ok(items) => {
                let mut c = self.clipboard.borrow_mut();
                c.items = items;
                c.error.clear();
                clipboard::sync_thumbs(&mut c);
            }
            Err(e) => {
                self.clipboard.borrow_mut().error = e;
            }
        }
    }

    pub fn clipboard_reload(&self) {
        self.refresh_clipboard_list();
        self.apply();
    }

    pub fn clipboard_captured(&self, captured: Captured) {
        let lang = self.settings.borrow().language;
        let tv = clipboard::toast_view(lang, Some(&captured));
        let icon = if captured.kind == clipboard::Kind::Image { "image" } else { "copy" };
        self.show_toast(icon, tv.text.to_string());
        self.refresh_clipboard_list();
        self.apply();
    }

    pub fn clipboard_error(&self, message: String) {
        self.clipboard.borrow_mut().error = message;
        self.apply();
    }

    fn clipboard_search(&self, query: &str) {
        self.clipboard.borrow_mut().query = query.to_string();
        self.refresh_clipboard_list();
        self.apply();
    }

    fn clipboard_focus_search(&self) {
        self.clip_search_focused.set(true);
        if let Some(hwnd) = self.ui.upgrade().and_then(|u| win::hwnd_of(u.window())) {
            clipboard::set_activatable(hwnd, true);
        }
    }

    fn flash_copied(&self, id: i64) {
        self.clipboard.borrow_mut().copied_id = Some(id);
        self.apply();
        self.copy_flash_timer.start(TimerMode::SingleShot, Duration::from_millis(1200), || {
            Island::with(|i| {
                i.clipboard.borrow_mut().copied_id = None;
                i.apply();
            });
        });
    }

    fn clipboard_copy(&self, id: i64) {
        let Some(db) = self.db.as_deref() else { return };
        let lang = self.settings.borrow().language;
        match clipboard::put_on_clipboard(db, id, lang) {
            Ok(()) => {
                self.clipboard.borrow_mut().error.clear();
                self.flash_copied(id);
            }
            Err(e) => {
                self.clipboard.borrow_mut().error = e;
                self.apply();
            }
        }
    }

    fn clipboard_drag(&self, id: i64) {
        let Some(db) = self.db.as_deref() else { return };
        let Some(hwnd) = self.ui.upgrade().and_then(|u| win::hwnd_of(u.window())) else { return };
        let lang = self.settings.borrow().language;
        if let Err(e) = clipboard::drag_out(hwnd.0 as isize, db, id, lang) {
            self.clipboard.borrow_mut().error = e;
            self.apply();
        }
    }

    fn clipboard_ocr(&self, id: i64) {
        let Some(db) = self.db.clone() else { return };
        {
            let mut c = self.clipboard.borrow_mut();
            if c.reading_id.is_some() {
                return;
            }
            c.reading_id = Some(id);
            c.error.clear();
        }
        let lang = self.settings.borrow().language;
        self.apply();
        clipboard::ocr_async(db, id, lang);
    }

    pub fn clipboard_ocr_done(&self, id: i64, res: Result<String, String>) {
        {
            let mut c = self.clipboard.borrow_mut();
            if c.reading_id == Some(id) {
                c.reading_id = None;
            }
            match res {
                Ok(_) => {
                    c.error.clear();
                    c.copied_id = Some(id);
                }
                Err(e) => c.error = e,
            }
        }
        self.refresh_clipboard_list();
        self.apply();
        if self.clipboard.borrow().copied_id == Some(id) {
            self.copy_flash_timer.start(TimerMode::SingleShot, Duration::from_millis(1200), || {
                Island::with(|i| {
                    i.clipboard.borrow_mut().copied_id = None;
                    i.apply();
                });
            });
        }
    }

    fn clipboard_pin(&self, id: i64, pinned: bool) {
        let Some(db) = self.db.as_deref() else { return };
        if let Err(e) = clipboard::set_pinned(db, id, pinned) {
            self.clipboard.borrow_mut().error = e;
            self.apply();
            return;
        }
        self.refresh_clipboard_list();
        self.apply();
    }

    fn clipboard_delete(&self, id: i64) {
        let Some(db) = self.db.as_deref() else { return };
        if let Err(e) = clipboard::delete(db, id) {
            self.clipboard.borrow_mut().error = e;
            self.apply();
            return;
        }
        self.refresh_clipboard_list();
        self.apply();
    }

    fn clipboard_clear(&self) {
        let Some(db) = self.db.as_deref() else { return };
        if let Err(e) = clipboard::clear(db, false) {
            self.clipboard.borrow_mut().error = e;
            self.apply();
            return;
        }
        self.refresh_clipboard_list();
        self.apply();
    }

    pub fn quick_open(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let Some(hwnd) = win::hwnd_of(ui.window()) else { return };
        if !unsafe { windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(hwnd).as_bool() } {
            return;
        }
        clipboard::remember_target(hwnd);
        clipboard::set_activatable(hwnd, true);
        self.tab.set(1);
        self.clipboard.borrow_mut().quick = true;
        self.refresh_clipboard_list();
        self.go(IslandMode::Expanded);
        self.apply();
        ui.invoke_focus_clip_quick();
    }

    fn clipboard_quick_key(&self, text: &str, ctrl: bool, alt: bool, meta: bool) -> bool {
        if !self.clipboard.borrow().quick {
            return false;
        }
        if clipboard::is_escape(text) {
            self.go(IslandMode::Compact);
            return true;
        }
        let Some(idx) = clipboard::quick_index(text, ctrl, alt, meta) else {
            return false;
        };
        let id = self.clipboard.borrow().items.get(idx).map(|item| item.id);
        let Some(id) = id else { return true };
        self.clipboard.borrow_mut().quick = false;
        self.mode.set(IslandMode::Compact);
        self.apply();
        if let (Some(db), Some(hwnd)) = (self.db.clone(), self.ui.upgrade().and_then(|u| win::hwnd_of(u.window()))) {
            let lang = self.settings.borrow().language;
            if let Err(e) = clipboard::quick_paste(db, hwnd, id, lang) {
                self.clipboard.borrow_mut().error = e;
                self.apply();
            }
        }
        true
    }

    pub fn refresh_weather(&self) {
        weather::wake(&self.settings.borrow());
    }

    pub fn weather_disabled(&self) {
        {
            let mut w = self.weather.borrow_mut();
            w.refreshing = false;
            w.problem = Some(weather::Problem::Disabled);
        }
        self.apply();
    }

    pub fn weather_refreshing(&self) {
        self.weather.borrow_mut().refreshing = true;
        self.apply();
    }

    pub fn weather_loaded(&self, res: Result<weather::Report, weather::Problem>) {
        {
            let mut w = self.weather.borrow_mut();
            w.refreshing = false;
            match res {
                Ok(report) => {
                    w.report = Some(report);
                    w.problem = None;
                }
                Err(problem) => {
                    w.problem = Some(problem);
                }
            }
        }
        self.apply();
    }

    pub fn weather_settings_view(
        &self,
        query: &str,
        results: Option<&[crate::settings::Place]>,
        err: Option<&str>,
    ) -> WeatherSettingsView {
        weather::settings_view(&self.settings.borrow(), &self.weather.borrow(), query, results, err, weather::now_secs())
    }

    pub fn hud_changed(&self, h: Hud) {
        if !self.settings.borrow().hud_enabled {
            return;
        }
        let dur = if h.is_named() { HUD_NAMED_MS } else { HUD_MS };
        *self.hud.borrow_mut() = Some(h);
        self.wake();
        self.hud_timer.start(TimerMode::SingleShot, dur, || {
            Island::with(|i| {
                *i.hud.borrow_mut() = None;
                i.apply();
            })
        });
        self.apply();
    }

    pub fn volume_updated(&self, res: Result<Volume, String>) {
        {
            let mut m = self.media.borrow_mut();
            match res {
                Ok(v) => {
                    m.volume = Some(v);
                    m.volume_err = false;
                }
                Err(_) => {
                    m.volume = None;
                    m.volume_err = true;
                }
            }
        }
        self.apply();
    }

    pub fn set_volume(&self, level: f32) {
        let clamped = volume::clamp_level(level);
        if let Some(v) = self.media.borrow_mut().volume.as_mut() {
            v.level = clamped;
            if clamped > 0.0 {
                v.muted = false;
            }
        }
        self.apply();
        volume::set_async(Some(clamped), None);
    }

    pub fn toggle_mute(&self) {
        let next_muted = {
            let mut m = self.media.borrow_mut();
            let next = m.volume.map(|v| !v.muted).unwrap_or(true);
            if let Some(v) = m.volume.as_mut() {
                v.muted = next;
            }
            next
        };
        self.apply();
        volume::set_async(None, Some(next_muted));
    }

    /// The poller's word: what plays now, and what its cover looks like.
    pub fn media_changed(&self, now: Option<NowPlaying>, cover: CoverUpdate) {
        {
            let mut m = self.media.borrow_mut();
            m.loaded = true;
            if m.now.as_ref().map(|n| &n.track_key) != now.as_ref().map(|n| &n.track_key) {
                m.error.clear();
            }
            match cover {
                CoverUpdate::Keep => {}
                CoverUpdate::None => (m.cover, m.song) = (None, None),
                CoverUpdate::Set(c) => {
                    m.cover = Some(Image::from_rgba8(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(&c.rgba, c.width, c.height)));
                    m.song = Some(c.song);
                }
            }
            m.now = now;
        }
        self.sync_lyrics();
        settings_window::media_changed();
        self.apply();
    }

    pub fn toggle_lyrics(&self) {
        self.lyrics_open.set(!self.lyrics_open.get());
        self.apply();
    }

    /// Fetch lyrics when enabled and a new track is playing, or clear them when off/idle.
    fn sync_lyrics(&self) {
        let (enabled, lang, now_info) = {
            let s = self.settings.borrow();
            let m = self.media.borrow();
            (
                s.lyrics_enabled,
                s.language,
                m.now.as_ref().map(|n| (n.track_key.clone(), n.title.clone(), n.artist.clone(), n.album.clone(), n.duration_ms)),
            )
        };
        if !enabled || now_info.is_none() {
            let mut m = self.media.borrow_mut();
            if m.lyrics != LyricsState::Idle || !m.lyrics_track.is_empty() {
                m.lyrics = LyricsState::Idle;
                m.lyrics_track.clear();
                m.lyrics_gen = m.lyrics_gen.wrapping_add(1);
            }
            return;
        }
        let Some((track_key, title, artist, album, duration_ms)) = now_info else { return };
        let gen = {
            let mut m = self.media.borrow_mut();
            if m.lyrics_track == track_key {
                return;
            }
            m.lyrics_track = track_key.clone();
            m.lyrics_gen = m.lyrics_gen.wrapping_add(1);
            m.lyrics = LyricsState::Loading;
            m.lyrics_gen
        };
        lyrics::fetch_async(self.db.clone(), track_key, title, artist, album, duration_ms, lang, gen);
    }

    /// Receives an async lyrics fetch result, dropping stale replies from an older track.
    pub fn lyrics_loaded(&self, track_key: String, gen: u64, res: Result<Lyrics, String>) {
        {
            let mut m = self.media.borrow_mut();
            if m.lyrics_gen != gen || m.lyrics_track != track_key {
                return;
            }
            m.lyrics = match res {
                Ok(l) => LyricsState::Loaded(l),
                Err(e) => LyricsState::Error(e),
            };
        }
        settings_window::media_changed();
        self.apply();
    }

    /// The player turned a command down (or there was no player): say so under the controls.
    pub fn media_error(&self, message: String) {
        self.media.borrow_mut().error = message;
        self.apply();
    }

    /// Play/pause, next or previous. Play/pause shows at once; the next poll confirms it.
    pub fn music_control(&self, action: &str) {
        let action = match action {
            "toggle" => Action::Toggle,
            "next" => Action::Next,
            "previous" => Action::Previous,
            _ => return,
        };
        {
            let mut m = self.media.borrow_mut();
            m.error.clear();
            if let (Action::Toggle, Some(n)) = (action, m.now.as_mut()) {
                let at = media::now_ms();
                (n.position_ms, n.position_at, n.playing) = (live_position(n, at), at, !n.playing);
            }
        }
        media::control(action, self.settings.borrow().language);
        self.apply();
    }

    pub fn pick_tab(&self, id: i32) {
        self.tab.set(id);
        self.notify.borrow_mut().unfocus();
        self.apply();
    }

    fn lyrics_box_open(&self) -> bool {
        let s = self.settings.borrow();
        s.lyrics_enabled && self.lyrics_open.get() && self.tab.get() == 0 && self.media.borrow().now.is_some()
    }

    /// The pill as it is now (for the preview in Settings, in `mode`): its style, the Music view
    /// and the rail.
    pub fn stage(&self, mode: IslandMode) -> Stage {
        self.stage_with(mode, false)
    }

    fn stage_with(&self, mode: IslandMode, hovered: bool) -> Stage {
        let lyrics_open = self.lyrics_box_open();
        let calendar_open = self.tab.get() == TAB_CALENDAR || self.tab.get() == TAB_TRANSLATE;
        let s = self.settings.borrow();
        let m = self.media.borrow();
        let hud = self.hud.borrow();
        let toast = self.toast.borrow();
        let w = self.weather.borrow();
        let c = self.claude.borrow();
        let n = self.notify.borrow();
        let k = self.k();
        let toast_view = match toast.as_ref() {
            Some(ts) => ToastView { active: true, icon: ts.icon.into(), text: ts.text.as_str().into() },
            None => ToastView::default(),
        };
        let pop_out = toast.is_some() || c.has_pending_request() || n.current.is_some();
        Stage {
            style: pill_style(&s, mode, k, &m, lyrics_open, hud.is_some(), calendar_open, pop_out, hovered),
            music: music::view(&s, &m, media::now_ms(), lyrics_open, k),
            hud: hud::view(s.language, hud.as_ref()),
            toast: toast_view,
            calendar: self.calendar.borrow().view(s.language),
            timer: self.timer.borrow().view(s.language, tasks::now_ms()),
            weather: weather::view(&s, &w, weather::now_secs()),
            weather_badge: weather::badge(&s, &w),
            clipboard: clipboard::view(&s, &self.clipboard.borrow(), clipboard::now_secs()),
            claude: claude::view(s.language, &c, claude::now_secs()),
            notify_pill: notify::pill_view(&s, &n),
            notify: notify::view(&s, &n),
            shelf: shelf::view(&s, &self.shelf.borrow()),
            drop_view: shelf::drop_view(&s, self.shelf.borrow().drop_zone),
            convert: convert::view(&s, &self.convert.borrow()),
            translate: translate::view(s.language, &self.translate.borrow()),
            tabs: music::tabs(s.language),
            settings_label: t(s.language, "island.settings").into(),
        }
    }

    /// What Settings > Music shows as "Detected".
    pub fn detected(&self) -> (String, String) {
        music::detected(self.settings.borrow().language, &self.media.borrow())
    }

    /// While playing with synced lyrics, advance at 120 ms for karaoke; otherwise 500 ms while expanded.
    fn sync_progress(&self) {
        let s = self.settings.borrow();
        let m = self.media.borrow();
        let playing = m.now.as_ref().is_some_and(|n| n.playing);
        let want_ms = if playing && m.has_synced_lyrics(&s) {
            LYRICS_TICK.as_millis() as u64
        } else if playing && self.mode.get() == IslandMode::Expanded {
            PROGRESS_TICK.as_millis() as u64
        } else {
            0
        };
        drop(m);
        drop(s);
        if want_ms == 0 {
            self.progress_timer.stop();
            self.progress_ms.set(0);
        } else if !self.progress_timer.running() || self.progress_ms.get() != want_ms {
            self.progress_ms.set(want_ms);
            self.progress_timer.start(TimerMode::Repeated, Duration::from_millis(want_ms), || Island::with(|i| i.apply()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pill_survives_the_atomic() {
        let s = Size { width: 460.0, height: 266.0 };
        assert_eq!(unpack(pack(s)), s);
        assert_eq!(unpack(0), Size { width: 0.0, height: 0.0 });
    }

    #[test]
    fn eyes_look_toward_the_cursor_and_ease_off_when_near() {
        assert_eq!(look_offset(0.0, 0.0), (0.0, 0.0));
        // Far to the right: full glance, no vertical part.
        let (x, y) = look_offset(500.0, 0.0);
        assert!((x - 4.0).abs() < 1e-9 && y == 0.0);
        // Straight up from far away: full vertical glance, upwards.
        let (x, y) = look_offset(0.0, -400.0);
        assert!(x == 0.0 && (y + 2.6).abs() < 1e-9);
        // 100 px away is half strength.
        let (x, _) = look_offset(100.0, 0.0);
        assert!((x - 2.0).abs() < 1e-9);
    }

    fn style(s: &Settings, mode: IslandMode, k: f64) -> PillStyle {
        pill_style(s, mode, k, &MediaState::default(), false, false, false, false, false)
    }

    #[test]
    fn hover_reaches_style_without_changing_hit_area() {
        let s = Settings::default();
        let rest = pill_style(&s, IslandMode::Compact, 1.0, &MediaState::default(), false, false, false, false, false);
        let hovered = pill_style(&s, IslandMode::Compact, 1.0, &MediaState::default(), false, false, false, false, true);
        assert!(!rest.hovered && hovered.hovered);
        assert_eq!((rest.width, rest.height), (hovered.width, hovered.height));
        assert_eq!(hovered.anim, ANIM.as_millis() as i64);
    }

    #[test]
    fn glass_and_theme_reach_the_style() {
        let s = Settings { glass: true, glass_tint: 0.6, theme: Theme::Light, ..Settings::default() };
        let st = style(&s, IslandMode::Compact, 1.0);
        assert!(st.glass && st.light_theme);
        assert_eq!(st.glass_tint, 0.6);
        assert!(!style(&Settings::default(), IslandMode::Compact, 1.0).glass);
    }

    #[test]
    fn the_style_follows_the_settings() {
        let s = Settings { notch_style: NotchStyle::Floating, auto_hide: true, opacity: 0.5, animations: false, radius: 30.0, ..Settings::default() };
        let rest = style(&s, IslandMode::Compact, 1.0);
        assert!(rest.floating && rest.tab && rest.top == FLOAT_TOP as f32);
        assert_eq!((rest.width, rest.height, rest.radius, rest.opacity, rest.anim), (140.0, 8.0, 4.0, 0.5, 0));
        // Opened, the tab is a panel with the corner radius from the settings.
        let open = style(&s, IslandMode::Expanded, 1.0);
        assert!(!open.tab && open.expanded);
        assert_eq!((open.width, open.height, open.radius), (460.0, 266.0, 30.0));
        // The scale multiplies the sizes.
        assert_eq!(style(&Settings::default(), IslandMode::Compact, 1.5).width, 420.0);
    }

    #[test]
    fn the_panel_keeps_its_size_while_the_pill_resizes() {
        // Content is laid out at these, whatever the pill is doing, so it never squeezes.
        let s = Settings::default();
        for mode in [IslandMode::Compact, IslandMode::Expanded] {
            let st = style(&s, mode, 1.0);
            assert_eq!((st.head_width, st.panel_width, st.panel_height), (280.0, 460.0, 266.0));
        }
    }

    #[test]
    fn a_playing_song_takes_over_the_pill_and_its_colours() {
        let s = Settings::default();
        let mut m = MediaState::default();
        assert!(!pill_style(&s, IslandMode::Compact, 1.0, &m, false, false, false, false, false).playing);
        m.now = Some(NowPlaying {
            app: "Spotify".into(),
            title: "t".into(),
            artist: String::new(),
            album: String::new(),
            playing: true,
            can_play_pause: true,
            can_next: true,
            can_previous: true,
            position_ms: 0,
            duration_ms: 0,
            position_at: 0,
            track_key: "k".into(),
        });
        m.song = Some(palette::Song { tint: [200, 50, 50], pair: Some(([80, 20, 20], [20, 20, 80])) });
        let st = pill_style(&s, IslandMode::Compact, 1.0, &m, false, false, false, false, false);
        assert!(st.playing);
        // The lamp's light is the song's, lifted: (236, 121, 121).
        assert_eq!(st.light, Color::from_rgb_u8(236, 121, 121));
        // Not following: the preset's light, though the song still plays.
        let own = pill_style(&Settings { color_follow_music: false, ..s.clone() }, IslandMode::Compact, 1.0, &m, false, false, false, false, false);
        assert!(own.playing && own.light != st.light);
        // The feature off: nothing plays as far as the pill is concerned.
        assert!(!pill_style(&Settings { music_enabled: false, ..s.clone() }, IslandMode::Compact, 1.0, &m, false, false, false, false, false).playing);
        // Open lyrics widens only the expanded panel.
        let wide = pill_style(&s, IslandMode::Expanded, 1.0, &m, true, false, false, false, false);
        assert_eq!((wide.width, wide.panel_width), (740.0, 740.0));
        // Calendar tab uses the larger 620x416 panel size.
        let cal = pill_style(&s, IslandMode::Expanded, 1.0, &m, false, false, true, false, false);
        assert_eq!((cal.width, cal.height, cal.panel_width, cal.panel_height), (620.0, 416.0, 620.0, 416.0));
        // A HUD or toast pops an auto-hidden resting pill back out.
        let hidden = Settings { auto_hide: true, ..s };
        assert!(pill_style(&hidden, IslandMode::Compact, 1.0, &m, false, false, false, false, false).tab);
        assert!(!pill_style(&hidden, IslandMode::Compact, 1.0, &m, false, true, false, false, false).tab);
        assert!(!pill_style(&hidden, IslandMode::Compact, 1.0, &m, false, false, false, true, false).tab);
    }
}
