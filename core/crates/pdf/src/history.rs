//! Undo and redo for the edits made since the last save.
//!
//! Every edit already works on a copy of the object layer (so a refusal
//! leaves the document as it was); the history keeps the document as it
//! stood before each edit, so an undo is that copy put back, exactly the
//! bytes the next save would have written without the edit. The engine's
//! object layer shares its unchanged objects between copies, so a step
//! costs only what the edit changed.
//!
//! A save ends the history: the saved bytes become the file the next
//! edits append to, and an undo past them would have to write the file
//! anew rather than as an incremental update (what the server's undo of
//! a saved step refuses as well). The apps save when the person leaves
//! the PDF, so a whole visit can be undone.

use crate::{Pdf, PdfError};
use pdfcraft_cos::Document;

/// The documents before each edit (undo) and after each undone edit
/// (redo), newest last.
#[derive(Default)]
pub(crate) struct History {
    undo: Vec<Document>,
    redo: Vec<Document>,
}

impl Pdf {
    /// Runs one edit on a copy of the document; on success the copy
    /// becomes the document and the edit can be undone. A new edit ends
    /// what can be redone, as in any editor.
    pub(crate) fn change<T>(&mut self, edit: impl FnOnce(&mut Document) -> Result<T, PdfError>) -> Result<T, PdfError> {
        let mut next = self.cos.clone();
        let out = edit(&mut next)?;
        let before = std::mem::replace(&mut self.cos, next);
        self.history.undo.push(before);
        self.history.redo.clear();
        Ok(out)
    }

    /// Whether there is an edit to undo.
    pub fn can_undo(&self) -> bool {
        !self.history.undo.is_empty()
    }

    /// Whether there is an undone edit to make again.
    pub fn can_redo(&self) -> bool {
        !self.history.redo.is_empty()
    }

    /// Takes back the last edit; `false` when there was none.
    pub fn undo(&mut self) -> bool {
        let Some(before) = self.history.undo.pop() else { return false };
        let undone = std::mem::replace(&mut self.cos, before);
        self.history.redo.push(undone);
        true
    }

    /// Makes the last undone edit again; `false` when there was none.
    pub fn redo(&mut self) -> bool {
        let Some(after) = self.history.redo.pop() else { return false };
        let before = std::mem::replace(&mut self.cos, after);
        self.history.undo.push(before);
        true
    }

    /// Forgets the history (the document was saved).
    pub(crate) fn clear_history(&mut self) {
        self.history = History::default();
    }
}
