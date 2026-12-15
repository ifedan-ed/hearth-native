//! The Copilot part of the interface: the chats and a chat's turns (from
//! the device first) with their history (folders, projects, search,
//! rename, pin, move, archive, share), a turn as it streams
//! ([`CopilotRun`]: a question, an edit, a branch, an answer again, gone
//! on with, a proposal decided), the versions shown, the person's Copilot
//! settings and the models, files attached from Files or the device, what
//! the Copilot made (cards, saving, downloads), an answer saved or read
//! aloud. Records only; the logic is hearth-core-copilot's.

use super::{CoreError, Hearth};
use hearth_core_api::Client;
use hearth_core_copilot::chats::{Change, Show};
use hearth_core_copilot::made::{MadeKind, Saved};
use hearth_core_copilot::markdown::{Block, BlockKind, Span};
use hearth_core_copilot::run::{Ask, Place, Question, Snapshot};
use hearth_core_copilot::view::{self, Part, Position, ResultKind, StepIcon, SummaryRow};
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
    /// The chat folder it is in (0: none).
    pub folder: i64,
    /// Its shared link's token (empty: not shared).
    pub share: String,
}

fn chat_out(r: hearth_core_store::CopilotChatRow) -> CopilotChat {
    CopilotChat { id: r.id, title: r.title, pinned: r.pinned, updated_ms: r.updated, folder: r.folder, share: r.share }
}

/// A chat a search found.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CopilotFound {
    /// The chat.
    pub chat: CopilotChat,
    /// The words around what matched, the match marked `<<like this>>`
    /// (empty: the title matched).
    pub snippet: String,
}

/// A chat folder; a project when it has instructions or files.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CopilotFolder {
    /// Hearth's id.
    pub id: i64,
    /// Its name.
    pub name: String,
    /// The project's instructions (empty: none).
    pub instructions: String,
    /// The project's files.
    pub files: Vec<CopilotProjectFile>,
}

/// A file a project names.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CopilotProjectFile {
    /// Its id in Files.
    pub id: i64,
    /// Its name.
    pub name: String,
    /// Its path in Files.
    pub path: String,
}

fn folders_out(f: Vec<hearth_core_copilot::chats::Folder>) -> Vec<CopilotFolder> {
    f.into_iter()
        .map(|f| CopilotFolder {
            id: f.id,
            name: f.name,
            instructions: f.instructions,
            files: f.files.into_iter().map(|(id, name, path)| CopilotProjectFile { id, name, path }).collect(),
        })
        .collect()
}

/// A change to a chat (none: as it is).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CopilotChatChange {
    /// A new title.
    pub title: Option<String>,
    /// Pinned or not.
    pub pinned: Option<bool>,
    /// The folder to put it in (0: out of any folder).
    pub folder: Option<i64>,
    /// Archived or not.
    pub archived: Option<bool>,
}

/// A chat someone shared by link, read only.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CopilotShared {
    /// Its turns.
    pub thread: CopilotThread,
    /// Whose it is.
    pub owner: String,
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
    /// An image model is offered (the composer's Make pictures switch).
    pub images: bool,
    /// The person's Make pictures setting (the switch's start).
    pub pictures: bool,
}

impl From<core_copilot::Prefs> for CopilotPrefs {
    fn from(p: core_copilot::Prefs) -> Self {
        CopilotPrefs {
            available: p.available,
            steps: CopilotSteps::of(&p.steps),
            mine: p.mine,
            models: p.models.into_iter().map(|(name, vision)| CopilotModelChoice { name, vision }).collect(),
            images: p.images,
            pictures: p.pictures,
        }
    }
}

/// The person's whole Copilot settings (Settings > Copilot), as Hearth
/// keeps them; the web's settings page shows the same.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CopilotSetup {
    /// The Copilot is on for the person.
    pub available: bool,
    /// The model answering by default (`instance`: the organisation's).
    pub model: String,
    /// The organisation's model.
    pub default_model: String,
    /// The models one may choose.
    pub models: Vec<String>,
    /// The image model may make pictures.
    pub make_pictures: bool,
    /// The image model (`instance`: the organisation's).
    pub image_model: String,
    /// The organisation's image model (empty: none offered).
    pub default_image_model: String,
    /// The image models one may choose.
    pub image_models: Vec<String>,
    /// Web search on for the person.
    pub web_search: bool,
    /// The organisation turned web search on.
    pub web_search_possible: bool,
    /// Show steps.
    pub steps: CopilotSteps,
    /// Instructions given in every chat.
    pub instructions: String,
    /// The Copilot remembers things between chats.
    pub memory_on: bool,
    /// What it remembers.
    pub memory: String,
    /// The read-aloud model (`reader`: the person's Reader voice).
    pub voice_model: String,
    /// The voice.
    pub voice: String,
    /// The Copilot may use Mail.
    pub mail: bool,
    /// It may use Files.
    pub files: bool,
    /// It may use Calendar, contacts and tasks.
    pub calendar: bool,
    /// It may use Notes.
    pub notes: bool,
    /// It drafts replies to new mail.
    pub draft_replies: bool,
}

fn setup_out(s: hearth_core_api::types::CopilotSettings) -> CopilotSetup {
    CopilotSetup {
        available: s.available,
        model: s.model,
        default_model: s.default_model,
        models: s.models,
        make_pictures: s.make_pictures,
        image_model: s.image_model,
        default_image_model: s.default_image_model,
        image_models: s.image_models,
        web_search: s.web_search,
        web_search_possible: s.web_search_possible,
        steps: CopilotSteps::of(&s.steps),
        instructions: s.instructions,
        memory_on: s.memory_on,
        memory: s.memory,
        voice_model: s.voice_model,
        voice: s.voice,
        mail: s.mail,
        files: s.files,
        calendar: s.calendar,
        notes: s.notes,
        draft_replies: s.draft_replies,
    }
}

/// A change to the settings (none: as it is); each applies from the next
/// question.
#[derive(Debug, Clone, PartialEq, Default, uniffi::Record)]
pub struct CopilotSetupChange {
    /// The model (`instance`: the organisation's).
    pub model: Option<String>,
    /// Make pictures.
    pub make_pictures: Option<bool>,
    /// The image model (`instance`: the organisation's).
    pub image_model: Option<String>,
    /// Web search.
    pub web_search: Option<bool>,
    /// Show steps.
    pub steps: Option<CopilotSteps>,
    /// Instructions.
    pub instructions: Option<String>,
    /// Use memory.
    pub memory_on: Option<bool>,
    /// What it remembers (empty: forget everything).
    pub memory: Option<String>,
    /// The read-aloud model (`reader`: the person's Reader voice).
    pub voice_model: Option<String>,
    /// The voice.
    pub voice: Option<String>,
    /// May use Mail.
    pub mail: Option<bool>,
    /// May use Files.
    pub files: Option<bool>,
    /// May use Calendar, contacts and tasks.
    pub calendar: Option<bool>,
    /// May use Notes.
    pub notes: Option<bool>,
    /// Draft replies to new mail.
    pub draft_replies: Option<bool>,
}

/// A read-aloud model with its voices (the Reader's, Hearth's
/// `/reader/models`).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CopilotVoiceModel {
    /// Its name.
    pub name: String,
    /// Its voices.
    pub voices: Vec<CopilotVoice>,
}

/// A voice.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CopilotVoice {
    /// Hearth's id.
    pub id: String,
    /// Its name as shown.
    pub label: String,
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

/// A presentation's, report's or infographic's state, as the card shows
/// it.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CopilotMade {
    /// Its title.
    pub title: String,
    /// `building`, `done` or `failed`.
    pub status: String,
    /// The card's one line of state.
    pub line: String,
    /// The file it was saved as (0: not saved).
    pub saved: i64,
    /// The person's own (Save and the theme only then).
    pub mine: bool,
    /// The slides (sources last) or sections.
    pub parts: Vec<CopilotMadePart>,
    /// A presentation's theme now.
    pub theme: String,
    /// The themes it may switch to.
    pub themes: Vec<CopilotTheme>,
    /// An infographic's width (its picture's shape).
    pub width: f64,
    /// An infographic's height.
    pub height: f64,
}

/// A slide or a section.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CopilotMadePart {
    /// Its title.
    pub title: String,
    /// Written.
    pub ready: bool,
    /// A slide's version (names its picture).
    pub version: String,
    /// A section's first words or what it holds.
    pub detail: String,
}

/// A presentation theme.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CopilotTheme {
    /// Hearth's id.
    pub id: String,
    /// Its name.
    pub name: String,
}

fn made_out(m: hearth_core_copilot::made::Made) -> CopilotMade {
    CopilotMade {
        title: m.title,
        status: m.status,
        line: m.line,
        saved: m.saved,
        mine: m.mine,
        parts: m
            .parts
            .into_iter()
            .map(|p| CopilotMadePart { title: p.title, ready: p.ready, version: p.version, detail: p.detail })
            .collect(),
        theme: m.theme,
        themes: m.themes.into_iter().map(|t| CopilotTheme { id: t.id, name: t.name }).collect(),
        width: m.width,
        height: m.height,
    }
}

/// A file saved to Files.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CopilotSaved {
    /// Its id in Files.
    pub id: i64,
    /// Its path.
    pub path: String,
}

fn saved_out(s: Saved) -> CopilotSaved {
    CopilotSaved { id: s.id, path: s.path }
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

/// An answer's Markdown as the pieces Read aloud says, in order (no code,
/// no citation numbers; cut at sentence ends).
#[uniffi::export]
pub fn copilot_speech_pieces(markdown: String) -> Vec<String> {
    core_copilot::speech::pieces(&core_copilot::speech::speakable(&markdown))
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
    /// A document's Markdown, drawn formatted at the card's width.
    pub markdown: bool,
    /// An SVG drawing Hearth cleaned, drawn as a picture (the isolated
    /// web view), never as text.
    pub picture: bool,
}

/// A proposal waiting for the person.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CopilotProposal {
    /// Hearth's id.
    pub id: i64,
    /// The tool proposing it (`edit_file`, `edit_space_page`: its
    /// "Changes" field is a unified diff; `write_svg`: its "Drawing" an
    /// SVG picture).
    pub tool: String,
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
                tool: a.tool,
                summary: a.summary,
                state: a.state,
                fields: a
                    .fields
                    .into_iter()
                    .map(|f| CopilotField { label: f.label, value: f.value, markdown: f.markdown, picture: f.picture })
                    .collect(),
                result: a.result,
                link: a.link,
            },
        },
    }
}

/// Where a question's version or an answer is among its siblings ("2 /
/// 3"), and the ids the arrows go to (0: none that way).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct CopilotPosition {
    /// From 1.
    pub at: u32,
    /// How many.
    pub of: u32,
    /// The previous one's id (0: none).
    pub prev: i64,
    /// The next one's id (0: none).
    pub next: i64,
}

fn position_out(p: Position) -> CopilotPosition {
    CopilotPosition { at: p.at, of: p.of, prev: p.prev, next: p.next }
}

/// A turn as drawn.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CopilotTurn {
    /// The question's id, the turn's identity: negative only until Hearth
    /// names a new question, then the same while written and once kept.
    pub key: i64,
    /// The question.
    pub question: String,
    /// The files attached to it.
    pub attachments: Vec<CopilotAttachment>,
    /// The question's versions (edits), when it has more than one; the
    /// arrows go to a message id.
    pub versions: Option<CopilotPosition>,
    /// The question's answers, when it has more than one; the arrows go to
    /// a run.
    pub answers: Option<CopilotPosition>,
    /// The model that answered (empty: not yet named).
    pub model: String,
    /// When its first word came, milliseconds (0: not known).
    pub first_ms: i64,
    /// The answer was stopped.
    pub stopped: bool,
    /// Why the answer failed, in Hearth's words (empty: it did not).
    pub failed: String,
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
        attachments: v
            .attachments
            .into_iter()
            .map(|a| CopilotAttachment { id: a.id, name: a.name, kind: a.kind })
            .collect(),
        versions: v.versions.map(position_out),
        answers: v.answers.map(position_out),
        model: v.model,
        first_ms: v.first_ms,
        stopped: v.stopped,
        failed: v.failed,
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

/// A question as the composer sends it.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CopilotQuestion {
    /// Its words.
    pub text: String,
    /// The model (empty: the person's).
    pub model: String,
    /// Attachments' ids.
    pub attachments: Vec<i64>,
    /// The image model may make pictures for it (none: the person's
    /// setting).
    pub pictures: Option<bool>,
    /// A new chat's folder (0: none).
    pub folder: i64,
    /// Edit: the turn (its key) whose question this is a new version of
    /// (0: none).
    pub edit: i64,
    /// Branch from here: the turn (its key) whose answer this follows (0:
    /// the chat's end).
    pub after: i64,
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
        Ok(self.inner.chats(limit as i64, offset as i64)?.into_iter().map(chat_out).collect())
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

    /// A presentation's, report's or infographic's state (`kind`:
    /// `presentation`, `report`, `infographic`).
    pub async fn made(&self, kind: String, key: String) -> Result<CopilotMade, CoreError> {
        let k = MadeKind::of(&kind)?;
        let r = self.inner.made(&self.api, k, &key).await;
        Ok(made_out(self.check(r)?))
    }

    /// Saves a presentation, report or infographic to Files.
    pub async fn save_made(&self, kind: String, key: String) -> Result<CopilotSaved, CoreError> {
        let k = MadeKind::of(&kind)?;
        let r = self.inner.save_made(&self.api, k, &key).await;
        Ok(saved_out(self.check(r)?))
    }

    /// Switches a presentation to another theme.
    pub async fn retheme(&self, key: String, theme: String) -> Result<CopilotMade, CoreError> {
        let r = self.inner.retheme(&self.api, &key, &theme).await;
        Ok(made_out(self.check(r)?))
    }

    /// A presentation's slide `n` (from 1) as an SVG file on the device.
    pub async fn slide(&self, key: String, n: u32, version: String) -> Result<String, CoreError> {
        let r = self.inner.slide(&self.api, &key, n, &version).await;
        Ok(self.check(r)?.to_string_lossy().into_owned())
    }

    /// An infographic's poster as an SVG file on the device.
    pub async fn poster(&self, key: String) -> Result<String, CoreError> {
        let r = self.inner.poster(&self.api, &key).await;
        Ok(self.check(r)?.to_string_lossy().into_owned())
    }

    /// A made thing's download (.pptx, .docx, the poster) as a file on the
    /// device named after `title`, for the share sheet.
    pub async fn made_file(&self, kind: String, key: String, title: String) -> Result<String, CoreError> {
        let k = MadeKind::of(&kind)?;
        let r = self.inner.made_file(&self.api, k, &key, &title).await;
        Ok(self.check(r)?.to_string_lossy().into_owned())
    }

    /// A picture's full file on the device named after `title`, for the
    /// share sheet.
    pub async fn picture_file(&self, key: String, title: String) -> Result<String, CoreError> {
        let r = self.inner.picture_file(&self.api, &key, &title).await;
        Ok(self.check(r)?.to_string_lossy().into_owned())
    }

    /// Saves a picture the Copilot made to Files.
    pub async fn save_picture(&self, key: String) -> Result<CopilotSaved, CoreError> {
        let r = self.inner.save_picture(&self.api, &key).await;
        Ok(saved_out(self.check(r)?))
    }

    /// Saves a page the Copilot made to Files.
    pub async fn save_page(&self, key: String) -> Result<CopilotSaved, CoreError> {
        let r = self.inner.save_page(&self.api, &key).await;
        Ok(saved_out(self.check(r)?))
    }

    /// Uploads a file of the device (`path`; a photo, a document) to
    /// attach to the next question, kept in Files' "Copilot uploads".
    pub async fn upload(&self, path: String, name: String, mime: String) -> Result<CopilotAttachment, CoreError> {
        let r = self.inner.upload(&self.api, std::path::Path::new(&path), &name, &mime).await;
        let a = self.check(r)?;
        Ok(CopilotAttachment { id: a.id, name: a.name, kind: a.kind })
    }

    /// An attached picture's preview (longest side `side` pixels) as a
    /// file on the device.
    pub async fn preview(&self, attachment: i64, side: u32) -> Result<String, CoreError> {
        let r = self.inner.preview(&self.api, attachment, side).await;
        Ok(self.check(r)?.to_string_lossy().into_owned())
    }

    /// Saves an answer (its run) with its sources to the top of Files as
    /// `md`, `pdf`, `docx`, `pptx` or `xlsx`.
    pub async fn save_answer(&self, chat: i64, run: i64, format: String) -> Result<CopilotSaved, CoreError> {
        let r = self.inner.save_answer(&self.api, chat, run, &format).await;
        Ok(saved_out(self.check(r)?))
    }

    /// A piece of an answer spoken in the person's voice: an audio file on
    /// the device.
    pub async fn speech(&self, text: String) -> Result<String, CoreError> {
        let r = self.inner.speech(&self.api, &text).await;
        Ok(self.check(r)?.to_string_lossy().into_owned())
    }

    /// An answer's text with its numbered sources under it, for Copy (the
    /// web's: "Sources" then "[n] title, where <address>").
    pub fn answer_copy(&self, text: String, cited: Vec<CopilotSource>) -> String {
        let origin = self.api.origin();
        let refs: Vec<String> = cited
            .iter()
            .map(|s| {
                let at = if s.link.is_empty() {
                    String::new()
                } else if s.link.starts_with('/') {
                    format!(" <{origin}{}>", s.link)
                } else {
                    format!(" <{}>", s.link)
                };
                let detail = if s.detail.is_empty() { String::new() } else { format!(", {}", s.detail) };
                format!("[{}] {}{detail}{at}", s.n, s.title)
            })
            .collect();
        if refs.is_empty() { text } else { format!("{text}\n\nSources\n{}", refs.join("\n")) }
    }

    /// The person's whole settings, from Hearth.
    pub async fn setup(&self) -> Result<CopilotSetup, CoreError> {
        let r = self.api.me_copilot().await.map_err(core_copilot::Error::from);
        Ok(setup_out(self.check(r)?))
    }

    /// Changes the settings; the composer's model and Show steps follow.
    pub async fn set_setup(&self, change: CopilotSetupChange) -> Result<CopilotSetup, CoreError> {
        let body = hearth_core_api::types::CopilotChange {
            model: change.model,
            make_pictures: change.make_pictures,
            image_model: change.image_model,
            web_search: change.web_search,
            steps: change.steps.map(|s| s.hearth().to_string()),
            instructions: change.instructions,
            memory_on: change.memory_on,
            memory: change.memory,
            voice_model: change.voice_model,
            voice: change.voice,
            mail: change.mail,
            files: change.files,
            calendar: change.calendar,
            notes: change.notes,
            draft_replies: change.draft_replies,
        };
        let r = self.api.me_copilot_set(&body).await.map_err(core_copilot::Error::from);
        let s = self.check(r)?;
        // The kept settings (the composer's) follow.
        let r = self.inner.refresh_prefs(&self.api).await;
        self.check(r)?;
        Ok(setup_out(s))
    }

    /// The read-aloud models and their voices.
    pub async fn voices(&self) -> Result<Vec<CopilotVoiceModel>, CoreError> {
        let r = self.api.reader_models().await.map_err(core_copilot::Error::from);
        Ok(self
            .check(r)?
            .models
            .into_iter()
            .map(|m| CopilotVoiceModel {
                name: m.name,
                voices: m.voices.into_iter().map(|v| CopilotVoice { id: v.id, label: v.label }).collect(),
            })
            .collect())
    }

    /// Renames, pins, moves or archives a chat.
    pub async fn change(&self, id: i64, change: CopilotChatChange) -> Result<CopilotChat, CoreError> {
        let c = Change { title: change.title, pinned: change.pinned, folder: change.folder, archived: change.archived };
        let r = self.inner.change(&self.api, id, c).await;
        Ok(chat_out(self.check(r)?))
    }

    /// Shares a chat by link or stops sharing it; the chat carries the
    /// link's token (the link is `<Hearth>/copilot/shared/<token>`).
    pub async fn share(&self, id: i64, on: bool) -> Result<CopilotChat, CoreError> {
        let r = self.inner.share(&self.api, id, on).await;
        Ok(chat_out(self.check(r)?))
    }

    /// The address of a shared chat's link.
    pub fn share_link(&self, token: String) -> String {
        self.api.site_url(&format!("/copilot/shared/{token}"))
    }

    /// Searches the person's chats (the archive's when `archived`); empty
    /// words list the archive.
    pub async fn search(&self, words: String, archived: bool) -> Result<Vec<CopilotFound>, CoreError> {
        let r = self.inner.search(&self.api, &words, archived).await;
        Ok(self.check(r)?.into_iter().map(|f| CopilotFound { chat: chat_out(f.chat), snippet: f.snippet }).collect())
    }

    /// The chat folders as last read.
    pub fn folders(&self) -> Result<Vec<CopilotFolder>, CoreError> {
        Ok(folders_out(self.inner.folders()?))
    }

    /// The folders from Hearth, kept.
    pub async fn refresh_folders(&self) -> Result<Vec<CopilotFolder>, CoreError> {
        let r = self.inner.refresh_folders(&self.api).await;
        Ok(folders_out(self.check(r)?))
    }

    /// Makes a folder.
    pub async fn add_folder(&self, name: String) -> Result<Vec<CopilotFolder>, CoreError> {
        let r = self.inner.add_folder(&self.api, &name).await;
        Ok(folders_out(self.check(r)?))
    }

    /// Renames a folder.
    pub async fn rename_folder(&self, id: i64, name: String) -> Result<Vec<CopilotFolder>, CoreError> {
        let r = self.inner.rename_folder(&self.api, id, &name).await;
        Ok(folders_out(self.check(r)?))
    }

    /// Deletes a folder; its chats stay.
    pub async fn remove_folder(&self, id: i64) -> Result<Vec<CopilotFolder>, CoreError> {
        let r = self.inner.remove_folder(&self.api, id).await;
        Ok(folders_out(self.check(r)?))
    }

    /// Makes a folder a project or changes one (instructions, files of
    /// Files by id).
    pub async fn set_project(
        &self,
        id: i64,
        instructions: String,
        files: Vec<i64>,
    ) -> Result<Vec<CopilotFolder>, CoreError> {
        let r = self.inner.set_project(&self.api, id, &instructions, files).await;
        Ok(folders_out(self.check(r)?))
    }

    /// Shows another version of a question (`message`) or another answer
    /// (`run`; one of the two): the chat as Hearth shows it then.
    pub async fn show(&self, chat: i64, message: i64, run: i64) -> Result<CopilotThread, CoreError> {
        let to = if message > 0 { Show::Version(message) } else { Show::Answer(run) };
        let r = self.inner.show(&self.api, chat, to).await;
        Ok(thread_out(&self.check(r)?))
    }

    /// A chat someone shared by link (its token), read only.
    pub async fn shared(&self, token: String) -> Result<CopilotShared, CoreError> {
        let r = self.inner.shared(&self.api, &token).await;
        let (t, owner) = self.check(r)?;
        Ok(CopilotShared { thread: thread_out(&t), owner })
    }

    /// Sends a question in chat `chat` (0: a new chat, in `q.folder` when
    /// it names one): at its end (after Hearth's newest answer, if another
    /// device asked meanwhile), after turn `q.after`'s answer (Branch from
    /// here), or as a new version of turn `q.edit`'s question (Edit). A
    /// refusal (the chat is busy, the Copilot is off) is the error, and
    /// the words go back to the field.
    pub async fn send(&self, chat: i64, q: CopilotQuestion) -> Result<Arc<CopilotRun>, CoreError> {
        let t = if chat == 0 { Thread::default() } else { self.inner.thread(chat)?.unwrap_or_default() };
        let t = Thread { id: chat, ..t };
        let at = |key: i64| {
            t.turns
                .iter()
                .position(|x| x.key == key)
                .ok_or_else(|| CoreError::Internal { message: "no such turn".into() })
        };
        let (cut, place) = if q.edit != 0 {
            (at(q.edit)?, Place::Edit { message: q.edit })
        } else if q.after != 0 {
            let i = at(q.after)?;
            let run = t.turns[i].run().map(|r| r.id).ok_or_else(|| CoreError::Internal { message: "no run".into() })?;
            (i + 1, Place::After { run })
        } else {
            (t.turns.len(), Place::End { seen: hearth_core_copilot::run::seen(&t) })
        };
        let question = Question {
            text: q.text,
            model: q.model,
            attachments: q.attachments,
            pictures: q.pictures,
            folder: q.folder,
            place,
        };
        self.start(&t, cut, Ask::Send(question)).await
    }

    /// A watch for turns made on the person's other devices, on the
    /// account's live connection (it hears from now on). SignedOut once
    /// the account is gone.
    pub fn watch(&self) -> Result<Arc<CopilotWatch>, CoreError> {
        let h = self.hearth.upgrade().ok_or(CoreError::SignedOut)?;
        let sub = h.live_subscribe()?;
        Ok(Arc::new(CopilotWatch { inner: core_copilot::Watch::new(self.inner.clone(), sub) }))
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
