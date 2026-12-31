//! The Files part of the interface: browsing, lists, changes, copies,
//! transfers, thumbnails and sharing, converted to records UniFFI carries.
//! The logic is hearth-core-files' and hearth-core-transfers'.

use super::{CoreError, Hearth};
use hearth_core_files::{self as files, List};
use hearth_core_store::{self as store, Entry};
use hearth_core_transfers::{self as transfers, Finished, Moving};
use std::path::PathBuf;
use std::time::Duration;

/// Whether a file's bytes are on the device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum OnDevice {
    /// No.
    No,
    /// A copy from opening it (removed first when room is short).
    Opened,
    /// Kept offline (pinned, or inside a pinned folder).
    Kept,
    /// Kept offline, its bytes not on the device yet: downloading, or
    /// waiting (for a network, or for Wi-Fi). How far a download is comes
    /// from the observer's `transfer_progress`, by the transfer's id.
    Fetching,
}

/// What rows are ordered by (hearth-core-store's SortKey).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SortKey {
    /// The name, without case.
    Name,
    /// The last change.
    Modified,
    /// Bytes.
    Size,
    /// The type (MIME), then the name.
    Kind,
}

/// One order of rows: the key, its direction, and folders first or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct FileSort {
    /// What is compared first.
    pub key: SortKey,
    /// Largest, newest or last first.
    pub descending: bool,
    /// Folders before files.
    pub folders_first: bool,
}

/// Which lists a remembered sort is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SortScope {
    /// Folders, Favourites, Shared, Offline and the search.
    Files,
    /// Recent (newest first until the person picks another).
    Recent,
}

impl FileSort {
    /// By name, A to Z, folders first (hearth-core-store's Sort::NAME).
    pub const BY_NAME: FileSort = FileSort { key: SortKey::Name, descending: false, folders_first: true };
}

impl From<FileSort> for store::Sort {
    fn from(s: FileSort) -> Self {
        let key = match s.key {
            SortKey::Name => store::SortKey::Name,
            SortKey::Modified => store::SortKey::Modified,
            SortKey::Size => store::SortKey::Size,
            SortKey::Kind => store::SortKey::Kind,
        };
        store::Sort { key, descending: s.descending, folders_first: s.folders_first }
    }
}

impl From<store::Sort> for FileSort {
    fn from(s: store::Sort) -> Self {
        let key = match s.key {
            store::SortKey::Name => SortKey::Name,
            store::SortKey::Modified => SortKey::Modified,
            store::SortKey::Size => SortKey::Size,
            store::SortKey::Kind => SortKey::Kind,
        };
        FileSort { key, descending: s.descending, folders_first: s.folders_first }
    }
}

impl From<SortScope> for files::SortScope {
    fn from(s: SortScope) -> Self {
        match s {
            SortScope::Files => files::SortScope::Files,
            SortScope::Recent => files::SortScope::Recent,
        }
    }
}

/// One file or folder.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FileEntry {
    /// Hearth's id (below zero: made on this device, not on Hearth yet).
    pub id: i64,
    /// Path in the person's tree.
    pub path: String,
    /// The folder that holds it (`/` at the top; empty for a share not in
    /// one's files).
    pub parent: String,
    /// Name.
    pub name: String,
    /// A folder.
    pub is_dir: bool,
    /// Bytes.
    pub size: i64,
    /// Last change, Unix milliseconds.
    pub mtime_ms: i64,
    /// Changes when the content does.
    pub etag: String,
    /// The type.
    pub mime: String,
    /// A favourite.
    pub favourite: bool,
    /// `""`, `"people"`, `"public"`.
    pub shared: String,
    /// Hearth has a preview.
    pub has_preview: bool,
    /// Rights: 1 read, 2 update, 4 create, 8 delete, 16 share.
    pub perms: i64,
    /// Its bytes on the device.
    pub on_device: OnDevice,
}

/// One deleted file or folder in Hearth's trash.
#[derive(Debug, Clone, uniffi::Record)]
pub struct TrashEntry {
    /// Its id in the trash (what restore and delete name).
    pub id: i64,
    /// Name.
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

/// A row of a list that is not a folder.
#[derive(Debug, Clone, uniffi::Record)]
pub struct ListEntry {
    /// The file or folder.
    pub entry: FileEntry,
    /// Shares: who shares it (with one), or with whom (by one), or a
    /// link's label.
    pub owner: String,
    /// Shares: `view`, `edit`, `custom`, `upload`.
    pub role: String,
    /// Shares: the share's id.
    pub share_id: i64,
    /// When shared, or changed (Unix milliseconds).
    pub at_ms: i64,
}

/// The lists.
#[derive(Debug, Clone, Copy, uniffi::Enum)]
pub enum FileList {
    /// Favourites.
    Favourites,
    /// Recent.
    Recent,
    /// Shared with one.
    SharedWithMe,
    /// Shared by one with people.
    SharedByMe,
    /// One's links.
    Links,
    /// The last search on Hearth.
    Search,
}

impl From<FileList> for List {
    fn from(l: FileList) -> Self {
        match l {
            FileList::Favourites => List::Favourites,
            FileList::Recent => List::Recent,
            FileList::SharedWithMe => List::SharedWithMe,
            FileList::SharedByMe => List::SharedByMe,
            FileList::Links => List::Links,
            FileList::Search => List::Search,
        }
    }
}

/// What changed in the cache since a change number.
#[derive(Debug, Clone, uniffi::Record)]
pub struct ChangesPage {
    /// Rows changed or added.
    pub updated: Vec<FileEntry>,
    /// Hearth ids that left.
    pub gone: Vec<i64>,
    /// The number to ask from next.
    pub seq: i64,
    /// Ask again for more.
    pub more: bool,
}

/// A change queued while Hearth could not be reached.
#[derive(Debug, Clone, uniffi::Record)]
pub struct PendingChange {
    /// Its place in the queue.
    pub n: i64,
    /// `mkdir`, `move`, `delete`, `favourite`.
    pub kind: String,
    /// The path.
    pub path: String,
    /// A move's destination.
    pub target: String,
    /// Hearth refused it (`error`): drop it to let it go.
    pub refused: bool,
    /// Hearth's words.
    pub error: String,
}

/// A file opened.
#[derive(Debug, Clone, uniffi::Record)]
pub struct OpenedFile {
    /// Its bytes on the device.
    pub local: String,
    /// Their etag.
    pub etag: String,
    /// Older than Hearth's (fetched while offline was impossible).
    pub stale: bool,
}

/// A transfer's kind.
#[derive(Debug, Clone, Copy, uniffi::Enum)]
pub enum TransferKind {
    /// To Hearth.
    Upload,
    /// From Hearth.
    Download,
}

/// A transfer's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum TransferState {
    /// Waiting or under way.
    Queued,
    /// Finished.
    Done,
    /// Failed (`error`); retry puts it back.
    Failed,
    /// Hearth's file changed (`error` = `changed`) or the name is taken
    /// (`exists`): keep both, replace or discard.
    Conflict,
    /// Stopped by the person.
    Cancelled,
}

/// One transfer.
#[derive(Debug, Clone, uniffi::Record)]
pub struct TransferInfo {
    /// Its id.
    pub id: i64,
    /// Upload or download.
    pub kind: TransferKind,
    /// The path on Hearth.
    pub remote: String,
    /// The file's name.
    pub name: String,
    /// Bytes in all.
    pub size: i64,
    /// Bytes done.
    pub done: i64,
    /// Where it stands.
    pub state: TransferState,
    /// Why it failed or conflicts.
    pub error: String,
    /// Downloads: `open`, `keep`, `save`.
    pub purpose: String,
}

/// How a conflict is settled.
#[derive(Debug, Clone, Copy, uniffi::Enum)]
pub enum Resolution {
    /// Keep both: the device's under a conflict copy's name.
    KeepBoth,
    /// Replace Hearth's file.
    Replace,
    /// Drop the device's.
    Discard,
}

/// A run of the transfers.
#[derive(Debug, Clone, uniffi::Record)]
pub struct TransfersRun {
    /// How many finished.
    pub finished: u32,
    /// Hearth could not be reached.
    pub offline: bool,
    /// Work is left (the budget ran out).
    pub more: bool,
    /// Transfers wait to be tried again (Hearth answered that it could
    /// not, say while it restarts): a sender that stops now must come back
    /// for them.
    pub waiting: bool,
}

/// A header.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Header {
    /// Name.
    pub name: String,
    /// Value.
    pub value: String,
}

/// A step for the platform's background transfer to send.
#[derive(Debug, Clone, uniffi::Record)]
pub struct TransferStep {
    /// Give it back with the answer.
    pub step: String,
    /// The transfer.
    pub transfer: i64,
    /// `GET`, `PUT`, `POST`.
    pub method: String,
    /// The address.
    pub url: String,
    /// Every header.
    pub headers: Vec<Header>,
    /// Send this file as the body (empty: no body).
    pub body_file: String,
    /// Write a 2xx answer's body here (empty: keep it in memory).
    pub save_to: String,
    /// Not started before this (Unix milliseconds; 0: now): a step tried
    /// again after Hearth or the network failed, which the platform starts
    /// by itself when the time comes (a background URLSession's
    /// earliestBeginDate).
    pub begin_at_ms: i64,
}

/// A share's role.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ShareRole {
    /// Can view.
    View,
    /// Can edit.
    Edit,
    /// Upload only (links to folders).
    Upload,
    /// A mix of rights from before the roles.
    Custom,
}

impl From<files::Role> for ShareRole {
    fn from(r: files::Role) -> Self {
        match r {
            files::Role::View => ShareRole::View,
            files::Role::Edit => ShareRole::Edit,
            files::Role::Upload => ShareRole::Upload,
            files::Role::Custom => ShareRole::Custom,
        }
    }
}

impl From<ShareRole> for files::Role {
    fn from(r: ShareRole) -> Self {
        match r {
            ShareRole::View => files::Role::View,
            ShareRole::Edit => files::Role::Edit,
            ShareRole::Upload => files::Role::Upload,
            ShareRole::Custom => files::Role::Custom,
        }
    }
}

/// The organisation's rules for links.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct LinkRules {
    /// Links may be made.
    pub allowed: bool,
    /// Every link needs a password.
    pub password: bool,
}

/// One share of a file or folder.
#[derive(Debug, Clone, uniffi::Record)]
pub struct ShareEntry {
    /// Hearth's id.
    pub id: i64,
    /// `user`, `group`, `team`, `link`, `email`, `remote`.
    pub kind: String,
    /// Whom with (a link: its label).
    pub with_name: String,
    /// The role.
    pub role: ShareRole,
    /// The bits.
    pub perms: i64,
    /// May share on.
    pub reshare: bool,
    /// A link's address.
    pub url: String,
    /// A link has a password.
    pub has_password: bool,
    /// A link's end (Unix milliseconds; 0: none).
    pub expires_ms: i64,
    /// Downloads through a link.
    pub downloads: i64,
    /// How many downloads a link allows (0: any number).
    pub download_limit: i64,
    /// A link's page offers no Download.
    pub hide_download: bool,
    /// One made it (and may change it).
    pub mine: bool,
}

/// What to change on a link; what is left out stays as it is.
#[derive(Debug, Clone, Default, uniffi::Record)]
pub struct LinkChange {
    /// A password (empty removes it).
    #[uniffi(default = None)]
    pub password: Option<String>,
    /// An end date (`YYYY-MM-DD`, or `none`).
    #[uniffi(default = None)]
    pub expires: Option<String>,
    /// How many downloads it allows (0: any number).
    #[uniffi(default = None)]
    pub download_limit: Option<i64>,
    /// Whether its page leaves Download out.
    #[uniffi(default = None)]
    pub hide_download: Option<bool>,
    /// Its label (empty: none).
    #[uniffi(default = None)]
    pub label: Option<String>,
}

impl From<LinkChange> for files::LinkChange {
    fn from(c: LinkChange) -> Self {
        files::LinkChange {
            password: c.password,
            expires: c.expires,
            download_limit: c.download_limit,
            hide_download: c.hide_download,
            label: c.label,
        }
    }
}

impl From<files::ShareInfo> for ShareEntry {
    fn from(s: files::ShareInfo) -> Self {
        ShareEntry {
            id: s.id,
            kind: s.kind,
            with_name: s.with_name,
            role: s.role.into(),
            perms: s.perms,
            reshare: s.perms & files::SHARE != 0,
            url: s.url,
            has_password: s.has_password,
            expires_ms: s.expires_ms,
            downloads: s.downloads,
            download_limit: s.download_limit,
            hide_download: s.hide_download,
            mine: s.mine,
        }
    }
}

impl From<ShareEntry> for files::ShareInfo {
    fn from(s: ShareEntry) -> Self {
        files::ShareInfo {
            id: s.id,
            kind: s.kind,
            with_name: s.with_name,
            role: s.role.into(),
            perms: s.perms,
            url: s.url,
            has_password: s.has_password,
            expires_ms: s.expires_ms,
            downloads: s.downloads,
            download_limit: s.download_limit,
            hide_download: s.hide_download,
            mine: s.mine,
        }
    }
}

/// Whom one may share with.
#[derive(Debug, Clone, Copy, uniffi::Enum)]
pub enum RecipientKind {
    /// A person.
    User,
    /// A group.
    Group,
    /// A team.
    Team,
    /// An email address.
    Guest,
    /// Someone on another server.
    Remote,
}

/// A recipient found.
#[derive(Debug, Clone, uniffi::Record)]
pub struct ShareRecipient {
    /// What it is.
    pub kind: RecipientKind,
    /// Hearth's id (0 for addresses).
    pub id: i64,
    /// Name or address.
    pub name: String,
    /// A second line.
    pub sub: String,
}

impl From<files::Recipient> for ShareRecipient {
    fn from(r: files::Recipient) -> Self {
        let kind = match r.kind {
            files::RecipientKind::User => RecipientKind::User,
            files::RecipientKind::Group => RecipientKind::Group,
            files::RecipientKind::Team => RecipientKind::Team,
            files::RecipientKind::Guest => RecipientKind::Guest,
            files::RecipientKind::Remote => RecipientKind::Remote,
        };
        ShareRecipient { kind, id: r.id, name: r.name, sub: r.sub }
    }
}

impl From<ShareRecipient> for files::Recipient {
    fn from(r: ShareRecipient) -> Self {
        let kind = match r.kind {
            RecipientKind::User => files::RecipientKind::User,
            RecipientKind::Group => files::RecipientKind::Group,
            RecipientKind::Team => files::RecipientKind::Team,
            RecipientKind::Guest => files::RecipientKind::Guest,
            RecipientKind::Remote => files::RecipientKind::Remote,
        };
        files::Recipient { kind, id: r.id, name: r.name, sub: r.sub }
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl Hearth {
    /// The cached folder's size (0 when never listed).
    pub fn folder_count(&self, path: String) -> Result<u64, CoreError> {
        Ok(self.files()?.count(&path)?)
    }

    /// Whether the folder was ever listed on this device.
    pub fn folder_listed(&self, path: String) -> Result<bool, CoreError> {
        Ok(self.files()?.listed(&path)?)
    }

    /// A page of the cached folder in `sort`'s order (the system's file
    /// browsers, which sort for themselves, ask by name).
    pub fn folder_page(
        &self,
        path: String,
        sort: FileSort,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<FileEntry>, CoreError> {
        let f = self.files()?;
        let rows = f.page(&path, &sort.into(), offset, limit)?;
        rows.into_iter().map(|e| row(&f, e)).collect()
    }

    /// Lists the folder on Hearth (a 304 when unchanged); the observer
    /// hears `folder_changed` when the rows changed. Answers whether they
    /// did.
    pub async fn refresh_folder(&self, path: String) -> Result<bool, CoreError> {
        let files = self.files()?;
        let r = files.refresh(&self.session.api(), &path).await.map_err(CoreError::from);
        let changed = self.signed_out_check(r)?;
        if changed {
            self.observer.folder_changed(files::normal(&path));
        }
        Ok(changed)
    }

    /// One cached entry by path.
    pub fn file_entry(&self, path: String) -> Result<Option<FileEntry>, CoreError> {
        let f = self.files()?;
        f.entry(&path)?.map(|e| row(&f, e)).transpose()
    }

    /// One cached entry by Hearth's id.
    pub fn file_entry_by_id(&self, id: i64) -> Result<Option<FileEntry>, CoreError> {
        let f = self.files()?;
        f.store().entry_by_id(id)?.map(|e| row(&f, e)).transpose()
    }

    /// The path of the file or folder `id` as Hearth has it now (a link by
    /// number); None when it is gone or not shared with the person.
    pub async fn file_path_by_id(&self, id: i64) -> Result<Option<String>, CoreError> {
        let files = self.files()?;
        let r = files.path_by_id(&self.session.api(), id).await.map_err(CoreError::from);
        self.signed_out_check(r)
    }

    /// Hearth's id of a listed folder (the top one too).
    pub fn folder_id(&self, path: String) -> Result<Option<i64>, CoreError> {
        Ok(self.files()?.store().folder_id(&files::normal(&path))?)
    }

    /// The path of a listed folder by its id (the top one too).
    pub fn folder_path(&self, id: i64) -> Result<Option<String>, CoreError> {
        Ok(self.files()?.store().folder_path(id)?)
    }

    /// The cache's last change number (for the system's file browsers).
    pub fn change_seq(&self) -> Result<i64, CoreError> {
        Ok(self.files()?.store().seq()?)
    }

    /// What changed in the cache since `seq`, at most `limit` rows.
    pub fn changes_since(&self, seq: i64, limit: u64) -> Result<ChangesPage, CoreError> {
        let f = self.files()?;
        let c = f.changes_since(seq, limit)?;
        Ok(ChangesPage {
            updated: c.updated.into_iter().map(|e| row(&f, e)).collect::<Result<_, _>>()?,
            gone: c.gone,
            seq: c.seq,
            more: c.more,
        })
    }

    /// Files and folders on the device whose names have words starting
    /// with those of `q`.
    pub fn search_here(&self, q: String, sort: FileSort, limit: u64) -> Result<Vec<FileEntry>, CoreError> {
        let f = self.files()?;
        f.search_here(&q, &sort.into(), limit)?.into_iter().map(|e| row(&f, e)).collect()
    }

    /// Finds by name on Hearth; the answer is the Search list.
    pub async fn search_hearth(&self, q: String) -> Result<bool, CoreError> {
        let f = self.files()?;
        let r = f.search_hearth(&self.session.api(), &q).await.map_err(CoreError::from);
        self.signed_out_check(r)
    }

    /// Whether the list was ever read on this device.
    pub fn list_known(&self, list: FileList) -> Result<bool, CoreError> {
        Ok(self.files()?.list_known(list.into())?)
    }

    /// How many rows the list has on the device.
    pub fn list_count(&self, list: FileList) -> Result<u64, CoreError> {
        Ok(self.files()?.list_count(list.into())?)
    }

    /// A page of a list, in `sort`'s order (None: Hearth's order, as
    /// Home's recent files are shown).
    pub fn list_page(
        &self,
        list: FileList,
        sort: Option<FileSort>,
        offset: u64,
        limit: u64,
    ) -> Result<Vec<ListEntry>, CoreError> {
        let f = self.files()?;
        let sort = sort.map(store::Sort::from);
        f.list_page(list.into(), sort.as_ref(), offset, limit)?
            .into_iter()
            .map(|r| {
                Ok(ListEntry {
                    entry: row(&f, r.entry)?,
                    owner: r.owner,
                    role: r.role,
                    share_id: r.share_id,
                    at_ms: r.at_ms,
                })
            })
            .collect()
    }

    /// Reads a list from Hearth. Answers whether it changed.
    pub async fn refresh_list(&self, list: FileList) -> Result<bool, CoreError> {
        let f = self.files()?;
        let r = f.refresh_list(&self.session.api(), list.into()).await.map_err(CoreError::from);
        self.signed_out_check(r)
    }

    /// Makes a folder.
    pub async fn make_folder(&self, dir: String, name: String) -> Result<FileEntry, CoreError> {
        let f = self.files()?;
        let r = f.mkdir(&self.session.api(), &dir, &name).await.map_err(CoreError::from);
        let e = self.signed_out_check(r)?;
        self.observer.folder_changed(e.parent.clone());
        row(&f, e)
    }

    /// Renames.
    pub async fn rename(&self, path: String, name: String) -> Result<(), CoreError> {
        let f = self.files()?;
        let r = f.rename(&self.session.api(), &path, &name).await.map_err(CoreError::from);
        self.signed_out_check(r)?;
        self.observer.folder_changed(store::parent_of(&files::normal(&path)));
        Ok(())
    }

    /// Moves `path` into the folder `dir`, keeping its name.
    pub async fn move_into(&self, path: String, dir: String) -> Result<(), CoreError> {
        let f = self.files()?;
        let from = files::normal(&path);
        let name = from.rsplit('/').next().unwrap_or_default().to_string();
        let to = store::join(&files::normal(&dir), &name);
        let r = f.move_to(&self.session.api(), &from, &to).await.map_err(CoreError::from);
        self.signed_out_check(r)?;
        self.observer.folder_changed(store::parent_of(&from));
        self.observer.folder_changed(files::normal(&dir));
        Ok(())
    }

    /// Copies `path` into the folder `dir` on Hearth, keeping its name; in
    /// its own folder the copy is named "<name> copy". Needs Hearth (a
    /// copy is not queued). Answers the copy.
    pub async fn copy_into(&self, path: String, dir: String) -> Result<FileEntry, CoreError> {
        let f = self.files()?;
        let from = files::normal(&path);
        let dir = files::normal(&dir);
        let name = from.rsplit('/').next().unwrap_or_default();
        let name = if store::parent_of(&from) == dir { copy_name(name) } else { name.to_string() };
        let r = f.copy_to(&self.session.api(), &from, &store::join(&dir, &name)).await.map_err(CoreError::from);
        let e = self.signed_out_check(r)?;
        self.observer.folder_changed(dir);
        row(&f, e)
    }

    /// Hearth's trash, newest first. Needs Hearth.
    pub async fn trash_items(&self) -> Result<Vec<TrashEntry>, CoreError> {
        let f = self.files()?;
        let r = f.trash(&self.session.api()).await.map_err(CoreError::from);
        Ok(self
            .signed_out_check(r)?
            .into_iter()
            .map(|t| TrashEntry {
                id: t.id,
                name: t.name,
                original_path: t.original_path,
                is_dir: t.is_dir,
                size: t.size,
                deleted_ms: t.deleted_ms,
                mime: t.mime,
            })
            .collect())
    }

    /// Puts a deleted item back where it was. Answers it.
    pub async fn trash_restore(&self, id: i64) -> Result<FileEntry, CoreError> {
        let f = self.files()?;
        let r = f.trash_restore(&self.session.api(), id).await.map_err(CoreError::from);
        let e = self.signed_out_check(r)?;
        self.observer.folder_changed(e.parent.clone());
        row(&f, e)
    }

    /// Deletes one item of the trash for good.
    pub async fn trash_delete(&self, id: i64) -> Result<(), CoreError> {
        let f = self.files()?;
        let r = f.trash_delete(&self.session.api(), id).await.map_err(CoreError::from);
        self.signed_out_check(r)
    }

    /// Empties the trash.
    pub async fn trash_empty(&self) -> Result<(), CoreError> {
        let f = self.files()?;
        let r = f.trash_empty(&self.session.api()).await.map_err(CoreError::from);
        self.signed_out_check(r)
    }

    /// Deletes to Hearth's trash.
    pub async fn delete(&self, path: String) -> Result<(), CoreError> {
        let f = self.files()?;
        let r = f.delete(&self.session.api(), &path).await.map_err(CoreError::from);
        self.signed_out_check(r)?;
        self.observer.folder_changed(store::parent_of(&files::normal(&path)));
        Ok(())
    }

    /// Marks or unmarks a favourite.
    pub async fn set_favourite(&self, path: String, on: bool) -> Result<(), CoreError> {
        let f = self.files()?;
        let r = f.favourite(&self.session.api(), &path, on).await.map_err(CoreError::from);
        self.signed_out_check(r)?;
        self.observer.folder_changed(store::parent_of(&files::normal(&path)));
        Ok(())
    }

    /// Changes queued while Hearth could not be reached.
    pub fn pending_changes(&self) -> Result<Vec<PendingChange>, CoreError> {
        Ok(self
            .files()?
            .pending()?
            .into_iter()
            .map(|p| {
                let (kind, path, target) = match p.op {
                    store::PendingOp::Mkdir { path } => ("mkdir", path, String::new()),
                    store::PendingOp::Move { from, to } => ("move", from, to),
                    store::PendingOp::Delete { path } => ("delete", path, String::new()),
                    store::PendingOp::Favourite { path, .. } => ("favourite", path, String::new()),
                };
                PendingChange { n: p.n, kind: kind.into(), path, target, refused: p.refused, error: p.error }
            })
            .collect())
    }

    /// Drops a queued change; the folders it touched are listed again.
    pub async fn drop_pending(&self, n: i64) -> Result<(), CoreError> {
        let f = self.files()?;
        let api = self.session.api();
        for dir in f.drop_pending(n)? {
            let r = f.refresh(&api, &dir).await.map_err(CoreError::from);
            if self.signed_out_check(r).unwrap_or(false) {
                self.observer.folder_changed(dir);
            }
        }
        Ok(())
    }

    /// Opens a file: its bytes on the device, fetched now when there is
    /// no current copy. Progress goes to the observer.
    pub async fn open_file(&self, path: String) -> Result<OpenedFile, CoreError> {
        let f = self.files()?;
        let obs = self.observer.clone();
        let r = f
            .open(&self.session.api(), &path, &move |m: &Moving| {
                obs.transfer_progress(m.transfer, m.done, m.size, m.per_second)
            })
            .await
            .map_err(CoreError::from);
        self.tell_notices(&f);
        let o = self.signed_out_check(r)?;
        Ok(OpenedFile { local: o.local.display().to_string(), etag: o.etag, stale: o.stale })
    }

    /// Keeps a file or folder offline, or lets it go. Fetching starts with
    /// `catch_up` (or the next transfer run, for a file).
    pub fn keep_offline(&self, path: String, on: bool) -> Result<(), CoreError> {
        let f = self.files()?;
        f.keep(&path, on)?;
        self.observer.folder_changed(store::parent_of(&files::normal(&path)));
        self.observer.transfers_changed();
        Ok(())
    }

    /// The pin keeping `path` offline: itself or a folder above (none).
    pub fn kept_by(&self, path: String) -> Result<Option<String>, CoreError> {
        Ok(self.files()?.kept_by(&path)?)
    }

    /// What the person keeps offline (each pin: a file, or a folder and
    /// everything below it) in `sort`'s order; pins whose entry left the
    /// cache are not listed.
    pub fn kept_items(&self, sort: FileSort) -> Result<Vec<FileEntry>, CoreError> {
        let f = self.files()?;
        f.kept_entries(&sort.into())?.into_iter().map(|e| row(&f, e)).collect()
    }

    /// The sort the person chose for `scope` on this device (its default
    /// until then: by name, folders first; Recent newest first).
    pub fn files_sort(&self, scope: SortScope) -> Result<FileSort, CoreError> {
        Ok(self.files()?.sort(scope.into())?.into())
    }

    /// Keeps the person's sort for `scope`.
    pub fn set_files_sort(&self, scope: SortScope, sort: FileSort) -> Result<(), CoreError> {
        Ok(self.files()?.set_sort(scope.into(), &sort.into())?)
    }

    /// Files kept offline download on Wi-Fi only.
    pub fn offline_wifi_only(&self) -> Result<bool, CoreError> {
        Ok(self.files()?.wifi_only()?)
    }

    /// Sets [`Hearth::offline_wifi_only`]. The observer hears
    /// `transfers_changed`, so the app runs the transfers it let go.
    pub fn set_offline_wifi_only(&self, on: bool) -> Result<(), CoreError> {
        self.files()?.set_wifi_only(on)?;
        self.observer.transfers_changed();
        Ok(())
    }

    /// The platform's word on the network: metered (mobile data, a
    /// hotspot) or not. While metered, and files are kept on Wi-Fi only,
    /// downloads keeping files offline wait; told again whenever it
    /// changes. Unmetered until told.
    pub fn set_metered(&self, metered: bool) {
        self.metered.store(metered, std::sync::atomic::Ordering::Relaxed);
        if let Ok(f) = self.files() {
            f.transfers().set_metered(metered);
        }
    }

    /// Removes every download from the device (kept and opened copies,
    /// every pin, the downloads queued to keep files); an edit not sent
    /// yet keeps its bytes until it is. The observer hears each folder
    /// whose marks changed.
    pub fn remove_all_downloads(&self) -> Result<(), CoreError> {
        let f = self.files()?;
        for dir in f.remove_all_downloads()? {
            self.observer.folder_changed(dir);
        }
        self.observer.transfers_changed();
        Ok(())
    }

    /// Bytes on the device: kept, then opened.
    pub fn copies_size(&self) -> Result<Vec<i64>, CoreError> {
        let (k, o) = self.files()?.copies_size()?;
        Ok(vec![k, o])
    }

    /// Brings the device up to date with Hearth: the changes made offline,
    /// kept folders listed again, then the transfers for `budget_ms`. The
    /// observer hears every folder that changed.
    pub async fn catch_up(&self, budget_ms: u64) -> Result<TransfersRun, CoreError> {
        let f = self.files()?;
        let r = f.catch_up(&self.session.api()).await.map_err(CoreError::from);
        for dir in self.signed_out_check(r)? {
            self.observer.folder_changed(dir);
        }
        self.observer.transfers_changed();
        self.run_transfers(budget_ms, None).await
    }

    /// The folder where the app puts a file it hands over to an upload.
    pub fn staging_dir(&self) -> Result<String, CoreError> {
        Ok(self.files()?.transfers().staging()?.display().to_string())
    }

    /// Queues an upload of `local` as `name` in `dir`. `owned`: the file
    /// is in the staging folder and goes when done. `replace`: over a file
    /// of that name; otherwise a taken name is a conflict.
    pub fn upload(
        &self,
        local: String,
        owned: bool,
        dir: String,
        name: String,
        replace: bool,
    ) -> Result<i64, CoreError> {
        let dest = store::join(&files::normal(&dir), &name);
        let id = self.files()?.transfers().upload(&PathBuf::from(local), owned, &dest, "", replace)?;
        self.observer.transfers_changed();
        Ok(id)
    }

    /// Queues an upload of `local` as `name` in `dir` that never replaces
    /// a file and never stops on a taken name: Hearth having one of that
    /// name, it goes beside it as "Name (2).ext" (the share sheet's
    /// files, which know nothing of the folder). `owned` as for `upload`.
    pub fn upload_new(&self, local: String, owned: bool, dir: String, name: String) -> Result<i64, CoreError> {
        let dest = store::join(&files::normal(&dir), &name);
        let id = self.files()?.transfers().upload_new(&PathBuf::from(local), owned, &dest)?;
        self.observer.transfers_changed();
        Ok(id)
    }

    /// Saves bytes written to a file by the system's file browser: they
    /// replace Hearth's file only if it is still the version they started
    /// from (a conflict otherwise).
    pub fn save_edit(&self, path: String, local: String) -> Result<i64, CoreError> {
        let id = self.files()?.save_edit(&path, &PathBuf::from(local))?;
        self.observer.transfers_changed();
        Ok(id)
    }

    /// Saves bytes the system's file browser wrote from an older version
    /// of the file than this device now holds: they never replace the
    /// newer version; the edit waits as a conflict to settle.
    pub fn save_older_edit(&self, path: String, local: String) -> Result<i64, CoreError> {
        let id = self.files()?.save_older_edit(&path, &PathBuf::from(local))?;
        self.observer.transfers_changed();
        Ok(id)
    }

    /// Queues a download of `path` into `dest` (a file the person picked).
    pub fn download_to(&self, path: String, dest: String) -> Result<i64, CoreError> {
        let f = self.files()?;
        let e = f.entry(&path)?.ok_or(CoreError::Internal { message: "not on this device".into() })?;
        let id = f.transfers().download(&e.path, &PathBuf::from(dest), e.size, &e.etag, "save")?;
        self.observer.transfers_changed();
        Ok(id)
    }

    /// Transfers to show: unfinished, and finished in the last minute.
    pub fn transfers(&self) -> Result<Vec<TransferInfo>, CoreError> {
        Ok(self.files()?.transfers().list()?.into_iter().map(transfer_info).collect())
    }

    /// Stops a transfer.
    pub fn cancel_transfer(&self, id: i64) -> Result<(), CoreError> {
        self.files()?.cancel(id)?;
        self.observer.transfers_changed();
        Ok(())
    }

    /// Tries a failed transfer again.
    pub fn retry_transfer(&self, id: i64) -> Result<(), CoreError> {
        self.files()?.transfers().retry(id)?;
        self.observer.transfers_changed();
        Ok(())
    }

    /// Settles a conflict.
    pub fn resolve_conflict(&self, id: i64, how: Resolution) -> Result<(), CoreError> {
        let how = match how {
            Resolution::KeepBoth => transfers::Resolution::KeepBoth,
            Resolution::Replace => transfers::Resolution::Replace,
            Resolution::Discard => transfers::Resolution::Discard,
        };
        self.files()?.resolve(id, how)?;
        self.observer.transfers_changed();
        Ok(())
    }

    /// Sends due transfers for about `budget_ms` (all, or `only` these).
    pub async fn run_transfers(&self, budget_ms: u64, only: Option<Vec<i64>>) -> Result<TransfersRun, CoreError> {
        let f = self.files()?;
        // One session for the whole run: it never goes on as the next's.
        let api = self.session.api();
        let obs = self.observer.clone();
        let progress = move |m: &Moving| obs.transfer_progress(m.transfer, m.done, m.size, m.per_second);
        let r = f
            .transfers()
            .run(&api, Duration::from_millis(budget_ms), only.as_deref(), &progress)
            .await
            .map_err(CoreError::from);
        self.tell_notices(&f);
        let report = self.signed_out_check(r)?;
        for fin in &report.finished {
            self.apply_finished(&f, fin)?;
        }
        // A download Hearth answered 404: its folder listed again, and the
        // download let go when the file left it.
        let gone = f.settle_gone(&api, false).await.map_err(CoreError::from);
        for dir in self.signed_out_check(gone)? {
            self.observer.folder_changed(dir);
        }
        // Uploads the person stopped: Hearth drops the chunks it has. Not
        // when one file is waited for (opened): that comes first.
        if only.is_none() && !report.offline {
            let dropped = f.transfers().drop_cancelled(&api).await.map_err(CoreError::from);
            self.signed_out_check(dropped)?;
        }
        if !report.finished.is_empty() || !report.changed.is_empty() || report.offline {
            self.observer.transfers_changed();
        }
        Ok(TransfersRun {
            finished: report.finished.len() as u32,
            offline: report.offline,
            more: report.more,
            waiting: report.waiting,
        })
    }

    /// Steps for the platform's background transfer, at most `max`.
    pub fn next_transfer_steps(&self, max: u32) -> Result<Vec<TransferStep>, CoreError> {
        let f = self.files()?;
        Ok(f.transfers()
            .next_steps(&self.session.api(), max as usize)?
            .into_iter()
            .map(|s| TransferStep {
                step: s.step,
                transfer: s.transfer,
                method: s.request.method,
                url: s.request.url,
                headers: s.request.headers.into_iter().map(|(name, value)| Header { name, value }).collect(),
                body_file: s.body_file.map(|p| p.display().to_string()).unwrap_or_default(),
                save_to: s.save_to.map(|p| p.display().to_string()).unwrap_or_default(),
                begin_at_ms: s.begin_at_ms,
            })
            .collect())
    }

    /// The platform's answer to a step (`status` 0: no answer, the network
    /// failed). `body`: the answer's body when it was not written to a file.
    pub fn transfer_step_done(
        &self,
        step: String,
        status: u16,
        headers: Vec<Header>,
        body: Vec<u8>,
    ) -> Result<(), CoreError> {
        let f = self.files()?;
        let answer = hearth_core_api::RawAnswer {
            status,
            headers: headers.into_iter().map(|h| (h.name.to_lowercase(), h.value)).collect(),
            body,
        };
        let r = f.transfers().step_done(&step, &answer).map_err(CoreError::from);
        self.tell_notices(&f);
        if let Some(fin) = self.signed_out_check(r)? {
            self.apply_finished(&f, &fin)?;
        }
        self.observer.transfers_changed();
        Ok(())
    }

    /// The platform's count of bytes sent for a step under way: goes to
    /// the observer as the transfer's progress.
    pub fn transfer_step_progress(&self, step: String, sent: i64) -> Result<(), CoreError> {
        let obs = self.observer.clone();
        let progress = move |m: &Moving| obs.transfer_progress(m.transfer, m.done, m.size, m.per_second);
        Ok(self.files()?.transfers().step_progress(&step, sent, &progress)?)
    }

    /// The steps the core thinks are out with the platform.
    pub fn transfer_steps_out(&self) -> Result<Vec<String>, CoreError> {
        Ok(self.files()?.transfers().steps_out()?)
    }

    /// Steps the platform no longer has: their transfers are queued again.
    pub fn transfer_steps_lost(&self, steps: Vec<String>) -> Result<(), CoreError> {
        self.files()?.transfers().steps_lost(&steps)?;
        Ok(())
    }

    /// A thumbnail of `path` at `px`, on the device (none: no preview).
    pub async fn thumbnail(&self, path: String, px: u32) -> Result<Option<String>, CoreError> {
        let f = self.files()?;
        let r = f.thumbnail(&self.session.api(), &path, px).await.map_err(CoreError::from);
        Ok(self.signed_out_check(r)?.map(|p| p.display().to_string()))
    }

    /// The thumbnails already on the device for `paths`, one answer each
    /// in their order (none: no picture kept). Never asks Hearth: for
    /// the system's search index.
    pub fn thumbnails_kept(&self, paths: Vec<String>) -> Result<Vec<Option<String>>, CoreError> {
        let kept = self.files()?.thumbnails_kept(&paths)?;
        Ok(kept.into_iter().map(|p| p.map(|p| p.display().to_string())).collect())
    }

    /// The shares of a file or folder.
    pub async fn shares_of(&self, path: String) -> Result<Vec<ShareEntry>, CoreError> {
        let f = self.files()?;
        let r = f.shares_of(&self.session.api(), &files::normal(&path)).await.map_err(CoreError::from);
        Ok(self.signed_out_check(r)?.into_iter().map(Into::into).collect())
    }

    /// The organisation's rules for links, for the sharing screen.
    pub async fn link_rules(&self) -> Result<LinkRules, CoreError> {
        let r = self.session.link_rules().await;
        let rules = self.signed_out_check(r)?;
        Ok(LinkRules { allowed: rules.allowed, password: rules.password })
    }

    /// Makes a link with `role`, with `password` when one is given (the
    /// rules may ask one of every link).
    pub async fn share_link(
        &self,
        path: String,
        role: ShareRole,
        password: Option<String>,
    ) -> Result<ShareEntry, CoreError> {
        let f = self.files()?;
        let e = cached(&f, &path)?;
        let r = f.share_link(&self.session.api(), &e, role.into(), password.as_deref()).await.map_err(CoreError::from);
        let s = self.signed_out_check(r)?;
        self.observer.folder_changed(e.parent);
        Ok(s.into())
    }

    /// Shares with someone.
    pub async fn share_with(&self, path: String, to: ShareRecipient, role: ShareRole) -> Result<ShareEntry, CoreError> {
        let f = self.files()?;
        let e = cached(&f, &path)?;
        let r = f.share_with(&self.session.api(), &e, &to.into(), role.into()).await.map_err(CoreError::from);
        let s = self.signed_out_check(r)?;
        self.observer.folder_changed(e.parent);
        Ok(s.into())
    }

    /// Gives a share another role.
    pub async fn set_share_role(
        &self,
        path: String,
        share: ShareEntry,
        role: ShareRole,
    ) -> Result<ShareEntry, CoreError> {
        let f = self.files()?;
        let e = cached(&f, &path)?;
        let r = f.set_role(&self.session.api(), &e, &share.into(), role.into()).await.map_err(CoreError::from);
        Ok(self.signed_out_check(r)?.into())
    }

    /// Turns "may share on" on or off.
    pub async fn set_share_reshare(&self, share: ShareEntry, on: bool) -> Result<ShareEntry, CoreError> {
        let f = self.files()?;
        let r = f.set_reshare(&self.session.api(), &share.into(), on).await.map_err(CoreError::from);
        Ok(self.signed_out_check(r)?.into())
    }

    /// A link's password (`Some("")` removes it) and end date
    /// (`YYYY-MM-DD` or `none`); `None` leaves each.
    pub async fn set_link_options(&self, share: ShareEntry, to: LinkChange) -> Result<ShareEntry, CoreError> {
        let f = self.files()?;
        let r = f.set_link_options(&self.session.api(), &share.into(), to.into()).await.map_err(CoreError::from);
        Ok(self.signed_out_check(r)?.into())
    }

    /// Mails a link's address to someone (Hearth sends it; never the
    /// link's password).
    pub async fn mail_link(&self, share: ShareEntry, to: String) -> Result<(), CoreError> {
        let f = self.files()?;
        let r = f.mail_link(&self.session.api(), &share.into(), &to).await.map_err(CoreError::from);
        self.signed_out_check(r)
    }

    /// Stops a share.
    pub async fn unshare(&self, share: ShareEntry) -> Result<(), CoreError> {
        let f = self.files()?;
        let r = f.unshare(&self.session.api(), &share.into()).await.map_err(CoreError::from);
        self.signed_out_check(r)
    }

    /// Adds something shared with one to one's files.
    pub async fn add_to_my_files(&self, share_id: i64) -> Result<FileEntry, CoreError> {
        let f = self.files()?;
        let r = f.place_share(&self.session.api(), share_id).await.map_err(CoreError::from);
        let e = self.signed_out_check(r)?;
        self.observer.folder_changed(e.parent.clone());
        row(&f, e)
    }

    /// Whom one can share with, for the text typed.
    pub async fn share_recipients(&self, q: String) -> Result<Vec<ShareRecipient>, CoreError> {
        let f = self.files()?;
        let r = f.recipients(&self.session.api(), &q).await.map_err(CoreError::from);
        Ok(self.signed_out_check(r)?.into_iter().map(Into::into).collect())
    }
}

impl Hearth {
    /// What a finished transfer means for the cache and the app.
    fn apply_finished(&self, f: &files::Files, fin: &Finished) -> Result<(), CoreError> {
        if let Some(dir) = f.finished(fin)? {
            self.observer.folder_changed(dir);
        }
        Ok(())
    }
}

/// The name of a copy made beside its original: "Report copy.docx" for
/// "Report.docx" (the word before the extension, as the Mac's Finder and
/// Files on iPhone name one); a name with no extension, or a hidden
/// file's, takes it at the end.
pub(crate) fn copy_name(name: &str) -> String {
    match name.rfind('.') {
        Some(dot) if dot > 0 => format!("{} copy{}", &name[..dot], &name[dot..]),
        _ => format!("{name} copy"),
    }
}

/// A cache row with whether its bytes are on the device. A kept file
/// with no copy yet is fetching (its download queued or under way).
pub(crate) fn row(f: &files::Files, e: Entry) -> Result<FileEntry, CoreError> {
    let on_device = if e.is_dir {
        if f.kept_by(&e.path)?.is_some() { OnDevice::Kept } else { OnDevice::No }
    } else {
        match f.copy(&e.path)? {
            Some(c) if c.kept => OnDevice::Kept,
            Some(_) => OnDevice::Opened,
            None if f.kept_by(&e.path)?.is_some() => OnDevice::Fetching,
            None => OnDevice::No,
        }
    };
    Ok(FileEntry {
        id: e.id,
        path: e.path,
        parent: e.parent,
        name: e.name,
        is_dir: e.is_dir,
        size: e.size,
        mtime_ms: e.mtime_ms,
        etag: e.etag,
        mime: e.mime,
        favourite: e.favourite,
        shared: e.shared,
        has_preview: e.has_preview,
        perms: e.perms,
        on_device,
    })
}

fn cached(f: &files::Files, path: &str) -> Result<Entry, CoreError> {
    f.entry(path)?.ok_or(CoreError::Internal { message: "not on this device".into() })
}

fn transfer_info(t: store::Transfer) -> TransferInfo {
    TransferInfo {
        id: t.id,
        kind: match t.kind {
            store::TransferKind::Upload => TransferKind::Upload,
            store::TransferKind::Download => TransferKind::Download,
        },
        name: t.remote.rsplit('/').next().unwrap_or_default().to_string(),
        remote: t.remote,
        size: t.size,
        done: t.done_bytes,
        state: match t.state {
            store::TransferState::Queued => TransferState::Queued,
            store::TransferState::Done => TransferState::Done,
            store::TransferState::Failed => TransferState::Failed,
            store::TransferState::Conflict => TransferState::Conflict,
            store::TransferState::Cancelled => TransferState::Cancelled,
        },
        error: t.error,
        purpose: t.purpose,
    }
}

/// The live speed lane's switch, only in builds with the `speed-lane`
/// feature (the Android lane's test builds, -Phearth.speedLane=on): a
/// release app has neither the symbol nor its binding, so nothing shipped
/// can turn ranged downloads off.
#[cfg(feature = "speed-lane")]
#[uniffi::export]
impl Hearth {
    /// Downloads go as one stream while on, so one run times one stream
    /// against ranges on the same link (LiveTransferSpeed).
    pub fn set_downloads_one_stream_for_test(&self, on: bool) -> Result<(), CoreError> {
        self.files()?.transfers().set_downloads_one_stream(on);
        Ok(())
    }
}
