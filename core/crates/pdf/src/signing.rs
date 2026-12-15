//! What a PDF's own security settings allow, and where a signature put on
//! a page goes: the apps' half of Hearth's rule that a PDF's settings are
//! kept to per kind of change (Hearth's internal/pdfops permissions.go;
//! its decisions.md, 2026-12-09).
//!
//! A PDF encrypted with a permissions password carries flags saying what
//! someone who opened it without that password may do (ISO 32000-2 Table
//! 22). Each flag is its own permission: a form locked against changes
//! very often still allows filling its fields and signing them (bit 9),
//! and comments (bit 6), while changing its content (bit 4) is refused.
//!
//! Signing follows from that, as on the web:
//!   - a signature at one of the form's own signature fields goes INTO
//!     the field (Hearth's `sign_field`: the picture becomes the field's
//!     appearance), which is filling it, allowed wherever filling is, on
//!     every form;
//!   - a signature anywhere else is drawn onto the page (Hearth's
//!     signing), a change of content, refused where content changes are.
//!
//! The apps ask here BEFORE any work ([`Pdf::sign_refusal`]): a refusal
//! is said when the person taps, never after the edits were sent and
//! Hearth said no.

use crate::Pdf;
use crate::forms::holds_signature;

/// How far from a signature field a tap still means that field, in
/// points: about a fingertip's width at a phone's usual page scale.
pub const FIELD_REACH: f64 = 24.0;

/// What a PDF's security settings allow the person who opened it. A PDF
/// with no security, or one opened with its permissions password, allows
/// everything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Allows {
    /// Filling the form's fields and signing its signature fields (bit 9,
    /// or bit 6).
    pub fill: bool,
    /// Comments, highlights, drawings and stamps (bit 6).
    pub annotate: bool,
    /// Changing the content: what is drawn on a page, text, pictures,
    /// fields made or changed (bit 4).
    pub modify: bool,
}

impl Allows {
    /// Nothing restricted.
    pub const ALL: Allows = Allows { fill: true, annotate: true, modify: true };
}

/// One of the form's signature fields, as a tap finds it.
#[derive(Debug, Clone, PartialEq)]
pub struct SignatureField {
    /// The field's full name, what Hearth's `sign_field` names.
    pub name: String,
    /// The page it is on, 0-based.
    pub page: u32,
    /// Its box in view space (points, top-left origin, y down).
    pub rect: [f64; 4],
}

/// How a signature is to be made: the picture alone (no certificate, the
/// "Picture only" choice), or with a certificate (Hearth's PAdES).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignKind {
    /// The signature's picture alone.
    Picture,
    /// A certificate signature with the picture.
    Certificate,
}

impl Pdf {
    /// What this PDF's security settings allow.
    pub fn allows(&self) -> Allows {
        match self.cos.permissions() {
            Some(p) => Allows { fill: p.fill_forms(), annotate: p.annotate(), modify: p.modify() },
            None => Allows::ALL,
        }
    }

    /// The signature fields a person can sign: on a page, not read only,
    /// holding no signature yet.
    pub fn signature_fields(&self) -> Vec<SignatureField> {
        pdfcraft_forms::fields(&self.cos)
            .iter()
            .filter(|f| f.kind == pdfcraft_forms::FieldKind::Signature && !f.read_only())
            .filter(|f| !holds_signature(&self.cos, f))
            .flat_map(|f| {
                let field = self.public_field(f);
                let name = field.name;
                field.widgets.into_iter().map(move |w| SignatureField {
                    name: name.clone(),
                    page: w.page,
                    rect: w.rect,
                })
            })
            .collect()
    }

    /// The signature field a tap at `at` on `page` means: the one under
    /// it, else the nearest within [`FIELD_REACH`]; none when the tap is
    /// away from every signature field.
    pub fn signature_field_near(&self, page: u32, at: [f64; 2]) -> Option<SignatureField> {
        self.signature_fields()
            .into_iter()
            .filter(|f| f.page == page)
            .map(|f| (distance(f.rect, at), f))
            .filter(|(d, _)| *d <= FIELD_REACH)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, f)| f)
    }

    /// Why signing as `kind` at a signature field (`in_field`) or anywhere
    /// else on a page is refused by this PDF's settings, in the words the
    /// apps show; none when it is allowed.
    ///
    /// - In a field with the picture alone: Hearth's `sign_field`, filling
    ///   the field (needs [`Allows::fill`]).
    /// - In a field with a certificate: Hearth's signing makes a signature
    ///   field of its own there, a change of content (needs
    ///   [`Allows::modify`]); Hearth has no certificate signing of a
    ///   field the form already has.
    /// - Anywhere else: drawn onto the page (needs [`Allows::modify`]).
    pub fn sign_refusal(&self, in_field: bool, kind: SignKind) -> Option<&'static str> {
        let a = self.allows();
        let fields = !self.signature_fields().is_empty();
        match (in_field, kind) {
            (true, SignKind::Picture) if !a.fill => Some("This PDF doesn't allow signing its signature field"),
            (true, SignKind::Certificate) if !a.modify && a.fill => {
                Some("This form's signature boxes take Picture only")
            }
            (true, SignKind::Certificate) if !a.modify => Some("This PDF doesn't allow signing"),
            (false, _) if !a.modify && a.fill && fields => Some("This form only allows signing in its signature boxes"),
            (false, _) if !a.modify && a.fill => {
                Some("This PDF allows filling its form but not adding marks, text or pictures")
            }
            (false, _) if !a.modify => Some("This PDF doesn't allow adding marks, text or pictures"),
            _ => None,
        }
    }
}

/// How far `at` is from the box `r` (0 inside it).
fn distance(r: [f64; 4], at: [f64; 2]) -> f64 {
    let (x0, x1) = (r[0].min(r[2]), r[0].max(r[2]));
    let (y0, y1) = (r[1].min(r[3]), r[1].max(r[3]));
    let dx = (x0 - at[0]).max(0.0).max(at[0] - x1);
    let dy = (y0 - at[1]).max(0.0).max(at[1] - y1);
    dx.hypot(dy)
}
