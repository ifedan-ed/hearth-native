-- 0016: the bell on the device: Hearth's notifications as it last listed
-- them, what that list leaves out, and the person's changes waiting for
-- Hearth. hearth-core-bell decides what goes in.

-- The notifications of Hearth's last list (its newest ones), with the
-- changes made on the device since applied: one read here is read, one
-- deleted here is gone. created is Hearth's RFC 3339 time.
CREATE TABLE bell (
    id      INTEGER PRIMARY KEY,
    kind    TEXT NOT NULL,
    subject TEXT NOT NULL,
    link    TEXT NOT NULL,
    created TEXT NOT NULL,
    read    INTEGER NOT NULL
) STRICT;

-- What the last list said beside its rows (one row). beyond: unread
-- notifications Hearth counted that the list did not hold (older than its
-- oldest), so the count shown is beyond + the unread rows. asked_ms: when
-- Hearth was asked for that list (0: never), Unix milliseconds: what the
-- phone shows of a notification delivered before then and absent from
-- the list is of one that is gone.
CREATE TABLE bell_state (
    one      INTEGER PRIMARY KEY CHECK (one = 1),
    beyond   INTEGER NOT NULL,
    asked_ms INTEGER NOT NULL
) STRICT;

-- Changes made on the device, in order, until Hearth has them. kind:
-- read (id: the notification), read_all (id 0), delete (id) or clear
-- (id: the newest notification listed when Clear all was chosen).
CREATE TABLE bell_outbox (
    n    INTEGER PRIMARY KEY AUTOINCREMENT,
    kind TEXT NOT NULL,
    id   INTEGER NOT NULL
) STRICT;
