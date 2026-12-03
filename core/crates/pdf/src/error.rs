//! What can go wrong with a PDF, in the terms the apps act on: ask for
//! a password, say the file cannot be read, say why an edit was refused
//! (and keep the document as it was), or report a fault.

/// An error of this crate. Every refusal leaves the document unchanged.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum PdfError {
    /// The file could not be read from or written to the device.
    #[error("the file could not be read or written: {0}")]
    Io(String),
    /// The bytes are not a PDF the engine can read.
    #[error("the file is not a readable PDF: {0}")]
    Unreadable(String),
    /// The PDF is protected: open it again with its password.
    #[error("the document is protected by a password")]
    NeedsPassword,
    /// The password given does not open the PDF.
    #[error("the password is incorrect")]
    WrongPassword,
    /// A page number past the last page (0-based, as every call takes it).
    #[error("there is no page {page} (the document has {count})")]
    NoSuchPage {
        /// The page asked for, 0-based.
        page: u32,
        /// How many pages the document has.
        count: u32,
    },
    /// The call's arguments cannot make this edit (an empty stroke, a
    /// point that is not a number, an empty note).
    #[error("{0}")]
    Invalid(String),
    /// The PDF's own permissions forbid this kind of change
    /// ("comments", "filling in form fields").
    #[error("the document does not allow {0}")]
    NotPermitted(&'static str),
    /// The PDF is signed: a change may make its signatures invalid, so
    /// edits wait until the person agrees ([`crate::Pdf::agree_signatures_may_break`]),
    /// as on the web.
    #[error("the document is signed; changing it may make its signatures invalid")]
    Signed,
    /// An XFA form: the apps do not change it (the web refuses dynamic
    /// XFA forms too).
    #[error("this is an XFA form, which cannot be changed here")]
    XfaForm,
    /// A field's scripts need a JavaScript engine the apps do not carry;
    /// filling it here could differ from filling it on the web.
    #[error("the field {0:?} runs scripts; fill it on the web")]
    NeedsScripts(String),
    /// No form field has this name.
    #[error("there is no field named {0:?}")]
    NoSuchField(String),
    /// The value does not suit the field (text for a check box, an option
    /// the field does not have).
    #[error("{field}: {reason}")]
    BadValue {
        /// The field's name.
        field: String,
        /// Why the value was refused.
        reason: String,
    },
    /// The engine refused or failed the change or the save; its words.
    #[error("{0}")]
    Engine(String),
}

impl From<pdfcraft_cos::CosError> for PdfError {
    fn from(e: pdfcraft_cos::CosError) -> Self {
        match e {
            pdfcraft_cos::CosError::NeedsPassword => PdfError::NeedsPassword,
            pdfcraft_cos::CosError::WrongPassword => PdfError::WrongPassword,
            other => PdfError::Unreadable(other.to_string()),
        }
    }
}

impl From<pdfcraft_render::OpenError> for PdfError {
    fn from(e: pdfcraft_render::OpenError) -> Self {
        match e {
            pdfcraft_render::OpenError::NeedsPassword => PdfError::NeedsPassword,
            pdfcraft_render::OpenError::WrongPassword => PdfError::WrongPassword,
            other => PdfError::Unreadable(other.to_string()),
        }
    }
}

impl From<pdfcraft_annot::AnnotError> for PdfError {
    fn from(e: pdfcraft_annot::AnnotError) -> Self {
        PdfError::Engine(e.to_string())
    }
}

impl From<pdfcraft_forms::FormError> for PdfError {
    fn from(e: pdfcraft_forms::FormError) -> Self {
        PdfError::Engine(e.to_string())
    }
}
