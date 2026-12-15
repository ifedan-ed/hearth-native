-- Talk's Standard rooms (Hearth's docs/plans/talk-standard.md): a room is
-- Encrypted or Standard, fixed when made. Rooms kept from before are
-- Encrypted, as every room was then; the next list from Hearth sets each.
ALTER TABLE talk_rooms ADD COLUMN standard INTEGER NOT NULL DEFAULT 0;
