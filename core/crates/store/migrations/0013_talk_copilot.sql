-- A room's Copilot switch as Hearth lists it (the apps offer the
-- Copilot's draft of a reply only where it is in a Standard room).
ALTER TABLE talk_rooms ADD COLUMN copilot INTEGER NOT NULL DEFAULT 0;
