//! Places in a file as Hearth keeps them (the reader-progress position),
//! and how far through a file a place is: the web's shapes and sums
//! (web/src/screens/reader/api.ts), so a place saved by the app opens
//! the web at the same words and the other way round.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A place in an EPUB: the chapter (its index in Hearth's reading
/// order), the fraction of the chapter above the screen (`at`, the
/// web's fallback) and the offset of the first character shown in the
/// chapter's text (what finds the place again at any text size).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EpubPlace {
    /// The chapter.
    pub chapter: i64,
    /// How far into the chapter, 0 to 1.
    pub at: f64,
    /// The first character on screen, UTF-16 units into the chapter's text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<i64>,
}

/// A place in a PDF: the page (from 1) and how far down it (0 to 1).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PdfPlace {
    /// The page, from 1.
    pub page: i64,
    /// How far down the page, 0 to 1.
    pub at: f64,
}

/// A place in either kind of file.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Place {
    /// In an EPUB.
    Epub(EpubPlace),
    /// In a PDF.
    Pdf(PdfPlace),
}

impl Place {
    /// Reads Hearth's position (any other members, such as the web's
    /// `zoom`, are left to the web). None: no place yet, or a shape this
    /// build does not know.
    pub fn from_json(v: &Value) -> Option<Place> {
        if v.get("chapter").is_some() {
            serde_json::from_value(v.clone()).ok().map(Place::Epub)
        } else if v.get("page").is_some() {
            serde_json::from_value(v.clone()).ok().map(Place::Pdf)
        } else {
            None
        }
    }

    /// Hearth's position.
    pub fn to_json(&self) -> Value {
        match self {
            Place::Epub(p) => serde_json::to_value(p),
            Place::Pdf(p) => serde_json::to_value(p),
        }
        .unwrap_or(Value::Null)
    }
}

/// How far through a book a place is, 0 to 100, each chapter weighed by
/// its size (Hearth's chapter weights).
pub fn epub_percent(weights: &[i64], p: &EpubPlace) -> f64 {
    let total: i64 = weights.iter().sum();
    let total = if total == 0 { 1 } else { total };
    let chapter = p.chapter.max(0) as usize;
    let before: i64 = weights.iter().take(chapter).sum();
    let here = weights.get(chapter).copied().unwrap_or(0) as f64 * p.at;
    ((before as f64 + here) / total as f64 * 100.0).clamp(0.0, 100.0)
}

/// How far through a PDF a place is, 0 to 100.
pub fn pdf_percent(pages: i64, p: &PdfPlace) -> f64 {
    if pages <= 0 {
        return 0.0;
    }
    (((p.page - 1) as f64 + p.at) / pages as f64 * 100.0).clamp(0.0, 100.0)
}
