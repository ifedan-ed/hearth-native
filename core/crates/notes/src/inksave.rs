//! Saving drawings so that nothing drawn is lost.
//!
//! A save first writes what this device changed (the strokes it added,
//! with their points, and the ids it erased) into a file of the account's
//! folder, `ink-waiting/<name>.json`, and only then talks to Hearth: read
//! the drawing's file, merge the change into it by stroke id, write it
//! back on the condition that the file is still the one read (If-Match;
//! when another device wrote in between, read and merge again). The
//! waiting change is removed once Hearth has it.
//!
//! So a drawing made with Hearth out of reach is kept: the save answers
//! with the drawing as the device holds it, reading the drawing answers
//! with the waiting change on top (Hearth's file under it when it can be
//! reached), and the next refresh sends it ([`Notes::send_ink`]).

use crate::ink::{self, Ink};
use crate::sync::Notes;
use crate::{Error, passing};
use hearth_core_api::{Client, Error as ApiError};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;

/// How often a save reads and merges again when the file changed between
/// its read and its write, before it leaves the change waiting.
const MERGE_TRIES: usize = 4;

/// A drawing's change this device made and Hearth does not have yet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Waiting {
    /// The drawing's file in the person's Files.
    path: String,
    /// The drawing as the device holds it.
    mine: Ink,
    /// The ids of the strokes in `mine` that the device added.
    added: HashSet<String>,
    /// The ids the device erased.
    erased: HashSet<String>,
}

impl Waiting {
    /// A later save's change on top of this one: per stroke, the later
    /// word counts (added then erased is erased; erased then drawn again
    /// under the same id, an undo, is added).
    fn fold(&mut self, mine: &Ink, added: &HashSet<String>, erased: &HashSet<String>) {
        // Strokes added before and still waiting are in `mine` only if
        // the canvas still holds them; those it no longer holds were
        // erased, which `erased` says.
        let mut kept: Vec<ink::Stroke> =
            self.mine.strokes.iter().filter(|s| self.added.contains(&s.id)).cloned().collect();
        for id in added {
            self.erased.remove(id);
            self.added.insert(id.clone());
        }
        for id in erased {
            self.added.remove(id);
            self.erased.insert(id.clone());
        }
        // `mine` now, with the waiting strokes it does not show (drawn in
        // an editor opened before Hearth's file could be read) kept.
        let shown: HashSet<&str> = mine.strokes.iter().map(|s| s.id.as_str()).collect();
        kept.retain(|s| self.added.contains(&s.id) && !shown.contains(s.id.as_str()));
        let mut next = mine.clone();
        next.strokes.extend(kept);
        next.w = next.w.max(self.mine.w);
        next.h = next.h.max(self.mine.h);
        self.mine = next;
    }

    /// The change on top of `file`.
    fn over(&self, file: &Ink) -> Ink {
        ink::merge(file, &self.mine, &self.added, &self.erased)
    }
}

impl Notes {
    /// Where a drawing's waiting change is kept.
    fn waiting_file(&self, path: &str) -> PathBuf {
        self.dir.join("ink-waiting").join(format!("{:016x}.json", crate::sync::fnv(path)))
    }

    /// A drawing's waiting change, if it has one.
    fn waiting(&self, path: &str) -> Result<Option<Waiting>, Error> {
        match std::fs::read(self.waiting_file(path)) {
            Ok(b) => Ok(Some(serde_json::from_slice(&b).map_err(|e| Error::Internal(format!("ink waiting: {e}")))?)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(Error::Internal(format!("ink waiting: {e}"))),
        }
    }

    /// Writes a waiting change: to a file beside it first, renamed over
    /// it, so it is never half written.
    fn keep_waiting(&self, w: &Waiting) -> Result<(), Error> {
        let io = |e: std::io::Error| Error::Internal(format!("ink waiting: {e}"));
        let file = self.waiting_file(&w.path);
        std::fs::create_dir_all(file.parent().unwrap_or(&self.dir)).map_err(io)?;
        let part = file.with_extension("part");
        let text = serde_json::to_vec(w).map_err(|e| Error::Internal(e.to_string()))?;
        std::fs::write(&part, text).and_then(|()| std::fs::rename(&part, &file)).map_err(io)
    }

    /// Hearth's file of a drawing with its etag, or None when it is not
    /// there (deleted).
    async fn fetch_ink(&self, api: &Client, path: &str) -> Result<Option<(Ink, String)>, Error> {
        let dest = self.dir.join("notes-staging").join(format!("read-{}.svg", rand::random::<u64>()));
        std::fs::create_dir_all(dest.parent().unwrap_or(&self.dir)).map_err(|e| Error::Internal(e.to_string()))?;
        let a = api.fetch_to(&api.files_download_request(Some(path), None, None, None, None, None), &dest).await;
        let text = std::fs::read_to_string(&dest).unwrap_or_default();
        let _ = std::fs::remove_file(&dest);
        let a = a?;
        match a.refusal() {
            None => Ok(Some((ink::from_svg(&text), a.header("etag").unwrap_or("").trim_matches('"').to_string()))),
            Some(ApiError::Api { status: 404 | 410, .. }) => Ok(None),
            Some(e) => Err(e.into()),
        }
    }

    /// Reads a drawing (`path` in the person's Files): Hearth's file with
    /// this device's waiting change on top. With Hearth out of reach and
    /// a change waiting, the drawing as the device holds it.
    pub async fn read_ink(&self, api: &Client, path: &str) -> Result<Ink, Error> {
        let _one = self.ink.lock().await;
        let waiting = self.waiting(path)?;
        match (self.fetch_ink(api, path).await, waiting) {
            (Ok(Some((file, _))), Some(w)) => Ok(w.over(&file)),
            (Ok(Some((file, _))), None) => Ok(file),
            (Ok(None), Some(w)) => Ok(w.mine),
            (Ok(None), None) => Err(Error::NotFound),
            (Err(e), Some(w)) if passing(&e) => Ok(w.mine),
            (Err(e), _) => Err(e),
        }
    }

    /// Saves a drawing: `added` and `erased` are the ids this device drew
    /// and took away since its last save, `mine` the drawing as it holds
    /// it. The change is kept on the device first, then merged into
    /// Hearth's file (see the module). Answers the drawing as Hearth now
    /// has it, or, with Hearth out of reach, as the device holds it (the
    /// change waits and is sent by the next refresh). An error is Hearth
    /// refusing the write, or the device failing to keep the change; a
    /// refused change still waits on the device.
    pub async fn save_ink(
        &self,
        api: &Client,
        path: &str,
        mine: &Ink,
        added: &HashSet<String>,
        erased: &HashSet<String>,
    ) -> Result<Ink, Error> {
        let _one = self.ink.lock().await;
        let mut w = self.waiting(path)?.unwrap_or_else(|| Waiting {
            path: path.into(),
            mine: mine.clone(),
            added: HashSet::new(),
            erased: HashSet::new(),
        });
        w.fold(mine, added, erased);
        self.keep_waiting(&w)?;
        match self.send_waiting(api, &w).await {
            Ok(written) => Ok(written),
            Err(e) if passing(&e) => Ok(w.mine),
            Err(e) => Err(e),
        }
    }

    /// Sends every drawing change still waiting. One that Hearth refuses
    /// stays and does not hold up the others; Hearth out of reach ends
    /// the round.
    pub(crate) async fn send_ink(&self, api: &Client) -> Result<(), Error> {
        let _one = self.ink.lock().await;
        let Ok(dir) = std::fs::read_dir(self.dir.join("ink-waiting")) else { return Ok(()) };
        for f in dir.flatten().filter(|f| f.path().extension().is_some_and(|x| x == "json")) {
            let Ok(bytes) = std::fs::read(f.path()) else { continue };
            let Ok(w) = serde_json::from_slice::<Waiting>(&bytes) else { continue };
            match self.send_waiting(api, &w).await {
                Ok(_) => {}
                Err(e) if passing(&e) => return Err(e),
                Err(e @ Error::Api(ApiError::SignedOut | ApiError::Wiped | ApiError::UpdateRequired)) => return Err(e),
                Err(_) => {}
            }
        }
        Ok(())
    }

    /// Merges a waiting change into Hearth's file and writes it on the
    /// condition that the file is still the one read; then the change no
    /// longer waits. A drawing whose file is gone from Hearth is written
    /// anew from the device's strokes (never over a file put there
    /// meanwhile), so what was drawn is not lost with it.
    async fn send_waiting(&self, api: &Client, w: &Waiting) -> Result<Ink, Error> {
        for _ in 0..MERGE_TRIES {
            let (merged, req) = match self.fetch_ink(api, &w.path).await? {
                Some((file, etag)) => {
                    let cond = format!("\"{etag}\"");
                    (w.over(&file), api.files_upload_request(Some(&w.path), None, None, Some(true), Some(&cond)))
                }
                None => {
                    let merged = w.over(&Ink::empty(w.mine.w, w.mine.h));
                    (merged, api.files_upload_request(Some(&w.path), None, None, Some(false), None))
                }
            };
            let staged = self.stage(&ink::to_svg(&merged))?;
            let len = std::fs::metadata(&staged).map(|m| m.len()).unwrap_or(0);
            let a = api.send_file(&req, &staged, 0, len).await;
            let _ = std::fs::remove_file(&staged);
            match a?.refusal() {
                None => {
                    let _ = std::fs::remove_file(self.waiting_file(&w.path));
                    return Ok(merged);
                }
                // Written by another device (or made) since the read: read
                // and merge again.
                Some(ApiError::Api { status: 412 | 409, .. }) => continue,
                Some(e) => return Err(e.into()),
            }
        }
        // Changing under us every time: it waits for the next refresh.
        Err(Error::Api(ApiError::Offline))
    }
}
