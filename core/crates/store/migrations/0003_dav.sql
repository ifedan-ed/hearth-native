-- 0003: contacts, calendars and tasks as the system's sync adapters keep
-- them (hearth-core-dav). The platform's own stores (Android's contacts
-- and calendar providers) hold what the person sees; these rows are what
-- both sides last agreed on: the base of a three-way merge, and what a
-- resource held that the platform's store has no column for.

-- One address book or calendar: the sync token to ask changes from, and
-- the ctag seen with it (an unchanged ctag and no local change skip the
-- collection without a REPORT).
CREATE TABLE dav_collections (
    href  TEXT PRIMARY KEY,
    token TEXT NOT NULL,
    ctag  TEXT NOT NULL
) STRICT;

-- One resource as Hearth last sent it or took it: its ETag and text.
CREATE TABLE dav_items (
    href       TEXT PRIMARY KEY,
    collection TEXT NOT NULL,
    etag       TEXT NOT NULL,
    raw        TEXT NOT NULL
) STRICT;
CREATE INDEX dav_items_by_collection ON dav_items (collection);
