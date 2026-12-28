//! From Hearth into the store: the chat list (talk-rooms, with new key
//! generations, people's signing keys and members waiting for keys), a
//! chat's members (talk-room) and its pages (talk-messages). Each answer
//! is written in one go and the app told once.

use crate::keys::KEYS_TO;
use crate::{Result, Talk, ms, unb64};
use hearth_core_api::types;
use hearth_core_store::{TalkMemberRow, TalkMessageRow, TalkPersonRow, TalkRoomRow, TalkThreadRow};
use std::collections::HashMap;
use std::sync::{Arc, Weak};

/// Only receipts observed during this request can be newer than its
/// answer. An old cached receipt may be from a previous membership.
pub(crate) struct MemberFetch {
    request: Weak<()>,
    reads: HashMap<i64, i64>,
}

/// A chat's page size from Hearth (as the web's).
pub const PAGE: u32 = 50;

/// What was known just before asking Hearth for a chat list.
pub(crate) struct ListStamp {
    calls: u64,
    pub(crate) requested_ms: i64,
}

impl Talk {
    /// Reads the chat list from Hearth, and seals again what waits for it.
    pub async fn sync_rooms(&self) -> Result<()> {
        self.read_rooms().await?;
        // A message to send later whose keys moved on is sealed again now.
        if self.store.talk_rooms()?.iter().any(|r| r.scheduled_stale) {
            self.reseal_stale().await?;
        }
        Ok(())
    }

    /// Reads the chat list, with its keys, and nothing more.
    pub(crate) async fn read_rooms(&self) -> Result<()> {
        // Asked and taken under one lock (Talk.listing): the list taken
        // last is the one asked for last.
        let _one = self.listing.lock().await;
        let since = self.list_stamp();
        let list = self.api.talk_rooms(None, Some(self.keys_to()?)).await?;
        self.take_list(list, since).await
    }

    /// The live stream's call events so far and the device's time,
    /// handed to [Talk::take_list] with the answer.
    pub(crate) fn list_stamp(&self) -> ListStamp {
        ListStamp { calls: self.lock_live().calls_told, requested_ms: hearth_core_store::now_ms() }
    }

    /// Local Unix ms when the last successful list was requested. Zero
    /// while only cached rooms are available, including offline launches.
    pub fn list_requested_ms(&self) -> i64 {
        self.lock_live().list_requested_ms
    }

    /// Takes a talk-rooms answer: keys first (so the rooms' last messages
    /// open), then the rooms, then the members waiting for keys. [since]
    /// is [Talk::list_stamp] from before the list was asked for: a room
    /// whose call the live stream told of after that keeps the stored
    /// call (a list read just before a call started would otherwise end
    /// it here, and the call's banner would go until the next event).
    pub(crate) async fn take_list(&self, list: types::TalkList, since: ListStamp) -> Result<()> {
        self.take_signers(&list.signers)?;
        let failed = self.take_room_keys(&list.keys)?;
        // The key number is moved on only once every key opened, so a key
        // that failed is asked for again next time.
        if failed == 0 {
            self.store.set_setting(KEYS_TO, &list.keys_to.to_string())?;
        }
        let mut people = Vec::new();
        let mut lasts = Vec::new();
        let mut rows: Vec<TalkRoomRow> = list
            .rooms
            .iter()
            .map(|r| {
                if let Some(p) = &r.peer {
                    people.push(TalkPersonRow {
                        user: p.user,
                        name: p.display_name.clone(),
                        username: p.username.clone(),
                        online: p.presence.as_ref().is_some_and(|s| s.state == "online"),
                    });
                }
                if let Some(m) = &r.last {
                    lasts.push(row_of(m));
                }
                room_row(r)
            })
            .collect();
        let newer: Vec<i64> = {
            let live = self.lock_live();
            live.call_told.iter().filter(|(_, n)| **n > since.calls).map(|(r, _)| *r).collect()
        };
        if !newer.is_empty() {
            for row in rows.iter_mut().filter(|r| newer.contains(&r.id)) {
                if let Some(kept) = self.store.talk_room(row.id)? {
                    row.call = kept.call;
                }
            }
        }
        self.store.put_talk_people(&people)?;
        for p in &people {
            self.store.set_talk_online(p.user, p.online)?;
        }
        self.store.put_talk_rooms(&rows, self.me)?;
        // A chat the person deleted, on any device, that a new message
        // brought back: what is still held from before goes.
        for (room, through) in list.rooms.iter().filter_map(|r| Some((r.id, r.cleared.filter(|c| *c > 0)?))) {
            if self.store.clear_talk_room(room, through)? {
                self.lock_opened().retain(|(r, seq), _| *r != room || *seq > through);
                self.observer.room_changed(room);
            }
        }
        self.store.put_talk_messages(&lasts)?;
        self.lock_live().list_requested_ms = since.requested_ms;
        self.observer.rooms_changed();
        // What waited for these keys opens now.
        for room in list.keys.iter().map(|k| k.room) {
            let waited = self.lock_live().keyless.remove(&room);
            if waited {
                self.observer.room_changed(room);
            }
        }
        self.take_removed(&list.rooms).await?;
        self.answer_requests(&list.requests).await;
        Ok(())
    }

    /// The messages deleted for me on other devices while this one was not
    /// listening: where the list's count is not the one held, the room's
    /// whole set is read. A room whose set cannot be read now keeps its
    /// old count, so the next list tries it again.
    async fn take_removed(&self, rooms: &[types::TalkRoomView]) -> Result<()> {
        let held = self.store.talk_removed_totals()?;
        for r in rooms {
            let total = r.removed.unwrap_or(0);
            if held.get(&r.id).copied().unwrap_or(0) == total {
                continue;
            }
            let seqs = match total {
                0 => Vec::new(),
                _ => match self.api.talk_removed_messages(r.id).await {
                    Ok(all) => all.seqs,
                    Err(_) => continue,
                },
            };
            self.store.put_talk_removed(r.id, &seqs, total)?;
            self.observer.room_changed(r.id);
            self.observer.rooms_changed();
        }
        Ok(())
    }

    /// Gives people waiting for a room's keys every generation this
    /// device holds, wrapped for them (as the web's answerRequests). A
    /// room where one generation is missing here is left to a member who
    /// has them all.
    async fn answer_requests(&self, reqs: &[types::TalkKeyRequest]) {
        for q in reqs {
            let Ok(Some(room)) = self.store.talk_room(q.room) else { continue };
            let Ok(public) = unb64(&q.public) else { continue };
            let wraps: Option<Vec<types::TalkGenWrap>> = (1..=room.generation)
                .map(|g| {
                    self.with_ring(|r| Ok(r.wrap_for(&public, q.room as u64, g as u32)?))
                        .ok()
                        .map(|w| types::TalkGenWrap { r#gen: g, wrap: crate::b64(&w) })
                })
                .collect();
            if let Some(wraps) = wraps.filter(|w| !w.is_empty()) {
                let _ = self.api.talk_answer_keys(q.room, q.user, &types::TalkAnswerInputBody { wraps }).await;
            }
        }
    }

    /// Reads a room's members (names, read points) from Hearth.
    pub async fn sync_members(&self, room: i64) -> Result<()> {
        let request = self.begin_members(room);
        let d = self.api.talk_room(room).await?;
        self.take_members(room, request, &d.members)
    }

    pub(crate) fn begin_members(&self, room: i64) -> Arc<()> {
        let request = Arc::new(());
        let mut live = self.lock_live();
        // A cancelled or failed request has dropped its token.
        live.member_fetches.retain(|_, f| f.request.strong_count() > 0);
        live.member_fetches.insert(room, MemberFetch { request: Arc::downgrade(&request), reads: HashMap::new() });
        request
    }

    pub(crate) fn member_read(&self, room: i64, user: i64, seq: i64) -> Result<()> {
        let mut live = self.lock_live();
        if let Some(fetch) = live.member_fetches.get_mut(&room).filter(|f| f.request.strong_count() > 0) {
            let read = fetch.reads.entry(user).or_default();
            *read = (*read).max(seq);
        }
        self.store.set_talk_member_read(room, user, seq)?;
        Ok(())
    }

    pub(crate) fn take_members(&self, room: i64, request: Arc<()>, members: &[types::TalkMember]) -> Result<()> {
        // Commit under the same lock as the stream update. A newer
        // request wins, including its exact list of current members.
        let mut live = self.lock_live();
        let Some(fetch) = live.member_fetches.get(&room) else { return Ok(()) };
        if !fetch.request.ptr_eq(&Arc::downgrade(&request)) {
            return Ok(());
        }
        self.store.put_talk_people(
            &members
                .iter()
                .map(|m| TalkPersonRow {
                    user: m.user,
                    name: m.display_name.clone(),
                    username: m.username.clone(),
                    online: false,
                })
                .collect::<Vec<_>>(),
        )?;
        self.store.put_talk_members(
            room,
            &members
                .iter()
                .map(|m| {
                    let newer = if m.pending { 0 } else { fetch.reads.get(&m.user).copied().unwrap_or(0) };
                    TalkMemberRow { user: m.user, read_seq: m.read_seq.max(newer), pending: m.pending }
                })
                .collect::<Vec<_>>(),
        )?;
        live.member_fetches.remove(&room);
        Ok(())
    }

    /// Reads a chat's newest page and its members from Hearth.
    pub async fn sync_room(&self, room: i64) -> Result<()> {
        let (members, page) =
            tokio::join!(self.sync_members(room), self.api.talk_messages(room, None, None, Some(PAGE as i64)));
        members?;
        let page = page?;
        let waits = page.messages.iter().any(|m| self.waits_for_key(&row_of(m)));
        self.take_page(room, page)?;
        if waits {
            self.sync_rooms().await?;
        }
        Ok(())
    }

    /// Reads the page before the oldest line held; false when there is
    /// nothing older.
    pub async fn load_older(&self, room: i64) -> Result<bool> {
        let before = self.store.talk_min_line(room)?;
        let page = self.api.talk_messages(room, before, None, Some(PAGE as i64)).await?;
        let more = page.more;
        self.take_page(room, page)?;
        Ok(more)
    }

    /// Keeps a page of messages and tells the app.
    pub(crate) fn take_page(&self, room: i64, page: types::TalkPage) -> Result<()> {
        self.take_signers(&page.signers)?;
        self.store.put_talk_messages(&page.messages.iter().map(row_of).collect::<Vec<_>>())?;
        self.store.put_talk_threads(room, &threads_of(&page.messages))?;
        self.observer.room_changed(room);
        Ok(())
    }
}

/// The threads a page's written messages carry: each root's count and
/// unread, and replies 0 for a written message with none (its last reply
/// deleted meanwhile), which takes a kept count away.
fn threads_of(messages: &[types::TalkMessage]) -> Vec<TalkThreadRow> {
    messages
        .iter()
        .filter(|m| m.kind == hearth_crypt::talk::kind::MESSAGE as i64 && m.r#ref.unwrap_or(0) == 0)
        .map(|m| TalkThreadRow {
            root: m.seq,
            replies: m.thread.as_ref().map(|t| t.replies).unwrap_or(0),
            unread: m.thread.as_ref().map(|t| t.unread).unwrap_or(0),
        })
        .collect()
}

/// A room as the store keeps it.
fn room_row(r: &types::TalkRoomView) -> TalkRoomRow {
    TalkRoomRow {
        id: r.id,
        kind: r.kind.clone(),
        name: r.name.clone(),
        generation: r.r#gen,
        rotate: r.rotate,
        favourite: r.favourite,
        muted: r.muted,
        unread: r.unread,
        msgs: Some(r.msgs),
        read_seq: r.read_seq,
        last_seq: r.last_seq,
        last_at: ms(&r.last_at),
        peer: r.peer.as_ref().map(|p| p.user).unwrap_or(0),
        peer_read: r.peer_read.unwrap_or(0),
        picture: r.picture.unwrap_or(0),
        members: r.members,
        call: r.call.as_ref().filter(|c| c.ended_at.is_none()).and_then(|c| serde_json::to_string(c).ok()),
        joinable: r.link.as_deref().is_some_and(|l| !l.is_empty())
            || r.open.org == Some(true)
            || r.open.team.is_some_and(|t| t > 0),
        standard: r.standard,
        copilot: r.copilot,
        scheduled: r.scheduled,
        scheduled_stale: r.scheduled_stale > 0,
        owner: r.role == "owner",
    }
}

/// A message as the store keeps it; its client id is read from the
/// header (bytes 38..54; the same place in a sealed message and a
/// Standard room's), never trusted from anywhere else.
pub(crate) fn row_of(m: &types::TalkMessage) -> TalkMessageRow {
    let body = unb64(&m.body).unwrap_or_default();
    let client = body.get(38..54).map(crate::hex).unwrap_or_default();
    TalkMessageRow {
        room: m.room,
        seq: m.seq,
        sender: m.sender,
        kind: m.kind,
        reference: m.r#ref.unwrap_or(0),
        generation: m.r#gen,
        at: ms(&m.at),
        client,
        body,
        hidden: false,
    }
}
