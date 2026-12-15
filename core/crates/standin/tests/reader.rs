//! The Library and reader as an app uses them, end to end against the
//! stand-in binary: the shelf from Hearth then from the device, a book
//! opened at its place with its file's bytes, the place saved offline and
//! sent later, shelves, a file added by opening it, read aloud from the
//! words on screen through the chapters.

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

/// The stand-in's controls.
async fn control(origin: &str, path: &str, body: &str) {
    reqwest::Client::new().post(format!("{origin}{path}")).body(body.to_string()).send().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn library_end_to_end() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let (h, _) = signed_in(&s.1, dir.path()).await;

    // The shelf: nothing on the device, then Hearth's, then the device's.
    assert!(!h.reader_listed().unwrap());
    assert!(h.reader_refresh().await.unwrap());
    let items = h.reader_items().unwrap();
    assert_eq!(items.iter().map(|b| b.title.as_str()).collect::<Vec<_>>(), ["Harbour Lights", "Field Guide"]);
    assert_eq!((items[0].kind, items[1].kind), (BookKind::Epub, BookKind::Pdf));
    assert_eq!(h.reader_continue().unwrap().len(), 1, "the PDF was never read");
    assert_eq!(h.reader_shelves().unwrap()[0].name, "Stories");
    // Its cover is the file's thumbnail, though /Documents/Books was never listed.
    assert!(h.thumbnail(items[0].path.clone(), 256).await.unwrap().is_some());

    // The book opens where it was left, its file on the device.
    let book = h.reader_open(items[0].file_id).await.unwrap();
    let BookPlace::Epub { chapter, reading_index, offset: Some(offset), .. } = book.place else {
        panic!("{:?}", book.place)
    };
    assert_eq!((chapter, reading_index), (1, Some(1)));
    assert_eq!(book.chapters.iter().filter(|c| c.linear).count(), 3, "the aside is no page of the reading order");
    let file = h.open_file(book.path.clone()).await.unwrap();
    assert!(std::fs::read(&file.local).unwrap().starts_with(b"PK"));
    let quote = h.reader_place_quote(book.file_id, chapter, offset).await.unwrap();
    assert!(quote.highlight.starts_with("She stood and watched it"), "{quote:?}");

    // Read aloud from the words on screen: the sentence holding them,
    // then on through the chapter and into the next linear one.
    let aloud = h.clone().reader_aloud(book.file_id).unwrap();
    let first = aloud.start(chapter, offset + 5).await.unwrap().unwrap();
    assert!(first.text.starts_with("She stood and watched it for a long time."), "{first:?}");
    assert_eq!(first.quote.highlight, first.text);
    assert!(first.at > 0.0 && first.at < 1.0, "{first:?}");
    let mut last = first;
    while let Some(p) = aloud.next().await.unwrap() {
        last = p;
    }
    assert_eq!((last.chapter, last.reading_index), (3, Some(2)));
    assert!(last.text.ends_with("every spring."));

    // A place saved offline: on the shelf at once, sent when Hearth answers.
    control(&s.1, "/standin/network", r#"{"up": false}"#).await;
    let percent = h.reader_save_epub_place(book.file_id, 3, 0.5, Some("He looked at the lamp".into())).unwrap();
    assert!((h.reader_items().unwrap()[0].percent - percent).abs() < 1e-9);
    assert!(h.reader_refresh().await.is_err());
    let kept = h.reader_open(book.file_id).await.unwrap();
    assert!(matches!(kept.place, BookPlace::Epub { chapter: 3, offset: Some(_), .. }), "{:?}", kept.place);
    control(&s.1, "/standin/network", r#"{"up": true}"#).await;
    h.reader_refresh().await.unwrap();
    let again = h.reader_open(book.file_id).await.unwrap();
    assert!(matches!(again.place, BookPlace::Epub { chapter: 3, .. }), "Hearth has it: {:?}", again.place);

    // Shelves: made, filled, renamed, removed.
    let shelf = h.reader_shelf_add("Shore".into()).await.unwrap();
    h.reader_shelve(shelf.id, items[1].file_id, true).await.unwrap();
    assert!(h.reader_items().unwrap()[1].shelves.contains(&shelf.id));
    assert_eq!(h.reader_shelves().unwrap().iter().find(|s| s.id == shelf.id).unwrap().files, 1);
    h.reader_shelf_rename(shelf.id, "Coast".into()).await.unwrap();
    assert_eq!(h.reader_shelves().unwrap()[1].name, "Coast");
    h.reader_shelf_delete(shelf.id).await.unwrap();
    assert!(h.reader_items().unwrap()[1].shelves.is_empty());

    // Taken out, then added again by opening it.
    h.reader_forget(items[1].file_id).await.unwrap();
    assert_eq!(h.reader_items().unwrap().len(), 1);
    h.reader_open(items[1].file_id).await.unwrap();
    assert_eq!(h.reader_items().unwrap()[0].title, "Field Guide", "first on the shelf at once");

    // Kept offline: the file's bytes and every chapter's text.
    h.reader_keep_offline(book.file_id, true).await.unwrap();
    assert!(h.reader_kept_offline(book.file_id).unwrap());
    assert!(h.reader_quote(book.file_id, 0, 0, 5).unwrap().is_some());

    // The first words on screen locate read aloud's start; words not in
    // the chapter fall back to the share of the chapter shown.
    let at = h.reader_locate(book.file_id, 1, String::new(), "She stood and watched".into(), 0.5).unwrap();
    assert_eq!(at, Some(offset));
    assert!(h.reader_locate(book.file_id, 1, String::new(), "not in this book".into(), 0.0).unwrap() == Some(0));

    // Read aloud's settings on the device.
    h.reader_set_speech(SpeechSettings { voice: "com.example.voice".into(), speed: 9.0 }).unwrap();
    assert_eq!(h.reader_speech().unwrap(), SpeechSettings { voice: "com.example.voice".into(), speed: 3.0 });
}
