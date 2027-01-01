//! Changes made while Hearth could not be reached: applied to the cache
//! at once, kept here in order, and sent when Hearth answers again.

use super::{Error, Store, now_ms};
use rusqlite::{OptionalExtension, params};

/// A change waiting for Hearth.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PendingOp {
    /// Make a folder.
    Mkdir {
        /// Its path.
        path: String,
    },
    /// Move or rename.
    Move {
        /// From.
        from: String,
        /// To.
        to: String,
    },
    /// Delete (to Hearth's trash).
    Delete {
        /// Its path.
        path: String,
    },
    /// Mark or unmark a favourite.
    Favourite {
        /// Its path.
        path: String,
        /// Marked.
        on: bool,
    },
}

/// One queued change and where it stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pending {
    /// Its place in the queue.
    pub n: i64,
    /// The change.
    pub op: PendingOp,
    /// Hearth refused it; `error` holds its words. A refused change stays
    /// until the person drops it, so nothing is lost without being seen.
    pub refused: bool,
    /// Hearth's words, when refused.
    pub error: String,
}

impl Store {
    /// Queues a change.
    pub fn push_pending(&self, op: &PendingOp) -> Result<i64, Error> {
        let (kind, path, target, flag) = match op {
            PendingOp::Mkdir { path } => ("mkdir", path.as_str(), "", false),
            PendingOp::Move { from, to } => ("move", from.as_str(), to.as_str(), false),
            PendingOp::Delete { path } => ("delete", path.as_str(), "", false),
            PendingOp::Favourite { path, on } => ("favourite", path.as_str(), "", *on),
        };
        let conn = self.conn();
        conn.execute(
            "INSERT INTO pending (op, path, target, flag, state, error, created) VALUES (?1, ?2, ?3, ?4, 'waiting', '', ?5)",
            params![kind, path, target, flag, now_ms()],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// The first change still waiting.
    pub fn next_pending(&self) -> Result<Option<Pending>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(
            "SELECT n, op, path, target, flag, state, error FROM pending WHERE state = 'waiting' ORDER BY n LIMIT 1",
        )?;
        Ok(st.query_row([], pending_of).optional()?)
    }

    /// Every queued change, waiting and refused, in order.
    pub fn pending(&self) -> Result<Vec<Pending>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached("SELECT n, op, path, target, flag, state, error FROM pending ORDER BY n")?;
        let rows = st.query_map([], pending_of)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Hearth refused change `n`.
    pub fn refuse_pending(&self, n: i64, error: &str) -> Result<(), Error> {
        self.conn().execute("UPDATE pending SET state = 'refused', error = ?2 WHERE n = ?1", params![n, error])?;
        Ok(())
    }

    /// Change `n` is done (sent) or dropped.
    pub fn remove_pending(&self, n: i64) -> Result<(), Error> {
        self.conn().execute("DELETE FROM pending WHERE n = ?1", [n])?;
        Ok(())
    }

    /// A folder made offline ended up at `to` on Hearth instead of `from`
    /// (a file had the name): the changes still waiting and the uploads
    /// not sent yet that name `from` or anything below it name `to`.
    pub fn rebase_waiting(&self, from: &str, to: &str) -> Result<(), Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        for col in ["path", "target"] {
            tx.execute(
                &format!(
                    "UPDATE pending SET {col} = ?3 || substr({col}, length(?1) + 1)
                     WHERE state = 'waiting' AND ({col} = ?1 OR {col} LIKE ?2 ESCAPE '\\')"
                ),
                params![from, super::below(from), to],
            )?;
        }
        tx.execute(
            "UPDATE transfers SET remote = ?3 || substr(remote, length(?1) + 1)
             WHERE kind = 'upload' AND state IN ('queued', 'failed', 'conflict')
               AND remote LIKE ?2 ESCAPE '\\'",
            params![from, super::below(from), to],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Hearth moved `from` to `to`, and its version went from `old` to
    /// `new` (Hearth gives a moved file a new etag, its bytes the same):
    /// the uploads not sent yet go to the new place, and an edit made on
    /// the old version, and the device's copy, are of the new one.
    pub fn moved_on_hearth(&self, from: &str, to: &str, old: &str, new: &str) -> Result<(), Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute(
            "UPDATE transfers SET remote = ?3 || substr(remote, length(?1) + 1)
             WHERE kind = 'upload' AND state IN ('queued', 'failed', 'conflict')
               AND (remote = ?1 OR remote LIKE ?2 ESCAPE '\\')",
            params![from, super::below(from), to],
        )?;
        if !old.is_empty() {
            tx.execute(
                "UPDATE transfers SET base_etag = ?3
                 WHERE kind = 'upload' AND state IN ('queued', 'failed', 'conflict') AND remote = ?1 AND base_etag = ?2",
                params![to, old, new],
            )?;
            tx.execute("UPDATE copies SET etag = ?3 WHERE path = ?1 AND etag = ?2", params![to, old, new])?;
        }
        tx.commit()?;
        Ok(())
    }
}

fn pending_of(r: &rusqlite::Row<'_>) -> rusqlite::Result<Pending> {
    let kind: String = r.get(1)?;
    let path: String = r.get(2)?;
    let target: String = r.get(3)?;
    let flag: bool = r.get(4)?;
    let op = match kind.as_str() {
        "mkdir" => PendingOp::Mkdir { path },
        "move" => PendingOp::Move { from: path, to: target },
        "delete" => PendingOp::Delete { path },
        _ => PendingOp::Favourite { path, on: flag },
    };
    Ok(Pending { n: r.get(0)?, op, refused: r.get::<_, String>(5)? == "refused", error: r.get(6)? })
}
