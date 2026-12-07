//! Calendar tasks: one to-do list per day, stored only in the local database.
//! A task with a time reminds once, on its own day.

use rusqlite::params;
use serde::Serialize;
use tauri::State;

use crate::{
    db::Db,
    error::{AppError, AppResult},
};

const MAX_TITLE: usize = 200;

#[derive(Debug, Serialize, PartialEq)]
pub struct Task {
    pub id: i64,
    /// Local calendar day, `YYYY-MM-DD`.
    pub date: String,
    pub title: String,
    pub done: bool,
    /// Local reminder time, `HH:MM`.
    pub time: Option<String>,
}

fn to_task(r: &rusqlite::Row) -> rusqlite::Result<Task> {
    Ok(Task { id: r.get(0)?, date: r.get(1)?, title: r.get(2)?, done: r.get(3)?, time: r.get(4)? })
}

fn check_time(t: &str) -> AppResult<()> {
    let num = |s: &str| (s.len() == 2 && s.bytes().all(|c| c.is_ascii_digit())).then(|| s.parse::<u32>().ok()).flatten();
    let ok = t.split_once(':').is_some_and(|(h, m)| num(h).is_some_and(|h| h < 24) && num(m).is_some_and(|m| m < 60));
    if ok { Ok(()) } else { Err(AppError::Invalid(format!("not a time: {t}"))) }
}

/// Shape and ranges only; the calendar never produces an impossible day like Feb 30.
fn check_date(d: &str) -> AppResult<()> {
    let b = d.as_bytes();
    let num = |r: std::ops::Range<usize>| d.get(r).and_then(|s| s.bytes().all(|c| c.is_ascii_digit()).then(|| s.parse::<u32>().ok()).flatten());
    let ok = b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && num(0..4).is_some()
        && num(5..7).is_some_and(|m| (1..=12).contains(&m))
        && num(8..10).is_some_and(|day| (1..=31).contains(&day));
    if ok { Ok(()) } else { Err(AppError::Invalid(format!("not a date: {d}"))) }
}

fn list(db: &Db, from: &str, to: &str) -> AppResult<Vec<Task>> {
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
fn take_due(db: &Db, date: &str, time: &str) -> AppResult<Vec<Task>> {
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

fn add(db: &Db, date: &str, title: &str, time: Option<&str>) -> AppResult<()> {
    check_date(date)?;
    if let Some(t) = time {
        check_time(t)?;
    }
    let title: String = title.trim().chars().take(MAX_TITLE).collect();
    if title.is_empty() {
        return Err(AppError::Invalid("empty task".into()));
    }
    db.conn().execute("INSERT INTO tasks (date, title, time) VALUES (?1, ?2, ?3)", params![date, title, time])?;
    Ok(())
}

fn changed(rows: usize) -> AppResult<()> {
    if rows == 0 { Err(AppError::NotFound) } else { Ok(()) }
}

#[tauri::command]
pub fn tasks_list(db: State<Db>, from: String, to: String) -> AppResult<Vec<Task>> {
    list(&db, &from, &to)
}

#[tauri::command]
pub fn tasks_add(db: State<Db>, date: String, title: String, time: Option<String>) -> AppResult<()> {
    add(&db, &date, &title, time.as_deref())
}

#[tauri::command]
pub fn tasks_take_due(db: State<Db>, date: String, time: String) -> AppResult<Vec<Task>> {
    take_due(&db, &date, &time)
}

#[tauri::command]
pub fn tasks_set_done(db: State<Db>, id: i64, done: bool) -> AppResult<()> {
    changed(db.conn().execute("UPDATE tasks SET done = ?2 WHERE id = ?1", params![id, done])?)
}

#[tauri::command]
pub fn tasks_delete(db: State<Db>, id: i64) -> AppResult<()> {
    changed(db.conn().execute("DELETE FROM tasks WHERE id = ?1", [id])?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_validated() {
        assert!(check_date("2026-11-02").is_ok());
        for bad in ["2026-13-01", "2026-00-10", "2026-11-32", "2026-1-02", "20261102", "abcd-ef-gh", "2026-11-0é", ""] {
            assert!(check_date(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn add_list_tick_delete() {
        let db = crate::db::memory();
        add(&db, "2026-11-02", "  Bayar listrik ", None).unwrap();
        add(&db, "2026-11-30", "Laporan", None).unwrap();
        add(&db, "2026-12-01", "Bulan depan", None).unwrap();
        assert!(add(&db, "2026-11-02", "   ", None).is_err());

        let month = list(&db, "2026-11-01", "2026-11-30").unwrap();
        assert_eq!(month.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["Bayar listrik", "Laporan"]);
        assert!(!month[0].done);

        let id = month[0].id;
        changed(db.conn().execute("UPDATE tasks SET done = ?2 WHERE id = ?1", params![id, true]).unwrap()).unwrap();
        assert!(list(&db, "2026-11-02", "2026-11-02").unwrap()[0].done);

        changed(db.conn().execute("DELETE FROM tasks WHERE id = ?1", [id]).unwrap()).unwrap();
        assert!(list(&db, "2026-11-02", "2026-11-02").unwrap().is_empty());
        assert!(changed(db.conn().execute("DELETE FROM tasks WHERE id = ?1", [id]).unwrap()).is_err());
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
        assert_eq!(take_due(&db, "2026-11-05", "23:00").unwrap().len(), 1); // Sore, caught up late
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
}
