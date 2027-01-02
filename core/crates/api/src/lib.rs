//! hearth-core-api: the one way the core talks to Hearth.
//!
//! The transport is written here by hand (headers, the app session's
//! token, errors); the types and one call per operation are generated
//! from Hearth's OpenAPI document by build.rs (see there for why), so a
//! server change that breaks the core is a compile error.
//!
//! Every request carries:
//!   - `X-Hearth-Client: app`: Hearth then makes app sessions (the token in
//!     the answer, never a cookie), so no CSRF token is ever needed;
//!   - `X-Hearth-App: <platform>/<build>`: the server refuses a build older
//!     than its minimum with 426 `app_update_required`, which becomes
//!     [`Error::UpdateRequired`] and the app's "Update Hearth" screen;
//!   - `Authorization: Bearer <token>` once signed in.
//!
//! Only a 401 with the code `unauthorized` means the session is gone
//! ([`Error::SignedOut`]); a 401 `device_wiped` means the device was wiped
//! from Hearth ([`Error::Wiped`]: everything of the account on the device
//! goes, not only the session); a wrong password or code is an ordinary
//! [`Error::Api`]. Network trouble is [`Error::Offline`], never a sign-out:
//! the apps stay signed in until the person signs out.
//!
//! Files' bytes (uploads, an upload's chunks, downloads and their ranges)
//! go on a client of their own, over [`BULK_TRANSPORT`]: HTTP/1.1, one
//! connection per request in flight. Calls, the event stream and
//! everything else stay on the main client (HTTP/2 where Hearth offers it).

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Duration;

include!(concat!(env!("OUT_DIR"), "/generated.rs"));

mod live;
mod sse;
pub use live::{Heard, Live, Subscription, Tap};
pub use sse::{Event, EventStream, IDLE};

/// The API version this core is built against (Hearth's `X-Hearth-API`).
pub const API_VERSION: u32 = 1;

/// The sync API version this core speaks (Hearth's `X-Hearth-Sync-Api`,
/// sent on every sync call but the hello).
pub const SYNC_API_VERSION: &str = "1";

/// The longest a file's transfer may take as a whole.
const BULK_LIMIT: Duration = Duration::from_secs(3600);

/// What went wrong with a call, in the terms the apps act on.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum Error {
    /// Hearth could not be reached (no network, a timeout, TLS trouble).
    #[error("Hearth is not reachable")]
    Offline,
    /// Hearth says the session is gone: the app signs out.
    #[error("signed out")]
    SignedOut,
    /// Hearth wiped this device (an admin or the person, from Hearth): the
    /// app deletes everything it holds for the account, then signs out.
    #[error("this device was wiped")]
    Wiped,
    /// This build is older than the server accepts.
    #[error("update the app")]
    UpdateRequired,
    /// Hearth refused the request; `message` is Hearth's own words.
    #[error("{message}")]
    Api {
        /// The HTTP status.
        status: u16,
        /// Hearth's error code (`invalid`, `throttled`, ...).
        code: String,
        /// Hearth's message, shown where the request was made.
        message: String,
    },
    /// An answer did not have the shape of the document (a bug).
    #[error("unexpected answer: {0}")]
    Decode(String),
    /// A file on the device could not be read or written.
    #[error("on this device: {0}")]
    Local(String),
}

impl Error {
    fn encode(e: serde_json::Error) -> Self {
        Error::Decode(format!("encoding a request: {e}"))
    }

    /// Whether the error is one that passes: Hearth could not be reached,
    /// or could not answer now (a server error, too many requests, a
    /// timeout). What was being sent is kept and tried again; anything
    /// else is an answer that trying again will not change.
    pub fn passing(&self) -> bool {
        match self {
            Error::Offline => true,
            Error::Api { status, .. } => *status >= 500 || matches!(status, 408 | 429),
            _ => false,
        }
    }
}

/// Who is calling: written into `X-Hearth-App`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppId {
    /// `ios`, `ipados`, `macos` or `android`.
    pub platform: String,
    /// The build number (CFBundleVersion, versionCode).
    pub build: u32,
}

/// How files' bytes travel to and from Hearth (the bulk client's protocol).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BulkTransport {
    /// HTTP/1.1 only: each request in flight on a TCP connection of its
    /// own, so the receiver's buffers (the kernel's, grown as the line
    /// asks) are the only window.
    Http1,
    /// HTTP/2 with these receive windows (bytes) for what the core
    /// downloads; an upload's window is the server's to give, never these.
    /// For measurements only: the apps use [`BULK_TRANSPORT`].
    Http2 {
        /// The window of one stream (one download or range).
        stream_window: u32,
        /// The window of the connection, shared by its streams.
        connection_window: u32,
    },
}

/// The bulk transport the apps use: HTTP/1.1, chosen by measurement
/// (Hearth behind Caddy 2.11, 1 Gbit line, 150 ms round trip;
/// docs/decisions.md, "Files' bytes over HTTP/1.1"):
///   - uploads over HTTP/2 are held by the server's receive window (Go's
///     HTTP/2 server: 1 MiB per connection, shared by its streams), so a
///     chunked upload moved 6.8 MB/s however many chunks went at once;
///     over HTTP/1.1 each chunk has its own connection and window, and six
///     at once moved 47 to 50 MB/s;
///   - downloads over HTTP/2 share one connection (and its congestion
///     window): four ranges at once moved 27 MB/s, the same as one stream,
///     where four over HTTP/1.1 moved 49 MB/s; and HTTP/2's default 2 MiB
///     window of this client held one stream to 2 MiB a round trip.
pub const BULK_TRANSPORT: BulkTransport = BulkTransport::Http1;

/// A client of one Hearth. Cheap to clone; clones share the connection
/// pools and the token.
#[derive(Clone)]
pub struct Client {
    /// Calls and the event stream.
    http: reqwest::Client,
    /// Files' bytes: uploads, chunks, downloads, ranges ([`BULK_TRANSPORT`]).
    bulk: reqwest::Client,
    base: url::Url,
    app: String,
    token: Arc<RwLock<Option<String>>>,
    over: Arc<AtomicBool>,
    server_api: Arc<AtomicU32>,
}

impl Client {
    /// A client for the Hearth at `origin` (`https://hearth.example`).
    pub fn new(origin: &str, app: &AppId) -> Result<Self, Error> {
        Self::build(origin, app, BULK_TRANSPORT, None)
    }

    /// A client whose files' bytes go over `bulk` and that also trusts the
    /// certificate authority `root_pem` (a test server's, a measuring rig's
    /// own): for tests and measurements only, never the apps.
    #[cfg(any(test, feature = "measure"))]
    pub fn for_measurement(
        origin: &str,
        app: &AppId,
        bulk: BulkTransport,
        root_pem: Option<&[u8]>,
    ) -> Result<Self, Error> {
        let root = root_pem
            .map(reqwest::Certificate::from_pem)
            .transpose()
            .map_err(|e| Error::Decode(format!("root certificate: {e}")))?;
        Self::build(origin, app, bulk, root)
    }

    /// The two clients: calls, and files' bytes over `bulk`.
    fn build(
        origin: &str,
        app: &AppId,
        bulk: BulkTransport,
        root: Option<reqwest::Certificate>,
    ) -> Result<Self, Error> {
        let mut base = url::Url::parse(origin).map_err(|e| Error::Decode(format!("origin: {e}")))?;
        base.set_path("/api/v1/");
        // What both clients share: the connect timeout, the user agent and
        // (tests, measurements) an extra root.
        let common = || {
            let b = reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(10))
                // A long wait (sync's /sync/wait) or a file's bytes set their
                // own timeout per call.
                .timeout(Duration::from_secs(60))
                .user_agent(format!("hearth-native/{} ({})", env!("CARGO_PKG_VERSION"), app.platform));
            match &root {
                Some(r) => b.add_root_certificate(r.clone()),
                None => b,
            }
        };
        let made = |b: reqwest::ClientBuilder| b.build().map_err(|e| Error::Decode(format!("http client: {e}")));
        let http = made(common())?;
        let bulk = made(match bulk {
            BulkTransport::Http1 => common().http1_only(),
            BulkTransport::Http2 { stream_window, connection_window } => common()
                .http2_initial_stream_window_size(stream_window)
                .http2_initial_connection_window_size(connection_window),
        })?;
        Ok(Client {
            http,
            bulk,
            base,
            app: format!("{}/{}", app.platform, app.build),
            token: Arc::new(RwLock::new(None)),
            over: Arc::new(AtomicBool::new(false)),
            server_api: Arc::new(AtomicU32::new(0)),
        })
    }

    /// The same client with its own token, for a step that must not touch
    /// the shared one (the second factor's pending sign-in).
    pub fn with_token(&self, token: &str) -> Self {
        self.with_session(Some(token.to_string()))
    }

    /// The same server for another session (`None`: signed out), apart from
    /// this one: neither's token or end is the other's.
    pub fn with_session(&self, token: Option<String>) -> Self {
        Client { token: Arc::new(RwLock::new(token)), over: Arc::new(AtomicBool::new(false)), ..self.clone() }
    }

    /// Ends this client and its clones: the session they were made for is
    /// over on this device. They ask Hearth nothing more, and an answer
    /// still on its way counts as none, so work left from one person's
    /// session neither goes on as the next one's nor ends theirs.
    pub fn end(&self) {
        self.over.store(true, Ordering::SeqCst);
    }

    /// Whether this client's session is over on this device.
    pub fn is_over(&self) -> bool {
        self.over.load(Ordering::SeqCst)
    }

    /// [`Error::Offline`] once the session is over.
    pub(crate) fn going(&self) -> Result<(), Error> {
        if self.is_over() { Err(Error::Offline) } else { Ok(()) }
    }

    /// Whether this client carries `token`.
    pub fn carries(&self, token: Option<&str>) -> bool {
        self.token.read().unwrap_or_else(|e| e.into_inner()).as_deref() == token
    }

    /// Sets or clears the Bearer token every later call carries.
    pub fn set_token(&self, token: Option<String>) {
        *self.token.write().unwrap_or_else(|e| e.into_inner()) = token;
    }

    /// Whether a token is set.
    pub fn has_token(&self) -> bool {
        self.token.read().unwrap_or_else(|e| e.into_inner()).is_some()
    }

    /// The server this client talks to, as an origin (`https://host`, with
    /// the port when it is not the scheme's own): what a kept session is
    /// bound to (hearth-core-session).
    pub fn origin(&self) -> String {
        self.base.origin().ascii_serialization()
    }

    /// The server's API version from its last answer (0 before any).
    pub fn server_api(&self) -> u32 {
        self.server_api.load(Ordering::Relaxed)
    }

    /// The address of a path under the site's root (`/connect/...`).
    pub fn site_url(&self, path: &str) -> String {
        let mut u = self.base.clone();
        u.set_path(path);
        u.to_string()
    }

    /// One JSON call: the generated functions all come here.
    async fn call<T: serde::de::DeserializeOwned>(
        &self,
        method: reqwest::Method,
        path: &str,
        query: &[(&str, String)],
        headers: &[(&str, String)],
        body: Option<serde_json::Value>,
    ) -> Result<T, Error> {
        let res = self.send(method, path, query, headers, body).await?;
        let status = res.status().as_u16();
        let bytes = res.bytes().await.map_err(|_| Error::Offline)?;
        decode(path, status, &bytes)
    }

    /// A call that may answer 304: the generated calls of operations
    /// whose document lists a 304 come here. The validator to send next
    /// time is the answer's ETag.
    async fn call_conditional<T: serde::de::DeserializeOwned>(
        &self,
        method: reqwest::Method,
        path: &str,
        query: &[(&str, String)],
        headers: &[(&str, String)],
        body: Option<serde_json::Value>,
    ) -> Result<Conditional<T>, Error> {
        let res = self.send(method, path, query, headers, body).await?;
        let status = res.status().as_u16();
        if status == 304 {
            return Ok(Conditional::NotModified);
        }
        let etag = res.headers().get("ETag").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
        let bytes = res.bytes().await.map_err(|_| Error::Offline)?;
        Ok(Conditional::Fresh { etag, body: decode(path, status, &bytes)? })
    }

    /// Sends one request with the app's headers and token; records the
    /// server's API version. Tried again while Hearth's front answers for
    /// it ([`Client::send_through_restarts`]).
    async fn send(
        &self,
        method: reqwest::Method,
        path: &str,
        query: &[(&str, String)],
        headers: &[(&str, String)],
        body: Option<serde_json::Value>,
    ) -> Result<reqwest::Response, Error> {
        self.send_through_restarts(&method, || self.builder(method.clone(), path, query, headers, body.clone())).await
    }

    /// Sends the request `make` builds, and builds and sends it again,
    /// after each of [`RESTART_WAITS`], while the answer is the front's
    /// rather than Hearth's ([`front_answered`]): Hearth being replaced by
    /// a deploy or restarting answers that way for a few seconds, and a
    /// call that waits through it succeeds where it would have shown
    /// "Hearth could not do this". The last such answer is returned as it
    /// is (and becomes the call's error). Records the server's API version.
    async fn send_through_restarts(
        &self,
        method: &reqwest::Method,
        make: impl Fn() -> Result<reqwest::RequestBuilder, Error>,
    ) -> Result<reqwest::Response, Error> {
        let mut waits = RESTART_WAITS.iter();
        loop {
            let res = make()?.send().await.map_err(|_| Error::Offline)?;
            self.going()?;
            self.note_api(res.headers());
            let kind = res.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok());
            if front_answered(method, res.status().as_u16(), kind)
                && let Some(wait) = waits.next()
            {
                tokio::time::sleep(*wait).await;
                continue;
            }
            return Ok(res);
        }
    }

    /// One request with the app's headers, the token and a JSON body,
    /// ready to send (`send`, and `open_stream` with its own timeout).
    fn builder(
        &self,
        method: reqwest::Method,
        path: &str,
        query: &[(&str, String)],
        headers: &[(&str, String)],
        body: Option<serde_json::Value>,
    ) -> Result<reqwest::RequestBuilder, Error> {
        self.going()?;
        let url = self.base.join(path.trim_start_matches('/')).map_err(|e| Error::Decode(format!("path: {e}")))?;
        let mut req = self.http.request(method, url).header("X-Hearth-Client", "app").header("X-Hearth-App", &self.app);
        if !query.is_empty() {
            req = req.query(query);
        }
        // Hearth's sync API wants its version on every call but the hello
        // (docs/sync-api.md in Hearth, 1.2): without it the device grant is
        // refused with 400 sync_api_required.
        if path.trim_start_matches('/').starts_with("sync/") {
            req = req.header("X-Hearth-Sync-Api", SYNC_API_VERSION);
        }
        for (k, v) in headers {
            req = req.header(*k, v);
        }
        if let Some(t) = self.token.read().unwrap_or_else(|e| e.into_inner()).as_deref() {
            req = req.bearer_auth(t);
        }
        if let Some(b) = body {
            req = req.json(&b);
        }
        Ok(req)
    }

    fn note_api(&self, headers: &reqwest::header::HeaderMap) {
        if let Some(v) = headers.get("X-Hearth-API").and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok()) {
            self.server_api.store(v, Ordering::Relaxed);
        }
    }

    /// A stream operation's request, complete with the app's headers and
    /// the token as they are now (generated `<id>_request` calls).
    fn raw_request(
        &self,
        method: &str,
        path: &str,
        query: &[(&str, String)],
        headers: &[(&str, String)],
    ) -> RawRequest {
        let mut url = self.base.join(path.trim_start_matches('/')).expect("a generated path joins the base");
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query.iter().map(|(k, v)| (*k, v.as_str())));
        }
        let mut h: Vec<(String, String)> =
            vec![("X-Hearth-Client".into(), "app".into()), ("X-Hearth-App".into(), self.app.clone())];
        if let Some(t) = self.token.read().unwrap_or_else(|e| e.into_inner()).as_deref() {
            h.push(("Authorization".into(), format!("Bearer {t}")));
        }
        h.extend(headers.iter().map(|(k, v)| (k.to_string(), v.clone())));
        RawRequest { method: method.into(), url: url.to_string(), headers: h }
    }

    /// Sends a raw request with `len` bytes of `file` from `offset` as its
    /// body (an upload or a chunk), streamed: never more than a buffer of
    /// it in memory.
    pub async fn send_file(&self, req: &RawRequest, file: &Path, offset: u64, len: u64) -> Result<RawAnswer, Error> {
        self.send_file_counted(req, file, offset, len, &Arc::new(AtomicU64::new(0))).await
    }

    /// [`Client::send_file`], adding each part of the body to `sent` as it
    /// goes out (an upload's progress, read by whoever shows it; the bytes
    /// are counted as the transport takes them, so the last buffer's worth
    /// may still be on its way).
    pub async fn send_file_counted(
        &self,
        req: &RawRequest,
        file: &Path,
        offset: u64,
        len: u64,
        sent: &Arc<AtomicU64>,
    ) -> Result<RawAnswer, Error> {
        use tokio::io::{AsyncReadExt, AsyncSeekExt};
        let mut f = tokio::fs::File::open(file).await.map_err(|e| Error::Local(format!("{}: {e}", file.display())))?;
        f.seek(std::io::SeekFrom::Start(offset)).await.map_err(|e| Error::Local(e.to_string()))?;
        let counted = Counted { inner: f.take(len), sent: sent.clone() };
        let body = reqwest::Body::wrap_stream(tokio_util::io::ReaderStream::with_capacity(counted, 1 << 20));
        let res = self
            .bulk_builder(req)?
            .header(reqwest::header::CONTENT_LENGTH, len)
            .body(body)
            // A chunk on a slow line: no total timeout, only the connect one.
            .timeout(Duration::from_secs(3600))
            .send()
            .await
            .map_err(|_| Error::Offline)?;
        self.going()?;
        self.note_api(res.headers());
        let status = res.status().as_u16();
        let headers = answer_headers(res.headers());
        let body = res.bytes().await.map_err(|_| Error::Offline)?.to_vec();
        Ok(RawAnswer { status, headers, body })
    }

    /// Sends a raw request and writes a 2xx answer's body to `dest`
    /// (appending when the answer is 206 to a Range), streamed. Other
    /// answers keep their body in the RawAnswer for [`decode`].
    pub async fn fetch_to(&self, req: &RawRequest, dest: &Path) -> Result<RawAnswer, Error> {
        self.fetch_to_with(req, dest, &|_| {}).await
    }

    /// [`Client::fetch_to`], telling `progress` the bytes written so far
    /// (about every megabyte).
    pub async fn fetch_to_with(
        &self,
        req: &RawRequest,
        dest: &Path,
        progress: &(dyn Fn(u64) + Send + Sync),
    ) -> Result<RawAnswer, Error> {
        self.fetch_built(self.bulk_builder(req)?, dest, BULK_LIMIT, progress).await
    }

    /// [`Client::fetch_to`] for a file somebody waits for on the screen:
    /// once Hearth is silent for `quiet`, before its answer or within it,
    /// the fetch ends as [`Error::Offline`], to be asked for again. On a
    /// connection that died without a word it would wait for an hour.
    pub async fn fetch_to_within(&self, req: &RawRequest, dest: &Path, quiet: Duration) -> Result<RawAnswer, Error> {
        self.fetch_built(self.bulk_builder(req)?, dest, quiet, &|_| {}).await
    }

    /// Sends a raw request with `body` as its JSON body and writes a 2xx
    /// answer's bytes to `dest`, as [`Client::fetch_to`]: for a call whose
    /// question is JSON and whose answer is a file (speech's audio).
    pub async fn fetch_json_to(
        &self,
        req: &RawRequest,
        body: &serde_json::Value,
        dest: &Path,
    ) -> Result<RawAnswer, Error> {
        let b = self.bulk_builder(req)?.json(body);
        self.fetch_built(b, dest, BULK_LIMIT, &|_| {}).await
    }

    /// A GET of a third party's address (Talk's GIFs: GIPHY's search and
    /// pictures, which GIPHY's rules have each device load from GIPHY):
    /// the shared connection pool, but none of the app's headers and never
    /// the token, and the answer is not read as Hearth's (no API version
    /// is taken from it). The body comes back in memory; one longer than
    /// `max` bytes is refused rather than read on.
    pub async fn third_party_get(&self, url: &str, max: usize) -> Result<RawAnswer, Error> {
        let mut res = self.http.get(url).send().await.map_err(|_| Error::Offline)?;
        let status = res.status().as_u16();
        let headers = answer_headers(res.headers());
        let mut body = Vec::new();
        while let Some(chunk) = res.chunk().await.map_err(|_| Error::Offline)? {
            if body.len() + chunk.len() > max {
                return Err(Error::Decode(format!("larger than {max} bytes")));
            }
            body.extend_from_slice(&chunk);
        }
        Ok(RawAnswer { status, headers, body })
    }

    /// Sends a built request and writes a 2xx answer's body to `dest`
    /// (appending a 206), streamed, telling `progress` the bytes written;
    /// given up when nothing comes for `quiet`.
    async fn fetch_built(
        &self,
        b: reqwest::RequestBuilder,
        dest: &Path,
        quiet: Duration,
        progress: &(dyn Fn(u64) + Send + Sync),
    ) -> Result<RawAnswer, Error> {
        let sent = tokio::time::timeout(quiet, b.timeout(BULK_LIMIT).send()).await;
        let mut res = sent.map_err(|_| Error::Offline)?.map_err(|_| Error::Offline)?;
        self.going()?;
        self.note_api(res.headers());
        let status = res.status().as_u16();
        let headers = answer_headers(res.headers());
        if !(200..300).contains(&status) {
            let body = res.bytes().await.map_err(|_| Error::Offline)?.to_vec();
            return Ok(RawAnswer { status, headers, body });
        }
        let out = tokio::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .append(status == 206)
            .truncate(status != 206)
            .open(dest)
            .await
            .map_err(|e| Error::Local(format!("{}: {e}", dest.display())))?;
        // The body is read on a task of the runtime's own, not in this
        // future: an app awaits this through its foreign executor (UniFFI),
        // and every network read would otherwise wake that executor and
        // cross into the app and back (on a phone, that halved a
        // download's speed). This future wakes only for the progress, about
        // once a megabyte, and at the end.
        let (tx, mut rx) = tokio::sync::watch::channel(0u64);
        let reader = tokio::spawn(async move {
            use tokio::io::AsyncWriteExt;
            // One write to the file per megabyte, not per network read
            // (each write of tokio's file is a trip to its blocking pool).
            let mut out = tokio::io::BufWriter::with_capacity(1 << 20, out);
            let (mut written, mut told) = (0u64, 0u64);
            loop {
                let read = tokio::time::timeout(quiet, res.chunk()).await.map_err(|_| Error::Offline)?;
                let Some(chunk) = read.map_err(|_| Error::Offline)? else { break };
                out.write_all(&chunk).await.map_err(|e| Error::Local(e.to_string()))?;
                written += chunk.len() as u64;
                if written - told >= 1 << 20 {
                    told = written;
                    let _ = tx.send(written);
                }
            }
            out.flush().await.map_err(|e| Error::Local(e.to_string()))?;
            Ok::<(), Error>(())
        });
        // Dropping this future (the app cancelled the download) stops the
        // task too.
        let _stop = AbortOnDrop(reader.abort_handle());
        tokio::pin!(reader);
        loop {
            tokio::select! {
                done = &mut reader => {
                    done.map_err(|e| Error::Local(format!("download task: {e}")))??;
                    break;
                }
                Ok(()) = rx.changed() => progress(*rx.borrow_and_update()),
            }
        }
        Ok(RawAnswer { status, headers, body: Vec::new() })
    }

    /// One range of a download: sends `req` asking for `len` bytes at
    /// `offset` and, when Hearth answers 206 for exactly that range, writes
    /// them into `dest` at `offset` (the file already has its full length),
    /// adding each read's bytes to `got`; answers whether it wrote them.
    /// Any other answer comes back with its body unread and nothing
    /// written: a 200 means Hearth sent the whole file instead (no ranges),
    /// a 206 of another range a file of another length now; the caller
    /// decides. Runs on the caller's task: the core spawns each range on
    /// its runtime.
    pub async fn fetch_range_to(
        &self,
        req: &RawRequest,
        dest: &Path,
        offset: u64,
        len: u64,
        got: &AtomicU64,
    ) -> Result<(RawAnswer, bool), Error> {
        use tokio::io::{AsyncSeekExt, AsyncWriteExt};
        let range = format!("bytes={offset}-{}", offset + len - 1);
        let mut res = self
            .bulk_builder(req)?
            .header("Range", range)
            .timeout(Duration::from_secs(3600))
            .send()
            .await
            .map_err(|_| Error::Offline)?;
        self.going()?;
        self.note_api(res.headers());
        let status = res.status().as_u16();
        let headers = answer_headers(res.headers());
        let answer = RawAnswer { status, headers, body: Vec::new() };
        // Exactly the range asked for, or the bytes would land elsewhere.
        let want = format!("bytes {offset}-{}/", offset + len - 1);
        if status != 206 || !answer.header("content-range").is_some_and(|r| r.starts_with(&want)) {
            return Ok((answer, false));
        }
        let mut out = tokio::fs::OpenOptions::new()
            .write(true)
            .open(dest)
            .await
            .map_err(|e| Error::Local(format!("{}: {e}", dest.display())))?;
        out.seek(std::io::SeekFrom::Start(offset)).await.map_err(|e| Error::Local(e.to_string()))?;
        // One write per megabyte, not per network read (as fetch_to_with).
        let mut out = tokio::io::BufWriter::with_capacity(1 << 20, out);
        let mut written = 0u64;
        while let Some(chunk) = res.chunk().await.map_err(|_| Error::Offline)? {
            out.write_all(&chunk).await.map_err(|e| Error::Local(e.to_string()))?;
            written += chunk.len() as u64;
            got.fetch_add(chunk.len() as u64, Ordering::Relaxed);
        }
        out.flush().await.map_err(|e| Error::Local(e.to_string()))?;
        // A connection that ended early is the network's, tried again.
        if written != len {
            return Err(Error::Offline);
        }
        Ok((answer, true))
    }

    /// A raw request on the main client (the event stream).
    fn raw_builder(&self, req: &RawRequest) -> Result<reqwest::RequestBuilder, Error> {
        self.raw_on(&self.http, req)
    }

    /// A raw request carrying a file's bytes, on the bulk client.
    fn bulk_builder(&self, req: &RawRequest) -> Result<reqwest::RequestBuilder, Error> {
        self.raw_on(&self.bulk, req)
    }

    fn raw_on(&self, http: &reqwest::Client, req: &RawRequest) -> Result<reqwest::RequestBuilder, Error> {
        self.going()?;
        let method = reqwest::Method::from_bytes(req.method.as_bytes()).map_err(|e| Error::Decode(e.to_string()))?;
        let mut b = http.request(method, &req.url);
        for (k, v) in &req.headers {
            b = b.header(k, v);
        }
        Ok(b)
    }
}

/// Aborts a spawned task when dropped.
struct AbortOnDrop(tokio::task::AbortHandle);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// A conditional call's answer.
#[derive(Debug, Clone, PartialEq)]
pub enum Conditional<T> {
    /// 304: what was sent as If-None-Match is still current.
    NotModified,
    /// A new answer and its validator (the ETag, quoted as sent).
    Fresh {
        /// The validator for the next If-None-Match.
        etag: String,
        /// The answer.
        body: T,
    },
}

/// A request whose body or answer is a file's bytes, complete (address,
/// the app's headers, the token, conditions), so that whoever sends it
/// needs nothing else: the core's own transport ([`Client::send_file`],
/// [`Client::fetch_to`]) or the platform's background transfer (a
/// background URLSession keeps going while the app is not running).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawRequest {
    /// `GET`, `PUT`, `POST`.
    pub method: String,
    /// The full address, query included.
    pub url: String,
    /// Every header to send.
    pub headers: Vec<(String, String)>,
}

/// What came back for a [`RawRequest`]: status, the headers the core reads
/// (ETag, Content-Range) and, unless it was written to a file, the body.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RawAnswer {
    /// The HTTP status.
    pub status: u16,
    /// Header names in lower case.
    pub headers: Vec<(String, String)>,
    /// The body (empty when it went to a file).
    pub body: Vec<u8>,
}

impl RawAnswer {
    /// A header's value by its lower-case name.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }

    /// Reads a JSON answer, or Hearth's refusal in the apps' terms.
    pub fn decode<T: serde::de::DeserializeOwned>(&self, what: &str) -> Result<T, Error> {
        decode(what, self.status, &self.body)
    }

    /// A call's error as an answer, so one place judges both: offline is
    /// status 0; a refusal keeps its status and words.
    pub fn from_error(e: &Error) -> Self {
        match e {
            Error::Api { status, code, message } => RawAnswer {
                status: *status,
                headers: Vec::new(),
                body: serde_json::to_vec(&serde_json::json!({"status": status, "code": code, "message": message}))
                    .unwrap_or_default(),
            },
            Error::SignedOut => RawAnswer {
                status: 401,
                headers: Vec::new(),
                body: br#"{"status":401,"code":"unauthorized","message":"signed out"}"#.to_vec(),
            },
            Error::Wiped => RawAnswer {
                status: 401,
                headers: Vec::new(),
                body: br#"{"status":401,"code":"device_wiped","message":"this device was wiped"}"#.to_vec(),
            },
            Error::UpdateRequired => RawAnswer {
                status: 426,
                headers: Vec::new(),
                body: br#"{"status":426,"code":"app_update_required","message":"update the app"}"#.to_vec(),
            },
            Error::Offline => RawAnswer::default(),
            Error::Decode(m) | Error::Local(m) => RawAnswer {
                status: 400,
                headers: Vec::new(),
                body: serde_json::to_vec(&serde_json::json!({"status": 400, "code": "local", "message": m}))
                    .unwrap_or_default(),
            },
        }
    }

    /// Hearth's refusal, for an answer whose body went to a file.
    pub fn refusal(&self) -> Option<Error> {
        if (200..300).contains(&self.status) {
            None
        } else {
            decode::<serde_json::Value>("", self.status, &self.body).err()
        }
    }
}

/// The headers a RawAnswer keeps.
fn answer_headers(h: &reqwest::header::HeaderMap) -> Vec<(String, String)> {
    ["etag", "content-range", "content-type", "content-length"]
        .iter()
        .filter_map(|n| h.get(*n).and_then(|v| v.to_str().ok()).map(|v| (n.to_string(), v.to_string())))
        .collect()
}

/// The waits between tries of a call the front answered for Hearth
/// ([`Client::send_through_restarts`]): about 15 s in all, longer than
/// Hearth's own restart takes behind the deploy's bridge, short enough
/// that a server that is really down is said within the time a person
/// waits for a tap's answer.
#[cfg(not(test))]
const RESTART_WAITS: [Duration; 5] = [
    Duration::from_millis(500),
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(4),
    Duration::from_secs(8),
];
/// The tests' waits: the same number of tries, without the seconds.
#[cfg(test)]
const RESTART_WAITS: [Duration; 5] = [Duration::from_millis(5); 5];

/// Whether an answer is the front's (the proxy before Hearth) and not
/// Hearth's own: 502, 503 or 504 without Hearth's JSON words. Nginx and
/// Kubernetes' ingress answer so (a page of their own, or nothing) while
/// Hearth is replaced or restarting; the request never reached Hearth,
/// so sending it again is safe. A 504 may mean Hearth got the request and
/// was slow, so only a call that may be repeated (GET, PUT, DELETE) is
/// sent again after one. Hearth's own 5xx (a model or a signer that did
/// not answer, a scanner away) always carries JSON and is its answer,
/// never repeated: a question may cost a model's turn.
fn front_answered(method: &reqwest::Method, status: u16, content_type: Option<&str>) -> bool {
    if content_type.is_some_and(|t| t.contains("json")) {
        return false;
    }
    match status {
        502 | 503 => true,
        504 => method.is_idempotent(),
        _ => false,
    }
}

/// One answer read: a 2xx as T, anything else as Hearth's refusal.
fn decode<T: serde::de::DeserializeOwned>(what: &str, status: u16, bytes: &[u8]) -> Result<T, Error> {
    if (200..300).contains(&status) {
        let text: &[u8] = if bytes.is_empty() { b"null" } else { bytes };
        return serde_json::from_slice(text).map_err(|e| Error::Decode(format!("{what}: {e}")));
    }
    let err: types::ApiError = serde_json::from_slice(bytes).unwrap_or_default();
    Err(match (status, err.code.as_str()) {
        (401, "unauthorized") => Error::SignedOut,
        (401, "device_wiped") => Error::Wiped,
        (426, _) | (_, "app_update_required") => Error::UpdateRequired,
        _ => Error::Api {
            status,
            message: if err.message.is_empty() { format!("HTTP {status}") } else { err.message },
            code: if err.code.is_empty() { "error".into() } else { err.code },
        },
    })
}

/// A path parameter, percent-encoded as one segment.
fn segment(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>().replace('+', "%20")
}

/// A wildcard path parameter (`{path...}`): each part encoded as a
/// segment, the slashes between them kept. build.rs writes the calls; no
/// operation of operations.txt has such a parameter now.
#[allow(dead_code)]
fn segments(s: &str) -> String {
    s.split('/').map(segment).collect::<Vec<_>>().join("/")
}

#[cfg(test)]
mod bulk_tests;
#[cfg(test)]
mod tests;

/// A reader that adds what it reads to a shared count: an upload body's
/// bytes sent so far.
struct Counted<R> {
    inner: R,
    sent: Arc<AtomicU64>,
}

impl<R: tokio::io::AsyncRead + Unpin> tokio::io::AsyncRead for Counted<R> {
    fn poll_read(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        let before = buf.filled().len();
        let r = std::pin::Pin::new(&mut self.inner).poll_read(cx, buf);
        let read = buf.filled().len() - before;
        if read > 0 {
            self.sent.fetch_add(read as u64, Ordering::Relaxed);
        }
        r
    }
}
