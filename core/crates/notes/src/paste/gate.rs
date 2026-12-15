//! The gate before a paste is sent to Hearth to be read: may the
//! clipboard hold a table or Markdown? The same question the web editor
//! asks (Hearth's web/src/screens/notes/paste.ts), so the apps ask Hearth
//! for the same pastes and plain words are pasted at once with no
//! request. Only a gate: what the clipboard is, Hearth's reader decides.

/// The clipboard may hold a table (in its HTML, or as rows of cells
/// with tabs between) or Markdown.
pub fn may_need_reading(html: &str, text: &str) -> bool {
    let lower = html.to_ascii_lowercase();
    if has_tag(&lower, &["table"]) {
        return true;
    }
    // HTML that is more than a wrapper around text is what was copied:
    // the editor reads it itself.
    if text.trim().is_empty() || has_tag(&lower, &STRUCTURE) {
        return false;
    }
    (text.contains('\t') && text.contains('\n'))
        || text.lines().any(|l| inline_signs(l) || block_sign(l) || bullet_sign(l))
}

/// The elements that make HTML more than a wrapper around text.
const STRUCTURE: [&str; 23] = [
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "ul",
    "ol",
    "li",
    "blockquote",
    "pre",
    "code",
    "a",
    "strong",
    "b",
    "em",
    "i",
    "u",
    "s",
    "del",
    "mark",
    "img",
    "hr",
];

/// Lower-case `html` has a start tag of one of `names`.
fn has_tag(html: &str, names: &[&str]) -> bool {
    html.match_indices('<').any(|(i, _)| {
        let rest = &html[i + 1..];
        names.iter().any(|n| {
            rest.strip_prefix(n).is_some_and(|after| after.starts_with(|c: char| c.is_whitespace() || c == '>'))
        })
    })
}

/// A line holds a pair of Markdown's marks, a link, a picture or a wiki
/// link.
fn inline_signs(line: &str) -> bool {
    let after = |sign: &str| {
        line.match_indices(sign).any(|(i, _)| line[i + sign.len()..].starts_with(|c: char| !c.is_whitespace()))
    };
    // `_words_` after something that is not a letter (not snake_case).
    let underscore = line.match_indices('_').any(|(i, _)| {
        let free = line[..i].chars().next_back().is_none_or(|c| !c.is_alphanumeric() && c != '_');
        let rest = &line[i + 1..];
        free && rest.starts_with(|c: char| !c.is_whitespace()) && rest.contains('_')
    });
    let code = line.matches('`').count() >= 2;
    let link = line.match_indices("](").any(|(i, _)| line[..i].contains('[') && line[i..].contains(')'));
    after("*")
        || underscore
        || after("~~")
        || code
        || link
        || line.contains("![")
        || line.contains("[[")
        || line.contains("<http:")
        || line.contains("<https:")
}

/// A line starts with a sign that starts a block (after at most three
/// blanks): a heading, a quote, a list item, a rule or an underline, a
/// fence, a table's row.
fn block_sign(line: &str) -> bool {
    let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
    if indent > 3 {
        return false;
    }
    let l = line.trim_start_matches([' ', '\t']);
    let then_blank = |rest: &str| rest.starts_with([' ', '\t']);
    let hashes = l.len() - l.trim_start_matches('#').len();
    let digits = l.len() - l.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let all = |c: char| l.trim_end().len() >= 3 && l.trim_end().chars().all(|x| x == c);
    (1..=6).contains(&hashes) && then_blank(&l[hashes..])
        || l.starts_with('>')
        || l.starts_with(['-', '+', '*']) && then_blank(&l[1..])
        || (1..=9).contains(&digits) && l[digits..].starts_with(['.', ')']) && then_blank(&l[digits + 1..])
        || all('=')
        || all('-')
        || all('*')
        || l.starts_with("```")
        || l.starts_with("~~~")
        || l.starts_with('|') && l.trim_end().len() > 1 && l.trim_end().ends_with('|')
}

/// A line starts with a bullet sign a program wrote for a list.
fn bullet_sign(line: &str) -> bool {
    let l = line.trim_start_matches([' ', '\t']);
    let mut chars = l.chars();
    chars.next().is_some_and(|c| "•◦▪▫‣⁃∙●○■□◆◇➢➤·".contains(c)) && chars.next().is_some_and(|c| c == ' ' || c == '\t')
}
