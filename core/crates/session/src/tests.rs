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

    // Hearth says the session is gone: everything is forgotten.
    Mock::given(path("/api/v1/auth/me"))
        .respond_with(
            ResponseTemplate::new(401)
                .set_body_json(serde_json::json!({"status": 401, "code": "unauthorized", "message": "x"})),
        )
        .mount(&s)
        .await;
    assert_eq!(sess.restore().await.unwrap(), Restored::SignedOut);
    for k in [keys::SESSION, keys::ORIGIN, keys::ACCOUNT] {
        assert!(mem.get(k).is_none(), "{k} is forgotten");
    }

    // Hearth unreachable: still signed in, from what was kept. Played by
    // an address where nothing answers, the kept session bound to it (a
    // session is read only for its own Hearth).
    sess.sign_in("ada", "pw").await.unwrap();
    mem.set(keys::ORIGIN, "http://127.0.0.1:9");
    let offline = Session::new(
        Client::new("http://127.0.0.1:9", &AppId { platform: "ios".into(), build: 1 }).unwrap(),
        mem.clone(),
    );
    let Restored::SignedIn { account, offline: true } = offline.restore().await.unwrap() else { panic!() };
    assert_eq!(account.username, "ada");
    assert!(mem.get(keys::SESSION).is_some());
}

/// A session kept for one Hearth is never read by a core made for another
/// (a changed server address): the other server gets no call and no token,
/// and the session stays kept for its own Hearth.
#[tokio::test]
async fn a_kept_session_is_only_for_the_hearth_that_made_it() {
    let home = MockServer::start().await;
    Mock::given(path("/api/v1/auth/signin"))
        .respond_with(ResponseTemplate::new(200).set_body_json(boot("app1", &[])))
        .mount(&home)
        .await;
    Mock::given(path("/api/v1/auth/me"))
        .and(header("Authorization", "Bearer app1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(boot("", &[])))
        .mount(&home)
        .await;
    let (sess, mem) = session(&home.uri());
    sess.sign_in("ada", "pw").await.unwrap();
    assert_eq!(mem.get(keys::ORIGIN), Some(home.uri()), "the session's Hearth is kept with it");

    // Another server, the same secret store: signed out there, nothing sent.
    let other = MockServer::start().await;
    Mock::given(wiremock::matchers::any()).respond_with(ResponseTemplate::new(401)).mount(&other).await;
    let elsewhere =
        Session::new(Client::new(&other.uri(), &AppId { platform: "ios".into(), build: 1 }).unwrap(), mem.clone());
    assert!(elsewhere.restore_kept().is_none());
    assert_eq!(elsewhere.restore().await.unwrap(), Restored::SignedOut);
    assert!(!elsewhere.api().has_token());
    assert!(other.received_requests().await.unwrap().is_empty(), "the other server is never called");
    assert_eq!(mem.get(keys::SESSION).as_deref(), Some("app1"), "the session stays its own Hearth's");

    // Back on its own Hearth: signed in as before.
    let back =
        Session::new(Client::new(&home.uri(), &AppId { platform: "ios".into(), build: 1 }).unwrap(), mem.clone());
    assert_eq!(back.restore_kept().map(|a| a.username).as_deref(), Some("ada"));
    assert!(matches!(back.restore().await.unwrap(), Restored::SignedIn { offline: false, .. }));
}

/// A session kept before origins were (an app updated while signed in)
/// is bound to the server the app is on, once; from then on only that
/// server reads it.
#[tokio::test]
async fn a_session_from_before_origins_is_bound_once() {
    let home = MockServer::start().await;
    Mock::given(path("/api/v1/auth/signin"))
        .respond_with(ResponseTemplate::new(200).set_body_json(boot("app1", &[])))
        .mount(&home)
        .await;
    let (sess, mem) = session(&home.uri());
    sess.sign_in("ada", "pw").await.unwrap();
    mem.delete(keys::ORIGIN);

    let updated =
        Session::new(Client::new(&home.uri(), &AppId { platform: "ios".into(), build: 2 }).unwrap(), mem.clone());
    assert!(updated.restore_kept().is_some());
    assert_eq!(mem.get(keys::ORIGIN), Some(home.uri()));
    let elsewhere = Session::new(
        Client::new("http://127.0.0.1:9", &AppId { platform: "ios".into(), build: 2 }).unwrap(),
        mem.clone(),
    );
    assert!(elsewhere.restore_kept().is_none());
}

#[tokio::test]
async fn a_passkey_prompt_hands_on_the_options() {
    let s = MockServer::start().await;
    Mock::given(path("/api/v1/auth/passkey/begin"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id": "p1", "options": {"publicKey": {"challenge": "abc", "rpId": "127.0.0.1", "future": {"kept": true}}}
        })))
        .mount(&s)
        .await;
    Mock::given(path("/api/v1/auth/passkey/finish"))
        .and(wiremock::matchers::query_param("id", "p1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(boot("app2", &[])))
        .mount(&s)
        .await;
    let (sess, _) = session(&s.uri());
    let req = sess.passkey_begin().await.unwrap();
    assert_eq!(req.id, "p1");
    let v: serde_json::Value = serde_json::from_str(&req.request_json).unwrap();
    assert_eq!(v["future"]["kept"], true, "members unknown to the core are kept");
    assert!(matches!(sess.passkey_finish("p1", r#"{"id":"c","type":"public-key"}"#).await.unwrap(), Step::SignedIn(_)));
}

/// A server's prompt for a passkey is handed to the system only when it is
/// for that server's own host: another Hearth's (a relayed challenge), a
/// domain above it, or none named, never reaches the platform, at the first
/// step or the second.
#[tokio::test]
async fn a_passkey_prompt_for_another_server_is_refused() {
    let own = serde_json::json!({"challenge": "abc", "rpId": "127.0.0.1"});
    let foreign = [
        serde_json::json!({"challenge": "abc", "rpId": "hearth.example"}),
        serde_json::json!({"challenge": "abc", "rpId": "0.0.1"}),
        serde_json::json!({"challenge": "abc", "rpId": "x.127.0.0.1"}),
        serde_json::json!({"challenge": "abc", "rpId": ""}),
        serde_json::json!({"challenge": "abc", "rpId": null}),
        serde_json::json!({"challenge": "abc", "rpId": ["127.0.0.1"]}),
        serde_json::json!({"challenge": "abc"}),
    ];
    for (options, ok) in [(&own, true)].into_iter().chain(foreign.iter().map(|f| (f, false))) {
        let s = MockServer::start().await;
        Mock::given(path("/api/v1/auth/signin"))
            .respond_with(ResponseTemplate::new(200).set_body_json(boot("pend", &["passkey"])))
            .mount(&s)
            .await;
        Mock::given(path("/api/v1/auth/passkey/begin"))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(
                    serde_json::json!({"id": "p1", "rpId": "127.0.0.1", "options": {"publicKey": options}}),
                ),
            )
            .mount(&s)
            .await;
        Mock::given(path("/api/v1/auth/signin/passkey/begin"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({"rpId": "127.0.0.1", "publicKey": options})),
            )
            .mount(&s)
            .await;
        let (sess, _) = session(&s.uri());
        let alone = sess.passkey_begin().await;
        sess.sign_in("ada", "pw").await.unwrap();
        let second = sess.second_factor_passkey_begin().await;
        for r in [alone, second] {
            match r {
                Ok(p) => assert!(ok && p.request_json.contains("127.0.0.1"), "{options} was handed on"),
                Err(Error::Api { code, .. }) => {
                    assert!(!ok && code == "passkey_of_another_server", "{options}: {code}")
                }
                Err(e) => panic!("{options}: {e:?}"),
            }
        }
    }
}

/// A server that slips the PRF extension into a sign-in, with the input
/// Talk's keys open with, gets nothing of it, at the first step or the
/// second: the system is never asked, and an answer that has the secret all
/// the same is sent without it.
#[tokio::test]
async fn a_sign_in_never_asks_for_or_sends_a_passkeys_secret() {
    let s = MockServer::start().await;
    let options = serde_json::json!({"publicKey": {
        "challenge": "abc", "rpId": "127.0.0.1", "userVerification": "required",
        "extensions": {"prf": {"eval": {"first": "c2FsdA"}}, "hmacGetSecret": {"salt1": "c2FsdA"}, "largeBlob": {"read": true}}
    }});
    Mock::given(path("/api/v1/auth/signin"))
        .respond_with(ResponseTemplate::new(200).set_body_json(boot("pend", &["passkey"])))
        .mount(&s)
        .await;
    Mock::given(path("/api/v1/auth/passkey/begin"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"id": "p1", "options": options.clone()})),
        )
        .mount(&s)
        .await;
    Mock::given(path("/api/v1/auth/signin/passkey/begin"))
        .respond_with(ResponseTemplate::new(200).set_body_json(options))
        .mount(&s)
        .await;
    for finish in ["/api/v1/auth/passkey/finish", "/api/v1/auth/signin/passkey/finish"] {
        Mock::given(path(finish))
            .respond_with(ResponseTemplate::new(200).set_body_json(boot("app2", &[])))
            .mount(&s)
            .await;
    }
    let (sess, _) = session(&s.uri());
    let secret = r#"{"id":"c","rawId":"c","type":"public-key","response":{"signature":"sig"},
        "clientExtensionResults":{"prf":{"results":{"first":"dGhlIHNlY3JldA"}}}}"#;

    let alone = sess.passkey_begin().await.unwrap();
    sess.passkey_finish("p1", secret).await.unwrap();
    sess.sign_in("ada", "pw").await.unwrap();
    let second = sess.second_factor_passkey_begin().await.unwrap();
    sess.second_factor_passkey_finish(secret).await.unwrap();

    for asked in [alone, second] {
        let v: serde_json::Value = serde_json::from_str(&asked.request_json).unwrap();
        assert_eq!(v, serde_json::json!({"challenge": "abc", "rpId": "127.0.0.1", "userVerification": "required"}));
    }
    let sent: Vec<String> = s
        .received_requests()
        .await
        .unwrap()
        .iter()
        .filter(|r| r.url.path().ends_with("passkey/finish"))
        .map(|r| String::from_utf8(r.body.clone()).unwrap())
        .collect();
    assert_eq!(sent.len(), 2);
    for body in sent {
        assert!(body.contains(r#""signature":"sig""#) && !body.contains("dGhlIHNlY3JldA"), "{body}");
        assert!(body.contains(r#""clientExtensionResults":{}"#), "{body}");
    }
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
    // Both calls after the hello carry the sync API's version, as Hearth
    // refuses them without it (400 sync_api_required).
    Mock::given(path("/api/v1/sync/device/grants"))
        .and(header("X-Hearth-Sync-Api", "1"))
        .and(body_partial_json(serde_json::json!({"approval": "browser", "platform": "ios"})))
        .respond_with(|r: &Request| {
            let b: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
            // Remember the challenge in the grant's name, to check below.
            ResponseTemplate::new(201).set_body_json(serde_json::json!({
                "grant": format!("g_{}", b["challenge"].as_str().unwrap()), "verifyUrl": "https://h/connect/g", "expiresIn": 120, "interval": 2
            }))
        })
        .mount(&s).await;
    Mock::given(path("/api/v1/sync/device/token")).and(header("X-Hearth-Sync-Api", "1")).respond_with(|r: &Request| {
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

#[tokio::test]
async fn a_mailed_link_signs_in_only_where_it_was_started() {
    let s = MockServer::start().await;
    Mock::given(path("/api/v1/auth/signin/guest-code"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"state": "st1"})))
        .mount(&s)
        .await;
    Mock::given(path("/api/v1/auth/signin/guest-code/verify"))
        .and(body_partial_json(serde_json::json!({"address": "ada@example.org", "code": "123456", "state": "st1"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(boot("app3", &[])))
        .mount(&s)
        .await;
    let (sess, mem) = session(&s.uri());
    // A link nobody started here: the code is handed back, nothing sent.
    let other = sess.email_link("https://h/app/signin/code#a=ada%40example.org&c=123456&s=zzz").await.unwrap();
    assert_eq!(other, LinkOutcome::OtherDevice { address: "ada@example.org".into(), code: "123456".into() });
    sess.email_code_start("Ada@example.org ").await.unwrap();
    let out = sess.email_link("https://h/app/signin/code#a=ada%40example.org&c=123456&s=st1").await.unwrap();
    assert!(matches!(out, LinkOutcome::Step(Step::SignedIn(_))));
    assert_eq!(mem.get(keys::SESSION).as_deref(), Some("app3"));
    assert!(mem.get("email-state:ada@example.org").is_none(), "a state is used once");
}

#[tokio::test]
async fn a_web_ticket_names_the_exchange() {
    let s = MockServer::start().await;
    Mock::given(path("/api/v1/auth/web-ticket"))
        .and(body_partial_json(serde_json::json!({"next": "/mail"})))
        .respond_with(ResponseTemplate::new(201).set_body_json(serde_json::json!({"ticket": "t", "expiresIn": 60})))
        .mount(&s)
        .await;
    let (sess, _) = session(&s.uri());
    let t = sess.web_ticket("/mail").await.unwrap();
    assert_eq!(t.exchange_url, format!("{}/api/v1/auth/web-ticket/exchange", s.uri()));
    assert_eq!((t.ticket.as_str(), t.expires_in, t.next.as_str()), ("t", 60, "/mail"));
}

/// A Hearth that signs apps in on its web page: it remembers the start's
/// body in the page's address, and its exchange takes the code `c1` with the
/// verifier of that start's challenge.
async fn web_page_hearth() -> MockServer {
    let s = MockServer::start().await;
    let origin = s.uri();
    Mock::given(method("POST"))
        .and(path("/api/v1/auth/app-signin/start"))
        .and(body_partial_json(
            serde_json::json!({"client": "talk", "platform": "android", "deviceName": "Ada's phone"}),
        ))
        .respond_with(move |r: &Request| {
            let b: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
            let (c, st) = (b["challenge"].as_str().unwrap(), b["state"].as_str().unwrap());
            assert!(b.get("verifier").is_none() && c.len() == 43 && st.len() == 43 && c != st);
            ResponseTemplate::new(201)
                .set_body_json(serde_json::json!({"url": format!("{origin}/connect/app/{c}.{st}"), "expiresIn": 600}))
        })
        .mount(&s)
        .await;
    Mock::given(path("/api/v1/auth/app-signin/exchange"))
        .and(body_partial_json(serde_json::json!({"client": "talk", "code": "c1"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(boot("app9", &[])))
        .mount(&s)
        .await;
    s
}

/// The challenge and the state in [`web_page_hearth`]'s page address.
fn page_parts(page: &str) -> (String, String) {
    let (c, s) = page.rsplit('/').next().unwrap().split_once('.').unwrap();
    (c.into(), s.into())
}

fn answer(state: &str, iss: &str, rest: &str) -> String {
    let q =
        url::form_urlencoded::Serializer::new(String::new()).extend_pairs([("state", state), ("iss", iss)]).finish();
    format!("hearthtalk://signin?{q}&{rest}")
}

/// The exchanges `s` was asked for.
async fn exchanges(s: &MockServer) -> Vec<serde_json::Value> {
    let all = s.received_requests().await.unwrap();
    all.iter()
        .filter(|r| r.url.path().ends_with("/exchange"))
        .map(|r| serde_json::from_slice(&r.body).unwrap())
        .collect()
}

#[tokio::test]
async fn the_web_page_signs_in_with_a_code_and_its_verifier() {
    let s = web_page_hearth().await;
    let (sess, mem) = session(&s.uri());
    let page = sess.web_sign_in_begin("talk", "Ada's phone", "android").await.unwrap();
    let (challenge, state) = page_parts(&page);

    // The app was ended while the browser was in front: a new one over the
    // same secret store takes the answer.
    let again =
        Session::new(Client::new(&s.uri(), &AppId { platform: "android".into(), build: 1 }).unwrap(), mem.clone());
    let to = answer(&state, &s.uri(), "code=c1");
    let Some(Step::SignedIn(a)) = again.web_sign_in_finish(&to).await.unwrap() else { panic!() };
    assert_eq!(a.username, "ada");
    assert_eq!(mem.get(keys::SESSION).as_deref(), Some("app9"));
    let sent = exchanges(&s).await;
    let verifier = sent[0]["verifier"].as_str().unwrap();
    let made = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(sha2::Sha256::digest(verifier));
    assert_eq!(made, challenge, "the verifier of this sign-in's own challenge");
    // Once: the same answer again does nothing.
    assert_eq!(again.web_sign_in_finish(&to).await.unwrap(), None);
    assert_eq!(exchanges(&s).await.len(), 1);
    assert!(mem.get(keys::WEB_SIGN_IN).is_none());
}

#[tokio::test]
async fn an_answer_nobody_here_asked_for_changes_nothing() {
    let s = web_page_hearth().await;
    let (sess, mem) = session(&s.uri());
    assert_eq!(sess.web_sign_in_finish(&answer("x", &s.uri(), "code=c1")).await.unwrap(), None, "none is waiting");
    let (_, state) = page_parts(&sess.web_sign_in_begin("talk", "Ada's phone", "android").await.unwrap());
    // Another app's or a web page's link: refused, and this sign-in waits on.
    for link in [answer("guess", &s.uri(), "code=c1"), "hearthtalk://signin?code=c1".into(), "nonsense".into()] {
        assert_eq!(sess.web_sign_in_finish(&link).await.unwrap(), None, "{link}");
    }
    assert!(exchanges(&s).await.is_empty() && mem.get(keys::WEB_SIGN_IN).is_some());
    // Cancel on the page: no error, and the sign-in is over.
    assert_eq!(sess.web_sign_in_finish(&answer(&state, &s.uri(), "error=access_denied")).await.unwrap(), None);
    assert_eq!(sess.web_sign_in_finish(&answer(&state, &s.uri(), "code=c1")).await.unwrap(), None);
    assert!(exchanges(&s).await.is_empty());
}

#[tokio::test]
async fn the_code_and_verifier_go_to_no_server_but_the_one_that_answered() {
    // A server that had another Hearth answer its page: nothing is sent.
    let s = web_page_hearth().await;
    let (sess, _) = session(&s.uri());
    for iss in ["https://honest.example", "", "http://127.0.0.1"] {
        let (_, state) = page_parts(&sess.web_sign_in_begin("talk", "Ada's phone", "android").await.unwrap());
        let e = sess.web_sign_in_finish(&answer(&state, iss, "code=c1")).await.unwrap_err();
        assert!(matches!(e, Error::Api { ref code, .. } if code == "app_signin_refused"), "{iss}: {e:?}");
    }
    let (_, state) = page_parts(&sess.web_sign_in_begin("talk", "Ada's phone", "android").await.unwrap());
    let no_iss = format!("hearthtalk://signin?state={state}&code=c1");
    assert!(sess.web_sign_in_finish(&no_iss).await.is_err(), "an answer that names no server");
    assert!(exchanges(&s).await.is_empty());

    // The Server field changed while the browser was open: the core of the
    // other server takes nothing of this one's.
    let other = web_page_hearth().await;
    let mem = Arc::new(Mem::default());
    let at = |uri: &str| {
        Session::new(Client::new(uri, &AppId { platform: "android".into(), build: 1 }).unwrap(), mem.clone())
    };
    let (_, state) = page_parts(&at(&s.uri()).web_sign_in_begin("talk", "Ada's phone", "android").await.unwrap());
    assert_eq!(at(&other.uri()).web_sign_in_finish(&answer(&state, &s.uri(), "code=c1")).await.unwrap(), None);
    assert!(exchanges(&other).await.is_empty() && exchanges(&s).await.is_empty());
}

#[tokio::test]
async fn a_page_on_another_address_is_not_opened() {
    let s = MockServer::start().await;
    Mock::given(path("/api/v1/auth/app-signin/start"))
        .respond_with(ResponseTemplate::new(201).set_body_json(
            serde_json::json!({"url": "https://hearth.example.org:8443/connect/app/x", "expiresIn": 600}),
        ))
        .mount(&s)
        .await;
    let (sess, mem) = session(&s.uri());
    let e = sess.web_sign_in_begin("hearth", "x", "ios").await.unwrap_err();
    assert_eq!(e.to_string(), "This server's address is hearth.example.org:8443");
    assert!(mem.get(keys::WEB_SIGN_IN).is_none());
}

#[tokio::test]
async fn an_unanswered_web_sign_in_is_forgotten_after_ten_minutes() {
    let s = web_page_hearth().await;
    let (sess, mem) = session(&s.uri());
    // Begun `ago` seconds ago by the device's clock.
    let begun = |ago: i64| {
        let mut w: serde_json::Value = serde_json::from_str(&mem.get(keys::WEB_SIGN_IN).unwrap()).unwrap();
        w["started"] = (w["started"].as_i64().unwrap() - ago).into();
        mem.set(keys::WEB_SIGN_IN, &w.to_string());
    };
    // A late answer is refused and nothing is sent.
    let (_, state) = page_parts(&sess.web_sign_in_begin("talk", "Ada's phone", "android").await.unwrap());
    begun(601);
    let e = sess.web_sign_in_finish(&answer(&state, &s.uri(), "code=c1")).await.unwrap_err();
    assert_eq!(e.to_string(), "This took too long. Sign in again.");
    assert!(exchanges(&s).await.is_empty() && mem.get(keys::WEB_SIGN_IN).is_none());
    // At the app's next start the verifier goes; one still in time stays, and
    // one from the clock's future does not.
    for (ago, stays) in [(601, false), (300, true), (-3600, false)] {
        sess.web_sign_in_begin("talk", "Ada's phone", "android").await.unwrap();
        begun(ago);
        assert!(sess.restore_kept().is_none());
        assert_eq!(mem.get(keys::WEB_SIGN_IN).is_some(), stays, "{ago}");
    }
    // Signed in another way meanwhile: nothing goes on waiting.
    Mock::given(path("/api/v1/auth/signin"))
        .respond_with(ResponseTemplate::new(200).set_body_json(boot("app1", &[])))
        .mount(&s)
        .await;
    sess.web_sign_in_begin("talk", "Ada's phone", "android").await.unwrap();
    sess.sign_in("ada", "pw").await.unwrap();
    assert!(mem.get(keys::WEB_SIGN_IN).is_none());
}

/// Held at a two-factor policy's setup step: no session is kept, and the
/// person reads what to do.
#[tokio::test]
async fn a_sign_in_held_at_the_setup_step_says_so() {
    let s = MockServer::start().await;
    let mut held = boot("setup1", &[]);
    held["signedIn"] = false.into();
    held["setup"] = serde_json::json!({"methods": ["totp", "passkey"]});
    held.as_object_mut().unwrap().remove("user");
    Mock::given(path("/api/v1/auth/signin"))
        .respond_with(ResponseTemplate::new(200).set_body_json(held))
        .mount(&s)
        .await;
    let (sess, mem) = session(&s.uri());
    let e = sess.sign_in("ada", "pw").await.unwrap_err();
    assert!(matches!(e, Error::Api { ref code, .. } if code == "two_factor_setup_required"), "{e:?}");
    assert!(mem.get(keys::SESSION).is_none() && !sess.api().has_token());
}
