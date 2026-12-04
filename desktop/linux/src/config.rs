//! Where the app keeps its state and which sync service it runs.
//!
//! - The app's folder is `$XDG_CONFIG_HOME/hearth-desktop` (accounts.json,
//!   settings.json, server.json, and each account's service home under
//!   accounts/<id>, as hearth-core-desktop lays them out).
//! - The sync service's program is named once: a release build runs the
//!   `hearth-sync` installed beside the app (the same folder as the
//!   `hearth-desktop` file: /usr/bin in the deb, /app/bin in the Flatpak,
//!   the AppImage's usr/bin). A build with the `test-seams` feature (the
//!   lane, the tests, development) runs the program HEARTH_SYNC_PROGRAM
//!   names instead, and only that: it is required there, never guessed.

use std::path::PathBuf;

use hearth_core_desktop::service::Program;

/// The app's id (the .desktop file, D-Bus, the metainfo, the icons).
pub(crate) const APP_ID: &str = "com.danvics.hearth.desktop";

/// The app's own folder.
pub(crate) fn config_dir() -> PathBuf {
    gtk::glib::user_config_dir().join("hearth-desktop")
}

/// The sync service's program.
#[cfg(not(feature = "test-seams"))]
pub(crate) fn program() -> Result<Program, String> {
    let exe = std::env::current_exe().map_err(|e| format!("the app's own file cannot be found: {e}"))?;
    let dir = exe.parent().ok_or("the app's file has no folder")?;
    Ok(Program { path: dir.join("hearth-sync") })
}

/// The sync service's program: HEARTH_SYNC_PROGRAM, in a test build.
#[cfg(feature = "test-seams")]
pub(crate) fn program() -> Result<Program, String> {
    std::env::var_os("HEARTH_SYNC_PROGRAM")
        .map(|p| Program { path: PathBuf::from(p) })
        .ok_or_else(|| "HEARTH_SYNC_PROGRAM is not set (a test-seams build runs the program it names)".into())
}
