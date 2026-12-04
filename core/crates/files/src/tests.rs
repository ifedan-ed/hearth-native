//! Files against a fake Hearth: listing with the validator, changes made
//! offline and sent later, roles, keeping a folder offline and opening.

use super::*;
use hearth_core_api::{AppId, Client};
use hearth_core_store::TransferState;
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
    let t = Arc::new(Transfers::new(store.clone(), dir.into(), "Phone".into()));
    Files::new(store, t, dir.into())
}

fn api(s: &MockServer) -> Client {
    Client::new(&s.uri(), &AppId { platform: "ios".into(), build: 1 }).unwrap()
}

fn none(_: &hearth_core_transfers::Moving) {}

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
