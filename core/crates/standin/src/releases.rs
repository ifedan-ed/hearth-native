//! The stand-in's native releases, for the in-app updater's tests: the
//! three operations the apps call (the signed manifest of a platform's
//! newest build, the build's file, iOS's install link) over one offer a
//! test chooses with `POST /standin/release`.
//!
//! The manifests are signed with a test key whose seed is written below:
//! anything it signs is worthless outside tests, and an app trusts it only
//! when a test build is told to (`GET /standin/release-key` hands its
//! public half to the test). Hearth's real private key is never here.
//!
//! `POST /standin/release {"case": C, "build": N}` sets what is offered
//! until the next such call (`/standin/reset` leaves it: tests that reset
//! the tree run beside the updater's):
//!   none            no release (404), the start
//!   good            build N (default 1000) of this app, signed
//!   bad-signature   signed by another key
//!   tampered        the bytes changed after signing (build N + 1)
//!   wrong-platform  a build for the other platform
//!   wrong-package   a build of another app
//!   bad-hash        signed, but the file is not the one it names (the
//!                   same size, one byte different)
//!   unavailable     503 (Hearth restarting): no answer, asked again
//!
//! The Android build's file is the APK given with `--release-apk PATH`
//! (the lane passes the app's own debug APK, so the system's installer
//! has a real package to confirm), else a few fixed bytes.

use super::{Answer, json_answer, problem};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use ring::signature::{Ed25519KeyPair, KeyPair};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tiny_http::{Header, Method, Response};

/// The test key's seed (and another, for a signature by the wrong key).
const TEST_SEED: [u8; 32] = [0x5a; 32];
const OTHER_SEED: [u8; 32] = [0xa5; 32];

/// The app's identifier on both platforms.
const PACKAGE: &str = "com.danvics.hearth";

/// What a test asked the stand-in to offer.
pub(crate) struct Releases {
    /// The case (see the module's list).
    case: String,
    /// The offered build number.
    build: u64,
    /// The Android build's bytes.
    apk: Vec<u8>,
}

impl Default for Releases {
    /// The fixed bytes as the Android build.
    fn default() -> Self {
        Releases::new(b"stand-in Android build".to_vec())
    }
}

impl Releases {
    /// Nothing offered; `apk` is the Android build's file when one is offered.
    pub(crate) fn new(apk: Vec<u8>) -> Self {
        Releases { case: "none".into(), build: 1000, apk }
    }

    /// The operations above, or None for any other request. `signed_in`:
    /// the request carries a session's token (the release operations are
    /// the app session's, as on Hearth).
    pub(crate) fn route(&mut self, m: &Method, path: &str, body: &Value, signed_in: bool) -> Option<Answer> {
        match (m, path) {
            (Method::Get, "/standin/release-key") => {
                let key = BASE64.encode(test_key().public_key().as_ref());
                return Some(json_answer(200, &json!({"key": key})));
            }
            (Method::Post, "/standin/release") => {
                self.case = body["case"].as_str().unwrap_or("none").to_string();
                self.build = body["build"].as_u64().unwrap_or(1000);
                return Some(json_answer(204, &Value::Null));
            }
            _ => {}
        }
        let ours =
            path.starts_with("/api/v1/apps/native/releases/") || path.starts_with("/api/v1/apps/native/release-files/");
        if !ours {
            return None;
        }
        if !signed_in {
            let (s, v) = problem(401, "unauthorized", "Sign in");
            return Some(json_answer(s, &v));
        }
        if *m == Method::Post && path == "/api/v1/apps/native/releases/ios/install-link" {
            return Some(json_answer(
                200,
                &json!({"url": "itms-services://?action=download-manifest&url=https%3A%2F%2Fhearth.example%2Fstandin.plist",
                        "expiresAt": "2026-11-29T12:10:00Z"}),
            ));
        }
        if *m == Method::Get
            && let Some(platform) =
                path.strip_prefix("/api/v1/apps/native/releases/").and_then(|p| p.strip_suffix("/latest"))
        {
            return Some(self.latest(platform));
        }
        if *m == Method::Get
            && let Some(file) = path.strip_prefix("/api/v1/apps/native/release-files/")
        {
            return Some(self.file(&unescape(file)));
        }
        let (s, v) = problem(404, "not_found", "Not here");
        Some(json_answer(s, &v))
    }

    /// The signed manifest of `platform`'s offer, made as the case says.
    fn latest(&self, platform: &str) -> Answer {
        if self.case == "unavailable" {
            let (s, v) = problem(503, "unavailable", "Hearth is restarting");
            return json_answer(s, &v);
        }
        if self.case == "none" || !matches!(platform, "android" | "ios") {
            let (s, v) = problem(404, "not_found", "No release");
            return json_answer(s, &v);
        }
        let (file_platform, package) = match self.case.as_str() {
            "wrong-platform" => (if platform == "android" { "ios" } else { "android" }, PACKAGE),
            "wrong-package" => (platform, "com.example.other"),
            _ => (platform, PACKAGE),
        };
        // bad-hash: the manifest names a file of the same size with one
        // byte changed, so only the SHA-256 can tell them apart.
        let mut content = self.content(platform).to_vec();
        if self.case == "bad-hash"
            && let Some(last) = content.last_mut()
        {
            *last ^= 1;
        }
        let ext = if file_platform == "android" { "apk" } else { "ipa" };
        let manifest = json!({
            "schema": 1, "platform": file_platform, "package": package, "version": "9.9.9", "build": self.build,
            "file": format!("{file_platform}/hearth-9.9.9-{}.{ext}", self.build),
            "sha256": Sha256::digest(&content).iter().map(|b| format!("{b:02x}")).collect::<String>(),
            "size": content.len(), "date": "2026-11-29T12:00:00Z"
        });
        let bytes = serde_json::to_vec(&manifest).expect("a manifest");
        let key = if self.case == "bad-signature" { other_key() } else { test_key() };
        let signature = key.sign(&bytes);
        let sent = if self.case == "tampered" {
            // A higher build than signed: what a tamperer would want.
            String::from_utf8(bytes)
                .expect("JSON")
                .replace(&format!("\"build\":{}", self.build), &format!("\"build\":{}", self.build + 1))
                .into_bytes()
        } else {
            bytes
        };
        json_answer(200, &json!({"manifest": BASE64.encode(sent), "signature": BASE64.encode(signature.as_ref())}))
    }

    /// A build's file by its manifest path.
    fn file(&self, file: &str) -> Answer {
        let platform = file.split('/').next().unwrap_or("");
        if self.case == "none" || !file.contains(&format!("-{}.", self.build)) {
            let (s, v) = problem(404, "not_found", "No such build");
            return json_answer(s, &v);
        }
        let bytes = self.content(platform).to_vec();
        let len = bytes.len();
        Response::new(
            200.into(),
            vec![Header::from_bytes("Content-Type", "application/vnd.android.package-archive").unwrap()],
            Box::new(std::io::Cursor::new(bytes)) as Box<dyn std::io::Read + Send>,
            Some(len),
            None,
        )
    }

    /// The bytes of `platform`'s build.
    fn content(&self, platform: &str) -> &[u8] {
        if platform == "android" { &self.apk } else { b"stand-in iOS build" }
    }
}

fn test_key() -> Ed25519KeyPair {
    Ed25519KeyPair::from_seed_unchecked(&TEST_SEED).expect("a seed")
}

fn other_key() -> Ed25519KeyPair {
    Ed25519KeyPair::from_seed_unchecked(&OTHER_SEED).expect("a seed")
}

/// A path's percent escapes decoded (the core sends the manifest's file
/// path as segments; an escaped slash (%2F) is read as one too).
fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex =
            b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        match (b[i], hex) {
            (b'%', Some(v)) => {
                out.push(v);
                i += 3;
            }
            (c, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
