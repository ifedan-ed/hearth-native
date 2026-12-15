//! The in-app updater (hearth-core-updates) for a build installed outside
//! the stores: the app makes one [`Updater`] with the release key built
//! into it, asks [`Updater::check`] at start and when it comes back to the
//! front (and again after [`Updater::retry_in_ms`] while Hearth gives no
//! answer), and offers what comes back. Android downloads the build through
//! [`Updater::download`] and hands the checked file to PackageInstaller;
//! iOS opens [`Updater::install_link`]. A store build never makes one
//! (the apps decide that: docs/decisions.md, "In-app updates").

use super::{CoreError, Hearth};
use hearth_core_updates::{self as updates, Manifest, Running, Schedule, TrustedKey, Updates};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

/// A newer build Hearth offers, checked against its signature.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Update {
    /// The version people see (`1.3.0`).
    pub version: String,
    /// The build number.
    pub build: u64,
    /// The build's size in bytes (Android's download).
    pub size: u64,
}

impl From<&Manifest> for Update {
    fn from(m: &Manifest) -> Self {
        Update { version: m.version.clone(), build: m.build, size: m.size }
    }
}

/// The updater: one per start of the app (each asks Hearth at its first
/// check, then once a day after an answer; a check that got none is
/// asked again at the next call).
#[derive(uniffi::Object)]
pub struct Updater {
    core: Arc<Hearth>,
    updates: Updates,
    schedule: Mutex<Schedule>,
}

#[uniffi::export(async_runtime = "tokio")]
impl Updater {
    /// The updater of `core`'s app: `release_key` is the public release
    /// key built into the app (base64, raw 32 bytes), `package_name` the app's
    /// identifier (applicationId, bundle id). Android and iPhone or iPad only; a Mac has no updater.
    #[uniffi::constructor]
    pub fn new(core: Arc<Hearth>, release_key: String, package_name: String) -> Result<Arc<Self>, CoreError> {
        let internal = |message: String| CoreError::Internal { message };
        let key = TrustedKey::from_base64(&release_key).map_err(|e| internal(e.to_string()))?;
        let platform = match core.config.platform.as_str() {
            "android" => "android",
            "ios" | "ipados" => "ios",
            other => return Err(internal(format!("no updates for {other}"))),
        };
        let running = Running { platform: platform.into(), package: package_name, build: core.config.build.into() };
        let updates = Updates::new(core.session.api().clone(), key, running);
        Ok(Arc::new(Updater { core, updates, schedule: Mutex::new(Schedule::default()) }))
    }

    /// The build on offer, if any. Hearth is asked at the first call, then
    /// once a day after it answered; a check that found Hearth unreachable
    /// or unable to answer (a 5xx while it restarts) is no answer, so the
    /// next call asks again and the last answer stands meanwhile. Quiet:
    /// any failure is just no update (a refused offer for the day). Only
    /// Hearth ending the session is passed on (signed out, wiped), as from
    /// every call.
    pub async fn check(&self) -> Option<Update> {
        {
            let s = self.lock();
            if !s.due(SystemTime::now()) {
                return s.offered().map(Update::from);
            }
        }
        let outcome = self.updates.latest().await;
        if let Err(updates::Error::Api(e)) = &outcome {
            // A sign-out or a wipe is acted on; the rest is the schedule's.
            let _ = self.core.signed_out_check::<(), _>(Err(e.clone()));
        }
        let mut s = self.lock();
        s.take(SystemTime::now(), outcome);
        s.offered().map(Update::from)
    }

    /// After a check that got no answer from Hearth: milliseconds the app
    /// waits, while it stays in front, before checking again by itself
    /// (15 s, doubled with each miss in a row, at most 15 minutes). None
    /// once Hearth has answered.
    pub fn retry_in_ms(&self) -> Option<u64> {
        self.lock().retry_in().map(|d| d.as_millis() as u64)
    }

    /// Android: downloads the build on offer into `dir` (the updater's own
    /// folder: what else is in it goes) and returns the file's path once
    /// its size and SHA-256 are the signed ones. Fails when nothing is on
    /// offer or the file is not the signed one (nothing is left behind).
    pub async fn download(&self, dir: String) -> Result<String, CoreError> {
        let m = self.offered()?;
        let r = self.updates.download(&m, std::path::Path::new(&dir), &|_| {}).await;
        let path = self.core.signed_out_check(r.map_err(CoreError::from))?;
        Ok(path.display().to_string())
    }

    /// iOS: Hearth's short-lived itms-services link for the build on offer.
    pub async fn install_link(&self) -> Result<String, CoreError> {
        let m = self.offered()?;
        let r = self.updates.install_link(&m).await;
        self.core.signed_out_check(r.map_err(CoreError::from))
    }
}

impl Updater {
    fn lock(&self) -> std::sync::MutexGuard<'_, Schedule> {
        self.schedule.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn offered(&self) -> Result<Manifest, CoreError> {
        self.lock().offered().cloned().ok_or_else(|| CoreError::Internal { message: "no update on offer".into() })
    }
}

impl From<updates::Error> for CoreError {
    fn from(e: updates::Error) -> Self {
        match e {
            updates::Error::Api(a) => a.into(),
            other => CoreError::Internal { message: other.to_string() },
        }
    }
}
