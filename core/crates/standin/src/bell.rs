//! The stand-in's bell (Hearth's notifications API,
//! internal/notifications): three fixed notifications, newest first, all
//! unread (a share, a mention in a chat, a comment on a file), listed
//! with the unread count, read one by one or all, dismissed one by one,
//! cleared up to the newest one listed. Each change is told to the open
//! event streams as Hearth tells it: `notification` (a new one, its JSON)
//! and `notifications` (`{"t": "read" | "removed" | "cleared", ...,
//! "unread"}`), so an app in front follows at once.
//!
//! `POST /standin/bell/web` is the person at the web's bell or on another
//! device: `{"delete": id}`, `{"read": id}` (0: all), `{"clear": true}`
//! or `{"add": "subject"}`. `GET /standin/bell` is the list as Hearth has
//! it, for a test to see that what an app did arrived.

use super::{Answer, json_answer, talk};
use serde_json::{Value, json};
use std::sync::mpsc::Sender;
use tiny_http::Method;

/// The bell: Hearth's notifications of the one person the tests sign in.
pub(crate) struct Bell {
    /// Newest first.
    items: Vec<Value>,
    /// The next notification's id.
    next: i64,
    /// The open event streams.
    streams: Vec<Sender<String>>,
}

impl Default for Bell {
    fn default() -> Self {
        Bell::fixed()
    }
}

impl Bell {
    /// The fixed three.
    pub(crate) fn fixed() -> Self {
        let items = vec![
            json!({"id": 3, "kind": "share", "subject": "Ben Okafor shared Budget 2026.xlsx with you",
                   "link": "/files/all/Documents", "createdAt": talk::real_text(0)}),
            json!({"id": 2, "kind": "mention", "subject": "Grace Hopper mentioned you in Weekend trip",
                   "link": "/talk/r/2", "createdAt": talk::real_text(0)}),
            json!({"id": 1, "kind": "comment", "subject": "Ben Okafor commented on Welcome.txt",
                   "link": "/files/all", "createdAt": talk::real_text(0)}),
        ];
        Bell { items, next: 4, streams: Vec::new() }
    }

    /// Back to the start, keeping the open streams (which are told, so
    /// an app in front shows the fixed three again).
    pub(crate) fn reset(&mut self) {
        let streams = std::mem::take(&mut self.streams);
        *self = Bell::fixed();
        self.streams = streams;
        self.tell(json!({"t": "cleared"}));
    }

    /// Adds one of the person's event streams.
    pub(crate) fn add_stream(&mut self, tx: Sender<String>) {
        self.streams.push(tx);
    }

    fn unread(&self) -> usize {
        self.items.iter().filter(|n| n["readAt"].is_null()).count()
    }

    /// Tells the streams of a change, with the unread count left.
    fn tell(&mut self, mut change: Value) {
        change["unread"] = json!(self.unread());
        let msg = format!("event: notifications\ndata: {change}\n\n");
        self.streams.retain(|tx| tx.send(msg.clone()).is_ok());
    }

    /// One read (`id`), or all (None).
    fn read(&mut self, id: Option<i64>) {
        let mut any = false;
        for n in self.items.iter_mut() {
            if n["readAt"].is_null() && id.is_none_or(|id| n["id"] == id) {
                n["readAt"] = json!(talk::real_text(0));
                any = true;
            }
        }
        if any {
            self.tell(json!({"t": "read", "id": id.unwrap_or(0)}));
        }
    }

    /// One dismissed.
    fn delete(&mut self, id: i64) {
        let before = self.items.len();
        self.items.retain(|n| n["id"] != id);
        if self.items.len() != before {
            self.tell(json!({"t": "removed", "id": id}));
        }
    }

    /// Every one up to `through` dismissed (0: every one).
    fn clear(&mut self, through: i64) {
        let before = self.items.len();
        self.items.retain(|n| through != 0 && n["id"].as_i64().unwrap_or(0) > through);
        if self.items.len() != before {
            self.tell(json!({"t": "cleared", "through": through}));
        }
    }

    /// A new one, told as Hearth tells it.
    fn add(&mut self, subject: &str) -> Value {
        let n = json!({"id": self.next, "kind": "share", "subject": subject, "link": "/files/all",
                       "createdAt": talk::real_text(0)});
        self.next += 1;
        self.items.insert(0, n.clone());
        let msg = format!("event: notification\ndata: {n}\n\n");
        self.streams.retain(|tx| tx.send(msg.clone()).is_ok());
        n
    }

    fn list(&self) -> Value {
        json!({"items": self.items, "unread": self.unread()})
    }

    /// The bell's routes; None for any other path. `signed_in`: the
    /// request carries a session (Hearth's API needs one, the stand-in's
    /// own controls do not).
    pub(crate) fn route(&mut self, m: &Method, url: &url::Url, body: &Value, signed_in: bool) -> Option<Answer> {
        let path = url.path();
        if path == "/standin/bell" && *m == Method::Get {
            return Some(json_answer(200, &self.list()));
        }
        if path == "/standin/bell/web" && *m == Method::Post {
            if let Some(id) = body["delete"].as_i64() {
                self.delete(id);
            } else if let Some(id) = body["read"].as_i64() {
                self.read(Some(id).filter(|id| *id != 0));
            } else if body["clear"] == true {
                self.clear(0);
            } else if let Some(subject) = body["add"].as_str() {
                return Some(json_answer(201, &self.add(subject)));
            }
            return Some(json_answer(204, &Value::Null));
        }
        let rest = path.strip_prefix("/api/v1/notifications").filter(|_| signed_in)?;
        match (m, rest.trim_start_matches('/')) {
            (Method::Get, "") => Some(json_answer(200, &self.list())),
            (Method::Post, "read") => {
                self.read(body["id"].as_i64().filter(|id| *id != 0));
                Some(json_answer(204, &Value::Null))
            }
            (Method::Delete, "") => {
                let through = url.query_pairs().find(|(k, _)| k == "through").and_then(|(_, v)| v.parse().ok());
                self.clear(through.unwrap_or(0));
                Some(json_answer(204, &Value::Null))
            }
            (Method::Delete, id) => {
                self.delete(id.parse().ok()?);
                Some(json_answer(204, &Value::Null))
            }
            _ => None,
        }
    }
}
