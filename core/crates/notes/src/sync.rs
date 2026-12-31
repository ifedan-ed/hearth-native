//! Notes of one account on the device: the notebooks and pages brought
//! from Hearth into the store, the lists and search read from it, pages
//! made, moved, deleted and pinned (queued while Hearth cannot be
//! reached), the open pages' sessions, and the files a page points at
//! (pictures, attachments, drawings). Notebooks and sections made,
//! renamed, moved and deleted are in [`folders`], a diary's days in
//! [`days`], every tag with its pages in [`tags`].

mod days;
mod folders;
mod tags;

pub use days::DAYS_SECTION;
pub use folders::{FIRST_SECTION, Folder, clean_name};
pub use tags::TagRenamed;

use crate::diary::split_day;
use crate::doc::Node;
use crate::ink::{self, Ink};
use crate::session::PageSession;
use crate::{Error, NotesSink, from_api_doc, millis, snippet_of, to_api_doc};
use hearth_core_api::{Client, Error as ApiError, Heard, Subscription, types};
use hearth_core_store::{NoteBook, NoteListed, NotePageRow, NoteScope, NoteSection, Store};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};

/// How long a burst of file changes may run before the lists are read
/// again: longer than Files' wait, as a Notes refresh reads every section
/// and an open page's autosaves come every few seconds.
pub const LIVE_SETTLE: std::time::Duration = std::time::Duration::from_secs(1);

/// The inbox: the section Quick Notes and captures go into, made in the
/// first notebook of one's own when it is missing.
pub const QUICK_SECTION: &str = "Quick Notes";

/// The section a page is in while the inbox is not on the device yet (a
/// capture made offline before Hearth ever made the inbox): the page is
/// listed at once, and moves into the inbox when Hearth has made it
/// ([`ensure_inbox`]). Hearth's ids are never 0.
pub const INBOX_PENDING: i64 = 0;

/// The notebook and section a first note goes into when the person has
/// none at all (Hearth's default folder, [`Notes::notes_folder`], has the
/// same names).
pub const FIRST_NOTEBOOK: &str = "Notes";

/// Hearth's kind of a notebook that is a diary (its notes.KindDiary).
const DIARY: &str = "diary";

/// Notes of one account.
pub struct Notes {
    store: Arc<Store>,
    sink: Arc<dyn NotesSink>,
    /// The account's folder: files staged for upload, drawings' changes
    /// waiting for Hearth.
    pub(crate) dir: PathBuf,
    /// One drawing save or read at a time (inksave.rs: a save reads,
    /// merges and writes, and its waiting change is one file).
    pub(crate) ink: tokio::sync::Mutex<()>,
    /// The open pages, by id (weak: the app holds them).
    open: Mutex<HashMap<String, Weak<PageSession>>>,
    /// Held while waiting work is sent ([`Notes::send_pending`]): a
    /// capture's send and a refresh at the same moment would each make
    /// the same new page on Hearth.
    sending: tokio::sync::Mutex<()>,
    /// The client that reads links' pages for their title and picture
    /// (not Hearth's: any site), made at the first link.
    pub(crate) web: std::sync::OnceLock<reqwest::Client>,
}

/// A queued page change's argument.
#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct Change {
    /// Moved into this section.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) section: Option<i64>,
    /// A tag put on the page's own list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) add_tag: Option<String>,
    /// A tag taken off it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) remove_tag: Option<String>,
}

/// What one pass over the queue did.
#[derive(Debug, Default)]
pub(crate) struct Sent {
    /// It stopped because Hearth could not be reached.
    offline: bool,
    /// Changes Hearth refused in this pass (their place in the queue).
    refused: Vec<(i64, ApiError)>,
    /// Placeholders Hearth made, with its ids.
    made: Vec<(i64, i64)>,
}

impl Sent {
    /// A folder's id now: Hearth's when this pass made it.
    fn id_of(&self, id: i64) -> i64 {
        self.made.iter().find(|(from, _)| *from == id).map_or(id, |(_, to)| *to)
    }
}

impl Notes {
    /// Notes over an account's store and folder.
    pub fn new(store: Arc<Store>, dir: PathBuf, sink: Arc<dyn NotesSink>) -> Self {
        Notes {
            store,
            sink,
            dir,
            ink: tokio::sync::Mutex::new(()),
            open: Mutex::new(HashMap::new()),
            sending: tokio::sync::Mutex::new(()),
            web: std::sync::OnceLock::new(),
        }
    }

    /// The notebooks and their sections, from the device.
    pub fn tree(&self) -> Result<(Vec<NoteBook>, Vec<NoteSection>), Error> {
        Ok((self.store.note_books()?, self.store.note_sections()?))
    }

    /// A page of a list, from the device: pinned first, then newest.
    pub fn list(&self, scope: NoteScope, limit: i64, offset: i64) -> Result<Vec<NoteListed>, Error> {
        Ok(self.store.note_list(scope, limit, offset)?)
    }

    /// How many pages a list has.
    pub fn count(&self, scope: NoteScope) -> Result<i64, Error> {
        Ok(self.store.note_count(scope)?)
    }

    /// One page's row.
    pub fn page(&self, id: &str) -> Result<Option<NoteListed>, Error> {
        Ok(self.store.note_page(id)?)
    }

    /// Pages matching `query` on the device (opened pages by their words,
    /// the others by title and first words).
    pub fn search(&self, query: &str, limit: i64) -> Result<Vec<NoteListed>, Error> {
        Ok(self.store.search_notes(query, limit)?)
    }

    /// Pages matching `query` on Hearth (every word of every page), as
    /// rows of the device where it has them.
    pub async fn search_hearth(&self, api: &Client, query: &str) -> Result<Vec<NoteListed>, Error> {
        let r = api.notes_search(Some(query), Some(50), None).await?;
        let mut out = Vec::new();
        for p in r.pages {
            if let Some(l) = self.store.note_page(&p.id)? {
                out.push(l);
            }
        }
        Ok(out)
    }

    /// Follows the account's connection (`live`) for as long as the
    /// account is open: while `shown` says the lists are on screen, a
    /// change in files (pages are files) or the connection opened again
    /// brings Notes up to date ([`Notes::refresh`]), once per burst after
    /// [`LIVE_SETTLE`]; the lists redraw on the sink's word. A refresh
    /// that fails is left for the next change; the screen's own refresh
    /// reports errors.
    pub async fn follow(&self, api: &Client, mut live: Subscription, shown: impl Fn() -> bool) {
        loop {
            let h = live.next().await;
            let concerns = match &h {
                Heard::Resumed => true,
                Heard::Event(e) => e.kind == "files",
            };
            if !concerns || !shown() {
                continue;
            }
            live.settle(LIVE_SETTLE, |_| false).await;
            if shown() {
                let _ = self.refresh(api).await;
            }
        }
    }

    /// Brings everything up to date with Hearth: queued changes, unsaved
    /// pages and drawings first, then the notebooks, every section's pages
    /// and the tags.
    pub async fn refresh(&self, api: &Client) -> Result<(), Error> {
        self.send_pending(api).await?;
        let sections = self.load_tree(api).await?;
        if self.store.note_books()?.iter().any(|b| b.diary) {
            self.load_time_zone(api).await?;
        } else if self.time_zone()?.is_empty() {
            // For the first diary, whose today is asked before the next
            // refresh. Notes without a diary do without it.
            let _ = self.load_time_zone(api).await;
        }
        // Sections' pages, a few at a time.
        for chunk in sections.chunks(4) {
            // Joined: the calls share one HTTP/2 connection.
            let answers = join_all(chunk.iter().map(|s| self.pages_from(api, s.id)).collect()).await;
            for (s, a) in chunk.iter().zip(answers) {
                let rows = match a {
                    Ok(rows) => rows,
                    // A section gone meanwhile: its rows go.
                    Err(Error::Api(ApiError::Api { status: 404, .. })) => Vec::new(),
                    Err(e) => return Err(e),
                };
                self.store.put_note_pages(s.id, &rows)?;
            }
            self.sink.list_changed();
        }
        self.load_tags(api).await
    }

    /// Hearth's notebooks and sections into the store, the lists told
    /// (each section's pages are read by [`Notes::refresh`]). Answers the
    /// sections.
    async fn load_tree(&self, api: &Client) -> Result<Vec<NoteSection>, Error> {
        let sections = load_tree(&self.store, api).await?;
        self.sink.list_changed();
        Ok(sections)
    }

    /// Sends everything waiting, in order: queued changes, pages waiting
    /// for the inbox (it is made), pages made or edited on the device,
    /// drawings kept on the device, then captures' pictures, recordings
    /// and links. One send at a time.
    pub async fn send_pending(&self, api: &Client) -> Result<(), Error> {
        let _one = self.sending.lock().await;
        self.send_outbox(api).await?;
        if self.store.note_count(NoteScope::Section(INBOX_PENDING))? > 0 {
            ensure_inbox(&self.store, &self.sink, api).await?;
        }
        self.send_dirty(api).await?;
        self.send_ink(api).await?;
        self.send_captures(api).await
    }

    /// Pages with edits Hearth has not saved and no open session: synced
    /// and saved now (an open page's own loop does its own). Each page
    /// on its own: one that Hearth refuses never holds up the pages after
    /// it or the lists ([`Notes::refused_page`]). Only what stops every
    /// page alike (Hearth out of reach or unable, the session ended) ends
    /// the round.
    async fn send_dirty(&self, api: &Client) -> Result<(), Error> {
        // Hearth's own pages first: a day made here offline may turn out to
        // be one of them, whose edits must be with Hearth by then.
        let mut dirty = self.store.dirty_note_pages()?;
        dirty.sort_by_key(|id| id.starts_with("local-"));
        for id in dirty {
            if self.session_of(&id).is_some() {
                continue;
            }
            let Some(row) = self.store.note_page(&id)? else { continue };
            let s = PageSession::open(self.store.clone(), self.sink.clone(), &row.page)?;
            s.close()?;
            match s.clone().run(api.clone(), None).await {
                Ok(()) => {}
                Err(Error::Api(ApiError::Api { status, .. }))
                    if (400..500).contains(&status) && status != 408 && status != 429 =>
                {
                    self.refused_page(&s, status)?;
                }
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    /// Hearth refused a page's unsent edits with `status`, and will go on
    /// refusing them.
    ///
    /// Gone, or no longer the person's to edit (404, 410, 403): what the
    /// device holds is kept as a new page made on the device, in a
    /// section the person can write to, and the old page's rows go (the
    /// lists then show what Hearth has, if anything). Nothing typed is
    /// lost and nothing is left to be refused again.
    ///
    /// A page made on the device whose section is gone moves to a section
    /// the person can write to and is made there by the next round.
    ///
    /// Any other refusal: the page stays as it is, unsent, and is tried
    /// again by the next round.
    fn refused_page(&self, s: &PageSession, status: u16) -> Result<(), Error> {
        if !matches!(status, 403 | 404 | 410) {
            return Ok(());
        }
        let held = s.held();
        let old = s.id();
        let Some(row) = self.store.note_page(&old)?.map(|l| l.page) else { return Ok(()) };
        let section = self.writable_section(row.section)?;
        if old.starts_with("local-") {
            if section != row.section {
                self.store.put_note_page(&NotePageRow { section, day: String::new(), ..row })?;
                self.sink.list_changed();
            }
            return Ok(());
        }
        if held.changed {
            let id = local_id(hearth_core_store::now_ms());
            // A page made on the device, holding the document as it is:
            // the next round makes it on Hearth (PageSession::create).
            let y = crate::ycodec::YPage::new();
            y.seed(&held.doc);
            self.store.put_note_page(&NotePageRow {
                title: held.title.clone(),
                snippet: snippet_of(&held.doc.plain_text()),
                ..row_new(id.clone(), section)
            })?;
            self.store.put_note_body(&hearth_core_store::NoteBody {
                id: id.clone(),
                base_doc: serde_json::to_string(&Node::empty_doc()).unwrap_or_default(),
                etag: String::new(),
                path: String::new(),
                can_edit: true,
                base_sv: Vec::new(),
                yseq: 0,
                state: y.state(),
                acked: Vec::new(),
                dirty: true,
            })?;
            self.store.set_note_words(&id, &held.title, &held.doc.plain_text())?;
        }
        // The old page's rows, its unsent state with them: the copy holds
        // the text now.
        self.store.remove_note_page(&old)?;
        self.sink.list_changed();
        Ok(())
    }

    /// `section` when it is still there in a notebook the person can
    /// change, else the first section that is; `section` itself when the
    /// person has none (the page then waits on the device).
    fn writable_section(&self, section: i64) -> Result<i64, Error> {
        Ok(self.default_section(Some(section))?.unwrap_or(section))
    }

    /// Sends the queued changes in order, until Hearth cannot be reached.
    pub async fn send_outbox(&self, api: &Client) -> Result<(), Error> {
        if self.send_queue(api).await?.offline { Err(Error::Api(ApiError::Offline)) } else { Ok(()) }
    }

    /// One pass over the queue, oldest first: each change sent, then gone
    /// (Hearth's 404: already done) or kept as refused. The queue is read
    /// again after each change, since making a folder rewrites the later
    /// changes that name it. Pages not on Hearth yet wait for their
    /// session; a change naming a folder Hearth would not make is refused
    /// unsent.
    pub(crate) async fn send_queue(&self, api: &Client) -> Result<Sent, Error> {
        let mut sent = Sent::default();
        let mut done: HashSet<i64> = HashSet::new();
        loop {
            let next = self
                .store
                .note_outbox()?
                .into_iter()
                // A capture's parts are sent after its page (send_captures).
                .find(|o| {
                    !o.refused
                        && !o.page.starts_with("local-")
                        && !crate::capture::is_capture(&o.kind)
                        && !done.contains(&o.n)
                });
            let Some(o) = next else { break };
            done.insert(o.n);
            if folders::names_placeholder(&o) {
                self.store.refuse_note_out(o.n, "Its notebook or section is not on Hearth")?;
                if o.kind.ends_with("-new") {
                    self.unmade(&o)?;
                }
                continue;
            }
            let r = if folders::is_folder(&o.kind) {
                self.send_folder(api, &o, &mut sent).await
            } else {
                self.send_page_change(api, &o).await
            };
            let e = match r {
                Ok(()) => continue,
                Err(Error::Api(e)) => e,
                Err(e) => return Err(e),
            };
            match e {
                ApiError::Api { status: 404, .. } => self.store.remove_note_out(o.n)?,
                ApiError::Offline => {
                    sent.offline = true;
                    break;
                }
                e @ (ApiError::SignedOut | ApiError::Wiped | ApiError::UpdateRequired) => return Err(e.into()),
                e => {
                    self.store.refuse_note_out(o.n, &e.to_string())?;
                    if o.kind.ends_with("-new") {
                        self.unmade(&o)?;
                    }
                    sent.refused.push((o.n, e));
                }
            }
        }
        Ok(sent)
    }

    /// Sends one queued page change; done, it leaves the queue.
    async fn send_page_change(&self, api: &Client, o: &hearth_core_store::NoteOut) -> Result<(), Error> {
        match o.kind.as_str() {
            "delete" => api.notes_page_delete(&o.page).await?,
            "change" => {
                let c: Change = serde_json::from_str(&o.arg).unwrap_or_default();
                let change = types::NotePageChange {
                    section_id: c.section,
                    add_tag: c.add_tag,
                    remove_tag: c.remove_tag,
                    ..Default::default()
                };
                api.notes_page_change(&o.page, &change).await?;
            }
            _ => {}
        }
        Ok(self.store.remove_note_out(o.n)?)
    }

    /// The section a new note goes into: `section` when given; else the
    /// last one a note was made in, if it is still there and editable;
    /// else the first editable section outside a diary, which holds only
    /// its days. None: the person has none (the default folder is made
    /// online by [`Notes::ensure_notes_folder`]).
    pub fn default_section(&self, last: Option<i64>) -> Result<Option<i64>, Error> {
        let books = self.store.note_books()?;
        let editable = |s: &NoteSection| books.iter().find(|b| b.id == s.book && b.can_edit);
        let sections = self.store.note_sections()?;
        let ok = |id: i64| sections.iter().any(|s| s.id == id && editable(s).is_some());
        if let Some(l) = last.filter(|l| ok(*l)) {
            return Ok(Some(l));
        }
        Ok(sections.iter().find(|s| editable(s).is_some_and(|b| !b.diary)).map(|s| s.id))
    }

    /// The default folder on the device: the section Hearth marks as the
    /// default (Notes in the notebook Notes). None before Hearth has made
    /// it, or before the device has listed the notebooks since.
    pub fn notes_folder(&self) -> Result<Option<i64>, Error> {
        Ok(default_folder_of(&self.store.note_sections()?))
    }

    /// The default folder from Hearth, which makes it when missing
    /// (`POST /notes/default`); the notebooks are read again so the device
    /// lists it with its mark. Answers the section.
    pub async fn ensure_notes_folder(&self, api: &Client) -> Result<i64, Error> {
        if let Some(s) = self.notes_folder()? {
            return Ok(s);
        }
        let made = api.notes_default().await?;
        self.refresh(api).await?;
        Ok(made.section_id)
    }

    /// The section a Quick Note or a capture goes into, from the device
    /// alone (never waiting on Hearth): the inbox when the device knows
    /// it, else [`INBOX_PENDING`].
    pub fn inbox_now(&self) -> Result<i64, Error> {
        Ok(inbox_on_device(&self.store)?.unwrap_or(INBOX_PENDING))
    }

    /// A new, empty page in `section`, made on the device at once: Hearth
    /// makes it once it has a title or words (an empty one is dropped).
    pub fn new_page(&self, section: i64) -> Result<NotePageRow, Error> {
        let row = row_new(local_id(hearth_core_store::now_ms()), section);
        self.store.put_note_page(&row)?;
        self.sink.list_changed();
        Ok(row)
    }

    /// Opens a page: from the device at once; the session's run loop
    /// brings it up to date. A page already open is the same session.
    pub fn open(&self, id: &str) -> Result<Arc<PageSession>, Error> {
        if let Some(s) = self.session_of(id) {
            return Ok(s);
        }
        let row = self.store.note_page(id)?.ok_or(Error::NotFound)?;
        let s = PageSession::open(self.store.clone(), self.sink.clone(), &row.page)?;
        self.open.lock().unwrap_or_else(|e| e.into_inner()).insert(id.to_string(), Arc::downgrade(&s));
        Ok(s)
    }

    /// The open session of a page, if any (a closed one is not: its run
    /// has ended or is ending, and a new open starts afresh from the
    /// device).
    fn session_of(&self, id: &str) -> Option<Arc<PageSession>> {
        let mut open = self.open.lock().unwrap_or_else(|e| e.into_inner());
        open.retain(|_, w| w.upgrade().is_some_and(|s| !s.is_closed()));
        let now = open.values().filter_map(Weak::upgrade).find(|s| s.id() == id);
        // A page made on the device may be asked for by the id it was
        // opened with, just after it got Hearth's.
        now.or_else(|| open.get(id).and_then(Weak::upgrade))
    }

    /// A page closed with nothing in it: a page made on the device is
    /// dropped (never made on Hearth).
    pub fn drop_if_empty(&self, s: &PageSession) -> Result<bool, Error> {
        let id = s.id();
        let empty =
            s.title().trim().is_empty() && s.blocks().iter().all(|b| b.kind.has_text() && b.plain().trim().is_empty());
        if id.starts_with("local-") && empty && !s.is_wanted() && !self.has_captures(&id)? {
            self.store.remove_note_page(&id)?;
            self.sink.list_changed();
            return Ok(true);
        }
        Ok(false)
    }

    /// Deletes a page (to Hearth's trash): gone from the device at once,
    /// queued while Hearth cannot be reached.
    pub async fn delete(&self, api: &Client, id: &str) -> Result<(), Error> {
        self.store.remove_note_page(id)?;
        self.drop_captures(id)?;
        self.sink.list_changed();
        if id.starts_with("local-") {
            return Ok(());
        }
        match api.notes_page_delete(id).await {
            Ok(()) | Err(ApiError::Api { status: 404, .. }) => Ok(()),
            Err(ApiError::Offline) => {
                self.store.push_note_out(id, "delete", "{}")?;
                Ok(())
            }
            Err(e) => Err(e.into()),
        }
    }

    /// Moves a page into another section: at once on the device, queued
    /// while Hearth cannot be reached.
    pub async fn move_to(&self, api: &Client, id: &str, section: i64) -> Result<(), Error> {
        let Some(mut row) = self.store.note_page(id)?.map(|l| l.page) else { return Err(Error::NotFound) };
        row.section = section;
        row.day = if self.store.note_section_is_diary(section)? {
            split_day(&row.title).map(|d| d.day.to_string()).unwrap_or_default()
        } else {
            String::new()
        };
        self.store.put_note_page(&row)?;
        self.sink.list_changed();
        if id.starts_with("local-") {
            return Ok(());
        }
        let change = types::NotePageChange { section_id: Some(section), ..Default::default() };
        match api.notes_page_change(id, &change).await {
            Ok(_) => Ok(()),
            Err(ApiError::Offline) => {
                let arg =
                    serde_json::to_string(&Change { section: Some(section), ..Change::default() }).unwrap_or_default();
                self.store.push_note_out(id, "change", &arg)?;
                Ok(())
            }
            Err(e) => Err(e.into()),
        }
    }

    /// Pins or unpins a page on this device.
    pub fn pin(&self, id: &str, on: bool) -> Result<(), Error> {
        self.store.set_note_pin(id, on)?;
        self.sink.list_changed();
        Ok(())
    }

    /// The changes Hearth refused, for the person to see and drop.
    pub fn refused(&self) -> Result<Vec<hearth_core_store::NoteOut>, Error> {
        Ok(self.store.note_outbox()?.into_iter().filter(|o| o.refused).collect())
    }

    /// Drops a refused change.
    pub fn drop_refused(&self, n: i64) -> Result<(), Error> {
        Ok(self.store.remove_note_out(n)?)
    }

    /// Adds a file the person chose (a picture, an attachment, a scan) to
    /// a page: stored beside it, the page made on Hearth first when it is
    /// not there yet. Answers what the line put in at the caret points at.
    /// None: the core puts the line in itself, at the page's end, later
    /// when Hearth cannot be reached now (the file waits as a capture's
    /// does), or at once when the page was left meanwhile.
    pub async fn attach_file(
        &self,
        api: &Client,
        page: &str,
        local: &std::path::Path,
        name: &str,
        picture: bool,
    ) -> Result<Option<String>, Error> {
        let open = self.session_of(page);
        let mut page = page.to_string();
        let sent = async {
            if let Some(s) = &open {
                page = s.on_hearth(api).await?;
            }
            self.add_file(api, &page, local, name).await
        }
        .await;
        match sent {
            Ok(src) if open.as_ref().is_some_and(|s| s.is_closed()) => {
                self.put_line(api, &page, local, name, picture, &src).await?;
                Ok(None)
            }
            Ok(src) => Ok(Some(src)),
            Err(Error::Api(ApiError::Offline) | Error::NotOnHearth) => {
                // The id may have changed while the file was on its way.
                let page = open.as_ref().map_or(page, |s| s.id());
                self.queue_copy(&page, local, name, picture)?;
                if let Some(s) = self.session_of(&page) {
                    // An empty new note is kept too, for the file.
                    s.persist()?;
                }
                Ok(None)
            }
            Err(e) => Err(e),
        }
    }

    /// Stores a file for a page (a picture, an attachment, a scan) beside
    /// it in its notebook. Answers what the page points at.
    pub async fn add_file(
        &self,
        api: &Client,
        page: &str,
        local: &std::path::Path,
        name: &str,
    ) -> Result<String, Error> {
        if page.starts_with("local-") {
            return Err(Error::NotOnHearth);
        }
        let len = std::fs::metadata(local).map_err(|e| Error::Internal(format!("{}: {e}", local.display())))?.len();
        let req = api.notes_page_file_request(page, name);
        let a = api.send_file(&req, local, 0, len).await?;
        if let Some(e) = a.refusal() {
            return Err(e.into());
        }
        // Hearth's NoteResource: what the page's Markdown points at.
        #[derive(serde::Deserialize)]
        struct Resource {
            src: String,
        }
        let r: Resource = a.decode("notes-page-file")?;
        Ok(r.src)
    }

    /// A file a page points at (its path in Files), on the device: kept
    /// from before (a page's files never change once stored: their names
    /// are new each time), else fetched now.
    pub async fn file(&self, api: &Client, path: &str) -> Result<PathBuf, Error> {
        let local = self.cached(path)?;
        if local.exists() {
            return Ok(local);
        }
        let part = local.with_extension("part");
        let a = api.fetch_to(&api.files_download_request(Some(path), None, None, None, None, None), &part).await?;
        if let Some(e) = a.refusal() {
            let _ = std::fs::remove_file(&part);
            return Err(e.into());
        }
        std::fs::rename(&part, &local).map_err(|e| Error::Internal(e.to_string()))?;
        Ok(local)
    }

    /// Where a page's file (`path` in Files) is kept on the device.
    pub(crate) fn cached(&self, path: &str) -> Result<PathBuf, Error> {
        let dir = self.dir.join("notes-files");
        std::fs::create_dir_all(&dir).map_err(|e| Error::Internal(e.to_string()))?;
        let ext = path.rsplit_once('.').map(|(_, e)| e).filter(|e| e.len() <= 8).unwrap_or("bin");
        Ok(dir.join(format!("{:016x}.{ext}", fnv(path))))
    }

    /// The account's folder (captures' files wait in it).
    pub(crate) fn dir(&self) -> &std::path::Path {
        &self.dir
    }

    /// The store and the sink, for the capture module.
    pub(crate) fn store(&self) -> &Arc<Store> {
        &self.store
    }

    pub(crate) fn sink(&self) -> &Arc<dyn NotesSink> {
        &self.sink
    }

    /// The open session of a page, if any (see `session_of`), for the
    /// capture module.
    pub(crate) fn open_session(&self, id: &str) -> Option<Arc<PageSession>> {
        self.session_of(id)
    }

    /// A new, empty drawing for a page, `column` units wide (the column
    /// it is drawn in). Answers its src.
    pub async fn new_ink(&self, api: &Client, page: &str, column: f64) -> Result<String, Error> {
        // A drawing in a new note: the note is made on Hearth first.
        let page = match self.session_of(page) {
            Some(s) => s.on_hearth(api).await?,
            None => page.to_string(),
        };
        let file = self.stage(&ink::to_svg(&Ink::new_for_column(column)))?;
        let src = self.add_file(api, &page, &file, "ink.ink.svg").await;
        let _ = std::fs::remove_file(&file);
        src
    }

    /// Writes text to a staging file in the account's folder.
    pub(crate) fn stage(&self, text: &str) -> Result<PathBuf, Error> {
        let dir = self.dir.join("notes-staging");
        std::fs::create_dir_all(&dir).map_err(|e| Error::Internal(e.to_string()))?;
        let p = dir.join(format!("{}.svg", rand::random::<u64>()));
        std::fs::write(&p, text).map_err(|e| Error::Internal(e.to_string()))?;
        Ok(p)
    }

    /// A page's document from Hearth, read only (no session): for a
    /// preview.
    pub async fn fetch_doc(&self, api: &Client, id: &str) -> Result<Node, Error> {
        Ok(from_api_doc(&api.notes_page(id).await?.doc))
    }

    /// Writes a whole document as a new page in `section` (a Quick Note
    /// from the share sheet, made with its content at once).
    pub async fn create_with(&self, api: &Client, section: i64, title: &str, doc: &Node) -> Result<String, Error> {
        let p = api
            .notes_page_create(section, &types::NewNotePage { title: title.into(), doc: Some(to_api_doc(doc)) })
            .await?;
        self.refresh_section(api, section).await?;
        Ok(p.id)
    }

    /// One section's pages again.
    pub async fn refresh_section(&self, api: &Client, section: i64) -> Result<(), Error> {
        let rows = self.pages_from(api, section).await?;
        self.store.put_note_pages(section, &rows)?;
        self.sink.list_changed();
        Ok(())
    }
}

/// The default folder among `sections`: the one Hearth marks as the
/// default. Hearth alone decides which it is (the apps never guess).
pub fn default_folder_of(sections: &[NoteSection]) -> Option<i64> {
    sections.iter().find(|s| s.default).map(|s| s.id)
}

/// One's own first notebook one may change, if the device knows one; no
/// diary, which takes no sections.
fn own_book(store: &Store) -> Result<Option<i64>, Error> {
    Ok(store.note_books()?.into_iter().find(|b| !b.shared && b.can_edit && !b.diary).map(|b| b.id))
}

/// The inbox, if the device knows it: Quick Notes in one's own first
/// notebook.
fn inbox_on_device(store: &Store) -> Result<Option<i64>, Error> {
    let Some(book) = own_book(store)? else { return Ok(None) };
    Ok(store.note_sections()?.into_iter().find(|s| s.book == book && s.name == QUICK_SECTION).map(|s| s.id))
}

/// The inbox on Hearth, made when missing (with a notebook when one has
/// none), the pages waiting for it ([`INBOX_PENDING`]) moved in. Answers
/// its id. Hearth's notebooks are read first when the device does not
/// know the inbox, so a device that has not listed them yet never makes
/// a second one.
pub(crate) async fn ensure_inbox(store: &Store, sink: &Arc<dyn NotesSink>, api: &Client) -> Result<i64, Error> {
    let known = match inbox_on_device(store)? {
        Some(id) => Some(id),
        None => {
            load_tree(store, api).await?;
            inbox_on_device(store)?
        }
    };
    let id = match known {
        Some(id) => id,
        None => {
            let book = match own_book(store)? {
                Some(b) => b,
                None => {
                    api.notes_notebook_create(&types::NNotebookBodyBody { name: FIRST_NOTEBOOK.into(), kind: None })
                        .await?
                        .id
                }
            };
            let s =
                api.notes_section_create(book, &types::NSectionCreateInputBody { name: QUICK_SECTION.into() }).await?;
            load_tree(store, api).await?;
            s.id
        }
    };
    store.move_note_section_pages(INBOX_PENDING, id)?;
    sink.list_changed();
    Ok(id)
}

/// Hearth's notebooks and sections into the store (pages of sections
/// gone go too). Answers the sections.
async fn load_tree(store: &Store, api: &Client) -> Result<Vec<NoteSection>, Error> {
    let books = api.notes_notebooks().await?.notebooks;
    let mut rows = Vec::new();
    let mut sections = Vec::new();
    for b in &books {
        rows.push(NoteBook {
            id: b.id,
            name: b.name.clone(),
            color: b.color.clone(),
            path: b.path.clone(),
            shared: b.shared,
            owner: b.owner.clone().unwrap_or_default(),
            can_edit: b.can_edit,
            default: b.default.unwrap_or(false),
            diary: b.kind.as_deref() == Some(DIARY),
        });
        for s in &b.sections {
            sections.push(NoteSection {
                id: s.id,
                book: b.id,
                name: s.name.clone(),
                color: s.color.clone(),
                default: s.default.unwrap_or(false),
            });
        }
    }
    store.put_note_tree(&rows, &sections)?;
    Ok(sections)
}

/// A page's file joined with a relative src (`../_resources/x.png`), as
/// the web's resolvePath: the file's path in Files.
pub fn resolve_src(page_path: &str, src: &str) -> String {
    let mut parts: Vec<&str> = page_path.split('/').filter(|p| !p.is_empty()).collect();
    parts.pop();
    for s in src.split('/') {
        match s {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    format!("/{}", parts.join("/"))
}

/// A page as Hearth lists it.
fn row_from(p: &types::NotePageInfo, section: i64) -> NotePageRow {
    NotePageRow {
        id: p.id.clone(),
        section,
        title: p.title.clone(),
        snippet: snippet_of(&p.snippet),
        created: millis(&p.created),
        updated: millis(&p.updated),
        level: p.level,
        placed: p.placed,
        day: p.day.clone().unwrap_or_default(),
    }
}

/// An empty page made now.
fn row_new(id: String, section: i64) -> NotePageRow {
    let now = hearth_core_store::now_ms();
    NotePageRow {
        id,
        section,
        title: String::new(),
        snippet: String::new(),
        created: now,
        updated: now,
        level: 0,
        placed: false,
        day: String::new(),
    }
}

/// The id of a page made on the device at `now` (Hearth gives it its own
/// once it is made there).
fn local_id(now: i64) -> String {
    format!("local-{now}-{:06x}", rand::random::<u32>() & 0xffffff)
}

/// FNV-1a: a short, stable name for a cached file.
pub(crate) fn fnv(s: &str) -> u64 {
    s.bytes().fold(0xcbf29ce484222325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100000001b3))
}

/// Joins futures without a dependency: polls each until all are done.
async fn join_all<F: std::future::Future>(fs: Vec<F>) -> Vec<F::Output> {
    use std::pin::Pin;
    use std::task::Poll;
    let mut fs: Vec<Pin<Box<F>>> = fs.into_iter().map(Box::pin).collect();
    let mut out: Vec<Option<F::Output>> = fs.iter().map(|_| None).collect();
    std::future::poll_fn(|cx| {
        let mut pending = false;
        for (i, f) in fs.iter_mut().enumerate() {
            if out[i].is_none() {
                match f.as_mut().poll(cx) {
                    Poll::Ready(v) => out[i] = Some(v),
                    Poll::Pending => pending = true,
                }
            }
        }
        if pending { Poll::Pending } else { Poll::Ready(()) }
    })
    .await;
    out.into_iter().map(|o| o.expect("every future finished")).collect()
}

#[cfg(test)]
mod notes_folder_tests {
    use super::*;

    fn section(id: i64, name: &str, default: bool) -> NoteSection {
        NoteSection { id, book: 1, name: name.into(), color: String::new(), default }
    }

    /// The default folder is the section Hearth marks, whatever its name;
    /// none when Hearth marks none (the device does not guess).
    #[test]
    fn the_default_folder_is_hearths_mark() {
        let marked = [section(10, "Ideas", false), section(20, "Notes", true)];
        assert_eq!(default_folder_of(&marked), Some(20));
        assert_eq!(default_folder_of(&[section(10, "Notes", false)]), None);
    }
}
