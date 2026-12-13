//! Breakout rooms in a chat's call (Hearth's internal/talk breakouts.go;
//! the web's call/breakouts.ts): the plan as this device sees it, and a
//! token into the room Hearth places this person in. Each breakout room
//! is a LiveKit room of its own; the media key is the call's, so moving
//! is a new connection with the same key. Hearth says "the plan changed"
//! on the call's data channel (topic [`CHANGED`]); the app then reads the
//! plan and moves when its room is not the one it is in. A host's
//! broadcast arrives on [`SAY`] from a hidden relay (never someone in the
//! room), which the apps show. Splitting a call is the web's: the apps
//! follow the plan.

use crate::{Result, Talk};
use hearth_core_api::types;

/// Hearth's word that the plan changed (a version, never the plan).
pub const CHANGED: &str = "hearth.breakouts";
/// A host's broadcast to every room: `{"text":...,"at":...}`.
pub const SAY: &str = "hearth.say";

/// The plan as this device sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Breakouts {
    /// The call is split now.
    pub open: bool,
    /// How many breakout rooms (0: never split).
    pub rooms: u32,
    /// The room this person belongs in (0: the main room).
    pub room: u32,
    /// When everyone comes back (Unix ms), if the host set a timer.
    pub ends_at_ms: Option<i64>,
    /// Moves on with every change.
    pub version: i64,
    /// This person hosts the call (its starter or a group's owner): they
    /// may end it for everyone.
    pub host: bool,
}

impl Talk {
    /// The plan of a chat's call.
    pub async fn breakouts(&self, room: i64, call: i64) -> Result<Breakouts> {
        let b = self.api.talk_breakouts(room, call).await?;
        Ok(Breakouts {
            open: b.open,
            rooms: u32::try_from(b.rooms).unwrap_or(0),
            room: u32::try_from(b.room).unwrap_or(0),
            ends_at_ms: if b.open { b.ends_at.as_deref().map(crate::ms) } else { None },
            version: b.version,
            host: b.host,
        })
    }

    /// LiveKit's address and a token into room `n` of the call (the one
    /// this person belongs in; Hearth refuses any other). The key stays
    /// the call's.
    pub async fn breakout_join(&self, room: i64, call: i64, n: u32) -> Result<(String, String)> {
        let j = self.api.talk_breakouts_join(room, call, &types::BreakoutsJoinBody { room: i64::from(n) }).await?;
        Ok((j.url, j.token))
    }
}

/// Reads a host's broadcast (its words), or None for anything else.
pub fn said(data: &[u8]) -> Option<String> {
    let v: serde_json::Value = serde_json::from_slice(data).ok()?;
    let t = v.get("text")?.as_str()?.trim();
    (!t.is_empty()).then(|| t.chars().take(500).collect())
}
