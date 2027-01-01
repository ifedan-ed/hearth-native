//! Talk meetings by their link for the apps (hearth-core-talk meeting.rs):
//! Hearth Talk opens `https://<host>/meet/<token>` and joins it natively,
//! as the signed-in person or as a guest under a typed name, through the
//! lobby. The call is LiveKit's, without an end-to-end key; its chat goes
//! over LiveKit's data channel in the app, as on the web.

use super::{CoreError, Hearth};
use hearth_core_talk as core_talk;
use std::sync::Arc;

/// Someone waiting in a meeting's lobby.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct MeetingWaiter {
    /// Who, as the call knows them (a person's id, a guest's negated).
    pub who: i64,
    /// The name they come under.
    pub name: String,
}

/// A meeting as its page shows it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct MeetingInfo {
    /// The event's title.
    pub title: String,
    /// The organiser's name.
    pub organiser: String,
    /// Starts, Unix ms.
    pub starts_at_ms: i64,
    /// Ends, Unix ms (None: no end).
    pub ends_at_ms: Option<i64>,
    /// It has ended.
    pub ended: bool,
    /// The one asking organises it.
    pub organising: bool,
    /// The name the one asking joins under ("": none typed yet).
    pub me: String,
    /// Hearth has calls.
    pub calls: bool,
    /// The call going on.
    pub call_id: Option<i64>,
    /// How many are in it.
    pub in_call: u32,
    /// "Let people in directly" is on.
    pub door: bool,
    /// Where the one asking stands: "", "ask", "waiting", "admitted",
    /// "refused".
    pub lobby: String,
    /// The one asking may let others in.
    pub admits: bool,
    /// Who waits.
    pub waiting: Vec<MeetingWaiter>,
    /// The meeting is held on another service: its page on the web, which
    /// the app opens in a browser at once. None: Talk's own.
    pub web_page: Option<String>,
}

impl From<core_talk::MeetingView> for MeetingInfo {
    fn from(v: core_talk::MeetingView) -> Self {
        MeetingInfo {
            title: v.title,
            organiser: v.organiser,
            starts_at_ms: v.starts_at_ms,
            ends_at_ms: v.ends_at_ms,
            ended: v.ended,
            organising: v.organising,
            me: v.me,
            calls: v.calls,
            call_id: v.call_id,
            in_call: v.in_call,
            door: v.door,
            lobby: v.lobby,
            admits: v.admits,
            waiting: v.waiting.into_iter().map(|w| MeetingWaiter { who: w.who, name: w.name }).collect(),
            web_page: v.web_page,
        }
    }
}

/// What asking for a meeting's call came to.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum MeetingCallState {
    /// In: LiveKit's address and token (no media key: a meeting's call
    /// has none).
    Joined {
        /// Hearth's call id.
        call_id: i64,
        /// LiveKit's address.
        url: String,
        /// LiveKit's token.
        token: String,
    },
    /// Waiting in the lobby: ask again in a few seconds.
    Waiting,
    /// Turned away.
    TurnedAway,
}

impl From<core_talk::MeetingCall> for MeetingCallState {
    fn from(c: core_talk::MeetingCall) -> Self {
        match c {
            core_talk::MeetingCall::Joined(j) => {
                MeetingCallState::Joined { call_id: j.call_id, url: j.url, token: j.token }
            }
            core_talk::MeetingCall::Waiting => MeetingCallState::Waiting,
            core_talk::MeetingCall::TurnedAway => MeetingCallState::TurnedAway,
        }
    }
}

/// One meeting for one visitor.
#[derive(uniffi::Object)]
pub struct TalkMeeting {
    inner: core_talk::Meeting,
}

/// The meeting token of a link (`https://<host>/meet/<token>`), or None.
#[uniffi::export]
pub fn meeting_token(link: String) -> Option<String> {
    core_talk::meeting::token_of_link(&link)
}

#[uniffi::export]
impl Hearth {
    /// A meeting on this core's Hearth by its token, signed in or not.
    /// `guest`: a guest's token kept from before (or None).
    pub fn meeting(&self, token: String, guest: Option<String>) -> Arc<TalkMeeting> {
        let api = self.session.api();
        // A visitor signed in to nothing stays in the meeting when somebody
        // signs in meanwhile.
        let api = if api.has_token() { api } else { api.with_session(None) };
        Arc::new(TalkMeeting { inner: core_talk::Meeting::new(api, &token, guest) })
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl TalkMeeting {
    /// The guest's token once a name was typed (for the app to keep).
    pub fn guest_token(&self) -> Option<String> {
        self.inner.guest_token()
    }

    /// The meeting now.
    pub async fn info(&self) -> Result<MeetingInfo, CoreError> {
        Ok(self.inner.view().await?.into())
    }

    /// Comes in as a guest under a name.
    pub async fn join_as_guest(&self, name: String) -> Result<MeetingInfo, CoreError> {
        Ok(self.inner.join_as_guest(&name).await?.into())
    }

    /// Asks for the call (the lobby's knock while waiting).
    pub async fn call(&self, video: bool) -> Result<MeetingCallState, CoreError> {
        Ok(self.inner.call(video).await?.into())
    }

    /// Hangs up.
    pub async fn leave(&self, call_id: i64) -> Result<(), CoreError> {
        Ok(self.inner.leave(call_id).await?)
    }

    /// Lets people in (admit) or turns them away; empty: everyone waiting.
    pub async fn decide(&self, who: Vec<i64>, admit: bool) -> Result<MeetingInfo, CoreError> {
        Ok(self.inner.decide(who, admit).await?.into())
    }

    /// "Let people in directly".
    pub async fn set_door(&self, open: bool) -> Result<MeetingInfo, CoreError> {
        Ok(self.inner.set_door(open).await?.into())
    }

    /// Ends the meeting's call for everyone (the organiser and the event's
    /// Hearth people): false when Hearth says this person may not.
    pub async fn end_call(&self, call_id: i64) -> Result<bool, CoreError> {
        Ok(self.inner.end_call(call_id).await?)
    }

    /// Ends the meeting for everyone (the organiser).
    pub async fn end(&self) -> Result<(), CoreError> {
        Ok(self.inner.end().await?)
    }
}
