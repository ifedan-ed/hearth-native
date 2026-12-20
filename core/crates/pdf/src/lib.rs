//! hearth-core-pdf: a PDF on the device, read and changed by Hearth's own
//! PDF engine (projects/hearth-pdfcraft at the commit in ENGINE_REV), the
//! code the web's text layer and the server's edits run. The apps draw the
//! pages themselves (PDFKit, PdfRenderer); everything that reads or
//! changes the file is here, so an edit made on a phone is the edit the
//! server makes for the web (docs/plans/pdf-native.md).
//!
//! One [`Pdf`] per open file, opened from the core's copy of it. Calls
//! take pages 0-based and places on a page in its view space: points,
//! origin at the top-left of the page as shown (after `/Rotate`), y down,
//! as the engine's text layer reports them and its tools take them.
//!
//! One module per job:
//!   - geometry: the pages' sizes, and view space to the PDF's own;
//!   - text: a page's text with its glyphs' boxes, selections as the
//!     quads a highlight takes and as the reader's marks, and search over
//!     every page with hits handed out as they are found;
//!   - comments: the comments in the file, and adding highlights,
//!     underlines, ink and notes exactly as the server's `comment_add`;
//!   - display: a marked page with its appearances for Android;
//!   - forms: the fields, and filling them as the server's `form_fill`;
//!   - save: the edits written as an incremental update, as the server's
//!     `doc_save` with `full: false`, stamped with the time and fresh ids;
//!   - scan: a scan's pages (JPEG pictures) as a new PDF, for the apps'
//!     Scan (the one job here that does not need the engine).
//!   - history: undo and redo of the edits made since the last save;
//!   - signing: what the PDF's security settings allow, and whether a
//!     signature at a place goes into a signature field or onto the page;
//!   - outline: the document's bookmarks, for the reader's contents;
//!   - links: the links on each page a tap follows (a place in the file,
//!     the web or mail).
//!
//! Saving back to Hearth is the files crate's (`Files::save_edit`: an
//! upload that replaces only the version the edit started from).

mod comments;
#[cfg(any(test, feature = "corpus"))]
pub mod corpus;
mod display;
mod error;
mod forms;
mod geometry;
mod history;
mod links;
mod outline;
mod save;
mod scan;
mod signing;
mod text;

#[cfg(test)]
mod tests;

pub use comments::{Comment, CommentStyle, DrawnShape, Markup};
pub use error::PdfError;
pub use forms::{FieldInput, FieldKind, FieldOption, FieldWidget, FormField, FormMark};
pub use geometry::PageSize;
pub use links::{LinkEntry, LinkGo};
pub use outline::OutlineEntry;
pub use save::{Clock, Saved};
pub use scan::scan_pdf;
pub use signing::{Allows, FIELD_REACH, SignKind, SignatureField};
pub use text::{Glyph, Hit, PageText, SearchDone, SearchOptions, SearchSink, Searcher};

use pdfcraft_render::{PageInfo, PageRenderer, RenderConfig};
use std::path::Path;
use std::sync::{Arc, Mutex};

/// An open PDF: the bytes as last saved, the document being edited on top
/// of them, and what the engine read from them once.
pub struct Pdf {
    /// The file as opened or last saved: what an incremental save appends to.
    saved: Arc<Vec<u8>>,
    /// The password that opened it (kept to read the saved bytes again).
    password: Option<String>,
    /// The engine's object layer: the saved bytes plus the edits since.
    cos: pdfcraft_cos::Document,
    /// Each page's displayed size, crop box and rotation, read by the
    /// engine's inspection (the geometry the server's tools convert with).
    pages: Vec<PageInfo>,
    /// The PDF is an XFA form (the apps change nothing in it).
    xfa: bool,
    /// The PDF has a signed signature field.
    signed: bool,
    /// The person agreed that edits may make the signatures invalid.
    signatures_may_break: bool,
    /// The text layer's reader of the saved bytes, kept between pages so
    /// the file is parsed once; behind a lock because reading text needs
    /// it mutable while the document is shared.
    reader: Mutex<PageRenderer>,
    /// Pages whose text was read, by page index.
    texts: Mutex<std::collections::HashMap<usize, Arc<pdfcraft_render::PageText>>>,
    /// Where edits get their time from.
    clock: Clock,
    /// Undo and redo since the last save (history.rs).
    history: history::History,
    /// The bookmarks, flattened in reading order (outline.rs).
    outline: Vec<OutlineEntry>,
    /// The links a tap may follow (links.rs).
    links: Vec<LinkEntry>,
    /// Pages that may need comments drawn for Android. The opening
    /// inspection already has them. Undo can leave a harmless extra hint.
    marked_pages: std::collections::HashSet<usize>,
}

impl Pdf {
    /// Opens the PDF at `path` (the core's copy of a file), with its
    /// password when it has one; times come from the device's clock.
    pub fn open(path: &Path, password: Option<&str>) -> Result<Pdf, PdfError> {
        let bytes = std::fs::read(path).map_err(|e| PdfError::Io(e.to_string()))?;
        Pdf::from_bytes(bytes, password, Clock::system())
    }

    /// Opens a PDF from its bytes. `clock` dates the edits and the save
    /// (tests pin it to compare files byte for byte).
    pub fn from_bytes(bytes: Vec<u8>, password: Option<&str>, clock: Clock) -> Result<Pdf, PdfError> {
        let saved = Arc::new(bytes);
        let cos = pdfcraft_cos::Document::open_with_password(saved.clone(), password)?;
        let info = pdfcraft_render::inspect(saved.clone(), password)?;
        let signed = forms::is_signed(&cos);
        let outline = outline::flatten(&info.outline, &info.pages);
        let links = links::collect(&info.links, &info.pages);
        let marked_pages = info
            .annotations
            .iter()
            .filter(|a| pdfcraft_annot::is_comment_subtype(&a.subtype))
            .map(|a| a.page)
            .collect();
        Ok(Pdf {
            reader: Mutex::new(reader_for(&saved, password)),
            saved,
            password: password.map(str::to_owned),
            cos,
            pages: info.pages,
            xfa: info.xfa.is_some(),
            signed,
            signatures_may_break: false,
            texts: Mutex::new(std::collections::HashMap::new()),
            clock,
            history: history::History::default(),
            outline,
            links,
            marked_pages,
        })
    }

    /// How many pages the PDF has.
    pub fn page_count(&self) -> u32 {
        self.pages.len() as u32
    }

    /// Whether the PDF carries a signature (edits then wait for
    /// [`Pdf::agree_signatures_may_break`]).
    pub fn is_signed(&self) -> bool {
        self.signed
    }

    /// Whether the PDF is an XFA form (nothing in it is changed here).
    pub fn is_xfa(&self) -> bool {
        self.xfa
    }

    /// The person agreed that changing this signed PDF may make its
    /// signatures invalid (the web asks the same before its edits).
    pub fn agree_signatures_may_break(&mut self) {
        self.signatures_may_break = true;
    }

    /// Whether there are edits not yet saved.
    pub fn is_modified(&self) -> bool {
        self.cos.is_modified()
    }

    /// The page's geometry, or [`PdfError::NoSuchPage`].
    fn page(&self, page: u32) -> Result<&PageInfo, PdfError> {
        self.pages.get(page as usize).ok_or(PdfError::NoSuchPage { page, count: self.page_count() })
    }

    /// Refuses a change this document does not take: an XFA form, a
    /// signed PDF the person has not agreed to change, or one whose own
    /// permissions forbid `what` (`allowed` reads them). The order is the
    /// server's: what the file is, then what it allows.
    fn may_change(&self, what: &'static str, allowed: fn(&pdfcraft_cos::Permissions) -> bool) -> Result<(), PdfError> {
        if self.xfa {
            return Err(PdfError::XfaForm);
        }
        if self.signed && !self.signatures_may_break {
            return Err(PdfError::Signed);
        }
        match self.cos.permissions() {
            Some(p) if !allowed(&p) => Err(PdfError::NotPermitted(what)),
            _ => Ok(()),
        }
    }
}

/// The text layer's reader for `bytes`, as the server's text tools make it.
fn reader_for(bytes: &Arc<Vec<u8>>, password: Option<&str>) -> PageRenderer {
    PageRenderer::new(bytes.clone(), RenderConfig { password: password.map(Arc::from), ..Default::default() })
}
