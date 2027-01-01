//! The sign-in's Server field (docs/plans/desktop.md, section 3.1): what
//! the person typed becomes an origin (scheme, host, port), as the phone
//! apps' sign-in does it (apple/HearthKit ServerAddress, android/shared
//! ServerAddress), so every desktop app keeps the same address for the
//! same typing. The field starts empty: there is no default server
//! (AGENTS.md). Whether the origin is a Hearth is the service's `connect`
//! to find out; this only shapes the text. The last origin signed in to
//! is kept (server.json in the app's config folder) and offered again.

use std::path::{Path, PathBuf};

use crate::saved::{self, SavedError};

/// The origin for what was typed (`hearth.example.org`,
/// `https://hearth.example.org/files/`, `http://127.0.0.1:8080`): https
/// unless http is typed, the host in lower case, a path dropped; `None`
/// when it is no web address (empty, spaces, another scheme, a user name,
/// a host without a dot that is not `localhost` or an IPv6 address).
pub fn origin(typed: &str) -> Option<String> {
    let text = typed.trim();
    if text.is_empty() || text.chars().any(char::is_whitespace) {
        return None;
    }
    let (scheme, rest) = match text.split_once("://") {
        Some((scheme, rest)) => (scheme.to_ascii_lowercase(), rest),
        None => ("https".to_string(), text),
    };
    if scheme != "https" && scheme != "http" {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.contains('@') {
        return None;
    }
    let (host, port) = split_port(authority)?;
    let host = host.to_ascii_lowercase();
    let ipv6 = host.starts_with('[');
    if host.is_empty() || !(host.contains('.') || host == "localhost" || ipv6) {
        return None;
    }
    if !ipv6 && !host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-') {
        return None;
    }
    Some(match port {
        Some(p) => format!("{scheme}://{host}:{p}"),
        None => format!("{scheme}://{host}"),
    })
}

/// What the field shows for an origin: `https://` left out.
pub fn shown(origin: &str) -> &str {
    origin.strip_prefix("https://").unwrap_or(origin)
}

/// Where the last server is kept.
fn file(config: &Path) -> PathBuf {
    config.join("server.json")
}

/// The last server signed in to, offered in the Server field; none before
/// the first sign-in.
pub fn last(config: &Path) -> Result<Option<String>, SavedError> {
    saved::load(&file(config))
}

/// Keeps `origin` as the last server.
pub fn keep(config: &Path, origin: &str) -> Result<(), SavedError> {
    saved::save(&file(config), &origin)
}

/// `host[:port]` or `[v6][:port]`; `None` for a port that is not one.
fn split_port(authority: &str) -> Option<(&str, Option<u16>)> {
    let (host, port) = if let Some(end) = authority.strip_prefix('[').and_then(|_| authority.find(']')) {
        let (host, after) = authority.split_at(end + 1);
        match after.strip_prefix(':') {
            Some(p) => (host, Some(p)),
            None if after.is_empty() => (host, None),
            None => return None,
        }
    } else {
        match authority.split_once(':') {
            Some((host, p)) => (host, Some(p)),
            None => (authority, None),
        }
    };
    match port {
        None => Some((host, None)),
        Some(p) => p.parse::<u16>().ok().filter(|p| *p > 0).map(|p| (host, Some(p))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_becomes_an_origin() {
        let cases = [
            ("hearth.example.org", "https://hearth.example.org"),
            ("  Hearth.Example.ORG ", "https://hearth.example.org"),
            ("https://hearth.example.org/files/?x=1", "https://hearth.example.org"),
            ("HTTP://127.0.0.1:8080", "http://127.0.0.1:8080"),
            ("localhost:3000", "https://localhost:3000"),
            ("http://[::1]:8080/", "http://[::1]:8080"),
        ];
        for (typed, want) in cases {
            assert_eq!(origin(typed).as_deref(), Some(want), "{typed}");
        }
    }

    #[test]
    fn what_is_no_web_address_is_refused() {
        for typed in [
            "",
            "   ",
            "hearth example",
            "ftp://hearth.example",
            "hearth",
            "ada@hearth.example",
            "x.org:0",
            "x.org:http",
            "under_score.org",
        ] {
            assert_eq!(origin(typed), None, "{typed}");
        }
    }

    #[test]
    fn the_field_shows_https_origins_without_the_scheme() {
        assert_eq!(shown("https://hearth.example.org"), "hearth.example.org");
        assert_eq!(shown("http://127.0.0.1:8080"), "http://127.0.0.1:8080");
    }

    #[test]
    fn the_last_server_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(last(dir.path()).unwrap(), None);
        keep(dir.path(), "https://hearth.example.org").unwrap();
        assert_eq!(last(dir.path()).unwrap().as_deref(), Some("https://hearth.example.org"));
    }
}
