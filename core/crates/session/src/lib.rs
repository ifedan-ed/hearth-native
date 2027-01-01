//! hearth-core-session: signing in, staying signed in, connecting the
//! device for sync and the system's contacts and calendars accounts.
//!
//! Signing in is Hearth's own, as on the web: a password, then a second
//! factor when the account has one (an authenticator code, a backup code
//! or a passkey), or a passkey alone. Every step is sent as an app
//! (`X-Hearth-Client: app`), so the answer carries an app session's token
//! and no cookie. The token lasts until the person signs out: only Hearth
//! answering 401 `unauthorized` ends it here, never the network, a timer
//! or a failed refresh (Maintainer's rule for every app).
//!
//! The token and the last account are kept by the platform's secret store
//! (the Keychain, the Android Keystore), reached through [`Secrets`], so
//! the core never writes a credential to a plain file.
//!
//! A kept session belongs to the Hearth that made it: its origin is kept
//! beside the token, and a core made for another origin never reads the
//! token (the secret store's names are per app, not per server, so a
//! change of server must not carry the token along).
//!
//! Sync has its own credential: a device token from the device grant
//! (Hearth's docs/sync-api.md, section 3), approved by the person in the
//! system browser. The sync engine uses it; browsing uses the app session.

mod accounts;
mod email;
mod grant;
mod phone;
mod signing;
mod web;

pub use accounts::{DavAccount, DavAccountState, DavProfile, ProfileMailbox};
pub use email::{LinkOutcome, SignInLink, parse_link};
pub use grant::{DeviceGrant, GrantState};
pub use phone::{kept_account_id, phone_key, push_is_anothers};
pub use signing::{MarkRole, MarkSource, SignBox, SignWith, SignatureMark, Signed, SigningCertificates};
pub use web::{NativeInfo, ProblemReport, WebTicket};

use hearth_core_api::{Client, Error, types};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};

/// The platform's secret store. The apps implement it over the Keychain
/// (an access group shared with their extensions) and the Keystore.
pub trait Secrets: Send + Sync {
    /// The value stored under `key`, if any.
    fn get(&self, key: &str) -> Option<String>;
    /// Stores `value` under `key`, replacing what was there.
    fn set(&self, key: &str, value: &str);
    /// Removes `key`; removing a missing key is no error.
    fn delete(&self, key: &str);
}

/// The keys the core keeps in [`Secrets`].
pub mod keys {
    /// The app session's token.
    pub const SESSION: &str = "session";
    /// The origin of the Hearth the session is for (`https://host`).
    pub const ORIGIN: &str = "origin";
    /// The signed-in account, as JSON, so the app opens offline.
    pub const ACCOUNT: &str = "account";
    /// The sync device's token (`hsd_...`).
    pub const SYNC_TOKEN: &str = "sync-token";
    /// The sync device's id (`d_...`).
    pub const SYNC_DEVICE: &str = "sync-device";
    /// The phone's key for push ([`super::phone_key`]): the install's, not
    /// a person's, so it stays at every sign-out.
    pub const PHONE: &str = "phone-key";
}

/// The signed-in person and what the apps need to draw their frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Account {
    /// Hearth's user id.
    pub user_id: i64,
    /// The username.
    pub username: String,
    /// The name to show.
    pub display_name: String,
    /// The apps this person has, in the web launcher's order.
    pub apps: Vec<AppLink>,
    /// The instance's name (theming).
    pub instance_name: String,
    /// The instance's primary colour, `#rrggbb` (theming): an accent only.
    pub primary: String,
    /// What Office offers this person (Hearth's Boot.office). Default for
    /// an account kept by a build from before it: Office off until Hearth
    /// is read again. Boxed: the account rides in the sign-in steps and
    /// what a start found, which stay small.
    #[serde(default)]
    pub office: Box<Office>,
}

/// Office for one person, as Hearth's boot says it (internal/office,
/// Capabilities): whether it is on, which extensions open in it and which
/// of those it edits, and the format of new documents.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Office {
    /// Office is available to the person.
    pub enabled: bool,
    /// Extensions that open in Office (lower case, no dot).
    pub extensions: Vec<String>,
    /// Those the editor edits; the rest open read only.
    pub edit: Vec<String>,
    /// New documents' format: `ooxml` (docx, xlsx, pptx) or `odf` (odt,
    /// ods, odp).
    pub format: String,
}

/// One app of the launcher.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppLink {
    /// Hearth's id of the app (`files`, `mail`, ...).
    pub id: String,
    /// Its name.
    pub name: String,
    /// Its path on the web (`/files`).
    pub path: String,
}

impl Account {
    fn from_boot(b: &types::Boot) -> Option<Account> {
        let u = b.user.as_ref()?;
        let theming = b.theming.clone().unwrap_or_default();
        Some(Account {
            user_id: u.id,
            username: u.username.clone(),
            display_name: if u.display_name.is_empty() { u.username.clone() } else { u.display_name.clone() },
            apps: b
                .apps
                .iter()
                .map(|a| AppLink { id: a.id.clone(), name: a.name.clone(), path: a.path.clone() })
                .collect(),
            instance_name: if theming.name.is_empty() { "Hearth".into() } else { theming.name },
            primary: theming.primary,
            office: Box::new(
                b.office
                    .as_ref()
                    .map(|o| Office {
                        enabled: o.enabled,
                        extensions: o.extensions.clone(),
                        edit: o.edit.clone(),
                        format: o.format.clone(),
                    })
                    .unwrap_or_default(),
            ),
        })
    }
}

/// The organisation's rules for links (Hearth's Boot.sharing): what the
/// sharing screen offers. Hearth judges every link by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinkRules {
    /// Links may be made.
    pub allowed: bool,
    /// Every link needs a password.
    pub password: bool,
}

/// Where a sign-in step left things.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// Signed in.
    SignedIn(Account),
    /// The password was right; a second factor is due within five
    /// minutes. `methods`: `totp`, `backup_code`, `passkey`.
    SecondFactor {
        /// The kinds this account has.
        methods: Vec<String>,
    },
}

/// What [`Session::restore`] found at start.
#[derive(Debug, Clone, PartialEq)]
pub enum Restored {
    /// No session stored.
    SignedOut,
    /// Hearth wiped this device while the app was closed: the session is
    /// forgotten, and the app deletes the rest of the account's data.
    Wiped,
    /// Signed in; `offline` when Hearth did not answer and the account
    /// is the one kept from last time.
    SignedIn {
        /// The account.
        account: Account,
        /// Read from the secret store, not from Hearth.
        offline: bool,
    },
}

/// A passkey prompt: `request_json` is the WebAuthn request options
/// (`publicKey`) as Hearth sent them, handed to the platform's passkey
/// API whole; `id` names the prompt when its answer is sent back.
#[derive(Debug, Clone, PartialEq)]
pub struct PasskeyRequest {
    /// The prompt's id (empty for a second factor).
    pub id: String,
    /// The options, JSON.
    pub request_json: String,
}

/// The second factor's code kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeMethod {
    /// A code from an authenticator app.
    Totp,
    /// One of the backup codes.
    BackupCode,
}

/// One person's session with one Hearth.
pub struct Session {
    /// The client of who is signed in now (or of nobody): changed whole at
    /// each sign-in and end (`turn`), so work holds the one it began with.
    api: RwLock<Client>,
    /// The kept session was found to be another's ([`Session::forget`]).
    passed_on: AtomicBool,
    secrets: Arc<dyn Secrets>,
    /// The pending sign-in's token (memory only: it lives five minutes).
    pending: Mutex<Option<String>>,
    account: RwLock<Option<Account>>,
    grant: grant::Grants,
}

impl Session {
    /// A session over `api`, keeping its credentials in `secrets`.
    pub fn new(api: Client, secrets: Arc<dyn Secrets>) -> Self {
        Session {
            api: RwLock::new(api),
            passed_on: AtomicBool::new(false),
            secrets,
            pending: Mutex::new(None),
            account: RwLock::new(None),
            grant: grant::Grants::default(),
        }
    }

    /// The client, carrying the session's token once signed in. It stays
    /// this session's: once that ends, its calls answer
    /// [`Error::Offline`]. Work of several calls takes it once.
    pub fn api(&self) -> Client {
        self.api.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Another session from here on (`None`: nobody's); the one before is
    /// over.
    fn turn(&self, token: Option<String>) {
        let mut api = self.api.write().unwrap_or_else(|e| e.into_inner());
        if !api.carries(token.as_deref()) {
            let next = api.with_session(token);
            std::mem::replace(&mut *api, next).end();
        }
    }

    /// The signed-in account, if any.
    pub fn account(&self) -> Option<Account> {
        self.account.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// At start: the stored session, checked with Hearth when it answers.
    /// Offline, the account kept from last time is used, so the app opens
    /// signed in with its cache.
    pub async fn restore(&self) -> Result<Restored, Error> {
        let Some(token) = self.kept_token() else { return Ok(Restored::SignedOut) };
        self.turn(Some(token));
        let kept = self.kept_account();
        let api = self.api();
        match api.me().await {
            Ok(boot) => match Account::from_boot(&boot) {
                Some(a) => {
                    self.keep(&a);
                    Ok(Restored::SignedIn { account: a, offline: false })
                }
                None => {
                    self.forget();
                    Ok(Restored::SignedOut)
                }
            },
            Err(Error::SignedOut) => {
                self.forget();
                Ok(Restored::SignedOut)
            }
            Err(Error::Wiped) => {
                self.forget();
                Ok(Restored::Wiped)
            }
            // Signed out (or in again) while Hearth was asked: what was
            // kept then is nobody's now.
            Err(e) if api.is_over() => Err(e),
            // Hearth not reachable, or refusing this build: open with what
            // was kept, still signed in; the error is for the app to show.
            Err(e) => match kept {
                Some(a) => {
                    *self.account.write().unwrap_or_else(|e| e.into_inner()) = Some(a.clone());
                    if e == Error::UpdateRequired {
                        Err(e)
                    } else {
                        Ok(Restored::SignedIn { account: a, offline: true })
                    }
                }
                None => Err(e),
            },
        }
    }

    /// At start, before Hearth is asked: the session and account kept on
    /// the device, taken as they are, so the first frame draws signed in
    /// from the cache (the cold-start budget, plan 5.4, allows no round
    /// trip). [`Session::restore`] then checks them with Hearth. None when
    /// nothing complete is kept: the app shows sign-in.
    pub fn restore_kept(&self) -> Option<Account> {
        let token = self.kept_token()?;
        let account = self.kept_account()?;
        self.turn(Some(token));
        *self.account.write().unwrap_or_else(|e| e.into_inner()) = Some(account.clone());
        Some(account)
    }

    /// The person whose session this device holds for this Hearth: signed
    /// in now, or as kept. What a sign-out cleans up after (Talk's keys
    /// are named by person); None for a session kept for another origin,
    /// which is not this core's to clean.
    pub fn kept_user(&self) -> Option<i64> {
        if let Some(a) = self.account() {
            return Some(a.user_id);
        }
        match self.secrets.get(keys::ORIGIN) {
            Some(kept) if kept != self.api().origin() => None,
            _ => self.kept_account().map(|a| a.user_id),
        }
    }

    /// The kept session's token, only for the Hearth it was made by: a
    /// token kept for another origin is not read (and not removed: it is
    /// still that Hearth's session), so it is never sent to a server the
    /// person did not sign in to. A token kept before origins were (an
    /// install updated while signed in) is bound to this client's origin
    /// now, once.
    fn kept_token(&self) -> Option<String> {
        let token = self.secrets.get(keys::SESSION)?;
        let here = self.api().origin();
        match self.secrets.get(keys::ORIGIN) {
            Some(kept) if kept == here => Some(token),
            Some(_) => None,
            None => {
                self.secrets.set(keys::ORIGIN, &here);
                Some(token)
            }
        }
    }

    /// The account kept by the last sign-in or restore.
    fn kept_account(&self) -> Option<Account> {
        self.secrets.get(keys::ACCOUNT).and_then(|j| serde_json::from_str(&j).ok())
    }

    /// Step one: username or email, and password.
    pub async fn sign_in(&self, login: &str, password: &str) -> Result<Step, Error> {
        self.cancel();
        let boot =
            self.api().signin(&types::SigninInputBody { login: login.into(), password: password.into() }).await?;
        self.finish(boot)
    }

    /// Step two: a code.
    pub async fn second_factor(&self, method: CodeMethod, code: &str) -> Result<Step, Error> {
        let pending = self.pending_client()?;
        let body = types::CodeInputBody { code: code.split_whitespace().collect() };
        let boot = match method {
            CodeMethod::Totp => pending.signin_totp(&body).await?,
            CodeMethod::BackupCode => pending.signin_backup_code(&body).await?,
        };
        self.finish(boot)
    }

    /// Step two with a passkey: the prompt's options.
    pub async fn second_factor_passkey_begin(&self) -> Result<PasskeyRequest, Error> {
        let opts = self.pending_client()?.signin_passkey_begin().await?;
        Ok(PasskeyRequest { id: String::new(), request_json: self.own_prompt(&opts)? })
    }

    /// Step two with a passkey: the platform's answer (WebAuthn JSON).
    pub async fn second_factor_passkey_finish(&self, credential_json: &str) -> Result<Step, Error> {
        let cred = parse_credential(credential_json)?;
        let boot = self.pending_client()?.signin_passkey_finish(&cred).await?;
        self.finish(boot)
    }

    /// A passkey alone: the prompt's options.
    pub async fn passkey_begin(&self) -> Result<PasskeyRequest, Error> {
        self.cancel();
        let out = self.api().passkey_begin().await?;
        let id = out.get("id").and_then(|v| v.as_str()).unwrap_or_default().to_string();
        let opts = out.get("options").cloned().unwrap_or_default();
        Ok(PasskeyRequest { id, request_json: self.own_prompt(&opts)? })
    }

    /// A passkey alone: the platform's answer.
    pub async fn passkey_finish(&self, id: &str, credential_json: &str) -> Result<Step, Error> {
        let cred = parse_credential(credential_json)?;
        let boot = self.api().passkey_finish(Some(id), &cred).await?;
        self.finish(boot)
    }

    /// Signed in here: a one-time code that signs another Hearth app in on
    /// this device (Hearth Talk), and the seconds it waits. The other app
    /// exchanges it with [`Session::sign_in_handoff`] for a session of its
    /// own, which ends when this one ends (Hearth's internal/auth
    /// handoff.go).
    pub async fn app_handoff(&self, client: &str, device_name: &str, platform: &str) -> Result<(String, u64), Error> {
        let body = types::AppHandoffInputBody {
            client: client.into(),
            device_name: device_name.into(),
            platform: platform.into(),
        };
        let out = self.guard(self.api().app_handoff(&body).await)?;
        Ok((out.code, out.expires_in.max(0) as u64))
    }

    /// Signs in with a code another Hearth app made on this device: a
    /// session of this app's own, kept like any sign-in.
    pub async fn sign_in_handoff(&self, code: &str) -> Result<Step, Error> {
        self.cancel();
        let boot = self.api().app_handoff_exchange(&types::AppHandoffExchangeInputBody { code: code.into() }).await?;
        self.finish(boot)
    }

    /// The `publicKey` member of WebAuthn request options, as JSON: the
    /// form both platforms' passkey APIs take (Android's Credential Manager
    /// reads it as is; the Apple app reads the challenge, the relying party
    /// and the allowed credentials from it).
    ///
    /// Only for this server's own passkeys: `rpId` must be there and be the
    /// host this client talks to. The system lets the app use the passkeys
    /// of several servers, and it cannot tell which of them asks, so a
    /// hostile one could otherwise hand on another Hearth's challenge under
    /// that Hearth's name and sign in there with the answer. Hearth always
    /// sends exactly its host (PUBLIC_URL's), never a domain above it, so
    /// nothing wider is allowed.
    ///
    /// No WebAuthn extension goes with it: Hearth asks for none at sign-in,
    /// so none is allowed. One of them, PRF, has the passkey give a secret,
    /// and Talk's keys open with the secret for one published input
    /// (hearth-core-talk's keys.rs, which makes its own prompt): a server
    /// that asked for it here would have the person's Talk key.
    fn own_prompt(&self, options: &serde_json::Value) -> Result<String, Error> {
        let pk = options.get("publicKey").unwrap_or(options);
        let origin = self.api().origin();
        let here = url::Url::parse(&origin).ok().and_then(|u| u.host_str().map(str::to_ascii_lowercase));
        let asked = pk.get("rpId").and_then(|v| v.as_str()).unwrap_or_default();
        if asked.is_empty() || here.as_deref() != Some(asked.to_ascii_lowercase().as_str()) {
            return Err(Error::Api {
                status: 403,
                code: "passkey_of_another_server".into(),
                message: "This server asked for another server's passkey".into(),
            });
        }
        let mut pk = pk.clone();
        if let Some(o) = pk.as_object_mut() {
            o.remove("extensions");
        }
        serde_json::to_string(&pk).map_err(|e| Error::Decode(e.to_string()))
    }

    /// Back to the start of signing in.
    pub fn cancel(&self) {
        *self.pending.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    /// Reads the account again (apps, theming).
    pub async fn refresh(&self) -> Result<Account, Error> {
        let boot = self.guard(self.api().me().await)?;
        let a = Account::from_boot(&boot).ok_or_else(|| Error::Decode("no user in the answer".into()))?;
        self.keep(&a);
        Ok(a)
    }

    /// The rules for links, as Hearth has them now (an administrator may
    /// have changed them since the app started).
    pub async fn link_rules(&self) -> Result<LinkRules, Error> {
        let rules = self.guard(self.api().me().await)?.sharing.unwrap_or_default();
        Ok(LinkRules {
            allowed: !rules.no_links.unwrap_or_default(),
            password: rules.link_password.unwrap_or_default(),
        })
    }

    /// Signs out: Hearth ends the session (and stops this phone's
    /// pushes); signed out here even when Hearth cannot be reached, as
    /// the session then ends by itself when unused.
    pub async fn sign_out(&self) {
        if self.api().has_token() {
            let _ = self.api().signout().await;
        }
        self.forget();
    }

    /// Passes a call's result through, signing out on [`Error::SignedOut`]
    /// and [`Error::Wiped`]. Every call made with the session's token goes
    /// through here.
    pub fn guard<T>(&self, r: Result<T, Error>) -> Result<T, Error> {
        if let Err(Error::SignedOut | Error::Wiped) = &r {
            self.forget();
        }
        r
    }

    fn pending_client(&self) -> Result<Client, Error> {
        let t = self.pending.lock().unwrap_or_else(|e| e.into_inner()).clone();
        // No pending sign-in (it was cancelled): as Hearth would answer.
        t.map(|t| self.api().with_token(&t)).ok_or(Error::Api {
            status: 401,
            code: "pending_expired".into(),
            message: "Sign in again".into(),
        })
    }

    fn finish(&self, boot: types::Boot) -> Result<Step, Error> {
        let token = boot
            .token
            .clone()
            .filter(|t| !t.is_empty())
            .ok_or_else(|| Error::Decode("Hearth sent no app session".into()))?;
        if let Some(methods) = boot.pending.clone().filter(|m| !m.is_empty()) {
            *self.pending.lock().unwrap_or_else(|e| e.into_inner()) = Some(token);
            return Ok(Step::SecondFactor { methods });
        }
        self.cancel();
        let account = Account::from_boot(&boot).ok_or_else(|| Error::Decode("no user in the answer".into()))?;
        self.secrets.set(keys::ORIGIN, &self.api().origin());
        self.secrets.set(keys::SESSION, &token);
        self.turn(Some(token));
        self.keep(&account);
        Ok(Step::SignedIn(account))
    }

    fn keep(&self, a: &Account) {
        if let Ok(j) = serde_json::to_string(a) {
            self.secrets.set(keys::ACCOUNT, &j);
        }
        *self.account.write().unwrap_or_else(|e| e.into_inner()) = Some(a.clone());
    }

    /// Forgets every credential of this person on the device (Hearth is
    /// not asked: for when it already said the session is gone). When
    /// another process of the app signed somebody in meanwhile (an
    /// extension of Apple's still holds the session before), what is kept
    /// is theirs and stays ([`Session::passed_on`]).
    pub fn forget(&self) {
        self.cancel();
        let own = self.api();
        if own.has_token() {
            let kept = self.secrets.get(keys::SESSION);
            self.passed_on.store(kept.is_some() && !own.carries(kept.as_deref()), Ordering::SeqCst);
        }
        self.turn(None);
        *self.account.write().unwrap_or_else(|e| e.into_inner()) = None;
        if self.passed_on.load(Ordering::SeqCst) {
            return;
        }
        for k in [keys::SESSION, keys::ORIGIN, keys::ACCOUNT, keys::SYNC_TOKEN, keys::SYNC_DEVICE] {
            self.secrets.delete(k);
        }
    }

    /// Whether the session that ended here had been followed on the device
    /// by another, which another process of the app holds.
    pub fn passed_on(&self) -> bool {
        self.passed_on.load(Ordering::SeqCst)
    }
}

/// The platform's answer as it is sent to Hearth. What extensions gave
/// stays on the device: sign-in asks for none (own_prompt), and PRF's is a
/// secret of the person's, never a server's.
fn parse_credential(json: &str) -> Result<serde_json::Value, Error> {
    let mut v: serde_json::Value =
        serde_json::from_str(json).map_err(|e| Error::Decode(format!("passkey answer: {e}")))?;
    let Some(o) = v.as_object_mut() else {
        return Err(Error::Decode("passkey answer: not an object".into()));
    };
    if o.contains_key("clientExtensionResults") {
        o.insert("clientExtensionResults".into(), serde_json::json!({}));
    }
    Ok(v)
}

#[cfg(test)]
mod tests;
