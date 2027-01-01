//! Changes the person makes: sent at once when Hearth answers; applied
//! to the cache and queued when it does not, then sent in order.
//!
//! A change waits behind any change already queued, so a folder made
//! offline exists on Hearth before a file is moved into it. A change
//! Hearth refuses when the queue is sent stays in the queue, marked, until
//! the person drops it (nothing done offline vanishes unseen); the folders
//! it touched are listed again so the cache shows Hearth's truth.

use super::{Error, Files, entry, normal};
use hearth_core_api::{Client, Error as ApiError, types};
use hearth_core_store::{Entry, PendingOp, join, now_ms, parent_of};

impl Files {
    /// Makes a folder `name` in `dir`.
    pub async fn mkdir(&self, api: &Client, dir: &str, name: &str) -> Result<Entry, Error> {
        let path = join(&normal(dir), name);
        let op = PendingOp::Mkdir { path: path.clone() };
        match self.send_or_queue(api, &op).await? {
            Some(item) => {
                let e = entry(&item);
                self.store.put_entry(&e)?;
                Ok(e)
            }
            None => {
                // Not on Hearth yet: a placeholder id below zero, unique on
                // this device, replaced when Hearth makes it.
                let e = Entry {
                    id: -now_ms(),
                    parent: parent_of(&path),
                    name: name.into(),
                    path,
                    is_dir: true,
                    size: 0,
                    mtime_ms: now_ms(),
                    etag: String::new(),
                    mime: "httpd/unix-directory".into(),
                    favourite: false,
                    shared: String::new(),
                    has_preview: false,
                    perms: 31,
                };
                self.store.put_entry(&e)?;
                Ok(e)
            }
        }
    }

    /// Renames `path` to `name` in the same folder.
    pub async fn rename(&self, api: &Client, path: &str, name: &str) -> Result<(), Error> {
        let path = normal(path);
        let to = join(&parent_of(&path), name);
        self.move_to(api, &path, &to).await
    }

    /// Moves `from` to the path `to` (another folder, maybe another name).
    pub async fn move_to(&self, api: &Client, from: &str, to: &str) -> Result<(), Error> {
        let (from, to) = (normal(from), normal(to));
        let op = PendingOp::Move { from: from.clone(), to: to.clone() };
        let sent = self.send_or_queue(api, &op).await?;
        self.store.move_entry(&from, &to)?;
        if let Some(item) = sent {
            self.moved(&from, &to, &item)?;
        }
        Ok(())
    }

    /// Hearth moved `from` to `to`, now `item`: the uploads waiting to go
    /// there follow it.
    fn moved(&self, from: &str, to: &str, item: &types::FileItem) -> Result<(), Error> {
        let e = entry(item);
        let old = self.store.entry(to)?.map(|o| o.etag).unwrap_or_default();
        self.store.moved_on_hearth(from, to, &old, &e.etag)?;
        Ok(self.store.put_entry(&e)?)
    }

    /// Deletes `path` to Hearth's trash; its copies leave the device.
    pub async fn delete(&self, api: &Client, path: &str) -> Result<(), Error> {
        let path = normal(path);
        self.send_or_queue(api, &PendingOp::Delete { path: path.clone() }).await?;
        self.store.remove_entry(&path)?;
        self.forget_bytes(&path)
    }

    /// Marks or unmarks a favourite.
    pub async fn favourite(&self, api: &Client, path: &str, on: bool) -> Result<(), Error> {
        let path = normal(path);
        self.send_or_queue(api, &PendingOp::Favourite { path: path.clone(), on }).await?;
        self.store.set_favourite(&path, on)?;
        Ok(())
    }

    /// Sends the queued changes in order until one cannot be sent for
    /// want of Hearth. Answers the folders to list again (those touched by
    /// a change Hearth refused, and those a sent change touched).
    pub async fn send_pending(&self, api: &Client) -> Result<Vec<String>, Error> {
        let _one = self.sending.lock().await;
        let mut touched = Vec::new();
        while let Some(p) = self.store.next_pending()? {
            match send(api, &p.op).await {
                Ok(item) => {
                    match (&p.op, item) {
                        (PendingOp::Move { from, to }, Some(item)) => self.moved(from, to, &item)?,
                        (_, Some(item)) => self.store.put_entry(&entry(&item))?,
                        (_, None) => {}
                    }
                    self.store.remove_pending(p.n)?;
                }
                // Not now: it waits, and what was done after it too.
                Err(e) if e.passing() => break,
                Err(e @ (ApiError::SignedOut | ApiError::Wiped | ApiError::UpdateRequired)) => return Err(e.into()),
                // Deleting what is already gone is done.
                Err(ApiError::Api { status: 404, .. }) if matches!(p.op, PendingOp::Delete { .. }) => {
                    self.store.remove_pending(p.n)?;
                }
                // Nothing at the old place: what has the new one is this
                // move, made by an earlier try whose answer was lost.
                Err(e @ ApiError::Api { status: 404, .. }) if matches!(p.op, PendingOp::Move { .. }) => {
                    let PendingOp::Move { from, to } = &p.op else { unreachable!() };
                    match api.files_stat(Some(to)).await {
                        Ok(item) => {
                            self.moved(from, to, &item)?;
                            self.store.remove_pending(p.n)?;
                        }
                        Err(e) if e.passing() => break,
                        Err(_) => self.store.refuse_pending(p.n, &words_of(&e))?,
                    }
                }
                // Something has the folder's name on Hearth already: its
                // folder is the one wanted, or a file has the name and the
                // folder takes the next free one, without a word.
                Err(ApiError::Api { status: 409, .. }) if matches!(p.op, PendingOp::Mkdir { .. }) => {
                    let PendingOp::Mkdir { path } = &p.op else { unreachable!() };
                    match self.settle_taken_folder(api, path).await {
                        Ok(at) => {
                            self.store.remove_pending(p.n)?;
                            touched.push(parent_of(&at));
                        }
                        Err(Error::Api(e)) if e.passing() => break,
                        Err(Error::Api(e))
                            if !matches!(e, ApiError::SignedOut | ApiError::Wiped | ApiError::UpdateRequired) =>
                        {
                            self.store.refuse_pending(p.n, &words_of(&e))?
                        }
                        Err(e) => return Err(e),
                    }
                }
                Err(e) => self.store.refuse_pending(p.n, &words_of(&e))?,
            }
            touched.extend(folders_of(&p.op));
        }
        touched.sort();
        touched.dedup();
        Ok(touched)
    }

    /// A folder made offline at `path` found the name taken on Hearth.
    /// When a folder has it, that folder is the one the person made (made
    /// on another device or the web meanwhile): it takes the placeholder's
    /// place. When a file has it, the folder is made as "Name (2)" (or the
    /// next number free), as Hearth and every file manager name a second
    /// one, and what was put in it on this device while offline follows it
    /// (rows, queued changes, uploads). Hearth's 409 says nothing of what
    /// is there, so it is asked. Answers where the folder is.
    async fn settle_taken_folder(&self, api: &Client, path: &str) -> Result<String, Error> {
        let there = api.files_stat(Some(path)).await?;
        if there.is_dir {
            self.store.put_entry(&entry(&there))?;
            return Ok(path.to_string());
        }
        let (dir, name) = (parent_of(path), path.rsplit('/').next().unwrap_or(path).to_string());
        for n in 2..=MAX_NUMBERED {
            let at = join(&dir, &format!("{name} ({n})"));
            match api.files_mkdir(&types::MkdirBodyBody { path: at.clone(), e2ee: None }).await {
                Ok(item) => {
                    self.store.move_entry(path, &at)?;
                    self.store.rebase_waiting(path, &at)?;
                    self.store.put_entry(&entry(&item))?;
                    // The file that has the name shows again with Hearth's
                    // rows at the next listing (the placeholder held it).
                    return Ok(at);
                }
                Err(ApiError::Api { status: 409, .. }) => continue,
                Err(e) => return Err(e.into()),
            }
        }
        Err(Error::Api(ApiError::Api {
            status: 409,
            code: "exists".into(),
            message: format!("No free name for {name}"),
        }))
    }

    /// The queued changes (waiting and refused).
    pub fn pending(&self) -> Result<Vec<hearth_core_store::Pending>, Error> {
        Ok(self.store.pending()?)
    }

    /// Drops a queued change (the person read Hearth's refusal); the
    /// folders it touched should be listed again.
    pub fn drop_pending(&self, n: i64) -> Result<Vec<String>, Error> {
        let op = self.store.pending()?.into_iter().find(|p| p.n == n).map(|p| p.op);
        self.store.remove_pending(n)?;
        Ok(op.map(|o| folders_of(&o)).unwrap_or_default())
    }

    /// Sends `op` now if nothing is queued and Hearth answers; queues it
    /// when Hearth cannot be reached (or a change is queued already).
    /// Answers Hearth's item when it was sent and has one.
    async fn send_or_queue(&self, api: &Client, op: &PendingOp) -> Result<Option<types::FileItem>, Error> {
        if self.store.next_pending()?.is_none() {
            match send(api, op).await {
                Ok(item) => return Ok(item),
                Err(ApiError::Offline) => {}
                Err(e) => return Err(e.into()),
            }
        }
        self.store.push_pending(op)?;
        Ok(None)
    }
}

/// One change, sent.
async fn send(api: &Client, op: &PendingOp) -> Result<Option<types::FileItem>, ApiError> {
    match op {
        PendingOp::Mkdir { path } => {
            api.files_mkdir(&types::MkdirBodyBody { path: path.clone(), e2ee: None }).await.map(Some)
        }
        PendingOp::Move { from, to } => api
            .files_move(&types::TransferInputBody { from: from.clone(), to: to.clone(), overwrite: Some(false) })
            .await
            .map(Some),
        PendingOp::Delete { path } => api.files_delete(Some(path)).await.map(|_| None),
        PendingOp::Favourite { path, on } => {
            api.favourite(&types::FavouriteInputBody { path: path.clone(), on: *on }).await.map(|_| None)
        }
    }
}

/// The folders a change touches.
fn folders_of(op: &PendingOp) -> Vec<String> {
    match op {
        PendingOp::Mkdir { path } | PendingOp::Delete { path } | PendingOp::Favourite { path, .. } => {
            vec![parent_of(path)]
        }
        PendingOp::Move { from, to } => vec![parent_of(from), parent_of(to)],
    }
}

/// How far "Name (n)" is counted for a folder whose name is taken.
const MAX_NUMBERED: u32 = 100;

/// Hearth's words for a refused change, kept with it.
fn words_of(e: &ApiError) -> String {
    match e {
        ApiError::Api { message, .. } => message.clone(),
        other => other.to_string(),
    }
}
