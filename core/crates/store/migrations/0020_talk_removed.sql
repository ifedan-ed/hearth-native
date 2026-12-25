-- 0020: Messages the person deleted for themselves, on all their devices
-- (Hearth's talk-remove-messages). sent: Hearth has it; 0 waits to be
-- told. talk_messages.hidden follows this table. Those an older version
-- hid on this device alone wait to be sent.
CREATE TABLE talk_removed (
    room INTEGER NOT NULL,
    seq  INTEGER NOT NULL,
    sent INTEGER NOT NULL,
    PRIMARY KEY (room, seq)
) STRICT, WITHOUT ROWID;
INSERT INTO talk_removed (room, seq, sent) SELECT room, seq, 0 FROM talk_messages WHERE hidden = 1;
-- How many of the room's messages Hearth says are removed, as this device
-- last took them in: another number in the list means some were missed.
ALTER TABLE talk_rooms ADD COLUMN removed INTEGER NOT NULL DEFAULT 0;
