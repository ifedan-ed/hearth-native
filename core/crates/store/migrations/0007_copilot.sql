-- 0007: the Copilot on the device: the chats as Hearth listed them, and
-- each opened chat's newest turns, so both are drawn at once and read
-- offline.

-- Chats as the list shows them; updated and created are Unix
-- milliseconds. Archived chats are not listed (Hearth's list leaves
-- them out too).
CREATE TABLE copilot_chats (
    id      INTEGER PRIMARY KEY,
    title   TEXT NOT NULL,
    pinned  INTEGER NOT NULL,
    created INTEGER NOT NULL,
    updated INTEGER NOT NULL
) STRICT;
-- The list reads pinned first, then newest: one index range, never a sort.
CREATE INDEX copilot_chats_by_updated ON copilot_chats (pinned DESC, updated DESC, id);

-- A chat's turns as last read (the core's thread, JSON in Hearth's own
-- item shapes), whole: written when Hearth answers, read when opened.
CREATE TABLE copilot_threads (
    chat INTEGER PRIMARY KEY,
    body TEXT NOT NULL
) STRICT;
