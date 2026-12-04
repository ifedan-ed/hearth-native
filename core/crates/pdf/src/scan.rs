//! A scan's pages as one PDF, for both apps (the scan's arrange grid
//! hands the pages as JPEG pictures, already turned and cropped). Each
//! picture is carried as it is (DCTDecode), one page per picture, the
//! page's shape the picture's at A4's width, so nothing is compressed
//! again and the file stays as small as the pictures. Written directly:
//! a document of pictures needs none of the engine's object layer, and
//! this way the PDF is the same bytes on every device.

use crate::PdfError;

/// The width of a page in points (A4's); the height follows the picture.
const PAGE_WIDTH: f64 = 595.0;

/// One PDF of `pages` (JPEG bytes), a page each, in order.
pub fn scan_pdf(pages: &[Vec<u8>]) -> Result<Vec<u8>, PdfError> {
    if pages.is_empty() {
        return Err(PdfError::Invalid("a scan needs a page".into()));
    }
    let sizes = pages
        .iter()
        .enumerate()
        .map(|(i, p)| jpeg_size(p).ok_or_else(|| PdfError::Invalid(format!("page {} is not a JPEG picture", i + 1))))
        .collect::<Result<Vec<_>, _>>()?;
    let mut out: Vec<u8> = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets: Vec<usize> = Vec::new();
    let mut object = |out: &mut Vec<u8>, n: usize, body: &[u8]| {
        offsets.push(out.len());
        out.extend_from_slice(format!("{n} 0 obj\n").as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    };
    // Objects: 1 the catalog, 2 the page tree, then per page: the page,
    // its drawing, its picture.
    let page_id = |i: usize| 3 + i * 3;
    let kids: Vec<String> = (0..pages.len()).map(|i| format!("{} 0 R", page_id(i))).collect();
    object(&mut out, 1, b"<< /Type /Catalog /Pages 2 0 R >>");
    object(&mut out, 2, format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), pages.len()).as_bytes());
    for (i, (data, &(w, h, comps))) in pages.iter().zip(&sizes).enumerate() {
        let (pw, ph) = (PAGE_WIDTH.round() as i64, (PAGE_WIDTH * h as f64 / w as f64).round().max(1.0) as i64);
        let (page, content, image) = (page_id(i), page_id(i) + 1, page_id(i) + 2);
        object(
            &mut out,
            page,
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {pw} {ph}] /Resources << /XObject << /Im0 {image} 0 R >> >> /Contents {content} 0 R >>"
            )
            .as_bytes(),
        );
        let draw = format!("q {pw} 0 0 {ph} 0 0 cm /Im0 Do Q");
        object(
            &mut out,
            content,
            format!("<< /Length {} >>\nstream\n{draw}\nendstream", draw.len()).as_bytes(),
        );
        let space = if comps == 1 { "/DeviceGray" } else { "/DeviceRGB" };
        let mut img = format!(
            "<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace {space} /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n",
            data.len()
        )
        .into_bytes();
        img.extend_from_slice(data);
        img.extend_from_slice(b"\nendstream");
        object(&mut out, image, &img);
    }
    let xref = out.len();
    let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1);
    for o in &offsets {
        table.push_str(&format!("{o:010} 00000 n \n"));
    }
    table.push_str(&format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", offsets.len() + 1));
    out.extend_from_slice(table.as_bytes());
    Ok(out)
}

/// A JPEG's width, height and number of colour components, from its
/// start-of-frame marker.
fn jpeg_size(b: &[u8]) -> Option<(u32, u32, u8)> {
    if b.len() < 4 || b[0] != 0xFF || b[1] != 0xD8 {
        return None;
    }
    let mut i = 2;
    while i + 9 < b.len() {
        if b[i] != 0xFF {
            return None;
        }
        let marker = b[i + 1];
        // Fill bytes before a marker.
        if marker == 0xFF {
            i += 1;
            continue;
        }
        let length = usize::from(b[i + 2]) << 8 | usize::from(b[i + 3]);
        // SOF0 to SOF15, not DHT (C4), JPG (C8) or DAC (CC).
        if (0xC0..=0xCF).contains(&marker) && ![0xC4, 0xC8, 0xCC].contains(&marker) {
            let h = u32::from(b[i + 5]) << 8 | u32::from(b[i + 6]);
            let w = u32::from(b[i + 7]) << 8 | u32::from(b[i + 8]);
            let comps = b[i + 9];
            return (w > 0 && h > 0).then_some((w, h, comps));
        }
        i += 2 + length;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A JPEG's head with a start-of-frame of `w` by `h` (the PDF needs
    /// only the size; the picture's bytes are carried as they are).
    fn jpeg(w: u32, h: u32) -> Vec<u8> {
        let mut b = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10];
        b.extend([0u8; 14]);
        b.extend([0xFF, 0xC0, 0x00, 0x11, 0x08, (h >> 8) as u8, h as u8, (w >> 8) as u8, w as u8, 0x03]);
        b.extend([0u8; 9]);
        b.extend([0xFF, 0xD9]);
        b
    }

    #[test]
    fn pages_become_one_pdf_a_page_each() {
        let pdf = scan_pdf(&[jpeg(1240, 1754), jpeg(1754, 1240)]).unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.starts_with("%PDF-1.4"));
        assert!(text.contains("/Count 2"));
        assert_eq!(text.matches("/Subtype /Image").count(), 2);
        // A4 wide; the height follows each picture.
        assert!(text.contains("/MediaBox [0 0 595 842]"));
        assert!(text.contains("/MediaBox [0 0 595 421]"));
        assert!(text.ends_with("%%EOF\n"));
        // The cross-reference table is where startxref says, and each of
        // its entries points at its object.
        let at: usize = text.rsplit("startxref\n").next().unwrap().lines().next().unwrap().parse().unwrap();
        assert_eq!(&pdf[at..at + 4], b"xref");
        // Read from the bytes: the lossy text's offsets differ past the
        // pictures.
        let table = std::str::from_utf8(&pdf[at..]).unwrap();
        for (n, line) in table.lines().skip(3).take(8).enumerate() {
            let off: usize = line[..10].parse().unwrap();
            assert!(pdf[off..].starts_with(format!("{} 0 obj", n + 1).as_bytes()), "object {}", n + 1);
        }
    }

    #[test]
    fn the_engine_reads_it() {
        let pdf = scan_pdf(&[jpeg(1000, 2000), jpeg(2000, 1000), jpeg(800, 800)]).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scan.pdf");
        std::fs::write(&path, &pdf).unwrap();
        let doc = crate::Pdf::open(&path, None).unwrap();
        assert_eq!(doc.page_count(), 3);
        let sizes = doc.page_sizes();
        assert_eq!((sizes[0].width.round(), sizes[0].height.round()), (595.0, 1190.0));
        assert_eq!((sizes[2].width.round(), sizes[2].height.round()), (595.0, 595.0));
    }

    #[test]
    fn not_a_picture_is_refused() {
        assert!(matches!(scan_pdf(&[]), Err(PdfError::Invalid(_))));
        let e = scan_pdf(&[jpeg(10, 10), b"x".to_vec()]).unwrap_err();
        assert_eq!(e, PdfError::Invalid("page 2 is not a JPEG picture".into()));
    }
}
