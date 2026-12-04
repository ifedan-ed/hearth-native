//! The reader core's tests: the web's own test vectors for sentences and
//! progress (web/src/screens/reader/reader.test.ts), chapter text and
//! quotes, and the Library, a book, its place and read aloud against a
//! fake Hearth.

use crate::place::{EpubPlace, PdfPlace, Place, epub_percent, pdf_percent};
use crate::speech::sentences;
use crate::text::ChapterText;
use crate::{Aloud, Reader};
use hearth_core_api::{AppId, Client};
use hearth_core_store::Store;
use serde_json::json;
use std::sync::Arc;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

// --- The web's vectors (reader.test.ts) ---

#[test]
fn cuts_text_into_sentences_joining_short_ones_and_keeping_offsets_true() {
    let text = "  Call me Ishmael. Some years ago, never mind how long precisely, I thought I would sail about a little. Yes! No. And see the watery part of the world.";
    let out = sentences(text);
    let units: Vec<u16> = text.encode_utf16().collect();
    for p in &out {
        assert_eq!(String::from_utf16_lossy(&units[p.start..p.end]), p.text);
    }
    assert_eq!(
        out[0].text,
        "Call me Ishmael. Some years ago, never mind how long precisely, I thought I would sail about a little."
    );
    assert_eq!(out.last().unwrap().text, "Yes! No. And see the watery part of the world.");
}

#[test]
fn cuts_very_long_sentences_and_drops_pieces_without_words() {
    let long = format!("{}end. ... ", "word, ".repeat(300));
    let out = sentences(&long);
    assert!(out.len() > 2);
    for p in &out {
        assert!(p.text.encode_utf16().count() <= 700);
        assert!(p.text.chars().any(|c| c.is_alphanumeric()));
    }
}

#[test]
fn weighs_chapters_by_size() {
    let at = |chapter, at| EpubPlace { chapter, at, offset: None };
    assert_eq!(epub_percent(&[100, 300], &at(0, 0.0)), 0.0);
    assert_eq!(epub_percent(&[100, 300], &at(1, 0.0)), 25.0);
    assert_eq!(epub_percent(&[100, 300], &at(1, 1.0)), 100.0);
    assert!((pdf_percent(10, &PdfPlace { page: 6, at: 0.5 }) - 55.0).abs() < 1e-9);
}

// --- Beyond the web's vectors ---

#[test]
fn offsets_are_utf16_units_as_the_web_counts_them() {
    // An emoji is two units in JavaScript: the second sentence starts
    // after it, counted so.
    let text = "A smile \u{1F600} was all it took that day. Then the rain came down on all of us at once.";
    let out = sentences(text);
    assert_eq!(out.len(), 2);
    let second = text.find("Then").unwrap();
    assert_eq!(out[1].start, text[..second].encode_utf16().count());
    assert_eq!(out[1].start, second - 2, "four UTF-8 bytes, two UTF-16 units");
}

#[test]
fn chapter_text_is_the_text_nodes_in_order() {
    let html = "<h1 id=\"r-c1\">One</h1><p>It was a <em>dark</em> night.</p><p>Tom &amp; Jo said &#39;hi&#39; &lt;3</p><br><img src=\"x\" alt=\"no\"><pre>\nkept</pre><!-- gone -->";
    let t = ChapterText::from_html(html);
    assert_eq!(t.text(), "OneIt was a dark night.Tom & Jo said 'hi' <3kept");
}

#[test]
fn quotes_carry_their_surroundings_and_are_found_again() {
    let t = ChapterText::from_text("The cat sat. The dog ran. The cat sat again, by the door.");
    let second = t.text().rfind("The cat sat").unwrap();
    let q = t.quote(second, second + 11);
    assert_eq!(q.highlight, "The cat sat");
    assert!(q.before.ends_with("The dog ran. "));
    // The same words twice: the quote's before tells them apart, and
    // without it the place nearest the hint wins.
    assert_eq!(t.locate(&q.before, &q.highlight, 0), Some(second));
    assert_eq!(t.locate("", "The cat sat", 0), Some(0));
    assert_eq!(t.locate("", "The cat sat", 50), Some(second));
    // A page that breaks lines differently still finds the words.
    assert_eq!(t.locate("", "The   dog\nran.", 0), Some(13));
    assert_eq!(t.locate("", "nowhere", 0), None);
}

#[test]
fn places_read_and_write_hearths_shapes() {
    let p = Place::from_json(&json!({"chapter": 3, "at": 0.25, "offset": 120})).unwrap();
    assert_eq!(p, Place::Epub(EpubPlace { chapter: 3, at: 0.25, offset: Some(120) }));
    assert_eq!(p.to_json(), json!({"chapter": 3, "at": 0.25, "offset": 120}));
    assert_eq!(
        Place::from_json(&json!({"page": 2, "at": 0.5, "zoom": 1.5})),
        Some(Place::Pdf(PdfPlace { page: 2, at: 0.5 }))
    );
    assert_eq!(Place::from_json(&json!({})), None);
}

// --- Against a fake Hearth ---

fn api(s: &MockServer) -> Client {
    Client::new(&s.uri(), &AppId { platform: "ios".into(), build: 1 }).unwrap()
}

fn offline() -> Client {
    Client::new("http://127.0.0.1:9", &AppId { platform: "ios".into(), build: 1 }).unwrap()
}

fn node(id: i64, path: &str) -> serde_json::Value {
    json!({"id": id, "path": path, "name": path.rsplit('/').next().unwrap(), "isDir": false, "size": 10,
        "mtime": "2026-11-28T10:00:00Z", "etag": format!("e{id}"), "mime": "application/epub+zip", "permissions": 31})
}

const CH0: &str = "<h1>One</h1><p>The first chapter has a single long sentence in it for reading.</p>";
const CH2: &str = "<p>The last chapter opens here, after a page left out of the reading.</p><p>It ends with this.</p>";

async fn hearth() -> MockServer {
    let s = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/reader/library"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"items": [
            {"file": node(7, "/Books/Sea.epub"), "kind": "epub", "title": "Sea", "author": "Ann", "percent": 40.0,
             "openedAt": "2026-11-01T10:00:00Z", "readAt": "2026-11-20T10:00:00Z", "marks": 2, "shelves": [1]},
            {"file": node(8, "/Books/Done.epub"), "kind": "epub", "title": "Done", "percent": 100.0,
             "openedAt": "2026-11-01T10:00:00Z", "readAt": "2026-11-21T10:00:00Z", "marks": 0, "shelves": []},
            {"file": node(9, "/Books/New.pdf"), "kind": "pdf", "title": "New", "percent": 0.0,
             "openedAt": "2026-11-02T10:00:00Z", "readAt": "0001-01-01T00:00:00Z", "marks": 0, "shelves": []}
        ]})))
        .mount(&s)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v1/reader/library/shelves"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"shelves": [{"id": 1, "name": "Sea stories", "files": 1}]})),
        )
        .mount(&s)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/v1/reader/7/open"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "file": node(7, "/Books/Sea.epub"), "kind": "epub", "title": "Sea", "author": "Ann", "language": "en",
            "chapters": [{"title": "One", "weight": 100, "linear": true}, {"title": "Notes", "weight": 50, "linear": false},
                         {"title": "Two", "weight": 300, "linear": true}],
            "toc": [{"title": "One", "chapter": 0}, {"title": "Two", "chapter": 2}],
            "progress": {"position": {"chapter": 2, "at": 0.5}, "percent": 40.0, "openedAt": "2026-11-01T10:00:00Z"},
            "marks": [], "bookmarks": []
        })))
        .mount(&s)
        .await;
    for (n, html) in [(0, CH0), (1, "<p>Left out.</p>"), (2, CH2)] {
        Mock::given(method("GET"))
            .and(path(format!("/api/v1/reader/7/chapters/{n}")))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"index": n, "html": html})))
            .mount(&s)
            .await;
    }
    Mock::given(method("PUT"))
        .and(path("/api/v1/reader/7/progress"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"position": {}, "percent": 0, "openedAt": "2026-11-01T10:00:00Z"})),
        )
        .mount(&s)
        .await;
    s
}

#[tokio::test]
async fn the_shelf_comes_from_the_device_after_one_refresh() {
    let s = hearth().await;
    let store = Arc::new(Store::in_memory().unwrap());
    let r = Reader::new(store.clone());
    assert!(!r.listed().unwrap());
    assert!(r.refresh(&api(&s)).await.unwrap());
    assert!(!r.refresh(&api(&s)).await.unwrap(), "the same answer changes nothing");
    // Offline: the same shelf, from the store.
    let r = Reader::new(store.clone());
    assert!(r.listed().unwrap());
    let items = r.items().unwrap();
    assert_eq!(items.iter().map(|i| i.title.as_str()).collect::<Vec<_>>(), ["Sea", "Done", "New"]);
    assert_eq!(items[0].shelves, [1]);
    assert_eq!(items[2].read_at, 0, "Go's zero time is never read");
    // Continue reading: read and unfinished only.
    assert_eq!(r.continue_reading().unwrap().iter().map(|i| i.file_id).collect::<Vec<_>>(), [7]);
    assert_eq!(r.shelves().unwrap()[0].name, "Sea stories");
    // Files' machinery knows the shelf's files (covers, bytes).
    assert_eq!(store.listed_entry("/Books/Sea.epub").unwrap().unwrap().id, 7);
}

#[tokio::test]
async fn a_book_opens_from_the_device_and_keeps_its_place_offline() {
    let s = hearth().await;
    let store = Arc::new(Store::in_memory().unwrap());
    let r = Reader::new(store.clone());
    r.refresh(&api(&s)).await.unwrap();
    assert!(r.book_kept(7).unwrap().is_none());
    let book = r.open(&api(&s), 7).await.unwrap();
    assert_eq!(book.place, Some(Place::Epub(EpubPlace { chapter: 2, at: 0.5, offset: None })));
    // Linear chapters are the reading order's pages; the notes are not.
    assert_eq!((book.reading_index(0), book.reading_index(1), book.reading_index(2)), (Some(0), None, Some(1)));
    assert_eq!(book.chapter_of(1), Some(2));
    assert_eq!(book.next_linear(0), Some(2));

    // Offline: the kept book, a place saved with the words shown.
    r.chapter(&api(&s), &book, 2).await.unwrap();
    let percent = r.save_epub_place(&book, 2, 0.5, Some("It ends with this.")).unwrap();
    assert!((percent - (150.0 + 150.0) / 450.0 * 100.0).abs() < 1e-9);
    let kept = r.open(&offline(), 7).await.unwrap();
    let offset = "The last chapter opens here, after a page left out of the reading.".len();
    assert_eq!(kept.place, Some(Place::Epub(EpubPlace { chapter: 2, at: 0.5, offset: Some(offset as i64) })));
    assert!((r.items().unwrap()[0].percent - percent).abs() < 1e-9, "the shelf shows it at once");
    assert_eq!(store.reader_places_pending().unwrap().len(), 1);

    // Hearth answers again: the place goes to it first.
    r.refresh(&api(&s)).await.unwrap();
    assert!(store.reader_places_pending().unwrap().is_empty());
    let sent: Vec<Request> = s.received_requests().await.unwrap();
    let put = sent.iter().find(|q| q.method.as_str() == "PUT").unwrap();
    let body: serde_json::Value = serde_json::from_slice(&put.body).unwrap();
    assert_eq!(body["position"], json!({"chapter": 2, "at": 0.5, "offset": offset}));
}

#[tokio::test]
async fn read_aloud_starts_on_screen_and_goes_on_through_chapters() {
    let s = hearth().await;
    let r = Reader::new(Arc::new(Store::in_memory().unwrap()));
    let book = r.open(&api(&s), 7).await.unwrap();
    let mut run = Aloud::new(book);
    // The first character on screen is inside chapter 0's sentence: the
    // piece that holds it is read first.
    let first = run.start(&r, &api(&s), 0, 10).await.unwrap().unwrap();
    assert_eq!(first.text, "OneThe first chapter has a single long sentence in it for reading.");
    assert_eq!(first.quote.highlight, first.text);
    // Then chapter 2 (chapter 1 is not linear), its short last sentence
    // joined to nothing after it stays a piece of its own.
    let next = run.next(&r, &api(&s)).await.unwrap().unwrap();
    assert_eq!((next.chapter, next.start), (2, 0));
    assert_eq!(next.text, "The last chapter opens here, after a page left out of the reading.It ends with this.");
    assert_eq!(run.next(&r, &api(&s)).await.unwrap(), None, "the book ended");
    assert_eq!(run.previous().unwrap().chapter, 0);
}
