//! Messages sent later (Hearth's talk-schedule; the web's later.ts).
//! Hearth cannot write a message, so this device seals it when it is
//! written, in the room's current key generation (making the next one
//! first when the room needs it), and Hearth keeps the sealed bytes and
//! sends them at the time. To show or change one, the device opens its own
//! sealed message; a change seals it again under the same client id, so a
//! message is never sent twice. When the room's keys moved on before the
//! time (someone left), Hearth marks it stale and waits for this device to
//! seal it again (reseal_stale); it then goes at once if its time passed.

use crate::payload::Payload;
use crate::{Error, Result, Talk, b64, unb64};
use hearth_core_api::{Error as ApiError, types};
use hearth_crypt::talk::kind;
use std::collections::HashMap;
use std::sync::MutexGuard;

/// One of the person's messages to send later, opened.
#[derive(Debug, Clone, PartialEq)]
pub struct Later {
    /// Hearth's id for it.
    pub id: i64,
    /// When it goes, Unix ms.
    pub at_ms: i64,
    /// Waiting to be sealed again (the keys moved on).
    pub stale: bool,
    /// Its words ("" when this device could not open it).
    pub text: String,
    /// The thread it replies in (its root's seq), 0 for the chat.
    pub thread: i64,
}

/// A listed message with what sealing it again needs.
struct Held {
    later: Later,
    client: [u8; 16],
    payload: Option<Payload>,
}

/// The words and client id of messages whose scheduling failed, by where
/// they were written: (room, thread).
pub(crate) type Unscheduled = HashMap<(i64, i64), (String, [u8; 16])>;

/// An instant as Hearth's JSON carries it (RFC 3339).
fn rfc3339(ms: i64) -> Result<String> {
    time::OffsetDateTime::from_unix_timestamp_nanos(ms as i128 * 1_000_000)
        .ok()
        .and_then(|t| t.format(&time::format_description::well_known::Rfc3339).ok())
        .ok_or(Error::Missing("a time"))
}

impl Talk {
    /// Seals `text` now and has Hearth send it at `at_ms`; `thread`: the
    /// thread it replies in (0 for the chat).
    ///
    /// When it fails, the app puts the words back in the field, though
    /// Hearth may have taken them and only its answer was lost. So the
    /// message keeps its client id here, and the same words sent again in
    /// the same place are that message: Hearth keeps one of it.
    pub async fn schedule(&self, room: i64, text: &str, at_ms: i64, thread: i64) -> Result<Later> {
        let failed = self.lock_unscheduled().remove(&(room, thread)).filter(|(words, _)| words == text);
        let again = failed.is_some();
        let client = failed.map_or_else(rand::random, |(_, client)| client);
        let r = self.schedule_as(room, text, at_ms, thread, client, again).await;
        if r.is_err() {
            self.lock_unscheduled().insert((room, thread), (text.to_string(), client));
        }
        r
    }

    fn lock_unscheduled(&self) -> MutexGuard<'_, Unscheduled> {
        self.unscheduled.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// [`Talk::schedule`] under `client`; `again`: tried before.
    async fn schedule_as(
        &self,
        room: i64,
        text: &str,
        at_ms: i64,
        thread: i64,
        client: [u8; 16],
        again: bool,
    ) -> Result<Later> {
        let payload = Payload { v: Some(1), text: Some(text.to_string()), ..Default::default() };
        let at = rfc3339(at_ms)?;
        let at = &at;
        let (got, _) = self
            .post_sealed(room, kind::MESSAGE, thread, client, &payload, |body, generation| async move {
                let input = types::TalkScheduleInputBody { body, at: at.clone(), generation };
                Ok((self.api.talk_schedule(room, &input).await?, true))
            })
            .await?;
        let mut kept_ms = crate::ms(&got.at);
        if again && kept_ms != at_ms && at_ms > hearth_core_store::now_ms() {
            // Hearth had it from the earlier try, with that one's time.
            let to = types::TalkScheduleEditInputBody { at: Some(at.clone()), body: None, generation: None };
            self.api.talk_schedule_edit(room, got.id, &to).await?;
            kept_ms = at_ms;
        }
        self.schedule_changed(room, 1);
        Ok(Later { id: got.id, at_ms: kept_ms, stale: false, text: text.to_string(), thread })
    }

    /// The person's time zone as Hearth's Settings keep it (an IANA name;
    /// "" when none is set, and the device's zone is used). Send later's
    /// times are worked out in it, as the web's are, so "tomorrow at 9:00"
    /// is the same moment on every device.
    pub async fn time_zone(&self) -> Result<String> {
        Ok(self.api.me_timezone().await?.time_zone)
    }

    /// The person's messages to send later in a room, soonest first.
    pub async fn scheduled(&self, room: i64) -> Result<Vec<Later>> {
        Ok(self.held_later(room).await?.into_iter().map(|h| h.later).collect())
    }

    async fn held_later(&self, room: i64) -> Result<Vec<Held>> {
        let got = self.api.talk_scheduled(room).await?;
        self.take_signers(&got.signers)?;
        Ok(got
            .scheduled
            .iter()
            .map(|x| {
                let body = unb64(&x.message.body).unwrap_or_default();
                let thread = x.message.r#ref.unwrap_or(0);
                let (client, payload) = self.open_own(room, thread, &body);
                let text = payload.as_ref().and_then(|p| p.text.clone()).unwrap_or_default();
                Held {
                    later: Later { id: x.id, at_ms: crate::ms(&x.at), stale: x.stale, text, thread },
                    client,
                    payload,
                }
            })
            .collect())
    }

    /// Opens one of the person's own sealed (or Standard) messages: its
    /// client id and payload (None when it does not open, or is not the
    /// person's own written message for this room and thread: sealing it
    /// again would sign it anew).
    pub(crate) fn open_own(&self, room: i64, thread: i64, body: &[u8]) -> ([u8; 16], Option<Payload>) {
        let none = ([0; 16], None);
        if crate::plain::is_plain(body) {
            return match crate::plain::open(body) {
                Ok(p)
                    if self.is_standard(room)
                        && (p.room, p.sender, p.kind, p.reference) == (room, self.me, kind::MESSAGE, thread) =>
                {
                    (p.client, serde_json::from_slice(p.payload).ok())
                }
                _ => none,
            };
        }
        match self.with_ring(|r| Ok(r.open(body)?)) {
            Ok((h, p))
                if (h.room, h.sender, h.kind, h.reference)
                    == (room as u64, self.me as u64, kind::MESSAGE, thread as u64) =>
            {
                (h.client, serde_json::from_slice(&p).ok())
            }
            _ => none,
        }
    }

    /// Gives one a new text (sealed again under its client id) or a new
    /// time, or both.
    pub async fn edit_later(&self, room: i64, id: i64, text: Option<String>, at_ms: Option<i64>) -> Result<()> {
        let at = at_ms.map(rfc3339).transpose()?;
        let Some(text) = text else {
            self.api
                .talk_schedule_edit(room, id, &types::TalkScheduleEditInputBody { at, body: None, generation: None })
                .await?;
            return Ok(());
        };
        let held =
            self.held_later(room).await?.into_iter().find(|h| h.later.id == id).ok_or(Error::Missing("the message"))?;
        let mut payload = held.payload.unwrap_or_default();
        payload.v = Some(1);
        payload.text = Some(text);
        let client = if held.client == [0; 16] { rand::random() } else { held.client };
        let at = &at;
        self.post_sealed(room, kind::MESSAGE, held.later.thread, client, &payload, |body, generation| async move {
            let input = types::TalkScheduleEditInputBody { at: at.clone(), body: Some(body), generation };
            Ok((self.api.talk_schedule_edit(room, id, &input).await?, true))
        })
        .await?;
        Ok(())
    }

    /// Sends one at once.
    pub async fn send_later_now(&self, room: i64, id: i64) -> Result<()> {
        self.api.talk_schedule_now(room, id).await?;
        self.schedule_changed(room, -1);
        Ok(())
    }

    /// Deletes one.
    pub async fn delete_later(&self, room: i64, id: i64) -> Result<()> {
        self.api.talk_schedule_delete(room, id).await?;
        self.schedule_changed(room, -1);
        Ok(())
    }

    /// The room's count moved by `by` at once (the next list replaces the
    /// guess), so the chat's menu offers its scheduled messages.
    fn schedule_changed(&self, room: i64, by: i64) {
        if let Ok(true) = self.store.change_talk_scheduled(room, by) {
            self.observer.room_changed(room);
            self.observer.rooms_changed();
        }
    }

    /// Seals again, in the rooms' current keys, the messages Hearth could
    /// not send because the keys moved on, and sends those whose time has
    /// passed. One pass at a time.
    pub async fn reseal_stale(&self) -> Result<()> {
        let Ok(_one) = self.resealing.try_lock() else { return Ok(()) };
        let rooms: Vec<i64> = self.store.talk_rooms()?.iter().filter(|r| r.scheduled_stale).map(|r| r.id).collect();
        for room in rooms {
            for held in self.held_later(room).await?.into_iter().filter(|h| h.later.stale) {
                let Some(payload) = held.payload else { continue };
                let turn = self.turn(room);
                let _one = turn.lock().await;
                let mut s = self.seal_for(room, kind::MESSAGE, held.later.thread, held.client, &payload).await?;
                let body = types::TalkScheduleEditInputBody {
                    at: None,
                    body: Some(b64(&s.body)),
                    generation: s.generation.take(),
                };
                let answer = self.api.talk_schedule_edit(room, held.later.id, &body).await;
                self.lock_making().remove(&room);
                match answer {
                    Ok(_) => {}
                    // The keys moved again meanwhile: the next list's
                    // stale mark brings it back here.
                    Err(ApiError::Api { .. }) => continue,
                    Err(e) => return Err(e.into()),
                }
                self.after_generation(room, &s).await?;
                if held.later.at_ms <= hearth_core_store::now_ms() {
                    let _ = self.api.talk_schedule_now(room, held.later.id).await;
                }
            }
        }
        Ok(())
    }
}
