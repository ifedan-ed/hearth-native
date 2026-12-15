//! A chat as the device holds it: the branch shown, as turns (a question
//! and the run answering it), and the turn being written now.
//!
//! Why turns and not the server's flat list of items: every control of a
//! chat belongs to a turn (answer again, go on with an answer cut short,
//! the Summary of its workings), and a long chat arrives in windows of
//! turns. The items themselves stay Hearth's own type ([`ChatItem`]), as
//! the web keeps them, so a stored chat and a streamed one are the same
//! data and nothing is lost between them. Everything here is pure: the
//! tests drive it with recorded streams.

use hearth_core_api::types::{Chat, ChatAttachment, ChatItem, ChatSource, ChatTurn, RunInfo, TurnEvent};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicI64, Ordering};

/// One question on the branch shown and the run shown for it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Turn {
    /// The question's message id, or a negative number while it is new
    /// and Hearth has not named it yet.
    pub key: i64,
    /// The question.
    pub question: ChatItem,
    /// The run's answers, steps and proposed actions, in order.
    pub items: Vec<ChatItem>,
    /// The choices around it (versions, runs, attachments); none for a
    /// new turn until the stream's `run` event.
    pub meta: Option<ChatTurn>,
}

impl Turn {
    /// The run shown for this turn, with its figures.
    pub fn run(&self) -> Option<&RunInfo> {
        let m = self.meta.as_ref()?;
        m.runs.iter().find(|r| r.id == m.run)
    }

    /// The files attached to the question.
    pub fn attachments(&self) -> &[ChatAttachment] {
        self.meta.as_ref().map(|m| m.attachments.as_slice()).unwrap_or(&[])
    }
}

/// The settled part of a chat, as kept on the device.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Thread {
    /// Hearth's id of the chat (0: a new chat not sent yet).
    pub id: i64,
    /// Its title.
    pub title: String,
    /// The turns of the branch shown, oldest first.
    pub turns: Vec<Turn>,
    /// Every source the chat's tools found, by their number in the chat.
    pub sources: Vec<ChatSource>,
    /// Older turns of this branch are on Hearth, not here.
    pub more: bool,
    /// An answer is being written (on this device or elsewhere).
    pub busy: bool,
}

/// The turn being written: it replaces the thread's turns from `cut` on
/// (an answer again replaces its turn; a new question appends), so a
/// screen draws `turns[..cut]`, then this one.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Live {
    /// Where it goes in the thread's turns.
    pub cut: usize,
    /// The turn so far.
    pub turn: Turn,
    /// The stream has ended.
    pub done: bool,
    /// Hearth's own words when it ended badly ("error" event), shown as
    /// they are.
    pub error: String,
}

/// Groups a window's items into turns: each question starts one, and the
/// run's items follow it. `meta[i]` is the i-th question's choices (Hearth
/// sends them in the same order).
pub fn turns_of(items: &[ChatItem], meta: &[ChatTurn]) -> Vec<Turn> {
    let mut out: Vec<Turn> = Vec::new();
    for it in items {
        if it.kind == "user" {
            let m = meta.get(out.len()).cloned();
            let key = m.as_ref().map(|m| m.message).unwrap_or_else(|| it.id.parse().unwrap_or(0));
            out.push(Turn { key, question: it.clone(), items: Vec::new(), meta: m });
        } else if let Some(last) = out.last_mut() {
            last.items.push(it.clone());
        }
    }
    out
}

/// A window of a chat from Hearth as a thread.
pub fn from_chat(c: &Chat) -> Thread {
    Thread {
        id: c.id,
        title: c.title.clone(),
        turns: turns_of(&c.items, &c.turns),
        sources: c.sources.clone(),
        more: c.more,
        busy: c.busy,
    }
}

/// An older window (the turns before the first one shown) put in front.
/// Turns already here win; their keys are compared to be sure.
pub fn with_older(t: &Thread, older: &Chat) -> Thread {
    let have: std::collections::HashSet<i64> = t.turns.iter().map(|x| x.key).collect();
    let mut turns: Vec<Turn> =
        turns_of(&older.items, &older.turns).into_iter().filter(|x| !have.contains(&x.key)).collect();
    turns.extend(t.turns.iter().cloned());
    Thread { turns, more: older.more, sources: merge_sources(&t.sources, &older.sources), ..t.clone() }
}

/// The chat's sources with `b`'s added or replaced, by number.
pub fn merge_sources(a: &[ChatSource], b: &[ChatSource]) -> Vec<ChatSource> {
    let mut out: Vec<ChatSource> = a.iter().filter(|s| !b.iter().any(|x| x.n == s.n)).cloned().collect();
    out.extend(b.iter().cloned());
    out.sort_by_key(|s| s.n);
    out
}

/// Numbers for answers and questions made on the device before Hearth
/// names them (negative, so they never meet Hearth's ids).
static MADE: AtomicI64 = AtomicI64::new(0);

fn made() -> i64 {
    MADE.fetch_add(1, Ordering::Relaxed) + 1
}

/// A new live turn: the question as typed, nothing answered yet. An
/// answer again keeps its question (`question`).
pub fn start_live(cut: usize, text: &str, question: Option<ChatItem>) -> Live {
    let key = -made();
    let question = question.unwrap_or_else(|| ChatItem {
        kind: "user".into(),
        id: key.to_string(),
        text: Some(text.to_string()),
        ..Default::default()
    });
    Live { cut, turn: Turn { key, question, items: Vec::new(), meta: None }, done: false, error: String::new() }
}

/// An answer whose words turned out to be working ("I'll read the file
/// first"): a step or action came after them. They join its reasoning,
/// shown only in the Summary, as Hearth stores the chat (Maintainer,
/// 2026-12-02: no workings in the chat).
fn as_working(a: &ChatItem) -> ChatItem {
    let r = a.reasoning.clone().unwrap_or_default();
    let r = r.trim_end();
    let text = a.text.clone().unwrap_or_default();
    let reasoning = if r.is_empty() { text } else { format!("{r}\n\n{text}") };
    ChatItem { reasoning: Some(reasoning), text: Some(String::new()), ..a.clone() }
}

/// A run's first figures as the `run` event gives them, over what the
/// turn knew (an answer again keeps its question's versions and other
/// answers).
fn meta_of(r: &RunInfo, prev: Option<&ChatTurn>) -> ChatTurn {
    let mut runs: Vec<RunInfo> =
        prev.map(|p| p.runs.iter().filter(|x| x.id != r.id).cloned().collect()).unwrap_or_default();
    runs.push(r.clone());
    ChatTurn {
        message: r.prompt,
        run: r.id,
        versions: prev.map(|p| p.versions.clone()).unwrap_or_else(|| vec![r.prompt]),
        runs,
        attachments: prev.map(|p| p.attachments.clone()).unwrap_or_default(),
    }
}

/// Whether an item is the answer being written on the device (its words
/// arrive here).
fn writing(it: &ChatItem) -> bool {
    it.kind == "answer" && it.id.starts_with("live-")
}

impl Live {
    /// The live turn after one event of its stream. Events about the chat
    /// (its id and title) and sources are the thread's ([`crate::run`]);
    /// this is the turn's own: words, reasoning, steps, actions, its end.
    pub fn apply(&mut self, e: &TurnEvent) {
        match e.r#type.as_str() {
            "run" => {
                if let Some(r) = &e.run {
                    let meta = meta_of(r, self.turn.meta.as_ref());
                    // A new question gets its id; an answer again keeps its own.
                    if self.turn.key < 0 {
                        self.turn.question.id = r.prompt.to_string();
                    }
                    self.turn.meta = Some(meta);
                }
            }
            "reasoning" => self.write(|a| push(&mut a.reasoning, e.text.as_deref())),
            "text" => self.write(|a| push(&mut a.text, e.text.as_deref())),
            "step" => {
                if let Some(s) = &e.step {
                    let it =
                        ChatItem { kind: "step".into(), id: s.id.clone(), step: Some(s.clone()), ..Default::default() };
                    self.put(it, |x| x.kind == "step" && x.step.as_ref().is_some_and(|y| y.id == s.id));
                }
            }
            "action" => {
                if let Some(a) = &e.action {
                    let it = ChatItem {
                        kind: "action".into(),
                        id: a.id.to_string(),
                        action: Some(a.clone()),
                        ..Default::default()
                    };
                    self.put(it, |x| x.kind == "action" && x.action.as_ref().is_some_and(|y| y.id == a.id));
                }
            }
            "done" => self.done = true,
            "error" => {
                self.done = true;
                self.error = e.error.clone().filter(|m| !m.is_empty()).unwrap_or_else(|| "Something went wrong".into());
            }
            _ => {}
        }
    }

    /// Words go into the answer being written, or start one (after a tool
    /// step the model writes a new answer).
    fn write(&mut self, f: impl FnOnce(&mut ChatItem)) {
        let model = self.turn.run().map(|r| r.model.clone());
        let items = &mut self.turn.items;
        if !items.last().is_some_and(writing) {
            items.push(ChatItem {
                kind: "answer".into(),
                id: format!("live-{}", made()),
                text: Some(String::new()),
                model,
                ..Default::default()
            });
        }
        if let Some(last) = items.last_mut() {
            f(last);
        }
    }

    /// A step or action, replacing its earlier state when it has one.
    fn put(&mut self, it: ChatItem, same: impl Fn(&ChatItem) -> bool) {
        let items = &mut self.turn.items;
        if let Some(at) = items.iter().position(&same) {
            items[at] = it;
            return;
        }
        // Words before a step were working, never the answer.
        if let Some(last) = items.last_mut()
            && last.kind == "answer"
            && last.text.as_deref().is_some_and(|t| !t.is_empty())
        {
            *last = as_working(last);
        }
        items.push(it);
    }
}

fn push(field: &mut Option<String>, more: Option<&str>) {
    field.get_or_insert_with(String::new).push_str(more.unwrap_or(""));
}
