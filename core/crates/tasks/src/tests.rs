//! Tasks on the device: changes shown at once and queued, Hearth's
//! answers taken in (a made task's new id, a refusal undone), Hearth's
//! lists never overwriting a change still waiting. The whole round trip
//! against the stand-in is in crates/standin/tests/tasks.rs.

use super::*;
use crate::view::{Clock, GroupKind, Sort, View};
use hearth_core_api::{AppId, Client, types};
use hearth_core_store::{Store, TaskListRow, TaskRecord, TaskSettingsRow};
use std::sync::{Arc, Mutex};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// What Tasks told the app.
#[derive(Default)]
struct Told(Mutex<Vec<String>>);
impl TasksSink for Told {
    fn changed(&self) {
        self.0.lock().unwrap().push("changed".into());
    }
    fn renamed(&self, from: &str, to: &str) {
        self.0.lock().unwrap().push(format!("renamed {from} {to}"));
    }
    fn refused(&self, message: &str) {
        self.0.lock().unwrap().push(format!("refused {message}"));
    }
}

// 2026-12-03 12:00 UTC.
const NOW: i64 = 20_790 * 86_400_000 + 43_200_000;

fn clock() -> Clock {
    Clock { now_ms: NOW, offset_min: 0 }
}

fn list(id: i64, name: &str, sections: &[&str]) -> TaskListRow {
    TaskListRow {
        id,
        name: name.into(),
        color: String::new(),
        owner: "demo".into(),
        owned: true,
        writable: true,
        hidden: false,
        sections: sections.iter().map(|s| s.to_string()).collect(),
    }
}

fn hearths(list: i64, uri: &str, summary: &str) -> TaskRecord {
    TaskRecord {
        id: format!("{list}/{uri}"),
        list,
        srv_list: list,
        uri: uri.into(),
        etag: "\"e1\"".into(),
        uid: uri.trim_end_matches(".ics").into(),
        summary: summary.into(),
        status: "NEEDS-ACTION".into(),
        ..TaskRecord::default()
    }
}

/// Tasks over a store holding Hearth's Inbox (1) and Errands (2, with a
/// section), and a task in the Inbox.
fn seeded() -> (Tasks, Arc<Store>, Arc<Told>) {
    let store = Arc::new(Store::in_memory().unwrap());
    store
        .put_task_snapshot(
            &[list(1, "Inbox", &[]), list(2, "Errands", &["Shops"])],
            &[hearths(1, "a.ics", "Call the bank")],
            TaskSettingsRow { inbox: 1, default_list: 1 },
        )
        .unwrap();
    let told = Arc::new(Told::default());
    (Tasks::new(store.clone(), told.clone()), store, told)
}

fn quick(text: &str, view: View, read: Option<types::QuickRead>) -> QuickAdd {
    QuickAdd { text: text.into(), view, section: String::new(), zone: "Europe/London".into(), read, clock: clock() }
}

fn titles(t: &Tasks, v: View) -> Vec<String> {
    t.view(v, Sort::Manual, false, &clock())
        .unwrap()
        .groups
        .iter()
        .flat_map(|g| g.rows.iter().map(|r| r.task.summary.clone()))
        .collect()
}

#[test]
fn a_quick_add_shows_at_once_with_hearths_reading() {
    let (t, store, _) = seeded();
    let read = types::QuickRead {
        title: "Buy stamps".into(),
        list: 2,
        due: Some("2026-12-04".into()),
        section: Some("Shops".into()),
        priority: Some(1),
        ..types::QuickRead::default()
    };
    let id = t.quick_add(quick("Buy stamps tomorrow #Errands /Shops p1", View::All, Some(read))).unwrap();
    let row = store.task(&id).unwrap().unwrap();
    assert_eq!((row.summary.as_str(), row.list, row.due.as_str()), ("Buy stamps", 2, "2026-12-04"));
    assert_eq!((row.section.as_str(), row.priority), ("Shops", 1));
    // Under its section in Errands.
    let v = t.view(View::List(2), Sort::Manual, false, &clock()).unwrap();
    let shops = v.groups.iter().find(|g| g.kind == GroupKind::Section("Shops".into())).unwrap();
    assert_eq!(shops.rows[0].task.summary, "Buy stamps");
    // Queued as the reading said, so Hearth makes what was shown.
    let out = store.task_outbox().unwrap();
    assert_eq!((out[0].task.as_str(), out[0].kind.as_str()), (id.as_str(), "create"));
    assert!(out[0].arg.contains("\"due\":\"2026-12-04\""), "{}", out[0].arg);
}

#[test]
fn offline_the_line_waits_for_hearth_to_read_it() {
    let (t, store, _) = seeded();
    let id = t.quick_add(quick("  Water   the plants  ", View::Today, None)).unwrap();
    let row = store.task(&id).unwrap().unwrap();
    // As typed (tidied), due today as the Today view adds it, in the Inbox.
    assert_eq!((row.summary.as_str(), row.due.as_str(), row.list), ("Water the plants", "2026-12-03", 1));
    assert_eq!(titles(&t, View::Today), ["Water the plants"]);
    let out = store.task_outbox().unwrap();
    assert_eq!(out[0].kind, "quick");
    assert!(out[0].arg.contains("\"text\":\"Water the plants\""));
}

#[test]
fn changes_show_at_once_and_queue_in_order() {
    let (t, store, told) = seeded();
    t.complete("1/a.ics", true, false, NOW).unwrap();
    assert!(titles(&t, View::List(1)).is_empty());
    t.complete("1/a.ics", false, false, NOW).unwrap();
    t.update("1/a.ics", Change { section: Some("Phone".into()), ..Change::default() }).unwrap();
    t.move_to("1/a.ics", 2).unwrap();
    let row = store.task("1/a.ics").unwrap().unwrap();
    assert_eq!((row.list, row.section.as_str(), row.status.as_str()), (2, "", "NEEDS-ACTION"));
    let kinds: Vec<String> = store.task_outbox().unwrap().into_iter().map(|o| o.kind).collect();
    assert_eq!(kinds, ["complete", "complete", "update", "move"]);
    assert!(told.0.lock().unwrap().iter().all(|m| m == "changed"));
}

#[test]
fn deleting_a_task_hearth_never_had_leaves_nothing_queued() {
    let (t, store, _) = seeded();
    let id = t.quick_add(quick("Draft", View::All, None)).unwrap();
    t.update(&id, Change { summary: Some("Draft letter".into()), ..Change::default() }).unwrap();
    t.delete(&id).unwrap();
    assert!(store.task_outbox().unwrap().is_empty());
    // One of Hearth's: its delete waits, and Hearth's list does not bring
    // it back meanwhile.
    t.delete("1/a.ics").unwrap();
    store
        .put_task_snapshot(
            &[list(1, "Inbox", &[])],
            &[hearths(1, "a.ics", "Call the bank")],
            TaskSettingsRow { inbox: 1, default_list: 1 },
        )
        .unwrap();
    assert!(store.task("1/a.ics").unwrap().is_none());
}

#[test]
fn hearths_lists_keep_what_is_waiting() {
    let (t, store, _) = seeded();
    t.update("1/a.ics", Change { summary: Some("Call the bank at nine".into()), ..Change::default() }).unwrap();
    t.set_sections(2, vec!["Shops".into(), "Garden".into()], vec![]).unwrap();
    let local = t.quick_add(quick("New one", View::All, None)).unwrap();
    // Hearth's lists, read before it had any of it.
    store
        .put_task_snapshot(
            &[list(1, "Inbox", &[]), list(2, "Errands", &["Shops"])],
            &[hearths(1, "a.ics", "Call the bank")],
            TaskSettingsRow { inbox: 1, default_list: 1 },
        )
        .unwrap();
    assert_eq!(store.task("1/a.ics").unwrap().unwrap().summary, "Call the bank at nine");
    assert!(store.task(&local).unwrap().is_some());
    assert_eq!(t.sections(2).unwrap(), ["Shops", "Garden"]);
}

#[test]
fn renaming_a_section_carries_its_tasks() {
    let (t, store, _) = seeded();
    t.update("1/a.ics", Change { section: Some("Phone".into()), ..Change::default() }).unwrap();
    t.set_sections(1, vec!["Calls".into()], vec![("Phone".into(), "Calls".into())]).unwrap();
    assert_eq!(store.task("1/a.ics").unwrap().unwrap().section, "Calls");
    t.set_sections(1, vec![], vec![]).unwrap();
    assert_eq!(store.task("1/a.ics").unwrap().unwrap().section, "");
}

#[test]
fn a_read_only_list_refuses_changes() {
    let store = Arc::new(Store::in_memory().unwrap());
    let mut shared = list(3, "Shared", &[]);
    shared.writable = false;
    store
        .put_task_snapshot(&[shared], &[hearths(3, "s.ics", "Theirs")], TaskSettingsRow { inbox: 1, default_list: 1 })
        .unwrap();
    let t = Tasks::new(store, Arc::new(Told::default()));
    assert!(matches!(t.complete("3/s.ics", true, false, NOW), Err(Error::ReadOnly)));
}

fn api(origin: &str) -> Client {
    Client::new(origin, &AppId { platform: "android".into(), build: 1 }).unwrap()
}

fn task_json(list: i64, uri: &str, summary: &str, etag: &str) -> serde_json::Value {
    serde_json::json!({"list": list, "uri": uri, "etag": etag, "uid": uri.trim_end_matches(".ics"),
        "summary": summary, "priority": 0, "percent": 0, "status": "NEEDS-ACTION", "categories": []})
}

/// Hearth's lists as the mock answers them after the sends.
async fn mount_reads(server: &MockServer, tasks: serde_json::Value) {
    Mock::given(method("GET"))
        .and(path("/api/v1/tasks/lists"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"lists": [
            {"id": 1, "ownerId": 1, "owner": "demo", "kind": "calendar", "uri": "inbox", "name": "Inbox",
             "description": "", "color": "", "order": 0, "timeZone": "UTC", "components": ["VTODO"],
             "sections": [], "syncToken": 1, "writable": true, "owned": true, "hidden": false,
             "published": false, "updatedAt": "2026-12-01T00:00:00Z"}]})))
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v1/tasks/settings"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"inbox": 1, "defaultList": 1, "chosen": 0})),
        )
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v1/tasks"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({ "tasks": tasks })))
        .mount(server)
        .await;
}

#[tokio::test]
async fn a_made_task_takes_hearths_id_and_later_changes_follow_it() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/tasks/quick"))
        .respond_with(ResponseTemplate::new(201).set_body_json(task_json(1, "new.ics", "Water the plants", "\"n1\"")))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/v1/tasks/1/new.ics/complete"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"tasks": [
            {"list": 1, "uri": "new.ics", "etag": "\"n2\"", "uid": "new", "summary": "Water the plants",
             "priority": 0, "percent": 100, "status": "COMPLETED", "categories": []}]})))
        .mount(&server)
        .await;
    let mut done = task_json(1, "new.ics", "Water the plants", "\"n2\"");
    done["status"] = "COMPLETED".into();
    mount_reads(&server, serde_json::json!([task_json(1, "a.ics", "Call the bank", "\"e1\""), done])).await;
    let (t, store, told) = seeded();
    let id = t.quick_add(quick("Water the plants", View::All, None)).unwrap();
    t.complete(&id, true, false, NOW).unwrap();
    t.refresh(&api(&server.uri())).await.unwrap();
    assert!(store.task_outbox().unwrap().is_empty());
    let row = store.task("1/new.ics").unwrap().expect("under Hearth's id");
    assert_eq!((row.status.as_str(), row.etag.as_str()), ("COMPLETED", "\"n2\""));
    assert!(store.task(&id).unwrap().is_none());
    assert!(told.0.lock().unwrap().contains(&format!("renamed {id} 1/new.ics")));
}

#[tokio::test]
async fn a_refused_change_is_dropped_and_hearths_version_shows() {
    let server = MockServer::start().await;
    Mock::given(method("PATCH"))
        .and(path("/api/v1/tasks/1/a.ics"))
        .respond_with(
            ResponseTemplate::new(412).set_body_json(
                serde_json::json!({"status": 412, "code": "changed", "message": "It changed elsewhere"}),
            ),
        )
        .mount(&server)
        .await;
    mount_reads(&server, serde_json::json!([task_json(1, "a.ics", "Call the bank (edited on the web)", "\"e2\"")]))
        .await;
    let (t, store, told) = seeded();
    t.update("1/a.ics", Change { summary: Some("Mine".into()), ..Change::default() }).unwrap();
    t.refresh(&api(&server.uri())).await.unwrap();
    assert!(store.task_outbox().unwrap().is_empty());
    assert_eq!(store.task("1/a.ics").unwrap().unwrap().summary, "Call the bank (edited on the web)");
    assert!(told.0.lock().unwrap().contains(&"refused It changed elsewhere".to_string()));
}

#[tokio::test]
async fn offline_everything_waits() {
    let (t, store, _) = seeded();
    t.quick_add(quick("Later", View::All, None)).unwrap();
    // Nothing listens there.
    let r = t.refresh(&api("http://127.0.0.1:9")).await;
    assert!(matches!(r, Err(Error::Api(hearth_core_api::Error::Offline))), "{r:?}");
    assert_eq!(store.task_outbox().unwrap().len(), 1);
}

/// Hearth cannot take a task made offline just now (busy, or something
/// behind it is down): the task stays and waits. It was taken off the
/// device, gone for good.
#[tokio::test]
async fn a_task_waits_while_hearth_cannot_take_it() {
    for status in [500, 429] {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(
                ResponseTemplate::new(status)
                    .set_body_json(serde_json::json!({"status": status, "code": "busy", "message": "Not now"})),
            )
            .mount(&server)
            .await;
        mount_reads(&server, serde_json::json!([])).await;
        let (t, store, told) = seeded();
        let id = t.quick_add(quick("Buy stamps", View::All, None)).unwrap();
        let _ = t.refresh(&api(&server.uri())).await;
        assert!(store.task(&id).unwrap().is_some(), "{status}: the task is still on the device");
        assert_eq!(store.task_outbox().unwrap().len(), 1, "{status}: and still to be sent");
        assert!(!told.0.lock().unwrap().iter().any(|m| m.starts_with("refused")), "{status}");
    }
}

/// The list a task was made in is gone on Hearth by the time it is sent:
/// the task goes into the default list. It stayed on the device alone,
/// never sent and nobody told.
#[tokio::test]
async fn a_task_whose_list_is_gone_goes_into_the_default_list() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/tasks/quick"))
        .respond_with(|r: &wiremock::Request| {
            let body: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
            if body["list"].is_null() {
                ResponseTemplate::new(201).set_body_json(task_json(1, "n.ics", "Buy stamps", "\"e1\""))
            } else {
                ResponseTemplate::new(404)
                    .set_body_json(serde_json::json!({"status": 404, "code": "not_found", "message": "No such list"}))
            }
        })
        .mount(&server)
        .await;
    mount_reads(&server, serde_json::json!([task_json(1, "n.ics", "Buy stamps", "\"e1\"")])).await;
    let (t, store, _) = seeded();
    let id = t.quick_add(quick("Buy stamps", View::List(2), None)).unwrap();
    t.refresh(&api(&server.uri())).await.unwrap();
    assert!(store.task(&id).unwrap().is_none(), "nothing stays behind under the device's own id");
    assert_eq!(store.task("1/n.ics").unwrap().unwrap().summary, "Buy stamps");
    assert!(store.task_outbox().unwrap().is_empty());
}

/// Every try of one task made is sent under the same key (Hearth makes it
/// once), another task under its own.
#[tokio::test]
async fn a_task_is_asked_for_again_under_its_key() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(
            ResponseTemplate::new(500)
                .set_body_json(serde_json::json!({"status": 500, "code": "internal", "message": "Not now"})),
        )
        .mount(&server)
        .await;
    mount_reads(&server, serde_json::json!([])).await;
    let (t, _, _) = seeded();
    t.quick_add(quick("Buy stamps", View::All, None)).unwrap();
    for _ in 0..2 {
        let _ = t.refresh(&api(&server.uri())).await;
    }
    let keys: Vec<String> = (server.received_requests().await.unwrap().iter())
        .filter(|r| r.method.as_str() == "POST")
        .map(|r| r.headers.get("idempotency-key").expect("a key").to_str().unwrap().to_string())
        .collect();
    assert_eq!(keys.len(), 2);
    assert_eq!(keys[0], keys[1]);
    assert!(keys[0].len() == 32 && keys[0].bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')));
}
