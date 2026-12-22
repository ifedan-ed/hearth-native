//! hearth-core-ffi: what the apps call, and nothing else.
//!
//! One object, [`Hearth`], made once per app process with the app's own
//! settings, its secret store and an observer. Calls that touch the
//! network are async (the app awaits; the core works on its own threads);
//! reads of the offline store are synchronous and small, so a screen can
//! draw from them in its first frame.
//!
//! The logic lives in the crates below; this crate only converts their
//! types to records UniFFI can carry and their errors to [`CoreError`].

use hearth_core_api::{AppId, Client, Error as ApiError};
use hearth_core_files::Files;
use hearth_core_session::{self as session, Session};
use hearth_core_store::Store;
use hearth_core_transfers::Transfers;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

mod bell;
mod breakouts;
mod copilot;
mod dav;
mod files;
mod live;
mod meeting;
mod notes;
mod office;
mod pdf;
mod reader;
mod signing;
mod talk;
mod talk_composer;
mod tasks;
mod updates;
pub use bell::*;
pub use breakouts::*;
pub use copilot::*;
pub use dav::*;
pub use files::*;
pub use live::*;
pub use meeting::*;
pub use notes::*;
pub use office::*;
pub use pdf::*;
pub use reader::*;
pub use signing::*;
pub use talk::*;
pub use talk_composer::*;
pub use tasks::*;
pub use updates::*;

uniffi::setup_scaffolding!();

/// The runtime the core's own background work runs on (the account's
/// live connection and what follows it, Talk's sends after the bubble
/// shows and its stream): two threads of the core's own, so it runs
/// whatever thread the app called from. Made at its first use, so an
/// extension that never goes live starts none.
pub(crate) fn runtime() -> &'static tokio::runtime::Runtime {
    static RT: std::sync::OnceLock<tokio::runtime::Runtime> = std::sync::OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("hearth-core")
            .enable_all()
            .build()
            .expect("the core's runtime starts")
    })
}

/// The app's settings, fixed for the process.
#[derive(uniffi::Record)]
pub struct CoreConfig {
    /// Hearth's address, built into the app (`https://hearth.example`).
    pub origin: String,
    /// The app's own data folder; the offline store lives here.
    pub data_dir: String,
    /// `ios`, `ipados`, `macos` or `android`.
    pub platform: String,
    /// The build number, sent so Hearth can ask for an update.
    pub build: u32,
    /// The app's version, for the device list (`1.0.0`).
    pub version: String,
    /// The device's name (shown in conflict copies' names).
    pub device_name: String,
}

/// An error, in the terms the apps act on.
#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum CoreError {
    /// Hearth is not reachable: show the cache, retry later.
    #[error("Hearth is not reachable")]
    Offline,
    /// Signed out by Hearth: back to sign-in.
    #[error("Signed out")]
    SignedOut,
    /// Hearth wiped this device: the core has deleted the account's data;
    /// the app deletes its own (CoreObserver::wiped) and shows sign-in.
    #[error("This device was wiped")]
    Wiped,
    /// Hearth needs a newer app: the update screen.
    #[error("Update Hearth")]
    UpdateRequired,
    /// Hearth refused; `message` is Hearth's own words, shown in place.
    #[error("{message}")]
    Refused {
        /// The HTTP status.
        status: u16,
        /// Hearth's error code.
        code: String,
        /// Hearth's message.
        message: String,
    },
    /// Anything else (a bug, a broken store).
    #[error("{message}")]
    Internal {
        /// What happened.
        message: String,
    },
}

/// What a person reads for a refusal that is not theirs to act on.
const UNEXPECTED: &str = "Hearth could not do this. Try again later.";

/// Refusals whose words are for developers, not people: Hearth's own
/// failures (5xx), and the protocol's demands on how the app asks (a
/// header or length it left out), which only a fault of this build
/// causes. Their code and status still reach the app; their message is
/// replaced with [`UNEXPECTED`] so no screen shows "Send X-Hearth-...".
fn unexpected(status: u16, code: &str) -> bool {
    status >= 500
        || matches!(
            code,
            "sync_api_required" | "sync_api_unsupported" | "device_required" | "app_only" | "length_required"
        )
}

impl From<ApiError> for CoreError {
    fn from(e: ApiError) -> Self {
        match e {
            ApiError::Offline => CoreError::Offline,
            ApiError::SignedOut => CoreError::SignedOut,
            ApiError::Wiped => CoreError::Wiped,
            ApiError::UpdateRequired => CoreError::UpdateRequired,
            ApiError::Api { status, code, message } => {
                let message = if unexpected(status, &code) { UNEXPECTED.to_string() } else { message };
                CoreError::Refused { status, code, message }
            }
            ApiError::Decode(m) | ApiError::Local(m) => CoreError::Internal { message: m },
        }
    }
}

impl From<hearth_core_files::Error> for CoreError {
    fn from(e: hearth_core_files::Error) -> Self {
        match e {
            hearth_core_files::Error::Api(a) => a.into(),
            hearth_core_files::Error::Transfers(t) => t.into(),
            hearth_core_files::Error::Store(s) => CoreError::Internal { message: s.to_string() },
            hearth_core_files::Error::NotCached => CoreError::Internal { message: "not on this device".into() },
        }
    }
}

impl From<hearth_core_transfers::Error> for CoreError {
    fn from(e: hearth_core_transfers::Error) -> Self {
        match e {
            hearth_core_transfers::Error::SignedOut => CoreError::SignedOut,
            hearth_core_transfers::Error::Wiped => CoreError::Wiped,
            other => CoreError::Internal { message: other.to_string() },
        }
    }
}

impl From<hearth_core_store::Error> for CoreError {
    fn from(e: hearth_core_store::Error) -> Self {
        CoreError::Internal { message: e.to_string() }
    }
}

/// The platform's secret store (Keychain, Keystore), implemented by the app.
#[uniffi::export(with_foreign)]
pub trait SecretStore: Send + Sync {
    /// The value under `key`.
    fn get(&self, key: String) -> Option<String>;
    /// Stores `value` under `key`.
    fn set(&self, key: String, value: String);
    /// Removes `key`.
    fn delete(&self, key: String);
}

/// What the core tells the app, from any thread.
#[uniffi::export(with_foreign)]
pub trait CoreObserver: Send + Sync {
    /// A folder's cached rows changed: read them again if it is shown
    /// (and tell the system's file browser).
    fn folder_changed(&self, path: String);
    /// The transfers changed (one added, finished, failed, in conflict).
    fn transfers_changed(&self);
    /// A transfer's bytes so far, as they move (a few times a second), and
    /// its speed in bytes a second over the last few seconds (0 until
    /// there is a span to tell).
    fn transfer_progress(&self, id: i64, done: i64, size: i64, per_second: i64);
    /// A line for the app's transfer log (Hearth answering ranges with
    /// whole files, so downloads go as one stream): kept with the app's
    /// diagnostics, never shown on a screen.
    fn transfer_notice(&self, text: String);
    /// Hearth ended the session: show sign-in.
    fn signed_out(&self);
    /// Hearth wiped this device (401 `device_wiped`): the core has already
    /// deleted the session, the store, the copies and thumbnails; the app
    /// deletes everything else it holds for the account (the system's file
    /// roots, synced accounts, web data, its keys), then shows sign-in.
    fn wiped(&self);
}

/// The adapter from the app's store to the session's trait.
struct Secrets(Arc<dyn SecretStore>);
impl session::Secrets for Secrets {
    fn get(&self, key: &str) -> Option<String> {
        self.0.get(key.into())
    }
    fn set(&self, key: &str, value: &str) {
        self.0.set(key.into(), value.into())
    }
    fn delete(&self, key: &str) {
        self.0.delete(key.into())
    }
}

/// The signed-in person.
#[derive(uniffi::Record)]
pub struct Account {
    /// Hearth's user id.
    pub user_id: i64,
    /// The username.
    pub username: String,
    /// The name to show.
    pub display_name: String,
    /// The launcher's apps, in order.
    pub apps: Vec<AppLink>,
    /// The instance's name.
    pub instance_name: String,
    /// The accent colour, `#rrggbb` (may be empty).
    pub primary: String,
    /// What Office offers this person.
    pub office: OfficeAccess,
}

/// Office for the signed-in person (Hearth's boot): New's documents are
/// offered when `enabled`, named with `format`'s extension.
#[derive(uniffi::Record)]
pub struct OfficeAccess {
    /// Office is available to the person.
    pub enabled: bool,
    /// Extensions that open in Office (lower case, no dot).
    pub extensions: Vec<String>,
    /// Those the editor edits; the rest open read only.
    pub edit: Vec<String>,
    /// New documents' format: `ooxml` or `odf`.
    pub format: String,
}

/// One app of the launcher.
#[derive(uniffi::Record)]
pub struct AppLink {
    /// Hearth's id (`files`, `mail`).
    pub id: String,
    /// Its name.
    pub name: String,
    /// Its web path.
    pub path: String,
}

impl From<session::Account> for Account {
    fn from(a: session::Account) -> Self {
        Account {
            user_id: a.user_id,
            username: a.username,
            display_name: a.display_name,
            apps: a.apps.into_iter().map(|l| AppLink { id: l.id, name: l.name, path: l.path }).collect(),
            instance_name: a.instance_name,
            primary: a.primary,
            office: OfficeAccess {
                enabled: a.office.enabled,
                extensions: a.office.extensions,
                edit: a.office.edit,
                format: a.office.format,
            },
        }
    }
}

/// At start: signed in (maybe offline) or not.
#[derive(uniffi::Record)]
pub struct Restored {
    /// The account, when signed in.
    pub account: Option<Account>,
    /// Hearth did not answer; the account is the one kept.
    pub offline: bool,
}

/// Where a sign-in step left things.
#[derive(uniffi::Enum)]
pub enum SignInStep {
    /// Signed in.
    SignedIn {
        /// The account.
        account: Account,
    },
    /// A second factor is due: `totp`, `backup_code`, `passkey`.
    SecondFactor {
        /// The account's kinds.
        methods: Vec<String>,
    },
}

/// What opening a mailed sign-in link led to.
#[derive(uniffi::Enum)]
pub enum SignInLink {
    /// Signed in.
    SignedIn {
        /// The account.
        account: Account,
    },
    /// A second factor is due.
    SecondFactor {
        /// The account's kinds.
        methods: Vec<String>,
    },
    /// Started on another device: show the code and offer "Sign in here".
    OtherDevice {
        /// The address the code went to.
        address: String,
        /// The code.
        code: String,
    },
}

/// A ticket for one web screen: POST a form with `ticket` and `next` to
/// `exchange_url` in the web view.
#[derive(uniffi::Record)]
pub struct WebTicket {
    /// The exchange's address.
    pub exchange_url: String,
    /// The one-time ticket.
    pub ticket: String,
    /// Where the web view lands.
    pub next: String,
    /// Seconds it waits to be used.
    pub expires_in: u64,
}

/// The server's API version and the oldest build per platform (0: any).
#[derive(uniffi::Record)]
pub struct NativeInfo {
    /// The API version.
    pub api: i64,
    /// iPhone and iPad.
    pub min_ios: i64,
    /// Mac.
    pub min_macos: i64,
    /// Android.
    pub min_android: i64,
}

/// The kind of code typed as a second factor.
#[derive(uniffi::Enum)]
pub enum CodeMethod {
    /// An authenticator app's code.
    Totp,
    /// A backup code.
    BackupCode,
}

/// A passkey prompt for the platform's passkey API.
#[derive(uniffi::Record)]
pub struct PasskeyRequest {
    /// The prompt's id, sent back with the answer (empty for a second factor).
    pub id: String,
    /// The WebAuthn request options (`publicKey`), JSON.
    pub request_json: String,
}

/// A device grant started.
#[derive(uniffi::Record)]
pub struct DeviceGrant {
    /// Open this in the system browser.
    pub verify_url: String,
    /// A code grant's code to show; empty for a browser grant.
    pub code: String,
    /// Seconds it lives.
    pub expires_in: u64,
    /// Seconds between polls.
    pub interval: u64,
}

/// A grant's state after a poll.
#[derive(uniffi::Enum)]
pub enum GrantState {
    /// Not decided yet.
    Pending,
    /// Connected; the token is kept.
    Connected {
        /// The device's id.
        device_id: String,
    },
    /// Cancelled by the person.
    Denied,
    /// Ran out: start again.
    Expired,
}

/// The colours an app takes from Hearth's primary colour (the account's
/// `primary`), for light and dark, `#rrggbb`: the same derivation as the
/// web's, so every app and the web paint one instance alike.
#[derive(uniffi::Record)]
pub struct Palette {
    /// The primary itself.
    pub brand: String,
    /// Text on the primary.
    pub brand_text: String,
    /// Light: buttons, links, selection marks.
    pub accent: String,
    /// Light: the accent pressed.
    pub accent_hover: String,
    /// Light: text on the accent.
    pub accent_text: String,
    /// Light: a selected row's fill.
    pub accent_soft: String,
    /// Light: a selected row pressed.
    pub accent_soft_hover: String,
    /// Light: text on the soft fill.
    pub accent_soft_text: String,
    /// Dark: the accent.
    pub dark_accent: String,
    /// Dark: the accent pressed.
    pub dark_accent_hover: String,
    /// Dark: text on the accent.
    pub dark_accent_text: String,
    /// Dark: a selected row's fill.
    pub dark_accent_soft: String,
    /// Dark: a selected row pressed.
    pub dark_accent_soft_hover: String,
    /// Dark: text on the soft fill.
    pub dark_accent_soft_text: String,
}

/// The palette of a primary colour (`#rrggbb`; anything else gives the
/// default's).
#[uniffi::export]
pub fn palette_of(primary: String) -> Palette {
    let p = hearth_core_theme::palette_of(&primary);
    Palette {
        brand: p.brand,
        brand_text: p.brand_text,
        accent: p.accent,
        accent_hover: p.accent_hover,
        accent_text: p.accent_text,
        accent_soft: p.accent_soft,
        accent_soft_hover: p.accent_soft_hover,
        accent_soft_text: p.accent_soft_text,
        dark_accent: p.dark_accent,
        dark_accent_hover: p.dark_accent_hover,
        dark_accent_text: p.dark_accent_text,
        dark_accent_soft: p.dark_accent_soft,
        dark_accent_soft_hover: p.dark_accent_soft_hover,
        dark_accent_soft_text: p.dark_accent_soft_text,
    }
}

/// The core, one per app process.
#[derive(uniffi::Object)]
pub struct Hearth {
    config: CoreConfig,
    session: Session,
    /// The app's secret store, also handed to Talk for its keys.
    secrets: Arc<dyn SecretStore>,
    /// The account's Talk once the app asked for it: told on sign-out and
    /// wipe, so its keys leave the secret store with the account.
    talk: Mutex<Option<Arc<hearth_core_talk::Talk>>>,
    observer: Arc<dyn CoreObserver>,
    /// The signed-in account's files; none while signed out.
    files: Mutex<Option<(i64, Arc<Files>)>>,
    /// The signed-in account's notes; none while signed out.
    notes: Mutex<Option<Arc<hearth_core_notes::Notes>>>,
    /// Where Notes tells the app of changes (`notes_observe`).
    notes_observer: Arc<Mutex<Option<Arc<dyn NotesObserver>>>>,
    /// The signed-in account's tasks; none while signed out.
    tasks: Mutex<Option<Arc<hearth_core_tasks::Tasks>>>,
    /// Where Tasks tells the app of changes (`tasks_observe`).
    tasks_observer: Arc<Mutex<Option<Arc<dyn TasksObserver>>>>,
    /// The signed-in account's bell (Hearth's notifications); none while
    /// signed out.
    bell: Mutex<Option<Arc<hearth_core_bell::Bell>>>,
    /// Where the bell tells the app of changes (`bell_observe`).
    bell_observer: Arc<Mutex<Option<Arc<dyn BellObserver>>>>,
    /// The platform's last word on the network (metered or not), handed
    /// to each account's transfers as they open (`set_metered`).
    metered: std::sync::atomic::AtomicBool,
    /// The app is in front (`live_front`): the account's live connection
    /// is open only then.
    front: std::sync::atomic::AtomicBool,
    /// The signed-in account's live connection and what follows it (live.rs);
    /// made when the app is in front or a part asks to hear it, dropped
    /// with the account.
    live: Mutex<Option<live::AccountLive>>,
    /// What the screens show that the live connection keeps current.
    watched: Arc<Mutex<live::Watched>>,
    /// Where the connection tells the app of contacts' and calendars'
    /// changes (`live_observe`).
    live_observer: Arc<Mutex<Option<Arc<dyn LiveObserver>>>>,
}

#[uniffi::export(async_runtime = "tokio")]
impl Hearth {
    /// Makes the core. Nothing is read from the network here.
    #[uniffi::constructor]
    pub fn new(
        config: CoreConfig,
        secrets: Arc<dyn SecretStore>,
        observer: Arc<dyn CoreObserver>,
    ) -> Result<Arc<Self>, CoreError> {
        let api = Client::new(&config.origin, &AppId { platform: config.platform.clone(), build: config.build })?;
        std::fs::create_dir_all(&config.data_dir)
            .map_err(|e| CoreError::Internal { message: format!("data folder: {e}") })?;
        let session = Session::new(api, Arc::new(Secrets(secrets.clone())));
        Ok(Arc::new(Hearth {
            config,
            session,
            secrets,
            talk: Mutex::new(None),
            observer,
            files: Mutex::new(None),
            notes: Mutex::new(None),
            notes_observer: Default::default(),
            tasks: Mutex::new(None),
            tasks_observer: Default::default(),
            bell: Mutex::new(None),
            bell_observer: Default::default(),
            metered: Default::default(),
            front: Default::default(),
            live: Mutex::new(None),
            watched: Default::default(),
            live_observer: Default::default(),
        }))
    }

    /// The stored session, checked with Hearth when it answers.
    pub async fn restore(&self) -> Result<Restored, CoreError> {
        // Whose session is kept, read before the check may forget it.
        let user = self.session.kept_user();
        match self.session.restore().await? {
            session::Restored::SignedOut => {
                self.remove_files(user);
                Ok(Restored { account: None, offline: false })
            }
            session::Restored::Wiped => {
                self.remove_files(user);
                self.observer.wiped();
                Ok(Restored { account: None, offline: false })
            }
            session::Restored::SignedIn { account, offline } => {
                self.open_files(account.user_id)?;
                Ok(Restored { account: Some(account.into()), offline })
            }
        }
    }

    /// The session kept on the device, opened without asking Hearth: the
    /// account and its cached folders are readable at once, so the app's
    /// first frame draws signed in from the cache (plan 5.4's cold start
    /// leaves no time for a round trip). `restore` then checks the session
    /// with Hearth. None: nothing is kept, show sign-in.
    pub fn restore_kept(&self) -> Result<Option<Account>, CoreError> {
        let Some(account) = self.session.restore_kept() else { return Ok(None) };
        self.open_files(account.user_id)?;
        Ok(Some(account.into()))
    }

    /// The account kept from the last sign-in or restore, without asking
    /// Hearth: lets the first frame draw signed in.
    pub fn account(&self) -> Option<Account> {
        self.session.account().map(Into::into)
    }

    /// Sign-in, step one.
    pub async fn sign_in(&self, login: String, password: String) -> Result<SignInStep, CoreError> {
        let step = self.session.sign_in(&login, &password).await?;
        self.step(step)
    }

    /// Sign-in, step two with a code.
    pub async fn second_factor(&self, method: CodeMethod, code: String) -> Result<SignInStep, CoreError> {
        let m = match method {
            CodeMethod::Totp => session::CodeMethod::Totp,
            CodeMethod::BackupCode => session::CodeMethod::BackupCode,
        };
        let step = self.session.second_factor(m, &code).await?;
        self.step(step)
    }

    /// Sign-in, step two with a passkey: the prompt.
    pub async fn second_factor_passkey_begin(&self) -> Result<PasskeyRequest, CoreError> {
        let r = self.session.second_factor_passkey_begin().await?;
        Ok(PasskeyRequest { id: r.id, request_json: r.request_json })
    }

    /// Sign-in, step two with a passkey: the answer (WebAuthn JSON).
    pub async fn second_factor_passkey_finish(&self, credential_json: String) -> Result<SignInStep, CoreError> {
        let step = self.session.second_factor_passkey_finish(&credential_json).await?;
        self.step(step)
    }

    /// A passkey alone: the prompt.
    pub async fn passkey_begin(&self) -> Result<PasskeyRequest, CoreError> {
        let r = self.session.passkey_begin().await?;
        Ok(PasskeyRequest { id: r.id, request_json: r.request_json })
    }

    /// A passkey alone: the answer.
    pub async fn passkey_finish(&self, id: String, credential_json: String) -> Result<SignInStep, CoreError> {
        let step = self.session.passkey_finish(&id, &credential_json).await?;
        self.step(step)
    }

    /// Signed in: a one-time code that signs `client` ("talk") in on this
    /// device, for the Hearth app to hand to Hearth Talk (its URL or the
    /// shared keychain group; never the network). It works once, within a
    /// minute, and Talk's session ends when this one ends.
    pub async fn app_handoff(&self, client: String) -> Result<String, CoreError> {
        let r = self.session.app_handoff(&client, &self.config.device_name, &self.config.platform).await;
        Ok(self.signed_out_check(r)?.0)
    }

    /// Hearth Talk's side: signs in with the Hearth app's code; the session
    /// is kept in this app's own secret store like any sign-in.
    pub async fn sign_in_handoff(&self, code: String) -> Result<SignInStep, CoreError> {
        let step = self.session.sign_in_handoff(&code).await?;
        self.step(step)
    }

    /// Begins signing in on the server's own web page, for `client`
    /// (`hearth`, `talk`): the page to open in the system's browser sheet.
    pub async fn web_sign_in_begin(&self, client: String) -> Result<String, CoreError> {
        Ok(self.session.web_sign_in_begin(&client, &self.config.device_name, &self.config.platform).await?)
    }

    /// Ends it with the address the browser came back to. None: the person
    /// cancelled there, or the address answers no sign-in of this app's.
    pub async fn web_sign_in_finish(&self, answer: String) -> Result<Option<SignInStep>, CoreError> {
        match self.session.web_sign_in_finish(&answer).await? {
            Some(step) => Ok(Some(self.step(step)?)),
            None => Ok(None),
        }
    }

    /// Back to the start of sign-in.
    pub fn cancel_sign_in(&self) {
        self.session.cancel();
    }

    /// Reads the account again.
    pub async fn refresh_account(&self) -> Result<Account, CoreError> {
        let r = self.session.refresh().await;
        Ok(self.signed_out_check(r)?.into())
    }

    /// Signs out and removes this account's data from the device.
    pub async fn sign_out(&self) {
        let user = self.session.kept_user();
        self.session.sign_out().await;
        self.remove_files(user);
    }

    /// Starts connecting this device for sync; open `verify_url` in the
    /// system browser.
    pub async fn connect_device_begin(&self, name: String) -> Result<DeviceGrant, CoreError> {
        let client = format!("hearth-native/{}", self.config.version);
        let g = self.session.connect_device_begin(&name, &self.config.platform, &client).await?;
        Ok(DeviceGrant { verify_url: g.verify_url, code: g.code, expires_in: g.expires_in, interval: g.interval })
    }

    /// Polls the grant (every `interval` seconds).
    pub async fn connect_device_poll(&self) -> Result<GrantState, CoreError> {
        Ok(match self.session.connect_device_poll().await? {
            session::GrantState::Pending => GrantState::Pending,
            session::GrantState::Connected { device_id } => GrantState::Connected { device_id },
            session::GrantState::Denied => GrantState::Denied,
            session::GrantState::Expired => GrantState::Expired,
        })
    }

    /// The sync device's id, when connected.
    pub fn sync_device(&self) -> Option<String> {
        self.session.sync_device()
    }

    /// Mails a sign-in code (and its link) to `address`.
    pub async fn email_code_start(&self, address: String) -> Result<(), CoreError> {
        Ok(self.session.email_code_start(&address).await?)
    }

    /// Signs in with a mailed code typed into the app.
    pub async fn email_code_verify(&self, address: String, code: String) -> Result<SignInStep, CoreError> {
        let step = self.session.email_code_verify(&address, &code).await?;
        self.step(step)
    }

    /// Opens a mailed sign-in link (`https://<host>/app/signin/code#...`):
    /// signs in when this device started it, else hands the code back.
    pub async fn sign_in_link(&self, url: String) -> Result<SignInLink, CoreError> {
        Ok(match self.session.email_link(&url).await? {
            session::LinkOutcome::Step(step) => match self.step(step)? {
                SignInStep::SignedIn { account } => SignInLink::SignedIn { account },
                SignInStep::SecondFactor { methods } => SignInLink::SecondFactor { methods },
            },
            session::LinkOutcome::OtherDevice { address, code } => SignInLink::OtherDevice { address, code },
        })
    }

    /// "Sign in here": a link started on another device, used on this one.
    pub async fn sign_in_link_here(&self, address: String, code: String) -> Result<SignInStep, CoreError> {
        let step = self.session.email_code_here(&address, &code).await?;
        self.step(step)
    }

    /// A one-time ticket for a web screen at `next` (a path of the site).
    pub async fn web_ticket(&self, next: String) -> Result<WebTicket, CoreError> {
        let r = self.session.web_ticket(&next).await;
        let t = self.signed_out_check(r)?;
        Ok(WebTicket { exchange_url: t.exchange_url, ticket: t.ticket, next: t.next, expires_in: t.expires_in })
    }

    /// Registers this app's push token so Hearth's notifications reach
    /// the device while the app is closed: the FCM token on Android (no
    /// environment), APNs' device token (hex) with its environment
    /// (`production` or `development`) on Apple. Call it after each
    /// sign-in and whenever the platform hands out a new token; signing
    /// out stops the pushes.
    pub async fn register_push(&self, token: String, apns_environment: Option<String>) -> Result<(), CoreError> {
        let platform = if self.config.platform == "ipados" { "ios" } else { self.config.platform.as_str() };
        Ok(self.session.register_push(platform, &token, apns_environment.as_deref()).await?)
    }

    /// Sends a problem report to the Hearth signed in to (Settings' Report a
    /// problem), with this app's platform, version and build; `device` is
    /// the device's kind, `text` what the app kept (Diagnostics). Answers
    /// the report's id. Offline: CoreError::Offline (the app then offers
    /// the share sheet).
    pub async fn send_report(&self, device: String, text: String) -> Result<i64, CoreError> {
        let platform = if self.config.platform == "ipados" { "ios".to_string() } else { self.config.platform.clone() };
        let report = session::ProblemReport {
            platform,
            version: self.config.version.clone(),
            build: self.config.build,
            device,
            text,
        };
        Ok(self.session.send_report(&report).await?)
    }

    /// The server's API version and the oldest builds it serves.
    pub async fn native_info(&self) -> Result<NativeInfo, CoreError> {
        let i = self.session.native_info().await?;
        Ok(NativeInfo { api: i.api, min_ios: i.min_ios, min_macos: i.min_macos, min_android: i.min_android })
    }

    /// The API version the server last answered with, and this core's.
    pub fn api_versions(&self) -> Vec<u32> {
        vec![self.session.api().server_api(), hearth_core_api::API_VERSION]
    }
}

impl Hearth {
    fn step(&self, step: session::Step) -> Result<SignInStep, CoreError> {
        Ok(match step {
            session::Step::SignedIn(a) => {
                self.open_files(a.user_id)?;
                SignInStep::SignedIn { account: a.into() }
            }
            session::Step::SecondFactor { methods } => SignInStep::SecondFactor { methods },
        })
    }

    /// The session is gone (a 401 found by Talk, here or in its background
    /// work): forgotten, the account's data removed, the app told, as for
    /// the core's own calls (signed_out_check).
    pub(crate) fn session_gone(&self, wiped: bool) {
        // None when the session's own guard already forgot it: the open
        // account's files then say whose it was (remove_files).
        let user = self.session.kept_user();
        self.session.forget();
        self.remove_files(user);
        if wiped {
            self.observer.wiped();
        } else {
            self.observer.signed_out();
        }
    }

    /// Tells the app when a call found the session gone or the device
    /// wiped. Either way nothing of the account stays in the core's folder;
    /// a wipe also has the app delete what it holds itself.
    fn signed_out_check<T, E: Into<CoreError>>(&self, r: Result<T, E>) -> Result<T, CoreError> {
        let r = r.map_err(Into::into);
        if let Err(e @ (CoreError::SignedOut | CoreError::Wiped)) = &r {
            self.session_gone(matches!(e, CoreError::Wiped));
        }
        r
    }

    fn store_path(&self, user_id: i64) -> PathBuf {
        PathBuf::from(&self.config.data_dir).join(format!("account-{user_id}.sqlite"))
    }

    /// The account's folder: copies, thumbnails, staging, step files.
    fn account_dir(&self, user_id: i64) -> PathBuf {
        PathBuf::from(&self.config.data_dir).join(format!("account-{user_id}"))
    }

    fn open_files(&self, user_id: i64) -> Result<(), CoreError> {
        let mut f = self.files.lock().unwrap_or_else(|e| e.into_inner());
        if f.as_ref().is_some_and(|(id, _)| *id == user_id) {
            return Ok(());
        }
        let store = Arc::new(Store::open(&self.store_path(user_id))?);
        let dir = self.account_dir(user_id);
        let transfers = Arc::new(Transfers::new(store.clone(), dir.clone()));
        transfers.set_metered(self.metered.load(std::sync::atomic::Ordering::Relaxed));
        let sink = Arc::new(notes::Sink(self.notes_observer.clone()));
        *self.notes.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(Arc::new(hearth_core_notes::Notes::new(store.clone(), dir.clone(), sink)));
        let sink = Arc::new(tasks::Sink(self.tasks_observer.clone()));
        *self.tasks.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(Arc::new(hearth_core_tasks::Tasks::new(store.clone(), sink)));
        let sink = Arc::new(bell::Sink(self.bell_observer.clone()));
        *self.bell.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(Arc::new(hearth_core_bell::Bell::new(store.clone(), sink)));
        *f = Some((user_id, Arc::new(Files::new(store, transfers, dir))));
        drop(f);
        // Another account's connection never outlives it (remove_files
        // drops it; this covers an account opened over another).
        drop(self.live.lock().unwrap_or_else(|e| e.into_inner()).take());
        if self.front.load(std::sync::atomic::Ordering::SeqCst) {
            self.live_tap()?;
        }
        Ok(())
    }

    /// Closes the account's files and removes every account's store from
    /// the device (one account at a time is signed in, and a store left
    /// by an earlier one is nobody's), and Talk's keys from the secret
    /// store. `user`: whose session ended, when the caller could still
    /// read it; else the account whose files are open.
    fn remove_files(&self, user: Option<i64>) {
        // The account's live connection closes first: nothing follows it
        // into the store removed below.
        drop(self.live.lock().unwrap_or_else(|e| e.into_inner()).take());
        *self.watched.lock().unwrap_or_else(|e| e.into_inner()) = live::Watched::default();
        let open = self.files.lock().unwrap_or_else(|e| e.into_inner()).take().map(|(id, _)| id);
        // Talk's keys go whether or not Talk was opened in this process
        // (they were kept by an earlier one).
        match self.talk.lock().unwrap_or_else(|e| e.into_inner()).take() {
            Some(t) => t.sign_out(),
            None => {
                if let Some(id) = user.or(open) {
                    hearth_core_talk::forget_secrets(&Secrets(self.secrets.clone()), id);
                }
            }
        }
        drop(self.notes.lock().unwrap_or_else(|e| e.into_inner()).take());
        if let Some(t) = self.tasks.lock().unwrap_or_else(|e| e.into_inner()).take() {
            // Its run loop ends; the account's rows go with the store below.
            t.stop();
        }
        if let Some(b) = self.bell.lock().unwrap_or_else(|e| e.into_inner()).take() {
            b.stop();
        }
        let Ok(dir) = std::fs::read_dir(&self.config.data_dir) else { return };
        for f in dir.flatten() {
            if f.file_name().to_string_lossy().starts_with("account-") {
                // The store, its WAL files, and the account's folder of
                // copies: nothing of the account stays on the device.
                if f.path().is_dir() {
                    let _ = std::fs::remove_dir_all(f.path());
                } else {
                    let _ = std::fs::remove_file(f.path());
                }
            }
        }
    }

    fn notes(&self) -> Result<Arc<hearth_core_notes::Notes>, CoreError> {
        self.notes.lock().unwrap_or_else(|e| e.into_inner()).clone().ok_or(CoreError::SignedOut)
    }

    fn tasks(&self) -> Result<Arc<hearth_core_tasks::Tasks>, CoreError> {
        self.tasks.lock().unwrap_or_else(|e| e.into_inner()).clone().ok_or(CoreError::SignedOut)
    }

    /// The signed-in account's bell (bell.rs).
    fn the_bell(&self) -> Result<Arc<hearth_core_bell::Bell>, CoreError> {
        self.bell.lock().unwrap_or_else(|e| e.into_inner()).clone().ok_or(CoreError::SignedOut)
    }

    /// The signed-in account's store (Files' and Talk's rows in one file).
    fn account_store(&self, user_id: i64) -> Result<Arc<Store>, CoreError> {
        self.open_files(user_id)?;
        self.files
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|(_, f)| f.shared_store())
            .ok_or(CoreError::SignedOut)
    }

    /// The transfers' notices to the observer, for the app's transfer log.
    fn tell_notices(&self, f: &Files) {
        for n in f.transfers().take_notices() {
            self.observer.transfer_notice(n);
        }
    }

    fn files(&self) -> Result<Arc<Files>, CoreError> {
        self.files
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|(_, f)| f.clone())
            .ok_or(CoreError::SignedOut)
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod pdf_tests;
