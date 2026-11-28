//! hearth-core-files: a person's folders, from the cache first and then
//! from Hearth.
//!
//! The apps read a folder's rows from the offline store at once (count,
//! then pages in display order) and ask [`Files::refresh`] to list it
//! again; when the listing changed what is shown, the app is told and
//! reads its rows again. Rows never cross to the app whole: a folder of
//! 50,000 entries is read a page at a time (plan 2.2).
//!
//! In N1 the sync feed (/sync/changes) takes over keeping folders
//! current; this listing stays for a folder seen for the first time.

use hearth_core_api::{Client, Error as ApiError, types};
use hearth_core_store::{Entry, Folder, Store};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

/// What can go wrong: the API's errors or the store's.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A call to Hearth failed.
    #[error(transparent)]
    Api(#[from] ApiError),
    /// The offline store failed.
    #[error(transparent)]
    Store(#[from] hearth_core_store::Error),
}

/// Files of one account.
pub struct Files {
    store: Arc<Store>,
}

impl Files {
    /// Files over an account's store.
    pub fn new(store: Arc<Store>) -> Self {
        Files { store }
    }

    /// How many entries the cached folder has (0 if never listed).
    pub fn count(&self, path: &str) -> Result<u64, Error> {
        Ok(self.store.count(&normal(path))?)
    }

    /// A page of the cached folder, folders first, then by name.
    pub fn page(&self, path: &str, offset: u64, limit: u64) -> Result<Vec<Entry>, Error> {
        Ok(self.store.page(&normal(path), offset, limit)?)
    }

    /// Whether the folder was ever listed (an empty folder is not "not
    /// loaded").
    pub fn listed(&self, path: &str) -> Result<bool, Error> {
        Ok(self.store.folder(&normal(path))?.is_some())
    }

    /// Lists the folder on Hearth and stores it; answers whether what the
    /// app shows changed.
    pub async fn refresh(&self, api: &Client, path: &str) -> Result<bool, Error> {
        let path = normal(path);
        let out = api.files_list(Some(&path)).await?;
        let children: Vec<Entry> = out.children.iter().map(entry).collect();
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
        let folder = Folder { id: out.folder.id, etag: out.folder.etag.clone(), listed_at_ms: now };
        Ok(self.store.replace_folder(&path, &folder, &children)?)
    }
}

/// `""` and `"/Docs/"` are `"/"` and `"/Docs"`: one key per folder.
fn normal(path: &str) -> String {
    let t = path.trim_end_matches('/');
    if t.is_empty() {
        "/".into()
    } else if t.starts_with('/') {
        t.into()
    } else {
        format!("/{t}")
    }
}

fn entry(f: &types::FileItem) -> Entry {
    Entry {
        id: f.id,
        path: f.path.clone(),
        name: f.name.clone(),
        is_dir: f.is_dir,
        size: f.size,
        mtime_ms: millis(&f.mtime),
        etag: f.etag.clone(),
        mime: f.mime.clone(),
        favourite: f.favourite,
        shared: f.shared.clone().unwrap_or_default(),
        has_preview: f.preview,
    }
}

/// RFC 3339 to Unix milliseconds; 0 for a time Hearth did not send.
fn millis(s: &str) -> i64 {
    time::OffsetDateTime::parse(s, &time::format_description::well_known::Rfc3339)
        .map(|t| (t.unix_timestamp_nanos() / 1_000_000) as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests;
