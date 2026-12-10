//! A message without Markdown's marks, on one line: what the chat list's
//! last line, a reply's quote and the pinned bar show (Hearth's
//! docs/talk-markdown.md, "The plain version").
//!
//! The rule is the server's `talk.PlainText` and the web's md/plain.ts,
//! step for step, and is held to the same cases as both
//! (testdata/plaintext.json, Hearth's internal/talk/testdata copied
//! unchanged): code keeps its characters; a link or picture leaves its
//! words; the signs that start a block (a quote, a heading, a bullet, a
//! number, a task's box), rules and a table's bars go. Character
//! references are not decoded, as there.
//!
//! Everything is read byte by byte and only ever cut at ASCII bytes, so
//! the pieces stay whole UTF-8.

/// The first of the stand-ins: private-use characters, one for each
/// escaped character or piece of code kept out of the reading while the
/// marks around it are taken away. Each names its piece by its place, so
/// a stand-in that goes with the text around it (inside a link's address)
/// takes nothing from the pieces after it. (The server uses one character
/// and counts; there the pieces after such a link shift by one.)
const HELD: u32 = 0xE000;
/// How many stand-ins there are (the private-use block's size); a text
/// with more pieces keeps the rest as typed.
const HELD_MANY: usize = 0x1900;

/// Keeps `piece` aside and gives its stand-in; None when there are no
/// stand-ins left.
fn keep(kept: &mut Vec<String>, piece: &str) -> Option<char> {
    let c = char::from_u32(HELD + u32::try_from(kept.len()).ok()?).filter(|_| kept.len() < HELD_MANY)?;
    kept.push(piece.to_owned());
    Some(c)
}

/// The piece `c` stands for.
fn kept_piece(kept: &[String], c: char) -> Option<&str> {
    let i = (c as u32).checked_sub(HELD)? as usize;
    kept.get(i).map(String::as_str)
}

/// `text` without its marks, on one line.
pub fn plain(text: &str) -> String {
    let mut kept: Vec<String> = Vec::new();
    let mut lines: Vec<String> = Vec::new();
    // The open fence's run of backticks or tildes; empty outside one.
    let mut fence = String::new();
    for l in text.split('\n') {
        let f = fence_run(l);
        match f {
            Some((run, rest)) if !fence.is_empty() && run.starts_with(&fence) && rest.trim().is_empty() => {
                fence.clear();
            }
            _ if !fence.is_empty() => match keep(&mut kept, l) {
                Some(c) => lines.push(c.to_string()),
                None => lines.push(l.to_owned()),
            },
            Some((run, _)) => fence = run.to_owned(),
            None => lines.push(plain_line(l, &mut kept)),
        }
    }
    // Each kept piece goes back where its stand-in is.
    let mut out = String::new();
    for c in lines.join(" ").chars() {
        match kept_piece(&kept, c) {
            Some(piece) => out.push_str(piece),
            None => out.push(c),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A line that opens or closes a fenced code block: its run of three or
/// more backticks or tildes after at most three spaces, and what follows.
fn fence_run(l: &str) -> Option<(&str, &str)> {
    let indent = l.bytes().take_while(|b| *b == b' ').count();
    if indent > 3 {
        return None;
    }
    let body = &l[indent..];
    let mark = *body.as_bytes().first()?;
    if mark != b'`' && mark != b'~' {
        return None;
    }
    let n = body.bytes().take_while(|b| *b == mark).count();
    (n >= 3).then(|| (&body[..n], &body[n..]))
}

/// Takes the marks from one line outside fenced code.
fn plain_line(l: &str, kept: &mut Vec<String>) -> String {
    let l = set_aside(l, kept);
    if is_rule(&l) {
        return String::new();
    }
    let l = &l[block_start(&l)..];
    let l = unlink(l);
    let l = unangle(&l);
    let l = l.replace("**", "").replace("__", "").replace("~~", "");
    unmark(&l).replace('|', " ")
}

/// Keeps escaped characters ("\*") and code spans out of the reading:
/// each becomes a stand-in. A code span is a whole run of backticks, at
/// least one character, and the next whole run of the same length; a run
/// with no such partner stays as typed.
fn set_aside(l: &str, kept: &mut Vec<String>) -> String {
    if !l.contains(['\\', '`']) {
        return l.to_owned();
    }
    let b = l.as_bytes();
    let mut out = String::with_capacity(l.len());
    let mut from = 0;
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && i + 1 < b.len() && b[i + 1].is_ascii_punctuation() {
            if let Some(c) = keep(kept, &l[i + 1..i + 2]) {
                out.push_str(&l[from..i]);
                out.push(c);
                from = i + 2;
            }
            i += 2;
            continue;
        }
        // A backtick straight after an escaped one opens nothing.
        if b[i] == b'`' && (i == 0 || b[i - 1] != b'`') {
            let n = b[i..].iter().take_while(|c| **c == b'`').count();
            match closing(b, i + n, n) {
                Some(end) => {
                    if let Some(c) = keep(kept, &l[i + n..end]) {
                        out.push_str(&l[from..i]);
                        out.push(c);
                        from = end + n;
                    }
                    i = end + n;
                }
                None => i += n,
            }
            continue;
        }
        i += 1;
    }
    out.push_str(&l[from..]);
    out
}

/// The run of exactly `n` backticks that ends a code span whose code
/// starts at `from` (one byte of it at least).
fn closing(b: &[u8], from: usize, n: usize) -> Option<usize> {
    let mut j = from + 1;
    while j < b.len() {
        if b[j] != b'`' {
            j += 1;
            continue;
        }
        let m = b[j..].iter().take_while(|c| **c == b'`').count();
        if m == n {
            return Some(j);
        }
        j += m;
    }
    None
}

/// A rule (three or more `-`, `*` or `_` with only spaces between), or a
/// table's line of dashes under its head.
fn is_rule(l: &str) -> bool {
    let blank = |c: char| c == ' ' || c == '\t';
    let t = l.trim_matches(blank);
    for mark in ['-', '*', '_'] {
        if t.chars().all(|c| c == mark || blank(c)) && t.chars().filter(|c| *c == mark).count() >= 3 {
            return true;
        }
    }
    let t = t.strip_prefix('|').unwrap_or(t);
    let t = t.strip_suffix('|').unwrap_or(t);
    t.split('|').all(|cell| {
        let cell = cell.trim_matches(blank);
        let cell = cell.strip_prefix(':').unwrap_or(cell);
        let cell = cell.strip_suffix(':').unwrap_or(cell);
        !cell.is_empty() && cell.bytes().all(|c| c == b'-')
    })
}

/// How many bytes at the line's start only start a block: quote marks, a
/// heading's `#`s, a bullet, a list number, then a task's box.
fn block_start(l: &str) -> usize {
    let b = l.as_bytes();
    let blank = |i: usize| b.get(i).is_some_and(|c| *c == b' ' || *c == b'\t');
    let mut i = 0;
    while blank(i) {
        i += 1;
    }
    loop {
        let hashes = b[i..].iter().take_while(|c| **c == b'#').count();
        let digits = b[i..].iter().take_while(|c| c.is_ascii_digit()).count();
        let next = match b.get(i) {
            Some(b'>') => i + 1,
            Some(b'#') if hashes <= 6 && blank(i + hashes) => i + hashes + 1,
            Some(b'-' | b'+' | b'*') if blank(i + 1) => i + 2,
            Some(_)
                if (1..=9).contains(&digits)
                    && matches!(b.get(i + digits), Some(b'.' | b')'))
                    && blank(i + digits + 1) =>
            {
                i + digits + 2
            }
            _ => break,
        };
        i = next;
        while blank(i) {
            i += 1;
        }
    }
    if b.get(i) == Some(&b'[')
        && matches!(b.get(i + 1), Some(b' ' | b'x' | b'X'))
        && b.get(i + 2) == Some(&b']')
        && blank(i + 3)
    {
        i += 4;
    }
    i
}

/// `[words](address)` and `![words](address)` become their words.
fn unlink(l: &str) -> String {
    if !l.contains("](") {
        return l.to_owned();
    }
    let b = l.as_bytes();
    let mut out = String::with_capacity(l.len());
    let mut from = 0;
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'['
            && let Some(close) = b[i + 1..].iter().position(|c| *c == b']').map(|p| i + 1 + p)
            && b.get(close + 1) == Some(&b'(')
            && let Some(end) = b[close + 2..].iter().position(|c| *c == b')').map(|p| close + 2 + p)
        {
            // A picture's "!" goes with it.
            let before = if i > from && b[i - 1] == b'!' { i - 1 } else { i };
            out.push_str(&l[from..before]);
            out.push_str(&l[i + 1..close]);
            i = end + 1;
            from = i;
            continue;
        }
        i += 1;
    }
    out.push_str(&l[from..]);
    out
}

/// `<https://address>` and `<mailto:name@host>` become their address.
fn unangle(l: &str) -> String {
    if !l.contains('<') {
        return l.to_owned();
    }
    let b = l.as_bytes();
    let starts = |i: usize, s: &str| b.len() >= i + s.len() && b[i..i + s.len()].eq_ignore_ascii_case(s.as_bytes());
    let mut out = String::with_capacity(l.len());
    let mut from = 0;
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'<' && (starts(i + 1, "http://") || starts(i + 1, "https://") || starts(i + 1, "mailto:")) {
            let stop = |c: &u8| matches!(c, b'<' | b'>' | b' ' | b'\t' | b'\n' | b'\r' | 0x0c);
            let end = b[i + 1..].iter().position(stop).map_or(b.len(), |p| i + 1 + p);
            if b.get(end) == Some(&b'>') {
                out.push_str(&l[from..i]);
                out.push_str(&l[i + 1..end]);
                i = end + 1;
                from = i;
                continue;
            }
        }
        i += 1;
    }
    out.push_str(&l[from..]);
    out
}

/// A single emphasis or strikethrough mark.
fn is_mark(c: u8) -> bool {
    c == b'*' || c == b'_' || c == b'~'
}

/// A mark does not open after, or close before, a word's character (ASCII
/// letters, digits and the underscore, as the web's `\w`) or another
/// star or tilde.
fn beside(c: u8) -> bool {
    is_mark(c) || c.is_ascii_alphanumeric()
}

/// Takes single marks from around words: "*it*", "_it_", "~it~". A mark
/// opens only where no word or mark stands before it and a character that
/// is not a space follows, and closes after one that is not a space where
/// no word or mark follows; so "2 * 3 * 4" and snake_case keep their signs.
fn unmark(l: &str) -> String {
    if !l.contains(['*', '_', '~']) {
        return l.to_owned();
    }
    let b = l.as_bytes();
    let mut out = String::with_capacity(l.len());
    let mut from = 0;
    let mut i = 0;
    while i < b.len() {
        if is_mark(b[i]) && (i == 0 || !beside(b[i - 1])) {
            // The words run to the next mark, whichever it is.
            let j = b[i + 1..].iter().position(|c| is_mark(*c)).map_or(b.len(), |p| i + 1 + p);
            let opens = l[i + 1..].chars().next().is_some_and(|c| !c.is_whitespace());
            let closes = j < b.len() && l[..j].chars().next_back().is_some_and(|c| !c.is_whitespace());
            if j > i + 1 && opens && closes && (j + 1 == b.len() || !beside(b[j + 1])) {
                out.push_str(&l[from..i]);
                out.push_str(&l[i + 1..j]);
                i = j + 1;
                from = i;
                continue;
            }
        }
        i += 1;
    }
    out.push_str(&l[from..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The cases the server and the web are held to (Hearth's
    /// internal/talk/testdata/plaintext.json, copied unchanged).
    #[test]
    fn the_shared_cases() {
        let cases: Vec<serde_json::Value> = serde_json::from_str(include_str!("../testdata/plaintext.json")).unwrap();
        assert!(cases.len() >= 16);
        for c in cases {
            let (text, want) = (c["text"].as_str().unwrap(), c["plain"].as_str().unwrap());
            assert_eq!(plain(text), want, "{text:?}");
        }
    }

    /// Where the server's count slips: a stand-in that leaves with a
    /// link's address takes nothing from the code after it.
    #[test]
    fn a_piece_dropped_with_its_link_shifts_nothing() {
        assert_eq!(plain("[page](https://x.org/a\\_b) then `code`"), "page then code");
    }

    #[test]
    fn words_without_marks_are_only_joined() {
        assert_eq!(plain("See you at 6 then"), "See you at 6 then");
        assert_eq!(plain("one\n\ntwo  three"), "one two three");
        assert_eq!(plain(""), "");
    }
}
