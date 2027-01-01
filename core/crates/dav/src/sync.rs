//! The two-way sync of one collection, the work the platform's sync
//! adapter calls once per address book or calendar.
//!
//! One run, in order:
//! 1. The device's own changes go up, each conditioned on the ETag it was
//!    made from. A refused write (Hearth changed it meanwhile) is merged
//!    three ways (the last agreed version from the store, the device's,
//!    Hearth's newer one) and sent again on Hearth's new ETag. A delete
//!    Hearth refused is dropped: Hearth's newer version comes back down.
//! 2. What changed on Hearth since the sync token comes down (an unchanged
//!    ctag with nothing sent skips this), fetched in batches; an expired
//!    token lists the collection's ETags and compares them instead.
//!
//!    A run that fails after something of it reached Hearth (a later
//!    write, or step 2, met no network) still answers with what it did,
//!    marked `incomplete`: the platform must learn the paths of what was
//!    sent, or its rows would be sent again as new at the next run (a new
//!    row has no name on Hearth yet) and exist twice. Such an outcome
//!    keeps the old token, so the next run reads Hearth's changes again.
//!    A new item whose path is already taken on Hearth (its write arrived
//!    and the answer was lost; the platform keeps a new row's UID before
//!    it is sent) is settled as an edit of that resource.
//! 3. The platform stores the outcome, then calls [`Sync::confirm`], which
//!    writes the new versions and the token in one transaction. A run the
//!    platform does not confirm (killed, its store refused a row) leaves
//!    the store as it was, and the next run does the same work again.

use crate::client::{Client, Collection, Condition, Error, Fetched, Kind, Written};
use crate::ical::{EventSet, Task};
use crate::vcard::Contact;
use crate::vobject::{self, Component};
use hearth_core_store::{DavItem, DavSaved, DavState, Store};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// What the platform's store for this collection holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Want {
    /// Contacts (an address book).
    Contacts,
    /// Events (a calendar; resources holding only tasks are skipped).
    Events,
    /// Tasks (a task list; resources holding only events are skipped).
    Tasks,
}

impl Want {
    fn kind(self) -> Kind {
        match self {
            Want::Contacts => Kind::AddressBook,
            Want::Events | Want::Tasks => Kind::Calendar,
        }
    }

    /// The store's key of a collection or resource for this kind: one
    /// calendar is synced twice, as events and as tasks, each with its own
    /// token and versions, so neither run takes the other's changes.
    fn key(self, href: &str) -> String {
        let tag = match self {
            Want::Contacts => "contacts",
            Want::Events => "events",
            Want::Tasks => "tasks",
        };
        format!("{tag}|{href}")
    }

    fn suffix(self) -> &'static str {
        match self {
            Want::Contacts => ".vcf",
            Want::Events | Want::Tasks => ".ics",
        }
    }
}

/// One item as the platform holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    /// A contact.
    Contact(Contact),
    /// An event, or a series and its changed occurrences.
    Events(EventSet),
    /// A task.
    Task(Task),
}

impl Item {
    /// The item in a resource, if it holds what is wanted.
    fn read(want: Want, raw: &str) -> Option<Item> {
        let top = vobject::parse(raw).ok()?;
        let first = top.first()?;
        match want {
            Want::Contacts => Some(Item::Contact(Contact::read(first))),
            Want::Events => {
                let set = EventSet::read(first);
                (!set.events.is_empty()).then_some(Item::Events(set))
            }
            Want::Tasks => Task::read(first).map(Item::Task),
        }
    }

    fn uid(&self) -> String {
        match self {
            Item::Contact(c) => c.uid.clone(),
            Item::Events(s) => s.events.first().map(|e| e.uid.clone()).unwrap_or_default(),
            Item::Task(t) => t.uid.clone(),
        }
    }

    /// Gives the item a UID (a new one made on the device has none).
    fn set_uid(&mut self, uid: &str) {
        match self {
            Item::Contact(c) => c.uid = uid.into(),
            Item::Events(s) => s.events.iter_mut().for_each(|e| e.uid = uid.into()),
            Item::Task(t) => t.uid = uid.into(),
        }
    }

    /// A new resource's tree.
    fn new_tree(&self) -> Component {
        match self {
            Item::Contact(c) => c.to_new_card(),
            Item::Events(s) => s.to_new_calendar(),
            Item::Task(t) => t.to_new_calendar(),
        }
    }

    /// Writes the item into an existing resource's tree.
    fn apply(&self, tree: &mut Component) {
        match self {
            Item::Contact(c) => c.apply(tree),
            Item::Events(s) => s.apply(tree),
            Item::Task(t) => t.apply(tree),
        }
    }

    /// The three-way merge; items of different kinds cannot meet (one
    /// collection holds one kind), and then the device's wins.
    fn merge(base: &Item, local: &Item, server: &Item) -> Item {
        match (base, local, server) {
            (Item::Contact(b), Item::Contact(l), Item::Contact(s)) => Item::Contact(Contact::merge(b, l, s)),
            (Item::Events(b), Item::Events(l), Item::Events(s)) => Item::Events(EventSet::merge(b, l, s)),
            (Item::Task(b), Item::Task(l), Item::Task(s)) => Item::Task(Task::merge(b, l, s)),
            _ => local.clone(),
        }
    }
}

/// One change made on the device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalChange {
    /// The platform's row id, handed back in the outcome.
    pub local_id: i64,
    /// The resource it came from; none for one made on the device.
    pub href: Option<String>,
    /// The ETag the platform holds for it.
    pub etag: Option<String>,
    /// The item as edited; none: deleted on the device.
    pub item: Option<Item>,
}

/// A device change now on Hearth.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Uploaded {
    /// The platform's row id.
    pub local_id: i64,
    /// Its resource.
    pub href: String,
    /// Its ETag.
    pub etag: String,
    /// The item as Hearth now has it: the device's edit, merged with
    /// Hearth's own changes after a conflict (then `merged` is set and the
    /// platform rewrites its row).
    pub item: Item,
    /// The edit met a change made on Hearth and the two were merged.
    pub merged: bool,
}

/// A resource that changed on Hearth.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remote {
    /// Its path.
    pub href: String,
    /// Its ETag.
    pub etag: String,
    /// The item.
    pub item: Item,
}

/// What one run did and what the platform is to store.
#[derive(Debug, Clone, Default)]
pub struct Outcome {
    /// Device changes now on Hearth.
    pub uploaded: Vec<Uploaded>,
    /// Device deletes done (or already gone): remove the rows for good.
    pub deleted: Vec<i64>,
    /// Device deletes Hearth refused because it had changed the item: the
    /// rows go, and Hearth's version is among `changed`.
    pub dropped: Vec<i64>,
    /// Device changes that failed for now; their rows stay as they are
    /// and are sent at the next run.
    pub failed: Vec<i64>,
    /// Changed or new on Hearth.
    pub changed: Vec<Remote>,
    /// Removed on Hearth.
    pub removed: Vec<String>,
    /// The store's writes, made by [`Sync::confirm`].
    pub saved: DavSaved,
    /// The run stopped early (Hearth out of reach midway): what is here
    /// was done and is to be stored, the rest waits for the next run,
    /// which the platform should ask for soon.
    pub incomplete: bool,
}

/// The sync of one account's collections.
pub struct Sync {
    client: Client,
    store: Arc<Store>,
}

impl Sync {
    /// Over a client and the account's store.
    pub fn new(client: Client, store: Arc<Store>) -> Self {
        Sync { client, store }
    }

    /// The account's address books and calendars.
    pub async fn collections(&self) -> Result<Vec<Collection>, Error> {
        self.client.collections().await
    }

    /// Forgets what was synced of a collection for one kind (a new
    /// system account starts from nothing).
    pub fn forget(&self, href: &str, want: Want) -> Result<(), hearth_core_store::Error> {
        self.store.dav_forget(&want.key(href))
    }

    /// A resource's item as both sides last agreed. The platform starts a
    /// changed row's item from it, so what its store has no column for
    /// (a contact's groups, an event's link) is sent back unchanged.
    pub fn base(&self, href: &str, want: Want) -> Result<Option<Item>, hearth_core_store::Error> {
        Ok(self.store.dav_item(&want.key(href))?.and_then(|i| Item::read(want, &i.raw)))
    }

    /// Runs one collection's sync (the module's three steps, the first two).
    ///
    /// An error once nothing of the run is on Hearth fails the run, and
    /// the next does the same work. After that an error ends the run with
    /// the outcome so far ([`Outcome::incomplete`]): the changes not yet
    /// sent are among `failed`, and nothing of step 2 is in it.
    pub async fn run(&self, col: &Collection, want: Want, local: Vec<LocalChange>) -> Result<Outcome, Error> {
        let state = self.store.dav_state(&want.key(&col.href)).map_err(store_err)?;
        let mut out = Outcome::default();
        // href -> what is now on both sides, after this run's writes.
        let mut settled: HashMap<String, DavItem> = HashMap::new();
        let sent_any = !local.is_empty();
        let ids: Vec<i64> = local.iter().map(|c| c.local_id).collect();
        // The error that stopped the run, and how many changes were done.
        let mut stopped: Option<(Error, usize)> = None;
        for (n, change) in local.into_iter().enumerate() {
            match self.push(col, want, change, &mut out, &mut settled).await {
                Ok(()) => {}
                // This one Hearth will not take: it stays for the next
                // run, and the others go.
                Err(Error::Status { status, .. })
                    if (400..500).contains(&status) && !matches!(status, 408 | 423 | 429) =>
                {
                    out.failed.push(ids[n]);
                }
                Err(e) => {
                    stopped = Some((e, n));
                    break;
                }
            }
        }
        let mut new_state = DavState { token: state.token.clone(), ctag: col.ctag.clone() };
        let pull = sent_any || state.token.is_empty() || col.ctag.is_empty() || col.ctag != state.ctag;
        if stopped.is_none() && pull {
            // A failed pull leaves `out` as it was: it writes into it
            // only once Hearth has answered everything.
            match self.pull(col, want, &state.token, &mut out, &settled).await {
                Ok(token) => new_state.token = token,
                Err(e) => stopped = Some((e, ids.len())),
            }
        }
        if let Some((e, done)) = stopped {
            let reached_hearth = !settled.is_empty() || !out.saved.removed.is_empty();
            if !reached_hearth {
                return Err(e);
            }
            out.failed.extend_from_slice(&ids[done..]);
            // A refused delete's row goes only together with Hearth's
            // newer version (step 2), which this run does not bring.
            out.failed.append(&mut out.dropped);
            out.incomplete = true;
            // The old token and no ctag: the next run reads Hearth's
            // changes from where the last whole run left off.
            new_state = DavState { token: state.token.clone(), ctag: String::new() };
        }
        out.saved.collection = col.href.clone();
        out.saved.state = new_state;
        let pulled: HashSet<String> = out.saved.items.iter().map(|(h, _)| h.clone()).collect();
        for (href, item) in settled {
            if !pulled.contains(&href) {
                out.saved.items.push((href, item));
            }
        }
        // The store's keys for this kind (see Want::key).
        out.saved.collection = want.key(&out.saved.collection);
        out.saved.items.iter_mut().for_each(|(h, _)| *h = want.key(h));
        out.saved.removed.iter_mut().for_each(|h| *h = want.key(h));
        Ok(out)
    }

    /// Takes resources out of what [`Sync::confirm`] will write: the
    /// platform could not store Hearth's (or the merged) version of them
    /// because their rows were edited meanwhile. The store then still
    /// holds the version the edit was made from, so the next run sends
    /// the edit on it and merges it with Hearth's three ways.
    pub fn keep_back(saved: &mut DavSaved, hrefs: &[String]) {
        // A key is "<kind>|<href>" (Want::key).
        saved.items.retain(|(key, _)| !hrefs.iter().any(|h| key.split_once('|').is_some_and(|(_, k)| k == h)));
    }

    /// Writes what a run settled, after the platform stored its outcome.
    pub fn confirm(&self, saved: &DavSaved) -> Result<(), hearth_core_store::Error> {
        self.store.dav_save(saved)
    }

    /// Step 1 for one change.
    async fn push(
        &self,
        col: &Collection,
        want: Want,
        change: LocalChange,
        out: &mut Outcome,
        settled: &mut HashMap<String, DavItem>,
    ) -> Result<(), Error> {
        let base = match &change.href {
            Some(h) => self.store.dav_item(&want.key(h)).map_err(store_err)?,
            None => None,
        };
        let etag = base.as_ref().map(|b| b.etag.clone()).or(change.etag.clone());
        match (change.item, change.href) {
            (None, None) => out.deleted.push(change.local_id),
            (None, Some(href)) => match etag {
                None => out.deleted.push(change.local_id),
                Some(e) => match self.client.delete(&href, &e).await? {
                    Written::Stored(_) | Written::Gone => {
                        out.saved.removed.push(href);
                        out.deleted.push(change.local_id);
                    }
                    Written::Conflict => out.dropped.push(change.local_id),
                },
            },
            (Some(mut item), None) => {
                if item.uid().is_empty() {
                    item.set_uid(&new_uid());
                }
                let href = format!("{}{}{}", with_slash(&col.href), safe_name(&item.uid()), want.suffix());
                let raw = vobject::write(&item.new_tree());
                match self.write(&href, want, raw, &Condition::Create).await? {
                    Some(f) => {
                        settled.insert(href.clone(), DavItem { etag: f.etag.clone(), raw: f.data });
                        out.uploaded.push(Uploaded {
                            local_id: change.local_id,
                            href,
                            etag: f.etag,
                            item,
                            merged: false,
                        });
                    }
                    // The path is taken: this item's own earlier write,
                    // whose answer was lost (the UID, kept by the platform
                    // before sending, names the path). An edit of it.
                    None => match self.resolve(&href, want, None, &item).await? {
                        Some((f, merged)) => {
                            settled.insert(href.clone(), DavItem { etag: f.etag.clone(), raw: f.data });
                            out.uploaded.push(Uploaded {
                                local_id: change.local_id,
                                href,
                                etag: f.etag,
                                item: merged,
                                merged: true,
                            });
                        }
                        None => out.failed.push(change.local_id),
                    },
                }
            }
            (Some(item), Some(href)) => {
                let (tree, cond) = match (&base, &etag) {
                    (Some(b), Some(e)) => (parse_first(&b.raw), Condition::Version(e.clone())),
                    (None, Some(e)) => (None, Condition::Version(e.clone())),
                    (_, None) => (None, Condition::Create),
                };
                let raw = render(&item, tree);
                match self.write(&href, want, raw, &cond).await? {
                    Some(f) => {
                        settled.insert(href.clone(), DavItem { etag: f.etag.clone(), raw: f.data });
                        out.uploaded.push(Uploaded {
                            local_id: change.local_id,
                            href,
                            etag: f.etag,
                            item,
                            merged: false,
                        });
                    }
                    None => match self.resolve(&href, want, base.as_ref(), &item).await? {
                        Some((f, merged)) => {
                            settled.insert(href.clone(), DavItem { etag: f.etag.clone(), raw: f.data });
                            out.uploaded.push(Uploaded {
                                local_id: change.local_id,
                                href,
                                etag: f.etag,
                                item: merged,
                                merged: true,
                            });
                        }
                        None => out.failed.push(change.local_id),
                    },
                }
            }
        }
        Ok(())
    }

    /// A refused update: Hearth's newer version merged with the edit and
    /// sent on its ETag; gone from Hearth, the edit makes it again.
    async fn resolve(
        &self,
        href: &str,
        want: Want,
        base: Option<&DavItem>,
        local: &Item,
    ) -> Result<Option<(Fetched, Item)>, Error> {
        let Some(server) = self.client.get(href).await? else {
            let raw = vobject::write(&local.new_tree());
            return Ok(self.write(href, want, raw, &Condition::Create).await?.map(|f| (f, local.clone())));
        };
        let server_item = Item::read(want, &server.data);
        let base_item = base.and_then(|b| Item::read(want, &b.raw));
        let merged = match (&base_item, &server_item) {
            (Some(b), Some(s)) => Item::merge(b, local, s),
            _ => local.clone(),
        };
        let raw = render(&merged, parse_first(&server.data));
        let cond = Condition::Version(server.etag.clone());
        Ok(self.write(href, want, raw, &cond).await?.map(|f| (f, merged)))
    }

    /// A PUT; the stored version (fetched again when Hearth gave no
    /// ETag), or none when the condition failed.
    async fn write(&self, href: &str, want: Want, raw: String, cond: &Condition) -> Result<Option<Fetched>, Error> {
        match self.client.put(href, want.kind(), raw.clone(), cond).await? {
            Written::Stored(Some(etag)) => Ok(Some(Fetched { href: href.into(), etag, data: raw })),
            Written::Stored(None) => self.client.get(href).await,
            Written::Conflict | Written::Gone => Ok(None),
        }
    }

    /// Step 2: answers the new token.
    async fn pull(
        &self,
        col: &Collection,
        want: Want,
        token: &str,
        out: &mut Outcome,
        settled: &HashMap<String, DavItem>,
    ) -> Result<String, Error> {
        let prefix = want.key("");
        let known: HashMap<String, String> = self
            .store
            .dav_etags(&want.key(&col.href))
            .map_err(store_err)?
            .into_iter()
            .map(|(k, e)| (k.strip_prefix(&prefix).unwrap_or(&k).to_string(), e))
            .collect();
        // An empty or expired token: everything from the start, and what
        // the store knows that is no longer listed was removed.
        let (changes, full) = match self.client.changes(&col.href, token).await {
            Ok(c) => (c, token.is_empty()),
            Err(Error::InvalidToken) => (self.client.changes(&col.href, "").await?, true),
            Err(e) => return Err(e),
        };
        let (changed, mut removed, token) = (changes.changed, changes.removed, changes.token);
        if full {
            let here: HashSet<&String> = changed.iter().map(|(h, _)| h).collect();
            removed.extend(known.keys().filter(|h| !here.contains(h)).cloned());
        }
        let same = |h: &String, e: &String| {
            settled.get(h).map(|s| &s.etag == e).unwrap_or(false) || known.get(h).is_some_and(|k| k == e)
        };
        let fetch: Vec<String> = changed.iter().filter(|(h, e)| !same(h, e)).map(|(h, _)| h.clone()).collect();
        for f in self.client.fetch(&col.href, want.kind(), &fetch).await? {
            if let Some(item) = Item::read(want, &f.data) {
                out.changed.push(Remote { href: f.href.clone(), etag: f.etag.clone(), item });
            }
            // Kept also when it holds what this store does not show (a task
            // in a calendar), so it is not fetched again at every run.
            out.saved.items.push((f.href, DavItem { etag: f.etag, raw: f.data }));
        }
        for h in removed {
            if !out.saved.removed.contains(&h) {
                out.saved.removed.push(h.clone());
                out.removed.push(h);
            }
        }
        Ok(token)
    }
}

fn store_err(e: hearth_core_store::Error) -> Error {
    Error::Decode(e.to_string())
}

/// A resource's text: the item written into the tree it came from (so
/// what the device does not show stays), or a new tree.
fn render(item: &Item, tree: Option<Component>) -> String {
    match tree {
        Some(mut t) => {
            item.apply(&mut t);
            vobject::write(&t)
        }
        None => vobject::write(&item.new_tree()),
    }
}

fn parse_first(raw: &str) -> Option<Component> {
    vobject::parse(raw).ok().and_then(|mut v| (!v.is_empty()).then(|| v.remove(0)))
}

fn with_slash(p: &str) -> String {
    if p.ends_with('/') { p.to_string() } else { format!("{p}/") }
}

/// A resource name from a UID: what a path may hold, the rest dropped.
fn safe_name(uid: &str) -> String {
    let s: String = uid.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')).collect();
    if s.is_empty() { new_uid() } else { s }
}

/// A random UID (version 4 UUID form).
pub(crate) fn new_uid() -> String {
    let b: [u8; 16] = rand::random();
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!("{}-{}-4{}-a{}-{}", &h[0..8], &h[8..12], &h[13..16], &h[17..20], &h[20..32])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::Credentials;
    use wiremock::matchers::method;
    use wiremock::{Mock, MockServer, Request, ResponseTemplate};

    /// A contact Hearth will not take (too large, or a field it refuses)
    /// stays for the next run; the changes after it go. It ended every
    /// run at the same place, and nothing after it ever reached Hearth.
    #[tokio::test]
    async fn a_refused_contact_holds_up_no_other() {
        let s = MockServer::start().await;
        Mock::given(method("PUT"))
            .respond_with(|r: &Request| match String::from_utf8_lossy(&r.body).contains("Refused") {
                true => ResponseTemplate::new(400),
                false => ResponseTemplate::new(201).insert_header("ETag", "\"e1\""),
            })
            .mount(&s)
            .await;
        let creds = Credentials { dav_url: format!("{}/dav/", s.uri()), username: "ada".into(), password: "p".into() };
        let store = Arc::new(Store::in_memory().unwrap());
        let sync = Sync::new(Client::new(&creds, "test").unwrap(), store);
        let book = Collection {
            href: "/dav/addressbooks/ada/contacts/".into(),
            kind: Kind::AddressBook,
            name: "Contacts".into(),
            color: String::new(),
            ctag: "c1".into(),
            components: Vec::new(),
            writable: true,
        };
        let change = |local_id: i64, name: &str| LocalChange {
            local_id,
            href: None,
            etag: None,
            item: Some(Item::Contact(crate::vcard::Contact { formatted_name: name.into(), ..Default::default() })),
        };
        let out = sync.run(&book, Want::Contacts, vec![change(1, "Refused"), change(2, "Grace")]).await.unwrap();
        assert_eq!(out.uploaded.iter().map(|u| u.local_id).collect::<Vec<_>>(), [2]);
        assert_eq!(out.failed, [1], "the refused one stays to be sent");
    }
}
