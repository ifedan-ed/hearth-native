//! hearth-core-files: a person's files on the device.
//!
//! The apps read from the offline store at once (a folder's rows in
//! pages, a list's rows, the names found on the device) and ask this
//! crate to bring them up to date from Hearth; when what they show
//! changed, they are told and read again. Rows never cross to the app
//! whole: a folder of 50,000 entries is read a page at a time (plan 2.2).
//!
//! One module per job:
//!   - browse: folders listed again with Hearth's validator (If-None-Match,
//!     a 304 for an unchanged folder), names found on the device, and the
//!     store's change numbers for the system's file browsers;
//!   - changes: make, rename, move, delete, favourite; while Hearth cannot
//!     be reached they are applied to the cache at once and queued, then
//!     sent in order (refused ones stay until the person drops them);
//!   - live: the folders on screen listed again when the account's live
//!     connection hears of a change in files (or opens again);
//!   - lists: favourites, recent, shared with one and by one, a search on
//!     Hearth;
//!   - sharing: links and people with Hearth's roles (as the web's);
//!   - offline: opening a file (its copy on the device when current),
//!     keeping files and folders offline, catching up when online, and
//!     what a finished transfer means for the cache;
//!   - settings: the person's choices on the device (each list's sort,
//!     keeping files offline on Wi-Fi only) and removing every download;
//!   - thumbs: thumbnails in the size the app draws;
//!   - office: a new document made by Hearth (New's document, spreadsheet
//!     and presentation), the shared templates, a free name for a file
//!     brought in from another app;
//!   - typst: what a new Typst document starts from.
//!
//! N1 keeps folders current by listing them again (cheap with the
//! validator) rather than by following the sync feed: the feed's entries
//! carry no favourite, shared, preview or type, and a phone keeps only the
//! folders it has seen. The feed is N5's, for folder sync.

use hearth_core_api::{Error as ApiError, types};
use hearth_core_store::{Entry, Store};
use hearth_core_transfers::Transfers;
use std::path::PathBuf;
use std::sync::Arc;

mod browse;
mod changes;
mod lists;
mod live;
mod office;
mod offline;
mod settings;
mod sharing;
mod thumbs;
mod trash;
mod typst;

pub use lists::List;
pub use office::{OfficeKind, OfficeTemplate};
pub use offline::{OPENED_ROOM, Opened};
pub use settings::SortScope;
pub use sharing::{LinkChange, Recipient, RecipientKind, Role, SHARE, ShareInfo, perms_for, role_of};
pub use trash::Trashed;
pub use typst::{TypstTemplate, typst_file_name};

#[cfg(test)]
mod tests;

/// What can go wrong: the API's errors, the store's, a transfer's, or a
/// file on the device.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A call to Hearth failed.
    #[error(transparent)]
    Api(#[from] ApiError),
    /// The offline store failed.
    #[error(transparent)]
    Store(#[from] hearth_core_store::Error),
    /// The transfers failed.
    #[error(transparent)]
    Transfers(#[from] hearth_core_transfers::Error),
    /// Not in the cache (never listed, or gone).
    #[error("not on this device")]
    NotCached,
}

/// Files of one account.
pub struct Files {
    store: Arc<Store>,
    transfers: Arc<Transfers>,
    /// The account's folder: copies, thumbnails, staging.
    dir: PathBuf,
    /// Held while the queued changes are sent: one sender at a time, so
    /// two refreshes at once (the app's and the live connection's) never
    /// send a change twice.
    sending: tokio::sync::Mutex<()>,
}

impl Files {
    /// Files over an account's store, transfers and folder.
    pub fn new(store: Arc<Store>, transfers: Arc<Transfers>, dir: PathBuf) -> Self {
        Files { store, transfers, dir, sending: tokio::sync::Mutex::new(()) }
    }

    /// The store, for the readers the apps call directly.
    pub fn store(&self) -> &Store {
        &self.store
    }

    /// The store shared (Talk's rows live in the same file per account).
    pub fn shared_store(&self) -> Arc<Store> {
        self.store.clone()
    }

    /// The transfers.
    pub fn transfers(&self) -> &Transfers {
        &self.transfers
    }
}

/// `""` and `"/Docs/"` are `"/"` and `"/Docs"`: one key per folder.
pub fn normal(path: &str) -> String {
    let t = path.trim_end_matches('/');
    if t.is_empty() {
        "/".into()
    } else if t.starts_with('/') {
        t.into()
    } else {
        format!("/{t}")
    }
}

/// Hearth's item as a cache row.
pub(crate) fn entry(f: &types::FileItem) -> Entry {
    Entry {
        id: f.id,
        path: f.path.clone(),
        parent: hearth_core_store::parent_of(&f.path),
        name: f.name.clone(),
        is_dir: f.is_dir,
        size: f.size,
        mtime_ms: millis(&f.mtime),
        etag: f.etag.clone(),
        mime: f.mime.clone(),
        favourite: f.favourite,
        shared: f.shared.clone().unwrap_or_default(),
        has_preview: f.preview,
        perms: f.permissions,
    }
}

/// RFC 3339 to Unix milliseconds; 0 for a time Hearth did not send.
pub(crate) fn millis(s: &str) -> i64 {
    time::OffsetDateTime::parse(s, &time::format_description::well_known::Rfc3339)
        .map(|t| (t.unix_timestamp_nanos() / 1_000_000) as i64)
        .unwrap_or(0)
}
