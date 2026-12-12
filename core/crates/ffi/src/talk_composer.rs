//! The chat's composer for the apps: the picker (hearth-core-talk
//! stickers.rs: sticker packs with the recent stickers, a sticker's
//! pictures, sending one; GIPHY's GIFs and stickers searched, fetched
//! and sent), the Format menu and formatted pastes as Markdown
//! (compose.rs), link previews made on this device (preview.rs), and
//! the device's own transcripts of voice notes (kept
//! in the account's cache, never sent).

use super::{CoreError, Talk, TalkMessage};
use hearth_core_talk::{compose, listening, payload, preview, stickers};
use std::sync::Arc;

/// A sticker in the picker.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TalkSticker {
    /// The sticker's id (an admin's pack's, `sealed`, count apart).
    pub id: i64,
    /// The pack it is from.
    pub set: i64,
    /// The emoji it is filed under, or an admin's pack's name for it.
    pub emoji: String,
    /// The picture's width in pixels.
    pub width: u32,
    /// Its height.
    pub height: u32,
    /// The picture moves (an animated WebP or GIF).
    pub animated: bool,
    /// An admin's pack's: its picture is sealed into the chat when sent.
    pub sealed: bool,
    /// The picture's type.
    pub mime: String,
}

impl From<stickers::Sticker> for TalkSticker {
    fn from(s: stickers::Sticker) -> Self {
        TalkSticker {
            id: s.id,
            set: s.set,
            emoji: s.emoji,
            width: s.width,
            height: s.height,
            animated: s.animated,
            sealed: s.sealed,
            mime: s.mime,
        }
    }
}

impl From<TalkSticker> for stickers::Sticker {
    fn from(s: TalkSticker) -> Self {
        stickers::Sticker {
            id: s.id,
            set: s.set,
            emoji: s.emoji,
            width: s.width,
            height: s.height,
            animated: s.animated,
            sealed: s.sealed,
            mime: s.mime,
        }
    }
}

/// Where bringing a pack in stands.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum TalkPackState {
    /// Every sticker is in.
    Ready,
    /// Hearth is bringing it in: ask again in a moment.
    Fetching,
    /// It failed; Hearth's words.
    Failed {
        /// Why.
        reason: String,
    },
}

/// A pack in the picker.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TalkStickerPack {
    /// The pack's id.
    pub id: i64,
    /// Its name as the picker shows it.
    pub title: String,
    /// Where bringing it in stands.
    pub state: TalkPackState,
    /// Stickers Telegram says it has (0 until known).
    pub total: i64,
    /// The stickers kept so far, in the pack's order.
    pub stickers: Vec<TalkSticker>,
}

impl From<stickers::Pack> for TalkStickerPack {
    fn from(p: stickers::Pack) -> Self {
        TalkStickerPack {
            id: p.id,
            title: p.title,
            state: match p.state {
                stickers::PackState::Ready => TalkPackState::Ready,
                stickers::PackState::Fetching => TalkPackState::Fetching,
                stickers::PackState::Failed(reason) => TalkPackState::Failed { reason },
            },
            total: p.total,
            stickers: p.stickers.into_iter().map(Into::into).collect(),
        }
    }
}

impl From<TalkStickerPack> for stickers::Pack {
    fn from(p: TalkStickerPack) -> Self {
        stickers::Pack {
            id: p.id,
            title: p.title,
            state: match p.state {
                TalkPackState::Ready => stickers::PackState::Ready,
                TalkPackState::Fetching => stickers::PackState::Fetching,
                TalkPackState::Failed { reason } => stickers::PackState::Failed(reason),
            },
            total: p.total,
            stickers: p.stickers.into_iter().map(Into::into).collect(),
        }
    }
}

/// The picker's Stickers tab, and whether it has GIFs.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TalkStickerPicker {
    /// The person's Telegram packs in their order, then the admins' packs.
    pub packs: Vec<TalkStickerPack>,
    /// Sent from this device lately, newest first.
    pub recent: Vec<TalkSticker>,
    /// GIPHY's GIFs and stickers are on.
    pub gifs: bool,
}

/// What a GIPHY search looks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum TalkGifKind {
    /// GIFs.
    Gifs,
    /// GIPHY's stickers.
    Stickers,
}

/// A GIF or GIPHY sticker, as a message names it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TalkGif {
    /// `gif` or `sticker`.
    pub kind: String,
    /// GIPHY's id.
    pub id: String,
    /// Its title.
    pub title: String,
    /// The picture sent (GIPHY's WebP).
    pub webp: String,
    /// The picture's width.
    pub width: u32,
    /// Its height.
    pub height: u32,
    /// GIPHY's page of it.
    pub page: String,
    /// The picker's small preview (GIPHY's WebP).
    pub preview: String,
}

impl From<stickers::GifResult> for TalkGif {
    fn from(r: stickers::GifResult) -> Self {
        let g = r.gif;
        TalkGif {
            kind: g.kind,
            id: g.id,
            title: g.title,
            webp: g.webp,
            width: g.w,
            height: g.h,
            page: g.page,
            preview: r.preview,
        }
    }
}

/// A link's preview made on this device, before its message is sent.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TalkLinkPreview {
    /// The link as written.
    pub url: String,
    /// The page's title.
    pub title: String,
    /// Its description.
    pub text: String,
    /// Its site's name.
    pub site: String,
    /// Its picture in the cache, if it had one that could be taken.
    pub picture: Option<String>,
}

impl From<preview::LinkPreview> for TalkLinkPreview {
    fn from(p: preview::LinkPreview) -> Self {
        TalkLinkPreview { url: p.url, title: p.title, text: p.text, site: p.site, picture: p.picture }
    }
}

impl From<TalkLinkPreview> for preview::LinkPreview {
    fn from(p: TalkLinkPreview) -> Self {
        preview::LinkPreview { url: p.url, title: p.title, text: p.text, site: p.site, picture: p.picture }
    }
}

/// A message's link card as the chat draws it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TalkLinkCard {
    /// The link.
    pub url: String,
    /// The page's title.
    pub title: String,
    /// Its description.
    pub text: String,
    /// Its site's name.
    pub site: String,
    /// It has a picture (`preview_picture` opens it).
    pub has_picture: bool,
}

/// A mark of the composer's Format menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum TalkFormat {
    /// `**words**`
    Bold,
    /// `_words_`
    Italic,
    /// `~~words~~`
    Strike,
    /// `` `words` ``, a fenced block for several lines.
    Code,
    /// `[words](https://)`.
    Link,
    /// `> ` before each line.
    Quote,
}

/// The draft after a mark, the selection in UTF-16 units.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TalkDraft {
    /// The draft.
    pub text: String,
    /// Where the selection starts.
    pub start: u32,
    /// Where it ends (the caret when it equals `start`).
    pub end: u32,
}

/// Puts a mark into the draft at the selection (UTF-16 units), or takes
/// it off when it is there (compose.rs).
#[uniffi::export]
pub fn talk_format_draft(text: String, start: u32, end: u32, mark: TalkFormat) -> TalkDraft {
    let mark = match mark {
        TalkFormat::Bold => compose::Format::Bold,
        TalkFormat::Italic => compose::Format::Italic,
        TalkFormat::Code => compose::Format::Code,
        TalkFormat::Link => compose::Format::Link,
        TalkFormat::Strike => compose::Format::Strike,
        TalkFormat::Quote => compose::Format::Quote,
    };
    let e = compose::format(&text, start, end, mark);
    TalkDraft { text: e.text, start: e.start, end: e.end }
}

/// What another app copied (its text and HTML) as a message's Markdown,
/// or nothing when it holds no formatting (paste the text as it is).
#[uniffi::export]
pub fn talk_pasted_markdown(text: String, html: String) -> Option<String> {
    compose::pasted_markdown(&text, &html)
}

/// A message of a chat as the voice queue reads it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TalkQueueItem {
    /// The message's key.
    pub key: String,
    /// It is a voice note.
    pub voice: bool,
}

/// The voice note to play after `current` (listening.rs): the next
/// message in `order` (oldest first) when it is a voice note, else none.
#[uniffi::export]
pub fn talk_next_voice(order: Vec<TalkQueueItem>, current: String) -> Option<String> {
    let order: Vec<(String, bool)> = order.into_iter().map(|i| (i.key, i.voice)).collect();
    listening::next_voice(&order, &current)
}

/// The platform's names of an emoji (Unicode's), for the picker's search
/// in words ("heart"): the apps' own tables, asked per sticker.
#[uniffi::export(with_foreign)]
pub trait TalkEmojiNames: Send + Sync {
    /// The emoji's name in words, "" when the platform has none.
    fn name(&self, emoji: String) -> String;
}

/// The picker's search over the packs shown (stickers.rs search_stickers).
#[uniffi::export]
pub fn talk_search_stickers(
    packs: Vec<TalkStickerPack>,
    query: String,
    names: Arc<dyn TalkEmojiNames>,
) -> Vec<TalkSticker> {
    let packs: Vec<stickers::Pack> = packs.into_iter().map(Into::into).collect();
    stickers::search_stickers(&packs, &query, &|e| names.name(e.to_string())).into_iter().map(Into::into).collect()
}

#[uniffi::export(async_runtime = "tokio")]
impl Talk {
    /// The picker's packs and recent stickers, and whether GIFs are on.
    pub async fn sticker_picker(&self) -> Result<TalkStickerPicker, CoreError> {
        let p = self.check(self.inner.sticker_picker().await)?;
        Ok(TalkStickerPicker {
            packs: p.packs.into_iter().map(Into::into).collect(),
            recent: p.recent.into_iter().map(Into::into).collect(),
            gifs: p.gifs,
        })
    }

    /// A sticker's picture as a file: the picker's small still, or the
    /// picture a chat shows (animated when the sticker moves).
    pub async fn sticker_picture(&self, sticker: TalkSticker, still: bool) -> Result<String, CoreError> {
        self.check(self.inner.sticker_picture(&sticker.into(), still).await)
    }

    /// Sends a sticker (sealed like any message in an Encrypted chat).
    pub async fn send_sticker(&self, room_id: i64, sticker: TalkSticker) -> Result<TalkMessage, CoreError> {
        Ok(self.check(self.inner.send_sticker(room_id, &sticker.into()).await)?.into())
    }

    /// GIPHY's GIFs or stickers for the words (trending for none).
    pub async fn gif_search(&self, kind: TalkGifKind, query: String) -> Result<Vec<TalkGif>, CoreError> {
        let what = match kind {
            TalkGifKind::Gifs => stickers::GifKind::Gifs,
            TalkGifKind::Stickers => stickers::GifKind::Stickers,
        };
        Ok(self.check(self.inner.gif_search(what, &query).await)?.into_iter().map(Into::into).collect())
    }

    /// A GIF of GIPHY's (a preview or a message's) as a file.
    pub async fn gif_picture(&self, url: String) -> Result<String, CoreError> {
        self.check(self.inner.gif_picture(&url).await)
    }

    /// Sends a GIF or GIPHY sticker.
    pub fn send_gif(&self, room_id: i64, gif: TalkGif) -> Result<TalkMessage, CoreError> {
        let g = payload::Gif {
            kind: gif.kind,
            id: gif.id,
            title: gif.title,
            webp: gif.webp,
            w: gif.width,
            h: gif.height,
            page: gif.page,
        };
        Ok(self.check(self.inner.send_gif(room_id, &g))?.into())
    }

    /// A preview of the first https link of the words, fetched by this
    /// device (None: no link, or nothing to show).
    pub async fn link_preview(&self, text: String) -> Result<Option<TalkLinkPreview>, CoreError> {
        Ok(self.check(self.inner.link_preview(&text).await)?.map(Into::into))
    }

    /// Sends words with their link's preview (sealed with them).
    pub fn send_text_with_preview(
        &self,
        room_id: i64,
        text: String,
        reply_to: Option<String>,
        preview: TalkLinkPreview,
    ) -> Result<TalkMessage, CoreError> {
        let p = preview.into();
        Ok(self.check(self.inner.send_text_with_preview(room_id, &text, reply_to.as_deref(), &p))?.into())
    }

    /// A message's preview picture as a file (from the chat's sealed copy).
    pub async fn preview_picture(&self, room_id: i64, key: String) -> Result<String, CoreError> {
        self.check(self.inner.preview_picture(room_id, &key).await)
    }

    /// Whether this device has played the voice note.
    pub fn voice_played(&self, room_id: i64, key: String) -> bool {
        self.inner.voice_played(room_id, &key)
    }

    /// Marks a voice note played on this device.
    pub fn mark_voice_played(&self, room_id: i64, key: String) -> Result<(), CoreError> {
        self.check(self.inner.mark_voice_played(room_id, &key))
    }

    /// A voice note's words as this device recognised them, if it did.
    pub fn transcript(&self, room_id: i64, key: String) -> Option<String> {
        self.inner.transcript(room_id, &key)
    }

    /// Keeps a voice note's words on this device alone.
    pub fn keep_transcript(&self, room_id: i64, key: String, text: String) -> Result<(), CoreError> {
        self.check(self.inner.keep_transcript(room_id, &key, &text))
    }
}
