//! The apps' whole path against the stand-in's program, as they will
//! run the real service: sign in through `connect --events`, start the
//! service, ask it, stop it. Proves the shared crate's driver, the
//! commands' arguments and the endpoint (the Unix socket, Windows' named
//! pipe) agree with the stand-in, on every OS the apps run on.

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
/// Every wrapper is written once, before any test starts a process: a
/// script written while another test forks is held open for writing by
/// that child until it execs, and running it then fails with "text file
/// busy" (ETXTBSY). The first `program` call writes them all; the others
/// wait for it.
fn program(grant: &str, scene: &str) -> Program {
    static WRITTEN: OnceLock<Vec<((&str, &str), PathBuf)>> = OnceLock::new();
    let written = WRITTEN.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap().keep();
        let standin = env!("CARGO_BIN_EXE_hearth-sync-standin");
        let mut out = Vec::new();
        for (n, (g, s)) in WRAPPERS.iter().enumerate() {
            let sub = dir.join(n.to_string());
            std::fs::create_dir(&sub).unwrap();
            out.push(((*g, *s), wrapper(&sub, g, s, standin)));
        }
        out
    });
    let path = written.iter().find(|(k, _)| *k == (grant, scene)).map(|(_, p)| p.clone());
    Program { path: path.unwrap_or_else(|| panic!("add ({grant:?}, {scene:?}) to WRAPPERS")) }
}

/// The grant and scene pairs the tests use.
const WRAPPERS: [(&str, &str); 5] = [
    ("allow 50", "syncing"),
    ("deny 10", "up-to-date"),
    ("allow 10", "up-to-date"),
    ("allow 10", "paused"),
    ("allow 60000", "up-to-date"),
];

#[cfg(unix)]
fn wrapper(dir: &Path, grant: &str, scene: &str, standin: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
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

#[test]
fn the_linux_hub_signs_in_asks_and_signs_out() {
    use hearth_core_desktop::hub::{Hub, HubError};
    use hearth_core_desktop::tray::TrayState;
    use hearth_core_desktop::updates::{Distribution, TrustedKey};

    let config = tempfile::tempdir().unwrap();
    let hub = Hub::open(config.path(), program("allow 10", "paused")).unwrap();
    let mut s = hub.sign_in("https://hearth.example", Path::new("/tmp/Hearth"), "laptop").unwrap();
    assert!(matches!(s.next_event().unwrap(), ConnectEvent::Grant { .. }));
    assert!(matches!(s.next_event().unwrap(), ConnectEvent::Connected { .. }));
    let id = s.id().to_string();
    assert_eq!(hub.last_server().as_deref(), Some("https://hearth.example"));
    let deadline = Instant::now() + Duration::from_secs(10);
    while hub.statuses()[0].report.is_none() {
        assert!(Instant::now() < deadline, "the service never answered");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(hub.statuses()[0].tray.state, TrayState::Paused);
    hub.done(&id, &Request::Resume).unwrap();
    assert_eq!(hub.statuses()[0].tray.state, TrayState::UpToDate);
    assert!(matches!(hub.done(&id, &Request::ApproveMassChange), Err(HubError::Refused(_))));
    assert!(matches!(hub.done("a9", &Request::Pause), Err(HubError::NoAccount)));
    // Updates go through the service, which the stand-in answers with no
    // newer build; a store's build has no updater of its own.
    let key = || TrustedKey::from_base64(&format!("{}=", "A".repeat(43))).unwrap();
    let updater = hub.updater(Distribution::Direct, key(), 1).unwrap().expect("a direct build updates itself");
    assert!(matches!(updater.check(), Ok(None)));
    assert!(hub.updater(Distribution::Store, key(), 1).unwrap().is_none());
    hub.sign_out(&id).unwrap();
    assert!(hub.accounts().is_empty());
}

#[test]
fn cancel_from_another_thread_ends_a_waiting_grant_at_once() {
    let homes = tempfile::tempdir().unwrap();
    // The grant would wait a minute for an answer.
    let p = program("allow 60000", "up-to-date");
    let mut c =
        Connecting::start(&p, &homes.path().join("a1"), "https://hearth.example", Path::new("/tmp/H"), "laptop")
            .unwrap();
    assert!(matches!(c.next_event().unwrap(), ConnectEvent::Grant { .. }));
    let cancel = c.canceller();
    let waiter = std::thread::spawn(move || c.next_event());
    let t = Instant::now();
    std::thread::sleep(Duration::from_millis(50));
    cancel.cancel();
    assert!(matches!(waiter.join().unwrap(), Ok(ConnectEvent::Failed { .. })));
    assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
    assert!(!homes.path().join("a1").join("standin.json").exists());
}
