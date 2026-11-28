//! Signing in and connecting a device against a stand-in Hearth.

use super::*;
use base64::Engine as _;
use hearth_core_api::AppId;
use sha2::Digest as _;
use std::collections::HashMap;
use wiremock::matchers::{body_partial_json, header, method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

/// The platform's secret store, in memory.
#[derive(Default)]
struct Mem(Mutex<HashMap<String, String>>);
impl Secrets for Mem {
    fn get(&self, k: &str) -> Option<String> {
        self.0.lock().unwrap().get(k).cloned()
    }
    fn set(&self, k: &str, v: &str) {
        self.0.lock().unwrap().insert(k.into(), v.into());
    }
    fn delete(&self, k: &str) {
        self.0.lock().unwrap().remove(k);
    }
}

fn boot(token: &str, pending: &[&str]) -> serde_json::Value {
    let mut b = serde_json::json!({
        "signedIn": pending.is_empty(), "apps": [{"id": "files", "name": "Files", "path": "/files"}],
        "unread": 0, "mailUnread": 0, "confirmed": false, "copilot": false, "token": token,
        "theming": {"name": "Hearth", "primary": "#0f6cbd"},
    });
    if pending.is_empty() {
        b["user"] = serde_json::json!({"id": 5, "username": "ada", "displayName": "Ada"});
    } else {
        b["pending"] = serde_json::json!(pending);
    }
    b
}

fn session(uri: &str) -> (Session, Arc<Mem>) {
    let mem = Arc::new(Mem::default());
    let api = Client::new(uri, &AppId { platform: "android".into(), build: 1 }).unwrap();
    (Session::new(api, mem.clone()), mem)
}

#[tokio::test]
async fn password_then_code_keeps_the_session() {
    let s = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/auth/signin"))
        .and(body_partial_json(serde_json::json!({"login": "ada"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(boot("pend", &["totp", "backup_code"])))
        .mount(&s)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/v1/auth/signin/totp"))
        .and(header("Authorization", "Bearer pend"))
        .and(body_partial_json(serde_json::json!({"code": "123456"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(boot("app1", &[])))
        .mount(&s)
        .await;
    let (sess, mem) = session(&s.uri());
    let step = sess.sign_in("ada", "pw").await.unwrap();
    assert_eq!(step, Step::SecondFactor { methods: vec!["totp".into(), "backup_code".into()] });
    assert!(mem.get(keys::SESSION).is_none(), "a pending sign-in is never stored");
    let Step::SignedIn(a) = sess.second_factor(CodeMethod::Totp, "123 456").await.unwrap() else { panic!() };
    assert_eq!((a.user_id, a.display_name.as_str(), a.primary.as_str()), (5, "Ada", "#0f6cbd"));
    assert_eq!(mem.get(keys::SESSION).as_deref(), Some("app1"));
    assert!(sess.api().has_token());
}

#[tokio::test]
async fn restores_offline_and_signs_out_only_on_unauthorized() {
    let s = MockServer::start().await;
    Mock::given(path("/api/v1/auth/signin"))
        .respond_with(ResponseTemplate::new(200).set_body_json(boot("app1", &[])))
        .mount(&s)
        .await;
    let (sess, mem) = session(&s.uri());
    sess.sign_in("ada", "pw").await.unwrap();

    // Hearth unreachable: still signed in, from what was kept.
    let offline = Session::new(
        Client::new("http://127.0.0.1:9", &AppId { platform: "ios".into(), build: 1 }).unwrap(),
        mem.clone(),
    );
    let Restored::SignedIn { account, offline: true } = offline.restore().await.unwrap() else { panic!() };
    assert_eq!(account.username, "ada");
    assert!(mem.get(keys::SESSION).is_some());

    // Hearth says the session is gone: everything is forgotten.
    Mock::given(path("/api/v1/auth/me"))
        .respond_with(
            ResponseTemplate::new(401)
                .set_body_json(serde_json::json!({"status": 401, "code": "unauthorized", "message": "x"})),
        )
        .mount(&s)
        .await;
    assert_eq!(sess.restore().await.unwrap(), Restored::SignedOut);
    assert!(mem.get(keys::SESSION).is_none() && mem.get(keys::ACCOUNT).is_none());
}

#[tokio::test]
async fn a_passkey_prompt_hands_on_the_options_whole() {
    let s = MockServer::start().await;
    Mock::given(path("/api/v1/auth/passkey/begin")).respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
        "id": "p1", "options": {"publicKey": {"challenge": "abc", "rpId": "hearth.example", "extensions": {"future": true}}}
    }))).mount(&s).await;
    Mock::given(path("/api/v1/auth/passkey/finish"))
        .and(wiremock::matchers::query_param("id", "p1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(boot("app2", &[])))
        .mount(&s)
        .await;
    let (sess, _) = session(&s.uri());
    let req = sess.passkey_begin().await.unwrap();
    assert_eq!(req.id, "p1");
    let v: serde_json::Value = serde_json::from_str(&req.request_json).unwrap();
    assert_eq!(v["extensions"]["future"], true, "members unknown to the core are kept");
    assert!(matches!(sess.passkey_finish("p1", r#"{"id":"c","type":"public-key"}"#).await.unwrap(), Step::SignedIn(_)));
}

#[tokio::test]
async fn device_grant_proves_the_verifier() {
    let s = MockServer::start().await;
    Mock::given(path("/api/v1/sync/hello"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "instanceId": "i", "name": "Hearth", "api": {}, "features": ["grant-browser"], "limits": {}, "time": 1
        })))
        .mount(&s)
        .await;
    Mock::given(path("/api/v1/sync/device/grants")).and(body_partial_json(serde_json::json!({"approval": "browser", "platform": "ios"})))
        .respond_with(|r: &Request| {
            let b: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
            // Remember the challenge in the grant's name, to check below.
            ResponseTemplate::new(201).set_body_json(serde_json::json!({
                "grant": format!("g_{}", b["challenge"].as_str().unwrap()), "verifyUrl": "https://h/connect/g", "expiresIn": 120, "interval": 2
            }))
        })
        .mount(&s).await;
    Mock::given(path("/api/v1/sync/device/token")).respond_with(|r: &Request| {
        let b: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
        let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(sha2::Sha256::digest(b["verifier"].as_str().unwrap()));
        assert_eq!(b["grant"].as_str().unwrap(), format!("g_{challenge}"));
        ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "token": "hsd_x", "device": {"id": "d_9", "name": "n", "platform": "ios", "client": "c", "created": 1}, "scopes": ["sync"]
        }))
    }).mount(&s).await;
    let (sess, mem) = session(&s.uri());
    let g = sess.connect_device_begin("Ada's iPad", "ipados", "hearth-native/0.1").await.unwrap();
    assert_eq!((g.expires_in, g.interval, g.code.as_str()), (120, 2, ""));
    assert_eq!(sess.connect_device_poll().await.unwrap(), GrantState::Connected { device_id: "d_9".into() });
    assert_eq!(mem.get(keys::SYNC_TOKEN).as_deref(), Some("hsd_x"));
    assert_eq!(sess.connect_device_poll().await.unwrap(), GrantState::Expired, "a grant is collected once");
}
