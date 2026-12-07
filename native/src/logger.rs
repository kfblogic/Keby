//! File logger (`keby-native.log` next to the Tauri app's log), same line format:
//! `[2026-11-30][08:12:45][target][LEVEL] message`, UTC. Also stderr in debug builds.

use std::{
    fs::{File, OpenOptions},
    io::Write,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

use crate::paths::logs_dir;

const MAX_BYTES: u64 = 5 * 1024 * 1024;

struct Logger(Mutex<Option<File>>);

/// (year, month, day) of a day count since 1970-01-01 (Howard Hinnant's civil_from_days).
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

fn stamp(secs: u64) -> String {
    let (y, m, d) = civil((secs / 86_400) as i64);
    let t = secs % 86_400;
    format!("[{y:04}-{m:02}-{d:02}][{:02}:{:02}:{:02}]", t / 3600, t % 3600 / 60, t % 60)
}

impl log::Log for Logger {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }

    fn log(&self, r: &log::Record) {
        let secs = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let line = format!("{}[{}][{}] {}\n", stamp(secs), r.target(), r.level(), r.args());
        if cfg!(debug_assertions) {
            eprint!("{line}");
        }
        if let Some(f) = self.0.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            let _ = f.write_all(line.as_bytes());
        }
    }

    fn flush(&self) {}
}

pub fn init() {
    let dir = logs_dir();
    let path = dir.join("keby-native.log");
    let _ = std::fs::create_dir_all(&dir);
    // shortcut: one file, restarted when it passes 5 MB; add rotation if old logs are ever needed.
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX_BYTES) {
        let _ = std::fs::remove_file(&path);
    }
    let file = OpenOptions::new().create(true).append(true).open(path).ok();
    let logger: &'static Logger = Box::leak(Box::new(Logger(Mutex::new(file))));
    if log::set_logger(logger).is_ok() {
        log::set_max_level(log::LevelFilter::Info);
    }
    // A windowed release build has no console: panics go to the log.
    std::panic::set_hook(Box::new(|info| log::error!("panic: {info}")));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stamps_are_utc_calendar_time() {
        assert_eq!(stamp(0), "[1970-01-01][00:00:00]");
        assert_eq!(stamp(1_767_225_600), "[2026-01-01][00:00:00]");
        assert_eq!(stamp(1_709_164_799), "[2024-02-28][23:59:59]");
        assert_eq!(stamp(1_709_164_800), "[2024-02-29][00:00:00]"); // leap day
    }
}
