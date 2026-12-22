//! The bell on the device: Hearth's list is the truth (what was deleted
//! or read elsewhere goes or changes here), the person's changes show at
//! once, wait while Hearth cannot be reached and are sent in order, a
//! list read meanwhile never brings back what was deleted here, the
//! count follows, and what the phone still shows of a notification that
//! is read or gone is named for withdrawal. The whole round trip with
//! live events against the stand-in is in crates/standin/tests/bell.rs.

use super::*;
use hearth_core_api::AppId;
use serde_json::{Value, json};
use std::sync::Mutex;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// How often the bell told the app of a change.
#[derive(Default)]
struct Told(Mutex<usize>);
impl BellSink for Told {
    fn changed(&self) {
        *self.0.lock().unwrap() += 1;
    }
}

fn row(id: i64, read: bool) -> BellRow {
    BellRow {
        id,
        kind: "share".into(),
        subject: format!("Notification {id}"),
        link: "/files/all".into(),
        created: "2026-12-10T09:00:00Z".into(),
        read,
    }
}

/// Hearth's JSON of the same notification.
fn hearths(id: i64, read: bool) -> Value {
    let mut n = json!({"id": id, "kind": "share", "subject": format!("Notification {id}"), "link": "/files/all",
        "createdAt": "2026-12-10T09:00:00Z"});
    if read {
        n["readAt"] = "2026-12-10T09:30:00Z".into();
    }
    n
}

/// A bell whose device holds Hearth's last list: 3, 2 and 1, all unread,
/// asked for at `ASKED`.
fn seeded() -> (Bell, Arc<Store>, Arc<Told>) {
    let store = Arc::new(Store::in_memory().unwrap());
    store.put_bell_snapshot(&[row(3, false), row(2, false), row(1, false)], 3, ASKED).unwrap();
    let told = Arc::new(Told::default());
    (Bell::new(store.clone(), told.clone()), store, told)
}

/// When the seeded list was asked for.
const ASKED: i64 = 1_800_000_000_000;

fn api(origin: &str) -> Client {
    Client::new(origin, &AppId { platform: "android".into(), build: 1 }).unwrap()
}

/// Nothing listens there: Hearth cannot be reached.
fn nowhere() -> Client {
    api("http://127.0.0.1:9")
}

fn ids(b: &Bell) -> Vec<i64> {
    b.page().unwrap().items.iter().map(|r| r.id).collect()
}

/// Hearth's list as the mock answers it.
async fn mount_list(server: &MockServer, items: Value, unread: u32) {
    Mock::given(method("GET"))
        .and(path("/api/v1/notifications"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"items": items, "unread": unread})))
        .mount(server)
        .await;
}

/// The calls Hearth received, as `METHOD path?query body`.
async fn calls(server: &MockServer) -> Vec<String> {
    server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .map(|r| {
            let query = r.url.query().map(|q| format!("?{q}")).unwrap_or_default();
            format!("{} {}{} {}", r.method, r.url.path(), query, String::from_utf8_lossy(&r.body)).trim().to_string()
        })
        .collect()
}

#[tokio::test]
async fn hearths_list_is_the_truth() {
    // Since the device's list (3, 2, 1 unread): 2 was deleted on the web,
    // 1 read there, and 4 arrived.
    let server = MockServer::start().await;
    mount_list(&server, json!([hearths(4, false), hearths(3, false), hearths(1, true)]), 2).await;
    let (b, _, told) = seeded();
    b.refresh(&api(&server.uri())).await.unwrap();
    let page = b.page().unwrap();
    assert_eq!(page.items, [row(4, false), row(3, false), row(1, true)]);
    assert_eq!(page.unread, 2);
    assert_eq!(*told.0.lock().unwrap(), 1);
    // And when Hearth has none left, neither has the device.
    let empty = MockServer::start().await;
    mount_list(&empty, json!([]), 0).await;
    b.refresh(&api(&empty.uri())).await.unwrap();
    assert_eq!(b.page().unwrap(), Page { items: vec![], unread: 0 });
}

#[tokio::test]
async fn changes_show_at_once_and_wait_while_hearth_cannot_be_reached() {
    let (b, store, told) = seeded();
    b.mark_read(Some(3)).unwrap();
    b.delete(2).unwrap();
    let page = b.page().unwrap();
    assert_eq!(page.items, [row(3, true), row(1, false)]);
    assert_eq!(page.unread, 1);
    assert_eq!(*told.0.lock().unwrap(), 2);
    // What changes nothing is neither told nor queued.
    b.mark_read(Some(3)).unwrap();
    b.delete(2).unwrap();
    assert_eq!((*told.0.lock().unwrap(), b.waiting().unwrap()), (2, 2));
    // Offline: the device's list stays as the person left it, the
    // changes wait.
    let r = b.refresh(&nowhere()).await;
    assert!(matches!(r, Err(Error::Api(ApiError::Offline))), "{r:?}");
    assert_eq!(ids(&b), [3, 1]);
    let waiting: Vec<BellOp> = store.bell_outbox().unwrap().iter().map(|o| o.op).collect();
    assert_eq!(waiting, [BellOp::Read(3), BellOp::Delete(2)]);
}

#[tokio::test]
async fn queued_changes_are_sent_in_order_before_the_list_is_read() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/notifications/read"))
        .respond_with(ResponseTemplate::new(204))
        .mount(&server)
        .await;
    Mock::given(method("DELETE")).respond_with(ResponseTemplate::new(204)).mount(&server).await;
    // Hearth's list after it took them: 5 arrived meanwhile.
    mount_list(&server, json!([hearths(5, false)]), 1).await;
    let (b, _, _) = seeded();
    b.mark_read(Some(1)).unwrap();
    b.delete(2).unwrap();
    b.mark_read(None).unwrap();
    b.clear().unwrap();
    assert_eq!(b.page().unwrap(), Page { items: vec![], unread: 0 });
    b.refresh(&api(&server.uri())).await.unwrap();
    assert_eq!(
        calls(&server).await,
        [
            r#"POST /api/v1/notifications/read {"id":1}"#,
            "DELETE /api/v1/notifications/2",
            "POST /api/v1/notifications/read {}",
            // Clear all names the newest one the list held: 5 is not
            // deleted unseen.
            "DELETE /api/v1/notifications?through=3",
            "GET /api/v1/notifications",
        ]
    );
    assert_eq!(b.waiting().unwrap(), 0);
    assert_eq!(b.page().unwrap(), Page { items: vec![row(5, false)], unread: 1 });
}

#[test]
fn a_list_read_while_a_delete_waits_does_not_bring_it_back() {
    let (b, store, _) = seeded();
    b.delete(2).unwrap();
    b.mark_read(Some(1)).unwrap();
    // Hearth's list from before it heard of either (the answer of a read
    // that was under way, or of one made before the changes are sent).
    store.put_bell_snapshot(&[row(4, false), row(3, false), row(2, false), row(1, false)], 4, ASKED + 1).unwrap();
    let page = b.page().unwrap();
    assert_eq!(page.items, [row(4, false), row(3, false), row(1, true)]);
    assert_eq!(page.unread, 2);
    // Still waiting, to be sent.
    assert_eq!(b.waiting().unwrap(), 2);
    // The same for Clear all: what it cleared stays cleared, what came
    // after it stays.
    b.clear().unwrap();
    store.put_bell_snapshot(&[row(5, false), row(4, false), row(3, false), row(1, false)], 4, ASKED + 2).unwrap();
    assert_eq!(b.page().unwrap(), Page { items: vec![row(5, false)], unread: 1 });
}

#[tokio::test]
async fn a_change_hearth_refuses_is_dropped_and_its_list_shows_again() {
    let server = MockServer::start().await;
    let refusal = json!({"status": 403, "code": "forbidden", "message": "Not yours"});
    Mock::given(method("DELETE"))
        .and(path("/api/v1/notifications/2"))
        .respond_with(ResponseTemplate::new(403).set_body_json(refusal))
        .mount(&server)
        .await;
    mount_list(&server, json!([hearths(3, false), hearths(2, false), hearths(1, false)]), 3).await;
    let (b, _, _) = seeded();
    b.delete(2).unwrap();
    assert_eq!(ids(&b), [3, 1]);
    b.refresh(&api(&server.uri())).await.unwrap();
    assert_eq!(b.waiting().unwrap(), 0);
    assert_eq!(ids(&b), [3, 2, 1]);
}

#[test]
fn the_count_holds_unread_ones_the_list_is_too_short_for() {
    // Hearth lists its newest and counts every unread one: 60 unread, two
    // of them listed.
    let store = Arc::new(Store::in_memory().unwrap());
    store.put_bell_snapshot(&[row(90, false), row(89, true), row(88, false)], 60, ASKED).unwrap();
    let b = Bell::new(store, Arc::new(Told::default()));
    assert_eq!(b.page().unwrap().unread, 60);
    b.mark_read(Some(90)).unwrap();
    assert_eq!(b.page().unwrap().unread, 59);
    b.delete(88).unwrap();
    assert_eq!(b.page().unwrap().unread, 58);
    // Read all reads the ones beyond the list too.
    b.mark_read(None).unwrap();
    assert_eq!(b.page().unwrap().unread, 0);
}

#[test]
fn what_the_phone_shows_of_read_or_gone_notifications_is_withdrawn() {
    let (b, store, _) = seeded();
    let shown = |id: i64, at_ms: i64| Shown { id, at_ms };
    // All three are unread on Hearth: nothing goes.
    let all = [shown(3, ASKED - 10), shown(2, ASKED - 20), shown(1, ASKED - 30)];
    assert!(b.withdrawn(&all).unwrap().is_empty());
    // Read on the web, deleted on the web: both go; 3 stays.
    store.put_bell_snapshot(&[row(3, false), row(1, true)], 1, ASKED + 100).unwrap();
    assert_eq!(b.withdrawn(&all).unwrap(), [2, 1]);
    // One the phone showed after Hearth was last asked is newer than the
    // list, not gone from it.
    assert!(b.withdrawn(&[shown(4, ASKED + 200)]).unwrap().is_empty());
    // Read or deleted here, offline: off the phone at once.
    b.mark_read(Some(3)).unwrap();
    assert_eq!(b.withdrawn(&[shown(3, ASKED - 10)]).unwrap(), [3]);
    // Hearth has none: everything shown before it said so goes.
    store.put_bell_snapshot(&[], 0, ASKED + 300).unwrap();
    assert_eq!(b.withdrawn(&[shown(4, ASKED + 200), shown(5, ASKED + 400)]).unwrap(), [4]);
}

#[test]
fn nothing_is_withdrawn_that_may_be_unread_beyond_the_list_or_before_any_list() {
    // Never asked: the device knows nothing, so nothing goes.
    let store = Arc::new(Store::in_memory().unwrap());
    let b = Bell::new(store.clone(), Arc::new(Told::default()));
    assert!(b.withdrawn(&[Shown { id: 7, at_ms: 5 }]).unwrap().is_empty());
    // The list holds 90 to 88 and Hearth counts unread ones beyond it:
    // 40, older than the list, may be one of them and stays; 89, read,
    // and 91, absent though the list reaches past it, go.
    store.put_bell_snapshot(&[row(92, false), row(90, false), row(89, true), row(88, false)], 10, ASKED).unwrap();
    let shown = [40, 89, 91].map(|id| Shown { id, at_ms: ASKED - 1 });
    assert_eq!(b.withdrawn(&shown).unwrap(), [89, 91]);
    // With none unread beyond the list, 40 is read or gone.
    store.put_bell_snapshot(&[row(92, false), row(90, false)], 2, ASKED).unwrap();
    assert_eq!(b.withdrawn(&shown).unwrap(), [40, 89, 91]);
}

#[test]
fn one_dismissed_on_the_phone_before_the_app_listed_it_is_read_on_hearth() {
    let (b, store, _) = seeded();
    b.mark_read(Some(9)).unwrap();
    b.mark_read(Some(9)).unwrap();
    // One already read, or deleted here, is not sent again.
    b.mark_read(Some(3)).unwrap();
    b.mark_read(Some(3)).unwrap();
    b.delete(2).unwrap();
    b.mark_read(Some(2)).unwrap();
    let waiting: Vec<BellOp> = store.bell_outbox().unwrap().iter().map(|o| o.op).collect();
    assert_eq!(waiting, [BellOp::Read(9), BellOp::Read(3), BellOp::Delete(2)]);
    // Hearth's list from before it heard: 9 shows read at once.
    store.put_bell_snapshot(&[row(9, false), row(1, false)], 2, ASKED + 1).unwrap();
    assert_eq!(b.page().unwrap(), Page { items: vec![row(9, true), row(1, false)], unread: 1 });
}

/// What the device holds unread.
fn unread(b: &Bell) -> Vec<i64> {
    b.page().unwrap().items.iter().filter(|r| !r.read).map(|r| r.id).collect()
}

/// [`seeded`], its list asked for five seconds ago.
fn listed_now() -> (Bell, Arc<Store>) {
    let (b, store, _) = seeded();
    store.put_bell_snapshot(&[row(3, false), row(2, false), row(1, false)], 3, now_ms() - 5000).unwrap();
    (b, store)
}

#[test]
fn what_was_cleared_from_the_phone_between_two_looks_is_read() {
    let (b, store) = listed_now();
    let shown = |id: i64| Shown { id, at_ms: now_ms() - 1000 };
    // The first look: nothing was seen before, so nothing is concluded of
    // 1, which the phone does not show. 4 is newer than the list.
    assert!(b.look(Some(&[shown(4), shown(3), shown(2)])).unwrap().is_empty());
    assert_eq!(unread(&b), [3, 2, 1]);
    // The stack cleared: both seen are read, 1 and 4 are not.
    assert!(b.look(Some(&[])).unwrap().is_empty());
    assert_eq!(unread(&b), [1]);
    store.put_bell_snapshot(&[row(4, false), row(1, false)], 2, now_ms()).unwrap();
    b.look(Some(&[])).unwrap();
    assert_eq!(unread(&b), [4, 1]);
}

#[test]
fn what_the_app_or_the_system_took_off_the_phone_is_not_the_persons_doing() {
    let shown = |id: i64| Shown { id, at_ms: now_ms() - 1000 };
    // Read on the web, so withdrawn by the app: nothing for Hearth.
    let (b, store) = listed_now();
    b.look(Some(&[shown(3), shown(2)])).unwrap();
    store.put_bell_snapshot(&[row(3, true), row(2, false)], 1, now_ms()).unwrap();
    assert_eq!(b.look(Some(&[shown(3), shown(2)])).unwrap(), [3]);
    b.look(Some(&[shown(2)])).unwrap();
    assert_eq!((unread(&b), b.waiting().unwrap()), (vec![2], 0));
    // Notifications switched off: what the phone showed is forgotten, and
    // switched on again nothing is concluded from it.
    b.look(None).unwrap();
    b.look(Some(&[])).unwrap();
    assert_eq!(unread(&b), [2]);
    // Shown days ago: the system may have let it go.
    b.look(Some(&[Shown { id: 2, at_ms: now_ms() - LOOK_BACK_MS - 1 }])).unwrap();
    b.look(Some(&[])).unwrap();
    assert_eq!(unread(&b), [2]);
    // A full notification centre: the oldest made room for new ones.
    let rows: Vec<BellRow> = (1..=51).rev().map(|id| row(id, false)).collect();
    store.put_bell_snapshot(&rows, 51, now_ms() - 5000).unwrap();
    let full: Vec<Shown> = (1..=50).map(shown).collect();
    b.look(Some(&full)).unwrap();
    let moved: Vec<Shown> = (2..=51).map(shown).collect();
    b.look(Some(&moved)).unwrap();
    assert_eq!((unread(&b).len(), b.waiting().unwrap()), (51, 0));
}
