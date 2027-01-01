//! Connecting this device for sync: Hearth's device grant (docs/sync-api.md
//! in the Hearth repository, section 3).
//!
//! The device never sees the password. It starts a grant with the SHA-256
//! of a verifier only it knows, opens the grant's page in the system
//! browser (never a web view: passkeys and saved passwords live in the
//! browser), the person presses Allow there, and the device collects its
//! token by showing the verifier. Approval in the browser ("browser") is
//! asked for only when the server's hello lists `grant-browser`; a server
//! without it gets a code grant, whose code the app shows.

use super::{Secrets, Session, keys};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hearth_core_api::{Error, types};
use rand::RngCore as _;
use sha2::{Digest, Sha256};
use std::sync::Mutex;

/// A grant started: what the app opens and how often it asks.
#[derive(Debug, Clone, PartialEq)]
pub struct DeviceGrant {
    /// The page to open in the system browser.
    pub verify_url: String,
    /// A code grant's code, shown by the app; empty for a browser grant.
    pub code: String,
    /// Seconds the grant lives.
    pub expires_in: u64,
    /// Seconds between polls.
    pub interval: u64,
}

/// A poll's answer.
#[derive(Debug, Clone, PartialEq)]
pub enum GrantState {
    /// Nobody decided yet: ask again after the interval.
    Pending,
    /// Allowed: the device token is stored.
    Connected {
        /// The new device's id.
        device_id: String,
    },
    /// The person pressed Cancel.
    Denied,
    /// The grant ran out or is unknown: start a new one.
    Expired,
}

/// The grant in progress (memory only: the verifier never leaves it).
#[derive(Default)]
pub(crate) struct Grants(Mutex<Option<(String, String)>>);

impl Session {
    /// Starts a grant for this device under `name` (what the person sees).
    pub async fn connect_device_begin(&self, name: &str, platform: &str, client: &str) -> Result<DeviceGrant, Error> {
        let hello = self.api().sync_hello().await?;
        let browser = hello.features.iter().any(|f| f == "grant-browser");
        let mut raw = [0u8; 32];
        rand::rng().fill_bytes(&mut raw);
        let verifier = URL_SAFE_NO_PAD.encode(raw);
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let out = self
            .api()
            .sync_grant(&types::SyncGrantInputBody {
                name: name.chars().take(64).collect(),
                // The grant knows no "ipados": an iPad is an iOS device.
                platform: if platform == "ipados" { "ios".into() } else { platform.into() },
                client: client.into(),
                challenge,
                approval: browser.then(|| "browser".to_string()),
            })
            .await?;
        *self.grant.0.lock().unwrap_or_else(|e| e.into_inner()) = Some((out.grant.clone(), verifier));
        Ok(DeviceGrant {
            verify_url: out.verify_url,
            code: out.code.unwrap_or_default(),
            expires_in: out.expires_in.max(0) as u64,
            interval: out.interval.max(1) as u64,
        })
    }

    /// Asks whether the grant was decided; on Allow, keeps the token.
    pub async fn connect_device_poll(&self) -> Result<GrantState, Error> {
        let Some((grant, verifier)) = self.grant.0.lock().unwrap_or_else(|e| e.into_inner()).clone() else {
            return Ok(GrantState::Expired);
        };
        let res = self.api().sync_token(&types::SyncTokenInputBody { grant, verifier }).await;
        let state = match res {
            Ok(out) if out.token.as_deref().is_some_and(|t| !t.is_empty()) => {
                let device_id = out.device.map(|d| d.id).unwrap_or_default();
                store_device(&*self.secrets, out.token.as_deref().unwrap_or_default(), &device_id);
                GrantState::Connected { device_id }
            }
            Ok(_) => return Ok(GrantState::Pending),
            Err(Error::Api { code, .. }) if code == "grant_denied" => GrantState::Denied,
            Err(Error::Api { status: 404 | 410, .. }) => GrantState::Expired,
            Err(Error::Api { code, .. }) if code.contains("expired") || code == "not_found" => GrantState::Expired,
            Err(e) => return Err(e),
        };
        *self.grant.0.lock().unwrap_or_else(|e| e.into_inner()) = None;
        Ok(state)
    }

    /// Whether this device is connected for sync.
    pub fn sync_device(&self) -> Option<String> {
        self.secrets.get(keys::SYNC_TOKEN).and(self.secrets.get(keys::SYNC_DEVICE))
    }
}

fn store_device(secrets: &dyn Secrets, token: &str, device_id: &str) {
    secrets.set(keys::SYNC_TOKEN, token);
    secrets.set(keys::SYNC_DEVICE, device_id);
}
