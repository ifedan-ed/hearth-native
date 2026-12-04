//! The shelf and the shelves: read from the store at once, brought up to
//! date from Hearth (reader-library, reader-shelves), changed on Hearth
//! and then on the device.
//!
//! Each file of the shelf is also kept as a row of the files list
//! [`FILES_LIST`], so Files' own machinery (covers as thumbnails, the
//! file's bytes for the reader, keeping it offline) knows the file even
//! when its folder was never opened.

use crate::Error;
use hearth_core_api::{Client, types};
use hearth_core_store::{Entry, ListRow, ReaderItem, ReaderShelf, Store};
use std::sync::Arc;

/// The files list that holds the shelf's files for Files' machinery.
pub const FILES_LIST: &str = "reader";

/// How many files Continue reading shows (the web's CONTINUE).
pub const CONTINUE: usize = 4;

/// A book counts as finished from this percent on (the web's rule for
/// Continue reading).
const FINISHED: f64 = 99.5;

/// The Library and reader of one account, over its store.
pub struct Reader {
    pub(crate) store: Arc<Store>,
}

impl Reader {
    /// The account's Library, over its store.
    pub fn new(store: Arc<Store>) -> Self {
        Reader { store }
    }

    /// Whether Hearth's Library was ever read on this device (an empty
    /// shelf then says "nothing read yet", not "loading").
    pub fn listed(&self) -> Result<bool, Error> {
        Ok(self.store.reader_listed()?)
    }

    /// The shelf, in Hearth's order (latest opened first).
    pub fn items(&self) -> Result<Vec<ReaderItem>, Error> {
        Ok(self.store.reader_items()?)
    }

    /// One file of the shelf.
    pub fn item(&self, file_id: i64) -> Result<Option<ReaderItem>, Error> {
        Ok(self.store.reader_item(file_id)?)
    }

    /// Continue reading: the files read on last that are not finished,
    /// latest first, at most [`CONTINUE`].
    pub fn continue_reading(&self) -> Result<Vec<ReaderItem>, Error> {
        let mut going: Vec<ReaderItem> =
            self.items()?.into_iter().filter(|it| it.read_at > 0 && it.percent < FINISHED).collect();
        going.sort_by_key(|a| std::cmp::Reverse(a.read_at));
        going.truncate(CONTINUE);
        Ok(going)
    }

    /// The shelves, in Hearth's order.
    pub fn shelves(&self) -> Result<Vec<ReaderShelf>, Error> {
        Ok(self.store.reader_shelves()?)
    }

    /// Brings the shelf and shelves up to date: places saved offline go
    /// to Hearth first (so its percents are the device's), then both
    /// lists are read. Answers whether the shelf changed.
    pub async fn refresh(&self, api: &Client) -> Result<bool, Error> {
        self.send_places(api).await?;
        let (library, shelves) = tokio::join!(api.reader_library(), api.reader_shelves());
        let items: Vec<ReaderItem> = library?.items.iter().map(item_of).collect();
        let rows: Vec<ListRow> = items.iter().map(list_row).collect();
        self.store.replace_list(FILES_LIST, &rows)?;
        // A place saved on the device after Hearth's answer was made
        // stays the shelf's percent.
        let changed = self.store.reader_replace_items(&items)?;
        for p in self.store.reader_places_pending()? {
            self.store.reader_item_read(p.file_id, p.percent, p.at)?;
        }
        self.store.reader_replace_shelves(&shelves?.shelves.iter().map(shelf_of).collect::<Vec<_>>())?;
        Ok(changed)
    }

    /// Takes a file out of the Library (its highlights stay on Hearth for
    /// next time, as on the web).
    pub async fn forget(&self, api: &Client, file_id: i64) -> Result<(), Error> {
        api.reader_forget(file_id).await?;
        self.store.reader_forget(file_id)?;
        Ok(())
    }

    /// Puts a file on a shelf or takes it off.
    pub async fn shelve(&self, api: &Client, shelf: i64, file_id: i64, on: bool) -> Result<(), Error> {
        if on {
            api.reader_shelve(shelf, file_id).await?;
        } else {
            api.reader_unshelve(shelf, file_id).await?;
        }
        if let Some(it) = self.store.reader_item(file_id)? {
            let mut shelves: Vec<i64> = it.shelves.into_iter().filter(|&s| s != shelf).collect();
            if on {
                shelves.push(shelf);
            }
            self.store.reader_item_shelves(file_id, &shelves)?;
        }
        self.reload_shelves(api).await
    }

    /// Makes a shelf.
    pub async fn add_shelf(&self, api: &Client, name: &str) -> Result<ReaderShelf, Error> {
        let s = api.reader_shelf_add(&types::ReaderShelfNameInputBody { name: name.trim().into() }).await?;
        self.reload_shelves(api).await?;
        Ok(shelf_of(&s))
    }

    /// Renames a shelf.
    pub async fn rename_shelf(&self, api: &Client, shelf: i64, name: &str) -> Result<(), Error> {
        api.reader_shelf_rename(shelf, &types::ReaderShelfInputBody { name: name.trim().into() }).await?;
        self.reload_shelves(api).await
    }

    /// Removes a shelf (its files stay in the Library).
    pub async fn delete_shelf(&self, api: &Client, shelf: i64) -> Result<(), Error> {
        api.reader_shelf_delete(shelf).await?;
        for it in self.items()?.into_iter().filter(|it| it.shelves.contains(&shelf)) {
            let rest: Vec<i64> = it.shelves.into_iter().filter(|&s| s != shelf).collect();
            self.store.reader_item_shelves(it.file_id, &rest)?;
        }
        self.reload_shelves(api).await
    }

    /// The shelves read again (their counts change with every shelving).
    async fn reload_shelves(&self, api: &Client) -> Result<(), Error> {
        let shelves = api.reader_shelves().await?.shelves;
        self.store.reader_replace_shelves(&shelves.iter().map(shelf_of).collect::<Vec<_>>())?;
        Ok(())
    }
}

/// Hearth's Library row as the store keeps it.
pub(crate) fn item_of(it: &types::LibraryItem) -> ReaderItem {
    ReaderItem {
        file_id: it.file.id,
        path: it.file.path.clone(),
        name: it.file.name.clone(),
        etag: it.file.etag.clone(),
        mime: it.file.mime.clone(),
        size: it.file.size,
        kind: it.kind.clone(),
        title: it.title.clone(),
        author: it.author.clone().unwrap_or_default(),
        percent: it.percent,
        opened_at: millis(&it.opened_at),
        read_at: millis(&it.read_at),
        marks: it.marks,
        shelves: it.shelves.clone(),
    }
}

/// The shelf's file as a files-list row: a cover from Hearth's preview
/// (an EPUB's own cover, a PDF's first page; the web shows the same).
pub(crate) fn list_row(it: &ReaderItem) -> ListRow {
    ListRow {
        entry: Entry {
            id: it.file_id,
            path: it.path.clone(),
            parent: hearth_core_store::parent_of(&it.path),
            name: it.name.clone(),
            is_dir: false,
            size: it.size,
            mtime_ms: 0,
            etag: it.etag.clone(),
            mime: it.mime.clone(),
            favourite: false,
            shared: String::new(),
            has_preview: true,
            perms: 1,
        },
        owner: String::new(),
        role: String::new(),
        share_id: 0,
        at_ms: it.read_at.max(it.opened_at),
    }
}

fn shelf_of(s: &types::Shelf) -> ReaderShelf {
    ReaderShelf { id: s.id, name: s.name.clone(), files: s.files }
}

/// RFC 3339 to Unix milliseconds; 0 for Go's zero time ("0001-01-01...",
/// never read) or a time Hearth did not send.
pub(crate) fn millis(s: &str) -> i64 {
    time::OffsetDateTime::parse(s, &time::format_description::well_known::Rfc3339)
        .map(|t| (t.unix_timestamp_nanos() / 1_000_000) as i64)
        .unwrap_or(0)
        .max(0)
}
