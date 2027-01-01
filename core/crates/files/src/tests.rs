//! Files against a fake Hearth: listing with the validator, changes made
//! offline and sent later, roles, keeping a folder offline and opening.

use super::*;
use hearth_core_api::{AppId, Client};
use hearth_core_store::TransferState;
use hearth_core_transfers::Resolution;
use std::sync::Mutex;
use std::time::Duration;
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

fn item(p: &str, dir: bool, etag: &str) -> serde_json::Value {
    serde_json::json!({"id": p.len() as i64 * 100 + p.bytes().map(i64::from).sum::<i64>() % 97, "path": p,
        "name": p.rsplit('/').next().unwrap(), "isDir": dir, "size": 5,
        "mtime": "2026-11-28T10:00:00.5+01:00", "etag": etag, "mime": "text/plain", "permissions": 31,
        "favourite": false, "tags": [], "comments": 0, "preview": !dir})
}

fn listing(folder: &str, kids: &[serde_json::Value]) -> serde_json::Value {
    serde_json::json!({"folder": item(folder, true, "f"), "children": kids, "quota": {"used": 1, "limit": 2}})
}

fn files(dir: &std::path::Path) -> Files {
    let store = Arc::new(Store::in_memory().unwrap());
    let t = Arc::new(Transfers::new(store.clone(), dir.into()));
    Files::new(store, t, dir.into())
}

fn api(s: &MockServer) -> Client {
    Client::new(&s.uri(), &AppId { platform: "ios".into(), build: 1 }).unwrap()
}

fn none(_: &hearth_core_transfers::Moving) {}

/// A link by number: Hearth says where the file is now; gone is no error;
/// with Hearth away the device's list answers for what it knows.
#[tokio::test]
async fn a_file_is_found_by_its_number() {
    let s = MockServer::start().await;
    let film = item("/Recordings/Meeting.mp4", false, "e");
    let id = film["id"].as_i64().unwrap();
    Mock::given(path(format!("/api/v1/files/by-id/{id}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(&film))
        .mount(&s)
        .await;
    Mock::given(path("/api/v1/files/by-id/7"))
        .respond_with(
            ResponseTemplate::new(404).set_body_json(serde_json::json!({"code": "not_found", "detail": "Not found"})),
        )
        .mount(&s)
        .await;
    Mock::given(path("/api/v1/files/list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(listing("/Recordings", &[film])))
        .mount(&s)
        .await;
    let dir = tempfile::tempdir().unwrap();
    let f = files(dir.path());
    let there = Some("/Recordings/Meeting.mp4".to_string());
    assert_eq!(f.path_by_id(&api(&s), id).await.unwrap(), there);
    assert_eq!(f.path_by_id(&api(&s), 7).await.unwrap(), None);
    f.refresh(&api(&s), "/Recordings").await.unwrap();
    let away = Client::new("http://127.0.0.1:1", &AppId { platform: "ios".into(), build: 1 }).unwrap();
    assert_eq!(f.path_by_id(&away, id).await.unwrap(), there);
    assert!(f.path_by_id(&away, 7).await.is_err(), "not known here: not said to be gone");
}

#[tokio::test]
async fn an_unchanged_folder_costs_a_304() {
    let s = MockServer::start().await;
    Mock::given(path("/api/v1/files/list"))
        .and(header("If-None-Match", "\"v1\""))
        .respond_with(ResponseTemplate::new(304))
        .mount(&s)
        .await;
    Mock::given(path("/api/v1/files/list"))
        .and(query_param("path", "/Docs"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("ETag", "\"v1\"")
                .set_body_json(listing("/Docs", &[item("/Docs/b.txt", false, "e"), item("/Docs/A", true, "")])),
        )
        .mount(&s)
        .await;
    let dir = tempfile::tempdir().unwrap();
    let f = files(dir.path());
    assert!(!f.listed("/Docs/").unwrap());
    assert!(f.refresh(&api(&s), "/Docs/").await.unwrap());
    assert!(!f.refresh(&api(&s), "Docs").await.unwrap(), "the validator answers 304");
    let rows = f.page("/Docs", &hearth_core_store::Sort::NAME, 0, 10).unwrap();
    assert_eq!(rows.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["A", "b.txt"]);
    assert_eq!(rows[1].mtime_ms, 1_795_856_400_500);
    assert_eq!(rows[1].parent, "/Docs");
    assert_eq!(f.store().folder("/Docs").unwrap().unwrap().validator, "\"v1\"");
}

/// Records what reaches Hearth, answering moves and folders as Hearth.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<String>>>);
impl Respond for Log {
    fn respond(&self, r: &Request) -> ResponseTemplate {
        let body: serde_json::Value = serde_json::from_slice(&r.body).unwrap_or_default();
        self.0.lock().unwrap().push(format!("{} {} {}", r.method, r.url.path(), body));
        match r.url.path() {
            "/api/v1/files/folder" => {
                ResponseTemplate::new(201).set_body_json(item(body["path"].as_str().unwrap(), true, ""))
            }
            "/api/v1/files/move" if body["to"] == "/Taken" => ResponseTemplate::new(409)
                .set_body_json(serde_json::json!({"status": 409, "code": "exists", "message": "Taken already exists"})),
            "/api/v1/files/move" => {
                ResponseTemplate::new(200).set_body_json(item(body["to"].as_str().unwrap(), false, "e2"))
            }
            _ => ResponseTemplate::new(204),
        }
    }
}

#[tokio::test]
async fn changes_made_offline_go_in_order_and_refusals_stay() {
    let dir = tempfile::tempdir().unwrap();
    let f = files(dir.path());
    let offline = Client::new("http://127.0.0.1:9", &AppId { platform: "ios".into(), build: 1 }).unwrap();
    // The cache as last listed.
    let s = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/files/list"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(listing("/", &[item("/a.txt", false, "e1"), item("/b.txt", false, "e1")])),
        )
        .mount(&s)
        .await;
    f.refresh(&api(&s), "/").await.unwrap();
    // Offline: made, moved, favourite, a move Hearth will refuse.
    let made = f.mkdir(&offline, "/", "New").await.unwrap();
    assert!(made.id < 0, "a placeholder until Hearth makes it");
    f.move_to(&offline, "/a.txt", "/New/a.txt").await.unwrap();
    f.favourite(&offline, "/New/a.txt", true).await.unwrap();
    f.rename(&offline, "/b.txt", "Taken").await.unwrap();
    assert_eq!(
        f.page("/", &hearth_core_store::Sort::NAME, 0, 10).unwrap().iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
        ["New", "Taken"]
    );
    assert!(f.entry("/New/a.txt").unwrap().unwrap().favourite);
    assert_eq!(f.pending().unwrap().len(), 4);
    // Online again: sent in order.
    let log = Log::default();
    Mock::given(method("POST")).respond_with(log.clone()).mount(&s).await;
    Mock::given(method("PUT")).respond_with(log.clone()).mount(&s).await;
    let touched = f.send_pending(&api(&s)).await.unwrap();
    let sent = log.0.lock().unwrap().clone();
    assert_eq!(sent.len(), 4);
    assert!(sent[0].starts_with("POST /api/v1/files/folder"));
    assert!(sent[1].contains("/New/a.txt") && sent[2].starts_with("PUT /api/v1/files/favourite"));
    let left = f.pending().unwrap();
    assert_eq!(left.len(), 1);
    assert!(left[0].refused && left[0].error.contains("already exists"));
    assert!(touched.contains(&"/".to_string()));
    assert!(f.entry("/New").unwrap().unwrap().id > 0, "Hearth's id replaced the placeholder");
}

/// Hearth as it is after the web made `/Plans` while this device was
/// offline: a folder there (`dir`) or a file. Folders are made where the
/// name is free; a taken one answers 409 with nothing in its details, as
/// Hearth's REST answer does.
#[derive(Clone)]
struct Taken {
    dir: bool,
    made: Arc<Mutex<Vec<String>>>,
}
impl Respond for Taken {
    fn respond(&self, r: &Request) -> ResponseTemplate {
        let body: serde_json::Value = serde_json::from_slice(&r.body).unwrap_or_default();
        let taken = |p: &str| p == "/Plans" || p == "/Plans (2)";
        match (r.method.as_str(), r.url.path()) {
            ("GET", "/api/v1/files/stat") => {
                let p = r.url.query_pairs().find(|(k, _)| k == "path").map(|(_, v)| v.to_string()).unwrap_or_default();
                ResponseTemplate::new(200).set_body_json(item(&p, self.dir, "e"))
            }
            ("POST", "/api/v1/files/folder") => {
                let p = body["path"].as_str().unwrap().to_string();
                // With a file at /Plans, /Plans (2) is taken too (by a
                // folder of another's): the next free number is used.
                if taken(&p) && (p == "/Plans" || !self.dir) {
                    return ResponseTemplate::new(409).set_body_json(
                        serde_json::json!({"status": 409, "code": "exists", "message": "Plans already exists", "details": {}}),
                    );
                }
                self.made.lock().unwrap().push(p.clone());
                ResponseTemplate::new(201).set_body_json(item(&p, true, ""))
            }
            ("POST", "/api/v1/files/move") => {
                self.made.lock().unwrap().push(format!("move {} {}", body["from"], body["to"]));
                ResponseTemplate::new(200).set_body_json(item(body["to"].as_str().unwrap(), false, "e2"))
            }
            _ => ResponseTemplate::new(204),
        }
    }
}

/// The device's cache with `/a.txt`, then offline: `/Plans` made and
/// `/a.txt` moved into it. Answers the files and what Hearth made.
async fn offline_plans(
    dir: &std::path::Path,
    s: &MockServer,
    there_is_a_folder: bool,
) -> (Files, Arc<Mutex<Vec<String>>>) {
    let f = files(dir);
    let offline = Client::new("http://127.0.0.1:9", &AppId { platform: "ios".into(), build: 1 }).unwrap();
    let made = Arc::new(Mutex::new(Vec::new()));
    Mock::given(method("GET"))
        .and(path("/api/v1/files/list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(listing("/", &[item("/a.txt", false, "e1")])))
        .up_to_n_times(1)
        .mount(s)
        .await;
    f.refresh(&api(s), "/").await.unwrap();
    assert!(f.mkdir(&offline, "/", "Plans").await.unwrap().id < 0);
    f.move_to(&offline, "/a.txt", "/Plans/a.txt").await.unwrap();
    Mock::given(wiremock::matchers::any())
        .respond_with(Taken { dir: there_is_a_folder, made: made.clone() })
        .mount(s)
        .await;
    (f, made)
}

#[tokio::test]
async fn a_folder_made_offline_that_hearth_has_already_is_done() {
    let s = MockServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let (f, made) = offline_plans(dir.path(), &s, true).await;
    f.send_pending(&api(&s)).await.unwrap();
    assert!(f.pending().unwrap().is_empty(), "no problem entry: {:?}", f.pending().unwrap());
    let plans = f.entry("/Plans").unwrap().unwrap();
    assert!(plans.id > 0 && plans.is_dir, "Hearth's folder took the placeholder's place");
    assert_eq!(*made.lock().unwrap(), [r#"move "/a.txt" "/Plans/a.txt""#], "the move went into Hearth's folder");
}

#[tokio::test]
async fn a_folder_made_offline_where_a_file_has_the_name_takes_the_next_number() {
    let s = MockServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let (f, made) = offline_plans(dir.path(), &s, false).await;
    let touched = f.send_pending(&api(&s)).await.unwrap();
    assert!(f.pending().unwrap().is_empty(), "no problem entry: {:?}", f.pending().unwrap());
    // "/Plans (2)" was taken as well: the next free number.
    assert_eq!(*made.lock().unwrap(), ["/Plans (3)", r#"move "/a.txt" "/Plans (3)/a.txt""#]);
    assert!(f.entry("/Plans (3)").unwrap().unwrap().id > 0);
    assert!(f.entry("/Plans (3)/a.txt").unwrap().is_some(), "what was moved in offline followed the folder");
    assert!(f.entry("/Plans").unwrap().is_none(), "the placeholder left the file's name");
    assert!(touched.contains(&"/".to_string()), "the folder is listed again for the file's row");
}

#[test]
fn roles_are_the_webs() {
    // People.
    assert_eq!(role_of("user", 1, true), Role::View);
    assert_eq!(role_of("user", 15, true), Role::Edit);
    assert_eq!(role_of("user", 3, true), Role::Custom);
    assert_eq!(role_of("user", 3, false), Role::Edit);
    // "May share on" stays; never more than one has.
    assert_eq!(perms_for("user", Role::Edit, true, 1 | 16, 31), 31);
    assert_eq!(perms_for("user", Role::View, true, 31, 31), 17);
    assert_eq!(perms_for("user", Role::Edit, true, 0, 1 | 2), 3);
    // Links.
    assert_eq!(perms_for("link", Role::Upload, true, 0, 31), 4);
    assert_eq!(role_of("link", 4, true), Role::Upload);
    assert_eq!(perms_for("link", Role::Edit, false, 0, 31), 3);
    assert_eq!(perms_for("link", Role::View, true, 0, 31), 1);
}

#[tokio::test]
async fn a_kept_folder_is_fetched_and_kept_current() {
    let s = MockServer::start().await;
    Mock::given(path("/api/v1/files/list"))
        .and(query_param("path", "/"))
        .respond_with(ResponseTemplate::new(200).set_body_json(listing("/", &[item("/K", true, "")])))
        .mount(&s)
        .await;
    Mock::given(path("/api/v1/files/list"))
        .and(query_param("path", "/K"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(listing("/K", &[item("/K/a.txt", false, "e1"), item("/K/Sub", true, "")])),
        )
        .mount(&s)
        .await;
    Mock::given(path("/api/v1/files/list"))
        .and(query_param("path", "/K/Sub"))
        .respond_with(ResponseTemplate::new(200).set_body_json(listing("/K/Sub", &[item("/K/Sub/b.txt", false, "e1")])))
        .mount(&s)
        .await;
    Mock::given(path("/api/v1/files/content"))
        .respond_with(ResponseTemplate::new(200).insert_header("ETag", "\"e1\"").set_body_bytes(b"hello".to_vec()))
        .mount(&s)
        .await;
    let dir = tempfile::tempdir().unwrap();
    let f = files(dir.path());
    let a = api(&s);
    f.refresh(&a, "/").await.unwrap();
    f.keep("/K", true).unwrap();
    f.catch_up(&a).await.unwrap();
    let r = f.transfers().run(&a, Duration::from_secs(10), None, &none).await.unwrap();
    assert_eq!(r.finished.len(), 2);
    for fin in &r.finished {
        f.finished(fin).unwrap();
    }
    for p in ["/K/a.txt", "/K/Sub/b.txt"] {
        let c = f.copy(p).unwrap().expect("a kept copy");
        assert!(c.kept);
        assert_eq!(std::fs::read(f.copy_file(&c)).unwrap(), b"hello");
        assert!(f.copy_file(&c).ends_with(p.rsplit('/').next().unwrap()), "the file's own name");
    }
    assert_eq!(f.kept_by("/K/Sub/b.txt").unwrap().as_deref(), Some("/K"));
    // Opening a kept, current file touches no network.
    let offline = Client::new("http://127.0.0.1:9", &AppId { platform: "ios".into(), build: 1 }).unwrap();
    let o = f.open(&offline, "/K/a.txt", &none).await.unwrap();
    assert!(!o.stale);
    // Let go: the copies stay as opened ones.
    f.keep("/K", false).unwrap();
    assert!(!f.copy("/K/a.txt").unwrap().unwrap().kept);
    assert!(f.transfers().list().unwrap().iter().all(|t| t.state == TransferState::Done));
}

#[tokio::test]
async fn a_listing_waits_for_the_changes_made_offline() {
    let dir = tempfile::tempdir().unwrap();
    let f = files(dir.path());
    let s = MockServer::start().await;
    // Hearth before the move, and after it.
    let moved = Arc::new(Mutex::new(false));
    struct Listing(Arc<Mutex<bool>>);
    impl Respond for Listing {
        fn respond(&self, _: &Request) -> ResponseTemplate {
            let kids = if *self.0.lock().unwrap() {
                vec![item("/b.txt", false, "e1")]
            } else {
                vec![item("/a.txt", false, "e1")]
            };
            ResponseTemplate::new(200).set_body_json(listing("/", &kids))
        }
    }
    struct Move(Arc<Mutex<bool>>);
    impl Respond for Move {
        fn respond(&self, _: &Request) -> ResponseTemplate {
            *self.0.lock().unwrap() = true;
            ResponseTemplate::new(200).set_body_json(item("/b.txt", false, "e1"))
        }
    }
    Mock::given(method("GET")).and(path("/api/v1/files/list")).respond_with(Listing(moved.clone())).mount(&s).await;
    Mock::given(method("POST")).and(path("/api/v1/files/move")).respond_with(Move(moved.clone())).mount(&s).await;
    f.refresh(&api(&s), "/").await.unwrap();
    let offline = Client::new("http://127.0.0.1:9", &AppId { platform: "ios".into(), build: 1 }).unwrap();
    f.rename(&offline, "/a.txt", "b.txt").await.unwrap();
    // Online again, a pull to refresh: the rename is sent first, so the
    // listing shows it (it never comes back as a.txt).
    f.refresh(&api(&s), "/").await.unwrap();
    assert!(*moved.lock().unwrap());
    assert_eq!(
        f.page("/", &hearth_core_store::Sort::NAME, 0, 10).unwrap().iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
        ["b.txt"]
    );
    assert!(f.pending().unwrap().is_empty());
}

/// A Hearth holding one file, /a.txt: listed, fetched, and replaced by a
/// PUT unless it is told to refuse them as changed (412).
#[derive(Clone)]
struct OneFile(Arc<Mutex<(String, Vec<u8>, bool)>>);

impl OneFile {
    fn new(etag: &str, bytes: &[u8]) -> Self {
        OneFile(Arc::new(Mutex::new((etag.into(), bytes.to_vec(), false))))
    }
    /// Someone else changes the file on Hearth.
    fn change(&self, etag: &str, bytes: &[u8]) {
        let mut g = self.0.lock().unwrap();
        (g.0, g.1) = (etag.into(), bytes.to_vec());
    }
    fn refuse_puts(&self, on: bool) {
        self.0.lock().unwrap().2 = on;
    }
    fn bytes(&self) -> Vec<u8> {
        self.0.lock().unwrap().1.clone()
    }
}

impl Respond for OneFile {
    fn respond(&self, r: &Request) -> ResponseTemplate {
        let mut g = self.0.lock().unwrap();
        match (r.method.as_str(), r.url.path()) {
            ("GET", "/api/v1/files/list") => {
                ResponseTemplate::new(200).set_body_json(listing("/", &[item("/a.txt", false, &g.0)]))
            }
            ("GET", "/api/v1/files/content") => {
                ResponseTemplate::new(200).insert_header("ETag", format!("\"{}\"", g.0)).set_body_bytes(g.1.clone())
            }
            // A write on a version Hearth has never had (an edit of an
            // older version) is refused as any stale one is.
            ("PUT", "/api/v1/files/content")
                if g.2 || r.headers.get("if-match").is_some_and(|v| v.as_bytes() == b"\"an-older-version\"") =>
            {
                ResponseTemplate::new(412)
                    .set_body_json(serde_json::json!({"status": 412, "code": "changed", "message": "Changed"}))
            }
            ("PUT", "/api/v1/files/content") => {
                g.1 = r.body.clone();
                g.0 = format!("sent{}", g.1.len());
                ResponseTemplate::new(200).set_body_json(item("/a.txt", false, &g.0))
            }
            _ => ResponseTemplate::new(404),
        }
    }
}

/// /a.txt opened on the device (its copy holds Hearth's bytes), against a
/// [`OneFile`] Hearth.
async fn opened(hearth: &OneFile, dir: &std::path::Path) -> (MockServer, Files, Client) {
    let s = MockServer::start().await;
    Mock::given(wiremock::matchers::any()).respond_with(hearth.clone()).mount(&s).await;
    let f = files(dir);
    let a = api(&s);
    f.refresh(&a, "/").await.unwrap();
    f.open(&a, "/a.txt", &none).await.unwrap();
    (s, f, a)
}

/// Saves `bytes` as an edit of /a.txt, as a file browser hands them over.
fn edit(f: &Files, dir: &std::path::Path, bytes: &[u8]) -> i64 {
    let draft = dir.join("draft");
    std::fs::write(&draft, bytes).unwrap();
    f.save_edit("/a.txt", &draft).unwrap()
}

/// Runs the transfers (all, or one) and tells Files what finished.
async fn send(f: &Files, a: &Client, only: Option<i64>) {
    let only = only.map(|id| vec![id]);
    let r = f.transfers().run(a, Duration::from_secs(10), only.as_deref(), &none).await.unwrap();
    for fin in &r.finished {
        f.finished(fin).unwrap();
    }
}

fn transfer(f: &Files, id: i64) -> hearth_core_store::Transfer {
    f.store().transfer(id).unwrap().unwrap()
}

/// An edit Hearth has not taken (the file changed there too: a conflict)
/// survives everything done to the file's copy meanwhile: Hearth's newer
/// version fetched over it, the file gone from Hearth, every download
/// removed. Keep both then sends the edit, not Hearth's own bytes. The
/// upload once read the copy itself, which each of these replaced or
/// deleted.
#[tokio::test]
async fn an_unsent_edit_survives_what_happens_to_the_copy() {
    let hearth = OneFile::new("e1", b"hello");
    let dir = tempfile::tempdir().unwrap();
    let (_s, f, a) = opened(&hearth, dir.path()).await;
    hearth.change("e2", b"theirs");
    hearth.refuse_puts(true);
    let id = edit(&f, dir.path(), b"my edit");
    send(&f, &a, None).await;
    assert_eq!(transfer(&f, id).state, TransferState::Conflict);
    let held = || std::fs::read(transfer(&f, id).local).ok();

    // The folder is listed again and the file opened: Hearth's version.
    f.refresh(&a, "/").await.unwrap();
    let o = f.open(&a, "/a.txt", &none).await.unwrap();
    assert_eq!(std::fs::read(&o.local).unwrap(), b"theirs");
    assert_eq!(held().as_deref(), Some(&b"my edit"[..]), "the edit after Hearth's version was fetched");

    // The file leaves Hearth (renamed or deleted there).
    f.forget_bytes("/a.txt").unwrap();
    assert_eq!(held().as_deref(), Some(&b"my edit"[..]), "the edit after the file left Hearth");

    // Every download removed.
    f.open(&a, "/a.txt", &none).await.unwrap();
    f.remove_all_downloads().unwrap();
    assert_eq!(held().as_deref(), Some(&b"my edit"[..]), "the edit after every download was removed");

    // Keep both: the edit's own bytes go up.
    hearth.refuse_puts(false);
    f.resolve(id, Resolution::KeepBoth).unwrap();
    send(&f, &a, None).await;
    assert_eq!(transfer(&f, id).state, TransferState::Done);
    assert_eq!(hearth.bytes(), b"my edit");
    assert!(held().is_none(), "the edit's file goes once Hearth has it");
}

/// Two saves of one file before either is sent: each upload sends the
/// whole of its own version (the first once sent the first bytes of the
/// second, cut at its own length). When the later one reaches Hearth the
/// earlier is dropped; when the earlier one does, the later follows it
/// instead of meeting it as a conflict. The copy ends as Hearth's file.
#[tokio::test]
async fn two_saves_of_one_file_each_send_their_own_bytes() {
    // The later save reaches Hearth first.
    let hearth = OneFile::new("e1", b"hello");
    let dir = tempfile::tempdir().unwrap();
    let (_s, f, a) = opened(&hearth, dir.path()).await;
    let first = edit(&f, dir.path(), b"one");
    let second = edit(&f, dir.path(), b"the second version");
    let t1 = transfer(&f, first);
    assert_eq!((std::fs::read(&t1.local).unwrap(), t1.size), (b"one".to_vec(), 3), "the first upload's own bytes");
    send(&f, &a, Some(second)).await;
    assert_eq!(hearth.bytes(), b"the second version");
    assert_eq!(transfer(&f, first).state, TransferState::Cancelled, "the earlier save is not sent over the later");
    assert!(!std::path::Path::new(&t1.local).exists());
    let c = f.copy("/a.txt").unwrap().unwrap();
    assert_eq!((c.etag.as_str(), std::fs::read(f.copy_file(&c)).unwrap()), ("sent18", b"the second version".to_vec()));

    // The earlier save reaches Hearth first.
    let hearth = OneFile::new("e1", b"hello");
    let dir = tempfile::tempdir().unwrap();
    let (_s, f, a) = opened(&hearth, dir.path()).await;
    let first = edit(&f, dir.path(), b"one");
    let second = edit(&f, dir.path(), b"the second version");
    send(&f, &a, Some(first)).await;
    assert_eq!(hearth.bytes(), b"one");
    assert_eq!(transfer(&f, second).base_etag, "sent3", "the later save replaces the earlier one's version");
    let c = f.copy("/a.txt").unwrap().unwrap();
    assert_eq!(std::fs::read(f.copy_file(&c)).unwrap(), b"the second version", "the copy still shows the latest save");
    send(&f, &a, None).await;
    assert_eq!(hearth.bytes(), b"the second version");
    let c = f.copy("/a.txt").unwrap().unwrap();
    assert_eq!((c.etag.as_str(), std::fs::read(f.copy_file(&c)).unwrap()), ("sent18", b"the second version".to_vec()));
}

/// A discarded edit leaves nothing behind: its file goes, and the copy
/// that showed it (bytes Hearth never got) goes too.
#[tokio::test]
async fn a_discarded_edit_leaves_no_copy_of_it() {
    let hearth = OneFile::new("e1", b"hello");
    let dir = tempfile::tempdir().unwrap();
    let (_s, f, a) = opened(&hearth, dir.path()).await;
    hearth.refuse_puts(true);
    let id = edit(&f, dir.path(), b"my edit");
    send(&f, &a, None).await;
    let local = transfer(&f, id).local;
    f.resolve(id, Resolution::Discard).unwrap();
    assert!(!std::path::Path::new(&local).exists());
    assert!(f.copy("/a.txt").unwrap().is_none());
    let o = f.open(&a, "/a.txt", &none).await.unwrap();
    assert_eq!(std::fs::read(&o.local).unwrap(), b"hello");
}

/// A file whose name is a path out of its folder (from a Hearth that is
/// not one: the address is whatever was typed in) is still kept inside
/// the copies folder, and so is an edit of it; nothing is written where
/// the name points. The name was once joined into the path as sent.
#[tokio::test]
async fn a_name_from_hearth_never_leaves_the_copy_folder() {
    assert_eq!(super::offline::local_name("../../account-1.sqlite"), ".._.._account-1.sqlite");
    assert_eq!(super::offline::local_name("a\\b\0c\n.txt"), "a_b_c_.txt");
    for odd in ["", ".", ".."] {
        assert_eq!(super::offline::local_name(odd), "_");
    }
    assert_eq!(super::offline::local_name("Résumé (2).pdf"), "Résumé (2).pdf", "an ordinary name is kept");

    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("data").join("account");
    std::fs::create_dir_all(&dir).unwrap();
    // What the name points at from copies/<id>/ and from edits/<n>/.
    let target = dir.join("account-1.sqlite");
    std::fs::write(&target, b"the account").unwrap();
    let mut listed = item("/evil", false, "e1");
    listed["name"] = "../../account-1.sqlite".into();
    let s = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/files/list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(listing("/", &[listed])))
        .mount(&s)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v1/files/content"))
        .respond_with(ResponseTemplate::new(200).insert_header("ETag", "\"e1\"").set_body_bytes(b"hello".to_vec()))
        .mount(&s)
        .await;
    let f = files(&dir);
    let a = api(&s);
    f.refresh(&a, "/").await.unwrap();
    let o = f.open(&a, "/evil", &none).await.unwrap();
    let inside = |p: &std::path::Path, folder: &str| {
        p.starts_with(dir.join(folder)) && !p.components().any(|c| c == std::path::Component::ParentDir)
    };
    assert!(inside(&o.local, "copies"), "the copy is at {}", o.local.display());
    assert_eq!(std::fs::read(&o.local).unwrap(), b"hello");
    let draft = dir.join("draft");
    std::fs::write(&draft, b"my edit").unwrap();
    let id = f.save_edit("/evil", &draft).unwrap();
    let held = std::path::PathBuf::from(transfer(&f, id).local);
    assert!(inside(&held, "edits"), "the edit is at {}", held.display());
    assert_eq!(std::fs::read(&target).unwrap(), b"the account", "the file the name pointed at is untouched");
}

/// An edit the file browser made from an older version than the device
/// now holds does not go over the newer one: it waits as a conflict, the
/// copy stays Hearth's, and keeping both sends the edit's bytes. (Saved
/// as any edit, it replaced the newer version on the device's own word.)
#[tokio::test]
async fn an_edit_of_an_older_version_never_replaces_the_newer() {
    let hearth = OneFile::new("e1", b"hello");
    let dir = tempfile::tempdir().unwrap();
    let (_s, f, a) = opened(&hearth, dir.path()).await;
    // Hearth's file changes and the device learns of it; the edit handed
    // over now was begun on the first version.
    hearth.change("e2", b"theirs");
    f.refresh(&a, "/").await.unwrap();
    f.open(&a, "/a.txt", &none).await.unwrap();
    let draft = dir.path().join("draft");
    std::fs::write(&draft, b"my edit").unwrap();
    let id = f.save_older_edit("/a.txt", &draft).unwrap();
    send(&f, &a, None).await;
    assert_eq!(transfer(&f, id).state, TransferState::Conflict);
    assert_eq!(hearth.bytes(), b"theirs", "the newer version is still Hearth's file");
    let c = f.copy("/a.txt").unwrap().unwrap();
    assert_eq!((c.etag.as_str(), std::fs::read(f.copy_file(&c)).unwrap()), ("e2", b"theirs".to_vec()));
    assert_eq!(std::fs::read(transfer(&f, id).local).unwrap(), b"my edit", "the edit waits in its own file");
    f.resolve(id, Resolution::KeepBoth).unwrap();
    send(&f, &a, None).await;
    assert_eq!(transfer(&f, id).state, TransferState::Done);
    assert_eq!(hearth.bytes(), b"my edit");
}

/// A Hearth holding one PDF, file 77, in /To Read until it is moved to
/// /Science (or deleted); every request it answers is counted.
#[derive(Clone)]
struct Mover(Arc<Mutex<(Option<String>, Vec<String>)>>);

impl Mover {
    fn new() -> Self {
        Mover(Arc::new(Mutex::new((Some("/To Read/c.pdf".into()), Vec::new()))))
    }
    fn place(&self, at: Option<&str>) {
        self.0.lock().unwrap().0 = at.map(Into::into);
    }
    /// The content requests answered so far.
    fn fetches(&self) -> usize {
        self.0.lock().unwrap().1.iter().filter(|r| r.contains("/files/content")).count()
    }
    fn json(p: &str, dir: bool) -> serde_json::Value {
        let mut v = item(p, dir, if dir { "" } else { "e1" });
        if !dir {
            v["id"] = 77.into();
        }
        v
    }
}

impl Respond for Mover {
    fn respond(&self, r: &Request) -> ResponseTemplate {
        let mut g = self.0.lock().unwrap();
        let q: std::collections::HashMap<_, _> = r.url.query_pairs().into_owned().collect();
        let asked = q.get("path").cloned().unwrap_or_default();
        g.1.push(format!("{} {} {asked}", r.method, r.url.path()));
        let at = g.0.clone();
        let gone = || {
            ResponseTemplate::new(404)
                .set_body_json(serde_json::json!({"status": 404, "code": "not_found", "message": "Not found"}))
        };
        match r.url.path() {
            "/api/v1/files/list" => {
                let kids = if asked == "/" {
                    vec![Self::json("/To Read", true), Self::json("/Science", true)]
                } else {
                    let here = at.clone().filter(|p| hearth_core_store::parent_of(p) == asked);
                    here.iter().map(|p| Self::json(p, false)).collect()
                };
                ResponseTemplate::new(200).set_body_json(listing(&asked, &kids))
            }
            "/api/v1/files/content" if at.as_deref() == Some(asked.as_str()) => {
                ResponseTemplate::new(200).insert_header("ETag", "\"e1\"").set_body_bytes(b"%PDF".to_vec())
            }
            "/api/v1/files/by-id/77" => match at {
                Some(p) => ResponseTemplate::new(200).set_body_json(Self::json(&p, false)),
                None => gone(),
            },
            _ => gone(),
        }
    }
}

async fn moving() -> (MockServer, Mover) {
    let s = MockServer::start().await;
    let hearth = Mover::new();
    Mock::given(wiremock::matchers::any()).respond_with(hearth.clone()).mount(&s).await;
    (s, hearth)
}

/// Maintainer's Transfers sheet (2026-12-21): a PDF moved on Hearth from
/// /To Read to /Science kept coming back as a failed download from its
/// old place ("HTTP 404"), however often it was removed. The device
/// still listed it in /To Read (that folder was never listed again; the
/// server's log shows no listing of it after the move), so each open of
/// it queued a new download from the old path, failed it and showed it.
/// Now the 404 lists the folder again: the stale row goes, the download
/// is let go, and nothing asks for the old path again.
#[tokio::test]
async fn a_file_moved_on_hearth_is_not_fetched_from_where_it_was() {
    let (s, hearth) = moving().await;
    let dir = tempfile::tempdir().unwrap();
    let f = files(dir.path());
    let a = api(&s);
    f.refresh(&a, "/To Read").await.unwrap();
    hearth.place(Some("/Science/c.pdf"));

    let err = f.open(&a, "/To Read/c.pdf", &none).await.unwrap_err();
    assert!(err.to_string().contains(hearth_core_transfers::GONE), "plain words, not HTTP 404: {err}");
    assert_eq!(hearth.fetches(), 1);
    assert!(f.store().entry("/To Read/c.pdf").unwrap().is_none(), "the folder was listed again");
    assert!(
        f.transfers().list().unwrap().iter().all(|t| t.state == TransferState::Cancelled),
        "settled, not a failure left to remove"
    );

    // Asked again (the Files app, the reader): nothing is fetched.
    assert!(f.open(&a, "/To Read/c.pdf", &none).await.is_err());
    f.catch_up(&a).await.unwrap();
    f.transfers().run(&a, Duration::from_secs(5), None, &none).await.unwrap();
    assert_eq!(hearth.fetches(), 1, "no download from the old path again");
}

/// A file kept offline on its own that moved on Hearth is kept where it
/// went (the same file id); one deleted lets its pin go. Its copy goes
/// only when Hearth's listing says the file left, never on a network
/// error.
#[tokio::test]
async fn a_kept_file_follows_its_move_and_a_deleted_one_lets_go() {
    let (s, hearth) = moving().await;
    let dir = tempfile::tempdir().unwrap();
    let f = files(dir.path());
    let a = api(&s);
    f.refresh(&a, "/To Read").await.unwrap();
    f.keep("/To Read/c.pdf", true).unwrap();
    send(&f, &a, None).await;
    let kept = f.copy("/To Read/c.pdf").unwrap().expect("kept");

    // A failed keep download from the old path (as an older version left
    // them, "HTTP 404").
    hearth.place(Some("/Science/c.pdf"));
    let old = f.transfers().download("/To Read/c.pdf", &dir.path().join("x.pdf"), 4, "e2", "keep").unwrap();
    let mut t = transfer(&f, old);
    t.state = TransferState::Failed;
    t.error = "HTTP 404".into();
    f.store().save_transfer(&t).unwrap();

    // Offline: it cannot be settled, and nothing on the device goes.
    let offline = Client::new("http://127.0.0.1:9", &AppId { platform: "ios".into(), build: 1 }).unwrap();
    assert!(f.settle_gone(&offline, true).await.unwrap().is_empty());
    assert!(f.copy_file(&kept).exists());
    assert_eq!(transfer(&f, old).state, TransferState::Failed);
    assert_eq!(f.kept_by("/To Read/c.pdf").unwrap().as_deref(), Some("/To Read/c.pdf"));

    // Catching up heals it.
    f.catch_up(&a).await.unwrap();
    send(&f, &a, None).await;
    assert_eq!(transfer(&f, old).state, TransferState::Cancelled, "the stuck row healed");
    assert_eq!(f.kept_by("/Science/c.pdf").unwrap().as_deref(), Some("/Science/c.pdf"), "kept where it went");
    assert!(f.kept_by("/To Read/c.pdf").unwrap().is_none());
    let c = f.copy("/Science/c.pdf").unwrap().expect("fetched at its new place");
    assert_eq!(std::fs::read(f.copy_file(&c)).unwrap(), b"%PDF");

    // Deleted on Hearth: the pin goes with the listing; nothing comes back.
    hearth.place(None);
    f.catch_up(&a).await.unwrap();
    send(&f, &a, None).await;
    assert!(f.kept_by("/Science/c.pdf").unwrap().is_none());
    assert!(f.transfers().list().unwrap().iter().all(|t| t.state != TransferState::Failed));
}

/// A kept file's download the person removed is not queued again by the
/// next catch-up, unless the file changes on Hearth or they keep it
/// again.
#[tokio::test]
async fn a_removed_keep_download_stays_removed() {
    let hearth = OneFile::new("e1", b"hello");
    let s = MockServer::start().await;
    Mock::given(wiremock::matchers::any()).respond_with(hearth.clone()).mount(&s).await;
    let dir = tempfile::tempdir().unwrap();
    let f = files(dir.path());
    let a = api(&s);
    f.refresh(&a, "/").await.unwrap();
    f.keep("/a.txt", true).unwrap();
    let queued = || f.transfers().list().unwrap().into_iter().filter(|t| t.state == TransferState::Queued).count();
    let id = f.transfers().list().unwrap()[0].id;
    f.cancel(id).unwrap();
    f.catch_up(&a).await.unwrap();
    assert_eq!(queued(), 0, "removed stays removed");
    hearth.change("e2", b"newer");
    f.catch_up(&a).await.unwrap();
    assert_eq!(queued(), 1, "a new version is fetched");
    let id = f.transfers().list().unwrap().into_iter().find(|t| t.state == TransferState::Queued).unwrap().id;
    f.cancel(id).unwrap();
    f.keep("/a.txt", true).unwrap();
    assert_eq!(queued(), 1, "asked for again");
}

/// A Hearth whose moves answer `status` until it is told otherwise.
async fn hearth_moving(status: Arc<Mutex<u16>>) -> MockServer {
    let s = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/files/list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(listing("/", &[item("/a.txt", false, "e1")])))
        .mount(&s)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v1/files/stat"))
        .and(query_param("path", "/b.txt"))
        .respond_with(ResponseTemplate::new(200).set_body_json(item("/b.txt", false, "e2")))
        .mount(&s)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/v1/files/move"))
        .respond_with(move |_: &Request| match *status.lock().unwrap() {
            200 => ResponseTemplate::new(200).set_body_json(item("/b.txt", false, "e2")),
            n => ResponseTemplate::new(n)
                .set_body_json(serde_json::json!({"status": n, "code": "x", "message": "Hearth said no"})),
        })
        .mount(&s)
        .await;
    s
}

/// A change made offline meets a Hearth that cannot answer now (it is
/// busy, or something behind it is down): the change waits and goes
/// later. It was marked refused, and could then only be dropped.
#[tokio::test]
async fn a_change_waits_while_hearth_cannot_take_it() {
    let status = Arc::new(Mutex::new(500));
    let s = hearth_moving(status.clone()).await;
    let dir = tempfile::tempdir().unwrap();
    let f = files(dir.path());
    f.refresh(&api(&s), "/").await.unwrap();
    let offline = Client::new("http://127.0.0.1:9", &AppId { platform: "ios".into(), build: 1 }).unwrap();
    f.rename(&offline, "/a.txt", "b.txt").await.unwrap();
    for n in [500, 429] {
        *status.lock().unwrap() = n;
        f.send_pending(&api(&s)).await.unwrap();
        let left = f.pending().unwrap();
        assert_eq!(left.len(), 1);
        assert!(!left[0].refused, "{n}: {}", left[0].error);
    }
    *status.lock().unwrap() = 200;
    f.send_pending(&api(&s)).await.unwrap();
    assert!(f.pending().unwrap().is_empty());
}

/// A move Hearth made whose answer was lost is sent again: Hearth no
/// longer has the file at its old place and has it at the new one, which
/// is the move done, not one refused.
#[tokio::test]
async fn a_move_whose_answer_was_lost_is_done() {
    let s = hearth_moving(Arc::new(Mutex::new(404))).await;
    let dir = tempfile::tempdir().unwrap();
    let f = files(dir.path());
    f.refresh(&api(&s), "/").await.unwrap();
    let offline = Client::new("http://127.0.0.1:9", &AppId { platform: "ios".into(), build: 1 }).unwrap();
    f.rename(&offline, "/a.txt", "b.txt").await.unwrap();
    f.send_pending(&api(&s)).await.unwrap();
    assert!(f.pending().unwrap().is_empty(), "{:?}", f.pending().unwrap());
    assert_eq!(f.entry("/b.txt").unwrap().unwrap().etag, "e2");
}

/// An edit waits to be sent while its file is renamed on the device: it
/// goes to the file under its new name and version (Hearth gives a moved
/// file a new one). It was sent to the old name and met "changed".
#[tokio::test]
async fn a_waiting_edit_follows_its_file_when_renamed() {
    for online in [true, false] {
        let s = hearth_moving(Arc::new(Mutex::new(200))).await;
        let dir = tempfile::tempdir().unwrap();
        let f = files(dir.path());
        f.refresh(&api(&s), "/").await.unwrap();
        let new = dir.path().join("edited");
        std::fs::write(&new, b"mine").unwrap();
        let id = f.save_edit("/a.txt", &new).unwrap();
        if online {
            f.rename(&api(&s), "/a.txt", "b.txt").await.unwrap();
        } else {
            let offline = Client::new("http://127.0.0.1:9", &AppId { platform: "ios".into(), build: 1 }).unwrap();
            f.rename(&offline, "/a.txt", "b.txt").await.unwrap();
            f.send_pending(&api(&s)).await.unwrap();
        }
        let t = f.store().transfer(id).unwrap().unwrap();
        assert_eq!((t.remote.as_str(), t.base_etag.as_str()), ("/b.txt", "e2"), "online {online}");
    }
}
