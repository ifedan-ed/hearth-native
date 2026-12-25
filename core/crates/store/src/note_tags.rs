//! Tags in Notes (migration 0021): a page's own list, every tag with its
//! number of pages, and the pages of the tags opened on this device. The
//! pages of a tag are listed by [`super::NoteScope::Tag`].
//! hearth-core-notes decides what goes in; this module only keeps it.

use super::{Error, Store};
use rusqlite::params;

/// A tag and how many pages have it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteTag {
    /// The tag, without `#`.
    pub tag: String,
    /// The pages that have it, or one under it.
    pub count: i64,
}

/// What a tag is compared by: "Home" and "home" are one.
pub(crate) fn key(tag: &str) -> String {
    tag.to_lowercase()
}

impl Store {
    /// A page's own list of tags, in its order.
    pub fn note_tags(&self, page: &str) -> Result<Vec<String>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached("SELECT tag FROM note_tags WHERE id = ?1 ORDER BY pos")?;
        let rows = st.query_map(params![page], |r| r.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Replaces a page's own list of tags.
    pub fn set_note_tags(&self, page: &str, tags: &[String]) -> Result<(), Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM note_tags WHERE id = ?1", params![page])?;
        for (pos, tag) in tags.iter().enumerate() {
            tx.execute("INSERT INTO note_tags (id, pos, tag) VALUES (?1, ?2, ?3)", params![page, pos as i64, tag])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// The pages the device keeps an own list of tags for.
    pub fn tagged_note_pages(&self) -> Result<Vec<String>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached("SELECT DISTINCT id FROM note_tags ORDER BY id")?;
        let rows = st.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Every tag by name, as last known.
    pub fn note_tag_list(&self) -> Result<Vec<NoteTag>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached("SELECT tag, count FROM note_tag_list ORDER BY key")?;
        let rows = st.query_map([], |r| Ok(NoteTag { tag: r.get(0)?, count: r.get(1)? }))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Replaces the list of tags with Hearth's; the kept pages of tags no
    /// longer on it go.
    pub fn put_note_tag_list(&self, tags: &[NoteTag]) -> Result<(), Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM note_tag_list", [])?;
        for t in tags {
            tx.execute(
                "INSERT OR REPLACE INTO note_tag_list (key, tag, count) VALUES (?1, ?2, ?3)",
                params![key(&t.tag), t.tag, t.count],
            )?;
        }
        tx.execute("DELETE FROM note_tag_pages WHERE key NOT IN (SELECT key FROM note_tag_list)", [])?;
        tx.commit()?;
        Ok(())
    }

    /// The tags opened on this device whose kept pages are not as many as
    /// the list of tags says.
    pub fn stale_note_tags(&self) -> Result<Vec<String>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(
            "SELECT l.tag FROM note_tag_list l JOIN (SELECT key, count(*) AS held FROM note_tag_pages GROUP BY key) p \
             ON p.key = l.key WHERE p.held <> l.count ORDER BY l.key",
        )?;
        let rows = st.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Replaces the kept pages of a tag.
    pub fn put_note_tag_pages(&self, tag: &str, pages: &[String]) -> Result<(), Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM note_tag_pages WHERE key = ?1", params![key(tag)])?;
        for id in pages {
            tx.execute("INSERT OR IGNORE INTO note_tag_pages (key, id) VALUES (?1, ?2)", params![key(tag), id])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// A page has a tag now that it did not have: the list of tags and the
    /// tag's pages say so before Hearth does.
    pub fn note_tag_gained(&self, tag: &str, page: &str) -> Result<(), Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO note_tag_list (key, tag, count) VALUES (?1, ?2, 1) \
             ON CONFLICT (key) DO UPDATE SET count = count + 1",
            params![key(tag), tag],
        )?;
        tx.execute("INSERT OR IGNORE INTO note_tag_pages (key, id) VALUES (?1, ?2)", params![key(tag), page])?;
        tx.commit()?;
        Ok(())
    }

    /// A page lost a tag it had (see [`Store::note_tag_gained`]); a tag no
    /// page has is gone.
    pub fn note_tag_lost(&self, tag: &str, page: &str) -> Result<(), Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute("UPDATE note_tag_list SET count = count - 1 WHERE key = ?1", params![key(tag)])?;
        tx.execute("DELETE FROM note_tag_list WHERE count < 1", [])?;
        tx.execute("DELETE FROM note_tag_pages WHERE key = ?1 AND id = ?2", params![key(tag), page])?;
        tx.commit()?;
        Ok(())
    }
}
