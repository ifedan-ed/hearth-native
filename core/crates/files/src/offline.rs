//! Bytes on the device: opening a file, keeping files and folders
//! offline, catching up when Hearth answers again, and what a finished
//! transfer means for the cache.
//!
//! A copy lives at `<account>/copies/<id>/<name>`, under the file's own
//! name so the platform's viewers know its type. Kept copies (pinned, or
//! inside a pinned folder) stay; copies made by opening are removed
//! oldest first once they pass [`OPENED_ROOM`].

use super::{Error, Files, entry, normal};
use hearth_core_api::{Client, Error as ApiError};
use hearth_core_store::{Copy, Entry, TransferKind, now_ms};
use hearth_core_transfers::{Finished, Progress};
use std::path::PathBuf;
use std::time::Duration;

/// Room for copies made by opening files (not kept ones): 1 GiB.
pub const OPENED_ROOM: i64 = 1 << 30;

/// A file opened: where its bytes are on the device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opened {
    /// The file on the device.
    pub local: PathBuf,
    /// Hearth's etag of those bytes.
    pub etag: String,
    /// The copy is older than Hearth's file, which could not be fetched
    /// (offline): shown as it was.
    pub stale: bool,
}

impl Files {
    /// Where a file's copy goes on the device.
    fn copy_path(&self, e: &Entry) -> PathBuf {
        self.dir.join("copies").join(e.id.to_string()).join(&e.name)
    }

    /// The copy of a file, if one is on the device.
    pub fn copy(&self, path: &str) -> Result<Option<Copy>, Error> {
        Ok(self.store.copy(&normal(path))?)
    }

    /// The full path of a copy's bytes.
    pub fn copy_file(&self, c: &Copy) -> PathBuf {
        self.dir.join(&c.local)
    }

    /// Opens a file: its copy when current, else fetched now (the copy
    /// stays as an opened one). Offline, an older copy is opened as it is.
    pub async fn open(&self, api: &Client, path: &str, progress: &Progress) -> Result<Opened, Error> {
        let path = normal(path);
        let e = self.known_entry(&path)?.ok_or(Error::NotCached)?;
        if let Some(c) = self.store.copy(&path)? {
            let local = self.copy_file(&c);
            if c.etag == e.etag && local.exists() {
                self.store.use_copy(&path)?;
                return Ok(Opened { local, etag: c.etag, stale: false });
            }
        }
        let dest = self.copy_path(&e);
        let id = self.transfers.download(&path, &dest, e.size, &e.etag, "open")?;
        let report = self.transfers.run(api, Duration::from_secs(3600), Some(&[id]), progress).await?;
        for f in &report.finished {
            self.finished(f)?;
        }
        if let Some(c) = self.store.copy(&path)?
            && let local = self.copy_file(&c)
            && local.exists()
        {
            let stale = report.offline;
            return Ok(Opened { local, etag: c.etag, stale });
        }
        if report.offline {
            return Err(ApiError::Offline.into());
        }
        let t = self.store.transfer(id)?;
        Err(ApiError::Api {
            status: 0,
            code: "download".into(),
            message: t.map(|t| t.error).filter(|e| !e.is_empty()).unwrap_or_else(|| "Not downloaded".into()),
        }
        .into())
    }

    /// Keeps a file or folder offline (`on`) or lets it go. A folder's
    /// files are fetched by [`Files::catch_up`].
    pub fn keep(&self, path: &str, on: bool) -> Result<(), Error> {
        let path = normal(path);
        let e = self.known_entry(&path)?.ok_or(Error::NotCached)?;
        if on {
            self.store.pin(&path, e.is_dir)?;
            self.store.set_kept_below(&path, true)?;
            if !e.is_dir {
                self.fetch_if_stale(&e)?;
            }
        } else {
            self.store.unpin(&path)?;
            // Copies stay as opened ones, removed first when room is short;
            // unless still under another pin.
            for c in self.store.copies_below(&path)? {
                if self.store.pinned_by(&c.path)?.is_none() {
                    self.store.put_copy(&Copy { kept: false, ..c })?;
                }
            }
            self.evict()?;
        }
        Ok(())
    }

    /// The pin that keeps `path` offline (itself or a folder above).
    pub fn kept_by(&self, path: &str) -> Result<Option<String>, Error> {
        Ok(self.store.pinned_by(&normal(path))?)
    }

    /// Bytes on the device: (kept, opened).
    pub fn copies_size(&self) -> Result<(i64, i64), Error> {
        Ok(self.store.copies_size()?)
    }

    /// Brings the device up to date with Hearth: sends the changes made
    /// offline, lists kept folders again (304s when unchanged) and queues
    /// the files they need. Transfers are then run by the caller. Answers
    /// the folders whose rows changed.
    pub async fn catch_up(&self, api: &Client) -> Result<Vec<String>, Error> {
        let mut changed = Vec::new();
        for f in self.send_pending(api).await? {
            if self.refresh(api, &f).await? {
                changed.push(f);
            }
        }
        self.transfers.wake()?;
        for (pin, is_dir) in self.store.pins()? {
            if !is_dir {
                let parent = hearth_core_store::parent_of(&pin);
                if self.refresh(api, &parent).await? {
                    changed.push(parent);
                }
                match self.store.entry(&pin)? {
                    Some(e) => self.fetch_if_stale(&e)?,
                    // It left Hearth: the pin goes with it.
                    None => self.store.unpin(&pin)?,
                }
                continue;
            }
            // The folder and every folder below it, top down; a folder new
            // since last time is listed too.
            let mut todo = vec![pin.clone()];
            while let Some(dir) = todo.pop() {
                match self.refresh(api, &dir).await {
                    Ok(true) => changed.push(dir.clone()),
                    Ok(false) => {}
                    Err(Error::Api(ApiError::Api { status: 404, .. })) if dir == pin => {
                        self.store.unpin(&pin)?;
                        break;
                    }
                    Err(e) => return Err(e),
                }
                let n = self.store.count(&dir)?;
                for e in self.store.page(&dir, &hearth_core_store::Sort::NAME, 0, n)? {
                    if e.is_dir {
                        todo.push(e.path);
                    }
                }
            }
            for e in self.store.files_below(&pin)? {
                self.fetch_if_stale(&e)?;
            }
        }
        changed.sort();
        changed.dedup();
        Ok(changed)
    }

    /// A transfer finished: what it means for the cache. Answers the
    /// folder whose rows changed, if any.
    pub fn finished(&self, f: &Finished) -> Result<Option<String>, Error> {
        let t = &f.transfer;
        match t.kind {
            TransferKind::Upload => {
                let Some(item) = &f.item else { return Ok(None) };
                let e = entry(item);
                self.store.put_entry(&e)?;
                // An edit of a copy: the copy is Hearth's file now.
                if let Some(c) = self.store.copy(&e.path)?
                    && self.copy_file(&c) == std::path::Path::new(&t.local)
                {
                    self.store.put_copy(&Copy { etag: e.etag.clone(), size: e.size, id: e.id, ..c })?;
                }
                Ok(Some(e.parent))
            }
            TransferKind::Download if t.purpose == "save" => Ok(None),
            TransferKind::Download => {
                let local = PathBuf::from(&t.local);
                let rel = local.strip_prefix(&self.dir).map(|p| p.display().to_string()).unwrap_or(t.local.clone());
                let id = self.known_entry(&t.remote)?.map(|e| e.id).unwrap_or(0);
                // Another copy of the file under an older name or id goes.
                if let Some(old) = self.store.copy(&t.remote)?
                    && old.local != rel
                {
                    let _ = std::fs::remove_file(self.dir.join(&old.local));
                }
                let kept = t.purpose == "keep" || self.store.pinned_by(&t.remote)?.is_some();
                self.store.put_copy(&Copy {
                    path: t.remote.clone(),
                    id,
                    local: rel,
                    etag: t.etag.clone(),
                    size: t.size,
                    kept,
                    used_at_ms: now_ms(),
                })?;
                self.evict()?;
                Ok(None)
            }
        }
    }

    /// Saves an edit of a file made on the device (the system's file
    /// browser wrote it): the new bytes become the copy and go to Hearth
    /// replacing only the version the edit started from.
    pub fn save_edit(&self, path: &str, new_bytes: &std::path::Path) -> Result<i64, Error> {
        let path = normal(path);
        let e = self.store.entry(&path)?.ok_or(Error::NotCached)?;
        let base = self.store.copy(&path)?.map(|c| c.etag).unwrap_or(e.etag.clone());
        let dest = self.copy_path(&e);
        if let Some(p) = dest.parent() {
            std::fs::create_dir_all(p).map_err(|x| hearth_core_transfers::Error::Local(x.to_string()))?;
        }
        if new_bytes != dest {
            std::fs::copy(new_bytes, &dest).map_err(|x| hearth_core_transfers::Error::Local(x.to_string()))?;
        }
        let size = std::fs::metadata(&dest).map(|m| m.len() as i64).unwrap_or(0);
        let rel = dest.strip_prefix(&self.dir).map(|p| p.display().to_string()).unwrap_or_default();
        let kept = self.store.pinned_by(&path)?.is_some();
        // The copy keeps the base etag until Hearth takes the edit.
        self.store.put_copy(&Copy {
            path: path.clone(),
            id: e.id,
            local: rel,
            etag: base.clone(),
            size,
            kept,
            used_at_ms: now_ms(),
        })?;
        Ok(self.transfers.upload(&dest, false, &path, &base, false)?)
    }

    /// Queues a download keeping `e` offline when its copy is missing or
    /// out of date.
    fn fetch_if_stale(&self, e: &Entry) -> Result<(), Error> {
        if let Some(c) = self.store.copy(&e.path)?
            && c.etag == e.etag
            && self.copy_file(&c).exists()
        {
            if !c.kept {
                self.store.put_copy(&Copy { kept: true, ..c })?;
            }
            return Ok(());
        }
        self.transfers.download(&e.path, &self.copy_path(e), e.size, &e.etag, "keep")?;
        Ok(())
    }

    /// Kept copies in `dir` whose file changed on Hearth are fetched
    /// again; files new in a kept folder are fetched.
    pub(crate) fn keep_current(&self, dir: &str, children: &[Entry]) -> Result<(), Error> {
        let pinned_dir = self.store.pinned_by(dir)?.is_some();
        for e in children.iter().filter(|e| !e.is_dir) {
            let copy = self.store.copy(&e.path)?;
            let wanted = pinned_dir || copy.as_ref().is_some_and(|c| c.kept);
            if wanted && copy.is_none_or(|c| c.etag != e.etag) {
                self.transfers.download(&e.path, &self.copy_path(e), e.size, &e.etag, "keep")?;
            }
        }
        Ok(())
    }

    /// Removes the bytes and pins at or below a path that left Hearth.
    pub(crate) fn forget_bytes(&self, path: &str) -> Result<(), Error> {
        for c in self.store.copies_below(path)? {
            let _ = std::fs::remove_file(self.copy_file(&c));
            self.store.remove_copy(&c.path)?;
        }
        self.store.unpin(path)?;
        Ok(())
    }

    /// Removes opened copies, oldest use first, beyond their room.
    fn evict(&self) -> Result<(), Error> {
        for c in self.store.evictable(OPENED_ROOM)? {
            let _ = std::fs::remove_file(self.copy_file(&c));
            self.store.remove_copy(&c.path)?;
        }
        Ok(())
    }
}
