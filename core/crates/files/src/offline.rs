//! Bytes on the device: opening a file, keeping files and folders
//! offline, catching up when Hearth answers again, and what a finished
//! transfer means for the cache.
//!
//! A copy lives at `<account>/copies/<id>/<name>`, under the file's own
//! name so the platform's viewers know its type. The name comes from
//! whatever answered at the address typed in, so it is never joined into
//! a path as sent: [`local_name`] makes it one plain file name first, and
//! a name like `../../account.sqlite` stays inside the copy's folder.
//! Kept copies (pinned, or
//! inside a pinned folder) stay; copies made by opening are removed
//! oldest first once they pass [`OPENED_ROOM`].
//!
//! An edit made on the device ([`Files::save_edit`]) waits for Hearth in
//! a file of its own, `<account>/edits/<n>/<name>`, which only its upload
//! reads and nothing else writes, replaces or removes: whatever happens
//! to the file's copy meanwhile (Hearth's newer version fetched over it,
//! the file renamed or deleted on Hearth, room made, every download
//! removed), the edit is still there to send, or to settle as a conflict.

use super::{Error, Files, entry, normal};
use hearth_core_api::{Client, Error as ApiError};
use hearth_core_store::{Copy, Entry, Transfer, TransferKind, TransferState, now_ms};
use hearth_core_transfers::{Finished, GONE, Progress, Resolution};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The version an edit of an older version is sent on
/// ([`Files::save_older_edit`]): no file on Hearth has it, so the write
/// is always refused as changed.
const OLDER_VERSION: &str = "an-older-version";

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

/// A file's name as one plain file name on the device: `/`, `\` and
/// control characters (NUL among them) become `_`, and so does a name
/// that is empty, `.` or `..`. Joined to a folder, the result is always
/// a file directly inside that folder, whatever Hearth (or something
/// posing as it) called the file. The extension is kept, so viewers
/// still know the type.
pub(crate) fn local_name(name: &str) -> String {
    let plain: String = name.chars().map(|c| if matches!(c, '/' | '\\') || c.is_control() { '_' } else { c }).collect();
    match plain.as_str() {
        "" | "." | ".." => "_".into(),
        _ => plain,
    }
}

impl Files {
    /// Where a file's copy goes on the device.
    fn copy_path(&self, e: &Entry) -> PathBuf {
        self.dir.join("copies").join(e.id.to_string()).join(local_name(&e.name))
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
        if let Some(t) = &t
            && t.state == TransferState::Failed
            && t.error == GONE
        {
            let mut listed = HashSet::new();
            self.settle(api, t, &mut listed).await?;
            return Err(ApiError::Api { status: 404, code: "gone".into(), message: GONE.into() }.into());
        }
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
                self.fetch_if_stale(&e, true)?;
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
                    Some(e) => self.fetch_if_stale(&e, false)?,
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
                self.fetch_if_stale(&e, false)?;
            }
        }
        // Downloads that failed, settled against Hearth's listing: one
        // stuck from before this was done heals here.
        changed.extend(self.settle_gone(api, true).await?);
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
                if self.is_edit(t) {
                    self.edit_sent(t, &e)?;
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
    /// browser wrote it, or the PDF editor): the new bytes go to Hearth
    /// replacing only the version the edit started from.
    ///
    /// The bytes are first put in a file of the edit's own (see the
    /// module), which is what the upload sends: a second save, or
    /// anything done to the copy, never changes what an upload already
    /// queued reads. The copy takes the new bytes too, under the etag it
    /// had, so the file opens as edited while the upload waits.
    pub fn save_edit(&self, path: &str, new_bytes: &Path) -> Result<i64, Error> {
        self.save_edit_on(path, new_bytes, true)
    }

    /// Saves an edit that was made from an older version than the one
    /// this device now holds (the system's file browser says which
    /// version its edit started from): it must not replace the newer
    /// version nobody looking at the edit has seen. The edit is kept in
    /// its own file and sent on a version no file on Hearth has, so
    /// Hearth refuses it and it waits as a conflict for the person to
    /// settle (keep both, replace, discard). The copy stays Hearth's.
    pub fn save_older_edit(&self, path: &str, new_bytes: &Path) -> Result<i64, Error> {
        self.save_edit_on(path, new_bytes, false)
    }

    /// [`Files::save_edit`] (`current`), or [`Files::save_older_edit`].
    fn save_edit_on(&self, path: &str, new_bytes: &Path, current: bool) -> Result<i64, Error> {
        let local = |x: std::io::Error| hearth_core_transfers::Error::Local(x.to_string());
        let path = normal(path);
        let e = self.store.entry(&path)?.ok_or(Error::NotCached)?;
        let held = self.new_edit_file(&e)?;
        std::fs::copy(new_bytes, &held).map_err(local)?;
        if !current {
            return match self.transfers.upload(&held, false, &path, OLDER_VERSION, false) {
                Ok(id) => Ok(id),
                Err(x) => {
                    remove_edit_file(&held);
                    Err(x.into())
                }
            };
        }
        let base = self.store.copy(&path)?.map(|c| c.etag).unwrap_or(e.etag.clone());
        let dest = self.copy_path(&e);
        if let Some(p) = dest.parent() {
            std::fs::create_dir_all(p).map_err(local)?;
        }
        if new_bytes != dest {
            std::fs::copy(&held, &dest).map_err(local)?;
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
        // Not handed over (`owned`): this crate takes the file away itself,
        // when the edit is sent ([`Files::edit_sent`]) or dropped.
        match self.transfers.upload(&held, false, &path, &base, false) {
            Ok(id) => Ok(id),
            Err(x) => {
                remove_edit_file(&held);
                Err(x.into())
            }
        }
    }

    /// The folder the edits wait in.
    fn edits_dir(&self) -> PathBuf {
        self.dir.join("edits")
    }

    /// Whether a transfer is the upload of an edit ([`Files::save_edit`]).
    fn is_edit(&self, t: &Transfer) -> bool {
        t.kind == TransferKind::Upload && Path::new(&t.local).starts_with(self.edits_dir())
    }

    /// A new place for an edit of `e`: a folder of its own (made here, so
    /// two processes saving at once never share one), the file under its
    /// own name.
    fn new_edit_file(&self, e: &Entry) -> Result<PathBuf, Error> {
        let local = |x: std::io::Error| hearth_core_transfers::Error::Local(x.to_string());
        let edits = self.edits_dir();
        std::fs::create_dir_all(&edits).map_err(local)?;
        let now = now_ms();
        let mut n = 0u32;
        loop {
            let dir = edits.join(format!("{now}-{n}"));
            match std::fs::create_dir(&dir) {
                Ok(()) => return Ok(dir.join(local_name(&e.name))),
                Err(x) if x.kind() == std::io::ErrorKind::AlreadyExists => n += 1,
                Err(x) => return Err(local(x).into()),
            }
        }
    }

    /// Hearth took the edit `t` and holds it as `e`.
    ///
    /// The edits of one file made from the same version are a chain, in
    /// the order they were saved, each holding the ones before it: those
    /// saved before this one and still waiting are dropped (Hearth has
    /// newer bytes), those saved after it now replace this one's version
    /// (and one that met this one's upload as a change on Hearth goes
    /// again). With none after it, the edit's file becomes the copy, so
    /// the copy holds exactly what Hearth holds under that etag,
    /// whatever was done to it while the edit waited.
    fn edit_sent(&self, t: &Transfer, e: &Entry) -> Result<(), Error> {
        let mut later = false;
        for mut o in self.store.pending_uploads(&t.remote)? {
            if !self.is_edit(&o) {
                continue;
            }
            later |= o.id > t.id;
            if t.base_etag.is_empty() || o.base_etag != t.base_etag {
                continue;
            }
            if o.id < t.id {
                self.transfers.cancel(o.id)?;
                remove_edit_file(Path::new(&o.local));
            } else {
                o.base_etag = e.etag.clone();
                if o.state == TransferState::Conflict && o.error == "changed" {
                    o.state = TransferState::Queued;
                    o.error.clear();
                    o.not_before_ms = 0;
                }
                self.store.save_transfer(&o)?;
            }
        }
        let held = Path::new(&t.local);
        if let Some(c) = self.store.copy(&e.path)?
            && !later
        {
            let dest = self.copy_path(e);
            let io = |x: std::io::Error| hearth_core_transfers::Error::Local(format!("{}: {x}", dest.display()));
            if let Some(p) = dest.parent() {
                std::fs::create_dir_all(p).map_err(io)?;
            }
            std::fs::rename(held, &dest).map_err(io)?;
            let old = self.copy_file(&c);
            if old != dest {
                let _ = std::fs::remove_file(old);
            }
            let rel = dest.strip_prefix(&self.dir).map(|p| p.display().to_string()).unwrap_or_default();
            self.store.put_copy(&Copy { etag: e.etag.clone(), size: e.size, id: e.id, local: rel, ..c })?;
        }
        remove_edit_file(held);
        Ok(())
    }

    /// Stops a transfer for good. An edit's own file goes with it, and
    /// the copy that may still show the edit (Hearth never got it).
    pub fn cancel(&self, id: i64) -> Result<(), Error> {
        let before = self.store.transfer(id)?;
        self.transfers.cancel(id)?;
        match before {
            Some(t) if t.state != TransferState::Done => self.edit_dropped(&t),
            _ => Ok(()),
        }
    }

    /// Settles a conflict; a discarded edit is dropped as [`Files::cancel`]
    /// drops it.
    pub fn resolve(&self, id: i64, how: Resolution) -> Result<(), Error> {
        let before = self.store.transfer(id)?;
        self.transfers.resolve(id, how)?;
        match before {
            Some(t) if how == Resolution::Discard && t.state == TransferState::Conflict => self.edit_dropped(&t),
            _ => Ok(()),
        }
    }

    /// The edit `t` was given up: its file goes. The copy still under the
    /// etag the edit started from may hold the edit's bytes, which Hearth
    /// never got: it goes too (fetched again when wanted), unless another
    /// edit of the file still waits.
    fn edit_dropped(&self, t: &Transfer) -> Result<(), Error> {
        if !self.is_edit(t) {
            return Ok(());
        }
        remove_edit_file(Path::new(&t.local));
        let waiting = self.store.pending_uploads(&t.remote)?.iter().any(|o| self.is_edit(o));
        if !waiting
            && let Some(c) = self.store.copy(&t.remote)?
            && c.etag == t.base_etag
        {
            let _ = std::fs::remove_file(self.copy_file(&c));
            self.store.remove_copy(&c.path)?;
        }
        Ok(())
    }

    /// Downloads made to open or keep a file that Hearth answered 404
    /// ([`GONE`]), or with `all` every such download that failed (one
    /// stuck from before), settled: the file's folder is listed again
    /// (the one above when the folder went too). When Hearth's listing no
    /// longer has the file, its row, pin and copy go with the listing; a
    /// file kept on its own that Hearth still has under the same id
    /// elsewhere (moved) is kept there instead; and the download is let
    /// go, so it is not shown or tried again. A file still listed stays
    /// as it was (the download can be tried again), and so does
    /// everything when Hearth cannot be reached: nothing on the device
    /// goes on a mere network error. Answers the folders that changed.
    pub async fn settle_gone(&self, api: &Client, all: bool) -> Result<Vec<String>, Error> {
        let mut listed = HashSet::new();
        let mut changed = Vec::new();
        for t in self.store.transfers(0)? {
            let failed = t.kind == TransferKind::Download && t.state == TransferState::Failed && t.purpose != "save";
            if !failed || !(all || t.error == GONE) {
                continue;
            }
            match self.settle(api, &t, &mut listed).await {
                Ok(dirs) => changed.extend(dirs),
                Err(Error::Api(ApiError::Offline)) => break,
                // Signed out: the caller hears it.
                Err(e @ Error::Api(ApiError::Api { status: 401, .. })) => return Err(e),
                // Hearth could not say this time: tried again next time.
                Err(_) => continue,
            }
        }
        Ok(changed)
    }

    /// [`Files::settle_gone`] for one download; `listed`: folders listed
    /// already this time.
    async fn settle(&self, api: &Client, t: &Transfer, listed: &mut HashSet<String>) -> Result<Vec<String>, Error> {
        let mut changed = Vec::new();
        let mut dir = hearth_core_store::parent_of(&t.remote);
        while listed.insert(dir.clone()) {
            match self.refresh(api, &dir).await {
                Ok(true) => changed.push(dir.clone()),
                Ok(false) => {}
                // The folder went too: the one above says so.
                Err(Error::Api(ApiError::Api { status: 404, .. })) if dir != "/" => {
                    dir = hearth_core_store::parent_of(&dir);
                    continue;
                }
                Err(e) => return Err(e),
            }
            break;
        }
        if self.store.entry(&t.remote)?.is_some() {
            return Ok(changed);
        }
        // Gone from there: nothing kept under the old path (the listing
        // followed a kept file that moved), and the download let go.
        self.forget_bytes(&t.remote)?;
        self.transfers.cancel(t.id)?;
        Ok(changed)
    }

    /// A file kept offline on its own left its folder on Hearth: when
    /// Hearth still has it under the same id (moved or renamed), it is
    /// kept at its new path. Deleted, or Hearth cannot say: nothing.
    pub(crate) async fn follow_moved(&self, api: &Client, id: i64) -> Result<(), Error> {
        let Ok(item) = api.files_by_id(id).await else { return Ok(()) };
        let now = entry(&item);
        if now.is_dir || self.store.pinned_by(&now.path)?.is_some() {
            return Ok(());
        }
        self.store.put_entry(&now)?;
        self.keep(&now.path, true)
    }

    /// Queues a download keeping `e` offline when its copy is missing or
    /// out of date. Unless the person `asked` for it now, one they
    /// removed for this version is not queued again.
    fn fetch_if_stale(&self, e: &Entry, asked: bool) -> Result<(), Error> {
        if let Some(c) = self.store.copy(&e.path)?
            && c.etag == e.etag
            && self.copy_file(&c).exists()
        {
            if !c.kept {
                self.store.put_copy(&Copy { kept: true, ..c })?;
            }
            return Ok(());
        }
        if !asked && self.store.keep_given_up(&e.path, &e.etag)? {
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
            if wanted && copy.is_none_or(|c| c.etag != e.etag) && !self.store.keep_given_up(&e.path, &e.etag)? {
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

/// Removes an edit's file and the folder made for it (nothing if it has
/// gone already: sent and made the copy, or removed before).
fn remove_edit_file(held: &Path) {
    let _ = std::fs::remove_file(held);
    if let Some(dir) = held.parent() {
        let _ = std::fs::remove_dir(dir);
    }
}
