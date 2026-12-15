//! hearth-core-updates: updates of an app installed outside the stores.
//!
//! Native code cannot be replaced over the air, so a build installed from
//! Hearth (the APK, an ad hoc iOS build) asks Hearth for the newest build
//! of its platform and offers it; nothing is ever installed silently.
//! What Hearth answers is trusted only through its signature:
//!
//!   1. Hearth signs a small JSON manifest (platform, package, version,
//!      build, the file's path, size and SHA-256) with an Ed25519 key whose
//!      private half never leaves the server. The app carries the public
//!      key, built in once like Hearth's address.
//!   2. [`open`] checks the signature over the manifest's exact bytes
//!      before reading them, then that the manifest is for this platform
//!      and this package and is a higher build than the one running (no
//!      downgrade, no same build).
//!   3. [`Updates::download`] writes the build's file beside its final
//!      name and keeps it only when its size and SHA-256 are the signed
//!      ones ([`check_file`]); the platform's installer gets nothing else.
//!
//! The platform's own installer then asks the person (Android's
//! PackageInstaller confirmation, which also insists on the same signing
//! key; iOS's install prompt from the itms-services link).

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use hearth_core_api::{Client, Error as ApiError, types};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// The one manifest layout this core reads (the manifest's `schema`).
pub const SCHEMA: u32 = 1;

/// Why an offered build was not taken. Every one of them is "no update"
/// to the person; the reason is for the logs and the tests.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum Error {
    /// The trusted key built into the app cannot be read (a build mistake).
    #[error("the built-in release key is not a base64 Ed25519 public key")]
    Key,
    /// The signature is not the trusted key's over these exact bytes.
    #[error("the manifest's signature does not verify")]
    Signature,
    /// Signed, but not a manifest this core reads.
    #[error("the manifest cannot be read: {0}")]
    Manifest(String),
    /// A build for another platform.
    #[error("the manifest is for {0}")]
    Platform(String),
    /// A build of another app.
    #[error("the manifest is for the package {0}")]
    Package(String),
    /// Not higher than the running build (the same, or a downgrade).
    #[error("build {offered} is not newer than build {running}")]
    NotNewer {
        /// The manifest's build.
        offered: u64,
        /// The running app's build.
        running: u64,
    },
    /// The downloaded file's size is not the signed one.
    #[error("the file has {got} bytes, the manifest says {expected}")]
    Size {
        /// The manifest's size.
        expected: u64,
        /// The file's.
        got: u64,
    },
    /// The downloaded file's SHA-256 is not the signed one.
    #[error("the file's SHA-256 is not the manifest's")]
    Hash,
    /// iOS's install link is not an itms-services link.
    #[error("the install link is not an itms-services link")]
    Link,
    /// Talking to Hearth failed.
    #[error(transparent)]
    Api(#[from] ApiError),
    /// A file on the device could not be read or written.
    #[error("on this device: {0}")]
    Local(String),
}

/// The public half of Hearth's release key (raw 32 bytes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustedKey([u8; 32]);

impl TrustedKey {
    /// The key as the build settings write it: base64 of the raw 32 bytes.
    pub fn from_base64(s: &str) -> Result<Self, Error> {
        let raw = BASE64.decode(s.trim()).map_err(|_| Error::Key)?;
        Ok(TrustedKey(raw.try_into().map_err(|_| Error::Key)?))
    }

    /// Whether `signature` is this key's Ed25519 signature over `message`.
    fn verifies(&self, message: &[u8], signature: &[u8]) -> bool {
        // A signature of any other length is refused by ring as well; the
        // check here only makes the rule plain.
        signature.len() == 64
            && ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, &self.0)
                .verify(message, signature)
                .is_ok()
    }
}

/// The app that is asking: what a manifest must match.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Running {
    /// The manifest's platform name: `android` or `ios`.
    pub platform: String,
    /// The app's identifier (Android's applicationId, Apple's bundle id).
    pub package: String,
    /// The running build (versionCode, CFBundleVersion).
    pub build: u64,
}

/// A build Hearth offers, as its signed manifest says.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct Manifest {
    /// The layout ([`SCHEMA`]).
    pub schema: u32,
    /// `android` or `ios`.
    pub platform: String,
    /// The app's identifier.
    pub package: String,
    /// The version people see (`1.3.0`).
    pub version: String,
    /// The build number, compared with the running one.
    pub build: u64,
    /// The file's path under Hearth's release download route.
    pub file: String,
    /// The file's SHA-256, lower-case hex.
    pub sha256: String,
    /// The file's size in bytes.
    pub size: u64,
    /// When the build was published (RFC 3339), shown as is.
    pub date: String,
}

impl Manifest {
    /// The file's own name (the path's last part), for the copy on the device.
    pub fn file_name(&self) -> &str {
        self.file.rsplit('/').next().unwrap_or(&self.file)
    }

    /// The parts a signature cannot vouch for the sense of: a layout this
    /// core reads, a file path under the platform's folder with no way out
    /// of it, a SHA-256 that is one.
    fn well_formed(&self) -> Result<(), Error> {
        let bad = |what: &str| Err(Error::Manifest(what.into()));
        if self.schema != SCHEMA {
            return bad(&format!("schema {}", self.schema));
        }
        if self.version.is_empty() {
            return bad("no version");
        }
        let in_folder = self.file.strip_prefix(&format!("{}/", self.platform));
        if !in_folder.is_some_and(|rest| !rest.is_empty() && rest.split('/').all(|p| !p.is_empty() && p != "..")) {
            return bad(&format!("file {:?}", self.file));
        }
        if self.sha256.len() != 64 || !self.sha256.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            return bad("sha256");
        }
        if self.size == 0 {
            return bad("size 0");
        }
        Ok(())
    }
}

/// Opens a signed manifest as Hearth sends it (both base64): the
/// signature first, over the exact bytes, then the content, then whether
/// it is a build this app may take.
pub fn open(manifest_b64: &str, signature_b64: &str, key: &TrustedKey, running: &Running) -> Result<Manifest, Error> {
    let bytes = BASE64.decode(manifest_b64).map_err(|_| Error::Manifest("not base64".into()))?;
    let signature = BASE64.decode(signature_b64).map_err(|_| Error::Signature)?;
    if !key.verifies(&bytes, &signature) {
        return Err(Error::Signature);
    }
    let m: Manifest = serde_json::from_slice(&bytes).map_err(|e| Error::Manifest(e.to_string()))?;
    m.well_formed()?;
    if m.platform != running.platform {
        return Err(Error::Platform(m.platform));
    }
    if m.package != running.package {
        return Err(Error::Package(m.package));
    }
    if m.build <= running.build {
        return Err(Error::NotNewer { offered: m.build, running: running.build });
    }
    Ok(m)
}

/// Whether the file at `path` is the manifest's: its size, then its
/// SHA-256, read a megabyte at a time (an APK is tens of megabytes).
pub fn check_file(path: &Path, m: &Manifest) -> Result<(), Error> {
    use std::io::Read;
    let local = |e: std::io::Error| Error::Local(format!("{}: {e}", path.display()));
    let got = std::fs::metadata(path).map_err(local)?.len();
    if got != m.size {
        return Err(Error::Size { expected: m.size, got });
    }
    let mut f = std::fs::File::open(path).map_err(local)?;
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).map_err(local)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    let hex: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if hex != m.sha256 {
        return Err(Error::Hash);
    }
    Ok(())
}

/// Hearth's releases, as one app sees them.
pub struct Updates {
    api: Client,
    key: TrustedKey,
    running: Running,
}

impl Updates {
    /// Updates for `running`, trusting `key`, over the app's signed-in client.
    pub fn new(api: Client, key: TrustedKey, running: Running) -> Self {
        Updates { api, key, running }
    }

    /// The app that is asking.
    pub fn running(&self) -> &Running {
        &self.running
    }

    /// The newest build Hearth offers, opened and checked ([`open`]); none
    /// when Hearth has none for the platform (404).
    pub async fn latest(&self) -> Result<Option<Manifest>, Error> {
        let out = match self.api.native_release_latest(&self.running.platform).await {
            Ok(out) => out,
            Err(ApiError::Api { status: 404, .. }) => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        open(&out.manifest, &out.signature, &self.key, &self.running).map(Some)
    }

    /// Downloads the manifest's file into `dir` and returns its path, kept
    /// only once its size and SHA-256 are the manifest's. The folder is
    /// the updates' own: anything else in it (an earlier build, a broken
    /// download) is removed first, so one build at most stays on the device.
    pub async fn download(
        &self,
        m: &Manifest,
        dir: &Path,
        progress: &(dyn Fn(u64) + Send + Sync),
    ) -> Result<PathBuf, Error> {
        let local = |e: std::io::Error| Error::Local(format!("{}: {e}", dir.display()));
        clear(dir).map_err(local)?;
        std::fs::create_dir_all(dir).map_err(local)?;
        let dest = dir.join(m.file_name());
        let part = dir.join(format!("{}.part", m.file_name()));
        let req = self.api.native_release_download_request(&m.file, None);
        let answer = self.api.fetch_to_with(&req, &part, progress).await;
        let checked = match answer {
            Ok(a) => match a.refusal() {
                Some(e) => Err(e.into()),
                None => check_file(&part, m),
            },
            Err(e) => Err(e.into()),
        };
        if let Err(e) = checked {
            let _ = std::fs::remove_file(&part);
            return Err(e);
        }
        std::fs::rename(&part, &dest).map_err(local)?;
        Ok(dest)
    }

    /// iOS: a short-lived itms-services link that installs the manifest's
    /// build (iOS shows its own prompt).
    pub async fn install_link(&self, m: &Manifest) -> Result<String, Error> {
        let build = i64::try_from(m.build).map_err(|_| Error::Manifest("build".into()))?;
        let out = self
            .api
            .native_release_install_link(&types::InstallLinkInputBody { build: Some(build), app: None })
            .await?;
        if !out.url.starts_with("itms-services://") {
            return Err(Error::Link);
        }
        Ok(out.url)
    }
}

/// How long Hearth's answer about the newest build stands before Hearth
/// is asked again while the app keeps running.
pub const CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);
/// The wait before asking again when Hearth gave no answer; it doubles
/// with each miss in a row, up to [`RETRY_AT_MOST`].
pub const RETRY_FIRST: Duration = Duration::from_secs(15);
/// The longest wait between two tries while Hearth gives no answer.
pub const RETRY_AT_MOST: Duration = Duration::from_secs(15 * 60);

/// Whether a failed check got no answer from Hearth (it could not be
/// reached, or could not answer just then: a 5xx while it restarts, a
/// timeout, too many requests). Such a check is tried again soon; any
/// other outcome is Hearth's answer and stands for [`CHECK_EVERY`].
pub fn unanswered(e: &Error) -> bool {
    match e {
        Error::Api(ApiError::Offline) => true,
        Error::Api(ApiError::Api { status, .. }) => *status >= 500 || matches!(status, 408 | 429),
        _ => false,
    }
}

/// When to ask Hearth for the newest build, and what it last offered.
///
/// Why: a check that found Hearth restarting (a 503) used to count as
/// the day's answer, so the update was not offered again until the app
/// was started anew (an iPhone stayed on an old build while a new one
/// was out). Only an answer counts now: a miss keeps the last answer and
/// asks again at the next call, and [`Schedule::retry_in`] says how long
/// an app that stays in front waits before trying by itself.
#[derive(Debug, Default)]
pub struct Schedule {
    /// When Hearth last answered (wall time: a phone's monotonic clock
    /// stops while it sleeps, and a day is a day to the person).
    answered_at: Option<SystemTime>,
    /// The build on offer at that answer, checked.
    offered: Option<Manifest>,
    /// Checks in a row that got no answer.
    misses: u32,
}

impl Schedule {
    /// Whether Hearth should be asked now: never answered, or its answer
    /// is older than [`CHECK_EVERY`] (or from the future: a clock moved).
    pub fn due(&self, now: SystemTime) -> bool {
        self.answered_at.is_none_or(|at| !now.duration_since(at).is_ok_and(|age| age < CHECK_EVERY))
    }

    /// The build on offer, as last answered.
    pub fn offered(&self) -> Option<&Manifest> {
        self.offered.as_ref()
    }

    /// Takes a check's outcome: Hearth's answer (an offer, none, or a
    /// refused offer, which is none) replaces the last one; a check that
    /// got no answer leaves it and counts a miss.
    pub fn take(&mut self, now: SystemTime, outcome: Result<Option<Manifest>, Error>) {
        match outcome {
            Err(e) if unanswered(&e) => self.misses = self.misses.saturating_add(1),
            answer => {
                self.answered_at = Some(now);
                self.offered = answer.ok().flatten();
                self.misses = 0;
            }
        }
    }

    /// After a miss, how long to wait before trying again by itself:
    /// [`RETRY_FIRST`], doubled with each further miss, at most
    /// [`RETRY_AT_MOST`]. None once Hearth has answered.
    pub fn retry_in(&self) -> Option<Duration> {
        if self.misses == 0 {
            return None;
        }
        let doubled = RETRY_FIRST.saturating_mul(1u32 << (self.misses - 1).min(16));
        Some(doubled.min(RETRY_AT_MOST))
    }
}

/// Removes what `dir` holds (it may not exist yet): an updates folder
/// keeps one build at most. Public for the desktop apps' updater, which
/// fetches over its own transport (hearth-core-desktop's `updates`).
pub fn clear(dir: &Path) -> std::io::Result<()> {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    for e in entries {
        let p = e?.path();
        if p.is_dir() { std::fs::remove_dir_all(&p)? } else { std::fs::remove_file(&p)? }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
