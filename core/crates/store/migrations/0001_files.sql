-- 0001: the Files cache. One row per entry Hearth listed; a folder's rows
-- are replaced whole when it is listed again. Nothing here is the only
-- copy of anything: deleting the file loses nothing that is on Hearth.

-- What is known about a listed folder itself.
CREATE TABLE folders (
    path       TEXT PRIMARY KEY,
    id         INTEGER NOT NULL,
    etag       TEXT NOT NULL,
    -- When it was last listed, Unix milliseconds.
    listed_at  INTEGER NOT NULL
) STRICT;

CREATE TABLE entries (
    path        TEXT PRIMARY KEY,
    parent      TEXT NOT NULL,
    id          INTEGER NOT NULL,
    name        TEXT NOT NULL,
    is_dir      INTEGER NOT NULL,
    size        INTEGER NOT NULL,
    -- Unix milliseconds.
    mtime       INTEGER NOT NULL,
    etag        TEXT NOT NULL,
    mime        TEXT NOT NULL,
    favourite   INTEGER NOT NULL,
    -- '', 'people' or 'public'.
    shared      TEXT NOT NULL,
    has_preview INTEGER NOT NULL
) STRICT;

-- A folder's rows in the order the apps show them (folders first, then
-- by name without case), so a page of a 50,000-entry folder is one index
-- range, not a sort.
CREATE INDEX entries_by_parent ON entries (parent, is_dir DESC, name COLLATE NOCASE, name);
