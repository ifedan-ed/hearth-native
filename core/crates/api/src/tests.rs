//! The transport against a stand-in server: headers sent, errors mapped,
//! answers read with members the document does not know.

use super::*;
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn app() -> AppId {
    AppId { platform: "ios".into(), build: 7 }
}

#[tokio::test]
async fn sends_app_headers_and_token() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/files/list"))
        .and(query_param("path", "/Docs"))
        .and(header("X-Hearth-Client", "app"))
        .and(header("X-Hearth-App", "ios/7"))
        .and(header("Authorization", "Bearer t1"))
        .respond_with(ResponseTemplate::new(200).insert_header("X-Hearth-API", "1").set_body_json(serde_json::json!({
            "folder": {"id": 1, "path": "/Docs", "name": "Docs", "isDir": true, "size": 0, "mtime": "2026-11-28T00:00:00Z",
                       "etag": "e", "mime": "", "permissions": 31, "favourite": false, "tags": [], "comments": 0, "preview": false},
            "children": [],
            "quota": {"used": 1, "total": 2},
            // A member a later server adds: read past, never an error.
            "somethingNew": {"x": 1}
        })))
        .mount(&server)
        .await;
    let c = Client::new(&server.uri(), &app()).unwrap();
    c.set_token(Some("t1".into()));
    let Conditional::Fresh { body: out, .. } = c.files_list(Some("/Docs"), None, None).await.unwrap() else { panic!() };
    assert_eq!(out.folder.name, "Docs");
    assert!(out.folder.is_dir);
    assert_eq!(c.server_api(), 1);
}

#[tokio::test]
async fn maps_errors() {
    let server = MockServer::start().await;
    let problem = |status: u16, code: &str| {
        ResponseTemplate::new(status).set_body_json(serde_json::json!({"status": status, "code": code, "message": "m"}))
    };
    Mock::given(path("/api/v1/auth/me")).respond_with(problem(401, "unauthorized")).mount(&server).await;
    Mock::given(path("/api/v1/auth/signin")).respond_with(problem(401, "bad_credentials")).mount(&server).await;
    Mock::given(path("/api/v1/files/list")).respond_with(problem(426, "app_update_required")).mount(&server).await;
    let c = Client::new(&server.uri(), &app()).unwrap();
    assert_eq!(c.me().await.unwrap_err(), Error::SignedOut);
    let wrong = c.signin(&types::SigninInputBody { login: "a".into(), password: "b".into() }).await.unwrap_err();
    assert!(matches!(wrong, Error::Api { status: 401, ref code, .. } if code == "bad_credentials"));
    assert_eq!(c.files_list(None, None, None).await.unwrap_err(), Error::UpdateRequired);
}

#[tokio::test]
async fn unreachable_is_offline() {
    // A port nothing listens on.
    let c = Client::new("http://127.0.0.1:9", &app()).unwrap();
    assert_eq!(c.me().await.unwrap_err(), Error::Offline);
}

#[test]
fn segment_encodes_one_path_part() {
    assert_eq!(segment("a b/c"), "a%20b%2Fc");
}

#[tokio::test]
async fn a_validator_answers_not_modified_and_raw_requests_are_complete() {
    let server = MockServer::start().await;
    Mock::given(path("/api/v1/files/list"))
        .and(header("If-None-Match", "\"v\""))
        .respond_with(ResponseTemplate::new(304))
        .mount(&server)
        .await;
    let c = Client::new(&server.uri(), &app()).unwrap();
    c.set_token(Some("t1".into()));
    assert_eq!(c.files_list(Some("/"), Some("\"v\""), None).await.unwrap(), Conditional::NotModified);
    let r = c.files_upload_request(Some("/a b.txt"), None, Some(false), Some("\"e\""));
    assert_eq!(r.method, "PUT");
    assert!(r.url.ends_with("/api/v1/files/content?path=%2Fa+b.txt&overwrite=false"), "{}", r.url);
    for h in [("Authorization", "Bearer t1"), ("If-Match", "\"e\""), ("X-Hearth-App", "ios/7")] {
        assert!(r.headers.contains(&(h.0.to_string(), h.1.to_string())), "{h:?}");
    }
}

#[test]
fn a_wildcard_keeps_its_slashes() {
    // `{path...}` (Go's rest of the path): each part encoded, the slashes kept.
    assert_eq!(segments("android/hearth 1.3.0-9.apk"), "android/hearth%201.3.0-9.apk");
    assert_eq!(segment("android/x"), "android%2Fx");
}
