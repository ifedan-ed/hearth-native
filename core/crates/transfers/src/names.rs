//! Conflict copies' names, in the sync engine's form (docs/sync.md 3.5.1
//! in Hearth): `<stem> (conflict <device>, <yyyy-MM-dd HH.mm.ss>)<.ext>`,
//! the stem shortened (never the extension or the marker) until the name
//! fits Hearth's 250 bytes. The time is UTC: the core has no time zone
//! of its own, and a name made on two devices must not depend on theirs.

/// Hearth's longest name, in bytes.
const MAX_NAME: usize = 250;

/// The conflict copy's name of `original`, made on `device` at
/// `at_ms` (Unix milliseconds).
pub fn conflict_name(original: &str, device: &str, at_ms: i64) -> String {
    let (stem, ext) = split_extension(original);
    let marker = format!(" (conflict {}, {})", label(device), stamp(at_ms));
    let mut stem = stem.to_string();
    while stem.len() + marker.len() + ext.len() > MAX_NAME && !stem.is_empty() {
        stem.pop();
    }
    format!("{stem}{marker}{ext}")
}

/// `a.tar.gz` -> (`a.tar`, `.gz`); `.profile` and `noext` have none.
fn split_extension(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    }
}

/// The device's name as it may stand in a file name: no separators,
/// brackets or commas (they would break the marker), at most 40 bytes.
fn label(device: &str) -> String {
    let mut out: String = device
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '/' | '\\' | '(' | ')' | ',' | ':'))
        .collect::<String>()
        .trim()
        .to_string();
    while out.len() > 40 {
        out.pop();
    }
    if out.is_empty() { "device".into() } else { out }
}

/// `yyyy-MM-dd HH.mm.ss`, UTC.
fn stamp(at_ms: i64) -> String {
    let t =
        time::OffsetDateTime::from_unix_timestamp(at_ms.div_euclid(1000)).unwrap_or(time::OffsetDateTime::UNIX_EPOCH);
    format!(
        "{:04}-{:02}-{:02} {:02}.{:02}.{:02}",
        t.year(),
        u8::from(t.month()),
        t.day(),
        t.hour(),
        t.minute(),
        t.second()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_keep_the_extension_and_fit() {
        // 2026-11-28 10:30:05 UTC
        let at = 1_795_861_805_000;
        assert_eq!(
            conflict_name("Budget.xlsx", "Ada's iPhone", at),
            "Budget (conflict Ada's iPhone, 2026-11-28 10.30.05).xlsx"
        );
        assert_eq!(conflict_name("notes", "a/b(c)", at), "notes (conflict abc, 2026-11-28 10.30.05)");
        let long = conflict_name(&format!("{}.txt", "a".repeat(300)), "D", at);
        assert!(long.len() <= MAX_NAME && long.ends_with(").txt"));
    }
}
