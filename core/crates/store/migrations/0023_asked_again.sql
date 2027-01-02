-- 0023: What is made on Hearth under a key, so that a request sent again
-- after a lost answer makes nothing twice (Hearth's Idempotency-Key).

-- Each queued change's key, 16 random bytes in hex. Those an older version
-- queued get theirs here.
ALTER TABLE task_outbox ADD COLUMN key TEXT NOT NULL DEFAULT '';
UPDATE task_outbox SET key = lower(hex(randomblob(16)));

-- The request that makes a page made on the device, as it was first sent
-- (the core's JSON, its key in it); '' before the first try, and once
-- Hearth has the page.
ALTER TABLE note_bodies ADD COLUMN ask TEXT NOT NULL DEFAULT '';
