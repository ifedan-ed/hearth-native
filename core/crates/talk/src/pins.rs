//! Pinned messages (Hearth's talk-pins): any member pins a written
//! message for everyone in the chat, and the chat shows its pins in a bar
//! at the top. Hearth keeps only which message is pinned; its list hands
//! each pinned message over as stored, so the bar opens it like any other
//! message, also one older than the pages this device holds. The store
//! keeps the list, so the bar draws offline and at once.

use crate::sync::row_of;
use crate::view::Message;
use crate::{Error, Result, Talk};
use hearth_core_store::TalkPinRow;
use std::sync::Arc;

/// A pinned message as the pinned bar shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Pinned {
    /// The message, opened and folded (its edits, or Deleted).
    pub message: Message,
    /// Who pinned it: their name.
    pub pinned_by: String,
    /// When, Unix ms.
    pub pinned_at_ms: i64,
}

impl Talk {
    /// A chat's pins, the newest pin first, from the device.
    pub fn pins(&self, room: i64) -> Result<Vec<Pinned>> {
        let pins = self.store.talk_pins(room)?;
        if pins.is_empty() {
            return Ok(Vec::new());
        }
        let ctx = self.page_context(room)?;
        let rows: Vec<_> = pins.iter().map(|p| p.message.clone()).collect();
        let messages = self.rows_view(room, &rows, &ctx)?;
        Ok(pins
            .into_iter()
            .zip(messages)
            .filter(|(_, m)| m.body != crate::Body::Deleted)
            .map(|(p, message)| Pinned {
                pinned_by: ctx.names.get(&p.pinned_by).cloned().unwrap_or_default(),
                pinned_at_ms: p.pinned_at,
                message,
            })
            .collect())
    }

    /// Reads a chat's pins from Hearth into the store and tells the app.
    pub async fn sync_pins(&self, room: i64) -> Result<()> {
        let list = self.api.talk_pins(room).await?;
        self.take_signers(&list.signers)?;
        let rows: Vec<TalkPinRow> = list
            .pins
            .iter()
            .map(|p| TalkPinRow { pinned_by: p.by, pinned_at: crate::ms(&p.at), message: row_of(&p.message) })
            .collect();
        self.store.put_talk_pins(room, &rows)?;
        self.observer.room_changed(room);
        Ok(())
    }

    /// Pins one numbered message for everyone in the chat, or takes its pin
    /// away. Shown once Hearth took it, also when its list cannot be read
    /// right after; refused or out of reach, the pins stay as they were.
    pub async fn set_message_pinned(self: &Arc<Self>, room: i64, key: &str, on: bool) -> Result<()> {
        let row = self.store.talk_message_by_client(room, key)?.ok_or(Error::Missing("the message"))?;
        let seq = row.seq;
        let done = if on { self.api.talk_pin(room, seq).await } else { self.api.talk_unpin(room, seq).await };
        if let Err(e) = done {
            // What Hearth has may be what was refused (someone else was first).
            let _ = self.sync_pins(room).await;
            return Err(e.into());
        }
        if on {
            let mut rows = self.store.talk_pins(room)?;
            if !rows.iter().any(|p| p.message.seq == seq) {
                rows.insert(0, TalkPinRow { pinned_by: self.me, pinned_at: hearth_core_store::now_ms(), message: row });
                self.store.put_talk_pins(room, &rows)?;
            }
        } else {
            self.store.delete_talk_pin(room, seq)?;
        }
        self.observer.room_changed(room);
        // Hearth's own list replaces this one; unread now, it comes with the
        // chat's next reading, and the pin itself is done.
        let _ = self.sync_pins(room).await;
        Ok(())
    }
}
