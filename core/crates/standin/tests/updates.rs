//! The in-app updater as an app uses it, end to end against the stand-in
//! binary: a signed newer build offered, downloaded and checked; and each
//! offer the core must turn down (another key, bytes changed after
//! signing, another platform or app, the same or an older build, a file
//! that is not the signed one) ending as "no update" or a refused file.

use hearth_core::*;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::process::{Child, Command};
use std::sync::{Arc, Mutex};

struct Standin(Child, String);
impl Drop for Standin {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn standin() -> Standin {
    // On a free port the stand-in takes itself, read from its first line:
    // a port chosen here and handed over raced with the other tests'.
    let mut child = Command::new(env!("CARGO_BIN_EXE_hearth-standin"))
        .args(["--listen", "127.0.0.1:0"])
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut err = std::io::BufReader::new(child.stderr.take().unwrap());
    let mut line = String::new();
    std::io::BufRead::read_line(&mut err, &mut line).unwrap();
    let listen = line.trim().rsplit(' ').next().unwrap().to_string();
    assert!(line.contains("listening on"), "the stand-in did not start: {line}");
    // Its later lines go on to the test's own output.
    std::thread::spawn(move || {
        let _ = std::io::copy(&mut err, &mut std::io::stderr());
    });
    Standin(child, listen)
}

impl Standin {
    fn origin(&self) -> String {
        format!("http://{}", self.1)
    }

    /// One plain HTTP/1.0 request to the stand-in's own controls; the body
    /// of the answer.
    fn control(&self, method: &str, path: &str, body: &str) -> String {
        let mut c = std::net::TcpStream::connect(&self.1).unwrap();
        write!(
            c,
            "{method} {path} HTTP/1.0\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut out = String::new();
        c.read_to_string(&mut out).unwrap();
        out.split_once("\r\n\r\n").map(|(_, b)| b.to_string()).unwrap_or_default()
    }

    /// What the stand-in offers next (releases.rs's cases).
    fn offer(&self, case: &str, build: u64) {
        self.control("POST", "/standin/release", &format!(r#"{{"case":"{case}","build":{build}}}"#));
    }

    /// The public half of the stand-in's test key.
    fn key(&self) -> String {
        let v: serde_json::Value = serde_json::from_str(&self.control("GET", "/standin/release-key", "")).unwrap();
        v["key"].as_str().unwrap().to_string()
    }
}

#[derive(Default)]
struct Mem(Mutex<HashMap<String, String>>);
impl SecretStore for Mem {
    fn get(&self, k: String) -> Option<String> {
        self.0.lock().unwrap().get(&k).cloned()
    }
    fn set(&self, k: String, v: String) {
        self.0.lock().unwrap().insert(k, v);
    }
    fn delete(&self, k: String) {
        self.0.lock().unwrap().remove(&k);
    }
}

struct Quiet;
impl CoreObserver for Quiet {
    fn folder_changed(&self, _: String) {}
    fn signed_out(&self) {}
    fn wiped(&self) {}
    fn transfers_changed(&self) {}
    fn transfer_progress(&self, _: i64, _: i64, _: i64, _: i64) {}
    fn transfer_notice(&self, _: String) {}
}

/// A signed-in core of `platform` at `build`.
async fn core(s: &Standin, dir: &std::path::Path, platform: &str, build: u32) -> Arc<Hearth> {
    let config = CoreConfig {
        origin: s.origin(),
        data_dir: dir.display().to_string(),
        platform: platform.into(),
        build,
        version: "1.3.0".into(),
        device_name: "Test phone".into(),
    };
    let h = Hearth::new(config, Arc::new(Mem::default()), Arc::new(Quiet)).unwrap();
    let SignInStep::SignedIn { .. } = h.sign_in("demo".into(), "demo".into()).await.unwrap() else { panic!() };
    h
}

/// A fresh updater (its daily memory starts empty) for `h`.
fn updater(s: &Standin, h: &Arc<Hearth>) -> Arc<Updater> {
    Updater::new(h.clone(), s.key(), "com.danvics.hearth".into()).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_newer_signed_build_is_offered_and_its_file_checked() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let h = core(&s, dir.path(), "android", 9).await;

    // Nothing offered yet: no update.
    assert_eq!(updater(&s, &h).check().await, None);

    s.offer("good", 10);
    let u = updater(&s, &h);
    assert_eq!(u.check().await, Some(Update { version: "9.9.9".into(), build: 10, size: 22 }));
    let into = dir.path().join("updates");
    let file = u.download(into.display().to_string()).await.unwrap();
    assert!(file.ends_with("hearth-9.9.9-10.apk"), "{file}");
    assert_eq!(std::fs::read(&file).unwrap(), b"stand-in Android build");

    // Asked again the same day: the last answer stands, Hearth is not asked.
    s.offer("none", 0);
    assert_eq!(u.check().await.map(|u| u.build), Some(10));
}

#[tokio::test(flavor = "multi_thread")]
async fn hearth_unable_to_answer_is_asked_again_at_the_next_check() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let h = core(&s, dir.path(), "ios", 9).await;
    // Hearth restarting (503): no update, and a retry after 15 s.
    s.offer("unavailable", 10);
    let u = updater(&s, &h);
    assert_eq!(u.check().await, None);
    assert_eq!(u.retry_in_ms(), Some(15_000));
    // The next check (the retry, or the app back in front) asks again.
    s.offer("good", 10);
    assert_eq!(u.check().await.map(|u| u.build), Some(10));
    assert_eq!(u.retry_in_ms(), None);
    assert!(u.install_link().await.unwrap().starts_with("itms-services://"));
}

#[tokio::test(flavor = "multi_thread")]
async fn offers_the_core_must_refuse_are_no_update() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let h = core(&s, dir.path(), "android", 9).await;
    for (case, build) in [
        ("bad-signature", 10),
        ("tampered", 10),
        ("wrong-platform", 10),
        ("wrong-package", 10),
        // The same build, and an older one.
        ("good", 9),
        ("good", 8),
    ] {
        s.offer(case, build);
        assert_eq!(updater(&s, &h).check().await, None, "{case} {build}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_is_not_the_signed_one_is_refused_and_removed() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let h = core(&s, dir.path(), "android", 9).await;
    s.offer("bad-hash", 10);
    let u = updater(&s, &h);
    assert!(u.check().await.is_some(), "the manifest itself is signed");
    let into = dir.path().join("updates");
    let err = u.download(into.display().to_string()).await.unwrap_err();
    assert!(err.to_string().contains("SHA-256"), "{err}");
    assert_eq!(std::fs::read_dir(&into).unwrap().count(), 0, "nothing is left to install");
}

#[tokio::test(flavor = "multi_thread")]
async fn ios_gets_an_install_link() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let h = core(&s, dir.path(), "ipados", 9).await;
    s.offer("good", 10);
    let u = updater(&s, &h);
    assert_eq!(u.check().await.map(|u| u.build), Some(10));
    assert!(u.install_link().await.unwrap().starts_with("itms-services://"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_mac_or_a_bad_key_makes_no_updater() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let mac = core(&s, dir.path(), "macos", 9).await;
    assert!(Updater::new(mac, s.key(), "com.danvics.hearth".into()).is_err());
    let dir = tempfile::tempdir().unwrap();
    let phone = core(&s, dir.path(), "android", 9).await;
    assert!(Updater::new(phone, "not a key".into(), "com.danvics.hearth".into()).is_err());
}
