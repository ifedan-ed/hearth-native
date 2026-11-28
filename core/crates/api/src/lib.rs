//! hearth-core-api: the one way the core talks to Hearth.
//!
//! The transport is written here by hand (headers, the app session's
//! token, errors); the types and one call per operation are generated
//! from Hearth's OpenAPI document by build.rs (see there for why), so a
//! server change that breaks the core is a compile error.
//!
//! Every request carries:
//!   - `X-Hearth-Client: app`: Hearth then makes app sessions (the token in
//!     the answer, never a cookie), so no CSRF token is ever needed;
//!   - `X-Hearth-App: <platform>/<build>`: the server refuses a build older
//!     than its minimum with 426 `app_update_required`, which becomes
//!     [`Error::UpdateRequired`] and the app's "Update Hearth" screen;
//!   - `Authorization: Bearer <token>` once signed in.
//!
//! Only a 401 with the code `unauthorized` means the session is gone
//! ([`Error::SignedOut`]); a wrong password or code is an ordinary
//! [`Error::Api`]. Network trouble is [`Error::Offline`], never a sign-out:
//! the apps stay signed in until the person signs out.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Duration;

include!(concat!(env!("OUT_DIR"), "/generated.rs"));

/// The API version this core is built against (Hearth's `X-Hearth-API`).
pub const API_VERSION: u32 = 1;

/// What went wrong with a call, in the terms the apps act on.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum Error {
    /// Hearth could not be reached (no network, a timeout, TLS trouble).
    #[error("Hearth is not reachable")]
    Offline,
    /// Hearth says the session is gone: the app signs out.
    #[error("signed out")]
    SignedOut,
    /// This build is older than the server accepts.
    #[error("update the app")]
    UpdateRequired,
    /// Hearth refused the request; `message` is Hearth's own words.
    #[error("{message}")]
    Api {
        /// The HTTP status.
        status: u16,
        /// Hearth's error code (`invalid`, `throttled`, ...).
        code: String,
        /// Hearth's message, shown where the request was made.
        message: String,
    },
    /// An answer did not have the shape of the document (a bug).
    #[error("unexpected answer: {0}")]
    Decode(String),
}

impl Error {
    fn encode(e: serde_json::Error) -> Self {
        Error::Decode(format!("encoding a request: {e}"))
    }
}

/// Who is calling: written into `X-Hearth-App`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppId {
    /// `ios`, `ipados`, `macos` or `android`.
    pub platform: String,
    /// The build number (CFBundleVersion, versionCode).
    pub build: u32,
}

/// A client of one Hearth. Cheap to clone; clones share the connection
/// pool and the token.
#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    base: url::Url,
    app: String,
    token: Arc<RwLock<Option<String>>>,
    server_api: Arc<AtomicU32>,
}

impl Client {
    /// A client for the Hearth at `origin` (`https://hearth.example`).
    pub fn new(origin: &str, app: &AppId) -> Result<Self, Error> {
        let mut base = url::Url::parse(origin).map_err(|e| Error::Decode(format!("origin: {e}")))?;
        base.set_path("/api/v1/");
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            // A long wait (sync's /sync/wait) sets its own timeout per call.
            .timeout(Duration::from_secs(60))
            .user_agent(format!("hearth-native/{} ({})", env!("CARGO_PKG_VERSION"), app.platform))
            .build()
            .map_err(|e| Error::Decode(format!("http client: {e}")))?;
        Ok(Client {
            http,
            base,
            app: format!("{}/{}", app.platform, app.build),
            token: Arc::new(RwLock::new(None)),
            server_api: Arc::new(AtomicU32::new(0)),
        })
    }

    /// The same client with its own token, for a step that must not touch
    /// the shared one (the second factor's pending sign-in).
    pub fn with_token(&self, token: &str) -> Self {
        Client { token: Arc::new(RwLock::new(Some(token.to_string()))), ..self.clone() }
    }

    /// Sets or clears the Bearer token every later call carries.
    pub fn set_token(&self, token: Option<String>) {
        *self.token.write().unwrap_or_else(|e| e.into_inner()) = token;
    }

    /// Whether a token is set.
    pub fn has_token(&self) -> bool {
        self.token.read().unwrap_or_else(|e| e.into_inner()).is_some()
    }

    /// The server's API version from its last answer (0 before any).
    pub fn server_api(&self) -> u32 {
        self.server_api.load(Ordering::Relaxed)
    }

    /// The address of a path under the site's root (`/connect/...`).
    pub fn site_url(&self, path: &str) -> String {
        let mut u = self.base.clone();
        u.set_path(path);
        u.to_string()
    }

    /// One JSON call: the generated functions all come here.
    async fn call<T: serde::de::DeserializeOwned>(
        &self,
        method: reqwest::Method,
        path: &str,
        query: &[(&str, String)],
        body: Option<serde_json::Value>,
    ) -> Result<T, Error> {
        let url = self.base.join(path.trim_start_matches('/')).map_err(|e| Error::Decode(format!("path: {e}")))?;
        let mut req = self.http.request(method, url).header("X-Hearth-Client", "app").header("X-Hearth-App", &self.app);
        if !query.is_empty() {
            req = req.query(query);
        }
        if let Some(t) = self.token.read().unwrap_or_else(|e| e.into_inner()).as_deref() {
            req = req.bearer_auth(t);
        }
        if let Some(b) = body {
            req = req.json(&b);
        }
        let res = req.send().await.map_err(|_| Error::Offline)?;
        if let Some(v) = res.headers().get("X-Hearth-API").and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok()) {
            self.server_api.store(v, Ordering::Relaxed);
        }
        let status = res.status().as_u16();
        let bytes = res.bytes().await.map_err(|_| Error::Offline)?;
        if (200..300).contains(&status) {
            let text: &[u8] = if bytes.is_empty() { b"null" } else { &bytes };
            return serde_json::from_slice(text).map_err(|e| Error::Decode(format!("{path}: {e}")));
        }
        let err: types::ApiError = serde_json::from_slice(&bytes).unwrap_or_default();
        Err(match (status, err.code.as_str()) {
            (401, "unauthorized") => Error::SignedOut,
            (426, _) | (_, "app_update_required") => Error::UpdateRequired,
            _ => Error::Api {
                status,
                message: if err.message.is_empty() { format!("HTTP {status}") } else { err.message },
                code: if err.code.is_empty() { "error".into() } else { err.code },
            },
        })
    }
}

/// A path parameter, percent-encoded as one segment.
#[allow(
    dead_code,
    reason = "called by generated calls that have path parameters; the operations listed today have none"
)]
fn segment(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>().replace('+', "%20")
}

#[cfg(test)]
mod tests;
