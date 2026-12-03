//! Calls that ring a closed Talk app (docs/plans/talk-core.md, 5b): the
//! app's VoIP token registered with Hearth (push-register, kind `voip`),
//! and the call pushes Hearth sends read back for the app. Hearth pushes
//! straight to Apple (a VoIP push on Talk's VoIP topic) and to Google (a
//! high-priority FCM data message), never through a relay; a push names
//! the room, the call and the caller, never a key: the app joins and opens
//! the key from the room's notice as for any call.

use crate::{Result, Talk};
use hearth_core_api::types;

/// What a call push says happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallState {
    /// A call started: show the system's call screen.
    Ring,
    /// Answered on another of the person's devices: stop ringing.
    Answered,
    /// Declined here or elsewhere, or over: stop ringing.
    End,
}

/// A call push as Hearth sends it (internal/push call.go).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallPush {
    /// The room.
    pub room_id: i64,
    /// Hearth's call id.
    pub call_id: i64,
    /// Who calls (with Ring).
    pub caller_name: String,
    /// With video.
    pub video: bool,
    /// What happened.
    pub state: CallState,
}

impl Talk {
    /// Registers Talk's VoIP token with Hearth so calls ring the app while
    /// it is closed: on Apple PushKit's token (hex) with its APNs
    /// environment (`production`, `development`), on Android the Talk
    /// app's FCM token (no environment). Bound to this session: a sign-out
    /// stops the pushes.
    pub async fn register_push(&self, platform: &str, token: &str, environment: Option<&str>) -> Result<()> {
        let body = types::PushDeviceBody {
            environment: environment.map(str::to_string),
            kind: Some("voip".into()),
            platform: platform.into(),
            token: token.into(),
        };
        self.api.push_register(&body).await?;
        Ok(())
    }
}

/// Reads a call push's payload (APNs' JSON, or FCM's data map as JSON):
/// None when it is no call push.
pub fn call_push(payload: &str) -> Option<CallPush> {
    let v: serde_json::Value = serde_json::from_str(payload).ok()?;
    // APNs: {"aps":{}, "call":{...numbers}}; FCM: {"kind":"call", ...strings}.
    let c = match v.get("call") {
        Some(inner) if inner.is_object() => inner.clone(),
        _ if v.get("kind").and_then(|k| k.as_str()) == Some("call") => v.clone(),
        _ => return None,
    };
    let int = |k: &str| match c.get(k)? {
        serde_json::Value::Number(n) => n.as_i64(),
        serde_json::Value::String(s) => s.parse().ok(),
        _ => None,
    };
    let state = match c.get("state")?.as_str()? {
        "ring" => CallState::Ring,
        "answered" => CallState::Answered,
        "end" => CallState::End,
        _ => return None,
    };
    let video = match c.get("video") {
        Some(serde_json::Value::Bool(b)) => *b,
        Some(serde_json::Value::String(s)) => s == "true",
        _ => false,
    };
    Some(CallPush {
        room_id: int("room")?,
        call_id: int("call")?,
        caller_name: c.get("caller").and_then(|x| x.as_str()).unwrap_or_default().to_string(),
        video,
        state,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apple_and_android_call_pushes_read_alike() {
        // As Hearth's APNs sender writes it (internal/push call.go).
        let apns = r#"{"aps":{},"call":{"room":7,"call":3,"caller":"Ben Okafor","video":true,"state":"ring"}}"#;
        // As its FCM sender's data message arrives (every value a string).
        let fcm = r#"{"kind":"call","room":"7","call":"3","caller":"Ben Okafor","video":"true","state":"ring"}"#;
        let want =
            CallPush { room_id: 7, call_id: 3, caller_name: "Ben Okafor".into(), video: true, state: CallState::Ring };
        assert_eq!(call_push(apns), Some(want.clone()));
        assert_eq!(call_push(fcm), Some(want));
        let end = call_push(r#"{"aps":{},"call":{"room":7,"call":3,"state":"end"}}"#).unwrap();
        assert_eq!((end.state, end.caller_name.as_str(), end.video), (CallState::End, "", false));
        // An ordinary notification is no call push.
        assert_eq!(call_push(r#"{"aps":{"alert":{"title":"Hearth"}},"kind":"share"}"#), None);
        assert_eq!(call_push("not json"), None);
    }
}
