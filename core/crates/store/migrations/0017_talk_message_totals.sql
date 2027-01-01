-- 0017: The number of written, top-level messages at the room's latest
-- event. An old cache has no total until a room list or event supplies it.
ALTER TABLE talk_rooms ADD COLUMN msgs INTEGER;
