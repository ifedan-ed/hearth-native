//! hearth-core-transfers: uploads and downloads that go on when the app
//! is closed.
//!
//! A transfer is a row of the store (hearth-core-store's transfers) and a
//! small state machine of steps: a download is one request (resumed with
//! a Range when the core sends it), or for a file above [`CHUNK`] its
//! ranges, [`RANGES_AT_ONCE`] at a time; an upload of up to [`CHUNK`] bytes is
//! one PUT, a larger one is Hearth's chunked upload (start, the chunks,
//! finish). Each step's result is committed before the next step, so the
//! app can be stopped between any two and goes on from there (plan 2.2,
//! the step API).
//!
//! A chunked upload sends [`CHUNKS_AT_ONCE`] chunks at the same time (one
//! request at a time leaves a phone's uplink mostly idle) and records each
//! chunk Hearth confirms. Hearth keeps the chunks it has across its own
//! restarts (a day), so an upload stopped by a restart, a network change
//! or the app going goes on with the chunks still missing: before going
//! on, the core asks Hearth which chunks it has. Only when Hearth no longer
//! knows the upload (404: it expired) does it start again.
//!
//! A large download goes the same way down: ranged GETs of [`CHUNK`]
//! bytes, [`RANGES_AT_ONCE`] at once, each written into its place in the
//! part file (which has the file's length from the start) and recorded
//! when whole, so a download stopped anywhere fetches only the ranges it
//! lacks. Every range must carry the ETag the download began with; a
//! different one means the file changed on Hearth, and the download
//! starts over. A Hearth that answers a range with the whole file (200)
//! takes no ranges: that is written to stderr and its downloads go as
//! one stream.
//!
//! Progress goes out as bytes move, not only per committed step, with a
//! speed over the last few seconds ([`Moving`]).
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
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod meter;
mod names;
use meter::Meter;
pub use meter::Moving;
use names::{keep_both_name, next_numbered};

#[cfg(test)]
mod measure;
#[cfg(test)]
mod tests;

/// The size of an upload's chunk, as the web app's (10 MiB): files up to
/// this size go in one PUT.
pub const CHUNK: i64 = 10 * 1024 * 1024;

/// Transfers sent at the same time by [`Transfers::run`].
const PARALLEL: usize = 3;

/// Chunks of one upload sent at the same time, by the core and by the
/// platform: enough to fill a mobile uplink that one request leaves idle
/// between its round trips, few enough not to crowd the other transfers.
pub const CHUNKS_AT_ONCE: usize = 4;

/// Ranges of one download fetched at the same time by the core: as the
/// chunks going up, enough to fill a link that one stream leaves idle
/// between its round trips (one stream from a cloud phone to Hearth
/// moved 3.4 MB/s while four chunks went up at 5.7 MB/s). A file of at
/// most one [`CHUNK`] stays one request: below that a range is the whole
/// file, and its one round trip is a small part of its time.
pub const RANGES_AT_ONCE: usize = 4;

/// Ranges of one download handed to the platform at the same time: more
/// than the core's own [`RANGES_AT_ONCE`], because each platform range is
/// a background task of its own (the system's daemon starts it, the file
/// is moved and copied into place, the core told), and that cost comes
/// once per round, not per byte. Four left a 64 MiB file two rounds and
/// the iPhone's background download at 53.7 MB/s against 140.7 as one
/// task on the simulator's local link; eight (Apple's StepPump window and
/// its session's connections to one host) send a file of up to 80 MiB in
/// one round.
pub const PLATFORM_RANGES_AT_ONCE: usize = 8;

/// How often progress goes out while bytes move.
const TICK: Duration = Duration::from_millis(250);

/// How long a sender holds a transfer it is sending; renewed each step.
const LEASE_MS: i64 = 120_000;

/// How long a step handed to the platform holds its transfer: a
/// background session may wait hours for a network.
const PLATFORM_LEASE_MS: i64 = 7 * 24 * 3_600_000;

/// The longest wait before a transfer is tried again ([`Transfers::retry_later`]):
/// the platform takes transfers waiting up to this long, with their start
/// time, so a background session sends them again by itself.
const LONGEST_WAIT_MS: i64 = 15 * 60_000;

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
    /// Not sent before this (Unix milliseconds; 0: now): a transfer
    /// waiting to be tried again (Hearth was restarting, the network went),
    /// which the platform starts by itself when the time comes.
    pub begin_at_ms: i64,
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
    /// Transfers wait to be tried again later (not offline: Hearth
    /// answered that it could not): the sender comes back for them.
    pub waiting: bool,
}

/// What one step led to, for the machine.
/// The purpose of an upload from [`Transfers::upload_new`]: a taken name
/// is made free, never a conflict.
const FREE_NAME: &str = "free-name";

/// What a download Hearth answered 404 (or 410) shows: the file is no
/// longer where the device asked for it (moved, renamed or deleted on
/// Hearth), in plain words, not "HTTP 404". The files crate settles such
/// a download by listing its folder again.
pub const GONE: &str = "No longer in this folder";

/// What an upload shows whose file is no longer on the device, instead of
/// the system's words with the file's path.
pub const MISSING: &str = "The file is no longer on this device";

/// What a waiting transfer shows: the network or Hearth was out of reach.
pub const NO_CONNECTION: &str = "Waiting for a connection";

/// What a waiting transfer shows: Hearth answered that it could not now.
pub const HEARTH_BUSY: &str = "Waiting for Hearth";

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

/// A progress callback: a transfer's bytes moved so far and its speed.
pub type Progress = dyn Fn(&Moving) + Send + Sync;

/// The transfers of one account.
pub struct Transfers {
    store: Arc<Store>,
    /// The account's folder: the staging area for handed-over files and
    /// the platform's step files live below it.
    dir: PathBuf,
    /// Transfers this process is sending now.
    busy: Mutex<HashSet<i64>>,
    /// The platform said the network is metered (mobile data, a hotspot).
    metered: std::sync::atomic::AtomicBool,
    /// Chunked uploads whose chunks this process checked with Hearth since
    /// they last stopped: the others ask Hearth first which chunks it has.
    checked: Mutex<HashSet<i64>>,
    /// Each transfer's recent progress, for its speed.
    meters: Mutex<HashMap<i64, Meter>>,
    /// Bytes the platform reported sent for each step out (its id), with
    /// the step's transfer: added to what Hearth confirmed for progress.
    platform_sent: Mutex<HashMap<String, (i64, i64)>>,
    /// Hearth answered a range with the whole file: downloads go as one
    /// stream from then on (this process).
    no_ranges: std::sync::atomic::AtomicBool,
    /// The speed lane's test setting: downloads as one stream, to compare
    /// with ranges on the same link ([`Transfers::set_downloads_one_stream`]).
    one_stream: std::sync::atomic::AtomicBool,
    /// What the app should keep in its transfer log (Hearth refusing
    /// ranges), until it takes them ([`Transfers::take_notices`]).
    notices: Mutex<Vec<String>>,
}

/// The setting (the store's settings row) that holds downloads keeping
/// files offline back from metered networks: `on` or `off`.
pub const WIFI_ONLY: &str = "offline-wifi-only";

/// Whether two files hold the same bytes.
fn same_bytes(a: &Path, b: &Path) -> std::io::Result<bool> {
    use std::io::{BufRead, BufReader};
    let (mut a, mut b) = (BufReader::new(std::fs::File::open(a)?), BufReader::new(std::fs::File::open(b)?));
    loop {
        let (x, y) = (a.fill_buf()?, b.fill_buf()?);
        let n = x.len().min(y.len());
        if n == 0 {
            return Ok(x.len() == y.len());
        }
        if x[..n] != y[..n] {
            return Ok(false);
        }
        a.consume(n);
        b.consume(n);
    }
}

impl Transfers {
    /// The transfers of the account whose folder is `dir`.
    pub fn new(store: Arc<Store>, dir: PathBuf) -> Self {
        Transfers {
            store,
            dir,
            busy: Mutex::new(HashSet::new()),
            metered: Default::default(),
            checked: Mutex::new(HashSet::new()),
            meters: Mutex::new(HashMap::new()),
            platform_sent: Mutex::new(HashMap::new()),
            no_ranges: Default::default(),
            one_stream: Default::default(),
            notices: Mutex::new(Vec::new()),
        }
    }

    /// The platform's word on the network: metered or not. Kept for the
    /// process; a new process starts unmetered until told.
    pub fn set_metered(&self, metered: bool) {
        self.metered.store(metered, std::sync::atomic::Ordering::Relaxed);
    }

    /// Test setting, for the live speed lane only (never set by the apps):
    /// downloads go as one stream, so a run can time one stream against
    /// ranges on the same link. Off until set.
    pub fn set_downloads_one_stream(&self, on: bool) {
        self.one_stream.store(on, Ordering::Relaxed);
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

    /// Queues an upload of `local` as a new file at `dest` that never
    /// replaces one and never stops on a taken name: a name Hearth
    /// already has becomes "Name (2).ext", "Name (3).ext" (as the web
    /// names a kept copy), with no conflict for the person to settle.
    /// For files handed over from other apps (the share sheet), which
    /// know nothing of the folder's names. `owned` as for [`Transfers::upload`].
    pub fn upload_new(&self, local: &Path, owned: bool, dest: &str) -> Result<i64, Error> {
        let size = std::fs::metadata(local).map_err(|e| Error::Local(format!("{}: {e}", local.display())))?.len();
        Ok(self.store.add_transfer(&NewTransfer {
            kind: TransferKind::Upload,
            remote: dest.into(),
            local: local.display().to_string(),
            owned,
            size: size as i64,
            base_etag: String::new(),
            overwrite: false,
            purpose: FREE_NAME.into(),
            etag: String::new(),
        })?)
    }

    /// Queues a download of `remote` into `dest` (`purpose`: `open`,
    /// `keep` or `save`, for what happens when it is done). A download of
    /// the same file into the same place already waiting is reused; one
    /// into another place is a download of its own (a file being fetched
    /// as a copy and saved to a chosen place gets both: reusing the first
    /// never wrote the second).
    pub fn download(&self, remote: &str, dest: &Path, size: i64, etag: &str, purpose: &str) -> Result<i64, Error> {
        if let Some(t) = self.store.queued_download(remote, &dest.display().to_string())? {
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
                report.waiting = self.store.waiting_transfers()?;
                return Ok(report);
            }
            // At least one step each run, however small the budget.
            if rounds > 0 && start.elapsed() >= budget {
                report.more = true;
                return Ok(report);
            }
            rounds += 1;
            let mut claims = Claims { of: self, ids: Vec::new() };
            let mut claimed = Vec::new();
            for t in due {
                if self.claim(t.id, LEASE_MS)? {
                    claims.ids.push(t.id);
                    self.store.transfer_moves(t.id)?;
                    claimed.push(t);
                }
            }
            if claimed.is_empty() {
                // Another process holds them all.
                return Ok(report);
            }
            let runs = claimed.into_iter().map(|t| self.drive(api, t, start, budget, progress));
            let results = futures_join(runs).await;
            // Every claim is given back before any result is looked at:
            // one transfer's error ends the run, and the others of its
            // round once stayed claimed in this process, never tried
            // again until the app was started anew.
            claims.give_back()?;
            for (id, r) in results {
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
    /// budget is out. The person stopping it stops the request under way
    /// too: let go on, it put on Hearth what they had just cancelled.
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
            let r = tokio::select! {
                r = self.step(api, &mut t, start, budget, progress) => r,
                r = self.given_up(id) => r.and_then(|()| {
                    self.remove_files(&t);
                    self.ended(id)?;
                    Ok(Next::Stopped)
                }),
            };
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

    /// Returns once the person stopped transfer `id`. Read from the store,
    /// so it is seen whichever process they stopped it in.
    async fn given_up(&self, id: i64) -> Result<(), Error> {
        let mut every = tokio::time::interval(TICK);
        every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            every.tick().await;
            if self.store.transfer_cancelled(id)? {
                return Ok(());
            }
        }
    }

    /// One step of the core's own sending, committed. For a chunked
    /// upload's chunks, the step is as many chunks as the budget allows,
    /// [`CHUNKS_AT_ONCE`] at a time.
    async fn step(
        &self,
        api: &Client,
        t: &mut Transfer,
        start: Instant,
        budget: Duration,
        progress: &Progress,
    ) -> Result<Next, Error> {
        let part = self.part_of(t)?;
        if self.file_missing(t, part)? {
            return Ok(Next::Stopped);
        }
        let answer = match part {
            Part::Get if self.ranged(t) => return self.fetch_ranges(api, t, start, budget, progress).await,
            Part::Get => {
                let dest = PathBuf::from(&t.local);
                let partial = part_file(&dest);
                let have = std::fs::metadata(&partial).map(|m| m.len() as i64).unwrap_or(0);
                // A part is gone on with only under the ETag it is known
                // to be of (checked against the answer below).
                let range = (have > 0 && have < t.size && !t.etag.is_empty()).then(|| format!("bytes={have}-"));
                if range.is_none() {
                    let _ = std::fs::remove_file(&partial);
                    // Ranges of an earlier try went with their part file.
                    self.store.forget_chunks(t.id)?;
                }
                if let Some(p) = dest.parent() {
                    std::fs::create_dir_all(p).map_err(|e| Error::Local(format!("{}: {e}", p.display())))?;
                }
                let req = api.files_download_request(Some(&t.remote), None, None, None, None, range.as_deref());
                let (id, size) = (t.id, t.size);
                let base = if range.is_some() { have } else { 0 };
                let answer =
                    api.fetch_to_with(&req, &partial, &|n| self.tell(progress, id, base + n as i64, size)).await;
                // The rest of a part: only if it is the rest of the same
                // file. Changed on Hearth between the tries (another
                // ETag, or none to tell by), the old head and the new
                // tail are no file at all: from the start, as the new one.
                if range.is_some()
                    && let Ok(a) = &answer
                    && a.status == 206
                {
                    let etag = a.header("etag").map(|e| e.trim_matches('"').to_string()).unwrap_or_default();
                    if etag.is_empty() || etag != t.etag {
                        let size = a
                            .header("content-range")
                            .and_then(|r| r.rsplit('/').next()?.parse().ok())
                            .unwrap_or(t.size);
                        return self.changed_on_hearth(t, etag, size);
                    }
                }
                answer
            }
            Part::Put => {
                let req = self.put_request(api, t);
                let sent = Arc::new(AtomicU64::new(0));
                let send = api.send_file_counted(&req, Path::new(&t.local), 0, t.size as u64, &sent);
                self.ticking(send, || self.tell(progress, t.id, sent.load(Ordering::Relaxed) as i64, t.size)).await
            }
            Part::Start => {
                let up_id = format!("hn-{}-{:016x}", t.id, rand::random::<u64>());
                let body = types::UploadStartBody { id: up_id, path: t.remote.clone(), size: t.size };
                api.uploads_start(None, &body).await.map(|u| RawAnswer {
                    status: 201,
                    body: serde_json::to_vec(&u).unwrap_or_default(),
                    ..Default::default()
                })
            }
            Part::Chunk(_) => return self.send_chunks(api, t, start, budget, progress).await,
            // Only the platform's steps are single ranges.
            Part::Range(_) => return Ok(Next::Continue),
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
        // Tried before, and now Hearth has the name, another version or no
        // such upload: maybe the earlier try got through and only its
        // answer was lost.
        let met = matches!(part, Part::Put | Part::Finish) && matches!(answer.status, 404 | 409 | 412);
        let answer = if met && t.tries > 0 { self.sent_already(api, t).await?.unwrap_or(answer) } else { answer };
        let next = self.apply(t, part, &answer)?;
        if matches!(next, Next::Continue | Next::Finished(_)) {
            self.tell(progress, t.id, t.done_bytes, t.size);
        }
        Ok(next)
    }

    /// Whether the file on Hearth where `t` goes is `t`'s own (byte for
    /// byte: Hearth's etag says nothing of the content): the answer then
    /// is that it is there. None: it is not. Hearth out of reach meanwhile
    /// is the answer too, so the upload waits instead of being a conflict.
    async fn sent_already(&self, api: &Client, t: &Transfer) -> Result<Option<RawAnswer>, Error> {
        let got = self.staging()?.join(format!("sent-{}", t.id));
        let same = async {
            let item = api.files_stat(Some(&t.remote)).await?;
            if item.is_dir || item.size != t.size || item.etag == t.base_etag {
                return Ok(None);
            }
            let a =
                api.fetch_to(&api.files_download_request(Some(&t.remote), None, None, None, None, None), &got).await?;
            Ok::<_, ApiError>((a.status == 200).then_some(item))
        }
        .await;
        let answer = match same {
            Ok(Some(item)) if same_bytes(&got, Path::new(&t.local)).unwrap_or(false) => Some(RawAnswer {
                status: 200,
                body: serde_json::to_vec(&item).unwrap_or_default(),
                ..Default::default()
            }),
            Err(e) if e.passing() => Some(RawAnswer::from_error(&e)),
            _ => None,
        };
        let _ = std::fs::remove_file(&got);
        Ok(answer)
    }

    /// Awaits `work`, calling `tick` every [`TICK`] meanwhile (an upload's
    /// progress, read from its count of bytes sent).
    async fn ticking<T>(&self, work: impl std::future::Future<Output = T>, tick: impl Fn()) -> T {
        tokio::pin!(work);
        let mut every = tokio::time::interval(TICK);
        every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                done = &mut work => return done,
                _ = every.tick() => tick(),
            }
        }
    }

    /// A chunked upload's missing chunks, [`CHUNKS_AT_ONCE`] at a time,
    /// until none is missing or the budget is out (chunks under way are
    /// finished, never cut). Each chunk Hearth confirms is committed as it
    /// comes, so a stop anywhere loses at most the chunks in flight.
    async fn send_chunks(
        &self,
        api: &Client,
        t: &mut Transfer,
        start: Instant,
        budget: Duration,
        progress: &Progress,
    ) -> Result<Next, Error> {
        if !self.checked(t.id) {
            match self.check_chunks(api, t).await? {
                Next::Continue => {}
                other => return Ok(other),
            }
            // Hearth may have had them all: the finish is next.
            if !matches!(self.part_of(t)?, Part::Chunk(_)) {
                return Ok(Next::Continue);
            }
        }
        let mut waiting = self.missing_chunks(t)?.into_iter();
        let mut under_way: HashMap<i64, Arc<AtomicU64>> = HashMap::new();
        let mut sends = tokio::task::JoinSet::new();
        let mut every = tokio::time::interval(TICK);
        every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        // The first answer that stops the upload (offline, refused): no new
        // chunk starts after it; those under way are let finish.
        let mut stop: Option<RawAnswer> = None;
        // At least one round of chunks, however small the budget.
        let mut began = false;
        loop {
            let starting = stop.is_none() && (!began || start.elapsed() < budget);
            while starting && sends.len() < CHUNKS_AT_ONCE {
                let Some(n) = waiting.next() else { break };
                let sent = Arc::new(AtomicU64::new(0));
                under_way.insert(n, sent.clone());
                let (req, file, (off, len)) =
                    (api.uploads_chunk_request(&t.upload_id, n, None), PathBuf::from(&t.local), chunk_range(t.size, n));
                let api = api.clone();
                sends.spawn(async move {
                    let a = api.send_file_counted(&req, &file, off as u64, len as u64, &sent).await;
                    (n, a.unwrap_or_else(|e| RawAnswer::from_error(&e)))
                });
            }
            began = true;
            if sends.is_empty() {
                break;
            }
            tokio::select! {
                joined = sends.join_next() => {
                    let Some(joined) = joined else { break };
                    let (n, answer) = joined.map_err(|e| Error::Local(format!("chunk task: {e}")))?;
                    under_way.remove(&n);
                    if (200..300).contains(&answer.status) {
                        self.store.chunk_confirmed(t.id, n)?;
                        t.done_bytes = self.confirmed_bytes(t)?;
                        self.commit(t)?;
                        self.store.renew_transfer(t.id, LEASE_MS)?;
                    } else if stop.is_none() {
                        stop = Some(answer);
                    }
                }
                _ = every.tick() => {}
            }
            let moving: i64 = under_way.values().map(|s| s.load(Ordering::Relaxed) as i64).sum();
            self.tell(progress, t.id, t.done_bytes + moving, t.size);
        }
        match stop {
            Some(answer) => self.apply(t, Part::Chunk(0), &answer),
            None => Ok(Next::Continue),
        }
    }

    /// Whether `t` downloads as ranges: a file above one [`CHUNK`], from a
    /// Hearth that has not refused ranges, unless the speed lane's test
    /// setting asks for one stream.
    fn ranged(&self, t: &Transfer) -> bool {
        t.kind == TransferKind::Download
            && t.size > CHUNK
            && !self.no_ranges.load(Ordering::Relaxed)
            && !self.one_stream.load(Ordering::Relaxed)
    }

    /// A large download's missing ranges, [`RANGES_AT_ONCE`] at a time,
    /// each written into place in the part file and recorded when whole.
    /// The part file has the file's length; one of another length (a
    /// single stream's, from an earlier build or try) keeps its whole
    /// ranges from the start. Ends with the file in place once every range
    /// is there, or with the transfer's next step: the same after a stop
    /// (offline, refused), from the start after the file changed on
    /// Hearth, as one stream after Hearth refused ranges.
    async fn fetch_ranges(
        &self,
        api: &Client,
        t: &mut Transfer,
        start: Instant,
        budget: Duration,
        progress: &Progress,
    ) -> Result<Next, Error> {
        let dest = PathBuf::from(&t.local);
        let partial = part_file(&dest);
        self.prepare_ranges(t, &dest, &partial)?;
        let mut waiting = self.missing_chunks(t)?.into_iter();
        let mut under_way: HashMap<i64, Arc<AtomicU64>> = HashMap::new();
        let mut gets = tokio::task::JoinSet::new();
        let mut every = tokio::time::interval(TICK);
        every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        // What stops new ranges (those under way are let finish).
        let mut stop: Option<RangeStop> = None;
        let mut began = false;
        loop {
            let starting = stop.is_none() && (!began || start.elapsed() < budget);
            while starting && gets.len() < RANGES_AT_ONCE {
                let Some(n) = waiting.next() else { break };
                let got = Arc::new(AtomicU64::new(0));
                under_way.insert(n, got.clone());
                let (req, file, (off, len)) = (
                    api.files_download_request(Some(&t.remote), None, None, None, None, None),
                    partial.clone(),
                    chunk_range(t.size, n),
                );
                let api = api.clone();
                gets.spawn(async move {
                    let a = api.fetch_range_to(&req, &file, off as u64, len as u64, &got).await;
                    (n, a.unwrap_or_else(|e| (RawAnswer::from_error(&e), false)))
                });
            }
            began = true;
            if gets.is_empty() {
                break;
            }
            tokio::select! {
                joined = gets.join_next() => {
                    let Some(joined) = joined else { break };
                    let (n, (answer, written)) = joined.map_err(|e| Error::Local(format!("range task: {e}")))?;
                    under_way.remove(&n);
                    match self.range_answer(t, &answer, written) {
                        None => {
                            self.store.chunk_confirmed(t.id, n)?;
                            t.done_bytes = self.confirmed_bytes(t)?;
                            self.commit(t)?;
                            self.store.renew_transfer(t.id, LEASE_MS)?;
                        }
                        // The file changed outranks any other stop: what
                        // else went wrong was of the old file.
                        Some(why) => {
                            if stop.is_none() || matches!(why, RangeStop::Changed { .. }) {
                                stop = Some(why);
                            }
                        }
                    }
                }
                _ = every.tick() => {}
            }
            let moving: i64 = under_way.values().map(|g| g.load(Ordering::Relaxed) as i64).sum();
            self.tell(progress, t.id, t.done_bytes + moving, t.size);
        }
        match stop {
            Some(RangeStop::Refused(answer)) => self.apply(t, Part::Get, &answer),
            Some(RangeStop::Changed { etag, size }) => self.changed_on_hearth(t, etag, size),
            Some(RangeStop::NoRanges) => self.without_ranges(t),
            None if self.missing_chunks(t)?.is_empty() => {
                let whole = RawAnswer {
                    status: 200,
                    headers: vec![("etag".into(), format!("\"{}\"", t.etag))],
                    body: Vec::new(),
                };
                self.apply(t, Part::Get, &whole)
            }
            None => Ok(Next::Continue),
        }
    }

    /// The file changed on Hearth mid-download: its bytes from the start,
    /// as the new file (its ETag and size); ranges out with the platform
    /// are taken back, so their answers of either file count for nothing.
    fn changed_on_hearth(&self, t: &mut Transfer, etag: String, size: i64) -> Result<Next, Error> {
        self.take_steps_back(t)?;
        let _ = std::fs::remove_file(part_file(Path::new(&t.local)));
        t.etag = etag;
        t.size = size;
        t.done_bytes = 0;
        self.commit(t)
    }

    /// Hearth answered a range with the whole file: it takes no ranges.
    /// Said in the app's transfer log and on stderr, once; downloads go
    /// as one stream from here on, this one from the start.
    fn without_ranges(&self, t: &mut Transfer) -> Result<Next, Error> {
        if !self.no_ranges.swap(true, Ordering::Relaxed) {
            let notice = "Hearth answered a range with the whole file: downloads go as one stream";
            eprintln!("hearth-core: {notice}");
            self.notices.lock().unwrap_or_else(|e| e.into_inner()).push(notice.into());
        }
        self.take_steps_back(t)?;
        let _ = std::fs::remove_file(part_file(Path::new(&t.local)));
        t.done_bytes = 0;
        self.commit(t)
    }

    /// What the app keeps in its transfer log, taken once.
    pub fn take_notices(&self) -> Vec<String> {
        std::mem::take(&mut *self.notices.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// The transfer's steps out with the platform taken back (their files
    /// removed; their answers, when they come, are of no step) and its
    /// recorded chunks or ranges forgotten.
    fn take_steps_back(&self, t: &Transfer) -> Result<(), Error> {
        for s in self.store.steps_of(t.id)? {
            if let Some(s) = self.store.take_step(&s.step)?
                && Path::new(&s.file).starts_with(self.dir.join("steps"))
            {
                let _ = std::fs::remove_file(&s.file);
            }
        }
        self.platform_sent.lock().unwrap_or_else(|e| e.into_inner()).retain(|_, (id, _)| *id != t.id);
        self.store.forget_chunks(t.id)?;
        Ok(())
    }

    /// The part file at the file's length, its ranges recorded: a part
    /// file of another length (one stream's, of an earlier build or try)
    /// counts its whole ranges from the start; none, or a longer one, none.
    fn prepare_ranges(&self, t: &mut Transfer, dest: &Path, partial: &Path) -> Result<(), Error> {
        let local = |e: std::io::Error| Error::Local(format!("{}: {e}", partial.display()));
        if let Some(p) = dest.parent() {
            std::fs::create_dir_all(p).map_err(|e| Error::Local(format!("{}: {e}", p.display())))?;
        }
        let len = std::fs::metadata(partial).map(|m| m.len() as i64).ok();
        if len != Some(t.size) {
            let have = len.filter(|l| *l < t.size).unwrap_or(0);
            let f =
                std::fs::OpenOptions::new().create(true).write(true).truncate(false).open(partial).map_err(local)?;
            if len.is_some_and(|l| l > t.size) {
                f.set_len(0).map_err(local)?;
            }
            f.set_len(t.size as u64).map_err(local)?;
            self.store.forget_chunks(t.id)?;
            for n in 1..=have / CHUNK {
                self.store.chunk_confirmed(t.id, n)?;
            }
        }
        t.done_bytes = self.confirmed_bytes(t)?;
        self.commit(t).map(|_| ())
    }

    /// What a range's answer means for the download: nothing (the range
    /// is in place, of the file the download began with) or why it stops.
    /// A 206 of another ETag, or not of the range asked for (`written`
    /// false: the file has another length), is a changed file. The first
    /// ETag seen is the download's when it had none.
    fn range_answer(&self, t: &mut Transfer, a: &RawAnswer, written: bool) -> Option<RangeStop> {
        match a.status {
            206 => {
                let etag = a.header("etag").map(|e| e.trim_matches('"').to_string()).unwrap_or_default();
                if t.etag.is_empty() && written {
                    t.etag = etag;
                    return None;
                }
                if written && (etag.is_empty() || etag == t.etag) {
                    return None;
                }
                let size = a.header("content-range").and_then(|r| r.rsplit('/').next()?.parse().ok()).unwrap_or(t.size);
                Some(RangeStop::Changed { etag, size })
            }
            200 => Some(RangeStop::NoRanges),
            _ => Some(RangeStop::Refused(a.clone())),
        }
    }

    /// Asks Hearth which chunks of the upload it has, and takes its word:
    /// those of the right size count as sent, the rest are sent (again).
    /// Hearth not knowing the upload any more starts it again.
    async fn check_chunks(&self, api: &Client, t: &mut Transfer) -> Result<Next, Error> {
        let up = match api.uploads_status(&t.upload_id).await {
            Ok(up) => up,
            Err(e) => {
                let a = RawAnswer::from_error(&e);
                if a.status != 404 {
                    return self.apply(t, Part::Chunk(0), &a);
                }
                // Hearth lets an upload go once it is a file, too: one
                // whose finish was answered into the void is done.
                return match self.sent_already(api, t).await? {
                    Some(sent) => self.apply(t, Part::Finish, &sent),
                    None => self.restart(t),
                };
            }
        };
        self.store.forget_chunks(t.id)?;
        for c in up.chunks {
            let n = c.n;
            if n >= 1 && n <= chunk_count(t.size) && c.size == chunk_range(t.size, n).1 {
                self.store.chunk_confirmed(t.id, n)?;
            }
        }
        t.done_bytes = self.confirmed_bytes(t)?;
        self.checked.lock().unwrap_or_else(|e| e.into_inner()).insert(t.id);
        self.commit(t)
    }

    /// Steps for the platform to send: at most `max`, their files written
    /// before this answers. A chunked upload gives several chunks at once
    /// (more of them as earlier ones come back); a transfer waiting to be
    /// tried again comes with its start time.
    pub fn next_steps(&self, api: &Client, max: usize) -> Result<Vec<PlatformStep>, Error> {
        let mut out = Vec::new();
        // Chunked uploads the platform holds already: more of their chunks.
        let held: Vec<i64> = {
            let mut seen = HashSet::new();
            self.store.steps()?.into_iter().map(|s| s.transfer).filter(|id| seen.insert(*id)).collect()
        };
        for id in held {
            let Some(t) = self.store.transfer(id)? else { continue };
            if t.state != TransferState::Queued {
                continue;
            }
            if self.ranged(&t) {
                self.platform_ranges(api, &t, max, &mut out)?;
            } else if let part @ Part::Chunk(_) = self.part_of(&t)?
                && !self.file_missing(&t, part)?
            {
                self.platform_chunks(api, &t, max, &mut out)?;
            }
        }
        let until = now_ms() + LONGEST_WAIT_MS;
        for t in self.store.due_transfers_by(max as u64, self.holding_keeps()?, until)? {
            if out.len() >= max {
                break;
            }
            if !self.claim(t.id, PLATFORM_LEASE_MS)? {
                continue;
            }
            // The platform holds it now, not this process.
            self.busy.lock().unwrap_or_else(|e| e.into_inner()).remove(&t.id);
            let part = self.part_of(&t)?;
            if self.file_missing(&t, part)? {
                self.store.release_transfer(t.id)?;
                continue;
            }
            let made = match part {
                Part::Get if self.ranged(&t) => self.platform_ranges(api, &t, max, &mut out),
                Part::Chunk(_) => self.platform_chunks(api, &t, max, &mut out),
                part => self.platform_step(api, &t, part, &mut out),
            };
            if let Err(e) = made {
                if self.store.steps_of(t.id)?.is_empty() {
                    self.store.release_transfer(t.id)?;
                }
                return Err(e);
            }
        }
        Ok(out)
    }

    /// A chunked upload's chunks not confirmed and not out yet, as steps,
    /// while `out` has room and the upload fewer than [`CHUNKS_AT_ONCE`] out.
    fn platform_chunks(
        &self,
        api: &Client,
        t: &Transfer,
        max: usize,
        out: &mut Vec<PlatformStep>,
    ) -> Result<(), Error> {
        let issued: HashSet<i64> = self.store.steps_of(t.id)?.into_iter().map(|s| s.chunk).collect();
        let mut room = CHUNKS_AT_ONCE.saturating_sub(issued.len());
        for n in self.missing_chunks(t)? {
            if room == 0 || out.len() >= max {
                break;
            }
            if !issued.contains(&n) {
                self.platform_step(api, t, Part::Chunk(n), out)?;
                room -= 1;
            }
        }
        Ok(())
    }

    /// A large download's ranges not here and not out yet, as steps (the
    /// part file made at the file's length first), while `out` has room
    /// and the download fewer than [`PLATFORM_RANGES_AT_ONCE`] out. With every
    /// range here but the file not in place (the app stopped between the
    /// two), none: the core's own sender puts it in place on its next run.
    fn platform_ranges(
        &self,
        api: &Client,
        t: &Transfer,
        max: usize,
        out: &mut Vec<PlatformStep>,
    ) -> Result<(), Error> {
        let mut t = t.clone();
        let dest = PathBuf::from(&t.local);
        let issued: HashSet<i64> = self.store.steps_of(t.id)?.into_iter().map(|s| s.chunk).collect();
        if issued.is_empty() {
            self.prepare_ranges(&mut t, &dest, &part_file(&dest))?;
        }
        let mut room = PLATFORM_RANGES_AT_ONCE.saturating_sub(issued.len());
        for n in self.missing_chunks(&t)? {
            if room == 0 || out.len() >= max {
                break;
            }
            if !issued.contains(&n) {
                self.platform_step(api, &t, Part::Range(n), out)?;
                room -= 1;
            }
        }
        Ok(())
    }

    /// One step of `t` for the platform, its file written and recorded.
    fn platform_step(&self, api: &Client, t: &Transfer, part: Part, out: &mut Vec<PlatformStep>) -> Result<(), Error> {
        let step = format!("s{}-{:012x}", t.id, rand::random::<u64>() & 0xffff_ffff_ffff);
        let files = self.dir.join("steps");
        std::fs::create_dir_all(&files).map_err(|e| Error::Local(e.to_string()))?;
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
                (api.files_download_request(Some(&t.remote), None, None, None, None, None), None, Some(f.clone()), f)
            }
            Part::Put => (self.put_request(api, t), Some(PathBuf::from(&t.local)), None, PathBuf::new()),
            Part::Start => {
                let up_id = format!("hn-{}-{:016x}", t.id, rand::random::<u64>());
                let body = types::UploadStartBody { id: up_id, path: t.remote.clone(), size: t.size };
                let f = write_json(serde_json::to_value(&body).map_err(|e| Error::Local(e.to_string()))?)?;
                (with_json(api.uploads_start_request(None)), Some(f.clone()), None, f)
            }
            Part::Chunk(n) => {
                let (off, len) = chunk_range(t.size, n);
                let f = files.join(format!("{step}.part"));
                copy_range(Path::new(&t.local), &f, off as u64, len as u64)?;
                (api.uploads_chunk_request(&t.upload_id, n, None), Some(f.clone()), None, f)
            }
            Part::Range(n) => {
                let (off, len) = chunk_range(t.size, n);
                let mut req = api.files_download_request(Some(&t.remote), None, None, None, None, None);
                req.headers.push(("Range".into(), format!("bytes={off}-{}", off + len - 1)));
                let f = files.join(format!("{step}.range"));
                (req, None, Some(f.clone()), f)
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
            chunk: match part {
                Part::Chunk(n) | Part::Range(n) => n,
                _ => 0,
            },
            file: file.display().to_string(),
        })?;
        let begin_at_ms = if t.not_before_ms > now_ms() { t.not_before_ms } else { 0 };
        out.push(PlatformStep { step, transfer: t.id, request, body_file, save_to, begin_at_ms });
        Ok(())
    }

    /// The platform's count of bytes sent for a step under way: the
    /// transfer's progress (what Hearth confirmed and what is moving).
    pub fn step_progress(&self, step: &str, sent: i64, progress: &Progress) -> Result<(), Error> {
        let known = self.platform_sent.lock().unwrap_or_else(|e| e.into_inner()).get(step).map(|s| s.0);
        let transfer = match known {
            Some(id) => id,
            None => match self.store.steps()?.into_iter().find(|s| s.step == step) {
                Some(s) => s.transfer,
                None => return Ok(()),
            },
        };
        let moving: i64 = {
            let mut m = self.platform_sent.lock().unwrap_or_else(|e| e.into_inner());
            m.insert(step.to_string(), (transfer, sent));
            m.values().filter(|(t, _)| *t == transfer).map(|(_, n)| n).sum()
        };
        let Some(t) = self.store.transfer(transfer)? else { return Ok(()) };
        if t.state != TransferState::Queued {
            return Ok(());
        }
        if !t.error.is_empty() {
            self.store.transfer_moves(t.id)?;
        }
        self.tell(progress, t.id, (t.done_bytes + moving).min(t.size), t.size);
        Ok(())
    }

    /// The platform's answer to a step: applied once, whichever run of
    /// the app receives it. Answers the transfer if it finished.
    pub fn step_done(&self, step: &str, answer: &RawAnswer) -> Result<Option<Finished>, Error> {
        self.platform_sent.lock().unwrap_or_else(|e| e.into_inner()).remove(step);
        let Some(s) = self.store.take_step(step)? else { return Ok(None) };
        let made = PathBuf::from(&s.file);
        let Some(mut t) = self.store.transfer(s.transfer)? else { return Ok(None) };
        // The transfer stays the platform's while other steps of it are out.
        if self.store.steps_of(t.id)?.is_empty() {
            self.store.release_transfer(t.id)?;
        }
        let part = match s.part.as_str() {
            "get" => Part::Get,
            "put" => Part::Put,
            "start" => Part::Start,
            "chunk" => Part::Chunk(s.chunk),
            "range" => Part::Range(s.chunk),
            _ => Part::Finish,
        };
        // The step's own files: a body sent, never the download's part
        // file; a range's, once copied into place below.
        let steps_dir = self.dir.join("steps");
        let _range_file = RemoveOnDrop(matches!(part, Part::Range(_)).then(|| made.clone()));
        if !matches!(part, Part::Get | Part::Range(_)) && made.starts_with(&steps_dir) {
            let _ = std::fs::remove_file(&made);
        }
        if t.state != TransferState::Queued {
            return Ok(None);
        }
        // The answer of a step that the transfer moved past (a retry sent
        // by another sender) is ignored; any chunk still missing counts.
        let current = self.part_of(&t)?;
        let applies = match part {
            Part::Chunk(n) => matches!(current, Part::Chunk(_)) && self.missing_chunks(&t)?.contains(&n),
            Part::Range(n) => self.ranged(&t) && self.missing_chunks(&t)?.contains(&n),
            _ => part == current,
        };
        if !applies {
            return Ok(None);
        }
        if let Part::Range(n) = part {
            return self.range_done(&mut t, n, &made, answer);
        }
        Ok(match self.apply(&mut t, part, answer)? {
            Next::Finished(f) => Some(*f),
            _ => None,
        })
    }

    /// A range the platform fetched: copied into its place in the part
    /// file and recorded, the file put in place once every range is
    /// there; or, as the core's own ranges, the download's stop.
    fn range_done(&self, t: &mut Transfer, n: i64, saved: &Path, a: &RawAnswer) -> Result<Option<Finished>, Error> {
        let (off, len) = chunk_range(t.size, n);
        let want = format!("bytes {off}-{}/", off + len - 1);
        let whole = a.status == 206
            && a.header("content-range").is_some_and(|r| r.starts_with(&want))
            && std::fs::metadata(saved).is_ok_and(|m| m.len() as i64 == len);
        let next = match self.range_answer(t, a, whole) {
            None => {
                let partial = part_file(Path::new(&t.local));
                copy_into(saved, &partial, off as u64)?;
                self.store.chunk_confirmed(t.id, n)?;
                t.done_bytes = self.confirmed_bytes(t)?;
                if self.missing_chunks(t)?.is_empty() {
                    let all = RawAnswer {
                        status: 200,
                        headers: vec![("etag".into(), format!("\"{}\"", t.etag))],
                        body: Vec::new(),
                    };
                    self.apply(t, Part::Get, &all)?
                } else {
                    self.commit(t)?
                }
            }
            Some(RangeStop::Changed { etag, size }) => self.changed_on_hearth(t, etag, size)?,
            Some(RangeStop::NoRanges) => self.without_ranges(t)?,
            Some(RangeStop::Refused(answer)) => self.apply(t, Part::Get, &answer)?,
        };
        // Ranges taken back (a changed file, no ranges) leave the
        // transfer to whoever sends next.
        if self.store.steps_of(t.id)?.is_empty() {
            self.store.release_transfer(t.id)?;
        }
        Ok(match next {
            Next::Finished(f) => Some(*f),
            _ => None,
        })
    }

    /// Steps the platform lost (its session was reset): their transfers
    /// go back to the queue.
    pub fn steps_lost(&self, steps: &[String]) -> Result<(), Error> {
        for s in steps {
            self.platform_sent.lock().unwrap_or_else(|e| e.into_inner()).remove(s);
            if let Some(st) = self.store.take_step(s)?
                && self.store.steps_of(st.transfer)?.is_empty()
            {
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

    /// Applies one step's answer to the transfer and commits it. A chunk's
    /// refusal comes as `Part::Chunk` (any number: the answer, not the
    /// chunk, decides).
    fn apply(&self, t: &mut Transfer, part: Part, a: &RawAnswer) -> Result<Next, Error> {
        // Stopped while the answer was on its way: it means nothing now.
        if self.store.transfer_cancelled(t.id)? {
            self.remove_files(t);
            return Ok(Next::Stopped);
        }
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
                t.done_bytes = 0;
                self.store.forget_chunks(t.id)?;
                // A new upload: nothing on Hearth to ask about.
                self.checked.lock().unwrap_or_else(|e| e.into_inner()).insert(t.id);
                self.commit(t)
            }
            Part::Chunk(n) if ok => {
                self.store.chunk_confirmed(t.id, n)?;
                t.done_bytes = self.confirmed_bytes(t)?;
                self.commit(t)
            }
            // Hearth forgot the chunked upload (its chunks expire after a
            // day): again from the start.
            Part::Chunk(_) | Part::Finish if a.status == 404 => self.restart(t),
            // Hearth lacks a chunk the device counted (a chunk lost or cut
            // short): ask it which it has, and send the rest.
            Part::Finish if a.status == 409 && refusal_code(a) == "upload_incomplete" => {
                self.unchecked(t.id);
                self.store.forget_chunks(t.id)?;
                t.done_bytes = 0;
                self.retry_later(t, false)
            }
            Part::Put | Part::Finish if a.status == 412 => self.conflict(t, "changed"),
            Part::Put | Part::Finish if a.status == 409 && t.purpose == FREE_NAME => self.next_free_name(t),
            Part::Put | Part::Finish if a.status == 409 => self.conflict(t, "exists"),
            _ if t.kind == TransferKind::Download && matches!(a.status, 404 | 410) => {
                t.state = TransferState::Failed;
                t.error = GONE.into();
                self.store.save_transfer(t)?;
                Ok(Next::Stopped)
            }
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
        t.error.clear();
        self.store.save_transfer(t)?;
        Ok(Next::Continue)
    }

    fn finish(&self, t: &mut Transfer, item: Option<types::FileItem>) -> Result<Next, Error> {
        t.state = TransferState::Done;
        t.error.clear();
        self.remove_files(t);
        self.store.save_transfer(t)?;
        self.ended(t.id)?;
        Ok(Next::Finished(Box::new(Finished { transfer: t.clone(), item })))
    }

    /// An [`Transfers::upload_new`] whose name Hearth has: the next free
    /// "Name (n).ext" (past the folder's names the device knows and the
    /// one just refused), asked for again: a whole file's PUT, or a
    /// chunked upload's finish, which names the file (its chunks stay).
    fn next_free_name(&self, t: &mut Transfer) -> Result<Next, Error> {
        let (dir, name) = split(&t.remote);
        let mut taken = self.store.names_in(&dir)?;
        taken.push(name.clone());
        t.remote = hearth_core_store::join(&dir, &next_numbered(&name, taken.iter().map(String::as_str)));
        self.commit(t)
    }

    /// Hearth no longer knows the chunked upload: it starts again, and
    /// answers still out for the old one are let go.
    fn restart(&self, t: &mut Transfer) -> Result<Next, Error> {
        self.take_steps_back(t)?;
        self.unchecked(t.id);
        t.upload_id.clear();
        t.next_chunk = 0;
        t.done_bytes = 0;
        self.commit(t)
    }

    fn conflict(&self, t: &mut Transfer, why: &str) -> Result<Next, Error> {
        t.state = TransferState::Conflict;
        t.error = why.into();
        self.store.save_transfer(t)?;
        Ok(Next::Stopped)
    }

    /// Hearth was not there or not able: the transfer waits, longer each
    /// time (2 s doubling, at most 15 minutes), and is tried again. A
    /// chunked upload asks Hearth which chunks it has before going on.
    fn retry_later(&self, t: &mut Transfer, offline: bool) -> Result<Next, Error> {
        t.tries += 1;
        let wait = (2_000i64 << t.tries.min(9)).min(LONGEST_WAIT_MS);
        t.not_before_ms = now_ms() + wait;
        t.error = if offline { NO_CONNECTION } else { HEARTH_BUSY }.into();
        self.unchecked(t.id);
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
                // Named as the web names a kept copy, beside the folder's
                // entries the device knows.
                let (dir, name) = split(&t.remote);
                let taken = self.store.names_in(&dir)?;
                t.remote = hearth_core_store::join(&dir, &keep_both_name(&name, taken.iter().map(String::as_str)));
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

    /// Stops a transfer for good; a handed-over file goes with it, never
    /// anything on Hearth but the chunks of an upload not finished
    /// ([`Transfers::drop_cancelled`]). Its steps out with the platform
    /// are taken back: an answer that still comes is of no step.
    pub fn cancel(&self, id: i64) -> Result<(), Error> {
        // First, so a sender that meets a file gone finds it stopped.
        self.store.cancel_transfer(id)?;
        let t = self.store.transfer(id)?.ok_or(Error::NotFound)?;
        if t.state == TransferState::Done {
            return Ok(());
        }
        self.take_steps_back(&t)?;
        self.remove_files(&t);
        self.ended(id)
    }

    /// Has Hearth drop the chunks of uploads the person stopped (it would
    /// keep them a day). Out of reach, they are asked for again next time.
    pub async fn drop_cancelled(&self, api: &Client) -> Result<(), Error> {
        for (id, upload) in self.store.uploads_to_drop()? {
            match api.uploads_abort(&upload).await {
                Err(ApiError::Offline) => return Ok(()),
                Err(ApiError::SignedOut) => return Err(Error::SignedOut),
                Err(ApiError::Wiped) => return Err(Error::Wiped),
                Err(ApiError::Api { status, .. }) if status >= 500 || status == 429 => return Ok(()),
                // Dropped, or Hearth knows it no longer.
                _ => self.store.upload_dropped(id)?,
            }
        }
        Ok(())
    }

    /// What a transfer that ended leaves on the device: an upload's
    /// handed-over file, with the folder made for it alone; a download's
    /// part file.
    fn remove_files(&self, t: &Transfer) {
        let local = Path::new(&t.local);
        if t.kind == TransferKind::Download {
            let _ = std::fs::remove_file(part_file(local));
        } else if t.owned {
            let _ = std::fs::remove_file(local);
            let staging = self.dir.join("staging");
            if let Some(folder) = local.parent()
                && folder != staging
                && folder.starts_with(&staging)
            {
                // Only when empty.
                let _ = std::fs::remove_dir(folder);
            }
        }
    }

    /// Whether `part` of an upload needs a file that is no longer on the
    /// device: the upload has failed then, in plain words. (One such row
    /// kept every other transfer from the platform, too.)
    fn file_missing(&self, t: &Transfer, part: Part) -> Result<bool, Error> {
        let needed = matches!(part, Part::Put | Part::Start | Part::Chunk(_));
        if !needed || !matches!(Path::new(&t.local).try_exists(), Ok(false)) {
            return Ok(false);
        }
        self.store.save_transfer(&Transfer { state: TransferState::Failed, error: MISSING.into(), ..t.clone() })?;
        Ok(true)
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

    /// Gives back what a process that is gone still held: one that was
    /// killed gave nothing back, and a run within its lease found nothing
    /// to do and ended, leaving the upload standing. Only where the app is
    /// a single process and hands no steps to the platform (Android).
    pub fn take_over(&self) -> Result<(), Error> {
        Ok(self.store.release_transfers()?)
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

    /// Tells `progress` a transfer's bytes moved, with its speed.
    fn tell(&self, progress: &Progress, id: i64, done: i64, size: i64) {
        let per_second = self.meters.lock().unwrap_or_else(|e| e.into_inner()).entry(id).or_default().add(done);
        progress(&Moving { transfer: id, done, size, per_second });
    }

    /// A transfer ended (done or cancelled): what was kept for it goes.
    fn ended(&self, id: i64) -> Result<(), Error> {
        self.store.forget_chunks(id)?;
        self.unchecked(id);
        self.meters.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
        Ok(())
    }

    fn checked(&self, id: i64) -> bool {
        self.checked.lock().unwrap_or_else(|e| e.into_inner()).contains(&id)
    }

    fn unchecked(&self, id: i64) {
        self.checked.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
    }

    /// The step a transfer is at. A chunked upload of build 15 and before
    /// counted its chunks in `next_chunk`: those chunks are recorded as
    /// confirmed first (Hearth is asked anyway before going on).
    fn part_of(&self, t: &Transfer) -> Result<Part, Error> {
        if t.kind == TransferKind::Download {
            return Ok(Part::Get);
        }
        if t.size <= CHUNK {
            return Ok(Part::Put);
        }
        if t.upload_id.is_empty() || t.next_chunk == 0 {
            return Ok(Part::Start);
        }
        if t.next_chunk > 1 && self.store.confirmed_chunks(t.id)?.is_empty() {
            for n in 1..t.next_chunk.min(chunk_count(t.size) + 1) {
                self.store.chunk_confirmed(t.id, n)?;
            }
        }
        Ok(match self.missing_chunks(t)?.first() {
            Some(&n) => Part::Chunk(n),
            None => Part::Finish,
        })
    }

    /// The chunks Hearth has not confirmed, in order.
    fn missing_chunks(&self, t: &Transfer) -> Result<Vec<i64>, Error> {
        let have: HashSet<i64> = self.store.confirmed_chunks(t.id)?.into_iter().collect();
        Ok((1..=chunk_count(t.size)).filter(|n| !have.contains(n)).collect())
    }

    /// The bytes of the chunks Hearth confirmed.
    fn confirmed_bytes(&self, t: &Transfer) -> Result<i64, Error> {
        Ok(self.store.confirmed_chunks(t.id)?.into_iter().map(|n| chunk_range(t.size, n).1).sum())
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
        api.files_upload_request(Some(&t.remote), None, None, Some(t.overwrite || cond.is_some()), cond.as_deref())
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
    /// A chunk (1-based); for the core's own sender, the chunks still
    /// missing, from this one.
    Chunk(i64),
    Finish,
    /// A range of a large download (1-based, as chunks), sent by the
    /// platform.
    Range(i64),
}

impl Part {
    fn name(self) -> &'static str {
        match self {
            Part::Get => "get",
            Part::Put => "put",
            Part::Start => "start",
            Part::Chunk(_) => "chunk",
            Part::Finish => "finish",
            Part::Range(_) => "range",
        }
    }
}

/// The chunks of an upload of `size` bytes.
fn chunk_count(size: i64) -> i64 {
    (size + CHUNK - 1) / CHUNK
}

/// Why a ranged download stopped fetching ranges.
enum RangeStop {
    /// Offline, refused, Hearth unwell: the answer, applied as a Get's.
    Refused(RawAnswer),
    /// The file changed on Hearth: its new ETag and size.
    Changed { etag: String, size: i64 },
    /// Hearth sent the whole file for a range: it takes none.
    NoRanges,
}

/// Removes a file when dropped (a range's saved answer, whatever came of it).
struct RemoveOnDrop(Option<PathBuf>);

impl Drop for RemoveOnDrop {
    fn drop(&mut self) {
        if let Some(f) = &self.0 {
            let _ = std::fs::remove_file(f);
        }
    }
}

/// `from`'s bytes written into `to` at `offset` (a range into its place).
fn copy_into(from: &Path, to: &Path, offset: u64) -> Result<(), Error> {
    use std::io::{Seek, SeekFrom};
    let local = |e: std::io::Error| Error::Local(format!("{}: {e}", to.display()));
    let mut src = std::fs::File::open(from).map_err(|e| Error::Local(format!("{}: {e}", from.display())))?;
    let mut dst = std::fs::OpenOptions::new().write(true).open(to).map_err(local)?;
    dst.seek(SeekFrom::Start(offset)).map_err(local)?;
    std::io::copy(&mut src, &mut dst).map_err(local)?;
    Ok(())
}

/// Chunk n's (1-based) offset and length.
fn chunk_range(size: i64, n: i64) -> (i64, i64) {
    let off = (n - 1) * CHUNK;
    (off, CHUNK.min(size - off))
}

/// Hearth's code for a refusal (`upload_incomplete`, ...), empty for none.
fn refusal_code(a: &RawAnswer) -> String {
    match a.refusal() {
        Some(ApiError::Api { code, .. }) => code,
        _ => String::new(),
    }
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

/// The transfers one round of [`Transfers::run`] holds. Given back when the
/// round ends, and also when the run is dropped in the middle of it (the
/// platform ended the work): held on, they were never tried again until
/// the app was started anew.
struct Claims<'a> {
    of: &'a Transfers,
    ids: Vec<i64>,
}

impl Claims<'_> {
    /// Gives every one back; the first error, if any.
    fn give_back(&mut self) -> Result<(), Error> {
        let mut all = Ok(());
        for id in self.ids.drain(..) {
            all = all.and(self.of.unclaim(id));
        }
        all
    }
}

impl Drop for Claims<'_> {
    fn drop(&mut self) {
        // Nobody is left to hear of an error; the lease runs out by itself.
        let _ = self.give_back();
    }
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
