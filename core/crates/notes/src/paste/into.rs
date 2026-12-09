//! Pasted lines put into a page at the caret, as the web editor fits a
//! paste into the text it lands in:
//!   - one pasted line of text joins the line it is pasted into (its
//!     words and marks; the line stays what it was), and an empty line
//!     becomes what was pasted (a heading, an item);
//!   - several lines split the line at the caret: a first and a last
//!     pasted paragraph join the line's two halves, anything else (a
//!     heading, a list, a table) stands on lines of its own between them;
//!   - plain paragraphs pasted into a list item are items of that list;
//!     everything pasted into a quote is in the quote;
//!   - in code, the text goes in as it is.
//!
//! Offsets are UTF-16 units of the line's text, as both platforms' text
//! views count (a hard break and a chip are one unit each).

use crate::blocks::Kind;
use crate::lines::{BREAK, Line, Run};

/// A line after a paste.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Pasted {
    /// The lines that take the place of the line pasted into.
    pub lines: Vec<Line>,
    /// Which of them the caret is in.
    pub caret_line: u32,
    /// Where in it (UTF-16 units).
    pub caret: u32,
}

/// A title after a paste.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PastedTitle {
    /// The title now.
    pub title: String,
    /// Lines to put in at the page's start.
    pub lines: Vec<Line>,
    /// The caret stays in the title (at `caret`); else it is in
    /// `lines[caret_line]` at `caret`.
    pub in_title: bool,
    /// The line the caret is in, when not in the title.
    pub caret_line: u32,
    /// Where the caret is (UTF-16 units).
    pub caret: u32,
}

/// `pasted` (the clipboard as lines) put over `from..to` of `target`
/// (UTF-16 units of its text; equal: at the caret). `text` is the
/// clipboard's text, which code takes as it is.
pub fn into_line(target: &Line, from: u32, to: u32, pasted: Vec<Line>, text: &str) -> Pasted {
    let (from, to) = (from.min(to) as usize, from.max(to) as usize);
    // Code takes text as it is, line ends and all.
    if matches!(target.kind, Kind::Code | Kind::Markdown) {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let (head, rest) = split(&target.runs, from);
        let (_, tail) = split(&rest, to.saturating_sub(from));
        let caret = len16(&head) + text.encode_utf16().count();
        let mut line = target.clone();
        line.runs = joined(head, vec![Run { text, ..Default::default() }], tail);
        return Pasted { lines: vec![line], caret_line: 0, caret: caret as u32 };
    }
    if !target.kind.has_text() {
        // A picture, a table, a rule: the paste goes after it.
        return after_block(target, pasted);
    }
    let (head, rest) = split(&target.runs, from);
    let (_, tail) = split(&rest, to.saturating_sub(from));
    fit(target, head, tail, pasted)
}

/// The paste after a line that holds no text.
fn after_block(target: &Line, pasted: Vec<Line>) -> Pasted {
    let mut out = vec![target.clone()];
    out.extend(pasted.into_iter().map(|mut l| {
        l.quote += target.quote;
        l
    }));
    end_at_text(out)
}

/// The caret at the end of the last line, a line of text (an empty
/// paragraph is added after a table or a rule, to go on typing in).
fn end_at_text(mut out: Vec<Line>) -> Pasted {
    if out.last().is_none_or(|l| !l.kind.has_text()) {
        let quote = out.last().map_or(0, |l| l.quote);
        out.push(Line { level: 1, quote, ..Default::default() });
    }
    let caret = out.last().map_or(0, |l| len16(&l.runs));
    Pasted { caret_line: out.len() as u32 - 1, caret: caret as u32, lines: out }
}

/// `pasted` between the two halves of `target`.
fn fit(target: &Line, head: Vec<Run>, tail: Vec<Run>, mut pasted: Vec<Line>) -> Pasted {
    if pasted.is_empty() {
        let caret = len16(&head);
        let mut line = target.clone();
        line.runs = joined(head, Vec::new(), tail);
        return Pasted { lines: vec![line], caret_line: 0, caret: caret as u32 };
    }
    let item = target.kind.is_item() && !target.cont;
    // Plain paragraphs pasted into an item are items of its list.
    let adopt = item && pasted.iter().all(is_body);
    // One line of text pasted into a line with words joins it.
    let one = pasted.len() == 1
        && pasted[0].kind.has_text()
        && !matches!(pasted[0].kind, Kind::Code | Kind::Markdown)
        && !(head.is_empty() && tail.is_empty());
    for l in &mut pasted {
        if adopt {
            l.kind = target.kind;
            l.depth = target.depth;
        } else if (item || target.cont) && l.depth > 0 {
            // A list pasted into an item hangs at the item's level.
            l.depth += target.depth.saturating_sub(1);
        }
        l.quote += target.quote;
    }
    // A pasted line that joins a half of the target: body text (which
    // every adopted line was), or the one line.
    let joins = |l: &Line| one || adopt || is_body_at(l, target.quote);
    // The part of the target that is still its line keeps what it
    // carries; a second part is a new line of its kind.
    let part = |runs: Vec<Run>, original: bool| {
        let mut l = target.clone();
        l.runs = runs;
        if !original {
            l.carry = String::new();
            l.checked = false;
        }
        l
    };
    let mut out: Vec<Line> = Vec::new();
    // The head, with the first pasted line when that joins it. An empty
    // line pasted into is the head too: it stays what it was (a heading,
    // an item) around body text.
    let empty = head.is_empty() && tail.is_empty();
    let mut end = len16(&head);
    if !head.is_empty() || (empty && joins(&pasted[0])) {
        if joins(&pasted[0]) {
            let first = pasted.remove(0);
            end += len16(&first.runs);
            out.push(part(joined(head, first.runs, Vec::new()), true));
        } else {
            out.push(part(head, true));
        }
    }
    let target_used = !out.is_empty();
    if pasted.is_empty() {
        // All of the paste joined the head: the tail follows on its line.
        if let Some(l) = out.first_mut() {
            l.runs.extend(tail);
        }
        return Pasted { lines: out, caret_line: 0, caret: end as u32 };
    }
    if !tail.is_empty() && pasted.last().is_some_and(joins) {
        // The last pasted line and the tail are one line.
        let last = pasted.pop().unwrap_or_default();
        out.extend(pasted);
        let caret = len16(&last.runs);
        out.push(part(joined(last.runs, Vec::new(), tail), !target_used));
        return Pasted { caret_line: out.len() as u32 - 1, caret: caret as u32, lines: out };
    }
    out.extend(pasted);
    if tail.is_empty() {
        return end_at_text(out);
    }
    // The tail on a line of its own; the caret where the paste ended.
    let last = out.last().filter(|l| l.kind.has_text()).map(|l| len16(&l.runs));
    let (caret_line, caret) = match last {
        Some(at) => (out.len() - 1, at),
        None => (out.len(), 0),
    };
    out.push(part(tail, !target_used));
    Pasted { lines: out, caret_line: caret_line as u32, caret: caret as u32 }
}

/// `pasted` (the clipboard as lines) put over `from..to` of the page's
/// title (UTF-16 units): the first pasted line's words go into the
/// title, the rest are the page's first lines.
pub fn into_title(title: &str, from: u32, to: u32, mut pasted: Vec<Line>) -> PastedTitle {
    let units: Vec<u16> = title.encode_utf16().collect();
    let (from, to) = ((from.min(to) as usize).min(units.len()), (from.max(to) as usize).min(units.len()));
    let (before, after) = (String::from_utf16_lossy(&units[..from]), String::from_utf16_lossy(&units[to..]));
    let wordy = pasted.first().is_some_and(|l| l.kind.has_text() && !matches!(l.kind, Kind::Code | Kind::Markdown));
    let words = if wordy { title_words(&pasted.remove(0).runs) } else { String::new() };
    let caret = before.encode_utf16().count() + words.encode_utf16().count();
    let title = format!("{before}{words}{after}");
    if pasted.is_empty() {
        return PastedTitle { title, lines: Vec::new(), in_title: true, caret_line: 0, caret: caret as u32 };
    }
    let end = end_at_text(pasted);
    PastedTitle { title, lines: end.lines, in_title: false, caret_line: end.caret_line, caret: end.caret }
}

/// A line's words on one line, for the title: breaks as spaces, a chip
/// as its source.
fn title_words(runs: &[Run]) -> String {
    runs.iter().map(|r| if r.chip.is_empty() { r.text.replace(BREAK, " ") } else { r.chip.clone() }).collect()
}

/// Body text outside lists and quotes.
fn is_body(l: &Line) -> bool {
    is_body_at(l, 0)
}

/// Body text outside lists, in `quote` quotes.
fn is_body_at(l: &Line, quote: u32) -> bool {
    l.kind == Kind::Paragraph && l.depth == 0 && !l.cont && l.quote == quote
}

/// The length of runs in UTF-16 units.
fn len16(runs: &[Run]) -> usize {
    runs.iter().map(|r| r.text.encode_utf16().count()).sum()
}

/// Runs cut at `at` UTF-16 units (inside a pair of units: before it).
fn split(runs: &[Run], at: usize) -> (Vec<Run>, Vec<Run>) {
    let (mut head, mut tail) = (Vec::new(), Vec::new());
    let mut left = at;
    for r in runs {
        let len = r.text.encode_utf16().count();
        if left >= len {
            left -= len;
            head.push(r.clone());
        } else if left == 0 {
            tail.push(r.clone());
        } else {
            let mut units = 0;
            let cut = r.text.char_indices().find(|(_, c)| {
                let fits = units + c.len_utf16() <= left;
                units += c.len_utf16();
                !fits
            });
            let cut = cut.map_or(r.text.len(), |(i, _)| i);
            head.push(Run { text: r.text[..cut].to_string(), ..r.clone() });
            tail.push(Run { text: r.text[cut..].to_string(), ..r.clone() });
            left = 0;
        }
    }
    head.retain(|r| !r.text.is_empty());
    tail.retain(|r| !r.text.is_empty());
    (head, tail)
}

/// Three pieces of a line as one line's runs.
fn joined(mut a: Vec<Run>, b: Vec<Run>, c: Vec<Run>) -> Vec<Run> {
    a.extend(b);
    a.extend(c);
    a
}
