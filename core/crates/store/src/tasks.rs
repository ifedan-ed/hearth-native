//! Tasks on the device (migration 0008): the task lists and their
//! sections, the tasks as the lists show them, the Inbox and default
//! list, and the changes waiting for Hearth. hearth-core-tasks decides
//! what goes in; this module only keeps it.

use super::{Error, Store};
use rusqlite::{OptionalExtension, params};

/// What joins a list of names in one column (sections, labels): U+001F,
/// which no name holds.
const SEP: char = '\u{1f}';

fn joined(names: &[String]) -> String {
    names.join(&SEP.to_string())
}

fn split(s: &str) -> Vec<String> {
    if s.is_empty() { Vec::new() } else { s.split(SEP).map(str::to_string).collect() }
}

/// A task list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskListRow {
    /// Hearth's id (the calendar's).
    pub id: i64,
    /// Its name.
    pub name: String,
    /// Its colour, `#rrggbb` or empty.
    pub color: String,
    /// Who owns it.
    pub owner: String,
    /// The person owns it.
    pub owned: bool,
    /// The person may add and change tasks.
    pub writable: bool,
    /// Left out of the smart views (Today, Upcoming, ...).
    pub hidden: bool,
    /// Its sections in order.
    pub sections: Vec<String>,
}

/// A task as kept on the device.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TaskRecord {
    /// `<list>/<uri>` on Hearth, or `local-...` made here.
    pub id: String,
    /// The list it shows in.
    pub list: i64,
    /// The list Hearth has it in (0: not on Hearth yet).
    pub srv_list: i64,
    /// Its name on Hearth ('' until made).
    pub uri: String,
    /// Its version on Hearth.
    pub etag: String,
    /// Its UID ('' until made).
    pub uid: String,
    /// The parent task's UID ('' at the top).
    pub parent: String,
    /// The title.
    pub summary: String,
    /// The notes.
    pub description: String,
    /// When it is due: `2026-12-03` for a day, else an RFC 3339 time; ''
    /// for none.
    pub due: String,
    /// When it starts, as due.
    pub start: String,
    /// Its repeat rule (RFC 5545), '' for none.
    pub rrule: String,
    /// NEEDS-ACTION, IN-PROCESS, COMPLETED or CANCELLED.
    pub status: String,
    /// RFC 5545's 0 (none) to 9.
    pub priority: i64,
    /// The section of its list ('' for none).
    pub section: String,
    /// The manual order (None: none).
    pub order: Option<i64>,
    /// When it was made (RFC 3339, '' unknown).
    pub created: String,
    /// When it was completed ('' open).
    pub completed: String,
    /// Its labels.
    pub categories: Vec<String>,
    /// How many reminders it has.
    pub alarms: i64,
}

/// The Inbox and where new tasks go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskSettingsRow {
    /// The Inbox's list.
    pub inbox: i64,
    /// The list new tasks go to when none is named.
    pub default_list: i64,
}

/// A change waiting for Hearth.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskOut {
    /// Its place in the queue.
    pub n: i64,
    /// The task's id ('' for a list's sections).
    pub task: String,
    /// create, quick, update, complete, move, delete, sections.
    pub kind: String,
    /// What it needs, as the core's JSON.
    pub arg: String,
    /// The same on every try (Hearth's Idempotency-Key, for one that makes
    /// a task).
    pub key: String,
}

const TASK_COLS: &str = "id, list, srv_list, uri, etag, uid, parent, summary, description, due, start, rrule, \
     status, priority, section, ord, created, completed, categories, alarms";

fn task_of(r: &rusqlite::Row<'_>) -> rusqlite::Result<TaskRecord> {
    Ok(TaskRecord {
        id: r.get(0)?,
        list: r.get(1)?,
        srv_list: r.get(2)?,
        uri: r.get(3)?,
        etag: r.get(4)?,
        uid: r.get(5)?,
        parent: r.get(6)?,
        summary: r.get(7)?,
        description: r.get(8)?,
        due: r.get(9)?,
        start: r.get(10)?,
        rrule: r.get(11)?,
        status: r.get(12)?,
        priority: r.get(13)?,
        section: r.get(14)?,
        order: r.get(15)?,
        created: r.get(16)?,
        completed: r.get(17)?,
        categories: split(&r.get::<_, String>(18)?),
        alarms: r.get(19)?,
    })
}

fn put_task(conn: &rusqlite::Connection, t: &TaskRecord) -> rusqlite::Result<usize> {
    conn.prepare_cached(&format!(
        "INSERT OR REPLACE INTO tasks ({TASK_COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20)"
    ))?
    .execute(params![
        t.id,
        t.list,
        t.srv_list,
        t.uri,
        t.etag,
        t.uid,
        t.parent,
        t.summary,
        t.description,
        t.due,
        t.start,
        t.rrule,
        t.status,
        t.priority,
        t.section,
        t.order,
        t.created,
        t.completed,
        joined(&t.categories),
        t.alarms,
    ])
}

impl Store {
    /// Replaces the lists, tasks and settings with Hearth's. Tasks with a
    /// change still waiting for Hearth, and tasks made here and not on
    /// Hearth yet, keep the device's rows: what the person did shows
    /// until Hearth has it.
    pub fn put_task_snapshot(
        &self,
        lists: &[TaskListRow],
        tasks: &[TaskRecord],
        settings: TaskSettingsRow,
    ) -> Result<(), Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        // A list whose sections were changed here and not sent yet keeps
        // the device's (the outbox names it `list:<id>`).
        let kept: Vec<(i64, String)> = {
            let mut st = tx.prepare_cached(
                "SELECT id, sections FROM task_lists WHERE 'list:' || id IN (SELECT task FROM task_outbox)",
            )?;
            st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?
        };
        tx.execute("DELETE FROM task_lists", [])?;
        for (pos, l) in lists.iter().enumerate() {
            let sections =
                kept.iter().find(|(id, _)| *id == l.id).map(|(_, s)| s.clone()).unwrap_or_else(|| joined(&l.sections));
            tx.execute(
                "INSERT INTO task_lists (id, name, color, owner, owned, writable, hidden, sections, pos) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![l.id, l.name, l.color, l.owner, l.owned, l.writable, l.hidden, sections, pos as i64],
            )?;
        }
        tx.execute("DELETE FROM tasks WHERE id NOT LIKE 'local-%' AND id NOT IN (SELECT task FROM task_outbox)", [])?;
        {
            // Kept rows, and tasks deleted here whose delete is waiting.
            let mut waiting = tx.prepare_cached(
                "SELECT 1 FROM tasks WHERE id = ?1 UNION ALL SELECT 1 FROM task_outbox WHERE task = ?1",
            )?;
            for t in tasks {
                if !waiting.exists(params![t.id])? {
                    put_task(&tx, t)?;
                }
            }
        }
        tx.execute(
            "INSERT OR REPLACE INTO task_settings (one, inbox, default_list) VALUES (1, ?1, ?2)",
            params![settings.inbox, settings.default_list],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// The task lists in Hearth's order.
    pub fn task_lists(&self) -> Result<Vec<TaskListRow>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(
            "SELECT id, name, color, owner, owned, writable, hidden, sections FROM task_lists ORDER BY pos",
        )?;
        let rows = st.query_map([], |r| {
            Ok(TaskListRow {
                id: r.get(0)?,
                name: r.get(1)?,
                color: r.get(2)?,
                owner: r.get(3)?,
                owned: r.get(4)?,
                writable: r.get(5)?,
                hidden: r.get(6)?,
                sections: split(&r.get::<_, String>(7)?),
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Sets a list's sections (in order).
    pub fn set_task_sections(&self, list: i64, sections: &[String]) -> Result<(), Error> {
        self.conn().execute("UPDATE task_lists SET sections = ?2 WHERE id = ?1", params![list, joined(sections)])?;
        Ok(())
    }

    /// Every task on the device.
    pub fn tasks_all(&self) -> Result<Vec<TaskRecord>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(&format!("SELECT {TASK_COLS} FROM tasks"))?;
        let rows = st.query_map([], task_of)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// One task.
    pub fn task(&self, id: &str) -> Result<Option<TaskRecord>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(&format!("SELECT {TASK_COLS} FROM tasks WHERE id = ?1"))?;
        Ok(st.query_row(params![id], task_of).optional()?)
    }

    /// The highest manual order among a list's top-level tasks (0: none).
    pub fn task_max_order(&self, list: i64) -> Result<i64, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached("SELECT COALESCE(MAX(ord), 0) FROM tasks WHERE list = ?1 AND parent = ''")?;
        Ok(st.query_row(params![list], |r| r.get(0))?)
    }

    /// Adds or replaces tasks.
    pub fn put_tasks(&self, tasks: &[TaskRecord]) -> Result<(), Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        for t in tasks {
            put_task(&tx, t)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Removes tasks.
    pub fn remove_tasks(&self, ids: &[String]) -> Result<(), Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        for id in ids {
            tx.execute("DELETE FROM tasks WHERE id = ?1", params![id])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// A task got another id (made on Hearth, or moved there): its row
    /// becomes `t` and its waiting changes follow it.
    pub fn rename_task(&self, from: &str, t: &TaskRecord) -> Result<(), Error> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM tasks WHERE id = ?1", params![from])?;
        put_task(&tx, t)?;
        tx.execute("UPDATE task_outbox SET task = ?2 WHERE task = ?1", params![from, t.id])?;
        tx.commit()?;
        Ok(())
    }

    /// The Inbox and default list, once Hearth has said.
    pub fn task_settings(&self) -> Result<Option<TaskSettingsRow>, Error> {
        let conn = self.conn();
        Ok(conn
            .query_row("SELECT inbox, default_list FROM task_settings", [], |r| {
                Ok(TaskSettingsRow { inbox: r.get(0)?, default_list: r.get(1)? })
            })
            .optional()?)
    }

    /// Queues a change; answers its place.
    pub fn push_task_out(&self, task: &str, kind: &str, arg: &str) -> Result<i64, Error> {
        let conn = self.conn();
        conn.execute(
            "INSERT INTO task_outbox (task, kind, arg, key) VALUES (?1, ?2, ?3, lower(hex(randomblob(16))))",
            params![task, kind, arg],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// The changes waiting, in order.
    pub fn task_outbox(&self) -> Result<Vec<TaskOut>, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached("SELECT n, task, kind, arg, key FROM task_outbox ORDER BY n")?;
        let rows = st.query_map([], |r| {
            Ok(TaskOut { n: r.get(0)?, task: r.get(1)?, kind: r.get(2)?, arg: r.get(3)?, key: r.get(4)? })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Whether a task has a change waiting other than the one numbered
    /// `but` (its own send in progress).
    pub fn task_waiting(&self, task: &str, but: i64) -> Result<bool, Error> {
        let conn = self.conn();
        let mut st = conn.prepare_cached("SELECT 1 FROM task_outbox WHERE task = ?1 AND n != ?2")?;
        Ok(st.exists(params![task, but])?)
    }

    /// Removes a sent change.
    pub fn remove_task_out(&self, n: i64) -> Result<(), Error> {
        self.conn().execute("DELETE FROM task_outbox WHERE n = ?1", params![n])?;
        Ok(())
    }

    /// Drops every change waiting for a task (it was deleted).
    pub fn drop_task_outs(&self, task: &str) -> Result<(), Error> {
        self.conn().execute("DELETE FROM task_outbox WHERE task = ?1", params![task])?;
        Ok(())
    }
}
