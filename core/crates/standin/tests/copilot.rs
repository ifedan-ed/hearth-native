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
#[tokio::test(flavor = "multi_thread")]
async fn a_question_settles_with_its_sources_steps_and_page() {
    let s = standin();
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
    let cp = h.clone().copilot().unwrap();
    let run = cp.send(0, "Make a page that counts".into(), String::new(), vec![]).await.unwrap();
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
    let thread = u.thread.expect("the settled thread");
    let turn = thread.turns.last().expect("the turn");
    check(turn, "settled");
    // Read again from the device: the same.
    let kept = cp.thread(thread.id).unwrap().expect("kept");
    check(kept.turns.last().unwrap(), "kept");
    let key = page_key(turn).unwrap();
    assert!(cp.page(key).await.unwrap().contains('<'));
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
