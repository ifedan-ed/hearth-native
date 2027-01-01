//! The crate's own tests, on the generated corpus (corpus.rs). That the
//! edits are the server's byte for byte is core/pdf-parity's to prove;
//! these prove what the apps rely on: reading, finding, adding, filling,
//! refusing, saving.

use super::*;
use crate::text::SearchDone;

/// A pinned clock: 2026-12-02 12:00:00 UTC.
fn noon() -> i64 {
    1_796_212_800
}

fn open(bytes: Vec<u8>) -> Pdf {
    Pdf::from_bytes(bytes, None, Clock::fixed(noon)).expect("the generated PDF opens")
}

/// Collects a search's hits; stops after `limit` hits when given.
#[derive(Default)]
struct Hits {
    hits: Vec<Hit>,
    pages: Vec<u32>,
    limit: Option<usize>,
}

impl SearchSink for Hits {
    fn hit(&mut self, hit: Hit) -> bool {
        self.hits.push(hit);
        self.limit.is_none_or(|l| self.hits.len() < l)
    }
    fn page_done(&mut self, page: u32) -> bool {
        self.pages.push(page);
        true
    }
}

fn search(pdf: &Pdf, q: &str, sink: &mut Hits) -> SearchDone {
    pdf.searcher().run(q, SearchOptions::default(), sink)
}

#[test]
fn pages_and_their_sizes() {
    let pdf = open(corpus::text(3));
    assert_eq!(pdf.page_count(), 3);
    assert_eq!(pdf.page_sizes(), vec![PageSize { width: 612.0, height: 792.0, rotation: 0 }; 3]);
    let turned = open(corpus::text_with(1, 90));
    assert_eq!(turned.page_sizes(), vec![PageSize { width: 792.0, height: 612.0, rotation: 90 }]);
}

#[test]
fn text_with_positions() {
    let pdf = open(corpus::text(2));
    let text = pdf.page_text(1).unwrap();
    let all: String =
        text.glyphs.iter().map(|g| if g.space_before { format!(" {}", g.text) } else { g.text.clone() }).collect();
    assert!(all.starts_with("Page 2, line 1."), "{all:.40}");
    // The first line is near the top of the page (view space, y down).
    let first = &text.glyphs[0];
    assert!(first.rect[1] > 30.0 && first.rect[3] < 70.0, "{:?}", first.rect);
    assert!(text.glyphs.iter().all(|g| g.rect[0] >= 0.0 && g.rect[2] <= 612.0));
    assert_eq!(pdf.text_of(1, 0, 15).unwrap(), "Page 2, line 1.");
    assert!(matches!(pdf.page_text(2), Err(PdfError::NoSuchPage { page: 2, count: 2 })));
}

#[test]
fn search_hands_out_hits_in_page_order() {
    let pdf = open(corpus::text(30));
    let mut sink = Hits::default();
    let done = search(&pdf, "WIND, TIDE", &mut sink);
    assert_eq!(done, SearchDone { hits: 30, pages: 30, stopped: false, unreadable: vec![] });
    assert_eq!(sink.hits.iter().map(|h| h.page).collect::<Vec<_>>(), (0..30).collect::<Vec<_>>());
    assert_eq!(sink.pages, (0..30).collect::<Vec<_>>());
    let hit = &sink.hits[0];
    assert_eq!(pdf.text_of(0, hit.start, hit.end).unwrap(), "wind, tide");
    assert_eq!(hit.quads.len(), 1);
    assert!(hit.context.contains("harbour office lists wind, tide"), "{}", hit.context);

    let mut rare = Hits::default();
    search(&pdf, corpus::RARE, &mut rare);
    assert_eq!(rare.hits.iter().map(|h| h.page).collect::<Vec<_>>(), vec![0, 7, 14, 21, 28]);
}

#[test]
fn a_hits_context_is_whole_words_of_its_own_line() {
    // The line before "The harbour office lists ..." ends "Page 1, line 5.
    // Notes on rope, sails and buoys."; forty characters back from the hit
    // used to start mid-word in it ("e 5. Notes on rope, sails and buoys.").
    let pdf = open(corpus::text(1));
    let mut sink = Hits::default();
    search(&pdf, "harbour office", &mut sink);
    let hit = &sink.hits[0];
    assert!(hit.context.starts_with("The harbour office lists wind"), "{}", hit.context);
    // Cut on the right at a word's end, still on the hit's line.
    let mut far = Hits::default();
    search(&pdf, "The harbour", &mut far);
    let c = &far.hits[0].context;
    let line = corpus::LINE;
    assert!(line.starts_with(c.as_str()), "{c}");
    assert!(line[c.len()..].is_empty() || line[c.len()..].starts_with(' '), "cut mid-word: {c}");
}

#[test]
fn search_stops_when_told() {
    let pdf = open(corpus::text(40));
    let mut sink = Hits { limit: Some(2), ..Hits::default() };
    let done = search(&pdf, "harbour", &mut sink);
    assert!(done.stopped);
    assert_eq!(sink.hits.len(), 2);
    assert_eq!(done.pages, 1, "stopped on the second page, before it was done");
    let mut none = Hits::default();
    assert_eq!(search(&pdf, "  ", &mut none), SearchDone { hits: 0, pages: 0, stopped: false, unreadable: vec![] });
}

#[test]
fn selections_as_quads_and_reader_marks() {
    let pdf = open(corpus::text(1));
    let (start, end) = pdf.word_at(0, pdf.glyph_at(0, 80.0, 52.0).unwrap().unwrap()).unwrap().unwrap();
    assert_eq!(pdf.text_of(0, start, end).unwrap(), "Page");
    let quads = pdf.selection_quads(0, start, end).unwrap();
    assert_eq!(quads.len(), 1);
    let q = quads[0];
    assert!(q[0] < q[2] && q[1] < q[5], "top-left, top-right, bottom-left: {q:?}");
    let marks = pdf.mark_rects(0, start, end).unwrap();
    let m = marks[0];
    assert!((m[0] - q[0] / 612.0).abs() < 1e-4 && (m[3] - q[7] / 792.0).abs() < 1e-4, "{m:?} {q:?}");
    assert!(matches!(pdf.selection_quads(0, 5, 5), Err(PdfError::Invalid(_))));
}

#[test]
fn highlight_found_text_save_and_read_back() {
    let mut pdf = open(corpus::text(2));
    let before = pdf.saved.clone();
    let mut sink = Hits::default();
    search(&pdf, "visibility", &mut sink);
    let hit = sink.hits.remove(1);
    let style = CommentStyle { color: Some([0x2e, 0x9e, 0x5c]), ..CommentStyle::default() };
    let id = pdf.add_markup(hit.page, Markup::Highlight, &hit.quads, style, "check", "ada").unwrap();
    assert!(pdf.is_modified());
    let saved = pdf.save().unwrap();
    assert!(saved.incremental && saved.bytes.starts_with(&before), "an incremental update keeps the old bytes");
    assert!(!pdf.is_modified());

    let again = open(saved.bytes.to_vec());
    let comments = again.comments();
    assert_eq!(comments.len(), 1);
    let c = &comments[0];
    assert_eq!(
        (c.page, c.kind.as_str(), c.id.as_deref(), c.author.as_deref(), c.contents.as_deref()),
        (1, "Highlight", Some(id.as_str()), Some("ada"), Some("check"))
    );
    assert_eq!(c.modified.as_deref(), Some("D:20261202120000Z"));
    // Where the hit was.
    assert!(
        (c.rect[0] - hit.quads[0][0]).abs() < 1.0 && (c.rect[1] - hit.quads[0][1]).abs() < 1.0,
        "{:?} {:?}",
        c.rect,
        hit.quads
    );
    let [r, g, b] = c.color.unwrap();
    assert!((r - 46.0 / 255.0).abs() < 1e-3 && (g - 158.0 / 255.0).abs() < 1e-3 && (b - 92.0 / 255.0).abs() < 1e-3);
}

#[test]
fn ink_underline_and_note() {
    let mut pdf = open(corpus::text_with(1, 90));
    let quads = pdf.selection_quads(0, 0, 4).unwrap();
    pdf.add_markup(0, Markup::Underline, &quads, CommentStyle::default(), "", "ada").unwrap();
    let strokes = vec![vec![[100.0, 100.0], [150.0, 120.0], [200.0, 100.0]], vec![[100.0, 200.0], [200.0, 200.0]]];
    pdf.add_ink(0, &strokes, CommentStyle { width: Some(3.0), ..CommentStyle::default() }, "", "ada").unwrap();
    pdf.add_note(0, [300.0, 300.0], "Ask about the tide table", None, "ada").unwrap();
    let saved = pdf.save().unwrap();
    let comments = open(saved.bytes.to_vec()).comments();
    let mut kinds: Vec<&str> = comments.iter().map(|c| c.kind.as_str()).collect();
    kinds.sort_unstable();
    assert_eq!(kinds, ["Ink", "Text", "Underline"]);
    // The ink's box is where it was drawn, on the turned page too.
    let ink = comments.iter().find(|c| c.kind == "Ink").unwrap();
    assert!(ink.rect[0] < 101.0 && ink.rect[2] > 199.0 && ink.rect[1] < 101.0 && ink.rect[3] > 199.0, "{:?}", ink.rect);
}

#[test]
fn printed_boxes_take_one_erasable_mark_each_even_on_a_turned_page() {
    let mut pdf = open(corpus::text_with(1, 90));
    let size = pdf.page_sizes()[0];
    assert!(matches!(pdf.mark_box(0, [f64::NAN, 1.0], FormMark::Tick, "ada"), Err(PdfError::Invalid(_))));
    assert!(!pdf.is_modified());
    pdf.mark_box(0, [0.0, 0.0], FormMark::Tick, "ada").unwrap();
    pdf.mark_box(0, [123.0, 300.0], FormMark::Cross, "ada").unwrap();
    pdf.mark_box(0, [size.width, size.height], FormMark::Dot, "ada").unwrap();
    assert!(pdf.undo());
    assert_eq!(pdf.comments().len(), 2);
    assert!(pdf.redo());
    let mut again = open(pdf.save().unwrap().bytes.to_vec());
    assert_eq!(again.comments().len(), 3);
    for at in [[6.0, 6.0], [123.0, 300.0], [size.width - 6.0, size.height - 6.0]] {
        let mark = again.comment_at(0, at, 0.0).unwrap();
        assert_eq!(mark.kind, "Stamp");
        assert_eq!(mark.color, Some([0.0; 3]));
        assert_eq!(mark.author.as_deref(), Some("ada"));
        let [x0, y0, x1, y1] = mark.rect;
        assert!(((x0 + x1) / 2.0 - at[0]).abs() < 0.2 && ((y0 + y1) / 2.0 - at[1]).abs() < 0.2);
        again.delete_comment(0, mark.index).unwrap();
    }
    assert!(again.comments().is_empty());
}

#[test]
fn android_draws_only_the_requested_marked_page_and_keeps_real_edits() {
    let bytes = corpus::text_with(3, 90);
    let mut pdf = open(bytes.clone());
    assert!(pdf.annotated_page(1).unwrap().is_none());
    pdf.mark_box(1, [80.0, 100.0], FormMark::Tick, "ada").unwrap();
    assert!(pdf.annotated_page(0).unwrap().is_none());
    let before = pdf.shown_bytes().unwrap();
    let preview = open(pdf.annotated_page(1).unwrap().unwrap());
    assert_eq!(preview.page_sizes(), vec![pdf.page_sizes()[1]]);
    assert!(preview.comments().is_empty());
    assert_eq!(pdf.shown_bytes().unwrap(), before);
    assert!(pdf.undo());
    assert!(pdf.annotated_page(1).unwrap().is_none());
    assert_eq!(pdf.shown_bytes().unwrap().as_slice(), bytes);
    assert!(pdf.redo());
    let saved = open(pdf.save().unwrap().bytes.to_vec());
    assert_eq!(saved.page_count(), 3);
    assert_eq!(saved.comments()[0].kind, "Stamp");
    assert!(saved.annotated_page(1).unwrap().is_some());
}

#[test]
fn android_keeps_the_form_widgets_when_drawing_a_marked_page() {
    let mut pdf = open(corpus::form());
    assert!(pdf.annotated_page(0).unwrap().is_none());
    pdf.mark_box(0, [80.0, 20.0], FormMark::Cross, "ada").unwrap();
    let preview = open(pdf.annotated_page(0).unwrap().unwrap());
    assert_eq!(preview.form_fields(), pdf.form_fields());
    assert_eq!(pdf.comments().len(), 1);
}

#[test]
fn a_tick_on_a_checkbox_changes_the_value_without_covering_the_widget() {
    let mut pdf = open(corpus::form());
    let [x, y, x1, y1] = pdf.form_fields()[1].widgets[0].rect;
    let at = [(x + x1) / 2.0, (y + y1) / 2.0];
    pdf.mark_box(0, at, FormMark::Tick, "ada").unwrap();
    let mut again = open(pdf.save().unwrap().bytes.to_vec());
    assert!(again.form_fields()[1].value.first().is_some_and(|v| v != "Off"));
    again.mark_box(0, at, FormMark::Tick, "ada").unwrap();
    assert!(again.form_fields()[1].value.first().is_none_or(|v| v == "Off"));
    assert!(again.comments().is_empty());
    assert_eq!(open(corpus::signed()).mark_box(0, at, FormMark::Dot, "ada"), Err(PdfError::Signed));
}

#[test]
fn edits_refused_leave_the_document_alone() {
    let mut pdf = open(corpus::text(1));
    let style = CommentStyle::default();
    assert!(matches!(pdf.add_ink(0, &[], style, "", "a"), Err(PdfError::Invalid(_))));
    assert!(matches!(pdf.add_ink(0, &[vec![]], style, "", "a"), Err(PdfError::Invalid(_))));
    assert!(matches!(pdf.add_ink(0, &[vec![[f64::NAN, 1.0]]], style, "", "a"), Err(PdfError::Invalid(_))));
    assert!(matches!(pdf.add_note(0, [1.0, 1.0], "  ", None, "a"), Err(PdfError::Invalid(_))));
    assert!(matches!(pdf.add_note(3, [1.0, 1.0], "x", None, "a"), Err(PdfError::NoSuchPage { page: 3, count: 1 })));
    assert!(matches!(pdf.add_markup(0, Markup::Highlight, &[], style, "", "a"), Err(PdfError::Invalid(_))));
    assert!(!pdf.is_modified());
    let saved = pdf.save().unwrap();
    assert_eq!(saved.bytes.as_slice(), corpus::text(1).as_slice(), "nothing changed, nothing written");
}

#[test]
fn signed_pdfs_wait_for_agreement() {
    let mut pdf = open(corpus::signed());
    assert!(pdf.is_signed());
    assert_eq!(pdf.add_note(0, [100.0, 100.0], "x", None, "a"), Err(PdfError::Signed));
    pdf.agree_signatures_may_break();
    pdf.add_note(0, [100.0, 100.0], "x", None, "a").unwrap();
    let saved = pdf.save().unwrap();
    assert!(saved.incremental, "the signed revision stays as it was");
    assert!(!open(corpus::text(1)).is_signed());
}

#[test]
fn form_fields_read_and_filled() {
    let mut pdf = open(corpus::form());
    let fields = pdf.form_fields();
    let kinds: Vec<(&str, FieldKind)> = fields.iter().map(|f| (f.name.as_str(), f.kind)).collect();
    assert_eq!(
        kinds,
        [
            ("name", FieldKind::Text),
            ("agree", FieldKind::CheckBox),
            ("size", FieldKind::Radio),
            ("colour", FieldKind::Combo)
        ]
    );
    let size = &fields[2];
    assert_eq!(size.widgets.len(), 2);
    assert!(size.widgets.iter().all(|w| w.page == 0 && w.rect[1] < w.rect[3]));
    assert_eq!(fields[3].options.iter().map(|o| o.export.as_str()).collect::<Vec<_>>(), ["Red", "Green", "Blue"]);
    assert!(fields.iter().all(|f| !f.needs_scripts));

    pdf.fill(&[
        ("name".into(), FieldInput::Text("Ada Lovelace".into())),
        ("agree".into(), FieldInput::Check(true)),
        ("size".into(), FieldInput::Radio(Some("large".into()))),
        ("colour".into(), FieldInput::Choice(vec!["Green".into()])),
    ])
    .unwrap();
    let saved = pdf.save().unwrap();
    assert!(saved.incremental);
    let again = open(saved.bytes.to_vec());
    let values: Vec<(String, Vec<String>)> = again.form_fields().into_iter().map(|f| (f.name, f.value)).collect();
    assert_eq!(values[0].1, ["Ada Lovelace"]);
    assert_eq!(values[1].1.len(), 1, "ticked: {values:?}");
    assert_eq!(values[3].1, ["Green"]);
    let large = again.form_fields()[2].widgets[1].on_state.clone().unwrap();
    assert_eq!(values[2].1, [large]);
    // The filled values are part of the page's text now.
    let text: String = again.page_text(0).unwrap().glyphs.iter().map(|g| g.text.as_str()).collect();
    assert!(text.contains("Ada Lovelace"), "{text}");
}

#[test]
fn fills_refused_as_one() {
    let mut pdf = open(corpus::form());
    let bad =
        pdf.fill(&[("name".into(), FieldInput::Text("x".into())), ("agree".into(), FieldInput::Text("yes".into()))]);
    assert!(matches!(bad, Err(PdfError::BadValue { ref field, .. }) if field == "agree"), "{bad:?}");
    assert!(!pdf.is_modified(), "the first value was not kept either");
    assert_eq!(
        pdf.fill(&[("nobody".into(), FieldInput::Text("x".into()))]),
        Err(PdfError::NoSuchField("nobody".into()))
    );
    assert!(matches!(
        pdf.fill(&[("colour".into(), FieldInput::Choice(vec!["Purple".into()]))]),
        Err(PdfError::BadValue { .. })
    ));
    assert!(matches!(pdf.fill(&[]), Err(PdfError::Invalid(_))));
    let twice = [("name".into(), FieldInput::Text("a".into())), ("name".into(), FieldInput::Text("b".into()))];
    assert!(matches!(pdf.fill(&twice), Err(PdfError::Invalid(_))));

    let mut scripted = open(corpus::scripted_form());
    assert!(scripted.form_fields()[0].needs_scripts);
    assert_eq!(
        scripted.fill(&[("total".into(), FieldInput::Text("4".into()))]),
        Err(PdfError::NeedsScripts("total".into()))
    );
}

#[test]
fn saved_to_a_file_in_place() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Harbour notes.pdf");
    std::fs::write(&path, corpus::text(1)).unwrap();
    let mut pdf = Pdf::open(&path, None).unwrap();
    pdf.add_note(0, [72.0, 72.0], "Low tide at six", None, "ada").unwrap();
    let saved = pdf.save_to(&path).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), *saved.bytes);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1, "no part file left");
    assert_eq!(Pdf::open(&path, None).unwrap().comments().len(), 1);
}

#[test]
fn files_that_are_not_pdfs() {
    assert!(matches!(Pdf::from_bytes(b"hello".to_vec(), None, Clock::system()), Err(PdfError::Unreadable(_))));
    let missing = Pdf::open(std::path::Path::new("/nonexistent/x.pdf"), None);
    assert!(matches!(missing, Err(PdfError::Io(_))));
}

#[test]
fn outline_flattened_with_places() {
    let pdf = open(corpus::outlined());
    let got: Vec<_> = pdf.outline().iter().map(|e| (e.title.as_str(), e.depth, e.page, e.top)).collect();
    assert_eq!(
        got,
        vec![("Harbour", 0, Some(0), Some(92.0)), ("Tides", 1, Some(1), Some(392.0)), ("Charts", 0, None, None)]
    );
    assert!(open(corpus::text(1)).outline().is_empty());
}

#[test]
fn links_with_their_places() {
    let pdf = open(corpus::linked());
    let one = pdf.links_on(0);
    let got: Vec<_> = one.iter().map(|l| (l.rect, l.go.clone())).collect();
    assert_eq!(
        got,
        vec![
            ([72.0, 78.0, 300.0, 92.0], LinkGo::Page { page: 1, top: Some(92.0) }),
            ([72.0, 98.0, 300.0, 112.0], LinkGo::Page { page: 1, top: Some(0.0) }),
            ([72.0, 118.0, 300.0, 132.0], LinkGo::Web("https://example.com/hearth".into())),
        ]
    );
    assert_eq!(pdf.links_on(1).len(), 1);
    assert_eq!(pdf.links_on(1)[0].go, LinkGo::Page { page: 0, top: Some(0.0) });
    assert!(pdf.links_on(2).is_empty());
    assert!(open(corpus::text(1)).links_on(0).is_empty());
}

#[test]
fn shapes_text_boxes_and_the_eraser() {
    let mut pdf = open(corpus::text(1));
    let style = CommentStyle::default();
    pdf.add_shape(0, DrawnShape::Rectangle([100.0, 100.0, 200.0, 150.0]), style, "", "ada").unwrap();
    pdf.add_shape(0, DrawnShape::Oval([300.0, 300.0, 350.0, 340.0]), style, "", "ada").unwrap();
    pdf.add_shape(0, DrawnShape::Arrow { from: [50.0, 500.0], to: [150.0, 520.0] }, style, "", "ada").unwrap();
    pdf.add_shape(0, DrawnShape::Line { from: [50.0, 600.0], to: [150.0, 600.0] }, style, "", "ada").unwrap();
    pdf.add_text_box(0, [400.0, 100.0, 550.0, 130.0], "Low tide at six", None, style, "ada").unwrap();
    // (Listed in the engine's order, which is not the order of adding.)
    let kinds = |pdf: &Pdf| {
        let mut k: Vec<_> = pdf.comments().iter().map(|c| c.kind.clone()).collect();
        k.sort();
        k
    };
    assert_eq!(kinds(&pdf), ["Circle", "FreeText", "Line", "Line", "Square"]);
    // The box stays where it was drawn (view space in, view space out).
    let square = pdf.comments().into_iter().find(|c| c.kind == "Square").unwrap();
    assert!((square.rect[0] - 100.0).abs() < 2.0 && (square.rect[3] - 150.0).abs() < 2.0, "{:?}", square.rect);
    // The eraser: the comment under the point, then deleted.
    let hit = pdf.comment_at(0, [320.0, 320.0], 4.0).expect("the oval is under the point");
    assert_eq!(hit.kind, "Circle");
    assert!(pdf.comment_at(0, [10.0, 10.0], 4.0).is_none());
    pdf.delete_comment(0, hit.index).unwrap();
    assert_eq!(kinds(&pdf), ["FreeText", "Line", "Line", "Square"]);
    assert!(matches!(pdf.add_text_box(0, [0.0, 0.0, 9.0, 9.0], " ", None, style, "a"), Err(PdfError::Invalid(_))));
    // Saved and opened again, the comments are in the file.
    let saved = pdf.save().unwrap();
    assert_eq!(open(saved.bytes.to_vec()).comments().len(), 4);
}

#[test]
fn undo_and_redo_until_saved() {
    let mut pdf = open(corpus::form());
    assert!(!pdf.can_undo() && !pdf.undo());
    pdf.add_ink(0, &[vec![[10.0, 10.0], [20.0, 20.0]]], CommentStyle::default(), "", "ada").unwrap();
    pdf.fill(&[("name".into(), FieldInput::Text("Ada".into()))]).unwrap();
    assert!(pdf.is_modified() && pdf.can_undo());
    assert!(pdf.undo());
    assert_eq!(pdf.form_fields().iter().find(|f| f.name == "name").unwrap().value, Vec::<String>::new());
    assert_eq!(pdf.comments().len(), 1);
    assert!(pdf.undo());
    assert!(pdf.comments().is_empty() && !pdf.is_modified() && pdf.can_redo());
    assert!(pdf.redo());
    assert_eq!(pdf.comments().len(), 1);
    // A new edit ends what can be redone.
    pdf.add_note(0, [72.0, 72.0], "Tide", None, "ada").unwrap();
    assert!(!pdf.can_redo());
    // A refused edit leaves no step behind.
    let steps_before = pdf.can_undo();
    assert!(pdf.fill(&[("nobody".into(), FieldInput::Check(true))]).is_err());
    assert_eq!(pdf.can_undo(), steps_before);
    pdf.save().unwrap();
    assert!(!pdf.can_undo() && !pdf.can_redo());
}

#[test]
fn the_sample_has_pages_an_outline_and_a_form() {
    let pdf = open(corpus::sample());
    assert_eq!(pdf.page_count(), 2);
    assert_eq!(pdf.outline().len(), 3);
    let names: Vec<_> = pdf.form_fields().into_iter().map(|f| f.name).collect();
    assert_eq!(names, ["name", "agree", "size", "colour"]);
}

#[test]
fn shown_bytes_carry_the_edits_without_saving() {
    let bytes = corpus::text(1);
    let mut pdf = open(bytes.clone());
    assert_eq!(*pdf.shown_bytes().unwrap(), bytes, "nothing changed: the file as it is");
    pdf.add_note(0, [72.0, 72.0], "Tide", None, "ada").unwrap();
    let shown = pdf.shown_bytes().unwrap();
    assert!(shown.starts_with(&bytes) && shown.len() > bytes.len());
    assert_eq!(open(shown.to_vec()).comments().len(), 1);
    // Still an edit to undo and to save.
    assert!(pdf.can_undo() && pdf.is_modified());
    assert!(pdf.undo());
    assert_eq!(*pdf.shown_bytes().unwrap(), bytes);
}

#[test]
fn a_locked_form_is_filled_and_signed_in_its_fields_only() {
    let locked = Allows { fill: true, annotate: true, modify: false };
    let mut pdf = open(corpus::locked_form());
    assert_eq!(pdf.allows(), locked);

    // Its one signature field, found under a tap and near it.
    let fields = pdf.signature_fields();
    assert_eq!(fields.len(), 1, "{fields:?}");
    let field = &fields[0];
    assert_eq!((field.name.as_str(), field.page), ("signature", 0));
    let r = field.rect;
    assert!(r[1] < r[3] && r[3] > 600.0, "view space, near the foot of the page: {r:?}");
    let middle = [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0];
    let near = |at: [f64; 2]| pdf.signature_field_near(0, at).map(|f| f.name);
    assert_eq!(near(middle), Some("signature".into()));
    assert_eq!(near([r[2] + FIELD_REACH - 1.0, middle[1]]), Some("signature".into()), "near enough");
    assert_eq!(near([r[2] + FIELD_REACH + 1.0, middle[1]]), None, "too far");
    assert_eq!(near([300.0, 100.0]), None, "the top of the page");
    assert_eq!(pdf.signature_field_near(1, middle), None, "no such page");

    // What its settings allow, said before any work.
    assert_eq!(pdf.sign_refusal(true, SignKind::Picture), None);
    let elsewhere = Some("This form only allows signing in its signature boxes");
    assert_eq!(pdf.sign_refusal(false, SignKind::Picture), elsewhere);
    assert_eq!(pdf.sign_refusal(false, SignKind::Certificate), elsewhere);
    assert_eq!(pdf.sign_refusal(true, SignKind::Certificate), Some("This form's signature boxes take Picture only"));

    // Filled and commented as it allows, saved as an update appended to
    // it: still encrypted, with its flags and its key.
    pdf.fill(&[("name".into(), FieldInput::Text("Ada Lovelace".into()))]).unwrap();
    pdf.add_note(0, [72.0, 72.0], "Checked", None, "ada").unwrap();
    let saved = pdf.save().unwrap();
    assert!(saved.incremental, "appended to the file as it was");
    assert!(saved.bytes.windows(8).any(|w| w == b"/P -1052"), "the flags are kept");
    let again = open(saved.bytes.to_vec());
    assert_eq!(again.allows(), locked);
    assert_eq!(again.form_fields()[0].value, ["Ada Lovelace"]);
    assert_eq!(again.comments().len(), 1);
    assert_eq!(again.signature_fields().len(), 1, "still to sign");

    // Its permissions password opens it with nothing restricted.
    let owner = Pdf::from_bytes(saved.bytes.to_vec(), Some(corpus::LOCKED_OWNER), Clock::fixed(noon)).unwrap();
    assert_eq!(owner.allows(), Allows::ALL);
    assert_eq!(owner.sign_refusal(false, SignKind::Certificate), None);
}

#[test]
fn a_form_without_security_is_signed_anywhere() {
    let pdf = open(corpus::form());
    assert_eq!(pdf.allows(), Allows::ALL);
    assert!(pdf.signature_fields().is_empty());
    assert_eq!(pdf.signature_field_near(0, [100.0, 100.0]), None);
    for kind in [SignKind::Picture, SignKind::Certificate] {
        assert_eq!(pdf.sign_refusal(false, kind), None);
        assert_eq!(pdf.sign_refusal(true, kind), None);
    }
    // A signed signature field is no place to sign again.
    assert!(open(corpus::signed()).signature_fields().is_empty());
}
