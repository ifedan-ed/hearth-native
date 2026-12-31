//! The system's own accounts for Hearth's contacts, calendars and tasks.
//!
//! Each is reached with an app password made for this device from the
//! app's session (never the person's password), so it can be revoked on
//! its own: Android's sync adapters keep it in the system account
//! (DavAccount), Apple's platforms receive it inside a configuration
//! profile that Safari or System Settings installs (DavProfile).

use super::Session;
use hearth_core_api::{Error, types};

/// An app password for the device's CardDAV and CalDAV account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DavAccount {
    /// The app password's id (to check and revoke it).
    pub id: i64,
    /// The DAV root (`https://hearth.example/remote.php/dav/`).
    pub dav_url: String,
    /// The login name.
    pub username: String,
    /// The app password, shown once.
    pub password: String,
}

/// An Apple configuration profile waiting to be downloaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DavProfile {
    /// The app password inside it.
    pub id: i64,
    /// The one-time download address, opened in Safari (iOS) or fetched
    /// and opened by the Mac app.
    pub url: String,
    /// Seconds it waits to be opened.
    pub expires_in: u64,
}

/// A Hearth Mail mailbox the profile may carry, as an Exchange account
/// in the system's Mail app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileMailbox {
    /// The mailbox's id in Hearth's Mail.
    pub id: i64,
    /// Its address (also its sign-in name on Hearth Mail).
    pub address: String,
    /// Ticked at first: the person's own mailbox.
    pub chosen: bool,
}

/// An app password's state as Hearth reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DavAccountState {
    /// Revoked (here or on the web) or never made.
    Gone,
    /// It works, and no client has signed in with it yet.
    Unused,
    /// A client has signed in with it.
    Used,
}

impl Session {
    /// Makes the app password of the device's system account.
    pub async fn dav_account(&self, device: &str) -> Result<DavAccount, Error> {
        let r = self.api().native_dav_account_create(&types::DavDeviceInputBody { device: device_name(device) }).await;
        let a = self.guard(r)?;
        Ok(DavAccount { id: a.id, dav_url: a.dav_url, username: a.login_name, password: a.password })
    }

    /// The Hearth Mail mailboxes a profile may carry (none when Hearth
    /// has mail in profiles switched off).
    pub async fn dav_profile_mailboxes(&self) -> Result<Vec<ProfileMailbox>, Error> {
        let r = self.api().native_dav_profile_mailboxes().await;
        let out = self.guard(r)?;
        Ok(out
            .mailboxes
            .into_iter()
            .map(|m| ProfileMailbox { id: m.id, address: m.address, chosen: m.chosen })
            .collect())
    }

    /// Makes the app password of a configuration profile and the
    /// profile's one-time address; each of `mailboxes` (ids from
    /// `dav_profile_mailboxes`) goes into the profile as a mail account.
    pub async fn dav_profile(&self, device: &str, mailboxes: &[i64]) -> Result<DavProfile, Error> {
        let r = self
            .api()
            .native_dav_profile(&types::DavProfileInputBody {
                device: device_name(device),
                mailboxes: (!mailboxes.is_empty()).then(|| mailboxes.to_vec()),
            })
            .await;
        let p = self.guard(r)?;
        Ok(DavProfile { id: p.id, url: p.url, expires_in: p.expires_in.max(0) as u64 })
    }

    /// Whether the app password still works (it may have been revoked on
    /// the web).
    pub async fn dav_account_exists(&self, id: i64) -> Result<bool, Error> {
        match self.api().native_dav_account(id).await {
            Ok(_) => Ok(true),
            Err(Error::Api { status: 404, .. }) => Ok(false),
            Err(e) => self.guard(Err(e)),
        }
    }

    /// Whether the app password still works and whether a client has
    /// used it yet (Hearth's lastUsedAt): an Apple profile's password is
    /// first used when the device has installed the profile and its
    /// Contacts or Calendar reached Hearth, so "used" is the honest sign
    /// that the accounts are on the device.
    pub async fn dav_account_state(&self, id: i64) -> Result<DavAccountState, Error> {
        match self.api().native_dav_account(id).await {
            Ok(a) if a.last_used_at.is_some() => Ok(DavAccountState::Used),
            Ok(_) => Ok(DavAccountState::Unused),
            Err(Error::Api { status: 404, .. }) => Ok(DavAccountState::Gone),
            Err(e) => self.guard(Err(e)),
        }
    }

    /// Revokes the app password; one already gone is fine.
    pub async fn dav_account_revoke(&self, id: i64) -> Result<(), Error> {
        match self.api().native_dav_account_revoke(id).await {
            Ok(_) | Err(Error::Api { status: 404, .. }) => Ok(()),
            Err(e) => self.guard(Err(e)),
        }
    }
}

/// The device's name as Hearth takes it (1 to 40 characters).
fn device_name(d: &str) -> String {
    let t: String = d.trim().chars().take(40).collect();
    if t.is_empty() { "device".into() } else { t }
}
