//! A line being read: its text with the marks open around it, hard
//! breaks and Markdown chips, as the document's inline nodes. Both
//! readers (Markdown, HTML) fill one of these per paragraph, heading and
//! table cell; what plain text itself shows (bare web addresses, mail
//! addresses, `==highlighted==` words) is found once the line is whole.

use super::sink::{link, mark};
use crate::doc::{Attrs, Mark, Node};

/// The node a line break in the source stands as until its paragraph
/// ends (never part of a document): the paragraph decides what it
/// becomes (markdown.rs).
#[cfg(feature = "standin")]
pub(crate) const SOFT: &str = "softBreak";

/// One line, being read.
#[derive(Default)]
pub(crate) struct Inline {
    nodes: Vec<Node>,
    /// The marks open now, outermost first.
    open: Vec<Mark>,
}

impl Inline {
    /// Text in the open marks.
    pub(crate) fn text(&mut self, s: &str) {
        if !s.is_empty() {
            self.nodes.push(Node::text(s, self.marks()));
        }
    }

    /// Text as code, inside the open marks.
    #[cfg(feature = "standin")]
    pub(crate) fn code(&mut self, s: &str) {
        if !s.is_empty() {
            let mut marks = self.marks();
            marks.push(mark("code"));
            self.nodes.push(Node::text(s, marks));
        }
    }

    /// A piece kept as its Markdown source.
    #[cfg(feature = "standin")]
    pub(crate) fn chip(&mut self, source: &str) {
        let mut attrs = Attrs::new();
        attrs.insert("source".into(), serde_json::Value::String(source.into()));
        self.nodes.push(Node::elem("markdownInline", attrs, Vec::new()));
    }

    /// A line break inside the line.
    pub(crate) fn hard_break(&mut self) {
        self.nodes.push(Node::elem("hardBreak", Attrs::new(), Vec::new()));
    }

    /// A line end of the source (see [`SOFT`]).
    #[cfg(feature = "standin")]
    pub(crate) fn soft_break(&mut self) {
        self.nodes.push(Node::elem(SOFT, Attrs::new(), Vec::new()));
    }

    /// A mark opens.
    #[cfg(feature = "standin")]
    pub(crate) fn push(&mut self, m: Mark) {
        self.open.push(m);
    }

    /// The innermost open mark of `kind` closes.
    #[cfg(feature = "standin")]
    pub(crate) fn pop(&mut self, kind: &str) {
        if let Some(i) = self.open.iter().rposition(|m| m.kind == kind) {
            self.open.remove(i);
        }
    }

    /// The open marks become `marks` (a reader that works them out for
    /// itself: HTML's).
    pub(crate) fn set(&mut self, marks: Vec<Mark>) {
        self.open = marks;
    }

    /// The last node is text ending in a space.
    pub(crate) fn ends_with_space(&self) -> bool {
        self.nodes.last().and_then(|n| n.text.as_deref()).is_some_and(|t| t.ends_with(' '))
    }

    /// A mark of `kind` is open.
    #[cfg(feature = "standin")]
    pub(crate) fn has(&self, kind: &str) -> bool {
        self.open.iter().any(|m| m.kind == kind)
    }

    /// Nothing read yet.
    pub(crate) fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// The last node is a break (or there is none): a break now would
    /// make an empty line.
    pub(crate) fn at_line_start(&self) -> bool {
        self.nodes.last().is_none_or(|n| n.kind == "hardBreak")
    }

    /// The open marks, one of each kind (the innermost link wins).
    fn marks(&self) -> Vec<Mark> {
        let mut out: Vec<Mark> = Vec::new();
        for m in &self.open {
            match out.iter_mut().find(|o| o.kind == m.kind) {
                Some(o) => *o = m.clone(),
                None => out.push(m.clone()),
            }
        }
        out
    }

    /// The line's nodes as read (line ends still [`SOFT`]).
    pub(crate) fn nodes(self) -> Vec<Node> {
        self.nodes
    }
}

/// The line as the document holds it: neighbours with the same marks
/// joined, bare addresses linked, `==words==` highlighted, no break or
/// blank at either end.
pub(crate) fn finish(nodes: Vec<Node>) -> Vec<Node> {
    let joined = Node::elem("paragraph", Attrs::new(), nodes).normalized().content;
    let mut out = Vec::new();
    for n in joined {
        if n.is_text() && !has(&n, "code") {
            for piece in highlighted(n) {
                if has(&piece, "link") { out.push(piece) } else { out.extend(linked(piece)) }
            }
        } else {
            out.push(n);
        }
    }
    trim(&mut out);
    Node::elem("paragraph", Attrs::new(), out).normalized().content
}

/// The line cut at its source's line ends ([`SOFT`]), each piece finished.
#[cfg(feature = "standin")]
pub(crate) fn split_soft(nodes: Vec<Node>) -> Vec<Vec<Node>> {
    let mut out = vec![Vec::new()];
    for n in nodes {
        if n.kind == SOFT {
            out.push(Vec::new());
        } else if let Some(last) = out.last_mut() {
            last.push(n);
        }
    }
    out.into_iter().map(finish).collect()
}

/// The line with its source's line ends as `with` (a hard break, or
/// None: a space), finished.
#[cfg(feature = "standin")]
pub(crate) fn join_soft(nodes: Vec<Node>, with: Option<&str>) -> Vec<Node> {
    let nodes = nodes
        .into_iter()
        .map(|n| match (n.kind == SOFT, with) {
            (true, Some(kind)) => Node::elem(kind, Attrs::new(), Vec::new()),
            (true, None) => Node::text(" ", Vec::new()),
            _ => n,
        })
        .collect();
    finish(nodes)
}

fn has(n: &Node, kind: &str) -> bool {
    n.marks.iter().any(|m| m.kind == kind)
}

/// Breaks and blanks at the line's ends go (a paragraph never starts or
/// ends with one in the editor).
fn trim(nodes: &mut Vec<Node>) {
    while nodes.last().is_some_and(|n| n.kind == "hardBreak") {
        nodes.pop();
    }
    while nodes.first().is_some_and(|n| n.kind == "hardBreak") {
        nodes.remove(0);
    }
    if let Some(t) = nodes.last_mut().and_then(|n| n.text.as_mut()) {
        t.truncate(t.trim_end_matches([' ', '\t', '\n']).len());
    }
    if let Some(t) = nodes.first_mut().and_then(|n| n.text.as_mut()) {
        *t = t.trim_start_matches([' ', '\t', '\n']).to_string();
    }
    nodes.retain(|n| n.text.as_deref() != Some(""));
}

/// A text node with its `==words==` highlighted (the web editor's paste
/// rule): the signs go, the words between take the mark.
fn highlighted(n: Node) -> Vec<Node> {
    let text = n.text.clone().unwrap_or_default();
    let mut out = Vec::new();
    let mut rest = text.as_str();
    while let Some(a) = rest.find("==") {
        let after = &rest[a + 2..];
        // Words between the signs, on the signs' line, not starting or
        // ending with a blank or another sign.
        let Some(b) = after.find("==") else { break };
        let inner = &after[..b];
        let ok = !inner.is_empty()
            && !inner.starts_with([' ', '='])
            && !inner.ends_with([' ', '='])
            && !after[b + 2..].starts_with('=');
        if !ok {
            out.push(Node::text(&rest[..a + 2], n.marks.clone()));
            rest = after;
            continue;
        }
        out.push(Node::text(&rest[..a], n.marks.clone()));
        let mut marks = n.marks.clone();
        if !marks.iter().any(|m| m.kind == "highlight") {
            marks.push(mark("highlight"));
        }
        out.push(Node::text(inner, marks));
        rest = &after[b + 2..];
    }
    out.push(Node::text(rest, n.marks.clone()));
    out.retain(|p| p.text.as_deref() != Some(""));
    out
}

/// A text node with its bare addresses linked, as GitHub's Markdown
/// does: `https://…`, `http://…`, `www.…` (linked as http) and mail
/// addresses (as mailto).
fn linked(n: Node) -> Vec<Node> {
    let text = n.text.clone().unwrap_or_default();
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut done = 0;
    let mut i = 0;
    while i < bytes.len() {
        let found = if text.is_char_boundary(i) { address_at(&text, i) } else { None };
        let Some((start, end, href)) = found.filter(|f| f.0 >= done) else {
            i += 1;
            continue;
        };
        out.push(Node::text(&text[done..start], n.marks.clone()));
        let mut marks = n.marks.clone();
        marks.push(link(&href));
        out.push(Node::text(&text[start..end], marks));
        done = end;
        i = end;
    }
    out.push(Node::text(&text[done..], n.marks.clone()));
    out.retain(|p| p.text.as_deref() != Some(""));
    out
}

/// An address starting at byte `i` of `text`: where it starts and ends,
/// and what it links to. A mail address is found at its `@` and reaches
/// back over its name.
fn address_at(text: &str, i: usize) -> Option<(usize, usize, String)> {
    let rest = &text[i..];
    let before = text[..i].chars().next_back();
    let word_before = before.is_some_and(|c| c.is_alphanumeric());
    for (prefix, scheme) in [("https://", ""), ("http://", ""), ("www.", "http://")] {
        if !word_before && starts_with_ignoring_case(rest, prefix) {
            let len = web_address_len(rest);
            if len > prefix.len() {
                return Some((i, i + len, format!("{scheme}{}", &rest[..len])));
            }
        }
    }
    if let Some(after) = rest.strip_prefix('@') {
        let name = text[..i].chars().rev().take_while(|c| mail_name(*c)).map(char::len_utf8).sum::<usize>();
        let host: usize = after.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '.').count();
        let host_str = after[..host].trim_end_matches(['.', '-']);
        let dotted = host_str.contains('.') && !host_str.starts_with('.') && !host_str.contains("..");
        let start = i - name;
        let free = text[..start].chars().next_back().is_none_or(|c| !mail_name(c) && c != '/' && c != ':');
        if name > 0 && dotted && free {
            let end = i + 1 + host_str.len();
            return Some((start, end, format!("mailto:{}", &text[start..end])));
        }
    }
    None
}

fn starts_with_ignoring_case(s: &str, prefix: &str) -> bool {
    s.len() >= prefix.len() && s.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes())
}

fn mail_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '%' | '+' | '-')
}

/// How many bytes of `s` a web address at its start takes: up to a
/// blank or `<`, without the sentence's punctuation after it (a closing
/// bracket stays when the address opened one).
fn web_address_len(s: &str) -> usize {
    let mut end =
        s.find(|c: char| c.is_whitespace() || c == '<' || c == '\u{2028}' || c == '\u{FFFC}').unwrap_or(s.len());
    loop {
        let a = &s[..end];
        let Some(last) = a.chars().next_back() else { break };
        let unbalanced = last == ')' && a.matches(')').count() > a.matches('(').count();
        if matches!(last, '.' | ',' | ';' | ':' | '!' | '?' | '\'' | '"' | '*' | '_' | '~') || unbalanced {
            end -= last.len_utf8();
        } else {
            break;
        }
    }
    end
}
