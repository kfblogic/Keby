//! Calendar tasks and Pomodoro / countdown timer.
//!
//! Tasks are stored in the shared SQLite `tasks` table (`db.rs` v5-v6: `id`, `date`, `title`,
//! `done`, `time`, `reminded`). Timed tasks remind once on their own day with a system sound,
//! a toast, and opening the island to Calendar. The Pomodoro / countdown timer lives in memory
//! and takes compact-pill priority over music while running.

use std::{
    collections::BTreeMap,
    sync::OnceLock,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use rusqlite::params;
use slint::{ModelRc, VecModel};
use windows::Win32::{
    System::Diagnostics::Debug::MessageBeep,
    UI::WindowsAndMessaging::{SetForegroundWindow, MB_ICONASTERISK},
};

use crate::{
    clock::{self, Now},
    db::Db,
    island::Island,
    settings::Language,
    strings::{t, tv},
    win, CalendarDay, CalendarView, TaskItem, TimerView,
};

pub const TAB_CALENDAR: i32 = 3;
pub const TAB_TIMER: i32 = 6;

pub const MAX_TITLE: usize = 200;
pub const FOCUS_MIN: u32 = 25;
pub const BREAK_MIN: u32 = 5;
pub const MAX_MIN: u32 = 600;

/// How long a timer completion or task reminder keeps the island open (unless hovered).
pub const TIMER_DONE_PEEK_MS: u64 = 5_000;
pub const REMINDER_PEEK_MS: u64 = 12_000;
pub const TOAST_MS: u64 = 2_400;

const HOURS: [&str; 24] = [
    "00", "01", "02", "03", "04", "05", "06", "07", "08", "09", "10", "11",
    "12", "13", "14", "15", "16", "17", "18", "19", "20", "21", "22", "23",
];

const MINUTES: [&str; 60] = [
    "00", "01", "02", "03", "04", "05", "06", "07", "08", "09",
    "10", "11", "12", "13", "14", "15", "16", "17", "18", "19",
    "20", "21", "22", "23", "24", "25", "26", "27", "28", "29",
    "30", "31", "32", "33", "34", "35", "36", "37", "38", "39",
    "40", "41", "42", "43", "44", "45", "46", "47", "48", "49",
    "50", "51", "52", "53", "54", "55", "56", "57", "58", "59",
];

const MONTHS_FULL_EN: [&str; 12] = [
    "January", "February", "March", "April", "May", "June",
    "July", "August", "September", "October", "November", "December",
];
const MONTHS_FULL_ID: [&str; 12] = [
    "Januari", "Februari", "Maret", "April", "Mei", "Juni",
    "Juli", "Agustus", "September", "Oktober", "November", "Desember",
];

const WEEKDAYS_LONG_EN: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const WEEKDAYS_LONG_ID: [&str; 7] = ["Minggu", "Senin", "Selasa", "Rabu", "Kamis", "Jumat", "Sabtu"];

const MONTHS_SHORT_EN: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sept", "Oct", "Nov", "Dec"];
const MONTHS_SHORT_ID: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des"];

const WEEKDAYS_NARROW_EN: [&str; 7] = ["S", "M", "T", "W", "T", "F", "S"];
const WEEKDAYS_NARROW_ID: [&str; 7] = ["M", "S", "S", "R", "K", "J", "S"];

/// Messages dispatched back to the UI thread via `slint::invoke_from_event_loop`.
#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TasksMsg {
    ReminderDue { toast: String, peek_ms: u64 },
    TimerDone { toast: String, peek_ms: u64 },
}

#[allow(dead_code)]
pub fn post_ui(msg: TasksMsg) {
    let _ = slint::invoke_from_event_loop(move || {
        Island::with(|island| island.handle_tasks_msg(msg));
    });
}

// ---------- Task CRUD ----------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    pub id: i64,
    /// Local calendar day, `YYYY-MM-DD`.
    pub date: String,
    pub title: String,
    pub done: bool,
    /// Local reminder time, `HH:MM`.
    pub time: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskError {
    InvalidDate(String),
    InvalidTime(String),
    EmptyTitle,
    NotFound,
    Db(String),
}

impl TaskError {
    pub fn message(&self, lang: Language) -> String {
        match self {
            TaskError::InvalidDate(_) | TaskError::InvalidTime(_) => t(lang, "cal.errInvalid").into(),
            TaskError::EmptyTitle => t(lang, "cal.errEmpty").into(),
            TaskError::NotFound => t(lang, "cal.errNotFound").into(),
            TaskError::Db(e) => e.clone(),
        }
    }
}

impl From<rusqlite::Error> for TaskError {
    fn from(e: rusqlite::Error) -> Self {
        TaskError::Db(e.to_string())
    }
}

fn to_task(r: &rusqlite::Row) -> rusqlite::Result<Task> {
    Ok(Task {
        id: r.get(0)?,
        date: r.get(1)?,
        title: r.get(2)?,
        done: r.get(3)?,
        time: r.get(4)?,
    })
}

pub fn check_time(t: &str) -> Result<(), TaskError> {
    let num = |s: &str| (s.len() == 2 && s.bytes().all(|c| c.is_ascii_digit())).then(|| s.parse::<u32>().ok()).flatten();
    let ok = t.split_once(':').is_some_and(|(h, m)| num(h).is_some_and(|h| h < 24) && num(m).is_some_and(|m| m < 60));
    if ok { Ok(()) } else { Err(TaskError::InvalidTime(t.to_string())) }
}

pub fn check_date(d: &str) -> Result<(), TaskError> {
    let b = d.as_bytes();
    let num = |r: std::ops::Range<usize>| d.get(r).and_then(|s| s.bytes().all(|c| c.is_ascii_digit()).then(|| s.parse::<u32>().ok()).flatten());
    let ok = b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && num(0..4).is_some()
        && num(5..7).is_some_and(|m| (1..=12).contains(&m))
        && num(8..10).is_some_and(|day| (1..=31).contains(&day));
    if ok { Ok(()) } else { Err(TaskError::InvalidDate(d.to_string())) }
}

pub fn list(db: &Db, from: &str, to: &str) -> Result<Vec<Task>, TaskError> {
    check_date(from)?;
    check_date(to)?;
    let conn = db.conn();
    let mut stmt = conn.prepare(
        "SELECT id, date, title, done, time FROM tasks WHERE date BETWEEN ?1 AND ?2 ORDER BY date, time IS NULL, time, id",
    )?;
    let rows = stmt.query_map(params![from, to], to_task)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Unfinished tasks of `date` whose time has come, marked so they only come back once.
/// Other days are left out: after a week away, old reminders shouldn't all fire at startup.
pub fn take_due(db: &Db, date: &str, time: &str) -> Result<Vec<Task>, TaskError> {
    check_date(date)?;
    check_time(time)?;
    let conn = db.conn();
    let mut stmt = conn.prepare(
        "UPDATE tasks SET reminded = 1 WHERE date = ?1 AND time <= ?2 AND done = 0 AND reminded = 0
         RETURNING id, date, title, done, time",
    )?;
    let rows = stmt.query_map(params![date, time], to_task)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn add(db: &Db, date: &str, title: &str, time: Option<&str>) -> Result<(), TaskError> {
    check_date(date)?;
    if let Some(t) = time {
        check_time(t)?;
    }
    let title: String = title.trim().chars().take(MAX_TITLE).collect();
    if title.is_empty() {
        return Err(TaskError::EmptyTitle);
    }
    db.conn().execute("INSERT INTO tasks (date, title, time) VALUES (?1, ?2, ?3)", params![date, title, time])?;
    Ok(())
}

pub fn set_done(db: &Db, id: i64, done: bool) -> Result<(), TaskError> {
    let rows = db.conn().execute("UPDATE tasks SET done = ?2 WHERE id = ?1", params![id, done])?;
    if rows == 0 { Err(TaskError::NotFound) } else { Ok(()) }
}

pub fn delete(db: &Db, id: i64) -> Result<(), TaskError> {
    let rows = db.conn().execute("DELETE FROM tasks WHERE id = ?1", [id])?;
    if rows == 0 { Err(TaskError::NotFound) } else { Ok(()) }
}

// ---------- Calendar & Date Math ----------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GridCell {
    pub date: String,
    pub day: u32,
    pub in_month: bool,
}

pub fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => if is_leap_year(year) { 29 } else { 28 },
        _ => 30,
    }
}

/// Tomohiko Sakamoto's algorithm: 0 = Sunday .. 6 = Saturday.
pub fn weekday_of(year: i32, month: u32, day: u32) -> u32 {
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if month < 3 { year - 1 } else { year };
    let w = (y + y / 4 - y / 100 + y / 400 + T[(month.clamp(1, 12) - 1) as usize] + day as i32).rem_euclid(7);
    w as u32
}

pub fn iso_date(year: i32, month: u32, day: u32) -> String {
    format!("{year:04}-{month:02}-{day:02}")
}

pub fn hhmm(hour: u16, minute: u16) -> String {
    format!("{hour:02}:{minute:02}")
}

pub fn parse_iso(s: &str) -> Option<(i32, u32, u32)> {
    let (y, rest) = s.split_once('-')?;
    let (m, d) = rest.split_once('-')?;
    if y.len() != 4 || m.len() != 2 || d.len() != 2 {
        return None;
    }
    let (year, month, day) = (y.parse().ok()?, m.parse().ok()?, d.parse().ok()?);
    if !(1..=12).contains(&month) || day < 1 || day > days_in_month(year, month) {
        return None;
    }
    Some((year, month, day))
}

pub fn shift_month(year: i32, month: u32, delta: i32) -> (i32, u32) {
    let total = year * 12 + (month as i32 - 1) + delta;
    let y = total.div_euclid(12);
    let m = total.rem_euclid(12) as u32 + 1;
    (y, m)
}

pub fn add_days(mut year: i32, mut month: u32, day: u32, mut delta: i32) -> (i32, u32, u32) {
    let mut d = day as i32 + delta;
    while d < 1 {
        (year, month) = shift_month(year, month, -1);
        d += days_in_month(year, month) as i32;
    }
    while d > days_in_month(year, month) as i32 {
        d -= days_in_month(year, month) as i32;
        (year, month) = shift_month(year, month, 1);
    }
    let _ = &mut delta;
    (year, month, d as u32)
}

/// Six Sunday-first weeks containing `(year, month)` (`month` is 1..=12).
pub fn month_grid(year: i32, month: u32) -> Vec<GridCell> {
    let first_wd = weekday_of(year, month, 1) as i32;
    (0..42)
        .map(|i| {
            let (y, m, d) = add_days(year, month, 1, i - first_wd);
            GridCell {
                date: iso_date(y, m, d),
                day: d,
                in_month: y == year && m == month,
            }
        })
        .collect()
}

pub fn month_heading(lang: Language, year: i32, month: u32) -> String {
    let names = if lang == Language::En { &MONTHS_FULL_EN } else { &MONTHS_FULL_ID };
    format!("{} {year}", names[(month.clamp(1, 12) - 1) as usize])
}

pub fn day_heading(lang: Language, year: i32, month: u32, day: u32) -> String {
    let wd = weekday_of(year, month, day) as usize;
    let (weekdays, months) = if lang == Language::En {
        (&WEEKDAYS_LONG_EN, &MONTHS_SHORT_EN)
    } else {
        (&WEEKDAYS_LONG_ID, &MONTHS_SHORT_ID)
    };
    format!("{}, {} {}", weekdays[wd % 7], day, months[(month.clamp(1, 12) - 1) as usize])
}

pub fn weekday_initials(lang: Language) -> [&'static str; 7] {
    if lang == Language::En { WEEKDAYS_NARROW_EN } else { WEEKDAYS_NARROW_ID }
}

/// Group tasks by date: `(total_count, open_count)`.
pub fn group_by_date(tasks: &[Task]) -> BTreeMap<&str, (usize, usize)> {
    let mut map: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for task in tasks {
        let entry = map.entry(task.date.as_str()).or_insert((0, 0));
        entry.0 += 1;
        if !task.done {
            entry.1 += 1;
        }
    }
    map
}

/// Picking the hour first starts at `:00`; picking the minute first starts at `fallback_hour`.
pub fn with_hour(value: &str, hour: &str) -> String {
    let m = value.get(3..5).filter(|s| s.len() == 2).unwrap_or("00");
    format!("{hour}:{m}")
}

pub fn with_minute(value: &str, minute: &str, fallback_hour: u16) -> String {
    let h = value.get(0..2).filter(|s| s.len() == 2);
    match h {
        Some(h) => format!("{h}:{minute}"),
        None => format!("{:02}:{minute}", fallback_hour % 24),
    }
}

pub fn hour_part(value: &str) -> &str {
    value.get(0..2).unwrap_or("")
}

pub fn minute_part(value: &str) -> &str {
    value.get(3..5).unwrap_or("")
}

// ---------- Win32 Alert Sound & Window Focus ----------

pub fn play_alert_sound() {
    unsafe {
        let _ = MessageBeep(MB_ICONASTERISK);
    }
}

/// Bring the island window to the foreground when the user clicks an inline text field (its
/// `WS_EX_NOACTIVATE` style keeps normal button clicks from stealing focus).
pub fn focus_window(window: &slint::Window) {
    if let Some(hwnd) = win::hwnd_of(window) {
        unsafe {
            let _ = SetForegroundWindow(hwnd);
        }
    }
}

// ---------- Calendar State ----------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReminderAlert {
    pub toast: String,
    pub peek_ms: u64,
}

pub struct CalendarState {
    today: String,
    selected: String,
    cursor_year: i32,
    cursor_month: u32,
    tasks: Vec<Task>,
    error: String,
    time: String,
    picking_time: bool,
    clear_seq: i32,
    last_reminder_key: String,
}

impl CalendarState {
    pub fn new(now: Now) -> Self {
        let today = iso_date(now.year as i32, now.month as u32, now.day as u32);
        Self {
            today: today.clone(),
            selected: today,
            cursor_year: now.year as i32,
            cursor_month: now.month as u32,
            tasks: Vec::new(),
            error: String::new(),
            time: String::new(),
            picking_time: false,
            clear_seq: 0,
            last_reminder_key: String::new(),
        }
    }

    pub fn load(&mut self, db: Option<&Db>, lang: Language) {
        let Some(db) = db else {
            self.tasks.clear();
            return;
        };
        let grid = month_grid(self.cursor_year, self.cursor_month);
        let (from, to) = (&grid[0].date, &grid[41].date);
        match list(db, from, to) {
            Ok(tasks) => {
                self.tasks = tasks;
                self.error.clear();
            }
            Err(e) => self.error = e.message(lang),
        }
    }

    /// Keep `today` current when midnight passes, and check for due task reminders once per minute.
    pub fn tick(&mut self, db: Option<&Db>, lang: Language, now: Now) -> Option<ReminderAlert> {
        let today = iso_date(now.year as i32, now.month as u32, now.day as u32);
        if self.today != today {
            self.today = today.clone();
            self.selected = today.clone();
            self.cursor_year = now.year as i32;
            self.cursor_month = now.month as u32;
            self.time.clear();
            self.picking_time = false;
            self.load(db, lang);
        }
        let time_now = hhmm(now.hour, now.minute);
        let key = format!("{today} {time_now}");
        if self.last_reminder_key == key {
            return None;
        }
        self.last_reminder_key = key;
        let db = db?;
        match take_due(db, &today, &time_now) {
            Ok(due) if !due.is_empty() => {
                self.selected = today;
                self.cursor_year = now.year as i32;
                self.cursor_month = now.month as u32;
                self.load(Some(db), lang);
                let toast = if due.len() == 1 {
                    tv(lang, "toast.taskDue", &[("title", &due[0].title)])
                } else {
                    tv(lang, "toast.tasksDue", &[("n", &due.len().to_string())])
                };
                Some(ReminderAlert { toast, peek_ms: REMINDER_PEEK_MS })
            }
            Ok(_) => None,
            Err(e) => {
                log::warn!("task reminder check failed: {}", e.message(lang));
                None
            }
        }
    }

    pub fn shift_month(&mut self, db: Option<&Db>, lang: Language, delta: i32) {
        (self.cursor_year, self.cursor_month) = shift_month(self.cursor_year, self.cursor_month, delta);
        self.load(db, lang);
    }

    pub fn pick_day(&mut self, db: Option<&Db>, lang: Language, date: &str) {
        let Some((y, m, _)) = parse_iso(date) else { return };
        self.selected = date.to_string();
        if y != self.cursor_year || m != self.cursor_month {
            self.cursor_year = y;
            self.cursor_month = m;
            self.load(db, lang);
        }
    }

    pub fn add_task(&mut self, db: Option<&Db>, lang: Language, title: &str) {
        if title.trim().is_empty() {
            return;
        }
        let Some(db) = db else {
            self.error = t(lang, "cal.errNotFound").into();
            return;
        };
        let time = (!self.time.is_empty()).then_some(self.time.as_str());
        match add(db, &self.selected, title, time) {
            Ok(()) => {
                self.time.clear();
                self.picking_time = false;
                self.clear_seq = self.clear_seq.wrapping_add(1);
                self.error.clear();
                self.load(Some(db), lang);
            }
            Err(e) => self.error = e.message(lang),
        }
    }

    pub fn toggle_done(&mut self, db: Option<&Db>, lang: Language, id: i64, done: bool) {
        for task in &mut self.tasks {
            if task.id == id {
                task.done = done;
            }
        }
        let Some(db) = db else { return };
        if let Err(e) = set_done(db, id, done) {
            self.error = e.message(lang);
            self.load(Some(db), lang);
        } else {
            self.error.clear();
        }
    }

    pub fn delete_task(&mut self, db: Option<&Db>, lang: Language, id: i64) {
        let Some(db) = db else { return };
        match delete(db, id) {
            Ok(()) => {
                self.error.clear();
                self.load(Some(db), lang);
            }
            Err(e) => self.error = e.message(lang),
        }
    }

    pub fn toggle_time_picker(&mut self) {
        self.picking_time = !self.picking_time;
    }

    pub fn close_time_picker(&mut self) {
        self.picking_time = false;
    }

    pub fn pick_hour(&mut self, hour: &str) {
        self.time = with_hour(&self.time, hour);
    }

    pub fn pick_minute(&mut self, minute: &str, now_hour: u16) {
        self.time = with_minute(&self.time, minute, now_hour);
    }

    pub fn clear_time(&mut self) {
        self.time.clear();
        self.picking_time = false;
    }

    pub fn view(&self, lang: Language) -> CalendarView {
        let grid = month_grid(self.cursor_year, self.cursor_month);
        let counts = group_by_date(&self.tasks);
        let days: Vec<CalendarDay> = grid
            .into_iter()
            .map(|c| {
                let (total, open) = counts.get(c.date.as_str()).copied().unwrap_or((0, 0));
                CalendarDay {
                    is_today: c.date == self.today,
                    is_selected: c.date == self.selected,
                    has_tasks: total > 0,
                    has_open: open > 0,
                    date: c.date.into(),
                    day: c.day as i32,
                    in_month: c.in_month,
                }
            })
            .collect();

        let day_tasks: Vec<TaskItem> = self
            .tasks
            .iter()
            .filter(|x| x.date == self.selected)
            .map(|x| TaskItem {
                id: x.id as i32,
                title: x.title.as_str().into(),
                done: x.done,
                time: x.time.as_deref().unwrap_or("").into(),
            })
            .collect();
        let total = day_tasks.len();
        let done_count = day_tasks.iter().filter(|x| x.done).count();
        let (sy, sm, sd) = parse_iso(&self.selected).unwrap_or((self.cursor_year, self.cursor_month, 1));
        let weekdays: Vec<slint::SharedString> = weekday_initials(lang).into_iter().map(Into::into).collect();
        let hours: Vec<slint::SharedString> = HOURS.into_iter().map(Into::into).collect();
        let minutes: Vec<slint::SharedString> = MINUTES.into_iter().map(Into::into).collect();

        CalendarView {
            month_heading: month_heading(lang, self.cursor_year, self.cursor_month).into(),
            day_heading: day_heading(lang, sy, sm, sd).into(),
            weekdays: ModelRc::new(VecModel::from(weekdays)),
            days: ModelRc::new(VecModel::from(days)),
            tasks: ModelRc::new(VecModel::from(day_tasks)),
            has_tasks: total > 0,
            progress: if total > 0 { format!("{done_count}/{total}").into() } else { "".into() },
            error: self.error.as_str().into(),
            time: self.time.as_str().into(),
            picking_time: self.picking_time,
            picked_hour: hour_part(&self.time).into(),
            picked_minute: minute_part(&self.time).into(),
            hours: ModelRc::new(VecModel::from(hours)),
            minutes: ModelRc::new(VecModel::from(minutes)),
            clear_seq: self.clear_seq,
            l_prev: t(lang, "cal.prev").into(),
            l_next: t(lang, "cal.next").into(),
            l_empty: t(lang, "cal.empty").into(),
            l_add: t(lang, "cal.add").into(),
            l_time: t(lang, "cal.time").into(),
            l_time_clear: t(lang, "cal.timeClear").into(),
            l_time_done: t(lang, "cal.timeDone").into(),
            l_hour: t(lang, "cal.hour").into(),
            l_minute: t(lang, "cal.minute").into(),
            l_delete: t(lang, "clip.delete").into(),
        }
    }
}

impl Default for CalendarState {
    fn default() -> Self {
        Self::new(clock::now())
    }
}

// ---------- Pomodoro / Countdown Timer ----------

/// Monotonic milliseconds since the first call (safe against wall-clock jumps).
pub fn now_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// Epoch milliseconds for toast / schedule helpers when needed.
#[allow(dead_code)]
pub fn wall_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Focus,
    Break,
    Custom,
}

impl Phase {
    pub fn key(self) -> &'static str {
        match self {
            Phase::Focus => "timer.focus",
            Phase::Break => "timer.break",
            Phase::Custom => "timer.custom",
        }
    }

    pub fn done_key(self) -> &'static str {
        match self {
            Phase::Focus => "timer.focusDone",
            Phase::Break => "timer.breakDone",
            Phase::Custom => "timer.customDone",
        }
    }
}

/// Running: `ends_at_ms` is `Some`. Paused: `ends_at_ms` is `None` and `left_ms` holds what remains.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimerRun {
    pub phase: Phase,
    pub total_ms: u64,
    pub ends_at_ms: Option<u64>,
    pub left_ms: u64,
}

pub fn start_run(phase: Phase, minutes: u32, now_ms: u64) -> TimerRun {
    let total_ms = minutes.clamp(1, MAX_MIN) as u64 * 60_000;
    TimerRun {
        phase,
        total_ms,
        ends_at_ms: Some(now_ms.saturating_add(total_ms)),
        left_ms: total_ms,
    }
}

pub fn left_ms(run: &TimerRun, now_ms: u64) -> u64 {
    match run.ends_at_ms {
        None => run.left_ms,
        Some(end) => end.saturating_sub(now_ms),
    }
}

pub fn pause_run(run: &TimerRun, now_ms: u64) -> TimerRun {
    TimerRun {
        phase: run.phase,
        total_ms: run.total_ms,
        ends_at_ms: None,
        left_ms: left_ms(run, now_ms),
    }
}

pub fn resume_run(run: &TimerRun, now_ms: u64) -> TimerRun {
    TimerRun {
        phase: run.phase,
        total_ms: run.total_ms,
        ends_at_ms: Some(now_ms.saturating_add(run.left_ms)),
        left_ms: run.left_ms,
    }
}

/// `"25:00"`, or `"1:05:00"` from an hour up. Rounds up so it never reads `0:00` before the end.
pub fn format_clock(ms: u64) -> String {
    let total = ms.div_ceil(1000);
    let h = total / 3600;
    let m = (total / 60) % 60;
    let s = total % 60;
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

pub fn parse_custom_minutes(input: &str) -> Option<u32> {
    let trimmed = input.trim();
    if trimmed.is_empty() || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mins: u32 = trimmed.parse().ok()?;
    (1..=MAX_MIN).contains(&mins).then_some(mins)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimerAlert {
    pub phase: Phase,
    pub toast: String,
    pub peek_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimerEngine {
    pub run: Option<TimerRun>,
    pub done: Option<Phase>,
    pub custom_minutes: String,
}

impl Default for TimerEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl TimerEngine {
    pub fn new() -> Self {
        Self {
            run: None,
            done: None,
            custom_minutes: "10".into(),
        }
    }

    /// True while counting down (not paused): takes compact pill priority over music.
    pub fn is_pill_active(&self) -> bool {
        self.run.as_ref().is_some_and(|r| r.ends_at_ms.is_some())
    }

    pub fn set_custom_minutes(&mut self, text: &str) {
        self.custom_minutes = text.chars().take(4).collect();
    }

    pub fn start(&mut self, phase: Phase, minutes: u32, now_ms: u64) {
        self.done = None;
        self.run = Some(start_run(phase, minutes, now_ms));
    }

    pub fn start_custom(&mut self, minutes_text: &str, now_ms: u64) -> bool {
        self.set_custom_minutes(minutes_text);
        if let Some(mins) = parse_custom_minutes(minutes_text) {
            self.start(Phase::Custom, mins, now_ms);
            true
        } else {
            false
        }
    }

    pub fn pause(&mut self, now_ms: u64) {
        if let Some(run) = self.run.take() {
            self.run = Some(pause_run(&run, now_ms));
        }
    }

    pub fn resume(&mut self, now_ms: u64) {
        if let Some(run) = self.run.take() {
            self.run = Some(resume_run(&run, now_ms));
        }
    }

    pub fn stop(&mut self) {
        self.run = None;
    }

    pub fn tick(&mut self, now_ms: u64, lang: Language) -> Option<TimerAlert> {
        let (phase, end) = match &self.run {
            Some(r) => (r.phase, r.ends_at_ms?),
            None => return None,
        };
        if now_ms < end {
            return None;
        }
        self.run = None;
        self.done = Some(phase);
        Some(TimerAlert {
            phase,
            toast: t(lang, phase.done_key()).into(),
            peek_ms: TIMER_DONE_PEEK_MS,
        })
    }

    pub fn view(&self, lang: Language, now_ms: u64) -> TimerView {
        let (running, paused, phase_label, countdown, progress) = match &self.run {
            Some(r) => {
                let rem = left_ms(r, now_ms);
                let frac = if r.total_ms > 0 { rem as f64 / r.total_ms as f64 } else { 0.0 };
                (
                    true,
                    r.ends_at_ms.is_none(),
                    t(lang, r.phase.key()),
                    format_clock(rem),
                    frac as f32,
                )
            }
            None => (false, false, "", String::new(), 0.0),
        };
        let done_message = if !running {
            self.done.map(|p| t(lang, p.done_key())).unwrap_or("")
        } else {
            ""
        };
        TimerView {
            running,
            paused,
            pill_active: self.is_pill_active(),
            phase_label: phase_label.into(),
            countdown: countdown.into(),
            progress,
            done_message: done_message.into(),
            highlight_break: self.done == Some(Phase::Focus),
            custom_valid: parse_custom_minutes(&self.custom_minutes).is_some(),
            l_focus_preset: tv(lang, "timer.preset", &[("label", t(lang, "timer.focus")), ("n", &FOCUS_MIN.to_string())]).into(),
            l_break_preset: tv(lang, "timer.preset", &[("label", t(lang, "timer.break")), ("n", &BREAK_MIN.to_string())]).into(),
            l_minutes: t(lang, "timer.minutes").into(),
            l_start: t(lang, "timer.start").into(),
            l_pause: t(lang, "timer.pause").into(),
            l_resume: t(lang, "timer.resume").into(),
            l_stop: t(lang, "timer.stop").into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Language::{En, Id};
    use slint::Model;

    // ---- Task DB CRUD & reminders ----

    #[test]
    fn dates_are_validated() {
        assert!(check_date("2026-11-02").is_ok());
        for bad in ["2026-13-01", "2026-00-10", "2026-11-32", "2026-1-02", "20261102", "abcd-ef-gh", "2026-11-0é", ""] {
            assert!(check_date(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn times_are_validated() {
        for ok in ["00:00", "09:30", "23:59"] {
            assert!(check_time(ok).is_ok(), "{ok}");
        }
        for bad in ["24:00", "12:60", "9:30", "0930", "ab:cd", ""] {
            assert!(check_time(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn add_list_tick_delete() {
        let db = crate::db::memory();
        add(&db, "2026-11-02", "  Bayar listrik ", None).unwrap();
        add(&db, "2026-11-30", "Laporan", None).unwrap();
        add(&db, "2026-12-01", "Bulan depan", None).unwrap();
        assert_eq!(add(&db, "2026-11-02", "   ", None), Err(TaskError::EmptyTitle));

        let month = list(&db, "2026-11-01", "2026-11-30").unwrap();
        assert_eq!(month.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["Bayar listrik", "Laporan"]);
        assert!(!month[0].done);

        let id = month[0].id;
        set_done(&db, id, true).unwrap();
        assert!(list(&db, "2026-11-02", "2026-11-02").unwrap()[0].done);

        delete(&db, id).unwrap();
        assert!(list(&db, "2026-11-02", "2026-11-02").unwrap().is_empty());
        assert_eq!(delete(&db, id), Err(TaskError::NotFound));
        assert_eq!(set_done(&db, id, false), Err(TaskError::NotFound));
    }

    #[test]
    fn reminders_fire_once_on_time_for_open_tasks_of_that_day() {
        let db = crate::db::memory();
        add(&db, "2026-11-05", "Pagi", Some("09:00")).unwrap();
        add(&db, "2026-11-05", "Sore", Some("17:00")).unwrap();
        add(&db, "2026-11-05", "Tanpa jam", None).unwrap();
        add(&db, "2026-11-04", "Kemarin", Some("09:00")).unwrap();
        add(&db, "2026-11-05", "Sudah selesai", Some("08:00")).unwrap();
        db.conn().execute("UPDATE tasks SET done = 1 WHERE title = 'Sudah selesai'", []).unwrap();

        assert!(take_due(&db, "2026-11-05", "08:59").unwrap().is_empty());
        let due = take_due(&db, "2026-11-05", "09:00").unwrap();
        assert_eq!(due.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["Pagi"]);
        assert_eq!(due[0].time.as_deref(), Some("09:00"));
        assert!(take_due(&db, "2026-11-05", "09:01").unwrap().is_empty()); // only once
        // Same-day catch-up: missed earlier while app was closed, still fires same day.
        let caught_up = take_due(&db, "2026-11-05", "23:00").unwrap();
        assert_eq!(caught_up.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["Sore"]);
    }

    #[test]
    fn timed_tasks_list_first_in_order() {
        let db = crate::db::memory();
        add(&db, "2026-11-05", "Tanpa jam", None).unwrap();
        add(&db, "2026-11-05", "Sore", Some("17:00")).unwrap();
        add(&db, "2026-11-05", "Pagi", Some("09:00")).unwrap();
        let day = list(&db, "2026-11-05", "2026-11-05").unwrap();
        assert_eq!(day.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["Pagi", "Sore", "Tanpa jam"]);
    }

    #[test]
    fn long_titles_are_cut() {
        let db = crate::db::memory();
        add(&db, "2026-11-02", &"é".repeat(MAX_TITLE + 50), None).unwrap();
        assert_eq!(list(&db, "2026-11-02", "2026-11-02").unwrap()[0].title.chars().count(), MAX_TITLE);
    }

    // ---- Calendar math & TimePicker helpers ----

    #[test]
    fn month_grid_starts_on_sunday_and_covers_six_weeks() {
        let nov = month_grid(2026, 11); // Nov 1 2026 is Sunday
        assert_eq!(nov.len(), 42);
        assert_eq!(nov[0].date, "2026-11-01");
        assert!(nov[0].in_month);
        assert_eq!(nov[41].date, "2026-12-12");
        assert!(!nov[41].in_month);

        let dec = month_grid(2026, 12); // Dec 1 2026 is Tuesday
        assert_eq!(dec[0].date, "2026-11-29");
        assert!(!dec[0].in_month);
    }

    #[test]
    fn month_grid_handles_leap_february_and_year_boundary() {
        let feb = month_grid(2028, 2);
        assert!(feb.iter().any(|c| c.date == "2028-02-29" && c.in_month));
        let jan = month_grid(2027, 1);
        assert_eq!(jan[0].date, "2026-12-27");
        assert_eq!(shift_month(2027, 1, -1), (2026, 12));
        assert_eq!(shift_month(2026, 12, 1), (2027, 1));
    }

    #[test]
    fn time_picker_keeps_other_half_or_fills_default() {
        assert_eq!(with_hour("09:30", "14"), "14:30");
        assert_eq!(with_minute("09:30", "05", 7), "09:05");
        assert_eq!(with_hour("", "14"), "14:00");
        assert_eq!(with_minute("", "05", 7), "07:05");
    }

    #[test]
    fn date_grouping_and_calendar_state_workflow() {
        let db = crate::db::memory();
        let now = Now { year: 2026, month: 11, day: 5, weekday: 4, hour: 9, minute: 0 };
        let mut cal = CalendarState::new(now);
        cal.load(Some(&db), En);

        cal.pick_hour("09");
        cal.pick_minute("00", 8);
        cal.add_task(Some(&db), En, "Standup");
        cal.add_task(Some(&db), En, "Review PR");
        let view = cal.view(En);
        assert_eq!(view.clear_seq, 2);
        assert_eq!(view.tasks.row_count(), 2);
        assert_eq!(view.progress, "0/2");

        // Toggle first task done and check grid dot & progress.
        let id = view.tasks.row_data(0).unwrap().id as i64;
        cal.toggle_done(Some(&db), En, id, true);
        let view = cal.view(Id);
        assert_eq!(view.progress, "1/2");
        assert_eq!(view.month_heading, "November 2026");

        // Reminder check triggers for the remaining open timed task if any, and jumps to today.
        cal.pick_day(Some(&db), En, "2026-11-10");
        cal.pick_hour("09");
        cal.add_task(Some(&db), En, "Call");
        // Task on 2026-11-10 doesn't fire on 2026-11-05; add one due today:
        cal.pick_day(Some(&db), En, "2026-11-05");
        cal.pick_hour("08");
        cal.add_task(Some(&db), En, "Morning meds");
        cal.pick_day(Some(&db), En, "2026-11-10");
        let alert = cal.tick(Some(&db), En, now).unwrap();
        assert_eq!(alert.toast, "Reminder: Morning meds");
        assert_eq!(alert.peek_ms, REMINDER_PEEK_MS);
        // Selected day jumped back to today.
        assert_eq!(cal.selected, "2026-11-05");
        // Same minute does not fire again.
        assert!(cal.tick(Some(&db), En, now).is_none());

        // Delete removes the task and clears progress.
        let today_tasks = cal.view(En).tasks;
        let meds_id = today_tasks.iter().find(|t| t.title == "Morning meds").unwrap().id as i64;
        cal.delete_task(Some(&db), En, meds_id);
        assert!(cal.view(En).tasks.iter().all(|t| t.id != meds_id as i32));

        // Midnight rollover moves selection to the new day and clears any pending time draft.
        cal.pick_hour("14");
        cal.toggle_time_picker();
        let tomorrow = Now { year: 2026, month: 11, day: 6, weekday: 5, hour: 0, minute: 0 };
        assert!(cal.tick(Some(&db), En, tomorrow).is_none());
        let rolled = cal.view(En);
        assert_eq!(rolled.day_heading, "Friday, 6 Nov");
        assert!(!rolled.picking_time);
        assert_eq!(rolled.time, "");
    }

    // ---- Timer state machine ----

    #[test]
    fn timer_formats_minutes_and_hours_rounding_up() {
        assert_eq!(format_clock(25 * 60_000), "25:00");
        assert_eq!(format_clock(1), "0:01");
        assert_eq!(format_clock(0), "0:00");
        assert_eq!(format_clock(65 * 60_000), "1:05:00");
    }

    #[test]
    fn timer_counts_down_pauses_resumes_and_completes() {
        let mut t = TimerEngine::new();
        assert!(!t.is_pill_active());

        t.start(Phase::Focus, FOCUS_MIN, 1_000);
        assert!(t.is_pill_active());
        assert_eq!(t.view(En, 1_000).countdown, "25:00");
        assert_eq!(t.view(En, 61_000).countdown, "24:00");

        // Pausing holds time left and releases compact pill priority.
        t.pause(61_000);
        assert!(!t.is_pill_active());
        let paused_view = t.view(En, 999_999);
        assert!(paused_view.running && paused_view.paused);
        assert_eq!(paused_view.countdown, "24:00");

        // Resuming restores active countdown from saved remaining time.
        t.resume(100_000);
        assert!(t.is_pill_active());
        assert_eq!(t.view(En, 100_000).countdown, "24:00");

        // Finishing emits alert and highlights Break next.
        assert!(t.tick(100_000 + 23 * 60_000, En).is_none());
        let done = t.tick(100_000 + 24 * 60_000, Id).unwrap();
        assert_eq!(done.phase, Phase::Focus);
        assert_eq!(done.toast, "Fokus selesai, waktunya istirahat");
        assert_eq!(done.peek_ms, TIMER_DONE_PEEK_MS);
        let after = t.view(En, 100_000 + 24 * 60_000);
        assert!(!after.running && after.highlight_break);
        assert_eq!(after.done_message, "Focus done, time for a break");
    }

    #[test]
    fn timer_validates_custom_minutes_range() {
        assert_eq!(parse_custom_minutes("1"), Some(1));
        assert_eq!(parse_custom_minutes("600"), Some(600));
        assert_eq!(parse_custom_minutes(" 15 "), Some(15));
        for bad in ["0", "601", "-5", "abc", "", "12.5"] {
            assert_eq!(parse_custom_minutes(bad), None, "{bad}");
        }
        let mut engine = TimerEngine::new();
        assert!(!engine.start_custom("0", 0));
        assert!(engine.start_custom("12", 100));
        assert_eq!(engine.view(En, 100).countdown, "12:00");
        engine.stop();
        assert!(!engine.view(En, 100).running);
    }
}
