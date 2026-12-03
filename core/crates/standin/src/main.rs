//! hearth-standin: a stand-in Hearth for the apps' UI tests, screenshots
//! and speed budgets, so CI never needs the live server or real data.
//!
//!   hearth-standin --listen 127.0.0.1:18990 [--release-apk PATH]
//!
//! It answers the few operations the apps call in their shape of Hearth's
//! API (the core reads them with the same generated types), from fixed
//! data:
//!   - users `demo` (password `demo`) and `twofa` (password `twofa`, then
//!     the authenticator code `123456` or the backup code `backupcode`);
//!   - a small tree (Documents, Photos, Notes and a few files) and the
//!     folder /Big with 10,000 entries for the 10,000-row budget;
//!   - the sync hello, and a device grant that is allowed at the second
//!     poll;
//!   - the mailed code for demo@example.org (123456) with its state, web
//!     tickets and their exchange, and a plain page for any web address
//!     (what a web screen shows);
//!   - contacts, calendars and tasks over CardDAV and CalDAV with the
//!     app-session operations that make a device's app password and the
//!     Apple configuration profile (dav.rs);
//!   - Files as the apps use it (files.rs): listing with a validator,
//!     changes, content with ranges, one-PUT and chunked uploads with
//!     their conditions, thumbnails, favourites, recent, search and
//!     sharing (shares.rs); `POST /standin/reset` puts the tree back as it
//!     started, for tests that change it;
//!   - Notes (notes.rs): two notebooks of everyday pages changed at fixed
//!     distances from the start (Today, last week, ...), pages made,
//!     saved, renamed, moved and deleted, live co-editing as Hearth relays
//!     it (Yjs states and numbered updates, presence, the event stream
//!     `GET /api/v1/events`), files beside the pages, and
//!     `POST /standin/notes/web-edit` `{"page", "append"}`: another person
//!     adding a line on the web, relayed to the page's viewers;
//!   - native releases for the in-app updater (releases.rs): nothing until
//!     a test offers a build with `POST /standin/release` (and nothing
//!     again after `{"case":"none"}`; `/standin/reset` leaves the offer, so
//!     tests resetting the tree beside an updater test do not take it
//!     away), signed with a test key (`GET /standin/release-key`);
//!     `--release-apk PATH` is the Android build's file;
//!   - no network: after `POST /standin/network` with `{"up": false}`
//!     every call but the stand-in's own is answered with bytes that are
//!     no HTTP, so a client fails as it does with no network (the core's
//!     Offline) while the test runner can still bring it back with
//!     `{"up": true}` (the emulator reaches the stand-in through adb's
//!     reverse tunnel, which airplane mode leaves up);
//!   - remote wipe: the account `wipe` (password `wipe`) sees demo's
//!     files; after `POST /standin/wipe` its calls answer 401
//!     `device_wiped`, as Hearth does for a wiped device, until the next
//!     reset (an account of its own, so tests running beside it are not
//!     wiped).
//!
//! It is a test tool: a thread per request over one locked state, tokens
//! kept in memory, no TLS. HEARTH_STANDIN_TRACE=1 prints each answer's
//! method, path, status and time, and each event stream opened.

use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use tiny_http::{Header, Method, Request, Response, Server};

mod dav;
mod files;
mod notes;
mod png;
mod releases;
mod shares;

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
    // The address bound, port included: `--listen 127.0.0.1:0` takes a
    // free port, and the tests read it from this line (choosing a port
    // themselves and starting the binary on it raced with each other).
    let bound = server.server_addr().to_ip().map(|a| a.to_string()).unwrap_or(listen);
    eprintln!("hearth-standin: listening on {bound}");
    // The Android build the releases offer: a real APK when given (the
    // system's installer then has a package to confirm), else fixed bytes.
    let apk = args.iter().position(|a| a == "--release-apk").and_then(|i| args.get(i + 1)).map(|p| {
        std::fs::read(p).unwrap_or_else(|e| {
            eprintln!("hearth-standin: {p}: {e}");
            std::process::exit(1);
        })
    });
    let state = Arc::new(Mutex::new(State {
        tree: files::Tree::fixed(),
        notes: notes::Notes::fixed(),
        releases: apk.map(releases::Releases::new).unwrap_or_default(),
        reports: Vec::new(),
        ..State::default()
    }));
    for req in server.incoming_requests() {
        let state = state.clone();
        // A thread each: a long download never holds up a listing.
        std::thread::spawn(move || handle(&state, req));
    }
}

/// One request: the body read and the answer written outside the lock.
fn handle(state: &Mutex<State>, mut req: Request) {
    let mut body = Vec::with_capacity(req.body_length().unwrap_or(0));
    let _ = req.as_reader().read_to_end(&mut body);
    let url = url::Url::parse(&format!("http://x{}", req.url())).expect("request path");
    let headers: Vec<(String, String)> = req
        .headers()
        .iter()
        .map(|h| (h.field.as_str().as_str().to_ascii_lowercase(), h.value.as_str().to_string()))
        .collect();
    let mut state = state.lock().unwrap_or_else(|e| e.into_inner());
    if state.down && !url.path().starts_with("/standin/") {
        drop(state);
        // No answer a client can read: hyper (the core's HTTP) fails on
        // it at once and drops the connection, as with no network.
        use std::io::Write;
        let mut w = req.into_writer();
        let _ = w.write_all(b"NO NETWORK\r\n\r\n");
        let _ = w.flush();
        return;
    }
    // Notes' event stream: written by hand outside the lock.
    if *req.method() == Method::Get && url.path() == "/api/v1/events" {
        let bearer = headers
            .iter()
            .find(|(k, _)| k == "authorization")
            .map(|(_, v)| v.trim_start_matches("Bearer ").to_string());
        if let Some(token) = bearer.filter(|t| state.sessions.contains(t)) {
            let rx = state.notes.subscribe(&token);
            drop(state);
            if std::env::var_os("HEARTH_STANDIN_TRACE").is_some() {
                eprintln!("hearth-standin: event stream for {token}");
            }
            notes::write_stream(req.into_writer(), rx);
            return;
        }
    }
    let method = req.method().clone();
    let started = std::time::Instant::now();
    let answer = state.answer(&method, &url, &headers, body);
    drop(state);
    let status = answer.status_code().0;
    let _ = req.respond(answer);
    // HEARTH_STANDIN_TRACE=1: each answer's method, path, status and time
    // (finding which call a test waited on).
    if std::env::var_os("HEARTH_STANDIN_TRACE").is_some() {
        eprintln!("hearth-standin: {method} {} {status} {:?}", url.path(), started.elapsed());
    }
}

/// What a request is answered with.
type Answer = Response<Box<dyn std::io::Read + Send>>;

/// A JSON answer.
fn json_answer(status: u16, v: &Value) -> Answer {
    // 204 and 304 have no body at all.
    let text = if status == 204 || status == 304 { String::new() } else { v.to_string() };
    let len = text.len();
    Response::new(
        status.into(),
        vec![
            Header::from_bytes("Content-Type", "application/json").unwrap(),
            Header::from_bytes("X-Hearth-API", "1").unwrap(),
        ],
        Box::new(std::io::Cursor::new(text.into_bytes())) as Box<dyn std::io::Read + Send>,
        Some(len),
        None,
    )
}

#[derive(Default)]
struct State {
    /// The file tree and the shares.
    tree: files::Tree,
    /// App sessions signed in (token "s-<user>").
    sessions: HashSet<String>,
    /// Polls of the open device grant.
    polls: u32,
    /// Mailed-code starts: the n of the next state "st-<n>". Counted apart
    /// from the tickets, so a test can know its state ("st-1" on a fresh
    /// stand-in) however many web screens earlier tests opened.
    starts: u32,
    /// Web tickets made, for unique values.
    tickets_made: u32,
    /// `POST /standin/wipe` was called: the account `wipe`'s calls answer
    /// 401 `device_wiped`.
    wiped: bool,
    /// `POST /standin/network` `{"up": false}`: no call is answered.
    down: bool,
    /// The last mailed-code start's state.
    state: String,
    /// Web tickets not used yet.
    tickets: HashSet<String>,
    /// Contacts, calendars and tasks over DAV, and the app passwords.
    dav: dav::Dav,
    /// Notes: notebooks, pages, co-editing and the event stream.
    notes: notes::Notes,
    /// The native builds offered to the in-app updater.
    releases: releases::Releases,
    /// Problem reports the apps sent (`GET /standin/reports` lists them).
    reports: Vec<Value>,
}

impl State {
    fn answer(&mut self, m: &Method, url: &url::Url, headers: &[(String, String)], raw: Vec<u8>) -> Answer {
        let text = String::from_utf8_lossy(&raw).to_string();
        if let Some(res) = self.dav.route(m, url.path(), headers, &text) {
            return res;
        }
        // The releases' controls (`/standin/release...`), before the web
        // side's plain page for any address that is not the API's.
        if url.path().starts_with("/standin/release") {
            let body: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            if let Some(res) = self.releases.route(m, url.path(), &body, false) {
                return res;
            }
        }
        // The web side a web view sees: the ticket's exchange (a form,
        // answered with a redirect) and a plain page for any web address.
        if let Some(res) = self.web(m, url.path(), &text) {
            return res.boxed();
        }
        if *m == Method::Post && url.path() == "/standin/reset" {
            self.tree = files::Tree::fixed();
            self.dav.reset();
            self.notes.reset();
            self.wiped = false;
            self.down = false;
            return json_answer(204, &Value::Null);
        }
        if *m == Method::Post && url.path() == "/standin/network" {
            let up: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            self.down = !up["up"].as_bool().unwrap_or(true);
            return json_answer(204, &Value::Null);
        }
        if *m == Method::Post && url.path() == "/standin/wipe" {
            self.wiped = true;
            return json_answer(204, &Value::Null);
        }
        let bearer = headers
            .iter()
            .find(|(k, _)| k == "authorization")
            .map(|(_, v)| v.trim_start_matches("Bearer ").to_string())
            .unwrap_or_default();
        let signed_in = self.sessions.contains(&bearer);
        if self.wiped && bearer == "s-wipe" && url.path().starts_with("/api/v1/") {
            let (status, answer) = problem(401, "device_wiped", "This device was wiped");
            return json_answer(status, &answer);
        }
        if (signed_in || url.path().starts_with("/standin/notes/"))
            && let Some(res) = self.notes.route(m, url, &bearer, &raw)
        {
            return res;
        }
        let body: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        let host = headers.iter().find(|(k, _)| k == "host").map(|(_, v)| v.as_str()).unwrap_or("127.0.0.1");
        let user = signed_in.then(|| bearer.trim_start_matches("s-"));
        if let Some(res) = self.dav.api(m, url, host, user, &body) {
            return res;
        }
        if let Some(res) = self.releases.route(m, url.path(), &body, signed_in) {
            return res;
        }
        if signed_in && let Some(res) = self.tree.route(m, url, headers, raw) {
            return res;
        }
        let (status, answer) = self.route(m, url.path(), &body, &bearer);
        json_answer(status, &answer)
    }

    fn web(&mut self, m: &Method, path: &str, body: &str) -> Option<Response<std::io::Cursor<Vec<u8>>>> {
        if *m == Method::Post && path == "/api/v1/auth/web-ticket/exchange" {
            let form: std::collections::HashMap<String, String> =
                url::form_urlencoded::parse(body.as_bytes()).into_owned().collect();
            let ok = form.get("ticket").is_some_and(|t| self.tickets.remove(t));
            let next = form.get("next").filter(|n| n.starts_with('/') && !n.starts_with("//")).cloned();
            let to = if ok { next.unwrap_or_else(|| "/".into()) } else { "/signin".into() };
            return Some(
                Response::from_string("")
                    .with_status_code(303)
                    .with_header(Header::from_bytes("Location", to).unwrap()),
            );
        }
        if *m == Method::Get && !path.starts_with("/api/") {
            // Hearth's page as the app's tests need it: its path, a link one
            // page further (the bar's back walks the page's history), and
            // the covered foot the app told it (--app-bottom-inset), shown
            // as text the tests read.
            // Notes' pages look like Hearth's Notes (a notebook's sections
            // and pages, a page open), so the apps' pictures show the place
            // as it is; every other path is a plain page.
            let (title, body) = notes_page(path).unwrap_or_else(|| ("Hearth".into(), "<h1>Hearth</h1>".into()));
            let page = format!(
                "<!doctype html><meta name=viewport content='width=device-width, viewport-fit=cover'><meta name=color-scheme content='light dark'><title>{title} - Hearth</title>\
                 <style>body{{font:16px -apple-system,system-ui,sans-serif;margin:0;padding:12px 16px}}nav a{{display:block;padding:8px 0;color:inherit}}small{{opacity:.6}}</style>\
                 {body}<p><small>{path}</small></p>\
                 <p><a href='/further{path}'>Further</a></p><p id=inset>Inset</p>\
                 <script>setInterval(()=>{{document.getElementById('inset').textContent='Inset '+(getComputedStyle(document.documentElement).getPropertyValue('--app-bottom-inset').trim()||'none')}},200)</script>"
            );
            return Some(
                Response::from_string(page)
                    .with_header(Header::from_bytes("Content-Type", "text/html; charset=utf-8").unwrap()),
            );
        }
        None
    }

    fn route(&mut self, m: &Method, path: &str, body: &Value, bearer: &str) -> (u16, Value) {
        let signed_in = self.sessions.contains(bearer);
        match (m, path) {
            (Method::Post, "/api/v1/auth/signin") => {
                let (login, pw) = (body["login"].as_str().unwrap_or(""), body["password"].as_str().unwrap_or(""));
                match (login, pw) {
                    ("demo", "demo") => self.signed_in("demo"),
                    ("wipe", "wipe") => self.signed_in("wipe"),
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
            // The mailed code: demo@example.org gets 123456; the start's
            // state is "st-<n>", and a verify with another state is refused
            // as Hearth refuses it.
            (Method::Post, "/api/v1/auth/signin/guest-code") => {
                self.starts += 1;
                self.state = format!("st-{}", self.starts);
                (200, json!({"state": self.state}))
            }
            (Method::Post, "/api/v1/auth/signin/guest-code/verify") => {
                let state_ok = body["state"].as_str().is_none_or(|s| s == self.state);
                if body["address"] == "demo@example.org" && body["code"] == "123456" && state_ok {
                    self.signed_in("demo")
                } else {
                    problem(401, "wrong_code", "Wrong code")
                }
            }
            (Method::Post, "/api/v1/auth/web-ticket") if signed_in => {
                self.tickets_made += 1;
                let t = format!("wt-{}", self.tickets_made);
                self.tickets.insert(t.clone());
                (201, json!({"ticket": t, "expiresIn": 60}))
            }
            // Report a problem: kept as sent, its id its place in the list.
            (Method::Post, "/api/v1/apps/native/reports") if signed_in => {
                if body["text"].as_str().is_none_or(str::is_empty) {
                    problem(422, "invalid", "text is required")
                } else {
                    self.reports.push(body.clone());
                    (201, json!({"id": self.reports.len()}))
                }
            }
            (Method::Get, "/standin/reports") => (200, json!({"reports": self.reports})),
            (Method::Get, "/api/v1/apps/native") => {
                (200, json!({"api": 1, "minBuild": {"ios": 0, "macos": 0, "android": 0}}))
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
    // Hearth's ids and names; the reader's launcher name is Library.
    let apps = [
        ("files", "Files"),
        ("photos", "Photos"),
        ("mail", "Mail"),
        ("calendar", "Calendar"),
        ("contacts", "Contacts"),
        ("notes", "Notes"),
        ("office", "Office"),
        ("talk", "Talk"),
        ("reader", "Library"),
    ]
    .map(|(id, n)| json!({"id": id, "name": n, "path": format!("/{id}")}));
    let mut b = json!({
        "signedIn": user.is_some(), "apps": apps, "unread": 0, "mailUnread": 0, "confirmed": false,
        "copilot": false, "token": token, "pending": pending,
        "theming": {"name": "Hearth", "primary": "#0f6cbd", "slogan": ""}
    });
    if let Some(u) = user {
        let (id, display) = match u {
            "demo" => (1, "Demo Person"),
            "wipe" => (3, "Wiped Device"),
            _ => (2, "Two Factor"),
        };
        b["user"] = json!({"id": id, "username": u, "displayName": display});
    }
    b
}

/// The stand-in's Notes: the page title and body for /notes and its pages
/// (a notebook with two sections and their pages, as Hearth's Notes lists
/// them; /notes/new a new, empty page), None for any other path.
fn notes_page(path: &str) -> Option<(String, String)> {
    let list = "<nav><b>Notebook</b><br><small>Home</small>\
                <a href='/notes/p/1'>Shopping</a><a href='/notes/p/2'>Ideas</a>\
                <small>Work</small><a href='/notes/p/3'>Meeting notes</a></nav>";
    match path {
        "/notes" => Some(("Notes".into(), format!("<h2>Notes</h2>{list}"))),
        "/notes/new" => {
            Some(("Untitled page - Notes".into(), "<h2>Untitled page</h2><p contenteditable>&nbsp;</p>".into()))
        }
        "/notes/p/1" => Some((
            "Shopping - Notes".into(),
            "<h2>Shopping</h2><ul><li>Bread</li><li>Milk</li><li>Apples</li></ul>".into(),
        )),
        _ => None,
    }
}
