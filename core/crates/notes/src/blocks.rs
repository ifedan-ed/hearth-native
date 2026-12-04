//! The page as the native editors draw it: a flat list of blocks, one
//! line (a paragraph of the platform's text system) each, as Apple Notes
//! and every phone editor hold a note. A list item is a block with its
//! depth, a quote a block with its quote level; tables, pictures, files
//! and drawings are one block each.
//!
//! ProseMirror's tree and this list convert both ways without loss:
//! [`flatten`] keeps, for every top-level node, only a flattening that
//! [`build`] turns back into exactly that node; anything else (a list
//! item starting with a heading, a quote inside a list, a table cell
//! holding two paragraphs) becomes one [`Kind::Opaque`] block that keeps
//! the node as it is. So an edit on a phone never rewrites what it did not
//! touch, and the page's file keeps its bytes (Hearth's docs/notes-v2.md,
//! B3).
//!
//! The editors change blocks; [`build`] makes the document again, and
//! the co-editing state is reconciled to it (ycodec).

use crate::doc::{Attrs, Node};

/// What a block is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Kind {
    /// Body text.
    #[default]
    Paragraph,
    /// A heading (`attrs.level` 1 to 6).
    Heading,
    /// A bulleted list's item.
    Bullet,
    /// A numbered list's item (the list's `start` on its first item).
    Ordered,
    /// A checklist's item (`attrs.checked`).
    Task,
    /// Code (`attrs.language`).
    Code,
    /// A line across.
    Rule,
    /// A table (the node kept whole: `node`).
    Table,
    /// A picture beside the page (`attrs.src`, `alt`, `title`).
    Image,
    /// A file beside the page (`attrs.src`, `name`).
    Attachment,
    /// A drawing (`attrs.src`, an .ink.svg file).
    Ink,
    /// A sketch (`attrs.src`, an .excalidraw.png file).
    Sketch,
    /// Markdown the editor does not model, kept as its source text.
    Markdown,
    /// A node kept as it is, shown but not edited (`node`).
    Opaque,
}

impl Kind {
    /// A list's item.
    pub fn is_item(self) -> bool {
        matches!(self, Kind::Bullet | Kind::Ordered | Kind::Task)
    }

    /// Holds a line of text.
    pub fn has_text(self) -> bool {
        matches!(self, Kind::Paragraph | Kind::Heading | Kind::Code | Kind::Markdown) || self.is_item()
    }
}

/// One block.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Block {
    /// What it is.
    pub kind: Kind,
    /// The list depth: 0 outside lists, 1 for a list's items, 2 for the
    /// items of a list inside an item, ...
    pub depth: u32,
    /// A further paragraph of the list item above, at its depth.
    pub cont: bool,
    /// How many quotes hold it (0: none).
    pub quote: u32,
    /// The first item of a list that would otherwise join the list before
    /// it (two lists side by side stay two).
    pub new_list: bool,
    /// The first block of a quote that would otherwise join the quote
    /// before it.
    pub new_quote: bool,
    /// The node's own attributes (a heading's level, an item's checked, a
    /// picture's src).
    pub attrs: Attrs,
    /// The list's attributes (an ordered list's start), on its first item.
    pub list_attrs: Attrs,
    /// An item's paragraph's attributes (none, as the editor makes them).
    pub para_attrs: Attrs,
    /// The line: text nodes with their marks, hard breaks, Markdown chips.
    pub inline: Vec<Node>,
    /// A table or an opaque block's node.
    pub node: Option<Node>,
}

impl Block {
    /// A line of body text.
    pub fn paragraph(inline: Vec<Node>) -> Block {
        Block { kind: Kind::Paragraph, inline, ..Default::default() }
    }

    /// The block's words (a table's or an opaque node's, too).
    pub fn plain(&self) -> String {
        match &self.node {
            Some(n) => n.plain_text(),
            None => Node::elem("paragraph", Attrs::new(), self.inline.clone()).plain_text(),
        }
    }
}

/// The document's blocks.
pub fn flatten(doc: &Node) -> Vec<Block> {
    flatten_nodes(&doc.content).0
}

/// Top-level nodes' blocks, and where each node's blocks start (an edit
/// rebuilds only the nodes around it: see PageSession::edit).
pub fn flatten_nodes(nodes: &[Node]) -> (Vec<Block>, Vec<usize>) {
    let mut out = Vec::with_capacity(nodes.len());
    let mut starts = Vec::with_capacity(nodes.len());
    for n in nodes {
        starts.push(out.len());
        let mut mine = Vec::new();
        let ok = flat_node(n, 0, 0, &mut mine).is_some() && build(&mine) == std::slice::from_ref(n);
        if ok {
            out.extend(mine);
        } else {
            out.push(Block { kind: Kind::Opaque, node: Some(n.clone()), ..Default::default() });
        }
    }
    (out, starts)
}

/// Flattens one node at a list depth and quote level. None: it has no
/// flat form (an opaque block is used for its top-level node).
fn flat_node(n: &Node, depth: u32, quote: u32, out: &mut Vec<Block>) -> Option<()> {
    let base = Block { depth, quote, ..Default::default() };
    match n.kind.as_str() {
        "paragraph" | "heading" | "codeBlock" | "markdown" => {
            let kind = match n.kind.as_str() {
                "paragraph" => Kind::Paragraph,
                "heading" => Kind::Heading,
                "codeBlock" => Kind::Code,
                _ => Kind::Markdown,
            };
            out.push(Block { kind, attrs: n.attrs.clone(), inline: n.content.clone(), ..base });
        }
        "horizontalRule" | "image" | "attachment" | "ink" | "sketch" => {
            if !n.content.is_empty() {
                return None;
            }
            let kind = match n.kind.as_str() {
                "horizontalRule" => Kind::Rule,
                "image" => Kind::Image,
                "attachment" => Kind::Attachment,
                "ink" => Kind::Ink,
                _ => Kind::Sketch,
            };
            out.push(Block { kind, attrs: n.attrs.clone(), ..base });
        }
        "table" => {
            if !table_is_flat(n) {
                return None;
            }
            out.push(Block { kind: Kind::Table, node: Some(n.clone()), ..base });
        }
        "blockquote" => {
            if depth > 0 || n.content.is_empty() {
                return None;
            }
            let first = out.len();
            for c in &n.content {
                flat_node(c, 0, quote + 1, out)?;
            }
            out.get_mut(first)?.new_quote = true;
        }
        "bulletList" | "orderedList" | "taskList" => {
            let (kind, item) = match n.kind.as_str() {
                "bulletList" => (Kind::Bullet, "listItem"),
                "orderedList" => (Kind::Ordered, "listItem"),
                _ => (Kind::Task, "taskItem"),
            };
            if n.content.is_empty() {
                return None;
            }
            for (i, it) in n.content.iter().enumerate() {
                if it.kind != item {
                    return None;
                }
                let (first, rest) = it.content.split_first()?;
                if first.kind != "paragraph" {
                    return None;
                }
                out.push(Block {
                    kind,
                    depth: depth + 1,
                    quote,
                    new_list: i == 0,
                    attrs: it.attrs.clone(),
                    list_attrs: if i == 0 { n.attrs.clone() } else { Attrs::new() },
                    para_attrs: first.attrs.clone(),
                    inline: first.content.clone(),
                    ..Default::default()
                });
                for c in rest {
                    match c.kind.as_str() {
                        "paragraph" => out.push(Block {
                            kind: Kind::Paragraph,
                            depth: depth + 1,
                            quote,
                            cont: true,
                            attrs: c.attrs.clone(),
                            inline: c.content.clone(),
                            ..Default::default()
                        }),
                        "bulletList" | "orderedList" | "taskList" => flat_node(c, depth + 1, quote, out)?,
                        _ => return None,
                    }
                }
            }
        }
        _ => return None,
    }
    Some(())
}

/// A table every cell of which holds one paragraph: the native table
/// edits each cell as a line.
fn table_is_flat(t: &Node) -> bool {
    !t.content.is_empty()
        && t.content.iter().all(|row| {
            row.kind == "tableRow"
                && !row.content.is_empty()
                && row.content.iter().all(|cell| {
                    matches!(cell.kind.as_str(), "tableCell" | "tableHeader")
                        && cell.content.len() == 1
                        && cell.content[0].kind == "paragraph"
                })
        })
}

/// The document's top-level nodes from blocks. Any list of blocks makes
/// a valid document: a depth that jumps is taken as one level deeper, a
/// continuation outside a list as a paragraph.
pub fn build(blocks: &[Block]) -> Vec<Node> {
    let mut i = 0;
    let mut out = Vec::new();
    while i < blocks.len() {
        out.push(build_one(blocks, &mut i, 0));
    }
    out
}

/// The document from blocks.
pub fn build_doc(blocks: &[Block]) -> Node {
    Node::elem("doc", Attrs::new(), build(blocks))
}

/// One node at quote level `q` (outside lists), from `blocks[*i]` on.
fn build_one(blocks: &[Block], i: &mut usize, q: u32) -> Node {
    let b = &blocks[*i];
    if b.quote > q {
        return build_quote(blocks, i, q + 1);
    }
    if b.kind.is_item() {
        return build_list(blocks, i, q, 1);
    }
    *i += 1;
    leaf(b)
}

/// A node from one block that is not a list item.
fn leaf(b: &Block) -> Node {
    let kind = match b.kind {
        Kind::Paragraph => "paragraph",
        Kind::Heading => "heading",
        Kind::Code => "codeBlock",
        Kind::Markdown => "markdown",
        Kind::Rule => "horizontalRule",
        Kind::Image => "image",
        Kind::Attachment => "attachment",
        Kind::Ink => "ink",
        Kind::Sketch => "sketch",
        Kind::Table | Kind::Opaque => {
            return b.node.clone().unwrap_or_else(|| Node::elem("paragraph", Attrs::new(), vec![]));
        }
        Kind::Bullet | Kind::Ordered | Kind::Task => "paragraph",
    };
    let content = if b.kind.has_text() { b.inline.clone() } else { Vec::new() };
    Node::elem(kind, b.attrs.clone(), content)
}

/// A quote at level `q` and everything it holds.
fn build_quote(blocks: &[Block], i: &mut usize, q: u32) -> Node {
    let mut content = Vec::new();
    let start = *i;
    while *i < blocks.len() {
        let b = &blocks[*i];
        // A block outside this quote, or one opening a quote of its own
        // at this level, ends it.
        if b.quote < q || (*i > start && b.new_quote && b.quote == q) {
            break;
        }
        content.push(build_one(blocks, i, q));
    }
    Node::elem("blockquote", Attrs::new(), content)
}

/// The names of a list kind's node and item.
fn list_names(k: Kind) -> (&'static str, &'static str) {
    match k {
        Kind::Ordered => ("orderedList", "listItem"),
        Kind::Task => ("taskList", "taskItem"),
        _ => ("bulletList", "listItem"),
    }
}

/// A list of depth `d` at quote level `q`, starting at the item
/// `blocks[*i]`.
fn build_list(blocks: &[Block], i: &mut usize, q: u32, d: u32) -> Node {
    let first = &blocks[*i];
    let kind = first.kind;
    let (list, item) = list_names(kind);
    let mut items = Vec::new();
    while *i < blocks.len() {
        let b = &blocks[*i];
        let ours = b.quote == q && b.kind == kind && !b.cont && (items.is_empty() || (b.depth <= d && !b.new_list));
        if !ours || (!items.is_empty() && b.depth < d) {
            break;
        }
        *i += 1;
        let mut content = vec![Node::elem("paragraph", b.para_attrs.clone(), b.inline.clone())];
        // What belongs to this item: its further paragraphs and the lists
        // deeper than it.
        while *i < blocks.len() {
            let c = &blocks[*i];
            if c.quote != q || c.depth <= d && !(c.cont && c.depth == d) {
                break;
            }
            if c.cont && c.depth == d || (!c.kind.is_item() && c.depth > d) {
                content.push(Node::elem("paragraph", c.attrs.clone(), c.inline.clone()));
                *i += 1;
            } else {
                content.push(build_list(blocks, i, q, d + 1));
            }
        }
        items.push(Node::elem(item, b.attrs.clone(), content));
    }
    Node::elem(list, first.list_attrs.clone(), items)
}

/// What changed between two lists of blocks: `remove` blocks at `at`
/// gave way to `insert`. The common start and end are left out, so an
/// edit in one line is one block replaced.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Splice {
    /// Where the change starts.
    pub at: usize,
    /// How many blocks were taken away there.
    pub remove: usize,
    /// The blocks put in their place.
    pub insert: Vec<Block>,
}

impl Splice {
    /// Nothing changed.
    pub fn is_empty(&self) -> bool {
        self.remove == 0 && self.insert.is_empty()
    }
}

/// The splice from `old` to `new`.
pub fn diff(old: &[Block], new: &[Block]) -> Splice {
    let mut head = 0;
    while head < old.len() && head < new.len() && old[head] == new[head] {
        head += 1;
    }
    let mut tail = 0;
    while tail < old.len() - head && tail < new.len() - head && old[old.len() - 1 - tail] == new[new.len() - 1 - tail] {
        tail += 1;
    }
    Splice { at: head, remove: old.len() - head - tail, insert: new[head..new.len() - tail].to_vec() }
}
