//! A message's Markdown as blocks the apps draw with their own text views
//! (SwiftUI's, Compose's), read once here so both draw the same message
//! the same way, and the way the web does (Hearth's
//! docs/talk-markdown.md, which has every rule; the web's
//! web/src/screens/talk/md).
//!
//! What is stored is what was typed; this only reads it. CommonMark with
//! GitHub's tables, strikethrough and task lists, set up for a chat:
//!
//! - a line break typed is a line break drawn;
//! - raw HTML is never read: its characters are words, and the marks
//!   around and inside it still count;
//! - a bare address is a link by Talk's own rule ([`crate::links`]), and
//!   no mark is read inside it;
//! - a link opens only `http`, `https`, `mailto` or a path inside Hearth;
//!   anything else is its words;
//! - a picture is a link with its words (nothing a sender names is ever
//!   fetched), a link to `#part` is words;
//! - a heading is only `#`: a line of `=` or `-` under words is not one;
//! - no link definitions, so no reference links.
//!
//! The reader is pulldown-cmark (the one the Copilot's answers are read
//! by). It cannot switch HTML blocks, Setext headings or link
//! definitions off, so [`defuse`] takes those three out of the text
//! before it is read (a backslash before the sign that would start one),
//! and bare addresses are replaced by stand-ins ([`Bare`]) that come back
//! as links, whole, after the marks are read.
//!
//! A message with no sign of Markdown ([`has_marks`], the web's rule) is
//! not read at all: it is one paragraph, its line breaks and blank lines
//! as typed, its addresses links.

use crate::links::{self, Link};
use pulldown_cmark::{Alignment, CodeBlockKind, Event, LinkType, Options, Parser, Tag, TagEnd};

/// Quotes and lists deeper than this are drawn at this depth.
pub const DEEPEST: u8 = 32;

/// A run of text with one style.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Span {
    /// The text; a line break in it is a line break drawn.
    pub text: String,
    /// Strong.
    pub bold: bool,
    /// Emphasis.
    pub italic: bool,
    /// Inline code: its characters as typed.
    pub code: bool,
    /// Struck through.
    pub strike: bool,
    /// What the run links to; None for words.
    pub link: Option<Link>,
}

impl Span {
    fn same_style(&self, o: &Span) -> bool {
        self.bold == o.bold
            && self.italic == o.italic
            && self.code == o.code
            && self.strike == o.strike
            && self.link == o.link
    }
}

/// How a table's column is aligned (`:--`, `:-:`, `--:`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Align {
    /// Not said: the text's own start.
    #[default]
    None,
    /// To the start.
    Left,
    /// Centred.
    Center,
    /// To the end.
    Right,
}

/// What a block is.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum BlockKind {
    /// A paragraph.
    #[default]
    Paragraph,
    /// A heading, level 1 to 6.
    Heading(u8),
    /// A list item's first block: its number when the list is ordered,
    /// and its box when it is a task.
    Item {
        /// The item's number in an ordered list.
        number: Option<u64>,
        /// A task's box: ticked or not.
        checked: Option<bool>,
    },
    /// A code block: its text as typed, in one span.
    Code,
    /// A rule.
    Rule,
    /// A table (its rows in [`Block::rows`], the header first).
    Table,
}

/// A table's row: its cells, each the spans of its text.
pub type Row = Vec<Vec<Span>>;

/// One block of a message.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Block {
    /// What it is.
    pub kind: BlockKind,
    /// Its text.
    pub spans: Vec<Span>,
    /// How deep in lists it sits (0: not in a list; a top list's item is
    /// 1, a paragraph under it too), at most [`DEEPEST`].
    pub depth: u8,
    /// How many quotes it is inside, at most [`DEEPEST`].
    pub quote: u8,
    /// A table's rows.
    pub rows: Vec<Row>,
    /// A table's columns' alignment.
    pub aligns: Vec<Align>,
}

/// Whether `text` may hold Markdown, so that the reader reads it: any
/// sign that can start a mark (the web's `hasMarks`, text.tsx). Words
/// without them are drawn the same either way.
pub fn has_marks(text: &str) -> bool {
    if text.contains(['*', '_', '~', '`', '|', '\\']) || text.contains("](") {
        return true;
    }
    let b = text.as_bytes();
    for (i, c) in b.iter().enumerate() {
        match c {
            // "<" and characters with no space up to ">".
            b'<' => {
                let mut run = b[i + 1..].iter().take_while(|c| !c.is_ascii_whitespace());
                if run.next().is_some() && run.any(|c| *c == b'>') {
                    return true;
                }
            }
            // A character reference: "&name;", "&#169;".
            b'&' => {
                let n =
                    b[i + 1..].iter().take_while(|c| c.is_ascii_alphanumeric() || **c == b'#' || **c == b'_').count();
                if n > 0 && b.get(i + 1 + n) == Some(&b';') {
                    return true;
                }
            }
            _ => {}
        }
    }
    text.split('\n').any(|line| {
        if line.starts_with('\t') || line.starts_with("    ") {
            return true;
        }
        let l = line.trim_start().as_bytes();
        let blank = |i: usize| l.get(i).is_none_or(u8::is_ascii_whitespace);
        let hashes = l.iter().take_while(|c| **c == b'#').count();
        let digits = l.iter().take_while(|c| c.is_ascii_digit()).count();
        matches!(l.first(), Some(b'-' | b'+' | b'>'))
            || (hashes > 0 && blank(hashes))
            || (digits > 0 && matches!(l.get(digits), Some(b'.' | b')')) && blank(digits + 1))
    })
}

/// `text` as the blocks to draw.
pub fn blocks(text: &str) -> Vec<Block> {
    if text.is_empty() {
        return Vec::new();
    }
    if !has_marks(text) {
        // No reader: the words as typed, their addresses links.
        let spans =
            links::parts(text).into_iter().map(|p| Span { text: p.text, link: p.link, ..Default::default() }).collect();
        return vec![Block { spans, ..Default::default() }];
    }
    let (source, bare) = set_links_aside(text);
    let source = defuse(&source);
    let mut b = Builder { bare, ..Default::default() };
    let opts = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    for ev in Parser::new_ext(&source, opts) {
        b.event(ev);
    }
    b.flush();
    b.out
}

// ---- Bare addresses ----

/// A bare address taken out of the text before the marks are read.
#[derive(Debug, Clone)]
struct Bare {
    /// As it was typed.
    written: String,
    /// What it opens.
    link: Link,
}

/// The first stand-in: a private-use character of plane 15, which no one
/// types (the Apple logo and icon fonts live in the first block).
const STAND_IN: u32 = 0xF0000;
/// How many stand-ins there are (the plane's private-use characters).
const STAND_INS: usize = 0xFFFE;

/// The place in the bare addresses that `c` stands for.
fn stands_for(c: char) -> Option<usize> {
    (c as u32).checked_sub(STAND_IN).map(|i| i as usize).filter(|i| *i < STAND_INS)
}

/// `text` with each bare address replaced by a stand-in, and the
/// addresses. The reader then reads no mark inside an address
/// (`https://example.org/__init__/` is whole), and a stand-in found in a
/// link's own words, in code or in an address comes back as it was typed.
/// An address in angle brackets is the reader's own autolink, left as it
/// is, and an address ends where a written link's words do (`](`), so the
/// words and the address of `[see https://a.example](https://b.example)`
/// are two. A text that already holds a stand-in's character keeps its bare
/// addresses as words.
fn set_links_aside(text: &str) -> (String, Vec<Bare>) {
    if text.chars().any(|c| stands_for(c).is_some()) {
        return (text.to_owned(), Vec::new());
    }
    let mut out = String::with_capacity(text.len());
    let mut bare = Vec::new();
    let mut from = 0;
    for (range, link) in links::spots_in_markdown(text) {
        let angled = text[..range.start].ends_with('<');
        let Some(stand_in) = char::from_u32(STAND_IN + bare.len() as u32).filter(|_| !angled && bare.len() < STAND_INS)
        else {
            continue;
        };
        out.push_str(&text[from..range.start]);
        out.push(stand_in);
        bare.push(Bare { written: text[range.clone()].to_owned(), link });
        from = range.end;
    }
    out.push_str(&text[from..]);
    (out, bare)
}

// ---- What the reader cannot switch off ----

/// `source` with a backslash before each sign that would start what a
/// chat does not read: an HTML block (`<div>` at a line's start, which
/// would swallow the marks after it), a link definition (`[1]: address`,
/// which would vanish) and a Setext heading's underline (`===` or `--`
/// under words). Three or more dashes under words become the rule they
/// are everywhere else, by a blank line before them. Fenced and indented
/// code is left as typed.
fn defuse(source: &str) -> String {
    let mut out = String::with_capacity(source.len() + 16);
    // The open fence: its mark and length.
    let mut fence: Option<(u8, usize)> = None;
    // The line before could be a paragraph's (an underline needs one).
    let mut under_words = false;
    for (n, line) in source.split('\n').enumerate() {
        if n > 0 {
            out.push('\n');
        }
        let start = content_start(line);
        let content = start.as_ref().map_or("", |s| &line[s.at..]);
        if let Some((mark, len)) = fence {
            let run = content.bytes().take_while(|c| *c == mark).count();
            if run >= len && content[run..].trim().is_empty() {
                fence = None;
            }
            out.push_str(line);
            under_words = false;
            continue;
        }
        let Some(start) = start else {
            // Indented code, or a paragraph's line that runs on.
            out.push_str(line);
            under_words = !line.trim().is_empty();
            continue;
        };
        if let Some(opened) = fence_opening(content) {
            fence = Some(opened);
            out.push_str(line);
            under_words = false;
            continue;
        }
        let c = content.as_bytes();
        let underline = content.trim_end();
        let all = |mark: u8| !underline.is_empty() && underline.bytes().all(|c| c == mark);
        let html = c.first() == Some(&b'<')
            && c.get(1).is_some_and(|c| c.is_ascii_alphabetic() || matches!(c, b'/' | b'!' | b'?'))
            && !is_autolink(content);
        let definition = c.first() == Some(&b'[')
            && content[1..].find(']').is_some_and(|close| close > 0 && content[1 + close + 1..].starts_with(':'));
        let setext = under_words && !start.in_item && (all(b'=') || (all(b'-') && underline.len() < 3));
        if under_words && !start.in_item && all(b'-') && underline.len() >= 3 {
            // A rule, not a heading: a blank line (inside the same quote)
            // parts it from the words above.
            out.push_str(line[..start.at].trim_end());
            out.push('\n');
        }
        out.push_str(&line[..start.at]);
        if html || definition || setext {
            out.push('\\');
        }
        out.push_str(content);
        under_words = !content.trim().is_empty();
    }
    out
}

/// Where a line's own content starts.
struct ContentStart {
    /// The byte after the indentation, the quote marks and a list's mark.
    at: usize,
    /// A list's mark stands before it.
    in_item: bool,
}

/// Where `line`'s content starts, after up to three spaces, any quote
/// marks and one list mark; None when it is indented as code (four
/// spaces or a tab).
fn content_start(line: &str) -> Option<ContentStart> {
    let b = line.as_bytes();
    // Up to three spaces; a fourth, or a tab, is code's indentation.
    let indent = |from: usize| -> Option<usize> {
        let n = b[from..].iter().take_while(|c| **c == b' ').count();
        (n < 4 && b.get(from + n) != Some(&b'\t')).then_some(from + n)
    };
    let mut at = indent(0)?;
    while b.get(at) == Some(&b'>') {
        at += 1;
        if b.get(at) == Some(&b' ') {
            at += 1;
        }
        at = indent(at)?;
    }
    let digits = b[at..].iter().take_while(|c| c.is_ascii_digit()).count();
    let mark = match b.get(at) {
        Some(b'-' | b'+' | b'*') => Some(1),
        Some(_) if (1..=9).contains(&digits) && matches!(b.get(at + digits), Some(b'.' | b')')) => Some(digits + 1),
        _ => None,
    };
    if let Some(len) = mark
        && b.get(at + len) == Some(&b' ')
    {
        // The mark's own space, then the item's indentation.
        return indent(at + len + 1).map(|at| ContentStart { at, in_item: true });
    }
    Some(ContentStart { at, in_item: false })
}

/// The fence `content` opens: three or more backticks or tildes (a
/// backtick fence's words after it hold no backtick, as CommonMark).
fn fence_opening(content: &str) -> Option<(u8, usize)> {
    let mark = *content.as_bytes().first()?;
    if mark != b'`' && mark != b'~' {
        return None;
    }
    let run = content.bytes().take_while(|c| *c == mark).count();
    (run >= 3 && !(mark == b'`' && content[run..].contains('`'))).then_some((mark, run))
}

/// Whether `content` starts with an address in angle brackets
/// (`<https://address>`, `<name@example.org>`), which stays a link.
fn is_autolink(content: &str) -> bool {
    let Some(end) = content.find('>') else { return false };
    let inner = &content[1..end];
    if inner.is_empty() || inner.contains(|c: char| c.is_whitespace() || c == '<') {
        return false;
    }
    let scheme = inner.split(':').next().unwrap_or("");
    let named = inner.contains(':')
        && (2..=32).contains(&scheme.len())
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c));
    named || inner.contains('@')
}

// ---- The reader's events into blocks ----

/// The table being read.
#[derive(Default)]
struct TableBuild {
    aligns: Vec<Align>,
    rows: Vec<Row>,
    row: Row,
}

/// A picture being read as a link: its address, and whether it has words.
struct Picture {
    address: String,
    worded: bool,
}

/// The reader's events folded into blocks.
#[derive(Default)]
struct Builder {
    out: Vec<Block>,
    /// The bare addresses the stand-ins name.
    bare: Vec<Bare>,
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
    /// The links open around the text being read; None: one that opens
    /// nothing (its words are drawn as words).
    link: Vec<Option<Link>>,
    picture: Option<Picture>,
    table: Option<TableBuild>,
    in_code: bool,
}

impl Builder {
    fn depth(&self) -> u8 {
        self.lists.len().min(DEEPEST as usize) as u8
    }

    fn quotes(&self) -> u8 {
        self.quote.min(DEEPEST as u32) as u8
    }

    /// Starts a block of `kind`. Inside an item that has none yet, a
    /// paragraph is the item's own block; anything else (code, a table)
    /// stands under the item's mark, which gets a block of its own.
    fn start(&mut self, kind: BlockKind) {
        self.flush();
        let kind = match (kind, self.item) {
            (BlockKind::Paragraph, Some(number)) => {
                self.item = None;
                BlockKind::Item { number, checked: None }
            }
            (other, _) => {
                self.mark_alone();
                other
            }
        };
        self.cur = Some(self.block(kind));
    }

    /// An empty block of `kind` at the depth being read.
    fn block(&self, kind: BlockKind) -> Block {
        Block { kind, depth: self.depth(), quote: self.quotes(), ..Default::default() }
    }

    /// An item whose first block is not words (code, a table, a list of
    /// its own): its mark gets a block of its own, so it is still drawn.
    fn mark_alone(&mut self) {
        if let Some(number) = self.item.take() {
            let mark = self.block(BlockKind::Item { number, checked: None });
            self.out.push(mark);
        }
    }

    /// Ends the block being filled.
    fn flush(&mut self) {
        let Some(mut b) = self.cur.take() else { return };
        // The line break that ends a block is not drawn.
        if let Some(last) = b.spans.last_mut() {
            last.text.truncate(last.text.trim_end_matches('\n').len());
        }
        b.spans.retain(|s| !s.text.is_empty());
        if !b.spans.is_empty() || matches!(b.kind, BlockKind::Rule | BlockKind::Item { .. }) {
            self.out.push(b);
        }
    }

    /// `text` with each stand-in as the address it was typed as.
    fn restored(&self, text: &str) -> String {
        if self.bare.is_empty() {
            return text.to_owned();
        }
        let mut out = String::with_capacity(text.len());
        for c in text.chars() {
            match stands_for(c).and_then(|i| self.bare.get(i)) {
                Some(bare) => out.push_str(&bare.written),
                None => out.push(c),
            }
        }
        out
    }

    /// Text in the current style, into the table's cell or the block.
    /// Outside code and links, a stand-in becomes its address's link.
    fn words(&mut self, text: &str, code: bool) {
        if let Some(p) = &mut self.picture {
            p.worded = true;
        }
        let style = Span {
            bold: self.bold > 0,
            italic: self.italic > 0,
            code,
            strike: self.strike > 0,
            link: self.link.last().cloned().flatten(),
            ..Default::default()
        };
        if code || !self.link.is_empty() || self.bare.is_empty() {
            let text = self.restored(text);
            self.push(Span { text, ..style });
            return;
        }
        let mut plain = String::new();
        for c in text.chars() {
            let Some(bare) = stands_for(c).and_then(|i| self.bare.get(i)).cloned() else {
                plain.push(c);
                continue;
            };
            if !plain.is_empty() {
                self.push(Span { text: std::mem::take(&mut plain), ..style.clone() });
            }
            self.push(Span { text: links::shorten(&bare.written), link: Some(bare.link), ..style.clone() });
        }
        if !plain.is_empty() {
            self.push(Span { text: plain, ..style });
        }
    }

    /// Adds a span to the cell or block being filled, joined to the last
    /// one when they look the same (the reader splits text at every sign).
    fn push(&mut self, span: Span) {
        // Text straight in an item (a tight list) or after a nested
        // block: the item's block, or a paragraph.
        if self.table.is_none() && (self.cur.is_none() || self.item.is_some()) {
            self.start(BlockKind::Paragraph);
        }
        let spans = match (&mut self.table, &mut self.cur) {
            (Some(t), _) => match t.row.last_mut() {
                Some(cell) => cell,
                None => return,
            },
            (None, Some(b)) => &mut b.spans,
            (None, None) => return,
        };
        match spans.last_mut() {
            Some(last) if last.same_style(&span) => last.text.push_str(&span.text),
            _ => spans.push(span),
        }
    }

    fn event(&mut self, ev: Event<'_>) {
        match ev {
            Event::Start(tag) => self.open(tag),
            Event::End(tag) => self.close(tag),
            Event::Text(t) if self.in_code => {
                // A code block's text is one span, as typed.
                let text = self.restored(&t);
                self.push(Span { text, ..Default::default() });
            }
            Event::Text(t) => self.words(&t, false),
            Event::Code(t) => self.words(&t, true),
            // HTML is never read: its characters are words.
            Event::Html(t) | Event::InlineHtml(t) => self.words(&t, false),
            Event::InlineMath(t) | Event::DisplayMath(t) => self.words(&t, false),
            // A line break typed is a line break drawn.
            Event::SoftBreak | Event::HardBreak => self.words("\n", false),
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
            Event::FootnoteReference(t) => self.words(&format!("[^{t}]"), false),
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
            Tag::CodeBlock(CodeBlockKind::Fenced(_) | CodeBlockKind::Indented) => {
                self.start(BlockKind::Code);
                self.in_code = true;
            }
            Tag::List(first) => {
                self.flush();
                self.mark_alone();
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
            Tag::Table(aligns) => {
                self.flush();
                self.mark_alone();
                let aligns = aligns
                    .iter()
                    .map(|a| match a {
                        Alignment::None => Align::None,
                        Alignment::Left => Align::Left,
                        Alignment::Center => Align::Center,
                        Alignment::Right => Align::Right,
                    })
                    .collect();
                self.table = Some(TableBuild { aligns, ..Default::default() });
            }
            Tag::TableHead | Tag::TableRow => {
                if let Some(t) = &mut self.table {
                    t.row.clear();
                }
            }
            Tag::TableCell => {
                if let Some(t) = &mut self.table {
                    t.row.push(Vec::new());
                }
            }
            Tag::Emphasis => self.italic += 1,
            Tag::Strong => self.bold += 1,
            Tag::Strikethrough => self.strike += 1,
            Tag::Link { link_type, dest_url, .. } => {
                let mut address = self.restored(&dest_url);
                if link_type == LinkType::Email && !starts_with(&address, "mailto:") {
                    address.insert_str(0, "mailto:");
                }
                self.link.push(opens(&address));
            }
            Tag::Image { dest_url, .. } => {
                let address = self.restored(&dest_url);
                self.link.push(opens(&address));
                self.picture = Some(Picture { address, worded: false });
            }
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
                self.flush();
                // An item with nothing in it still shows its mark.
                self.mark_alone();
            }
            TagEnd::List(_) => {
                self.flush();
                self.lists.pop();
            }
            TagEnd::TableHead | TagEnd::TableRow => {
                if let Some(t) = &mut self.table {
                    let row = std::mem::take(&mut t.row);
                    t.rows.push(row);
                }
            }
            TagEnd::Table => {
                if let Some(t) = self.table.take() {
                    let table = Block { rows: t.rows, aligns: t.aligns, ..self.block(BlockKind::Table) };
                    self.out.push(table);
                }
            }
            TagEnd::Emphasis => self.italic = self.italic.saturating_sub(1),
            TagEnd::Strong => self.bold = self.bold.saturating_sub(1),
            TagEnd::Strikethrough => self.strike = self.strike.saturating_sub(1),
            TagEnd::Link => {
                self.link.pop();
            }
            TagEnd::Image => {
                // A picture with no words is drawn as its address.
                if let Some(p) = self.picture.take()
                    && !p.worded
                {
                    self.words(&p.address, false);
                }
                self.link.pop();
            }
            _ => {}
        }
    }
}

/// Whether `text` starts with `start`, ignoring case.
fn starts_with(text: &str, start: &str) -> bool {
    text.len() >= start.len() && text.as_bytes()[..start.len()].eq_ignore_ascii_case(start.as_bytes())
}

/// What a written link's address opens: `http`, `https` and `mailto`
/// addresses, and a path inside Hearth (`/files/…`, which the app opens
/// on its own server). Anything else (`javascript:`, `data:`, `file:`,
/// `//host`, a relative path, `#part`) opens nothing.
fn opens(address: &str) -> Option<Link> {
    let address = address.trim();
    if starts_with(address, "http://") || starts_with(address, "https://") {
        return Some(Link { address: address.to_owned(), copy: address.to_owned() });
    }
    if starts_with(address, "mailto:") {
        let mailbox = address["mailto:".len()..].split('?').next().unwrap_or("");
        return Some(Link { address: address.to_owned(), copy: mailbox.to_owned() });
    }
    (address.starts_with('/') && !address.starts_with("//"))
        .then(|| Link { address: address.to_owned(), copy: address.to_owned() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    /// A span as the shared cases write it: its text, a letter for each
    /// style it has, and its link's address.
    fn span_json(s: &Span) -> Value {
        let style: String = [(s.bold, 'b'), (s.italic, 'i'), (s.code, 'c'), (s.strike, 's')]
            .iter()
            .filter(|(on, _)| *on)
            .map(|(_, c)| c)
            .collect();
        let mut v = json!({ "t": s.text });
        if !style.is_empty() {
            v["s"] = json!(style);
        }
        if let Some(l) = &s.link {
            v["link"] = json!(l.address);
        }
        v
    }

    /// A block as the shared cases write it (what is not said is not there).
    fn block_json(b: &Block) -> Value {
        let mut v = match &b.kind {
            BlockKind::Paragraph => json!({ "kind": "paragraph" }),
            BlockKind::Heading(level) => json!({ "kind": "heading", "level": level }),
            BlockKind::Item { number, checked } => {
                let mut v = json!({ "kind": "item" });
                if let Some(n) = number {
                    v["number"] = json!(n);
                }
                if let Some(c) = checked {
                    v["checked"] = json!(c);
                }
                v
            }
            BlockKind::Code => json!({ "kind": "code" }),
            BlockKind::Rule => json!({ "kind": "rule" }),
            BlockKind::Table => json!({ "kind": "table" }),
        };
        if !b.spans.is_empty() {
            v["spans"] = b.spans.iter().map(span_json).collect();
        }
        if b.depth > 0 {
            v["depth"] = json!(b.depth);
        }
        if b.quote > 0 {
            v["quote"] = json!(b.quote);
        }
        if !b.rows.is_empty() {
            v["rows"] = b
                .rows
                .iter()
                .map(|r| r.iter().map(|c| c.iter().map(span_json).collect::<Value>()).collect::<Value>())
                .collect();
            v["aligns"] = b
                .aligns
                .iter()
                .map(|a| match a {
                    Align::None => "",
                    Align::Left => "left",
                    Align::Center => "center",
                    Align::Right => "right",
                })
                .collect();
        }
        v
    }

    /// Every construct of Hearth's docs/talk-markdown.md and each of its
    /// exceptions, as the blocks both apps draw (testdata/markdown.json:
    /// the cases are data, so the web can be held to them too).
    #[test]
    fn the_shared_cases() {
        let cases: Vec<Value> = serde_json::from_str(include_str!("../testdata/markdown.json")).unwrap();
        assert!(cases.len() >= 30);
        let mut wrong = Vec::new();
        for c in &cases {
            let text = c["text"].as_str().unwrap();
            let got: Value = blocks(text).iter().map(block_json).collect();
            if got != c["blocks"] {
                wrong.push(format!("{}\n  text: {text:?}\n  want: {}\n  got:  {got}", c["name"], c["blocks"]));
            }
        }
        assert!(wrong.is_empty(), "{} of {} cases differ:\n{}", wrong.len(), cases.len(), wrong.join("\n"));
    }

    #[test]
    fn which_messages_the_reader_sees() {
        for plain in [
            "See you at 6 then",
            "a < b and b > a",
            "R&D done; ok",
            "3.5 kg, 10:30",
            "#hashtag and 1.5",
            "two\n\nparagraphs",
        ] {
            assert!(!has_marks(plain), "{plain}");
        }
        for marked in [
            "a *b*",
            "snake_case",
            "~x~",
            "`c`",
            "a | b",
            "\\*",
            "[w](x)",
            "<b>",
            "&amp;",
            "&#169;",
            "- item",
            "+ item",
            "> quote",
            "# Title",
            "1. one",
            "2) two",
            "\tcode",
            "    code",
            "  - nested",
        ] {
            assert!(has_marks(marked), "{marked}");
        }
    }

    #[test]
    fn deep_nesting_is_drawn_at_the_deepest_level() {
        let deep = format!("{}words", "> ".repeat(200));
        let b = blocks(&deep);
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].quote, DEEPEST);
        // A message built to exhaust a reader is still read, and quickly.
        let hostile = format!("{}{}", "*a **b ".repeat(5000), "[".repeat(5000));
        assert!(!blocks(&hostile).is_empty());
    }

    #[test]
    fn a_message_without_marks_is_one_paragraph_as_typed() {
        let b = blocks("Hello\n\n\nsee https://example.org/a.\nbye");
        assert_eq!(b.len(), 1);
        assert_eq!(
            b[0].spans.iter().map(|s| s.text.as_str()).collect::<String>(),
            "Hello\n\n\nsee https://example.org/a.\nbye"
        );
        assert_eq!(b[0].spans[1].link.as_ref().unwrap().address, "https://example.org/a");
        assert!(blocks("").is_empty());
    }
}
