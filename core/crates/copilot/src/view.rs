//! A turn as the apps draw it, worked out once here for both.
//!
//! The chat shows no workings (Hearth's decisions.md, 2026-12-02: "No
//! workings in the Copilot's chat"): while an answer is written, one line
//! under the question (three dots, the running step's own words, a
//! chevron) that opens the Summary; once written, the answer, its result
//! cards and its proposals, with "Summary" among the answer's actions. The
//! Summary is a timeline of the steps that did not fail and the thoughts.
//! Settings' Show steps (Hearth's `steps`: collapsed, expanded, hidden)
//! picks how much of this an app draws; the parts are the same for all.
//!
//! A turn's items become parts in their order: each run of plain steps
//! and thoughts is one activity part; the answer's words, a proposal and
//! a step with a result of its own (a figure, a page) stand alone.

use crate::citeorder::renumber;
use crate::markdown::{self, Block};
use crate::ready::ready;
use crate::turn::Turn;
use hearth_core_api::types::{ChatAttachment, ChatItem, ChatSource, ToolStep};

/// The tools whose finished step is a result card in the chat (the web's
/// views/index.ts), by the card it is.
fn result_kind(tool: &str) -> Option<ResultKind> {
    Some(match tool {
        "draw_figure" | "generate_image" | "edit_image" | "chart_data" => ResultKind::Picture,
        "make_page" | "edit_page" => ResultKind::Page,
        "make_workbook" => ResultKind::File,
        "make_presentation" | "revise_presentation" | "make_report" | "make_infographic" => ResultKind::Made,
        _ => return None,
    })
}

/// A step that is a result: finished, with the data of its card.
fn is_result(s: &ToolStep) -> bool {
    s.state == "done" && s.view.as_ref().is_some_and(|v| !v.is_null()) && result_kind(&s.tool).is_some()
}

/// What kind of result card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultKind {
    /// A figure, a chart or a picture from the image model.
    Picture,
    /// An interactive page (shown in an isolated web view).
    Page,
    /// A file made and saved (a workbook).
    File,
    /// A presentation, report or infographic (built on Hearth).
    Made,
}

/// One result card.
#[derive(Debug, Clone, PartialEq)]
pub struct ResultCard {
    /// The card's kind.
    pub kind: ResultKind,
    /// The step's id (the card's identity).
    pub id: String,
    /// The result's key on Hearth (a picture's, a page's, a made thing's).
    pub key: String,
    /// For a made thing: `presentation`, `report` or `infographic`.
    pub made: String,
    /// Its title.
    pub title: String,
    /// The file it was saved as (0: none) and where.
    pub file: i64,
    /// Where in Files.
    pub path: String,
    /// A picture's size in pixels.
    pub width: u32,
    /// A picture's size in pixels.
    pub height: u32,
    /// A figure (light and dark versions) rather than a made picture.
    pub figure: bool,
    /// A file's line: what it holds.
    pub detail: String,
}

/// A proposal's field as the card shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct ActionField {
    /// Its label ("To", "Changes", "Drawing").
    pub label: String,
    /// Its value as it will be used.
    pub value: String,
    /// The value is a document's Markdown, drawn formatted at the card's
    /// width.
    pub markdown: bool,
    /// The value is an SVG drawing Hearth cleaned (no scripts, no outside
    /// references), drawn as a picture and never shown as text.
    pub picture: bool,
}

/// A proposal waiting for the person (send this mail, add this event).
#[derive(Debug, Clone, PartialEq)]
pub struct ActionCard {
    /// Hearth's id of the proposal.
    pub id: i64,
    /// The tool that proposes it (`edit_file`'s "Changes" is a diff,
    /// `write_svg`'s "Drawing" a picture; the web's views/index.ts).
    pub tool: String,
    /// What will be done, in a line.
    pub summary: String,
    /// `pending`, `done`, `declined`, `failed`.
    pub state: String,
    /// Its fields, in order.
    pub fields: Vec<ActionField>,
    /// What came of it, once decided.
    pub result: String,
    /// Where what it made is (a Hearth link), once done.
    pub link: String,
}

/// The mark of a step in the Summary, by what kind of tool it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepIcon {
    /// The web, PubMed, arXiv, preprints and papers.
    Globe,
    /// A search.
    Search,
    /// Mail.
    Mail,
    /// Events, tasks, invitations.
    Calendar,
    /// Figures, charts, pictures, pages, presentations, reports, infographics.
    Picture,
    /// Anything else (files).
    File,
}

fn icon_of(tool: &str) -> StepIcon {
    let has = |words: &[&str]| words.iter().any(|w| tool.contains(w));
    if has(&["web", "pubmed", "arxiv", "preprint", "paper"]) {
        StepIcon::Globe
    } else if has(&["search", "find"]) {
        StepIcon::Search
    } else if has(&["mail"]) {
        StepIcon::Mail
    } else if has(&["event", "calendar", "task", "invit"]) {
        StepIcon::Calendar
    } else if has(&["figure", "chart", "picture", "image", "svg", "page", "presentation", "report", "infographic"]) {
        StepIcon::Picture
    } else {
        StepIcon::File
    }
}

/// One row of the Summary's timeline.
#[derive(Debug, Clone, PartialEq)]
pub enum SummaryRow {
    /// A step: what it did ("Searched the web") over its own line (the
    /// query, the file); while it runs, its line alone.
    Step {
        /// Its mark.
        icon: StepIcon,
        /// The title.
        title: String,
        /// The line under it (may be empty).
        subtitle: String,
        /// Still running.
        running: bool,
    },
    /// A thought: its first line, the rest a tap away.
    Thought {
        /// The first line.
        first: String,
        /// The rest (may be empty).
        rest: String,
    },
    /// The model is thinking now (last, while it works and no step runs).
    Thinking,
}

/// One part of a turn, in order.
#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    /// A run of steps and thoughts: its one line ("Searched the web, read
    /// 2 files") and its rows (Show steps: Listed).
    Activity {
        /// The line.
        line: String,
        /// The rows.
        rows: Vec<SummaryRow>,
    },
    /// The answer's words.
    Answer {
        /// The item's id.
        id: String,
        /// The Markdown, as blocks (only what is ready while written).
        blocks: Vec<Block>,
        /// The sources it cites, numbered as shown.
        cited: Vec<ChatSource>,
        /// The text as written, renumbered (copy).
        text: String,
    },
    /// A result's card.
    Result(ResultCard),
    /// A proposal's card.
    Action(ActionCard),
}

/// Where a turn's shown version (or answer) is among its siblings: "2 of
/// 3", and the ids the arrows go to (0: none that way). Hearth's ids: a
/// question's message for versions, a run for answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    /// From 1.
    pub at: u32,
    /// How many there are.
    pub of: u32,
    /// The one before (0: none).
    pub prev: i64,
    /// The one after (0: none).
    pub next: i64,
}

/// Where `id` is among `ids`; none when there is only one (nothing to
/// move between) or it is not among them.
pub fn position(ids: &[i64], id: i64) -> Option<Position> {
    if ids.len() < 2 {
        return None;
    }
    let i = ids.iter().position(|x| *x == id)?;
    Some(Position {
        at: i as u32 + 1,
        of: ids.len() as u32,
        prev: if i > 0 { ids[i - 1] } else { 0 },
        next: ids.get(i + 1).copied().unwrap_or(0),
    })
}

/// A turn as drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct TurnView {
    /// The question's id: the turn's identity. Negative only until Hearth
    /// names a new question (the stream's first event); from then on the
    /// id the chat read again gives it, so an app keeps drawing the turn
    /// as one row while it is written and once it is kept (a key that
    /// changed as the answer ended had the lists draw the turn anew and
    /// lose the person's place in it).
    pub key: i64,
    /// The question.
    pub question: String,
    /// The files attached to it.
    pub attachments: Vec<ChatAttachment>,
    /// Where the question is among its versions (edits), when it has more
    /// than one.
    pub versions: Option<Position>,
    /// Where the answer shown is among the question's answers, when it has
    /// more than one.
    pub answers: Option<Position>,
    /// The model that answered (empty: not named yet).
    pub model: String,
    /// When the first word came, milliseconds after the question (0: not
    /// known).
    pub first_ms: i64,
    /// The answer was stopped.
    pub stopped: bool,
    /// Why the answer failed, in Hearth's words (empty: it did not).
    pub failed: String,
    /// What is drawn under it.
    pub parts: Vec<Part>,
    /// While the answer is written and no words show at its end: the live
    /// line ("Searching the web for ...", "Thinking").
    pub working: Option<String>,
    /// The Summary's rows (every step that did not fail and every thought).
    pub summary: Vec<SummaryRow>,
    /// Being written now.
    pub live: bool,
    /// Hearth's words when it ended badly.
    pub error: String,
    /// The run shown (0: not named yet).
    pub run: i64,
    /// It ended before it finished (a step limit, its time, stopped, cut
    /// off, failed): it can go on.
    pub unfinished: bool,
}

/// The phrase of a step for the line ("searched the web"), counted when
/// the tool ran more than once ("read 3 files").
fn line_of(items: &[&ChatItem]) -> String {
    let mut tools: Vec<(&ToolStep, usize)> = Vec::new();
    let mut steps = 0;
    for s in items.iter().filter_map(|it| it.step.as_ref()) {
        steps += 1;
        if s.state == "failed" || s.did.as_deref().unwrap_or("").is_empty() {
            continue;
        }
        match tools.iter_mut().find(|(t, _)| t.tool == s.tool) {
            Some((_, n)) => *n += 1,
            None => tools.push((s, 1)),
        }
    }
    let did: Vec<String> = tools
        .iter()
        .map(|(s, n)| match (&s.dids, *n > 1) {
            (Some(many), true) if !many.is_empty() => many.replace('#', &n.to_string()),
            _ => s.did.clone().unwrap_or_default(),
        })
        .collect();
    let mut line = did.join(", ");
    if line.is_empty() {
        line = if steps == 0 && items.iter().any(|it| it.reasoning.is_some()) {
            "Thought".into()
        } else if steps == 1 {
            "1 step".into()
        } else {
            format!("{steps} steps")
        };
    }
    capital(&line)
}

/// The live line of an activity at the end of an answer being written:
/// the step running (or the last one), or "Thinking" while the model
/// thinks.
fn now_of(items: &[&ChatItem]) -> String {
    match items.last() {
        None => "Thinking".into(),
        Some(it) if it.kind == "answer" => "Thinking".into(),
        Some(last) => items
            .iter()
            .rev()
            .find(|it| it.step.as_ref().is_some_and(|s| s.state == "running"))
            .unwrap_or(last)
            .step
            .as_ref()
            .map(|s| s.label.clone())
            .unwrap_or_else(|| "Thinking".into()),
    }
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// The Summary's rows of some items: steps that did not fail and thoughts.
fn rows_of(items: &[&ChatItem]) -> Vec<SummaryRow> {
    let mut out = Vec::new();
    for it in items {
        if let Some(s) = &it.step {
            if s.state == "failed" {
                continue;
            }
            let done = s.state == "done";
            let did = s.did.clone().unwrap_or_default();
            let (title, subtitle) = if done && !did.is_empty() {
                let note = if s.view.as_ref().is_none_or(|v| v.is_null()) {
                    s.note.clone().unwrap_or_default()
                } else {
                    String::new()
                };
                let sub: Vec<String> = [s.label.clone(), note].into_iter().filter(|x| !x.is_empty()).collect();
                (capital(&did), sub.join(" · "))
            } else {
                (s.label.clone(), String::new())
            };
            out.push(SummaryRow::Step { icon: icon_of(&s.tool), title, subtitle, running: s.state == "running" });
        } else if let Some(r) = it.reasoning.as_deref().map(str::trim).filter(|r| !r.is_empty()) {
            let (first, rest) = r.split_once('\n').unwrap_or((r, ""));
            let first = if first.trim().is_empty() { "Thought".to_string() } else { first.trim().to_string() };
            out.push(SummaryRow::Thought { first, rest: rest.trim().to_string() });
        }
    }
    out
}

/// A result step's card from its view data.
fn card_of(s: &ToolStep, kind: ResultKind) -> ResultCard {
    let v = s.view.clone().unwrap_or_default();
    let str_of = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let int_of = |k: &str| v.get(k).and_then(|x| x.as_i64()).unwrap_or(0);
    let (made, key) = ["presentation", "report", "infographic"]
        .iter()
        .find_map(|m| v.get(*m).and_then(|k| k.as_str()).map(|k| (m.to_string(), k.to_string())))
        .unwrap_or_else(|| (String::new(), str_of("key")));
    let title = match (str_of("title"), str_of("name")) {
        (t, _) if !t.is_empty() => t,
        (_, n) if !n.is_empty() => n,
        _ => s.label.clone(),
    };
    ResultCard {
        kind,
        id: s.id.clone(),
        key,
        made,
        title,
        file: int_of("file"),
        path: str_of("path"),
        width: int_of("width").clamp(0, u32::MAX as i64) as u32,
        height: int_of("height").clamp(0, u32::MAX as i64) as u32,
        figure: str_of("kind") == "figure",
        detail: str_of("detail"),
    }
}

/// Whether an item is a thought or a plain step (activity).
fn activity(it: &ChatItem) -> bool {
    match &it.step {
        Some(s) => !is_result(s),
        None => it.kind == "answer" && it.reasoning.as_deref().is_some_and(|r| !r.is_empty()),
    }
}

/// A turn as drawn. `live`: it is being written now (its last answer's
/// words only as far as they are ready); `sources`: the chat's.
pub fn turn_view(t: &Turn, sources: &[ChatSource], live: bool, error: &str) -> TurnView {
    let mut parts = Vec::new();
    let mut run: Vec<&ChatItem> = Vec::new();
    let end_run = |run: &mut Vec<&ChatItem>, parts: &mut Vec<Part>| {
        if !run.is_empty() {
            parts.push(Part::Activity { line: line_of(run), rows: rows_of(run) });
            run.clear();
        }
    };
    let last = t.items.len().saturating_sub(1);
    for (i, it) in t.items.iter().enumerate() {
        if activity(it) {
            run.push(it);
        }
        let text = it.text.as_deref().unwrap_or("");
        if it.kind == "answer" && !text.is_empty() {
            end_run(&mut run, &mut parts);
            let shown = if live && i == last { ready(text) } else { text };
            parts.push(answer_part(&it.id, shown, sources));
        } else if let Some(s) = it.step.as_ref().filter(|s| is_result(s)) {
            end_run(&mut run, &mut parts);
            parts.push(Part::Result(card_of(s, result_kind(&s.tool).unwrap_or(ResultKind::File))));
        } else if let Some(a) = &it.action {
            end_run(&mut run, &mut parts);
            parts.push(Part::Action(ActionCard {
                id: a.id,
                tool: a.tool.clone(),
                summary: a.summary.clone(),
                state: a.state.clone(),
                fields: a
                    .fields
                    .iter()
                    .map(|f| ActionField {
                        label: f.label.clone(),
                        value: f.value.clone(),
                        markdown: f.markdown.unwrap_or(false),
                        picture: f.picture.unwrap_or(false),
                    })
                    .collect(),
                result: a.result.clone().unwrap_or_default(),
                link: a.link.clone().unwrap_or_default(),
            }));
        }
    }
    // The activity at the end: the live line while it is written.
    let tail: Vec<&ChatItem> = run.clone();
    end_run(&mut run, &mut parts);
    let words_at_end = matches!(parts.last(), Some(Part::Answer { .. })) && tail.is_empty();
    let working = (live && !words_at_end).then(|| now_of(&tail));
    let all: Vec<&ChatItem> = t.items.iter().filter(|it| it.step.is_some() || it.reasoning.is_some()).collect();
    let mut summary = rows_of(&all);
    if live && !matches!(summary.last(), Some(SummaryRow::Step { running: true, .. })) {
        summary.push(SummaryRow::Thinking);
    }
    let r = t.run();
    let state = r.map(|r| r.state.as_str()).unwrap_or("");
    let meta = t.meta.as_ref();
    TurnView {
        key: if t.key < 0 { meta.map(|m| m.message).filter(|m| *m > 0).unwrap_or(t.key) } else { t.key },
        question: t.question.text.clone().unwrap_or_default(),
        attachments: t.attachments().to_vec(),
        versions: meta.and_then(|m| position(&m.versions, m.message)),
        answers: meta.and_then(|m| position(&m.runs.iter().map(|r| r.id).collect::<Vec<_>>(), m.run)),
        model: r.map(|r| r.model.clone()).unwrap_or_default(),
        first_ms: r.and_then(|r| r.first_ms).unwrap_or(0),
        stopped: !live && state == "stopped",
        failed: if !live && state == "failed" {
            r.and_then(|r| r.error.clone()).unwrap_or_default()
        } else {
            String::new()
        },
        parts,
        working,
        summary,
        live,
        error: error.to_string(),
        run: r.map(|r| r.id).unwrap_or(0),
        unfinished: !live
            && (r.is_some_and(|r| r.unfinished.as_deref().is_some_and(|u| !u.is_empty()))
                || matches!(state, "stopped" | "failed")),
    }
}

/// An answer's part: its citations numbered in reading order, its
/// Markdown as blocks.
fn answer_part(id: &str, text: &str, sources: &[ChatSource]) -> Part {
    let (text, order) = renumber(text, |n| sources.iter().any(|s| s.n == n as i64));
    let cited: Vec<ChatSource> = order
        .iter()
        .enumerate()
        .filter_map(|(i, n)| {
            sources.iter().find(|s| s.n == *n as i64).map(|s| ChatSource { n: i as i64 + 1, ..s.clone() })
        })
        .collect();
    let blocks = markdown::blocks(&text, cited.len() as u32);
    Part::Answer { id: id.to_string(), blocks, cited, text }
}
