//! The part of an answer being written that can already be drawn as it
//! will look once finished.
//!
//! Half of a Markdown construct is not that construct: "**bold" without
//! its closing stars is two asterisks, "[a link](" is brackets, an open
//! code fence turns everything after it into code, a table's header
//! without its rule is a line of pipes. Drawn as they arrive they flash as
//! raw syntax and then snap into shape, so the unfinished end is held back
//! until it is whole and appears already formatted:
//!
//!   - a code fence until its closing fence;
//!   - a table until its header, rule and first row are whole, then whole
//!     rows only;
//!   - in the last line: inline code, emphasis (`*`, `**`, `_`, `__`,
//!     `~~`) and brackets (a link, a citation) until they close;
//!   - a last line that is only a block's marker ("-", "1.", "##", ">").
//!
//! Nothing before the unfinished end is ever held, so what is drawn only
//! grows; plain words are never held. The whole text replaces it when the
//! answer is done. One pass over the last lines: it runs whenever the
//! answer grows.

/// The part of `text` ready to draw.
pub fn ready(text: &str) -> &str {
    let cut = fence_cut(text);
    let cut = table_cut(text, cut);
    let cut = last_line_cut(text, cut);
    text[..cut].trim_end_matches([' ', '\t'])
}

/// Where an open code fence starts (everything from it waits), or the end.
fn fence_cut(text: &str) -> usize {
    let mut open: Option<(usize, char, usize)> = None;
    let mut pos = 0;
    for line in text.split_inclusive('\n') {
        let t = line.trim_start_matches(' ');
        let indent = line.len() - t.len();
        let c = t.chars().next().unwrap_or(' ');
        let n = if indent <= 3 && (c == '`' || c == '~') { t.chars().take_while(|x| *x == c).count() } else { 0 };
        if n >= 3 {
            match open {
                None => open = Some((pos, c, n)),
                Some((_, oc, on)) if oc == c && n >= on && t[n..].trim().is_empty() && line.ends_with('\n') => {
                    open = None
                }
                _ => {}
            }
        }
        pos += line.len();
    }
    open.map(|(at, _, _)| at).unwrap_or(text.len())
}

/// A line of a table: it starts with a pipe.
fn pipe_row(line: &str) -> bool {
    line.trim_start().starts_with('|')
}

/// A table being written: its lines held until the header, the rule and a
/// first row are whole; after that, a row still being written.
fn table_cut(text: &str, cut: usize) -> usize {
    let head = &text[..cut];
    // The table at the end: its lines, from the first pipe row of the run.
    let lines: Vec<(usize, &str)> = {
        let mut v = Vec::new();
        let mut pos = 0;
        for l in head.split_inclusive('\n') {
            v.push((pos, l));
            pos += l.len();
        }
        v
    };
    let mut start = lines.len();
    while start > 0 && pipe_row(lines[start - 1].1) {
        start -= 1;
    }
    if start == lines.len() {
        return cut;
    }
    let rows = &lines[start..];
    let whole = |l: &str| l.ends_with('\n');
    let rule = |l: &str| {
        let t = l.trim();
        !t.is_empty() && t.chars().all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t')) && t.contains('-')
    };
    // Header, rule and a first row, each whole: from then on only the row
    // being written waits.
    if rows.len() >= 3 && whole(rows[0].1) && rule(rows[1].1) && whole(rows[1].1) && whole(rows[2].1) {
        let last = rows[rows.len() - 1];
        return if whole(last.1) { cut } else { last.0 };
    }
    rows[0].0
}

/// The last line's unfinished end: an inline run still open, or a line
/// that is only a block's marker.
fn last_line_cut(text: &str, cut: usize) -> usize {
    let head = &text[..cut];
    let start = head.rfind('\n').map(|p| p + 1).unwrap_or(0);
    let line = &head[start..];
    let line = &line[..open_inline(line).unwrap_or(line.len())];
    // What is left of the line may be only its block's marker.
    if bare_marker(line) { start } else { start + line.len() }
}

/// A line that is only the start of a block, with nothing after it yet.
fn bare_marker(line: &str) -> bool {
    let t = line.trim();
    if t.is_empty() {
        return false;
    }
    matches!(t, "-" | "*" | "+" | ">" | "`" | "``" | "~" | "~~")
        || t.chars().all(|c| c == '#') && t.len() <= 6
        || t.chars().all(|c| c == '-' || c == '*' || c == '_' || c == '=')
        || (t.len() <= 10 && t.trim_end_matches(['.', ')']).chars().all(|c| c.is_ascii_digit()))
}

/// Where the first inline run still open in `line` starts (inline code,
/// emphasis, a bracket), if any.
fn open_inline(line: &str) -> Option<usize> {
    let b = line.as_bytes();
    // Open runs: (where, the marker).
    let mut open: Vec<(usize, &[u8])> = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == b'\\' {
            i += 2;
            continue;
        }
        if c == b'`' {
            let n = b[i..].iter().take_while(|x| **x == b'`').count();
            let close = find_run(b, i + n, b'`', n);
            match close {
                Some(e) => i = e,
                None => return Some(first_open(&open, i)),
            }
            continue;
        }
        if c == b'[' {
            open.push((i, b"["));
            i += 1;
            continue;
        }
        if c == b']' {
            if let Some(p) = open.iter().rposition(|(_, m)| *m == b"[") {
                let at = open[p].0;
                open.truncate(p);
                // "[...](": a link until its ")"; "[...]" at the very end
                // may still become one.
                if b.get(i + 1) == Some(&b'(') {
                    match line[i + 2..].find(')') {
                        Some(e) => i += 2 + e + 1,
                        None => return Some(first_open(&open, at)),
                    }
                    continue;
                }
                if i + 1 == b.len() && !is_citation(&line[at..=i]) {
                    return Some(first_open(&open, at));
                }
            }
            i += 1;
            continue;
        }
        if c == b'*' || c == b'_' || c == b'~' {
            let n = b[i..].iter().take_while(|x| **x == c).count();
            let run = &b[i..i + n];
            // "~" alone is not emphasis; "_" inside a word is not either.
            let word_inside = c == b'_' && i > 0 && b[i - 1].is_ascii_alphanumeric();
            let list_marker = c == b'*' && n == 1 && line[..i].trim().is_empty() && b.get(i + 1) == Some(&b' ');
            if (c == b'~' && n < 2) || word_inside || list_marker {
                i += n;
                continue;
            }
            if let Some(p) = open.iter().rposition(|(_, m)| *m == run) {
                open.truncate(p);
            } else {
                open.push((i, run));
            }
            i += n;
            continue;
        }
        i += 1;
    }
    open.first().map(|(at, _)| *at)
}

/// A citation mark "[3]" or "[1, 4]": whole once its "]" has come.
fn is_citation(s: &str) -> bool {
    let inner = &s[1..s.len() - 1];
    !inner.is_empty() && inner.split(',').all(|p| !p.trim().is_empty() && p.trim().bytes().all(|c| c.is_ascii_digit()))
}

fn first_open(open: &[(usize, &[u8])], at: usize) -> usize {
    open.first().map(|(o, _)| (*o).min(at)).unwrap_or(at)
}

/// The end of the next run of exactly `n` `c`s from `from`.
fn find_run(b: &[u8], from: usize, c: u8, n: usize) -> Option<usize> {
    let mut j = from;
    while j < b.len() {
        if b[j] != c {
            j += 1;
            continue;
        }
        let k = b[j..].iter().take_while(|x| **x == c).count();
        if k == n {
            return Some(j + k);
        }
        j += k;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::ready;

    #[test]
    fn plain_words_are_never_held() {
        assert_eq!(ready("From your garden plan"), "From your garden plan");
    }

    #[test]
    fn open_emphasis_waits_and_closed_shows() {
        assert_eq!(ready("Hello\n- **Tom"), "Hello\n");
        assert_eq!(ready("Hello\n- **Tomatoes:** south"), "Hello\n- **Tomatoes:** south");
        assert_eq!(ready("a *b"), "a");
        assert_eq!(ready("snake_case words"), "snake_case words");
    }

    #[test]
    fn a_line_that_is_only_a_marker_waits() {
        assert_eq!(ready("Intro\n\n-"), "Intro\n\n");
        assert_eq!(ready("Intro\n## "), "Intro\n");
        assert_eq!(ready("Intro\n12."), "Intro\n");
    }

    #[test]
    fn citations_and_links_wait_until_whole() {
        assert_eq!(ready("From your plan ["), "From your plan");
        assert_eq!(ready("From your plan [1"), "From your plan");
        assert_eq!(ready("From your plan [1]"), "From your plan [1]");
        assert_eq!(ready("See [the blog](https://blog"), "See");
        assert_eq!(ready("See [the blog](https://blog) now"), "See [the blog](https://blog) now");
        assert_eq!(ready("See [the blog]"), "See");
    }

    #[test]
    fn code_waits_until_closed() {
        assert_eq!(ready("Run `cargo"), "Run");
        assert_eq!(ready("Run `cargo` now"), "Run `cargo` now");
        assert_eq!(ready("Code:\n```rust\nfn main"), "Code:\n");
        assert_eq!(ready("Code:\n```rust\nfn main() {}\n```\nDone"), "Code:\n```rust\nfn main() {}\n```\nDone");
    }

    #[test]
    fn tables_show_from_their_first_whole_row() {
        assert_eq!(ready("Table:\n| a | b |\n| --"), "Table:\n");
        assert_eq!(ready("Table:\n| a | b |\n| - | - |\n| 1 | 2 |\n| 3"), "Table:\n| a | b |\n| - | - |\n| 1 | 2 |\n");
        assert_eq!(ready("| a | b |\n| - | - |\n| 1 | 2 |\n"), "| a | b |\n| - | - |\n| 1 | 2 |\n");
    }
}
