-- The Copilot's chat folders and shared links on the device: each chat's
-- folder (0: none) and its share token (empty: not shared), so the list
-- groups chats by folder and marks shared ones offline as the web does.
-- Chats kept from before are in no folder and unshared until the next
-- list from Hearth.
ALTER TABLE copilot_chats ADD COLUMN folder INTEGER NOT NULL DEFAULT 0;
ALTER TABLE copilot_chats ADD COLUMN share TEXT NOT NULL DEFAULT '';
