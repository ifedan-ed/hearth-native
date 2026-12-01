//! The machine against a fake Hearth that keeps what it is sent: one-PUT
//! and chunked uploads, conflicts and their settling, downloads resumed,
//! the platform's steps, and a Hearth that is not there.

use super::*;
use hearth_core_api::AppId;
use std::collections::HashMap;
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate, matchers::any};

/// What the fake Hearth holds: files by path (bytes, etag) and chunked
/// uploads' chunks.
#[derive(Default)]
struct Hearth {
    files: HashMap<String, (Vec<u8>, String)>,
    uploads: HashMap<String, (String, HashMap<i64, Vec<u8>>)>,
    n: u64,
}

#[derive(Clone, Default)]
struct Fake(Arc<Mutex<Hearth>>);

fn item(path: &str, size: usize, etag: &str) -> serde_json::Value {
    serde_json::json!({"id": 9, "path": path, "name": path.rsplit('/').next().unwrap(), "isDir": false, "size": size,
        "mtime": "2026-11-28T10:00:00Z", "etag": etag, "mime": "application/octet-stream", "permissions": 31,
        "favourite": false, "tags": [], "comments": 0, "preview": false})
}

fn problem(status: u16, code: &str) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_json(serde_json::json!({"status": status, "code": code, "message": code}))
}

impl Respond for Fake {
    fn respond(&self, r: &Request) -> ResponseTemplate {
        let mut h = self.0.lock().unwrap();
        let q: HashMap<String, String> = r.url.query_pairs().into_owned().collect();
        let if_match = r.headers.get("If-Match").map(|v| v.to_str().unwrap().trim_matches('"').to_string());
        let path = r.url.path().trim_start_matches("/api/v1");
        let parts: Vec<&str> = path.split('/').collect();
        match (r.method.as_str(), path) {
            ("GET", "/files/content") => {
                let Some((bytes, etag)) = h.files.get(&q["path"]) else { return problem(404, "not_found") };
                let from = r
                    .headers
                    .get("Range")
                    .and_then(|v| v.to_str().ok()?.strip_prefix("bytes=")?.trim_end_matches('-').parse::<usize>().ok());
                let t = match from {
                    Some(f) => ResponseTemplate::new(206).set_body_bytes(bytes[f..].to_vec()),
                    None => ResponseTemplate::new(200).set_body_bytes(bytes.clone()),
                };
                t.insert_header("ETag", format!("\"{etag}\""))
            }
            ("PUT", "/files/content") => {
                let p = q["path"].clone();
                let overwrite = q.get("overwrite").is_none_or(|v| v == "true");
                if let Some(want) = if_match {
                    if h.files.get(&p).map(|f| f.1.clone()) != Some(want) {
                        return problem(412, "changed");
                    }
                } else if !overwrite && h.files.contains_key(&p) {
                    return problem(409, "exists");
                }
                h.n += 1;
                let etag = format!("e{}", h.n);
                h.files.insert(p.clone(), (r.body.clone(), etag.clone()));
                ResponseTemplate::new(200).set_body_json(item(&p, r.body.len(), &etag))
            }
            ("POST", "/files/uploads") => {
                let b: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
                let id = b["id"].as_str().unwrap().to_string();
                h.uploads.insert(id.clone(), (b["path"].as_str().unwrap().into(), HashMap::new()));
                ResponseTemplate::new(201).set_body_json(
                    serde_json::json!({"id": id, "path": b["path"], "size": b["size"], "chunks": [], "created": ""}),
                )
            }
            ("PUT", _) if parts.len() == 4 && parts[1] == "files" && parts[2] == "uploads" => problem(404, "x"),
            ("PUT", _) if parts.len() == 5 && parts[2] == "uploads" => {
                let n: i64 = parts[4].parse().unwrap();
                let Some(up) = h.uploads.get_mut(parts[3]) else { return problem(404, "not_found") };
                up.1.insert(n, r.body.clone());
                ResponseTemplate::new(204)
            }
            ("POST", _) if parts.len() == 5 && parts[4] == "finish" => {
                let b: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
                let Some((own, chunks)) = h.uploads.get(parts[3]) else { return problem(404, "not_found") };
                let dest = b["path"].as_str().map(String::from).unwrap_or(own.clone());
                if let Some(want) = if_match
                    && h.files.get(&dest).map(|f| f.1.clone()) != Some(want)
                {
                    return problem(412, "changed");
                }
                let mut keys: Vec<_> = chunks.keys().copied().collect();
                keys.sort();
                let bytes: Vec<u8> = keys.iter().flat_map(|k| chunks[k].clone()).collect();
                h.uploads.remove(parts[3]);
                h.n += 1;
                let etag = format!("e{}", h.n);
                h.files.insert(dest.clone(), (bytes.clone(), etag.clone()));
                ResponseTemplate::new(200).set_body_json(item(&dest, bytes.len(), &etag))
            }
            _ => problem(404, "not_found"),
        }
    }
}

async fn setup() -> (MockServer, Fake, Client, Transfers, tempfile::TempDir) {
    let s = MockServer::start().await;
    let fake = Fake::default();
    Mock::given(any()).respond_with(fake.clone()).mount(&s).await;
    let api = Client::new(&s.uri(), &AppId { platform: "android".into(), build: 1 }).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let t = Transfers::new(Arc::new(Store::in_memory().unwrap()), dir.path().into(), "Ada's phone".into());
    (s, fake, api, t, dir)
}

fn bytes(n: usize) -> Vec<u8> {
    (0..n).map(|i| (i * 7 % 251) as u8).collect()
}

fn none(_: i64, _: i64, _: i64) {}

#[tokio::test]
async fn a_small_upload_is_one_put_and_a_new_name_never_replaces() {
    let (_s, fake, api, t, dir) = setup().await;
    let f = dir.path().join("a.txt");
    std::fs::write(&f, b"hello").unwrap();
    let id = t.upload(&f, true, "/a.txt", "", false).unwrap();
    let r = t.run(&api, Duration::from_secs(10), None, &none).await.unwrap();
    assert_eq!(r.finished.len(), 1);
    assert_eq!(r.finished[0].item.as_ref().unwrap().etag, "e1");
    assert!(!f.exists(), "a handed-over file goes when done");
    assert_eq!(t.store.transfer(id).unwrap().unwrap().state, TransferState::Done);

    // The same name again, as a new file: a conflict, then kept beside it.
    let g = dir.path().join("b.txt");
    std::fs::write(&g, b"other").unwrap();
    let id = t.upload(&g, false, "/a.txt", "", false).unwrap();
    t.run(&api, Duration::from_secs(10), None, &none).await.unwrap();
    let row = t.store.transfer(id).unwrap().unwrap();
    assert_eq!((row.state, row.error.as_str()), (TransferState::Conflict, "exists"));
    t.resolve(id, Resolution::KeepBoth).unwrap();
    t.run(&api, Duration::from_secs(10), None, &none).await.unwrap();
    let h = fake.0.lock().unwrap();
    assert_eq!(h.files["/a.txt"].0, b"hello");
    let copy = h.files.keys().find(|k| k.starts_with("/a (conflict Ada's phone, ")).expect("a conflict copy");
    assert!(copy.ends_with(").txt"));
    assert!(g.exists(), "a file not handed over stays");
}

#[tokio::test]
async fn an_edit_of_an_old_version_is_a_conflict_until_replaced() {
    let (_s, fake, api, t, dir) = setup().await;
    fake.0.lock().unwrap().files.insert("/doc.txt".into(), (b"v2".to_vec(), "e-v2".into()));
    let f = dir.path().join("doc.txt");
    std::fs::write(&f, b"edited v1").unwrap();
    let id = t.upload(&f, false, "/doc.txt", "e-v1", false).unwrap();
    t.run(&api, Duration::from_secs(10), None, &none).await.unwrap();
    assert_eq!(t.store.transfer(id).unwrap().unwrap().state, TransferState::Conflict);
    assert_eq!(fake.0.lock().unwrap().files["/doc.txt"].0, b"v2", "never overwritten");
    t.resolve(id, Resolution::Replace).unwrap();
    let r = t.run(&api, Duration::from_secs(10), None, &none).await.unwrap();
    assert_eq!(r.finished.len(), 1);
    assert_eq!(fake.0.lock().unwrap().files["/doc.txt"].0, b"edited v1");
}

#[tokio::test]
async fn a_large_upload_goes_in_chunks_and_a_stop_loses_nothing() {
    let (_s, fake, api, t, dir) = setup().await;
    let data = bytes(2 * CHUNK as usize + 12_345);
    let f = dir.path().join("big.bin");
    std::fs::write(&f, &data).unwrap();
    let id = t.upload(&f, false, "/big.bin", "", false).unwrap();
    // A budget of nothing: one step per run, as if the app were stopped
    // after each.
    let mut runs = 0;
    loop {
        runs += 1;
        let r = t.run(&api, Duration::ZERO, None, &none).await.unwrap();
        if !r.finished.is_empty() {
            break;
        }
        assert!(runs < 10);
    }
    assert_eq!(runs, 5, "start, three chunks, finish");
    assert_eq!(fake.0.lock().unwrap().files["/big.bin"].0, data);
    assert_eq!(t.store.transfer(id).unwrap().unwrap().done_bytes, data.len() as i64);
}

#[tokio::test]
async fn downloads_resume_where_they_stopped() {
    let (_s, fake, api, t, dir) = setup().await;
    let data = bytes(3 << 20);
    fake.0.lock().unwrap().files.insert("/v.bin".into(), (data.clone(), "ev".into()));
    let dest = dir.path().join("copies").join("v.bin");
    std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
    // A first attempt left a million bytes.
    std::fs::write(part_file(&dest), &data[..1 << 20]).unwrap();
    t.download("/v.bin", &dest, data.len() as i64, "ev", "keep").unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let s2 = seen.clone();
    let r = t.run(&api, Duration::from_secs(10), None, &move |_, d, _| s2.lock().unwrap().push(d)).await.unwrap();
    assert_eq!(r.finished.len(), 1);
    assert_eq!(std::fs::read(&dest).unwrap(), data);
    assert_eq!(r.finished[0].transfer.etag, "ev");
    assert!(seen.lock().unwrap().iter().all(|d| *d >= 1 << 20), "progress counts what was there");
}

#[tokio::test]
async fn the_platform_sends_the_same_steps() {
    let (_s, fake, api, t, dir) = setup().await;
    let data = bytes(CHUNK as usize + 10);
    let f = dir.path().join("p.bin");
    std::fs::write(&f, &data).unwrap();
    t.upload(&f, true, "/p.bin", "", false).unwrap();
    let mut finished = None;
    for _ in 0..6 {
        let steps = t.next_steps(&api, 4).unwrap();
        assert!(t.next_steps(&api, 4).unwrap().is_empty(), "a step out holds its transfer");
        let Some(s) = steps.into_iter().next() else { break };
        // What a background URLSession does: send the file, hand back.
        let answer = api
            .send_file(
                &s.request,
                s.body_file.as_ref().unwrap(),
                0,
                std::fs::metadata(s.body_file.as_ref().unwrap()).unwrap().len(),
            )
            .await
            .unwrap();
        if let Some(fin) = t.step_done(&s.step, &answer).unwrap() {
            finished = Some(fin);
        }
        assert!(t.step_done(&s.step, &answer).unwrap().is_none(), "an answer applies once");
    }
    assert!(finished.is_some());
    assert_eq!(fake.0.lock().unwrap().files["/p.bin"].0, data);
    assert!(!f.exists());
    assert_eq!(std::fs::read_dir(dir.path().join("steps")).unwrap().count(), 0, "step files are cleaned");
}

#[tokio::test]
async fn no_hearth_means_wait_and_try_again() {
    let dir = tempfile::tempdir().unwrap();
    let api = Client::new("http://127.0.0.1:9", &AppId { platform: "ios".into(), build: 1 }).unwrap();
    let t = Transfers::new(Arc::new(Store::in_memory().unwrap()), dir.path().into(), "d".into());
    let f = dir.path().join("a");
    std::fs::write(&f, b"x").unwrap();
    let id = t.upload(&f, false, "/a", "", false).unwrap();
    let r = t.run(&api, Duration::from_secs(5), None, &none).await.unwrap();
    assert!(r.offline);
    let row = t.store.transfer(id).unwrap().unwrap();
    assert_eq!((row.state, row.tries), (TransferState::Queued, 1));
    assert!(row.not_before_ms > now_ms());
    assert!(t.store.due_transfers(10, false).unwrap().is_empty(), "not before its wait");
    t.wake().unwrap();
    assert_eq!(t.store.due_transfers(10, false).unwrap().len(), 1);
}
