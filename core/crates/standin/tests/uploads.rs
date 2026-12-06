//! An upload through a Hearth restart, end to end against the stand-in
//! binary: Hearth stops in the middle of a chunked upload (as on every
//! deploy) and starts again; the upload goes on from the chunks Hearth
//! kept, never from the start, and ends as one file of the right name and
//! bytes.

use hearth_core::*;
use std::collections::HashMap;
use std::process::{Child, Command};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The stand-in, stopped when dropped.
struct Standin(Child);
impl Drop for Standin {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Starts the stand-in on `listen` keeping its state in `state`; answers
/// it and the address it took.
fn standin(listen: &str, state: &std::path::Path) -> (Standin, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_hearth-standin"))
        .args(["--listen", listen, "--state", &state.display().to_string()])
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut err = std::io::BufReader::new(child.stderr.take().unwrap());
    let mut line = String::new();
    std::io::BufRead::read_line(&mut err, &mut line).unwrap();
    assert!(line.contains("listening on"), "the stand-in did not start: {line}");
    let bound = line.trim().rsplit(' ').next().unwrap().to_string();
    std::thread::spawn(move || {
        let _ = std::io::copy(&mut err, &mut std::io::stderr());
    });
    (Standin(child), bound)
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

/// A stand-in control call.
async fn control(origin: &str, method: &str, path: &str, body: &str) -> String {
    let c = reqwest::Client::new();
    let r = match method {
        "POST" => c.post(format!("{origin}{path}")).body(body.to_string()),
        _ => c.get(format!("{origin}{path}")),
    };
    r.send().await.unwrap().text().await.unwrap()
}

/// Chunks the stand-in (this run of it) was sent.
async fn received(origin: &str) -> u64 {
    let v: serde_json::Value = serde_json::from_str(&control(origin, "GET", "/standin/received", "").await).unwrap();
    v["chunks"].as_u64().unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn an_upload_goes_on_through_a_hearth_restart() {
    let state = tempfile::tempdir().unwrap();
    let (first, listen) = standin("127.0.0.1:0", state.path());
    let origin = format!("http://{listen}");
    let dir = tempfile::tempdir().unwrap();
    let config = CoreConfig {
        origin: origin.clone(),
        data_dir: dir.path().display().to_string(),
        platform: "ios".into(),
        build: 1,
        version: "0.1.0".into(),
        device_name: "Test phone".into(),
    };
    let h = Hearth::new(config, Arc::new(Mem::default()), Arc::new(Quiet)).unwrap();
    let SignInStep::SignedIn { .. } = h.sign_in("demo".into(), "demo".into()).await.unwrap() else { panic!() };

    // A video of five and a half chunks, its chunks answered slowly enough
    // to stop Hearth between them.
    let chunk = 10 << 20;
    let data: Vec<u8> = (0..chunk * 11 / 2).map(|i| (i * 31 % 253) as u8).collect();
    let staging = std::path::PathBuf::from(h.staging_dir().unwrap());
    let file = staging.join("IMG_0412.MOV");
    std::fs::write(&file, &data).unwrap();
    control(&origin, "POST", "/standin/slow", r#"{"chunk_ms": 700}"#).await;
    let id = h.upload(file.display().to_string(), true, "/Documents".into(), "IMG_0412.MOV".into(), false).unwrap();

    // Sending; Hearth stops once it confirmed some chunks and not all.
    let sender = {
        let h = h.clone();
        tokio::spawn(async move { h.run_transfers(60_000, None).await })
    };
    let deadline = Instant::now() + Duration::from_secs(30);
    let confirmed = loop {
        let t = h.transfers().unwrap().into_iter().find(|t| t.id == id).unwrap();
        if t.done > 0 {
            break t.done;
        }
        assert!(Instant::now() < deadline, "no chunk confirmed");
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    assert!(confirmed < data.len() as i64, "stopped in the middle");
    drop(first);
    let run = sender.await.unwrap().unwrap();
    assert_eq!(run.finished, 0);

    // Hearth is back (a deploy takes seconds): the upload goes on.
    let (_second, _) = standin(&listen, state.path());
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        h.retry_transfer(id).unwrap();
        if h.run_transfers(30_000, None).await.unwrap().finished == 1 {
            break;
        }
        assert!(Instant::now() < deadline, "the upload did not finish after the restart");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }

    let chunks = data.len().div_ceil(chunk) as u64;
    let confirmed_chunks = (confirmed as u64).div_ceil(chunk as u64);
    let again = received(&origin).await;
    println!("restart: {confirmed} bytes kept before the stop, {again} of {chunks} chunks sent after it");
    assert!(
        again <= chunks - confirmed_chunks,
        "only what Hearth did not have was sent after the restart: {again} of {chunks} ({confirmed_chunks} kept)"
    );
    h.refresh_folder("/Documents".into()).await.unwrap();
    let rows = h.folder_page("/Documents".into(), FileSort::BY_NAME, 0, 500).unwrap();
    let named: Vec<_> = rows.iter().filter(|e| e.name.starts_with("IMG_0412")).map(|e| e.name.clone()).collect();
    assert_eq!(named, ["IMG_0412.MOV"], "one file, under its own name");
    let opened = h.open_file("/Documents/IMG_0412.MOV".into()).await.unwrap();
    assert!(std::fs::read(&opened.local).unwrap() == data, "the bytes Hearth has are the video's");
}
