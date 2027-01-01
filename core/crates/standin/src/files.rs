//! The stand-in's file tree: Files' operations as the apps call them, on
//! fixed data that tests may change (and `POST /standin/reset` restores).
//!
//! Contents are made on the fly from a file's id and size (a repeating
//! pattern), so a 64 MiB file costs no memory until it is replaced by an
//! upload. Listings carry a validator (a hash of what the listing shows)
//! and answer 304 to it, as Hearth does.

use super::{Answer, json_answer, png, shares::Shares};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::io::Read;
use tiny_http::{Header, Method, Response};

/// One file or folder.
#[derive(Clone)]
pub(crate) struct Node {
    pub(crate) id: i64,
    pub(crate) is_dir: bool,
    pub(crate) size: i64,
    /// Fixed dates (screenshots stay the same run to run), or the time of
    /// an upload.
    pub(crate) mtime: String,
    /// Bumped on every content change.
    pub(crate) version: u64,
    pub(crate) favourite: bool,
    /// Bytes uploaded; None: the pattern of `id` and `size`.
    pub(crate) bytes: Option<Vec<u8>>,
}

/// One deleted file or folder as the trash keeps it: where it was and
/// every node that went with it (itself first).
struct Trashed {
    id: i64,
    path: String,
    nodes: Vec<(String, Node)>,
}

/// The tree, the uploads under way and the shares.
#[derive(Default)]
pub(crate) struct Tree {
    pub(crate) nodes: BTreeMap<String, Node>,
    uploads: HashMap<String, crate::keep::Upload>,
    pub(crate) shares: Shares,
    next_id: i64,
    /// What was deleted, oldest first (Hearth's trash).
    trash: Vec<Trashed>,
    /// Signing a PDF oneself (signing.rs).
    pub(crate) signing: crate::signing::Signing,
}

/// The size of the large file for the transfer budgets.
const FILM: i64 = 64 << 20;
/// The long PDF's pages (enough to turn through for a while).
const LONG_READ_PAGES: usize = 60;

impl Tree {
    /// With the chunked uploads a run before this one left under way.
    pub(crate) fn with_uploads(mut self, uploads: HashMap<String, crate::keep::Upload>) -> Tree {
        self.uploads = uploads;
        self
    }

    /// The tree every run starts from.
    pub(crate) fn fixed() -> Tree {
        let mut t = Tree { next_id: 100_000, shares: Shares::fixed(), ..Tree::default() };
        let mut add = |path: &str, dir: bool, size: i64, n: i64| {
            let node = Node {
                id: n,
                is_dir: dir,
                size,
                mtime: format!("2026-11-{:02}T09:30:00Z", 1 + n % 27),
                version: 0,
                favourite: n % 7 == 0,
                bytes: None,
            };
            t.nodes.insert(path.to_string(), node);
        };
        add("/", true, 0, 1);
        add("/Documents", true, 4_200_000, 2);
        add("/Photos", true, 182_000_000, 3);
        add("/Notes", true, 12_000, 4);
        add("/Big", true, 10_000, 5);
        add("/Budget 2026.xlsx", false, 48_213, 6);
        add("/Reading list.pdf", false, 1_204_311, 7);
        add("/Welcome.txt", false, 1_024, 8);
        add("/Documents/Letters", true, 80_000, 10);
        add("/Documents/Contract.pdf", false, 230_114, 11);
        add("/Documents/Film.mp4", false, FILM, 12);
        // A real PDF (pages, an outline, a form) for the PDF screens.
        let form = hearth_core_pdf::corpus::sample();
        add("/Documents/Harbour form.pdf", false, form.len() as i64, 13);
        // A long one for the PDF screens' page-turn budget.
        let long = hearth_core_pdf::corpus::text(LONG_READ_PAGES);
        add("/Documents/Long read.pdf", false, long.len() as i64, 14);
        // A turned page (/Rotate 90): where drawing and the engine's places
        // most easily disagree.
        let turned = hearth_core_pdf::corpus::text_with(2, 90);
        add("/Documents/Turned.pdf", false, turned.len() as i64, 15);
        // A form locked against changes (encrypted, /P -1052) that allows
        // filling and signing its signature field: signing goes into the
        // field (signing.rs, sign_field), never onto the page.
        let locked = hearth_core_pdf::corpus::locked_form();
        add("/Documents/Locked form.pdf", false, locked.len() as i64, 16);
        // The Library's files (reader.rs): real bytes, opened by the apps' readers.
        add("/Documents/Books", true, 0, crate::reader::EPUB_ID - 1);
        let books = [
            (crate::reader::EPUB_PATH, crate::reader::EPUB_ID, crate::reader::epub()),
            (crate::reader::PDF_PATH, crate::reader::PDF_ID, crate::reader::pdf()),
        ];
        for (path, id, bytes) in &books {
            add(path, false, bytes.len() as i64, *id);
        }
        for i in 0..24 {
            add(&format!("/Photos/IMG_{:04}.jpg", 1000 + i), false, 3_100_000 + i, 20 + i);
        }
        // A folder of 1,000 entries for the File Provider's budget, out of
        // the tree the apps show (its parent is no entry of any listing).
        add("/.probe/Thousand", true, 1_000, 90_000);
        for i in 0..1_000 {
            add(&format!("/.probe/Thousand/file {i:04}.txt"), false, i, 90_001 + i);
        }
        for i in 0..10_000 {
            let dir = i % 10 == 0;
            let name = if dir { format!("/Big/folder {i:05}") } else { format!("/Big/file {i:05}.txt") };
            add(&name, dir, i, 100 + i);
        }
        t.nodes.get_mut("/Documents/Harbour form.pdf").expect("added above").bytes = Some(form);
        t.nodes.get_mut("/Documents/Long read.pdf").expect("added above").bytes = Some(long);
        t.nodes.get_mut("/Documents/Turned.pdf").expect("added above").bytes = Some(turned);
        t.nodes.get_mut("/Documents/Locked form.pdf").expect("added above").bytes = Some(locked);
        for (path, _, bytes) in books {
            if let Some(n) = t.nodes.get_mut(path) {
                n.bytes = Some(bytes);
            }
        }
        t
    }

    /// Hearth's FileItem for a node.
    pub(crate) fn item(&self, path: &str, n: &Node) -> Value {
        let name = if path == "/" { "" } else { path.rsplit('/').next().unwrap_or("") };
        let shared = self.shares.mark(n.id);
        json!({
            "id": n.id, "path": path, "name": name, "isDir": n.is_dir, "size": n.size, "mtime": n.mtime,
            "etag": format!("e{}-{}", n.id, n.version), "mime": mime(name, n.is_dir), "permissions": self.shares.perms(path),
            "favourite": n.favourite, "tags": [], "comments": 0, "preview": !n.is_dir && has_preview(name),
            "shared": shared
        })
    }

    fn children(&self, dir: &str) -> Vec<(String, Node)> {
        let prefix = if dir == "/" { "/".to_string() } else { format!("{dir}/") };
        self.nodes
            .range(prefix.clone()..)
            .take_while(|(p, _)| p.starts_with(&prefix))
            .filter(|(p, _)| !p[prefix.len()..].contains('/') && p.len() > prefix.len())
            .map(|(p, n)| (p.clone(), n.clone()))
            .collect()
    }

    /// Files' routes; None when the request is not one of them.
    pub(crate) fn route(
        &mut self,
        m: &Method,
        url: &url::Url,
        headers: &[(String, String)],
        body: Vec<u8>,
    ) -> Option<Answer> {
        let path = url.path().strip_prefix("/api/v1")?;
        let q: HashMap<String, String> = url.query_pairs().into_owned().collect();
        let header = |name: &str| headers.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone());
        let json_body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        let qpath = || normal(q.get("path").map(String::as_str).unwrap_or("/"));
        let parts: Vec<&str> = path.split('/').collect();
        Some(match (m, path) {
            (Method::Get, "/files/list") => self.list(&qpath(), header("if-none-match")),
            (Method::Get, "/files/stat") => match self.nodes.get(&qpath()) {
                Some(n) => json_answer(200, &self.item(&qpath(), n)),
                None => not_found(),
            },
            (Method::Get, _) if parts.len() == 4 && parts[2] == "by-id" => {
                let id: i64 = parts[3].parse().unwrap_or(0);
                match self.nodes.iter().find(|(_, n)| n.id == id) {
                    Some((p, n)) => json_answer(200, &self.item(p, n)),
                    None => not_found(),
                }
            }
            (Method::Post, "/files/folder") => {
                let p = normal(json_body["path"].as_str().unwrap_or(""));
                if self.nodes.contains_key(&p) {
                    return Some(problem(409, "exists", "A file or folder of that name exists"));
                }
                if !self.nodes.contains_key(&parent(&p)) {
                    return Some(not_found());
                }
                let n = self.new_node(true, 0, None);
                self.nodes.insert(p.clone(), n.clone());
                json_answer(201, &self.item(&p, &n))
            }
            (Method::Post, "/files/move") => {
                let (from, to) =
                    (normal(json_body["from"].as_str().unwrap_or("")), normal(json_body["to"].as_str().unwrap_or("")));
                if !self.nodes.contains_key(&from) {
                    return Some(not_found());
                }
                if self.nodes.contains_key(&to) {
                    return Some(problem(409, "exists", "A file or folder of that name exists"));
                }
                let moving: Vec<String> =
                    self.nodes.keys().filter(|p| **p == from || p.starts_with(&format!("{from}/"))).cloned().collect();
                for p in moving {
                    let n = self.nodes.remove(&p).unwrap();
                    self.nodes.insert(format!("{to}{}", &p[from.len()..]), n);
                }
                json_answer(200, &self.item(&to, &self.nodes[&to].clone()))
            }
            (Method::Delete, "/files") => {
                let p = qpath();
                if !self.nodes.contains_key(&p) || p == "/" {
                    return Some(not_found());
                }
                // To the trash, with everything under it, as Hearth does.
                let under = format!("{p}/");
                let gone: Vec<String> =
                    self.nodes.keys().filter(|k| **k == p || k.starts_with(&under)).cloned().collect();
                let nodes: Vec<(String, Node)> =
                    gone.into_iter().filter_map(|k| self.nodes.remove(&k).map(|n| (k, n))).collect();
                self.next_id += 1;
                self.trash.push(Trashed { id: self.next_id, path: p, nodes });
                json_answer(204, &Value::Null)
            }
            (Method::Post, "/files/copy") => {
                let (from, to) =
                    (normal(json_body["from"].as_str().unwrap_or("")), normal(json_body["to"].as_str().unwrap_or("")));
                if !self.nodes.contains_key(&from) || !self.nodes.contains_key(&parent(&to)) {
                    return Some(not_found());
                }
                if self.nodes.contains_key(&to) {
                    return Some(problem(409, "exists", "A file or folder of that name exists"));
                }
                // Each copy is a node of its own (a new id). Bytes that
                // were uploaded are copied; a file still made from its
                // id's pattern gets its own id's pattern.
                let under = format!("{from}/");
                let copying: Vec<(String, Node)> = self
                    .nodes
                    .iter()
                    .filter(|(p, _)| **p == from || p.starts_with(&under))
                    .map(|(p, n)| (p.clone(), n.clone()))
                    .collect();
                for (p, n) in copying {
                    let copy = self.new_node(n.is_dir, n.size, n.bytes);
                    self.nodes.insert(format!("{to}{}", &p[from.len()..]), copy);
                }
                json_answer(200, &self.item(&to, &self.nodes[&to].clone()))
            }
            (Method::Get, "/trash") => {
                let items: Vec<Value> = self
                    .trash
                    .iter()
                    .rev()
                    .filter_map(|t| {
                        let n = &t.nodes.first()?.1;
                        Some(json!({
                            "id": t.id, "name": t.path.rsplit('/').next().unwrap_or(""), "originalPath": t.path,
                            "isDir": n.is_dir, "size": n.size, "deletedAt": "2026-12-01T10:00:00Z",
                            "mime": mime(&t.path, n.is_dir)
                        }))
                    })
                    .collect();
                json_answer(200, &json!({"items": items}))
            }
            (Method::Delete, "/trash") => {
                self.trash.clear();
                json_answer(204, &Value::Null)
            }
            (Method::Post, _) if parts.len() == 4 && parts[1] == "trash" && parts[3] == "restore" => {
                let id: i64 = parts[2].parse().unwrap_or(0);
                let Some(i) = self.trash.iter().position(|t| t.id == id) else { return Some(not_found()) };
                if self.nodes.contains_key(&self.trash[i].path) {
                    return Some(problem(409, "exists", "A file or folder of that name exists"));
                }
                let t = self.trash.remove(i);
                for (p, n) in t.nodes {
                    self.nodes.insert(p, n);
                }
                json_answer(200, &self.item(&t.path, &self.nodes[&t.path].clone()))
            }
            (Method::Delete, _) if parts.len() == 3 && parts[1] == "trash" => {
                let id: i64 = parts[2].parse().unwrap_or(0);
                let Some(i) = self.trash.iter().position(|t| t.id == id) else { return Some(not_found()) };
                self.trash.remove(i);
                json_answer(204, &Value::Null)
            }
            (Method::Put, "/files/favourite") => {
                let p = normal(json_body["path"].as_str().unwrap_or(""));
                match self.nodes.get_mut(&p) {
                    Some(n) => {
                        n.favourite = json_body["on"].as_bool().unwrap_or(false);
                        json_answer(204, &Value::Null)
                    }
                    None => not_found(),
                }
            }
            (Method::Get, "/files/favourites") => self.items(|_, n| n.favourite, usize::MAX),
            (Method::Get, "/files/recent") => {
                let mut all: Vec<(String, Node)> = self
                    .nodes
                    .iter()
                    .filter(|(p, n)| !n.is_dir && !p.starts_with("/Big/") && !p.starts_with("/.probe/"))
                    .map(|(p, n)| (p.clone(), n.clone()))
                    .collect();
                all.sort_by(|a, b| b.1.mtime.cmp(&a.1.mtime).then(a.0.cmp(&b.0)));
                let items: Vec<Value> = all.iter().take(20).map(|(p, n)| self.item(p, n)).collect();
                json_answer(200, &json!({"items": items}))
            }
            (Method::Get, "/files/search") => {
                let needle = q.get("q").map(|s| s.to_lowercase()).unwrap_or_default();
                self.items(
                    |p, _| p.rsplit('/').next().unwrap_or("").to_lowercase().contains(&needle) && !needle.is_empty(),
                    100,
                )
            }
            (Method::Get, "/files/content") => self.content(&qpath(), header("range")),
            (Method::Put, "/files/content") => {
                let overwrite = q.get("overwrite").is_none_or(|v| v == "true");
                self.write(&qpath(), body, header("if-match"), overwrite)
            }
            (Method::Get, "/files/preview") => {
                let px: u32 = q.get("w").and_then(|w| w.parse().ok()).unwrap_or(256).clamp(16, 512);
                match self.nodes.get(&qpath()) {
                    Some(n) if !n.is_dir && has_preview(&qpath()) => {
                        // A picture per file (two colours from its id), a
                        // page for documents.
                        let img = if mime(&qpath(), false) == "application/pdf" {
                            png::page(px, px)
                        } else {
                            let c = (n.id * 47 % 200) as u8;
                            png::picture(
                                px,
                                px,
                                [60 + c / 2, 120 + c / 4, 180 - c / 3],
                                [230 - c / 3, 150 + c / 5, 90 + c / 2],
                            )
                        };
                        let len = img.len();
                        Response::new(
                            200.into(),
                            vec![Header::from_bytes("Content-Type", "image/png").unwrap()],
                            Box::new(std::io::Cursor::new(img)) as Box<dyn Read + Send>,
                            Some(len),
                            None,
                        )
                    }
                    Some(_) => problem(404, "no_preview", "No preview"),
                    None => not_found(),
                }
            }
            (Method::Post, "/files/uploads") => {
                let id = json_body["id"].as_str().unwrap_or("").to_string();
                let dest = normal(json_body["path"].as_str().unwrap_or(""));
                self.uploads.insert(id.clone(), (dest.clone(), BTreeMap::new()));
                crate::keep::upload_started(&id, &dest);
                json_answer(
                    201,
                    &json!({"id": id, "path": dest, "size": json_body["size"], "chunks": [], "created": "2026-11-28T10:00:00Z"}),
                )
            }
            (Method::Put, _) if parts.len() == 5 && parts[2] == "uploads" => {
                let n: i64 = parts[4].parse().unwrap_or(0);
                match self.uploads.get_mut(parts[3]) {
                    Some(up) => {
                        crate::keep::chunk_kept(parts[3], n, &body);
                        up.1.insert(n, body);
                        json_answer(204, &Value::Null)
                    }
                    None => not_found(),
                }
            }
            (Method::Get, _) if parts.len() == 4 && parts[2] == "uploads" => match self.uploads.get(parts[3]) {
                Some((dest, chunks)) => {
                    let list: Vec<Value> = chunks.iter().map(|(n, b)| json!({"n": n, "size": b.len()})).collect();
                    json_answer(200, &json!({"id": parts[3], "path": dest, "size": -1, "chunks": list, "created": ""}))
                }
                None => not_found(),
            },
            (Method::Post, _) if parts.len() == 5 && parts[2] == "uploads" && parts[4] == "finish" => {
                let Some((dest, chunks)) = self.uploads.get(parts[3]).cloned() else { return Some(not_found()) };
                let dest = json_body["path"].as_str().map(normal).unwrap_or(dest);
                let bytes: Vec<u8> = chunks.into_values().collect::<Vec<_>>().concat();
                let overwrite = json_body["overwrite"].as_bool().unwrap_or(false);
                let answer = self.write(&dest, bytes, header("if-match"), overwrite);
                if answer.status_code().0 == 200 {
                    self.uploads.remove(parts[3]);
                    crate::keep::upload_ended(parts[3]);
                }
                answer
            }
            (Method::Delete, _) if parts.len() == 4 && parts[2] == "uploads" => {
                self.uploads.remove(parts[3]);
                crate::keep::upload_ended(parts[3]);
                json_answer(204, &Value::Null)
            }
            _ if path.starts_with("/shares") => return self.share_route(m, path, &q, &json_body),
            _ => return None,
        })
    }

    fn list(&self, dir: &str, if_none_match: Option<String>) -> Answer {
        let Some(folder) = self.nodes.get(dir) else { return problem(404, "not_found", "No such folder") };
        if !folder.is_dir {
            return problem(409, "not_folder", "Not a folder");
        }
        let kids: Vec<Value> = self.children(dir).iter().map(|(p, n)| self.item(p, n)).collect();
        let folder = self.item(dir, folder);
        let validator = format!("\"l{:016x}\"", fnv(json!([folder, kids]).to_string().as_bytes()));
        if if_none_match.as_deref() == Some(validator.as_str()) {
            return json_answer(304, &Value::Null);
        }
        let out =
            json!({"folder": folder, "children": kids, "quota": {"used": 187_000_000, "limit": 10_000_000_000i64}});
        json_answer(200, &out).with_header(Header::from_bytes("ETag", validator).unwrap())
    }

    fn items(&self, keep: impl Fn(&str, &Node) -> bool, limit: usize) -> Answer {
        let items: Vec<Value> = self
            .nodes
            .iter()
            .filter(|(p, n)| *p != "/" && !p.starts_with("/.probe/") && keep(p, n))
            .take(limit)
            .map(|(p, n)| self.item(p, n))
            .collect();
        json_answer(200, &json!({"items": items}))
    }

    fn content(&self, p: &str, range: Option<String>) -> Answer {
        let Some(n) = self.nodes.get(p) else { return not_found() };
        if n.is_dir {
            return problem(409, "is_dir", "A folder");
        }
        // `bytes=FROM-` or `bytes=FROM-TO` (inclusive), as Hearth reads
        // them; anything else, or past the end, is the whole file.
        let size = n.size as u64;
        let asked = range.as_deref().and_then(|r| {
            let (a, b) = r.strip_prefix("bytes=")?.split_once('-')?;
            let from: u64 = a.parse().ok()?;
            let to: u64 = if b.is_empty() { size - 1 } else { b.parse::<u64>().ok()?.min(size - 1) };
            (from <= to && from < size).then_some((from, to))
        });
        let partial = asked.is_some();
        let (from, to) = asked.unwrap_or((0, size.saturating_sub(1)));
        let len = if size == 0 { 0 } else { to + 1 - from };
        let reader: Box<dyn Read + Send> = match &n.bytes {
            Some(b) => Box::new(std::io::Cursor::new(b[from as usize..(from + len) as usize].to_vec())),
            None => Box::new(Pattern::new(n.id as u64, from, from + len)),
        };
        let mut h = vec![
            Header::from_bytes("Content-Type", mime(p, false)).unwrap(),
            Header::from_bytes("ETag", format!("\"e{}-{}\"", n.id, n.version)).unwrap(),
        ];
        if partial {
            h.push(Header::from_bytes("Content-Range", format!("bytes {from}-{to}/{size}")).unwrap());
        }
        Response::new(if partial { 206.into() } else { 200.into() }, h, reader, Some(len as usize), None)
    }

    /// A whole file written (a PUT, or a chunked upload's finish), with
    /// Hearth's conditions.
    fn write(&mut self, p: &str, bytes: Vec<u8>, if_match: Option<String>, overwrite: bool) -> Answer {
        let existing = self.nodes.get(p).cloned();
        if let Some(want) = if_match {
            let have = existing.as_ref().map(|n| format!("e{}-{}", n.id, n.version));
            if have.as_deref() != Some(want.trim_matches('"')) {
                return problem(412, "changed", "The file changed meanwhile");
            }
        } else if existing.is_some() && !overwrite {
            return problem(409, "exists", "A file of that name exists");
        }
        if !self.nodes.get(&parent(p)).is_some_and(|n| n.is_dir) {
            return not_found();
        }
        let size = bytes.len() as i64;
        let node = match existing {
            Some(mut n) => {
                n.version += 1;
                n.size = size;
                n.bytes = Some(bytes);
                n.mtime = "2026-11-28T12:00:00Z".into();
                n
            }
            None => {
                let mut n = self.new_node(false, size, Some(bytes));
                n.mtime = "2026-11-28T12:00:00Z".into();
                n
            }
        };
        self.nodes.insert(p.to_string(), node.clone());
        json_answer(200, &self.item(p, &node))
    }

    /// A file written by the stand-in itself (what a confirmed Copilot
    /// proposal makes), over one of the same path.
    pub(crate) fn put(&mut self, p: &str, bytes: Vec<u8>) {
        let _ = self.write(p, bytes, None, true);
    }

    pub(crate) fn new_node(&mut self, is_dir: bool, size: i64, bytes: Option<Vec<u8>>) -> Node {
        self.next_id += 1;
        Node {
            id: self.next_id,
            is_dir,
            size,
            mtime: "2026-11-28T12:00:00Z".into(),
            version: 0,
            favourite: false,
            bytes,
        }
    }
}

/// A file's made-up content: byte i is a function of its id and i,
/// repeating every 251 bytes, so it is served by copying one 251-byte
/// period (a byte-by-byte loop held the transfer budgets down on a
/// device's CPU).
struct Pattern {
    period: [u8; 251],
    at: u64,
    end: u64,
}

impl Pattern {
    fn new(id: u64, at: u64, end: u64) -> Self {
        let mut period = [0u8; 251];
        for (x, b) in period.iter_mut().enumerate() {
            *b = ((x as u64).wrapping_mul(31).wrapping_add(id) % 251) as u8;
        }
        Pattern { period, at, end }
    }
}

impl Read for Pattern {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = buf.len().min((self.end - self.at) as usize);
        let mut done = 0;
        while done < n {
            let off = ((self.at + done as u64) % 251) as usize;
            let take = (251 - off).min(n - done);
            buf[done..done + take].copy_from_slice(&self.period[off..off + take]);
            done += take;
        }
        self.at += n as u64;
        Ok(n)
    }
}

pub(crate) fn normal(p: &str) -> String {
    let t = p.trim_end_matches('/');
    if t.is_empty() {
        "/".into()
    } else if t.starts_with('/') {
        t.into()
    } else {
        format!("/{t}")
    }
}

pub(crate) fn parent(p: &str) -> String {
    match p.rfind('/') {
        Some(0) | None => "/".into(),
        Some(i) => p[..i].into(),
    }
}

pub(crate) fn mime(name: &str, dir: bool) -> &'static str {
    let lower = name.to_lowercase();
    if dir {
        "httpd/unix-directory"
    } else if lower.ends_with(".pdf") {
        "application/pdf"
    } else if lower.ends_with(".epub") {
        "application/epub+zip"
    } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        "image/jpeg"
    } else if lower.ends_with(".png") {
        "image/png"
    } else if lower.ends_with(".svg") {
        "image/svg+xml"
    } else if lower.ends_with(".mp4") {
        "video/mp4"
    } else if lower.ends_with(".xlsx") {
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
    } else if lower.ends_with(".docx") {
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
    } else if lower.ends_with(".pptx") {
        "application/vnd.openxmlformats-officedocument.presentationml.presentation"
    } else {
        "text/plain"
    }
}

fn has_preview(name: &str) -> bool {
    // An SVG is drawn from its own bytes (the stand-in makes no previews of
    // drawings, as it has no picture engine).
    let m = mime(name, false);
    (m.starts_with("image/") && m != "image/svg+xml")
        || m == "application/pdf"
        || m == "application/epub+zip"
        || m.starts_with("video/")
}

pub(crate) fn problem(status: u16, code: &str, message: &str) -> Answer {
    json_answer(status, &json!({"status": status, "code": code, "message": message}))
}

fn not_found() -> Answer {
    problem(404, "not_found", "Not found")
}

/// FNV-1a: the validator's hash (a test tool needs no cryptography).
fn fnv(b: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for &x in b {
        h ^= x as u64;
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    h
}
