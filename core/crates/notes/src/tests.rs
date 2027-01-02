//! The crate's compatibility proofs against the web's own libraries
//! (tests/fixtures, made by tools/notes/fixtures.sh) and Hearth's syntax
//! vectors.

use crate::blocks::{build_doc, flatten};
use crate::doc::Node;
use crate::ycodec::YPage;
use std::path::PathBuf;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// Every syntax vector: its document, and the state the web made of it.
fn vectors() -> Vec<(String, Node, Vec<u8>)> {
    let dir = fixtures().join("yjs");
    let mut out = Vec::new();
    let mut names: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).collect();
    names.sort();
    for p in names.into_iter().filter(|p| p.extension().is_some_and(|e| e == "json")) {
        let doc: Node = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
        let state = std::fs::read(p.with_extension("bin")).unwrap();
        out.push((p.file_stem().unwrap().to_string_lossy().into_owned(), doc.normalized(), state));
    }
    assert!(out.len() > 100, "the fixtures are there");
    out
}

/// What the web's own test drops before comparing (syntax.test.ts's
/// clean): a link's attributes other than its href.
fn clean(mut n: Node) -> Node {
    for m in &mut n.marks {
        if m.kind == "link" {
            m.attrs.retain(|k, _| k == "href");
        }
    }
    n.content = n.content.into_iter().map(clean).collect();
    n.attrs.retain(|_, v| v.as_str() != Some(""));
    n
}

#[test]
fn the_webs_states_read_as_their_documents() {
    for (name, doc, state) in vectors() {
        let y = YPage::from_state(&state).unwrap();
        assert_eq!(clean(y.read()), clean(doc), "{name}");
    }
}

#[test]
fn seeded_states_read_back() {
    for (name, doc, _) in vectors() {
        let y = YPage::new();
        y.seed(&doc);
        assert_eq!(clean(y.read()), clean(doc.clone()), "{name}");
    }
}

#[test]
fn every_vector_flattens_and_builds_back() {
    for (name, doc, _) in vectors() {
        let blocks = flatten(&doc);
        assert_eq!(build_doc(&blocks), doc, "{name}");
    }
}

#[test]
fn reconciling_reaches_the_target() {
    let all = vectors();
    // Each vector's state changed into the next vector's document.
    for w in all.windows(2) {
        let (name, _, state) = &w[0];
        let target = &w[1].1;
        let y = YPage::from_state(state).unwrap();
        let cur = y.read();
        y.reconcile(&cur, target);
        assert_eq!(clean(y.read()), clean(target.clone()), "{name} -> {}", w[1].0);
    }
}

#[test]
fn most_vectors_flatten_without_opaque_blocks() {
    use crate::blocks::Kind;
    let mut opaque = Vec::new();
    for (name, doc, _) in vectors() {
        if flatten(&doc).iter().any(|b| b.kind == Kind::Opaque) {
            opaque.push(name);
        }
    }
    // The vectors that keep a node whole are those the native editor
    // does not model (listed so a change is seen).
    eprintln!("opaque: {opaque:?}");
    assert!(opaque.len() <= 8, "too many opaque vectors: {opaque:?}");
}

/// Writes the core's own states for tools/notes/fixtures.sh --check (the
/// web reads them): each vector seeded, and each edited by the
/// reconciler into the next vector. Only with HEARTH_WRITE_CORE_YJS=1.
#[test]
fn core_states_for_the_web() {
    if std::env::var("HEARTH_WRITE_CORE_YJS").as_deref() != Ok("1") {
        return;
    }
    let dir = fixtures().join("core-yjs");
    std::fs::create_dir_all(&dir).unwrap();
    let all = vectors();
    for (i, (name, doc, state)) in all.iter().enumerate() {
        let y = YPage::new();
        y.seed(doc);
        std::fs::write(dir.join(format!("{name}.seed.bin")), y.state()).unwrap();
        std::fs::write(dir.join(format!("{name}.seed.json")), serde_json::to_vec(doc).unwrap()).unwrap();
        let next = &all[(i + 1) % all.len()].1;
        let y = YPage::from_state(state).unwrap();
        let cur = y.read();
        let update = y.reconcile(&cur, next);
        // What the web gets: its own state plus the core's update.
        let web = YPage::from_state(state).unwrap();
        web.apply(&update).unwrap();
        std::fs::write(dir.join(format!("{name}.edit.bin")), web.state()).unwrap();
        std::fs::write(dir.join(format!("{name}.edit.json")), serde_json::to_vec(next).unwrap()).unwrap();
    }
}

#[test]
fn every_vector_survives_the_editors_lines() {
    use crate::lines::{block_of, line_of};
    for (name, doc, _) in vectors() {
        let blocks = flatten(&doc);
        let back: Vec<_> = blocks.iter().map(|b| block_of(&line_of(b))).collect();
        assert_eq!(build_doc(&back), doc, "{name}");
    }
}

/// A store and sink for sessions in tests.
struct NoSink;
impl crate::NotesSink for NoSink {
    fn list_changed(&self) {}
    fn page_changed(&self, _: &str) {}
    fn page_renamed(&self, _: &str, _: &str) {}
    fn folder_made(&self, _: i64, _: i64) {}
}

/// Random edits of every kind the editors make, on every vector: each
/// edit rebuilds only the nodes around it, and the session checks (in a
/// debug build) that this is what the whole page rebuilt gives; the Yjs
/// state must read as the session's document after every edit.
#[test]
fn random_edits_stay_exact() {
    use crate::blocks::{Block, Kind};
    use crate::session::PageSession;
    use hearth_core_store::{NotePageRow, Store};
    use std::sync::Arc;
    let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
    let mut rnd = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n.max(1) as u64) as usize
    };
    let kinds = [Kind::Paragraph, Kind::Heading, Kind::Bullet, Kind::Ordered, Kind::Task, Kind::Code, Kind::Rule];
    for (name, doc, state) in vectors() {
        let store = Arc::new(Store::in_memory().unwrap());
        let row = NotePageRow {
            id: format!("p-{name}"),
            section: 1,
            title: name.clone(),
            snippet: String::new(),
            created: 0,
            updated: 0,
            level: 0,
            placed: false,
            day: String::new(),
        };
        store.put_note_page(&row).unwrap();
        let body = hearth_core_store::NoteBody {
            id: row.id.clone(),
            base_doc: serde_json::to_string(&doc).unwrap(),
            etag: String::new(),
            path: String::new(),
            can_edit: true,
            base_sv: Vec::new(),
            yseq: 0,
            state: state.clone(),
            acked: Vec::new(),
            dirty: false,
            title_dirty: false,
            ask: String::new(),
        };
        store.put_note_body(&body).unwrap();
        let s = PageSession::open(store, Arc::new(NoSink), &row).unwrap();
        for _ in 0..40 {
            let blocks = s.blocks();
            let at = rnd(blocks.len() + 1);
            let remove = rnd((blocks.len() - at).min(3) + 1);
            let mut insert = Vec::new();
            for _ in 0..rnd(3) {
                let kind = kinds[rnd(kinds.len())];
                let mut b = Block::paragraph(vec![Node::text("typed", vec![])]);
                b.kind = kind;
                if kind.is_item() {
                    b.depth = 1 + rnd(3) as u32;
                }
                if kind == Kind::Heading {
                    b.attrs.insert("level".into(), serde_json::json!(2));
                }
                if kind == Kind::Rule {
                    b.inline.clear();
                }
                insert.push(b);
            }
            if let Some(b) = blocks.get(at).filter(|b| b.kind.has_text() && rnd(2) == 0) {
                // Typing in a line: its first run grows.
                let mut b = b.clone();
                b.inline.push(Node::text("x", vec![]));
                insert = vec![b];
            }
            s.edit(at, remove.min(blocks.len() - at), insert).unwrap();
        }
        // The Yjs state holds exactly the session's document.
        let lines = s.blocks();
        assert_eq!(crate::blocks::build_doc(&lines).normalized(), s.read_state(), "{name}");
    }
}

/// A drawing's save writes only over the file it merged with: another
/// device's write between this save's read and its write is not lost
/// (the write is conditional, and refused it reads and merges again).
/// The save once wrote without a condition, over whatever was there.
#[tokio::test]
async fn a_drawing_is_written_only_over_the_file_it_was_merged_with() {
    use crate::ink::{self, Ink, Stroke};
    use std::collections::HashSet;
    use std::sync::{Arc, Mutex};
    use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

    fn stroke(id: &str) -> Stroke {
        Stroke { id: id.into(), c: "#1d1d1f".into(), s: 3.0, p: vec![[1.0, 1.0, 0.5], [9.0, 9.0, 0.5]], hl: false }
    }
    /// Hearth holding one drawing; `meanwhile`: another device adds its
    /// stroke just before the next write arrives.
    struct Held {
        file: Ink,
        version: u32,
        meanwhile: bool,
        conditions: Vec<Option<String>>,
    }
    #[derive(Clone)]
    struct Hearth(Arc<Mutex<Held>>);
    impl Respond for Hearth {
        fn respond(&self, r: &Request) -> ResponseTemplate {
            let mut g = self.0.lock().unwrap();
            if r.method.as_str() == "GET" {
                return ResponseTemplate::new(200)
                    .insert_header("ETag", format!("\"v{}\"", g.version))
                    .set_body_string(ink::to_svg(&g.file));
            }
            let cond = r.headers.get("if-match").and_then(|v| v.to_str().ok()).map(str::to_string);
            g.conditions.push(cond.clone());
            if g.meanwhile {
                g.meanwhile = false;
                g.file.strokes.push(stroke("bbbbbbbbbbbb"));
                g.version += 1;
            }
            if cond.is_some_and(|c| c != format!("\"v{}\"", g.version)) {
                return ResponseTemplate::new(412)
                    .set_body_json(serde_json::json!({"status": 412, "code": "changed", "message": "Changed"}));
            }
            g.file = ink::from_svg(&String::from_utf8_lossy(&r.body));
            g.version += 1;
            ResponseTemplate::new(200).set_body_json(serde_json::json!({}))
        }
    }

    let hearth = Hearth(Arc::new(Mutex::new(Held {
        file: Ink::empty(300.0, 280.0),
        version: 1,
        meanwhile: true,
        conditions: vec![],
    })));
    let s = MockServer::start().await;
    Mock::given(wiremock::matchers::any()).respond_with(hearth.clone()).mount(&s).await;
    let api =
        hearth_core_api::Client::new(&s.uri(), &hearth_core_api::AppId { platform: "ios".into(), build: 1 }).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let store = std::sync::Arc::new(hearth_core_store::Store::in_memory().unwrap());
    let notes = crate::Notes::new(store, dir.path().into(), std::sync::Arc::new(NoSink));

    let mut mine = Ink::empty(300.0, 280.0);
    mine.strokes.push(stroke("aaaaaaaaaaaa"));
    let added: HashSet<String> = ["aaaaaaaaaaaa".to_string()].into();
    let written =
        notes.save_ink(&api, "/Notebooks/A/_resources/d.ink.svg", &mine, &added, &HashSet::new()).await.unwrap();
    let ids = |i: &Ink| i.strokes.iter().map(|s| s.id.clone()).collect::<HashSet<_>>();
    let both: HashSet<String> = ["aaaaaaaaaaaa".to_string(), "bbbbbbbbbbbb".to_string()].into();
    assert_eq!(ids(&written), both, "the save answers with both devices' strokes");
    let g = hearth.0.lock().unwrap();
    assert_eq!(ids(&g.file), both, "the other device's stroke is still in Hearth's file");
    assert_eq!(
        g.conditions,
        [Some("\"v1\"".to_string()), Some("\"v2\"".to_string())],
        "each write named the version it merged with"
    );
    assert!(
        std::fs::read_dir(dir.path().join("ink-waiting")).unwrap().next().is_none(),
        "nothing waits once Hearth has it"
    );
}

/// Undo and Redo on an open page: the person's typing, a style and a new
/// line taken back one step at a time and made again, the page's Yjs
/// state following each (what is sent to Hearth is what is shown).
#[test]
fn an_open_page_undoes_and_redoes_the_persons_steps() {
    use crate::blocks::{Block, Kind};
    use crate::session::PageSession;
    use hearth_core_store::{NotePageRow, Store};
    use std::sync::Arc;
    let store = Arc::new(Store::in_memory().unwrap());
    let row = NotePageRow {
        id: "local-undo".into(),
        section: 1,
        title: "Undo".into(),
        snippet: String::new(),
        created: 0,
        updated: 0,
        level: 0,
        placed: false,
        day: String::new(),
    };
    store.put_note_page(&row).unwrap();
    let s = PageSession::open(store, Arc::new(NoSink), &row).unwrap();
    let text = |t: &str| Block::paragraph(vec![Node::text(t, vec![])]);
    assert!(!s.can_undo() && !s.can_redo());
    s.edit(0, 1, vec![text("Shopping")]).unwrap();
    let mut heading = text("Shopping");
    heading.kind = Kind::Heading;
    heading.attrs.insert("level".into(), serde_json::json!(2));
    s.edit(0, 1, vec![heading.clone()]).unwrap();
    s.undo_cut();
    s.edit(1, 0, vec![text("Milk")]).unwrap();
    let full = s.blocks();
    assert!(s.can_undo());
    let splice = s.undo().unwrap().expect("the new line taken back");
    assert_eq!((splice.at, splice.remove, splice.insert.len()), (1, 1, 0));
    let now = s.blocks();
    assert_eq!((now.len(), now[0].kind, now[0].plain()), (1, Kind::Heading, "Shopping".to_string()));
    s.undo().unwrap().expect("the heading taken back");
    assert_eq!(s.blocks()[0].kind, Kind::Paragraph);
    s.undo().unwrap().expect("the typing taken back");
    assert_eq!(s.blocks()[0].plain(), "");
    assert!(!s.can_undo() && s.can_redo());
    assert_eq!(s.undo().unwrap(), None);
    for _ in 0..3 {
        s.redo().unwrap().expect("made again");
    }
    assert_eq!(s.blocks(), full);
    assert!(!s.can_redo());
    assert_eq!(crate::blocks::build_doc(&s.blocks()).normalized(), s.read_state());
    // Leaving the page forgets it.
    s.close().unwrap();
    assert!(!s.can_undo());
}

fn notes_in(dir: &std::path::Path) -> (crate::Notes, std::sync::Arc<hearth_core_store::Store>) {
    let store = std::sync::Arc::new(hearth_core_store::Store::in_memory().unwrap());
    (crate::Notes::new(store.clone(), dir.into(), std::sync::Arc::new(NoSink)), store)
}

fn api_at(origin: &str) -> hearth_core_api::Client {
    hearth_core_api::Client::new(origin, &hearth_core_api::AppId { platform: "ios".into(), build: 1 }).unwrap()
}

/// A page Hearth has, on the device, with a captured picture waiting for
/// it.
fn page_with_picture(store: &hearth_core_store::Store, dir: &std::path::Path) {
    let row = hearth_core_store::NotePageRow {
        id: "p-1".into(),
        section: 1,
        title: "Walk".into(),
        snippet: String::new(),
        created: 1,
        updated: 1,
        level: 0,
        placed: false,
        day: String::new(),
    };
    store.put_note_page(&row).unwrap();
    let kept = dir.join("notes-capture").join("one");
    std::fs::create_dir_all(&kept).unwrap();
    let local = kept.join("photo.jpg");
    std::fs::write(&local, b"a photo").unwrap();
    let arg = serde_json::json!({"local": local, "name": "photo.jpg", "picture": true}).to_string();
    store.push_note_out("p-1", "file", &arg).unwrap();
}

/// A picture is stored beside its page and the network goes before the
/// page is saved: the next send does not store and add it once more.
#[tokio::test(flavor = "multi_thread")]
async fn a_captured_picture_is_added_once_when_the_network_goes_midway() {
    use std::io::{Read, Write};
    use std::sync::{Arc, Mutex};
    // Says where the page is, has its folder and takes its file, and hangs
    // up on every other call (the page's own save).
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}", l.local_addr().unwrap());
    let stored = Arc::new(Mutex::new(Vec::<String>::new()));
    let names = stored.clone();
    std::thread::spawn(move || {
        let there = serde_json::json!({"status": 409, "code": "exists", "message": "There already"});
        let folder = serde_json::json!({"id": 1, "name": "N"});
        let page = serde_json::json!({
            "id": "p-1", "title": "Walk", "fileId": 1, "path": "/N/S/Walk.md", "notebook": folder, "section": folder,
            "canEdit": true, "created": "2026-12-31T00:00:00Z", "updated": "2026-12-31T00:00:00Z", "etag": "e",
            "doc": {"type": "doc"}, "yseq": 0, "backlinks": [], "placements": [], "tags": [],
        });
        for c in l.incoming() {
            let mut c = c.unwrap();
            c.set_read_timeout(Some(std::time::Duration::from_millis(300))).unwrap();
            let (mut got, mut buf) = (Vec::new(), [0u8; 4096]);
            while let Ok(n @ 1..) = c.read(&mut buf) {
                got.extend_from_slice(&buf[..n]);
            }
            let got = String::from_utf8_lossy(&got);
            let call = got.lines().next().unwrap_or_default();
            let (status, body) = if call.starts_with("GET /api/v1/notes/pages/p-1 ") {
                ("200 OK", &page)
            } else if call.starts_with("POST /api/v1/files/folder") {
                ("409 Conflict", &there)
            } else if call.starts_with("PUT /api/v1/files/content") {
                names.lock().unwrap().push(call.to_string());
                ("409 Conflict", &there)
            } else {
                continue;
            };
            let body = body.to_string();
            let head = format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nConnection: close");
            let _ = write!(c, "{head}\r\nContent-Length: {}\r\n\r\n{body}", body.len());
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let (notes, store) = notes_in(dir.path());
    page_with_picture(&store, dir.path());
    for _ in 0..2 {
        let _ = notes.send_captures(&api_at(&origin)).await;
    }
    let mut names = stored.lock().unwrap().clone();
    assert!(!names.is_empty(), "sent to Hearth");
    names.dedup();
    assert_eq!(names.len(), 1, "stored on Hearth under one name: {names:?}");
    let pictures = notes.open("p-1").unwrap().blocks().iter().filter(|b| b.kind == crate::blocks::Kind::Image).count();
    assert_eq!(pictures, 1, "in the page once");
    assert_eq!(store.dirty_note_pages().unwrap(), ["p-1"], "the page is still to be saved");
}

/// Hearth cannot take a captured picture just now: it waits. It was
/// marked refused, never sent again.
#[tokio::test]
async fn a_captured_picture_waits_while_hearth_cannot_take_it() {
    use wiremock::{Mock, MockServer, ResponseTemplate, matchers::any};
    for status in [500, 429] {
        let s = MockServer::start().await;
        let body = serde_json::json!({"status": status, "code": "busy", "message": "Not now"});
        Mock::given(any()).respond_with(ResponseTemplate::new(status).set_body_json(body)).mount(&s).await;
        let api = api_at(&s.uri());
        let dir = tempfile::tempdir().unwrap();
        let (notes, store) = notes_in(dir.path());
        page_with_picture(&store, dir.path());
        let _ = notes.send_captures(&api).await;
        assert!(notes.refused().unwrap().is_empty(), "{status}: the picture still waits");
        assert_eq!(store.note_outbox().unwrap().len(), 1);
    }
}

/// Hearth cannot take a page's change just now: it waits, and what stopped
/// it is said as it is. It was marked refused, never sent again.
#[tokio::test]
async fn a_page_change_waits_while_hearth_cannot_take_it() {
    use wiremock::{Mock, MockServer, ResponseTemplate, matchers::any};
    for status in [500, 429] {
        let s = MockServer::start().await;
        let body = serde_json::json!({"status": status, "code": "busy", "message": "Not now"});
        Mock::given(any()).respond_with(ResponseTemplate::new(status).set_body_json(body)).mount(&s).await;
        let dir = tempfile::tempdir().unwrap();
        let (notes, store) = notes_in(dir.path());
        store.push_note_out("p-1", "delete", "{}").unwrap();
        let r = notes.send_outbox(&api_at(&s.uri())).await;
        assert!(notes.refused().unwrap().is_empty(), "{status}: the change still waits");
        assert_eq!(store.note_outbox().unwrap().len(), 1);
        assert!(
            matches!(r, Err(crate::Error::Api(hearth_core_api::Error::Api { status: n, .. })) if n == status),
            "{status}: {r:?}"
        );
    }
}

/// A notebook made offline that Hearth refuses, on a device that knows no
/// other: the note written in it goes to the inbox. It waited for a
/// notebook that would never be, and Notes said "not connected" for good.
#[tokio::test]
async fn a_note_in_a_refused_notebook_goes_to_the_inbox() {
    use wiremock::{Mock, MockServer, ResponseTemplate, matchers::any};
    let s = MockServer::start().await;
    let body = serde_json::json!({"status": 409, "code": "exists", "message": "Trips already exists"});
    Mock::given(any()).respond_with(ResponseTemplate::new(409).set_body_json(body)).mount(&s).await;
    let dir = tempfile::tempdir().unwrap();
    let (notes, store) = notes_in(dir.path());
    let book = notes.create_notebook(&api_at("http://127.0.0.1:9"), "Trips", false).await.unwrap();
    let section = store.note_sections().unwrap().iter().find(|s| s.book == book).unwrap().id;
    let row = notes.new_page(section).unwrap();
    let page = notes.open(&row.id).unwrap();
    page.set_title("Packing list");
    page.close().unwrap();
    drop(page);
    let r = notes.send_pending(&api_at(&s.uri())).await;
    assert!(
        !matches!(r, Err(crate::Error::Api(hearth_core_api::Error::Offline))),
        "Hearth answered: that is no lost connection"
    );
    assert_eq!(store.note_page(&row.id).unwrap().unwrap().page.section, crate::sync::INBOX_PENDING);
}

/// Two notebooks made at the same moment are each made once.
#[tokio::test]
async fn notebooks_made_together_are_made_once_each() {
    use std::sync::{Arc, Mutex};
    use wiremock::{Mock, MockServer, Request, ResponseTemplate, matchers::any};
    let made = Arc::new(Mutex::new(Vec::<String>::new()));
    let log = made.clone();
    let s = MockServer::start().await;
    Mock::given(any())
        .respond_with(move |r: &Request| {
            let name =
                serde_json::from_slice::<serde_json::Value>(&r.body).unwrap()["name"].as_str().unwrap().to_string();
            let mut g = log.lock().unwrap();
            g.push(name.clone());
            let id = g.len() as i64 * 10;
            ResponseTemplate::new(201).set_delay(std::time::Duration::from_millis(200)).set_body_json(
                serde_json::json!({
                    "canEdit": true, "color": "", "id": id, "name": name, "path": format!("/Notebooks/{name}"),
                    "permissions": 31, "shared": false, "sections": [{"color": "", "id": id + 1, "name": "General"}]
                }),
            )
        })
        .mount(&s)
        .await;
    let dir = tempfile::tempdir().unwrap();
    let (notes, _) = notes_in(dir.path());
    let api = api_at(&s.uri());
    let (a, b) =
        tokio::join!(notes.create_notebook(&api, "Trips", false), notes.create_notebook(&api, "Recipes", false));
    assert!(a.unwrap() > 0 && b.unwrap() > 0, "both answer Hearth's ids");
    let mut names = made.lock().unwrap().clone();
    names.sort();
    assert_eq!(names, ["Recipes", "Trips"]);
}
