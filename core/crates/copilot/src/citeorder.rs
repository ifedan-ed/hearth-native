//! An answer's citations numbered in the order a reader meets them: the
//! first source cited is [1], the next new one [2], and marks side by side
//! read upwards ("[1] [2]", never "[2] [1]").
//!
//! The chat numbers its sources once, as the tools find them, and the
//! model writes those numbers; they stay what Hearth stores, because the
//! model reads its earlier answers again on every turn. Each answer is
//! renumbered where it is read: the web does it in citeorder.ts, Hearth
//! in internal/copilot/citeorder, and the apps here, all held to the same
//! cases (tests/fixtures/citeorder.cases.json, copied from Hearth).
//!
//! What counts as a mark: "[3]" or "[1, 4]" outside code, not a link
//! "[3](...)", not a definition "[3]: ..." where a line starts, not
//! escaped, and not a reference whose definition the text holds.

use std::collections::{HashMap, HashSet};

/// One citation mark: its byte range in the text and its numbers.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Mark {
    start: usize,
    end: usize,
    nums: Vec<u32>,
}

/// The text with its citations numbered in reading order, and the order:
/// the number as written of each source shown (`order[0]` is the source
/// now shown as [1]). Numbers `known` does not hold stay as they are.
pub fn renumber(text: &str, known: impl Fn(u32) -> bool) -> (String, Vec<u32>) {
    if !text.contains('[') {
        return (text.to_string(), Vec::new());
    }
    let marks = find(text, &known);
    if marks.is_empty() {
        return (text.to_string(), Vec::new());
    }
    let mut shown: HashMap<u32, u32> = HashMap::new();
    let mut order = Vec::new();
    for m in &marks {
        for &n in &m.nums {
            if !shown.contains_key(&n) && known(n) {
                order.push(n);
                shown.insert(n, order.len() as u32);
            }
        }
    }
    // Each mark's new numbers, upwards and once each.
    let label: Vec<Vec<u32>> = marks
        .iter()
        .map(|m| {
            let mut v: Vec<u32> = m.nums.iter().map(|n| *shown.get(n).unwrap_or(n)).collect();
            v.sort_unstable();
            v.dedup();
            v
        })
        .collect();
    // Marks side by side (only spaces or tabs between) are one run, put in
    // order by their first number; the spaces between stay where they were.
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    let mut i = 0;
    while i < marks.len() {
        let mut j = i + 1;
        while j < marks.len() && text[marks[j - 1].end..marks[j].start].chars().all(|c| c == ' ' || c == '\t') {
            j += 1;
        }
        let mut run: Vec<&Vec<u32>> = label[i..j].iter().collect();
        run.sort_by_key(|l| l[0]);
        for (k, l) in (i..j).zip(run) {
            out.push_str(&text[at..marks[k].start]);
            out.push('[');
            out.push_str(&l.iter().map(u32::to_string).collect::<Vec<_>>().join(", "));
            out.push(']');
            at = marks[k].end;
        }
        i = j;
    }
    out.push_str(&text[at..]);
    (out, order)
}

/// The citation marks of `text`, in order: outside code, not a link and
/// not a defined reference, with at least one known number.
fn find(text: &str, known: &impl Fn(u32) -> bool) -> Vec<Mark> {
    let defined = definitions(text);
    let b = text.as_bytes();
    let mut out = Vec::new();
    for (from, to) in prose(text) {
        let mut i = from;
        while i < to {
            if b[i] != b'[' {
                i += 1;
                continue;
            }
            let Some((end, nums)) = mark_at(b, i, to) else {
                i += 1;
                continue;
            };
            let link = b.get(end) == Some(&b'(');
            let line_start = text[..i].rfind('\n').map(|p| p + 1).unwrap_or(0);
            let definition =
                b.get(end) == Some(&b':') && i - line_start <= 3 && b[line_start..i].iter().all(|c| *c == b' ');
            let escaped = i > 0 && b[i - 1] == b'\\';
            let cited = nums.iter().any(|n| known(*n)) && !(nums.len() == 1 && defined.contains(&nums[0]));
            if !link && !definition && !escaped && cited {
                out.push(Mark { start: i, end, nums });
            }
            i = end;
        }
    }
    out
}

/// "[12]" or "[1, 4]" at `i` (one to three digits each): its end and numbers.
fn mark_at(b: &[u8], i: usize, to: usize) -> Option<(usize, Vec<u32>)> {
    let mut nums = Vec::new();
    let mut j = i + 1;
    loop {
        let s = j;
        while j < to && b[j].is_ascii_digit() && j - s < 4 {
            j += 1;
        }
        if j == s || j - s > 3 {
            return None;
        }
        nums.push(std::str::from_utf8(&b[s..j]).ok()?.parse().ok()?);
        while j < to && (b[j] == b' ' || b[j] == b'\t') {
            j += 1;
        }
        match b.get(j) {
            Some(b']') if j < to => return Some((j + 1, nums)),
            Some(b',') if j < to => {
                j += 1;
                while j < to && (b[j] == b' ' || b[j] == b'\t') {
                    j += 1;
                }
            }
            _ => return None,
        }
    }
}

/// The numbers of reference definitions ("[3]: ..." at a line's start).
fn definitions(text: &str) -> HashSet<u32> {
    let mut out = HashSet::new();
    for line in text.lines() {
        let t = line.trim_start_matches(' ');
        if line.len() - t.len() > 3 {
            continue;
        }
        if let Some(rest) = t.strip_prefix('[')
            && let Some(close) = rest.find("]:")
            && (1..=3).contains(&close)
            && rest[..close].bytes().all(|c| c.is_ascii_digit())
        {
            out.insert(rest[..close].parse().unwrap_or(0));
        }
    }
    out
}

/// A code fence at a line's start: up to three spaces, then three or more
/// backticks or tildes. Answers the fence.
fn fence(line: &str) -> Option<&str> {
    let t = line.trim_start_matches(' ');
    if line.len() - t.len() > 3 {
        return None;
    }
    let c = t.chars().next()?;
    if c != '`' && c != '~' {
        return None;
    }
    let n = t.chars().take_while(|x| *x == c).count();
    (n >= 3).then(|| &t[..n])
}

/// The text's stretches outside code, as byte ranges: fenced blocks (to
/// their closing fence, or the end) and inline code spans are left out.
pub(crate) fn prose(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut from = 0;
    let mut open: Option<String> = None;
    let mut pos = 0;
    while pos <= text.len() {
        let end = text[pos..].find('\n').map(|e| pos + e).unwrap_or(text.len());
        let line = &text[pos..end];
        if let Some(f) = fence(line) {
            match &open {
                None => {
                    out.extend(inline(text, from, pos));
                    open = Some(f.to_string());
                }
                Some(o) => {
                    let rest = &line.trim_start_matches(' ')[f.len()..];
                    if f.starts_with(&o[..1]) && f.len() >= o.len() && rest.trim().is_empty() {
                        open = None;
                        from = end;
                    }
                }
            }
        }
        pos = end + 1;
    }
    if open.is_none() {
        out.extend(inline(text, from, text.len()));
    }
    out
}

/// `text[from..to]` split around its inline code spans: a run of
/// backticks to the next run of the same length.
fn inline(text: &str, from: usize, to: usize) -> Vec<(usize, usize)> {
    let b = text.as_bytes();
    let ticks = |i: usize| b[i..to].iter().take_while(|c| **c == b'`').count();
    let mut out = Vec::new();
    let mut start = from;
    let mut i = from;
    while i < to {
        if b[i] != b'`' {
            i += 1;
            continue;
        }
        let n = ticks(i);
        let mut close = None;
        let mut j = i + n;
        while j < to {
            if b[j] != b'`' {
                j += 1;
                continue;
            }
            let k = ticks(j);
            if k == n {
                close = Some(j + k);
                break;
            }
            j += k;
        }
        match close {
            None => i += n,
            Some(c) => {
                out.push((start, i));
                start = c;
                i = c;
            }
        }
    }
    out.push((start, to));
    out
}
