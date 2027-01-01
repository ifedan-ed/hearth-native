//! Folders on screen kept current while the app is in front: a change in
//! files the person can see (Hearth's `files` event), or the account's
//! connection opened again, lists them again.
//!
//! Hearth's `files` event names the file, not its folder, so every folder
//! shown is listed again on each one. Each listing carries the folder's
//! validator, so an unchanged folder costs a 304 and no rows move; a
//! burst (a folder of uploads, a note's autosaves) is read once after it
//! settles. What changed reaches the app as the usual folder change, which
//! also tells the system's file browsers (the iOS File Provider's
//! signalEnumerator, Android's notifyChange).

use super::{Files, normal};
use hearth_core_api::{Client, Heard, Subscription};
use std::collections::BTreeSet;
use std::time::Duration;

/// How long a burst of file events may run before the folders are read.
const SETTLE: Duration = Duration::from_millis(300);

/// What makes folders on screen be listed again.
fn concerns_files(h: &Heard) -> bool {
    match h {
        Heard::Resumed => true,
        Heard::Event(e) => e.kind == "files",
    }
}

impl Files {
    /// Follows the account's connection (`live`) for as long as the
    /// account is open: after each change heard, lists again the folders
    /// `shown` names (read anew each time) and tells `changed` of each
    /// whose rows changed. A listing that fails (offline, refused) is left
    /// for the next change or reconnection; the app's own refresh reports
    /// errors.
    pub async fn follow(
        &self,
        api: &Client,
        mut live: Subscription,
        shown: impl Fn() -> BTreeSet<String>,
        changed: impl Fn(&str),
    ) {
        loop {
            let h = live.next().await;
            if !concerns_files(&h) {
                continue;
            }
            live.settle(SETTLE, |_| false).await;
            for path in shown() {
                if let Ok(true) = self.refresh(api, &path).await {
                    changed(&normal(&path));
                }
            }
        }
    }
}
