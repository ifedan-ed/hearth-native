//! Generates the API's types and calls from Hearth's OpenAPI document.
//!
//! Inputs, both in core/api/:
//!   - openapi.json: Hearth's document (GET /api/v1/openapi.json), pinned
//!     by copy; `ci/api-pin.sh` refreshes it from a Hearth checkout or the
//!     live server and the diff is reviewed like code.
//!   - operations.txt: the operation ids the core calls, one per line.
//!     Only these and the schemas they reach are generated, so the core
//!     compiles in seconds rather than carrying 570 operations.
//!
//! A line of operations.txt is `<id>`, `<id> raw` (the answer as
//! serde_json::Value), `<id> stream` (a call whose body or answer is a
//! file's bytes: the generator makes a [`RawRequest`] for it, which the
//! transport or the platform's own background transfer sends) or
//! `<id> both` (the typed call and the RawRequest: a JSON step that a
//! background transfer may send while the app is not running) or `<id>
//! sse` (a typed request answered with server-sent events: the call opens
//! the stream and answers an [`EventStream`]; the schema the document
//! names for the events is generated, and each event's data is its JSON).
//! Header
//! parameters become arguments like query parameters (If-Match,
//! If-None-Match, Range). An operation that lists a 304 answer is
//! conditional: its call answers `Conditional<T>`.
//!
//! Output: `$OUT_DIR/generated.rs`, included by src/generated.rs.
//!
//! Why our own generator rather than a general one (progenitor, typify):
//!   - Forward compatibility. An app stays installed for months while the
//!     server moves on. Every generated type ignores members it does not
//!     know, and every enum of the document becomes a String, so a server
//!     that adds a member or a value never makes an installed app fail to
//!     read an answer. General generators make closed enums.
//!   - Huma's document is OpenAPI 3.1 (type arrays for null); progenitor
//!     reads 3.0 only.
//!   - A server change that removes or renames what the core uses still
//!     breaks the build: the generated name or member is gone and the
//!     core's code no longer compiles, which is the point (plan 2.1).
//!
//! The generator understands the subset of JSON Schema Hearth's document
//! uses (objects, arrays, maps, scalars, $ref, enums, nullable type
//! arrays); anything else becomes serde_json::Value, never a guess.

use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::PathBuf;

fn main() {
    let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../api");
    let doc_path = dir.join("openapi.json");
    let ops_path = dir.join("operations.txt");
    println!("cargo:rerun-if-changed={}", doc_path.display());
    println!("cargo:rerun-if-changed={}", ops_path.display());

    let doc: Value =
        serde_json::from_slice(&std::fs::read(&doc_path).expect("read openapi.json")).expect("openapi.json is JSON");
    // "id" or "id raw": a raw operation answers serde_json::Value, for
    // answers the core hands on whole (a passkey prompt's options go to
    // the platform as JSON; typing them would drop members the generator
    // does not know).
    let lines: Vec<(String, Kind)> = std::fs::read_to_string(&ops_path)
        .expect("read operations.txt")
        .lines()
        .map(|l| l.split('#').next().unwrap().trim().to_string())
        .filter(|l| !l.is_empty())
        .map(|l| {
            let mut parts = l.split_whitespace();
            let id = parts.next().unwrap().to_string();
            let kind = match parts.next() {
                None => Kind::Typed,
                Some("raw") => Kind::Raw,
                Some("stream") => Kind::Stream,
                Some("both") => Kind::Both,
                Some("sse") => Kind::Sse,
                Some(other) => panic!("operations.txt: unknown kind {other:?} for {id}"),
            };
            (id, kind)
        })
        .collect();
    let wanted: Vec<String> = lines.iter().map(|(id, _)| id.clone()).collect();

    let mut g = Gen::new(&doc);
    // Hearth's error shape, which every call's "default" answer is.
    g.queue.push("ApiError".to_string());
    let mut calls = String::new();
    let mut found = BTreeSet::new();
    let paths = doc["paths"].as_object().expect("paths");
    for (path, item) in paths {
        for (method, op) in item.as_object().unwrap() {
            let Some(id) = op["operationId"].as_str() else { continue };
            if !wanted.iter().any(|w| w == id) {
                continue;
            }
            found.insert(id.to_string());
            let kind = lines.iter().find(|(w, _)| w == id).map(|(_, k)| *k).unwrap_or(Kind::Typed);
            if kind == Kind::Both {
                calls.push_str(&g.operation(path, method, op, Kind::Stream));
                calls.push_str(&g.operation(path, method, op, Kind::Typed));
            } else {
                calls.push_str(&g.operation(path, method, op, kind));
            }
        }
    }
    let missing: Vec<_> = wanted.iter().filter(|w| !found.contains(*w)).collect();
    if !missing.is_empty() {
        // The server no longer has an operation the core calls: a build
        // error, as the plan wants, naming what went.
        panic!("operations in operations.txt that Hearth's document lacks: {missing:?}");
    }

    let mut out = String::new();
    out.push_str("// Generated by crates/api/build.rs from api/openapi.json. Do not edit.\n\n");
    out.push_str("/// The schemas of Hearth's API that the core's calls reach.\npub mod types {\n");
    out.push_str("    #![allow(clippy::all, missing_docs)]\n    use serde::{Deserialize, Serialize};\n\n");
    while let Some(name) = g.queue.pop() {
        if g.done.contains(&name) {
            continue;
        }
        g.done.insert(name.clone());
        let schema = g.component(&name).clone();
        g.emit_struct(&name, &schema);
    }
    for s in g.structs.values() {
        out.push_str(s);
    }
    out.push_str("}\n\n");
    out.push_str("#[allow(clippy::all, unused_mut, missing_docs)]\nimpl crate::Client {\n");
    out.push_str(&calls);
    out.push_str("}\n");

    let dest = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("generated.rs");
    std::fs::write(dest, out).expect("write generated.rs");
}

/// How an operation's call is made (operations.txt's second word).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// Typed body and answer, sent by the transport.
    Typed,
    /// The answer as serde_json::Value.
    Raw,
    /// A file's bytes go or come: a RawRequest for whoever sends it.
    Stream,
    /// The typed call, and a RawRequest for the platform to send.
    Both,
    /// A typed request whose answer is an event stream (Copilot's turns).
    Sse,
}

/// The generator's state: the document, the structs written so far and
/// the component schemas still to write.
struct Gen<'a> {
    doc: &'a Value,
    structs: BTreeMap<String, String>,
    queue: Vec<String>,
    done: BTreeSet<String>,
}

impl<'a> Gen<'a> {
    fn new(doc: &'a Value) -> Self {
        Gen { doc, structs: BTreeMap::new(), queue: Vec::new(), done: BTreeSet::new() }
    }

    fn component(&self, name: &str) -> &'a Value {
        let s = &self.doc["components"]["schemas"][name];
        assert!(!s.is_null(), "schema {name} is not in the document");
        s
    }

    /// The Rust type of a schema; `hint` names an inline object's struct.
    fn rust_type(&mut self, s: &Value, hint: &str) -> String {
        if let Some(r) = s.get("$ref").and_then(Value::as_str) {
            let name = r.rsplit('/').next().unwrap().to_string();
            if !self.done.contains(&name) {
                self.queue.push(name.clone());
            }
            return format!("types::{}", rust_ident_type(&name));
        }
        // OpenAPI 3.1: ["string", "null"] is a nullable string.
        let (ty, nullable) = match s.get("type") {
            Some(Value::String(t)) => (Some(t.as_str()), false),
            Some(Value::Array(ts)) => {
                let non_null: Vec<_> = ts.iter().filter_map(Value::as_str).filter(|t| *t != "null").collect();
                (if non_null.len() == 1 { Some(non_null[0]) } else { None }, ts.len() > non_null.len())
            }
            _ => (None, false),
        };
        let inner = match ty {
            // Enums stay Strings: a value the server adds later must not
            // make an installed app fail to read the answer.
            Some("string") => "String".to_string(),
            Some("boolean") => "bool".to_string(),
            Some("integer") => match s.get("format").and_then(Value::as_str) {
                Some("uint64") | Some("uint32") | Some("uint") => "u64".to_string(),
                _ => "i64".to_string(),
            },
            Some("number") => "f64".to_string(),
            Some("array") => {
                let item = s.get("items").cloned().unwrap_or(Value::Null);
                format!("Vec<{}>", self.rust_type(&item, &format!("{hint}Item")))
            }
            Some("object") => self.object_type(s, hint),
            _ => "serde_json::Value".to_string(),
        };
        if nullable { format!("Option<{inner}>") } else { inner }
    }

    fn object_type(&mut self, s: &Value, hint: &str) -> String {
        let has_props = s.get("properties").and_then(Value::as_object).is_some_and(|p| !p.is_empty());
        if has_props {
            let name = rust_ident_type(hint);
            if !self.structs.contains_key(&name) {
                self.emit_struct(hint, s);
            }
            return format!("types::{name}");
        }
        match s.get("additionalProperties") {
            Some(Value::Object(ap)) if !ap.is_empty() => {
                format!(
                    "std::collections::BTreeMap<String, {}>",
                    self.rust_type(&Value::Object(ap.clone()), &format!("{hint}Value"))
                )
            }
            _ => "serde_json::Value".to_string(),
        }
    }

    fn emit_struct(&mut self, name: &str, s: &Value) {
        let tname = rust_ident_type(name);
        // A placeholder first, so a schema that refers to itself ends.
        self.structs.insert(tname.clone(), String::new());
        let empty = Map::new();
        let props = s.get("properties").and_then(Value::as_object).unwrap_or(&empty);
        let required: BTreeSet<&str> = s
            .get("required")
            .and_then(Value::as_array)
            .map(|r| r.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let mut body = String::new();
        let doc = s.get("description").and_then(Value::as_str).unwrap_or("");
        let _ = writeln!(body, "    /// `{name}` of Hearth's API.{}", doc_suffix(doc));
        body.push_str("    #[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]\n");
        let _ = writeln!(body, "    pub struct {tname} {{");
        for (key, ps) in props {
            // Huma's "$schema" link on answers is not data.
            if key.starts_with('$') {
                continue;
            }
            let mut ty = self.rust_type(ps, &format!("{name}{}", pascal(key)));
            if ty == format!("types::{tname}") || ty == format!("Option<types::{tname}>") {
                ty = ty.replace(&format!("types::{tname}"), &format!("Box<types::{tname}>"));
            }
            let field = rust_field(key);
            let fdoc = ps.get("description").and_then(Value::as_str).unwrap_or("");
            let _ = writeln!(body, "        /// `{key}`{}", doc_suffix(fdoc));
            let rename =
                if field.trim_start_matches("r#") != key { format!("rename = \"{key}\", ") } else { String::new() };
            if required.contains(key.as_str()) {
                // Required members still default when absent: an older
                // server that lacks one must not stop the app reading.
                let _ = writeln!(body, "        #[serde({rename}default)]");
                let _ = writeln!(body, "        pub {field}: {ty},");
            } else {
                let opt = if ty.starts_with("Option<") { ty.clone() } else { format!("Option<{ty}>") };
                let _ = writeln!(body, "        #[serde({rename}default, skip_serializing_if = \"Option::is_none\")]");
                let _ = writeln!(body, "        pub {field}: {opt},");
            }
        }
        body.push_str("    }\n\n");
        self.structs.insert(tname, body.replace("types::", "super::types::"));
    }

    /// One call: `pub async fn <id>(&self, path, query and header
    /// params, body)`, or for a stream operation `pub fn <id>_request(..)
    /// -> RawRequest`.
    fn operation(&mut self, path: &str, method: &str, op: &Value, kind: Kind) -> String {
        let id = op["operationId"].as_str().unwrap();
        let fname = rust_field(&id.replace('-', "_"));
        let mut args = String::new();
        let mut url = format!("\"{}\".to_string()", path);
        let mut query = String::new();
        let mut headers = String::new();
        for p in op.get("parameters").and_then(Value::as_array).cloned().unwrap_or_default() {
            let pname = p["name"].as_str().unwrap();
            let arg = rust_field(&pname.replace('-', "_").to_lowercase());
            let required = p.get("required").and_then(Value::as_bool).unwrap_or(false);
            let pty = match p["schema"].get("type").and_then(Value::as_str) {
                Some("integer") => "i64",
                Some("boolean") => "bool",
                _ => "&str",
            };
            match p["in"].as_str() {
                Some("path") => {
                    let _ = write!(args, ", {arg}: {pty}");
                    if path.contains(&format!("{{{pname}...}}")) {
                        // A wildcard (`{path...}`, Go's rest of the path):
                        // each part encoded, the slashes kept.
                        let _ = write!(url, ".replace(\"{{{pname}...}}\", &crate::segments(&{arg}.to_string()))");
                    } else {
                        let _ = write!(url, ".replace(\"{{{pname}}}\", &crate::segment(&{arg}.to_string()))");
                    }
                }
                Some("query") if required => {
                    let _ = write!(args, ", {arg}: {pty}");
                    let _ = writeln!(query, "        query_params.push((\"{pname}\", {arg}.to_string()));");
                }
                Some("query") => {
                    let _ = write!(args, ", {arg}: Option<{pty}>");
                    let _ = writeln!(
                        query,
                        "        if let Some(v) = {arg} {{ query_params.push((\"{pname}\", v.to_string())); }}"
                    );
                }
                // Conditions and ranges: always optional, sent as given.
                Some("header") => {
                    let _ = write!(args, ", {arg}: Option<&str>");
                    let _ = writeln!(
                        headers,
                        "        if let Some(v) = {arg} {{ header_params.push((\"{pname}\", v.to_string())); }}"
                    );
                }
                _ => {}
            }
        }
        let summary = op.get("summary").and_then(Value::as_str).unwrap_or(id);
        let mut s = String::new();
        let _ = writeln!(s, "    /// {summary} (`{} {path}`, operation `{id}`).", method.to_uppercase());
        if kind == Kind::Stream {
            // The bytes are the sender's business; the request is ours.
            let _ = writeln!(s, "    pub fn {fname}_request(&self{args}) -> crate::RawRequest {{");
            let _ = writeln!(s, "        let mut query_params: Vec<(&str, String)> = Vec::new();");
            let _ = writeln!(s, "        let mut header_params: Vec<(&str, String)> = Vec::new();");
            s.push_str(&query);
            s.push_str(&headers);
            let _ = writeln!(s, "        let path = {url};");
            let _ = writeln!(
                s,
                "        self.raw_request(\"{}\", &path, &query_params, &header_params)",
                method.to_uppercase()
            );
            s.push_str("    }\n\n");
            return s.replace("types::", "crate::types::");
        }
        let mut body_expr = "None".to_string();
        if let Some(rb) = op.get("requestBody")
            && let Some(sc) = rb["content"].get("application/json").map(|c| &c["schema"])
        {
            let ty = self.rust_type(sc, &format!("{}Body", pascal(id)));
            let _ = write!(args, ", body: &{}", ty);
            body_expr = "Some(serde_json::to_value(body).map_err(crate::Error::encode)?)".to_string();
        }
        if kind == Kind::Sse {
            // The events' schema, generated so the caller reads each
            // event's data with it; the call itself answers the stream.
            let events = op["responses"]["200"]["content"]["text/event-stream"]["schema"].clone();
            assert!(!events.is_null(), "{id}: an sse operation names no text/event-stream schema");
            self.rust_type(&events, &format!("{}Event", pascal(id)));
            let _ = writeln!(s, "    pub async fn {fname}(&self{args}) -> Result<crate::EventStream, crate::Error> {{");
            let _ = writeln!(s, "        let mut query_params: Vec<(&str, String)> = Vec::new();");
            let _ = writeln!(s, "        let mut header_params: Vec<(&str, String)> = Vec::new();");
            s.push_str(&query);
            s.push_str(&headers);
            let _ = writeln!(s, "        let path = {url};");
            let _ = writeln!(s, "        let body: Option<serde_json::Value> = {body_expr};");
            let _ = writeln!(
                s,
                "        self.open_stream(reqwest::Method::{}, &path, &query_params, &header_params, body).await",
                method.to_uppercase()
            );
            s.push_str("    }\n\n");
            return s.replace("types::", "crate::types::");
        }
        // The answer: the first 2xx with a JSON body, or none.
        let mut ret = "()".to_string();
        let conditional = op["responses"].get("304").is_some();
        if kind == Kind::Raw {
            ret = "serde_json::Value".to_string();
        } else if let Some(rs) = op["responses"].as_object() {
            for (code, r) in rs {
                if !code.starts_with('2') {
                    continue;
                }
                if let Some(sc) = r.get("content").and_then(|c| c.get("application/json")).map(|c| &c["schema"]) {
                    ret = self.rust_type(sc, &format!("{}Output", pascal(id)));
                    break;
                }
            }
        }
        let (ret, via) =
            if conditional { (format!("crate::Conditional<{ret}>"), "call_conditional") } else { (ret, "call") };
        let _ = writeln!(s, "    pub async fn {fname}(&self{args}) -> Result<{}, crate::Error> {{", ret);
        let _ = writeln!(s, "        let mut query_params: Vec<(&str, String)> = Vec::new();");
        let _ = writeln!(s, "        let mut header_params: Vec<(&str, String)> = Vec::new();");
        s.push_str(&query);
        s.push_str(&headers);
        let _ = writeln!(s, "        let path = {url};");
        let _ = writeln!(s, "        let body: Option<serde_json::Value> = {body_expr};");
        let _ = writeln!(
            s,
            "        self.{via}(reqwest::Method::{}, &path, &query_params, &header_params, body).await",
            method.to_uppercase()
        );
        s.push_str("    }\n\n");
        s.replace("types::", "crate::types::")
    }
}

fn doc_suffix(d: &str) -> String {
    if d.is_empty() { String::new() } else { format!(": {}", d.replace('\n', " ")) }
}

fn pascal(s: &str) -> String {
    let mut out = String::new();
    let mut up = true;
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            if up {
                out.extend(c.to_uppercase())
            } else {
                out.push(c)
            }
            up = false;
        } else {
            up = true;
        }
    }
    out
}

fn rust_ident_type(s: &str) -> String {
    let p = pascal(s);
    if p.chars().next().is_some_and(|c| c.is_ascii_digit()) { format!("T{p}") } else { p }
}

/// A member name as a Rust field: snake_case, keywords escaped.
fn rust_field(s: &str) -> String {
    let mut out = String::new();
    let mut prev_lower = false;
    for c in s.chars() {
        if c.is_ascii_uppercase() {
            if prev_lower {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
            prev_lower = false;
        } else if c.is_ascii_alphanumeric() {
            out.push(c);
            prev_lower = c.is_ascii_lowercase() || c.is_ascii_digit();
        } else {
            if !out.ends_with('_') {
                out.push('_');
            }
            prev_lower = false;
        }
    }
    let out = out.trim_matches('_').to_string();
    let out = if out.chars().next().is_some_and(|c| c.is_ascii_digit()) { format!("n{out}") } else { out };
    match out.as_str() {
        "type" | "ref" | "self" | "match" | "move" | "use" | "mod" | "fn" | "impl" | "loop" | "where" | "async"
        | "await" | "crate" | "super" | "static" | "struct" | "enum" | "trait" | "dyn" | "box" | "in" | "as"
        | "for" | "if" | "else" | "let" | "mut" | "pub" | "return" | "true" | "false" | "const" | "extern"
        | "unsafe" | "while" | "break" | "continue" | "override" | "final" | "macro" | "priv" | "virtual" | "yield"
        | "try" | "gen" => format!("r#{out}"),
        _ => out,
    }
}
