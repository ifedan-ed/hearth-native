-- How many of the person's messages to send later a room holds, and
-- whether any waits to be sealed again (the keys moved on), as Hearth
-- lists them: the chat offers its scheduled messages, and the device
-- seals the stale ones again.
ALTER TABLE talk_rooms ADD COLUMN scheduled INTEGER NOT NULL DEFAULT 0;
ALTER TABLE talk_rooms ADD COLUMN scheduled_stale INTEGER NOT NULL DEFAULT 0;
