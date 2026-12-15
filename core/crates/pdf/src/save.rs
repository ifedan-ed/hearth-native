//! Saving: the edits written after the file's bytes as an incremental
//! update (the server's `doc_save` with `full: false`), so every earlier
//! revision, and the signatures over them, stay byte for byte; and the
//! time and ids an edit is stamped with.

use crate::{Pdf, PdfError};
use pdfcraft_cos::SaveOptions;
use std::path::Path;
use std::sync::Arc;

/// Where edits and saves get the time: seconds since the Unix epoch.
/// The apps use [`Clock::system`]; tests pin it so two saves can be
/// compared byte for byte.
#[derive(Debug, Clone, Copy)]
pub struct Clock(fn() -> i64);

impl Clock {
    /// The device's clock.
    pub fn system() -> Clock {
        Clock(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64))
    }

    /// A clock that reads `f`.
    pub fn fixed(f: fn() -> i64) -> Clock {
        Clock(f)
    }

    /// Now, as a PDF date (`D:YYYYMMDDHHmmSSZ`), as the engine writes it.
    fn pdf_date(&self) -> String {
        pdfcraft_cos::pdf_date((self.0)())
    }

    /// What an edit stamps on what it makes: the date, and a fresh `/NM`
    /// in the engine's layout (a version 4 UUID). The engine draws its
    /// ids from a seeded stream; these are random, which is what the
    /// engine's are for: unique, not predictable.
    pub(crate) fn meta(&self) -> pdfcraft_annot::Meta {
        let (a, b): (u64, u64) = (rand::random(), rand::random());
        let id = format!(
            "{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}",
            a >> 32,
            (a >> 16) & 0xffff,
            a & 0xfff,
            0x8000 | (b >> 48) & 0x3fff,
            b & 0xffff_ffff_ffff
        );
        pdfcraft_annot::Meta { date: Some(self.pdf_date()), id }
    }
}

/// A save's outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved {
    /// The file's new bytes.
    pub bytes: Arc<Vec<u8>>,
    /// They are the old bytes with the edits appended (the engine writes
    /// a file anew only when it must, as for one it had to repair).
    pub incremental: bool,
}

impl Pdf {
    /// Writes the edits as the file's new bytes and makes them the base
    /// of further edits. With no edits, the bytes as they were.
    ///
    /// As the server's save: `/ModDate` stamped, additions nothing refers
    /// to any more left out, typed passwords in fields never written, the
    /// result read again (all its pages) before it is handed out.
    pub fn save(&mut self) -> Result<Saved, PdfError> {
        let (saved, reopened) = self.written()?;
        self.commit(&saved, reopened);
        Ok(saved)
    }

    /// [`Pdf::save`] with the bytes written to `path` in its place: to a
    /// file beside it first, renamed over it, so the file is never half
    /// written (the core's copy of the file, which `Files::save_edit` then
    /// sends to Hearth). The document takes the new bytes as its base only
    /// once they are on the device.
    pub fn save_to(&mut self, path: &Path) -> Result<Saved, PdfError> {
        let (saved, reopened) = self.written()?;
        write_whole(path, &saved.bytes)?;
        self.commit(&saved, reopened);
        Ok(saved)
    }

    /// The document as it stands, unsaved edits included, for the
    /// platform's renderer to draw (PDFKit and PdfRenderer read files, not
    /// the engine's objects): the bytes a save would write, but nothing is
    /// saved, so the edits stay undoable and the core's copy unchanged. Not
    /// read back as a save is: the save checks what it keeps.
    pub fn shown_bytes(&self) -> Result<Arc<Vec<u8>>, PdfError> {
        if !self.cos.is_modified() {
            return Ok(self.saved.clone());
        }
        self.encode().map(Arc::new)
    }

    /// [`Pdf::shown_bytes`] written to `path` (a file of the app's own
    /// beside the copy), replaced whole so a renderer never reads half.
    pub fn write_shown(&self, path: &Path) -> Result<(), PdfError> {
        write_whole(path, &self.shown_bytes()?)
    }

    /// The edits written after the saved bytes, as the server's save
    /// writes them.
    fn encode(&self) -> Result<Vec<u8>, PdfError> {
        let opts = SaveOptions { mod_date: Some(self.clock.pdf_date()), drop_unlinked: true, ..SaveOptions::default() };
        if pdfcraft_forms::has_password_values(&self.cos) {
            let mut copy = self.cos.clone();
            pdfcraft_forms::clear_password_values(&mut copy)?;
            pdfcraft_cos::write_incremental(&copy, &opts)
        } else {
            pdfcraft_cos::write_incremental(&self.cos, &opts)
        }
        .map_err(|e| PdfError::Engine(e.to_string()))
    }

    /// The new bytes and the document read back from them, or the bytes
    /// as they were (and no document) when nothing changed.
    fn written(&self) -> Result<(Saved, Option<pdfcraft_cos::Document>), PdfError> {
        if !self.cos.is_modified() {
            return Ok((Saved { bytes: self.saved.clone(), incremental: true }, None));
        }
        let bytes = Arc::new(self.encode()?);
        let password = self.password.as_deref();
        let unreadable = |e: String| PdfError::Engine(format!("the saved file does not read back: {e}"));
        let reopened = pdfcraft_cos::Document::open_with_password(bytes.clone(), password)
            .map_err(|e| unreadable(e.to_string()))?;
        pdfcraft_render::check_pages(bytes.clone(), password, self.pages.len())
            .map_err(|e| unreadable(e.to_string()))?;
        let incremental = bytes.starts_with(&self.saved);
        Ok((Saved { bytes, incremental }, Some(reopened)))
    }

    /// The saved bytes become the base of further edits (and the end of
    /// what can be undone: history.rs).
    fn commit(&mut self, saved: &Saved, reopened: Option<pdfcraft_cos::Document>) {
        if let Some(doc) = reopened {
            self.saved = saved.bytes.clone();
            self.cos = doc;
            self.reset_text();
            self.clear_history();
        }
    }
}

/// Writes `bytes` to `path` through a file beside it, synced and renamed
/// over it, so the file is never half written.
fn write_whole(path: &Path, bytes: &[u8]) -> Result<(), PdfError> {
    let name = path.file_name().ok_or_else(|| PdfError::Io("no file name".into()))?;
    let part = path.with_file_name(format!(".{}.saving", name.to_string_lossy()));
    let written = std::fs::write(&part, bytes)
        .and_then(|()| std::fs::File::open(&part)?.sync_all())
        .and_then(|()| std::fs::rename(&part, path));
    written.map_err(|e| {
        let _ = std::fs::remove_file(&part);
        PdfError::Io(e.to_string())
    })
}
