-- 0008: Tasks on the device: the task lists with their sections, the
-- tasks as the lists show them, the Inbox and default list, and the
-- changes waiting for Hearth.

-- Task lists (calendars that hold tasks) as Hearth listed them, in its
-- order (pos). sections: the list's section names in order, joined by
-- U+001F (names never hold it).
CREATE TABLE task_lists (
    id       INTEGER PRIMARY KEY,
    name     TEXT NOT NULL,
    color    TEXT NOT NULL,
    owner    TEXT NOT NULL,
    owned    INTEGER NOT NULL,
    writable INTEGER NOT NULL,
    hidden   INTEGER NOT NULL,
    sections TEXT NOT NULL,
    pos      INTEGER NOT NULL
) STRICT;

-- Tasks. id is `<list>/<uri>` for a task on Hearth (its list and uri
-- there), or `local-...` for one made on this device that Hearth has not
-- made yet. list is the list it shows in (a move made here shows at
-- once); srv_list and uri where Hearth has it (0 and '' until made).
-- parent is the parent task's uid ('' at the top); ord the manual order
-- (NULL: none); categories joined by U+001F; due, start, created and
-- completed as Hearth writes them ('' for none).
CREATE TABLE tasks (
    id          TEXT PRIMARY KEY,
    list        INTEGER NOT NULL,
    srv_list    INTEGER NOT NULL,
    uri         TEXT NOT NULL,
    etag        TEXT NOT NULL,
    uid         TEXT NOT NULL,
    parent      TEXT NOT NULL,
    summary     TEXT NOT NULL,
    description TEXT NOT NULL,
    due         TEXT NOT NULL,
    start       TEXT NOT NULL,
    rrule       TEXT NOT NULL,
    status      TEXT NOT NULL,
    priority    INTEGER NOT NULL,
    section     TEXT NOT NULL,
    ord         INTEGER,
    created     TEXT NOT NULL,
    completed   TEXT NOT NULL,
    categories  TEXT NOT NULL,
    alarms      INTEGER NOT NULL
) STRICT;
CREATE INDEX tasks_by_list ON tasks (list);

-- The Inbox and the list new tasks go to when none is named (one row).
CREATE TABLE task_settings (
    one          INTEGER PRIMARY KEY CHECK (one = 1),
    inbox        INTEGER NOT NULL,
    default_list INTEGER NOT NULL
) STRICT;

-- Changes made on the device, in order, until Hearth has them: create,
-- quick, update, complete, move, delete (task: the task's id) and
-- sections (task: ''; the list in arg). arg is the core's JSON.
CREATE TABLE task_outbox (
    n    INTEGER PRIMARY KEY AUTOINCREMENT,
    task TEXT NOT NULL,
    kind TEXT NOT NULL,
    arg  TEXT NOT NULL
) STRICT;
CREATE INDEX task_outbox_by_task ON task_outbox (task);
