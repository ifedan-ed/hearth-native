//! The desktop apps' updater: Hearth's signed manifest of the newest
//! build for this OS, checked by hearth-core-updates exactly as the
//! phones' is (signature over the exact bytes, platform, package, a
//! higher build), and the build's file kept only when its size and
//! SHA-256 are the signed ones (docs/plans/desktop.md, section 6).
//!
//! Which builds update themselves is one explicit setting per build
//! ([`Distribution`]): a Store, Flatpak or deb install is updated by its
//! store or repository and never by the app.
//!
//! How the manifest and the file are fetched is a [`Releases`]. The app
//! holds no Hearth session; its sync service holds the device's sync
//! token, which Hearth lets read the desktop platforms' releases and
//! nothing more of them (decided 2026-12-05). So the app asks its
//! service ([`ServiceReleases`]: the `release_latest` and
//! `release_fetch` requests) and checks everything itself: the service
//! is a courier, trusted for nothing.

use std::path::{Path, PathBuf};

pub use hearth_core_updates::{Error as CheckError, Manifest, Running, TrustedKey};

/// The desktop apps' package name in Hearth's manifests.
pub const PACKAGE: &str = "com.danvics.hearth.desktop";

/// This build's platform name in Hearth's manifests.
pub const PLATFORM: &str = if cfg!(windows) {
    "windows"
} else if cfg!(target_os = "macos") {
    "macos"
} else {
    "linux"
};

/// How a build was installed, set once per build by its packaging.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum Distribution {
    /// From a store (Microsoft Store, winget's Store source): the store
    /// updates it.
    Store,
    /// From a package repository (Hearth's Flatpak repository, deb): the
    /// repository updates it.
    Repository,
    /// Downloaded from Hearth (the side-loaded MSIX, the DMG, the
    /// AppImage): the app's own updater.
    Direct,
}

impl Distribution {
    /// Whether this build has the app's own updater.
    pub fn updates_itself(self) -> bool {
        self == Distribution::Direct
    }
}

/// Why an update was not found or not kept.
#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    /// Hearth could not be asked, or the file not fetched.
    #[error("{0}")]
    Fetch(String),
    /// What came back did not pass the checks (to the person: no update).
    #[error(transparent)]
    Check(#[from] CheckError),
    /// The disk refused.
    #[error("{0}")]
    Local(String),
}

/// Where the manifest and the build's file come from.
pub trait Releases: Send + Sync {
    /// The newest manifest for `platform`, base64, and its signature,
    /// base64, as Hearth's `releases/{platform}/latest` answers; `None`
    /// when Hearth has none for the platform.
    fn latest(&self, platform: &str) -> Result<Option<(String, String)>, String>;
    /// Writes the release file at `path` (the manifest's `file`) to `dest`.
    fn fetch(&self, path: &str, dest: &Path) -> Result<(), String>;
}

/// The releases, fetched by an account's sync service with its token.
pub struct ServiceReleases {
    /// The service asked (any connected account's will do: the releases
    /// are the same for every account of one Hearth).
    pub endpoint: crate::link::Endpoint,
}

impl ServiceReleases {
    fn ask(&self, request: &crate::protocol::Request) -> Result<crate::protocol::Reply, String> {
        use crate::link::{Asked, ask};
        match ask(&self.endpoint, request).map_err(|e| e.to_string())? {
            Asked::NotRunning => Err("the sync service is not running".into()),
            Asked::Reply(crate::protocol::Reply::Refused { text }) => Err(text),
            Asked::Reply(r) => Ok(r),
        }
    }
}

impl Releases for ServiceReleases {
    fn latest(&self, platform: &str) -> Result<Option<(String, String)>, String> {
        use crate::protocol::{Reply, Request};
        match self.ask(&Request::ReleaseLatest { platform: platform.into() })? {
            Reply::Release { latest } => Ok(latest.map(|m| (m.manifest, m.signature))),
            other => Err(format!("the sync service answered something else: {other:?}")),
        }
    }

    fn fetch(&self, path: &str, dest: &Path) -> Result<(), String> {
        use crate::protocol::{Reply, Request};
        let dest = dest.to_str().ok_or("the updates folder's path is not text")?.to_string();
        match self.ask(&Request::ReleaseFetch { path: path.into(), dest })? {
            Reply::Done { .. } => Ok(()),
            other => Err(format!("the sync service answered something else: {other:?}")),
        }
    }
}

/// Updates for one running build.
pub struct Updater {
    releases: Box<dyn Releases>,
    key: TrustedKey,
    running: Running,
}

impl Updater {
    /// The updater of build `build` of this platform's app, trusting
    /// `key` (the release key built into the app), or `None` for a build
    /// whose store or repository updates it.
    pub fn new(
        distribution: Distribution,
        releases: Box<dyn Releases>,
        key: TrustedKey,
        build: u64,
    ) -> Option<Updater> {
        distribution.updates_itself().then(|| Updater {
            releases,
            key,
            running: Running { platform: PLATFORM.into(), package: PACKAGE.into(), build },
        })
    }

    /// The newest build Hearth offers, checked; `None` when there is none
    /// newer than the running one's.
    pub fn check(&self) -> Result<Option<Manifest>, UpdateError> {
        let Some((manifest, signature)) = self.releases.latest(&self.running.platform).map_err(UpdateError::Fetch)?
        else {
            return Ok(None);
        };
        match hearth_core_updates::open(&manifest, &signature, &self.key, &self.running) {
            Ok(m) => Ok(Some(m)),
            // A build that is not newer is simply no update.
            Err(CheckError::NotNewer { .. }) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// Fetches `m`'s file into `dir` (the updates' own folder, emptied
    /// first: one build at most stays) and returns its path, kept only
    /// once its size and SHA-256 are the signed ones.
    pub fn download(&self, m: &Manifest, dir: &Path) -> Result<PathBuf, UpdateError> {
        let local = |e: std::io::Error| UpdateError::Local(format!("{}: {e}", dir.display()));
        hearth_core_updates::clear(dir).map_err(local)?;
        std::fs::create_dir_all(dir).map_err(local)?;
        let part = dir.join(format!("{}.part", m.file_name()));
        let checked = self
            .releases
            .fetch(&m.file, &part)
            .map_err(UpdateError::Fetch)
            .and_then(|()| hearth_core_updates::check_file(&part, m).map_err(UpdateError::from));
        if let Err(e) = checked {
            let _ = std::fs::remove_file(&part);
            return Err(e);
        }
        let dest = dir.join(m.file_name());
        std::fs::rename(&part, &dest).map_err(local)?;
        Ok(dest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD as BASE64;
    use ring::signature::{Ed25519KeyPair, KeyPair};
    use sha2::{Digest, Sha256};
    use std::collections::HashMap;

    /// Hearth as a map: the platform's signed manifest and the files.
    struct Fake {
        latest: Option<(String, String)>,
        files: HashMap<String, Vec<u8>>,
    }

    impl Releases for Fake {
        fn latest(&self, _platform: &str) -> Result<Option<(String, String)>, String> {
            Ok(self.latest.clone())
        }
        fn fetch(&self, path: &str, dest: &Path) -> Result<(), String> {
            let bytes = self.files.get(path).ok_or("404")?;
            std::fs::write(dest, bytes).map_err(|e| e.to_string())
        }
    }

    fn pair() -> Ed25519KeyPair {
        Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap()
    }

    fn key() -> TrustedKey {
        TrustedKey::from_base64(&BASE64.encode(pair().public_key().as_ref())).unwrap()
    }

    /// A signed manifest of build `build` whose file holds `content`.
    fn hearth(build: u64, content: &[u8], served: &[u8]) -> Fake {
        let file = format!("{PLATFORM}/hearth-desktop-{build}.bin");
        let sha: String = Sha256::digest(content).iter().map(|b| format!("{b:02x}")).collect();
        let m = serde_json::to_vec(&serde_json::json!({
            "schema": 1, "platform": PLATFORM, "package": PACKAGE, "version": "1.0.0",
            "build": build, "file": file, "sha256": sha, "size": content.len(), "date": "2026-12-05T09:00:00Z"
        }))
        .unwrap();
        let signed = (BASE64.encode(&m), BASE64.encode(pair().sign(&m).as_ref()));
        Fake { latest: Some(signed), files: HashMap::from([(file, served.to_vec())]) }
    }

    fn updater(fake: Fake, build: u64) -> Updater {
        Updater::new(Distribution::Direct, Box::new(fake), key(), build).unwrap()
    }

    #[test]
    fn store_and_repository_builds_have_no_updater() {
        for d in [Distribution::Store, Distribution::Repository] {
            assert!(Updater::new(d, Box::new(hearth(2, b"x", b"x")), key(), 1).is_none());
        }
    }

    #[test]
    fn a_newer_signed_build_is_offered_and_kept_when_its_bytes_match() {
        let u = updater(hearth(5, b"new build", b"new build"), 4);
        let m = u.check().unwrap().expect("an update");
        assert_eq!(m.build, 5);
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("old.bin"), b"an earlier build").unwrap();
        let kept = u.download(&m, dir.path()).unwrap();
        assert_eq!(std::fs::read(&kept).unwrap(), b"new build");
        let names: Vec<_> = std::fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names.len(), 1, "{names:?}");
    }

    #[test]
    fn the_same_or_an_older_build_is_no_update() {
        assert!(updater(hearth(4, b"b", b"b"), 4).check().unwrap().is_none());
        assert!(updater(hearth(3, b"b", b"b"), 4).check().unwrap().is_none());
        assert!(updater(Fake { latest: None, files: HashMap::new() }, 4).check().unwrap().is_none());
    }

    #[test]
    fn a_file_that_is_not_the_signed_one_is_not_kept() {
        let u = updater(hearth(5, b"signed bytes", b"other bytes!"), 4);
        let m = u.check().unwrap().unwrap();
        let dir = tempfile::tempdir().unwrap();
        assert!(matches!(u.download(&m, dir.path()), Err(UpdateError::Check(_))));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn another_keys_signature_is_refused() {
        let mut fake = hearth(5, b"b", b"b");
        let (m, _) = fake.latest.clone().unwrap();
        let other = Ed25519KeyPair::from_seed_unchecked(&[9; 32]).unwrap();
        let bytes = BASE64.decode(&m).unwrap();
        fake.latest = Some((m, BASE64.encode(other.sign(&bytes).as_ref())));
        assert!(matches!(updater(fake, 4).check(), Err(UpdateError::Check(_))));
    }
}
