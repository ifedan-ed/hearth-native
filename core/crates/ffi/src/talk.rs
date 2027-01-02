//! Hearth Talk for the apps (hearth-core-talk; the interface agreed with
//! the apps in docs/plans/talk-core.md, section 7). The app gets one
//! [`Talk`] per signed-in account from [`Hearth::talk`]; reads come from
//! the store synchronously (the chat list and a chat draw from them in
//! their first frame), everything on the network is async, and the core
//! tells the app what changed through its [`TalkObserver`].

use super::{CoreError, Hearth, PasskeyRequest, runtime};
use hearth_core_talk::{self as core_talk, payload};
use std::sync::{Arc, Weak};

impl From<core_talk::Error> for CoreError {
    fn from(e: core_talk::Error) -> Self {
        match e {
            core_talk::Error::Api(a) => a.into(),
            core_talk::Error::Store(s) => CoreError::Internal { message: s.to_string() },
            other => CoreError::Internal { message: other.to_string() },
        }
    }
}

/// Where Talk's keys stand on this device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum TalkKeyState {
    /// Open.
    Ready,
    /// Hearth keeps no sealed copy and this device holds no key: offer the
    /// passkey (passkey_request, then unlock_with_passkey).
    NeedsPasskey,
    /// Not open, and Hearth did not answer.
    Unavailable,
}

impl From<core_talk::KeyState> for TalkKeyState {
    fn from(s: core_talk::KeyState) -> Self {
        match s {
            core_talk::KeyState::Ready => TalkKeyState::Ready,
            core_talk::KeyState::NeedsPasskey => TalkKeyState::NeedsPasskey,
            core_talk::KeyState::Unavailable => TalkKeyState::Unavailable,
        }
    }
}

/// A room's kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum TalkRoomKind {
    /// Two people.
    Direct,
    /// A group.
    Group,
    /// Notes to self.
    Own,
}

/// What a line is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum TalkKind {
    /// Words.
    Text,
    /// A picture.
    Photo,
    /// A video.
    Video,
    /// A file.
    File,
    /// A voice note.
    Voice,
    /// A sticker.
    Sticker,
    /// A GIF.
    Gif,
    /// An xkcd comic.
    Xkcd,
    /// A link to something in Hearth.
    Card,
    /// A call.
    Call,
    /// A line about the room.
    Notice,
    /// A poll.
    Poll,
    /// Deleted.
    Deleted,
    /// Its key has not come yet.
    Waiting,
    /// Not readable here.
    Unreadable,
}

impl From<core_talk::Kind> for TalkKind {
    fn from(k: core_talk::Kind) -> Self {
        use core_talk::Kind as K;
        match k {
            K::Text => TalkKind::Text,
            K::Photo => TalkKind::Photo,
            K::Video => TalkKind::Video,
            K::File => TalkKind::File,
            K::Voice => TalkKind::Voice,
            K::Sticker => TalkKind::Sticker,
            K::Gif => TalkKind::Gif,
            K::Xkcd => TalkKind::Xkcd,
            K::Card => TalkKind::Card,
            K::Call => TalkKind::Call,
            K::Notice => TalkKind::Notice,
            K::Poll => TalkKind::Poll,
            K::Deleted => TalkKind::Deleted,
            K::Waiting => TalkKind::Waiting,
            K::Unreadable => TalkKind::Unreadable,
        }
    }
}

/// A message's ticks.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum TalkStatus {
    /// Waiting to go.
    Sending,
    /// Numbered by Hearth.
    Sent,
    /// Read by the others.
    Read,
    /// Refused: retry or discard.
    Failed {
        /// Hearth's words.
        reason: String,
    },
}

impl From<core_talk::Status> for TalkStatus {
    fn from(s: core_talk::Status) -> Self {
        match s {
            core_talk::Status::Sending => TalkStatus::Sending,
            core_talk::Status::Sent => TalkStatus::Sent,
            core_talk::Status::Read => TalkStatus::Read,
            core_talk::Status::Failed { reason } => TalkStatus::Failed { reason },
        }
    }
}

/// A person.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TalkPerson {
    /// Hearth's user id.
    pub user_id: i64,
    /// The name to show.
    pub name: String,
    /// The username.
    pub username: String,
}

impl From<core_talk::Person> for TalkPerson {
    fn from(p: core_talk::Person) -> Self {
        TalkPerson { user_id: p.user_id, name: p.name, username: p.username }
    }
}

/// A room's running call.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TalkCall {
    /// Hearth's call id.
    pub id: i64,
    /// With video.
    pub video: bool,
    /// Who started it.
    pub started_by: i64,
    /// Who is in it.
    pub joined: Vec<i64>,
}

/// The chat list's one line of a room.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TalkPreview {
    /// Who wrote it, in a group.
    pub sender_name: Option<String>,
    /// One's own.
    pub own: bool,
    /// What it is.
    pub kind: TalkKind,
    /// Its words, or what it carries.
    pub text: String,
    /// A voice note's length.
    pub duration_ms: i64,
    /// One's own message's ticks.
    pub status: TalkStatus,
}

/// A room of the chat list.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TalkRoom {
    /// Hearth's room id.
    pub id: i64,
    /// Its kind.
    pub kind: TalkRoomKind,
    /// The name to show.
    pub name: String,
    /// The picture's version (0: none; `picture` gives the file).
    pub picture: i64,
    /// A direct chat's other person.
    pub peer: Option<TalkPerson>,
    /// The newest line.
    pub last: Option<TalkPreview>,
    /// The newest message's time, Unix ms.
    pub last_at_ms: i64,
    /// Unread written messages.
    pub unread: u32,
    /// Pinned.
    pub pinned: bool,
    /// Muted on this device.
    pub muted: bool,
    /// Who is typing.
    pub typing: Vec<String>,
    /// A direct chat's other person is online.
    pub online: bool,
    /// The running call.
    pub call: Option<TalkCall>,
    /// How many members.
    pub members: u32,
    /// A Standard room (the server reads it), not an Encrypted one; fixed
    /// once made. The apps mark it in the list and the header.
    pub standard: bool,
    /// The Copilot is in the room (a Standard room's messages then offer
    /// its draft of a reply).
    pub copilot: bool,
    /// The person's messages to send later in the room (the send menu
    /// then offers them).
    pub scheduled: u32,
    /// The person owns the group, and may delete it for everyone.
    pub owner: bool,
    /// A direct chat whose person has another direct chat with one, of
    /// the other kind: the list marks the Encrypted one too (a closed
    /// lock), as the web does.
    pub twin: bool,
}

impl From<core_talk::Room> for TalkRoom {
    fn from(r: core_talk::Room) -> Self {
        TalkRoom {
            id: r.id,
            kind: match r.kind {
                core_talk::RoomKind::Direct => TalkRoomKind::Direct,
                core_talk::RoomKind::Group => TalkRoomKind::Group,
                core_talk::RoomKind::Own => TalkRoomKind::Own,
            },
            name: r.name,
            picture: r.picture,
            peer: r.peer.map(Into::into),
            last: r.last.map(|p| TalkPreview {
                sender_name: p.sender_name,
                own: p.own,
                kind: p.kind.into(),
                text: p.text,
                duration_ms: p.duration_ms,
                status: p.status.into(),
            }),
            last_at_ms: r.last_at_ms,
            unread: r.unread,
            pinned: r.pinned,
            muted: r.muted,
            typing: r.typing,
            online: r.online,
            call: r.call.map(|c| TalkCall { id: c.id, video: c.video, started_by: c.started_by, joined: c.joined }),
            members: r.members,
            standard: r.standard,
            copilot: r.copilot,
            scheduled: r.scheduled,
            owner: r.owner,
            twin: r.twin,
        }
    }
}

/// A file a message carries (its key stays in the core: `attachment`
/// gives the bytes).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TalkMedia {
    /// Its type.
    pub mime: String,
    /// Its name.
    pub name: String,
    /// Bytes.
    pub size: i64,
    /// Width (0: not known).
    pub width: u32,
    /// Height.
    pub height: u32,
}

impl From<payload::Media> for TalkMedia {
    fn from(m: payload::Media) -> Self {
        TalkMedia { mime: m.mime, name: m.name, size: m.size, width: m.width, height: m.height }
    }
}

/// What a message says.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum TalkBody {
    /// Words.
    Text {
        /// The words.
        text: String,
    },
    /// A picture.
    Photo {
        /// The picture.
        media: TalkMedia,
        /// Words with it.
        caption: String,
    },
    /// A video.
    Video {
        /// The video.
        media: TalkMedia,
        /// Words with it.
        caption: String,
    },
    /// A file.
    File {
        /// The file.
        media: TalkMedia,
        /// Words with it.
        caption: String,
    },
    /// A voice note.
    Voice {
        /// The recording.
        media: TalkMedia,
        /// Its length.
        duration_ms: i64,
        /// Loudness, 48 steps of 0 to 255.
        waveform: Vec<u8>,
    },
    /// A sticker: sealed into the chat, or a pack's the server keeps.
    Sticker {
        /// The picture.
        media: TalkMedia,
    },
    /// A GIF from GIPHY (drawn from its address).
    Gif {
        /// The address.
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
        /// The picture.
        media: TalkMedia,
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
        /// Where it opens (a path of Hearth's).
        url: String,
    },
    /// A call. (Not `video`: C#'s records would take the name for the
    /// Video case.)
    Call {
        /// With video.
        has_video: bool,
    },
    /// A line about the room. (Not `text`, for the same reason.)
    Notice {
        /// What happened.
        line: String,
    },
    /// A poll; a vote is the option's emoji given as a reaction (`react`).
    Poll {
        /// What is asked.
        question: String,
        /// The answers, in order, with their votes.
        options: Vec<TalkPollOption>,
    },
    /// Deleted by its sender.
    Deleted,
    /// Its key has not come yet: it opens by itself once it has.
    Waiting,
    /// Could not be opened here.
    Unreadable,
}

/// One answer of a poll.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TalkPollOption {
    /// Its words.
    pub text: String,
    /// The reaction that votes for it (1️⃣, 2️⃣, ...); empty past the
    /// tenth answer, which cannot be voted for.
    pub emoji: String,
    /// How many people voted for it.
    pub votes: u32,
    /// The person is one of them.
    pub mine: bool,
}

impl From<payload::Body> for TalkBody {
    fn from(b: payload::Body) -> Self {
        use payload::Body as B;
        match b {
            B::Text { text } => TalkBody::Text { text },
            B::Photo { media, caption } => TalkBody::Photo { media: media.into(), caption },
            B::Video { media, caption } => TalkBody::Video { media: media.into(), caption },
            B::File { media, caption } => TalkBody::File { media: media.into(), caption },
            B::Voice { media, duration_ms, waveform } => TalkBody::Voice { media: media.into(), duration_ms, waveform },
            B::Sticker { media } => TalkBody::Sticker { media: media.into() },
            B::Gif { url, width, height, title } => TalkBody::Gif { url, width, height, title },
            B::Xkcd { media, num, title, alt } => TalkBody::Xkcd { media: media.into(), num, title, alt },
            B::Card { kind, title, sub, url } => TalkBody::Card { kind, title, sub, url },
            B::Call { video } => TalkBody::Call { has_video: video },
            B::Notice { text } => TalkBody::Notice { line: text },
            B::Poll { question, options } => TalkBody::Poll {
                question,
                options: options
                    .into_iter()
                    .map(|o| TalkPollOption { text: o.text, emoji: o.emoji, votes: o.votes, mine: o.mine })
                    .collect(),
            },
            B::Deleted => TalkBody::Deleted,
            B::Waiting => TalkBody::Waiting,
            B::Unreadable => TalkBody::Unreadable,
        }
    }
}

/// A quoted message.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TalkQuote {
    /// Its seq.
    pub seq: i64,
    /// Who wrote it.
    pub sender_name: String,
    /// The start of its words.
    pub text: String,
}

/// One emoji's reactions.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TalkReaction {
    /// The emoji.
    pub emoji: String,
    /// How many.
    pub count: u32,
    /// The person's among them.
    pub mine: bool,
}

/// A message of a chat.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TalkMessage {
    /// Its stable key (also while sending): the list's identity and every
    /// per-message call's argument.
    pub key: String,
    /// Hearth's seq (0 until numbered).
    pub seq: i64,
    /// The room.
    pub room_id: i64,
    /// Who sent it.
    pub sender_id: i64,
    /// Their name: a member's, a bot's or a guest's.
    pub sender_name: String,
    /// One's own.
    pub own: bool,
    /// Written by a bot (the Copilot, a webhook, a bot, a command): shown
    /// with a bot mark.
    pub bot: bool,
    /// Written by a guest by link: shown with a guest mark.
    pub guest: bool,
    /// A bot's refusal (the Copilot could not answer).
    pub refused: bool,
    /// When, Unix ms.
    pub sent_at_ms: i64,
    /// What it says.
    pub body: TalkBody,
    /// The message it quotes.
    pub reply_to: Option<TalkQuote>,
    /// Reactions.
    pub reactions: Vec<TalkReaction>,
    /// Ticks.
    pub status: TalkStatus,
    /// Edited.
    pub edited: bool,
    /// May be deleted for everyone.
    pub can_delete_for_everyone: bool,
    /// A thread's root: its replies (0: no thread).
    pub replies: u32,
    /// The thread's replies not read.
    pub thread_unread: u32,
    /// Pinned in the chat, for everyone in it.
    pub pinned: bool,
    /// The card of its link, as the sender's device made it.
    pub preview: Option<crate::TalkLinkCard>,
    /// Forwarded from whoever wrote it first.
    pub forwarded_from: Option<String>,
}

impl From<core_talk::Message> for TalkMessage {
    fn from(m: core_talk::Message) -> Self {
        TalkMessage {
            key: m.key,
            seq: m.seq,
            room_id: m.room_id,
            sender_id: m.sender_id,
            sender_name: m.sender_name,
            own: m.own,
            bot: m.bot,
            guest: m.guest,
            refused: m.refused,
            sent_at_ms: m.sent_at_ms,
            body: m.body.into(),
            reply_to: m.reply_to.map(|q| TalkQuote { seq: q.seq, sender_name: q.sender_name, text: q.text }),
            reactions: m
                .reactions
                .into_iter()
                .map(|r| TalkReaction { emoji: r.emoji, count: r.count, mine: r.mine })
                .collect(),
            status: m.status.into(),
            edited: m.edited,
            can_delete_for_everyone: m.can_delete_for_everyone,
            replies: m.replies,
            thread_unread: m.thread_unread,
            pinned: m.pinned,
            preview: m.preview.map(|c| crate::TalkLinkCard {
                url: c.url,
                title: c.title,
                text: c.text,
                site: c.site,
                has_picture: c.picture.is_some(),
            }),
            forwarded_from: m.forwarded_from,
        }
    }
}

/// One of the person's messages to send later.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TalkLater {
    /// Hearth's id for it.
    pub id: i64,
    /// When it goes, Unix ms.
    pub at_ms: i64,
    /// Waiting to be sealed again (the keys moved on; done by itself).
    pub stale: bool,
    /// Its words.
    pub text: String,
    /// The thread it replies in (its root's seq), 0 for the chat.
    pub thread: i64,
}

impl From<core_talk::Later> for TalkLater {
    fn from(l: core_talk::Later) -> Self {
        TalkLater { id: l.id, at_ms: l.at_ms, stale: l.stale, text: l.text, thread: l.thread }
    }
}

/// A member of a chat.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TalkMember {
    /// Hearth's user id.
    pub user_id: i64,
    /// The name to show.
    pub name: String,
    /// The username.
    pub username: String,
    /// The chat's owner.
    pub owner: bool,
    /// Waiting for the chat's keys.
    pub pending: bool,
    /// A guest account.
    pub guest: bool,
}

impl From<core_talk::Member> for TalkMember {
    fn from(m: core_talk::Member) -> Self {
        TalkMember {
            user_id: m.user_id,
            name: m.name,
            username: m.username,
            owner: m.owner,
            pending: m.pending,
            guest: m.guest,
        }
    }
}

/// Which of a chat's media to list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum TalkMediaKind {
    /// Photos and videos.
    Media,
    /// Files.
    File,
    /// Voice messages.
    Voice,
}

/// A pinned message, as the chat's pinned bar shows it.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TalkPinned {
    /// The message (its edits folded in).
    pub message: TalkMessage,
    /// Who pinned it.
    pub pinned_by: String,
    /// When, Unix ms.
    pub pinned_at_ms: i64,
}

impl From<core_talk::Pinned> for TalkPinned {
    fn from(p: core_talk::Pinned) -> Self {
        TalkPinned { message: p.message.into(), pinned_by: p.pinned_by, pinned_at_ms: p.pinned_at_ms }
    }
}

/// A comic of Hearth's xkcd index.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TalkComic {
    /// Its number.
    pub num: i64,
    /// Its title.
    pub title: String,
    /// Its alt text.
    pub alt: String,
}

/// Joining a call: LiveKit's address and token, and the media key.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CallJoin {
    /// Hearth's call id.
    pub call_id: i64,
    /// The room.
    pub room_id: i64,
    /// LiveKit's address.
    pub url: String,
    /// LiveKit's token.
    pub token: String,
    /// The 32-byte key, given to LiveKit's frame encryption as raw bytes.
    pub key: Vec<u8>,
    /// Its place in LiveKit's key ring.
    pub key_index: u32,
    /// With video.
    pub video: bool,
}

impl From<core_talk::CallJoin> for CallJoin {
    fn from(j: core_talk::CallJoin) -> Self {
        CallJoin {
            call_id: j.call_id,
            room_id: j.room_id,
            url: j.url,
            token: j.token,
            key: j.key,
            key_index: j.key_index,
            video: j.video,
        }
    }
}

/// Someone calling.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CallInvite {
    /// Hearth's call id.
    pub call_id: i64,
    /// The room.
    pub room_id: i64,
    /// Who calls.
    pub caller_id: i64,
    /// Their name.
    pub caller_name: String,
    /// With video.
    pub video: bool,
}

/// A WebM voice message (a file the app holds) repackaged as CAF beside
/// it, which Apple's players read: the CAF's path. `attachment` already
/// does this on Apple; this is for files the app got otherwise.
#[uniffi::export]
pub fn voice_playable(webm_path: String) -> Result<String, CoreError> {
    Ok(core_talk::media::voice_playable(&webm_path)?)
}

/// A run of a message's text with one style; a link when `address` is
/// set.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TalkMdSpan {
    /// The words to draw (a line break in them is one drawn); a long bare
    /// address shortened in its middle.
    pub text: String,
    /// Strong.
    pub bold: bool,
    /// Emphasis.
    pub italic: bool,
    /// Inline code.
    pub code: bool,
    /// Struck through.
    pub strike: bool,
    /// The address a link opens (`https://` put before `www.`; a path of
    /// Hearth's own starts with `/`); None for words.
    pub address: Option<String>,
    /// What "Copy link" copies (the address; a mailbox or number alone);
    /// empty for words.
    pub copy: String,
}

/// How a table's column is aligned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum TalkMdAlign {
    /// Not said: the text's own start.
    Start,
    /// To the left.
    Left,
    /// Centred.
    Center,
    /// To the right.
    Right,
}

/// A table's cell.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TalkMdCell {
    /// Its text.
    pub spans: Vec<TalkMdSpan>,
}

/// A table's row.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TalkMdRow {
    /// Its cells.
    pub cells: Vec<TalkMdCell>,
}

/// What a block of a message is.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum TalkMdKind {
    /// A paragraph.
    Paragraph,
    /// A heading.
    Heading {
        /// 1 to 6.
        level: u8,
    },
    /// A list item's first block.
    Item {
        /// Its number in an ordered list.
        number: Option<u64>,
        /// A task's box.
        checked: Option<bool>,
    },
    /// A code block: its text as typed, in one span.
    Code,
    /// A rule.
    Rule,
    /// A table (its rows: the header first).
    Table,
}

/// One block of a message's text.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TalkMdBlock {
    /// What it is.
    pub kind: TalkMdKind,
    /// Its text.
    pub spans: Vec<TalkMdSpan>,
    /// How deep in lists (0: none).
    pub depth: u8,
    /// How many quotes it is inside.
    pub quote: u8,
    /// A table's rows.
    pub rows: Vec<TalkMdRow>,
    /// A table's columns' alignment.
    pub aligns: Vec<TalkMdAlign>,
}

fn md_span(s: core_talk::markdown::Span) -> TalkMdSpan {
    let (address, copy) = s.link.map_or((None, String::new()), |l| (Some(l.address), l.copy));
    TalkMdSpan { text: s.text, bold: s.bold, italic: s.italic, code: s.code, strike: s.strike, address, copy }
}

fn md_block(b: core_talk::markdown::Block) -> TalkMdBlock {
    use core_talk::markdown::{Align, BlockKind};
    TalkMdBlock {
        kind: match b.kind {
            BlockKind::Paragraph => TalkMdKind::Paragraph,
            BlockKind::Heading(level) => TalkMdKind::Heading { level },
            BlockKind::Item { number, checked } => TalkMdKind::Item { number, checked },
            BlockKind::Code => TalkMdKind::Code,
            BlockKind::Rule => TalkMdKind::Rule,
            BlockKind::Table => TalkMdKind::Table,
        },
        spans: b.spans.into_iter().map(md_span).collect(),
        depth: b.depth,
        quote: b.quote,
        rows: b
            .rows
            .into_iter()
            .map(|r| TalkMdRow {
                cells: r.into_iter().map(|c| TalkMdCell { spans: c.into_iter().map(md_span).collect() }).collect(),
            })
            .collect(),
        aligns: b
            .aligns
            .into_iter()
            .map(|a| match a {
                Align::None => TalkMdAlign::Start,
                Align::Left => TalkMdAlign::Left,
                Align::Center => TalkMdAlign::Center,
                Align::Right => TalkMdAlign::Right,
            })
            .collect(),
    }
}

/// A message's text as the blocks both apps draw: its Markdown read by
/// the one set of rules (core_talk::markdown; Hearth's
/// docs/talk-markdown.md), its addresses links. A message with no marks
/// is one paragraph. Needs no Talk object.
#[uniffi::export]
pub fn talk_markdown(text: String) -> Vec<TalkMdBlock> {
    core_talk::markdown::blocks(&text).into_iter().map(md_block).collect()
}

/// A message's text without its Markdown marks, on one line: what a
/// line of the chat list, a quote or the pinned bar shows
/// (core_talk::oneline). Needs no Talk object.
#[uniffi::export]
pub fn talk_plain_text(text: String) -> String {
    core_talk::oneline::plain(&text)
}

/// What a call push says happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum CallPushState {
    /// A call started: report it to CallKit or ConnectionService.
    Ring,
    /// Answered on another of the person's devices: stop ringing.
    Answered,
    /// Declined or over: stop ringing.
    End,
}

/// A call push from Hearth, read (it carries no key).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CallPush {
    /// The room.
    pub room_id: i64,
    /// Hearth's call id.
    pub call_id: i64,
    /// Who calls (with Ring).
    pub caller_name: String,
    /// With video.
    pub video: bool,
    /// What happened.
    pub state: CallPushState,
}

/// Reads a push's payload (APNs' JSON from PushKit, or FCM's data map as
/// JSON): the call it is about, or None for any other push. Works without
/// a Talk object, as a PushKit handler must report the call at once.
#[uniffi::export]
pub fn call_push(payload: String) -> Option<CallPush> {
    core_talk::push::call_push(&payload).map(|p| CallPush {
        room_id: p.room_id,
        call_id: p.call_id,
        caller_name: p.caller_name,
        video: p.video,
        state: match p.state {
            core_talk::push::CallState::Ring => CallPushState::Ring,
            core_talk::push::CallState::Answered => CallPushState::Answered,
            core_talk::push::CallState::End => CallPushState::End,
        },
    })
}

/// A chat push from Hearth, read: a chat's new messages (the notification's
/// title and text; never the words), or that the chat was read on some
/// device (`read`: take its notifications away).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ChatPush {
    /// The chat.
    pub room_id: i64,
    /// The group's name, or who wrote.
    pub title: String,
    /// "New message", "New message from …", "3 new messages".
    pub body: String,
    /// The chat was read.
    pub read: bool,
}

/// Reads a push's payload (APNs' JSON, or FCM's data map as JSON): the
/// chat it is about, or None for any other push. Works without a Talk
/// object (a closed app woken by the push).
#[uniffi::export]
pub fn chat_push(payload: String) -> Option<ChatPush> {
    core_talk::push::chat_push(&payload).map(|p| ChatPush {
        room_id: p.room_id,
        title: p.title,
        body: p.body,
        read: p.read,
    })
}

/// What the app's secret store answers for its `account`
/// ([`push_is_anothers`]).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum KeptAccount {
    /// None is kept: nobody is signed in.
    Nobody,
    /// It cannot be read now (an iPhone started again, not unlocked yet).
    Unreadable,
    /// The account as the store keeps it.
    Kept {
        /// The store's value.
        account: String,
    },
}

/// Whether a push (APNs' JSON, or FCM's data map as JSON) is for another
/// account than the one signed in, `kept`: to be dropped. Works without a
/// core object (a closed app woken by the push). Never so for a push that
/// names no account, as an older Hearth's, nor while the account cannot be
/// read.
#[uniffi::export]
pub fn push_is_anothers(payload: String, kept: KeptAccount) -> bool {
    use hearth_core_session::KeptAccount as Kept;
    let kept = match kept {
        KeptAccount::Nobody => Kept::Nobody,
        KeptAccount::Unreadable => Kept::Unreadable,
        KeptAccount::Kept { account } => Kept::Kept(account),
    };
    hearth_core_session::push_is_anothers(&payload, &kept)
}

/// Match a list the app holds already, in the same order. Only the names
/// cross the bindings and the store is not read again for each keystroke.
#[uniffi::export]
pub fn talk_match_room_names(names: Vec<String>, query: String) -> Vec<bool> {
    let matches = core_talk::Talk::room_name_filter(&query);
    names.iter().map(|name| matches(name)).collect()
}

/// What Talk tells the app, from any thread.
#[uniffi::export(with_foreign)]
pub trait TalkObserver: Send + Sync {
    /// A fresh stream opened. Sync the page of the chat on screen.
    fn stream_resumed(&self);
    /// The chat list changed: read `rooms` again.
    fn rooms_changed(&self);
    /// A chat's messages changed: read its page again if shown.
    fn room_changed(&self, room_id: i64);
    /// Who types in a room now.
    fn typing(&self, room_id: i64, names: Vec<String>);
    /// Someone calls: the system's call screen.
    fn call_incoming(&self, invite: CallInvite);
    /// A room's call started, changed or ended.
    fn call_changed(&self, room_id: i64, call_id: i64, active: bool);
    /// A call stops ringing here: over, answered on another device of the
    /// person, or declined on another. Stop the system's ring.
    fn ring_stopped(&self, room_id: i64, call_id: i64);
    /// The call this device is in has a new key: give it to LiveKit.
    fn call_key(&self, call_id: i64, key: Vec<u8>, key_index: u32);
    /// The keys' state changed.
    fn key_state(&self, state: TalkKeyState);
}

/// The adapter from the app's observer to the crate's; the app's core
/// object hears the session end from Talk's background work.
struct Observer(Arc<dyn TalkObserver>, Weak<Hearth>);

impl core_talk::Observer for Observer {
    fn stream_resumed(&self) {
        self.0.stream_resumed()
    }
    fn rooms_changed(&self) {
        self.0.rooms_changed()
    }
    fn room_changed(&self, room: i64) {
        self.0.room_changed(room)
    }
    fn typing(&self, room: i64, names: Vec<String>) {
        self.0.typing(room, names)
    }
    fn call_incoming(&self, i: core_talk::CallInvite) {
        self.0.call_incoming(CallInvite {
            call_id: i.call_id,
            room_id: i.room_id,
            caller_id: i.caller_id,
            caller_name: i.caller_name,
            video: i.video,
        })
    }
    fn call_changed(&self, room: i64, call: i64, active: bool) {
        self.0.call_changed(room, call, active)
    }
    fn ring_stopped(&self, room: i64, call: i64) {
        self.0.ring_stopped(room, call)
    }
    fn call_key(&self, call: i64, key: Vec<u8>, index: u32) {
        self.0.call_key(call, key, index)
    }
    fn key_state(&self, state: core_talk::KeyState) {
        self.0.key_state(state.into())
    }
    fn session_ended(&self, wiped: bool) {
        if let Some(h) = self.1.upgrade() {
            h.session_gone(wiped);
        }
    }
}

/// Hearth Talk for the signed-in account.
#[derive(uniffi::Object)]
pub struct Talk {
    pub(crate) inner: Arc<core_talk::Talk>,
    /// Hearth's name of the push platform: `ios` on every Apple platform
    /// (PushKit's tokens are APNs'), else `android`.
    platform: String,
    /// The app's core object, told when one of Talk's calls finds the
    /// session gone (it signs the app out as its own calls do).
    hearth: Weak<Hearth>,
}

impl Talk {
    /// A Talk call's result in the apps' terms; a 401 (signed out or the
    /// device wiped) also ends the session as every Hearth call does.
    pub(crate) fn check<T>(&self, r: core_talk::Result<T>) -> Result<T, CoreError> {
        let r = r.map_err(CoreError::from);
        if let (Err(e @ (CoreError::SignedOut | CoreError::Wiped)), Some(h)) = (&r, self.hearth.upgrade()) {
            h.session_gone(matches!(e, CoreError::Wiped));
        }
        r
    }
}

#[uniffi::export]
impl Hearth {
    /// Talk for the signed-in account (SignedOut without one). Opens what
    /// the device kept at once; `open` then reaches Hearth.
    pub fn talk(self: Arc<Self>, observer: Arc<dyn TalkObserver>) -> Result<Arc<Talk>, CoreError> {
        let account = self.session.account().ok_or(CoreError::SignedOut)?;
        let store = self.account_store(account.user_id)?;
        let inner = core_talk::Talk::new(
            self.session.api(),
            store,
            Arc::new(super::Secrets(self.secrets.clone())),
            account.user_id,
            self.account_dir(account.user_id).join("talk"),
            Arc::new(Observer(observer, Arc::downgrade(&self))),
            runtime().handle().clone(),
            // Apple's players read no WebM: the web's older voice messages
            // are repackaged for them (voice.rs).
            !matches!(self.config.platform.as_str(), "ios" | "ipados" | "macos"),
        )?;
        *self.talk.lock().unwrap_or_else(|e| e.into_inner()) = Some(inner.clone());
        let platform =
            if matches!(self.config.platform.as_str(), "ios" | "ipados" | "macos") { "ios" } else { "android" };
        Ok(Arc::new(Talk { inner, platform: platform.into(), hearth: Arc::downgrade(&self) }))
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl Talk {
    /// The signed-in person's user id (whose own a chat's members show).
    pub fn me(&self) -> i64 {
        self.inner.me()
    }

    /// Where the keys stand.
    pub fn key_state(&self) -> TalkKeyState {
        self.inner.key_state().into()
    }

    /// Opens Talk (kept keys, else Hearth's sealed copy, else new keys),
    /// then reads the list and sends what waits.
    pub async fn open(&self) -> Result<TalkKeyState, CoreError> {
        Ok(self.check(self.inner.open().await)?.into())
    }

    /// The passkey prompt that gives the PRF output (NeedsPasskey).
    pub fn passkey_request(&self) -> PasskeyRequest {
        PasskeyRequest { id: String::new(), request_json: self.inner.passkey_request() }
    }

    /// Opens the keys with a passkey's PRF output (the credential id in
    /// base64url).
    pub async fn unlock_with_passkey(
        &self,
        credential_id: String,
        prf_output: Vec<u8>,
    ) -> Result<TalkKeyState, CoreError> {
        Ok(self.check(self.inner.unlock_with_passkey(&credential_id, &prf_output).await)?.into())
    }

    /// Lets this passkey open Talk on the next device by itself.
    pub async fn add_passkey_unlock(&self, credential_id: String, prf_output: Vec<u8>) -> Result<(), CoreError> {
        self.check(self.inner.add_passkey_unlock(&credential_id, &prf_output).await)
    }

    /// Registers this app's VoIP token so calls ring it while closed:
    /// PushKit's token (hex) and its APNs environment (`production` or
    /// `development`) on Apple, the Talk app's FCM token (no environment)
    /// on Android. Hearth pushes straight to APNs and FCM, never through a
    /// relay, and no key is ever in a push. Call it after each sign-in and
    /// whenever the platform hands out a new token.
    pub async fn register_push(&self, token: String, apns_environment: Option<String>) -> Result<(), CoreError> {
        self.check(self.inner.register_push(&self.platform, &token, apns_environment.as_deref()).await)
    }

    /// Registers an iPhone's alert token for Talk's notifications of new
    /// messages with its APNs environment (Android's Talk token,
    /// register_push, carries them already).
    pub async fn register_chat_push(&self, token: String, apns_environment: String) -> Result<(), CoreError> {
        self.check(self.inner.register_chat_push(&token, &apns_environment).await)
    }

    /// Starts the live stream (the app in the foreground).
    pub fn start(&self) {
        self.inner.start()
    }

    /// Stops it (the app in the background).
    pub fn stop(&self) {
        self.inner.stop()
    }

    /// Device time (Unix ms) before requesting the last successful list.
    /// A cached list alone cannot dismiss a chat notification.
    pub fn list_requested_ms(&self) -> i64 {
        self.inner.list_requested_ms()
    }

    /// The chat list: pinned first, then the newest.
    pub fn rooms(&self) -> Result<Vec<TalkRoom>, CoreError> {
        Ok(self.check(self.inner.rooms())?.into_iter().map(Into::into).collect())
    }

    /// One room.
    pub fn room(&self, room_id: i64) -> Result<Option<TalkRoom>, CoreError> {
        Ok(self.check(self.inner.room(room_id))?.map(Into::into))
    }

    /// Rooms whose name holds `query`.
    pub fn search_rooms(&self, query: String) -> Result<Vec<TalkRoom>, CoreError> {
        Ok(self.check(self.inner.search_rooms(&query))?.into_iter().map(Into::into).collect())
    }

    /// The badge: unread in rooms not muted.
    pub fn unread_total(&self) -> Result<u32, CoreError> {
        self.check(self.inner.unread_total())
    }

    /// Reads the list from Hearth.
    pub async fn sync_rooms(&self) -> Result<(), CoreError> {
        self.check(self.inner.sync_rooms().await)
    }

    /// A page of a chat, oldest first: `limit` lines before `before_seq`
    /// (None: the newest, with waiting sends after them).
    pub fn messages(&self, room_id: i64, before_seq: Option<i64>, limit: u32) -> Result<Vec<TalkMessage>, CoreError> {
        Ok(self.check(self.inner.messages(room_id, before_seq, limit))?.into_iter().map(Into::into).collect())
    }

    /// Reads a chat's newest page and members from Hearth.
    pub async fn sync_room(&self, room_id: i64) -> Result<(), CoreError> {
        self.check(self.inner.sync_room(room_id).await)
    }

    /// Reads the page before the oldest held; false at the start.
    pub async fn load_older(&self, room_id: i64) -> Result<bool, CoreError> {
        self.check(self.inner.load_older(room_id).await)
    }

    /// Sends words (shown at once; sent in the background).
    pub fn send_text(&self, room_id: i64, text: String, reply_to: Option<String>) -> Result<TalkMessage, CoreError> {
        Ok(self.check(self.inner.send_text(room_id, &text, reply_to.as_deref()))?.into())
    }

    /// Sends a photo, video or file (the apps measure width and height).
    #[allow(clippy::too_many_arguments)]
    pub fn send_file(
        &self,
        room_id: i64,
        path: String,
        mime: String,
        name: String,
        width: u32,
        height: u32,
        caption: String,
        reply_to: Option<String>,
    ) -> Result<TalkMessage, CoreError> {
        Ok(self
            .check(self.inner.send_file(room_id, &path, &mime, &name, width, height, &caption, reply_to.as_deref()))?
            .into())
    }

    /// Sends a voice note (AAC in audio/mp4 from the apps).
    pub fn send_voice(
        &self,
        room_id: i64,
        path: String,
        mime: String,
        duration_ms: i64,
        waveform: Vec<u8>,
    ) -> Result<TalkMessage, CoreError> {
        Ok(self.check(self.inner.send_voice(room_id, &path, &mime, duration_ms, &waveform))?.into())
    }

    /// Keeps the call's whiteboard in the chat with its picture (a PNG file
    /// the app drew), as the web's Save. `saved`: what the last Save of this
    /// board answered, to save over it.
    pub async fn save_board(
        &self,
        room_id: i64,
        board: Arc<crate::CallBoard>,
        picture: String,
        saved: Option<String>,
    ) -> Result<Option<String>, CoreError> {
        let document = board.lock().document();
        self.check(self.inner.save_board(room_id, &document, std::path::Path::new(&picture), saved.as_deref()).await)
    }

    /// Comics from Hearth's xkcd index.
    pub async fn xkcd(&self, query: String) -> Result<Vec<TalkComic>, CoreError> {
        Ok(self
            .inner
            .xkcd(&query)
            .await?
            .into_iter()
            .map(|c| TalkComic { num: c.num, title: c.title, alt: c.alt })
            .collect())
    }

    /// Sends an xkcd comic.
    pub async fn send_xkcd(&self, room_id: i64, comic: TalkComic) -> Result<TalkMessage, CoreError> {
        let c = core_talk::media::Comic { num: comic.num, title: comic.title, alt: comic.alt };
        Ok(self.check(self.inner.send_xkcd(room_id, &c).await)?.into())
    }

    /// Changes one's own message's words.
    pub fn edit(&self, room_id: i64, key: String, text: String) -> Result<(), CoreError> {
        self.check(self.inner.edit(room_id, &key, &text))
    }

    /// Gives or takes back the person's emoji.
    pub fn react(&self, room_id: i64, key: String, emoji: String) -> Result<(), CoreError> {
        self.check(self.inner.react(room_id, &key, &emoji))
    }

    /// Deletes for everyone (one's own) or for me (anyone's, on all the
    /// person's devices).
    pub fn delete(&self, room_id: i64, key: String, for_everyone: bool) -> Result<(), CoreError> {
        self.check(self.inner.delete(room_id, &key, for_everyone))
    }

    /// Tries a failed send again.
    pub fn retry(&self, room_id: i64, key: String) -> Result<(), CoreError> {
        self.check(self.inner.retry(room_id, &key))
    }

    /// Drops a send that has not gone.
    pub fn discard(&self, room_id: i64, key: String) -> Result<(), CoreError> {
        self.check(self.inner.discard(room_id, &key))
    }

    /// Sends a message on to other rooms.
    pub async fn forward(&self, room_id: i64, key: String, to: Vec<i64>) -> Result<(), CoreError> {
        self.check(self.inner.forward(room_id, &key, &to).await)
    }

    /// Acknowledges the newest visible bubble in an open chat.
    pub async fn read_visible(&self, room_id: i64, seq: i64) -> Result<(), CoreError> {
        self.check(self.inner.read_visible(room_id, seq).await)
    }

    /// Reads to the newest message.
    pub async fn mark_read(&self, room_id: i64) -> Result<(), CoreError> {
        self.check(self.inner.mark_read(room_id).await)
    }

    /// The person is typing (sent at most every 3 seconds).
    pub async fn typing(&self, room_id: i64) -> Result<(), CoreError> {
        self.check(self.inner.typing(room_id).await)
    }

    /// Pins a room or not.
    pub async fn set_pinned(&self, room_id: i64, on: bool) -> Result<(), CoreError> {
        self.check(self.inner.set_pinned(room_id, on).await)
    }

    /// Mutes a room for the person (Hearth keeps it: every device) or not.
    pub async fn set_muted(&self, room_id: i64, on: bool) -> Result<(), CoreError> {
        self.check(self.inner.set_muted(room_id, on).await)
    }

    /// Seals words now and has Hearth send them at `at_ms` (Unix ms);
    /// `thread`: the thread's root seq, 0 for the chat.
    pub async fn schedule(&self, room_id: i64, text: String, at_ms: i64, thread: i64) -> Result<TalkLater, CoreError> {
        Ok(self.check(self.inner.schedule(room_id, &text, at_ms, thread).await)?.into())
    }

    /// The person's time zone from Hearth's Settings (IANA name; "" for
    /// none: the device's is used).
    pub async fn time_zone(&self) -> Result<String, CoreError> {
        self.check(self.inner.time_zone().await)
    }

    /// The person's messages to send later in a chat, soonest first.
    pub async fn scheduled(&self, room_id: i64) -> Result<Vec<TalkLater>, CoreError> {
        Ok(self.check(self.inner.scheduled(room_id).await)?.into_iter().map(Into::into).collect())
    }

    /// Gives one new words (sealed again) or a new time, or both.
    pub async fn edit_later(
        &self,
        room_id: i64,
        id: i64,
        text: Option<String>,
        at_ms: Option<i64>,
    ) -> Result<(), CoreError> {
        self.check(self.inner.edit_later(room_id, id, text, at_ms).await)
    }

    /// Sends one at once.
    pub async fn send_later_now(&self, room_id: i64, id: i64) -> Result<(), CoreError> {
        self.check(self.inner.send_later_now(room_id, id).await)
    }

    /// Deletes one.
    pub async fn delete_later(&self, room_id: i64, id: i64) -> Result<(), CoreError> {
        self.check(self.inner.delete_later(room_id, id).await)
    }

    /// The chat's members, from Hearth.
    pub async fn members(&self, room_id: i64) -> Result<Vec<TalkMember>, CoreError> {
        Ok(self.check(self.inner.members(room_id).await)?.into_iter().map(Into::into).collect())
    }

    /// Adds people to a group (those with keys get its history's keys).
    pub async fn add_members(&self, room_id: i64, user_ids: Vec<i64>) -> Result<(), CoreError> {
        self.check(self.inner.add_members(room_id, &user_ids).await)
    }

    /// Takes someone out of a group (its owner).
    pub async fn remove_member(&self, room_id: i64, user_id: i64) -> Result<(), CoreError> {
        self.check(self.inner.remove_member(room_id, user_id).await)
    }

    /// A group's name and description.
    pub async fn set_about(&self, room_id: i64, name: String, description: String) -> Result<(), CoreError> {
        self.check(self.inner.set_about(room_id, &name, &description).await)
    }

    /// A group's picture from a file (JPEG or PNG; `mime` says which), or
    /// None to remove it.
    pub async fn set_picture(&self, room_id: i64, path: Option<String>, mime: String) -> Result<(), CoreError> {
        self.check(self.inner.set_picture(room_id, path.as_deref(), &mime).await)
    }

    /// A page of the chat's photos and videos, files or voice messages,
    /// newest first; their files open with `attachment`.
    pub async fn media(
        &self,
        room_id: i64,
        kind: TalkMediaKind,
        before_seq: Option<i64>,
    ) -> Result<Vec<TalkMessage>, CoreError> {
        let kind = match kind {
            TalkMediaKind::Media => core_talk::MediaKind::Media,
            TalkMediaKind::File => core_talk::MediaKind::File,
            TalkMediaKind::Voice => core_talk::MediaKind::Voice,
        };
        Ok(self.check(self.inner.media(room_id, kind, before_seq).await)?.into_iter().map(Into::into).collect())
    }

    /// The messages held on the device whose words contain `query`.
    pub fn find(&self, room_id: i64, query: String) -> Result<Vec<TalkMessage>, CoreError> {
        Ok(self.check(self.inner.find(room_id, &query))?.into_iter().map(Into::into).collect())
    }

    /// The Copilot's draft of a reply to a message (nothing is sent).
    pub async fn draft_reply(&self, room_id: i64, key: String) -> Result<String, CoreError> {
        self.check(self.inner.draft_reply(room_id, &key).await)
    }

    /// Leaves a group (not a direct chat or Note to self).
    pub async fn leave(&self, room_id: i64) -> Result<(), CoreError> {
        self.check(self.inner.leave(room_id).await)
    }

    /// Deletes a chat with its history, for oneself or (a group's owner)
    /// for everyone in it.
    pub async fn delete_chat(&self, room_id: i64, for_everyone: bool) -> Result<(), CoreError> {
        self.check(self.inner.delete_chat(room_id, for_everyone).await)
    }

    /// A chat's pinned messages from the device, the newest pin first.
    pub fn pins(&self, room_id: i64) -> Result<Vec<TalkPinned>, CoreError> {
        Ok(self.check(self.inner.pins(room_id))?.into_iter().map(Into::into).collect())
    }

    /// Reads a chat's pins from Hearth (room_changed follows).
    pub async fn sync_pins(&self, room_id: i64) -> Result<(), CoreError> {
        self.check(self.inner.sync_pins(room_id).await)
    }

    /// Pins a message for everyone in the chat, or unpins it.
    pub async fn set_message_pinned(&self, room_id: i64, key: String, on: bool) -> Result<(), CoreError> {
        self.check(self.inner.set_message_pinned(room_id, &key, on).await)
    }

    /// A thread from the device: its root, the replies, sends waiting.
    pub fn thread(&self, room_id: i64, root_key: String) -> Result<Vec<TalkMessage>, CoreError> {
        Ok(self.check(self.inner.thread(room_id, &root_key))?.into_iter().map(Into::into).collect())
    }

    /// Reads a thread from Hearth (room_changed follows).
    pub async fn sync_thread(&self, room_id: i64, root_key: String) -> Result<(), CoreError> {
        self.check(self.inner.sync_thread(room_id, &root_key).await)
    }

    /// Marks a thread read.
    pub async fn mark_thread_read(&self, room_id: i64, root_key: String) -> Result<(), CoreError> {
        self.check(self.inner.mark_thread_read(room_id, &root_key).await)
    }

    /// Replies in a thread, shown at once.
    pub fn send_thread_reply(&self, room_id: i64, root_key: String, text: String) -> Result<TalkMessage, CoreError> {
        Ok(self.check(self.inner.send_thread_reply(room_id, &root_key, &text))?.into())
    }

    /// Away (the app in the background) or back.
    pub async fn set_away(&self, away: bool) -> Result<(), CoreError> {
        self.check(self.inner.set_away(away).await)
    }

    /// A message's file, opened: a plain file's path.
    pub async fn attachment(&self, room_id: i64, key: String) -> Result<String, CoreError> {
        self.check(self.inner.attachment(room_id, &key).await)
    }

    /// A room's picture as a file, or None.
    pub async fn picture(&self, room_id: i64) -> Result<Option<String>, CoreError> {
        self.check(self.inner.picture(room_id).await)
    }

    /// People to start a chat with.
    pub async fn people(&self, query: String) -> Result<Vec<TalkPerson>, CoreError> {
        Ok(self.check(self.inner.people(&query).await)?.into_iter().map(Into::into).collect())
    }

    /// Opens the person's encrypted Saved Messages chat.
    pub async fn saved_messages(&self) -> Result<i64, CoreError> {
        self.check(self.inner.saved_messages().await)
    }

    /// Opens (or finds) a direct chat: its room id. `standard`: made as a
    /// Standard room (the server reads it) rather than Encrypted; an
    /// existing chat keeps the kind it was made with.
    pub async fn open_direct(&self, user_id: i64, standard: bool) -> Result<i64, CoreError> {
        self.check(self.inner.open_direct(user_id, standard).await)
    }

    /// Makes a group, Standard or Encrypted (fixed once made): its room id.
    pub async fn create_group(&self, name: String, user_ids: Vec<i64>, standard: bool) -> Result<i64, CoreError> {
        self.check(self.inner.create_group(&name, user_ids, standard).await)
    }

    /// Starts a call.
    pub async fn start_call(&self, room_id: i64, video: bool) -> Result<CallJoin, CoreError> {
        Ok(self.check(self.inner.start_call(room_id, video).await)?.into())
    }

    /// Joins a running call.
    pub async fn join_call(&self, room_id: i64, call_id: i64) -> Result<CallJoin, CoreError> {
        Ok(self.check(self.inner.join_call(room_id, call_id).await)?.into())
    }

    /// The plan of a chat's call's breakout rooms.
    pub async fn breakouts(&self, room_id: i64, call_id: i64) -> Result<crate::breakouts::BreakoutPlan, CoreError> {
        Ok(self.check(self.inner.breakouts(room_id, call_id).await)?.into())
    }

    /// LiveKit's address and a token into breakout room `room` of the
    /// call (0: the main room); the key stays the call's.
    pub async fn breakout_join(
        &self,
        room_id: i64,
        call_id: i64,
        room: u32,
    ) -> Result<crate::breakouts::CallRoomTicket, CoreError> {
        let (url, token) = self.check(self.inner.breakout_join(room_id, call_id, room).await)?;
        Ok(crate::breakouts::CallRoomTicket { url, token })
    }

    /// End for everyone (a host): false when Hearth says this person may
    /// not, and the app hides the button.
    pub async fn end_call(&self, room_id: i64, call_id: i64) -> Result<bool, CoreError> {
        self.check(self.inner.end_call(room_id, call_id).await)
    }

    /// Says no to a call.
    pub async fn decline_call(&self, room_id: i64, call_id: i64) -> Result<(), CoreError> {
        self.check(self.inner.decline_call(room_id, call_id).await)
    }

    /// This device is out of a call the person did not hang up (it ended,
    /// or its connection was lost).
    pub fn left_call(&self, call_id: i64) {
        self.inner.left_call(call_id)
    }

    /// The person hung up: Hearth is told at once (in a direct chat the
    /// call is then over for both); returns once Hearth answered or after
    /// two seconds, and the app leaves LiveKit then.
    pub async fn hang_up_call(&self, call_id: i64) {
        self.inner.hang_up_call(call_id).await
    }
}
