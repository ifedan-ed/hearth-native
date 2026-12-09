//! The document's outline (bookmarks) for the reader's contents list:
//! the engine's inspection reads it once at open (bounded to the
//! engine's window and depth); here it is flattened in reading order with
//! each entry's depth, and its place given in view space, so both apps
//! draw the same list from the same data (Android's PdfRenderer has no
//! outline of its own; PDFKit's would differ on damaged files).

use crate::Pdf;
use pdfcraft_render::{DestView, OutlineItem, PageInfo};

/// One bookmark.
#[derive(Debug, Clone, PartialEq)]
pub struct OutlineEntry {
    /// Its title.
    pub title: String,
    /// How deep it sits: 0 for a top-level bookmark.
    pub depth: u32,
    /// The page it goes to, 0-based; `None` for one that goes elsewhere
    /// (a web address, another file) or nowhere.
    pub page: Option<u32>,
    /// How far down that page it points, in view-space points, when the
    /// bookmark says (`/XYZ` or `/FitH` with a top).
    pub top: Option<f64>,
}

impl Pdf {
    /// The bookmarks, in reading order.
    pub fn outline(&self) -> &[OutlineEntry] {
        &self.outline
    }
}

/// The outline tree as a list, parents before their children.
pub(crate) fn flatten(items: &[OutlineItem], pages: &[PageInfo]) -> Vec<OutlineEntry> {
    let mut out = Vec::new();
    walk(items, pages, 0, &mut out);
    out
}

fn walk(items: &[OutlineItem], pages: &[PageInfo], depth: u32, out: &mut Vec<OutlineEntry>) {
    for item in items {
        let page = item.page.and_then(|p| u32::try_from(p).ok()).filter(|p| (*p as usize) < pages.len());
        let top = page.and_then(|p| top_of(&item.view, &pages[p as usize]));
        out.push(OutlineEntry { title: item.title.clone(), depth, page, top });
        walk(&item.children, pages, depth + 1, out);
    }
}

/// The view-space y a destination puts at the top of the screen, when it
/// names one.
pub(crate) fn top_of(view: &DestView, page: &PageInfo) -> Option<f64> {
    let top = match view {
        DestView::Xyz { top, .. } | DestView::FitH { top } => (*top)?,
        DestView::FitR { rect } => rect[3],
        _ => return None,
    };
    let [x0, ..] = page.crop;
    let y = page.user_to_view(x0, top)[1];
    Some(f64::from(y.clamp(0.0, page.height)))
}
