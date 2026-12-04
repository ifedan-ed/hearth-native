//! Talk end to end, as an app uses it (the UniFFI surface), against the
//! stand-in binary, whose messages are sealed by Hearth's own crypto:
//! open (Hearth's sealed copy released), the list and a chat opened,
//! a send shown at once then numbered, Ben's answer and read mark over
//! the live stream, typing, a file sealed and opened again, a send made
//! offline that survives a restart, and calls (start, an incoming one
//! joined with the caller's key), and signing out taking Talk's keys out
//! of the secret store.

use base64::Engine;
use hearth_core::*;
use std::collections::HashMap;
use std::process::{Child, Command};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct Standin(Child, String);
impl Drop for Standin {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn standin() -> Standin {
    // On a free port the stand-in takes itself, read from its first line:
    // a port chosen here and handed over raced with the other tests'.
    let mut child = Command::new(env!("CARGO_BIN_EXE_hearth-standin"))
        .args(["--listen", "127.0.0.1:0"])
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut err = std::io::BufReader::new(child.stderr.take().unwrap());
    let mut line = String::new();
    std::io::BufRead::read_line(&mut err, &mut line).unwrap();
    let listen = line.trim().rsplit(' ').next().unwrap().to_string();
    assert!(line.contains("listening on"), "the stand-in did not start: {line}");
    // Its later lines go on to the test's own output.
    std::thread::spawn(move || {
        let _ = std::io::copy(&mut err, &mut std::io::stderr());
    });
    Standin(child, format!("http://{listen}"))
}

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

struct Quiet;
impl CoreObserver for Quiet {
    fn folder_changed(&self, _: String) {}
    fn signed_out(&self) {}
    fn wiped(&self) {}
    fn transfers_changed(&self) {}
    fn transfer_progress(&self, _: i64, _: i64, _: i64, _: i64) {}
    fn transfer_notice(&self, _: String) {}
}

/// What Talk told the app.
#[derive(Default)]
struct Told {
    typing: Mutex<Vec<(i64, Vec<String>)>>,
    invites: Mutex<Vec<CallInvite>>,
    rooms: Mutex<Vec<i64>>,
}
impl TalkObserver for Told {
    fn rooms_changed(&self) {}
    fn room_changed(&self, room: i64) {
        self.rooms.lock().unwrap().push(room);
    }
    fn typing(&self, room: i64, names: Vec<String>) {
        self.typing.lock().unwrap().push((room, names));
    }
    fn call_incoming(&self, invite: CallInvite) {
        self.invites.lock().unwrap().push(invite);
    }
    fn call_changed(&self, _: i64, _: i64, _: bool) {}
    fn call_key(&self, _: i64, _: Vec<u8>, _: u32) {}
    fn key_state(&self, _: TalkKeyState) {}
}

/// Counts the app being told it is signed out.
#[derive(Default)]
struct Ended(Mutex<u32>);
impl CoreObserver for Ended {
    fn folder_changed(&self, _: String) {}
    fn signed_out(&self) {
        *self.0.lock().unwrap() += 1;
    }
    fn wiped(&self) {}
    fn transfers_changed(&self) {}
    fn transfer_progress(&self, _: i64, _: i64, _: i64, _: i64) {}
    fn transfer_notice(&self, _: String) {}
}

fn hearth(origin: &str, dir: &std::path::Path, secrets: Arc<Mem>) -> Arc<Hearth> {
    hearth_told(origin, dir, secrets, Arc::new(Quiet))
}

fn hearth_told(origin: &str, dir: &std::path::Path, secrets: Arc<Mem>, observer: Arc<dyn CoreObserver>) -> Arc<Hearth> {
    let config = CoreConfig {
        origin: origin.into(),
        data_dir: dir.display().to_string(),
        platform: "android".into(),
        build: 1,
        version: "0.1.0".into(),
        device_name: "Test phone".into(),
    };
    Hearth::new(config, secrets, observer).unwrap()
}

/// Waits (up to 10 s) until `f` holds.
async fn until(what: &str, mut f: impl FnMut() -> bool) {
    let start = Instant::now();
    while !f() {
        assert!(start.elapsed() < Duration::from_secs(10), "waited too long for {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// A POST to the stand-in's own controls: the test runner's call, plain
/// HTTP over a socket, never through the core.
fn post(origin: &str, path: &str, body: &str) -> serde_json::Value {
    use std::io::{Read, Write};
    let host = origin.trim_start_matches("http://");
    let mut s = std::net::TcpStream::connect(host).unwrap();
    let req = format!(
        "POST {path} HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    s.write_all(req.as_bytes()).unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    serde_json::from_str(out.split("\r\n\r\n").nth(1).unwrap_or("")).unwrap_or(serde_json::Value::Null)
}

fn text(m: &TalkMessage) -> String {
    match &m.body {
        TalkBody::Text { text } => text.clone(),
        other => format!("{other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn talk_end_to_end() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let secrets = Arc::new(Mem::default());
    let h = hearth(&s.1, dir.path(), secrets.clone());
    let SignInStep::SignedIn { .. } = h.sign_in("demo".into(), "demo".into()).await.unwrap() else { panic!() };
    let told = Arc::new(Told::default());
    let talk = h.clone().talk(told.clone()).unwrap();
    assert_eq!(talk.key_state(), TalkKeyState::Unavailable, "nothing kept yet");

    // Open: Hearth's sealed copy, the keys, the list.
    assert_eq!(talk.open().await.unwrap(), TalkKeyState::Ready);
    let rooms = talk.rooms().unwrap();
    let names: Vec<_> = rooms.iter().map(|r| r.name.as_str()).collect();
    assert!(names.contains(&"Ben Okafor") && names.contains(&"Weekend trip"), "{names:?}");
    let ben = rooms.iter().find(|r| r.name == "Ben Okafor").unwrap();
    assert_eq!(ben.kind, TalkRoomKind::Direct);
    assert_eq!(ben.unread, 1);
    assert_eq!(ben.last.as_ref().unwrap().text, "Great, I'll bring the map.");
    let room = ben.id;

    // The chat: opened, the reaction folded, own message read by Ben.
    talk.sync_room(room).await.unwrap();
    let page = talk.messages(room, None, 50).unwrap();
    assert_eq!(
        page.iter().map(text).collect::<Vec<_>>(),
        ["Hi! Are you coming on Saturday?", "Yes, see you at ten.", "Great, I'll bring the map."]
    );
    assert!(page[1].own);
    assert_eq!(page[1].status, TalkStatus::Read);
    assert_eq!(page[1].reactions, vec![TalkReaction { emoji: "👍".into(), count: 1, mine: false }]);
    talk.mark_read(room).await.unwrap();
    assert_eq!(talk.room(room).unwrap().unwrap().unread, 0);
    assert_eq!(talk.unread_total().unwrap(), 2, "the group's two");

    // A send over the live stream: shown at once, numbered, Ben reads it
    // and answers.
    talk.start();
    let sent = talk.send_text(room, "Shall I bring lunch?".into(), Some(page[2].key.clone())).unwrap();
    assert_eq!(sent.status, TalkStatus::Sending);
    assert_eq!(sent.reply_to.as_ref().unwrap().text, "Great, I'll bring the map.");
    until("Ben's answer", || {
        let page = talk.messages(room, None, 50).unwrap();
        page.iter().any(|m| text(m) == "Got it: Shall I bring lunch?")
            && page.iter().any(|m| m.key == sent.key && m.status == TalkStatus::Read)
    })
    .await;

    // Typing over the stream.
    post(&s.1, "/standin/talk/typing", &format!("{{\"room\":{room}}}"));
    until("Ben typing", || told.typing.lock().unwrap().iter().any(|(r, n)| *r == room && n == &["Ben Okafor"])).await;

    // A file sealed into the chat and opened again.
    let photo = dir.path().join("photo.jpg");
    let bytes: Vec<u8> = (0..200_000u32).map(|i| (i % 253) as u8).collect();
    std::fs::write(&photo, &bytes).unwrap();
    let m = talk
        .send_file(
            room,
            photo.display().to_string(),
            "image/jpeg".into(),
            "photo.jpg".into(),
            640,
            480,
            "".into(),
            None,
        )
        .unwrap();
    assert!(matches!(m.body, TalkBody::Photo { ref media, .. } if media.width == 640));
    until("the photo numbered", || talk.messages(room, None, 50).unwrap().iter().any(|x| x.key == m.key && x.seq > 0))
        .await;
    let opened = talk.attachment(room, m.key.clone()).await.unwrap();
    assert_eq!(std::fs::read(&opened).unwrap(), bytes);

    // A reaction from the person, folded in after it is numbered.
    talk.react(room, page[0].key.clone(), "❤️".into()).unwrap();
    until("the reaction", || {
        talk.messages(room, None, 50).unwrap()[0].reactions.iter().any(|r| r.emoji == "❤️" && r.mine)
    })
    .await;

    // A call started here: LiveKit's token and a 32-byte key.
    let call = talk.start_call(room, true).await.unwrap();
    assert_eq!(call.key.len(), 32);
    assert!(call.video && call.url.starts_with("wss://") && !call.token.is_empty());
    talk.left_call(call.call_id);
    talk.decline_call(room, call.call_id).await.unwrap();

    // Talk's VoIP token, registered (an Android build here: no APNs
    // environment), so Ben's call is pushed to it as Hearth would.
    let token = "fcm-talk-token-0123456789".to_string();
    talk.register_push(token.clone(), None).await.unwrap();
    let tokens = post(&s.1, "/standin/talk/push", "{}")["tokens"].clone();
    assert_eq!(tokens, serde_json::json!([{"kind": "voip", "token": token}]));
    // An APNs environment from an Android build is refused, as by Hearth.
    assert!(talk.register_push(token.clone(), Some("production".into())).await.is_err());

    // Ben calls: the invite, then joining gives the key Ben sealed.
    let rang = post(&s.1, "/standin/talk/ring", &format!("{{\"room\":{room}}}"));
    until("the call", || told.invites.lock().unwrap().iter().any(|i| i.caller_name == "Ben Okafor")).await;
    let invite = told.invites.lock().unwrap().last().cloned().unwrap();
    assert_eq!(invite.call_id, rang["call"].as_i64().unwrap());
    // The push reached the VoIP token, and reads as the call (no key in it).
    let pushes = post(&s.1, "/standin/talk/push", "{}")["pushes"].clone();
    let payload = pushes[0]["payload"].as_str().unwrap().to_string();
    assert!(!payload.contains("key"));
    let pushed = call_push(payload).unwrap();
    assert_eq!((pushed.call_id, pushed.room_id, pushed.state), (invite.call_id, room, CallPushState::Ring));
    assert_eq!(pushed.caller_name, "Ben Okafor");
    let joined = talk.join_call(room, invite.call_id).await.unwrap();
    let want = base64::engine::general_purpose::STANDARD.decode(rang["key"].as_str().unwrap()).unwrap();
    assert_eq!(joined.key, want, "the key Ben sealed into the room");

    // Offline: a send waits; the app starts again; back online it goes.
    talk.stop();
    post(&s.1, "/standin/network", "{\"up\":false}");
    let waiting = talk.send_text(room, "Sent from the tunnel".into(), None).unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(talk.messages(room, None, 50).unwrap().last().unwrap().status, TalkStatus::Sending);
    drop(talk);
    drop(h);
    let h = hearth(&s.1, dir.path(), secrets.clone());
    assert!(h.restore_kept().unwrap().is_some());
    let talk = h.clone().talk(told.clone()).unwrap();
    assert_eq!(talk.key_state(), TalkKeyState::Ready, "the keys open from the secret store, without Hearth");
    let last = talk.messages(room, None, 50).unwrap().pop().unwrap();
    assert_eq!((last.key.as_str(), last.status.clone()), (waiting.key.as_str(), TalkStatus::Sending));
    post(&s.1, "/standin/network", "{\"up\":true}");
    assert_eq!(talk.open().await.unwrap(), TalkKeyState::Ready);
    until("the waiting send", || {
        talk.messages(room, None, 50).unwrap().iter().any(|m| m.key == waiting.key && m.seq > 0)
    })
    .await;

    // Signing out takes Talk's keys out of the secret store.
    assert!(secrets.0.lock().unwrap().keys().any(|k| k.starts_with("talk.")));
    h.sign_out().await;
    assert!(!secrets.0.lock().unwrap().keys().any(|k| k.starts_with("talk.")), "Talk's keys left with the account");
}

/// Hearth Talk signed in by the Hearth app (the app handoff): the code
/// gives Talk a sign-in of its own, kept in its own secret store; Talk's
/// sign-out leaves Hearth signed in; Hearth's sign-out ends Talk's.
#[tokio::test(flavor = "multi_thread")]
async fn talk_signed_in_by_hearth() {
    let s = standin();
    let (one, two, three) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let h = hearth(&s.1, one.path(), Arc::new(Mem::default()));
    let SignInStep::SignedIn { .. } = h.sign_in("demo".into(), "demo".into()).await.unwrap() else { panic!() };

    let talk_secrets = Arc::new(Mem::default());
    let talk_app = hearth(&s.1, two.path(), talk_secrets.clone());
    let code = h.app_handoff("talk".into()).await.unwrap();
    let SignInStep::SignedIn { account } = talk_app.sign_in_handoff(code.clone()).await.unwrap() else { panic!() };
    assert_eq!(account.username, "demo");
    assert!(!talk_secrets.0.lock().unwrap().is_empty(), "the session is kept in Talk's own secret store");
    let talk = talk_app.clone().talk(Arc::new(Told::default())).unwrap();
    assert_eq!(talk.open().await.unwrap(), TalkKeyState::Ready);
    // A code works once.
    let ended = Arc::new(Ended::default());
    let again = hearth_told(&s.1, three.path(), Arc::new(Mem::default()), ended.clone());
    assert!(matches!(again.sign_in_handoff(code).await, Err(CoreError::Refused { status: 401, .. })));

    // Talk's sign-out leaves Hearth signed in.
    talk_app.sign_out().await;
    h.refresh_account().await.unwrap();

    // Hearth's sign-out ends Talk's session: Talk's own next call hears
    // 401, and Talk's app is signed out by the core (told, its keys gone).
    let code = h.app_handoff("talk".into()).await.unwrap();
    let SignInStep::SignedIn { .. } = again.sign_in_handoff(code).await.unwrap() else { panic!() };
    let talk = again.clone().talk(Arc::new(Told::default())).unwrap();
    assert_eq!(talk.open().await.unwrap(), TalkKeyState::Ready);
    h.sign_out().await;
    assert!(matches!(talk.sync_rooms().await, Err(CoreError::SignedOut)));
    assert_eq!(*ended.0.lock().unwrap(), 1, "Talk's app told it is signed out");
    assert!(again.account().is_none(), "the session forgotten");
    assert!(again.clone().talk(Arc::new(Told::default())).is_err());
}

/// Each sign-in is a session of its own, as on Hearth: signing one out
/// leaves the others; a handed-off session ends with its parent alone.
#[tokio::test(flavor = "multi_thread")]
async fn each_sign_in_is_its_own_session() {
    let s = standin();
    let dirs: Vec<_> = (0..3).map(|_| tempfile::tempdir().unwrap()).collect();
    let first = hearth(&s.1, dirs[0].path(), Arc::new(Mem::default()));
    let second = hearth(&s.1, dirs[1].path(), Arc::new(Mem::default()));
    let child = hearth(&s.1, dirs[2].path(), Arc::new(Mem::default()));
    for h in [&first, &second] {
        let SignInStep::SignedIn { .. } = h.sign_in("demo".into(), "demo".into()).await.unwrap() else { panic!() };
    }
    let code = first.app_handoff("talk".into()).await.unwrap();
    let SignInStep::SignedIn { .. } = child.sign_in_handoff(code).await.unwrap() else { panic!() };
    // A handed-off session hands nothing on.
    assert!(child.app_handoff("talk".into()).await.is_err());

    // The child's sign-out leaves its parent.
    child.sign_out().await;
    first.refresh_account().await.unwrap();
    // One direct session's sign-out leaves the other.
    let code = first.app_handoff("talk".into()).await.unwrap();
    let child = hearth(&s.1, dirs[2].path(), Arc::new(Mem::default()));
    let SignInStep::SignedIn { .. } = child.sign_in_handoff(code).await.unwrap() else { panic!() };
    second.sign_out().await;
    first.refresh_account().await.unwrap();
    child.refresh_account().await.unwrap();
    // The parent's sign-out ends its child.
    first.sign_out().await;
    assert!(matches!(child.refresh_account().await, Err(CoreError::SignedOut)));
}
