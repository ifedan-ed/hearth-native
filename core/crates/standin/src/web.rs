//! Hearth's real web app on the stand-in (`--web DIR`), for the iPhone
//! and iPad budgets' same-device comparison: the native Library's "book
//! opened at its place" against the web reader's, both on one simulator,
//! one book, one place, one server.
//!
//! DIR holds the web app as live Hearth serves it (ci/apple/web-app.py
//! fetches it): `index.html`, the signed-out page with its boot data, and
//! `assets/`, every built file. The stand-in serves:
//!
//!   - `/assets/...`: the built files, cached as Hearth caches them;
//!   - `/files/library` and `/reader/<id>`: the app's page with demo's
//!     boot data in place of the signed-out one, and a session cookie
//!     (the web sends no bearer token; [`token_of`] reads the cookie);
//!   - `/files/library?time=open&run=N`: the same page with a timing
//!     script ([`TIMING`]): a second after "Continue reading" is drawn it
//!     clicks the book, as a person does, and reports how long until the
//!     words shown start at the book's place (`POST /standin/web-timing`;
//!     the job reads them with `GET /standin/web-timing`). On the way it
//!     reports each stage it reaches, and a watcher ([`WATCH`]) reports
//!     any error in the page, so an open that never ends says where it
//!     stopped; the stand-in itself records that it served open N's page.
//!
//! Every other address keeps the stand-in's plain page, which the apps'
//! UI tests read (the Mac's Library opens books in a web view at
//! /reader/<id>): the real app is served only when asked for with
//! `--web`, which only the budgets' web step gives.

use super::{Answer, json_answer};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use tiny_http::{Header, Method, Response};

/// The session cookie the web app's requests carry (the stand-in's own
/// name: Hearth's session cookie is not needed, only a signed-in demo).
pub(crate) const COOKIE: &str = "hearth-standin";
/// The session the web is signed in with (main.rs `web_session`).
const SESSION: &str = "s-demo";
/// The CSRF token the boot gives (the stand-in checks none).
const CSRF: &str = "standin-csrf";

/// The web app as fetched from Hearth.
pub(crate) struct WebApp {
    dir: PathBuf,
    /// index.html before and after its boot element.
    before: String,
    after: String,
    /// The signed-out boot the page came with: its theming is kept, so
    /// the page is drawn in Hearth's own colours.
    boot: Value,
}

/// The boot element Hearth writes into the page (internal/web).
const BOOT_OPEN: &str = r#"<script id="boot" type="application/json">"#;
const BOOT_CLOSE: &str = "</script>";

impl WebApp {
    /// Reads DIR/index.html and finds its boot element; an error says
    /// plainly what is missing, so a job never runs on half an app.
    pub(crate) fn load(dir: &Path) -> Result<WebApp, String> {
        let index = std::fs::read_to_string(dir.join("index.html"))
            .map_err(|e| format!("{}: {e}", dir.join("index.html").display()))?;
        if !dir.join("assets").is_dir() {
            return Err(format!("{}: no assets folder", dir.display()));
        }
        let start = index.find(BOOT_OPEN).ok_or("index.html has no boot element (is it Hearth's served page?)")?;
        let body = start + BOOT_OPEN.len();
        let end = body + index[body..].find(BOOT_CLOSE).ok_or("index.html: the boot element does not end")?;
        let boot: Value =
            serde_json::from_str(&index[body..end]).map_err(|e| format!("index.html: the boot data: {e}"))?;
        Ok(WebApp {
            dir: dir.to_path_buf(),
            before: index[..start].to_string(),
            after: index[end + BOOT_CLOSE.len()..].to_string(),
            boot,
        })
    }

    /// The web app's own answers: its files and its pages. None for any
    /// other request. `signed_in` is demo's boot (main.rs `boot`), `place`
    /// the book's place's first words and `title` its title (the timing
    /// script looks for both). A timed page served is recorded in
    /// `reports` (`{"run", "kind": "served"}`), beside what the page
    /// itself reports: an open with nothing more never ran its scripts.
    pub(crate) fn route(
        &self,
        m: &Method,
        url: &url::Url,
        signed_in: Value,
        place: &str,
        title: &str,
        reports: &mut Vec<Value>,
    ) -> Option<Answer> {
        if *m != Method::Get {
            return None;
        }
        let path = url.path();
        if let Some(name) = path.strip_prefix("/assets/") {
            return Some(self.asset(name));
        }
        let page = path == "/files/library"
            || path.strip_prefix("/reader/").is_some_and(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()));
        if !page {
            return None;
        }
        let timed = url.query_pairs().any(|(k, v)| k == "time" && v == "open");
        if timed {
            let run = url.query_pairs().find(|(k, _)| k == "run").map(|(_, v)| v.into_owned());
            reports.push(json!({"run": run, "kind": "served"}));
        }
        Some(self.page(signed_in, timed.then_some((place, title))))
    }

    /// One built file, cached for a year as Hearth caches /assets/ (their
    /// names carry their content's hash): after the first, uncounted, open
    /// the browser has them, as a returning person's browser does.
    fn asset(&self, name: &str) -> Answer {
        // Only names inside assets/ (no climbing out of it).
        if name.is_empty() || name.split('/').any(|p| p.is_empty() || p == "." || p == "..") {
            return not_found();
        }
        let Ok(bytes) = std::fs::read(self.dir.join("assets").join(name)) else { return not_found() };
        let len = bytes.len();
        Response::new(
            200.into(),
            vec![
                Header::from_bytes("Content-Type", content_type(name)).unwrap(),
                Header::from_bytes("Cache-Control", "public, max-age=31536000, immutable").unwrap(),
            ],
            Box::new(std::io::Cursor::new(bytes)) as Box<dyn std::io::Read + Send>,
            Some(len),
            None,
        )
    }

    /// The app's page signed in as demo, with the watcher and the timing
    /// script when asked (the book's place's words and title). The
    /// watcher is a script of its own, ahead of the timing one: an error
    /// that stops the timing script before it runs (a syntax error, which
    /// cost a whole simulator run) still reaches the job through it.
    fn page(&self, signed_in: Value, timing: Option<(&str, &str)>) -> Answer {
        let mut boot = signed_in;
        // The web is signed in by its cookie, never by a token in the page;
        // Hearth's own theming from the page it served.
        if let Some(o) = boot.as_object_mut() {
            o.remove("token");
            o.insert("csrf".into(), json!(CSRF));
            if let Some(t) = self.boot.get("theming") {
                o.insert("theming".into(), t.clone());
            }
        }
        // JSON inside a script element: "<" written as an escape, so no
        // text in it can end the element.
        let data = boot.to_string().replace('<', "\\u003c");
        let mut html = format!("{}{BOOT_OPEN}{data}{BOOT_CLOSE}{}", self.before, self.after);
        if let Some((place, title)) = timing {
            let script = TIMING
                .replace("__PLACE__", &json!(place).to_string().replace('<', "\\u003c"))
                .replace("__TITLE__", &json!(title).to_string().replace('<', "\\u003c"));
            html = html.replacen("</body>", &format!("<script>{WATCH}</script><script>{script}</script></body>"), 1);
        }
        let len = html.len();
        Response::new(
            200.into(),
            vec![
                Header::from_bytes("Content-Type", "text/html; charset=utf-8").unwrap(),
                Header::from_bytes("Cache-Control", "no-store").unwrap(),
                Header::from_bytes("Set-Cookie", format!("{COOKIE}={SESSION}; Path=/; SameSite=Lax")).unwrap(),
            ],
            Box::new(std::io::Cursor::new(html.into_bytes())) as Box<dyn std::io::Read + Send>,
            Some(len),
            None,
        )
    }
}

/// The session a request speaks for: its bearer token (the apps), else
/// the web app's cookie (empty: none).
pub(crate) fn token_of(headers: &[(String, String)]) -> String {
    if let Some((_, v)) = headers.iter().find(|(k, _)| k == "authorization") {
        return v.trim_start_matches("Bearer ").to_string();
    }
    headers
        .iter()
        .filter(|(k, _)| k == "cookie")
        .flat_map(|(_, v)| v.split(';'))
        .filter_map(|c| c.trim().split_once('='))
        .find(|(k, _)| *k == COOKIE)
        .map(|(_, v)| v.to_string())
        .unwrap_or_default()
}

/// The timings' controls: `POST /standin/web-timing` (the page's reports,
/// kept as sent: its stages, its errors and its open's time) and `GET
/// /standin/web-timing` (all of them with the stand-in's own "served"
/// records, oldest first). None for any other request.
pub(crate) fn timings(m: &Method, path: &str, body: &str, kept: &mut Vec<Value>) -> Option<Answer> {
    if path != "/standin/web-timing" {
        return None;
    }
    Some(match *m {
        Method::Post => match serde_json::from_str::<Value>(body) {
            Ok(v) if v.is_object() => {
                kept.push(v);
                json_answer(204, &Value::Null)
            }
            _ => json_answer(400, &json!({"status": 400, "code": "invalid", "message": "A JSON object"})),
        },
        Method::Get => json_answer(200, &json!({"timings": kept})),
        _ => json_answer(405, &json!({"status": 405, "code": "method", "message": "GET or POST"})),
    })
}

fn not_found() -> Answer {
    json_answer(404, &json!({"status": 404, "code": "not_found", "message": "No such file"}))
}

/// A built file's type by its extension (what Vite writes).
fn content_type(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or("") {
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "wasm" => "application/wasm",
        "json" | "map" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "html" => "text/html; charset=utf-8",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// The watcher, a script of its own ahead of [`TIMING`] on the timed page:
/// it reports (`POST /standin/web-timing`, with the page's ?run=N) that
/// the page ran, in which browser, at what size and whether it is shown
/// (a hidden page's frames and timers are held back), each change of
/// that, and the page's errors (the first twenty: an app that keeps
/// failing must not flood the stand-in). Kept apart from the timing
/// script so that one's own errors, a syntax error included, are seen.
const WATCH: &str = r#"(() => {
  const run = new URLSearchParams(location.search).get('run')
  const post = (o) => fetch('/standin/web-timing', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ run, at: Math.round(performance.now()), ...o }), keepalive: true }).catch(() => {})
  let errors = 0
  const error = (message, where) => { if (errors++ < 20) post({ kind: 'error', message, where }) }
  addEventListener('error', (e) => error(String(e.message), (e.filename || '') + ':' + (e.lineno || 0) + ':' + (e.colno || 0)))
  addEventListener('unhandledrejection', (e) => error('unhandled rejection: ' + String(e.reason && (e.reason.stack || e.reason)), ''))
  post({ kind: 'stage', stage: 'page', agent: navigator.userAgent, size: innerWidth + 'x' + innerHeight, visible: document.visibilityState })
  addEventListener('visibilitychange', () => post({ kind: 'stage', stage: 'visibility', visible: document.visibilityState }))
})()"#;

/// The timing script of `/files/library?time=open&run=N`, run in the page
/// as it loads; each report carries N. It waits for the Library's
/// "Continue reading" card of the book (__TITLE__), then a second more,
/// as the native budget taps a second after its shelf is up (the web
/// readies its reader meanwhile, warm.ts, as the app readies the book).
/// It clicks the card and, each frame, looks at the first block of the
/// book's text on screen: the open ends in the frame where that block
/// starts with the place's words (__PLACE__) and its first character's
/// box is at the column's top (within 2 px), the web's own way of showing
/// a place (Epub.tsx showOffset scrolls the place's character's box to
/// the top). The stand-in's place is a paragraph's start, so its words
/// are that block's first.
///
/// `ms` is that frame's start (the words laid out at the place), within
/// a frame (about 16 ms) of when they were; `painted` the next frame's,
/// when they are on the screen. Not at its place within 10 s: reported
/// with the words shown and no time, never as a time.
///
/// Stages before the click are posted as they are reached ("script",
/// "card"); nothing is posted between the click and the place, so the
/// timed stretch carries no work of the timing's own: what happened in
/// it (when the reader's column appeared, when it first showed words,
/// how many frames ran) comes with the open's report, a failed one too.
const TIMING: &str = r#"(() => {
  const place = __PLACE__, title = __TITLE__
  // The job's number for this open (?run=N), so a tab the browser
  // restores and loads again is never counted as another open.
  const run = new URLSearchParams(location.search).get('run')
  const post = (o) => fetch('/standin/web-timing', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ run, at: Math.round(performance.now()), ...o }), keepalive: true }).catch(() => {})
  const stage = (name, o) => post({ kind: 'stage', stage: name, ...o })
  const frame = () => new Promise((r) => requestAnimationFrame(r))
  // The reader's column and the first block of the book's text on it.
  const shown = () => {
    const sc = document.querySelector('.reader-scroll'), page = document.querySelector('.reader-page.epub')
    if (!sc || !page) return { column: !!sc, page: !!page }
    const top = sc.getBoundingClientRect().top
    for (const el of page.querySelectorAll('h1,h2,h3,h4,h5,h6,p,li,blockquote,pre')) {
      const r = el.getBoundingClientRect()
      if (r.height > 0 && r.bottom > top + 1) return { column: true, page: true, text: el.textContent.replace(/\s+/g, ' ').trim(), top: first(el) - top }
    }
    return { column: true, page: true }
  }
  // first is the top of a block's first character's box: where the web
  // puts a place (its line's text at the column's top; the block's own
  // box starts the line's half leading higher).
  const first = (el) => {
    const walk = document.createTreeWalker(el, NodeFilter.SHOW_TEXT)
    for (let n = walk.nextNode(); n; n = walk.nextNode()) {
      const i = n.data.search(/\S/)
      if (i < 0) continue
      const r = document.createRange()
      r.setStart(n, i)
      r.setEnd(n, i + 1)
      return (r.getClientRects()[0] ?? r.getBoundingClientRect()).top
    }
    return el.getBoundingClientRect().top
  }
  const time = async () => {
    const t0 = performance.now()
    stage('script', { visible: document.visibilityState })
    const label = 'Continue ' + title
    const buttons = () => [...document.querySelectorAll('button[aria-label]')]
    const find = () => buttons().find((b) => b.getAttribute('aria-label') === label)
    let card
    while (!(card = find())) {
      if (performance.now() - t0 > 20000) {
        return post({ kind: 'open', error: 'no Continue reading card for ' + title + ' in 20 s', path: location.pathname, labels: buttons().slice(0, 12).map((b) => b.getAttribute('aria-label')) })
      }
      await frame()
    }
    const shelf = performance.now() - t0
    stage('card', { shelf, visible: document.visibilityState })
    await new Promise((r) => setTimeout(r, 1000))
    const start = performance.now()
    card.click()
    // What the timed stretch saw, for the report (no posts inside it).
    let s = null, frames = 0, column = null, words = null
    for (;;) {
      await frame()
      frames++
      s = shown()
      const now = performance.now() - start
      if (s.column && column === null) column = now
      if (s.text && words === null) words = now
      if (s.text && s.text.startsWith(place) && Math.abs(s.top) < 2) break
      if (now > 10000) {
        return post({ kind: 'open', atPlace: false, place, words: s.text ? s.text.slice(0, 48) : '', top: s.top ?? null, error: 'not at its place in 10 s', path: location.pathname, column: s.column, page: s.page, columnAt: column, wordsAt: words, frames, visible: document.visibilityState })
      }
    }
    const ms = performance.now() - start
    await frame()
    post({ kind: 'open', ms, painted: performance.now() - start, shelf, atPlace: true, place, words: s.text.slice(0, 48), top: s.top, columnAt: column, wordsAt: words, frames })
  }
  if (document.readyState === 'loading') addEventListener('DOMContentLoaded', time)
  else time()
})()"#;
