//! The Copilot through the core, end to end against the stand-in binary.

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

struct Quiet;
impl CoreObserver for Quiet {
    fn folder_changed(&self, _: String) {}
    fn signed_out(&self) {}
    fn wiped(&self) {}
    fn transfers_changed(&self) {}
    fn transfer_progress(&self, _: i64, _: i64, _: i64, _: i64) {}
    fn transfer_notice(&self, _: String) {}
}

/// A question in a new chat, through the core as the apps ask it: the
/// settled turn carries what the stream showed (the cited source, the
/// steps but the failed one, the page's card), read back from the
/// stand-in's window of the chat.
/// The demo account's Copilot on a fresh device (its folder lives as
/// long as the returned directory).
async fn signed_in(s: &Standin) -> (Arc<Copilot>, tempfile::TempDir) {
    let (h, dir) = hearth(s).await;
    (h.copilot().unwrap(), dir)
}

/// The demo account signed in on a fresh device, the whole core.
async fn hearth(s: &Standin) -> (Arc<Hearth>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let config = CoreConfig {
        origin: s.1.clone(),
        data_dir: dir.path().display().to_string(),
        platform: "ios".into(),
        build: 1,
        version: "0.1.0".into(),
        device_name: "Test phone".into(),
    };
    let h = Hearth::new(config, Arc::new(Mem::default()), Arc::new(Quiet)).unwrap();
    let SignInStep::SignedIn { .. } = h.sign_in("demo".into(), "demo".into()).await.unwrap() else { panic!() };
    // The app in front: the account's live connection opens.
    h.live_front(true);
    (h, dir)
}

/// A plain question at the chat's end.
fn question(text: &str) -> CopilotQuestion {
    CopilotQuestion {
        text: text.into(),
        model: String::new(),
        attachments: vec![],
        pictures: None,
        folder: 0,
        edit: 0,
        after: 0,
    }
}

/// The chat as it settled once the run ended.
async fn settled(run: Arc<CopilotRun>) -> CopilotThread {
    let mut last = None;
    let ended = tokio::time::timeout(std::time::Duration::from_secs(20), async {
        while let Some(u) = run.next().await {
            let done = u.finished;
            last = Some(u);
            if done {
                break;
            }
        }
    })
    .await;
    assert!(ended.is_ok(), "the stream never ended");
    let u = last.expect("an update");
    assert!(u.finished);
    u.thread.expect("the settled thread")
}

#[tokio::test(flavor = "multi_thread")]
async fn a_question_settles_with_its_sources_steps_and_page() {
    let s = standin();
    let (cp, _dir) = signed_in(&s).await;
    let run = cp.send(0, question("Make a page that counts")).await.unwrap();
    let thread = settled(run).await;
    let turn = thread.turns.last().expect("the turn");
    check(turn, "settled");
    // Read again from the device: the same.
    let kept = cp.thread(thread.id).unwrap().expect("kept");
    check(kept.turns.last().unwrap(), "kept");
    let key = page_key(turn).unwrap();
    assert!(cp.page(key).await.unwrap().contains('<'));
}

/// An edit, an answer again and a branch from an earlier answer, as the
/// apps make them: each a version the arrows move between, kept on the
/// device as Hearth shows the chat.
#[tokio::test(flavor = "multi_thread")]
async fn edits_answers_again_and_branches_are_versions_with_arrows() {
    let s = standin();
    let (cp, _dir) = signed_in(&s).await;
    let t = settled(cp.send(0, question("One")).await.unwrap()).await;
    let chat = t.id;
    let t = settled(cp.send(chat, question("Two")).await.unwrap()).await;
    assert_eq!(t.turns.len(), 2);
    assert!(t.turns.iter().all(|x| x.versions.is_none() && x.answers.is_none()));
    let (first, second) = (t.turns[0].key, t.turns[1].key);
    // Edit the second question.
    let t = settled(cp.send(chat, CopilotQuestion { edit: second, ..question("Two, again") }).await.unwrap()).await;
    let v = t.turns[1].versions.expect("two versions");
    assert_eq!((v.at, v.of, v.prev, v.next), (2, 2, second, 0));
    assert_eq!(t.turns[1].question, "Two, again");
    // The arrow back shows the first version, kept.
    let t = cp.show(chat, v.prev, 0).await.unwrap();
    assert_eq!(t.turns[1].question, "Two");
    assert_eq!(cp.thread(chat).unwrap().unwrap().turns[1].question, "Two");
    // Answer the first question again: two answers, the new one shown,
    // and the turns after it go with the old one.
    let t = settled(cp.again(chat, first, "small".into()).await.unwrap()).await;
    let a = t.turns[0].answers.expect("two answers");
    assert_eq!((a.at, a.of), (2, 2));
    assert_eq!(t.turns.len(), 1);
    // Back to the first answer: its turns come back.
    let t = cp.show(chat, 0, a.prev).await.unwrap();
    assert_eq!(t.turns.len(), 2);
    // Branch from the first answer: the new question is a version of the
    // second turn.
    let t = settled(cp.send(chat, CopilotQuestion { after: first, ..question("Other") }).await.unwrap()).await;
    assert_eq!(t.turns.len(), 2);
    assert_eq!(t.turns[1].question, "Other");
    assert_eq!(t.turns[1].versions.map(|v| v.of), Some(3));
}

/// The history as the apps use it: rename, pin, move to a folder that is
/// a project, share and read the shared chat, search, archive, delete a
/// folder; and the answer saved, read aloud, an upload with its preview.
#[tokio::test(flavor = "multi_thread")]
async fn the_history_folders_sharing_search_and_an_answer_saved_and_read() {
    let s = standin();
    let (cp, dir) = signed_in(&s).await;
    let t = settled(cp.send(0, question("Where are the harbour plans?")).await.unwrap()).await;
    let chat = t.id;
    let none = CopilotChatChange { title: None, pinned: None, folder: None, archived: None };
    let c = cp
        .change(chat, CopilotChatChange { title: Some("Plans".into()), pinned: Some(true), ..none.clone() })
        .await
        .unwrap();
    assert_eq!((c.title.as_str(), c.pinned), ("Plans", true));
    let folders = cp.add_folder("Garden".into()).await.unwrap();
    let garden = folders.iter().find(|f| f.name == "Garden").unwrap().id;
    let folders = cp.set_project(garden, "Use metric units".into(), vec![8]).await.unwrap();
    assert_eq!(folders[0].instructions, "Use metric units");
    assert_eq!(folders[0].files.len(), 1);
    assert_eq!(cp.folders().unwrap(), folders);
    cp.change(chat, CopilotChatChange { folder: Some(garden), ..none.clone() }).await.unwrap();
    let listed = cp.chats(10, 0).unwrap();
    assert_eq!(listed.iter().find(|c| c.id == chat).map(|c| c.folder), Some(garden));
    // Shared, and read by its link.
    let shared = cp.share(chat, true).await.unwrap();
    assert!(!shared.share.is_empty());
    assert!(cp.share_link(shared.share.clone()).ends_with(&format!("/copilot/shared/{}", shared.share)));
    let read = cp.shared(shared.share.clone()).await.unwrap();
    assert_eq!(read.owner, "Demo");
    assert_eq!(read.thread.turns[0].question, "Where are the harbour plans?");
    // Found by a question's words, the match marked.
    let found = cp.search("harbour".into(), false).await.unwrap();
    assert_eq!(found[0].chat.id, chat);
    // The answer saved and read aloud.
    let run = cp.thread(chat).unwrap().unwrap().turns[0].run;
    let saved = cp.save_answer(chat, run, "pdf".into()).await.unwrap();
    assert!(saved.path.ends_with(".pdf"));
    let pieces = copilot_speech_pieces("Tomatoes go in **late** [1]. Water them.".into());
    assert_eq!(pieces, vec!["Tomatoes go in late. Water them."]);
    let audio = cp.speech(pieces[0].clone()).await.unwrap();
    assert!(std::fs::read(&audio).unwrap().starts_with(b"RIFF"));
    // A photo from the device, attached, and its preview.
    let photo = dir.path().join("harbour.png");
    std::fs::write(&photo, b"not really a picture").unwrap();
    let a = cp.upload(photo.display().to_string(), "harbour.png".into(), "image/png".into()).await.unwrap();
    assert_eq!(a.kind, "picture");
    assert!(std::fs::read(cp.preview(a.id, 256).await.unwrap()).unwrap().starts_with(b"\x89PNG"));
    // Archived: out of the list; the folder deleted: its chats stay.
    cp.change(chat, CopilotChatChange { archived: Some(true), ..none.clone() }).await.unwrap();
    assert!(cp.chats(10, 0).unwrap().iter().all(|c| c.id != chat));
    assert_eq!(cp.search(String::new(), true).await.unwrap()[0].chat.id, chat);
    assert!(cp.remove_folder(garden).await.unwrap().is_empty());
}

/// What the Copilot made: a presentation's slides, saved and downloaded;
/// a figure; a proposal confirmed, the turn going on.
#[tokio::test(flavor = "multi_thread")]
async fn a_presentation_a_figure_and_a_proposal() {
    let s = standin();
    let (cp, _dir) = signed_in(&s).await;
    let t = settled(cp.send(0, question("Make a presentation with a chart")).await.unwrap()).await;
    let cards: Vec<CopilotCard> = t.turns[0]
        .parts
        .iter()
        .filter_map(|p| match p {
            CopilotPart::Card { card } => Some(card.clone()),
            _ => None,
        })
        .collect();
    let deck = cards.iter().find(|c| c.made == "presentation").expect("a deck");
    let m = cp.made("presentation".into(), deck.key.clone()).await.unwrap();
    assert_eq!(m.line, "3 slides");
    assert_eq!(m.parts.len(), 3);
    let slide = cp.slide(deck.key.clone(), 1, m.parts[0].version.clone()).await.unwrap();
    assert!(std::fs::read_to_string(slide).unwrap().contains("Slide 1"));
    let saved = cp.save_made("presentation".into(), deck.key.clone()).await.unwrap();
    assert!(saved.id > 0);
    assert_eq!(cp.made("presentation".into(), deck.key.clone()).await.unwrap().saved, saved.id);
    let file = cp.made_file("presentation".into(), deck.key.clone(), "Harbour Lights".into()).await.unwrap();
    assert!(file.ends_with("Harbour Lights.pptx"));
    let m = cp.retheme(deck.key.clone(), "plain".into()).await.unwrap();
    assert_eq!(m.theme, "plain");
    let figure = cards.iter().find(|c| c.kind == CopilotCardKind::Picture && c.figure).expect("a figure");
    let light = std::fs::read_to_string(cp.picture(figure.key.clone(), false).await.unwrap()).unwrap();
    let dark = std::fs::read_to_string(cp.picture(figure.key.clone(), true).await.unwrap()).unwrap();
    assert!(light.contains("<svg") && light != dark);
    assert!(cp.picture_file(figure.key.clone(), "Visits".into()).await.unwrap().ends_with("Visits.svg"));
    // A proposal waits, confirmed: the turn goes on to its last words.
    let t = settled(cp.send(t.id, question("Mail Sam the plan")).await.unwrap()).await;
    let turn = t.turns.last().unwrap();
    let p = turn
        .parts
        .iter()
        .find_map(|p| match p {
            CopilotPart::Proposal { proposal } => Some(proposal.clone()),
            _ => None,
        })
        .expect("a proposal");
    assert_eq!(p.state, "pending");
    assert!(p.fields.iter().any(|f| f.markdown && f.label == "Message"));
    let t = settled(cp.decide(t.id, turn.key, p.id, true).await.unwrap()).await;
    let turn = t.turns.last().unwrap();
    assert!(turn.parts.iter().any(|p| matches!(p, CopilotPart::Proposal { proposal } if proposal.state == "done")));
    assert!(turn.parts.iter().any(|p| matches!(p, CopilotPart::Answer { text, .. } if text.contains("sent"))));
}

/// An SVG the Copilot writes (create_file): its card carries the drawing
/// as a picture field, never as text to show; confirmed, the file is
/// written and the card's Open is Hearth's link to that file.
#[tokio::test(flavor = "multi_thread")]
async fn an_svg_proposal_is_a_drawing_and_opens_its_file() {
    let s = standin();
    let (h, _dir) = hearth(&s).await;
    let cp = h.clone().copilot().unwrap();
    let t = settled(cp.send(0, question("Draw an svg of the plan")).await.unwrap()).await;
    let turn = t.turns.last().unwrap();
    let p = turn
        .parts
        .iter()
        .find_map(|p| match p {
            CopilotPart::Proposal { proposal } => Some(proposal.clone()),
            _ => None,
        })
        .expect("a proposal");
    assert_eq!((p.tool.as_str(), p.state.as_str()), ("create_file", "pending"));
    let drawing = p.fields.iter().find(|f| f.label == "Drawing").expect("the drawing");
    assert!(drawing.picture && !drawing.markdown && drawing.value.starts_with("<svg"));
    assert!(p.fields.iter().filter(|f| f.label != "Drawing").all(|f| !f.picture));
    let t = settled(cp.decide(t.id, turn.key, p.id, true).await.unwrap()).await;
    let done = t
        .turns
        .last()
        .unwrap()
        .parts
        .iter()
        .find_map(|p| match p {
            CopilotPart::Proposal { proposal } if proposal.state == "done" => Some(proposal.clone()),
            _ => None,
        })
        .expect("the proposal done");
    assert_eq!(done.link, "/files/all/Documents/Sketch.svg");
    h.refresh_folder("/Documents".into()).await.unwrap();
    let file = h.file_entry("/Documents/Sketch.svg".into()).unwrap().expect("the file written");
    assert!(!file.is_dir);
}

fn page_key(t: &CopilotTurn) -> Option<String> {
    t.parts.iter().find_map(|p| match p {
        CopilotPart::Card { card } if card.kind == CopilotCardKind::Page => Some(card.key.clone()),
        _ => None,
    })
}

fn check(t: &CopilotTurn, what: &str) {
    let cited: Vec<&CopilotSource> = t
        .parts
        .iter()
        .flat_map(|p| match p {
            CopilotPart::Answer { cited, .. } => cited.iter().collect(),
            _ => vec![],
        })
        .collect();
    assert_eq!(cited.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), ["Welcome.txt"], "{what}: {t:#?}");
    let titles: Vec<&str> = t
        .summary
        .iter()
        .filter_map(|r| match r {
            CopilotSummaryRow::Step { title, .. } => Some(title.as_str()),
            _ => None,
        })
        .collect();
    assert!(!titles.is_empty(), "{what}: no steps");
    assert!(titles.iter().all(|x| !x.to_lowercase().contains("web")), "{what}: {titles:?}");
    assert!(page_key(t).is_some(), "{what}: no page card");
}
