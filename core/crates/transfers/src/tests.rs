//! The machine against a fake Hearth that keeps what it is sent: one-PUT
//! and chunked uploads (several chunks at once, progress as bytes move,
//! going on with the chunks Hearth has after a stop), conflicts and their
//! settling, downloads resumed, large downloads as ranges at once (only
//! the missing ones after a stop, from the start when the file changed,
//! one stream from a Hearth without ranges), the platform's steps, and a
//! Hearth that is not there.

use super::*;
use hearth_core_api::AppId;
use std::collections::{HashMap, HashSet};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate, matchers::any};

/// A chunked upload under way: destination, size, chunks.
type Upload = (String, i64, HashMap<i64, Vec<u8>>);

/// What the fake Hearth holds: files by path (bytes, etag) and chunked
/// uploads' chunks; what it was sent; and the faults a test asks for.
#[derive(Default)]
struct Hearth {
    files: HashMap<String, (Vec<u8>, String)>,
    uploads: HashMap<String, Upload>,
    n: u64,
    /// Chunked uploads started.
    starts: usize,
    /// Chunks received (each PUT, sent again or not).
    chunk_puts: Vec<i64>,
    /// When each chunk arrived.
    chunk_times: Vec<std::time::Instant>,
    /// Chunks kept but answered 502 once (an answer lost on the way back).
    lose_answer: HashSet<i64>,
    /// A chunk dropped once after it was kept (cut short on Hearth's disk).
    drop_once: Option<i64>,
    /// Time each chunk's answer waits.
    chunk_delay: Duration,
    /// The start of each ranged GET (`bytes=FROM-TO`), in arrival order.
    range_gets: Vec<usize>,
    /// When each ranged GET arrived.
    range_times: Vec<std::time::Instant>,
    /// Time each ranged GET's answer waits.
    range_delay: Duration,
    /// Ranges from this byte on are never answered (a process killed
    /// while they are under way).
    hold_from: Option<usize>,
    /// A range (by its start) answered 502 once.
    fail_range_once: Option<usize>,
    /// The file replaced after the first ranged GET (bytes, etag).
    change_after_first: Option<(Vec<u8>, String)>,
    /// Ranges answered with the whole file (200), as a server without them.
    no_ranges: bool,
    /// Time a whole file's PUT waits for its answer.
    put_delay: Duration,
    /// The connection fails (502) at the next whole file's PUT.
    fail_put: bool,
    /// The next whole file's PUT is kept but its answer lost (502).
    lose_put: bool,
    /// The next chunked upload's finish is kept but its answer lost (502).
    lose_finish: bool,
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
                let p = q["path"].clone();
                let Some((bytes, etag)) = h.files.get(&p).cloned() else { return problem(404, "not_found") };
                let asked = r.headers.get("Range").and_then(|v| {
                    let (a, b) = v.to_str().ok()?.strip_prefix("bytes=")?.split_once('-')?;
                    let from: usize = a.parse().ok()?;
                    let to: usize = if b.is_empty() { bytes.len() - 1 } else { b.parse().ok()? };
                    // A range with its end is one of a ranged download's; an
                    // open one, a single stream resumed.
                    Some((from, to.min(bytes.len() - 1), !b.is_empty()))
                });
                let t = match asked {
                    _ if h.no_ranges => ResponseTemplate::new(200).set_body_bytes(bytes.clone()),
                    Some((from, to, ranged)) => {
                        if ranged {
                            h.range_gets.push(from);
                            h.range_times.push(std::time::Instant::now());
                            if let Some(new) = h.change_after_first.take() {
                                h.files.insert(p.clone(), new);
                            }
                        }
                        if h.fail_range_once == Some(from) {
                            h.fail_range_once = None;
                            return problem(502, "bad_gateway");
                        }
                        ResponseTemplate::new(206)
                            .set_body_bytes(bytes[from..=to].to_vec())
                            .insert_header("Content-Range", format!("bytes {from}-{to}/{}", bytes.len()))
                            .set_delay(match h.hold_from {
                                Some(held) if ranged && from >= held => Duration::from_secs(3600),
                                _ if ranged => h.range_delay,
                                _ => Duration::ZERO,
                            })
                    }
                    None => ResponseTemplate::new(200).set_body_bytes(bytes.clone()),
                };
                t.insert_header("ETag", format!("\"{etag}\""))
            }
            ("GET", "/files/stat") => match h.files.get(&q["path"]) {
                Some((b, etag)) => ResponseTemplate::new(200).set_body_json(item(&q["path"], b.len(), etag)),
                None => problem(404, "not_found"),
            },
            ("PUT", "/files/content") => {
                let p = q["path"].clone();
                let overwrite = q.get("overwrite").is_none_or(|v| v == "true");
                if h.fail_put {
                    return problem(502, "bad_gateway").set_delay(h.put_delay);
                }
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
                if std::mem::take(&mut h.lose_put) {
                    return problem(502, "bad_gateway");
                }
                ResponseTemplate::new(200).set_body_json(item(&p, r.body.len(), &etag)).set_delay(h.put_delay)
            }
            ("POST", "/files/uploads") => {
                let b: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
                let id = b["id"].as_str().unwrap().to_string();
                h.starts += 1;
                let size = b["size"].as_i64().unwrap();
                h.uploads.insert(id.clone(), (b["path"].as_str().unwrap().into(), size, HashMap::new()));
                ResponseTemplate::new(201).set_body_json(
                    serde_json::json!({"id": id, "path": b["path"], "size": b["size"], "chunks": [], "created": ""}),
                )
            }
            ("PUT", _) if parts.len() == 4 && parts[1] == "files" && parts[2] == "uploads" => problem(404, "x"),
            ("PUT", _) if parts.len() == 5 && parts[2] == "uploads" => {
                let n: i64 = parts[4].parse().unwrap();
                h.chunk_puts.push(n);
                h.chunk_times.push(std::time::Instant::now());
                let delay = h.chunk_delay;
                let lost = h.lose_answer.remove(&n);
                let dropped = h.drop_once == Some(n);
                if dropped {
                    h.drop_once = None;
                }
                let Some(up) = h.uploads.get_mut(parts[3]) else { return problem(404, "not_found") };
                if !dropped {
                    up.2.insert(n, r.body.clone());
                }
                if lost {
                    return problem(502, "bad_gateway");
                }
                ResponseTemplate::new(204).set_delay(delay)
            }
            ("GET", _) if parts.len() == 4 && parts[2] == "uploads" => {
                let Some((path, size, chunks)) = h.uploads.get(parts[3]) else { return problem(404, "not_found") };
                let list: Vec<_> = chunks.iter().map(|(n, b)| serde_json::json!({"n": n, "size": b.len()})).collect();
                ResponseTemplate::new(200).set_body_json(
                    serde_json::json!({"id": parts[3], "path": path, "size": size, "chunks": list, "created": ""}),
                )
            }
            ("DELETE", _) if parts.len() == 4 && parts[2] == "uploads" => match h.uploads.remove(parts[3]) {
                Some(_) => ResponseTemplate::new(204),
                None => problem(404, "not_found"),
            },
            ("POST", _) if parts.len() == 5 && parts[4] == "finish" => {
                let b: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
                let Some((own, size, chunks)) = h.uploads.get(parts[3]) else { return problem(404, "not_found") };
                if chunks.values().map(|c| c.len() as i64).sum::<i64>() != *size {
                    return problem(409, "upload_incomplete");
                }
                let dest = b["path"].as_str().map(String::from).unwrap_or(own.clone());
                if let Some(want) = if_match
                    && h.files.get(&dest).map(|f| f.1.clone()) != Some(want)
                {
                    return problem(412, "changed");
                }
                // A new file never replaces one (overwrite false), as a PUT.
                if b["overwrite"] == serde_json::json!(false) && h.files.contains_key(&dest) {
                    return problem(409, "exists");
                }
                let mut keys: Vec<_> = chunks.keys().copied().collect();
                keys.sort();
                let bytes: Vec<u8> = keys.iter().flat_map(|k| chunks[k].clone()).collect();
                h.uploads.remove(parts[3]);
                h.n += 1;
                let etag = format!("e{}", h.n);
                h.files.insert(dest.clone(), (bytes.clone(), etag.clone()));
                if std::mem::take(&mut h.lose_finish) {
                    return problem(502, "bad_gateway");
                }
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
    let t = Transfers::new(Arc::new(Store::in_memory().unwrap()), dir.path().into());
    (s, fake, api, t, dir)
}

fn bytes(n: usize) -> Vec<u8> {
    (0..n).map(|i| (i * 7 % 251) as u8).collect()
}

fn none(_: &Moving) {}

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
    assert_eq!(h.files["/a (2).txt"].0, b"other", "kept beside it as the web names a copy");
    assert!(g.exists(), "a file not handed over stays");
}

/// A share's upload (upload_new) never stops on a taken name: Hearth's
/// file stays and the new one goes beside it as "a (2).txt", the next as
/// "a (3).txt"; a chunked one too (its finish names the file).
#[tokio::test]
async fn a_new_upload_of_a_taken_name_goes_beside_it_with_no_conflict() {
    let (_s, fake, api, t, dir) = setup().await;
    let send = |name: &str, data: &[u8]| {
        let f = dir.path().join(name);
        std::fs::write(&f, data).unwrap();
        f
    };
    t.upload(&send("first", b"hello"), true, "/a.txt", "", false).unwrap();
    t.run(&api, Duration::from_secs(10), None, &none).await.unwrap();
    let second = t.upload_new(&send("second", b"other"), true, "/a.txt").unwrap();
    let third = t.upload_new(&send("third", b"third"), true, "/a.txt").unwrap();
    let big = bytes(CHUNK as usize + 10);
    let chunked = t.upload_new(&send("big", &big), true, "/a.txt").unwrap();
    for _ in 0..6 {
        t.run(&api, Duration::from_secs(10), None, &none).await.unwrap();
    }
    for id in [second, third, chunked] {
        let row = t.store.transfer(id).unwrap().unwrap();
        assert_eq!(row.state, TransferState::Done, "{} {}", row.remote, row.error);
    }
    let h = fake.0.lock().unwrap();
    assert_eq!(h.files["/a.txt"].0, b"hello", "Hearth's file is never replaced");
    // The three run at once: each takes the next name free when it
    // arrives, so which of them is "(2)" is the order they reached Hearth.
    let mut got: Vec<Vec<u8>> =
        ["/a (2).txt", "/a (3).txt", "/a (4).txt"].iter().map(|n| h.files[*n].0.clone()).collect();
    let mut want = vec![b"other".to_vec(), b"third".to_vec(), big];
    got.sort();
    want.sort();
    assert_eq!(got, want, "each beside it under a name of its own");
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
    assert_eq!(runs, 3, "start, the three chunks at once, finish");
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
    let r =
        t.run(&api, Duration::from_secs(10), None, &move |m: &Moving| s2.lock().unwrap().push(m.done)).await.unwrap();
    assert_eq!(r.finished.len(), 1);
    assert_eq!(std::fs::read(&dest).unwrap(), data);
    assert_eq!(r.finished[0].transfer.etag, "ev");
    assert!(seen.lock().unwrap().iter().all(|d| *d >= 1 << 20), "progress counts what was there");
}

/// What a background URLSession does with a step: send the file, hand
/// back the answer.
async fn send(api: &Client, s: &PlatformStep) -> RawAnswer {
    let body = s.body_file.as_ref().unwrap();
    api.send_file(&s.request, body, 0, std::fs::metadata(body).unwrap().len()).await.unwrap()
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
        let steps = t.next_steps(&api, 8).unwrap();
        assert!(t.next_steps(&api, 8).unwrap().is_empty(), "steps out hold their transfer");
        if steps.is_empty() {
            break;
        }
        for s in &steps {
            let answer = send(&api, s).await;
            if let Some(fin) = t.step_done(&s.step, &answer).unwrap() {
                finished = Some(fin);
            }
            assert!(t.step_done(&s.step, &answer).unwrap().is_none(), "an answer applies once");
        }
    }
    assert!(finished.is_some());
    assert_eq!(fake.0.lock().unwrap().files["/p.bin"].0, data);
    assert!(!f.exists());
    assert_eq!(std::fs::read_dir(dir.path().join("steps")).unwrap().count(), 0, "step files are cleaned");
}

#[tokio::test]
async fn the_platform_gets_the_chunks_at_once_and_a_failed_one_back_with_its_time() {
    let (_s, fake, api, t, dir) = setup().await;
    let data = bytes(3 * CHUNK as usize - 5);
    let f = dir.path().join("v.mp4");
    std::fs::write(&f, &data).unwrap();
    let id = t.upload(&f, false, "/v.mp4", "", false).unwrap();
    let start = t.next_steps(&api, 8).unwrap();
    assert_eq!(start.len(), 1);
    t.step_done(&start[0].step, &send(&api, &start[0]).await).unwrap();

    let chunks = t.next_steps(&api, 8).unwrap();
    assert_eq!(chunks.len(), 3, "every chunk out at once (up to {CHUNKS_AT_ONCE})");
    assert!(chunks.iter().all(|s| s.begin_at_ms == 0));
    // The platform's count of bytes sent is the transfer's progress.
    let seen = Arc::new(Mutex::new(Vec::new()));
    let s2 = seen.clone();
    t.step_progress(&chunks[0].step, 4096, &move |m: &Moving| s2.lock().unwrap().push(m.done)).unwrap();
    assert_eq!(seen.lock().unwrap().as_slice(), &[4096]);

    // Hearth restarting: the first chunk's answer is a 502.
    t.step_done(&chunks[0].step, &RawAnswer { status: 502, ..Default::default() }).unwrap();
    let again = t.next_steps(&api, 8).unwrap();
    assert_eq!(again.len(), 1, "the failed chunk is handed back at once, not left until the app opens");
    assert!(again[0].begin_at_ms > now_ms(), "with the time the platform starts it");
    for s in chunks[1..].iter().chain(&again) {
        t.step_done(&s.step, &send(&api, s).await).unwrap();
    }
    assert_eq!(t.store.transfer(id).unwrap().unwrap().done_bytes, data.len() as i64);
    let finish = t.next_steps(&api, 8).unwrap();
    assert_eq!(finish.len(), 1);
    assert!(t.step_done(&finish[0].step, &send(&api, &finish[0]).await).unwrap().is_some());
    let h = fake.0.lock().unwrap();
    assert_eq!(h.files["/v.mp4"].0, data);
    assert_eq!(h.chunk_puts.len(), 3, "the failed chunk (never sent here) once, the others once");
}

#[tokio::test]
async fn chunks_of_one_upload_go_at_once_with_progress_as_bytes_move() {
    let (_s, fake, api, t, dir) = setup().await;
    fake.0.lock().unwrap().chunk_delay = Duration::from_millis(600);
    let data = bytes(3 * CHUNK as usize + 1);
    let f = dir.path().join("film.mp4");
    std::fs::write(&f, &data).unwrap();
    t.upload(&f, false, "/film.mp4", "", false).unwrap();
    let before_confirmed = Arc::new(Mutex::new(Vec::new()));
    let speeds = Arc::new(Mutex::new(Vec::new()));
    let (store, b2, s2) = (t.store.clone(), before_confirmed.clone(), speeds.clone());
    let tick = move |m: &Moving| {
        if store.confirmed_chunks(m.transfer).unwrap().is_empty() {
            b2.lock().unwrap().push(m.done);
        }
        s2.lock().unwrap().push(m.per_second);
    };
    let r = t.run(&api, Duration::from_secs(30), None, &tick).await.unwrap();
    assert_eq!(r.finished.len(), 1);
    let h = fake.0.lock().unwrap();
    assert_eq!(h.files["/film.mp4"].0, data);
    // Together: the last chunk arrived before the first was answered (each
    // answer waits 600 ms after its chunk arrives); one by one, each would
    // wait for the answer before it.
    let spread = *h.chunk_times.iter().max().unwrap() - *h.chunk_times.iter().min().unwrap();
    assert!(spread < h.chunk_delay, "the chunks were sent together: {spread:?} apart");
    assert!(
        before_confirmed.lock().unwrap().iter().any(|d| *d > 0),
        "bytes under way show before Hearth confirms a chunk"
    );
    assert!(speeds.lock().unwrap().iter().any(|s| *s > 0), "a speed");
}

#[tokio::test]
async fn a_stopped_upload_goes_on_with_the_chunks_hearth_has() {
    let (_s, fake, api, t, dir) = setup().await;
    // Hearth keeps chunk 3, but its answer is lost (a restart, the
    // network going): the device does not know Hearth has it.
    fake.0.lock().unwrap().lose_answer.insert(3);
    let data = bytes(3 * CHUNK as usize + 77);
    let f = dir.path().join("clip.mov");
    std::fs::write(&f, &data).unwrap();
    let id = t.upload(&f, false, "/clip.mov", "", false).unwrap();
    let r = t.run(&api, Duration::from_secs(10), None, &none).await.unwrap();
    assert!(r.waiting && !r.offline, "Hearth answered: the sender comes back for it");
    let row = t.store.transfer(id).unwrap().unwrap();
    assert_eq!(row.state, TransferState::Queued);
    assert_eq!(row.done_bytes, 3 * CHUNK + 77 - CHUNK, "the chunks confirmed are counted");

    // The app opens again: Hearth is asked which chunks it has.
    t.wake().unwrap();
    let r = t.run(&api, Duration::from_secs(10), None, &none).await.unwrap();
    assert_eq!(r.finished.len(), 1);
    let h = fake.0.lock().unwrap();
    assert_eq!(h.files["/clip.mov"].0, data);
    assert_eq!(h.starts, 1, "never from the start");
    assert_eq!(h.chunk_puts.len(), 4, "no chunk sent twice: {:?}", h.chunk_puts);
    assert_eq!(h.files.len(), 1, "one file, no copy");
}

#[tokio::test]
async fn a_finish_that_finds_a_chunk_missing_sends_it_again_not_a_conflict() {
    let (_s, fake, api, t, dir) = setup().await;
    fake.0.lock().unwrap().drop_once = Some(2);
    let data = bytes(2 * CHUNK as usize + 3);
    let f = dir.path().join("a.bin");
    std::fs::write(&f, &data).unwrap();
    let id = t.upload(&f, false, "/a.bin", "", false).unwrap();
    t.run(&api, Duration::from_secs(10), None, &none).await.unwrap();
    let row = t.store.transfer(id).unwrap().unwrap();
    assert_eq!(row.state, TransferState::Queued, "an incomplete upload is not a name taken: {}", row.error);
    t.wake().unwrap();
    let r = t.run(&api, Duration::from_secs(10), None, &none).await.unwrap();
    assert_eq!(r.finished.len(), 1);
    let h = fake.0.lock().unwrap();
    assert_eq!(h.files["/a.bin"].0, data);
    let mut sent = h.chunk_puts.clone();
    sent.sort();
    assert_eq!(sent, vec![1, 2, 2, 3], "only the missing chunk again");
}

#[tokio::test]
async fn an_upload_from_before_counts_its_chunks() {
    // Build 15 counted chunks in next_chunk: those count as sent.
    let (_s, fake, api, t, dir) = setup().await;
    let data = bytes(2 * CHUNK as usize + 9);
    let f = dir.path().join("old.bin");
    std::fs::write(&f, &data).unwrap();
    let id = t.upload(&f, false, "/old.bin", "", false).unwrap();
    let start = t.next_steps(&api, 1).unwrap();
    t.step_done(&start[0].step, &send(&api, &start[0]).await).unwrap();
    let chunk1 = t.next_steps(&api, 1).unwrap();
    t.step_done(&chunk1[0].step, &send(&api, &chunk1[0]).await).unwrap();
    let mut row = t.store.transfer(id).unwrap().unwrap();
    t.store.forget_chunks(id).unwrap();
    row.next_chunk = 2;
    t.store.save_transfer(&row).unwrap();
    assert_eq!(t.part_of(&row).unwrap(), Part::Chunk(2));
    let r = t.run(&api, Duration::from_secs(10), None, &none).await.unwrap();
    assert_eq!(r.finished.len(), 1);
    assert_eq!(fake.0.lock().unwrap().files["/old.bin"].0, data);
}

#[tokio::test]
async fn no_hearth_means_wait_and_try_again() {
    let dir = tempfile::tempdir().unwrap();
    let api = Client::new("http://127.0.0.1:9", &AppId { platform: "ios".into(), build: 1 }).unwrap();
    let t = Transfers::new(Arc::new(Store::in_memory().unwrap()), dir.path().into());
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

/// A file of `ranges` whole ranges and a bit, on the fake Hearth as
/// /v.bin (etag "ev"), and the download of it queued.
fn large_download(fake: &Fake, t: &Transfers, dir: &tempfile::TempDir, ranges: usize) -> (Vec<u8>, PathBuf, i64) {
    let data = bytes(CHUNK as usize * ranges + 1234);
    fake.0.lock().unwrap().files.insert("/v.bin".into(), (data.clone(), "ev".into()));
    let dest = dir.path().join("copies").join("v.bin");
    let id = t.download("/v.bin", &dest, data.len() as i64, "ev", "keep").unwrap();
    (data, dest, id)
}

#[tokio::test]
async fn a_large_download_comes_as_ranges_at_once() {
    let (_s, fake, api, t, dir) = setup().await;
    let (data, dest, _) = large_download(&fake, &t, &dir, 3);
    fake.0.lock().unwrap().range_delay = Duration::from_millis(400);
    let seen = Arc::new(Mutex::new(Vec::new()));
    let s2 = seen.clone();
    let r =
        t.run(&api, Duration::from_secs(20), None, &move |m: &Moving| s2.lock().unwrap().push(m.done)).await.unwrap();
    assert_eq!(r.finished.len(), 1);
    assert!(std::fs::read(&dest).unwrap() == data, "every range in its place");
    let h = fake.0.lock().unwrap();
    let mut starts = h.range_gets.clone();
    starts.sort();
    let c = CHUNK as usize;
    assert_eq!(starts, [0, c, 2 * c, 3 * c], "each range once");
    let spread = h.range_times.iter().max().unwrap().duration_since(*h.range_times.iter().min().unwrap());
    // At once: the last range was asked for before the first was answered.
    assert!(spread < h.range_delay, "asked for at once, not one after another: {spread:?}");
    assert!(!seen.lock().unwrap().is_empty(), "progress while ranges come");
    assert!(!part_file(&dest).exists());
}

#[tokio::test]
async fn a_stopped_download_fetches_only_the_ranges_it_lacks() {
    let (_s, fake, api, t, dir) = setup().await;
    let (data, dest, id) = large_download(&fake, &t, &dir, 3);
    let c = CHUNK as usize;
    fake.0.lock().unwrap().fail_range_once = Some(2 * c);
    let r = t.run(&api, Duration::from_secs(20), None, &none).await.unwrap();
    assert_eq!(r.finished.len(), 0, "a range failed: the download waits");
    assert_eq!(t.store.confirmed_chunks(id).unwrap().len(), 3, "the other ranges are kept");
    fake.0.lock().unwrap().range_gets.clear();
    t.retry(id).unwrap();
    let r = t.run(&api, Duration::from_secs(20), None, &none).await.unwrap();
    assert_eq!(r.finished.len(), 1);
    assert_eq!(fake.0.lock().unwrap().range_gets, [2 * c], "only the missing range again");
    assert!(std::fs::read(&dest).unwrap() == data);
}

#[tokio::test]
async fn a_download_killed_mid_range_goes_on_in_a_new_process() {
    let (_s, fake, api, t, dir) = setup().await;
    let (data, dest, id) = large_download(&fake, &t, &dir, 5);
    let c = CHUNK as usize;
    fake.0.lock().unwrap().hold_from = Some(4 * c);
    // Killed once the first round is recorded and the second is asked for
    // and under way (never answered): states, not a clock.
    let killed = async {
        loop {
            let asked = fake.0.lock().unwrap().range_gets.len();
            if asked == 6 && t.store.confirmed_chunks(id).unwrap().len() == 4 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    tokio::select! {
        _ = killed => {}
        r = t.run(&api, Duration::from_secs(60), None, &none) => panic!("ran to the end while held: {r:?}"),
    }
    let kept = t.store.confirmed_chunks(id).unwrap();
    assert_eq!(kept.len(), 4, "the first round's ranges are recorded");
    fake.0.lock().unwrap().hold_from = None;
    // The process is gone, its lease with it.
    t.store.release_transfer(id).unwrap();
    let again = Transfers::new(t.store.clone(), dir.path().into());
    fake.0.lock().unwrap().range_gets.clear();
    let r = again.run(&api, Duration::from_secs(20), None, &none).await.unwrap();
    assert_eq!(r.finished.len(), 1);
    let mut after = fake.0.lock().unwrap().range_gets.clone();
    after.sort();
    assert_eq!(after, [4 * c, 5 * c], "only the ranges not recorded");
    assert!(std::fs::read(&dest).unwrap() == data);
}

#[tokio::test]
async fn a_file_changed_on_hearth_mid_download_starts_over() {
    let (_s, fake, api, t, dir) = setup().await;
    let (_, dest, _) = large_download(&fake, &t, &dir, 2);
    let new: Vec<u8> = bytes(CHUNK as usize * 2 + 99).into_iter().map(|b| b ^ 0x5a).collect();
    fake.0.lock().unwrap().change_after_first = Some((new.clone(), "ev2".into()));
    let r = t.run(&api, Duration::from_secs(20), None, &none).await.unwrap();
    assert_eq!(r.finished.len(), 1);
    assert_eq!(r.finished[0].transfer.etag, "ev2");
    assert!(std::fs::read(&dest).unwrap() == new, "the new file's bytes, none of the old");
}

#[tokio::test]
async fn a_hearth_without_ranges_gets_one_stream() {
    let (_s, fake, api, t, dir) = setup().await;
    let (data, dest, _) = large_download(&fake, &t, &dir, 2);
    fake.0.lock().unwrap().no_ranges = true;
    let r = t.run(&api, Duration::from_secs(20), None, &none).await.unwrap();
    assert_eq!(r.finished.len(), 1);
    assert!(std::fs::read(&dest).unwrap() == data);
    assert!(t.no_ranges.load(Ordering::Relaxed), "said once, then one stream");
    let notices = t.take_notices();
    assert_eq!(notices.len(), 1, "one line for the app's transfer log: {notices:?}");
    assert!(notices[0].contains("one stream"));
    assert!(t.take_notices().is_empty(), "taken once");
}

/// What a background URLSession does with a download step: fetch into
/// the step's file (a new one), hand back the answer.
async fn fetch(api: &Client, s: &PlatformStep) -> RawAnswer {
    let to = s.save_to.as_ref().unwrap();
    let _ = std::fs::remove_file(to);
    api.fetch_to(&s.request, to).await.unwrap()
}

#[tokio::test]
async fn the_platform_gets_a_large_download_as_ranges() {
    let (_s, fake, api, t, dir) = setup().await;
    let (data, dest, id) = large_download(&fake, &t, &dir, 3);
    let steps = t.next_steps(&api, 10).unwrap();
    assert_eq!(steps.len(), 4, "all four ranges at once");
    let ranges: HashSet<String> = steps
        .iter()
        .map(|s| s.request.headers.iter().find(|(k, _)| k == "Range").expect("a ranged request").1.clone())
        .collect();
    assert_eq!(ranges.len(), 4, "each its own range");
    // The first comes back failed: the others go on, it is asked again.
    let failed = RawAnswer { status: 502, ..Default::default() };
    assert!(t.step_done(&steps[0].step, &failed).unwrap().is_none());
    let mut done = None;
    for s in &steps[1..] {
        let a = fetch(&api, s).await;
        done = t.step_done(&s.step, &a).unwrap();
    }
    assert!(done.is_none(), "one range missing");
    assert_eq!(t.store.confirmed_chunks(id).unwrap().len(), 3);
    let t2 = t.store.transfer(id).unwrap().unwrap();
    assert!(t2.not_before_ms > 0, "the failed range waits its time");
    t.store.save_transfer(&Transfer { not_before_ms: 0, ..t2 }).unwrap();
    let again = t.next_steps(&api, 10).unwrap();
    assert_eq!(again.len(), 1, "only the missing range");
    let a = fetch(&api, &again[0]).await;
    let f = t.step_done(&again[0].step, &a).unwrap().expect("finished with the last range");
    assert_eq!(f.transfer.etag, "ev");
    assert!(std::fs::read(&dest).unwrap() == data, "every range in its place");
    let left: Vec<_> = std::fs::read_dir(dir.path().join("steps")).unwrap().collect();
    assert!(left.is_empty(), "the ranges' files are gone");
}

#[tokio::test]
async fn a_range_of_a_changed_file_takes_the_others_back() {
    let (_s, fake, api, t, dir) = setup().await;
    let (_, dest, id) = large_download(&fake, &t, &dir, 3);
    let steps = t.next_steps(&api, 10).unwrap();
    let new: Vec<u8> = bytes(CHUNK as usize * 2 + 7).into_iter().map(|b| b ^ 0x33).collect();
    fake.0.lock().unwrap().files.insert("/v.bin".into(), (new.clone(), "ev2".into()));
    let a = fetch(&api, &steps[1]).await;
    assert!(t.step_done(&steps[1].step, &a).unwrap().is_none());
    // The others' answers, of either file, count for nothing now.
    let late = fetch(&api, &steps[2]).await;
    assert!(t.step_done(&steps[2].step, &late).unwrap().is_none());
    let row = t.store.transfer(id).unwrap().unwrap();
    assert_eq!((row.etag.as_str(), row.size), ("ev2", new.len() as i64));
    assert!(t.store.confirmed_chunks(id).unwrap().is_empty());
    // The new file, as its ranges.
    let mut finished = None;
    while finished.is_none() {
        let steps = t.next_steps(&api, 10).unwrap();
        assert!(!steps.is_empty());
        for s in &steps {
            let a = fetch(&api, s).await;
            finished = finished.or(t.step_done(&s.step, &a).unwrap());
        }
    }
    assert!(std::fs::read(&dest).unwrap() == new);
}

#[tokio::test]
async fn the_speed_lanes_setting_makes_one_stream() {
    let (_s, fake, api, t, dir) = setup().await;
    let (data, dest, _) = large_download(&fake, &t, &dir, 2);
    t.set_downloads_one_stream(true);
    let r = t.run(&api, Duration::from_secs(20), None, &none).await.unwrap();
    assert_eq!(r.finished.len(), 1);
    assert!(std::fs::read(&dest).unwrap() == data);
    assert!(fake.0.lock().unwrap().range_gets.is_empty(), "one request, no ranges");
    assert!(t.take_notices().is_empty(), "a setting, not Hearth refusing ranges");
}

/// A download stopped part-way whose file changed on Hearth before the
/// next try: the rest Hearth sends is the new file's, so the part is
/// thrown away and the new file fetched whole. (The new tail was once
/// joined to the old head and kept as the new version.) A part whose
/// ETag is not known is not gone on with at all.
#[tokio::test]
async fn a_part_is_not_joined_to_another_versions_rest() {
    let (_s, fake, api, t, dir) = setup().await;
    let (old, new) = (bytes(3 << 20), vec![7u8; 3 << 20]);
    let dest = dir.path().join("copies").join("v.bin");
    std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
    // A first try left a million bytes of the old file; Hearth's is new.
    std::fs::write(part_file(&dest), &old[..1 << 20]).unwrap();
    fake.0.lock().unwrap().files.insert("/v.bin".into(), (new.clone(), "e-new".into()));
    t.download("/v.bin", &dest, old.len() as i64, "e-old", "keep").unwrap();
    let r = t.run(&api, Duration::from_secs(10), None, &none).await.unwrap();
    assert_eq!(r.finished.len(), 1);
    assert_eq!(r.finished[0].transfer.etag, "e-new");
    assert!(std::fs::read(&dest).unwrap() == new, "the file is Hearth's new one, whole");

    // No ETag to tell the part's version by: from the start.
    let dest = dir.path().join("copies").join("w.bin");
    std::fs::write(part_file(&dest), &old[..1 << 20]).unwrap();
    fake.0.lock().unwrap().files.insert("/w.bin".into(), (new.clone(), "e-new".into()));
    t.download("/w.bin", &dest, new.len() as i64, "", "keep").unwrap();
    let r = t.run(&api, Duration::from_secs(10), None, &none).await.unwrap();
    assert_eq!(r.finished.len(), 1);
    assert!(std::fs::read(&dest).unwrap() == new);
}

/// A file being fetched as a copy and then saved to a chosen place gets
/// a download for each place; asked again for the same place, the one
/// waiting is reused. (The second place once got the first's download,
/// and its file was never written.)
#[tokio::test]
async fn a_download_into_another_place_is_its_own() {
    let (_s, fake, api, t, dir) = setup().await;
    let data = bytes(1000);
    fake.0.lock().unwrap().files.insert("/a.bin".into(), (data.clone(), "ea".into()));
    let (copy, saved) = (dir.path().join("copies").join("a.bin"), dir.path().join("save").join("a.bin"));
    let first = t.download("/a.bin", &copy, 1000, "ea", "open").unwrap();
    let second = t.download("/a.bin", &saved, 1000, "ea", "save").unwrap();
    assert_ne!(first, second);
    assert_eq!(t.download("/a.bin", &copy, 1000, "ea", "open").unwrap(), first, "the same place: the one waiting");
    let r = t.run(&api, Duration::from_secs(10), None, &none).await.unwrap();
    assert_eq!(r.finished.len(), 2);
    assert_eq!(std::fs::read(&copy).unwrap(), data);
    assert_eq!(std::fs::read(&saved).unwrap(), data);
}

/// One transfer's error ends a run; the others of its round are given
/// back, so the next run sends them. (They once stayed claimed in the
/// process, and nothing sent them until the app was started again.)
#[tokio::test]
async fn an_error_leaves_the_rounds_other_transfers_free() {
    let (_s, fake, api, t, dir) = setup().await;
    fake.0.lock().unwrap().files.insert("/bad.bin".into(), (bytes(1000), "eb".into()));
    // A download into a place that cannot be made (its folder is a
    // file): a local error, which ends the run.
    std::fs::write(dir.path().join("blocker"), b"x").unwrap();
    t.download("/bad.bin", &dir.path().join("blocker").join("bad.bin"), 1000, "eb", "open").unwrap();
    // An upload of several steps, of which a run without time does one.
    let data = bytes(CHUNK as usize + 10);
    let f = dir.path().join("p.bin");
    std::fs::write(&f, &data).unwrap();
    let good = t.upload(&f, false, "/p.bin", "", false).unwrap();
    assert!(t.run(&api, Duration::ZERO, None, &none).await.is_err(), "the download's error ends the run");
    // The same process, at once: the upload is free to go on.
    let r = t.run(&api, Duration::from_secs(20), Some(&[good]), &none).await.unwrap();
    assert_eq!(r.finished.len(), 1, "the upload of the failed round is sent by the next run");
    assert_eq!(fake.0.lock().unwrap().files["/p.bin"].0, data);
}

/// A run dropped in the middle of a round (Android ending the work, the app
/// living on) gives its transfers back: the next run goes on at once.
#[tokio::test]
async fn a_run_dropped_under_way_leaves_its_transfers_free() {
    let (_s, fake, api, t, dir) = setup().await;
    fake.0.lock().unwrap().chunk_delay = Duration::from_millis(600);
    let data = bytes(2 * CHUNK as usize + 10);
    let f = dir.path().join("d.bin");
    std::fs::write(&f, &data).unwrap();
    t.upload(&f, false, "/d.bin", "", false).unwrap();
    let begun = async {
        while fake.0.lock().unwrap().chunk_puts.is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    tokio::select! {
        _ = t.run(&api, Duration::from_secs(20), None, &none) => panic!("ended before it was dropped"),
        () = begun => {}
    }
    let r = t.run(&api, Duration::from_secs(20), None, &none).await.unwrap();
    assert_eq!(r.finished.len(), 1, "sent by the next run of the same process");
    assert_eq!(fake.0.lock().unwrap().files["/d.bin"].0, data);
}

/// The process killed while it held an upload (the person's Stop, Android
/// short of memory): the next one sends it at once, not after the lease.
#[tokio::test]
async fn a_new_process_takes_over_what_a_killed_one_held() {
    let (_s, _fake, api, t, dir) = setup().await;
    let f = dir.path().join("k.bin");
    std::fs::write(&f, bytes(1000)).unwrap();
    let id = t.upload(&f, false, "/k.bin", "", false).unwrap();
    assert!(t.store.claim_transfer(id, LEASE_MS).unwrap());
    let next = Transfers::new(t.store.clone(), t.dir.clone());
    let r = next.run(&api, Duration::from_secs(5), None, &none).await.unwrap();
    assert!(r.finished.is_empty(), "held by the killed one");
    next.take_over().unwrap();
    let r = next.run(&api, Duration::from_secs(5), None, &none).await.unwrap();
    assert_eq!(r.finished.len(), 1);
}

#[tokio::test]
async fn the_platform_gets_a_64_mib_download_in_one_round() {
    let (_s, fake, api, t, dir) = setup().await;
    let size = 64 << 20;
    let data = bytes(size);
    fake.0.lock().unwrap().files.insert("/v.bin".into(), (data.clone(), "ev".into()));
    let dest = dir.path().join("copies").join("v.bin");
    t.download("/v.bin", &dest, size as i64, "ev", "keep").unwrap();
    // StepPump's window: room for eight steps.
    let steps = t.next_steps(&api, 8).unwrap();
    assert_eq!(steps.len(), 7, "every range of 64 MiB in one round");
    assert!(t.next_steps(&api, 8).unwrap().is_empty(), "nothing left to hand out");
    let mut done = None;
    for s in &steps {
        let a = fetch(&api, s).await;
        done = t.step_done(&s.step, &a).unwrap();
    }
    assert!(done.is_some(), "finished with the round");
    assert!(std::fs::read(&dest).unwrap() == data);
}

#[tokio::test]
async fn the_platform_gets_at_most_eight_ranges_of_one_download() {
    let (_s, fake, api, t, dir) = setup().await;
    large_download(&fake, &t, &dir, 9);
    let steps = t.next_steps(&api, 20).unwrap();
    assert_eq!(steps.len(), PLATFORM_RANGES_AT_ONCE, "ten ranges, eight out");
}

/// An upload of `size` bytes handed over in a folder of its own in
/// staging, as the share sheet hands them; answers its file and id.
fn handed_over(t: &Transfers, size: usize) -> (PathBuf, i64) {
    let folder = t.staging().unwrap().join("one-share");
    std::fs::create_dir_all(&folder).unwrap();
    let f = folder.join("s.bin");
    std::fs::write(&f, bytes(size)).unwrap();
    let id = t.upload_new(&f, true, "/s.bin").unwrap();
    (f, id)
}

/// Cancels transfer `id` once `ready` says its request is under way.
async fn cancel_when(t: &Transfers, id: i64, ready: impl Fn() -> bool) {
    while !ready() {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    t.cancel(id).unwrap();
}

/// What every way back leaves of a cancelled upload: a network change, a
/// new process over the same store, the core's sender and the platform's.
async fn assert_gone(api: &Client, t: &Transfers, id: i64, file: &Path) {
    let state = |t: &Transfers| t.store.transfer(id).unwrap().unwrap().state;
    assert_eq!(state(t), TransferState::Cancelled, "cancelled stays cancelled");
    assert!(!file.exists(), "its staged copy goes");
    let again = Transfers::new(t.store.clone(), t.dir.clone());
    again.wake().unwrap();
    again.retry(id).unwrap();
    assert!(again.next_steps(api, 8).unwrap().is_empty(), "nothing for the platform");
    again.run(api, Duration::from_secs(5), None, &none).await.unwrap();
    assert_eq!(state(&again), TransferState::Cancelled, "nothing brings it back");
}

/// Cancelled while the connection was failing: the sender's word that it
/// waits to try again once put the row back, without its file.
#[tokio::test]
async fn an_upload_cancelled_as_the_connection_drops_stays_cancelled() {
    let (_s, fake, api, t, _dir) = setup().await;
    {
        let mut h = fake.0.lock().unwrap();
        h.fail_put = true;
        h.put_delay = Duration::from_millis(100);
    }
    let (f, id) = handed_over(&t, 1000);
    let leased = || !t.store.claim_transfer(id, 0).unwrap();
    let (r, ()) = tokio::join!(t.run(&api, Duration::from_secs(5), None, &none), cancel_when(&t, id, leased));
    r.unwrap();
    fake.0.lock().unwrap().fail_put = false;
    assert_gone(&api, &t, id, &f).await;
    assert!(fake.0.lock().unwrap().files.is_empty());
}

/// Cancelled between two chunks: no more are sent, and the file never
/// appears on Hearth.
#[tokio::test]
async fn a_chunked_upload_cancelled_under_way_stays_cancelled() {
    let (_s, fake, api, t, _dir) = setup().await;
    fake.0.lock().unwrap().chunk_delay = Duration::from_millis(600);
    let (f, id) = handed_over(&t, 6 * CHUNK as usize);
    let begun = || !fake.0.lock().unwrap().chunk_puts.is_empty();
    let (r, ()) = tokio::join!(t.run(&api, Duration::from_secs(20), None, &none), cancel_when(&t, id, begun));
    r.unwrap();
    assert_gone(&api, &t, id, &f).await;
    assert!(fake.0.lock().unwrap().files.is_empty(), "a cancelled upload does not reach Hearth");
}

/// Cancelled in each state a row can be in with nothing under way.
#[tokio::test]
async fn an_upload_cancelled_while_it_waits_or_after_it_failed_is_gone() {
    let (_s, _fake, api, t, _dir) = setup().await;
    for state in [TransferState::Queued, TransferState::Failed, TransferState::Conflict] {
        for not_before_ms in [0, now_ms() + 60_000] {
            let (f, id) = handed_over(&t, 1000);
            let row = t.store.transfer(id).unwrap().unwrap();
            t.store.save_transfer(&Transfer { state, not_before_ms, tries: 3, ..row }).unwrap();
            t.cancel(id).unwrap();
            assert_gone(&api, &t, id, &f).await;
        }
    }
}

/// The platform's answer, or its loss, after the row was removed.
#[tokio::test]
async fn a_platform_task_that_ends_after_the_cancel_changes_nothing() {
    let (_s, _fake, api, t, _dir) = setup().await;
    for status in [0, 200, 409, 500] {
        let (f, id) = handed_over(&t, 1000);
        let steps = t.next_steps(&api, 8).unwrap();
        assert_eq!(steps.len(), 1);
        t.cancel(id).unwrap();
        let answer =
            RawAnswer { status, body: serde_json::to_vec(&item("/s.bin", 1000, "e1")).unwrap(), ..Default::default() };
        assert!(t.step_done(&steps[0].step, &answer).unwrap().is_none());
        t.steps_lost(&[steps[0].step.clone()]).unwrap();
        assert_gone(&api, &t, id, &f).await;
    }
}

/// A download keeping a file offline, removed while its bytes come: no
/// file, no part of one, and the row stays gone.
#[tokio::test]
async fn a_download_cancelled_under_way_stays_cancelled() {
    let (_s, fake, api, t, dir) = setup().await;
    let data = bytes(6 * CHUNK as usize);
    {
        let mut h = fake.0.lock().unwrap();
        h.files.insert("/v.bin".into(), (data.clone(), "ev".into()));
        h.range_delay = Duration::from_millis(600);
    }
    let dest = dir.path().join("copies").join("v.bin");
    let id = t.download("/v.bin", &dest, data.len() as i64, "ev", "keep").unwrap();
    let begun = || !fake.0.lock().unwrap().range_gets.is_empty();
    let (r, ()) = tokio::join!(t.run(&api, Duration::from_secs(20), None, &none), cancel_when(&t, id, begun));
    r.unwrap();
    assert_gone(&api, &t, id, &dest).await;
    assert!(!part_file(&dest).exists(), "nor its part");
}

/// A cancelled upload's chunks go from Hearth too, as soon as Hearth can
/// be reached; nothing else there is touched.
#[tokio::test]
async fn hearth_drops_a_cancelled_uploads_chunks() {
    let (_s, fake, api, t, _dir) = setup().await;
    let (f, id) = handed_over(&t, 2 * CHUNK as usize);
    fake.0.lock().unwrap().files.insert("/s.bin".into(), (b"theirs".to_vec(), "e0".into()));
    // The start, then the chunks.
    t.run(&api, Duration::ZERO, None, &none).await.unwrap();
    t.run(&api, Duration::ZERO, None, &none).await.unwrap();
    assert_eq!(fake.0.lock().unwrap().uploads.len(), 1);
    t.cancel(id).unwrap();
    let nowhere = Client::new("http://127.0.0.1:9", &AppId { platform: "ios".into(), build: 1 }).unwrap();
    t.drop_cancelled(&nowhere).await.unwrap();
    assert_eq!(t.store.uploads_to_drop().unwrap().len(), 1, "asked for again when Hearth is back");
    t.drop_cancelled(&api).await.unwrap();
    assert!(t.store.uploads_to_drop().unwrap().is_empty());
    let h = fake.0.lock().unwrap();
    assert!(h.uploads.is_empty(), "no half-finished upload stays on Hearth");
    assert_eq!(h.files["/s.bin"].0, b"theirs");
    assert!(!f.exists() && !f.parent().unwrap().exists(), "nor the folder made for the file");
    assert!(t.staging().unwrap().exists());
}

/// An upload whose file is gone says so in plain words, and the others
/// still go, by the core and by the platform.
#[tokio::test]
async fn an_upload_without_its_file_says_so_and_holds_up_no_other() {
    let (_s, fake, api, t, dir) = setup().await;
    for (n, platform) in [true, false].into_iter().enumerate() {
        let (f, lost) = handed_over(&t, 2 * CHUNK as usize);
        std::fs::remove_file(&f).unwrap();
        let ok = dir.path().join("ok");
        std::fs::write(&ok, b"ok").unwrap();
        let name = format!("/ok{n}");
        t.upload(&ok, false, &name, "", false).unwrap();
        if platform {
            for s in t.next_steps(&api, 8).unwrap() {
                let answer = send(&api, &s).await;
                t.step_done(&s.step, &answer).unwrap();
            }
        } else {
            t.run(&api, Duration::from_secs(5), None, &none).await.unwrap();
        }
        let row = t.store.transfer(lost).unwrap().unwrap();
        assert_eq!((row.state, row.error.as_str()), (TransferState::Failed, MISSING));
        assert!(fake.0.lock().unwrap().files.contains_key(&name));
        t.cancel(lost).unwrap();
        assert_gone(&api, &t, lost, &f).await;
    }
}

/// An upload still wanted goes on by itself after a lost connection, and
/// its row says what it waits for meanwhile.
#[tokio::test]
async fn a_wanted_upload_waits_in_words_and_goes_when_hearth_is_back() {
    let (_s, fake, api, t, _dir) = setup().await;
    let (f, id) = handed_over(&t, 1000);
    let row = || t.store.transfer(id).unwrap().unwrap();
    let nowhere = Client::new("http://127.0.0.1:9", &AppId { platform: "ios".into(), build: 1 }).unwrap();
    t.run(&nowhere, Duration::from_secs(5), None, &none).await.unwrap();
    assert_eq!((row().state, row().error.as_str()), (TransferState::Queued, NO_CONNECTION));
    t.wake().unwrap();
    fake.0.lock().unwrap().fail_put = true;
    t.run(&api, Duration::from_secs(5), None, &none).await.unwrap();
    assert_eq!((row().state, row().error.as_str()), (TransferState::Queued, HEARTH_BUSY));
    assert!(f.exists(), "its file waits with it");
    t.wake().unwrap();
    fake.0.lock().unwrap().fail_put = false;
    t.run(&api, Duration::from_secs(5), None, &none).await.unwrap();
    assert_eq!((row().state, row().error.as_str()), (TransferState::Done, ""));
    assert_eq!(fake.0.lock().unwrap().files["/s.bin"].0.len(), 1000);
}

/// The platform ends a run midway (Android stops the work when the
/// network goes): its transfers are sent by the next run. They stayed
/// taken by the run that was gone, and nothing sent them until the app
/// was started anew.
#[tokio::test]
async fn a_run_ended_midway_gives_its_transfers_back() {
    let (_s, fake, api, t, dir) = setup().await;
    let f = dir.path().join("a.txt");
    std::fs::write(&f, b"hello").unwrap();
    {
        let mut h = fake.0.lock().unwrap();
        h.fail_put = true;
        h.put_delay = Duration::from_secs(5);
    }
    let id = t.upload(&f, false, "/a.txt", "", false).unwrap();
    let run = t.run(&api, Duration::from_secs(10), None, &none);
    assert!(tokio::time::timeout(Duration::from_millis(500), run).await.is_err(), "ended while it was sending");
    {
        let mut h = fake.0.lock().unwrap();
        h.fail_put = false;
        h.put_delay = Duration::ZERO;
    }
    t.run(&api, Duration::from_secs(10), None, &none).await.unwrap();
    assert_eq!(t.store.transfer(id).unwrap().unwrap().state, TransferState::Done);
    assert_eq!(fake.0.lock().unwrap().files["/a.txt"].0, b"hello");
}

/// Hearth took a file but its answer was lost: the next try meets the
/// device's own file and is done. It was kept twice ("a (2).txt"), or
/// shown as a conflict with somebody else's change.
#[tokio::test]
async fn an_upload_whose_answer_was_lost_is_not_sent_twice() {
    let big = bytes(CHUNK as usize + 10);
    for (new, base, data) in [
        (true, "", b"hello".to_vec()),
        (false, "", b"hello".to_vec()),
        (false, "e0", b"hello".to_vec()),
        (true, "", big),
    ] {
        let (_s, fake, api, t, dir) = setup().await;
        {
            let mut h = fake.0.lock().unwrap();
            h.lose_put = true;
            h.lose_finish = true;
            if !base.is_empty() {
                h.files.insert("/a.txt".into(), (b"older".to_vec(), base.into()));
            }
        }
        let f = dir.path().join("a.txt");
        std::fs::write(&f, &data).unwrap();
        let id =
            if new { t.upload_new(&f, false, "/a.txt") } else { t.upload(&f, false, "/a.txt", base, false) }.unwrap();
        for _ in 0..4 {
            t.run(&api, Duration::from_secs(10), None, &none).await.unwrap();
            t.wake().unwrap();
        }
        let row = t.store.transfer(id).unwrap().unwrap();
        let what = format!("new {new}, base {base:?}, {} bytes", data.len());
        assert_eq!((row.state, row.error.as_str()), (TransferState::Done, ""), "{what}");
        let h = fake.0.lock().unwrap();
        assert_eq!(h.files.keys().collect::<Vec<_>>(), ["/a.txt"], "{what}");
        assert_eq!(h.files["/a.txt"].0, data, "{what}");
    }
}

/// After a lost answer, a file of the same size that is another's stays a
/// conflict: only the device's own bytes count as sent.
#[tokio::test]
async fn anothers_file_met_after_a_lost_answer_is_still_a_conflict() {
    let (_s, fake, api, t, dir) = setup().await;
    fake.0.lock().unwrap().fail_put = true;
    let f = dir.path().join("a.txt");
    std::fs::write(&f, b"hello").unwrap();
    let id = t.upload(&f, false, "/a.txt", "", false).unwrap();
    t.run(&api, Duration::from_secs(10), None, &none).await.unwrap();
    {
        let mut h = fake.0.lock().unwrap();
        h.fail_put = false;
        h.files.insert("/a.txt".into(), (b"other".to_vec(), "e7".into()));
    }
    t.wake().unwrap();
    t.run(&api, Duration::from_secs(10), None, &none).await.unwrap();
    let row = t.store.transfer(id).unwrap().unwrap();
    assert_eq!((row.state, row.error.as_str()), (TransferState::Conflict, "exists"));
}
