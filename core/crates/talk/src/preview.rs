//! Link previews as Telegram and Signal make them: the sender's device
//! fetches the page of the first link in its message itself (Hearth is
//! never asked, so it learns nothing), reads its title, description,
//! site name and one small picture, and sends them inside the message.
//! In an Encrypted chat they are sealed with it and the picture is a
//! sealed attachment like any other; the people it is sent to fetch
//! nothing from the page (docs/talk-format.md, "A link's preview").
//!
//! What a fetch may do, so a message can never make a device reach
//! something it should not:
//! - https only, on the standard port, no user name or password;
//! - every address the host resolves to must be public: loopback,
//!   private, link-local, shared (CGNAT), unique-local, multicast and the
//!   unspecified addresses are refused, and the connection goes to the
//!   address checked (no second lookup in between);
//! - at most [`REDIRECTS`] redirects, each checked the same way;
//! - [`PAGE_MAX`] of the page read and [`PICTURE_MAX`] of the picture,
//!   [`TIME`] for the whole preview; anything beyond is no preview.

use crate::payload::{FileRef, Payload, Preview};
use crate::view::Message;
use crate::{Error, Result, Talk, b64};
use hearth_crypt::talk::kind;
use std::net::{IpAddr, SocketAddr};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// Redirects followed.
const REDIRECTS: usize = 3;
/// The most of a page read (its head is near the start).
const PAGE_MAX: usize = 512 << 10;
/// The largest picture taken.
const PICTURE_MAX: usize = 1 << 20;
/// The whole preview, page and picture.
const TIME: Duration = Duration::from_secs(8);
/// A title and a description are cut to these many characters.
const TITLE_MAX: usize = 200;
const TEXT_MAX: usize = 300;

/// A preview made on this device, before it is sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkPreview {
    /// The link as written in the message.
    pub url: String,
    /// The page's title.
    pub title: String,
    /// Its description.
    pub text: String,
    /// Its site's name.
    pub site: String,
    /// Its picture, fetched into the cache (sealed into the chat when
    /// the message is sent), if it had one that could be taken.
    pub picture: Option<String>,
}

/// The first https link of a message's words, as written.
pub fn first_link(text: &str) -> Option<String> {
    text.split(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '(' | ')'))
        .find(|w| w.len() > 8 && w[..8].eq_ignore_ascii_case("https://"))
        .map(|w| w.trim_end_matches(['.', ',', ';', ':', '!', '?', '\'']).to_string())
}

/// Whether an address may be reached by a preview: a public one.
pub fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            let [a, b, ..] = v.octets();
            !(v.is_loopback()
                || v.is_private()
                || v.is_link_local()
                || v.is_broadcast()
                || v.is_documentation()
                || v.is_unspecified()
                || v.is_multicast()
                || a == 0
                || (a == 100 && (64..128).contains(&b))
                || (a == 192 && b == 0)
                || (a == 198 && (18..20).contains(&b))
                || a >= 240)
        }
        IpAddr::V6(v) => {
            if let Some(v4) = v.to_ipv4_mapped() {
                return public(IpAddr::V4(v4));
            }
            let s = v.segments();
            !(v.is_loopback()
                || v.is_unspecified()
                || v.is_multicast()
                || (s[0] & 0xfe00) == 0xfc00
                || (s[0] & 0xffc0) == 0xfe80
                || (s[0] == 0x2001 && s[1] == 0xdb8)
                || (s[0] == 0x64 && s[1] == 0xff9b))
        }
    }
}

/// A URL a preview may fetch: https, the standard port, no credentials.
fn allowed(u: &url::Url) -> bool {
    u.scheme() == "https"
        && u.port().is_none()
        && u.username().is_empty()
        && u.password().is_none()
        && u.host_str().is_some()
}

/// What a page's head says of it.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct PageInfo {
    /// og:title, else <title>.
    pub title: String,
    /// og:description, else the description meta.
    pub text: String,
    /// og:site_name.
    pub site: String,
    /// og:image, made absolute.
    pub image: Option<String>,
}

/// Reads a page's head: Open Graph's properties first, the plain title
/// and description otherwise. A small scanner of tags, not a parser: it
/// needs the <meta> and <title> tags alone.
pub fn read_page(html: &str, base: &url::Url) -> PageInfo {
    let mut info = PageInfo::default();
    let (mut plain_title, mut plain_text) = (String::new(), String::new());
    let lower = html.to_ascii_lowercase();
    let mut at = 0;
    while let Some(i) = lower[at..].find('<') {
        let start = at + i;
        let Some(len) = lower[start..].find('>') else { break };
        let tag = &html[start + 1..start + len];
        let ltag = &lower[start + 1..start + len];
        at = start + len + 1;
        if ltag.starts_with("/head") || ltag.starts_with("body") {
            break;
        }
        if ltag.starts_with("title") && plain_title.is_empty() {
            if let Some(end) = lower[at..].find("</title") {
                plain_title = unescape(html[at..at + end].trim());
            }
        } else if ltag.starts_with("meta") {
            let attr = |name: &str| attribute(tag, name);
            let key = attr("property").or_else(|| attr("name")).unwrap_or_default().to_ascii_lowercase();
            let Some(content) = attr("content") else { continue };
            let content = unescape(content.trim());
            match key.as_str() {
                "og:title" if info.title.is_empty() => info.title = content,
                "og:description" if info.text.is_empty() => info.text = content,
                "og:site_name" if info.site.is_empty() => info.site = content,
                "og:image" | "og:image:secure_url" if info.image.is_none() => {
                    info.image = base.join(&content).ok().filter(allowed).map(|u| u.to_string());
                }
                "description" if plain_text.is_empty() => plain_text = content,
                _ => {}
            }
        }
    }
    if info.title.is_empty() {
        info.title = plain_title;
    }
    if info.text.is_empty() {
        info.text = plain_text;
    }
    info.title = cut(&info.title, TITLE_MAX);
    info.text = cut(&info.text, TEXT_MAX);
    info.site = cut(&info.site, TITLE_MAX);
    info
}

/// An attribute's value in a tag (quoted with " or ', or bare).
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let lower = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = lower[from..].find(name) {
        let at = from + i;
        from = at + name.len();
        let before_ok = at == 0 || lower.as_bytes()[at - 1].is_ascii_whitespace();
        let rest = tag[from..].trim_start();
        if !before_ok || !rest.starts_with('=') {
            continue;
        }
        let v = rest[1..].trim_start();
        return Some(match v.chars().next() {
            Some(q @ ('"' | '\'')) => v[1..].split(q).next().unwrap_or(""),
            _ => v.split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or(""),
        });
    }
    None
}

/// The few entities a page's head uses.
fn unescape(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
}

fn cut(s: &str, max: usize) -> String {
    let one: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() <= max { one } else { one.chars().take(max - 1).collect::<String>() + "…" }
}

/// Fetches `start`, following redirects, every hop's host resolved and
/// checked public and the connection pinned to the address checked; at
/// most `max` bytes of the answer's body. The final address and body,
/// with the answer's type.
async fn fetch(start: &str, max: usize) -> Result<(url::Url, String, Vec<u8>)> {
    let refuse = |why: &str| Error::Local(format!("no preview: {why}"));
    let mut u = url::Url::parse(start).map_err(|_| refuse("not an address"))?;
    for _ in 0..=REDIRECTS {
        if !allowed(&u) {
            return Err(refuse("not https"));
        }
        let host = u.host_str().unwrap_or_default().to_string();
        let addrs: Vec<SocketAddr> = match u.host() {
            Some(url::Host::Ipv4(ip)) => vec![SocketAddr::new(ip.into(), 443)],
            Some(url::Host::Ipv6(ip)) => vec![SocketAddr::new(ip.into(), 443)],
            _ => tokio::net::lookup_host((host.as_str(), 443)).await.map_err(|_| refuse("no such host"))?.collect(),
        };
        if addrs.is_empty() || !addrs.iter().all(|a| public(a.ip())) {
            return Err(refuse("not a public address"));
        }
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .resolve_to_addrs(&host, &addrs)
            .connect_timeout(Duration::from_secs(4))
            .timeout(TIME)
            .user_agent("Mozilla/5.0 (compatible; HearthTalk link preview)")
            .build()
            .map_err(|e| Error::Local(e.to_string()))?;
        let mut res = client.get(u.clone()).send().await.map_err(|_| refuse("the page did not answer"))?;
        let status = res.status();
        if status.is_redirection() {
            let to = res.headers().get(reqwest::header::LOCATION).and_then(|v| v.to_str().ok()).unwrap_or_default();
            u = u.join(to).map_err(|_| refuse("a bad redirect"))?;
            continue;
        }
        if !status.is_success() {
            return Err(refuse("the page refused"));
        }
        let mime = res
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let mut body = Vec::new();
        while let Some(chunk) = res.chunk().await.map_err(|_| refuse("the page stopped"))? {
            let room = max.saturating_sub(body.len());
            body.extend_from_slice(&chunk[..chunk.len().min(room)]);
            if body.len() >= max {
                break;
            }
        }
        return Ok((u, mime, body));
    }
    Err(refuse("too many redirects"))
}

impl Talk {
    /// A preview of the first https link of `text`, made on this device
    /// (None when there is no link or the page gives nothing to show).
    pub async fn link_preview(&self, text: &str) -> Result<Option<LinkPreview>> {
        let Some(link) = first_link(text) else { return Ok(None) };
        let made = tokio::time::timeout(TIME, self.make_preview(&link)).await;
        match made {
            Ok(r) => r,
            Err(_) => Ok(None),
        }
    }

    async fn make_preview(&self, link: &str) -> Result<Option<LinkPreview>> {
        let (page, mime, body) = match fetch(link, PAGE_MAX).await {
            Ok(got) => got,
            Err(_) => return Ok(None),
        };
        if !mime.starts_with("text/html") && !mime.starts_with("application/xhtml") {
            return Ok(None);
        }
        let info = read_page(&String::from_utf8_lossy(&body), &page);
        if info.title.is_empty() && info.text.is_empty() {
            return Ok(None);
        }
        let picture = match &info.image {
            Some(src) => self.preview_picture_fetch(src).await,
            None => None,
        };
        let site = if info.site.is_empty() { page.host_str().unwrap_or_default().to_string() } else { info.site };
        Ok(Some(LinkPreview { url: link.to_string(), title: info.title, text: info.text, site, picture }))
    }

    /// The page's picture into the cache, when it is a picture and small
    /// enough; None otherwise (the card goes without it).
    async fn preview_picture_fetch(&self, src: &str) -> Option<String> {
        let (_, mime, body) = fetch(src, PICTURE_MAX + 1).await.ok()?;
        if !mime.starts_with("image/") || body.len() > PICTURE_MAX || body.is_empty() {
            return None;
        }
        let ext = match mime.split(';').next().unwrap_or_default() {
            "image/png" => "png",
            "image/gif" => "gif",
            "image/webp" => "webp",
            _ => "jpg",
        };
        let path = self.dir.join("cache").join(format!("preview-{}.{ext}", crate::hex(&rand::random::<[u8; 8]>())));
        std::fs::write(&path, &body).ok()?;
        Some(path.to_string_lossy().into_owned())
    }

    /// Sends words with the preview made of their link (its picture sealed
    /// into the chat like any picture).
    pub fn send_text_with_preview(
        self: &Arc<Self>,
        room: i64,
        text: &str,
        reply_to: Option<&str>,
        preview: &LinkPreview,
    ) -> Result<Message> {
        let mut staged = None;
        let pic = match &preview.picture {
            Some(path) => {
                let (file, key, size) = self.stage(Path::new(path))?;
                staged = Some(file);
                let mime = match Path::new(path).extension().and_then(|e| e.to_str()) {
                    Some("png") => "image/png",
                    Some("gif") => "image/gif",
                    Some("webp") => "image/webp",
                    _ => "image/jpeg",
                };
                Some(FileRef {
                    id: 0,
                    key: b64(&key),
                    mime: mime.into(),
                    name: String::new(),
                    size: size as i64,
                    w: None,
                    h: None,
                })
            }
            None => None,
        };
        let payload = Payload {
            v: Some(1),
            text: Some(text.to_string()),
            reply: self.quote(room, reply_to)?,
            preview: Some(Preview {
                url: preview.url.clone(),
                title: preview.title.clone(),
                text: preview.text.clone(),
                site: preview.site.clone(),
                pic,
            }),
            ..Default::default()
        };
        self.enqueue(room, kind::MESSAGE, 0, &payload, staged)
    }

    /// A message's preview picture, opened from the chat's sealed copy
    /// (fetched from Hearth once; never from the page).
    pub async fn preview_picture(&self, room: i64, key: &str) -> Result<String> {
        let m = self.message(room, key)?.ok_or(Error::Missing("the message"))?;
        let pic = m.preview.and_then(|v| v.picture).ok_or(Error::Missing("a preview's picture"))?;
        self.open_media(room, &pic).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_https_link_is_taken() {
        assert_eq!(first_link("see https://example.com/a, then"), Some("https://example.com/a".into()));
        assert_eq!(first_link("(HTTPS://Example.com/x)."), Some("HTTPS://Example.com/x".into()));
        assert_eq!(first_link("http://example.com only"), None, "https alone");
        assert_eq!(first_link("no link"), None);
    }

    #[test]
    fn only_public_addresses_are_reached() {
        for no in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "224.0.0.1",
            "255.255.255.255",
            "::1",
            "fd00::1",
            "fe80::1",
            "::ffff:10.0.0.1",
            "::",
        ] {
            assert!(!public(no.parse().unwrap()), "{no}");
        }
        for yes in ["93.184.216.34", "1.1.1.1", "2606:4700::1111"] {
            assert!(public(yes.parse().unwrap()), "{yes}");
        }
    }

    #[test]
    fn only_https_on_its_port_without_credentials() {
        let ok = |s: &str| allowed(&url::Url::parse(s).unwrap());
        assert!(ok("https://example.com/a"));
        assert!(!ok("http://example.com/a"));
        assert!(!ok("https://example.com:8443/a"));
        assert!(!ok("https://user:pw@example.com/a"));
        assert!(!ok("file:///etc/passwd"));
    }

    #[test]
    fn a_pages_head_reads_open_graph_first() {
        let base = url::Url::parse("https://en.example.org/wiki/Kinder_Scout").unwrap();
        let html = r#"<html><head><title>Kinder Scout - Wiki</title>
            <meta name="description" content="Plain words">
            <meta property="og:title" content="Kinder Scout">
            <meta property='og:description' content="The Peak District&#39;s highest point, 636&nbsp;m">
            <meta property="og:site_name" content="Wikipedia">
            <meta property="og:image" content="/img/kinder.jpg">
            </head><body><meta property="og:title" content="not this"></body></html>"#;
        let info = read_page(html, &base);
        assert_eq!(info.title, "Kinder Scout");
        assert_eq!(info.text, "The Peak District's highest point, 636 m");
        assert_eq!(info.site, "Wikipedia");
        assert_eq!(info.image.as_deref(), Some("https://en.example.org/img/kinder.jpg"));
    }

    #[test]
    fn a_plain_page_gives_its_title_and_description_and_no_insecure_picture() {
        let base = url::Url::parse("https://example.com/").unwrap();
        let html = "<head><TITLE> A  page </TITLE><meta content=\"Its words\" name=description>\
                    <meta property=og:image content=http://example.com/a.png></head>";
        let info = read_page(html, &base);
        assert_eq!((info.title.as_str(), info.text.as_str()), ("A page", "Its words"));
        assert_eq!(info.image, None, "an http picture is never fetched");
    }

    #[tokio::test]
    async fn a_private_address_is_never_fetched() {
        for u in ["https://127.0.0.1/", "https://[::1]/", "https://10.0.0.1/x", "https://localhost/"] {
            assert!(fetch(u, 10).await.is_err(), "{u}");
        }
    }
}
