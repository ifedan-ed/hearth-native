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
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let listen = format!("127.0.0.1:{port}");
    let child = Command::new(env!("CARGO_BIN_EXE_hearth-standin")).args(["--listen", &listen]).spawn().unwrap();
    for _ in 0..100 {
        if std::net::TcpStream::connect(&listen).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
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
    fn transfer_progress(&self, _: i64, _: i64, _: i64) {}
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
    h.folder_page(dir.into(), 0, 100).unwrap().into_iter().map(|e| e.name).collect()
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
    assert!(names(&h, "/Inbox").iter().any(|n| n.starts_with("note (conflict Test phone, ")));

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
    let incoming = h.list_page(FileList::SharedWithMe, 0, 10).unwrap();
    assert_eq!(incoming[0].owner, "Ada Lovelace");
    assert!(incoming[0].entry.path.is_empty(), "not in one's files yet");
    let placed = h.add_to_my_files(incoming[0].share_id).await.unwrap();
    assert_eq!(placed.path, "/Trip plans");
    assert!(h.search_hearth("contract".into()).await.unwrap());
    assert_eq!(h.list_page(FileList::Search, 0, 10).unwrap()[0].entry.name, "Contract.pdf");
    assert_eq!(h.search_here("contr".into(), 10).unwrap()[0].name, "Contract.pdf");

    // Sharing: a link, a person with Can edit, a role change, the end.
    let link = h.share_link("/Documents/Contract.pdf".into(), ShareRole::View).await.unwrap();
    assert!(link.url.starts_with("http://standin/s/"));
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
    let t = h.thumbnail("/Photos/IMG_1000.jpg".into(), 96).await.unwrap().expect("a thumbnail");
    assert!(std::fs::read(&t).unwrap().starts_with(b"\x89PNG"));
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
