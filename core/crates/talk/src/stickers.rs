//! The composer's picker: stickers, GIFs and the device's own notes on
//! voice notes, as Hearth's web offers them (its media/Picker.tsx and
//! media/Stickers.tsx; docs/talk-format.md, "A sticker from a pack").
//!
//! - Sticker packs: the person's packs brought in from Telegram
//!   (GET /talk/sticker-sets), sent by reference to the server's picture
//!   of the sticker (nothing sealed or uploaded); and the packs an admin
//!   uploaded (GET /talk/media's `packs`), whose picture is sealed into
//!   the chat as the web's sealPicture does. Either way the message is
//!   sealed like any other in an Encrypted chat (send.rs), so the server
//!   never sees which sticker a message carries.
//! - Recent stickers: kept on this device only, per account (the web
//!   keeps them in the browser), newest first, at most [`RECENT_MAX`].
//! - GIFs and GIPHY's stickers: searched and fetched by this device from
//!   GIPHY itself (GIPHY's rules), with the key Hearth hands out while the
//!   admins have GIFs on; the message names GIPHY's own addresses.
//! - Transcripts of voice notes: the platform's on-device recognition
//!   writes them; they are kept in the account's cache alone and never
//!   sent anywhere.

use crate::payload::{FileRef, Gif, PackSticker, Payload, StickerMark};
use crate::view::Message;
use crate::{Error, Result, Talk, b64};
use hearth_crypt::talk::kind;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Recent stickers kept, as the web's.
pub const RECENT_MAX: usize = 20;
/// GIPHY's API.
const GIPHY_API: &str = "https://api.giphy.com/v1";
/// Results a search gives, as the web's.
const GIPHY_LIMIT: u32 = 24;
/// The largest answer read from GIPHY (a search's JSON, a GIF's WebP).
const GIPHY_MAX: usize = 16 << 20;

/// A pack in the picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pack {
    /// The pack's id: a Telegram pack's set, or an admin's pack.
    pub id: i64,
    /// Its name as the picker shows it.
    pub title: String,
    /// Where bringing it in stands (an admin's pack is always ready).
    pub state: PackState,
    /// How many stickers Telegram says it has (0 until known).
    pub total: i64,
    /// The stickers kept so far, in the pack's order.
    pub stickers: Vec<Sticker>,
}

/// Where a Telegram pack stands on the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackState {
    /// Every sticker is in.
    Ready,
    /// Hearth is still bringing it in: ask again in a moment.
    Fetching,
    /// It failed, in Hearth's words.
    Failed(String),
}

/// A sticker the picker offers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sticker {
    /// The sticker's id: of a Telegram pack's (`sealed` false) or an
    /// admin's pack's (`sealed` true); the two count apart.
    pub id: i64,
    /// The pack it is from.
    pub set: i64,
    /// The emoji it is filed under (a Telegram pack's), or its name (an
    /// admin's): what the picker's search reads.
    pub emoji: String,
    /// The picture's width in pixels.
    pub width: u32,
    /// Its height.
    pub height: u32,
    /// An animated WebP.
    pub animated: bool,
    /// An admin's pack's: sent sealed into the chat.
    pub sealed: bool,
    /// The picture's type (an admin's pack's may be PNG, GIF, JPEG).
    pub mime: String,
}

/// The picker's Stickers tab and whether it has a GIFs tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picker {
    /// The packs: the person's from Telegram in their order, then the
    /// admins' uploaded packs.
    pub packs: Vec<Pack>,
    /// Stickers sent from this device lately, newest first; those whose
    /// pack is no longer in the picker are left out (and forgotten).
    pub recent: Vec<Sticker>,
    /// GIPHY's GIFs and stickers are on (the admins' switch and a key).
    pub gifs: bool,
}

/// What GIPHY offers in a search: GIFs, or its stickers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GifKind {
    /// GIFs.
    Gifs,
    /// GIPHY's stickers (pictures with no ground).
    Stickers,
}

/// A GIPHY result: what a message carries, and the small preview the
/// picker shows.
#[derive(Debug, Clone, PartialEq)]
pub struct GifResult {
    /// As the message names it (GIPHY's addresses).
    pub gif: Gif,
    /// The picker's preview (GIPHY's small WebP).
    pub preview: String,
}

/// One entry of the recent list as kept on the device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Recent {
    id: i64,
    #[serde(default)]
    sealed: bool,
}

/// Whether `url` is GIPHY's media (the web's rule, media/Rich.tsx): a
/// message's GIF names another's addresses, and only GIPHY's are fetched.
pub fn is_giphy(url: &str) -> bool {
    let Ok(u) = url::Url::parse(url) else { return false };
    let Some(host) = u.host_str() else { return false };
    let Some(sub) = host.strip_suffix(".giphy.com") else { return false };
    u.scheme() == "https"
        && u.port().is_none()
        && (sub == "i" || sub.strip_prefix("media").is_some_and(|n| n.chars().all(|c| c.is_ascii_digit())))
}

/// GIPHY's search (or trending, for no words) as the web asks it: rated
/// G, as chats include guests and teams.
pub fn giphy_url(key: &str, what: GifKind, query: &str) -> String {
    let kind = match what {
        GifKind::Gifs => "gifs",
        GifKind::Stickers => "stickers",
    };
    let q = query.trim();
    let mut u = url::Url::parse(&format!("{GIPHY_API}/{kind}/{}", if q.is_empty() { "trending" } else { "search" }))
        .expect("GIPHY's address parses");
    {
        let mut p = u.query_pairs_mut();
        p.append_pair("api_key", key)
            .append_pair("limit", &GIPHY_LIMIT.to_string())
            .append_pair("rating", "g")
            .append_pair("bundle", "messaging_non_clips");
        if !q.is_empty() {
            p.append_pair("q", q);
        }
    }
    u.to_string()
}

/// GIPHY's answer read into results, as the web's toGif: the fixed-height
/// WebP is what is sent, the small one the preview; a result without a
/// WebP of GIPHY's own is left out.
pub fn read_giphy(body: &[u8], what: GifKind) -> Result<Vec<GifResult>> {
    #[derive(Deserialize)]
    struct Answer {
        #[serde(default)]
        data: Vec<Item>,
    }
    #[derive(Deserialize)]
    struct Item {
        #[serde(default)]
        id: String,
        #[serde(default)]
        title: String,
        #[serde(default)]
        url: String,
        #[serde(default)]
        images: std::collections::HashMap<String, Image>,
    }
    #[derive(Deserialize)]
    struct Image {
        #[serde(default)]
        webp: Option<String>,
        #[serde(default)]
        width: Option<String>,
        #[serde(default)]
        height: Option<String>,
    }
    let a: Answer = serde_json::from_slice(body).map_err(|e| Error::Local(format!("GIPHY's answer: {e}")))?;
    let kind = match what {
        GifKind::Gifs => "gif",
        GifKind::Stickers => "sticker",
    };
    Ok(a.data
        .into_iter()
        .filter_map(|it| {
            let full = it.images.get("fixed_height")?;
            let webp = full.webp.clone().filter(|w| is_giphy(w))?;
            let preview = it
                .images
                .get("fixed_height_small")
                .and_then(|s| s.webp.clone())
                .filter(|w| is_giphy(w))
                .unwrap_or_else(|| webp.clone());
            let size = |s: &Option<String>| s.as_deref().and_then(|v| v.parse().ok()).filter(|v| *v > 0).unwrap_or(200);
            Some(GifResult {
                gif: Gif {
                    kind: kind.into(),
                    id: it.id,
                    title: it.title,
                    webp,
                    w: size(&full.width),
                    h: size(&full.height),
                    page: it.url,
                },
                preview,
            })
        })
        .collect())
}

/// The picker's search over the stickers shown: the words typed match a
/// sticker's emoji (typed as emoji, the variation mark aside), its name,
/// or its pack's title; `names` gives an emoji's words in the platform's
/// own table (Unicode's names: "heart" finds ❤️). Nothing typed: all.
pub fn search_stickers(packs: &[Pack], query: &str, names: &dyn Fn(&str) -> String) -> Vec<Sticker> {
    let bare = |s: &str| s.replace('\u{fe0f}', "");
    let q = bare(query.trim()).to_lowercase();
    let mut out = Vec::new();
    for p in packs {
        let pack_hit = !q.is_empty() && p.title.to_lowercase().contains(&q);
        for s in &p.stickers {
            if q.is_empty()
                || pack_hit
                || bare(&s.emoji).to_lowercase().contains(&q)
                || names(&s.emoji).to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(&q))
            {
                out.push(s.clone());
            }
        }
    }
    out
}

impl Talk {
    /// The picker's packs, the recent stickers and whether GIFs are on:
    /// the person's Telegram packs and Hearth's offer, asked together.
    pub async fn sticker_picker(&self) -> Result<Picker> {
        let (sets, offer) = tokio::join!(self.api.talk_sticker_sets(), self.api.talk_media());
        let sets = sets?;
        let offer = offer?;
        let key = offer.giphy_key.clone().filter(|k| offer.gifs && !k.is_empty());
        *self.giphy.lock().unwrap_or_else(|e| e.into_inner()) = key.clone();
        let mut packs: Vec<Pack> = sets
            .sets
            .into_iter()
            .map(|s| Pack {
                id: s.id,
                title: if s.title.is_empty() { s.name } else { s.title },
                state: match s.state.as_str() {
                    "fetching" => PackState::Fetching,
                    "failed" => PackState::Failed(s.error.unwrap_or_default()),
                    _ => PackState::Ready,
                },
                total: s.total,
                stickers: s
                    .stickers
                    .into_iter()
                    .map(|t| Sticker {
                        id: t.id,
                        set: s.id,
                        emoji: t.emoji,
                        width: t.w.max(0) as u32,
                        height: t.h.max(0) as u32,
                        animated: t.animated.unwrap_or(false),
                        sealed: false,
                        mime: "image/webp".into(),
                    })
                    .collect(),
            })
            .collect();
        packs.extend(offer.packs.into_iter().filter(|p| !p.stickers.is_empty()).map(|p| {
            Pack {
                id: p.id,
                title: p.name,
                state: PackState::Ready,
                total: p.stickers.len() as i64,
                stickers: p
                    .stickers
                    .into_iter()
                    .map(|t| Sticker {
                        id: t.id,
                        set: p.id,
                        emoji: t.name,
                        width: t.width.max(0) as u32,
                        height: t.height.max(0) as u32,
                        animated: t.mime == "image/gif",
                        sealed: true,
                        mime: t.mime,
                    })
                    .collect(),
            }
        }));
        let recent = self.recent_in(&packs);
        Ok(Picker { packs, recent, gifs: key.is_some() })
    }

    /// The recent list as kept, matched to the stickers offered now; the
    /// ones no longer offered (a pack taken out or removed) are forgotten.
    fn recent_in(&self, packs: &[Pack]) -> Vec<Sticker> {
        let kept = self.read_recent();
        let offered =
            |r: &Recent| packs.iter().flat_map(|p| &p.stickers).find(|s| s.id == r.id && s.sealed == r.sealed);
        let found: Vec<Sticker> = kept.iter().filter_map(|r| offered(r).cloned()).collect();
        if found.len() != kept.len() {
            self.write_recent(&found.iter().map(|s| Recent { id: s.id, sealed: s.sealed }).collect::<Vec<_>>());
        }
        found
    }

    fn recent_path(&self) -> PathBuf {
        self.dir.join("stickers-recent.json")
    }

    fn read_recent(&self) -> Vec<Recent> {
        std::fs::read(self.recent_path())
            .ok()
            .and_then(|b| serde_json::from_slice::<Vec<Recent>>(&b).ok())
            .unwrap_or_default()
    }

    /// Kept whole or not at all (written beside and moved), so a stop
    /// half-way never leaves a list that does not read.
    fn write_recent(&self, list: &[Recent]) {
        let path = self.recent_path();
        let part = path.with_extension("part");
        let bytes = serde_json::to_vec(&list[..list.len().min(RECENT_MAX)]).unwrap_or_default();
        if std::fs::write(&part, bytes).is_ok() {
            let _ = std::fs::rename(&part, &path);
        }
    }

    /// The sticker goes to the front of the recent list.
    fn note_recent(&self, s: &Sticker) {
        let mut list = vec![Recent { id: s.id, sealed: s.sealed }];
        list.extend(self.read_recent().into_iter().filter(|r| !(r.id == s.id && r.sealed == s.sealed)));
        self.write_recent(&list);
    }

    /// A sticker's picture as a file: for a Telegram pack's, `still` is
    /// the small still the picker shows, else the picture a chat shows
    /// (an animated WebP when the sticker moves); an admin's pack's has
    /// one picture for both. Fetched once, then kept.
    pub async fn sticker_picture(&self, s: &Sticker, still: bool) -> Result<String> {
        if !s.sealed && !still {
            return self.pack_sticker(s.id).await;
        }
        let (name, req) = if s.sealed {
            (format!("packsticker-{}", s.id), self.api.talk_sticker_request(s.id))
        } else {
            (format!("sticker-{}-thumb.webp", s.id), self.api.talk_set_sticker_thumb_request(s.id))
        };
        let plain = self.dir.join("cache").join(name);
        if plain.exists() {
            return Ok(plain.to_string_lossy().into_owned());
        }
        let part = plain.with_extension("part");
        let ans = self.api.fetch_to(&req, &part).await?;
        if let Some(e) = ans.refusal() {
            let _ = std::fs::remove_file(&part);
            return Err(e.into());
        }
        std::fs::rename(&part, &plain).map_err(|e| Error::Local(e.to_string()))?;
        Ok(plain.to_string_lossy().into_owned())
    }

    /// Sends a sticker from the picker. A Telegram pack's goes by
    /// reference (the server's picture, docs/talk-format.md); an admin's
    /// pack's picture is sealed into the chat as a sticker, as the web's.
    pub async fn send_sticker(self: &Arc<Self>, room: i64, s: &Sticker) -> Result<Message> {
        let (dims_w, dims_h) = ((s.width > 0).then_some(s.width), (s.height > 0).then_some(s.height));
        let message = if s.sealed {
            let picture = self.sticker_picture(s, false).await?;
            let (staged, key, size) = self.stage(Path::new(&picture))?;
            let pic = FileRef {
                id: 0,
                key: b64(&key),
                mime: s.mime.clone(),
                name: s.emoji.clone(),
                size: size as i64,
                w: dims_w,
                h: dims_h,
            };
            let payload =
                Payload { v: Some(1), pic: Some(pic), sticker: Some(StickerMark::Sealed(true)), ..Default::default() };
            self.enqueue(room, kind::MESSAGE, 0, &payload, Some(staged))?
        } else {
            let pic = FileRef {
                id: 0,
                key: String::new(),
                mime: "image/webp".into(),
                name: s.emoji.clone(),
                size: 0,
                w: dims_w,
                h: dims_h,
            };
            let mark = PackSticker { id: s.id, set: s.set, animated: s.animated.then_some(true) };
            let payload =
                Payload { v: Some(1), pic: Some(pic), sticker: Some(StickerMark::Pack(mark)), ..Default::default() };
            self.enqueue(room, kind::MESSAGE, 0, &payload, None)?
        };
        self.note_recent(s);
        Ok(message)
    }

    /// GIPHY's GIFs or stickers for the words (trending for none), with
    /// the key Hearth handed out; none while the admins have GIFs off.
    pub async fn gif_search(&self, what: GifKind, query: &str) -> Result<Vec<GifResult>> {
        let kept = self.giphy.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let key = match kept {
            Some(k) => k,
            None => {
                let offer = self.api.talk_media().await?;
                let key = offer.giphy_key.filter(|k| offer.gifs && !k.is_empty());
                *self.giphy.lock().unwrap_or_else(|e| e.into_inner()) = key.clone();
                match key {
                    Some(k) => k,
                    None => return Ok(Vec::new()),
                }
            }
        };
        let ans = self.api.third_party_get(&giphy_url(&key, what, query), GIPHY_MAX).await.map_err(giphy_down)?;
        match ans.status {
            200 => read_giphy(&ans.body, what),
            429 => Err(Error::Local("GIPHY is busy; try again in a while".into())),
            _ => Err(Error::Local("GIPHY did not answer".into())),
        }
    }

    /// Sends a GIF or GIPHY sticker as the web does: GIPHY's addresses, unchanged.
    pub fn send_gif(self: &Arc<Self>, room: i64, gif: &Gif) -> Result<Message> {
        if !is_giphy(&gif.webp) {
            return Err(Error::Local("not a GIF of GIPHY's".into()));
        }
        let payload = Payload { v: Some(1), gif: Some(gif.clone()), ..Default::default() };
        self.enqueue(room, kind::MESSAGE, 0, &payload, None)
    }

    /// A GIF of GIPHY's as a file in the cache (a message's, or a
    /// preview in the picker): fetched from GIPHY once, by its address.
    /// Any other address is refused: a message names whatever its writer
    /// put there.
    pub async fn gif_picture(&self, url: &str) -> Result<String> {
        if !is_giphy(url) {
            return Err(Error::Local("not a GIF of GIPHY's".into()));
        }
        let digest = Sha256::digest(url.as_bytes());
        let plain = self.dir.join("cache").join(format!("gif-{}.webp", crate::hex(&digest[..16])));
        if plain.exists() {
            return Ok(plain.to_string_lossy().into_owned());
        }
        let ans = self.api.third_party_get(url, GIPHY_MAX).await.map_err(giphy_down)?;
        if ans.status != 200 {
            return Err(Error::Local("GIPHY did not answer".into()));
        }
        let part = plain.with_extension("part");
        std::fs::write(&part, &ans.body).map_err(|e| Error::Local(e.to_string()))?;
        std::fs::rename(&part, &plain).map_err(|e| Error::Local(e.to_string()))?;
        Ok(plain.to_string_lossy().into_owned())
    }

    /// A voice note's words as this device recognised them, if it did.
    pub fn transcript(&self, room: i64, key: &str) -> Option<String> {
        std::fs::read_to_string(self.transcript_path(room, key)).ok()
    }

    /// Keeps a voice note's words in the account's cache (never sent:
    /// the cache goes with sign-out and a wipe, as every opened file).
    pub fn keep_transcript(&self, room: i64, key: &str, text: &str) -> Result<()> {
        std::fs::write(self.transcript_path(room, key), text).map_err(|e| Error::Local(e.to_string()))
    }

    fn transcript_path(&self, room: i64, key: &str) -> PathBuf {
        let digest = Sha256::digest(key.as_bytes());
        self.dir.join("cache").join(format!("words-{room}-{}.txt", crate::hex(&digest[..16])))
    }
}

/// GIPHY out of reach, said as GIPHY's (the client's word is Hearth's).
fn giphy_down(e: hearth_core_api::Error) -> Error {
    match e {
        hearth_core_api::Error::Offline => Error::Local("GIPHY is not reachable".into()),
        other => other.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_giphys_media_is_fetched() {
        for ok in [
            "https://media.giphy.com/media/x/200.webp",
            "https://media2.giphy.com/a.webp",
            "https://i.giphy.com/b.webp",
        ] {
            assert!(is_giphy(ok), "{ok}");
        }
        for no in [
            "http://media.giphy.com/a.webp",
            "https://media.giphy.com.evil.example/a.webp",
            "https://evil.example/media.giphy.com/a.webp",
            "https://mediax.giphy.com/a.webp",
            "https://giphy.com/a.webp",
            "https://media.giphy.com:8443/a.webp",
            "not a url",
        ] {
            assert!(!is_giphy(no), "{no}");
        }
    }

    #[test]
    fn giphys_search_is_asked_as_the_webs() {
        let u = url::Url::parse(&giphy_url("k3y", GifKind::Gifs, " cat & dog ")).unwrap();
        assert_eq!(u.path(), "/v1/gifs/search");
        let q: std::collections::HashMap<_, _> = u.query_pairs().into_owned().collect();
        assert_eq!(q["api_key"], "k3y");
        assert_eq!(q["q"], "cat & dog");
        assert_eq!(q["rating"], "g");
        assert_eq!(q["limit"], "24");
        let t = url::Url::parse(&giphy_url("k", GifKind::Stickers, "  ")).unwrap();
        assert_eq!(t.path(), "/v1/stickers/trending");
        assert!(!t.query_pairs().any(|(k, _)| k == "q"));
    }

    #[test]
    fn giphys_answer_reads_as_the_webs_to_gif() {
        let body = br#"{"data":[
          {"id":"a1","title":"Wave","url":"https://giphy.com/gifs/a1","images":{
            "fixed_height":{"webp":"https://media1.giphy.com/media/a1/200.webp","width":"356","height":"200"},
            "fixed_height_small":{"webp":"https://media1.giphy.com/media/a1/100.webp","width":"178","height":"100"}}},
          {"id":"b2","title":"No webp","images":{"fixed_height":{"url":"https://media.giphy.com/b2.gif"}}},
          {"id":"c3","title":"Elsewhere","images":{"fixed_height":{"webp":"https://evil.example/c3.webp"}}},
          {"id":"d4","title":"","images":{"fixed_height":{"webp":"https://i.giphy.com/d4.webp"}}}
        ]}"#;
        let r = read_giphy(body, GifKind::Stickers).unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].gif.kind, "sticker");
        assert_eq!((r[0].gif.w, r[0].gif.h), (356, 200));
        assert_eq!(r[0].preview, "https://media1.giphy.com/media/a1/100.webp");
        assert_eq!(r[0].gif.page, "https://giphy.com/gifs/a1");
        // No size: the web's 200 by 200; no small one: the picture itself.
        assert_eq!((r[1].gif.w, r[1].gif.h), (200, 200));
        assert_eq!(r[1].preview, r[1].gif.webp);
    }

    fn sticker(id: i64, emoji: &str) -> Sticker {
        Sticker {
            id,
            set: 1,
            emoji: emoji.into(),
            width: 256,
            height: 256,
            animated: false,
            sealed: false,
            mime: "image/webp".into(),
        }
    }

    #[test]
    fn the_search_finds_by_emoji_name_and_pack() {
        let packs = vec![
            Pack {
                id: 1,
                title: "Cats".into(),
                state: PackState::Ready,
                total: 2,
                stickers: vec![sticker(1, "❤\u{fe0f}"), sticker(2, "😂")],
            },
            Pack { id: 2, title: "Dogs".into(), state: PackState::Ready, total: 1, stickers: vec![sticker(3, "👍")] },
        ];
        let names = |e: &str| match e.replace('\u{fe0f}', "").as_str() {
            "❤" => "HEAVY BLACK HEART".to_string(),
            "😂" => "FACE WITH TEARS OF JOY".to_string(),
            "👍" => "THUMBS UP SIGN".to_string(),
            _ => String::new(),
        };
        let ids = |q: &str| search_stickers(&packs, q, &names).iter().map(|s| s.id).collect::<Vec<_>>();
        assert_eq!(ids(""), [1, 2, 3]);
        assert_eq!(ids("❤"), [1], "typed without the variation mark");
        assert_eq!(ids("❤\u{fe0f}"), [1]);
        assert_eq!(ids("heart"), [1]);
        assert_eq!(ids("Joy"), [2]);
        assert_eq!(ids("dogs"), [3], "a pack's title");
        assert_eq!(ids("thumb"), [3], "the start of a word");
        assert!(ids("umb").is_empty(), "not inside a word");
    }
}
