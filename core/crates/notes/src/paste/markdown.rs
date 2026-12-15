//! Text read as Markdown, for the stand-in of Hearth's paste reader
//! (standin.rs; the apps themselves ask Hearth): by the rules of Hearth's
//! note files (Hearth's docs/notes-syntax: CommonMark with GitHub's
//! tables, task lists, strikethrough and bare links, `[[wiki links]]`,
//! `<u>` and `<mark>`; math, footnotes and raw HTML kept as their
//! source). The specification's vectors are this reader's tests
//! (tests.rs), so the apps' tests paste against a reader that answers as
//! Hearth's does.
//!
//! Where it differs from Hearth's reader of a file:
//!   - a line of the pasted text stays a line: a line end inside a
//!     paragraph starts a new paragraph (a break inside a list item),
//!     where a file's reader joins the lines with a space. Plain text of
//!     several lines (an address, a list of names) pastes as it reads,
//!     which is also what the web editor does with pasted text;
//!   - a picture (`![alt](address)`) is a link to it: a paste brings no
//!     file to put beside the page;
//!   - reference links are links (their definitions are used up), and a
//!     link's title goes;
//!   - `==words==` are highlighted, as the web editor's paste does.

use super::inline::{self, Inline};
use super::sink::{Rows, Sink, link, mark};
use crate::blocks::Kind;
use pulldown_cmark::{CodeBlockKind, Event, LinkType, Options, Parser, Tag, TagEnd};
use std::ops::Range;

/// What the open line is.
enum Holder {
    /// A paragraph (`written`: the source said so; not: text straight in
    /// a list item).
    Paragraph { written: bool },
    /// A heading of this level.
    Heading(u8),
    /// A table's cell.
    Cell,
}

/// A picture being read: where it points, whether the link mark is its
/// own, and whether it had a description.
struct Picture {
    dest: String,
    own_link: bool,
    described: bool,
}

/// The reader's place in the text.
struct Reader<'a> {
    src: &'a str,
    sink: Sink,
    /// The line being read and what it is.
    line: Option<(Holder, Inline)>,
    /// Code being read: its language and text.
    code: Option<(String, String)>,
    /// A block of raw HTML being read.
    html: Option<String>,
    /// A table being read: its rows of cells.
    table: Option<Rows>,
    /// Reading the table's header row.
    header: bool,
    /// Inside a footnote's definition (kept whole as its source): how
    /// many of its blocks are open.
    skipping: usize,
    pictures: Vec<Picture>,
}

/// Reads `text` as Markdown into `sink`.
pub(crate) fn read(text: &str, sink: Sink) -> Sink {
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text).replace("\r\n", "\n").replace('\r', "\n");
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_MATH
        | Options::ENABLE_WIKILINKS;
    let mut r = Reader {
        src: &text,
        sink,
        line: None,
        code: None,
        html: None,
        table: None,
        header: false,
        skipping: 0,
        pictures: Vec::new(),
    };
    for (event, range) in Parser::new_ext(&text, options).into_offset_iter() {
        r.event(event, range);
    }
    r.end_line();
    r.sink
}

impl Reader<'_> {
    fn event(&mut self, event: Event<'_>, range: Range<usize>) {
        if self.skipping > 0 {
            match event {
                Event::Start(_) => self.skipping += 1,
                Event::End(_) => self.skipping -= 1,
                _ => {}
            }
            return;
        }
        match event {
            Event::Start(tag) => self.open(tag, range),
            Event::End(tag) => self.close(tag),
            Event::Text(t) => self.text(&t),
            Event::Code(t) => self.inline().code(&t),
            Event::InlineMath(t) => self.inline().chip(&format!("${t}$")),
            Event::DisplayMath(_) => {
                let source = self.src[range].to_string();
                self.inline().chip(&source);
            }
            Event::Html(t) | Event::InlineHtml(t) => self.html(&t),
            Event::FootnoteReference(t) => self.inline().chip(&format!("[^{t}]")),
            Event::SoftBreak => self.inline().soft_break(),
            Event::HardBreak => self.inline().hard_break(),
            Event::Rule => {
                self.end_line();
                self.sink.rule();
            }
            Event::TaskListMarker(checked) => {
                if self.sink.in_numbered_list() {
                    // A numbered list has no boxes: the box stays as written.
                    self.inline().text(if checked { "[x] " } else { "[ ] " });
                } else {
                    self.sink.mark_task(checked);
                }
            }
        }
    }

    fn open(&mut self, tag: Tag<'_>, range: Range<usize>) {
        match tag {
            Tag::Paragraph => self.begin(Holder::Paragraph { written: true }),
            Tag::Heading { level, .. } => self.begin(Holder::Heading(level as u8)),
            Tag::BlockQuote(_) => {
                self.end_line();
                self.sink.open_quote();
            }
            Tag::CodeBlock(kind) => {
                self.end_line();
                let language = match kind {
                    CodeBlockKind::Fenced(info) => info.split_whitespace().next().unwrap_or("").to_string(),
                    CodeBlockKind::Indented => String::new(),
                };
                self.code = Some((language, String::new()));
            }
            Tag::HtmlBlock => {
                self.end_line();
                self.html = Some(String::new());
            }
            Tag::List(start) => {
                self.end_line();
                let kind = if start.is_some() { Kind::Ordered } else { Kind::Bullet };
                self.sink.open_list(kind, start);
            }
            Tag::Item => {
                self.end_line();
                self.sink.open_item(None);
            }
            Tag::FootnoteDefinition(_) => {
                self.end_line();
                let source = self.src[range].trim_end().to_string();
                self.sink.markdown(&source);
                self.skipping = 1;
            }
            Tag::Table(_) => {
                self.end_line();
                self.table = Some(Vec::new());
            }
            Tag::TableHead => {
                self.header = true;
                self.row();
            }
            Tag::TableRow => self.row(),
            Tag::TableCell => self.begin(Holder::Cell),
            Tag::Emphasis => self.inline().push(mark("italic")),
            Tag::Strong => self.inline().push(mark("bold")),
            Tag::Strikethrough => self.inline().push(mark("strike")),
            Tag::Link { link_type, dest_url, .. } => {
                let href = match link_type {
                    // In a table's cell the bar before the shown words is
                    // written `\|`: the page's name ends before it.
                    LinkType::WikiLink { .. } if self.table.is_some() => {
                        format!("wiki:{}", dest_url.trim_end_matches('\\'))
                    }
                    LinkType::WikiLink { .. } => format!("wiki:{dest_url}"),
                    LinkType::Email if !dest_url.starts_with("mailto:") => format!("mailto:{dest_url}"),
                    _ => dest_url.to_string(),
                };
                self.inline().push(link(&href));
            }
            Tag::Image { dest_url, .. } => {
                // A picture inside a link is that link's words.
                let own_link = !self.inline().has("link");
                if own_link {
                    self.inline().push(link(&dest_url));
                }
                self.pictures.push(Picture { dest: dest_url.to_string(), own_link, described: false });
            }
            _ => {}
        }
    }

    fn close(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::TableCell => self.end_line(),
            TagEnd::BlockQuote(_) => {
                self.end_line();
                self.sink.close_quote();
            }
            TagEnd::CodeBlock => {
                if let Some((language, code)) = self.code.take() {
                    self.sink.code(&language, code.strip_suffix('\n').unwrap_or(&code));
                }
            }
            TagEnd::HtmlBlock => {
                if let Some(html) = self.html.take() {
                    let source = html.trim();
                    if is_break(source) {
                        // A line break alone between paragraphs: an empty line.
                        self.sink.paragraph(Vec::new());
                    } else if !source.is_empty() {
                        self.sink.markdown(source);
                    }
                }
            }
            TagEnd::List(_) => {
                self.end_line();
                self.sink.close_list();
            }
            TagEnd::Item => {
                self.end_line();
                self.sink.close_item();
            }
            TagEnd::Table => {
                if let Some(rows) = self.table.take() {
                    self.sink.table(rows);
                }
            }
            TagEnd::TableHead => self.header = false,
            TagEnd::Emphasis => self.inline().pop("italic"),
            TagEnd::Strong => self.inline().pop("bold"),
            TagEnd::Strikethrough => self.inline().pop("strike"),
            TagEnd::Link => self.inline().pop("link"),
            TagEnd::Image => {
                if let Some(p) = self.pictures.pop() {
                    // No description: the address is the link's words.
                    if !p.described {
                        self.inline().text(&p.dest);
                    }
                    if p.own_link {
                        self.inline().pop("link");
                    }
                }
            }
            _ => {}
        }
    }

    /// Text: code's, raw HTML's, or the line's.
    fn text(&mut self, t: &str) {
        if let Some((_, code)) = &mut self.code {
            code.push_str(t);
        } else if let Some(html) = &mut self.html {
            html.push_str(t);
        } else {
            for p in &mut self.pictures {
                p.described = true;
            }
            self.inline().text(t);
        }
    }

    /// Raw HTML: a block's lines, or a tag in a line (underline, a
    /// highlight and a line break are the editor's own; any other tag is
    /// kept as its source).
    fn html(&mut self, t: &str) {
        if let Some(html) = &mut self.html {
            html.push_str(t);
            return;
        }
        let tag = t.trim().to_ascii_lowercase();
        let line = self.inline();
        match tag.as_str() {
            "<u>" => line.push(mark("underline")),
            "</u>" => line.pop("underline"),
            "<mark>" => line.push(mark("highlight")),
            "</mark>" => line.pop("highlight"),
            _ if is_break(&tag) => line.hard_break(),
            _ => line.chip(t.trim()),
        }
    }

    /// A new row of the table being read.
    fn row(&mut self) {
        if let Some(rows) = &mut self.table {
            rows.push(Vec::new());
        }
    }

    /// A line starts.
    fn begin(&mut self, holder: Holder) {
        self.end_line();
        self.line = Some((holder, Inline::default()));
    }

    /// The open line; text straight in a list item (a list written
    /// without blank lines) opens the item's paragraph.
    fn inline(&mut self) -> &mut Inline {
        &mut self.line.get_or_insert_with(|| (Holder::Paragraph { written: false }, Inline::default())).1
    }

    /// The open line ends and goes where it belongs.
    fn end_line(&mut self) {
        let Some((holder, line)) = self.line.take() else { return };
        let nodes = line.nodes();
        match holder {
            Holder::Heading(level) => self.sink.heading(level, inline::join_soft(nodes, None)),
            Holder::Cell => {
                let header = self.header;
                if let Some(row) = self.table.as_mut().and_then(|rows| rows.last_mut()) {
                    row.push((header, inline::join_soft(nodes, None)));
                }
            }
            Holder::Paragraph { written } => {
                // `$$…$$` alone: kept as its source.
                if let [only] = nodes.as_slice()
                    && only.kind == "markdownInline"
                    && only.attr_str("source").starts_with("$$")
                {
                    self.sink.markdown(only.attr_str("source"));
                } else if self.sink.in_list() {
                    let nodes = inline::join_soft(nodes, Some("hardBreak"));
                    if written || !nodes.is_empty() {
                        self.sink.paragraph(nodes);
                    }
                } else {
                    for piece in inline::split_soft(nodes) {
                        if !piece.is_empty() {
                            self.sink.paragraph(piece);
                        }
                    }
                }
            }
        }
    }
}

/// `<br>` however it is written.
fn is_break(tag: &str) -> bool {
    matches!(tag.to_ascii_lowercase().replace(' ', "").as_str(), "<br>" | "<br/>")
}
