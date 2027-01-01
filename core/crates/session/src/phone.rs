//! Whose phone this is, for push: the key that lets the next person take
//! the phone's push token over, and whether a push is for somebody else.
//!
//! Somebody who signs out with Hearth out of reach leaves their session
//! alive there, and the phone's push token with it. The next person's
//! registration is then taken only with the key the token was registered
//! with, and until it is, pushes of the first one go on arriving.

use super::{Account, Secrets, keys};
use std::sync::Mutex;

/// This install's key, which goes with every push registration
/// (`X-Hearth-Phone-Key`): 32 random bytes in hex, made the first time it
/// is asked for and kept through every sign-out ([`Session::forget`] leaves
/// it). None when the store cannot keep it: a token registered under a key
/// that is lost could not be taken over by it. Never logged.
///
/// [`Session::forget`]: super::Session::forget
pub fn phone_key(secrets: &dyn Secrets) -> Option<String> {
    // Talk registers its two tokens at the same time: one key for both.
    static MAKING: Mutex<()> = Mutex::new(());
    let _one = MAKING.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(key) = secrets.get(keys::PHONE) {
        return Some(key);
    }
    let key = format!("{:032x}{:032x}", rand::random::<u128>(), rand::random::<u128>());
    secrets.set(keys::PHONE, &key);
    secrets.get(keys::PHONE).filter(|kept| *kept == key)
}

/// Whether a push is for another account than the one signed in, `me`
/// (None: nobody). `payload`: the push as JSON, its `account` a number from
/// APNs and a string from FCM. A Hearth from before pushes named their
/// account: false, as such pushes were always taken.
pub fn push_is_anothers(payload: &str, me: Option<i64>) -> bool {
    let push: serde_json::Value = serde_json::from_str(payload).unwrap_or_default();
    let account = match &push["account"] {
        serde_json::Value::Number(n) => n.as_i64(),
        serde_json::Value::String(s) => s.parse().ok(),
        _ => None,
    };
    account.is_some_and(|a| me != Some(a))
}

/// The user id in the account as the secret store keeps it
/// ([`keys::ACCOUNT`]): for a push that reaches a closed app, before any
/// core is made.
pub fn kept_account_id(json: &str) -> Option<i64> {
    serde_json::from_str::<Account>(json).ok().map(|a| a.user_id)
}
