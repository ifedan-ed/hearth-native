//! The few words and numbers the screens show, from what the service
//! said: pure functions, so each is tested once and every screen says the
//! same thing the same way. Sizes are GLib's own (`g_format_size`, the
//! units GNOME's Files shows).

use hearth_core_desktop::protocol::{ActivityKind, Direction, Limit};
use hearth_core_desktop::tray::TrayState;

/// When something happened, from `now` (both seconds since 1970):
/// "Just now", "5 min ago", "3 h ago", "Yesterday", then the date.
pub(crate) fn ago(now: i64, at: i64) -> String {
    let secs = (now - at).max(0);
    match secs {
        0..60 => "Just now".into(),
        60..3_600 => format!("{} min ago", secs / 60),
        3_600..86_400 => format!("{} h ago", secs / 3_600),
        86_400..172_800 => "Yesterday".into(),
        _ => gtk::glib::DateTime::from_unix_local(at)
            .and_then(|d| d.format("%-d %b"))
            .map(|s| s.to_string())
            .unwrap_or_default(),
    }
}

/// What a finished operation did, as a word.
pub(crate) fn kind(kind: ActivityKind) -> &'static str {
    match kind {
        ActivityKind::Uploaded => "Uploaded",
        ActivityKind::Downloaded => "Downloaded",
        ActivityKind::Removed => "Removed",
        ActivityKind::Moved => "Moved",
        ActivityKind::Conflict => "Conflict copy",
    }
}

/// The icon of a finished operation (the app's own, design/icons.json).
pub(crate) fn kind_icon(kind: ActivityKind) -> &'static str {
    match kind {
        ActivityKind::Uploaded => "hearth-upload-symbolic",
        ActivityKind::Downloaded => "hearth-download-symbolic",
        ActivityKind::Removed => "hearth-removed-symbolic",
        ActivityKind::Moved => "hearth-moved-symbolic",
        ActivityKind::Conflict => "hearth-conflict-symbolic",
    }
}

/// The icon of a transfer's direction.
pub(crate) fn direction_icon(direction: Direction) -> &'static str {
    match direction {
        Direction::Up => "hearth-upload-symbolic",
        Direction::Down => "hearth-download-symbolic",
    }
}

/// The icon of a tray state, in the panel and (as a file) in the tray.
pub(crate) fn state_icon(state: TrayState) -> &'static str {
    match state {
        TrayState::SignedOut => "hearth-signed-out",
        TrayState::NotRunning => "hearth-not-running",
        TrayState::Attention => "hearth-attention",
        TrayState::Paused => "hearth-paused",
        TrayState::Offline => "hearth-offline",
        TrayState::Syncing => "hearth-syncing",
        TrayState::UpToDate => "hearth-up-to-date",
    }
}

/// A path from the synced folder split into its name and its folder
/// ("Hearth" for the top: the folder's own name in the person's words).
pub(crate) fn split(path: &str) -> (&str, &str) {
    match path.rsplit_once('/') {
        Some((folder, name)) => (name, folder),
        None => (path, "Hearth"),
    }
}

/// A transfer's progress: "1.2 MB of 4.2 MB".
pub(crate) fn progress(done: u64, size: u64) -> String {
    format!("{} of {}", size_text(done), size_text(size))
}

/// A size as GNOME writes it ("4.2 MB").
pub(crate) fn size_text(bytes: u64) -> String {
    gtk::glib::format_size(bytes).to_string()
}

/// A transfer's progress as a fraction for its bar (0 for an empty file).
pub(crate) fn fraction(done: u64, size: u64) -> f64 {
    if size == 0 { 0.0 } else { (done as f64 / size as f64).clamp(0.0, 1.0) }
}

/// A folder as the person reads it: the home folder as `~`.
pub(crate) fn folder_shown(folder: &str, home: &str) -> String {
    match folder.strip_prefix(home) {
        Some(rest) if !home.is_empty() && (rest.is_empty() || rest.starts_with('/')) => format!("~{rest}"),
        _ => folder.to_string(),
    }
}

/// A count with its noun: "1 item", "1,204 items".
pub(crate) fn count(n: u64, one: &str, many: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{} {many}", grouped(n)) }
}

/// A number with thousands grouped by commas ("4,812").
pub(crate) fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// A limit as the spin row's number: 0 for none.
pub(crate) fn limit_kib(limit: Limit) -> u32 {
    match limit {
        Limit::None => 0,
        Limit::Rate { kib_per_second } => kib_per_second,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_read_as_a_person_says_them() {
        let now = 1_800_000_000;
        assert_eq!(ago(now, now - 20), "Just now");
        assert_eq!(ago(now, now - 5 * 60), "5 min ago");
        assert_eq!(ago(now, now - 3 * 3600 - 10), "3 h ago");
        assert_eq!(ago(now, now - 30 * 3600), "Yesterday");
        assert!(!ago(now, now - 10 * 86_400).is_empty());
        // A clock that moved back is "just now", never a negative time.
        assert_eq!(ago(now, now + 30), "Just now");
    }

    #[test]
    fn paths_split_into_name_and_folder() {
        assert_eq!(split("Photos/Lagos/IMG_1.HEIC"), ("IMG_1.HEIC", "Photos/Lagos"));
        assert_eq!(split("notes.md"), ("notes.md", "Hearth"));
    }

    #[test]
    fn progress_and_fraction() {
        assert_eq!(fraction(5, 10), 0.5);
        assert_eq!(fraction(5, 0), 0.0);
        assert_eq!(fraction(20, 10), 1.0);
        assert!(progress(1_200_000, 4_200_000).contains(" of "));
    }

    #[test]
    fn the_home_folder_is_a_tilde() {
        assert_eq!(folder_shown("/home/ada/Hearth", "/home/ada"), "~/Hearth");
        assert_eq!(folder_shown("/home/adam/Hearth", "/home/ada"), "/home/adam/Hearth");
        assert_eq!(folder_shown("/srv/Hearth", "/home/ada"), "/srv/Hearth");
    }

    #[test]
    fn counts_are_grouped() {
        assert_eq!(count(1, "item", "items"), "1 item");
        assert_eq!(count(1_204, "item", "items"), "1,204 items");
        assert_eq!(grouped(4_812_000), "4,812,000");
        assert_eq!(grouped(999), "999");
    }

    #[test]
    fn a_limit_is_its_rate_or_zero() {
        assert_eq!(limit_kib(Limit::None), 0);
        assert_eq!(limit_kib(Limit::Rate { kib_per_second: 512 }), 512);
    }

    #[test]
    fn every_state_and_kind_has_an_icon_in_the_resources() {
        let have = |name: &str| {
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("data/icons/scalable/actions")
                .join(format!("{}-symbolic.svg", name.trim_end_matches("-symbolic")))
                .exists()
        };
        use TrayState::*;
        for s in [SignedOut, NotRunning, Attention, Paused, Offline, Syncing, UpToDate] {
            assert!(have(state_icon(s)), "{s:?}");
        }
        use ActivityKind::*;
        for k in [Uploaded, Downloaded, Removed, Moved, Conflict] {
            assert!(have(kind_icon(k)), "{k:?}");
        }
    }
}
