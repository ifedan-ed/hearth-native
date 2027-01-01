-- 0018: Diaries. Hearth's kind of a notebook (a diary has one page a
-- day), and the day a diary's page is, as 2026-12-23 (empty: no day's,
-- and every page of an ordinary notebook).
ALTER TABLE note_books ADD COLUMN is_diary INTEGER NOT NULL DEFAULT 0;
ALTER TABLE note_pages ADD COLUMN day TEXT NOT NULL DEFAULT '';
