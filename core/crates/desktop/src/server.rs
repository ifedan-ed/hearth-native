//! The Server field of sign-in, as the phone apps take it (Android's
//! ServerAddress, after Maintainer's 2026-11-30 "No address in Hearth, empty.
//! Let me and they input."): empty at first, what is typed becomes an
//! origin, and the last one used is kept (server.json in the app's config
//! folder) and offered again. Whether the origin is a Hearth is the
//! service's to say (its `connect` fails with "not a Hearth").

use std::path::{Path, PathBuf};

use crate::saved::{self, SavedError};

/// The origin for what was typed (`hearth.example.org`,
/// `https://hearth.example.org/files/`): scheme, host and port, https
/// unless http is typed; `None` when it is no web address.
pub fn origin(typed: &str) -> Option<String> {
    let text = typed.trim();
    if text.is_empty() || text.contains(char::is_whitespace) {
        return None;
    }
    let (scheme, rest) = match text.split_once("://") {
        Some((s, r)) => (s.to_ascii_lowercase(), r),
        None => ("https".to_string(), text),
    };
    if scheme != "https" && scheme != "http" {
        return None;
    }
    // The authority ends at the first `/`, `?` or `#`; no user part.
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.contains('@') {
        return None;
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (authority, None),
    };
    let host = host.to_ascii_lowercase();
    let host_ok = !host.is_empty()
        && host.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
        && (host.contains('.') || host == "localhost");
    if !host_ok {
        return None;
    }
    match port {
        None => Some(format!("{scheme}://{host}")),
        Some(p) if !p.is_empty() && p.parse::<u16>().is_ok() => Some(format!("{scheme}://{host}:{p}")),
        Some(_) => None,
    }
}

/// What the field and the app show for an origin: https:// left out.
pub fn shown(origin: &str) -> &str {
    origin.strip_prefix("https://").unwrap_or(origin)
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_typed_becomes_an_origin() {
        let cases = [
            ("hearth.example.org", Some("https://hearth.example.org")),
            ("  https://Hearth.Example.org/files/  ", Some("https://hearth.example.org")),
            ("http://127.0.0.1:8080", Some("http://127.0.0.1:8080")),
            ("localhost:3000", Some("https://localhost:3000")),
            ("hearth.example.org?x#y", Some("https://hearth.example.org")),
            ("", None),
            ("hearth example", None),
            ("ftp://hearth.example.org", None),
            ("intranet", None),
            ("user@hearth.example.org", None),
            ("hearth.example.org:99999", None),
        ];
        for (typed, want) in cases {
            assert_eq!(origin(typed).as_deref(), want, "{typed:?}");
        }
    }

    #[test]
    fn the_field_shows_an_origin_without_https() {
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
