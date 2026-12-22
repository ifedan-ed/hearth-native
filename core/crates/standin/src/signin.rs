//! Signing in on the server's web page (Hearth's internal/auth
//! appsignin.go), as a self-hosted server that is not built into the apps:
//!
//!   - `GET /api/v1/apps/native` names it (`webSignin`), unless `POST
//!     /standin/web-signin` `{"on": false}` makes this a server from before
//!     it; `{"sso": "Acme"}` switches the organisation's sign-in on there;
//!   - `POST /auth/app-signin/start` keeps the challenge and the state and
//!     answers the page `/connect/app/<id>`, whose links Allow and Cancel
//!     go to the app's own address, as Hearth's page sends the browser
//!     (`?iss=` plays a server that passes the sign-in on to another);
//!   - `POST /auth/app-signin/exchange` checks the app and the verifier; a
//!     code works once, tried wrongly too. The person is always demo.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use tiny_http::Method;

/// A sign-in an app began, and later what its code stands for.
struct Asked {
    client: String,
    platform: String,
    challenge: String,
    state: String,
}

/// What the stand-in's web page keeps.
#[derive(Default)]
pub(crate) struct WebSignin {
    /// This server has no such page (an older Hearth).
    off: bool,
    /// The organisation's sign-in's name.
    sso: Option<String>,
    made: u32,
    /// The page's requests by id, and the codes given.
    asked: HashMap<String, Asked>,
    codes: HashMap<String, Asked>,
}

/// An answer of [`WebSignin::route`].
pub(crate) enum Reply {
    Json(u16, Value),
    Page(String),
    /// The exchange was right: the app is signed in as demo.
    SignedIn,
}

fn problem(status: u16, code: &str) -> Reply {
    Reply::Json(status, json!({"status": status, "code": code, "message": "Sign in again"}))
}

impl WebSignin {
    /// `webSignin` of `/apps/native`; None for an older server.
    pub(crate) fn info(&self) -> Option<Value> {
        (!self.off).then(|| match &self.sso {
            Some(name) => json!({"passkeys": true, "sso": name}),
            None => json!({"passkeys": true}),
        })
    }

    /// The page's and the two calls' answers; None for any other request.
    /// `host` is the address the app reached the stand-in at.
    pub(crate) fn route(&mut self, m: &Method, url: &url::Url, host: &str, body: &Value) -> Option<Reply> {
        let path = url.path();
        if *m == Method::Post && path == "/standin/web-signin" {
            self.off = !body["on"].as_bool().unwrap_or(true);
            self.sso = body["sso"].as_str().map(str::to_string);
            return Some(Reply::Json(204, Value::Null));
        }
        if self.off {
            return None;
        }
        let text = |k: &str| body[k].as_str().unwrap_or("").to_string();
        match (m, path) {
            (Method::Post, "/api/v1/auth/app-signin/start") => {
                let asked = Asked {
                    client: text("client"),
                    platform: text("platform"),
                    challenge: text("challenge"),
                    state: text("state"),
                };
                if back(&asked, "").is_none() || asked.challenge.len() != 43 || asked.state.len() != 43 {
                    return Some(problem(422, "invalid"));
                }
                self.made += 1;
                let id = format!("ask-{}", self.made);
                self.asked.insert(id.clone(), asked);
                Some(Reply::Json(201, json!({"url": format!("http://{host}/connect/app/{id}"), "expiresIn": 600})))
            }
            (Method::Post, "/api/v1/auth/app-signin/exchange") => {
                let right = self.codes.remove(&text("code")).is_some_and(|a| {
                    a.client == text("client")
                        && a.challenge == URL_SAFE_NO_PAD.encode(Sha256::digest(text("verifier").as_bytes()))
                });
                Some(if right { Reply::SignedIn } else { problem(401, "app_signin_refused") })
            }
            (Method::Get, p) => {
                let asked = self.asked.remove(p.strip_prefix("/connect/app/")?)?;
                let iss = url
                    .query_pairs()
                    .find(|(k, _)| k == "iss")
                    .map_or_else(|| format!("http://{host}"), |(_, v)| v.into_owned());
                let code = format!("code-{}", self.made);
                let query = |first: (&str, &str)| {
                    url::form_urlencoded::Serializer::new(String::new())
                        .extend_pairs([first, ("iss", iss.as_str()), ("state", asked.state.as_str())])
                        .finish()
                };
                let allow = back(&asked, &query(("code", &code)))?;
                let cancel = back(&asked, &query(("error", "access_denied")))?;
                let app = if asked.client == "talk" { "Hearth Talk" } else { "Hearth" };
                self.codes.insert(code, asked);
                let link = |id: &str, name: &str, to: &str| {
                    format!("<p><a id={id} href=\"{}\">{name}</a></p>", to.replace('&', "&amp;"))
                };
                Some(Reply::Page(format!(
                    "<!doctype html><meta name=viewport content='width=device-width'><title>Hearth</title>\
                     <style>body{{font:20px system-ui;margin:24px}}a{{display:block;padding:16px 0}}</style>\
                     <h1>Sign in to {app}</h1><p>{host}</p>{}{}",
                    link("allow", "Allow", &allow),
                    link("cancel", "Cancel", &cancel)
                )))
            }
            _ => None,
        }
    }
}

/// The app's own address with `query`, as Hearth's nativeapp.SigninReturn.
fn back(asked: &Asked, query: &str) -> Option<String> {
    let (scheme, package) = match asked.client.as_str() {
        "hearth" => ("hearth", "com.danvics.hearth"),
        "talk" => ("hearthtalk", "com.danvics.hearth.talk"),
        _ => return None,
    };
    match asked.platform.as_str() {
        "android" => Some(format!("intent://signin?{query}#Intent;scheme={scheme};package={package};end")),
        "ios" | "ipados" | "macos" => Some(format!("{scheme}://signin?{query}")),
        _ => None,
    }
}
