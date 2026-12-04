//! Notes through the core as the apps use it, end to end against the
//! stand-in binary: the lists and their groups, opening and editing a
//! page, another person's edit arriving live, two devices typing in the
//! same line at once, edits made offline, a new note, drawings,
//! notebooks and sections made, renamed, moved and deleted (online and
//! offline, with a note made in a section Hearth has not made yet); and the
//! core's budgets (a list from the device, opening a page, a keystroke).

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
    // On a free port the stand-in takes itself, read from its first line:
    // a port chosen here and handed over raced with the other tests'.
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
    // Its later lines go on to the test's own output.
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
    fn transfer_progress(&self, _: i64, _: i64, _: i64) {}
}

/// What Notes told the app.
#[derive(Default)]
struct Told(Mutex<Vec<String>>);
impl NotesObserver for Told {
    fn notes_changed(&self) {
        self.0.lock().unwrap().push("list".into());
    }
    fn note_changed(&self, id: String) {
        self.0.lock().unwrap().push(format!("page {id}"));
    }
    fn note_renamed(&self, from: String, to: String) {
        self.0.lock().unwrap().push(format!("renamed {from} {to}"));
    }
    fn note_folder_made(&self, from: i64, to: i64) {
        self.0.lock().unwrap().push(format!("folder {from} {to}"));
    }
}

/// A device signed in: `demo`, or `twofa` for a second device (another
/// session, so Hearth relays each one's updates to the other).
async fn device(origin: &str, dir: &std::path::Path, second: bool) -> (Arc<Hearth>, Arc<Told>) {
    let config = CoreConfig {
        origin: origin.into(),
        data_dir: dir.display().to_string(),
        platform: "ios".into(),
        build: 1,
        version: "0.1.0".into(),
        device_name: "Test phone".into(),
    };
    let h = Hearth::new(config, Arc::new(Mem::default()), Arc::new(Quiet)).unwrap();
    if second {
        let SignInStep::SecondFactor { .. } = h.sign_in("twofa".into(), "twofa".into()).await.unwrap() else {
            panic!()
        };
        let SignInStep::SignedIn { .. } = h.second_factor(CodeMethod::Totp, "123456".into()).await.unwrap() else {
            panic!()
        };
    } else {
        let SignInStep::SignedIn { .. } = h.sign_in("demo".into(), "demo".into()).await.unwrap() else { panic!() };
    }
    let told = Arc::new(Told::default());
    h.notes_observe(told.clone());
    h.notes_refresh().await.unwrap();
    (h, told)
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64
}

fn plain(lines: &[NoteLine]) -> Vec<String> {
    lines.iter().map(|l| l.runs.iter().map(|r| r.text.as_str()).collect()).collect()
}

fn para(text: &str) -> NoteLine {
    NoteLine {
        kind: NoteLineKind::Paragraph,
        level: 1,
        depth: 0,
        cont: false,
        quote: 0,
        checked: false,
        runs: vec![NoteRun {
            text: text.into(),
            bold: false,
            italic: false,
            underline: false,
            strike: false,
            code: false,
            highlight: false,
            link: String::new(),
            chip: String::new(),
            extra: String::new(),
        }],
        src: String::new(),
        name: String::new(),
        language: String::new(),
        table: vec![],
        text: String::new(),
        carry: String::new(),
    }
}

async fn until(what: &str, f: impl Fn() -> bool) {
    let start = Instant::now();
    while !f() {
        assert!(start.elapsed() < Duration::from_secs(15), "waited too long for {what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

async fn post(origin: &str, path: &str, body: &str) {
    let c = reqwest::Client::new();
    let r = c.post(format!("{origin}{path}")).body(body.to_string()).send().await.unwrap();
    assert!(r.status().is_success(), "{path}: {}", r.status());
}

/// Waits for a page's run to end after close (it sends and saves what is
/// left first), failing the test rather than hanging.
async fn finish(run: tokio::task::JoinHandle<Result<(), CoreError>>) {
    tokio::time::timeout(Duration::from_secs(20), run).await.expect("the run ended after close").unwrap().unwrap();
}

/// Opens a page, runs it in the background, and answers the editor and
/// the run's task.
fn open(h: &Arc<Hearth>, id: &str) -> (Arc<NoteEditor>, tokio::task::JoinHandle<Result<(), CoreError>>) {
    let e = h.clone().notes_open(id.into()).unwrap();
    let r = e.clone();
    (e, tokio::spawn(async move { r.run().await }))
}

#[tokio::test(flavor = "multi_thread")]
async fn lists_and_groups() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let (h, _) = device(&s.1, dir.path(), false).await;
    let books = h.notes_books().unwrap();
    assert_eq!(books.iter().map(|b| b.name.as_str()).collect::<Vec<_>>(), ["Personal", "Work"]);
    let rows = h.notes_list(NoteScopeArg::All, 100, 0, now(), 0).unwrap();
    assert_eq!(rows[0].title, "Groceries");
    assert_eq!(rows[0].group, NoteGroup::Today);
    assert_eq!(rows[0].stamp, NoteStamp::Time);
    assert_eq!(rows[1].group, NoteGroup::Previous7);
    assert_eq!(rows[3].group, NoteGroup::Previous30);
    assert!(matches!(rows.last().unwrap().group, NoteGroup::Month { .. } | NoteGroup::Year { .. }));
    assert_eq!(rows[0].section, "Notes");
    assert_eq!(rows[0].notebook, "Personal");
    // Pinned first.
    h.notes_pin("p-recipes".into(), true).unwrap();
    let rows = h.notes_list(NoteScopeArg::All, 100, 0, now(), 0).unwrap();
    assert_eq!((rows[0].title.as_str(), rows[0].group), ("Recipes", NoteGroup::Pinned));
    // A section's list, and search on the device and on Hearth.
    assert_eq!(h.notes_count(NoteScopeArg::Section { id: 4103 }).unwrap(), 2);
    assert_eq!(h.notes_search("lisb".into(), now(), 0).unwrap()[0].title, "Weekend in Lisbon");
    assert_eq!(h.notes_search_hearth("tram".into(), now(), 0).await.unwrap()[0].title, "Weekend in Lisbon");
}

#[tokio::test(flavor = "multi_thread")]
async fn editing_live_and_together() {
    let s = standin();
    let (da, db) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, told_a) = device(&s.1, da.path(), false).await;
    let (b, _) = device(&s.1, db.path(), true).await;

    // A opens the page: the checklist, from Hearth (never opened here).
    let (ea, run_a) = open(&a, "p-groceries");
    until("A's first sync", || !ea.lines().is_empty() && ea.lines()[0].kind == NoteLineKind::Task).await;
    assert_eq!(plain(&ea.lines()), ["Bread", "Milk", "Apples", "Coffee beans"]);
    assert!(ea.lines()[0].checked);

    // Another person adds a line on the web: it arrives live.
    told_a.0.lock().unwrap().clear();
    post(&s.1, "/standin/notes/web-edit", r#"{"page":"p-groceries","append":"From the web"}"#).await;
    until("the web's line at A", || plain(&ea.lines()).last().map(String::as_str) == Some("From the web")).await;
    assert!(told_a.0.lock().unwrap().iter().any(|t| t == "page p-groceries"));
    let remote = ea.take_remote();
    assert!(!remote.is_empty());

    // B opens it too; both type in the same line at once.
    let (eb, run_b) = open(&b, "p-groceries");
    until("B's first sync", || plain(&eb.lines()).len() == 5).await;
    let mut la = ea.lines()[1].clone();
    la.runs[0].text = "Milk (oat)".into();
    ea.edit(1, 1, vec![la]).unwrap();
    let mut lb = eb.lines()[1].clone();
    lb.runs[0].text = "Whole Milk".into();
    eb.edit(1, 1, vec![lb]).unwrap();
    let merged = |e: &NoteEditor| plain(&e.lines())[1].clone();
    until("both edits at A", || merged(&ea) == "Whole Milk (oat)").await;
    until("both edits at B", || merged(&eb) == "Whole Milk (oat)").await;

    // Ticking a box and closing: Hearth's file holds it all.
    let mut tick = ea.lines()[2].clone();
    tick.checked = true;
    ea.edit(2, 1, vec![tick]).unwrap();
    ea.close();
    eb.close();
    finish(run_a).await;
    finish(run_b).await;
    let (c, _) = device(&s.1, tempfile::tempdir().unwrap().path(), false).await;
    let (ec, run_c) = open(&c, "p-groceries");
    // Hearth's state, then the updates after it.
    until("C's sync", || plain(&ec.lines()).len() == 5 && ec.lines()[2].checked).await;
    assert_eq!(merged(&ec), "Whole Milk (oat)");
    ec.close();
    finish(run_c).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn offline_edits_are_kept_and_sent() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let (h, _) = device(&s.1, dir.path(), false).await;
    let (e, run) = open(&h, "p-books");
    until("sync", || plain(&e.lines()).len() == 3).await;
    post(&s.1, "/standin/network", r#"{"up":false}"#).await;
    e.edit(3, 0, vec![para("Written offline")]).unwrap();
    e.close();
    // The run ends with what is left kept on the device.
    finish(run).await;
    post(&s.1, "/standin/network", r#"{"up":true}"#).await;
    // Meanwhile someone changes the page on the web.
    post(&s.1, "/standin/notes/web-edit", r#"{"page":"p-books","append":"Web meanwhile"}"#).await;
    h.notes_refresh().await.unwrap();
    let (other, _) = device(&s.1, tempfile::tempdir().unwrap().path(), false).await;
    let (eo, run_o) = open(&other, "p-books");
    until("both lines", || {
        let p = plain(&eo.lines());
        p.contains(&"Written offline".to_string()) && p.contains(&"Web meanwhile".to_string())
    })
    .await;
    eo.close();
    finish(run_o).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_note_reaches_hearth_and_an_empty_one_does_not() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let (h, told) = device(&s.1, dir.path(), false).await;
    let before = h.notes_count(NoteScopeArg::All).unwrap();
    // Empty: dropped on close.
    let id = h.notes_new(None, false).await.unwrap();
    assert!(id.starts_with("local-"));
    let (e, run) = open(&h, &id);
    assert!(e.close());
    finish(run).await;
    assert_eq!(h.notes_count(NoteScopeArg::All).unwrap(), before);
    // With a title and a line: made on Hearth, the id follows.
    let id = h.notes_new(Some(4102), false).await.unwrap();
    let (e, run) = open(&h, &id);
    // A second run of the same page (a screen's task started again) does
    // nothing: the page is made on Hearth once.
    let again = e.clone();
    let second = tokio::spawn(async move { again.run().await });
    e.set_title("P".into());
    e.set_title("Packing list".into());
    e.edit(0, 1, vec![para("Passport")]).unwrap();
    until("made on Hearth", || !e.id().starts_with("local-")).await;
    until("told of the new id", || told.0.lock().unwrap().iter().any(|t| t.starts_with(&format!("renamed {id} "))))
        .await;
    e.close();
    finish(run).await;
    h.notes_refresh().await.unwrap();
    let rows = h.notes_list(NoteScopeArg::Section { id: 4102 }, 10, 0, now(), 0).unwrap();
    let made = rows.iter().find(|r| r.title == "Packing list").expect("on Hearth");
    assert_eq!(made.snippet, "Passport");
    assert_eq!(rows.iter().filter(|r| r.snippet == "Passport" || r.title == "P").count(), 1, "made once");
    finish(second).await;
    // A Quick Note goes into Quick Notes, made on first use.
    h.notes_new(None, true).await.unwrap();
    let books = h.notes_books().unwrap();
    assert!(books[0].sections.iter().any(|s| s.name == "Quick Notes"));
}

/// The notebooks as "Name: Section, Section", in order.
fn tree(h: &Hearth) -> Vec<String> {
    h.notes_books()
        .unwrap()
        .iter()
        .map(|b| format!("{}: {}", b.name, b.sections.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(", ")))
        .collect()
}

/// A notebook's id and its sections' ids, by name.
fn book(h: &Hearth, name: &str) -> (i64, Vec<i64>) {
    let books = h.notes_books().unwrap();
    let b = books.iter().find(|b| b.name == name).unwrap_or_else(|| panic!("no notebook {name}"));
    (b.id, b.sections.iter().map(|s| s.id).collect())
}

#[tokio::test(flavor = "multi_thread")]
async fn folders_made_renamed_moved_and_deleted_online() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let (h, _) = device(&s.1, dir.path(), false).await;
    // Made on Hearth at once, with Hearth's first section; names cleaned
    // as Hearth cleans them.
    let garden = h.notes_create_notebook("  Garden ".into()).await.unwrap();
    assert!(garden > 0);
    assert_eq!(tree(&h).last().unwrap(), "Garden: General");
    // Refused names: Hearth's words, nothing changed.
    let taken = h.notes_create_notebook("Garden".into()).await.unwrap_err();
    assert!(matches!(taken, CoreError::Refused { status: 409, .. }), "{taken:?}");
    assert!(matches!(h.notes_create_notebook("..".into()).await, Err(CoreError::Refused { status: 400, .. })));
    let seeds = h.notes_create_section(garden, "Seeds".into()).await.unwrap();
    assert!(seeds > 0);
    h.notes_rename_folder(NoteFolderKind::Section, seeds, "Seedlings".into()).await.unwrap();
    h.notes_move_folder(NoteFolderKind::Section, seeds, 0).await.unwrap();
    h.notes_move_folder(NoteFolderKind::Notebook, garden, 0).await.unwrap();
    h.notes_rename_folder(NoteFolderKind::Notebook, 4002, "Office".into()).await.unwrap();
    let want = ["Garden: Seedlings, General", "Personal: Notes, Travel", "Office: Meetings"];
    assert_eq!(tree(&h), want);
    // Hearth holds the same.
    h.notes_refresh().await.unwrap();
    assert_eq!(tree(&h), want);
    // A section and a notebook deleted, their pages with them.
    h.notes_delete_folder(NoteFolderKind::Section, 4102).await.unwrap();
    h.notes_delete_folder(NoteFolderKind::Notebook, 4002).await.unwrap();
    assert_eq!(h.notes_count(NoteScopeArg::Section { id: 4103 }).unwrap(), 0);
    h.notes_refresh().await.unwrap();
    assert_eq!(tree(&h), ["Garden: Seedlings, General", "Personal: Notes"]);
    // A rename Hearth refuses (a name taken there meanwhile by another
    // device) comes back as its error, and the tree is Hearth's again.
    let (other, _) = device(&s.1, tempfile::tempdir().unwrap().path(), false).await;
    other.notes_create_notebook("Recipes".into()).await.unwrap();
    let e = h.notes_rename_folder(NoteFolderKind::Notebook, garden, "Recipes".into()).await.unwrap_err();
    assert!(matches!(e, CoreError::Refused { status: 409, .. }), "{e:?}");
    assert_eq!(tree(&h), ["Garden: Seedlings, General", "Personal: Notes", "Recipes: General"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn folders_made_offline_reach_hearth_in_order() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let (h, told) = device(&s.1, dir.path(), false).await;
    post(&s.1, "/standin/network", r#"{"up":false}"#).await;
    // Offline: placeholders, shown at once.
    let trips = h.notes_create_notebook("Trips".into()).await.unwrap();
    assert!(trips < 0);
    let japan = h.notes_create_section(trips, "Japan".into()).await.unwrap();
    assert!(japan < 0 && japan != trips);
    h.notes_rename_folder(NoteFolderKind::Notebook, trips, "Travel plans".into()).await.unwrap();
    h.notes_move_folder(NoteFolderKind::Section, japan, 0).await.unwrap();
    h.notes_delete_folder(NoteFolderKind::Section, 4103).await.unwrap();
    assert_eq!(tree(&h), ["Personal: Notes, Travel", "Work: ", "Travel plans: Japan, General"]);
    // A note in the new section: kept until Hearth has the section.
    let page = h.notes_new(Some(japan), false).await.unwrap();
    let (e, run) = open(&h, &page);
    e.set_title("Kyoto".into());
    e.edit(0, 1, vec![para("Temples")]).unwrap();
    e.close();
    finish(run).await;
    assert_eq!(h.notes_count(NoteScopeArg::Section { id: japan }).unwrap(), 1);
    // A notebook Hearth will refuse: the same name made elsewhere first.
    let ideas = h.notes_create_notebook("Ideas".into()).await.unwrap();
    let ideas_first = book(&h, "Ideas").1[0];
    let stray = h.notes_new(Some(ideas_first), false).await.unwrap();
    let (e, run) = open(&h, &stray);
    e.set_title("Stray thought".into());
    e.close();
    finish(run).await;

    post(&s.1, "/standin/network", r#"{"up":true}"#).await;
    let (other, _) = device(&s.1, tempfile::tempdir().unwrap().path(), false).await;
    other.notes_create_notebook("Ideas".into()).await.unwrap();
    h.notes_refresh().await.unwrap();
    // Hearth's ids, the app told of each.
    let (real, sections) = book(&h, "Travel plans");
    assert!(real > 0 && sections.iter().all(|s| *s > 0));
    let told = told.0.lock().unwrap().clone();
    assert!(told.contains(&format!("folder {trips} {real}")), "{told:?}");
    assert!(told.contains(&format!("folder {japan} {}", sections[0])), "{told:?}");
    assert!(!told.iter().any(|t| t.starts_with(&format!("folder {ideas} "))));
    // Hearth holds it all, in the order each reached it (the other
    // device's Ideas first).
    assert_eq!(tree(&h), ["Personal: Notes, Travel", "Work: ", "Ideas: General", "Travel plans: Japan, General"]);
    let rows = h.notes_list(NoteScopeArg::Section { id: sections[0] }, 10, 0, now(), 0).unwrap();
    assert_eq!(rows.iter().map(|r| r.title.as_str()).collect::<Vec<_>>(), ["Kyoto"]);
    // The refused notebook's note is not lost: in the first section.
    let rows = h.notes_list(NoteScopeArg::Section { id: 4101 }, 50, 0, now(), 0).unwrap();
    assert!(rows.iter().any(|r| r.title == "Stray thought"), "{:?}", rows.iter().map(|r| &r.title).collect::<Vec<_>>());
}

#[tokio::test(flavor = "multi_thread")]
async fn drawings_merge_by_stroke() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let (h, _) = device(&s.1, dir.path(), false).await;
    let (e, run) = open(&h, "p-gift");
    until("sync", || !e.path().is_empty()).await;
    let src = h.notes_new_ink("p-gift".into(), 390.0).await.unwrap();
    assert!(src.starts_with("../_resources/") && src.ends_with("ink.ink.svg"));
    let path = e.file_path(src);
    let empty = h.notes_read_ink(path.clone()).await.unwrap();
    assert_eq!((empty.width, empty.strokes.len()), (390.0, 0));
    let stroke = |id: &str| InkStroke {
        id: id.into(),
        color: "#1d1d1f".into(),
        width: 4.0,
        highlighter: false,
        points: vec![InkPoint { x: 1.0, y: 1.0, pressure: 0.4 }, InkPoint { x: 30.0, y: 20.0, pressure: 0.6 }],
    };
    // Two devices draw at once: both strokes stay.
    let mut a = empty.clone();
    a.strokes.push(stroke("aaaaaaaaaaaa"));
    h.notes_save_ink(path.clone(), a, vec!["aaaaaaaaaaaa".into()], vec![]).await.unwrap();
    let mut b = empty.clone();
    b.strokes.push(stroke("bbbbbbbbbbbb"));
    let both = h.notes_save_ink(path.clone(), b, vec!["bbbbbbbbbbbb".into()], vec![]).await.unwrap();
    assert_eq!(both.strokes.len(), 2);
    let local = h.notes_file(path).await.unwrap();
    let svg = std::fs::read_to_string(local).unwrap();
    assert!(svg.contains("<path d=\"M") && svg.contains("hearth-ink"));
    e.close();
    finish(run).await;
}

/// The budgets (plan 5.4): a list of 10,000 pages from the device in
/// 100 ms, opening a kept page of 300 lines in 100 ms, a keystroke in a
/// line of a 5,000-line page within a frame (16 ms). Measured on an
/// optimised build only: a debug build reports and does not judge.
#[tokio::test(flavor = "multi_thread")]
async fn budgets() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    post(&s.1, "/standin/notes/many", r#"{"count":10000}"#).await;
    let (h, _) = device(&s.1, dir.path(), false).await;
    assert!(h.notes_count(NoteScopeArg::All).unwrap() > 10_000);
    let judged = !cfg!(debug_assertions);
    let check = |what: &str, took: Duration, budget: Duration| {
        eprintln!("budget {what}: {took:?} (budget {budget:?})");
        if judged {
            assert!(took <= budget, "{what}: {took:?} over {budget:?}");
        }
    };
    // A long page: open it once (kept on the device), then again.
    let (e, run) = open(&h, "p-plan");
    until("sync", || plain(&e.lines()).len() >= 3).await;
    let lines: Vec<NoteLine> = (0..5000).map(|i| para(&format!("Line {i} of a long page with some words"))).collect();
    e.edit(0, 0, lines).unwrap();
    // A keystroke in the middle.
    let mut worst = Duration::ZERO;
    for k in 0..30 {
        let mut l = e.lines()[2500].clone();
        l.runs[0].text.push(char::from(b'a' + k as u8 % 26));
        let t = Instant::now();
        e.edit(2500, 1, vec![l]).unwrap();
        worst = worst.max(t.elapsed());
    }
    check("keystroke, 5,000 lines", worst, Duration::from_millis(16));
    e.close();
    finish(run).await;
    let t = Instant::now();
    let e = h.clone().notes_open("p-plan".into()).unwrap();
    let n = e.lines().len();
    check("open a kept page", t.elapsed(), Duration::from_millis(100));
    assert!(n > 5000);
    drop(e);
    let t = Instant::now();
    let rows = h.notes_list(NoteScopeArg::All, 200, 0, now(), 0).unwrap();
    check("first rows of the list", t.elapsed(), Duration::from_millis(100));
    assert!(!rows.is_empty());
}
