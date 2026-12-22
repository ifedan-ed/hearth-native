//! The stand-in's Talk meeting (Hearth's talk-meeting-*; internal/talk
//! meetings.go and lobby.go): one meeting, "Weekly planning", organised
//! by demo, at /meet/StandinMeetingToken_01. Demo signed in comes straight
//! in and may let others in; anyone else types a name, gets a guest's
//! token (X-Talk-Guest) and knocks by asking for the call, answered
//! `talk_meeting_lobby` (409) until let in.
//!
//! Controls for tests: `POST /standin/talk/meeting` with `{"wait": "Ada"}`
//! puts a guest in the lobby (for the organiser's Admit), with
//! `{"admit": true}` or `{"admit": false}` decides for everyone waiting
//! (for a guest's wait), `{"provider": "plugnmeet"}` holds the meeting on
//! an outside service (Hearth's id of it), whose address it gives instead
//! of a call, `{"reset": true}` starts the meeting over.

use crate::talk::real_text;
use serde_json::{Value, json};
use tiny_http::Method;

/// The meeting's link token (22 characters of base64url, as Hearth's).
pub(crate) const TOKEN: &str = "StandinMeetingToken_01";
/// The call's id while it goes on.
const CALL: i64 = 900;

/// Where a guest stands.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Lobby {
    Waiting,
    Admitted,
    Refused,
}

struct Guest {
    id: i64,
    token: String,
    name: String,
    lobby: Option<Lobby>,
}

/// The meeting's state.
#[derive(Default)]
pub(crate) struct Meetings {
    guests: Vec<Guest>,
    door: bool,
    ended: bool,
    /// Who is in the call, as the call knows them.
    joined: Vec<i64>,
    /// The outside service it is held on (Hearth's id), if any.
    provider: Option<String>,
}

type Answer = Option<(u16, Value)>;

fn refuse(status: u16, code: &str, message: &str) -> Answer {
    Some((status, json!({"status": status, "code": code, "message": message})))
}

impl Meetings {
    /// Answers `/api/v1/talk/meet/...` for demo signed in (`demo`) or a
    /// visitor with `guest` (X-Talk-Guest), or None for another path.
    pub(crate) fn route(&mut self, m: &Method, path: &str, demo: bool, guest: Option<&str>, body: &Value) -> Answer {
        let rest = path.strip_prefix("/api/v1/talk/meet/")?;
        let parts: Vec<&str> = rest.split('/').collect();
        if parts.first() != Some(&TOKEN) {
            return refuse(404, "talk_no_meeting", "This meeting is not there");
        }
        if self.ended {
            return refuse(410, "talk_meeting_ended", "This meeting has ended");
        }
        let g = guest.and_then(|t| self.guests.iter().position(|g| g.token == t));
        match (m, &parts[1..]) {
            (Method::Get, []) => Some((200, self.view(demo, g))),
            (Method::Post, ["guest"]) => {
                let name = body["name"].as_str().unwrap_or("").trim().to_string();
                if name.is_empty() {
                    return refuse(422, "talk_bad_guest_name", "Type your name");
                }
                let id = self.guests.len() as i64 + 1;
                let token = format!("meet-guest-{id}");
                self.guests.push(Guest { id, token: token.clone(), name: name.clone(), lobby: None });
                Some((200, json!({"token": token, "name": name})))
            }
            (Method::Post, ["call"]) => {
                if self.provider.is_some() {
                    return refuse(404, "talk_calls_off", "Calls are not on for this server");
                }
                let who = match self.admitted(demo, g) {
                    Ok(who) => who,
                    Err(refused) => return refused,
                };
                if !self.joined.contains(&who) {
                    self.joined.push(who);
                }
                let token = format!("lk-meet-{who}");
                Some((200, json!({"call": self.call_json(), "url": "wss://livekit.standin", "token": token})))
            }
            (Method::Post, [way @ ("plugnmeet" | "conference")]) => {
                let plugnmeet = match self.provider.as_deref() {
                    None => return refuse(404, "talk_no_meeting", "This meeting is not there"),
                    Some(p) => p == "plugnmeet",
                };
                if plugnmeet != (*way == "plugnmeet") {
                    return refuse(503, "conference_unavailable", "The meeting service is unavailable");
                }
                match self.admitted(demo, g) {
                    Ok(who) => Some((200, json!({"url": format!("https://meet.standin.example/?access_token=t{who}")}))),
                    Err(refused) => refused,
                }
            }
            (Method::Post, ["calls", _, "leave"]) => {
                let who = if demo { crate::talk::DEMO } else { -g.map(|i| self.guests[i].id).unwrap_or(0) };
                self.joined.retain(|j| *j != who);
                Some((200, self.call_json()))
            }
            (Method::Post, ["lobby"]) if demo => {
                let admit = body["admit"].as_bool().unwrap_or(false);
                let who: Vec<i64> =
                    body["who"].as_array().map(|a| a.iter().filter_map(Value::as_i64).collect()).unwrap_or_default();
                self.decide(&who, admit);
                Some((200, self.view(demo, None)))
            }
            (Method::Put, ["door"]) if demo => {
                self.door = body["open"].as_bool().unwrap_or(false);
                if self.door {
                    self.decide(&[], true);
                }
                Some((200, self.view(demo, None)))
            }
            (Method::Post, ["end"]) if demo => {
                self.ended = true;
                Some((204, Value::Null))
            }
            (_, ["lobby" | "door" | "end"]) => {
                refuse(403, "talk_not_admitter", "Only the meeting's people let others in")
            }
            _ => None,
        }
    }

    /// Who asks to come in, as the call knows them, once the lobby lets
    /// them (the knock); else Hearth's refusal.
    fn admitted(&mut self, demo: bool, g: Option<usize>) -> Result<i64, Answer> {
        if demo {
            return Ok(crate::talk::DEMO);
        }
        let Some(i) = g else { return Err(refuse(401, "talk_no_visitor", "Type your name first")) };
        let gst = &mut self.guests[i];
        match gst.lobby {
            Some(Lobby::Refused) => {
                return Err(refuse(403, "talk_meeting_turned_away", "You were not let into this meeting"));
            }
            Some(Lobby::Admitted) => {}
            _ if self.door => gst.lobby = Some(Lobby::Admitted),
            _ => {
                gst.lobby = Some(Lobby::Waiting);
                return Err(refuse(409, "talk_meeting_lobby", "Waiting for someone to let you in"));
            }
        }
        Ok(-gst.id)
    }

    /// Lets in (or turns away) those waiting: `who` as the call knows
    /// them (a guest's id negated), empty for everyone.
    fn decide(&mut self, who: &[i64], admit: bool) {
        for g in self.guests.iter_mut().filter(|g| g.lobby == Some(Lobby::Waiting)) {
            if who.is_empty() || who.contains(&-g.id) {
                g.lobby = Some(if admit { Lobby::Admitted } else { Lobby::Refused });
            }
        }
    }

    fn call_json(&self) -> Value {
        json!({"id": CALL, "room": 0, "startSeq": 0, "keySeq": 0, "startedBy": crate::talk::DEMO, "video": true,
               "joined": self.joined, "people": [], "startedAt": real_text(0)})
    }

    fn view(&self, demo: bool, g: Option<usize>) -> Value {
        let (me, lobby) = match (demo, g) {
            (true, _) => ("Demo Person".to_string(), String::new()),
            (false, Some(i)) => {
                let gst = &self.guests[i];
                let lobby = match gst.lobby {
                    None => {
                        if self.door {
                            ""
                        } else {
                            "ask"
                        }
                    }
                    Some(Lobby::Waiting) => "waiting",
                    Some(Lobby::Admitted) => "admitted",
                    Some(Lobby::Refused) => "refused",
                };
                (gst.name.clone(), lobby.to_string())
            }
            (false, None) => (String::new(), if self.door { String::new() } else { "ask".to_string() }),
        };
        let waiting: Vec<Value> = self
            .guests
            .iter()
            .filter(|g| demo && g.lobby == Some(Lobby::Waiting))
            .map(|g| json!({"who": -g.id, "name": g.name, "since": real_text(0)}))
            .collect();
        let mut v = json!({"title": "Weekly planning", "organiser": "Demo Person", "startsAt": real_text(-600),
            "endsAt": real_text(3000), "untilSet": false, "ended": false, "organising": demo, "me": me,
            "calls": true, "door": self.door, "lobby": lobby, "admits": demo, "waiting": waiting});
        if let Some(p) = &self.provider {
            v["provider"] = json!(p);
        }
        if !self.joined.is_empty() {
            v["call"] = self.call_json();
        }
        v
    }

    /// The tests' controls (`POST /standin/talk/meeting`).
    pub(crate) fn control(&mut self, body: &Value) -> (u16, Value) {
        if body["reset"].as_bool() == Some(true) {
            *self = Meetings::default();
        }
        if let Some(p) = body["provider"].as_str() {
            self.provider = Some(p.to_string());
        }
        if let Some(name) = body["wait"].as_str() {
            let id = self.guests.len() as i64 + 1;
            self.guests.push(Guest {
                id,
                token: format!("meet-guest-{id}"),
                name: name.to_string(),
                lobby: Some(Lobby::Waiting),
            });
        }
        if let Some(admit) = body["admit"].as_bool() {
            self.decide(&[], admit);
        }
        (200, self.view(true, None))
    }
}
