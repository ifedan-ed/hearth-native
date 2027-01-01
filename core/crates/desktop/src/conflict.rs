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
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::UNIX_EPOCH;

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
    /// The original as it was when this was read; none where it is not
    /// known or not there.
    pub seen: Option<FileState>,
}

/// A file as it was at one moment, to tell whether it is still that one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct FileState {
    /// Its size in bytes.
    pub size: u64,
    /// When it last changed, in nanoseconds since 1970.
    pub changed: i64,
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
        seen: None,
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

/// [`parse`], with the original as it is on the disk now: for the row an
/// app draws, kept with it for as long as the row is shown, so a file
/// changed since is not taken for the one shown.
pub fn read(root: &Path, path: &str, originals: &[OriginalLine]) -> Option<ConflictCopy> {
    let mut copy = parse(path, originals)?;
    copy.seen = copy.original.as_deref().and_then(|original| state(&at(root, original)));
    Some(copy)
}

/// "Keep this copy", the files' part: the original steps aside under a name
/// of its own beside it and the copy takes its place. Answers where the
/// original is now, from `root`, for the app to put in the OS's trash;
/// until then, and if the trash refuses it, both versions are in the
/// folder. No file is ever replaced: each move refuses a name that is
/// taken, and an original that is no longer the one shown is left alone.
/// On a failure the original goes back to its name; where that is taken by
/// then, it stays under the other one, which the error says.
///
/// The app ending between the two moves leaves the original under its
/// "(replaced)" name and the copy where it was. The service then names
/// that file as the copy's original, and keeping the copy again makes the
/// move that was left.
pub fn take_place(root: &Path, copy: &ConflictCopy) -> io::Result<String> {
    settle(root, copy, || {})
}

/// [`take_place`], with what a test does between its two moves.
fn settle(root: &Path, copy: &ConflictCopy, between: impl FnOnce()) -> io::Result<String> {
    let _one = one_at_a_time();
    let root = &whole(root)?;
    let original = copy.original.as_deref().ok_or_else(|| io::Error::other("The original is not known"))?;
    there(root, &copy.path)?;
    there(root, original)?;
    shown(root, original, original, copy)?;
    if was_moved_aside(original, &copy.name) && free(root, &copy.name) {
        move_to_free(root, &copy.path, &copy.name)?;
        return Ok(original.to_string());
    }
    let aside = move_to_first_free(root, original, |n| replaced_name(original, n))?;
    between();
    // Asked again of the file that was moved: this is what goes to the trash.
    let placed = shown(root, &aside, original, copy).and_then(|()| move_to_free(root, &copy.path, original));
    match placed {
        Ok(()) => Ok(aside),
        Err(e) => match move_to_free(root, &aside, original) {
            Ok(()) => Err(e),
            Err(_) => Err(io::Error::new(e.kind(), format!("{e}. The original is now {}", name_of(&aside)))),
        },
    }
}

/// "Keep both": the copy, a file or a folder, takes the first [`kept_name`]
/// that is free, and replaces nothing. Answers its new path.
pub fn keep_both(root: &Path, copy: &ConflictCopy) -> io::Result<String> {
    let _one = one_at_a_time();
    move_to_first_free(&whole(root)?, &copy.path, |n| kept_name(copy, n))
}

/// Held while a conflict is settled: of two presses, the second finds the
/// copy gone.
fn one_at_a_time() -> MutexGuard<'static, ()> {
    static SETTLING: Mutex<()> = Mutex::new(());
    SETTLING.lock().unwrap_or_else(|e| e.into_inner())
}

/// The synced folder as the moves take it: on Windows in the long form,
/// which has no limit of 260 characters.
fn whole(root: &Path) -> io::Result<PathBuf> {
    if cfg!(windows) { root.canonicalize() } else { Ok(root.to_path_buf()) }
}

/// A path from `root`, its names joined as the OS does.
fn at(root: &Path, path: &str) -> PathBuf {
    path.split('/').fold(root.to_path_buf(), |p, name| p.join(name))
}

/// The file at `path` now; none where there is none (a link is not
/// followed: it is not the file either version was).
fn state(path: &Path) -> Option<FileState> {
    let m = std::fs::symlink_metadata(path).ok().filter(std::fs::Metadata::is_file)?;
    let changed = match m.modified().ok()?.duration_since(UNIX_EPOCH) {
        Ok(after) => after.as_nanos() as i64,
        Err(before) => -(before.duration().as_nanos() as i64),
    };
    Some(FileState { size: m.len(), changed })
}

fn there(root: &Path, path: &str) -> io::Result<()> {
    match state(&at(root, path)) {
        Some(_) => Ok(()),
        None => Err(gone(path)),
    }
}

fn gone(path: &str) -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, format!("{} is not there", name_of(path)))
}

/// Refuses where the file at `path`, the one called `name`, is not the
/// original that `copy` was read with.
fn shown(root: &Path, path: &str, name: &str, copy: &ConflictCopy) -> io::Result<()> {
    if copy.seen.is_some() && state(&at(root, path)) == copy.seen {
        return Ok(());
    }
    Err(io::Error::other(format!("{} has changed since it was shown", name_of(name))))
}

fn free(root: &Path, path: &str) -> bool {
    std::fs::symlink_metadata(at(root, path)).is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
}

/// Whether `original` is the name [`take_place`] moves `name` aside to.
fn was_moved_aside(original: &str, name: &str) -> bool {
    let (stem, _) = split_extension(original);
    let number = stem.strip_suffix(')').and_then(|s| s.rsplit_once(" (replaced")).map(|(_, n)| n.trim_start());
    number.is_some_and(|n| original == replaced_name(name, n.parse().unwrap_or(1)))
}

/// Moves `from` to the first of `name(1)`, `name(2)`... not taken.
fn move_to_first_free(root: &Path, from: &str, name: impl Fn(u32) -> String) -> io::Result<String> {
    let mut number = 1;
    loop {
        let to = name(number);
        match move_to_free(root, from, &to) {
            Ok(()) => return Ok(to),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => number += 1,
            Err(e) => return Err(e),
        }
    }
}

/// Renames `from`, refusing (`AlreadyExists`) where `to` is taken. The OS
/// does both in one step; a disk that cannot is refused.
fn move_to_free(root: &Path, from: &str, to: &str) -> io::Result<()> {
    rename_new(&at(root, from), &at(root, to)).map_err(|e| match e.kind() {
        io::ErrorKind::AlreadyExists => io::Error::new(e.kind(), format!("{} is there already", name_of(to))),
        io::ErrorKind::NotFound => gone(from),
        _ => e,
    })
}

#[cfg(unix)]
fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    use rustix::io::Errno;
    renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE).map_err(|e| {
        if [Errno::INVAL, Errno::NOSYS, Errno::NOTSUP, Errno::OPNOTSUPP].contains(&e) {
            io::Error::new(io::ErrorKind::Unsupported, "This disk cannot rename a file without replacing another")
        } else {
            e.into()
        }
    })
}

#[cfg(windows)]
fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;
    let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<u16>>();
    let (from, to) = (wide(from), wide(to));
    // SAFETY: both are NUL-terminated and live through the call.
    let moved = unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0) };
    if moved == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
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

    /// The copy at `path` in `dir`, whose original the service says is
    /// `original`.
    fn told(dir: &tempfile::TempDir, path: &str, original: &str) -> ConflictCopy {
        read(dir.path(), path, &[OriginalLine { copy: path.into(), original: original.into() }]).unwrap()
    }

    const COPY: &str = "a (conflict pc, 2026-12-04 09.12.05).txt";

    #[test]
    fn of_two_presses_one_settles_and_nothing_is_lost() {
        for _ in 0..50 {
            let dir = folder(&[("a.txt", "theirs"), (COPY, "mine")]);
            let c = told(&dir, COPY, "a.txt");
            let done: Vec<_> = std::thread::scope(|s| {
                let presses = [(); 2].map(|()| s.spawn(|| take_place(dir.path(), &c).is_ok()));
                presses.into_iter().map(|p| p.join().unwrap()).collect()
            });
            assert_eq!(done.iter().filter(|ok| **ok).count(), 1);
            assert_eq!(files(dir.path()), [pair("a (replaced).txt", "theirs"), pair("a.txt", "mine")]);
        }
    }

    #[test]
    fn a_name_taken_in_between_is_not_replaced() {
        let dir = folder(&[("a.txt", "theirs"), (COPY, "mine")]);
        let c = told(&dir, COPY, "a.txt");
        let e = settle(dir.path(), &c, || std::fs::write(dir.path().join("a.txt"), "new").unwrap()).unwrap_err();
        assert_eq!(e.to_string(), "a.txt is there already. The original is now a (replaced).txt");
        assert_eq!(files(dir.path()), [pair(COPY, "mine"), pair("a (replaced).txt", "theirs"), pair("a.txt", "new")]);
        // The move itself refuses, whatever was asked before it.
        assert_eq!(move_to_free(dir.path(), COPY, "a.txt").unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(files(dir.path()).len(), 3);
    }

    #[test]
    fn an_original_changed_since_it_was_shown_is_left() {
        let dir = folder(&[("a.txt", "theirs"), (COPY, "mine")]);
        let c = told(&dir, COPY, "a.txt");
        std::fs::write(dir.path().join("a.txt"), "theirs, and more").unwrap();
        let said = "a.txt has changed since it was shown";
        assert_eq!(take_place(dir.path(), &c).unwrap_err().to_string(), said);
        // Changed while it is moved: it goes back.
        let c = told(&dir, COPY, "a.txt");
        let change = || std::fs::write(dir.path().join("a (replaced).txt"), "theirs, once more").unwrap();
        assert_eq!(settle(dir.path(), &c, change).unwrap_err().to_string(), said);
        assert_eq!(files(dir.path()), [pair(COPY, "mine"), pair("a.txt", "theirs, once more")]);
        // Shown again, it is the one shown.
        take_place(dir.path(), &told(&dir, COPY, "a.txt")).unwrap();
        assert_eq!(files(dir.path())[1], pair("a.txt", "mine"));
    }

    #[test]
    fn a_stop_between_the_moves_is_finished_by_keeping_the_copy_again() {
        let dir = folder(&[("a.txt", "theirs"), (COPY, "mine")]);
        let c = told(&dir, COPY, "a.txt");
        let stop = std::panic::AssertUnwindSafe(|| settle(dir.path(), &c, || panic!("the app ends here")));
        assert!(std::panic::catch_unwind(stop).is_err());
        assert_eq!(files(dir.path()), [pair(COPY, "mine"), pair("a (replaced).txt", "theirs")]);
        // The service followed the original to its new name.
        let c = told(&dir, COPY, "a (replaced).txt");
        assert_eq!(take_place(dir.path(), &c).unwrap(), "a (replaced).txt");
        assert_eq!(files(dir.path()), [pair("a (replaced).txt", "theirs"), pair("a.txt", "mine")]);
        // A file the person named so is an original like any other.
        assert!(!was_moved_aside("b (replaced).txt", "a.txt"));
        assert!(was_moved_aside("Docs/a (replaced 12).txt", "Docs/a.txt"));
    }

    #[test]
    fn keep_both_takes_the_first_free_name() {
        let dir = folder(&[("a.txt", "theirs"), (COPY, "mine"), ("a (pc).txt", "older")]);
        let c = told(&dir, COPY, "a.txt");
        assert_eq!(keep_both(dir.path(), &c).unwrap(), "a (pc 2).txt");
        assert!(keep_both(dir.path(), &c).is_err());
        assert_eq!(
            files(dir.path()),
            [pair("a (pc 2).txt", "mine"), pair("a (pc).txt", "older"), pair("a.txt", "theirs")]
        );
    }

    #[test]
    fn keep_both_serves_a_folder_and_replaces_none() {
        let path = "Docs/Trip (conflict pc, 2026-12-04 09.12.05)";
        let inside = format!("{path}/Day 1/a.txt");
        let dir = folder(&[(&inside, "mine"), ("Docs/Trip/a.txt", "theirs")]);
        // An empty folder has the name: a rename would take its place.
        std::fs::create_dir(dir.path().join("Docs/Trip (pc)")).unwrap();
        let c = read(dir.path(), path, &[]).unwrap();
        assert_eq!(keep_both(dir.path(), &c).unwrap(), "Docs/Trip (pc 2)");
        assert!(std::fs::read_dir(dir.path().join("Docs/Trip (pc)")).unwrap().next().is_none());
        assert_eq!(
            files(dir.path()),
            [pair("Docs/Trip (pc 2)/Day 1/a.txt", "mine"), pair("Docs/Trip/a.txt", "theirs")]
        );
        let again = keep_both(dir.path(), &c).unwrap_err().to_string();
        assert_eq!(again, "Trip (conflict pc, 2026-12-04 09.12.05) is not there");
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
        let aside = take_place(dir.path(), &told(&dir, &path, &original)).unwrap();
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
        let aside = take_place(dir.path(), &told(&dir, path, "Docs.v2/Report.docx")).unwrap();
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
        let aside = take_place(dir.path(), &told(&dir, path, "N\u{f6}tes.md")).unwrap();
        assert_eq!(aside, "N\u{f6}tes (replaced).md");
        assert_eq!(std::fs::read_to_string(dir.path().join("N\u{f6}tes.md")).unwrap(), "mine");
    }

    #[test]
    fn what_cannot_be_done_leaves_every_file() {
        let path = "a (conflict pc, 2026-12-04 09.12.05).txt";
        // The copy is gone: the original stays where it is.
        let dir = folder(&[("a.txt", "theirs")]);
        assert!(take_place(dir.path(), &told(&dir, path, "a.txt")).is_err());
        assert_eq!(files(dir.path()), [pair("a.txt", "theirs")]);
        // A folder took the original's name: neither is touched.
        let dir = folder(&[("a.txt/inside.txt", "in a folder"), (path, "mine")]);
        assert!(take_place(dir.path(), &told(&dir, path, "a.txt")).is_err());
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
        let done = take_place(dir.path(), &told(&dir, path, "a.txt"));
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
