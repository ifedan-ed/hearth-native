//! Notes through the core as the apps use it, end to end against the
//! stand-in binary: the lists and their groups, opening and editing a
//! page, another person's edit arriving live, two devices typing in the
//! same line at once, edits made offline, a new note, drawings,
//! notebooks and sections made, renamed, moved and deleted (online and
//! offline, with a note made in a section Hearth has not made yet); tags;
//! and the core's budgets (a list from the device, opening a page, a
//! keystroke).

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
    fn transfer_progress(&self, _: i64, _: i64, _: i64, _: i64) {}
    fn transfer_notice(&self, _: String) {}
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
    device_with(origin, dir, second, Arc::default()).await
}

/// A device whose secrets the test keeps, to start the app anew on them:
/// signed in unless they hold a session.
async fn device_with(origin: &str, dir: &std::path::Path, second: bool, secrets: Arc<Mem>) -> (Arc<Hearth>, Arc<Told>) {
    let known = !secrets.0.lock().unwrap().is_empty();
    let config = CoreConfig {
        origin: origin.into(),
        data_dir: dir.display().to_string(),
        platform: "ios".into(),
        build: 1,
        version: "0.1.0".into(),
        device_name: "Test phone".into(),
    };
    let h = Hearth::new(config, secrets, Arc::new(Quiet)).unwrap();
    if known {
        assert!(h.restore_kept().unwrap().is_some(), "the session kept");
    } else if second {
        let SignInStep::SecondFactor { .. } = h.sign_in("twofa".into(), "twofa".into()).await.unwrap() else {
            panic!()
        };
        let SignInStep::SignedIn { .. } = h.second_factor(CodeMethod::Totp, "123456".into()).await.unwrap() else {
            panic!()
        };
    } else {
        let SignInStep::SignedIn { .. } = h.sign_in("demo".into(), "demo".into()).await.unwrap() else { panic!() };
    }
    // The app in front: the account's live connection opens.
    h.live_front(true);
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

/// A page as the device keeps it, read as a new process would.
fn kept_page(dir: &std::path::Path, id: &str) -> hearth_core_store::NoteBody {
    let file = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|f| f.path())
        .find(|f| f.extension().is_some_and(|x| x == "sqlite"))
        .expect("the account's store");
    hearth_core_store::Store::open(&file).unwrap().note_body(id).unwrap().expect("the page's body")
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
    // The stand-in stamps Groceries 40 minutes before startup. Check the
    // UTC day of that edit and the first millisecond of the next one.
    let updated = h.notes_row("p-groceries".into(), 0, 0).unwrap().unwrap().updated_ms;
    let day = 86_400_000;
    let midnight = (updated.div_euclid(day) + 1) * day;
    let rows = h.notes_list(NoteScopeArg::All, 100, 0, midnight - 1, 0).unwrap();
    assert_eq!(rows[0].title, "Groceries");
    assert_eq!(rows[0].group, NoteGroup::Today);
    assert_eq!(rows[0].stamp, NoteStamp::Time);
    assert_eq!(rows[1].group, NoteGroup::Previous7);
    assert_eq!(rows[3].group, NoteGroup::Previous30);
    assert!(matches!(rows.last().unwrap().group, NoteGroup::Month { .. } | NoteGroup::Year { .. }));
    assert_eq!(rows[0].section, "Notes");
    assert_eq!(rows[0].notebook, "Personal");
    let next = h.notes_list(NoteScopeArg::All, 100, 0, midnight, 0).unwrap();
    assert_eq!(next[0].id, rows[0].id);
    assert_eq!(next[0].group, NoteGroup::Previous7);
    assert_eq!(next[0].stamp, NoteStamp::Weekday);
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

/// The network goes while a page is open and live (its event stream
/// ends, the catch-up after it fails): the run goes on, what is typed
/// afterwards is kept on the device (a new process finds it) and sent
/// when Hearth is back. The run once ended here without a word, and
/// everything typed after it stayed in memory.
#[tokio::test(flavor = "multi_thread")]
async fn typing_goes_on_through_a_lost_network() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let (h, _) = device(&s.1, dir.path(), false).await;
    let (e, run) = open(&h, "p-books");
    until("sync", || plain(&e.lines()).len() == 3).await;
    // Live: an edit goes through Hearth's relay and is saved.
    e.edit(3, 0, vec![para("Before the blip")]).unwrap();
    tokio::time::sleep(Duration::from_millis(2500)).await;
    post(&s.1, "/standin/network", r#"{"up":false}"#).await;
    // The stream has ended and the catch-up has failed by now.
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert!(!run.is_finished(), "the run goes on while the page is open");
    e.edit(4, 0, vec![para("Typed after the blip")]).unwrap();
    // Kept on the device without the page being closed: what a new
    // process (the app killed here) opens.
    let kept = || kept_page(dir.path(), "p-books").dirty;
    until("the edit kept on the device", kept).await;
    // Hearth is back: the same run sends it, nothing closed or reopened.
    post(&s.1, "/standin/network", r#"{"up":true}"#).await;
    let (other, _) = device(&s.1, tempfile::tempdir().unwrap().path(), false).await;
    let start = Instant::now();
    loop {
        other.notes_refresh().await.unwrap();
        let (eo, run_o) = open(&other, "p-books");
        tokio::time::sleep(Duration::from_millis(700)).await;
        let p = plain(&eo.lines());
        eo.close();
        finish(run_o).await;
        if p.contains(&"Typed after the blip".to_string()) && p.contains(&"Before the blip".to_string()) {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(30), "the edit made after the blip never reached Hearth: {p:?}");
    }
    e.close();
    finish(run).await;
}

/// A page left with no run going (its run ended on a refusal): close
/// keeps what was typed on the device.
#[tokio::test(flavor = "multi_thread")]
async fn closing_without_a_run_keeps_the_page() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let (h, _) = device(&s.1, dir.path(), false).await;
    let (e, run) = open(&h, "p-books");
    until("sync", || plain(&e.lines()).len() == 3).await;
    e.close();
    finish(run).await;
    // Opened again and typed in with no run at all.
    let e = h.clone().notes_open("p-books".into()).unwrap();
    e.edit(3, 0, vec![para("Typed with no run")]).unwrap();
    e.close();
    drop(e);
    let e = h.clone().notes_open("p-books".into()).unwrap();
    assert!(plain(&e.lines()).contains(&"Typed with no run".to_string()), "close kept the page");
}

/// A page edited offline was deleted on Hearth meanwhile: the refresh
/// goes on (the lists are brought up to date, the dirty page after it is
/// sent), and what was typed is kept as a new note, made on Hearth by the
/// next refresh. One refused page once failed every refresh from then on.
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_page_does_not_hold_up_the_rest() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let (h, _) = device(&s.1, dir.path(), false).await;
    // Two pages opened and synced, then edited with no network.
    let (books, run_b) = open(&h, "p-books");
    let (gift, run_g) = open(&h, "p-gift");
    until("sync", || plain(&books.lines()).len() == 3 && !gift.path().is_empty()).await;
    post(&s.1, "/standin/network", r#"{"up":false}"#).await;
    books.edit(3, 0, vec![para("Kept though deleted")]).unwrap();
    let n = gift.lines().len() as u32;
    gift.edit(n, 0, vec![para("Sent after the refused one")]).unwrap();
    books.close();
    gift.close();
    finish(run_b).await;
    finish(run_g).await;
    post(&s.1, "/standin/network", r#"{"up":true}"#).await;
    // Meanwhile the first page is deleted on the web.
    let (web, _) = device(&s.1, tempfile::tempdir().unwrap().path(), false).await;
    web.notes_delete("p-books".into()).await.unwrap();

    h.notes_refresh().await.expect("a refused page does not fail the refresh");
    let rows = h.notes_list(NoteScopeArg::All, 100, 0, now(), 0).unwrap();
    assert!(!rows.iter().any(|r| r.id == "p-books"), "the deleted page is gone from the list");
    let copy = rows.iter().find(|r| r.id.starts_with("local-")).expect("the text kept as a new note");
    let title = copy.title.clone();
    let e = h.clone().notes_open(copy.id.clone()).unwrap();
    assert!(plain(&e.lines()).contains(&"Kept though deleted".to_string()));
    drop(e);
    // The page after it was sent in the same refresh.
    web.notes_refresh().await.unwrap();
    let (eg, run) = open(&web, "p-gift");
    until("the second page's edit on Hearth", || {
        plain(&eg.lines()).contains(&"Sent after the refused one".to_string())
    })
    .await;
    eg.close();
    finish(run).await;
    // The next refresh makes the kept note on Hearth.
    h.notes_refresh().await.unwrap();
    let rows = h.notes_list(NoteScopeArg::All, 100, 0, now(), 0).unwrap();
    assert!(!rows.iter().any(|r| r.id.starts_with("local-")), "made on Hearth");
    web.notes_refresh().await.unwrap();
    let made = web.notes_list(NoteScopeArg::All, 100, 0, now(), 0).unwrap();
    let made = made.iter().find(|r| r.title == title).expect("the kept note is on Hearth");
    let (em, run) = open(&web, &made.id);
    until("the kept note's text on Hearth", || plain(&em.lines()).contains(&"Kept though deleted".to_string())).await;
    em.close();
    finish(run).await;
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
    // A Quick Note goes into the inbox (Quick Notes) at once, made on
    // Hearth with the page.
    let quick = h.notes_new(None, true).await.unwrap();
    assert_eq!(h.notes_row(quick.clone(), now(), 0).unwrap().unwrap().section, "Quick Notes");
    let (e, run) = open(&h, &quick);
    e.edit(0, 1, vec![para("Bins out Thursday")]).unwrap();
    e.close();
    finish(run).await;
    let books = h.notes_books().unwrap();
    let inbox = books[0].sections.iter().find(|s| s.name == "Quick Notes").expect("the inbox made");
    h.notes_refresh().await.unwrap();
    let rows = h.notes_list(NoteScopeArg::Section { id: inbox.id }, 10, 0, now(), 0).unwrap();
    assert_eq!(rows.iter().map(|r| r.title.as_str()).collect::<Vec<_>>(), ["Bins out Thursday"]);
}

/// A file in a test's folder, as a picker or recorder leaves one.
fn file_of(dir: &std::path::Path, name: &str, bytes: &[u8]) -> String {
    let p = dir.join(name);
    std::fs::write(&p, bytes).unwrap();
    p.display().to_string()
}

/// A chosen file added to a page, as the apps add one.
async fn add(h: &Hearth, page: &str, local: &str, name: &str, picture: bool) -> Result<Option<String>, CoreError> {
    let kept = h.notes_keep_file(page.into(), local.into(), name.into(), picture)?;
    h.notes_add_file(kept).await
}

/// How many picture lines an open page shows.
fn pictures(e: &NoteEditor) -> usize {
    e.lines().iter().filter(|l| l.kind == NoteLineKind::Image).count()
}

/// A photo, a file and a drawing added to a new note with nothing written
/// in it: the note is made on Hearth for the first (once, however many
/// come together) and they are stored beside it.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_empty_note_takes_files_and_a_drawing() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let picked = tempfile::tempdir().unwrap();
    let (h, _) = device(&s.1, dir.path(), false).await;
    let photo = file_of(picked.path(), "Photo 1.jpg", b"\xFF\xD8 one");
    let scan = file_of(picked.path(), "Scan.pdf", b"%PDF-1.7");
    let before = h.notes_count(NoteScopeArg::Section { id: 4102 }).unwrap();
    let id = h.notes_new(Some(4102), false).await.unwrap();
    let (e, run) = open(&h, &id);
    let (a, b) = tokio::join!(add(&h, &id, &photo, "Photo 1.jpg", true), add(&h, &id, &scan, "Scan.pdf", false));
    let (a, b) = (a.unwrap().expect("stored now"), b.unwrap().expect("stored now"));
    assert!(!e.id().starts_with("local-"), "made on Hearth");
    assert!(std::path::Path::new(&photo).exists(), "the app's own file stays the app's");
    let line = |kind, src: String| NoteLine { kind, src, ..para("") };
    e.edit(0, 1, vec![line(NoteLineKind::Image, a), line(NoteLineKind::Attachment, b)]).unwrap();
    e.close();
    finish(run).await;
    h.notes_refresh().await.unwrap();
    assert_eq!(h.notes_count(NoteScopeArg::Section { id: 4102 }).unwrap(), before + 1, "made once");
    let (other, _) = device(&s.1, tempfile::tempdir().unwrap().path(), false).await;
    other.notes_refresh().await.unwrap();
    let (o, orun) = open(&other, &e.id());
    until("the picture on another device", || pictures(&o) == 1).await;
    let src = o.lines().into_iter().find(|l| l.kind == NoteLineKind::Image).unwrap().src;
    let got = other.notes_file(o.file_path(src)).await.unwrap();
    assert_eq!(std::fs::read(got).unwrap(), b"\xFF\xD8 one");
    o.close();
    finish(orun).await;
    // A drawing alone.
    let id = h.notes_new(Some(4102), false).await.unwrap();
    let (e, run) = open(&h, &id);
    let src = h.notes_new_ink(id, 390.0).await.unwrap();
    until("the page from Hearth", || !e.path().is_empty()).await;
    assert!(h.notes_read_ink(e.file_path(src)).await.unwrap().strokes.is_empty());
    e.close();
    finish(run).await;
}

/// A line put in while a new note is brought up to date with Hearth is in
/// what the editor shows once: the changes the core hands it from
/// elsewhere never hold the editor's own line again. Tried at many moments,
/// since the fault needs one between two answers of Hearth's.
#[tokio::test(flavor = "multi_thread")]
async fn a_line_put_in_while_a_note_is_brought_up_to_date_shows_once() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let picked = tempfile::tempdir().unwrap();
    let (h, _) = device(&s.1, dir.path(), false).await;
    let photo = file_of(picked.path(), "Photo 1.jpg", b"\xFF\xD8 one");
    for wait in 0..40u64 {
        let id = h.notes_new(Some(4102), false).await.unwrap();
        let (e, run) = open(&h, &id);
        // What the editor shows, kept as the apps keep it.
        let mut shown = e.lines();
        let take = |shown: &mut Vec<NoteLine>| {
            for r in e.take_remote() {
                shown.splice(r.at as usize..(r.at + r.remove) as usize, r.insert);
            }
        };
        let src = add(&h, &id, &photo, "Photo 1.jpg", true).await.unwrap().expect("stored now");
        tokio::time::sleep(Duration::from_micros(wait * 250)).await;
        take(&mut shown);
        let line = NoteLine { kind: NoteLineKind::Image, src, ..para("") };
        shown.splice(0..1, [line.clone(), para("")]);
        if let Some(fix) = e.edit(0, 1, vec![line, para("")]).unwrap() {
            shown.splice(fix.at as usize..(fix.at + fix.remove) as usize, fix.insert);
        }
        until("the page from Hearth", || !e.path().is_empty()).await;
        tokio::time::sleep(Duration::from_millis(150)).await;
        take(&mut shown);
        let count = |l: &[NoteLine]| l.iter().filter(|l| l.kind == NoteLineKind::Image).count();
        assert_eq!((count(&e.lines()), count(&shown)), (1, 1), "in the page and shown, after {wait} x 250 us");
        assert_eq!(e.lines().len(), shown.len(), "the editor is in step");
        e.close();
        finish(run).await;
    }
}

/// The same with Hearth out of reach: the photo waits, the empty note is
/// kept for it when left, and both arrive when Hearth is back, with the
/// note still open or left (and the app started anew).
#[tokio::test(flavor = "multi_thread")]
async fn a_photo_added_offline_to_a_new_note_arrives_later() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let picked = tempfile::tempdir().unwrap();
    let photo = file_of(picked.path(), "Photo 1.jpg", b"\xFF\xD8 one");
    let (h, _) = device(&s.1, dir.path(), false).await;
    let before = h.notes_count(NoteScopeArg::Section { id: 4102 }).unwrap();
    post(&s.1, "/standin/network", r#"{"up":false}"#).await;
    // Left before Hearth is back.
    let left = h.notes_new(Some(4102), false).await.unwrap();
    let (e, run) = open(&h, &left);
    let r = add(&h, &left, &photo, "Photo 1.jpg", true).await.unwrap();
    assert!(r.is_none(), "waits");
    assert!(!e.close(), "kept for its photo");
    finish(run).await;
    // Still open when Hearth is back.
    let shown = h.notes_new(Some(4102), false).await.unwrap();
    let (e, run) = open(&h, &shown);
    let r = add(&h, &shown, &photo, "Photo 1.jpg", true).await.unwrap();
    assert!(r.is_none(), "waits");
    post(&s.1, "/standin/network", r#"{"up":true}"#).await;
    until("the photo in the open note", || pictures(&e) == 1).await;
    e.close();
    finish(run).await;
    h.notes_refresh().await.unwrap();
    let rows = h.notes_list(NoteScopeArg::Section { id: 4102 }, 50, 0, now(), 0).unwrap();
    assert_eq!(rows.len() as u32, before + 2);
    assert!(rows.iter().all(|r| !r.id.starts_with("local-")));
    let other = rows.iter().filter(|r| r.title.starts_with("New note") && r.id != e.id()).collect::<Vec<_>>();
    assert_eq!(other.len(), 1, "{:?}", rows.iter().map(|r| &r.title).collect::<Vec<_>>());
    let (o, run) = open(&h, &other[0].id);
    until("the photo in the note left", || pictures(&o) == 1).await;
    o.close();
    finish(run).await;
}

/// The parts of files the stand-in was sent.
async fn parts_sent(origin: &str) -> u64 {
    let got = reqwest::get(format!("{origin}/standin/received")).await.unwrap().text().await.unwrap();
    got.trim_matches(|c: char| !c.is_ascii_digit()).parse().unwrap()
}

/// A page's one picture as Hearth holds it, read by another device.
async fn picture_on_hearth(origin: &str, page: &str) -> Vec<u8> {
    let dir = tempfile::tempdir().unwrap();
    let (other, _) = device(origin, dir.path(), false).await;
    other.notes_refresh().await.unwrap();
    let (o, run) = open(&other, page);
    until("the picture on another device", || pictures(&o) == 1).await;
    let src = o.lines().into_iter().find(|l| l.kind == NoteLineKind::Image).unwrap().src;
    let got = std::fs::read(other.notes_file(o.file_path(src)).await.unwrap()).unwrap();
    o.close();
    finish(run).await;
    got
}

/// A slow line that ends with a large photo half sent: the photo waits on
/// the device, goes on where it stopped when Hearth is back, with the note
/// open or after the app was started anew, and is in the note once.
#[tokio::test(flavor = "multi_thread")]
async fn a_photo_cut_off_half_way_goes_on_and_arrives_once() {
    let s = standin();
    let picked = tempfile::tempdir().unwrap();
    let bytes: Vec<u8> = (0..9_000_000u32).map(|i| (i ^ (i >> 11)) as u8).collect();
    let photo = file_of(picked.path(), "Photo 1.jpg", &bytes);
    let dir = tempfile::tempdir().unwrap();
    let secrets = Arc::new(Mem::default());
    // The note stays open.
    let (h, _) = device_with(&s.1, dir.path(), false, secrets.clone()).await;
    let id = h.notes_new(Some(4102), false).await.unwrap();
    let (e, run) = open(&h, &id);
    e.edit(0, 1, vec![para("Rash, day 2")]).unwrap();
    until("the page on Hearth", || !e.path().is_empty()).await;
    post(&s.1, "/standin/network", r#"{"up":true,"parts":4}"#).await;
    let before = parts_sent(&s.1).await;
    assert!(add(&h, &e.id(), &photo, "Photo 1.jpg", true).await.unwrap().is_none(), "waits");
    assert_eq!(pictures(&e), 0);
    post(&s.1, "/standin/network", r#"{"up":true}"#).await;
    until("the photo in the open note", || pictures(&e) == 1).await;
    // Nine parts, and the one that was under way when the line ended.
    assert_eq!(parts_sent(&s.1).await - before, 10, "the parts that had arrived are not sent again");
    tokio::time::sleep(Duration::from_secs(6)).await;
    assert_eq!(pictures(&e), 1, "once, also after the queue's next round");
    e.close();
    finish(run).await;
    assert!(picture_on_hearth(&s.1, &e.id()).await == bytes, "whole");

    // The app is ended with the photo half sent, a second one not begun.
    let small = file_of(picked.path(), "Photo 2.jpg", b"\xFF\xD8 two");
    let id = h.notes_new(Some(4102), false).await.unwrap();
    let (e, run) = open(&h, &id);
    e.edit(0, 1, vec![para("Rash, day 3")]).unwrap();
    until("the page on Hearth", || !e.path().is_empty()).await;
    let page = e.id();
    post(&s.1, "/standin/network", r#"{"up":true,"parts":4}"#).await;
    let one = h.notes_keep_file(page.clone(), photo.clone(), "Photo 1.jpg".into(), true).unwrap();
    h.notes_keep_file(page.clone(), small, "Photo 2.jpg".into(), true).unwrap();
    std::fs::remove_file(&photo).unwrap();
    assert!(h.notes_add_file(one).await.unwrap().is_none(), "waits");
    run.abort();
    drop((e, h));
    post(&s.1, "/standin/network", r#"{"up":true}"#).await;
    let before = parts_sent(&s.1).await;
    let (h, _) = device_with(&s.1, dir.path(), false, secrets).await;
    h.notes_send_pending().await.unwrap();
    h.notes_send_pending().await.unwrap();
    assert_eq!(parts_sent(&s.1).await - before, 5, "goes on where it stopped");
    let (e, run) = open(&h, &page);
    until("both photos in the note", || pictures(&e) == 2).await;
    e.close();
    finish(run).await;
}

/// Quick capture offline, before the inbox exists: the page is listed at
/// once under Quick Notes; when Hearth is back the inbox is made, the
/// page goes up, the picture is stored beside it, and the link's page
/// gives its title and picture.
#[tokio::test(flavor = "multi_thread")]
async fn captures_land_at_once_and_complete_online() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let picked = tempfile::tempdir().unwrap();
    let (h, _) = device(&s.1, dir.path(), false).await;
    post(&s.1, "/standin/network", r#"{"up":false}"#).await;
    let link = format!("{}/standin/link", s.1);
    let input = |text: String, pictures: Vec<String>, voice: String, transcript: &str| NoteCaptureInput {
        text,
        links: vec![],
        pictures,
        voice,
        transcript: transcript.into(),
        now_ms: now(),
        utc_offset_min: 0,
    };
    let photo = file_of(picked.path(), "IMG_0001.jpg", b"\xFF\xD8 a photo");
    let id = h.notes_capture(input(format!("{link}\n"), vec![photo.clone()], String::new(), "")).unwrap();
    assert!(id.starts_with("local-"));
    assert!(!std::path::Path::new(&photo).exists(), "the picture is the core's now");
    let row = h.notes_row(id.clone(), now(), 0).unwrap().unwrap();
    assert_eq!((row.title.as_str(), row.section.as_str()), ("127.0.0.1", "Quick Notes"));
    // A recording with its transcription.
    let audio = file_of(picked.path(), "Voice note.m4a", b"audio");
    let voice = h.notes_capture(input(String::new(), vec![], audio, "Call the garage about the tyres")).unwrap();
    let vrow = h.notes_row(voice.clone(), now(), 0).unwrap().unwrap();
    assert!(vrow.title.starts_with("Voice note "), "{}", vrow.title);
    assert_eq!(vrow.snippet, "Call the garage about the tyres");
    // Typed words stay the title; the link's page gives only its picture.
    let titled = h.notes_capture(input(format!("Read later\n{link}"), vec![], String::new(), "")).unwrap();
    // Offline the send waits.
    assert!(matches!(h.notes_send_pending().await, Err(CoreError::Offline)));

    post(&s.1, "/standin/network", r#"{"up":true}"#).await;
    h.notes_send_pending().await.unwrap();
    h.notes_refresh().await.unwrap();
    let books = h.notes_books().unwrap();
    let inbox = books[0].sections.iter().find(|s| s.name == "Quick Notes").expect("the inbox made").id;
    let rows = h.notes_list(NoteScopeArg::Section { id: inbox }, 10, 0, now(), 0).unwrap();
    let walk = rows.iter().find(|r| r.title == "Autumn walk in the hills").expect("the link's title");
    assert!(rows.iter().any(|r| r.id != walk.id && r.title.starts_with("Voice note ")));
    assert!(rows.iter().any(|r| r.title == "Read later"), "typed title kept: {titled}");
    assert!(rows.iter().all(|r| !r.id.starts_with("local-")));

    let (e, run) = open(&h, &walk.id);
    until("the page from Hearth", || e.lines().iter().filter(|l| l.kind == NoteLineKind::Image).count() == 2).await;
    let lines = e.lines();
    assert_eq!(lines[0].runs[0].link, link);
    let photo_src = &lines.iter().find(|l| l.kind == NoteLineKind::Image).unwrap().src;
    // The device keeps the stored picture: shown without fetching it.
    let kept = h.notes_file(e.file_path(photo_src.clone())).await.unwrap();
    assert_eq!(std::fs::read(kept).unwrap(), b"\xFF\xD8 a photo");
    e.close();
    finish(run).await;

    let vid = rows.iter().find(|r| r.title.starts_with("Voice note ")).unwrap().id.clone();
    let (e, run) = open(&h, &vid);
    until("the recording's line", || e.lines().iter().any(|l| l.kind == NoteLineKind::Attachment)).await;
    let att = e.lines().into_iter().find(|l| l.kind == NoteLineKind::Attachment).unwrap();
    assert_eq!(att.name, "Voice note.m4a");
    assert_eq!(plain(&e.lines())[0], "Call the garage about the tyres");
    e.close();
    finish(run).await;
    // Nothing is left waiting.
    h.notes_send_pending().await.unwrap();
}

/// Every picture of a capture reaches Hearth: one, two and five shared
/// at once (Maintainer, 2026-12-10: of two photos shared into a note with
/// its words, one arrived), two of them under the same name (edited
/// photos all leave Photos as FullSizeRender.jpeg). Read back on a
/// second device, from Hearth itself.
#[tokio::test(flavor = "multi_thread")]
async fn every_picture_of_a_capture_arrives() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let (h, _) = device(&s.1, dir.path(), false).await;
    let (h2, _) = device(&s.1, other.path(), true).await;
    for count in [1usize, 2, 5] {
        let pictures: Vec<String> = (0..count)
            .map(|i| {
                let folder = tempfile::tempdir().unwrap().keep();
                let name = if i < 2 { "FullSizeRender.jpeg".to_string() } else { format!("IMG_{i:04}.HEIC") };
                file_of(&folder, &name, format!("\u{FF}picture {i}").as_bytes())
            })
            .collect();
        let title = format!("Echo {count}");
        h.notes_capture(NoteCaptureInput {
            text: title.clone(),
            links: vec![],
            pictures,
            voice: String::new(),
            transcript: String::new(),
            now_ms: now(),
            utc_offset_min: 0,
        })
        .unwrap();
        h.notes_send_pending().await.unwrap();
        h2.notes_refresh().await.unwrap();
        let rows = h2.notes_list(NoteScopeArg::All, 500, 0, now(), 0).unwrap();
        let row = rows.iter().find(|r| r.title == title).unwrap_or_else(|| panic!("{title} on Hearth"));
        let (e, run) = open(&h2, &row.id);
        until(&format!("{count} pictures"), || {
            e.lines().iter().filter(|l| l.kind == NoteLineKind::Image).count() == count
        })
        .await;
        let srcs: std::collections::HashSet<String> =
            e.lines().iter().filter(|l| l.kind == NoteLineKind::Image).map(|l| l.src.clone()).collect();
        assert_eq!(srcs.len(), count, "each picture stored on its own");
        e.close();
        finish(run).await;
    }
}

/// A capture moved out of the inbox with one gesture goes with its
/// pictures still to come; deleting one drops what waited.
#[tokio::test(flavor = "multi_thread")]
async fn a_capture_is_filed_into_a_notebook() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let picked = tempfile::tempdir().unwrap();
    let (h, _) = device(&s.1, dir.path(), false).await;
    let input = |text: &str, pictures: Vec<String>| NoteCaptureInput {
        text: text.into(),
        links: vec![],
        pictures,
        voice: String::new(),
        transcript: String::new(),
        now_ms: now(),
        utc_offset_min: 0,
    };
    let photo = file_of(picked.path(), "Receipt.jpg", b"\xFF\xD8 receipt");
    let id = h.notes_capture(input("Hardware shop\nScrews and hinges", vec![photo])).unwrap();
    h.notes_move(id.clone(), 4102).await.unwrap();
    h.notes_send_pending().await.unwrap();
    h.notes_refresh().await.unwrap();
    let rows = h.notes_list(NoteScopeArg::Section { id: 4102 }, 50, 0, now(), 0).unwrap();
    let filed = rows.iter().find(|r| r.title == "Hardware shop").expect("filed into the section");
    assert_eq!(filed.snippet, "Screws and hinges");
    let (e, run) = open(&h, &filed.id);
    until("its picture", || e.lines().iter().any(|l| l.kind == NoteLineKind::Image)).await;
    e.close();
    finish(run).await;

    let gone = h.notes_capture(input("Never mind", vec![file_of(picked.path(), "x.jpg", b"x")])).unwrap();
    h.notes_delete(gone).await.unwrap();
    h.notes_send_pending().await.unwrap();
    assert!(h.notes_list(NoteScopeArg::All, 500, 0, now(), 0).unwrap().iter().all(|r| r.title != "Never mind"));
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
    let garden = h.notes_create_notebook("  Garden ".into(), false).await.unwrap();
    assert!(garden > 0);
    assert_eq!(tree(&h).last().unwrap(), "Garden: General");
    // Refused names: Hearth's words, nothing changed.
    let taken = h.notes_create_notebook("Garden".into(), false).await.unwrap_err();
    assert!(matches!(taken, CoreError::Refused { status: 409, .. }), "{taken:?}");
    assert!(matches!(h.notes_create_notebook("..".into(), false).await, Err(CoreError::Refused { status: 400, .. })));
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
    other.notes_create_notebook("Recipes".into(), false).await.unwrap();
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
    let trips = h.notes_create_notebook("Trips".into(), false).await.unwrap();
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
    let ideas = h.notes_create_notebook("Ideas".into(), false).await.unwrap();
    let ideas_first = book(&h, "Ideas").1[0];
    let stray = h.notes_new(Some(ideas_first), false).await.unwrap();
    let (e, run) = open(&h, &stray);
    e.set_title("Stray thought".into());
    e.close();
    finish(run).await;

    post(&s.1, "/standin/network", r#"{"up":true}"#).await;
    let (other, _) = device(&s.1, tempfile::tempdir().unwrap().path(), false).await;
    other.notes_create_notebook("Ideas".into(), false).await.unwrap();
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

/// A drawing made with Hearth out of reach: the save keeps it on the
/// device (it once failed, and the editors dropped the strokes), the
/// drawing reads back as drawn, and the next refresh sends it, merged
/// with what another device drew meanwhile.
#[tokio::test(flavor = "multi_thread")]
async fn a_drawing_made_offline_is_kept_and_sent() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let (h, _) = device(&s.1, dir.path(), false).await;
    let (e, run) = open(&h, "p-gift");
    until("sync", || !e.path().is_empty()).await;
    let src = h.notes_new_ink("p-gift".into(), 390.0).await.unwrap();
    let path = e.file_path(src);
    let empty = h.notes_read_ink(path.clone()).await.unwrap();
    let stroke = |id: &str| InkStroke {
        id: id.into(),
        color: "#1d1d1f".into(),
        width: 4.0,
        highlighter: false,
        points: vec![InkPoint { x: 1.0, y: 1.0, pressure: 0.4 }, InkPoint { x: 30.0, y: 20.0, pressure: 0.6 }],
    };
    post(&s.1, "/standin/network", r#"{"up":false}"#).await;
    let mut mine = empty.clone();
    mine.strokes.push(stroke("aaaaaaaaaaaa"));
    let kept = h
        .notes_save_ink(path.clone(), mine, vec!["aaaaaaaaaaaa".into()], vec![])
        .await
        .expect("a save with Hearth out of reach keeps the drawing");
    assert_eq!(kept.strokes.len(), 1);
    // The editor opened again, still offline: as drawn.
    assert_eq!(h.notes_read_ink(path.clone()).await.unwrap().strokes.len(), 1);
    post(&s.1, "/standin/network", r#"{"up":true}"#).await;
    // Meanwhile another device draws in the same drawing.
    let (other, _) = device(&s.1, tempfile::tempdir().unwrap().path(), false).await;
    let mut theirs = empty.clone();
    theirs.strokes.push(stroke("bbbbbbbbbbbb"));
    other.notes_save_ink(path.clone(), theirs, vec!["bbbbbbbbbbbb".into()], vec![]).await.unwrap();
    // Hearth is back: the refresh sends what waited.
    h.notes_refresh().await.unwrap();
    let mut ids: Vec<String> = other.notes_read_ink(path).await.unwrap().strokes.into_iter().map(|s| s.id).collect();
    ids.sort();
    assert_eq!(ids, ["aaaaaaaaaaaa", "bbbbbbbbbbbb"]);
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

/// A diary for the stand-in's world (`/standin/notes/diary`). Answers its
/// section.
async fn add_diary(origin: &str, body: &str) -> i64 {
    let r = reqwest::Client::new()
        .post(format!("{origin}/standin/notes/diary"))
        .body(body.to_string())
        .send()
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&r.bytes().await.unwrap()).unwrap();
    v["section"].as_i64().unwrap()
}

/// Opens a day's page, types `text` as its first line, and closes it.
async fn write_day(h: &Arc<Hearth>, section: i64, day: &str, text: &str) -> String {
    let id = h.notes_open_day(section, day.into()).await.unwrap();
    let (e, run) = open(h, &id);
    e.edit(0, 1, vec![para(text)]).unwrap();
    e.close();
    finish(run).await;
    id
}

/// A page's lines on Hearth, read by a device of its own.
async fn on_hearth(origin: &str, id: &str, line: &str) -> Vec<String> {
    let (web, _) = device(origin, tempfile::tempdir().unwrap().path(), false).await;
    let (e, run) = open(&web, id);
    until(line, || plain(&e.lines()).iter().any(|l| l == line)).await;
    let lines = plain(&e.lines());
    e.close();
    finish(run).await;
    lines
}

/// The titles of a diary's month.
fn month(h: &Hearth, section: i64, month: &str) -> Vec<String> {
    h.notes_month_pages(section, month.into(), now(), 0).unwrap().into_iter().map(|r| r.title).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_diary_has_one_page_a_day() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let (h, _) = device(&s.1, dir.path(), false).await;
    // Known before the first diary is made: its today is the account's.
    assert_eq!(h.notes_time_zone().unwrap(), "Africa/Lagos");
    let id = h.notes_create_notebook("Diary".into(), true).await.unwrap();
    assert!(id > 0);
    let (_, sections) = book(&h, "Diary");
    let days = sections[0];
    assert!(tree(&h).contains(&"Diary: Days".to_string()));
    // Only days: no section is made in it.
    let e = h.notes_create_section(id, "Trips".into()).await.unwrap_err();
    assert!(matches!(&e, CoreError::Refused { status: 400, code, .. } if code == "into_diary"), "{e:?}");
    // A day, asked for twice and by another device: one page.
    let page = h.notes_open_day(days, "2026-12-24".into()).await.unwrap();
    assert_eq!(h.notes_open_day(days, "2026-12-24".into()).await.unwrap(), page);
    let (other, _) = device(&s.1, tempfile::tempdir().unwrap().path(), true).await;
    assert_eq!(other.notes_open_day(days, "2026-12-24".into()).await.unwrap(), page);
    let e = h.notes_open_day(days, "2026-02-30".into()).await;
    assert!(e.is_err(), "no such date");
    // Another month's day and a page that is no day.
    h.notes_open_day(days, "2026-11-02".into()).await.unwrap();
    let idea = h.notes_new(Some(days), false).await.unwrap();
    let (e, run) = open(&h, &idea);
    e.set_title("Ideas".into());
    e.close();
    finish(run).await;
    // A device that knows none of it lists it all, and keeps the zone.
    let (new, _) = device(&s.1, tempfile::tempdir().unwrap().path(), false).await;
    let months = new.notes_months(days).unwrap();
    let months: Vec<_> = months.iter().map(|m| (m.month.as_str(), m.days.clone())).collect();
    assert_eq!(months, [("2026-12", vec![24]), ("2026-11", vec![2])]);
    assert_eq!(month(&new, days, "2026-12"), ["2026-12-24"]);
    let row = new.notes_month_pages(days, "2026-12".into(), now(), 0).unwrap().remove(0);
    assert_eq!(row.day, Some(NoteDay { date: "2026-12-24".into(), words: Some(String::new()) }));
    let others = new.notes_other_pages(days, now(), 0).unwrap();
    assert_eq!(others.iter().map(|r| (r.title.as_str(), r.day.clone())).collect::<Vec<_>>(), [("Ideas", None)]);
    assert_eq!(new.notes_time_zone().unwrap(), "Africa/Lagos");
    // A day on the device opens with no network.
    post(&s.1, "/standin/network", r#"{"up":false}"#).await;
    assert_eq!(new.notes_open_day(days, "2026-11-02".into()).await.unwrap(), row_id(&new, days, "2026-11"));
}

/// The first page of a diary's month.
fn row_id(h: &Hearth, section: i64, month: &str) -> String {
    h.notes_month_pages(section, month.into(), now(), 0).unwrap().remove(0).id
}

/// Two devices write the same day with no network: one page on Hearth,
/// with the words of both.
#[tokio::test(flavor = "multi_thread")]
async fn a_day_written_offline_on_two_devices_is_one_page() {
    let s = standin();
    let days = add_diary(&s.1, r#"{"name": "Diary"}"#).await;
    let (dir_a, dir_b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, told) = device(&s.1, dir_a.path(), false).await;
    let (b, _) = device(&s.1, dir_b.path(), true).await;
    post(&s.1, "/standin/network", r#"{"up":false}"#).await;
    let local = write_day(&a, days, "2026-12-24", "Baked bread").await;
    assert!(local.starts_with("local-"));
    // Pressed again: the same page.
    assert_eq!(a.notes_open_day(days, "2026-12-24".into()).await.unwrap(), local);
    write_day(&b, days, "2026-12-24", "Walked to the lake").await;
    // A day only opened is made too, as the web makes it.
    let empty = b.notes_open_day(days, "2026-12-23".into()).await.unwrap();
    let (e, run) = open(&b, &empty);
    assert!(!e.close(), "a day's page is not dropped");
    finish(run).await;
    post(&s.1, "/standin/network", r#"{"up":true}"#).await;

    a.notes_refresh().await.unwrap();
    b.notes_refresh().await.unwrap();
    a.notes_refresh().await.unwrap();
    for h in [&a, &b] {
        assert_eq!(month(h, days, "2026-12"), ["2026-12-24", "2026-12-23"]);
        assert_eq!(h.notes_other_pages(days, now(), 0).unwrap().len(), 0);
    }
    let id = row_id(&a, days, "2026-12");
    assert_eq!(row_id(&b, days, "2026-12"), id);
    assert!(told.0.lock().unwrap().contains(&format!("renamed {local} {id}")));
    assert_eq!(on_hearth(&s.1, &id, "Walked to the lake").await, ["Baked bread", "Walked to the lake"]);
}

/// A day Hearth refuses stays on the device with its words and holds up
/// nothing else; it is sent when Hearth takes it.
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_day_keeps_its_words_and_holds_up_nothing() {
    let s = standin();
    let days = add_diary(&s.1, r#"{"name": "Diary"}"#).await;
    let dir = tempfile::tempdir().unwrap();
    let (h, _) = device(&s.1, dir.path(), false).await;
    post(&s.1, "/standin/network", r#"{"up":false}"#).await;
    let refused = write_day(&h, days, "2026-12-22", "Kept words").await;
    write_day(&h, days, "2026-12-23", "Sent words").await;
    post(&s.1, "/standin/network", r#"{"up":true}"#).await;
    post(&s.1, "/standin/notes/refuse-day", r#"{"day": "2026-12-22", "status": 400}"#).await;
    h.notes_refresh().await.expect("a refused day does not fail the refresh");
    let rows = h.notes_month_pages(days, "2026-12".into(), now(), 0).unwrap();
    assert_eq!(rows.iter().map(|r| r.title.as_str()).collect::<Vec<_>>(), ["2026-12-23", "2026-12-22"]);
    assert!(!rows[0].id.starts_with("local-"));
    assert_eq!(rows[1].id, refused);
    assert_eq!(plain(&h.clone().notes_open(refused).unwrap().lines()), ["Kept words"]);
    // Pressed while refused and new to the device: Hearth's word.
    post(&s.1, "/standin/notes/refuse-day", r#"{"day": "2026-12-21", "status": 400}"#).await;
    let e = h.notes_open_day(days, "2026-12-21".into()).await.unwrap_err();
    assert!(matches!(e, CoreError::Refused { status: 400, .. }), "{e:?}");
    post(&s.1, "/standin/notes/refuse-day", r#"{"day": "2026-12-22"}"#).await;
    h.notes_refresh().await.unwrap();
    let id = h.notes_open_day(days, "2026-12-22".into()).await.unwrap();
    assert!(!id.starts_with("local-"));
    assert_eq!(on_hearth(&s.1, &id, "Kept words").await, ["Kept words"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_diary_one_may_only_read_opens_its_days_and_makes_none() {
    let s = standin();
    let shared = r#"{"name": "Ship's log", "readOnly": true, "pages": [["2026-12-20", "Left port"]]}"#;
    let days = add_diary(&s.1, shared).await;
    let dir = tempfile::tempdir().unwrap();
    let (h, _) = device(&s.1, dir.path(), false).await;
    let id = h.notes_open_day(days, "2026-12-20".into()).await.unwrap();
    assert_eq!(id, row_id(&h, days, "2026-12"));
    let e = h.notes_open_day(days, "2026-12-21".into()).await.unwrap_err();
    assert!(matches!(e, CoreError::Refused { status: 403, .. }), "{e:?}");
    post(&s.1, "/standin/network", r#"{"up":false}"#).await;
    let e = h.notes_open_day(days, "2026-12-21".into()).await.unwrap_err();
    assert!(matches!(e, CoreError::Offline), "{e:?}");
    assert_eq!(month(&h, days, "2026-12"), ["2026-12-20"]);
}

/// A diary made on two devices with no network is one diary, with the
/// days of both; notes made outside it never fall into it.
#[tokio::test(flavor = "multi_thread")]
async fn a_diary_made_offline_on_two_devices_is_one() {
    let s = standin();
    let (dir_a, dir_b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, _) = device(&s.1, dir_a.path(), false).await;
    let (b, _) = device(&s.1, dir_b.path(), true).await;
    post(&s.1, "/standin/network", r#"{"up":false}"#).await;
    for (h, name, day) in [(&a, "Diary", "2026-12-24"), (&b, "Journal", "2026-12-23")] {
        assert!(h.notes_create_notebook(name.into(), true).await.unwrap() < 0);
        let days = book(h, name).1[0];
        write_day(h, days, day, name).await;
    }
    post(&s.1, "/standin/network", r#"{"up":true}"#).await;
    a.notes_refresh().await.unwrap();
    b.notes_refresh().await.unwrap();
    a.notes_refresh().await.unwrap();
    for h in [&a, &b] {
        assert_eq!(h.notes_books().unwrap().iter().filter(|b| b.diary).count(), 1);
        assert_eq!(month(h, book(h, "Diary").1[0], "2026-12"), ["2026-12-24", "2026-12-23"]);
    }
}

fn tags(h: &Hearth) -> Vec<(String, u32)> {
    h.notes_tags().unwrap().into_iter().map(|t| (t.tag, t.count)).collect()
}

/// The titles of a tag's pages as the device lists them.
fn tagged(h: &Hearth, tag: &str) -> Vec<String> {
    let rows = h.notes_list(NoteScopeArg::Tag { tag: tag.into() }, 200, 0, now(), 0).unwrap();
    rows.into_iter().map(|r| r.title).collect()
}

/// Every tag with its count and its pages, one put on and taken off, one
/// in the text taken out and brought back by Undo; the other device sees
/// it.
#[tokio::test(flavor = "multi_thread")]
async fn tags_are_listed_put_on_and_taken_off() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let (h, _) = device(&s.1, dir.path(), false).await;
    let pairs = |l: &[(&str, u32)]| l.iter().map(|(t, n)| (t.to_string(), *n)).collect::<Vec<_>>();
    assert_eq!(tags(&h), pairs(&[("food", 1), ("home", 2), ("travel/lisbon", 1)]));
    h.notes_load_tag("Home".into()).await.unwrap();
    assert_eq!(tagged(&h, "home"), ["Gift ideas", "Recipes"]);
    assert_eq!(h.notes_count(NoteScopeArg::Tag { tag: "home".into() }).unwrap(), 2);

    let (e, run) = open(&h, "p-books");
    until("sync", || plain(&e.lines()).len() == 3).await;
    assert!(e.tags().unwrap().is_empty());
    assert_eq!(e.tags_offered("#ho".into()).unwrap(), ["home"]);
    e.add_tag(" #Home ".into()).unwrap();
    e.add_tag("home".into()).unwrap();
    assert_eq!(e.tags().unwrap(), ["Home"]);
    assert_eq!(tagged(&h, "home").len(), 3);
    assert!(!e.tags_offered(String::new()).unwrap().contains(&"home".to_string()));
    e.send_tags().await.unwrap();
    let bad = e.add_tag("2026".into()).unwrap_err();
    assert!(matches!(bad, CoreError::Refused { status: 400, ref code, .. } if code == "bad_tag"), "{bad:?}");

    // The text's tag beside the list's; taken off, its word stays.
    e.edit(3, 0, vec![para("Lent to Ben #lent, #home too")]).unwrap();
    assert_eq!(e.tags().unwrap(), ["Home", "lent"]);
    let change = e.remove_tag("home".into()).unwrap().expect("the text changed");
    assert_eq!((change.at, change.remove), (3, 1));
    assert_eq!(plain(&e.lines())[3], "Lent to Ben #lent, home too");
    assert_eq!(e.tags().unwrap(), ["lent"]);
    assert_eq!(tagged(&h, "home").len(), 2);
    e.send_tags().await.unwrap();
    e.undo().unwrap().expect("a step of its own");
    assert_eq!(plain(&e.lines())[3], "Lent to Ben #lent, #home too");
    assert_eq!(e.tags().unwrap(), ["lent", "home"]);
    e.close();
    finish(run).await;

    let (other, _) = device(&s.1, tempfile::tempdir().unwrap().path(), false).await;
    assert_eq!(tags(&other), pairs(&[("food", 1), ("home", 3), ("lent", 1), ("travel/lisbon", 1)]));
}

/// Tags changed without a network wait on the device and go to Hearth
/// later, those of a note made meanwhile too; the last known list shows.
#[tokio::test(flavor = "multi_thread")]
async fn tags_changed_offline_are_sent_later() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let (h, _) = device(&s.1, dir.path(), false).await;
    let (e, run) = open(&h, "p-recipes");
    until("sync", || e.tags().unwrap().len() == 2).await;
    post(&s.1, "/standin/network", r#"{"up":false}"#).await;
    e.remove_tag("food".into()).unwrap();
    e.add_tag("dinner".into()).unwrap();
    e.send_tags().await.unwrap();
    assert_eq!(e.tags().unwrap(), ["home", "dinner"]);
    assert_eq!(tags(&h).iter().map(|t| t.0.as_str()).collect::<Vec<_>>(), ["dinner", "home", "travel/lisbon"]);
    let refused = h.notes_rename_tag("home".into(), "house".into()).await.unwrap_err();
    assert!(matches!(refused, CoreError::Offline), "{refused:?}");
    // The open note sends them itself once Hearth is back.
    post(&s.1, "/standin/network", r#"{"up":true}"#).await;
    let dir2 = tempfile::tempdir().unwrap();
    let (other, _) = device(&s.1, dir2.path(), false).await;
    let started = Instant::now();
    while other.notes_load_tag("dinner".into()).await.is_err() || tagged(&other, "dinner") != ["Recipes"] {
        assert!(started.elapsed() < Duration::from_secs(20), "the open note never sent its tags");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    post(&s.1, "/standin/network", r#"{"up":false}"#).await;
    e.close();
    finish(run).await;

    let id = h.notes_new(Some(4101), false).await.unwrap();
    let (made, run) = open(&h, &id);
    made.set_title("Made offline".into());
    made.add_tag("dinner".into()).unwrap();
    made.send_tags().await.unwrap();
    made.close();
    finish(run).await;

    post(&s.1, "/standin/network", r#"{"up":true}"#).await;
    h.notes_refresh().await.unwrap();
    other.notes_load_tag("dinner".into()).await.unwrap();
    other.notes_refresh().await.unwrap();
    assert_eq!(tagged(&other, "dinner"), ["Made offline", "Recipes"]);
    assert!(!tags(&other).iter().any(|t| t.0 == "food"));
}

/// A tag renamed is renamed on every page, in the text of an open one too;
/// a name in use joins the two; Hearth's refusals in its words.
#[tokio::test(flavor = "multi_thread")]
async fn a_tag_is_renamed_everywhere() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let (h, _) = device(&s.1, dir.path(), false).await;
    let (e, run) = open(&h, "p-gift");
    until("sync", || e.tags().unwrap() == ["home"]).await;
    e.edit(1, 0, vec![para("Wrapping paper #home/shop")]).unwrap();
    until("the save", || {
        let kept = kept_page(dir.path(), "p-gift");
        !kept.dirty && kept.base_doc.contains("shop")
    })
    .await;
    assert!(h.notes_tag_joined("home".into(), "Home".into()).unwrap().is_none());
    assert_eq!(h.notes_tag_joined("home".into(), " food".into()).unwrap().unwrap().count, 1);
    let r = h.notes_rename_tag("home".into(), "food".into()).await.unwrap();
    assert_eq!((r.tag.as_str(), r.changed, r.skipped), ("food", 2, 0));
    assert_eq!(tagged(&h, "food"), ["Gift ideas", "Recipes"]);
    assert!(tagged(&h, "home").is_empty());
    until("the open page", || e.tags().unwrap() == ["food", "food/shop"]).await;
    until("its text", || plain(&e.lines())[1] == "Wrapping paper #food/shop").await;
    e.close();
    finish(run).await;

    let gone = h.notes_rename_tag("nowhere".into(), "x".into()).await.unwrap_err();
    assert!(matches!(gone, CoreError::Refused { status: 404, .. }), "{gone:?}");
}

/// More pages than one answer of Hearth's holds are all listed.
#[tokio::test(flavor = "multi_thread")]
async fn a_tag_with_many_pages_is_read_whole() {
    let s = standin();
    let c = reqwest::Client::new();
    let pages: Vec<[String; 2]> = (0..120).map(|i| [format!("Log {i}"), "Kept #log".into()]).collect();
    let body = serde_json::json!({"name": "Logs", "pages": pages}).to_string();
    let made = c.post(format!("{}/standin/notes/diary", s.1)).body(body).send().await.unwrap();
    assert!(made.status().is_success());
    let (h, _) = device(&s.1, tempfile::tempdir().unwrap().path(), false).await;
    h.notes_load_tag("log".into()).await.unwrap();
    assert_eq!(h.notes_count(NoteScopeArg::Tag { tag: "log".into() }).unwrap(), 120);
}

/// A note's title changed with no network, the note closed (and the app
/// started again): Hearth has the title once it is back. The title was
/// kept in memory only, and Hearth's old one came back over it.
#[tokio::test(flavor = "multi_thread")]
async fn a_title_changed_offline_reaches_hearth() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let (h, _) = device(&s.1, dir.path(), false).await;
    let (e, run) = open(&h, "p-books");
    until("sync", || plain(&e.lines()).len() == 3).await;
    post(&s.1, "/standin/network", r#"{"up":false}"#).await;
    e.set_title("Books for the summer".into());
    e.close();
    finish(run).await;
    drop(e);
    post(&s.1, "/standin/network", r#"{"up":true}"#).await;
    h.notes_refresh().await.unwrap();
    assert_eq!(h.notes_row("p-books".into(), now(), 0).unwrap().unwrap().title, "Books for the summer");
    let (other, _) = device(&s.1, tempfile::tempdir().unwrap().path(), false).await;
    other.notes_refresh().await.unwrap();
    assert_eq!(other.notes_row("p-books".into(), now(), 0).unwrap().unwrap().title, "Books for the summer");
}

/// Hearth makes a page and its answer never arrives: sent again it is
/// there once, with what was written, named and moved on the device since,
/// and with what somebody wrote in it on the web meanwhile.
#[tokio::test(flavor = "multi_thread")]
async fn a_page_whose_answer_was_lost_is_made_once_and_loses_nothing() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let (h, _) = device(&s.1, dir.path(), false).await;
    post(&s.1, "/standin/network", r#"{"up":false}"#).await;
    let id = h.notes_new(Some(4102), false).await.unwrap();
    let (e, run) = open(&h, &id);
    e.set_title("Packing".into());
    e.edit(0, 1, vec![para("Passport")]).unwrap();
    e.close();
    finish(run).await;
    post(&s.1, "/standin/network", r#"{"up":true}"#).await;
    post(&s.1, "/standin/lose", r#"{"call":"POST /api/v1/notes/sections/4102/pages"}"#).await;
    let _ = h.notes_refresh().await;
    assert!(h.notes_row(id.clone(), now(), 0).unwrap().is_some(), "still the device's own page");

    // The web has it, and writes in it.
    let (web, _) = device(&s.1, tempfile::tempdir().unwrap().path(), false).await;
    let made = |h: &Hearth| -> Vec<NoteRow> {
        let all = h.notes_list(NoteScopeArg::All, 100, 0, now(), 0).unwrap();
        all.into_iter().filter(|r| r.title.starts_with("Packing")).collect()
    };
    let (ew, run) = open(&web, &made(&web)[0].id);
    until("the page on the web", || plain(&ew.lines()) == ["Passport"]).await;
    ew.edit(1, 0, vec![para("Tickets")]).unwrap();
    ew.close();
    finish(run).await;

    // The device goes on with its own page, offline.
    post(&s.1, "/standin/network", r#"{"up":false}"#).await;
    let (e, run) = open(&h, &id);
    e.set_title("Packing for Kyoto".into());
    e.edit(0, 0, vec![para("Socks")]).unwrap();
    e.close();
    finish(run).await;
    h.notes_move(id.clone(), 4101).await.unwrap();
    post(&s.1, "/standin/network", r#"{"up":true}"#).await;
    for _ in 0..2 {
        h.notes_refresh().await.unwrap();
    }

    web.notes_refresh().await.unwrap();
    let rows = made(&web);
    assert_eq!(rows.iter().map(|r| r.title.as_str()).collect::<Vec<_>>(), ["Packing for Kyoto"], "one page");
    let here = web.notes_list(NoteScopeArg::Section { id: 4101 }, 100, 0, now(), 0).unwrap();
    assert!(here.iter().any(|r| r.id == rows[0].id), "in the section it was moved to");
    let (ew, run) = open(&web, &rows[0].id);
    until("every line", || {
        let mut lines = plain(&ew.lines());
        lines.sort();
        lines == ["Passport", "Socks", "Tickets"]
    })
    .await;
    ew.close();
    finish(run).await;
}
