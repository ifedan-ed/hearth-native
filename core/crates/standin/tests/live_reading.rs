//! Not part of the suite (ignored): Talk's checks on what it opens, against
//! a real Hearth: nothing true may be refused. Two temporary accounts
//! (HN_LIVE_USER, HN_LIVE_OTHER, one HN_LIVE_PASSWORD) write to each other
//! in an Encrypted chat, an Encrypted group and a Standard group: words, an
//! edit, a reaction, a reply, a thread, a file, a message for later, a call
//! and the lines Hearth writes itself. Each reads everything, live and on a
//! device signed in afterwards; the chats are deleted at the end.
//!
//!   HN_LIVE_ORIGIN=... testrun native CHECKOUT live live_reading

use hearth_core::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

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
impl TalkObserver for Quiet {
    fn stream_resumed(&self) {}
    fn rooms_changed(&self) {}
    fn room_changed(&self, _: i64) {}
    fn typing(&self, _: i64, _: Vec<String>) {}
    fn call_incoming(&self, _: CallInvite) {}
    fn call_changed(&self, _: i64, _: i64, _: bool) {}
    fn ring_stopped(&self, _: i64, _: i64) {}
    fn call_key(&self, _: i64, _: Vec<u8>, _: u32) {}
    fn key_state(&self, _: TalkKeyState) {}
}

fn var(k: &str) -> String {
    std::env::var(k).unwrap_or_else(|_| panic!("{k} is not set"))
}

/// A device of `user`, signed in, its Talk listening.
async fn device(user: &str, dir: &std::path::Path) -> (Arc<Hearth>, Arc<Talk>) {
    let config = CoreConfig {
        origin: var("HN_LIVE_ORIGIN"),
        data_dir: dir.display().to_string(),
        platform: "android".into(),
        build: 19,
        version: "0.2.10".into(),
        device_name: "Reading check".into(),
    };
    let h = Hearth::new(config, Arc::new(Mem::default()), Arc::new(Quiet)).unwrap();
    let SignInStep::SignedIn { .. } = h.sign_in(user.into(), var("HN_LIVE_PASSWORD")).await.unwrap() else {
        panic!("not signed in")
    };
    let t = h.clone().talk(Arc::new(Quiet)).unwrap();
    println!("{user}: {:?}", t.open().await.unwrap());
    t.start();
    t.sync_rooms().await.unwrap();
    (h, t)
}

/// Waits (up to 30 s) until `f` holds.
async fn until(what: &str, mut f: impl FnMut() -> bool) {
    let start = Instant::now();
    while !f() {
        assert!(start.elapsed() < Duration::from_secs(30), "waited too long for {what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    println!("{what}: {} ms", start.elapsed().as_millis());
}

/// What a device shows of a room, newest page.
fn page(t: &Arc<Talk>, room: i64) -> Vec<TalkMessage> {
    t.messages(room, None, 100).unwrap()
}

/// The message with these words, if it is there.
fn with(t: &Arc<Talk>, room: i64, words: &str) -> Option<TalkMessage> {
    page(t, room).into_iter().find(|m| matches!(&m.body, TalkBody::Text { text } if text == words))
}

/// Writes `words` and waits until Hearth has them and `to` reads them.
async fn say(from: &Arc<Talk>, to: &Arc<Talk>, room: i64, words: &str, reply: Option<String>) -> String {
    from.send_text(room, words.into(), reply).unwrap();
    until(&format!("\"{words}\" read"), || with(to, room, words).is_some()).await;
    until("numbered", || with(from, room, words).is_some_and(|m| m.seq > 0)).await;
    with(from, room, words).unwrap().key
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "against a real Hearth: HN_LIVE_ORIGIN, HN_LIVE_USER, HN_LIVE_OTHER, HN_LIVE_PASSWORD"]
async fn everything_true_opens() {
    let dirs: Vec<_> = (0..4).map(|_| tempfile::tempdir().unwrap()).collect();
    let (me, them) = (var("HN_LIVE_USER"), var("HN_LIVE_OTHER"));
    let (_h1, a) = device(&me, dirs[0].path()).await;
    let (_h2, b) = device(&them, dirs[1].path()).await;
    let bs = a.people(them.clone()).await.unwrap();
    assert_eq!(bs.len(), 1, "the other temporary account is found");
    let other = bs[0].user_id;
    let file = dirs[0].path().join("note.txt");
    std::fs::write(&file, b"What the file says").unwrap();

    let direct = a.open_direct(other, false).await.unwrap();
    let group = a.create_group("Reading check".into(), vec![other], false).await.unwrap();
    let open = a.create_group("Reading check, Standard".into(), vec![other], true).await.unwrap();
    for (room, standard) in [(direct, false), (group, false), (open, true)] {
        println!("== room {room}, standard {standard}");
        for t in [&a, &b] {
            t.sync_rooms().await.unwrap();
            assert_eq!(t.room(room).unwrap().expect("the chat in the list").standard, standard);
        }
        let first = say(&a, &b, room, "First", None).await;
        let answer = say(&b, &a, room, "Answer", Some(first.clone())).await;
        assert!(with(&a, room, "Answer").unwrap().reply_to.is_some(), "the reply names its message");
        a.edit(room, first.clone(), "First, edited".into()).unwrap();
        until("the edit read", || with(&b, room, "First, edited").is_some_and(|m| m.edited)).await;
        a.react(room, answer, "👍".into()).unwrap();
        until("the reaction read", || with(&b, room, "Answer").is_some_and(|m| m.reactions.len() == 1)).await;
        b.send_thread_reply(room, first.clone(), "In the thread".into()).unwrap();
        until("the thread counted", || with(&a, room, "First, edited").is_some_and(|m| m.replies == 1)).await;
        a.sync_thread(room, first.clone()).await.unwrap();
        let thread = a.thread(room, first).unwrap();
        assert!(thread.iter().any(|m| matches!(&m.body, TalkBody::Text { text } if text == "In the thread")));

        a.send_file(
            room,
            file.display().to_string(),
            "text/plain".into(),
            "note.txt".into(),
            0,
            0,
            String::new(),
            None,
        )
        .unwrap();
        let sent = || page(&b, room).into_iter().find(|m| matches!(m.body, TalkBody::File { .. }));
        until("the file read", || sent().is_some()).await;
        let got = b.attachment(room, sent().unwrap().key).await.unwrap();
        assert_eq!(std::fs::read(got).unwrap(), b"What the file says");

        // For later: read back by its writer, then sent now.
        let day = 24 * 3600 * 1000;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
        let later = a.schedule(room, "For later".into(), now + day, 0).await.unwrap();
        let listed = a.scheduled(room).await.unwrap();
        assert!(listed.iter().any(|l| l.id == later.id && l.text == "For later"), "{listed:?}");
        a.send_later_now(room, later.id).await.unwrap();
        until("the one for later read", || with(&b, room, "For later").is_some()).await;

        // A call: the other person joins with the caller's key.
        let call = a.start_call(room, false).await.unwrap();
        until("the call listed", || b.room(room).unwrap().is_some_and(|r| r.call.is_some())).await;
        b.sync_room(room).await.unwrap();
        let joined = b.join_call(room, call.call_id).await.unwrap();
        assert!(joined.key == call.key && !call.key.is_empty(), "one key in the call");
        a.end_call(room, call.call_id).await.unwrap();
    }
    // Lines Hearth and the apps write about a group.
    for room in [group, open] {
        a.set_about(room, "Reading check, renamed".into(), "About it".into()).await.unwrap();
    }

    // Everything there opens, live and on devices signed in only now.
    let (_h3, a2) = device(&me, dirs[2].path()).await;
    let (_h4, b2) = device(&them, dirs[3].path()).await;
    let mut bad = 0;
    for (name, t) in [("a", &a), ("b", &b), ("a, new device", &a2), ("b, new device", &b2)] {
        t.sync_rooms().await.unwrap();
        for room in [direct, group, open] {
            t.sync_room(room).await.unwrap();
            let all = page(t, room);
            let shut = all.iter().filter(|m| matches!(m.body, TalkBody::Unreadable | TalkBody::Waiting)).count();
            println!("{name}, room {room}: {} messages, {shut} not opened", all.len());
            for words in ["First, edited", "Answer", "For later"] {
                assert!(with(t, room, words).is_some(), "{name}, room {room}: no \"{words}\"");
            }
            assert_eq!(with(t, room, "Answer").unwrap().reactions.len(), 1);
            bad += shut;
        }
    }
    for room in [direct, group, open] {
        a.delete_chat(room, room != direct).await.unwrap();
    }
    assert_eq!(bad, 0, "messages that did not open");
}
