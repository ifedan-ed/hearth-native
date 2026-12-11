//! The links in a message's text, found once for both apps.
//!
//! A message is plain text; what reads as an address in it is drawn as a
//! link. The rules start from the web's (Hearth's web/src/screens/talk/
//! text.tsx: `http://`, `https://` and `mailto:` at a word's start, up to
//! white space or an angle bracket, the sentence's punctuation after it
//! left out) and add what a phone needs: `www.` addresses, `tel:`
//! numbers, and brackets that belong to the address (a balanced pair
//! stays; a closing one the address never opened ends it, so a link
//! inside a sentence's own brackets is whole).
//!
//! Nothing else becomes a link (no `javascript:`, no bare words with a
//! dot), and nothing is fetched: a link is only the words to draw, the
//! address to open and the words to copy. A long address is drawn
//! shortened in its middle ([`shorten`]); its whole text is what opens
//! and what is copied.

/// A run of a message's text: plain words, or a link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    /// The words to draw: the text as written, or a long link shortened
    /// in its middle.
    pub text: String,
    /// What the run links to; None for plain words.
    pub link: Option<Link>,
}

/// What a link opens and what copying it gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    /// The address to open: as written, with `https://` put before a
    /// `www.` address.
    pub address: String,
    /// What "Copy link" copies: the address; for mail and telephone
    /// links, the mailbox or number alone.
    pub copy: String,
}

/// The kinds of address read, by how they start.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Web,
    Www,
    Mail,
    Phone,
}

/// How a link starts (compared without case), the longest first.
const STARTS: [(&str, Kind); 5] = [
    ("https://", Kind::Web),
    ("http://", Kind::Web),
    ("mailto:", Kind::Mail),
    ("www.", Kind::Www),
    ("tel:", Kind::Phone),
];

/// What ends a sentence rather than an address: punctuation, and a
/// Markdown mark standing there (`**see https://example.org**` is a bold
/// link, as on the web: Hearth's docs/talk-markdown.md, Links).
const TRAILING: &[char] = &['.', ',', ';', ':', '!', '?', '\'', '"', '*', '_', '~', '`'];

/// A link as written is drawn whole up to this many characters.
const WHOLE: usize = 60;
/// A shortened link keeps this many characters of its start (more when
/// its host is longer, up to [`HEAD_MOST`]) and [`TAIL`] of its end.
const HEAD: usize = 28;
const HEAD_MOST: usize = 40;
const TAIL: usize = 12;

/// `text` as runs of plain words and links, in order; joined, the runs'
/// `text` is `text` again but for shortened links.
pub fn parts(text: &str) -> Vec<Part> {
    let mut out = Vec::new();
    let mut plain_from = 0;
    for (range, link) in spots(text) {
        if plain_from < range.start {
            out.push(Part { text: text[plain_from..range.start].to_owned(), link: None });
        }
        out.push(Part { text: shorten(&text[range.clone()]), link: Some(link) });
        plain_from = range.end;
    }
    if plain_from < text.len() {
        out.push(Part { text: text[plain_from..].to_owned(), link: None });
    }
    out
}

/// Where the links of `text` stand (byte ranges, in order) and what each
/// opens. The Markdown reader ([`crate::markdown`]) sets these ranges
/// aside before it reads the marks, so no mark is read inside an address.
pub(crate) fn spots(text: &str) -> Vec<(std::ops::Range<usize>, Link)> {
    spots_by(text, false)
}

/// [`spots`] in a text that is read as Markdown: an address also ends
/// where a written link's words end (`](`), so that the address inside
/// `[words https://a.example](https://b.example)` is not read on into
/// the link's own.
pub(crate) fn spots_in_markdown(text: &str) -> Vec<(std::ops::Range<usize>, Link)> {
    spots_by(text, true)
}

fn spots_by(text: &str, markdown: bool) -> Vec<(std::ops::Range<usize>, Link)> {
    let mut out = Vec::new();
    let mut at = 0;
    let mut before: Option<char> = None;
    while at < text.len() {
        let rest = &text[at..];
        // A link starts a word, as the web's `\b` reads one (ASCII letters,
        // digits and the underscore): "xhttp://" and "a_www." are not links.
        let starts_word = before.is_none_or(|c| !c.is_ascii_alphanumeric() && c != '_');
        if starts_word && let Some((written, link)) = link_at(rest, markdown) {
            out.push((at..at + written.len(), link));
            at += written.len();
            before = written.chars().next_back();
            continue;
        }
        let c = rest.chars().next().expect("at is inside text");
        before = Some(c);
        at += c.len_utf8();
    }
    out
}

/// The link `rest` starts with: its text as written and what it opens.
fn link_at(rest: &str, markdown: bool) -> Option<(&str, Link)> {
    let (start, kind) = STARTS
        .iter()
        .find(|(s, _)| rest.len() >= s.len() && rest.as_bytes()[..s.len()].eq_ignore_ascii_case(s.as_bytes()))?;
    let body = &rest[start.len()..];
    let end = match kind {
        Kind::Phone => phone_end(body),
        _ => address_end(body, markdown),
    };
    let body = body[..end].trim_end_matches(TRAILING);
    let written = &rest[..start.len() + body.len()];
    let link = match kind {
        // An address has a host: a letter or digit first.
        Kind::Web if body.starts_with(|c: char| c.is_alphanumeric()) => {
            Link { address: written.to_owned(), copy: written.to_owned() }
        }
        Kind::Www if has_domain(body) => {
            let address = format!("https://{written}");
            Link { copy: address.clone(), address }
        }
        Kind::Mail => {
            let mailbox = body.split('?').next().unwrap_or(body);
            let (name, host) = mailbox.split_once('@')?;
            if name.is_empty() || host.is_empty() {
                return None;
            }
            Link { address: written.to_owned(), copy: mailbox.to_owned() }
        }
        Kind::Phone if body.chars().filter(char::is_ascii_digit).count() >= 3 => {
            Link { address: written.to_owned(), copy: body.to_owned() }
        }
        _ => return None,
    };
    Some((written, link))
}

/// Where an address ends in `body`: at white space, an angle bracket, or
/// a closing bracket it did not open; in Markdown also at `](`, the end
/// of a written link's words.
fn address_end(body: &str, markdown: bool) -> usize {
    let mut open = 0usize;
    for (i, c) in body.char_indices() {
        match c {
            c if c.is_whitespace() || c.is_control() || c == '<' || c == '>' => return i,
            ']' if markdown && body[i + 1..].starts_with('(') => return i,
            '(' => open += 1,
            ')' if open == 0 => return i,
            ')' => open -= 1,
            _ => {}
        }
    }
    body.len()
}

/// Where a telephone number ends in `body`: at the first character that
/// is not a digit, a sign or a bracket of its own. A closing bracket the
/// number did not open is the sentence's (or a written link's), as with
/// an address.
fn phone_end(body: &str) -> usize {
    let mut open = 0usize;
    for (i, c) in body.char_indices() {
        match c {
            '(' => open += 1,
            ')' if open == 0 => return i,
            ')' => open -= 1,
            c if c.is_ascii_digit() || "+-.".contains(c) => {}
            _ => return i,
        }
    }
    body.len()
}

/// Whether what follows `www.` names a host: a name, a dot, a name.
fn has_domain(body: &str) -> bool {
    let host = body.split(['/', '?', '#']).next().unwrap_or(body);
    host.split_once('.').is_some_and(|(name, rest)| {
        name.starts_with(|c: char| c.is_alphanumeric()) && rest.starts_with(|c: char| c.is_alphanumeric())
    })
}

/// A link as it is drawn: whole up to [`WHOLE`] characters; a longer one
/// as its host and the start of its path, an ellipsis, and its end (the
/// scheme and `www.` left out), so a tracking link of hundreds of
/// characters takes two lines of a bubble, not the screen.
pub fn shorten(written: &str) -> String {
    if written.chars().count() <= WHOLE {
        return written.to_owned();
    }
    let lower = written.to_ascii_lowercase();
    let mut shown = written;
    for start in ["https://", "http://"] {
        if lower.starts_with(start) {
            shown = &written[start.len()..];
        }
    }
    if shown.len() >= 4 && shown.as_bytes()[..4].eq_ignore_ascii_case(b"www.") {
        shown = &shown[4..];
    }
    let chars: Vec<char> = shown.chars().collect();
    // The whole host when it fits, and the first of the path after it.
    let host = chars.iter().position(|c| ['/', '?', '#'].contains(c)).unwrap_or(chars.len());
    let head = (host + 1).clamp(HEAD, HEAD_MOST);
    if chars.len() <= head + TAIL + 1 {
        return shown.to_owned();
    }
    let mut out: String = chars[..head].iter().collect();
    out.push('…');
    out.extend(&chars[chars.len() - TAIL..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The links of `text`: what is drawn and what opens.
    fn links(text: &str) -> Vec<(String, String)> {
        parts(text).into_iter().filter_map(|p| p.link.map(|l| (p.text, l.address))).collect()
    }

    fn one(text: &str) -> String {
        let found = links(text);
        assert_eq!(found.len(), 1, "{text}: {found:?}");
        found[0].1.clone()
    }

    #[test]
    fn plain_text_is_one_run() {
        assert_eq!(parts("See you at 6 then"), vec![Part { text: "See you at 6 then".into(), link: None }]);
        assert_eq!(parts(""), vec![]);
        // Underscores, dots and colons alone make no link.
        for text in [
            "snake_case_name and __init__.py",
            "file.txt at 10:30",
            "a.b.c",
            "javascript:alert(1)",
            "ftp://old.example",
        ] {
            assert!(links(text).is_empty(), "{text}");
            assert_eq!(parts(text).len(), 1);
        }
    }

    #[test]
    fn a_link_alone_and_in_a_sentence() {
        assert_eq!(one("https://example.com/a"), "https://example.com/a");
        let p = parts("Read https://example.com/guide_v2?page=2&sort=asc#top, then call.");
        assert_eq!(p.len(), 3);
        assert_eq!(p[0].text, "Read ");
        assert_eq!(p[1].link.as_ref().unwrap().address, "https://example.com/guide_v2?page=2&sort=asc#top");
        assert_eq!(p[2].text, ", then call.");
        // Joined, the runs are the text again.
        assert_eq!(
            p.iter().map(|p| p.text.as_str()).collect::<String>(),
            "Read https://example.com/guide_v2?page=2&sort=asc#top, then call."
        );
    }

    #[test]
    fn the_sentences_punctuation_is_left_out() {
        for end in [".", ",", ";", ":", "!", "?", "'", "\"", "...", "?!"] {
            assert_eq!(one(&format!("is it https://example.com/a{end}")), "https://example.com/a", "{end}");
        }
        assert_eq!(one("HTTPS://Example.com/Path."), "HTTPS://Example.com/Path");
        // A Markdown mark after an address is the sentence's too.
        for end in ["**", "_", "~~", "`", "*."] {
            assert_eq!(one(&format!("**see https://example.com/a_b{end}")), "https://example.com/a_b", "{end}");
        }
        assert_eq!(one("<https://example.com/a>"), "https://example.com/a");
        assert_eq!(one("two\nlines https://example.com/a\nnext"), "https://example.com/a");
    }

    #[test]
    fn brackets_belong_to_the_address_only_in_pairs() {
        assert_eq!(one("(see https://example.com/a)"), "https://example.com/a");
        assert_eq!(one("(see https://example.com/a.)"), "https://example.com/a");
        assert_eq!(one("https://example.org/wiki/Rust_(language)"), "https://example.org/wiki/Rust_(language)");
        assert_eq!(one("(https://example.org/wiki/Rust_(language))."), "https://example.org/wiki/Rust_(language)");
    }

    #[test]
    fn www_mail_and_telephone() {
        let p = parts("www.example.com/a?b=1.");
        assert_eq!(p[0].text, "www.example.com/a?b=1");
        assert_eq!(p[0].link.as_ref().unwrap().address, "https://www.example.com/a?b=1");
        assert!(links("www. and www.x and awww.example.com").is_empty());

        let p = parts("write to mailto:ada@example.com?subject=Hi, please");
        let l = p[1].link.as_ref().unwrap();
        assert_eq!((l.address.as_str(), l.copy.as_str()), ("mailto:ada@example.com?subject=Hi", "ada@example.com"));
        assert!(links("mailto: and mailto:ada and mailto:@x").is_empty());

        let p = parts("call tel:+234-800-555-0100.");
        let l = p[1].link.as_ref().unwrap();
        assert_eq!((l.address.as_str(), l.copy.as_str()), ("tel:+234-800-555-0100", "+234-800-555-0100"));
        assert!(links("tel: and tel:12 and hotel:12345").is_empty());
        // A number's own brackets stay; the sentence's do not.
        assert_eq!(one("(call tel:+234(0)800-555-0100)"), "tel:+234(0)800-555-0100");
    }

    #[test]
    fn several_links_and_words_that_only_look_like_one() {
        let found =
            links("https://a.example/1 and http://b.example/2, xhttps://c.example my_https://d.example https://");
        assert_eq!(
            found.iter().map(|l| l.1.as_str()).collect::<Vec<_>>(),
            ["https://a.example/1", "http://b.example/2"]
        );
        assert_eq!(one("日本語https://example.com/日本語。"), "https://example.com/日本語。");
    }

    #[test]
    fn a_long_link_is_shortened_in_its_middle() {
        let long = format!(
            "https://www.shop.example.com/track/click?utm_source=newsletter&id={}&end=LASTPART1234",
            "x".repeat(240)
        );
        assert!(long.len() > 300);
        let p = parts(&long);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].text, "shop.example.com/track/click…LASTPART1234");
        assert_eq!(p[0].link.as_ref().unwrap().address, long, "the whole address opens");
        assert_eq!(p[0].link.as_ref().unwrap().copy, long, "and is what Copy link gives");
        // Up to 60 characters a link is drawn as written.
        let sixty = format!("https://example.com/{}", "a".repeat(40));
        assert_eq!(shorten(&sixty), sixty);
        // A very long host keeps 40 characters of itself.
        let host = format!("https://{}.example.com/path/to/a/page/far/away", "sub".repeat(20));
        let shown = shorten(&host);
        assert_eq!(shown.chars().count(), 40 + 1 + 12);
        assert!(shown.ends_with("age/far/away"));
        // Characters, never bytes, are counted.
        let wide = format!("https://example.com/{}", "日".repeat(80));
        assert_eq!(shorten(&wide).chars().count(), 28 + 1 + 12);
    }
}
