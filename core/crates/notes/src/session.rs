//! One open page: what the editor draws (the title and the blocks), its
//! edits turned into Yjs updates, and the work behind it while it is open
//! ([`PageSession::run`]): bringing the page up to date with Hearth,
//! sending the edits to Hearth's relay as they are made, taking the other
//! editors' updates from Hearth's event stream, and saving the page's
//! file a moment after typing stops, as the web editor does
//! (web/src/screens/notes/collab.ts and PageEditor.tsx in Hearth).
//!
//! Everything the editor calls is synchronous and touches only memory:
//! a keystroke never waits for the store or the network. The run loop
//! keeps the store and Hearth in step behind it.

use crate::blocks::{self, Block, Splice};
use crate::diary::split_day;
use crate::doc::Node;
use crate::history::History;
use crate::merge::merge3;
use crate::ycodec::YPage;
use crate::{Error, NotesSink, b64, from_api_doc, millis, passing, snippet_of, tags, to_api_doc};
use hearth_core_api::{Client, Error as ApiError, Heard, Subscription, types};
use hearth_core_store::{NoteBody, NotePageRow, Store};
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::Notify;

/// How long after the last edit the page's file is written (the web's
/// SAVE_AFTER).
pub const SAVE_AFTER: Duration = Duration::from_millis(1500);

/// How often presence is told again while the page is open (Hearth
/// forgets a viewer after 70 s).
const PRESENCE_EVERY: Duration = Duration::from_secs(30);

/// How long the loop waits before trying Hearth again after it could
/// not be reached (doubling up to a minute).
const RETRY_FIRST: Duration = Duration::from_secs(2);

/// A page as the device holds it, for keeping it as a page of its own
/// when Hearth refuses its edits (sync.rs, `refused_page`).
pub(crate) struct Held {
    /// The title.
    pub(crate) title: String,
    /// The document, the device's edits in it.
    pub(crate) doc: Node,
    /// It differs from what was last agreed with Hearth.
    pub(crate) changed: bool,
}

/// The request that makes a page made on the device on Hearth, as it was
/// first sent. Every try sends this one, under its key, and what was typed
/// or moved since follows as changes of the page: an answer that was lost
/// may have been to the first try, and the page then holds what that one
/// said.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Ask {
    /// Hearth's Idempotency-Key: 16 random bytes in hex.
    key: String,
    section: i64,
    /// The title as typed (empty: `title` is the first line).
    typed: String,
    title: String,
    doc: Node,
}

/// What a run holds of Hearth's live side between its turns.
struct Live {
    /// The account's live connection (none for a closed page's run, which
    /// only sends and saves).
    sub: Option<Subscription>,
    /// The updates sent before this device joined the page (or while it
    /// could not hear them) were read: false at first, after Hearth could
    /// not be reached, and when the connection opens again.
    caught_up: bool,
    /// When presence was last told.
    last_presence: Option<Instant>,
}

/// An open page.
pub struct PageSession {
    store: Arc<Store>,
    sink: Arc<dyn NotesSink>,
    inner: Mutex<Inner>,
    /// A local edit or title change was made (the loop sends it).
    edited: Notify,
    closed: AtomicBool,
    /// A run loop is going (one per session: a second would create a page
    /// made on the device twice, and send every edit twice).
    running: AtomicBool,
    /// Held while the page is made on Hearth: its run loop and a file
    /// added to it may both ask for that, and it is made once.
    making: tokio::sync::Mutex<()>,
    /// A file was added to the page: it is made on Hearth, and not dropped
    /// when left, though nothing is written in it yet.
    wanted: AtomicBool,
}

/// The page's state in memory.
struct Inner {
    /// The page's id (changes once when a page made on the device gets
    /// Hearth's).
    id: String,
    title: String,
    /// The title changed and Hearth has not been told.
    title_dirty: bool,
    can_edit: bool,
    path: String,
    y: YPage,
    /// The document the Yjs state holds (y.read(), kept rather than read
    /// again after each edit).
    doc: Node,
    blocks: Vec<Block>,
    /// Where each top-level node's blocks start.
    tops: Vec<usize>,
    /// Changes from elsewhere not yet taken by the editor.
    remote: Vec<Splice>,
    /// The person's own steps, for Undo and Redo (history.rs).
    history: History,
    /// The document and file as last agreed with Hearth.
    base_doc: Node,
    etag: String,
    base_sv: Vec<u8>,
    /// Every relayed update up to seq is in `y`; `applied` holds numbers
    /// above it that arrived out of order.
    seq: i64,
    applied: BTreeSet<i64>,
    /// What Hearth's relay holds (a state vector).
    acked: Vec<u8>,
    /// Edits Hearth has not written into the file.
    dirty: bool,
    /// Edits not yet sent to the relay.
    unsent: bool,
    last_edit: Instant,
    /// Hearth has a live co-editing state for this page that `y` follows.
    live: bool,
    /// The page has been brought up to date with Hearth in this session.
    synced: bool,
    /// The request that makes the page, once sent and not yet answered.
    ask: Option<Ask>,
}

impl PageSession {
    /// The page from the device: its kept body, or (never opened here)
    /// an empty page to be filled by the first sync.
    pub(crate) fn open(
        store: Arc<Store>,
        sink: Arc<dyn NotesSink>,
        row: &NotePageRow,
    ) -> Result<Arc<PageSession>, Error> {
        let body = store.note_body(&row.id)?;
        let title_dirty = body.as_ref().is_some_and(|b| b.title_dirty);
        let ask = body.as_ref().and_then(|b| serde_json::from_str(&b.ask).ok());
        let (y, base_doc, etag, path, can_edit, base_sv, seq, acked, dirty) = match body {
            Some(b) => {
                let y = YPage::from_state(&b.state).map_err(|e| Error::Internal(e.to_string()))?;
                let base: Node = serde_json::from_str(&b.base_doc).unwrap_or_else(|_| Node::empty_doc());
                (y, base, b.etag, b.path, b.can_edit, b.base_sv, b.yseq, b.acked, b.dirty)
            }
            None => {
                let y = YPage::new();
                let doc = Node::empty_doc();
                if row.id.starts_with("local-") {
                    y.seed(&doc);
                }
                (y, doc, String::new(), String::new(), true, Vec::new(), 0, Vec::new(), row.id.starts_with("local-"))
            }
        };
        let doc = y.read();
        let (blocks, tops) = blocks::flatten_nodes(&doc.content);
        // Files added offline to a new note with no words in it: the note
        // is still to be made on Hearth.
        let wanted = row.id.starts_with("local-")
            && store.note_outbox()?.iter().any(|o| o.page == row.id && crate::capture::is_capture(&o.kind));
        Ok(Arc::new(PageSession {
            store,
            sink,
            inner: Mutex::new(Inner {
                id: row.id.clone(),
                title: row.title.clone(),
                title_dirty,
                can_edit,
                path,
                y,
                doc,
                blocks,
                tops,
                remote: Vec::new(),
                history: History::default(),
                base_doc,
                etag,
                base_sv,
                seq,
                applied: BTreeSet::new(),
                acked,
                dirty,
                unsent: dirty,
                last_edit: Instant::now(),
                live: false,
                synced: false,
                ask,
            }),
            edited: Notify::new(),
            closed: AtomicBool::new(false),
            running: AtomicBool::new(false),
            making: tokio::sync::Mutex::new(()),
            wanted: AtomicBool::new(wanted),
        }))
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The page's id now.
    pub fn id(&self) -> String {
        self.lock().id.clone()
    }

    /// The page's title.
    pub fn title(&self) -> String {
        self.lock().title.clone()
    }

    /// The person may edit the page.
    pub fn can_edit(&self) -> bool {
        self.lock().can_edit
    }

    /// The page's file in the person's Files (empty until Hearth has it).
    pub fn path(&self) -> String {
        self.lock().path.clone()
    }

    /// The page's blocks as they are now.
    pub fn blocks(&self) -> Vec<Block> {
        self.lock().blocks.clone()
    }

    /// Changes made elsewhere since the last call, in order, for the
    /// editor to apply to what it shows.
    pub fn take_remote(&self) -> Vec<Splice> {
        std::mem::take(&mut self.lock().remote)
    }

    /// The editor replaced `remove` blocks at `at` with `insert`. Answers
    /// a correction when the page holds the change in another form (a
    /// list's depth evened out, a new list marked): the editor applies it
    /// to stay in step.
    pub fn edit(&self, at: usize, remove: usize, insert: Vec<Block>) -> Result<Option<Splice>, Error> {
        self.change(at, remove, insert, true)
    }

    /// Undoes the person's last step (history.rs); answers the change made
    /// to the page, for the editor to apply as it applies others'
    /// changes. None: nothing to undo (or the page no longer holds it).
    pub fn undo(&self) -> Result<Option<Splice>, Error> {
        let step = {
            let mut g = self.lock();
            let inner = &mut *g;
            match inner.history.take_undo(&inner.blocks) {
                Some(s) => s,
                None => return Ok(None),
            }
        };
        let before = self.blocks();
        self.change(step.at, step.after.len(), step.before.clone(), false)?;
        let mut g = self.lock();
        let splice = blocks::diff(&before, &g.blocks);
        // Redo puts back what Undo took, from what the page now holds.
        let now = g.blocks[splice.at..splice.at + splice.insert.len()].to_vec();
        let took = before[splice.at..splice.at + splice.remove].to_vec();
        g.history.undone(crate::history::Step { at: splice.at, before: now, after: took });
        Ok((!splice.is_empty()).then_some(splice))
    }

    /// Makes again the step last undone; answers the change as
    /// [`PageSession::undo`] does.
    pub fn redo(&self) -> Result<Option<Splice>, Error> {
        let step = {
            let mut g = self.lock();
            let inner = &mut *g;
            match inner.history.take_redo(&inner.blocks) {
                Some(s) => s,
                None => return Ok(None),
            }
        };
        let before = self.blocks();
        self.change(step.at, step.before.len(), step.after.clone(), false)?;
        let mut g = self.lock();
        let splice = blocks::diff(&before, &g.blocks);
        let now = g.blocks[splice.at..splice.at + splice.insert.len()].to_vec();
        let was = before[splice.at..splice.at + splice.remove].to_vec();
        g.history.redone(crate::history::Step { at: splice.at, before: was, after: now });
        Ok((!splice.is_empty()).then_some(splice))
    }

    /// Anything to undo.
    pub fn can_undo(&self) -> bool {
        let g = self.lock();
        g.can_edit && g.history.can_undo()
    }

    /// Anything to redo.
    pub fn can_redo(&self) -> bool {
        let g = self.lock();
        g.can_edit && g.history.can_redo()
    }

    /// The next edit starts a step of its own (a paste, the caret moved
    /// to another place).
    pub fn undo_cut(&self) {
        self.lock().history.cut();
    }

    /// An edit: made to the page and sent; `mine`: the person's own, kept
    /// as a step for Undo.
    fn change(&self, at: usize, remove: usize, insert: Vec<Block>, mine: bool) -> Result<Option<Splice>, Error> {
        let mut g = self.lock();
        if !g.can_edit {
            return Err(Error::ReadOnly);
        }
        if at + remove > g.blocks.len() {
            return Err(Error::Internal(format!("edit {at}+{remove} past {} blocks", g.blocks.len())));
        }
        // A page always keeps a line (ProseMirror's document holds one
        // block at least).
        let insert =
            if remove == g.blocks.len() && insert.is_empty() { vec![Block::paragraph(vec![])] } else { insert };
        // Only the top-level nodes the edit touches, with one on each
        // side (a new item may join the list before it; a removed line
        // may join the lists around it), are built again: their blocks
        // start and end at node boundaries the edit cannot move.
        let inner = &mut *g;
        let n = inner.tops.len();
        let node_of = |b: usize| inner.tops.partition_point(|&s| s <= b).saturating_sub(1);
        let (t0, t1) = if n == 0 {
            (0, 0)
        } else {
            (node_of(at).saturating_sub(1), (node_of((at + remove).max(1) - 1).max(node_of(at)) + 2).min(n))
        };
        let b0 = inner.tops.get(t0).copied().unwrap_or(0);
        let b1 = inner.tops.get(t1).copied().unwrap_or(inner.blocks.len());
        let mut wanted: Vec<Block> = Vec::with_capacity(b1 - b0 - remove + insert.len());
        wanted.extend_from_slice(&inner.blocks[b0..at]);
        wanted.extend(insert);
        wanted.extend_from_slice(&inner.blocks[at + remove..b1]);
        let nodes: Vec<Node> = blocks::build(&wanted).into_iter().map(Node::normalized).collect();
        let update = inner.y.reconcile_top(t0 as u32, &inner.doc.content[t0..t1], &nodes);
        let (held, starts) = blocks::flatten_nodes(&nodes);
        let mut fix = blocks::diff(&wanted, &held);
        fix.at += b0;
        // The node and block lists with the run replaced; the starts after
        // it move by the change in length.
        let grow = held.len() as isize - (b1 - b0) as isize;
        if mine {
            inner.history.record(b0, &inner.blocks[b0..b1], &held, Instant::now());
        }
        inner.doc.content.splice(t0..t1, nodes);
        inner.blocks.splice(b0..b1, held);
        let after: Vec<usize> = inner.tops[t1..].iter().map(|&s| (s as isize + grow) as usize).collect();
        inner.tops.truncate(t0);
        inner.tops.extend(starts.into_iter().map(|s| s + b0));
        inner.tops.extend(after);
        #[cfg(debug_assertions)]
        {
            // The run rebuilt alone is what the whole page rebuilt gives.
            let whole = blocks::build_doc(&inner.blocks).normalized();
            debug_assert_eq!(whole.content, inner.doc.content, "an edit's run rebuilt alone differs");
        }
        if !update.is_empty() {
            inner.dirty = true;
            inner.unsent = true;
            inner.last_edit = Instant::now();
        }
        drop(g);
        self.edited.notify_one();
        Ok((!fix.is_empty()).then_some(fix))
    }

    /// Lines added at the end of the page by the core's own work (a
    /// capture's picture once Hearth has it): made as an edit, and handed
    /// to an open editor as a change from elsewhere. A page whose only
    /// line is empty takes them in its place.
    pub fn append(&self, lines: Vec<Block>) -> Result<(), Error> {
        let before = self.blocks();
        let blank = before.len() == 1 && before[0].kind.has_text() && before[0].plain().trim().is_empty();
        let (at, remove) = if blank { (0, 1) } else { (before.len(), 0) };
        self.change(at, remove, lines, false)?;
        let id = {
            let mut g = self.lock();
            let splice = blocks::diff(&before, &g.blocks);
            g.history.remote(&splice);
            g.remote.push(splice);
            g.id.clone()
        };
        self.sink.page_changed(&id);
        Ok(())
    }

    /// The page's tags: its own list, then those only in its text.
    pub fn tags(&self) -> Result<Vec<String>, Error> {
        let g = self.lock();
        Ok(tags::of_page(self.store.note_tags(&g.id)?, &g.doc))
    }

    /// The known tags to offer for what is typed, without the page's.
    pub fn tags_offered(&self, typed: &str) -> Result<Vec<String>, Error> {
        Ok(tags::offered(self.store.note_tag_list()?, &self.tags()?, typed))
    }

    /// Puts a tag, as typed, on the page's own list: on the device at once,
    /// to Hearth by [`PageSession::send_tags`]. One the page has already
    /// changes nothing.
    pub fn add_tag(&self, typed: &str) -> Result<(), Error> {
        let tag = tags::clean(typed)?;
        if !self.can_edit() {
            return Err(Error::ReadOnly);
        }
        if self.tags()?.iter().any(|t| tags::same(t, &tag)) {
            return Ok(());
        }
        tags::put_on(&self.store, &self.id(), &tag)?;
        self.sink.list_changed();
        Ok(())
    }

    /// Takes a tag off the page: from its own list (as
    /// [`PageSession::add_tag`]) and from its text, where the `#` goes and
    /// the word stays, a step of its own for Undo. Answers the change to
    /// the text, for the editor to apply as it applies others'.
    pub fn remove_tag(&self, tag: &str) -> Result<Option<Splice>, Error> {
        if !self.can_edit() {
            return Err(Error::ReadOnly);
        }
        if !self.tags()?.iter().any(|t| tags::same(t, tag)) {
            return Ok(None);
        }
        let before = self.blocks();
        if let Some(s) = tags::unhash(&before, tag) {
            self.undo_cut();
            self.change(s.at, s.remove, s.insert, true)?;
            self.undo_cut();
        }
        let change = blocks::diff(&before, &self.blocks());
        tags::take_off(&self.store, &self.id(), tag)?;
        self.sink.list_changed();
        Ok((!change.is_empty()).then_some(change))
    }

    /// Sends the tags put on and taken off (the app calls it after each,
    /// not waiting for it). Hearth out of reach: they wait, and the open
    /// page's run tries again. One refused is taken back, and the error
    /// answered.
    pub async fn send_tags(&self, api: &Client) -> Result<(), Error> {
        let sent = tags::send(&self.store, api, &self.id()).await;
        self.sink.list_changed();
        match sent {
            Err(e) if passing(&e) => {
                self.edited.notify_one();
                Ok(())
            }
            sent => sent,
        }
    }

    /// Renames the page (the editor's first line).
    pub fn set_title(&self, title: &str) {
        let mut g = self.lock();
        if g.title == title {
            return;
        }
        g.title = title.to_string();
        g.title_dirty = true;
        g.last_edit = Instant::now();
        drop(g);
        self.edited.notify_one();
    }

    /// Leaves the page. A run loop going sends and saves what is left,
    /// then ends. With none going (it ended on a refusal, or was never
    /// started) the page is kept on the device here, so nothing typed
    /// since the loop ended is lost; the next refresh sends it.
    pub fn close(&self) -> Result<(), Error> {
        self.lock().history.clear();
        self.closed.store(true, Ordering::SeqCst);
        self.edited.notify_one();
        // A loop ending at this very moment keeps the page itself on each
        // of its ways out; keeping it twice is harmless.
        if !self.running.load(Ordering::SeqCst) {
            self.persist()?;
        }
        Ok(())
    }

    /// The document as the Yjs state holds it (read from the state, not
    /// the copy kept beside it), for tests.
    #[cfg(test)]
    pub(crate) fn read_state(&self) -> Node {
        self.lock().y.read()
    }

    /// Whether the page was closed (its run has ended or is ending).
    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    /// Whether everything is with Hearth (nothing to send or save).
    pub fn settled(&self) -> bool {
        let g = self.lock();
        !g.dirty && !g.unsent && !g.title_dirty && !g.id.starts_with("local-")
    }

    /// What the page holds on the device now.
    pub(crate) fn held(&self) -> Held {
        let g = self.lock();
        Held { title: g.title.clone(), doc: g.doc.clone(), changed: g.title_dirty || g.doc != g.base_doc }
    }

    /// Keeps the page's state on the device (a crash loses nothing typed
    /// before this).
    pub(crate) fn persist(&self) -> Result<(), Error> {
        let g = self.lock();
        let body = NoteBody {
            id: g.id.clone(),
            base_doc: serde_json::to_string(&g.base_doc).unwrap_or_default(),
            etag: g.etag.clone(),
            path: g.path.clone(),
            can_edit: g.can_edit,
            base_sv: g.base_sv.clone(),
            yseq: g.seq,
            state: g.y.state(),
            acked: g.acked.clone(),
            dirty: g.dirty || g.unsent,
            title_dirty: g.title_dirty,
            ask: g.ask.as_ref().map(|a| serde_json::to_string(a).unwrap_or_default()).unwrap_or_default(),
        };
        let plain = g.doc.plain_text();
        let row = self.store.note_page(&g.id)?.map(|l| l.page);
        drop(g);
        self.store.put_note_body(&body)?;
        if let Some(mut row) = row {
            let snip = snippet_of(&plain);
            let title = self.title();
            if row.snippet != snip || row.title != title {
                row.snippet = snip;
                row.title = title.clone();
                if let Some(d) = split_day(&title).filter(|_| !row.day.is_empty()) {
                    // A diary's page renamed to another day.
                    row.day = d.day.to_string();
                }
                row.updated = millis_now();
                self.store.put_note_page(&row)?;
                self.sink.list_changed();
            }
            self.store.set_note_words(&body.id, &title, &plain)?;
        }
        Ok(())
    }

    /// The work behind the open page, until [`PageSession::close`]: the
    /// first sync, sending edits, others' updates, presence and saves.
    /// Answers when closed with everything sent and saved; with Offline
    /// (or Hearth's passing error) when closed and Hearth could not take
    /// what was left (it is kept on the device and sent by the next
    /// refresh); or, still open, with a refusal that trying again will not
    /// change. While the page is open, Hearth being unreachable never ends
    /// the run: it keeps the page on the device, waits and tries again.
    ///
    /// One run at a time: a second `run` while one is going answers at
    /// once (a screen's task restarted by the platform must not start a
    /// second loop: two loops made a new note on Hearth twice).
    ///
    /// `live` is the account's live connection, for others' updates while
    /// the page is open; a page closed already (sent and saved, then done)
    /// needs none.
    pub async fn run(self: Arc<Self>, api: Client, live: Option<Subscription>) -> Result<(), Error> {
        if self.running.swap(true, Ordering::SeqCst) {
            return Ok(());
        }
        struct Done<'a>(&'a AtomicBool);
        impl Drop for Done<'_> {
            fn drop(&mut self) {
                self.0.store(false, Ordering::SeqCst);
            }
        }
        let _done = Done(&self.running);
        let mut retry = RETRY_FIRST;
        let mut live = Live { sub: live, caught_up: false, last_presence: None };
        loop {
            let closing = self.closed.load(Ordering::SeqCst);
            match self.round(&api, closing, &mut live).await {
                Ok(true) => return Ok(()),
                Ok(false) => retry = RETRY_FIRST,
                // Hearth cannot be reached or cannot answer now, whichever
                // call of the round found it out (the step, the catch-up
                // after a stream opened, an event's own catch-up): what was
                // typed is kept on the device and the loop goes on, so the
                // edits made from here on are kept and sent too. Leaving
                // the loop here once left an open editor writing to memory
                // only.
                Err(e) if passing(&e) => {
                    self.persist()?;
                    live.caught_up = false;
                    // Signed out: nothing of it can be sent any more.
                    if closing || api.is_over() {
                        return Err(e);
                    }
                    tokio::select! {
                        _ = tokio::time::sleep(retry) => {}
                        _ = self.edited.notified() => {}
                    }
                    retry = (retry * 2).min(Duration::from_secs(60));
                }
                // Refused for good (the session ended, the page is gone or
                // no longer the person's to edit, a bug): kept on the
                // device, and the caller is told why the run ended.
                Err(e) => {
                    self.persist()?;
                    return Err(e);
                }
            }
        }
    }

    /// One turn of [`PageSession::run`]: the step, then (not closing)
    /// presence, the event stream and the wait for the next thing to do.
    /// Answers true when the page was closed and everything is with
    /// Hearth. Every call to Hearth of a turn fails through here, so the
    /// run handles them all in one place.
    async fn round(&self, api: &Client, closing: bool, live: &mut Live) -> Result<bool, Error> {
        let was_local = self.id().starts_with("local-");
        self.step(api, closing).await?;
        if was_local && !self.id().starts_with("local-") && !self.lock().synced {
            // A file added to an empty page made it on Hearth just now:
            // the next round brings it up to date.
            return Ok(false);
        }
        if closing {
            self.persist()?;
            let id = self.id();
            if !id.starts_with("local-") {
                let _ = api.notes_page_leave(&id).await;
            }
            return Ok(true);
        }
        let id = self.id();
        if id.starts_with("local-") {
            // Nothing on Hearth to listen to yet: wait for an edit.
            self.edited.notified().await;
            return Ok(false);
        }
        if live.last_presence.is_none_or(|t| t.elapsed() >= PRESENCE_EVERY) {
            // Joining is what makes Hearth send this device the page's
            // updates; a stream opened after it carries them.
            let _ = api.notes_page_join(&id).await;
            live.last_presence = Some(Instant::now());
        }
        if !live.caught_up {
            // Updates sent before the join, or while this device could not
            // hear them.
            self.catch_up(api).await?;
            live.caught_up = true;
        }
        let wait = self.next_wake();
        tokio::select! {
            _ = self.edited.notified() => {}
            _ = tokio::time::sleep(wait) => {}
            h = heard(&mut live.sub) => match h {
                Heard::Event(ev) => self.event(api, &ev.kind, &ev.data).await?,
                // The connection opened again: what was sent meanwhile.
                Heard::Resumed => live.caught_up = false,
            },
        }
        Ok(false)
    }

    /// How long until the next thing to do: the save after the last edit,
    /// or presence.
    fn next_wake(&self) -> Duration {
        let g = self.lock();
        if g.dirty || g.title_dirty { SAVE_AFTER.saturating_sub(g.last_edit.elapsed()) } else { PRESENCE_EVERY }
    }

    /// One round: sync once, create the page on Hearth, send what is
    /// unsent, rename, save when due (or now, when closing).
    async fn step(&self, api: &Client, closing: bool) -> Result<(), Error> {
        if self.lock().id.starts_with("local-") {
            if !self.has_content() {
                return Ok(());
            }
            self.make(api).await?;
        }
        if !self.lock().synced {
            self.sync(api).await?;
        }
        if self.lock().unsent {
            self.push(api).await?;
        }
        // Tags still waiting: put on before Hearth had the page, or while
        // it was out of reach. One refused is taken back already and no
        // reason to stop.
        if let Err(e) = tags::send(&self.store, api, &self.id()).await
            && passing(&e)
        {
            return Err(e);
        }
        let due = {
            let g = self.lock();
            closing || g.last_edit.elapsed() >= SAVE_AFTER
        };
        if due && self.lock().title_dirty {
            self.rename(api).await?;
        }
        if due && self.lock().dirty {
            if closing {
                // The last save of this session: others' updates still on
                // their way are taken first, so the file it writes is as
                // current as this device can make it.
                self.catch_up(api).await?;
            }
            self.save(api).await?;
        }
        Ok(())
    }

    /// The page's id on Hearth, for a file to be stored beside it: a page
    /// made on the device is made on Hearth first, empty or not.
    pub(crate) async fn on_hearth(&self, api: &Client) -> Result<String, Error> {
        self.wanted.store(true, Ordering::SeqCst);
        self.make(api).await?;
        // The loop, waiting for a first edit, goes on with Hearth's page.
        self.edited.notify_one();
        Ok(self.id())
    }

    /// Whether a file was added to the page (it stays, though nothing is
    /// written in it yet).
    pub(crate) fn is_wanted(&self) -> bool {
        self.wanted.load(Ordering::SeqCst)
    }

    /// Makes the page on Hearth unless it is there already.
    async fn make(&self, api: &Client) -> Result<(), Error> {
        let _one = self.making.lock().await;
        if self.id().starts_with("local-") { self.create(api).await } else { Ok(()) }
    }

    /// The page has a title, any words or a file added to it: a page made
    /// on the device is made on Hearth only then (an empty new note is
    /// dropped, as Apple Notes drops one).
    fn has_content(&self) -> bool {
        if self.is_wanted() {
            return true;
        }
        let g = self.lock();
        !g.title.trim().is_empty()
            || !g.doc.plain_text().trim().is_empty()
            || g.blocks.iter().any(|b| !b.kind.has_text())
    }

    /// Makes a page made on the device on Hearth, with what it holds now,
    /// in the section its row is in now (it may have been moved since it
    /// was opened). A section made on the device that Hearth has not made
    /// yet holds it back, as if Hearth could not be reached: the queued
    /// changes make the section first. A request whose answer never came is
    /// sent again as it was ([`Ask`]).
    async fn create(&self, api: &Client) -> Result<(), Error> {
        let (local, title, typed, doc, asked) = {
            let g = self.lock();
            let title = if g.title.trim().is_empty() { first_line(&g.doc) } else { g.title.clone() };
            (g.id.clone(), title, g.title.clone(), g.doc.clone(), g.ask.clone())
        };
        // The section the row is in now (it may have been moved since the
        // page was opened). A page waiting for the inbox: Hearth makes the
        // inbox first. A section made on the device that Hearth has not
        // made yet holds the page back, as if Hearth could not be reached.
        let mut section = self.store.note_page(&local)?.ok_or(Error::NotFound)?.page.section;
        if section == crate::sync::INBOX_PENDING {
            // ensure_inbox moves the waiting rows (this one too) into it.
            section = crate::sync::ensure_inbox(&self.store, &self.sink, api).await?;
        } else if section < 0 {
            return Err(Error::Api(ApiError::Offline));
        }
        if let Some(ask) = asked {
            match self.send_ask(api, &local, ask, true).await {
                // Refused as it was: asked anew with what the page is now.
                Err(Error::Api(e @ ApiError::Api { .. })) if !e.passing() => {}
                r => return r,
            }
        }
        // A diary's day is asked for by its day: Hearth answers the page
        // another device made for it meanwhile, or makes it.
        if let Some(d) = split_day(&title).filter(|d| d.rest.is_empty())
            && self.store.note_section_is_diary(section)?
        {
            let made = api.notes_day(section, d.day).await?;
            return self.become_day(&local, &made.id);
        }
        let key = format!("{:032x}", rand::random::<u128>());
        let ask = Ask { key, section, typed, title, doc };
        self.lock().ask = Some(ask.clone());
        // On the device first: sent again under its key after a restart too.
        self.persist()?;
        self.send_ask(api, &local, ask, false).await
    }

    /// Sends the request that makes the page `local`, `again` when an
    /// earlier try of it was not answered, and takes Hearth's page in. A
    /// refusal ends the request.
    async fn send_ask(&self, api: &Client, local: &str, ask: Ask, again: bool) -> Result<(), Error> {
        let body = types::NewNotePage { title: ask.title, doc: Some(to_api_doc(&ask.doc)) };
        let p = match api.notes_page_create(ask.section, Some(&ask.key), &body).await {
            Ok(p) => p,
            Err(e) => {
                if matches!(e, ApiError::Api { .. }) && !e.passing() {
                    self.lock().ask = None;
                    self.persist()?;
                }
                return Err(e.into());
            }
        };
        // Moved on the device since it was asked for: Hearth is told next.
        let section = self.store.note_page(local)?.map_or(ask.section, |l| l.page.section);
        self.store.rename_note_page(local, &p.id)?;
        if section != ask.section {
            let change = crate::sync::Change { section: Some(section), ..Default::default() };
            self.store.push_note_out(&p.id, "change", &serde_json::to_string(&change).unwrap_or_default())?;
        }
        {
            let mut g = self.lock();
            g.id = p.id.clone();
            g.ask = None;
            // Hearth's title (it may have made the name unique), unless
            // the person changed it while the page was on its way.
            if g.title == ask.typed {
                g.title = p.title.clone();
                g.title_dirty = false;
            }
            g.path = p.path.clone();
            g.can_edit = p.can_edit;
            // The file holds the document as sent. Edits made while it was
            // on its way are still to save (sync seeds Hearth's state from
            // the file and puts them on top).
            let moved = g.doc != ask.doc;
            if again && moved {
                // Made by an earlier try, the page may have been edited on
                // the web since: sync merges, from what was sent.
                g.base_doc = ask.doc.clone();
                g.etag = String::new();
            } else {
                g.base_doc = from_api_doc(&p.doc);
                g.etag = p.etag.clone();
            }
            g.dirty = moved;
            g.unsent = moved;
            g.synced = false;
        }
        self.store.put_note_page(&NotePageRow {
            id: p.id.clone(),
            section,
            title: p.title,
            snippet: snippet_of(&ask.doc.plain_text()),
            created: millis(&p.created),
            updated: millis(&p.updated),
            level: 0,
            placed: false,
            day: String::new(),
        })?;
        self.sink.page_renamed(local, &p.id);
        self.persist()?;
        Ok(())
    }

    /// A day made on the device is Hearth's page `id` now. What was typed
    /// here has no base in common with that page: the next sync merges it
    /// into the words the page has already. Edits of that page the device
    /// still holds unsent are taken along the same way.
    fn become_day(&self, local: &str, id: &str) -> Result<(), Error> {
        let kept = match self.store.note_body(id)?.filter(|b| b.dirty) {
            Some(b) => Some(YPage::from_state(&b.state).map_err(|e| Error::Internal(e.to_string()))?.read()),
            None => None,
        };
        {
            let mut g = self.lock();
            if let Some(kept) = kept {
                let doc = merge_lines(&Node::empty_doc(), &g.doc, &kept);
                let cur = g.y.read();
                g.y.reconcile(&cur, &doc);
                let (new_blocks, tops) = blocks::flatten_nodes(&doc.content);
                let splice = blocks::diff(&g.blocks, &new_blocks);
                g.history.remote(&splice);
                g.remote.push(splice);
                g.doc = doc;
                g.blocks = new_blocks;
                g.tops = tops;
            }
            let typed = g.blocks.iter().any(|b| !b.kind.has_text() || !b.plain().trim().is_empty());
            g.id = id.to_string();
            g.title_dirty = false;
            g.base_doc = Node::empty_doc();
            g.base_sv = Vec::new();
            g.etag = String::new();
            g.dirty = typed;
            g.unsent = typed;
            g.synced = false;
        }
        // The words under the new id first, so no crash can lose them.
        self.persist()?;
        self.store.rename_note_page(local, id)?;
        self.sink.page_renamed(local, id);
        self.persist()
    }

    /// Brings the page up to date with Hearth, keeping the device's edits
    /// (see the module of the crate, and merge.rs for the case where
    /// Hearth's state is new).
    async fn sync(&self, api: &Client) -> Result<(), Error> {
        let id = self.id();
        let p = api.notes_page(&id).await?;
        let server_doc = from_api_doc(&p.doc);
        // Hearth's live state with the updates after it, or none.
        let theirs = match p.ystate.as_deref().map(b64::decode).transpose()? {
            Some(state) => {
                let y = YPage::from_state(&state).map_err(|e| Error::Internal(e.to_string()))?;
                Some((y, p.yseq))
            }
            None => None,
        };
        // In memory, at once; the state Hearth must be given first (no
        // live state yet) is answered.
        let init = self.take_sync(&p, theirs, &server_doc)?;
        self.sink.page_changed(&id);
        tags::keep(&self.store, &id, &p.tags)?;
        if let Some(seed) = init {
            let body = types::NYInitInputBody { etag: p.etag.clone(), state: b64::encode(&seed) };
            match api.notes_page_ystate(&id, &body).await {
                // Another editor started it first: the next round syncs
                // again (the edits stay dirty).
                Err(ApiError::Api { status: 409, .. }) => {
                    self.lock().synced = false;
                    return Ok(());
                }
                Err(e) => return Err(e.into()),
                Ok(()) => self.lock().live = true,
            }
        }
        if self.lock().live {
            self.catch_up(api).await?;
        }
        self.persist()?;
        self.sink.page_changed(&id);
        Ok(())
    }

    /// [`PageSession::sync`]'s work in memory: Hearth's page `p` (with its
    /// live state `theirs`) taken in with the device's edits kept.
    /// Answers the seed Hearth must be given when it has no live state
    /// (and the page may be edited). What it changes goes to the editor
    /// under the same lock: taken later, the change held what was typed
    /// meanwhile, and the editor showed that twice.
    fn take_sync(
        &self,
        p: &types::NotePage,
        theirs: Option<(YPage, i64)>,
        server_doc: &Node,
    ) -> Result<Option<Vec<u8>>, Error> {
        let mut g = self.lock();
        g.path = p.path.clone();
        g.can_edit = p.can_edit;
        if !g.title_dirty {
            g.title = p.title.clone();
        }
        let old_blocks = g.blocks.clone();
        let mine_dirty = g.dirty || g.unsent;
        let mut init = None;
        // The state vector of what Hearth holds once this sync is done:
        // the base later edits are checked against (YPage::covers), and
        // what the relay already has.
        let agreed = match theirs {
            Some((ty, yseq)) if !mine_dirty || (!g.base_sv.is_empty() && ty.covers(&g.base_sv)) => {
                // Updates merge: Hearth's state goes into ours (or, with
                // nothing of ours waiting, replaces it).
                let agreed = ty.state_vector();
                if mine_dirty {
                    g.y.apply(&ty.state()).map_err(|e| Error::Internal(e.to_string()))?;
                } else {
                    g.y = ty;
                }
                g.seq = yseq;
                g.live = true;
                agreed
            }
            Some((ty, yseq)) => {
                // Hearth started a new state since our base: merge lines,
                // and send the merge as an update of the new state.
                let agreed = ty.state_vector();
                let cur = ty.read();
                let merged = merge_lines(&g.base_doc, &g.doc, &cur);
                ty.reconcile(&cur, &merged);
                g.y = ty;
                g.seq = yseq;
                g.live = true;
                g.unsent = true;
                g.dirty = true;
                agreed
            }
            None => {
                // No live state on Hearth: one is started from the file,
                // as the web does (the first editor seeds it), with our
                // edits on top as updates.
                let fresh = YPage::new();
                fresh.seed(server_doc);
                let agreed = fresh.state_vector();
                if p.can_edit {
                    init = Some(fresh.state());
                }
                let target = if !mine_dirty {
                    server_doc.clone()
                } else if p.etag == g.etag {
                    g.doc.clone()
                } else {
                    merge_lines(&g.base_doc, &g.doc, server_doc)
                };
                let cur = fresh.read();
                fresh.reconcile(&cur, &target);
                g.y = fresh;
                g.seq = 0;
                g.live = false;
                g.unsent = mine_dirty;
                g.dirty = mine_dirty;
                agreed
            }
        };
        g.applied.clear();
        g.acked = agreed.clone();
        g.base_sv = agreed;
        g.etag = p.etag.clone();
        g.base_doc = server_doc.clone();
        g.doc = g.y.read();
        (g.blocks, g.tops) = blocks::flatten_nodes(&g.doc.content);
        g.synced = true;
        let splice = blocks::diff(&old_blocks, &g.blocks);
        if !splice.is_empty() {
            g.history.remote(&splice);
            g.remote.push(splice);
        }
        Ok(init)
    }

    /// Sends the edits Hearth's relay does not have yet as one update.
    async fn push(&self, api: &Client) -> Result<(), Error> {
        let (id, update, sv, live) = {
            let g = self.lock();
            let update = g.y.diff_since(&g.acked);
            (g.id.clone(), update, g.y.state_vector(), g.live)
        };
        if !live {
            // No relay for this page (read only, or not started): the save
            // carries the edits.
            self.lock().unsent = false;
            return Ok(());
        }
        match api.notes_page_update(&id, &types::NYUpdateInputBody { data: b64::encode(&update) }).await {
            Ok(r) => {
                let mut g = self.lock();
                g.acked = sv;
                g.unsent = g.y.state_vector() != g.acked;
                mark(&mut g, r.seq);
                Ok(())
            }
            Err(ApiError::Api { status: 409, .. }) => {
                // The state was folded past us or started again: sync.
                self.lock().synced = false;
                Ok(())
            }
            Err(e) => Err(e.into()),
        }
    }

    /// Writes the page's file from the document, with the state it came
    /// from (Hearth folds it in, so new editors start there).
    async fn save(&self, api: &Client) -> Result<(), Error> {
        let (id, doc, state, seq, live) = {
            let g = self.lock();
            (g.id.clone(), g.doc.clone(), g.y.state(), g.seq, g.live)
        };
        let body = types::NoteSave {
            doc: to_api_doc(&doc),
            ystate: live.then(|| b64::encode(&state)),
            yseq: live.then_some(seq),
        };
        match api.notes_page_save(&id, &body).await {
            Ok(saved) => {
                {
                    let mut g = self.lock();
                    g.etag = saved.etag;
                    g.base_doc = doc;
                    g.base_sv = state_vector_of(&state);
                    // Edits made while the save was on its way stay dirty.
                    g.dirty = g.doc != g.base_doc;
                }
                self.persist()?;
                Ok(())
            }
            Err(ApiError::Api { status: 409, .. }) => {
                // The file changed outside: sync merges, then saves again.
                self.lock().synced = false;
                Ok(())
            }
            Err(e) => Err(e.into()),
        }
    }

    /// Tells Hearth the new title (the file is renamed).
    async fn rename(&self, api: &Client) -> Result<(), Error> {
        let (id, title) = {
            let g = self.lock();
            (g.id.clone(), g.title.clone())
        };
        let title = if title.trim().is_empty() { first_line(&self.lock().doc) } else { title };
        let change = types::NotePageChange { title: Some(title.clone()), ..Default::default() };
        let p = match api.notes_page_change(&id, &change).await {
            Ok(p) => p,
            Err(e) => {
                // A title Hearth will not have is not asked for again: it
                // would hold up the page's words, saved after it.
                if matches!(e, ApiError::Api { status, .. } if !e.passing() && !matches!(status, 403 | 404 | 410)) {
                    self.lock().title_dirty = false;
                }
                return Err(e.into());
            }
        };
        {
            let mut g = self.lock();
            if g.title == title {
                g.title_dirty = false;
            }
            g.path = p.path;
            g.etag = p.etag;
        }
        self.persist()
    }

    /// Fetches the relayed updates after the last one held.
    async fn catch_up(&self, api: &Client) -> Result<(), Error> {
        let (id, after, live) = {
            let g = self.lock();
            (g.id.clone(), g.seq, g.live)
        };
        if !live {
            return Ok(());
        }
        match api.notes_page_updates(&id, Some(after)).await {
            Ok(r) => {
                for u in r.updates {
                    self.remote_update(u.seq, &b64::decode(&u.data)?)?;
                }
                Ok(())
            }
            Err(ApiError::Api { status: 409, .. }) => {
                self.lock().synced = false;
                Ok(())
            }
            Err(e) => Err(e.into()),
        }
    }

    /// Another editor's update: applied, and the change handed to the
    /// editor.
    fn remote_update(&self, seq: i64, data: &[u8]) -> Result<(), Error> {
        let id = {
            let mut g = self.lock();
            if seq <= g.seq || g.applied.contains(&seq) {
                return Ok(());
            }
            g.y.apply(data).map_err(|e| Error::Internal(e.to_string()))?;
            mark(&mut g, seq);
            let doc = g.y.read();
            if doc == g.doc {
                return Ok(());
            }
            g.doc = doc;
            let (new_blocks, tops) = blocks::flatten_nodes(&g.doc.content);
            let splice = blocks::diff(&g.blocks, &new_blocks);
            g.blocks = new_blocks;
            g.tops = tops;
            g.history.remote(&splice);
            g.remote.push(splice);
            g.id.clone()
        };
        self.sink.page_changed(&id);
        Ok(())
    }

    /// An event from Hearth's stream.
    async fn event(&self, api: &Client, kind: &str, data: &str) -> Result<(), Error> {
        let id = self.id();
        let v: serde_json::Value = serde_json::from_str(data).unwrap_or_default();
        if v.get("page").and_then(|p| p.as_str()) != Some(id.as_str()) {
            return Ok(());
        }
        match kind {
            "notes.update" => {
                let seq = v.get("seq").and_then(|s| s.as_i64()).unwrap_or(0);
                let data = b64::decode(v.get("data").and_then(|d| d.as_str()).unwrap_or(""))?;
                self.remote_update(seq, &data)?;
                // A hole left in the numbers is fetched.
                if !self.lock().applied.is_empty() {
                    self.catch_up(api).await?;
                }
            }
            "notes.saved" => {
                let etag = v.get("etag").and_then(|e| e.as_str()).unwrap_or("").to_string();
                let mut g = self.lock();
                if !g.dirty {
                    g.etag = etag;
                    g.base_doc = g.doc.clone();
                    g.base_sv = g.y.state_vector();
                }
            }
            "notes.reset" => self.lock().synced = false,
            _ => {}
        }
        Ok(())
    }
}

/// Records a relayed update's number and moves `seq` over any run now
/// complete (collab.ts's mark).
fn mark(g: &mut Inner, n: i64) {
    if n <= g.seq {
        return;
    }
    g.applied.insert(n);
    while g.applied.remove(&(g.seq + 1)) {
        g.seq += 1;
    }
}

/// The three-way merge of documents by lines (merge.rs).
fn merge_lines(base: &Node, ours: &Node, theirs: &Node) -> Node {
    let m = merge3(&blocks::flatten(base), &blocks::flatten(ours), &blocks::flatten(theirs));
    blocks::build_doc(&m).normalized()
}

/// The first line of a document, for a page made without a title.
fn first_line(doc: &Node) -> String {
    let t = doc.plain_text();
    let line = t.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("New note");
    line.chars().take(120).collect()
}

/// The state vector of a whole state.
fn state_vector_of(state: &[u8]) -> Vec<u8> {
    YPage::from_state(state).map(|y| y.state_vector()).unwrap_or_default()
}

fn millis_now() -> i64 {
    hearth_core_store::now_ms()
}

/// The next thing heard on the account's connection; without one, never
/// (the loop's other branches decide).
async fn heard(s: &mut Option<Subscription>) -> Heard {
    match s {
        Some(sub) => sub.next().await,
        None => std::future::pending().await,
    }
}
