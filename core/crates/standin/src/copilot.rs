//! The Copilot as the apps use it, for their UI tests and screenshots:
//! three chats from the start (recorded from Hearth, the model named
//! `standard`), kept as Hearth keeps a chat: a tree of questions and the
//! runs answering them, one branch shown (its leaf run), so a question's
//! versions (an edit), a question's answers (answer again), a branch from
//! an earlier answer and the arrows between them all read back as they
//! do from Hearth.
//!
//! Besides the chats: the list (search, archive, a folder's), a chat
//! renamed, pinned, moved, archived, shared and read by its link; folders
//! and projects; the person's settings, models and voices; attachments
//! from Files and uploaded, with a picture's preview; an answer saved;
//! speech; pictures, pages, presentations (slides), reports and
//! infographics made, saved and downloaded; a proposal confirmed or
//! declined.
//!
//! A turn is a scripted answer streamed as Hearth streams one (server-sent
//! events, one JSON TurnEvent each): its thinking, steps (one of them
//! failing, which the apps never show), a source, a result when the
//! question asks for one ("page", "chart", "presentation", "report",
//! "infographic"), a proposal when it asks to mail, Markdown words with a
//! citation, then done. `POST /standin/copilot` `{"delay_ms": N}` sets the
//! pause between events (25 ms at first) for a test that stops an answer
//! midway; `{"unavailable": N}` has the next N reads of a chat answer 503
//! (Hearth restarting), for the apps' read of a chat again;
//! `{"long_chat": N}` adds "Long chat", N questions each answered with the
//! long answer, newest first in the list: several windows of turns, for
//! the apps' scrolling through a chat loaded with More again and again.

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
/// The id of the long chat `{"long_chat": N}` adds.
const LONG_CHAT: i64 = 990;
/// Where the SVG a confirmed create_file proposal writes goes.
const SKETCH_PATH: &str = "/Documents/Sketch.svg";
/// A figure in its light version (the dark one swaps the colours).
const FIGURE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 320 200" width="320" height="200"><rect width="320" height="200" fill="#ffffff"/><rect x="40" y="90" width="50" height="90" fill="#3b82f6"/><rect x="130" y="50" width="50" height="130" fill="#3b82f6"/><rect x="220" y="120" width="50" height="60" fill="#3b82f6"/><text x="160" y="30" font-size="18" text-anchor="middle" fill="#111111">Visits</text></svg>"##;
/// A slide of the stand-in's presentation (its number put in for N).
const SLIDE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720" width="1280" height="720"><rect width="1280" height="720" fill="#1e293b"/><text x="640" y="380" font-size="72" text-anchor="middle" fill="#f8fafc">Slide N</text></svg>"##;

/// Half a second of silence as a WAV file: speech's answer.
fn wav() -> Vec<u8> {
    let samples = 8000u32;
    let mut v = Vec::new();
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + samples * 2).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&16000u32.to_le_bytes());
    v.extend_from_slice(&32000u32.to_le_bytes());
    v.extend_from_slice(&2u16.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&(samples * 2).to_le_bytes());
    v.resize(v.len() + samples as usize * 2, 0);
    v
}

/// A question: its words, the run it follows (0: the chat's first) and
/// its attachments.
#[derive(Clone)]
struct Question {
    id: i64,
    text: String,
    after: i64,
    attachments: Vec<Value>,
}

/// A run answering a question: its state and items.
#[derive(Clone)]
struct RunRec {
    id: i64,
    prompt: i64,
    state: String,
    items: Vec<Value>,
}

/// A chat as Hearth keeps it.
struct Chat {
    /// Its list fields (id, title, pinned, archived, folder, share, times).
    info: Value,
    questions: Vec<Question>,
    runs: Vec<RunRec>,
    /// The run at the end of the branch shown (0: none yet).
    leaf: i64,
    sources: Vec<Value>,
}

impl Chat {
    fn question(&self, id: i64) -> Option<&Question> {
        self.questions.iter().find(|q| q.id == id)
    }

    fn run(&self, id: i64) -> Option<&RunRec> {
        self.runs.iter().find(|r| r.id == id)
    }

    /// The newest run under `run` (itself when nothing follows it): the
    /// end a branch through it shows.
    fn end_from(&self, run: i64) -> i64 {
        let mut at = run;
        loop {
            let next = self
                .questions
                .iter()
                .filter(|q| q.after == at)
                .flat_map(|q| self.runs.iter().filter(move |r| r.prompt == q.id))
                .map(|r| r.id)
                .max();
            match next {
                Some(n) => at = n,
                None => return at,
            }
        }
    }

    /// The branch shown: each question with its run, oldest first.
    fn path(&self) -> Vec<(Question, RunRec)> {
        let mut out = Vec::new();
        let mut at = self.leaf;
        while let Some(r) = self.run(at) {
            let Some(q) = self.question(r.prompt) else { break };
            out.push((q.clone(), r.clone()));
            at = q.after;
        }
        out.reverse();
        out
    }

    /// A turn's choices as Hearth sends them.
    fn meta(&self, q: &Question, r: &RunRec) -> Value {
        let versions: Vec<i64> = self.questions.iter().filter(|x| x.after == q.after).map(|x| x.id).collect();
        let runs: Vec<Value> =
            self.runs.iter().filter(|x| x.prompt == q.id).map(|x| run_info(x.id, q.id, &x.state)).collect();
        json!({"message": q.id, "versions": versions, "run": r.id, "runs": runs, "attachments": q.attachments})
    }
}

fn run_info(id: i64, prompt: i64, state: &str) -> Value {
    json!({"id": id, "prompt": prompt, "model": "standard", "state": state, "steps": 3, "tokensIn": 900,
        "tokensOut": 120, "firstMs": 300, "createdAt": now()})
}

/// The Copilot's state.
pub(crate) struct Copilot {
    chats: BTreeMap<i64, Chat>,
    folders: Vec<Value>,
    next: i64,
    settings: Value,
    /// The pause between streamed events, milliseconds.
    pub(crate) delay_ms: u64,
    /// Reads of a chat still to answer 503.
    pub(crate) unavailable: u64,
    /// Each chat's answer being written: set to stop it.
    stops: HashMap<i64, Arc<AtomicBool>>,
    /// Attachments made, by id.
    attachments: HashMap<i64, Value>,
    /// Things made: key to (title, saved file id).
    made: HashMap<String, (String, i64)>,
    /// Files a confirmed proposal wrote (path, bytes), for the server to
    /// put in its tree (main.rs) as Hearth's files.Service would.
    pub(crate) written: Vec<(String, Vec<u8>)>,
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
    /// The run answering, and what it keeps once streamed.
    run: i64,
    items: Vec<Value>,
    /// The run goes on (continue, a decision): its items are added to
    /// those it has.
    goes_on: bool,
}

fn now() -> String {
    "2026-12-04T09:00:00Z".to_string()
}

impl Copilot {
    pub(crate) fn seeded() -> Self {
        let mut chats = BTreeMap::new();
        for f in FIXTURES {
            let c: Value = serde_json::from_str(f).expect("fixture chat");
            chats.insert(c["id"].as_i64().unwrap_or(0), seed(&c));
        }
        Copilot {
            chats,
            folders: Vec::new(),
            next: 10_000,
            settings: json!({
                "available": true, "model": "instance", "defaultModel": "standard", "models": ["standard", "small"],
                "makePictures": false, "imageModel": "instance", "defaultImageModel": "", "imageModels": [],
                "webSearch": true, "webSearchPossible": true, "voiceModel": "reader", "voice": "",
                "steps": "collapsed", "instructions": "", "memory": "", "memoryOn": false, "draftReplies": false,
                "mail": true, "files": true, "calendar": true, "notes": true
            }),
            delay_ms: 25,
            unavailable: 0,
            stops: HashMap::new(),
            attachments: HashMap::new(),
            made: HashMap::new(),
            written: Vec::new(),
        }
    }

    /// Adds "Long chat" (`LONG_CHAT`): `turns` questions, each answered
    /// with the long answer, updated last so it leads the list.
    pub(crate) fn add_long_chat(&mut self, turns: usize) {
        let mut items = Vec::new();
        let mut metas = Vec::new();
        for i in 0..turns as i64 {
            let run = self.id();
            let question = self.id();
            items.push(json!({"kind": "user", "id": question.to_string(), "text": format!("Long note {}", i + 1)}));
            items.push(json!({"kind": "answer", "id": self.id().to_string(), "text": LONG_ANSWER, "model": "standard", "run": run}));
            metas.push(json!({"run": run}));
        }
        let c = json!({"id": LONG_CHAT, "title": "Long chat", "pinned": false, "archived": false,
            "createdAt": now(), "updatedAt": "2026-12-05T09:00:00Z", "items": items, "turns": metas, "sources": []});
        self.chats.insert(LONG_CHAT, seed(&c));
    }

    fn id(&mut self) -> i64 {
        self.next += 1;
        self.next
    }

    /// The JSON routes; None for what is not the Copilot's. Streams are
    /// [`Copilot::script`]'s, bytes [`Copilot::bytes`]'.
    pub(crate) fn route(
        &mut self,
        m: &str,
        path: &str,
        query: &HashMap<String, String>,
        body: &Value,
    ) -> Option<(u16, Value)> {
        let rest = path.strip_prefix("/api/v1/")?;
        let parts: Vec<&str> = rest.split('/').collect();
        let num = |s: &str| s.parse::<i64>().unwrap_or(0);
        Some(match (m, parts.as_slice()) {
            ("GET", ["copilot", "chats"]) => (200, self.list(query)),
            ("GET", ["copilot", "chats", _]) if self.unavailable > 0 => {
                self.unavailable -= 1;
                (503, json!({"status": 503, "code": "unavailable", "message": "Hearth is restarting"}))
            }
            ("GET", ["copilot", "chats", id]) => match self.chats.get(&num(id)) {
                Some(c) => (200, window(c, query)),
                None => not_found(),
            },
            ("PATCH", ["copilot", "chats", id]) => match self.chats.get_mut(&num(id)) {
                Some(c) => {
                    for k in ["title", "pinned", "archived", "folder"] {
                        if !body[k].is_null() {
                            c.info[k] = body[k].clone();
                        }
                    }
                    c.info["updatedAt"] = json!("2026-12-04T09:06:00Z");
                    (200, c.info.clone())
                }
                None => not_found(),
            },
            ("PUT", ["copilot", "chats", id, "share"]) => match self.chats.get_mut(&num(id)) {
                Some(c) => {
                    c.info["share"] = if body["on"] == true { json!(format!("share{}", num(id))) } else { json!("") };
                    (200, c.info.clone())
                }
                None => not_found(),
            },
            ("GET", ["copilot", "shared", token]) => {
                match self.chats.values().find(|c| !token.is_empty() && c.info["share"].as_str() == Some(*token)) {
                    Some(c) => {
                        let mut w = window(c, query);
                        w["owner"] = json!("Demo");
                        (200, w)
                    }
                    None => not_found(),
                }
            }
            ("POST", ["copilot", "chats", id, "branch"]) => {
                let Some(c) = self.chats.get_mut(&num(id)) else { return Some(not_found()) };
                let to = match body["message"].as_i64().filter(|m| *m > 0) {
                    Some(m) => c.runs.iter().filter(|r| r.prompt == m).map(|r| r.id).max(),
                    None => body["run"].as_i64().filter(|r| c.run(*r).is_some()),
                };
                match to {
                    Some(r) => {
                        c.leaf = c.end_from(r);
                        (200, window(c, query))
                    }
                    None => not_found(),
                }
            }
            ("DELETE", ["copilot", "chats", id]) => {
                self.chats.remove(&num(id));
                (204, Value::Null)
            }
            ("POST", ["copilot", "chats", id, "stop"]) => {
                if let Some(s) = self.stops.get(&num(id)) {
                    s.store(true, Ordering::SeqCst);
                }
                (204, Value::Null)
            }
            ("POST", ["copilot", "chats", id, "runs", run, "save"]) => {
                if self.chats.get(&num(id)).and_then(|c| c.run(num(run))).is_none() {
                    return Some(not_found());
                }
                let ext = body["format"].as_str().unwrap_or("md").to_string();
                let file = self.id();
                (201, json!({"id": file, "name": format!("Answer.{ext}"), "path": format!("/Answer.{ext}")}))
            }
            ("GET", ["copilot", "folders"]) => (200, json!({ "folders": self.folders })),
            ("POST", ["copilot", "folders"]) => {
                let id = self.id();
                let f = json!({"id": id, "name": body["name"], "position": self.folders.len(), "updatedAt": now()});
                self.folders.push(f.clone());
                (201, f)
            }
            ("PATCH", ["copilot", "folders", id]) => match self.folders.iter_mut().find(|f| f["id"] == num(id)) {
                Some(f) => {
                    if let Some(n) = body["name"].as_str() {
                        f["name"] = json!(n);
                    }
                    (200, f.clone())
                }
                None => not_found(),
            },
            ("DELETE", ["copilot", "folders", id]) => {
                self.folders.retain(|f| f["id"] != num(id));
                for c in self.chats.values_mut().filter(|c| c.info["folder"] == num(id)) {
                    c.info["folder"] = json!(0);
                }
                (204, Value::Null)
            }
            ("PUT", ["copilot", "folders", id, "project"]) => {
                match self.folders.iter_mut().find(|f| f["id"] == num(id)) {
                    Some(f) => {
                        f["instructions"] = body["instructions"].clone();
                        let files: Vec<Value> = body["files"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(Value::as_i64)
                            .map(|i| json!({"id": i, "name": format!("file {i}"), "path": format!("/file {i}")}))
                            .collect();
                        f["files"] = json!(files);
                        (200, f.clone())
                    }
                    None => not_found(),
                }
            }
            ("GET", ["me", "copilot"]) => (200, self.settings.clone()),
            ("PUT", ["me", "copilot"]) => {
                if let Some(o) = body.as_object() {
                    for (k, v) in o {
                        self.settings[k] = v.clone();
                    }
                }
                (200, self.settings.clone())
            }
            ("GET", ["copilot", "models"]) => (
                200,
                json!({"models": ["standard", "small"], "info": [{"name": "standard", "vision": true, "context": 1000000}, {"name": "small", "vision": false}]}),
            ),
            ("GET", ["reader", "models"]) => (
                200,
                json!({"models": [{"name": "voices", "voices": [{"id": "ana", "label": "Ana"}, {"id": "ben", "label": "Ben"}]}]}),
            ),
            ("POST", ["copilot", "attachments"]) => {
                let file = body["file"].as_i64().unwrap_or(0);
                let id = self.id();
                let a = json!({"id": id, "file": file, "name": format!("file {file}"), "mime": "text/plain", "size": 1024, "kind": "document"});
                self.attachments.insert(id, a.clone());
                (201, a)
            }
            ("POST", ["copilot", "attachments", "upload"]) => {
                let name = query.get("name").cloned().unwrap_or_else(|| "pasted".into());
                let lower = name.to_lowercase();
                let picture = [".png", ".jpg", ".jpeg", ".heic", ".webp", ".gif"].iter().any(|e| lower.ends_with(e));
                let id = self.id();
                let a = json!({"id": id, "file": id, "name": name,
                    "mime": if picture { "image/png" } else { "application/octet-stream" },
                    "size": 2048, "kind": if picture { "picture" } else { "document" }});
                self.attachments.insert(id, a.clone());
                (201, a)
            }
            ("DELETE", ["copilot", "attachments", _]) => (204, Value::Null),
            ("GET", ["copilot", kind @ ("presentations" | "reports" | "infographics"), key]) => {
                match self.made.get(*key) {
                    Some((title, saved)) => (200, made_view(kind, key, title, *saved)),
                    None => not_found(),
                }
            }
            ("POST", ["copilot", "presentations", key, "theme"]) => match self.made.get(*key) {
                Some((title, _)) => {
                    let mut v = made_view("presentations", key, title, 0);
                    v["theme"] = body["theme"].clone();
                    (200, v)
                }
                None => not_found(),
            },
            ("POST", ["copilot", "presentations" | "reports" | "infographics", key, "save"]) => {
                let file = self.id();
                match self.made.get_mut(*key) {
                    Some(m) => {
                        m.1 = file;
                        (200, json!({"id": file, "path": format!("/{}", m.0)}))
                    }
                    None => not_found(),
                }
            }
            ("POST", ["copilot", "pictures" | "pages", _, "save"]) => {
                let file = self.id();
                (201, json!({"id": file, "name": "Saved", "path": "/Copilot/Saved"}))
            }
            _ => return None,
        })
    }

    /// The routes answering bytes: status, type and body.
    pub(crate) fn bytes(
        &self,
        m: &str,
        path: &str,
        query: &HashMap<String, String>,
    ) -> Option<(u16, &'static str, Vec<u8>)> {
        let rest = path.strip_prefix("/api/v1/copilot/")?;
        let parts: Vec<&str> = rest.split('/').collect();
        let svg = |s: String| Some((200, "image/svg+xml", s.into_bytes()));
        match (m, parts.as_slice()) {
            ("POST", ["speech"]) => Some((200, "audio/wav", wav())),
            ("GET", ["pictures", _]) => {
                let dark = query.get("theme").map(String::as_str) == Some("dark");
                svg(if dark {
                    FIGURE.replace("#ffffff", "#000000").replace("#111111", "#ffffff")
                } else {
                    FIGURE.to_string()
                })
            }
            ("GET", ["presentations", key, "slides", n]) if self.made.contains_key(*key) => {
                svg(SLIDE.replace("Slide N", &format!("Slide {n}")))
            }
            ("GET", ["infographics", key, "picture" | "file"]) if self.made.contains_key(*key) => {
                svg(FIGURE.to_string())
            }
            ("GET", ["presentations" | "reports", key, "file"]) if self.made.contains_key(*key) => {
                Some((200, "application/octet-stream", b"PK\x03\x04 stand-in".to_vec()))
            }
            ("GET", ["attachments", id, "preview"]) => {
                self.attachments.get(&id.parse().unwrap_or(0))?;
                Some((200, "image/png", crate::png::picture(128, 96, [60, 140, 90], [220, 200, 80])))
            }
            _ => None,
        }
    }

    /// The list: newest first; the archive's alone with `archived`; only
    /// a folder's chats with `folder`; the chats whose words hold `q`.
    fn list(&self, query: &HashMap<String, String>) -> Value {
        let archived = query.get("archived").map(String::as_str) == Some("true");
        let words = query.get("q").map(|q| q.to_lowercase()).unwrap_or_default();
        let mut chats: Vec<Value> = self
            .chats
            .values()
            .filter(|c| c.info["archived"].as_bool().unwrap_or(false) == archived)
            .filter(|c| match query.get("folder").map(String::as_str) {
                Some("none") => c.info["folder"].as_i64().unwrap_or(0) == 0,
                Some(f) if !f.is_empty() => c.info["folder"].as_i64() == f.parse().ok(),
                _ => true,
            })
            .filter_map(|c| found(c, &words))
            .collect();
        chats.sort_by(|a, b| b["updatedAt"].as_str().cmp(&a["updatedAt"].as_str()));
        json!({ "chats": chats })
    }

    /// A turn to stream for `POST /api/v1/copilot/send`,
    /// `.../chats/{id}/regenerate`, `.../runs/{run}/continue` or
    /// `.../actions/{action}`; None for any other path, or an error
    /// answer.
    pub(crate) fn script(&mut self, path: &str, body: &Value) -> Option<Result<Script, (u16, Value)>> {
        let rest = path.strip_prefix("/api/v1/copilot/")?;
        let parts: Vec<&str> = rest.split('/').collect();
        match parts.as_slice() {
            ["send"] => Some(Ok(self.ask(body))),
            ["chats", id, "regenerate"] => {
                let chat = id.parse().unwrap_or(0);
                let message = body["message"].as_i64().unwrap_or(0);
                let Some(q) = self.chats.get(&chat).and_then(|c| c.question(message).cloned()) else {
                    return Some(Err(not_found()));
                };
                let run = self.id();
                let c = self.chats.get_mut(&chat).expect("the chat");
                c.runs.push(RunRec { id: run, prompt: message, state: "running".into(), items: vec![] });
                c.leaf = run;
                Some(Ok(self.answer(chat, run, &q.text, None)))
            }
            ["chats", id, "runs", run, "continue"] => {
                let chat: i64 = id.parse().unwrap_or(0);
                let run: i64 = run.parse().unwrap_or(0);
                if self.chats.get(&chat).and_then(|c| c.run(run)).is_none() {
                    return Some(Err(not_found()));
                }
                let mut s = self.answer(chat, run, "go on", None);
                s.goes_on = true;
                Some(Ok(s))
            }
            ["chats", id, "actions", action] => {
                let chat: i64 = id.parse().unwrap_or(0);
                let action: i64 = action.parse().unwrap_or(0);
                Some(self.decided(chat, action, body["run"] == true))
            }
            _ => None,
        }
    }

    /// A new question: a new chat when `chat` is 0 (in `folder` if it
    /// names one); at the end of the branch shown (after the newest answer
    /// at or below the one `seen` names), after the answer `after` names,
    /// or as a new version of the question `edit` names.
    fn ask(&mut self, body: &Value) -> Script {
        let text = body["text"].as_str().unwrap_or("").to_string();
        let mut chat = body["chat"].as_i64().unwrap_or(0);
        let mut first = None;
        if chat == 0 || !self.chats.contains_key(&chat) {
            chat = self.id();
            let title: String = text.chars().take(60).collect();
            let info = json!({"id": chat, "title": title, "pinned": false, "archived": false,
                "folder": body["folder"].as_i64().unwrap_or(0), "share": "", "createdAt": now(), "updatedAt": now()});
            first = Some(format!("data: {}\n\n", json!({"type": "chat", "chat": info})));
            self.chats.insert(chat, Chat { info, questions: vec![], runs: vec![], leaf: 0, sources: vec![] });
        }
        let attachments: Vec<Value> = body["attachments"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|a| a.as_i64().and_then(|i| self.attachments.get(&i).cloned()))
            .collect();
        let (message, run) = (self.id(), self.id());
        let c = self.chats.get_mut(&chat).expect("the chat");
        let after = if let Some(e) = body["edit"].as_i64().filter(|e| *e > 0) {
            c.question(e).map(|q| q.after).unwrap_or(0)
        } else if let Some(a) = body["after"].as_i64().filter(|a| *a > 0) {
            a
        } else if let Some(s) = body["seen"].as_i64().filter(|s| *s > 0) {
            c.end_from(s)
        } else {
            c.leaf
        };
        c.questions.push(Question { id: message, text: text.clone(), after, attachments });
        c.runs.push(RunRec { id: run, prompt: message, state: "running".into(), items: vec![] });
        c.leaf = run;
        self.answer(chat, run, &text, first)
    }

    /// The scripted answer of run `run` to `text`.
    fn answer(&mut self, chat: i64, run: i64, text: &str, first: Option<String>) -> Script {
        let stop = Arc::new(AtomicBool::new(false));
        self.stops.insert(chat, stop.clone());
        let message = self.chats.get(&chat).and_then(|c| c.run(run)).map(|r| r.prompt).unwrap_or(0);
        let n = self.chats.get(&chat).map(|c| c.sources.len()).unwrap_or(0) as i64 + 1;
        let lower = text.to_lowercase();
        let mut events: Vec<Value> = Vec::new();
        let mut items = Vec::new();
        events.push(json!({"type": "run", "run": run_info(run, message, "running")}));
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
        if lower.contains("page") {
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
        if lower.contains("chart") {
            step(
                &mut events,
                &mut items,
                &format!("{run}-s5"),
                "draw_figure",
                "Drawing Visits",
                "drew a figure",
                json!({"state": "done", "view": {"key": format!("figure{run}Fixture"), "kind": "figure", "title": "Visits",
                    "width": 320, "height": 200, "alt": "A bar chart of visits", "file": 9, "path": "/Copilot/Visits.svg"}}),
            );
        }
        for (word, tool) in
            [("presentation", "make_presentation"), ("report", "make_report"), ("infographic", "make_infographic")]
        {
            if lower.contains(word) {
                let key = format!("{word}{run}Fixture");
                self.made.insert(key.clone(), ("Harbour Lights".to_string(), 0));
                step(
                    &mut events,
                    &mut items,
                    &format!("{run}-{word}"),
                    tool,
                    "Making Harbour Lights",
                    &format!("made a {word}"),
                    json!({"state": "done", "view": {word: key, "title": "Harbour Lights"}}),
                );
            }
        }
        if let Some(c) = self.chats.get_mut(&chat) {
            c.sources.push(source);
        }
        // Asked to mail, or for an SVG: a proposal waits for the person,
        // and the turn pauses there (Hearth's "waiting"). The SVG is
        // create_file's card, its drawing a picture field.
        let proposal = if lower.contains("svg") {
            Some(json!({"tool": "create_file", "summary": "Create the file Sketch.svg", "state": "pending",
                "fields": [{"label": "Folder", "value": "/Documents"}, {"label": "Name", "value": "Sketch.svg"},
                    {"label": "Drawing", "value": FIGURE, "picture": true}]}))
        } else if lower.contains("mail") {
            Some(json!({"tool": "send_mail", "summary": "Send a mail to Sam", "state": "pending",
                "fields": [{"label": "To", "value": "sam@example.com"}, {"label": "Subject", "value": "Harbour Lights"},
                    {"label": "Message", "value": "The **plan** is ready.", "markdown": true}]}))
        } else {
            None
        };
        if let Some(mut a) = proposal {
            let action = self.id();
            a["id"] = json!(action);
            events.push(json!({"type": "action", "action": a}));
            items.push(json!({"kind": "action", "id": action.to_string(), "run": run, "action": a}));
            events.push(json!({"type": "done", "run": run_info(run, message, "waiting"), "firstMs": 300}));
            return script_of(chat, run, first, events, items, stop);
        }
        // A question asking for a long answer gets every kind of block
        // (the apps' selection and link tests); a longer one that three
        // times with a table between, for the tests that read while words
        // still come; any other the short one.
        let long = LONG_ANSWER.replace("[1]", &format!("[{n}]"));
        let answer = if lower.contains("longer") {
            format!("{long}\n\n| Place | Items |\n| --- | --- |\n| Files | 12 |\n| Notes | 4 |\n\n{long}\n\n{long}")
        } else if lower.contains("long") {
            long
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
        events.push(json!({"type": "done", "run": run_info(run, message, "done"), "firstMs": 300}));
        script_of(chat, run, first, events, items, stop)
    }

    /// A proposal confirmed (the mail sent, the turn's last words) or
    /// declined.
    fn decided(&mut self, chat: i64, action: i64, yes: bool) -> Result<Script, (u16, Value)> {
        let c = self.chats.get_mut(&chat).ok_or_else(not_found)?;
        let r = c
            .runs
            .iter_mut()
            .find(|r| r.items.iter().any(|i| i["kind"] == "action" && i["action"]["id"] == action))
            .ok_or_else(not_found)?;
        let (run, prompt) = (r.id, r.prompt);
        let mut a =
            r.items.iter().find(|i| i["action"]["id"] == action).map(|i| i["action"].clone()).unwrap_or_default();
        let svg = a["tool"] == "create_file";
        a["state"] = json!(if yes { "done" } else { "declined" });
        a["result"] = json!(match (yes, svg) {
            (true, true) => "created Sketch.svg",
            (true, false) => "Sent",
            (false, _) => "Declined",
        });
        // Done, the file is written and the card's Open leads to it, as
        // Hearth links a file it made (/files/all/<path>).
        if yes && svg {
            a["link"] = json!(format!("/files/all{}", SKETCH_PATH.replace(' ', "%20")));
            self.written.push((SKETCH_PATH.to_string(), FIGURE.as_bytes().to_vec()));
        }
        for i in r.items.iter_mut().filter(|i| i["action"]["id"] == action) {
            i["action"] = a.clone();
        }
        let said = match (yes, svg) {
            (true, true) => "Sketch.svg is saved in Documents.",
            (true, false) => "The mail to Sam is sent.",
            (false, true) => "Nothing was written.",
            (false, false) => "Nothing was sent.",
        };
        let mut events = vec![
            json!({"type": "run", "run": run_info(run, prompt, "running")}),
            json!({"type": "action", "action": a}),
        ];
        for w in words(said) {
            events.push(json!({"type": "text", "text": w}));
        }
        events.push(json!({"type": "done", "run": run_info(run, prompt, "done")}));
        let items =
            vec![json!({"kind": "answer", "id": format!("{run}-d"), "text": said, "model": "standard", "run": run})];
        let stop = Arc::new(AtomicBool::new(false));
        self.stops.insert(chat, stop.clone());
        let mut s = script_of(chat, run, None, events, items, stop);
        s.goes_on = true;
        Ok(s)
    }

    /// Keeps a streamed answer (all of it, or as far as it went before a
    /// stop) in its run, as Hearth keeps it.
    pub(crate) fn kept(&mut self, s: &Script, sent: usize) {
        self.stops.remove(&s.chat);
        let stopped = sent < s.events.len();
        let Some(c) = self.chats.get_mut(&s.chat) else { return };
        let waiting = s.items.iter().any(|i| i["kind"] == "action" && i["action"]["state"] == "pending");
        let Some(r) = c.runs.iter_mut().find(|r| r.id == s.run) else { return };
        let add: Vec<Value> = if stopped { s.items.iter().take(1).cloned().collect() } else { s.items.clone() };
        if s.goes_on {
            r.items.extend(add);
        } else {
            r.items = add;
        }
        r.state = if stopped {
            "stopped"
        } else if waiting {
            "waiting"
        } else {
            "done"
        }
        .into();
        c.info["updatedAt"] = json!("2026-12-04T09:05:00Z");
    }
}

/// A turn's events as one script.
fn script_of(
    chat: i64,
    run: i64,
    first: Option<String>,
    events: Vec<Value>,
    items: Vec<Value>,
    stop: Arc<AtomicBool>,
) -> Script {
    let mut out: Vec<String> = Vec::new();
    out.extend(first);
    out.extend(events.into_iter().map(|e| format!("data: {e}\n\n")));
    Script { chat, events: out, stop, run, items, goes_on: false }
}

/// A chat's list fields if its title or a question holds `words` (all
/// when there are none), with the question's words around the match.
fn found(c: &Chat, words: &str) -> Option<Value> {
    if words.is_empty() || c.info["title"].as_str().unwrap_or("").to_lowercase().contains(words) {
        return Some(c.info.clone());
    }
    let said = c.questions.iter().map(|q| q.text.clone()).find(|t| t.to_lowercase().contains(words))?;
    let at = said.to_lowercase().find(words).unwrap_or(0);
    let end = (at + words.len()).min(said.len());
    let mut i = c.info.clone();
    i["match"] = json!({"snippet": format!("{}<<{}>>{}", &said[..at], &said[at..end], &said[end..])});
    Some(i)
}

/// A recorded chat as a tree: each question follows the run before it.
fn seed(c: &Value) -> Chat {
    let items = c["items"].as_array().cloned().unwrap_or_default();
    let metas = c["turns"].as_array().cloned().unwrap_or_default();
    let mut questions = Vec::new();
    let mut runs: Vec<RunRec> = Vec::new();
    let mut after = 0;
    for it in items {
        if it["kind"] == "user" {
            let id = it["id"].as_str().and_then(|x| x.parse().ok()).unwrap_or(0);
            let run = metas.get(questions.len()).and_then(|m| m["run"].as_i64()).unwrap_or(0);
            questions.push(Question { id, text: it["text"].as_str().unwrap_or("").into(), after, attachments: vec![] });
            runs.push(RunRec { id: run, prompt: id, state: "done".into(), items: vec![] });
            after = run;
        } else if let Some(r) = runs.last_mut() {
            r.items.push(it);
        }
    }
    let info = json!({"id": c["id"], "title": c["title"], "pinned": c["pinned"], "archived": c["archived"],
        "folder": 0, "share": "", "createdAt": c["createdAt"], "updatedAt": c["updatedAt"]});
    Chat { info, questions, runs, leaf: after, sources: c["sources"].as_array().cloned().unwrap_or_default() }
}

/// A made thing's view as Hearth sends it, done.
fn made_view(kind: &str, key: &str, title: &str, saved: i64) -> Value {
    let saved = if saved > 0 { json!(saved) } else { Value::Null };
    match kind {
        "presentations" => json!({"key": key, "status": "done", "title": title, "theme": "harbour", "mine": true,
            "outline": [{"kind": "title", "title": title}, {"kind": "bullets", "title": "The plan"}, {"kind": "bullets", "title": "Next"}],
            "slides": [{"ready": true, "version": "a"}, {"ready": true, "version": "a"}, {"ready": true, "version": "a"}],
            "themes": [{"id": "harbour", "name": "Harbour"}, {"id": "plain", "name": "Plain"}], "times": {}, "saved": saved}),
        "reports" => json!({"key": key, "status": "done", "title": title, "mine": true, "times": {}, "saved": saved,
            "sections": [{"heading": "Summary", "ready": true, "lead": "What the plan holds."}, {"heading": "Costs", "ready": true, "tables": 1}]}),
        _ => json!({"key": key, "status": "done", "title": title, "mine": true, "times": {}, "saved": saved,
            "sections": ["Who", "What"], "written": 2, "width": 320, "height": 200, "file": "svg"}),
    }
}

/// A window of a chat's branch shown: its newest `turns` turns (all for
/// 0), or those before the question `before`.
fn window(c: &Chat, q: &HashMap<String, String>) -> Value {
    let path = c.path();
    let mut end = path.len();
    if let Some(b) = q.get("before").and_then(|b| b.parse::<i64>().ok()) {
        end = path.iter().position(|(x, _)| x.id == b).unwrap_or(path.len());
    }
    let want: usize = q.get("turns").and_then(|t| t.parse().ok()).unwrap_or(0);
    let begin = if want == 0 { 0 } else { end.saturating_sub(want) };
    let mut items = Vec::new();
    let mut turns = Vec::new();
    for (qn, r) in &path[begin..end] {
        items.push(json!({"kind": "user", "id": qn.id.to_string(), "text": qn.text}));
        items.extend(r.items.iter().cloned());
        turns.push(c.meta(qn, r));
    }
    let mut out = c.info.clone();
    out["items"] = Value::Array(items);
    out["turns"] = Value::Array(turns);
    out["sources"] = Value::Array(c.sources.clone());
    out["leaf"] = json!(c.leaf);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn newest(c: &Copilot, chat: i64) -> Value {
        window(&c.chats[&chat], &HashMap::from([("turns".to_string(), "10".to_string())]))
    }

    fn ask(c: &mut Copilot, body: Value) -> Script {
        let s = c.script("/api/v1/copilot/send", &body).unwrap().unwrap();
        c.kept(&s, s.events.len());
        s
    }

    #[test]
    fn the_long_chat_comes_in_windows_of_the_long_answer() {
        let mut c = Copilot::seeded();
        c.add_long_chat(45);
        let chat = &c.chats[&LONG_CHAT];
        let w = window(chat, &HashMap::from([("turns".to_string(), "10".to_string())]));
        assert_eq!(w["turns"].as_array().unwrap().len(), 10);
        assert_eq!(w["more"], true);
        assert_eq!(w["items"][1]["text"], LONG_ANSWER);
        let first = w["turns"][0]["message"].to_string();
        let older =
            window(chat, &HashMap::from([("turns".to_string(), "20".to_string()), ("before".to_string(), first)]));
        assert_eq!(older["turns"].as_array().unwrap().len(), 20);
        let all = window(chat, &HashMap::new());
        assert_eq!(all["turns"].as_array().unwrap().len(), 45);
        assert_eq!(all["more"], false);
    }

    #[test]
    fn a_question_is_answered_and_kept_and_the_window_reads_it() {
        let mut c = Copilot::seeded();
        let s = c.script("/api/v1/copilot/send", &json!({"chat": 0, "text": "Make a page"})).unwrap().unwrap();
        assert!(s.events[0].contains("\"type\":\"chat\""));
        assert!(s.events.iter().any(|e| e.contains("make_page")));
        assert!(s.events.iter().any(|e| e.contains("\"failed\"")));
        assert!(s.events.last().unwrap().contains("\"done\""));
        c.kept(&s, s.events.len());
        let w = newest(&c, s.chat);
        assert_eq!(w["turns"].as_array().unwrap().len(), 1);
        assert_eq!(w["items"][0]["kind"], "user");
        assert_eq!(w["sources"][0]["title"], "Welcome.txt");
        let message = w["turns"][0]["message"].as_i64().unwrap();
        // Answered again: the turn shows the new answer, and has two.
        let again = c
            .script(&format!("/api/v1/copilot/chats/{}/regenerate", s.chat), &json!({"message": message}))
            .unwrap()
            .unwrap();
        c.kept(&again, again.events.len());
        let w = newest(&c, s.chat);
        let items = w["items"].as_array().unwrap();
        assert_eq!(items.iter().filter(|i| i["kind"] == "answer" && i["text"].is_string()).count(), 1);
        assert_eq!(w["turns"][0]["runs"].as_array().unwrap().len(), 2);
        assert_eq!(w["turns"][0]["run"], again.run);
    }

    #[test]
    fn an_edit_and_a_branch_are_versions_and_the_arrows_go_between_them() {
        let mut c = Copilot::seeded();
        let one = ask(&mut c, json!({"chat": 0, "text": "One"}));
        let chat = one.chat;
        ask(&mut c, json!({"chat": chat, "text": "Two"}));
        let w = newest(&c, chat);
        let q2 = w["turns"][1]["message"].as_i64().unwrap();
        let first_run = w["turns"][0]["run"].as_i64().unwrap();
        // Edit the second question: a version beside it, shown.
        ask(&mut c, json!({"chat": chat, "text": "Two, again", "edit": q2}));
        let w = newest(&c, chat);
        assert_eq!(w["turns"].as_array().unwrap().len(), 2);
        assert_eq!(w["turns"][1]["versions"].as_array().unwrap().len(), 2);
        let questions: Vec<&Value> = w["items"].as_array().unwrap().iter().filter(|i| i["kind"] == "user").collect();
        assert_eq!(questions[1]["text"], "Two, again");
        // The arrow back: the first version and its answer.
        let (status, back) = c
            .route("POST", &format!("/api/v1/copilot/chats/{chat}/branch"), &HashMap::new(), &json!({"message": q2}))
            .unwrap();
        assert_eq!(status, 200);
        assert_eq!(back["turns"][1]["message"], q2);
        // Branch from the first answer: a new question after it; the
        // second question is now one of three versions.
        ask(&mut c, json!({"chat": chat, "text": "Other", "after": first_run}));
        let w = newest(&c, chat);
        assert_eq!(w["turns"].as_array().unwrap().len(), 2);
        assert_eq!(w["turns"][1]["versions"].as_array().unwrap().len(), 3);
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

    #[test]
    fn a_longer_question_gets_the_long_answer_three_times_with_a_table() {
        let mut c = Copilot::seeded();
        let s = c.script("/api/v1/copilot/send", &json!({"chat": 0, "text": "Write a longer note"})).unwrap().unwrap();
        let answer = s.items.iter().find_map(|i| i["text"].as_str()).unwrap();
        assert_eq!(answer.matches("## Harbour Lights").count(), 3);
        assert!(answer.contains("| Files | 12 |"));
    }

    #[test]
    fn a_mail_waits_for_the_person_and_their_answer_goes_on_with_the_turn() {
        let mut c = Copilot::seeded();
        let s = ask(&mut c, json!({"chat": 0, "text": "Mail Sam the plan"}));
        let w = newest(&c, s.chat);
        let action = w["items"].as_array().unwrap().iter().find(|i| i["kind"] == "action").unwrap()["action"]["id"]
            .as_i64()
            .unwrap();
        assert_eq!(w["turns"][0]["runs"][0]["state"], "waiting");
        let d = c
            .script(&format!("/api/v1/copilot/chats/{}/actions/{action}", s.chat), &json!({"run": true}))
            .unwrap()
            .unwrap();
        c.kept(&d, d.events.len());
        let w = newest(&c, s.chat);
        let items = w["items"].as_array().unwrap();
        assert_eq!(items.iter().find(|i| i["kind"] == "action").unwrap()["action"]["state"], "done");
        assert_eq!(items.last().unwrap()["text"], "The mail to Sam is sent.");
    }

    #[test]
    fn a_search_finds_a_question_and_marks_it_and_the_archive_is_apart() {
        let mut c = Copilot::seeded();
        let s = ask(&mut c, json!({"chat": 0, "text": "Where are the harbour plans?"}));
        let path = format!("/api/v1/copilot/chats/{}", s.chat);
        c.route("PATCH", &path, &HashMap::new(), &json!({"title": "Plans"}));
        let q = HashMap::from([("q".to_string(), "harbour".to_string())]);
        assert_eq!(c.list(&q)["chats"][0]["match"]["snippet"], "Where are the <<harbour>> plans?");
        c.route("PATCH", &path, &HashMap::new(), &json!({"archived": true}));
        assert!(c.list(&q)["chats"].as_array().unwrap().is_empty());
        let archived = c.list(&HashMap::from([("archived".to_string(), "true".to_string())]));
        assert_eq!(archived["chats"][0]["id"], s.chat);
    }
}
