//! Comments in the file (annotations): reading them, and adding
//! highlights, underlines, ink and notes.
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
use pdfcraft_annot::{NewAnnotation, NoteIcon, Shape, Style};

/// The kinds of text markup the apps add.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Markup {
    /// A highlight over text.
    Highlight,
    /// A line under text.
    Underline,
}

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

    /// Adds one comment as the engine's `AddAnnotation` edit: refused
    /// unless the document takes comments, made on a copy so a refusal
    /// leaves the document as it was.
    fn add_comment(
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
        let mut next = self.cos.clone();
        pdfcraft_annot::add_annotation(&mut next, &new, &meta)?;
        self.cos = next;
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
