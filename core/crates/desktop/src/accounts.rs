//! The accounts this app connected. Each is one service: one Hearth
//! server, one person, one synced folder, one device, and the service's
//! own home folder (its settings, state and control socket), under the
//! app's config folder at `accounts/<id>`.
//!
//! The list is the app's (accounts.json); everything about syncing is the
//! service's, in its home. Removing an account here comes after the
//! service has disconnected the device.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::link::Endpoint;
use crate::saved::{self, SavedError};

/// One connected account.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Account {
    /// The app's id for it: names the service's home and its pipe.
    pub id: String,
    /// The server's address, as the person typed it and Hearth confirmed.
    pub server: String,
    /// The username the device was connected as.
    pub user: String,
    /// The device's name as Hearth keeps it.
    pub device: String,
    /// The synced folder (a string: UniFFI has no path type, and the
    /// apps hold folders as their OS's strings).
    pub folder: String,
}

/// The app's accounts, in `config`.
#[derive(Clone, Debug)]
pub struct Accounts {
    config: PathBuf,
    list: Vec<Account>,
}

impl Accounts {
    /// Reads the saved list (none when nothing is saved yet).
    pub fn load(config: &Path) -> Result<Accounts, SavedError> {
        let list = saved::load(&Self::file(config))?.unwrap_or_default();
        Ok(Accounts { config: config.to_path_buf(), list })
    }

    fn file(config: &Path) -> PathBuf {
        config.join("accounts.json")
    }

    /// The accounts, in the order they were added.
    pub fn list(&self) -> &[Account] {
        &self.list
    }

    /// The service home of account `id`.
    pub fn home(&self, id: &str) -> PathBuf {
        self.config.join("accounts").join(id)
    }

    /// Where account `id`'s service listens.
    pub fn endpoint(&self, id: &str) -> Endpoint {
        Endpoint::for_account(&self.home(id), id)
    }

    /// A new account's id: `a` and the next number not taken, so ids are
    /// short (they name a pipe) and never reused while the list holds
    /// them.
    pub fn next_id(&self) -> String {
        let taken = |n: usize| self.list.iter().any(|a| a.id == format!("a{n}"));
        let n = (1..).find(|n| !taken(*n)).unwrap_or(1);
        format!("a{n}")
    }

    /// Adds an account (replacing one of the same id) and saves the list.
    pub fn add(&mut self, account: Account) -> Result<(), SavedError> {
        self.list.retain(|a| a.id != account.id);
        self.list.push(account);
        saved::save(&Self::file(&self.config), &self.list)
    }

    /// Removes account `id` and saves the list. The service's home is
    /// the service's to remove (its `disconnect`).
    pub fn remove(&mut self, id: &str) -> Result<(), SavedError> {
        self.list.retain(|a| a.id != id);
        saved::save(&Self::file(&self.config), &self.list)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(id: &str) -> Account {
        Account {
            id: id.into(),
            server: "https://hearth.example".into(),
            user: "ada".into(),
            device: "d_1".into(),
            folder: "/home/ada/Hearth".into(),
        }
    }

    #[test]
    fn accounts_are_kept_across_loads_and_ids_are_not_reused_while_held() {
        let dir = tempfile::tempdir().unwrap();
        let mut accounts = Accounts::load(dir.path()).unwrap();
        assert!(accounts.list().is_empty());
        assert_eq!(accounts.next_id(), "a1");
        accounts.add(account("a1")).unwrap();
        accounts.add(account("a2")).unwrap();
        accounts.remove("a1").unwrap();
        let again = Accounts::load(dir.path()).unwrap();
        assert_eq!(again.list(), &[account("a2")]);
        assert_eq!(again.next_id(), "a1");
        assert_eq!(again.home("a2"), dir.path().join("accounts").join("a2"));
    }
}
