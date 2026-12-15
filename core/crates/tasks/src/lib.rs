//! hearth-core-tasks: Hearth's Tasks on the device.
//!
//! Task lists are calendars that hold tasks (VTODO), so the same tasks
//! sync over CalDAV to other apps; this crate uses Hearth's tasks API, as
//! the web's Tasks screen does (Todoist the reference: the Inbox, Today,
//! Upcoming, Important, lists with sections, quick add that reads dates
//! and #lists as typed). On the device:
//!   - dates: dues read on the person's clock (days, overdue);
//!   - view: what a screen shows, from the store alone (the views, the
//!     tree of subtasks, the headings, the counts);
//!   - sync: the store kept in step with Hearth, every change applied on
//!     the device at once and queued (an outbox) until Hearth has it, the
//!     live events that bring others' changes, quick add.

pub mod dates;
pub mod sync;
pub mod view;

pub use sync::{Change, QuickAdd, Tasks};

use hearth_core_api::Error as ApiError;

/// What the core tells the app about Tasks, from any thread.
pub trait TasksSink: Send + Sync {
    /// The tasks or lists changed: read them again if shown.
    fn changed(&self);
    /// A task made or moved on the device got Hearth's id.
    fn renamed(&self, from: &str, to: &str);
    /// Hearth refused a change made on the device (its words); the device
    /// shows Hearth's version again.
    fn refused(&self, message: &str);
}

/// What can go wrong.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A call to Hearth failed.
    #[error(transparent)]
    Api(#[from] ApiError),
    /// The store failed.
    #[error(transparent)]
    Store(#[from] hearth_core_store::Error),
    /// No such task or list on the device.
    #[error("not on this device")]
    NotFound,
    /// The list may only be read.
    #[error("read only")]
    ReadOnly,
    /// A queued change could not be written or read back (a bug).
    #[error("{0}")]
    Internal(String),
}

/// JSON's failure as the crate's.
pub(crate) fn json_err(e: serde_json::Error) -> Error {
    Error::Internal(format!("json: {e}"))
}

#[cfg(test)]
mod tests;
