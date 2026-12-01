-- 0004: Files' sort orders and the device's settings.

-- A folder's rows in each sort the apps offer, folders and files apart
-- (the query reads the folders' range, then the files'), so a page of a
-- folder of 10,000 entries in any order is one index range read forwards
-- or backwards, not a sort. The name order is entries_by_parent (0001);
-- each key ends with the name, which breaks ties as the web's sort does.
CREATE INDEX entries_by_mtime ON entries (parent, is_dir, mtime, name COLLATE NOCASE, name);
CREATE INDEX entries_by_size ON entries (parent, is_dir, size, name COLLATE NOCASE, name);
CREATE INDEX entries_by_kind ON entries (parent, is_dir, mime, name COLLATE NOCASE, name);

-- The person's choices on this device for this account (Files' sort,
-- keeping files offline on Wi-Fi only), one row each, as text.
CREATE TABLE settings (
    name  TEXT PRIMARY KEY,
    value TEXT NOT NULL
) STRICT;
