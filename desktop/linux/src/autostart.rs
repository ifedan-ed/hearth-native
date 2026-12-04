//! Start at login: the XDG autostart entry
//! (`$XDG_CONFIG_HOME/autostart/com.danvics.hearth.desktop.desktop`),
//! written when the setting is on and removed when it is off. The entry
//! starts the app in the background (`--background`: the tray, no
//! window); the app starts each account's service. Inside a Flatpak the
//! background portal's RequestBackground takes this entry's place (with
//! the Flatpak, later).

use std::path::{Path, PathBuf};

use crate::config::APP_ID;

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
