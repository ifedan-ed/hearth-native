//! Files whose bytes are on the device, and what the person pinned.
//!
//! A copy is kept (the person pinned it or a folder above it) or only
//! cached (it was opened): cached copies are the first to go when the
//! copies outgrow their room ([`Store::evictable`]).

use super::{Error, Store, below, now_ms};
use rusqlite::{OptionalExtension, params};

/// The bytes of one file on the device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copy {
    /// The file's path on Hearth.
    pub path: String,
    /// Hearth's id.
    pub id: i64,
    /// The file on the device, relative to the copies' folder.
    pub local: String,
    /// The etag of the bytes held.
    pub etag: String,
    /// Bytes.
    pub size: i64,
    /// Kept on purpose (pinned).
    pub kept: bool,
    /// Last opened, Unix milliseconds.
    pub used_at_ms: i64,
}

impl Store {
    /// The copy of a file, if one is on the device.
    pub fn copy(&self, path: &str) -> Result<Option<Copy>, Error> {
        let conn = self.conn();
        let mut st =
            conn.prepare_cached("SELECT path, id, local, etag, size, kept, used_at FROM copies WHERE path = ?1")?;
        Ok(st.query_row([path], copy_of).optional()?)
    }

    /// Records a copy (new bytes, or the same bytes now kept or opened).
    pub fn put_copy(&self, c: &Copy) -> Result<(), Error> {
        self.conn().execute(
            "INSERT INTO copies (path, id, local, etag, size, kept, used_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT (path) DO UPDATE SET id = excluded.id, local = excluded.local, etag = excluded.etag,
                 size = excluded.size, kept = excluded.kept, used_at = excluded.used_at",
            params![c.path, c.id, c.local, c.etag, c.size, c.kept, c.used_at_ms],
        )?;
        Ok(())
    }

    /// Notes that a copy was opened now.
    pub fn use_copy(&self, path: &str) -> Result<(), Error> {
        self.conn().execute("UPDATE copies SET used_at = ?2 WHERE path = ?1", params![path, now_ms()])?;
        Ok(())
    }

    /// Forgets a copy; answers it so its bytes can be removed.
    pub fn remove_copy(&self, path: &str) -> Result<Option<Copy>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(
            "DELETE FROM copies WHERE path = ?1 RETURNING path, id, local, etag, size, kept, used_at",
        )?;
        Ok(st.query_row([path], copy_of).optional()?)
    }

    /// Every kept copy at or below `path`.
    pub fn copies_below(&self, path: &str) -> Result<Vec<Copy>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(
            "SELECT path, id, local, etag, size, kept, used_at FROM copies WHERE path = ?1 OR path LIKE ?2 ESCAPE '\\'",
        )?;
        let rows = st.query_map(params![path, below(path)], copy_of)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Sets whether the copies at or below `path` are kept.
    pub fn set_kept_below(&self, path: &str, kept: bool) -> Result<(), Error> {
        self.conn().execute(
            "UPDATE copies SET kept = ?3 WHERE path = ?1 OR path LIKE ?2 ESCAPE '\\'",
            params![path, below(path), kept],
        )?;
        Ok(())
    }

    /// Cached (not kept) copies, oldest use first, once their bytes pass
    /// `room`: what to remove to fit.
    pub fn evictable(&self, room: i64) -> Result<Vec<Copy>, Error> {
        let conn = self.conn();
        let total: i64 =
            conn.query_row("SELECT coalesce(sum(size), 0) FROM copies WHERE kept = 0", [], |r| r.get(0))?;
        let mut over = total - room;
        if over <= 0 {
            return Ok(Vec::new());
        }
        let mut st = conn.prepare_cached(
            "SELECT path, id, local, etag, size, kept, used_at FROM copies WHERE kept = 0 ORDER BY used_at",
        )?;
        let mut out = Vec::new();
        for c in st.query_map([], copy_of)? {
            let c = c?;
            over -= c.size;
            out.push(c);
            if over <= 0 {
                break;
            }
        }
        Ok(out)
    }

    /// Bytes held on the device: (kept, cached).
    pub fn copies_size(&self) -> Result<(i64, i64), Error> {
        Ok(self.conn().query_row(
            "SELECT coalesce(sum(size) FILTER (WHERE kept = 1), 0), coalesce(sum(size) FILTER (WHERE kept = 0), 0) FROM copies",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?)
    }

    /// Pins `path` (a file, or a folder and everything below it).
    pub fn pin(&self, path: &str, is_dir: bool) -> Result<(), Error> {
        self.conn().execute(
            "INSERT INTO pins (path, is_dir) VALUES (?1, ?2) ON CONFLICT (path) DO UPDATE SET is_dir = excluded.is_dir",
            params![path, is_dir],
        )?;
        Ok(())
    }

    /// Unpins `path` and every pin below it.
    pub fn unpin(&self, path: &str) -> Result<(), Error> {
        self.conn()
            .execute("DELETE FROM pins WHERE path = ?1 OR path LIKE ?2 ESCAPE '\\'", params![path, below(path)])?;
        Ok(())
    }

    /// Every copy on the device, kept or opened (removing every download).
    pub fn all_copies(&self) -> Result<Vec<Copy>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached("SELECT path, id, local, etag, size, kept, used_at FROM copies")?;
        let rows = st.query_map([], copy_of)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Removes every pin.
    pub fn unpin_all(&self) -> Result<(), Error> {
        self.conn().execute("DELETE FROM pins", [])?;
        Ok(())
    }

    /// Every pin: (path, is a folder).
    pub fn pins(&self) -> Result<Vec<(String, bool)>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached("SELECT path, is_dir FROM pins ORDER BY path")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The pin that keeps `path` offline: itself, or the nearest pinned
    /// folder above it.
    pub fn pinned_by(&self, path: &str) -> Result<Option<String>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(
            "SELECT path FROM pins WHERE path = ?1 OR (is_dir = 1 AND (path = '/' OR ?1 LIKE replace(replace(replace(path, '\\', '\\\\'), '%', '\\%'), '_', '\\_') || '/%' ESCAPE '\\'))
             ORDER BY length(path) DESC LIMIT 1",
        )?;
        Ok(st.query_row([path], |r| r.get(0)).optional()?)
    }
}

fn copy_of(r: &rusqlite::Row<'_>) -> rusqlite::Result<Copy> {
    Ok(Copy {
        path: r.get(0)?,
        id: r.get(1)?,
        local: r.get(2)?,
        etag: r.get(3)?,
        size: r.get(4)?,
        kept: r.get(5)?,
        used_at_ms: r.get(6)?,
    })
}
