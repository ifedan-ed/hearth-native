//! The account's one live connection to Hearth for the apps
//! (hearth_core_api::Live), and what follows it in the core: the folders
//! and the Notes lists on screen, and the system's contacts and calendars
//! (on Android, their sync adapters). The bell, Tasks, the Copilot's watch
//! and an open note subscribe to the same connection (bell.rs, tasks.rs,
//! copilot.rs, notes.rs). Hearth Talk keeps its own.
//!
//! The app says when it is in front (`live_front`): the connection is open
//! only then, and every opening has everything on screen read again (a
//! return to the front, a reconnection, the end of being offline). The
//! connection is made for the signed-in account when the app comes to the
//! front or a part first asks to hear it, so an extension that never does
//! opens nothing; it is dropped when the account is (sign-out, wipe,
//! another account), so each account has its own and only one.

use super::{CoreError, Hearth, runtime};
use hearth_core_api::{Heard, Live, Subscription, Tap};
use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// What the core tells the app of Hearth's live changes it does not keep
/// itself, from any thread.
#[uniffi::export(with_foreign)]
pub trait LiveObserver: Send + Sync {
    /// Contacts, calendars or tasks changed on Hearth (or may have: the
    /// connection was opened again). Android asks its sync adapters to
    /// sync now; Apple's system accounts fetch on the system's schedule.
    fn pim_changed(&self);
}

/// How long a burst of contact and calendar changes may run before the
/// app is told (one sync for the burst).
const PIM_SETTLE: Duration = Duration::from_secs(2);

/// What the screens show that the connection keeps current.
#[derive(Default)]
pub(crate) struct Watched {
    /// The folders each part of the app shows (the app's screens,
    /// Android's documents provider), by the part's name.
    folders: HashMap<String, BTreeSet<String>>,
    /// The Notes lists are on screen.
    notes: bool,
}

impl Watched {
    /// Every folder shown, by any part.
    fn folders(&self) -> BTreeSet<String> {
        self.folders.values().flatten().cloned().collect()
    }
}

/// An account's connection with the work that follows it, which ends
/// with it.
pub(crate) struct AccountLive {
    live: Live,
    followers: Vec<tokio::task::AbortHandle>,
}

impl Drop for AccountLive {
    fn drop(&mut self) {
        for f in &self.followers {
            f.abort();
        }
    }
}

#[uniffi::export]
impl Hearth {
    /// The app came to the front (`true`: the connection opens and what is
    /// on screen is read again) or went behind (`false`: it closes). Call
    /// it at every change, signed in or not; nothing opens until then.
    pub fn live_front(&self, front: bool) {
        self.front.store(front, Ordering::SeqCst);
        let made = self.live.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|l| l.live.set_front(front));
        if made.is_none() && front {
            // Signed in with no connection yet: made now. Signed out:
            // nothing to open (the sign-in makes it).
            let _ = self.live_tap();
        }
    }

    /// The network came back: the connection tries again at once instead
    /// of at the end of its wait.
    pub fn live_network_back(&self) {
        if let Some(l) = self.live.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            l.live.network_back();
        }
    }

    /// Where the connection tells the app of contacts' and calendars'
    /// changes.
    pub fn live_observe(&self, observer: Arc<dyn LiveObserver>) {
        *self.live_observer.lock().unwrap_or_else(|e| e.into_inner()) = Some(observer);
    }

    /// A connection is open now (the diagnostics, tests).
    pub fn live_open(&self) -> bool {
        self.live.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|l| l.live.is_open())
    }

    /// How many connections the account's has opened so far (tests: one
    /// per opening, never one per part).
    pub fn live_opened(&self) -> u64 {
        self.live.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map_or(0, |l| l.live.opened())
    }

    /// The folders `owner` (a part of the app: `app`, `provider`) shows
    /// now, replacing what it said before (empty: none). While the app is
    /// in front, a change in files listed again each folder any part
    /// shows, and a folder whose rows changed is told as `folder_changed`.
    pub fn files_watch(&self, owner: String, paths: Vec<String>) {
        let paths: BTreeSet<String> = paths.iter().map(|p| hearth_core_files::normal(p)).collect();
        let mut w = self.watched.lock().unwrap_or_else(|e| e.into_inner());
        if paths.is_empty() {
            w.folders.remove(&owner);
        } else {
            w.folders.insert(owner, paths);
        }
    }

    /// The Notes lists are on screen (`true`) or not: while they are and
    /// the app is in front, a change in files brings Notes up to date.
    pub fn notes_watch(&self, shown: bool) {
        self.watched.lock().unwrap_or_else(|e| e.into_inner()).notes = shown;
    }
}

impl Hearth {
    /// A handle on the signed-in account's connection, made (with its
    /// followers) at the first ask. SignedOut without an account.
    pub(crate) fn live_tap(&self) -> Result<Tap, CoreError> {
        let mut slot = self.live.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(l) = slot.as_ref() {
            return Ok(l.live.tap());
        }
        let files = self.files()?;
        let notes = self.notes()?;
        let api = self.session.api().clone();
        let rt = runtime().handle();
        let live = Live::start(api.clone(), rt, self.front.load(Ordering::SeqCst));
        let mut followers = Vec::new();
        {
            let (sub, api, watched, observer) =
                (live.subscribe(), api.clone(), self.watched.clone(), self.observer.clone());
            followers.push(
                rt.spawn(async move {
                    let shown = || watched.lock().unwrap_or_else(|e| e.into_inner()).folders();
                    files.follow(&api, sub, shown, |path| observer.folder_changed(path.to_string())).await
                })
                .abort_handle(),
            );
        }
        {
            let (sub, api, watched) = (live.subscribe(), api.clone(), self.watched.clone());
            followers.push(
                rt.spawn(async move {
                    let shown = || watched.lock().unwrap_or_else(|e| e.into_inner()).notes;
                    notes.follow(&api, sub, shown).await
                })
                .abort_handle(),
            );
        }
        {
            let (sub, observer) = (live.subscribe(), self.live_observer.clone());
            followers.push(rt.spawn(follow_pim(sub, observer)).abort_handle());
        }
        let tap = live.tap();
        *slot = Some(AccountLive { live, followers });
        Ok(tap)
    }

    /// A subscription to the signed-in account's connection.
    pub(crate) fn live_subscribe(&self) -> Result<Subscription, CoreError> {
        Ok(self.live_tap()?.subscribe())
    }
}

/// Tells the app of contacts' and calendars' changes (`pim.*` events, or
/// the connection opened again), once per burst.
async fn follow_pim(mut live: Subscription, observer: Arc<Mutex<Option<Arc<dyn LiveObserver>>>>) {
    let concerns = |h: &Heard| match h {
        Heard::Resumed => true,
        Heard::Event(e) => e.kind == "pim.object" || e.kind == "pim.collection",
    };
    loop {
        let h = live.next().await;
        if !concerns(&h) {
            continue;
        }
        live.settle(PIM_SETTLE, |_| false).await;
        let o = observer.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(o) = o {
            o.pim_changed();
        }
    }
}
