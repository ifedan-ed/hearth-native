//! hearth-core-notes: Hearth's Notes on the device.
//!
//! Notes are notebooks of sections of pages; each page is a Markdown file
//! in the person's Files, edited as ProseMirror's document by the web
//! (Hearth's docs/notes-v2.md). On the device:
//!   - doc: the page's document as Hearth stores it;
//!   - ycodec: its co-editing state (Yjs, as the web keeps it), so edits
//!     on a phone are updates that merge with the web's;
//!   - blocks: the flat list of lines the native editors draw, and back;
//!   - lines: those blocks in the editors' shape (runs with flags, cells);
//!   - merge: three-way merge of lines, for edits made offline against a
//!     page whose co-editing state Hearth started anew meanwhile;
//!   - paste: the clipboard (Markdown text, HTML) read into lines, the
//!     same on every platform;
//!   - session: one open page (its edits, Hearth's relay, saving);
//!   - sync: the notebooks and pages, lists, search, pages made, moved,
//!     deleted and pinned, files of a page, the inbox; notebooks and
//!     sections made, renamed, moved and deleted (sync/folders.rs); a
//!     diary's days (sync/days.rs); every tag with its pages, a tag
//!     renamed (sync/tags.rs);
//!   - tags: what is a tag in a page's text, a page's own tags put on and
//!     taken off;
//!   - diary: which day a diary page's title names;
//!   - capture: Quick capture's pages (words, links, pictures, a
//!     recording), made at once and completed once Hearth has them;
//!   - link: a captured link's title and picture, read from its page;
//!   - ink, freehand: drawings in Hearth's ink files;
//!   - list: the lists' date groups (Today, Previous 7 Days, ...).

pub mod blocks;
pub mod capture;
pub mod diary;
pub mod doc;
pub mod freehand;
pub mod history;
pub mod ink;
mod inksave;
pub mod lines;
pub mod link;
pub mod list;
pub mod merge;
mod pagefile;
pub mod paste;
pub mod session;
pub mod sync;
pub mod tags;
pub mod ycodec;

pub use capture::Capture;
pub use session::PageSession;
pub use sync::{
    DAYS_SECTION, FIRST_SECTION, Folder, INBOX_PENDING, Notes, QUICK_SECTION, TagRenamed, clean_name,
    default_folder_of, resolve_src,
};

use hearth_core_api::{Error as ApiError, types};

/// What the core tells the app about Notes, from any thread.
pub trait NotesSink: Send + Sync {
    /// The lists' rows changed: read them again if shown.
    fn list_changed(&self);
    /// An open page changed from elsewhere (take its changes), or was
    /// brought up to date.
    fn page_changed(&self, id: &str);
    /// A page made on the device got Hearth's id.
    fn page_renamed(&self, from: &str, to: &str);
    /// A notebook or section made on the device got Hearth's id (a list
    /// showing the placeholder follows it).
    fn folder_made(&self, from: i64, to: i64);
}

/// What can go wrong.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A call to Hearth failed.
    #[error(transparent)]
    Api(#[from] ApiError),
    /// The store failed.
    #[error(transparent)]
    Store(#[from] hearth_core_store::Error),
    /// No such page on the device.
    #[error("not on this device")]
    NotFound,
    /// The page may only be read.
    #[error("read only")]
    ReadOnly,
    /// The page is not on Hearth yet (a file cannot be added to it).
    #[error("not on Hearth yet")]
    NotOnHearth,
    /// A notebook's or section's name Hearth would refuse (Hearth's
    /// words).
    #[error("Give it a name without / or \\")]
    BadName,
    /// A notebook or section of that name is already there (Hearth's
    /// words).
    #[error("Something with this name is already there")]
    Exists,
    /// A section was to be made in a diary (Hearth's words).
    #[error("A diary holds only its days")]
    IntoDiary,
    /// Words that can be no tag (Hearth's words).
    #[error("A tag has letters, digits, - _ and /, and is not a number alone")]
    BadTag,
    /// Anything else (a broken state).
    #[error("{0}")]
    Internal(String),
}

/// Base64 as Hearth's JSON carries bytes (standard, padded).
pub(crate) mod b64 {
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;

    pub(crate) fn encode(b: &[u8]) -> String {
        STANDARD.encode(b)
    }

    pub(crate) fn decode(s: &str) -> Result<Vec<u8>, super::Error> {
        STANDARD.decode(s).map_err(|e| super::Error::Internal(format!("base64: {e}")))
    }
}

/// Hearth's document type to the core's (the same JSON).
pub(crate) fn from_api_doc(n: &types::Node) -> doc::Node {
    serde_json::to_value(n)
        .and_then(serde_json::from_value::<doc::Node>)
        .map(doc::Node::normalized)
        .unwrap_or_else(|_| doc::Node::empty_doc())
}

/// The core's document to Hearth's type.
pub(crate) fn to_api_doc(n: &doc::Node) -> types::Node {
    serde_json::to_value(n).and_then(serde_json::from_value).unwrap_or_default()
}

/// RFC 3339 to Unix milliseconds; 0 for a time Hearth did not send.
pub(crate) fn millis(s: &str) -> i64 {
    time::OffsetDateTime::parse(s, &time::format_description::well_known::Rfc3339)
        .map(|t| (t.unix_timestamp_nanos() / 1_000_000) as i64)
        .unwrap_or(0)
}

/// A list row's second line: the page's first words on one line (its
/// lines joined by spaces, as Apple Notes shows a note's start), whether
/// made here or by Hearth (whose snippet keeps the page's line breaks, so
/// a checklist showed as its first item and an ellipsis).
pub(crate) fn snippet_of(plain: &str) -> String {
    let words: String = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    words.chars().take(160).collect()
}

/// Whether an error is one that passes: Hearth could not be reached, or
/// could not answer now (a server error, too many requests, a timeout).
/// What was being sent is kept and tried again; anything else is a
/// refusal that trying again at once will not change.
pub(crate) fn passing(e: &Error) -> bool {
    match e {
        Error::Api(hearth_core_api::Error::Offline) => true,
        Error::Api(hearth_core_api::Error::Api { status, .. }) => *status >= 500 || *status == 429 || *status == 408,
        _ => false,
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod snippet_tests {
    #[test]
    fn a_snippet_is_one_line() {
        assert_eq!(super::snippet_of("Bread\nMilk\n\n  Apples  "), "Bread Milk Apples");
    }
}
