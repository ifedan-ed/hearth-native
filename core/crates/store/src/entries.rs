//! Folders as Hearth listed them, one row per entry, with the store's
//! change numbers (for the system's file browsers) and the names index
//! (search on the device).

use super::{ENTRY_COLS, Entry, Error, Folder, Sort, Store, below, entry_of, next_seq, rebase};
use rusqlite::{OptionalExtension, params};
use std::collections::HashMap;

/// What a new listing did to the cache.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listing {
    /// Anything the apps show changed: redraw.
    pub changed: bool,
    /// Entries that left (with what was cached below a folder that left),
    /// so their bytes on the device can go too.
    pub removed: Vec<Entry>,
}

/// What changed since a change number: the rows changed or added, and
/// the ids that left.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Changes {
    /// Rows with a change number above the one asked for.
    pub updated: Vec<Entry>,
    /// Hearth ids that left the cache since.
    pub gone: Vec<i64>,
    /// The number to ask from next time.
    pub seq: i64,
    /// More rows wait past `limit`: ask again from `seq`.
    pub more: bool,
}

impl Store {
    /// Replaces a folder's rows with a new listing, in one transaction:
    /// rows that did not change keep their change number, new and changed
    /// rows take the next, and rows that left (with everything cached
    /// below a folder that left) are removed and recorded as gone.
    pub fn replace_folder(&self, parent: &str, folder: &Folder, children: &[Entry]) -> Result<Listing, Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        // The rows as they were, by path, as a hash each (not the rows
        // themselves: a folder of 10,000 entries is compared without holding
        // a second copy of it).
        let before: HashMap<String, u64> = {
            let mut st = tx.prepare_cached(&format!("SELECT {ENTRY_COLS} FROM entries WHERE parent = ?1"))?;
            st.query_map([parent], entry_of)?
                .map(|r| r.map(|e| (e.path.clone(), digest(&e))))
                .collect::<Result<_, _>>()?
        };
        // A folder listed for the first time is a change even when empty:
        // the app is waiting to learn it is empty, not that it is unchanged.
        let first: bool = tx
            .prepare_cached("SELECT NOT EXISTS (SELECT 1 FROM folders WHERE path = ?1)")?
            .query_row([parent], |r| r.get(0))?;
        let mut out = Listing { changed: first, removed: Vec::new() };
        let mut seen = std::collections::HashSet::new();
        for e in children {
            seen.insert(e.path.as_str());
            let mut e = e.clone();
            e.parent = parent.to_string();
            if before.get(&e.path) == Some(&digest(&e)) {
                continue;
            }
            out.changed = true;
            upsert(&tx, &e)?;
        }
        let left: Vec<&String> = before.keys().filter(|p| !seen.contains(p.as_str())).collect();
        for path in left {
            let e = {
                let mut st = tx.prepare_cached(&format!("SELECT {ENTRY_COLS} FROM entries WHERE path = ?1"))?;
                st.query_row([path], entry_of)?
            };
            out.changed = true;
            out.removed.extend(remove_tree(&tx, &e)?);
        }
        tx.execute(
            "INSERT INTO folders (path, id, etag, listed_at, validator) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (path) DO UPDATE SET id = excluded.id, etag = excluded.etag,
                 listed_at = excluded.listed_at, validator = excluded.validator",
            params![parent, folder.id, folder.etag, folder.listed_at_ms, folder.validator],
        )?;
        tx.commit()?;
        Ok(out)
    }

    /// Hearth said the folder is as listed (304): only the time moves.
    pub fn touch_folder(&self, path: &str, listed_at_ms: i64) -> Result<(), Error> {
        self.conn().execute("UPDATE folders SET listed_at = ?2 WHERE path = ?1", params![path, listed_at_ms])?;
        Ok(())
    }

    /// The folder as last listed, if it ever was.
    pub fn folder(&self, path: &str) -> Result<Option<Folder>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached("SELECT id, etag, listed_at, validator FROM folders WHERE path = ?1")?;
        Ok(st
            .query_row([path], |r| {
                Ok(Folder { id: r.get(0)?, etag: r.get(1)?, listed_at_ms: r.get(2)?, validator: r.get(3)? })
            })
            .optional()?)
    }

    /// The names of the cached folder's entries.
    pub fn names_in(&self, parent: &str) -> Result<Vec<String>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached("SELECT name FROM entries WHERE parent = ?1")?;
        let names = st.query_map([parent], |r| r.get(0))?.collect::<Result<Vec<String>, _>>()?;
        Ok(names)
    }

    /// How many entries the cached folder has.
    pub fn count(&self, parent: &str) -> Result<u64, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached("SELECT count(*) FROM entries WHERE parent = ?1")?;
        Ok(st.query_row([parent], |r| r.get(0))?)
    }

    /// A page of the cached folder in `sort`'s order.
    ///
    /// Folders first is read as two ranges of the sort's index (the
    /// folders', then the files'), each walked forwards or backwards: a
    /// single ORDER BY with folders first and a descending key would mix
    /// directions, which no index serves, and SQLite would sort the whole
    /// folder for every page. Folders among the files is one ORDER BY
    /// (a sort of the folder; measured within the first-rows budget).
    pub fn page(&self, parent: &str, sort: &Sort, offset: u64, limit: u64) -> Result<Vec<Entry>, Error> {
        let conn = self.conn();
        if !sort.folders_first {
            let mut st = conn.prepare_cached(&format!(
                "SELECT {ENTRY_COLS} FROM entries WHERE parent = ?1 ORDER BY {} LIMIT ?2 OFFSET ?3",
                sort.terms("")
            ))?;
            let rows = st.query_map(params![parent, limit as i64, offset as i64], entry_of)?;
            return Ok(rows.collect::<Result<_, _>>()?);
        }
        let dirs: u64 = conn
            .prepare_cached("SELECT count(*) FROM entries WHERE parent = ?1 AND is_dir = 1")?
            .query_row([parent], |r| r.get(0))?;
        let mut st = conn.prepare_cached(&format!(
            "SELECT {ENTRY_COLS} FROM entries WHERE parent = ?1 AND is_dir = ?2 ORDER BY {} LIMIT ?3 OFFSET ?4",
            sort.terms("")
        ))?;
        let mut out = Vec::with_capacity(limit.min(1_000) as usize);
        if offset < dirs {
            let rows = st.query_map(params![parent, true, limit.min(dirs - offset) as i64, offset as i64], entry_of)?;
            for r in rows {
                out.push(r?);
            }
        }
        let left = limit - out.len() as u64;
        if left > 0 {
            let from = offset.saturating_sub(dirs);
            let rows = st.query_map(params![parent, false, left as i64, from as i64], entry_of)?;
            for r in rows {
                out.push(r?);
            }
        }
        Ok(out)
    }

    /// One cached entry by path.
    pub fn entry(&self, path: &str) -> Result<Option<Entry>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(&format!("SELECT {ENTRY_COLS} FROM entries WHERE path = ?1"))?;
        Ok(st.query_row([path], entry_of).optional()?)
    }

    /// One cached entry by Hearth's id.
    pub fn entry_by_id(&self, id: i64) -> Result<Option<Entry>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(&format!("SELECT {ENTRY_COLS} FROM entries WHERE id = ?1 LIMIT 1"))?;
        Ok(st.query_row([id], entry_of).optional()?)
    }

    /// Hearth's id of a listed folder (the top one included, which is no
    /// row of any folder).
    pub fn folder_id(&self, path: &str) -> Result<Option<i64>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached("SELECT id FROM folders WHERE path = ?1")?;
        if let Some(id) = st.query_row([path], |r| r.get(0)).optional()? {
            return Ok(Some(id));
        }
        let mut st = conn.prepare_cached("SELECT id FROM entries WHERE path = ?1")?;
        Ok(st.query_row([path], |r| r.get(0)).optional()?)
    }

    /// The path of a listed folder by its id (the top one included).
    pub fn folder_path(&self, id: i64) -> Result<Option<String>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached("SELECT path FROM folders WHERE id = ?1 LIMIT 1")?;
        Ok(st.query_row([id], |r| r.get(0)).optional()?)
    }

    /// Writes one entry as Hearth now has it (an upload finished, a folder
    /// made, a move answered), with a new change number.
    pub fn put_entry(&self, e: &Entry) -> Result<(), Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        upsert(&tx, e)?;
        tx.commit()?;
        Ok(())
    }

    /// Removes an entry and everything cached below it; answers what left.
    pub fn remove_entry(&self, path: &str) -> Result<Vec<Entry>, Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let e = {
            let mut st = tx.prepare_cached(&format!("SELECT {ENTRY_COLS} FROM entries WHERE path = ?1"))?;
            st.query_row([path], entry_of).optional()?
        };
        let out = match e {
            Some(e) => remove_tree(&tx, &e)?,
            None => Vec::new(),
        };
        tx.commit()?;
        Ok(out)
    }

    /// Moves an entry (and, for a folder, everything cached below it) to
    /// `to`, as Hearth will once the move is sent: rows, listed folders,
    /// copies and pins follow. Every moved row takes a change number.
    pub fn move_entry(&self, from: &str, to: &str) -> Result<(), Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let rows: Vec<Entry> = {
            let mut st = tx.prepare_cached(&format!(
                "SELECT {ENTRY_COLS} FROM entries WHERE path = ?1 OR path LIKE ?2 ESCAPE '\\'"
            ))?;
            st.query_map(params![from, below(from)], entry_of)?.collect::<Result<_, _>>()?
        };
        for mut e in rows {
            tx.execute("DELETE FROM entries WHERE path = ?1", [&e.path])?;
            if e.path == from {
                e.parent = super::parent_of(to);
                e.name = to.rsplit('/').next().unwrap_or(to).to_string();
            } else {
                e.parent = rebase(&e.parent, from, to);
            }
            e.path = rebase(&e.path, from, to);
            upsert(&tx, &e)?;
        }
        for table in ["folders", "copies", "pins"] {
            tx.execute(
                &format!(
                    "UPDATE {table} SET path = ?3 || substr(path, length(?1) + 1)
                     WHERE path = ?1 OR path LIKE ?2 ESCAPE '\\'"
                ),
                params![from, below(from), to],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Marks or unmarks a favourite in the cache.
    pub fn set_favourite(&self, path: &str, on: bool) -> Result<bool, Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let seq = next_seq(&tx)?;
        let n = tx.execute(
            "UPDATE entries SET favourite = ?2, seq = ?3 WHERE path = ?1 AND favourite != ?2",
            params![path, on, seq],
        )?;
        tx.execute("UPDATE list_rows SET favourite = ?2 WHERE path = ?1", params![path, on])?;
        // Unmarked, it is no favourite at once: the Favourites list kept
        // on the device loses its row here, not at the next reading from
        // Hearth (it stayed listed in Favourites after being unmarked
        // there). One marked is added when the list is read again: a row
        // needs what only Hearth's list says.
        if !on {
            tx.execute("DELETE FROM list_rows WHERE list = 'favourites' AND path = ?1", params![path])?;
        }
        tx.commit()?;
        Ok(n > 0)
    }

    /// The last change number given.
    pub fn seq(&self) -> Result<i64, Error> {
        Ok(self.conn().query_row("SELECT value FROM counters WHERE name = 'seq'", [], |r| r.get(0))?)
    }

    /// Rows changed and ids gone since `seq`, at most `limit` rows a call
    /// (in change order, so a caller that stops between calls loses
    /// nothing).
    pub fn changes_since(&self, seq: i64, limit: u64) -> Result<Changes, Error> {
        let conn = self.conn();
        let mut st = conn
            .prepare_cached(&format!("SELECT {ENTRY_COLS}, seq FROM entries WHERE seq > ?1 ORDER BY seq LIMIT ?2"))?;
        let mut last = seq;
        let mut updated = Vec::new();
        for row in st.query_map(params![seq, limit as i64 + 1], |r| Ok((entry_of(r)?, r.get::<_, i64>(13)?)))? {
            let (e, s) = row?;
            updated.push(e);
            last = last.max(s);
        }
        let more = updated.len() as u64 > limit;
        if more {
            updated.pop();
            // The page ends at the last row kept; gone ids up to it only.
            last = conn.query_row(
                "SELECT max(seq) FROM (SELECT seq FROM entries WHERE seq > ?1 ORDER BY seq LIMIT ?2)",
                params![seq, limit as i64],
                |r| r.get(0),
            )?;
        } else {
            last = last.max(conn.query_row("SELECT value FROM counters WHERE name = 'seq'", [], |r| r.get(0))?);
        }
        let mut st = conn.prepare_cached("SELECT id FROM gone WHERE seq > ?1 AND seq <= ?2 ORDER BY seq")?;
        let gone = st.query_map(params![seq, last], |r| r.get(0))?.collect::<Result<_, _>>()?;
        Ok(Changes { updated, gone, seq: last, more })
    }

    /// Entries whose names have words starting with the words of `q`:
    /// the `limit` best matches (folders first), in `sort`'s order.
    pub fn search(&self, q: &str, sort: &Sort, limit: u64) -> Result<Vec<Entry>, Error> {
        let Some(m) = fts_query(q) else { return Ok(Vec::new()) };
        let conn = self.conn();
        let cols = ENTRY_COLS.split(", ").map(|c| format!("e.{c}")).collect::<Vec<_>>().join(", ");
        let mut st = conn.prepare_cached(&format!(
            "SELECT {ENTRY_COLS} FROM (
                 SELECT {cols} FROM entries_names n JOIN entries e ON e.rowid = n.rowid
                 WHERE entries_names MATCH ?1 ORDER BY e.is_dir DESC, n.rank, e.name COLLATE NOCASE LIMIT ?2)
             ORDER BY {}",
            sort.order("")
        ))?;
        let rows = st.query_map(params![m, limit as i64], entry_of)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The entries the person pinned (each a file, or a folder kept with
    /// everything below it) that are in the cache, in `sort`'s order.
    pub fn pinned_entries(&self, sort: &Sort) -> Result<Vec<Entry>, Error> {
        let conn = self.conn();
        let cols = ENTRY_COLS.split(", ").map(|c| format!("e.{c}")).collect::<Vec<_>>().join(", ");
        let mut st = conn.prepare_cached(&format!(
            "SELECT {cols} FROM pins p JOIN entries e ON e.path = p.path ORDER BY {}",
            sort.order("e.")
        ))?;
        let rows = st.query_map([], entry_of)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Files (not folders) at or below `path`, for keeping a folder offline.
    pub fn files_below(&self, path: &str) -> Result<Vec<Entry>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(&format!(
            "SELECT {ENTRY_COLS} FROM entries WHERE is_dir = 0 AND (path = ?1 OR path LIKE ?2 ESCAPE '\\')"
        ))?;
        let rows = st.query_map(params![path, below(path)], entry_of)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Folders cached at or below `path` that were listed, for checking a
    /// kept folder again.
    pub fn folders_below(&self, path: &str) -> Result<Vec<String>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(
            "SELECT path FROM folders WHERE path = ?1 OR path LIKE ?2 ESCAPE '\\' ORDER BY length(path), path",
        )?;
        let rows = st.query_map(params![path, below(path)], |r| r.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}

/// A row's fingerprint, for "did the listing change it".
fn digest(e: &Entry) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    e.hash(&mut h);
    h.finish()
}

/// Writes one row with the next change number; it is no longer gone.
fn upsert(tx: &rusqlite::Transaction<'_>, e: &Entry) -> rusqlite::Result<()> {
    let seq = next_seq(tx)?;
    tx.prepare_cached(
        "INSERT INTO entries (path, parent, id, name, is_dir, size, mtime, etag, mime, favourite, shared, has_preview, perms, seq)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
         ON CONFLICT (path) DO UPDATE SET parent = excluded.parent, id = excluded.id, name = excluded.name,
             is_dir = excluded.is_dir, size = excluded.size, mtime = excluded.mtime, etag = excluded.etag,
             mime = excluded.mime, favourite = excluded.favourite, shared = excluded.shared,
             has_preview = excluded.has_preview, perms = excluded.perms, seq = excluded.seq",
    )?
    .execute(params![
        e.path,
        e.parent,
        e.id,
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
        seq
    ])?;
    tx.prepare_cached("DELETE FROM gone WHERE id = ?1")?.execute([e.id])?;
    Ok(())
}

/// Removes `e` and, for a folder, everything cached below it (rows and
/// listed folders); each id is recorded as gone. Answers what left.
fn remove_tree(tx: &rusqlite::Transaction<'_>, e: &Entry) -> rusqlite::Result<Vec<Entry>> {
    let mut out = vec![e.clone()];
    if e.is_dir {
        let mut st = tx.prepare_cached(&format!("SELECT {ENTRY_COLS} FROM entries WHERE path LIKE ?1 ESCAPE '\\'"))?;
        out.extend(st.query_map([below(&e.path)], entry_of)?.collect::<Result<Vec<_>, _>>()?);
        tx.execute("DELETE FROM entries WHERE path LIKE ?1 ESCAPE '\\'", [below(&e.path)])?;
        tx.execute("DELETE FROM folders WHERE path = ?1 OR path LIKE ?2 ESCAPE '\\'", params![e.path, below(&e.path)])?;
    }
    tx.execute("DELETE FROM entries WHERE path = ?1", [&e.path])?;
    let seq = next_seq(tx)?;
    let mut gone = tx.prepare_cached(
        "INSERT INTO gone (id, seq) VALUES (?1, ?2) ON CONFLICT (id) DO UPDATE SET seq = excluded.seq",
    )?;
    for r in &out {
        gone.execute(params![r.id, seq])?;
    }
    Ok(out)
}

/// The words of a search as an FTS5 query of word prefixes, each quoted
/// (a person's text is never FTS5 syntax). None when there are no words.
fn fts_query(q: &str) -> Option<String> {
    let words: Vec<String> = q
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| format!("\"{}\"*", w.replace('"', "")))
        .collect();
    if words.is_empty() { None } else { Some(words.join(" ")) }
}
