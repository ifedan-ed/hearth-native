//! hearth-core-transfers: uploads and downloads that go on when the app
//! is closed.
//!
//! A transfer is a row of the store (hearth-core-store's transfers) and a
//! small state machine of steps: a download is one request (resumed with
//! a Range when the core sends it); an upload of up to [`CHUNK`] bytes is
//! one PUT, a larger one is Hearth's chunked upload (start, the chunks,
//! finish). Each step's result is committed before the next step, so the
//! app can be stopped between any two and goes on from there (plan 2.2,
//! the step API).
//!
//! Two senders, one machine:
//!   - [`Transfers::run`]: the core sends the steps itself, for a time
//!     budget. Android's WorkManager job, an app in the foreground and the
//!     iOS File Provider extension use it.
//!   - [`Transfers::next_steps`] and [`Transfers::step_done`]: the steps
//!     handed to the platform as complete requests with a file to send or
//!     a file to write (a background URLSession on Apple, which keeps
//!     going while the app is suspended or closed and wakes it with the
//!     answers).
//!
//! Downloads that keep files offline wait while the network is metered
//! when the person keeps files on Wi-Fi only ([`WIFI_ONLY`]): the platform
//! says whether the network is metered ([`Transfers::set_metered`]); both
//! senders then pass them over until it is not. Uploads and opens go on.
//!
//! Every step goes to Hearth with the condition the person's view had
//! (If-Match for a replace, overwrite off for a new name), so a file that
//! changed on Hearth meanwhile is never overwritten: the transfer stops
//! in [`TransferState::Conflict`] and the person picks keep both, replace
//! or discard ([`Resolution`]).

use hearth_core_api::{Client, Error as ApiError, RawAnswer, RawRequest, types};
use hearth_core_store::{NewTransfer, Step, Store, Transfer, TransferKind, TransferState, now_ms};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod names;
pub use names::conflict_name;

#[cfg(test)]
mod tests;

/// The size of an upload's chunk, as the web app's (10 MiB): files up to
/// this size go in one PUT.
pub const CHUNK: i64 = 10 * 1024 * 1024;

/// Transfers sent at the same time by [`Transfers::run`].
const PARALLEL: usize = 3;

/// How long a sender holds a transfer it is sending; renewed each step.
const LEASE_MS: i64 = 120_000;

/// How long a step handed to the platform holds its transfer: a
/// background session may wait hours for a network.
const PLATFORM_LEASE_MS: i64 = 7 * 24 * 3_600_000;

/// What can go wrong outside a transfer's own state.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The store failed.
    #[error(transparent)]
    Store(#[from] hearth_core_store::Error),
    /// Hearth ended the session.
    #[error("signed out")]
    SignedOut,
    /// Hearth wiped this device.
    #[error("this device was wiped")]
    Wiped,
    /// A file on the device.
    #[error("on this device: {0}")]
    Local(String),
    /// No such transfer.
    #[error("no such transfer")]
    NotFound,
}

/// How the person settles a conflict.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    /// Upload beside Hearth's file under a conflict copy's name.
    KeepBoth,
    /// Upload over Hearth's file, whatever it holds now.
    Replace,
    /// Drop the upload (and the device's file, when it was handed over).
    Discard,
}

/// A transfer that finished, with what Hearth answered for an upload.
#[derive(Debug, Clone)]
pub struct Finished {
    /// The transfer as it ended.
    pub transfer: Transfer,
    /// Upload: the file as Hearth now has it.
    pub item: Option<types::FileItem>,
}

/// One step for the platform to send: the request, and the file it
/// sends as the body or writes the answer's body to.
#[derive(Debug, Clone)]
pub struct PlatformStep {
    /// The step's id: given back with its answer to [`Transfers::step_done`].
    pub step: String,
    /// The transfer it belongs to.
    pub transfer: i64,
    /// The request, complete.
    pub request: RawRequest,
    /// Send this file as the body (an upload, a chunk, a JSON body).
    pub body_file: Option<PathBuf>,
    /// Write a 2xx answer's body here (a download); other answers' bodies
    /// are read and handed back in the RawAnswer.
    pub save_to: Option<PathBuf>,
}

/// What a run did.
#[derive(Debug, Default)]
pub struct RunReport {
    /// Transfers that finished.
    pub finished: Vec<Finished>,
    /// Transfers whose state changed otherwise (failed, conflict, waiting
    /// to retry): the app redraws the list.
    pub changed: Vec<i64>,
    /// Hearth could not be reached: stopped, to try when it can.
    pub offline: bool,
    /// The budget ran out with work left.
    pub more: bool,
}

/// What one step led to, for the machine.
enum Next {
    /// The step committed; the transfer goes on.
    Continue,
    /// It finished.
    Finished(Box<Finished>),
    /// It stopped: failed, conflict or retry later.
    Stopped,
    /// Hearth could not be reached.
    Offline,
}

/// A progress callback: (transfer, bytes done, bytes in all).
pub type Progress = dyn Fn(i64, i64, i64) + Send + Sync;

/// The transfers of one account.
pub struct Transfers {
    store: Arc<Store>,
    /// The account's folder: the staging area for handed-over files and
    /// the platform's step files live below it.
    dir: PathBuf,
    /// The device's name, for conflict copies' names.
    device: String,
    /// Transfers this process is sending now.
    busy: Mutex<HashSet<i64>>,
    /// The platform said the network is metered (mobile data, a hotspot).
    metered: std::sync::atomic::AtomicBool,
}

/// The setting (the store's settings row) that holds downloads keeping
/// files offline back from metered networks: `on` or `off`.
pub const WIFI_ONLY: &str = "offline-wifi-only";

impl Transfers {
    /// The transfers of the account whose folder is `dir`.
    pub fn new(store: Arc<Store>, dir: PathBuf, device: String) -> Self {
        Transfers { store, dir, device, busy: Mutex::new(HashSet::new()), metered: Default::default() }
    }

    /// The platform's word on the network: metered or not. Kept for the
    /// process; a new process starts unmetered until told.
    pub fn set_metered(&self, metered: bool) {
        self.metered.store(metered, std::sync::atomic::Ordering::Relaxed);
    }

    /// Whether downloads keeping files offline wait now: the network is
    /// metered and the person keeps files on Wi-Fi only.
    pub fn holding_keeps(&self) -> Result<bool, Error> {
        if !self.metered.load(std::sync::atomic::Ordering::Relaxed) {
            return Ok(false);
        }
        Ok(self.store.setting(WIFI_ONLY)?.as_deref() == Some("on"))
    }

    /// The folder where an app puts a file it hands over to an upload
    /// (`owned`): on the same volume as the core's own files.
    pub fn staging(&self) -> Result<PathBuf, Error> {
        let d = self.dir.join("staging");
        std::fs::create_dir_all(&d).map_err(|e| Error::Local(format!("{}: {e}", d.display())))?;
        Ok(d)
    }

    /// Queues an upload of `local` to `dest` (a path in the person's
    /// tree). `base_etag`: replacing the file of that etag (a kept copy
    /// edited on the device); empty for a new file, which never replaces
    /// one of the same name unless `overwrite`. `owned`: the file was
    /// handed over (in [`Transfers::staging`]) and is removed when done.
    pub fn upload(
        &self,
        local: &Path,
        owned: bool,
        dest: &str,
        base_etag: &str,
        overwrite: bool,
    ) -> Result<i64, Error> {
        let size = std::fs::metadata(local).map_err(|e| Error::Local(format!("{}: {e}", local.display())))?.len();
        Ok(self.store.add_transfer(&NewTransfer {
            kind: TransferKind::Upload,
            remote: dest.into(),
            local: local.display().to_string(),
            owned,
            size: size as i64,
            base_etag: base_etag.into(),
            overwrite,
            purpose: String::new(),
            etag: String::new(),
        })?)
    }

    /// Queues a download of `remote` into `dest` (`purpose`: `open`,
    /// `keep` or `save`, for what happens when it is done). A download of
    /// the same file already waiting is reused.
    pub fn download(&self, remote: &str, dest: &Path, size: i64, etag: &str, purpose: &str) -> Result<i64, Error> {
        if let Some(t) = self.store.queued_download(remote)? {
            return Ok(t.id);
        }
        Ok(self.store.add_transfer(&NewTransfer {
            kind: TransferKind::Download,
            remote: remote.into(),
            local: dest.display().to_string(),
            owned: false,
            size,
            base_etag: String::new(),
            overwrite: false,
            purpose: purpose.into(),
            etag: etag.into(),
        })?)
    }

    /// Sends due transfers for about `budget` (a step under way is
    /// finished, never cut), up to three at a time. `only`: just these.
    pub async fn run(
        &self,
        api: &Client,
        budget: Duration,
        only: Option<&[i64]>,
        progress: &Progress,
    ) -> Result<RunReport, Error> {
        let start = Instant::now();
        let mut report = RunReport::default();
        let mut rounds = 0;
        loop {
            let due: Vec<Transfer> = self
                .store
                .due_transfers(64, self.holding_keeps()?)?
                .into_iter()
                .filter(|t| only.is_none_or(|o| o.contains(&t.id)))
                .take(PARALLEL)
                .collect();
            if due.is_empty() {
                return Ok(report);
            }
            // At least one step each run, however small the budget.
            if rounds > 0 && start.elapsed() >= budget {
                report.more = true;
                return Ok(report);
            }
            rounds += 1;
            let mut claimed = Vec::new();
            for t in due {
                if self.claim(t.id, LEASE_MS)? {
                    claimed.push(t);
                }
            }
            if claimed.is_empty() {
                // Another process holds them all.
                return Ok(report);
            }
            let runs = claimed.into_iter().map(|t| self.drive(api, t, start, budget, progress));
            let results = futures_join(runs).await;
            for (id, r) in results {
                self.unclaim(id)?;
                match r? {
                    Next::Finished(f) => report.finished.push(*f),
                    Next::Offline => report.offline = true,
                    Next::Stopped | Next::Continue => report.changed.push(id),
                }
            }
            if report.offline {
                return Ok(report);
            }
        }
    }

    /// Sends one transfer's steps until it ends, Hearth is gone or the
    /// budget is out.
    async fn drive(
        &self,
        api: &Client,
        mut t: Transfer,
        start: Instant,
        budget: Duration,
        progress: &Progress,
    ) -> (i64, Result<Next, Error>) {
        let id = t.id;
        loop {
            let r = self.step(api, &mut t, progress).await;
            match r {
                Ok(Next::Continue) if start.elapsed() < budget => {
                    if let Err(e) = self.store.renew_transfer(id, LEASE_MS) {
                        return (id, Err(e.into()));
                    }
                }
                other => return (id, other),
            }
        }
    }

    /// One step of the core's own sending, committed.
    async fn step(&self, api: &Client, t: &mut Transfer, progress: &Progress) -> Result<Next, Error> {
        let part = Part::of(t);
        let answer = match part {
            Part::Get => {
                let dest = PathBuf::from(&t.local);
                let partial = part_file(&dest);
                let have = std::fs::metadata(&partial).map(|m| m.len() as i64).unwrap_or(0);
                let range = (have > 0 && have < t.size).then(|| format!("bytes={have}-"));
                if range.is_none() {
                    let _ = std::fs::remove_file(&partial);
                }
                if let Some(p) = dest.parent() {
                    std::fs::create_dir_all(p).map_err(|e| Error::Local(format!("{}: {e}", p.display())))?;
                }
                let req = api.files_download_request(Some(&t.remote), None, None, range.as_deref());
                let (id, size) = (t.id, t.size);
                let base = if range.is_some() { have } else { 0 };
                api.fetch_to_with(&req, &partial, &|n| progress(id, base + n as i64, size)).await
            }
            Part::Put => {
                let req = self.put_request(api, t);
                api.send_file(&req, Path::new(&t.local), 0, t.size as u64).await
            }
            Part::Start => {
                let up_id = format!("hn-{}-{:016x}", t.id, rand::random::<u64>());
                let body = types::UploadStartBody { id: up_id, path: t.remote.clone(), size: t.size };
                api.uploads_start(&body).await.map(|u| RawAnswer {
                    status: 201,
                    body: serde_json::to_vec(&u).unwrap_or_default(),
                    ..Default::default()
                })
            }
            Part::Chunk(n) => {
                let req = api.uploads_chunk_request(&t.upload_id, n);
                let (off, len) = chunk_range(t.size, n);
                api.send_file(&req, Path::new(&t.local), off as u64, len as u64).await
            }
            Part::Finish => {
                let body = self.finish_body(t);
                let cond = quoted(&t.base_etag);
                api.uploads_finish(&t.upload_id, cond.as_deref(), &body).await.map(|item| RawAnswer {
                    status: 200,
                    body: serde_json::to_vec(&item).unwrap_or_default(),
                    ..Default::default()
                })
            }
        };
        let answer = match answer {
            Ok(a) => a,
            Err(e) => RawAnswer::from_error(&e),
        };
        let next = self.apply(t, part, &answer)?;
        if matches!(next, Next::Continue | Next::Finished(_)) {
            progress(t.id, t.done_bytes, t.size);
        }
        Ok(next)
    }

    /// Steps for the platform to send, for transfers no sender holds:
    /// at most `max`. Their files are written before this answers.
    pub fn next_steps(&self, api: &Client, max: usize) -> Result<Vec<PlatformStep>, Error> {
        let mut out = Vec::new();
        for t in self.store.due_transfers(max as u64, self.holding_keeps()?)? {
            if !self.claim(t.id, PLATFORM_LEASE_MS)? {
                continue;
            }
            match self.platform_step(api, &t) {
                Ok(s) => out.push(s),
                Err(e) => {
                    self.unclaim(t.id)?;
                    return Err(e);
                }
            }
            // The platform holds it now, not this process.
            self.busy.lock().unwrap_or_else(|e| e.into_inner()).remove(&t.id);
        }
        Ok(out)
    }

    fn platform_step(&self, api: &Client, t: &Transfer) -> Result<PlatformStep, Error> {
        let step = format!("s{}-{:012x}", t.id, rand::random::<u64>() & 0xffff_ffff_ffff);
        let files = self.dir.join("steps");
        std::fs::create_dir_all(&files).map_err(|e| Error::Local(e.to_string()))?;
        let part = Part::of(t);
        let write_json = |v: serde_json::Value| -> Result<PathBuf, Error> {
            let f = files.join(format!("{step}.json"));
            std::fs::write(&f, v.to_string()).map_err(|e| Error::Local(e.to_string()))?;
            Ok(f)
        };
        let (request, body_file, save_to, file) = match part {
            Part::Get => {
                let dest = PathBuf::from(&t.local);
                if let Some(p) = dest.parent() {
                    std::fs::create_dir_all(p).map_err(|e| Error::Local(e.to_string()))?;
                }
                let f = part_file(&dest);
                (api.files_download_request(Some(&t.remote), None, None, None), None, Some(f.clone()), f)
            }
            Part::Put => (self.put_request(api, t), Some(PathBuf::from(&t.local)), None, PathBuf::new()),
            Part::Start => {
                let up_id = format!("hn-{}-{:016x}", t.id, rand::random::<u64>());
                let body = types::UploadStartBody { id: up_id, path: t.remote.clone(), size: t.size };
                let f = write_json(serde_json::to_value(&body).map_err(|e| Error::Local(e.to_string()))?)?;
                (with_json(api.uploads_start_request()), Some(f.clone()), None, f)
            }
            Part::Chunk(n) => {
                let (off, len) = chunk_range(t.size, n);
                let f = files.join(format!("{step}.part"));
                copy_range(Path::new(&t.local), &f, off as u64, len as u64)?;
                (api.uploads_chunk_request(&t.upload_id, n), Some(f.clone()), None, f)
            }
            Part::Finish => {
                let body = self.finish_body(t);
                let f = write_json(serde_json::to_value(&body).map_err(|e| Error::Local(e.to_string()))?)?;
                let cond = quoted(&t.base_etag);
                (with_json(api.uploads_finish_request(&t.upload_id, cond.as_deref())), Some(f.clone()), None, f)
            }
        };
        self.store.add_step(&Step {
            step: step.clone(),
            transfer: t.id,
            part: part.name().into(),
            chunk: if let Part::Chunk(n) = part { n } else { 0 },
            file: file.display().to_string(),
        })?;
        Ok(PlatformStep { step, transfer: t.id, request, body_file, save_to })
    }

    /// The platform's answer to a step: applied once, whichever run of
    /// the app receives it. Answers the transfer if it finished.
    pub fn step_done(&self, step: &str, answer: &RawAnswer) -> Result<Option<Finished>, Error> {
        let Some(s) = self.store.take_step(step)? else { return Ok(None) };
        let made = PathBuf::from(&s.file);
        let Some(mut t) = self.store.transfer(s.transfer)? else { return Ok(None) };
        self.store.release_transfer(t.id)?;
        let part = match s.part.as_str() {
            "get" => Part::Get,
            "put" => Part::Put,
            "start" => Part::Start,
            "chunk" => Part::Chunk(s.chunk),
            _ => Part::Finish,
        };
        // The step's own files: a body sent, never the download's part file.
        if part != Part::Get && made.starts_with(self.dir.join("steps")) {
            let _ = std::fs::remove_file(&made);
        }
        if t.state != TransferState::Queued {
            return Ok(None);
        }
        // The answer of a step that the transfer moved past (a retry sent
        // by another sender) is ignored.
        if part != Part::of(&t) {
            return Ok(None);
        }
        Ok(match self.apply(&mut t, part, answer)? {
            Next::Finished(f) => Some(*f),
            _ => None,
        })
    }

    /// Steps the platform lost (its session was reset): their transfers
    /// go back to the queue.
    pub fn steps_lost(&self, steps: &[String]) -> Result<(), Error> {
        for s in steps {
            if let Some(st) = self.store.take_step(s)? {
                self.store.release_transfer(st.transfer)?;
            }
        }
        Ok(())
    }

    /// The ids of the steps out with the platform, to compare with the
    /// tasks it still has.
    pub fn steps_out(&self) -> Result<Vec<String>, Error> {
        Ok(self.store.steps()?.into_iter().map(|s| s.step).collect())
    }

    /// Applies one step's answer to the transfer and commits it.
    fn apply(&self, t: &mut Transfer, part: Part, a: &RawAnswer) -> Result<Next, Error> {
        let ok = (200..300).contains(&a.status);
        if a.status == 401 {
            match a.refusal() {
                Some(ApiError::SignedOut) => return Err(Error::SignedOut),
                Some(ApiError::Wiped) => return Err(Error::Wiped),
                _ => {}
            }
        }
        if a.status == 0 || a.status >= 500 || a.status == 429 || a.status == 408 || a.status == 423 {
            return self.retry_later(t, a.status == 0);
        }
        match part {
            Part::Get if ok => {
                let dest = PathBuf::from(&t.local);
                std::fs::rename(part_file(&dest), &dest)
                    .map_err(|e| Error::Local(format!("{}: {e}", dest.display())))?;
                if let Some(e) = a.header("etag") {
                    t.etag = e.trim_matches('"').to_string();
                }
                t.done_bytes = std::fs::metadata(&dest).map(|m| m.len() as i64).unwrap_or(t.size);
                t.size = t.done_bytes;
                self.finish(t, None)
            }
            Part::Put | Part::Finish if ok => {
                let item: types::FileItem = a.decode("upload").map_err(|e| Error::Local(e.to_string()))?;
                t.done_bytes = t.size;
                t.etag = item.etag.clone();
                self.finish(t, Some(item))
            }
            Part::Start if ok => {
                let up: types::Upload = a.decode("upload start").map_err(|e| Error::Local(e.to_string()))?;
                t.upload_id = up.id;
                t.next_chunk = 1;
                self.commit(t)
            }
            Part::Chunk(n) if ok => {
                t.next_chunk = n + 1;
                t.done_bytes = (n * CHUNK).min(t.size);
                self.commit(t)
            }
            // Hearth forgot the chunked upload (its chunks expire): again
            // from the start.
            Part::Chunk(_) | Part::Finish if a.status == 404 => {
                t.upload_id.clear();
                t.next_chunk = 0;
                t.done_bytes = 0;
                self.commit(t)
            }
            Part::Put | Part::Finish if a.status == 412 => self.conflict(t, "changed"),
            Part::Put | Part::Finish if a.status == 409 => self.conflict(t, "exists"),
            _ => {
                t.state = TransferState::Failed;
                t.error = match a.refusal() {
                    Some(ApiError::Api { message, .. }) => message,
                    Some(e) => e.to_string(),
                    None => format!("HTTP {}", a.status),
                };
                self.store.save_transfer(t)?;
                Ok(Next::Stopped)
            }
        }
    }

    fn commit(&self, t: &mut Transfer) -> Result<Next, Error> {
        t.tries = 0;
        self.store.save_transfer(t)?;
        Ok(Next::Continue)
    }

    fn finish(&self, t: &mut Transfer, item: Option<types::FileItem>) -> Result<Next, Error> {
        t.state = TransferState::Done;
        t.error.clear();
        if t.kind == TransferKind::Upload && t.owned {
            let _ = std::fs::remove_file(&t.local);
        }
        self.store.save_transfer(t)?;
        Ok(Next::Finished(Box::new(Finished { transfer: t.clone(), item })))
    }

    fn conflict(&self, t: &mut Transfer, why: &str) -> Result<Next, Error> {
        t.state = TransferState::Conflict;
        t.error = why.into();
        self.store.save_transfer(t)?;
        Ok(Next::Stopped)
    }

    /// Hearth was not there or not able: the transfer waits, longer each
    /// time (2 s doubling, at most 15 minutes), and is tried again.
    fn retry_later(&self, t: &mut Transfer, offline: bool) -> Result<Next, Error> {
        t.tries += 1;
        let wait = (2_000i64 << t.tries.min(9)).min(15 * 60_000);
        t.not_before_ms = now_ms() + wait;
        self.store.save_transfer(t)?;
        Ok(if offline { Next::Offline } else { Next::Stopped })
    }

    /// Settles a conflict.
    pub fn resolve(&self, id: i64, how: Resolution) -> Result<(), Error> {
        let mut t = self.store.transfer(id)?.ok_or(Error::NotFound)?;
        if t.state != TransferState::Conflict {
            return Ok(());
        }
        match how {
            Resolution::KeepBoth => {
                let (dir, name) = split(&t.remote);
                t.remote = hearth_core_store::join(&dir, &conflict_name(&name, &self.device, now_ms()));
                t.base_etag.clear();
                t.overwrite = false;
            }
            Resolution::Replace => {
                t.base_etag.clear();
                t.overwrite = true;
            }
            Resolution::Discard => return self.cancel(id),
        }
        t.state = TransferState::Queued;
        t.error.clear();
        t.not_before_ms = 0;
        Ok(self.store.save_transfer(&t)?)
    }

    /// Stops a transfer for good; a handed-over file goes with it.
    pub fn cancel(&self, id: i64) -> Result<(), Error> {
        let mut t = self.store.transfer(id)?.ok_or(Error::NotFound)?;
        if t.state == TransferState::Done {
            return Ok(());
        }
        t.state = TransferState::Cancelled;
        if t.kind == TransferKind::Upload && t.owned {
            let _ = std::fs::remove_file(&t.local);
        } else if t.kind == TransferKind::Download {
            let _ = std::fs::remove_file(part_file(Path::new(&t.local)));
        }
        Ok(self.store.save_transfer(&t)?)
    }

    /// Puts a failed transfer back in the queue.
    pub fn retry(&self, id: i64) -> Result<(), Error> {
        let mut t = self.store.transfer(id)?.ok_or(Error::NotFound)?;
        if matches!(t.state, TransferState::Failed | TransferState::Queued) {
            t.state = TransferState::Queued;
            t.tries = 0;
            t.not_before_ms = 0;
            t.error.clear();
            self.store.save_transfer(&t)?;
        }
        Ok(())
    }

    /// Transfers to show: unfinished ones, and those finished in the last
    /// minute.
    pub fn list(&self) -> Result<Vec<Transfer>, Error> {
        Ok(self.store.transfers(60_000)?)
    }

    /// Lets every queued transfer be tried now (the network came back).
    pub fn wake(&self) -> Result<(), Error> {
        for mut t in self.store.transfers(0)? {
            if t.state == TransferState::Queued && t.not_before_ms > 0 {
                t.not_before_ms = 0;
                self.store.save_transfer(&t)?;
            }
        }
        Ok(())
    }

    fn claim(&self, id: i64, for_ms: i64) -> Result<bool, Error> {
        let mut busy = self.busy.lock().unwrap_or_else(|e| e.into_inner());
        if busy.contains(&id) || !self.store.claim_transfer(id, for_ms)? {
            return Ok(false);
        }
        busy.insert(id);
        Ok(true)
    }

    fn unclaim(&self, id: i64) -> Result<(), Error> {
        self.busy.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
        Ok(self.store.release_transfer(id)?)
    }

    fn put_request(&self, api: &Client, t: &Transfer) -> RawRequest {
        // Hearth's overwrite defaults to true: a new name says false, so
        // a file of that name made meanwhile is a conflict, not lost.
        let cond = quoted(&t.base_etag);
        api.files_upload_request(Some(&t.remote), None, Some(t.overwrite || cond.is_some()), cond.as_deref())
    }

    fn finish_body(&self, t: &Transfer) -> types::UploadFinishBody {
        types::UploadFinishBody {
            path: Some(t.remote.clone()),
            size: t.size,
            mtime: None,
            overwrite: Some(t.overwrite || !t.base_etag.is_empty()),
        }
    }
}

/// The parts of a transfer, in the order they are sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Get,
    Put,
    Start,
    Chunk(i64),
    Finish,
}

impl Part {
    /// The step a transfer is at.
    fn of(t: &Transfer) -> Part {
        if t.kind == TransferKind::Download {
            return Part::Get;
        }
        if t.size <= CHUNK {
            return Part::Put;
        }
        if t.upload_id.is_empty() || t.next_chunk == 0 {
            return Part::Start;
        }
        let chunks = (t.size + CHUNK - 1) / CHUNK;
        if t.next_chunk <= chunks { Part::Chunk(t.next_chunk) } else { Part::Finish }
    }

    fn name(self) -> &'static str {
        match self {
            Part::Get => "get",
            Part::Put => "put",
            Part::Start => "start",
            Part::Chunk(_) => "chunk",
            Part::Finish => "finish",
        }
    }
}

/// Chunk n's (1-based) offset and length.
fn chunk_range(size: i64, n: i64) -> (i64, i64) {
    let off = (n - 1) * CHUNK;
    (off, CHUNK.min(size - off))
}

/// Where a download's bytes gather until they are complete.
fn part_file(dest: &Path) -> PathBuf {
    let mut s = dest.as_os_str().to_owned();
    s.push(".part");
    PathBuf::from(s)
}

/// An etag as a condition (`"<etag>"`), none when empty.
fn quoted(etag: &str) -> Option<String> {
    (!etag.is_empty()).then(|| format!("\"{}\"", etag.trim_matches('"')))
}

/// A JSON step's request: its body is the step's file.
fn with_json(mut r: RawRequest) -> RawRequest {
    r.headers.push(("Content-Type".into(), "application/json".into()));
    r
}

/// `/a/b.txt` -> (`/a`, `b.txt`).
fn split(path: &str) -> (String, String) {
    (hearth_core_store::parent_of(path), path.rsplit('/').next().unwrap_or(path).to_string())
}

/// Copies `len` bytes of `from` at `off` into a new file `to` (a chunk
/// for a background session, which sends whole files only).
fn copy_range(from: &Path, to: &Path, off: u64, len: u64) -> Result<(), Error> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(from).map_err(|e| Error::Local(format!("{}: {e}", from.display())))?;
    f.seek(SeekFrom::Start(off)).map_err(|e| Error::Local(e.to_string()))?;
    let mut out = std::fs::File::create(to).map_err(|e| Error::Local(format!("{}: {e}", to.display())))?;
    std::io::copy(&mut f.take(len), &mut out).map_err(|e| Error::Local(e.to_string()))?;
    Ok(())
}

/// Runs the transfers' drives together and collects them.
async fn futures_join<F, T>(futs: impl Iterator<Item = F>) -> Vec<T>
where
    F: std::future::Future<Output = T>,
{
    // Few at a time (PARALLEL): polled together on this task, no spawn
    // (the drives borrow the engine).
    let futs: Vec<_> = futs.map(Box::pin).collect();
    let mut slots: Vec<Option<_>> = futs.into_iter().map(Some).collect();
    let mut out: Vec<Option<T>> = (0..slots.len()).map(|_| None).collect();
    std::future::poll_fn(|cx| {
        let mut pending = false;
        for (i, slot) in slots.iter_mut().enumerate() {
            if let Some(f) = slot {
                match f.as_mut().poll(cx) {
                    std::task::Poll::Ready(v) => {
                        out[i] = Some(v);
                        *slot = None;
                    }
                    std::task::Poll::Pending => pending = true,
                }
            }
        }
        if pending { std::task::Poll::Pending } else { std::task::Poll::Ready(()) }
    })
    .await;
    out.into_iter().flatten().collect()
}
