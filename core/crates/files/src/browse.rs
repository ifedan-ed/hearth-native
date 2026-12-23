//! Folders from the cache, listed again from Hearth with its validator.

use super::{Error, Files, entry, normal};
use hearth_core_api::{Client, Conditional, Error as ApiError};
use hearth_core_store::{Changes, Entry, Folder, Sort, now_ms};

impl Files {
    /// Where Hearth has the file or folder `id` in the person's tree (a
    /// link by number: a notification's, a Copilot card's). None: gone, or
    /// not theirs to see. Offline, the device's own list answers.
    pub async fn path_by_id(&self, api: &Client, id: i64) -> Result<Option<String>, Error> {
        match api.files_by_id(id).await {
            Ok(item) => Ok(Some(entry(&item).path)),
            Err(ApiError::Api { status: 404, .. }) => Ok(None),
            Err(ApiError::Offline) => match self.store.entry_by_id(id)? {
                Some(e) => Ok(Some(e.path)),
                None => Err(ApiError::Offline.into()),
            },
            Err(e) => Err(e.into()),
        }
    }

    /// How many entries the cached folder has (0 if never listed).
    pub fn count(&self, path: &str) -> Result<u64, Error> {
        Ok(self.store.count(&normal(path))?)
    }

    /// A page of the cached folder in `sort`'s order.
    pub fn page(&self, path: &str, sort: &Sort, offset: u64, limit: u64) -> Result<Vec<Entry>, Error> {
        Ok(self.store.page(&normal(path), sort, offset, limit)?)
    }

    /// Whether the folder was ever listed (an empty folder is not "not
    /// loaded").
    pub fn listed(&self, path: &str) -> Result<bool, Error> {
        Ok(self.store.folder(&normal(path))?.is_some())
    }

    /// One cached entry.
    pub fn entry(&self, path: &str) -> Result<Option<Entry>, Error> {
        Ok(self.store.entry(&normal(path))?)
    }

    /// A file as the device knows it: its folder's row, else a list's
    /// (Home's Recent, the Library's shelf: files whose folder was never
    /// opened still show their picture, open and stay offline).
    pub(crate) fn known_entry(&self, path: &str) -> Result<Option<Entry>, Error> {
        match self.store.entry(path)? {
            Some(e) => Ok(Some(e)),
            None => Ok(self.store.listed_entry(path)?),
        }
    }

    /// Sends any changes made offline, then lists the folder on Hearth (a
    /// 304 when nothing changed since the last listing) and stores it. Copies of files that left go from the
    /// device; kept copies that are out of date are fetched again; files
    /// new in a kept folder are fetched. Answers whether what the app
    /// shows changed.
    pub async fn refresh(&self, api: &Client, path: &str) -> Result<bool, Error> {
        let path = normal(path);
        // Changes made offline go first: a listing taken before them would
        // put Hearth's older state over what the person did.
        if self.store.next_pending()?.is_some() {
            self.send_pending(api).await?;
        }
        let known = self.store.folder(&path)?;
        let validator = known.as_ref().map(|f| f.validator.clone()).filter(|v| !v.is_empty());
        let out = match api.files_list(Some(&path), validator.as_deref(), None).await? {
            Conditional::NotModified => {
                self.store.touch_folder(&path, now_ms())?;
                return Ok(false);
            }
            Conditional::Fresh { etag, body } => (etag, body),
        };
        let (validator, list) = out;
        let folder = Folder { id: list.folder.id, etag: list.folder.etag.clone(), listed_at_ms: now_ms(), validator };
        // Each of Hearth's items is dropped as its row is made, so a large
        // folder never holds both at once (the File Provider extension's
        // memory budget, plan 5.4).
        let children: Vec<Entry> = list.children.into_iter().map(|f| entry(&f)).collect();
        let listing = self.store.replace_folder(&path, &folder, &children)?;
        let mut moved = Vec::new();
        for gone in &listing.removed {
            // A file kept offline on its own may have moved: followed below.
            let own = self.store.pinned_by(&gone.path)?.as_deref() == Some(gone.path.as_str());
            if own && !gone.is_dir && gone.id != 0 {
                moved.push(gone.id);
            }
            self.forget_bytes(&gone.path)?;
        }
        self.keep_current(&path, &children)?;
        for id in moved {
            self.follow_moved(api, id).await?;
        }
        Ok(listing.changed)
    }

    /// Cached entries whose names have words starting with those of `q`
    /// (the `limit` best), in `sort`'s order.
    pub fn search_here(&self, q: &str, sort: &Sort, limit: u64) -> Result<Vec<Entry>, Error> {
        Ok(self.store.search(q, sort, limit)?)
    }

    /// What changed in the cache since change number `seq`.
    pub fn changes_since(&self, seq: i64, limit: u64) -> Result<Changes, Error> {
        Ok(self.store.changes_since(seq, limit)?)
    }
}
