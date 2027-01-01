//! Signing in with a code sent by mail, and the link that comes with it.
//!
//! Hearth mails a code and a link. A start made by the app is marked by
//! the app's own header, and the link then reads
//! `https://<host>/app/signin/code#a=<address>&c=<code>&s=<state>`, a path
//! the app opens itself (Universal Links, App Links). Everything is after
//! `#`, so no server, proxy or mail scanner sees the code.
//!
//! The start answers an opaque `state`, which the core keeps per address in
//! the secret store. A link whose state is the one kept here was started on
//! this device: it signs in at once. Any other link (started on another
//! device, or the state lost) is never used by itself: the app shows the
//! code and asks, and only "Sign in here" verifies it without the state.

use super::{Session, Step};
use hearth_core_api::{Error, types};

/// What opening a sign-in link led to.
#[derive(Debug, Clone, PartialEq)]
pub enum LinkOutcome {
    /// Signed in, or a second factor is due: as any sign-in step.
    Step(Step),
    /// The link was not started on this device: show the code and offer
    /// "Sign in here" ([`Session::email_code_here`]).
    OtherDevice {
        /// The address the code was sent to.
        address: String,
        /// The code.
        code: String,
    },
}

/// The fields of a sign-in link: address, code and the start's state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignInLink {
    /// The address the code was sent to.
    pub address: String,
    /// The code.
    pub code: String,
    /// The state of the start that asked for it (may be empty).
    pub state: String,
}

/// Reads a sign-in link; `None` for any other address.
pub fn parse_link(link: &str) -> Option<SignInLink> {
    let u = url::Url::parse(link).ok()?;
    if u.path() != "/app/signin/code" {
        return None;
    }
    let mut out = SignInLink { address: String::new(), code: String::new(), state: String::new() };
    for (k, v) in url::form_urlencoded::parse(u.fragment()?.as_bytes()) {
        match &*k {
            "a" => out.address = v.into_owned(),
            "c" => out.code = v.into_owned(),
            "s" => out.state = v.into_owned(),
            _ => {}
        }
    }
    (!out.address.is_empty() && !out.code.is_empty()).then_some(out)
}

/// The secret store's key for an address's kept state.
fn state_key(address: &str) -> String {
    format!("email-state:{}", address.trim().to_lowercase())
}

impl Session {
    /// Asks Hearth to mail a code (and its link) to `address`, and keeps
    /// the start's state for when the link comes back.
    pub async fn email_code_start(&self, address: &str) -> Result<(), Error> {
        self.cancel();
        let out = self.api().signin_guest_code(&types::GuestCodeInputBody { address: address.trim().into() }).await?;
        if out.state.is_empty() {
            self.secrets.delete(&state_key(address));
        } else {
            self.secrets.set(&state_key(address), &out.state);
        }
        Ok(())
    }

    /// The typed code, with this device's state when it has one.
    pub async fn email_code_verify(&self, address: &str, code: &str) -> Result<Step, Error> {
        let state = self.secrets.get(&state_key(address));
        self.email_verify(address, code, state).await
    }

    /// Opens a sign-in link: signs in when it was started here, otherwise
    /// hands the code back for the person to decide.
    pub async fn email_link(&self, link: &str) -> Result<LinkOutcome, Error> {
        let l = parse_link(link).ok_or_else(|| Error::Decode("not a sign-in link".into()))?;
        let kept = self.secrets.get(&state_key(&l.address));
        if l.state.is_empty() || kept.as_deref() != Some(l.state.as_str()) {
            return Ok(LinkOutcome::OtherDevice { address: l.address, code: l.code });
        }
        Ok(LinkOutcome::Step(self.email_verify(&l.address, &l.code, Some(l.state)).await?))
    }

    /// "Sign in here": a code started elsewhere, verified without a state.
    pub async fn email_code_here(&self, address: &str, code: &str) -> Result<Step, Error> {
        self.email_verify(address, code, None).await
    }

    async fn email_verify(&self, address: &str, code: &str, state: Option<String>) -> Result<Step, Error> {
        let body = types::GuestVerifyInputBody {
            address: address.trim().into(),
            code: code.split_whitespace().collect(),
            state,
        };
        let boot = self.api().signin_guest_verify(&body).await?;
        // The state is used once: a second link for the same start is
        // "another device" from now on.
        self.secrets.delete(&state_key(address));
        self.finish(boot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_link_from_its_fragment() {
        let l = parse_link("https://h.example/app/signin/code#a=ada%40example.org&c=123456&s=st%2B1").unwrap();
        assert_eq!((l.address.as_str(), l.code.as_str(), l.state.as_str()), ("ada@example.org", "123456", "st+1"));
        assert!(parse_link("https://h.example/signin/code#a=x&c=1").is_none(), "a web-started link is not the app's");
        assert!(parse_link("https://h.example/app/signin/code#a=x").is_none());
    }
}
