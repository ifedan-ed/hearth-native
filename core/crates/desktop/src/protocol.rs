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
//! Three parts are the desktop's asks and not in the service yet: the
//! `activity`, `transfers` and `stop` of a status report and the `limits`
//! request. A service that does not send them is read as having none
//! (`#[serde(default)]` on exactly those fields); a service that does not
//! know `limits` refuses it, and the app shows that.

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
    ApproveMassChange,
    /// The Hearth now answering at the address is the person's.
    ConfirmInstance,
    /// The folder now at the synced folder's place is the one to sync.
    ConfirmRoot,
    /// End the running service.
    Stop,
    /// The transfer rates (the desktop's ask 4; not in the service yet).
    Limits {
        /// Upload rate.
        up: Limit,
        /// Download rate.
        down: Limit,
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

/// Which guard stopped the service (hearth-sync's PauseReason, without
/// the large change, which the report carries in `mass_change`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum StopKind {
    /// The synced folder is missing or is not the one set up (an
    /// unplugged disk, a restored backup, a replaced folder).
    RootUnavailable,
    /// Hearth answered as another instance than the one set up.
    InstanceChanged,
    /// Signed out, the device removed, or the account disabled.
    SignedOut,
    /// Hearth refused this version of the service.
    ClientRefused,
    /// Hearth speaks no contract version the service speaks.
    ApiVersion,
    /// The disk is too full for the next download.
    DiskFull,
    /// Hearth lists no home mount for the account.
    NoHomeMount,
}

/// The one action a stop needs, as the app offers it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum StopAction {
    /// The folder now in place is the one to sync (`confirm_root`).
    ConfirmFolder,
    /// The Hearth answering now is the person's (`confirm_instance`).
    ConfirmServer,
    /// Connect the device again (sign out, then sign in).
    SignInAgain,
    /// A newer app and service are needed (the updates check).
    Update,
    /// The cause is outside the app (space freed, the account fixed on
    /// Hearth): ask the service to go on (`resume`).
    TryAgain,
}

impl StopKind {
    /// The one action this stop needs.
    pub fn action(self) -> StopAction {
        match self {
            StopKind::RootUnavailable => StopAction::ConfirmFolder,
            StopKind::InstanceChanged => StopAction::ConfirmServer,
            StopKind::SignedOut => StopAction::SignInAgain,
            StopKind::ClientRefused | StopKind::ApiVersion => StopAction::Update,
            StopKind::DiskFull | StopKind::NoHomeMount => StopAction::TryAgain,
        }
    }
}

/// The action for a report's stop: its kind's, or Try again when the
/// service does not say which guard it was (a service before ask 7):
/// `resume` is the protocol's own "try again after a stop whose cause was
/// fixed", and a guard whose cause is still there stops it again.
pub fn stop_action(stop: Option<StopKind>) -> StopAction {
    stop.map_or(StopAction::TryAgain, StopKind::action)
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
    /// Out of how many in the mount.
    pub total: u64,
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
    /// Which guard stopped it, when `state` is `stopped` (the desktop's
    /// ask 7: the engine's PauseReason as a word, so the app offers the
    /// one action it needs without reading the sentence; absent from a
    /// service without it, read as none).
    #[serde(default)]
    pub stop: Option<StopKind>,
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
    /// Entries in the holding area ("removed by sync").
    pub held: u64,
    /// Items the ignore rules keep out.
    pub ignored: u64,
    /// Large changes that wait for the person.
    pub mass_change: Vec<MassChangeLine>,
    /// Folders chosen as not synced that neither side has yet.
    pub exclude_pending: Vec<String>,
    /// Finished operations, newest first (ask 3: absent from a service
    /// without it, read as none).
    #[serde(default)]
    pub activity: Vec<ActivityLine>,
    /// Transfers in progress (ask 3: absent from a service without it,
    /// read as none).
    #[serde(default)]
    pub transfers: Vec<TransferLine>,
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
        /// The device's id.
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
