//! Blocks Hearth read from a clipboard (its `notes-paste` answer: the
//! document's nodes), put through the sink into the flat blocks the
//! editors hold. Hearth's reader makes what a page's file can hold; the
//! editors' list of lines holds a little less, and the sink puts the
//! rest in its nearest form (sink.rs): a table's cell is one line here,
//! so a cell's paragraphs and list items are its lines, with breaks
//! between.

use super::sink::Sink;
use crate::blocks::Kind;
use crate::doc::{Attrs, Node};

/// Puts `nodes` (blocks of a document) into `sink`.
pub(crate) fn read(nodes: &[Node], sink: &mut Sink) {
    for n in nodes {
        block(n, sink);
    }
}

fn block(n: &Node, sink: &mut Sink) {
    match n.kind.as_str() {
        "paragraph" => sink.paragraph(n.content.clone()),
        "heading" => sink.heading(n.attrs.get("level").and_then(|v| v.as_u64()).unwrap_or(1) as u8, n.content.clone()),
        "codeBlock" => sink.code(n.attr_str("language"), &n.plain_text()),
        "markdown" => sink.markdown(&n.plain_text()),
        "horizontalRule" => sink.rule(),
        "blockquote" => {
            sink.open_quote();
            read(&n.content, sink);
            sink.close_quote();
        }
        "bulletList" | "orderedList" | "taskList" => {
            let kind = match n.kind.as_str() {
                "bulletList" => Kind::Bullet,
                "orderedList" => Kind::Ordered,
                _ => Kind::Task,
            };
            sink.open_list(kind, n.attrs.get("start").and_then(|v| v.as_u64()));
            for item in &n.content {
                sink.open_item(item.attrs.get("checked").and_then(|v| v.as_bool()));
                read(&item.content, sink);
                sink.close_item();
            }
            sink.close_list();
        }
        "table" => {
            let rows = n
                .content
                .iter()
                .map(|row| row.content.iter().map(|c| (c.kind == "tableHeader", cell_line(&c.content))).collect())
                .collect();
            sink.table(rows);
        }
        // Anything else (a block a newer Hearth knows): its words.
        _ => {
            let words = n.plain_text();
            if !words.is_empty() {
                sink.paragraph(vec![Node::text(&words, Vec::new())]);
            }
        }
    }
}

/// A cell's blocks as one line: each paragraph (and each item of a
/// list, each line of anything else) after a break.
fn cell_line(blocks: &[Node]) -> Vec<Node> {
    let mut out: Vec<Node> = Vec::new();
    let add = |inline: Vec<Node>, out: &mut Vec<Node>| {
        if inline.is_empty() {
            return;
        }
        if !out.is_empty() {
            out.push(Node::elem("hardBreak", Attrs::new(), Vec::new()));
        }
        out.extend(inline);
    };
    for b in blocks {
        match b.kind.as_str() {
            "paragraph" | "heading" => add(b.content.clone(), &mut out),
            "bulletList" | "orderedList" | "taskList" => {
                for item in &b.content {
                    add(cell_line(&item.content), &mut out);
                }
            }
            "blockquote" => add(cell_line(&b.content), &mut out),
            _ => {
                for line in b.plain_text().lines() {
                    add(vec![Node::text(line, Vec::new())], &mut out);
                }
            }
        }
    }
    out
}
