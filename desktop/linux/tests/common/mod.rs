//! What the app's UI tests share: a home of their own, an account signed
//! in to the stand-in sync service with a scene, and the app started in it
//! with the test runner's settings (the `test-seams` build).
//!
//! The stand-in is the program HEARTH_SYNC_PROGRAM names (the lane builds
//! it from the core: hearth-sync-standin). Each account's program is a
//! small script that gives the stand-in its scene and grant, so the app
//! and the tests run it with the same arguments as the real service.
// Each test binary uses part of this module.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Arc;
use std::time::{Duration, Instant};

use hearth_core_desktop::hub::Hub;
use hearth_core_desktop::protocol::{ConnectEvent, Request};
use hearth_core_desktop::service::Program;

/// A home with the app's folders, and the stand-in for one scene.
pub(crate) struct Home {
    pub(crate) dir: tempfile::TempDir,
    pub(crate) program: PathBuf,
    hub: Option<(Arc<Hub>, String)>,
}

impl Home {
    /// A home whose service plays `scene` and answers a grant with `grant`.
    pub(crate) fn new(scene: &str, grant: &str) -> Home {
        let standin = std::env::var("HEARTH_SYNC_PROGRAM").expect("HEARTH_SYNC_PROGRAM names hearth-sync-standin");
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("hearth-sync");
        std::fs::write(
            &program,
            format!(
                "#!/bin/sh\nHEARTH_STANDIN_SCENE='{scene}' HEARTH_STANDIN_GRANT='{grant}' exec '{standin}' \"$@\"\n"
            ),
        )
        .unwrap();
        Command::new("chmod").arg("+x").arg(&program).status().unwrap();
        Home { dir, program, hub: None }
    }

    pub(crate) fn config(&self) -> PathBuf {
        self.dir.path().join("config")
    }

    /// Signs in through the shared crate (as the app does) and waits for
    /// the account's service to answer.
    pub(crate) fn signed_in(mut self) -> Home {
        let config = self.config().join("hearth-desktop");
        let hub = Hub::open(&config, Program { path: self.program.clone() }).unwrap();
        let folder = self.dir.path().join("Hearth");
        let mut s = hub.sign_in("https://hearth.example", &folder, "laptop").unwrap();
        assert!(matches!(s.next_event().unwrap(), ConnectEvent::Grant { .. }));
        assert!(matches!(s.next_event().unwrap(), ConnectEvent::Connected { .. }));
        let id = s.id().to_string();
        let end = Instant::now() + Duration::from_secs(10);
        while hub.statuses()[0].report.is_none() {
            assert!(Instant::now() < end, "the stand-in never answered");
            std::thread::sleep(Duration::from_millis(20));
        }
        self.hub = Some((hub, id));
        self
    }

    /// Runs the app with `vars`, until it ends by itself (a driven run).
    pub(crate) fn run_app(&self, vars: &[(&str, &str)]) -> Output {
        let mut c = Command::new("dbus-run-session");
        c.arg("--").arg(env!("CARGO_BIN_EXE_hearth-desktop"));
        self.app_env(&mut c);
        for (k, v) in vars {
            c.env(k, v);
        }
        c.output().unwrap()
    }

    /// The app's environment in this home.
    ///
    /// Each run gets a session bus of its own (`dbus-run-session`): the
    /// app is one instance per session bus, so two runs on one bus would
    /// be one app. Removing the bus's address is not "no bus": GLib then
    /// starts one through dbus-launch for the X display, which every run
    /// on that display shares.
    pub(crate) fn app_env(&self, c: &mut Command) {
        c.env("HOME", self.dir.path())
            .env("XDG_CONFIG_HOME", self.config())
            .env("XDG_CACHE_HOME", self.dir.path().join("cache"))
            .env("XDG_DATA_HOME", self.dir.path().join("data"))
            .env("HEARTH_SYNC_PROGRAM", &self.program)
            .env("GTK_A11Y", "none");
    }
}

impl Drop for Home {
    /// The account's service is stopped with its home.
    fn drop(&mut self) {
        if let Some((hub, id)) = &self.hub {
            let _ = hub.done(id, &Request::Stop);
        }
    }
}

/// Where pictures and results go: HEARTH_TEST_SHOTS, made when missing.
pub(crate) fn out_dir() -> PathBuf {
    let d = PathBuf::from(std::env::var("HEARTH_TEST_SHOTS").expect("HEARTH_TEST_SHOTS names the pictures' folder"));
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Fails with the app's own output when it did not end well.
pub(crate) fn check(out: &Output, what: &str) {
    assert!(out.status.success(), "{what}: {}\n{}", out.status, String::from_utf8_lossy(&out.stderr));
}

/// Whether `path` is a PNG of the window's size or more.
pub(crate) fn is_window_png(path: &Path) -> bool {
    let Ok(bytes) = std::fs::read(path) else { return false };
    if bytes.len() < 24 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" {
        return false;
    }
    let w = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
    let h = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
    w >= 360 && h >= 480
}
