//! hearth-core-desktop-ffi: the desktop apps' calls into
//! hearth-core-desktop, for Swift (the Mac) and C# (Windows, through
//! uniffi-bindgen-cs). Linux's app is Rust and uses the crate directly.
//!
//! Every call blocks (a status ask, a sign-in event): the apps call them
//! on a background thread or task and hand the result to their UI
//! thread. Nothing here keeps a thread of its own.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use hearth_core_desktop::SavedError;
use hearth_core_desktop::accounts::{Account, Accounts};
use hearth_core_desktop::conflict::{self, ConflictCopy};
use hearth_core_desktop::connect::{ConnectError, Connecting};
use hearth_core_desktop::link::{self, Asked, LinkError};
use hearth_core_desktop::protocol::{ConnectEvent, FolderChoice, FolderLine, Limit, Reply, Request, StatusReport};
use hearth_core_desktop::qr::{self, Qr};
use hearth_core_desktop::service::Program;
use hearth_core_desktop::settings::{self, Settings};
use hearth_core_desktop::tray::{self, Seen, StopAction, TrayView};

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

impl From<LinkError> for DesktopError {
    fn from(e: LinkError) -> Self {
        DesktopError::Failed { detail: e.to_string() }
    }
}

impl From<SavedError> for DesktopError {
    fn from(e: SavedError) -> Self {
        DesktopError::Failed { detail: e.to_string() }
    }
}

impl From<ConnectError> for DesktopError {
    fn from(e: ConnectError) -> Self {
        DesktopError::Failed { detail: e.to_string() }
    }
}

impl From<std::io::Error> for DesktopError {
    fn from(e: std::io::Error) -> Self {
        DesktopError::Failed { detail: e.to_string() }
    }
}

/// One account as the tray and the panel draw it.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct AccountStatus {
    /// The account.
    pub account: Account,
    /// Its icon state and label.
    pub tray: TrayView,
    /// The service's report; none while it is not running.
    pub report: Option<StatusReport>,
}

/// The app's shared state: its config folder, the service's program and
/// the accounts.
#[derive(uniffi::Object)]
pub struct Desktop {
    config: PathBuf,
    program: Program,
    accounts: Mutex<Accounts>,
}

#[uniffi::export]
impl Desktop {
    /// Opens the app's state in `config_dir` (the OS's config folder for
    /// the app), with the sync service's program at `service_program`
    /// (the `hearth-sync` shipped beside the app; the stand-in in tests).
    #[uniffi::constructor]
    pub fn new(config_dir: String, service_program: String) -> Result<Arc<Desktop>, DesktopError> {
        let config = PathBuf::from(config_dir);
        let accounts = Accounts::load(&config)?;
        Ok(Arc::new(Desktop {
            config,
            program: Program { path: PathBuf::from(service_program) },
            accounts: Mutex::new(accounts),
        }))
    }

    /// The connected accounts.
    pub fn accounts(&self) -> Vec<Account> {
        self.held().list().to_vec()
    }

    /// Asks each account's service for its status.
    pub fn statuses(&self) -> Vec<AccountStatus> {
        self.accounts().into_iter().map(|a| self.status_of(a)).collect()
    }

    /// The one icon for every account.
    pub fn overall(&self, statuses: Vec<AccountStatus>) -> TrayView {
        let views: Vec<TrayView> = statuses.into_iter().map(|s| s.tray).collect();
        tray::overall(&views)
    }

    /// The folders selective sync offers for account `id`.
    pub fn folders(&self, id: String) -> Result<Vec<FolderLine>, DesktopError> {
        match self.ask(&id, &Request::Folders)? {
            Reply::Folders { folders } => Ok(folders),
            other => Err(unexpected(&other)),
        }
    }

    /// Pauses account `id`'s syncing.
    pub fn pause(&self, id: String) -> Result<String, DesktopError> {
        self.done(&id, &Request::Pause)
    }

    /// Resumes it, or tries again after a stop whose cause was fixed.
    pub fn resume(&self, id: String) -> Result<String, DesktopError> {
        self.done(&id, &Request::Resume)
    }

    /// Stops syncing folder `path` on this device.
    pub fn exclude(&self, id: String, path: String) -> Result<String, DesktopError> {
        self.done(&id, &Request::Exclude { path })
    }

    /// Syncs folder `path` again.
    pub fn include(&self, id: String, path: String) -> Result<String, DesktopError> {
        self.done(&id, &Request::Include { path })
    }

    /// Lets the large change that waits go on.
    pub fn approve(&self, id: String) -> Result<String, DesktopError> {
        self.done(&id, &Request::ApproveMassChange)
    }

    /// The Hearth now answering is the person's.
    pub fn confirm_instance(&self, id: String) -> Result<String, DesktopError> {
        self.done(&id, &Request::ConfirmInstance)
    }

    /// The folder now at the synced folder's place is the one to sync.
    pub fn confirm_root(&self, id: String) -> Result<String, DesktopError> {
        self.done(&id, &Request::ConfirmRoot)
    }

    /// Sends the transfer limits to every account's service and keeps
    /// them in the settings.
    pub fn set_limits(&self, upload: Limit, download: Limit) -> Result<(), DesktopError> {
        let mut s = settings::load(&self.config)?;
        s.upload = upload;
        s.download = download;
        settings::save(&self.config, &s)?;
        for a in self.accounts() {
            match self.ask(&a.id, &Request::Limits { up: upload, down: download }) {
                Ok(_) | Err(DesktopError::NotRunning) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    /// Starts account `id`'s service (after sign-in, or from "Not
    /// running"). The OS's login entry starts it otherwise.
    pub fn start_service(&self, id: String) -> Result<(), DesktopError> {
        let home = self.home(&id)?;
        // The child is not waited for: the service outlives the app.
        drop(self.program.start(&home)?);
        Ok(())
    }

    /// The app's settings.
    pub fn settings(&self) -> Result<Settings, DesktopError> {
        Ok(settings::load(&self.config)?)
    }

    /// Saves the app's settings (the limits through [`Desktop::set_limits`]).
    pub fn save_settings(&self, settings: Settings) -> Result<(), DesktopError> {
        Ok(settings::save(&self.config, &settings)?)
    }

    /// Starts signing in to `server`, syncing `folder`, as `device_name`.
    pub fn sign_in(
        self: Arc<Self>,
        server: String,
        folder: String,
        device_name: String,
    ) -> Result<Arc<SignIn>, DesktopError> {
        let id = self.held().next_id();
        let home = self.held().home(&id);
        let c = Connecting::start(&self.program, &home, &server, Path::new(&folder), &device_name)?;
        Ok(Arc::new(SignIn { desktop: self, id, server, folder, connecting: Mutex::new(Some(c)) }))
    }

    /// Signs account `id` out: its service is stopped, the device
    /// disconnected on Hearth, the account removed. The folder stays.
    pub fn sign_out(&self, id: String) -> Result<(), DesktopError> {
        let home = self.home(&id)?;
        match self.ask(&id, &Request::Stop) {
            Ok(_) | Err(DesktopError::NotRunning) => {}
            Err(e) => return Err(e),
        }
        let out = self.program.disconnect(&home).output()?;
        if !out.status.success() {
            return Err(DesktopError::Refused { reason: String::from_utf8_lossy(&out.stderr).trim().to_string() });
        }
        Ok(self.held().remove(&id)?)
    }
}

impl Desktop {
    fn held(&self) -> MutexGuard<'_, Accounts> {
        self.accounts.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn home(&self, id: &str) -> Result<PathBuf, DesktopError> {
        let held = self.held();
        held.list().iter().any(|a| a.id == id).then(|| held.home(id)).ok_or(DesktopError::NoAccount)
    }

    fn status_of(&self, account: Account) -> AccountStatus {
        let report = match self.ask(&account.id, &Request::Status) {
            Ok(Reply::Status(r)) => Some(*r),
            _ => None,
        };
        let tray = tray::view(&report.as_ref().map_or(Seen::NotRunning, Seen::Report));
        AccountStatus { account, tray, report }
    }

    fn ask(&self, id: &str, request: &Request) -> Result<Reply, DesktopError> {
        let endpoint = {
            let held = self.held();
            if !held.list().iter().any(|a| a.id == id) {
                return Err(DesktopError::NoAccount);
            }
            held.endpoint(id)
        };
        match link::ask(&endpoint, request)? {
            Asked::NotRunning => Err(DesktopError::NotRunning),
            Asked::Reply(Reply::Refused { text }) => Err(DesktopError::Refused { reason: text }),
            Asked::Reply(r) => Ok(r),
        }
    }

    fn done(&self, id: &str, request: &Request) -> Result<String, DesktopError> {
        match self.ask(id, request)? {
            Reply::Done { text } => Ok(text),
            other => Err(unexpected(&other)),
        }
    }
}

fn unexpected(reply: &Reply) -> DesktopError {
    DesktopError::Failed { detail: format!("the sync service answered something else: {reply:?}") }
}

/// A sign-in in progress.
#[derive(uniffi::Object)]
pub struct SignIn {
    desktop: Arc<Desktop>,
    id: String,
    server: String,
    folder: String,
    connecting: Mutex<Option<Connecting>>,
}

#[uniffi::export]
impl SignIn {
    /// The next event (blocks). On `Connected` the account is kept and
    /// its service started.
    pub fn next_event(&self) -> Result<ConnectEvent, DesktopError> {
        let mut held = self.connecting.lock().unwrap_or_else(|e| e.into_inner());
        let c = held.as_mut().ok_or(DesktopError::Failed { detail: "the sign-in has ended".into() })?;
        let event = c.next_event()?;
        if let ConnectEvent::Connected { user, device } = &event {
            let account = Account {
                id: self.id.clone(),
                server: self.server.clone(),
                user: user.clone(),
                device: device.clone(),
                folder: self.folder.clone(),
            };
            self.desktop.held().add(account)?;
            self.desktop.start_service(self.id.clone())?;
        }
        if event.is_final() {
            *held = None;
        }
        Ok(event)
    }

    /// Cancels it.
    pub fn cancel(&self) {
        if let Some(c) = self.connecting.lock().unwrap_or_else(|e| e.into_inner()).take() {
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
