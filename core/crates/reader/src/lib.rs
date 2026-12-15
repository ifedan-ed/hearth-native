//! hearth-core-reader: Hearth's Library and reader on the device.
//!
//! The shelf (the books and PDFs one has opened in the reader, with how
//! far one is), the person's shelves, a file opened (Hearth's reader
//! state: where one was, highlights, an EPUB's chapters and contents),
//! chapters' text, the place one is at, and read aloud's pieces. Every
//! screen draws from the account's store first, offline too; Hearth's
//! answers replace what is kept (internal/reader in Hearth; the web's
//! web/src/screens/reader is the original of each behaviour).
//!
//!   - text: a chapter's text as the web counts it (UTF-16 offsets), and
//!     quotes that carry a place between it and the drawn page;
//!   - speech: the web's sentences(), the pieces read aloud;
//!   - place: Hearth's positions and how far through they are;
//!   - library: the shelf and the shelves;
//!   - book: a file opened, its chapters, its place saved;
//!   - aloud: read aloud's run through a book, chapter after chapter.

pub mod aloud;
pub mod book;
pub mod library;
pub mod place;
pub mod speech;
pub mod text;

pub use aloud::{Aloud, AloudPiece};
pub use book::Book;
pub use library::Reader;

/// What can go wrong.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A call to Hearth failed.
    #[error(transparent)]
    Api(#[from] hearth_core_api::Error),
    /// The store failed.
    #[error(transparent)]
    Store(#[from] hearth_core_store::Error),
    /// The file was never opened on this device and Hearth is not
    /// reachable, or it is no file of the Library.
    #[error("not on this device")]
    NotKept,
}

#[cfg(test)]
mod tests;
