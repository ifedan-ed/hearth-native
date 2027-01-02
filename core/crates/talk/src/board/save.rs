//! A call's whiteboard kept in its chat, as the web's Save does (Hearth's
//! call/Board.tsx and talk/attach.ts): a whiteboard document, which is a
//! picture any viewer shows with the drawing inside it, in the chat's
//! folder in Files (Talk/<chat>), shared with the members to edit, and a
//! card of it in the chat; saved over on each later Save. In an Encrypted
//! chat with people of other servers it goes as a file sealed into the
//! chat, as every file there does.

use super::Board;
use crate::payload::{Card, Payload};
use crate::{Error, Result, Talk};
use hearth_core_api::{Error as ApiError, types};
use hearth_crypt::talk::kind::MESSAGE;
use serde_json::json;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

/// The signature a PNG starts with, and the chunk after it (IHDR: 13 bytes
/// of contents, 12 around them).
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
const IHDR: usize = 25;
/// Read and change (Hearth's share rights).
const CAN_EDIT: i64 = 1 | 2;

impl Board {
    /// The drawing as an Excalidraw file's words, in plain ASCII so that
    /// any letters survive the picture's Latin-1 text.
    pub fn document(&self) -> String {
        let scene = json!({
            "type": "excalidraw",
            "version": 2,
            "source": "hearth",
            "elements": self.present(),
            "appState": {"viewBackgroundColor": "#ffffff"},
            "files": {},
        });
        let mut out = String::new();
        for unit in scene.to_string().encode_utf16() {
            match char::from_u32(unit.into()).filter(char::is_ascii) {
                Some(c) => out.push(c),
                None => out.push_str(&format!("\\u{unit:04x}")),
            }
        }
        out
    }
}

/// The checksum of a PNG's chunk (CRC-32).
fn crc(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0, |crc, b| {
        (0..8).fold(crc ^ u32::from(*b), |c, _| if c & 1 == 1 { (c >> 1) ^ 0xedb8_8320 } else { c >> 1 })
    })
}

/// A PNG with the drawing inside it: a text chunk under Excalidraw's name,
/// before any other, as Excalidraw reads the first one.
pub fn with_scene(png: &[u8], document: &str) -> Result<Vec<u8>> {
    let at = PNG.len() + IHDR;
    if !png.starts_with(PNG) || png.len() <= at {
        return Err(Error::Local("no picture of the whiteboard".into()));
    }
    let chunk = [b"tEXtapplication/vnd.excalidraw+json\0", document.as_bytes()].concat();
    let len = u32::try_from(chunk.len() - 4).map_err(|_| Error::Local("the whiteboard is too large".into()))?;
    Ok([&png[..at], &len.to_be_bytes(), &chunk, &crc(&chunk).to_be_bytes(), &png[at..]].concat())
}

/// A size for people, as the web writes it on a card.
fn size(n: i64) -> String {
    let mb = n as f64 / 1024.0 / 1024.0;
    match n {
        ..1024 => format!("{n} B"),
        1024..0x10_0000 => format!("{:.0} KB", n as f64 / 1024.0),
        _ if mb < 10.0 => format!("{mb:.1} MB"),
        _ => format!("{mb:.0} MB"),
    }
}

/// The name a board saved now gets, as the web's.
fn name(now: time::OffsetDateTime) -> String {
    let (y, m, d) = now.to_calendar_date();
    format!("Whiteboard {y}-{:02}-{d:02} {:02}.{:02}.excalidraw.png", u8::from(m), now.hour(), now.minute())
}

impl Talk {
    /// Keeps a board ([`Board::document`]) in the chat, with its `picture`,
    /// a PNG file the app drew. Answers where it was saved, for the next
    /// Save to go over it (`saved`); None when it went as a sealed file.
    pub async fn save_board(
        self: &Arc<Self>,
        room: i64,
        document: &str,
        picture: &Path,
        saved: Option<&str>,
    ) -> Result<Option<String>> {
        let local = |e: std::io::Error| Error::Local(e.to_string());
        let whole = with_scene(&std::fs::read(picture).map_err(local)?, document)?;
        let file = self.dir.join("staging").join(format!("board-{}.png", crate::hex(&rand::random::<[u8; 8]>())));
        std::fs::write(&file, &whole).map_err(local)?;
        let done = self.keep_board(room, &file, &whole, saved).await;
        let _ = std::fs::remove_file(&file);
        done
    }

    async fn keep_board(
        self: &Arc<Self>,
        room: i64,
        file: &Path,
        png: &[u8],
        saved: Option<&str>,
    ) -> Result<Option<String>> {
        let len = png.len() as u64;
        if let Some(path) = saved {
            self.put_board(path, true, file, len).await?;
            return Ok(Some(path.to_string()));
        }
        let r = self.store.talk_room(room)?.ok_or(Error::Missing("the chat"))?;
        let name = name(time::OffsetDateTime::now_utc());
        let members = self.api.talk_room(room).await?.members;
        // Somebody of another server is named by their address, an @ before it.
        if !r.standard && members.iter().any(|m| m.username.starts_with('@')) {
            let side = |i: usize| u32::from_be_bytes([png[i], png[i + 1], png[i + 2], png[i + 3]]);
            self.send_file(room, &file.to_string_lossy(), "image/png", &name, side(16), side(20), "", None)?;
            return Ok(None);
        }

        let folder = match r.name.replace(['/', '\\'], "-").trim() {
            "" => format!("/Talk/Chat {room}"),
            chat => format!("/Talk/{chat}"),
        };
        for path in ["/Talk", &folder] {
            match self.api.files_mkdir(&types::MkdirBodyBody { path: path.into(), e2ee: None }).await {
                Ok(_) | Err(ApiError::Api { status: 409, .. }) => {}
                Err(e) => return Err(e.into()),
            }
        }
        let stem = name.trim_end_matches(".excalidraw.png");
        let mut n = 1;
        let item = loop {
            let path =
                if n == 1 { format!("{folder}/{name}") } else { format!("{folder}/{stem} ({n}).excalidraw.png") };
            match self.put_board(&path, false, file, len).await {
                Err(Error::Api(ApiError::Api { status: 409, .. })) if n < 99 => n += 1,
                other => break other?,
            }
        };

        let mut shares = BTreeMap::new();
        for m in members.iter().filter(|m| m.user != self.me) {
            let far = m.username.strip_prefix('@');
            let body = types::ShareBody {
                path: Some(item.path.clone()),
                expected_file_id: Some(item.id),
                permissions: Some(CAN_EDIT),
                r#type: Some(if far.is_some() { "remote" } else { "user" }.into()),
                with_id: far.is_none().then_some(m.user),
                with: far.map(Into::into),
                ..Default::default()
            };
            let share = self.api.share_create(&body).await?;
            if let Some(address) = far {
                shares.insert(address.to_string(), share.id.to_string());
            }
        }
        let card = Card {
            kind: "sketch".into(),
            title: item.name,
            sub: Some(size(item.size)),
            url: format!("/files/id/{}", item.id),
            file: Some(item.id),
            mime: Some(item.mime),
            path: Some(item.path.clone()),
            by: Some(self.me),
            shares: (!shares.is_empty()).then_some(shares),
        };
        self.enqueue(room, MESSAGE, 0, &Payload { v: Some(1), card: Some(card), ..Default::default() }, None)?;
        Ok(Some(item.path))
    }

    async fn put_board(&self, path: &str, over: bool, file: &Path, len: u64) -> Result<types::FileItem> {
        let mut req = self.api.files_upload_request(Some(path), None, None, Some(over), None);
        req.headers.push(("Content-Type".into(), "image/png".into()));
        Ok(self.api.send_file(&req, file, 0, len).await?.decode("files-upload")?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::BoardPoint;

    #[test]
    fn the_drawing_is_read_back_from_the_picture() {
        let mut b = Board::new();
        let at = BoardPoint { x: 0.0, y: 0.0 };
        b.write("Caf\u{e9} \u{1f600}", "#1e1e1e", at);
        b.write("gone", "#1e1e1e", BoardPoint { x: 500.0, y: 0.0 });
        b.erase(BoardPoint { x: 510.0, y: 0.0 }, BoardPoint { x: 510.0, y: 0.0 }, 1.0);
        let text = b.document();
        assert!(text.is_ascii());
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!((v["type"].as_str(), v["elements"].as_array().unwrap().len()), (Some("excalidraw"), 1));
        assert_eq!(v["elements"][0]["text"], "Caf\u{e9} \u{1f600}");

        let rest = b"\0\0\0\0IEND\xae\x42\x60\x82";
        let png = [PNG, &[7; IHDR], rest].concat();
        let whole = with_scene(&png, &text).unwrap();
        assert_eq!(whole[..PNG.len() + IHDR], png[..PNG.len() + IHDR]);
        let chunk = &whole[PNG.len() + IHDR..whole.len() - rest.len()];
        assert_eq!(u32::from_be_bytes(chunk[..4].try_into().unwrap()) as usize, chunk.len() - 12);
        let words = &chunk[4..chunk.len() - 4];
        assert_eq!(words, ["tEXtapplication/vnd.excalidraw+json\0", &text].concat().as_bytes());
        assert_eq!(chunk[chunk.len() - 4..], crc(words).to_be_bytes());
        // The checksum every PNG ends with.
        assert_eq!(crc(b"IEND").to_be_bytes(), rest[8..]);
        assert!(with_scene(b"a JPEG", &text).is_err());
    }

    #[test]
    fn names_and_sizes_are_the_webs() {
        let at = time::OffsetDateTime::from_unix_timestamp(1_798_034_700).unwrap();
        assert_eq!(name(at), "Whiteboard 2026-12-23 14.05.excalidraw.png");
        for (n, said) in [(900, "900 B"), (2048, "2 KB"), (1_572_864, "1.5 MB"), (20 << 20, "20 MB")] {
            assert_eq!(size(n), said);
        }
    }
}
