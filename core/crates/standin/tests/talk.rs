//! Talk end to end, as an app uses it (the UniFFI surface), against the
//! stand-in binary, whose messages are sealed by Hearth's own crypto:
//! open (Hearth's sealed copy released), the list and a chat opened,
//! a send shown at once then numbered, Ben's answer and read mark over
//! the live stream, typing, a file sealed and opened again, a send made
//! offline that survives a restart, and calls (start, an incoming one
//! joined with the caller's key), and signing out taking Talk's keys out
//! of the secret store. Standard rooms: unsealed messages both ways,
//! the Copilot, bots, guests and polls.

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
    streams: Mutex<usize>,
    typing: Mutex<Vec<(i64, Vec<String>)>>,
    invites: Mutex<Vec<CallInvite>>,
    rooms: Mutex<Vec<i64>>,
}
impl TalkObserver for Told {
    fn stream_resumed(&self) {
        *self.streams.lock().unwrap() += 1;
    }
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
    fn ring_stopped(&self, _: i64, _: i64) {}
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
async fn a_resumed_stream_wakes_the_open_chat_to_fetch_missed_messages() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let h = hearth(&s.1, dir.path(), Arc::new(Mem::default()));
    assert!(matches!(h.sign_in("demo".into(), "demo".into()).await.unwrap(), SignInStep::SignedIn { .. }));
    let told = Arc::new(Told::default());
    let talk = h.clone().talk(told.clone()).unwrap();
    talk.open().await.unwrap();
    let room = talk.rooms().unwrap().into_iter().find(|r| r.name == "Ben Okafor").unwrap().id;
    talk.sync_room(room).await.unwrap();
    talk.mark_read(room).await.unwrap();
    talk.start();
    until("the first stream", || *told.streams.lock().unwrap() > 0).await;
    talk.stop();
    let post_sticker =
        || post(&s.1, "/standin/talk/pack-sticker", &format!("{{\"room\":{room}}}"))["seq"].as_i64().unwrap();
    let first = post_sticker();
    let later = post_sticker();
    assert!(!talk.messages(room, None, 50).unwrap().iter().any(|m| m.seq >= first));
    talk.start();
    until("stream resumed", || *told.streams.lock().unwrap() > 1).await;
    // The list supplied only the last line. The foreground chat fetches
    // its page on this callback, without sending a reply or reopening.
    let before = talk.messages(room, None, 50).unwrap();
    assert!(before.iter().any(|m| m.seq == later));
    assert!(!before.iter().any(|m| m.seq == first));
    talk.sync_room(room).await.unwrap();
    let after = talk.messages(room, None, 50).unwrap();
    assert!(after.iter().any(|m| m.seq == first));
    assert_eq!(talk.room(room).unwrap().unwrap().unread, 2);
    talk.read_visible(room, first).await.unwrap();
    assert_eq!(talk.room(room).unwrap().unwrap().unread, 1);
    talk.stop();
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
    // The reaction has sequence 4. It does not get its own bubble.
    // No outgoing message or stream event can supply the receipt here.
    assert_eq!(page[2].seq, 3);
    talk.read_visible(room, page[2].seq).await.unwrap();
    assert_eq!(talk.room(room).unwrap().unwrap().unread, 0);
    assert_eq!(talk.unread_total().unwrap(), 2, "the group's two");
    let group = rooms.iter().find(|r| r.name == "Weekend trip").unwrap().id;
    talk.sync_room(group).await.unwrap();
    let group_page = talk.messages(group, None, 50).unwrap();
    assert_eq!(group_page.len(), 2);
    talk.read_visible(group, group_page[0].seq).await.unwrap();
    assert_eq!(talk.room(group).unwrap().unwrap().unread, 1, "the next bubble is off screen");
    talk.sync_rooms().await.unwrap();
    assert_eq!(talk.room(room).unwrap().unwrap().unread, 0, "the server received the read");
    assert_eq!(talk.room(group).unwrap().unwrap().unread, 1, "only the visible bubble reached the server");
    talk.mark_read(group).await.unwrap();
    assert_eq!(talk.unread_total().unwrap(), 0, "the explicit list action reads the whole group");

    // A send over the live stream: shown at once, numbered, Ben reads it
    // and answers.
    talk.start();
    until("the stream opened", || *told.streams.lock().unwrap() > 0).await;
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
    let row = talk.rooms().unwrap().into_iter().find(|r| r.id == room).unwrap();
    assert_eq!(row.typing, ["Ben Okafor"], "in the list too");
    until("Ben stopped", || told.typing.lock().unwrap().last().is_some_and(|(r, n)| *r == room && n.is_empty())).await;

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

    // A sticker of a pack from Ben, as Hearth's web writes it since
    // 2026-12-11 (`sticker` an object, not `true`): drawn as a sticker,
    // never Unreadable; its picture is the server's, opened as it is.
    post(&s.1, "/standin/talk/pack-sticker", &format!("{{\"room\":{room}}}"));
    until("Ben's sticker", || {
        talk.messages(room, None, 50).unwrap().iter().any(|x| matches!(x.body, TalkBody::Sticker { .. }))
    })
    .await;
    let sticker = talk
        .messages(room, None, 50)
        .unwrap()
        .into_iter()
        .rfind(|x| !x.own && matches!(x.body, TalkBody::Sticker { .. }))
        .unwrap();
    assert!(matches!(sticker.body, TalkBody::Sticker { ref media } if media.width == 256), "{:?}", sticker.body);
    let last = talk.room(room).unwrap().unwrap().last.unwrap();
    assert_eq!((last.kind, last.text.as_str()), (TalkKind::Sticker, "Sticker"));
    let picture = talk.attachment(room, sticker.key.clone()).await.unwrap();
    assert!(std::fs::read(&picture).unwrap().starts_with(b"\x89PNG"), "the stand-in's picture");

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

    // Hanging up tells Hearth: a direct chat's call is over at once, for
    // both sides, rather than when LiveKit notices this device gone.
    until("the declined call gone", || talk.room(room).unwrap().unwrap().call.is_none()).await;
    let call = talk.start_call(room, false).await.unwrap();
    until("the call going on", || talk.room(room).unwrap().unwrap().call.is_some()).await;
    talk.hang_up_call(call.call_id).await;
    until("the call over after the hang-up", || talk.room(room).unwrap().unwrap().call.is_none()).await;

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
    // Whose it is: demo's (1), nobody else's on this phone.
    let kept = |id: i64| KeptAccount::Kept {
        account: format!(
            r##"{{"user_id":{id},"username":"u","display_name":"U","apps":[],"instance_name":"H","primary":"#0066cc"}}"##
        ),
    };
    assert!(!push_is_anothers(payload.clone(), kept(1)));
    assert!(push_is_anothers(payload.clone(), kept(2)) && push_is_anothers(payload.clone(), KeptAccount::Nobody));
    let pushed = call_push(payload).unwrap();
    assert_eq!((pushed.call_id, pushed.room_id, pushed.state), (invite.call_id, room, CallPushState::Ring));
    assert_eq!(pushed.caller_name, "Ben Okafor");
    let want = base64::engine::general_purpose::STANDARD.decode(rang["key"].as_str().unwrap()).unwrap();
    // Calling back while Ben's call goes on joins his, with his key.
    let back = talk.start_call(room, false).await.unwrap();
    assert_eq!((back.call_id, &back.key), (invite.call_id, &want), "Ben's call and its key, not a new one's");
    talk.left_call(back.call_id);
    let joined = talk.join_call(room, invite.call_id).await.unwrap();
    assert_eq!(joined.key, want, "the key Ben sealed into the room");
    // End for everyone (either person may in a direct chat): the call is
    // over for both.
    assert!(talk.end_call(room, invite.call_id).await.unwrap(), "ended");
    until("the call over for everyone", || talk.room(room).unwrap().unwrap().call.is_none()).await;
    // Ben calls a group: it rings by the group's name, not his.
    let group = talk.rooms().unwrap().into_iter().find(|r| r.name == "Weekend trip").unwrap().id;
    let rang = post(&s.1, "/standin/talk/ring", &format!("{{\"room\":{group}}}"));
    until("the group's call", || {
        told.invites.lock().unwrap().iter().any(|i| i.room_id == group && i.caller_name == "Weekend trip")
    })
    .await;
    talk.decline_call(group, rang["call"].as_i64().unwrap()).await.unwrap();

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

/// A Standard room end to end: made as one from the app (the kind sent,
/// the room marked), messages written unsealed and read back, Ben's answer,
/// the Copilot typing then answering as the server, what only the server
/// writes (a webhook's line, a guest's, a poll with a vote counted, the
/// Copilot's refusal) shown under their names, a vote given from here, a
/// reaction and an edit in generation 0; an Encrypted group made beside it
/// stays sealed.
/// The composer's picker (stickers.rs) against the stand-in, in Ben's
/// Encrypted chat: the person's pack from Telegram and an admin's pack
/// listed, GIFs off (no GIPHY key); a pack's sticker sent by reference
/// and an admin's sealed into the chat, each read by Ben as the web sends
/// them (the stand-in takes nothing unsealed in an Encrypted room); the
/// recent list kept newest first; a GIF sent by GIPHY's address and one
/// of another address refused; a transcript kept on the device alone.
#[tokio::test(flavor = "multi_thread")]
async fn picker_stickers_gifs_and_transcripts() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let h = hearth(&s.1, dir.path(), Arc::new(Mem::default()));
    let SignInStep::SignedIn { .. } = h.sign_in("demo".into(), "demo".into()).await.unwrap() else { panic!() };
    let talk = h.clone().talk(Arc::new(Told::default())).unwrap();
    assert_eq!(talk.open().await.unwrap(), TalkKeyState::Ready);
    let room = talk.rooms().unwrap().into_iter().find(|r| r.name == "Ben Okafor").unwrap();
    assert!(!room.standard, "Ben's chat is Encrypted");
    let room = room.id;
    talk.sync_room(room).await.unwrap();
    talk.start();

    let picker = talk.sticker_picker().await.unwrap();
    assert!(!picker.gifs, "the stand-in has no GIPHY key");
    assert!(picker.recent.is_empty());
    let titles: Vec<_> = picker.packs.iter().map(|p| p.title.as_str()).collect();
    assert_eq!(titles, ["Stand-in pack", "Admin pack"]);
    let pack = &picker.packs[0];
    assert_eq!(pack.state, TalkPackState::Ready);
    let blue = pack.stickers[0].clone();
    assert!(blue.animated && !blue.sealed && blue.set == 12);
    let wave = picker.packs[1].stickers[0].clone();
    assert!(wave.sealed && wave.mime == "image/png");
    // The picker's still and the chat's picture come from the server.
    let still = talk.sticker_picture(blue.clone(), true).await.unwrap();
    assert!(std::fs::read(&still).unwrap().starts_with(b"\x89PNG"));

    // A pack's sticker by reference: Ben reads which one it is.
    let sent = talk.send_sticker(room, blue.clone()).await.unwrap();
    assert!(matches!(sent.body, TalkBody::Sticker { ref media } if media.width == 256));
    let read_by_ben = |want: &str| {
        let want = format!("Got it: {want}");
        talk.messages(room, None, 100).unwrap().iter().any(|m| text(m) == want)
    };
    until("Ben reads the pack's sticker", || read_by_ben("sticker 302 of pack 12")).await;
    // Its picture opens from the server's (no key in the message).
    let picture = talk.attachment(room, sent.key.clone()).await.unwrap();
    assert!(std::fs::read(&picture).unwrap().starts_with(b"\x89PNG"));

    // An admin's pack's sticker: its picture sealed into the chat.
    let sealed = talk.send_sticker(room, wave.clone()).await.unwrap();
    until("Ben reads the sealed sticker", || read_by_ben("sealed sticker Wave")).await;
    until("the sealed sticker numbered", || {
        talk.messages(room, None, 100).unwrap().iter().any(|m| m.key == sealed.key && m.seq > 0)
    })
    .await;
    let opened = talk.attachment(room, sealed.key.clone()).await.unwrap();
    assert!(std::fs::read(&opened).unwrap().starts_with(b"\x89PNG"), "opened from the chat's sealed copy");

    // The recent list, newest first, kept across a new reading.
    let recent: Vec<_> = talk.sticker_picker().await.unwrap().recent.into_iter().map(|s| (s.id, s.sealed)).collect();
    assert_eq!(recent, [(9, true), (302, false)]);
    talk.send_sticker(room, blue.clone()).await.unwrap();
    let recent: Vec<_> = talk.sticker_picker().await.unwrap().recent.into_iter().map(|s| s.id).collect();
    assert_eq!(recent, [302, 9], "sent again: to the front, once");

    // GIFs: none while off; one of GIPHY's goes by its address.
    assert!(talk.gif_search(TalkGifKind::Gifs, "cat".into()).await.unwrap().is_empty());
    let gif = TalkGif {
        kind: "gif".into(),
        id: "xT9IgG50Fb7Mi0prBC".into(),
        title: "Wave".into(),
        webp: "https://media2.giphy.com/media/xT9IgG50Fb7Mi0prBC/200.webp".into(),
        width: 356,
        height: 200,
        page: "https://giphy.com/gifs/xT9IgG50Fb7Mi0prBC".into(),
        preview: String::new(),
    };
    let m = talk.send_gif(room, gif.clone()).unwrap();
    assert!(matches!(m.body, TalkBody::Gif { ref title, width: 356, .. } if title == "Wave"));
    until("Ben reads the GIF", || read_by_ben("GIF xT9IgG50Fb7Mi0prBC")).await;
    let elsewhere = TalkGif { webp: "https://evil.example/a.webp".into(), ..gif };
    assert!(talk.send_gif(room, elsewhere).is_err(), "only GIPHY's addresses");
    assert!(talk.gif_picture("https://evil.example/a.webp".into()).await.is_err());

    // A link's preview made on this device goes inside the message, its
    // picture sealed into the chat; the card shows and its picture opens
    // from the chat (never from the page).
    let pic = dir.path().join("page.png");
    std::fs::write(&pic, b"\x89PNG\r\n\x1a\npreview").unwrap();
    let preview = TalkLinkPreview {
        url: "https://example.com/hike".into(),
        title: "Kinder Scout".into(),
        text: "The highest point".into(),
        site: "Example".into(),
        picture: Some(pic.display().to_string()),
    };
    let m = talk.send_text_with_preview(room, "See https://example.com/hike".into(), None, preview).unwrap();
    assert_eq!(
        m.preview.as_ref().map(|c| (c.title.as_str(), c.has_picture)),
        Some(("Kinder Scout", false)),
        "waiting: no attachment yet"
    );
    until("Ben reads the words", || read_by_ben("See https://example.com/hike")).await;
    until("the card numbered with its picture", || {
        talk.messages(room, None, 100)
            .unwrap()
            .iter()
            .any(|x| x.key == m.key && x.seq > 0 && x.preview.as_ref().is_some_and(|c| c.has_picture))
    })
    .await;
    let opened = talk.preview_picture(room, m.key.clone()).await.unwrap();
    assert!(std::fs::read(&opened).unwrap().ends_with(b"preview"));
    assert!(talk.link_preview("no link here".into()).await.unwrap().is_none());
    assert!(talk.link_preview("https://127.0.0.1/".into()).await.unwrap().is_none(), "never a local address");

    // Forwarded: a pack's sticker goes by reference again, marked with
    // whose it was; Ben reads which sticker it is.
    let count = talk.messages(room, None, 200).unwrap().len();
    talk.forward(room, sent.key.clone(), vec![room]).await.unwrap();
    let copy = talk.messages(room, None, 200).unwrap().into_iter().skip(count).find(|x| x.own).unwrap();
    assert!(matches!(copy.body, TalkBody::Sticker { .. }), "{:?}", copy.body);
    assert!(copy.forwarded_from.is_some(), "marked as forwarded");
    until("Ben reads the forwarded sticker", || {
        talk.messages(room, None, 200).unwrap().iter().filter(|m| text(m) == "Got it: sticker 302 of pack 0").count()
            == 1
    })
    .await;

    // A voice note's words stay on the device.
    assert_eq!(talk.transcript(room, sent.key.clone()), None);
    talk.keep_transcript(room, sent.key.clone(), "see you at ten".into()).unwrap();
    assert_eq!(talk.transcript(room, sent.key.clone()).as_deref(), Some("see you at ten"));
    // Played marks stay on the device too.
    assert!(!talk.voice_played(room, sent.key.clone()));
    talk.mark_voice_played(room, sent.key.clone()).unwrap();
    assert!(talk.voice_played(room, sent.key.clone()));
    let order = vec![
        TalkQueueItem { key: "a".into(), voice: true },
        TalkQueueItem { key: "b".into(), voice: true },
        TalkQueueItem { key: "c".into(), voice: false },
    ];
    assert_eq!(talk_next_voice(order.clone(), "a".into()).as_deref(), Some("b"));
    assert_eq!(talk_next_voice(order, "b".into()), None);
    talk.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn standard_room_end_to_end() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let h = hearth(&s.1, dir.path(), Arc::new(Mem::default()));
    let SignInStep::SignedIn { .. } = h.sign_in("demo".into(), "demo".into()).await.unwrap() else { panic!() };
    let told = Arc::new(Told::default());
    let talk = h.clone().talk(told.clone()).unwrap();
    assert_eq!(talk.open().await.unwrap(), TalkKeyState::Ready);
    talk.start();

    // The seeded rooms are Encrypted; a group made as Standard is marked,
    // one made as Encrypted is not.
    assert!(talk.rooms().unwrap().iter().all(|r| !r.standard));
    let room = talk.create_group("Team".into(), vec![4, 5], true).await.unwrap();
    let sealed = talk.create_group("Private".into(), vec![4, 5], false).await.unwrap();
    assert!(talk.room(room).unwrap().unwrap().standard);
    assert!(!talk.room(sealed).unwrap().unwrap().standard);

    // A send: unsealed bytes on the wire (the stand-in refuses a sealed
    // one here), numbered, Ben's answer; the Copilot types, then answers
    // as the server, named, with the bot mark.
    let sent = talk.send_text(room, "@Copilot when does the train leave?".into(), None).unwrap();
    until("the Copilot's answer", || {
        let page = talk.messages(room, None, 50).unwrap();
        page.iter().any(|m| m.key == sent.key && m.seq > 0)
            && page.iter().any(|m| text(m) == "Got it: @Copilot when does the train leave?")
            && page.iter().any(|m| m.bot && m.sender_name == "Copilot")
    })
    .await;
    assert!(told.typing.lock().unwrap().iter().any(|(r, n)| *r == room && n == &["Copilot"]), "the Copilot typing");
    let page = talk.messages(room, None, 50).unwrap();
    let answer = page.iter().find(|m| m.bot).unwrap();
    assert_eq!((answer.sender_id, answer.own, answer.guest, answer.refused), (0, false, false, false));
    assert_eq!(text(answer), "The train leaves at 9:40.");
    let ben = page.iter().find(|m| m.sender_id == 4).unwrap();
    assert_eq!((ben.sender_name.as_str(), ben.bot), ("Ben Okafor", false));

    // What only the server writes.
    post(&s.1, "/standin/talk/bots", &format!("{{\"room\":{room}}}"));
    until("the bots' lines", || talk.messages(room, None, 50).unwrap().iter().any(|m| m.refused)).await;
    let page = talk.messages(room, None, 50).unwrap();
    let ci = page.iter().find(|m| text(m) == "Build 412 passed").unwrap();
    assert_eq!((ci.sender_name.as_str(), ci.bot, ci.guest), ("CI", true, false));
    let guest = page.iter().find(|m| text(m) == "Hello from the front desk").unwrap();
    assert_eq!((guest.sender_name.as_str(), guest.bot, guest.guest), ("Ada", false, true));
    assert!(guest.sender_id < 0);
    let refusal = page.iter().find(|m| m.refused).unwrap();
    assert_eq!(
        (refusal.sender_name.as_str(), text(refusal).as_str()),
        ("Copilot", "Copilot is not available right now.")
    );
    let poll = page.iter().find(|m| matches!(m.body, TalkBody::Poll { .. })).unwrap().clone();
    let TalkBody::Poll { question, options } = &poll.body else { unreachable!() };
    assert_eq!(question, "Lunch on Friday?");
    assert_eq!(
        options.iter().map(|o| (o.text.as_str(), o.emoji.as_str(), o.votes, o.mine)).collect::<Vec<_>>(),
        [
            ("Pizza", "1\u{FE0F}\u{20E3}", 1, false),
            ("Salad", "2\u{FE0F}\u{20E3}", 0, false),
            ("Soup", "3\u{FE0F}\u{20E3}", 0, false)
        ]
    );
    assert_eq!((poll.sender_name.as_str(), poll.bot), ("Poll", true));
    // The list's line: the newest, under its writer's name.
    let last = talk.room(room).unwrap().unwrap().last.unwrap();
    assert_eq!(
        (last.sender_name.as_deref(), last.text.as_str()),
        (Some("Copilot"), "Copilot is not available right now.")
    );

    // A vote from here is the option's reaction, in generation 0.
    talk.react(room, poll.key.clone(), options[1].emoji.clone()).unwrap();
    until("the vote", || {
        talk.messages(room, None, 50).unwrap().iter().any(|m| match &m.body {
            TalkBody::Poll { options, .. } => options[1].votes == 1 && options[1].mine,
            _ => false,
        })
    })
    .await;

    // An edit of one's own message, unsealed too.
    talk.edit(room, sent.key.clone(), "@Copilot when does the bus leave?".into()).unwrap();
    until("the edit", || {
        talk.messages(room, None, 50)
            .unwrap()
            .iter()
            .any(|m| m.key == sent.key && m.edited && text(m) == "@Copilot when does the bus leave?")
    })
    .await;

    // A call started in the Standard room: its notice goes unsealed, as
    // everything there (a sealed one is refused: Hearth answers 422, and
    // builds before Standard rooms ended every call there so), and
    // LiveKit's token and a 32-byte key come back.
    let call = talk.start_call(room, false).await.unwrap();
    assert_eq!(call.key.len(), 32);
    assert!(call.url.starts_with("wss://") && !call.token.is_empty());
    talk.left_call(call.call_id);

    // A new Encrypted chat's first message and a call at the same moment:
    // each would make the room's first key, and Hearth takes one. Both
    // arrive, and Ben reads the message (his answer quotes it).
    for (i, call_first) in [false, true, false, true].into_iter().enumerate() {
        let new = talk.create_group(format!("New {i}"), vec![4], false).await.unwrap();
        let words = format!("Hello {i}");
        let write = async { talk.send_text(new, words.clone(), None).unwrap() };
        let (sent, call) = if call_first {
            let (call, sent) = tokio::join!(talk.start_call(new, false), write);
            (sent, call)
        } else {
            tokio::join!(write, talk.start_call(new, false))
        };
        let call = call.expect("a call beside a new chat's first message");
        until("Ben's answer to a new chat's first message", || {
            let page = talk.messages(new, None, 50).unwrap();
            assert!(!page.iter().any(|m| m.body == TalkBody::Unreadable), "{page:?}");
            page.iter().any(|m| m.key == sent.key && m.seq > 0)
                && page.iter().any(|m| !m.own && text(m).contains(&words))
        })
        .await;
        talk.left_call(call.call_id);
    }

    // A room of one (an imported chat): made, sent to and called in.
    let alone = talk.create_group("Archive notes".into(), vec![], true).await.unwrap();
    let only = talk.send_text(alone, "A note to myself".into(), None).unwrap();
    until("the send in a room of one", || {
        talk.messages(alone, None, 50).unwrap().iter().any(|m| m.key == only.key && m.seq > 0)
    })
    .await;
    let call = talk.start_call(alone, false).await.unwrap();
    assert_eq!(call.key.len(), 32);
    // Hearth tells a call's start to every member's live stream, the
    // starter's own included: a call started here never rings here.
    until("the call's start told", || talk.room(alone).unwrap().unwrap().call.is_some()).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(told.invites.lock().unwrap().is_empty(), "a call started here rang here");
    talk.left_call(call.call_id);

    // The Encrypted group beside it still seals (the stand-in refuses an
    // unsealed message there).
    let s2 = talk.send_text(sealed, "Sealed as before".into(), None).unwrap();
    until("the sealed send", || talk.messages(sealed, None, 50).unwrap().iter().any(|m| m.key == s2.key && m.seq > 0))
        .await;
    talk.stop();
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
    // The unlock's passkey prompt is the core's own and names this server.
    let asked: serde_json::Value = serde_json::from_str(&talk.passkey_request().request_json).unwrap();
    assert_eq!(asked["rpId"], "127.0.0.1");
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

/// Pinned messages, threads and leaving a group, as the apps' message
/// menu and chat list use them: a pin shown at once and kept as Hearth
/// lists it, the pinned bar's message opened, a deletion taking its pin;
/// a reply in a thread shown in the thread and never among the chat's
/// lines, the root's count; Leave taking the group from the list.
#[tokio::test(flavor = "multi_thread")]
async fn pins_threads_and_leaving() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let h = hearth(&s.1, dir.path(), Arc::new(Mem::default()));
    let SignInStep::SignedIn { .. } = h.sign_in("demo".into(), "demo".into()).await.unwrap() else { panic!() };
    let told = Arc::new(Told::default());
    let talk = h.clone().talk(told.clone()).unwrap();
    assert_eq!(talk.open().await.unwrap(), TalkKeyState::Ready);
    talk.start();
    let room = talk.rooms().unwrap().into_iter().find(|r| r.name == "Ben Okafor").unwrap().id;
    talk.sync_room(room).await.unwrap();
    let page = talk.messages(room, None, 50).unwrap();
    let first = page[0].clone();

    // Pinned for everyone: the message says so, the bar shows it.
    talk.set_message_pinned(room, first.key.clone(), true).await.unwrap();
    let pins = talk.pins(room).unwrap();
    assert_eq!(pins.len(), 1);
    assert_eq!(text(&pins[0].message), "Hi! Are you coming on Saturday?");
    assert_eq!(pins[0].pinned_by, "Demo Person");
    assert!(talk.messages(room, None, 50).unwrap()[0].pinned);
    // A device that never held the message still opens it from the list.
    let dir2 = tempfile::tempdir().unwrap();
    let h2 = hearth(&s.1, dir2.path(), Arc::new(Mem::default()));
    let SignInStep::SignedIn { .. } = h2.sign_in("demo".into(), "demo".into()).await.unwrap() else { panic!() };
    let other = h2.clone().talk(Arc::new(Told::default())).unwrap();
    assert_eq!(other.open().await.unwrap(), TalkKeyState::Ready);
    other.sync_pins(room).await.unwrap();
    assert_eq!(text(&other.pins(room).unwrap()[0].message), "Hi! Are you coming on Saturday?");
    talk.set_message_pinned(room, first.key.clone(), false).await.unwrap();
    assert!(talk.pins(room).unwrap().is_empty());
    assert!(!talk.messages(room, None, 50).unwrap()[0].pinned);

    // One's own message pinned, then deleted for everyone: its pin goes.
    let mine = page.iter().find(|m| m.own).unwrap().clone();
    talk.set_message_pinned(room, mine.key.clone(), true).await.unwrap();
    talk.delete(room, mine.key.clone(), true).unwrap();
    // It leaves the chat at once, before Hearth has the deletion.
    assert!(talk.messages(room, None, 50).unwrap().iter().all(|m| m.key != mine.key));
    until("the deleted message's pin gone", || talk.pins(room).unwrap().is_empty()).await;
    assert!(talk.messages(room, None, 50).unwrap().iter().all(|m| m.key != mine.key && m.body != TalkBody::Deleted));

    // A thread: the reply shows in it, not in the chat; the root counts it.
    let reply = talk.send_thread_reply(room, first.key.clone(), "About Saturday".into()).unwrap();
    assert_eq!(reply.status, TalkStatus::Sending);
    let thread = talk.thread(room, first.key.clone()).unwrap();
    assert_eq!(thread.iter().map(text).collect::<Vec<_>>(), ["Hi! Are you coming on Saturday?", "About Saturday"]);
    until("the reply numbered", || {
        talk.thread(room, first.key.clone()).unwrap().last().is_some_and(|m| m.status != TalkStatus::Sending)
    })
    .await;
    until("the root's count", || talk.messages(room, None, 50).unwrap()[0].replies == 1).await;
    assert!(!talk.messages(room, None, 50).unwrap().iter().any(|m| text(m) == "About Saturday"));
    // Another device reads the thread from Hearth.
    other.sync_room(room).await.unwrap();
    assert_eq!(other.messages(room, None, 50).unwrap()[0].replies, 1);
    other.sync_thread(room, first.key.clone()).await.unwrap();
    assert_eq!(other.thread(room, first.key.clone()).unwrap().len(), 2);
    other.mark_thread_read(room, first.key.clone()).await.unwrap();

    // Leaving: a direct chat cannot be left; a group goes from the list.
    assert!(talk.leave(room).await.is_err());
    let group = talk.rooms().unwrap().into_iter().find(|r| r.name == "Weekend trip").unwrap().id;
    talk.leave(group).await.unwrap();
    assert!(talk.rooms().unwrap().iter().all(|r| r.id != group));
}

/// Deleting a chat: for oneself it goes from every device of the person's
/// and comes back empty with the next message; a group's owner deletes it
/// for everyone; a direct chat cannot be deleted for everyone.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_is_deleted() {
    let s = standin();
    let (dir, dir2) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let h = hearth(&s.1, dir.path(), Arc::new(Mem::default()));
    let h2 = hearth(&s.1, dir2.path(), Arc::new(Mem::default()));
    for h in [&h, &h2] {
        let SignInStep::SignedIn { .. } = h.sign_in("demo".into(), "demo".into()).await.unwrap() else { panic!() };
    }
    let talk = h.clone().talk(Arc::new(Told::default())).unwrap();
    let other = h2.clone().talk(Arc::new(Told::default())).unwrap();
    for t in [&talk, &other] {
        assert_eq!(t.open().await.unwrap(), TalkKeyState::Ready);
        t.start();
    }
    let room = talk.rooms().unwrap().into_iter().find(|r| r.name == "Ben Okafor").unwrap();
    assert!(!room.owner, "a direct chat has no owner");
    let room = room.id;
    for t in [&talk, &other] {
        t.sync_room(room).await.unwrap();
        assert!(t.messages(room, None, 50).unwrap().len() > 1);
    }
    let listed = |t: &Arc<Talk>, id: i64| t.rooms().unwrap().iter().any(|r| r.id == id);

    assert!(talk.delete_chat(room, true).await.is_err(), "for everyone is a group's");
    assert!(listed(&talk, room));
    talk.delete_chat(room, false).await.unwrap();
    assert!(!listed(&talk, room));
    until("the other device's list without it", || !listed(&other, room)).await;

    // Ben writes: the chat is back, with nothing from before in it.
    post(&s.1, "/standin/talk/ring", &format!("{{\"room\":{room}}}"));
    post(&s.1, "/standin/talk/pack-sticker", &format!("{{\"room\":{room}}}"));
    for t in [&talk, &other] {
        until("the chat back", || listed(t, room)).await;
        t.sync_room(room).await.unwrap();
        let page = t.messages(room, None, 50).unwrap();
        assert!(!page.is_empty() && page.iter().all(|m| text(m) != "Hi! Are you coming on Saturday?"));
    }

    // One's own group, deleted for everyone in it.
    let group = talk.create_group("Book club".into(), vec![4], false).await.unwrap();
    assert!(talk.rooms().unwrap().into_iter().find(|r| r.id == group).unwrap().owner);
    talk.delete_chat(group, true).await.unwrap();
    assert!(!listed(&talk, group));
}

/// Delete for me: anyone's message goes from every device of the
/// person's, over the live stream and, for one that was closed, as it
/// opens again; replies and pins too; and the others keep it.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_is_deleted_for_me_everywhere() {
    let s = standin();
    let (dir, dir2) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let h = hearth(&s.1, dir.path(), Arc::new(Mem::default()));
    let h2 = hearth(&s.1, dir2.path(), Arc::new(Mem::default()));
    for h in [&h, &h2] {
        let SignInStep::SignedIn { .. } = h.sign_in("demo".into(), "demo".into()).await.unwrap() else { panic!() };
    }
    let talk = h.clone().talk(Arc::new(Told::default())).unwrap();
    let other = h2.clone().talk(Arc::new(Told::default())).unwrap();
    for t in [&talk, &other] {
        assert_eq!(t.open().await.unwrap(), TalkKeyState::Ready);
        t.start();
    }
    let room = talk.rooms().unwrap().into_iter().find(|r| r.name == "Ben Okafor").unwrap().id;
    for t in [&talk, &other] {
        t.sync_room(room).await.unwrap();
    }
    let holds = |t: &Arc<Talk>, key: &str| t.messages(room, None, 50).unwrap().iter().any(|m| m.key == key);
    let page = talk.messages(room, None, 50).unwrap();
    let first = page[0].clone();
    let last = page.last().unwrap().clone();

    // Two replies on the first message, one deleted for me: the other
    // stays, and the root counts one.
    for words in ["One", "Two"] {
        talk.send_thread_reply(room, first.key.clone(), words.into()).unwrap();
    }
    until("both replies numbered", || {
        let t = talk.thread(room, first.key.clone()).unwrap();
        t.len() == 3 && t.iter().all(|m| m.status != TalkStatus::Sending)
    })
    .await;
    other.sync_thread(room, first.key.clone()).await.unwrap();
    let one = talk.thread(room, first.key.clone()).unwrap()[1].key.clone();
    talk.delete(room, one, false).unwrap();
    assert_eq!(talk.messages(room, None, 50).unwrap()[0].replies, 1, "at once");
    for t in [&talk, &other] {
        until("one reply left", || {
            t.thread(room, first.key.clone()).unwrap().len() == 2 && t.messages(room, None, 50).unwrap()[0].replies == 1
        })
        .await;
        t.sync_thread(room, first.key.clone()).await.unwrap();
        assert_eq!(t.thread(room, first.key.clone()).unwrap().len(), 2);
        assert_eq!(t.messages(room, None, 50).unwrap()[0].replies, 1);
    }

    // The newest message, on the other device live; the list's line is the
    // one before it.
    talk.delete(room, last.key.clone(), false).unwrap();
    assert!(!holds(&talk, &last.key));
    until("gone from the other device", || !holds(&other, &last.key)).await;
    other.sync_room(room).await.unwrap();
    assert!(!holds(&other, &last.key));

    // The first, Ben's and pinned, with the other device closed: it hears
    // of it from the list. Its thread goes with it.
    talk.set_message_pinned(room, first.key.clone(), true).await.unwrap();
    until("the pin on the other device", || other.pins(room).unwrap().len() == 1).await;
    other.stop();
    talk.delete(room, first.key.clone(), false).unwrap();
    assert!(!holds(&talk, &first.key) && talk.pins(room).unwrap().is_empty());
    assert!(talk.thread(room, first.key.clone()).unwrap().is_empty());
    let dir3 = tempfile::tempdir().unwrap();
    let h3 = hearth(&s.1, dir3.path(), Arc::new(Mem::default()));
    let SignInStep::SignedIn { .. } = h3.sign_in("demo".into(), "demo".into()).await.unwrap() else { panic!() };
    let fresh = h3.clone().talk(Arc::new(Told::default())).unwrap();
    assert_eq!(fresh.open().await.unwrap(), TalkKeyState::Ready);
    let start = Instant::now();
    while holds(&other, &first.key) {
        assert!(start.elapsed() < Duration::from_secs(10), "still on the device that was closed");
        other.sync_rooms().await.unwrap();
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(other.pins(room).unwrap().is_empty());
    // A new sign-in never sees it.
    fresh.sync_room(room).await.unwrap();
    assert!(!holds(&fresh, &first.key) && !holds(&fresh, &last.key));
}

/// A meeting by its link: the token read from the link; demo signed in
/// comes straight in and organises; a guest types a name, waits in the
/// lobby (the knock), sees the organiser let them in, and joins; a guest
/// turned away is told so.
#[tokio::test(flavor = "multi_thread")]
async fn meeting_by_its_link() {
    let s = standin();
    let token = meeting_token(format!("{}/meet/StandinMeetingToken_01", s.1)).unwrap();
    assert_eq!(token, "StandinMeetingToken_01");
    assert_eq!(meeting_token(format!("{}/talk/r/2", s.1)), None);

    // Demo, signed in: the organiser, in at once.
    let dir = tempfile::tempdir().unwrap();
    let h = hearth(&s.1, dir.path(), Arc::new(Mem::default()));
    let SignInStep::SignedIn { .. } = h.sign_in("demo".into(), "demo".into()).await.unwrap() else { panic!() };
    let mine = h.meeting(token.clone(), None);
    let info = mine.info().await.unwrap();
    assert_eq!(info.title, "Weekly planning");
    assert!(info.organising && info.admits && info.lobby.is_empty(), "{info:?}");
    let MeetingCallState::Joined { url, .. } = mine.call(true).await.unwrap() else { panic!("demo waits") };
    assert_eq!(url, "wss://livekit.standin");

    // A guest on a phone signed in nowhere: a name, then the lobby.
    let gdir = tempfile::tempdir().unwrap();
    let g = hearth(&s.1, gdir.path(), Arc::new(Mem::default()));
    let guest = g.meeting(token.clone(), None);
    assert_eq!(guest.info().await.unwrap().lobby, "ask");
    let info = guest.join_as_guest("Ada Visitor".into()).await.unwrap();
    assert_eq!(info.me, "Ada Visitor");
    assert!(guest.guest_token().is_some());
    assert_eq!(guest.call(false).await.unwrap(), MeetingCallState::Waiting);
    assert_eq!(guest.info().await.unwrap().lobby, "waiting");
    // The organiser sees them waiting and lets them in.
    let waiting = mine.info().await.unwrap().waiting;
    assert_eq!(waiting.iter().map(|w| w.name.as_str()).collect::<Vec<_>>(), ["Ada Visitor"]);
    mine.decide(vec![waiting[0].who], true).await.unwrap();
    let MeetingCallState::Joined { call_id, .. } = guest.call(false).await.unwrap() else { panic!("not let in") };
    assert_eq!(mine.info().await.unwrap().in_call, 2);
    guest.leave(call_id).await.unwrap();

    // Turned away: told so at the next knock.
    let other = g.meeting(token.clone(), None);
    other.join_as_guest("Bo".into()).await.unwrap();
    assert_eq!(other.call(false).await.unwrap(), MeetingCallState::Waiting);
    mine.decide(Vec::new(), false).await.unwrap();
    assert_eq!(other.call(false).await.unwrap(), MeetingCallState::TurnedAway);

    // Ended by the organiser: the link says so.
    mine.end().await.unwrap();
    assert!(guest.info().await.is_err());
}

/// A meeting held on another service names its page on the web; Talk's own
/// names none.
#[tokio::test(flavor = "multi_thread")]
async fn a_meeting_on_another_service_is_the_webs() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let guest = hearth(&s.1, dir.path(), Arc::new(Mem::default())).meeting("StandinMeetingToken_01".into(), None);
    assert_eq!(guest.info().await.unwrap().web_page, None);
    let to = format!("{}/standin/talk/meeting", s.1);
    let held = serde_json::json!({"provider": "plugnmeet"});
    reqwest::Client::new().post(to).json(&held).send().await.unwrap().error_for_status().unwrap();
    assert_eq!(guest.info().await.unwrap().web_page, Some(format!("{}/meet/StandinMeetingToken_01", s.1)));
}

/// A chat's details as the apps' details screen uses them, and the rest of
/// the web's chat tools: mute kept by Hearth (another device sees it);
/// members, adding Cara to a group and taking her out, its name, its
/// picture; the photos sent in a chat listed and opened from the list;
/// finding words among the messages held; the Copilot's draft of a reply.
#[tokio::test(flavor = "multi_thread")]
async fn details_mute_media_find_and_draft() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let h = hearth(&s.1, dir.path(), Arc::new(Mem::default()));
    let SignInStep::SignedIn { .. } = h.sign_in("demo".into(), "demo".into()).await.unwrap() else { panic!() };
    let talk = h.clone().talk(Arc::new(Told::default())).unwrap();
    assert_eq!(talk.open().await.unwrap(), TalkKeyState::Ready);
    let ben = talk.rooms().unwrap().into_iter().find(|r| r.name == "Ben Okafor").unwrap().id;
    talk.sync_room(ben).await.unwrap();

    // Mute: kept by Hearth, so another device of demo's has it too.
    talk.set_muted(ben, true).await.unwrap();
    assert!(talk.room(ben).unwrap().unwrap().muted);
    let dir2 = tempfile::tempdir().unwrap();
    let h2 = hearth(&s.1, dir2.path(), Arc::new(Mem::default()));
    let SignInStep::SignedIn { .. } = h2.sign_in("demo".into(), "demo".into()).await.unwrap() else { panic!() };
    let other = h2.clone().talk(Arc::new(Told::default())).unwrap();
    assert_eq!(other.open().await.unwrap(), TalkKeyState::Ready);
    assert!(other.room(ben).unwrap().unwrap().muted, "mute follows the person");
    talk.set_muted(ben, false).await.unwrap();
    talk.sync_rooms().await.unwrap();
    assert!(!talk.room(ben).unwrap().unwrap().muted);

    // A group of demo's own: Ben in it, Cara added then taken out.
    let group = talk.create_group("Book club".into(), vec![4], true).await.unwrap();
    let names = |m: Vec<TalkMember>| m.into_iter().map(|m| m.name).collect::<Vec<_>>();
    let members = talk.members(group).await.unwrap();
    assert!(members.iter().any(|m| m.user_id == 1 && m.owner), "{members:?}");
    talk.add_members(group, vec![5]).await.unwrap();
    assert!(names(talk.members(group).await.unwrap()).contains(&"Cara Diaz".to_string()));
    talk.remove_member(group, 5).await.unwrap();
    assert!(!names(talk.members(group).await.unwrap()).contains(&"Cara Diaz".to_string()));
    talk.set_about(group, "Reading club".into(), "".into()).await.unwrap();
    assert_eq!(talk.room(group).unwrap().unwrap().name, "Reading club");
    let pic = dir.path().join("group.png");
    std::fs::write(&pic, [0x89, b'P', b'N', b'G']).unwrap();
    talk.set_picture(group, Some(pic.display().to_string()), "image/png".into()).await.unwrap();
    assert!(talk.room(group).unwrap().unwrap().picture > 0);
    talk.set_picture(group, None, "".into()).await.unwrap();
    assert_eq!(talk.room(group).unwrap().unwrap().picture, 0);

    // A photo sent to Ben: in the chat's media, and its file opens from
    // the list on a device that never held the chat's pages.
    let photo = dir.path().join("photo.jpg");
    let bytes: Vec<u8> = (0..50_000u32).map(|i| (i % 251) as u8).collect();
    std::fs::write(&photo, &bytes).unwrap();
    let sent = talk
        .send_file(ben, photo.display().to_string(), "image/jpeg".into(), "photo.jpg".into(), 640, 480, "".into(), None)
        .unwrap();
    until("the photo numbered", || {
        talk.messages(ben, None, 50).unwrap().iter().any(|x| x.key == sent.key && x.seq > 0)
    })
    .await;
    let media = other.media(ben, TalkMediaKind::Media, None).await.unwrap();
    assert_eq!(media.len(), 1, "{media:?}");
    assert_eq!(std::fs::read(other.attachment(ben, media[0].key.clone()).await.unwrap()).unwrap(), bytes);
    assert!(other.media(ben, TalkMediaKind::File, None).await.unwrap().is_empty());

    // Finding words among the messages held, any case.
    let found = talk.find(ben, "SATURDAY".into()).unwrap();
    assert_eq!(found.iter().map(text).collect::<Vec<_>>(), ["Hi! Are you coming on Saturday?"]);
    assert!(talk.find(ben, "nowhere at all".into()).unwrap().is_empty());

    // The Copilot's draft of a reply: the words, nothing sent.
    let before = talk.messages(ben, None, 50).unwrap().len();
    let first = talk.messages(ben, None, 50).unwrap()[0].key.clone();
    assert_eq!(talk.draft_reply(ben, first).await.unwrap(), "Sounds good, see you then.");
    assert_eq!(talk.messages(ben, None, 50).unwrap().len(), before);
}

/// Messages to send later: sealed by the device and kept by Hearth with
/// their time, opened again to list them, changed (words and time), sent
/// at once, deleted; one whose keys moved on (someone taken out of the
/// group) sealed again by the device in the new keys.
#[tokio::test(flavor = "multi_thread")]
async fn messages_sent_later() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let h = hearth(&s.1, dir.path(), Arc::new(Mem::default()));
    let SignInStep::SignedIn { .. } = h.sign_in("demo".into(), "demo".into()).await.unwrap() else { panic!() };
    let talk = h.clone().talk(Arc::new(Told::default())).unwrap();
    assert_eq!(talk.open().await.unwrap(), TalkKeyState::Ready);
    let ben = talk.rooms().unwrap().into_iter().find(|r| r.name == "Ben Okafor").unwrap().id;
    talk.sync_room(ben).await.unwrap();
    let hour = 3_600_000;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;

    assert_eq!(talk.time_zone().await.unwrap(), "Africa/Lagos", "Settings' time zone");
    let first = talk.schedule(ben, "Happy birthday!".into(), now + 24 * hour, 0).await.unwrap();
    let second = talk.schedule(ben, "Bring the cake".into(), now + 2 * hour, 0).await.unwrap();
    assert_eq!(talk.room(ben).unwrap().unwrap().scheduled, 2);
    let list = talk.scheduled(ben).await.unwrap();
    assert_eq!(list.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["Bring the cake", "Happy birthday!"]);

    // New words and a new time; nothing sent yet.
    talk.edit_later(ben, first.id, Some("Happy birthday, Ben!".into()), Some(now + hour)).await.unwrap();
    let list = talk.scheduled(ben).await.unwrap();
    assert_eq!(list[0].text, "Happy birthday, Ben!");
    assert!((list[0].at_ms - (now + hour)).abs() < 1000, "{list:?}");
    assert!(!talk.messages(ben, None, 50).unwrap().iter().any(|m| text(m) == "Happy birthday, Ben!"));

    // Sent at once: in the chat, numbered, from the same sealed message.
    talk.send_later_now(ben, first.id).await.unwrap();
    talk.sync_room(ben).await.unwrap();
    assert!(talk.messages(ben, None, 50).unwrap().iter().any(|m| text(m) == "Happy birthday, Ben!" && m.seq > 0));
    talk.delete_later(ben, second.id).await.unwrap();
    assert!(talk.scheduled(ben).await.unwrap().is_empty());
    talk.sync_rooms().await.unwrap();
    assert_eq!(talk.room(ben).unwrap().unwrap().scheduled, 0);

    // The keys move on: sealed again by itself, then sent in the new keys.
    let group = talk.create_group("Trip".into(), vec![4, 5], false).await.unwrap();
    talk.send_text(group, "Hello all".into(), None).unwrap();
    until("the first message numbered", || talk.messages(group, None, 50).unwrap().iter().all(|m| m.seq > 0)).await;
    let later = talk.schedule(group, "Leaving at six".into(), now + hour, 0).await.unwrap();
    talk.remove_member(group, 5).await.unwrap();
    for _ in 0..100 {
        talk.sync_rooms().await.unwrap();
        if !talk.scheduled(group).await.unwrap()[0].stale {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    let list = talk.scheduled(group).await.unwrap();
    assert!(!list[0].stale, "sealed again: {list:?}");
    assert_eq!(list[0].text, "Leaving at six");
    talk.send_later_now(group, later.id).await.unwrap();
    talk.sync_room(group).await.unwrap();
    assert!(talk.messages(group, None, 50).unwrap().iter().any(|m| text(m) == "Leaving at six" && m.seq > 0));
}

/// Talk opened with a passkey where Hearth keeps no sealed copy: the core's
/// own prompt asks for the PRF secret at Talk's input, which no sign-in
/// prompt carries (hearth-core-session strips it), and that secret opens the
/// keys on a new device; another passkey's does not.
#[tokio::test(flavor = "multi_thread")]
async fn a_passkey_opens_talk_without_the_sealed_copy() {
    let s = standin();
    let (one, two) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let signed_in = |dir: std::path::PathBuf| {
        let origin = s.1.clone();
        async move {
            let h = hearth(&origin, &dir, Arc::new(Mem::default()));
            let SignInStep::SignedIn { .. } = h.sign_in("demo".into(), "demo".into()).await.unwrap() else { panic!() };
            h.clone().talk(Arc::new(Told::default())).unwrap()
        }
    };
    let first = signed_in(one.path().into()).await;
    assert_eq!(first.open().await.unwrap(), TalkKeyState::Ready);
    // What this passkey's PRF gives, and the wrap it lets the next device use.
    let (credential, prf) = ("Y3JlZA".to_string(), vec![7u8; 32]);
    first.add_passkey_unlock(credential.clone(), prf.clone()).await.unwrap();
    let set = reqwest::Client::new()
        .post(format!("{}/standin/talk/sealed-copy", s.1))
        .json(&serde_json::json!({"kept": false}))
        .send()
        .await
        .unwrap();
    assert_eq!(set.status(), 204);

    let next = signed_in(two.path().into()).await;
    assert_eq!(next.open().await.unwrap(), TalkKeyState::NeedsPasskey);
    let asked: serde_json::Value = serde_json::from_str(&next.passkey_request().request_json).unwrap();
    let input = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(hearth_crypt::talk::prf_input());
    assert_eq!(asked["extensions"]["prf"]["eval"]["first"], input);
    assert_eq!(asked["rpId"], "127.0.0.1");
    assert!(next.unlock_with_passkey(credential.clone(), vec![8u8; 32]).await.is_err(), "another secret");
    assert_eq!(next.unlock_with_passkey(credential, prf).await.unwrap(), TalkKeyState::Ready);
    assert!(!next.rooms().unwrap().is_empty(), "the chats open");
}

/// What Hearth's web sends into a Standard chat, read as the apps read it:
/// a link's card with its JPEG or PNG picture and without one, in the
/// chat, its picture opened; a card that cannot be read leaves the words;
/// files shown by their type, or by their name or first bytes when the
/// browser gave none, and a page or a drawing opened as its text alone.
#[tokio::test(flavor = "multi_thread")]
async fn what_the_web_sends() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let h = hearth(&s.1, dir.path(), Arc::new(Mem::default()));
    let SignInStep::SignedIn { .. } = h.sign_in("demo".into(), "demo".into()).await.unwrap() else { panic!() };
    let talk = h.clone().talk(Arc::new(Told::default())).unwrap();
    talk.open().await.unwrap();
    let room = post(&s.1, "/standin/talk/from-web", "{}")["room"].as_i64().unwrap();
    talk.sync_rooms().await.unwrap();
    let r = talk.room(room).unwrap().expect("the chat in the list");
    assert!(r.standard && r.unread > 0);
    talk.sync_room(room).await.unwrap();
    let page = talk.messages(room, None, 50).unwrap();
    let say = |words: &str| page.iter().find(|m| text(m) == words).unwrap_or_else(|| panic!("no \"{words}\"")).clone();

    for (words, title, starts) in [
        ("See https://example.org/hike", "Kinder Scout", &b"\xff\xd8\xff"[..]),
        ("See https://example.org/map", "The map", b"\x89PNG"),
    ] {
        let m = say(words);
        let card = m.preview.expect("a card");
        assert_eq!((card.title.as_str(), card.site.as_str(), card.has_picture), (title, "Example", true));
        let picture = talk.preview_picture(room, m.key).await.unwrap();
        assert!(std::fs::read(&picture).unwrap().starts_with(starts), "{picture}");
    }
    let card = say("Trains: https://example.org/trains").preview.expect("a card");
    assert_eq!((card.title.as_str(), card.has_picture), ("Trains to Edale", false));
    assert!(say("Weather: https://example.org/weather").preview.is_none(), "only the card goes");

    // Each file: how it is shown, and the ending its opened copy has.
    let media = |b: &TalkBody| match b {
        TalkBody::Photo { media, .. } => Some(("picture", media.name.clone(), media.mime.clone())),
        TalkBody::File { media, .. } => Some(("file", media.name.clone(), media.mime.clone())),
        _ => None,
    };
    for (name, shown, mime, ending) in [
        ("drawing.svg", "file", "image/svg+xml", ".svg.txt"),
        ("page.html", "file", "text/html", ".html.txt"),
        ("scan", "file", "application/octet-stream", ".bmp"),
        ("picture.bmp", "picture", "image/bmp", ".bmp"),
        ("IMG_1.HEIC", "picture", "image/heic", ".HEIC"),
        ("picture.avif", "picture", "image/avif", ".avif"),
        ("broken.png", "picture", "image/png", ".png"),
    ] {
        let m = page.iter().find(|m| media(&m.body).is_some_and(|(_, n, _)| n == name)).expect(name);
        assert_eq!(media(&m.body).unwrap(), (shown, name.to_string(), mime.to_string()));
        let first = talk.attachment(room, m.key.clone()).await.unwrap();
        assert!(first.ends_with(ending), "{name}: {first}");
        assert_eq!(talk.attachment(room, m.key.clone()).await.unwrap(), first, "opened once, then kept");
        assert!(std::path::Path::new(&first).is_file());
    }
}

/// A call's whiteboard drawn on the phone and saved: a whiteboard document
/// in the chat's folder, every member given it to change, a card of it in
/// the chat, in an Encrypted chat as in a Standard one; the next Save goes
/// over it.
#[tokio::test(flavor = "multi_thread")]
async fn a_calls_whiteboard_is_kept_in_its_chat() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let h = hearth(&s.1, dir.path(), Arc::new(Mem::default()));
    let SignInStep::SignedIn { .. } = h.sign_in("demo".into(), "demo".into()).await.unwrap() else { panic!() };
    let talk = h.clone().talk(Arc::new(Told::default())).unwrap();
    assert_eq!(talk.open().await.unwrap(), TalkKeyState::Ready);
    talk.start();
    let board = CallBoard::new();
    let at = |x, y| BoardPoint { x, y };
    board.begin("freedraw".into(), "#1e1e1e".into(), at(0.0, 0.0));
    assert_eq!(board.extend(vec![at(40.0, 10.0), at(80.0, 0.0)]).unwrap().points.len(), 3);
    board.finish();
    let picture = dir.path().join("board.png");
    std::fs::write(&picture, [&b"\x89PNG\r\n\x1a\n"[..], &[0; 25], b"\0\0\0\0IEND\xae\x42\x60\x82"].concat()).unwrap();
    let picture = picture.display().to_string();
    let board = Arc::new(board);
    for standard in [false, true] {
        let name = format!("Team/{standard}");
        let room = talk.create_group(name, vec![4, 5], standard).await.unwrap();
        let first = talk.save_board(room, board.clone(), picture.clone(), None).await.unwrap().expect("its place");
        assert!(first.starts_with(&format!("/Talk/Team-{standard}/Whiteboard 20")), "{first}");
        assert!(first.ends_with(".excalidraw.png"), "{first}");
        let card = || {
            let page = talk.messages(room, None, 50).unwrap();
            page.into_iter().find(|m| m.own && m.seq > 0 && matches!(&m.body, TalkBody::Card { .. }))
        };
        until("the card", || card().is_some()).await;
        let TalkBody::Card { kind, title, url, .. } = card().unwrap().body else { panic!() };
        assert_eq!((kind.as_str(), first.ends_with(&title), url.starts_with("/files/id/")), ("sketch", true, true));
        // Over the same file, with no second card; another board's first
        // Save finds its own name.
        let again = talk.save_board(room, board.clone(), picture.clone(), Some(first.clone())).await.unwrap();
        assert_eq!(again.as_deref(), Some(first.as_str()));
        let other = talk.save_board(room, board.clone(), picture.clone(), None).await.unwrap();
        assert!(other.is_some_and(|o| o != first));
        let page = || talk.messages(room, None, 50).unwrap();
        until("two cards", || page().iter().filter(|m| m.own && m.seq > 0).count() == 2).await;
    }
    assert!(talk.save_board(1, board, dir.path().join("none").display().to_string(), None).await.is_err());
}

/// A message to send later whose answer was lost waits once: it goes again
/// by itself. The same words sent again on purpose are another message,
/// also when Hearth had taken the first and its answers never came.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_to_send_later_waits_once_for_each_time_it_is_sent() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let h = hearth(&s.1, dir.path(), Arc::new(Mem::default()));
    let SignInStep::SignedIn { .. } = h.sign_in("demo".into(), "demo".into()).await.unwrap() else { panic!() };
    let talk = h.clone().talk(Arc::new(Told::default())).unwrap();
    assert_eq!(talk.open().await.unwrap(), TalkKeyState::Ready);
    let ben = talk.rooms().unwrap().into_iter().find(|r| r.name == "Ben Okafor").unwrap().id;
    let hour = 3_600_000;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;

    let words = || "See you at six".to_string();
    let lose = |times: u32| {
        let call = format!("POST /api/v1/talk/rooms/{ben}/scheduled");
        post(&s.1, "/standin/lose", &serde_json::json!({"call": call, "times": times}).to_string());
    };

    lose(1);
    let first = talk.schedule(ben, words(), now + hour, 0).await.unwrap();
    let list = talk.scheduled(ben).await.unwrap();
    assert_eq!(list.iter().map(|l| (l.id, l.at_ms)).collect::<Vec<_>>(), [(first.id, now + hour)]);

    lose(2);
    talk.schedule(ben, words(), now + 2 * hour, 0).await.unwrap_err();
    assert_eq!(talk.scheduled(ben).await.unwrap().len(), 2, "Hearth took it once, unheard");
    let again = talk.schedule(ben, words(), now + 3 * hour, 0).await.unwrap();
    let list = talk.scheduled(ben).await.unwrap();
    assert_eq!(list.len(), 3);
    assert!(list.iter().any(|l| (l.id, l.at_ms) == (again.id, now + 3 * hour)), "the one sent on purpose waits");
}

/// Somebody signs out with Hearth out of reach, so their session goes on
/// there. The next person on the phone takes its push tokens over, the
/// calls' and the messages' too; another phone cannot.
#[tokio::test(flavor = "multi_thread")]
async fn the_next_person_takes_the_phones_push_tokens_over() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let phone = Arc::new(Mem::default());
    let h = hearth(&s.1, dir.path(), phone.clone());
    let SignInStep::SignedIn { .. } = h.sign_in("demo".into(), "demo".into()).await.unwrap() else { panic!() };
    let alert = "fcm-alert-token-0123456789".to_string();
    let voip = "fcm-voip-token-0123456789".to_string();
    h.register_push(alert.clone(), None).await.unwrap();
    h.clone().talk(Arc::new(Told::default())).unwrap().register_push(voip.clone(), None).await.unwrap();
    post(&s.1, "/standin/network", r#"{"up":false}"#);
    h.sign_out().await;
    post(&s.1, "/standin/network", r#"{"up":true}"#);

    async fn next(h: &Hearth) {
        let SignInStep::SecondFactor { .. } = h.sign_in("twofa".into(), "twofa".into()).await.unwrap() else {
            panic!()
        };
        h.second_factor(CodeMethod::Totp, "123456".into()).await.unwrap();
    }
    let other = tempfile::tempdir().unwrap();
    let elsewhere = hearth(&s.1, other.path(), Arc::new(Mem::default()));
    next(&elsewhere).await;
    let taken = elsewhere.register_push(alert.clone(), None).await.unwrap_err();
    assert!(matches!(taken, CoreError::Refused { status: 409, .. }), "{taken:?}");

    next(&h).await;
    h.register_push(alert, None).await.unwrap();
    h.clone().talk(Arc::new(Told::default())).unwrap().register_push(voip, None).await.unwrap();
    assert_eq!(post(&s.1, "/standin/talk/push", "{}")["tokens"], serde_json::json!([]), "none of demo's is left");
}
