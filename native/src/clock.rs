//! Local date and time for the idle pill, formatted like `toLocaleDateString`/`toLocaleTimeString`
//! with `en-GB` and `id-ID` (what src/lib/i18n.ts `useLocale` picks).

use windows::Win32::System::SystemInformation::GetLocalTime;

pub use crate::settings::Language as Lang;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Now {
    pub year: u16,
    /// 1..=12
    pub month: u16,
    pub day: u16,
    /// 0 = Sunday
    pub weekday: u16,
    pub hour: u16,
    pub minute: u16,
}

pub fn now() -> Now {
    let t = unsafe { GetLocalTime() };
    Now { year: t.wYear, month: t.wMonth, day: t.wDay, weekday: t.wDayOfWeek, hour: t.wHour, minute: t.wMinute }
}

const WEEKDAYS_EN: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const WEEKDAYS_ID: [&str; 7] = ["Min", "Sen", "Sel", "Rab", "Kam", "Jum", "Sab"];
// ICU's en-GB abbreviates September as "Sept".
const MONTHS_EN: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sept", "Oct", "Nov", "Dec"];
const MONTHS_ID: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des"];

/// "Mon, 30 Nov 2026" / "Sen, 30 Nov 2026"
pub fn date(lang: Lang, n: Now) -> String {
    let (weekdays, months) = if lang == Lang::En { (&WEEKDAYS_EN, &MONTHS_EN) } else { (&WEEKDAYS_ID, &MONTHS_ID) };
    format!("{}, {} {} {}", weekdays[n.weekday as usize % 7], n.day, months[(n.month as usize).clamp(1, 12) - 1], n.year)
}

/// "21:21" / "21.21", 24 hours.
pub fn time(lang: Lang, n: Now) -> String {
    let sep = if lang == Lang::En { ':' } else { '.' };
    format!("{:02}{sep}{:02}", n.hour, n.minute)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MON_7_SEP: Now = Now { year: 2026, month: 9, day: 7, weekday: 1, hour: 9, minute: 5 };
    const MON_30_NOV: Now = Now { year: 2026, month: 11, day: 30, weekday: 1, hour: 21, minute: 21 };

    #[test]
    fn matches_what_the_webview_showed() {
        // Strings taken from toLocaleDateString/toLocaleTimeString on the same dates.
        assert_eq!(date(Lang::En, MON_7_SEP), "Mon, 7 Sept 2026");
        assert_eq!(date(Lang::Id, MON_7_SEP), "Sen, 7 Sep 2026");
        assert_eq!(date(Lang::En, MON_30_NOV), "Mon, 30 Nov 2026");
        assert_eq!(date(Lang::Id, Now { month: 6, day: 3, weekday: 3, ..MON_7_SEP }), "Rab, 3 Jun 2026");
        assert_eq!(time(Lang::En, MON_7_SEP), "09:05");
        assert_eq!(time(Lang::Id, MON_7_SEP), "09.05");
        assert_eq!(time(Lang::En, Now { hour: 0, minute: 7, ..MON_7_SEP }), "00:07");
    }

    #[test]
    fn the_system_clock_is_plausible() {
        let n = now();
        assert!(n.year >= 2024 && (1..=12).contains(&n.month) && (1..=31).contains(&n.day) && n.weekday < 7 && n.hour < 24 && n.minute < 60);
    }
}
