//! hearth-core-store: the offline database of one account.
//!
//! One SQLite file per account, in the app's own data folder, opened in
//! WAL mode so reads never wait for a write (and the app's extensions,
//! another process, read it beside the app). It is a cache and a queue:
//! everything in it came from Hearth and comes again, or is the device's
//! own work waiting to reach Hearth, so deleting it loses only that work
//! (the sync engine's rule I12). Migrations only go forward and are
//! numbered files in migrations/, compiled in.
//!
//! Reads are synchronous and small (a page of rows by index), so an app
//! can draw its first screen from here before any network answer: the
//! cold-start budget (plan 5.4) is met from this file.
//!
//! One module per kind of row: entries (folders as listed, the change
//! numbers and names found on the device), lists (favourites, recent,
//! shares), copies (bytes on the device and pins), pending (changes made
//! offline), transfers (uploads and downloads), settings (the person's
//! choices on the device), sort (the orders rows are read in) and dav
//! (the contacts', calendars' and tasks' last agreed versions, for the
//! system adapters), talk (Talk's rooms and sealed messages, the room
//! keys sealed, the outbox), notes (notebooks, pages, opened pages'
//! documents and co-editing states, their changes waiting, pins, search's
//! words), copilot (the Copilot's chats and each opened chat's turns),
//! tasks (task lists and sections, tasks, the Inbox, the changes waiting)
//! and reader (the Library's shelf and shelves, opened files' reader
//! state, chapters' text, places waiting for Hearth), and bell (Hearth's
//! notifications as last listed, the person's changes to them waiting).

use rusqlite::Connection;
use std::path::Path;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

mod bell;
mod copies;
mod copilot;
mod dav;
mod entries;
mod lists;
mod note_tags;
mod notes;
mod pending;
mod reader;
mod settings;
mod sort;
mod talk;
mod tasks;
mod transfers;

pub use bell::{BellOp, BellOut, BellRow, BellState};
pub use copies::Copy;
pub use copilot::CopilotChatRow;
pub use dav::{DavItem, DavSaved, DavState};
pub use entries::{Changes, Listing};
pub use lists::ListRow;
pub use note_tags::NoteTag;
pub use notes::{NoteBody, NoteBook, NoteListed, NoteMonth, NoteOut, NotePageRow, NoteScope, NoteSection};
pub use pending::{Pending, PendingOp};
pub use reader::{ReaderItem, ReaderPlace, ReaderShelf};
pub use sort::{Sort, SortKey};
pub use talk::{TalkMemberRow, TalkMessageRow, TalkOutboxRow, TalkPersonRow, TalkPinRow, TalkRoomRow, TalkThreadRow};
pub use tasks::{TaskListRow, TaskOut, TaskRecord, TaskSettingsRow};
pub use transfers::{NewTransfer, Step, Transfer, TransferKind, TransferState};

/// The migrations, in order. A new one is a new file and a new line.
const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/0001_files.sql"),
    include_str!("../migrations/0002_files_n1.sql"),
    include_str!("../migrations/0003_dav.sql"),
    include_str!("../migrations/0004_sort_settings.sql"),
    include_str!("../migrations/0005_talk.sql"),
    include_str!("../migrations/0006_notes.sql"),
    include_str!("../migrations/0007_copilot.sql"),
    include_str!("../migrations/0008_tasks.sql"),
    include_str!("../migrations/0009_reader.sql"),
    include_str!("../migrations/0010_talk_standard.sql"),
    include_str!("../migrations/0011_copilot_folders.sql"),
    include_str!("../migrations/0012_talk_pins_threads.sql"),
    include_str!("../migrations/0013_talk_copilot.sql"),
    include_str!("../migrations/0014_talk_scheduled.sql"),
    include_str!("../migrations/0015_notes_default.sql"),
    include_str!("../migrations/0016_bell.sql"),
    include_str!("../migrations/0017_talk_message_totals.sql"),
    include_str!("../migrations/0018_notes_diary.sql"),
    include_str!("../migrations/0019_talk_owner.sql"),
    include_str!("../migrations/0020_talk_removed.sql"),
    include_str!("../migrations/0021_notes_tags.sql"),
    include_str!("../migrations/0022_notes_title.sql"),
    include_str!("../migrations/0023_asked_again.sql"),
];

/// A store error: SQLite's, said plainly.
#[derive(Debug, thiserror::Error)]
#[error("offline store: {0}")]
pub struct Error(#[from] rusqlite::Error);

/// One entry of a folder as the cache holds it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Entry {
    /// Hearth's file id (negative: made on this device, not on Hearth yet).
    pub id: i64,
    /// The path in the person's tree (`/Docs/a.pdf`).
    pub path: String,
    /// The folder that holds it (`/Docs`; `/` at the top).
    pub parent: String,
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
    /// What one may do with it: 1 read, 2 update, 4 create, 8 delete,
    /// 16 share.
    pub perms: i64,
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
    /// The listing's validator (files-list's ETag), for If-None-Match.
    pub validator: String,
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
        // WAL: readers never wait for the writer, in this process or an
        // extension's. NORMAL: a power cut may lose the last commit, never
        // corrupt the file. The busy wait: an extension's write and the
        // app's take turns instead of failing on each other.
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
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
}

/// Now, Unix milliseconds.
pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// The folder that holds `path` (`/a/b` -> `/a`, `/a` -> `/`).
pub fn parent_of(path: &str) -> String {
    match path.rfind('/') {
        Some(0) | None => "/".into(),
        Some(i) => path[..i].into(),
    }
}

/// `child` under `dir` (`/` + `a` -> `/a`, `/d` + `a` -> `/d/a`).
pub fn join(dir: &str, child: &str) -> String {
    if dir == "/" { format!("/{child}") } else { format!("{dir}/{child}") }
}

/// The columns of an entry row, in [`entry_of`]'s order.
const ENTRY_COLS: &str =
    "id, path, parent, name, is_dir, size, mtime, etag, mime, favourite, shared, has_preview, perms";

fn entry_of(r: &rusqlite::Row<'_>) -> rusqlite::Result<Entry> {
    Ok(Entry {
        id: r.get(0)?,
        path: r.get(1)?,
        parent: r.get(2)?,
        name: r.get(3)?,
        is_dir: r.get(4)?,
        size: r.get(5)?,
        mtime_ms: r.get(6)?,
        etag: r.get(7)?,
        mime: r.get(8)?,
        favourite: r.get(9)?,
        shared: r.get(10)?,
        has_preview: r.get(11)?,
        perms: r.get(12)?,
    })
}

/// Takes the store's next change number (inside the caller's transaction).
fn next_seq(tx: &rusqlite::Connection) -> rusqlite::Result<i64> {
    tx.query_row("UPDATE counters SET value = value + 1 WHERE name = 'seq' RETURNING value", [], |r| r.get(0))
}

/// A LIKE pattern for everything below `path` (used with `ESCAPE '\'`),
/// with LIKE's wildcards in the path itself escaped.
fn below(path: &str) -> String {
    if path == "/" {
        return "/%".into();
    }
    let esc = path.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
    format!("{esc}/%")
}

/// `path` with its leading `from` replaced by `to` (a moved folder's
/// descendant): `/a/x` with `/a` -> `/b` is `/b/x`.
fn rebase(path: &str, from: &str, to: &str) -> String {
    format!("{to}{}", &path[from.len()..])
}

#[cfg(test)]
mod tests;
