//! What a file in a chat is, by the web's rule (its
//! media/kind.ts): the type its sender gave unless that says nothing, else
//! the name's ending, else the first bytes once the file is opened. A
//! browser gives no type to much it does not know (a HEIC on Windows, a
//! picture without an ending).

/// How many first bytes [`by_bytes`] wants.
pub(crate) const HEAD: usize = 512;

/// The endings known here, each with its type; the first of a type is the
/// ending a file of it is given.
const ENDINGS: &[(&str, &str)] = &[
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("jfif", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("avif", "image/avif"),
    ("bmp", "image/bmp"),
    ("ico", "image/x-icon"),
    ("svg", "image/svg+xml"),
    ("heic", "image/heic"),
    ("heif", "image/heif"),
    ("mp4", "video/mp4"),
    ("m4v", "video/mp4"),
    ("webm", "video/webm"),
    ("mov", "video/quicktime"),
    ("mp3", "audio/mpeg"),
    ("m4a", "audio/mp4"),
    ("aac", "audio/aac"),
    ("wav", "audio/wav"),
    ("ogg", "audio/ogg"),
    ("oga", "audio/ogg"),
    ("flac", "audio/flac"),
    ("pdf", "application/pdf"),
    // Only for a file whose name has no ending of its own.
    ("webm", "audio/webm"),
];

/// Every type [`by_bytes`] can answer.
pub(crate) const SNIFFED: &[&str] = &[
    "image/png",
    "image/jpeg",
    "image/gif",
    "image/webp",
    "audio/wav",
    "image/avif",
    "image/heic",
    "audio/mp4",
    "video/quicktime",
    "video/mp4",
    "image/bmp",
    "application/pdf",
    "video/webm",
    "audio/mpeg",
    "audio/ogg",
    "audio/flac",
    "image/svg+xml",
];

/// A type in small letters, without its parameters, under its usual name.
fn plain_type(mime: &str) -> String {
    let m = mime.split(';').next().unwrap_or_default().trim().to_ascii_lowercase();
    match m.as_str() {
        "image/jpg" | "image/pjpeg" => "image/jpeg".into(),
        "image/x-png" => "image/png".into(),
        "image/x-ms-bmp" | "image/x-bmp" => "image/bmp".into(),
        "image/vnd.microsoft.icon" => "image/x-icon".into(),
        "image/svg" => "image/svg+xml".into(),
        _ => m,
    }
}

/// A type that says nothing of what the file is.
fn is_generic(plain: &str) -> bool {
    matches!(plain, "" | "application/x-download" | "application/x-binary")
        || plain
            .strip_prefix("application/")
            .or_else(|| plain.strip_prefix("binary/"))
            .is_some_and(|k| matches!(k, "octet-stream" | "x-unknown" | "unknown" | "binary"))
}

/// The ending of a name, in small letters ("" for none), without what a
/// device leaves out of a name it writes (spaces round it, control
/// characters), so none of these hides a page's.
fn ending(name: &str) -> String {
    let name: String = name.chars().filter(|c| !c.is_control()).collect();
    let name = name.trim();
    match name.rsplit_once('.') {
        Some((_, e)) if e.bytes().all(|b| b.is_ascii_alphanumeric()) => e.to_ascii_lowercase(),
        _ => String::new(),
    }
}

/// A file's type; without `head` as far as its type and name say ("" when
/// they say nothing).
pub(crate) fn type_of(name: &str, mime: &str, head: Option<&[u8]>) -> String {
    let plain = plain_type(mime);
    if !is_generic(&plain) {
        return plain;
    }
    let end = ending(name);
    match ENDINGS.iter().find(|(e, _)| *e == end) {
        Some((_, t)) => (*t).to_string(),
        None => head.map(by_bytes).unwrap_or_default().to_string(),
    }
}

/// The ending a file of this type is given ("" for one not known here).
pub(crate) fn ending_of(mime: &str) -> &'static str {
    ENDINGS.iter().find(|(_, t)| *t == mime).map(|(e, _)| *e).unwrap_or_default()
}

/// The type a file's first bytes say, or "".
pub(crate) fn by_bytes(b: &[u8]) -> &'static str {
    let at = |o: usize, s: &[u8]| b.get(o..o + s.len()) == Some(s);
    if at(0, b"\x89PNG\r\n\x1a\n") {
        return "image/png";
    }
    if at(0, b"\xff\xd8\xff") {
        return "image/jpeg";
    }
    if at(0, b"GIF87a") || at(0, b"GIF89a") {
        return "image/gif";
    }
    if at(0, b"RIFF") {
        return if at(8, b"WEBP") {
            "image/webp"
        } else if at(8, b"WAVE") {
            "audio/wav"
        } else {
            ""
        };
    }
    if at(4, b"ftyp") {
        return match b.get(8..12).unwrap_or_default() {
            b"avif" | b"avis" => "image/avif",
            b"heic" | b"heix" | b"heim" | b"heis" | b"hevc" | b"hevx" | b"hevm" | b"hevs" | b"mif1" | b"msf1" => {
                "image/heic"
            }
            b"M4A " | b"M4B " => "audio/mp4",
            b"qt  " => "video/quicktime",
            _ => "video/mp4",
        };
    }
    // BMP: two letters are few, so the four reserved bytes must be zero too.
    if at(0, b"BM") && b.len() > 14 && b[6..10] == [0; 4] {
        return "image/bmp";
    }
    if at(0, b"%PDF-") {
        return "application/pdf";
    }
    if at(0, b"\x1a\x45\xdf\xa3") {
        return "video/webm";
    }
    if at(0, b"ID3") {
        return "audio/mpeg";
    }
    if at(0, b"OggS") {
        return "audio/ogg";
    }
    if at(0, b"fLaC") {
        return "audio/flac";
    }
    if is_svg(&b[..b.len().min(HEAD)]) { "image/svg+xml" } else { "" }
}

/// Whether these first bytes are an SVG drawing's: `<svg` after nothing
/// but an XML line, comments and its doctype.
fn is_svg(head: &[u8]) -> bool {
    let text = String::from_utf8_lossy(head).to_ascii_lowercase();
    let mut rest = text.trim_start_matches('\u{feff}').trim_start();
    if rest.starts_with("<?xml") {
        rest = rest.split_once('>').map(|(_, r)| r.trim_start()).unwrap_or_default();
    }
    loop {
        let after = if rest.starts_with("<!--") {
            rest.split_once("-->")
        } else if rest.starts_with("<!doctype svg") {
            rest.split_once('>')
        } else {
            break;
        };
        rest = after.map(|(_, r)| r.trim_start()).unwrap_or_default();
    }
    rest.strip_prefix("<svg").is_some_and(|r| r.starts_with(|c: char| c == '>' || c.is_whitespace()))
}

/// Whether a file of this type is shown as a picture in the chat: the
/// kinds both phones draw. Any other (SVG, TIFF) is a file to open. A
/// phone too old for one (AVIF before Android 12) finds it cannot, and
/// shows the file instead.
pub(crate) fn is_drawn(mime: &str) -> bool {
    matches!(
        mime,
        "image/png"
            | "image/jpeg"
            | "image/gif"
            | "image/webp"
            | "image/avif"
            | "image/bmp"
            | "image/x-icon"
            | "image/heic"
            | "image/heif"
    )
}

/// Whether a file is a page or drawing that a viewer could run scripts
/// from or load the network for: HTML, SVG and their kin, by its type or
/// its name's ending (a viewer may go by either). Such a file is opened
/// as its text ([`crate::media`]).
pub(crate) fn is_page(name: &str, mime: &str) -> bool {
    let m = plain_type(mime);
    matches!(
        m.as_str(),
        "text/html"
            | "application/xhtml+xml"
            | "image/svg+xml"
            | "text/xml"
            | "application/xml"
            | "text/xsl"
            | "application/xslt+xml"
            | "multipart/related"
            | "application/x-webarchive"
    ) || matches!(
        ending(name).as_str(),
        "html"
            | "htm"
            | "xhtml"
            | "xht"
            | "shtml"
            | "mht"
            | "mhtml"
            | "svg"
            | "svgz"
            | "xml"
            | "xsl"
            | "xslt"
            | "webarchive"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_type_unless_it_says_nothing_then_the_name_then_the_bytes() {
        for (name, mime, want) in [
            ("a.png", "image/jpeg", "image/jpeg"),
            ("a", "Image/JPG; q=1", "image/jpeg"),
            ("a.bmp", "image/x-ms-bmp", "image/bmp"),
            ("IMG_1.HEIC", "", "image/heic"),
            ("d.svg", "application/octet-stream", "image/svg+xml"),
            ("d.avif", "binary/octet-stream", "image/avif"),
            ("scan.pdf", "application/x-download", "application/pdf"),
            ("page.html", "text/html", "text/html"),
            ("page.html", "", ""),
            ("noending", "", ""),
        ] {
            assert_eq!(type_of(name, mime, None), want, "{name} {mime}");
        }
        assert_eq!(type_of("noending", "", Some(b"\x89PNG\r\n\x1a\n")), "image/png");
        assert_eq!(type_of("a.docx", "", Some(b"PK\x03\x04")), "");
    }

    #[test]
    fn first_bytes_name_the_kind() {
        for (b, want) in [
            (&b"\xff\xd8\xff\xe0"[..], "image/jpeg"),
            (b"GIF89a", "image/gif"),
            (b"RIFF\0\0\0\0WEBPVP8 ", "image/webp"),
            (b"RIFF\0\0\0\0AVI ", ""),
            (b"\0\0\0\x18ftypheic", "image/heic"),
            (b"\0\0\0\x18ftypmif1", "image/heic"),
            (b"\0\0\0\x18ftypavif", "image/avif"),
            (b"\0\0\0\x18ftypisom", "video/mp4"),
            (b"\0\0\0\x18ftypqt  ", "video/quicktime"),
            (b"BM\x10\0\0\0\0\0\0\0\x36\0\0\0\x28", "image/bmp"),
            (b"BMW is a car maker", ""),
            (b"%PDF-1.7", "application/pdf"),
            (b"<svg xmlns='x'>", "image/svg+xml"),
            (b"\xef\xbb\xbf<?xml version='1.0'?>\n<!-- a --><!DOCTYPE svg>\n<SVG>", "image/svg+xml"),
            (b"<!-- never ends <svg>", ""),
            (b"<svgx>", ""),
            (b"<html><svg>", ""),
            (b"", ""),
        ] {
            assert_eq!(by_bytes(b), want, "{:?}", String::from_utf8_lossy(b));
        }
    }

    #[test]
    fn pages_are_known_by_either_word() {
        for (name, mime) in [
            ("a.html", "image/png"),
            ("a.png", "text/html; charset=utf-8"),
            ("a.SVG", ""),
            ("a.ht\u{1}ml ", ""),
            ("a", "application/xhtml+xml"),
        ] {
            assert!(is_page(name, mime), "{name} {mime}");
        }
        assert!(!is_page("notes.txt", "text/plain"));
        assert!(!is_page("walk.gpx", "application/gpx+xml"), "a track opens in its own app");
        assert!(!is_page("photo.jpg", "image/jpeg"));
    }
}
