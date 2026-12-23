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
