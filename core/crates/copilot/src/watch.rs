//! Turns made on the person's other devices, heard of on Hearth's live
//! event stream (`GET /events`, the event `copilot_chat`): Hearth sends it
//! as a chat's turn starts and once the chat is free again, so a device
//! showing that chat reads it again and shows the new question and answer
//! without waiting for the person to reopen it.
//!
//! The app holds one [`Watch`] while a chat is open and asks it, in a
//! loop, which chat changed. It hears the account's one live connection
//! (hearth_core_api::Live); when that was opened again (the phone slept,
//! the network changed, Hearth restarted) the call answers "anything may
//! have changed" (0), since what was sent meanwhile was never heard: the
//! app reads the chat it shows.

use std::sync::Arc;

use hearth_core_api::{Heard, Subscription};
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
    /// The account's connection, heard from the watch's making on.
    sub: Mutex<Subscription>,
}

impl Watch {
    /// A watch hearing `sub`, the account's connection, from now on.
    pub fn new(copilot: Arc<Copilot>, sub: Subscription) -> Self {
        Watch { copilot, sub: Mutex::new(sub) }
    }

    /// Waits for a chat's turn made elsewhere: its chat's id, or 0 when
    /// the connection was opened again (events may have been missed: read
    /// the chat shown). Turns this device streamed itself are passed over.
    /// The connection being down is no error: the wait goes on until it
    /// is up again (and then answers 0).
    pub async fn changed(&self) -> Result<i64, Error> {
        let mut sub = self.sub.lock().await;
        loop {
            match sub.next().await {
                Heard::Resumed => return Ok(0),
                Heard::Event(ev) if ev.kind == EVENT => {
                    let Ok(d) = serde_json::from_str::<ChatEvent>(&ev.data) else { continue };
                    if d.run == 0 || !self.copilot.is_own(d.run) {
                        return Ok(d.chat);
                    }
                }
                Heard::Event(_) => {}
            }
        }
    }
}
