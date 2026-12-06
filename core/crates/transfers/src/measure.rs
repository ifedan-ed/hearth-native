//! Not part of the suite (ignored): the core's own sender against a real
//! Hearth, once per bulk transport: a file up (chunks, CHUNKS_AT_ONCE at
//! a time) and down again (ranges, RANGES_AT_ONCE at a time), MB/s of each
//! printed, the bytes compared, the file removed. For a measuring rig
//! (Hearth behind Caddy on a shaped line) whose certificate is its own.
//!
//!   HN_BENCH_ORIGIN   Hearth's address (https://host:port)
//!   HN_BENCH_USER     a test account's name, HN_BENCH_PASSWORD its password
//!   HN_BENCH_CA       a PEM file of the rig's root certificate (optional)
//!   HN_BENCH_MB       the file's size in MB (default 300)
//!   HN_BENCH_TRANSPORTS  of h1, h2-default, h2-big (default all three)
//!
//!   cargo test -p hearth-core-transfers --release -- --ignored --nocapture measure_against_a_real_hearth

use super::*;
use hearth_core_api::{AppId, BulkTransport};

#[tokio::test(flavor = "multi_thread")]
#[ignore = "against a real Hearth: HN_BENCH_ORIGIN, HN_BENCH_USER, HN_BENCH_PASSWORD"]
async fn measure_against_a_real_hearth() {
    let var = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("{k} is not set"));
    let origin = var("HN_BENCH_ORIGIN");
    let ca = std::env::var("HN_BENCH_CA").ok().map(|p| std::fs::read(&p).unwrap_or_else(|e| panic!("{p}: {e}")));
    let mb: usize = std::env::var("HN_BENCH_MB").map(|v| v.parse().expect("HN_BENCH_MB: a number")).unwrap_or(300);
    let wanted = std::env::var("HN_BENCH_TRANSPORTS").unwrap_or_else(|_| "h1 h2-default h2-big".into());
    let size = mb * 1_000_000;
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
    for name in wanted.split_whitespace() {
        let bulk = match name {
            "h1" => BulkTransport::Http1,
            // reqwest's (hyper's) defaults: the core before.
            "h2-default" => BulkTransport::Http2 { stream_window: 2 << 20, connection_window: 5 << 20 },
            "h2-big" => BulkTransport::Http2 { stream_window: 16 << 20, connection_window: 32 << 20 },
            other => panic!("HN_BENCH_TRANSPORTS: {other} is not h1, h2-default or h2-big"),
        };
        let app = AppId { platform: "android".into(), build: 16 };
        let api = Client::for_measurement(&origin, &app, bulk, ca.as_deref()).unwrap();
        let login = types::SigninInputBody { login: var("HN_BENCH_USER"), password: var("HN_BENCH_PASSWORD") };
        let boot = api.signin(&login).await.unwrap();
        api.set_token(Some(boot.token.filter(|t| !t.is_empty()).expect("an app session (no second factor)")));

        let dir = tempfile::tempdir().unwrap();
        let t = Transfers::new(Arc::new(Store::in_memory().unwrap()), dir.path().into());
        let src = dir.path().join("up.bin");
        std::fs::write(&src, &data).unwrap();
        let remote = format!("/Transfer measure {name}.bin");
        let id = t.upload(&src, true, &remote, "", true).unwrap();
        let t0 = Instant::now();
        let item = loop {
            let r = t.run(&api, Duration::from_secs(600), Some(&[id]), &|_: &Moving| {}).await.unwrap();
            if let Some(f) = r.finished.into_iter().next() {
                break f.item.expect("the uploaded file");
            }
            let row = t.store.transfer(id).unwrap().unwrap();
            assert_eq!(row.state, TransferState::Queued, "the upload stopped: {}", row.error);
            // Waiting to be tried again (Hearth busy): its time comes.
            tokio::time::sleep(Duration::from_millis(500)).await;
        };
        let up = size as f64 / 1e6 / t0.elapsed().as_secs_f64();

        let dest = dir.path().join("down.bin");
        let id = t.download(&remote, &dest, item.size, &item.etag, "open").unwrap();
        let t1 = Instant::now();
        loop {
            let r = t.run(&api, Duration::from_secs(600), Some(&[id]), &|_: &Moving| {}).await.unwrap();
            if !r.finished.is_empty() {
                break;
            }
            let row = t.store.transfer(id).unwrap().unwrap();
            assert_eq!(row.state, TransferState::Queued, "the download stopped: {}", row.error);
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        let down = size as f64 / 1e6 / t1.elapsed().as_secs_f64();
        assert!(std::fs::read(&dest).unwrap() == data, "the bytes came back whole");
        api.files_delete(Some(remote.as_str())).await.unwrap();
        println!("{mb} MB, {name}: upload {up:.1} MB/s, download {down:.1} MB/s");
    }
}
