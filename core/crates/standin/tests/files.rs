//! The core as an app uses it, end to end against the stand-in binary:
//! sign in, list (and a 304), change, upload (one PUT and chunked),
//! conflicts, open, keep offline and catch up, lists, sharing, thumbnails,
//! the system browsers' changes feed; and the transfer budgets.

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

#[derive(Default)]
struct Seen(Mutex<Vec<String>>);
impl CoreObserver for Seen {
    fn folder_changed(&self, p: String) {
        self.0.lock().unwrap().push(p);
    }
    fn signed_out(&self) {}
    fn wiped(&self) {}
    fn transfers_changed(&self) {}
    fn transfer_progress(&self, _: i64, _: i64, _: i64, _: i64) {}
    fn transfer_notice(&self, _: String) {}
}

async fn signed_in(origin: &str, dir: &std::path::Path) -> (Arc<Hearth>, Arc<Seen>) {
    let seen = Arc::new(Seen::default());
    let config = CoreConfig {
        origin: origin.into(),
        data_dir: dir.display().to_string(),
        platform: "android".into(),
        build: 1,
        version: "0.1.0".into(),
        device_name: "Test phone".into(),
    };
    let h = Hearth::new(config, Arc::new(Mem::default()), seen.clone()).unwrap();
    let SignInStep::SignedIn { .. } = h.sign_in("demo".into(), "demo".into()).await.unwrap() else { panic!() };
    (h, seen)
}

fn names(h: &Hearth, dir: &str) -> Vec<String> {
    h.folder_page(dir.into(), FileSort::BY_NAME, 0, 100).unwrap().into_iter().map(|e| e.name).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn files_end_to_end() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let (h, seen) = signed_in(&s.1, dir.path()).await;

    // Listing, then a 304.
    assert!(h.refresh_folder("/".into()).await.unwrap());
    assert!(!h.refresh_folder("/".into()).await.unwrap(), "unchanged: 304");
    assert_eq!(names(&h, "/")[..4], ["Big", "Documents", "Notes", "Photos"]);
    let anchor = h.change_seq().unwrap();

    // Changes.
    let made = h.make_folder("/".into(), "Inbox".into()).await.unwrap();
    assert!(made.id > 0);
    h.rename("/Welcome.txt".into(), "Hello.txt".into()).await.unwrap();
    h.move_into("/Hello.txt".into(), "/Inbox".into()).await.unwrap();
    h.set_favourite("/Inbox/Hello.txt".into(), true).await.unwrap();
    // The cache already shows what Hearth now lists.
    assert!(!h.refresh_folder("/".into()).await.unwrap());
    assert!(names(&h, "/").contains(&"Inbox".to_string()) && !names(&h, "/").contains(&"Hello.txt".to_string()));
    h.refresh_folder("/Inbox".into()).await.unwrap();
    assert!(h.file_entry("/Inbox/Hello.txt".into()).unwrap().unwrap().favourite);
    let c = h.changes_since(anchor, 1000).unwrap();
    assert!(c.updated.iter().any(|e| e.path == "/Inbox/Hello.txt"));
    assert!(c.gone.is_empty(), "a move is an update of the same id, never gone");
    h.delete("/Inbox/Hello.txt".into()).await.unwrap();
    assert!(h.changes_since(c.seq, 1000).unwrap().gone.len() == 1);
    assert!(seen.0.lock().unwrap().contains(&"/Inbox".to_string()));

    // Uploads: a small file, a chunked one, a taken name.
    let staging = std::path::PathBuf::from(h.staging_dir().unwrap());
    let small = staging.join("note.txt");
    std::fs::write(&small, b"hello").unwrap();
    h.upload(small.display().to_string(), true, "/Inbox".into(), "note.txt".into(), false).unwrap();
    let big = staging.join("big.bin");
    let data: Vec<u8> = (0..(25 << 20)).map(|i: u32| (i % 253) as u8).collect();
    std::fs::write(&big, &data).unwrap();
    h.upload(big.display().to_string(), false, "/Inbox".into(), "big.bin".into(), false).unwrap();
    let r = h.run_transfers(60_000, None).await.unwrap();
    assert_eq!((r.finished, r.offline, r.more), (2, false, false));
    assert!(!small.exists(), "handed over, then removed");
    h.refresh_folder("/Inbox".into()).await.unwrap();
    assert_eq!(h.file_entry("/Inbox/big.bin".into()).unwrap().unwrap().size, data.len() as i64);
    let again = staging.join("note2.txt");
    std::fs::write(&again, b"again").unwrap();
    let id = h.upload(again.display().to_string(), true, "/Inbox".into(), "note.txt".into(), false).unwrap();
    h.run_transfers(10_000, None).await.unwrap();
    let t = h.transfers().unwrap().into_iter().find(|t| t.id == id).unwrap();
    assert_eq!((t.state, t.error.as_str()), (TransferState::Conflict, "exists"));
    h.resolve_conflict(id, Resolution::KeepBoth).unwrap();
    h.run_transfers(10_000, None).await.unwrap();
    h.refresh_folder("/Inbox".into()).await.unwrap();
    assert!(names(&h, "/Inbox").iter().any(|n| n == "note (2).txt"), "kept beside it as the web names a copy");

    // Open (a copy, then the same copy without a fetch), and an edit of
    // an old version is a conflict.
    let o = h.open_file("/Inbox/note.txt".into()).await.unwrap();
    assert_eq!(std::fs::read(&o.local).unwrap(), b"hello");
    assert!(o.local.ends_with("/note.txt"));
    assert_eq!(h.file_entry("/Inbox/note.txt".into()).unwrap().unwrap().on_device, OnDevice::Opened);
    let edited = staging.join("edit");
    std::fs::write(&edited, b"edited").unwrap();
    // Someone else changes it on Hearth first.
    let other = staging.join("other");
    std::fs::write(&other, b"theirs").unwrap();
    h.upload(other.display().to_string(), true, "/Inbox".into(), "note.txt".into(), true).unwrap();
    h.run_transfers(10_000, None).await.unwrap();
    let id = h.save_edit("/Inbox/note.txt".into(), edited.display().to_string()).unwrap();
    h.run_transfers(10_000, None).await.unwrap();
    let t = h.transfers().unwrap().into_iter().find(|t| t.id == id).unwrap();
    assert_eq!((t.state, t.error.as_str()), (TransferState::Conflict, "changed"));

    // Keep a folder offline; catch up fetches it.
    h.refresh_folder("/Documents".into()).await.unwrap();
    h.keep_offline("/Documents".into(), true).unwrap();
    let r = h.catch_up(120_000).await.unwrap();
    assert!(!r.offline);
    let contract = h.file_entry("/Documents/Contract.pdf".into()).unwrap().unwrap();
    assert_eq!(contract.on_device, OnDevice::Kept);
    assert_eq!(h.kept_by("/Documents/Letters".into()).unwrap().as_deref(), Some("/Documents"));

    // Lists.
    for l in [FileList::Favourites, FileList::Recent, FileList::SharedWithMe] {
        assert!(h.refresh_list(l).await.unwrap());
        assert!(h.list_count(l).unwrap() > 0);
    }
    let incoming = h.list_page(FileList::SharedWithMe, None, 0, 10).unwrap();
    assert_eq!(incoming[0].owner, "Ada Lovelace");
    assert!(incoming[0].entry.path.is_empty(), "not in one's files yet");
    let placed = h.add_to_my_files(incoming[0].share_id).await.unwrap();
    assert_eq!(placed.path, "/Trip plans");
    assert!(h.search_hearth("contract".into()).await.unwrap());
    assert_eq!(h.list_page(FileList::Search, None, 0, 10).unwrap()[0].entry.name, "Contract.pdf");
    assert_eq!(h.search_here("contr".into(), FileSort::BY_NAME, 10).unwrap()[0].name, "Contract.pdf");

    // Sharing: a link, a person with Can edit, a role change, the end.
    let link = h.share_link("/Documents/Contract.pdf".into(), ShareRole::View, None).await.unwrap();
    assert!(link.url.starts_with("http://standin/s/"));
    // The link's options, each changed alone, and its address mailed.
    let link = h
        .set_link_options(
            link,
            LinkChange { download_limit: Some(5), label: Some("Printer".into()), ..Default::default() },
        )
        .await
        .unwrap();
    assert_eq!((link.download_limit, link.with_name.as_str(), link.hide_download), (5, "Printer", false));
    let link = h.set_link_options(link, LinkChange { hide_download: Some(true), ..Default::default() }).await.unwrap();
    assert_eq!((link.download_limit, link.with_name.as_str(), link.hide_download), (5, "Printer", true));
    let link = h.set_link_options(link, LinkChange { download_limit: Some(0), ..Default::default() }).await.unwrap();
    assert_eq!(link.download_limit, 0);
    h.mail_link(link.clone(), " ada@example.org ".into()).await.unwrap();
    assert!(web(&s.1, "GET", "/api/v1/shares/mine", "").contains("ada@example.org"));
    assert!(h.mail_link(link, "nobody".into()).await.is_err());
    let ada = h.share_recipients("ada".into()).await.unwrap().remove(0);
    let s1 = h.share_with("/Documents".into(), ada, ShareRole::Edit).await.unwrap();
    assert_eq!((s1.role, s1.perms), (ShareRole::Edit, 15));
    let s1 = h.set_share_role("/Documents".into(), s1, ShareRole::View).await.unwrap();
    assert_eq!(s1.perms, 1);
    let s1 = h.set_share_reshare(s1, true).await.unwrap();
    assert!(s1.reshare);
    assert_eq!(h.shares_of("/Documents".into()).await.unwrap().len(), 1);
    h.unshare(s1).await.unwrap();
    assert!(h.shares_of("/Documents".into()).await.unwrap().is_empty());
    assert!(h.refresh_list(FileList::Links).await.unwrap());
    assert_eq!(h.list_count(FileList::Links).unwrap(), 1);

    // Thumbnails.
    h.refresh_folder("/Photos".into()).await.unwrap();
    // Nothing kept before a list fetched one; reading what is kept never
    // asks Hearth.
    let asked = vec!["/Photos/IMG_1000.jpg".to_string(), "/Welcome.txt".to_string(), "/Nowhere.jpg".to_string()];
    assert_eq!(h.thumbnails_kept(asked.clone()).unwrap(), vec![None, None, None]);
    let t = h.thumbnail("/Photos/IMG_1000.jpg".into(), 96).await.unwrap().expect("a thumbnail");
    assert!(std::fs::read(&t).unwrap().starts_with(b"\x89PNG"));
    // Kept now, and the largest size kept is the one answered.
    assert_eq!(h.thumbnails_kept(asked.clone()).unwrap(), vec![Some(t.clone()), None, None]);
    let large = h.thumbnail("/Photos/IMG_1000.jpg".into(), 240).await.unwrap().expect("a larger thumbnail");
    assert_ne!(large, t);
    assert_eq!(h.thumbnails_kept(asked).unwrap(), vec![Some(large), None, None]);
    assert!(
        h.thumbnail("/Welcome.txt".into(), 96).await.is_err() || h.file_entry("/Welcome.txt".into()).unwrap().is_none()
    );

    // Signing out leaves nothing of the account on the device.
    h.sign_out().await;
    assert!(
        std::fs::read_dir(dir.path()).unwrap().all(|e| !e
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with("account-"))
    );
}

/// What the web does on the stand-in as the same person (another device):
/// one request with the stand-in's web session (`s-demo`), answered with
/// its status line and body.
fn web(origin: &str, method: &str, path: &str, body: &str) -> String {
    use std::io::{Read, Write};
    let host = origin.trim_start_matches("http://");
    let mut c = std::net::TcpStream::connect(host).unwrap();
    write!(
        c,
        "{method} {path} HTTP/1.1\r\nHost: {host}\r\nAuthorization: Bearer s-demo\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut out = String::new();
    c.read_to_string(&mut out).unwrap();
    out
}

/// A favourite made in the app reaches Hearth (the web lists it), one
/// made on the web reaches the app (its folder and Favourites), and the
/// same both ways for unmarking.
#[tokio::test(flavor = "multi_thread")]
async fn favourites_both_ways() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let (h, _) = signed_in(&s.1, dir.path()).await;
    h.refresh_folder("/".into()).await.unwrap();

    // The app stars a file: the web's favourites list has it.
    h.set_favourite("/Welcome.txt".into(), true).await.unwrap();
    assert!(web(&s.1, "GET", "/api/v1/files/favourites", "").contains("\"/Welcome.txt\""));
    // The web stars another: the app's folder and Favourites show it.
    let put = web(&s.1, "PUT", "/api/v1/files/favourite", r#"{"path":"/Budget 2026.xlsx","on":true}"#);
    assert!(put.starts_with("HTTP/1.1 204"), "{put}");
    assert!(h.refresh_folder("/".into()).await.unwrap());
    assert!(h.file_entry("/Budget 2026.xlsx".into()).unwrap().unwrap().favourite);
    h.refresh_list(FileList::Favourites).await.unwrap();
    let favs: Vec<String> = h
        .list_page(FileList::Favourites, Some(FileSort::BY_NAME), 0, h.list_count(FileList::Favourites).unwrap())
        .unwrap()
        .into_iter()
        .map(|r| r.entry.path)
        .collect();
    assert!(favs.contains(&"/Budget 2026.xlsx".to_string()) && favs.contains(&"/Welcome.txt".to_string()), "{favs:?}");
    // Unmarked both ways.
    h.set_favourite("/Budget 2026.xlsx".into(), false).await.unwrap();
    // The one unmarked here leaves the device's Favourites at once, with
    // no reading of the list from Hearth in between.
    let kept: Vec<String> = h
        .list_page(FileList::Favourites, Some(FileSort::BY_NAME), 0, h.list_count(FileList::Favourites).unwrap())
        .unwrap()
        .into_iter()
        .map(|r| r.entry.path)
        .collect();
    assert!(!kept.contains(&"/Budget 2026.xlsx".to_string()) && kept.contains(&"/Welcome.txt".to_string()), "{kept:?}");
    web(&s.1, "PUT", "/api/v1/files/favourite", r#"{"path":"/Welcome.txt","on":false}"#);
    let listed = web(&s.1, "GET", "/api/v1/files/favourites", "");
    assert!(!listed.contains("\"/Budget 2026.xlsx\"") && !listed.contains("\"/Welcome.txt\""));
    h.refresh_folder("/".into()).await.unwrap();
    assert!(!h.file_entry("/Welcome.txt".into()).unwrap().unwrap().favourite);
}

/// A copy is made on Hearth and listed at once (beside its original
/// under "<name> copy"); a deleted file is in the trash, comes back where
/// it was, and one deleted for good is gone from the trash.
#[tokio::test(flavor = "multi_thread")]
async fn copies_and_the_trash() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let (h, _) = signed_in(&s.1, dir.path()).await;
    h.refresh_folder("/".into()).await.unwrap();

    // Into another folder under its own name; beside itself as a copy.
    let copy = h.copy_into("/Welcome.txt".into(), "/Documents".into()).await.unwrap();
    assert_eq!(copy.path, "/Documents/Welcome.txt");
    let beside = h.copy_into("/Welcome.txt".into(), "/".into()).await.unwrap();
    assert_eq!(beside.path, "/Welcome copy.txt");
    assert_ne!(beside.id, copy.id);
    assert!(names(&h, "/").contains(&"Welcome copy.txt".to_string()), "listed with no reading from Hearth");
    assert!(web(&s.1, "GET", "/api/v1/files/stat?path=/Documents/Welcome.txt", "").contains("\"Welcome.txt\""));
    // A name taken where the copy would go is refused.
    assert!(h.copy_into("/Welcome.txt".into(), "/Documents".into()).await.is_err());

    // Deleted: in the trash, with where it was.
    assert!(h.trash_items().await.unwrap().is_empty());
    h.delete("/Welcome copy.txt".into()).await.unwrap();
    h.delete("/Documents/Welcome.txt".into()).await.unwrap();
    let trash = h.trash_items().await.unwrap();
    let paths: Vec<&str> = trash.iter().map(|t| t.original_path.as_str()).collect();
    assert_eq!(paths, ["/Documents/Welcome.txt", "/Welcome copy.txt"], "newest first");
    assert!(!trash[0].is_dir && trash[0].name == "Welcome.txt");

    // Put back where it was: listed again at once, and on Hearth.
    let back = h.trash_restore(trash[1].id).await.unwrap();
    assert_eq!(back.path, "/Welcome copy.txt");
    assert!(names(&h, "/").contains(&"Welcome copy.txt".to_string()));
    assert!(web(&s.1, "GET", "/api/v1/files/stat?path=/Welcome%20copy.txt", "").contains("Welcome copy.txt"));

    // Deleted for good; then the trash emptied.
    h.trash_delete(trash[0].id).await.unwrap();
    assert!(h.trash_items().await.unwrap().is_empty());
    h.delete("/Welcome copy.txt".into()).await.unwrap();
    assert_eq!(h.trash_items().await.unwrap().len(), 1);
    h.trash_empty().await.unwrap();
    assert!(h.trash_items().await.unwrap().is_empty());
    assert!(h.trash_restore(trash[1].id).await.is_err(), "nothing of that id is left");
}

/// The sort a person picks is kept in the account's store, so a new
/// process (the app started again) reads it back; folder pages follow
/// it; Recent has its own, newest first.
#[tokio::test(flavor = "multi_thread")]
async fn sort_kept_across_a_restart() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let config = || CoreConfig {
        origin: s.1.clone(),
        data_dir: dir.path().display().to_string(),
        platform: "android".into(),
        build: 1,
        version: "0.1.0".into(),
        device_name: "Test phone".into(),
    };
    let secrets = Arc::new(Mem::default());
    let h = Hearth::new(config(), secrets.clone(), Arc::new(Seen::default())).unwrap();
    let SignInStep::SignedIn { .. } = h.sign_in("demo".into(), "demo".into()).await.unwrap() else { panic!() };
    assert_eq!(h.files_sort(SortScope::Files).unwrap(), FileSort::BY_NAME);
    assert_eq!(h.files_sort(SortScope::Recent).unwrap().key, SortKey::Modified);
    h.refresh_folder("/".into()).await.unwrap();
    let by_size = FileSort { key: SortKey::Size, descending: true, folders_first: false };
    h.set_files_sort(SortScope::Files, by_size).unwrap();
    let first = h.folder_page("/".into(), by_size, 0, 1).unwrap().remove(0);
    assert_eq!(first.name, "Photos", "the largest first, folders among the files");
    drop(h);
    // The app started again: the kept session opens the same store.
    let h = Hearth::new(config(), secrets, Arc::new(Seen::default())).unwrap();
    assert!(h.restore_kept().unwrap().is_some());
    assert_eq!(h.files_sort(SortScope::Files).unwrap(), by_size);
    assert_eq!(h.files_sort(SortScope::Recent).unwrap().key, SortKey::Modified, "Recent's own");
}

/// Wi-Fi only holds the downloads that keep files offline while the
/// network is metered and lets them go when it is not; removing every
/// download leaves nothing on the device and nothing pinned.
#[tokio::test(flavor = "multi_thread")]
async fn offline_on_wifi_only_and_remove_all() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let (h, _) = signed_in(&s.1, dir.path()).await;
    h.refresh_folder("/Documents".into()).await.unwrap();
    h.set_offline_wifi_only(true).unwrap();
    assert!(h.offline_wifi_only().unwrap());
    h.set_metered(true);
    h.keep_offline("/Documents/Contract.pdf".into(), true).unwrap();
    h.run_transfers(10_000, None).await.unwrap();
    let e = h.file_entry("/Documents/Contract.pdf".into()).unwrap().unwrap();
    assert_eq!(e.on_device, OnDevice::Fetching, "waits for Wi-Fi");
    assert!(h.kept_items(FileSort::BY_NAME).unwrap().iter().any(|k| k.path == "/Documents/Contract.pdf"));
    h.set_metered(false);
    h.run_transfers(10_000, None).await.unwrap();
    assert_eq!(h.file_entry("/Documents/Contract.pdf".into()).unwrap().unwrap().on_device, OnDevice::Kept);
    assert!(h.copies_size().unwrap()[0] > 0);
    // An opened copy beside the kept one; both go.
    let kept = h.open_file("/Documents/Contract.pdf".into()).await.unwrap();
    h.refresh_folder("/".into()).await.unwrap();
    h.open_file("/Welcome.txt".into()).await.unwrap();
    assert!(h.copies_size().unwrap()[1] > 0);
    h.remove_all_downloads().unwrap();
    assert_eq!(h.copies_size().unwrap(), vec![0, 0]);
    assert!(h.kept_items(FileSort::BY_NAME).unwrap().is_empty());
    assert!(!std::path::Path::new(&kept.local).exists());
    assert_eq!(h.file_entry("/Documents/Contract.pdf".into()).unwrap().unwrap().on_device, OnDevice::No);
}

/// The organisation asks a password of every link: the rules say so, a
/// link without one is refused in Hearth's words, one with it is made. And
/// a folder one may only view says so in its rights.
#[tokio::test(flavor = "multi_thread")]
async fn sharing_rules() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let (h, _) = signed_in(&s.1, dir.path()).await;
    assert_eq!(h.link_rules().await.unwrap(), LinkRules { allowed: true, password: false });
    web(&s.1, "POST", "/standin/sharing", r#"{"linkPassword":true,"viewOnly":"/Documents"}"#);
    assert_eq!(h.link_rules().await.unwrap(), LinkRules { allowed: true, password: true });
    h.refresh_folder("/".into()).await.unwrap();
    let refused = h.share_link("/Welcome.txt".into(), ShareRole::View, None).await.unwrap_err();
    assert!(refused.to_string().contains("requires a password for links"), "{refused}");
    let link = h.share_link("/Welcome.txt".into(), ShareRole::View, Some("harbour".into())).await.unwrap();
    assert!(link.has_password);
    h.refresh_folder("/Documents".into()).await.unwrap();
    assert_eq!(h.file_entry("/Documents/Letters".into()).unwrap().unwrap().perms, 1);
    assert_eq!(h.file_entry("/Photos".into()).unwrap().unwrap().perms, 31);
    web(&s.1, "POST", "/standin/sharing", r#"{"noLinks":true}"#);
    assert!(!h.link_rules().await.unwrap().allowed);
}

/// A file kept offline opens with Hearth unreachable: its copy, current.
#[tokio::test(flavor = "multi_thread")]
async fn kept_file_opens_offline() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let (h, _) = signed_in(&s.1, dir.path()).await;
    h.refresh_folder("/Documents".into()).await.unwrap();
    h.keep_offline("/Documents/Contract.pdf".into(), true).unwrap();
    h.run_transfers(10_000, None).await.unwrap();
    // No network: the stand-in answers nothing readable.
    assert!(web(&s.1, "POST", "/standin/network", r#"{"up":false}"#).starts_with("HTTP/1.1 204"));
    assert!(matches!(h.refresh_folder("/Documents".into()).await, Err(CoreError::Offline)));
    let o = h.open_file("/Documents/Contract.pdf".into()).await.unwrap();
    assert!(!o.stale);
    assert_eq!(std::fs::metadata(&o.local).unwrap().len(), 230_114);
    // A file not kept cannot be opened.
    assert!(matches!(h.open_file("/Documents/Film.mp4".into()).await, Err(CoreError::Offline)));
    web(&s.1, "POST", "/standin/network", r#"{"up":true}"#);
    assert!(!h.refresh_folder("/Documents".into()).await.unwrap(), "back, and unchanged");
}

/// The transfer budgets on loopback (plan 5.4, added in N1): a 64 MiB
/// download and a 64 MiB upload through the core's own sender, measured.
/// On loopback the core must not be the bottleneck: at least 150 MB/s
/// down and 100 MB/s up, in an optimised build (the lane runs it with
/// --release; a debug build only prints).
#[tokio::test(flavor = "multi_thread")]
async fn transfer_budgets() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let (h, _) = signed_in(&s.1, dir.path()).await;
    h.refresh_folder("/Documents".into()).await.unwrap();
    let t = Instant::now();
    let o = h.open_file("/Documents/Film.mp4".into()).await.unwrap();
    let down = t.elapsed();
    let size = std::fs::metadata(&o.local).unwrap().len();
    assert_eq!(size, 64 << 20);
    let up_file = std::path::PathBuf::from(h.staging_dir().unwrap()).join("up.bin");
    std::fs::copy(&o.local, &up_file).unwrap();
    h.upload(up_file.display().to_string(), true, "/Documents".into(), "Film copy.mp4".into(), false).unwrap();
    let t = Instant::now();
    let r = h.run_transfers(120_000, None).await.unwrap();
    let up = t.elapsed();
    assert_eq!(r.finished, 1);
    let mbs = |d: Duration| size as f64 / 1e6 / d.as_secs_f64();
    println!("transfer budgets: download {:.0} MB/s ({down:?}), upload {:.0} MB/s ({up:?})", mbs(down), mbs(up));
    if !cfg!(debug_assertions) {
        assert!(mbs(down) >= 150.0, "download {:.0} MB/s is under the 150 MB/s budget", mbs(down));
        assert!(mbs(up) >= 100.0, "upload {:.0} MB/s is under the 100 MB/s budget", mbs(up));
    }
}
