//! The sync service's control protocol: what the app asks a running
//! service and what it answers, one line of JSON each way.
//!
//! These types are the ones hearth-sync's host writes (crates/cli,
//! control.rs and status.rs, in projects/hearth-sync), field for field,
//! so the app reads the real service's lines unchanged. The contract test
//! (tests/protocol.rs) reads lines in exactly that form. When hearth-sync
//! publishes the protocol as a crate of its own (docs/plans/desktop.md,
//! section 5, ask 6), this module becomes a re-export of it.
//!
//! The service the apps run is the hearth-sync build pinned with them
//! (desktop/HEARTH_SYNC_REV). Three lists of the status, `originals`,
//! `activity` and `transfers`, are read as empty when a
//! service from before them answers (an app updated while its service
//! still runs the older program), as the service's own `status` reads
//! them; the `Option` fields read as none the same way.

use serde::{Deserialize, Serialize};

/// What the app asks of the running service.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum Request {
    /// What it is doing, what is not synced and why.
    Status,
    /// Stop syncing until `Resume`; kept across restarts.
    Pause,
    /// Sync again; also "try again" after a stop whose cause was fixed.
    Resume,
    /// The folders that can be chosen, with their state.
    Folders,
    /// Do not sync this folder.
    Exclude {
        /// The folder, names joined by `/`, from the synced folder.
        path: String,
    },
    /// Sync this folder again.
    Include {
        /// The folder, names joined by `/`, from the synced folder.
        path: String,
    },
    /// Let the large removal or overwrite that waits go on.
    ApproveMassChange {
        /// The `mass_change_token` of the report that was shown: the
        /// service refuses when another question waits by then.
        token: Option<u64>,
    },
    /// Keep the files the large removal that waits would take: they are
    /// put back where they were removed.
    KeepMassChange {
        /// The `mass_change_token` of the report that was shown: the
        /// service refuses when another question waits by then.
        token: Option<u64>,
    },
    /// The Hearth now answering at the address is the person's.
    ConfirmInstance,
    /// The folder now at the synced folder's place is the one to sync.
    ConfirmRoot,
    /// End the running service.
    Stop,
    /// Set the transfer rates; the service answers what is in force.
    Limits {
        /// Upload rate.
        upload: LimitChange,
        /// Download rate.
        download: LimitChange,
    },
}

/// A transfer rate: none, or at most so many KiB a second.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum Limit {
    /// As fast as the line allows.
    None,
    /// At most this many KiB a second (never 0: that is `None` spelt
    /// differently, and refused by `Limit::rate`).
    Rate {
        /// KiB a second.
        kib_per_second: u32,
    },
}

impl Limit {
    /// A rate limit; `None` for 0, which would stop transfers altogether
    /// rather than limit them (Pause is the control for that).
    pub fn rate(kib_per_second: u32) -> Option<Limit> {
        (kib_per_second > 0).then_some(Limit::Rate { kib_per_second })
    }
}

/// One rate in a `limits` request, as the service reads it: left as it
/// is, no limit, or this many KiB a second.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LimitChange {
    /// Left as it is.
    Keep,
    /// No limit.
    Off,
    /// This many KiB a second (above 0).
    To(u64),
}

impl From<Limit> for LimitChange {
    fn from(limit: Limit) -> LimitChange {
        match limit {
            Limit::None => LimitChange::Off,
            Limit::Rate { kib_per_second } => LimitChange::To(u64::from(kib_per_second)),
        }
    }
}

/// The running service's answer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "reply", rename_all = "snake_case")]
pub enum Reply {
    /// Done, with the service's sentence.
    Done {
        /// What was done.
        text: String,
    },
    /// The status.
    Status(Box<StatusReport>),
    /// The folders.
    Folders {
        /// One line per folder.
        folders: Vec<FolderLine>,
    },
    /// Refused, with the reason.
    Refused {
        /// Why.
        text: String,
    },
}

/// A conflict copy the service made and the file both versions wanted to
/// be, where the service knows it (by its own record, not by the name).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct OriginalLine {
    /// The copy, as in the report's `conflicts`.
    pub copy: String,
    /// The original, from the synced folder.
    pub original: String,
}

/// What the running service is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum State {
    /// Before the first full start (reaching Hearth, checking the folder).
    Starting,
    /// Changes are being read or made.
    Syncing,
    /// Nothing left to do as far as anyone knows.
    UpToDate,
    /// The person paused it.
    PausedByYou,
    /// Hearth cannot be reached, or answers "later"; trying again.
    Offline,
    /// A guard stopped it; the report's `stopped` says which.
    Stopped,
}

/// Which guard stopped the service: the engine's `StopReason`
/// (hearth-sync's crates/core/src/failure.rs), by name, so the app offers
/// the one action each needs (the desktop's ask 7; [`crate::tray::stop_action`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum StopKind {
    /// Hearth answered 401, or the account is disabled.
    SignedOut,
    /// Hearth refuses this client (403 `client_refused`).
    ClientRefused,
    /// Hearth no longer speaks this service's sync API.
    ApiVersion,
    /// Another Hearth answers at the address.
    InstanceChanged,
    /// The synced folder is missing or was replaced.
    RootUnavailable,
    /// A large removal waits for the person (the report's `mass_change`).
    MassChange,
    /// Hearth refuses the device's rights on the folder (403 `forbidden`
    /// on the feed).
    Forbidden,
    /// The engine's own temporary folder in the synced folder cannot be
    /// read.
    TempFolderUnreadable,
    /// The synced folder is on another kind of volume than when it was
    /// set up.
    VolumeChanged,
    /// A kind this app does not know (a newer service): shown with the
    /// service's own words and Try Again, never a report that cannot be
    /// read.
    #[serde(other)]
    Other,
}

/// One item that is not synced, with the reason.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ProblemLine {
    /// The item, from the synced folder.
    pub path: String,
    /// What kind of item it is.
    pub kind: String,
    /// Why it is not synced.
    pub reason: String,
}

/// One mount: the person's own files, a share, a team folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct MountLine {
    /// Hearth's id of the mount.
    pub id: String,
    /// Where it sits under the synced folder; empty for the person's own.
    pub path: String,
    /// Chosen to be synced.
    pub selected: bool,
    /// Caught up with Hearth.
    pub settled: bool,
}

/// One folder that can be chosen in selective sync.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct FolderLine {
    /// The folder, from the synced folder.
    pub path: String,
    /// `synced`, `not synced`, or `waiting` (chosen as not synced, on
    /// neither side yet): the service's words, read by
    /// [`FolderLine::choice`].
    pub state: String,
}

/// A folder's state in selective sync, from the service's word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum FolderChoice {
    /// Synced to this device.
    Synced,
    /// Left out.
    NotSynced,
    /// Chosen as left out, and on neither side yet.
    Waiting,
}

impl FolderLine {
    /// The state as a value; `None` for a word this app does not know
    /// (a newer service), which the app shows as the word itself.
    pub fn choice(&self) -> Option<FolderChoice> {
        match self.state.as_str() {
            "synced" => Some(FolderChoice::Synced),
            "not synced" => Some(FolderChoice::NotSynced),
            "waiting" => Some(FolderChoice::Waiting),
            _ => None,
        }
    }
}

/// A large removal or overwrite that waits for the person's word.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct MassChangeLine {
    /// The mount it is in.
    pub mount: String,
    /// `this device` or `Hearth`: where files would be removed or
    /// overwritten.
    pub side: String,
    /// How many items.
    pub count: u64,
    /// A few of their paths.
    pub examples: Vec<String>,
}

/// One finished operation (the desktop's ask 3; not in the service yet).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct ActivityLine {
    /// The item, from the synced folder.
    pub path: String,
    /// What happened to it.
    pub kind: ActivityKind,
    /// When it finished, in seconds since 1970 (UTC).
    pub at: i64,
}

/// What a finished operation did.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum ActivityKind {
    /// Sent to Hearth.
    Uploaded,
    /// Fetched from Hearth.
    Downloaded,
    /// Removed (into the holding area or Hearth's trash).
    Removed,
    /// Renamed or moved.
    Moved,
    /// A conflict copy was made.
    Conflict,
}

/// One transfer in progress (the desktop's ask 3; not in the service yet).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct TransferLine {
    /// The item, from the synced folder.
    pub path: String,
    /// Which way it goes.
    pub direction: Direction,
    /// Bytes moved so far.
    pub done: u64,
    /// The file's size.
    pub size: u64,
}

/// Which way a transfer goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum Direction {
    /// To Hearth.
    Up,
    /// From Hearth.
    Down,
}

/// Everything a status ask answers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct StatusReport {
    /// What it is doing.
    pub state: State,
    /// Why it stopped and what to do, when `state` is `stopped`.
    pub stopped: Option<String>,
    /// Which guard stopped it, with `stopped`.
    pub stop_kind: Option<StopKind>,
    /// Whether the synced folder is watched (else the periodic scan finds
    /// changes).
    pub watching: bool,
    /// The server's address.
    pub server: String,
    /// The synced folder.
    pub root: String,
    /// The device's name.
    pub device: String,
    /// Whose files these are.
    pub user: String,
    /// Files synced.
    pub files: u64,
    /// Folders synced.
    pub folders: u64,
    /// Operations in flight.
    pub in_flight: u64,
    /// The mounts.
    pub mounts: Vec<MountLine>,
    /// Items not synced, with the reasons.
    pub problems: Vec<ProblemLine>,
    /// Conflict copies made so far, from the synced folder.
    pub conflicts: Vec<String>,
    /// The originals of the copies this device made, where both are here;
    /// none for a copy that came from another device, and none from a
    /// service from before this list.
    #[serde(default)]
    pub originals: Vec<OriginalLine>,
    /// What the service keeps in the synced folder's
    /// `.hearthsync/recovered/` until the person takes it: files a crash
    /// left, and the old folder of a share that was given again.
    pub recovered: u64,
    /// Items the ignore rules keep out.
    pub ignored: u64,
    /// Large changes that wait for the person.
    pub mass_change: Vec<MassChangeLine>,
    /// Which question those are, for the answer to name; none when nothing
    /// waits, and from a service from before it.
    #[serde(default)]
    pub mass_change_token: Option<u64>,
    /// With a waiting large removal: the files removed already since sync
    /// last rested, counted with those above.
    pub mass_removed_before: u64,
    /// Folders chosen as not synced that neither side has yet.
    pub exclude_pending: Vec<String>,
    /// Finished operations since the service started, newest first. A
    /// service from before these lists sends neither; read as none, as
    /// the service's own `status` reads it (hearth-sync's review of
    /// 2026-12-15, finding 1): an app updated before its running service
    /// restarts still reads it.
    #[serde(default)]
    pub activity: Vec<ActivityLine>,
    /// Transfers in progress, with the bytes the engine recorded (none
    /// from an older service, as above).
    #[serde(default)]
    pub transfers: Vec<TransferLine>,
    /// The upload limit in force, KiB a second; none: no limit.
    pub upload_kib: Option<u64>,
    /// The download limit in force.
    pub download_kib: Option<u64>,
}

impl StatusReport {
    /// The folder (from the synced one) that holds what was recovered;
    /// none when there is nothing in it.
    pub fn recovered_folder(&self) -> Option<&'static str> {
        (self.recovered > 0).then_some(".hearthsync/recovered")
    }
}

/// One line of the service's `connect --events` output (the desktop's
/// ask 1): the device grant as it goes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum ConnectEvent {
    /// The grant started: the page to open (and to show as a QR code),
    /// a code to type there when the server gives one.
    Grant {
        /// Hearth's "Connect a device" page.
        verify_url: String,
        /// A code grant's code; empty for an approval in the browser.
        code: String,
        /// Seconds the grant lives.
        expires_in: u64,
    },
    /// Allowed: the device is connected and its token kept.
    Connected {
        /// The username the device was connected as.
        user: String,
        /// The device's name as Hearth keeps it (shown in its device list and in conflict copies' names).
        device: String,
    },
    /// The person pressed Cancel on Hearth's page.
    Denied,
    /// Nobody answered in time.
    Expired,
    /// Anything else, with the service's reason (not a Hearth, no
    /// network, the folder refused).
    Failed {
        /// Why.
        text: String,
    },
}

impl ConnectEvent {
    /// Whether this event ends the grant.
    pub fn is_final(&self) -> bool {
        !matches!(self, ConnectEvent::Grant { .. })
    }
}
