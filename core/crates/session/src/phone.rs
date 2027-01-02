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

/// What the app's secret store answers when asked for the account
/// ([`keys::ACCOUNT`]), for a push that reaches a closed app before any
/// core is made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeptAccount {
    /// None is kept: nobody is signed in.
    Nobody,
    /// It cannot be read now: an iPhone started again and not unlocked yet.
    Unreadable,
    /// The account as the store keeps it.
    Kept(String),
}

/// Whether a push is for another account than the one signed in, `kept`.
/// `payload`: the push as JSON, its `account` a number from APNs and a
/// string from FCM. False for a push that names none (a Hearth from before
/// they did), as such were always taken, and while the account cannot be
/// read: a call for the person whose phone it is must ring.
pub fn push_is_anothers(payload: &str, kept: &KeptAccount) -> bool {
    let push: serde_json::Value = serde_json::from_str(payload).unwrap_or_default();
    let account: Option<i64> = match &push["account"] {
        serde_json::Value::Number(n) => n.as_i64(),
        serde_json::Value::String(s) => s.parse().ok(),
        _ => None,
    };
    let Some(account) = account else { return false };
    match kept {
        KeptAccount::Nobody => true,
        KeptAccount::Unreadable => false,
        KeptAccount::Kept(json) => serde_json::from_str::<Account>(json).is_ok_and(|a| a.user_id != account),
    }
}
