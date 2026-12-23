//! Days and dues as the person's clock sees them. Hearth writes a due as
//! `2026-12-03` (a whole day, in whatever zone the person is in) or an
//! RFC 3339 moment; the screens group and label by the local day. Days
//! are counted from 1970-01-01 (day 0) so comparing and subtracting them
//! is plain arithmetic. The offset is the person's distance from UTC in
//! minutes, east positive, as the app reads it from its clock.

use time::format_description::well_known::Rfc3339;
use time::{Date, Month, OffsetDateTime};

/// 1970-01-01 as a Julian day.
const EPOCH_JULIAN: i64 = 2_440_588;

const DAY_MS: i64 = 86_400_000;

/// When a task is due, read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Due {
    /// The local day it falls on (days since 1970-01-01).
    pub day: i64,
    /// The moment, Unix milliseconds; None for a whole day.
    pub at_ms: Option<i64>,
}

impl Due {
    /// The moment it is late from: a timed due's moment, a day's end
    /// (a day is due at its end, so "today" is not overdue until
    /// tomorrow), in Unix milliseconds of the person's clock.
    pub fn deadline_ms(&self, offset_min: i32) -> i64 {
        self.at_ms.unwrap_or((self.day + 1) * DAY_MS - 1000 - i64::from(offset_min) * 60_000)
    }

    /// Whether it is past at `now_ms`.
    pub fn overdue(&self, now_ms: i64, offset_min: i32) -> bool {
        self.deadline_ms(offset_min) < now_ms
    }
}

/// The local day of a moment.
pub fn day_of_ms(ms: i64, offset_min: i32) -> i64 {
    (ms + i64::from(offset_min) * 60_000).div_euclid(DAY_MS)
}

/// A `YYYY-MM-DD` as a day; None if it is not one.
pub fn day_of_key(key: &str) -> Option<i64> {
    let mut p = key.splitn(3, '-');
    let (y, m, d) = (p.next()?.parse::<i32>().ok()?, p.next()?.parse::<u8>().ok()?, p.next()?.parse::<u8>().ok()?);
    let date = Date::from_calendar_date(y, Month::try_from(m).ok()?, d).ok()?;
    Some(i64::from(date.to_julian_day()) - EPOCH_JULIAN)
}

/// A day as `YYYY-MM-DD`.
pub fn key_of_day(day: i64) -> String {
    let Ok(date) = Date::from_julian_day((day + EPOCH_JULIAN) as i32) else { return String::new() };
    format!("{:04}-{:02}-{:02}", date.year(), u8::from(date.month()), date.day())
}

/// Reads a due as Hearth writes it; None for none or one not understood.
pub fn due_of(due: &str, offset_min: i32) -> Option<Due> {
    if due.is_empty() {
        return None;
    }
    if due.len() == 10 {
        return day_of_key(due).map(|day| Due { day, at_ms: None });
    }
    let t = OffsetDateTime::parse(due, &Rfc3339).ok()?;
    let ms = (t.unix_timestamp_nanos() / 1_000_000) as i64;
    Some(Due { day: day_of_ms(ms, offset_min), at_ms: Some(ms) })
}

/// A moment as RFC 3339 in UTC (`2026-12-03T09:00:00Z`), as Hearth
/// writes its times.
pub fn rfc3339_of_ms(ms: i64) -> String {
    OffsetDateTime::from_unix_timestamp_nanos(i128::from(ms) * 1_000_000)
        .ok()
        .and_then(|t| t.replace_nanosecond(0).ok())
        .and_then(|t| t.format(&Rfc3339).ok())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_and_keys_round_trip() {
        assert_eq!(day_of_key("1970-01-01"), Some(0));
        assert_eq!(day_of_key("2026-12-03"), Some(20_790));
        assert_eq!(key_of_day(20_790), "2026-12-03");
        assert_eq!(day_of_key("2026-13-01"), None);
        assert_eq!(day_of_key("soon"), None);
    }

    #[test]
    fn a_moment_falls_on_the_local_day() {
        // 23:30 UTC on 3 December is the 4th an hour east.
        let d = due_of("2026-12-03T23:30:00Z", 60).unwrap();
        assert_eq!(key_of_day(d.day), "2026-12-04");
        assert_eq!(key_of_day(due_of("2026-12-03T23:30:00Z", 0).unwrap().day), "2026-12-03");
    }

    #[test]
    fn a_time_is_late_only_once_it_has_passed() {
        let d = due_of("2026-12-03T09:00:00Z", 0).unwrap();
        let nine = 20_790 * DAY_MS + 9 * 3_600_000;
        assert!(!d.overdue(nine - 60_000, 0));
        assert!(!d.overdue(nine, 0));
        assert!(d.overdue(nine + 60_000, 0));
    }

    #[test]
    fn a_day_is_due_at_its_end() {
        let d = due_of("2026-12-03", 0).unwrap();
        let end = 20_791 * DAY_MS;
        assert!(!d.overdue(end - DAY_MS / 2, 0));
        assert!(d.overdue(end + 1000, 0));
        // An hour east, the day ends an hour sooner in UTC.
        assert!(!d.overdue(end - 90 * 60_000, 60));
        assert!(d.overdue(end - 30 * 60_000, 60));
    }

    #[test]
    fn moments_are_written_as_hearth_writes_them() {
        assert_eq!(rfc3339_of_ms(1_796_115_600_000), "2026-12-01T09:00:00Z");
    }
}
