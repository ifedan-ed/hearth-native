-- 0021: Tags in Notes. A tag is compared by its key, the tag in small
-- letters ("Home" and "home" are one).

-- A page's own list, as Hearth keeps it beside the text, with the changes
-- made here since. The tags in a page's text are read from the text.
CREATE TABLE note_tags (
    id  TEXT NOT NULL,
    pos INTEGER NOT NULL,
    tag TEXT NOT NULL,
    PRIMARY KEY (id, pos)
) STRICT, WITHOUT ROWID;

-- Every tag with its number of pages, as Hearth last listed them.
CREATE TABLE note_tag_list (
    key   TEXT PRIMARY KEY,
    tag   TEXT NOT NULL,
    count INTEGER NOT NULL
) STRICT, WITHOUT ROWID;

-- The pages of the tags opened on this device, as Hearth last found them.
CREATE TABLE note_tag_pages (
    key TEXT NOT NULL,
    id  TEXT NOT NULL,
    PRIMARY KEY (key, id)
) STRICT, WITHOUT ROWID;
