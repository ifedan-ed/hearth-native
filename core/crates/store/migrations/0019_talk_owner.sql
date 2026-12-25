-- 0019: The person owns the group (only an owner may delete it for
-- everyone). An old cache says no until the next room list.
ALTER TABLE talk_rooms ADD COLUMN owner INTEGER NOT NULL DEFAULT 0;
