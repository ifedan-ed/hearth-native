//! Signing a PDF oneself from the PDF screen (hearth-core-session's
//! signing): the saved signatures, adding one drawn or typed on the
//! device, their pictures, the certificates, and the signing.
//!
//! The signing is one call for both apps because it is a sequence that
//! must not be got wrong: the screen's unsent edits go up first (the
//! conditional upload `save_edit` queued: Hearth must sign the version the
//! person sees, and a conflict stops here as the person's choice, never an
//! overwrite), then Hearth signs (it writes the file only over the version
//! it read), then the device's copy is fetched again so the screen shows
//! the signed file.

use super::{CoreError, Hearth, TransferState};
use hearth_core_session as session;
use std::path::PathBuf;
use std::time::Duration;

/// What a saved signature is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SignatureRole {
    /// A full signature.
    Signature,
    /// Initials.
    Initials,
}

/// How a signature was made on the device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SignatureSource {
    /// Drawn.
    Drawn,
    /// Typed and set in a handwriting face.
    Typed,
}

/// A saved signature.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SavedSignature {
    /// Its id on Hearth.
    pub id: i64,
    /// Signature or initials.
    pub role: SignatureRole,
    /// The one used when none is chosen.
    pub is_default: bool,
}

/// Which certificate signs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SignWith {
    /// The picture alone.
    Picture,
    /// The certificate Hearth issued the person.
    Hearth,
    /// The person's own certificate.
    Own,
}

/// The certificates the person has, and the web's choice among them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct SignCertificates {
    /// Hearth issued one.
    pub hearth: bool,
    /// They keep their own.
    pub own: bool,
    /// Own, else Hearth's, else the picture alone.
    pub preferred: SignWith,
}

/// Where a signature goes: the page (0-based, as the PDF calls) and its
/// box in view space (points, top-left origin), and the form's own
/// signature field when it goes into one (the box is then the field's).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SignPlace {
    /// The page, 0-based.
    pub page: u32,
    /// Left.
    pub x: f64,
    /// Top.
    pub y: f64,
    /// Width.
    pub width: f64,
    /// Height.
    pub height: f64,
    /// The form's signature field it goes into
    /// (`PdfDocument::signature_field_near`); none: drawn on the page.
    pub field: Option<String>,
}

/// A signed PDF.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PdfSigned {
    /// The PAdES level (B-B, B-T, B-LT), or `picture`.
    pub level: String,
    /// The device's copy of the signed file, to open again.
    pub local: String,
}

/// How long the signing waits for the screen's edits to reach Hearth.
const UPLOAD_WAIT: Duration = Duration::from_secs(120);

#[uniffi::export(async_runtime = "tokio")]
impl Hearth {
    /// The person's saved signatures and initials.
    pub async fn saved_signatures(&self) -> Result<Vec<SavedSignature>, CoreError> {
        let r = self.session.signing_marks().await;
        let marks = self.signed_out_check(r.map_err(CoreError::from))?;
        Ok(marks
            .into_iter()
            .map(|m| SavedSignature {
                id: m.id,
                role: match m.role {
                    session::MarkRole::Signature => SignatureRole::Signature,
                    session::MarkRole::Initials => SignatureRole::Initials,
                },
                is_default: m.default,
            })
            .collect())
    }

    /// Saves a signature made on the device (a PNG with a clear
    /// background) on Hearth, beside the person's others. Answers its id.
    pub async fn add_signature(
        &self,
        role: SignatureRole,
        source: SignatureSource,
        png: Vec<u8>,
    ) -> Result<i64, CoreError> {
        let role = match role {
            SignatureRole::Signature => session::MarkRole::Signature,
            SignatureRole::Initials => session::MarkRole::Initials,
        };
        let source = match source {
            SignatureSource::Drawn => session::MarkSource::Drawn,
            SignatureSource::Typed => session::MarkSource::Typed,
        };
        let r = self.session.add_signing_mark(role, source, &png).await;
        self.signed_out_check(r.map_err(CoreError::from))
    }

    /// A saved signature's picture on the device (fetched once: a saved
    /// signature never changes, a new one gets a new id), in the account's
    /// own folder so it leaves with the account.
    pub async fn signature_picture(&self, id: i64) -> Result<String, CoreError> {
        let dir = self.signatures_dir()?;
        let path = dir.join(format!("{id}.png"));
        if !path.exists() {
            let part = dir.join(format!("{id}.part"));
            let r = self.session.signing_mark_png(id, &part).await;
            self.signed_out_check(r.map_err(CoreError::from))?;
            std::fs::rename(&part, &path).map_err(|e| CoreError::Internal { message: e.to_string() })?;
        }
        Ok(path.display().to_string())
    }

    /// The certificates the person can sign with.
    pub async fn sign_certificates(&self) -> Result<SignCertificates, CoreError> {
        let r = self.session.signing_certificates().await;
        let c = self.signed_out_check(r.map_err(CoreError::from))?;
        let preferred = match c.preferred() {
            session::SignWith::Picture => SignWith::Picture,
            session::SignWith::Hearth => SignWith::Hearth,
            session::SignWith::Own => SignWith::Own,
        };
        Ok(SignCertificates { hearth: c.hearth, own: c.own, preferred })
    }

    /// Signs the PDF at `path`: first sends `upload` (the transfer
    /// `save_edit` queued for the screen's unsent edits, if any) and waits
    /// for it, then Hearth signs with the saved signature `signature`
    /// (none: the default), then the device's copy is fetched again.
    ///
    /// Where and how, as the web's Fill & Sign: with the place's `field`
    /// (one of the form's own signature fields) and the picture alone, the picture goes into that field (Hearth's
    /// `sign_field`: filling it, which a form locked against changes
    /// still allows), over the version the device's copy is of; otherwise
    /// Hearth signs at `place` (the field's box when there is one) with
    /// `with`'s certificate, or draws the picture there. The apps ask
    /// `PdfDocument::sign_refusal` first, so what the PDF's settings
    /// refuse is said before any of this.
    ///
    /// `name_date` off leaves the name and date off a certificate
    /// signature's box, so only the picture shows (`Session::sign_pdf`).
    ///
    /// A conflict on the upload is `Refused` with code `changed` (the
    /// transfer waits for the person's choice in Transfers); offline,
    /// `Offline`.
    // The apps' one call for signing: each argument is a choice on the
    // signing screen, flat as the bindings take them.
    #[allow(clippy::too_many_arguments)]
    pub async fn sign_pdf(
        &self,
        path: String,
        upload: Option<i64>,
        place: SignPlace,
        signature: Option<i64>,
        with: SignWith,
        reason: String,
        name_date: bool,
    ) -> Result<PdfSigned, CoreError> {
        if let Some(id) = upload {
            self.send_transfer_now(id).await?;
        }
        let entry =
            self.file_entry(path.clone())?.ok_or(CoreError::Internal { message: "not on this device".into() })?;
        if entry.id <= 0 {
            return Err(CoreError::Offline);
        }
        let level = match (place.field, with) {
            (Some(field), SignWith::Picture) => {
                let png = self.signature_png(signature).await?;
                let etag = self.copy_etag(&path, &entry.etag)?;
                let r = self.session.sign_field(entry.id, &etag, &field, &png).await;
                self.signed_out_check(r.map_err(CoreError::from))?;
                "picture".to_owned()
            }
            (_, with) => {
                let with = match with {
                    SignWith::Picture => session::SignWith::Picture,
                    SignWith::Hearth => session::SignWith::Hearth,
                    SignWith::Own => session::SignWith::Own,
                };
                let at = session::SignBox {
                    page: i64::from(place.page) + 1,
                    x: place.x,
                    y: place.y,
                    w: place.width,
                    h: place.height,
                };
                let r = self.session.sign_pdf(entry.id, at, signature, with, &reason, name_date).await;
                self.signed_out_check(r.map_err(CoreError::from))?.level
            }
        };
        // The listing learns the new version, then the copy is fetched.
        self.refresh_folder(hearth_core_store::parent_of(&hearth_core_files::normal(&path))).await?;
        let opened = self.open_file(path).await?;
        Ok(PdfSigned { level, local: opened.local })
    }
}

impl Hearth {
    /// The account's folder for saved signatures' pictures.
    fn signatures_dir(&self) -> Result<PathBuf, CoreError> {
        let user = self.files.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|(id, _)| *id);
        let dir = self.account_dir(user.ok_or(CoreError::SignedOut)?).join("signatures");
        std::fs::create_dir_all(&dir).map_err(|e| CoreError::Internal { message: e.to_string() })?;
        Ok(dir)
    }

    /// The picture of the saved signature `id` (none: the person's
    /// default signature), as PNG bytes.
    async fn signature_png(&self, id: Option<i64>) -> Result<Vec<u8>, CoreError> {
        let id = match id {
            Some(id) => id,
            None => self
                .saved_signatures()
                .await?
                .into_iter()
                .find(|m| m.role == SignatureRole::Signature && m.is_default)
                .map(|m| m.id)
                .ok_or(CoreError::Refused {
                    status: 409,
                    code: "no_signature".into(),
                    message: "Add a signature first".into(),
                })?,
        };
        let file = self.signature_picture(id).await?;
        std::fs::read(&file).map_err(|e| CoreError::Internal { message: e.to_string() })
    }

    /// The version of the file at `path` the device's copy is of (what
    /// the screen shows, its edits sent): `listed` when there is no copy.
    fn copy_etag(&self, path: &str, listed: &str) -> Result<String, CoreError> {
        let copy = self.files()?.store().copy(&hearth_core_files::normal(path))?;
        Ok(copy.map_or_else(|| listed.to_owned(), |c| c.etag))
    }

    /// Sends one queued transfer now and waits until it is done (named
    /// apart from office's send_now, which uploads a staged file); its
    /// conflict or failure is the answer.
    async fn send_transfer_now(&self, id: i64) -> Result<(), CoreError> {
        let until = std::time::Instant::now() + UPLOAD_WAIT;
        loop {
            let state = self.transfers()?.into_iter().find(|t| t.id == id);
            match state {
                // Gone from the list: finished more than a minute ago.
                None => return Ok(()),
                Some(t) => match t.state {
                    TransferState::Done => return Ok(()),
                    TransferState::Conflict => {
                        return Err(CoreError::Refused {
                            status: 409,
                            code: if t.error.is_empty() { "changed".into() } else { t.error },
                            message: "The file changed on Hearth".into(),
                        });
                    }
                    TransferState::Failed | TransferState::Cancelled => {
                        return Err(CoreError::Refused { status: 0, code: "upload_failed".into(), message: t.error });
                    }
                    TransferState::Queued => {}
                },
            }
            if std::time::Instant::now() > until {
                return Err(CoreError::Offline);
            }
            let run = self.run_transfers(UPLOAD_WAIT.as_millis() as u64, Some(vec![id])).await?;
            if run.offline {
                return Err(CoreError::Offline);
            }
        }
    }
}
