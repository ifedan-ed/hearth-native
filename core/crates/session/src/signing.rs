//! Signing a PDF oneself, as the web's "Sign a PDF" (SignYourself) does:
//! the person's saved signatures (drawn, typed or a picture, kept on
//! Hearth so the web and every device offer the same ones), adding one,
//! the certificates they can sign with, and the signing itself.
//!
//! The signing is Hearth's (`signing-sign`): with a certificate it is a
//! PAdES signature made with keys only Hearth holds, timestamped, with
//! the record docs/signing-legal.md describes; without one ("picture
//! only") it is the signature's picture stamped on the page, as Fill &
//! Sign does. Either way Hearth writes the file only if it is still the
//! version it read, so it never overwrites another change.
//!
//! A signature's picture put into one of the form's own signature fields
//! is the PDF editor's change instead (`pdf-edit`'s `sign_field`, as the
//! web's Fill & Sign makes it): the picture becomes the field's
//! appearance, which is filling the field, so a form locked against
//! changes but open to filling and signing takes it.

use super::Session;
use base64::Engine as _;
use hearth_core_api::{Error, types};
use std::path::Path;

/// What a saved signature is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkRole {
    /// A full signature.
    Signature,
    /// Initials.
    Initials,
}

impl MarkRole {
    fn api(self) -> &'static str {
        match self {
            MarkRole::Signature => "signature",
            MarkRole::Initials => "initials",
        }
    }
}

/// How a saved signature was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkSource {
    /// Drawn with a finger, pen or pointer.
    Drawn,
    /// Typed and set in a handwriting face.
    Typed,
    /// A picture.
    Image,
}

impl MarkSource {
    fn api(self) -> &'static str {
        match self {
            MarkSource::Drawn => "drawn",
            MarkSource::Typed => "typed",
            MarkSource::Image => "image",
        }
    }
}

/// A saved signature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignatureMark {
    /// Its id on Hearth.
    pub id: i64,
    /// Signature or initials.
    pub role: MarkRole,
    /// It is the one used when none is chosen.
    pub default: bool,
}

/// Which certificate signs: none (the picture alone), the one Hearth
/// issued the person, or their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignWith {
    /// The picture alone (no certificate).
    Picture,
    /// Hearth's certificate for the person.
    Hearth,
    /// The person's own certificate (kept with their Office settings).
    Own,
}

/// The certificates the person can sign with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SigningCertificates {
    /// Hearth has issued them one.
    pub hearth: bool,
    /// They keep their own.
    pub own: bool,
}

impl SigningCertificates {
    /// The web's choice when the person makes none: their own, else
    /// Hearth's, else the picture alone.
    pub fn preferred(self) -> SignWith {
        if self.own {
            SignWith::Own
        } else if self.hearth {
            SignWith::Hearth
        } else {
            SignWith::Picture
        }
    }
}

/// Where the signature goes: page from 1 and a box in view-space points
/// (top-left origin, y down), as Hearth's `PageBox`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SignBox {
    /// The page, from 1.
    pub page: i64,
    /// Left.
    pub x: f64,
    /// Top.
    pub y: f64,
    /// Width (8 to 2000 points).
    pub w: f64,
    /// Height (8 to 2000 points).
    pub h: f64,
}

/// What Hearth made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signed {
    /// The signed file's id.
    pub file_id: i64,
    /// Its path (the same file, or a copy beside it).
    pub path: String,
    /// The PAdES level reached (B-B, B-T, B-LT), or `picture`.
    pub level: String,
}

impl Session {
    /// The person's saved signatures and initials.
    pub async fn signing_marks(&self) -> Result<Vec<SignatureMark>, Error> {
        let r = self.api().signing_marks().await;
        let out = self.guard(r)?;
        Ok(out
            .marks
            .into_iter()
            .map(|m| SignatureMark {
                id: m.id,
                role: if m.role == "initials" { MarkRole::Initials } else { MarkRole::Signature },
                default: m.default,
            })
            .collect())
    }

    /// Saves a signature made on the device (its PNG): Hearth keeps it
    /// with the person's others, the first of a kind becoming the default.
    /// Answers its id.
    pub async fn add_signing_mark(&self, role: MarkRole, source: MarkSource, png: &[u8]) -> Result<i64, Error> {
        let body = types::NewSignatureMark {
            role: role.api().into(),
            source: source.api().into(),
            png: base64::engine::general_purpose::STANDARD.encode(png),
        };
        let r = self.api().signing_mark_add(&body).await;
        Ok(self.guard(r)?.id)
    }

    /// Fetches a saved signature's picture into `dest`.
    pub async fn signing_mark_png(&self, id: i64, dest: &Path) -> Result<(), Error> {
        let req = self.api().signing_mark_png_request(id);
        let r = self.api().fetch_to(&req, dest).await;
        let answer = self.guard(r)?;
        match answer.refusal() {
            Some(e) => self.guard(Err(e)),
            None => Ok(()),
        }
    }

    /// The certificates the person can sign with.
    pub async fn signing_certificates(&self) -> Result<SigningCertificates, Error> {
        let r = self.api().signing_certificates().await;
        let out = self.guard(r)?;
        Ok(SigningCertificates { hearth: out.hearth.is_some(), own: out.own.is_some() })
    }

    /// Puts the signature picture `png` into the signature field `field`
    /// of the PDF `file_id` (Hearth's `sign_field`), as one new version
    /// of the file, only over the version `etag` (another change made
    /// meanwhile is refused, never overwritten).
    pub async fn sign_field(&self, file_id: i64, etag: &str, field: &str, png: &[u8]) -> Result<(), Error> {
        let body = types::PdfEditInputBody {
            etag: etag.to_owned(),
            ops: vec![types::PDFOp {
                op: "sign_field".into(),
                field: Some(field.to_owned()),
                png: Some(base64::engine::general_purpose::STANDARD.encode(png)),
                ..Default::default()
            }],
            break_signatures: None,
        };
        let r = self.api().pdf_edit(file_id, &body).await;
        self.guard(r).map(|_| ())
    }

    /// Signs the file `file_id` in `place` with the saved signature `mark`
    /// (none: the default one) and `with`'s certificate, replacing the file
    /// (it stays as a version on Hearth).
    ///
    /// `name_date` is the web's "Show name and date on the signature": off,
    /// a certificate signature's box shows the picture alone, with no
    /// "Digitally signed by" and date beside it; the certificate and the
    /// signing time stay in the signature, where a reader's signature panel
    /// shows them. It does nothing for a picture alone (no words drawn).
    pub async fn sign_pdf(
        &self,
        file_id: i64,
        place: SignBox,
        mark: Option<i64>,
        with: SignWith,
        reason: &str,
        name_date: bool,
    ) -> Result<Signed, Error> {
        let certificate = match with {
            SignWith::Picture => "none",
            SignWith::Hearth => "hearth",
            SignWith::Own => "own",
        };
        let reason = reason.trim();
        let body = types::SelfSign {
            file_id,
            r#box: types::PageBox { page: place.page, x: place.x, y: place.y, w: place.w, h: place.h },
            mark_id: mark,
            certificate: certificate.into(),
            reason: (!reason.is_empty()).then(|| reason.to_owned()),
            // Sent only when off, so the request reads as before otherwise.
            hide_details: (!name_date && with != SignWith::Picture).then_some(true),
            copy: None,
            // A form's own signature field: the apps place the signature
            // by its box.
            field: None,
        };
        let r = self.api().signing_sign(&body).await;
        let out = self.guard(r)?;
        Ok(Signed { file_id: out.file_id, path: out.path, level: out.level })
    }
}
