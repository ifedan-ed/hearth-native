//! The XML of WebDAV's answers (RFC 4918 multistatus), read into a small
//! tree of elements named by namespace and local name, and the request
//! bodies this client sends.
//!
//! Answers are small (a page of hrefs and etags, or a multiget's batch),
//! so a tree is simpler to read than events and costs nothing measurable.

use quick_xml::NsReader;
use quick_xml::events::{BytesStart, Event};
use quick_xml::name::ResolveResult;

/// WebDAV's namespace.
pub const DAV: &str = "DAV:";
/// CalDAV's (RFC 4791).
pub const CAL: &str = "urn:ietf:params:xml:ns:caldav";
/// CardDAV's (RFC 6352).
pub const CARD: &str = "urn:ietf:params:xml:ns:carddav";
/// CalendarServer's (getctag).
pub const CS: &str = "http://calendarserver.org/ns/";
/// Apple's iCal (calendar-color).
pub const APPLE: &str = "http://apple.com/ns/ical/";

/// An element: its namespace, local name, text and children.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Element {
    /// The namespace URI (empty for none).
    pub ns: String,
    /// The local name.
    pub name: String,
    /// The text directly inside it, entities resolved.
    pub text: String,
    /// Its attributes by local name (`name` of `<cal:comp name="VTODO"/>`).
    pub attrs: Vec<(String, String)>,
    /// The elements inside it.
    pub children: Vec<Element>,
}

impl Element {
    /// Whether it is `{ns}name`.
    pub fn is(&self, ns: &str, name: &str) -> bool {
        self.ns == ns && self.name == name
    }

    /// The first child `{ns}name`.
    pub fn child(&self, ns: &str, name: &str) -> Option<&Element> {
        self.children.iter().find(|c| c.is(ns, name))
    }

    /// Every child `{ns}name`.
    pub fn children_named<'a>(&'a self, ns: &'a str, name: &'a str) -> impl Iterator<Item = &'a Element> + 'a {
        self.children.iter().filter(move |c| c.is(ns, name))
    }

    /// The first element `{ns}name` anywhere below.
    pub fn find(&self, ns: &str, name: &str) -> Option<&Element> {
        self.children.iter().find_map(|c| if c.is(ns, name) { Some(c) } else { c.find(ns, name) })
    }

    /// An attribute's value.
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }

    /// The trimmed text of the child `{ns}name`, empty if missing.
    pub fn child_text(&self, ns: &str, name: &str) -> String {
        self.child(ns, name).map(|c| c.text.trim().to_string()).unwrap_or_default()
    }
}

/// An answer that is not XML.
#[derive(Debug, thiserror::Error)]
#[error("unreadable XML: {0}")]
pub struct XmlError(String);

/// Reads a document into its root element.
pub fn parse(body: &str) -> Result<Element, XmlError> {
    let mut reader = NsReader::from_str(body);
    let mut stack: Vec<Element> = Vec::new();
    loop {
        let (res, ev) = reader.read_resolved_event().map_err(|e| XmlError(e.to_string()))?;
        match ev {
            Event::Start(s) => stack.push(element(&res, &s)?),
            Event::Empty(s) => {
                let e = element(&res, &s)?;
                match stack.last_mut() {
                    Some(p) => p.children.push(e),
                    None => return Ok(e),
                }
            }
            Event::End(_) => {
                let done = stack.pop().ok_or_else(|| XmlError("unbalanced".into()))?;
                match stack.last_mut() {
                    Some(p) => p.children.push(done),
                    None => return Ok(done),
                }
            }
            Event::Text(t) => {
                if let Some(cur) = stack.last_mut() {
                    cur.text.push_str(&t.decode().map_err(|e| XmlError(e.to_string()))?);
                }
            }
            Event::GeneralRef(r) => {
                if let Some(cur) = stack.last_mut() {
                    let name = r.decode().map_err(|e| XmlError(e.to_string()))?;
                    cur.text.push_str(&entity(&name)?);
                }
            }
            Event::CData(c) => {
                if let Some(cur) = stack.last_mut() {
                    cur.text.push_str(&String::from_utf8_lossy(&c));
                }
            }
            Event::Eof => return Err(XmlError("ended early".into())),
            _ => {}
        }
    }
}

fn element(res: &ResolveResult<'_>, start: &BytesStart<'_>) -> Result<Element, XmlError> {
    let ns = match res {
        ResolveResult::Bound(n) => String::from_utf8_lossy(n.as_ref()).into_owned(),
        _ => String::new(),
    };
    let mut attrs = Vec::new();
    for a in start.attributes() {
        let a = a.map_err(|e| XmlError(e.to_string()))?;
        let value = a.unescape_value().map_err(|e| XmlError(e.to_string()))?.into_owned();
        attrs.push((String::from_utf8_lossy(a.key.local_name().as_ref()).into_owned(), value));
    }
    Ok(Element {
        ns,
        name: String::from_utf8_lossy(start.local_name().as_ref()).into_owned(),
        attrs,
        ..Default::default()
    })
}

/// The five XML entities and numeric references.
fn entity(name: &str) -> Result<String, XmlError> {
    Ok(match name {
        "amp" => "&".into(),
        "lt" => "<".into(),
        "gt" => ">".into(),
        "quot" => "\"".into(),
        "apos" => "'".into(),
        n if n.starts_with("#x") => char_of(u32::from_str_radix(&n[2..], 16).ok())?,
        n if n.starts_with('#') => char_of(n[1..].parse().ok())?,
        n => return Err(XmlError(format!("unknown entity &{n};"))),
    })
}

fn char_of(code: Option<u32>) -> Result<String, XmlError> {
    code.and_then(char::from_u32).map(String::from).ok_or_else(|| XmlError("bad character reference".into()))
}

/// Escapes text for an XML body.
pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// One response of a multistatus: the href and, per status, the
/// properties found (`200`) or not (`404`).
#[derive(Debug, Clone, Default)]
pub struct Response {
    /// The href, percent-decoded, as a path.
    pub href: String,
    /// The response's own status (sync-collection's `404` for a removed
    /// member), when it has one.
    pub status: Option<u16>,
    /// The properties Hearth found.
    pub props: Vec<Element>,
}

impl Response {
    /// A found property `{ns}name`.
    pub fn prop(&self, ns: &str, name: &str) -> Option<&Element> {
        self.props.iter().find(|p| p.is(ns, name))
    }

    /// The trimmed text of a found property, empty if missing.
    pub fn text(&self, ns: &str, name: &str) -> String {
        self.prop(ns, name).map(|p| p.text.trim().to_string()).unwrap_or_default()
    }

    /// The href inside a found property (current-user-principal,
    /// calendar-home-set).
    pub fn href_in(&self, ns: &str, name: &str) -> Option<String> {
        self.prop(ns, name).and_then(|p| p.child(DAV, "href")).map(|h| decode_href(h.text.trim()))
    }
}

/// The responses of a multistatus document, and its sync-token.
pub fn multistatus(root: &Element) -> (Vec<Response>, String) {
    let mut out = Vec::new();
    for r in root.children_named(DAV, "response") {
        let href = decode_href(&r.child_text(DAV, "href"));
        let status = r.child(DAV, "status").and_then(|s| status_code(&s.text));
        let mut props = Vec::new();
        for ps in r.children_named(DAV, "propstat") {
            if ps.child(DAV, "status").and_then(|s| status_code(&s.text)) != Some(200) {
                continue;
            }
            if let Some(p) = ps.child(DAV, "prop") {
                props.extend(p.children.iter().cloned());
            }
        }
        out.push(Response { href, status, props });
    }
    (out, root.child_text(DAV, "sync-token"))
}

/// `HTTP/1.1 404 Not Found` as 404.
fn status_code(line: &str) -> Option<u16> {
    line.split_whitespace().nth(1).and_then(|c| c.parse().ok())
}

/// An href as a path: a full URL's path, percent-decoded.
pub fn decode_href(h: &str) -> String {
    let path = match url::Url::parse(h) {
        Ok(u) => u.path().to_string(),
        Err(_) => h.to_string(),
    };
    percent_decode(&path)
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_sync_answer_with_prefixes_of_its_own() {
        let body = r#"<?xml version="1.0"?>
<x:multistatus xmlns:x="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav">
  <x:response><x:href>https://h.example/remote.php/dav/calendars/ada/personal/a%20b.ics</x:href>
    <x:propstat><x:prop><x:getetag>"e1"</x:getetag><c:calendar-data>BEGIN:VCALENDAR&#13;
SUMMARY:Fish &amp; chips
</c:calendar-data></x:prop><x:status>HTTP/1.1 200 OK</x:status></x:propstat>
    <x:propstat><x:prop><x:displayname/></x:prop><x:status>HTTP/1.1 404 Not Found</x:status></x:propstat>
  </x:response>
  <x:response><x:href>/remote.php/dav/calendars/ada/personal/gone.ics</x:href><x:status>HTTP/1.1 404 Not Found</x:status></x:response>
  <x:sync-token>http://sabre.io/ns/sync/12</x:sync-token>
</x:multistatus>"#;
        let (rs, token) = multistatus(&parse(body).unwrap());
        assert_eq!(token, "http://sabre.io/ns/sync/12");
        assert_eq!(rs[0].href, "/remote.php/dav/calendars/ada/personal/a b.ics");
        assert_eq!(rs[0].text(DAV, "getetag"), "\"e1\"");
        assert!(rs[0].text(CAL, "calendar-data").contains("Fish & chips"));
        assert!(rs[0].prop(DAV, "displayname").is_none(), "a 404 propstat is not a property");
        assert_eq!(rs[1].status, Some(404));
    }

    #[test]
    fn refuses_what_is_not_xml() {
        assert!(parse("<a><b></a>").is_err());
        assert!(parse("").is_err());
    }
}
