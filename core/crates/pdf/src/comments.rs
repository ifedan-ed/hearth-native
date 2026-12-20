//! Comments in the file (annotations): reading them, adding highlights,
//! underlines, ink, notes, shapes and text boxes, and deleting them (the
//! eraser).
//!
//! Each addition is the server's `comment_add` (the engine's automation
//! tool that Hearth's PDF edits run) step for step: the same shape from
//! the same view-space arguments through the same conversion, the
//! engine's default style for that shape with only what the call names
//! changed, then the engine's `add_annotation` on the document. So the
//! objects written are the objects the server writes for the web; the
//! parity tests (core/pdf-parity) hold them equal byte for byte.

use crate::geometry::check_finite;
use crate::{Pdf, PdfError};
use pdfcraft_annot::{LineEnding, NewAnnotation, NoteIcon, Shape, Style};

/// The kinds of text markup the apps add.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Markup {
    /// A highlight over text.
    Highlight,
    /// A line under text.
    Underline,
}

/// A shape drawn on a page, in view space: the server's `comment_add`
/// types `rectangle`, `oval`, `line` and `arrow`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DrawnShape {
    /// A rectangle in `[x0, y0, x1, y1]`.
    Rectangle([f64; 4]),
    /// An oval inside `[x0, y0, x1, y1]`.
    Oval([f64; 4]),
    /// A straight line.
    Line {
        /// Where it starts.
        from: [f64; 2],
        /// Where it ends.
        to: [f64; 2],
    },
    /// A line with an open arrowhead at `to` (the server's arrow without
    /// `endings`).
    Arrow {
        /// Where it starts.
        from: [f64; 2],
        /// The point the arrow points at.
        to: [f64; 2],
    },
}

/// The font size of a text box when the call names none (the server's
/// `comment_add` default).
const TEXT_BOX_FONT_SIZE: f64 = 12.0;

/// What a call changes of the engine's default look for the shape (its
/// colour, opacity and line width); `None` keeps the default, exactly as
/// an argument left out of the server's step does.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct CommentStyle {
    /// The colour as 8-bit red, green, blue (the web's `#rrggbb`).
    pub color: Option<[u8; 3]>,
    /// Opacity, 0 to 1 (clamped as the server clamps it).
    pub opacity: Option<f64>,
    /// Line width in points (ink); at least 0.
    pub width: Option<f64>,
}

/// A comment in the file.
#[derive(Debug, Clone, PartialEq)]
pub struct Comment {
    /// The page, 0-based.
    pub page: u32,
    /// Its place in the page's `/Annots`.
    pub index: u32,
    /// The PDF subtype (`Highlight`, `Underline`, `Ink`, `Text`, ...).
    pub kind: String,
    /// `/NM`, the comment's own id, when it has one.
    pub id: Option<String>,
    /// `/T`, who made it.
    pub author: Option<String>,
    /// `/Contents`, its text.
    pub contents: Option<String>,
    /// `/M`, as written (a PDF date).
    pub modified: Option<String>,
    /// Its box in view space.
    pub rect: [f64; 4],
    /// Its colour, 0 to 1 each.
    pub color: Option<[f64; 3]>,
    /// It replies to another comment (`/IRT`), by `/NM`.
    pub in_reply_to: Option<String>,
}

impl Pdf {
    /// The comments of every page, in page order and `/Annots` order
    /// (popups and form fields left out), as the document stands now.
    pub fn comments(&self) -> Vec<Comment> {
        pdfcraft_annot::summaries(&self.cos)
            .into_iter()
            .filter(|s| pdfcraft_annot::is_comment_subtype(&s.subtype))
            .filter_map(|s| {
                let page = u32::try_from(s.page).ok()?;
                Some(Comment {
                    page,
                    index: u32::try_from(s.index).ok()?,
                    rect: self.rect_to_view(page, s.rect).ok()?,
                    kind: s.subtype,
                    id: s.name,
                    author: s.author,
                    contents: s.contents,
                    modified: s.modified,
                    color: s.color.map(|c| c.map(f64::from)),
                    in_reply_to: s.in_reply_to,
                })
            })
            .collect()
    }

    /// Highlights or underlines text: `quads` in view space, one per
    /// line, corners top-left, top-right, bottom-left, bottom-right (as
    /// [`Pdf::selection_quads`] and search hits give them). Returns the
    /// new comment's `/NM`.
    pub fn add_markup(
        &mut self,
        page: u32,
        kind: Markup,
        quads: &[[f64; 8]],
        style: CommentStyle,
        contents: &str,
        author: &str,
    ) -> Result<String, PdfError> {
        if quads.is_empty() {
            return Err(PdfError::Invalid("a highlight needs the text it marks".into()));
        }
        let quads = quads
            .iter()
            .map(|q| {
                let mut out = [0.0; 8];
                for i in 0..4 {
                    [out[2 * i], out[2 * i + 1]] = self.to_user(page, [q[2 * i], q[2 * i + 1]])?;
                }
                Ok(out)
            })
            .collect::<Result<Vec<_>, PdfError>>()?;
        let kind = match kind {
            Markup::Highlight => pdfcraft_annot::Markup::Highlight,
            Markup::Underline => pdfcraft_annot::Markup::Underline,
        };
        self.add_comment(page, Shape::TextMarkup { kind, quads }, style, contents, author)
    }

    /// Draws freehand strokes (the pen): each stroke a list of points in
    /// view space. Returns the new comment's `/NM`.
    pub fn add_ink(
        &mut self,
        page: u32,
        strokes: &[Vec<[f64; 2]>],
        style: CommentStyle,
        contents: &str,
        author: &str,
    ) -> Result<String, PdfError> {
        if strokes.is_empty() || strokes.iter().any(Vec::is_empty) {
            return Err(PdfError::Invalid("ink needs strokes, each with points".into()));
        }
        let strokes = strokes
            .iter()
            .map(|s| s.iter().map(|p| self.to_user(page, *p)).collect::<Result<Vec<_>, _>>())
            .collect::<Result<Vec<_>, _>>()?;
        self.add_comment(page, Shape::Ink { strokes }, style, contents, author)
    }

    /// Places a note (a sticky note's icon, its top-left at `at` in view
    /// space) holding `text`. Returns the new comment's `/NM`.
    pub fn add_note(
        &mut self,
        page: u32,
        at: [f64; 2],
        text: &str,
        color: Option<[u8; 3]>,
        author: &str,
    ) -> Result<String, PdfError> {
        if text.trim().is_empty() {
            return Err(PdfError::Invalid("a note needs its text".into()));
        }
        check_finite(&at)?;
        let at = self.to_user(page, at)?;
        let style = CommentStyle { color, ..CommentStyle::default() };
        self.add_comment(page, Shape::Note { at, icon: NoteIcon::Comment }, style, text, author)
    }

    /// Draws a shape (rectangle, oval, line or arrow). Returns the new
    /// comment's `/NM`.
    pub fn add_shape(
        &mut self,
        page: u32,
        shape: DrawnShape,
        style: CommentStyle,
        contents: &str,
        author: &str,
    ) -> Result<String, PdfError> {
        let shape = match shape {
            DrawnShape::Rectangle(r) => Shape::Rectangle { rect: self.rect_to_user(page, r)? },
            DrawnShape::Oval(r) => Shape::Oval { rect: self.rect_to_user(page, r)? },
            DrawnShape::Line { from, to } => Shape::Line {
                from: self.to_user(page, from)?,
                to: self.to_user(page, to)?,
                start: LineEnding::None,
                end: LineEnding::None,
            },
            DrawnShape::Arrow { from, to } => Shape::Line {
                from: self.to_user(page, from)?,
                to: self.to_user(page, to)?,
                start: LineEnding::None,
                end: LineEnding::OpenArrow,
            },
        };
        self.add_comment(page, shape, style, contents, author)
    }

    /// Places a text box (FreeText) in `rect` showing `text`, at
    /// `font_size` points (12 when `None`, as the server). Returns the new
    /// comment's `/NM`.
    pub fn add_text_box(
        &mut self,
        page: u32,
        rect: [f64; 4],
        text: &str,
        font_size: Option<f64>,
        style: CommentStyle,
        author: &str,
    ) -> Result<String, PdfError> {
        if text.trim().is_empty() {
            return Err(PdfError::Invalid("a text box needs its text".into()));
        }
        let font_size = font_size.unwrap_or(TEXT_BOX_FONT_SIZE);
        if !(font_size.is_finite() && font_size > 0.0) {
            return Err(PdfError::Invalid("a text box's font size is above 0".into()));
        }
        let rect = self.rect_to_user(page, rect)?;
        self.add_comment(page, Shape::TextBox { rect, font_size }, style, text, author)
    }

    /// Deletes the comment at `index` among the page's annotations (as
    /// [`Pdf::comments`] numbers them), with its pop-up and replies: the
    /// server's `comment_delete`, the eraser's stroke through a comment.
    pub fn delete_comment(&mut self, page: u32, index: u32) -> Result<(), PdfError> {
        self.page(page)?;
        self.may_change("comments", |p| p.annotate())?;
        self.change(|next| {
            pdfcraft_annot::delete_annotation(next, page as usize, index as usize)?;
            Ok(())
        })
    }

    /// The comment the eraser touches at `at` (view space): the topmost
    /// one whose box, grown by `reach` points each way, holds the point.
    pub fn comment_at(&self, page: u32, at: [f64; 2], reach: f64) -> Option<Comment> {
        let [x, y] = at;
        // Drawn last is drawn on top: the highest place in `/Annots`.
        self.comments()
            .into_iter()
            .filter(|c| {
                let r = c.rect;
                c.page == page
                    && c.in_reply_to.is_none()
                    && (r[0] - reach..=r[2] + reach).contains(&x)
                    && (r[1] - reach..=r[3] + reach).contains(&y)
            })
            .max_by_key(|c| c.index)
    }

    /// Adds one comment as the engine's `AddAnnotation` edit: refused
    /// unless the document takes comments, made on a copy so a refusal
    /// leaves the document as it was.
    pub(crate) fn add_comment(
        &mut self,
        page: u32,
        shape: Shape,
        look: CommentStyle,
        contents: &str,
        author: &str,
    ) -> Result<String, PdfError> {
        self.page(page)?;
        self.may_change("comments", |p| p.annotate())?;
        let style = style_for(&shape, look)?;
        let new = NewAnnotation {
            page: page as usize,
            shape,
            style,
            contents: contents.to_owned(),
            author: author.to_owned(),
        };
        let meta = self.clock.meta();
        self.change(|next| {
            pdfcraft_annot::add_annotation(next, &new, &meta)?;
            Ok(())
        })?;
        self.marked_pages.insert(page as usize);
        Ok(meta.id)
    }
}

/// The engine's default style for `shape` with the call's changes, as
/// the server's `comment_add` builds it.
fn style_for(shape: &Shape, look: CommentStyle) -> Result<Style, PdfError> {
    let mut style = Style::default_for(shape);
    if let Some([r, g, b]) = look.color {
        style.color = [r, g, b].map(|c| f64::from(c) / 255.0);
    }
    if let Some(o) = look.opacity {
        check_finite(&[o])?;
        style.opacity = o.clamp(0.0, 1.0);
    }
    if let Some(w) = look.width {
        check_finite(&[w])?;
        style.width = w.max(0.0);
    }
    Ok(style)
}
