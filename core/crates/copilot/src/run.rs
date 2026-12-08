//! A turn being written: the question sent (or an answer asked again,
//! gone on with, a proposal decided), its events read on the core's own
//! task as Hearth streams them, and the turn as it is now for the app.
//!
//! Why the app pulls rather than the core pushing each event: a fast
//! model sends many words a frame. The app asks for the turn ([`Run::next`])
//! when it can draw; whatever arrived since its last draw comes as one
//! snapshot, so it draws once a frame at most and never falls behind, and
//! the stream is read at network speed whatever the app does.
//!
//! When the stream ends (done, an error, or dropped after Hearth took the
//! question) the chat's turns are read again from Hearth and kept: that
//! settled copy (with Hearth's ids, the answer as stored) replaces the
//! live one. The task goes on if the screen goes away, so a chat left
//! while it was answered is kept whole for next time.

use crate::turn::{self, Live, Thread};
use crate::{Copilot, Error, row_of};
use hearth_core_api::types::{ChatSource, TurnEvent};
use hearth_core_api::{Client, EventStream};
use std::sync::{Arc, Mutex};
use tokio::sync::Notify;

/// After a dropped stream, a turn still running on Hearth is read again
/// this often, for at most [`DROPPED_FOR`] (a turn's rounds stop starting
/// after two minutes on Hearth; its wrap-up follows).
const WAIT: std::time::Duration = std::time::Duration::from_millis(1500);
const DROPPED_FOR: std::time::Duration = std::time::Duration::from_secs(180);

/// The turn as it is now.
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    /// The chat's id (0 until Hearth names a new chat).
    pub chat: i64,
    /// The chat's title.
    pub title: String,
    /// The live turn.
    pub live: Live,
    /// The chat's sources so far.
    pub sources: Vec<ChatSource>,
    /// The stream has ended and the chat was read again: `settled` is the
    /// chat as kept (None when it could not be read: the live turn stays).
    pub finished: bool,
    /// The chat as Hearth has it once finished.
    pub settled: Option<Thread>,
}

/// What the stream's task and the app share.
struct State {
    snap: Snapshot,
    /// Bumped on every change.
    version: u64,
}

/// A turn being written.
pub struct Run {
    state: Arc<Mutex<State>>,
    changed: Arc<Notify>,
    /// The last version handed to the app.
    seen: Mutex<u64>,
}

/// Where a question goes in its chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// After the last answer this device shows (`seen`: that answer's run;
    /// 0: none yet). Hearth puts it after the newest answer at or below
    /// `seen`, so a question from a device that was behind (another device
    /// asked meanwhile) goes on the chat, never beside it; the settled
    /// chat read afterwards shows both.
    End {
        /// The last answer's run shown.
        seen: i64,
    },
    /// After this answer, though later turns follow it (Branch from here):
    /// a new branch from that point.
    After {
        /// The answer's run.
        run: i64,
    },
    /// A new version of this question (Edit), answered anew; the earlier
    /// version and what followed it stay a version away.
    Edit {
        /// The question's message id.
        message: i64,
    },
}

/// A question as the person sends it.
#[derive(Debug, Clone, PartialEq)]
pub struct Question {
    /// Its words.
    pub text: String,
    /// The model to answer with (empty: the person's).
    pub model: String,
    /// Attachments' ids.
    pub attachments: Vec<i64>,
    /// Whether the image model may make pictures for it (the composer's
    /// switch); none: the person's setting.
    pub pictures: Option<bool>,
    /// A new chat's folder (0: none); a chat that exists keeps its own.
    pub folder: i64,
    /// Where it goes.
    pub place: Place,
}

/// What a turn is.
pub enum Ask {
    /// A question.
    Send(Question),
    /// The question of turn `cut` answered again.
    Again {
        /// Its message id.
        message: i64,
        /// The model (empty: the person's).
        model: String,
    },
    /// The answer of turn `cut` gone on with.
    Continue {
        /// Its run.
        run: i64,
    },
    /// A proposal of turn `cut` confirmed or declined.
    Decide {
        /// The proposal.
        action: i64,
        /// Confirmed.
        yes: bool,
    },
}

/// The answer a question sent at the end of `thread` names as seen: the
/// last turn's run shown (0: no turn yet). Hearth puts the question after
/// the newest answer at or below it.
pub fn seen(thread: &Thread) -> i64 {
    thread.turns.last().and_then(|t| t.run()).map(|r| r.id).unwrap_or(0)
}

impl Copilot {
    /// Starts a turn in chat `chat` (0: a new chat) whose live turn goes at
    /// `cut` of `thread`'s turns. Opening the stream is awaited: a refusal
    /// (the chat is busy, the Copilot is off) is this call's error, and
    /// the question's words go back to the person.
    pub async fn start(
        self: &Arc<Self>,
        api: &Client,
        thread: &Thread,
        cut: usize,
        ask: Ask,
    ) -> Result<Arc<Run>, Error> {
        let chat = thread.id;
        let (stream, live) = match ask {
            Ask::Send(q) => {
                let key: String = (0..16).map(|_| format!("{:x}", rand::random::<u8>() & 15)).collect();
                let positive = |n: i64| Some(n).filter(|n| *n > 0);
                let (seen, after, edit) = match q.place {
                    Place::End { seen } => (positive(seen), None, None),
                    Place::After { run } => (None, positive(run), None),
                    Place::Edit { message } => (None, None, positive(message)),
                };
                let body = hearth_core_api::types::CopilotSendInputBody {
                    chat,
                    text: q.text.clone(),
                    key: Some(key),
                    model: Some(q.model).filter(|m| !m.is_empty()),
                    attachments: Some(q.attachments).filter(|a| !a.is_empty()),
                    pictures: q.pictures,
                    folder: if chat == 0 { positive(q.folder) } else { None },
                    seen,
                    after,
                    edit,
                    ..Default::default()
                };
                (api.copilot_send(&body).await?, turn::start_live(cut, &q.text, None))
            }
            Ask::Again { message, model } => {
                let t = thread.turns.get(cut).ok_or_else(|| Error::Internal("no such turn".into()))?;
                let body = hearth_core_api::types::CopilotRegenerateInputBody {
                    message,
                    model: Some(model).filter(|m| !m.is_empty()),
                };
                let mut live = turn::start_live(cut, "", Some(t.question.clone()));
                live.turn.key = t.key;
                live.turn.meta = t.meta.clone();
                (api.copilot_regenerate(chat, &body).await?, live)
            }
            Ask::Continue { run } => {
                let t = thread.turns.get(cut).ok_or_else(|| Error::Internal("no such turn".into()))?;
                (api.copilot_continue(chat, run).await?, Live { cut, turn: t.clone(), ..Default::default() })
            }
            Ask::Decide { action, yes } => {
                let t = thread.turns.get(cut).ok_or_else(|| Error::Internal("no such turn".into()))?;
                let body = hearth_core_api::types::CopilotDecideInputBody { run: yes };
                (api.copilot_decide(chat, action, &body).await?, Live { cut, turn: t.clone(), ..Default::default() })
            }
        };
        let run = Arc::new(Run {
            state: Arc::new(Mutex::new(State {
                snap: Snapshot {
                    chat,
                    title: thread.title.clone(),
                    live,
                    sources: thread.sources.clone(),
                    finished: false,
                    settled: None,
                },
                version: 1,
            })),
            changed: Arc::new(Notify::new()),
            seen: Mutex::new(0),
        });
        let (me, api, r) = (self.clone(), api.clone(), run.clone());
        tokio::spawn(async move { r.read(&me, &api, stream).await });
        Ok(run)
    }
}

impl Run {
    /// The turn as it is now, once it changed since the last call; None
    /// once the finished turn was handed over.
    pub async fn next(&self) -> Option<Snapshot> {
        loop {
            let notified = self.changed.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            {
                let s = self.state.lock().unwrap_or_else(|e| e.into_inner());
                let mut seen = self.seen.lock().unwrap_or_else(|e| e.into_inner());
                if s.version > *seen {
                    *seen = s.version;
                    return Some(s.snap.clone());
                }
                if s.snap.finished {
                    return None;
                }
            }
            notified.await;
        }
    }

    /// The turn as it is now, whether or not it changed.
    pub fn now(&self) -> Snapshot {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).snap.clone()
    }

    fn change(&self, f: impl FnOnce(&mut Snapshot)) {
        {
            let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
            f(&mut s.snap);
            s.version += 1;
        }
        self.changed.notify_waiters();
    }

    /// Reads the stream to its end, then settles the turn.
    async fn read(&self, copilot: &Copilot, api: &Client, mut stream: EventStream) {
        // Hearth took the question (its run is named): a stream dropped
        // after this is waited out, not an error.
        let mut taken = false;
        let mut dropped = false;
        loop {
            let ev = match stream.next().await {
                Ok(ev) => ev,
                Err(_) => {
                    dropped = !self.now().live.done;
                    break;
                }
            };
            let Ok(e) = serde_json::from_str::<TurnEvent>(&ev.data) else { continue };
            taken |= e.r#type == "run" || (e.r#type == "done" && e.repeat == Some(true));
            // A repeated send (the same key) answers "done, repeat": the
            // turn was answered already; its settled copy is read below.
            if e.r#type == "done" && e.repeat == Some(true) {
                self.change(|s| s.live.done = true);
                break;
            }
            self.apply(copilot, &e);
            if matches!(e.r#type.as_str(), "done" | "error") {
                break;
            }
        }
        if dropped && !taken {
            self.change(|s| {
                s.live.done = true;
                s.live.error = "Hearth is not reachable".into();
                s.finished = true;
            });
            return;
        }
        let settled = self.settle(copilot, api, dropped).await;
        self.change(|s| {
            s.live.done = true;
            s.finished = true;
            s.settled = settled;
        });
    }

    /// One event: the chat's (its id and title, a source) or the turn's.
    fn apply(&self, copilot: &Copilot, e: &TurnEvent) {
        match e.r#type.as_str() {
            "chat" => {
                if let Some(c) = &e.chat {
                    // A new chat is listed at once, before its answer.
                    let _ = copilot.store().copilot_put_chat(&row_of(c));
                    self.change(|s| {
                        s.chat = c.id;
                        s.title = c.title.clone();
                    });
                }
            }
            "run" => {
                if let Some(r) = &e.run {
                    copilot.own(r.id);
                }
                self.change(|s| s.live.apply(e))
            }
            "source" => {
                if let Some(src) = &e.source {
                    self.change(|s| s.sources = turn::merge_sources(&s.sources, std::slice::from_ref(src)));
                }
            }
            _ => self.change(|s| s.live.apply(e)),
        }
    }

    /// The chat read again from Hearth and kept; after a dropped stream,
    /// read until Hearth has finished the turn (or [`DROPPED_FOR`]).
    async fn settle(&self, copilot: &Copilot, api: &Client, dropped: bool) -> Option<Thread> {
        let chat = self.now().chat;
        if chat == 0 {
            return None;
        }
        let started = std::time::Instant::now();
        loop {
            let t = copilot.refresh_thread(api, chat).await.ok()?;
            if !(dropped && t.busy) || started.elapsed() > DROPPED_FOR {
                return Some(t);
            }
            tokio::time::sleep(WAIT).await;
        }
    }
}
