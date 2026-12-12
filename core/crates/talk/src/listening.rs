//! Voice notes played one after another, as WhatsApp plays them: when a
//! voice note ends, the next message below it plays if it is a voice note
//! too (whoever sent it), and the run stops at the first message that is
//! not. Which notes this device has played is kept on the device, per
//! account, so an unplayed note can show its mark. Both apps and the web
//! follow the same rule (the web's own copy is media/voicequeue.ts).

use crate::{Result, Talk};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::path::PathBuf;

/// The most played marks kept (the oldest are forgotten first).
const PLAYED_MAX: usize = 2000;

/// The voice note to play after `current` in a chat's `order` (its
/// messages' keys, oldest first, each with whether it is a voice note):
/// the next message, if it is a voice note; None at the end, at a message
/// of another kind, or when `current` is not in the order.
pub fn next_voice(order: &[(String, bool)], current: &str) -> Option<String> {
    let at = order.iter().position(|(k, _)| k == current)?;
    match order.get(at + 1) {
        Some((key, true)) => Some(key.clone()),
        _ => None,
    }
}

/// The played marks as kept on the device: room and key, newest last.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Played {
    #[serde(default)]
    notes: VecDeque<(i64, String)>,
}

impl Talk {
    fn played_path(&self) -> PathBuf {
        self.dir.join("voice-played.json")
    }

    fn read_played(&self) -> Played {
        std::fs::read(self.played_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    /// Whether this device has played the voice note.
    pub fn voice_played(&self, room: i64, key: &str) -> bool {
        self.read_played().notes.iter().any(|(r, k)| *r == room && k == key)
    }

    /// Marks a voice note played on this device (kept whole or not at all,
    /// written beside and moved).
    pub fn mark_voice_played(&self, room: i64, key: &str) -> Result<()> {
        let mut p = self.read_played();
        if p.notes.iter().any(|(r, k)| *r == room && k == key) {
            return Ok(());
        }
        p.notes.push_back((room, key.to_string()));
        while p.notes.len() > PLAYED_MAX {
            p.notes.pop_front();
        }
        let path = self.played_path();
        let part = path.with_extension("part");
        let bytes = serde_json::to_vec(&p).map_err(|e| crate::Error::Local(e.to_string()))?;
        std::fs::write(&part, bytes).map_err(|e| crate::Error::Local(e.to_string()))?;
        std::fs::rename(&part, &path).map_err(|e| crate::Error::Local(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::next_voice;

    fn order(items: &[(&str, bool)]) -> Vec<(String, bool)> {
        items.iter().map(|(k, v)| (k.to_string(), *v)).collect()
    }

    #[test]
    fn the_next_voice_note_follows_until_another_kind() {
        let o = order(&[("a", true), ("b", true), ("c", false), ("d", true)]);
        assert_eq!(next_voice(&o, "a").as_deref(), Some("b"), "across senders too: only the kind counts");
        assert_eq!(next_voice(&o, "b"), None, "stops at the first message that is not a voice note");
        assert_eq!(next_voice(&o, "d"), None, "the end of the chat");
        assert_eq!(next_voice(&o, "x"), None, "not in the chat");
    }
}
