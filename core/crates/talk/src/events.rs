//! Hearth's live stream (`/events`, type `talk`) into the store, the app
//! told per room (docs/plans/talk-core.md, section 4).
//!
//! A new message carries its sealed bytes and its signer, so nothing is
//! fetched to show it. The stream is a hint: every (re)connection starts
//! with `hello`, after which the list is read again and the outbox
//! flushed, so whatever happened while it was down is caught up.

use crate::calls::CallInvite;
use crate::sync::row_of;
use crate::{Result, Talk};
use hearth_core_api::{Error as ApiError, types};
use hearth_core_store::now_ms;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

/// How long someone shows as typing after their last signal (the web's
/// time too; a writer says it again every three seconds, send.rs).
const TYPING_MS: i64 = 5000;
/// The first wait before a dropped stream is opened again; it doubles up
/// to [`RETRY_MAX`] while it keeps failing (as the web's).
const RETRY: Duration = Duration::from_secs(1);
const RETRY_MAX: Duration = Duration::from_secs(30);

/// The live state kept in memory: who types, the stream, calls' keys.
#[derive(Default)]
pub(crate) struct Live {
    /// When this device last said it is typing (Unix ms), by room.
    pub(crate) typing_sent: HashMap<i64, i64>,
    /// Per room: who types, until when.
    pub(crate) typing: HashMap<i64, Vec<(i64, i64)>>,
    /// The app is in front: the stream runs. Behind, it runs for as long
    /// as this device is in a call ([Talk::listen]).
    pub(crate) front: bool,
    /// The running stream.
    pub(crate) stream: Option<tokio::task::AbortHandle>,
    /// Calls' media keys opened from their notices, by (room, seq): the
    /// key and its place in LiveKit's ring.
    pub(crate) call_keys: HashMap<(i64, i64), ([u8; 32], u32)>,
    /// Rooms with a message that waits for its key: told when it comes.
    pub(crate) keyless: HashSet<i64>,
    /// The calls this device is in: call id -> (room, the call notice's
    /// seq, the key's place now).
    pub(crate) joined: HashMap<i64, (i64, i64, u32)>,
    /// Rooms where this device is starting a call now: Hearth tells the
    /// call's start to every member's live stream, the starter's own
    /// included, possibly before the start's answer is back.
    pub(crate) starting: HashSet<i64>,
    /// How many call events the live stream has told, and per room the
    /// count at its last one: a chat list asked for before a room's last
    /// call event is older than that event, and its word on the call is
    /// not taken over the event's ([Talk::list_stamp], take_list).
    pub(crate) calls_told: u64,
    pub(crate) call_told: HashMap<i64, u64>,
    /// Local time before requesting the last list applied to the store.
    /// A notification posted since can be ahead of that list.
    pub(crate) list_requested_ms: i64,
    /// Rooms whose removed messages Hearth refused, until the stream is
    /// opened again.
    pub(crate) removal_refused: HashSet<i64>,
    /// Member requests currently collecting newer read events.
    pub(crate) member_fetches: HashMap<i64, crate::sync::MemberFetch>,
}

/// A `talk` event's data (Hearth's internal/talk event).
#[derive(Debug, Deserialize)]
pub(crate) struct TalkEvent {
    pub(crate) t: String,
    #[serde(default)]
    pub(crate) room: i64,
    #[serde(default)]
    pub(crate) message: Option<types::TalkMessage>,
    #[serde(default)]
    pub(crate) user: i64,
    #[serde(default)]
    pub(crate) seq: i64,
    /// Written messages in the main chat through this message or read
    /// point. Older servers leave it out on messages.
    #[serde(default)]
    pub(crate) n: Option<i64>,
    #[serde(default)]
    pub(crate) signer: Option<types::TalkSigner>,
    #[serde(default)]
    pub(crate) presence: Option<types::TalkPresenceState>,
    #[serde(default)]
    pub(crate) call: Option<types::TalkCall>,
    #[serde(default)]
    pub(crate) ring: bool,
    #[serde(default)]
    pub(crate) rekey: bool,
    /// With `call`: the person who declined it (their other devices stop
    /// ringing).
    #[serde(default)]
    pub(crate) declined: i64,
    /// With `typing`: the one writing is the server's ("copilot", in a
    /// Standard room) rather than a person; `user` is then 0.
    #[serde(default)]
    pub(crate) bot: Option<String>,
    /// With a reply in a thread: the thread's count; with a reply's
    /// deletion, the count without it (`root` names the thread).
    #[serde(default)]
    pub(crate) replies: i64,
    /// With a reply: who is in its thread (its unread counts for them).
    #[serde(default)]
    pub(crate) following: Vec<i64>,
    /// With a reply's deletion, and `thread_read`: the thread's root.
    #[serde(default)]
    pub(crate) root: i64,
    /// With `removed`: the messages the person just deleted for
    /// themselves, on any device (`n`: how many of the room's in all).
    #[serde(default)]
    pub(crate) seqs: Vec<i64>,
}

/// Whether a call event ends its ring on this person's devices: the call
/// is over, the person is in it (answered elsewhere, or started it), or
/// they declined it on another device.
pub(crate) fn ring_over(c: &types::TalkCall, active: bool, declined: i64, me: i64) -> bool {
    !active || declined == me || c.people.contains(&me)
}

/// The typing line's name for the Copilot answering in a Standard room
/// (Hearth's own name for it, as the answer's `botName`).
const COPILOT: &str = "Copilot";

impl Talk {
    /// Starts the live stream (the app in the foreground); nothing when
    /// it runs already.
    pub fn start(self: &Arc<Self>) {
        self.lock_live().front = true;
        self.listen();
    }

    /// Runs the stream unless it runs. Also as a call is joined: one
    /// answered from the lock screen never brings the app in front, and
    /// the call's next key (someone was taken out of the room) comes by
    /// the stream alone. Without it everyone's sound went dead here.
    pub(crate) fn listen(self: &Arc<Self>) {
        let mut live = self.lock_live();
        if live.stream.as_ref().is_some_and(|h| !h.is_finished()) {
            return;
        }
        let me = self.clone();
        live.stream = Some(self.rt.spawn(async move { me.run_stream().await }).abort_handle());
    }

    /// The app went behind: the live stream stops, or goes on until the
    /// call this device is in is over.
    pub fn stop(&self) {
        self.lock_live().front = false;
        self.hush();
    }

    /// Stops the stream once nothing needs it.
    pub(crate) fn hush(&self) {
        let mut live = self.lock_live();
        if live.front || !live.joined.is_empty() {
            return;
        }
        if let Some(h) = live.stream.take() {
            h.abort();
        }
    }

    async fn run_stream(self: Arc<Self>) {
        let mut wait = RETRY;
        loop {
            match self.api.open_events(&self.api.events_request()).await {
                Ok(mut s) => {
                    while let Ok(ev) = s.next().await {
                        wait = RETRY;
                        match ev.kind.as_str() {
                            "hello" => {
                                self.lock_live().removal_refused.clear();
                                let _ = self.sync_rooms().await;
                                self.observer.stream_resumed();
                                self.current_call_keys().await;
                                self.spawn_flush();
                            }
                            "talk" => {
                                if let Ok(t) = serde_json::from_str::<TalkEvent>(&ev.data) {
                                    let _ = self.take_event(t);
                                }
                            }
                            "session_ended" => {
                                // Hearth ended this session (signed out
                                // elsewhere, revoked, the Hearth app's own
                                // sign-out for a handed-off Talk).
                                self.observer.session_ended(false);
                                return;
                            }
                            _ => {}
                        }
                    }
                }
                // Signed out or wiped: the app's core object signs out;
                // too old: it hears that on its own calls. The stream stops.
                Err(e @ (ApiError::SignedOut | ApiError::Wiped)) => {
                    self.observer.session_ended(e == ApiError::Wiped);
                    return;
                }
                Err(ApiError::UpdateRequired) => return,
                Err(_) => {}
            }
            tokio::time::sleep(wait).await;
            wait = (wait * 2).min(RETRY_MAX);
        }
    }

    /// Who a ringing call is shown as from: the caller in a chat of two,
    /// a group by its own name, as the chat is named in the list.
    fn ring_name(&self, room: i64, caller: i64) -> Result<String> {
        if let Some(r) = self.store.talk_room(room)?
            && r.kind == "group"
            && !r.name.is_empty()
        {
            return Ok(r.name);
        }
        Ok(self.store.talk_people()?.into_iter().find(|p| p.user == caller).map(|p| p.name).unwrap_or_default())
    }

    /// Takes one `talk` event into the store and tells the app.
    pub(crate) fn take_event(self: &Arc<Self>, ev: TalkEvent) -> Result<()> {
        match ev.t.as_str() {
            "message" => {
                let Some(m) = ev.message else { return Ok(()) };
                if let Some(s) = &ev.signer {
                    self.take_signers(std::slice::from_ref(s))?;
                }
                let row = row_of(&m);
                let known = self.store.talk_room(row.room)?.is_some();
                self.store.put_talk_messages(std::slice::from_ref(&row))?;
                if row.kind == hearth_crypt::talk::kind::MESSAGE as i64 && row.reference == 0 {
                    self.store.talk_room_arrived(row.room, row.seq, row.at, row.sender != self.me, ev.n)?;
                }
                if row.kind == hearth_crypt::talk::kind::NOTICE as i64 {
                    // A call's key is taken out as the notice opens.
                    self.open_row(&row);
                }
                if row.kind == hearth_crypt::talk::kind::MESSAGE as i64 && row.reference > 0 && ev.replies > 0 {
                    // A reply: its thread's count, and one more unread for
                    // someone else's reply in a thread the person is in.
                    let theirs = row.sender != self.me && ev.following.contains(&self.me);
                    self.thread_moved(row.room, row.reference, ev.replies, theirs)?;
                }
                if row.kind == hearth_crypt::talk::kind::DELETE as i64 {
                    if ev.root > 0 {
                        self.thread_moved(row.room, ev.root, ev.replies, false)?;
                    }
                    // Hearth takes the pin too and says so; the bar loses
                    // it at once here.
                    self.store.delete_talk_pin(row.room, row.reference)?;
                }
                self.stop_typing(row.room, row.sender);
                // A message in a key not held here: the list brings the key
                // (nothing else says that a room has a new one).
                if !known || (self.waits_for_key(&row) && self.open_row(&row).payload.is_none()) {
                    self.spawn_sync(None);
                }
                self.observer.room_changed(row.room);
                self.observer.rooms_changed();
            }
            "read" => {
                if ev.user == self.me {
                    if self.store.confirm_talk_read(ev.room, ev.seq, self.me, ev.n)? {
                        self.spawn_sync(None);
                    }
                    self.observer.rooms_changed();
                } else {
                    let r = self.store.talk_room(ev.room)?.unwrap_or_default();
                    if r.peer == ev.user {
                        self.store.set_talk_peer_read(ev.room, ev.seq)?;
                    }
                    self.member_read(ev.room, ev.user, ev.seq)?;
                    self.observer.room_changed(ev.room);
                }
            }
            // The Copilot answering is told as user 0 (no one's id), so it
            // stops typing when its answer (sender 0) arrives, as people
            // do; another 0 has no name to show and is left out.
            "typing" if ev.user != self.me && (ev.user != 0 || ev.bot.as_deref() == Some("copilot")) => {
                let until = now_ms() + TYPING_MS;
                {
                    let mut live = self.lock_live();
                    let list = live.typing.entry(ev.room).or_default();
                    list.retain(|(u, _)| *u != ev.user);
                    list.push((ev.user, until));
                }
                self.tell_typing(ev.room);
                let me = self.clone();
                let room = ev.room;
                let met = ev.user == 0 || self.store.talk_people()?.iter().any(|p| p.user == ev.user);
                self.rt.spawn(async move {
                    // Someone this device has not met: a group's members are
                    // read as it is opened, and until then nothing showed in
                    // the list, having no name to show.
                    if !met && me.sync_members(room).await.is_ok() {
                        me.tell_typing(room);
                    }
                });
                // Told again when it runs out, so the line goes away.
                let me = self.clone();
                self.rt.spawn(async move {
                    tokio::time::sleep(Duration::from_millis(TYPING_MS as u64 + 50)).await;
                    me.tell_typing(room);
                });
            }
            "presence" => {
                if let Some(p) = ev.presence {
                    self.store.set_talk_online(p.user, p.state == "online")?;
                    self.observer.rooms_changed();
                }
            }
            "call" => {
                let Some(c) = ev.call else { return Ok(()) };
                let active = c.ended_at.is_none();
                let json = serde_json::to_string(&c).ok().filter(|_| active);
                {
                    // Stamped before the write: a list asked for from now
                    // on is at least as new as this event.
                    let mut live = self.lock_live();
                    live.calls_told += 1;
                    let n = live.calls_told;
                    live.call_told.insert(c.room, n);
                }
                self.store.set_talk_call(c.room, json.as_deref())?;
                if ev.ring && active && !self.started_here(&c) {
                    let caller_name = self.ring_name(c.room, c.started_by)?;
                    self.observer.call_incoming(CallInvite {
                        call_id: c.id,
                        room_id: c.room,
                        caller_id: c.started_by,
                        caller_name,
                        video: c.video,
                    });
                }
                if !active {
                    self.out_of_call(c.id);
                } else if ev.rekey && self.lock_live().joined.contains_key(&c.id) {
                    self.spawn_rekey(c.room, c.id);
                }
                self.observer.call_changed(c.room, c.id, active);
                // The ring stops on every device of the person once the
                // call is over, they are in it (answered on another
                // device) or they said no on another: the live stream's
                // word, beside the push's, so a lost push never leaves a
                // phone ringing.
                if ring_over(&c, active, ev.declined, self.me) {
                    self.observer.ring_stopped(c.room, c.id);
                }
                self.observer.rooms_changed();
            }
            // A message to send later kept, changed, sent or gone stale:
            // the counts again (and a stale one sealed again).
            "room" | "keys" => self.spawn_sync(Some(ev.room)),
            "scheduled" => self.spawn_sync(None),
            // The chat's pins changed (pinned, unpinned, a pinned message
            // deleted): the list again.
            "pins" => {
                let me = self.clone();
                let room = ev.room;
                self.rt.spawn(async move {
                    let _ = me.sync_pins(room).await;
                });
            }
            // Deleted for me, on any of the person's devices, this one's
            // own come back. The list has the exact unread count and the
            // room's last message.
            "removed" => {
                self.store.remove_talk_messages(ev.room, &ev.seqs, self.me, true)?;
                self.store.talk_removed_sent(ev.room, &ev.seqs, ev.n.unwrap_or(0))?;
                if ev.root > 0 {
                    self.thread_moved(ev.room, ev.root, ev.replies, false)?;
                    self.spawn_thread_count(ev.room, ev.root);
                }
                self.observer.room_changed(ev.room);
                self.observer.rooms_changed();
                self.spawn_sync(None);
            }
            // The person read a thread on another device.
            "thread_read" if ev.root > 0 => {
                if let Some(t) = self.store.talk_threads(ev.room)?.into_iter().find(|t| t.root == ev.root) {
                    self.store.put_talk_threads(ev.room, &[hearth_core_store::TalkThreadRow { unread: 0, ..t }])?;
                    self.observer.room_changed(ev.room);
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// The call is this person's own or this device's: it never rings
    /// here. Started by me (on any device), or by this device (being
    /// started in its room, or already joined), whatever the event says
    /// of its starter.
    fn started_here(&self, c: &types::TalkCall) -> bool {
        let live = self.lock_live();
        c.started_by == self.me || live.starting.contains(&c.room) || live.joined.contains_key(&c.id)
    }

    /// Reads the list again in the background. A membership change also
    /// invalidates an in-flight member list and refreshes the affected group's
    /// ticks if its members have already been loaded.
    fn spawn_sync(self: &Arc<Self>, changed: Option<i64>) {
        let fetching = changed.is_some_and(|id| self.lock_live().member_fetches.remove(&id).is_some());
        let me = self.clone();
        self.rt.spawn(async move {
            let _ = me.sync_rooms().await;
            if let Some(id) = changed
                && let Ok(Some(row)) = me.store.talk_room(id)
                && (fetching || row.kind == "group" && me.store.talk_members(id).is_ok_and(|m| !m.is_empty()))
                && me.sync_members(id).await.is_ok()
            {
                me.observer.room_changed(id);
            }
        });
    }

    fn stop_typing(&self, room: i64, user: i64) {
        let had = {
            let mut live = self.lock_live();
            live.typing.get_mut(&room).is_some_and(|l| {
                let before = l.len();
                l.retain(|(u, _)| *u != user);
                l.len() != before
            })
        };
        if had {
            self.tell_typing(room);
        }
    }

    fn tell_typing(&self, room: i64) {
        let names = self.typing_names(room);
        self.observer.typing(room, names);
        self.observer.rooms_changed();
    }

    /// Who types in a room now, by name.
    pub(crate) fn typing_names(&self, room: i64) -> Vec<String> {
        let now = now_ms();
        let users: Vec<i64> = {
            let mut live = self.lock_live();
            let Some(list) = live.typing.get_mut(&room) else { return Vec::new() };
            list.retain(|(_, until)| *until > now);
            list.iter().map(|(u, _)| *u).collect()
        };
        if users.is_empty() {
            return Vec::new();
        }
        let people = self.store.talk_people().unwrap_or_default();
        users
            .iter()
            .filter_map(|u| match u {
                0 => Some(COPILOT.to_string()),
                _ => people.iter().find(|p| p.user == *u).map(|p| p.name.clone()),
            })
            .collect()
    }
}
