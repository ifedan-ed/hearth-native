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
//!
//! A meeting may be held on an outside service instead (plugNmeet, Zoom,
//! ...: [`MeetingView::service`]). Hearth has no call for it: after the
//! same lobby it gives the service's own address, good for a short time,
//! which the app opens in a browser ([`Meeting::open_service`]).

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

/// The services that take a meeting's visitor out of Hearth, by Hearth's
/// id, with the name shown (the web's shared/providers.ts).
const SERVICES: [(&str, &str); 7] = [
    ("plugnmeet", "plugNmeet"),
    ("google_meet", "Google Meet"),
    ("zoom", "Zoom"),
    ("teams", "Microsoft Teams"),
    ("webex", "Webex"),
    ("bigbluebutton", "BigBlueButton"),
    ("jitsi", "Jitsi Meet"),
];

/// Whether an outside service's meeting can be joined.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceState {
    /// Join opens it.
    Ready,
    /// The service is still making it.
    Preparing,
    /// The service refused to make it.
    Failed,
    /// The service never said whether it made it.
    Uncertain,
    /// The service or the organiser's account is not connected now.
    Unavailable,
}

/// The outside service a meeting is held on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeetingService {
    /// Hearth's id of it.
    pub id: String,
    /// Its name; None: a service this build does not know, whose meeting
    /// is joined on its web page ([`Meeting::page`]).
    pub name: Option<String>,
    /// Whether it can be joined.
    pub state: ServiceState,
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
    /// The outside service it is held on (None: Talk's own call).
    pub service: Option<MeetingService>,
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

/// What asking for an outside service's meeting came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServiceJoin {
    /// Let in: the service's address for this visitor, to open at once
    /// (it is good for a short time, and theirs alone).
    Open(String),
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
        Ok(view_of(self.api.talk_meeting(&self.token, g.as_deref()).await?))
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

    /// Asks for the outside service's meeting (`service`: its id): its
    /// address, still waiting (knocked), or turned away.
    pub async fn open_service(&self, service: &str) -> Result<ServiceJoin, ApiError> {
        let g = self.guest();
        let answer = if service == "plugnmeet" {
            self.api.talk_meeting_plugnmeet(&self.token, g.as_deref()).await
        } else {
            self.api.talk_meeting_conference(&self.token, g.as_deref()).await
        };
        match answer {
            Ok(a) if leaves_hearth(&a.url, &self.page()) => Ok(ServiceJoin::Open(a.url)),
            // Never with the address: it lets whoever has it in.
            Ok(_) => Err(ApiError::Decode("the meeting service's address".into())),
            Err(ApiError::Api { code, .. }) if code == LOBBY => Ok(ServiceJoin::Waiting),
            Err(ApiError::Api { code, .. }) if code == TURNED_AWAY => Ok(ServiceJoin::TurnedAway),
            Err(e) => Err(e),
        }
    }

    /// The meeting's page on the web.
    pub fn page(&self) -> String {
        self.api.site_url(&format!("/meet/{}", self.token))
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
        Ok(view_of(self.api.talk_meeting_lobby(&self.token, &body).await?))
    }

    /// The organiser's "Let people in directly".
    pub async fn set_door(&self, open: bool) -> Result<MeetingView, ApiError> {
        Ok(view_of(self.api.talk_meeting_door(&self.token, &types::MeetDoorInputBody { open }).await?))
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
}

/// Whether `address` is a web address of another host than Hearth's, as a
/// service's always is, with no name or password in it.
fn leaves_hearth(address: &str, hearth: &str) -> bool {
    let (Ok(to), Ok(from)) = (url::Url::parse(address), url::Url::parse(hearth)) else { return false };
    to.scheme() == "https" && to.origin() != from.origin() && to.username().is_empty() && to.password().is_none()
}

/// The outside service of a meeting, from Hearth's `provider` and
/// `providerState` (both absent: Talk's own call).
fn service_of(provider: Option<String>, state: Option<&str>, on: bool) -> Option<MeetingService> {
    if provider.is_none() && state.is_none() {
        return None;
    }
    let id = provider.unwrap_or_default();
    let name = SERVICES.iter().find(|(known, _)| *known == id).map(|(_, name)| name.to_string());
    let state = match state {
        Some("pending") => ServiceState::Preparing,
        Some("failed") => ServiceState::Failed,
        Some("uncertain") => ServiceState::Uncertain,
        None | Some("ready") if on => ServiceState::Ready,
        _ => ServiceState::Unavailable,
    };
    Some(MeetingService { id, name, state })
}

/// Hearth's view in the apps' terms.
fn view_of(v: types::TalkMeetingView) -> MeetingView {
    let service = service_of(v.provider, v.provider_state.as_deref(), v.calls);
    let call = v.call.filter(|c| c.ended_at.is_none());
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
        service,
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
    use super::{ServiceState, leaves_hearth, service_of, token_of_link};

    #[test]
    fn a_meeting_says_which_service_holds_it() {
        assert_eq!(service_of(None, None, true), None, "Talk's own call");
        let of = |id: &str, state: Option<&str>, on| service_of(Some(id.into()), state, on).unwrap();
        let p = of("plugnmeet", None, true);
        assert_eq!((p.name.as_deref(), p.state), (Some("plugNmeet"), ServiceState::Ready));
        assert_eq!(of("plugnmeet", None, false).state, ServiceState::Unavailable);
        assert_eq!(of("zoom", Some("pending"), false).state, ServiceState::Preparing);
        assert_eq!(of("teams", Some("failed"), false).state, ServiceState::Failed);
        assert_eq!(of("webex", Some("uncertain"), false).state, ServiceState::Uncertain);
        assert_eq!(of("webex", Some("a later word"), true).state, ServiceState::Unavailable);
        assert_eq!(of("a later service", Some("ready"), true).name, None);
    }

    #[test]
    fn only_another_hosts_address_is_opened() {
        let hearth = "https://hearth.example/meet/AbCdEfGhIjKlMnOpQrSt_-";
        assert!(leaves_hearth("https://meet.example/?access_token=x", hearth));
        assert!(!leaves_hearth("https://hearth.example/meet/AbCdEfGhIjKlMnOpQrSt_-", hearth));
        assert!(!leaves_hearth("http://meet.example/", hearth));
        assert!(!leaves_hearth("https://me:secret@meet.example/", hearth));
        assert!(!leaves_hearth("intent://meet.example/", hearth));
    }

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
