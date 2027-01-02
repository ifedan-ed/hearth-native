//! Tasks through the core as the apps use it, end to end against the
//! stand-in binary: the side bar and views from the device, quick add
//! with Hearth's reading of the line, completing, moving to a section,
//! adding offline and syncing after, a change on the web arriving live,
//! and the core's budgets (a view from the device, a quick add to its
//! row).

use hearth_core::*;
use std::collections::HashMap;
use std::process::{Child, Command};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct Standin(Child, String);
impl Drop for Standin {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn standin() -> Standin {
    let mut child = Command::new(env!("CARGO_BIN_EXE_hearth-standin"))
        .args(["--listen", "127.0.0.1:0"])
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut err = std::io::BufReader::new(child.stderr.take().unwrap());
    let mut line = String::new();
    std::io::BufRead::read_line(&mut err, &mut line).unwrap();
    let listen = line.trim().rsplit(' ').next().unwrap().to_string();
    assert!(line.contains("listening on"), "the stand-in did not start: {line}");
    std::thread::spawn(move || {
        let _ = std::io::copy(&mut err, &mut std::io::stderr());
    });
    Standin(child, format!("http://{listen}"))
}

#[derive(Default)]
struct Mem(Mutex<HashMap<String, String>>);
impl SecretStore for Mem {
    fn get(&self, k: String) -> Option<String> {
        self.0.lock().unwrap().get(&k).cloned()
    }
    fn set(&self, k: String, v: String) {
        self.0.lock().unwrap().insert(k, v);
    }
    fn delete(&self, k: String) {
        self.0.lock().unwrap().remove(&k);
    }
}

struct Quiet;
impl CoreObserver for Quiet {
    fn folder_changed(&self, _: String) {}
    fn signed_out(&self) {}
    fn wiped(&self) {}
    fn transfers_changed(&self) {}
    fn transfer_progress(&self, _: i64, _: i64, _: i64, _: i64) {}
    fn transfer_notice(&self, _: String) {}
}

/// What Tasks told the app.
#[derive(Default)]
struct Told(Mutex<Vec<String>>);
impl TasksObserver for Told {
    fn tasks_changed(&self) {
        self.0.lock().unwrap().push("changed".into());
    }
    fn task_renamed(&self, from: String, to: String) {
        self.0.lock().unwrap().push(format!("renamed {from} {to}"));
    }
    fn tasks_refused(&self, words: String) {
        self.0.lock().unwrap().push(format!("refused {words}"));
    }
}

/// demo signed in, Tasks read once.
async fn device(origin: &str, dir: &std::path::Path) -> (Arc<Hearth>, Arc<Told>) {
    let config = CoreConfig {
        origin: origin.into(),
        data_dir: dir.display().to_string(),
        platform: "android".into(),
        build: 1,
        version: "0.1.0".into(),
        device_name: "Test phone".into(),
    };
    let h = Hearth::new(config, Arc::new(Mem::default()), Arc::new(Quiet)).unwrap();
    let SignInStep::SignedIn { .. } = h.sign_in("demo".into(), "demo".into()).await.unwrap() else { panic!() };
    // The app in front: the account's live connection opens.
    h.live_front(true);
    let told = Arc::new(Told::default());
    h.tasks_observe(told.clone());
    h.tasks_refresh().await.unwrap();
    (h, told)
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64
}

const ZONE: &str = "UTC";

fn rows(h: &Hearth, v: TaskViewArg) -> Vec<TaskRow> {
    h.tasks_view(v, TaskSortArg::Manual, false, now(), 0).unwrap().groups.into_iter().flat_map(|g| g.rows).collect()
}

fn row(h: &Hearth, v: TaskViewArg, summary: &str) -> Option<TaskRow> {
    rows(h, v).into_iter().find(|r| r.summary == summary)
}

async fn post(origin: &str, path: &str, body: &str) {
    let c = reqwest::Client::new();
    let r = c.post(format!("{origin}{path}")).body(body.to_string()).send().await.unwrap();
    assert!(r.status().is_success(), "{path}: {}", r.status());
}

async fn until(what: &str, f: impl Fn() -> bool) {
    let start = Instant::now();
    while !f() {
        assert!(start.elapsed() < Duration::from_secs(15), "waited too long for {what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

const ERRANDS: i64 = 502;

#[tokio::test(flavor = "multi_thread")]
async fn views_and_the_side_bar() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let (h, _) = device(&s.1, dir.path()).await;
    let nav = h.tasks_nav(now(), 0).unwrap();
    assert_eq!(nav.inbox.as_ref().map(|l| l.name.as_str()), Some("Inbox"));
    assert_eq!(nav.lists.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["Errands", "Work"]);
    // Pay rent (overdue), Call the bank, Water the plants.
    assert_eq!(nav.today, 3);
    assert_eq!(nav.important, 2);
    assert_eq!(nav.inbox.unwrap().open_count, 3);
    // Today: Overdue first, then today's.
    let today = h.tasks_view(TaskViewArg::Today, TaskSortArg::Manual, false, now(), 0).unwrap();
    assert_eq!(today.groups[0].kind, TaskGroupKind::Overdue);
    assert_eq!(today.groups[0].rows[0].summary, "Pay rent");
    assert!(today.groups[0].rows[0].due.as_ref().unwrap().overdue);
    // Errands under its sections, Work's subtasks under their parent.
    let errands = h.tasks_view(TaskViewArg::List { id: ERRANDS }, TaskSortArg::Manual, false, now(), 0).unwrap();
    let kinds: Vec<TaskGroupKind> = errands.groups.iter().map(|g| g.kind.clone()).collect();
    assert_eq!(
        kinds,
        [TaskGroupKind::Section { name: "Shops".into() }, TaskGroupKind::Section { name: "Phone".into() }]
    );
    let work = rows(&h, TaskViewArg::List { id: 503 });
    assert_eq!(
        work.iter().map(|r| (r.summary.as_str(), r.depth)).collect::<Vec<_>>(),
        [("Plan the offsite", 0), ("Find a venue", 1), ("Draft the agenda", 1)]
    );
    assert_eq!(work[0].children, 2);
    // The finished one shows only when asked.
    let all = h.tasks_view(TaskViewArg::List { id: 503 }, TaskSortArg::Manual, true, now(), 0).unwrap();
    assert_eq!(all.done_count, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn quick_add_complete_and_move_to_a_section() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let (h, told) = device(&s.1, dir.path()).await;
    let line = "Buy milk tomorrow #Errands /Shops p1 @dairy";
    let read = h.tasks_parse(line.into(), 0, ZONE.into(), now(), 0).await.unwrap();
    assert_eq!((read.title.as_str(), read.list, read.section.as_str()), ("Buy milk", ERRANDS, "Shops"));
    assert_eq!(read.due.as_ref().map(|d| (d.day_offset, d.all_day)), Some((1, true)));
    let kinds: Vec<&str> = read.spans.iter().map(|s| s.kind.as_str()).collect();
    assert_eq!(kinds, ["date", "list", "section", "priority", "label"]);
    // Shown at once, where the reading said, before Hearth has it.
    let id =
        h.tasks_quick_add(line.into(), TaskViewArg::All, String::new(), ZONE.into(), Some(read), now(), 0).unwrap();
    let r = row(&h, TaskViewArg::List { id: ERRANDS }, "Buy milk").unwrap();
    assert_eq!((r.id.as_str(), r.section.as_str(), r.priority, r.on_hearth), (id.as_str(), "Shops", 1, false));
    h.tasks_refresh().await.unwrap();
    let r = row(&h, TaskViewArg::List { id: ERRANDS }, "Buy milk").unwrap();
    assert!(r.on_hearth && r.id.starts_with("502/"), "{}", r.id);
    assert_eq!(r.labels, ["dairy"]);
    assert!(told.0.lock().unwrap().contains(&format!("renamed {id} {}", r.id)));

    // Completed, then moved into another section.
    h.tasks_complete(r.id.clone(), true, false, now()).unwrap();
    assert!(row(&h, TaskViewArg::List { id: ERRANDS }, "Buy milk").is_none());
    let bank = row(&h, TaskViewArg::Today, "Call the bank").unwrap();
    h.tasks_move(bank.id.clone(), ERRANDS).unwrap();
    h.tasks_update(bank.id.clone(), TaskEditArg { section: Some("Phone".into()), ..TaskEditArg::default() }).unwrap();
    h.tasks_refresh().await.unwrap();
    assert_eq!(h.tasks_waiting().unwrap(), 0);
    let errands = h.tasks_view(TaskViewArg::List { id: ERRANDS }, TaskSortArg::Manual, true, now(), 0).unwrap();
    let phone = errands.groups.iter().find(|g| g.kind == TaskGroupKind::Section { name: "Phone".into() }).unwrap();
    assert!(phone.rows.iter().any(|r| r.summary == "Call the bank" && r.on_hearth));
    assert!(errands.groups.iter().flat_map(|g| &g.rows).any(|r| r.summary == "Buy milk" && r.done));
    // A repeating task done moves to its next day and stays open.
    let water = row(&h, TaskViewArg::Today, "Water the plants").unwrap();
    h.tasks_complete(water.id.clone(), true, false, now()).unwrap();
    h.tasks_refresh().await.unwrap();
    let w = row(&h, TaskViewArg::Upcoming, "Water the plants").unwrap();
    assert_eq!((w.done, w.due.unwrap().day_offset), (false, 1));
}

#[tokio::test(flavor = "multi_thread")]
async fn added_offline_then_synced() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let (h, _) = device(&s.1, dir.path()).await;
    post(&s.1, "/standin/network", r#"{"up":false}"#).await;
    // No reading offline: the line as typed, at once.
    assert!(matches!(
        h.tasks_parse("Ring Ada tomorrow".into(), 0, ZONE.into(), now(), 0).await,
        Err(CoreError::Offline)
    ));
    let id = h
        .tasks_quick_add("Ring Ada tomorrow".into(), TaskViewArg::All, String::new(), ZONE.into(), None, now(), 0)
        .unwrap();
    assert_eq!(row(&h, TaskViewArg::All, "Ring Ada tomorrow").unwrap().id, id);
    let dentist = row(&h, TaskViewArg::Important, "Book the dentist").unwrap();
    h.tasks_complete(dentist.id.clone(), true, false, now()).unwrap();
    assert!(matches!(h.tasks_refresh().await, Err(CoreError::Offline)));
    assert_eq!(h.tasks_waiting().unwrap(), 2);
    // Back online: Hearth reads the line now.
    post(&s.1, "/standin/network", r#"{"up":true}"#).await;
    h.tasks_refresh().await.unwrap();
    assert_eq!(h.tasks_waiting().unwrap(), 0);
    let r = row(&h, TaskViewArg::Upcoming, "Ring Ada").unwrap();
    assert!(r.on_hearth);
    assert_eq!(r.due.unwrap().day_offset, 1);
    assert!(row(&h, TaskViewArg::Important, "Book the dentist").is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_on_the_web_arrives_live() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let (h, _) = device(&s.1, dir.path()).await;
    let runner = h.clone();
    let run = tokio::spawn(async move { runner.tasks_run().await });
    // The run's stream is open once its first read is done.
    tokio::time::sleep(Duration::from_millis(500)).await;
    post(&s.1, "/standin/tasks/web-add", r#"{"summary":"From the web","list":501}"#).await;
    until("the web's task", || row(&h, TaskViewArg::All, "From the web").is_some()).await;
    // A change made here is sent by the run, with no refresh asked.
    let r = row(&h, TaskViewArg::All, "From the web").unwrap();
    h.tasks_complete(r.id, true, false, now()).unwrap();
    until("the change sent", || h.tasks_waiting().unwrap() == 0).await;
    h.tasks_stop();
    tokio::time::timeout(Duration::from_secs(5), run).await.expect("the run ended").unwrap().unwrap();
}

/// The budgets (plan 5.4): a view of 2,000 tasks from the device in
/// 100 ms, a quick add to its row read back within a frame (16 ms).
/// Judged on an optimised build only: a debug build reports.
#[tokio::test(flavor = "multi_thread")]
async fn budgets() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    post(&s.1, "/standin/tasks/many", r#"{"count":2000}"#).await;
    let (h, _) = device(&s.1, dir.path()).await;
    let judged = !cfg!(debug_assertions);
    let check = |what: &str, took: Duration, budget: Duration| {
        eprintln!("budget {what}: {took:?} (budget {budget:?})");
        if judged {
            assert!(took <= budget, "{what}: {took:?} over {budget:?}");
        }
    };
    let t = Instant::now();
    let v = h.tasks_view(TaskViewArg::All, TaskSortArg::Manual, false, now(), 0).unwrap();
    let nav = h.tasks_nav(now(), 0).unwrap();
    check("a view of 2,000 tasks and the side bar", t.elapsed(), Duration::from_millis(100));
    assert!(v.total > 2000 && nav.all > 2000);
    let mut worst = Duration::ZERO;
    for i in 0..20 {
        let t = Instant::now();
        let id = h
            .tasks_quick_add(format!("Quick {i}"), TaskViewArg::Today, String::new(), ZONE.into(), None, now(), 0)
            .unwrap();
        let today = h.tasks_view(TaskViewArg::Today, TaskSortArg::Manual, false, now(), 0).unwrap();
        worst = worst.max(t.elapsed());
        assert!(today.groups.iter().flat_map(|g| &g.rows).any(|r| r.id == id));
    }
    check("quick add to its row", worst, Duration::from_millis(16));
}

/// Hearth makes a task and its answer never arrives: sent again, it is
/// there once.
#[tokio::test(flavor = "multi_thread")]
async fn a_task_whose_answer_was_lost_is_made_once() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let (h, _) = device(&s.1, dir.path()).await;
    post(&s.1, "/standin/lose", r#"{"call":"POST /api/v1/tasks/quick"}"#).await;
    h.tasks_quick_add("Ring Ada".into(), TaskViewArg::All, String::new(), ZONE.into(), None, now(), 0).unwrap();
    let _ = h.tasks_refresh().await;
    for _ in 0..3 {
        let _ = h.tasks_refresh().await;
    }
    assert_eq!(h.tasks_waiting().unwrap(), 0);
    let made: Vec<TaskRow> = rows(&h, TaskViewArg::All).into_iter().filter(|r| r.summary == "Ring Ada").collect();
    assert_eq!(made.len(), 1, "{:?}", made.iter().map(|r| &r.id).collect::<Vec<_>>());
    assert!(made[0].on_hearth);
}
