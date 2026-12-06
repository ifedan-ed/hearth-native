//! The Copilot as the apps use it, for their UI tests and screenshots:
//! three chats from the start (recorded from Hearth, the model named
//! `standard`), the list and a chat's windows of turns, delete, stop, the
//! person's settings (Show steps) and models, attachments, a page made,
//! and a scripted answer streamed as Hearth streams one (server-sent
//! events, one JSON TurnEvent each): its thinking, steps (one of them
//! failing, which the apps never show), a source, a page when the question
//! asks for one, Markdown words with a citation, then done. The answer is
//! kept in the chat as Hearth keeps it, so the apps' settled turn is read
//! back. `POST /standin/copilot` `{"delay_ms": N}` sets the pause between
//! events (25 ms at first) for a test that stops an answer midway.

use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// The fixtures, as recorded (the core's tests read the same files).
const FIXTURES: [&str; 3] = [
    include_str!("../../copilot/tests/fixtures/chat-files.json"),
    include_str!("../../copilot/tests/fixtures/chat-web.json"),
    include_str!("../../copilot/tests/fixtures/chat-page.json"),
];
/// The page a fixture chat and a scripted answer made.
pub(crate) const PAGE: &str = include_str!("../../copilot/tests/fixtures/page.html");
/// The long answer: a heading, paragraphs, numbered and nested lists
/// with bold, italic, code, struck words and a link to a folder, a quote,
/// a code block, a rule and a citation ("[1]", numbered as the chat's
/// next source). HearthKit's tests read the same file.
const LONG_ANSWER: &str = include_str!("../../copilot/tests/fixtures/long-answer.md");
const PAGE_KEY: &str = "pgFixturePageKey000001";

/// The Copilot's state.
pub(crate) struct Copilot {
    /// Chats by id, whole (Hearth's Chat: items, turns, sources...).
    chats: BTreeMap<i64, Value>,
    next: i64,
    steps: String,
    /// The pause between streamed events, milliseconds.
    pub(crate) delay_ms: u64,
    /// Each chat's answer being written: set to stop it.
    stops: HashMap<i64, Arc<AtomicBool>>,
}

impl Default for Copilot {
    fn default() -> Self {
        Copilot::seeded()
    }
}

/// A turn to stream: the events, and what to keep once streamed.
pub(crate) struct Script {
    /// The chat.
    pub(crate) chat: i64,
    /// The events, each a whole `data:` block.
    pub(crate) events: Vec<String>,
    /// Set by a stop.
    pub(crate) stop: Arc<AtomicBool>,
    /// The question's message id and the run's.
    message: i64,
    run: i64,
    /// The items the answer adds, as Hearth stores them.
    items: Vec<Value>,
    /// The answer replaces the turn's earlier one (an answer again).
    again: bool,
}

fn now() -> String {
    "2026-12-04T09:00:00Z".to_string()
}

impl Copilot {
    pub(crate) fn seeded() -> Self {
        let mut chats = BTreeMap::new();
        for f in FIXTURES {
            let c: Value = serde_json::from_str(f).expect("fixture chat");
            chats.insert(c["id"].as_i64().unwrap_or(0), c);
        }
        Copilot { chats, next: 10_000, steps: "collapsed".into(), delay_ms: 25, stops: HashMap::new() }
    }

    fn id(&mut self) -> i64 {
        self.next += 1;
        self.next
    }

    /// The JSON routes; None for what is not the Copilot's. Streams are
    /// [`Copilot::script`]'s.
    pub(crate) fn route(
        &mut self,
        m: &str,
        path: &str,
        query: &HashMap<String, String>,
        body: &Value,
    ) -> Option<(u16, Value)> {
        let rest = path.strip_prefix("/api/v1/")?;
        let parts: Vec<&str> = rest.split('/').collect();
        Some(match (m, parts.as_slice()) {
            ("GET", ["copilot", "chats"]) => (200, self.list()),
            ("GET", ["copilot", "chats", id]) => match self.chats.get(&id.parse().unwrap_or(0)) {
                Some(c) => (200, window(c, query)),
                None => not_found(),
            },
            ("DELETE", ["copilot", "chats", id]) => {
                self.chats.remove(&id.parse().unwrap_or(0));
                (204, Value::Null)
            }
            ("POST", ["copilot", "chats", id, "stop"]) => {
                if let Some(s) = self.stops.get(&id.parse().unwrap_or(0)) {
                    s.store(true, Ordering::SeqCst);
                }
                (204, Value::Null)
            }
            ("GET", ["me", "copilot"]) => (200, self.settings()),
            ("PUT", ["me", "copilot"]) => {
                if let Some(s) = body["steps"].as_str() {
                    self.steps = s.to_string();
                }
                (200, self.settings())
            }
            ("GET", ["copilot", "models"]) => (
                200,
                json!({"models": ["standard", "small"], "info": [{"name": "standard", "vision": true, "context": 1000000}, {"name": "small", "vision": false}]}),
            ),
            ("POST", ["copilot", "attachments"]) => {
                let file = body["file"].as_i64().unwrap_or(0);
                let id = self.id();
                (
                    201,
                    json!({"id": id, "file": file, "name": format!("file {file}"), "mime": "text/plain", "size": 1024, "kind": "document"}),
                )
            }
            ("DELETE", ["copilot", "attachments", _]) => (204, Value::Null),
            _ => return None,
        })
    }

    fn settings(&self) -> Value {
        json!({
            "available": true, "model": "instance", "defaultModel": "standard", "models": [], "makePictures": false,
            "imageModel": "instance", "defaultImageModel": "", "imageModels": [], "webSearch": true,
            "webSearchPossible": true, "voiceModel": "", "voice": "", "steps": self.steps, "instructions": "",
            "memory": "", "memoryOn": false, "draftReplies": false, "mail": true, "files": true, "calendar": true,
            "notes": true
        })
    }

    /// The list: newest first, archived ones left out.
    fn list(&self) -> Value {
        let mut chats: Vec<Value> = self.chats.values().map(info).collect();
        chats.sort_by(|a, b| b["updatedAt"].as_str().cmp(&a["updatedAt"].as_str()));
        json!({ "chats": chats })
    }

    /// A turn to stream for `POST /api/v1/copilot/send`,
    /// `.../chats/{id}/regenerate` or `.../runs/{run}/continue`; None for
    /// any other path, or an error answer.
    pub(crate) fn script(&mut self, path: &str, body: &Value) -> Option<Result<Script, (u16, Value)>> {
        let rest = path.strip_prefix("/api/v1/copilot/")?;
        let parts: Vec<&str> = rest.split('/').collect();
        match parts.as_slice() {
            ["send"] => Some(Ok(self.ask(body))),
            ["chats", id, "regenerate"] => {
                let chat = id.parse().unwrap_or(0);
                let message = body["message"].as_i64().unwrap_or(0);
                let q = self.chats.get(&chat).and_then(|c| {
                    c["items"].as_array()?.iter().find(|i| i["kind"] == "user" && id_is(&i["id"], message)).cloned()
                });
                Some(match q {
                    Some(q) => Ok(self.answer(chat, message, q["text"].as_str().unwrap_or(""), true, None)),
                    None => Err(not_found()),
                })
            }
            ["chats", id, "runs", _, "continue"] => {
                let chat: i64 = id.parse().unwrap_or(0);
                let message =
                    self.chats.get(&chat).and_then(|c| c["turns"].as_array()?.last()?["message"].as_i64()).unwrap_or(0);
                Some(if message == 0 { Err(not_found()) } else { Ok(self.answer(chat, message, "go on", true, None)) })
            }
            _ => None,
        }
    }

    /// A new question: a new chat when `chat` is 0.
    fn ask(&mut self, body: &Value) -> Script {
        let text = body["text"].as_str().unwrap_or("").to_string();
        let mut chat = body["chat"].as_i64().unwrap_or(0);
        let mut first = None;
        if chat == 0 || !self.chats.contains_key(&chat) {
            chat = self.id();
            let title: String = text.chars().take(60).collect();
            let c = json!({"id": chat, "title": title, "pinned": false, "archived": false, "createdAt": now(), "updatedAt": now(),
                "items": [], "turns": [], "sources": [], "more": false, "busy": false});
            first = Some(format!("data: {}\n\n", json!({"type": "chat", "chat": info(&c)})));
            self.chats.insert(chat, c);
        }
        let message = self.id();
        let c = self.chats.get_mut(&chat).expect("the chat");
        push(c, "items", json!({"kind": "user", "id": message.to_string(), "text": text}));
        self.answer(chat, message, &text, false, first)
    }

    /// The scripted answer to `text`.
    fn answer(&mut self, chat: i64, message: i64, text: &str, again: bool, first: Option<String>) -> Script {
        let run = self.id();
        let stop = Arc::new(AtomicBool::new(false));
        self.stops.insert(chat, stop.clone());
        let n = self.chats.get(&chat).and_then(|c| c["sources"].as_array().map(|s| s.len())).unwrap_or(0) as i64 + 1;
        let run_info = |state: &str| json!({"id": run, "prompt": message, "model": "standard", "state": state, "steps": 3, "tokensIn": 900, "tokensOut": 120, "createdAt": now()});
        let mut events: Vec<Value> = Vec::new();
        let mut items = Vec::new();
        events.push(json!({"type": "run", "run": run_info("running")}));
        let thought = "The person asks about their files. Search them first.";
        for w in words(thought) {
            events.push(json!({"type": "reasoning", "text": w}));
        }
        items.push(
            json!({"kind": "answer", "id": format!("{run}-r"), "reasoning": thought, "model": "standard", "run": run}),
        );
        let step = |events: &mut Vec<Value>,
                    items: &mut Vec<Value>,
                    id: &str,
                    tool: &str,
                    label: &str,
                    did: &str,
                    end: Value| {
            let running = json!({"id": id, "tool": tool, "label": label, "state": "running", "did": did});
            events.push(json!({"type": "step", "step": running}));
            let mut done = running.clone();
            if let (Some(d), Some(e)) = (done.as_object_mut(), end.as_object()) {
                d.extend(e.clone());
            }
            events.push(json!({"type": "step", "step": done}));
            items.push(json!({"kind": "step", "id": id, "run": run, "step": done}));
        };
        step(
            &mut events,
            &mut items,
            &format!("{run}-s1"),
            "search_files",
            "Searching files for welcome",
            "searched files",
            json!({"state": "done", "note": "1 found"}),
        );
        let source = json!({"n": n, "kind": "file", "title": "Welcome.txt", "link": "/files/all/Welcome.txt", "detail": "1 KB", "show": "/files/id/8"});
        events.insert(events.len() - 1, json!({"type": "source", "source": source}));
        // A step that fails: the apps never show it.
        step(
            &mut events,
            &mut items,
            &format!("{run}-s2"),
            "web_search",
            "Searching the web for welcome",
            "searched the web",
            json!({"state": "failed", "note": "no answer"}),
        );
        step(
            &mut events,
            &mut items,
            &format!("{run}-s3"),
            "read_file",
            "Reading Welcome.txt",
            "read a file",
            json!({"state": "done", "dids": "read # files"}),
        );
        if text.to_lowercase().contains("page") {
            step(
                &mut events,
                &mut items,
                &format!("{run}-s4"),
                "make_page",
                "Making Click Counter",
                "made a page",
                json!({"state": "done", "note": "made", "view": {"id": 1, "key": PAGE_KEY, "title": "Click Counter", "size": PAGE.len(), "file": 8, "path": "/Copilot/Click Counter.html"}}),
            );
        }
        // A question asking for a long answer gets every kind of block
        // (the apps' selection and link tests); any other the short one.
        let answer = if text.to_lowercase().contains("long") {
            LONG_ANSWER.replace("[1]", &format!("[{n}]"))
        } else {
            format!(
                "Here is what **Welcome.txt** says [{n}]:\n\n- Your files live in **Files**\n- Notes are kept in *Notes*\n\n| Place | Items |\n| --- | --- |\n| Files | 12 |\n| Notes | 4 |\n\nAsk again any time."
            )
        };
        for w in words(&answer) {
            events.push(json!({"type": "text", "text": w}));
        }
        items
            .push(json!({"kind": "answer", "id": format!("{run}-a"), "text": answer, "model": "standard", "run": run}));
        events.push(json!({"type": "done", "run": run_info("done"), "firstMs": 300}));
        if let Some(c) = self.chats.get_mut(&chat) {
            push(c, "sources", source);
        }
        let mut out: Vec<String> = Vec::new();
        out.extend(first);
        out.extend(events.into_iter().map(|e| format!("data: {e}\n\n")));
        Script { chat, events: out, stop, message, run, items, again }
    }

    /// Keeps a streamed answer (all of it, or as far as it went before a
    /// stop) in its chat, as Hearth keeps it.
    pub(crate) fn kept(&mut self, s: &Script, sent: usize) {
        self.stops.remove(&s.chat);
        let stopped = sent < s.events.len();
        let Some(c) = self.chats.get_mut(&s.chat) else { return };
        let mut items: Vec<Value> = c["items"].as_array().cloned().unwrap_or_default();
        if s.again {
            // The question's earlier answer goes (its items follow it up to
            // the next question).
            if let Some(q) = items.iter().position(|i| i["kind"] == "user" && id_is(&i["id"], s.message)) {
                let end =
                    items[q + 1..].iter().position(|i| i["kind"] == "user").map(|e| q + 1 + e).unwrap_or(items.len());
                items.drain(q + 1..end);
            }
        }
        let at = items
            .iter()
            .position(|i| i["kind"] == "user" && id_is(&i["id"], s.message))
            .map(|q| q + 1 + items[q + 1..].iter().position(|i| i["kind"] == "user").unwrap_or(items.len() - q - 1));
        let add: Vec<Value> = if stopped { s.items.iter().take(1).cloned().collect() } else { s.items.clone() };
        let at = at.unwrap_or(items.len());
        items.splice(at..at, add);
        c["items"] = Value::Array(items);
        let state = if stopped { "stopped" } else { "done" };
        let run = json!({"id": s.run, "prompt": s.message, "model": "standard", "state": state, "steps": 3, "tokensIn": 900, "tokensOut": 120, "createdAt": now()});
        let mut turns: Vec<Value> = c["turns"].as_array().cloned().unwrap_or_default();
        match turns.iter_mut().find(|t| t["message"] == s.message) {
            Some(t) => {
                t["run"] = json!(s.run);
                push(t, "runs", run);
            }
            None => turns.push(
                json!({"message": s.message, "versions": [s.message], "run": s.run, "runs": [run], "attachments": []}),
            ),
        }
        c["turns"] = Value::Array(turns);
        c["updatedAt"] = json!("2026-12-04T09:05:00Z");
    }
}

fn push(v: &mut Value, key: &str, item: Value) {
    if let Some(a) = v[key].as_array_mut() {
        a.push(item);
    } else {
        v[key] = json!([item]);
    }
}

/// A chat's list fields.
fn info(c: &Value) -> Value {
    json!({"id": c["id"], "title": c["title"], "pinned": c["pinned"], "archived": c["archived"],
        "createdAt": c["createdAt"], "updatedAt": c["updatedAt"]})
}

/// A window of a chat: its newest `turns` turns (all for 0), or those
/// before the question `before`.
fn window(c: &Value, q: &HashMap<String, String>) -> Value {
    let items = c["items"].as_array().cloned().unwrap_or_default();
    let metas = c["turns"].as_array().cloned().unwrap_or_default();
    // The turns: each question's index in items.
    let starts: Vec<usize> = items.iter().enumerate().filter(|(_, i)| i["kind"] == "user").map(|(n, _)| n).collect();
    let mut end = starts.len();
    if let Some(b) = q.get("before").and_then(|b| b.parse::<i64>().ok()) {
        end = starts.iter().position(|s| id_is(&items[*s]["id"], b)).unwrap_or(starts.len());
    }
    let want: usize = q.get("turns").and_then(|t| t.parse().ok()).unwrap_or(0);
    let begin = if want == 0 { 0 } else { end.saturating_sub(want) };
    let from = starts.get(begin).copied().unwrap_or(items.len());
    let to = starts.get(end).copied().unwrap_or(items.len());
    let mut out = c.clone();
    out["items"] = Value::Array(items[from..to].to_vec());
    out["turns"] = Value::Array(metas.get(begin..end.min(metas.len())).map(<[Value]>::to_vec).unwrap_or_default());
    out["more"] = json!(begin > 0);
    out["busy"] = json!(false);
    out
}

/// Text in the pieces a model streams: words with their spaces.
fn words(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        if (ch == ' ' || ch == '\n') && !cur.trim().is_empty() {
            out.push(std::mem::take(&mut cur));
        }
        cur.push(ch);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn not_found() -> (u16, Value) {
    (404, json!({"status": 404, "code": "not_found", "message": "Not found"}))
}

/// Whether an item's id (Hearth sends ids as strings) is `n`.
fn id_is(id: &Value, n: i64) -> bool {
    id.as_str().and_then(|x| x.parse::<i64>().ok()) == Some(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_is_answered_and_kept_and_the_window_reads_it() {
        let mut c = Copilot::seeded();
        let s = c.script("/api/v1/copilot/send", &json!({"chat": 0, "text": "Make a page"})).unwrap().unwrap();
        assert!(s.events[0].contains("\"type\":\"chat\""));
        assert!(s.events.iter().any(|e| e.contains("make_page")));
        assert!(s.events.iter().any(|e| e.contains("\"failed\"")));
        assert!(s.events.last().unwrap().contains("\"done\""));
        c.kept(&s, s.events.len());
        let w = window(&c.chats[&s.chat], &HashMap::from([("turns".to_string(), "10".to_string())]));
        assert_eq!(w["turns"].as_array().unwrap().len(), 1);
        assert_eq!(w["items"][0]["kind"], "user");
        assert_eq!(w["sources"][0]["title"], "Welcome.txt");
        // Answered again: the turn keeps one answer.
        let again = c
            .script(&format!("/api/v1/copilot/chats/{}/regenerate", s.chat), &json!({"message": s.message}))
            .unwrap()
            .unwrap();
        c.kept(&again, again.events.len());
        let items = c.chats[&s.chat]["items"].as_array().unwrap();
        assert_eq!(items.iter().filter(|i| i["kind"] == "answer" && i["text"].is_string()).count(), 1);
        assert_eq!(c.chats[&s.chat]["turns"][0]["runs"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn a_long_question_gets_the_long_answer_cited_as_the_next_source() {
        let mut c = Copilot::seeded();
        let s = c.script("/api/v1/copilot/send", &json!({"chat": 0, "text": "Write a long note"})).unwrap().unwrap();
        let answer = s.items.iter().find_map(|i| i["text"].as_str()).unwrap();
        assert!(answer.starts_with("## Harbour Lights"));
        assert!(answer.contains("[Documents folder](/files/all/Documents)"));
        assert!(answer.trim_end().ends_with("Ask again any time [1]."));
    }
}
