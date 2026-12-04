//! The lists' groups by date, as Apple Notes groups a folder: Pinned,
//! Today, Previous 7 Days, Previous 30 Days, then each earlier month of
//! this year, then each earlier year. Worked out once here for both apps;
//! the apps write the words in the person's language (a month's name).

/// A group of the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Group {
    /// Pinned pages, first.
    Pinned,
    /// Changed today.
    Today,
    /// In the six days before today.
    Previous7,
    /// In the 30 days before today, beyond those.
    Previous30,
    /// Earlier this year: the month (1 to 12).
    Month(u8),
    /// An earlier year.
    Year(i32),
}

/// How a row's time is written (the app formats it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stamp {
    /// The time of day (9:50 PM).
    Time,
    /// The day of the week (Sunday).
    Weekday,
    /// The date (11/12/26).
    Date,
}

/// Days since the epoch of a moment, in the person's time zone
/// (`offset_min` east of UTC).
fn day(ms: i64, offset_min: i32) -> i64 {
    (ms + offset_min as i64 * 60_000).div_euclid(86_400_000)
}

/// The civil date of a day number (Howard Hinnant's algorithm).
fn civil(days: i64) -> (i32, u8, u8) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
    ((if m <= 2 { y + 1 } else { y }) as i32, m, d)
}

/// The group of a page changed at `updated` (ms), seen at `now` (ms).
pub fn group_of(updated: i64, pinned: bool, now: i64, offset_min: i32) -> Group {
    if pinned {
        return Group::Pinned;
    }
    let (today, then) = (day(now, offset_min), day(updated, offset_min));
    let ago = today - then;
    if ago <= 0 {
        Group::Today
    } else if ago < 7 {
        Group::Previous7
    } else if ago < 30 {
        Group::Previous30
    } else {
        let (y, m, _) = civil(then);
        if y == civil(today).0 { Group::Month(m) } else { Group::Year(y) }
    }
}

/// How the row's time is written: today's by the hour, this week's by
/// the day, older ones by the date.
pub fn stamp_of(updated: i64, now: i64, offset_min: i32) -> Stamp {
    let ago = day(now, offset_min) - day(updated, offset_min);
    if ago <= 0 {
        Stamp::Time
    } else if ago < 7 {
        Stamp::Weekday
    } else {
        Stamp::Date
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 86_400_000;
    // 2026-12-03 10:00 UTC.
    const NOW: i64 = 1_796_292_000_000;

    #[test]
    fn groups_follow_apple_notes() {
        assert_eq!(civil(day(NOW, 0)), (2026, 12, 3));
        assert_eq!(group_of(NOW - 3_600_000, false, NOW, 0), Group::Today);
        assert_eq!(group_of(NOW - DAY, false, NOW, 0), Group::Previous7);
        assert_eq!(group_of(NOW - 6 * DAY, false, NOW, 0), Group::Previous7);
        assert_eq!(group_of(NOW - 7 * DAY, false, NOW, 0), Group::Previous30);
        assert_eq!(group_of(NOW - 40 * DAY, false, NOW, 0), Group::Month(10));
        assert_eq!(group_of(NOW - 400 * DAY, false, NOW, 0), Group::Year(2025));
        assert_eq!(group_of(NOW - 400 * DAY, true, NOW, 0), Group::Pinned);
    }

    #[test]
    fn the_day_is_the_persons() {
        // 23:30 the day before in UTC is today 00:30 at UTC+1... and
        // yesterday at UTC.
        let late = NOW - 10 * 3_600_000 - 30 * 60_000;
        assert_eq!(group_of(late, false, NOW, 60), Group::Today);
        assert_eq!(group_of(late, false, NOW, 0), Group::Previous7);
        assert_eq!(stamp_of(late, NOW, 0), Stamp::Weekday);
        assert_eq!(stamp_of(NOW - 8 * DAY, NOW, 0), Stamp::Date);
    }
}
