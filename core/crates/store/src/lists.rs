//! Lists that are not folders (favourites, recent, shared with one and by
//! one, a search on Hearth), each replaced whole when read again and
//! paged like a folder.

use super::{Entry, Error, Sort, Store, now_ms};
use rusqlite::{OptionalExtension, params};

/// One row of a list: the entry, and for shares who shares it, the role
/// and the share's id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListRow {
    /// The entry (its `path` is empty for a share not in one's files yet).
    pub entry: Entry,
    /// Shares: the sharer's (or for one's own, the recipient's) name.
    pub owner: String,
    /// Shares: `view`, `edit`, `custom`, `upload`; empty elsewhere.
    pub role: String,
    /// Shares: the share's id (0 elsewhere).
    pub share_id: i64,
    /// When it was shared, or changed; Unix milliseconds.
    pub at_ms: i64,
}

impl Store {
    /// Replaces a list's rows. Answers whether anything changed.
    pub fn replace_list(&self, list: &str, rows: &[ListRow]) -> Result<bool, Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let before = read(&tx, list, None, 0, u64::MAX)?;
        let known: bool = tx.query_row("SELECT EXISTS (SELECT 1 FROM lists WHERE list = ?1)", [list], |r| r.get(0))?;
        tx.execute(
            "INSERT INTO lists (list, listed_at) VALUES (?1, ?2) ON CONFLICT (list) DO UPDATE SET listed_at = excluded.listed_at",
            params![list, now_ms()],
        )?;
        let changed = !known || before != rows;
        if changed {
            tx.execute("DELETE FROM list_rows WHERE list = ?1", [list])?;
            let mut ins = tx.prepare_cached(
                "INSERT INTO list_rows (list, pos, id, path, name, is_dir, size, mtime, etag, mime, favourite, shared,
                     has_preview, perms, owner, role, share_id, at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)",
            )?;
            for (i, r) in rows.iter().enumerate() {
                let e = &r.entry;
                ins.execute(params![
                    list,
                    i as i64,
                    e.id,
                    e.path,
                    e.name,
                    e.is_dir,
                    e.size,
                    e.mtime_ms,
                    e.etag,
                    e.mime,
                    e.favourite,
                    e.shared,
                    e.has_preview,
                    e.perms,
                    r.owner,
                    r.role,
                    r.share_id,
                    r.at_ms
                ])?;
            }
        }
        tx.commit()?;
        Ok(changed)
    }

    /// Whether the list was ever read on this device.
    pub fn list_known(&self, list: &str) -> Result<bool, Error> {
        let conn = self.conn();
        Ok(conn.query_row("SELECT 1 FROM lists WHERE list = ?1", [list], |_| Ok(())).optional()?.is_some())
    }

    /// How many rows the list has.
    pub fn list_count(&self, list: &str) -> Result<u64, Error> {
        Ok(self.conn().query_row("SELECT count(*) FROM list_rows WHERE list = ?1", [list], |r| r.get(0))?)
    }

    /// A page of the list: in `sort`'s order, or with None in Hearth's
    /// (Home's recent files, newest first).
    pub fn list_page(&self, list: &str, sort: Option<&Sort>, offset: u64, limit: u64) -> Result<Vec<ListRow>, Error> {
        read(&self.conn(), list, sort, offset, limit)
    }

    /// The entry of `path` as some list holds it (Recent, Favourites, a
    /// share, a search), for a file whose folder was never read: what a
    /// thumbnail needs (its id, etag and whether Hearth has a preview).
    /// Lists are short, so this reads them as they are.
    pub fn listed_entry(&self, path: &str) -> Result<Option<Entry>, Error> {
        if path.is_empty() {
            return Ok(None);
        }
        let conn = self.conn();
        let mut st = conn.prepare_cached(
            "SELECT id, path, name, is_dir, size, mtime, etag, mime, favourite, shared, has_preview, perms
             FROM list_rows WHERE path = ?1 ORDER BY at DESC LIMIT 1",
        )?;
        Ok(st
            .query_row([path], |r| {
                let path: String = r.get(1)?;
                Ok(Entry {
                    id: r.get(0)?,
                    parent: super::parent_of(&path),
                    path,
                    name: r.get(2)?,
                    is_dir: r.get(3)?,
                    size: r.get(4)?,
                    mtime_ms: r.get(5)?,
                    etag: r.get(6)?,
                    mime: r.get(7)?,
                    favourite: r.get(8)?,
                    shared: r.get(9)?,
                    has_preview: r.get(10)?,
                    perms: r.get(11)?,
                })
            })
            .optional()?)
    }
}

/// A page of a list's rows. Lists are short (a hundred recent files, a
/// search's answer), so a sort other than Hearth's is a sort of the list.
fn read(
    conn: &rusqlite::Connection,
    list: &str,
    sort: Option<&Sort>,
    offset: u64,
    limit: u64,
) -> Result<Vec<ListRow>, Error> {
    let order = sort.map(|s| format!("{}, pos", s.order(""))).unwrap_or_else(|| "pos".into());
    let mut st = conn.prepare_cached(&format!(
        "SELECT id, path, name, is_dir, size, mtime, etag, mime, favourite, shared, has_preview, perms,
                owner, role, share_id, at
         FROM list_rows WHERE list = ?1 ORDER BY {order} LIMIT ?2 OFFSET ?3"
    ))?;
    let limit = i64::try_from(limit).unwrap_or(i64::MAX);
    let rows = st.query_map(params![list, limit, offset as i64], |r| {
        let path: String = r.get(1)?;
        Ok(ListRow {
            entry: Entry {
                id: r.get(0)?,
                parent: if path.is_empty() { String::new() } else { super::parent_of(&path) },
                path,
                name: r.get(2)?,
                is_dir: r.get(3)?,
                size: r.get(4)?,
                mtime_ms: r.get(5)?,
                etag: r.get(6)?,
                mime: r.get(7)?,
                favourite: r.get(8)?,
                shared: r.get(9)?,
                has_preview: r.get(10)?,
                perms: r.get(11)?,
            },
            owner: r.get(12)?,
            role: r.get(13)?,
            share_id: r.get(14)?,
            at_ms: r.get(15)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}
