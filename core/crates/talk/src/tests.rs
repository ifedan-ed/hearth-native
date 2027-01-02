//! The core's Talk on the device alone (no Hearth): what the store holds,
//! what the views fold, the outbox across a restart, the device key, and
//! the budgets of docs/plans/talk-core.md, section 8, as tests that fail.
//! The talk with Hearth itself is tested end to end against the stand-in
//! (crates/standin/tests/talk.rs); the crypto against the web's own
//! (tests/web.rs).

use crate::keys::KeptIdentity;
use crate::payload::Body;
use crate::view::Status;
use crate::{KeyState, Observer, Talk, b64, unb64};
use hearth_core_session::Secrets;
use hearth_core_store::{Store, TalkMemberRow, TalkMessageRow, TalkPersonRow, TalkRoomRow};
use hearth_crypt::identity::Identity;
use hearth_crypt::talk::{self, Keyring, kind};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const ME: i64 = 1;
const BEN: i64 = 4;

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

#[derive(Default)]
struct Told(Mutex<Vec<String>>);
impl Observer for Told {
    fn stream_resumed(&self) {}
    fn rooms_changed(&self) {
        self.0.lock().unwrap().push("rooms".into());
    }
    fn room_changed(&self, room: i64) {
        self.0.lock().unwrap().push(format!("room {room}"));
    }
    fn typing(&self, room: i64, names: Vec<String>) {
        self.0.lock().unwrap().push(format!("typing {room} {}", names.join(",")));
    }
    fn call_incoming(&self, _: crate::CallInvite) {}
    fn call_changed(&self, _: i64, _: i64, _: bool) {}
    fn ring_stopped(&self, room: i64, call: i64) {
        self.0.lock().unwrap().push(format!("ring stopped {room} {call}"));
    }
    fn call_key(&self, call: i64, key: Vec<u8>, n: u32) {
        self.0.lock().unwrap().push(format!("key {call} {} {n}", key[0]));
    }
    fn key_state(&self, _: KeyState) {}
    fn session_ended(&self, _: bool) {}
}

/// A device of the person with their keys open, and Ben's keyring to
/// write to them: the store, the secrets and the folder kept so a test
/// can start the "app" again over them.
struct Fixture {
    rt: tokio::runtime::Runtime,
    dir: tempfile::TempDir,
    store: Arc<Store>,
    secrets: Arc<Mem>,
    told: Arc<Told>,
    talk: Arc<Talk>,
    me_public: Vec<u8>,
    ben: Keyring,
}

impl Fixture {
    fn new() -> Fixture {
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open(&dir.path().join("store.sqlite")).unwrap());
        let secrets = Arc::new(Mem::default());
        let told = Arc::new(Told::default());
        // The person's identity and Ben's, as made on their devices.
        let unlock = *hearth_crypt::random_key().unwrap();
        let me = Identity::generate().unwrap();
        let me_public = me.public_bundle();
        let ids = vec![KeptIdentity {
            pgen: 1,
            public: b64(&me_public),
            sealed: b64(&talk::seal_identity(&unlock, &me, ME as u64, 1).unwrap()),
        }];
        let ben_id = Identity::generate().unwrap();
        let ben_public = ben_id.public_bundle();
        let mut ben = Keyring::new(BEN as u64);
        ben.add_identity(1, ben_id);
        ben.add_person(ME as u64, 1, &me_public).unwrap();
        store.put_talk_signer(BEN, 1, &ben_public[5 + 1216..], "ben").unwrap();
        store
            .put_talk_people(&[
                TalkPersonRow { user: BEN, name: "Ben Okafor".into(), username: "ben".into(), online: true },
                TalkPersonRow { user: ME, name: "Demo Person".into(), username: "demo".into(), online: false },
            ])
            .unwrap();
        let talk = Self::start(&rt, &dir, &store, &secrets, &told);
        talk.keep(&unlock, ids, "tag").unwrap();
        Fixture { rt, dir, store, secrets, told, talk, me_public, ben }
    }

    /// The "app" (re)started over the same store and secrets; Hearth is
    /// never reachable (a closed port).
    fn start(
        rt: &tokio::runtime::Runtime,
        dir: &tempfile::TempDir,
        store: &Arc<Store>,
        secrets: &Arc<Mem>,
        told: &Arc<Told>,
    ) -> Arc<Talk> {
        let app = hearth_core_api::AppId { platform: "android".into(), build: 1 };
        let api = hearth_core_api::Client::new("http://127.0.0.1:9", &app).unwrap();
        Talk::new(
            api,
            store.clone(),
            secrets.clone(),
            ME,
            dir.path().join("talk"),
            told.clone(),
            rt.handle().clone(),
            true,
        )
        .unwrap()
    }

    /// A room Ben made (generation 1, its key opened and kept as the
    /// device would).
    fn room(&mut self, id: i64, kind: &str, name: &str) {
        let g = self.ben.new_generation(id as u64, 1).unwrap();
        self.talk.keep_room_key(id, 1, &g.key).unwrap();
        self.talk
            .with_ring(|r| {
                r.add_room_key(id as u64, 1, zeroize::Zeroizing::new(*g.key));
                Ok(())
            })
            .unwrap();
        self.store
            .put_talk_room(&TalkRoomRow {
                id,
                kind: kind.into(),
                name: name.into(),
                generation: 1,
                peer: if kind == "direct" { BEN } else { 0 },
                members: 2,
                last_at: id,
                ..TalkRoomRow::default()
            })
            .unwrap();
    }

    /// A message from `sender` (Ben or the person) sealed and kept as
    /// Hearth would hand it over.
    fn message(&self, room: i64, seq: i64, sender: i64, k: u8, reference: i64, payload: Value) -> TalkMessageRow {
        let client: [u8; 16] = rand::random();
        let text = payload.to_string();
        let body = if sender == BEN {
            self.ben.seal(k, room as u64, 1, reference as u64, client, text.as_bytes()).unwrap()
        } else {
            self.talk.with_ring(|r| Ok(r.seal(k, room as u64, 1, reference as u64, client, text.as_bytes())?)).unwrap()
        };
        TalkMessageRow {
            room,
            seq,
            sender,
            kind: k as i64,
            reference,
            generation: 1,
            at: 1_000 + seq,
            client: crate::hex(&client),
            body,
            hidden: false,
        }
    }
}

#[test]
fn filtering_a_snapshot_matches_the_store_search() {
    let mut f = Fixture::new();
    f.room(1, "group", "Équipe");
    f.room(2, "group", "Weekend");
    let matches = Talk::room_name_filter("éQU");
    let selected: Vec<_> = f.talk.rooms().unwrap().into_iter().filter(|r| matches(&r.name)).collect();
    assert_eq!(selected, f.talk.search_rooms("éQU").unwrap());
    assert_eq!(selected.len(), 1);
    assert_eq!(selected[0].id, 1);
}

#[test]
fn only_a_stored_list_confirms_the_time_its_request_started() {
    let f = Fixture::new();
    assert_eq!(f.talk.list_requested_ms(), 0);
    let mut stamp = f.talk.list_stamp();
    assert!(stamp.requested_ms > 0);
    // A reply much later must not settle notifications posted since.
    stamp.requested_ms = 123;
    let list = serde_json::from_value(json!({
        "me": {
            "ready": true, "sealedCopy": false, "newKeysSealedCopy": false, "tag": "tag",
            "switches": {"online": true, "lastSeen": true, "typing": true, "requireTwoFactor": false}
        },
        "rooms": [], "keys": [], "keysTo": 0, "signers": [], "requests": [], "calls": true
    }))
    .unwrap();
    f.rt.block_on(f.talk.take_list(list, stamp)).unwrap();
    assert_eq!(f.talk.list_requested_ms(), 123);
    // The fixture is offline. A failed refresh must not advance the time.
    assert!(f.rt.block_on(f.talk.sync_rooms()).is_err());
    assert_eq!(f.talk.list_requested_ms(), 123);
}

#[test]
fn a_late_receipt_does_not_clear_a_new_arrival() {
    let mut f = Fixture::new();
    f.room(1, "direct", "");
    f.store.talk_room_arrived(1, 1, 100, true, None).unwrap();
    f.store.confirm_talk_read(1, 1, ME, None).unwrap();
    f.store.talk_room_arrived(1, 2, 200, true, None).unwrap();
    f.store.confirm_talk_read(1, 1, ME, None).unwrap();
    let room = f.store.talk_room(1).unwrap().unwrap();
    assert_eq!((room.read_seq, room.unread), (1, 1));
    f.store.confirm_talk_read(1, 2, ME, None).unwrap();
    let room = f.store.talk_room(1).unwrap().unwrap();
    assert_eq!((room.read_seq, room.unread), (2, 0));
}

/// A real serialized event. Replaying a row sends exactly the same bytes.
fn message_event(row: &TalkMessageRow, n: Option<i64>) -> crate::events::TalkEvent {
    let mut event = json!({"t":"message", "room":row.room, "message":{
        "room":row.room, "seq":row.seq, "sender":row.sender, "kind":row.kind, "ref":row.reference,
        "gen":row.generation, "at":"2026-12-10T10:00:00Z", "body":b64(&row.body)
    }});
    if let Some(n) = n {
        event["n"] = json!(n);
    }
    serde_json::from_value(event).unwrap()
}

#[test]
fn message_totals_survive_reordering_duplicates_and_thread_activity() {
    let mut f = Fixture::new();
    f.room(1, "direct", "");
    let mut list = f.store.talk_room(1).unwrap().unwrap();
    list.last_seq = 8;
    list.read_seq = 6;
    list.msgs = Some(5);
    list.unread = 1;
    f.store.put_talk_rooms(&[list], ME).unwrap();
    let early = f.message(1, 9, BEN, kind::MESSAGE, 0, json!({"v":1, "text":"First"}));
    let late = f.message(1, 12, BEN, kind::MESSAGE, 0, json!({"v":1, "text":"Second"}));
    let reply = f.message(1, 13, BEN, kind::MESSAGE, 9, json!({"v":1, "text":"Thread"}));
    let reaction = f.message(1, 14, BEN, kind::REACTION, 9, json!({"v":1, "emoji":"👍", "on":true}));
    let counts = || {
        let r = f.store.talk_room(1).unwrap().unwrap();
        (r.msgs, r.unread, r.read_seq)
    };
    for (row, n) in [(&late, 7), (&late, 7), (&early, 6), (&reply, 7), (&reaction, 7), (&early, 6)] {
        f.talk.take_event(message_event(row, Some(n))).unwrap();
        assert_eq!(counts(), (Some(7), 3, 6));
    }
    for (seq, n) in [(9, 6), (9, 6), (6, 4)] {
        let read = json!({"t":"read", "room":1, "user":ME, "seq":seq, "n":n});
        f.talk.take_event(serde_json::from_value(read).unwrap()).unwrap();
        assert_eq!(counts(), (Some(7), 1, 9));
    }
    // A duplicate HTTP answer must leave the later message unread.
    assert!(!f.store.confirm_talk_read(1, 9, ME, None).unwrap());
    assert_eq!(counts(), (Some(7), 1, 9));
}

#[test]
fn old_messages_without_totals_still_count_once_and_ignore_replies_and_reactions() {
    let mut f = Fixture::new();
    f.room(1, "direct", "");
    let first = f.message(1, 1, BEN, kind::MESSAGE, 0, json!({"v":1, "text":"First"}));
    let reply = f.message(1, 2, BEN, kind::MESSAGE, 1, json!({"v":1, "text":"Thread"}));
    let reaction = f.message(1, 3, BEN, kind::REACTION, 1, json!({"v":1, "emoji":"👍", "on":true}));
    let later = f.message(1, 4, BEN, kind::MESSAGE, 0, json!({"v":1, "text":"Later"}));
    for row in [&first, &first, &reply, &reaction] {
        f.talk.take_event(message_event(row, None)).unwrap();
        assert_eq!(f.store.talk_room(1).unwrap().unwrap().unread, 1);
    }
    f.talk.take_event(message_event(&later, None)).unwrap();
    assert_eq!(f.store.talk_room(1).unwrap().unwrap().unread, 2);
    assert!(!f.store.confirm_talk_read(1, 1, ME, None).unwrap());
    assert_eq!(f.store.talk_room(1).unwrap().unwrap().unread, 1);
}

#[test]
fn a_read_before_the_message_and_a_late_own_send_keep_the_later_receipt_exact() {
    let mut f = Fixture::new();
    f.room(1, "direct", "");
    let counts = || {
        let r = f.store.talk_room(1).unwrap().unwrap();
        (r.msgs, r.unread, r.read_seq)
    };
    assert!(!f.store.confirm_talk_read(1, 5, ME, Some(3)).unwrap());
    for (seq, sender, n) in [(6, BEN, 4), (5, BEN, 3), (6, BEN, 4)] {
        f.store.talk_room_arrived(1, seq, 100, sender != ME, Some(n)).unwrap();
        assert_eq!(counts(), (Some(4), 1, 5));
    }
    f.store.talk_room_arrived(1, 8, 200, true, Some(6)).unwrap();
    f.store.talk_room_arrived(1, 7, 150, false, Some(5)).unwrap();
    assert_eq!(counts(), (Some(6), 1, 7));
    f.store.talk_room_arrived(1, 9, 300, false, None).unwrap();
    f.store.talk_room_arrived(1, 9, 300, false, Some(7)).unwrap();
    assert_eq!(counts(), (Some(7), 0, 9));
}

#[test]
fn a_delayed_total_at_the_read_point_corrects_an_own_send_over_a_gap() {
    let mut f = Fixture::new();
    f.room(1, "direct", "");
    let mut room = f.store.talk_room(1).unwrap().unwrap();
    room.last_seq = 10;
    room.read_seq = 10;
    room.msgs = Some(6);
    f.store.put_talk_room(&room).unwrap();
    // The send's HTTP answer arrives before another message and a
    // reaction in the gap. A later message overtakes the send's echo.
    f.store.talk_room_arrived(1, 13, 130, false, None).unwrap();
    f.store.talk_room_arrived(1, 14, 140, true, Some(9)).unwrap();
    for (seq, incoming, n) in [(13, false, 8), (11, true, 7), (13, false, 8)] {
        f.store.talk_room_arrived(1, seq, seq * 10, incoming, Some(n)).unwrap();
        let r = f.store.talk_room(1).unwrap().unwrap();
        assert_eq!((r.last_seq, r.read_seq, r.msgs, r.unread), (14, 13, Some(9), 1));
    }
}

#[test]
fn a_delayed_total_at_the_read_point_restores_a_missing_incoming_message() {
    let mut f = Fixture::new();
    f.room(1, "direct", "");
    // Another device advanced the read point ahead of this cache.
    // The HTTP reply has only a sequence. Two messages follow.
    f.store.confirm_talk_read(1, 10, ME, None).unwrap();
    for (seq, n) in [(13, 8), (10, 6), (11, 7)] {
        f.store.talk_room_arrived(1, seq, seq * 10, true, Some(n)).unwrap();
    }
    let r = f.store.talk_room(1).unwrap().unwrap();
    assert_eq!((r.last_seq, r.read_seq, r.msgs, r.unread), (13, 10, Some(8), 2));
}

#[test]
fn exact_totals_merge_crossing_list_and_receipt_even_with_no_cached_messages() {
    let mut f = Fixture::new();
    f.room(1, "direct", "");
    let room = f.store.talk_room(1).unwrap().unwrap();
    let merge = |last_seq, read_seq, n, unread| {
        let r = TalkRoomRow { last_seq, read_seq, msgs: Some(n), unread, ..room.clone() };
        f.store.put_talk_rooms(&[r], ME).unwrap();
        let r = f.store.talk_room(1).unwrap().unwrap();
        (r.last_seq, r.read_seq, r.msgs, r.unread)
    };
    assert_eq!(merge(8, 3, 6, 3), (8, 3, Some(6), 3));
    assert_eq!(merge(9, 2, 7, 5), (9, 3, Some(7), 4));
    assert_eq!(merge(8, 6, 6, 1), (9, 6, Some(7), 2));
}

#[test]
fn a_visible_bubble_counts_once_through_edits_reactions_and_late_receipts() {
    let mut f = Fixture::new();
    f.room(1, "direct", "");
    let rows = [
        f.message(1, 10, BEN, kind::MESSAGE, 0, json!({"v":1, "text":"First"})),
        f.message(1, 11, BEN, kind::EDIT, 10, json!({"v":1, "text":"Edited"})),
        f.message(1, 12, BEN, kind::REACTION, 10, json!({"v":1, "emoji":"👍", "on":true})),
    ];
    f.store.put_talk_messages(&rows).unwrap();
    let mut room = f.store.talk_room(1).unwrap().unwrap();
    // An older unread message is outside the cached page.
    room.read_seq = 8;
    room.unread = 2;
    room.last_seq = 12;
    f.store.put_talk_room(&room).unwrap();
    let page = f.talk.messages(1, None, 50).unwrap();
    assert_eq!(page.len(), 1);
    assert!(page[0].edited && page[0].reactions.len() == 1);
    let visible = page[0].seq;
    assert_eq!(visible, 10);

    // A genuinely newer message arrives while the HTTP response is in flight.
    f.store.put_talk_messages(&[f.message(1, 13, BEN, kind::MESSAGE, 0, json!({"v":1, "text":"Later"}))]).unwrap();
    f.store.talk_room_arrived(1, 13, 2_000, true, None).unwrap();
    let receipt = json!({"t":"read", "user":ME, "room":1, "seq":visible});
    f.talk.take_event(serde_json::from_value(receipt).unwrap()).unwrap();
    let counts = || {
        let room = f.store.talk_room(1).unwrap().unwrap();
        (room.read_seq, room.unread)
    };
    assert_eq!(counts(), (10, 1));
    f.store.confirm_talk_read(1, visible, ME, None).unwrap();
    assert_eq!(counts(), (10, 1));
    f.store.confirm_talk_read(1, 13, ME, None).unwrap();
    f.store.confirm_talk_read(1, visible, ME, None).unwrap();
    assert_eq!(counts(), (13, 0));
}

#[test]
fn a_stale_count_at_the_end_can_be_repaired_only_after_confirmation() {
    let mut f = Fixture::new();
    f.room(1, "direct", "");
    let mut room = f.store.talk_room(1).unwrap().unwrap();
    room.read_seq = 7;
    room.last_seq = 7;
    room.unread = 1;
    f.store.put_talk_room(&room).unwrap();
    // The fixture is offline. Neither attempt should be skipped or
    // leave a false confirmation that blocks future attempts.
    assert!(f.rt.block_on(f.talk.mark_read(1)).is_err());
    assert!(f.rt.block_on(f.talk.read_visible(1, 7)).is_err());
    assert_eq!(f.store.talk_room(1).unwrap().unwrap().unread, 1);
    f.store.confirm_talk_read(1, 7, ME, None).unwrap();
    assert_eq!(f.store.talk_room(1).unwrap().unwrap().unread, 0);
    f.rt.block_on(f.talk.mark_read(1)).unwrap();
}

#[test]
fn a_partial_read_requests_one_refresh_for_gaps_on_both_sides() {
    let mut f = Fixture::new();
    f.room(1, "direct", "");
    let mut room = f.store.talk_room(1).unwrap().unwrap();
    room.unread = 2;
    room.last_seq = 3;
    f.store.put_talk_room(&room).unwrap();
    // Both #1 and #3 are absent. One is text, the other could be a
    // reaction or a thread reply. Keep the possible unread until sync.
    f.store.put_talk_messages(&[f.message(1, 2, BEN, kind::MESSAGE, 0, json!({"v":1, "text":"Visible"}))]).unwrap();
    assert!(f.store.confirm_talk_read(1, 2, ME, None).unwrap());
    assert_eq!(f.store.talk_room(1).unwrap().unwrap().unread, 1);
    assert!(!f.store.confirm_talk_read(1, 2, ME, None).unwrap());
    assert!(!f.store.confirm_talk_read(1, 3, ME, None).unwrap());
}

#[test]
fn a_stale_room_list_loses_neither_new_messages_nor_confirmed_reads() {
    let mut f = Fixture::new();
    f.room(1, "direct", "");
    let rows = [
        f.message(1, 1, BEN, kind::MESSAGE, 0, json!({"v":1, "text":"First"})),
        f.message(1, 2, BEN, kind::MESSAGE, 0, json!({"v":1, "text":"Second"})),
        f.message(1, 3, BEN, kind::MESSAGE, 0, json!({"v":1, "text":"Third"})),
    ];
    f.store.put_talk_messages(&rows).unwrap();
    f.store.talk_room_arrived(1, 1, 100, true, None).unwrap();
    let old = f.store.talk_room(1).unwrap().unwrap();
    f.store.confirm_talk_read(1, 1, ME, None).unwrap();
    f.store.set_talk_peer_read(1, 1).unwrap();
    let counts = || {
        let room = f.store.talk_room(1).unwrap().unwrap();
        (room.last_seq, room.read_seq, room.peer_read, room.unread)
    };
    f.store.put_talk_rooms(std::slice::from_ref(&old), ME).unwrap();
    assert_eq!(counts(), (1, 1, 1, 0));
    // The list knows a later bubble but predates the receipt.
    let mut list = old.clone();
    list.last_seq = 2;
    list.unread = 2;
    f.store.put_talk_rooms(std::slice::from_ref(&list), ME).unwrap();
    assert_eq!(counts(), (2, 1, 1, 1));
    // The list knows a later read, but the live stream already has #3.
    f.store.talk_room_arrived(1, 3, 300, true, None).unwrap();
    list.read_seq = 2;
    list.unread = 0;
    f.store.put_talk_rooms(&[list], ME).unwrap();
    f.store.put_talk_rooms(&[old], ME).unwrap();
    assert_eq!(counts(), (3, 2, 1, 1));
}

#[test]
fn saved_messages_reopens_the_encrypted_personal_room_offline() {
    let mut f = Fixture::new();
    f.room(1, "direct", "");
    f.room(2, "self", "");
    let row = f.message(2, 1, ME, kind::MESSAGE, 0, json!({"v":1, "text":"Personal reminder"}));
    f.store.put_talk_messages(&[row]).unwrap();
    let id = f.rt.block_on(f.talk.saved_messages()).unwrap();
    assert_eq!(id, 2);
    let room = f.talk.room(id).unwrap().unwrap();
    assert_eq!(room.name, "Saved Messages");
    assert!(!room.standard);
    assert_eq!(room.last.unwrap().text, "Personal reminder");
    assert_eq!(f.talk.search_rooms("saved").unwrap().len(), 1);
}

#[test]
fn a_call_notice_can_open_after_the_room_key_arrives() {
    let mut f = Fixture::new();
    let generation = f.ben.new_generation(9, 1).unwrap();
    let payload = json!({"v": 1, "notice": "call", "key": crate::b64(&[42; 32])});
    let notice = f.message(9, 7, BEN, kind::NOTICE, 0, payload);
    f.talk.open_row(&notice);
    assert!(!f.talk.lock_live().call_keys.contains_key(&(9, 7)));
    f.talk
        .with_ring(|ring| {
            ring.add_room_key(9, 1, zeroize::Zeroizing::new(*generation.key));
            Ok(())
        })
        .unwrap();
    f.talk.open_row(&notice);
    assert_eq!(f.talk.lock_live().call_keys.get(&(9, 7)), Some(&([42; 32], 0)));
}

#[test]
fn joining_a_group_call_refreshes_once_for_a_late_room_key() {
    use wiremock::matchers::{method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    for deliver in [false, true] {
        let mut f = Fixture::new();
        let server = f.rt.block_on(MockServer::start());
        let app = hearth_core_api::AppId { platform: "android".into(), build: 1 };
        Arc::get_mut(&mut f.talk).unwrap().api = hearth_core_api::Client::new(&server.uri(), &app).unwrap();

        // A new group rang before the device had the notice or room key.
        // Only the list request can supply the missing generation.
        let generation = f.ben.new_generation(9, 1).unwrap();
        let payload = json!({"v": 1, "notice": "call", "key": b64(&[42; 32])});
        let notice = f.message(9, 7, BEN, kind::NOTICE, 0, payload);
        let time = "2026-12-19T12:00:00Z";
        let call = json!({
            "id": 13, "room": 9, "startSeq": 7, "keySeq": 0, "startedBy": BEN,
            "startedAt": time, "video": false, "people": [BEN, ME, 5], "joined": [BEN]
        });
        let joining = json!({"call": call, "token": "test", "url": "wss://example.invalid"});
        let page = json!({
            "messages": [{"room": 9, "seq": 7, "sender": BEN, "kind": kind::NOTICE,
                          "gen": 1, "at": time, "body": b64(&notice.body)}],
            "signers": [], "more": false
        });
        let mut keys = Vec::new();
        if deliver {
            keys.push(json!({
                "room": 9, "gen": 1, "creator": BEN, "creatorPgen": 1,
                "commitment": b64(&generation.commitment), "signature": b64(&generation.signature),
                "wrap": b64(&f.ben.wrap_for(&f.me_public, 9, 1).unwrap())
            }));
        }
        let list = json!({
            "me": {
                "ready": true, "sealedCopy": false, "newKeysSealedCopy": false, "tag": "tag",
                "switches": {"online": true, "lastSeen": true, "typing": true, "requireTwoFactor": false}
            },
            "rooms": [{
                "id": 9, "kind": "group", "name": "Weekend", "gen": 1, "rotate": false,
                "lastSeq": 7, "lastAt": time, "members": 3, "readSeq": 0, "msgs": 0,
                "unread": 0, "role": "member", "waiting": !deliver, "copilot": false,
                "standard": false, "open": {}, "favourite": false, "muted": false,
                "threadUnread": 0, "scheduled": 0, "scheduledStale": 0, "call": call
            }],
            "keys": keys, "keysTo": keys.len(), "signers": [], "requests": [], "calls": true
        });
        f.rt.block_on(async {
            Mock::given(method("POST"))
                .and(path("/api/v1/talk/rooms/9/calls/13/join"))
                .respond_with(ResponseTemplate::new(200).set_body_json(joining))
                .expect(if deliver { 2 } else { 1 })
                .mount(&server)
                .await;
            Mock::given(method("GET"))
                .and(path("/api/v1/talk/rooms/9/messages"))
                .and(query_param("after", "6"))
                .and(query_param("limit", "1"))
                .respond_with(ResponseTemplate::new(200).set_body_json(page))
                .expect(1)
                .mount(&server)
                .await;
            Mock::given(method("GET"))
                .and(path("/api/v1/talk/rooms"))
                .and(query_param("keysAfter", "0"))
                .respond_with(ResponseTemplate::new(200).set_body_json(list))
                .expect(1)
                .mount(&server)
                .await;
            let result = f.talk.join_call(9, 13).await;
            if deliver {
                let joined = result.unwrap();
                assert_eq!(joined.key, vec![42; 32]);
                assert_eq!(f.talk.lock_live().joined.get(&13), Some(&(9, 7, 0)));
                f.talk.left_call(13);
                // A rejoin takes a fresh ticket but needs neither GET.
                assert_eq!(f.talk.join_call(9, 13).await.unwrap(), joined);
            } else {
                assert!(matches!(result, Err(crate::Error::Crypto)));
                assert!(!f.talk.lock_live().joined.contains_key(&13));
                assert!(!f.talk.lock_live().call_keys.contains_key(&(9, 7)));
            }
            server.verify().await;
        });
    }
}

#[test]
fn a_chat_folds_reactions_edits_deletions_and_ticks() {
    let mut f = Fixture::new();
    f.room(1, "direct", "");
    let reply = json!({"v": 1, "text": "Yes, at one", "reply": {"seq": 1, "from": "Ben Okafor", "text": "Lunch?"}});
    let rows = vec![
        f.message(1, 1, BEN, kind::MESSAGE, 0, json!({"v": 1, "text": "Lunch?"})),
        f.message(1, 2, ME, kind::MESSAGE, 0, reply),
        f.message(1, 3, BEN, kind::REACTION, 2, json!({"v": 1, "emoji": "👍", "on": true})),
        f.message(1, 4, ME, kind::REACTION, 2, json!({"v": 1, "emoji": "👍", "on": true})),
        f.message(1, 5, ME, kind::REACTION, 2, json!({"v": 1, "emoji": "👍", "on": false})),
        f.message(1, 6, ME, kind::EDIT, 2, json!({"v": 1, "text": "Yes, at half past one"})),
        // An edit by someone other than the sender is not taken.
        f.message(1, 7, BEN, kind::EDIT, 2, json!({"v": 1, "text": "forged"})),
        f.message(1, 8, BEN, kind::MESSAGE, 0, json!({"v": 1, "text": "Oops"})),
        f.message(1, 9, BEN, kind::DELETE, 8, json!({"v": 1})),
    ];
    f.store.put_talk_messages(&rows).unwrap();
    f.store.set_talk_peer_read(1, 2).unwrap();

    let page = f.talk.messages(1, None, 50).unwrap();
    assert_eq!(page.iter().map(|m| m.seq).collect::<Vec<_>>(), [1, 2], "lines only, oldest first, no deleted one");
    let mine = &page[1];
    assert!(mine.own && mine.edited);
    assert_eq!(mine.body, Body::Text { text: "Yes, at half past one".into() });
    assert_eq!(mine.reply_to.as_ref().map(|q| q.text.as_str()), Some("Lunch?"));
    assert_eq!(mine.reactions.len(), 1);
    assert_eq!((mine.reactions[0].count, mine.reactions[0].mine), (1, false), "the person's reaction was taken back");
    assert_eq!(mine.status, Status::Read, "Ben read to 2");
    assert_eq!(mine.sender_name, "Demo Person");
    assert_eq!(f.talk.message(1, &rows[7].client).unwrap().unwrap().body, Body::Deleted);
    // A page is filled past the deleted ones: a short page means the start.
    assert_eq!(f.talk.messages(1, None, 1).unwrap().iter().map(|m| m.seq).collect::<Vec<_>>(), [2]);
    assert_eq!(page[0].sender_name, "Ben Okafor");

    // The list's line is the newest shown, and the room is Ben's by name.
    let rooms = f.talk.rooms().unwrap();
    assert_eq!(rooms[0].name, "Ben Okafor");
    assert_eq!(rooms[0].last.as_ref().unwrap().text, "Yes, at half past one");
    assert!(rooms[0].online);

    // A message of a generation this device has no key of waits for it, and
    // one that was changed on its way is unreadable; neither is an error.
    let mut other = Keyring::new(BEN as u64);
    other.add_identity(1, Identity::generate().unwrap());
    other.new_generation(1, 2).unwrap();
    let body = other.seal(kind::MESSAGE, 1, 2, 0, [7; 16], b"{\"v\":1,\"text\":\"x\"}").unwrap();
    let row = TalkMessageRow { seq: 10, generation: 2, body, client: "07".repeat(16), ..rows[0].clone() };
    let mut changed = rows[0].clone();
    *changed.body.last_mut().unwrap() ^= 1;
    let changed = TalkMessageRow { seq: 11, client: "08".repeat(16), ..changed };
    f.store.put_talk_messages(&[row, changed]).unwrap();
    let page = f.talk.messages(1, None, 50).unwrap();
    assert_eq!(page[page.len() - 2].body, Body::Waiting);
    assert_eq!(page.last().unwrap().body, Body::Unreadable);
}

/// The chat list with one direct chat with Ben in its generation `g`, and
/// that generation's key as Ben made and wrapped it.
fn list_with_key(f: &Fixture, room: i64, g: i64, made: &talk::Generation) -> Value {
    json!({
        "me": {
            "ready": true, "sealedCopy": false, "newKeysSealedCopy": false, "tag": "tag",
            "switches": {"online": true, "lastSeen": true, "typing": true, "requireTwoFactor": false}
        },
        "rooms": [{
            "id": room, "kind": "direct", "name": "", "gen": g, "rotate": false,
            "lastSeq": 2, "lastAt": "2026-12-22T12:00:00Z", "members": 2, "readSeq": 0, "msgs": 2,
            "unread": 0, "role": "member", "waiting": false, "copilot": false, "standard": false, "open": {},
            "favourite": false, "muted": false, "threadUnread": 0, "scheduled": 0, "scheduledStale": 0
        }],
        "keys": [{
            "room": room, "gen": g, "creator": BEN, "creatorPgen": 1,
            "commitment": b64(&made.commitment), "signature": b64(&made.signature),
            "wrap": b64(&f.ben.wrap_for(&f.me_public, room as u64, g as u32).unwrap())
        }],
        "keysTo": 9, "signers": [], "requests": [], "calls": true
    })
}

/// A call in a chat whose keys moved on (Ben wrote first in a new chat, or
/// someone left) reads the list and is sealed in the room's key, as a
/// message is. The generation this device made for it, which Hearth
/// refused, never takes the place of the room's own.
#[test]
fn a_call_is_sealed_again_when_the_rooms_keys_moved_on() {
    use wiremock::matchers::{method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let mut f = Fixture::new();
    let server = f.rt.block_on(MockServer::start());
    let app = hearth_core_api::AppId { platform: "android".into(), build: 1 };
    Arc::get_mut(&mut f.talk).unwrap().api = hearth_core_api::Client::new(&server.uri(), &app).unwrap();
    // Just made: no key generation yet, as far as this device knows.
    f.store
        .put_talk_room(&TalkRoomRow {
            id: 1,
            kind: "direct".into(),
            peer: BEN,
            members: 2,
            last_at: 1,
            ..TalkRoomRow::default()
        })
        .unwrap();
    let made = f.ben.new_generation(1, 1).unwrap();
    let list = list_with_key(&f, 1, 1, &made);
    let at = "2026-12-22T12:00:00Z";
    let person = |id: i64| {
        json!({"user": id, "username": "p", "displayName": "P", "guest": false, "role": "member",
               "readSeq": 0, "pending": false})
    };
    let call = json!({"id": 8, "room": 1, "startSeq": 3, "keySeq": 3, "startedBy": ME, "startedAt": at,
        "video": false, "people": [], "joined": []});
    let answer = |status: u16, body: Value| ResponseTemplate::new(status).set_body_json(body);
    f.rt.block_on(async {
        let post = || Mock::given(method("POST")).and(path("/api/v1/talk/rooms/1/messages"));
        let stale = json!({"status": 409, "code": "talk_stale_keys", "message": "The chat's keys changed; send again"});
        post().respond_with(answer(409, stale)).up_to_n_times(1).expect(1).mount(&server).await;
        post().respond_with(answer(200, json!({"seq": 3, "at": at, "again": false}))).expect(1).mount(&server).await;
        let get = |p: &str| Mock::given(method("GET")).and(path(format!("/api/v1/talk{p}")));
        let details = json!({"members": [person(ME), person(BEN)], "guests": []});
        get("/rooms/1").respond_with(answer(200, details)).mount(&server).await;
        let keys = json!({"keys": [{"user": ME, "pgen": 1, "public": b64(&f.me_public), "fingerprint": ""}]});
        get("/people/keys").respond_with(answer(200, keys)).mount(&server).await;
        get("/rooms").and(query_param("keysAfter", "0")).respond_with(answer(200, list)).expect(1).mount(&server).await;
        Mock::given(method("POST"))
            .and(path("/api/v1/talk/rooms/1/calls"))
            .respond_with(answer(200, json!({"call": call, "token": "t", "url": "wss://example.invalid"})))
            .expect(1)
            .mount(&server)
            .await;

        let join = f.talk.start_call(1, false).await.unwrap();
        server.verify().await;
        let sent: Vec<Value> = server
            .received_requests()
            .await
            .unwrap()
            .iter()
            .filter(|r| r.url.path().ends_with("/rooms/1/messages"))
            .map(|r| serde_json::from_slice(&r.body).unwrap())
            .collect();
        assert!(sent[0]["generation"].is_object(), "the first try made a generation");
        assert!(sent[1]["generation"].is_null(), "the second uses the room's");
        let body = crate::unb64(sent[1]["body"].as_str().unwrap()).unwrap();
        let (_, opened) = f.ben.open(&body).expect("Ben opens it with the key he made");
        let opened: Value = serde_json::from_slice(&opened).unwrap();
        assert_eq!(opened["key"].as_str(), Some(b64(&join.key).as_str()), "the call's key as LiveKit has it");
    });
    let held = f.talk.with_ring(|r| Ok(r.room_key(1, 1).map(|k| **k))).unwrap();
    assert_eq!(held, Some(*made.key), "the room's key and not the one refused");
    // A start later has the same: only the room's key was kept.
    let again = Fixture::start(&f.rt, &f.dir, &f.store, &f.secrets, &f.told);
    assert_eq!(again.with_ring(|r| Ok(r.room_key(1, 1).map(|k| **k))).unwrap(), held);
    assert_eq!(again.messages(1, None, 50).unwrap().last().unwrap().body, Body::Call { video: false });
}

/// A version before this one could keep a generation of its own that Hearth
/// had refused, in place of the room's. Its key number says every key was
/// taken; the updated app asks for all of them again and takes the room's.
#[test]
fn an_updated_device_takes_the_rooms_key_over_a_wrong_one() {
    use wiremock::matchers::{method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let mut f = Fixture::new();
    f.room(1, "direct", "");
    let made = f.ben.new_generation(1, 2).unwrap();
    f.talk.keep_room_key(1, 2, &[7; 32]).unwrap();
    f.store.set_setting("talk.keys_to", "9").unwrap();
    let list = list_with_key(&f, 1, 2, &made);
    let server = f.rt.block_on(MockServer::start());
    let app = hearth_core_api::AppId { platform: "android".into(), build: 1 };
    let mut updated = Fixture::start(&f.rt, &f.dir, &f.store, &f.secrets, &f.told);
    Arc::get_mut(&mut updated).unwrap().api = hearth_core_api::Client::new(&server.uri(), &app).unwrap();
    let held = |t: &Talk| t.with_ring(|r| Ok(r.room_key(1, 2).map(|k| **k))).unwrap();
    assert_eq!(held(&updated), Some([7; 32]), "the wrong key as it was kept");
    f.rt.block_on(async {
        // Asked from the start once; the next list asks after what it took.
        for after in ["0", "9"] {
            Mock::given(method("GET"))
                .and(path("/api/v1/talk/rooms"))
                .and(query_param("keysAfter", after))
                .respond_with(ResponseTemplate::new(200).set_body_json(list.clone()))
                .expect(1)
                .mount(&server)
                .await;
        }
        updated.sync_rooms().await.unwrap();
        updated.sync_rooms().await.unwrap();
        server.verify().await;
    });
    assert_eq!(held(&updated), Some(*made.key));
    let again = Fixture::start(&f.rt, &f.dir, &f.store, &f.secrets, &f.told);
    assert_eq!(held(&again), Some(*made.key), "and it is the one kept");
}

/// The first message in a new key can be told before the key: it waits, is
/// no error, and opens by itself once the list brings the key. It could not
/// be read until the app started again.
#[test]
fn a_message_before_its_key_waits_and_then_opens() {
    let mut f = Fixture::new();
    f.room(1, "direct", "");
    let made = f.ben.new_generation(1, 2).unwrap();
    let body = f.ben.seal(kind::MESSAGE, 1, 2, 0, [3; 16], br#"{"v":1,"text":"First"}"#).unwrap();
    // This device is offering Hearth a generation 2 of its own meanwhile:
    // that is not the key Ben's message waits for.
    let mut offered = f.talk.identity_ring().unwrap();
    offered.new_generation(1, 2).unwrap();
    f.talk.lock_making().insert(1, offered);
    let ev = json!({"t": "message", "room": 1, "message": {"room": 1, "seq": 1, "sender": BEN,
        "kind": kind::MESSAGE, "gen": 2, "at": "2026-12-22T12:00:00Z", "body": b64(&body)}});
    f.talk.take_event(serde_json::from_value(ev).unwrap()).unwrap();
    let last = |f: &Fixture| f.talk.messages(1, None, 50).unwrap().last().unwrap().body.clone();
    assert_eq!(last(&f), Body::Waiting);
    assert_eq!(last(&f), Body::Waiting, "asked again, it still waits");
    f.told.0.lock().unwrap().clear();
    let list = serde_json::from_value(list_with_key(&f, 1, 2, &made)).unwrap();
    f.rt.block_on(f.talk.take_list(list, f.talk.list_stamp())).unwrap();
    assert_eq!(last(&f), Body::Text { text: "First".into() });
    assert!(f.told.0.lock().unwrap().contains(&"room 1".to_string()), "the open chat is told to draw it");
}

/// A Standard room on the device: its messages read without keys (the
/// keys locked here), what the server wrote shown under the names it
/// carries, a member's message always under the member's own name, a
/// poll's votes counted from its keycap reactions, and a send written
/// unsealed while the keys are locked.
#[test]
fn a_standard_room_reads_and_writes_without_keys() {
    let f = Fixture::new();
    f.store
        .put_talk_room(&TalkRoomRow {
            id: 3,
            kind: "group".into(),
            name: "Team".into(),
            members: 3,
            last_at: 3,
            standard: true,
            ..TalkRoomRow::default()
        })
        .unwrap();
    let plain = |seq: i64, sender: i64, k: u8, reference: i64, payload: Value| {
        let client: [u8; 16] = rand::random();
        let body = crate::plain::build(k, 3, sender, reference, client, payload.to_string().as_bytes()).unwrap();
        TalkMessageRow {
            room: 3,
            seq,
            sender,
            kind: k as i64,
            reference,
            generation: 0,
            at: 1_000 + seq,
            client: crate::hex(&client),
            body,
            hidden: false,
        }
    };
    let poll = json!({"v": 1, "bot": "command", "botName": "Poll", "poll": {"question": "Lunch?", "options": ["Pizza", "Soup"]}});
    let rows = vec![
        plain(1, BEN, kind::MESSAGE, 0, json!({"v": 1, "text": "@Copilot summary please"})),
        plain(
            2,
            0,
            kind::MESSAGE,
            0,
            json!({"v": 1, "text": "Lunch is at one.", "bot": "copilot", "botName": "Copilot", "for": 1}),
        ),
        plain(3, -7, kind::MESSAGE, 0, json!({"v": 1, "text": "Hi", "from": "Ada", "guest": true})),
        plain(
            4,
            0,
            kind::MESSAGE,
            0,
            json!({"v": 1, "text": "No answer now.", "bot": "copilot", "botName": "Copilot", "failed": true}),
        ),
        // A member's message naming a bot is still the member's (Hearth
        // refuses these; an older copy of one must not pose as a bot).
        plain(5, BEN, kind::MESSAGE, 0, json!({"v": 1, "text": "Me", "botName": "CI", "from": "Someone"})),
        plain(6, 0, kind::MESSAGE, 0, poll),
        plain(7, BEN, kind::REACTION, 6, json!({"v": 1, "emoji": "2\u{FE0F}\u{20E3}", "on": true})),
        plain(8, ME, kind::REACTION, 6, json!({"v": 1, "emoji": "2\u{FE0F}\u{20E3}", "on": true})),
        plain(9, 5, kind::REACTION, 6, json!({"v": 1, "emoji": "1\u{FE0F}\u{20E3}", "on": true})),
        plain(10, 0, kind::EDIT, 2, json!({"v": 1, "text": "Lunch is at half past one."})),
    ];
    f.store.put_talk_messages(&rows).unwrap();
    f.talk.sign_out();
    assert_ne!(f.talk.key_state(), KeyState::Ready, "the keys are locked");

    let page = f.talk.messages(3, None, 50).unwrap();
    let who: Vec<_> = page.iter().map(|m| (m.sender_name.as_str(), m.bot, m.guest, m.refused)).collect();
    assert_eq!(
        who,
        [
            ("Ben Okafor", false, false, false),
            ("Copilot", true, false, false),
            ("Ada", false, true, false),
            ("Copilot", true, false, true),
            ("Ben Okafor", false, false, false),
            ("Poll", true, false, false),
        ]
    );
    assert_eq!(page[1].body, Body::Text { text: "Lunch is at half past one.".into() }, "the server's own edit");
    let Body::Poll { question, options } = &page[5].body else { panic!("{:?}", page[5].body) };
    assert_eq!(question, "Lunch?");
    let votes: Vec<_> = options.iter().map(|o| (o.text.as_str(), o.votes, o.mine)).collect();
    assert_eq!(votes, [("Pizza", 1, false), ("Soup", 2, true)]);
    assert_eq!(f.talk.rooms().unwrap()[0].last.as_ref().unwrap().sender_name.as_deref(), Some("Poll"));
    assert!(f.talk.room(3).unwrap().unwrap().standard);

    // Writing needs no keys either: the send waits in the outbox as ever.
    let sent = f.talk.send_text(3, "Sent while locked", None).unwrap();
    assert_eq!(sent.status, Status::Sending);
    // An Encrypted room still does.
    f.store.put_talk_room(&TalkRoomRow { id: 4, kind: "group".into(), ..TalkRoomRow::default() }).unwrap();
    assert!(matches!(f.talk.send_text(4, "x", None), Err(crate::Error::Locked)));
}

#[test]
fn a_group_shows_read_only_when_every_other_member_read() {
    let mut f = Fixture::new();
    f.room(2, "group", "Trip");
    f.store.put_talk_messages(&[f.message(2, 1, ME, kind::MESSAGE, 0, json!({"v": 1, "text": "Hi all"}))]).unwrap();
    let members = |cara: i64| {
        vec![
            TalkMemberRow { user: ME, read_seq: 1, pending: false },
            TalkMemberRow { user: BEN, read_seq: 1, pending: false },
            TalkMemberRow { user: 5, read_seq: cara, pending: false },
        ]
    };
    f.store.put_talk_members(2, &members(0)).unwrap();
    assert_eq!(f.talk.messages(2, None, 10).unwrap()[0].status, Status::Sent);
    f.store.put_talk_members(2, &members(1)).unwrap();
    assert_eq!(f.talk.messages(2, None, 10).unwrap()[0].status, Status::Read);
}

#[test]
fn group_receipts_overtake_a_snapshot_but_do_not_follow_a_member_who_leaves() {
    let mut f = Fixture::new();
    f.room(2, "group", "Trip");
    let member = |user: i64, seq: i64, pending: bool| -> hearth_core_api::types::TalkMember {
        serde_json::from_value(json!({"user":user, "username":"user", "displayName":"Member", "role":"member",
                                          "guest":false, "readSeq":seq, "pending":pending}))
        .unwrap()
    };
    let read = |user: i64, seq: i64| {
        let event = json!({"t":"read", "user":user, "room":2, "seq":seq});
        f.talk.take_event(serde_json::from_value(event).unwrap()).unwrap();
    };
    let points = || {
        let mut rows = f.store.talk_members(2).unwrap();
        rows.sort_by_key(|m| m.user);
        rows.into_iter().map(|m| (m.user, m.read_seq, m.pending)).collect::<Vec<_>>()
    };
    let current = [member(BEN, 1, false), member(5, 1, false)];
    let opening = f.talk.begin_members(2);
    f.talk.take_members(2, opening, &current).unwrap();
    let delayed = f.talk.begin_members(2);
    read(BEN, 4);
    read(BEN, 3);
    read(5, 4);
    f.talk.take_members(2, delayed, &[member(BEN, 1, false), member(5, 0, true), member(6, 0, false)]).unwrap();
    read(5, 5);
    assert_eq!(points(), [(BEN, 4, false), (5, 0, true), (6, 0, false)]);
    let older = f.talk.begin_members(2);
    let removal = f.talk.begin_members(2);
    f.talk.take_members(2, removal, &[member(5, 0, false), member(6, 1, false)]).unwrap();
    f.talk.take_members(2, older, &current).unwrap();
    assert_eq!(points(), [(5, 0, false), (6, 1, false)]);
    let rejoin = f.talk.begin_members(2);
    f.talk.take_members(2, rejoin, &[member(BEN, 0, false), member(6, 2, false)]).unwrap();
    assert_eq!(points(), [(BEN, 0, false), (6, 2, false)]);
}

#[test]
fn a_send_shows_at_once_and_survives_a_restart_offline() {
    let mut f = Fixture::new();
    f.room(1, "direct", "");
    let sent = f.talk.send_text(1, "On my way", None).unwrap();
    assert_eq!(sent.status, Status::Sending);
    assert_eq!(sent.body, Body::Text { text: "On my way".into() });
    assert!(f.told.0.lock().unwrap().contains(&"room 1".to_string()), "the app is told before the network");
    // The outbox holds no clear text: only the device key opens it.
    let row = f.store.talk_outbox_one(&sent.key).unwrap().unwrap();
    assert!(!String::from_utf8_lossy(&row.draft).contains("On my way"));

    // Hearth is unreachable: the send waits. The app starts again over
    // the same store and secrets: the keys open from the secret store and
    // the send is still there, waiting, with the same key.
    f.rt.block_on(f.talk.flush());
    let again = Fixture::start(&f.rt, &f.dir, &f.store, &f.secrets, &f.told);
    assert_eq!(again.key_state(), KeyState::Ready);
    let page = again.messages(1, None, 50).unwrap();
    assert_eq!(page.last().map(|m| (m.key.as_str(), m.status.clone())), Some((sent.key.as_str(), Status::Sending)));
    assert_eq!(again.rooms().unwrap()[0].last.as_ref().unwrap().text, "On my way");

    // Discarded, it is gone.
    again.discard(1, &sent.key).unwrap();
    assert!(again.messages(1, None, 50).unwrap().is_empty());
    f.talk = again;
}

/// A send that meets a server with no time for it goes by itself a moment
/// later: nothing else is written, and the live stream never drops.
#[test]
fn a_send_that_did_not_get_through_is_tried_again() {
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let mut f = Fixture::new();
    let server = f.rt.block_on(MockServer::start());
    let app = hearth_core_api::AppId { platform: "android".into(), build: 1 };
    Arc::get_mut(&mut f.talk).unwrap().api = hearth_core_api::Client::new(&server.uri(), &app).unwrap();
    f.room(1, "direct", "");
    let post = || Mock::given(method("POST")).and(path("/api/v1/talk/rooms/1/messages"));
    f.rt.block_on(async {
        for status in [503, 429] {
            let refused = json!({"status": status, "code": "busy", "message": "Try again"});
            let answer = ResponseTemplate::new(status).set_body_json(refused);
            post().respond_with(answer).up_to_n_times(1).expect(1).mount(&server).await;
        }
        let taken = json!({"seq": 4, "at": "2026-12-22T01:00:00Z", "again": false});
        post().respond_with(ResponseTemplate::new(200).set_body_json(taken)).expect(1).mount(&server).await;
        let sent = f.talk.send_text(1, "On my way", None).unwrap();
        for _ in 0..500 {
            if f.store.talk_outbox_one(&sent.key).unwrap().is_none() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        let page = f.talk.messages(1, None, 50).unwrap();
        assert_eq!(page.last().map(|m| (m.seq, m.status.clone())), Some((4, Status::Sent)));
        server.verify().await;
    });
}

/// A message to send later that Hearth does not answer goes once more by
/// itself, as the same message. The same words the person sends again
/// after both failed are another: under the first one's id Hearth would
/// have dropped them for it.
#[test]
fn a_message_to_send_later_sent_again_is_another() {
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let mut f = Fixture::new();
    let server = f.rt.block_on(MockServer::start());
    let app = hearth_core_api::AppId { platform: "android".into(), build: 1 };
    Arc::get_mut(&mut f.talk).unwrap().api = hearth_core_api::Client::new(&server.uri(), &app).unwrap();
    f.room(1, "direct", "");
    let clients = f.rt.block_on(async {
        let busy = json!({"status": 503, "code": "busy", "message": "Try again"});
        Mock::given(method("POST"))
            .and(path("/api/v1/talk/rooms/1/scheduled"))
            .respond_with(ResponseTemplate::new(503).set_body_json(busy))
            .mount(&server)
            .await;
        for _ in 0..2 {
            f.talk.schedule(1, "See you at six", 1_900_000_000_000, 0).await.unwrap_err();
        }
        let sent = server.received_requests().await.unwrap();
        (sent.iter())
            .map(|r| {
                let body: Value = serde_json::from_slice(&r.body).unwrap();
                talk::parse_message(&unb64(body["body"].as_str().unwrap()).unwrap()).unwrap().0.client
            })
            .collect::<Vec<_>>()
    });
    assert_eq!(clients.len(), 4, "each tried twice");
    assert_eq!(clients[0], clients[1], "the try made by itself is the same message");
    assert_eq!(clients[2], clients[3]);
    assert_ne!(clients[0], clients[2], "sent again by the person, it is another");
}

/// "Typing" is said at most every three seconds in each room, again for
/// the next message however soon after the last, and tried again soon when
/// it did not get through.
#[test]
fn typing_is_said_in_each_room_and_for_each_message() {
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let mut f = Fixture::new();
    let server = f.rt.block_on(MockServer::start());
    let app = hearth_core_api::AppId { platform: "android".into(), build: 1 };
    Arc::get_mut(&mut f.talk).unwrap().api = hearth_core_api::Client::new(&server.uri(), &app).unwrap();
    f.room(1, "direct", "");
    f.room(2, "group", "Trip");
    f.rt.block_on(async {
        let said = async |room: i64| {
            let to = format!("/api/v1/talk/rooms/{room}/typing");
            server.received_requests().await.unwrap().iter().filter(|r| r.url.path() == to).count()
        };
        Mock::given(method("POST"))
            .and(path("/api/v1/talk/rooms/1/typing"))
            .respond_with(ResponseTemplate::new(204))
            .mount(&server)
            .await;
        for _ in 0..5 {
            f.talk.typing(1).await.unwrap();
        }
        assert_eq!(said(1).await, 1, "once for a run of keys");
        f.talk.send_text(1, "On my way", None).unwrap();
        f.talk.typing(1).await.unwrap();
        f.talk.typing(1).await.unwrap();
        assert_eq!(said(1).await, 2, "the next message, begun at once");

        // Another room at the same moment; refused, it is said again soon
        // and not at every key.
        let refused =
            ResponseTemplate::new(503).set_body_json(json!({"status": 503, "code": "busy", "message": "Try again"}));
        let trip = || Mock::given(method("POST")).and(path("/api/v1/talk/rooms/2/typing"));
        trip().respond_with(refused).up_to_n_times(1).mount(&server).await;
        trip().respond_with(ResponseTemplate::new(204)).mount(&server).await;
        assert!(f.talk.typing(2).await.is_err());
        f.talk.typing(2).await.unwrap();
        assert_eq!(said(2).await, 1);
        *f.talk.lock_live().typing_sent.get_mut(&2).unwrap() -= 1000;
        f.talk.typing(2).await.unwrap();
        assert_eq!(said(2).await, 2);
    });
}

/// Who types shows at once, goes as their message comes, and shows too for
/// someone this device has not met (a group never opened here), whose name
/// is read then; one's own typing on another device shows nothing.
#[test]
fn typing_shows_whoever_writes() {
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let mut f = Fixture::new();
    let server = f.rt.block_on(MockServer::start());
    let app = hearth_core_api::AppId { platform: "android".into(), build: 1 };
    Arc::get_mut(&mut f.talk).unwrap().api = hearth_core_api::Client::new(&server.uri(), &app).unwrap();
    f.room(3, "group", "Trip");
    let member = |user: i64, name: &str| {
        json!({"user": user, "username": name.to_lowercase(), "displayName": name, "role": "member",
               "guest": false, "readSeq": 0, "pending": false})
    };
    let room = json!({"guests": [], "members": [member(ME, "Demo"), member(BEN, "Ben Okafor"), member(5, "Cara")]});
    f.rt.block_on(
        Mock::given(method("GET"))
            .and(path("/api/v1/talk/rooms/3"))
            .respond_with(ResponseTemplate::new(200).set_body_json(room))
            .expect(1)
            .mount(&server),
    );
    let writes = |user: i64| {
        let ev = json!({"t": "typing", "room": 3, "user": user});
        f.talk.take_event(serde_json::from_value(ev).unwrap()).unwrap();
    };
    writes(ME);
    assert!(f.talk.typing_names(3).is_empty(), "one's own other device");
    writes(BEN);
    assert_eq!(f.talk.typing_names(3), ["Ben Okafor"]);
    let row = f.message(3, 8, BEN, kind::MESSAGE, 0, json!({"v": 1, "text": "Here"}));
    f.talk.take_event(message_event(&row, Some(1))).unwrap();
    assert!(f.talk.typing_names(3).is_empty(), "his message came");
    writes(5);
    let until = Instant::now() + Duration::from_secs(5);
    while f.talk.typing_names(3).is_empty() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(f.talk.typing_names(3), ["Cara"]);
    let told = f.told.0.lock().unwrap().clone();
    assert!(told.contains(&"typing 3 Cara".to_string()), "{told:?}");
    f.rt.block_on(server.verify());
}

/// In a call the live stream runs with the app behind (and for a call
/// answered there, starts): the call's next key comes by it alone. It
/// stops with the call. After a gap the key made meanwhile is fetched.
#[test]
fn a_call_keeps_the_live_stream_and_its_key_with_the_app_behind() {
    let mut f = Fixture::new();
    f.room(3, "group", "Trip");
    let streaming = |f: &Fixture| f.talk.lock_live().stream.is_some();
    f.talk.start();
    f.talk.stop();
    assert!(!streaming(&f), "behind, in no call");
    f.talk.lock_live().joined.insert(9, (3, 1, 0));
    f.talk.listen();
    f.talk.stop();
    assert!(streaming(&f), "behind, in a call");

    // Someone was taken out while the stream was down: the list names a
    // key this device has not opened.
    let next = json!({"v": 1, "notice": "callkey", "n": 1, "key": b64(&[7; 32])});
    f.store.put_talk_messages(&[f.message(3, 5, BEN, kind::NOTICE, 1, next)]).unwrap();
    let call = json!({"id": 9, "room": 3, "startSeq": 1, "keySeq": 5, "video": false, "startedBy": BEN,
        "startedAt": "2026-12-10T10:00:00Z", "people": [BEN, ME], "joined": [BEN, ME]});
    f.store.set_talk_call(3, Some(&call.to_string())).unwrap();
    f.rt.block_on(f.talk.current_call_keys());
    assert_eq!(f.talk.lock_live().call_keys.get(&(3, 5)), Some(&([7; 32], 1)));
    assert_eq!(f.talk.lock_live().joined.get(&9), Some(&(3, 1, 1)), "handed on as the call's key now");

    f.talk.left_call(9);
    assert!(!streaming(&f), "the call is over");
    f.talk.start();
    f.talk.lock_live().joined.insert(9, (3, 1, 0));
    f.talk.left_call(9);
    assert!(streaming(&f), "in front");
}

#[test]
fn the_device_key_seals_and_another_does_not_open() {
    let f = Fixture::new();
    let sealed = f.talk.seal_local(b"room key");
    assert_eq!(&**f.talk.open_local(&sealed).unwrap(), b"room key");
    let mut changed = sealed.clone();
    changed[20] ^= 1;
    assert!(f.talk.open_local(&changed).is_err());
    // Another device (another device key) cannot open it.
    let other = Fixture::new();
    assert!(other.talk.open_local(&sealed).is_err());
}

#[test]
fn kept_keys_that_no_longer_open_are_forgotten_not_used() {
    let f = Fixture::new();
    // The kept identities no longer open with the kept unlock key
    // (another sign-in's): the next start forgets Talk instead of failing.
    f.secrets.set(&format!("talk.unlock.{ME}"), &b64(&[9u8; 32]));
    let again = Fixture::start(&f.rt, &f.dir, &f.store, &f.secrets, &f.told);
    assert_eq!(again.key_state(), KeyState::Unavailable);
    assert!(f.secrets.get(&format!("talk.unlock.{ME}")).is_none());
}

/// The chat list from the store: 200 rooms, each with its last message
/// opened, under 100 ms (opening every line included).
#[test]
fn budget_chat_list_from_the_store_100ms() {
    let mut f = Fixture::new();
    let mut rows = Vec::new();
    for id in 1..=200 {
        f.room(id, if id % 2 == 0 { "direct" } else { "group" }, &format!("Room {id}"));
        rows.push(f.message(id, 1, BEN, kind::MESSAGE, 0, json!({"v": 1, "text": format!("Last words in room {id}")})));
    }
    f.store.put_talk_messages(&rows).unwrap();
    // A start: nothing opened in memory yet.
    let cold = Fixture::start(&f.rt, &f.dir, &f.store, &f.secrets, &f.told);
    let t = Instant::now();
    let rooms = cold.rooms().unwrap();
    let took = t.elapsed();
    assert_eq!(rooms.len(), 200);
    assert!(rooms.iter().all(|r| r.last.as_ref().is_some_and(|l| l.text.starts_with("Last words"))));
    eprintln!("budget: chat list of 200 rooms {took:?}");
    assert!(took < Duration::from_millis(100), "chat list took {took:?}");
}

/// A chat's last 50 messages, opened and folded, from a room of 10,000
/// with reactions: under 100 ms; a page from the middle (the scroll) too.
#[test]
fn budget_last_50_and_a_page_of_10000_100ms() {
    let mut f = Fixture::new();
    f.room(1, "direct", "");
    let mut rows = Vec::new();
    for seq in 1..=10_000 {
        let who = if seq % 3 == 0 { ME } else { BEN };
        rows.push(f.message(1, seq, who, kind::MESSAGE, 0, json!({"v": 1, "text": format!("Message {seq}")})));
    }
    for (i, seq) in (9_951..=10_000).enumerate() {
        rows.push(f.message(
            1,
            10_001 + i as i64,
            BEN,
            kind::REACTION,
            seq,
            json!({"v": 1, "emoji": "❤️", "on": true}),
        ));
    }
    f.store.put_talk_messages(&rows).unwrap();
    let cold = Fixture::start(&f.rt, &f.dir, &f.store, &f.secrets, &f.told);
    let t = Instant::now();
    let page = cold.messages(1, None, 50).unwrap();
    let took = t.elapsed();
    assert_eq!(page.len(), 50);
    assert_eq!(page.last().unwrap().body, Body::Text { text: "Message 10000".into() });
    assert!(page.iter().all(|m| m.reactions.len() == 1));
    assert!(took < Duration::from_millis(100), "last 50 took {took:?}");

    let t = Instant::now();
    let middle = cold.messages(1, Some(5_000), 50).unwrap();
    let took = t.elapsed();
    assert_eq!(middle.first().unwrap().seq, 4_950);
    assert!(took < Duration::from_millis(100), "a page of 10,000 took {took:?}");
}

/// A send to the bubble shown: sealed under the device key, in the
/// outbox, the app told, the row read back, under 16 ms.
#[test]
fn budget_send_shown_16ms() {
    let mut f = Fixture::new();
    f.room(1, "direct", "");
    let rows: Vec<_> = (1..=50).map(|s| f.message(1, s, BEN, kind::MESSAGE, 0, json!({"v": 1, "text": "x"}))).collect();
    f.store.put_talk_messages(&rows).unwrap();
    // Warm, as a chat is when the person types in it.
    f.talk.messages(1, None, 50).unwrap();
    let mut worst = Duration::ZERO;
    for i in 0..20 {
        let t = Instant::now();
        f.talk.send_text(1, &format!("Quick {i}"), None).unwrap();
        worst = worst.max(t.elapsed());
    }
    assert!(worst < Duration::from_millis(16), "a send took {worst:?}");
}

/// Two direct chats with one person (Hearth keeps one Standard and one
/// Encrypted per pair): both are twins, so the list marks the Encrypted
/// one too; a direct chat with someone else, and a group, are not.
#[test]
fn two_direct_chats_with_one_person_are_twins() {
    let f = Fixture::new();
    let put = |id: i64, kind: &str, peer: i64, standard: bool| {
        f.store
            .put_talk_room(&TalkRoomRow {
                id,
                kind: kind.into(),
                name: String::new(),
                peer,
                members: 2,
                last_at: id,
                standard,
                ..TalkRoomRow::default()
            })
            .unwrap();
    };
    put(1, "direct", BEN, false);
    put(2, "direct", BEN, true);
    put(3, "direct", BEN + 100, false);
    put(4, "group", 0, false);
    let twin = |id: i64| f.talk.rooms().unwrap().into_iter().find(|r| r.id == id).unwrap().twin;
    assert!(twin(1) && twin(2), "both chats with one person are twins");
    assert!(!twin(3), "a single direct chat is not a twin");
    assert!(!twin(4), "a group is not a twin");
    assert!(f.talk.room(1).unwrap().unwrap().twin, "one room read alone knows it too");
}

/// A ring stops on every device of the person from the live stream as
/// well as the push: when the call ends, when the person is in it
/// (answered on another device), and when they declined it on another;
/// someone else answering a group call leaves it ringing here.
#[test]
fn the_live_stream_stops_a_ring() {
    let mut f = Fixture::new();
    f.room(3, "group", "Trip");
    let call = |people: Value, ended: bool, declined: i64| {
        let mut c = json!({"id": 9, "room": 3, "startSeq": 1, "keySeq": 1, "video": false, "startedBy": BEN,
            "startedAt": "2026-12-10T10:00:00Z", "people": people, "joined": people});
        if ended {
            c["endedAt"] = json!("2026-12-10T10:01:00Z");
        }
        let ev: crate::events::TalkEvent =
            serde_json::from_value(json!({"t": "call", "room": 3, "call": c, "declined": declined})).unwrap();
        f.told.0.lock().unwrap().clear();
        f.talk.take_event(ev).unwrap();
        f.told.0.lock().unwrap().contains(&"ring stopped 3 9".to_string())
    };
    assert!(!call(json!([BEN]), false, 0), "still ringing: only the caller is in it");
    assert!(!call(json!([BEN, 5]), false, 0), "someone else answered a group call: still ringing here");
    assert!(call(json!([BEN, ME]), false, 0), "answered on another device");
    assert!(call(json!([BEN]), false, ME), "declined on another device");
    assert!(!call(json!([BEN]), false, 5), "someone else declined");
    assert!(call(json!([]), true, 0), "over");
}

/// A room's kind and a message's place are what this device knows, not
/// what a list or a row says anew.
mod reading {
    use super::*;

    /// A row as Hearth hands over a Standard room's message.
    fn plain(room: i64, seq: i64, sender: i64, k: u8, reference: i64, payload: Value) -> TalkMessageRow {
        let client: [u8; 16] = rand::random();
        let body = crate::plain::build(k, room, sender, reference, client, payload.to_string().as_bytes()).unwrap();
        TalkMessageRow {
            room,
            seq,
            sender,
            kind: k as i64,
            reference,
            generation: 0,
            at: 1_000 + seq,
            client: crate::hex(&client),
            body,
            hidden: false,
        }
    }

    /// The body of the message at `seq` as the chat shows it.
    fn shown(f: &Fixture, room: i64, seq: i64) -> Body {
        f.talk.messages(room, None, 50).unwrap().into_iter().find(|m| m.seq == seq).unwrap().body
    }

    /// Calls' keys handed to LiveKit so far.
    fn keys_told(f: &Fixture) -> Vec<String> {
        f.told.0.lock().unwrap().iter().filter(|t| t.starts_with("key ")).cloned().collect()
    }

    #[test]
    fn an_encrypted_room_opens_sealed_messages_alone() {
        let mut f = Fixture::new();
        f.room(1, "direct", "");
        f.talk.lock_live().joined.insert(9, (1, 1, 0));
        let words = json!({"v": 1, "text": "Hello", "bot": "webhook", "botName": "CI"});
        let next = json!({"v": 1, "notice": "callkey", "n": 1, "key": b64(&[7; 32])});
        let first = json!({"v": 1, "notice": "call", "key": b64(&[8; 32])});
        let check = |f: &Fixture, from: i64| {
            let rows = [
                plain(1, from, BEN, kind::MESSAGE, 0, words.clone()),
                plain(1, from + 1, BEN, kind::NOTICE, 1, next.clone()),
                plain(1, from + 2, BEN, kind::NOTICE, 0, first.clone()),
            ];
            for r in &rows {
                f.talk.take_event(message_event(r, None)).unwrap();
                assert!(f.talk.open_row(r).payload.is_none());
            }
            assert_eq!(shown(f, 1, from), Body::Unreadable);
            assert!(f.talk.lock_live().call_keys.is_empty());
            assert!(keys_told(f).is_empty());
        };
        check(&f, 2);
        // Called Standard by a later list, it stays what it was: neither
        // read nor written unsealed.
        let mut row = f.store.talk_room(1).unwrap().unwrap();
        row.standard = true;
        f.store.put_talk_room(&row).unwrap();
        assert!(!f.talk.room(1).unwrap().unwrap().standard);
        f.store.put_talk_rooms(std::slice::from_ref(&row), ME).unwrap();
        assert!(!f.talk.room(1).unwrap().unwrap().standard);
        check(&f, 10);
        // Gone from the list and back: the keys held say what it is.
        f.store.put_talk_rooms(&[], ME).unwrap();
        f.store.put_talk_rooms(std::slice::from_ref(&row), ME).unwrap();
        assert!(!f.talk.room(1).unwrap().unwrap().standard);
        check(&f, 20);
        let sealed =
            f.rt.block_on(f.talk.seal_for(
                1,
                kind::MESSAGE,
                0,
                [3; 16],
                &crate::payload::Payload { v: Some(1), ..Default::default() },
            ))
            .unwrap();
        assert!(!crate::plain::is_plain(&sealed.body));
    }

    #[test]
    fn a_standard_rooms_message_names_its_room() {
        let f = Fixture::new();
        let row = TalkRoomRow { id: 3, kind: "group".into(), standard: true, ..TalkRoomRow::default() };
        f.store.put_talk_room(&row).unwrap();
        let hello = json!({"v": 1, "text": "Hello"});
        let mut other = plain(4, 2, BEN, kind::MESSAGE, 0, hello.clone());
        other.room = 3;
        f.store.put_talk_messages(&[plain(3, 1, BEN, kind::MESSAGE, 0, hello), other]).unwrap();
        assert_eq!(shown(&f, 3, 1), Body::Text { text: "Hello".into() });
        assert_eq!(shown(&f, 3, 2), Body::Unreadable);
        // Keys that come for a room make it Encrypted.
        f.store.put_talk_room_key(3, 1, b"sealed").unwrap();
        assert!(!f.store.talk_room(3).unwrap().unwrap().standard);
    }

    #[test]
    fn a_sealed_message_opens_only_as_its_header_says() {
        let mut f = Fixture::new();
        f.room(1, "group", "Trip");
        f.room(2, "group", "Work");
        let good = f.message(1, 5, BEN, kind::MESSAGE, 3, json!({"v": 1, "text": "Yes"}));
        assert!(f.talk.open_row(&good).payload.is_some());
        let not = |what: &str, row: TalkMessageRow| {
            assert!(f.talk.open_row(&row).payload.is_none(), "{what}, opened before");
            let unseen = TalkMessageRow { seq: 50, ..row };
            assert!(f.talk.open_row(&unseen).payload.is_none(), "{what}, not opened before");
        };
        not("another room", TalkMessageRow { room: 2, ..good.clone() });
        not("another sender", TalkMessageRow { sender: ME, ..good.clone() });
        not("no member", TalkMessageRow { sender: 0, ..good.clone() });
        not("another reference", TalkMessageRow { reference: 0, ..good.clone() });
        not("another kind", TalkMessageRow { kind: kind::EDIT as i64, ..good.clone() });
        not("another generation", TalkMessageRow { generation: 2, ..good.clone() });
        // Another message under a seq already opened is read for itself.
        let second = f.message(1, 5, ME, kind::MESSAGE, 0, json!({"v": 1, "text": "No"}));
        let read = f.talk.open_row(&second);
        assert_eq!(read.payload.as_ref().unwrap().text.as_deref(), Some("No"));
    }

    #[test]
    fn a_calls_next_key_names_that_call() {
        let mut f = Fixture::new();
        f.room(1, "group", "Trip");
        f.talk.lock_live().joined.insert(9, (1, 6, 0));
        let key = |b: u8| json!({"v": 1, "notice": "callkey", "n": 1, "key": b64(&[b; 32])});
        f.talk.open_row(&f.message(1, 7, BEN, kind::NOTICE, 2, key(7)));
        assert!(keys_told(&f).is_empty(), "an earlier call's key");
        f.talk.open_row(&f.message(1, 8, BEN, kind::NOTICE, 6, key(8)));
        assert_eq!(keys_told(&f), ["key 9 8 1"]);
    }

    #[test]
    fn a_message_for_later_is_the_persons_own_for_that_chat() {
        let mut f = Fixture::new();
        f.room(1, "group", "Trip");
        f.room(2, "group", "Work");
        let words = json!({"v": 1, "text": "Later"});
        let mine = f.message(1, 0, ME, kind::MESSAGE, 4, words.clone());
        let opens = |room: i64, thread: i64, body: &[u8]| f.talk.open_own(room, thread, body).1.is_some();
        assert!(opens(1, 4, &mine.body));
        assert!(!opens(2, 4, &mine.body), "another chat's");
        assert!(!opens(1, 0, &mine.body), "another thread's");
        assert!(!opens(1, 0, &f.message(1, 0, BEN, kind::MESSAGE, 0, words.clone()).body), "someone else's");
        assert!(!opens(1, 0, &plain(1, 0, ME, kind::MESSAGE, 0, words.clone()).body), "unsealed");
        let row = TalkRoomRow { id: 3, kind: "group".into(), standard: true, ..TalkRoomRow::default() };
        f.store.put_talk_room(&row).unwrap();
        assert!(opens(3, 0, &plain(3, 0, ME, kind::MESSAGE, 0, words).body), "a Standard room's");
    }
}

/// Sends written while Hearth had no time for them (so they wait), then
/// the server emptied of its answers: what the test mounts next is all
/// it has.
fn waiting_sends(f: &mut Fixture, rooms: &[i64]) -> (wiremock::MockServer, Vec<String>) {
    use wiremock::{Mock, MockServer, ResponseTemplate, matchers::any};
    let server = f.rt.block_on(MockServer::start());
    let app = hearth_core_api::AppId { platform: "android".into(), build: 1 };
    Arc::get_mut(&mut f.talk).unwrap().api = hearth_core_api::Client::new(&server.uri(), &app).unwrap();
    let busy = || {
        let body = json!({"status": 429, "code": "busy", "message": "Later"});
        Mock::given(any()).respond_with(ResponseTemplate::new(429).set_body_json(body))
    };
    f.rt.block_on(busy().mount(&server));
    let mut keys = Vec::new();
    for &room in rooms {
        if f.store.talk_room(room).unwrap().is_none() {
            f.room(room, "direct", "");
        }
        keys.push(f.talk.send_text(room, "On my way", None).unwrap().key);
        // Each written at a time of its own: the outbox goes in order.
        std::thread::sleep(Duration::from_millis(5));
    }
    f.rt.block_on(async {
        f.talk.flush().await;
        server.reset().await;
    });
    (server, keys)
}

/// Hearth takes any message.
fn takes_messages() -> wiremock::Mock {
    let taken = json!({"seq": 4, "at": "2026-12-22T01:00:00Z", "again": false});
    wiremock::Mock::given(wiremock::matchers::method("POST"))
        .and(wiremock::matchers::path_regex("^/api/v1/talk/rooms/[0-9]+/messages$"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(taken))
}

/// A send whose file is no longer on the device cannot go: it is marked
/// not sent, and the ones after it go. It held up every chat for good.
#[test]
fn a_send_whose_file_is_gone_holds_up_no_other() {
    let mut f = Fixture::new();
    let (server, keys) = waiting_sends(&mut f, &[1, 2]);
    let mut lost = f.store.talk_outbox_one(&keys[0]).unwrap().unwrap();
    lost.file = Some(f.dir.path().join("gone.bin").display().to_string());
    f.store.put_talk_outbox(&lost).unwrap();
    f.rt.block_on(async {
        takes_messages().mount(&server).await;
        f.talk.flush().await;
    });
    assert!(f.store.talk_outbox_one(&keys[1]).unwrap().is_none(), "the next chat's message went");
    assert!(f.store.talk_outbox_one(&keys[0]).unwrap().unwrap().failed.is_some(), "the person sees it did not go");
}

/// A message deleted while its file is on its way up is not sent.
#[test]
fn a_send_deleted_during_its_upload_is_not_sent() {
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, ResponseTemplate};
    let mut f = Fixture::new();
    let (server, keys) = waiting_sends(&mut f, &[1]);
    let file = f.dir.path().join("sealed.bin");
    std::fs::write(&file, b"sealed").unwrap();
    let mut row = f.store.talk_outbox_one(&keys[0]).unwrap().unwrap();
    row.file = Some(file.display().to_string());
    f.store.put_talk_outbox(&row).unwrap();
    let posts = f.rt.block_on(async {
        Mock::given(method("POST"))
            .and(path("/api/v1/talk/rooms/1/attachments"))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(json!({"id": 7})).set_delay(Duration::from_millis(600)),
            )
            .mount(&server)
            .await;
        takes_messages().mount(&server).await;
        let talk = f.talk.clone();
        let sending = tokio::spawn(async move { talk.flush().await });
        tokio::time::sleep(Duration::from_millis(250)).await;
        f.talk.delete(1, &keys[0], true).unwrap();
        sending.await.unwrap();
        server.received_requests().await.unwrap()
    });
    assert!(posts.iter().any(|r| r.url.path().ends_with("/attachments")), "its file was on its way");
    assert!(!posts.iter().any(|r| r.url.path().ends_with("/messages")), "deleted, it was sent all the same");
    assert!(f.store.talk_outbox(None).unwrap().is_empty(), "and it does not come back");
}

/// A message deleted while one before it is being sent is not sent.
#[test]
fn a_waiting_send_deleted_meanwhile_is_not_sent() {
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, ResponseTemplate};
    let mut f = Fixture::new();
    let (server, keys) = waiting_sends(&mut f, &[1, 2]);
    let posts = f.rt.block_on(async {
        let taken = json!({"seq": 4, "at": "2026-12-22T01:00:00Z", "again": false});
        Mock::given(method("POST"))
            .and(path("/api/v1/talk/rooms/1/messages"))
            .respond_with(ResponseTemplate::new(200).set_body_json(taken).set_delay(Duration::from_millis(600)))
            .mount(&server)
            .await;
        takes_messages().mount(&server).await;
        let talk = f.talk.clone();
        let sending = tokio::spawn(async move { talk.flush().await });
        tokio::time::sleep(Duration::from_millis(250)).await;
        f.talk.delete(2, &keys[1], true).unwrap();
        sending.await.unwrap();
        server.received_requests().await.unwrap()
    });
    assert!(!posts.iter().any(|r| r.url.path().contains("/rooms/2/messages")), "deleted, it was sent all the same");
}

/// Hearth cannot take one chat's message (it answers an error each time):
/// the other chats' go. They all waited behind it.
#[test]
fn one_chat_hearth_fails_at_holds_up_no_other() {
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, ResponseTemplate};
    let mut f = Fixture::new();
    let (server, keys) = waiting_sends(&mut f, &[1, 1, 2]);
    f.rt.block_on(async {
        let body = json!({"status": 500, "code": "internal", "message": "Something went wrong"});
        Mock::given(method("POST"))
            .and(path("/api/v1/talk/rooms/1/messages"))
            .respond_with(ResponseTemplate::new(500).set_body_json(body))
            .mount(&server)
            .await;
        takes_messages().mount(&server).await;
        assert!(f.talk.flush().await, "the first chat's are tried again");
    });
    assert!(f.store.talk_outbox_one(&keys[2]).unwrap().is_none(), "the other chat's message went");
    let waiting = f.store.talk_outbox(Some(1)).unwrap();
    assert_eq!(waiting.len(), 2);
    assert!(waiting.iter().all(|o| o.failed.is_none()));
}

/// A pin Hearth refuses, or never heard of, is not shown as pinned, not
/// even while it is asked; nor is one it kept shown as taken away. It was
/// drawn first, and with no connection it stayed.
#[test]
fn a_pin_shows_only_once_hearth_took_it() {
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};
    let mut f = Fixture::new();
    f.room(1, "direct", "");
    let row = f.message(1, 3, BEN, kind::MESSAGE, 0, json!({"v": 1, "text": "Saturday at noon"}));
    f.store.put_talk_messages(std::slice::from_ref(&row)).unwrap();
    let pinned = |f: &Fixture| f.store.talk_pins(1).unwrap().iter().map(|p| p.message.seq).collect::<Vec<_>>();

    // No connection: the list cannot be read back either.
    assert!(f.rt.block_on(f.talk.set_message_pinned(1, &row.client, true)).is_err());
    assert!(pinned(&f).is_empty(), "shown as pinned with no connection");

    let server = f.rt.block_on(MockServer::start());
    let app = hearth_core_api::AppId { platform: "android".into(), build: 1 };
    Arc::get_mut(&mut f.talk).unwrap().api = hearth_core_api::Client::new(&server.uri(), &app).unwrap();
    let pin = |verb: &str| Mock::given(method(verb)).and(path("/api/v1/talk/rooms/1/pins/3"));
    let refusal = || {
        let body = json!({"status": 403, "code": "forbidden", "message": "Only members pin"});
        ResponseTemplate::new(403).set_body_json(body)
    };
    // Refused, a moment later: not shown meanwhile, nor after.
    f.rt.block_on(pin("PUT").respond_with(refusal().set_delay(Duration::from_millis(400))).mount(&server));
    let (talk, key) = (f.talk.clone(), row.client.clone());
    let asking = f.rt.spawn(async move { talk.set_message_pinned(1, &key, true).await });
    std::thread::sleep(Duration::from_millis(200));
    assert!(pinned(&f).is_empty(), "shown before Hearth answered");
    assert!(f.rt.block_on(asking).unwrap().is_err());
    assert!(pinned(&f).is_empty(), "shown though refused");

    // Taken: shown, though the list could not be read after it.
    f.rt.block_on(async {
        server.reset().await;
        pin("PUT").respond_with(ResponseTemplate::new(204)).mount(&server).await;
        pin("DELETE").respond_with(refusal()).mount(&server).await;
    });
    f.rt.block_on(f.talk.set_message_pinned(1, &row.client, true)).unwrap();
    assert_eq!(pinned(&f), [3]);
    // Taking it away is refused: still pinned.
    assert!(f.rt.block_on(f.talk.set_message_pinned(1, &row.client, false)).is_err());
    assert_eq!(pinned(&f), [3], "gone though Hearth kept it");
}

/// Hearth handing out sealed files at the test's own pace, which the mock
/// server cannot (it answers whole): each request of a file is given to
/// `answer` with its place among all (from 0) and the file's id. Returns
/// the address and the ids asked for, in order.
fn slow_hearth(
    answer: impl Fn(usize, i64, &mut std::net::TcpStream) + Send + Sync + 'static,
) -> (String, Arc<Mutex<Vec<i64>>>) {
    use std::io::BufRead;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let uri = format!("http://{}", listener.local_addr().unwrap());
    let asked = Arc::new(Mutex::new(Vec::new()));
    let (answer, seen) = (Arc::new(answer), asked.clone());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let (mut stream, answer, seen) = (stream.unwrap(), answer.clone(), seen.clone());
            std::thread::spawn(move || {
                let mut lines = std::io::BufReader::new(stream.try_clone().unwrap()).lines();
                let Some(Ok(first)) = lines.next() else { return };
                while lines.next().is_some_and(|l| l.is_ok_and(|l| !l.is_empty())) {}
                let path = first.split(' ').nth(1).unwrap();
                let id = path.rsplit('/').next().unwrap().parse().unwrap();
                let n = {
                    let mut all = seen.lock().unwrap();
                    all.push(id);
                    all.len() - 1
                };
                answer(n, id, &mut stream);
            });
        }
    });
    (uri, asked)
}

/// An answer's head for `len` bytes; the connection ends with the answer.
fn head_for(len: usize) -> Vec<u8> {
    format!("HTTP/1.1 200 OK\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n").into_bytes()
}

/// Waits (at most five seconds) until `is` holds: whether it does.
fn held_until(is: impl Fn() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(5);
    while !is() {
        if Instant::now() > end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    true
}

/// A chat with Ben and his photos, megabytes each, as Hearth keeps them.
struct Photos {
    f: Fixture,
    plain: Vec<u8>,
    sealed: Arc<Vec<u8>>,
    key: [u8; 32],
}

impl Photos {
    fn new() -> Photos {
        let mut f = Fixture::new();
        f.room(1, "direct", "");
        let plain: Vec<u8> = (0..3_000_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect();
        let (src, dest) = (f.dir.path().join("photo"), f.dir.path().join("sealed"));
        std::fs::write(&src, &plain).unwrap();
        let key = [7; 32];
        crate::media::seal_file(&src, &dest, &key, hearth_crypt::stream::Header::random(16).unwrap()).unwrap();
        let sealed = Arc::new(std::fs::read(&dest).unwrap());
        Photos { f, plain, sealed, key }
    }

    /// Ben's message with the photo Hearth has under `id`: its key.
    fn photo(&self, id: i64) -> String {
        let file = json!({"id": id, "key": b64(&self.key), "mime": "image/jpeg", "name": "hills.jpg",
                          "size": self.plain.len(), "w": 2000, "h": 1500});
        let row = self.f.message(1, id, BEN, kind::MESSAGE, 0, json!({"v": 1, "file": file}));
        self.f.store.put_talk_messages(std::slice::from_ref(&row)).unwrap();
        row.client
    }

    /// The app's Hearth is the one at `uri`.
    fn reach(&mut self, uri: &str) {
        let app = hearth_core_api::AppId { platform: "android".into(), build: 1 };
        Arc::get_mut(&mut self.f.talk).unwrap().api = hearth_core_api::Client::new(uri, &app).unwrap();
    }
}

/// One photo asked for twice at once (a message and the quote of it, or
/// its bubble drawn again): it is fetched once and both have it whole.
/// Each used to fetch it into the same file: the second emptied what the
/// first had written, the first then could not open it and removed it
/// under the second, and neither had a picture.
#[test]
fn a_photo_asked_for_twice_at_once_is_fetched_once() {
    use std::io::Write;
    use std::sync::atomic::{AtomicBool, Ordering};
    let mut p = Photos::new();
    let (sealed, first_done, second_came) = (p.sealed.clone(), AtomicBool::new(false), AtomicBool::new(false));
    let (uri, asked) = slow_hearth(move |n, _, to| {
        let half = sealed.len() / 2;
        let _ = to.write_all(&head_for(sealed.len()));
        if n == 0 {
            // Half of it, then a second's wait for the other to begin.
            let _ = to.write_all(&sealed[..half]);
            let end = Instant::now() + Duration::from_secs(1);
            while !second_came.load(Ordering::SeqCst) && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(10));
            }
            std::thread::sleep(Duration::from_millis(200));
            let _ = to.write_all(&sealed[half..]);
            first_done.store(true, Ordering::SeqCst);
        } else {
            second_came.store(true, Ordering::SeqCst);
            held_until(|| first_done.load(Ordering::SeqCst));
            std::thread::sleep(Duration::from_millis(300));
            let _ = to.write_all(&sealed);
        }
    });
    let key = p.photo(7);
    p.reach(&uri);
    let (one, two) = p.f.rt.block_on(async {
        let (a, b) = (p.f.talk.clone(), p.f.talk.clone());
        let (k, l) = (key.clone(), key.clone());
        let one = tokio::spawn(async move { a.attachment(1, &k).await });
        let two = tokio::spawn(async move { b.attachment(1, &l).await });
        (one.await.unwrap(), two.await.unwrap())
    });
    let (one, two) = (one.expect("the first has it"), two.expect("the second has it"));
    assert_eq!(one, two);
    assert!(std::fs::read(&one).unwrap() == p.plain, "whole");
    assert_eq!(*asked.lock().unwrap(), [7], "fetched once");
}

/// A photo whose fetch is dropped half-way (the chat was left) is not
/// there in half, and the next to ask for it has it whole.
#[test]
fn a_photo_dropped_half_way_is_fetched_by_the_next() {
    use std::io::Write;
    let mut p = Photos::new();
    let sealed = p.sealed.clone();
    let (uri, asked) = slow_hearth(move |n, _, to| {
        let _ = to.write_all(&head_for(sealed.len()));
        if n == 0 {
            let _ = to.write_all(&sealed[..sealed.len() / 2]);
            std::thread::sleep(Duration::from_secs(5));
        } else {
            let _ = to.write_all(&sealed);
        }
    });
    let key = p.photo(7);
    p.reach(&uri);
    let place = p.f.dir.path().join("talk/cache/1-7.jpg");
    let got = p.f.rt.block_on(async {
        let left = tokio::time::timeout(Duration::from_millis(500), p.f.talk.attachment(1, &key)).await;
        assert!(left.is_err(), "it was still coming");
        assert!(!place.exists(), "half a photo under its name");
        tokio::time::timeout(Duration::from_secs(20), p.f.talk.attachment(1, &key)).await
    });
    let got = got.expect("nobody is waited for").expect("fetched");
    assert_eq!(std::path::Path::new(&got), place);
    assert!(std::fs::read(&got).unwrap() == p.plain, "whole");
    assert_eq!(*asked.lock().unwrap(), [7, 7]);
}

/// A photo that takes its time holds up no other.
#[test]
fn different_photos_come_at_the_same_time() {
    use std::io::Write;
    use std::sync::atomic::{AtomicBool, Ordering};
    let mut p = Photos::new();
    let go = Arc::new(AtomicBool::new(false));
    let (sealed, gate) = (p.sealed.clone(), go.clone());
    let (uri, asked) = slow_hearth(move |_, id, to| {
        let _ = to.write_all(&head_for(sealed.len()));
        if id == 7 {
            held_until(|| gate.load(Ordering::SeqCst));
        }
        let _ = to.write_all(&sealed);
    });
    let (slow, quick) = (p.photo(7), p.photo(8));
    p.reach(&uri);
    p.f.rt.block_on(async {
        let talk = p.f.talk.clone();
        let waiting = tokio::spawn(async move { talk.attachment(1, &slow).await });
        while asked.lock().unwrap().is_empty() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let quick = tokio::time::timeout(Duration::from_secs(3), p.f.talk.attachment(1, &quick)).await;
        assert!(!waiting.is_finished(), "the slow one is still coming");
        assert!(std::fs::read(quick.expect("not held up").unwrap()).unwrap() == p.plain);
        go.store(true, Ordering::SeqCst);
        assert!(std::fs::read(waiting.await.unwrap().unwrap()).unwrap() == p.plain);
    });
}
