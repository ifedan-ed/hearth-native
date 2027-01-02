//! The stand-in's Tasks (Hearth's tasks API, internal/httpapi/tasks.go):
//! demo's task lists (the Inbox, Errands with its sections, Work), tasks
//! due at fixed distances from today (one overdue, today's, tomorrow's,
//! a p1, a parent with subtasks, a finished one), and the changes the
//! apps make: add, quick add, change, complete (a repeating task moves
//! to its next day), move, delete, sections. Versions are checked as
//! Hearth checks them (412 for an old one). Each change is told to
//! demo's event streams as `pim.object`, as Hearth tells it.
//!
//! Quick add reads the line as Hearth's quickadd does for the words the
//! apps' tests type: today, tomorrow, a weekday, 9am or 17:30, #list,
//! /section, @label, p1 to p4, every day or week. Times are read in UTC
//! whatever zone is sent (the stand-in has no time zone data).
//!
//! `POST /standin/tasks/web-add` `{"summary", "list"}`: a task added on
//! the web, told live to the apps. `POST /standin/tasks/many`
//! `{"count"}`: that many more tasks in Work, for the budgets.

use super::{Answer, json_answer};
use hearth_core_tasks::dates::{day_of_ms, key_of_day};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::mpsc::Sender;
use tiny_http::Method;

/// The Inbox's id.
pub(crate) const INBOX: i64 = 501;
/// Errands' id.
const ERRANDS: i64 = 502;
/// Work's id.
const WORK: i64 = 503;

/// A list.
#[derive(Clone)]
struct List {
    id: i64,
    name: String,
    color: String,
    sections: Vec<String>,
}

/// Demo's tasks.
pub(crate) struct Tasks {
    lists: Vec<List>,
    tasks: Vec<Value>,
    /// Versions and names handed out.
    next: i64,
    /// Demo's open event streams.
    streams: Vec<Sender<String>>,
    /// The uid of the task each Idempotency-Key made.
    asked: HashMap<String, String>,
}

impl Default for Tasks {
    fn default() -> Self {
        Tasks::fixed()
    }
}

/// Today, in UTC, as days since 1970.
fn today() -> i64 {
    let ms =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
    day_of_ms(ms, 0)
}

fn day(offset: i64) -> String {
    key_of_day(today() + offset)
}

impl Tasks {
    /// The lists and tasks every test starts from.
    pub(crate) fn fixed() -> Tasks {
        let list = |id, name: &str, color: &str, sections: &[&str]| List {
            id,
            name: name.into(),
            color: color.into(),
            sections: sections.iter().map(|s| s.to_string()).collect(),
        };
        let mut t = Tasks {
            lists: vec![
                list(INBOX, "Inbox", "#0f6cbd", &[]),
                list(ERRANDS, "Errands", "#107c41", &["Shops", "Phone"]),
                list(WORK, "Work", "#c43e1c", &[]),
            ],
            tasks: Vec::new(),
            next: 0,
            streams: Vec::new(),
            asked: HashMap::new(),
        };
        let seeds: [(&str, i64, &str, Value); 9] = [
            ("pay-rent", INBOX, "Pay rent", json!({"due": day(-1), "priority": 1})),
            ("call-bank", INBOX, "Call the bank", json!({"due": format!("{}T09:00:00Z", day(0))})),
            ("water", INBOX, "Water the plants", json!({"due": day(0), "rrule": "FREQ=DAILY"})),
            ("stamps", ERRANDS, "Buy stamps", json!({"due": day(1), "section": "Shops", "categories": ["post"]})),
            ("dentist", ERRANDS, "Book the dentist", json!({"section": "Phone", "priority": 1})),
            ("trip", WORK, "Plan the offsite", json!({"due": day(4), "description": "Venue, dates, agenda"})),
            ("venue", WORK, "Find a venue", json!({"parent": "trip"})),
            ("agenda", WORK, "Draft the agenda", json!({"parent": "trip"})),
            (
                "report",
                WORK,
                "Send the report",
                json!({"status": "COMPLETED", "completed": format!("{}T08:00:00Z", day(-1))}),
            ),
        ];
        for (i, (uid, list, summary, extra)) in seeds.into_iter().enumerate() {
            let mut task = json!({
                "list": list, "uri": format!("{uid}.ics"), "etag": "\"e0\"", "uid": uid, "summary": summary,
                "priority": 0, "percent": 0, "status": "NEEDS-ACTION", "categories": [],
                "order": (i as i64 + 1) * 1024, "created": format!("2026-11-01T0{}:00:00Z", i % 10),
            });
            if let (Some(t), Some(e)) = (task.as_object_mut(), extra.as_object()) {
                t.extend(e.clone());
            }
            t.tasks.push(task);
        }
        t
    }

    /// Back to the start, keeping the open streams.
    pub(crate) fn reset(&mut self) {
        let streams = std::mem::take(&mut self.streams);
        *self = Tasks::fixed();
        self.streams = streams;
    }

    /// Adds one of demo's event streams.
    pub(crate) fn add_stream(&mut self, tx: Sender<String>) {
        self.streams.push(tx);
    }

    /// Tells demo's streams a task changed.
    fn tell(&mut self, list: i64, uri: &str, deleted: bool) {
        let data = json!({"collection": list, "uri": uri, "deleted": deleted, "syncToken": self.next});
        let msg = format!("event: pim.object\ndata: {data}\n\n");
        self.streams.retain(|tx| tx.send(msg.clone()).is_ok());
    }

    fn etag(&mut self) -> String {
        self.next += 1;
        format!("\"e{}\"", self.next)
    }

    fn list_json(&self, l: &List) -> Value {
        json!({"id": l.id, "ownerId": 1, "owner": "demo", "kind": "calendar", "uri": l.name.to_lowercase(),
               "name": l.name, "description": "", "color": l.color, "order": 0, "timeZone": "UTC",
               "components": ["VTODO"], "sections": l.sections, "syncToken": self.next, "writable": true,
               "owned": true, "hidden": false, "published": false, "updatedAt": "2026-12-01T00:00:00Z"})
    }

    fn find(&self, list: i64, uri: &str) -> Option<usize> {
        self.tasks.iter().position(|t| t["list"] == list && t["uri"] == uri)
    }

    /// Tasks' answers (demo's), or None for any other path.
    pub(crate) fn route(&mut self, m: &Method, url: &url::Url, key: Option<&str>, body: &Value) -> Option<Answer> {
        let path = url.path();
        if *m == Method::Post && path == "/standin/tasks/web-add" {
            let list = body["list"].as_i64().unwrap_or(INBOX);
            let summary = body["summary"].as_str().unwrap_or("From the web").to_string();
            let t = self.create(list, &json!({"summary": summary}));
            return Some(json_answer(201, &t));
        }
        if *m == Method::Post && path == "/standin/tasks/many" {
            for i in 0..body["count"].as_i64().unwrap_or(0) {
                let due = (i % 3 == 0).then(|| day(i % 30 - 10));
                self.create(WORK, &json!({"summary": format!("Task {i}"), "due": due, "order": i * 1024}));
            }
            return Some(json_answer(204, &Value::Null));
        }
        let rest = path.strip_prefix("/api/v1/tasks")?;
        let parts: Vec<&str> = rest.split('/').filter(|p| !p.is_empty()).collect();
        let makes = matches!((m, parts.as_slice()), (Method::Post, [] | ["quick"]));
        if let Some(uid) = key.filter(|_| makes).and_then(|k| self.asked.get(k))
            && let Some(t) = self.tasks.iter().find(|t| t["uid"] == uid.as_str())
        {
            return Some(json_answer(201, t));
        }
        let (status, v) = match (m, parts.as_slice()) {
            (Method::Get, []) => (200, json!({"tasks": self.tasks})),
            (Method::Get, ["lists"]) => {
                (200, json!({"lists": self.lists.iter().map(|l| self.list_json(l)).collect::<Vec<_>>()}))
            }
            (Method::Get, ["settings"]) => (200, json!({"inbox": INBOX, "defaultList": INBOX, "chosen": 0})),
            (Method::Put, ["lists", id, "sections"]) => self.sections(id.parse().unwrap_or(0), body),
            (Method::Post, []) => {
                let list = body["list"].as_i64().filter(|l| *l != 0).unwrap_or(INBOX);
                if !self.lists.iter().any(|l| l.id == list) {
                    return Some(json_answer(
                        404,
                        &json!({"status": 404, "code": "not_found", "message": "Not found"}),
                    ));
                }
                (201, self.create(list, &body["task"]))
            }
            (Method::Post, ["parse"]) => (200, self.read(body)),
            (Method::Post, ["quick"]) => {
                let r = self.read(body);
                let mut edit = body["task"].clone();
                if !edit.is_object() {
                    edit = json!({});
                }
                let list = r["list"].as_i64().unwrap_or(INBOX);
                if Some(list) != body["list"].as_i64().filter(|l| *l != 0).or(Some(INBOX)) {
                    // Another list: the screen's section and order were this one's.
                    for k in ["section", "parent", "order"] {
                        edit.as_object_mut().map(|o| o.remove(k));
                    }
                }
                for k in ["due", "rrule", "priority", "section"] {
                    if !r[k].is_null() {
                        edit[k] = r[k].clone();
                    }
                }
                if let Some(l) = r["labels"].as_array() {
                    edit["categories"] = json!(l);
                }
                edit["summary"] = r["title"].clone();
                (201, self.create(list, &edit))
            }
            (_, [list, uri, tail @ ..]) => {
                let list: i64 = list.parse().unwrap_or(0);
                let uri = uri.to_string();
                let Some(i) = self.find(list, &uri) else {
                    return Some(json_answer(
                        404,
                        &json!({"status": 404, "code": "not_found", "message": "Not found"}),
                    ));
                };
                let etag = match m {
                    &Method::Delete => url.query_pairs().find(|(k, _)| k == "etag").map(|(_, v)| v.into_owned()),
                    _ => body["etag"].as_str().map(str::to_string),
                };
                if etag.as_deref().is_some_and(|e| !e.is_empty() && self.tasks[i]["etag"] != e) {
                    return Some(json_answer(
                        412,
                        &json!({"status": 412, "code": "changed", "message": "It changed elsewhere"}),
                    ));
                }
                match (m, tail) {
                    (Method::Get, []) => (200, self.tasks[i].clone()),
                    (Method::Patch, []) => (200, self.update(i, &body["task"])),
                    (Method::Delete, []) => {
                        let uid = self.tasks[i]["uid"].clone();
                        self.tasks.retain(|t| !(t["list"] == list && (t["uri"] == uri.as_str() || t["parent"] == uid)));
                        self.tell(list, &uri, true);
                        (204, Value::Null)
                    }
                    (Method::Post, ["complete"]) => (200, self.complete(i, body)),
                    (Method::Post, ["move"]) => (200, self.move_to(i, body["to"].as_i64().unwrap_or(0))),
                    _ => (404, json!({"status": 404, "code": "not_found", "message": "Not here"})),
                }
            }
            _ => return None,
        };
        if let Some(k) = key.filter(|_| makes) {
            self.asked.insert(k.to_string(), v["uid"].as_str().unwrap_or("").to_string());
        }
        Some(json_answer(status, &v))
    }

    /// Makes a task in `list` from an edit.
    fn create(&mut self, list: i64, edit: &Value) -> Value {
        self.next += 1;
        let uid = format!("t{}", self.next);
        let mut t = json!({
            "list": list, "uri": format!("{uid}.ics"), "etag": "", "uid": uid, "summary": "",
            "priority": 0, "percent": 0, "status": "NEEDS-ACTION", "categories": [],
            "created": format!("2026-12-02T00:00:{:02}Z", self.next % 60),
        });
        apply(&mut t, edit);
        t["etag"] = self.etag().into();
        self.tasks.push(t.clone());
        self.tell(list, t["uri"].as_str().unwrap_or(""), false);
        t
    }

    fn update(&mut self, i: usize, edit: &Value) -> Value {
        apply(&mut self.tasks[i], edit);
        let e = self.etag();
        self.tasks[i]["etag"] = e.into();
        let (list, uri) =
            (self.tasks[i]["list"].as_i64().unwrap_or(0), self.tasks[i]["uri"].as_str().unwrap_or("").to_string());
        self.tell(list, &uri, false);
        self.tasks[i].clone()
    }

    /// Completes or opens a task; a repeating one done moves to its next
    /// day and stays open, as Hearth's does.
    fn complete(&mut self, i: usize, body: &Value) -> Value {
        let done = body["done"].as_bool().unwrap_or(false);
        let mut out = Vec::new();
        let mut changed = vec![i];
        if done && body["children"].as_bool().unwrap_or(false) {
            let uid = self.tasks[i]["uid"].clone();
            let list = self.tasks[i]["list"].clone();
            changed.extend(
                (0..self.tasks.len()).filter(|&j| self.tasks[j]["list"] == list && self.tasks[j]["parent"] == uid),
            );
        }
        for j in changed {
            let t = &mut self.tasks[j];
            let repeats = t["rrule"].as_str().is_some_and(|r| !r.is_empty());
            if done && repeats {
                let next = t["due"].as_str().and_then(hearth_core_tasks::dates::day_of_key).map(|d| d + 1);
                if let Some(d) = next {
                    t["due"] = key_of_day(d).into();
                }
            } else if done {
                t["status"] = "COMPLETED".into();
                t["percent"] = 100.into();
                t["completed"] = format!("{}T12:00:00Z", day(0)).into();
            } else {
                t["status"] = "NEEDS-ACTION".into();
                t["percent"] = 0.into();
                t.as_object_mut().map(|o| o.remove("completed"));
            }
            let e = self.etag();
            self.tasks[j]["etag"] = e.into();
            out.push(self.tasks[j].clone());
        }
        let (list, uri) =
            (self.tasks[i]["list"].as_i64().unwrap_or(0), self.tasks[i]["uri"].as_str().unwrap_or("").to_string());
        self.tell(list, &uri, false);
        json!({"tasks": out})
    }

    /// Moves a task and its subtasks to another list, out of any section.
    fn move_to(&mut self, i: usize, to: i64) -> Value {
        let uid = self.tasks[i]["uid"].clone();
        let from = self.tasks[i]["list"].clone();
        for t in self.tasks.iter_mut().filter(|t| t["list"] == from && (t["uid"] == uid || t["parent"] == uid)) {
            t["list"] = to.into();
            t.as_object_mut().map(|o| o.remove("section"));
        }
        let e = self.etag();
        self.tasks[i]["etag"] = e.into();
        let uri = self.tasks[i]["uri"].as_str().unwrap_or("").to_string();
        self.tell(to, &uri, false);
        self.tasks[i].clone()
    }

    fn sections(&mut self, list: i64, body: &Value) -> (u16, Value) {
        let names: Vec<String> = body["sections"]
            .as_array()
            .map(|a| a.iter().filter_map(|s| s.as_str().map(str::to_string)).collect())
            .unwrap_or_default();
        let renamed: Vec<(String, String)> = body["renamed"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|r| (r["from"].as_str().unwrap_or("").to_string(), r["to"].as_str().unwrap_or("").to_string()))
                    .collect()
            })
            .unwrap_or_default();
        let Some(l) = self.lists.iter_mut().find(|l| l.id == list) else {
            return (404, json!({"status": 404, "code": "not_found", "message": "Not found"}));
        };
        l.sections = names.clone();
        for t in self.tasks.iter_mut().filter(|t| t["list"] == list) {
            let Some(s) = t["section"].as_str().map(str::to_string) else { continue };
            if let Some((_, to)) = renamed.iter().find(|(f, _)| *f == s) {
                t["section"] = to.clone().into();
            } else if !names.contains(&s) {
                t.as_object_mut().map(|o| o.remove("section"));
            }
        }
        let l = self.lists.iter().find(|l| l.id == list).cloned();
        self.next += 1;
        (200, l.map(|l| self.list_json(&l)).unwrap_or(Value::Null))
    }

    /// Reads a quick-add line (see the module's words).
    fn read(&self, body: &Value) -> Value {
        let text = body["text"].as_str().unwrap_or("");
        let mut list = body["list"].as_i64().filter(|l| *l != 0).unwrap_or(INBOX);
        let mut title = Vec::new();
        let mut spans = Vec::new();
        let (mut due_day, mut time, mut rrule, mut priority, mut section, mut labels) =
            (None::<i64>, None::<String>, None::<String>, None::<i64>, None::<String>, Vec::<String>::new());
        let words = words_of(text);
        let mut k = 0;
        while k < words.len() {
            let (w, start, end) = &words[k];
            let lower = w.to_lowercase();
            let mut span = |kind: &str, s: usize, e: usize| spans.push(json!({"start": s, "end": e, "kind": kind}));
            if let Some(d) = day_word(&lower) {
                due_day = Some(d);
                span("date", *start, *end);
            } else if let Some(t) = time_word(&lower) {
                time = Some(t);
                span("date", *start, *end);
            } else if lower == "every"
                && k + 1 < words.len()
                && matches!(words[k + 1].0.to_lowercase().as_str(), "day" | "week")
            {
                let freq = if words[k + 1].0.eq_ignore_ascii_case("day") { "DAILY" } else { "WEEKLY" };
                rrule = Some(format!("FREQ={freq}"));
                due_day.get_or_insert(today());
                span("repeat", *start, words[k + 1].2);
                k += 1;
            } else if let Some(p) = priority_word(&lower) {
                priority = Some(p);
                span("priority", *start, *end);
            } else if let Some(name) = w.strip_prefix('#').filter(|n| !n.is_empty()) {
                if let Some(l) = self.lists.iter().find(|l| l.name.eq_ignore_ascii_case(name)) {
                    list = l.id;
                    span("list", *start, *end);
                } else {
                    title.push(w.clone());
                }
            } else if let Some(name) = w.strip_prefix('/').filter(|n| !n.is_empty()) {
                section = Some(name.to_string());
                span("section", *start, *end);
            } else if let Some(name) = w.strip_prefix('@').filter(|n| !n.is_empty()) {
                labels.push(name.to_string());
                span("label", *start, *end);
            } else {
                title.push(w.clone());
            }
            k += 1;
        }
        // The section named against the list it lands in.
        let section = section.and_then(|s| {
            self.lists
                .iter()
                .find(|l| l.id == list)
                .and_then(|l| l.sections.iter().find(|x| x.eq_ignore_ascii_case(&s)).cloned())
        });
        let due = match (due_day, time) {
            (Some(d), Some(t)) => Some(format!("{}T{t}:00Z", key_of_day(d))),
            (None, Some(t)) => Some(format!("{}T{t}:00Z", key_of_day(today()))),
            (Some(d), None) => Some(key_of_day(d)),
            (None, None) => None,
        };
        let mut out = json!({"title": title.join(" "), "list": list, "spans": spans});
        if let Some(d) = due {
            out["due"] = d.into();
        }
        if let Some(r) = rrule {
            out["rrule"] = r.into();
        }
        if let Some(p) = priority {
            out["priority"] = p.into();
        }
        if let Some(s) = section {
            out["section"] = s.into();
        }
        if !labels.is_empty() {
            out["labels"] = json!(labels);
        }
        out
    }
}

/// The words of a line with their UTF-16 ranges (start, end exclusive).
fn words_of(text: &str) -> Vec<(String, usize, usize)> {
    let mut out = Vec::new();
    let mut at = 0;
    let mut cur: Option<(String, usize)> = None;
    for c in text.chars() {
        if c.is_whitespace() {
            if let Some((w, s)) = cur.take() {
                out.push((w, s, at));
            }
        } else {
            cur.get_or_insert_with(|| (String::new(), at)).0.push(c);
        }
        at += c.len_utf16();
    }
    if let Some((w, s)) = cur {
        out.push((w, s, at));
    }
    out
}

/// today, tomorrow, or the next weekday named.
fn day_word(w: &str) -> Option<i64> {
    let names = ["thursday", "friday", "saturday", "sunday", "monday", "tuesday", "wednesday"];
    match w {
        "today" => Some(today()),
        "tomorrow" => Some(today() + 1),
        _ => {
            // 1970-01-01 was a Thursday: day n's weekday is names[n % 7].
            let want = names.iter().position(|n| *n == w || (w.len() == 3 && n.starts_with(w)))? as i64;
            let now = today();
            let ahead = (want - now.rem_euclid(7)).rem_euclid(7);
            Some(now + if ahead == 0 { 7 } else { ahead })
        }
    }
}

/// 9am, 9:30pm, 17:30 as `HH:MM`.
fn time_word(w: &str) -> Option<String> {
    let (body, pm) = if let Some(b) = w.strip_suffix("am") {
        (b, Some(false))
    } else if let Some(b) = w.strip_suffix("pm") {
        (b, Some(true))
    } else {
        (w, None)
    };
    let (h, m) = match body.split_once(':') {
        Some((h, m)) => (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?),
        None if pm.is_some() => (body.parse::<u32>().ok()?, 0),
        None => return None,
    };
    let h = match pm {
        Some(true) if h < 12 => h + 12,
        Some(false) if h == 12 => 0,
        _ => h,
    };
    (h < 24 && m < 60).then(|| format!("{h:02}:{m:02}"))
}

/// p1 to p4 as RFC 5545's priorities.
fn priority_word(w: &str) -> Option<i64> {
    match w {
        "p1" => Some(1),
        "p2" => Some(5),
        "p3" => Some(9),
        "p4" => Some(0),
        _ => None,
    }
}

/// An edit applied to a task as Hearth applies it ("" removes a due, a
/// repeat or a section).
fn apply(t: &mut Value, edit: &Value) {
    let Some(e) = edit.as_object() else { return };
    for (k, v) in e {
        match k.as_str() {
            "zone" => {}
            "due" | "rrule" | "section" | "start" | "parent" if v.as_str() == Some("") => {
                t.as_object_mut().map(|o| o.remove(k));
            }
            "alarms" => {
                t["alarms"] = v.clone();
            }
            _ => t[k] = v.clone(),
        }
    }
}
