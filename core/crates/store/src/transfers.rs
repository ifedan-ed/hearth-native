//! Uploads and downloads as rows: each step's progress is committed
//! before the next, so a transfer survives the app being stopped. The
//! engine that drives them is hearth-core-transfers; this is its memory.

use super::{Error, Store, now_ms};
use rusqlite::{OptionalExtension, params};

/// Upload or download.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferKind {
    /// To Hearth.
    Upload,
    /// From Hearth.
    Download,
}

/// Where a transfer stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferState {
    /// Waiting or under way.
    Queued,
    /// Finished.
    Done,
    /// Refused by Hearth or the device; `error` says why. Retry puts it back.
    Failed,
    /// An upload met a newer file on Hearth (412) or a file of its name
    /// (409): the person decides (keep both, replace, discard).
    Conflict,
    /// The person stopped it.
    Cancelled,
}

impl TransferState {
    fn as_str(self) -> &'static str {
        match self {
            TransferState::Queued => "queued",
            TransferState::Done => "done",
            TransferState::Failed => "failed",
            TransferState::Conflict => "conflict",
            TransferState::Cancelled => "cancelled",
        }
    }
    fn from_str(s: &str) -> Self {
        match s {
            "done" => TransferState::Done,
            "failed" => TransferState::Failed,
            "conflict" => TransferState::Conflict,
            "cancelled" => TransferState::Cancelled,
            _ => TransferState::Queued,
        }
    }
}

/// One transfer row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transfer {
    /// Its id on the device.
    pub id: i64,
    /// Upload or download.
    pub kind: TransferKind,
    /// Upload: the destination path; download: the file's path.
    pub remote: String,
    /// Upload: the file sent; download: where the bytes go.
    pub local: String,
    /// Upload: `local` was handed over and goes when done.
    pub owned: bool,
    /// Bytes in all.
    pub size: i64,
    /// Upload: replace only while Hearth's file has this etag.
    pub base_etag: String,
    /// Upload: replace a file of that name without a condition.
    pub overwrite: bool,
    /// Download: `open`, `keep` or `save`.
    pub purpose: String,
    /// Where it stands.
    pub state: TransferState,
    /// A chunked upload's id on Hearth.
    pub upload_id: String,
    /// The next chunk to send (1-based); 0 before it starts.
    pub next_chunk: i64,
    /// Bytes sent or received.
    pub done_bytes: i64,
    /// Why it failed or conflicts.
    pub error: String,
    /// Download: the etag asked for; upload: the file's etag once done.
    pub etag: String,
    /// Attempts that failed for want of Hearth.
    pub tries: i64,
    /// Not tried again before this (Unix milliseconds).
    pub not_before_ms: i64,
    /// When it was made.
    pub created_ms: i64,
}

/// A new transfer's fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewTransfer {
    /// Upload or download.
    pub kind: TransferKind,
    /// See [`Transfer::remote`].
    pub remote: String,
    /// See [`Transfer::local`].
    pub local: String,
    /// See [`Transfer::owned`].
    pub owned: bool,
    /// See [`Transfer::size`].
    pub size: i64,
    /// See [`Transfer::base_etag`].
    pub base_etag: String,
    /// See [`Transfer::overwrite`].
    pub overwrite: bool,
    /// See [`Transfer::purpose`].
    pub purpose: String,
    /// See [`Transfer::etag`].
    pub etag: String,
}

/// A step handed to the platform's background transfer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    /// The step's id (the platform's task description).
    pub step: String,
    /// The transfer.
    pub transfer: i64,
    /// `start`, `chunk`, `finish`, `put` or `get`.
    pub part: String,
    /// The chunk (1-based) for `chunk`.
    pub chunk: i64,
    /// The file sent or written.
    pub file: String,
}

const COLS: &str = "id, kind, remote, local, owned, size, base_etag, overwrite, purpose, state, upload_id, next_chunk,
    done_bytes, error, etag, tries, not_before, created";

impl Store {
    /// Queues a transfer; answers its id.
    pub fn add_transfer(&self, t: &NewTransfer) -> Result<i64, Error> {
        let conn = self.conn();
        let now = now_ms();
        conn.execute(
            "INSERT INTO transfers (kind, remote, local, owned, size, base_etag, overwrite, purpose, state, upload_id,
                 next_chunk, done_bytes, error, etag, tries, not_before, created, updated)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'queued', '', 0, 0, '', ?9, 0, 0, ?10, ?10)",
            params![
                if t.kind == TransferKind::Upload { "upload" } else { "download" },
                t.remote,
                t.local,
                t.owned,
                t.size,
                t.base_etag,
                t.overwrite,
                t.purpose,
                t.etag,
                now
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// One transfer.
    pub fn transfer(&self, id: i64) -> Result<Option<Transfer>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(&format!("SELECT {COLS} FROM transfers WHERE id = ?1"))?;
        Ok(st.query_row([id], transfer_of).optional()?)
    }

    /// Transfers to show: not done, or done in the last `recent_ms`.
    pub fn transfers(&self, recent_ms: i64) -> Result<Vec<Transfer>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(&format!(
            "SELECT {COLS} FROM transfers WHERE state != 'done' OR updated >= ?1 ORDER BY id"
        ))?;
        let rows = st.query_map([now_ms() - recent_ms], transfer_of)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Queued transfers due now (`not_before` passed) that no sender
    /// holds, oldest first.
    /// `hold_keeps`: downloads that keep files offline wait (the person
    /// keeps them for Wi-Fi and the network is metered); the rest go.
    pub fn due_transfers(&self, limit: u64, hold_keeps: bool) -> Result<Vec<Transfer>, Error> {
        self.due_transfers_by(limit, hold_keeps, now_ms())
    }

    /// [`Store::due_transfers`], counting those due by `until_ms` too
    /// (Unix milliseconds): a platform that can start a request later
    /// takes a transfer waiting to be tried again with its start time.
    pub fn due_transfers_by(&self, limit: u64, hold_keeps: bool, until_ms: i64) -> Result<Vec<Transfer>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(&format!(
            "SELECT {COLS} FROM transfers WHERE state = 'queued' AND not_before <= ?4 AND lease <= ?1
                 AND NOT (?3 AND kind = 'download' AND purpose = 'keep')
             ORDER BY id LIMIT ?2"
        ))?;
        let rows = st.query_map(params![now_ms(), limit as i64, hold_keeps, until_ms], transfer_of)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Whether queued transfers wait to be tried again later (their
    /// `not_before` still to come).
    pub fn waiting_transfers(&self) -> Result<bool, Error> {
        Ok(self.conn().query_row(
            "SELECT EXISTS (SELECT 1 FROM transfers WHERE state = 'queued' AND not_before > ?1)",
            [now_ms()],
            |r| r.get(0),
        )?)
    }

    /// Takes a transfer for one sender for `for_ms`, if no other holds it:
    /// the one place two processes are kept from sending it twice.
    pub fn claim_transfer(&self, id: i64, for_ms: i64) -> Result<bool, Error> {
        let now = now_ms();
        let n = self.conn().execute(
            "UPDATE transfers SET lease = ?2 WHERE id = ?1 AND state = 'queued' AND lease <= ?3",
            params![id, now + for_ms, now],
        )?;
        Ok(n == 1)
    }

    /// Keeps holding a transfer for another `for_ms` (each step renews).
    pub fn renew_transfer(&self, id: i64, for_ms: i64) -> Result<(), Error> {
        self.conn().execute("UPDATE transfers SET lease = ?2 WHERE id = ?1", params![id, now_ms() + for_ms])?;
        Ok(())
    }

    /// Lets a transfer go (its sender stopped or its step came back).
    pub fn release_transfer(&self, id: i64) -> Result<(), Error> {
        self.conn().execute("UPDATE transfers SET lease = 0 WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Lets every transfer go that a sender held.
    pub fn release_transfers(&self) -> Result<(), Error> {
        self.conn().execute("UPDATE transfers SET lease = 0 WHERE lease > 0", [])?;
        Ok(())
    }

    /// Cancels every queued download for `purpose` (`keep`: all downloads
    /// were removed); answers how many.
    pub fn cancel_queued_downloads(&self, purpose: &str) -> Result<usize, Error> {
        Ok(self.conn().execute(
            "UPDATE transfers SET state = 'cancelled', updated = ?2
             WHERE kind = 'download' AND purpose = ?1 AND state = 'queued'",
            params![purpose, now_ms()],
        )?)
    }

    /// Whether a download keeping `remote` offline at `etag` was stopped
    /// for good (the person removed or cancelled it, or it was settled as
    /// gone): catching up does not queue it again until the file changes
    /// or the person asks for it.
    pub fn keep_given_up(&self, remote: &str, etag: &str) -> Result<bool, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(
            "SELECT 1 FROM transfers
             WHERE kind = 'download' AND purpose = 'keep' AND remote = ?1 AND etag = ?2 AND state = 'cancelled'
             LIMIT 1",
        )?;
        Ok(st.query_row([remote, etag], |_| Ok(())).optional()?.is_some())
    }

    /// The uploads to `remote` that Hearth does not have yet (waiting, under
    /// way, failed or in conflict), oldest first: the edits of one file
    /// are settled against each other by these.
    pub fn pending_uploads(&self, remote: &str) -> Result<Vec<Transfer>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(&format!(
            "SELECT {COLS} FROM transfers WHERE kind = 'upload' AND remote = ?1
                 AND state IN ('queued', 'failed', 'conflict') ORDER BY id"
        ))?;
        let rows = st.query_map([remote], transfer_of)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The queued download of `remote`, if one is waiting.
    pub fn queued_download(&self, remote: &str, local: &str) -> Result<Option<Transfer>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(&format!(
            "SELECT {COLS} FROM transfers
             WHERE kind = 'download' AND remote = ?1 AND local = ?2 AND state = 'queued' LIMIT 1"
        ))?;
        Ok(st.query_row([remote, local], transfer_of).optional()?)
    }

    /// Writes a transfer's progress and state (one step's commit).
    /// Nothing is written over a transfer the person stopped: its sender
    /// (another process, or a request under way when they did) holds the
    /// row as it was, and its write once put a cancelled upload back in
    /// the queue.
    pub fn save_transfer(&self, t: &Transfer) -> Result<(), Error> {
        self.conn().execute(
            "UPDATE transfers SET remote = ?2, local = ?3, owned = ?4, size = ?5, base_etag = ?6, overwrite = ?7,
                 state = ?8, upload_id = ?9, next_chunk = ?10, done_bytes = ?11, error = ?12, etag = ?13,
                 tries = ?14, not_before = ?15, updated = ?16
             WHERE id = ?1 AND state != 'cancelled'",
            params![
                t.id,
                t.remote,
                t.local,
                t.owned,
                t.size,
                t.base_etag,
                t.overwrite,
                t.state.as_str(),
                t.upload_id,
                t.next_chunk,
                t.done_bytes,
                t.error,
                t.etag,
                t.tries,
                t.not_before_ms,
                now_ms()
            ],
        )?;
        Ok(())
    }

    /// Stops a transfer for good, unless it is done. Only the state is
    /// written: what its sender recorded meanwhile (the upload's id on
    /// Hearth) stays, to be dropped there.
    pub fn cancel_transfer(&self, id: i64) -> Result<(), Error> {
        self.conn().execute(
            "UPDATE transfers SET state = 'cancelled', error = '', updated = ?2 WHERE id = ?1 AND state != 'done'",
            params![id, now_ms()],
        )?;
        Ok(())
    }

    /// Whether the person stopped a transfer.
    pub fn transfer_cancelled(&self, id: i64) -> Result<bool, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached("SELECT 1 FROM transfers WHERE id = ?1 AND state = 'cancelled'")?;
        Ok(st.query_row([id], |_| Ok(())).optional()?.is_some())
    }

    /// Stopped chunked uploads Hearth may still hold the chunks of: each
    /// transfer with its upload's id there.
    pub fn uploads_to_drop(&self) -> Result<Vec<(i64, String)>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(
            "SELECT id, upload_id FROM transfers WHERE kind = 'upload' AND state = 'cancelled' AND upload_id != ''",
        )?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Hearth holds nothing of the stopped upload `id` any more.
    pub fn upload_dropped(&self, id: i64) -> Result<(), Error> {
        self.conn().execute("UPDATE transfers SET upload_id = '' WHERE id = ?1 AND state = 'cancelled'", [id])?;
        Ok(())
    }

    /// A waiting transfer moves again: why it waited is over.
    pub fn transfer_moves(&self, id: i64) -> Result<(), Error> {
        self.conn()
            .execute("UPDATE transfers SET error = '' WHERE id = ?1 AND state = 'queued' AND error != ''", [id])?;
        Ok(())
    }

    /// Removes finished and cancelled transfers older than `before_ms`.
    pub fn prune_transfers(&self, before_ms: i64) -> Result<(), Error> {
        self.conn()
            .execute("DELETE FROM transfers WHERE state IN ('done', 'cancelled') AND updated < ?1", [before_ms])?;
        Ok(())
    }

    /// Records a step handed to the platform.
    pub fn add_step(&self, s: &Step) -> Result<(), Error> {
        self.conn().execute(
            "INSERT INTO transfer_steps (step, transfer, part, chunk, file, issued) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![s.step, s.transfer, s.part, s.chunk, s.file, now_ms()],
        )?;
        Ok(())
    }

    /// The step of that id, and forgets it (its answer is applied once).
    pub fn take_step(&self, step: &str) -> Result<Option<Step>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(
            "DELETE FROM transfer_steps WHERE step = ?1 AND part != 'sent' RETURNING step, transfer, part, chunk, file",
        )?;
        Ok(st
            .query_row([step], |r| {
                Ok(Step { step: r.get(0)?, transfer: r.get(1)?, part: r.get(2)?, chunk: r.get(3)?, file: r.get(4)? })
            })
            .optional()?)
    }

    /// The steps out with the platform.
    pub fn steps(&self) -> Result<Vec<Step>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(
            "SELECT step, transfer, part, chunk, file FROM transfer_steps WHERE part != 'sent' ORDER BY issued",
        )?;
        let rows = st.query_map([], |r| {
            Ok(Step { step: r.get(0)?, transfer: r.get(1)?, part: r.get(2)?, chunk: r.get(3)?, file: r.get(4)? })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Forgets every step out (the platform's session was lost: the app
    /// was reinstalled, or its background session reset).
    pub fn clear_steps(&self) -> Result<Vec<Step>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(
            "DELETE FROM transfer_steps WHERE part != 'sent' RETURNING step, transfer, part, chunk, file",
        )?;
        let rows = st.query_map([], |r| {
            Ok(Step { step: r.get(0)?, transfer: r.get(1)?, part: r.get(2)?, chunk: r.get(3)?, file: r.get(4)? })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}

impl Store {
    // A chunked upload's chunks that Hearth confirmed are rows of
    // transfer_steps with the part `sent` (no step out: the platform never
    // sees them). Chunks go several at a time and finish in any order, so
    // a count would not do; the steps table keeps them beside the steps
    // out, removed with their transfer.

    /// Records that Hearth has chunk `n` (1-based) of transfer `id`.
    pub fn chunk_confirmed(&self, id: i64, n: i64) -> Result<(), Error> {
        self.conn().execute(
            "INSERT OR IGNORE INTO transfer_steps (step, transfer, part, chunk, file, issued)
             VALUES (?1, ?2, 'sent', ?3, '', ?4)",
            params![format!("sent-{id}-{n}"), id, n, now_ms()],
        )?;
        Ok(())
    }

    /// The chunks of transfer `id` Hearth confirmed, in order.
    pub fn confirmed_chunks(&self, id: i64) -> Result<Vec<i64>, Error> {
        let conn = self.conn();
        let mut st = conn
            .prepare_cached("SELECT chunk FROM transfer_steps WHERE transfer = ?1 AND part = 'sent' ORDER BY chunk")?;
        let rows = st.query_map([id], |r| r.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Forgets transfer `id`'s confirmed chunks (it starts again on
    /// Hearth, or it ended).
    pub fn forget_chunks(&self, id: i64) -> Result<(), Error> {
        self.conn().execute("DELETE FROM transfer_steps WHERE transfer = ?1 AND part = 'sent'", [id])?;
        Ok(())
    }

    /// The steps out with the platform for transfer `id`.
    pub fn steps_of(&self, id: i64) -> Result<Vec<Step>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(
            "SELECT step, transfer, part, chunk, file FROM transfer_steps WHERE transfer = ?1 AND part != 'sent'
             ORDER BY issued",
        )?;
        let rows = st.query_map([id], |r| {
            Ok(Step { step: r.get(0)?, transfer: r.get(1)?, part: r.get(2)?, chunk: r.get(3)?, file: r.get(4)? })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}

fn transfer_of(r: &rusqlite::Row<'_>) -> rusqlite::Result<Transfer> {
    Ok(Transfer {
        id: r.get(0)?,
        kind: if r.get::<_, String>(1)? == "upload" { TransferKind::Upload } else { TransferKind::Download },
        remote: r.get(2)?,
        local: r.get(3)?,
        owned: r.get(4)?,
        size: r.get(5)?,
        base_etag: r.get(6)?,
        overwrite: r.get(7)?,
        purpose: r.get(8)?,
        state: TransferState::from_str(&r.get::<_, String>(9)?),
        upload_id: r.get(10)?,
        next_chunk: r.get(11)?,
        done_bytes: r.get(12)?,
        error: r.get(13)?,
        etag: r.get(14)?,
        tries: r.get(15)?,
        not_before_ms: r.get(16)?,
        created_ms: r.get(17)?,
    })
}
