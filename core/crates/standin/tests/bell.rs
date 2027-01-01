//! The bell through the core as the apps use it, end to end against the
//! stand-in binary: Hearth's list on the device, deleting one and all,
//! reading, a change made on the web arriving live and at the next read
//! (nothing deleted there stays here), changes made offline sent when
//! Hearth is back without bringing anything back, and what the phone
//! shows of a notification that is gone named for withdrawal.

use hearth_core::*;
use std::collections::HashMap;
use std::process::{Child, Command};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct Standin(Child, String);
impl Drop for Standin {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn standin() -> Standin {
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
    std::thread::spawn(move || {
        let _ = std::io::copy(&mut err, &mut std::io::stderr());
    });
    Standin(child, format!("http://{listen}"))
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

/// How often the bell told the app of a change.
#[derive(Default)]
struct Told(Mutex<usize>);
impl BellObserver for Told {
    fn bell_changed(&self) {
        *self.0.lock().unwrap() += 1;
    }
}

/// demo signed in, the bell read once.
async fn device(origin: &str, dir: &std::path::Path) -> (Arc<Hearth>, Arc<Told>) {
    let config = CoreConfig {
        origin: origin.into(),
        data_dir: dir.display().to_string(),
        platform: "android".into(),
        build: 1,
        version: "0.1.0".into(),
        device_name: "Test phone".into(),
    };
    let h = Hearth::new(config, Arc::new(Mem::default()), Arc::new(Quiet)).unwrap();
    let SignInStep::SignedIn { .. } = h.sign_in("demo".into(), "demo".into()).await.unwrap() else { panic!() };
    // The app in front: the account's live connection opens.
    h.live_front(true);
    let told = Arc::new(Told::default());
    h.bell_observe(told.clone());
    h.bell_refresh().await.unwrap();
    (h, told)
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64
}

/// The device's list: each id and whether it is read.
fn list(h: &Hearth) -> Vec<(i64, bool)> {
    h.bell().unwrap().items.iter().map(|n| (n.id, n.read)).collect()
}

async fn post(origin: &str, path: &str, body: &str) {
    let c = reqwest::Client::new();
    let r = c.post(format!("{origin}{path}")).body(body.to_string()).send().await.unwrap();
    assert!(r.status().is_success(), "{path}: {}", r.status());
}

/// Hearth's own list (the stand-in's): each id and whether it is read.
async fn hearths(origin: &str) -> Vec<(i64, bool)> {
    let text = reqwest::Client::new().get(format!("{origin}/standin/bell")).send().await.unwrap().text().await.unwrap();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    v["items"].as_array().unwrap().iter().map(|n| (n["id"].as_i64().unwrap(), !n["readAt"].is_null())).collect()
}

async fn until(what: &str, f: impl Fn() -> bool) {
    let start = Instant::now();
    while !f() {
        assert!(start.elapsed() < Duration::from_secs(15), "waited too long for {what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn delete_read_and_clear_reach_hearth() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let (h, told) = device(&s.1, dir.path()).await;
    let page = h.bell().unwrap();
    assert_eq!(page.unread, 3);
    assert_eq!(page.items[0].subject, "Ben Okafor shared Budget 2026.xlsx with you");
    assert_eq!(list(&h), [(3, false), (2, false), (1, false)]);
    // One deleted, one read: at once here, on Hearth after the send.
    let before = *told.0.lock().unwrap();
    h.bell_delete(2).unwrap();
    h.bell_mark_read(Some(3)).unwrap();
    assert_eq!(list(&h), [(3, true), (1, false)]);
    assert_eq!(h.bell().unwrap().unread, 1);
    assert_eq!(*told.0.lock().unwrap(), before + 2);
    h.bell_refresh().await.unwrap();
    assert_eq!(h.bell_waiting().unwrap(), 0);
    assert_eq!(hearths(&s.1).await, [(3, true), (1, false)]);
    assert_eq!(list(&h), [(3, true), (1, false)]);
    // Clear all: none left, here and there.
    h.bell_clear().unwrap();
    assert_eq!(h.bell().unwrap(), NotificationsPage { items: vec![], unread: 0 });
    h.bell_refresh().await.unwrap();
    assert!(hearths(&s.1).await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_web_deleted_is_gone_at_the_next_read() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let (h, _) = device(&s.1, dir.path()).await;
    // The phone shows all three (delivered a minute ago).
    let shown: Vec<ShownNotification> = [3, 2, 1].map(|id| ShownNotification { id, at_ms: now() - 60_000 }).into();
    assert!(h.bell_withdrawn(shown.clone()).unwrap().is_empty());
    // On the web: one deleted, one read. The app was closed meanwhile.
    post(&s.1, "/standin/bell/web", r#"{"delete":2}"#).await;
    post(&s.1, "/standin/bell/web", r#"{"read":1}"#).await;
    assert_eq!(list(&h), [(3, false), (2, false), (1, false)]);
    // The next open (or Hearth's silent push) reads the list: Hearth's.
    h.bell_refresh().await.unwrap();
    assert_eq!(list(&h), [(3, false), (1, true)]);
    assert_eq!(h.bell().unwrap().unread, 1);
    // And what the phone showed of the two comes off it; 3 stays.
    assert_eq!(h.bell_withdrawn(shown).unwrap(), [2, 1]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_on_the_web_arrives_live() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let (h, _) = device(&s.1, dir.path()).await;
    let runner = h.clone();
    let run = tokio::spawn(async move { runner.bell_run().await });
    // The run's stream is open once its first read is done.
    tokio::time::sleep(Duration::from_millis(500)).await;
    let asked = Instant::now();
    post(&s.1, "/standin/bell/web", r#"{"delete":2}"#).await;
    until("the web's delete", || list(&h) == [(3, false), (1, false)]).await;
    // Within a few seconds, as asked for.
    assert!(asked.elapsed() < Duration::from_secs(3), "{:?}", asked.elapsed());
    post(&s.1, "/standin/bell/web", r#"{"read":0}"#).await;
    until("the web's read all", || h.bell().unwrap().unread == 0).await;
    post(&s.1, "/standin/bell/web", r#"{"add":"Ada shared Plans with you"}"#).await;
    until("a new notification", || list(&h) == [(4, false), (3, true), (1, true)]).await;
    // A change made here is sent by the run, with no refresh asked.
    h.bell_delete(4).unwrap();
    until("the delete sent", || h.bell_waiting().unwrap() == 0).await;
    assert_eq!(hearths(&s.1).await, [(3, true), (1, true)]);
    h.bell_stop();
    tokio::time::timeout(Duration::from_secs(5), run).await.expect("the run ended").unwrap().unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn offline_changes_wait_and_nothing_comes_back() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let (h, _) = device(&s.1, dir.path()).await;
    post(&s.1, "/standin/network", r#"{"up":false}"#).await;
    h.bell_delete(3).unwrap();
    h.bell_mark_read(Some(2)).unwrap();
    assert!(matches!(h.bell_refresh().await, Err(CoreError::Offline)));
    assert_eq!(h.bell_waiting().unwrap(), 2);
    // Offline the list is the device's, as the person left it.
    assert_eq!(list(&h), [(2, true), (1, false)]);
    // Meanwhile, on the web: 1 is deleted and a new one arrives.
    post(&s.1, "/standin/bell/web", r#"{"delete":1}"#).await;
    post(&s.1, "/standin/bell/web", r#"{"add":"Ada shared Plans with you"}"#).await;
    // Back online: the phone's changes go first, then Hearth's list.
    post(&s.1, "/standin/network", r#"{"up":true}"#).await;
    h.bell_refresh().await.unwrap();
    assert_eq!(h.bell_waiting().unwrap(), 0);
    assert_eq!(hearths(&s.1).await, [(4, false), (2, true)]);
    assert_eq!(list(&h), [(4, false), (2, true)]);
    assert_eq!(h.bell().unwrap().unread, 1);
    // Signed in again on a clean device: the same list, nothing revived.
    let other = tempfile::tempdir().unwrap();
    let (again, _) = device(&s.1, other.path()).await;
    assert_eq!(list(&again), [(4, false), (2, true)]);
}
