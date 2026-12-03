//! What the apps draw, read from the store: the chat list and a chat's
//! messages, opened in the core and folded (reactions, edits and
//! deletions into the message they name; the ticks from the read points).
//! Everything here is synchronous and reads only the device: the budgets
//! (docs/plans/talk-core.md, section 8) are measured on these calls.

use crate::payload::{Body, Kind, Payload};
use crate::{Opened, Result, Talk};
use hearth_core_store::{TalkMessageRow, TalkOutboxRow, TalkRoomRow};
use hearth_crypt::talk::kind;
use std::collections::HashMap;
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
}

/// A quoted message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Quote {
    /// Its seq.
    pub seq: i64,
    /// Who wrote it.
    pub sender_name: String,
    /// The start of its words.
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
    /// Their name.
    pub sender_name: String,
    /// One's own.
    pub own: bool,
    /// The Copilot's answer.
    pub bot: bool,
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
}

impl Talk {
    /// Opens a numbered message (once per process; then from memory).
    pub(crate) fn open_row(&self, m: &TalkMessageRow) -> Arc<Opened> {
        if let Some(o) = self.lock_opened().get(&(m.room, m.seq)) {
            return o.clone();
        }
        let payload = self.with_ring(|r| Ok(r.open(&m.body)?)).ok().and_then(|(_, p)| serde_json::from_slice(&p).ok());
        let mut opened = Opened { payload };
        // A call's key leaves the payload here: it is only ever handed to
        // LiveKit (calls.rs), never drawn or kept beside the message.
        if let Some(p) = opened.payload.as_mut()
            && let Some(key) = p.key.take()
        {
            self.remember_call_key(m.room, m.seq, &key, p);
        }
        let opened = Arc::new(opened);
        self.lock_opened().insert((m.room, m.seq), opened.clone());
        opened
    }

    /// The chat list: pinned first, then the newest.
    pub fn rooms(&self) -> Result<Vec<Room>> {
        let people = self.people_map()?;
        self.store.talk_rooms()?.iter().map(|r| self.room_view(r, &people)).collect()
    }

    /// One room.
    pub fn room(&self, id: i64) -> Result<Option<Room>> {
        let people = self.people_map()?;
        self.store.talk_room(id)?.map(|r| self.room_view(&r, &people)).transpose()
    }

    /// The rooms whose name (or other person's name) has `query` in it,
    /// ignoring case.
    pub fn search_rooms(&self, query: &str) -> Result<Vec<Room>> {
        let q = query.to_lowercase();
        Ok(self.rooms()?.into_iter().filter(|r| r.name.to_lowercase().contains(&q)).collect())
    }

    /// Unread written messages in every room not muted (the badge).
    pub fn unread_total(&self) -> Result<u32> {
        Ok(self.store.talk_rooms()?.iter().filter(|r| !r.muted).map(|r| r.unread.max(0) as u32).sum())
    }

    fn people_map(&self) -> Result<HashMap<i64, hearth_core_store::TalkPersonRow>> {
        Ok(self.store.talk_people()?.into_iter().map(|p| (p.user, p)).collect())
    }

    fn room_view(&self, r: &TalkRoomRow, people: &HashMap<i64, hearth_core_store::TalkPersonRow>) -> Result<Room> {
        let kind = match r.kind.as_str() {
            "direct" => RoomKind::Direct,
            "self" => RoomKind::Own,
            _ => RoomKind::Group,
        };
        let peer = people.get(&r.peer).filter(|_| r.peer != 0);
        let name = match (kind, peer, r.name.is_empty()) {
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
            sender_name: (kind == RoomKind::Group && !m.own)
                .then(|| people.get(&m.sender_id).map(|p| p.name.clone()).unwrap_or_default()),
            own: m.own,
            kind: m.body.kind(),
            text: m.body.line(),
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
        let mut rows = self.store.talk_lines(room, before_seq, limit)?;
        rows.reverse();
        let refs = self.store.talk_refs(room, &rows.iter().map(|m| m.seq).collect::<Vec<_>>())?;
        let mut folds: HashMap<i64, Fold> = HashMap::new();
        for x in &refs {
            let o = self.open_row(x);
            folds.entry(x.reference).or_default().take(x, o.payload.as_ref());
        }
        let mut out: Vec<Message> = rows
            .iter()
            .map(|m| {
                let o = self.open_row(m);
                self.numbered_view(m, o.payload.as_ref(), folds.get(&m.seq), ctx)
            })
            .collect();
        if before_seq.is_none() {
            let waiting = self.store.talk_outbox(Some(room))?;
            let skip = waiting.len().saturating_sub(limit as usize);
            out.extend(
                waiting.iter().skip(skip).filter(|o| o.kind == kind::MESSAGE as i64).map(|o| self.waiting_view(o, ctx)),
            );
            if out.len() > limit as usize {
                out.drain(..out.len() - limit as usize);
            }
        }
        Ok(out)
    }

    /// One message by its key, as the page would show it.
    pub fn message(&self, room: i64, key: &str) -> Result<Option<Message>> {
        if let Some(o) = self.store.talk_outbox_one(key)? {
            let ctx = self.page_context(room)?;
            return Ok(Some(self.waiting_view(&o, &ctx)));
        }
        let Some(m) = self.store.talk_message_by_client(room, key)? else { return Ok(None) };
        Ok(self.messages(room, Some(m.seq + 1), 1)?.into_iter().next())
    }

    /// What every message of a page needs: names and read points.
    fn page_context(&self, room: i64) -> Result<PageContext> {
        let r = self.store.talk_room(room)?.unwrap_or_default();
        let names = self.people_map()?.into_iter().map(|(k, v)| (k, v.name)).collect();
        self.read_context(&r, names)
    }

    /// A page's context from the room and names already read. A group's
    /// read points are read only for a group.
    fn read_context(&self, r: &TalkRoomRow, names: HashMap<i64, String>) -> Result<PageContext> {
        if r.kind == "direct" {
            return Ok(PageContext { names, read_to: r.peer_read });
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
        Ok(PageContext { names, read_to: others.iter().copied().min().unwrap_or(0) })
    }

    fn numbered_view(
        &self,
        m: &TalkMessageRow,
        p: Option<&Payload>,
        fold: Option<&Fold>,
        ctx: &PageContext,
    ) -> Message {
        let own = m.sender == self.me;
        let mut body = p.map(|p| Body::of(m.kind as u8, p)).unwrap_or(Body::Unreadable);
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
        let status = if own && m.seq <= ctx.read_to { Status::Read } else { Status::Sent };
        Message {
            key: m.client.clone(),
            seq: m.seq,
            room_id: m.room,
            sender_id: m.sender,
            sender_name: ctx.names.get(&m.sender).cloned().unwrap_or_default(),
            own,
            bot: p.and_then(|p| p.bot.as_deref()) == Some("copilot"),
            sent_at_ms: m.at,
            can_delete_for_everyone: own && body != Body::Deleted,
            reply_to: p.and_then(|p| p.reply.as_ref()).map(|q| Quote {
                seq: q.seq,
                sender_name: q.from.clone(),
                text: q.text.clone(),
            }),
            reactions: fold.map(|f| f.reactions(self.me)).unwrap_or_default(),
            body,
            status,
            edited,
        }
    }

    fn waiting_view(&self, o: &TalkOutboxRow, ctx: &PageContext) -> Message {
        let p: Option<Payload> = self.open_local(&o.draft).ok().and_then(|d| serde_json::from_slice(&d).ok());
        Message {
            key: o.client.clone(),
            seq: 0,
            room_id: o.room,
            sender_id: self.me,
            sender_name: ctx.names.get(&self.me).cloned().unwrap_or_default(),
            own: true,
            bot: false,
            sent_at_ms: o.at,
            body: p.as_ref().map(|p| Body::of(o.kind as u8, p)).unwrap_or(Body::Unreadable),
            reply_to: p.as_ref().and_then(|p| p.reply.as_ref()).map(|q| Quote {
                seq: q.seq,
                sender_name: q.from.clone(),
                text: q.text.clone(),
            }),
            reactions: Vec::new(),
            status: match &o.failed {
                Some(reason) => Status::Failed { reason: reason.clone() },
                None => Status::Sending,
            },
            edited: false,
            can_delete_for_everyone: false,
        }
    }
}

/// Names and read points for one page.
struct PageContext {
    names: HashMap<i64, String>,
    read_to: i64,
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
