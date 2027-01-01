//! Sending (docs/plans/talk-core.md, section 4): optimistic, in order,
//! and safe offline.
//!
//! A send is written to the outbox (its payload sealed under the device
//! key) and shown at once: the app is told before anything touches the
//! network. The outbox is then flushed in the order written, one flush at
//! a time: each message is sealed in the room's current key generation
//! (made first when the room has none, or someone left) or, in a Standard
//! room, written unsealed with generation 0 (plain.rs; no keys, nothing
//! to rotate), posted, and moved to the room's messages with Hearth's seq
//! in one transaction. A
//! network failure leaves it waiting: it is tried again after a moment,
//! then less and less often, and at the stream's hello and the next open;
//! a refusal marks it failed; `talk_stale_keys` (the generation moved on
//! meanwhile) takes the list again and tries once more.

use crate::payload::{Body, FileRef, Forwarded, Gif, PackSticker, Payload, Reply, StickerMark, Voice, Xkcd};
use crate::view::Message;
use crate::{Error, Result, Talk, b64, hex, unb64};
use hearth_core_api::{Error as ApiError, types};
use hearth_core_store::{TalkMessageRow, TalkOutboxRow, now_ms};
use hearth_crypt::talk::{Keyring, kind};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;
use zeroize::Zeroizing;

/// How long the typing signal lasts on Hearth's side before it is sent
/// again (as the web's).
const TYPING_EVERY_MS: i64 = 3000;
/// How soon it is tried again when it did not get through.
const TYPING_AGAIN_MS: i64 = 1000;

/// A message sealed for a room (seal_for): its bytes, the next key
/// generation when it was made for it (Hearth keeps it with the message),
/// and what after_generation needs.
pub(crate) struct Sealed {
    pub body: Vec<u8>,
    pub generation: Option<types::TalkNewGeneration>,
    pub g: i64,
    /// The key of the generation made for it.
    made: Option<Zeroizing<[u8; 32]>>,
    joinable: bool,
}

/// How often a message is sealed and posted when the room's keys move on
/// each time.
const SEALS: usize = 3;

/// The first wait before a send that did not reach Hearth is tried again;
/// it doubles up to [`RESEND_MAX`].
const RESEND: Duration = if cfg!(test) { Duration::from_millis(20) } else { Duration::from_secs(2) };
const RESEND_MAX: Duration = Duration::from_secs(60);

/// The most messages one call removes (Hearth takes no more).
const REMOVE_AT_ONCE: usize = 500;

/// What posting one send came to.
enum Posted {
    /// Numbered by Hearth.
    Done,
    /// Hearth is not reachable or has no time for it: stop, try again.
    Later,
    /// Hearth failed at this one: its chat waits, the others go on.
    Held,
    /// The session is over: stop.
    Over,
    /// Refused; marked failed.
    Refused,
}

impl Talk {
    /// Sends words, maybe quoting a message (by its key).
    pub fn send_text(self: &Arc<Self>, room: i64, text: &str, reply_to: Option<&str>) -> Result<Message> {
        let payload = Payload {
            v: Some(1),
            text: Some(text.to_string()),
            reply: self.quote(room, reply_to)?,
            ..Default::default()
        };
        self.enqueue(room, kind::MESSAGE, 0, &payload, None)
    }

    /// The quote a reply carries: the message's seq, its sender's name and
    /// the start of its words (140 characters, as the web).
    pub(crate) fn quote(&self, room: i64, key: Option<&str>) -> Result<Option<Reply>> {
        let Some(key) = key else { return Ok(None) };
        let m = self.message(room, key)?.ok_or(Error::Missing("the quoted message"))?;
        Ok(Some(Reply { seq: m.seq, from: m.sender_name, text: m.body.line().chars().take(140).collect() }))
    }

    /// Writes a send to the outbox, tells the app, and starts the flush.
    /// `file`: a sealed staging file to upload first (its id then goes
    /// into the payload's media).
    pub(crate) fn enqueue(
        self: &Arc<Self>,
        room: i64,
        kind: u8,
        reference: i64,
        payload: &Payload,
        file: Option<String>,
    ) -> Result<Message> {
        // A Standard room needs no Talk keys: its messages go unsealed.
        let standard = self.store.talk_room(room)?.is_some_and(|r| r.standard);
        if !standard && self.key_state() != crate::KeyState::Ready {
            return Err(Error::Locked);
        }
        let client = hex(&rand::random::<[u8; 16]>());
        let row = TalkOutboxRow {
            client: client.clone(),
            room,
            kind: kind as i64,
            reference,
            at: now_ms(),
            draft: self.seal_local(&serde_json::to_vec(payload).unwrap_or_default()),
            file,
            media: Body::section(payload).to_string(),
            failed: None,
        };
        self.store.put_talk_outbox(&row)?;
        if row.kind == kind::MESSAGE as i64 {
            self.lock_live().typing_sent.remove(&room);
        }
        // The message as it waits, read before the flush starts: read after,
        // a quick Hearth had numbered it already and the send came back as
        // Sent, never shown as Sending (the test machine's core lane, 2026-12-11).
        let waiting = self.message(room, &client)?.ok_or(Error::Missing("the message"))?;
        self.observer.room_changed(room);
        self.observer.rooms_changed();
        self.spawn_flush();
        Ok(waiting)
    }

    /// Flushes the outbox on the core's runtime, again and again while
    /// something waits: a send that met one lost request stayed on the
    /// clock mark until the live stream dropped and came back, or the next
    /// message was written.
    pub(crate) fn spawn_flush(self: &Arc<Self>) {
        let me = self.clone();
        self.rt.spawn(async move {
            let mut wait = RESEND;
            // One waits at a time; the others leave it to that one.
            while me.flush().await && !me.api.is_over() && !me.resending.swap(true, Ordering::Relaxed) {
                tokio::time::sleep(wait).await;
                me.resending.store(false, Ordering::Relaxed);
                wait = (wait * 2).min(RESEND_MAX);
            }
        });
    }

    /// Posts what waits in the outbox, in the order written; stops at the
    /// first send Hearth could not be reached for. True when that one
    /// waits to be tried again.
    pub async fn flush(&self) -> bool {
        let _one = self.flushing.lock().await;
        // Each goes whatever became of the other: a server that fails at
        // one still gets the other.
        let sends = self.flush_sends().await;
        let removals = self.flush_removed().await;
        sends || removals
    }

    /// Tells Hearth of the messages deleted for me, several in one call.
    /// True when some wait to be tried again. Those a server refuses (an
    /// older one has no such call) stay hidden on this device, and are
    /// tried again once the stream is back.
    async fn flush_removed(&self) -> bool {
        let Ok(waiting) = self.store.talk_removed_waiting() else { return false };
        for (room, seqs) in waiting {
            if self.lock_live().removal_refused.contains(&room) {
                continue;
            }
            for some in seqs.chunks(REMOVE_AT_ONCE) {
                let body = types::TalkRemoveInputBody { seqs: some.to_vec() };
                match self.api.talk_remove_messages(room, &body).await {
                    Ok(got) => {
                        let _ = self.store.talk_removed_sent(room, some, got.removed);
                    }
                    Err(e @ (ApiError::SignedOut | ApiError::Wiped)) => {
                        self.observer.session_ended(e == ApiError::Wiped);
                        return false;
                    }
                    Err(ApiError::Api { status, .. })
                        if (400..500).contains(&status) && !matches!(status, 408 | 425 | 429) =>
                    {
                        self.lock_live().removal_refused.insert(room);
                        break;
                    }
                    Err(_) => return true,
                }
            }
        }
        false
    }

    /// The outbox's part of [Self::flush].
    async fn flush_sends(&self) -> bool {
        let Ok(waiting) = self.store.talk_outbox(None) else { return false };
        // The chats that wait (in each, the order written is kept).
        let mut held = std::collections::HashSet::new();
        for row in waiting.into_iter().filter(|o| o.failed.is_none()) {
            if held.contains(&row.room) {
                continue;
            }
            match self.post(&row).await {
                Posted::Done | Posted::Refused => {}
                Posted::Held => {
                    held.insert(row.room);
                }
                Posted::Later => return true,
                Posted::Over => return false,
            }
        }
        !held.is_empty()
    }

    /// Posts one send.
    async fn post(&self, row: &TalkOutboxRow) -> Posted {
        match self.try_post(row).await {
            Ok(()) => Posted::Done,
            // Asked to wait (too many at once, a request that took too
            // long) is no refusal.
            Err(Error::Api(ApiError::Api { status: 408 | 425 | 429, .. })) => Posted::Later,
            Err(Error::Api(ApiError::Api { status, message, .. })) if (400..500).contains(&status) => {
                let _ = self.store.set_talk_outbox_failed(&row.client, Some(&message));
                self.observer.room_changed(row.room);
                Posted::Refused
            }
            Err(Error::Api(e @ (ApiError::SignedOut | ApiError::Wiped))) => {
                self.observer.session_ended(e == ApiError::Wiped);
                Posted::Over
            }
            Err(Error::Api(ApiError::Api { .. })) => Posted::Held,
            Err(Error::Crypto | Error::Missing(_)) => {
                let _ = self.store.set_talk_outbox_failed(&row.client, Some("Not sent"));
                self.observer.room_changed(row.room);
                Posted::Refused
            }
            Err(_) => Posted::Later,
        }
    }

    async fn try_post(&self, row: &TalkOutboxRow) -> Result<()> {
        // Deleted by the person while the ones before it went.
        if self.store.talk_outbox_one(&row.client)?.is_none() {
            return Ok(());
        }
        let mut payload: Payload = serde_json::from_slice(&self.open_local(&row.draft)?).map_err(|_| Error::Crypto)?;
        if let Some(file) = &row.file {
            // The file goes first; its id is written into the draft, so a
            // stop after the upload never uploads it twice.
            let id = self.upload(row.room, std::path::Path::new(file)).await?;
            // Deleted while its file was on its way: not put back.
            if self.store.talk_outbox_one(&row.client)?.is_none() {
                return Ok(());
            }
            crate::media::set_id(&mut payload, id);
            let mut done = row.clone();
            done.draft = self.seal_local(&serde_json::to_vec(&payload).unwrap_or_default());
            done.file = None;
            self.store.put_talk_outbox(&done)?;
            let _ = std::fs::remove_file(file);
        }
        let client: [u8; 16] = crate::media::unhex16(&row.client)?;
        let (seq, at, body, g) =
            self.seal_and_send(row.room, row.kind as u8, row.reference, client, &payload, &row.media).await?;
        self.store.put_talk_messages(&[TalkMessageRow {
            room: row.room,
            seq,
            sender: self.me,
            kind: row.kind,
            reference: row.reference,
            generation: g,
            at,
            client: row.client.clone(),
            body,
            hidden: false,
        }])?;
        if row.kind == kind::MESSAGE as i64 && row.reference == 0 {
            self.store.talk_room_arrived(row.room, seq, at, false, None)?;
        }
        self.observer.room_changed(row.room);
        self.observer.rooms_changed();
        Ok(())
    }

    /// Seals a payload in the room's current generation (making the next
    /// one first when due), or in a Standard room writes it unsealed, and
    /// posts it: Hearth's seq and time, the bytes sent and the generation
    /// used (0 in a Standard room).
    pub(crate) async fn seal_and_send(
        &self,
        room: i64,
        kind: u8,
        reference: i64,
        client: [u8; 16],
        payload: &Payload,
        media: &str,
    ) -> Result<(i64, i64, Vec<u8>, i64)> {
        let (sent, s) = self
            .post_sealed(room, kind, reference, client, payload, |body, generation| async move {
                let media = (!media.is_empty()).then(|| media.to_string());
                // `files` is for a chat whose messages expire, which this
                // core does not make yet.
                let body = types::TalkSendInputBody { body, generation, media, files: None };
                let sent = self.api.talk_send(room, &body).await?;
                let taken = !sent.again;
                Ok((sent, taken))
            })
            .await?;
        if !sent.again {
            return Ok((sent.seq, crate::ms(&sent.at), s.body, s.g));
        }
        // Hearth had it already (its first answer was lost): what it holds
        // is what was sealed then, maybe in another key than now.
        self.refresh_keys().await?;
        let page = self.api.talk_messages(room, None, Some(sent.seq - 1), Some(1)).await?;
        self.take_page(room, page)?;
        let m = self.store.talk_message(room, sent.seq)?.ok_or(Error::Missing("the message"))?;
        Ok((sent.seq, m.at, m.body, m.generation))
    }

    /// Seals a payload for a room and posts it, one at a time in the room:
    /// a new chat's first message and a call started beside it each made
    /// the first generation, and the one Hearth refused stayed here as the
    /// room's key. When the room's keys moved on (`talk_stale_keys`:
    /// someone came or left, another device made the generation) the list
    /// is read again and it is sealed anew, never sent in the old key.
    /// `post` says also whether Hearth took it as sealed now.
    pub(crate) async fn post_sealed<T, F, P>(
        &self,
        room: i64,
        kind: u8,
        reference: i64,
        client: [u8; 16],
        payload: &Payload,
        post: F,
    ) -> Result<(T, Sealed)>
    where
        F: Fn(String, Option<types::TalkNewGeneration>) -> P,
        P: Future<Output = std::result::Result<(T, bool), ApiError>>,
    {
        let turn = self.turn(room);
        let mut left = SEALS;
        loop {
            left -= 1;
            let one = turn.lock().await;
            let mut s = self.seal_for(room, kind, reference, client, payload).await?;
            let answer = post(b64(&s.body), s.generation.take()).await;
            if let Ok((_, true)) = &answer {
                self.after_generation(room, &s).await?;
            }
            self.lock_making().remove(&room);
            drop(one);
            match answer {
                Ok((t, _)) => return Ok((t, s)),
                Err(ApiError::Api { code, .. }) if code == "talk_stale_keys" && left > 0 => self.refresh_keys().await?,
                Err(e) => return Err(e.into()),
            }
        }
    }

    /// The list again, for its keys. One that cannot be read is no refusal
    /// of the message that needed it: that one waits, as when offline. The
    /// list alone: another chat's message to send later that cannot be
    /// sealed again (its key is not here) is no reason to hold this one up.
    async fn refresh_keys(&self) -> Result<()> {
        self.read_rooms().await.map_err(|e| match e {
            Error::Api(ApiError::SignedOut | ApiError::Wiped) => e,
            _ => Error::Api(ApiError::Offline),
        })
    }

    /// The room's turn to seal and post.
    pub(crate) fn turn(&self, room: i64) -> Arc<tokio::sync::Mutex<()>> {
        self.turns.lock().unwrap_or_else(|e| e.into_inner()).entry(room).or_default().clone()
    }

    /// Seals a payload for a room now: in its current generation, or the
    /// next one (made here, handed to Hearth with the message) when the
    /// room has none or someone left; in a Standard room unsealed. Shared
    /// by a send and a message to send later (scheduled.rs).
    pub(crate) async fn seal_for(
        &self,
        room: i64,
        kind: u8,
        reference: i64,
        client: [u8; 16],
        payload: &Payload,
    ) -> Result<Sealed> {
        let r = self.store.talk_room(room)?.ok_or(Error::Missing("the chat"))?;
        let json = serde_json::to_vec(payload).map_err(|_| Error::Crypto)?;
        if r.standard {
            let body = crate::plain::build(kind, room, self.me, reference, client, &json)?;
            return Ok(Sealed { body, generation: None, g: 0, made: None, joinable: false });
        }
        let seal = |ring: &Keyring, g: i64| ring.seal(kind, room as u64, g as u32, reference as u64, client, &json);
        if r.generation >= 1 && !r.rotate {
            let g = r.generation;
            let body = self.with_ring(|ring| Ok(seal(ring, g)?))?;
            return Ok(Sealed { body, generation: None, g, made: None, joinable: r.joinable });
        }
        let g = r.generation + 1;
        let (ring, generation) = self.make_generation(room, g).await?;
        let body = seal(&ring, g)?;
        let made = Some(ring.export_room_key(room as u64, g as u32)?);
        // Hearth tells this device's own stream of the message too, maybe
        // before it answers: it opens with this ring until then.
        self.lock_making().insert(room, ring);
        Ok(Sealed { body, generation: Some(generation), g, made, joinable: r.joinable })
    }

    /// Once Hearth took a message sealed in a generation this device just
    /// made: its key is the room's from now, and an open conversation keeps a
    /// sealed copy of it for people who join by themselves (as the web's
    /// putCopies).
    pub(crate) async fn after_generation(&self, room: i64, s: &Sealed) -> Result<()> {
        let Some(key) = &s.made else { return Ok(()) };
        self.with_ring(|ring| {
            ring.add_room_key(room as u64, s.g as u32, key.clone());
            Ok(())
        })?;
        self.keep_room_key(room, s.g, key)?;
        self.store.set_talk_gen(room, s.g)?;
        if s.joinable {
            let _ = self
                .api
                .talk_copies(
                    room,
                    &types::TalkCopiesInputBody { keys: vec![types::TalkGenKey { r#gen: s.g, key: b64(&**key) }] },
                )
                .await;
        }
        Ok(())
    }

    /// A room's next key generation, wrapped for every member with keys
    /// (as the web's makeGeneration), in a ring of its own: Hearth may
    /// refuse it, and the ring in use must then hold what it held.
    async fn make_generation(&self, room: i64, g: i64) -> Result<(Keyring, types::TalkNewGeneration)> {
        let details = self.api.talk_room(room).await?;
        let ids: Vec<String> = details.members.iter().filter(|m| !m.pending).map(|m| m.user.to_string()).collect();
        let keys = self.api.talk_people_keys(Some(&ids.join(","))).await?;
        let mut ring = self.identity_ring()?;
        let made = ring.new_generation(room as u64, g as u32)?;
        let wraps = keys
            .keys
            .iter()
            .map(|k| {
                let w = ring.wrap_for(&unb64(&k.public)?, room as u64, g as u32)?;
                Ok(types::TalkUserWrap { user: k.user, wrap: b64(&w) })
            })
            .collect::<Result<Vec<_>>>()?;
        let generation = types::TalkNewGeneration {
            commitment: b64(&made.commitment),
            r#gen: g,
            signature: b64(&made.signature),
            wraps,
        };
        Ok((ring, generation))
    }

    /// Changes one's own message's words (kind 2).
    pub fn edit(self: &Arc<Self>, room: i64, key: &str, text: &str) -> Result<()> {
        let seq = self.numbered(room, key)?;
        let p = Payload { v: Some(1), text: Some(text.to_string()), ..Default::default() };
        self.enqueue(room, kind::EDIT, seq, &p, None).map(|_| ())
    }

    /// Gives the person's emoji on a message, or takes it back when given
    /// (kind 4).
    pub fn react(self: &Arc<Self>, room: i64, key: &str, emoji: &str) -> Result<()> {
        let seq = self.numbered(room, key)?;
        let mine = self.message(room, key)?.is_some_and(|m| m.reactions.iter().any(|r| r.emoji == emoji && r.mine));
        let p = Payload { v: Some(1), emoji: Some(emoji.to_string()), on: Some(!mine), ..Default::default() };
        self.enqueue(room, kind::REACTION, seq, &p, None).map(|_| ())
    }

    /// Deletes a message, which leaves the chat at once and without a
    /// mark: for everyone (one's own, kind 3), or for me
    /// (anyone's, on all the person's devices; told to Hearth as soon as
    /// it can be reached). A send not numbered yet is dropped.
    pub fn delete(self: &Arc<Self>, room: i64, key: &str, for_everyone: bool) -> Result<()> {
        if self.store.talk_outbox_one(key)?.is_some() {
            return self.discard(room, key);
        }
        // One from the pins or a media list may be older than the pages held.
        let seq = self.message(room, key)?.ok_or(Error::Missing("the message"))?.seq;
        if for_everyone {
            let p = Payload { v: Some(1), ..Default::default() };
            self.enqueue(room, kind::DELETE, seq, &p, None).map(|_| ())
        } else {
            self.store.remove_talk_messages(room, &[seq], self.me, false)?;
            self.observer.room_changed(room);
            self.observer.rooms_changed();
            self.spawn_flush();
            Ok(())
        }
    }

    /// Tries a failed send again.
    pub fn retry(self: &Arc<Self>, room: i64, key: &str) -> Result<()> {
        self.store.set_talk_outbox_failed(key, None)?;
        self.observer.room_changed(room);
        self.spawn_flush();
        Ok(())
    }

    /// Drops a send that has not gone (failed or waiting).
    pub fn discard(&self, room: i64, key: &str) -> Result<()> {
        if let Some(o) = self.store.talk_outbox_one(key)?
            && let Some(f) = o.file
        {
            let _ = std::fs::remove_file(f);
        }
        self.store.delete_talk_outbox(key)?;
        self.observer.room_changed(room);
        self.observer.rooms_changed();
        Ok(())
    }

    /// The seq of a numbered message by its key.
    fn numbered(&self, room: i64, key: &str) -> Result<i64> {
        Ok(self.store.talk_message_by_client(room, key)?.ok_or(Error::Missing("the message"))?.seq)
    }

    /// The last bubble actually shown in a foreground chat. A newer
    /// arrival between drawing and sending must not be acknowledged.
    pub async fn read_visible(&self, room: i64, seq: i64) -> Result<()> {
        let Some(r) = self.store.talk_room(room)? else { return Ok(()) };
        // A legacy room can have a current read position but a stale
        // count. A receipt at the very end lets Hearth repair both.
        let repair = seq == r.read_seq && seq == r.last_seq && r.unread > 0;
        if seq <= 0 || (seq <= r.read_seq && !repair) {
            return Ok(());
        }
        let got = self.api.talk_read(room, &types::TalkReadInputBody { seq }).await?;
        let refresh = self.store.confirm_talk_read(room, got.seq, self.me, None)?;
        self.observer.rooms_changed();
        if refresh {
            let _ = self.sync_rooms().await;
        }
        Ok(())
    }

    /// Explicit whole-room action. As with visible reads, only persist
    /// a confirmed cursor so a failed request can be retried.
    pub async fn mark_read(&self, room: i64) -> Result<()> {
        let Some(r) = self.store.talk_room(room)? else { return Ok(()) };
        let last = self.store.talk_max_seq(room)?.max(r.last_seq);
        self.read_visible(room, last).await
    }

    /// Tells the room the person is typing, at most every 3 seconds in
    /// each room, counted anew from each message sent ([Self::enqueue]):
    /// the message took the line away on the others' devices, and one time
    /// for every room and message left the next short message, or a second
    /// chat, unsaid.
    pub async fn typing(&self, room: i64) -> Result<()> {
        let now = now_ms();
        {
            let mut live = self.lock_live();
            if live.typing_sent.get(&room).is_some_and(|at| now - at < TYPING_EVERY_MS) {
                return Ok(());
            }
            live.typing_sent.insert(room, now);
        }
        let told = self.api.talk_typing(room).await;
        if told.is_err()
            && let Some(at) = self.lock_live().typing_sent.get_mut(&room).filter(|at| **at == now)
        {
            *at = now - TYPING_EVERY_MS + TYPING_AGAIN_MS;
        }
        told?;
        Ok(())
    }

    /// Pins a room or not (Hearth's favourite; shown at once).
    pub async fn set_pinned(&self, room: i64, on: bool) -> Result<()> {
        self.store.set_talk_favourite(room, on)?;
        self.observer.rooms_changed();
        if let Err(e) = self.api.talk_favourite(room, &types::TalkFavouriteInputBody { on }).await {
            self.store.set_talk_favourite(room, !on)?;
            self.observer.rooms_changed();
            return Err(e.into());
        }
        Ok(())
    }

    /// Leaves a group (Hearth refuses a direct chat or Note to self): the
    /// room goes from the list once Hearth's list comes back without it.
    pub async fn leave(&self, room: i64) -> Result<()> {
        self.api.talk_remove_member(room, self.me).await?;
        self.sync_rooms().await
    }

    /// Deletes a chat with its history: for the person alone (gone from
    /// all their devices; the others keep it), or a group for everyone in
    /// it, by its owner. It goes from here once Hearth's list comes back
    /// without it.
    pub async fn delete_chat(&self, room: i64, for_everyone: bool) -> Result<()> {
        self.api.talk_delete_chat(room, if for_everyone { "everyone" } else { "me" }).await?;
        self.sync_rooms().await
    }

    /// Mutes a room for the person or not: shown at once, kept by Hearth
    /// so it follows them to every device (and a refusal puts it back).
    pub async fn set_muted(&self, room: i64, on: bool) -> Result<()> {
        self.store.set_talk_muted(room, on)?;
        self.observer.rooms_changed();
        if let Err(e) = self.api.talk_mute(room, &types::TalkFavouriteInputBody { on }).await {
            self.store.set_talk_muted(room, !on)?;
            self.observer.rooms_changed();
            return Err(e.into());
        }
        Ok(())
    }

    /// Tells Hearth the person is away (the app in the background) or back.
    pub async fn set_away(&self, away: bool) -> Result<()> {
        self.api.talk_presence(&types::TalkPresenceInputBody { away }).await?;
        Ok(())
    }

    /// Sends a message on to other rooms, marked as forwarded from its
    /// writer (or from whoever the original was forwarded from): its words
    /// as written, a GIF or a pack's sticker by reference again, or its
    /// file sealed afresh for each room (an attachment belongs to its
    /// room, so the file is opened here and sealed into each).
    pub async fn forward(self: &Arc<Self>, room: i64, key: &str, to: &[i64]) -> Result<()> {
        let m = self.message(room, key)?.ok_or(Error::Missing("the message"))?;
        let from = m.forwarded_from.clone().unwrap_or_else(|| m.sender_name.clone());
        let by_reference = matches!(&m.body, Body::Gif { .. })
            || matches!(&m.body, Body::Sticker { media } if media.pack_sticker.is_some());
        let file = match m.body.media() {
            Some(_) if !by_reference => Some(self.attachment(room, key).await?),
            _ => None,
        };
        for &dest in to {
            let (mut payload, staged) = self.forwarded(&m.body, file.as_deref())?;
            payload.v = Some(1);
            payload.fwd = Some(Forwarded { from: from.clone() });
            self.enqueue(dest, kind::MESSAGE, 0, &payload, staged)?;
        }
        Ok(())
    }

    /// A message's content as a new payload, its file (if any) staged
    /// under a fresh key.
    fn forwarded(&self, body: &Body, file: Option<&str>) -> Result<(Payload, Option<String>)> {
        let staged = |path: &str| self.stage(std::path::Path::new(path));
        Ok(match (body, file) {
            (Body::Gif { url, width, height, title }, _) => {
                let gif = Gif {
                    kind: "gif".into(),
                    title: title.clone(),
                    webp: url.clone(),
                    w: *width,
                    h: *height,
                    ..Default::default()
                };
                (Payload { gif: Some(gif), ..Default::default() }, None)
            }
            (Body::Sticker { media }, _) if media.pack_sticker.is_some() => {
                let pic = FileRef {
                    mime: media.mime.clone(),
                    name: media.name.clone(),
                    w: Some(media.width),
                    h: Some(media.height),
                    ..Default::default()
                };
                let mark =
                    StickerMark::Pack(PackSticker { id: media.pack_sticker.unwrap_or(0), set: 0, animated: None });
                (Payload { pic: Some(pic), sticker: Some(mark), ..Default::default() }, None)
            }
            (Body::Voice { media, duration_ms, waveform }, Some(path)) => {
                let (s, k, _) = staged(path)?;
                let voice = Voice {
                    id: 0,
                    key: b64(&k),
                    mime: media.mime.clone(),
                    dur: *duration_ms as f64 / 1000.0,
                    wave: b64(waveform),
                };
                (Payload { voice: Some(voice), ..Default::default() }, Some(s))
            }
            (Body::Sticker { media } | Body::Xkcd { media, .. }, Some(path)) => {
                let (s, k, size) = staged(path)?;
                let pic = FileRef {
                    id: 0,
                    key: b64(&k),
                    mime: media.mime.clone(),
                    name: media.name.clone(),
                    size: size as i64,
                    w: Some(media.width).filter(|w| *w > 0),
                    h: Some(media.height).filter(|h| *h > 0),
                };
                let xkcd = match body {
                    Body::Xkcd { num, title, alt, .. } => {
                        Some(Xkcd { num: *num, title: title.clone(), alt: alt.clone() })
                    }
                    _ => None,
                };
                let sticker = xkcd.is_none().then_some(StickerMark::Sealed(true));
                (Payload { pic: Some(pic), xkcd, sticker, ..Default::default() }, Some(s))
            }
            (body, Some(path)) => {
                let media = body.media().ok_or(Error::Missing("a file"))?;
                let (s, k, size) = staged(path)?;
                let caption = match body {
                    Body::Photo { caption, .. } | Body::Video { caption, .. } | Body::File { caption, .. } => {
                        caption.clone()
                    }
                    _ => String::new(),
                };
                let f = FileRef {
                    id: 0,
                    key: b64(&k),
                    mime: media.mime.clone(),
                    name: media.name.clone(),
                    size: size as i64,
                    w: Some(media.width).filter(|w| *w > 0),
                    h: Some(media.height).filter(|h| *h > 0),
                };
                (
                    Payload { text: (!caption.is_empty()).then_some(caption), file: Some(f), ..Default::default() },
                    Some(s),
                )
            }
            (body, None) => (Payload { text: Some(body.line()), ..Default::default() }, None),
        })
    }

    /// Open the same encrypted personal chat as Note to self on the web.
    pub async fn saved_messages(&self) -> Result<i64> {
        if let Some(room) = self.store.talk_rooms()?.iter().find(|r| r.kind == "self") {
            return Ok(room.id);
        }
        let id = self.api.talk_self().await?.id;
        self.sync_rooms().await?;
        Ok(id)
    }

    /// Opens a direct chat with someone (Hearth finds the one that exists,
    /// whose kind stays as it was made). `standard`: made as a Standard
    /// room rather than an Encrypted one; the app's choice, Encrypted
    /// unless the person picks Standard.
    pub async fn open_direct(&self, user: i64, standard: bool) -> Result<i64> {
        self.create(types::TalkCreateInputBody {
            description: None,
            kind: "direct".into(),
            members: vec![user],
            name: None,
            open: None,
            standard: Some(standard),
        })
        .await
    }

    /// Makes a group with these people, Standard or Encrypted (fixed once
    /// made; the app offers Standard first for a group).
    pub async fn create_group(&self, name: &str, users: Vec<i64>, standard: bool) -> Result<i64> {
        self.create(types::TalkCreateInputBody {
            description: None,
            kind: "group".into(),
            members: users,
            name: Some(name.to_string()),
            open: None,
            standard: Some(standard),
        })
        .await
    }

    async fn create(&self, body: types::TalkCreateInputBody) -> Result<i64> {
        let id = self.api.talk_create_room(&body).await?.id;
        self.sync_rooms().await?;
        Ok(id)
    }

    /// People to start a chat with (Hearth's people search).
    pub async fn people(&self, query: &str) -> Result<Vec<crate::Person>> {
        let r = self.api.share_recipients(Some(query)).await?;
        Ok(r.people
            .into_iter()
            .filter(|p| p.id != self.me)
            .map(|p| crate::Person { user_id: p.id, name: p.name, username: p.sub.unwrap_or_default() })
            .collect())
    }
}
