//! The bell's part of the interface: Hearth's notifications as the
//! device keeps them (hearth-core-bell), read from the device at once,
//! changed there (read, delete, clear all) offline or not, kept in step
//! with Hearth while the app is in front, and the notifications the
//! phone still shows that should be taken off it. The logic is
//! hearth-core-bell's; this converts to records UniFFI carries.

use super::{CoreError, Hearth};
use hearth_core_bell as bell;
use std::sync::Arc;

/// What the core tells the app about the bell, from any thread.
#[uniffi::export(with_foreign)]
pub trait BellObserver: Send + Sync {
    /// The list or the unread count changed (here, or on Hearth): read
    /// `bell` again, set the badge, withdraw what `bell_withdrawn` names.
    fn bell_changed(&self);
}

/// The adapter from the app's observer to the crate's sink.
pub(crate) struct Sink(pub(crate) Arc<std::sync::Mutex<Option<Arc<dyn BellObserver>>>>);

impl bell::BellSink for Sink {
    fn changed(&self) {
        let o = self.0.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(o) = o {
            o.bell_changed();
        }
    }
}

impl From<bell::Error> for CoreError {
    fn from(e: bell::Error) -> Self {
        match e {
            bell::Error::Api(a) => a.into(),
            bell::Error::Store(s) => CoreError::Internal { message: s.to_string() },
        }
    }
}

/// The person's notifications as the web's bell shows them.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct NotificationsPage {
    /// Newest first.
    pub items: Vec<AppNotification>,
    /// How many are unread (all, not only those listed): the icon's badge.
    pub unread: u32,
}

/// One of Hearth's notifications.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AppNotification {
    /// Hearth's id.
    pub id: i64,
    /// What it is about (Hearth's kind: share, mention, ...).
    pub kind: String,
    /// Its line.
    pub subject: String,
    /// The path on Hearth a tap opens (the apps route it as a link).
    pub link: String,
    /// When it was made (RFC 3339).
    pub created_at: String,
    /// Read already.
    pub read: bool,
}

/// One of Hearth's notifications as the phone shows it (the notification
/// centre, the shade): asked of the system by the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct ShownNotification {
    /// Hearth's id of it, as the push carried it.
    pub id: i64,
    /// When the phone showed it, Unix milliseconds.
    pub at_ms: i64,
}

#[uniffi::export(async_runtime = "tokio")]
impl Hearth {
    /// Where the bell tells the app of changes.
    pub fn bell_observe(&self, observer: Arc<dyn BellObserver>) {
        *self.bell_observer.lock().unwrap_or_else(|e| e.into_inner()) = Some(observer);
    }

    /// The notifications and the unread count from the device: Hearth's
    /// last list with the person's changes since. No network.
    pub fn bell(&self) -> Result<NotificationsPage, CoreError> {
        let page = self.the_bell()?.page()?;
        Ok(NotificationsPage {
            items: page
                .items
                .into_iter()
                .map(|r| AppNotification {
                    id: r.id,
                    kind: r.kind,
                    subject: r.subject,
                    link: r.link,
                    created_at: r.created,
                    read: r.read,
                })
                .collect(),
            unread: page.unread,
        })
    }

    /// Marks one notification read (`id`), or all of them (`None`): at
    /// once on the device, on Hearth when it can be reached.
    pub fn bell_mark_read(&self, id: Option<i64>) -> Result<(), CoreError> {
        Ok(self.the_bell()?.mark_read(id)?)
    }

    /// Deletes one notification: at once on the device, on Hearth (and
    /// so everywhere) when it can be reached.
    pub fn bell_delete(&self, id: i64) -> Result<(), CoreError> {
        Ok(self.the_bell()?.delete(id)?)
    }

    /// Deletes every notification (Clear all).
    pub fn bell_clear(&self) -> Result<(), CoreError> {
        Ok(self.the_bell()?.clear()?)
    }

    /// Sends what is waiting and reads Hearth's list now (the bell
    /// opened or pulled down, the app woken by Hearth's silent push);
    /// Offline when Hearth cannot be reached.
    pub async fn bell_refresh(&self) -> Result<(), CoreError> {
        let b = self.the_bell()?;
        let r = b.refresh(self.session.api()).await;
        self.signed_out_check(r)
    }

    /// Keeps the bell in step with Hearth until `bell_stop` (while the
    /// app is in front): changes sent as they are made, a notification
    /// that arrives, or is read or removed elsewhere, brought in live.
    pub async fn bell_run(&self) -> Result<(), CoreError> {
        let b = self.the_bell()?;
        let live = self.live_subscribe()?;
        let r = b.run(self.session.api().clone(), live).await;
        self.signed_out_check(r)
    }

    /// Ends `bell_run`.
    pub fn bell_stop(&self) {
        if let Ok(b) = self.the_bell() {
            b.stop();
        }
    }

    /// How many changes to the bell are waiting for Hearth.
    pub fn bell_waiting(&self) -> Result<u32, CoreError> {
        Ok(self.the_bell()?.waiting()? as u32)
    }

    /// Which of the notifications the phone shows (`shown`) are read or
    /// gone and should be taken off it; the rest stay.
    pub fn bell_withdrawn(&self, shown: Vec<ShownNotification>) -> Result<Vec<i64>, CoreError> {
        let shown: Vec<bell::Shown> = shown.into_iter().map(|s| bell::Shown { id: s.id, at_ms: s.at_ms }).collect();
        Ok(self.the_bell()?.withdrawn(&shown)?)
    }

    /// The app's look at what the phone shows now (none: it cannot say,
    /// notifications being off). What the last look saw and is no longer
    /// shown was cleared by the person and is marked read, here and on
    /// Hearth; answers what to take off the phone, as `bell_withdrawn`.
    /// For iOS, which does not tell the app of every dismissal.
    pub fn bell_look(&self, shown: Option<Vec<ShownNotification>>) -> Result<Vec<i64>, CoreError> {
        let shown: Option<Vec<bell::Shown>> =
            shown.map(|all| all.into_iter().map(|s| bell::Shown { id: s.id, at_ms: s.at_ms }).collect());
        Ok(self.the_bell()?.look(shown.as_deref())?)
    }
}
