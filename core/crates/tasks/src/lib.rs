//! hearth-core-tasks: the task lists and tasks of the app's own Tasks
//! screen, through Hearth's Tasks API (the web's), so Hearth keeps the
//! one iCalendar parser for them.
//!
//! Apple's Reminders reads the same lists over CalDAV through the
//! configuration profile, and Android's system has no tasks store, so on
//! Android this screen is where the lists live (hearth-core-dav serves
//! the calendar and contacts). Every edit is conditioned on the task's
//! ETag: a task changed elsewhere meanwhile is refused (412), and the
//! screen reads it again rather than overwriting it.

use hearth_core_api::{Client, Error, types};

/// A task list (a Hearth calendar that holds tasks).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskList {
    /// Hearth's id.
    pub id: i64,
    /// Its name.
    pub name: String,
    /// `#rrggbb`, empty for none.
    pub color: String,
    /// One may add and change tasks in it.
    pub writable: bool,
}

/// A task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    /// Its list.
    pub list: i64,
    /// Its name in the list (with `list`, what names it).
    pub uri: String,
    /// The version, sent with every change.
    pub etag: String,
    /// Title.
    pub summary: String,
    /// Notes.
    pub description: String,
    /// `2026-11-30` or an RFC 3339 time; empty for none.
    pub due: String,
    /// Done.
    pub done: bool,
    /// 0 none, 1 (highest) to 9.
    pub priority: i64,
    /// The UID of the task it is a subtask of; empty at the top.
    pub parent: String,
    /// Its UID.
    pub uid: String,
}

/// The lists, in Hearth's order, hidden ones left out.
pub async fn lists(api: &Client) -> Result<Vec<TaskList>, Error> {
    let out = api.task_lists().await?;
    Ok(out
        .lists
        .into_iter()
        .filter(|c| !c.hidden)
        .map(|c| TaskList { id: c.id, name: c.name, color: c.color, writable: c.writable })
        .collect())
}

/// The tasks of some lists (none named: all one sees).
pub async fn tasks(api: &Client, lists: &[i64]) -> Result<Vec<Task>, Error> {
    let ids: Vec<String> = lists.iter().map(i64::to_string).collect();
    let joined = ids.join(",");
    let out = api.tasks(if joined.is_empty() { None } else { Some(joined.as_str()) }).await?;
    Ok(out.tasks.into_iter().map(task_of).collect())
}

/// Adds a task.
pub async fn create(api: &Client, list: i64, summary: &str, due: &str) -> Result<Task, Error> {
    let edit = types::TaskEdit {
        summary: Some(summary.into()),
        due: (!due.is_empty()).then(|| due.to_string()),
        ..Default::default()
    };
    Ok(task_of(api.task_create(&types::TaskCreateInputBody { list, task: edit }).await?))
}

/// Changes a task's title, notes and due date (an empty due removes it).
pub async fn update(api: &Client, t: &Task, summary: &str, description: &str, due: &str) -> Result<Task, Error> {
    let edit = types::TaskEdit {
        summary: Some(summary.into()),
        description: Some(description.into()),
        due: Some(due.into()),
        ..Default::default()
    };
    let body = types::TaskUpdateInputBody { etag: Some(t.etag.clone()), task: edit };
    Ok(task_of(api.task_update(t.list, &t.uri, &body).await?))
}

/// Marks a task done or open again; answers the tasks it changed (a
/// repeating task's next occurrence among them).
pub async fn set_done(api: &Client, t: &Task, done: bool) -> Result<Vec<Task>, Error> {
    let body = types::TaskCompleteInputBody { etag: Some(t.etag.clone()), done, children: None };
    Ok(api.task_complete(t.list, &t.uri, &body).await?.tasks.into_iter().map(task_of).collect())
}

/// Removes a task (and its subtasks).
pub async fn delete(api: &Client, t: &Task) -> Result<(), Error> {
    api.task_delete(t.list, &t.uri, Some(&t.etag), Some(true)).await?;
    Ok(())
}

fn task_of(t: types::Task) -> Task {
    Task {
        list: t.list,
        uri: t.uri,
        etag: t.etag,
        done: t.status == "COMPLETED",
        summary: t.summary,
        description: t.description.unwrap_or_default(),
        due: t.due.unwrap_or_default(),
        priority: t.priority,
        parent: t.parent.unwrap_or_default(),
        uid: t.uid,
    }
}
