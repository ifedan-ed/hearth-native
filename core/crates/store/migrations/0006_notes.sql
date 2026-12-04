-- 0006: Notes on the device: the notebooks and sections (folders), the
-- pages' rows for the lists, each opened page's document and co-editing
-- state, changes waiting for Hearth, pins, and the words for search.

-- Notebooks as Hearth listed them, in Hearth's order (pos).
CREATE TABLE note_books (
    id       INTEGER PRIMARY KEY,
    name     TEXT NOT NULL,
    color    TEXT NOT NULL,
    path     TEXT NOT NULL,
    shared   INTEGER NOT NULL,
    owner    TEXT NOT NULL,
    can_edit INTEGER NOT NULL,
    pos      INTEGER NOT NULL
) STRICT;

-- Sections, each in its notebook, in Hearth's order.
CREATE TABLE note_sections (
    id    INTEGER PRIMARY KEY,
    book  INTEGER NOT NULL,
    name  TEXT NOT NULL,
    color TEXT NOT NULL,
    pos   INTEGER NOT NULL
) STRICT;

-- Pages as the lists show them. id is Hearth's, or `local-...` for a
-- page made on this device that Hearth has not made yet. updated and
-- created are Unix milliseconds.
CREATE TABLE note_pages (
    id      TEXT PRIMARY KEY,
    section INTEGER NOT NULL,
    title   TEXT NOT NULL,
    snippet TEXT NOT NULL,
    created INTEGER NOT NULL,
    updated INTEGER NOT NULL,
    level   INTEGER NOT NULL,
    placed  INTEGER NOT NULL
) STRICT;
-- The lists read newest first: one index range, never a sort.
CREATE INDEX note_pages_by_updated ON note_pages (updated DESC, id);
CREATE INDEX note_pages_by_section ON note_pages (section, updated DESC, id);

-- An opened page: its document (Hearth's JSON) and file as last agreed
-- with Hearth (the base an offline edit is merged from), and the
-- device's co-editing state (base plus its own edits). acked is the
-- state vector Hearth's relay already has; dirty: edits Hearth has not
-- saved into the file yet.
CREATE TABLE note_bodies (
    id       TEXT PRIMARY KEY,
    base_doc TEXT NOT NULL,
    etag     TEXT NOT NULL,
    path     TEXT NOT NULL,
    can_edit INTEGER NOT NULL,
    base_sv  BLOB NOT NULL,
    yseq     INTEGER NOT NULL,
    state    BLOB NOT NULL,
    acked    BLOB NOT NULL,
    dirty    INTEGER NOT NULL
) STRICT;

-- Changes to pages made while Hearth could not be reached, in order:
-- create, change (title, section), delete, and files added to a page.
-- A refused one stays, with Hearth's words, until the person drops it.
CREATE TABLE note_outbox (
    n       INTEGER PRIMARY KEY AUTOINCREMENT,
    page    TEXT NOT NULL,
    kind    TEXT NOT NULL,
    arg     TEXT NOT NULL,
    refused INTEGER NOT NULL DEFAULT 0,
    error   TEXT NOT NULL DEFAULT ''
) STRICT;

-- Pinned pages (kept on the device: Hearth has no pin yet).
CREATE TABLE note_pins (
    id TEXT PRIMARY KEY
) STRICT;

-- The words of each page (its title and its text) for search on the
-- device, accents folded.
CREATE VIRTUAL TABLE note_words USING fts5(
    id UNINDEXED, title, body, tokenize = 'unicode61 remove_diacritics 2'
);
