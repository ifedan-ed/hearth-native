//! What a sealed message carries once opened: Hearth's payload JSON
//! (Hearth's docs/talk-format.md; the web's media/types.ts), read into
//! the body the apps draw. Fields a reader does not know are ignored, as
//! the format asks; a payload is written with only the fields it uses.

use serde::{Deserialize, Serialize};

/// A message's payload, version 1. Every field is optional: which ones a
/// payload has says what it is.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Payload {
    /// The format's version, 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub v: Option<u32>,
    /// What was written (or a caption).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// A reaction's emoji.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emoji: Option<String>,
    /// A reaction given (true) or taken back; the Copilot's switch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<bool>,
    /// What wrote it when no member did: "copilot" (the Copilot's
    /// answer), and in a Standard room "webhook", "bot" (an outgoing bot's
    /// answer) or "command" (a slash command's output).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bot: Option<String>,
    /// The name a bot's message is shown under (Standard rooms; Hearth
    /// writes it, a member's message never carries it).
    #[serde(default, rename = "botName", skip_serializing_if = "Option::is_none")]
    pub bot_name: Option<String>,
    /// The writer's name when no member wrote it: a guest by link, or
    /// someone in an imported chat with no account here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// A guest by link wrote it (with `from`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guest: Option<bool>,
    /// With `bot`: the Copilot could not answer; `text` says why.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failed: Option<bool>,
    /// A poll (a slash command's output): its question and options; the
    /// votes are reactions with the options' keycap emoji.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub poll: Option<Poll>,
    /// The question the Copilot's answer is for.
    #[serde(default, rename = "for", skip_serializing_if = "Option::is_none")]
    pub for_seq: Option<i64>,
    /// A notice's kind: `call`, `callkey`, `copilot`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notice: Option<String>,
    /// A call with video.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video: Option<bool>,
    /// A call key's place in LiveKit's key ring.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub n: Option<u32>,
    /// A call's media key, base64 (taken out by the core, never shown).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// A thread's title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The message this one quotes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply: Option<Reply>,
    /// A GIF or sticker from GIPHY.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gif: Option<Gif>,
    /// A picture sealed into the chat (a pack's sticker, a comic).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pic: Option<FileRef>,
    /// An xkcd comic's card (its picture is `pic`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub xkcd: Option<Xkcd>,
    /// `pic` is a sticker: `true` for a picture sealed into the chat, or
    /// the pack's sticker it names (docs/talk-format.md, "A sticker from a
    /// pack").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sticker: Option<StickerMark>,
    /// A file sealed into the chat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<FileRef>,
    /// A voice message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice: Option<Voice>,
    /// A link to something in Hearth.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card: Option<Card>,
    /// The preview of the words' first link, made by the sender's device
    /// (preview.rs; docs/talk-format.md, "A link's preview"). One that
    /// cannot be read is left out, never the words it came with.
    #[serde(default, deserialize_with = "read_or_none", skip_serializing_if = "Option::is_none")]
    pub preview: Option<Preview>,
    /// Forwarded: whose message it was (docs/talk-format.md, "Forwarded").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fwd: Option<Forwarded>,
}

/// A part of a message as read, or None when it is not one (a preview
/// whose picture's width is no whole number, a title that is no text): that
/// part goes and the message stays readable.
fn read_or_none<'de, D, T>(d: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned,
{
    let v = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(v).ok())
}

/// Where a forwarded message came from.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Forwarded {
    /// The name it was written under where it came from.
    pub from: String,
}

/// A link's preview as a message carries it: what the sender's device
/// read of the page, and its picture sealed into the chat.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Preview {
    /// The link as written.
    pub url: String,
    /// The page's title.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    /// Its description.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// Its site's name.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub site: String,
    /// Its picture, a sealed attachment of the room.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pic: Option<FileRef>,
}

/// A message's link card, as the apps draw it.
#[derive(Debug, Clone, PartialEq)]
pub struct LinkCard {
    /// The link.
    pub url: String,
    /// The page's title.
    pub title: String,
    /// Its description.
    pub text: String,
    /// Its site's name.
    pub site: String,
    /// Its picture (opened by `preview_picture`).
    pub picture: Option<Media>,
}

impl LinkCard {
    /// The card of a payload's words, if they carry one.
    pub fn of(p: &Payload) -> Option<LinkCard> {
        let v = p.preview.as_ref().filter(|_| p.text.is_some())?;
        Some(LinkCard {
            url: v.url.clone(),
            title: v.title.clone(),
            text: v.text.clone(),
            site: v.site.clone(),
            picture: v.pic.as_ref().filter(|f| f.id > 0).map(Media::from),
        })
    }
}

/// What a payload's `sticker` says. Two shapes share the member: the
/// first format's `true` (the picture in `pic` is sealed into the chat and
/// drawn as a sticker) and a pack's sticker, an object naming it (its
/// picture is the server's, not the chat's). Read untagged, so either
/// shape opens the message; one the core does not know yet is kept as
/// `Other` rather than making the whole message unreadable.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum StickerMark {
    /// `true` or `false`.
    Sealed(bool),
    /// A sticker of a pack the server keeps.
    Pack(PackSticker),
    /// A shape of a later format.
    Other(serde_json::Value),
}

/// A pack's sticker, as a message names it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PackSticker {
    /// The sticker (GET /talk/sticker-sets/stickers/{id}).
    pub id: i64,
    /// The pack it is from.
    #[serde(default)]
    pub set: i64,
    /// An animated WebP.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub animated: Option<bool>,
}

impl Payload {
    /// `pic` is drawn as a sticker (sealed or a pack's).
    pub fn is_sticker(&self) -> bool {
        match &self.sticker {
            Some(StickerMark::Sealed(on)) => *on,
            Some(StickerMark::Pack(_)) => true,
            Some(StickerMark::Other(_)) | None => false,
        }
    }

    /// The pack's sticker `pic` stands for, if any.
    pub fn pack_sticker(&self) -> Option<i64> {
        match &self.sticker {
            Some(StickerMark::Pack(s)) if s.id > 0 => Some(s.id),
            _ => None,
        }
    }
}

/// A quoted message, as the sender saw it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Reply {
    /// Its seq.
    pub seq: i64,
    /// Who wrote it.
    #[serde(default)]
    pub from: String,
    /// The start of its words (at most 140 characters).
    #[serde(default)]
    pub text: String,
}

/// A poll as Hearth's /poll command writes it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Poll {
    /// What is asked.
    #[serde(default)]
    pub question: String,
    /// The answers, in order: the first is voted for with 1️⃣, the
    /// second with 2️⃣, and so on ([`poll_emoji`]).
    #[serde(default)]
    pub options: Vec<String>,
}

/// The reaction that votes for a poll's option `i` (from 0): the keycaps
/// 1️⃣ to 9️⃣, then 🔟. None past the tenth: there is no emoji to vote
/// with, so such an option is shown and not counted.
pub fn poll_emoji(i: usize) -> Option<String> {
    match i {
        0..=8 => Some(format!("{}\u{FE0F}\u{20E3}", i + 1)),
        9 => Some("\u{1F51F}".into()),
        _ => None,
    }
}

/// One answer of a poll, with its votes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PollOption {
    /// Its words.
    pub text: String,
    /// The reaction that votes for it; empty when it has none (past the
    /// tenth).
    pub emoji: String,
    /// How many people voted for it.
    pub votes: u32,
    /// The person is one of them.
    pub mine: bool,
}

/// A GIF or sticker from GIPHY, by GIPHY's own addresses.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Gif {
    /// `gif` or `sticker`.
    #[serde(default)]
    pub kind: String,
    /// GIPHY's id.
    #[serde(default)]
    pub id: String,
    /// Its title.
    #[serde(default)]
    pub title: String,
    /// The picture's address (WebP).
    #[serde(default)]
    pub webp: String,
    /// Width.
    #[serde(default)]
    pub w: u32,
    /// Height.
    #[serde(default)]
    pub h: u32,
    /// GIPHY's page.
    #[serde(default)]
    pub page: String,
}

/// A file sealed into the chat: the room's attachment and its key.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FileRef {
    /// The room's attachment id.
    pub id: i64,
    /// The file key, base64.
    pub key: String,
    /// Its type.
    #[serde(default)]
    pub mime: String,
    /// Its name.
    #[serde(default)]
    pub name: String,
    /// Bytes, as the sender measured.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub size: i64,
    /// A picture's or video's width.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub w: Option<u32>,
    /// Its height.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub h: Option<u32>,
}

fn is_zero(n: &i64) -> bool {
    *n == 0
}

/// An xkcd comic's words.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Xkcd {
    /// Its number.
    pub num: i64,
    /// Its title.
    #[serde(default)]
    pub title: String,
    /// Its alt text.
    #[serde(default)]
    pub alt: String,
}

/// A voice message.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Voice {
    /// The room's attachment id.
    pub id: i64,
    /// The file key, base64.
    pub key: String,
    /// Its type (`audio/webm`, `audio/mp4`).
    #[serde(default)]
    pub mime: String,
    /// Length in seconds.
    #[serde(default)]
    pub dur: f64,
    /// Loudness in 48 steps (0 to 255), base64.
    #[serde(default)]
    pub wave: String,
}

/// A link to something in Hearth.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Card {
    /// What it is (`file`, `document`, `note`, ...).
    #[serde(default)]
    pub kind: String,
    /// Its title.
    #[serde(default)]
    pub title: String,
    /// A second line.
    #[serde(default)]
    pub sub: Option<String>,
    /// Where it opens (a path of Hearth's).
    #[serde(default)]
    pub url: String,
    /// A file's card: its id, its type, its place in its owner's Files and
    /// who that is (the web opens it by them).
    #[serde(default, deserialize_with = "read_or_none", skip_serializing_if = "Option::is_none")]
    pub file: Option<i64>,
    /// See `file`.
    #[serde(default, deserialize_with = "read_or_none", skip_serializing_if = "Option::is_none")]
    pub mime: Option<String>,
    /// See `file`.
    #[serde(default, deserialize_with = "read_or_none", skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// See `file`.
    #[serde(default, deserialize_with = "read_or_none", skip_serializing_if = "Option::is_none")]
    pub by: Option<i64>,
    /// In a chat with people of other servers, the share each of them was
    /// given, by address.
    #[serde(default, deserialize_with = "read_or_none", skip_serializing_if = "Option::is_none")]
    pub shares: Option<std::collections::BTreeMap<String, String>>,
}

/// What a line of the chat is, for the list's one line and the bubble's
/// kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Words.
    Text,
    /// A picture.
    Photo,
    /// A video.
    Video,
    /// Any other file.
    File,
    /// A voice message.
    Voice,
    /// A sticker (a pack's or GIPHY's).
    Sticker,
    /// A GIF.
    Gif,
    /// An xkcd comic.
    Xkcd,
    /// A link to something in Hearth.
    Card,
    /// A call's line.
    Call,
    /// A line about the room.
    Notice,
    /// A poll.
    Poll,
    /// Deleted by its sender.
    Deleted,
    /// Its key has not come yet.
    Waiting,
    /// Could not be opened on this device.
    Unreadable,
}

/// The attachment a message carries and how to open it (the key stays in
/// the core).
#[derive(Debug, Clone, PartialEq)]
pub struct Media {
    /// The room's attachment id.
    pub id: i64,
    /// The file key, base64.
    pub key: String,
    /// Its type, by the sender's word or its name (kind.rs).
    pub mime: String,
    /// Its name.
    pub name: String,
    /// Bytes.
    pub size: i64,
    /// Width (0: not known).
    pub width: u32,
    /// Height.
    pub height: u32,
    /// A pack's sticker: its picture is the server's
    /// (GET /talk/sticker-sets/stickers/{id}), plain, not an attachment
    /// of the room; `id` and `key` are then empty.
    pub pack_sticker: Option<i64>,
}

impl From<&FileRef> for Media {
    fn from(f: &FileRef) -> Self {
        // A type that says nothing is kept when the name says no more.
        let known = crate::kind::type_of(&f.name, &f.mime, None);
        Media {
            id: f.id,
            key: f.key.clone(),
            mime: if known.is_empty() { f.mime.clone() } else { known },
            name: f.name.clone(),
            size: f.size,
            width: f.w.unwrap_or(0),
            height: f.h.unwrap_or(0),
            pack_sticker: None,
        }
    }
}

/// A line's body, as the apps draw it.
#[derive(Debug, Clone, PartialEq)]
pub enum Body {
    /// Words.
    Text {
        /// The words.
        text: String,
    },
    /// A picture, maybe with words.
    Photo {
        /// The picture.
        media: Media,
        /// Words under it.
        caption: String,
    },
    /// A video.
    Video {
        /// The video.
        media: Media,
        /// Words under it.
        caption: String,
    },
    /// A file.
    File {
        /// The file.
        media: Media,
        /// Words under it.
        caption: String,
    },
    /// A voice message.
    Voice {
        /// The recording.
        media: Media,
        /// Its length.
        duration_ms: i64,
        /// Loudness, 48 steps of 0 to 255.
        waveform: Vec<u8>,
    },
    /// A sticker sealed into the chat.
    Sticker {
        /// The picture.
        media: Media,
    },
    /// A GIF or sticker from GIPHY, drawn from GIPHY's address.
    Gif {
        /// The picture's address.
        url: String,
        /// Width.
        width: u32,
        /// Height.
        height: u32,
        /// Its title.
        title: String,
    },
    /// An xkcd comic.
    Xkcd {
        /// The comic's picture.
        media: Media,
        /// Its number.
        num: i64,
        /// Its title.
        title: String,
        /// Its alt text.
        alt: String,
    },
    /// A link to something in Hearth.
    Card {
        /// What it is.
        kind: String,
        /// Its title.
        title: String,
        /// A second line.
        sub: String,
        /// Where it opens.
        url: String,
    },
    /// A call's line.
    Call {
        /// With video.
        video: bool,
    },
    /// A line about the room.
    Notice {
        /// What happened.
        text: String,
    },
    /// A poll, its votes counted from the message's reactions.
    Poll {
        /// What is asked.
        question: String,
        /// The answers, in order.
        options: Vec<PollOption>,
    },
    /// Deleted by its sender.
    Deleted,
    /// The room's key it is sealed with has not come to this device yet
    /// (the first message in a new key can be told before the key).
    Waiting,
    /// Could not be opened here (changed on its way, or not what it says).
    Unreadable,
}

impl Body {
    /// The body of a written message (kind 1) or notice (kind 5).
    pub fn of(kind: u8, p: &Payload) -> Body {
        if kind == hearth_crypt::talk::kind::NOTICE {
            return match p.notice.as_deref() {
                Some("call") => Body::Call { video: p.video.unwrap_or(false) },
                Some("copilot") => {
                    Body::Notice { text: if p.on == Some(true) { "Copilot on" } else { "Copilot off" }.into() }
                }
                _ => Body::Notice { text: p.text.clone().unwrap_or_default() },
            };
        }
        let caption = p.text.clone().unwrap_or_default();
        if let Some(v) = &p.voice {
            let media = Media {
                id: v.id,
                key: v.key.clone(),
                mime: v.mime.clone(),
                name: String::new(),
                size: 0,
                width: 0,
                height: 0,
                pack_sticker: None,
            };
            return Body::Voice { media, duration_ms: (v.dur * 1000.0).round() as i64, waveform: wave(&v.wave) };
        }
        if let (Some(pic), Some(x)) = (&p.pic, &p.xkcd) {
            return Body::Xkcd { media: pic.into(), num: x.num, title: x.title.clone(), alt: x.alt.clone() };
        }
        if let Some(pic) = &p.pic {
            return if p.is_sticker() {
                let mut media: Media = pic.into();
                media.pack_sticker = p.pack_sticker();
                Body::Sticker { media }
            } else {
                Body::of_file(pic.into(), caption)
            };
        }
        if let Some(g) = &p.gif {
            return Body::Gif { url: g.webp.clone(), width: g.w, height: g.h, title: g.title.clone() };
        }
        if let Some(f) = &p.file {
            return Body::of_file(f.into(), caption);
        }
        if let Some(poll) = &p.poll {
            // Votes are counted where the reactions are folded (view.rs).
            let options = poll
                .options
                .iter()
                .enumerate()
                .map(|(i, text)| PollOption {
                    text: text.clone(),
                    emoji: poll_emoji(i).unwrap_or_default(),
                    votes: 0,
                    mine: false,
                })
                .collect();
            return Body::Poll { question: poll.question.clone(), options };
        }
        if let Some(c) = &p.card {
            return Body::Card {
                kind: c.kind.clone(),
                title: c.title.clone(),
                sub: c.sub.clone().unwrap_or_default(),
                url: c.url.clone(),
            };
        }
        Body::Text { text: caption }
    }

    /// A file as a picture where phones draw its type, a video, or a file
    /// to open (an SVG drawing is one: neither phone draws it).
    fn of_file(media: Media, caption: String) -> Body {
        if crate::kind::is_drawn(&media.mime) {
            Body::Photo { media, caption }
        } else if media.mime.starts_with("video/") {
            Body::Video { media, caption }
        } else {
            Body::File { media, caption }
        }
    }

    /// Its kind.
    pub fn kind(&self) -> Kind {
        match self {
            Body::Text { .. } => Kind::Text,
            Body::Photo { .. } => Kind::Photo,
            Body::Video { .. } => Kind::Video,
            Body::File { .. } => Kind::File,
            Body::Voice { .. } => Kind::Voice,
            Body::Sticker { .. } => Kind::Sticker,
            Body::Gif { .. } => Kind::Gif,
            Body::Xkcd { .. } => Kind::Xkcd,
            Body::Card { .. } => Kind::Card,
            Body::Call { .. } => Kind::Call,
            Body::Notice { .. } => Kind::Notice,
            Body::Poll { .. } => Kind::Poll,
            Body::Deleted => Kind::Deleted,
            Body::Waiting => Kind::Waiting,
            Body::Unreadable => Kind::Unreadable,
        }
    }

    /// The list's one line: the words, or what it carries (as the web's
    /// lineOf).
    pub fn line(&self) -> String {
        match self {
            Body::Text { text } | Body::Notice { text } => text.clone(),
            Body::Photo { caption, .. } if !caption.is_empty() => caption.clone(),
            Body::Video { caption, .. } if !caption.is_empty() => caption.clone(),
            Body::Photo { .. } => "Picture".into(),
            Body::Video { .. } => "Video".into(),
            Body::File { media, caption } => {
                if caption.is_empty() {
                    media.name.clone()
                } else {
                    caption.clone()
                }
            }
            Body::Voice { .. } => "Voice message".into(),
            Body::Sticker { .. } => "Sticker".into(),
            Body::Gif { .. } => "GIF".into(),
            Body::Xkcd { title, .. } => format!("xkcd: {title}"),
            Body::Card { title, .. } => title.clone(),
            Body::Poll { question, .. } => question.clone(),
            Body::Call { video: true } => "Video call".into(),
            Body::Call { video: false } => "Call".into(),
            Body::Deleted => "Deleted".into(),
            Body::Waiting | Body::Unreadable => String::new(),
        }
    }

    /// [`Body::line`] as the chat list, a quote and the pinned bar show
    /// it: what a person wrote (words, a caption) without its Markdown
    /// marks ([`crate::oneline`]); a file's name and the rest as they are.
    pub fn plain_line(&self) -> String {
        match self {
            Body::Text { text } => crate::oneline::plain(text),
            Body::Photo { caption, .. } | Body::Video { caption, .. } | Body::File { caption, .. }
                if !caption.is_empty() =>
            {
                crate::oneline::plain(caption)
            }
            other => other.line(),
        }
    }

    /// The attachment it carries, if any.
    pub fn media(&self) -> Option<&Media> {
        match self {
            Body::Photo { media, .. }
            | Body::Video { media, .. }
            | Body::File { media, .. }
            | Body::Voice { media, .. }
            | Body::Sticker { media }
            | Body::Xkcd { media, .. } => Some(media),
            _ => None,
        }
    }

    /// The chat details' section a send of this lists it in (Hearth's
    /// talk_media: `media`, `file`, `voice`, or none), as the web's
    /// mediaKind.
    pub fn section(p: &Payload) -> &'static str {
        if p.voice.is_some() {
            return "voice";
        }
        if p.pic.is_some() && !p.is_sticker() && p.xkcd.is_none() {
            return "media";
        }
        if let Some(f) = &p.file {
            let mime = crate::kind::type_of(&f.name, &f.mime, None);
            return if mime.starts_with("image/") || mime.starts_with("video/") { "media" } else { "file" };
        }
        if p.card.as_ref().is_some_and(|c| matches!(c.kind.as_str(), "file" | "document" | "sketch")) {
            return "file";
        }
        ""
    }
}

/// A voice message's 48 loudness steps from base64 (none when it is not
/// base64: the bars are then drawn flat).
fn wave(b64: &str) -> Vec<u8> {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.decode(b64).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(json: &str) -> Body {
        Body::of(hearth_crypt::talk::kind::MESSAGE, &serde_json::from_str(json).expect("the payload opens"))
    }

    /// A pack's sticker as Hearth's web writes it (docs/talk-format.md,
    /// "A sticker from a pack"): a sticker whose picture is the server's.
    /// Read as `"sticker": bool` alone, the whole message was Unreadable.
    #[test]
    fn a_packs_sticker_is_a_sticker() {
        let b = body(
            r#"{"v":1,"pic":{"id":0,"key":"","mime":"image/webp","w":256,"h":256,"name":"🟦"},
                "sticker":{"id":302,"set":12,"animated":true}}"#,
        );
        let Body::Sticker { media } = &b else { panic!("{b:?}") };
        assert_eq!((media.pack_sticker, media.width, media.height), (Some(302), 256, 256));
        let p: Payload = serde_json::from_str(
            r#"{"v":1,"pic":{"id":0,"key":"","mime":"image/webp"},"sticker":{"id":302,"set":12}}"#,
        )
        .unwrap();
        assert_eq!(Body::section(&p), "", "not listed with the chat's media");
    }

    /// The first format's mark: a picture sealed into the chat.
    #[test]
    fn a_sealed_sticker_stays_one() {
        let b = body(
            r#"{"v":1,"pic":{"id":7,"key":"a2V5","mime":"image/png","w":128,"h":128,"name":"Wave"},"sticker":true}"#,
        );
        let Body::Sticker { media } = &b else { panic!("{b:?}") };
        assert_eq!((media.id, media.pack_sticker), (7, None));
        let b = body(r#"{"v":1,"pic":{"id":7,"key":"a2V5","mime":"image/png"},"sticker":false}"#);
        assert!(matches!(b, Body::Photo { .. }), "{b:?}");
    }

    /// A `sticker` of a shape this core does not know yet keeps the
    /// message readable: its picture is shown as a picture.
    #[test]
    fn an_unknown_sticker_shape_keeps_the_message() {
        let b = body(r#"{"v":1,"pic":{"id":7,"key":"a2V5","mime":"image/png"},"sticker":"later"}"#);
        assert!(matches!(b, Body::Photo { .. }), "{b:?}");
    }

    /// A file is shown by its type, or by its name when the type says
    /// nothing; one no phone draws is a file, not an empty picture.
    #[test]
    fn a_file_is_shown_by_its_type_or_its_name() {
        for (mime, name, want, section) in [
            ("image/jpeg", "a.jpg", Kind::Photo, "media"),
            ("", "IMG_1.HEIC", Kind::Photo, "media"),
            ("image/heic", "IMG_1.HEIC", Kind::Photo, "media"),
            ("application/octet-stream", "a.bmp", Kind::Photo, "media"),
            ("application/octet-stream", "a.avif", Kind::Photo, "media"),
            ("image/svg+xml", "a.svg", Kind::File, "media"),
            ("", "a.svg", Kind::File, "media"),
            ("image/tiff", "a.tiff", Kind::File, "media"),
            ("application/octet-stream", "a.mov", Kind::Video, "media"),
            ("text/html", "a.html", Kind::File, "file"),
            ("application/octet-stream", "a", Kind::File, "file"),
        ] {
            let p: Payload = serde_json::from_value(serde_json::json!(
                {"v": 1, "text": "Look", "file": {"id": 3, "key": "a2V5", "mime": mime, "name": name, "size": 9}}
            ))
            .unwrap();
            let b = Body::of(hearth_crypt::talk::kind::MESSAGE, &p);
            assert_eq!(b.kind(), want, "{mime} {name}");
            assert_eq!(Body::section(&p), section, "{mime} {name}");
        }
        let b = body(r#"{"v":1,"pic":{"id":7,"key":"a2V5","mime":"image/svg+xml","name":"a.svg"}}"#);
        assert_eq!(b.kind(), Kind::File, "a drawing sent as a picture");
        let b = body(r#"{"v":1,"file":{"id":7,"key":"a2V5","mime":"application/octet-stream","name":"a"}}"#);
        assert_eq!(b.media().unwrap().mime, "application/octet-stream", "kept when nothing says more");
    }

    /// A link's card as Hearth's web writes it: its picture a JPEG or PNG
    /// with its measures, or none.
    #[test]
    fn the_webs_link_card_is_read() {
        for mime in ["image/jpeg", "image/png"] {
            let p: Payload = serde_json::from_value(serde_json::json!({"v": 1, "text": "See https://example.org/hike",
                "preview": {"url": "https://example.org/hike", "title": "Kinder Scout", "text": "The highest point",
                    "site": "Example",
                    "pic": {"id": 41, "key": "a2V5", "mime": mime, "name": "", "size": 48211, "w": 760, "h": 399}}}))
            .unwrap();
            let card = LinkCard::of(&p).expect("a card");
            assert_eq!((card.title.as_str(), card.site.as_str()), ("Kinder Scout", "Example"));
            let pic = card.picture.expect("its picture");
            assert_eq!((pic.id, pic.mime.as_str(), pic.width, pic.height), (41, mime, 760, 399));
        }
        let p: Payload =
            serde_json::from_str(r#"{"v":1,"text":"https://example.org","preview":{"url":"https://example.org"}}"#)
                .unwrap();
        assert!(LinkCard::of(&p).expect("a card").picture.is_none());
    }

    /// A preview that cannot be read takes only the card with it.
    #[test]
    fn a_broken_link_card_leaves_the_words() {
        for preview in [
            r#"{"url":"https://a.example","pic":{"id":1,"key":"a2V5","mime":"image/png","w":12.5,"h":9}}"#,
            r#"{"url":"https://a.example","pic":{"id":1,"key":"a2V5","w":-1}}"#,
            r#"{"url":"https://a.example","title":null}"#,
            r#"{"title":"No link"}"#,
            r#""later""#,
            "[1]",
            "null",
        ] {
            let p: Payload = serde_json::from_str(&format!(r#"{{"v":1,"text":"Words","preview":{preview}}}"#))
                .unwrap_or_else(|e| panic!("{preview}: {e}"));
            assert!(LinkCard::of(&p).is_none(), "{preview}");
            assert_eq!(Body::of(hearth_crypt::talk::kind::MESSAGE, &p), Body::Text { text: "Words".into() });
        }
    }

    /// Written back as it was read (a draft or a forward keeps it).
    #[test]
    fn a_sticker_mark_is_written_back_as_read() {
        for json in [r#"{"sticker":true}"#, r#"{"sticker":{"id":302,"set":12,"animated":true}}"#] {
            let p: Payload = serde_json::from_str(json).unwrap();
            assert_eq!(serde_json::to_value(&p).unwrap(), serde_json::from_str::<serde_json::Value>(json).unwrap());
        }
    }
}
