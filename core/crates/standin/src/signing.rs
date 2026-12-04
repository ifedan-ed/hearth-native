//! Signing a PDF oneself and reading a PDF back, for the apps' PDF tests.
//!
//! Hearth's signing (`/signing/...`) in its API's shape: the person's
//! saved signatures (kept in memory, the first of a kind the default),
//! their pictures, a certificate Hearth issued to `demo`, and the signing.
//! Hearth makes a PAdES signature with keys only it holds; the stand-in
//! has none, so its signing writes a box comment (Square) where the
//! signature goes, through Hearth's own PDF engine (hearth-core-pdf), and
//! remembers what was asked: enough for a test to prove the app sent the
//! place, the signature and the certificate, and fetched the new version.
//!
//! `GET /standin/pdf?path=` is the web side's view of a PDF in the tree:
//! its comments and its fields' values as the engine reads the stored
//! bytes, and the signings asked for, so an app test checks what Hearth
//! would serve the web after the app saved.

use super::{Answer, json_answer};
use crate::files::{Tree, problem};
use base64::Engine as _;
use hearth_core_pdf::{Clock, CommentStyle, DrawnShape, Pdf};
use serde_json::{Value, json};
use tiny_http::{Header, Method, Response};

/// A saved signature.
#[derive(Clone)]
struct Mark {
    id: i64,
    role: String,
    source: String,
    png: Vec<u8>,
    default: bool,
}

/// The signing state: saved signatures and the signings asked for.
#[derive(Default)]
pub(crate) struct Signing {
    marks: Vec<Mark>,
    signed: Vec<Value>,
}

impl Tree {
    /// Signing's routes and the PDF check; None when the request is not
    /// one of them.
    pub(crate) fn signing_route(&mut self, m: &Method, url: &url::Url, body: &[u8]) -> Option<Answer> {
        let path = url.path();
        if *m == Method::Get && path == "/standin/pdf" {
            let file = url.query_pairs().find(|(k, _)| k == "path").map(|(_, v)| v.into_owned()).unwrap_or_default();
            return Some(self.pdf_check(&file));
        }
        let path = path.strip_prefix("/api/v1/signing")?;
        let json: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
        Some(match (m, path) {
            (&Method::Get, "/marks") => {
                let marks: Vec<Value> = self.signing.marks.iter().map(mark_json).collect();
                json_answer(200, &json!({ "marks": marks }))
            }
            (&Method::Post, "/marks") => self.add_mark(&json),
            (&Method::Get, "/certificates") => json_answer(200, &certificates()),
            (&Method::Post, "/sign") => self.sign(&json),
            (&Method::Get, p) if p.starts_with("/marks/") && p.ends_with("/png") => {
                let id: i64 = p.trim_start_matches("/marks/").trim_end_matches("/png").parse().unwrap_or(0);
                match self.signing.marks.iter().find(|k| k.id == id) {
                    Some(k) => png_answer(k.png.clone()),
                    None => problem(404, "not_found", "Not found"),
                }
            }
            _ => return None,
        })
    }

    fn add_mark(&mut self, json: &Value) -> Answer {
        let role = json["role"].as_str().unwrap_or_default().to_owned();
        let source = json["source"].as_str().unwrap_or_default().to_owned();
        let png = base64::engine::general_purpose::STANDARD.decode(json["png"].as_str().unwrap_or_default());
        let png = match png {
            Ok(p) if p.starts_with(b"\x89PNG") => p,
            _ => return problem(400, "bad_png", "Not a PNG"),
        };
        if !matches!(role.as_str(), "signature" | "initials") || !matches!(source.as_str(), "drawn" | "typed" | "image")
        {
            return problem(422, "invalid", "Bad role or source");
        }
        let default = !self.signing.marks.iter().any(|k| k.role == role);
        let mark = Mark { id: 500 + self.signing.marks.len() as i64, role, source, png, default };
        let answer = mark_json(&mark);
        self.signing.marks.push(mark);
        json_answer(200, &answer)
    }

    /// Hearth's SelfSign: the file by id, the place, the saved signature
    /// (or the default), the certificate; the file replaced only over the
    /// version read.
    fn sign(&mut self, json: &Value) -> Answer {
        let id = json["fileId"].as_i64().unwrap_or(0);
        let Some((path, node)) = self.nodes.iter().find(|(_, n)| n.id == id).map(|(p, n)| (p.clone(), n.clone()))
        else {
            return problem(404, "not_found", "Not found");
        };
        let mark = match json["markId"].as_i64() {
            Some(m) => self.signing.marks.iter().find(|k| k.id == m && k.role == "signature"),
            None => self.signing.marks.iter().find(|k| k.default && k.role == "signature"),
        };
        let Some(mark) = mark.cloned() else { return problem(409, "no_signature", "Add a signature first") };
        let certificate = json["certificate"].as_str().unwrap_or_default().to_owned();
        let level = match certificate.as_str() {
            "none" => "picture",
            "hearth" => "B-B",
            _ => return problem(409, "no_certificate", "No such certificate"),
        };
        let b = &json["box"];
        let (page, x, y, w, h) = (
            b["page"].as_i64().unwrap_or(0),
            b["x"].as_f64().unwrap_or(-1.0),
            b["y"].as_f64().unwrap_or(-1.0),
            b["w"].as_f64().unwrap_or(0.0),
            b["h"].as_f64().unwrap_or(0.0),
        );
        if page < 1 || x < 0.0 || y < 0.0 || !(8.0..=2000.0).contains(&w) || !(8.0..=2000.0).contains(&h) {
            return problem(422, "invalid", "Bad box");
        }
        let Some(bytes) = node.bytes.clone() else { return problem(422, "not_pdf", "Not a PDF") };
        let signed = Pdf::from_bytes(bytes, None, Clock::system()).and_then(|mut pdf| {
            let place = DrawnShape::Rectangle([x, y, x + w, y + h]);
            let words = format!("Signed by demo with signature {} ({level})", mark.id);
            pdf.add_shape((page - 1) as u32, place, CommentStyle::default(), &words, "demo")?;
            pdf.save()
        });
        let out = match signed {
            Ok(s) => s.bytes.to_vec(),
            Err(e) => return problem(422, "not_signed", &e.to_string()),
        };
        let n = self.nodes.get_mut(&path).expect("found above");
        n.size = out.len() as i64;
        n.bytes = Some(out);
        n.version += 1;
        self.signing.signed.push(json!({
            "path": path, "page": page, "box": [x, y, w, h], "markId": mark.id, "source": mark.source, "certificate": certificate,
        }));
        json_answer(200, &json!({ "fileId": id, "path": path, "level": level }))
    }

    /// What the web would read from a PDF in the tree (see the module).
    fn pdf_check(&self, path: &str) -> Answer {
        let Some(bytes) = self.nodes.get(path).and_then(|n| n.bytes.clone()) else {
            return problem(404, "not_found", "No such PDF");
        };
        let pdf = match Pdf::from_bytes(bytes, None, Clock::system()) {
            Ok(p) => p,
            Err(e) => return problem(422, "not_pdf", &e.to_string()),
        };
        let comments: Vec<Value> = pdf
            .comments()
            .into_iter()
            .map(|c| json!({ "page": c.page, "kind": c.kind, "author": c.author, "contents": c.contents }))
            .collect();
        let fields: serde_json::Map<String, Value> =
            pdf.form_fields().into_iter().map(|f| (f.name, json!(f.value))).collect();
        let signed: Vec<&Value> = self.signing.signed.iter().filter(|s| s["path"] == path).collect();
        json_answer(
            200,
            &json!({ "pages": pdf.page_count(), "comments": comments, "fields": fields, "signed": signed }),
        )
    }
}

fn mark_json(k: &Mark) -> Value {
    json!({ "id": k.id, "role": k.role, "source": k.source, "default": k.default, "createdAt": "2026-12-01T09:00:00Z" })
}

/// Demo's certificates: one Hearth issued, none of their own.
fn certificates() -> Value {
    let info = |subject: &str| json!({ "subject": subject, "issuer": "CN=Hearth Signing Authority", "notAfter": "2027-12-01T00:00:00Z", "fingerprint": "00:11:22" });
    json!({ "authority": info("CN=Hearth Signing Authority"), "authorityUrl": "http://standin/signing/ca.crt", "timestamps": false, "hearth": info("CN=Demo") })
}

fn png_answer(png: Vec<u8>) -> Answer {
    let len = png.len();
    Response::new(
        200.into(),
        vec![Header::from_bytes("Content-Type", "image/png").unwrap()],
        Box::new(std::io::Cursor::new(png)) as Box<dyn std::io::Read + Send>,
        Some(len),
        None,
    )
}
