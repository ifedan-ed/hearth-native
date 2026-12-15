-- Talk's pinned messages and threads on the device (Hearth's talk-pins
-- and talk-thread; hearth-core-talk pins.rs, threads.rs).
--
-- talk_pins: a room's pinned messages as Hearth last listed them, each
-- with the message as stored (sealed, or plain in a Standard room), so the
-- pinned bar draws offline and a pin whose message is not among the pages
-- held still opens. pinned_by and pinned_at: who pinned it and when.
CREATE TABLE talk_pins (
    room      INTEGER NOT NULL,
    seq       INTEGER NOT NULL,
    pinned_by INTEGER NOT NULL,
    pinned_at INTEGER NOT NULL,
    sender    INTEGER NOT NULL,
    kind      INTEGER NOT NULL,
    ref       INTEGER NOT NULL,
    gen       INTEGER NOT NULL,
    at        INTEGER NOT NULL,
    client    TEXT NOT NULL,
    body      BLOB NOT NULL,
    PRIMARY KEY (room, seq)
) STRICT, WITHOUT ROWID;

-- talk_threads: a root's thread as the pages and the stream last said:
-- its replies, the person's unread among them.
CREATE TABLE talk_threads (
    room    INTEGER NOT NULL,
    root    INTEGER NOT NULL,
    replies INTEGER NOT NULL,
    unread  INTEGER NOT NULL,
    PRIMARY KEY (room, root)
) STRICT, WITHOUT ROWID;

-- A thread's replies (written messages naming their root), read in order.
CREATE INDEX talk_messages_replies ON talk_messages (room, ref, seq) WHERE kind = 1 AND ref > 0;
