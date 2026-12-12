//! The composer's formatting: the marks of the edit menu's Format
//! (as Telegram's: chosen over selected words) put into the draft as
//! Markdown (what a message is written in, markdown.rs reads it
//! back), and formatted text pasted from another app written as
//! Markdown. Both apps hand over the draft and the selection in UTF-16
//! units (what UIKit's and Compose's text fields count in) and draw what
//! comes back; nothing of it is decided twice.

use hearth_core_notes::blocks::Kind;
use hearth_core_notes::lines::{BREAK, CHIP, Line, Run};
use hearth_core_notes::paste::{Clip, local_lines};

/// A mark of the edit menu's Format. Underline and spoilers are left
/// out: a message's Markdown (markdown.rs, as the web's) has neither.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// `**words**`
    Bold,
    /// `_words_`
    Italic,
    /// `~~words~~`
    Strike,
    /// `` `words` ``, or a fenced block for several lines.
    Code,
    /// `[words](https://)`, the caret where the address goes.
    Link,
    /// `> ` before each line.
    Quote,
}

/// The draft after a mark: its text and the selection, in UTF-16 units.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edited {
    /// The draft.
    pub text: String,
    /// Where the selection starts.
    pub start: u32,
    /// Where it ends (the caret, when it equals `start`).
    pub end: u32,
}

/// Puts `mark` into `text` at the selection `start..end` (UTF-16 units;
/// clamped to the text). The marks around words take them back off when
/// they are already there (pressed twice, nothing is left over); the
/// line marks do the same when every line has them.
pub fn format(text: &str, start: u32, end: u32, mark: Format) -> Edited {
    let units: Vec<u16> = text.encode_utf16().collect();
    let n = units.len();
    let (a, b) = {
        let (a, b) = (start as usize, end as usize);
        (a.min(b).min(n), a.max(b).min(n))
    };
    let sel = String::from_utf16_lossy(&units[a..b]);
    match mark {
        Format::Bold => wrap(&units, a, b, "**"),
        Format::Italic => wrap(&units, a, b, "_"),
        Format::Strike => wrap(&units, a, b, "~~"),
        Format::Code if sel.contains('\n') => {
            let fenced = format!("```\n{}\n```", sel.trim_end_matches('\n'));
            let inner_start = a + 4;
            let inner_end = inner_start + sel.trim_end_matches('\n').encode_utf16().count();
            splice(&units, a, b, &fenced, inner_start, inner_end)
        }
        Format::Code => wrap(&units, a, b, "`"),
        Format::Link => {
            let inserted = format!("[{sel}](https://)");
            // Words chosen: the caret where the address goes; none: in the
            // brackets, for the words.
            let caret = if sel.is_empty() { a + 1 } else { a + inserted.encode_utf16().count() - 1 };
            splice(&units, a, b, &inserted, caret, caret)
        }
        Format::Quote => prefix_lines(&units, a, b, "> "),
    }
}

/// The selection between two marks; taken back off when it already
/// stands between them. An empty selection gets both, the caret between.
fn wrap(units: &[u16], a: usize, b: usize, mark: &str) -> Edited {
    let m: Vec<u16> = mark.encode_utf16().collect();
    let k = m.len();
    let around = a >= k && b + k <= units.len() && units[a - k..a] == m[..] && units[b..b + k] == m[..];
    if around {
        let mut out = units[..a - k].to_vec();
        out.extend_from_slice(&units[a..b]);
        out.extend_from_slice(&units[b + k..]);
        return edited(out, a - k, b - k);
    }
    let mut out = units[..a].to_vec();
    out.extend_from_slice(&m);
    out.extend_from_slice(&units[a..b]);
    out.extend_from_slice(&m);
    out.extend_from_slice(&units[b..]);
    edited(out, a + k, b + k)
}

/// `inserted` in place of `a..b`, the selection then `s..e`.
fn splice(units: &[u16], a: usize, b: usize, inserted: &str, s: usize, e: usize) -> Edited {
    let mut out = units[..a].to_vec();
    out.extend(inserted.encode_utf16());
    out.extend_from_slice(&units[b..]);
    edited(out, s, e)
}

/// `mark` before every line the selection touches (the caret's line for
/// none); taken off every one when they all have it. The selection then
/// covers the lines.
fn prefix_lines(units: &[u16], a: usize, b: usize, mark: &str) -> Edited {
    const NL: u16 = b'\n' as u16;
    let first = units[..a].iter().rposition(|&u| u == NL).map_or(0, |i| i + 1);
    let last = units[b..].iter().position(|&u| u == NL).map_or(units.len(), |i| b + i);
    let block = String::from_utf16_lossy(&units[first..last]);
    let lines: Vec<&str> = block.split('\n').collect();
    let all = lines.iter().all(|l| l.starts_with(mark));
    let changed: Vec<String> =
        lines.iter().map(|l| if all { l[mark.len()..].to_string() } else { format!("{mark}{l}") }).collect();
    let joined = changed.join("\n");
    let len = joined.encode_utf16().count();
    let mut out = units[..first].to_vec();
    out.extend(joined.encode_utf16());
    out.extend_from_slice(&units[last..]);
    // One empty line marked: the caret after the mark, to write the item.
    if a == b && lines.len() == 1 && lines[0].is_empty() {
        return edited(out, first + len, first + len);
    }
    edited(out, first, first + len)
}

fn edited(units: Vec<u16>, s: usize, e: usize) -> Edited {
    Edited { text: String::from_utf16_lossy(&units), start: s as u32, end: e as u32 }
}

/// What another app copied, written as a message's Markdown: its HTML
/// read by the web editor's rules (Notes' paste, hearth-core-notes), the
/// marks the chat draws kept (bold, italic, struck, code, links, lists,
/// tasks, quotes, headings, code blocks, tables) and the rest dropped.
/// None when the clipboard holds no formatting: the app pastes the text
/// as it is.
pub fn pasted_markdown(text: &str, html: &str) -> Option<String> {
    if html.trim().is_empty() {
        return None;
    }
    let lines = local_lines(&Clip { text, html, plain: false });
    let formatted =
        lines.iter().any(|l| !matches!(l.kind, Kind::Paragraph) || l.quote > 0 || l.runs.iter().any(marked));
    if !formatted {
        return None;
    }
    let mut out: Vec<String> = Vec::new();
    let mut prev: Option<&Line> = None;
    for l in &lines {
        // Paragraphs and blocks apart by an empty line; a list's items,
        // a quote's lines and a table's rows run on.
        if let Some(p) = prev {
            let runs_on =
                (is_item(p) && is_item(l)) || (p.quote > 0 && l.quote > 0 && p.quote == l.quote && !is_item(l));
            if !runs_on {
                out.push(String::new());
            }
        }
        let quote = "> ".repeat(l.quote as usize);
        let body = line_markdown(l);
        out.extend(body.lines().map(|b| format!("{quote}{b}")));
        if body.is_empty() {
            out.push(quote.trim_end().to_string());
        }
        prev = Some(l);
    }
    let md = out.join("\n").trim_matches('\n').to_string();
    (!md.is_empty()).then_some(md)
}

/// A run has a mark the chat draws.
fn marked(r: &Run) -> bool {
    r.bold || r.italic || r.strike || r.code || !r.link.is_empty()
}

fn is_item(l: &Line) -> bool {
    matches!(l.kind, Kind::Bullet | Kind::Ordered | Kind::Task)
}

/// One line as Markdown (without its quote marks).
fn line_markdown(l: &Line) -> String {
    let indent = "  ".repeat(l.depth.saturating_sub(1) as usize);
    let words = runs_markdown(&l.runs);
    match l.kind {
        Kind::Heading => format!("{} {words}", "#".repeat(l.level.clamp(1, 6) as usize)),
        Kind::Bullet => format!("{indent}- {words}"),
        Kind::Ordered => format!("{indent}1. {words}"),
        Kind::Task => format!("{indent}- [{}] {words}", if l.checked { "x" } else { " " }),
        Kind::Code => {
            let code: String = l.runs.iter().map(|r| r.text.replace(BREAK, "\n")).collect();
            format!("```{}\n{}\n```", l.language, code.trim_end_matches('\n'))
        }
        Kind::Rule => "---".into(),
        Kind::Table => table_markdown(l),
        Kind::Image | Kind::Attachment if l.src.starts_with("https://") || l.src.starts_with("http://") => {
            let name = if l.name.is_empty() { &l.src } else { &l.name };
            format!("[{}]({})", escape(name), l.src)
        }
        Kind::Markdown | Kind::Opaque => l.text.clone(),
        _ => words,
    }
}

/// A table's rows, its first row the header (GitHub's tables).
fn table_markdown(l: &Line) -> String {
    let mut rows: Vec<String> = Vec::new();
    for (i, row) in l.table.iter().enumerate() {
        let cells: Vec<String> = row.iter().map(|c| runs_markdown(&c.runs).replace('|', "\\|")).collect();
        rows.push(format!("| {} |", cells.join(" | ")));
        if i == 0 {
            let rule: Vec<&str> = row
                .iter()
                .map(|c| match c.align.as_str() {
                    "left" => ":---",
                    "center" => ":---:",
                    "right" => "---:",
                    _ => "---",
                })
                .collect();
            rows.push(format!("| {} |", rule.join(" | ")));
        }
    }
    rows.join("\n")
}

/// Runs as inline Markdown: each run's marks around its words (spaces at
/// a run's ends kept outside them, where Markdown wants them).
fn runs_markdown(runs: &[Run]) -> String {
    let mut out = String::new();
    for r in runs {
        let text: String = r.text.chars().filter(|c| *c != CHIP).map(|c| if c == BREAK { '\n' } else { c }).collect();
        if text.trim().is_empty() {
            out.push_str(&text);
            continue;
        }
        let lead = &text[..text.len() - text.trim_start().len()];
        let tail = &text[text.trim_end().len()..];
        let core = text.trim();
        let mut w = if r.code { format!("`{core}`") } else { escape(core) };
        if r.strike {
            w = format!("~~{w}~~");
        }
        if r.italic {
            w = format!("_{w}_");
        }
        if r.bold {
            w = format!("**{w}**");
        }
        if !r.link.is_empty() {
            w = format!("[{w}]({})", r.link);
        }
        out.push_str(lead);
        out.push_str(&w);
        out.push_str(tail);
    }
    out
}

/// Plain words kept plain: the characters Markdown would read as marks.
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '*' | '_' | '`' | '[' | ']' | '~' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `text` with `|` marking the selection's ends (one `|`: the caret).
    fn at(marked: &str) -> (String, u32, u32) {
        let first = marked.find('|').unwrap();
        let text = marked.replacen('|', "", 1);
        let second = text.find('|');
        let text = text.replacen('|', "", 1);
        let s = marked[..first].encode_utf16().count() as u32;
        let e = second.map_or(s, |i| text[..i].encode_utf16().count() as u32);
        (text, s, e)
    }

    /// The edit written back with `|` at the selection's ends.
    fn shown(e: &Edited) -> String {
        let u: Vec<u16> = e.text.encode_utf16().collect();
        let (s, t) = (e.start as usize, e.end as usize);
        let mut out = String::from_utf16_lossy(&u[..s]);
        out.push('|');
        if t > s {
            out.push_str(&String::from_utf16_lossy(&u[s..t]));
            out.push('|');
        }
        out.push_str(&String::from_utf16_lossy(&u[t..]));
        out
    }

    fn run(marked: &str, f: Format) -> String {
        let (t, s, e) = at(marked);
        shown(&format(&t, s, e, f))
    }

    #[test]
    fn marks_go_round_the_words_and_come_off_again() {
        assert_eq!(run("say |hello| now", Format::Bold), "say **|hello|** now");
        assert_eq!(run("say **|hello|** now", Format::Bold), "say |hello| now");
        assert_eq!(run("say |hello| now", Format::Italic), "say _|hello|_ now");
        assert_eq!(run("run |ls -l|", Format::Code), "run `|ls -l|`");
        assert_eq!(run("a |", Format::Bold), "a **|**", "no words: both marks, the caret between");
    }

    #[test]
    fn code_of_several_lines_is_a_block() {
        assert_eq!(run("|fn a()\nfn b()|", Format::Code), "```\n|fn a()\nfn b()|\n```");
    }

    #[test]
    fn a_link_leaves_the_caret_where_the_address_goes() {
        assert_eq!(run("see |the docs|", Format::Link), "see [the docs](https://|)");
        assert_eq!(run("see |", Format::Link), "see [|](https://)");
    }

    #[test]
    fn quotes_mark_each_line_and_come_off() {
        assert_eq!(run("one\ntw|o\nthr|ee\nfour", Format::Quote), "one\n|> two\n> three|\nfour");
        assert_eq!(run("|> two\n> three|", Format::Quote), "|two\nthree|");
        assert_eq!(run("he sa|id", Format::Quote), "|> he said|");
        assert_eq!(run("|", Format::Quote), "> |", "an empty draft: the caret after the mark");
        assert_eq!(run("a |b|", Format::Strike), "a ~~|b|~~");
    }

    #[test]
    fn utf16_units_count_as_the_apps_do() {
        // An emoji is two UTF-16 units: the selection after it stays on the word.
        assert_eq!(run("😀 |hi|", Format::Bold), "😀 **|hi|**");
    }

    #[test]
    fn formatted_html_pastes_as_markdown() {
        let html = "<p>Meet <b>at ten</b>, see <a href=\"https://example.com/a\">the map</a> and <i>bring</i> <code>tea</code>.</p>\
                    <ul><li>one</li><li>two</li></ul><blockquote><p>quoted</p></blockquote>";
        let md = pasted_markdown("Meet at ten", html).unwrap();
        assert_eq!(
            md,
            "Meet **at ten**, see [the map](https://example.com/a) and _bring_ `tea`.\n\n- one\n- two\n\n> quoted"
        );
    }

    #[test]
    fn plain_words_paste_as_they_are() {
        assert_eq!(pasted_markdown("hello", ""), None);
        assert_eq!(pasted_markdown("hello *there*", "<p>hello *there*</p>"), None, "no formatting: the text itself");
    }

    #[test]
    fn a_table_pastes_as_githubs() {
        let html = "<table><tr><th>Day</th><th>Time</th></tr><tr><td>Mon</td><td>10</td></tr></table>";
        let md = pasted_markdown("Day Time", html).unwrap();
        assert_eq!(md, "| Day | Time |\n| --- | --- |\n| Mon | 10 |");
    }
}
