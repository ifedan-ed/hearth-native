//! The stand-in's Office: what the apps need around Hearth's editor.
//!
//!   - the boot's `office` (Capabilities): on, the usual formats, new
//!     documents in OOXML;
//!   - `POST /api/v1/office/new`: a new document in a folder, its
//!     extension from the kind (or the template), a free name as Hearth
//!     picks one ("Name (2).docx"), blank bytes of the stand-in's own;
//!   - `GET /api/v1/office/templates`: one shared template (Letter, docx);
//!   - the editor's page for `/office/<id>` (editor_page): the file's name
//!     and its text in a box, and Save, which writes the box's text to
//!     that file as the real editor's save does (Hearth's WOPI PutFile,
//!     here `POST /standin/office/save` `{"id", "text"}`), so a test can
//!     check that an open edits Hearth's copy of the file it opened.

use super::files::{Node, Tree, normal, parent, problem};
use super::{Answer, json_answer};
use serde_json::{Value, json};
use tiny_http::Method;

/// What opens in Office on the stand-in (lower case, no dot).
const EXTENSIONS: [&str; 14] =
    ["docx", "doc", "odt", "rtf", "xlsx", "xls", "ods", "csv", "pptx", "ppt", "odp", "dotx", "xltx", "potx"];

/// The boot's `office`: Office on, every extension edited, OOXML.
pub(crate) fn capabilities() -> Value {
    json!({"enabled": true, "extensions": EXTENSIONS, "edit": EXTENSIONS, "format": "ooxml", "prime": false})
}

/// The one shared template.
const LETTER: (i64, &str, &str, &str) = (7, "document", "Letter", "docx");

/// Office's API routes; None when the request is not one of them.
pub(crate) fn route(tree: &mut Tree, m: &Method, path: &str, body: &Value) -> Option<Answer> {
    match (m, path) {
        (Method::Get, "/api/v1/office/templates") => {
            let (id, kind, name, ext) = LETTER;
            Some(json_answer(
                200,
                &json!({"templates": [{"id": id, "kind": kind, "name": name, "ext": ext, "size": 4096}]}),
            ))
        }
        (Method::Post, "/api/v1/office/new") => Some(new_document(tree, body)),
        _ => None,
    }
}

/// A new document, as Hearth's internal/office Create makes it.
fn new_document(tree: &mut Tree, body: &Value) -> Answer {
    let kind = body["kind"].as_str().unwrap_or("");
    let template = body["templateId"].as_i64().unwrap_or(0);
    let ext = match (kind, template) {
        (_, 0) => match kind {
            "document" => "docx",
            "spreadsheet" => "xlsx",
            "presentation" => "pptx",
            _ => return problem(422, "bad_kind", "A new document is a document, spreadsheet or presentation"),
        },
        (k, id) if id == LETTER.0 && k == LETTER.1 => LETTER.3,
        _ => return problem(422, "bad_template", "That template does not exist"),
    };
    let folder = normal(body["folder"].as_str().unwrap_or("/"));
    if !tree.nodes.get(&folder).is_some_and(|n| n.is_dir) {
        return problem(404, "not_found", "No such folder");
    }
    let mut name = body["name"].as_str().unwrap_or("").trim().to_string();
    if name.is_empty() || name.contains('/') {
        return problem(422, "bad_name", "That name cannot be used");
    }
    let suffix = format!(".{ext}");
    if name.to_lowercase().ends_with(&suffix) {
        name.truncate(name.len() - suffix.len());
    }
    let path = free_path(tree, &folder, &name, ext);
    let bytes = format!("{kind} made by the stand-in\n").into_bytes();
    let node = tree.new_node(false, bytes.len() as i64, Some(bytes));
    tree.nodes.insert(path.clone(), node.clone());
    json_answer(201, &tree.item(&path, &node))
}

/// `folder/base.ext`, or "base (2).ext" and on when taken (Hearth's
/// FreeName).
fn free_path(tree: &Tree, folder: &str, base: &str, ext: &str) -> String {
    let at = |name: String| if folder == "/" { format!("/{name}") } else { format!("{folder}/{name}") };
    let mut path = at(format!("{base}.{ext}"));
    let mut n = 2;
    while tree.nodes.contains_key(&path) {
        path = at(format!("{base} ({n}).{ext}"));
        n += 1;
    }
    path
}

/// `POST /standin/office/save` `{"id", "text"}`: the editor's save of the
/// file `id` (its bytes become `text`, its version moves on).
pub(crate) fn save(tree: &mut Tree, body: &Value) -> Answer {
    let id = body["id"].as_i64().unwrap_or(0);
    let text = body["text"].as_str().unwrap_or("").as_bytes().to_vec();
    let Some(node) = tree.nodes.values_mut().find(|n: &&mut Node| n.id == id && !n.is_dir) else {
        return problem(404, "not_found", "No such file");
    };
    node.size = text.len() as i64;
    node.bytes = Some(text);
    node.version += 1;
    json_answer(204, &Value::Null)
}

/// The editor's page for `/office/<id>`: the title and body, or None for
/// another path or an unknown file.
pub(crate) fn editor_page(tree: &Tree, path: &str) -> Option<(String, String)> {
    let id: i64 = path.strip_prefix("/office/")?.parse().ok()?;
    let (p, n) = tree.nodes.iter().find(|(_, n)| n.id == id && !n.is_dir)?;
    let name = p.rsplit('/').next().unwrap_or_default();
    let text = n.bytes.as_deref().map(String::from_utf8_lossy).unwrap_or_default();
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let body = format!(
        "<h2>{name}</h2><small>{folder}</small>\
         <textarea id=doc style='display:block;width:100%;height:40vh;font:inherit'>{text}</textarea>\
         <button id=save onclick=\"fetch('/standin/office/save',{{method:'POST',body:JSON.stringify({{id:{id},text:document.getElementById('doc').value}})}}).then(r=>document.getElementById('saved').textContent=r.ok?'Saved':'Not saved')\">Save</button>\
         <span id=saved></span>",
        name = esc(name),
        folder = esc(&parent(p)),
        text = esc(&text),
    );
    Some((format!("{name} - Office"), body))
}
