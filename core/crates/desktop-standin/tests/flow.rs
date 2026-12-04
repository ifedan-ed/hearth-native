//! The apps' whole path against the stand-in's program, as they will
//! run the real service: sign in through `connect --events`, start the
//! service, ask it, stop it. Proves the shared crate's driver, the
//! commands' arguments and the endpoint (the Unix socket, Windows' named
//! pipe) agree with the stand-in, on every OS the apps run on.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use hearth_core_desktop::connect::Connecting;
use hearth_core_desktop::link::{Asked, Endpoint, ask};
use hearth_core_desktop::protocol::{ConnectEvent, Reply, Request, State};
use hearth_core_desktop::service::Program;

/// The stand-in, with its two settings, as one program file.
///
/// The settings reach the child through a small wrapper the test writes:
/// the apps' `Program` names one file, and tests run side by side in one
/// process, so the process's own environment cannot carry a setting per
/// test. A shell script on Unix; a .cmd on Windows, which Rust's Command
/// runs through cmd.exe with each argument quoted for it (the apps
/// themselves name the stand-in's .exe and set the two settings in their
/// own environment, which the service inherits).
///
/// Every wrapper is written once, before any test starts a child: a
/// script still open for writing in one thread while another thread
/// forks makes its exec fail with ETXTBSY (the child holds the writing
/// descriptor until its own exec), which made these tests flaky.
fn program(grant: &str, scene: &str) -> Program {
    static WRAPPERS: OnceLock<HashMap<(&str, &str), PathBuf>> = OnceLock::new();
    let wrappers = WRAPPERS.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap().keep();
        let standin = env!("CARGO_BIN_EXE_hearth-sync-standin");
        SETTINGS
            .iter()
            .enumerate()
            .map(|(n, &(g, sc))| ((g, sc), wrapper(&dir.join(n.to_string()), g, sc, standin)))
            .collect()
    });
    let path = wrappers.get(&(grant, scene)).unwrap_or_else(|| panic!("add ({grant}, {scene}) to SETTINGS"));
    Program { path: path.clone() }
}

/// The settings the tests below use, each one wrapper.
const SETTINGS: [(&str, &str); 3] = [("allow 50", "syncing"), ("deny 10", "up-to-date"), ("allow 10", "up-to-date")];

#[cfg(unix)]
fn wrapper(dir: &Path, grant: &str, scene: &str, standin: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(dir).unwrap();
    let script = dir.join("service");
    std::fs::write(
        &script,
        format!("#!/bin/sh\nHEARTH_STANDIN_GRANT='{grant}' HEARTH_STANDIN_SCENE='{scene}' exec '{standin}' \"$@\"\n"),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    script
}

#[cfg(windows)]
fn wrapper(dir: &Path, grant: &str, scene: &str, standin: &str) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let script = dir.join("service.cmd");
    // `exit /b` hands the stand-in's exit code back as the wrapper's.
    std::fs::write(
        &script,
        format!(
            "@echo off\r\nset \"HEARTH_STANDIN_GRANT={grant}\"\r\nset \"HEARTH_STANDIN_SCENE={scene}\"\r\n\"{standin}\" %*\r\nexit /b %ERRORLEVEL%\r\n"
        ),
    )
    .unwrap();
    script
}

/// A synced folder's path in this OS's form (the stand-in keeps it, the
/// app shows it; nothing is written there).
fn folder() -> &'static Path {
    Path::new(if cfg!(windows) { r"C:\Users\ada\Hearth" } else { "/home/ada/Hearth" })
}

fn wait_for_reply(at: &Endpoint, request: &Request) -> Reply {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match ask(at, request).unwrap() {
            Asked::Reply(r) => return r,
            Asked::NotRunning if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            Asked::NotRunning => panic!("the service never answered"),
        }
    }
}

#[test]
fn sign_in_then_sync_then_stop() {
    let homes = tempfile::tempdir().unwrap();
    let home = homes.path().join("a1");
    let p = program("allow 50", "syncing");
    let mut c = Connecting::start(&p, &home, "https://hearth.example", folder(), "laptop").unwrap();
    let ConnectEvent::Grant { verify_url, .. } = c.next_event().unwrap() else { panic!() };
    assert!(verify_url.starts_with("https://hearth.example/connect"));
    assert_eq!(c.next_event().unwrap(), ConnectEvent::Connected { user: "ada".into(), device: "d_standin".into() });

    let mut child = p.start(&home).unwrap();
    let at = Endpoint::for_account(&home, "a1");
    let Reply::Status(s) = wait_for_reply(&at, &Request::Status) else { panic!() };
    assert_eq!((s.state, s.device.as_str()), (State::Syncing, "laptop"));
    assert!(!s.transfers.is_empty());
    // The updater's courier: the service answers Hearth's (here: no) build.
    let releases = hearth_core_desktop::updates::ServiceReleases { endpoint: at.clone() };
    assert_eq!(hearth_core_desktop::updates::Releases::latest(&releases, "linux"), Ok(None));
    wait_for_reply(&at, &Request::Stop);
    assert!(child.wait().unwrap().success());
}

#[test]
fn a_denied_grant_ends_with_denied_and_connects_nothing() {
    let homes = tempfile::tempdir().unwrap();
    let home = homes.path().join("a1");
    let p = program("deny 10", "up-to-date");
    let mut c = Connecting::start(&p, &home, "https://hearth.example", folder(), "laptop").unwrap();
    assert!(matches!(c.next_event().unwrap(), ConnectEvent::Grant { .. }));
    assert_eq!(c.next_event().unwrap(), ConnectEvent::Denied);
    assert!(c.next_event().is_err());
    assert!(!home.join("standin.json").exists());
}

#[test]
fn a_server_that_is_not_a_hearth_fails_before_any_grant() {
    let homes = tempfile::tempdir().unwrap();
    let p = program("allow 10", "up-to-date");
    let mut c = Connecting::start(&p, &homes.path().join("a1"), "ftp://x", folder(), "laptop").unwrap();
    assert!(matches!(c.next_event().unwrap(), ConnectEvent::Failed { .. }));
}

#[test]
fn the_windows_and_mac_interface_signs_in_pauses_and_signs_out() {
    use hearth_core_desktop::tray::TrayState;
    use hearth_desktop::{Desktop, DesktopError};

    let config = tempfile::tempdir().unwrap();
    let p = program("allow 10", "up-to-date");
    let d = Desktop::new(config.path().display().to_string(), p.path.display().to_string()).unwrap();
    let s =
        d.clone().sign_in("https://hearth.example".into(), folder().display().to_string(), "laptop".into()).unwrap();
    assert!(matches!(s.next_event().unwrap(), ConnectEvent::Grant { .. }));
    assert!(matches!(s.next_event().unwrap(), ConnectEvent::Connected { .. }));
    let id = d.accounts()[0].id.clone();
    let deadline = Instant::now() + Duration::from_secs(10);
    while d.statuses()[0].report.is_none() {
        assert!(Instant::now() < deadline, "the service never answered");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(d.overall(d.statuses()).state, TrayState::UpToDate);
    d.pause(id.clone()).unwrap();
    assert_eq!(d.overall(d.statuses()).state, TrayState::Paused);
    assert!(matches!(d.approve(id.clone()), Err(DesktopError::Refused { .. })));
    d.sign_out(id.clone()).unwrap();
    assert!(d.accounts().is_empty());
    assert_eq!(d.overall(d.statuses()).state, TrayState::SignedOut);
}
