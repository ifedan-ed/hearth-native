//! The Copilot part of the interface: the chats and a chat's turns (from
//! the device first), a turn as it streams ([`CopilotRun`]), the person's
//! Show steps and the models, files attached from Files, the results'
//! bytes. Records only; the logic is hearth-core-copilot's.

use super::{CoreError, Hearth};
use hearth_core_api::Client;
use hearth_core_copilot::markdown::{Block, BlockKind, Span};
use hearth_core_copilot::run::{Ask, Snapshot};
use hearth_core_copilot::view::{self, Part, ResultKind, StepIcon, SummaryRow};
use hearth_core_copilot::{self as core_copilot, Thread};
use std::sync::{Arc, Weak};

impl From<core_copilot::Error> for CoreError {
    fn from(e: core_copilot::Error) -> Self {
        match e {
            core_copilot::Error::Api(a) => a.into(),
            core_copilot::Error::Store(s) => CoreError::Internal { message: s.to_string() },
            core_copilot::Error::Internal(m) => CoreError::Internal { message: m },
        }
    }
}

/// A chat in the list.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CopilotChat {
    /// Hearth's id.
    pub id: i64,
    /// Its title.
    pub title: String,
    /// Pinned on Hearth.
    pub pinned: bool,
    /// Last changed, Unix milliseconds.
    pub updated_ms: i64,
}

/// How a chat shows an answer's steps (Settings' Show steps; Hearth's
/// `steps`, shared with the web).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum CopilotSteps {
    /// The live line while it works; "Summary" under the answer (Hearth's
    /// `collapsed`).
    Summary,
    /// The steps listed above the answer (`expanded`).
    Listed,
    /// Nothing; the Summary from the answer's menu (`hidden`).
    Hidden,
}

impl CopilotSteps {
    fn of(s: &str) -> Self {
        match s {
            "expanded" => CopilotSteps::Listed,
            "hidden" => CopilotSteps::Hidden,
            _ => CopilotSteps::Summary,
        }
    }

    fn hearth(self) -> &'static str {
        match self {
            CopilotSteps::Summary => "collapsed",
            CopilotSteps::Listed => "expanded",
            CopilotSteps::Hidden => "hidden",
        }
    }
}

/// A model a question may go to (named apart from the apps' own
/// CopilotModel, the screen's model, which Swift would confuse with it).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CopilotModelChoice {
    /// Its name.
    pub name: String,
    /// It sees pictures.
    pub vision: bool,
}

/// The person's Copilot settings and the models offered.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CopilotPrefs {
    /// The Copilot is on for the person.
    pub available: bool,
    /// Show steps.
    pub steps: CopilotSteps,
    /// The model answering by default.
    pub mine: String,
    /// The models offered.
    pub models: Vec<CopilotModelChoice>,
}

impl From<core_copilot::Prefs> for CopilotPrefs {
    fn from(p: core_copilot::Prefs) -> Self {
        CopilotPrefs {
            available: p.available,
            steps: CopilotSteps::of(&p.steps),
            mine: p.mine,
            models: p.models.into_iter().map(|(name, vision)| CopilotModelChoice { name, vision }).collect(),
        }
    }
}

/// A file attached to the next question.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CopilotAttachment {
    /// Hearth's id of the attachment.
    pub id: i64,
    /// The file's name.
    pub name: String,
    /// `picture`, `document` or `book`.
    pub kind: String,
}

/// A presentation's, report's or infographic's state.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CopilotMade {
    /// Its title.
    pub title: String,
    /// `building`, `done` or `failed`.
    pub status: String,
    /// The file it was saved as (0: not saved).
    pub saved: i64,
}

/// A source an answer cites.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CopilotSource {
    /// Its number as shown in the answer.
    pub n: u32,
    /// `file`, `folder`, `mail`, `event`, `web`, `paper`, ...
    pub kind: String,
    /// Its title.
    pub title: String,
    /// Where it is, in a line (may be empty).
    pub detail: String,
    /// Where it opens: a Hearth link the apps route natively
    /// (`/files/all/<path>`, `/notes/...`) or a web address.
    pub link: String,
}

/// A run of text with one style.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct MdSpan {
    /// The text.
    pub text: String,
    /// Strong.
    pub bold: bool,
    /// Emphasis.
    pub italic: bool,
    /// Inline code.
    pub code: bool,
    /// Struck through.
    pub strike: bool,
    /// A link's address (empty: none).
    pub link: String,
    /// A citation chip: the source's number (0: plain text).
    pub cite: u32,
}

/// A table's cell.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct MdCell {
    /// Its text.
    pub spans: Vec<MdSpan>,
}

/// A table's row.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct MdRow {
    /// Its cells.
    pub cells: Vec<MdCell>,
}

/// What a Markdown block is.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum MdKind {
    /// A paragraph.
    Paragraph,
    /// A heading.
    Heading {
        /// 1 to 6.
        level: u8,
    },
    /// A list item.
    Item {
        /// Its number in an ordered list.
        number: Option<u64>,
        /// A task's box.
        checked: Option<bool>,
    },
    /// A code block.
    Code {
        /// Its language (may be empty).
        language: String,
    },
    /// A thematic break.
    Rule,
    /// A table (its rows: the header first).
    Table,
}

/// One block of an answer.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct MdBlock {
    /// What it is.
    pub kind: MdKind,
    /// Its text.
    pub spans: Vec<MdSpan>,
    /// How deep in lists (0: none).
    pub depth: u8,
    /// Inside a quote.
    pub quote: bool,
    /// A table's rows.
    pub rows: Vec<MdRow>,
}

fn span_out(s: Span) -> MdSpan {
    MdSpan { text: s.text, bold: s.bold, italic: s.italic, code: s.code, strike: s.strike, link: s.link, cite: s.cite }
}

fn block_out(b: Block) -> MdBlock {
    MdBlock {
        kind: match b.kind {
            BlockKind::Paragraph => MdKind::Paragraph,
            BlockKind::Heading(level) => MdKind::Heading { level },
            BlockKind::Item { number, checked } => MdKind::Item { number, checked },
            BlockKind::Code(language) => MdKind::Code { language },
            BlockKind::Rule => MdKind::Rule,
            BlockKind::Table => MdKind::Table,
        },
        spans: b.spans.into_iter().map(span_out).collect(),
        depth: b.depth,
        quote: b.quote,
        rows: b
            .rows
            .into_iter()
            .map(|r| MdRow {
                cells: r.into_iter().map(|c| MdCell { spans: c.into_iter().map(span_out).collect() }).collect(),
            })
            .collect(),
    }
}

/// The Markdown of `text` as blocks (no citations): for text the apps
/// show that is not an answer (a proposal's Markdown field).
#[uniffi::export]
pub fn copilot_markdown(text: String) -> Vec<MdBlock> {
    core_copilot::markdown::blocks(&text, 0).into_iter().map(block_out).collect()
}

/// A step's mark in the Summary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum CopilotStepIcon {
    /// The web, papers.
    Globe,
    /// A search.
    Search,
    /// Mail.
    Mail,
    /// Events, tasks, invitations.
    Calendar,
    /// Pictures, pages, presentations.
    Picture,
    /// Files and the rest.
    File,
}

/// One row of the Summary's timeline.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum CopilotSummaryRow {
    /// A step.
    Step {
        /// Its mark.
        icon: CopilotStepIcon,
        /// What it did ("Searched the web"), or its line while running.
        title: String,
        /// Its own line (may be empty).
        subtitle: String,
        /// Still running.
        running: bool,
    },
    /// A thought.
    Thought {
        /// Its first line.
        first: String,
        /// The rest, shown on a tap (may be empty).
        rest: String,
    },
    /// Thinking now (last, while it works).
    Thinking,
}

fn row_out(r: SummaryRow) -> CopilotSummaryRow {
    match r {
        SummaryRow::Step { icon, title, subtitle, running } => CopilotSummaryRow::Step {
            icon: match icon {
                StepIcon::Globe => CopilotStepIcon::Globe,
                StepIcon::Search => CopilotStepIcon::Search,
                StepIcon::Mail => CopilotStepIcon::Mail,
                StepIcon::Calendar => CopilotStepIcon::Calendar,
                StepIcon::Picture => CopilotStepIcon::Picture,
                StepIcon::File => CopilotStepIcon::File,
            },
            title,
            subtitle,
            running,
        },
        SummaryRow::Thought { first, rest } => CopilotSummaryRow::Thought { first, rest },
        SummaryRow::Thinking => CopilotSummaryRow::Thinking,
    }
}

/// What kind of result card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum CopilotCardKind {
    /// A figure, chart or picture.
    Picture,
    /// An interactive page.
    Page,
    /// A file made and saved.
    File,
    /// A presentation, report or infographic.
    Made,
}

/// A result's card.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CopilotCard {
    /// Its kind.
    pub kind: CopilotCardKind,
    /// Its identity in the turn.
    pub id: String,
    /// Its key on Hearth (`copilot.picture`, `.page`, `.made`).
    pub key: String,
    /// For a made thing: `presentation`, `report` or `infographic`.
    pub made: String,
    /// Its title.
    pub title: String,
    /// The file it was saved as (0: none).
    pub file: i64,
    /// Where in Files (may be empty).
    pub path: String,
    /// A picture's size in pixels.
    pub width: u32,
    /// A picture's size in pixels.
    pub height: u32,
    /// A figure (light and dark versions).
    pub figure: bool,
    /// A file's line.
    pub detail: String,
}

/// A proposal's field.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CopilotField {
    /// Its label.
    pub label: String,
    /// Its value.
    pub value: String,
}

/// A proposal waiting for the person.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CopilotProposal {
    /// Hearth's id.
    pub id: i64,
    /// What will be done.
    pub summary: String,
    /// `pending`, `done`, `declined`, `failed`.
    pub state: String,
    /// Its fields.
    pub fields: Vec<CopilotField>,
    /// What came of it.
    pub result: String,
    /// Where what it made is.
    pub link: String,
}

/// One part of a turn.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum CopilotPart {
    /// Steps and thoughts (drawn only with Show steps: Listed).
    Activity {
        /// Its one line.
        line: String,
        /// Its rows.
        rows: Vec<CopilotSummaryRow>,
    },
    /// The answer's words.
    Answer {
        /// The item's id.
        id: String,
        /// Its Markdown.
        blocks: Vec<MdBlock>,
        /// The sources it cites, numbered as shown.
        cited: Vec<CopilotSource>,
        /// The text (for Copy).
        text: String,
    },
    /// A result's card.
    Card {
        /// The card.
        card: CopilotCard,
    },
    /// A proposal's card.
    Proposal {
        /// The card.
        proposal: CopilotProposal,
    },
}

fn part_out(p: Part) -> CopilotPart {
    match p {
        Part::Activity { line, rows } => CopilotPart::Activity { line, rows: rows.into_iter().map(row_out).collect() },
        Part::Answer { id, blocks, cited, text } => CopilotPart::Answer {
            id,
            blocks: blocks.into_iter().map(block_out).collect(),
            cited: cited
                .into_iter()
                .map(|s| CopilotSource {
                    n: s.n as u32,
                    kind: s.kind,
                    title: s.title,
                    detail: s.detail.unwrap_or_default(),
                    link: s.link,
                })
                .collect(),
            text,
        },
        Part::Result(c) => CopilotPart::Card {
            card: CopilotCard {
                kind: match c.kind {
                    ResultKind::Picture => CopilotCardKind::Picture,
                    ResultKind::Page => CopilotCardKind::Page,
                    ResultKind::File => CopilotCardKind::File,
                    ResultKind::Made => CopilotCardKind::Made,
                },
                id: c.id,
                key: c.key,
                made: c.made,
                title: c.title,
                file: c.file,
                path: c.path,
                width: c.width,
                height: c.height,
                figure: c.figure,
                detail: c.detail,
            },
        },
        Part::Action(a) => CopilotPart::Proposal {
            proposal: CopilotProposal {
                id: a.id,
                summary: a.summary,
                state: a.state,
                fields: a.fields.into_iter().map(|(label, value)| CopilotField { label, value }).collect(),
                result: a.result,
                link: a.link,
            },
        },
    }
}

/// A turn as drawn.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CopilotTurn {
    /// The question's id (negative while new): the turn's identity.
    pub key: i64,
    /// The question.
    pub question: String,
    /// The names of the files attached to it.
    pub attachments: Vec<String>,
    /// What is drawn under it, in order.
    pub parts: Vec<CopilotPart>,
    /// While written and no words show at its end: the live line.
    pub working: Option<String>,
    /// The Summary's rows.
    pub summary: Vec<CopilotSummaryRow>,
    /// Being written now.
    pub live: bool,
    /// Hearth's words when it ended badly (shown as they are).
    pub error: String,
    /// The run shown (0: not named yet).
    pub run: i64,
    /// It ended before it finished: Continue is offered.
    pub unfinished: bool,
}

fn turn_out(v: view::TurnView) -> CopilotTurn {
    CopilotTurn {
        key: v.key,
        question: v.question,
        attachments: v.attachments,
        parts: v.parts.into_iter().map(part_out).collect(),
        working: v.working,
        summary: v.summary.into_iter().map(row_out).collect(),
        live: v.live,
        error: v.error,
        run: v.run,
        unfinished: v.unfinished,
    }
}

/// A chat's turns as drawn.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CopilotThread {
    /// Hearth's id.
    pub id: i64,
    /// Its title.
    pub title: String,
    /// The turns, oldest first.
    pub turns: Vec<CopilotTurn>,
    /// Older turns are on Hearth (`older` brings them).
    pub more: bool,
    /// An answer is being written elsewhere.
    pub busy: bool,
}

fn thread_out(t: &Thread) -> CopilotThread {
    CopilotThread {
        id: t.id,
        title: t.title.clone(),
        turns: t.turns.iter().map(|x| turn_out(view::turn_view(x, &t.sources, false, ""))).collect(),
        more: t.more,
        busy: t.busy,
    }
}

/// A turn as it streams.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CopilotUpdate {
    /// The chat (Hearth names a new chat with its first event).
    pub chat: i64,
    /// Its title.
    pub title: String,
    /// Where the turn goes among the thread's turns (it replaces those
    /// from here on).
    pub cut: u32,
    /// The turn as it is now.
    pub turn: CopilotTurn,
    /// The stream has ended; `thread` is the chat as Hearth keeps it
    /// (none when it could not be read: the turn as streamed stays).
    pub finished: bool,
    /// The settled chat.
    pub thread: Option<CopilotThread>,
}

fn update_out(s: Snapshot) -> CopilotUpdate {
    let live = !s.live.done;
    CopilotUpdate {
        chat: s.chat,
        title: s.title,
        cut: s.live.cut as u32,
        turn: turn_out(view::turn_view(&s.live.turn, &s.sources, live, &s.live.error)),
        finished: s.finished,
        thread: s.settled.as_ref().map(thread_out),
    }
}

/// A turn being written.
#[derive(uniffi::Object)]
pub struct CopilotRun {
    inner: Arc<core_copilot::Run>,
}

#[uniffi::export(async_runtime = "tokio")]
impl CopilotRun {
    /// The turn once it changed since the last call (everything that came
    /// meanwhile at once: call it when ready to draw); none once the
    /// finished turn was handed over.
    pub async fn next(&self) -> Option<CopilotUpdate> {
        self.inner.next().await.map(update_out)
    }
}

/// A watch on Hearth's live event stream for turns made on the person's
/// other devices, held while a chat is open (hearth_core_copilot::watch).
#[derive(uniffi::Object)]
pub struct CopilotWatch {
    inner: core_copilot::Watch,
}

#[uniffi::export(async_runtime = "tokio")]
impl CopilotWatch {
    /// Waits for a turn made elsewhere: its chat's id, or 0 when events
    /// may have been missed (the stream was opened again): either way the
    /// app reads the chat it shows if it is that one. Offline is the
    /// error; wait a little and ask again.
    pub async fn changed(&self) -> Result<i64, CoreError> {
        Ok(self.inner.changed().await?)
    }
}

/// The Copilot of the signed-in account.
#[derive(uniffi::Object)]
pub struct Copilot {
    inner: Arc<core_copilot::Copilot>,
    api: Client,
    /// Told when a call finds the session gone (it signs the app out as
    /// every Hearth call does).
    hearth: Weak<Hearth>,
}

impl Copilot {
    fn check<T>(&self, r: Result<T, core_copilot::Error>) -> Result<T, CoreError> {
        let r = r.map_err(CoreError::from);
        if let (Err(e @ (CoreError::SignedOut | CoreError::Wiped)), Some(h)) = (&r, self.hearth.upgrade()) {
            h.session_gone(matches!(e, CoreError::Wiped));
        }
        r
    }

    /// The chat's thread as kept, and the index of the turn whose
    /// question is `key`.
    fn turn_at(&self, chat: i64, key: i64) -> Result<(Thread, usize), CoreError> {
        let t = self
            .inner
            .thread(chat)?
            .ok_or_else(|| CoreError::Internal { message: "chat not on this device".into() })?;
        let at = t
            .turns
            .iter()
            .position(|x| x.key == key)
            .ok_or_else(|| CoreError::Internal { message: "no such turn".into() })?;
        Ok((t, at))
    }

    async fn start(&self, t: &Thread, cut: usize, ask: Ask) -> Result<Arc<CopilotRun>, CoreError> {
        let r = self.inner.start(&self.api, t, cut, ask).await;
        Ok(Arc::new(CopilotRun { inner: self.check(r)? }))
    }
}

#[uniffi::export]
impl Hearth {
    /// The Copilot of the signed-in account (SignedOut without one).
    pub fn copilot(self: Arc<Self>) -> Result<Arc<Copilot>, CoreError> {
        let account = self.session.account().ok_or(CoreError::SignedOut)?;
        let store = self.account_store(account.user_id)?;
        let inner = Arc::new(core_copilot::Copilot::new(store, self.account_dir(account.user_id)));
        Ok(Arc::new(Copilot { inner, api: self.session.api().clone(), hearth: Arc::downgrade(&self) }))
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl Copilot {
    /// A page of the chats from the device, pinned first, then newest.
    pub fn chats(&self, limit: u32, offset: u32) -> Result<Vec<CopilotChat>, CoreError> {
        Ok(self
            .inner
            .chats(limit as i64, offset as i64)?
            .into_iter()
            .map(|r| CopilotChat { id: r.id, title: r.title, pinned: r.pinned, updated_ms: r.updated })
            .collect())
    }

    /// How many chats are kept.
    pub fn chat_count(&self) -> Result<u32, CoreError> {
        Ok(self.inner.chat_count()? as u32)
    }

    /// The list from Hearth, kept; answers whether it changed.
    pub async fn refresh_chats(&self) -> Result<bool, CoreError> {
        let r = self.inner.refresh_chats(&self.api).await;
        self.check(r)
    }

    /// A chat's turns from the device.
    pub fn thread(&self, id: i64) -> Result<Option<CopilotThread>, CoreError> {
        Ok(self.inner.thread(id)?.as_ref().map(thread_out))
    }

    /// A chat's newest turns from Hearth, kept.
    pub async fn refresh_thread(&self, id: i64) -> Result<CopilotThread, CoreError> {
        let r = self.inner.refresh_thread(&self.api, id).await;
        Ok(thread_out(&self.check(r)?))
    }

    /// The turns above the first one kept.
    pub async fn older(&self, id: i64) -> Result<CopilotThread, CoreError> {
        let r = self.inner.older(&self.api, id).await;
        Ok(thread_out(&self.check(r)?))
    }

    /// Deletes a chat.
    pub async fn delete(&self, id: i64) -> Result<(), CoreError> {
        let r = self.inner.delete(&self.api, id).await;
        self.check(r)
    }

    /// Stops the answer being written in a chat.
    pub async fn stop(&self, id: i64) -> Result<(), CoreError> {
        let r = self.inner.stop(&self.api, id).await;
        self.check(r)
    }

    /// The settings and models as last read.
    pub fn prefs(&self) -> Result<CopilotPrefs, CoreError> {
        Ok(self.inner.prefs()?.into())
    }

    /// The settings and models from Hearth, kept.
    pub async fn refresh_prefs(&self) -> Result<CopilotPrefs, CoreError> {
        let r = self.inner.refresh_prefs(&self.api).await;
        Ok(self.check(r)?.into())
    }

    /// Settings' Show steps, on Hearth (the web follows it).
    pub async fn set_steps(&self, steps: CopilotSteps) -> Result<CopilotPrefs, CoreError> {
        let r = self.inner.set_steps(&self.api, steps.hearth()).await;
        Ok(self.check(r)?.into())
    }

    /// Attaches a file of Files (its id) to the next question.
    pub async fn attach(&self, file: i64) -> Result<CopilotAttachment, CoreError> {
        let r = self.inner.attach(&self.api, file).await;
        let a = self.check(r)?;
        Ok(CopilotAttachment { id: a.id, name: a.name, kind: a.kind })
    }

    /// Takes an attachment off before sending.
    pub async fn unattach(&self, id: i64) -> Result<(), CoreError> {
        let r = self.inner.unattach(&self.api, id).await;
        self.check(r)
    }

    /// A page's HTML, for an isolated web view (scripts on; no network,
    /// no session).
    pub async fn page(&self, key: String) -> Result<String, CoreError> {
        let r = self.inner.page(&self.api, &key).await;
        self.check(r)
    }

    /// A picture's file on the device (a figure's dark version on dark).
    pub async fn picture(&self, key: String, dark: bool) -> Result<String, CoreError> {
        let r = self.inner.picture(&self.api, &key, dark).await;
        Ok(self.check(r)?.to_string_lossy().into_owned())
    }

    /// A presentation's, report's or infographic's state.
    pub async fn made(&self, kind: String, key: String) -> Result<CopilotMade, CoreError> {
        let r = self.inner.made(&self.api, &kind, &key).await;
        let m = self.check(r)?;
        Ok(CopilotMade { title: m.title, status: m.status, saved: m.saved })
    }

    /// Sends a question in chat `chat` (0: a new chat) after its last
    /// turn (Hearth's newest, if another device asked meanwhile). A
    /// refusal (the chat is busy, the Copilot is off) is the error, and
    /// the words go back to the field.
    pub async fn send(
        &self,
        chat: i64,
        text: String,
        model: String,
        attachments: Vec<i64>,
    ) -> Result<Arc<CopilotRun>, CoreError> {
        let t = if chat == 0 { Thread::default() } else { self.inner.thread(chat)?.unwrap_or_default() };
        let t = Thread { id: chat, ..t };
        let seen = hearth_core_copilot::run::seen(&t);
        let cut = t.turns.len();
        self.start(&t, cut, Ask::Send { text, model, attachments, seen }).await
    }

    /// A watch for turns made on the person's other devices (its stream
    /// opens on the first call to changed).
    pub fn watch(&self) -> Arc<CopilotWatch> {
        Arc::new(CopilotWatch { inner: core_copilot::Watch::new(self.inner.clone(), self.api.clone()) })
    }

    /// Answers the question of turn `key` again (with `model`; empty: the
    /// person's).
    pub async fn again(&self, chat: i64, key: i64, model: String) -> Result<Arc<CopilotRun>, CoreError> {
        let (t, at) = self.turn_at(chat, key)?;
        self.start(&t, at, Ask::Again { message: key, model }).await
    }

    /// Goes on with turn `key`'s answer that ended before it finished.
    pub async fn go_on(&self, chat: i64, key: i64) -> Result<Arc<CopilotRun>, CoreError> {
        let (t, at) = self.turn_at(chat, key)?;
        let run = t.turns[at].run().map(|r| r.id).ok_or_else(|| CoreError::Internal { message: "no run".into() })?;
        self.start(&t, at, Ask::Continue { run }).await
    }

    /// Confirms or declines a proposal of turn `key`; the turn goes on.
    pub async fn decide(&self, chat: i64, key: i64, action: i64, yes: bool) -> Result<Arc<CopilotRun>, CoreError> {
        let (t, at) = self.turn_at(chat, key)?;
        self.start(&t, at, Ask::Decide { action, yes }).await
    }
}
