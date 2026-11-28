//! Listing a folder into the cache.

use super::*;
use hearth_core_api::AppId;
use wiremock::matchers::{path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn item(p: &str, dir: bool) -> serde_json::Value {
    serde_json::json!({"id": 3, "path": p, "name": p.rsplit('/').next().unwrap(), "isDir": dir, "size": 10,
        "mtime": "2026-11-28T10:00:00.5+01:00", "etag": "e", "mime": "text/plain", "permissions": 31,
        "favourite": true, "tags": [], "comments": 0, "preview": true, "shared": "public"})
}

#[tokio::test]
async fn refresh_fills_the_cache_once() {
    let s = MockServer::start().await;
    Mock::given(path("/api/v1/files/list"))
        .and(query_param("path", "/Docs"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "folder": item("/Docs", true), "children": [item("/Docs/b.txt", false), item("/Docs/A", true)],
            "quota": {"used": 1, "limit": 2}})))
        .mount(&s)
        .await;
    let api = Client::new(&s.uri(), &AppId { platform: "ios".into(), build: 1 }).unwrap();
    let files = Files::new(Arc::new(Store::in_memory().unwrap()));
    assert!(!files.listed("/Docs/").unwrap());
    assert!(files.refresh(&api, "/Docs/").await.unwrap());
    assert!(!files.refresh(&api, "Docs").await.unwrap(), "the same listing again is no change");
    let rows = files.page("/Docs", 0, 10).unwrap();
    assert_eq!(rows.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["A", "b.txt"]);
    assert_eq!(rows[1].mtime_ms, 1_795_856_400_500);
    assert_eq!(rows[1].shared, "public");
    assert!(files.listed("/Docs").unwrap());
}

#[test]
fn paths_have_one_form() {
    assert_eq!(normal(""), "/");
    assert_eq!(normal("/"), "/");
    assert_eq!(normal("Docs/"), "/Docs");
}
