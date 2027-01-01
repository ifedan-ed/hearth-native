//! Conflict copies for the Conflicts screen (docs/plans/desktop.md,
//! section 3.4): the device that made each and when, read back from its
//! name; the original beside it, from the service alone; and the files'
//! moves of Keep This Copy.
//!
//! The engine names a copy `<stem> (conflict <device>, <yyyy-MM-dd
//! HH.mm.ss>[ n])<.ext>` (hearth-sync's crates/core/src/names.rs,
//! `conflict_name`; docs/sync.md 3.5.1), the time in the device's local
//! time with dots, never colons. This module is that function read
//! backwards, so every app shows the same name, device and time for
//! the same copy and the rule lives once. A name the engine shortened to
//! fit a name limit gives back the shortened stem, which may be the name
//! of an unrelated file: so a name read back is shown, and never taken for
//! the original. Which file the original is, the service says
//! (`originals` in its status); where it does not, the app does not offer
//! to replace it.

use std::io;
use std::path::Path;

use crate::protocol::OriginalLine;

/// One conflict copy, read from its path.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ConflictCopy {
    /// The copy, from the synced folder, names joined by `/`.
    pub path: String,
    /// The copy's path without the marker, to show and to name "Keep
    /// both" after: not always the original's (see the module).
    pub name: String,
    /// The file both versions wanted to be, from the synced folder; none
    /// where the service does not know it.
    pub original: Option<String>,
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
/// `originals` is the same status's.
pub fn parse(path: &str, originals: &[OriginalLine]) -> Option<ConflictCopy> {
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
        name: format!("{folder}{stem}{ext}"),
        original: originals.iter().find(|o| o.copy == path).map(|o| o.original.clone()),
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
    let (stem, ext) = split_extension(&copy.name);
    let n = if number > 1 { format!(" {number}") } else { String::new() };
    format!("{stem} ({}{n}){ext}", copy.device)
}

/// "Keep this copy", the files' part: the original steps aside under a name
/// of its own beside it and the copy takes its place. Answers where the
/// original is now, from `root`, for the app to put in the OS's trash;
/// until then, and if the trash refuses it, both versions are in the
/// folder. On any failure the original is back at its name and the copy
/// was not touched.
pub fn take_place(root: &Path, copy: &ConflictCopy) -> io::Result<String> {
    let original = copy.original.as_deref().ok_or_else(|| io::Error::other("The original is not known"))?;
    for path in [copy.path.as_str(), original] {
        // Not followed: a link is not the file either version was.
        if !std::fs::symlink_metadata(root.join(path)).is_ok_and(|m| m.is_file()) {
            return Err(io::Error::new(io::ErrorKind::NotFound, format!("{} is not there", name_of(path))));
        }
    }
    let free = |path: &str| {
        let found = std::fs::symlink_metadata(root.join(path));
        found.is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
    };
    let mut number = 1;
    let aside = loop {
        let name = replaced_name(original, number);
        if free(&name) {
            break name;
        }
        number += 1;
    };
    std::fs::rename(root.join(original), root.join(&aside))?;
    let placed = if free(original) {
        std::fs::rename(root.join(&copy.path), root.join(original))
    } else {
        Err(io::Error::new(io::ErrorKind::AlreadyExists, format!("{} was written again", name_of(original))))
    };
    if let Err(e) = placed {
        // Only where nothing new took the name: else both stay as they are.
        if free(original) {
            std::fs::rename(root.join(&aside), root.join(original))?;
        }
        return Err(e);
    }
    Ok(aside)
}

/// The longest name [`replaced_name`] gives, in bytes: within every OS's
/// limit, as the engine keeps the copies' names.
const NAME_MAX: usize = 250;

/// `<stem> (replaced[ n])<.ext>` beside `original`, the stem cut where the
/// name would be too long.
fn replaced_name(original: &str, number: u32) -> String {
    let (path, ext) = split_extension(original);
    let (folder, stem) = path.split_at(path.rfind('/').map_or(0, |i| i + 1));
    let n = if number > 1 { format!(" {number}") } else { String::new() };
    let mark = format!(" (replaced{n})");
    // An "extension" too long to stand beside the mark is part of the stem.
    let (stem, ext) = if mark.len() + ext.len() > NAME_MAX { (&original[folder.len()..], "") } else { (stem, ext) };
    let mut end = stem.len().min(NAME_MAX - mark.len() - ext.len());
    while !stem.is_char_boundary(end) {
        end -= 1;
    }
    format!("{folder}{}{mark}{ext}", &stem[..end])
}

/// The last name of a path.
fn name_of(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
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

    /// A synced folder with `files` (path and content) in it.
    fn folder(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (path, text) in files {
            let p = dir.path().join(path);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
        dir
    }

    /// Every file under `dir`, with its content.
    fn files(dir: &Path) -> Vec<(String, String)> {
        let mut found = vec![];
        let mut open = vec![dir.to_path_buf()];
        while let Some(at) = open.pop() {
            for e in std::fs::read_dir(at).unwrap().flatten() {
                if e.file_type().unwrap().is_dir() {
                    open.push(e.path());
                } else {
                    let path = e.path().strip_prefix(dir).unwrap().to_string_lossy().replace('\\', "/");
                    found.push((path, std::fs::read_to_string(e.path()).unwrap()));
                }
            }
        }
        found.sort();
        found
    }

    /// The copy at `path` whose original the service says is `original`.
    fn told(path: &str, original: &str) -> ConflictCopy {
        parse(path, &[OriginalLine { copy: path.into(), original: original.into() }]).unwrap()
    }

    fn pair(path: &str, text: &str) -> (String, String) {
        (path.into(), text.into())
    }

    #[test]
    fn a_cut_name_never_leads_to_an_unrelated_file() {
        // The engine's cut: 240 x's and .txt are 244 bytes, and the copy's
        // name keeps 210 of them, which is another file's name here.
        let original = format!("{}.txt", "x".repeat(240));
        let unrelated = format!("{}.txt", "x".repeat(210));
        let path = format!("{} (conflict Lap, 2026-12-01 09.30.00).txt", "x".repeat(210));
        let dir = folder(&[(&original, "theirs"), (&unrelated, "another"), (&path, "mine")]);
        // Not told: nothing is replaced.
        let c = parse(&path, &[]).unwrap();
        assert_eq!((c.name.as_str(), &c.original), (unrelated.as_str(), &None));
        assert!(take_place(dir.path(), &c).is_err());
        assert_eq!(files(dir.path()).len(), 3);
        // Told: the original is, and the unrelated file is not touched.
        let aside = take_place(dir.path(), &told(&path, &original)).unwrap();
        assert!(aside.len() <= NAME_MAX && aside.ends_with(" (replaced).txt"), "{aside}");
        let mut want = vec![pair(&original, "mine"), pair(&unrelated, "another"), pair(&aside, "theirs")];
        want.sort();
        assert_eq!(files(dir.path()), want);
    }

    #[test]
    fn a_numbered_copy_in_a_folder_takes_the_originals_place() {
        let path = "Docs.v2/Report (conflict laptop, 2026-12-04 09.12.05 2).docx";
        let dir = folder(&[
            ("Docs.v2/Report.docx", "theirs"),
            (path, "mine"),
            ("Docs.v2/Report (replaced).docx", "older"),
            ("Report.docx", "another folder's"),
        ]);
        let aside = take_place(dir.path(), &told(path, "Docs.v2/Report.docx")).unwrap();
        assert_eq!(aside, "Docs.v2/Report (replaced 2).docx");
        assert_eq!(
            files(dir.path()),
            [
                pair("Docs.v2/Report (replaced 2).docx", "theirs"),
                pair("Docs.v2/Report (replaced).docx", "older"),
                pair("Docs.v2/Report.docx", "mine"),
                pair("Report.docx", "another folder's"),
            ]
        );
    }

    #[test]
    fn names_of_many_bytes_are_cut_between_characters() {
        let long = "\u{65e5}".repeat(81);
        for name in [format!("N\u{f6}te {long}.md"), format!("a.{long}"), long.clone()] {
            for number in [1, 2] {
                let aside = replaced_name(&format!("M\u{e9}moires/{name}"), number);
                let cut = aside.strip_prefix("M\u{e9}moires/").unwrap();
                assert!(cut.len() <= NAME_MAX && cut.len() > NAME_MAX - 4, "{} {cut}", cut.len());
            }
        }
        let path = "N\u{f6}tes (conflict \u{65e5}\u{672c}, 2026-12-04 09.12.05).md";
        let dir = folder(&[("N\u{f6}tes.md", "theirs"), (path, "mine")]);
        let aside = take_place(dir.path(), &told(path, "N\u{f6}tes.md")).unwrap();
        assert_eq!(aside, "N\u{f6}tes (replaced).md");
        assert_eq!(std::fs::read_to_string(dir.path().join("N\u{f6}tes.md")).unwrap(), "mine");
    }

    #[test]
    fn what_cannot_be_done_leaves_every_file() {
        let path = "a (conflict pc, 2026-12-04 09.12.05).txt";
        // The copy is gone: the original stays where it is.
        let dir = folder(&[("a.txt", "theirs")]);
        assert!(take_place(dir.path(), &told(path, "a.txt")).is_err());
        assert_eq!(files(dir.path()), [pair("a.txt", "theirs")]);
        // A folder took the original's name: neither is touched.
        let dir = folder(&[("a.txt/inside.txt", "in a folder"), (path, "mine")]);
        assert!(take_place(dir.path(), &told(path, "a.txt")).is_err());
        assert_eq!(files(dir.path()), [pair(path, "mine"), pair("a.txt/inside.txt", "in a folder")]);
    }

    #[cfg(unix)]
    #[test]
    fn a_move_that_fails_puts_the_original_back() {
        use std::os::unix::fs::PermissionsExt;
        // The copy's folder may not be changed, the original's may: the
        // second of the two renames fails.
        let path = "shut/a (conflict pc, 2026-12-04 09.12.05).txt";
        let dir = folder(&[("a.txt", "theirs"), (path, "mine")]);
        let shut = |mode| std::fs::set_permissions(dir.path().join("shut"), PermissionsExt::from_mode(mode)).unwrap();
        shut(0o500);
        // The superuser writes anywhere: nothing to see then.
        let refused = std::fs::write(dir.path().join("shut/probe"), "").is_err();
        let done = take_place(dir.path(), &told(path, "a.txt"));
        shut(0o700);
        if refused {
            assert!(done.is_err());
            assert_eq!(files(dir.path()), [pair("a.txt", "theirs"), pair(path, "mine")]);
        }
    }

    #[test]
    fn a_copy_gives_its_original_device_and_time() {
        let c = parse("Documents/Report (conflict laptop, 2026-12-04 09.12.05).docx", &[]).unwrap();
        assert_eq!(c.name, "Documents/Report.docx");
        assert_eq!(c.device, "laptop");
        // 2026-12-04 09:12:05 as seconds of the wall clock.
        assert_eq!(c.made, 1_796_375_525);
        assert_eq!(c.number, 1);
        assert_eq!(c.original, None, "the name alone does not say which file");
    }

    #[test]
    fn numbered_copies_names_without_extension_and_commas_in_devices() {
        let c = parse("Notes (conflict Ada's PC, home, 2026-01-31 23.59.59 3)", &[]).unwrap();
        assert_eq!((c.name.as_str(), c.device.as_str(), c.number), ("Notes", "Ada's PC, home", 3));
        assert_eq!(c.made, days_from_civil(2026, 1, 31) * 86_400 + 86_399);
    }

    #[test]
    fn a_copy_of_a_copy_reads_its_last_marker() {
        let c = parse("a/b (conflict x, 2026-02-01 10.00.00) (conflict y, 2026-02-02 11.00.00).txt", &[]).unwrap();
        assert_eq!(c.name, "a/b (conflict x, 2026-02-01 10.00.00).txt");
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
            assert_eq!(parse(name, &[]), None, "{name}");
        }
    }

    #[test]
    fn keep_both_names_the_copy_after_its_device() {
        let c = parse("Docs.v2/Report (conflict laptop, 2026-12-04 09.12.05).docx", &[]).unwrap();
        assert_eq!(kept_name(&c, 1), "Docs.v2/Report (laptop).docx");
        assert_eq!(kept_name(&c, 2), "Docs.v2/Report (laptop 2).docx");
        let plain = parse("Docs.v2/.env (conflict pc, 2026-12-04 09.12.05)", &[]).unwrap();
        assert_eq!(kept_name(&plain, 1), "Docs.v2/.env (pc)");
    }

    #[test]
    fn the_date_arithmetic_matches_the_calendar() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2000, 3, 1), 11_017);
        assert_eq!(days_from_civil(1969, 12, 31), -1);
    }
}
