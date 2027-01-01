//! The app's side of every account at once: the accounts list, the
//! service's program and the asks an app makes of each account's
//! service, as plain Rust for the Linux app (the Windows and Mac apps
//! reach the same through hearth-core-desktop-ffi's `Desktop`).
//!
//! Every call blocks (a status ask, a sign-in event): the app calls them
//! on a worker thread and hands the results to its UI thread. Nothing
//! here keeps a thread of its own.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use crate::SavedError;
use crate::accounts::{Account, Accounts};
use crate::connect::{Canceller, ConnectError, Connecting};
use crate::link::{self, Asked, LinkError};
use crate::protocol::{ConnectEvent, FolderLine, Limit, Reply, Request, StatusReport};
use crate::service::Program;
use crate::settings::{self, Settings};
use crate::tray::{self, Seen, TrayView};

/// Why a call did not do what was asked.
#[derive(Debug, thiserror::Error)]
pub enum HubError {
    /// The account's service is not running.
    #[error("not running")]
    NotRunning,
    /// The service refused, with its reason.
    #[error("{0}")]
    Refused(String),
    /// No account by that id.
    #[error("no such account")]
    NoAccount,
    /// The disk, the service's program or its answer failed.
    #[error("{0}")]
    Failed(String),
}

impl From<LinkError> for HubError {
    fn from(e: LinkError) -> Self {
        HubError::Failed(e.to_string())
    }
}

impl From<SavedError> for HubError {
    fn from(e: SavedError) -> Self {
        HubError::Failed(e.to_string())
    }
}

impl From<ConnectError> for HubError {
    fn from(e: ConnectError) -> Self {
        HubError::Failed(e.to_string())
    }
}

impl From<std::io::Error> for HubError {
    fn from(e: std::io::Error) -> Self {
        HubError::Failed(e.to_string())
    }
}

/// One account as the tray and the panel draw it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountStatus {
    /// The account.
    pub account: Account,
    /// Its icon state and label.
    pub tray: TrayView,
    /// The service's report; none while it is not running.
    pub report: Option<StatusReport>,
}

/// The app's accounts and the service's program.
pub struct Hub {
    config: PathBuf,
    program: Program,
    accounts: Mutex<Accounts>,
}

impl Hub {
    /// Opens the app's state in `config` (the OS's config folder for the
    /// app), with the sync service's program.
    pub fn open(config: &Path, program: Program) -> Result<Arc<Hub>, HubError> {
        let accounts = Accounts::load(config)?;
        Ok(Arc::new(Hub { config: config.to_path_buf(), program, accounts: Mutex::new(accounts) }))
    }

    /// The connected accounts.
    pub fn accounts(&self) -> Vec<Account> {
        self.held().list().to_vec()
    }

    /// Asks each account's service for its status.
    pub fn statuses(&self) -> Vec<AccountStatus> {
        self.accounts().into_iter().map(|a| self.status_of(a)).collect()
    }

    /// The folders selective sync offers for account `id`.
    pub fn folders(&self, id: &str) -> Result<Vec<FolderLine>, HubError> {
        match self.ask(id, &Request::Folders)? {
            Reply::Folders { folders } => Ok(folders),
            other => Err(unexpected(&other)),
        }
    }

    /// Asks account `id`'s service to do `request` (anything answered
    /// with "done"); the service's words come back.
    pub fn done(&self, id: &str, request: &Request) -> Result<String, HubError> {
        match self.ask(id, request)? {
            Reply::Done { text } => Ok(text),
            other => Err(unexpected(&other)),
        }
    }

    /// Sends the transfer limits to every account's service and keeps
    /// them in the settings. A service that is not running gets them
    /// from the settings when the app starts it.
    pub fn set_limits(&self, upload: Limit, download: Limit) -> Result<(), HubError> {
        let mut s = settings::load(&self.config)?;
        s.upload = upload;
        s.download = download;
        settings::save(&self.config, &s)?;
        for a in self.accounts() {
            match self.ask(&a.id, &Request::Limits { upload: upload.into(), download: download.into() }) {
                Ok(_) | Err(HubError::NotRunning) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    /// Starts account `id`'s service (after sign-in, or from "Not
    /// running"). The OS's login entry starts it otherwise.
    pub fn start_service(&self, id: &str) -> Result<(), HubError> {
        let home = self.home(id)?;
        // Not waited for: the service outlives the app. Its exit is
        // reaped by the OS once the app ends.
        drop(self.program.start(&home)?);
        Ok(())
    }

    /// The app's settings.
    pub fn settings(&self) -> Result<Settings, HubError> {
        Ok(settings::load(&self.config)?)
    }

    /// Saves the app's settings (the limits through [`Hub::set_limits`]).
    pub fn save_settings(&self, settings: &Settings) -> Result<(), HubError> {
        Ok(settings::save(&self.config, settings)?)
    }

    /// The last server signed in to, for the Server field (none before
    /// the first sign-in, or when its file cannot be read: the field is
    /// then empty, as on a first start).
    pub fn last_server(&self) -> Option<String> {
        crate::server::last(&self.config).ok().flatten()
    }

    /// Starts signing in to `server`, syncing `folder`, as `device_name`.
    pub fn sign_in(self: &Arc<Self>, server: &str, folder: &Path, device_name: &str) -> Result<SigningIn, HubError> {
        let (id, home) = {
            let held = self.held();
            let id = held.next_id();
            let home = held.home(&id);
            (id, home)
        };
        // The service syncs a folder that is there; the one offered
        // (Hearth in the person's home folder) is new on most computers.
        let made = !folder.exists();
        std::fs::create_dir_all(folder)?;
        let connecting = Connecting::start(&self.program, &home, server, folder, device_name)?;
        Ok(SigningIn {
            hub: Arc::clone(self),
            id,
            server: server.to_string(),
            folder: folder.display().to_string(),
            made,
            connecting: Some(connecting),
        })
    }

    /// Signs account `id` out: its service is stopped, the device
    /// disconnected on Hearth, the account removed. The folder stays.
    pub fn sign_out(&self, id: &str) -> Result<(), HubError> {
        self.stop_service(id)?;
        let home = self.home(id)?;
        let out = self.program.disconnect(&home).output()?;
        if !out.status.success() {
            return Err(HubError::Refused(String::from_utf8_lossy(&out.stderr).trim().to_string()));
        }
        Ok(self.held().remove(id)?)
    }

    /// Ends account `id`'s service and waits until it has ended (before a
    /// sign-out, and before the app's files are replaced or removed). One
    /// that is not running is ended already.
    pub fn stop_service(&self, id: &str) -> Result<(), HubError> {
        let home = self.home(id)?;
        match self.ask(id, &Request::Stop) {
            Ok(_) | Err(HubError::NotRunning) => {}
            Err(e) => return Err(e),
        }
        // The service stops between two steps and holds its home's lock
        // until it has ended; `disconnect` takes the same lock, so it
        // waits for that (the end-to-end run's sign-out was refused
        // "running" while the service was still ending).
        wait_until_ended(&home, SERVICE_END)
    }

    fn held(&self) -> MutexGuard<'_, Accounts> {
        self.accounts.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn home(&self, id: &str) -> Result<PathBuf, HubError> {
        let held = self.held();
        held.list().iter().any(|a| a.id == id).then(|| held.home(id)).ok_or(HubError::NoAccount)
    }

    fn status_of(&self, account: Account) -> AccountStatus {
        let report = match self.ask(&account.id, &Request::Status) {
            Ok(Reply::Status(mut r)) => {
                r.root = plain_path(&r.root);
                Some(*r)
            }
            _ => None,
        };
        let tray = tray::view(&report.as_ref().map_or(Seen::NotRunning, Seen::Report));
        AccountStatus { account, tray, report }
    }

    fn ask(&self, id: &str, request: &Request) -> Result<Reply, HubError> {
        let endpoint = {
            let held = self.held();
            if !held.list().iter().any(|a| a.id == id) {
                return Err(HubError::NoAccount);
            }
            held.endpoint(id)
        };
        match link::ask(&endpoint, request)? {
            Asked::NotRunning => Err(HubError::NotRunning),
            Asked::Reply(Reply::Refused { text }) => Err(HubError::Refused(text)),
            Asked::Reply(r) => Ok(r),
        }
    }
}

/// A path as the system's other programs take it. The service names the
/// synced folder on Windows in the long form (`\\?\C:\...`,
/// `\\?\UNC\server\...`), which Explorer does not open; every other path
/// is left as it is.
fn plain_path(path: &str) -> String {
    match path.strip_prefix(r"\\?\") {
        Some(rest) => rest.strip_prefix(r"UNC\").map_or_else(|| rest.to_string(), |share| format!(r"\\{share}")),
        None => path.to_string(),
    }
}

fn unexpected(reply: &Reply) -> HubError {
    HubError::Failed(format!("the sync service answered something else: {reply:?}"))
}

/// How long a sign-out waits for the service to end once told to stop:
/// the service finishes the step it is in, and one step can be a large
/// chunk on a slow line.
const SERVICE_END: std::time::Duration = std::time::Duration::from_secs(120);

/// Waits until no service holds the lock of `home` (the file `lock` the
/// service takes for as long as it runs), at most `limit`.
fn wait_until_ended(home: &Path, limit: std::time::Duration) -> Result<(), HubError> {
    let path = home.join("lock");
    let deadline = std::time::Instant::now() + limit;
    loop {
        let file = match std::fs::OpenOptions::new().write(true).open(&path) {
            Ok(f) => f,
            // No lock file: no service ever ran in this home.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e.into()),
        };
        match file.try_lock() {
            // Taken and let go at once (dropped): nobody holds it.
            Ok(()) => return Ok(()),
            Err(std::fs::TryLockError::WouldBlock) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            Err(std::fs::TryLockError::WouldBlock) => {
                return Err(HubError::Failed("the sync service did not stop in time".into()));
            }
            Err(std::fs::TryLockError::Error(e)) => return Err(e.into()),
        }
    }
}

/// A sign-in in progress. Its events are read on a worker thread
/// ([`SigningIn::next_event`] blocks); Cancel comes from the UI through
/// [`SigningIn::canceller`].
pub struct SigningIn {
    hub: Arc<Hub>,
    id: String,
    server: String,
    folder: String,
    /// The folder was made for this sign-in.
    made: bool,
    connecting: Option<Connecting>,
}

impl SigningIn {
    /// A handle that cancels this sign-in from any thread.
    pub fn canceller(&self) -> Option<Canceller> {
        self.connecting.as_ref().map(Connecting::canceller)
    }

    /// The next event (blocks). On `Connected` the account is kept and
    /// its service started; after a final event, asking again is an error.
    pub fn next_event(&mut self) -> Result<ConnectEvent, HubError> {
        let c = self.connecting.as_mut().ok_or_else(|| HubError::Failed("the sign-in has ended".into()))?;
        let event = c.next_event()?;
        if let ConnectEvent::Connected { user, device } = &event {
            let account = Account {
                id: self.id.clone(),
                server: self.server.clone(),
                user: user.clone(),
                device: device.clone(),
                folder: self.folder.clone(),
            };
            self.hub.held().add(account)?;
            crate::server::keep(&self.hub.config, &self.server)?;
            self.hub.start_service(&self.id)?;
        }
        if event.is_final() {
            self.connecting = None;
            if self.made && !matches!(event, ConnectEvent::Connected { .. }) {
                // Only an empty folder goes; one with anything in it stays.
                let _ = std::fs::remove_dir(&self.folder);
            }
        }
        Ok(event)
    }

    /// The account id this sign-in will be kept under.
    pub fn id(&self) -> &str {
        &self.id
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn a_long_form_path_is_shown_as_explorer_takes_it() {
        assert_eq!(plain_path(r"\\?\C:\Users\ada\Hearth"), r"C:\Users\ada\Hearth");
        assert_eq!(plain_path(r"\\?\UNC\nas\ada\Hearth"), r"\\nas\ada\Hearth");
        assert_eq!(plain_path("/home/ada/Hearth"), "/home/ada/Hearth");
    }

    /// The end-to-end run's sign-out: `disconnect` was refused while the
    /// stopped service still held its home. The wait ends when the lock
    /// is let go, and only then.
    #[test]
    fn a_sign_out_waits_for_the_service_to_let_its_home_go() {
        let home = tempfile::tempdir().unwrap();
        // A home where no service ever ran: nothing to wait for.
        wait_until_ended(home.path(), Duration::ZERO).unwrap();
        let held = std::fs::File::create(home.path().join("lock")).unwrap();
        held.lock().unwrap();
        assert!(wait_until_ended(home.path(), Duration::from_millis(200)).is_err());
        let release = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            drop(held);
        });
        wait_until_ended(home.path(), Duration::from_secs(10)).unwrap();
        release.join().unwrap();
    }
}
