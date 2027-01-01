//! An account whose service ends at each start (the third reading of
//! 1 January 2027): the app leaves no dead process behind, and the log
//! keeps what each start said. A file of its own, since it counts every
//! child of its process.
#![cfg(target_os = "linux")]

use std::os::unix::fs::PermissionsExt;
use std::time::{Duration, Instant};

use hearth_core_desktop::hub::Hub;
use hearth_core_desktop::service::{Program, log_path};

/// This process's children, ended ones that were not collected included.
fn children() -> usize {
    let parent = |stat: String| stat.rsplit_once(") ")?.1.split(' ').nth(1)?.parse::<u32>().ok();
    std::fs::read_dir("/proc")
        .unwrap()
        .flatten()
        .filter_map(|e| std::fs::read_to_string(e.path().join("stat")).ok())
        .filter_map(parent)
        .filter(|id| *id == std::process::id())
        .count()
}

#[test]
fn a_service_that_ends_at_each_start_leaves_no_dead_process_and_keeps_its_log() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("service");
    let standin = env!("CARGO_BIN_EXE_hearth-sync-standin");
    let text = format!(
        "#!/bin/sh\n[ \"$3\" != run ] || {{ echo ended >&2; exit 1; }}\nHEARTH_STANDIN_GRANT='allow 10' exec '{standin}' \"$@\"\n"
    );
    std::fs::write(&path, text).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();

    let hub = Hub::open(&dir.path().join("config"), Program { path }).unwrap();
    let mut s = hub.sign_in("https://hearth.example", &dir.path().join("Hearth"), "laptop").unwrap();
    while !s.next_event().unwrap().is_final() {}
    for _ in 0..5 {
        hub.start_service("a1").unwrap();
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        assert!(hub.statuses()[0].report.is_none());
        let left = children();
        if left == 0 {
            break;
        }
        assert!(Instant::now() < deadline, "{left} processes were left");
        std::thread::sleep(Duration::from_millis(20));
    }
    // The start after the sign-in, and the five.
    let log = std::fs::read_to_string(log_path(&dir.path().join("config/accounts/a1"))).unwrap();
    assert_eq!(log, "ended\n".repeat(6));
}
