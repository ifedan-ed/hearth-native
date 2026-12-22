//! Meetings by their link (Hearth's talk-meeting-*; the web's
//! /meet/<token> page): a calendar event's or a booking's call, reached by
//! anyone with the link. A signed-in person comes in as themselves (the
//! app's session goes with every request); anyone else types a name and
//! gets a guest's token, sent back in `X-Talk-Guest`. Asking for the call
//! is also the lobby's knock: Hearth answers `talk_meeting_lobby` while
//! the visitor waits, and the call itself once someone lets them in.
//!
//! A meeting needs no Talk keys: its call has no end-to-end key (Hearth
//! can see and hear it, as the web says), so this works without
//! [`crate::Talk`], also for a guest whose app is signed in nowhere.

use hearth_core_api::{Client, Error as ApiError, types};
use std::sync::Mutex;

/// Hearth's refusal while the visitor waits in the lobby.
const LOBBY: &str = "talk_meeting_lobby";
/// Hearth's refusal of a visitor someone turned away.
const TURNED_AWAY: &str = "talk_meeting_turned_away";

/// Someone waiting in the lobby.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waiter {
    /// Who, as the call knows them (a person's id, a guest's negated).
    pub who: i64,
    /// The name they come under.
    pub name: String,
}

/// A meeting as its page shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeetingView {
    /// The event's title.
    pub title: String,
    /// The organiser's name.
    pub organiser: String,
    /// When it starts, Unix ms.
    pub starts_at_ms: i64,
    /// When it ends, Unix ms (None: no end).
    pub ends_at_ms: Option<i64>,
    /// Ended (its time passed, or the organiser ended it).
    pub ended: bool,
    /// The one asking organises it (may open the door and end it).
    pub organising: bool,
    /// The name the one asking joins under ("": a visitor who has not
    /// typed one yet).
    pub me: String,
    /// Hearth has calls.
    pub calls: bool,
    /// The call going on: its id.
    pub call_id: Option<i64>,
    /// How many are in it.
    pub in_call: u32,
    /// "Let people in directly" is on.
    pub door: bool,
    /// Where the one asking stands: "" straight in, "ask", "waiting",
    /// "admitted", "refused".
    pub lobby: String,
    /// The one asking may let others in; `waiting` is then who waits.
    pub admits: bool,
    /// Who waits in the lobby.
    pub waiting: Vec<Waiter>,
    /// The meeting is held on another service (plugNmeet, Zoom, ...): its
    /// page on the web, where it is joined. Talk has no part in it. None:
    /// Talk's own.
    pub web_page: Option<String>,
}

/// LiveKit's address and token for the meeting's call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeetingJoin {
    /// Hearth's call id.
    pub call_id: i64,
    /// LiveKit's address.
    pub url: String,
    /// LiveKit's token.
    pub token: String,
}

/// What asking for the call came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MeetingCall {
    /// In: LiveKit's address and token.
    Joined(MeetingJoin),
    /// Waiting in the lobby: ask again in a few seconds (the next knock).
    Waiting,
    /// Someone in the meeting turned the visitor away.
    TurnedAway,
}

/// One meeting by its link's token, for one visitor.
pub struct Meeting {
    api: Client,
    token: String,
    /// The guest's token once the visitor typed a name (None: signed in,
    /// or not yet).
    guest: Mutex<Option<String>>,
}

impl Meeting {
    /// A meeting over Hearth's client (signed in or not); `guest`: a
    /// guest's token kept from before, to come back under the same name.
    pub fn new(api: Client, token: &str, guest: Option<String>) -> Meeting {
        Meeting { api, token: token.to_string(), guest: Mutex::new(guest.filter(|g| !g.is_empty())) }
    }

    fn guest(&self) -> Option<String> {
        self.guest.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// The guest's token, for the app to keep (None: none).
    pub fn guest_token(&self) -> Option<String> {
        self.guest()
    }

    /// The meeting now.
    pub async fn view(&self) -> Result<MeetingView, ApiError> {
        let g = self.guest();
        Ok(self.view_of(self.api.talk_meeting(&self.token, g.as_deref()).await?))
    }

    /// Comes in as a guest under `name`; the meeting then as that guest.
    pub async fn join_as_guest(&self, name: &str) -> Result<MeetingView, ApiError> {
        let s = self.api.talk_meeting_guest(&self.token, &types::MeetGuestInputBody { name: name.to_string() }).await?;
        *self.guest.lock().unwrap_or_else(|e| e.into_inner()) = Some(s.token);
        self.view().await
    }

    /// Asks for the call: in, still waiting (knocked), or turned away.
    pub async fn call(&self, video: bool) -> Result<MeetingCall, ApiError> {
        let g = self.guest();
        match self.api.talk_meeting_call(&self.token, g.as_deref(), None, &types::MeetCallInputBody { video }).await {
            Ok(j) => Ok(MeetingCall::Joined(MeetingJoin { call_id: j.call.id, url: j.url, token: j.token })),
            Err(ApiError::Api { code, .. }) if code == LOBBY => Ok(MeetingCall::Waiting),
            Err(ApiError::Api { code, .. }) if code == TURNED_AWAY => Ok(MeetingCall::TurnedAway),
            Err(e) => Err(e),
        }
    }

    /// Hangs up in the meeting's call.
    pub async fn leave(&self, call_id: i64) -> Result<(), ApiError> {
        let g = self.guest();
        self.api.talk_meeting_leave(&self.token, call_id, g.as_deref(), None, None).await?;
        Ok(())
    }

    /// Lets people in from the lobby (`admit`) or turns them away; `who`
    /// empty: everyone waiting.
    pub async fn decide(&self, who: Vec<i64>, admit: bool) -> Result<MeetingView, ApiError> {
        let body = types::MeetLobbyInputBody { admit, who: (!who.is_empty()).then_some(who) };
        Ok(self.view_of(self.api.talk_meeting_lobby(&self.token, &body).await?))
    }

    /// The organiser's "Let people in directly".
    pub async fn set_door(&self, open: bool) -> Result<MeetingView, ApiError> {
        Ok(self.view_of(self.api.talk_meeting_door(&self.token, &types::MeetDoorInputBody { open }).await?))
    }

    /// End for everyone in the meeting's call (those who may let people
    /// in: the organiser and the event's Hearth people): false when Hearth
    /// says this person may not (403), and the apps hide the button.
    pub async fn end_call(&self, call_id: i64) -> Result<bool, ApiError> {
        let g = self.guest();
        match self.api.talk_meeting_call_end(&self.token, call_id, g.as_deref()).await {
            Ok(_) => Ok(true),
            Err(ApiError::Api { status: 403, .. }) => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// The organiser ends the meeting for everyone.
    pub async fn end(&self) -> Result<(), ApiError> {
        self.api.talk_meeting_end(&self.token).await
    }

    /// Hearth's view in the apps' terms.
    fn view_of(&self, v: types::TalkMeetingView) -> MeetingView {
        let call = v.call.filter(|c| c.ended_at.is_none());
        let elsewhere = v.provider.is_some() || v.provider_state.is_some();
        let web_page = elsewhere.then(|| self.api.site_url(&format!("/meet/{}", self.token)));
        MeetingView {
            title: v.title,
            organiser: v.organiser,
            starts_at_ms: crate::ms(&v.starts_at),
            ends_at_ms: v.ends_at.as_deref().map(crate::ms),
            ended: v.ended,
            organising: v.organising,
            me: v.me,
            calls: v.calls,
            call_id: call.as_ref().map(|c| c.id),
            in_call: call.as_ref().map(|c| c.joined.len() as u32).unwrap_or(0),
            door: v.door,
            lobby: v.lobby.unwrap_or_default(),
            admits: v.admits,
            waiting: v.waiting.unwrap_or_default().into_iter().map(|w| Waiter { who: w.who, name: w.name }).collect(),
            web_page,
        }
    }
}

/// The meeting's token in a link (`https://<host>/meet/<token>`), when it
/// is one: 22 characters of base64url, as Hearth makes them.
pub fn token_of_link(link: &str) -> Option<String> {
    let rest = link.split_once("://").map(|(_, r)| r).unwrap_or(link);
    let path = rest.split_once('/').map(|(_, p)| p)?;
    let path = path.split(['?', '#']).next().unwrap_or_default();
    let token = path.strip_prefix("meet/")?.trim_end_matches('/');
    (token.len() == 22 && token.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
        .then(|| token.to_string())
}

#[cfg(test)]
mod tests {
    use super::token_of_link;

    #[test]
    fn meeting_links_give_their_token() {
        let t = "AbCdEfGhIjKlMnOpQrSt_-";
        assert_eq!(token_of_link(&format!("https://hearth.example/meet/{t}")), Some(t.to_string()));
        assert_eq!(token_of_link(&format!("https://hearth.example/meet/{t}/")), Some(t.to_string()));
        assert_eq!(token_of_link(&format!("https://hearth.example/meet/{t}?x=1")), Some(t.to_string()));
        assert_eq!(token_of_link("https://hearth.example/meet/short"), None);
        assert_eq!(token_of_link(&format!("https://hearth.example/talk/{t}")), None);
        assert_eq!(token_of_link(&format!("https://hearth.example/meet/{t}/more")), None);
        assert_eq!(token_of_link("https://hearth.example/meet/AbCdEfGhIjKlMnOpQrSt.!"), None);
    }
}
