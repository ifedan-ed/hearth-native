//! PDFs (hearth-core-pdf) for the apps' PDF reader and editor: one
//! [`PdfDocument`] per open file, opened from the core's copy of it
//! (`Hearth::open`'s `local`). The app draws the pages with the
//! platform's renderer (PDFKit, PdfRenderer) at the sizes
//! [`PdfDocument::page_sizes`] gives; text, search, comments, forms and
//! saving are the engine's, through here.
//!
//! Places on a page are in its view space: points, origin top-left of the
//! page as shown, y down (scale by the drawn page's size over
//! [`PdfPageSize`]). Pages are 0-based.
//!
//! Saving back to Hearth: [`PdfDocument::save_to`] the copy's own path,
//! then `Hearth::save_edit(path, local)`, which uploads the new bytes over
//! only the version the edit started from (a conflict otherwise, as for
//! any file).
//!
//! Every call is synchronous: the app calls from a background thread
//! (search and saving can take a while on a long file). One document is
//! safe to use from several threads; edits wait for each other.

use hearth_core_pdf::{self as pdf, Pdf};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

/// Why a PDF call was refused or failed. Every refusal leaves the
/// document unchanged.
#[derive(Debug, Clone, PartialEq, thiserror::Error, uniffi::Error)]
pub enum PdfError {
    /// The file could not be read or written on the device.
    #[error("{detail}")]
    Io {
        /// What went wrong.
        detail: String,
    },
    /// Not a PDF the engine can read: show it cannot be opened.
    #[error("{detail}")]
    Unreadable {
        /// The engine's words.
        detail: String,
    },
    /// Ask for the password, then open again with it.
    #[error("The document is protected by a password")]
    NeedsPassword,
    /// The password does not open it: ask again.
    #[error("The password is incorrect")]
    WrongPassword,
    /// A page past the last one.
    #[error("There is no page {page}")]
    NoSuchPage {
        /// The page asked for, 0-based.
        page: u32,
        /// How many pages there are.
        count: u32,
    },
    /// The call's arguments do not make this edit (a bug in the app, or
    /// an empty stroke or note).
    #[error("{detail}")]
    Invalid {
        /// What is wrong.
        detail: String,
    },
    /// The PDF's own permissions forbid this change.
    #[error("The document does not allow {what}")]
    NotPermitted {
        /// "comments" or "filling in form fields".
        what: String,
    },
    /// Signed: ask whether the change may make the signatures invalid,
    /// then [`PdfDocument::agree_signatures_may_break`] and try again.
    #[error("The document is signed")]
    Signed,
    /// An XFA form: nothing in it is changed in the apps.
    #[error("This form cannot be changed here")]
    XfaForm,
    /// A field's scripts need JavaScript: fill this form on the web.
    #[error("This form runs scripts")]
    NeedsScripts {
        /// The first field with such scripts.
        field: String,
    },
    /// No field has this name.
    #[error("There is no field {field}")]
    NoSuchField {
        /// The name asked for.
        field: String,
    },
    /// The value does not suit the field.
    #[error("{field}: {reason}")]
    BadValue {
        /// The field's name.
        field: String,
        /// Why.
        reason: String,
    },
    /// The engine refused or failed (a damaged file, a fault).
    #[error("{detail}")]
    Engine {
        /// The engine's words.
        detail: String,
    },
}

impl From<pdf::PdfError> for PdfError {
    fn from(e: pdf::PdfError) -> Self {
        use pdf::PdfError as E;
        match e {
            E::Io(detail) => PdfError::Io { detail },
            E::Unreadable(detail) => PdfError::Unreadable { detail },
            E::NeedsPassword => PdfError::NeedsPassword,
            E::WrongPassword => PdfError::WrongPassword,
            E::NoSuchPage { page, count } => PdfError::NoSuchPage { page, count },
            E::Invalid(detail) => PdfError::Invalid { detail },
            E::NotPermitted(what) => PdfError::NotPermitted { what: what.to_owned() },
            E::Signed => PdfError::Signed,
            E::XfaForm => PdfError::XfaForm,
            E::NeedsScripts(field) => PdfError::NeedsScripts { field },
            E::NoSuchField(field) => PdfError::NoSuchField { field },
            E::BadValue { field, reason } => PdfError::BadValue { field, reason },
            E::Engine(detail) => PdfError::Engine { detail },
        }
    }
}

/// A page's size as shown, in points.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct PdfPageSize {
    /// Width in points.
    pub width: f64,
    /// Height in points.
    pub height: f64,
    /// Clockwise rotation already applied (0, 90, 180, 270).
    pub rotation: u16,
}

/// A point in a page's view space.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct PdfPoint {
    /// From the left edge, in points.
    pub x: f64,
    /// From the top edge, in points.
    pub y: f64,
}

/// A rectangle: in view space (points), or for the reader's marks in
/// fractions of the page.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct PdfRect {
    /// Left.
    pub x0: f64,
    /// Top.
    pub y0: f64,
    /// Right.
    pub x1: f64,
    /// Bottom.
    pub y1: f64,
}

/// A line of marked text: four corners in view space.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct PdfQuad {
    /// Top-left.
    pub top_left: PdfPoint,
    /// Top-right.
    pub top_right: PdfPoint,
    /// Bottom-left.
    pub bottom_left: PdfPoint,
    /// Bottom-right.
    pub bottom_right: PdfPoint,
}

impl From<[f64; 8]> for PdfQuad {
    fn from(q: [f64; 8]) -> Self {
        let p = |i: usize| PdfPoint { x: q[2 * i], y: q[2 * i + 1] };
        PdfQuad { top_left: p(0), top_right: p(1), bottom_left: p(2), bottom_right: p(3) }
    }
}

impl From<PdfQuad> for [f64; 8] {
    fn from(q: PdfQuad) -> Self {
        let [a, b, c, d] = [q.top_left, q.top_right, q.bottom_left, q.bottom_right];
        [a.x, a.y, b.x, b.y, c.x, c.y, d.x, d.y]
    }
}

fn rect(r: [f64; 4]) -> PdfRect {
    PdfRect { x0: r[0], y0: r[1], x1: r[2], y1: r[3] }
}

/// One glyph of a page's text.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PdfGlyph {
    /// Its text (a ligature has several letters).
    pub text: String,
    /// Its box.
    pub rect: PdfRect,
    /// Its line, from 0 in reading order.
    pub line: u32,
    /// A word break comes before it.
    pub space_before: bool,
}

/// A page's text, for selecting and copying.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PdfPageText {
    /// The glyphs in reading order.
    pub glyphs: Vec<PdfGlyph>,
    /// Some of the page's text could not be read (it was cut at the
    /// engine's limits).
    pub truncated: bool,
}

/// Glyphs `start..end` of a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct PdfGlyphRange {
    /// The first glyph.
    pub start: u32,
    /// One past the last.
    pub end: u32,
}

/// How a search matches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct PdfSearchOptions {
    /// Letters match in case.
    pub case_sensitive: bool,
    /// Whole words only.
    pub whole_words: bool,
}

/// A place a search found.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PdfHit {
    /// The page.
    pub page: u32,
    /// The glyphs found.
    pub glyphs: PdfGlyphRange,
    /// One quad per line, to draw the hit and to highlight it.
    pub quads: Vec<PdfQuad>,
    /// The words around it, for the list.
    pub context: String,
}

/// How a search ended.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PdfSearchDone {
    /// Hits handed out.
    pub hits: u32,
    /// Pages searched, from the first.
    pub pages: u32,
    /// The listener stopped it.
    pub stopped: bool,
    /// Pages whose text could not be read.
    pub unreadable: Vec<u32>,
}

/// Hears a search's hits as they are found, on the searching thread.
#[uniffi::export(with_foreign)]
pub trait PdfSearchSink: Send + Sync {
    /// A hit, in page order. `false` stops the search.
    fn hit(&self, hit: PdfHit) -> bool;
    /// Every page up to `page` is searched (for "page 120 of 500").
    /// `false` stops the search.
    fn page_done(&self, page: u32) -> bool;
}

/// Text markup the apps add.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum PdfMarkup {
    /// A highlight.
    Highlight,
    /// An underline.
    Underline,
}

/// Marks placed in a printed box by the PDF annotate bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum PdfFormMark {
    /// A check mark, or toggle the checkbox under the press.
    Tick,
    /// Two crossing strokes.
    Cross,
    /// A filled circle.
    Dot,
}

/// An 8-bit colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct PdfColor {
    /// Red.
    pub red: u8,
    /// Green.
    pub green: u8,
    /// Blue.
    pub blue: u8,
}

/// What a comment changes of the engine's default look (`None` keeps it).
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct PdfCommentStyle {
    /// Its colour.
    pub color: Option<PdfColor>,
    /// Opacity, 0 to 1.
    pub opacity: Option<f64>,
    /// Line width in points (ink).
    pub width: Option<f64>,
}

impl From<PdfCommentStyle> for pdf::CommentStyle {
    fn from(s: PdfCommentStyle) -> Self {
        pdf::CommentStyle { color: s.color.map(rgb), opacity: s.opacity, width: s.width }
    }
}

fn rgb(c: PdfColor) -> [u8; 3] {
    [c.red, c.green, c.blue]
}

/// A shape the annotate bar draws, in view space.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum PdfShape {
    /// A rectangle.
    Rectangle {
        /// Its box.
        rect: PdfRect,
    },
    /// An oval inside a box.
    Oval {
        /// Its box.
        rect: PdfRect,
    },
    /// A straight line.
    Line {
        /// Its start.
        from: PdfPoint,
        /// Its end.
        to: PdfPoint,
    },
    /// A line with an arrowhead at `to`.
    Arrow {
        /// Its start.
        from: PdfPoint,
        /// What it points at.
        to: PdfPoint,
    },
}

impl From<PdfShape> for pdf::DrawnShape {
    fn from(s: PdfShape) -> Self {
        let r = |r: PdfRect| [r.x0, r.y0, r.x1, r.y1];
        let p = |p: PdfPoint| [p.x, p.y];
        match s {
            PdfShape::Rectangle { rect } => pdf::DrawnShape::Rectangle(r(rect)),
            PdfShape::Oval { rect } => pdf::DrawnShape::Oval(r(rect)),
            PdfShape::Line { from, to } => pdf::DrawnShape::Line { from: p(from), to: p(to) },
            PdfShape::Arrow { from, to } => pdf::DrawnShape::Arrow { from: p(from), to: p(to) },
        }
    }
}

/// One bookmark of the document's outline.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PdfOutlineEntry {
    /// Its title.
    pub title: String,
    /// 0 for a top-level bookmark, 1 under it, ...
    pub depth: u32,
    /// The page it goes to (none: it goes elsewhere).
    pub page: Option<u32>,
    /// How far down that page, in points, when it says.
    pub top: Option<f64>,
}

/// Where a link on a page goes.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum PdfLinkGo {
    /// A page of this document (from 0) and how far down it, in points,
    /// when the link says.
    Page {
        /// The page, from 0.
        page: u32,
        /// How far down it, in points.
        top: Option<f64>,
    },
    /// A web (http, https) or mail address.
    Web {
        /// The address.
        url: String,
    },
}

/// A link on a page: its box in view space and where it goes. Only links
/// to a place in the file, the web or mail are listed.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PdfLink {
    /// Its box in view space.
    pub rect: PdfRect,
    /// Where it goes.
    pub go: PdfLinkGo,
}

/// A comment in the file.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PdfComment {
    /// The page.
    pub page: u32,
    /// Its place among the page's annotations.
    pub index: u32,
    /// The PDF subtype: `Highlight`, `Underline`, `Ink`, `Text` (a note), ...
    pub kind: String,
    /// Its id (`/NM`), as the add calls return it.
    pub id: Option<String>,
    /// Who made it.
    pub author: Option<String>,
    /// Its text.
    pub contents: Option<String>,
    /// When it was last changed (a PDF date, `D:20261202120000Z`).
    pub modified: Option<String>,
    /// Its box.
    pub rect: PdfRect,
    /// Its colour, 0 to 1 each (red, green, blue).
    pub color: Option<Vec<f64>>,
    /// The id of the comment it answers.
    pub in_reply_to: Option<String>,
}

/// A form field's kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum PdfFieldKind {
    /// Text.
    Text,
    /// A check box.
    CheckBox,
    /// A radio group.
    Radio,
    /// A drop-down.
    Combo,
    /// A list.
    List,
    /// A button (not filled).
    PushButton,
    /// A place to sign (not filled).
    Signature,
}

/// One choice of a combo or list box.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PdfFieldOption {
    /// The value a fill names.
    pub export: String,
    /// What it shows.
    pub label: String,
}

/// Where a field is drawn.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PdfFieldWidget {
    /// The page.
    pub page: u32,
    /// Its box.
    pub rect: PdfRect,
    /// A check box's or radio button's on state (what a radio choice names).
    pub on_state: Option<String>,
}

/// A form field.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PdfFormField {
    /// Its full name, what a fill names.
    pub name: String,
    /// Its kind.
    pub kind: PdfFieldKind,
    /// Its value(s).
    pub value: Vec<String>,
    /// A combo's or list's choices.
    pub options: Vec<PdfFieldOption>,
    /// It cannot be changed.
    pub read_only: bool,
    /// It must be filled.
    pub required: bool,
    /// Several lines of text.
    pub multiline: bool,
    /// Several choices allowed.
    pub multi_select: bool,
    /// The most characters.
    pub max_len: Option<u32>,
    /// Its label for screen readers.
    pub tooltip: Option<String>,
    /// Where it is drawn, in tab order (the keyboard's next and previous).
    pub widgets: Vec<PdfFieldWidget>,
    /// Its scripts need JavaScript (the form is filled on the web).
    pub needs_scripts: bool,
}

/// A value to fill in.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum PdfFieldInput {
    /// Text.
    Text {
        /// The text.
        text: String,
    },
    /// A check box.
    Check {
        /// Ticked.
        on: bool,
    },
    /// A radio choice (an export value or on state), or none.
    Radio {
        /// The chosen button. Not called `choice`: C#'s record for this
        /// variant would have a property named like the `Choice` variant
        /// beside it, which does not compile (uniffi-bindgen-cs).
        selected: Option<String>,
    },
    /// A combo's or list's chosen export values.
    Choice {
        /// The values.
        values: Vec<String>,
    },
}

/// One field's value in a fill.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PdfFieldValue {
    /// The field's name.
    pub name: String,
    /// Its new value.
    pub input: PdfFieldInput,
}

/// A save's outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct PdfSaved {
    /// The file's size now, in bytes.
    pub size: u64,
    /// The edits were appended to the file as it was.
    pub incremental: bool,
}

/// What a PDF's own security settings allow the person who opened it
/// (everything for a PDF with none): each kind of change is a permission
/// of its own, so a form locked against changes may still be filled and
/// signed in its signature fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct PdfAllows {
    /// Filling the form's fields and signing its signature fields.
    pub fill: bool,
    /// Comments, highlights, drawings and stamps.
    pub annotate: bool,
    /// Changing the content: what is drawn on a page (a signature put
    /// anywhere but a signature field), text, pictures, fields.
    pub modify: bool,
}

/// One of the form's empty signature fields, where a signature goes into
/// the field itself.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PdfSignatureField {
    /// The field's full name.
    pub name: String,
    /// The page, 0-based.
    pub page: u32,
    /// Its box in view space.
    pub rect: PdfRect,
}

/// A scan's pages (JPEG files, in order, already turned and cropped) as
/// one PDF written to `out`: Scan's save on both platforms.
#[uniffi::export]
pub fn pdf_from_scan(pages: Vec<String>, out: String) -> Result<(), PdfError> {
    let io = |e: std::io::Error| PdfError::Io { detail: e.to_string() };
    let bytes = pages.iter().map(std::fs::read).collect::<Result<Vec<_>, _>>().map_err(io)?;
    std::fs::write(&out, pdf::scan_pdf(&bytes)?).map_err(io)
}

/// An open PDF.
#[derive(uniffi::Object)]
pub struct PdfDocument {
    pdf: Mutex<Pdf>,
}

impl PdfDocument {
    /// The document, for one call.
    fn pdf(&self) -> MutexGuard<'_, Pdf> {
        // A panic in the engine is turned into an error before it gets here;
        // the document is whole either way (edits work on copies).
        self.pdf.lock().unwrap_or_else(|p| p.into_inner())
    }
}

#[uniffi::export]
impl PdfDocument {
    /// Opens the PDF at `path` (the core's copy), with its password if it
    /// has one.
    #[uniffi::constructor]
    pub fn open(path: String, password: Option<String>) -> Result<Arc<Self>, PdfError> {
        let pdf = Pdf::open(Path::new(&path), password.as_deref())?;
        Ok(Arc::new(PdfDocument { pdf: Mutex::new(pdf) }))
    }

    /// How many pages.
    pub fn page_count(&self) -> u32 {
        self.pdf().page_count()
    }

    /// A point in the PDF's user space (PDFKit's page coordinates) in the
    /// page's view space.
    pub fn view_point(&self, page: u32, user: PdfPoint) -> Result<PdfPoint, PdfError> {
        let [x, y] = self.pdf().view_point(page, [user.x, user.y])?;
        Ok(PdfPoint { x, y })
    }

    /// A point in the page's view space in the PDF's user space.
    pub fn user_point(&self, page: u32, view: PdfPoint) -> Result<PdfPoint, PdfError> {
        let [x, y] = self.pdf().user_point(page, [view.x, view.y])?;
        Ok(PdfPoint { x, y })
    }

    /// Writes the document as it stands, unsaved edits included, to `path`
    /// for the platform's renderer to draw (nothing is saved; see
    /// `save_to`).
    pub fn write_shown(&self, path: String) -> Result<(), PdfError> {
        Ok(self.pdf().write_shown(Path::new(&path))?)
    }

    /// Display only. Android needs a one-page copy for visible comments.
    pub fn annotated_page(&self, page: u32) -> Result<Option<Vec<u8>>, PdfError> {
        Ok(self.pdf().annotated_page(page)?)
    }

    /// Every page's size as shown, to lay the pages out before drawing.
    pub fn page_sizes(&self) -> Vec<PdfPageSize> {
        self.pdf()
            .page_sizes()
            .into_iter()
            .map(|p| PdfPageSize { width: p.width, height: p.height, rotation: p.rotation })
            .collect()
    }

    /// It carries a signature: edits are refused with
    /// [`PdfError::Signed`] until the person agrees.
    pub fn is_signed(&self) -> bool {
        self.pdf().is_signed()
    }

    /// An XFA form (read only here).
    pub fn is_xfa(&self) -> bool {
        self.pdf().is_xfa()
    }

    /// There are edits not saved yet.
    pub fn is_modified(&self) -> bool {
        self.pdf().is_modified()
    }

    /// The person agreed that changing this signed PDF may make its
    /// signatures invalid.
    pub fn agree_signatures_may_break(&self) {
        self.pdf().agree_signatures_may_break();
    }

    /// A page's text.
    pub fn page_text(&self, page: u32) -> Result<PdfPageText, PdfError> {
        let text = self.pdf().page_text(page)?;
        let glyphs = text
            .glyphs
            .into_iter()
            .map(|g| PdfGlyph { text: g.text, rect: rect(g.rect), line: g.line, space_before: g.space_before })
            .collect();
        Ok(PdfPageText { glyphs, truncated: text.truncated })
    }

    /// The glyph under (or nearest) a point, to start a selection.
    pub fn glyph_at(&self, page: u32, at: PdfPoint) -> Result<Option<u32>, PdfError> {
        Ok(self.pdf().glyph_at(page, at.x, at.y)?)
    }

    /// The word around a glyph.
    pub fn word_at(&self, page: u32, glyph: u32) -> Result<Option<PdfGlyphRange>, PdfError> {
        Ok(self.pdf().word_at(page, glyph)?.map(|(start, end)| PdfGlyphRange { start, end }))
    }

    /// The text of a selection, to copy.
    pub fn text_of(&self, page: u32, glyphs: PdfGlyphRange) -> Result<String, PdfError> {
        Ok(self.pdf().text_of(page, glyphs.start, glyphs.end)?)
    }

    /// A selection's quads, to draw it and to highlight it.
    pub fn selection_quads(&self, page: u32, glyphs: PdfGlyphRange) -> Result<Vec<PdfQuad>, PdfError> {
        Ok(self.pdf().selection_quads(page, glyphs.start, glyphs.end)?.into_iter().map(PdfQuad::from).collect())
    }

    /// A selection as the reader's mark keeps it on Hearth: boxes as
    /// fractions of the page (with the page numbered from 1, Hearth's
    /// `{"page": n, "rects": [[x0, y0, x1, y1], ...]}`).
    pub fn mark_rects(&self, page: u32, glyphs: PdfGlyphRange) -> Result<Vec<PdfRect>, PdfError> {
        Ok(self.pdf().mark_rects(page, glyphs.start, glyphs.end)?.into_iter().map(rect).collect())
    }

    /// Searches every page, telling `sink` of each hit in page order as it
    /// is found; returns when done or stopped. The document stays usable
    /// meanwhile (the search reads the file as last saved).
    pub fn search(&self, query: String, options: PdfSearchOptions, sink: Arc<dyn PdfSearchSink>) -> PdfSearchDone {
        let searcher = self.pdf().searcher();
        let mut adapter = SinkAdapter(sink);
        let options = pdf::SearchOptions { case_sensitive: options.case_sensitive, whole_words: options.whole_words };
        let done = searcher.run(&query, options, &mut adapter);
        PdfSearchDone { hits: done.hits, pages: done.pages, stopped: done.stopped, unreadable: done.unreadable }
    }

    /// The comments in the file, as it stands now.
    pub fn comments(&self) -> Vec<PdfComment> {
        self.pdf().comments().into_iter().map(comment).collect()
    }

    /// The document's bookmarks, in reading order.
    pub fn outline(&self) -> Vec<PdfOutlineEntry> {
        self.pdf()
            .outline()
            .iter()
            .map(|e| PdfOutlineEntry { title: e.title.clone(), depth: e.depth, page: e.page, top: e.top })
            .collect()
    }

    /// The links on `page` (from 0) a tap follows.
    pub fn links(&self, page: u32) -> Vec<PdfLink> {
        self.pdf()
            .links_on(page)
            .into_iter()
            .map(|l| PdfLink {
                rect: PdfRect { x0: l.rect[0], y0: l.rect[1], x1: l.rect[2], y1: l.rect[3] },
                go: match l.go {
                    pdf::LinkGo::Page { page, top } => PdfLinkGo::Page { page, top },
                    pdf::LinkGo::Web(url) => PdfLinkGo::Web { url },
                },
            })
            .collect()
    }

    /// Places a mark in a printed box or ticks a form checkbox.
    pub fn mark_box(&self, page: u32, at: PdfPoint, mark: PdfFormMark, author: String) -> Result<(), PdfError> {
        let mark = match mark {
            PdfFormMark::Tick => pdf::FormMark::Tick,
            PdfFormMark::Cross => pdf::FormMark::Cross,
            PdfFormMark::Dot => pdf::FormMark::Dot,
        };
        Ok(self.pdf().mark_box(page, [at.x, at.y], mark, &author)?)
    }

    /// Draws a shape. Returns the comment's id.
    pub fn add_shape(
        &self,
        page: u32,
        shape: PdfShape,
        style: PdfCommentStyle,
        contents: String,
        author: String,
    ) -> Result<String, PdfError> {
        Ok(self.pdf().add_shape(page, shape.into(), style.into(), &contents, &author)?)
    }

    /// Places a text box showing `text` (12 points when `font_size` is
    /// none). Returns the comment's id.
    pub fn add_text_box(
        &self,
        page: u32,
        rect: PdfRect,
        text: String,
        font_size: Option<f64>,
        style: PdfCommentStyle,
        author: String,
    ) -> Result<String, PdfError> {
        let r = [rect.x0, rect.y0, rect.x1, rect.y1];
        Ok(self.pdf().add_text_box(page, r, &text, font_size, style.into(), &author)?)
    }

    /// The comment the eraser touches at `at`, within `reach` points.
    pub fn comment_at(&self, page: u32, at: PdfPoint, reach: f64) -> Option<PdfComment> {
        self.pdf().comment_at(page, [at.x, at.y], reach).map(comment)
    }

    /// Deletes a comment (its page and index, from [`PdfDocument::comments`]
    /// or [`PdfDocument::comment_at`]) with its replies.
    pub fn delete_comment(&self, page: u32, index: u32) -> Result<(), PdfError> {
        Ok(self.pdf().delete_comment(page, index)?)
    }

    /// Whether an edit can be undone (edits since the last save).
    pub fn can_undo(&self) -> bool {
        self.pdf().can_undo()
    }

    /// Whether an undone edit can be made again.
    pub fn can_redo(&self) -> bool {
        self.pdf().can_redo()
    }

    /// Takes back the last edit; false when there was none.
    pub fn undo(&self) -> bool {
        self.pdf().undo()
    }

    /// Makes the last undone edit again; false when there was none.
    pub fn redo(&self) -> bool {
        self.pdf().redo()
    }

    /// Highlights or underlines text (quads from a selection or a hit).
    /// `author` is the account's username, as the web signs comments.
    /// Returns the comment's id.
    pub fn add_markup(
        &self,
        page: u32,
        kind: PdfMarkup,
        quads: Vec<PdfQuad>,
        style: PdfCommentStyle,
        contents: String,
        author: String,
    ) -> Result<String, PdfError> {
        let quads: Vec<[f64; 8]> = quads.into_iter().map(Into::into).collect();
        let kind = match kind {
            PdfMarkup::Highlight => pdf::Markup::Highlight,
            PdfMarkup::Underline => pdf::Markup::Underline,
        };
        Ok(self.pdf().add_markup(page, kind, &quads, style.into(), &contents, &author)?)
    }

    /// Draws freehand strokes. Returns the comment's id.
    pub fn add_ink(
        &self,
        page: u32,
        strokes: Vec<Vec<PdfPoint>>,
        style: PdfCommentStyle,
        contents: String,
        author: String,
    ) -> Result<String, PdfError> {
        let strokes: Vec<Vec<[f64; 2]>> =
            strokes.into_iter().map(|s| s.into_iter().map(|p| [p.x, p.y]).collect()).collect();
        Ok(self.pdf().add_ink(page, &strokes, style.into(), &contents, &author)?)
    }

    /// Places a note at `at` (its icon's top-left). Returns its id.
    pub fn add_note(
        &self,
        page: u32,
        at: PdfPoint,
        text: String,
        color: Option<PdfColor>,
        author: String,
    ) -> Result<String, PdfError> {
        Ok(self.pdf().add_note(page, [at.x, at.y], &text, color.map(rgb), &author)?)
    }

    /// The form's fields.
    pub fn form_fields(&self) -> Vec<PdfFormField> {
        self.pdf().form_fields().into_iter().map(form_field).collect()
    }

    /// Fills fields, all or none.
    pub fn fill(&self, values: Vec<PdfFieldValue>) -> Result<(), PdfError> {
        let values: Vec<(String, pdf::FieldInput)> = values
            .into_iter()
            .map(|v| {
                let input = match v.input {
                    PdfFieldInput::Text { text } => pdf::FieldInput::Text(text),
                    PdfFieldInput::Check { on } => pdf::FieldInput::Check(on),
                    PdfFieldInput::Radio { selected } => pdf::FieldInput::Radio(selected),
                    PdfFieldInput::Choice { values } => pdf::FieldInput::Choice(values),
                };
                (v.name, input)
            })
            .collect();
        Ok(self.pdf().fill(&values)?)
    }

    /// What the PDF's security settings allow.
    pub fn allows(&self) -> PdfAllows {
        let a = self.pdf().allows();
        PdfAllows { fill: a.fill, annotate: a.annotate, modify: a.modify }
    }

    /// The form's empty signature fields a person can sign, in the
    /// engine's order (each place a field is drawn).
    pub fn signature_fields(&self) -> Vec<PdfSignatureField> {
        self.pdf().signature_fields().into_iter().map(signature_field).collect()
    }

    /// The signature field a tap at `at` on `page` means (under it, or
    /// the nearest a fingertip away); none away from every one.
    pub fn signature_field_near(&self, page: u32, at: PdfPoint) -> Option<PdfSignatureField> {
        self.pdf().signature_field_near(page, [at.x, at.y]).map(signature_field)
    }

    /// Why signing with `with` in a signature field (`in_field`) or
    /// anywhere else on a page is refused by the PDF's settings, in the
    /// words to show, before any work; none when it is allowed. The
    /// picture alone in a field fills the field (Hearth's `sign_field`);
    /// anything else is drawn onto the page, a change of content.
    pub fn sign_refusal(&self, in_field: bool, with: crate::SignWith) -> Option<String> {
        let kind = match with {
            crate::SignWith::Picture => pdf::SignKind::Picture,
            crate::SignWith::Hearth | crate::SignWith::Own => pdf::SignKind::Certificate,
        };
        self.pdf().sign_refusal(in_field, kind).map(str::to_owned)
    }

    /// Saves the edits into the file at `path` (the core's copy) as an
    /// incremental update, then they are the base of further edits. Send
    /// it to Hearth with `Hearth::save_edit`.
    pub fn save_to(&self, path: String) -> Result<PdfSaved, PdfError> {
        let saved = self.pdf().save_to(Path::new(&path))?;
        Ok(PdfSaved { size: saved.bytes.len() as u64, incremental: saved.incremental })
    }
}

/// The core's comment as the apps'.
fn comment(c: pdf::Comment) -> PdfComment {
    PdfComment {
        page: c.page,
        index: c.index,
        kind: c.kind,
        id: c.id,
        author: c.author,
        contents: c.contents,
        modified: c.modified,
        rect: rect(c.rect),
        color: c.color.map(|c| c.to_vec()),
        in_reply_to: c.in_reply_to,
    }
}

/// The core's signature field as the apps'.
fn signature_field(f: pdf::SignatureField) -> PdfSignatureField {
    PdfSignatureField { name: f.name, page: f.page, rect: rect(f.rect) }
}

/// The core's form field as the apps'.
fn form_field(f: pdf::FormField) -> PdfFormField {
    let kind = match f.kind {
        pdf::FieldKind::Text => PdfFieldKind::Text,
        pdf::FieldKind::CheckBox => PdfFieldKind::CheckBox,
        pdf::FieldKind::Radio => PdfFieldKind::Radio,
        pdf::FieldKind::Combo => PdfFieldKind::Combo,
        pdf::FieldKind::List => PdfFieldKind::List,
        pdf::FieldKind::PushButton => PdfFieldKind::PushButton,
        pdf::FieldKind::Signature => PdfFieldKind::Signature,
    };
    PdfFormField {
        name: f.name,
        kind,
        value: f.value,
        options: f.options.into_iter().map(|o| PdfFieldOption { export: o.export, label: o.label }).collect(),
        read_only: f.read_only,
        required: f.required,
        multiline: f.multiline,
        multi_select: f.multi_select,
        max_len: f.max_len,
        tooltip: f.tooltip,
        widgets: f
            .widgets
            .into_iter()
            .map(|w| PdfFieldWidget { page: w.page, rect: rect(w.rect), on_state: w.on_state })
            .collect(),
        needs_scripts: f.needs_scripts,
    }
}

/// The app's search listener as the core's.
struct SinkAdapter(Arc<dyn PdfSearchSink>);

impl pdf::SearchSink for SinkAdapter {
    fn hit(&mut self, hit: pdf::Hit) -> bool {
        self.0.hit(PdfHit {
            page: hit.page,
            glyphs: PdfGlyphRange { start: hit.start, end: hit.end },
            quads: hit.quads.into_iter().map(PdfQuad::from).collect(),
            context: hit.context,
        })
    }
    fn page_done(&mut self, page: u32) -> bool {
        self.0.page_done(page)
    }
}
