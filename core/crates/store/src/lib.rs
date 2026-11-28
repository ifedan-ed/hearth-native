//! hearth-core-store: the offline database of one account.
//!
//! One SQLite file per account, in the app's own data folder, opened in
//! WAL mode so reads never wait for a write. It is a cache: everything in
//! it came from Hearth and comes again, so deleting it loses nothing (the
//! sync engine's rule I12, held for every area). Migrations only go
//! forward and are numbered files in migrations/, compiled in.
//!
//! Reads are synchronous and small (a page of rows by index), so an app
//! can draw its first screen from here before any network answer: the
//! cold-start budget (plan 5.4) is met from this file.

use rusqlite::{Connection, OptionalExtension, params};
use std::path::Path;
use std::sync::Mutex;

/// The migrations, in order. A new one is a new file and a new line.
const MIGRATIONS: &[&str] = &[include_str!("../migrations/0001_files.sql")];

/// A store error: SQLite's, said plainly.
#[derive(Debug, thiserror::Error)]
#[error("offline store: {0}")]
pub struct Error(#[from] rusqlite::Error);

/// One entry of a folder as the cache holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Hearth's file id.
    pub id: i64,
    /// The path in the person's tree (`/Docs/a.pdf`).
    pub path: String,
    /// The last part of the path.
    pub name: String,
    /// A folder.
    pub is_dir: bool,
    /// Bytes (a folder's whole size).
    pub size: i64,
    /// Last change, Unix milliseconds.
    pub mtime_ms: i64,
    /// Changes whenever the content does.
    pub etag: String,
    /// The type Hearth found.
    pub mime: String,
    /// Marked as a favourite.
    pub favourite: bool,
    /// `""`, `"people"` or `"public"`.
    pub shared: String,
    /// Hearth can draw a preview of it.
    pub has_preview: bool,
}

/// What the cache knows about a listed folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    /// Hearth's id of the folder.
    pub id: i64,
    /// The folder's etag when it was listed.
    pub etag: String,
    /// When it was listed, Unix milliseconds.
    pub listed_at_ms: i64,
}

/// The offline database of one account.
pub struct Store {
    conn: Mutex<Connection>,
}

impl Store {
    /// Opens (or makes) the database at `path` and brings it up to date.
    pub fn open(path: &Path) -> Result<Self, Error> {
        let conn = Connection::open(path)?;
        Self::setup(conn)
    }

    /// A database in memory, for tests.
    pub fn in_memory() -> Result<Self, Error> {
        Self::setup(Connection::open_in_memory()?)
    }

    fn setup(mut conn: Connection) -> Result<Self, Error> {
        // WAL: readers never wait for the writer. NORMAL: a power cut may
        // lose the last commit, never corrupt the file, and the cache
        // refills from Hearth anyway.
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let have: usize = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        let tx = conn.transaction()?;
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(have) {
            tx.execute_batch(sql)?;
            tx.pragma_update(None, "user_version", i + 1)?;
        }
        tx.commit()?;
        Ok(Store { conn: Mutex::new(conn) })
    }

    fn conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        // A panic while holding the lock leaves SQLite consistent (each
        // write is a transaction), so a poisoned lock is still usable.
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Replaces a folder's rows with a new listing, in one transaction.
    /// Answers whether anything the apps show changed, so they redraw
    /// only then.
    pub fn replace_folder(&self, parent: &str, folder: &Folder, children: &[Entry]) -> Result<bool, Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let before: Vec<(String, String, bool, i64)> = {
            let mut st =
                tx.prepare_cached("SELECT path, etag, favourite, mtime FROM entries WHERE parent = ?1 ORDER BY path")?;
            st.query_map([parent], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<Result<_, _>>()?
        };
        let mut after: Vec<(String, String, bool, i64)> =
            children.iter().map(|e| (e.path.clone(), e.etag.clone(), e.favourite, e.mtime_ms)).collect();
        after.sort();
        // A folder listed for the first time is a change even when empty:
        // the app is waiting to learn it is empty, not that it is unchanged.
        let first: bool = tx
            .prepare_cached("SELECT NOT EXISTS (SELECT 1 FROM folders WHERE path = ?1)")?
            .query_row([parent], |r| r.get(0))?;
        let changed = first || before != after;
        if changed {
            tx.execute("DELETE FROM entries WHERE parent = ?1", [parent])?;
            let mut ins = tx.prepare_cached(
                "INSERT OR REPLACE INTO entries (path, parent, id, name, is_dir, size, mtime, etag, mime, favourite, shared, has_preview)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            )?;
            for e in children {
                ins.execute(params![
                    e.path,
                    parent,
                    e.id,
                    e.name,
                    e.is_dir,
                    e.size,
                    e.mtime_ms,
                    e.etag,
                    e.mime,
                    e.favourite,
                    e.shared,
                    e.has_preview
                ])?;
            }
        }
        tx.execute(
            "INSERT INTO folders (path, id, etag, listed_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (path) DO UPDATE SET id = excluded.id, etag = excluded.etag, listed_at = excluded.listed_at",
            params![parent, folder.id, folder.etag, folder.listed_at_ms],
        )?;
        tx.commit()?;
        Ok(changed)
    }

    /// The folder as last listed, if it ever was.
    pub fn folder(&self, path: &str) -> Result<Option<Folder>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached("SELECT id, etag, listed_at FROM folders WHERE path = ?1")?;
        Ok(st
            .query_row([path], |r| Ok(Folder { id: r.get(0)?, etag: r.get(1)?, listed_at_ms: r.get(2)? }))
            .optional()?)
    }

    /// How many entries the cached folder has.
    pub fn count(&self, parent: &str) -> Result<u64, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached("SELECT count(*) FROM entries WHERE parent = ?1")?;
        Ok(st.query_row([parent], |r| r.get(0))?)
    }

    /// A page of the cached folder in display order: folders first, then
    /// by name.
    pub fn page(&self, parent: &str, offset: u64, limit: u64) -> Result<Vec<Entry>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(
            "SELECT id, path, name, is_dir, size, mtime, etag, mime, favourite, shared, has_preview
             FROM entries WHERE parent = ?1
             ORDER BY is_dir DESC, name COLLATE NOCASE, name LIMIT ?2 OFFSET ?3",
        )?;
        let rows = st.query_map(params![parent, limit as i64, offset as i64], |r| {
            Ok(Entry {
                id: r.get(0)?,
                path: r.get(1)?,
                name: r.get(2)?,
                is_dir: r.get(3)?,
                size: r.get(4)?,
                mtime_ms: r.get(5)?,
                etag: r.get(6)?,
                mime: r.get(7)?,
                favourite: r.get(8)?,
                shared: r.get(9)?,
                has_preview: r.get(10)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}

#[cfg(test)]
mod tests;
