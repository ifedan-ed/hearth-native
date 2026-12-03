//! The PDF interface as an app uses it: open the copy, search with a
//! listener, highlight a hit, fill a form, save in place, read back; and
//! the refusals as the app sees them.

use super::*;
use hearth_core_pdf::corpus;

/// A listener that keeps every hit.
#[derive(Default)]
struct Kept(Mutex<Vec<PdfHit>>);
impl PdfSearchSink for Kept {
    fn hit(&self, hit: PdfHit) -> bool {
        self.0.lock().unwrap().push(hit);
        true
    }
    fn page_done(&self, _page: u32) -> bool {
        true
    }
}

/// `bytes` written as a file in a fresh folder, as the core's copy.
fn copy(bytes: Vec<u8>) -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Harbour.pdf");
    std::fs::write(&path, bytes).unwrap();
    (dir, path.display().to_string())
}

const PLAIN: PdfCommentStyle = PdfCommentStyle { color: None, opacity: None, width: None };

#[test]
fn search_highlight_save_read_back() {
    let (_dir, path) = copy(corpus::text(9));
    let doc = PdfDocument::open(path.clone(), None).unwrap();
    assert_eq!(doc.page_count(), 9);
    assert_eq!(doc.page_sizes()[0], PdfPageSize { width: 612.0, height: 792.0, rotation: 0 });
    let kept = Arc::new(Kept::default());
    let done =
        doc.search(corpus::RARE.into(), PdfSearchOptions { case_sensitive: false, whole_words: true }, kept.clone());
    assert_eq!((done.hits, done.pages, done.stopped), (2, 9, false));
    let hit = kept.0.lock().unwrap()[1].clone();
    assert_eq!(hit.page, 7);
    assert_eq!(doc.text_of(7, hit.glyphs).unwrap(), "lighthouse");
    let id = doc.add_markup(7, PdfMarkup::Highlight, hit.quads.clone(), PLAIN, String::new(), "ada".into()).unwrap();
    let saved = doc.save_to(path.clone()).unwrap();
    assert!(saved.incremental);
    assert_eq!(saved.size, std::fs::metadata(&path).unwrap().len());
    let again = PdfDocument::open(path, None).unwrap();
    let comments = again.comments();
    assert_eq!(comments.len(), 1);
    assert_eq!(
        (comments[0].page, comments[0].kind.as_str(), comments[0].id.as_deref()),
        (7, "Highlight", Some(id.as_str()))
    );
}

#[test]
fn forms_and_refusals_as_the_app_sees_them() {
    let (_dir, path) = copy(corpus::form());
    let doc = PdfDocument::open(path.clone(), None).unwrap();
    let fields = doc.form_fields();
    assert_eq!(
        fields.iter().map(|f| f.kind).collect::<Vec<_>>(),
        [PdfFieldKind::Text, PdfFieldKind::CheckBox, PdfFieldKind::Radio, PdfFieldKind::Combo]
    );
    doc.fill(vec![PdfFieldValue { name: "name".into(), input: PdfFieldInput::Text { text: "Ada".into() } }]).unwrap();
    assert_eq!(
        doc.fill(vec![PdfFieldValue { name: "nobody".into(), input: PdfFieldInput::Check { on: true } }]),
        Err(PdfError::NoSuchField { field: "nobody".into() })
    );
    assert!(matches!(
        doc.add_ink(4, vec![vec![PdfPoint { x: 1.0, y: 1.0 }]], PLAIN, String::new(), "a".into()),
        Err(PdfError::NoSuchPage { page: 4, count: 1 })
    ));
    doc.save_to(path.clone()).unwrap();
    assert_eq!(PdfDocument::open(path, None).unwrap().form_fields()[0].value, ["Ada"]);

    let (_d, signed) = copy(corpus::signed());
    let doc = PdfDocument::open(signed, None).unwrap();
    assert_eq!(doc.add_note(0, PdfPoint { x: 9.0, y: 9.0 }, "x".into(), None, "a".into()), Err(PdfError::Signed));
    let (_d, junk) = copy(b"not a pdf".to_vec());
    assert!(matches!(PdfDocument::open(junk, None), Err(PdfError::Unreadable { .. })));
}
