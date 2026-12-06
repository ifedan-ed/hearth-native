//! A chapter's text, and places in it.
//!
//! Hearth keeps every place in an EPUB chapter (where one is reading,
//! highlights) as offsets into the text of the chapter's clean HTML (the
//! reader-chapter answer): the web counts the characters of the text
//! nodes in document order (web/src/screens/reader/text.ts, TextMap), in
//! JavaScript's units, UTF-16 code units. [`ChapterText`] is that text on
//! the device, read from the same HTML, with the same units, so the app
//! and the web agree on every offset and continue each other.
//!
//! The apps draw the book with the EPUB's own files (Readium), which have
//! the same words; a place is carried between the two as a [`Quote`]: the
//! words at the place with a little of what comes before and after, which
//! Readium finds in its page, and [`ChapterText::locate`] finds here.

/// How much text a quote carries on each side of its words, in UTF-16
/// units: enough to tell two places with the same words apart.
const CONTEXT: usize = 32;

/// How much of a quote's words [`ChapterText::locate`] compares: an
/// element's text can be a whole long paragraph; its start finds it.
const LOCATE_LEN: usize = 160;

/// A place's words with their surroundings (Readium's locator text).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Quote {
    /// Up to [`CONTEXT`] units before the words.
    pub before: String,
    /// The words.
    pub highlight: String,
    /// Up to [`CONTEXT`] units after them.
    pub after: String,
}

/// A chapter's text in UTF-16 units, as the web's offsets count it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChapterText {
    units: Vec<u16>,
}

impl ChapterText {
    /// The text of a chapter's clean HTML: the text nodes' characters in
    /// order, entities decoded, tags and comments left out (a `<br>` adds
    /// nothing, as in the web's TextMap).
    pub fn from_html(html: &str) -> Self {
        Self::from_text(&html_text(html))
    }

    /// Text kept on the device (the store keeps the text, not the HTML).
    pub fn from_text(text: &str) -> Self {
        ChapterText { units: text.encode_utf16().collect() }
    }

    /// The text.
    pub fn text(&self) -> String {
        String::from_utf16_lossy(&self.units)
    }

    /// Its length in UTF-16 units.
    pub fn len(&self) -> usize {
        self.units.len()
    }

    /// Whether it has no text at all.
    pub fn is_empty(&self) -> bool {
        self.units.is_empty()
    }

    /// The units themselves.
    pub fn units(&self) -> &[u16] {
        &self.units
    }

    /// The text between two offsets.
    pub fn slice(&self, start: usize, end: usize) -> String {
        let end = end.min(self.units.len());
        String::from_utf16_lossy(&self.units[start.min(end)..end])
    }

    /// The quote of `[start, end)`: its words and what is around them.
    pub fn quote(&self, start: usize, end: usize) -> Quote {
        let end = end.min(self.units.len());
        let start = start.min(end);
        Quote {
            before: self.slice(start.saturating_sub(CONTEXT), start),
            highlight: self.slice(start, end),
            after: self.slice(end, end + CONTEXT),
        }
    }

    /// The quote of the words from `offset` on (a place to go to): a
    /// line's worth, so Readium finds the place and shows it at the top.
    pub fn quote_from(&self, offset: usize) -> Quote {
        self.quote(offset, offset + 2 * CONTEXT)
    }

    /// Where words seen on the page (Readium's text of the first element
    /// shown, a selection) start in the chapter: their first occurrence
    /// at or nearest `near` (a guess of the place, as an offset) when
    /// they occur more than once, or after the quote's `before` when that
    /// tells them apart. White space is compared loosely (a run of it is
    /// one space), since the page's text may break lines differently.
    /// None: the words are not in the chapter.
    pub fn locate(&self, before: &str, words: &str, near: usize) -> Option<usize> {
        let (hay, map) = squeeze(&self.units);
        let mut needle: Vec<u16> = squeeze(&words.encode_utf16().collect::<Vec<_>>()).0;
        trim_spaces(&mut needle);
        needle.truncate(LOCATE_LEN);
        if needle.is_empty() {
            return None;
        }
        let mut before: Vec<u16> = squeeze(&before.encode_utf16().collect::<Vec<_>>()).0;
        trim_spaces(&mut before);
        let found: Vec<usize> = find_all(&hay, &needle);
        let best = found.iter().copied().min_by_key(|&at| {
            // Ranked by whether the words before agree, then by distance.
            let agrees = before.is_empty() || hay[..at].ends_with(&before) || ends_loosely(&hay[..at], &before);
            (!agrees, map[at].abs_diff(near))
        })?;
        Some(map[best])
    }
}

/// `true` when `hay` ends with `tail` give or take one space at the end.
fn ends_loosely(hay: &[u16], tail: &[u16]) -> bool {
    let mut h = hay;
    while let [rest @ .., last] = h {
        if is_space(*last) {
            h = rest;
        } else {
            break;
        }
    }
    h.ends_with(tail)
}

fn trim_spaces(v: &mut Vec<u16>) {
    while v.last().is_some_and(|&c| is_space(c)) {
        v.pop();
    }
    let lead = v.iter().take_while(|&&c| is_space(c)).count();
    v.drain(..lead);
}

/// Every start of `needle` in `hay`.
fn find_all(hay: &[u16], needle: &[u16]) -> Vec<usize> {
    if needle.len() > hay.len() {
        return Vec::new();
    }
    (0..=hay.len() - needle.len()).filter(|&i| hay[i..i + needle.len()] == *needle).collect()
}

/// White space in UTF-16 (every Unicode white space character is in the
/// Basic Multilingual Plane, so one unit tells).
pub(crate) fn is_space(u: u16) -> bool {
    char::from_u32(u as u32).is_some_and(|c| c.is_whitespace() || c == '\u{feff}')
}

/// The units with each run of white space made one space, and for each
/// unit kept, its offset in the original.
fn squeeze(units: &[u16]) -> (Vec<u16>, Vec<usize>) {
    let mut out = Vec::with_capacity(units.len());
    let mut map = Vec::with_capacity(units.len());
    let mut in_space = false;
    for (i, &u) in units.iter().enumerate() {
        if is_space(u) {
            if in_space {
                continue;
            }
            in_space = true;
            out.push(b' ' as u16);
        } else {
            in_space = false;
            out.push(u);
        }
        map.push(i);
    }
    map.push(units.len());
    (out, map)
}

/// The text of an HTML fragment as a browser's DOM holds it: what is
/// between tags, entities decoded; comments and the insides of elements
/// whose content is not text (none survive Hearth's cleaning, but a
/// `<script>` would count nothing) left out. A browser drops one line
/// break right after `<pre>`; so does this.
fn html_text(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    let mut after_pre = false;
    while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix("<!--") {
            rest = r.find("-->").map_or("", |e| &r[e + 3..]);
            continue;
        }
        if rest.starts_with('<') && rest[1..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '/' || c == '!') {
            let end = tag_end(rest);
            let tag = &rest[..end];
            let name: String =
                tag[1..].chars().take_while(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase();
            rest = &rest[end..];
            after_pre = name == "pre";
            if matches!(name.as_str(), "script" | "style" | "template" | "noscript") {
                let close = format!("</{name}");
                rest = find_ci(rest, &close).map_or("", |at| &rest[at..]);
            }
            continue;
        }
        // Text up to the next tag (a `<` that starts none is text).
        let first = rest.chars().next().map_or(1, char::len_utf8);
        let next = rest[first..].find('<').map_or(rest.len(), |i| i + first);
        let mut piece = &rest[..next];
        if after_pre {
            piece = piece.strip_prefix("\r\n").or_else(|| piece.strip_prefix('\n')).unwrap_or(piece);
            after_pre = false;
        }
        decode_into(piece, &mut out);
        rest = &rest[next..];
    }
    out
}

/// The end of the tag `s` starts with (after its `>`), quotes respected.
fn tag_end(s: &str) -> usize {
    let mut quote: Option<char> = None;
    for (i, c) in s.char_indices().skip(1) {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '>') => return i + 1,
            _ => {}
        }
    }
    s.len()
}

/// Where `needle` (ASCII) first occurs in `hay`, any case.
fn find_ci(hay: &str, needle: &str) -> Option<usize> {
    let (h, n) = (hay.as_bytes(), needle.as_bytes());
    (0..h.len().saturating_sub(n.len() - 1)).find(|&i| h[i..i + n.len()].eq_ignore_ascii_case(n))
}

/// Text with its character references decoded, appended to `out`.
fn decode_into(s: &str, out: &mut String) {
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp..];
        match reference(rest) {
            Some((c, len)) => {
                out.push(c);
                rest = &rest[len..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
}

/// The character a reference at the start of `s` stands for, and its
/// length. Hearth writes text with Go's html.EscapeString (`&lt;`, `&gt;`,
/// `&amp;`, `&#39;`, `&#34;`); numeric references and the few named ones
/// books use are read too.
fn reference(s: &str) -> Option<(char, usize)> {
    let end = s[1..].find(';')? + 1;
    if end > 12 {
        return None;
    }
    let body = &s[1..end];
    let c = if let Some(num) = body.strip_prefix('#') {
        let n = match num.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => num.parse().ok()?,
        };
        char::from_u32(n).unwrap_or('\u{fffd}')
    } else {
        match body {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            "nbsp" => '\u{a0}',
            "shy" => '\u{ad}',
            "mdash" => '\u{2014}',
            "ndash" => '\u{2013}',
            "hellip" => '\u{2026}',
            "lsquo" => '\u{2018}',
            "rsquo" => '\u{2019}',
            "ldquo" => '\u{201c}',
            "rdquo" => '\u{201d}',
            _ => return None,
        }
    };
    Some((c, end + 1))
}
