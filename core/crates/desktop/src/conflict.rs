//! Conflict copies as the apps show them: the copy's name read back into
//! the original it stands beside, the device that made it and when.
//!
//! The engine names a copy `<stem> (conflict <device>, <yyyy-MM-dd
//! HH.mm.ss>[ n])<.ext>` (hearth-sync's names.rs, `conflict_name`; docs/
//! sync.md 3.5.1). Reading the name back here, once, keeps the three apps'
//! conflict screens the same; what each app then does with the files
//! (the OS's trash, its own "name 2" rule for Keep both) is the app's.

/// One conflict copy, read from its path.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ConflictCopy {
    /// The copy, from the synced folder (as the status report lists it).
    pub copy: String,
    /// The file it is a conflict copy of, in the same folder. The engine
    /// may have shortened a long stem to fit the marker, so the app checks
    /// that this file exists before offering it.
    pub original: String,
    /// The label of the device whose version the copy holds.
    pub device: String,
    /// When that version last changed: the device's local wall-clock time
    /// as seconds since 1970 read as if it were UTC (the name carries no
    /// zone), so an app shows it with a UTC formatter to print the same
    /// digits the name holds.
    pub local_seconds: i64,
}

/// The conflict copy `path` names; none for a path that is not one.
pub fn read(path: &str) -> Option<ConflictCopy> {
    let (folder, name) = match path.rfind('/') {
        Some(i) => (&path[..=i], &path[i + 1..]),
        None => ("", path),
    };
    let open = name.rfind(" (conflict ")?;
    let close = open + name[open..].find(')')?;
    let (stem, inner, ext) = (&name[..open], &name[open + " (conflict ".len()..close], &name[close + 1..]);
    // `<device>, <stamp>[ n]`: the device label may itself hold ", ", so
    // the stamp is found from the right.
    let comma = inner.rfind(", ")?;
    let (device, rest) = (&inner[..comma], &inner[comma + 2..]);
    let stamp = rest.split(' ').take(2).collect::<Vec<_>>().join(" ");
    let local_seconds = seconds_of(&stamp)?;
    if device.is_empty() || stem.is_empty() {
        return None;
    }
    Some(ConflictCopy {
        copy: path.to_string(),
        original: format!("{folder}{stem}{ext}"),
        device: device.to_string(),
        local_seconds,
    })
}

/// `yyyy-MM-dd HH.mm.ss` as seconds since 1970, the digits read as UTC.
fn seconds_of(stamp: &str) -> Option<i64> {
    let (date, time) = stamp.split_once(' ')?;
    let d: Vec<i64> = date.split('-').map(str::parse).collect::<Result<_, _>>().ok()?;
    let t: Vec<i64> = time.split('.').map(str::parse).collect::<Result<_, _>>().ok()?;
    let ([y, m, day], [h, min, s]) = (d.as_slice(), t.as_slice()) else { return None };
    if !(1..=12).contains(m) || !(1..=31).contains(day) || *h > 23 || *min > 59 || *s > 60 {
        return None;
    }
    Some(days_from_civil(*y, *m, *day) * 86_400 + h * 3_600 + min * 60 + s)
}

/// Days from 1970-01-01 to a date of the proleptic Gregorian calendar
/// (Howard Hinnant's algorithm: exact, no table, no time zone crate).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_is_read_back_into_its_original_device_and_time() {
        let c = read("Documents/Report (conflict laptop, 2026-12-04 09.12.30).docx").unwrap();
        assert_eq!(c.original, "Documents/Report.docx");
        assert_eq!(c.device, "laptop");
        // 2026-12-04 09:12:30, the digits read as UTC.
        assert_eq!(c.local_seconds, 1_796_375_550);
    }

    #[test]
    fn a_numbered_copy_a_device_with_a_comma_and_no_extension_are_read() {
        let c = read("notes (conflict Ada's Mac, office, 1970-01-01 00.00.00 2)").unwrap();
        assert_eq!((c.original.as_str(), c.device.as_str(), c.local_seconds), ("notes", "Ada's Mac, office", 0));
    }

    #[test]
    fn other_names_are_not_copies() {
        for p in [
            "Report.docx",
            "a (conflict).txt",
            "a (conflict laptop, yesterday).txt",
            "(conflict d, 2026-01-01 00.00.00)",
        ] {
            assert_eq!(read(p), None, "{p}");
        }
    }
}
