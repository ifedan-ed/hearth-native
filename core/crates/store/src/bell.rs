//! The bell on the device (migration 0016): Hearth's notifications as it
//! last listed them, and the person's changes (read, delete, clear all)
//! applied at once and kept in order until Hearth has them.
//! hearth-core-bell decides when; this module keeps the two in step:
//! Hearth's list replaces the rows whole, so nothing removed elsewhere
//! stays, and the changes still waiting are applied over it again in the
//! same transaction, so nothing deleted here comes back.

use super::{Error, Store};
use rusqlite::{Transaction, params};

/// One notification as kept on the device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BellRow {
    /// Hearth's id; a later notification has a higher one.
    pub id: i64,
    /// What it is about (Hearth's kind: share, mention, ...).
    pub kind: String,
    /// Its line.
    pub subject: String,
    /// The path on Hearth it opens.
    pub link: String,
    /// When it was made (RFC 3339, as Hearth writes it).
    pub created: String,
    /// Read, on Hearth or here.
    pub read: bool,
}

/// A change the person made to the bell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BellOp {
    /// One notification read.
    Read(i64),
    /// Every notification read.
    ReadAll,
    /// One notification deleted.
    Delete(i64),
    /// Every notification deleted, up to the newest one listed then (one
    /// that arrives before Hearth hears of it stays).
    Clear {
        /// That newest one's id.
        through: i64,
    },
}

/// A change waiting for Hearth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BellOut {
    /// Its place in the queue.
    pub n: i64,
    /// The change.
    pub op: BellOp,
}

/// What the last list said beside its rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BellState {
    /// Unread notifications on Hearth that the list did not hold.
    pub beyond: u32,
    /// When Hearth was asked for the list, Unix milliseconds (0: never).
    pub asked_ms: i64,
}

impl BellOp {
    fn columns(self) -> (&'static str, i64) {
        match self {
            BellOp::Read(id) => ("read", id),
            BellOp::ReadAll => ("read_all", 0),
            BellOp::Delete(id) => ("delete", id),
            BellOp::Clear { through } => ("clear", through),
        }
    }

    fn of(kind: &str, id: i64) -> Self {
        match kind {
            "read" => BellOp::Read(id),
            "read_all" => BellOp::ReadAll,
            "delete" => BellOp::Delete(id),
            _ => BellOp::Clear { through: id },
        }
    }
}

/// Applies one change to the rows; answers whether anything changed.
/// Reading all and clearing also end what the list left out: Hearth
/// reads or deletes those too (they are older than every row).
fn apply(tx: &Transaction<'_>, op: BellOp) -> Result<bool, Error> {
    let changed = match op {
        BellOp::Read(id) => tx.execute("UPDATE bell SET read = 1 WHERE id = ?1 AND read = 0", [id])?,
        BellOp::Delete(id) => tx.execute("DELETE FROM bell WHERE id = ?1", [id])?,
        BellOp::ReadAll => {
            tx.execute("UPDATE bell SET read = 1 WHERE read = 0", [])?
                + tx.execute("UPDATE bell_state SET beyond = 0 WHERE beyond <> 0", [])?
        }
        BellOp::Clear { through } => {
            tx.execute("DELETE FROM bell WHERE id <= ?1", [through])?
                + tx.execute("UPDATE bell_state SET beyond = 0 WHERE beyond <> 0", [])?
        }
    };
    Ok(changed > 0)
}

impl Store {
    /// Takes Hearth's list as the truth: `rows` replace what was kept,
    /// `unread` is Hearth's count of every unread one, `asked_ms` when it
    /// was asked. The changes still waiting are applied over it, in
    /// order, so a notification deleted or read here while Hearth could
    /// not be reached does not come back as it was.
    pub fn put_bell_snapshot(&self, rows: &[BellRow], unread: u32, asked_ms: i64) -> Result<(), Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM bell", [])?;
        for r in rows {
            tx.execute(
                "INSERT OR REPLACE INTO bell (id, kind, subject, link, created, read) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![r.id, r.kind, r.subject, r.link, r.created, r.read],
            )?;
        }
        let listed = rows.iter().filter(|r| !r.read).count() as u32;
        tx.execute(
            "INSERT OR REPLACE INTO bell_state (one, beyond, asked_ms) VALUES (1, ?1, ?2)",
            params![unread.saturating_sub(listed), asked_ms],
        )?;
        let waiting: Vec<BellOp> = {
            let mut st = tx.prepare_cached("SELECT kind, id FROM bell_outbox ORDER BY n")?;
            st.query_map([], |r| Ok(BellOp::of(&r.get::<_, String>(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?
        };
        for op in waiting {
            apply(&tx, op)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Applies a change the person made and queues it for Hearth, as one
    /// step. A change that changes nothing (reading what is read,
    /// deleting what is gone) is not queued; answers whether it was.
    /// Reading one the list does not hold is queued all the same, once:
    /// the phone showed it before the app listed it, and it was dismissed
    /// or tapped there.
    pub fn push_bell_out(&self, op: BellOp) -> Result<bool, Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let known = "SELECT 1 FROM bell WHERE id = ?1 UNION ALL SELECT 1 FROM bell_outbox WHERE id = ?1";
        let unlisted = match op {
            BellOp::Read(id) => !tx.prepare_cached(known)?.exists([id])?,
            _ => false,
        };
        let changed = apply(&tx, op)? || unlisted;
        if changed {
            let (kind, id) = op.columns();
            tx.execute("INSERT INTO bell_outbox (kind, id) VALUES (?1, ?2)", params![kind, id])?;
        }
        tx.commit()?;
        Ok(changed)
    }

    /// The notifications, newest first.
    pub fn bell_rows(&self) -> Result<Vec<BellRow>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached("SELECT id, kind, subject, link, created, read FROM bell ORDER BY id DESC")?;
        let rows = st.query_map([], |r| {
            Ok(BellRow {
                id: r.get(0)?,
                kind: r.get(1)?,
                subject: r.get(2)?,
                link: r.get(3)?,
                created: r.get(4)?,
                read: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// What the last list said beside its rows (nothing yet: the default).
    pub fn bell_state(&self) -> Result<BellState, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached("SELECT beyond, asked_ms FROM bell_state WHERE one = 1")?;
        let mut rows = st.query_map([], |r| Ok(BellState { beyond: r.get(0)?, asked_ms: r.get(1)? }))?;
        Ok(rows.next().transpose()?.unwrap_or_default())
    }

    /// The changes waiting for Hearth, in order.
    pub fn bell_outbox(&self) -> Result<Vec<BellOut>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached("SELECT n, kind, id FROM bell_outbox ORDER BY n")?;
        let rows =
            st.query_map([], |r| Ok(BellOut { n: r.get(0)?, op: BellOp::of(&r.get::<_, String>(1)?, r.get(2)?) }))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Change `n` is done (Hearth has it, or refused it for good).
    pub fn remove_bell_out(&self, n: i64) -> Result<(), Error> {
        self.conn().execute("DELETE FROM bell_outbox WHERE n = ?1", [n])?;
        Ok(())
    }
}
