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
    let r = c.files_upload_request(Some("/a b.txt"), None, None, Some(false), Some("\"e\""));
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

/// The front's page while Hearth restarts: no JSON, Retry-After as Nginx's.
fn restarting(status: u16) -> ResponseTemplate {
    ResponseTemplate::new(status)
        .insert_header("Content-Type", "text/html; charset=utf-8")
        .insert_header("Retry-After", "30")
        .set_body_string("<html>Back in a minute.</html>")
}

/// A call made while Hearth restarts waits for it: two front pages, then
/// Hearth's answer, which the call returns.
#[tokio::test]
async fn a_restart_is_waited_through() {
    let server = MockServer::start().await;
    Mock::given(path("/api/v1/auth/me")).respond_with(restarting(503)).up_to_n_times(1).mount(&server).await;
    Mock::given(path("/api/v1/auth/me")).respond_with(restarting(502)).up_to_n_times(1).mount(&server).await;
    Mock::given(path("/api/v1/auth/me"))
        .respond_with(
            ResponseTemplate::new(401)
                .set_body_json(serde_json::json!({"status": 401, "code": "unauthorized", "message": "m"})),
        )
        .mount(&server)
        .await;
    let c = Client::new(&server.uri(), &app()).unwrap();
    assert_eq!(c.me().await.unwrap_err(), Error::SignedOut);
    assert_eq!(server.received_requests().await.unwrap().len(), 3);
}

/// A front that keeps answering for Hearth is given up after every wait:
/// the call's error is that answer's status, as before.
#[tokio::test]
async fn a_server_that_stays_down_is_said() {
    let server = MockServer::start().await;
    Mock::given(path("/api/v1/auth/me")).respond_with(restarting(503)).mount(&server).await;
    let c = Client::new(&server.uri(), &app()).unwrap();
    assert!(matches!(c.me().await.unwrap_err(), Error::Api { status: 503, .. }));
    assert_eq!(server.received_requests().await.unwrap().len(), 1 + RESTART_WAITS.len());
}

/// Hearth's own 5xx (its JSON words) is its answer: sent once.
#[tokio::test]
async fn hearths_own_failure_is_not_repeated() {
    let server = MockServer::start().await;
    Mock::given(path("/api/v1/auth/me"))
        .respond_with(
            ResponseTemplate::new(503)
                .set_body_json(serde_json::json!({"status": 503, "code": "unavailable", "message": "busy"})),
        )
        .mount(&server)
        .await;
    let c = Client::new(&server.uri(), &app()).unwrap();
    let e = c.me().await.unwrap_err();
    assert!(matches!(e, Error::Api { status: 503, ref code, .. } if code == "unavailable"), "{e:?}");
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

/// Which answers are the front's: 502 and 503 for any call, 504 only for
/// one that may be repeated; never one with Hearth's JSON, never a 500.
#[test]
fn the_fronts_answers() {
    use reqwest::Method;
    let page = Some("text/html");
    assert!(front_answered(&Method::POST, 502, page));
    assert!(front_answered(&Method::POST, 503, None));
    assert!(front_answered(&Method::GET, 504, page));
    assert!(!front_answered(&Method::POST, 504, page));
    assert!(!front_answered(&Method::GET, 500, page));
    assert!(!front_answered(&Method::GET, 503, Some("application/json")));
    assert!(!front_answered(&Method::GET, 502, Some("application/problem+json")));
    assert!(!front_answered(&Method::GET, 404, page));
}

/// A Copilot question sent while Hearth restarts: the stream opens once
/// Hearth is back.
#[tokio::test]
async fn a_stream_opens_after_a_restart() {
    let server = MockServer::start().await;
    Mock::given(path("/api/v1/copilot/send")).respond_with(restarting(503)).up_to_n_times(2).mount(&server).await;
    Mock::given(path("/api/v1/copilot/send"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("Content-Type", "text/event-stream")
                .set_body_string("event: done\ndata: {}\n\n"),
        )
        .mount(&server)
        .await;
    let c = Client::new(&server.uri(), &app()).unwrap();
    let mut s = c
        .open_stream(reqwest::Method::POST, "copilot/send", &[], &[], Some(serde_json::json!({"text": "q"})))
        .await
        .unwrap();
    assert_eq!(s.next().await.unwrap().kind, "done");
    assert_eq!(server.received_requests().await.unwrap().len(), 3);
}

/// A file somebody waits for is given up once Hearth is silent, as not
/// reached: it is asked for again, rather than waited for for an hour.
#[tokio::test]
async fn a_silent_fetch_ends_as_not_reached() {
    let server = MockServer::start().await;
    let late = ResponseTemplate::new(200).set_body_bytes(vec![1u8; 8]).set_delay(Duration::from_secs(20));
    Mock::given(method("GET")).respond_with(late).mount(&server).await;
    let c = Client::new(&server.uri(), &app()).unwrap();
    let dest = std::env::temp_dir().join(format!("hearth-silent-{}", std::process::id()));
    let t = std::time::Instant::now();
    let got = c.fetch_to_within(&c.talk_attachment_request(1, 7), &dest, Duration::from_millis(200)).await;
    assert_eq!(got.unwrap_err(), Error::Offline);
    assert!(t.elapsed() < Duration::from_secs(10), "it waited {:?}", t.elapsed());
    assert!(!dest.exists(), "nothing came, nothing is written");
}
