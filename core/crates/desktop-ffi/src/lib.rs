//! hearth-core-desktop-ffi: the desktop apps' calls into
//! hearth-core-desktop, for Swift (the Mac) and C# (Windows, through
//! uniffi-bindgen-cs). Linux's app is Rust and uses the crate directly.
//!
//! Every call blocks (a status ask, a sign-in event): the apps call them
//! on a background thread or task and hand the result to their UI
//! thread. Nothing here keeps a thread of its own.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use hearth_core_desktop::accounts::Account;
use hearth_core_desktop::conflict::{self, ConflictCopy};
use hearth_core_desktop::connect::Canceller;
use hearth_core_desktop::hub::{self, Hub, HubError, SigningIn};
use hearth_core_desktop::protocol::{ConnectEvent, FolderChoice, FolderLine, Limit, Request, StatusReport};
use hearth_core_desktop::qr::{self, Qr};
use hearth_core_desktop::service::Program;
use hearth_core_desktop::settings::Settings;
use hearth_core_desktop::tray::{self, StopAction, TrayView};
use hearth_core_desktop::updates::{Distribution, Manifest, TrustedKey};

uniffi::setup_scaffolding!();

/// Why a call did not do what was asked.
#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum DesktopError {
    /// The account's service is not running.
    #[error("not running")]
    NotRunning,
    /// The service refused, with its reason.
    #[error("{reason}")]
    Refused {
        /// The service's words.
        reason: String,
    },
    /// No account by that id.
    #[error("no such account")]
    NoAccount,
    /// The disk, the service's program or its answer failed.
    #[error("{detail}")]
    Failed {
        /// What failed.
        detail: String,
    },
}

impl From<HubError> for DesktopError {
    fn from(e: HubError) -> Self {
        match e {
            HubError::NotRunning => DesktopError::NotRunning,
            HubError::Refused(reason) => DesktopError::Refused { reason },
            HubError::NoAccount => DesktopError::NoAccount,
            HubError::Failed(detail) => DesktopError::Failed { detail },
        }
    }
}

/// One account as the tray and the panel draw it (the hub's, as a record
/// of this interface: the apps' bindings name it here).
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct AccountStatus {
    /// The account.
    pub account: Account,
    /// Its icon state and label.
    pub tray: TrayView,
    /// The service's report; none while it is not running.
    pub report: Option<StatusReport>,
}

impl From<hub::AccountStatus> for AccountStatus {
    fn from(s: hub::AccountStatus) -> Self {
        AccountStatus { account: s.account, tray: s.tray, report: s.report }
    }
}

/// The app's shared state: hearth-core-desktop's [`Hub`] (the accounts,
/// the service's program, the asks), as the Linux app uses it directly.
#[derive(uniffi::Object)]
pub struct Desktop {
    hub: Arc<Hub>,
    /// The build the last update check found, which `download_update`
    /// fetches: the apps never hand a manifest back in.
    offered: Mutex<Option<Manifest>>,
}

/// A newer build, checked against the app's release key.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct UpdateOffer {
    /// The version people see (`1.3.0`).
    pub version: String,
    /// Its build number.
    pub build: u64,
    /// The file's size in bytes.
    pub size: u64,
}

#[uniffi::export]
impl Desktop {
    /// Opens the app's state in `config_dir` (the OS's config folder for
    /// the app), with the sync service's program at `service_program`
    /// (the `hearth-sync` shipped beside the app; the stand-in in tests).
    #[uniffi::constructor]
    pub fn new(config_dir: String, service_program: String) -> Result<Arc<Desktop>, DesktopError> {
        let program = Program { path: PathBuf::from(service_program) };
        Ok(Arc::new(Desktop { hub: Hub::open(Path::new(&config_dir), program)?, offered: Mutex::new(None) }))
    }

    /// The connected accounts.
    pub fn accounts(&self) -> Vec<Account> {
        self.hub.accounts()
    }

    /// Asks each account's service for its status.
    pub fn statuses(&self) -> Vec<AccountStatus> {
        self.hub.statuses().into_iter().map(AccountStatus::from).collect()
    }

    /// The one icon for every account.
    pub fn overall(&self, statuses: Vec<AccountStatus>) -> TrayView {
        let views: Vec<TrayView> = statuses.into_iter().map(|s| s.tray).collect();
        tray::overall(&views)
    }

    /// The folders selective sync offers for account `id`.
    pub fn folders(&self, id: String) -> Result<Vec<FolderLine>, DesktopError> {
        Ok(self.hub.folders(&id)?)
    }

    /// Pauses account `id`'s syncing.
    pub fn pause(&self, id: String) -> Result<String, DesktopError> {
        Ok(self.hub.done(&id, &Request::Pause)?)
    }

    /// Resumes it, or tries again after a stop whose cause was fixed.
    pub fn resume(&self, id: String) -> Result<String, DesktopError> {
        Ok(self.hub.done(&id, &Request::Resume)?)
    }

    /// Stops syncing folder `path` on this device.
    pub fn exclude(&self, id: String, path: String) -> Result<String, DesktopError> {
        Ok(self.hub.done(&id, &Request::Exclude { path })?)
    }

    /// Syncs folder `path` again.
    pub fn include(&self, id: String, path: String) -> Result<String, DesktopError> {
        Ok(self.hub.done(&id, &Request::Include { path })?)
    }

    /// Lets the large change that waits go on.
    pub fn approve(&self, id: String) -> Result<String, DesktopError> {
        Ok(self.hub.done(&id, &Request::ApproveMassChange)?)
    }

    /// The Hearth now answering is the person's.
    pub fn confirm_instance(&self, id: String) -> Result<String, DesktopError> {
        Ok(self.hub.done(&id, &Request::ConfirmInstance)?)
    }

    /// The folder now at the synced folder's place is the one to sync.
    pub fn confirm_root(&self, id: String) -> Result<String, DesktopError> {
        Ok(self.hub.done(&id, &Request::ConfirmRoot)?)
    }

    /// Sends the transfer limits to every account's service and keeps
    /// them in the settings.
    pub fn set_limits(&self, upload: Limit, download: Limit) -> Result<(), DesktopError> {
        Ok(self.hub.set_limits(upload, download)?)
    }

    /// Starts account `id`'s service (after sign-in, or from "Not
    /// running"). The OS's login entry starts it otherwise.
    pub fn start_service(&self, id: String) -> Result<(), DesktopError> {
        Ok(self.hub.start_service(&id)?)
    }

    /// The app's settings.
    pub fn settings(&self) -> Result<Settings, DesktopError> {
        Ok(self.hub.settings()?)
    }

    /// Saves the app's settings (the limits through [`Desktop::set_limits`]).
    pub fn save_settings(&self, settings: Settings) -> Result<(), DesktopError> {
        Ok(self.hub.save_settings(&settings)?)
    }

    /// The last server signed in to, for the Server field; none before
    /// the first sign-in.
    pub fn last_server(&self) -> Option<String> {
        self.hub.last_server()
    }

    /// Starts signing in to `server`, syncing `folder`, as `device_name`.
    pub fn sign_in(&self, server: String, folder: String, device_name: String) -> Result<Arc<SignIn>, DesktopError> {
        let signing = self.hub.sign_in(&server, Path::new(&folder), &device_name)?;
        let canceller = signing.canceller();
        Ok(Arc::new(SignIn { signing: Mutex::new(Some(signing)), canceller }))
    }

    /// Signs account `id` out: its service is stopped, the device
    /// disconnected on Hearth, the account removed. The folder stays.
    pub fn sign_out(&self, id: String) -> Result<(), DesktopError> {
        Ok(self.hub.sign_out(&id)?)
    }

    /// Asks Hearth, through the first account's service, for a build
    /// newer than `build`, checked against the release key `key` (base64,
    /// built into the app). `None`: none newer, or a build (`distribution`)
    /// that its store or repository updates.
    pub fn check_update(
        &self,
        distribution: Distribution,
        key: String,
        build: u64,
    ) -> Result<Option<UpdateOffer>, DesktopError> {
        let found = match self.updater(distribution, &key, build)? {
            Some(u) => u.check().map_err(failed)?,
            None => None,
        };
        let offer = found.as_ref().map(|m| UpdateOffer { version: m.version.clone(), build: m.build, size: m.size });
        *self.offered.lock().unwrap_or_else(|e| e.into_inner()) = found;
        Ok(offer)
    }

    /// Fetches the build the last check offered into `dir` (the
    /// updates' own folder, emptied first) and returns the file's path,
    /// kept only once its size and SHA-256 are the signed ones. The app
    /// installs it as its OS does.
    pub fn download_update(
        &self,
        distribution: Distribution,
        key: String,
        build: u64,
        dir: String,
    ) -> Result<String, DesktopError> {
        let offered = self.offered.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let Some(m) = offered else {
            return Err(DesktopError::Failed { detail: "no update was found".into() });
        };
        let Some(u) = self.updater(distribution, &key, build)? else {
            return Err(DesktopError::Failed { detail: "this build is updated by its store".into() });
        };
        let path = u.download(&m, Path::new(&dir)).map_err(failed)?;
        Ok(path.to_string_lossy().into_owned())
    }
}

/// A sign-in in progress: the hub's [`SigningIn`], and its canceller held
/// apart so Cancel never waits for the lock `next_event` holds while it
/// blocks.
#[derive(uniffi::Object)]
pub struct SignIn {
    signing: Mutex<Option<SigningIn>>,
    canceller: Option<Canceller>,
}

#[uniffi::export]
impl SignIn {
    /// The next event (blocks). On `Connected` the account is kept, its
    /// server kept as the last one, and its service started.
    pub fn next_event(&self) -> Result<ConnectEvent, DesktopError> {
        let mut held = self.signing.lock().unwrap_or_else(|e| e.into_inner());
        let s = held.as_mut().ok_or(DesktopError::Failed { detail: "the sign-in has ended".into() })?;
        let event = s.next_event()?;
        if event.is_final() {
            *held = None;
        }
        Ok(event)
    }

    /// Cancels it at once, from any thread: the waiting `next_event`
    /// then returns `Failed`.
    pub fn cancel(&self) {
        if let Some(c) = &self.canceller {
            c.cancel();
        }
    }
}

/// The QR code of `text` (a sign-in page), for the app to draw.
#[uniffi::export]
pub fn qr_code(text: String) -> Option<Qr> {
    qr::encode(&text)
}

/// A folder's state in selective sync; none for a word this app does not
/// know (a newer service), which the app shows as the word itself.
#[uniffi::export]
pub fn folder_choice(line: FolderLine) -> Option<FolderChoice> {
    line.choice()
}

/// A conflict copy read from its path (original, device, time); none
/// for a name the engine does not make.
#[uniffi::export]
pub fn conflict_copy(path: String) -> Option<ConflictCopy> {
    conflict::parse(&path)
}

/// The path "Keep both" renames `copy` to; `number` above 1 when the
/// first is taken.
#[uniffi::export]
pub fn kept_name(copy: ConflictCopy, number: u32) -> String {
    conflict::kept_name(&copy, number)
}

/// The one action a stopped service's report asks of the person; none
/// when it is not stopped.
#[uniffi::export]
pub fn stop_action(report: StatusReport) -> Option<StopAction> {
    tray::stop_action(&report)
}

/// The origin for what was typed in the Server field; none when it is no
/// web address.
#[uniffi::export]
pub fn server_origin(typed: String) -> Option<String> {
    hearth_core_desktop::server::origin(&typed)
}

/// What the Server field shows for an origin.
#[uniffi::export]
pub fn server_shown(origin: String) -> String {
    hearth_core_desktop::server::shown(&origin).to_string()
}

impl Desktop {
    fn updater(
        &self,
        distribution: Distribution,
        key: &str,
        build: u64,
    ) -> Result<Option<hearth_core_desktop::updates::Updater>, DesktopError> {
        let key = TrustedKey::from_base64(key).map_err(failed)?;
        Ok(self.hub.updater(distribution, key, build)?)
    }
}

/// Any error, as the app's log and message take it.
fn failed(e: impl std::fmt::Display) -> DesktopError {
    DesktopError::Failed { detail: e.to_string() }
}
