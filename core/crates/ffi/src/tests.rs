//! The interface as an app uses it: sign in, list, sign out, against a
//! stand-in Hearth, with the app's secret store and observer in memory.

use super::*;
use std::collections::HashMap;
use std::time::Duration;
use wiremock::matchers::path;
use wiremock::{Mock, MockServer, ResponseTemplate};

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

#[derive(Default)]
struct Seen(Mutex<Vec<String>>);
impl CoreObserver for Seen {
    fn folder_changed(&self, p: String) {
        self.0.lock().unwrap().push(p);
    }
    fn signed_out(&self) {
        self.0.lock().unwrap().push("signed out".into());
    }
    fn wiped(&self) {
        self.0.lock().unwrap().push("wiped".into());
    }
    fn transfers_changed(&self) {}
    fn transfer_progress(&self, _: i64, _: i64, _: i64, _: i64) {}
    fn transfer_notice(&self, _: String) {}
}

fn item(p: &str, dir: bool) -> serde_json::Value {
    serde_json::json!({"id": 1, "path": p, "name": p.rsplit('/').next().unwrap(), "isDir": dir, "size": 1,
        "mtime": "2026-11-28T10:00:00Z", "etag": "e", "mime": "", "permissions": 31, "favourite": false,
        "tags": [], "comments": 0, "preview": false})
}

#[tokio::test]
async fn sign_in_list_and_lose_the_session() {
    let s = MockServer::start().await;
    Mock::given(path("/api/v1/auth/signin"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
        "signedIn": true, "apps": [], "unread": 0, "mailUnread": 0, "confirmed": false, "copilot": false,
        "token": "t", "user": {"id": 7, "username": "ada"}})))
        .mount(&s)
        .await;
    Mock::given(path("/api/v1/files/list")).respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
        "folder": item("/", true), "children": [item("/Notes", true), item("/a.txt", false)], "quota": {"used": 0, "limit": 0}})))
        .up_to_n_times(1).mount(&s).await;
    let dir = tempfile::tempdir().unwrap();
    let seen = Arc::new(Seen::default());
    let config = CoreConfig {
        origin: s.uri(),
        data_dir: dir.path().display().to_string(),
        platform: "android".into(),
        build: 1,
        version: "0.1.0".into(),
        device_name: "Test".into(),
    };
    let secrets = Arc::new(Mem::default());
    let h = Hearth::new(config, secrets.clone(), seen.clone()).unwrap();
    assert!(h.restore_kept().unwrap().is_none(), "nothing kept yet");
    assert!(matches!(h.restore().await.unwrap(), Restored { account: None, .. }));
    let SignInStep::SignedIn { account } = h.sign_in("ada".into(), "pw".into()).await.unwrap() else { panic!() };
    assert_eq!((account.user_id, account.display_name.as_str()), (7, "ada"));
    assert!(h.refresh_folder("/".into()).await.unwrap());
    assert_eq!(h.folder_count("/".into()).unwrap(), 2);
    assert_eq!(h.folder_page("/".into(), FileSort::BY_NAME, 0, 1).unwrap()[0].name, "Notes");
    assert!(dir.path().join("account-7.sqlite").exists());

    // A new process: the kept session opens the cache without asking
    // Hearth (the same server: a kept session is only its own Hearth's).
    let config2 = CoreConfig {
        origin: s.uri(),
        data_dir: dir.path().display().to_string(),
        platform: "android".into(),
        build: 1,
        version: "0.1.0".into(),
        device_name: "Test".into(),
    };
    let h2 = Hearth::new(config2, secrets.clone(), Arc::new(Seen::default())).unwrap();
    let kept = h2.restore_kept().unwrap().expect("the kept account");
    assert_eq!(kept.user_id, 7);
    assert_eq!(h2.account().map(|a| a.user_id), Some(7));
    assert_eq!(h2.folder_count("/".into()).unwrap(), 2);
    drop(h2);

    // The next listing finds the session gone.
    Mock::given(path("/api/v1/files/list"))
        .respond_with(
            ResponseTemplate::new(401)
                .set_body_json(serde_json::json!({"status": 401, "code": "unauthorized", "message": "x"})),
        )
        .mount(&s)
        .await;
    assert!(matches!(h.refresh_folder("/".into()).await, Err(CoreError::SignedOut)));
    assert_eq!(*seen.0.lock().unwrap(), ["/", "signed out"]);
    assert!(!dir.path().join("account-7.sqlite").exists(), "the cache goes with the session");
    assert!(h.account().is_none());
}

/// A 401 `device_wiped` (Hearth's remote wipe): the session, the store
/// and the account's folder go, the app hears `wiped` (not `signed out`),
/// and a start after it finds nothing.
#[tokio::test]
async fn a_wiped_device_keeps_nothing() {
    let s = MockServer::start().await;
    Mock::given(path("/api/v1/auth/signin"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
        "signedIn": true, "apps": [], "unread": 0, "mailUnread": 0, "confirmed": false, "copilot": false,
        "token": "t", "user": {"id": 7, "username": "ada"}})))
        .mount(&s)
        .await;
    Mock::given(path("/api/v1/files/list"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
        "folder": item("/", true), "children": [item("/a.txt", false)], "quota": {"used": 0, "limit": 0}})))
        .up_to_n_times(1)
        .mount(&s)
        .await;
    let dir = tempfile::tempdir().unwrap();
    let seen = Arc::new(Seen::default());
    let config = || CoreConfig {
        origin: s.uri(),
        data_dir: dir.path().display().to_string(),
        platform: "android".into(),
        build: 1,
        version: "0.1.0".into(),
        device_name: "Test".into(),
    };
    let secrets = Arc::new(Mem::default());
    let h = Hearth::new(config(), secrets.clone(), seen.clone()).unwrap();
    h.sign_in("ada".into(), "pw".into()).await.unwrap();
    assert!(h.refresh_folder("/".into()).await.unwrap());
    assert!(dir.path().join("account-7.sqlite").exists());

    Mock::given(path("/api/v1/files/list"))
        .respond_with(
            ResponseTemplate::new(401)
                .set_body_json(serde_json::json!({"status": 401, "code": "device_wiped", "message": "wiped"})),
        )
        .mount(&s)
        .await;
    assert!(matches!(h.refresh_folder("/".into()).await, Err(CoreError::Wiped)));
    assert_eq!(seen.0.lock().unwrap().last().map(String::as_str), Some("wiped"));
    assert!(!seen.0.lock().unwrap().iter().any(|e| e == "signed out"));
    assert!(
        std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .all(|f| !f.file_name().to_string_lossy().starts_with("account-"))
    );
    assert!(h.account().is_none());
    assert!(!secrets.0.lock().unwrap().contains_key("session"), "the session goes");
    assert!(!secrets.0.lock().unwrap().contains_key("account"), "the kept account goes");

    // A start after the wipe: nothing kept, signed out.
    let h2 = Hearth::new(config(), secrets.clone(), Arc::new(Seen::default())).unwrap();
    assert!(h2.restore_kept().unwrap().is_none());
}

/// Talk's keys (kept by an earlier run of the app) leave the secret store
/// with the session, also when Talk was never opened in this process: at
/// the person's sign-out, at a 401 found by a call, and at a 401 found by
/// the start's check.
#[tokio::test]
async fn talks_keys_go_with_the_session_when_talk_was_never_opened() {
    let s = MockServer::start().await;
    Mock::given(path("/api/v1/auth/signin"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
        "signedIn": true, "apps": [], "unread": 0, "mailUnread": 0, "confirmed": false, "copilot": false,
        "token": "t", "user": {"id": 7, "username": "ada"}})))
        .mount(&s)
        .await;
    let gone = ResponseTemplate::new(401)
        .set_body_json(serde_json::json!({"status": 401, "code": "unauthorized", "message": "x"}));
    Mock::given(path("/api/v1/files/list")).respond_with(gone.clone()).mount(&s).await;
    Mock::given(path("/api/v1/auth/me")).respond_with(gone).mount(&s).await;
    let dir = tempfile::tempdir().unwrap();
    let config = || CoreConfig {
        origin: s.uri(),
        data_dir: dir.path().display().to_string(),
        platform: "android".into(),
        build: 1,
        version: "0.1.0".into(),
        device_name: "Test".into(),
    };
    let secrets = Arc::new(Mem::default());
    const KEYS: [&str; 3] = ["talk.unlock.7", "talk.tag.7", "talk.device.7"];
    let keep = || KEYS.iter().for_each(|k| secrets.set(k.to_string(), "kept".into()));
    let kept = || KEYS.iter().filter(|k| secrets.get(k.to_string()).is_some()).count();

    // The person signs out.
    let h = Hearth::new(config(), secrets.clone(), Arc::new(Seen::default())).unwrap();
    h.sign_in("ada".into(), "pw".into()).await.unwrap();
    keep();
    h.sign_out().await;
    assert_eq!(kept(), 0, "after the person's sign-out");

    // Hearth ends the session, found by a call.
    h.sign_in("ada".into(), "pw".into()).await.unwrap();
    keep();
    assert!(matches!(h.refresh_folder("/".into()).await, Err(CoreError::SignedOut)));
    assert_eq!(kept(), 0, "after a call's 401");

    // Hearth ended it while the app was closed, found by the start's check
    // of a core that opened nothing yet.
    h.sign_in("ada".into(), "pw".into()).await.unwrap();
    keep();
    drop(h);
    let h2 = Hearth::new(config(), secrets.clone(), Arc::new(Seen::default())).unwrap();
    assert!(matches!(h2.restore().await.unwrap(), Restored { account: None, .. }));
    assert_eq!(kept(), 0, "after the start's 401");
    // Another person's keys were never this session's to remove.
    secrets.set("talk.unlock.8".into(), "other".into());
    h2.sign_in("ada".into(), "pw".into()).await.unwrap();
    h2.sign_out().await;
    assert!(secrets.get("talk.unlock.8".into()).is_some());
}

/// Two people sign in after each other on one device: a Hearth that gives
/// the first (id 7) the token `one` and the second (id 8) `two`.
async fn two_people(s: &MockServer) {
    for (token, id, name) in [("one", 7, "ada"), ("two", 8, "bob")] {
        Mock::given(path("/api/v1/auth/signin"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "signedIn": true, "apps": [], "unread": 0, "mailUnread": 0, "confirmed": false, "copilot": false,
            "token": token, "user": {"id": id, "username": name}})))
            .up_to_n_times(1)
            .mount(s)
            .await;
    }
    Mock::given(path("/api/v1/auth/signout")).respond_with(ResponseTemplate::new(204)).mount(s).await;
}

/// A process over the device's data folder and secret store.
fn process(s: &MockServer, dir: &std::path::Path, secrets: &Arc<Mem>, seen: &Arc<Seen>) -> Arc<Hearth> {
    let config = CoreConfig {
        origin: s.uri(),
        data_dir: dir.display().to_string(),
        platform: "ios".into(),
        build: 1,
        version: "0.1.0".into(),
        device_name: "Test".into(),
    };
    Hearth::new(config, secrets.clone(), seen.clone()).unwrap()
}

/// Hearth's refusal of a session that ended.
fn ended() -> ResponseTemplate {
    ResponseTemplate::new(401)
        .set_body_json(serde_json::json!({"status": 401, "code": "unauthorized", "message": "x"}))
}

/// Uploads one person queued, still being sent as they sign out, are never
/// sent as the person who signs in next.
#[tokio::test(flavor = "multi_thread")]
async fn one_persons_uploads_never_go_as_the_next() {
    let s = MockServer::start().await;
    two_people(&s).await;
    Mock::given(wiremock::matchers::method("PUT"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(item("/x.txt", false)).set_delay(Duration::from_millis(600)),
        )
        .mount(&s)
        .await;
    let (dir, mine) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let h = process(&s, dir.path(), &Default::default(), &Default::default());
    h.sign_in("ada".into(), "pw".into()).await.unwrap();
    // More than go at once, so some are begun after the change of person.
    for i in 0..12 {
        let f = mine.path().join(format!("{i}.txt"));
        std::fs::write(&f, "ada's").unwrap();
        h.upload(f.display().to_string(), false, "/".into(), format!("{i}.txt"), false).unwrap();
    }
    let run = tokio::spawn({
        let h = h.clone();
        async move { h.run_transfers(20_000, None).await }
    });
    tokio::time::sleep(Duration::from_millis(200)).await;
    h.sign_out().await;
    h.sign_in("bob".into(), "pw".into()).await.unwrap();
    let _ = run.await.unwrap();
    let puts: Vec<_> = s.received_requests().await.unwrap().into_iter().filter(|r| r.method.as_str() == "PUT").collect();
    assert!(!puts.is_empty(), "the first went");
    let as_bob = puts.iter().filter(|r| r.headers.get("authorization").is_some_and(|v| v == "Bearer two")).count();
    assert_eq!(as_bob, 0, "ada's files sent as bob");
    assert_eq!(h.account().map(|a| a.user_id), Some(8));
}

/// Hearth's word that the first person's session is over, coming when the
/// next has signed in, does not sign the next one out.
#[tokio::test(flavor = "multi_thread")]
async fn a_late_refusal_of_one_person_leaves_the_next_signed_in() {
    let s = MockServer::start().await;
    two_people(&s).await;
    Mock::given(path("/api/v1/files/list"))
        .respond_with(ended().set_delay(Duration::from_millis(600)))
        .mount(&s)
        .await;
    let dir = tempfile::tempdir().unwrap();
    let (secrets, seen) = (Arc::new(Mem::default()), Arc::new(Seen::default()));
    let h = process(&s, dir.path(), &secrets, &seen);
    h.sign_in("ada".into(), "pw".into()).await.unwrap();
    let late = tokio::spawn({
        let h = h.clone();
        async move { h.refresh_folder("/".into()).await }
    });
    tokio::time::sleep(Duration::from_millis(200)).await;
    h.sign_out().await;
    h.sign_in("bob".into(), "pw".into()).await.unwrap();
    assert!(late.await.unwrap().is_err());
    assert_eq!(h.account().map(|a| a.user_id), Some(8), "bob is still signed in");
    assert_eq!(secrets.get("session".into()).as_deref(), Some("two"));
    assert!(dir.path().join("account-8.sqlite").exists(), "and has what is on the device");
    assert!(seen.0.lock().unwrap().is_empty(), "the app is told nothing");
}

/// The Files extension, a process of its own that still holds the first
/// person's session, hears that it is over after the next signed in: what
/// the next keeps on the device stays.
#[tokio::test]
async fn another_process_of_one_person_leaves_the_next_signed_in() {
    let s = MockServer::start().await;
    two_people(&s).await;
    Mock::given(path("/api/v1/files/list")).respond_with(ended()).mount(&s).await;
    let dir = tempfile::tempdir().unwrap();
    let secrets = Arc::new(Mem::default());
    let app = process(&s, dir.path(), &secrets, &Default::default());
    app.sign_in("ada".into(), "pw".into()).await.unwrap();
    let extension = process(&s, dir.path(), &secrets, &Default::default());
    assert_eq!(extension.restore_kept().unwrap().map(|a| a.user_id), Some(7));
    app.sign_out().await;
    app.sign_in("bob".into(), "pw".into()).await.unwrap();
    secrets.set("talk.unlock.8".into(), "bob's".into());
    assert!(matches!(extension.refresh_folder("/".into()).await, Err(CoreError::SignedOut)));
    assert!(extension.account().is_none(), "the extension's own session is over");
    assert_eq!(secrets.get("session".into()).as_deref(), Some("two"), "bob's session stays");
    assert!(secrets.get("account".into()).is_some_and(|a| a.contains("bob")));
    assert!(secrets.get("talk.unlock.8".into()).is_some());
    assert!(dir.path().join("account-8.sqlite").exists(), "and bob's store");
}

/// The start's check of the kept session, answered after the person signed
/// out, brings nothing of theirs back.
#[tokio::test(flavor = "multi_thread")]
async fn a_late_check_does_not_undo_a_sign_out() {
    let s = MockServer::start().await;
    two_people(&s).await;
    Mock::given(path("/api/v1/auth/me"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({
                "signedIn": true, "apps": [], "unread": 0, "mailUnread": 0, "confirmed": false, "copilot": false,
                "user": {"id": 7, "username": "ada"}}))
                .set_delay(Duration::from_millis(600)),
        )
        .mount(&s)
        .await;
    let dir = tempfile::tempdir().unwrap();
    let secrets = Arc::new(Mem::default());
    process(&s, dir.path(), &secrets, &Default::default()).sign_in("ada".into(), "pw".into()).await.unwrap();
    let h = process(&s, dir.path(), &secrets, &Default::default());
    assert!(h.restore_kept().unwrap().is_some());
    let check = tokio::spawn({
        let h = h.clone();
        async move { h.restore().await }
    });
    tokio::time::sleep(Duration::from_millis(200)).await;
    h.sign_out().await;
    assert!(!matches!(check.await.unwrap(), Ok(Restored { account: Some(_), .. })), "ada is not signed in again");
    assert!(h.account().is_none());
    assert!(secrets.get("account".into()).is_none(), "nothing of ada is kept");
    assert!(!dir.path().join("account-7.sqlite").exists());
}

/// Wiped while the app was closed: the start's check with Hearth answers
/// `device_wiped`, and the core deletes the kept cache and tells the app.
#[tokio::test]
async fn a_start_after_a_wipe_deletes_the_cache() {
    let s = MockServer::start().await;
    Mock::given(path("/api/v1/auth/signin"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
        "signedIn": true, "apps": [], "unread": 0, "mailUnread": 0, "confirmed": false, "copilot": false,
        "token": "t", "user": {"id": 7, "username": "ada"}})))
        .mount(&s)
        .await;
    Mock::given(path("/api/v1/auth/me"))
        .respond_with(
            ResponseTemplate::new(401)
                .set_body_json(serde_json::json!({"status": 401, "code": "device_wiped", "message": "wiped"})),
        )
        .mount(&s)
        .await;
    let dir = tempfile::tempdir().unwrap();
    let config = || CoreConfig {
        origin: s.uri(),
        data_dir: dir.path().display().to_string(),
        platform: "android".into(),
        build: 1,
        version: "0.1.0".into(),
        device_name: "Test".into(),
    };
    let secrets = Arc::new(Mem::default());
    let h = Hearth::new(config(), secrets.clone(), Arc::new(Seen::default())).unwrap();
    h.sign_in("ada".into(), "pw".into()).await.unwrap();
    drop(h);
    let seen = Arc::new(Seen::default());
    let h2 = Hearth::new(config(), secrets.clone(), seen.clone()).unwrap();
    assert!(matches!(h2.restore().await.unwrap(), Restored { account: None, .. }));
    assert_eq!(*seen.0.lock().unwrap(), ["wiped"]);
    assert!(
        std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .all(|f| !f.file_name().to_string_lossy().starts_with("account-"))
    );
    assert!(!secrets.0.lock().unwrap().contains_key("session"));
}

/// A push token for notifications goes to Hearth as an alert token of
/// this platform, with no environment from Android.
#[tokio::test]
async fn a_push_token_is_registered_for_notifications() {
    use wiremock::matchers::{body_json, method};
    let s = MockServer::start().await;
    Mock::given(path("/api/v1/auth/signin"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
        "signedIn": true, "apps": [], "unread": 0, "mailUnread": 0, "confirmed": false, "copilot": false,
        "token": "t", "user": {"id": 7, "username": "ada"}})))
        .mount(&s)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/v1/push/devices"))
        .and(body_json(
            serde_json::json!({"platform": "android", "kind": "alert", "token": "fcm-token-of-twenty-chars-or-more"}),
        ))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&s)
        .await;
    let dir = tempfile::tempdir().unwrap();
    let config = CoreConfig {
        origin: s.uri(),
        data_dir: dir.path().display().to_string(),
        platform: "android".into(),
        build: 17,
        version: "1.6.0".into(),
        device_name: "Test".into(),
    };
    let h = Hearth::new(config, Arc::new(Mem::default()), Arc::new(Seen::default())).unwrap();
    h.sign_in("ada".into(), "pw".into()).await.unwrap();
    h.register_push("fcm-token-of-twenty-chars-or-more".into(), None).await.unwrap();
}

/// Report a problem: the app's platform (iPadOS as `ios`), version and
/// build go with the device's kind and the text, as Hearth's
/// apps-native-report takes them; the report's id comes back.
#[tokio::test]
async fn a_problem_report_goes_to_hearth() {
    use wiremock::matchers::{body_json, method};
    let s = MockServer::start().await;
    Mock::given(path("/api/v1/auth/signin"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
        "signedIn": true, "apps": [], "unread": 0, "mailUnread": 0, "confirmed": false, "copilot": false,
        "token": "t", "user": {"id": 7, "username": "ada"}})))
        .mount(&s)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/v1/apps/native/reports"))
        .and(body_json(serde_json::json!({"platform": "ios", "version": "1.5.1", "build": 14,
            "device": "iPad", "text": "files enumerate: core Offline"})))
        .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({"id": 3})))
        .expect(1)
        .mount(&s)
        .await;
    let dir = tempfile::tempdir().unwrap();
    let config = CoreConfig {
        origin: s.uri(),
        data_dir: dir.path().display().to_string(),
        platform: "ipados".into(),
        build: 14,
        version: "1.5.1".into(),
        device_name: "Test".into(),
    };
    let h = Hearth::new(config, Arc::new(Mem::default()), Arc::new(Seen::default())).unwrap();
    h.sign_in("ada".into(), "pw".into()).await.unwrap();
    let id = h.send_report("iPad".into(), "files enumerate: core Offline".into()).await.unwrap();
    assert_eq!(id, 3);
}

/// A refusal a person can act on keeps Hearth's words; Hearth's own
/// failures and the protocol's demands on the app (a header this build
/// left out) read as one plain sentence, their code kept.
#[test]
fn refusals_people_read() {
    let message = |status, code: &str, raw: &str| match CoreError::from(ApiError::Api {
        status,
        code: code.into(),
        message: raw.into(),
    }) {
        CoreError::Refused { status: s, code: c, message } if s == status && c == code => message,
        other => panic!("{other:?}"),
    };
    assert_eq!(message(400, "empty_query", "Type something to search for"), "Type something to search for");
    assert_eq!(message(400, "sync_api_required", "Send X-Hearth-Sync-Api"), UNEXPECTED);
    assert_eq!(message(400, "device_required", "Send X-Hearth-Device"), UNEXPECTED);
    assert_eq!(message(500, "internal", "pq: deadlock"), UNEXPECTED);
}
