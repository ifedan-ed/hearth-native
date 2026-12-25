//! Not part of the suite (ignored): deleting in Talk against a real Hearth,
//! through the core as the apps use it. Two temporary accounts
//! (HN_LIVE_USER, HN_LIVE_OTHER, one HN_LIVE_PASSWORD) in a Standard group:
//! "Delete for me" reaches the person's other device live and one that was
//! closed, and leaves the other person's message; "Delete for everyone"
//! takes it from both; the group is deleted for everyone at the end.
//!
//!   HN_LIVE_ORIGIN=... testrun native CHECKOUT live live_delete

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
        build: 18,
        version: "0.2.9".into(),
        device_name: "Delete check".into(),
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

#[tokio::test(flavor = "multi_thread")]
#[ignore = "against a real Hearth: HN_LIVE_ORIGIN, HN_LIVE_USER, HN_LIVE_OTHER, HN_LIVE_PASSWORD"]
async fn deleting_reaches_the_devices_it_should() {
    let dirs: Vec<_> = (0..4).map(|_| tempfile::tempdir().unwrap()).collect();
    let me = var("HN_LIVE_USER");
    let (_h1, phone) = device(&me, dirs[0].path()).await;
    let (_h2, tablet) = device(&me, dirs[1].path()).await;
    let (_h3, other) = device(&var("HN_LIVE_OTHER"), dirs[2].path()).await;
    let them = phone.people(var("HN_LIVE_OTHER")).await.unwrap();
    assert_eq!(them.len(), 1, "the other temporary account is found");
    let room = phone.create_group("Delete check".into(), vec![them[0].user_id], true).await.unwrap();
    let texts = ["One", "Two", "Three"];
    for t in texts {
        phone.send_text(room, t.into(), None).unwrap();
    }
    until("sent", || {
        let m = phone.messages(room, None, 50).unwrap();
        m.len() >= 3 && m.iter().all(|m| m.status != TalkStatus::Sending)
    })
    .await;
    for t in [&tablet, &other] {
        t.sync_rooms().await.unwrap();
        t.sync_room(room).await.unwrap();
    }
    let sent = phone.messages(room, None, 50).unwrap();
    let keys: Vec<String> = sent[sent.len() - 3..].iter().map(|m| m.key.clone()).collect();
    let holds = |t: &Arc<Talk>, key: &str| t.messages(room, None, 50).unwrap().iter().any(|m| m.key == key);
    for t in [&tablet, &other] {
        assert!(keys.iter().all(|k| holds(t, k)), "all three arrived");
    }

    // For me: live on the other device, untouched for the other person.
    phone.delete(room, keys[0].clone(), false).unwrap();
    until("for me, gone from my other device", || !holds(&tablet, &keys[0])).await;
    other.sync_room(room).await.unwrap();
    assert!(holds(&other, &keys[0]), "the other person keeps it");

    // For me, my other device closed: it learns from the list.
    tablet.stop();
    phone.delete(room, keys[1].clone(), false).unwrap();
    let start = Instant::now();
    while holds(&tablet, &keys[1]) {
        assert!(start.elapsed() < Duration::from_secs(30), "still on the closed device");
        tablet.sync_rooms().await.unwrap();
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    // A new sign-in never sees either.
    let (_h4, fresh) = device(&me, dirs[3].path()).await;
    fresh.sync_room(room).await.unwrap();
    assert!(!holds(&fresh, &keys[0]) && !holds(&fresh, &keys[1]) && holds(&fresh, &keys[2]));

    // For everyone: gone from both people.
    phone.delete(room, keys[2].clone(), true).unwrap();
    until("for everyone, gone from the other person", || !holds(&other, &keys[2])).await;
    assert!(holds(&other, &keys[0]) && holds(&other, &keys[1]));

    // The whole chat, by its owner, for everyone.
    phone.delete_chat(room, true).await.unwrap();
    let start = Instant::now();
    while other.rooms().unwrap().iter().any(|r| r.id == room) {
        assert!(start.elapsed() < Duration::from_secs(30), "the group is still listed");
        other.sync_rooms().await.unwrap();
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    println!("the group is gone from the other person");
}
