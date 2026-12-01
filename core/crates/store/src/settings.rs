//! The person's choices on this device, for this account: one row per
//! setting, as text. They live in the account's store, so the app and its
//! extensions read the same ones, and signing out (which deletes the
//! store) forgets them with the rest of the account.

use super::{Error, Store};
use rusqlite::{OptionalExtension, params};

impl Store {
    /// A setting's text, if it was ever set.
    pub fn setting(&self, name: &str) -> Result<Option<String>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached("SELECT value FROM settings WHERE name = ?1")?;
        Ok(st.query_row([name], |r| r.get(0)).optional()?)
    }

    /// Sets a setting.
    pub fn set_setting(&self, name: &str, value: &str) -> Result<(), Error> {
        self.conn().execute(
            "INSERT INTO settings (name, value) VALUES (?1, ?2) ON CONFLICT (name) DO UPDATE SET value = excluded.value",
            params![name, value],
        )?;
        Ok(())
    }
}
