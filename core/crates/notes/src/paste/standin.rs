//! Hearth's paste reader, stood in for the apps' tests (the stand-in
//! server's `POST /api/v1/notes/paste`; feature `standin`, never in the
//! apps): the same answer shape and the same decisions as Hearth's
//! internal/notes/paste, read with this crate's own Markdown reader
//! (markdown.rs, held to the vectors of Hearth's note syntax) instead of
//! Hearth's.

use super::sink::Sink;
use super::{html, markdown};
use crate::doc::Node;

/// What Hearth answers for a clipboard: the kind (`""` nothing to
/// convert, `html`, `markdown`, `table`) and the blocks to insert.
pub fn convert(html_source: &str, text: &str) -> (&'static str, Vec<Node>) {
    let lower = html_source.to_ascii_lowercase();
    if lower.contains("<table") {
        let doc = html::read(html_source, Sink::default()).doc();
        if !doc.content.is_empty() {
            return ("html", doc.content);
        }
    }
    // Real HTML with no table: the editor reads it itself.
    if !html_source.is_empty() && !html::read(html_source, Sink::default()).is_plain() {
        return ("", Vec::new());
    }
    // Rows of cells with tabs between: a table, its first row the headings.
    let rows: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    if rows.len() > 1 && rows.iter().all(|l| l.contains('\t')) {
        let mut sink = Sink::default();
        let cells = |row: &str, header: bool| {
            row.split('\t')
                .map(|c| (header, if c.is_empty() { Vec::new() } else { vec![Node::text(c.trim(), Vec::new())] }))
                .collect()
        };
        sink.table(rows.iter().enumerate().map(|(i, r)| cells(r, i == 0)).collect());
        return ("table", sink.doc().content);
    }
    let read = markdown::read(text, Sink::default());
    // Nothing but paragraphs of words: ordinary prose, pasted as typed.
    if read.is_empty() || read.is_plain() {
        return ("", Vec::new());
    }
    ("markdown", read.doc().content)
}
