//! Turns made on the person's other devices, heard of on Hearth's live
//! event stream (`GET /events`, the event `copilot_chat`): Hearth sends it
//! as a chat's turn starts and once the chat is free again, so a device
//! showing that chat reads it again and shows the new question and answer
//! without waiting for the person to reopen it.
//!
//! The app holds one [`Watch`] while a chat is open and asks it, in a
//! loop, which chat changed. A stream that ended (the phone slept, the
//! network changed, Hearth restarted) is opened again on the next call,
//! and that call answers "anything may have changed" (0), since what was
//! sent meanwhile was never heard: the app reads the chat it shows.

use std::sync::Arc;

use hearth_core_api::{Client, EventStream};
use serde::Deserialize;
use tokio::sync::Mutex;

use crate::{Copilot, Error};

/// The live event Hearth sends for a chat's turn.
pub const EVENT: &str = "copilot_chat";

/// The event's data.
#[derive(Debug, Deserialize)]
struct ChatEvent {
    chat: i64,
    #[serde(default)]
    run: i64,
}

/// One device's watch on the live event stream.
pub struct Watch {
    copilot: Arc<Copilot>,
    api: Client,
    /// The stream open (None: not yet, or it ended) and whether events
    /// may have been missed since the last answer.
    state: Mutex<(Option<EventStream>, bool)>,
}

impl Watch {
    /// A watch whose stream opens on the first [`Watch::changed`].
    pub fn new(copilot: Arc<Copilot>, api: Client) -> Self {
        Watch { copilot, api, state: Mutex::new((None, false)) }
    }

    /// Waits for a chat's turn made elsewhere: its chat's id, or 0 when
    /// the stream was opened again after it ended (events may have been
    /// missed: read the chat shown). Turns this device streamed itself are
    /// passed over. Offline (the stream cannot be opened) is the error;
    /// the caller waits a little and asks again.
    pub async fn changed(&self) -> Result<i64, Error> {
        let mut st = self.state.lock().await;
        loop {
            if st.0.is_none() {
                st.0 = Some(self.api.open_events(&self.api.events_request()).await?);
                if std::mem::take(&mut st.1) {
                    return Ok(0);
                }
            }
            let Some(stream) = st.0.as_mut() else { continue };
            match stream.next().await {
                Ok(ev) if ev.kind == EVENT => {
                    let Ok(d) = serde_json::from_str::<ChatEvent>(&ev.data) else { continue };
                    if d.run == 0 || !self.copilot.is_own(d.run) {
                        return Ok(d.chat);
                    }
                }
                Ok(_) => {}
                Err(_) => *st = (None, true),
            }
        }
    }
}
