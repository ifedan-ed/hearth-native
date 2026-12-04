//! Conflict copies, read back from their names for the Conflicts screen
//! (docs/plans/desktop.md, section 3.4): the original beside each copy,
//! the device that made it and when.
//!
//! The engine names a copy `<stem> (conflict <device>, <yyyy-MM-dd
//! HH.mm.ss>[ n])<.ext>` (hearth-sync's crates/core/src/names.rs,
//! `conflict_name`; docs/sync.md 3.5.1), the time in the device's local
//! time with dots, never colons. This module is that function read
//! backwards, so every app shows the same original, device and time for
//! the same copy and the rule lives once. A name the engine shortened to
//! fit Hearth's name limit gives back the shortened stem: the original's
//! full name is not in the copy's name to recover.

/// One conflict copy, read from its path.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ConflictCopy {
    /// The copy, from the synced folder, names joined by `/`.
    pub path: String,
    /// The file both versions wanted to be: same folder, no marker.
    pub original: String,
    /// The device label inside the name (the device whose version this is).
    pub device: String,
    /// When that version last changed, in seconds since 1970 of the
    /// device's local time (no zone: the engine wrote the wall clock), so
    /// an app shows it as a local date and time without converting.
    pub made: i64,
    /// 1, or 2, 3... when the first name was taken.
    pub number: u32,
}

/// The marker's start inside a copy's name, as the engine writes it.
const MARKER: &str = " (conflict ";

/// Reads a conflict copy's path; `None` for a path whose name is not one
/// the engine makes (the status's `conflicts` lists only copies, so this
/// is a newer engine's form, shown as a plain name by the app).
pub fn parse(path: &str) -> Option<ConflictCopy> {
    let (folder, name) = match path.rfind('/') {
        Some(i) => (&path[..=i], &path[i + 1..]),
        None => ("", path),
    };
    // The last marker: a stem may itself hold " (conflict " when a copy
    // of a copy was made.
    let at = name.rfind(MARKER)?;
    let stem = &name[..at];
    let rest = &name[at + MARKER.len()..];
    // The marker ends at the last ')' (a device label may hold one; an
    // extension holds none, as the engine splits it at the last '.').
    let close = rest.rfind(')')?;
    let (inner, ext) = (&rest[..close], &rest[close + 1..]);
    if !(ext.is_empty() || ext.starts_with('.')) {
        return None;
    }
    // "<device>, <time>[ n]": the time is the fixed 19 characters after
    // the last ", " (a device label may hold a comma too).
    let comma = inner.rfind(", ")?;
    let device = &inner[..comma];
    let tail = &inner[comma + 2..];
    let (time, number) = match tail.split_once(' ').and_then(|(d, rest)| rest.split_once(' ').map(|(t, n)| (d, t, n))) {
        Some((date, clock, n)) => (format!("{date} {clock}"), n.parse::<u32>().ok().filter(|n| *n > 1)?),
        None => (tail.to_string(), 1),
    };
    let made = local_seconds(&time)?;
    if device.is_empty() {
        return None;
    }
    Some(ConflictCopy {
        path: path.to_string(),
        original: format!("{folder}{stem}{ext}"),
        device: device.to_string(),
        made,
        number,
    })
}

/// The name "Keep both" gives the copy so it is an ordinary file beside
/// the original and leaves the conflict list: `<stem> (<device>)<.ext>`,
/// `<stem> (<device> 2)<.ext>` when `number` is above 1 (the app asks
/// again with the next number while the name is taken). A path, like the
/// copy's.
pub fn kept_name(copy: &ConflictCopy, number: u32) -> String {
    let (stem, ext) = split_extension(&copy.original);
    let n = if number > 1 { format!(" {number}") } else { String::new() };
    format!("{stem} ({}{n}){ext}", copy.device)
}

/// `Budget.xlsx` into `Budget` and `.xlsx`, as the engine splits it: a
/// leading or trailing dot belongs to the stem. Works on a path: a dot in
/// a folder's name is not an extension.
fn split_extension(path: &str) -> (&str, &str) {
    let name_at = path.rfind('/').map_or(0, |i| i + 1);
    match path[name_at..].rfind('.') {
        Some(i) if i > 0 && name_at + i + 1 < path.len() => (&path[..name_at + i], &path[name_at + i..]),
        _ => (path, ""),
    }
}

/// `yyyy-MM-dd HH.mm.ss` to seconds since 1970 (the engine's
/// `format_local_time` backwards); `None` for anything else.
fn local_seconds(text: &str) -> Option<i64> {
    let b = text.as_bytes();
    if b.len() != 19 || b[4] != b'-' || b[7] != b'-' || b[10] != b' ' || b[13] != b'.' || b[16] != b'.' {
        return None;
    }
    let num = |from: usize, to: usize| text.get(from..to)?.parse::<i64>().ok();
    let (y, m, d) = (num(0, 4)?, num(5, 7)?, num(8, 10)?);
    let (hh, mm, ss) = (num(11, 13)?, num(14, 16)?, num(17, 19)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || hh > 23 || mm > 59 || ss > 59 {
        return None;
    }
    Some(days_from_civil(y, m, d) * 86_400 + hh * 3600 + mm * 60 + ss)
}

/// Days since 1970-01-01 of a proleptic Gregorian date (Howard Hinnant's
/// "chrono-compatible low-level date algorithms", public domain; the
/// inverse of the engine's `civil_from_days`).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_gives_its_original_device_and_time() {
        let c = parse("Documents/Report (conflict laptop, 2026-12-04 09.12.05).docx").unwrap();
        assert_eq!(c.original, "Documents/Report.docx");
        assert_eq!(c.device, "laptop");
        // 2026-12-04 09:12:05 as seconds of the wall clock.
        assert_eq!(c.made, 1_796_375_525);
        assert_eq!(c.number, 1);
    }

    #[test]
    fn numbered_copies_names_without_extension_and_commas_in_devices() {
        let c = parse("Notes (conflict Ada's PC, home, 2026-01-31 23.59.59 3)").unwrap();
        assert_eq!((c.original.as_str(), c.device.as_str(), c.number), ("Notes", "Ada's PC, home", 3));
        assert_eq!(c.made, days_from_civil(2026, 1, 31) * 86_400 + 86_399);
    }

    #[test]
    fn a_copy_of_a_copy_reads_its_last_marker() {
        let c = parse("a/b (conflict x, 2026-02-01 10.00.00) (conflict y, 2026-02-02 11.00.00).txt").unwrap();
        assert_eq!(c.original, "a/b (conflict x, 2026-02-01 10.00.00).txt");
        assert_eq!(c.device, "y");
    }

    #[test]
    fn names_the_engine_does_not_make_are_not_copies() {
        for name in [
            "Report.docx",
            "Report (conflict laptop).docx",
            "Report (conflict laptop, 2026-12-04 09:12:05).docx",
            "Report (conflict laptop, 2026-13-04 09.12.05).docx",
            "Report (conflict laptop, 2026-12-04 09.12.05 1).docx",
            "Report (conflict , 2026-12-04 09.12.05).docx",
            "Report (conflict laptop, 2026-12-04 09.12.05)x",
        ] {
            assert_eq!(parse(name), None, "{name}");
        }
    }

    #[test]
    fn keep_both_names_the_copy_after_its_device() {
        let c = parse("Docs.v2/Report (conflict laptop, 2026-12-04 09.12.05).docx").unwrap();
        assert_eq!(kept_name(&c, 1), "Docs.v2/Report (laptop).docx");
        assert_eq!(kept_name(&c, 2), "Docs.v2/Report (laptop 2).docx");
        let plain = parse("Docs.v2/.env (conflict pc, 2026-12-04 09.12.05)").unwrap();
        assert_eq!(kept_name(&plain, 1), "Docs.v2/.env (pc)");
    }

    #[test]
    fn the_date_arithmetic_matches_the_calendar() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2000, 3, 1), 11_017);
        assert_eq!(days_from_civil(1969, 12, 31), -1);
    }
}
