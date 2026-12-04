//! The Copilot on the device (migration 0007): the chats as Hearth listed
//! them and each opened chat's turns. hearth-core-copilot decides what
//! goes in; this module only keeps it.

use super::{Error, Store};
use rusqlite::{OptionalExtension, params};

/// A chat as the list shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopilotChatRow {
    /// Hearth's id.
    pub id: i64,
    /// Its title.
    pub title: String,
    /// Pinned on Hearth.
    pub pinned: bool,
    /// Made, Unix milliseconds.
    pub created: i64,
    /// Last changed, Unix milliseconds.
    pub updated: i64,
}

impl Store {
    /// A page of the chats, pinned first, then newest.
    pub fn copilot_chats(&self, limit: i64, offset: i64) -> Result<Vec<CopilotChatRow>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(
            "SELECT id, title, pinned, created, updated FROM copilot_chats
             ORDER BY pinned DESC, updated DESC, id LIMIT ?1 OFFSET ?2",
        )?;
        let rows = st.query_map(params![limit, offset], |r| {
            Ok(CopilotChatRow {
                id: r.get(0)?,
                title: r.get(1)?,
                pinned: r.get(2)?,
                created: r.get(3)?,
                updated: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// How many chats are kept.
    pub fn copilot_chat_count(&self) -> Result<i64, Error> {
        Ok(self.conn().query_row("SELECT count(*) FROM copilot_chats", [], |r| r.get(0))?)
    }

    /// The list as Hearth answered it, in place of the one kept; the turns
    /// of chats no longer listed go with them. Answers whether anything
    /// changed.
    pub fn copilot_replace_chats(&self, rows: &[CopilotChatRow]) -> Result<bool, Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let before = rows_of(&tx)?;
        if before == rows {
            return Ok(false);
        }
        tx.execute("DELETE FROM copilot_chats", [])?;
        {
            let mut st = tx.prepare_cached(
                "INSERT INTO copilot_chats (id, title, pinned, created, updated) VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            for r in rows {
                st.execute(params![r.id, r.title, r.pinned, r.created, r.updated])?;
            }
        }
        tx.execute("DELETE FROM copilot_threads WHERE chat NOT IN (SELECT id FROM copilot_chats)", [])?;
        tx.commit()?;
        Ok(true)
    }

    /// One chat's row, added or changed (a new chat named by Hearth, a
    /// title, an answer that moved it to the top).
    pub fn copilot_put_chat(&self, r: &CopilotChatRow) -> Result<(), Error> {
        self.conn().execute(
            "INSERT INTO copilot_chats (id, title, pinned, created, updated) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (id) DO UPDATE SET title = excluded.title, pinned = excluded.pinned,
                 created = excluded.created, updated = excluded.updated",
            params![r.id, r.title, r.pinned, r.created, r.updated],
        )?;
        Ok(())
    }

    /// Removes a chat and its turns.
    pub fn copilot_remove_chat(&self, id: i64) -> Result<(), Error> {
        let conn = self.conn();
        conn.execute("DELETE FROM copilot_chats WHERE id = ?1", [id])?;
        conn.execute("DELETE FROM copilot_threads WHERE chat = ?1", [id])?;
        Ok(())
    }

    /// A chat's turns as last kept (JSON).
    pub fn copilot_thread(&self, chat: i64) -> Result<Option<String>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached("SELECT body FROM copilot_threads WHERE chat = ?1")?;
        Ok(st.query_row([chat], |r| r.get(0)).optional()?)
    }

    /// Keeps a chat's turns (JSON).
    pub fn copilot_put_thread(&self, chat: i64, body: &str) -> Result<(), Error> {
        self.conn().execute(
            "INSERT INTO copilot_threads (chat, body) VALUES (?1, ?2)
             ON CONFLICT (chat) DO UPDATE SET body = excluded.body",
            params![chat, body],
        )?;
        Ok(())
    }
}

fn rows_of(conn: &rusqlite::Connection) -> Result<Vec<CopilotChatRow>, Error> {
    let mut st = conn.prepare_cached(
        "SELECT id, title, pinned, created, updated FROM copilot_chats ORDER BY pinned DESC, updated DESC, id",
    )?;
    let rows = st.query_map([], |r| {
        Ok(CopilotChatRow {
            id: r.get(0)?,
            title: r.get(1)?,
            pinned: r.get(2)?,
            created: r.get(3)?,
            updated: r.get(4)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: i64, pinned: bool, updated: i64) -> CopilotChatRow {
        CopilotChatRow { id, title: format!("Chat {id}"), pinned, created: 1, updated }
    }

    #[test]
    fn chats_list_pinned_first_then_newest_and_take_their_turns_with_them() {
        let s = Store::in_memory().unwrap();
        assert!(s.copilot_replace_chats(&[row(1, false, 10), row(2, true, 5), row(3, false, 30)]).unwrap());
        let ids: Vec<i64> = s.copilot_chats(10, 0).unwrap().iter().map(|r| r.id).collect();
        assert_eq!(ids, vec![2, 3, 1]);
        s.copilot_put_thread(1, "{}").unwrap();
        s.copilot_put_thread(3, "{}").unwrap();
        // The same list again changes nothing; without chat 1 its turns go.
        let same: Vec<_> = s.copilot_chats(10, 0).unwrap();
        assert!(!s.copilot_replace_chats(&same).unwrap());
        assert!(s.copilot_replace_chats(&[row(2, true, 5), row(3, false, 30)]).unwrap());
        assert_eq!(s.copilot_thread(1).unwrap(), None);
        assert_eq!(s.copilot_thread(3).unwrap().as_deref(), Some("{}"));
        s.copilot_remove_chat(3).unwrap();
        assert_eq!(s.copilot_chat_count().unwrap(), 1);
        assert_eq!(s.copilot_thread(3).unwrap(), None);
    }
}
