//! The stand-in's Talk (docs/plans/talk-core.md, section 9): enough of
//! Hearth's Talk for the apps' UI tests and the core's end-to-end test,
//! with real keys and real sealed messages made by Hearth's own crypto
//! crate, so the core opens them exactly as it opens Hearth's.
//!
//! People: demo (1, the signed-in person), Ben Okafor (4) and Cara Diaz
//! (5), each with Talk keys made at start; demo's unlock key is released
//! as Hearth's sealed copy. Rooms: a direct chat with Ben and the group
//! "Weekend trip", with a few messages each. Ben answers every message
//! sent to a room he is in ("Got it") and reads it, so ticks turn to Read.
//!
//! Standard rooms (Hearth's docs/plans/talk-standard.md) as Hearth keeps
//! them: made as asked (`standard`; left out, a group is Standard), their
//! messages unsealed (magic HRTC, generation 0), a sealed message refused
//! in one and the other way. "@Copilot" in a Standard room is answered by
//! the server: the Copilot types, then writes as sender 0.
//!
//! Controls for tests: `POST /standin/talk/ring` `{"room": n}` makes Ben
//! call (answers `{"call", "key"}`); `POST /standin/talk/big` adds the
//! room "Archive" with 10,000 messages (for the scroll budget);
//! `POST /standin/talk/typing` `{"room": n}` makes Ben type, and
//! `POST /standin/talk/typed` lists who said they were typing, and where;
//! `POST /standin/talk/push` lists demo's push tokens and the call pushes
//! sent to the VoIP ones; `POST /standin/talk/bots` `{"room": n}` (or
//! `{"name": "..."}`, the newest room of that name) writes
//! into a Standard room what only the server writes: a webhook's message,
//! a guest's, a poll with a vote, and the Copilot's refusal.
//!
//! The live stream (`GET /api/v1/events`) is written by hand on the raw
//! connection (main.rs): events go out the moment they happen.

use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use hearth_crypt::identity::Identity;
use hearth_crypt::stream::{Header, StreamKey};
use hearth_crypt::talk::{self, Keyring, kind};
use serde_json::{Value, json};
use sha2::Digest;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::mpsc::Sender;
use tiny_http::Method;

/// The signed-in person and the two others.
pub(crate) const DEMO: i64 = 1;
const BEN: i64 = 4;
const CARA: i64 = 5;
/// Hearth's device tag for the stand-in's session.
const TAG: &str = "standin-tag";

struct Person {
    id: i64,
    username: &'static str,
    name: &'static str,
    unlock: [u8; 32],
    public: Vec<u8>,
    sealed: Vec<u8>,
    ring: Keyring,
}

#[derive(Clone)]
struct Msg {
    seq: i64,
    sender: i64,
    kind: u8,
    reference: i64,
    generation: u32,
    at: String,
    body: Vec<u8>,
    client: [u8; 16],
}

struct Gen {
    creator: i64,
    commitment: Vec<u8>,
    signature: Vec<u8>,
    /// Each member's wrap and its key number (talk-rooms' keysAfter).
    wraps: HashMap<i64, (Vec<u8>, i64)>,
}

struct Room {
    id: i64,
    kind: &'static str,
    name: String,
    members: Vec<i64>,
    generation: u32,
    rotate: bool,
    gens: HashMap<u32, Gen>,
    messages: Vec<Msg>,
    reads: HashMap<i64, i64>,
    favourite: HashSet<i64>,
    call: Option<Value>,
    attachments: HashMap<i64, Vec<u8>>,
    /// A Standard room: messages unsealed, no generations.
    standard: bool,
    /// Pinned messages, the newest pin last: (seq, who pinned, when).
    pins: Vec<(i64, i64, String)>,
    /// Who muted the chat (Hearth keeps it per person).
    muted: HashSet<i64>,
    /// The picture's version (0: none), moved on by each new picture.
    picture: i64,
    /// The chat's owner (who may take people out).
    owner: i64,
    /// Who deleted the chat for themselves, and up to which message.
    cleared: HashMap<i64, i64>,
    /// The messages each person removed for themselves (Delete for me).
    removed: HashMap<i64, BTreeSet<i64>>,
}

impl Room {
    /// `user` has the message still: they removed neither it, nor what it
    /// names (an edit's or a reaction's message, a reply's root).
    fn has(&self, user: i64, m: &Msg) -> bool {
        self.removed.get(&user).is_none_or(|gone| !gone.contains(&m.seq) && !gone.contains(&m.reference))
    }

    /// The last message `user` deleted with the chat (0: none).
    fn cleared(&self, user: i64) -> i64 {
        self.cleared.get(&user).copied().unwrap_or(0)
    }

    /// The chat is in `user`'s list: a member's, unless they deleted it
    /// and nothing has been written since.
    fn listed(&self, user: i64) -> bool {
        let from = self.cleared(user);
        self.members.contains(&user)
            && (from == 0 || self.messages.iter().any(|m| m.seq > from && m.kind == kind::MESSAGE && m.reference == 0))
    }
}

/// A Standard room's message starts with this (Hearth's plain.go).
const PLAIN_MAGIC: &[u8; 4] = b"HRTC";

/// A Standard room's message as Hearth's PlainMessage writes it: the
/// sealed header's layout (generation and pgen 0) under the HRTC magic,
/// then the payload's JSON. `sender` is signed: 0 the server, below 0 a
/// guest.
fn plain_message(k: u8, room: i64, sender: i64, reference: i64, client: [u8; 16], payload: &Value) -> Vec<u8> {
    let head = talk::Head {
        kind: k,
        room: room as u64,
        generation: 0,
        sender: sender as u64,
        sender_pgen: 0,
        reference: reference as u64,
        client,
    };
    let mut m = head.to_bytes().to_vec();
    m[..4].copy_from_slice(PLAIN_MAGIC);
    m.extend_from_slice(payload.to_string().as_bytes());
    m
}

/// A Standard room's message read as Hearth's ParsePlain does: its header
/// (kind, room, sender, reference, client) and payload, or None.
fn plain_parse(m: &[u8]) -> Option<(u8, i64, i64, i64, [u8; 16], Value)> {
    if m.len() <= talk::HEAD_LEN || &m[..4] != PLAIN_MAGIC || m[4] != 1 || m[5] == 0 || m[5] > kind::LAST {
        return None;
    }
    let i64_at = |i: usize| i64::from_be_bytes(m[i..i + 8].try_into().expect("8"));
    if m[14..18] != [0; 4] || m[26..30] != [0; 4] {
        return None;
    }
    let payload: Value = serde_json::from_slice(&m[talk::HEAD_LEN..]).ok()?;
    (payload["v"] == 1).then_some(())?;
    Some((m[5], i64_at(6), i64_at(18), i64_at(30), m[38..54].try_into().ok()?, payload))
}

/// Talk's state.
pub(crate) struct Talk {
    people: Vec<Person>,
    rooms: Vec<Room>,
    key_number: i64,
    next_room: i64,
    next_attachment: i64,
    next_call: i64,
    clock: i64,
    /// Open event streams: whose, and where their events go.
    streams: Vec<(i64, Sender<String>)>,
    /// Demo's push tokens by kind, and the call pushes Hearth would have
    /// sent to the VoIP ones (`POST /standin/talk/push`).
    push_tokens: Vec<(String, String)>,
    pushes: Vec<Value>,
    /// Who said they were typing, and in which room, each time
    /// (`POST /standin/talk/typed`).
    typed: Vec<Value>,
    /// Messages to send later, as Hearth's talk_scheduled keeps them.
    scheduled: Vec<Sched>,
    next_scheduled: i64,
    /// Demo turned Hearth's sealed copy of the unlock key off (`POST
    /// /standin/talk/sealed-copy` `{"kept": false}`): a passkey opens Talk.
    no_sealed_copy: bool,
    /// The passkeys' wraps of demo's unlock key, as the app made them.
    prf_wraps: Vec<Value>,
}

/// A message to send later: the sealed bytes as the device sealed them,
/// the time, and whether the room's keys moved on since (stale).
struct Sched {
    id: i64,
    user: i64,
    room: i64,
    at: String,
    body: Vec<u8>,
    /// The sender's own id of the message: the same one again is this one.
    client: [u8; 16],
    reference: i64,
    generation: u32,
    stale: bool,
}

/// The seeded history's times: fixed, a minute apart from 2026-12-01
/// 09:00 UTC, so the pictures stay the same.
fn now_text(n: i64) -> String {
    time_text(1_796_115_600 + n * 60)
}

/// What happens during a test (a send, Ben's answer, a call) is stamped
/// with the real time, `later` seconds from now: answers come after what
/// they answer, in time order and under the right day.
pub(crate) fn real_text(later: i64) -> String {
    let now =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    time_text(now + later)
}

/// A Unix time as RFC 3339 in UTC.
fn time_text(t: i64) -> String {
    let (d, s) = (t.div_euclid(86_400), t.rem_euclid(86_400));
    let (y, m, day) = civil(d);
    format!("{y:04}-{m:02}-{day:02}T{:02}:{:02}:{:02}Z", s / 3600, s % 3600 / 60, s % 60)
}

/// Days since 1970-01-01 as a date (Howard Hinnant's civil_from_days).
fn civil(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

fn random<const N: usize>() -> [u8; N] {
    let mut out = [0u8; N];
    for c in out.chunks_mut(32) {
        let k = hearth_crypt::random_key().expect("random");
        c.copy_from_slice(&k[..c.len()]);
    }
    out
}

impl Default for Talk {
    fn default() -> Self {
        Talk::seeded()
    }
}

impl Talk {
    /// The people, their keys and the rooms tests start from.
    pub(crate) fn seeded() -> Talk {
        let mut people: Vec<Person> =
            [(DEMO, "demo", "Demo Person"), (BEN, "ben", "Ben Okafor"), (CARA, "cara", "Cara Diaz")]
                .into_iter()
                .map(|(id, username, name)| {
                    let unlock = random::<32>();
                    let identity = Identity::generate().expect("keys");
                    let sealed = talk::seal_identity(&unlock, &identity, id as u64, 1).expect("seal");
                    let public = identity.public_bundle();
                    let mut ring = Keyring::new(id as u64);
                    ring.add_identity(1, identity);
                    Person { id, username, name, unlock, public, sealed, ring }
                })
                .collect();
        // Everyone knows everyone's signing key.
        let all: Vec<(i64, Vec<u8>)> = people.iter().map(|p| (p.id, p.public.clone())).collect();
        for p in &mut people {
            for (id, public) in &all {
                if *id != p.id {
                    p.ring.add_person(*id as u64, 1, public).expect("public bundle");
                }
            }
        }
        let mut t = Talk {
            people,
            rooms: Vec::new(),
            key_number: 0,
            next_room: 1,
            next_attachment: 1,
            next_call: 1,
            typed: Vec::new(),
            clock: 0,
            streams: Vec::new(),
            push_tokens: Vec::new(),
            pushes: Vec::new(),
            scheduled: Vec::new(),
            next_scheduled: 1,
            no_sealed_copy: false,
            prf_wraps: Vec::new(),
        };
        let direct = t.add_room("direct", "", vec![DEMO, BEN], BEN);
        t.say(direct, BEN, kind::MESSAGE, 0, json!({"v": 1, "text": "Hi! Are you coming on Saturday?"}));
        t.say(direct, DEMO, kind::MESSAGE, 0, json!({"v": 1, "text": "Yes, see you at ten."}));
        t.say(direct, BEN, kind::MESSAGE, 0, json!({"v": 1, "text": "Great, I'll bring the map."}));
        // The last event folds into an older line, as on a chat read
        // after a reaction arrived while the device was away.
        t.say(direct, BEN, kind::REACTION, 2, json!({"v": 1, "emoji": "👍", "on": true}));
        let group = t.add_room("group", "Weekend trip", vec![DEMO, BEN, CARA], CARA);
        t.say(group, CARA, kind::MESSAGE, 0, json!({"v": 1, "text": "The train leaves at 9:40."}));
        t.say(group, BEN, kind::MESSAGE, 0, json!({"v": 1, "text": "I'll bring snacks."}));
        for r in &mut t.rooms {
            let last = r.messages.last().map(|m| m.seq).unwrap_or(0);
            r.reads.insert(BEN, last);
            r.reads.insert(CARA, last);
            // Demo has read the direct chat up to its own message only.
            r.reads.insert(DEMO, if r.kind == "direct" { 2 } else { 0 });
        }
        t
    }

    fn person(&self, id: i64) -> &Person {
        self.people.iter().find(|p| p.id == id).expect("a stand-in person")
    }

    fn person_mut(&mut self, id: i64) -> &mut Person {
        self.people.iter_mut().find(|p| p.id == id).expect("a stand-in person")
    }

    fn room(&mut self, id: i64) -> Option<&mut Room> {
        self.rooms.iter_mut().find(|r| r.id == id)
    }

    /// A room with generation 1 made by `creator` and wrapped for all.
    fn add_room(&mut self, kind: &'static str, name: &str, members: Vec<i64>, creator: i64) -> i64 {
        let id = self.next_room;
        self.next_room += 1;
        self.rooms.push(Room {
            id,
            kind,
            name: name.into(),
            members: members.clone(),
            generation: 0,
            rotate: false,
            gens: HashMap::new(),
            messages: Vec::new(),
            reads: HashMap::new(),
            favourite: HashSet::new(),
            call: None,
            attachments: HashMap::new(),
            standard: false,
            pins: Vec::new(),
            muted: HashSet::new(),
            picture: 0,
            owner: creator,
            cleared: HashMap::new(),
            removed: HashMap::new(),
        });
        let g = self.person_mut(creator).ring.new_generation(id as u64, 1).expect("generation");
        let mut wraps = HashMap::new();
        for m in &members {
            let w = talk::wrap_room_key(&self.person(*m).public, &g.key, id as u64, 1).expect("wrap");
            self.key_number += 1;
            wraps.insert(*m, (w, self.key_number));
            if *m != creator {
                self.person_mut(*m).ring.add_room_key(id as u64, 1, zeroize::Zeroizing::new(*g.key));
            }
        }
        let room = self.room(id).expect("just added");
        room.generation = 1;
        room.gens.insert(1, Gen { creator, commitment: g.commitment.to_vec(), signature: g.signature.to_vec(), wraps });
        id
    }

    /// Seals a payload as `who` in the room's generation and stores it,
    /// at the seeded history's next time.
    fn say(&mut self, room: i64, who: i64, k: u8, reference: i64, payload: Value) -> Msg {
        self.clock += 1;
        let at = now_text(self.clock);
        self.say_at(room, who, k, reference, payload, at)
    }

    /// [`Talk::say`] at a given time: sealed in an Encrypted room,
    /// unsealed in a Standard one (`who` 0: the server, below 0: a guest).
    fn say_at(&mut self, room: i64, who: i64, k: u8, reference: i64, payload: Value, at: String) -> Msg {
        let r = self.room(room).expect("room");
        let (generation, standard) = (r.generation, r.standard);
        let client = random::<16>();
        let body = if standard {
            plain_message(k, room, who, reference, client, &payload)
        } else {
            self.person(who)
                .ring
                .seal(k, room as u64, generation, reference as u64, client, payload.to_string().as_bytes())
                .expect("seal")
        };
        let r = self.room(room).expect("room");
        let m = Msg { seq: r.messages.len() as i64 + 1, sender: who, kind: k, reference, generation, at, body, client };
        r.messages.push(m.clone());
        m
    }

    /// A root's replies not deleted.
    fn replies(r: &Room, root: i64) -> i64 {
        let deleted = |seq: i64| r.messages.iter().any(|d| d.kind == kind::DELETE && d.reference == seq);
        r.messages.iter().filter(|m| m.kind == kind::MESSAGE && m.reference == root && !deleted(m.seq)).count() as i64
    }

    /// [Self::replies] without those `user` removed for themselves.
    fn replies_for(r: &Room, root: i64, user: i64) -> i64 {
        let deleted = |seq: i64| r.messages.iter().any(|d| d.kind == kind::DELETE && d.reference == seq);
        let left = |m: &&Msg| m.kind == kind::MESSAGE && m.reference == root && !deleted(m.seq) && r.has(user, m);
        r.messages.iter().filter(left).count() as i64
    }

    /// A send's event: a reply carries its thread's count and who is in
    /// it, a deletion takes the message's pin (and says so).
    fn publish_sent(&mut self, room: i64, m: &Msg, signer: Value) {
        let r = self.rooms.iter().find(|r| r.id == room).expect("room");
        let members = r.members.clone();
        let mut ev = json!({"t": "message", "room": room, "message": Self::message_json(room, m), "signer": signer});
        if m.kind == kind::MESSAGE && m.reference > 0 {
            ev["replies"] = json!(Self::replies(r, m.reference));
            ev["following"] = json!(members);
        }
        let mut unpinned = false;
        if m.kind == kind::DELETE {
            if let Some(reply) =
                r.messages.iter().find(|x| x.seq == m.reference && x.kind == kind::MESSAGE && x.reference > 0)
            {
                ev["root"] = json!(reply.reference);
                ev["replies"] = json!(Self::replies(r, reply.reference));
            }
            let r = self.room(room).expect("room");
            let before = r.pins.len();
            r.pins.retain(|(s, ..)| *s != m.reference);
            unpinned = r.pins.len() != before;
        }
        self.publish(&members, ev);
        if unpinned {
            self.publish(&members, json!({"t": "pins", "room": room}));
        }
    }

    fn message_json(room: i64, m: &Msg) -> Value {
        json!({"room": room, "seq": m.seq, "sender": m.sender, "kind": m.kind, "ref": m.reference,
               "gen": m.generation, "at": m.at, "body": B64.encode(&m.body)})
    }

    fn signer(&self, id: i64) -> Value {
        let p = self.person(id);
        json!({"user": id, "pgen": 1, "key": B64.encode(&p.public[5 + 1216..]),
               "fingerprint": hearth_crypt::hex(&sha2::Sha256::digest(&p.public))})
    }

    /// Tells everyone in `users` with an open stream.
    fn publish(&mut self, users: &[i64], ev: Value) {
        let text = format!("event: talk\ndata: {ev}\n\n");
        self.streams.retain(|(u, tx)| !users.contains(u) || tx.send(text.clone()).is_ok());
    }

    /// A push token registered (push-register): kept as demo's, or
    /// another person's now and no longer demo's.
    pub(crate) fn register_push(&mut self, kind: &str, token: &str, demos: bool) {
        self.push_tokens.retain(|(_, t)| t != token);
        if demos {
            self.push_tokens.push((kind.into(), token.into()));
        }
    }

    /// The tokens and the call pushes sent to the VoIP ones
    /// (`POST /standin/talk/push`).
    fn push_log(&self) -> Value {
        let tokens: Vec<Value> = self.push_tokens.iter().map(|(k, t)| json!({"kind": k, "token": t})).collect();
        json!({"tokens": tokens, "pushes": self.pushes})
    }

    /// A call push to demo's VoIP tokens, as Hearth's APNs sender writes
    /// it (internal/push call.go): the room, the call, the caller; no key.
    fn push_call(&mut self, room: i64, call: i64, caller: &str, video: bool, state: &str) {
        let tokens: Vec<String> =
            self.push_tokens.iter().filter(|(k, _)| k == "voip").map(|(_, t)| t.clone()).collect();
        for token in tokens {
            let payload = json!({"aps": {}, "account": DEMO, "call": {"room": room, "call": call, "caller": caller, "video": video, "state": state}});
            self.pushes.push(json!({"token": token, "payload": payload.to_string()}));
        }
    }

    /// An event stream opened for `user`: what it is sent.
    pub(crate) fn open_stream(&mut self, user: i64, tx: Sender<String>) {
        let _ = tx.send("event: hello\ndata: {}\n\n".into());
        self.streams.push((user, tx));
    }

    /// Ends every open event stream (the network went: main.rs).
    pub(crate) fn end_streams(&mut self) {
        for (_, tx) in self.streams.drain(..) {
            let _ = tx.send(crate::END_STREAM.into());
        }
    }

    fn room_view(&self, r: &Room, user: i64) -> Value {
        let from = r.cleared(user);
        let lines: Vec<&Msg> = r
            .messages
            .iter()
            .filter(|m| m.seq > from && m.kind == kind::MESSAGE && m.reference == 0 && r.has(user, m))
            .collect();
        let read = r.reads.get(&user).copied().unwrap_or(0);
        let unread = lines.iter().filter(|m| m.seq > read && m.sender != user).count();
        let last = r.messages.iter().rev().find(|m| {
            m.seq > from && (m.kind == kind::MESSAGE || m.kind == kind::NOTICE) && m.reference == 0 && r.has(user, m)
        });
        let peer = (r.kind == "direct").then(|| r.members.iter().copied().find(|m| *m != user)).flatten();
        json!({
            "id": r.id, "kind": r.kind, "name": r.name, "gen": r.generation, "rotate": r.rotate,
            "favourite": r.favourite.contains(&user), "unread": unread, "readSeq": read,
            "lastSeq": r.messages.last().map(|m| m.seq).unwrap_or(0), "lastAt": last.map(|m| m.at.clone()).unwrap_or_else(|| now_text(0)),
            "last": last.map(|m| Self::message_json(r.id, m)), "members": r.members.len(), "msgs": lines.len(),
            "peer": peer.map(|p| { let q = self.person(p); json!({"user": p, "username": q.username, "displayName": q.name,
                "presence": {"user": p, "state": "online"}}) }),
            "peerRead": peer.map(|p| r.reads.get(&p).copied().unwrap_or(0)),
            "picture": r.picture, "open": {}, "call": r.call, "role": if r.owner == user { "owner" } else { "member" },
            "copilot": r.standard, "standard": r.standard, "muted": r.muted.contains(&user),
            "scheduled": self.scheduled.iter().filter(|s| s.user == user && s.room == r.id).count(),
            "scheduledStale": self.scheduled.iter().filter(|s| s.user == user && s.room == r.id && s.stale).count(),
            "threadUnread": 0, "waiting": false, "cleared": from,
            "removed": r.removed.get(&user).map_or(0, BTreeSet::len),
        })
    }

    /// Answers Talk's operations for `user`; None when the path is not
    /// Talk's.
    pub(crate) fn route(
        &mut self,
        m: &Method,
        url: &url::Url,
        user: i64,
        raw: &[u8],
    ) -> Option<(u16, Value, Option<Vec<u8>>)> {
        let path = url.path();
        let q = |k: &str| url.query_pairs().find(|(n, _)| n == k).map(|(_, v)| v.into_owned());
        let body: Value = serde_json::from_slice(raw).unwrap_or(Value::Null);
        let parts: Vec<&str> = path.trim_start_matches("/api/v1/talk/").split('/').collect();
        let ok = |v: Value| Some((200, v, None));
        match (m, parts.as_slice()) {
            (Method::Post, ["unlock"]) if self.no_sealed_copy => {
                Some((404, json!({"status": 404, "code": "not_found", "message": "No sealed copy"}), None))
            }
            (Method::Post, ["unlock-wraps"]) => {
                self.prf_wraps.push(body);
                Some((204, Value::Null, None))
            }
            (Method::Post, ["unlock"]) => {
                let p = self.person(user);
                ok(json!({"unlock": B64.encode(p.unlock), "tag": TAG,
                          "identities": [{"pgen": 1, "public": B64.encode(&p.public), "sealed": B64.encode(&p.sealed)}]}))
            }
            (Method::Get, ["identities"]) => {
                let p = self.person(user);
                ok(json!({"tag": TAG, "wraps": self.prf_wraps,
                          "identities": [{"pgen": 1, "public": B64.encode(&p.public), "sealed": B64.encode(&p.sealed)}]}))
            }
            (Method::Get, ["people", "keys"]) => {
                let ids: Vec<i64> = q("ids").unwrap_or_default().split(',').filter_map(|s| s.parse().ok()).collect();
                let keys: Vec<Value> = ids
                    .iter()
                    .filter(|i| self.people.iter().any(|p| p.id == **i))
                    .map(|i| {
                        let p = self.person(*i);
                        json!({"user": i, "pgen": 1, "public": B64.encode(&p.public),
                               "fingerprint": hearth_crypt::hex(&sha2::Sha256::digest(&p.public))})
                    })
                    .collect();
                ok(json!({"keys": keys}))
            }
            (Method::Get, ["rooms"]) => {
                let after: i64 = q("keysAfter").and_then(|v| v.parse().ok()).unwrap_or(0);
                let mut keys = Vec::new();
                let mut keys_to = 0;
                for r in self.rooms.iter().filter(|r| r.members.contains(&user)) {
                    for (g, rec) in &r.gens {
                        if let Some((w, n)) = rec.wraps.get(&user) {
                            keys_to = keys_to.max(*n);
                            if *n > after {
                                keys.push(json!({"room": r.id, "gen": g, "wrap": B64.encode(w), "creator": rec.creator,
                                    "creatorPgen": 1, "commitment": B64.encode(&rec.commitment), "signature": B64.encode(&rec.signature)}));
                            }
                        }
                    }
                }
                let rooms: Vec<Value> =
                    self.rooms.iter().filter(|r| r.listed(user)).map(|r| self.room_view(r, user)).collect();
                let signers: Vec<Value> = self.people.iter().map(|p| self.signer(p.id)).collect();
                ok(
                    json!({"rooms": rooms, "keys": keys, "keysTo": keys_to, "requests": [], "signers": signers, "calls": true,
                    "me": {"ready": true, "tag": TAG, "sealedCopy": !self.no_sealed_copy, "newKeysSealedCopy": true, "pgen": 1,
                           "switches": {"lastSeen": true, "online": true, "typing": true, "requireTwoFactor": false}}}),
                )
            }
            (Method::Post, ["rooms"]) => {
                let members: Vec<i64> =
                    body["members"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
                let k = if body["kind"] == "direct" { "direct" } else { "group" };
                // Hearth keeps two direct chats a pair, one of each kind
                // (its talk-direct-kinds): a kind asked for opens that
                // kind's chat, made if missing; no kind, the one there is,
                // Standard first.
                if k == "direct" {
                    let pair =
                        |r: &&Room| r.kind == "direct" && r.members.contains(&user) && r.members.contains(&members[0]);
                    let found = match body["standard"].as_bool() {
                        Some(want) => self.rooms.iter().filter(pair).find(|r| r.standard == want),
                        None => self.rooms.iter().filter(pair).max_by_key(|r| r.standard),
                    };
                    if let Some(r) = found {
                        return ok(json!({"id": r.id}));
                    }
                }
                let id = self.next_room;
                self.next_room += 1;
                let mut all = vec![user];
                all.extend(members.iter().copied().filter(|m| *m != user));
                let name = body["name"].as_str().unwrap_or("").to_string();
                // Hearth's StandardByDefault: a group is Standard unless
                // the maker chose; a direct chat Encrypted.
                let standard = body["standard"].as_bool().unwrap_or(k == "group");
                self.rooms.push(Room {
                    id,
                    kind: k,
                    name,
                    members: all.clone(),
                    generation: 0,
                    rotate: false,
                    gens: HashMap::new(),
                    messages: Vec::new(),
                    reads: HashMap::new(),
                    favourite: HashSet::new(),
                    call: None,
                    attachments: HashMap::new(),
                    standard,
                    pins: Vec::new(),
                    muted: HashSet::new(),
                    picture: 0,
                    owner: user,
                    cleared: HashMap::new(),
                    removed: HashMap::new(),
                });
                self.publish(&all, json!({"t": "room", "room": id}));
                ok(json!({"id": id}))
            }
            (Method::Get, ["rooms", room]) => {
                let room: i64 = room.parse().ok()?;
                let r = self.rooms.iter().find(|r| r.id == room)?;
                let members: Vec<Value> = r
                    .members
                    .iter()
                    .map(|u| {
                        let p = self.person(*u);
                        json!({"user": u, "username": p.username, "displayName": p.name, "role": if *u == r.owner { "owner" } else { "member" },
                               "pending": false, "guest": false, "readSeq": r.reads.get(u).copied().unwrap_or(0)})
                    })
                    .collect();
                // No guests: the stand-in invites none (a guest's lines come
                // from /standin/talk/bots, as the server writes them).
                ok(json!({"members": members, "guests": []}))
            }
            (Method::Get, ["rooms", room, "messages"]) => {
                let room: i64 = room.parse().ok()?;
                let before: i64 = q("before").and_then(|v| v.parse().ok()).unwrap_or(i64::MAX);
                let after: i64 = q("after").and_then(|v| v.parse().ok()).unwrap_or(0);
                let limit: usize = q("limit").and_then(|v| v.parse().ok()).unwrap_or(50);
                let r = self.rooms.iter().find(|r| r.id == room)?;
                let after = after.max(r.cleared(user));
                let mut page: Vec<&Msg> =
                    r.messages.iter().filter(|m| m.seq < before && m.seq > after && r.has(user, m)).collect();
                let more = page.len() > limit;
                // Newest first unless reading forward from `after`.
                page = if q("after").is_some() {
                    page.into_iter().take(limit).collect()
                } else {
                    page.into_iter().rev().take(limit).collect()
                };
                // Replies are the thread's (Hearth's pages leave them out);
                // each root carries its thread's count.
                let messages: Vec<Value> = page
                    .iter()
                    .filter(|m| m.kind != kind::MESSAGE || m.reference == 0)
                    .map(|m| {
                        let mut v = Self::message_json(room, m);
                        let replies = Self::replies_for(r, m.seq, user);
                        if m.kind == kind::MESSAGE && replies > 0 {
                            v["thread"] = json!({"replies": replies, "lastAt": m.at, "unread": 0});
                        }
                        v
                    })
                    .collect();
                // Only members sign; the server (0) and guests (below 0) do not.
                let senders: HashSet<i64> = page.iter().map(|m| m.sender).filter(|s| *s > 0).collect();
                let signers: Vec<Value> = senders.iter().map(|s| self.signer(*s)).collect();
                ok(json!({"messages": messages, "more": more, "signers": signers}))
            }
            (Method::Post, ["rooms", room, "messages"]) => self.send(user, room.parse().ok()?, &body),
            (Method::Post, ["rooms", room, "scheduled"]) => self.schedule(user, room.parse().ok()?, None, &body),
            (Method::Put, ["rooms", room, "scheduled", id]) => {
                self.schedule(user, room.parse().ok()?, Some(id.parse().ok()?), &body)
            }
            (Method::Get, ["rooms", room, "scheduled"]) => {
                let room: i64 = room.parse().ok()?;
                let mut mine: Vec<&Sched> =
                    self.scheduled.iter().filter(|s| s.user == user && s.room == room).collect();
                mine.sort_by(|a, b| a.at.cmp(&b.at));
                let list: Vec<Value> = mine.iter().map(|s| Self::sched_json(s)).collect();
                ok(json!({"scheduled": list, "signers": [self.signer(user)]}))
            }
            (Method::Post, ["rooms", room, "scheduled", id, "send"]) => {
                let (room, id): (i64, i64) = (room.parse().ok()?, id.parse().ok()?);
                let i = self.scheduled.iter().position(|s| s.id == id && s.user == user && s.room == room)?;
                if self.scheduled[i].stale {
                    return stale_keys();
                }
                let s = self.scheduled.remove(i);
                self.publish(&[user], json!({"t": "scheduled", "room": room}));
                self.send(user, room, &json!({"body": B64.encode(&s.body)}))
            }
            (Method::Delete, ["rooms", room, "scheduled", id]) => {
                let (room, id): (i64, i64) = (room.parse().ok()?, id.parse().ok()?);
                let before = self.scheduled.len();
                self.scheduled.retain(|s| !(s.id == id && s.user == user && s.room == room));
                if self.scheduled.len() == before {
                    return None;
                }
                self.publish(&[user], json!({"t": "scheduled", "room": room}));
                Some((204, Value::Null, None))
            }
            (Method::Put, ["rooms", room, "mute"]) => {
                let r = self.room(room.parse().ok()?)?;
                if body["on"].as_bool().unwrap_or(false) {
                    r.muted.insert(user);
                } else {
                    r.muted.remove(&user);
                }
                let id = r.id;
                self.publish(&[user], json!({"t": "room", "room": id}));
                Some((204, Value::Null, None))
            }
            (Method::Put, ["rooms", room, "about"]) => {
                let r = self.room(room.parse().ok()?)?;
                r.name = body["name"].as_str().unwrap_or("").to_string();
                let (id, members) = (r.id, r.members.clone());
                self.publish(&members, json!({"t": "room", "room": id}));
                Some((204, Value::Null, None))
            }
            (Method::Post, ["rooms", room, "members"]) => {
                let r = self.room(room.parse().ok()?)?;
                if r.kind != "group" {
                    return Some((
                        403,
                        json!({"status": 403, "code": "talk_not_allowed", "message": "Only a group"}),
                        None,
                    ));
                }
                for j in body["joiners"].as_array().cloned().unwrap_or_default() {
                    let u = j["user"].as_i64().unwrap_or(0);
                    if u > 0 && !r.members.contains(&u) {
                        r.members.push(u);
                    }
                }
                let (id, members) = (r.id, r.members.clone());
                self.publish(&members, json!({"t": "room", "room": id}));
                Some((204, Value::Null, None))
            }
            (Method::Put, ["rooms", room, "picture"]) => {
                let r = self.room(room.parse().ok()?)?;
                r.picture += 1;
                let (id, members) = (r.id, r.members.clone());
                self.publish(&members, json!({"t": "room", "room": id}));
                Some((204, Value::Null, None))
            }
            (Method::Delete, ["rooms", room, "picture"]) => {
                let r = self.room(room.parse().ok()?)?;
                r.picture = 0;
                let (id, members) = (r.id, r.members.clone());
                self.publish(&members, json!({"t": "room", "room": id}));
                Some((204, Value::Null, None))
            }
            // A chat's media: its messages with a file of that kind (the
            // stand-in reads its own unsealed or sealed payloads as Ben).
            (Method::Get, ["rooms", room, "media"]) => {
                let room: i64 = room.parse().ok()?;
                let want = q("kind").unwrap_or_else(|| "media".into());
                let r = self.rooms.iter().find(|r| r.id == room)?;
                let ben = self.person(BEN);
                let page: Vec<&Msg> = r
                    .messages
                    .iter()
                    .rev()
                    .filter(|m| m.kind == kind::MESSAGE)
                    .filter(|m| {
                        let p = plain_parse(&m.body).map(|(.., p)| p).or_else(|| {
                            ben.ring.open(&m.body).ok().and_then(|(_, p)| serde_json::from_slice::<Value>(&p).ok())
                        });
                        // As Hearth files them: a picture (pic, or a file of
                        // an image or video type), a voice message, any
                        // other file.
                        let Some(p) = p else { return false };
                        let mime = p["file"]["mime"].as_str().unwrap_or("");
                        let visual = mime.starts_with("image/") || mime.starts_with("video/");
                        match want.as_str() {
                            "media" => !p["pic"].is_null() || visual,
                            "voice" => !p["voice"].is_null(),
                            _ => !p["file"].is_null() && !visual,
                        }
                    })
                    .collect();
                let senders: HashSet<i64> = page.iter().map(|m| m.sender).filter(|s| *s > 0).collect();
                let signers: Vec<Value> = senders.iter().map(|s| self.signer(*s)).collect();
                let messages: Vec<Value> = page.iter().map(|m| Self::message_json(room, m)).collect();
                ok(json!({"messages": messages, "signers": signers, "more": false}))
            }
            // The Copilot's draft of a reply, streamed as Hearth's turn events.
            (Method::Post, ["rooms", _room, "copilot", "draft"]) => {
                let events = "event: turn\ndata: {\"type\":\"text\",\"text\":\"Sounds good, \"}\n\n\
                              event: turn\ndata: {\"type\":\"text\",\"text\":\"see you then.\"}\n\n\
                              event: turn\ndata: {\"type\":\"done\"}\n\n";
                Some((200, Value::Null, Some(events.as_bytes().to_vec())))
            }
            (Method::Get, ["rooms", room, "pins"]) => {
                let room: i64 = room.parse().ok()?;
                let r = self.rooms.iter().find(|r| r.id == room)?;
                let deleted = |seq: i64| r.messages.iter().any(|m| m.kind == kind::DELETE && m.reference == seq);
                let pins: Vec<(Value, i64)> = r
                    .pins
                    .iter()
                    .rev()
                    .filter(|(seq, ..)| !deleted(*seq))
                    .filter_map(|(seq, by, at)| {
                        let m = r.messages.iter().find(|m| m.seq == *seq && r.has(user, m))?;
                        Some((
                            json!({"seq": seq, "by": by, "at": at, "message": Self::message_json(room, m)}),
                            m.sender,
                        ))
                    })
                    .collect();
                let senders: HashSet<i64> = pins.iter().map(|(_, s)| *s).filter(|s| *s > 0).collect();
                let signers: Vec<Value> = senders.iter().map(|s| self.signer(*s)).collect();
                ok(json!({"pins": pins.into_iter().map(|(v, _)| v).collect::<Vec<_>>(), "signers": signers}))
            }
            (Method::Put, ["rooms", room, "pins", seq]) => {
                let (room, seq): (i64, i64) = (room.parse().ok()?, seq.parse().ok()?);
                let r = self.room(room)?;
                if !r.messages.iter().any(|m| m.seq == seq && m.kind == kind::MESSAGE) {
                    return Some((
                        404,
                        json!({"status": 404, "code": "talk_no_message", "message": "That message is not there"}),
                        None,
                    ));
                }
                if !r.pins.iter().any(|(s, ..)| *s == seq) {
                    r.pins.push((seq, user, real_text(0)));
                }
                let members = r.members.clone();
                self.publish(&members, json!({"t": "pins", "room": room}));
                Some((204, Value::Null, None))
            }
            (Method::Delete, ["rooms", room, "pins", seq]) => {
                let (room, seq): (i64, i64) = (room.parse().ok()?, seq.parse().ok()?);
                let r = self.room(room)?;
                r.pins.retain(|(s, ..)| *s != seq);
                let members = r.members.clone();
                self.publish(&members, json!({"t": "pins", "room": room}));
                Some((204, Value::Null, None))
            }
            (Method::Get, ["rooms", room, "threads", root]) => {
                let (room, root): (i64, i64) = (room.parse().ok()?, root.parse().ok()?);
                let r = self.rooms.iter().find(|r| r.id == room)?;
                let replies: HashSet<i64> = r
                    .messages
                    .iter()
                    .filter(|m| m.kind == kind::MESSAGE && m.reference == root)
                    .map(|m| m.seq)
                    .collect();
                let page: Vec<&Msg> = r
                    .messages
                    .iter()
                    .filter(|m| m.seq == root || replies.contains(&m.seq) || replies.contains(&m.reference))
                    .filter(|m| r.has(user, m))
                    .collect();
                let senders: HashSet<i64> = page.iter().map(|m| m.sender).filter(|s| *s > 0).collect();
                let signers: Vec<Value> = senders.iter().map(|s| self.signer(*s)).collect();
                let messages: Vec<Value> = page.iter().map(|m| Self::message_json(room, m)).collect();
                ok(json!({"messages": messages, "signers": signers, "more": false,
                          "replies": Self::replies(r, root), "unread": 0, "in": true}))
            }
            // Delete for me: the person's own set, told to their devices.
            (Method::Get, ["rooms", room, "removed"]) => {
                let r = self.room(room.parse().ok()?)?;
                ok(json!({"seqs": r.removed.get(&user).cloned().unwrap_or_default()}))
            }
            (Method::Post, ["rooms", room, "removed"]) => {
                let room: i64 = room.parse().ok()?;
                let seqs: Vec<i64> = body["seqs"].as_array()?.iter().filter_map(Value::as_i64).collect();
                if seqs.is_empty() || seqs.len() > 500 {
                    return Some((422, json!({"status": 422, "code": "validation", "message": "1 to 500"}), None));
                }
                let r = self.room(room)?;
                let mut fresh: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
                for m in r
                    .messages
                    .iter()
                    .filter(|m| seqs.contains(&m.seq) && matches!(m.kind, kind::MESSAGE | kind::NOTICE))
                {
                    if r.removed.entry(user).or_default().insert(m.seq) {
                        fresh.entry(m.reference).or_default().push(m.seq);
                    }
                }
                let total = r.removed.get(&user).map_or(0, BTreeSet::len);
                let r = self.rooms.iter().find(|r| r.id == room)?;
                let events: Vec<Value> = fresh
                    .into_iter()
                    .map(|(root, seqs)| {
                        let mut ev = json!({"t": "removed", "room": room, "seqs": seqs, "n": total});
                        if root > 0 {
                            ev["root"] = json!(root);
                            ev["replies"] = json!(Self::replies_for(r, root, user));
                        }
                        ev
                    })
                    .collect();
                for ev in events {
                    self.publish(&[user], ev);
                }
                ok(json!({"removed": total}))
            }
            (Method::Put, ["rooms", _room, "threads", _root, "read"]) => Some((204, Value::Null, None)),
            // Delete chat: for oneself, or a group for everyone by its owner.
            (Method::Delete, ["rooms", room]) => {
                let room: i64 = room.parse().ok()?;
                let r = self.room(room)?;
                if q("for").as_deref() == Some("everyone") {
                    if r.kind != "group" || r.owner != user {
                        return Some((
                            403,
                            json!({"status": 403, "code": "talk_not_allowed", "message": "Only the chat's owner can do that"}),
                            None,
                        ));
                    }
                    let told = r.members.clone();
                    self.rooms.retain(|r| r.id != room);
                    self.scheduled.retain(|s| s.room != room);
                    self.publish(&told, json!({"t": "room", "room": room}));
                } else {
                    let last = r.messages.last().map(|m| m.seq).unwrap_or(0);
                    r.cleared.insert(user, last);
                    r.reads.insert(user, last);
                    self.scheduled.retain(|s| s.room != room || s.user != user);
                    self.publish(&[user], json!({"t": "room", "room": room}));
                }
                Some((204, Value::Null, None))
            }
            (Method::Delete, ["rooms", room, "members", who]) => {
                let (room, who): (i64, i64) = (room.parse().ok()?, who.parse().ok()?);
                let r = self.room(room)?;
                if r.kind != "group" || (who != user && r.owner != user) {
                    return Some((
                        403,
                        json!({"status": 403, "code": "talk_not_allowed", "message": "Only the chat's owner can do that"}),
                        None,
                    ));
                }
                r.members.retain(|m| *m != who);
                // The keys move on: a message kept to send later in the
                // old ones waits to be sealed again; a leaver's goes.
                for s in self.scheduled.iter_mut().filter(|s| s.room == room) {
                    s.stale = true;
                }
                self.scheduled.retain(|s| s.room != room || s.user != who);
                let r = self.room(room)?;
                let mut told = r.members.clone();
                told.push(who);
                self.rooms.retain(|r| r.id != room || !r.members.is_empty());
                if let Some(r) = self.rooms.iter_mut().find(|r| r.id == room) {
                    r.rotate = true;
                }
                // The one who left is no member: their list leaves it out.
                self.publish(&told, json!({"t": "room", "room": room}));
                Some((204, Value::Null, None))
            }
            (Method::Put, ["rooms", room, "read"]) => {
                let room: i64 = room.parse().ok()?;
                let seq = body["seq"].as_i64().unwrap_or(0);
                let r = self.room(room)?;
                let e = r.reads.entry(user).or_insert(0);
                *e = (*e).max(seq);
                let (members, got) = (r.members.clone(), *e);
                self.publish(&members, json!({"t": "read", "room": room, "user": user, "seq": got}));
                ok(json!({"seq": got}))
            }
            (Method::Post, ["rooms", room, "typing"]) => {
                let room: i64 = room.parse().ok()?;
                let others: Vec<i64> = self.room(room)?.members.iter().copied().filter(|m| *m != user).collect();
                self.publish(&others, json!({"t": "typing", "room": room, "user": user}));
                self.typed.push(json!({"room": room, "user": user}));
                Some((204, Value::Null, None))
            }
            (Method::Put, ["rooms", room, "favourite"]) => {
                let r = self.room(room.parse().ok()?)?;
                if body["on"].as_bool().unwrap_or(false) {
                    r.favourite.insert(user);
                } else {
                    r.favourite.remove(&user);
                }
                Some((204, Value::Null, None))
            }
            (Method::Put, ["presence"]) => Some((204, Value::Null, None)),
            (Method::Post, ["rooms", room, "attachments"]) => {
                let id = self.next_attachment;
                self.next_attachment += 1;
                self.room(room.parse().ok()?)?.attachments.insert(id, raw.to_vec());
                ok(json!({"id": id}))
            }
            // A pack's sticker (Hearth keeps a pack's pictures once for
            // everybody): any id answers the same small picture.
            (Method::Get, ["sticker-sets", "stickers", id]) => {
                let _: i64 = id.parse().ok()?;
                Some((200, Value::Null, Some(crate::png::picture(256, 256, [250, 200, 40], [240, 90, 60]))))
            }
            // Its small still for the picker.
            (Method::Get, ["sticker-sets", "stickers", id, "thumb"]) => {
                let _: i64 = id.parse().ok()?;
                Some((200, Value::Null, Some(crate::png::picture(96, 96, [250, 200, 40], [240, 90, 60]))))
            }
            // The person's packs from Telegram: one, ready, of two
            // stickers (the first animated, as Ben's pack sticker).
            (Method::Get, ["sticker-sets"]) => ok(json!({
                "canImport": false,
                "sets": [{"id": 12, "name": "standin_pack", "title": "Stand-in pack", "state": "ready", "total": 2,
                          "stickers": [{"id": 302, "emoji": "\u{1F7E6}", "w": 256, "h": 256, "animated": true},
                                       {"id": 303, "emoji": "\u{2764}\u{FE0F}", "w": 256, "h": 256}]}],
                "hidden": []
            })),
            // The picker's offer: GIFs off (the stand-in has no GIPHY key)
            // and one pack an admin uploaded.
            (Method::Get, ["media"]) => ok(json!({
                "gifs": false, "canGifs": false,
                "packs": [{"id": 5, "name": "Admin pack",
                           "stickers": [{"id": 9, "name": "Wave", "mime": "image/png", "width": 128, "height": 128}]}]
            })),
            // An admin's pack's sticker, sealed into the chat by the sender.
            (Method::Get, ["stickers", id]) => {
                let _: i64 = id.parse().ok()?;
                Some((200, Value::Null, Some(crate::png::picture(128, 128, [60, 160, 240], [250, 250, 250]))))
            }
            (Method::Get, ["rooms", room, "attachments", id]) => {
                let bytes = self.room(room.parse().ok()?)?.attachments.get(&id.parse().ok()?)?.clone();
                Some((200, Value::Null, Some(bytes)))
            }
            (Method::Post, ["rooms", room, "calls"]) => {
                let room: i64 = room.parse().ok()?;
                let seq = body["seq"].as_i64().unwrap_or(0);
                let video = body["video"].as_bool().unwrap_or(false);
                let r = self.rooms.iter().find(|r| r.id == room)?;
                if !r.messages.iter().any(|m| m.seq == seq && m.sender == user && m.kind == kind::NOTICE) {
                    return Some((422, json!({"status": 422, "code": "talk_bad_call", "message": "Not a call"}), None));
                }
                // One call at a time in a room: one going on is handed back
                // to join, as Hearth does.
                let c = match r.call.clone() {
                    Some(live) => live,
                    None => self.new_call(room, user, seq, video),
                };
                ok(json!({"call": c, "url": "wss://livekit.standin", "token": format!("lk-{user}-{}", c["id"])}))
            }
            (Method::Post, ["rooms", room, "calls", call, "join"]) => {
                let room: i64 = room.parse().ok()?;
                let call: i64 = call.parse().ok()?;
                let r = self.room(room)?;
                let c = r.call.as_mut().filter(|c| c["id"] == call)?;
                c["joined"].as_array_mut()?.push(json!(user));
                c["people"].as_array_mut()?.push(json!(user));
                c["answeredAt"] = json!(real_text(0));
                let c = c.clone();
                let members = r.members.clone();
                self.publish(&members, json!({"t": "call", "room": room, "call": c}));
                ok(json!({"call": c, "url": "wss://livekit.standin", "token": format!("lk-{user}-{call}")}))
            }
            (Method::Post, ["rooms", room, "calls", call, "decline"]) => {
                let room: i64 = room.parse().ok()?;
                let call: i64 = call.parse().ok()?;
                let r = self.room(room)?;
                let mut c = r.call.take().filter(|c| c["id"] == call)?;
                c["endedAt"] = json!(real_text(0));
                let members = r.members.clone();
                self.publish(&members, json!({"t": "call", "room": room, "call": c, "declined": user}));
                Some((204, Value::Null, None))
            }
            // Hang up: in a direct chat the call is over for both (unless
            // only the page went, which the apps never say).
            (Method::Post, ["rooms", room, "calls", call, "leave"]) => {
                let room: i64 = room.parse().ok()?;
                let call: i64 = call.parse().ok()?;
                let r = self.room(room)?;
                let c = r.call.as_ref().filter(|c| c["id"] == call)?.clone();
                if r.kind != "direct" {
                    return ok(c);
                }
                let mut c = r.call.take()?;
                c["endedAt"] = json!(real_text(0));
                let members = r.members.clone();
                self.publish(&members, json!({"t": "call", "room": room, "call": c}));
                ok(c)
            }
            // End for everyone: the call's starter, or either person in a
            // direct chat (the stand-in has no owners); anyone else 403.
            (Method::Post, ["rooms", room, "calls", call, "end"]) => {
                let room: i64 = room.parse().ok()?;
                let call: i64 = call.parse().ok()?;
                let r = self.room(room)?;
                let c = r.call.as_ref().filter(|c| c["id"] == call)?;
                if r.kind != "direct" && c["startedBy"] != user {
                    return Some((
                        403,
                        json!({"status": 403, "code": "talk_not_host", "message": "Only the call's host can do that"}),
                        None,
                    ));
                }
                let mut c = r.call.take()?;
                c["endedAt"] = json!(real_text(0));
                let members = r.members.clone();
                self.publish(&members, json!({"t": "call", "room": room, "call": c}));
                ok(c)
            }
            _ => None,
        }
    }

    fn new_call(&mut self, room: i64, by: i64, seq: i64, video: bool) -> Value {
        let id = self.next_call;
        self.next_call += 1;
        let r = self.room(room).expect("room");
        // `people` are in it now, `joined` everyone who was (Hearth's
        // calls.go): a member named here has answered, and stops ringing.
        let c = json!({"id": id, "room": room, "startSeq": seq, "keySeq": 0, "startedBy": by, "video": video,
                       "joined": [by], "people": [by], "startedAt": real_text(0)});
        r.call = Some(c.clone());
        let members = r.members.clone();
        self.publish(&members, json!({"t": "call", "room": room, "call": c, "ring": true}));
        c
    }

    /// talk-send: the header checked, a new generation taken, the message
    /// stored once per client id, everyone told; Ben answers.
    fn send(&mut self, user: i64, room: i64, body: &Value) -> Option<(u16, Value, Option<Vec<u8>>)> {
        let bytes = B64.decode(body["body"].as_str().unwrap_or("")).ok()?;
        if self.room(room)?.standard {
            return self.send_plain(user, room, bytes);
        }
        let bad = |m: &str| Some((422, json!({"status": 422, "code": "talk_bad_message", "message": m}), None));
        let Ok((head, _, _)) = talk::parse_message(&bytes) else { return bad("Not a sealed message") };
        if head.sender != user as u64 || head.room != room as u64 {
            return bad("Not yours");
        }
        if let Some(g) = body.get("generation").filter(|g| g.is_object())
            && !self.take_generation(user, room, g)?
        {
            return stale_keys();
        }
        let r = self.room(room)?;
        if head.generation != r.generation || r.rotate {
            return stale_keys();
        }
        if let Some(m) = r.messages.iter().find(|m| m.sender == user && m.client == head.client) {
            return ok_sent(m, true);
        }
        let m = Msg {
            seq: r.messages.len() as i64 + 1,
            sender: user,
            kind: head.kind,
            reference: head.reference as i64,
            generation: head.generation,
            at: real_text(0),
            body: bytes,
            client: head.client,
        };
        r.messages.push(m.clone());
        let members = r.members.clone();
        let signer = self.signer(user);
        self.publish_sent(room, &m, signer);
        // Ben answers in the chat, never in a thread.
        if m.kind == kind::MESSAGE && m.reference == 0 && members.contains(&BEN) && user != BEN {
            self.ben_answers(room, &m);
        }
        ok_sent(&m, false)
    }

    /// talk-send in a Standard room: an unsealed message of the sender's
    /// own, with none of the fields only the server writes; stored once
    /// per client id, everyone told; Ben answers, and so does the Copilot
    /// when asked.
    fn send_plain(&mut self, user: i64, room: i64, bytes: Vec<u8>) -> Option<(u16, Value, Option<Vec<u8>>)> {
        let bad = |m: &str| Some((422, json!({"status": 422, "code": "talk_bad_message", "message": m}), None));
        let Some((k, r_id, sender, reference, client, payload)) = plain_parse(&bytes) else {
            return bad("Not a Standard room's message");
        };
        if sender != user || r_id != room {
            return bad("Not yours");
        }
        if ["bot", "botName", "from", "guest"].iter().any(|f| payload.get(f).is_some()) {
            return bad("Only Hearth writes that");
        }
        let r = self.room(room)?;
        if let Some(m) = r.messages.iter().find(|m| m.sender == user && m.client == client) {
            return ok_sent(m, true);
        }
        let m = Msg {
            seq: r.messages.len() as i64 + 1,
            sender: user,
            kind: k,
            reference,
            generation: 0,
            at: real_text(0),
            body: bytes,
            client,
        };
        r.messages.push(m.clone());
        let members = r.members.clone();
        let signer = self.signer(user);
        self.publish_sent(room, &m, signer);
        if m.kind == kind::MESSAGE {
            let text = payload["text"].as_str().unwrap_or("").to_string();
            if m.reference == 0 && members.contains(&BEN) && user != BEN {
                self.ben_answers(room, &m);
            }
            if text.to_lowercase().contains("@copilot") {
                self.copilot_answers(room, m.seq);
            }
        }
        ok_sent(&m, false)
    }

    /// The Copilot answers a question in a Standard room as Hearth's
    /// talk.copilot job does: the members see it typing, then its answer
    /// (sender 0, `bot` "copilot", named "Copilot", `for` the question).
    fn copilot_answers(&mut self, room: i64, question: i64) {
        let members = self.room(room).expect("room").members.clone();
        self.publish(&members, json!({"t": "typing", "room": room, "bot": "copilot"}));
        let answer = json!({"v": 1, "text": "The train leaves at 9:40.", "bot": "copilot", "botName": "Copilot", "for": question});
        self.server_says(room, kind::MESSAGE, 0, answer, 2);
    }

    /// Writes a message as the server (sender 0) or a guest (below 0) and
    /// tells everyone; neither has a signing key.
    fn server_says(&mut self, room: i64, k: u8, reference: i64, payload: Value, later: i64) -> Msg {
        self.server_says_as(room, 0, k, reference, payload, later)
    }

    fn server_says_as(&mut self, room: i64, who: i64, k: u8, reference: i64, payload: Value, later: i64) -> Msg {
        let m = self.say_at(room, who, k, reference, payload, real_text(later));
        let members = self.room(room).expect("room").members.clone();
        self.publish(&members, json!({"t": "message", "room": room, "message": Self::message_json(room, &m)}));
        m
    }

    /// A new generation sent with a message: kept, and Ben (and Cara) open
    /// theirs so they can answer. False when it is not the room's next one:
    /// of two made at once Hearth refuses the second.
    fn take_generation(&mut self, user: i64, room: i64, g: &Value) -> Option<bool> {
        let generation = g["gen"].as_u64()? as u32;
        if generation != self.room(room)?.generation + 1 {
            return Some(false);
        }
        let commitment = B64.decode(g["commitment"].as_str()?).ok()?;
        let signature = B64.decode(g["signature"].as_str()?).ok()?;
        let mut wraps = HashMap::new();
        for w in g["wraps"].as_array()? {
            let to = w["user"].as_i64()?;
            let wrap = B64.decode(w["wrap"].as_str()?).ok()?;
            self.key_number += 1;
            wraps.insert(to, (wrap.clone(), self.key_number));
            if to != user {
                let commit: [u8; 32] = commitment.clone().try_into().ok()?;
                let _ = self.person_mut(to).ring.open_generation(
                    &wrap,
                    room as u64,
                    generation,
                    user as u64,
                    1,
                    &commit,
                    &signature,
                );
            }
        }
        let r = self.room(room)?;
        r.generation = generation;
        r.rotate = false;
        r.gens.insert(generation, Gen { creator: user, commitment, signature, wraps });
        Some(true)
    }

    /// Ben reads the message and answers it.
    fn ben_answers(&mut self, room: i64, m: &Msg) {
        let payload = match plain_parse(&m.body) {
            Some((.., p)) => Some(p),
            None => {
                self.person(BEN).ring.open(&m.body).ok().and_then(|(_, p)| serde_json::from_slice::<Value>(&p).ok())
            }
        };
        // What Ben read: the words, else what a sticker or GIF names (so a
        // test sees the payload reached him as the web would send it).
        let text = payload
            .map(|p| {
                if let Some(t) = p["text"].as_str() {
                    t.to_string()
                } else if let Some(id) = p["sticker"]["id"].as_i64() {
                    format!("sticker {id} of pack {}", p["sticker"]["set"])
                } else if p["sticker"] == json!(true) && !p["pic"]["key"].as_str().unwrap_or("").is_empty() {
                    format!("sealed sticker {}", p["pic"]["name"].as_str().unwrap_or(""))
                } else if let Some(id) = p["gif"]["id"].as_str() {
                    format!("GIF {id}")
                } else {
                    String::new()
                }
            })
            .unwrap_or_default();
        let r = self.room(room).expect("room");
        r.reads.insert(BEN, m.seq);
        let members = r.members.clone();
        self.publish(&members, json!({"t": "read", "room": room, "user": BEN, "seq": m.seq}));
        let words = if text.is_empty() { "Got it".to_string() } else { format!("Got it: {text}") };
        let answer = self.say_at(room, BEN, kind::MESSAGE, 0, json!({"v": 1, "text": words}), real_text(1));
        let signer = self.signer(BEN);
        self.publish(
            &members,
            json!({"t": "message", "room": room, "message": Self::message_json(room, &answer), "signer": signer}),
        );
    }

    /// The stand-in's own controls (`/standin/talk/...`).
    pub(crate) fn control(&mut self, path: &str, body: &Value) -> Option<(u16, Value)> {
        match path {
            "/standin/talk/ring" => {
                let room = body["room"].as_i64().unwrap_or(1);
                let key = random::<32>();
                let notice = self.say_at(
                    room,
                    BEN,
                    kind::NOTICE,
                    0,
                    json!({"v": 1, "notice": "call", "video": false, "key": B64.encode(key)}),
                    real_text(0),
                );
                let members = self.room(room)?.members.clone();
                let signer = self.signer(BEN);
                self.publish(&members, json!({"t": "message", "room": room, "message": Self::message_json(room, &notice), "signer": signer}));
                let c = self.new_call(room, BEN, notice.seq, false);
                let id = c["id"].as_i64().unwrap_or(0);
                self.push_call(room, id, "Ben Okafor", false, "ring");
                Some((200, json!({"call": c["id"], "key": B64.encode(key)})))
            }
            "/standin/talk/push" => Some((200, self.push_log())),
            "/standin/talk/typed" => Some((200, json!({"typed": self.typed}))),
            "/standin/talk/sealed-copy" => {
                self.no_sealed_copy = body["kept"] == false;
                Some((204, Value::Null))
            }
            "/standin/talk/bots" => {
                // By id, or by name for a UI test that made the room.
                let room = body["room"].as_i64().unwrap_or_else(|| {
                    self.rooms.iter().rev().find(|r| body["name"] == r.name.as_str()).map(|r| r.id).unwrap_or(0)
                });
                if !self.room(room)?.standard {
                    return Some((
                        422,
                        json!({"status": 422, "code": "talk_not_standard", "message": "Not a Standard room"}),
                    ));
                }
                self.server_says(
                    room,
                    kind::MESSAGE,
                    0,
                    json!({"v": 1, "text": "Build 412 passed", "bot": "webhook", "botName": "CI"}),
                    0,
                );
                self.server_says_as(
                    room,
                    -7,
                    kind::MESSAGE,
                    0,
                    json!({"v": 1, "text": "Hello from the front desk", "from": "Ada", "guest": true}),
                    1,
                );
                let poll = self.server_says(
                    room,
                    kind::MESSAGE,
                    0,
                    json!({"v": 1, "bot": "command", "botName": "Poll", "poll": {"question": "Lunch on Friday?", "options": ["Pizza", "Salad", "Soup"]}}),
                    2,
                );
                // Ben votes for the first option, as Hearth's poll counts
                // votes: reactions with the options' keycaps.
                let vote = self.say_at(
                    room,
                    BEN,
                    kind::REACTION,
                    poll.seq,
                    json!({"v": 1, "emoji": "1\u{FE0F}\u{20E3}", "on": true}),
                    real_text(3),
                );
                let members = self.room(room)?.members.clone();
                let signer = self.signer(BEN);
                self.publish(
                    &members,
                    json!({"t": "message", "room": room, "message": Self::message_json(room, &vote), "signer": signer}),
                );
                self.server_says(room, kind::MESSAGE, 0, json!({"v": 1, "text": "Copilot is not available right now.", "bot": "copilot", "botName": "Copilot", "failed": true}), 4);
                Some((204, Value::Null))
            }
            // Ben sends a sticker of a pack, as Hearth's web writes it
            // (docs/talk-format.md, "A sticker from a pack").
            "/standin/talk/pack-sticker" => {
                let room = body["room"].as_i64().unwrap_or(1);
                let m = self.say_at(
                    room,
                    BEN,
                    kind::MESSAGE,
                    0,
                    json!({"v": 1, "pic": {"id": 0, "key": "", "mime": "image/webp", "w": 256, "h": 256, "name": "\u{1F7E6}"},
                           "sticker": {"id": 302, "set": 12, "animated": true}}),
                    real_text(0),
                );
                let members = self.room(room)?.members.clone();
                let signer = self.signer(BEN);
                self.publish(
                    &members,
                    json!({"t": "message", "room": room, "message": Self::message_json(room, &m), "signer": signer}),
                );
                Some((200, json!({"seq": m.seq})))
            }
            // A Standard chat with what Hearth's web sends: link cards and
            // files of many kinds.
            "/standin/talk/from-web" => Some((200, json!({"room": self.web_chat()}))),
            "/standin/talk/typing" => {
                let room = body["room"].as_i64().unwrap_or(1);
                self.publish(&[DEMO], json!({"t": "typing", "room": room, "user": BEN}));
                Some((204, Value::Null))
            }
            "/standin/talk/big" => {
                if let Some(r) = self.rooms.iter().find(|r| r.name == "Archive") {
                    return Some((200, json!({"room": r.id})));
                }
                let room = self.add_room("group", "Archive", vec![DEMO, BEN], BEN);
                for i in 1..=10_000 {
                    let who = if i % 3 == 0 { DEMO } else { BEN };
                    self.say(room, who, kind::MESSAGE, 0, json!({"v": 1, "text": format!("Message {i}")}));
                }
                Some((200, json!({"room": room})))
            }
            _ => None,
        }
    }
}

impl Talk {
    /// Seals `bytes` as an attachment of the room, as a sender does: its
    /// id and its key, base64.
    fn attach(&mut self, room: i64, bytes: &[u8]) -> (i64, String) {
        const CHUNK_EXP: u8 = 16;
        let key = random::<32>();
        let header = Header::random(CHUNK_EXP).expect("header");
        let mut sealed = header.as_bytes().to_vec();
        let stream = StreamKey::new(&key, header);
        let chunks: Vec<&[u8]> = bytes.chunks(1 << CHUNK_EXP).collect();
        for (i, chunk) in chunks.iter().enumerate() {
            sealed.extend_from_slice(&stream.seal_chunk(i as u64, i + 1 == chunks.len(), chunk));
        }
        let id = self.next_attachment;
        self.next_attachment += 1;
        self.room(room).expect("room").attachments.insert(id, sealed);
        (id, B64.encode(key))
    }

    /// The chat "From the web" (Standard, made once), where Ben's browser
    /// sent links with their cards (the picture a JPEG, a PNG, none, and
    /// one card that cannot be read) and a file of each kind a phone may
    /// not draw, some without a type, as a browser sends what it does not
    /// know. The drawing and the page hold a script and a picture from
    /// elsewhere, which no phone may run or fetch.
    fn web_chat(&mut self) -> i64 {
        const NAME: &str = "From the web";
        if let Some(r) = self.rooms.iter().find(|r| r.name == NAME) {
            return r.id;
        }
        let room = self.add_room("group", NAME, vec![DEMO, BEN], BEN);
        let r = self.room(room).expect("just added");
        r.standard = true;
        // Without keys, as Hearth's Standard rooms: a phone takes a room it
        // holds keys for as Encrypted.
        r.generation = 0;
        r.gens.clear();
        let jpeg: &[u8] = include_bytes!("../testdata/picture.jpg");
        let png = crate::png::picture(400, 210, [240, 180, 80], [90, 60, 140]);
        let say = |t: &mut Talk, payload: Value| {
            t.say_at(room, BEN, kind::MESSAGE, 0, payload, real_text(0));
        };
        for (slug, title, mime, bytes, w, h) in [
            ("hike", "Kinder Scout", "image/jpeg", jpeg, 320, 240),
            ("map", "The map", "image/png", png.as_slice(), 400, 210),
        ] {
            let (id, key) = self.attach(room, bytes);
            let url = format!("https://example.org/{slug}");
            say(
                self,
                json!({"v": 1, "text": format!("See {url}"), "preview": {"url": url, "title": title,
                    "text": "The Peak District's highest point", "site": "Example",
                    "pic": {"id": id, "key": key, "mime": mime, "name": "", "size": bytes.len(), "w": w, "h": h}}}),
            );
        }
        say(
            self,
            json!({"v": 1, "text": "Trains: https://example.org/trains",
                "preview": {"url": "https://example.org/trains", "title": "Trains to Edale", "site": "Example"}}),
        );
        say(
            self,
            json!({"v": 1, "text": "Weather: https://example.org/weather",
                "preview": {"url": "https://example.org/weather", "title": "Weather",
                    "pic": {"id": 1, "key": "", "mime": "image/png", "w": 12.5, "h": 9}}}),
        );
        let svg = concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="120" onload="document.title='ran'">"#,
            r#"<script>fetch('https://example.org/ran')</script><image href="https://example.org/seen.png" width="9" height="9"/>"#,
            r#"<circle cx="100" cy="60" r="40" fill="teal"/></svg>"#
        );
        let html = concat!(
            "<!doctype html><title>Page</title><script>fetch('https://example.org/ran')</script>",
            "<img src=\"https://example.org/seen.png\"><p>Meet at ten.</p>"
        );
        let bmp: &[u8] = include_bytes!("../testdata/picture.bmp");
        for (name, mime, bytes, w, h) in [
            ("drawing.svg", "image/svg+xml", svg.as_bytes(), 200, 120),
            ("page.html", "text/html", html.as_bytes(), 0, 0),
            ("scan", "application/octet-stream", bmp, 0, 0),
            ("picture.bmp", "application/octet-stream", bmp, 0, 0),
            ("IMG_1.HEIC", "application/octet-stream", &include_bytes!("../testdata/picture.heic")[..], 0, 0),
            ("picture.avif", "image/avif", &include_bytes!("../testdata/picture.avif")[..], 320, 240),
            // Named a picture, and no phone can draw it.
            ("broken.png", "image/png", &b"not a picture"[..], 0, 0),
        ] {
            let (id, key) = self.attach(room, bytes);
            let mut file = json!({"id": id, "key": key, "mime": mime, "name": name, "size": bytes.len()});
            if w > 0 {
                file["w"] = json!(w);
                file["h"] = json!(h);
            }
            say(self, json!({"v": 1, "file": file}));
        }
        room
    }

    /// talk-schedule (id None) and talk-schedule-edit: the sealed message
    /// checked as a send's header is (its own, this room, a written
    /// message), a new generation taken with it, kept with its time.
    fn schedule(
        &mut self,
        user: i64,
        room: i64,
        id: Option<i64>,
        body: &Value,
    ) -> Option<(u16, Value, Option<Vec<u8>>)> {
        let bad = |m: &str| Some((422, json!({"status": 422, "code": "talk_bad_message", "message": m}), None));
        let standard = self.room(room)?.standard;
        let sealed = match body["body"].as_str() {
            Some(b) => {
                let bytes = B64.decode(b).ok()?;
                let head = if standard {
                    plain_parse(&bytes).map(|(k, r, s, reference, client, _)| (k, r, s, reference, 0u32, client))
                } else {
                    talk::parse_message(&bytes).ok().map(|(h, _, _)| {
                        (h.kind, h.room as i64, h.sender as i64, h.reference as i64, h.generation, h.client)
                    })
                };
                let Some((k, r, s, reference, g, client)) = head else { return bad("Not a message") };
                if k != kind::MESSAGE || r != room || s != user {
                    return bad("Not yours");
                }
                Some((bytes, reference, g, client))
            }
            None => None,
        };
        if let Some(g) = body.get("generation").filter(|g| g.is_object())
            && !self.take_generation(user, room, g)?
        {
            return stale_keys();
        }
        let at = body["at"].as_str().map(str::to_string);
        let s = match id {
            None => {
                let (bytes, reference, generation, client) = sealed.clone()?;
                // The same message again (its answer was lost): the one kept.
                if let Some(s) = self.scheduled.iter().find(|s| s.user == user && s.room == room && s.client == client)
                {
                    return Some((200, Self::sched_json(s), None));
                }
                let id = self.next_scheduled;
                self.next_scheduled += 1;
                self.scheduled.push(Sched {
                    id,
                    user,
                    room,
                    at: at.unwrap_or_else(|| real_text(0)),
                    body: bytes,
                    client,
                    reference,
                    generation,
                    stale: false,
                });
                self.scheduled.last()?
            }
            Some(id) => {
                let s = self.scheduled.iter_mut().find(|s| s.id == id && s.user == user && s.room == room)?;
                if let Some((bytes, reference, generation, client)) = sealed {
                    (s.body, s.reference, s.generation, s.stale) = (bytes, reference, generation, false);
                    s.client = client;
                }
                if let Some(at) = at {
                    s.at = at;
                }
                &*s
            }
        };
        let v = Self::sched_json(s);
        self.publish(&[user], json!({"t": "scheduled", "room": room}));
        Some((200, v, None))
    }

    fn sched_json(s: &Sched) -> Value {
        json!({"id": s.id, "at": s.at, "stale": s.stale,
               "message": {"room": s.room, "seq": 0, "sender": s.user, "kind": kind::MESSAGE, "ref": s.reference,
                           "gen": s.generation, "at": s.at, "body": B64.encode(&s.body)}})
    }
}

/// Hearth's refusal of a message sealed in a key that is not the room's now.
fn stale_keys() -> Option<(u16, Value, Option<Vec<u8>>)> {
    Some((409, json!({"status": 409, "code": "talk_stale_keys", "message": "The keys moved on"}), None))
}

fn ok_sent(m: &Msg, again: bool) -> Option<(u16, Value, Option<Vec<u8>>)> {
    Some((200, json!({"seq": m.seq, "at": m.at, "again": again}), None))
}
