//! Tasks of one account on the device: the lists and tasks brought from
//! Hearth into the store, the views read from it, and every change the
//! person makes applied to the store at once and queued in the outbox
//! (offline or not: one path), then sent in order by [`Tasks::run`],
//! which also listens to Hearth's live events (`pim.object`,
//! `pim.collection`: a change on the web or over CalDAV) and brings the
//! lists up to date. A change Hearth refuses is dropped, the person is
//! told, and Hearth's version shows again (the web's rollback).

use crate::dates::{self, rfc3339_of_ms};
use crate::view::{self, Clock, Counts, GroupKind, Sort, View};
use crate::{Error, TasksSink, json_err};
use hearth_core_api::{Client, Error as ApiError, Heard, Subscription, types};
use hearth_core_store::{Store, TaskListRow, TaskOut, TaskRecord, TaskSettingsRow};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::sync::Notify;

/// The first wait before trying Hearth again while it cannot be reached;
/// doubled up to [`RETRY_MOST`].
const RETRY_FIRST: Duration = Duration::from_secs(2);
const RETRY_MOST: Duration = Duration::from_secs(60);

/// Live events are gathered this long before the lists are read again
/// (a change of several tasks is one read; the web waits as long).
const EVENTS_SETTLE: Duration = Duration::from_millis(300);

/// Manual orders are spaced, so a later move between two needs no
/// renumbering (the web's ordersFor).
const ORDER_STEP: i64 = 1024;

/// Tasks of one account.
pub struct Tasks {
    store: Arc<Store>,
    sink: Arc<dyn TasksSink>,
    /// Rings when a change is queued (or [`Tasks::stop`] is asked): the
    /// run loop sends at once.
    wake: Notify,
    /// One send or read of Hearth at a time: two at once would send a
    /// queued change twice.
    busy: tokio::sync::Mutex<()>,
    /// The run loop is running (a second one returns at once).
    running: AtomicBool,
    /// The run loop should end.
    stopping: AtomicBool,
}

/// A quick-add line, and where it was typed.
#[derive(Debug, Clone)]
pub struct QuickAdd {
    /// The line as typed.
    pub text: String,
    /// The view it was typed in: a list's adds there, Today's are due
    /// today, Important's are p1; the others add to the default list.
    pub view: View,
    /// The section it was typed under ('' none).
    pub section: String,
    /// The person's time zone (IANA), what "9am" means.
    pub zone: String,
    /// Hearth's reading of this very line (task-parse), when it came in
    /// before the line was added: what was highlighted is what is made.
    /// None (offline, or typed faster than the reading): Hearth reads the
    /// line when the change is sent.
    pub read: Option<types::QuickRead>,
    /// The clock the line was added at.
    pub clock: Clock,
}

/// A change to a task's fields; None leaves a field as it is, an empty
/// string removes a due or a repeat.
#[derive(Debug, Clone, Default)]
pub struct Change {
    /// The title.
    pub summary: Option<String>,
    /// The notes.
    pub description: Option<String>,
    /// The due: `2026-12-03`, an RFC 3339 moment, or '' for none.
    pub due: Option<String>,
    /// The repeat rule, '' for none.
    pub rrule: Option<String>,
    /// RFC 5545's priority, 0 for none.
    pub priority: Option<i64>,
    /// The section of its list, '' for none.
    pub section: Option<String>,
    /// The zone a timed due is written in (IANA).
    pub zone: String,
}

/// One row of a view, owned.
#[derive(Debug, Clone)]
pub struct ViewRow {
    /// The task.
    pub task: TaskRecord,
    /// How deep under others.
    pub depth: u32,
    /// Its subtasks.
    pub children: u32,
    /// Those still open.
    pub open_children: u32,
}

/// A heading of a view and its rows.
#[derive(Debug, Clone)]
pub struct ViewGroup {
    /// What it is.
    pub kind: GroupKind,
    /// Its rows.
    pub rows: Vec<ViewRow>,
}

/// A view as a screen draws it.
#[derive(Debug, Clone)]
pub struct ViewData {
    /// The headings and rows.
    pub groups: Vec<ViewGroup>,
    /// Finished tasks in the view (shown or not).
    pub done: u32,
    /// Tasks in the view, finished or not.
    pub total: u32,
}

/// The queued changes' arguments (the core's own JSON in the outbox).
mod arg {
    use hearth_core_api::types::TaskEdit;
    use serde::{Deserialize, Serialize};

    /// `create`: a task with its fields (a quick-add line Hearth already
    /// read, or a plain add).
    #[derive(Serialize, Deserialize)]
    pub(super) struct Create {
        pub list: i64,
        pub task: TaskEdit,
    }

    /// `quick`: a line for Hearth to read when it is sent.
    #[derive(Serialize, Deserialize)]
    pub(super) struct Quick {
        pub list: i64,
        pub text: String,
        pub zone: String,
        pub task: TaskEdit,
    }

    /// `complete`.
    #[derive(Serialize, Deserialize)]
    pub(super) struct Complete {
        pub done: bool,
        pub children: bool,
    }

    /// `move`.
    #[derive(Serialize, Deserialize)]
    pub(super) struct Move {
        pub to: i64,
    }

    /// `delete`: where Hearth has it (the row is gone by then).
    #[derive(Serialize, Deserialize)]
    pub(super) struct Delete {
        pub list: i64,
        pub uri: String,
        pub etag: String,
    }

    /// `sections`.
    #[derive(Serialize, Deserialize)]
    pub(super) struct Sections {
        pub list: i64,
        pub sections: Vec<String>,
        pub renamed: Vec<(String, String)>,
    }
}

/// The outbox's task column for a list's sections change.
fn list_key(list: i64) -> String {
    format!("list:{list}")
}

/// What one sent change asks of the loop.
enum Sent {
    /// Done; nothing more.
    Done,
    /// Done or dropped; Hearth's lists should be read again (a move took
    /// subtasks along, a refusal must show Hearth's version).
    Reread,
}

impl Tasks {
    /// Tasks over an account's store.
    pub fn new(store: Arc<Store>, sink: Arc<dyn TasksSink>) -> Self {
        Tasks {
            store,
            sink,
            wake: Notify::new(),
            busy: tokio::sync::Mutex::new(()),
            running: AtomicBool::new(false),
            stopping: AtomicBool::new(false),
        }
    }

    // --- Reading (the device only) -----------------------------------

    /// The task lists in Hearth's order.
    pub fn lists(&self) -> Result<Vec<TaskListRow>, Error> {
        Ok(self.store.task_lists()?)
    }

    /// The Inbox and default list (None until Hearth has been read once).
    pub fn settings(&self) -> Result<Option<TaskSettingsRow>, Error> {
        Ok(self.store.task_settings()?)
    }

    /// One task.
    pub fn task(&self, id: &str) -> Result<Option<TaskRecord>, Error> {
        Ok(self.store.task(id)?)
    }

    /// Every task on the device.
    pub fn all(&self) -> Result<Vec<TaskRecord>, Error> {
        Ok(self.store.tasks_all()?)
    }

    /// The open tasks' counts of each view and list.
    pub fn counts(&self, clock: &Clock) -> Result<Counts, Error> {
        Ok(view::counts(&self.store.tasks_all()?, &self.store.task_lists()?, clock))
    }

    /// A list's sections: its own, then any its tasks name.
    pub fn sections(&self, list: i64) -> Result<Vec<String>, Error> {
        let lists = self.store.task_lists()?;
        let own = lists.iter().find(|l| l.id == list).map(|l| l.sections.clone()).unwrap_or_default();
        let tasks = self.store.tasks_all()?;
        let mine: Vec<&TaskRecord> = tasks.iter().filter(|t| t.list == list).collect();
        Ok(view::sections_of(&own, &mine))
    }

    /// A view as a screen draws it: Today and Upcoming by due, the others
    /// in `sort`; finished tasks only with `show_done`.
    pub fn view(&self, v: View, sort: Sort, show_done: bool, clock: &Clock) -> Result<ViewData, Error> {
        let lists = self.store.task_lists()?;
        let tasks = self.store.tasks_all()?;
        let visible = view::visible(&lists);
        let shown: Vec<&TaskRecord> = tasks.iter().filter(|t| view::in_view(t, v, &visible, clock)).collect();
        let sort = if matches!(v, View::Today | View::Upcoming) { Sort::Due } else { sort };
        let rows = view::tree(&shown, sort, !show_done, clock);
        let sections = match v {
            View::List(id) => {
                let own = lists.iter().find(|l| l.id == id).map(|l| l.sections.clone()).unwrap_or_default();
                view::sections_of(&own, &shown)
            }
            _ => Vec::new(),
        };
        let groups = view::groups(v, rows, &sections, clock)
            .into_iter()
            .map(|g| ViewGroup {
                kind: g.kind,
                rows: g
                    .rows
                    .into_iter()
                    .map(|n| ViewRow {
                        task: n.task.clone(),
                        depth: n.depth,
                        children: n.children,
                        open_children: n.open_children,
                    })
                    .collect(),
            })
            .collect();
        Ok(ViewData {
            groups,
            done: shown.iter().filter(|t| view::is_done(t)).count() as u32,
            total: shown.len() as u32,
        })
    }

    // --- Changes (the device at once, Hearth after) -------------------

    /// Adds a task from a quick-add line: on the device at once (with
    /// Hearth's reading of the line when it came in, else the line as
    /// typed), sent when Hearth can be reached. Answers the new task's id.
    pub fn quick_add(&self, q: QuickAdd) -> Result<String, Error> {
        let text = q.text.split_whitespace().collect::<Vec<_>>().join(" ");
        let settings = self.store.task_settings()?;
        // Where the screen adds: its list, else the person's default (0:
        // Hearth's default, not known on the device yet).
        let target = match q.view {
            View::List(id) => id,
            _ => settings.map(|s| s.default_list).unwrap_or(0),
        };
        let into = q.read.as_ref().map(|r| r.list).filter(|l| *l != 0).unwrap_or(target);
        // What the screen adds by itself (the web's add): Today's due,
        // Important's priority, the section typed under, the next order.
        let mut edit = types::TaskEdit::default();
        match q.view {
            View::Today => edit.due = Some(dates::key_of_day(q.clock.today())),
            View::Important => edit.priority = Some(1),
            _ => {}
        }
        if into == target {
            if !q.section.is_empty() {
                edit.section = Some(q.section.clone());
            }
            edit.order = Some(self.next_order(into)?);
        }
        let now = q.clock.now_ms;
        let id = format!("local-{now}-{:06x}", rand::random::<u32>() & 0xff_ffff);
        let mut row = TaskRecord {
            id: id.clone(),
            list: into,
            summary: text.clone(),
            status: "NEEDS-ACTION".into(),
            created: rfc3339_of_ms(now),
            ..TaskRecord::default()
        };
        apply_edit(&mut row, &edit);
        let (kind, arg) = match &q.read {
            Some(r) => {
                // Hearth's reading wins over the screen's own additions.
                let mut e = edit.clone();
                e.summary = Some(r.title.clone());
                e.zone = Some(q.zone.clone());
                if let Some(d) = &r.due {
                    e.due = Some(d.clone());
                }
                if let Some(rule) = r.rrule.as_ref().filter(|s| !s.is_empty()) {
                    e.rrule = Some(rule.clone());
                }
                if let Some(p) = r.priority {
                    e.priority = Some(p);
                }
                if let Some(s) = r.section.as_ref().filter(|s| !s.is_empty()) {
                    e.section = Some(s.clone());
                }
                if let Some(l) = r.labels.as_ref().filter(|l| !l.is_empty()) {
                    e.categories = Some(l.clone());
                }
                apply_edit(&mut row, &e);
                ("create", serde_json::to_string(&arg::Create { list: into, task: e }))
            }
            None => {
                ("quick", serde_json::to_string(&arg::Quick { list: target, text, zone: q.zone.clone(), task: edit }))
            }
        };
        let arg = arg.map_err(json_err)?;
        self.store.put_tasks(std::slice::from_ref(&row))?;
        self.queue(&id, kind, &arg)?;
        Ok(id)
    }

    /// The manual order after the last top-level task of `list`.
    fn next_order(&self, list: i64) -> Result<i64, Error> {
        Ok(self.store.task_max_order(list)? + ORDER_STEP)
    }

    /// Changes a task's fields.
    pub fn update(&self, id: &str, c: Change) -> Result<(), Error> {
        let mut row = self.store.task(id)?.ok_or(Error::NotFound)?;
        self.writable(row.list)?;
        let edit = types::TaskEdit {
            summary: c.summary.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
            description: c.description,
            due: c.due,
            rrule: c.rrule,
            priority: c.priority,
            section: c.section,
            zone: (!c.zone.is_empty()).then_some(c.zone),
            ..types::TaskEdit::default()
        };
        apply_edit(&mut row, &edit);
        self.store.put_tasks(std::slice::from_ref(&row))?;
        let arg = serde_json::to_string(&edit).map_err(json_err)?;
        self.queue(id, "update", &arg)
    }

    /// Completes a task (and with `children` its open subtasks), or opens
    /// it again.
    pub fn complete(&self, id: &str, done: bool, children: bool, now_ms: i64) -> Result<(), Error> {
        let row = self.store.task(id)?.ok_or(Error::NotFound)?;
        self.writable(row.list)?;
        let mut changed = vec![row.clone()];
        if done && children {
            changed.extend(self.descendants(&row)?.into_iter().filter(|t| !view::is_done(t)));
        }
        for t in &mut changed {
            if done {
                t.status = "COMPLETED".into();
                t.completed = rfc3339_of_ms(now_ms);
            } else {
                t.status = "NEEDS-ACTION".into();
                t.completed.clear();
            }
        }
        self.store.put_tasks(&changed)?;
        let arg = serde_json::to_string(&arg::Complete { done, children }).map_err(json_err)?;
        self.queue(id, "complete", &arg)
    }

    /// Moves a task and its subtasks to another list (out of any section:
    /// sections are the list's own).
    pub fn move_to(&self, id: &str, to: i64) -> Result<(), Error> {
        let row = self.store.task(id)?.ok_or(Error::NotFound)?;
        if row.list == to {
            return Ok(());
        }
        self.writable(row.list)?;
        self.writable(to)?;
        let mut moved = vec![row.clone()];
        moved.extend(self.descendants(&row)?);
        for t in &mut moved {
            t.list = to;
            t.section.clear();
        }
        self.store.put_tasks(&moved)?;
        let arg = serde_json::to_string(&arg::Move { to }).map_err(json_err)?;
        self.queue(id, "move", &arg)
    }

    /// Deletes a task and its subtasks: gone from the device at once; a
    /// task Hearth never had is simply forgotten.
    pub fn delete(&self, id: &str) -> Result<(), Error> {
        let row = self.store.task(id)?.ok_or(Error::NotFound)?;
        self.writable(row.list)?;
        let mut gone = vec![row.id.clone()];
        gone.extend(self.descendants(&row)?.into_iter().map(|t| t.id));
        for g in &gone {
            // What was waiting for them no longer matters.
            self.store.drop_task_outs(g)?;
        }
        self.store.remove_tasks(&gone)?;
        if row.uri.is_empty() {
            self.sink.changed();
            return Ok(());
        }
        let arg = serde_json::to_string(&arg::Delete { list: row.srv_list, uri: row.uri, etag: row.etag })
            .map_err(json_err)?;
        self.queue(id, "delete", &arg)
    }

    /// Sets a list's sections in order: `renamed` (from, to) carry their
    /// tasks; tasks of a section left out go to no section.
    pub fn set_sections(&self, list: i64, sections: Vec<String>, renamed: Vec<(String, String)>) -> Result<(), Error> {
        self.writable(list)?;
        self.store.set_task_sections(list, &sections)?;
        let mut changed = Vec::new();
        for mut t in self.store.tasks_all()?.into_iter().filter(|t| t.list == list && !t.section.is_empty()) {
            if let Some((_, to)) = renamed.iter().find(|(from, _)| *from == t.section) {
                t.section = to.clone();
            } else if !sections.contains(&t.section) {
                t.section.clear();
            } else {
                continue;
            }
            changed.push(t);
        }
        self.store.put_tasks(&changed)?;
        let arg = serde_json::to_string(&arg::Sections { list, sections, renamed }).map_err(json_err)?;
        self.queue(&list_key(list), "sections", &arg)
    }

    /// Queues a change, tells the screens, and wakes the run loop.
    fn queue(&self, task: &str, kind: &str, arg: &str) -> Result<(), Error> {
        self.store.push_task_out(task, kind, arg)?;
        self.sink.changed();
        self.wake.notify_one();
        Ok(())
    }

    /// Refuses a change to a list the person may only read.
    fn writable(&self, list: i64) -> Result<(), Error> {
        match self.store.task_lists()?.iter().find(|l| l.id == list) {
            Some(l) if !l.writable => Err(Error::ReadOnly),
            // A list not known yet (made before Hearth was read): Hearth
            // decides.
            _ => Ok(()),
        }
    }

    /// Every task below `t` in its list.
    fn descendants(&self, t: &TaskRecord) -> Result<Vec<TaskRecord>, Error> {
        let all: Vec<TaskRecord> = self.store.tasks_all()?.into_iter().filter(|x| x.list == t.list).collect();
        let mut out: Vec<TaskRecord> = Vec::new();
        let mut parents = vec![t.uid.clone()];
        while let Some(p) = parents.pop() {
            if p.is_empty() {
                continue;
            }
            for c in all.iter().filter(|x| x.parent == p) {
                if c.id != t.id && !out.iter().any(|o| o.id == c.id) {
                    parents.push(c.uid.clone());
                    out.push(c.clone());
                }
            }
        }
        Ok(out)
    }

    // --- Hearth ----------------------------------------------------------

    /// Hearth's reading of a quick-add line (what it would make, where its
    /// parts are), for highlighting it as it is typed.
    pub async fn parse(&self, api: &Client, text: &str, list: i64, zone: &str) -> Result<types::QuickRead, Error> {
        let body = types::QuickInputBody {
            list: (list != 0).then_some(list),
            task: None,
            text: text.into(),
            zone: zone.into(),
        };
        Ok(api.task_parse(&body).await?)
    }

    /// Sends what is queued, then reads Hearth's lists, tasks and settings
    /// into the store.
    pub async fn refresh(&self, api: &Client) -> Result<(), Error> {
        let _one = self.busy.lock().await;
        let sent = self.send_queued(api).await;
        // Hearth answered, though it could not take a change now: what it
        // has shows all the same.
        if !matches!(&sent, Ok(_) | Err(Error::Api(ApiError::Api { .. }))) {
            return sent.map(|_| ());
        }
        self.fetch(api).await?;
        sent.map(|_| ())
    }

    /// Sends what is queued; reads Hearth again when a change asks for it.
    async fn send(&self, api: &Client) -> Result<(), Error> {
        let _one = self.busy.lock().await;
        if self.send_queued(api).await? {
            self.fetch(api).await?;
        }
        Ok(())
    }

    /// Reads Hearth's lists, tasks and settings into the store.
    async fn fetch(&self, api: &Client) -> Result<(), Error> {
        let lists = api.task_lists().await?.lists;
        let settings = api.task_settings().await?;
        let tasks = api.tasks(None).await?.tasks;
        let rows: Vec<TaskListRow> = lists
            .iter()
            .map(|l| TaskListRow {
                id: l.id,
                name: l.name.clone(),
                color: l.color.clone(),
                owner: l.owner.clone(),
                owned: l.owned,
                writable: l.writable,
                hidden: l.hidden,
                sections: l.sections.clone(),
            })
            .collect();
        let records: Vec<TaskRecord> = tasks.iter().map(record_of).collect();
        let settings = TaskSettingsRow { inbox: settings.inbox, default_list: settings.default_list };
        self.store.put_task_snapshot(&rows, &records, settings)?;
        self.sink.changed();
        Ok(())
    }

    /// Sends the queued changes in order until Hearth cannot be reached.
    /// Answers whether Hearth's lists should be read again.
    async fn send_queued(&self, api: &Client) -> Result<bool, Error> {
        let mut reread = false;
        // The first waiting change, read again each time: a send can
        // rename the task the next ones act on (made, moved), and the
        // store moves them to its new id.
        while let Some(o) = self.store.task_outbox()?.into_iter().next() {
            match self.send_one(api, &o).await {
                Ok(sent) => {
                    self.store.remove_task_out(o.n)?;
                    reread |= matches!(sent, Sent::Reread);
                }
                // Not now: the change waits, as offline.
                Err(Error::Api(e)) if e.passing() => return Err(e.into()),
                // The session or the device's store is gone.
                Err(
                    e
                    @ (Error::Store(_) | Error::Api(ApiError::SignedOut | ApiError::Wiped | ApiError::UpdateRequired)),
                ) => return Err(e),
                // Gone on Hearth: nothing to change; its row goes at the read.
                Err(Error::Api(ApiError::Api { status: 404, .. }))
                    if !matches!(o.kind.as_str(), "create" | "quick") =>
                {
                    self.store.remove_task_out(o.n)?;
                    reread = true;
                }
                Err(e) => {
                    // Refused: dropped, the person told, Hearth's version
                    // shown again (a task made here and refused goes).
                    self.store.remove_task_out(o.n)?;
                    if matches!(o.kind.as_str(), "create" | "quick") {
                        self.store.remove_tasks(std::slice::from_ref(&o.task))?;
                    }
                    let words = match e {
                        Error::Api(ApiError::Api { message, .. }) => message,
                        other => other.to_string(),
                    };
                    self.sink.refused(&words);
                    reread = true;
                }
            }
        }
        if reread {
            self.sink.changed();
        }
        Ok(reread)
    }

    /// Sends one queued change and takes Hearth's answer into the store.
    async fn send_one(&self, api: &Client, o: &TaskOut) -> Result<Sent, Error> {
        match o.kind.as_str() {
            "create" => {
                let a: arg::Create = serde_json::from_str(&o.arg).map_err(json_err)?;
                let mut body = types::TaskCreateInputBody { list: (a.list != 0).then_some(a.list), task: a.task };
                let mut t = api.task_create(Some(&o.key), &body).await;
                if body.list.is_some() && matches!(t, Err(ApiError::Api { status: 404, .. })) {
                    // Its list is gone: into the default one.
                    body.list = None;
                    t = api.task_create(Some(&o.key), &body).await;
                }
                self.made(api, o, &t?).await
            }
            "quick" => {
                let a: arg::Quick = serde_json::from_str(&o.arg).map_err(json_err)?;
                let mut body = types::QuickInputBody {
                    list: (a.list != 0).then_some(a.list),
                    task: Some(a.task),
                    text: a.text,
                    zone: a.zone,
                };
                let mut t = api.task_quick(Some(&o.key), &body).await;
                if body.list.is_some() && matches!(t, Err(ApiError::Api { status: 404, .. })) {
                    body.list = None;
                    t = api.task_quick(Some(&o.key), &body).await;
                }
                self.made(api, o, &t?).await
            }
            "sections" => {
                let a: arg::Sections = serde_json::from_str(&o.arg).map_err(json_err)?;
                let renamed = a.renamed.into_iter().map(|(from, to)| types::Item { from, to }).collect::<Vec<_>>();
                let body = types::TaskSectionsInputBody {
                    renamed: (!renamed.is_empty()).then_some(renamed),
                    sections: a.sections,
                };
                let c = api.task_sections(a.list, &body).await?;
                if !self.store.task_waiting(&o.task, o.n)? {
                    self.store.set_task_sections(c.id, &c.sections)?;
                }
                Ok(Sent::Done)
            }
            "delete" => {
                let a: arg::Delete = serde_json::from_str(&o.arg).map_err(json_err)?;
                api.task_delete(a.list, &a.uri, Some(&a.etag), Some(true)).await?;
                Ok(Sent::Done)
            }
            kind => {
                // The rest act on a task Hearth has: where it is now.
                let Some(row) = self.store.task(&o.task)? else { return Ok(Sent::Reread) };
                if row.uri.is_empty() {
                    // Never made on Hearth (its make was refused).
                    return Ok(Sent::Reread);
                }
                let etag = Some(row.etag.clone()).filter(|e| !e.is_empty());
                match kind {
                    "update" => {
                        let task: types::TaskEdit = serde_json::from_str(&o.arg).map_err(json_err)?;
                        let body = types::TaskUpdateInputBody { etag, task };
                        let t = api.task_update(row.srv_list, &row.uri, &body).await?;
                        self.take(o, Some(&o.task), &t)?;
                        Ok(Sent::Done)
                    }
                    "complete" => {
                        let a: arg::Complete = serde_json::from_str(&o.arg).map_err(json_err)?;
                        let body = types::TaskCompleteInputBody { children: Some(a.children), done: a.done, etag };
                        for t in &api.task_complete(row.srv_list, &row.uri, &body).await?.tasks {
                            // The task itself, or a subtask completed with it.
                            let own = (t.uid == row.uid).then_some(o.task.as_str());
                            self.take(o, own, t)?;
                        }
                        Ok(Sent::Done)
                    }
                    "move" => {
                        let a: arg::Move = serde_json::from_str(&o.arg).map_err(json_err)?;
                        let t = api.task_move(row.srv_list, &row.uri, &types::TaskMoveInputBody { to: a.to }).await?;
                        self.take(o, Some(&o.task), &t)?;
                        // Its subtasks moved too, under new names.
                        Ok(Sent::Reread)
                    }
                    // A kind this build does not know (written by a newer
                    // one): dropped.
                    _ => Ok(Sent::Reread),
                }
            }
        }
    }

    /// A task made on Hearth: the device's row takes Hearth's id. Deleted
    /// on the device while it was being made: deleted on Hearth too.
    async fn made(&self, api: &Client, o: &TaskOut, t: &types::Task) -> Result<Sent, Error> {
        if self.store.task(&o.task)?.is_none() {
            api.task_delete(t.list, &t.uri, Some(&t.etag), Some(true)).await?;
            return Ok(Sent::Done);
        }
        self.take(o, Some(&o.task), t)?;
        Ok(Sent::Done)
    }

    /// Takes Hearth's version of a task into the store: of the task `o`
    /// changed (`ours`, the device's id for it, which becomes Hearth's
    /// `<list>/<uri>`), or of another its answer carried (None: by
    /// Hearth's id). While more changes to it are waiting, the device
    /// keeps its own fields and takes only where Hearth has it and its
    /// version, so the screen does not jump back between two sends.
    fn take(&self, o: &TaskOut, ours: Option<&str>, t: &types::Task) -> Result<(), Error> {
        let theirs = record_of(t);
        let ours = ours.unwrap_or(&theirs.id).to_string();
        let mine = if self.store.task_waiting(&ours, o.n)? { self.store.task(&ours)? } else { None };
        let row = match mine {
            Some(mut m) => {
                m.id = theirs.id.clone();
                m.srv_list = theirs.srv_list;
                m.uri = theirs.uri.clone();
                m.etag = theirs.etag.clone();
                m.uid = theirs.uid.clone();
                m
            }
            None => theirs,
        };
        if row.id != ours {
            self.store.rename_task(&ours, &row)?;
            self.sink.renamed(&ours, &row.id);
        } else {
            self.store.put_tasks(std::slice::from_ref(&row))?;
        }
        self.sink.changed();
        Ok(())
    }

    // --- The run loop ----------------------------------------------------

    /// Keeps Tasks in step with Hearth until [`Tasks::stop`]: reads Hearth
    /// at once, sends each change as it is queued, reads again when the
    /// account's live connection (`live`) says something changed
    /// elsewhere or that it was opened again (what was sent meanwhile was
    /// never heard), and while Hearth cannot be reached tries again,
    /// waiting longer each time (a new change tries at once).
    pub async fn run(&self, api: Client, mut live: Subscription) -> Result<(), Error> {
        if self.running.swap(true, Ordering::SeqCst) {
            return Ok(());
        }
        struct Done<'a>(&'a AtomicBool);
        impl Drop for Done<'_> {
            fn drop(&mut self) {
                self.0.store(false, Ordering::SeqCst);
            }
        }
        let _done = Done(&self.running);
        self.stopping.store(false, Ordering::SeqCst);
        let mut retry = RETRY_FIRST;
        let mut read = true;
        loop {
            if self.stopping.load(Ordering::SeqCst) {
                return Ok(());
            }
            let r = if read { self.refresh(&api).await } else { self.send(&api).await };
            match r {
                Ok(()) => {
                    read = false;
                    retry = RETRY_FIRST;
                }
                Err(Error::Api(e)) if e.passing() => {
                    read = true;
                    tokio::select! {
                        _ = tokio::time::sleep(retry) => {}
                        _ = self.wake.notified() => {}
                        // Anything heard on the connection: Hearth is there.
                        _ = live.next() => {}
                    }
                    retry = (retry * 2).min(RETRY_MOST);
                    continue;
                }
                Err(e) => return Err(e),
            }
            tokio::select! {
                _ = self.wake.notified() => {}
                h = live.next() => if concerns_tasks(&h) {
                    // A burst of changes is one read.
                    live.settle(EVENTS_SETTLE, |_| false).await;
                    read = true;
                },
            }
        }
    }

    /// Ends [`Tasks::run`] (the app left Tasks, or went to the
    /// background); what is still queued is sent at the next run.
    pub fn stop(&self) {
        self.stopping.store(true, Ordering::SeqCst);
        self.wake.notify_one();
    }

    /// The changes waiting for Hearth.
    pub fn waiting(&self) -> Result<usize, Error> {
        Ok(self.store.task_outbox()?.len())
    }
}

/// What makes Tasks read Hearth again: a calendar or task changed
/// elsewhere (`pim.*`), or the connection was opened again.
fn concerns_tasks(h: &Heard) -> bool {
    match h {
        Heard::Resumed => true,
        Heard::Event(e) => e.kind.starts_with("pim."),
    }
}

/// Hearth's task as the store keeps it.
pub(crate) fn record_of(t: &types::Task) -> TaskRecord {
    TaskRecord {
        id: format!("{}/{}", t.list, t.uri),
        list: t.list,
        srv_list: t.list,
        uri: t.uri.clone(),
        etag: t.etag.clone(),
        uid: t.uid.clone(),
        parent: t.parent.clone().unwrap_or_default(),
        summary: t.summary.clone(),
        description: t.description.clone().unwrap_or_default(),
        due: t.due.clone().unwrap_or_default(),
        start: t.start.clone().unwrap_or_default(),
        rrule: t.rrule.clone().unwrap_or_default(),
        status: if t.status.is_empty() { "NEEDS-ACTION".into() } else { t.status.clone() },
        priority: t.priority,
        section: t.section.clone().unwrap_or_default(),
        order: t.order,
        created: t.created.clone().unwrap_or_default(),
        completed: t.completed.clone().unwrap_or_default(),
        categories: t.categories.clone(),
        alarms: t.alarms.as_ref().map_or(0, |a| a.len() as i64),
    }
}

/// An edit applied to the device's row, as Hearth will apply it.
fn apply_edit(row: &mut TaskRecord, e: &types::TaskEdit) {
    if let Some(s) = &e.summary {
        row.summary = s.clone();
    }
    if let Some(d) = &e.description {
        row.description = d.clone();
    }
    if let Some(d) = &e.due {
        row.due = d.clone();
    }
    if let Some(r) = &e.rrule {
        row.rrule = r.clone();
    }
    if let Some(p) = e.priority {
        row.priority = p;
    }
    if let Some(s) = &e.section {
        row.section = s.clone();
    }
    if let Some(o) = e.order {
        row.order = Some(o);
    }
    if let Some(c) = &e.categories {
        row.categories = c.clone();
    }
}
