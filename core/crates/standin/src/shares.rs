//! The stand-in's sharing: one's own shares (made by the apps' tests),
//! two things others share with the demo user (one in their files, one
//! not yet), and whom one can share with.

use super::files::{Node, Tree, normal, problem};
use super::{Answer, json_answer};
use serde_json::{Value, json};
use std::collections::HashMap;
use tiny_http::Method;

/// A share one made.
#[derive(Clone)]
pub(crate) struct Mine {
    id: i64,
    file_id: i64,
    path: String,
    kind: String,
    with_id: i64,
    with_name: String,
    perms: i64,
    password: bool,
    expires: Option<String>,
    limit: i64,
    hide_download: bool,
    label: String,
    /// The addresses the link was mailed to.
    mailed: Vec<String>,
}

/// A share someone made with one.
#[derive(Clone)]
struct Incoming {
    share_id: i64,
    file_id: i64,
    name: String,
    is_dir: bool,
    role: &'static str,
    owner: &'static str,
    placed: Option<String>,
}

/// The shares.
#[derive(Default)]
pub(crate) struct Shares {
    mine: Vec<Mine>,
    incoming: Vec<Incoming>,
    next: i64,
    /// The organisation's rules (`POST /standin/sharing`): no links at all.
    pub(crate) no_links: bool,
    /// Every link needs a password.
    pub(crate) link_password: bool,
    /// A folder the demo user may only view, with all in it.
    pub(crate) view_only: Option<String>,
}

/// People, groups and teams one can share with.
const PEOPLE: &[(i64, &str, &str)] = &[(3, "Ada Lovelace", "ada"), (4, "Grace Hopper", "grace")];
const GROUPS: &[(i64, &str)] = &[(1, "Family")];

impl Shares {
    pub(crate) fn fixed() -> Shares {
        Shares {
            mine: Vec::new(),
            incoming: vec![
                Incoming {
                    share_id: 501,
                    file_id: 9001,
                    name: "Trip plans".into(),
                    is_dir: true,
                    role: "edit",
                    owner: "Ada Lovelace",
                    placed: None,
                },
                Incoming {
                    share_id: 502,
                    file_id: 9002,
                    name: "Recipes.pdf".into(),
                    is_dir: false,
                    role: "view",
                    owner: "Grace Hopper",
                    placed: None,
                },
            ],
            next: 700,
            ..Shares::default()
        }
    }

    /// Boot.sharing.
    pub(crate) fn rules(&self) -> Value {
        json!({"noLinks": self.no_links, "linkPassword": self.link_password})
    }

    /// What the demo user may do with `path`: everything, or only read it.
    pub(crate) fn perms(&self, path: &str) -> i64 {
        let only = self.view_only.as_deref().and_then(|dir| path.strip_prefix(dir));
        if only.is_some_and(|rest| rest.is_empty() || rest.starts_with('/')) { 1 } else { 31 }
    }

    /// FileItem.shared of a file id.
    pub(crate) fn mark(&self, id: i64) -> Value {
        let mine: Vec<&Mine> = self.mine.iter().filter(|s| s.file_id == id).collect();
        if mine.iter().any(|s| s.kind == "link") {
            json!("public")
        } else if !mine.is_empty() {
            json!("people")
        } else {
            Value::Null
        }
    }
}

impl Tree {
    pub(crate) fn share_route(
        &mut self,
        m: &Method,
        path: &str,
        q: &HashMap<String, String>,
        body: &Value,
    ) -> Option<Answer> {
        let parts: Vec<&str> = path.split('/').collect();
        Some(match (m, path) {
            (Method::Get, "/shares") => {
                let p = normal(q.get("path").map(String::as_str).unwrap_or("/"));
                let list: Vec<Value> =
                    self.shares.mine.iter().filter(|s| s.path == p).map(|s| self.share_json(s)).collect();
                json_answer(200, &json!({"shares": list}))
            }
            (Method::Get, "/shares/mine") => {
                let list: Vec<Value> = self.shares.mine.iter().map(|s| self.share_json(s)).collect();
                json_answer(200, &json!({"shares": list}))
            }
            (Method::Get, "/shares/with-me") => {
                let list: Vec<Value> = self
                    .shares
                    .incoming
                    .iter()
                    .map(|s| {
                        json!({"shareId": s.share_id, "fileId": s.file_id, "name": s.name, "isDir": s.is_dir,
                               "mime": super::files::mime(&s.name, s.is_dir), "mtime": "2026-11-20T08:00:00Z",
                               "owner": s.owner.split(' ').next().unwrap().to_lowercase(), "ownerName": s.owner,
                               "path": s.placed, "role": s.role, "sharedAt": "2026-11-21T08:00:00Z",
                               "size": if s.is_dir { 0 } else { 88_000 }, "type": "user"})
                    })
                    .collect();
                json_answer(200, &json!({"shares": list}))
            }
            (Method::Get, "/shares/recipients") => {
                let needle = q.get("q").map(|s| s.to_lowercase()).unwrap_or_default();
                let people: Vec<Value> = PEOPLE
                    .iter()
                    .filter(|(_, n, u)| {
                        !needle.is_empty() && (n.to_lowercase().contains(&needle) || u.contains(&needle))
                    })
                    .map(|(id, n, u)| json!({"id": id, "name": n, "sub": u}))
                    .collect();
                let groups: Vec<Value> = GROUPS
                    .iter()
                    .filter(|(_, n)| !needle.is_empty() && n.to_lowercase().contains(&needle))
                    .map(|(id, n)| json!({"id": id, "name": n}))
                    .collect();
                let mut out = json!({"people": people, "groups": groups, "teams": []});
                if needle.contains('@') && !needle.contains(' ') {
                    out["email"] = json!(needle);
                }
                json_answer(200, &out)
            }
            (Method::Post, "/shares") => {
                let p = normal(body["path"].as_str().unwrap_or(""));
                let Some(node) = self.nodes.get(&p).cloned() else {
                    return Some(problem(404, "not_found", "Not found"));
                };
                let kind = body["type"].as_str().unwrap_or("link").to_string();
                let password = body["password"].as_str().is_some_and(|p| !p.is_empty());
                // As Hearth's orgpolicy refuses them, in its words.
                if kind == "link" && self.shares.no_links {
                    return Some(problem(403, "links_off", "Your organisation does not allow public links"));
                }
                if kind == "link" && self.shares.link_password && !password {
                    let words = "Your organisation requires a password for links";
                    return Some(problem(422, "link_password_required", words));
                }
                let with_id = body["withId"].as_i64().unwrap_or(0);
                let with_name = match kind.as_str() {
                    // Talk's people too (talk.rs): a chat's files are shared
                    // with its members.
                    "user" => PEOPLE
                        .iter()
                        .find(|x| x.0 == with_id)
                        .map(|x| x.1.to_string())
                        .or_else(|| (with_id == 5).then(|| "Cara Diaz".into())),
                    "group" => GROUPS.iter().find(|x| x.0 == with_id).map(|x| x.1.to_string()),
                    "guest" | "email" | "remote" => body["with"].as_str().map(String::from),
                    _ => Some(String::new()),
                };
                let Some(with_name) = with_name else { return Some(problem(422, "invalid", "No such person")) };
                self.shares.next += 1;
                let s = Mine {
                    id: self.shares.next,
                    file_id: node.id,
                    path: p,
                    kind: if kind == "guest" { "user".into() } else { kind },
                    with_id,
                    with_name,
                    perms: body["permissions"].as_i64().unwrap_or(1),
                    password,
                    expires: None,
                    limit: 0,
                    hide_download: false,
                    label: String::new(),
                    mailed: vec![],
                };
                self.shares.mine.push(s.clone());
                json_answer(201, &self.share_json(&s))
            }
            (Method::Patch, _) if parts.len() == 3 => {
                let id: i64 = parts[2].parse().unwrap_or(0);
                let Some(s) = self.shares.mine.iter_mut().find(|s| s.id == id) else {
                    return Some(problem(404, "not_found", "Not found"));
                };
                if let Some(p) = body["permissions"].as_i64() {
                    s.perms = p;
                }
                if let Some(pw) = body["password"].as_str() {
                    s.password = !pw.is_empty();
                }
                if let Some(e) = body["expiresAt"].as_str() {
                    s.expires = (e != "none" && !e.is_empty()).then(|| format!("{e}T23:59:59Z"));
                }
                if let Some(n) = body["downloadLimit"].as_i64() {
                    s.limit = n;
                }
                if let Some(on) = body["hideDownload"].as_bool() {
                    s.hide_download = on;
                }
                if let Some(l) = body["label"].as_str() {
                    s.label = l.into();
                }
                let s = s.clone();
                json_answer(200, &self.share_json(&s))
            }
            (Method::Post, _) if parts.len() == 4 && parts[3] == "mail" => {
                let id: i64 = parts[2].parse().unwrap_or(0);
                let to = body["to"].as_str().unwrap_or("").to_string();
                let Some(s) = self.shares.mine.iter_mut().find(|s| s.id == id && s.kind == "link") else {
                    return Some(problem(404, "not_found", "Not found"));
                };
                if !to.contains('@') {
                    return Some(problem(422, "invalid", "Not a mail address"));
                }
                s.mailed.push(to);
                json_answer(204, &Value::Null)
            }
            (Method::Delete, _) if parts.len() == 3 => {
                let id: i64 = parts[2].parse().unwrap_or(0);
                self.shares.mine.retain(|s| s.id != id);
                json_answer(204, &Value::Null)
            }
            (Method::Post, _) if parts.len() == 4 && parts[3] == "place" => {
                let id: i64 = parts[2].parse().unwrap_or(0);
                let Some(inc) = self.shares.incoming.iter_mut().find(|s| s.share_id == id) else {
                    return Some(problem(404, "not_found", "Not found"));
                };
                let p = format!("/{}", inc.name);
                inc.placed = Some(p.clone());
                let n = Node {
                    id: inc.file_id,
                    is_dir: inc.is_dir,
                    size: if inc.is_dir { 0 } else { 88_000 },
                    mtime: "2026-11-20T08:00:00Z".into(),
                    version: 0,
                    favourite: false,
                    bytes: None,
                };
                self.nodes.insert(p.clone(), n.clone());
                json_answer(200, &self.item(&p, &n))
            }
            _ => return None,
        })
    }

    fn share_json(&self, s: &Mine) -> Value {
        let is_dir = self.nodes.get(&s.path).is_some_and(|n| n.is_dir);
        let link = s.kind == "link";
        json!({"id": s.id, "fileId": s.file_id, "path": s.path, "name": s.path.rsplit('/').next().unwrap_or(""),
               "isDir": is_dir, "type": s.kind, "withId": s.with_id, "withName": s.with_name, "with": s.with_name,
               "permissions": s.perms, "hasPassword": s.password, "expiresAt": s.expires, "hideDownload": s.hide_download,
               "downloadCount": 0, "downloadLimit": (s.limit > 0).then_some(s.limit), "label": s.label, "mailed": s.mailed, "note": "", "mine": true,
               "owner": "demo", "ownerName": "Demo Person", "createdAt": "2026-11-28T10:00:00Z",
               "token": if link { json!(format!("tok{}", s.id)) } else { Value::Null },
               "url": if link { json!(format!("http://standin/s/tok{}", s.id)) } else { Value::Null }})
    }
}
