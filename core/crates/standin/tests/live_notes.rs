//! Not part of the suite (ignored): photos added to notes against a real
//! Hearth, through the core as the apps use it. Two temporary accounts
//! (HN_LIVE_USER, HN_LIVE_OTHER, one HN_LIVE_PASSWORD): a photo in one part
//! and one in several into a notebook that never had a file, into a
//! notebook shared to edit, and into one whose share is only to read by
//! then (refused, said, the photo kept on the device).
//!
//!   HN_LIVE_ORIGIN=... testrun native CHECKOUT live live_notes

use hearth_core::*;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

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

fn var(k: &str) -> String {
    std::env::var(k).unwrap_or_else(|_| panic!("{k} is not set"))
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64
}

/// A device of `user`, signed in.
async fn device(user: &str, dir: &Path) -> Arc<Hearth> {
    let config = CoreConfig {
        origin: var("HN_LIVE_ORIGIN"),
        data_dir: dir.display().to_string(),
        platform: "android".into(),
        build: 39,
        version: "1.6.12".into(),
        device_name: "Notes check".into(),
    };
    let h = Hearth::new(config, Arc::new(Mem::default()), Arc::new(Quiet)).unwrap();
    let SignInStep::SignedIn { .. } = h.sign_in(user.into(), var("HN_LIVE_PASSWORD")).await.unwrap() else {
        panic!("not signed in")
    };
    h.live_front(true);
    h.notes_refresh().await.unwrap();
    h
}

/// Waits (up to 30 s) until `f` holds.
async fn until(what: &str, f: impl Fn() -> bool) {
    let start = Instant::now();
    while !f() {
        assert!(start.elapsed() < Duration::from_secs(30), "waited too long for {what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    println!("{what}: {} ms", start.elapsed().as_millis());
}

type Run = tokio::task::JoinHandle<Result<(), CoreError>>;

fn open(h: &Arc<Hearth>, id: &str) -> (Arc<NoteEditor>, Run) {
    let e = h.clone().notes_open(id.into()).unwrap();
    let r = e.clone();
    (e, tokio::spawn(async move { r.run().await }))
}

fn pictures(e: &NoteEditor) -> Vec<NoteLine> {
    e.lines().into_iter().filter(|l| l.kind == NoteLineKind::Image).collect()
}

/// A notebook with one section and one page in it. Answers the page.
async fn page_in(h: &Arc<Hearth>, book: &str) -> String {
    let nb = h.notes_create_notebook(book.into(), false).await.unwrap();
    let section = h.notes_create_section(nb, "Pages".into()).await.unwrap();
    let id = h.notes_new(Some(section), false).await.unwrap();
    let (e, run) = open(h, &id);
    let mut first = e.lines();
    first[0].runs = vec![NoteRun {
        text: format!("{book} page"),
        bold: false,
        italic: false,
        underline: false,
        strike: false,
        code: false,
        highlight: false,
        link: String::new(),
        chip: String::new(),
        extra: String::new(),
    }];
    e.edit(0, 1, vec![first.remove(0)]).unwrap();
    until("the page on Hearth", || !e.path().is_empty()).await;
    e.close();
    run.await.unwrap().unwrap();
    e.id()
}

async fn add(h: &Hearth, page: &str, local: &Path) -> Result<Option<String>, CoreError> {
    let name = local.file_name().unwrap().to_string_lossy().into_owned();
    let kept = h.notes_keep_file(page.into(), local.display().to_string(), name, true)?;
    h.notes_add_file(kept).await
}

/// Adds both photos to an open page and reads them back on a new device of
/// `reader`.
async fn both_arrive(h: &Arc<Hearth>, page: &str, photos: &[std::path::PathBuf], reader: &str) {
    let (e, run) = open(h, page);
    until("the page from Hearth", || !e.path().is_empty()).await;
    for p in photos {
        let src = add(h, page, p).await.unwrap().expect("stored now");
        let line = NoteLine { kind: NoteLineKind::Image, src, runs: vec![], ..e.lines().remove(0) };
        e.edit(e.lines().len() as u32, 0, vec![line]).unwrap();
    }
    e.close();
    run.await.unwrap().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let other = device(reader, dir.path()).await;
    let (o, run) = open(&other, page);
    until("both pictures on another device", || pictures(&o).len() == photos.len()).await;
    for (line, p) in pictures(&o).into_iter().zip(photos) {
        let got = other.notes_file(o.file_path(line.src)).await.unwrap();
        assert!(std::fs::read(got).unwrap() == std::fs::read(p).unwrap(), "{} whole", p.display());
    }
    o.close();
    run.await.unwrap().unwrap();
}

/// How many files the device keeps waiting for a page.
fn waiting(dir: &Path) -> usize {
    let Ok(all) = std::fs::read_dir(dir) else { return 0 };
    all.flatten()
        .map(|f| match f.file_type() {
            Ok(t) if t.is_dir() && f.file_name() == "notes-capture" => {
                std::fs::read_dir(f.path()).map(|d| d.count()).unwrap_or(0)
            }
            Ok(t) if t.is_dir() => waiting(&f.path()),
            _ => 0,
        })
        .sum()
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "against a real Hearth: HN_LIVE_ORIGIN, HN_LIVE_USER, HN_LIVE_OTHER, HN_LIVE_PASSWORD"]
async fn photos_reach_notes_of_every_kind() {
    let (me, them) = (var("HN_LIVE_USER"), var("HN_LIVE_OTHER"));
    let dirs: Vec<_> = (0..3).map(|_| tempfile::tempdir().unwrap()).collect();
    let photos = [dirs[2].path().join("Small.jpg"), dirs[2].path().join("Large 1.jpg")];
    std::fs::write(&photos[0], b"\xFF\xD8 small").unwrap();
    std::fs::write(&photos[1], (0..2_500_000u32).map(|i| (i ^ (i >> 11)) as u8).collect::<Vec<u8>>()).unwrap();
    let mine = device(&me, dirs[0].path()).await;

    // One's own, a notebook that never had a file.
    let own = page_in(&mine, "Own check").await;
    both_arrive(&mine, &own, &photos, &me).await;
    println!("own notebook: ok");

    // Shared to edit, and never had a file either.
    let shared = page_in(&mine, "Edit check").await;
    let later = page_in(&mine, "Read check").await;
    mine.refresh_folder("/Notebooks".into()).await.unwrap();
    let to = mine.share_recipients(them.clone()).await.unwrap().remove(0);
    mine.share_with("/Notebooks/Edit check".into(), to.clone(), ShareRole::Edit).await.unwrap();
    let share = mine.share_with("/Notebooks/Read check".into(), to, ShareRole::Edit).await.unwrap();
    let theirs = device(&them, dirs[1].path()).await;
    both_arrive(&theirs, &shared, &photos, &me).await;
    println!("shared to edit: ok");

    // Only to read by the time the photo goes.
    let (e, run) = open(&theirs, &later);
    until("the page from Hearth", || !e.path().is_empty()).await;
    mine.set_share_role("/Notebooks/Read check".into(), share, ShareRole::View).await.unwrap();
    let before = waiting(dirs[1].path());
    let refused = add(&theirs, &later, &photos[1]).await;
    println!("shared to read: {refused:?}");
    assert!(refused.is_err(), "refused, and said");
    assert_eq!(waiting(dirs[1].path()), before + 1, "the photo stays on the device");
    e.close();
    let _ = run.await;
    let rows = theirs.notes_search("Read check".into(), now(), 0).unwrap();
    assert!(!rows.is_empty(), "the page is still there");
}
