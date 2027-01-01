//! Talk's rows (docs/plans/talk-core.md, section 3): rooms, members,
//! people, messages as Hearth sends them (sealed), room keys sealed under
//! the device key, people's signing keys and the outbox. Nothing here is
//! clear text of a chat; hearth-core-talk opens what it reads.
//!
//! Messages are immutable once numbered, so they are inserted and never
//! replaced; what changes a message (an edit, a deletion, a reaction) is a
//! message of its own that names it (`ref`), read beside a page by
//! [`Store::talk_refs`].

use super::{Error, Store};
use rusqlite::{OptionalExtension, params, params_from_iter};

/// A room as the chat list keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TalkRoomRow {
    /// Hearth's room id.
    pub id: i64,
    /// `direct`, `group` or `self`.
    pub kind: String,
    /// The room's name (a direct chat's: the other person's).
    pub name: String,
    /// The current key generation (0: none made yet).
    pub generation: i64,
    /// The next message must make a new generation (someone left).
    pub rotate: bool,
    /// Pinned (Hearth's favourite).
    pub favourite: bool,
    /// Muted by the person (Hearth keeps it: every device of theirs).
    pub muted: bool,
    /// Written messages not read.
    pub unread: i64,
    /// Written, top-level messages so far. Older caches have no total.
    pub msgs: Option<i64>,
    /// The person's read point.
    pub read_seq: i64,
    /// The newest message's seq.
    pub last_seq: i64,
    /// The newest message's time (Unix ms), the list's order.
    pub last_at: i64,
    /// A direct chat's other person (0 for none).
    pub peer: i64,
    /// A direct chat's other person's read point.
    pub peer_read: i64,
    /// The room's picture version (0: none).
    pub picture: i64,
    /// How many members.
    pub members: i64,
    /// The running call as Hearth's JSON, if any.
    pub call: Option<String>,
    /// People can join by themselves (open, or a link): new generations
    /// get a sealed copy.
    pub joinable: bool,
    /// A Standard room (the server reads it; messages unsealed, no key
    /// generations), not an Encrypted one. Fixed when the room is made.
    pub standard: bool,
    /// The Copilot is in the room (its switch, as Hearth lists it).
    pub copilot: bool,
    /// The person's messages to send later in the room.
    pub scheduled: i64,
    /// One of them waits to be sealed again (the keys moved on).
    pub scheduled_stale: bool,
    /// The person owns the group.
    pub owner: bool,
}

/// One member of a room.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TalkMemberRow {
    /// The user.
    pub user: i64,
    /// Their read point.
    pub read_seq: i64,
    /// Waiting for keys.
    pub pending: bool,
}

/// A person met in Talk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TalkPersonRow {
    /// The user.
    pub user: i64,
    /// The name to show.
    pub name: String,
    /// The username.
    pub username: String,
    /// Online now.
    pub online: bool,
}

/// A message as Hearth numbered it, sealed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TalkMessageRow {
    /// The room.
    pub room: i64,
    /// Hearth's sequence number in the room.
    pub seq: i64,
    /// Who sent it.
    pub sender: i64,
    /// 1 message, 2 edit, 3 delete, 4 reaction, 5 notice.
    pub kind: i64,
    /// The message it is about (or a thread's root), 0 for none.
    pub reference: i64,
    /// The room key generation it is sealed in.
    pub generation: i64,
    /// When Hearth took it, Unix ms.
    pub at: i64,
    /// The sender's client id, hex: the message's stable key.
    pub client: String,
    /// The sealed message.
    pub body: Vec<u8>,
    /// Deleted for me.
    pub hidden: bool,
}

/// A pinned message of a room: who pinned it and when, and the message
/// as Hearth stores it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TalkPinRow {
    /// Who pinned it.
    pub pinned_by: i64,
    /// When, Unix ms.
    pub pinned_at: i64,
    /// The message.
    pub message: TalkMessageRow,
}

/// A thread's count as Hearth last said it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TalkThreadRow {
    /// The root's seq.
    pub root: i64,
    /// Its replies.
    pub replies: i64,
    /// Those the person has not read.
    pub unread: i64,
}

/// A send not yet numbered by Hearth.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TalkOutboxRow {
    /// The client id, hex.
    pub client: String,
    /// The room.
    pub room: i64,
    /// The message's kind.
    pub kind: i64,
    /// Its reference.
    pub reference: i64,
    /// When it was written, Unix ms (the order sends go in).
    pub at: i64,
    /// The payload sealed under the device key (sealed in the room's key
    /// when posted).
    pub draft: Vec<u8>,
    /// The sealed staging file to upload first.
    pub file: Option<String>,
    /// The chat details' section it is listed in (`media`, `file`,
    /// `voice`, or empty).
    pub media: String,
    /// Why Hearth refused it; None while it is still to go.
    pub failed: Option<String>,
}

const ROOM_COLS: &str = "id, kind, name, gen, rotate, favourite, muted, unread, read_seq, last_seq, last_at, peer, \
    peer_read, picture, members, call, joinable, standard, copilot, scheduled, scheduled_stale, msgs, owner";

fn room_of(r: &rusqlite::Row<'_>) -> rusqlite::Result<TalkRoomRow> {
    Ok(TalkRoomRow {
        id: r.get(0)?,
        kind: r.get(1)?,
        name: r.get(2)?,
        generation: r.get(3)?,
        rotate: r.get(4)?,
        favourite: r.get(5)?,
        muted: r.get(6)?,
        unread: r.get(7)?,
        read_seq: r.get(8)?,
        last_seq: r.get(9)?,
        last_at: r.get(10)?,
        peer: r.get(11)?,
        peer_read: r.get(12)?,
        picture: r.get(13)?,
        members: r.get(14)?,
        call: r.get(15)?,
        joinable: r.get(16)?,
        standard: r.get(17)?,
        copilot: r.get(18)?,
        scheduled: r.get(19)?,
        scheduled_stale: r.get(20)?,
        msgs: r.get(21)?,
        owner: r.get(22)?,
    })
}

const MSG_COLS: &str = "room, seq, sender, kind, ref, gen, at, client, body, hidden";

fn message_of(r: &rusqlite::Row<'_>) -> rusqlite::Result<TalkMessageRow> {
    Ok(TalkMessageRow {
        room: r.get(0)?,
        seq: r.get(1)?,
        sender: r.get(2)?,
        kind: r.get(3)?,
        reference: r.get(4)?,
        generation: r.get(5)?,
        at: r.get(6)?,
        client: r.get(7)?,
        body: r.get(8)?,
        hidden: r.get(9)?,
    })
}

const OUTBOX_COLS: &str = "client, room, kind, ref, at, draft, file, media, failed";

fn outbox_of(r: &rusqlite::Row<'_>) -> rusqlite::Result<TalkOutboxRow> {
    Ok(TalkOutboxRow {
        client: r.get(0)?,
        room: r.get(1)?,
        kind: r.get(2)?,
        reference: r.get(3)?,
        at: r.get(4)?,
        draft: r.get(5)?,
        file: r.get(6)?,
        media: r.get(7)?,
        failed: r.get(8)?,
    })
}

impl Store {
    // ---------------------------------------------------------------- rooms

    /// Replaces the rooms with Hearth's list (each person's mute included:
    /// Hearth keeps it); rooms no longer listed go with their messages.
    ///
    /// A room's kind never changes, so it is not taken anew from each list
    /// (Hearth's docs/talk-format.md, "A room's kind on the device"): one
    /// first seen as Encrypted, or whose keys are held, stays Encrypted.
    pub fn put_talk_rooms(&self, rooms: &[TalkRoomRow], me: i64) -> Result<(), Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute_batch("CREATE TEMP TABLE IF NOT EXISTS talk_seen (id INTEGER PRIMARY KEY); DELETE FROM talk_seen;")?;
        {
            let mut up = tx.prepare_cached(
                "INSERT INTO talk_rooms (id, kind, name, gen, rotate, favourite, unread, read_seq, last_seq, last_at, \
                 peer, peer_read, picture, members, call, joinable, standard, muted, copilot, scheduled, scheduled_stale, msgs, owner) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17 AND NOT EXISTS (SELECT 1 FROM talk_room_keys WHERE room = ?1), ?18, ?19, ?20, ?21, ?22, ?23) \
                 ON CONFLICT (id) DO UPDATE SET kind = excluded.kind, name = excluded.name, gen = excluded.gen, \
                 rotate = excluded.rotate, favourite = excluded.favourite, unread = excluded.unread, \
                 read_seq = excluded.read_seq, last_seq = excluded.last_seq, last_at = max(last_at, excluded.last_at), \
                 peer = excluded.peer, peer_read = max(peer_read, excluded.peer_read), picture = excluded.picture, \
                 members = excluded.members, call = excluded.call, joinable = excluded.joinable, \
                 muted = excluded.muted, copilot = excluded.copilot, \
                 scheduled = excluded.scheduled, scheduled_stale = excluded.scheduled_stale, msgs = excluded.msgs, \
                 owner = excluded.owner",
            )?;
            let mut seen = tx.prepare_cached("INSERT OR IGNORE INTO talk_seen (id) VALUES (?1)")?;
            let mut ahead = tx.prepare_cached(
                "SELECT last_seq, read_seq, unread, msgs FROM talk_rooms WHERE id = ?1 AND (last_seq > ?2 OR read_seq > ?3)",
            )?;
            for r in rooms {
                // A receipt or message can overtake a list request. Keep
                // the unread count from the newer end of the chat and
                // apply the furthest confirmed receipt to that version.
                let mut last = r.last_seq;
                let mut read = r.read_seq;
                let mut unread = r.unread;
                let mut msgs = r.msgs;
                let mut confirmed = read;
                if let Some((end, through, count, total)) = ahead
                    .query_row(params![r.id, last, read], |row| {
                        Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get::<_, Option<i64>>(3)?))
                    })
                    .optional()?
                {
                    confirmed = read.max(through);
                    let covered = if confirmed == read { msgs.map(|n| n - unread) } else { total.map(|n| n - count) };
                    if end >= last {
                        if end > last || total.is_some() {
                            msgs = total;
                        }
                        (last, read, unread) = (end, through, count);
                    }
                    // Across sparse pages, exact totals from the newer
                    // receipt and the newer end still give the remainder.
                    if confirmed > read
                        && let (Some(n), Some(seen)) = (msgs, covered)
                    {
                        unread = (n - seen).max(0);
                        read = confirmed;
                    }
                }
                up.execute(params![
                    r.id,
                    r.kind,
                    r.name,
                    r.generation,
                    r.rotate,
                    r.favourite,
                    unread,
                    read,
                    last,
                    r.last_at,
                    r.peer,
                    r.peer_read,
                    r.picture,
                    r.members,
                    r.call,
                    r.joinable,
                    r.standard,
                    r.muted,
                    r.copilot,
                    r.scheduled,
                    r.scheduled_stale,
                    msgs,
                    r.owner
                ])?;
                if confirmed > read {
                    Self::apply_talk_read(&tx, r.id, confirmed, me)?;
                }
                seen.execute([r.id])?;
            }
        }
        for table in ["talk_messages", "talk_members", "talk_outbox", "talk_pins", "talk_threads", "talk_removed"] {
            tx.execute(&format!("DELETE FROM {table} WHERE room NOT IN (SELECT id FROM talk_seen)"), [])?;
        }
        tx.execute("DELETE FROM talk_rooms WHERE id NOT IN (SELECT id FROM talk_seen)", [])?;
        tx.commit()?;
        Ok(())
    }

    /// Writes one room as Hearth now has it (an event's room, a sync of
    /// one), its mute included (Hearth keeps it per person).
    pub fn put_talk_room(&self, r: &TalkRoomRow) -> Result<(), Error> {
        self.conn().execute(
            "INSERT INTO talk_rooms (id, kind, name, gen, rotate, favourite, unread, read_seq, last_seq, last_at, \
             peer, peer_read, picture, members, call, joinable, standard, muted, copilot, scheduled, scheduled_stale, msgs, owner) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17 AND NOT EXISTS (SELECT 1 FROM talk_room_keys WHERE room = ?1), ?18, ?19, ?20, ?21, ?22, ?23) \
             ON CONFLICT (id) DO UPDATE SET kind = excluded.kind, name = excluded.name, gen = excluded.gen, \
             rotate = excluded.rotate, favourite = excluded.favourite, unread = excluded.unread, \
             read_seq = excluded.read_seq, last_seq = excluded.last_seq, last_at = excluded.last_at, \
             peer = excluded.peer, peer_read = excluded.peer_read, picture = excluded.picture, \
             members = excluded.members, call = excluded.call, joinable = excluded.joinable, \
             muted = excluded.muted, copilot = excluded.copilot, \
                 scheduled = excluded.scheduled, scheduled_stale = excluded.scheduled_stale, msgs = excluded.msgs, \
                 owner = excluded.owner",
            params![
                r.id,
                r.kind,
                r.name,
                r.generation,
                r.rotate,
                r.favourite,
                r.unread,
                r.read_seq,
                r.last_seq,
                r.last_at,
                r.peer,
                r.peer_read,
                r.picture,
                r.members,
                r.call,
                r.joinable,
                r.standard,
                r.muted,
                r.copilot,
                r.scheduled,
                r.scheduled_stale,
                r.msgs,
                r.owner
            ],
        )?;
        Ok(())
    }

    /// The rooms in the list's order: pinned first, then the newest.
    pub fn talk_rooms(&self) -> Result<Vec<TalkRoomRow>, Error> {
        let conn = self.conn();
        let mut st =
            conn.prepare_cached(&format!("SELECT {ROOM_COLS} FROM talk_rooms ORDER BY favourite DESC, last_at DESC"))?;
        let rows = st.query_map([], room_of)?.collect::<Result<_, _>>()?;
        Ok(rows)
    }

    /// One room.
    pub fn talk_room(&self, id: i64) -> Result<Option<TalkRoomRow>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(&format!("SELECT {ROOM_COLS} FROM talk_rooms WHERE id = ?1"))?;
        Ok(st.query_row([id], room_of).optional()?)
    }

    /// A top-level written message. The absolute total includes any
    /// messages still on their way, so an older or repeated event adds
    /// nothing. Sending a message also reads through it on Hearth.
    /// At the read point, a delayed total can correct an estimate made
    /// from an HTTP send or read response that carried only the sequence.
    pub fn talk_room_arrived(&self, room: i64, seq: i64, at: i64, incoming: bool, n: Option<i64>) -> Result<(), Error> {
        self.conn().execute(
            "UPDATE talk_rooms SET last_seq = max(last_seq, ?2), last_at = max(last_at, ?3), \
             msgs = CASE WHEN ?2 < max(last_seq, read_seq) THEN msgs WHEN ?5 IS NOT NULL THEN ?5 \
                         WHEN ?2 > max(last_seq, read_seq) THEN msgs + 1 ELSE msgs END, \
             unread = CASE \
                 WHEN ?2 = read_seq AND ?2 < last_seq AND ?5 IS NOT NULL AND msgs IS NOT NULL THEN max(0, msgs - ?5) \
                 WHEN ?2 <= read_seq THEN unread \
                 WHEN NOT ?4 AND ?2 >= last_seq THEN 0 \
                 WHEN NOT ?4 AND ?5 IS NOT NULL AND msgs IS NOT NULL THEN max(0, msgs - ?5) \
                 WHEN NOT ?4 OR ?2 <= last_seq THEN unread \
                 WHEN ?5 IS NOT NULL AND msgs IS NOT NULL THEN unread + max(0, ?5 - msgs) \
                 WHEN ?5 IS NOT NULL AND read_seq = 0 THEN ?5 ELSE unread + 1 END, \
             read_seq = CASE WHEN NOT ?4 AND (?2 >= last_seq OR (?5 IS NOT NULL AND msgs IS NOT NULL)) \
                 THEN max(read_seq, ?2) ELSE read_seq END WHERE id = ?1",
            params![room, seq, at, incoming, n],
        )?;
        Ok(())
    }

    /// Advance once, whether the stream or the HTTP reply arrives first.
    /// Only incoming, top-level written messages count. A page may omit
    /// older history, so also bound the remainder by the possible messages
    /// after the receipt, leaving unknown newer sequences unread.
    /// Returns true only if a gap leaves the count uncertain and the
    /// caller should refresh it from the room list.
    pub fn confirm_talk_read(&self, room: i64, seq: i64, me: i64, n: Option<i64>) -> Result<bool, Error> {
        let conn = self.conn();
        // A read event knows how many written messages it covers.
        // Even when HTTP got here first it can refine a partial count.
        if let Some(n) = n
            && conn.execute(
                "UPDATE talk_rooms SET read_seq = ?2, \
                 unread = CASE WHEN last_seq <= ?2 THEN 0 ELSE max(0, msgs - ?3 - (SELECT count(*) FROM talk_messages \
                     WHERE room = ?1 AND seq > ?2 AND kind = 1 AND ref = 0 AND sender <> ?4 AND hidden = 1)) END, \
                 msgs = CASE WHEN last_seq <= ?2 THEN ?3 ELSE msgs END \
                 WHERE id = ?1 AND read_seq <= ?2 AND (last_seq <= ?2 OR msgs IS NOT NULL)",
                params![room, seq, n, me],
            )? > 0
        {
            return Ok(false);
        }
        let remaining = Self::apply_talk_read(&conn, room, seq, me)?;
        if remaining == 0 {
            return Ok(false);
        }
        let known: i64 = conn.query_row(
            "SELECT count(*) FROM talk_messages WHERE room = ?1 AND seq > ?2 \
             AND seq <= (SELECT last_seq FROM talk_rooms WHERE id = ?1) AND kind = 1 AND ref = 0 AND sender <> ?3 AND hidden = 0",
            params![room, seq, me],
            |r| r.get(0),
        )?;
        Ok(remaining > known)
    }

    fn apply_talk_read(conn: &rusqlite::Connection, room: i64, seq: i64, me: i64) -> Result<i64, Error> {
        Ok(conn
            .query_row(
                "UPDATE talk_rooms SET read_seq = ?2, \
             msgs = CASE WHEN ?2 > last_seq THEN NULL ELSE msgs END, \
             unread = CASE WHEN last_seq <= ?2 OR unread = 0 THEN 0 ELSE max(0, min( \
                 unread - (SELECT count(*) FROM talk_messages WHERE room = ?1 \
                     AND seq > talk_rooms.read_seq AND seq <= ?2 AND kind = 1 AND ref = 0 AND sender <> ?3 AND hidden = 0), \
                 last_seq - ?2 - (SELECT count(*) FROM talk_messages WHERE room = ?1 \
                     AND seq > ?2 AND seq <= talk_rooms.last_seq AND (kind <> 1 OR ref <> 0 OR sender = ?3 OR hidden = 1)) \
             )) END WHERE id = ?1 AND (read_seq < ?2 OR (read_seq = ?2 AND last_seq = ?2 AND unread > 0)) RETURNING unread",
                params![room, seq, me],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or(0))
    }

    /// A direct chat's other person read to `seq`.
    pub fn set_talk_peer_read(&self, room: i64, seq: i64) -> Result<(), Error> {
        self.conn()
            .execute("UPDATE talk_rooms SET peer_read = max(peer_read, ?2) WHERE id = ?1", params![room, seq])?;
        Ok(())
    }

    /// Scheduling changes just the count, never an older copy of a room's cursors.
    pub fn change_talk_scheduled(&self, room: i64, by: i64) -> Result<bool, Error> {
        Ok(self
            .conn()
            .execute("UPDATE talk_rooms SET scheduled = max(0, scheduled + ?2) WHERE id = ?1", params![room, by])?
            > 0)
    }

    /// Pinned or not.
    pub fn set_talk_favourite(&self, room: i64, on: bool) -> Result<(), Error> {
        self.conn().execute("UPDATE talk_rooms SET favourite = ?2 WHERE id = ?1", params![room, on])?;
        Ok(())
    }

    /// Muted on this device or not.
    pub fn set_talk_muted(&self, room: i64, on: bool) -> Result<(), Error> {
        self.conn().execute("UPDATE talk_rooms SET muted = ?2 WHERE id = ?1", params![room, on])?;
        Ok(())
    }

    /// The room's key generation moved on (a send made one).
    pub fn set_talk_gen(&self, room: i64, generation: i64) -> Result<(), Error> {
        self.conn().execute(
            "UPDATE talk_rooms SET gen = max(gen, ?2), rotate = 0 WHERE id = ?1 AND gen <= ?2",
            params![room, generation],
        )?;
        Ok(())
    }

    /// The room's running call (Hearth's JSON) or none.
    pub fn set_talk_call(&self, room: i64, call: Option<&str>) -> Result<(), Error> {
        self.conn().execute("UPDATE talk_rooms SET call = ?2 WHERE id = ?1", params![room, call])?;
        Ok(())
    }

    // -------------------------------------------------------------- members

    /// Replaces a room's members.
    pub fn put_talk_members(&self, room: i64, members: &[TalkMemberRow]) -> Result<(), Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM talk_members WHERE room = ?1", [room])?;
        {
            let mut st =
                tx.prepare_cached("INSERT INTO talk_members (room, user, read_seq, pending) VALUES (?1, ?2, ?3, ?4)")?;
            for m in members {
                st.execute(params![room, m.user, m.read_seq, m.pending])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// A room's members.
    pub fn talk_members(&self, room: i64) -> Result<Vec<TalkMemberRow>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached("SELECT user, read_seq, pending FROM talk_members WHERE room = ?1")?;
        let rows = st
            .query_map([room], |r| Ok(TalkMemberRow { user: r.get(0)?, read_seq: r.get(1)?, pending: r.get(2)? }))?
            .collect::<Result<_, _>>()?;
        Ok(rows)
    }

    /// A member's read point moved on.
    pub fn set_talk_member_read(&self, room: i64, user: i64, seq: i64) -> Result<(), Error> {
        self.conn().execute(
            "UPDATE talk_members SET read_seq = max(read_seq, ?3) WHERE room = ?1 AND user = ?2 AND pending = 0",
            params![room, user, seq],
        )?;
        Ok(())
    }

    // --------------------------------------------------------------- people

    /// Writes people's names (presence kept unless given anew).
    pub fn put_talk_people(&self, people: &[TalkPersonRow]) -> Result<(), Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        {
            let mut st = tx.prepare_cached(
                "INSERT INTO talk_people (user, name, username, online) VALUES (?1, ?2, ?3, ?4) \
                 ON CONFLICT (user) DO UPDATE SET name = excluded.name, username = excluded.username",
            )?;
            for p in people {
                st.execute(params![p.user, p.name, p.username, p.online])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Every person met.
    pub fn talk_people(&self) -> Result<Vec<TalkPersonRow>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached("SELECT user, name, username, online FROM talk_people")?;
        let rows = st
            .query_map([], |r| {
                Ok(TalkPersonRow { user: r.get(0)?, name: r.get(1)?, username: r.get(2)?, online: r.get(3)? })
            })?
            .collect::<Result<_, _>>()?;
        Ok(rows)
    }

    /// Someone came online or went away.
    pub fn set_talk_online(&self, user: i64, online: bool) -> Result<(), Error> {
        self.conn().execute("UPDATE talk_people SET online = ?2 WHERE user = ?1", params![user, online])?;
        Ok(())
    }

    // ------------------------------------------------------------- messages

    /// Keeps numbered messages (ones already held are left as they are).
    pub fn put_talk_messages(&self, rows: &[TalkMessageRow]) -> Result<(), Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        {
            let mut st = tx.prepare_cached(
                "INSERT OR IGNORE INTO talk_messages (room, seq, sender, kind, ref, gen, at, client, body, hidden) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, \
                     EXISTS (SELECT 1 FROM talk_removed WHERE room = ?1 AND seq = ?2))",
            )?;
            for m in rows {
                st.execute(params![
                    m.room,
                    m.seq,
                    m.sender,
                    m.kind,
                    m.reference,
                    m.generation,
                    m.at,
                    m.client,
                    m.body
                ])?;
            }
            // A send of this device numbered: it leaves the outbox in the
            // same transaction, so it is never shown twice.
            let mut out = tx.prepare_cached("DELETE FROM talk_outbox WHERE client = ?1 AND room = ?2")?;
            for m in rows {
                out.execute(params![m.client, m.room])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// A page of a room's lines (written messages and notices), newest
    /// first, before `before` (None: the newest).
    pub fn talk_lines(&self, room: i64, before: Option<i64>, limit: u32) -> Result<Vec<TalkMessageRow>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(&format!(
            "SELECT {MSG_COLS} FROM talk_messages INDEXED BY talk_messages_lines \
             WHERE room = ?1 AND seq < ?2 AND kind IN (1, 5) AND ref = 0 AND hidden = 0 ORDER BY seq DESC LIMIT ?3"
        ))?;
        let rows =
            st.query_map(params![room, before.unwrap_or(i64::MAX), limit], message_of)?.collect::<Result<_, _>>()?;
        Ok(rows)
    }

    /// The edits, deletions and reactions naming any of `seqs`, oldest first.
    pub fn talk_refs(&self, room: i64, seqs: &[i64]) -> Result<Vec<TalkMessageRow>, Error> {
        if seqs.is_empty() {
            return Ok(Vec::new());
        }
        let conn = self.conn();
        let marks = vec!["?"; seqs.len()].join(",");
        let mut st = conn.prepare(&format!(
            "SELECT {MSG_COLS} FROM talk_messages INDEXED BY talk_messages_by_ref \
             WHERE room = {room} AND kind IN (2, 3, 4) AND ref IN ({marks}) ORDER BY seq"
        ))?;
        let rows = st.query_map(params_from_iter(seqs), message_of)?.collect::<Result<_, _>>()?;
        Ok(rows)
    }

    /// One message by its seq.
    pub fn talk_message(&self, room: i64, seq: i64) -> Result<Option<TalkMessageRow>, Error> {
        let conn = self.conn();
        let mut st =
            conn.prepare_cached(&format!("SELECT {MSG_COLS} FROM talk_messages WHERE room = ?1 AND seq = ?2"))?;
        Ok(st.query_row([room, seq], message_of).optional()?)
    }

    /// One message by its client id.
    pub fn talk_message_by_client(&self, room: i64, client: &str) -> Result<Option<TalkMessageRow>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(&format!(
            "SELECT {MSG_COLS} FROM talk_messages WHERE client = ?2 AND room = ?1 ORDER BY seq LIMIT 1"
        ))?;
        Ok(st.query_row(params![room, client], message_of).optional()?)
    }

    /// The newest seq held for a room (0: none).
    pub fn talk_max_seq(&self, room: i64) -> Result<i64, Error> {
        Ok(self
            .conn()
            .query_row("SELECT coalesce(max(seq), 0) FROM talk_messages WHERE room = ?1", [room], |r| r.get(0))?)
    }

    /// The oldest line held for a room (None: none).
    pub fn talk_min_line(&self, room: i64) -> Result<Option<i64>, Error> {
        Ok(self.conn().query_row(
            "SELECT min(seq) FROM talk_messages WHERE room = ?1 AND kind IN (1, 5) AND ref = 0",
            [room],
            |r| r.get(0),
        )?)
    }

    /// A thread's root and its written replies, oldest first (deleted for
    /// me left out).
    pub fn talk_thread_lines(&self, room: i64, root: i64) -> Result<Vec<TalkMessageRow>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(&format!(
            "SELECT {MSG_COLS} FROM talk_messages WHERE room = ?1 AND seq = ?2 AND hidden = 0 \
             UNION ALL SELECT {MSG_COLS} FROM talk_messages INDEXED BY talk_messages_replies \
             WHERE room = ?1 AND kind = 1 AND ref > 0 AND ref = ?2 AND hidden = 0 ORDER BY seq"
        ))?;
        let rows = st.query_map([room, root], message_of)?.collect::<Result<_, _>>()?;
        Ok(rows)
    }

    // ------------------------------------------------------------ threads

    /// Keeps threads' counts (a page's roots, a thread read, a reply's
    /// event); replies 0 removes the thread.
    pub fn put_talk_threads(&self, room: i64, threads: &[TalkThreadRow]) -> Result<(), Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        {
            let mut up = tx.prepare_cached(
                "INSERT INTO talk_threads (room, root, replies, unread) VALUES (?1, ?2, ?3, ?4) \
                 ON CONFLICT (room, root) DO UPDATE SET replies = excluded.replies, unread = excluded.unread",
            )?;
            let mut gone = tx.prepare_cached("DELETE FROM talk_threads WHERE room = ?1 AND root = ?2")?;
            for t in threads {
                if t.replies > 0 {
                    up.execute(params![room, t.root, t.replies, t.unread.clamp(0, t.replies)])?;
                } else {
                    gone.execute(params![room, t.root])?;
                }
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// A room's threads by their root.
    pub fn talk_threads(&self, room: i64) -> Result<Vec<TalkThreadRow>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached("SELECT root, replies, unread FROM talk_threads WHERE room = ?1")?;
        let rows = st
            .query_map([room], |r| Ok(TalkThreadRow { root: r.get(0)?, replies: r.get(1)?, unread: r.get(2)? }))?
            .collect::<Result<_, _>>()?;
        Ok(rows)
    }

    // ------------------------------------------------------------ pins

    /// Replaces a room's pins with Hearth's list, without the messages
    /// deleted for me meanwhile (the list may have been asked for before).
    pub fn put_talk_pins(&self, room: i64, pins: &[TalkPinRow]) -> Result<(), Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM talk_pins WHERE room = ?1", [room])?;
        {
            let mut st = tx.prepare_cached(
                "INSERT OR REPLACE INTO talk_pins (room, seq, pinned_by, pinned_at, sender, kind, ref, gen, at, client, body) \
                 SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11 \
                 WHERE NOT EXISTS (SELECT 1 FROM talk_removed WHERE room = ?1 AND seq = ?2)",
            )?;
            for p in pins {
                let m = &p.message;
                st.execute(params![
                    room,
                    m.seq,
                    p.pinned_by,
                    p.pinned_at,
                    m.sender,
                    m.kind,
                    m.reference,
                    m.generation,
                    m.at,
                    m.client,
                    m.body
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Takes one pin away at once (an unpin on this device, or a deletion
    /// seen before Hearth's list).
    pub fn delete_talk_pin(&self, room: i64, seq: i64) -> Result<(), Error> {
        self.conn().execute("DELETE FROM talk_pins WHERE room = ?1 AND seq = ?2", [room, seq])?;
        Ok(())
    }

    /// A room's pins, the newest pin first.
    pub fn talk_pins(&self, room: i64) -> Result<Vec<TalkPinRow>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(
            "SELECT pinned_by, pinned_at, room, seq, sender, kind, ref, gen, at, client, body FROM talk_pins \
             WHERE room = ?1 ORDER BY pinned_at DESC, seq DESC",
        )?;
        let rows = st
            .query_map([room], |r| {
                Ok(TalkPinRow {
                    pinned_by: r.get(0)?,
                    pinned_at: r.get(1)?,
                    message: TalkMessageRow {
                        room: r.get(2)?,
                        seq: r.get(3)?,
                        sender: r.get(4)?,
                        kind: r.get(5)?,
                        reference: r.get(6)?,
                        generation: r.get(7)?,
                        at: r.get(8)?,
                        client: r.get(9)?,
                        body: r.get(10)?,
                        hidden: false,
                    },
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(rows)
    }

    /// A chat the person deleted came back with a new message: what is
    /// held of it up to `through` goes (its messages, and the threads and
    /// pins on them). True when there was any.
    pub fn clear_talk_room(&self, room: i64, through: i64) -> Result<bool, Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let gone = tx.execute("DELETE FROM talk_messages WHERE room = ?1 AND seq <= ?2", [room, through])?;
        tx.execute("DELETE FROM talk_threads WHERE room = ?1 AND root <= ?2", [room, through])?;
        tx.execute("DELETE FROM talk_pins WHERE room = ?1 AND seq <= ?2", [room, through])?;
        tx.commit()?;
        Ok(gone > 0)
    }

    /// Deleted for me: the messages leave the chat, its unread count, pins
    /// and threads. `sent`: Hearth said so (another device's, or this
    /// one's come back); otherwise they wait to be told to it, and a
    /// reply's thread counts one less until Hearth gives its count.
    pub fn remove_talk_messages(&self, room: i64, seqs: &[i64], me: i64, sent: bool) -> Result<(), Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        for seq in seqs {
            let known: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM talk_removed WHERE room = ?1 AND seq = ?2)",
                [room, *seq],
                |r| r.get(0),
            )?;
            tx.execute(
                "INSERT INTO talk_removed (room, seq, sent) VALUES (?1, ?2, ?3) \
                 ON CONFLICT (room, seq) DO UPDATE SET sent = max(sent, excluded.sent)",
                params![room, seq, sent],
            )?;
            if known {
                continue;
            }
            tx.execute(
                "UPDATE talk_rooms SET unread = max(0, unread - 1) WHERE id = ?1 AND read_seq < ?2 AND EXISTS \
                 (SELECT 1 FROM talk_messages WHERE room = ?1 AND seq = ?2 AND kind = 1 AND ref = 0 AND sender <> ?3)",
                params![room, seq, me],
            )?;
            if !sent {
                tx.execute(
                    "UPDATE talk_threads SET replies = replies - 1, unread = min(unread, replies - 1) \
                     WHERE room = ?1 AND root = (SELECT ref FROM talk_messages \
                         WHERE room = ?1 AND seq = ?2 AND kind = 1 AND ref > 0)",
                    [room, *seq],
                )?;
            }
            tx.execute("UPDATE talk_messages SET hidden = 1 WHERE room = ?1 AND seq = ?2", [room, *seq])?;
            tx.execute("DELETE FROM talk_pins WHERE room = ?1 AND seq = ?2", [room, *seq])?;
            tx.execute("DELETE FROM talk_threads WHERE room = ?1 AND (root = ?2 OR replies <= 0)", [room, *seq])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// The removed messages Hearth has not been told of, by room.
    pub fn talk_removed_waiting(&self) -> Result<Vec<(i64, Vec<i64>)>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached("SELECT room, seq FROM talk_removed WHERE sent = 0 ORDER BY room, seq")?;
        let mut out: Vec<(i64, Vec<i64>)> = Vec::new();
        for row in st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))? {
            let (room, seq) = row?;
            match out.last_mut().filter(|(r, _)| *r == room) {
                Some((_, seqs)) => seqs.push(seq),
                None => out.push((room, vec![seq])),
            }
        }
        Ok(out)
    }

    /// Hearth took `seqs` as removed and says `total` are in all. The
    /// total is kept only when this device has as many: otherwise it
    /// missed some, and the next list tells it so.
    pub fn talk_removed_sent(&self, room: i64, seqs: &[i64], total: i64) -> Result<(), Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        for seq in seqs {
            tx.execute("UPDATE talk_removed SET sent = 1 WHERE room = ?1 AND seq = ?2", [room, *seq])?;
        }
        tx.execute(
            "UPDATE talk_rooms SET removed = ?2 WHERE id = ?1 \
             AND ?2 = (SELECT count(*) FROM talk_removed WHERE room = ?1 AND sent = 1)",
            [room, total],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// How many removed messages this device has taken in, by room.
    pub fn talk_removed_totals(&self) -> Result<std::collections::HashMap<i64, i64>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached("SELECT id, removed FROM talk_rooms")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        Ok(rows)
    }

    /// Replaces a room's removed messages with Hearth's whole set (those
    /// still waiting to be told stay), counted as `total`.
    pub fn put_talk_removed(&self, room: i64, seqs: &[i64], total: i64) -> Result<(), Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM talk_removed WHERE room = ?1 AND sent = 1", [room])?;
        for seq in seqs {
            tx.execute("INSERT OR REPLACE INTO talk_removed (room, seq, sent) VALUES (?1, ?2, 1)", [room, *seq])?;
        }
        tx.execute(
            "UPDATE talk_messages SET hidden = NOT hidden WHERE room = ?1 AND hidden <> \
             EXISTS (SELECT 1 FROM talk_removed g WHERE g.room = ?1 AND g.seq = talk_messages.seq)",
            [room],
        )?;
        for (table, seq) in [("talk_pins", "seq"), ("talk_threads", "root")] {
            tx.execute(
                &format!(
                    "DELETE FROM {table} WHERE room = ?1 AND {seq} IN (SELECT g.seq FROM talk_removed g WHERE g.room = ?1)"
                ),
                [room],
            )?;
        }
        tx.execute("UPDATE talk_rooms SET removed = ?2 WHERE id = ?1", [room, total])?;
        tx.commit()?;
        Ok(())
    }

    // ------------------------------------------------------------ room keys

    /// Keeps a room key generation, sealed. A room with keys is Encrypted.
    pub fn put_talk_room_key(&self, room: i64, generation: i64, sealed: &[u8]) -> Result<(), Error> {
        let conn = self.conn();
        conn.execute("UPDATE talk_rooms SET standard = 0 WHERE id = ?1 AND standard", [room])?;
        conn.execute(
            "INSERT OR REPLACE INTO talk_room_keys (room, gen, sealed) VALUES (?1, ?2, ?3)",
            params![room, generation, sealed],
        )?;
        Ok(())
    }

    /// Every room key kept, sealed: (room, gen, sealed).
    pub fn talk_room_keys(&self) -> Result<Vec<(i64, i64, Vec<u8>)>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached("SELECT room, gen, sealed FROM talk_room_keys")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?;
        Ok(rows)
    }

    // -------------------------------------------------------------- signers

    /// Keeps someone's signing key; the fingerprint first seen stays.
    /// Answers whether it differs from one seen before (a changed key).
    pub fn put_talk_signer(&self, user: i64, pgen: i64, key: &[u8], fingerprint: &str) -> Result<bool, Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let before: Option<String> = tx
            .query_row("SELECT fingerprint FROM talk_signers WHERE user = ?1 AND pgen = ?2", [user, pgen], |r| r.get(0))
            .optional()?;
        tx.execute(
            "INSERT INTO talk_signers (user, pgen, key, fingerprint) VALUES (?1, ?2, ?3, ?4) \
             ON CONFLICT (user, pgen) DO UPDATE SET key = excluded.key",
            params![user, pgen, key, fingerprint],
        )?;
        tx.commit()?;
        Ok(before.is_some_and(|b| b != fingerprint))
    }

    /// Every signing key kept: (user, pgen, key).
    pub fn talk_signers(&self) -> Result<Vec<(i64, i64, Vec<u8>)>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached("SELECT user, pgen, key FROM talk_signers")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?;
        Ok(rows)
    }

    // --------------------------------------------------------------- outbox

    /// Adds a send, or replaces it (its file uploaded).
    pub fn put_talk_outbox(&self, o: &TalkOutboxRow) -> Result<(), Error> {
        self.conn().execute(
            &format!("INSERT OR REPLACE INTO talk_outbox ({OUTBOX_COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)"),
            params![o.client, o.room, o.kind, o.reference, o.at, o.draft, o.file, o.media, o.failed],
        )?;
        Ok(())
    }

    /// The sends of a room, or of every room, in the order written.
    pub fn talk_outbox(&self, room: Option<i64>) -> Result<Vec<TalkOutboxRow>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(&format!(
            "SELECT {OUTBOX_COLS} FROM talk_outbox WHERE ?1 IS NULL OR room = ?1 ORDER BY at, rowid"
        ))?;
        let rows = st.query_map([room], outbox_of)?.collect::<Result<_, _>>()?;
        Ok(rows)
    }

    /// One send.
    pub fn talk_outbox_one(&self, client: &str) -> Result<Option<TalkOutboxRow>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(&format!("SELECT {OUTBOX_COLS} FROM talk_outbox WHERE client = ?1"))?;
        Ok(st.query_row([client], outbox_of).optional()?)
    }

    /// Marks a send refused (Some) or to go again (None).
    pub fn set_talk_outbox_failed(&self, client: &str, failed: Option<&str>) -> Result<(), Error> {
        self.conn().execute("UPDATE talk_outbox SET failed = ?2 WHERE client = ?1", params![client, failed])?;
        Ok(())
    }

    /// Removes a send.
    pub fn delete_talk_outbox(&self, client: &str) -> Result<(), Error> {
        self.conn().execute("DELETE FROM talk_outbox WHERE client = ?1", [client])?;
        Ok(())
    }

    /// Forgets everything of Talk on this device (another sign-in's keys).
    pub fn wipe_talk(&self) -> Result<(), Error> {
        self.conn().execute_batch(
            "DELETE FROM talk_rooms; DELETE FROM talk_members; DELETE FROM talk_people; DELETE FROM talk_messages; \
             DELETE FROM talk_room_keys; DELETE FROM talk_signers; DELETE FROM talk_outbox; \
             DELETE FROM talk_pins; DELETE FROM talk_threads; DELETE FROM talk_removed; DELETE FROM settings WHERE name LIKE 'talk.%';",
        )?;
        Ok(())
    }
}
