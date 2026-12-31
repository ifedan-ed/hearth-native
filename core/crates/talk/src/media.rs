//! Files in a chat (docs/plans/talk-core.md, section 5): a photo, a file,
//! a voice note or a comic is Hearth's sealed stream (64 KiB chunks, a
//! fresh file key, no key block) uploaded as the room's attachment; the
//! message carries its id and key, as the web's sealFile and openFile.
//!
//! Sending: the file is sealed to the account's staging folder at once
//! (so the upload survives the app stopping) and the send waits in the
//! outbox until the upload is done. Opening: the sealed bytes are fetched
//! to the cache, opened chunk by chunk to a plain file beside them, and
//! the sealed copy removed; later opens read the plain file.

use crate::kind;
use crate::payload::{FileRef, Payload, Voice, Xkcd};
use crate::view::Message;
use crate::{Error, Result, Talk, b64, unb64};
use hearth_core_api::RawRequest;
use hearth_crypt::stream::{Header, StreamKey, plain_size};
use hearth_crypt::talk::kind::MESSAGE;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::Arc;

/// The chunk size's exponent: 64 KiB, as the web's.
const CHUNK_EXP: u8 = 16;
/// The largest file sealed into a chat (Hearth keeps 26 MiB sealed;
/// larger ones go through Files, as on the web).
pub const MAX_FILE: u64 = 25 << 20;

/// A comic Hearth's index found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comic {
    /// Its number.
    pub num: i64,
    /// Its title.
    pub title: String,
    /// Its alt text.
    pub alt: String,
}

impl Talk {
    /// Sends a photo, video or file from the device, maybe with words.
    #[allow(clippy::too_many_arguments)]
    pub fn send_file(
        self: &Arc<Self>,
        room: i64,
        path: &str,
        mime: &str,
        name: &str,
        width: u32,
        height: u32,
        caption: &str,
        reply_to: Option<&str>,
    ) -> Result<Message> {
        let (staged, key, size) = self.stage(Path::new(path))?;
        // Named here when the device gave no type, so every reader knows it.
        let known = kind::type_of(name, mime, Some(&head(Path::new(path))));
        let file = FileRef {
            id: 0,
            key: b64(&key),
            mime: if known.is_empty() { mime.to_string() } else { known },
            name: name.to_string(),
            size: size as i64,
            w: (width > 0).then_some(width),
            h: (height > 0).then_some(height),
        };
        let payload = Payload {
            v: Some(1),
            text: (!caption.is_empty()).then(|| caption.to_string()),
            file: Some(file),
            reply: self.quote(room, reply_to)?,
            ..Default::default()
        };
        self.enqueue(room, MESSAGE, 0, &payload, Some(staged))
    }

    /// Sends a voice note: the recording, its length and its loudness in
    /// 48 steps (0 to 255), drawn before it is fetched.
    pub fn send_voice(
        self: &Arc<Self>,
        room: i64,
        path: &str,
        mime: &str,
        duration_ms: i64,
        waveform: &[u8],
    ) -> Result<Message> {
        let (staged, key, _) = self.stage(Path::new(path))?;
        let voice = Voice {
            id: 0,
            key: b64(&key),
            mime: mime.to_string(),
            dur: duration_ms as f64 / 1000.0,
            wave: b64(waveform),
        };
        let payload = Payload { v: Some(1), voice: Some(voice), ..Default::default() };
        self.enqueue(room, MESSAGE, 0, &payload, Some(staged))
    }

    /// Comics from Hearth's xkcd index, by number or words.
    pub async fn xkcd(&self, query: &str) -> Result<Vec<Comic>> {
        let r = self.api.talk_xkcd(Some(query)).await?;
        Ok(r.comics.into_iter().map(|c| Comic { num: c.num, title: c.title, alt: c.alt }).collect())
    }

    /// Sends an xkcd comic: its picture fetched through Hearth and sealed
    /// into the chat like a sticker, with the comic's card.
    pub async fn send_xkcd(self: &Arc<Self>, room: i64, comic: &Comic) -> Result<Message> {
        let plain = self.dir.join("staging").join(format!("xkcd-{}", comic.num));
        let ans = self.api.fetch_to(&self.api.talk_xkcd_picture_request(comic.num), &plain).await?;
        if let Some(e) = ans.refusal() {
            return Err(e.into());
        }
        let mime = ans.header("content-type").unwrap_or("image/png").to_string();
        let staged = self.stage(&plain);
        let _ = std::fs::remove_file(&plain);
        let (staged, key, size) = staged?;
        let pic =
            FileRef { id: 0, key: b64(&key), mime, name: comic.title.clone(), size: size as i64, w: None, h: None };
        let payload = Payload {
            v: Some(1),
            pic: Some(pic),
            xkcd: Some(Xkcd { num: comic.num, title: comic.title.clone(), alt: comic.alt.clone() }),
            ..Default::default()
        };
        self.enqueue(room, MESSAGE, 0, &payload, Some(staged))
    }

    /// Seals a file to the staging folder under a fresh key: the staged
    /// path, the key and the plain size.
    pub(crate) fn stage(&self, src: &Path) -> Result<(String, [u8; 32], u64)> {
        let size = std::fs::metadata(src).map_err(|e| Error::Local(e.to_string()))?.len();
        if size > MAX_FILE {
            return Err(Error::Local("larger than a chat takes (25 MB)".into()));
        }
        let key = *hearth_crypt::random_key()?;
        let header = Header::random(CHUNK_EXP)?;
        let dest = self.dir.join("staging").join(crate::hex(&rand::random::<[u8; 16]>()));
        seal_file(src, &dest, &key, header).map_err(|e| Error::Local(e.to_string()))?;
        Ok((dest.to_string_lossy().into_owned(), key, size))
    }

    /// Uploads a sealed file to the room: its attachment id.
    pub(crate) async fn upload(&self, room: i64, sealed: &Path) -> Result<i64> {
        let len = std::fs::metadata(sealed)
            .map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound => Error::Missing("the file"),
                _ => Error::Local(e.to_string()),
            })?
            .len();
        let mut req: RawRequest = self.api.talk_put_attachment_request(room);
        req.headers.push(("Content-Type".into(), "application/octet-stream".into()));
        let ans = self.api.send_file(&req, sealed, 0, len).await?;
        // A stream operation has no generated answer type: Hearth's
        // TalkIDOutputBody is {"id": n}.
        #[derive(serde::Deserialize)]
        struct Id {
            id: i64,
        }
        let out: Id = ans.decode("talk-put-attachment")?;
        Ok(out.id)
    }

    /// A message's file, opened: a plain file's path (fetched and opened
    /// once, then from the cache).
    pub async fn attachment(&self, room: i64, key: &str) -> Result<String> {
        let m = self.message(room, key)?.ok_or(Error::Missing("the message"))?;
        // A GIF names GIPHY's address, not a file of the chat.
        if let crate::payload::Body::Gif { url, .. } = &m.body {
            return self.gif_picture(url).await;
        }
        let media = m.body.media().ok_or(Error::Missing("a file"))?.clone();
        if let Some(sticker) = media.pack_sticker {
            return self.pack_sticker(sticker).await;
        }
        self.open_media(room, &media).await
    }

    /// A sealed attachment of the room opened to a plain file in the
    /// cache (fetched and opened once; later from the cache).
    pub(crate) async fn open_media(&self, room: i64, media: &crate::payload::Media) -> Result<String> {
        let base = format!("{room}-{}", media.id);
        let cache = self.dir.join("cache");
        let plain = cache.join(format!("{base}{}", extension(&media.mime, &media.name)));
        // Whether only the bytes can say what it is; such a file is kept
        // under the ending they gave when it was first opened.
        let unnamed = kind::type_of(&media.name, &media.mime, None).is_empty() && !kind::is_page(&media.name, "");
        if unnamed && let Some(kept) = kept_by_bytes(&cache, &base) {
            return Ok(kept);
        }
        if plain.exists() {
            let caf = plain.with_extension("caf");
            if caf.exists() && !self.plays_webm {
                return Ok(caf.to_string_lossy().into_owned());
            }
            return Ok(plain.to_string_lossy().into_owned());
        }
        let sealed = plain.with_extension("sealed");
        let ans = self.api.fetch_to(&self.api.talk_attachment_request(room, media.id), &sealed).await?;
        if let Some(e) = ans.refusal() {
            return Err(e.into());
        }
        let file_key: [u8; 32] = unb64(&media.key)?.try_into().map_err(|_| Error::Crypto)?;
        let opened = open_file(&sealed, &plain, &file_key);
        let _ = std::fs::remove_file(&sealed);
        if opened.is_err() {
            let _ = std::fs::remove_file(&plain);
        }
        opened?;
        if unnamed {
            let ending = sniffed_ending(&head(&plain));
            if !ending.is_empty() {
                let named = cache.join(format!("{base}{ending}"));
                std::fs::rename(&plain, &named).map_err(|e| Error::Local(e.to_string()))?;
                return Ok(named.to_string_lossy().into_owned());
            }
        }
        if media.mime.starts_with("audio/webm") && !self.plays_webm {
            return voice_playable(&plain.to_string_lossy());
        }
        Ok(plain.to_string_lossy().into_owned())
    }

    /// A pack's sticker as a plain WebP file: the server keeps the
    /// pack's pictures once for everybody, so it is fetched as it is (no
    /// file key) and kept once per sticker, whichever chat shows it.
    pub(crate) async fn pack_sticker(&self, sticker: i64) -> Result<String> {
        let plain = self.dir.join("cache").join(format!("sticker-{sticker}.webp"));
        if plain.exists() {
            return Ok(plain.to_string_lossy().into_owned());
        }
        // Fetched beside its place and moved there whole, so a stopped
        // fetch never leaves half a picture that would be taken as kept.
        let part = plain.with_extension("part");
        let ans = self.api.fetch_to(&self.api.talk_set_sticker_request(sticker), &part).await?;
        if let Some(e) = ans.refusal() {
            let _ = std::fs::remove_file(&part);
            return Err(e.into());
        }
        std::fs::rename(&part, &plain).map_err(|e| Error::Local(e.to_string()))?;
        Ok(plain.to_string_lossy().into_owned())
    }

    /// A room's picture as a plain file (cached per version), or None.
    pub async fn picture(&self, room: i64) -> Result<Option<String>> {
        let Some(r) = self.store.talk_room(room)? else { return Ok(None) };
        if r.picture == 0 {
            return Ok(None);
        }
        let path = self.dir.join("cache").join(format!("picture-{room}-{}", r.picture));
        if !path.exists() {
            let part = path.with_extension("part");
            let ans = self.api.fetch_to(&self.api.talk_picture_request(room, None, Some(r.picture)), &part).await?;
            if let Some(e) = ans.refusal() {
                let _ = std::fs::remove_file(&part);
                return Err(e.into());
            }
            std::fs::rename(&part, &path).map_err(|e| Error::Local(e.to_string()))?;
        }
        Ok(Some(path.to_string_lossy().into_owned()))
    }
}

/// A WebM voice message repackaged as CAF beside it (voice.rs), for a
/// platform whose players read no WebM: the CAF's path. The WebM stays,
/// so the message is never fetched again.
pub fn voice_playable(webm_path: &str) -> Result<String> {
    let webm = Path::new(webm_path);
    let caf = webm.with_extension("caf");
    let bytes = std::fs::read(webm).map_err(|e| Error::Local(e.to_string()))?;
    std::fs::write(&caf, crate::voice::webm_to_caf(&bytes)?).map_err(|e| Error::Local(e.to_string()))?;
    Ok(caf.to_string_lossy().into_owned())
}

/// Writes the payload's file id once its upload is done.
pub(crate) fn set_id(p: &mut Payload, id: i64) {
    for f in [p.file.as_mut(), p.pic.as_mut()].into_iter().flatten() {
        f.id = id;
    }
    if let Some(v) = p.voice.as_mut() {
        v.id = id;
    }
    // A text's link preview carries its picture (the send's only file).
    if let Some(pic) = p.preview.as_mut().and_then(|v| v.pic.as_mut()) {
        pic.id = id;
    }
}

/// A client id (32 hex digits) as its 16 bytes.
pub(crate) fn unhex16(s: &str) -> Result<[u8; 16]> {
    let mut out = [0u8; 16];
    if s.len() != 32 {
        return Err(Error::Crypto);
    }
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).map_err(|_| Error::Crypto)?;
    }
    Ok(out)
}

/// A file name's extension for the cache (so the platform's viewers know
/// the type): the name's own, else one from the type. The name is the
/// sender's: only letters and digits are taken from it, and never the
/// endings of the core's own files beside this one. A page or an SVG
/// drawing (by its type or its name) ends in `.txt`: the viewers a phone
/// opens it with then show its text, and neither run a script of it nor
/// load anything for it.
fn extension(mime: &str, name: &str) -> String {
    let own = own_extension(mime, name);
    if kind::is_page(name, mime) { format!("{own}.txt") } else { own }
}

/// The ending for a file only its first bytes name ("" when they do not).
fn sniffed_ending(head: &[u8]) -> String {
    let mime = kind::by_bytes(head);
    if mime.is_empty() { String::new() } else { extension(mime, "") }
}

/// A file opened before and kept under the ending its bytes gave it.
fn kept_by_bytes(cache: &Path, base: &str) -> Option<String> {
    let kept = kind::SNIFFED.iter().map(|m| cache.join(format!("{base}{}", extension(m, "")))).find(|p| p.exists())?;
    Some(kept.to_string_lossy().into_owned())
}

/// A file's first bytes (none when it cannot be read).
fn head(path: &Path) -> Vec<u8> {
    let mut b = Vec::new();
    if let Ok(f) = std::fs::File::open(path) {
        let _ = f.take(kind::HEAD as u64).read_to_end(&mut b);
    }
    b
}

/// [`extension`] before a page's `.txt`.
fn own_extension(mime: &str, name: &str) -> String {
    let plain = |e: &&str| {
        !e.is_empty()
            && e.len() <= 8
            && e.bytes().all(|b| b.is_ascii_alphanumeric())
            && !["sealed", "part"].contains(&e.to_ascii_lowercase().as_str())
    };
    if let Some(ext) = Path::new(name).extension().and_then(|e| e.to_str()).filter(plain) {
        return format!(".{ext}");
    }
    match kind::ending_of(&kind::type_of("", mime, None)) {
        "" => String::new(),
        ext => format!(".{ext}"),
    }
}

/// Seals `src` into `dest`: the header, then each chunk (the last one
/// marked), as Hearth's sealed stream.
pub fn seal_file(src: &Path, dest: &Path, key: &[u8; 32], header: Header) -> std::io::Result<()> {
    let mut input = std::fs::File::open(src)?;
    let mut out = std::io::BufWriter::new(std::fs::File::create(dest)?);
    out.write_all(header.as_bytes())?;
    let sk = StreamKey::new(key, header);
    let size = sk.header().chunk_size();
    let mut cur = vec![0u8; size];
    let mut n = read_full(&mut input, &mut cur)?;
    let mut index = 0u64;
    loop {
        // Read one ahead: a chunk is the last when nothing follows it.
        let mut next = vec![0u8; size];
        let m = if n == size { read_full(&mut input, &mut next)? } else { 0 };
        let last = m == 0;
        out.write_all(&sk.seal_chunk(index, last, &cur[..n]))?;
        if last {
            break;
        }
        cur = next;
        n = m;
        index += 1;
    }
    out.flush()
}

/// Opens a sealed stream from `src` into `dest`; any changed byte or a
/// wrong key fails.
pub fn open_file(src: &Path, dest: &Path, key: &[u8; 32]) -> Result<()> {
    let sealed = std::fs::read(src).map_err(|e| Error::Local(e.to_string()))?;
    let header = Header::parse(&sealed)?;
    // A chat's file has no key block (a key id would mean a Files file).
    if header.key_id().is_some() {
        return Err(Error::Crypto);
    }
    let hl = header.len();
    let plain = plain_size(sealed.len() as u64, header.exp(), hl)?;
    let size = header.chunk_size();
    let sk = StreamKey::new(key, header);
    let count = plain.div_ceil(size as u64).max(1);
    let mut out = std::io::BufWriter::new(std::fs::File::create(dest).map_err(|e| Error::Local(e.to_string()))?);
    let mut at = hl;
    for i in 0..count {
        let len = (size as u64).min(plain - i * size as u64) as usize + 16;
        let chunk = sealed.get(at..at + len).ok_or(Error::Crypto)?;
        out.write_all(&sk.open_chunk(i, i + 1 == count, chunk)?).map_err(|e| Error::Local(e.to_string()))?;
        at += len;
    }
    out.flush().map_err(|e| Error::Local(e.to_string()))
}

/// Reads until `buf` is full or the file ends: the bytes read.
fn read_full(r: &mut impl Read, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match r.read(&mut buf[n..])? {
            0 => break,
            k => n += k,
        }
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_senders_name_gives_only_a_plain_ending() {
        assert_eq!(extension("application/pdf", "Plan.final.PDF"), ".PDF");
        assert_eq!(extension("image/png", "../../files/x.png"), ".png");
        // Nothing but letters and digits, and never an ending the core
        // gives its own files beside this one: the type's instead.
        for name in ["x.a\\..\\b", "x.p g", "x.sealed", "x.PART", "x.", "..", "", "x.waytoolong"] {
            assert_eq!(extension("application/pdf", name), ".pdf", "{name}");
            assert_eq!(extension("text/x-other", name), "", "{name}");
        }
    }

    /// A page or a drawing is kept as text, whichever word says it is one.
    #[test]
    fn a_page_is_kept_as_text() {
        assert_eq!(extension("text/html", "page.html"), ".html.txt");
        assert_eq!(extension("image/svg+xml", "logo"), ".svg.txt");
        assert_eq!(extension("application/pdf", "trick.HTML"), ".HTML.txt");
        assert_eq!(extension("text/html", "photo.png"), ".png.txt");
        assert_eq!(extension("text/html", ""), ".txt");
        assert_eq!(sniffed_ending(b"<svg onload='x()'>"), ".svg.txt");
        assert_eq!(sniffed_ending(b"\x89PNG\r\n\x1a\n"), ".png");
        assert_eq!(sniffed_ending(b"PK"), "");
    }

    /// Every kind the bytes can name is found again under its ending.
    #[test]
    fn a_file_named_by_its_bytes_is_found_again() {
        for mime in kind::SNIFFED {
            let dir = tempfile::tempdir().unwrap();
            assert_eq!(kept_by_bytes(dir.path(), "1-2"), None);
            std::fs::write(dir.path().join(format!("1-2{}", extension(mime, ""))), "x").unwrap();
            assert!(kept_by_bytes(dir.path(), "1-2").is_some(), "{mime}");
        }
    }
}
