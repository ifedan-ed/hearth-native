//! A captured link's title and picture, read from its page by the core
//! (Hearth has no link-preview operation): the page's Open Graph tags
//! (`og:title`, `og:image`), then Twitter's, then `<title>`, as link
//! previews everywhere read them. Only the page's head is read, and only
//! so much of it; the picture is fetched only when it is a picture of a
//! sensible size.

use crate::Error;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How much of a page is read for its tags (the head is near the start).
const PAGE_MAX: usize = 512 * 1024;

/// The largest picture fetched for a link.
const PICTURE_MAX: usize = 10 * 1024 * 1024;

/// How long a link's page or picture may take.
const TIMEOUT: Duration = Duration::from_secs(10);

/// What a link's page says of itself.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Preview {
    /// Its title.
    pub title: Option<String>,
    /// Its picture's address (absolute).
    pub image: Option<String>,
}

/// The client that reads links' pages: its own (not Hearth's: no
/// session, any site), a few redirects, a time limit.
pub(crate) fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(TIMEOUT)
        .redirect(reqwest::redirect::Policy::limited(5))
        .user_agent("Hearth")
        .build()
        .unwrap_or_default()
}

/// Whether `s` is a web address alone (`http` or `https`, a host).
pub fn is_address(s: &str) -> bool {
    !s.contains(char::is_whitespace)
        && url::Url::parse(s).is_ok_and(|u| matches!(u.scheme(), "http" | "https") && u.host_str().is_some())
}

/// A link's site, as a stand-in title: its host without `www.`.
pub fn site(address: &str) -> String {
    let host = url::Url::parse(address).ok().and_then(|u| u.host_str().map(str::to_string));
    host.map(|h| h.trim_start_matches("www.").to_string()).unwrap_or_else(|| address.to_string())
}

/// Reads `address`'s page for its title and picture.
pub async fn preview(web: &reqwest::Client, address: &str) -> Result<Preview, Error> {
    let base = url::Url::parse(address).map_err(|e| Error::Internal(e.to_string()))?;
    let r = web.get(base.clone()).send().await.map_err(|e| Error::Internal(e.to_string()))?;
    let html = r.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("");
    if !r.status().is_success() || !html.contains("html") {
        return Err(Error::Internal(format!("{address}: not a page")));
    }
    let final_url = r.url().clone();
    let body = read_capped(r, PAGE_MAX).await?;
    Ok(parse(&String::from_utf8_lossy(&body), &final_url))
}

/// Fetches a link's picture into `dir`, named from its address (or its
/// kind). Answers the file.
pub async fn fetch_picture(web: &reqwest::Client, address: &str, dir: &Path) -> Result<PathBuf, Error> {
    let r = web.get(address).send().await.map_err(|e| Error::Internal(e.to_string()))?;
    let kind = r.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    if !r.status().is_success() || !kind.starts_with("image/") {
        return Err(Error::Internal(format!("{address}: not a picture")));
    }
    if r.content_length().is_some_and(|n| n as usize > PICTURE_MAX) {
        return Err(Error::Internal(format!("{address}: too large")));
    }
    let bytes = read_capped(r, PICTURE_MAX + 1).await?;
    if bytes.len() > PICTURE_MAX {
        return Err(Error::Internal(format!("{address}: too large")));
    }
    let file = dir.join(picture_name(address, &kind));
    std::fs::write(&file, &bytes).map_err(|e| Error::Internal(e.to_string()))?;
    Ok(file)
}

/// A picture's file name: its address's last part when that names a
/// picture, else "Link" with its kind's extension.
fn picture_name(address: &str, kind: &str) -> String {
    let last = url::Url::parse(address)
        .ok()
        .and_then(|u| u.path_segments().and_then(|mut s| s.next_back().map(str::to_string)))
        .unwrap_or_default();
    let known = ["jpg", "jpeg", "png", "gif", "webp", "heic", "avif"];
    let ext_ok = last
        .rsplit_once('.')
        .is_some_and(|(stem, e)| !stem.is_empty() && known.contains(&e.to_ascii_lowercase().as_str()));
    if ext_ok && last.len() <= 100 {
        return last;
    }
    let ext = match kind.split(';').next().unwrap_or("").trim() {
        "image/png" => "png",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/avif" => "avif",
        _ => "jpg",
    };
    format!("Link.{ext}")
}

/// A response's body, at most `cap` bytes of it.
async fn read_capped(mut r: reqwest::Response, cap: usize) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    while let Some(chunk) = r.chunk().await.map_err(|e| Error::Internal(e.to_string()))? {
        let room = cap.saturating_sub(out.len());
        out.extend_from_slice(&chunk[..chunk.len().min(room)]);
        if out.len() >= cap {
            break;
        }
    }
    Ok(out)
}

/// A page's title and picture from its head's tags.
pub fn parse(html: &str, base: &url::Url) -> Preview {
    let head = match html.find("</head") {
        Some(end) => &html[..end],
        None => html,
    };
    let mut metas: Vec<(String, String)> = Vec::new();
    let mut rest = head;
    while let Some(at) = find_ci(rest, "<meta") {
        let tag_end = rest[at..].find('>').map_or(rest.len(), |e| at + e);
        let attrs = attributes(&rest[at + 5..tag_end]);
        let key = attrs.iter().find(|(k, _)| k == "property" || k == "name").map(|(_, v)| v.to_ascii_lowercase());
        let content = attrs.iter().find(|(k, _)| k == "content").map(|(_, v)| v.clone());
        if let (Some(k), Some(c)) = (key, content) {
            metas.push((k, decode(&c).trim().to_string()));
        }
        rest = &rest[tag_end..];
    }
    let meta = |names: &[&str]| {
        names.iter().find_map(|n| metas.iter().find(|(k, v)| k == n && !v.is_empty()).map(|(_, v)| v.clone()))
    };
    let title = meta(&["og:title", "twitter:title"]).or_else(|| title_tag(head));
    let image = meta(&["og:image", "og:image:url", "og:image:secure_url", "twitter:image"])
        .and_then(|i| base.join(&i).ok())
        .filter(|u| matches!(u.scheme(), "http" | "https"))
        .map(String::from);
    Preview { title: title.map(|t| t.split_whitespace().collect::<Vec<_>>().join(" ")), image }
}

/// `<title>`'s words.
fn title_tag(head: &str) -> Option<String> {
    let start = find_ci(head, "<title")?;
    let open_end = start + head[start..].find('>')? + 1;
    let close = open_end + find_ci(&head[open_end..], "</title")?;
    let t = decode(head[open_end..close].trim());
    (!t.is_empty()).then_some(t)
}

/// Where `needle` (lower case) starts in `hay`, case ignored.
fn find_ci(hay: &str, needle: &str) -> Option<usize> {
    hay.as_bytes().windows(needle.len()).position(|w| w.eq_ignore_ascii_case(needle.as_bytes()))
}

/// A tag's attributes, names in lower case, values unquoted.
fn attributes(s: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        while i < b.len() && (b[i].is_ascii_whitespace() || b[i] == b'/') {
            i += 1;
        }
        let ns = i;
        while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'=' && b[i] != b'/' {
            i += 1;
        }
        let name = s[ns..i].to_ascii_lowercase();
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        let mut value = String::new();
        if i < b.len() && b[i] == b'=' {
            i += 1;
            while i < b.len() && b[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < b.len() && (b[i] == b'"' || b[i] == b'\'') {
                let q = b[i];
                let vs = i + 1;
                i = vs;
                while i < b.len() && b[i] != q {
                    i += 1;
                }
                value = s[vs..i].to_string();
                i += 1;
            } else {
                let vs = i;
                while i < b.len() && !b[i].is_ascii_whitespace() {
                    i += 1;
                }
                value = s[vs..i].to_string();
            }
        }
        if !name.is_empty() {
            out.push((name, value));
        }
    }
    out
}

/// HTML's character references, the common named ones and numbers.
fn decode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        let end = after.find(';').filter(|e| *e <= 10);
        let decoded = end.and_then(|e| {
            let name = &after[..e];
            let c = match name {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some(' '),
                _ => name
                    .strip_prefix("#x")
                    .or_else(|| name.strip_prefix("#X"))
                    .and_then(|h| u32::from_str_radix(h, 16).ok())
                    .or_else(|| name.strip_prefix('#').and_then(|d| d.parse().ok()))
                    .and_then(char::from_u32),
            };
            c.map(|c| (c, e))
        });
        match decoded {
            Some((c, e)) => {
                out.push(c);
                rest = &after[e + 1..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> url::Url {
        url::Url::parse("https://example.org/articles/one").unwrap()
    }

    #[test]
    fn open_graph_first_then_title() {
        let html = r#"<html><head><title>Plain &amp; simple</title>
            <meta property="og:title" content="The &quot;real&quot; title">
            <META content='/img/card.png' property='og:image' />
            </head><body><meta property="og:title" content="not the head"></body>"#;
        let p = parse(html, &base());
        assert_eq!(p.title.as_deref(), Some("The \"real\" title"));
        assert_eq!(p.image.as_deref(), Some("https://example.org/img/card.png"));
        let only_title = parse("<head><title>\n  Plain &#8211; simple\n</title></head>", &base());
        assert_eq!(only_title, Preview { title: Some("Plain \u{2013} simple".into()), image: None });
    }

    #[test]
    fn twitter_tags_and_bad_pictures() {
        let html =
            r#"<meta name="twitter:title" content="Tweeted"><meta name="twitter:image" content="javascript:alert(1)">"#;
        let p = parse(html, &base());
        assert_eq!(p.title.as_deref(), Some("Tweeted"));
        assert_eq!(p.image, None);
    }

    #[test]
    fn addresses_and_sites() {
        assert!(is_address("https://www.example.org/x"));
        assert!(!is_address("example.org"));
        assert!(!is_address("ftp://example.org"));
        assert!(!is_address("see https://example.org"));
        assert_eq!(site("https://www.example.org/x"), "example.org");
        assert_eq!(picture_name("https://e.org/a/b/cat.JPG?x=1", "image/jpeg"), "cat.JPG");
        assert_eq!(picture_name("https://e.org/render?id=4", "image/png"), "Link.png");
        assert_eq!(decode("a &unknown; b &#x41;"), "a &unknown; b A");
    }
}
