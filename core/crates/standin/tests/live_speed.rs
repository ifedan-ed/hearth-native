//! Not part of the suite (ignored): a 200 MB upload and its download
//! through the core's own sender against a real Hearth, MB/s of each
//! printed. HN_LIVE_ORIGIN, HN_LIVE_USER and HN_LIVE_PASSWORD name it and
//! a temporary account; the file is made here and removed.
//!
//!   cargo test -p hearth-core-standin --test live_speed -- --ignored --nocapture

use hearth_core::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;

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

#[tokio::test(flavor = "multi_thread")]
#[ignore = "against a real Hearth: HN_LIVE_ORIGIN, HN_LIVE_USER, HN_LIVE_PASSWORD"]
async fn two_hundred_megabytes_up_and_down() {
    let var = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("{k} is not set"));
    let dir = tempfile::tempdir().unwrap();
    let config = CoreConfig {
        origin: var("HN_LIVE_ORIGIN"),
        data_dir: dir.path().display().to_string(),
        platform: "android".into(),
        build: 16,
        version: "1.6.0".into(),
        device_name: "Speed test".into(),
    };
    let h = Hearth::new(config, Arc::new(Mem::default()), Arc::new(Quiet)).unwrap();
    let SignInStep::SignedIn { .. } = h.sign_in(var("HN_LIVE_USER"), var("HN_LIVE_PASSWORD")).await.unwrap() else {
        panic!("not signed in")
    };
    let size = 200_000_000usize;
    // Bytes that do not compress, as a video's.
    let mut x = 0x9e37_79b9_7f4a_7c15u64;
    let data: Vec<u8> = (0..size)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x as u8
        })
        .collect();
    let file = std::path::PathBuf::from(h.staging_dir().unwrap()).join("speed.bin");
    std::fs::write(&file, &data).unwrap();
    let name = "Native speed test.bin";
    let id = h.upload(file.display().to_string(), true, "/".into(), name.into(), false).unwrap();
    let t0 = Instant::now();
    while h.run_transfers(600_000, Some(vec![id])).await.unwrap().finished == 0 {}
    let up = size as f64 / 1e6 / t0.elapsed().as_secs_f64();
    h.refresh_folder("/".into()).await.unwrap();
    let t1 = Instant::now();
    let opened = h.open_file(format!("/{name}")).await.unwrap();
    let down = size as f64 / 1e6 / t1.elapsed().as_secs_f64();
    assert!(std::fs::read(&opened.local).unwrap() == data, "the bytes came back whole");
    h.delete(format!("/{name}")).await.unwrap();
    println!("live 200 MB: upload {up:.1} MB/s, download {down:.1} MB/s");
}
