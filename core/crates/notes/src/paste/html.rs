//! Pasted HTML (what a browser, a mail or an office app puts on the
//! clipboard beside the plain text) read into the note's formatting, by
//! the rules of Hearth's web editor: its paste cleans the HTML (no
//! pictures, styles, scripts, drawings, frames or forms) and its schema
//! keeps headings, paragraphs, bold, italic, underline, strike, code,
//! highlight, links, bulleted, numbered and check lists, quotes, code
//! blocks, rules, line breaks and tables; everything else is its text.
//! A weight, a slant and a line under or through set by a `style` count
//! as the marks, as in the web editor.
//!
//! No tree is built: the tags are walked once, in order, and the blocks
//! go to the sink as they close. The clipboard's HTML is written by
//! programs (a browser's serialiser), so the reader is lenient rather
//! than exact: an end tag that is missing is taken as given where the
//! next tag makes it plain (`<li>` after `<li>`, `<p>` after `<p>`).
//!
//! Beyond the web editor, on purpose: a list item starting with a
//! checkbox is a to-do (GitHub's and chat apps' lists; the web keeps a
//! bullet), a table's cell holds one line (its paragraphs joined by
//! breaks), a heading's own bold goes (it is drawn bold already), and
//! empty paragraphs at the paste's two ends go.

use super::inline::{self, Inline};
use super::sink::{Rows, Sink, link, mark};
use crate::blocks::Kind;
use crate::doc::{Mark, Node};

/// One piece of the HTML.
enum Token {
    /// `<name attrs>`; `closed`: written `<name/>`.
    Open { name: String, attrs: Vec<(String, String)>, closed: bool },
    /// `</name>`.
    Close(String),
    /// Text, its entities read.
    Text(String),
}

/// Elements with no content and no end tag.
const VOID: [&str; 14] =
    ["br", "hr", "img", "input", "meta", "link", "wbr", "col", "area", "base", "embed", "source", "track", "param"];

/// Elements left out with everything in them: what the web's cleaning
/// removes whole, and what holds no words of the page.
const DROPPED: [&str; 19] = [
    "script",
    "style",
    "svg",
    "math",
    "iframe",
    "head",
    "title",
    "template",
    "noscript",
    "audio",
    "video",
    "object",
    "canvas",
    "noembed",
    "noframes",
    "xmp",
    "plaintext",
    "select",
    "textarea",
];

/// Elements that are a block of their own with no meaning beyond that:
/// what is before them, in them and after them are separate lines.
const BLOCKS: [&str; 26] = [
    "div",
    "section",
    "article",
    "header",
    "footer",
    "main",
    "aside",
    "nav",
    "figure",
    "figcaption",
    "address",
    "details",
    "summary",
    "dl",
    "dt",
    "dd",
    "center",
    "fieldset",
    "form",
    "body",
    "html",
    "caption",
    "thead",
    "tbody",
    "tfoot",
    "tr",
];

/// The HTML cut into tags and text.
fn tokens(html: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut rest = html;
    while !rest.is_empty() {
        let Some(lt) = rest.find('<') else {
            out.push(Token::Text(decode(rest)));
            break;
        };
        if lt > 0 {
            out.push(Token::Text(decode(&rest[..lt])));
        }
        rest = &rest[lt..];
        if let Some(after) = rest.strip_prefix("<!--") {
            rest = after.find("-->").map_or("", |end| &after[end + 3..]);
        } else if rest.starts_with("<!") || rest.starts_with("<?") {
            rest = rest.find('>').map_or("", |end| &rest[end + 1..]);
        } else if let Some(after) = rest.strip_prefix("</") {
            let name: String = after.chars().take_while(|c| is_name(*c)).collect();
            rest = after.find('>').map_or("", |end| &after[end + 1..]);
            if !name.is_empty() {
                out.push(Token::Close(name.to_ascii_lowercase()));
            }
        } else if rest[1..].starts_with(|c: char| c.is_ascii_alphabetic()) {
            let (token, after) = open_tag(&rest[1..]);
            rest = after;
            if let Token::Open { name, .. } = &token
                && DROPPED.contains(&name.as_str())
            {
                rest = after_end_tag(rest, name);
                continue;
            }
            out.push(token);
        } else {
            // A `<` that opens nothing is a character.
            out.push(Token::Text("<".into()));
            rest = &rest[1..];
        }
    }
    out
}

fn is_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | ':' | '_')
}

/// A start tag from just after its `<`: the tag, and the text after its
/// `>`.
fn open_tag(s: &str) -> (Token, &str) {
    let name: String = s.chars().take_while(|c| is_name(*c)).collect();
    let mut rest = &s[name.len()..];
    let mut attrs = Vec::new();
    let mut closed = false;
    loop {
        rest = rest.trim_start();
        if let Some(after) = rest.strip_prefix("/>") {
            closed = true;
            rest = after;
            break;
        }
        if let Some(after) = rest.strip_prefix('>') {
            rest = after;
            break;
        }
        if rest.is_empty() {
            break;
        }
        if let Some(after) = rest.strip_prefix('/') {
            rest = after;
            continue;
        }
        let end = rest.find(|c: char| c.is_whitespace() || matches!(c, '=' | '>' | '/')).unwrap_or(rest.len());
        let key = rest[..end].to_ascii_lowercase();
        // A character no attribute starts with: passed over.
        if end == 0 {
            rest = &rest[rest.chars().next().map_or(0, char::len_utf8)..];
            continue;
        }
        rest = rest[end..].trim_start();
        let mut value = String::new();
        if let Some(after) = rest.strip_prefix('=') {
            let after = after.trim_start();
            let quote = after.chars().next().filter(|c| matches!(c, '"' | '\''));
            if let Some(q) = quote {
                let body = &after[1..];
                let close = body.find(q).unwrap_or(body.len());
                value = decode(&body[..close]);
                rest = body.get(close + 1..).unwrap_or("");
            } else {
                let close = after.find(|c: char| c.is_whitespace() || c == '>').unwrap_or(after.len());
                value = decode(&after[..close]);
                rest = &after[close..];
            }
        }
        attrs.push((key, value));
    }
    (Token::Open { name: name.to_ascii_lowercase(), attrs, closed }, rest)
}

/// The text after `name`'s end tag (nothing when it never ends).
fn after_end_tag<'a>(s: &'a str, name: &str) -> &'a str {
    let lower = s.to_ascii_lowercase();
    let Some(at) = lower.find(&format!("</{name}")) else { return "" };
    s[at..].find('>').map_or("", |end| &s[at + end + 1..])
}

/// Text with its character references read (`&amp;`, `&#169;`, `&#xA9;`
/// and the names programs write; an unknown name stays as written).
fn decode(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp..];
        let end = rest[1..].find(|c: char| !(c.is_ascii_alphanumeric() || c == '#')).map_or(rest.len(), |e| e + 1);
        let name = &rest[1..end];
        let found = match name.strip_prefix('#') {
            Some(n) => {
                let code = match n.strip_prefix(['x', 'X']) {
                    Some(hex) => u32::from_str_radix(hex, 16).ok(),
                    None => n.parse().ok(),
                };
                code.and_then(char::from_u32)
            }
            None => named(name),
        };
        match found {
            Some(c) => {
                out.push(c);
                rest = rest[end..].strip_prefix(';').unwrap_or(&rest[end..]);
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The named characters programs write into HTML.
fn named(name: &str) -> Option<char> {
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{A0}',
        "copy" => '©',
        "reg" => '®',
        "trade" => '™',
        "hellip" => '…',
        "mdash" => '—',
        "ndash" => '–',
        "lsquo" => '‘',
        "rsquo" => '’',
        "ldquo" => '“',
        "rdquo" => '”',
        "laquo" => '«',
        "raquo" => '»',
        "bull" => '•',
        "middot" => '·',
        "deg" => '°',
        "times" => '×',
        "divide" => '÷',
        "plusmn" => '±',
        "euro" => '€',
        "pound" => '£',
        "yen" => '¥',
        "cent" => '¢',
        "sect" => '§',
        "para" => '¶',
        "larr" => '←',
        "rarr" => '→',
        "uarr" => '↑',
        "darr" => '↓',
        "le" => '≤',
        "ge" => '≥',
        "ne" => '≠',
        "micro" => 'µ',
        "frac12" => '½',
        "frac14" => '¼',
        "frac34" => '¾',
        "ensp" => '\u{2002}',
        "emsp" => '\u{2003}',
        "thinsp" => '\u{2009}',
        "zwnj" => '\u{200C}',
        "zwj" => '\u{200D}',
        "shy" => '\u{AD}',
        _ => return None,
    })
}

/// A mark turned on or off by an element (off: a `style` saying normal
/// weight inside bold, as the web editor reads it).
struct Styled {
    mark: Mark,
    on: bool,
}

/// An element that is open.
struct Element {
    name: String,
    /// How many `styles` there were before it.
    styles: usize,
    /// How many blocks the sink held when it opened (a `<p>`: to know it
    /// stayed empty).
    blocks: usize,
}

/// A table's cell being read.
struct CellLine {
    header: bool,
    line: Inline,
    /// How many columns it spans (the rest are empty cells).
    span: usize,
    /// Its element's place in the stack.
    at: usize,
}

/// Where the reader is.
#[derive(Default)]
struct Walker {
    sink: Sink,
    stack: Vec<Element>,
    styles: Vec<Styled>,
    /// The line being read outside tables.
    line: Inline,
    /// The heading the line is in (its level).
    heading: Option<u8>,
    /// Lists open outside table cells.
    lists: usize,
    /// Code being read: its language and text.
    pre: Option<(String, String)>,
    /// The table being read and its element's place in the stack.
    table: Option<(Rows, usize)>,
    cell: Option<CellLine>,
}

/// Reads `html` into `sink`.
pub(crate) fn read(html: &str, sink: Sink) -> Sink {
    let mut w = Walker { sink, ..Default::default() };
    for token in tokens(html) {
        match token {
            Token::Text(t) => w.text(&t),
            Token::Open { name, attrs, closed } => {
                let void = VOID.contains(&name.as_str());
                w.open(&name, &attrs);
                if closed && !void {
                    w.close(&name);
                }
            }
            Token::Close(name) => w.close(&name),
        }
    }
    while let Some(e) = w.stack.pop() {
        w.closed(e);
    }
    w.flush();
    w.sink.trim_empty();
    w.sink
}

impl Walker {
    /// The line text goes to: the cell's inside a table, else the page's.
    fn cur(&mut self) -> &mut Inline {
        match &mut self.cell {
            Some(c) => &mut c.line,
            None => &mut self.line,
        }
    }

    /// Text between tags.
    fn text(&mut self, t: &str) {
        if let Some((_, code)) = &mut self.pre {
            code.push_str(t);
            return;
        }
        // Between a table's cells there are no words.
        if self.table.is_some() && self.cell.is_none() {
            return;
        }
        let marks = self.marks();
        let line = self.cur();
        // Blanks and line ends are one space; none at a line's start or
        // after another.
        let mut words = String::with_capacity(t.len());
        for c in t.chars() {
            let blank = matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{C}');
            if !blank {
                words.push(c);
            } else if !(words.ends_with(' ') || (words.is_empty() && (line.at_line_start() || line.ends_with_space())))
            {
                words.push(' ');
            }
        }
        if !words.is_empty() {
            line.set(marks);
            line.text(&words);
        }
    }

    /// The marks the open elements give.
    fn marks(&self) -> Vec<Mark> {
        let mut out: Vec<(&Mark, bool)> = Vec::new();
        for s in &self.styles {
            match out.iter_mut().find(|(m, _)| m.kind == s.mark.kind) {
                Some(o) => *o = (&s.mark, s.on),
                None => out.push((&s.mark, s.on)),
            }
        }
        out.into_iter().filter(|(_, on)| *on).map(|(m, _)| m.clone()).collect()
    }

    /// A block starts or ends here: the line so far is a paragraph (in a
    /// cell: a break inside its one line).
    fn boundary(&mut self) {
        match &mut self.cell {
            Some(c) => {
                if !c.line.at_line_start() {
                    c.line.hard_break();
                }
            }
            None => self.flush(),
        }
    }

    /// The page's line so far goes to the sink, when it holds anything.
    fn flush(&mut self) {
        let nodes = inline::finish(std::mem::take(&mut self.line).nodes());
        if nodes.is_empty() {
            return;
        }
        match self.heading {
            Some(level) => self.sink.heading(level, without_bold(nodes)),
            None => self.sink.paragraph(nodes),
        }
    }

    fn open(&mut self, name: &str, attrs: &[(String, String)]) {
        let attr = |key: &str| attrs.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str());
        let class = |word: &str| attr("class").is_some_and(|c| c.split_whitespace().any(|w| w == word));
        if let Some((language, code)) = &mut self.pre {
            // Inside code only its words count: a break is a line end, a
            // `code` element may name the language.
            match name {
                "br" => code.push('\n'),
                "code" => {
                    if let Some(l) = attr("class").and_then(language_of) {
                        *language = l;
                    }
                }
                _ => {}
            }
            if !VOID.contains(&name) {
                self.push(name);
            }
            return;
        }
        // An end tag left out before this start tag.
        match name {
            "li" => self.close_open(&["li"], &["ul", "ol"]),
            "p" => self.close_open(&["p"], &["li", "td", "th", "blockquote", "div"]),
            "tr" => self.close_open(&["tr"], &["table"]),
            "td" | "th" => self.close_open(&["td", "th"], &["tr", "table"]),
            _ => {}
        }
        let in_cell = self.cell.is_some();
        match name {
            "br" => {
                let line = self.cur();
                if !line.is_empty() {
                    line.hard_break();
                }
            }
            "hr" => {
                self.boundary();
                if !in_cell {
                    self.sink.rule();
                }
            }
            "input" => {
                if attr("type") == Some("checkbox") && self.lists > 0 && !in_cell {
                    self.sink.mark_task(attr("checked").is_some());
                }
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.boundary();
                if !in_cell {
                    self.heading = name[1..].parse().ok();
                }
            }
            "ul" | "ol" => {
                self.boundary();
                if !in_cell {
                    let tasks = attr("data-type") == Some("taskList") || class("contains-task-list");
                    let kind = if tasks {
                        Kind::Task
                    } else if name == "ol" {
                        Kind::Ordered
                    } else {
                        Kind::Bullet
                    };
                    self.sink.open_list(kind, attr("start").and_then(|s| s.trim().parse().ok()));
                    self.lists += 1;
                }
            }
            "li" => {
                self.boundary();
                if !in_cell && self.lists > 0 {
                    let checked = match (attr("data-type"), attr("data-checked")) {
                        (Some("taskItem"), c) | (_, c @ Some(_)) => Some(c == Some("true")),
                        _ => None,
                    };
                    self.sink.open_item(checked);
                }
            }
            "blockquote" => {
                self.boundary();
                if !in_cell {
                    self.sink.open_quote();
                }
            }
            "pre" => {
                self.boundary();
                self.pre = Some((String::new(), String::new()));
            }
            "table" => {
                self.boundary();
                if self.table.is_none() {
                    self.table = Some((Vec::new(), self.stack.len()));
                }
            }
            "tr" => {
                self.boundary();
                if !in_cell && let Some((rows, _)) = &mut self.table {
                    rows.push(Vec::new());
                }
            }
            "td" | "th" => {
                self.boundary();
                if !in_cell && let Some((rows, _)) = &mut self.table {
                    if rows.is_empty() {
                        rows.push(Vec::new());
                    }
                    let span = attr("colspan").and_then(|s| s.trim().parse().ok()).unwrap_or(1).clamp(1, 64);
                    self.cell =
                        Some(CellLine { header: name == "th", line: Inline::default(), span, at: self.stack.len() });
                }
            }
            "p" => self.boundary(),
            _ if BLOCKS.contains(&name) => self.boundary(),
            _ => {}
        }
        if VOID.contains(&name) {
            return;
        }
        self.push(name);
        // The element's own marks, then what its style says.
        let own = match name {
            "b" | "strong" => Some(mark("bold")),
            "i" | "em" => Some(mark("italic")),
            "u" => Some(mark("underline")),
            "s" | "del" | "strike" => Some(mark("strike")),
            "code" => Some(mark("code")),
            "mark" => Some(mark("highlight")),
            "a" => attr("href").map(str::trim).filter(|h| allowed(h)).map(link),
            _ => None,
        };
        if let Some(m) = own {
            self.styles.push(Styled { mark: m, on: true });
        }
        if let Some(style) = attr("style") {
            // A link is drawn underlined: its style's line is not a mark.
            let in_link = self.styles.iter().any(|s| s.on && s.mark.kind == "link");
            self.styles.extend(styled(style).into_iter().filter(|s| !(in_link && s.mark.kind == "underline")));
        }
    }

    /// Opens `name` on the stack.
    fn push(&mut self, name: &str) {
        self.stack.push(Element { name: name.into(), styles: self.styles.len(), blocks: self.sink.len() });
    }

    /// An end tag: the element of that name nearest the top closes, with
    /// everything opened inside it. One that was never opened is nothing.
    fn close(&mut self, name: &str) {
        let Some(at) = self.stack.iter().rposition(|e| e.name == name) else { return };
        while self.stack.len() > at {
            if let Some(e) = self.stack.pop() {
                self.closed(e);
            }
        }
    }

    /// Closes the nearest open element among `names`, unless one of
    /// `within` is open nearer the top (an item of an inner list is not
    /// closed by an outer list's next item).
    fn close_open(&mut self, names: &[&str], within: &[&str]) {
        for e in self.stack.iter().rev() {
            if within.contains(&e.name.as_str()) {
                return;
            }
            if names.contains(&e.name.as_str()) {
                let name = e.name.clone();
                self.close(&name);
                return;
            }
        }
    }

    /// An element ended.
    fn closed(&mut self, e: Element) {
        self.styles.truncate(e.styles);
        let name = e.name.as_str();
        if name == "pre" {
            if let Some((language, code)) = self.pre.take() {
                // The line end after `<pre>` and the one before `</pre>`
                // are the tags', not the code's.
                let code = code.strip_prefix('\n').unwrap_or(&code);
                let code = code.strip_suffix('\n').unwrap_or(code);
                match &mut self.cell {
                    Some(c) => c.line.text(code),
                    None => self.sink.code(&language, code),
                }
            }
            return;
        }
        if self.pre.is_some() {
            return;
        }
        let in_cell = self.cell.is_some();
        match name {
            "p" => {
                self.boundary();
                // A paragraph with nothing in it is an empty line.
                if !in_cell && self.sink.len() == e.blocks && self.heading.is_none() {
                    self.sink.paragraph(Vec::new());
                }
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.boundary();
                if !in_cell {
                    self.heading = None;
                }
            }
            "ul" | "ol" => {
                self.boundary();
                if !in_cell && self.lists > 0 {
                    self.sink.close_list();
                    self.lists -= 1;
                }
            }
            "li" => {
                self.boundary();
                if !in_cell && self.lists > 0 {
                    self.sink.close_item();
                }
            }
            "blockquote" => {
                self.boundary();
                if !in_cell {
                    self.sink.close_quote();
                }
            }
            "td" | "th" => {
                if self.cell.as_ref().is_some_and(|c| c.at == self.stack.len())
                    && let Some(c) = self.cell.take()
                    && let Some(row) = self.table.as_mut().and_then(|(rows, _)| rows.last_mut())
                {
                    row.push((c.header, inline::finish(c.line.nodes())));
                    for _ in 1..c.span {
                        row.push((c.header, Vec::new()));
                    }
                } else {
                    self.boundary();
                }
            }
            "table" => {
                if self.table.as_ref().is_some_and(|(_, at)| *at == self.stack.len())
                    && let Some((rows, _)) = self.table.take()
                {
                    self.cell = None;
                    self.sink.table(rows.into_iter().filter(|r| !r.is_empty()).collect());
                } else {
                    self.boundary();
                }
            }
            _ if BLOCKS.contains(&name) => self.boundary(),
            _ => {}
        }
    }
}

/// A heading's line without bold: the heading is drawn bold already.
fn without_bold(nodes: Vec<Node>) -> Vec<Node> {
    let nodes = nodes
        .into_iter()
        .map(|mut n| {
            n.marks.retain(|m| m.kind != "bold");
            n
        })
        .collect();
    Node::elem("paragraph", Default::default(), nodes).normalized().content
}

/// The language a `code` element's class names (`language-go`).
fn language_of(class: &str) -> Option<String> {
    class
        .split_whitespace()
        .find_map(|w| w.strip_prefix("language-").or_else(|| w.strip_prefix("lang-")))
        .map(str::to_string)
}

/// An address a link may hold: not one that runs a script or carries
/// its own content.
fn allowed(href: &str) -> bool {
    let scheme: String = href.chars().take_while(|c| *c != ':').filter(|c| !c.is_whitespace()).collect();
    let scheme = scheme.to_ascii_lowercase();
    !href.is_empty() && !(href.contains(':') && matches!(scheme.as_str(), "javascript" | "data" | "vbscript"))
}

/// The marks a `style` attribute turns on or off: a weight, a slant, a
/// line under or through.
fn styled(style: &str) -> Vec<Styled> {
    let mut out = Vec::new();
    for decl in style.split(';') {
        let Some((prop, value)) = decl.split_once(':') else { continue };
        let value = value.trim().to_ascii_lowercase();
        let value = value.trim_end_matches("!important").trim();
        match prop.trim().to_ascii_lowercase().as_str() {
            "font-weight" => {
                let heavy = matches!(value, "bold" | "bolder") || value.parse::<u32>().is_ok_and(|w| w >= 500);
                let plain = matches!(value, "normal" | "lighter") || value.parse::<u32>().is_ok_and(|w| w < 500);
                if heavy || plain {
                    out.push(Styled { mark: mark("bold"), on: heavy });
                }
            }
            "font-style" => {
                if matches!(value, "italic" | "oblique") {
                    out.push(Styled { mark: mark("italic"), on: true });
                } else if value == "normal" {
                    out.push(Styled { mark: mark("italic"), on: false });
                }
            }
            "text-decoration" | "text-decoration-line" => {
                if value.contains("underline") {
                    out.push(Styled { mark: mark("underline"), on: true });
                }
                if value.contains("line-through") {
                    out.push(Styled { mark: mark("strike"), on: true });
                }
            }
            _ => {}
        }
    }
    out
}
