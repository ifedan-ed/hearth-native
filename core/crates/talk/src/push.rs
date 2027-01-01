//! Calls that ring a closed Talk app (docs/plans/talk-core.md, 5b) and
//! notifications of new messages: the app's VoIP token registered with
//! Hearth (push-register, kind `voip`; on Android Talk's one FCM token,
//! which carries its messages too), an iPhone's alert token for messages
//! (kind `chat`), and the pushes Hearth sends read back for the app.
//! Hearth pushes straight to Apple and to Google, never through a relay; a
//! call push names the room, the call and the caller, never a key; a chat
//! push names the chat and who wrote, never the words (internal/push
//! chat.go).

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
        self.register(&body).await
    }

    /// Registers an iPhone's alert token for Talk's notifications of new
    /// messages (kind `chat`, beside the VoIP token for calls) with its
    /// APNs environment. Android needs none: its Talk token (register_push)
    /// carries the messages too. Bound to this session like the other.
    pub async fn register_chat_push(&self, token: &str, environment: &str) -> Result<()> {
        let body = types::PushDeviceBody {
            environment: Some(environment.to_string()),
            kind: Some("chat".into()),
            platform: "ios".into(),
            token: token.into(),
        };
        self.register(&body).await
    }

    /// Registers a token with the phone's key (Talk's own: each app keeps
    /// its secrets to itself).
    async fn register(&self, body: &types::PushDeviceBody) -> Result<()> {
        let key = hearth_core_session::phone_key(self.secrets.as_ref());
        Ok(self.api.push_register(None, key.as_deref(), body).await?)
    }
}

/// A chat push as Hearth sends it (internal/push chat.go): a chat's new
/// messages (one notification per chat, brought up to date), or that the
/// person read the chat on some device (its notifications go).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatPush {
    /// The chat.
    pub room_id: i64,
    /// The notification's title: the group's name, or who wrote.
    pub title: String,
    /// Its text: "New message", "New message from …", "3 new messages".
    pub body: String,
    /// The chat was read: take its notifications away (no title or text).
    pub read: bool,
}

/// Reads a chat push's payload (APNs' JSON, or FCM's data map as JSON):
/// None when it is no chat push.
pub fn chat_push(payload: &str) -> Option<ChatPush> {
    let v: serde_json::Value = serde_json::from_str(payload).ok()?;
    let room_id = match v.get("room")? {
        serde_json::Value::Number(n) => n.as_i64()?,
        serde_json::Value::String(s) => s.parse().ok()?,
        _ => return None,
    };
    let text = |x: Option<&serde_json::Value>| x.and_then(|t| t.as_str()).unwrap_or_default().to_string();
    // FCM: {"kind":"chat"|"chat-read","room":"9",...}; APNs: an alert with
    // the chat as its thread, or a background push with "read".
    match v.get("kind").and_then(|k| k.as_str()) {
        Some("chat") => {
            return Some(ChatPush { room_id, title: text(v.get("title")), body: text(v.get("body")), read: false });
        }
        Some("chat-read") => return Some(ChatPush { room_id, title: String::new(), body: String::new(), read: true }),
        Some(_) => return None,
        None => {}
    }
    let aps = v.get("aps")?;
    if v.get("read").and_then(|r| r.as_bool()) == Some(true) {
        return Some(ChatPush { room_id, title: String::new(), body: String::new(), read: true });
    }
    if !aps.get("thread-id").and_then(|t| t.as_str()).is_some_and(|t| t.starts_with("talk-")) {
        return None;
    }
    let alert = aps.get("alert")?;
    Some(ChatPush { room_id, title: text(alert.get("title")), body: text(alert.get("body")), read: false })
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

    #[test]
    fn apple_and_android_chat_pushes_read_alike() {
        // As Hearth's senders write them (internal/push chat.go).
        let apns = r#"{"aps":{"alert":{"title":"Standup","body":"New message from Bob"},"sound":"default","thread-id":"talk-9"},"room":9}"#;
        let fcm = r#"{"kind":"chat","room":"9","title":"Standup","body":"New message from Bob"}"#;
        let want = ChatPush { room_id: 9, title: "Standup".into(), body: "New message from Bob".into(), read: false };
        assert_eq!(chat_push(apns), Some(want.clone()));
        assert_eq!(chat_push(fcm), Some(want));
        let read = ChatPush { room_id: 9, title: String::new(), body: String::new(), read: true };
        assert_eq!(chat_push(r#"{"aps":{"content-available":1},"room":9,"read":true}"#), Some(read.clone()));
        assert_eq!(chat_push(r#"{"kind":"chat-read","room":"9"}"#), Some(read));
        // A call push, Hearth's own notification: no chat push.
        assert_eq!(chat_push(r#"{"kind":"call","room":"7","call":"3","state":"ring"}"#), None);
        assert_eq!(chat_push(r#"{"aps":{"alert":{"title":"Hearth"},"thread-id":"share"},"room":4}"#), None);
        assert_eq!(chat_push("not json"), None);
    }
}
