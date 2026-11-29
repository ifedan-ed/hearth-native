//! The content-line format vCard (RFC 6350) and iCalendar (RFC 5545)
//! share: components (`BEGIN:X` .. `END:X`) holding properties
//! (`GROUP.NAME;PARAM=V:VALUE`) and other components.
//!
//! The tree keeps every property as it came, value still escaped, so a
//! resource written back after an edit carries everything this device
//! does not understand (other clients' X- properties, attachments,
//! scheduling state) byte for byte. The models (vcard.rs, ical.rs) read
//! their fields out of the tree and write back only the fields that
//! changed.

use std::fmt::Write as _;

/// One property: `item1.TEL;TYPE=CELL:+44 20 7946 0000`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Property {
    /// vCard's group (`item1`), empty for none; Apple's clients pair a
    /// value with its custom label (`item1.X-ABLabel`) through it.
    pub group: String,
    /// The name, upper case.
    pub name: String,
    /// The parameters in order: name (upper case) and values (unquoted).
    pub params: Vec<(String, Vec<String>)>,
    /// The value as written (still escaped).
    pub value: String,
}

impl Property {
    /// A property with no group or parameters.
    pub fn new(name: &str, value: impl Into<String>) -> Self {
        Property { group: String::new(), name: name.to_ascii_uppercase(), params: Vec::new(), value: value.into() }
    }

    /// Adds a parameter (builder style).
    pub fn with_param(mut self, name: &str, values: &[&str]) -> Self {
        self.params.push((name.to_ascii_uppercase(), values.iter().map(|v| v.to_string()).collect()));
        self
    }

    /// The values of a parameter, all occurrences together; vCard 3.0
    /// writes `TYPE=a,b` and `TYPE=a;TYPE=b` for the same thing.
    pub fn param(&self, name: &str) -> Vec<&str> {
        self.params
            .iter()
            .filter(|(n, _)| n.eq_ignore_ascii_case(name))
            .flat_map(|(_, vs)| vs.iter().flat_map(|v| v.split(',')))
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .collect()
    }

    /// The first value of a parameter.
    pub fn param1(&self, name: &str) -> Option<&str> {
        self.param(name).into_iter().next()
    }

    /// The value unescaped as TEXT.
    pub fn text(&self) -> String {
        unescape(&self.value)
    }
}

/// A component and what it holds.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Component {
    /// `VCARD`, `VCALENDAR`, `VEVENT`, `VALARM`, upper case.
    pub name: String,
    /// Its properties in order.
    pub props: Vec<Property>,
    /// The components inside it in order.
    pub children: Vec<Component>,
}

impl Component {
    /// An empty component.
    pub fn new(name: &str) -> Self {
        Component { name: name.to_ascii_uppercase(), ..Default::default() }
    }

    /// The first property of a name.
    pub fn prop(&self, name: &str) -> Option<&Property> {
        self.props.iter().find(|p| p.name.eq_ignore_ascii_case(name))
    }

    /// Every property of a name.
    pub fn props_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Property> + 'a {
        self.props.iter().filter(move |p| p.name.eq_ignore_ascii_case(name))
    }

    /// The unescaped text of the first property of a name, empty if none.
    pub fn text(&self, name: &str) -> String {
        self.prop(name).map(Property::text).unwrap_or_default()
    }

    /// Removes every property of these names; answers the groups the
    /// removed ones had (so their labels can go too).
    pub fn remove(&mut self, names: &[&str]) -> Vec<String> {
        let mut groups = Vec::new();
        self.props.retain(|p| {
            let hit = names.iter().any(|n| p.name.eq_ignore_ascii_case(n));
            if hit && !p.group.is_empty() {
                groups.push(p.group.clone());
            }
            !hit
        });
        groups
    }

    /// Sets one property to a TEXT value, replacing all of that name; an
    /// empty value removes it.
    pub fn set_text(&mut self, name: &str, value: &str) {
        self.set_raw(name, &escape(value));
    }

    /// Sets one property to an already formatted value, replacing all of
    /// that name in place (the first one's position is kept); empty
    /// removes it.
    pub fn set_raw(&mut self, name: &str, value: &str) {
        let at = self.props.iter().position(|p| p.name.eq_ignore_ascii_case(name));
        self.remove(&[name]);
        if value.is_empty() {
            return;
        }
        let p = Property::new(name, value);
        match at {
            Some(i) if i <= self.props.len() => self.props.insert(i, p),
            _ => self.props.push(p),
        }
    }

    /// The children of a name.
    pub fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Component> + 'a {
        self.children.iter().filter(move |c| c.name.eq_ignore_ascii_case(name))
    }
}

/// A resource that is not well formed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("not a vCard or iCalendar object: {0}")]
pub struct ParseError(pub String);

/// Reads the top-level components of a resource (one `VCALENDAR`, or
/// one or more `VCARD`s). Lines are unfolded first; CRLF and bare LF
/// both end a line.
pub fn parse(text: &str) -> Result<Vec<Component>, ParseError> {
    let mut stack: Vec<Component> = Vec::new();
    let mut top = Vec::new();
    for line in unfold(text) {
        if line.trim().is_empty() {
            continue;
        }
        let p = parse_line(&line)?;
        if p.name == "BEGIN" {
            stack.push(Component::new(p.value.trim()));
        } else if p.name == "END" {
            let done = stack.pop().ok_or_else(|| ParseError(format!("END:{} with nothing open", p.value)))?;
            if !done.name.eq_ignore_ascii_case(p.value.trim()) {
                return Err(ParseError(format!("END:{} closes {}", p.value, done.name)));
            }
            match stack.last_mut() {
                Some(parent) => parent.children.push(done),
                None => top.push(done),
            }
        } else {
            stack.last_mut().ok_or_else(|| ParseError(format!("{} outside any component", p.name)))?.props.push(p);
        }
    }
    if let Some(open) = stack.last() {
        return Err(ParseError(format!("{} is never closed", open.name)));
    }
    if top.is_empty() {
        return Err(ParseError("empty".into()));
    }
    Ok(top)
}

/// The logical lines of a resource: a line starting with a space or a tab
/// continues the one before (RFC 5545 3.1).
fn unfold(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in text.split('\n') {
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        match (raw.as_bytes().first(), out.last_mut()) {
            (Some(b' ') | Some(b'\t'), Some(last)) => last.push_str(&raw[1..]),
            _ => out.push(raw.to_string()),
        }
    }
    out
}

/// Reads one content line. Colons and semicolons inside quoted parameter
/// values do not end the name or a parameter.
fn parse_line(line: &str) -> Result<Property, ParseError> {
    let mut head_end = None;
    let mut quoted = false;
    for (i, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            ':' if !quoted => {
                head_end = Some(i);
                break;
            }
            _ => {}
        }
    }
    let head_end = head_end.ok_or_else(|| ParseError(format!("no colon in {line:?}")))?;
    let (head, value) = (&line[..head_end], &line[head_end + 1..]);
    let mut parts = split_quoted(head, ';').into_iter();
    let full = parts.next().unwrap_or_default();
    let (group, name) = match full.rsplit_once('.') {
        Some((g, n)) => (g.to_string(), n),
        None => (String::new(), full.as_str()),
    };
    if name.is_empty() {
        return Err(ParseError(format!("no name in {line:?}")));
    }
    let params = parts
        .map(|p| match p.split_once('=') {
            Some((n, v)) => {
                (n.trim().to_ascii_uppercase(), split_quoted(v, ',').into_iter().map(|x| unquote(&x)).collect())
            }
            // vCard 2.1's bare TYPE values (`TEL;CELL:`).
            None => ("TYPE".to_string(), vec![p.trim().to_string()]),
        })
        .collect();
    Ok(Property { group, name: name.to_ascii_uppercase(), params, value: value.to_string() })
}

/// Splits on `sep` outside double quotes.
fn split_quoted(s: &str, sep: char) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut quoted = false;
    for c in s.chars() {
        if c == '"' {
            quoted = !quoted;
        }
        if c == sep && !quoted {
            out.push(String::new());
        } else if let Some(last) = out.last_mut() {
            last.push(c);
        }
    }
    out
}

fn unquote(s: &str) -> String {
    let t = s.trim();
    t.strip_prefix('"').and_then(|x| x.strip_suffix('"')).unwrap_or(t).to_string()
}

/// Writes a component with CRLF line ends, folding lines longer than 75
/// octets (on character boundaries, never inside a UTF-8 sequence).
pub fn write(c: &Component) -> String {
    let mut out = String::new();
    write_into(c, &mut out);
    out
}

fn write_into(c: &Component, out: &mut String) {
    fold_into(&format!("BEGIN:{}", c.name), out);
    for p in &c.props {
        let mut line = String::new();
        if !p.group.is_empty() {
            line.push_str(&p.group);
            line.push('.');
        }
        line.push_str(&p.name);
        for (n, vs) in &p.params {
            let _ = write!(line, ";{n}=");
            let vals: Vec<String> = vs.iter().map(|v| quote_param(v)).collect();
            line.push_str(&vals.join(","));
        }
        line.push(':');
        line.push_str(&p.value);
        fold_into(&line, out);
    }
    for child in &c.children {
        write_into(child, out);
    }
    fold_into(&format!("END:{}", c.name), out);
}

/// A parameter value, quoted when it holds `:`, `;` or `,`.
fn quote_param(v: &str) -> String {
    if v.contains([':', ';', ',']) { format!("\"{}\"", v.replace('"', "")) } else { v.to_string() }
}

fn fold_into(line: &str, out: &mut String) {
    let mut width = 0;
    for c in line.chars() {
        let n = c.len_utf8();
        if width + n > 75 {
            out.push_str("\r\n ");
            width = 1;
        }
        out.push(c);
        width += n;
    }
    out.push_str("\r\n");
}

/// Escapes TEXT (RFC 5545 3.3.11, RFC 6350 3.4): backslash, comma,
/// semicolon and newlines.
pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            ',' => out.push_str("\\,"),
            ';' => out.push_str("\\;"),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            c => out.push(c),
        }
    }
    out
}

/// Undoes [`escape`]; `\N` is a newline too.
pub fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('n') | Some('N') => out.push('\n'),
            Some(o) => out.push(o),
            None => out.push('\\'),
        }
    }
    out
}

/// Splits an escaped value on an unescaped separator (N's and ADR's `;`,
/// CATEGORIES' `,`), unescaping each part.
pub fn split_unescaped(s: &str, sep: char) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            if let Some(n) = it.next() {
                let last = parts.last_mut().expect("never empty");
                last.push('\\');
                last.push(n);
            }
        } else if c == sep {
            parts.push(String::new());
        } else {
            parts.last_mut().expect("never empty").push(c);
        }
    }
    parts.iter().map(|p| unescape(p)).collect()
}

/// Joins parts with a separator, escaping each.
pub fn join_escaped(parts: &[&str], sep: char) -> String {
    parts.iter().map(|p| escape(p)).collect::<Vec<_>>().join(&sep.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_folds_and_keeps_unknown_lines() {
        let src = "BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Ada \r\n Lovelace\r\nitem1.TEL;TYPE=CELL,VOICE;X-Q=\"a:b;c\":+1\r\nitem1.X-ABLabel:Lab\r\nX-ODD;FOO=bar:keep me\r\nEND:VCARD\r\n";
        let top = parse(src).unwrap();
        let c = &top[0];
        assert_eq!(c.text("FN"), "Ada Lovelace");
        let tel = c.prop("tel").unwrap();
        assert_eq!(tel.group, "item1");
        assert_eq!(tel.param("type"), vec!["CELL", "VOICE"]);
        assert_eq!(tel.param1("X-Q"), Some("a:b;c"));
        let again = parse(&write(c)).unwrap();
        assert_eq!(&again[0], c, "a written tree reads back the same");
        assert!(write(c).contains("X-ODD;FOO=bar:keep me\r\n"));
    }

    #[test]
    fn folds_long_lines_on_character_boundaries() {
        let mut c = Component::new("VCARD");
        let long = "é".repeat(100);
        c.set_text("NOTE", &long);
        let out = write(&c);
        assert!(out.split("\r\n").all(|l| l.len() <= 75));
        assert_eq!(parse(&out).unwrap()[0].text("NOTE"), long);
    }

    #[test]
    fn escapes_text_and_structured_values() {
        assert_eq!(escape("a,b;c\\d\ne"), "a\\,b\\;c\\\\d\\ne");
        assert_eq!(unescape("a\\,b\\;c\\\\d\\Ne"), "a,b;c\\d\ne");
        assert_eq!(split_unescaped("Love\\;lace;Ada;;", ';'), vec!["Love;lace", "Ada", "", ""]);
        assert_eq!(join_escaped(&["a;b", "c"], ';'), "a\\;b;c");
    }

    #[test]
    fn refuses_broken_nesting() {
        assert!(parse("BEGIN:VCARD\nFN:x\n").is_err());
        assert!(parse("BEGIN:VCALENDAR\nBEGIN:VEVENT\nEND:VCALENDAR\n").is_err());
        assert!(parse("FN:x\n").is_err());
    }
}
