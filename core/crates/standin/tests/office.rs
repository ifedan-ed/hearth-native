//! Office through the core as the apps use it, end to end against the
//! stand-in binary: the boot's Office, New's documents (blank and from a
//! template, a taken name made free by Hearth), and a document another
//! app handed over brought into a folder under a free name; then the
//! editor's save landing on that very file.

use hearth_core::*;
use std::collections::HashMap;
use std::process::{Child, Command};
use std::sync::{Arc, Mutex};

struct Standin(Child, String);
impl Drop for Standin {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn standin() -> Standin {
    // On a free port the stand-in takes itself, read from its first line.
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

async fn signed_in(origin: &str, dir: &std::path::Path) -> (Arc<Hearth>, Arc<Seen>, Account) {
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
    let SignInStep::SignedIn { account } = h.sign_in("demo".into(), "demo".into()).await.unwrap() else { panic!() };
    (h, seen, account)
}

/// A file the app hands over: written into the core's staging folder.
fn staged(h: &Hearth, name: &str, text: &str) -> String {
    let dir = std::path::PathBuf::from(h.staging_dir().unwrap());
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join(format!("{}-{name}", std::process::id()));
    std::fs::write(&f, text).unwrap();
    f.display().to_string()
}

#[tokio::test]
async fn new_documents_and_their_names() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let (h, seen, account) = signed_in(&s.1, dir.path()).await;
    // The boot says Office is on, in OOXML, and what it opens.
    assert!(account.office.enabled);
    assert_eq!(account.office.format, "ooxml");
    assert!(account.office.extensions.iter().any(|e| e == "docx"));
    assert_eq!(office_extension(OfficeKind::Spreadsheet, "ooxml".into()).as_deref(), Some("xlsx"));
    assert_eq!(office_extension(OfficeKind::Presentation, "odf".into()).as_deref(), Some("odp"));
    assert_eq!(office_extension(OfficeKind::Document, "pdf".into()), None);

    // Blank, into a folder: the extension is Hearth's; the folder hears.
    let a = h.office_new("/Documents".into(), OfficeKind::Document, " Plan ".into(), None).await.unwrap();
    assert_eq!((a.path.as_str(), a.parent.as_str()), ("/Documents/Plan.docx", "/Documents"));
    assert!(seen.0.lock().unwrap().contains(&"/Documents".to_string()));
    assert_eq!(h.file_entry("/Documents/Plan.docx".into()).unwrap().map(|e| e.id), Some(a.id), "in the cache at once");
    // The name again, typed with its extension: Hearth's free name.
    let b = h.office_new("/Documents".into(), OfficeKind::Document, "Plan.docx".into(), None).await.unwrap();
    assert_eq!(b.name, "Plan (2).docx");
    let c = h.office_new("/".into(), OfficeKind::Presentation, "Talk".into(), None).await.unwrap();
    assert_eq!(c.path, "/Talk.pptx");

    // A shared template of the kind.
    let t = h.office_templates().await.unwrap();
    assert_eq!(t.len(), 1);
    assert_eq!((t[0].kind, t[0].name.as_str(), t[0].ext.as_str()), (OfficeKind::Document, "Letter", "docx"));
    let d = h.office_new("/".into(), OfficeKind::Document, "To the school".into(), Some(t[0].id)).await.unwrap();
    assert_eq!(d.name, "To the school.docx");
    // A template of another kind is refused with Hearth's words.
    let e = h.office_new("/".into(), OfficeKind::Spreadsheet, "X".into(), Some(t[0].id)).await;
    assert!(matches!(e, Err(CoreError::Refused { status: 422, .. })), "{e:?}");
}

#[tokio::test]
async fn a_document_from_another_app_is_brought_in_and_edited_there() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let (h, _, _) = signed_in(&s.1, dir.path()).await;
    // A name the folder does not have: kept as it is.
    let local = staged(&h, "Minutes.docx", "minutes");
    let a = h.office_import(local.clone(), "/Documents".into(), "Minutes.docx".into()).await.unwrap();
    assert_eq!(a.path, "/Documents/Minutes.docx");
    assert!(a.id > 0, "Hearth's id, for the editor");
    assert!(!std::path::Path::new(&local).exists(), "the handed-over file goes once sent");
    // The same name again: beside it, never over it.
    let b =
        h.office_import(staged(&h, "Minutes.docx", "other"), "/Documents".into(), "Minutes.docx".into()).await.unwrap();
    assert_eq!(b.name, "Minutes (2).docx");
    // A name taken on Hearth but never listed on this device (the root's
    // Budget 2026.xlsx): the folder is read from Hearth first.
    let c = h.office_import(staged(&h, "Budget.xlsx", "b"), "/".into(), "Budget 2026.xlsx".into()).await.unwrap();
    assert_eq!(c.name, "Budget 2026 (2).xlsx");

    // The editor's save of the opened file (its id) changes Hearth's copy.
    let c2 = reqwest::Client::new();
    let r = c2
        .post(format!("{}/standin/office/save", s.1))
        .body(format!("{{\"id\":{},\"text\":\"minutes, edited\"}}", a.id))
        .send()
        .await
        .unwrap();
    assert!(r.status().is_success());
    h.refresh_folder("/Documents".into()).await.unwrap();
    let after = h.file_entry("/Documents/Minutes.docx".into()).unwrap().unwrap();
    assert_ne!(after.etag, a.etag);
    let opened = h.open_file("/Documents/Minutes.docx".into()).await.unwrap();
    assert_eq!(std::fs::read_to_string(opened.local).unwrap(), "minutes, edited");

    // Offline: Offline, nothing queued, the handed-over file gone (the
    // editor needs Hearth; the person opens it again when online).
    let r = c2.post(format!("{}/standin/network", s.1)).body("{\"up\":false}").send().await.unwrap();
    assert!(r.status().is_success());
    let late = staged(&h, "Late.docx", "late");
    let e = h.office_import(late.clone(), "/".into(), "Late.docx".into()).await;
    assert!(matches!(e, Err(CoreError::Offline)), "{e:?}");
    assert!(!std::path::Path::new(&late).exists());
    assert!(h.transfers().unwrap().iter().all(|t| t.name != "Late.docx"));
}

/// A folder several deep, its name with a space, made on Hearth and never
/// opened here: the document lands in it (as the app's picker leaves it).
#[tokio::test]
async fn a_document_goes_into_a_deep_folder_never_opened() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let (h, _, _) = signed_in(&s.1, dir.path()).await;
    let mut at = "/Documents".to_string();
    for name in ["Projects", "2026", "Quarterly reports"] {
        at = h.make_folder(at, name.into()).await.unwrap().path;
    }
    let a = h.office_import(staged(&h, "Minutes.docx", "minutes"), at.clone(), "Minutes.docx".into()).await.unwrap();
    assert_eq!(a.path, "/Documents/Projects/2026/Quarterly reports/Minutes.docx");
}

#[tokio::test]
async fn a_new_typst_document_starts_from_hearths_template() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let (h, seen, _) = signed_in(&s.1, dir.path()).await;
    let a = h.typst_new("/Documents".into(), " Essay ".into(), TypstTemplate::Letter).await.unwrap();
    assert_eq!(a.path, "/Documents/Essay.typ");
    assert!(seen.0.lock().unwrap().contains(&"/Documents".to_string()));
    let opened = h.open_file(a.path.clone()).await.unwrap();
    assert!(std::fs::read_to_string(opened.local).unwrap().contains("#set"), "the letter's text");
    // Taken: Hearth's free name.
    let b = h.typst_new("/Documents".into(), "Essay.typ".into(), TypstTemplate::Blank).await.unwrap();
    assert_eq!(b.name, "Essay (2).typ");
}
