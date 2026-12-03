-- 0005: Talk (docs/plans/talk-core.md, section 3). Messages are kept as
-- Hearth sends them, sealed: no clear text of a chat is ever written
-- here. Room keys are kept sealed under the device key that lives in the
-- platform's secret store.

-- The rooms as talk-rooms lists them. call: the room's running call as
-- Hearth's JSON (TalkCall), or NULL. muted is the device's own choice.
CREATE TABLE talk_rooms (
    id          INTEGER PRIMARY KEY,
    kind        TEXT NOT NULL,
    name        TEXT NOT NULL,
    gen         INTEGER NOT NULL,
    rotate      INTEGER NOT NULL,
    favourite   INTEGER NOT NULL,
    muted       INTEGER NOT NULL DEFAULT 0,
    unread      INTEGER NOT NULL,
    read_seq    INTEGER NOT NULL,
    last_seq    INTEGER NOT NULL,
    last_at     INTEGER NOT NULL,
    peer        INTEGER NOT NULL,
    peer_read   INTEGER NOT NULL,
    picture     INTEGER NOT NULL,
    members     INTEGER NOT NULL,
    call        TEXT,
    joinable    INTEGER NOT NULL
) STRICT;

-- The chat list's order: pinned first, then the newest.
CREATE INDEX talk_rooms_by_order ON talk_rooms (favourite DESC, last_at DESC);

-- A room's members with their read points (a group's ticks).
CREATE TABLE talk_members (
    room     INTEGER NOT NULL,
    user     INTEGER NOT NULL,
    read_seq INTEGER NOT NULL,
    pending  INTEGER NOT NULL,
    PRIMARY KEY (room, user)
) STRICT, WITHOUT ROWID;

-- People met in Talk: names to show, presence.
CREATE TABLE talk_people (
    user      INTEGER PRIMARY KEY,
    name      TEXT NOT NULL,
    username  TEXT NOT NULL,
    online    INTEGER NOT NULL DEFAULT 0
) STRICT;

-- Every message held, sealed, by its room and Hearth's sequence number.
-- client: the sender's client id (hex), the message's stable key.
-- hidden: deleted for me on this device.
CREATE TABLE talk_messages (
    room    INTEGER NOT NULL,
    seq     INTEGER NOT NULL,
    sender  INTEGER NOT NULL,
    kind    INTEGER NOT NULL,
    ref     INTEGER NOT NULL,
    gen     INTEGER NOT NULL,
    at      INTEGER NOT NULL,
    client  TEXT NOT NULL,
    body    BLOB NOT NULL,
    hidden  INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (room, seq)
) STRICT, WITHOUT ROWID;

-- The lines of a chat (written messages and notices that are not thread
-- replies or call keys), newest first by index.
CREATE INDEX talk_messages_lines ON talk_messages (room, seq) WHERE kind IN (1, 5) AND ref = 0;
-- What names a message: its edits, deletions and reactions.
CREATE INDEX talk_messages_by_ref ON talk_messages (room, ref) WHERE kind IN (2, 3, 4);
CREATE INDEX talk_messages_by_client ON talk_messages (client);

-- Room key generations opened on this device, sealed (AES-256-GCM, the
-- device key; nonce first).
CREATE TABLE talk_room_keys (
    room   INTEGER NOT NULL,
    gen    INTEGER NOT NULL,
    sealed BLOB NOT NULL,
    PRIMARY KEY (room, gen)
) STRICT, WITHOUT ROWID;

-- People's signing keys (Ed25519, public) and the fingerprint first seen.
CREATE TABLE talk_signers (
    user        INTEGER NOT NULL,
    pgen        INTEGER NOT NULL,
    key         BLOB NOT NULL,
    fingerprint TEXT NOT NULL,
    PRIMARY KEY (user, pgen)
) STRICT, WITHOUT ROWID;

-- Sends not yet numbered by Hearth, in the order written. draft: the
-- payload sealed under the device key (the message is sealed in the
-- room's key when it is posted, so a generation made meanwhile costs
-- nothing; the client id stays, so Hearth stores a resend once); file:
-- the sealed staging file to upload first; failed: why Hearth refused
-- it, NULL while it is still to go.
CREATE TABLE talk_outbox (
    client  TEXT PRIMARY KEY,
    room    INTEGER NOT NULL,
    kind    INTEGER NOT NULL,
    ref     INTEGER NOT NULL,
    at      INTEGER NOT NULL,
    draft   BLOB NOT NULL,
    file    TEXT,
    media   TEXT NOT NULL DEFAULT '',
    failed  TEXT
) STRICT;

CREATE INDEX talk_outbox_by_room ON talk_outbox (room, at);
