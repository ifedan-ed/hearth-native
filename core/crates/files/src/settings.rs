//! The person's choices for Files on this device, kept in the account's
//! store: the sort of each kind of list, and whether files kept offline
//! download on Wi-Fi only. Also removing every download at once.
//!
//! Two sorts, not one: Recent is read newest first (that is what it is
//! for), every other list (folders, Favourites, Shared, Offline, a
//! search) by name; a person who changes one does not lose the other.

use super::{Error, Files};
use hearth_core_store::{Entry, Sort, SortKey};
use hearth_core_transfers::WIFI_ONLY;

/// Which lists a sort is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortScope {
    /// Folders, Favourites, Shared, Offline and the search.
    Files,
    /// Recent.
    Recent,
}

impl SortScope {
    /// Its settings row.
    fn setting(self) -> &'static str {
        match self {
            SortScope::Files => "sort-files",
            SortScope::Recent => "sort-recent",
        }
    }

    /// The sort before the person picks one: by name for Files (as the
    /// web opens), newest first for Recent.
    pub fn default_sort(self) -> Sort {
        match self {
            SortScope::Files => Sort::NAME,
            SortScope::Recent => Sort { key: SortKey::Modified, descending: true, folders_first: true },
        }
    }
}

impl Files {
    /// The sort the person chose for `scope` (its default until then).
    pub fn sort(&self, scope: SortScope) -> Result<Sort, Error> {
        let stored = self.store.setting(scope.setting())?;
        Ok(stored.as_deref().and_then(Sort::decode).unwrap_or(scope.default_sort()))
    }

    /// Keeps the person's sort for `scope`.
    pub fn set_sort(&self, scope: SortScope, sort: &Sort) -> Result<(), Error> {
        Ok(self.store.set_setting(scope.setting(), &sort.encode())?)
    }

    /// Files kept offline download on Wi-Fi only (off until chosen).
    pub fn wifi_only(&self) -> Result<bool, Error> {
        Ok(self.store.setting(WIFI_ONLY)?.as_deref() == Some("on"))
    }

    /// Sets [`Files::wifi_only`]; downloads held back by it are let go at
    /// the next run when it is turned off.
    pub fn set_wifi_only(&self, on: bool) -> Result<(), Error> {
        Ok(self.store.set_setting(WIFI_ONLY, if on { "on" } else { "off" })?)
    }

    /// What the person keeps offline (each pin in the cache), in `sort`'s
    /// order.
    pub fn kept_entries(&self, sort: &Sort) -> Result<Vec<Entry>, Error> {
        Ok(self.store.pinned_entries(sort)?)
    }

    /// Removes every download from the device: every pin, every copy (kept
    /// or opened) and the downloads queued to keep files. Answers the
    /// folders whose rows' marks changed. A copy an upload still reads (an
    /// edit made on the device, not on Hearth yet) stays until it is sent,
    /// as an opened copy: nothing unsent is lost.
    pub fn remove_all_downloads(&self) -> Result<Vec<String>, Error> {
        let mut dirs: Vec<String> = Vec::new();
        for (path, _) in self.store.pins()? {
            dirs.push(hearth_core_store::parent_of(&path));
        }
        self.store.unpin_all()?;
        self.store.cancel_queued_downloads("keep")?;
        for c in self.store.all_copies()? {
            let file = self.copy_file(&c);
            if self.store.upload_reads(&file.display().to_string())? {
                self.store.put_copy(&hearth_core_store::Copy { kept: false, ..c })?;
                continue;
            }
            let _ = std::fs::remove_file(file);
            self.store.remove_copy(&c.path)?;
            dirs.push(hearth_core_store::parent_of(&c.path));
        }
        dirs.sort();
        dirs.dedup();
        Ok(dirs)
    }
}
