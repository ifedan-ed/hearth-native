//! The contacts', calendars' and tasks' last agreed versions (migration
//! 0003): per collection the sync token and ctag, per resource its ETag
//! and text. hearth-core-dav reads them as the base of a merge and writes
//! a whole sync's result in one transaction, once the platform has stored
//! what the sync gave it, so a sync cut short is simply run again.

use super::{Error, Store};
use rusqlite::{OptionalExtension, params};

/// A collection's sync position.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DavState {
    /// The sync token (empty: never synced).
    pub token: String,
    /// The ctag seen with it.
    pub ctag: String,
}

/// A resource as last agreed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DavItem {
    /// Its ETag.
    pub etag: String,
    /// Its text.
    pub raw: String,
}

/// What one sync of a collection settled, written at once.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DavSaved {
    /// The collection.
    pub collection: String,
    /// Its new position.
    pub state: DavState,
    /// Resources now on both sides: href, ETag, text.
    pub items: Vec<(String, DavItem)>,
    /// Resources gone from both sides.
    pub removed: Vec<String>,
}

impl Store {
    /// A collection's sync position (the default if never synced).
    pub fn dav_state(&self, collection: &str) -> Result<DavState, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached("SELECT token, ctag FROM dav_collections WHERE href = ?1")?;
        Ok(st
            .query_row([collection], |r| Ok(DavState { token: r.get(0)?, ctag: r.get(1)? }))
            .optional()?
            .unwrap_or_default())
    }

    /// A resource as last agreed.
    pub fn dav_item(&self, href: &str) -> Result<Option<DavItem>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached("SELECT etag, raw FROM dav_items WHERE href = ?1")?;
        Ok(st.query_row([href], |r| Ok(DavItem { etag: r.get(0)?, raw: r.get(1)? })).optional()?)
    }

    /// Every resource of a collection with its ETag.
    pub fn dav_etags(&self, collection: &str) -> Result<Vec<(String, String)>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached("SELECT href, etag FROM dav_items WHERE collection = ?1 ORDER BY href")?;
        let rows = st.query_map([collection], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Writes one sync's result in a transaction.
    pub fn dav_save(&self, s: &DavSaved) -> Result<(), Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO dav_collections (href, token, ctag) VALUES (?1, ?2, ?3)
             ON CONFLICT (href) DO UPDATE SET token = excluded.token, ctag = excluded.ctag",
            params![s.collection, s.state.token, s.state.ctag],
        )?;
        {
            let mut put = tx.prepare_cached(
                "INSERT INTO dav_items (href, collection, etag, raw) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (href) DO UPDATE SET collection = excluded.collection, etag = excluded.etag, raw = excluded.raw",
            )?;
            for (href, item) in &s.items {
                put.execute(params![href, s.collection, item.etag, item.raw])?;
            }
            let mut del = tx.prepare_cached("DELETE FROM dav_items WHERE href = ?1")?;
            for href in &s.removed {
                del.execute([href])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Forgets a collection and its resources (removed on Hearth, or the
    /// system account taken off the device).
    pub fn dav_forget(&self, collection: &str) -> Result<(), Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM dav_items WHERE collection = ?1", [collection])?;
        tx.execute("DELETE FROM dav_collections WHERE href = ?1", [collection])?;
        tx.commit()?;
        Ok(())
    }

    /// The collections synced so far.
    pub fn dav_collections(&self) -> Result<Vec<String>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached("SELECT href FROM dav_collections ORDER BY href")?;
        let rows = st.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sync_is_saved_and_forgotten_whole() {
        let s = Store::in_memory().unwrap();
        assert_eq!(s.dav_state("/c/").unwrap(), DavState::default());
        let item = |e: &str| DavItem { etag: e.into(), raw: format!("raw {e}") };
        s.dav_save(&DavSaved {
            collection: "/c/".into(),
            state: DavState { token: "t1".into(), ctag: "c1".into() },
            items: vec![("/c/a.vcf".into(), item("1")), ("/c/b.vcf".into(), item("2"))],
            removed: vec![],
        })
        .unwrap();
        s.dav_save(&DavSaved {
            collection: "/c/".into(),
            state: DavState { token: "t2".into(), ctag: "c2".into() },
            items: vec![("/c/a.vcf".into(), item("3"))],
            removed: vec!["/c/b.vcf".into()],
        })
        .unwrap();
        assert_eq!(s.dav_state("/c/").unwrap().token, "t2");
        assert_eq!(s.dav_etags("/c/").unwrap(), vec![("/c/a.vcf".to_string(), "3".to_string())]);
        assert_eq!(s.dav_item("/c/a.vcf").unwrap().unwrap().raw, "raw 3");
        assert_eq!(s.dav_collections().unwrap(), vec!["/c/".to_string()]);
        s.dav_forget("/c/").unwrap();
        assert!(s.dav_item("/c/a.vcf").unwrap().is_none());
        assert!(s.dav_collections().unwrap().is_empty());
    }
}
