-- 0009: the Library and the reader on the device: the shelf as Hearth
-- listed it, the person's shelves, each opened file's reader state
-- (Hearth's answer to opening it), chapters' text, and the place one is
-- at in each file with whether Hearth has it yet.

-- The Library's files, in Hearth's order (pos). opened_at and read_at are
-- Unix milliseconds (0: never); shelves the ids of the shelves the file
-- is on, comma-separated.
CREATE TABLE reader_items (
    file_id   INTEGER PRIMARY KEY,
    path      TEXT NOT NULL,
    name      TEXT NOT NULL,
    etag      TEXT NOT NULL,
    mime      TEXT NOT NULL,
    size      INTEGER NOT NULL,
    kind      TEXT NOT NULL,
    title     TEXT NOT NULL,
    author    TEXT NOT NULL,
    percent   REAL NOT NULL,
    opened_at INTEGER NOT NULL,
    read_at   INTEGER NOT NULL,
    marks     INTEGER NOT NULL,
    shelves   TEXT NOT NULL,
    pos       INTEGER NOT NULL
) STRICT;

-- The person's shelves, in Hearth's order.
CREATE TABLE reader_shelves (
    id    INTEGER PRIMARY KEY,
    name  TEXT NOT NULL,
    files INTEGER NOT NULL,
    pos   INTEGER NOT NULL
) STRICT;

-- A file opened in the reader: Hearth's answer (its JSON) for the file's
-- version etag, so the reader opens from the device first.
CREATE TABLE reader_books (
    file_id INTEGER PRIMARY KEY,
    etag    TEXT NOT NULL,
    opened  TEXT NOT NULL
) STRICT;

-- An EPUB chapter's text (the text of Hearth's clean HTML, the one every
-- offset counts in) for the file's version etag.
CREATE TABLE reader_chapters (
    file_id INTEGER NOT NULL,
    chapter INTEGER NOT NULL,
    etag    TEXT NOT NULL,
    text    TEXT NOT NULL,
    PRIMARY KEY (file_id, chapter)
) STRICT;

-- Where one is in a file, as Hearth keeps it (position: the reader's JSON),
-- and whether Hearth still has to be told (pending). at is when it was
-- saved, Unix milliseconds.
CREATE TABLE reader_places (
    file_id  INTEGER PRIMARY KEY,
    position TEXT NOT NULL,
    percent  REAL NOT NULL,
    title    TEXT NOT NULL,
    at       INTEGER NOT NULL,
    pending  INTEGER NOT NULL
) STRICT;
