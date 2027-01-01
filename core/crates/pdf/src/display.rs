//! Android's PdfRenderer draws form widgets but skips comments. Place the
//! comments' normal appearances on a disposable copy of one page. No part
//! of the display copy goes through the save or signing path.

use crate::{Pdf, PdfError};
use pdfcraft_cos::{Dict, Document, ObjRef, Object, SaveOptions, Stream};
use std::fmt::Write;

impl Pdf {
    /// One marked page for Android, or none to use the normal page.
    pub fn annotated_page(&self, page: u32) -> Result<Option<Vec<u8>>, PdfError> {
        self.page(page)?;
        let index = page as usize;
        if !self.marked_pages.contains(&index) {
            return Ok(None);
        }
        let copy =
            pdfcraft_organize::extract_pages(&self.cos, &[index]).map_err(|e| PdfError::Engine(e.to_string()))?;
        let mut copy = pdfcraft_annot::with_missing_appearances(&copy).unwrap_or(copy);
        if !draw_comments(&mut copy)? {
            return Ok(None);
        }
        pdfcraft_forms::clear_password_values(&mut copy)?;
        let opts = SaveOptions { drop_unlinked: true, ..SaveOptions::default() };
        pdfcraft_cos::write_full(&copy, &opts).map(Some).map_err(|e| PdfError::Engine(e.to_string()))
    }
}

/// Keep the content and its graphics state separate from the appearances.
/// The page's original resources, rotation and interactive widgets stay.
fn draw_comments(doc: &mut Document) -> Result<bool, PdfError> {
    let page = pdfcraft_model::page_at(doc, 0).ok_or_else(|| PdfError::Engine("no display page".into()))?;
    let Some(entries) = page.dict.get(b"Annots").map(|o| doc.resolve(o)) else { return Ok(false) };
    let Some(list) = entries.as_array() else { return Ok(false) };
    let dictionary = |o: &Object| doc.resolve(o).as_dict().cloned();
    let mut resources = page.dict.get(b"Resources").and_then(dictionary).unwrap_or_default();
    let mut forms = resources.get(b"XObject").and_then(dictionary).unwrap_or_default();
    let mut keep = Vec::new();
    let mut ops = String::new();
    let mut number = 0usize;
    for entry in list {
        let Some((form, [sx, sy, dx, dy])) = appearance(doc, entry) else {
            keep.push(entry.clone());
            continue;
        };
        let name = loop {
            number += 1;
            let name = format!("HearthMark{number}");
            if !forms.contains(name.as_bytes()) {
                break name;
            }
        };
        let _ = writeln!(ops, "q {sx} 0 0 {sy} {dx} {dy} cm /{name} Do Q");
        forms.set(name.into_bytes(), Object::Ref(form));
    }
    if ops.is_empty() {
        return Ok(false);
    }
    resources.set(b"XObject".to_vec(), Object::Dict(forms));
    let stream = |doc: &mut Document, data| Object::Ref(doc.add(Object::Stream(Stream::from_raw(Dict::new(), data))));
    let mut contents = vec![stream(doc, b"q\n".to_vec())];
    if let Some(old) = page.dict.get(b"Contents") {
        match doc.resolve(old).as_array() {
            Some(parts) => contents.extend(parts.iter().cloned()),
            None => contents.push(old.clone()),
        }
    }
    contents.push(stream(doc, format!("\nQ\n{ops}").into_bytes()));
    doc.update_dict(page.obj, |d| {
        d.set(b"Resources".to_vec(), Object::Dict(resources));
        d.set(b"Contents".to_vec(), Object::Array(contents));
    })?;
    pdfcraft_annot::set_annots(doc, page.obj, keep)?;
    Ok(true)
}

/// ISO 32000-2 §12.5.5. Fit the form's transformed bounding box to the
/// annotation rectangle. PdfRenderer applies the page's own rotation.
fn appearance(doc: &Document, entry: &Object) -> Option<(ObjRef, [f64; 4])> {
    let object = doc.resolve(entry);
    let d = object.as_dict()?;
    let subtype = std::str::from_utf8(d.name(b"Subtype")?).ok()?;
    let flags = d.get(b"F").and_then(|o| doc.resolve(o).as_int()).unwrap_or_default();
    // Hidden and NoView are never drawn. Leave replies, optional layers
    // and placements needing NoRotate handling to the platform.
    if !pdfcraft_annot::is_comment_subtype(subtype)
        || flags & (2 | 16 | 32) != 0
        || d.contains(b"IRT")
        || d.contains(b"OC")
    {
        return None;
    }
    let ap = doc.resolve(d.get(b"AP")?);
    let normal = ap.as_dict()?.get(b"N")?;
    let form = match &*doc.resolve(normal) {
        Object::Stream(_) => normal.as_ref()?,
        Object::Dict(states) => states.reference(d.name(b"AS")?)?,
        _ => return None,
    };
    let stream = doc.get(form);
    let Object::Stream(s) = &*stream else { return None };
    let [x0, y0, x1, y1] = numbers(doc, d.get(b"Rect")?)?;
    let [l, b, r, t] = numbers(doc, s.dict.get(b"BBox")?)?;
    let [a, u, c, v, tx, ty] = match s.dict.get(b"Matrix") {
        Some(matrix) => numbers(doc, matrix)?,
        None => [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
    };
    let fit = |p: f64, q: f64, offset: f64, start: f64, end: f64| {
        let min = (p * l).min(p * r) + (q * b).min(q * t) + offset;
        let extent = (p * (r - l)).abs() + (q * (t - b)).abs();
        let scale = (end - start).abs() / extent;
        let shift = start.min(end) - min * scale;
        (scale.is_finite() && scale > 0.0 && shift.is_finite()).then_some((scale, shift))
    };
    let (sx, dx) = fit(a, c, tx, x0, x1)?;
    let (sy, dy) = fit(u, v, ty, y0, y1)?;
    Some((form, [sx, sy, dx, dy]))
}

fn numbers<const N: usize>(doc: &Document, object: &Object) -> Option<[f64; N]> {
    let value = doc.resolve(object);
    let entries = value.as_array()?;
    if entries.len() != N {
        return None;
    }
    let mut values = [0.0; N];
    for (slot, entry) in values.iter_mut().zip(entries) {
        *slot = doc.resolve(entry).as_f64().filter(|n| n.is_finite())?;
    }
    Some(values)
}
