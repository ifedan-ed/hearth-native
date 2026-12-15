//! The account's one live connection to Hearth (`GET /events`), shared by
//! everything in the core that follows Hearth live: the bell, Tasks, the
//! Copilot's watch, an open note, Files' folders on screen, the Notes
//! list, the system's contacts and calendars. Hearth Talk keeps its own.
//!
//! Each of those once opened its own stream, so a phone held up to four
//! at once, each carrying every event (Talk's sealed messages too) and
//! each costing Hearth a `hello` and a presence entry. Now one [`Live`]
//! per signed-in account owns the stream, and each part holds a
//! [`Subscription`] that hears every event and picks its own.
//!
//! The stream is open only while the app is in front ([`Live::set_front`]).
//! It is opened again after it drops, waiting longer each time it fails
//! (from [`RETRY_FIRST`] up to [`RETRY_MOST`]; a stream that stayed up a
//! while starts the wait over), and at once when the network comes back
//! ([`Live::network_back`]). Hearth keeps no event cursor: what was sent
//! while no stream was open is gone, so every opening tells each
//! subscriber [`Heard::Resumed`], and it reads again what it shows. That
//! covers a reconnect, a return to the front and the end of being
//! offline with one rule, as the web's `onCatchUp` does.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use tokio::sync::{Notify, broadcast, watch};

use crate::{Client, Event};

/// The first wait before opening the stream again after it failed (the
/// web's own first wait).
pub const RETRY_FIRST: Duration = Duration::from_secs(1);
/// The longest wait between tries (the web's).
pub const RETRY_MOST: Duration = Duration::from_secs(30);
/// A stream that stayed open this long was healthy: its end starts the
/// waits over instead of doubling them (a stream that Hearth ends at once,
/// again and again, must not be opened in a tight loop).
const HEALTHY: Duration = Duration::from_secs(30);
/// How many events a subscriber may fall behind before it is told
/// [`Heard::Resumed`] instead of the ones it missed.
const BACKLOG: usize = 512;

/// What a subscriber hears.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Heard {
    /// One of Hearth's events.
    Event(Event),
    /// The stream was opened (again): events may have been missed since
    /// the subscriber last heard, so it reads again what it shows. Also
    /// said when a subscriber fell too far behind.
    Resumed,
}

/// What the app wants of the connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Want {
    /// The app is in front.
    front: bool,
    /// The account's connection is done with (signed out, the core let go).
    stopped: bool,
}

/// What the connection's loop and its owner share.
struct Shared {
    heard: broadcast::Sender<Heard>,
    want: watch::Sender<Want>,
    /// Cuts a wait between tries short (the network came back).
    wake: Notify,
    /// A stream is open now.
    open: AtomicBool,
    /// Streams opened so far (tests, the diagnostics).
    opened: AtomicU64,
}

/// The owner of an account's live connection: made at sign-in, dropped at
/// sign-out (which closes the stream for good).
pub struct Live {
    shared: Arc<Shared>,
}

/// A handle that can subscribe to an account's connection later (the
/// Copilot's watch, made before its first wait). It does not keep the
/// connection open: only [`Live`] does.
#[derive(Clone)]
pub struct Tap {
    shared: Arc<Shared>,
}

/// One part's hearing of the connection.
pub struct Subscription {
    rx: broadcast::Receiver<Heard>,
}

impl Live {
    /// Starts the account's connection on `rt`, as the client `api` is
    /// signed in. It opens once the app says it is in front (`front`).
    pub fn start(api: Client, rt: &tokio::runtime::Handle, front: bool) -> Live {
        let (heard, _) = broadcast::channel(BACKLOG);
        let (want, _) = watch::channel(Want { front, stopped: false });
        let shared = Arc::new(Shared {
            heard,
            want,
            wake: Notify::new(),
            open: AtomicBool::new(false),
            opened: AtomicU64::new(0),
        });
        rt.spawn(run(shared.clone(), api));
        Live { shared }
    }

    /// The app came to the front (the stream opens, and everything reads
    /// again) or went behind (the stream closes; what happens meanwhile
    /// is read at the return).
    pub fn set_front(&self, front: bool) {
        self.shared.want.send_if_modified(|w| std::mem::replace(&mut w.front, front) != front);
    }

    /// The network came back: a wait before the next try ends now.
    pub fn network_back(&self) {
        self.shared.wake.notify_one();
    }

    /// Hears every event from now on.
    pub fn subscribe(&self) -> Subscription {
        Subscription { rx: self.shared.heard.subscribe() }
    }

    /// A handle to subscribe with later.
    pub fn tap(&self) -> Tap {
        Tap { shared: self.shared.clone() }
    }

    /// A stream is open now.
    pub fn is_open(&self) -> bool {
        self.shared.open.load(Ordering::SeqCst)
    }

    /// How many streams were opened so far.
    pub fn opened(&self) -> u64 {
        self.shared.opened.load(Ordering::SeqCst)
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        self.shared.want.send_modify(|w| w.stopped = true);
    }
}

impl Tap {
    /// Hears every event from now on.
    pub fn subscribe(&self) -> Subscription {
        Subscription { rx: self.shared.heard.subscribe() }
    }
}

impl Subscription {
    /// The next thing heard. Once the account's connection is done with,
    /// this never answers: the caller's own stop ends its loop.
    pub async fn next(&mut self) -> Heard {
        match self.rx.recv().await {
            Ok(h) => h,
            Err(broadcast::error::RecvError::Lagged(_)) => Heard::Resumed,
            Err(broadcast::error::RecvError::Closed) => std::future::pending().await,
        }
    }

    /// Hears what comes for `settle` and answers whether any of it passed
    /// `wanted` (a burst of changes, read as one): the part reads once at
    /// the end, not once per event.
    pub async fn settle(&mut self, settle: Duration, wanted: impl Fn(&Heard) -> bool) -> bool {
        let end = tokio::time::sleep(settle);
        tokio::pin!(end);
        let mut any = false;
        loop {
            tokio::select! {
                _ = &mut end => return any,
                h = self.next() => any |= wanted(&h),
            }
        }
    }
}

/// The connection's loop: open while wanted, hand every event to the
/// subscribers, open again after a drop.
async fn run(shared: Arc<Shared>, api: Client) {
    let mut want = shared.want.subscribe();
    let mut retry = RETRY_FIRST;
    loop {
        let w = *want.borrow_and_update();
        if w.stopped {
            return;
        }
        if !w.front {
            // Behind: nothing open; the next change of what is wanted
            // (front again, or stopped) is looked at above.
            if want.changed().await.is_err() {
                return;
            }
            continue;
        }
        // A change of what is wanted while Hearth is slow to answer ends
        // the ask (behind, or signed out, the stream is not wanted).
        let asked = tokio::select! {
            r = api.open_events(&api.events_request()) => Some(r),
            _ = want.changed() => None,
        };
        let Some(asked) = asked else { continue };
        match asked {
            Ok(mut stream) => {
                let since = Instant::now();
                shared.open.store(true, Ordering::SeqCst);
                shared.opened.fetch_add(1, Ordering::SeqCst);
                let _ = shared.heard.send(Heard::Resumed);
                let behind = loop {
                    tokio::select! {
                        ev = stream.next() => match ev {
                            Ok(ev) => { let _ = shared.heard.send(Heard::Event(ev)); }
                            Err(_) => break false,
                        },
                        changed = want.changed() => {
                            let w = *want.borrow();
                            if changed.is_err() || w.stopped || !w.front { break true; }
                        }
                    }
                };
                shared.open.store(false, Ordering::SeqCst);
                if behind {
                    // Closed on purpose: no wait, the top decides.
                    retry = RETRY_FIRST;
                    continue;
                }
                if since.elapsed() >= HEALTHY {
                    retry = RETRY_FIRST;
                }
            }
            // Refused or unreachable alike: tried again after the wait. A
            // session that is gone is found by the account's own calls,
            // which sign the app out and drop this connection.
            Err(_) => {}
        }
        tokio::select! {
            _ = tokio::time::sleep(retry) => {}
            _ = shared.wake.notified() => {}
            _ = want.changed() => {}
        }
        retry = (retry * 2).min(RETRY_MOST);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AppId;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn client(s: &MockServer) -> Client {
        Client::new(&s.uri(), &AppId { platform: "android".into(), build: 1 }).unwrap()
    }

    /// A stream that sends `body` and ends (a dropped connection).
    fn stream(body: &str) -> ResponseTemplate {
        ResponseTemplate::new(200).insert_header("content-type", "text/event-stream").set_body_string(body)
    }

    async fn heard(sub: &mut Subscription) -> Heard {
        tokio::time::timeout(Duration::from_secs(10), sub.next()).await.expect("heard nothing in 10 s")
    }

    fn event(kind: &str) -> Heard {
        Heard::Event(Event { kind: kind.into(), data: "{}".into() })
    }

    #[tokio::test]
    async fn one_stream_feeds_every_subscriber_and_resumes_after_a_drop() {
        let s = MockServer::start().await;
        // The first stream says hello and a files event, then drops; the
        // second says a pim event, then drops too.
        Mock::given(method("GET"))
            .and(path("/api/v1/events"))
            .respond_with(stream("event: hello\ndata: {}\n\nevent: files\ndata: {}\n\n"))
            .up_to_n_times(1)
            .mount(&s)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/v1/events"))
            .respond_with(stream("event: pim.object\ndata: {}\n\n"))
            .mount(&s)
            .await;
        let live = Live::start(client(&s), &tokio::runtime::Handle::current(), false);
        let (mut a, mut b) = (live.subscribe(), live.tap().subscribe());
        // Behind: nothing is opened.
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(live.opened(), 0, "a stream opened with the app behind");
        live.set_front(true);
        for sub in [&mut a, &mut b] {
            assert_eq!(heard(sub).await, Heard::Resumed);
            assert_eq!(heard(sub).await, event("hello"));
            assert_eq!(heard(sub).await, event("files"));
            // Dropped, opened again: the reread first, then the new events.
            assert_eq!(heard(sub).await, Heard::Resumed);
            assert_eq!(heard(sub).await, event("pim.object"));
        }
        assert!(live.opened() >= 2);
    }

    #[tokio::test]
    async fn behind_closes_the_stream_and_the_front_opens_it_again() {
        let s = MockServer::start().await;
        // A stream that stays open (its body comes after a long delay).
        Mock::given(path("/api/v1/events"))
            .respond_with(stream("event: ping\ndata: {}\n\n").set_delay(Duration::from_secs(3600)))
            .mount(&s)
            .await;
        let live = Live::start(client(&s), &tokio::runtime::Handle::current(), true);
        // wiremock answers the head only with the body, so the delayed
        // stream never opens: the test reads the asks instead.
        let asked = || async { s.received_requests().await.unwrap_or_default().len() };
        let until = |n: usize| async move {
            for _ in 0..100 {
                if asked().await >= n {
                    return true;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            false
        };
        assert!(until(1).await, "never asked for the stream in front");
        live.set_front(false);
        tokio::time::sleep(Duration::from_millis(300)).await;
        let behind = asked().await;
        tokio::time::sleep(Duration::from_millis(1500)).await;
        assert_eq!(asked().await, behind, "asked again while behind");
        live.set_front(true);
        assert!(until(behind + 1).await, "the front did not ask again");
    }

    #[tokio::test]
    async fn the_network_back_ends_the_wait_and_a_lagging_subscriber_rereads() {
        let s = MockServer::start().await;
        // Unreachable at first: Hearth answers 503.
        Mock::given(path("/api/v1/events"))
            .respond_with(ResponseTemplate::new(503))
            .up_to_n_times(3)
            .mount(&s)
            .await;
        // Then a burst bigger than a subscriber's backlog.
        let burst: String = (0..BACKLOG + 10).map(|_| "event: files\ndata: {}\n\n").collect();
        Mock::given(path("/api/v1/events")).respond_with(stream(&burst)).mount(&s).await;
        let live = Live::start(client(&s), &tokio::runtime::Handle::current(), true);
        let mut sub = live.subscribe();
        // Three refusals: the waits are 1 s, 2 s and 4 s; the network
        // coming back cuts each short, so the stream opens long before 7 s.
        let started = Instant::now();
        while live.opened() == 0 {
            live.network_back();
            tokio::time::sleep(Duration::from_millis(50)).await;
            assert!(started.elapsed() < Duration::from_secs(5), "the waits were not cut short");
        }
        // Nobody read while the burst came: the subscriber is told to read
        // again rather than handed a partial run of events.
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(heard(&mut sub).await, Heard::Resumed);
    }

    #[tokio::test]
    async fn dropping_the_owner_ends_the_connection() {
        let s = MockServer::start().await;
        Mock::given(path("/api/v1/events")).respond_with(stream("event: files\ndata: {}\n\n")).mount(&s).await;
        let live = Live::start(client(&s), &tokio::runtime::Handle::current(), true);
        let mut sub = live.subscribe();
        assert_eq!(heard(&mut sub).await, Heard::Resumed);
        drop(live);
        tokio::time::sleep(Duration::from_millis(300)).await;
        let asked = s.received_requests().await.unwrap_or_default().len();
        tokio::time::sleep(Duration::from_secs(3)).await;
        assert_eq!(s.received_requests().await.unwrap_or_default().len(), asked, "asked again after the owner went");
    }

    #[tokio::test]
    async fn settle_reads_a_burst_once() {
        let s = MockServer::start().await;
        Mock::given(path("/api/v1/events"))
            .respond_with(stream("event: files\ndata: {}\n\nevent: files\ndata: {}\n\nevent: ping\ndata: {}\n\n"))
            .up_to_n_times(1)
            .mount(&s)
            .await;
        let live = Live::start(client(&s), &tokio::runtime::Handle::current(), true);
        let mut sub = live.subscribe();
        assert_eq!(heard(&mut sub).await, Heard::Resumed);
        assert!(sub.settle(Duration::from_millis(500), |h| matches!(h, Heard::Event(e) if e.kind == "files")).await);
        assert!(!sub.settle(Duration::from_millis(200), |h| matches!(h, Heard::Event(e) if e.kind == "files")).await);
    }
}
