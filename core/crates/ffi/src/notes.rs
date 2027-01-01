//! The Notes part of the interface: notebooks (made, renamed, moved and
//! deleted too), the lists and search, an
//! open page ([`NoteEditor`]), pages made, moved, deleted and pinned,
//! files and drawings of a page, converted to records UniFFI carries.
//! The logic is hearth-core-notes'.

use super::{CoreError, Hearth};
use hearth_core_api::Client;
use hearth_core_notes::blocks::Kind;
use hearth_core_notes::lines::{self, Cell, Line, Run};
use hearth_core_notes::list::{self, Group, Stamp};
use hearth_core_notes::{self as notes, PageSession};
use hearth_core_store::{NoteListed, NotePageRow, NoteScope, NoteTag};
use std::collections::HashSet;
use std::sync::Arc;

/// What the core tells the app about Notes, from any thread.
#[uniffi::export(with_foreign)]
pub trait NotesObserver: Send + Sync {
    /// The lists changed: read them again if shown.
    fn notes_changed(&self);
    /// An open page changed from elsewhere: take its changes
    /// (`NoteEditor.take_remote`).
    fn note_changed(&self, id: String);
    /// A page made on the device got Hearth's id.
    fn note_renamed(&self, from: String, to: String);
    /// A notebook or section made on the device got Hearth's id: a list
    /// showing it follows.
    fn note_folder_made(&self, from: i64, to: i64);
}

/// The adapter from the app's observer to the crate's sink.
pub(crate) struct Sink(pub(crate) Arc<std::sync::Mutex<Option<Arc<dyn NotesObserver>>>>);

impl Sink {
    fn with(&self, f: impl FnOnce(&dyn NotesObserver)) {
        let o = self.0.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(o) = o {
            f(o.as_ref());
        }
    }
}

impl notes::NotesSink for Sink {
    fn list_changed(&self) {
        self.with(|o| o.notes_changed());
    }
    fn page_changed(&self, id: &str) {
        self.with(|o| o.note_changed(id.to_string()));
    }
    fn page_renamed(&self, from: &str, to: &str) {
        self.with(|o| o.note_renamed(from.to_string(), to.to_string()));
    }
    fn folder_made(&self, from: i64, to: i64) {
        self.with(|o| o.note_folder_made(from, to));
    }
}

impl From<notes::Error> for CoreError {
    fn from(e: notes::Error) -> Self {
        match e {
            notes::Error::Api(a) => a.into(),
            notes::Error::Store(s) => CoreError::Internal { message: s.to_string() },
            notes::Error::NotFound => {
                CoreError::Refused { status: 404, code: "not_found".into(), message: "Not found".into() }
            }
            notes::Error::ReadOnly => {
                CoreError::Refused { status: 403, code: "read_only".into(), message: "Read only".into() }
            }
            notes::Error::NotOnHearth => CoreError::Offline,
            e @ notes::Error::BadName => {
                CoreError::Refused { status: 400, code: "bad_name".into(), message: e.to_string() }
            }
            e @ notes::Error::Exists => {
                CoreError::Refused { status: 409, code: "exists".into(), message: e.to_string() }
            }
            e @ notes::Error::IntoDiary => {
                CoreError::Refused { status: 400, code: "into_diary".into(), message: e.to_string() }
            }
            e @ notes::Error::BadTag => {
                CoreError::Refused { status: 400, code: "bad_tag".into(), message: e.to_string() }
            }
            notes::Error::Internal(m) => CoreError::Internal { message: m },
        }
    }
}

/// A section of a notebook.
#[derive(Debug, Clone, uniffi::Record)]
pub struct NoteSectionInfo {
    /// Hearth's id.
    pub id: i64,
    /// Its name.
    pub name: String,
    /// Its colour (`#rrggbb` or empty).
    pub color: String,
    /// The default folder, Notes (where a note made outside a folder
    /// goes): never renamed or deleted from the apps, as Apple Notes'.
    #[uniffi(default = false)]
    pub fixed: bool,
}

/// A notebook with its sections.
#[derive(Debug, Clone, uniffi::Record)]
pub struct NoteBookInfo {
    /// Hearth's id.
    pub id: i64,
    /// Its name.
    pub name: String,
    /// Its colour.
    pub color: String,
    /// Shared with the person.
    pub shared: bool,
    /// The person may add and change pages.
    pub can_edit: bool,
    /// Its sections in order.
    pub sections: Vec<NoteSectionInfo>,
    /// The Notes notebook holding the default folder: never renamed or
    /// deleted from the apps (deleting it would take the folder with it).
    #[uniffi(default = false)]
    pub fixed: bool,
    /// A diary: one page a day, shown by its calendar.
    #[uniffi(default = false)]
    pub diary: bool,
}

/// A notebook or a section, for the changes that take either.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum NoteFolderKind {
    /// A notebook.
    Notebook,
    /// A section of a notebook.
    Section,
}

impl From<NoteFolderKind> for notes::Folder {
    fn from(k: NoteFolderKind) -> Self {
        match k {
            NoteFolderKind::Notebook => notes::Folder::Notebook,
            NoteFolderKind::Section => notes::Folder::Section,
        }
    }
}

/// Which pages a list shows.
#[derive(Debug, Clone, uniffi::Enum)]
pub enum NoteScopeArg {
    /// Every page.
    All,
    /// A notebook's.
    Notebook {
        /// Its id.
        id: i64,
    },
    /// A section's.
    Section {
        /// Its id.
        id: i64,
    },
    /// A tag's (`notes_load_tag` brings them).
    Tag {
        /// The tag, without `#`.
        tag: String,
    },
}

impl From<NoteScopeArg> for NoteScope {
    fn from(s: NoteScopeArg) -> Self {
        match s {
            NoteScopeArg::All => NoteScope::All,
            NoteScopeArg::Notebook { id } => NoteScope::Book(id),
            NoteScopeArg::Section { id } => NoteScope::Section(id),
            NoteScopeArg::Tag { tag } => NoteScope::Tag(tag),
        }
    }
}

/// A tag and how many pages have it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct NoteTagInfo {
    /// The tag, without `#`.
    pub tag: String,
    /// The pages that have it, or one under it.
    pub count: u32,
}

fn tag_out(t: NoteTag) -> NoteTagInfo {
    NoteTagInfo { tag: t.tag, count: t.count as u32 }
}

/// What renaming a tag did.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct NoteTagRenamed {
    /// The new name as Hearth wrote it.
    pub tag: String,
    /// The pages changed.
    pub changed: u32,
    /// The pages that keep the old name (the person may only read them).
    pub skipped: u32,
}

/// The group a row is listed under.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum NoteGroup {
    /// Pinned.
    Pinned,
    /// Today.
    Today,
    /// Previous 7 Days.
    Previous7,
    /// Previous 30 Days.
    Previous30,
    /// A month of this year (1 to 12).
    Month {
        /// The month.
        month: u8,
    },
    /// An earlier year.
    Year {
        /// The year.
        year: i32,
    },
}

/// How a row's time is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum NoteStamp {
    /// The time of day.
    Time,
    /// The weekday.
    Weekday,
    /// The date.
    Date,
}

/// A page in a list.
#[derive(Debug, Clone, uniffi::Record)]
pub struct NoteRow {
    /// The page's id.
    pub id: String,
    /// Its title.
    pub title: String,
    /// Its first words.
    pub snippet: String,
    /// Last changed, Unix milliseconds.
    pub updated_ms: i64,
    /// Made, Unix milliseconds.
    pub created_ms: i64,
    /// Its section.
    pub section_id: i64,
    /// Its section's name.
    pub section: String,
    /// Its notebook.
    pub notebook_id: i64,
    /// Its notebook's name.
    pub notebook: String,
    /// Pinned on this device.
    pub pinned: bool,
    /// The group it is listed under.
    pub group: NoteGroup,
    /// How its time is written.
    pub stamp: NoteStamp,
    /// A diary's page: its day.
    #[uniffi(default = None)]
    pub day: Option<NoteDay>,
}

/// The day a diary's page is.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct NoteDay {
    /// The day, as `2026-12-23`.
    pub date: String,
    /// The page's title is the date, with these words after it (or none):
    /// the app writes the date out in the phone's language. None: the
    /// title is shown as it is (a subpage, or a date written out long
    /// ago).
    pub words: Option<String>,
}

fn day_of(page: &NotePageRow) -> Option<NoteDay> {
    let words = notes::diary::split_day(&page.title).map(|d| d.rest.to_string());
    (!page.day.is_empty()).then(|| NoteDay { date: page.day.clone(), words })
}

/// A month of a diary that has pages.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct NoteMonth {
    /// The month, as `2026-12`.
    pub month: String,
    /// The days of the month with a page, newest first.
    pub days: Vec<u32>,
}

fn row_of(l: NoteListed, now: i64, offset: i32) -> NoteRow {
    // A capture waiting for the inbox is listed under it already.
    let section =
        if l.page.section == notes::INBOX_PENDING { notes::QUICK_SECTION.to_string() } else { l.section_name };
    let group = match list::group_of(l.page.updated, l.pinned, now, offset) {
        Group::Pinned => NoteGroup::Pinned,
        Group::Today => NoteGroup::Today,
        Group::Previous7 => NoteGroup::Previous7,
        Group::Previous30 => NoteGroup::Previous30,
        Group::Month(m) => NoteGroup::Month { month: m },
        Group::Year(y) => NoteGroup::Year { year: y },
    };
    let stamp = match list::stamp_of(l.page.updated, now, offset) {
        Stamp::Time => NoteStamp::Time,
        Stamp::Weekday => NoteStamp::Weekday,
        Stamp::Date => NoteStamp::Date,
    };
    NoteRow {
        day: day_of(&l.page),
        id: l.page.id,
        title: l.page.title,
        snippet: l.page.snippet,
        updated_ms: l.page.updated,
        created_ms: l.page.created,
        section_id: l.page.section,
        section,
        notebook_id: l.book,
        notebook: l.book_name,
        pinned: l.pinned,
        group,
        stamp,
    }
}

/// What a line is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum NoteLineKind {
    /// Body text.
    Paragraph,
    /// A heading (`level`).
    Heading,
    /// A bulleted item.
    Bullet,
    /// A numbered item.
    Numbered,
    /// A checklist item (`checked`).
    Task,
    /// Code.
    Code,
    /// A line across.
    Rule,
    /// A table (`table`).
    Table,
    /// A picture (`src`, `name` its description).
    Image,
    /// A file (`src`, `name`).
    Attachment,
    /// A drawing (`src`).
    Ink,
    /// A sketch from the web (`src`, shown as its picture).
    Sketch,
    /// Markdown kept as its source text.
    Markdown,
    /// Something shown as its words, not edited here (`text`).
    Other,
}

impl From<Kind> for NoteLineKind {
    fn from(k: Kind) -> Self {
        match k {
            Kind::Paragraph => Self::Paragraph,
            Kind::Heading => Self::Heading,
            Kind::Bullet => Self::Bullet,
            Kind::Ordered => Self::Numbered,
            Kind::Task => Self::Task,
            Kind::Code => Self::Code,
            Kind::Rule => Self::Rule,
            Kind::Table => Self::Table,
            Kind::Image => Self::Image,
            Kind::Attachment => Self::Attachment,
            Kind::Ink => Self::Ink,
            Kind::Sketch => Self::Sketch,
            Kind::Markdown => Self::Markdown,
            Kind::Opaque => Self::Other,
        }
    }
}

impl From<NoteLineKind> for Kind {
    fn from(k: NoteLineKind) -> Self {
        match k {
            NoteLineKind::Paragraph => Kind::Paragraph,
            NoteLineKind::Heading => Kind::Heading,
            NoteLineKind::Bullet => Kind::Bullet,
            NoteLineKind::Numbered => Kind::Ordered,
            NoteLineKind::Task => Kind::Task,
            NoteLineKind::Code => Kind::Code,
            NoteLineKind::Rule => Kind::Rule,
            NoteLineKind::Table => Kind::Table,
            NoteLineKind::Image => Kind::Image,
            NoteLineKind::Attachment => Kind::Attachment,
            NoteLineKind::Ink => Kind::Ink,
            NoteLineKind::Sketch => Kind::Sketch,
            NoteLineKind::Markdown => Kind::Markdown,
            NoteLineKind::Other => Kind::Opaque,
        }
    }
}

/// A run of text with the same marks (see hearth-core-notes' lines).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct NoteRun {
    /// The text (a hard break is U+2028; a chip one U+FFFC).
    pub text: String,
    /// Bold.
    pub bold: bool,
    /// Italic.
    pub italic: bool,
    /// Underlined.
    pub underline: bool,
    /// Struck through.
    pub strike: bool,
    /// Code.
    pub code: bool,
    /// Highlighted.
    pub highlight: bool,
    /// A link's address, or empty.
    pub link: String,
    /// A Markdown chip's source, or empty.
    pub chip: String,
    /// What the editor does not show; handed back as it came.
    pub extra: String,
}

/// A table's cell.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct NoteCell {
    /// A header cell.
    pub header: bool,
    /// Its text.
    pub runs: Vec<NoteRun>,
    /// Its column's alignment: "left", "center", "right", or empty for
    /// none. An edit keeps it; a new row takes its columns', a new column
    /// none.
    #[uniffi(default = "")]
    pub align: String,
}

/// One line of a page, as the editor holds it.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct NoteLine {
    /// What it is.
    pub kind: NoteLineKind,
    /// A heading's level (1 to 6).
    pub level: u8,
    /// The list depth (0 outside lists; items 1 and deeper).
    pub depth: u32,
    /// A further paragraph of the list item above.
    pub cont: bool,
    /// The quote level.
    pub quote: u32,
    /// A checklist item is ticked.
    pub checked: bool,
    /// The text.
    pub runs: Vec<NoteRun>,
    /// A picture's, file's or drawing's src (relative to the page).
    pub src: String,
    /// A file's name, a picture's description.
    pub name: String,
    /// Code's language.
    pub language: String,
    /// A table's rows of cells.
    pub table: Vec<Vec<NoteCell>>,
    /// Words of a line the editor shows but does not edit.
    pub text: String,
    /// What the editor does not show; handed back as it came, empty for
    /// a line the editor made.
    pub carry: String,
}

fn run_out(r: Run) -> NoteRun {
    NoteRun {
        text: r.text,
        bold: r.bold,
        italic: r.italic,
        underline: r.underline,
        strike: r.strike,
        code: r.code,
        highlight: r.highlight,
        link: r.link,
        chip: r.chip,
        extra: r.extra,
    }
}

fn run_in(r: NoteRun) -> Run {
    Run {
        text: r.text,
        bold: r.bold,
        italic: r.italic,
        underline: r.underline,
        strike: r.strike,
        code: r.code,
        highlight: r.highlight,
        link: r.link,
        chip: r.chip,
        extra: r.extra,
    }
}

fn line_out(l: Line) -> NoteLine {
    NoteLine {
        kind: l.kind.into(),
        level: l.level,
        depth: l.depth,
        cont: l.cont,
        quote: l.quote,
        checked: l.checked,
        runs: l.runs.into_iter().map(run_out).collect(),
        src: l.src,
        name: l.name,
        language: l.language,
        table: l
            .table
            .into_iter()
            .map(|row| {
                row.into_iter()
                    .map(|c| NoteCell {
                        header: c.header,
                        runs: c.runs.into_iter().map(run_out).collect(),
                        align: c.align,
                    })
                    .collect()
            })
            .collect(),
        text: l.text,
        carry: l.carry,
    }
}

fn line_in(l: NoteLine) -> Line {
    Line {
        kind: l.kind.into(),
        level: l.level,
        depth: l.depth,
        cont: l.cont,
        quote: l.quote,
        checked: l.checked,
        runs: l.runs.into_iter().map(run_in).collect(),
        src: l.src,
        name: l.name,
        language: l.language,
        table: l
            .table
            .into_iter()
            .map(|row| {
                row.into_iter()
                    .map(|c| Cell { header: c.header, runs: c.runs.into_iter().map(run_in).collect(), align: c.align })
                    .collect()
            })
            .collect(),
        text: l.text,
        carry: l.carry,
    }
}

/// A line after a paste (see hearth-core-notes' paste).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct NotePasted {
    /// The lines that take the place of the line pasted into.
    pub lines: Vec<NoteLine>,
    /// Which of them the caret is in.
    pub caret_line: u32,
    /// Where in it (UTF-16 units of its text).
    pub caret: u32,
}

/// A page's title after a paste.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct NoteTitlePasted {
    /// The title now.
    pub title: String,
    /// Lines to put in at the page's start.
    pub lines: Vec<NoteLine>,
    /// The caret stays in the title, at `caret`; else it is in
    /// `lines[caret_line]` at `caret`.
    pub in_title: bool,
    /// The line the caret is in, when not in the title.
    pub caret_line: u32,
    /// Where the caret is (UTF-16 units).
    pub caret: u32,
}

/// `pasted` (the clipboard as lines: `Hearth::notes_read_paste`) put
/// over `from..to` of the line `target` (UTF-16 units of its text;
/// equal: at the caret). `text` is the clipboard's text, which a line of
/// code takes as it is. The same on every platform: the apps only hand
/// over the clipboard and put the answer in.
#[uniffi::export]
pub fn note_paste(target: NoteLine, from: u32, to: u32, pasted: Vec<NoteLine>, text: String) -> NotePasted {
    let pasted = pasted.into_iter().map(line_in).collect();
    let p = notes::paste::into_line(&line_in(target), from, to, pasted, &text);
    NotePasted { lines: p.lines.into_iter().map(line_out).collect(), caret_line: p.caret_line, caret: p.caret }
}

/// `pasted` put over `from..to` of a page's title: the first pasted
/// line's words go into the title, the rest are the page's first lines
/// (a whole note pasted into a new page's empty title).
#[uniffi::export]
pub fn note_paste_title(title: String, from: u32, to: u32, pasted: Vec<NoteLine>) -> NoteTitlePasted {
    let p = notes::paste::into_title(&title, from, to, pasted.into_iter().map(line_in).collect());
    NoteTitlePasted {
        title: p.title,
        lines: p.lines.into_iter().map(line_out).collect(),
        in_title: p.in_title,
        caret_line: p.caret_line,
        caret: p.caret,
    }
}

/// A change to a page's lines: `remove` lines at `at` gave way to
/// `insert`.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct NoteSplice {
    /// Where.
    pub at: u32,
    /// How many lines went.
    pub remove: u32,
    /// The lines put there.
    pub insert: Vec<NoteLine>,
}

fn splice_out(s: notes::blocks::Splice) -> NoteSplice {
    NoteSplice {
        at: s.at as u32,
        remove: s.remove as u32,
        insert: s.insert.iter().map(|b| line_out(lines::line_of(b))).collect(),
    }
}

/// A point of a drawing: x, y in drawing units, the pen's pressure.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct InkPoint {
    /// X.
    pub x: f64,
    /// Y.
    pub y: f64,
    /// Pressure, 0 to 1 (0.5 throughout for a finger).
    pub pressure: f64,
}

/// A stroke of a drawing.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct InkStroke {
    /// Its id (12 hex digits).
    pub id: String,
    /// Its colour, `#rrggbb`.
    pub color: String,
    /// Its width in drawing units.
    pub width: f64,
    /// A highlighter's.
    pub highlighter: bool,
    /// Its points.
    pub points: Vec<InkPoint>,
}

/// A drawing.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct InkDrawing {
    /// Width in units.
    pub width: f64,
    /// Height in units.
    pub height: f64,
    /// Strokes in the order drawn.
    pub strokes: Vec<InkStroke>,
}

fn ink_out(i: notes::ink::Ink) -> InkDrawing {
    InkDrawing {
        width: i.w,
        height: i.h,
        strokes: i
            .strokes
            .into_iter()
            .map(|s| InkStroke {
                id: s.id,
                color: s.c,
                width: s.s,
                highlighter: s.hl,
                points: s.p.into_iter().map(|p| InkPoint { x: p[0], y: p[1], pressure: p[2] }).collect(),
            })
            .collect(),
    }
}

fn ink_in(i: InkDrawing) -> notes::ink::Ink {
    notes::ink::Ink {
        v: 1,
        w: i.width,
        h: i.height,
        strokes: i
            .strokes
            .into_iter()
            .map(|s| notes::ink::Stroke {
                id: s.id,
                c: s.color,
                s: s.width,
                hl: s.highlighter,
                p: s.points.into_iter().map(|p| [p.x, p.y, p.pressure]).collect(),
            })
            .collect(),
    }
}

/// The pens', highlighters' colours and widths both apps offer (the
/// web's lists, so a drawing only holds colours both themes show).
#[derive(Debug, Clone, uniffi::Record)]
pub struct InkTools {
    /// Pen colours.
    pub pens: Vec<String>,
    /// Highlighter colours.
    pub highlighters: Vec<String>,
    /// Pen widths (thin, medium, thick).
    pub pen_widths: Vec<f64>,
    /// Highlighter widths.
    pub highlighter_widths: Vec<f64>,
}

/// The tools of a drawing.
#[uniffi::export]
pub fn ink_tools() -> InkTools {
    use notes::ink::*;
    InkTools {
        pens: PEN_COLOURS.iter().map(|s| s.to_string()).collect(),
        highlighters: HIGHLIGHT_COLOURS.iter().map(|s| s.to_string()).collect(),
        pen_widths: PEN_WIDTHS.to_vec(),
        highlighter_widths: HIGHLIGHT_WIDTHS.to_vec(),
    }
}

/// A new stroke id.
#[uniffi::export]
pub fn ink_stroke_id() -> String {
    notes::ink::stroke_id()
}

/// A stroke's filled outline as the web draws it (x, y pairs, flat), for
/// an app that draws strokes itself; `live`: the stroke still being drawn
/// (its end not tapered yet).
#[uniffi::export]
pub fn ink_outline(stroke: InkStroke, live: bool) -> Vec<f64> {
    let simulate = stroke.points.iter().all(|p| p.pressure == 0.5);
    let pts: Vec<[f64; 3]> = stroke.points.iter().map(|p| [p.x, p.y, p.pressure]).collect();
    let o = notes::freehand::Options::hearth(stroke.width, stroke.highlighter, simulate, live);
    notes::freehand::outline(&pts, &o).into_iter().flat_map(|p| [p[0], p[1]]).collect()
}

/// Whether a colour is drawn light on a dark page.
#[uniffi::export]
pub fn ink_is_dark(color: String) -> bool {
    notes::ink::dark(&color)
}

/// An open page.
#[derive(uniffi::Object)]
pub struct NoteEditor {
    session: Arc<PageSession>,
    /// The person's session it was opened in.
    api: Client,
    hearth: Arc<Hearth>,
}

/// How often an open page's waiting files are tried again.
const FILES_EVERY: std::time::Duration = std::time::Duration::from_secs(5);

#[uniffi::export(async_runtime = "tokio")]
impl NoteEditor {
    /// The page's id (it changes once when a page made on the device
    /// reaches Hearth: `NotesObserver.note_renamed`).
    pub fn id(&self) -> String {
        self.session.id()
    }

    /// The title.
    pub fn title(&self) -> String {
        self.session.title()
    }

    /// The person may edit it.
    pub fn can_edit(&self) -> bool {
        self.session.can_edit()
    }

    /// The page's file in the person's Files (empty until on Hearth).
    pub fn path(&self) -> String {
        self.session.path()
    }

    /// The lines as they are now.
    pub fn lines(&self) -> Vec<NoteLine> {
        self.session.blocks().iter().map(|b| line_out(lines::line_of(b))).collect()
    }

    /// The editor replaced `remove` lines at `at` with `insert`. Answers a
    /// correction to apply when the page holds it differently.
    pub fn edit(&self, at: u32, remove: u32, insert: Vec<NoteLine>) -> Result<Option<NoteSplice>, CoreError> {
        let blocks = insert.into_iter().map(|l| lines::block_of(&line_in(l))).collect();
        Ok(self.session.edit(at as usize, remove as usize, blocks)?.map(splice_out))
    }

    /// Undoes the person's last step (their own edits only: others'
    /// changes are never undone). Answers the change made, to apply as a
    /// change from elsewhere is applied; None: nothing to undo.
    pub fn undo(&self) -> Result<Option<NoteSplice>, CoreError> {
        Ok(self.session.undo()?.map(splice_out))
    }

    /// Makes again the step last undone; answers as `undo`.
    pub fn redo(&self) -> Result<Option<NoteSplice>, CoreError> {
        Ok(self.session.redo()?.map(splice_out))
    }

    /// Anything to undo (the Undo button's state).
    pub fn can_undo(&self) -> bool {
        self.session.can_undo()
    }

    /// Anything to redo.
    pub fn can_redo(&self) -> bool {
        self.session.can_redo()
    }

    /// The next edit is a step of its own, not run on with the typing
    /// before it (a paste; the caret moved to another line).
    pub fn undo_cut(&self) {
        self.session.undo_cut()
    }

    /// Renames the page.
    pub fn set_title(&self, title: String) {
        self.session.set_title(&title)
    }

    /// The page's tags: its own list, then those only in its text.
    pub fn tags(&self) -> Result<Vec<String>, CoreError> {
        Ok(self.session.tags()?)
    }

    /// The known tags to offer for what is typed, without the page's.
    pub fn tags_offered(&self, typed: String) -> Result<Vec<String>, CoreError> {
        Ok(self.session.tags_offered(&typed)?)
    }

    /// Puts a tag, as typed, on the page: on the device at once; call
    /// `send_tags` after.
    pub fn add_tag(&self, typed: String) -> Result<(), CoreError> {
        Ok(self.session.add_tag(&typed)?)
    }

    /// Takes a tag off the page: from its own list, and from its text,
    /// where the word stays without its `#` (a step for `undo`). Answers
    /// the text's change, to apply as `undo`'s; call `send_tags` after.
    pub fn remove_tag(&self, tag: String) -> Result<Option<NoteSplice>, CoreError> {
        Ok(self.session.remove_tag(&tag)?.map(splice_out))
    }

    /// Sends the tags put on or taken off. Hearth out of reach: they wait,
    /// and no error. One refused is taken back, and the error answered.
    pub async fn send_tags(&self) -> Result<(), CoreError> {
        let r = self.session.send_tags(&self.api).await;
        self.hearth.signed_out_check(r)
    }

    /// The changes made elsewhere since the last call.
    pub fn take_remote(&self) -> Vec<NoteSplice> {
        self.session.take_remote().into_iter().map(splice_out).collect()
    }

    /// The work behind the page while it is open: run it when the page
    /// opens, and again (after a pause) whenever it answers while the page
    /// is still open. It answers after `close` (Hearth out of reach then:
    /// kept and sent later, no error), and before it only with a refusal
    /// that trying at once will not change; Hearth being out of reach
    /// never ends it. A run while one is going answers at once.
    pub async fn run(&self) -> Result<(), CoreError> {
        let api = self.api.clone();
        let live = self.hearth.live_subscribe()?;
        let n = self.hearth.notes()?;
        let ended = tokio::sync::Notify::new();
        let page = async {
            let r = self.session.clone().run(api.clone(), Some(live)).await;
            ended.notify_one();
            r
        };
        // Files added while Hearth was out of reach arrive while the page
        // is still shown. A send under way is let finish, so none is
        // stored twice.
        let files = async {
            loop {
                tokio::select! {
                    _ = ended.notified() => return,
                    _ = tokio::time::sleep(FILES_EVERY) => {}
                }
                if n.has_captures(&self.session.id()).unwrap_or(false) {
                    let _ = n.send_pending(&api).await;
                }
            }
        };
        let (r, ()) = tokio::join!(page, files);
        match r {
            Err(notes::Error::Api(hearth_core_api::Error::Offline)) => Ok(()),
            other => self.hearth.signed_out_check(other),
        }
    }

    /// Ends the run (what is left is sent and saved first; with no run
    /// going it is kept on the device here). A page made on the device
    /// with nothing in it is dropped: answers true then.
    pub fn close(&self) -> bool {
        // The store failing here is the one case with nothing left to do:
        // the run's own keeps fail the same way and are told through `run`.
        let _ = self.session.close();
        self.hearth.notes().ok().and_then(|n| n.drop_if_empty(&self.session).ok()).unwrap_or(false)
    }

    /// A file the page points at (`src`), as its path in Files.
    pub fn file_path(&self, src: String) -> String {
        notes::resolve_src(&self.session.path(), &src)
    }
}

/// What was captured in one go (Quick capture, the share sheet).
#[derive(Debug, Clone, uniffi::Record)]
pub struct NoteCaptureInput {
    /// Typed or shared words; a line that is only an address is a link.
    pub text: String,
    /// Shared addresses.
    pub links: Vec<String>,
    /// Pictures on the device (the core moves them into its folder).
    pub pictures: Vec<String>,
    /// A recording on the device (moved likewise), or empty.
    pub voice: String,
    /// The system's transcription of the recording, or empty.
    pub transcript: String,
    /// The time of the capture, Unix milliseconds.
    pub now_ms: i64,
    /// The person's offset from UTC, minutes east.
    pub utc_offset_min: i32,
}

#[uniffi::export(async_runtime = "tokio")]
impl Hearth {
    /// Where Notes tells the app of changes.
    pub fn notes_observe(&self, observer: Arc<dyn NotesObserver>) {
        *self.notes_observer.lock().unwrap_or_else(|e| e.into_inner()) = Some(observer);
    }

    /// The notebooks and their sections, from the device.
    pub fn notes_books(&self) -> Result<Vec<NoteBookInfo>, CoreError> {
        let (books, sections) = self.notes()?.tree()?;
        let fixed = notes::default_folder_of(&sections);
        Ok(books
            .into_iter()
            .map(|b| NoteBookInfo {
                sections: sections
                    .iter()
                    .filter(|s| s.book == b.id)
                    .map(|s| NoteSectionInfo {
                        id: s.id,
                        name: s.name.clone(),
                        color: s.color.clone(),
                        fixed: fixed == Some(s.id),
                    })
                    .collect(),
                fixed: b.default,
                diary: b.diary,
                id: b.id,
                name: b.name,
                color: b.color,
                shared: b.shared,
                can_edit: b.can_edit,
            })
            .collect())
    }

    /// A page of a list from the device, pinned first then newest, with
    /// each row's group and time as seen at `now_ms` in the person's time
    /// zone (`utc_offset_min` east of UTC).
    pub fn notes_list(
        &self,
        scope: NoteScopeArg,
        limit: u32,
        offset: u32,
        now_ms: i64,
        utc_offset_min: i32,
    ) -> Result<Vec<NoteRow>, CoreError> {
        let rows = self.notes()?.list(scope.into(), limit as i64, offset as i64)?;
        Ok(rows.into_iter().map(|l| row_of(l, now_ms, utc_offset_min)).collect())
    }

    /// How many pages a list has.
    pub fn notes_count(&self, scope: NoteScopeArg) -> Result<u32, CoreError> {
        Ok(self.notes()?.count(scope.into())? as u32)
    }

    /// One page's row.
    pub fn notes_row(&self, id: String, now_ms: i64, utc_offset_min: i32) -> Result<Option<NoteRow>, CoreError> {
        Ok(self.notes()?.page(&id)?.map(|l| row_of(l, now_ms, utc_offset_min)))
    }

    /// Pages matching `query` on the device.
    pub fn notes_search(&self, query: String, now_ms: i64, utc_offset_min: i32) -> Result<Vec<NoteRow>, CoreError> {
        let rows = self.notes()?.search(&query, 100)?;
        Ok(rows.into_iter().map(|l| row_of(l, now_ms, utc_offset_min)).collect())
    }

    /// Pages matching `query` on Hearth (every word of every page).
    pub async fn notes_search_hearth(
        &self,
        query: String,
        now_ms: i64,
        utc_offset_min: i32,
    ) -> Result<Vec<NoteRow>, CoreError> {
        let n = self.notes()?;
        let r = n.search_hearth(&self.session.api(), &query).await;
        let rows = self.signed_out_check(r)?;
        Ok(rows.into_iter().map(|l| row_of(l, now_ms, utc_offset_min)).collect())
    }

    /// The clipboard as lines of a page, as the web reads a paste: a
    /// clipboard that may hold a table or Markdown is read by Hearth
    /// (`html`: the clipboard's HTML, empty when it has none); HTML with
    /// formatting by the web editor's rules; anything else, `plain`
    /// ("paste as plain text") and every paste while Hearth cannot be
    /// reached is the text as it is. Never fails: put the answer in with
    /// `note_paste`.
    pub async fn notes_read_paste(&self, text: String, html: String, plain: bool) -> Vec<NoteLine> {
        let clip = notes::paste::Clip { text: &text, html: &html, plain };
        notes::paste::lines(&self.session.api(), &clip).await.into_iter().map(line_out).collect()
    }

    /// Brings Notes up to date with Hearth (changes waiting first).
    pub async fn notes_refresh(&self) -> Result<(), CoreError> {
        let n = self.notes()?;
        let r = n.refresh(&self.session.api()).await;
        self.signed_out_check(r)
    }

    /// A new note: in `section` when given (made inside a folder), else in
    /// the default folder, Apple Notes' Notes (Hearth's: asked for, and
    /// made there, when the device does not know it; offline and unknown,
    /// the first section one may change, as the page must be on the device
    /// at once); a Quick Note goes into the inbox (Quick
    /// Notes), at once and offline too: an inbox Hearth has not made yet
    /// is made when the page goes up. Answers the page's id, on the device
    /// at once; open it with `notes_open`.
    pub async fn notes_new(&self, section: Option<i64>, quick: bool) -> Result<String, CoreError> {
        let n = self.notes()?;
        let target = match (section, quick) {
            (Some(s), _) => s,
            (None, true) => n.inbox_now()?,
            (None, false) => match n.notes_folder()? {
                Some(s) => s,
                None => match n.ensure_notes_folder(&self.session.api()).await {
                    Ok(s) => s,
                    Err(e) => match n.default_section(None)? {
                        Some(s) => s,
                        None => return self.signed_out_check(Err(e)),
                    },
                },
            },
        };
        Ok(n.new_page(target)?.id)
    }

    /// A capture (Quick capture, the share sheet) as a page in the inbox,
    /// on the device at once and offline too; its pictures, recording and
    /// links' titles and pictures are added once Hearth has the page
    /// (`notes_send_pending`, and every refresh). Answers the page's id.
    pub fn notes_capture(&self, capture: NoteCaptureInput) -> Result<String, CoreError> {
        let c = notes::Capture {
            text: capture.text,
            links: capture.links,
            pictures: capture.pictures.into_iter().map(Into::into).collect(),
            voice: (!capture.voice.is_empty()).then(|| capture.voice.into()),
            transcript: capture.transcript,
            now_ms: capture.now_ms,
            utc_offset_min: capture.utc_offset_min,
        };
        Ok(self.notes()?.capture(&c)?)
    }

    /// The inbox's section (Quick Notes), as the device knows it: 0 while
    /// Hearth has not made it yet (its pages are listed with section 0).
    /// A list row is in the inbox when its section is this one or 0.
    pub fn notes_inbox(&self) -> Result<i64, CoreError> {
        Ok(self.notes()?.inbox_now()?)
    }

    /// Sends what waits for Hearth (pages made or changed on the device,
    /// captures' parts), without reading the lists again. Offline: kept
    /// for the next time.
    pub async fn notes_send_pending(&self) -> Result<(), CoreError> {
        let n = self.notes()?;
        let r = n.send_pending(&self.session.api()).await;
        self.signed_out_check(r)
    }

    /// Opens a page from the device; run its `run` for the rest.
    pub fn notes_open(self: Arc<Self>, id: String) -> Result<Arc<NoteEditor>, CoreError> {
        let session = self.notes()?.open(&id)?;
        Ok(Arc::new(NoteEditor { session, api: self.session.api(), hearth: self }))
    }

    /// Deletes a page (to Hearth's trash).
    pub async fn notes_delete(&self, id: String) -> Result<(), CoreError> {
        let n = self.notes()?;
        let r = n.delete(&self.session.api(), &id).await;
        self.signed_out_check(r)
    }

    /// Moves a page into another section.
    pub async fn notes_move(&self, id: String, section: i64) -> Result<(), CoreError> {
        let n = self.notes()?;
        let r = n.move_to(&self.session.api(), &id, section).await;
        self.signed_out_check(r)
    }

    /// Makes a notebook, or a diary (Hearth adds its first section, Days
    /// in a diary). Answers its id: Hearth's, or a negative placeholder
    /// while Hearth cannot be reached (`NotesObserver.note_folder_made`
    /// tells when it changes).
    #[uniffi::method(default(diary = false))]
    pub async fn notes_create_notebook(&self, name: String, diary: bool) -> Result<i64, CoreError> {
        let n = self.notes()?;
        let r = n.create_notebook(&self.session.api(), &name, diary).await;
        self.signed_out_check(r)
    }

    /// The page of `day` (`2026-12-23`) in a diary's section, made when
    /// there is none (offline: on the device). Answers its id; open it with
    /// `notes_open`.
    pub async fn notes_open_day(&self, section: i64, day: String) -> Result<String, CoreError> {
        let n = self.notes()?;
        let r = n.open_day(&self.session.api(), section, &day).await;
        self.signed_out_check(r)
    }

    /// A diary's months that have pages, newest first.
    pub fn notes_months(&self, section: i64) -> Result<Vec<NoteMonth>, CoreError> {
        let months = self.notes()?.months(section)?;
        Ok(months.into_iter().map(|m| NoteMonth { month: m.month, days: m.days }).collect())
    }

    /// The pages of a month (`2026-12`) of a diary, newest day first.
    pub fn notes_month_pages(
        &self,
        section: i64,
        month: String,
        now_ms: i64,
        utc_offset_min: i32,
    ) -> Result<Vec<NoteRow>, CoreError> {
        let rows = self.notes()?.month_pages(section, &month)?;
        Ok(rows.into_iter().map(|l| row_of(l, now_ms, utc_offset_min)).collect())
    }

    /// A diary's pages that are no day's, newest first.
    pub fn notes_other_pages(&self, section: i64, now_ms: i64, utc_offset_min: i32) -> Result<Vec<NoteRow>, CoreError> {
        let rows = self.notes()?.other_pages(section)?;
        Ok(rows.into_iter().map(|l| row_of(l, now_ms, utc_offset_min)).collect())
    }

    /// The account's time zone (`Africa/Lagos`), which says which day is
    /// today in a diary; empty when it has none, the device's then.
    pub fn notes_time_zone(&self) -> Result<String, CoreError> {
        Ok(self.notes()?.time_zone()?)
    }

    /// Makes a section at the end of a notebook. Answers its id (as
    /// `notes_create_notebook`).
    pub async fn notes_create_section(&self, notebook: i64, name: String) -> Result<i64, CoreError> {
        let n = self.notes()?;
        let r = n.create_section(&self.session.api(), notebook, &name).await;
        self.signed_out_check(r)
    }

    /// Renames a notebook or section.
    pub async fn notes_rename_folder(&self, kind: NoteFolderKind, id: i64, name: String) -> Result<(), CoreError> {
        let n = self.notes()?;
        let r = n.rename_folder(&self.session.api(), kind.into(), id, &name).await;
        self.signed_out_check(r)
    }

    /// Moves a notebook among one's notebooks, or a section within its
    /// notebook: just after `after` (a sibling's id), first with 0.
    pub async fn notes_move_folder(&self, kind: NoteFolderKind, id: i64, after: i64) -> Result<(), CoreError> {
        let n = self.notes()?;
        let r = n.move_folder(&self.session.api(), kind.into(), id, after).await;
        self.signed_out_check(r)
    }

    /// Deletes a notebook or section with its pages (to Hearth's trash);
    /// leaves a notebook shared with the person.
    pub async fn notes_delete_folder(&self, kind: NoteFolderKind, id: i64) -> Result<(), CoreError> {
        let n = self.notes()?;
        let r = n.delete_folder(&self.session.api(), kind.into(), id).await;
        self.signed_out_check(r)
    }

    /// Every tag with its number of pages, by name, as last known here.
    pub fn notes_tags(&self) -> Result<Vec<NoteTagInfo>, CoreError> {
        Ok(self.notes()?.tags()?.into_iter().map(tag_out).collect())
    }

    /// Brings a tag's pages from Hearth, for `NoteScopeArg::Tag`'s list.
    pub async fn notes_load_tag(&self, tag: String) -> Result<(), CoreError> {
        let n = self.notes()?;
        let r = n.load_tag(&self.session.api(), &tag).await;
        self.signed_out_check(r)
    }

    /// The other tag that `to`, as typed, already names: renaming `from`
    /// to it makes the two one.
    pub fn notes_tag_joined(&self, from: String, to: String) -> Result<Option<NoteTagInfo>, CoreError> {
        Ok(self.notes()?.tag_joined(&from, &to)?.map(tag_out))
    }

    /// Renames a tag, and those under it, on every page the person may
    /// change. Needs Hearth.
    pub async fn notes_rename_tag(&self, from: String, to: String) -> Result<NoteTagRenamed, CoreError> {
        let n = self.notes()?;
        let r = n.rename_tag(&self.session.api(), &from, &to).await;
        let r = self.signed_out_check(r)?;
        Ok(NoteTagRenamed { tag: r.tag, changed: r.changed as u32, skipped: r.skipped as u32 })
    }

    /// Pins or unpins a page on this device.
    pub fn notes_pin(&self, id: String, on: bool) -> Result<(), CoreError> {
        Ok(self.notes()?.pin(&id, on)?)
    }

    /// Keeps a file on the device (`local`, which stays the caller's) for
    /// a page as `name`; `picture`: as a picture, else a file line. From
    /// here on it reaches the page, also when the app is closed. Answers
    /// its number for `notes_add_file`. Several files are all kept first.
    pub fn notes_keep_file(&self, page: String, local: String, name: String, picture: bool) -> Result<i64, CoreError> {
        Ok(self.notes()?.keep_file(&page, std::path::Path::new(&local), &name, picture)?)
    }

    /// Sends a kept file to its page; a new note is made on Hearth first.
    /// Answers the src the line to put in points at; none when the core
    /// puts the line in itself, at the page's end: once Hearth can be
    /// reached, or the page was left.
    pub async fn notes_add_file(&self, kept: i64) -> Result<Option<String>, CoreError> {
        let n = self.notes()?;
        let r = n.add_file(&self.session.api(), kept).await;
        self.signed_out_check(r)
    }

    /// A file of a page (its path in Files) on the device: the copy kept
    /// from before, else fetched now. Answers the local path.
    pub async fn notes_file(&self, path: String) -> Result<String, CoreError> {
        let n = self.notes()?;
        let r = n.file(&self.session.api(), &path).await;
        Ok(self.signed_out_check(r)?.display().to_string())
    }

    /// A new, empty drawing for a page, `column` units wide. Answers its
    /// src.
    pub async fn notes_new_ink(&self, page: String, column: f64) -> Result<String, CoreError> {
        let n = self.notes()?;
        let r = n.new_ink(&self.session.api(), &page, column).await;
        self.signed_out_check(r)
    }

    /// A drawing's strokes (its file's path in Files).
    pub async fn notes_read_ink(&self, path: String) -> Result<InkDrawing, CoreError> {
        let n = self.notes()?;
        let r = n.read_ink(&self.session.api(), &path).await;
        Ok(ink_out(self.signed_out_check(r)?))
    }

    /// Saves a drawing, merged by stroke id with what the file holds now:
    /// `added` and `erased` are this device's strokes since the last
    /// save. Answers the drawing as written.
    pub async fn notes_save_ink(
        &self,
        path: String,
        drawing: InkDrawing,
        added: Vec<String>,
        erased: Vec<String>,
    ) -> Result<InkDrawing, CoreError> {
        let n = self.notes()?;
        let (added, erased): (HashSet<String>, HashSet<String>) =
            (added.into_iter().collect(), erased.into_iter().collect());
        let r = n.save_ink(&self.session.api(), &path, &ink_in(drawing), &added, &erased).await;
        Ok(ink_out(self.signed_out_check(r)?))
    }
}

#[cfg(test)]
mod tests {
    use hearth_core_notes::resolve_src as resolve;

    #[test]
    fn srcs_resolve_as_the_webs() {
        assert_eq!(resolve("/Notebooks/A/S/Page.md", "../_resources/x.png"), "/Notebooks/A/_resources/x.png");
        assert_eq!(resolve("/Notebooks/A/S/Page.md", "pic.png"), "/Notebooks/A/S/pic.png");
    }
}
