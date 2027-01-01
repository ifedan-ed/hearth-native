-- 0022: A page's title changed on the device and not yet on Hearth (the
-- title itself is its row's): kept, so it is sent after a restart too.
ALTER TABLE note_bodies ADD COLUMN title_dirty INTEGER NOT NULL DEFAULT 0;
