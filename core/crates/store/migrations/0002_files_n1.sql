-- 0002: Files in full (N1). Everything here is still a cache or a queue
-- of the device's own work: the rows came from Hearth, or are changes
-- and transfers waiting to reach it.

-- The rights Hearth gives on an entry (bits: 1 read, 2 update, 4 create,
-- 8 delete, 16 share), so the apps offer only what will be allowed.
ALTER TABLE entries ADD COLUMN perms INTEGER NOT NULL DEFAULT 31;
-- The store's change number of the row's last change: the system's file
-- browsers (File Provider, DocumentsProvider) ask "what changed since n".
ALTER TABLE entries ADD COLUMN seq INTEGER NOT NULL DEFAULT 0;
CREATE INDEX entries_by_id ON entries (id);
CREATE INDEX entries_by_seq ON entries (seq);

-- The listing's validator (Hearth's ETag of files-list), sent as
-- If-None-Match: an unchanged folder costs a 304 and no rows.
ALTER TABLE folders ADD COLUMN validator TEXT NOT NULL DEFAULT '';

-- Counters of the store ('seq': the last change number given).
CREATE TABLE counters (
    name  TEXT PRIMARY KEY,
    value INTEGER NOT NULL
) STRICT;
INSERT INTO counters (name, value) VALUES ('seq', 0);

-- Entries that left the cache, by Hearth id, with the change number of
-- their leaving: the other half of "what changed since n".
CREATE TABLE gone (
    id  INTEGER PRIMARY KEY,
    seq INTEGER NOT NULL
) STRICT;
CREATE INDEX gone_by_seq ON gone (seq);

-- Names found on the device: every cached entry's name, tokenised so a
-- word's start finds it ("bud" finds "Budget 2026.xlsx").
CREATE VIRTUAL TABLE entries_names USING fts5 (
    name, content = 'entries', tokenize = 'unicode61 remove_diacritics 2', prefix = '1 2 3'
);
CREATE TRIGGER entries_names_ai AFTER INSERT ON entries BEGIN
    INSERT INTO entries_names (rowid, name) VALUES (new.rowid, new.name);
END;
CREATE TRIGGER entries_names_ad AFTER DELETE ON entries BEGIN
    INSERT INTO entries_names (entries_names, rowid, name) VALUES ('delete', old.rowid, old.name);
END;
CREATE TRIGGER entries_names_au AFTER UPDATE OF name ON entries BEGIN
    INSERT INTO entries_names (entries_names, rowid, name) VALUES ('delete', old.rowid, old.name);
    INSERT INTO entries_names (rowid, name) VALUES (new.rowid, new.name);
END;
INSERT INTO entries_names (entries_names) VALUES ('rebuild');

-- Lists that are not folders: favourites, recent, shared with one and
-- by one, the last search on Hearth. Replaced whole when read again.
CREATE TABLE lists (
    list      TEXT PRIMARY KEY,
    listed_at INTEGER NOT NULL
) STRICT;
CREATE TABLE list_rows (
    list        TEXT NOT NULL REFERENCES lists (list) ON DELETE CASCADE,
    pos         INTEGER NOT NULL,
    id          INTEGER NOT NULL,
    path        TEXT NOT NULL,
    name        TEXT NOT NULL,
    is_dir      INTEGER NOT NULL,
    size        INTEGER NOT NULL,
    mtime       INTEGER NOT NULL,
    etag        TEXT NOT NULL,
    mime        TEXT NOT NULL,
    favourite   INTEGER NOT NULL,
    shared      TEXT NOT NULL,
    has_preview INTEGER NOT NULL,
    perms       INTEGER NOT NULL,
    -- Shares: who shares it (display name), the role, the share's id,
    -- and whether it is in one's files yet ('' path: not placed).
    owner       TEXT NOT NULL,
    role        TEXT NOT NULL,
    share_id    INTEGER NOT NULL,
    -- Unix milliseconds: when it was shared (shares) or changed.
    at          INTEGER NOT NULL,
    PRIMARY KEY (list, pos)
) STRICT;

-- Files whose bytes are on the device. kept = 1: the person chose to
-- keep it offline (a pin, or a file inside a pinned folder); 0: a copy
-- from opening it, removed first when the copies outgrow their room.
CREATE TABLE copies (
    path    TEXT PRIMARY KEY,
    id      INTEGER NOT NULL,
    -- The file under the store's folder that holds the bytes.
    local   TEXT NOT NULL,
    -- Hearth's etag of the bytes held: a different etag in the listing
    -- means the copy is out of date.
    etag    TEXT NOT NULL,
    size    INTEGER NOT NULL,
    kept    INTEGER NOT NULL,
    used_at INTEGER NOT NULL
) STRICT;
CREATE INDEX copies_by_use ON copies (kept, used_at);

-- What the person pinned: a file, or a folder and everything below it.
CREATE TABLE pins (
    path   TEXT PRIMARY KEY,
    is_dir INTEGER NOT NULL
) STRICT;

-- Changes made while Hearth could not be reached, applied to the cache
-- at once and sent in order when it can. op: mkdir (path), move (path
-- to target), delete (path), favourite (path, flag).
CREATE TABLE pending (
    n       INTEGER PRIMARY KEY AUTOINCREMENT,
    op      TEXT NOT NULL,
    path    TEXT NOT NULL,
    target  TEXT NOT NULL,
    flag    INTEGER NOT NULL,
    -- 'waiting' or 'refused' (Hearth said no: error holds its words).
    state   TEXT NOT NULL,
    error   TEXT NOT NULL,
    created INTEGER NOT NULL
) STRICT;

-- Uploads and downloads (hearth-core-transfers). Each is a row whose
-- progress is committed after every step, so a transfer survives the
-- app being stopped and goes on from its last finished step.
CREATE TABLE transfers (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    -- 'upload' or 'download'.
    kind        TEXT NOT NULL,
    -- Upload: the destination path; download: the file's path.
    remote      TEXT NOT NULL,
    -- Upload: the file sent; download: where the bytes go.
    local       TEXT NOT NULL,
    -- Upload: the core removes `local` when done (it was handed over).
    owned       INTEGER NOT NULL,
    size        INTEGER NOT NULL,
    -- Upload: replace only while Hearth's file has this etag ('' none).
    base_etag   TEXT NOT NULL,
    -- Upload: replace a file of that name (no etag condition).
    overwrite   INTEGER NOT NULL,
    -- Download: 'open', 'keep' or 'save'.
    purpose     TEXT NOT NULL,
    -- queued, done, failed, conflict, cancelled.
    state       TEXT NOT NULL,
    -- A chunked upload's id on Hearth; '' before it starts.
    upload_id   TEXT NOT NULL,
    -- The next chunk to send (1-based); 0 before the upload starts.
    next_chunk  INTEGER NOT NULL,
    done_bytes  INTEGER NOT NULL,
    error       TEXT NOT NULL,
    -- The etag the download was asked for, or the uploaded file's.
    etag        TEXT NOT NULL,
    -- Attempts that failed for want of Hearth; the wait grows with them.
    tries       INTEGER NOT NULL,
    -- Unix milliseconds before which it is not tried again.
    not_before  INTEGER NOT NULL,
    -- Unix milliseconds until which one sender holds it (the app, an
    -- extension, or the platform with a step out): two processes never
    -- send the same transfer.
    lease       INTEGER NOT NULL DEFAULT 0,
    created     INTEGER NOT NULL,
    updated     INTEGER NOT NULL
) STRICT;
CREATE INDEX transfers_by_state ON transfers (state, id);

-- Steps handed to the platform's background transfer (a background
-- URLSession): which transfer and which part, so its answer, which may
-- come in another run of the app, is applied to the right row.
CREATE TABLE transfer_steps (
    step     TEXT PRIMARY KEY,
    transfer INTEGER NOT NULL REFERENCES transfers (id) ON DELETE CASCADE,
    -- start, chunk, finish, put, get
    part     TEXT NOT NULL,
    chunk    INTEGER NOT NULL,
    -- The file the platform sends or writes.
    file     TEXT NOT NULL,
    issued   INTEGER NOT NULL
) STRICT;
