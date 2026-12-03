//! hearth-core-notes: Hearth's Notes on the device.
//!
//! Notes are notebooks of sections of pages; each page is a Markdown file
//! in the person's Files, edited as ProseMirror's document by the web
//! (Hearth's docs/notes-v2.md). On the device:
//!   - doc: the page's document as Hearth stores it;
//!   - ycodec: its co-editing state (Yjs, as the web keeps it), so edits
//!     on a phone are updates that merge with the web's;
//!   - blocks: the flat list of lines the native editors draw, and back;
//!   - merge: three-way merge of blocks, for edits made offline against a
//!     page that changed meanwhile in a way updates cannot merge;
//!   - ink, freehand: drawings in Hearth's ink files;
//!   - the rest: syncing with Hearth (tree, pages, offline queue), the
//!     open page's session, the lists and search.

pub mod blocks;
pub mod doc;
pub mod freehand;
pub mod ink;
pub mod ycodec;

#[cfg(test)]
mod tests;
