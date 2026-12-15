//! Copies, and Hearth's trash: what was deleted, put back where it was
//! or deleted for good.
//!
//! All of it needs Hearth: a copy is made there (its bytes never pass
//! through the device), and the trash is Hearth's alone, so nothing is
//! queued and nothing is kept on the device; with no network each call
//! fails as offline and the screen says so.

use super::{Error, Files, entry, millis, normal};
use hearth_core_api::{Client, types};
use hearth_core_store::Entry;

/// One deleted file or folder in Hearth's trash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trashed {
    /// Its id in the trash (what restore and delete name).
    pub id: i64,
    /// Its name.
    pub name: String,
    /// Where it was.
    pub original_path: String,
    /// A folder (with everything that was in it).
    pub is_dir: bool,
    /// Bytes.
    pub size: i64,
    /// When it was deleted, Unix milliseconds.
    pub deleted_ms: i64,
    /// The type.
    pub mime: String,
}

impl Files {
    /// Copies `from` to `to` on Hearth (a name taken there is refused, as
    /// a move's is). The copy is in the cache at once.
    pub async fn copy_to(&self, api: &Client, from: &str, to: &str) -> Result<Entry, Error> {
        let body = types::TransferInputBody { from: normal(from), to: normal(to), overwrite: Some(false) };
        let made = entry(&api.files_copy(&body).await?);
        self.store.put_entry(&made)?;
        Ok(made)
    }

    /// The trash, as Hearth lists it (newest first).
    pub async fn trash(&self, api: &Client) -> Result<Vec<Trashed>, Error> {
        let items = api.trash().await?.items;
        Ok(items
            .into_iter()
            .map(|t| Trashed {
                id: t.id,
                name: t.name,
                original_path: t.original_path,
                is_dir: t.is_dir,
                size: t.size,
                deleted_ms: millis(&t.deleted_at),
                mime: t.mime,
            })
            .collect())
    }

    /// Puts a deleted item back where it was. It is in the cache at once.
    pub async fn trash_restore(&self, api: &Client, id: i64) -> Result<Entry, Error> {
        let back = entry(&api.trash_restore(id).await?);
        self.store.put_entry(&back)?;
        Ok(back)
    }

    /// Deletes one item of the trash for good.
    pub async fn trash_delete(&self, api: &Client, id: i64) -> Result<(), Error> {
        api.trash_delete(id).await?;
        Ok(())
    }

    /// Empties the trash.
    pub async fn trash_empty(&self, api: &Client) -> Result<(), Error> {
        api.trash_empty().await?;
        Ok(())
    }
}
