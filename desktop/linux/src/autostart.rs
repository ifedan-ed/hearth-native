//! Start at login, made to match the setting at every start of the app
//! and whenever it is changed ([`apply`]):
//!
//! - Installed on the system (deb, AppImage, a build): the XDG autostart
//!   entry (`$XDG_CONFIG_HOME/autostart/com.danvics.hearth.desktop.desktop`),
//!   written when the setting is on and removed when it is off.
//! - In the Flatpak (the sandbox's `/.flatpak-info` is there): the
//!   background portal's RequestBackground with `autostart` set to the
//!   setting. The sandbox's config folder is not the desktop's, so an
//!   entry written there would never be read.
//!
//! Either way the app starts in the background (`--background`: the tray,
//! no window), and the app starts each account's service.

use std::path::{Path, PathBuf};

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::config::APP_ID;

/// Whether the app runs in a Flatpak sandbox.
pub(crate) fn in_flatpak() -> bool {
    Path::new("/.flatpak-info").exists()
}

/// Makes start at login match `on`, the way this installation needs.
pub(crate) fn apply(on: bool) -> Result<(), String> {
    if in_flatpak() {
        request_background(on)
    } else {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        set(&glib::user_config_dir(), &exe, on).map_err(|e| e.to_string())
    }
}

/// Asks the background portal to start the app at login (or not). The
/// portal asks the person once and remembers the answer; asking again
/// with the same choice changes nothing. Its answer comes later as a
/// signal the app does not need: a refusal leaves the app as it was.
fn request_background(on: bool) -> Result<(), String> {
    let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).map_err(|e| e.to_string())?;
    let options = glib::VariantDict::new(None);
    options.insert("reason", "Sync your Hearth folder");
    options.insert("autostart", on);
    options.insert("commandline", vec!["hearth-desktop".to_string(), "--background".to_string()]);
    let args = glib::Variant::tuple_from_iter(["".to_variant(), options.end()]);
    bus.call_sync(
        Some("org.freedesktop.portal.Desktop"),
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.Background",
        "RequestBackground",
        Some(&args),
        None,
        gio::DBusCallFlags::NONE,
        5_000,
        gio::Cancellable::NONE,
    )
    .map(drop)
    .map_err(|e| e.to_string())
}

/// The entry's file.
pub(crate) fn entry_path(config_home: &Path) -> PathBuf {
    config_home.join("autostart").join(format!("{APP_ID}.desktop"))
}

/// The entry for the app at `exe`.
pub(crate) fn entry(exe: &Path) -> String {
    // The Exec key quotes the path (spaces), with `"`, `\`, `` ` `` and `$`
    // escaped as the Desktop Entry specification asks.
    let quoted: String = exe
        .display()
        .to_string()
        .chars()
        .flat_map(|c| match c {
            '"' | '\\' | '`' | '$' => vec!['\\', c],
            c => vec![c],
        })
        .collect();
    format!(
        "[Desktop Entry]\nType=Application\nName=Hearth\nIcon={APP_ID}\nExec=\"{quoted}\" --background\n\
         X-GNOME-Autostart-enabled=true\nNoDisplay=true\n"
    )
}

/// Writes or removes the entry so it matches `on`.
pub(crate) fn set(config_home: &Path, exe: &Path, on: bool) -> std::io::Result<()> {
    let path = entry_path(config_home);
    if on {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&path, entry(exe))
    } else {
        match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_entry_starts_the_app_in_the_background() {
        let e = entry(Path::new("/opt/Hearth Desktop/hearth-desktop"));
        assert!(e.contains("Exec=\"/opt/Hearth Desktop/hearth-desktop\" --background\n"), "{e}");
        assert!(e.contains(&format!("Icon={APP_ID}")));
        assert!(entry(Path::new("/a$b")).contains("Exec=\"/a\\$b\""));
    }

    #[test]
    fn the_setting_writes_and_removes_the_entry() {
        let dir = tempfile::tempdir().unwrap();
        let exe = Path::new("/usr/bin/hearth-desktop");
        set(dir.path(), exe, true).unwrap();
        assert!(entry_path(dir.path()).exists());
        set(dir.path(), exe, false).unwrap();
        assert!(!entry_path(dir.path()).exists());
        // Off when it is already off is no error.
        set(dir.path(), exe, false).unwrap();
    }
}
