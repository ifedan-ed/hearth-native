//! The contacts, calendars and tasks part of the interface.
//!
//! - On [`Hearth`] (the app's session): the app password of the system
//!   account or of an Apple configuration profile, its state and its
//!   revoking; and the app's own Tasks screen.
//! - [`DavSync`]: what Android's contacts and calendar sync adapters call,
//!   made from the system account's stored credentials, so a sync runs in
//!   the background with or without the app's screens. The logic is
//!   hearth-core-dav's; this module converts its types to records.

use super::{CoreError, Hearth};
use hearth_core_dav::{self as dav, client, ical, vcard};
use hearth_core_store::{DavSaved, Store};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

impl From<dav::Error> for CoreError {
    fn from(e: dav::Error) -> Self {
        match e {
            dav::Error::Offline => CoreError::Offline,
            // The app password was revoked: the account is set up again.
            dav::Error::Unauthorized => CoreError::SignedOut,
            dav::Error::Status { status, what } => CoreError::Refused {
                status,
                code: "dav".into(),
                message: format!("Hearth answered {status} to {what}"),
            },
            other => CoreError::Internal { message: other.to_string() },
        }
    }
}

/// The app password of the device's system account.
#[derive(Debug, Clone, uniffi::Record)]
pub struct DavAccountInfo {
    /// Its id (to check and revoke it).
    pub id: i64,
    /// The DAV root.
    pub dav_url: String,
    /// The login name.
    pub username: String,
    /// The app password.
    pub password: String,
}

/// A configuration profile ready to download.
#[derive(Debug, Clone, uniffi::Record)]
pub struct DavProfileInfo {
    /// The app password inside it.
    pub id: i64,
    /// Its one-time address.
    pub url: String,
    /// Seconds it waits.
    pub expires_in: u64,
}

/// An app password's state: gone (revoked), unused (made, no client has
/// signed in with it yet) or used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum DavAccountState {
    /// Revoked, here or on the web.
    Gone,
    /// It works; no client has used it yet.
    Unused,
    /// A client (the device's Contacts, Calendar or Reminders) has used it.
    Used,
}

impl From<hearth_core_session::DavAccountState> for DavAccountState {
    fn from(s: hearth_core_session::DavAccountState) -> Self {
        use hearth_core_session::DavAccountState as S;
        match s {
            S::Gone => DavAccountState::Gone,
            S::Unused => DavAccountState::Unused,
            S::Used => DavAccountState::Used,
        }
    }
}

/// A task list.
#[derive(Debug, Clone, uniffi::Record)]
pub struct TaskListInfo {
    /// Hearth's id.
    pub id: i64,
    /// Name.
    pub name: String,
    /// `#rrggbb` or empty.
    pub color: String,
    /// One may change it.
    pub writable: bool,
}

/// A task of the app's Tasks screen.
#[derive(Debug, Clone, uniffi::Record)]
pub struct TaskInfo {
    /// Its list.
    pub list: i64,
    /// Its name in the list.
    pub uri: String,
    /// Its version.
    pub etag: String,
    /// Title.
    pub summary: String,
    /// Notes.
    pub description: String,
    /// `2026-11-30` or an RFC 3339 time; empty for none.
    pub due: String,
    /// Done.
    pub done: bool,
    /// 0 none, 1 highest to 9.
    pub priority: i64,
    /// The parent task's UID, empty at the top.
    pub parent: String,
    /// Its UID.
    pub uid: String,
}

impl From<hearth_core_tasks::Task> for TaskInfo {
    fn from(t: hearth_core_tasks::Task) -> Self {
        TaskInfo {
            list: t.list,
            uri: t.uri,
            etag: t.etag,
            summary: t.summary,
            description: t.description,
            due: t.due,
            done: t.done,
            priority: t.priority,
            parent: t.parent,
            uid: t.uid,
        }
    }
}

impl From<TaskInfo> for hearth_core_tasks::Task {
    fn from(t: TaskInfo) -> Self {
        hearth_core_tasks::Task {
            list: t.list,
            uri: t.uri,
            etag: t.etag,
            summary: t.summary,
            description: t.description,
            due: t.due,
            done: t.done,
            priority: t.priority,
            parent: t.parent,
            uid: t.uid,
        }
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl Hearth {
    /// Makes the app password for the device's system account
    /// (`device`: the device's name, shown in Hearth's list of them).
    pub async fn dav_account_create(&self, device: String) -> Result<DavAccountInfo, CoreError> {
        let r = self.session.dav_account(&device).await;
        let a = self.signed_out_check(r)?;
        Ok(DavAccountInfo { id: a.id, dav_url: a.dav_url, username: a.username, password: a.password })
    }

    /// Makes a configuration profile's app password and its one-time
    /// address.
    pub async fn dav_profile(&self, device: String) -> Result<DavProfileInfo, CoreError> {
        let r = self.session.dav_profile(&device).await;
        let p = self.signed_out_check(r)?;
        Ok(DavProfileInfo { id: p.id, url: p.url, expires_in: p.expires_in })
    }

    /// Whether an app password still works.
    pub async fn dav_account_exists(&self, id: i64) -> Result<bool, CoreError> {
        let r = self.session.dav_account_exists(id).await;
        self.signed_out_check(r)
    }

    /// Whether an app password works and has been used by a client: the
    /// Apple app shows its profile as added once it has been used.
    pub async fn dav_account_state(&self, id: i64) -> Result<DavAccountState, CoreError> {
        let r = self.session.dav_account_state(id).await;
        Ok(self.signed_out_check(r)?.into())
    }

    /// Revokes an app password (one already gone is fine).
    pub async fn dav_account_revoke(&self, id: i64) -> Result<(), CoreError> {
        let r = self.session.dav_account_revoke(id).await;
        self.signed_out_check(r)
    }

    /// The task lists.
    pub async fn task_lists(&self) -> Result<Vec<TaskListInfo>, CoreError> {
        let r = hearth_core_tasks::lists(self.session.api()).await;
        Ok(self
            .signed_out_check(r)?
            .into_iter()
            .map(|l| TaskListInfo { id: l.id, name: l.name, color: l.color, writable: l.writable })
            .collect())
    }

    /// The tasks of these lists (none: all).
    pub async fn tasks(&self, lists: Vec<i64>) -> Result<Vec<TaskInfo>, CoreError> {
        let r = hearth_core_tasks::tasks(self.session.api(), &lists).await;
        Ok(self.signed_out_check(r)?.into_iter().map(Into::into).collect())
    }

    /// Adds a task (`due`: `2026-11-30`, or empty).
    pub async fn task_create(&self, list: i64, summary: String, due: String) -> Result<TaskInfo, CoreError> {
        let r = hearth_core_tasks::create(self.session.api(), list, &summary, &due).await;
        Ok(self.signed_out_check(r)?.into())
    }

    /// Changes a task's title, notes and due date. A task changed
    /// elsewhere since it was read is refused (412): read it again.
    pub async fn task_update(
        &self,
        task: TaskInfo,
        summary: String,
        description: String,
        due: String,
    ) -> Result<TaskInfo, CoreError> {
        let r = hearth_core_tasks::update(self.session.api(), &task.into(), &summary, &description, &due).await;
        Ok(self.signed_out_check(r)?.into())
    }

    /// Marks a task done or open; answers the tasks that changed.
    pub async fn task_set_done(&self, task: TaskInfo, done: bool) -> Result<Vec<TaskInfo>, CoreError> {
        let r = hearth_core_tasks::set_done(self.session.api(), &task.into(), done).await;
        Ok(self.signed_out_check(r)?.into_iter().map(Into::into).collect())
    }

    /// Removes a task and its subtasks.
    pub async fn task_delete(&self, task: TaskInfo) -> Result<(), CoreError> {
        let r = hearth_core_tasks::delete(self.session.api(), &task.into()).await;
        self.signed_out_check(r)
    }
}

/// What a [`DavSync`] is made from: the system account's credentials and
/// where the account's store is.
#[derive(Debug, Clone, uniffi::Record)]
pub struct DavConfig {
    /// The app's data folder (the same as [`super::CoreConfig::data_dir`]).
    pub data_dir: String,
    /// Hearth's user id (the store is the account's).
    pub user_id: i64,
    /// The DAV root.
    pub dav_url: String,
    /// The login name.
    pub username: String,
    /// The app password.
    pub password: String,
    /// `android` and the build, for Hearth's logs.
    pub platform: String,
    /// The build number.
    pub build: u32,
}

/// What a collection's platform store holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum DavWant {
    /// Contacts.
    Contacts,
    /// Events.
    Events,
    /// Tasks.
    Tasks,
}

impl From<DavWant> for dav::Want {
    fn from(w: DavWant) -> Self {
        match w {
            DavWant::Contacts => dav::Want::Contacts,
            DavWant::Events => dav::Want::Events,
            DavWant::Tasks => dav::Want::Tasks,
        }
    }
}

/// An address book or calendar.
#[derive(Debug, Clone, uniffi::Record)]
pub struct DavCollection {
    /// Its path, the key the platform keeps.
    pub href: String,
    /// An address book (else a calendar).
    pub address_book: bool,
    /// Name.
    pub name: String,
    /// `#rrggbb` or empty.
    pub color: String,
    /// Changes with any change in it.
    pub ctag: String,
    /// A calendar's components (`VEVENT`, `VTODO`).
    pub components: Vec<String>,
    /// One may write into it.
    pub writable: bool,
}

impl From<client::Collection> for DavCollection {
    fn from(c: client::Collection) -> Self {
        DavCollection {
            href: c.href,
            address_book: c.kind == client::Kind::AddressBook,
            name: c.name,
            color: c.color,
            ctag: c.ctag,
            components: c.components,
            writable: c.writable,
        }
    }
}

impl From<DavCollection> for client::Collection {
    fn from(c: DavCollection) -> Self {
        client::Collection {
            href: c.href,
            kind: if c.address_book { client::Kind::AddressBook } else { client::Kind::Calendar },
            name: c.name,
            color: c.color,
            ctag: c.ctag,
            components: c.components,
            writable: c.writable,
        }
    }
}

/// Generates the record and its conversions both ways for a struct of
/// the dav crate whose fields carry over one to one (only the types of
/// nested records differ, and those convert with `into`).
macro_rules! mirror {
    ($(#[$doc:meta])* $name:ident <=> $src:path { $($(#[$fdoc:meta])* $f:ident : $t:ty),* $(,)? }) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
        pub struct $name { $($(#[$fdoc])* pub $f: $t),* }
        impl From<$src> for $name {
            fn from(s: $src) -> Self { $name { $($f: Conv::conv(s.$f)),* } }
        }
        impl From<$name> for $src {
            fn from(s: $name) -> Self { $src { $($f: Conv::conv(s.$f)),* } }
        }
    };
}

/// A field's conversion between the dav crate's type and the record's.
trait Conv<T> {
    fn conv(self) -> T;
}
impl<T> Conv<T> for T {
    fn conv(self) -> T {
        self
    }
}
macro_rules! conv_into {
    ($($a:ty => $b:ty),*) => {$(
        impl Conv<$b> for $a { fn conv(self) -> $b { self.into() } }
        impl Conv<Vec<$b>> for Vec<$a> { fn conv(self) -> Vec<$b> { self.into_iter().map(Into::into).collect() } }
        impl Conv<Option<$b>> for Option<$a> { fn conv(self) -> Option<$b> { self.map(Into::into) } }
    )*};
}

mirror!(
    /// A value with its kind (a phone number, an address, a web page).
    DavLabeled <=> vcard::Labeled {
        /// vCard kinds, lower case (`cell`, `home`, `work`, `fax`).
        types: Vec<String>,
        /// The person's own label, empty for none.
        label: String,
        /// The value.
        value: String,
        /// The one to use first.
        preferred: bool,
    }
);

mirror!(
    /// A postal address.
    DavAddress <=> vcard::Address {
        /// vCard kinds.
        types: Vec<String>,
        /// The person's own label.
        label: String,
        /// Post office box.
        po_box: String,
        /// Flat, suite.
        extended: String,
        /// Street.
        street: String,
        /// City.
        city: String,
        /// Region.
        region: String,
        /// Postal code.
        postcode: String,
        /// Country.
        country: String,
    }
);

mirror!(
    /// A name's parts.
    DavName <=> vcard::Name {
        /// Family name.
        family: String,
        /// Given name.
        given: String,
        /// Middle names.
        additional: String,
        /// Prefix.
        prefix: String,
        /// Suffix.
        suffix: String,
    }
);

mirror!(
    /// A contact.
    DavContact <=> vcard::Contact {
        /// UID.
        uid: String,
        /// The name as shown.
        formatted_name: String,
        /// The name's parts.
        name: DavName,
        /// Nickname.
        nickname: String,
        /// Organisation.
        organization: String,
        /// Department.
        department: String,
        /// Job title.
        title: String,
        /// Phone numbers.
        phones: Vec<DavLabeled>,
        /// Email addresses.
        emails: Vec<DavLabeled>,
        /// Web pages.
        urls: Vec<DavLabeled>,
        /// Postal addresses.
        addresses: Vec<DavAddress>,
        /// `1990-04-02` or `--04-02`; empty for none.
        birthday: String,
        /// Notes.
        note: String,
        /// The photo (JPEG or PNG), empty for none.
        photo: Vec<u8>,
        /// Groups.
        categories: Vec<String>,
    }
);

mirror!(
    /// A time or a day in the resource's terms; the platform makes the
    /// instant with its own zone database.
    DavWhen <=> ical::When {
        /// `2026-11-30` or `2026-11-30T09:00:00`.
        local: String,
        /// IANA name or the resource's TZID; `UTC`; empty: a day or floating.
        zone: String,
        /// The resource's VTIMEZONE offset (seconds east) for a TZID the
        /// platform does not know.
        zone_offset_s: Option<i32>,
    }
);

mirror!(
    /// A person invited.
    DavAttendee <=> ical::Attendee {
        /// Address.
        email: String,
        /// Name.
        name: String,
        /// `needs-action`, `accepted`, `declined`, `tentative`.
        status: String,
        /// `req-participant`, `opt-participant`, `chair`.
        role: String,
    }
);

mirror!(
    /// An event, a series' master or a changed occurrence.
    DavEvent <=> ical::Event {
        /// UID.
        uid: String,
        /// The occurrence it replaces; none for a master or a lone event.
        recurrence_id: Option<DavWhen>,
        /// Title.
        summary: String,
        /// Where.
        location: String,
        /// Notes.
        description: String,
        /// Start.
        start: DavWhen,
        /// End (a day: the day after the last).
        end: Option<DavWhen>,
        /// DURATION when there is no end.
        duration: String,
        /// RRULE.
        rrule: String,
        /// Occurrences taken out.
        exdates: Vec<DavWhen>,
        /// Occurrences added.
        rdates: Vec<DavWhen>,
        /// `CONFIRMED`, `TENTATIVE`, `CANCELLED` or empty.
        status: String,
        /// Shown as free.
        transparent: bool,
        /// Reminders, minutes before the start.
        alarms: Vec<i64>,
        /// The organiser's address.
        organizer: String,
        /// Who is invited.
        attendees: Vec<DavAttendee>,
        /// A link.
        url: String,
    }
);

mirror!(
    /// A task.
    DavTask <=> ical::Task {
        /// UID.
        uid: String,
        /// Title.
        summary: String,
        /// Notes.
        description: String,
        /// Starts.
        start: Option<DavWhen>,
        /// Due.
        due: Option<DavWhen>,
        /// Done at (`2026-11-30T09:00:00Z`), empty while open.
        completed: String,
        /// STATUS.
        status: String,
        /// 0 none, 1 to 9.
        priority: i32,
        /// Percent done.
        percent: i32,
        /// The parent's UID.
        parent: String,
        /// Categories.
        categories: Vec<String>,
        /// RRULE.
        rrule: String,
    }
);

conv_into!(
    vcard::Labeled => DavLabeled, DavLabeled => vcard::Labeled,
    vcard::Address => DavAddress, DavAddress => vcard::Address,
    vcard::Name => DavName, DavName => vcard::Name,
    ical::When => DavWhen, DavWhen => ical::When,
    ical::Attendee => DavAttendee, DavAttendee => ical::Attendee
);

/// One item as the platform holds it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum DavItem {
    /// A contact.
    Contact {
        /// It.
        contact: DavContact,
    },
    /// An event, or a series (master first) and its changed occurrences.
    Events {
        /// Them.
        events: Vec<DavEvent>,
    },
    /// A task.
    Task {
        /// It.
        task: DavTask,
    },
}

impl From<dav::Item> for DavItem {
    fn from(i: dav::Item) -> Self {
        match i {
            dav::Item::Contact(c) => DavItem::Contact { contact: c.into() },
            dav::Item::Events(s) => DavItem::Events { events: s.events.into_iter().map(Into::into).collect() },
            dav::Item::Task(t) => DavItem::Task { task: t.into() },
        }
    }
}

impl From<DavItem> for dav::Item {
    fn from(i: DavItem) -> Self {
        match i {
            DavItem::Contact { contact } => dav::Item::Contact(contact.into()),
            DavItem::Events { events } => {
                dav::Item::Events(ical::EventSet { events: events.into_iter().map(Into::into).collect() })
            }
            DavItem::Task { task } => dav::Item::Task(task.into()),
        }
    }
}

/// A change made on the device.
#[derive(Debug, Clone, uniffi::Record)]
pub struct DavLocalChange {
    /// The platform's row id.
    pub local_id: i64,
    /// Its resource; none for one made on the device.
    pub href: Option<String>,
    /// The ETag the platform holds.
    pub etag: Option<String>,
    /// The item as edited; none: deleted.
    pub item: Option<DavItem>,
}

/// A device change now on Hearth.
#[derive(Debug, Clone, uniffi::Record)]
pub struct DavUploaded {
    /// The platform's row id.
    pub local_id: i64,
    /// Its resource.
    pub href: String,
    /// Its ETag.
    pub etag: String,
    /// The item as Hearth has it.
    pub item: DavItem,
    /// Merged with a change made on Hearth: rewrite the row from `item`.
    pub merged: bool,
}

/// A resource changed on Hearth.
#[derive(Debug, Clone, uniffi::Record)]
pub struct DavRemote {
    /// Its path.
    pub href: String,
    /// Its ETag.
    pub etag: String,
    /// The item.
    pub item: DavItem,
}

/// One collection's sync, for the platform to store; then
/// [`DavSync::confirm`] with `id`.
#[derive(Debug, Clone, uniffi::Record)]
pub struct DavOutcome {
    /// What [`DavSync::confirm`] takes.
    pub id: u64,
    /// Device changes now on Hearth (store href and ETag, clear dirty).
    pub uploaded: Vec<DavUploaded>,
    /// Device deletes done: remove the rows.
    pub deleted: Vec<i64>,
    /// Device deletes refused as Hearth changed the item: remove the
    /// rows; Hearth's version is in `changed`.
    pub dropped: Vec<i64>,
    /// Device changes that failed for now: leave the rows dirty.
    pub failed: Vec<i64>,
    /// New or changed on Hearth.
    pub changed: Vec<DavRemote>,
    /// Removed on Hearth.
    pub removed: Vec<String>,
}

/// The sync the system account's adapters run. Made per sync from the
/// account's credentials; holds the account's store open.
#[derive(uniffi::Object)]
pub struct DavSync {
    sync: dav::Sync,
    /// Outcomes waiting for the platform's confirm, by id.
    waiting: Mutex<HashMap<u64, DavSaved>>,
    next: Mutex<u64>,
}

#[uniffi::export(async_runtime = "tokio")]
impl DavSync {
    /// Opens the account's store; nothing is sent yet.
    #[uniffi::constructor]
    pub fn new(config: DavConfig) -> Result<Arc<Self>, CoreError> {
        let creds =
            client::Credentials { dav_url: config.dav_url, username: config.username, password: config.password };
        let agent = format!("hearth-native/{} ({}; {})", env!("CARGO_PKG_VERSION"), config.platform, config.build);
        let client = dav::Client::new(&creds, &agent)?;
        std::fs::create_dir_all(&config.data_dir)
            .map_err(|e| CoreError::Internal { message: format!("data folder: {e}") })?;
        let path = PathBuf::from(&config.data_dir).join(format!("account-{}.sqlite", config.user_id));
        let store = Arc::new(Store::open(&path)?);
        Ok(Arc::new(DavSync {
            sync: dav::Sync::new(client, store),
            waiting: Mutex::new(HashMap::new()),
            next: Mutex::new(0),
        }))
    }

    /// The account's address books and calendars.
    pub async fn collections(&self) -> Result<Vec<DavCollection>, CoreError> {
        Ok(self.sync.collections().await?.into_iter().map(Into::into).collect())
    }

    /// The collections synced before.
    pub fn known_collections(&self) -> Result<Vec<String>, CoreError> {
        Ok(self.sync.known()?)
    }

    /// Forgets a collection gone from Hearth or from the device.
    pub fn forget_collection(&self, href: String) -> Result<(), CoreError> {
        Ok(self.sync.forget(&href)?)
    }

    /// Syncs one collection both ways.
    pub async fn sync(
        &self,
        collection: DavCollection,
        want: DavWant,
        local: Vec<DavLocalChange>,
    ) -> Result<DavOutcome, CoreError> {
        let changes = local
            .into_iter()
            .map(|c| dav::LocalChange {
                local_id: c.local_id,
                href: c.href,
                etag: c.etag,
                item: c.item.map(Into::into),
            })
            .collect();
        let out = self.sync.run(&collection.into(), want.into(), changes).await?;
        let id = {
            let mut n = self.next.lock().unwrap_or_else(|e| e.into_inner());
            *n += 1;
            *n
        };
        self.waiting.lock().unwrap_or_else(|e| e.into_inner()).insert(id, out.saved);
        Ok(DavOutcome {
            id,
            uploaded: out
                .uploaded
                .into_iter()
                .map(|u| DavUploaded {
                    local_id: u.local_id,
                    href: u.href,
                    etag: u.etag,
                    item: u.item.into(),
                    merged: u.merged,
                })
                .collect(),
            deleted: out.deleted,
            dropped: out.dropped,
            failed: out.failed,
            changed: out
                .changed
                .into_iter()
                .map(|r| DavRemote { href: r.href, etag: r.etag, item: r.item.into() })
                .collect(),
            removed: out.removed,
        })
    }

    /// The platform stored an outcome: its versions and token are kept.
    pub fn confirm(&self, id: u64) -> Result<(), CoreError> {
        let saved = self.waiting.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
        match saved {
            Some(s) => Ok(self.sync.confirm(&s)?),
            None => Err(CoreError::Internal { message: format!("no sync outcome {id} waits") }),
        }
    }
}
