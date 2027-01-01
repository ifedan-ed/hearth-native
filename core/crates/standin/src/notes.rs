//! The stand-in's Notes: notebooks, sections and pages as Hearth's API
//! answers them (notebooks and sections made, renamed, moved and deleted
//! with Hearth's answers: a first section, 409 for a name taken), with live co-editing as Hearth relays it (a page's Yjs
//! state, numbered updates, presence and the event stream), the files a
//! page points at, and a control that edits a page as another person on
//! the web would (`POST /standin/notes/web-edit`), so the apps' tests see
//! a remote change arrive; `POST /standin/notes/many` `{"count"}` adds
//! that many pages for the list budget; `POST /standin/notes/diary` adds a
//! diary (shared to read only when asked), and `POST
//! /standin/notes/refuse-day` `{"day", "status"}` has a day refused.
//! Tags are read, put on, taken off and renamed as Hearth does it, by the
//! core's own rule of what a tag is.
//!
//! Like Hearth, the stand-in does not read the updates it relays; it only
//! makes its own web edit with the core's Yjs mapping. The pages' times
//! are set from the moment it starts (Today, last week, last month, ...),
//! so the lists' groups are the same in every run.

use super::{Answer, json_answer};
use hearth_core_notes::diary::split_day;
use hearth_core_notes::doc::Node;
use hearth_core_notes::tags;
use hearth_core_notes::ycodec::YPage;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::mpsc::Sender;
use std::time::{SystemTime, UNIX_EPOCH};
use tiny_http::{Header, Method, Response};

/// A section.
struct Section {
    id: i64,
    name: String,
    color: String,
}

/// A notebook.
#[derive(Default)]
struct Book {
    id: i64,
    name: String,
    color: String,
    sections: Vec<Section>,
    /// A diary, one page a day.
    diary: bool,
    /// Shared with the person to read only.
    read_only: bool,
}

/// A page.
struct Page {
    section: i64,
    title: String,
    doc: Value,
    created: i64,
    updated: i64,
    version: u64,
    ystate: Option<Vec<u8>>,
    /// The highest update folded into `ystate`.
    yseq: i64,
    updates: Vec<(i64, Vec<u8>)>,
    last: i64,
    /// The page's own list of tags.
    own: Vec<String>,
}

impl Page {
    /// Its tags: its own list, then those only in its text.
    fn tags(&self) -> Vec<String> {
        let mut out = self.own.clone();
        for t in tags::in_doc(&serde_json::from_value(self.doc.clone()).unwrap_or_default()) {
            if !out.iter().any(|o| tags::same(o, &t)) {
                out.push(t);
            }
        }
        out
    }

    /// Whether it has the tag or one under it.
    fn is_tagged(&self, tag: &str) -> bool {
        self.tags().iter().any(|t| tags::under(t, tag).is_some())
    }
}

/// The stand-in's Notes.
#[derive(Default)]
pub(crate) struct Notes {
    books: Vec<Book>,
    pages: BTreeMap<String, Page>,
    /// Files beside the pages, by path in Files.
    files: BTreeMap<String, Vec<u8>>,
    /// Chunked uploads to a notebook's folder: where to, and the chunks.
    uploads: HashMap<String, (String, BTreeMap<i64, Vec<u8>>)>,
    /// Open event streams: the session's token and where its events go.
    streams: Vec<(String, Sender<String>)>,
    /// Who has a page open (sessions' tokens).
    viewers: HashMap<String, HashSet<String>>,
    next: i64,
    /// The page each Idempotency-Key made.
    asked: HashMap<String, String>,
    /// Days Hearth refuses to make, and with what status
    /// (`/standin/notes/refuse-day`).
    refused_days: HashMap<String, u16>,
}

const S: i64 = 1000;
const MIN: i64 = 60 * S;
const DAY: i64 = 24 * 60 * MIN;

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// RFC 3339 of Unix milliseconds.
fn rfc3339(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem / 60 % 60, rem % 60)
}

fn text(t: &str) -> Value {
    json!({"type": "text", "text": t})
}
fn para(t: &str) -> Value {
    if t.is_empty() { json!({"type": "paragraph"}) } else { json!({"type": "paragraph", "content": [text(t)]}) }
}
fn heading(t: &str, level: i64) -> Value {
    json!({"type": "heading", "attrs": {"level": level}, "content": [text(t)]})
}
fn tasks(items: &[(&str, bool)]) -> Value {
    let items: Vec<Value> =
        items.iter().map(|(t, c)| json!({"type": "taskItem", "attrs": {"checked": c}, "content": [para(t)]})).collect();
    json!({"type": "taskList", "content": items})
}
fn bullets(items: &[&str]) -> Value {
    let items: Vec<Value> = items.iter().map(|t| json!({"type": "listItem", "content": [para(t)]})).collect();
    json!({"type": "bulletList", "content": items})
}
fn doc(content: Vec<Value>) -> Value {
    json!({"type": "doc", "content": content})
}

impl Notes {
    /// The notes every run starts from: two notebooks of everyday notes
    /// changed at fixed distances from now.
    pub(crate) fn fixed() -> Notes {
        let mut n = Notes { next: 5000, ..Notes::default() };
        n.books = vec![
            Book {
                id: 4001,
                name: "Personal".into(),
                color: "#0f6cbd".into(),
                sections: vec![
                    Section { id: 4101, name: "Notes".into(), color: String::new() },
                    Section { id: 4102, name: "Travel".into(), color: "#c43e1c".into() },
                ],
                ..Book::default()
            },
            Book {
                id: 4002,
                name: "Work".into(),
                color: "#107c41".into(),
                sections: vec![Section { id: 4103, name: "Meetings".into(), color: String::new() }],
                ..Book::default()
            },
        ];
        let now = now_ms();
        let pages: [(&str, i64, &str, i64, Value); 7] = [
            (
                "p-groceries",
                4101,
                "Groceries",
                now - 40 * MIN,
                doc(vec![tasks(&[("Bread", true), ("Milk", false), ("Apples", false), ("Coffee beans", false)])]),
            ),
            (
                "p-weekend",
                4102,
                "Weekend in Lisbon",
                now - 2 * DAY,
                doc(vec![
                    para("Train at 8:15, back Sunday evening."),
                    heading("Places", 2),
                    bullets(&["Alfama walk", "Tram 28", "LX Factory"]),
                ]),
            ),
            (
                "p-standup",
                4103,
                "Team standup",
                now - 4 * DAY,
                doc(vec![para("Release on Thursday."), bullets(&["Review the new list screen", "Ship the build"])]),
            ),
            (
                "p-books",
                4101,
                "Books to read",
                now - 12 * DAY,
                doc(vec![bullets(&["The Overstory", "Piranesi", "Klara and the Sun"])]),
            ),
            (
                "p-plan",
                4103,
                "Quarter plan",
                now - 20 * DAY,
                doc(vec![
                    para("Three goals for the quarter."),
                    tasks(&[("Faster start", true), ("Offline notes", false)]),
                ]),
            ),
            ("p-gift", 4101, "Gift ideas", now - 45 * DAY, doc(vec![para("Scarf, a good pen, concert tickets.")])),
            (
                "p-recipes",
                4102,
                "Recipes",
                now - 70 * DAY,
                doc(vec![para("Lentil soup: onion, carrot, cumin, lemon.")]),
            ),
        ];
        for (id, section, title, updated, d) in pages {
            let own: &[&str] = match id {
                "p-weekend" => &["travel/lisbon"],
                "p-gift" => &["home"],
                "p-recipes" => &["food", "home"],
                _ => &[],
            };
            n.pages.insert(
                id.into(),
                Page {
                    own: own.iter().map(|t| t.to_string()).collect(),
                    section,
                    title: title.into(),
                    doc: d,
                    created: updated - DAY,
                    updated,
                    version: 1,
                    ystate: None,
                    yseq: 0,
                    updates: Vec::new(),
                    last: 0,
                },
            );
        }
        n
    }

    /// Back to the start, keeping the open streams.
    pub(crate) fn reset(&mut self) {
        let streams = std::mem::take(&mut self.streams);
        *self = Notes::fixed();
        self.streams = streams;
    }

    fn section(&self, id: i64) -> Option<(&Book, &Section)> {
        self.books.iter().find_map(|b| b.sections.iter().find(|s| s.id == id).map(|s| (b, s)))
    }

    fn path_of(&self, p: &Page) -> String {
        match self.section(p.section) {
            Some((b, s)) => format!("/Notebooks/{}/{}/{}.md", b.name, s.name, p.title),
            None => format!("/Notebooks/{}.md", p.title),
        }
    }

    fn book_json(&self, b: &Book) -> Value {
        let default = self.default_folder();
        let sections: Vec<Value> = b
            .sections
            .iter()
            .map(|s| {
                let mut v = json!({"id": s.id, "name": s.name, "color": s.color});
                if default.is_some_and(|(_, d)| d == s.id) {
                    v["default"] = json!(true);
                }
                v
            })
            .collect();
        let mut v = json!({"id": b.id, "name": b.name, "color": b.color, "path": format!("/Notebooks/{}", b.name),
                           "shared": b.read_only, "canEdit": !b.read_only,
                           "permissions": if b.read_only { 1 } else { 31 }, "sections": sections});
        if b.diary {
            v["kind"] = json!("diary");
        }
        if default.is_some_and(|(nb, _)| nb == b.id) {
            v["default"] = json!(true);
        }
        v
    }

    /// The default folder as Hearth picks it (its notes-default-folder):
    /// the section Notes of the notebook Notes, else the first section
    /// named Notes. Notebook and section ids.
    fn default_folder(&self) -> Option<(i64, i64)> {
        let named = |b: &Book| b.sections.iter().find(|s| s.name == "Notes").map(|s| (b.id, s.id));
        self.books.iter().filter(|b| b.name == "Notes").find_map(named).or_else(|| self.books.iter().find_map(named))
    }

    /// Hearth's refusal to rename or delete the default folder or the
    /// notebook holding it.
    fn guards_default(&self, id: i64) -> Option<Answer> {
        self.default_folder()
            .filter(|(b, s)| *b == id || *s == id)
            .map(|_| err(409, "default_folder", "The Notes folder cannot be renamed or deleted"))
    }

    fn page_json(&self, id: &str, p: &Page) -> Value {
        let (book, section) = match self.section(p.section) {
            Some((b, s)) => (json!({"id": b.id, "name": b.name}), json!({"id": s.id, "name": s.name})),
            None => (json!({"id": 0, "name": ""}), json!({"id": 0, "name": ""})),
        };
        let mut v = json!({
            "id": id, "title": p.title, "fileId": 0, "path": self.path_of(p), "notebook": book, "section": section,
            "canEdit": self.section(p.section).is_none_or(|(b, _)| !b.read_only), "created": rfc3339(p.created), "updated": rfc3339(p.updated),
            "etag": format!("\"v{}\"", p.version), "doc": p.doc, "yseq": p.yseq, "backlinks": [], "placements": [],
            "tags": p.own
        });
        if let Some(s) = &p.ystate {
            v["ystate"] = Value::String(b64(s));
        }
        v
    }

    fn info_json(id: &str, p: &Page) -> Value {
        let plain = plain(&p.doc);
        json!({"id": id, "title": p.title, "snippet": plain.chars().take(160).collect::<String>(),
               "created": rfc3339(p.created), "updated": rfc3339(p.updated), "level": 0, "placed": false})
    }

    /// Sends an event to the open streams of the page's viewers but one.
    fn tell(&mut self, page: &str, except: &str, kind: &str, data: Value) {
        let viewers = self.viewers.get(page).cloned().unwrap_or_default();
        let msg = format!("event: {kind}\ndata: {data}\n\n");
        self.streams.retain(|(token, tx)| {
            if token == except || !viewers.contains(token) {
                return true;
            }
            tx.send(msg.clone()).is_ok()
        });
    }

    /// Files' folder and chunked upload calls for a place in the
    /// notebooks (all others are the file tree's).
    fn file_route(&mut self, m: &Method, path: &str, body: &Value, raw: &[u8]) -> Option<Answer> {
        let dest = body["path"].as_str().filter(|p| p.starts_with("/Notebooks/")).map(String::from);
        let path = path.strip_prefix("/api/v1/files/")?;
        if (m, path) == (&Method::Post, "folder") {
            dest?;
            return Some(err(409, "exists", "A file or folder of that name exists"));
        }
        let rest = path.strip_prefix("uploads")?.trim_start_matches('/');
        if rest.is_empty() {
            let (dest, id) = (dest?, body["id"].as_str()?.to_string());
            if self.uploads.contains_key(&id) {
                return Some(err(409, "upload_exists", "An upload with this id was started already"));
            }
            self.uploads.insert(id.clone(), (dest.clone(), BTreeMap::new()));
            let up = json!({"id": id, "path": dest, "size": body["size"], "chunks": [], "created": rfc3339(now_ms())});
            return Some(json_answer(201, &up));
        }
        let (id, what) = rest.split_once('/').unwrap_or((rest, ""));
        let (dest, chunks) = self.uploads.get_mut(id)?;
        Some(match (m, what) {
            (Method::Get, "") => {
                let list: Vec<Value> = chunks.iter().map(|(n, b)| json!({"n": n, "size": b.len()})).collect();
                let up = json!({"id": id, "path": dest, "size": -1, "chunks": list, "created": rfc3339(now_ms())});
                json_answer(200, &up)
            }
            (Method::Post, "finish") => {
                if self.files.contains_key(dest) {
                    return Some(err(409, "exists", "A file of that name exists"));
                }
                let bytes = chunks.values().flatten().copied().collect::<Vec<u8>>();
                let item = json!({"id": 1, "path": dest, "name": dest.rsplit('/').next(), "isDir": false,
                    "size": bytes.len(), "mtime": rfc3339(now_ms()), "etag": file_etag(&bytes), "mime": ""});
                self.files.insert(dest.clone(), bytes);
                self.uploads.remove(id);
                json_answer(200, &item)
            }
            (Method::Put, n) => {
                chunks.insert(n.parse().ok()?, raw.to_vec());
                empty()
            }
            _ => return None,
        })
    }

    /// Notes' answers, or None for any other path.
    pub(crate) fn route(
        &mut self,
        m: &Method,
        url: &url::Url,
        token: &str,
        if_match: Option<&str>,
        key: Option<&str>,
        raw: &[u8],
    ) -> Option<Answer> {
        let path = url.path();
        let q: HashMap<String, String> = url.query_pairs().into_owned().collect();
        let body: Value = serde_json::from_slice(raw).unwrap_or(Value::Null);
        if path == "/api/v1/files/content" && q.get("path").is_some_and(|p| p.starts_with("/Notebooks/")) {
            let fp = q["path"].clone();
            return Some(match *m {
                Method::Get => match self.files.get(&fp) {
                    Some(b) => Response::new(
                        200.into(),
                        vec![
                            Header::from_bytes("Content-Type", "application/octet-stream").unwrap(),
                            Header::from_bytes("ETag", format!("\"{}\"", file_etag(b))).unwrap(),
                        ],
                        Box::new(std::io::Cursor::new(b.clone())) as Box<dyn std::io::Read + Send>,
                        Some(b.len()),
                        None,
                    ),
                    None => err(404, "not_found", "No such file"),
                },
                // As Hearth's upload: If-Match replaces only that version,
                // overwrite=false never replaces a file.
                Method::Put => {
                    let have = self.files.get(&fp).map(|b| file_etag(b));
                    let overwrite = q.get("overwrite").is_none_or(|v| v == "true");
                    match if_match {
                        Some(want) if have.as_deref() != Some(want.trim_matches('"')) => {
                            return Some(err(412, "changed", "The file changed meanwhile"));
                        }
                        None if have.is_some() && !overwrite => {
                            return Some(err(409, "exists", "A file of that name exists"));
                        }
                        _ => {}
                    }
                    let etag = file_etag(raw);
                    self.files.insert(fp.clone(), raw.to_vec());
                    json_answer(
                        200,
                        &json!({"id": 1, "path": fp, "name": fp.rsplit('/').next(), "isDir": false,
                        "size": raw.len(), "mtime": rfc3339(now_ms()), "etag": etag, "mime": "image/svg+xml"}),
                    )
                }
                _ => err(405, "method", "Not allowed"),
            });
        }
        if let Some(answer) = self.file_route(m, path, &body, raw) {
            return Some(answer);
        }
        if *m == Method::Post && path == "/standin/notes/web-edit" {
            return Some(self.web_edit(&body));
        }
        if *m == Method::Post && path == "/standin/notes/many" {
            return Some(self.many(body["count"].as_i64().unwrap_or(10_000)));
        }
        if *m == Method::Post && path == "/standin/notes/diary" {
            return Some(self.add_diary(&body));
        }
        if *m == Method::Post && path == "/standin/notes/refuse-day" {
            let day = body["day"].as_str().unwrap_or("").to_string();
            match body["status"].as_u64().and_then(|s| u16::try_from(s).ok()) {
                Some(status) => self.refused_days.insert(day, status),
                None => self.refused_days.remove(&day),
            };
            return Some(empty());
        }
        // Hearth's paste reader, stood in (hearth-core-notes' paste::standin).
        if *m == Method::Post && path == "/api/v1/notes/paste" {
            let text = |key: &str| body[key].as_str().unwrap_or("");
            let (kind, blocks) = hearth_core_notes::paste::standin::convert(text("html"), text("text"));
            return Some(json_answer(200, &json!({"kind": kind, "blocks": blocks})));
        }
        let rest = path.strip_prefix("/api/v1/notes")?;
        let parts: Vec<&str> = rest.split('/').skip(1).collect();
        Some(match (m, parts.as_slice()) {
            (Method::Get, ["notebooks"]) => {
                let books: Vec<Value> = self.books.iter().map(|b| self.book_json(b)).collect();
                json_answer(200, &json!({"notebooks": books}))
            }
            (Method::Post, ["default"]) => {
                // As Hearth: the default folder, made as /Notebooks/Notes/Notes
                // when missing.
                if self.default_folder().is_none() {
                    match self.books.iter().position(|b| b.name == "Notes") {
                        Some(at) => {
                            self.next += 1;
                            let s = Section { id: self.next, name: "Notes".into(), color: String::new() };
                            self.books[at].sections.push(s);
                        }
                        None => {
                            self.next += 2;
                            let first = Section { id: self.next, name: "Notes".into(), color: String::new() };
                            let (id, name, color) = (self.next - 1, "Notes".to_string(), String::new());
                            self.books.push(Book { id, name, color, sections: vec![first], ..Book::default() });
                        }
                    }
                }
                let (book, section) = self.default_folder().expect("made above");
                json_answer(200, &json!({"notebookId": book, "sectionId": section}))
            }
            (Method::Post, ["notebooks"]) => {
                let Some(name) = folder_name(&body) else {
                    return Some(err(400, "bad_name", "Give it a name without / or \\"));
                };
                if self.books.iter().any(|b| b.name == name) {
                    return Some(exists());
                }
                // As Hearth: a notebook starts with one section, a diary's
                // Days.
                let diary = body["kind"] == "diary";
                self.next += 2;
                let first = if diary { "Days" } else { "General" };
                let first = Section { id: self.next, name: first.into(), color: String::new() };
                let b = Book { id: self.next - 1, name, sections: vec![first], diary, ..Book::default() };
                let v = self.book_json(&b);
                self.books.push(b);
                json_answer(201, &v)
            }
            (Method::Patch, ["notebooks", id]) => {
                let id: i64 = id.parse().unwrap_or(0);
                if folder_name(&body).is_some()
                    && let Some(refused) = self.guards_default(id)
                {
                    return Some(refused);
                }
                let Some(at) = self.books.iter().position(|b| b.id == id) else {
                    return Some(err(404, "not_found", "No such notebook"));
                };
                if let Some(name) = folder_name(&body) {
                    if self.books.iter().any(|b| b.id != id && b.name == name) {
                        return Some(exists());
                    }
                    self.books[at].name = name;
                }
                if let Some(after) = body["after"].as_i64()
                    && let Err(a) = place_after(&mut self.books, |b| b.id, at, after)
                {
                    return Some(a);
                }
                empty()
            }
            (Method::Delete, ["notebooks", id]) => {
                let id: i64 = id.parse().unwrap_or(0);
                if let Some(refused) = self.guards_default(id) {
                    return Some(refused);
                }
                let Some(at) = self.books.iter().position(|b| b.id == id) else {
                    return Some(err(404, "not_found", "No such notebook"));
                };
                let gone: Vec<i64> = self.books.remove(at).sections.iter().map(|s| s.id).collect();
                self.pages.retain(|_, p| !gone.contains(&p.section));
                empty()
            }
            (Method::Post, ["notebooks", id, "sections"]) => {
                let id: i64 = id.parse().unwrap_or(0);
                let Some(name) = folder_name(&body) else {
                    return Some(err(400, "bad_name", "Give it a name without / or \\"));
                };
                let Some(b) = self.books.iter_mut().find(|b| b.id == id) else {
                    return Some(err(404, "not_found", "No such notebook"));
                };
                if b.diary {
                    return Some(err(400, "into_diary", "A diary holds only its days"));
                }
                if b.sections.iter().any(|s| s.name == name) {
                    return Some(exists());
                }
                self.next += 1;
                let s = Section { id: self.next, name, color: String::new() };
                let v = json!({"id": s.id, "name": s.name, "color": s.color});
                b.sections.push(s);
                json_answer(201, &v)
            }
            (Method::Patch, ["sections", id]) => {
                let id: i64 = id.parse().unwrap_or(0);
                if folder_name(&body).is_some()
                    && let Some(refused) = self.guards_default(id)
                {
                    return Some(refused);
                }
                let Some(b) = self.books.iter_mut().find(|b| b.sections.iter().any(|s| s.id == id)) else {
                    return Some(err(404, "not_found", "No such section"));
                };
                let at = b.sections.iter().position(|s| s.id == id).expect("found");
                if let Some(name) = folder_name(&body) {
                    if b.sections.iter().any(|s| s.id != id && s.name == name) {
                        return Some(exists());
                    }
                    b.sections[at].name = name;
                }
                if let Some(after) = body["after"].as_i64()
                    && let Err(a) = place_after(&mut b.sections, |s| s.id, at, after)
                {
                    return Some(a);
                }
                empty()
            }
            (Method::Delete, ["sections", id]) => {
                let id: i64 = id.parse().unwrap_or(0);
                if let Some(refused) = self.guards_default(id) {
                    return Some(refused);
                }
                let Some(b) = self.books.iter_mut().find(|b| b.sections.iter().any(|s| s.id == id)) else {
                    return Some(err(404, "not_found", "No such section"));
                };
                b.sections.retain(|s| s.id != id);
                self.pages.retain(|_, p| p.section != id);
                empty()
            }
            (Method::Get, ["sections", id, "pages"]) => {
                let id: i64 = id.parse().unwrap_or(0);
                let pages: Vec<Value> =
                    self.pages.iter().filter(|(_, p)| p.section == id).map(|(k, p)| Self::info_json(k, p)).collect();
                json_answer(200, &json!({"pages": pages}))
            }
            (Method::Post, ["sections", id, "pages"]) => {
                let made = key.and_then(|k| self.asked.get(k)).filter(|p| self.pages.contains_key(*p)).cloned();
                let pid = made.unwrap_or_else(|| {
                    let title = body["title"].as_str().filter(|t| !t.is_empty()).unwrap_or("Untitled");
                    let content = if body["doc"].is_object() { body["doc"].clone() } else { doc(vec![para("")]) };
                    self.add_page(id.parse().unwrap_or(0), title, content)
                });
                if let Some(k) = key {
                    self.asked.insert(k.to_string(), pid.clone());
                }
                json_answer(201, &self.page_json(&pid, &self.pages[&pid]))
            }
            (Method::Get, ["sections", id, "days"]) => {
                let id: i64 = id.parse().unwrap_or(0);
                let asked = q.get("months").cloned().unwrap_or_default();
                self.days(id, &asked)
            }
            (Method::Put, ["sections", id, "days", day]) => {
                let id: i64 = id.parse().unwrap_or(0);
                self.day(id, day)
            }
            (Method::Get, ["search"]) => self.search(&q),
            (Method::Get, ["tags"]) => self.tag_list(),
            (Method::Post, ["tags", "rename"]) => self.rename_tag(&body),
            (_, ["pages", id, more @ ..]) => self.page_route(m, id, more, &q, &body, raw, token),
            _ => err(404, "not_found", "Not here"),
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn page_route(
        &mut self,
        m: &Method,
        id: &str,
        more: &[&str],
        q: &HashMap<String, String>,
        body: &Value,
        raw: &[u8],
        token: &str,
    ) -> Answer {
        if !self.pages.contains_key(id) {
            return err(404, "not_found", "No such page");
        }
        let id = id.to_string();
        match (m, more) {
            (Method::Get, []) => json_answer(200, &self.page_json(&id, &self.pages[&id])),
            (Method::Put, []) => {
                let p = self.pages.get_mut(&id).expect("checked");
                let written = p.doc != body["doc"];
                p.doc = body["doc"].clone();
                if let Some(s) = body["ystate"].as_str() {
                    // As Hearth folds (FoldNoteYState): only a state at
                    // least as new as the one kept, and never past the
                    // last update numbered; the updates it holds go.
                    let seq = body["yseq"].as_i64().unwrap_or(0);
                    if p.ystate.is_some() && p.yseq <= seq && seq <= p.last.max(p.yseq) {
                        p.ystate = Some(unb64(s));
                        p.yseq = seq;
                    }
                    p.updates.retain(|(n, _)| *n > seq);
                }
                if written {
                    p.version += 1;
                    p.updated = now_ms();
                }
                let (etag, updated) = (format!("\"v{}\"", p.version), rfc3339(p.updated));
                if written {
                    self.tell(&id, token, "notes.saved", json!({"page": id, "etag": etag}));
                }
                json_answer(200, &json!({"etag": etag, "updated": updated, "written": written}))
            }
            (Method::Patch, []) => {
                let read_only = self.section(self.pages[&id].section).is_some_and(|(b, _)| b.read_only);
                if read_only {
                    return err(403, "forbidden", "You may only read this");
                }
                let added = match body["addTag"].as_str().filter(|t| !t.is_empty()).map(tags::clean) {
                    Some(Err(_)) => return bad_tag(),
                    added => added.and_then(Result::ok),
                };
                let p = self.pages.get_mut(&id).expect("checked");
                if let Some(t) = body["removeTag"].as_str() {
                    p.own.retain(|o| !tags::same(o, t));
                }
                if let Some(t) = added
                    && !p.own.iter().any(|o| tags::same(o, &t))
                {
                    p.own.push(t);
                }
                if let Some(t) = body["title"].as_str().filter(|t| !t.is_empty()) {
                    p.title = t.into();
                }
                if let Some(s) = body["sectionId"].as_i64().filter(|s| *s != 0) {
                    p.section = s;
                }
                p.updated = now_ms();
                json_answer(200, &self.page_json(&id, &self.pages[&id]))
            }
            (Method::Delete, []) => {
                self.pages.remove(&id);
                empty()
            }
            (Method::Post, ["files"]) => {
                let name = q.get("name").cloned().unwrap_or_else(|| "file".into());
                self.next += 1;
                let stored = format!("{:08x}-{name}", self.next);
                let page = &self.pages[&id];
                let dir = self.path_of(page);
                let book = dir.split('/').nth(2).unwrap_or("").to_string();
                let fp = format!("/Notebooks/{book}/_resources/{stored}");
                self.files.insert(fp.clone(), raw.to_vec());
                json_answer(200, &json!({"src": format!("../_resources/{stored}"), "path": fp, "etag": "\"r\""}))
            }
            (Method::Post, ["ystate"]) => {
                let p = self.pages.get_mut(&id).expect("checked");
                if p.ystate.is_some() {
                    return err(409, "not_ready", "Open the page again");
                }
                p.ystate = Some(unb64(body["state"].as_str().unwrap_or("")));
                empty()
            }
            (Method::Post, ["updates"]) => {
                let p = self.pages.get_mut(&id).expect("checked");
                if p.ystate.is_none() {
                    return err(409, "not_ready", "Open the page again");
                }
                p.last = p.last.max(p.yseq) + 1;
                let seq = p.last;
                let data = body["data"].as_str().unwrap_or("").to_string();
                p.updates.push((seq, unb64(&data)));
                self.tell(&id, token, "notes.update", json!({"page": id, "seq": seq, "data": data}));
                json_answer(200, &json!({"seq": seq}))
            }
            (Method::Get, ["updates"]) => {
                let p = &self.pages[&id];
                let after: i64 = q.get("after").and_then(|a| a.parse().ok()).unwrap_or(0);
                if after < p.yseq {
                    return err(409, "not_ready", "Open the page again");
                }
                let ups: Vec<Value> = p
                    .updates
                    .iter()
                    .filter(|(n, _)| *n > after)
                    .map(|(n, d)| json!({"seq": n, "data": b64(d)}))
                    .collect();
                json_answer(200, &json!({"updates": ups, "last": p.last.max(p.yseq)}))
            }
            (Method::Post, ["presence"]) => {
                self.viewers.entry(id).or_default().insert(token.to_string());
                json_answer(200, &json!({"viewers": []}))
            }
            (Method::Delete, ["presence"]) => {
                if let Some(v) = self.viewers.get_mut(&id) {
                    v.remove(token);
                }
                empty()
            }
            _ => err(404, "not_found", "Not here"),
        }
    }

    /// A search: `tag:name` for the pages of a tag and those under it, else
    /// words. `limit` pages from `cursor` (here the place in the order).
    fn search(&self, q: &HashMap<String, String>) -> Answer {
        let asked = q.get("q").map(|s| s.to_lowercase()).unwrap_or_default();
        let hit = |p: &Page| match asked.strip_prefix("tag:") {
            Some(tag) => p.is_tagged(tag),
            None => {
                !asked.is_empty()
                    && (p.title.to_lowercase().contains(&asked) || plain(&p.doc).to_lowercase().contains(&asked))
            }
        };
        let number = |key: &str| q.get(key).and_then(|n| n.parse::<usize>().ok());
        let (at, limit) = (number("cursor").unwrap_or(0), number("limit").unwrap_or(20));
        let hits: Vec<Value> = self
            .pages
            .iter()
            .filter(|(_, p)| hit(p))
            .map(|(k, p)| {
                let (b, s) = self.section(p.section).map(|(b, s)| (b.name.clone(), s.name.clone())).unwrap_or_default();
                json!({"id": k, "title": p.title, "notebook": b, "section": s})
            })
            .collect();
        let mut v = json!({"pages": hits.iter().skip(at).take(limit).collect::<Vec<_>>()});
        if at + limit < hits.len() {
            v["next"] = json!((at + limit).to_string());
        }
        json_answer(200, &v)
    }

    /// Every tag by name with its pages; one that others are under counts
    /// theirs too.
    fn tag_list(&self) -> Answer {
        let mut names: BTreeMap<String, String> = BTreeMap::new();
        for t in self.pages.values().flat_map(Page::tags) {
            names.entry(t.to_lowercase()).or_insert(t);
        }
        let list: Vec<Value> = names
            .values()
            .map(|t| json!({"tag": t, "count": self.pages.values().filter(|p| p.is_tagged(t)).count()}))
            .collect();
        json_answer(200, &json!({"tags": list}))
    }

    /// `{"from", "to"}`: a tag and those under it named anew on every page
    /// that may be changed. A page whose text changed is opened again by
    /// its editors, as after a change of its file.
    fn rename_tag(&mut self, body: &Value) -> Answer {
        let from = body["from"].as_str().unwrap_or("").to_string();
        let Ok(to) = tags::clean(body["to"].as_str().unwrap_or("")) else { return bad_tag() };
        let tagged: Vec<String> =
            self.pages.iter().filter(|(_, p)| p.is_tagged(&from)).map(|(k, _)| k.clone()).collect();
        let (mut changed, mut skipped) = (0, 0);
        for id in tagged {
            if self.section(self.pages[&id].section).is_some_and(|(b, _)| b.read_only) {
                skipped += 1;
                continue;
            }
            let p = self.pages.get_mut(&id).expect("listed");
            changed += 1;
            for t in std::mem::take(&mut p.own) {
                let t = tags::under(&t, &from).map_or_else(|| t.clone(), |rest| format!("{to}{rest}"));
                if !p.own.iter().any(|o| tags::same(o, &t)) {
                    p.own.push(t);
                }
            }
            p.version += 1;
            let mut text = serde_json::from_value::<Node>(p.doc.clone()).unwrap_or_default();
            if rename_in(&mut text, &from, &to) {
                p.doc = serde_json::to_value(&text).unwrap_or(Value::Null);
                (p.ystate, p.yseq, p.last) = (None, 0, 0);
                p.updates.clear();
                self.tell(&id, "", "notes.reset", json!({"page": id}));
            }
        }
        match (changed, skipped) {
            (0, 0) => err(404, "not_found", "Not found"),
            (0, _) => err(403, "forbidden", "You may only read this"),
            _ => json_answer(200, &json!({"tag": to, "changed": changed, "skipped": skipped})),
        }
    }

    /// Adds an event stream of a session (main.rs writes it out): what
    /// is told to the pages it has joined goes to `tx`.
    pub(crate) fn add_stream(&mut self, token: &str, tx: Sender<String>) {
        self.streams.push((token.to_string(), tx));
    }

    /// Ends every open event stream (the network went: main.rs).
    pub(crate) fn end_streams(&mut self) {
        for (_, tx) in self.streams.drain(..) {
            let _ = tx.send(crate::END_STREAM.into());
        }
    }

    /// A page made now. Answers its id.
    fn add_page(&mut self, section: i64, title: &str, content: Value) -> String {
        self.next += 1;
        let id = format!("p-{}", self.next);
        let now = now_ms();
        let page = Page {
            section,
            title: title.into(),
            doc: content,
            created: now,
            updated: now,
            version: 1,
            ystate: None,
            yseq: 0,
            updates: Vec::new(),
            last: 0,
            own: Vec::new(),
        };
        self.pages.insert(id.clone(), page);
        id
    }

    /// A diary's days as Hearth lists them: every month with its days, the
    /// pages of the months `asked` for, and the pages that are no day's.
    fn days(&self, section: i64, asked: &str) -> Answer {
        if !self.section(section).is_some_and(|(b, _)| b.diary) {
            return err(404, "not_found", "No such diary");
        }
        let mut months: BTreeMap<&str, Vec<u32>> = BTreeMap::new();
        let (mut pages, mut others) = (Vec::new(), Vec::new());
        for (id, p) in self.pages.iter().filter(|(_, p)| p.section == section) {
            let mut info = Self::info_json(id, p);
            let Some(d) = split_day(&p.title) else {
                others.push(info);
                continue;
            };
            let days = months.entry(&d.day[..7]).or_default();
            days.push(d.day[8..].parse().unwrap_or(0));
            if asked.split(',').any(|m| m == &d.day[..7]) {
                info["day"] = json!(d.day);
                pages.push(info);
            }
        }
        pages.sort_by_key(|p| std::cmp::Reverse(p["day"].as_str().unwrap_or("").to_string()));
        let months: Vec<Value> = months
            .into_iter()
            .rev()
            .map(|(month, mut days)| {
                days.sort_unstable_by(|a, b| b.cmp(a));
                days.dedup();
                json!({"month": month, "days": days})
            })
            .collect();
        json_answer(200, &json!({"months": months, "pages": pages, "others": others}))
    }

    /// The page of a day in a diary, made when there is none.
    fn day(&mut self, section: i64, day: &str) -> Answer {
        let Some((book, _)) = self.section(section).filter(|(b, _)| b.diary) else {
            return err(404, "not_found", "No such diary");
        };
        let read_only = book.read_only;
        if split_day(day).is_none_or(|d| d.day != day) {
            return err(400, "bad_day", "Not a day");
        }
        if let Some(status) = self.refused_days.get(day) {
            return err(*status, "refused", "Refused");
        }
        let there = |p: &Page| p.section == section && split_day(&p.title).is_some_and(|d| d.day == day);
        if let Some((id, _)) = self.pages.iter().find(|(_, p)| there(p)) {
            return json_answer(200, &json!({"id": id, "made": false}));
        }
        if read_only {
            return err(403, "forbidden", "You may only read this");
        }
        let id = self.add_page(section, day, doc(vec![para("")]));
        json_answer(200, &json!({"id": id, "made": true}))
    }

    /// A diary for the tests' world: `{"name", "readOnly", "pages":
    /// [[title, text], ...]}`, the pages in its section Days. Answers the
    /// section.
    fn add_diary(&mut self, body: &Value) -> Answer {
        self.next += 2;
        let (id, section) = (self.next - 1, self.next);
        self.books.push(Book {
            id,
            name: body["name"].as_str().unwrap_or("Diary").into(),
            sections: vec![Section { id: section, name: "Days".into(), color: String::new() }],
            diary: true,
            read_only: body["readOnly"] == true,
            ..Book::default()
        });
        for p in body["pages"].as_array().into_iter().flatten() {
            self.add_page(section, p[0].as_str().unwrap_or(""), doc(vec![para(p[1].as_str().unwrap_or(""))]));
        }
        json_answer(200, &json!({"section": section}))
    }

    /// The list budget's world: `count` more pages in a section of their
    /// own (Archive, in Work), a minute apart.
    fn many(&mut self, count: i64) -> Answer {
        self.next += 1;
        let section = self.next;
        if let Some(b) = self.books.iter_mut().find(|b| b.name == "Work") {
            b.sections.push(Section { id: section, name: "Archive".into(), color: String::new() });
        }
        let now = now_ms();
        for i in 0..count {
            let t = now - (i + 100) * MIN;
            self.pages.insert(
                format!("p-many-{i:05}"),
                Page {
                    section,
                    title: format!("Archived note {i}"),
                    doc: doc(vec![para("Kept for later reference, with a few words of text.")]),
                    created: t,
                    updated: t,
                    version: 1,
                    ystate: None,
                    yseq: 0,
                    updates: Vec::new(),
                    last: 0,
                    own: Vec::new(),
                },
            );
        }
        json_answer(200, &json!({"section": section}))
    }

    /// Another person typing on the web: `{"page", "append"}` adds a
    /// paragraph at the end of the page as a Yjs update, relayed to the
    /// page's viewers as Hearth relays a browser's.
    fn web_edit(&mut self, body: &Value) -> Answer {
        let id = body["page"].as_str().unwrap_or("").to_string();
        let Some(p) = self.pages.get_mut(&id) else { return err(404, "not_found", "No such page") };
        let y = match &p.ystate {
            Some(s) => YPage::from_state(s).unwrap_or_default(),
            None => {
                let y = YPage::new();
                let d: Node = serde_json::from_value(p.doc.clone()).unwrap_or_else(|_| Node::empty_doc());
                y.seed(&d.normalized());
                p.ystate = Some(y.state());
                y
            }
        };
        for (_, u) in &p.updates {
            let _ = y.apply(u);
        }
        let cur = y.read();
        let mut target = cur.clone();
        target.content.push(Node::elem(
            "paragraph",
            Default::default(),
            vec![Node::text(body["append"].as_str().unwrap_or(""), vec![])],
        ));
        let update = y.reconcile(&cur, &target);
        p.last = p.last.max(p.yseq) + 1;
        let seq = p.last;
        p.updates.push((seq, update.clone()));
        p.doc = serde_json::to_value(&target).unwrap_or(Value::Null);
        self.tell(&id, "", "notes.update", json!({"page": id, "seq": seq, "data": b64(&update)}));
        json_answer(200, &json!({"seq": seq}))
    }
}

/// A notebook's or section's name from a request, as Hearth takes it
/// (trimmed; none when empty or absent).
fn folder_name(body: &Value) -> Option<String> {
    body["name"].as_str().map(str::trim).filter(|n| !n.is_empty() && !n.contains('/')).map(String::from)
}

/// Hearth's answer to a name already taken.
fn exists() -> Answer {
    err(409, "exists", "Something with this name is already there")
}

/// Hearth's answer to words that can be no tag.
fn bad_tag() -> Answer {
    err(400, "bad_tag", "A tag has letters, digits, - _ and /, and is not a number alone")
}

/// The tag `from`, and those under it, named `to` in a document's text
/// (the stand-in's pages have none in code). Answers whether it was there.
fn rename_in(n: &mut Node, from: &str, to: &str) -> bool {
    let text = n.text.clone().unwrap_or_default();
    let mut changed = false;
    for (at, t) in tags::in_text(&text).collect::<Vec<_>>().into_iter().rev() {
        if let (Some(rest), Some(now)) = (tags::under(t, from), n.text.as_mut()) {
            now.replace_range(at + 1..at + 1 + t.len(), &format!("{to}{rest}"));
            changed = true;
        }
    }
    n.content.iter_mut().fold(changed, |found, c| rename_in(c, from, to) || found)
}

/// Hearth's answer with no body.
fn empty() -> Answer {
    json_answer(204, &Value::Null)
}

/// Moves `items[at]` to just after the item with id `after` (0: first),
/// as Hearth's `after` does; 404 when `after` is not a sibling.
fn place_after<T>(items: &mut Vec<T>, id_of: impl Fn(&T) -> i64, at: usize, after: i64) -> Result<(), Answer> {
    let item = items.remove(at);
    let to = if after == 0 {
        0
    } else {
        match items.iter().position(|t| id_of(t) == after) {
            Some(i) => i + 1,
            None => {
                items.insert(at, item);
                return Err(err(404, "not_found", "No such notebook or section"));
            }
        }
    };
    items.insert(to, item);
    Ok(())
}

fn err(status: u16, code: &str, message: &str) -> Answer {
    json_answer(status, &json!({"status": status, "code": code, "message": message}))
}

fn plain(doc: &Value) -> String {
    serde_json::from_value::<Node>(doc.clone()).map(|n| n.plain_text()).unwrap_or_default()
}

fn b64(b: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(b)
}

fn unb64(s: &str) -> Vec<u8> {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.decode(s).unwrap_or_default()
}

/// A stored file's etag: from its bytes, so every write changes it.
fn file_etag(bytes: &[u8]) -> String {
    let h = bytes.iter().fold(0xcbf29ce484222325u64, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x100000001b3));
    format!("n{h:016x}")
}
