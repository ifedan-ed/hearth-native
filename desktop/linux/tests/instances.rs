//! Two starts on one session bus are one app (GApplication's primary
//! instance serves every later start): a later start hands its command
//! line to the primary and ends saying so; `--background` (the login
//! entry) leaves the window closed, a plain start opens it; a test run
//! that would draw or measure refuses to hand over (exit 3).
#![cfg(feature = "test-seams")]

mod common;

use std::process::Command;

use common::Home;

#[test]
fn later_starts_hand_their_command_line_to_the_running_app() {
    let home = Home::new("up-to-date", "allow 0");
    let dir = home.dir.path();
    let log = dir.join("starts.log");
    // One session bus for all four starts. The primary is started plain
    // and writes a line per start it handles; the later starts run once
    // it has written its own, and the third start it handles ends it.
    let script = r#"
        "$APP" 2>"$D/a.err" & a=$!
        n=0; until [ -s "$LOG" ] || [ $n -ge 300 ]; do sleep 0.1; n=$((n + 1)); done
        later() { env -u HEARTH_TEST_INSTANCES timeout 15 "$@"; }
        later "$APP" --background 2>"$D/b.err"; echo $? >"$D/b.code"
        later env HEARTH_TEST_SHOT=panel "$APP" 2>"$D/d.err"; echo $? >"$D/d.code"
        later "$APP" 2>"$D/c.err"; echo $? >"$D/c.code"
        wait $a; echo $? >"$D/a.code"
    "#;
    let mut c = Command::new("timeout");
    c.args(["60", "dbus-run-session", "--", "sh", "-c", script]);
    home.app_env(&mut c);
    c.env("APP", env!("CARGO_BIN_EXE_hearth-desktop"))
        .env("D", dir)
        .env("LOG", &log)
        .env("HEARTH_TEST_INSTANCES", &log);
    let out = c.output().unwrap();
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap_or_default();
    // A later start that is not handed over runs as an app of its own until
    // its `timeout` (exit 124). The usual cause: the bus refused the user
    // (dbus-daemon needs the user's passwd entry; the lane provides one).
    assert!(
        !read("a.err").contains("no session bus"),
        "the primary got no session bus (does this user have a passwd entry?): {}",
        read("a.err")
    );
    // On a failure every start's own words are shown, not only the bus's.
    let all = || {
        ["a", "b", "c", "d"]
            .iter()
            .map(|n| format!("{n}: code {:?}, {}", read(&format!("{n}.code")), read(&format!("{n}.err"))))
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert!(out.status.success(), "{}\nlog: {:?}\n{}", String::from_utf8_lossy(&out.stderr), read("starts.log"), all());
    let code = |n: &str| read(&format!("{n}.code")).trim().to_string();

    // The primary: its own start shows the window, the login entry's
    // start leaves it, the plain one shows it again; then it ends.
    assert_eq!(read("starts.log"), "window\nhidden\nwindow\n", "primary: {}", read("a.err"));
    assert_eq!(code("a"), "0", "{}", read("a.err"));
    // The later starts end at once, saying where their start went.
    for n in ["b", "c"] {
        assert_eq!(code(n), "0", "{n}: {}", read(&format!("{n}.err")));
        assert!(read(&format!("{n}.err")).contains("already running"), "{n}: {}", read(&format!("{n}.err")));
    }
    // A test run cannot be handed over: it fails, and the primary never
    // heard of it (three starts above, not four).
    assert_eq!(code("d"), "3", "{}", read("d.err"));
    assert!(read("d.err").contains("a test run needs its own"), "{}", read("d.err"));
}
