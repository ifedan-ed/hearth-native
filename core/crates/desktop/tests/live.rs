//! The desktop apps' whole path against the real sync service and a real,
//! throwaway Hearth: two computers (two hubs, as two installed apps) sign
//! in through `connect --events` and the person's Allow on Hearth's page,
//! then sync a folder both ways, meet a conflict, are paused and resumed,
//! and lose their line to Hearth and get it back. Everything goes through
//! the hub the Linux app uses (and the Windows and Mac apps through the
//! ffi), so what passes here is what the apps do.
//!
//! Ignored in the ordinary run: it needs a Hearth, the real `hearth-sync`
//! and the browser half of the sign-in. ci/desktop-e2e/run.sh starts a
//! throwaway Hearth and runs it with `--ignored`; the settings are
//! required, none is guessed:
//!
//! - `HEARTH_DESKTOP_E2E_URL`: Hearth's public address, where this test's
//!   relay listens (`http://localhost:PORT`; the server's own PUBLIC_URL,
//!   so a browser grant's page is at the address signed in to).
//! - `HEARTH_DESKTOP_E2E_BACKEND`: where the server itself listens
//!   (`127.0.0.1:PORT`): the relay's other end.
//! - `HEARTH_DESKTOP_E2E_USER`, `HEARTH_DESKTOP_E2E_PASSWORD_FILE`: the
//!   temporary account made for the run.
//! - `HEARTH_DESKTOP_E2E_WEB`: ci/desktop-e2e/web.py, the person's browser.
//! - `HEARTH_DESKTOP_E2E_PYTHON`: the Python that runs it.
//! - `HEARTH_SYNC_PROGRAM`: the real service's program.
//! - `HEARTH_DESKTOP_E2E_WORK`: a folder on a disk for the run.
//! - `HEARTH_DESKTOP_E2E_OUT`: where the service's own lines are kept
//!   (`service-lines.jsonl`: the protocol's fixture, as written).
//! - `HEARTH_DESKTOP_E2E_SHOTS` (may be empty: no pictures): a program run
//!   before the sign-out with the first computer's XDG_CONFIG_HOME, which
//!   draws the Linux app's screens on the real service
//!   (ci/desktop-e2e/shots.sh).
//! - `HEARTH_DESKTOP_E2E_MOVE` (may be empty: not tried): a program that
//!   moves the Hearth to another address and prints that one.
//!
//! The same test on every system; ci/windows/live.ps1 runs it on Windows.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use hearth_core_desktop::conflict;
use hearth_core_desktop::connect::Connecting;
use hearth_core_desktop::hub::{Hub, HubError};
use hearth_core_desktop::link::Endpoint;
use hearth_core_desktop::protocol::{ActivityKind, ConnectEvent, Request, State, StatusReport};
use hearth_core_desktop::service::Program;

/// A required setting.
fn setting(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set (ci/desktop-e2e/run.sh sets it)"))
}

/// A TCP relay in front of Hearth that can be cut: while cut, every open
/// connection is closed and new ones are closed as they come, as a
/// network that is gone looks to the service.
struct Relay {
    up: Arc<AtomicBool>,
    open: Arc<Mutex<Vec<TcpStream>>>,
}

impl Relay {
    /// Listens at the public address and forwards to `backend`.
    fn start(public: &str, backend: &str) -> Relay {
        let port = public.rsplit(':').next().unwrap().trim_end_matches('/');
        let listener = TcpListener::bind(format!("127.0.0.1:{port}")).unwrap();
        let up = Arc::new(AtomicBool::new(true));
        let open = Arc::new(Mutex::new(Vec::new()));
        let (u, o, backend) = (Arc::clone(&up), Arc::clone(&open), backend.to_string());
        std::thread::spawn(move || {
            for client in listener.incoming().flatten() {
                if !u.load(Ordering::SeqCst) {
                    let _ = client.shutdown(Shutdown::Both);
                    continue;
                }
                let Ok(server) = TcpStream::connect(&backend) else { continue };
                {
                    let mut o = o.lock().unwrap();
                    o.push(client.try_clone().unwrap());
                    o.push(server.try_clone().unwrap());
                }
                pipe(client.try_clone().unwrap(), server.try_clone().unwrap());
                pipe(server, client);
            }
        });
        Relay { up, open }
    }

    /// The line is gone.
    fn cut(&self) {
        self.up.store(false, Ordering::SeqCst);
        for s in self.open.lock().unwrap().drain(..) {
            let _ = s.shutdown(Shutdown::Both);
        }
    }

    /// The line is back.
    fn restore(&self) {
        self.up.store(true, Ordering::SeqCst);
    }
}

/// Copies one direction of a connection until either end closes.
fn pipe(mut from: TcpStream, mut to: TcpStream) {
    std::thread::spawn(move || {
        let mut buf = [0u8; 64 * 1024];
        loop {
            match from.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if to.write_all(&buf[..n]).is_err() {
                        break;
                    }
                }
            }
        }
        let _ = to.shutdown(Shutdown::Write);
    });
}

/// The person's browser: Allow or Cancel on Hearth's page of a grant.
fn browser(decision: &str, verify_url: &str) {
    // The server's address: the page's, without its path.
    let end = verify_url.match_indices('/').nth(2).unwrap().0;
    let out = std::process::Command::new(setting("HEARTH_DESKTOP_E2E_PYTHON"))
        .arg("-I")
        .arg(setting("HEARTH_DESKTOP_E2E_WEB"))
        .args([&verify_url[..end], &setting("HEARTH_DESKTOP_E2E_USER")])
        .arg(setting("HEARTH_DESKTOP_E2E_PASSWORD_FILE"))
        .args([decision, verify_url])
        .output()
        .unwrap();
    assert!(out.status.success(), "the browser's {decision} failed: {}", String::from_utf8_lossy(&out.stderr));
}

/// One computer: an installed app's state and its synced folder.
struct Computer {
    name: &'static str,
    hub: Arc<Hub>,
    config: PathBuf,
    folder: PathBuf,
    id: String,
}

impl Computer {
    /// Signs in as the person does: Continue, Hearth's page opened, Allow.
    fn sign_in(work: &Path, name: &'static str) -> Computer {
        let program = Program { path: PathBuf::from(setting("HEARTH_SYNC_PROGRAM")) };
        // `<name>/hearth-desktop`: the folder the Linux app keeps under
        // XDG_CONFIG_HOME, so its screens can be drawn on this state.
        let config = work.join(name).join("hearth-desktop");
        let hub = Hub::open(&config, program).unwrap();
        // Not there yet, as on most computers: the app makes it.
        let folder = work.join(format!("{name}-Hearth"));
        assert!(!folder.exists());
        Computer::sign_in_to(&setting("HEARTH_DESKTOP_E2E_URL"), name, hub, config, folder)
    }

    /// The same, with an app and a folder that are there already.
    fn sign_in_to(url: &str, name: &'static str, hub: Arc<Hub>, config: PathBuf, folder: PathBuf) -> Computer {
        let mut signing = hub.sign_in(url, &folder, name).unwrap();
        let ConnectEvent::Grant { verify_url, code, .. } = signing.next_event().unwrap() else {
            panic!("no grant");
        };
        // This Hearth offers the approval in the browser: no code, and
        // the page is at the address signed in to.
        assert_eq!(code, "", "a browser grant has no code");
        assert!(verify_url.starts_with(url), "{verify_url}");
        browser("allow", &verify_url);
        match signing.next_event().unwrap() {
            ConnectEvent::Connected { user, .. } => assert_eq!(user, setting("HEARTH_DESKTOP_E2E_USER")),
            other => panic!("{name}: {other:?}"),
        }
        let id = signing.id().to_string();
        Computer { name, hub, config, folder, id }
    }

    /// The service's report; none while it is not running.
    fn report(&self) -> Option<StatusReport> {
        self.hub.statuses().into_iter().find(|s| s.account.id == self.id).and_then(|s| s.report)
    }

    /// Waits until the report says `want`, failing with the last report.
    fn until(&self, want: State, within: Duration) -> StatusReport {
        let deadline = Instant::now() + within;
        let mut last = None;
        while Instant::now() < deadline {
            if let Some(r) = self.report() {
                if r.state == want {
                    return r;
                }
                last = Some(r);
            }
            std::thread::sleep(Duration::from_millis(300));
        }
        panic!("{}: never {want:?} in {within:?}; last {last:#?}", self.name);
    }

    fn ask(&self, request: &Request) -> String {
        self.hub.done(&self.id, request).unwrap()
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.folder.join(rel)
    }

    fn write(&self, rel: &str, bytes: &[u8]) {
        let p = self.path(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, bytes).unwrap();
    }

    /// Waits until the file at `rel` holds `bytes`.
    fn until_holds(&self, rel: &str, bytes: &[u8], within: Duration) {
        let deadline = Instant::now() + within;
        while Instant::now() < deadline {
            if std::fs::read(self.path(rel)).is_ok_and(|b| b == bytes) {
                return;
            }
            std::thread::sleep(Duration::from_millis(300));
        }
        panic!("{}: {rel} never arrived in {within:?}; report {:#?}", self.name, self.report());
    }

    /// The files whose names start with `stem` in the folder's top level.
    fn named_like(&self, stem: &str) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.folder)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with(stem))
            .collect();
        names.sort();
        names
    }
}

/// Some bytes no other file of the run has.
fn bytes(seed: u8, len: usize) -> Vec<u8> {
    (0..len).map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed)).collect()
}

const SETTLE: Duration = Duration::from_secs(120);

#[test]
#[ignore = "needs a throwaway Hearth and the real service: ci/desktop-e2e/run.sh"]
fn two_computers_sign_in_sync_both_ways_and_survive_a_conflict_a_pause_and_a_lost_line() {
    let work = PathBuf::from(setting("HEARTH_DESKTOP_E2E_WORK"));
    let out = PathBuf::from(setting("HEARTH_DESKTOP_E2E_OUT"));
    std::fs::create_dir_all(&out).unwrap();
    let relay = Relay::start(&setting("HEARTH_DESKTOP_E2E_URL"), &setting("HEARTH_DESKTOP_E2E_BACKEND"));

    step("a sign-in refused on Hearth's page ends as denied, and keeps nothing");
    {
        let program = Program { path: PathBuf::from(setting("HEARTH_SYNC_PROGRAM")) };
        let hub = Hub::open(&work.join("refused").join("hearth-desktop"), program).unwrap();
        let folder = work.join("refused-Hearth");
        let mut signing = hub.sign_in(&setting("HEARTH_DESKTOP_E2E_URL"), &folder, "refused").unwrap();
        let ConnectEvent::Grant { verify_url, .. } = signing.next_event().unwrap() else { panic!("no grant") };
        browser("cancel", &verify_url);
        assert_eq!(signing.next_event().unwrap(), ConnectEvent::Denied);
        assert!(hub.accounts().is_empty());
        assert!(!folder.exists(), "the folder made for a refused sign-in was left");
    }

    step("a sign-in allowed after its app was gone does not block the next one");
    {
        let program = Program { path: PathBuf::from(setting("HEARTH_SYNC_PROGRAM")) };
        let config = work.join("gone").join("hearth-desktop");
        let (url, folder) = (setting("HEARTH_DESKTOP_E2E_URL"), work.join("gone-Hearth"));
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("mine.txt"), "mine").unwrap();
        let home = config.join("accounts").join("a1");
        let mut left = Connecting::start(&program, &home, &url, &folder, "gone").unwrap();
        let ConnectEvent::Grant { verify_url, .. } = left.next_event().unwrap() else { panic!("no grant") };
        browser("allow", &verify_url);
        assert!(matches!(left.next_event().unwrap(), ConnectEvent::Connected { .. }));
        let hub = Hub::open(&config, program).unwrap();
        assert!(hub.accounts().is_empty());
        // The service gives a new grant only when nothing is connected there.
        let mut signing = hub.sign_in(&url, &folder, "gone").unwrap();
        let ConnectEvent::Grant { verify_url, .. } = signing.next_event().unwrap() else { panic!("no grant") };
        browser("cancel", &verify_url);
        assert_eq!(signing.next_event().unwrap(), ConnectEvent::Denied);
        assert_eq!(std::fs::read(folder.join("mine.txt")).unwrap(), b"mine");
    }

    step("two computers sign in; each service starts and is up to date");
    let a = Computer::sign_in(&work, "laptop");
    let b = Computer::sign_in(&work, "desktop");
    a.until(State::UpToDate, SETTLE);
    b.until(State::UpToDate, SETTLE);

    step("both ways: a file from each computer reaches the other");
    let from_a = bytes(1, 4_000);
    let from_b = bytes(2, 3 << 20);
    a.write("Docs/from-laptop.txt", &from_a);
    b.write("Photos/from-desktop.bin", &from_b);
    b.until_holds("Docs/from-laptop.txt", &from_a, SETTLE);
    a.until_holds("Photos/from-desktop.bin", &from_b, SETTLE);
    let r = a.until(State::UpToDate, SETTLE);
    let seen =
        |r: &StatusReport, path: &str, kind: ActivityKind| r.activity.iter().any(|l| l.path == path && l.kind == kind);
    assert!(seen(&r, "Docs/from-laptop.txt", ActivityKind::Uploaded), "{:#?}", r.activity);
    assert!(seen(&r, "Photos/from-desktop.bin", ActivityKind::Downloaded), "{:#?}", r.activity);
    keep_lines(&a, &out);

    step("a conflict: both change one file while paused; both versions are kept on both");
    a.write("shared.txt", b"the first version");
    b.until_holds("shared.txt", b"the first version", SETTLE);
    a.until(State::UpToDate, SETTLE);
    b.until(State::UpToDate, SETTLE);
    a.ask(&Request::Pause);
    b.ask(&Request::Pause);
    a.until(State::PausedByYou, SETTLE);
    b.until(State::PausedByYou, SETTLE);
    a.write("shared.txt", b"the laptop's version");
    b.write("shared.txt", b"the desktop's version");
    a.ask(&Request::Resume);
    a.until(State::UpToDate, SETTLE);
    b.ask(&Request::Resume);
    b.until(State::UpToDate, SETTLE);
    let deadline = Instant::now() + SETTLE;
    while (a.named_like("shared").len() < 2 || b.named_like("shared").len() < 2) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(500));
    }
    a.until(State::UpToDate, SETTLE);
    b.until(State::UpToDate, SETTLE);
    assert_eq!(a.named_like("shared"), b.named_like("shared"), "the same names on both");
    assert_eq!(a.named_like("shared").len(), 2, "{:?}", a.named_like("shared"));
    let contents = |c: &Computer| {
        let mut v: Vec<Vec<u8>> =
            c.named_like("shared").iter().map(|n| std::fs::read(c.folder.join(n)).unwrap()).collect();
        v.sort();
        v
    };
    let mut both = vec![b"the desktop's version".to_vec(), b"the laptop's version".to_vec()];
    both.sort();
    assert_eq!(contents(&a), both, "both versions on the laptop");
    assert_eq!(contents(&b), both, "both versions on the desktop");
    // Each computer lists the copy: the one that made it, and the one it
    // reached (the service notes a received copy by its name).
    for c in [&a, &b] {
        let listed = c.report().map(|r| r.conflicts).unwrap_or_default();
        assert_eq!(listed.len(), 1, "{}: {listed:?}", c.name);
        assert!(listed[0].starts_with("shared (conflict "), "{}: {listed:?}", c.name);
    }

    step("paused: nothing leaves the computer until it is resumed");
    a.ask(&Request::Pause);
    a.until(State::PausedByYou, SETTLE);
    a.write("while-paused.txt", b"held back");
    std::thread::sleep(Duration::from_secs(8));
    assert!(!b.path("while-paused.txt").exists(), "a paused computer sent a file");
    a.ask(&Request::Resume);
    b.until_holds("while-paused.txt", b"held back", SETTLE);

    step("the line to Hearth is cut: offline, and the change made meanwhile goes once it is back");
    a.until(State::UpToDate, SETTLE);
    relay.cut();
    a.until(State::Offline, SETTLE);
    a.write("while-offline.txt", b"made without a line");
    std::thread::sleep(Duration::from_secs(5));
    relay.restore();
    b.until_holds("while-offline.txt", b"made without a line", SETTLE);
    a.until(State::UpToDate, SETTLE);
    b.until(State::UpToDate, SETTLE);
    keep_lines(&a, &out);

    let shots = setting("HEARTH_DESKTOP_E2E_SHOTS");
    if !shots.is_empty() {
        step("the Linux app's screens, drawn on the real service");
        let ok = std::process::Command::new(&shots).arg(work.join(a.name)).status().unwrap().success();
        assert!(ok, "{shots} failed");
    }

    step("Keep This Copy, where the service says which file the original is");
    // The one that made the copy knows it. Only a service from before
    // `originals`, whose status has no such list, may leave it unsaid; no
    // app offers the button then.
    let tells = raw(&a, r#"{"ask":"status"}"#).contains(r#""originals":"#);
    let maker = [&a, &b].into_iter().find_map(|c| c.report().filter(|r| !r.originals.is_empty()).map(|r| (c, r)));
    match maker {
        None if tells => panic!("the service names no original: {:#?} {:#?}", a.report(), b.report()),
        None => eprintln!("   not told by this service: not offered"),
        Some((c, r)) => {
            let copy = conflict::read(&c.folder, &r.conflicts[0], &r.originals).unwrap();
            assert_eq!(copy.original.as_deref(), Some("shared.txt"));
            let mine = std::fs::read(c.path(&copy.path)).unwrap();
            press(c, "Keep This Copy", || {
                let replaced = conflict::take_place(&c.folder, &copy).unwrap();
                // The app's trash.
                std::fs::remove_file(c.path(&replaced)).unwrap();
            });
            // A second press finds nothing left to do.
            assert!(conflict::take_place(&c.folder, &copy).is_err());
            a.until_holds("shared.txt", &mine, SETTLE);
            b.until_holds("shared.txt", &mine, SETTLE);
            let deadline = Instant::now() + SETTLE;
            let settled =
                |c: &Computer| c.named_like("shared").len() == 1 && c.report().is_some_and(|r| r.conflicts.is_empty());
            while !(settled(&a) && settled(&b)) && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(300));
            }
            for c in [&a, &b] {
                assert!(settled(c), "{}: {:?} {:#?}", c.name, c.named_like("shared"), c.report());
            }
        }
    }

    step("Keep Both, for a folder: each computer gives another folder the same name");
    a.write("Left/l.txt", b"from the left");
    b.write("Right/r.txt", b"from the right");
    b.until_holds("Left/l.txt", b"from the left", SETTLE);
    a.until_holds("Right/r.txt", b"from the right", SETTLE);
    for c in [&a, &b] {
        c.until(State::UpToDate, SETTLE);
        c.ask(&Request::Pause);
        c.until(State::PausedByYou, SETTLE);
    }
    std::fs::rename(a.path("Left"), a.path("Trip")).unwrap();
    std::fs::rename(b.path("Right"), b.path("Trip")).unwrap();
    a.ask(&Request::Resume);
    a.until(State::UpToDate, SETTLE);
    b.ask(&Request::Resume);
    let listed = |c: &Computer| {
        let conflicts = c.report().map(|r| r.conflicts).unwrap_or_default();
        conflicts.into_iter().find(|p| p.starts_with("Trip (conflict ") && c.path(p).is_dir())
    };
    let wait = |what: &str, done: &dyn Fn() -> bool| {
        let deadline = Instant::now() + SETTLE;
        while !done() {
            assert!(Instant::now() < deadline, "{what}: {:#?} {:#?}", a.report(), b.report());
            std::thread::sleep(Duration::from_millis(300));
        }
    };
    wait("no folder was set aside", &|| listed(&a).is_some() && listed(&b).is_some());
    b.until(State::UpToDate, SETTLE);
    let path = listed(&b).unwrap();
    press(&b, "Keep Both", || {
        conflict::keep_both(&b.folder, &conflict::read(&b.folder, &path, &[]).unwrap()).unwrap();
    });
    for c in [&a, &b] {
        wait("the folder did not get its own name", &|| {
            let trips = c.named_like("Trip");
            let held = |file: &str| trips.iter().any(|t| c.path(t).join(file).is_file());
            trips.len() == 2 && listed(c).is_none() && held("l.txt") && held("r.txt")
        });
        assert!(!c.named_like("Trip").iter().any(|t| t.contains("(conflict ")), "{:?}", c.named_like("Trip"));
        c.until(State::UpToDate, SETTLE);
    }

    step("a large removal: Keep Files puts them back, Allow lets them go, each for the removal shown");
    // Over the service's line of 100 files.
    const MANY: usize = 120;
    for i in 0..MANY {
        a.write(&format!("Many/{i:03}.txt"), format!("file {i}").as_bytes());
    }
    let many = |c: &Computer| std::fs::read_dir(c.path("Many")).map_or(0, |d| d.count());
    wait("the many files did not arrive", &|| many(&b) == MANY);
    for (button, left) in [("Keep Files", MANY), ("Allow", 0)] {
        a.until(State::UpToDate, SETTLE);
        b.until(State::UpToDate, SETTLE);
        std::fs::rename(a.path("Many"), work.join(button)).unwrap();
        wait("the service did not ask", &|| a.report().is_some_and(|r| !r.mass_change.is_empty()));
        let shown = a.until(State::Stopped, SETTLE);
        assert_eq!(shown.mass_change.iter().map(|m| m.count).sum::<u64>(), MANY as u64, "{shown:#?}");
        let token = shown.mass_change_token;
        for other in [None, token.map(|t| t ^ 1)] {
            let refused = a.hub.done(&a.id, &Request::ApproveMassChange { token: other });
            assert!(matches!(refused, Err(HubError::Refused(_))), "{refused:?}");
        }
        assert_eq!(many(&b), MANY, "the removal did not wait");
        press(&a, button, || {
            a.ask(&if left == 0 { Request::ApproveMassChange { token } } else { Request::KeepMassChange { token } });
        });
        wait("the answer was not carried out", &|| many(&a) == left);
        if left == 0 {
            // The other computer asks before it removes them from its disk.
            wait("the other computer did not ask", &|| b.report().is_some_and(|r| !r.mass_change.is_empty()));
            let token = b.until(State::Stopped, SETTLE).mass_change_token;
            assert_eq!(many(&b), MANY, "the other computer's removal did not wait");
            press(&b, button, || {
                b.ask(&Request::ApproveMassChange { token });
            });
            wait("the other computer's answer was not carried out", &|| many(&b) == 0);
        }
        a.until(State::UpToDate, SETTLE);
        assert_eq!((many(&a), many(&b)), (left, left));
    }

    step("sign out: the service stops, the device is removed, the folder stays");
    let kept = std::fs::read(a.path("Docs/from-laptop.txt")).unwrap();
    a.hub.sign_out(&a.id).unwrap();
    assert!(a.hub.accounts().is_empty());
    assert_eq!(std::fs::read(a.path("Docs/from-laptop.txt")).unwrap(), kept);
    match a.hub.done(&a.id, &Request::Status) {
        Err(HubError::NoAccount) => {}
        other => panic!("{other:?}"),
    }

    let move_hearth = setting("HEARTH_DESKTOP_E2E_MOVE");
    if move_hearth.is_empty() {
        return b.hub.sign_out(&b.id).unwrap();
    }
    step("Hearth moves to another address: the account is removed here, and the same folder signs in there");
    relay.cut();
    let moved = std::process::Command::new(move_hearth).output().unwrap();
    assert!(moved.status.success(), "{moved:?}");
    let url = String::from_utf8(moved.stdout).unwrap().trim().to_string();
    // Made while nothing answers: only this computer has it.
    b.write("Docs/meanwhile.txt", b"meanwhile");
    let before = files(&b.folder);
    assert!(before.len() >= 3, "{:?}", before.keys());
    let why = b.hub.sign_out(&b.id).unwrap_err();
    assert_eq!(why.to_string(), "Hearth did not answer. Try again when you are connected.");
    press(&b, "Remove from This Computer", || b.hub.remove_account(&b.id).unwrap());
    let home = b.config.join("accounts").join(&b.id);
    for gone in ["settings.json", "token", "state.db"] {
        assert!(!home.join(gone).exists(), "{gone} was left");
    }
    assert_eq!(files(&b.folder), before);
    // Opened anew: the app itself may have taken the account off the list.
    let hub = Hub::open(&b.config, Program { path: PathBuf::from(setting("HEARTH_SYNC_PROGRAM")) }).unwrap();
    assert!(hub.accounts().is_empty());
    let b = Computer::sign_in_to(&url, "desktop", hub, b.config, b.folder);
    b.until(State::UpToDate, SETTLE);
    assert_eq!(files(&b.folder), before, "the folder changed when it signed in again");
    // A new computer gets the same files, each once, and both go on syncing.
    let config = work.join("third").join("hearth-desktop");
    let hub = Hub::open(&config, Program { path: PathBuf::from(setting("HEARTH_SYNC_PROGRAM")) }).unwrap();
    let c = Computer::sign_in_to(&url, "third", hub, config, work.join("third-Hearth"));
    c.until_holds("Docs/meanwhile.txt", b"meanwhile", SETTLE);
    c.until(State::UpToDate, SETTLE);
    assert_eq!(files(&c.folder), before);
    c.write("Docs/after.txt", b"after");
    b.until_holds("Docs/after.txt", b"after", SETTLE);
    b.until(State::UpToDate, SETTLE);
    assert_eq!(files(&b.folder), files(&c.folder));
    b.hub.sign_out(&b.id).unwrap();
    c.hub.sign_out(&c.id).unwrap();
}

/// Every file in `folder` with its bytes, less the service's own.
fn files(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut folders = vec![folder.to_path_buf()];
    while let Some(dir) = folders.pop() {
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            let path = e.path();
            if e.file_name().to_string_lossy().starts_with(".hearthsync") {
                continue;
            }
            if path.is_dir() {
                folders.push(path);
            } else {
                found.insert(path.strip_prefix(folder).unwrap().to_path_buf(), std::fs::read(&path).unwrap());
            }
        }
    }
    found
}

/// Presses `button` in the Linux app on computer `c`, where the run has the
/// app (HEARTH_DESKTOP_E2E_SHOTS); `shared` is what the button does in the
/// shared code, for a run without it.
fn press(c: &Computer, button: &str, shared: impl FnOnce()) {
    let script = setting("HEARTH_DESKTOP_E2E_SHOTS");
    if script.is_empty() {
        return shared();
    }
    let ok = std::process::Command::new(&script).arg(c.config.parent().unwrap()).arg(button).status().unwrap();
    assert!(ok.success(), "{button} in the app failed");
}

/// Prints a step, so the run's log reads as the story.
fn step(what: &str) {
    eprintln!("== {what}");
}

/// Keeps the service's own status and folders lines, as it wrote them on
/// its endpoint, for the protocol's fixture.
fn keep_lines(c: &Computer, out: &Path) {
    let lines: String = [r#"{"ask":"status"}"#, r#"{"ask":"folders"}"#].iter().map(|ask| raw(c, ask)).collect();
    std::fs::write(out.join("service-lines.jsonl"), lines).unwrap();
}

/// The service's answer to `ask`, the line as it wrote it.
fn raw(c: &Computer, ask: &str) -> String {
    let accounts = hearth_core_desktop::accounts::Accounts::load(&c.config).unwrap();
    let mut s = connect(&accounts.endpoint(&c.id));
    s.write_all(format!("{ask}\n").as_bytes()).unwrap();
    let mut line = String::new();
    BufReader::new(s).read_line(&mut line).unwrap();
    line
}

#[cfg(unix)]
fn connect(at: &Endpoint) -> std::os::unix::net::UnixStream {
    let Endpoint::Socket(path) = at else { panic!("{at:?}") };
    std::os::unix::net::UnixStream::connect(path).unwrap()
}

/// A named pipe's client side is a file opened for both ways.
#[cfg(windows)]
fn connect(at: &Endpoint) -> std::fs::File {
    let Endpoint::Pipe(name) = at else { panic!("{at:?}") };
    std::fs::OpenOptions::new().read(true).write(true).open(name).unwrap()
}
