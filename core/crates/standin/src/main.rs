//! hearth-standin: a stand-in Hearth for the apps' UI tests, screenshots
//! and speed budgets, so CI never needs the live server or real data.
//!
//!   hearth-standin --listen 127.0.0.1:18990
//!
//! It answers the few operations the apps call in their shape of Hearth's
//! API (the core reads them with the same generated types), from fixed
//! data:
//!   - users `demo` (password `demo`) and `twofa` (password `twofa`, then
//!     the authenticator code `123456` or the backup code `backupcode`);
//!   - a small tree (Documents, Photos, Notes and a few files) and the
//!     folder /Big with 10,000 entries for the 10,000-row budget;
//!   - the sync hello, and a device grant that is allowed at the second
//!     poll.
//!
//! It is a test tool: one thread, tokens kept in memory, no TLS.

use serde_json::{Value, json};
use std::collections::HashSet;
use std::io::Read as _;
use tiny_http::{Header, Method, Request, Response, Server};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let listen = match args.iter().position(|a| a == "--listen").and_then(|i| args.get(i + 1)) {
        Some(l) => l.clone(),
        None => {
            eprintln!("usage: hearth-standin --listen HOST:PORT");
            std::process::exit(2);
        }
    };
    let server = Server::http(&listen).unwrap_or_else(|e| {
        eprintln!("hearth-standin: {listen}: {e}");
        std::process::exit(1);
    });
    eprintln!("hearth-standin: listening on {listen}");
    let mut state = State::default();
    for req in server.incoming_requests() {
        state.handle(req);
    }
}

#[derive(Default)]
struct State {
    /// App sessions signed in (token "s-<user>").
    sessions: HashSet<String>,
    /// Polls of the open device grant.
    polls: u32,
}

impl State {
    fn handle(&mut self, mut req: Request) {
        let url = url::Url::parse(&format!("http://x{}", req.url())).expect("request path");
        let mut body = String::new();
        let _ = req.as_reader().read_to_string(&mut body);
        let body: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let bearer = req
            .headers()
            .iter()
            .find(|h| h.field.equiv("Authorization"))
            .map(|h| h.value.as_str().trim_start_matches("Bearer ").to_string())
            .unwrap_or_default();
        let (status, answer) = self.route(req.method(), url.path(), &url, &body, &bearer);
        let mut res = Response::from_string(answer.to_string())
            .with_status_code(status)
            .with_header(Header::from_bytes("Content-Type", "application/json").unwrap())
            .with_header(Header::from_bytes("X-Hearth-API", "1").unwrap());
        if status == 204 {
            res = res.with_data(std::io::empty(), Some(0));
        }
        let _ = req.respond(res);
    }

    fn route(&mut self, m: &Method, path: &str, url: &url::Url, body: &Value, bearer: &str) -> (u16, Value) {
        let signed_in = self.sessions.contains(bearer);
        match (m, path) {
            (Method::Post, "/api/v1/auth/signin") => {
                let (login, pw) = (body["login"].as_str().unwrap_or(""), body["password"].as_str().unwrap_or(""));
                match (login, pw) {
                    ("demo", "demo") => self.signed_in("demo"),
                    ("twofa", "twofa") => (200, boot("p-twofa", None, &["totp", "backup_code"])),
                    _ => problem(401, "bad_credentials", "Wrong username or password"),
                }
            }
            (Method::Post, "/api/v1/auth/signin/totp") if bearer == "p-twofa" => {
                if body["code"] == "123456" {
                    self.signed_in("twofa")
                } else {
                    problem(401, "bad_code", "Wrong code")
                }
            }
            (Method::Post, "/api/v1/auth/signin/backup-code") if bearer == "p-twofa" => {
                if body["code"] == "backupcode" {
                    self.signed_in("twofa")
                } else {
                    problem(401, "bad_code", "Wrong code")
                }
            }
            (Method::Post, "/api/v1/auth/signout") => {
                self.sessions.remove(bearer);
                (204, Value::Null)
            }
            (Method::Get, "/api/v1/auth/me") if signed_in => (200, boot(bearer, Some(&bearer[2..]), &[])),
            (Method::Get, "/api/v1/files/list") if signed_in => {
                let p = url.query_pairs().find(|(k, _)| k == "path").map(|(_, v)| v.into_owned()).unwrap_or("/".into());
                match listing(&p) {
                    Some(l) => (200, l),
                    None => problem(404, "not_found", "No such folder"),
                }
            }
            (Method::Get, "/api/v1/sync/hello") => (
                200,
                json!({
                    "instanceId": "standin", "name": "Hearth", "api": {"min": 1, "max": 1},
                    "features": ["grant-browser"], "limits": {}, "time": 0
                }),
            ),
            (Method::Post, "/api/v1/sync/device/grants") => {
                self.polls = 0;
                (
                    201,
                    json!({"grant": "g_standin", "verifyUrl": "http://standin/connect/g_standin", "expiresIn": 120, "interval": 1}),
                )
            }
            (Method::Post, "/api/v1/sync/device/token") => {
                self.polls += 1;
                if self.polls < 2 {
                    (202, json!({"state": "pending"}))
                } else {
                    (
                        200,
                        json!({"token": "hsd_standin", "device": {"id": "d_1", "name": "", "platform": "", "client": "", "created": 0},
                                 "scopes": ["sync"], "instanceId": "standin"}),
                    )
                }
            }
            (_, p) if p.starts_with("/api/v1/") && !signed_in => problem(401, "unauthorized", "Sign in"),
            _ => problem(404, "not_found", "Not here"),
        }
    }

    fn signed_in(&mut self, user: &str) -> (u16, Value) {
        let token = format!("s-{user}");
        self.sessions.insert(token.clone());
        (200, boot(&token, Some(user), &[]))
    }
}

fn problem(status: u16, code: &str, message: &str) -> (u16, Value) {
    (status, json!({"status": status, "code": code, "message": message}))
}

fn boot(token: &str, user: Option<&str>, pending: &[&str]) -> Value {
    let apps = ["Files", "Photos", "Mail", "Calendar", "Contacts", "Notes", "Office"]
        .map(|n| json!({"id": n.to_lowercase(), "name": n, "path": format!("/{}", n.to_lowercase())}));
    let mut b = json!({
        "signedIn": user.is_some(), "apps": apps, "unread": 0, "mailUnread": 0, "confirmed": false,
        "copilot": false, "token": token, "pending": pending,
        "theming": {"name": "Hearth", "primary": "#0f6cbd", "slogan": ""}
    });
    if let Some(u) = user {
        let display = if u == "demo" { "Demo Person" } else { "Two Factor" };
        b["user"] = json!({"id": if u == "demo" { 1 } else { 2 }, "username": u, "displayName": display});
    }
    b
}

fn item(path: &str, dir: bool, size: i64, n: i64) -> Value {
    let name = path.rsplit('/').next().unwrap_or("");
    let mime = if dir {
        "httpd/unix-directory"
    } else if name.ends_with(".pdf") {
        "application/pdf"
    } else if name.ends_with(".jpg") {
        "image/jpeg"
    } else {
        "text/plain"
    };
    json!({
        "id": n, "path": path, "name": name, "isDir": dir, "size": size,
        // Fixed dates: screenshots stay the same from run to run.
        "mtime": format!("2026-11-{:02}T09:30:00Z", 1 + n % 27), "etag": format!("e{n}"), "mime": mime,
        "permissions": 31, "favourite": n % 7 == 0, "tags": [], "comments": 0, "preview": !dir
    })
}

/// The fixed tree.
fn listing(path: &str) -> Option<Value> {
    let path = if path.len() > 1 { path.trim_end_matches('/') } else { path };
    let kids: Vec<Value> = match path {
        "/" => vec![
            item("/Documents", true, 4_200_000, 2),
            item("/Photos", true, 182_000_000, 3),
            item("/Notes", true, 12_000, 4),
            item("/Big", true, 10_000, 5),
            item("/Budget 2026.xlsx", false, 48_213, 6),
            item("/Reading list.pdf", false, 1_204_311, 7),
            item("/Welcome.txt", false, 1_024, 8),
        ],
        "/Documents" => {
            vec![item("/Documents/Letters", true, 80_000, 10), item("/Documents/Contract.pdf", false, 230_114, 11)]
        }
        "/Photos" => {
            (0..24).map(|i| item(&format!("/Photos/IMG_{:04}.jpg", 1000 + i), false, 3_100_000 + i, 20 + i)).collect()
        }
        "/Notes" | "/Documents/Letters" => vec![],
        "/Big" => (0..10_000)
            .map(|i| {
                let dir = i % 10 == 0;
                let name = if dir { format!("/Big/folder {i:05}") } else { format!("/Big/file {i:05}.txt") };
                item(&name, dir, i, 100 + i)
            })
            .collect(),
        _ => return None,
    };
    Some(
        json!({"folder": item(path, true, 0, 1), "children": kids, "quota": {"used": 187_000_000, "limit": 10_000_000_000i64}}),
    )
}
