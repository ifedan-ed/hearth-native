//! Pasting into a page: what the clipboard holds, read into the note's
//! own formatting, the same on every platform (the apps hand over the
//! clipboard's text and HTML and where the caret is; everything else is
//! decided here) and the same as on the web:
//!
//!   - a clipboard that may hold a table or Markdown (gate.rs, the web
//!     editor's own gate) is read by Hearth (`notes-paste`: its page
//!     files' reader, one for every editor), and the blocks it answers
//!     are put into the editors' lines (nodes.rs);
//!   - HTML with formatting and no table (copied from a browser, a mail,
//!     an office app) is read here by the web editor's rules (html.rs),
//!     as the web editor reads it itself;
//!   - anything else, "paste as plain text", and every paste while
//!     Hearth cannot be reached, is the text as it is, a line per line;
//!   - into.rs puts the lines in at the caret.

mod gate;
mod html;
mod inline;
mod into;
#[cfg(feature = "standin")]
mod markdown;
mod nodes;
mod sink;
#[cfg(feature = "standin")]
pub mod standin;
#[cfg(all(test, feature = "standin"))]
mod tests;

pub use gate::may_need_reading;
pub use into::{Pasted, PastedTitle, into_line, into_title};

use crate::blocks::{Block, Kind};
use crate::doc::Node;
use crate::lines::{Line, Run, line_of};
use hearth_core_api::{Client, types};
use sink::Sink;

/// What is being pasted.
#[derive(Debug, Clone, Copy)]
pub struct Clip<'a> {
    /// The clipboard's plain text.
    pub text: &'a str,
    /// Its HTML (empty: none).
    pub html: &'a str,
    /// Paste as plain text: the text as it is, nothing read into it.
    pub plain: bool,
}

/// How long Hearth has to read a paste.
const ASK: std::time::Duration = std::time::Duration::from_secs(6);

/// The clipboard as lines of a page. Hearth is asked only for a
/// clipboard that may hold a table or Markdown; when it cannot be
/// reached, or finds nothing to convert, the paste is what it would be
/// without it.
pub async fn lines(api: &Client, clip: &Clip<'_>) -> Vec<Line> {
    if !clip.plain && may_need_reading(clip.html, clip.text) {
        let body = types::NPasteInputBody {
            html: (!clip.html.is_empty()).then(|| clip.html.to_string()),
            text: (!clip.text.is_empty()).then(|| clip.text.to_string()),
        };
        // Hearth gets a few seconds: a paste must not hang on a bad line.
        let asked = tokio::time::timeout(ASK, api.notes_paste(&body)).await;
        if let Ok(Ok(read)) = asked {
            let nodes: Vec<Node> = read.blocks.iter().map(crate::from_api_doc).collect();
            if let Some(lines) = answered(&read.kind, &nodes, clip) {
                return lines;
            }
        }
    }
    local_lines(clip)
}

/// Hearth's answer as lines; none when it found nothing to convert.
fn answered(kind: &str, nodes: &[Node], clip: &Clip<'_>) -> Option<Vec<Line>> {
    if kind.is_empty() || nodes.is_empty() {
        return None;
    }
    let mut lines = lines_of(nodes);
    if kind == "markdown" {
        keep_blanks(clip.text, &mut lines);
    }
    Some(lines)
}

/// The clipboard as lines without asking Hearth: HTML with formatting
/// by the web editor's rules, else the text as it is.
pub fn local_lines(clip: &Clip<'_>) -> Vec<Line> {
    if !clip.plain && !clip.html.trim().is_empty() {
        let read = html::read(clip.html, Sink::default());
        let says_nothing = read.is_empty() || (read.is_plain() && !clip.text.trim().is_empty());
        if !says_nothing {
            return read.blocks().iter().map(line_of).collect();
        }
    }
    plain(clip.text).iter().map(line_of).collect()
}

/// Blocks of a document (Hearth's answer) as the editors' lines.
pub fn lines_of(nodes: &[Node]) -> Vec<Line> {
    let mut sink = Sink::default();
    nodes::read(nodes, &mut sink);
    sink.blocks().iter().map(line_of).collect()
}

/// One line of words keeps the blanks at its two ends: Markdown drops
/// them, and a word pasted between two others must not close up to
/// them.
fn keep_blanks(text: &str, lines: &mut [Line]) {
    let text = text.trim_end_matches(['\n', '\r']);
    let [line] = lines else { return };
    if text.contains(['\n', '\r']) || line.kind != Kind::Paragraph || line.depth > 0 || line.quote > 0 {
        return;
    }
    let space = |text: &str| Run { text: text.to_string(), ..Default::default() };
    let lead = &text[..text.len() - text.trim_start_matches([' ', '\t']).len()];
    let trail = &text[text.trim_end_matches([' ', '\t']).len()..];
    if !lead.is_empty() {
        line.runs.insert(0, space(lead));
    }
    if !trail.is_empty() {
        line.runs.push(space(trail));
    }
}

/// Text as it is: a paragraph per line, empty lines kept (the line end
/// that closes the text is not a line).
fn plain(text: &str) -> Vec<Block> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let text = text.strip_suffix('\n').unwrap_or(&text);
    if text.is_empty() {
        return Vec::new();
    }
    text.split('\n')
        .map(|l| Block::paragraph(if l.is_empty() { Vec::new() } else { vec![Node::text(l, Vec::new())] }))
        .collect()
}
