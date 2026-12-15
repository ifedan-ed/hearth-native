//! The blocks in the shape the apps' editors hold them: a line with its
//! kind, its runs of text with plain flags for the marks the editors
//! offer (bold, italic, underline, strike, code, highlight, a link), a
//! table's cells, a file's name. What the editors do not show (other
//! marks, a link's other attributes, a node's attributes, a table's
//! column widths, an opaque node) rides along in `carry` and `extra`,
//! which the editors hand back untouched, so changing one word never
//! drops anything else of the block (blocks.rs's lossless rule).
//!
//! The FFI crate maps these one to one onto UniFFI records.

use crate::blocks::{Block, Kind};
use crate::doc::{Attrs, Mark, Node};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// The character a hard break is in a run's text (U+2028, a line break
/// inside a paragraph, as TextKit and Compose read it).
pub const BREAK: char = '\u{2028}';

/// The character a Markdown chip stands on in a run's text (U+FFFC, the
/// object replacement character).
pub const CHIP: char = '\u{FFFC}';

/// One run of text with the same marks.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Run {
    /// The text (hard breaks as [`BREAK`]; a chip as one [`CHIP`]).
    pub text: String,
    /// Bold.
    pub bold: bool,
    /// Italic.
    pub italic: bool,
    /// Underlined.
    pub underline: bool,
    /// Struck through.
    pub strike: bool,
    /// Code.
    pub code: bool,
    /// Highlighted.
    pub highlight: bool,
    /// A link's address (empty: none).
    pub link: String,
    /// A Markdown chip's source (the run is its one [`CHIP`]).
    pub chip: String,
    /// The marks the editor does not show and a link's other attributes,
    /// as JSON (empty: none).
    pub extra: String,
}

/// A table's cell.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Cell {
    /// A header cell.
    pub header: bool,
    /// Its line.
    pub runs: Vec<Run>,
    /// Its column's alignment, the page file's delimiter colons: "left",
    /// "center", "right", or empty for none. Every cell of a column
    /// carries it (Hearth's notes format, "Tables"): an editor copies it
    /// with a cell, gives a new row its columns' and a new column none.
    pub align: String,
}

/// A cell's alignment as its attributes hold it ("" for none or one the
/// file cannot write).
fn align_of(attrs: &Attrs) -> &str {
    attrs.get("align").and_then(Value::as_str).filter(|a| matches!(*a, "left" | "center" | "right")).unwrap_or("")
}

/// Sets a cell's alignment in its attributes, leaving them as they were
/// when it is the same (a null and a missing align both stay as they
/// came, so an unchanged cell is handed back byte for byte); none is
/// written null, as the web editor holds it.
fn set_align(attrs: &mut Attrs, align: &str) {
    if align_of(attrs) == align {
        return;
    }
    let v = if align.is_empty() { Value::Null } else { Value::String(align.to_string()) };
    attrs.insert("align".into(), v);
}

/// One line of a page.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Line {
    /// What it is.
    pub kind: Kind,
    /// A heading's level (1 to 6).
    pub level: u8,
    /// The list depth (0 outside lists).
    pub depth: u32,
    /// A further paragraph of the list item above.
    pub cont: bool,
    /// The quote level.
    pub quote: u32,
    /// A checklist item is ticked.
    pub checked: bool,
    /// Its text (text kinds).
    pub runs: Vec<Run>,
    /// A picture's, file's, drawing's or sketch's src.
    pub src: String,
    /// A file's name, a picture's description.
    pub name: String,
    /// Code's language.
    pub language: String,
    /// A table's rows of cells.
    pub table: Vec<Vec<Cell>>,
    /// An opaque block's words, shown as they are.
    pub text: String,
    /// What the editor does not show of the block, handed back as it
    /// came (empty for a line the editor made).
    pub carry: String,
}

/// What `carry` holds.
#[derive(Serialize, Deserialize, Default)]
struct Carry {
    #[serde(default, skip_serializing_if = "Attrs::is_empty")]
    attrs: Attrs,
    #[serde(default, skip_serializing_if = "Attrs::is_empty")]
    list_attrs: Attrs,
    #[serde(default, skip_serializing_if = "Attrs::is_empty")]
    para_attrs: Attrs,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    new_list: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    new_quote: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    node: Option<Node>,
}

/// The attributes a line shows as its own fields.
const SHOWN: [&str; 6] = ["level", "checked", "src", "name", "alt", "language"];

/// A block as a line.
pub fn line_of(b: &Block) -> Line {
    let mut l = Line { kind: b.kind, depth: b.depth, cont: b.cont, quote: b.quote, ..Default::default() };
    l.level = b.attrs.get("level").and_then(Value::as_u64).unwrap_or(1).clamp(1, 6) as u8;
    l.checked = b.attrs.get("checked").and_then(Value::as_bool).unwrap_or(false);
    let s = |k: &str| b.attrs.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    l.src = s("src");
    l.name = if b.kind == Kind::Image { s("alt") } else { s("name") };
    l.language = s("language");
    l.runs = runs_of(&b.inline);
    if let Some(n) = &b.node {
        if b.kind == Kind::Table {
            l.table = n
                .content
                .iter()
                .map(|row| {
                    row.content
                        .iter()
                        .map(|c| Cell {
                            header: c.kind == "tableHeader",
                            runs: c.content.first().map(|p| runs_of(&p.content)).unwrap_or_default(),
                            align: align_of(&c.attrs).to_string(),
                        })
                        .collect()
                })
                .collect();
        } else {
            l.text = n.plain_text();
        }
    }
    let carry = Carry {
        attrs: b
            .attrs
            .iter()
            .filter(|(k, _)| !SHOWN.contains(&k.as_str()))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        list_attrs: b.list_attrs.clone(),
        para_attrs: b.para_attrs.clone(),
        new_list: b.new_list,
        new_quote: b.new_quote,
        node: b.node.clone(),
    };
    let empty = carry.attrs.is_empty()
        && carry.list_attrs.is_empty()
        && carry.para_attrs.is_empty()
        && !carry.new_list
        && !carry.new_quote
        && carry.node.is_none();
    l.carry = if empty { String::new() } else { serde_json::to_string(&carry).unwrap_or_default() };
    l
}

/// A line as a block: its fields, and what it carried.
pub fn block_of(l: &Line) -> Block {
    let c: Carry =
        if l.carry.is_empty() { Carry::default() } else { serde_json::from_str(&l.carry).unwrap_or_default() };
    let mut attrs = c.attrs;
    let set = |a: &mut Attrs, k: &str, v: &str| {
        if !v.is_empty() {
            a.insert(k.into(), Value::String(v.into()));
        }
    };
    match l.kind {
        Kind::Heading => {
            attrs.insert("level".into(), Value::from(l.level.clamp(1, 6)));
        }
        Kind::Task => {
            attrs.insert("checked".into(), Value::Bool(l.checked));
        }
        Kind::Code => set(&mut attrs, "language", &l.language),
        Kind::Image => {
            set(&mut attrs, "src", &l.src);
            set(&mut attrs, "alt", &l.name);
        }
        Kind::Attachment => {
            set(&mut attrs, "src", &l.src);
            set(&mut attrs, "name", &l.name);
        }
        Kind::Ink | Kind::Sketch => set(&mut attrs, "src", &l.src),
        _ => {}
    }
    let node = match l.kind {
        Kind::Table => Some(table_node(&l.table, c.node.as_ref())),
        Kind::Opaque => c.node,
        _ => None,
    };
    Block {
        kind: l.kind,
        depth: if l.kind.is_item() { l.depth.max(1) } else { l.depth },
        cont: l.cont,
        quote: l.quote,
        new_list: c.new_list,
        new_quote: c.new_quote,
        attrs,
        list_attrs: c.list_attrs,
        para_attrs: c.para_attrs,
        inline: if l.kind.has_text() { inline_of(&l.runs) } else { Vec::new() },
        node,
    }
}

/// A table's node from the editor's cells, keeping the attributes of the
/// table, its rows and cells (spans, widths) where they still are. A
/// cell's alignment is its own (`Cell::align`), never the one at its old
/// place: a column added or deleted moves the others' alignment with them.
fn table_node(rows: &[Vec<Cell>], old: Option<&Node>) -> Node {
    let old_row = |r: usize| old.and_then(|t| t.content.get(r));
    let content = rows
        .iter()
        .enumerate()
        .map(|(r, cells)| {
            let cells = cells
                .iter()
                .enumerate()
                .map(|(c, cell)| {
                    let was = old_row(r).and_then(|row| row.content.get(c));
                    let mut attrs = was.map(|w| w.attrs.clone()).unwrap_or_default();
                    set_align(&mut attrs, &cell.align);
                    let para_attrs = was.and_then(|w| w.content.first()).map(|p| p.attrs.clone()).unwrap_or_default();
                    let kind = if cell.header { "tableHeader" } else { "tableCell" };
                    Node::elem(kind, attrs, vec![Node::elem("paragraph", para_attrs, inline_of(&cell.runs))])
                })
                .collect();
            Node::elem("tableRow", old_row(r).map(|w| w.attrs.clone()).unwrap_or_default(), cells)
        })
        .collect();
    Node::elem("table", old.map(|t| t.attrs.clone()).unwrap_or_default(), content)
}

/// The marks a run shows as flags.
const FLAGS: [&str; 6] = ["bold", "italic", "underline", "strike", "code", "highlight"];

/// What `extra` holds.
#[derive(Serialize, Deserialize, Default)]
struct Extra {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    marks: Vec<Mark>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    link: BTreeMap<String, String>,
}

/// A line's inline nodes as runs.
pub fn runs_of(inline: &[Node]) -> Vec<Run> {
    let mut out: Vec<Run> = Vec::new();
    for n in inline {
        let r = match n.kind.as_str() {
            "text" => {
                let mut r = Run { text: n.text.clone().unwrap_or_default(), ..Default::default() };
                let mut extra = Extra::default();
                for m in &n.marks {
                    match m.kind.as_str() {
                        "bold" => r.bold = true,
                        "italic" => r.italic = true,
                        "underline" => r.underline = true,
                        "strike" => r.strike = true,
                        "code" => r.code = true,
                        "highlight" if m.attrs.is_empty() => r.highlight = true,
                        "link" => {
                            r.link = m.attrs.get("href").cloned().unwrap_or_default();
                            extra.link = m
                                .attrs
                                .iter()
                                .filter(|(k, _)| *k != "href")
                                .map(|(k, v)| (k.clone(), v.clone()))
                                .collect();
                        }
                        _ => extra.marks.push(m.clone()),
                    }
                }
                if !extra.marks.is_empty() || !extra.link.is_empty() {
                    r.extra = serde_json::to_string(&extra).unwrap_or_default();
                }
                r
            }
            "hardBreak" => Run { text: BREAK.to_string(), ..Default::default() },
            "markdownInline" => {
                Run { text: CHIP.to_string(), chip: n.attr_str("source").to_string(), ..Default::default() }
            }
            // Another inline node: kept as a chip of its JSON.
            _ => Run {
                text: CHIP.to_string(),
                extra: serde_json::to_string(n).unwrap_or_default(),
                ..Default::default()
            },
        };
        // Breaks join the run before them when the marks agree.
        match out.last_mut() {
            Some(last)
                if r.chip.is_empty() && last.chip.is_empty() && !r.text.starts_with(CHIP) && same_marks(last, &r) =>
            {
                last.text.push_str(&r.text)
            }
            _ => out.push(r),
        }
    }
    out
}

fn same_marks(a: &Run, b: &Run) -> bool {
    (a.bold, a.italic, a.underline, a.strike, a.code, a.highlight, &a.link, &a.extra)
        == (b.bold, b.italic, b.underline, b.strike, b.code, b.highlight, &b.link, &b.extra)
}

/// Runs as a line's inline nodes.
pub fn inline_of(runs: &[Run]) -> Vec<Node> {
    let mut out = Vec::new();
    for r in runs {
        if r.text.is_empty() {
            continue;
        }
        if !r.chip.is_empty() {
            let mut a = Attrs::new();
            a.insert("source".into(), Value::String(r.chip.clone()));
            out.push(Node::elem("markdownInline", a, vec![]));
            continue;
        }
        if r.text == CHIP.to_string()
            && !r.extra.is_empty()
            && let Ok(n) = serde_json::from_str::<Node>(&r.extra)
        {
            out.push(n);
            continue;
        }
        let extra: Extra =
            if r.extra.is_empty() { Extra::default() } else { serde_json::from_str(&r.extra).unwrap_or_default() };
        let mut marks = extra.marks;
        for (on, k) in [r.bold, r.italic, r.underline, r.strike, r.code, r.highlight].into_iter().zip(FLAGS) {
            if on {
                marks.push(Mark { kind: k.into(), attrs: BTreeMap::new() });
            }
        }
        if !r.link.is_empty() {
            let mut attrs = extra.link;
            attrs.insert("href".into(), r.link.clone());
            marks.push(Mark { kind: "link".into(), attrs });
        }
        marks.sort();
        for (i, part) in r.text.split(BREAK).enumerate() {
            if i > 0 {
                out.push(Node::elem("hardBreak", Attrs::new(), vec![]));
            }
            if !part.is_empty() {
                out.push(Node::text(part, marks.clone()));
            }
        }
    }
    // Side by side runs with the same marks are one text node.
    Node::elem("paragraph", Attrs::new(), out).normalized().content
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::flatten;
    use serde_json::json;

    #[test]
    fn lines_carry_everything_back() {
        let doc: Node = serde_json::from_str(
            r#"{"type":"doc","content":[
              {"type":"orderedList","attrs":{"start":3},"content":[{"type":"listItem","content":[{"type":"paragraph","content":[
                {"type":"text","text":"a "},{"type":"text","text":"link","marks":[{"type":"link","attrs":{"href":"https://x","rel":"noopener"}}]},
                {"type":"hardBreak"},{"type":"text","text":"sub","marks":[{"type":"subscript"}]},
                {"type":"markdownInline","attrs":{"source":"^id"}}]}]}]},
              {"type":"table","content":[{"type":"tableRow","content":[{"type":"tableHeader","attrs":{"colwidth":[90]},"content":[{"type":"paragraph","content":[{"type":"text","text":"h"}]}]}]}]},
              {"type":"heading","attrs":{"level":2,"id":"x"},"content":[{"type":"text","text":"T"}]}]}"#,
        )
        .unwrap();
        let doc = doc.normalized();
        let blocks = flatten(&doc);
        let back: Vec<Block> = blocks.iter().map(|b| block_of(&line_of(b))).collect();
        assert_eq!(back, blocks);
        let l = line_of(&blocks[0]);
        assert_eq!(l.runs[1].link, "https://x");
        assert!(l.runs.iter().any(|r| r.text.contains(BREAK)));
        assert_eq!(l.runs.last().unwrap().chip, "^id");
    }

    /// A table of two columns, the first aligned `first` (absent when
    /// None), the second right; two rows.
    fn aligned(first: Option<Value>) -> Vec<Block> {
        let cell = |kind: &str, align: Option<Value>, text: &str| {
            let mut attrs = json!({"colspan": 1});
            if let Some(a) = align {
                attrs["align"] = a;
            }
            json!({"type": kind, "attrs": attrs, "content": [{"type": "paragraph", "content": [{"type": "text", "text": text}]}]})
        };
        let row = |kind: &str, a: &str, b: &str| json!({"type": "tableRow", "content": [cell(kind, first.clone(), a), cell(kind, Some(json!("right")), b)]});
        let doc = json!({"type": "doc", "content": [{"type": "table", "content": [row("tableHeader", "A", "B"), row("tableCell", "1", "2")]}]});
        flatten(&serde_json::from_value::<Node>(doc).unwrap().normalized())
    }

    #[test]
    fn a_tables_alignment_is_read_and_kept() {
        // Unchanged, every form of none comes back as it came.
        for first in [None, Some(Value::Null), Some(json!("center"))] {
            let want = if first.as_ref().is_some_and(|f| f == "center") { "center" } else { "" };
            let blocks = aligned(first.clone());
            let l = line_of(&blocks[0]);
            assert_eq!(l.table.iter().map(|r| r[0].align.as_str()).collect::<Vec<_>>(), [want, want]);
            assert_eq!(l.table[1][1].align, "right");
            assert_eq!(block_of(&l), blocks[0], "{first:?}");
        }
    }

    #[test]
    fn a_tables_alignment_moves_with_its_column() {
        let blocks = aligned(Some(json!("center")));
        let mut l = line_of(&blocks[0]);
        // A column put first (none), the old ones after it: each cell's
        // alignment is its own, not its old place's.
        for row in &mut l.table {
            row.insert(0, Cell { header: row[0].header, ..Default::default() });
        }
        let node = block_of(&l).node.unwrap();
        let aligns: Vec<Vec<Value>> = node
            .content
            .iter()
            .map(|r| r.content.iter().map(|c| c.attrs.get("align").cloned().unwrap_or(Value::Null)).collect())
            .collect();
        let row = vec![Value::Null, json!("center"), json!("right")];
        assert_eq!(aligns, [row.clone(), row]);
        // A column's alignment cleared is written null.
        let mut l = line_of(&blocks[0]);
        l.table[0][1].align.clear();
        let node = block_of(&l).node.unwrap();
        assert_eq!(node.content[0].content[1].attrs.get("align"), Some(&Value::Null));
    }

    #[test]
    fn an_edited_line_keeps_its_carry() {
        let doc: Node = serde_json::from_str(
            r#"{"type":"doc","content":[{"type":"table","content":[{"type":"tableRow","content":[{"type":"tableCell","attrs":{"colwidth":[90]},"content":[{"type":"paragraph","content":[{"type":"text","text":"x"}]}]}]}]}]}"#,
        )
        .unwrap();
        let blocks = flatten(&doc.normalized());
        let mut l = line_of(&blocks[0]);
        l.table[0][0].runs[0].text = "changed".into();
        let b = block_of(&l);
        let cell = &b.node.unwrap().content[0].content[0];
        assert_eq!(cell.attrs.get("colwidth"), Some(&serde_json::json!([90])));
        assert_eq!(cell.content[0].plain_text(), "changed");
    }
}
