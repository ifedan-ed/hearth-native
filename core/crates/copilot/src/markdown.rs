//! An answer's Markdown as blocks the apps draw natively (SwiftUI's and
//! Compose's own text), parsed once here for both.
//!
//! Each block is a paragraph, a heading, a list item (its marker and
//! depth), a quote's line, a code block, a rule or a table; its text is
//! spans with their styles, links and citations. A citation mark ("[2]")
//! outside code becomes a span of its own carrying the source's number,
//! which the apps draw as a small chip that opens the source. Raw HTML is
//! shown as the text it is, never run.

use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};

/// A run of text with one style.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Span {
    /// The text.
    pub text: String,
    /// Strong.
    pub bold: bool,
    /// Emphasis.
    pub italic: bool,
    /// Inline code.
    pub code: bool,
    /// Struck through.
    pub strike: bool,
    /// A link's address (empty: none).
    pub link: String,
    /// A citation: the source's number as shown (0: not a citation).
    pub cite: u32,
}

impl Span {
    fn same_style(&self, o: &Span) -> bool {
        self.bold == o.bold
            && self.italic == o.italic
            && self.code == o.code
            && self.strike == o.strike
            && self.link == o.link
            && self.cite == o.cite
    }
}

/// What a block is.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum BlockKind {
    /// A paragraph.
    #[default]
    Paragraph,
    /// A heading, level 1 to 6.
    Heading(u8),
    /// A list item: its number when the list is ordered, and its checkbox
    /// when it is a task.
    Item {
        /// The item's number in an ordered list.
        number: Option<u64>,
        /// A task's box: ticked or not.
        checked: Option<bool>,
    },
    /// A code block, with its language (may be empty).
    Code(String),
    /// A thematic break.
    Rule,
    /// A table (its rows in [`Block::rows`]).
    Table,
}

/// A table's row: its cells, each the spans of its text.
pub type Row = Vec<Vec<Span>>;

/// One block of an answer.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Block {
    /// What it is.
    pub kind: BlockKind,
    /// Its text (a code block's text is one span).
    pub spans: Vec<Span>,
    /// How deep in lists it sits (0: not in a list; an item of a top
    /// list is 1, a paragraph under it too).
    pub depth: u8,
    /// Inside a quote.
    pub quote: bool,
    /// A table's rows, the header first: each row's cells, each cell's spans.
    pub rows: Vec<Row>,
}

/// Parses `text` into blocks; citation marks whose number is 1 to
/// `sources` become citation spans.
pub fn blocks(text: &str, sources: u32) -> Vec<Block> {
    let mut b = Builder::default();
    let opts = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    for ev in Parser::new_ext(text, opts) {
        b.event(ev);
    }
    b.flush();
    for block in &mut b.out {
        block.spans = cites(std::mem::take(&mut block.spans), sources);
        for row in &mut block.rows {
            for cell in row.iter_mut() {
                *cell = cites(std::mem::take(cell), sources);
            }
        }
    }
    b.out
}

/// The parser's events folded into blocks.
#[derive(Default)]
struct Builder {
    out: Vec<Block>,
    /// The block being filled.
    cur: Option<Block>,
    /// Each open list's next number (none: a bulleted list).
    lists: Vec<Option<u64>>,
    /// An item started whose first block has not come yet: its number.
    item: Option<Option<u64>>,
    quote: u32,
    bold: u32,
    italic: u32,
    strike: u32,
    link: Vec<String>,
    /// The table being read: its rows, and the row being filled.
    table: Option<(Vec<Row>, Row)>,
    in_code: bool,
}

impl Builder {
    fn depth(&self) -> u8 {
        self.lists.len().min(u8::MAX as usize) as u8
    }

    /// Starts a block of `kind`; inside an item that has none yet, the
    /// item's own block.
    fn start(&mut self, kind: BlockKind) {
        self.flush();
        let kind = match (self.item.take(), kind) {
            (Some(number), BlockKind::Paragraph) => BlockKind::Item { number, checked: None },
            (_, k) => k,
        };
        self.cur = Some(Block { kind, depth: self.depth(), quote: self.quote > 0, ..Default::default() });
    }

    /// Ends the block being filled.
    fn flush(&mut self) {
        if let Some(mut b) = self.cur.take() {
            if let BlockKind::Code(_) = b.kind
                && let Some(s) = b.spans.first_mut()
            {
                s.text.truncate(s.text.trim_end_matches('\n').len());
            }
            let empty = b.spans.iter().all(|s| s.text.is_empty()) && b.rows.is_empty();
            if !empty || matches!(b.kind, BlockKind::Rule | BlockKind::Item { .. }) {
                self.out.push(b);
            }
        }
    }

    /// Text in the current style, into the table's cell or the block.
    fn text(&mut self, text: &str, code: bool) {
        let span = Span {
            text: text.to_string(),
            bold: self.bold > 0,
            italic: self.italic > 0,
            code,
            strike: self.strike > 0,
            link: self.link.last().cloned().unwrap_or_default(),
            cite: 0,
        };
        if let Some((_, row)) = &mut self.table {
            if let Some(cell) = row.last_mut() {
                push(cell, span);
            }
            return;
        }
        // Text straight in an item (a tight list) or after a nested
        // block: the item's block, or a paragraph.
        if self.cur.is_none() || self.item.is_some() {
            self.start(BlockKind::Paragraph);
        }
        if let Some(b) = &mut self.cur {
            push(&mut b.spans, span);
        }
    }

    fn event(&mut self, ev: Event<'_>) {
        match ev {
            Event::Start(tag) => self.open(tag),
            Event::End(tag) => self.close(tag),
            Event::Text(t) => {
                let code = self.in_code;
                self.text(&t, code);
            }
            Event::Code(t) => self.text(&t, true),
            Event::Html(t) | Event::InlineHtml(t) => self.text(&t, false),
            Event::InlineMath(t) | Event::DisplayMath(t) => self.text(&t, true),
            Event::SoftBreak => self.text(" ", false),
            Event::HardBreak => self.text("\n", false),
            Event::Rule => {
                self.start(BlockKind::Rule);
                self.flush();
            }
            Event::TaskListMarker(on) => {
                if self.cur.is_none() || self.item.is_some() {
                    self.start(BlockKind::Paragraph);
                }
                if let Some(Block { kind: BlockKind::Item { checked, .. }, .. }) = &mut self.cur {
                    *checked = Some(on);
                }
            }
            Event::FootnoteReference(t) => self.text(&format!("[^{t}]"), false),
        }
    }

    fn open(&mut self, tag: Tag<'_>) {
        match tag {
            Tag::Paragraph => self.start(BlockKind::Paragraph),
            Tag::Heading { level, .. } => self.start(BlockKind::Heading(level as u8)),
            Tag::BlockQuote(_) => {
                self.flush();
                self.quote += 1;
            }
            Tag::CodeBlock(kind) => {
                let lang = match kind {
                    CodeBlockKind::Fenced(l) => l.split_whitespace().next().unwrap_or("").to_string(),
                    CodeBlockKind::Indented => String::new(),
                };
                self.item = None;
                self.start(BlockKind::Code(lang));
                self.in_code = true;
            }
            Tag::List(first) => {
                self.flush();
                self.item = None;
                self.lists.push(first);
            }
            Tag::Item => {
                self.flush();
                let number = self.lists.last_mut().and_then(|n| {
                    let now = *n;
                    if let Some(v) = n {
                        *v += 1;
                    }
                    now
                });
                self.item = Some(number);
            }
            Tag::Table(_) => {
                self.flush();
                self.table = Some((Vec::new(), Vec::new()));
            }
            Tag::TableHead | Tag::TableRow => {
                if let Some((_, row)) = &mut self.table {
                    row.clear();
                }
            }
            Tag::TableCell => {
                if let Some((_, row)) = &mut self.table {
                    row.push(Vec::new());
                }
            }
            Tag::Emphasis => self.italic += 1,
            Tag::Strong => self.bold += 1,
            Tag::Strikethrough => self.strike += 1,
            Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. } => self.link.push(dest_url.to_string()),
            _ => {}
        }
    }

    fn close(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph | TagEnd::Heading(_) => self.flush(),
            TagEnd::CodeBlock => {
                self.in_code = false;
                self.flush();
            }
            TagEnd::BlockQuote(_) => {
                self.flush();
                self.quote = self.quote.saturating_sub(1);
            }
            TagEnd::Item => {
                // An item with nothing in it still shows its marker.
                if self.item.is_some() {
                    self.start(BlockKind::Paragraph);
                }
                self.flush();
            }
            TagEnd::List(_) => {
                self.flush();
                self.lists.pop();
            }
            TagEnd::TableHead | TagEnd::TableRow => {
                if let Some((rows, row)) = &mut self.table {
                    rows.push(std::mem::take(row));
                }
            }
            TagEnd::Table => {
                if let Some((rows, _)) = self.table.take() {
                    self.out.push(Block {
                        kind: BlockKind::Table,
                        depth: self.depth(),
                        quote: self.quote > 0,
                        rows,
                        ..Default::default()
                    });
                }
            }
            TagEnd::Emphasis => self.italic = self.italic.saturating_sub(1),
            TagEnd::Strong => self.bold = self.bold.saturating_sub(1),
            TagEnd::Strikethrough => self.strike = self.strike.saturating_sub(1),
            TagEnd::Link | TagEnd::Image => {
                self.link.pop();
            }
            _ => {}
        }
    }
}

/// Adds a span, joined to the last one when they look the same (the
/// parser splits text at brackets: "[", "2", "]").
fn push(spans: &mut Vec<Span>, s: Span) {
    match spans.last_mut() {
        Some(last) if last.same_style(&s) => last.text.push_str(&s.text),
        _ => spans.push(s),
    }
}

/// Spans with their citation marks ("[2]", "[1, 3]") split out as
/// citation spans, one per number, for numbers 1 to `sources`.
fn cites(spans: Vec<Span>, sources: u32) -> Vec<Span> {
    if sources == 0 {
        return spans;
    }
    let mut out = Vec::new();
    for s in spans {
        if s.code || !s.link.is_empty() || !s.text.contains('[') {
            out.push(s);
            continue;
        }
        let mut rest = s.text.as_str();
        while let Some(open) = rest.find('[') {
            let Some(close) = rest[open..].find(']').map(|c| open + c) else { break };
            let inner = &rest[open + 1..close];
            let nums: Option<Vec<u32>> = inner.split(',').map(|p| p.trim().parse::<u32>().ok()).collect();
            match nums {
                Some(nums) if !nums.is_empty() && nums.iter().all(|n| (1..=sources).contains(n)) => {
                    let before = rest[..open].trim_end_matches([' ', '\t']);
                    if !before.is_empty() {
                        out.push(Span { text: before.to_string(), ..s.clone() });
                    }
                    for n in nums {
                        out.push(Span { text: n.to_string(), cite: n, ..s.clone() });
                    }
                    rest = &rest[close + 1..];
                }
                _ => {
                    out.push(Span { text: rest[..=open].to_string(), ..s.clone() });
                    rest = &rest[open + 1..];
                }
            }
        }
        if !rest.is_empty() {
            out.push(Span { text: rest.to_string(), ..s.clone() });
        }
    }
    // Pieces of plain text side by side, joined again.
    let mut joined: Vec<Span> = Vec::with_capacity(out.len());
    for s in out {
        if s.cite == 0 {
            push(&mut joined, s);
        } else {
            joined.push(s);
        }
    }
    joined
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(spans: &[Span]) -> String {
        spans.iter().map(|s| if s.cite > 0 { format!("<{}>", s.cite) } else { s.text.clone() }).collect()
    }

    #[test]
    fn a_list_with_bold_and_a_citation() {
        let b =
            blocks("From your garden plan [1]:\n\n- **Tomatoes:** south bed, in **April**\n- Beans along the fence", 1);
        assert_eq!(b.len(), 3);
        assert_eq!(plain(&b[0].spans), "From your garden plan<1>:");
        assert_eq!(b[1].kind, BlockKind::Item { number: None, checked: None });
        assert_eq!(b[1].depth, 1);
        assert!(b[1].spans[0].bold && b[1].spans[0].text == "Tomatoes:");
        assert_eq!(plain(&b[1].spans), "Tomatoes: south bed, in April");
        assert_eq!(plain(&b[2].spans), "Beans along the fence");
    }

    #[test]
    fn numbers_headings_code_rules_quotes_and_tasks() {
        let b = blocks(
            "## Steps\n\n1. One\n2. Two\n   - inner\n\n---\n\n> Said\n\n```rust\nfn a() {}\n```\n\n- [x] done",
            0,
        );
        let kinds: Vec<_> = b.iter().map(|x| (x.kind.clone(), x.depth, x.quote)).collect();
        assert_eq!(
            kinds,
            vec![
                (BlockKind::Heading(2), 0, false),
                (BlockKind::Item { number: Some(1), checked: None }, 1, false),
                (BlockKind::Item { number: Some(2), checked: None }, 1, false),
                (BlockKind::Item { number: None, checked: None }, 2, false),
                (BlockKind::Rule, 0, false),
                (BlockKind::Paragraph, 0, true),
                (BlockKind::Code("rust".into()), 0, false),
                (BlockKind::Item { number: None, checked: Some(true) }, 1, false),
            ]
        );
        assert_eq!(b[6].spans[0].text, "fn a() {}");
        assert_eq!(plain(&b[7].spans), "done");
    }

    #[test]
    fn tables_links_and_code_keep_their_brackets() {
        let b = blocks("| a | b |\n| - | - |\n| [2] | `x[1]` |\n\nSee [the blog](https://x.test) [1, 2].", 2);
        assert_eq!(b[0].kind, BlockKind::Table);
        assert_eq!(b[0].rows.len(), 2);
        assert_eq!(b[0].rows[1][0][0].cite, 2);
        assert_eq!(b[0].rows[1][1][0].text, "x[1]");
        assert_eq!(plain(&b[1].spans), "See the blog<1><2>.");
        assert_eq!(b[1].spans[1].link, "https://x.test");
    }

    #[test]
    fn numbers_that_are_no_sources_stay_text() {
        let b = blocks("The array a[0] has [12] items [1].", 1);
        assert_eq!(plain(&b[0].spans), "The array a[0] has [12] items<1>.");
    }
}
