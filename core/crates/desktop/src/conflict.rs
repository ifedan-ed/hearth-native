//! Conflict copies as the apps show and settle them.
//!
//! The engine names a conflict copy (hearth-sync's model, name.rs, after
//! sync.md 3.5.1) `<stem> (conflict <device>, <yyyy-MM-dd HH.mm.ss>)<.ext>`,
//! with ` n` before the bracket for the n-th copy of the same moment. The
//! service lists the copies' paths; this module reads one back into the
//! original's name, the device and the time the apps show, and names the
//! files for the two ways of settling it:
//!
//! - Keep this copy: the original goes to the OS's trash and the copy
//!   takes the original's name ([`Copy::original`]).
//! - Keep both: the copy loses its conflict marker and keeps the device's
//!   name, `<stem> (<device>)<.ext>` ([`Copy::kept_name`]), so it is an
//!   ordinary file beside the original.
//!
//! The reading is the engine's parse_conflict_name, kept equal by the
//! tests below (the same names as the engine's own tests); it becomes a
//! re-export when hearth-sync publishes its model for the apps.

/// A conflict copy's path taken apart.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Copy {
    /// The copy's path, from the synced folder (names joined by `/`).
    pub path: String,
    /// The folder it is in, from the synced folder; empty at the top.
    pub folder: String,
    /// The original's name (the stem may have been shortened to fit).
    pub original: String,
    /// The device that made the copy, as it is in the name.
    pub device: String,
    /// When the copy's content was last changed, `yyyy-MM-dd HH:mm`, the
    /// device's local time.
    pub when: String,
}

impl Copy {
    /// Reads a conflict copy's path; `None` when the name is not one.
    pub fn parse(path: &str) -> Option<Copy> {
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
        let open = name.rfind(" (conflict ")?;
        let close = open + name[open..].find(')')?;
        let inner = &name[open + " (conflict ".len()..close];
        let ext = &name[close + 1..];
        if !ext.is_empty() && !ext.starts_with('.') {
            return None;
        }
        let (device, when) = inner.rsplit_once(", ")?;
        // The stamp is 19 characters; an optional " n" follows.
        if when.len() < 19 || !when.is_char_boundary(19) {
            return None;
        }
        let (stamp, number) = when.split_at(19);
        if !is_stamp(stamp) || !is_number(number) {
            return None;
        }
        Some(Copy {
            path: path.to_string(),
            folder: folder.to_string(),
            original: format!("{}{ext}", &name[..open]),
            device: device.to_string(),
            // "2026-11-25 15.03.22" -> "2026-11-25 15:03": the seconds are
            // there only to keep copies' names apart.
            when: format!("{}:{}", &stamp[..13], &stamp[14..16]),
        })
    }

    /// The original's path, from the synced folder.
    pub fn original_path(&self) -> String {
        join(&self.folder, &self.original)
    }

    /// The name the copy takes when both are kept: `<stem> (<device>)<.ext>`,
    /// or with ` 2`, ` 3`... inside the bracket when `taken` says the name
    /// is already used in the folder.
    pub fn kept_name(&self, taken: impl Fn(&str) -> bool) -> String {
        let (stem, ext) = split_extension(&self.original);
        (1..)
            .map(|n| match n {
                1 => format!("{stem} ({}){ext}", self.device),
                n => format!("{stem} ({} {n}){ext}", self.device),
            })
            .find(|name| !taken(name))
            .unwrap_or_default()
    }
}

/// `folder/name`, or `name` at the top.
fn join(folder: &str, name: &str) -> String {
    if folder.is_empty() { name.to_string() } else { format!("{folder}/{name}") }
}

/// The engine's split: the extension from the last dot when that dot is
/// neither the first nor the last character.
fn split_extension(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if i > 0 && i + 1 < name.len() => (&name[..i], &name[i..]),
        _ => (name, ""),
    }
}

/// Whether `s` has the shape `yyyy-MM-dd HH.mm.ss`.
fn is_stamp(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 19
        && b.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            10 => *c == b' ',
            13 | 16 => *c == b'.',
            _ => c.is_ascii_digit(),
        })
}

/// Empty, or ` n` with n >= 2 and no leading zero.
fn is_number(s: &str) -> bool {
    if s.is_empty() {
        return true;
    }
    let Some(digits) = s.strip_prefix(' ') else { return false };
    !digits.starts_with('0') && digits.parse::<u32>().is_ok_and(|n| n >= 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_is_read_back_into_its_original_device_and_time() {
        let c = Copy::parse("Documents/Budget (conflict Daniels-Laptop, 2026-11-25 15.03.22).xlsx").unwrap();
        assert_eq!(c.folder, "Documents");
        assert_eq!(c.original, "Budget.xlsx");
        assert_eq!(c.original_path(), "Documents/Budget.xlsx");
        assert_eq!(c.device, "Daniels-Laptop");
        assert_eq!(c.when, "2026-11-25 15:03");
    }

    #[test]
    fn numbered_copies_names_without_an_extension_and_at_the_top_are_read() {
        let c = Copy::parse("notes (conflict desk, 2026-01-02 03.04.05 2)").unwrap();
        assert_eq!((c.folder.as_str(), c.original.as_str()), ("", "notes"));
        assert_eq!(c.original_path(), "notes");
    }

    #[test]
    fn names_that_are_not_copies_are_refused() {
        for name in [
            "Budget.xlsx",
            "a (conflict x, 2026-11-25 15:03:22).txt",
            "a (conflict x, 2026-11-25 15.03.22 1).txt",
            "a (conflict x, 2026-11-25 15.03.22 02).txt",
            "a (conflict x 2026-11-25 15.03.22).txt",
            "a (conflict x, 2026-11-25 15.03.22)txt",
        ] {
            assert_eq!(Copy::parse(name), None, "{name}");
        }
    }

    #[test]
    fn keeping_both_names_the_copy_after_its_device() {
        let c = Copy::parse("Projects/roadmap (conflict desktop, 2026-12-03 17.40.00).md").unwrap();
        assert_eq!(c.kept_name(|_| false), "roadmap (desktop).md");
        assert_eq!(c.kept_name(|n| n == "roadmap (desktop).md"), "roadmap (desktop 2).md");
    }
}
