//! The SQLite file shared with the Tauri app (`keby.db`). Port of src-tauri/src/db.rs: the
//! migrations are append-only and must stay identical in both until the cutover.

use std::{path::Path, sync::Mutex};

use rusqlite::Connection;

/// Append-only. Index + 1 = schema version stored in `PRAGMA user_version`.
const MIGRATIONS: &[&str] = &[
    // v1: shelf
    "CREATE TABLE shelf_items (
        id       INTEGER PRIMARY KEY,
        path     TEXT NOT NULL UNIQUE,
        name     TEXT NOT NULL,
        size     INTEGER,
        is_dir   INTEGER NOT NULL DEFAULT 0,
        added_at INTEGER NOT NULL
    );",
    // v2: preferences (one JSON row per key)
    "CREATE TABLE settings (
        key   TEXT PRIMARY KEY,
        value TEXT NOT NULL
    );",
    // v3: clipboard history (local only)
    "CREATE TABLE clipboard_items (
        id         INTEGER PRIMARY KEY,
        kind       TEXT NOT NULL CHECK (kind IN ('text', 'url', 'image')),
        text       TEXT NOT NULL,
        image_path TEXT,
        hash       TEXT NOT NULL UNIQUE,
        pinned     INTEGER NOT NULL DEFAULT 0,
        created_at INTEGER NOT NULL
    );
    CREATE INDEX clipboard_recent ON clipboard_items (pinned DESC, created_at DESC);",
    // v4: provider response cache (weather)
    "CREATE TABLE cache (
        key        TEXT PRIMARY KEY,
        value      TEXT NOT NULL,
        fetched_at INTEGER NOT NULL
    );",
    // v5: calendar tasks
    "CREATE TABLE tasks (
        id    INTEGER PRIMARY KEY,
        date  TEXT NOT NULL,
        title TEXT NOT NULL,
        done  INTEGER NOT NULL DEFAULT 0
    );
    CREATE INDEX tasks_by_date ON tasks (date);",
    // v6: task reminders
    "ALTER TABLE tasks ADD COLUMN time TEXT;
    ALTER TABLE tasks ADD COLUMN reminded INTEGER NOT NULL DEFAULT 0;",
];

// shortcut: one connection behind a mutex; local single-user app, queries are tiny.
pub struct Db(pub Mutex<Connection>);

impl Db {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        migrate(&conn)?;
        Ok(Self(Mutex::new(conn)))
    }

    pub fn conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        // A panic while holding the lock leaves SQLite itself consistent.
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

pub fn migrate(conn: &Connection) -> rusqlite::Result<()> {
    let current: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(current as usize) {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", (i + 1) as i64)?;
        tx.commit()?;
        log::info!("db migrated to v{}", i + 1);
    }
    Ok(())
}

#[cfg(test)]
pub fn memory() -> Db {
    let conn = Connection::open_in_memory().unwrap();
    migrate(&conn).unwrap();
    Db(Mutex::new(conn))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_creates_a_missing_file_and_reopens_it() {
        let path = std::env::temp_dir().join(format!("keby-native-db-test-{}", std::process::id())).join("keby.db");
        for _ in 0..2 {
            let db = Db::open(&path).unwrap();
            let v: i64 = db.conn().pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
            assert_eq!(v as usize, MIGRATIONS.len());
        }
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn migrations_apply_once_and_are_idempotent() {
        let conn = Connection::open_in_memory().unwrap();
        migrate(&conn).unwrap();
        migrate(&conn).unwrap();
        let v: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
        assert_eq!(v as usize, MIGRATIONS.len());
    }
}
