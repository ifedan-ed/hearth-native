//! Page geometry: the size each page is shown at, and the conversions
//! between a page's view space (what the apps and the text layer use:
//! points, top-left origin, y down, after `/Rotate`) and the PDF's user
//! space (what is written into the file).
//!
//! The conversions are the engine's own (`PageInfo::view_to_user`, in
//! `f32` as the server's tools call it), so a point given here lands
//! where the same point given to the server would.

use crate::{Pdf, PdfError};

/// A page as shown: its size in points after `/UserUnit` and `/Rotate`,
/// and the rotation (0, 90, 180 or 270, clockwise).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageSize {
    /// Width in points, as shown.
    pub width: f64,
    /// Height in points, as shown.
    pub height: f64,
    /// Clockwise rotation in degrees.
    pub rotation: u16,
}

impl Pdf {
    /// Every page's size as shown, for laying the pages out before any
    /// is drawn.
    pub fn page_sizes(&self) -> Vec<PageSize> {
        self.pages
            .iter()
            .map(|p| PageSize { width: f64::from(p.width), height: f64::from(p.height), rotation: p.rotation })
            .collect()
    }

    /// A point in the PDF's user space (what PDFKit's page coordinates
    /// are) as `page`'s view space, for the apps to place what the core
    /// gives and takes on the page their renderer drew.
    pub fn view_point(&self, page: u32, [x, y]: [f64; 2]) -> Result<[f64; 2], PdfError> {
        check_finite(&[x, y])?;
        let [vx, vy] = self.page(page)?.user_to_view(x as f32, y as f32);
        Ok([f64::from(vx), f64::from(vy)])
    }

    /// [`Pdf::view_point`]'s inverse: a view-space point in user space.
    pub fn user_point(&self, page: u32, at: [f64; 2]) -> Result<[f64; 2], PdfError> {
        self.to_user(page, at)
    }

    /// A point in `page`'s view space as the PDF's user space, exactly
    /// as the server's tools convert it (through `f32`).
    pub(crate) fn to_user(&self, page: u32, [x, y]: [f64; 2]) -> Result<[f64; 2], PdfError> {
        check_finite(&[x, y])?;
        let [ux, uy] = self.page(page)?.view_to_user(x as f32, y as f32);
        Ok([f64::from(ux), f64::from(uy)])
    }

    /// A view-space rectangle as user space, as the server's tools convert
    /// it (both corners through [`Pdf::to_user`], then normalised).
    pub(crate) fn rect_to_user(&self, page: u32, r: [f64; 4]) -> Result<[f64; 4], PdfError> {
        let (a, b) = (self.to_user(page, [r[0], r[1]])?, self.to_user(page, [r[2], r[3]])?);
        Ok([a[0].min(b[0]), a[1].min(b[1]), a[0].max(b[0]), a[1].max(b[1])])
    }

    /// A user-space rectangle as `page`'s view-space one (normalised).
    pub(crate) fn rect_to_view(&self, page: u32, r: [f32; 4]) -> Result<[f64; 4], PdfError> {
        let info = self.page(page)?;
        let (a, b) = (info.user_to_view(r[0], r[1]), info.user_to_view(r[2], r[3]));
        Ok([a[0].min(b[0]), a[1].min(b[1]), a[0].max(b[0]), a[1].max(b[1])].map(f64::from))
    }
}

/// Refuses a coordinate that is not a finite number (the engine would
/// write it into the file).
pub(crate) fn check_finite(values: &[f64]) -> Result<(), PdfError> {
    if values.iter().all(|v| v.is_finite()) {
        Ok(())
    } else {
        Err(PdfError::Invalid("a position is not a number".into()))
    }
}
