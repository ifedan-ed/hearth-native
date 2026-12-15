//! The CardDAV and CalDAV client: finding the address books and
//! calendars, what changed in one since a sync token (RFC 6578), fetching
//! many resources in one request (multiget), and writes conditioned on
//! the ETag so an edit never overwrites one it has not seen.
//!
//! It speaks to Hearth's DAV tree (`/remote.php/dav/`) with an app
//! password made for this device, never the person's password, so
//! revoking it on the web or in the app's Settings ends this access alone.

use crate::xml::{self, APPLE, CAL, CARD, CS, DAV, Element, Response};
use base64::Engine as _;
use reqwest::{Method, StatusCode, header};
use std::time::Duration;
use url::Url;

/// How many resources one multiget asks for: a batch of contacts with
/// photos stays a few megabytes, and a first fill of thousands is a few
/// dozen requests.
const MULTIGET_BATCH: usize = 50;

/// A DAV error, in the terms the sync acts on.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Hearth is not reachable: try at the next sync.
    #[error("Hearth is not reachable")]
    Offline,
    /// The app password was refused (revoked): the account must be set
    /// up again.
    #[error("the app password was refused")]
    Unauthorized,
    /// The sync token is no longer valid: list the collection again.
    #[error("the sync token has expired")]
    InvalidToken,
    /// Hearth answered with an error status.
    #[error("Hearth answered {status} to {what}")]
    Status {
        /// The HTTP status.
        status: u16,
        /// The request.
        what: String,
    },
    /// The answer could not be read.
    #[error("{0}")]
    Decode(String),
}

impl From<xml::XmlError> for Error {
    fn from(e: xml::XmlError) -> Self {
        Error::Decode(e.to_string())
    }
}

impl From<reqwest::Error> for Error {
    fn from(e: reqwest::Error) -> Self {
        if e.is_connect() || e.is_timeout() || e.is_request() { Error::Offline } else { Error::Decode(e.to_string()) }
    }
}

/// Where and as whom: Hearth's DAV root and an app password.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Credentials {
    /// `https://hearth.example/remote.php/dav/`.
    pub dav_url: String,
    /// The login name.
    pub username: String,
    /// The app password.
    pub password: String,
}

/// What a collection holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Contacts (vCard).
    AddressBook,
    /// Events and tasks (iCalendar).
    Calendar,
}

/// An address book or a calendar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Collection {
    /// Its path (`/remote.php/dav/calendars/ada/personal/`).
    pub href: String,
    /// What it holds.
    pub kind: Kind,
    /// Its name.
    pub name: String,
    /// `#rrggbb`, empty for none.
    pub color: String,
    /// Changes whenever anything in it does (CalendarServer's getctag).
    pub ctag: String,
    /// A calendar's components: `VEVENT`, `VTODO`.
    pub components: Vec<String>,
    /// Whether one may write into it (a calendar shared read-only is not).
    pub writable: bool,
}

/// What changed since a token.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Changes {
    /// Resources added or changed, with their ETags.
    pub changed: Vec<(String, String)>,
    /// Resources removed.
    pub removed: Vec<String>,
    /// The token to ask from next time.
    pub token: String,
}

/// A resource as fetched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fetched {
    /// Its path.
    pub href: String,
    /// Its ETag.
    pub etag: String,
    /// The vCard or iCalendar text.
    pub data: String,
}

/// The condition a write is sent with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Condition {
    /// Only if nothing has that name yet (`If-None-Match: *`).
    Create,
    /// Only if it is still this version (`If-Match`).
    Version(String),
}

/// How a conditioned write went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Written {
    /// Stored; the new ETag when Hearth gave one in the answer.
    Stored(Option<String>),
    /// The condition failed: someone changed it (or the name is taken).
    Conflict,
    /// It is not there (an update or a delete of something removed).
    Gone,
}

/// A client of one Hearth's DAV tree as one person.
#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    root: Url,
    auth: String,
}

impl Client {
    /// A client; nothing is sent yet.
    pub fn new(creds: &Credentials, user_agent: &str) -> Result<Self, Error> {
        let root = Url::parse(&creds.dav_url).map_err(|e| Error::Decode(format!("DAV address: {e}")))?;
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(120))
            .user_agent(user_agent)
            // Hearth answers the well-known paths with a redirect; the
            // client is given the DAV root itself and needs none.
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| Error::Decode(format!("http client: {e}")))?;
        let token = base64::engine::general_purpose::STANDARD.encode(format!("{}:{}", creds.username, creds.password));
        Ok(Client { http, root, auth: format!("Basic {token}") })
    }

    /// The address of a path on the same server.
    fn url(&self, path: &str) -> Url {
        let mut u = self.root.clone();
        u.set_path(path);
        u.set_query(None);
        u
    }

    /// Sends a request; 401 is [`Error::Unauthorized`] wherever it comes.
    async fn send(
        &self,
        method: Method,
        path: &str,
        headers: &[(&str, String)],
        body: Option<(String, &str)>,
    ) -> Result<(StatusCode, header::HeaderMap, String), Error> {
        let mut req = self.http.request(method, self.url(path)).header(header::AUTHORIZATION, &self.auth);
        for (n, v) in headers {
            req = req.header(*n, v);
        }
        if let Some((b, ct)) = body {
            req = req.header(header::CONTENT_TYPE, ct).body(b);
        }
        let res = req.send().await?;
        let status = res.status();
        if status == StatusCode::UNAUTHORIZED {
            return Err(Error::Unauthorized);
        }
        let headers = res.headers().clone();
        let text = res.text().await?;
        Ok((status, headers, text))
    }

    /// A PROPFIND or REPORT whose answer must be a multistatus.
    async fn multistatus(
        &self,
        method: &str,
        path: &str,
        depth: &str,
        body: String,
    ) -> Result<(Vec<Response>, String), Error> {
        let m = Method::from_bytes(method.as_bytes()).map_err(|e| Error::Decode(e.to_string()))?;
        let (status, _, text) =
            self.send(m, path, &[("Depth", depth.to_string())], Some((body, "application/xml; charset=utf-8"))).await?;
        if (status == StatusCode::FORBIDDEN || status == StatusCode::CONFLICT) && text.contains("valid-sync-token") {
            return Err(Error::InvalidToken);
        }
        if status != StatusCode::MULTI_STATUS {
            return Err(Error::Status { status: status.as_u16(), what: format!("{method} {path}") });
        }
        Ok(xml::multistatus(&xml::parse(&text)?))
    }

    /// The signed-in person's principal.
    pub async fn principal(&self) -> Result<String, Error> {
        let body = propfind(&[(DAV, "current-user-principal")]);
        let root = self.root.path().to_string();
        let (rs, _) = self.multistatus("PROPFIND", &root, "0", body).await?;
        rs.iter()
            .find_map(|r| r.href_in(DAV, "current-user-principal"))
            .ok_or_else(|| Error::Decode("no current-user-principal".into()))
    }

    /// The person's address books and calendars (not the scheduling
    /// inbox and outbox, nor subscriptions, which are read-only feeds).
    pub async fn collections(&self) -> Result<Vec<Collection>, Error> {
        let principal = self.principal().await?;
        let body = propfind(&[(CARD, "addressbook-home-set"), (CAL, "calendar-home-set")]);
        let (rs, _) = self.multistatus("PROPFIND", &principal, "0", body).await?;
        let mut homes = Vec::new();
        for r in &rs {
            if let Some(h) = r.href_in(CARD, "addressbook-home-set") {
                homes.push(h);
            }
            if let Some(h) = r.href_in(CAL, "calendar-home-set") {
                homes.push(h);
            }
        }
        let body = propfind(&[
            (DAV, "resourcetype"),
            (DAV, "displayname"),
            (DAV, "current-user-privilege-set"),
            (CS, "getctag"),
            (APPLE, "calendar-color"),
            (CAL, "supported-calendar-component-set"),
        ]);
        let mut out = Vec::new();
        for home in homes {
            let (rs, _) = self.multistatus("PROPFIND", &home, "1", body.clone()).await?;
            out.extend(rs.iter().filter_map(collection_of));
        }
        Ok(out)
    }

    /// What changed in a collection since `token` (empty: everything),
    /// following truncated answers (RFC 6578 3.6) to the end.
    pub async fn changes(&self, collection: &str, token: &str) -> Result<Changes, Error> {
        let mut all = Changes { token: token.to_string(), ..Default::default() };
        loop {
            let body = format!(
                r#"<?xml version="1.0" encoding="utf-8"?><d:sync-collection xmlns:d="DAV:"><d:sync-token>{}</d:sync-token><d:sync-level>1</d:sync-level><d:prop><d:getetag/></d:prop></d:sync-collection>"#,
                xml::escape(&all.token)
            );
            let (rs, next) = self.multistatus("REPORT", collection, "0", body).await?;
            let mut truncated = false;
            for r in rs {
                if same_path(&r.href, collection) {
                    truncated |= r.status == Some(507);
                    continue;
                }
                if r.status == Some(404) {
                    all.removed.push(r.href);
                } else {
                    let etag = r.text(DAV, "getetag");
                    if !etag.is_empty() {
                        all.changed.push((r.href, etag));
                    }
                }
            }
            let moved = next != all.token;
            all.token = next;
            if !truncated || !moved {
                return Ok(all);
            }
        }
    }

    /// Fetches resources of a collection in batches.
    pub async fn fetch(&self, collection: &str, kind: Kind, hrefs: &[String]) -> Result<Vec<Fetched>, Error> {
        let (report, data) = match kind {
            Kind::AddressBook => ("card:addressbook-multiget", "card:address-data"),
            Kind::Calendar => ("cal:calendar-multiget", "cal:calendar-data"),
        };
        let mut out = Vec::with_capacity(hrefs.len());
        for batch in hrefs.chunks(MULTIGET_BATCH) {
            let refs: String =
                batch.iter().map(|h| format!("<d:href>{}</d:href>", xml::escape(&encode_path(h)))).collect();
            let body = format!(
                r#"<?xml version="1.0" encoding="utf-8"?><{report} xmlns:d="DAV:" xmlns:card="{CARD}" xmlns:cal="{CAL}"><d:prop><d:getetag/><{data}/></d:prop>{refs}</{report}>"#,
            );
            let (rs, _) = self.multistatus("REPORT", collection, "1", body).await?;
            for r in rs {
                let text = match kind {
                    Kind::AddressBook => r.text(CARD, "address-data"),
                    Kind::Calendar => r.text(CAL, "calendar-data"),
                };
                let etag = r.text(DAV, "getetag");
                if !text.is_empty() && !etag.is_empty() {
                    out.push(Fetched { href: r.href, etag, data: text });
                }
            }
        }
        Ok(out)
    }

    /// One resource; none if it is not there.
    pub async fn get(&self, href: &str) -> Result<Option<Fetched>, Error> {
        let (status, headers, text) = self.send(Method::GET, href, &[], None).await?;
        match status {
            StatusCode::NOT_FOUND | StatusCode::GONE => Ok(None),
            s if s.is_success() => {
                let etag = headers.get(header::ETAG).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
                Ok(Some(Fetched { href: href.to_string(), etag, data: text }))
            }
            s => Err(Error::Status { status: s.as_u16(), what: format!("GET {href}") }),
        }
    }

    /// Writes a resource on a condition.
    pub async fn put(&self, href: &str, kind: Kind, body: String, cond: &Condition) -> Result<Written, Error> {
        let ct = match kind {
            Kind::AddressBook => "text/vcard; charset=utf-8",
            Kind::Calendar => "text/calendar; charset=utf-8",
        };
        let h = match cond {
            Condition::Create => ("If-None-Match", "*".to_string()),
            Condition::Version(e) => ("If-Match", e.clone()),
        };
        let (status, headers, _) = self.send(Method::PUT, href, &[h], Some((body, ct))).await?;
        Ok(match status {
            StatusCode::PRECONDITION_FAILED => Written::Conflict,
            StatusCode::NOT_FOUND | StatusCode::GONE => Written::Gone,
            s if s.is_success() => {
                Written::Stored(headers.get(header::ETAG).and_then(|v| v.to_str().ok()).map(str::to_string))
            }
            s => return Err(Error::Status { status: s.as_u16(), what: format!("PUT {href}") }),
        })
    }

    /// Removes a resource if it is still the version `etag`.
    pub async fn delete(&self, href: &str, etag: &str) -> Result<Written, Error> {
        let (status, _, _) = self.send(Method::DELETE, href, &[("If-Match", etag.to_string())], None).await?;
        Ok(match status {
            StatusCode::PRECONDITION_FAILED => Written::Conflict,
            StatusCode::NOT_FOUND | StatusCode::GONE => Written::Gone,
            s if s.is_success() => Written::Stored(None),
            s => return Err(Error::Status { status: s.as_u16(), what: format!("DELETE {href}") }),
        })
    }
}

/// A PROPFIND body asking for these properties.
fn propfind(props: &[(&str, &str)]) -> String {
    let mut prefixes = String::new();
    let mut body = String::new();
    for (i, (ns, name)) in props.iter().enumerate() {
        let p = format!("p{i}");
        prefixes.push_str(&format!(r#" xmlns:{p}="{ns}""#));
        body.push_str(&format!("<{p}:{name}/>"));
    }
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?><d:propfind xmlns:d="DAV:"{prefixes}><d:prop>{body}</d:prop></d:propfind>"#
    )
}

/// A collection from a PROPFIND response, if it is an address book or a
/// calendar.
fn collection_of(r: &Response) -> Option<Collection> {
    let rt = r.prop(DAV, "resourcetype")?;
    let kind = if rt.child(CARD, "addressbook").is_some() {
        Kind::AddressBook
    } else if rt.child(CAL, "calendar").is_some() {
        Kind::Calendar
    } else {
        return None;
    };
    let components = r
        .prop(CAL, "supported-calendar-component-set")
        .map(|s| s.children_named(CAL, "comp").filter_map(comp_name).collect())
        .unwrap_or_else(|| if kind == Kind::Calendar { vec!["VEVENT".into(), "VTODO".into()] } else { Vec::new() });
    let writable = r.prop(DAV, "current-user-privilege-set").is_none_or(|set| {
        set.children_named(DAV, "privilege").any(|p| {
            p.child(DAV, "write").is_some() || p.child(DAV, "write-content").is_some() || p.child(DAV, "all").is_some()
        })
    });
    let color = plain_colour(&r.text(APPLE, "calendar-color"));
    Some(Collection {
        href: r.href.clone(),
        kind,
        name: r.text(DAV, "displayname"),
        color,
        ctag: r.text(CS, "getctag"),
        components,
        writable,
    })
}

/// A calendar's colour as the platforms take it, `#rrggbb`: Apple writes
/// `#RRGGBBAA`, whose alpha is dropped. The text is the server's, so it
/// is cut only when it is ASCII (nine bytes holding a longer character
/// have no boundary at byte 7, and cutting there panicked).
fn plain_colour(server: &str) -> String {
    let c = if server.len() == 9 && server.is_ascii() { &server[..7] } else { server };
    c.to_ascii_lowercase()
}

/// The component of a `<cal:comp name="VEVENT"/>`.
fn comp_name(c: &Element) -> Option<String> {
    c.attr("name").map(str::to_ascii_uppercase)
}

/// Whether two paths name the same collection (trailing slash aside).
fn same_path(a: &str, b: &str) -> bool {
    a.trim_end_matches('/') == b.trim_end_matches('/')
}

/// Percent-encodes what a path segment may not hold as is.
fn encode_path(p: &str) -> String {
    let mut out = String::with_capacity(p.len());
    for b in p.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' | b'@' | b'+' | b'=' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::plain_colour;

    /// Apple's alpha is dropped; a colour of nine bytes that are not nine
    /// characters is left as sent, where cutting it at byte 7 once
    /// panicked (and took the calendar list with it).
    #[test]
    fn a_calendars_colour_is_cut_only_where_it_can_be() {
        assert_eq!(plain_colour("#FF2968FF"), "#ff2968");
        assert_eq!(plain_colour("#0E61B9"), "#0e61b9");
        assert_eq!(plain_colour(""), "");
        let odd = "#aaaaa\u{e9}a";
        assert_eq!(odd.len(), 9);
        assert_eq!(plain_colour(odd), odd);
    }
}
