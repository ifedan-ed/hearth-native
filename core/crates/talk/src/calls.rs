//! Calls' setup (Hearth's docs/talk-format.md, "Calls"; the web's
//! callcrypt.ts): the media key is 32 random bytes sealed into the room
//! as a `call` notice (kind 5), so only the room's members open it;
//! Hearth starts the call from that notice and gives LiveKit's address
//! and a token. Someone taken out of the room during a call makes a
//! member in it seal the next key (`callkey`, in the room's next
//! generation, which the one taken out cannot open).
//!
//! The apps give LiveKit's frame encryption the key's raw bytes as its
//! shared key (the web's LiveKit derives from the same bytes with PBKDF2).

use crate::payload::Payload;
use crate::{Error, Result, Talk, b64, unb64};
use hearth_core_api::{Error as ApiError, types};
use hearth_core_store::TalkMessageRow;
use hearth_crypt::talk::kind;
use std::sync::Arc;

/// How long a hang-up waits for Hearth's answer before the apps leave
/// LiveKit anyway.
pub const HANG_UP_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

/// LiveKit's key ring has 16 places, used in turn.
const RING: u32 = 16;

/// Someone calling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallInvite {
    /// Hearth's call id.
    pub call_id: i64,
    /// The room.
    pub room_id: i64,
    /// Who calls.
    pub caller_id: i64,
    /// Their name.
    pub caller_name: String,
    /// With video.
    pub video: bool,
}

/// What joining a call takes: LiveKit's address and token, and the key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallJoin {
    /// Hearth's call id.
    pub call_id: i64,
    /// The room.
    pub room_id: i64,
    /// LiveKit's address.
    pub url: String,
    /// LiveKit's token.
    pub token: String,
    /// The media key, 32 bytes.
    pub key: Vec<u8>,
    /// Its place in LiveKit's key ring.
    pub key_index: u32,
    /// With video.
    pub video: bool,
}

impl Talk {
    /// Keeps a call key found in an opened notice.
    pub(crate) fn remember_call_key(&self, m: &TalkMessageRow, key: &str, p: &Payload) {
        let (room, seq) = (m.room, m.seq);
        let notice = p.notice.as_deref();
        if notice != Some("call") && notice != Some("callkey") {
            return;
        }
        let Ok(raw) = unb64(key) else { return };
        let Ok(raw) = <[u8; 32]>::try_from(raw.as_slice()) else { return };
        let n = if notice == Some("call") { 0 } else { p.n.unwrap_or(0) };
        let mut live = self.lock_live();
        live.call_keys.insert((room, seq), (raw, n));
        // The next key of a call this device is in: handed to LiveKit. It
        // names the call's first notice; an earlier call's is not for it.
        let joined =
            live.joined.iter().find(|(_, (r, start, _))| *r == room && *start == m.reference).map(|(id, _)| *id);
        if notice == Some("callkey")
            && let Some(id) = joined
        {
            if let Some(j) = live.joined.get_mut(&id) {
                j.2 = n;
            }
            drop(live);
            self.observer.call_key(id, raw.to_vec(), n);
        }
    }

    /// Starts a call: a new key sealed into the room as the call's notice,
    /// then Hearth's call from it. Joins the call going on there, if one is.
    pub async fn start_call(self: &Arc<Self>, room: i64, video: bool) -> Result<CallJoin> {
        let raw = *hearth_crypt::random_key()?;
        let payload = Payload {
            v: Some(1),
            notice: Some("call".into()),
            video: Some(video),
            key: Some(b64(&raw)),
            ..Default::default()
        };
        let seq = self.send_notice(room, 0, &payload).await?;
        // Marked as starting here until Hearth answers, so its own ring
        // (told to this device's live stream too) never rings here.
        self.lock_live().starting.insert(room);
        let started = self.api.talk_call_start(room, &types::TalkCallStartInputBody { seq, video }).await;
        self.lock_live().starting.remove(&room);
        let j = started?;
        // A call was going on there already (someone started one at the
        // same moment, or Call was pressed in a chat with one): Hearth
        // gives that one to join, whose key is its own notice's. With the
        // key just made, neither side could open the other's sound.
        let at = key_notice(&j.call);
        let (raw, n) = if at == seq { (raw, 0) } else { self.call_key(room, at).await? };
        self.lock_live().joined.insert(j.call.id, (room, j.call.start_seq, n));
        self.listen();
        Ok(joined(j, room, raw, n))
    }

    /// Joins a running call: Hearth's token, and the key from the call's
    /// current notice (held, or fetched and opened).
    pub async fn join_call(self: &Arc<Self>, room: i64, call: i64) -> Result<CallJoin> {
        let j = self.api.talk_call_join(room, call).await?;
        let (raw, n) = self.call_key(room, key_notice(&j.call)).await?;
        self.lock_live().joined.insert(call, (room, j.call.start_seq, n));
        self.listen();
        Ok(joined(j, room, raw, n))
    }

    /// Says no to a call.
    pub async fn decline_call(&self, room: i64, call: i64) -> Result<()> {
        self.api.talk_call_decline(room, call).await?;
        Ok(())
    }

    /// This device is out of a call without the person hanging up (the
    /// call ended, the connection was lost, it moved to their other
    /// device): only forgotten here. LiveKit tells Hearth who is gone.
    pub fn left_call(&self, call: i64) {
        self.out_of_call(call);
    }

    /// Forgets a call this device was in, and with the app behind lets the
    /// live stream go that ran for it: the call's room, first notice and
    /// key place.
    pub(crate) fn out_of_call(&self, call: i64) -> Option<(i64, i64, u32)> {
        let was = self.lock_live().joined.remove(&call);
        self.hush();
        was
    }

    /// The stream is back after a gap: the calls this device is in may
    /// have had their next key meanwhile. The list just read names each
    /// call's latest; one not opened yet is fetched, and handed to LiveKit
    /// as it opens (remember_call_key).
    pub(crate) async fn current_call_keys(&self) {
        let joined: Vec<(i64, i64)> = self.lock_live().joined.iter().map(|(id, (room, _, _))| (*id, *room)).collect();
        for (id, room) in joined {
            let Ok(Some(row)) = self.store.talk_room(room) else { continue };
            let call = row.call.and_then(|c| serde_json::from_str::<types::TalkCall>(&c).ok());
            if let Some(c) = call.filter(|c| c.id == id && c.key_seq > 0) {
                let _ = self.call_key(room, c.key_seq).await;
            }
        }
    }

    /// The person hung up: out of the call here, and Hearth is told at
    /// once, as the web's Hang up tells it. In a direct chat that ends the
    /// call for both; left to LiveKit's notice of someone gone, the other
    /// side waited for this one to come back and the call's line stayed
    /// "going on". Returns once Hearth answered, or after [`HANG_UP_WAIT`]
    /// (as the web's LEAVE_WAIT): the apps leave LiveKit after it, so the
    /// other side hears Call ended before LiveKit's word that this one went
    /// (told first but not waited for, LiveKit's word still came first and
    /// the web said "Waiting for ... to reconnect", the live call check of
    /// 2026-12-13). A word that does not arrive leaves LiveKit's notice.
    pub async fn hang_up_call(self: &Arc<Self>, call: i64) {
        let Some((room, _, _)) = self.out_of_call(call) else { return };
        let me = self.clone();
        let (told, heard) = tokio::sync::oneshot::channel();
        self.rt.spawn(async move {
            let _ = tokio::time::timeout(HANG_UP_WAIT, me.api.talk_call_leave(room, call, None)).await;
            let _ = told.send(());
        });
        let _ = heard.await;
    }

    /// End for everyone: a host (the call's starter, a group's owner) ends
    /// the call for all in it, every breakout room too; Hearth then tells
    /// everyone the call is over. False when Hearth says this person may
    /// not (403): the apps then hide the button. Out of the call here
    /// either way only when it ended.
    pub async fn end_call(&self, room: i64, call: i64) -> Result<bool> {
        match self.api.talk_call_end(room, call).await {
            Ok(_) => {
                self.out_of_call(call);
                Ok(true)
            }
            Err(ApiError::Api { status: 403, .. }) => Ok(false),
            Err(e) => Err(e.into()),
        }
    }

    /// The key of the call notice at `seq`: kept, in the store, or that
    /// one message fetched.
    async fn call_key(&self, room: i64, seq: i64) -> Result<([u8; 32], u32)> {
        if let Some(k) = self.lock_live().call_keys.get(&(room, seq)) {
            return Ok(*k);
        }
        if self.store.talk_message(room, seq)?.is_none() {
            let page = self.api.talk_messages(room, None, Some(seq - 1), Some(1)).await?;
            self.take_page(room, page)?;
        }
        let m = self.store.talk_message(room, seq)?.ok_or(Error::Missing("the call"))?;
        self.open_row(&m);
        if let Some(k) = self.lock_live().call_keys.get(&(room, seq)) {
            return Ok(*k);
        }
        // The ring can beat the list carrying a new group's keys.
        // Refresh once, then verify the original notice again.
        self.sync_rooms().await?;
        self.open_row(&m);
        self.lock_live().call_keys.get(&(room, seq)).copied().ok_or(Error::Crypto)
    }

    /// Seals and sends a notice at once (not through the outbox: a call
    /// starts now or not at all): its seq.
    async fn send_notice(&self, room: i64, reference: i64, payload: &Payload) -> Result<i64> {
        let client: [u8; 16] = rand::random();
        let (seq, at, body, g) = self.seal_and_send(room, kind::NOTICE, reference, client, payload, "").await?;
        let row = TalkMessageRow {
            room,
            seq,
            sender: self.me,
            kind: kind::NOTICE as i64,
            reference,
            generation: g,
            at,
            client: crate::hex(&client),
            body,
            hidden: false,
        };
        self.store.put_talk_messages(std::slice::from_ref(&row))?;
        // Opened here so its key is kept like any notice's.
        self.open_row(&row);
        self.observer.room_changed(room);
        Ok(seq)
    }

    /// Someone was taken out during a call this device is in: the next key,
    /// sealed in the room's next generation, recorded as the call's key.
    pub(crate) fn spawn_rekey(self: &Arc<Self>, room: i64, call: i64) {
        let me = self.clone();
        self.rt.spawn(async move {
            let _ = me.rekey(room, call).await;
        });
    }

    async fn rekey(&self, room: i64, call: i64) -> Result<()> {
        let Some((_, start, n)) = self.lock_live().joined.get(&call).copied() else { return Ok(()) };
        // The room's generation must move on first (rotate is set by Hearth
        // when someone leaves): read the list so the send makes it.
        self.sync_rooms().await?;
        let raw = *hearth_crypt::random_key()?;
        let next = (n + 1) % RING;
        let payload = Payload {
            v: Some(1),
            notice: Some("callkey".into()),
            n: Some(next),
            key: Some(b64(&raw)),
            ..Default::default()
        };
        let seq = self.send_notice(room, start, &payload).await?;
        self.api.talk_call_key(room, call, &types::TalkCallKeyInputBody { seq }).await?;
        Ok(())
    }
}

/// The notice that holds a call's key now: its latest, else its first.
fn key_notice(call: &types::TalkCall) -> i64 {
    if call.key_seq > 0 { call.key_seq } else { call.start_seq }
}

fn joined(j: types::TalkJoining, room: i64, raw: [u8; 32], n: u32) -> CallJoin {
    CallJoin {
        call_id: j.call.id,
        room_id: room,
        url: j.url,
        token: j.token,
        key: raw.to_vec(),
        key_index: n,
        video: j.call.video,
    }
}
