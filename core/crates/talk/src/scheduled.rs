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
    pub async fn schedule(&self, room: i64, text: &str, at_ms: i64, thread: i64) -> Result<Later> {
        let payload = Payload { v: Some(1), text: Some(text.to_string()), ..Default::default() };
        let client: [u8; 16] = rand::random();
        let mut s = self.seal_for(room, kind::MESSAGE, thread, client, &payload).await?;
        let got = self
            .api
            .talk_schedule(
                room,
                &types::TalkScheduleInputBody {
                    body: b64(&s.body),
                    at: rfc3339(at_ms)?,
                    generation: s.generation.take(),
                },
            )
            .await?;
        self.after_generation(room, &s).await?;
        self.schedule_changed(room, 1);
        Ok(Later { id: got.id, at_ms: crate::ms(&got.at), stale: false, text: text.to_string(), thread })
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
                let (client, payload) = self.open_own(&body);
                let text = payload.as_ref().and_then(|p| p.text.clone()).unwrap_or_default();
                Held {
                    later: Later {
                        id: x.id,
                        at_ms: crate::ms(&x.at),
                        stale: x.stale,
                        text,
                        thread: x.message.r#ref.unwrap_or(0),
                    },
                    client,
                    payload,
                }
            })
            .collect())
    }

    /// Opens one of the person's own sealed (or Standard) messages: its
    /// client id and payload (None when it does not open).
    fn open_own(&self, body: &[u8]) -> ([u8; 16], Option<Payload>) {
        if crate::plain::is_plain(body) {
            return match crate::plain::open(body) {
                Ok(p) => (p.client, serde_json::from_slice(p.payload).ok()),
                Err(_) => ([0; 16], None),
            };
        }
        match self.with_ring(|r| Ok(r.open(body)?)) {
            Ok((head, p)) => (head.client, serde_json::from_slice(&p).ok()),
            Err(_) => ([0; 16], None),
        }
    }

    /// Gives one a new text (sealed again under its client id) or a new
    /// time, or both.
    pub async fn edit_later(&self, room: i64, id: i64, text: Option<String>, at_ms: Option<i64>) -> Result<()> {
        let mut body =
            types::TalkScheduleEditInputBody { at: at_ms.map(rfc3339).transpose()?, body: None, generation: None };
        let mut sealed = None;
        if let Some(text) = text {
            let held = self
                .held_later(room)
                .await?
                .into_iter()
                .find(|h| h.later.id == id)
                .ok_or(Error::Missing("the message"))?;
            let mut payload = held.payload.unwrap_or_default();
            payload.v = Some(1);
            payload.text = Some(text);
            let client = if held.client == [0; 16] { rand::random() } else { held.client };
            let mut s = self.seal_for(room, kind::MESSAGE, held.later.thread, client, &payload).await?;
            body.body = Some(b64(&s.body));
            body.generation = s.generation.take();
            sealed = Some(s);
        }
        self.api.talk_schedule_edit(room, id, &body).await?;
        if let Some(s) = sealed {
            self.after_generation(room, &s).await?;
        }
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
        if let Ok(Some(mut r)) = self.store.talk_room(room) {
            r.scheduled = (r.scheduled + by).max(0);
            if self.store.put_talk_room(&r).is_ok() {
                self.observer.room_changed(room);
                self.observer.rooms_changed();
            }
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
                let mut s = self.seal_for(room, kind::MESSAGE, held.later.thread, held.client, &payload).await?;
                let body = types::TalkScheduleEditInputBody {
                    at: None,
                    body: Some(b64(&s.body)),
                    generation: s.generation.take(),
                };
                match self.api.talk_schedule_edit(room, held.later.id, &body).await {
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
