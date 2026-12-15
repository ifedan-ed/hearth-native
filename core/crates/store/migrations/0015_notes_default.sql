-- Hearth's mark on the default folder, Notes (where a note made outside
-- a folder goes) and on the notebook that holds it: the apps offer no
-- Rename or Delete for them, as Hearth refuses both.
ALTER TABLE note_books ADD COLUMN is_default INTEGER NOT NULL DEFAULT 0;
ALTER TABLE note_sections ADD COLUMN is_default INTEGER NOT NULL DEFAULT 0;
