//! The Tasks part of the interface: the side bar's views and lists with
//! their counts, a view's headings and rows, one task, quick add with
//! Hearth's reading of the line, changes (complete, edit, move, delete,
//! sections) and the run loop that keeps them in step with Hearth,
//! converted to records UniFFI carries. The logic is hearth-core-tasks'.

use super::{CoreError, Hearth};
use hearth_core_api::types;
use hearth_core_store::{TaskListRow, TaskRecord};
use hearth_core_tasks::view::{self, Clock, GroupKind, Sort, View};
use hearth_core_tasks::{self as tasks, Change, QuickAdd};
use std::collections::HashMap;
use std::sync::Arc;

/// What the core tells the app about Tasks, from any thread.
#[uniffi::export(with_foreign)]
pub trait TasksObserver: Send + Sync {
    /// The tasks or lists changed: read them again if shown.
    fn tasks_changed(&self);
    /// A task made or moved on the device got Hearth's id.
    fn task_renamed(&self, from: String, to: String);
    /// Hearth refused a change (its words); Hearth's version shows again.
    fn tasks_refused(&self, words: String);
}

/// The adapter from the app's observer to the crate's sink.
pub(crate) struct Sink(pub(crate) Arc<std::sync::Mutex<Option<Arc<dyn TasksObserver>>>>);

impl Sink {
    fn with(&self, f: impl FnOnce(&dyn TasksObserver)) {
        let o = self.0.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(o) = o {
            f(o.as_ref());
        }
    }
}

impl tasks::TasksSink for Sink {
    fn changed(&self) {
        self.with(|o| o.tasks_changed());
    }
    fn renamed(&self, from: &str, to: &str) {
        self.with(|o| o.task_renamed(from.to_string(), to.to_string()));
    }
    fn refused(&self, message: &str) {
        self.with(|o| o.tasks_refused(message.to_string()));
    }
}

impl From<tasks::Error> for CoreError {
    fn from(e: tasks::Error) -> Self {
        match e {
            tasks::Error::Api(a) => a.into(),
            tasks::Error::Store(s) => CoreError::Internal { message: s.to_string() },
            tasks::Error::NotFound => {
                CoreError::Refused { status: 404, code: "not_found".into(), message: "Not found".into() }
            }
            tasks::Error::ReadOnly => {
                CoreError::Refused { status: 403, code: "read_only".into(), message: "Read only".into() }
            }
            tasks::Error::Internal(m) => CoreError::Internal { message: m },
        }
    }
}

/// A view of the tasks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum TaskViewArg {
    /// Every task of the lists not hidden.
    All,
    /// Due today or earlier.
    Today,
    /// Everything with a due, by day.
    Upcoming,
    /// High priority.
    Important,
    /// One list, by its sections.
    List {
        /// The list.
        id: i64,
    },
}

impl From<TaskViewArg> for View {
    fn from(v: TaskViewArg) -> Self {
        match v {
            TaskViewArg::All => View::All,
            TaskViewArg::Today => View::Today,
            TaskViewArg::Upcoming => View::Upcoming,
            TaskViewArg::Important => View::Important,
            TaskViewArg::List { id } => View::List(id),
        }
    }
}

/// The order of tasks under a heading (Today and Upcoming are always by
/// due).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum TaskSortArg {
    /// The person's own order.
    Manual,
    /// Soonest due first.
    Due,
    /// Highest priority first.
    Priority,
    /// By title.
    Title,
}

impl From<TaskSortArg> for Sort {
    fn from(s: TaskSortArg) -> Self {
        match s {
            TaskSortArg::Manual => Sort::Manual,
            TaskSortArg::Due => Sort::Due,
            TaskSortArg::Priority => Sort::Priority,
            TaskSortArg::Title => Sort::Title,
        }
    }
}

/// When a task is due, on the person's clock: the app writes the words
/// (Today, Tomorrow, a weekday, a date) in its own language.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TaskDue {
    /// Days from today (0 today, 1 tomorrow, -1 yesterday).
    pub day_offset: i32,
    /// A whole day, no time.
    pub all_day: bool,
    /// The moment, Unix milliseconds (0 for a whole day).
    pub at_ms: i64,
    /// Past, and the task still open.
    pub overdue: bool,
}

/// A task in a list.
#[derive(Debug, Clone, uniffi::Record)]
pub struct TaskRow {
    /// The task's id (`<list>/<uri>`, or `local-...` until Hearth has it).
    pub id: String,
    /// Its list.
    pub list: i64,
    /// Its list's name.
    pub list_name: String,
    /// Its list's colour.
    pub list_color: String,
    /// Its section ('' none).
    pub section: String,
    /// The title.
    pub summary: String,
    /// How deep under other tasks.
    pub depth: u32,
    /// Its subtasks.
    pub children: u32,
    /// Those still open.
    pub open_children: u32,
    /// Completed (or cancelled).
    pub done: bool,
    /// 0 none, 1 high, 2 medium, 3 low.
    pub priority: u8,
    /// When it is due.
    pub due: Option<TaskDue>,
    /// It repeats.
    pub repeats: bool,
    /// It has notes.
    pub has_notes: bool,
    /// It has reminders.
    pub has_reminders: bool,
    /// Its labels.
    pub labels: Vec<String>,
    /// Hearth has it (not only this device yet).
    pub on_hearth: bool,
}

/// What a heading is.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum TaskGroupKind {
    /// No heading.
    Plain,
    /// Overdue.
    Overdue,
    /// A day.
    Day {
        /// Days from today.
        day_offset: i32,
    },
    /// A section of the list.
    Section {
        /// Its name.
        name: String,
    },
}

/// A heading and its rows.
#[derive(Debug, Clone, uniffi::Record)]
pub struct TaskGroup {
    /// What it is.
    pub kind: TaskGroupKind,
    /// Its rows.
    pub rows: Vec<TaskRow>,
    /// Its open tasks.
    pub open_count: u32,
}

/// A view as a screen draws it.
#[derive(Debug, Clone, uniffi::Record)]
pub struct TaskViewData {
    /// The headings and rows.
    pub groups: Vec<TaskGroup>,
    /// Finished tasks in the view (shown or not).
    pub done_count: u32,
    /// Tasks in the view.
    pub total: u32,
}

/// A task list.
#[derive(Debug, Clone, uniffi::Record)]
pub struct TaskListInfo {
    /// Hearth's id.
    pub id: i64,
    /// Its name.
    pub name: String,
    /// Its colour (`#rrggbb` or empty).
    pub color: String,
    /// Who owns it ('' for the person).
    pub owner: String,
    /// The person may add and change tasks.
    pub writable: bool,
    /// Left out of the smart views.
    pub hidden: bool,
    /// Its sections in order (with any its tasks name).
    pub sections: Vec<String>,
    /// Its open tasks.
    pub open_count: u32,
}

/// The side bar: the Inbox, the views' counts, the other lists.
#[derive(Debug, Clone, uniffi::Record)]
pub struct TasksNav {
    /// The Inbox (None until Hearth has been read).
    pub inbox: Option<TaskListInfo>,
    /// The other lists in Hearth's order.
    pub lists: Vec<TaskListInfo>,
    /// Today's open tasks (with the overdue).
    pub today: u32,
    /// Upcoming's.
    pub upcoming: u32,
    /// Important's.
    pub important: u32,
    /// All tasks'.
    pub all: u32,
    /// Tasks finished today.
    pub done_today: u32,
    /// The list new tasks go to when none is named (0: not known yet).
    pub default_list: i64,
}

/// One task with everything its screen edits.
#[derive(Debug, Clone, uniffi::Record)]
pub struct TaskDetail {
    /// The task as its row shows it.
    pub row: TaskRow,
    /// Its notes.
    pub description: String,
    /// Its due as Hearth writes it ('' none).
    pub due_text: String,
    /// Its repeat rule ('' none).
    pub rrule: String,
    /// RFC 5545's priority (0 none, 1 to 9).
    pub priority_value: i64,
    /// Its list may be changed.
    pub writable: bool,
    /// Its list's sections.
    pub sections: Vec<String>,
}

/// A part of a quick-add line Hearth took (UTF-16 offsets, end
/// exclusive), for highlighting.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct QuickSpan {
    /// Where it starts.
    pub start: u32,
    /// Where it ends.
    pub end: u32,
    /// date, repeat, priority, list, section or label.
    pub kind: String,
}

/// Hearth's reading of a quick-add line: what it would make. Handed back
/// to `tasks_quick_add` with the line, so what was shown is what is made.
#[derive(Debug, Clone, uniffi::Record)]
pub struct QuickReading {
    /// The line it was read from.
    pub text: String,
    /// The title left.
    pub title: String,
    /// The list it goes to.
    pub list: i64,
    /// When it is due, on the person's clock.
    pub due: Option<TaskDue>,
    /// The due as Hearth wrote it ('' none).
    pub due_text: String,
    /// The repeat rule ('' none).
    pub rrule: String,
    /// The priority typed (RFC 5545's), if any.
    pub priority: Option<i64>,
    /// The section named ('' none).
    pub section: String,
    /// The labels named.
    pub labels: Vec<String>,
    /// Where each part is in the line.
    pub spans: Vec<QuickSpan>,
}

impl From<&QuickReading> for types::QuickRead {
    fn from(r: &QuickReading) -> Self {
        types::QuickRead {
            due: (!r.due_text.is_empty()).then(|| r.due_text.clone()),
            labels: (!r.labels.is_empty()).then(|| r.labels.clone()),
            list: r.list,
            priority: r.priority,
            rrule: (!r.rrule.is_empty()).then(|| r.rrule.clone()),
            section: (!r.section.is_empty()).then(|| r.section.clone()),
            spans: Vec::new(),
            title: r.title.clone(),
        }
    }
}

/// A change to a task's fields; None leaves one as it is.
#[derive(Debug, Clone, Default, uniffi::Record)]
pub struct TaskEditArg {
    /// The title.
    pub summary: Option<String>,
    /// The notes.
    pub description: Option<String>,
    /// The due: `2026-12-03`, an RFC 3339 moment, '' for none.
    pub due: Option<String>,
    /// The repeat rule, '' for none.
    pub rrule: Option<String>,
    /// RFC 5545's priority, 0 for none.
    pub priority: Option<i64>,
    /// The section, '' for none.
    pub section: Option<String>,
    /// The time zone a timed due is written in (IANA).
    pub zone: String,
}

/// A section renamed.
#[derive(Debug, Clone, uniffi::Record)]
pub struct TaskSectionRename {
    /// Its old name.
    pub from: String,
    /// Its new name.
    pub to: String,
}

fn due_of(t: &TaskRecord, clock: &Clock) -> Option<TaskDue> {
    let d = clock.due(t)?;
    Some(TaskDue {
        day_offset: (d.day - clock.today()) as i32,
        all_day: d.at_ms.is_none(),
        at_ms: d.at_ms.unwrap_or(0),
        overdue: !view::is_done(t) && d.overdue(clock.now_ms, clock.offset_min),
    })
}

fn row_of(
    t: &TaskRecord,
    depth: u32,
    children: u32,
    open: u32,
    lists: &HashMap<i64, &TaskListRow>,
    clock: &Clock,
) -> TaskRow {
    let list = lists.get(&t.list);
    TaskRow {
        id: t.id.clone(),
        list: t.list,
        list_name: list.map(|l| l.name.clone()).unwrap_or_default(),
        list_color: list.map(|l| l.color.clone()).unwrap_or_default(),
        section: t.section.clone(),
        summary: t.summary.clone(),
        depth,
        children,
        open_children: open,
        done: view::is_done(t),
        priority: view::priority_level(t.priority),
        due: due_of(t, clock),
        repeats: !t.rrule.is_empty(),
        has_notes: !t.description.trim().is_empty(),
        has_reminders: t.alarms > 0,
        labels: t.categories.clone(),
        on_hearth: !t.uri.is_empty(),
    }
}

fn clock(now_ms: i64, utc_offset_min: i32) -> Clock {
    Clock { now_ms, offset_min: utc_offset_min }
}

#[uniffi::export(async_runtime = "tokio")]
impl Hearth {
    /// Where Tasks tells the app of changes.
    pub fn tasks_observe(&self, observer: Arc<dyn TasksObserver>) {
        *self.tasks_observer.lock().unwrap_or_else(|e| e.into_inner()) = Some(observer);
    }

    /// The side bar from the device: the Inbox, the views' and lists'
    /// open counts at `now_ms` in the person's time zone
    /// (`utc_offset_min` east of UTC).
    pub fn tasks_nav(&self, now_ms: i64, utc_offset_min: i32) -> Result<TasksNav, CoreError> {
        let t = self.tasks()?;
        let c = clock(now_ms, utc_offset_min);
        let counts = t.counts(&c)?;
        let settings = t.settings()?;
        let all = t.all()?;
        let info = |l: &TaskListRow| {
            let mine: Vec<&TaskRecord> = all.iter().filter(|x| x.list == l.id).collect();
            TaskListInfo {
                id: l.id,
                name: l.name.clone(),
                color: l.color.clone(),
                owner: if l.owned { String::new() } else { l.owner.clone() },
                writable: l.writable,
                hidden: l.hidden,
                sections: view::sections_of(&l.sections, &mine),
                open_count: counts.lists.get(&l.id).copied().unwrap_or(0),
            }
        };
        let lists = t.lists()?;
        let inbox_id = settings.map(|s| s.inbox);
        Ok(TasksNav {
            inbox: lists.iter().find(|l| Some(l.id) == inbox_id).map(info),
            lists: lists.iter().filter(|l| Some(l.id) != inbox_id).map(info).collect(),
            today: counts.today,
            upcoming: counts.upcoming,
            important: counts.important,
            all: counts.all,
            done_today: counts.done_today,
            default_list: settings.map(|s| s.default_list).unwrap_or(0),
        })
    }

    /// A view from the device, its headings and rows.
    pub fn tasks_view(
        &self,
        view: TaskViewArg,
        sort: TaskSortArg,
        show_done: bool,
        now_ms: i64,
        utc_offset_min: i32,
    ) -> Result<TaskViewData, CoreError> {
        let t = self.tasks()?;
        let c = clock(now_ms, utc_offset_min);
        let data = t.view(view.into(), sort.into(), show_done, &c)?;
        let lists = t.lists()?;
        let by_id: HashMap<i64, &TaskListRow> = lists.iter().map(|l| (l.id, l)).collect();
        let today = c.today();
        Ok(TaskViewData {
            groups: data
                .groups
                .into_iter()
                .map(|g| TaskGroup {
                    open_count: g.rows.iter().filter(|r| !view::is_done(&r.task)).count() as u32,
                    kind: match g.kind {
                        GroupKind::Plain => TaskGroupKind::Plain,
                        GroupKind::Overdue => TaskGroupKind::Overdue,
                        GroupKind::Day(d) => TaskGroupKind::Day { day_offset: (d - today) as i32 },
                        GroupKind::Section(name) => TaskGroupKind::Section { name },
                    },
                    rows: g
                        .rows
                        .iter()
                        .map(|r| row_of(&r.task, r.depth, r.children, r.open_children, &by_id, &c))
                        .collect(),
                })
                .collect(),
            done_count: data.done,
            total: data.total,
        })
    }

    /// One task with what its screen edits; None when it is gone.
    pub fn tasks_detail(&self, id: String, now_ms: i64, utc_offset_min: i32) -> Result<Option<TaskDetail>, CoreError> {
        let t = self.tasks()?;
        let Some(task) = t.task(&id)? else { return Ok(None) };
        let c = clock(now_ms, utc_offset_min);
        let lists = t.lists()?;
        let by_id: HashMap<i64, &TaskListRow> = lists.iter().map(|l| (l.id, l)).collect();
        let all = t.all()?;
        let kids: Vec<&TaskRecord> =
            all.iter().filter(|x| x.list == task.list && !task.uid.is_empty() && x.parent == task.uid).collect();
        let open = kids.iter().filter(|k| !view::is_done(k)).count() as u32;
        Ok(Some(TaskDetail {
            row: row_of(&task, 0, kids.len() as u32, open, &by_id, &c),
            description: task.description.clone(),
            due_text: task.due.clone(),
            rrule: task.rrule.clone(),
            priority_value: task.priority,
            writable: by_id.get(&task.list).is_none_or(|l| l.writable),
            sections: t.sections(task.list)?,
        }))
    }

    /// Hearth's reading of a quick-add line typed in `list`'s screen (0:
    /// the default list), in the person's time zone `zone` (IANA).
    pub async fn tasks_parse(
        &self,
        text: String,
        list: i64,
        zone: String,
        now_ms: i64,
        utc_offset_min: i32,
    ) -> Result<QuickReading, CoreError> {
        let t = self.tasks()?;
        let r = t.parse(self.session.api(), &text, list, &zone).await;
        let r = self.signed_out_check(r)?;
        let c = clock(now_ms, utc_offset_min);
        let due = r.due.as_ref().and_then(|d| {
            let rec = TaskRecord { due: d.clone(), status: "NEEDS-ACTION".into(), ..TaskRecord::default() };
            due_of(&rec, &c)
        });
        Ok(QuickReading {
            text,
            title: r.title,
            list: r.list,
            due,
            due_text: r.due.unwrap_or_default(),
            rrule: r.rrule.unwrap_or_default(),
            priority: r.priority,
            section: r.section.unwrap_or_default(),
            labels: r.labels.unwrap_or_default(),
            spans: r
                .spans
                .into_iter()
                .map(|s| QuickSpan { start: s.start.max(0) as u32, end: s.end.max(0) as u32, kind: s.kind })
                .collect(),
        })
    }

    /// Adds a task from a quick-add line typed in `view` (under
    /// `section`): on the device at once, sent by the run loop. `read` is
    /// Hearth's reading of this line when it came in (a reading of other
    /// text is ignored). Answers the new task's id.
    #[allow(clippy::too_many_arguments)]
    pub fn tasks_quick_add(
        &self,
        text: String,
        view: TaskViewArg,
        section: String,
        zone: String,
        read: Option<QuickReading>,
        now_ms: i64,
        utc_offset_min: i32,
    ) -> Result<String, CoreError> {
        let read = read.filter(|r| r.text == text).as_ref().map(types::QuickRead::from);
        let q = QuickAdd { text, view: view.into(), section, zone, read, clock: clock(now_ms, utc_offset_min) };
        Ok(self.tasks()?.quick_add(q)?)
    }

    /// Changes a task's fields.
    pub fn tasks_update(&self, id: String, edit: TaskEditArg) -> Result<(), CoreError> {
        let c = Change {
            summary: edit.summary,
            description: edit.description,
            due: edit.due,
            rrule: edit.rrule,
            priority: edit.priority,
            section: edit.section,
            zone: edit.zone,
        };
        Ok(self.tasks()?.update(&id, c)?)
    }

    /// Completes a task (with `children`, its open subtasks too) or opens
    /// it again.
    pub fn tasks_complete(&self, id: String, done: bool, children: bool, now_ms: i64) -> Result<(), CoreError> {
        Ok(self.tasks()?.complete(&id, done, children, now_ms)?)
    }

    /// Moves a task and its subtasks to another list.
    pub fn tasks_move(&self, id: String, to: i64) -> Result<(), CoreError> {
        Ok(self.tasks()?.move_to(&id, to)?)
    }

    /// Deletes a task and its subtasks.
    pub fn tasks_delete(&self, id: String) -> Result<(), CoreError> {
        Ok(self.tasks()?.delete(&id)?)
    }

    /// Sets a list's sections in order; renamed ones carry their tasks.
    pub fn tasks_set_sections(
        &self,
        list: i64,
        sections: Vec<String>,
        renamed: Vec<TaskSectionRename>,
    ) -> Result<(), CoreError> {
        let renamed = renamed.into_iter().map(|r| (r.from, r.to)).collect();
        Ok(self.tasks()?.set_sections(list, sections, renamed)?)
    }

    /// Sends what is waiting and reads Hearth's tasks now (pull to
    /// refresh); Offline when Hearth cannot be reached.
    pub async fn tasks_refresh(&self) -> Result<(), CoreError> {
        let t = self.tasks()?;
        let r = t.refresh(self.session.api()).await;
        self.signed_out_check(r)
    }

    /// Keeps Tasks in step with Hearth until `tasks_stop` (while the app is
    /// in front): changes sent as they are made, others' brought in live.
    pub async fn tasks_run(&self) -> Result<(), CoreError> {
        let t = self.tasks()?;
        let live = self.live_subscribe()?;
        let r = t.run(self.session.api().clone(), live).await;
        self.signed_out_check(r)
    }

    /// Ends `tasks_run`.
    pub fn tasks_stop(&self) {
        if let Ok(t) = self.tasks() {
            t.stop();
        }
    }

    /// How many changes are waiting for Hearth.
    pub fn tasks_waiting(&self) -> Result<u32, CoreError> {
        Ok(self.tasks()?.waiting()? as u32)
    }
}
