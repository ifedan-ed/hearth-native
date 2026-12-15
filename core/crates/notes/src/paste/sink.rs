//! Where both readers of the clipboard (Markdown, HTML) put what they
//! read: block by block, with the lists and quotes they are in, as the
//! flat blocks the editors hold (blocks.rs).
//!
//! The flat list cannot hold everything a document can (code inside a
//! list item, a quote inside one): such a block is put in the nearest
//! form the list has, never dropped. Code, a table, a rule or Markdown
//! source inside an item ends the list there and the list goes on after
//! it (a numbered list at the number it had reached); a quote inside an
//! item gives its paragraphs to the item.

use crate::blocks::{Block, Kind, build_doc, flatten};
use crate::doc::{Attrs, Mark, Node};
use serde_json::Value;

/// A table's rows as its readers hand them over: each cell a header or
/// not, with its line.
pub(crate) type Rows = Vec<Vec<(bool, Vec<Node>)>>;

/// One open list.
struct List {
    /// Bulleted, numbered or a checklist.
    kind: Kind,
    /// A numbered list's next number.
    next: u64,
    /// The next item starts a list node of its own (the list's first
    /// item, or the first after a block that ended the list).
    fresh: bool,
    /// The open item has its own block already.
    item_has_block: bool,
    /// The open item's tick, when it has a box.
    checked: Option<bool>,
    /// Where this list's items' blocks are in `out`.
    items: Vec<usize>,
    /// An item of this list had a box: the list is a checklist.
    any_task: bool,
}

/// The blocks read so far, and where the reader is.
#[derive(Default)]
pub(crate) struct Sink {
    out: Vec<Block>,
    lists: Vec<List>,
    /// How many quotes hold the next block.
    quote: u32,
    /// For each open quote: whether it counts (one opened inside a list
    /// does not: the flat list has no quote there).
    quotes: Vec<bool>,
}

impl Sink {
    /// Inside a list's item.
    #[cfg(feature = "standin")]
    pub(crate) fn in_list(&self) -> bool {
        !self.lists.is_empty()
    }

    /// Inside a numbered list's item.
    #[cfg(feature = "standin")]
    pub(crate) fn in_numbered_list(&self) -> bool {
        self.lists.last().is_some_and(|l| l.kind == Kind::Ordered)
    }

    /// How many blocks were read so far.
    pub(crate) fn len(&self) -> usize {
        self.out.len()
    }

    /// Nothing was read.
    pub(crate) fn is_empty(&self) -> bool {
        self.out.is_empty()
    }

    /// Empty paragraphs at the two ends go (the blank lines programs put
    /// around what was copied).
    pub(crate) fn trim_empty(&mut self) {
        let blank = |b: &Block| b.kind == Kind::Paragraph && b.inline.is_empty() && b.depth == 0;
        while self.out.last().is_some_and(blank) {
            self.out.pop();
        }
        let lead = self.out.iter().take_while(|b| blank(b)).count();
        self.out.drain(..lead);
    }

    /// Every block is a plain paragraph of unmarked text: the source
    /// said nothing about formatting.
    pub(crate) fn is_plain(&self) -> bool {
        self.out.iter().all(|b| {
            b.kind == Kind::Paragraph
                && b.depth == 0
                && b.quote == 0
                && b.inline.iter().all(|n| n.marks.is_empty() && matches!(n.kind.as_str(), "text" | "hardBreak"))
        })
    }

    /// A list starts: `kind` is Bullet, Ordered (with its first number)
    /// or Task.
    pub(crate) fn open_list(&mut self, kind: Kind, start: Option<u64>) {
        // A list straight inside an item with no words: the item first,
        // so the list has something to hang under.
        self.item_block_if_none();
        self.lists.push(List {
            kind,
            next: start.unwrap_or(1),
            fresh: true,
            item_has_block: true,
            checked: None,
            items: Vec::new(),
            any_task: kind == Kind::Task,
        });
    }

    /// The list ends. A bulleted list any item of which had a box is a
    /// checklist (its other items unticked), as Hearth reads Markdown.
    pub(crate) fn close_list(&mut self) {
        let Some(list) = self.lists.pop() else { return };
        if list.any_task && list.kind != Kind::Ordered {
            for i in list.items {
                let b = &mut self.out[i];
                b.kind = Kind::Task;
                b.attrs.entry("checked".into()).or_insert(Value::Bool(false));
            }
        }
    }

    /// An item starts.
    pub(crate) fn open_item(&mut self, checked: Option<bool>) {
        if let Some(l) = self.lists.last_mut() {
            l.item_has_block = false;
            l.checked = checked;
            l.any_task |= checked.is_some();
        }
    }

    /// The open item has a box, ticked or not (Markdown says so after
    /// the item started).
    pub(crate) fn mark_task(&mut self, checked: bool) {
        let Some(l) = self.lists.last_mut() else { return };
        l.checked = Some(checked);
        l.any_task = true;
        if l.item_has_block
            && let Some(&i) = l.items.last()
        {
            self.out[i].attrs.insert("checked".into(), Value::Bool(checked));
        }
    }

    /// The item ends; one with nothing in it is an empty item.
    pub(crate) fn close_item(&mut self) {
        self.item_block_if_none();
        if let Some(l) = self.lists.last_mut() {
            l.next += 1;
            l.item_has_block = true;
            l.checked = None;
        }
    }

    /// A quote starts.
    pub(crate) fn open_quote(&mut self) {
        let counts = self.lists.is_empty();
        self.quotes.push(counts);
        if counts {
            self.quote += 1;
        }
    }

    /// The quote ends.
    pub(crate) fn close_quote(&mut self) {
        if self.quotes.pop() == Some(true) {
            self.quote -= 1;
        }
    }

    /// A paragraph.
    pub(crate) fn paragraph(&mut self, inline: Vec<Node>) {
        self.text(Kind::Paragraph, Attrs::new(), inline);
    }

    /// A heading of `level` (1 to 6).
    pub(crate) fn heading(&mut self, level: u8, inline: Vec<Node>) {
        let mut attrs = Attrs::new();
        attrs.insert("level".into(), Value::from(level.clamp(1, 6)));
        self.text(Kind::Heading, attrs, inline);
    }

    /// Code in `language` (empty: none).
    pub(crate) fn code(&mut self, language: &str, code: &str) {
        let mut attrs = Attrs::new();
        if !language.is_empty() {
            attrs.insert("language".into(), Value::String(language.into()));
        }
        let inline = if code.is_empty() { Vec::new() } else { vec![Node::text(code, Vec::new())] };
        self.text(Kind::Code, attrs, inline);
    }

    /// Markdown the editor does not model, kept as its source.
    pub(crate) fn markdown(&mut self, source: &str) {
        self.text(Kind::Markdown, Attrs::new(), vec![Node::text(source, Vec::new())]);
    }

    /// A line across.
    pub(crate) fn rule(&mut self) {
        self.leave_lists();
        self.out.push(Block { kind: Kind::Rule, quote: self.quote, ..Default::default() });
    }

    /// A table: rows of cells (header or not, with the cell's line).
    pub(crate) fn table(&mut self, rows: Rows) {
        let width = rows.iter().map(Vec::len).max().unwrap_or(0);
        if width == 0 {
            return;
        }
        let cell = |header: bool, inline: Vec<Node>| {
            let mut attrs = Attrs::new();
            attrs.insert("colspan".into(), Value::from(1));
            attrs.insert("rowspan".into(), Value::from(1));
            let kind = if header { "tableHeader" } else { "tableCell" };
            Node::elem(kind, attrs, vec![Node::elem("paragraph", Attrs::new(), inline)])
        };
        let rows = rows
            .into_iter()
            .map(|mut row| {
                // Every row as wide as the widest: the editors' table is a grid.
                let header = row.first().is_some_and(|c| c.0);
                row.resize(width, (header, Vec::new()));
                Node::elem("tableRow", Attrs::new(), row.into_iter().map(|(h, inline)| cell(h, inline)).collect())
            })
            .collect();
        self.leave_lists();
        self.out.push(Block {
            kind: Kind::Table,
            quote: self.quote,
            node: Some(Node::elem("table", Attrs::new(), rows)),
            ..Default::default()
        });
    }

    /// A block of text, where the reader is: an item's own line, a
    /// further paragraph of the item, or a block outside lists.
    fn text(&mut self, kind: Kind, attrs: Attrs, inline: Vec<Node>) {
        let depth = self.lists.len() as u32;
        // In an item only its words fit: a heading there is the item's line.
        let wordy = matches!(kind, Kind::Paragraph | Kind::Heading);
        match self.lists.last_mut() {
            Some(l) if wordy && !l.item_has_block => self.item_block(inline),
            Some(_) if wordy => self.out.push(Block {
                kind: Kind::Paragraph,
                depth,
                cont: true,
                quote: self.quote,
                inline,
                ..Default::default()
            }),
            Some(_) => {
                self.leave_lists();
                self.out.push(Block { kind, quote: self.quote, attrs, inline, ..Default::default() });
            }
            None => self.out.push(Block { kind, quote: self.quote, attrs, inline, ..Default::default() }),
        }
    }

    /// The open item's own block, with `inline` as its line.
    fn item_block(&mut self, inline: Vec<Node>) {
        let depth = self.lists.len() as u32;
        let quote = self.quote;
        let Some(l) = self.lists.last_mut() else { return };
        let mut attrs = Attrs::new();
        if let Some(c) = l.checked {
            attrs.insert("checked".into(), Value::Bool(c));
        }
        let mut list_attrs = Attrs::new();
        if l.fresh && l.kind == Kind::Ordered {
            list_attrs.insert("start".into(), Value::from(l.next));
        }
        l.items.push(self.out.len());
        self.out.push(Block {
            kind: l.kind,
            depth,
            quote,
            new_list: l.fresh,
            attrs,
            list_attrs,
            inline,
            ..Default::default()
        });
        l.fresh = false;
        l.item_has_block = true;
    }

    /// An empty line for the open item, when it has none yet.
    fn item_block_if_none(&mut self) {
        if self.lists.last().is_some_and(|l| !l.item_has_block) {
            self.item_block(Vec::new());
        }
    }

    /// A block the lists cannot hold comes next: every open list goes on
    /// after it as a list of its own (a numbered one at the number its
    /// next item has), and the open item has had its turn.
    fn leave_lists(&mut self) {
        for l in &mut self.lists {
            l.fresh = true;
            l.item_has_block = true;
        }
    }

    /// The document these blocks make, in its sorted form.
    pub(crate) fn doc(self) -> Node {
        build_doc(&self.out).normalized()
    }

    /// The blocks as the editors hold them: built into the document and
    /// flattened again, so they are exactly what the page will hold.
    pub(crate) fn blocks(self) -> Vec<Block> {
        flatten(&self.doc())
    }
}

/// A mark with no attributes.
pub(crate) fn mark(kind: &str) -> Mark {
    Mark { kind: kind.into(), attrs: Default::default() }
}

/// A link's mark.
pub(crate) fn link(href: &str) -> Mark {
    let mut m = mark("link");
    m.attrs.insert("href".into(), href.into());
    m
}
