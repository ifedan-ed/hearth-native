//! hearth-core-bell: Hearth's notifications on the device (the web's
//! bell).
//!
//! Hearth's list is the truth. The device keeps the last list Hearth
//! gave (the store's bell rows), so the bell opens at once and offline,
//! and replaces it whole at every read: a notification deleted or read on
//! the web or another device leaves or changes here too, and nothing the
//! device once showed stays because the device remembered it. Before
//! this the apps asked for the list only when the bell was opened or the
//! app came to the front, knew nothing of a change made elsewhere until
//! then, had no way to delete, and left what the phone showed of a
//! notification on the lock screen after it was deleted on the web
//! (Maintainer, 2026-12-10).
//!
//! What the person does here (read one, read all, delete one, clear all)
//! shows at once and is queued (offline or not: one path), then sent in
//! order by [`Bell::run`] or [`Bell::refresh`]. A list read while changes
//! still wait has them applied over it, so a notification deleted here
//! while Hearth could not be reached does not come back.
//!
//! While the app is in front, [`Bell::run`] listens to Hearth's live
//! events (`notification`: a new one; `notifications`: read, removed or
//! cleared somewhere) and reads the list again, so a change elsewhere
//! shows within a moment. With the app behind, Hearth's silent push wakes
//! it for one [`Bell::refresh`]; either way the app then asks
//! [`Bell::withdrawn`] which of the notifications the phone still shows
//! are read or gone, and takes those off the lock screen.
//!
//! The other way round, one the person dismisses on the phone (swiped
//! away, or tapped) is marked read, not deleted: Android tells the app of
//! each, iOS of most, and [`Bell::look`] finds the rest.

use hearth_core_api::{Client, Error as ApiError, Heard, Subscription, types};
use hearth_core_store::{BellOp, BellRow, Store, now_ms};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::sync::Notify;

/// The first wait before trying Hearth again while it cannot be reached;
/// doubled up to [`RETRY_MOST`].
const RETRY_FIRST: Duration = Duration::from_secs(2);
const RETRY_MOST: Duration = Duration::from_secs(60);

/// Live events are gathered this long before the list is read again (a
/// run of reads on the web is one read here).
const EVENTS_SETTLE: Duration = Duration::from_millis(300);

/// The setting that keeps what the phone showed at the last [`Bell::look`]
/// ("id:milliseconds", spaces between).
const LOOKED: &str = "bell_looked";

/// What a look takes as the person's doing is at most this old: the
/// system lets go of old notifications by itself.
const LOOK_BACK_MS: i64 = 2 * 24 * 60 * 60 * 1000;

/// With this many still shown, the system may have made room for new ones
/// by itself, so nothing is concluded from one that is gone.
const LOOK_MOST: usize = 50;

/// What the core tells the app about the bell, from any thread.
pub trait BellSink: Send + Sync {
    /// The list or the unread count changed: read them again.
    fn changed(&self);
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
}

/// The bell as a screen shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    /// The notifications, newest first.
    pub items: Vec<BellRow>,
    /// How many are unread, those the list does not hold included: the
    /// bell's mark and the app icon's badge.
    pub unread: u32,
}

/// A notification the phone shows (its notification centre or shade).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shown {
    /// Hearth's id of it (the push carried it).
    pub id: i64,
    /// When the phone showed it, Unix milliseconds on the phone's clock.
    pub at_ms: i64,
}

/// The bell of one account.
pub struct Bell {
    store: Arc<Store>,
    sink: Arc<dyn BellSink>,
    /// Rings when a change is queued (or [`Bell::stop`] is asked): the
    /// run loop sends at once.
    wake: Notify,
    /// One send or read of Hearth at a time: two at once would send a
    /// queued change twice, or keep the older of two lists.
    busy: tokio::sync::Mutex<()>,
    /// The run loop is running (a second one returns at once).
    running: AtomicBool,
    /// The run loop should end.
    stopping: AtomicBool,
}

impl Bell {
    /// The bell over an account's store; `sink` hears of every change.
    pub fn new(store: Arc<Store>, sink: Arc<dyn BellSink>) -> Self {
        Bell {
            store,
            sink,
            wake: Notify::new(),
            busy: tokio::sync::Mutex::new(()),
            running: AtomicBool::new(false),
            stopping: AtomicBool::new(false),
        }
    }

    /// The list and the unread count, from the device alone.
    pub fn page(&self) -> Result<Page, Error> {
        let items = self.store.bell_rows()?;
        let listed = items.iter().filter(|r| !r.read).count() as u32;
        Ok(Page { unread: self.store.bell_state()?.beyond + listed, items })
    }

    /// Marks one notification read (`id`), or every one (`None`): shown
    /// at once, sent when Hearth can be reached.
    pub fn mark_read(&self, id: Option<i64>) -> Result<(), Error> {
        self.change(id.map_or(BellOp::ReadAll, BellOp::Read))
    }

    /// Deletes one notification: gone at once, here and (once Hearth has
    /// it) everywhere.
    pub fn delete(&self, id: i64) -> Result<(), Error> {
        self.change(BellOp::Delete(id))
    }

    /// Deletes every notification the list holds and every older one: up
    /// to the newest one listed now, so one that arrives before Hearth
    /// hears of this is not deleted unseen.
    pub fn clear(&self) -> Result<(), Error> {
        match self.store.bell_rows()?.first() {
            Some(newest) => self.change(BellOp::Clear { through: newest.id }),
            None => Ok(()),
        }
    }

    /// Applies and queues a change; one that changes nothing (reading
    /// what is read) is not sent.
    fn change(&self, op: BellOp) -> Result<(), Error> {
        if self.store.push_bell_out(op)? {
            self.sink.changed();
            self.wake.notify_one();
        }
        Ok(())
    }

    /// How many changes are waiting for Hearth.
    pub fn waiting(&self) -> Result<usize, Error> {
        Ok(self.store.bell_outbox()?.len())
    }

    /// Which of the notifications the phone shows should be taken off
    /// it: those read (here or elsewhere), and those the device knows are
    /// gone from Hearth. One absent from the list is gone only if the
    /// phone showed it before Hearth was last asked for the list (a later
    /// one is newer than the list), and not when it may be one of the
    /// unread ones the list is too short to hold (older than its oldest
    /// row while Hearth counts unread ones beyond it).
    pub fn withdrawn(&self, shown: &[Shown]) -> Result<Vec<i64>, Error> {
        let rows = self.store.bell_rows()?;
        let state = self.store.bell_state()?;
        let oldest = rows.last().map(|r| r.id);
        let gone = |s: &Shown| match rows.iter().find(|r| r.id == s.id) {
            Some(row) => row.read,
            None => {
                let beyond_the_list = state.beyond > 0 && oldest.is_none_or(|o| s.id < o);
                s.at_ms < state.asked_ms && !beyond_the_list
            }
        };
        Ok(shown.iter().filter(|&s| gone(s)).map(|s| s.id).collect())
    }

    /// The app's look at what the phone shows (`shown`; None when it
    /// cannot say, its notifications being off), for a system that does
    /// not tell the app of every dismissal (iOS, a stack cleared at once).
    /// An unread notification the last look saw and this one does not was
    /// cleared by the person: marked read. Only one a look saw counts, so
    /// what was never shown is never read. Answers what to take off the
    /// phone, as [`Bell::withdrawn`]; that is not the person's doing and
    /// is not remembered.
    pub fn look(&self, shown: Option<&[Shown]>) -> Result<Vec<i64>, Error> {
        let Some(shown) = shown else {
            self.store.set_setting(LOOKED, "")?;
            return Ok(Vec::new());
        };
        let gone = self.withdrawn(shown)?;
        let unread: Vec<i64> = self.store.bell_rows()?.iter().filter(|r| !r.read).map(|r| r.id).collect();
        let before = self.store.setting(LOOKED)?.unwrap_or_default();
        if shown.len() < LOOK_MOST {
            let since = now_ms() - LOOK_BACK_MS;
            for s in before.split(' ').filter_map(looked) {
                if s.at_ms > since && unread.contains(&s.id) && !shown.iter().any(|x| x.id == s.id) {
                    self.mark_read(Some(s.id))?;
                }
            }
        }
        // One not listed yet waits for the list: until then a mark set by
        // an older list (none unread) could take it off the phone.
        let now: Vec<String> = shown
            .iter()
            .filter(|s| unread.contains(&s.id) && !gone.contains(&s.id))
            .map(|s| format!("{}:{}", s.id, s.at_ms))
            .collect();
        let now = now.join(" ");
        if now != before {
            self.store.set_setting(LOOKED, &now)?;
        }
        Ok(gone)
    }

    /// Sends what is waiting and reads Hearth's list now (the bell
    /// opened, pulled down, or the app woken by Hearth's silent push);
    /// Offline when Hearth cannot be reached, and the device's list stays.
    pub async fn refresh(&self, api: &Client) -> Result<(), Error> {
        let _one = self.busy.lock().await;
        self.send_queued(api).await?;
        self.fetch(api).await
    }

    /// Sends what is queued and, when Hearth dropped a change, reads its
    /// list again.
    async fn send(&self, api: &Client) -> Result<(), Error> {
        let _one = self.busy.lock().await;
        if self.send_queued(api).await? {
            self.fetch(api).await?;
        }
        Ok(())
    }

    /// Reads Hearth's list into the store as the truth (the changes
    /// still waiting applied over it) and tells the app.
    async fn fetch(&self, api: &Client) -> Result<(), Error> {
        // Taken before the question is sent: whatever the phone showed
        // before this moment was made before Hearth answered.
        let asked_ms = now_ms();
        let out = api.notifications().await?;
        let rows: Vec<BellRow> = out.items.into_iter().map(row_of).collect();
        self.store.put_bell_snapshot(&rows, u32::try_from(out.unread).unwrap_or(0), asked_ms)?;
        self.sink.changed();
        Ok(())
    }

    /// Sends the queued changes in order until Hearth cannot be reached.
    /// Answers whether Hearth refused one, so its list should be read
    /// again (the device shows what Hearth has, not what was refused).
    async fn send_queued(&self, api: &Client) -> Result<bool, Error> {
        let mut reread = false;
        for o in self.store.bell_outbox()? {
            let sent = match o.op {
                BellOp::Read(id) => api.notifications_read(&types::MarkReadInputBody { id: Some(id) }).await,
                BellOp::ReadAll => api.notifications_read(&types::MarkReadInputBody { id: None }).await,
                BellOp::Delete(id) => api.notification_delete(id).await,
                BellOp::Clear { through } => api.notifications_clear(Some(through)).await,
            };
            match sent {
                Ok(()) => {}
                // Not now: the change waits (offline), or the session is
                // gone and the app signs out.
                Err(e @ (ApiError::Offline | ApiError::SignedOut | ApiError::Wiped | ApiError::UpdateRequired)) => {
                    return Err(e.into());
                }
                // Refused for good (Hearth does not know the notification,
                // or the call): dropped, and Hearth's list shows again.
                Err(_) => reread = true,
            }
            self.store.remove_bell_out(o.n)?;
        }
        Ok(reread)
    }

    /// Keeps the bell in step with Hearth until [`Bell::stop`]: reads
    /// Hearth at once, sends each change as it is queued, reads again
    /// when the account's live connection (`live`) says a notification
    /// arrived or was read or removed elsewhere, or that it was opened
    /// again (what was sent meanwhile was never heard), and while Hearth
    /// cannot be reached tries again, waiting longer each time (a new
    /// change tries at once).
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
                Err(Error::Api(ApiError::Offline)) => {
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
                h = live.next() => if concerns_bell(&h) {
                    // A run of changes is one read.
                    live.settle(EVENTS_SETTLE, |_| false).await;
                    read = true;
                },
            }
        }
    }

    /// Ends [`Bell::run`] (the app went to the background, or signed
    /// out); what is still queued is sent at the next run or refresh.
    pub fn stop(&self) {
        self.stopping.store(true, Ordering::SeqCst);
        self.wake.notify_one();
    }
}

/// What makes the bell read Hearth again: a notification arrived, or
/// was read or removed elsewhere, or the connection was opened again.
fn concerns_bell(h: &Heard) -> bool {
    match h {
        Heard::Resumed => true,
        Heard::Event(e) => e.kind == "notification" || e.kind == "notifications",
    }
}

/// One notification of the last look, as [`LOOKED`] keeps it.
fn looked(text: &str) -> Option<Shown> {
    let (id, at_ms) = text.split_once(':')?;
    Some(Shown { id: id.parse().ok()?, at_ms: at_ms.parse().ok()? })
}

/// Hearth's notification as the store keeps it.
fn row_of(n: types::Notification) -> BellRow {
    BellRow {
        id: n.id,
        kind: n.kind,
        subject: n.subject,
        link: n.link,
        created: n.created_at,
        read: n.read_at.is_some(),
    }
}

#[cfg(test)]
mod tests;
