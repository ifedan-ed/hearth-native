//! What the apps draw, read from the store: the chat list and a chat's
//! messages, opened in the core and folded (reactions, edits and
//! deletions into the message they name; the ticks from the read points).
//! Everything here is synchronous and reads only the device: the budgets
//! (docs/plans/talk-core.md, section 8) are measured on these calls.

use crate::payload::{Body, Kind, Payload};
use crate::{Opened, Result, Talk};
use hearth_core_store::{TalkMessageRow, TalkOutboxRow, TalkRoomRow};
use hearth_crypt::talk::{HEAD_LEN, Head, kind};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// A room's kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoomKind {
    /// Two people.
    Direct,
    /// A group.
    Group,
    /// The person's own notes to self.
    Own,
}

/// A person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    /// Hearth's user id.
    pub user_id: i64,
    /// The name to show.
    pub name: String,
    /// The username.
    pub username: String,
}

/// A room's running call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomCall {
    /// Hearth's call id.
    pub id: i64,
    /// With video.
    pub video: bool,
    /// Who started it.
    pub started_by: i64,
    /// Who is in it now.
    pub joined: Vec<i64>,
}

/// A message's ticks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// In the outbox.
    Sending,
    /// Numbered by Hearth.
    Sent,
    /// Read by the other person (every other member, in a group).
    Read,
    /// Refused by Hearth (retry or discard).
    Failed {
        /// Hearth's words.
        reason: String,
    },
}

/// The chat list's one line of a room.
#[derive(Debug, Clone, PartialEq)]
pub struct Preview {
    /// Who wrote it, in a group (None in a direct chat or for one's own).
    pub sender_name: Option<String>,
    /// One's own.
    pub own: bool,
    /// What it is.
    pub kind: Kind,
    /// Its words, or what it carries.
    pub text: String,
    /// A voice message's length.
    pub duration_ms: i64,
    /// One's own message's ticks.
    pub status: Status,
}

/// A room of the chat list.
#[derive(Debug, Clone, PartialEq)]
pub struct Room {
    /// Hearth's room id.
    pub id: i64,
    /// Its kind.
    pub kind: RoomKind,
    /// The name to show (a direct chat's: the other person's).
    pub name: String,
    /// The picture's version (0: none).
    pub picture: i64,
    /// A direct chat's other person.
    pub peer: Option<Person>,
    /// The newest line.
    pub last: Option<Preview>,
    /// The newest message's time, Unix ms.
    pub last_at_ms: i64,
    /// Written messages not read.
    pub unread: u32,
    /// Pinned.
    pub pinned: bool,
    /// Muted on this device.
    pub muted: bool,
    /// Who is typing.
    pub typing: Vec<String>,
    /// A direct chat's other person is online.
    pub online: bool,
    /// The running call.
    pub call: Option<RoomCall>,
    /// How many members.
    pub members: u32,
    /// A Standard room (the server can read it), not an Encrypted one;
    /// fixed when the room was made.
    pub standard: bool,
    /// The Copilot is in the room: in a Standard room, a message's menu
    /// offers its draft of a reply (as the web's).
    pub copilot: bool,
    /// The person's messages to send later in the room.
    pub scheduled: u32,
    /// The person owns the group, and may delete it for everyone.
    pub owner: bool,
    /// A direct chat whose other person has a second direct chat with one,
    /// of the other kind (Hearth keeps one Standard and one Encrypted per
    /// pair): the list then marks the Encrypted one too, as the web does,
    /// so the two rows of one name read apart.
    pub twin: bool,
}

/// A quoted message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Quote {
    /// Its seq.
    pub seq: i64,
    /// Who wrote it.
    pub sender_name: String,
    /// The start of its words, without their Markdown marks.
    pub text: String,
}

/// One emoji's reactions on a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reaction {
    /// The emoji.
    pub emoji: String,
    /// How many people.
    pub count: u32,
    /// One of them is the person.
    pub mine: bool,
}

/// A message of a chat.
#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    /// Its stable key: the client id, the same while sending and after.
    pub key: String,
    /// Hearth's seq (0 until numbered).
    pub seq: i64,
    /// The room.
    pub room_id: i64,
    /// Who sent it.
    pub sender_id: i64,
    /// Their name: a member's, or for what no member wrote the name the
    /// message carries (a bot's, a guest's, an imported writer's).
    pub sender_name: String,
    /// One's own.
    pub own: bool,
    /// Written by a bot: the Copilot's answer, or in a Standard room a
    /// webhook's, an outgoing bot's or a command's.
    pub bot: bool,
    /// Written by a guest by link (Standard rooms).
    pub guest: bool,
    /// A bot's refusal: the Copilot could not answer (its words say why).
    pub refused: bool,
    /// When, Unix ms.
    pub sent_at_ms: i64,
    /// What it says.
    pub body: Body,
    /// The message it quotes.
    pub reply_to: Option<Quote>,
    /// The reactions on it.
    pub reactions: Vec<Reaction>,
    /// Its ticks (one's own) or Sent.
    pub status: Status,
    /// Edited since sent.
    pub edited: bool,
    /// The person may delete it for everyone (their own, numbered).
    pub can_delete_for_everyone: bool,
    /// A thread's root: its replies (0: no thread).
    pub replies: u32,
    /// The thread's replies the person has not read.
    pub thread_unread: u32,
    /// Pinned in the chat (for everyone in it).
    pub pinned: bool,
    /// The preview of its link, as the sender's device made it.
    pub preview: Option<crate::payload::LinkCard>,
    /// Forwarded from whoever wrote it first.
    pub forwarded_from: Option<String>,
}

impl Talk {
    /// Opens a numbered message (once per process; then from memory).
    pub(crate) fn open_row(&self, m: &TalkMessageRow) -> Arc<Opened> {
        let head = m.body.get(..HEAD_LEN).unwrap_or_default();
        let fits = names_row(m);
        if fits
            && let Some(o) = self.lock_opened().get(&(m.room, m.seq))
            && o.head == head
        {
            return o.clone();
        }
        let payload = if fits { self.read_body(m) } else { None };
        let mut opened = Opened { payload, head: head.to_vec() };
        // A call's key leaves the payload here: it is only ever handed to
        // LiveKit (calls.rs), never drawn or kept beside the message.
        if let Some(p) = opened.payload.as_mut()
            && let Some(key) = p.key.take()
        {
            self.remember_call_key(m, &key, p);
        }
        let opened = Arc::new(opened);
        // A message can come before the room's key (the first in a new
        // generation always may): it is tried again each time it is asked
        // for, until the key is here. Kept as it was, it could not be read
        // until the app started again.
        if opened.payload.is_none() {
            if self.waits_for_key(m) {
                self.lock_live().keyless.insert(m.room);
            }
            return opened;
        }
        self.lock_opened().insert((m.room, m.seq), opened.clone());
        opened
    }

    /// A message's payload, or None when it does not open here. The magic
    /// says how it is written: a Standard room's message is read as it is
    /// (no keys), and only in a room this device knows as Standard; a
    /// sealed one is verified and opened with the ring.
    fn read_body(&self, m: &TalkMessageRow) -> Option<Payload> {
        if crate::plain::is_plain(&m.body) {
            if !self.is_standard(m.room) {
                return None;
            }
            return serde_json::from_slice(crate::plain::open(&m.body).ok()?.payload).ok();
        }
        let (_, p) = self
            .with_ring(|r| Ok(r.open(&m.body)?))
            .ok()
            .or_else(|| self.lock_making().get(&m.room).and_then(|r| r.open(&m.body).ok()))?;
        serde_json::from_slice(&p).ok()
    }

    /// The room is a Standard one, as this device learned it at first
    /// sight (the store keeps that; see its put_talk_rooms).
    pub(crate) fn is_standard(&self, room: i64) -> bool {
        self.store.talk_room(room).ok().flatten().is_some_and(|r| r.standard)
    }

    /// The room's key this message is sealed with has not come yet. A
    /// generation this device is still offering Hearth is not the room's:
    /// another's message may be sealed in the one Hearth took instead.
    pub(crate) fn waits_for_key(&self, m: &TalkMessageRow) -> bool {
        let (room, g) = (m.room as u64, m.generation as u32);
        !crate::plain::is_plain(&m.body) && self.with_ring(|r| Ok(r.room_key(room, g).is_none())).unwrap_or(false)
    }

    /// The chat list: pinned first, then the newest.
    pub fn rooms(&self) -> Result<Vec<Room>> {
        let people = self.people_map()?;
        let rows = self.store.talk_rooms()?;
        let twins = twin_peers(&rows);
        rows.iter().map(|r| self.room_view(r, &people, &twins)).collect()
    }

    /// One room.
    pub fn room(&self, id: i64) -> Result<Option<Room>> {
        let people = self.people_map()?;
        let Some(row) = self.store.talk_room(id)? else { return Ok(None) };
        // Only a direct chat can have a twin: the list is read for those.
        let twins = if row.kind == "direct" { twin_peers(&self.store.talk_rooms()?) } else { HashSet::new() };
        self.room_view(&row, &people, &twins).map(Some)
    }

    /// The rooms whose name (or other person's name) has `query` in it,
    /// ignoring case.
    pub fn search_rooms(&self, query: &str) -> Result<Vec<Room>> {
        let matches = Self::room_name_filter(query);
        Ok(self.rooms()?.into_iter().filter(|r| matches(&r.name)).collect())
    }

    /// Also used when the app has the list already. Searching that copy
    /// must match the store's search, without opening the previews again.
    pub fn room_name_filter(query: &str) -> impl Fn(&str) -> bool {
        let q = query.to_lowercase();
        move |name| name.to_lowercase().contains(&q)
    }

    /// Unread written messages in every room not muted (the badge).
    pub fn unread_total(&self) -> Result<u32> {
        Ok(self.store.talk_rooms()?.iter().filter(|r| !r.muted).map(|r| r.unread.max(0) as u32).sum())
    }

    fn people_map(&self) -> Result<HashMap<i64, hearth_core_store::TalkPersonRow>> {
        Ok(self.store.talk_people()?.into_iter().map(|p| (p.user, p)).collect())
    }

    fn room_view(
        &self,
        r: &TalkRoomRow,
        people: &HashMap<i64, hearth_core_store::TalkPersonRow>,
        twins: &HashSet<i64>,
    ) -> Result<Room> {
        let kind = match r.kind.as_str() {
            "direct" => RoomKind::Direct,
            "self" => RoomKind::Own,
            _ => RoomKind::Group,
        };
        let peer = people.get(&r.peer).filter(|_| r.peer != 0);
        let name = match (kind, peer, r.name.is_empty()) {
            (RoomKind::Own, _, _) => "Saved Messages".into(),
            (RoomKind::Direct, Some(p), _) => p.name.clone(),
            (_, _, false) => r.name.clone(),
            (_, Some(p), true) => p.name.clone(),
            _ => String::new(),
        };
        let last = self.preview(r, kind, people)?;
        let call = r.call.as_deref().and_then(|c| serde_json::from_str::<hearth_core_api::types::TalkCall>(c).ok());
        Ok(Room {
            id: r.id,
            kind,
            name,
            picture: r.picture,
            peer: peer.map(|p| Person { user_id: p.user, name: p.name.clone(), username: p.username.clone() }),
            last,
            last_at_ms: r.last_at,
            unread: r.unread.max(0) as u32,
            pinned: r.favourite,
            muted: r.muted,
            typing: self.typing_names(r.id),
            online: peer.is_some_and(|p| p.online),
            call: call.filter(|c| c.ended_at.is_none()).map(|c| RoomCall {
                id: c.id,
                video: c.video,
                started_by: c.started_by,
                joined: c.joined,
            }),
            members: r.members.max(0) as u32,
            standard: r.standard,
            copilot: r.copilot,
            scheduled: r.scheduled.max(0) as u32,
            owner: kind == RoomKind::Group && r.owner,
            twin: kind == RoomKind::Direct && twins.contains(&r.peer),
        })
    }

    /// The list's line: the newest send waiting, else the newest line held.
    fn preview(
        &self,
        r: &TalkRoomRow,
        kind: RoomKind,
        people: &HashMap<i64, hearth_core_store::TalkPersonRow>,
    ) -> Result<Option<Preview>> {
        let names = people.iter().map(|(k, v)| (*k, v.name.clone())).collect();
        let messages = self.page(r.id, None, 1, &self.read_context(r, names)?)?;
        Ok(messages.into_iter().next_back().map(|m| Preview {
            // The message's own name: a member's, or a bot's or guest's.
            sender_name: (kind == RoomKind::Group && !m.own).then(|| m.sender_name.clone()),
            own: m.own,
            kind: m.body.kind(),
            text: m.body.plain_line(),
            duration_ms: match &m.body {
                Body::Voice { duration_ms, .. } => *duration_ms,
                _ => 0,
            },
            status: m.status,
        }))
    }

    /// A page of a chat, oldest first: `limit` lines before `before_seq`
    /// (None: the newest, with the sends still waiting after them).
    pub fn messages(&self, room: i64, before_seq: Option<i64>, limit: u32) -> Result<Vec<Message>> {
        let ctx = self.page_context(room)?;
        self.page(room, before_seq, limit, &ctx)
    }

    /// [`Talk::messages`] with the page's context given: the chat list
    /// reads every room's last line with one set of names, rather than
    /// reading everyone's names again for each room.
    fn page(&self, room: i64, before_seq: Option<i64>, limit: u32, ctx: &PageContext) -> Result<Vec<Message>> {
        // A deleted message leaves no line, so a page of rows can show
        // fewer than asked: older rows are read until it is full, or the
        // app would take a short page for the chat's beginning.
        let going = self.deletes_waiting(room)?;
        let mut out: Vec<Message> = Vec::new();
        let mut before = before_seq;
        loop {
            let want = limit - out.len() as u32;
            let mut rows = self.store.talk_lines(room, before, want)?;
            rows.reverse();
            let shown = self.shown(self.rows_view(room, &rows, ctx)?, &going);
            out.splice(0..0, shown);
            match rows.first() {
                Some(oldest) if rows.len() == want as usize && out.len() < limit as usize => before = Some(oldest.seq),
                _ => break,
            }
        }
        if before_seq.is_none() {
            // The chat's own sends; a thread's replies wait in the thread.
            let waiting: Vec<_> = self
                .store
                .talk_outbox(Some(room))?
                .into_iter()
                .filter(|o| o.kind == kind::MESSAGE as i64 && o.reference == 0)
                .collect();
            let skip = waiting.len().saturating_sub(limit as usize);
            out.extend(waiting.iter().skip(skip).map(|o| self.waiting_view(o, ctx)));
            if out.len() > limit as usize {
                out.drain(..out.len() - limit as usize);
            }
        }
        Ok(out)
    }

    /// The messages whose deletion for everyone still waits to be sent:
    /// they leave the chat at once. One Hearth refused is back.
    pub(crate) fn deletes_waiting(&self, room: i64) -> Result<HashSet<i64>> {
        Ok(self
            .store
            .talk_outbox(Some(room))?
            .into_iter()
            .filter(|o| o.kind == kind::DELETE as i64 && o.failed.is_none())
            .map(|o| o.reference)
            .collect())
    }

    /// `messages` without the deleted ones and those in `going`.
    pub(crate) fn shown(&self, mut messages: Vec<Message>, going: &HashSet<i64>) -> Vec<Message> {
        messages.retain(|m| m.body != Body::Deleted && !going.contains(&m.seq));
        messages
    }

    /// One message by its key, as the page would show it; a deleted one
    /// still answers here, as Deleted.
    pub fn message(&self, room: i64, key: &str) -> Result<Option<Message>> {
        if let Some(o) = self.store.talk_outbox_one(key)? {
            let ctx = self.page_context(room)?;
            return Ok(Some(self.waiting_view(&o, &ctx)));
        }
        let found = match self.store.talk_message_by_client(room, key)? {
            Some(m) => Some(m),
            // A pinned message or a media list's, older than the pages held.
            None => self
                .store
                .talk_pins(room)?
                .into_iter()
                .map(|p| p.message)
                .find(|m| m.client == key)
                .or_else(|| self.held(room, key)),
        };
        let Some(m) = found else { return Ok(None) };
        let ctx = self.page_context(room)?;
        Ok(self.rows_view(room, &[m], &ctx)?.into_iter().next())
    }

    /// Numbered rows as the chat shows them, each with what names it
    /// (edits, deletions, reactions) folded in.
    pub(crate) fn rows_view(&self, room: i64, rows: &[TalkMessageRow], ctx: &PageContext) -> Result<Vec<Message>> {
        let refs = self.store.talk_refs(room, &rows.iter().map(|m| m.seq).collect::<Vec<_>>())?;
        let mut folds: HashMap<i64, Fold> = HashMap::new();
        for x in &refs {
            let o = self.open_row(x);
            folds.entry(x.reference).or_default().take(x, o.payload.as_ref());
        }
        Ok(rows
            .iter()
            .map(|m| {
                let o = self.open_row(m);
                self.numbered_view(m, o.payload.as_ref(), folds.get(&m.seq), ctx)
            })
            .collect())
    }

    /// What every message of a page needs: names and read points.
    pub(crate) fn page_context(&self, room: i64) -> Result<PageContext> {
        let r = self.store.talk_room(room)?.unwrap_or_default();
        let names = self.people_map()?.into_iter().map(|(k, v)| (k, v.name)).collect();
        let mut ctx = self.read_context(&r, names)?;
        ctx.threads = self
            .store
            .talk_threads(room)?
            .into_iter()
            .map(|t| (t.root, (t.replies.max(0) as u32, t.unread.max(0) as u32)))
            .collect();
        ctx.pinned = self.store.talk_pins(room)?.into_iter().map(|p| p.message.seq).collect();
        Ok(ctx)
    }

    /// A page's context from the room and names already read. A group's
    /// read points are read only for a group.
    fn read_context(&self, r: &TalkRoomRow, names: HashMap<i64, String>) -> Result<PageContext> {
        if r.kind == "direct" {
            return Ok(PageContext {
                names,
                read_to: r.peer_read,
                threads: HashMap::new(),
                pinned: Default::default(),
            });
        }
        let others: Vec<i64> = self
            .store
            .talk_members(r.id)?
            .into_iter()
            .filter(|m| m.user != self.me && !m.pending)
            .map(|m| m.read_seq)
            .collect();
        // A group's read point is the lowest of the others' (read by
        // everyone). Unknown members: none read.
        Ok(PageContext {
            names,
            read_to: others.iter().copied().min().unwrap_or(0),
            threads: HashMap::new(),
            pinned: Default::default(),
        })
    }

    fn numbered_view(
        &self,
        m: &TalkMessageRow,
        p: Option<&Payload>,
        fold: Option<&Fold>,
        ctx: &PageContext,
    ) -> Message {
        let own = m.sender == self.me;
        let mut body = match p {
            Some(p) => Body::of(m.kind as u8, p),
            None if self.waits_for_key(m) => Body::Waiting,
            None => Body::Unreadable,
        };
        let mut edited = false;
        if let Some(f) = fold {
            if f.deleted_by(m.sender) {
                body = Body::Deleted;
            } else if let Some(text) = f.edit_by(m.sender) {
                edited = true;
                body = match body {
                    Body::Text { .. } => Body::Text { text: text.to_string() },
                    other => other,
                };
            }
        }
        let reactions = fold.map(|f| f.reactions(self.me)).unwrap_or_default();
        if let Body::Poll { options, .. } = &mut body {
            count_votes(options, &reactions);
        }
        let status = if own && m.seq <= ctx.read_to { Status::Read } else { Status::Sent };
        let writer = Writer::of(m.sender, p);
        // A deleted message's card goes with its words.
        let preview = p.and_then(crate::payload::LinkCard::of).filter(|_| matches!(body, Body::Text { .. }));
        Message {
            key: m.client.clone(),
            seq: m.seq,
            room_id: m.room,
            sender_id: m.sender,
            sender_name: writer.name.unwrap_or_else(|| ctx.names.get(&m.sender).cloned().unwrap_or_default()),
            own,
            bot: writer.bot,
            guest: writer.guest,
            refused: writer.refused,
            sent_at_ms: m.at,
            can_delete_for_everyone: own && body != Body::Deleted,
            reply_to: p.and_then(|p| p.reply.as_ref()).map(|q| Quote {
                seq: q.seq,
                sender_name: q.from.clone(),
                // The quote was cut from the words as typed: shown without marks.
                text: crate::oneline::plain(&q.text),
            }),
            reactions,
            body,
            status,
            edited,
            preview,
            forwarded_from: p.and_then(|p| p.fwd.as_ref()).map(|f| f.from.clone()),
            replies: ctx.threads.get(&m.seq).map(|t| t.0).unwrap_or(0),
            thread_unread: ctx.threads.get(&m.seq).map(|t| t.1).unwrap_or(0),
            pinned: ctx.pinned.contains(&m.seq),
        }
    }

    pub(crate) fn waiting_view(&self, o: &TalkOutboxRow, ctx: &PageContext) -> Message {
        let p: Option<Payload> = self.open_local(&o.draft).ok().and_then(|d| serde_json::from_slice(&d).ok());
        Message {
            key: o.client.clone(),
            seq: 0,
            room_id: o.room,
            sender_id: self.me,
            sender_name: ctx.names.get(&self.me).cloned().unwrap_or_default(),
            own: true,
            bot: false,
            guest: false,
            refused: false,
            sent_at_ms: o.at,
            body: p.as_ref().map(|p| Body::of(o.kind as u8, p)).unwrap_or(Body::Unreadable),
            reply_to: p.as_ref().and_then(|p| p.reply.as_ref()).map(|q| Quote {
                seq: q.seq,
                sender_name: q.from.clone(),
                // The quote was cut from the words as typed: shown without marks.
                text: crate::oneline::plain(&q.text),
            }),
            reactions: Vec::new(),
            status: match &o.failed {
                Some(reason) => Status::Failed { reason: reason.clone() },
                None => Status::Sending,
            },
            edited: false,
            can_delete_for_everyone: false,
            replies: 0,
            thread_unread: 0,
            pinned: false,
            preview: p.as_ref().and_then(crate::payload::LinkCard::of),
            forwarded_from: p.as_ref().and_then(|p| p.fwd.as_ref()).map(|f| f.from.clone()),
        }
    }
}

/// Whether a message's own header says what its row says. A sealed
/// message's header is its sender's word, under their signature: room,
/// sender, generation, kind and reference must all be the row's. A
/// Standard room's has no signature, and names its room.
pub(crate) fn names_row(m: &TalkMessageRow) -> bool {
    if crate::plain::is_plain(&m.body) {
        return m.body.get(6..14).is_some_and(|b| b == m.room.to_be_bytes());
    }
    Head::parse(&m.body).is_ok_and(|h| {
        h.room == m.room as u64
            && h.sender == m.sender as u64
            && i64::from(h.generation) == m.generation
            && i64::from(h.kind) == m.kind
            && h.reference == m.reference as u64
    })
}

/// Who wrote a message, when that is not simply a member: a bot (the
/// Copilot, a webhook, an outgoing bot, a command) or a guest, and the
/// name to show for them.
struct Writer {
    /// The name the message carries; None: the member's own name.
    name: Option<String>,
    bot: bool,
    guest: bool,
    refused: bool,
}

impl Writer {
    /// Reads the writer from the header's sender and the payload. Names a
    /// payload carries (`botName`, `from`) are taken only from what the
    /// server wrote (sender 0) or a guest's message (below 0): Hearth
    /// refuses them in a member's message of a Standard room, and an
    /// Encrypted room's members could write anything, so a member's
    /// message is always shown under the member's own name. The Copilot's
    /// answer in an Encrypted room is sent by the asker's device and keeps
    /// its `bot` mark, as before.
    fn of(sender: i64, p: Option<&Payload>) -> Writer {
        let bot_kind = p.and_then(|p| p.bot.as_deref());
        let by_server = sender <= 0;
        let bot = bot_kind.is_some_and(|b| by_server || b == "copilot");
        let name = by_server
            .then(|| p.and_then(|p| p.bot_name.clone().or_else(|| p.from.clone())))
            .flatten()
            .filter(|n| !n.is_empty());
        Writer { name, bot, guest: sender < 0, refused: bot && p.and_then(|p| p.failed) == Some(true) }
    }
}

/// Counts a poll's votes: each option's keycap reaction (payload.rs,
/// poll_emoji), as folded from the message's reactions.
fn count_votes(options: &mut [crate::payload::PollOption], reactions: &[Reaction]) {
    for o in options.iter_mut().filter(|o| !o.emoji.is_empty()) {
        if let Some(r) = reactions.iter().find(|r| r.emoji == o.emoji) {
            o.votes = r.count;
            o.mine = r.mine;
        }
    }
}

/// Names and read points for one page.
pub(crate) struct PageContext {
    pub(crate) names: HashMap<i64, String>,
    read_to: i64,
    /// Threads by their root: (replies, unread). Empty for the chat list's
    /// one line, which shows neither threads nor pins.
    pub(crate) threads: HashMap<i64, (u32, u32)>,
    /// The seqs pinned in the chat.
    pub(crate) pinned: std::collections::HashSet<i64>,
}

/// What names one message, folded in seq order (oldest first): the
/// newest state of each person's reaction per emoji, the sender's edits
/// and deletion. Only the message's own sender may edit or delete it.
#[derive(Default)]
struct Fold {
    /// (user, emoji) -> given; later ones replace earlier ones.
    reacts: Vec<((i64, String), bool)>,
    edits: Vec<(i64, String)>,
    deletes: Vec<i64>,
}

impl Fold {
    fn take(&mut self, m: &TalkMessageRow, p: Option<&Payload>) {
        let Some(p) = p else { return };
        match m.kind as u8 {
            kind::REACTION => {
                if let Some(e) = &p.emoji {
                    let k = (m.sender, e.clone());
                    self.reacts.retain(|(x, _)| x != &k);
                    self.reacts.push((k, p.on.unwrap_or(true)));
                }
            }
            kind::EDIT => self.edits.push((m.sender, p.text.clone().unwrap_or_default())),
            kind::DELETE => self.deletes.push(m.sender),
            _ => {}
        }
    }

    fn deleted_by(&self, sender: i64) -> bool {
        self.deletes.contains(&sender)
    }

    fn edit_by(&self, sender: i64) -> Option<&str> {
        self.edits.iter().rev().find(|(u, _)| *u == sender).map(|(_, t)| t.as_str())
    }

    /// The reactions given, by emoji in the order first given.
    fn reactions(&self, me: i64) -> Vec<Reaction> {
        let mut out: Vec<Reaction> = Vec::new();
        for ((user, emoji), on) in &self.reacts {
            if !on {
                continue;
            }
            match out.iter_mut().find(|r| &r.emoji == emoji) {
                Some(r) => {
                    r.count += 1;
                    r.mine |= *user == me;
                }
                None => out.push(Reaction { emoji: emoji.clone(), count: 1, mine: *user == me }),
            }
        }
        out
    }
}

/// The people one has more than one direct chat with (a Standard and an
/// Encrypted one): their chats are told apart in the list.
fn twin_peers(rows: &[TalkRoomRow]) -> HashSet<i64> {
    let mut seen = HashSet::new();
    let mut twins = HashSet::new();
    for r in rows.iter().filter(|r| r.kind == "direct" && r.peer != 0) {
        if !seen.insert(r.peer) {
            twins.insert(r.peer);
        }
    }
    twins
}
