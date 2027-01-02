//! hearth-standin: a stand-in Hearth for the apps' UI tests, screenshots
//! and speed budgets, so CI never needs the live server or real data.
//!
//!   hearth-standin --listen 127.0.0.1:18990 [--state DIR]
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
//!   - Office (office.rs): Office in the boot, new documents and the
//!     shared template, and a stand-in for the editor's page at
//!     `/office/<id>` whose Save writes the file it opened;
//!   - Notes (notes.rs): two notebooks of everyday pages changed at fixed
//!     distances from the start (Today, last week, ...), pages made,
//!     saved, renamed, moved and deleted, notebooks and sections made,
//!     renamed, moved (`after`) and deleted, live co-editing as Hearth relays
//!     it (Yjs states and numbered updates, presence, the event stream
//!     `GET /api/v1/events`), files beside the pages, and
//!     `POST /standin/notes/web-edit` `{"page", "append"}`: another person
//!     adding a line on the web, relayed to the page's viewers;
//!   - a web page to capture (`GET /standin/link`, with Open Graph tags,
//!     and its picture `/standin/link-picture.png`), for Quick capture's
//!     links;
//!   - a real PDF, /Documents/Harbour form.pdf (two pages, an outline, a
//!     form), signing it oneself (signing.rs: saved signatures, a Hearth
//!     certificate, the signing as a box comment through Hearth's own PDF
//!     engine) and `GET /standin/pdf?path=`: a PDF's comments, field
//!     values and signings as the web would read them;
//!   - /Documents/Locked form.pdf, a form locked against changes
//!     (encrypted, /P -1052) with a signature field: the PDF editor's
//!     `sign_field` (`POST /api/v1/pdf/{id}/edit`) signs it, and the
//!     signing that draws on the page is refused as Hearth refuses it;
//!   - Tasks (tasks.rs): demo's lists (the Inbox, Errands with sections,
//!     Work) and tasks due at fixed distances from today, the changes the
//!     apps make (quick add read as Hearth reads the words the tests type,
//!     complete, change, move, delete, sections), each told to demo's
//!     event streams as `pim.object`; `POST /standin/tasks/web-add` adds
//!     one as the web would;
//!   - the bell (bell.rs): three notifications, read, dismissed and
//!     cleared as Hearth does it, each change told to the event streams
//!     (`notification`, `notifications`); `POST /standin/bell/web` does
//!     what the person does on the web or another device, and
//!     `GET /standin/bell` lists what Hearth has;
//!   - a lost answer: after `POST /standin/dav/lose` with
//!     `{"method": "PUT"}` the next DAV request of that method is done
//!     and its answer never arrives; after `POST /standin/lose` with
//!     `{"call": "POST /api/v1/tasks"}` the same for the next call of
//!     Hearth's API so made (`"times": 2` for the next two). A page or
//!     task asked for again with its Idempotency-Key is the one made
//!     before, as on Hearth;
//!   - sharing's rules: `POST /standin/sharing` with `{"noLinks",
//!     "linkPassword", "viewOnly"}` sets the organisation's rules for
//!     links and a folder one may only view (gone with a reset);
//!   - no network: after `POST /standin/network` with `{"up": false}`
//!     every call but the stand-in's own is answered with bytes that are
//!     no HTTP, so a client fails as it does with no network (the core's
//!     Offline) while the test runner can still bring it back with
//!     `{"up": true}` (with `"parts": N` it goes by itself after N more
//!     parts of files sent, in the middle of an upload); the open event streams end at once (the emulator reaches the stand-in through adb's
//!     reverse tunnel, which airplane mode leaves up);
//!   - remote wipe: the account `wipe` (password `wipe`) sees demo's
//!     files; after `POST /standin/wipe` its calls answer 401
//!     `device_wiped`, as Hearth does for a wiped device, until the next
//!     reset (an account of its own, so tests running beside it are not
//!     wiped).
//!
//!   - the app handoff: a signed-in app's `POST /auth/app-handoff` code
//!     signs Hearth Talk in through `/auth/app-handoff/exchange`, a session
//!     of its own that acts as its parent's and ends with it;
//!   - the Copilot (copilot.rs): chats kept as a tree of versions and
//!     answers, the history (folders, search, archive, sharing), a chat's
//!     windows, what it made (pictures, slides, files), speech, a scripted
//!     answer streamed as Hearth streams one (steps, a failed one, a
//!     source, a page, Markdown with a citation), stop, Show steps, models,
//!     attachments and a page's HTML; `POST /standin/copilot`
//!     `{"delay_ms": N}` slows the stream, `{"long_chat": N}` adds a chat
//!     of N long answers (several windows of turns);
//!   - the Library and reader (reader.rs): a small EPUB and PDF in
//!     /Documents/Books, the shelf with the book half read and on a
//!     shelf, opening, chapters as clean HTML, places, shelves;
//!   - Talk (talk.rs): demo's keys released as Hearth's sealed copy, a
//!     direct chat with Ben and a group, sealed with Hearth's own crypto;
//!     sends, reads, typing, favourites, attachments, calls and the live
//!     event stream (`GET /api/v1/events`); Ben answers what demo sends
//!     and calls when a test asks (`POST /standin/talk/ring`).
//!
//!   - Hearth restarting (keep.rs): with `--state DIR` the sessions and the
//!     chunked uploads under way outlive the process, so a test stops it
//!     mid-upload and starts it again; `POST /standin/slow`
//!     `{"chunk_ms": N}` slows each chunk's answer, `GET
//!     /standin/received` counts the chunks this process was sent;
//!     `GET /standin/asked?call=GET /api/v1/notes` counts the API calls
//!     of that method whose path starts so.
//!
//!   - Hearth's real web app (web.rs), with `--web DIR` only: the
//!     built files live Hearth serves (ci/apple/web-app.py fetches them)
//!     at /assets/, its Library (/files/library) and reader
//!     (/reader/<id>) signed in as demo by a cookie, and
//!     `/files/library?time=open`, which times the web reader's open of
//!     the book at its place and posts it to `/standin/web-timing`
//!     (`GET` lists them): the iPhone and iPad budgets' same-device
//!     figure for the native open. Without `--web` those addresses are
//!     plain pages as any other.
//!
//! It is a test tool: a thread per request over one locked state, tokens
//! kept in memory, no TLS. HEARTH_STANDIN_TRACE=1 prints each answer's
//! method, path, status and time, and each event stream opened.

use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use tiny_http::{Header, Method, Request, Response, Server};

mod bell;
mod copilot;
mod dav;
mod files;
mod keep;
mod meet;
mod notes;
mod office;
mod png;
mod reader;
mod shares;
mod signing;
mod talk;
mod tasks;
mod web;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let listen = match args.iter().position(|a| a == "--listen").and_then(|i| args.get(i + 1)) {
        Some(l) => l.clone(),
        None => {
            eprintln!("usage: hearth-standin --listen HOST:PORT");
            std::process::exit(2);
        }
    };
    // Hearth's web app (web.rs), when the budgets' web step asks for it:
    // a folder that is not the app stops the stand-in before it listens,
    // so a job never times half an app.
    let webapp = args.iter().position(|a| a == "--web").and_then(|i| args.get(i + 1)).map(|d| {
        web::WebApp::load(std::path::Path::new(d)).unwrap_or_else(|e| {
            eprintln!("hearth-standin: --web: {e}");
            std::process::exit(1);
        })
    });
    let server = Server::http(&listen).unwrap_or_else(|e| {
        eprintln!("hearth-standin: {listen}: {e}");
        std::process::exit(1);
    });
    // The address bound, port included: `--listen 127.0.0.1:0` takes a
    // free port, and the tests read it from this line (choosing a port
    // themselves and starting the binary on it raced with each other).
    let bound = server.server_addr().to_ip().map(|a| a.to_string()).unwrap_or(listen);
    eprintln!("hearth-standin: listening on {bound}");
    if let Some(dir) = args.iter().position(|a| a == "--state").and_then(|i| args.get(i + 1)) {
        keep::keep_in(std::path::Path::new(dir));
    }
    let mut sessions = web_session();
    sessions.extend(keep::sessions());
    let state = Arc::new(Mutex::new(State {
        asked: HashMap::new(),
        tree: files::Tree::fixed().with_uploads(keep::uploads()),
        notes: notes::Notes::fixed(),
        reports: Vec::new(),
        signins: sessions.len() as u32,
        sessions,
        webapp,
        ..State::default()
    }));
    for req in server.incoming_requests() {
        let state = state.clone();
        // A thread each: a long download never holds up a listing.
        std::thread::spawn(move || handle(&state, req));
    }
}

/// One request: the body read and the answer written outside the lock.
/// Hearth's refusal of a sync API call without its version header (the
/// hello alone is exempt), as Hearth's syncCommon answers it.
fn sync_api_refusal(path: &str, headers: &[(String, String)]) -> Option<(u16, Value)> {
    if !path.starts_with("/api/v1/sync/") || path == "/api/v1/sync/hello" {
        return None;
    }
    match headers.iter().find(|(k, _)| k == "x-hearth-sync-api").map(|(_, v)| v.as_str()) {
        Some("1") => None,
        Some(_) => {
            Some(problem(400, "sync_api_unsupported", "This server does not speak that version of the sync API"))
        }
        None => Some(problem(400, "sync_api_required", "Send X-Hearth-Sync-Api")),
    }
}

fn handle(shared: &Mutex<State>, mut req: Request) {
    let mut body = Vec::with_capacity(req.body_length().unwrap_or(0));
    let _ = req.as_reader().read_to_end(&mut body);
    let url = url::Url::parse(&format!("http://x{}", req.url())).expect("request path");
    let headers: Vec<(String, String)> = req
        .headers()
        .iter()
        .map(|h| (h.field.as_str().as_str().to_ascii_lowercase(), h.value.as_str().to_string()))
        .collect();
    // A chunk's wait and count, before the lock (keep.rs).
    if *req.method() == Method::Put && url.path().starts_with("/api/v1/files/uploads/") {
        keep::chunk_arrived();
    }
    let mut state = shared.lock().unwrap_or_else(|e| e.into_inner());
    if *req.method() == Method::Put && url.path().starts_with("/api/v1/files/") {
        // The line cut with a file under way: this part never arrived.
        match state.parts {
            Some(0) => (state.down, state.parts) = (true, None),
            Some(n) => state.parts = Some(n - 1),
            None => {}
        }
    }
    if state.down && !url.path().starts_with("/standin/") {
        drop(state);
        no_answer(req);
        return;
    }
    // The event stream, written by hand outside the lock: Talk's events
    // (demo's sessions) and Notes' (the pages this session has joined) go
    // down one stream, as Hearth's one stream carries both.
    if *req.method() == Method::Get && url.path() == "/api/v1/events" {
        let bearer = web::token_of(&headers);
        let parent = state.parent_of(&bearer).unwrap_or_default();
        if let Some(user) = state.sessions.get(&parent).cloned() {
            let (tx, rx) = std::sync::mpsc::channel();
            if user == "demo" {
                state.talk.open_stream(talk::DEMO, tx.clone());
            } else {
                let _ = tx.send("event: hello\ndata: {}\n\n".to_string());
            }
            if user == "demo" {
                state.tasks.add_stream(tx.clone());
            }
            state.bell.add_stream(tx.clone());
            state.file_streams.push(tx.clone());
            // Counted as calls are: a test can tell how many streams a
            // device opened.
            *state.asked.entry("GET /api/v1/events".into()).or_default() += 1;
            state.notes.add_stream(&bearer, tx);
            drop(state);
            if std::env::var_os("HEARTH_STANDIN_TRACE").is_some() {
                eprintln!("hearth-standin: event stream for {user}");
            }
            return stream_events(req, rx);
        }
    }
    // A Copilot turn, streamed by hand outside the lock like the events,
    // then kept in its chat.
    if *req.method() == Method::Post && url.path().starts_with("/api/v1/copilot/") {
        let bearer = web::token_of(&headers);
        let parent = state.parent_of(&bearer).unwrap_or_default();
        if state.sessions.contains_key(&parent) {
            let ask: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
            match state.copilot.script(url.path(), &ask) {
                Some(Ok(script)) => {
                    // What a confirmed proposal wrote becomes a file.
                    for (path, bytes) in std::mem::take(&mut state.copilot.written) {
                        state.tree.put(&path, bytes);
                    }
                    let delay = state.copilot.delay_ms;
                    drop(state);
                    stream_script(req, &script, delay, |sent| {
                        shared.lock().unwrap_or_else(|e| e.into_inner()).copilot.kept(&script, sent)
                    });
                    return;
                }
                Some(Err((status, v))) => {
                    drop(state);
                    let _ = req.respond(json_answer(status, &v));
                    return;
                }
                None => {}
            }
        }
    }
    // Hearth's sync API (docs/sync-api.md, 1.2): every call but the hello
    // names its version in X-Hearth-Sync-Api, or is refused before
    // anything else is looked at.
    if let Some((status, v)) = sync_api_refusal(url.path(), &headers) {
        drop(state);
        let _ = req.respond(json_answer(status, &v));
        return;
    }
    let method = req.method().clone();
    let started = std::time::Instant::now();
    if url.path().starts_with("/api/") {
        *state.asked.entry(format!("{method} {}", url.path())).or_default() += 1;
    }
    let answer = state.answer(&method, &url, &headers, body);
    if std::mem::take(&mut state.lost) {
        drop(state);
        no_answer(req);
        return;
    }
    let status = answer.status_code().0;
    if method != Method::Get && url.path().starts_with("/api/v1/files") && (200..300).contains(&status) {
        state.files_changed(&method, url.path());
    }
    drop(state);
    let _ = req.respond(answer);
    // HEARTH_STANDIN_TRACE=1: each answer's method, path, status and time
    // (finding which call a test waited on).
    if std::env::var_os("HEARTH_STANDIN_TRACE").is_some() {
        eprintln!("hearth-standin: {method} {} {status} {:?}", url.path(), started.elapsed());
    }
}

/// What an event stream's channel is sent to end the stream (the network
/// went down): never an event's text.
pub(crate) const END_STREAM: &str = "\0end";

/// Writes an event stream on the raw connection, each event the moment it
/// comes (tiny_http's own responses buffer chunked bodies), with a ping
/// every 20 seconds as Hearth's; ends when the client goes, or when the
/// network is taken away.
///
/// The body is chunked, one chunk an event, as Hearth's own stream is:
/// that is what lets the stand-in end a stream. tiny_http keeps the
/// connection for the client's next request, so dropping the writer
/// closes nothing and a stream with no length would never end for the
/// client; the last chunk does end it.
fn stream_events(req: Request, rx: std::sync::mpsc::Receiver<String>) {
    use std::io::Write;
    let mut w = req.into_writer();
    let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nX-Hearth-API: 1\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n";
    if w.write_all(head.as_bytes()).and_then(|_| w.flush()).is_err() {
        return;
    }
    loop {
        let text = match rx.recv_timeout(std::time::Duration::from_secs(20)) {
            Ok(t) => t,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => "event: ping\ndata: {}\n\n".to_string(),
            Err(_) => return,
        };
        if text == END_STREAM {
            // The last chunk: the client's stream ends here.
            let _ = w.write_all(b"0\r\n\r\n").and_then(|_| w.flush());
            return;
        }
        let chunk = format!("{:x}\r\n{text}\r\n", text.len());
        if w.write_all(chunk.as_bytes()).and_then(|_| w.flush()).is_err() {
            return;
        }
    }
}

/// Writes a Copilot turn's events on the raw connection, one each
/// `delay` ms; a stop (`POST .../stop`) ends it with a stopped run, as
/// Hearth does. `keep` is told how many of the script's events went out
/// before the closing "done" is written: Hearth keeps the turn before it
/// says done, so a client reading the chat on "done" finds it there.
/// The body is chunked and ends with its last chunk, so a reader sees
/// the response end (the raw writer alone leaves the socket open).
fn stream_script(req: Request, s: &copilot::Script, delay: u64, keep: impl FnOnce(usize)) {
    use std::io::Write;
    let mut w = req.into_writer();
    let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nX-Hearth-API: 1\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n";
    let chunk = |w: &mut Box<dyn Write + Send>, data: &[u8]| -> std::io::Result<()> {
        write!(w, "{:x}\r\n", data.len())?;
        w.write_all(data)?;
        w.write_all(b"\r\n")?;
        w.flush()
    };
    if w.write_all(head.as_bytes()).and_then(|_| w.flush()).is_err() {
        keep(0);
        return;
    }
    let mut keep = Some(keep);
    let last = s.events.len().saturating_sub(1);
    for (n, e) in s.events.iter().enumerate() {
        if s.stop.load(std::sync::atomic::Ordering::SeqCst) {
            if let Some(k) = keep.take() {
                k(n);
            }
            let _ = chunk(&mut w, b"data: {\"type\":\"done\"}\n\n");
            break;
        }
        if n == last
            && let Some(k) = keep.take()
        {
            k(s.events.len());
        }
        if chunk(&mut w, e.as_bytes()).is_err() {
            if let Some(k) = keep.take() {
                k(n);
            }
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(delay));
    }
    if let Some(k) = keep.take() {
        k(s.events.len());
    }
    let _ = w.write_all(b"0\r\n\r\n").and_then(|_| w.flush());
}

/// No answer a client can read: hyper (the core's HTTP) fails on it at
/// once and drops the connection, as with no network.
fn no_answer(req: Request) {
    use std::io::Write;
    let mut w = req.into_writer();
    let _ = w.write_all(b"NO NETWORK\r\n\r\n");
    let _ = w.flush();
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

/// Who registered a phone's push token (internal/push).
struct Phone {
    user: String,
    /// Their session; once it is over anybody may take the token.
    session: String,
    /// The phone's key it was registered with.
    key: Option<String>,
}

/// A request's header by its name in small letters.
fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
}

/// Whether `s` is `n` small hex digits, as Hearth has its keys.
fn is_hex(s: &str, n: usize) -> bool {
    s.len() == n && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

#[derive(Default)]
struct State {
    /// How often each API call was made ("GET /api/v1/..."), for
    /// `/standin/asked`.
    asked: HashMap<String, u64>,
    /// The file tree and the shares.
    tree: files::Tree,
    /// Sessions: token -> the user. Each app sign-in gets its own
    /// ("s-<user>-<n>"), as on Hearth; "s-demo" is the web's (web_session).
    sessions: HashMap<String, String>,
    /// Sign-ins made, for unique tokens.
    signins: u32,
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
    /// How many more parts of files sent are taken before the network goes
    /// (`POST /standin/network` `{"up": true, "parts": N}`).
    parts: Option<u32>,
    /// `POST /standin/dav/lose` `{"method": "REPORT"}`: the next DAV
    /// request of that method is done but its answer never arrives (a
    /// network that goes between a write and its answer).
    lose: Option<String>,
    /// `POST /standin/lose` `{"call": "POST /api/v1/tasks"}`: the same for
    /// the next such call of Hearth's API, or the next `times` of them.
    lose_call: Option<(String, u64)>,
    /// The answer being made now is not sent (see `lose`, `lose_call`).
    lost: bool,
    /// The last mailed-code start's state.
    state: String,
    /// Web tickets not used yet.
    tickets: HashSet<String>,
    /// Contacts, calendars and tasks over DAV, and the app passwords.
    dav: dav::Dav,
    /// Notes: notebooks, pages, co-editing and the event stream.
    notes: notes::Notes,
    /// The Library and reader: the shelf, shelves, places.
    library: reader::Library,
    /// Problem reports the apps sent (`GET /standin/reports` lists them).
    reports: Vec<Value>,
    /// The bell: the notifications, their changes and the event stream.
    bell: bell::Bell,
    /// Talk: people with keys, rooms, sealed messages, streams.
    talk: talk::Talk,
    /// The phones registered for push, by their token.
    phones: HashMap<String, Phone>,
    /// The Talk meeting reached by its link (meet.rs).
    meet: meet::Meetings,
    /// Hearth Talk signed in by the Hearth app (the app handoff).
    handoffs: Handoffs,
    /// The Copilot: chats, settings, the scripted answer.
    copilot: copilot::Copilot,
    /// Demo's tasks.
    tasks: tasks::Tasks,
    /// Hearth's web app, with `--web` (web.rs).
    webapp: Option<web::WebApp>,
    /// The web reader's timings its page posted (web.rs).
    web_timings: Vec<Value>,
    /// Every open event stream, for Files' `files` events (a change in
    /// the tree, from any session, as Hearth tells everyone who sees it).
    file_streams: Vec<std::sync::mpsc::Sender<String>>,
}

/// The app handoff as Hearth has it (internal/auth handoff.go): one-time
/// codes made by an app session, and the sessions they gave, each living
/// only while the session that made its code does.
#[derive(Default)]
struct Handoffs {
    made: u32,
    /// code -> the app session that made it.
    codes: std::collections::HashMap<String, String>,
    /// a handed-off session's token -> its parent's.
    children: std::collections::HashMap<String, String>,
}

impl State {
    /// Push registration as Hearth checks it (internal/push): a kind, an
    /// iPhone's environment, none for Android, and the phone's key. The Talk
    /// app's VoIP token is what Ben's calls are pushed to (talk.rs; `POST
    /// /standin/talk/push` lists them).
    fn push_register(&mut self, headers: &[(String, String)], user: &str, token: &str, body: &Value) -> (u16, Value) {
        let kind = body["kind"].as_str().unwrap_or("alert");
        let ios = body["platform"] == "ios";
        let env_ok = if ios {
            matches!(body["environment"].as_str(), Some("production" | "development"))
        } else {
            body["environment"].is_null()
        };
        // A chat token (Talk's notifications of messages) is an iPhone's alone.
        if !matches!(kind, "alert" | "voip" | "chat")
            || (kind == "chat" && !ios)
            || !(ios || body["platform"] == "android")
            || !env_ok
        {
            return problem(400, "bad_device", "Unknown platform, environment, kind or token");
        }
        let key = header(headers, "x-hearth-phone-key");
        if key.is_some_and(|k| !is_hex(k, 64)) {
            return problem(422, "invalid", "validation failed");
        }
        let device = body["token"].as_str().unwrap_or("").to_string();
        // The token of somebody still signed in is the next person's only
        // with the key it was registered with.
        if let Some(had) = self.phones.get(&device)
            && had.user != user
            && self.parent_of(&had.session).is_some_and(|s| self.sessions.contains_key(&s))
            && (key.is_none() || had.key.as_deref() != key)
        {
            return problem(409, "push_token_taken", "This phone's notifications belong to another account");
        }
        self.talk.register_push(kind, &device, user == "demo");
        let phone = Phone { user: user.to_string(), session: token.to_string(), key: key.map(str::to_string) };
        self.phones.insert(device, phone);
        (204, Value::Null)
    }

    /// Tells every open stream that files changed, as Hearth's `files`
    /// event does (its action; the stand-in names no file).
    fn files_changed(&mut self, m: &Method, path: &str) {
        let action = match (m, path) {
            (&Method::Post, "/api/v1/files/folder") => "mkdir",
            (&Method::Post, "/api/v1/files/move") => "move",
            (&Method::Post, "/api/v1/files/copy") => "copy",
            (&Method::Delete, _) => "delete",
            _ => "write",
        };
        let msg = format!("event: files\ndata: {}\n\n", json!({"action": action, "fileId": 0, "name": ""}));
        self.file_streams.retain(|tx| tx.send(msg.clone()).is_ok());
    }

    fn answer(&mut self, m: &Method, url: &url::Url, headers: &[(String, String)], raw: Vec<u8>) -> Answer {
        let text = String::from_utf8_lossy(&raw).to_string();
        if *m == Method::Post && url.path() == "/standin/dav/lose" {
            let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            self.lose = v["method"].as_str().map(str::to_string);
            return json_answer(204, &Value::Null);
        }
        if *m == Method::Post && url.path() == "/standin/lose" {
            let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            self.lose_call = v["call"].as_str().map(|c| (c.to_string(), v["times"].as_u64().unwrap_or(1)));
            return json_answer(204, &Value::Null);
        }
        if let Some((_, left)) = self.lose_call.as_mut().filter(|(c, _)| *c == format!("{m} {}", url.path())) {
            *left -= 1;
            self.lost = true;
            if *left == 0 {
                self.lose_call = None;
            }
        }
        if let Some(res) = self.dav.route(m, url.path(), headers, &text) {
            if self.lose.as_deref() == Some(m.as_str()) {
                self.lose = None;
                self.lost = true;
            }
            return res;
        }
        // The web side a web view sees: the ticket's exchange (a form,
        // answered with a redirect) and a plain page for any web address.
        // Uploads' knobs (keep.rs), before the web's pages.
        if *m == Method::Post && url.path() == "/standin/slow" {
            let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            keep::set_chunk_wait(v["chunk_ms"].as_u64().unwrap_or(0));
            return json_answer(204, &Value::Null);
        }
        // How often the API was asked: `?call=GET /api/v1/notes/sections`
        // counts the calls of that method whose path starts so (a test
        // proving the apps ask no more than they must).
        if *m == Method::Get && url.path() == "/standin/asked" {
            let call = url.query_pairs().find(|(k, _)| k == "call").map(|(_, v)| v.into_owned()).unwrap_or_default();
            let count: u64 = self.asked.iter().filter(|(k, _)| k.starts_with(&call)).map(|(_, n)| n).sum();
            return json_answer(200, &json!({"count": count}));
        }
        if *m == Method::Get && url.path() == "/standin/received" {
            return json_answer(200, &json!({"chunks": keep::chunks_received()}));
        }
        // The web reader's timings, and Hearth's web app when it is served
        // (web.rs), before the plain page for any address.
        if let Some(res) = web::timings(m, url.path(), &text, &mut self.web_timings) {
            return res;
        }
        if let Some(app) = &self.webapp
            && let Some(res) = app.route(
                m,
                url,
                boot("s-demo", Some("demo"), &[]),
                &self.library.place_words(),
                reader::TITLE,
                &mut self.web_timings,
            )
        {
            return res;
        }
        if let Some(res) = self.web(m, url.path(), &text) {
            return res.boxed();
        }
        if *m == Method::Post && url.path() == "/standin/reset" {
            self.asked.clear();
            self.tree = files::Tree::fixed();
            self.dav.reset();
            self.notes.reset();
            self.tasks.reset();
            self.library = reader::Library::fixed();
            self.wiped = false;
            self.down = false;
            self.parts = None;
            self.talk = talk::Talk::seeded();
            self.phones.clear();
            self.lose_call = None;
            self.meet = meet::Meetings::default();
            self.copilot = copilot::Copilot::seeded();
            self.bell.reset();
            self.sessions.extend(web_session());
            return json_answer(204, &Value::Null);
        }
        if *m == Method::Post && url.path() == "/standin/sharing" {
            let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            self.tree.shares.no_links = v["noLinks"].as_bool().unwrap_or(false);
            self.tree.shares.link_password = v["linkPassword"].as_bool().unwrap_or(false);
            self.tree.shares.view_only = v["viewOnly"].as_str().map(String::from);
            return json_answer(204, &Value::Null);
        }
        if *m == Method::Post && url.path() == "/standin/network" {
            let up: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            self.down = !up["up"].as_bool().unwrap_or(true);
            self.parts = up["parts"].as_u64().and_then(|n| u32::try_from(n).ok());
            if self.down {
                // No network ends the open event streams too, as a phone
                // leaving its network does.
                self.notes.end_streams();
                self.talk.end_streams();
            }
            return json_answer(204, &Value::Null);
        }
        // The editor's save (office.rs): the engine's, so no session.
        if *m == Method::Post && url.path() == "/standin/office/save" {
            let body: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            return office::save(&mut self.tree, &body);
        }
        if *m == Method::Post && url.path() == "/standin/copilot" {
            let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            if let Some(ms) = v["delay_ms"].as_u64() {
                self.copilot.delay_ms = ms;
            }
            if let Some(n) = v["unavailable"].as_u64() {
                self.copilot.unavailable = n;
            }
            if let Some(n) = v["long_chat"].as_u64() {
                self.copilot.add_long_chat(n as usize);
            }
            return json_answer(204, &Value::Null);
        }
        if *m == Method::Post && url.path() == "/standin/wipe" {
            self.wiped = true;
            return json_answer(204, &Value::Null);
        }
        // The bearer token (the apps), or the web app's cookie (web.rs).
        let token = web::token_of(headers);
        // A handed-off session (Hearth Talk's) acts as its parent's, ends on
        // its own sign-out, and with its parent.
        if let Some(parent) = self.handoffs.children.get(&token).cloned() {
            if *m == Method::Post && url.path() == "/api/v1/auth/signout" {
                self.handoffs.children.remove(&token);
                return json_answer(204, &Value::Null);
            }
            if !self.sessions.contains_key(&parent) {
                self.handoffs.children.remove(&token);
                let (status, answer) = problem(401, "unauthorized", "Sign in");
                return json_answer(status, &answer);
            }
        }
        // Who the request is: "s-<user>" for any of a user's sessions (the
        // routes below speak of people, not of sessions), or the token as
        // it is ("p-twofa", a sign-in half done). Sign-out and the handoff
        // act on the token itself.
        let session = self.parent_of(&token).unwrap_or_default();
        let signed_in = self.sessions.contains_key(&session);
        let bearer = self.sessions.get(&session).map(|u| format!("s-{u}")).unwrap_or_else(|| session.clone());
        if self.wiped && bearer == "s-wipe" && url.path().starts_with("/api/v1/") {
            let (status, answer) = problem(401, "device_wiped", "This device was wiped");
            return json_answer(status, &answer);
        }
        // The key of a request that makes something (Idempotency-Key).
        let key = header(headers, "idempotency-key");
        if key.is_some_and(|k| !is_hex(k, 32)) {
            let (status, answer) = problem(422, "invalid", "validation failed");
            return json_answer(status, &answer);
        }
        if (signed_in || url.path().starts_with("/standin/notes/"))
            && let Some(res) = self.notes.route(m, url, &token, header(headers, "if-match"), key, &raw)
        {
            return res;
        }
        let body: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        if ((bearer == "s-demo" && signed_in) || url.path().starts_with("/standin/tasks/"))
            && let Some(res) = self.tasks.route(m, url, key, &body)
        {
            return res;
        }
        if signed_in && *m == Method::Post && url.path() == "/api/v1/push/devices" {
            let (status, v) = self.push_register(headers, bearer.trim_start_matches("s-"), &token, &body);
            return json_answer(status, &v);
        }
        if let Some(res) = self.bell.route(m, url, &body, signed_in) {
            return res;
        }
        let host = headers.iter().find(|(k, _)| k == "host").map(|(_, v)| v.as_str()).unwrap_or("127.0.0.1");
        let user = signed_in.then(|| bearer.trim_start_matches("s-"));
        if let Some(res) = self.dav.api(m, url, host, user, &body) {
            return res;
        }
        if url.path().starts_with("/standin/talk/")
            && let Some((status, v)) = self.talk.control(url.path(), &body)
        {
            return json_answer(status, &v);
        }
        if url.path() == "/standin/talk/meeting" {
            let (status, v) = self.meet.control(&body);
            return json_answer(status, &v);
        }
        // A meeting by its link: demo signed in, or a visitor (a guest's
        // token in X-Talk-Guest), as Hearth's public meeting routes.
        if url.path().starts_with("/api/v1/talk/meet/") {
            let guest = headers.iter().find(|(k, _)| k == "x-talk-guest").map(|(_, v)| v.as_str());
            if let Some((status, v)) = self.meet.route(m, url.path(), bearer == "s-demo" && signed_in, guest, &body) {
                return json_answer(status, &v);
            }
        }
        if bearer == "s-demo" && signed_in && url.path().starts_with("/api/v1/talk/") {
            return match self.talk.route(m, url, talk::DEMO, &raw) {
                Some((status, _, Some(bytes))) => {
                    let len = bytes.len();
                    Response::new(
                        status.into(),
                        vec![Header::from_bytes("Content-Type", "application/octet-stream").unwrap()],
                        Box::new(std::io::Cursor::new(bytes)) as Box<dyn std::io::Read + Send>,
                        Some(len),
                        None,
                    )
                }
                Some((status, v, None)) => json_answer(status, &v),
                None => json_answer(404, &json!({"status": 404, "code": "not_found", "message": "Not here"})),
            };
        }
        if signed_in && let Some(res) = office::route(&mut self.tree, m, url.path(), &body) {
            return res;
        }
        if (signed_in || url.path() == "/standin/pdf")
            && let Some(res) = self.tree.signing_route(m, url, &raw)
        {
            return res;
        }
        if signed_in && url.path().starts_with("/api/v1/copilot/pages/") {
            let len = copilot::PAGE.len();
            return Response::new(
                200.into(),
                vec![Header::from_bytes("Content-Type", "text/html; charset=utf-8").unwrap()],
                Box::new(std::io::Cursor::new(copilot::PAGE.as_bytes().to_vec())) as Box<dyn std::io::Read + Send>,
                Some(len),
                None,
            );
        }
        if signed_in {
            let query: HashMap<String, String> =
                url.query_pairs().map(|(k, v)| (k.into_owned(), v.into_owned())).collect();
            if let Some((status, kind, bytes)) = self.copilot.bytes(m.as_str(), url.path(), &query) {
                let len = bytes.len();
                return Response::new(
                    status.into(),
                    vec![Header::from_bytes("Content-Type", kind).unwrap()],
                    Box::new(std::io::Cursor::new(bytes)) as Box<dyn std::io::Read + Send>,
                    Some(len),
                    None,
                );
            }
            if let Some((status, v)) = self.copilot.route(m.as_str(), url.path(), &query, &body) {
                return json_answer(status, &v);
            }
        }
        if signed_in && let Some(res) = self.library.route(m, url.path(), &self.tree, &body) {
            return res;
        }
        if signed_in && let Some(res) = self.tree.route(m, url, headers, raw) {
            return res;
        }
        let (status, answer) = self.route(m, url.path(), &body, &bearer, &token);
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
        // A web page someone shares into Notes (Quick capture): its Open
        // Graph title and picture are what the core reads for the page.
        if *m == Method::Get && path == "/standin/link" {
            let page = "<!doctype html><html><head><title>Plain title</title>\
                 <meta property='og:title' content='Autumn walk in the hills'>\
                 <meta property='og:image' content='/standin/link-picture.png'></head><body>A walk</body></html>";
            return Some(
                Response::from_string(page)
                    .with_header(Header::from_bytes("Content-Type", "text/html; charset=utf-8").unwrap()),
            );
        }
        if *m == Method::Get && path == "/standin/signed-form.pdf" {
            return Some(
                Response::from_data(hearth_core_pdf::corpus::signed_form())
                    .with_header(Header::from_bytes("Content-Type", "application/pdf").unwrap()),
            );
        }
        // A shared page's Download, as Hearth answers it: a file to keep.
        if *m == Method::Get && path == "/standin/shared-file" {
            return Some(
                Response::from_string("The plan")
                    .with_header(Header::from_bytes("Content-Type", "text/plain").unwrap())
                    .with_header(
                        Header::from_bytes("Content-Disposition", "attachment; filename=\"Trip plan.txt\"").unwrap(),
                    ),
            );
        }
        if *m == Method::Get && path == "/standin/link-picture.png" {
            return Some(
                Response::from_data(png::picture(240, 160, [214, 120, 60], [90, 140, 200]))
                    .with_header(Header::from_bytes("Content-Type", "image/png").unwrap()),
            );
        }
        // The stand-in's own controls and checks (`/standin/...`) are no page.
        if *m == Method::Get && !path.starts_with("/api/") && !path.starts_with("/standin/") {
            // Hearth's page as the app's tests need it: its path, a link one
            // page further (the bar's back walks the page's history), and
            // the covered foot the app told it (--app-bottom-inset), shown
            // as text the tests read.
            // Notes' pages look like Hearth's Notes (a notebook's sections
            // and pages, a page open), so the apps' pictures show the place
            // as it is; every other path is a plain page.
            // A shared link's page has a Download and a link that asks for
            // a window of its own.
            let shared = if path.starts_with("/s/") {
                "<p><a href='/standin/shared-file' download>Download</a></p><p><a href='/s/second' target=_blank>New window</a></p>"
            } else {
                ""
            };
            let (title, body) = notes_page(path)
                .or_else(|| office::editor_page(&self.tree, path))
                .unwrap_or_else(|| ("Hearth".into(), "<h1>Hearth</h1>".into()));
            let page = format!(
                "<!doctype html><meta name=viewport content='width=device-width, viewport-fit=cover'><meta name=color-scheme content='light dark'><title>{title} - Hearth</title>\
                 <style>body{{font:16px -apple-system,system-ui,sans-serif;margin:0;padding:12px 16px}}nav a{{display:block;padding:8px 0;color:inherit}}small{{opacity:.6}}</style>\
                 {body}{shared}<p><small>{path}</small></p>\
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

    /// `bearer` is who asks ("s-<user>" when signed in), `token` the very
    /// session's token.
    fn route(&mut self, m: &Method, path: &str, body: &Value, bearer: &str, token: &str) -> (u16, Value) {
        let signed_in = self.parent_of(token).is_some_and(|t| self.sessions.contains_key(&t));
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
            (Method::Post, "/api/v1/auth/app-handoff") if signed_in => {
                if self.handoffs.children.contains_key(token) {
                    // A handed-off session hands nothing on, as on Hearth.
                    return problem(403, "app_only", "Only the Hearth app may do this");
                }
                if body["client"] != "talk" {
                    return problem(422, "invalid", "client must be talk");
                }
                self.handoffs.made += 1;
                let code = format!("handoff-{}-{}", self.handoffs.made, "x".repeat(32));
                self.handoffs.codes.insert(code.clone(), token.to_string());
                (201, json!({"code": code, "expiresIn": 60}))
            }
            (Method::Post, "/api/v1/auth/app-handoff/exchange") => {
                let code = body["code"].as_str().unwrap_or("");
                match self.handoffs.codes.remove(code).and_then(|p| self.sessions.get(&p).cloned().map(|u| (p, u))) {
                    Some((parent, user)) => {
                        let child = format!("{code}-session");
                        self.handoffs.children.insert(child.clone(), parent);
                        (200, boot(&child, Some(&user), &[]))
                    }
                    None => problem(401, "handoff_refused", "Sign in again"),
                }
            }
            (Method::Post, "/api/v1/auth/signout") => {
                // This session alone; a handed-off one of it ends with it.
                self.sessions.remove(token);
                (204, Value::Null)
            }
            (Method::Get, "/api/v1/auth/me") if signed_in => {
                let mut b = boot(token, Some(&bearer[2..]), &[]);
                b["sharing"] = self.tree.shares.rules();
                (200, b)
            }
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
            // The person's time zone (Settings): Send later's times.
            (Method::Get, "/api/v1/me/timezone") if signed_in => (200, json!({"timeZone": "Africa/Lagos"})),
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

    /// The session a token stands for: its own, or its parent's when it
    /// was handed off (None: no token).
    fn parent_of(&self, token: &str) -> Option<String> {
        if token.is_empty() {
            return None;
        }
        Some(self.handoffs.children.get(token).cloned().unwrap_or_else(|| token.to_string()))
    }

    fn signed_in(&mut self, user: &str) -> (u16, Value) {
        self.signins += 1;
        let token = format!("s-{user}-{}", self.signins);
        self.sessions.insert(token.clone(), user.to_string());
        keep::save_sessions(&self.sessions);
        (200, boot(&token, Some(user), &[]))
    }
}

/// "The web": a session of demo's that the tests use to change things as
/// Hearth's web would (token `s-demo`, always there, never one an app
/// gets: each app sign-in has a session of its own).
fn web_session() -> HashMap<String, String> {
    HashMap::from([("s-demo".to_string(), "demo".to_string())])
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
        ("tasks", "Tasks"),
        ("office", "Office"),
        ("spaces", "Spaces"),
        ("talk", "Talk"),
        ("reader", "Library"),
        // The Copilot is on (copilot.rs answers it).
        ("copilot", "Copilot"),
    ]
    .map(|(id, n)| json!({"id": id, "name": n, "path": format!("/{id}")}));
    let mut b = json!({
        "signedIn": user.is_some(), "apps": apps, "unread": 0, "mailUnread": 0, "confirmed": false,
        "copilot": true, "token": token, "pending": pending,
        "theming": {"name": "Hearth", "primary": "#0f6cbd", "slogan": ""}
    });
    if let Some(u) = user {
        let (id, display) = match u {
            "demo" => (1, "Demo Person"),
            "wipe" => (3, "Wiped Device"),
            _ => (2, "Two Factor"),
        };
        b["user"] = json!({"id": id, "username": u, "displayName": display});
        b["office"] = office::capabilities();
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
