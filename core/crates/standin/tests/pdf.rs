//! The PDF screen's work as both apps do it, end to end against the
//! stand-in binary: open the file's copy, annotate, fill the form, undo,
//! save through the conditional upload, and the web side reads the same
//! comments and values from what Hearth stores; then sign with a saved
//! signature and get the signed version back; and a save over a version
//! that moved on is a conflict, never an overwrite.

use hearth_core::*;
use std::collections::HashMap;
use std::process::{Child, Command};
use std::sync::{Arc, Mutex};

const FORM: &str = "/Documents/Harbour form.pdf";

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
    assert!(line.contains("listening on"), "the stand-in did not start: {line}");
    let listen = line.trim().rsplit(' ').next().unwrap().to_string();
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

async fn signed_in(origin: &str, dir: &std::path::Path) -> Arc<Hearth> {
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
    h.refresh_folder("/Documents".into()).await.unwrap();
    h
}

/// What the web would read from the stored PDF (the stand-in's check).
async fn web_side(origin: &str, path: &str) -> serde_json::Value {
    let url = format!("{origin}/standin/pdf?path={}", url_escape(path));
    reqwest::get(url).await.unwrap().json().await.unwrap()
}

fn url_escape(s: &str) -> String {
    s.replace(' ', "%20")
}

/// A 1 x 1 PNG, the smallest signature picture there is.
const DOT: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0, 1, 8,
    6, 0, 0, 0, 0x1f, 0x15, 0xc4, 0x89, 0, 0, 0, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0x60, 0, 0, 0, 2, 0,
    1, 0xe5, 0x27, 0xde, 0xfc, 0, 0, 0, 0, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

const PLAIN: PdfCommentStyle = PdfCommentStyle { color: None, opacity: None, width: None };

#[tokio::test(flavor = "multi_thread")]
async fn annotate_fill_save_and_sign() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let h = signed_in(&s.1, dir.path()).await;

    // Open the copy; the reader's pages and outline.
    let o = h.open_file(FORM.into()).await.unwrap();
    let doc = PdfDocument::open(o.local.clone(), None).unwrap();
    assert_eq!(doc.page_count(), 2);
    assert_eq!(doc.outline().iter().map(|e| e.title.as_str()).collect::<Vec<_>>(), ["Harbour", "Tides", "Charts"]);

    // Annotate, fill, undo one, save, send.
    doc.add_ink(
        0,
        vec![vec![PdfPoint { x: 80.0, y: 80.0 }, PdfPoint { x: 160.0, y: 90.0 }]],
        PLAIN,
        String::new(),
        "demo".into(),
    )
    .unwrap();
    let r = PdfRect { x0: 80.0, y0: 700.0, x1: 200.0, y1: 740.0 };
    doc.add_shape(1, PdfShape::Rectangle { rect: r }, PLAIN, String::new(), "demo".into()).unwrap();
    assert!(doc.undo());
    doc.fill(vec![
        PdfFieldValue { name: "name".into(), input: PdfFieldInput::Text { text: "Ada".into() } },
        PdfFieldValue { name: "agree".into(), input: PdfFieldInput::Check { on: true } },
    ])
    .unwrap();
    doc.save_to(o.local.clone()).unwrap();
    let upload = h.save_edit(FORM.into(), o.local.clone()).unwrap();
    h.run_transfers(30_000, Some(vec![upload])).await.unwrap();
    let web = web_side(&s.1, FORM).await;
    let kinds: Vec<&str> = web["comments"].as_array().unwrap().iter().map(|c| c["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["Ink"], "the undone rectangle never reached Hearth");
    assert_eq!(web["comments"][0]["author"], "demo");
    assert_eq!(web["fields"]["name"], serde_json::json!(["Ada"]));

    // Sign: a drawn signature saved on Hearth, then the signing, with an
    // edit not sent yet going first.
    let id = h.add_signature(SignatureRole::Signature, SignatureSource::Drawn, DOT.to_vec()).await.unwrap();
    let saved = h.saved_signatures().await.unwrap();
    assert_eq!(saved, [SavedSignature { id, role: SignatureRole::Signature, is_default: true }]);
    assert_eq!(std::fs::read(h.signature_picture(id).await.unwrap()).unwrap(), DOT);
    let certs = h.sign_certificates().await.unwrap();
    assert_eq!((certs.hearth, certs.own, certs.preferred), (true, false, SignWith::Hearth));
    doc.add_note(0, PdfPoint { x: 300.0, y: 300.0 }, "Before signing".into(), None, "demo".into()).unwrap();
    doc.save_to(o.local.clone()).unwrap();
    let pending = h.save_edit(FORM.into(), o.local.clone()).unwrap();
    let place = SignPlace { page: 0, x: 72.0, y: 650.0, width: 170.0, height: 56.0, field: None };
    let signed =
        h.sign_pdf(FORM.into(), Some(pending), place, None, SignWith::Hearth, String::new(), false).await.unwrap();
    assert_eq!(signed.level, "B-B");
    let web = web_side(&s.1, FORM).await;
    assert_eq!(web["signed"][0]["markId"], id);
    assert_eq!(web["signed"][0]["box"], serde_json::json!([72.0, 650.0, 170.0, 56.0]));
    // "Show name and date" off reaches Hearth as hideDetails.
    assert_eq!(web["signed"][0]["hideDetails"], true);
    // The device's copy is the signed version: the note and the signing's box.
    let after = PdfDocument::open(signed.local, None).unwrap();
    let mut kinds: Vec<String> = after.comments().into_iter().map(|c| c.kind).collect();
    kinds.sort();
    assert_eq!(kinds, ["Ink", "Square", "Text"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_save_over_a_moved_version_is_a_conflict() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let h = signed_in(&s.1, dir.path()).await;
    let o = h.open_file(FORM.into()).await.unwrap();
    let doc = PdfDocument::open(o.local.clone(), None).unwrap();
    // Someone signs on the web meanwhile: the file moves on.
    let other = tempfile::tempdir().unwrap();
    let web = signed_in(&s.1, other.path()).await;
    let mark = web.add_signature(SignatureRole::Signature, SignatureSource::Typed, DOT.to_vec()).await.unwrap();
    let place = SignPlace { page: 0, x: 72.0, y: 650.0, width: 170.0, height: 56.0, field: None };
    web.sign_pdf(FORM.into(), None, place.clone(), Some(mark), SignWith::Picture, String::new(), true).await.unwrap();

    doc.add_note(0, PdfPoint { x: 9.0, y: 9.0 }, "Mine".into(), None, "demo".into()).unwrap();
    doc.save_to(o.local.clone()).unwrap();
    let upload = h.save_edit(FORM.into(), o.local.clone()).unwrap();
    let err = h
        .sign_pdf(FORM.into(), Some(upload), place, Some(mark), SignWith::Picture, String::new(), true)
        .await
        .unwrap_err();
    assert!(matches!(err, CoreError::Refused { status: 409, ref code, .. } if code == "changed"), "{err:?}");
    let web_side = web_side(&s.1, FORM).await;
    let notes = web_side["comments"].as_array().unwrap().iter().filter(|c| c["kind"] == "Text").count();
    assert_eq!(notes, 0, "the device's edit never overwrote the signed version");
}

/// A form locked against changes (encrypted, /P -1052) that allows
/// filling and signing its signature field, as many application forms
/// are: its values are filled and sent, and the picture alone at its
/// signature field goes into the field (Hearth's `sign_field`) over the
/// version just sent. What its settings refuse is known on the device
/// before anything is sent, and Hearth refuses it too.
#[tokio::test(flavor = "multi_thread")]
async fn a_locked_form_is_filled_and_signed_in_its_field() {
    const LOCKED: &str = "/Documents/Locked form.pdf";
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let h = signed_in(&s.1, dir.path()).await;
    let o = h.open_file(LOCKED.into()).await.unwrap();
    let doc = PdfDocument::open(o.local.clone(), None).unwrap();
    assert_eq!(doc.allows(), PdfAllows { fill: true, annotate: true, modify: false });
    let fields = doc.signature_fields();
    assert_eq!(fields.len(), 1);
    let r = fields[0].rect;
    let middle = PdfPoint { x: (r.x0 + r.x1) / 2.0, y: (r.y0 + r.y1) / 2.0 };
    let field = doc.signature_field_near(0, middle).unwrap();
    assert_eq!(field.name, "signature");
    assert_eq!(doc.sign_refusal(true, SignWith::Picture), None);
    assert_eq!(
        doc.sign_refusal(false, SignWith::Picture).as_deref(),
        Some("This form only allows signing in its signature boxes")
    );
    assert!(doc.sign_refusal(true, SignWith::Hearth).is_some());

    // Filled on the device, sent first, then signed in the field.
    doc.fill(vec![PdfFieldValue { name: "name".into(), input: PdfFieldInput::Text { text: "Ada".into() } }]).unwrap();
    doc.save_to(o.local.clone()).unwrap();
    let pending = h.save_edit(LOCKED.into(), o.local.clone()).unwrap();
    let mark = h.add_signature(SignatureRole::Signature, SignatureSource::Drawn, DOT.to_vec()).await.unwrap();
    let place = SignPlace {
        page: 0,
        x: r.x0,
        y: r.y0,
        width: r.x1 - r.x0,
        height: r.y1 - r.y0,
        field: Some(field.name.clone()),
    };
    let signed = h
        .sign_pdf(LOCKED.into(), Some(pending), place, Some(mark), SignWith::Picture, String::new(), true)
        .await
        .unwrap();
    assert_eq!(signed.level, "picture");
    let web = web_side(&s.1, LOCKED).await;
    assert_eq!(web["fields"]["name"], serde_json::json!(["Ada"]), "the value reached Hearth: {web}");
    assert_eq!(web["signed"][0]["field"], "signature", "{web}");
    assert_eq!(web["signed"][0]["markId"], mark, "{web}");
    // The device's copy is the signed version, as locked as before.
    let after = PdfDocument::open(signed.local, None).unwrap();
    assert_eq!(after.allows(), PdfAllows { fill: true, annotate: true, modify: false });
    assert_eq!(after.form_fields().iter().find(|f| f.name == "name").unwrap().value, ["Ada"]);

    // Drawn on the page instead: Hearth refuses it, as the device said.
    let elsewhere = SignPlace { page: 0, x: 300.0, y: 100.0, width: 170.0, height: 56.0, field: None };
    let err = h
        .sign_pdf(LOCKED.into(), None, elsewhere, Some(mark), SignWith::Picture, String::new(), true)
        .await
        .unwrap_err();
    assert!(matches!(err, CoreError::Refused { status: 422, ref code, .. } if code == "not_allowed"), "{err:?}");
}
