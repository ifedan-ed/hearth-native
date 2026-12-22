//! Signing in on the server's own web page, in the system's browser sheet
//! (Hearth's internal/auth appsignin.go; docs/decisions.md, "Passkeys on any
//! server"): the way to a passkey on a server the app may not ask passkeys
//! for itself, and to every other way that server's page signs people in.
//!
//! OAuth's authorization code flow for native apps with PKCE. The app makes
//! a verifier and a state only it knows and sends the verifier's SHA-256;
//! Hearth answers a page; the person signs in and allows the app there; the
//! browser comes back to the app's own address with a one-time code, the
//! state and the server's origin (`iss`); the code and the verifier are the
//! app's session. An answer is taken only as the reply to the sign-in this
//! app began, from the server it began it with:
//!
//! - another app's or a web page's link has not the state, and changes
//!   nothing;
//! - a server that passes this sign-in on to another Hearth (to be handed
//!   the code and the verifier in turn) is found out by `iss`, and nothing
//!   is sent to it.
//!
//! What waits is kept in the secret store, not in memory: Android may end
//! the app while the browser is in front. It is kept no longer than Hearth
//! keeps the page's request ([`WAITS`]): what nobody answered goes at the
//! next start of the app, and an answer that comes later is refused.

use super::{Session, Step, keys};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hearth_core_api::{Error, types};
use rand::RngCore as _;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use url::Url;

/// How long a sign-in waits for its answer: as long as Hearth's page does
/// (its AppSigninTTL).
pub(crate) const WAITS: u64 = 10 * 60;

/// The sign-in under way, as it is kept until its answer comes.
#[derive(Serialize, Deserialize)]
struct Waiting {
    /// The Hearth it was begun with.
    origin: String,
    /// The app, as Hearth knows it: `hearth` or `talk`.
    client: String,
    verifier: String,
    state: String,
    /// When it was begun, in seconds since 1970 by the device's clock.
    #[serde(default)]
    started: u64,
}

impl Waiting {
    /// Past its time; also when the device's clock went back before its
    /// start, as nothing then says how old it is.
    fn over(&self) -> bool {
        now().checked_sub(self.started).is_none_or(|age| age > WAITS)
    }
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// 256 random bits as text (43 characters of base64url).
fn secret() -> String {
    let mut raw = [0u8; 32];
    rand::rng().fill_bytes(&mut raw);
    URL_SAFE_NO_PAD.encode(raw)
}

fn refused(message: &str) -> Error {
    Error::Api { status: 401, code: "app_signin_refused".into(), message: message.into() }
}

/// An address's origin, written as the client writes its own.
fn origin_of(address: &str) -> Option<String> {
    Url::parse(address).ok().map(|u| u.origin().ascii_serialization())
}

impl Session {
    /// Begins signing in on the web page: its address, to open in the
    /// system's browser sheet. `client` is the app (`hearth`, `talk`).
    ///
    /// The page must be on the server the person typed: Hearth answers its
    /// PUBLIC_URL, which passkeys belong to, so another one means the
    /// address in the Server field is not this Hearth's own.
    pub async fn web_sign_in_begin(&self, client: &str, device_name: &str, platform: &str) -> Result<String, Error> {
        self.cancel();
        let here = self.api.origin();
        let waiting = Waiting {
            origin: here.clone(),
            client: client.into(),
            verifier: secret(),
            state: secret(),
            started: now(),
        };
        let out = self
            .api
            .app_signin_start(&types::AppSigninStartInputBody {
                challenge: URL_SAFE_NO_PAD.encode(Sha256::digest(waiting.verifier.as_bytes())),
                client: client.into(),
                device_name: device_name.chars().take(100).collect(),
                platform: platform.into(),
                state: waiting.state.clone(),
            })
            .await?;
        match origin_of(&out.url) {
            Some(o) if o == here => {}
            Some(o) => {
                return Err(Error::Api {
                    status: 409,
                    code: "server_address".into(),
                    message: format!("This server's address is {}", o.trim_start_matches("https://")),
                });
            }
            None => return Err(Error::Decode("no page to sign in on".into())),
        }
        let kept = serde_json::to_string(&waiting).map_err(|e| Error::Decode(e.to_string()))?;
        self.secrets.set(keys::WEB_SIGN_IN, &kept);
        Ok(out.url)
    }

    /// Forgets a sign-in on the web page that nobody answered in time (at
    /// start: the verifier has no use after it).
    pub(crate) fn drop_old_web_sign_in(&self) {
        let kept = self.secrets.get(keys::WEB_SIGN_IN);
        if kept.is_some_and(|j| serde_json::from_str::<Waiting>(&j).map_or(true, |w| w.over())) {
            self.secrets.delete(keys::WEB_SIGN_IN);
        }
    }

    /// Ends signing in on the web page with the address the browser came
    /// back to. None when there is nothing to do: the person pressed
    /// Cancel, or the address answers no sign-in of this app's.
    pub async fn web_sign_in_finish(&self, answer: &str) -> Result<Option<Step>, Error> {
        let Some(waiting) = self.secrets.get(keys::WEB_SIGN_IN).and_then(|j| serde_json::from_str::<Waiting>(&j).ok())
        else {
            return Ok(None);
        };
        let Ok(answer) = Url::parse(answer) else { return Ok(None) };
        let value = |name: &str| answer.query_pairs().find(|(k, _)| k == name).map(|(_, v)| v.into_owned());
        // Not this sign-in's: it goes on waiting for its own answer.
        if value("state").as_deref() != Some(waiting.state.as_str()) || waiting.origin != self.api.origin() {
            return Ok(None);
        }
        // Its answer, whatever it says, is used once.
        self.secrets.delete(keys::WEB_SIGN_IN);
        if waiting.over() {
            return Err(refused("This took too long. Sign in again."));
        }
        if value("iss").as_deref().and_then(origin_of).as_deref() != Some(waiting.origin.as_str()) {
            return Err(refused("Another server answered. Sign in again."));
        }
        let Some(code) = value("code") else { return Ok(None) };
        self.cancel();
        let boot = self
            .api
            .app_signin_exchange(&types::AppSigninExchangeInputBody {
                client: waiting.client,
                code,
                verifier: waiting.verifier,
            })
            .await?;
        self.finish(boot).map(Some)
    }
}
