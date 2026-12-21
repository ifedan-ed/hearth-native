//! Generated test PDFs (the `corpus` feature, for this crate's tests,
//! the parity tests and the budgets; never in the apps): plain pages of
//! text, a turned page, a form made by the engine's own field tool, a
//! signed-looking file, a form with a script, and a form locked against
//! changes that may still be filled and signed. Every word is made up
//! here; no real person's document is used.

use pdfcraft_testkit::Pdf as Builder;

/// The line every page carries (with the page's number), the words the
/// searches look for.
pub const LINE: &str = "The harbour office lists wind, tide and visibility for the morning boats";

/// A word on every seventh page only (pages 0, 7, 14, ...), for searches
/// with hits far apart.
pub const RARE: &str = "lighthouse";

/// A PDF of `pages` US Letter pages, each with 40 lines of Helvetica
/// text: "Page N, line M." and [`LINE`], [`RARE`] on every seventh page.
pub fn text(pages: usize) -> Vec<u8> {
    text_with(pages, 0)
}

/// [`text`] with every page turned by `rotate` degrees (`/Rotate`).
pub fn text_with(pages: usize, rotate: u16) -> Vec<u8> {
    // 1 catalog, 2 page tree, 3 font, then a page and its content per page.
    let kids: Vec<String> = (0..pages).map(|i| format!("{} 0 R", 4 + 2 * i)).collect();
    let mut pdf = Builder::new()
        .obj("<< /Type /Catalog /Pages 2 0 R >>")
        .obj(format!("<< /Type /Pages /Kids [{}] /Count {pages} >>", kids.join(" ")))
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>");
    for i in 0..pages {
        let page = 4 + 2 * i;
        pdf = pdf
            .obj(format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Rotate {rotate} /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",
                page + 1
            ))
            .stream("", page_content(i));
    }
    pdf.build()
}

/// One page's content: 40 lines from the top, 16 points apart.
fn page_content(page: usize) -> Vec<u8> {
    let mut s = String::from("BT /F1 11 Tf 16 TL 72 740 Td\n");
    for line in 0..40 {
        let words = match line {
            0 => format!("Page {}, line 1.", page + 1),
            5 => LINE.to_owned(),
            9 if page.is_multiple_of(7) => format!("A {RARE} stands at the end of the pier."),
            n => format!("Page {}, line {}. Notes on rope, sails and buoys.", page + 1, n + 1),
        };
        s.push_str(&format!("({words}) Tj T*\n"));
    }
    s.push_str("ET\n");
    s.into_bytes()
}

/// A one-page form (the fields right of the text) made with the engine's own field tool, as Hearth's
/// Prepare form makes fields: a text field `name`, a check box `agree`,
/// a radio group `size` (`small`, `large`) and a combo box `colour`
/// (Red, Green, Blue).
pub fn form() -> Vec<u8> {
    with_form(text(1))
}

/// [`outlined`] with [`form`]'s fields on its first page: the stand-in's
/// PDF for the apps' reader, annotate, forms and sign tests.
pub fn sample() -> Vec<u8> {
    with_form(outlined())
}

/// A text draft on this form needs consent before it can be written.
/// The signature is a placeholder dictionary, as in [`signed`].
pub fn signed_form() -> Vec<u8> {
    with_form(signed())
}

/// `base` with [`form`]'s four fields added to its first page.
fn with_form(base: Vec<u8>) -> Vec<u8> {
    use pdfcraft_forms::{NewField, add_field};
    let mut doc = pdfcraft_cos::Document::open(std::sync::Arc::new(base)).expect("the generated page opens");
    let fields: [(NewField, [f64; 4], &str); 5] = [
        (NewField::Text { multiline: false }, [400.0, 600.0, 560.0, 624.0], "name"),
        (NewField::CheckBox, [400.0, 560.0, 418.0, 578.0], "agree"),
        (NewField::Radio { group: Some("size".into()), export: "small".into() }, [400.0, 520.0, 418.0, 538.0], "size"),
        (NewField::Radio { group: Some("size".into()), export: "large".into() }, [430.0, 520.0, 448.0, 538.0], "size"),
        (
            NewField::Combo { options: vec!["Red".into(), "Green".into(), "Blue".into()], editable: false },
            [400.0, 480.0, 540.0, 500.0],
            "colour",
        ),
    ];
    for (kind, rect, name) in &fields {
        add_field(&mut doc, 0, *rect, kind, Some(name)).expect("the engine adds the field");
    }
    pdfcraft_cos::write_full(&doc, &pdfcraft_cos::SaveOptions::default()).expect("the form is written")
}

/// The security flags of [`locked_form`]: `/P` -1052, the flags of a
/// form its author locked against changes but left open to filling,
/// signing and comments, as many application forms are: printing (bits 3
/// and 12), comments (6), filling in fields and signing (9) and reading
/// for accessibility (10) allowed; changing the content (4), copying (5)
/// and assembling pages (11) refused.
pub const LOCKED_FLAGS: i32 = -1052;

/// The permissions password of [`locked_form`] (made up here).
pub const LOCKED_OWNER: &str = "form-owner";

/// A one-page form locked against changes: a text field `name` and an
/// empty signature field `signature` (at 72 to 272 by 40 to 96 points up
/// the page), encrypted with AES-256 (revision 6) with no password to
/// open it, a permissions password ([`LOCKED_OWNER`]) and
/// [`LOCKED_FLAGS`]. Made here from nothing: the shape of a real locked
/// application form, none of its content.
pub fn locked_form() -> Vec<u8> {
    use pdfcraft_cos::{Algorithm, NewEncryption};
    use pdfcraft_forms::{NewField, add_field};
    let mut doc = pdfcraft_cos::Document::open(std::sync::Arc::new(text(1))).expect("the generated page opens");
    add_field(&mut doc, 0, [400.0, 600.0, 560.0, 624.0], &NewField::Text { multiline: false }, Some("name"))
        .expect("the engine adds the text field");
    add_field(&mut doc, 0, [72.0, 40.0, 272.0, 96.0], &NewField::Signature, Some("signature"))
        .expect("the engine adds the signature field");
    doc.set_encryption_legacy(&NewEncryption {
        algorithm: Algorithm::Aes256,
        user_password: "",
        owner_password: LOCKED_OWNER,
        permissions: LOCKED_FLAGS,
        encrypt_metadata: true,
        seed: [7; 32],
    })
    .expect("the form is encrypted");
    pdfcraft_cos::write_full(&doc, &pdfcraft_cos::SaveOptions::default()).expect("the locked form is written")
}

/// A one-page PDF with a signature field that holds a signature
/// dictionary (no real signature: enough for the file to count as signed).
pub fn signed() -> Vec<u8> {
    Builder::new()
        .obj("<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] /SigFlags 3 >> >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 >>")
        .obj("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Annots [4 0 R] >>")
        .obj("<< /FT /Sig /T (Signature1) /Type /Annot /Subtype /Widget /Rect [72 72 272 122] /P 3 0 R /V 5 0 R >>")
        .obj("<< /Type /Sig /Filter /Adobe.PPKLite /SubFilter /adbe.pkcs7.detached /ByteRange [0 0 0 0] /Contents <00> >>")
        .build()
}

/// A one-page form whose text field `total` has a keystroke script (not
/// one of Acrobat's AF functions), which needs JavaScript.
pub fn scripted_form() -> Vec<u8> {
    Builder::new()
        .obj("<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] /DA (/Helv 10 Tf 0 g) >> >>")
        .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 >>")
        .obj("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Annots [4 0 R] >>")
        .obj(
            "<< /FT /Tx /T (total) /Type /Annot /Subtype /Widget /Rect [72 600 300 624] /P 3 0 R /AA << /K 5 0 R >> >>",
        )
        .obj("<< /S /JavaScript /JS (if (event.change == 'x') event.rc = false;) >>")
        .build()
}

/// Two pages of [`text`] with an outline: "Harbour" (page 1, its top at
/// 700 points up the page), under it "Tides" (page 2, fit width at 400),
/// then "Charts" going to a web address (no page).
pub fn outlined() -> Vec<u8> {
    Builder::new()
        .obj("<< /Type /Catalog /Pages 2 0 R /Outlines 8 0 R >>")
        .obj("<< /Type /Pages /Kids [4 0 R 6 0 R] /Count 2 >>")
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>")
        .obj("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents 5 0 R >>")
        .stream("", page_content(0))
        .obj("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents 7 0 R >>")
        .stream("", page_content(1))
        .obj("<< /Type /Outlines /First 9 0 R /Last 11 0 R /Count 3 >>")
        .obj("<< /Title (Harbour) /Parent 8 0 R /Next 11 0 R /First 10 0 R /Last 10 0 R /Count 1 /Dest [4 0 R /XYZ 0 700 0] >>")
        .obj("<< /Title (Tides) /Parent 9 0 R /Dest [6 0 R /FitH 400] >>")
        .obj("<< /Title (Charts) /Parent 8 0 R /Prev 9 0 R /A << /S /URI /URI (https://charts.example/) >> >>")
        .build()
}

/// Two pages of [`text`]; page 1 links to page 2 (its top at 700 points
/// up), to a named destination (page 2), to the web, and to JavaScript
/// (no link for a tap); page 2 links back by GoTo.
pub fn linked() -> Vec<u8> {
    Builder::new()
        .obj("<< /Type /Catalog /Pages 2 0 R /Names << /Dests 12 0 R >> >>")
        .obj("<< /Type /Pages /Kids [4 0 R 6 0 R] /Count 2 >>")
        .obj("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>")
        .obj("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents 5 0 R /Annots [8 0 R 9 0 R 10 0 R 11 0 R] >>")
        .stream("", page_content(0))
        .obj("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents 7 0 R /Annots [13 0 R] >>")
        .stream("", page_content(1))
        .obj("<< /Type /Annot /Subtype /Link /Rect [72 700 300 714] /Border [0 0 0] /Dest [6 0 R /XYZ 0 700 0] >>")
        .obj("<< /Type /Annot /Subtype /Link /Rect [72 680 300 694] /Border [0 0 0] /Dest (second) >>")
        .obj("<< /Type /Annot /Subtype /Link /Rect [72 660 300 674] /Border [0 0 0] /A << /S /URI /URI (https://example.com/hearth) >> >>")
        .obj("<< /Type /Annot /Subtype /Link /Rect [72 640 300 654] /Border [0 0 0] /A << /S /JavaScript /JS (app.alert(1)) >> >>")
        .obj("<< /Names [(second) [6 0 R /XYZ 0 792 0]] >>")
        .obj("<< /Type /Annot /Subtype /Link /Rect [72 700 300 714] /Border [0 0 0] /A << /S /GoTo /D [4 0 R /XYZ 0 792 0] >> >>")
        .build()
}
