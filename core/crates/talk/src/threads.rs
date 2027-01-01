//! Threads (Hearth's talk-thread): the replies to one written message of
//! a chat, its root. A reply is a written message whose header names the
//! root, so Hearth files it under its thread without reading it; the
//! chat's own pages leave replies out, and each root carries its thread's
//! count. The device keeps the counts (talk_threads) and the replies it
//! has read (talk_messages, beside the chat's lines), so a thread opens
//! from the store and is then brought up to date.

use crate::payload::Payload;
use crate::sync::row_of;
use crate::view::Message;
use crate::{Error, Result, Talk};
use hearth_core_store::TalkThreadRow;
use hearth_crypt::talk::kind;
use std::sync::Arc;

/// How many replies a thread page asks for.
const THREAD_PAGE: i64 = 200;

impl Talk {
    /// A thread from the device: its root first, then the replies in
    /// order, the sends still waiting last.
    pub fn thread(&self, room: i64, root_key: &str) -> Result<Vec<Message>> {
        let root = self.store.talk_message_by_client(room, root_key)?.ok_or(Error::Missing("the thread"))?;
        let ctx = self.page_context(room)?;
        let rows = self.store.talk_thread_lines(room, root.seq)?;
        let mut out = self.shown(self.rows_view(room, &rows, &ctx)?, &self.deletes_waiting(room)?);
        // Its own message deleted: the thread is gone, and its screen closes.
        if out.first().is_none_or(|m| m.seq != root.seq) {
            return Ok(Vec::new());
        }
        // A reply shows no thread of its own (Hearth has threads one level
        // deep): only the root keeps its count.
        for m in out.iter_mut().skip(1) {
            m.replies = 0;
            m.thread_unread = 0;
        }
        out.extend(self.waiting_replies(room, root.seq, &ctx)?);
        Ok(out)
    }

    /// Reads a thread from Hearth (its root, replies and what names them)
    /// into the store, keeps its count and tells the app.
    pub async fn sync_thread(&self, room: i64, root_key: &str) -> Result<()> {
        let root = self.store.talk_message_by_client(room, root_key)?.ok_or(Error::Missing("the thread"))?;
        // Deleted for me: Hearth has no such thread for the person.
        if root.hidden {
            return Ok(());
        }
        let root = root.seq;
        let mut after: Option<i64> = None;
        loop {
            let page = self.api.talk_thread(room, root, after, Some(THREAD_PAGE)).await?;
            self.take_signers(&page.signers)?;
            let rows: Vec<_> = page.messages.iter().map(row_of).collect();
            after = rows.last().map(|r| r.seq).or(after);
            self.store.put_talk_messages(&rows)?;
            self.store.put_talk_threads(room, &[TalkThreadRow { root, replies: page.replies, unread: page.unread }])?;
            if !page.more || rows.is_empty() {
                // Hearth counts every reply ever written here; the root
                // shows those that are left, all of them held by now.
                let replies = self.replies_left(room, root)?;
                self.store.put_talk_threads(room, &[TalkThreadRow { root, replies, unread: page.unread }])?;
                break;
            }
        }
        self.observer.room_changed(room);
        Ok(())
    }

    /// Marks a thread read (none of its replies unread here at once).
    pub async fn mark_thread_read(&self, room: i64, root_key: &str) -> Result<()> {
        let root = self.store.talk_message_by_client(room, root_key)?.ok_or(Error::Missing("the thread"))?.seq;
        let had = self.store.talk_threads(room)?.into_iter().find(|t| t.root == root);
        let Some(t) = had.filter(|t| t.unread > 0) else { return Ok(()) };
        self.store.put_talk_threads(room, &[TalkThreadRow { unread: 0, ..t }])?;
        self.observer.room_changed(room);
        self.api.talk_thread_read(room, root).await?;
        Ok(())
    }

    /// Replies in a thread (kind 1 naming its root), optimistically like
    /// any send; it shows in the thread, never among the chat's lines.
    pub fn send_thread_reply(self: &Arc<Self>, room: i64, root_key: &str, text: &str) -> Result<Message> {
        let root = self.store.talk_message_by_client(room, root_key)?.ok_or(Error::Missing("the thread"))?.seq;
        let payload = Payload { v: Some(1), text: Some(text.to_string()), ..Default::default() };
        self.enqueue(room, kind::MESSAGE, root, &payload, None)
    }

    /// A thread's replies still in the outbox.
    fn waiting_replies(&self, room: i64, root: i64, ctx: &crate::view::PageContext) -> Result<Vec<Message>> {
        Ok(self
            .store
            .talk_outbox(Some(room))?
            .iter()
            .filter(|o| o.kind == kind::MESSAGE as i64 && o.reference == root)
            .map(|o| self.waiting_view(o, ctx))
            .collect())
    }

    /// The replies held of a thread that are not deleted, for everyone or
    /// for me.
    fn replies_left(&self, room: i64, root: i64) -> Result<i64> {
        let held: Vec<_> =
            self.store.talk_thread_lines(room, root)?.into_iter().filter(|m| m.reference == root).collect();
        let seqs: Vec<i64> = held.iter().map(|m| m.seq).collect();
        let named = self.store.talk_refs(room, &seqs)?;
        let deleted = |m: &hearth_core_store::TalkMessageRow| {
            named.iter().any(|d| d.kind == kind::DELETE as i64 && d.reference == m.seq && d.sender == m.sender)
        };
        Ok(held.iter().filter(|m| !deleted(m)).count() as i64)
    }

    /// Asks Hearth for a thread's unread count, when it had any, after
    /// some of its replies were deleted for me: which of them were unread
    /// only Hearth knows.
    pub(crate) fn spawn_thread_count(self: &Arc<Self>, room: i64, root: i64) {
        let unread = self.store.talk_threads(room).is_ok_and(|all| all.iter().any(|t| t.root == root && t.unread > 0));
        if !unread {
            return;
        }
        let me = self.clone();
        self.rt.spawn(async move {
            // Past the thread's end: its unread count alone (the replies
            // left came with the event).
            let after = me.store.talk_max_seq(room).unwrap_or(0).max(root);
            if let Ok(page) = me.api.talk_thread(room, root, Some(after), Some(1)).await
                && let Ok(all) = me.store.talk_threads(room)
                && let Some(t) = all.into_iter().find(|t| t.root == root)
                && me.store.put_talk_threads(room, &[TalkThreadRow { unread: page.unread, ..t }]).is_ok()
            {
                me.observer.room_changed(room);
            }
        });
    }

    /// A reply arrived or one was deleted: the thread's count as Hearth
    /// says it (`replies`), one more unread when someone else replied in a
    /// thread the person is in.
    pub(crate) fn thread_moved(&self, room: i64, root: i64, replies: i64, unread_one_more: bool) -> Result<()> {
        let had = self.store.talk_threads(room)?.into_iter().find(|t| t.root == root);
        let unread = had.map(|t| t.unread).unwrap_or(0) + i64::from(unread_one_more);
        self.store.put_talk_threads(room, &[TalkThreadRow { root, replies, unread }])?;
        Ok(())
    }
}
