//! The core's PDF edits against the server's, byte for byte.
//!
//! The server's route is Hearth's PDF job (internal/pdfops through
//! hearth-pdf): a fresh engine session opens `in.pdf`, runs the edit's
//! automation tool with the arguments Hearth builds, and saves `out.pdf`
//! with `full: false`. The core's route is `hearth_core_pdf::Pdf` with the
//! same edit. Both run with the same pinned clock; the only bytes allowed
//! to differ are each new comment's `/NM`, a random id of fixed length
//! that the engine itself draws afresh every time (so two runs of the
//! server differ there too).

use hearth_core_pdf::{Clock, CommentStyle, DrawnShape, FieldInput, Markup, Pdf, corpus};
use pdfcraft_automation::Automation;
use serde_json::{Value, json};

/// The pinned time: 2026-12-02 12:00:00 UTC.
fn noon() -> i64 {
    1_796_212_800
}

/// The server's job: open `bytes`, run `steps` (tool, arguments), save
/// incrementally; the saved bytes.
fn server(bytes: &[u8], steps: &[(&str, Value)]) -> Vec<u8> {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("in.pdf"), bytes).unwrap();
    let mut auto = Automation::new().with_root(dir.path()).unwrap().with_clock(noon);
    auto.call("doc_open", &json!({ "path": "in.pdf" })).unwrap();
    for (tool, args) in steps {
        auto.call(tool, args).unwrap_or_else(|e| panic!("{tool}: {e}"));
    }
    auto.call("doc_save", &json!({ "doc": 1, "path": "out.pdf", "full": false })).unwrap();
    std::fs::read(dir.path().join("out.pdf")).unwrap()
}

fn core(bytes: &[u8]) -> Pdf {
    Pdf::from_bytes(bytes.to_vec(), None, Clock::fixed(noon)).unwrap()
}

/// `bytes` with every `/NM (...)` id (36 characters) blanked.
fn without_ids(bytes: &[u8]) -> Vec<u8> {
    let mut out = bytes.to_vec();
    let key = b"/NM (";
    let mut i = 0;
    while let Some(at) = out[i..].windows(key.len()).position(|w| w == key) {
        let start = i + at + key.len();
        let end = start + 36;
        assert_eq!(out.get(end), Some(&b')'), "an /NM that is not one of the engine's ids");
        out[start..end].fill(b'0');
        i = end;
    }
    out
}

/// The two files are the same but for the comments' ids, and both have
/// the same number of comments.
fn same(server: &[u8], core: &[u8]) {
    let (s, c) = (without_ids(server), without_ids(core));
    if s != c {
        let at = s.iter().zip(&c).position(|(a, b)| a != b).unwrap_or(s.len().min(c.len()));
        let show = |b: &[u8]| String::from_utf8_lossy(&b[at.saturating_sub(80)..(at + 160).min(b.len())]).into_owned();
        panic!(
            "the files differ at byte {at} (server {} bytes, core {}):\nserver: {}\ncore:   {}",
            s.len(),
            c.len(),
            show(&s),
            show(&c)
        );
    }
}

/// `[x, y]` pairs as the tools' JSON.
fn quads_json(quads: &[[f64; 8]]) -> Value {
    json!(quads.iter().map(|q| q.to_vec()).collect::<Vec<_>>())
}

#[test]
fn highlight_of_found_text() {
    let bytes = corpus::text(3);
    let mut pdf = core(&bytes);
    let mut sink = Collect::default();
    pdf.searcher().run("wind, tide and visibility", Default::default(), &mut sink);
    let hit = sink.0.remove(1);
    pdf.add_markup(
        hit.page,
        Markup::Highlight,
        &hit.quads,
        CommentStyle { color: Some([0x2e, 0x9e, 0x5c]), ..Default::default() },
        "check",
        "ada",
    )
    .unwrap();
    let core_bytes = pdf.save().unwrap().bytes;
    let server_bytes = server(
        &bytes,
        &[(
            "comment_add",
            json!({ "doc": 1, "page": hit.page + 1, "type": "highlight", "quads": quads_json(&hit.quads), "color": "#2e9e5c", "contents": "check", "author": "ada" }),
        )],
    );
    same(&server_bytes, &core_bytes);
}

#[test]
fn underline_on_a_turned_page() {
    let bytes = corpus::text_with(1, 90);
    let mut pdf = core(&bytes);
    let quads = pdf.selection_quads(0, 0, 15).unwrap();
    pdf.add_markup(0, Markup::Underline, &quads, CommentStyle { opacity: Some(0.5), ..Default::default() }, "", "ada")
        .unwrap();
    let core_bytes = pdf.save().unwrap().bytes;
    let server_bytes = server(
        &bytes,
        &[(
            "comment_add",
            json!({ "doc": 1, "page": 1, "type": "underline", "quads": quads_json(&quads), "opacity": 0.5, "author": "ada" }),
        )],
    );
    same(&server_bytes, &core_bytes);
}

#[test]
fn ink_strokes() {
    let bytes = corpus::text(1);
    let strokes = vec![vec![[100.5, 100.25], [150.0, 120.0], [200.0, 100.0]], vec![[100.0, 200.0], [200.0, 210.75]]];
    let mut pdf = core(&bytes);
    pdf.add_ink(
        0,
        &strokes,
        CommentStyle { color: Some([0xe3, 0x22, 0x22]), width: Some(3.0), ..Default::default() },
        "",
        "ada",
    )
    .unwrap();
    let core_bytes = pdf.save().unwrap().bytes;
    let server_bytes = server(
        &bytes,
        &[(
            "comment_add",
            json!({ "doc": 1, "page": 1, "type": "ink", "strokes": strokes, "color": "#e32222", "width": 3.0, "author": "ada" }),
        )],
    );
    same(&server_bytes, &core_bytes);
}

#[test]
fn note_as_the_web_places_it() {
    // Hearth's pdf-edit "note" op: page, type note, at, contents, author.
    let bytes = corpus::text(2);
    let mut pdf = core(&bytes);
    pdf.add_note(1, [300.0, 410.5], "Ask about the tide table", None, "ada").unwrap();
    let core_bytes = pdf.save().unwrap().bytes;
    let server_bytes = server(
        &bytes,
        &[(
            "comment_add",
            json!({ "doc": 1, "page": 2, "type": "note", "at": [300.0, 410.5], "contents": "Ask about the tide table", "author": "ada" }),
        )],
    );
    same(&server_bytes, &core_bytes);
}

#[test]
fn form_filled_as_the_server_fills_it() {
    // Hearth's FillForm: form_fill with values by name.
    let bytes = corpus::form();
    let mut pdf = core(&bytes);
    pdf.fill(&[
        ("name".into(), FieldInput::Text("Ada Lovelace".into())),
        ("agree".into(), FieldInput::Check(true)),
        ("size".into(), FieldInput::Radio(Some("large".into()))),
        ("colour".into(), FieldInput::Choice(vec!["Green".into()])),
    ])
    .unwrap();
    let core_bytes = pdf.save().unwrap().bytes;
    let values = json!({ "name": "Ada Lovelace", "agree": true, "size": "large", "colour": "Green" });
    let server_bytes = server(&bytes, &[("form_fill", json!({ "doc": 1, "values": values }))]);
    same(&server_bytes, &core_bytes);
}

#[test]
fn two_edits_then_one_save_and_a_second_save() {
    let bytes = corpus::text(2);
    let quads = core(&bytes).selection_quads(0, 0, 4).unwrap();
    let mut pdf = core(&bytes);
    pdf.add_markup(0, Markup::Highlight, &quads, CommentStyle::default(), "", "ada").unwrap();
    pdf.add_ink(1, &[vec![[10.0, 10.0], [20.0, 20.0]]], CommentStyle::default(), "", "ada").unwrap();
    let first = pdf.save().unwrap().bytes;
    pdf.add_note(0, [72.0, 72.0], "Second visit", None, "ada").unwrap();
    let second = pdf.save().unwrap().bytes;

    let server_first = server(
        &bytes,
        &[
            (
                "comment_add",
                json!({ "doc": 1, "page": 1, "type": "highlight", "quads": quads_json(&quads), "author": "ada" }),
            ),
            (
                "comment_add",
                json!({ "doc": 1, "page": 2, "type": "ink", "strokes": [[[10.0, 10.0], [20.0, 20.0]]], "author": "ada" }),
            ),
        ],
    );
    same(&server_first, &first);
    // The next edit is the server's next job, on the file the first saved.
    let server_second = server(
        &server_first,
        &[(
            "comment_add",
            json!({ "doc": 1, "page": 1, "type": "note", "at": [72.0, 72.0], "contents": "Second visit", "author": "ada" }),
        )],
    );
    same(&server_second, &second);
}

#[test]
fn shapes_as_the_server_draws_them() {
    // The annotate bar's shapes: comment_add types rectangle, oval, line
    // and arrow, with a colour and a width, on a plain and a turned page.
    for rotate in [0, 90] {
        let bytes = corpus::text_with(1, rotate);
        let mut pdf = core(&bytes);
        let look = CommentStyle { color: Some([0x1e, 0x6f, 0xd9]), width: Some(2.0), ..Default::default() };
        pdf.add_shape(0, DrawnShape::Rectangle([100.0, 120.5, 220.0, 180.0]), look, "", "ada").unwrap();
        pdf.add_shape(0, DrawnShape::Oval([300.0, 300.0, 360.25, 340.0]), look, "", "ada").unwrap();
        pdf.add_shape(0, DrawnShape::Line { from: [50.0, 500.0], to: [150.0, 520.0] }, look, "", "ada").unwrap();
        pdf.add_shape(0, DrawnShape::Arrow { from: [60.0, 560.0], to: [180.0, 540.0] }, look, "", "ada").unwrap();
        let core_bytes = pdf.save().unwrap().bytes;
        let style = |v: Value| {
            let mut v = v;
            v["doc"] = json!(1);
            v["page"] = json!(1);
            v["color"] = json!("#1e6fd9");
            v["width"] = json!(2.0);
            v["author"] = json!("ada");
            v
        };
        let server_bytes = server(
            &bytes,
            &[
                ("comment_add", style(json!({ "type": "rectangle", "rect": [100.0, 120.5, 220.0, 180.0] }))),
                ("comment_add", style(json!({ "type": "oval", "rect": [300.0, 300.0, 360.25, 340.0] }))),
                ("comment_add", style(json!({ "type": "line", "from": [50.0, 500.0], "to": [150.0, 520.0] }))),
                ("comment_add", style(json!({ "type": "arrow", "from": [60.0, 560.0], "to": [180.0, 540.0] }))),
            ],
        );
        same(&server_bytes, &core_bytes);
    }
}

#[test]
fn text_box_as_the_server_places_it() {
    let bytes = corpus::text(1);
    let mut pdf = core(&bytes);
    let look = CommentStyle { color: Some([0xe3, 0x22, 0x22]), ..Default::default() };
    pdf.add_text_box(0, [400.0, 100.0, 560.0, 140.0], "Low tide at six", Some(14.0), look, "ada").unwrap();
    pdf.add_text_box(0, [72.0, 200.0, 300.0, 230.0], "Pier closed", None, CommentStyle::default(), "ada").unwrap();
    let core_bytes = pdf.save().unwrap().bytes;
    let server_bytes = server(
        &bytes,
        &[
            (
                "comment_add",
                json!({ "doc": 1, "page": 1, "type": "textbox", "rect": [400.0, 100.0, 560.0, 140.0], "contents": "Low tide at six", "font_size": 14.0, "color": "#e32222", "author": "ada" }),
            ),
            (
                "comment_add",
                json!({ "doc": 1, "page": 1, "type": "textbox", "rect": [72.0, 200.0, 300.0, 230.0], "contents": "Pier closed", "author": "ada" }),
            ),
        ],
    );
    same(&server_bytes, &core_bytes);
}

#[test]
fn eraser_deletes_as_the_server_deletes() {
    // A file with two comments saved; the eraser takes the first away in
    // a second visit, as comment_delete by page and index.
    let bytes = corpus::text(1);
    let mut first = core(&bytes);
    first.add_ink(0, &[vec![[10.0, 10.0], [20.0, 20.0]]], CommentStyle::default(), "", "ada").unwrap();
    first.add_note(0, [72.0, 72.0], "Keep", None, "ada").unwrap();
    let with_two = first.save().unwrap().bytes.to_vec();
    let mut pdf = core(&with_two);
    let ink = pdf.comments().into_iter().find(|c| c.kind == "Ink").unwrap();
    pdf.delete_comment(0, ink.index).unwrap();
    let core_bytes = pdf.save().unwrap().bytes;
    let server_bytes =
        server(&with_two, &[("comment_delete", json!({ "doc": 1, "page": 1, "index": ink.index + 1 }))]);
    same(&server_bytes, &core_bytes);
}

/// Keeps a search's hits.
#[derive(Default)]
struct Collect(Vec<hearth_core_pdf::Hit>);
impl hearth_core_pdf::SearchSink for Collect {
    fn hit(&mut self, hit: hearth_core_pdf::Hit) -> bool {
        self.0.push(hit);
        true
    }
    fn page_done(&mut self, _page: u32) -> bool {
        true
    }
}
