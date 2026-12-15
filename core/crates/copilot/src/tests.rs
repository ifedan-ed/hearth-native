//! The Copilot core against streams recorded from Hearth (tests/fixtures:
//! three turns of a temporary account on a live Hearth, the model's name
//! replaced): the streaming read, the live turn, the view, settling, the
//! cache; and the citation order on Hearth's own cases.

use super::*;
use crate::run::{Ask, Place, Question, Snapshot};
use crate::view::{Part, ResultKind, StepIcon, SummaryRow, turn_view};
use hearth_core_api::AppId;
use hearth_core_api::types::TurnEvent;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const FILES_SSE: &str = include_str!("../tests/fixtures/files.sse");
const WEB_SSE: &str = include_str!("../tests/fixtures/web.sse");
const PAGE_SSE: &str = include_str!("../tests/fixtures/page.sse");

fn fixture(name: &str) -> serde_json::Value {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name);
    serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap()
}

/// The events of a recorded stream, as Hearth wrote them.
fn events(sse: &str) -> Vec<TurnEvent> {
    sse.split("\n\n").filter_map(|b| b.strip_prefix("data: ")).map(|d| serde_json::from_str(d).unwrap()).collect()
}

fn setup(server: &MockServer) -> (Arc<Copilot>, Client, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::in_memory().unwrap());
    let api = Client::new(&server.uri(), &AppId { platform: "test".into(), build: 1 }).unwrap();
    (Arc::new(Copilot::new(store, dir.path().to_path_buf())), api, dir)
}

async fn stream(server: &MockServer, at: &str, sse: &str) {
    Mock::given(method("POST"))
        .and(path(at))
        .respond_with(
            ResponseTemplate::new(200).insert_header("Content-Type", "text/event-stream").set_body_string(sse),
        )
        .mount(server)
        .await;
}

async fn chat(server: &MockServer, id: i64, body: serde_json::Value) {
    Mock::given(method("GET"))
        .and(path(format!("/api/v1/copilot/chats/{id}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(server)
        .await;
}

/// Every snapshot until the run ends.
async fn drain(run: &Run) -> Vec<Snapshot> {
    let mut out = Vec::new();
    while let Some(s) = run.next().await {
        out.push(s);
    }
    out
}

/// A plain question going to `place`.
fn question(text: &str, place: Place) -> Question {
    Question { text: text.into(), model: String::new(), attachments: vec![], pictures: None, folder: 0, place }
}

fn send(text: &str) -> Ask {
    Ask::Send(question(text, Place::End { seen: 0 }))
}

#[test]
fn the_live_line_follows_the_steps_and_the_words_replace_it() {
    let evs = events(FILES_SSE);
    let mut live = turn::start_live(0, "When should the tomatoes go in?", None);
    let mut lines = Vec::new();
    for e in &evs {
        live.apply(e);
        let v = turn_view(&live.turn, &[], !live.done, "");
        if lines.last() != Some(&v.working) {
            lines.push(v.working.clone());
        }
    }
    assert_eq!(
        lines,
        vec![
            Some("Thinking".to_string()),
            Some("Searching files for garden plan".to_string()),
            Some("Reading Garden plan.txt".to_string()),
            None,
        ]
    );
}

#[test]
fn a_finished_turn_has_its_answer_its_citation_and_a_summary_without_failures() {
    let mut live = turn::start_live(0, "q", None);
    for e in events(FILES_SSE) {
        live.apply(&e);
    }
    let sources: Vec<_> = events(FILES_SSE).into_iter().filter_map(|e| e.source).collect();
    let v = turn_view(&live.turn, &sources, false, "");
    assert!(v.working.is_none());
    assert_eq!(v.run, 1021);
    let Part::Activity { line, .. } = &v.parts[0] else { panic!("{:?}", v.parts[0]) };
    assert_eq!(line, "Searched files, read a file");
    let Part::Answer { blocks, cited, .. } = &v.parts[1] else { panic!("{:?}", v.parts[1]) };
    assert_eq!(cited.len(), 1);
    assert_eq!(cited[0].title, "Garden plan.txt");
    assert_eq!(cited[0].show.as_deref(), Some("/files/id/4294983236"));
    assert!(blocks[0].spans.iter().any(|s| s.cite == 1));
    assert!(matches!(&v.summary[0], SummaryRow::Thought { first, .. } if first.starts_with("The person asks")));
    assert_eq!(
        v.summary[1],
        SummaryRow::Step {
            icon: StepIcon::Search,
            title: "Searched files".into(),
            subtitle: "Searching files for garden plan · 1 found".into(),
            running: false
        }
    );
    // A failed step is never in the Summary.
    let mut failed = live.clone();
    failed.apply(&serde_json::from_str(r#"{"type":"step","step":{"id":"x","tool":"web_search","label":"Searching the web","state":"failed","did":"searched the web"}}"#).unwrap());
    let v = turn_view(&failed.turn, &sources, false, "");
    assert!(!v.summary.iter().any(|r| matches!(r, SummaryRow::Step { title, .. } if title.contains("web"))));
}

#[test]
fn words_before_a_step_are_working_not_the_answer() {
    let mut live = turn::start_live(0, "q", None);
    for raw in [
        r#"{"type":"text","text":"I'll read the file first."}"#,
        r#"{"type":"step","step":{"id":"s1","tool":"read_file","label":"Reading a.txt","state":"running","did":"read a file"}}"#,
    ] {
        live.apply(&serde_json::from_str(raw).unwrap());
    }
    let v = turn_view(&live.turn, &[], true, "");
    assert!(!v.parts.iter().any(|p| matches!(p, Part::Answer { .. })));
    assert!(matches!(&v.summary[0], SummaryRow::Thought { first, .. } if first == "I'll read the file first."));
    assert_eq!(v.working.as_deref(), Some("Reading a.txt"));
}

#[test]
fn a_page_is_a_result_card_with_no_step_line_above_it() {
    let mut live = turn::start_live(0, "q", None);
    for e in events(PAGE_SSE) {
        live.apply(&e);
    }
    let v = turn_view(&live.turn, &[], false, "");
    let card = v
        .parts
        .iter()
        .find_map(|p| if let Part::Result(c) = p { Some(c.clone()) } else { None })
        .expect("a result card");
    assert_eq!(card.kind, ResultKind::Page);
    assert_eq!(card.key, "pgFixturePageKey000001");
    assert_eq!(card.title, "Click Counter");
    assert_eq!(card.path, "/Copilot/Click Counter.html");
    assert_eq!(card.file, 4294983238);
    // The making step is a row of the Summary, titled by what it did.
    assert!(
        v.summary
            .iter()
            .any(|r| matches!(r, SummaryRow::Step { title, icon: StepIcon::Picture, .. } if title == "Made a page"))
    );
}

#[tokio::test]
async fn a_question_streams_settles_and_is_kept_for_offline_reading() {
    let server = MockServer::start().await;
    stream(&server, "/api/v1/copilot/send", WEB_SSE).await;
    chat(&server, 995, fixture("chat-web.json")).await;
    let (cp, api, _dir) = setup(&server);
    let run = cp.start(&api, &Thread::default(), 0, send("Search the web: Rust 1.0?")).await.unwrap();
    let snaps = drain(&run).await;
    let last = snaps.last().unwrap();
    assert!(last.finished);
    assert_eq!(last.chat, 995);
    assert_eq!(last.sources.len(), 6);
    let settled = last.settled.clone().expect("the chat read again");
    assert_eq!(settled.turns.len(), 1);
    // One key from Hearth's naming of the question to the chat read again:
    // the apps draw the turn as one row throughout.
    let kept = turn_view(&settled.turns[0], &settled.sources, false, "").key;
    assert!(kept > 0);
    let keys: Vec<i64> = snaps.iter().map(|s| turn_view(&s.live.turn, &s.sources, !s.finished, "").key).collect();
    let named: Vec<i64> = keys.iter().copied().skip_while(|k| *k < 0).collect();
    assert!(!named.is_empty() && named.iter().all(|k| *k == kept), "{keys:?} against {kept}");
    // Kept: listed and readable with no network.
    assert_eq!(cp.chats(10, 0).unwrap()[0].id, 995);
    assert_eq!(cp.thread(995).unwrap().unwrap(), settled);
    let v = turn_view(&settled.turns[0], &settled.sources, false, "");
    let Part::Answer { cited, .. } = v.parts.iter().find(|p| matches!(p, Part::Answer { .. })).unwrap() else {
        unreachable!()
    };
    assert!(!cited.is_empty());
    assert_eq!(cited[0].n, 1);
}

#[tokio::test]
async fn a_refusal_before_the_stream_is_the_calls_error() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/copilot/send"))
        .respond_with(
            ResponseTemplate::new(409)
                .set_body_json(serde_json::json!({"status":409,"code":"busy","message":"An answer is being written"})),
        )
        .mount(&server)
        .await;
    let (cp, api, _dir) = setup(&server);
    let e = cp.start(&api, &Thread::default(), 0, send("Hi")).await.err().unwrap();
    assert!(matches!(e, Error::Api(ApiError::Api { status: 409, .. })), "{e:?}");
}

#[tokio::test]
async fn a_model_failure_is_shown_in_its_own_words() {
    let server = MockServer::start().await;
    let sse = "data: {\"type\":\"chat\",\"chat\":{\"id\":7,\"title\":\"Hi\",\"pinned\":false,\"archived\":false,\"createdAt\":\"2026-12-04T04:48:32Z\",\"updatedAt\":\"2026-12-04T04:48:32Z\"}}\n\n\
               data: {\"type\":\"run\",\"run\":{\"id\":3,\"prompt\":2,\"model\":\"standard\",\"state\":\"running\",\"steps\":0,\"tokensIn\":0,\"tokensOut\":0}}\n\n\
               : keepalive\n\n\
               data: {\"type\":\"error\",\"error\":\"The model is busy. Try again in a minute.\"}\n\n";
    stream(&server, "/api/v1/copilot/send", sse).await;
    chat(&server, 7, serde_json::json!({"id":7,"title":"Hi","pinned":false,"archived":false,"createdAt":"2026-12-04T04:48:32Z","updatedAt":"2026-12-04T04:48:32Z","items":[],"turns":[],"sources":[],"more":false,"busy":false})).await;
    let (cp, api, _dir) = setup(&server);
    let run = cp.start(&api, &Thread::default(), 0, send("Hi")).await.unwrap();
    let last = drain(&run).await.pop().unwrap();
    assert_eq!(last.live.error, "The model is busy. Try again in a minute.");
    assert!(last.finished);
}

#[tokio::test]
async fn an_answer_again_replaces_its_turn() {
    let server = MockServer::start().await;
    stream(&server, "/api/v1/copilot/chats/994/regenerate", FILES_SSE).await;
    chat(&server, 994, fixture("chat-files.json")).await;
    let (cp, api, _dir) = setup(&server);
    let thread = turn::from_chat(&serde_json::from_value(fixture("chat-files.json")).unwrap());
    let key = thread.turns[0].key;
    let run = cp.start(&api, &thread, 0, Ask::Again { message: key, model: String::new() }).await.unwrap();
    let first = run.next().await.unwrap();
    // The question stays; the answer is written anew.
    assert_eq!(first.live.cut, 0);
    assert_eq!(first.live.turn.key, key);
    assert!(first.live.turn.items.is_empty());
    let last = drain(&run).await.pop().unwrap();
    assert_eq!(last.settled.unwrap().turns.len(), 1);
}

#[tokio::test]
async fn the_list_and_settings_are_read_from_the_device_first() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/copilot/chats"))
        .and(query_param("limit", "200"))
        .respond_with(ResponseTemplate::new(200).set_body_json(fixture("chats.json")))
        .mount(&server)
        .await;
    Mock::given(method("GET")).and(path("/api/v1/me/copilot")).respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
        "available": true, "model": "instance", "defaultModel": "standard", "models": [], "makePictures": false,
        "imageModel": "instance", "defaultImageModel": "", "imageModels": [], "webSearch": true, "webSearchPossible": true,
        "voiceModel": "", "voice": "", "steps": "collapsed", "instructions": "", "memory": "", "memoryOn": false,
        "draftReplies": false, "mail": true, "files": true, "calendar": true, "notes": true
    }))).mount(&server).await;
    Mock::given(method("GET")).and(path("/api/v1/copilot/models")).respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
        "models": ["standard", "small"], "info": [{"name": "standard", "vision": true}, {"name": "small", "vision": false}]
    }))).mount(&server).await;
    let (cp, api, _dir) = setup(&server);
    assert_eq!(cp.chat_count().unwrap(), 0);
    assert_eq!(cp.prefs().unwrap().steps, "collapsed");
    assert!(cp.refresh_chats(&api).await.unwrap());
    assert!(!cp.refresh_chats(&api).await.unwrap());
    let ids: Vec<i64> = cp.chats(10, 0).unwrap().iter().map(|r| r.id).collect();
    assert_eq!(ids, vec![996, 995, 994]);
    let p = cp.refresh_prefs(&api).await.unwrap();
    assert_eq!(p.mine, "standard");
    assert_eq!(p.models, vec![("standard".into(), true), ("small".into(), false)]);
    assert_eq!(cp.prefs().unwrap(), p);
}

#[tokio::test]
async fn a_page_is_fetched_once_and_read_from_the_device() {
    let server = MockServer::start().await;
    let html = include_str!("../tests/fixtures/page.html");
    Mock::given(method("GET"))
        .and(path("/api/v1/copilot/pages/pgFixturePageKey000001"))
        .respond_with(ResponseTemplate::new(200).insert_header("Content-Type", "text/html").set_body_string(html))
        .expect(1)
        .mount(&server)
        .await;
    let (cp, api, _dir) = setup(&server);
    assert_eq!(cp.page(&api, "pgFixturePageKey000001").await.unwrap(), html);
    assert_eq!(cp.page(&api, "pgFixturePageKey000001").await.unwrap(), html);
}

#[test]
fn a_fresh_window_keeps_the_older_turns_before_it() {
    let full = turn::from_chat(&serde_json::from_value(fixture("chat-files.json")).unwrap());
    let mut older = full.turns[0].clone();
    older.key = 1;
    let old = Thread { turns: vec![older.clone(), full.turns[0].clone()], more: true, ..full.clone() };
    let t = with_kept(&old, full.clone());
    assert_eq!(t.turns.len(), 2);
    assert_eq!(t.turns[0].key, 1);
    assert!(t.more);
    // Nothing in common: the window alone.
    let other = Thread { turns: vec![older], ..full.clone() };
    assert_eq!(with_kept(&other, full.clone()), full);
}

#[test]
fn citations_are_numbered_in_reading_order_as_hearth_does() {
    for case in fixture("citeorder.cases.json").as_array().unwrap() {
        let known: Vec<u32> = case["known"].as_array().unwrap().iter().map(|n| n.as_u64().unwrap() as u32).collect();
        let (text, order) = citeorder::renumber(case["text"].as_str().unwrap(), |n| known.contains(&n));
        assert_eq!(text, case["want"].as_str().unwrap(), "{}", case["name"]);
        let want: Vec<u32> = case["order"].as_array().unwrap().iter().map(|n| n.as_u64().unwrap() as u32).collect();
        assert_eq!(order, want, "{}", case["name"]);
    }
}

#[tokio::test]
async fn a_question_names_the_answer_seen_not_where_it_goes() {
    // The device shows chat 994 with its one turn (run 1021). Its next
    // question says it saw that answer (seen), never "after" it: Hearth
    // puts it after any newer answer asked on another device meanwhile,
    // and the chat read when it settles shows them all.
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/copilot/send"))
        .and(wiremock::matchers::body_partial_json(serde_json::json!({"chat": 994, "seen": 1021})))
        .respond_with(
            ResponseTemplate::new(200).insert_header("Content-Type", "text/event-stream").set_body_string(FILES_SSE),
        )
        .mount(&server)
        .await;
    chat(&server, 994, fixture("chat-files.json")).await;
    let (cp, api, _dir) = setup(&server);
    let thread = Thread { id: 994, ..turn::from_chat(&serde_json::from_value(fixture("chat-files.json")).unwrap()) };
    assert_eq!(run::seen(&thread), 1021);
    assert_eq!(run::seen(&Thread::default()), 0);
    let ask = Ask::Send(question("And then?", Place::End { seen: run::seen(&thread) }));
    let r = cp.start(&api, &thread, thread.turns.len(), ask).await.unwrap();
    drain(&r).await;
    let sent: Vec<serde_json::Value> = server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .filter(|q| q.method.as_str() == "POST")
        .map(|q| serde_json::from_slice(&q.body).unwrap())
        .collect();
    assert_eq!(sent.len(), 1);
    assert!(sent[0].get("after").is_none(), "{}", sent[0]);
    // A first question names nothing.
    let r = cp.start(&api, &Thread { id: 994, ..Thread::default() }, 0, send("Hi")).await;
    assert!(r.is_err(), "sent without seen: the mock matches only seen 1021");
}

#[tokio::test]
async fn a_watch_hears_turns_made_elsewhere_and_catches_up_after_a_drop() {
    // The live stream: another event, this device's own run (passed
    // over), then a turn of chat 7 made on another device; then the
    // stream ends.
    let server = MockServer::start().await;
    let sse = "event: hello\ndata: {}\n\n\
               event: copilot_chat\ndata: {\"chat\":7,\"run\":41,\"busy\":true}\n\n\
               event: ping\ndata: {}\n\n\
               event: copilot_chat\ndata: {\"chat\":7,\"run\":42,\"busy\":false}\n\n";
    Mock::given(method("GET"))
        .and(path("/api/v1/events"))
        .respond_with(
            ResponseTemplate::new(200).insert_header("Content-Type", "text/event-stream").set_body_string(sse),
        )
        .mount(&server)
        .await;
    let (cp, api, _dir) = setup(&server);
    cp.own(41);
    let live = hearth_core_api::Live::start(api, &tokio::runtime::Handle::current(), true);
    let w = Watch::new(cp.clone(), live.subscribe());
    // The stream opened: anything may have changed (0); then the turn.
    assert_eq!(w.changed().await.unwrap(), 0);
    assert_eq!(w.changed().await.unwrap(), 7);
    // The stream ended: it is opened again and says events may have been
    // missed (0), then hears the next.
    assert_eq!(w.changed().await.unwrap(), 0);
    assert_eq!(w.changed().await.unwrap(), 7);
}

#[test]
fn a_turn_says_where_its_version_and_answer_are_among_theirs() {
    use crate::view::position;
    assert_eq!(position(&[7], 7), None);
    let p = position(&[3, 5, 9], 5).unwrap();
    assert_eq!((p.at, p.of, p.prev, p.next), (2, 3, 3, 9));
    let p = position(&[3, 5], 3).unwrap();
    assert_eq!((p.at, p.prev, p.next), (1, 0, 5));
    assert_eq!(position(&[3, 5], 4), None);
    // From a chat: one version, one answer: no arrows; the model named.
    let t = turn::from_chat(&serde_json::from_value(fixture("chat-files.json")).unwrap());
    let v = turn_view(&t.turns[0], &t.sources, false, "");
    assert!(v.versions.is_none() && v.answers.is_none());
    assert_eq!(v.model, "standard");
    assert_eq!(v.first_ms, 616);
    assert!(!v.stopped && v.failed.is_empty());
}

#[tokio::test]
async fn an_edit_and_a_branch_name_their_place_and_go_where_they_belong() {
    // An edit names the question it is a version of and replaces that
    // turn on screen; a branch names the answer it follows and goes after
    // it; neither names the answer seen.
    let server = MockServer::start().await;
    stream(&server, "/api/v1/copilot/send", FILES_SSE).await;
    chat(&server, 994, fixture("chat-files.json")).await;
    let (cp, api, _dir) = setup(&server);
    let thread = Thread { id: 994, ..turn::from_chat(&serde_json::from_value(fixture("chat-files.json")).unwrap()) };
    let edit = cp.start(&api, &thread, 0, Ask::Send(question("Again", Place::Edit { message: 3595 }))).await.unwrap();
    assert_eq!(edit.now().live.cut, 0);
    drain(&edit).await;
    let after = cp.start(&api, &thread, 1, Ask::Send(question("Then", Place::After { run: 1021 }))).await.unwrap();
    assert_eq!(after.now().live.cut, 1);
    drain(&after).await;
    let sent: Vec<serde_json::Value> = server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .filter(|q| q.method.as_str() == "POST")
        .map(|q| serde_json::from_slice(&q.body).unwrap())
        .collect();
    assert_eq!(sent[0]["edit"], 3595);
    assert!(sent[0].get("seen").is_none() && sent[0].get("after").is_none());
    assert_eq!(sent[1]["after"], 1021);
    assert!(sent[1].get("seen").is_none() && sent[1].get("edit").is_none());
}
