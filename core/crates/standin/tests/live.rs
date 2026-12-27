//! The account's one live connection through the core as the apps use it,
//! end to end against the stand-in binary: one stream for the bell, Tasks,
//! the Copilot's watch and an open note together; a folder made through
//! the API from another session appearing in a folder on screen with no
//! refresh asked; what changed while the app was behind read at its
//! return; the stream opened again after the network went; and another
//! account signed in after a sign-out getting a connection of its own.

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

/// The folders the core said changed.
#[derive(Default)]
struct Seen(Mutex<Vec<String>>);
impl CoreObserver for Seen {
    fn folder_changed(&self, p: String) {
        self.0.lock().unwrap().push(p);
    }
    fn signed_out(&self) {}
    fn wiped(&self) {}
    fn transfers_changed(&self) {}
    fn transfer_progress(&self, _: i64, _: i64, _: i64, _: i64) {}
    fn transfer_notice(&self, _: String) {}
}

/// How often contacts' and calendars' changes were told.
#[derive(Default)]
struct Pim(Mutex<usize>);
impl LiveObserver for Pim {
    fn pim_changed(&self) {
        *self.0.lock().unwrap() += 1;
    }
}

/// A core over the stand-in, signed in as nobody yet.
fn core(origin: &str, dir: &std::path::Path, seen: Arc<Seen>) -> Arc<Hearth> {
    let config = CoreConfig {
        origin: origin.into(),
        data_dir: dir.display().to_string(),
        platform: "ios".into(),
        build: 1,
        version: "0.1.0".into(),
        device_name: "Test phone".into(),
    };
    Hearth::new(config, Arc::new(Mem::default()), seen).unwrap()
}

async fn demo(h: &Hearth) {
    let SignInStep::SignedIn { .. } = h.sign_in("demo".into(), "demo".into()).await.unwrap() else { panic!() };
}

/// Another account: twofa, with its second factor.
async fn twofa(h: &Hearth) {
    let SignInStep::SecondFactor { .. } = h.sign_in("twofa".into(), "twofa".into()).await.unwrap() else { panic!() };
    let SignInStep::SignedIn { .. } = h.second_factor(CodeMethod::Totp, "123456".into()).await.unwrap() else {
        panic!()
    };
}

/// A call to Hearth as the web (the stand-in's web session), as another
/// device or tab would make it.
async fn web(origin: &str, method: reqwest::Method, path: &str, body: &str) -> String {
    let r = reqwest::Client::new()
        .request(method, format!("{origin}{path}"))
        .header("Authorization", "Bearer s-demo")
        .header("Content-Type", "application/json")
        .body(body.to_string())
        .send()
        .await
        .unwrap();
    assert!(r.status().is_success(), "{path}: {}", r.status());
    r.text().await.unwrap()
}

/// How many event streams the stand-in was asked for.
async fn streams(origin: &str) -> u64 {
    let text = web(origin, reqwest::Method::GET, "/standin/asked?call=GET%20/api/v1/events", "").await;
    serde_json::from_str::<serde_json::Value>(&text).unwrap()["count"].as_u64().unwrap()
}

async fn until(what: &str, f: impl AsyncFn() -> bool) {
    let start = Instant::now();
    while !f().await {
        assert!(start.elapsed() < Duration::from_secs(15), "waited too long for {what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// The names in a cached folder.
fn names(h: &Hearth, path: &str) -> Vec<String> {
    h.folder_page(path.into(), FileSort::BY_NAME, 0, 500).unwrap().into_iter().map(|e| e.name).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn every_part_hears_one_stream() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let h = core(&s.1, dir.path(), Arc::new(Seen::default()));
    demo(&h).await;
    h.live_front(true);
    until("the stream open", async || h.live_open()).await;
    // The bell, Tasks, the Copilot's watch and an open note, all at once.
    let (b, t) = (h.clone(), h.clone());
    let bell = tokio::spawn(async move { b.bell_run().await });
    let tasks = tokio::spawn(async move { t.tasks_run().await });
    let watch = h.clone().copilot().unwrap().watch().unwrap();
    let watching = tokio::spawn(async move { watch.changed().await });
    h.notes_refresh().await.unwrap();
    let page = h.notes_list(NoteScopeArg::All, 1, 0, 0, 0).unwrap().remove(0).id;
    let note = h.clone().notes_open(page).unwrap();
    let n = note.clone();
    let editing = tokio::spawn(async move { n.run().await });
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(streams(&s.1).await, 1, "one stream for every part");
    assert_eq!(h.live_opened(), 1);
    h.bell_stop();
    h.tasks_stop();
    note.close();
    for r in [bell, tasks] {
        tokio::time::timeout(Duration::from_secs(5), r).await.expect("the run ended").unwrap().unwrap();
    }
    tokio::time::timeout(Duration::from_secs(5), editing).await.expect("the note's run ended").unwrap().unwrap();
    watching.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_folder_made_elsewhere_shows_in_the_folder_on_screen() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let seen = Arc::new(Seen::default());
    let h = core(&s.1, dir.path(), seen.clone());
    demo(&h).await;
    let pim = Arc::new(Pim::default());
    h.live_observe(pim.clone());
    h.refresh_folder("/".into()).await.unwrap();
    // My files on screen, the app in front.
    h.files_watch("app".into(), vec!["/".into()]);
    h.live_front(true);
    until("the stream open", async || h.live_open()).await;
    seen.0.lock().unwrap().clear();
    // Another session makes a folder: it is in the cache, and the app
    // told, with no refresh asked.
    let asked = Instant::now();
    web(&s.1, reqwest::Method::POST, "/api/v1/files/folder", r#"{"path":"/Made elsewhere"}"#).await;
    until("the folder in the cache", async || names(&h, "/").contains(&"Made elsewhere".to_string())).await;
    assert!(asked.elapsed() < Duration::from_secs(3), "{:?}", asked.elapsed());
    assert!(seen.0.lock().unwrap().contains(&"/".to_string()), "the app was not told: {:?}", seen.0.lock().unwrap());

    // Behind, nothing is open; a folder made meanwhile is there at the
    // return to the front.
    h.live_front(false);
    until("the stream closed", async || !h.live_open()).await;
    web(&s.1, reqwest::Method::POST, "/api/v1/files/folder", r#"{"path":"/Made while behind"}"#).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!names(&h, "/").contains(&"Made while behind".to_string()), "read while behind");
    h.live_front(true);
    until("the folder read at the return", async || names(&h, "/").contains(&"Made while behind".to_string())).await;

    // A folder not on screen any more is not read.
    h.files_watch("app".into(), vec![]);
    web(&s.1, reqwest::Method::POST, "/api/v1/files/folder", r#"{"path":"/Not shown"}"#).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(!names(&h, "/").contains(&"Not shown".to_string()), "a folder off screen was read");
    // Contacts and calendars: the openings so far were told too (once the
    // connection has been quiet for a moment, so on a busy machine later).
    until("contacts and calendars told", async || *pim.0.lock().unwrap() >= 1).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_stream_opens_again_after_the_network_goes() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let h = core(&s.1, dir.path(), Arc::new(Seen::default()));
    demo(&h).await;
    h.refresh_folder("/".into()).await.unwrap();
    h.files_watch("app".into(), vec!["/".into()]);
    h.live_front(true);
    until("the stream open", async || h.live_open()).await;
    // The network goes: the stand-in ends the stream and answers nothing.
    web(&s.1, reqwest::Method::POST, "/standin/network", r#"{"up":false}"#).await;
    until("the stream closed", async || !h.live_open()).await;
    web(&s.1, reqwest::Method::POST, "/standin/network", r#"{"up":true}"#).await;
    h.live_network_back();
    until("the stream open again", async || h.live_open()).await;
    assert_eq!(h.live_opened(), 2);
    // And it carries changes again.
    web(&s.1, reqwest::Method::POST, "/api/v1/files/folder", r#"{"path":"/After the drop"}"#).await;
    until("the folder after the drop", async || names(&h, "/").contains(&"After the drop".to_string())).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn another_account_gets_its_own_connection() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let h = core(&s.1, dir.path(), Arc::new(Seen::default()));
    h.live_front(true);
    assert!(!h.live_open(), "signed out, nothing opens");
    demo(&h).await;
    until("demo's stream open", async || h.live_open()).await;
    h.sign_out().await;
    assert!(!h.live_open(), "the account's stream outlived it");
    assert_eq!(h.live_opened(), 0, "no connection without an account");
    twofa(&h).await;
    until("twofa's stream open", async || h.live_open()).await;
    assert_eq!(h.live_opened(), 1, "a connection of its own");
    assert_eq!(streams(&s.1).await, 2, "one stream per account, one at a time");
    // twofa's folder on screen follows the tree as demo's did.
    h.refresh_folder("/".into()).await.unwrap();
    h.files_watch("app".into(), vec!["/".into()]);
    web(&s.1, reqwest::Method::POST, "/api/v1/files/folder", r#"{"path":"/For twofa"}"#).await;
    until("the folder for twofa", async || names(&h, "/").contains(&"For twofa".to_string())).await;
}
