//! The checks of an offered build: every reason to refuse one, each on
//! its own, with a key pair made here (never Hearth's real key), and the
//! calls against a mock Hearth.

use super::*;
use ring::signature::{Ed25519KeyPair, KeyPair};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// A test key pair from a fixed seed, and its public half as an app trusts it.
fn keys(seed: u8) -> (Ed25519KeyPair, TrustedKey) {
    let pair = Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).unwrap();
    let key = TrustedKey::from_base64(&BASE64.encode(pair.public_key().as_ref())).unwrap();
    (pair, key)
}

fn running() -> Running {
    Running { platform: "android".into(), package: "com.danvics.hearth".into(), build: 9 }
}

/// The SHA-256 of `bytes`, as a manifest writes it.
fn sha(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// A manifest's JSON for a build of `content`, with `edit` applied.
fn manifest(content: &[u8], edit: impl FnOnce(&mut serde_json::Value)) -> Vec<u8> {
    let mut m = serde_json::json!({
        "schema": 1, "platform": "android", "package": "com.danvics.hearth", "version": "1.3.0",
        "build": 10, "file": "android/hearth-1.3.0-10.apk", "sha256": sha(content), "size": content.len(),
        "date": "2026-11-29T12:00:00Z"
    });
    edit(&mut m);
    serde_json::to_vec(&m).unwrap()
}

/// `bytes` signed by `pair`, as Hearth sends them.
fn signed(pair: &Ed25519KeyPair, bytes: &[u8]) -> (String, String) {
    (BASE64.encode(bytes), BASE64.encode(pair.sign(bytes).as_ref()))
}

#[test]
fn a_signed_newer_build_is_offered() {
    let (pair, key) = keys(1);
    let (m, s) = signed(&pair, &manifest(b"apk", |_| {}));
    let got = open(&m, &s, &key, &running()).unwrap();
    assert_eq!((got.version.as_str(), got.build, got.size), ("1.3.0", 10, 3));
    assert_eq!(got.file_name(), "hearth-1.3.0-10.apk");
}

#[test]
fn another_keys_signature_is_refused() {
    let (_, key) = keys(1);
    let (other, _) = keys(2);
    let (m, s) = signed(&other, &manifest(b"apk", |_| {}));
    assert_eq!(open(&m, &s, &key, &running()), Err(Error::Signature));
}

#[test]
fn a_signature_that_is_not_one_is_refused() {
    let (pair, key) = keys(1);
    let (m, _) = signed(&pair, &manifest(b"apk", |_| {}));
    assert_eq!(open(&m, "", &key, &running()), Err(Error::Signature));
    assert_eq!(open(&m, &BASE64.encode([0u8; 64]), &key, &running()), Err(Error::Signature));
    assert_eq!(open(&m, "%%%", &key, &running()), Err(Error::Signature));
}

#[test]
fn bytes_changed_after_signing_are_refused() {
    let (pair, key) = keys(1);
    let bytes = manifest(b"apk", |_| {});
    let signature = BASE64.encode(pair.sign(&bytes).as_ref());
    // The same JSON with a higher build: what a tamperer would want.
    let tampered = String::from_utf8(bytes).unwrap().replace("\"build\":10", "\"build\":99");
    assert_eq!(open(&BASE64.encode(tampered), &signature, &key, &running()), Err(Error::Signature));
    // One byte of whitespace is a change too: the exact bytes are signed.
    let mut spaced = manifest(b"apk", |_| {});
    spaced.push(b' ');
    assert_eq!(open(&BASE64.encode(spaced), &signature, &key, &running()), Err(Error::Signature));
}

#[test]
fn another_platform_or_package_is_refused() {
    let (pair, key) = keys(1);
    let ios = manifest(b"apk", |m| {
        m["platform"] = "ios".into();
        m["file"] = "ios/hearth-1.3.0-10.ipa".into();
    });
    let (m, s) = signed(&pair, &ios);
    assert_eq!(open(&m, &s, &key, &running()), Err(Error::Platform("ios".into())));
    let other = manifest(b"apk", |m| m["package"] = "com.example.other".into());
    let (m, s) = signed(&pair, &other);
    assert_eq!(open(&m, &s, &key, &running()), Err(Error::Package("com.example.other".into())));
}

#[test]
fn the_same_build_or_an_older_one_is_refused() {
    let (pair, key) = keys(1);
    for build in [9, 8, 0] {
        let (m, s) = signed(&pair, &manifest(b"apk", |m| m["build"] = build.into()));
        assert_eq!(open(&m, &s, &key, &running()), Err(Error::NotNewer { offered: build, running: 9 }));
    }
}

#[test]
fn a_signed_manifest_that_makes_no_sense_is_refused() {
    let (pair, key) = keys(1);
    let cases: [fn(&mut serde_json::Value); 6] = [
        |m| m["schema"] = 2.into(),
        |m| m["file"] = "android/../../etc/passwd".into(),
        |m| m["file"] = "ios/hearth.ipa".into(),
        |m| m["sha256"] = "ABCD".into(),
        |m| m["size"] = 0.into(),
        |m| m["version"] = "".into(),
    ];
    for edit in cases {
        let (m, s) = signed(&pair, &manifest(b"apk", edit));
        assert!(matches!(open(&m, &s, &key, &running()), Err(Error::Manifest(_))));
    }
    let (m, s) = signed(&pair, b"not json");
    assert!(matches!(open(&m, &s, &key, &running()), Err(Error::Manifest(_))));
}

#[test]
fn the_built_in_key_must_be_a_key() {
    assert_eq!(TrustedKey::from_base64("not base64!"), Err(Error::Key));
    assert_eq!(TrustedKey::from_base64(&BASE64.encode([1u8; 31])), Err(Error::Key));
    // The real key (the public half; it is in the apps' build settings).
    assert!(TrustedKey::from_base64("2tLc6jpqGAjwIy8IhxHVckK2M9/tKySN3Zc1o1xEPQI=").is_ok());
}

#[test]
fn a_file_is_checked_by_size_and_hash() {
    let dir = tempfile::tempdir().unwrap();
    let (pair, key) = keys(1);
    let (m, s) = signed(&pair, &manifest(b"the build", |_| {}));
    let m = open(&m, &s, &key, &running()).unwrap();
    let f = dir.path().join("f");
    std::fs::write(&f, b"the build").unwrap();
    assert_eq!(check_file(&f, &m), Ok(()));
    std::fs::write(&f, b"the buil").unwrap();
    assert_eq!(check_file(&f, &m), Err(Error::Size { expected: 9, got: 8 }));
    std::fs::write(&f, b"the bui1d").unwrap();
    assert_eq!(check_file(&f, &m), Err(Error::Hash));
}

/// A mock Hearth offering `manifest_bytes` (signed by `pair`) and serving
/// `file` as its build.
async fn hearth(pair: &Ed25519KeyPair, manifest_bytes: &[u8], file: &[u8]) -> MockServer {
    let server = MockServer::start().await;
    let (m, s) = signed(pair, manifest_bytes);
    Mock::given(method("GET"))
        .and(path("/api/v1/apps/native/releases/android/latest"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"manifest": m, "signature": s})))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v1/apps/native/release-files/android/hearth-1.3.0-10.apk"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(file.to_vec()))
        .mount(&server)
        .await;
    server
}

fn updates(server: &MockServer, key: TrustedKey) -> Updates {
    let api = Client::new(&server.uri(), &hearth_core_api::AppId { platform: "android".into(), build: 9 }).unwrap();
    Updates::new(api, key, running())
}

#[tokio::test]
async fn the_newest_build_is_checked_then_downloaded() {
    let (pair, key) = keys(1);
    let server = hearth(&pair, &manifest(b"the build", |_| {}), b"the build").await;
    let u = updates(&server, key);
    let m = u.latest().await.unwrap().expect("offered");
    let dir = tempfile::tempdir().unwrap();
    // An earlier build left in the folder goes.
    std::fs::write(dir.path().join("hearth-1.2.0-8.apk"), b"old").unwrap();
    let file = u.download(&m, dir.path(), &|_| {}).await.unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), b"the build");
    let left: Vec<_> = std::fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(left, vec![std::ffi::OsString::from("hearth-1.3.0-10.apk")]);
}

#[tokio::test]
async fn a_download_that_is_not_the_signed_file_is_removed() {
    let (pair, key) = keys(1);
    let server = hearth(&pair, &manifest(b"the build", |_| {}), b"the bui1d").await;
    let u = updates(&server, key);
    let m = u.latest().await.unwrap().unwrap();
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(u.download(&m, dir.path(), &|_| {}).await, Err(Error::Hash));
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0, "nothing is left to install");
}

#[tokio::test]
async fn no_release_is_no_update() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/apps/native/releases/android/latest"))
        .respond_with(
            ResponseTemplate::new(404)
                .set_body_json(serde_json::json!({"status": 404, "code": "not_found", "message": "none"})),
        )
        .mount(&server)
        .await;
    let (_, key) = keys(1);
    assert_eq!(updates(&server, key).latest().await, Ok(None));
}

#[tokio::test]
async fn an_install_link_must_be_itms_services() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/apps/native/releases/ios/install-link"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"url": "https://elsewhere.example/x.ipa"})),
        )
        .mount(&server)
        .await;
    let (pair, key) = keys(1);
    let (m, s) = signed(&pair, &manifest(b"apk", |_| {}));
    let m = open(&m, &s, &key, &running()).unwrap();
    assert_eq!(updates(&server, key).install_link(&m).await, Err(Error::Link));
}

/// A manifest as [`open`] gives it, for the schedule's tests.
fn offer() -> Manifest {
    let (pair, key) = keys(1);
    let (m, s) = signed(&pair, &manifest(b"apk", |_| {}));
    open(&m, &s, &key, &running()).unwrap()
}

fn status(status: u16) -> Error {
    Error::Api(ApiError::Api { status, code: "x".into(), message: "x".into() })
}

#[test]
fn only_hearths_answer_counts_for_the_day() {
    let t0 = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
    let mut s = Schedule::default();
    assert!(s.due(t0));
    // Hearth restarting (503), then unreachable: no answer, still due,
    // tried again after 15 s, then 30 s.
    s.take(t0, Err(status(503)));
    assert!(s.due(t0));
    assert_eq!(s.retry_in(), Some(RETRY_FIRST));
    s.take(t0, Err(Error::Api(ApiError::Offline)));
    assert_eq!(s.retry_in(), Some(RETRY_FIRST * 2));
    // The answer: the offer stands for a day, no retry.
    s.take(t0, Ok(Some(offer())));
    assert_eq!(s.offered().map(|m| m.build), Some(10));
    assert_eq!(s.retry_in(), None);
    assert!(!s.due(t0 + CHECK_EVERY - Duration::from_secs(1)));
    assert!(s.due(t0 + CHECK_EVERY));
    // A miss later keeps the offer it had.
    s.take(t0 + CHECK_EVERY, Err(status(502)));
    assert_eq!(s.offered().map(|m| m.build), Some(10));
    // A refusal (a bad signature, a 404, a 403) is an answer: none, for a day.
    for refusal in [Error::Signature, status(403)] {
        s.take(t0, Err(refusal));
        assert_eq!((s.offered(), s.retry_in(), s.due(t0)), (None, None, false));
    }
}

#[test]
fn the_retry_wait_doubles_up_to_its_ceiling() {
    let mut s = Schedule::default();
    let waits: Vec<u64> = (0..10)
        .map(|_| {
            s.take(SystemTime::UNIX_EPOCH, Err(status(503)));
            s.retry_in().unwrap().as_secs()
        })
        .collect();
    assert_eq!(waits, vec![15, 30, 60, 120, 240, 480, 900, 900, 900, 900]);
    assert!(!unanswered(&status(404)) && unanswered(&status(429)) && unanswered(&status(408)));
}
