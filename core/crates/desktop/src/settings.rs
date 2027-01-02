//! The app's own settings: one explicit value each, saved whole in the
//! app's config folder (settings.json). Transfer limits live in the
//! service (it applies them); the app keeps what it shows and sends them
//! with the `limits` request.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::protocol::Limit;
use crate::saved::{self, SavedError};

/// Everything the app's Settings show beside the account.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Settings {
    /// Start the app and the service when the person signs in to the
    /// computer.
    pub start_at_login: bool,
    /// Show the system's notifications (conflicts, attention).
    pub notifications: bool,
    /// Upload rate.
    pub upload: Limit,
    /// Download rate.
    pub download: Limit,
}

impl Settings {
    /// A new install's settings, as Dropbox and OneDrive start: at login,
    /// with notifications, no limits.
    pub fn first() -> Settings {
        Settings { start_at_login: true, notifications: true, upload: Limit::None, download: Limit::None }
    }
}

/// The settings file in `config` (the app's config folder).
pub fn path(config: &Path) -> PathBuf {
    config.join("settings.json")
}

/// The saved settings, or a new install's when none are saved yet.
pub fn load(config: &Path) -> Result<Settings, SavedError> {
    Ok(saved::load(&path(config))?.unwrap_or_else(Settings::first))
}

/// Saves the settings whole.
pub fn save(config: &Path, settings: &Settings) -> Result<(), SavedError> {
    saved::save(&path(config), settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_install_has_the_first_settings_and_saved_ones_come_back() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load(dir.path()).unwrap(), Settings::first());
        let mine = Settings {
            start_at_login: false,
            notifications: false,
            upload: Limit::rate(512).unwrap(),
            download: Limit::None,
        };
        save(dir.path(), &mine).unwrap();
        assert_eq!(load(dir.path()).unwrap(), mine);
        assert!(!dir.path().join("settings.tmp").exists());
    }

    #[test]
    fn a_damaged_file_is_an_error_not_the_first_settings() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(path(dir.path()), b"{").unwrap();
        assert!(load(dir.path()).is_err());
    }

    #[test]
    fn a_zero_rate_is_no_limit_rather_than_a_stop() {
        assert_eq!(Limit::rate(0), None);
    }
}
