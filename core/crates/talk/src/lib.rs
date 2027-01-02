//! hearth-core-talk: Hearth Talk on the device (docs/plans/talk-core.md).
//!
//! Everything of Talk that is not drawing, once for both apps:
//! - [`keys`]: the person's unlock key (passkey PRF, Hearth's sealed copy,
//!   or new keys), the keyring, room keys sealed under the device key;
//! - [`sync`]: the chat list and a chat's pages from Hearth into the
//!   store, new key generations opened, pending members answered;
//! - [`view`]: what the apps draw, read from the store and opened
//!   (reactions, edits and deletions folded in, ticks worked out);
//! - [`send`]: optimistic sends through the outbox, a new key generation
//!   made when the room needs one (Encrypted rooms; a Standard room's
//!   messages go unsealed, [`plain`]);
//! - [`plain`]: Standard rooms' messages (magic `HRTC`), read and written
//!   without keys;
//! - [`media`]: files, pictures and voice notes sealed into a chat, and
//!   opened from it;
//! - [`compose`]: the formatting bar's marks and formatted pastes as
//!   a message's Markdown;
//! - [`preview`]: link previews made by the sender's device and sent
//!   inside the message;
//! - [`stickers`]: the composer's picker (sticker packs, recent stickers,
//!   GIPHY's GIFs) and the device's own transcripts of voice notes;
//! - [`events`]: Hearth's live stream into the store, the app told per
//!   room;
//! - [`listening`]: voice notes played one after another, and which this
//!   device has played;
//! - [`links`]: the links in a message's text (what is drawn, what opens),
//!   by one set of rules for both apps;
//! - [`markdown`]: a message's Markdown as the blocks both apps draw;
//! - [`oneline`]: a message without its marks, on one line (the chat
//!   list's last line, a reply's quote, the pinned bar);
//! - [`pins`]: messages pinned for everyone in a chat;
//! - [`threads`]: a message's thread of replies;
//! - [`calls`]: a call's key sealed into the room, LiveKit's token from
//!   Hearth;
//! - [`meeting`]: a meeting by its link, joined as oneself or as a guest
//!   under a name, through its lobby;
//! - [`push`]: the app's VoIP token for calls that ring a closed app,
//!   and Hearth's call pushes read back;
//! - [`voice`]: the web's WebM voice messages repackaged for Apple's
//!   players.
//!
//! The crypto is Hearth's own crate (`hearth-crypt`, the code the web
//! runs as WebAssembly), so every byte agrees with the web's.

use hearth_core_api::{Client, Error as ApiError};
use hearth_core_session::Secrets;
use hearth_core_store::Store;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};

pub mod board;
pub mod breakouts;
pub mod calls;
pub mod compose;
pub mod details;
pub mod events;
pub mod keys;
pub(crate) mod kind;
pub mod links;
pub mod listening;
pub mod markdown;
pub mod media;
pub mod meeting;
pub mod oneline;
pub mod payload;
pub mod pins;
pub mod plain;
pub mod preview;
pub mod push;
pub mod scheduled;
pub mod send;
pub mod stickers;
pub mod sync;
pub mod threads;
pub mod view;
pub mod voice;

pub use board::{Board, BoardPoint, BoardScene, BoardShape};
pub use breakouts::Breakouts;
pub use calls::{CallInvite, CallJoin};
pub use details::{MediaKind, Member};
pub use keys::{KeyState, forget_secrets};
pub use meeting::{Meeting, MeetingCall, MeetingJoin, MeetingView, Waiter};
pub use payload::{Body, Kind, Media, PollOption};
pub use pins::Pinned;
pub use scheduled::Later;
pub use view::{Message, Person, Preview, Quote, Reaction, Room, RoomCall, RoomKind, Status};

#[cfg(test)]
mod tests;

/// What went wrong.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Hearth's answer (offline, signed out, a refusal).
    #[error(transparent)]
    Api(#[from] ApiError),
    /// The store.
    #[error(transparent)]
    Store(#[from] hearth_core_store::Error),
    /// Talk's keys are not open on this device yet.
    #[error("Talk is not open on this device")]
    Locked,
    /// A message, key or file did not open (changed, or not for us).
    #[error("could not be opened")]
    Crypto,
    /// Something named is not there (a room, a message).
    #[error("{0} is not there")]
    Missing(&'static str),
    /// A file on the device.
    #[error("on this device: {0}")]
    Local(String),
}

impl From<hearth_crypt::Error> for Error {
    fn from(_: hearth_crypt::Error) -> Self {
        Error::Crypto
    }
}

/// The crate's result.
pub type Result<T> = std::result::Result<T, Error>;

/// What the core tells the app about Talk, from any thread.
pub trait Observer: Send + Sync {
    /// A new event stream opened. The on-screen chat can catch up on
    /// its page, including edits and reactions missed while disconnected.
    fn stream_resumed(&self);
    /// The chat list changed (order, names, unread, last lines).
    fn rooms_changed(&self);
    /// A chat's messages changed (new, numbered, reactions, ticks).
    fn room_changed(&self, room: i64);
    /// Who is typing in a room now.
    fn typing(&self, room: i64, names: Vec<String>);
    /// Someone is calling.
    fn call_incoming(&self, invite: CallInvite);
    /// A room's call started, changed or ended.
    fn call_changed(&self, room: i64, call: i64, active: bool);
    /// A call ringing (or that may ring) on this device stops ringing:
    /// over, answered on another device, or declined on another.
    fn ring_stopped(&self, room: i64, call: i64);
    /// The call this device is in has a new media key.
    fn call_key(&self, call: i64, key: Vec<u8>, index: u32);
    /// The person's keys changed state (opened, need a passkey).
    fn key_state(&self, state: KeyState);
    /// Talk's background work (the stream, the outbox) found the session
    /// gone: Hearth answered 401, `wiped` for a remote wipe. The app's core
    /// object signs the app out as for its own calls.
    fn session_ended(&self, wiped: bool);
}

/// A message opened: what the view needs of its header and payload. None
/// payload: it did not open on this device.
#[derive(Debug, Clone)]
pub(crate) struct Opened {
    pub(crate) payload: Option<payload::Payload>,
    /// The header of the bytes it was opened from: kept in memory by room
    /// and seq, it stands only for those same bytes.
    pub(crate) head: Vec<u8>,
}

/// Talk for one signed-in account. Made by the app's core object once per
/// account; reads are synchronous from the store, network work async.
pub struct Talk {
    pub(crate) api: Client,
    pub(crate) store: Arc<Store>,
    pub(crate) secrets: Arc<dyn Secrets>,
    pub(crate) me: i64,
    /// The account's Talk folder: `cache/` (opened attachments) and
    /// `staging/` (sealed files waiting to upload).
    pub(crate) dir: PathBuf,
    pub(crate) observer: Arc<dyn Observer>,
    /// The runtime background work (sends, the stream) runs on.
    pub(crate) rt: tokio::runtime::Handle,
    /// The platform plays WebM voice messages (Android); false: they are
    /// repackaged for it (Apple, voice.rs).
    pub(crate) plays_webm: bool,
    pub(crate) keys: Mutex<keys::Keys>,
    /// Messages opened in this process, by (room, seq): a page is opened
    /// once, then read from here.
    pub(crate) opened: Mutex<HashMap<(i64, i64), Arc<Opened>>>,
    pub(crate) live: Mutex<events::Live>,
    /// One flush of the outbox at a time, so sends go in the order written.
    pub(crate) flushing: tokio::sync::Mutex<()>,
    /// One sealing and posting at a time in a room ([`Talk::post_sealed`]).
    pub(crate) turns: Mutex<HashMap<i64, Arc<tokio::sync::Mutex<()>>>>,
    /// One fetch at a time of a file of the cache, by its place there
    /// ([`Talk::alone`]); a turn nobody holds or waits for is forgotten.
    pub(crate) fetching: Mutex<HashMap<PathBuf, Weak<tokio::sync::Mutex<()>>>>,
    /// The ring a room's next key generation is made in, while Hearth has
    /// yet to take it: it becomes the room's key only once taken.
    pub(crate) making: Mutex<HashMap<i64, hearth_crypt::talk::Keyring>>,
    /// A flush waits to try the outbox again.
    pub(crate) resending: std::sync::atomic::AtomicBool,
    /// One read of the room list at a time, asked and taken together. The
    /// list replaces the store's rooms, so an older answer taken after a
    /// newer one removed a room made in between (a group made while an
    /// event's read of the list was still on its way: gone from the list
    /// until the next read).
    pub(crate) listing: tokio::sync::Mutex<()>,
    /// One pass of sealing again the messages to send later whose keys
    /// moved on (scheduled.rs) at a time.
    pub(crate) resealing: tokio::sync::Mutex<()>,
    /// Messages to send later whose scheduling failed, for the next try.
    pub(crate) unscheduled: Mutex<scheduled::Unscheduled>,
    /// Messages read for a list but kept out of the store (a media page's):
    /// by (room, client), so their files open.
    pub(crate) held: Mutex<HashMap<(i64, String), hearth_core_store::TalkMessageRow>>,
    /// GIPHY's key as Hearth last handed it out (stickers.rs), None while
    /// the admins have GIFs off or before the picker first asked.
    pub(crate) giphy: Mutex<Option<String>>,
}

impl Talk {
    /// Talk for `me`, over the account's store, in `dir`. Each argument is
    /// one thing the app's core object already holds; grouping them into a
    /// struct would only rename them.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        api: Client,
        store: Arc<Store>,
        secrets: Arc<dyn Secrets>,
        me: i64,
        dir: PathBuf,
        observer: Arc<dyn Observer>,
        rt: tokio::runtime::Handle,
        plays_webm: bool,
    ) -> Result<Arc<Talk>> {
        for sub in ["cache", "staging"] {
            std::fs::create_dir_all(dir.join(sub)).map_err(|e| Error::Local(e.to_string()))?;
        }
        let talk = Arc::new(Talk {
            api,
            store,
            secrets,
            me,
            dir,
            observer,
            rt,
            plays_webm,
            keys: Mutex::new(keys::Keys::default()),
            opened: Mutex::new(HashMap::new()),
            live: Mutex::new(events::Live::default()),
            flushing: tokio::sync::Mutex::new(()),
            turns: Mutex::new(HashMap::new()),
            fetching: Mutex::new(HashMap::new()),
            making: Mutex::new(HashMap::new()),
            resending: std::sync::atomic::AtomicBool::new(false),
            listing: tokio::sync::Mutex::new(()),
            resealing: tokio::sync::Mutex::new(()),
            unscheduled: Mutex::new(HashMap::new()),
            held: Mutex::new(HashMap::new()),
            giphy: Mutex::new(None),
        });
        // What this device kept opens without Hearth: the list draws at once.
        talk.open_kept()?;
        Ok(talk)
    }

    /// The signed-in person's user id.
    pub fn me(&self) -> i64 {
        self.me
    }

    pub(crate) fn lock_keys(&self) -> std::sync::MutexGuard<'_, keys::Keys> {
        self.keys.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn lock_making(&self) -> std::sync::MutexGuard<'_, HashMap<i64, hearth_crypt::talk::Keyring>> {
        self.making.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn lock_opened(&self) -> std::sync::MutexGuard<'_, HashMap<(i64, i64), Arc<Opened>>> {
        self.opened.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Keeps rows read for a list (not the store's) so their files open.
    pub(crate) fn hold(&self, rows: &[hearth_core_store::TalkMessageRow]) {
        let mut held = self.held.lock().unwrap_or_else(|e| e.into_inner());
        for r in rows {
            held.insert((r.room, r.client.clone()), r.clone());
        }
    }

    /// A row kept by [`Talk::hold`].
    pub(crate) fn held(&self, room: i64, client: &str) -> Option<hearth_core_store::TalkMessageRow> {
        self.held.lock().unwrap_or_else(|e| e.into_inner()).get(&(room, client.to_string())).cloned()
    }

    pub(crate) fn lock_live(&self) -> std::sync::MutexGuard<'_, events::Live> {
        self.live.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Hearth's times (RFC 3339) as Unix milliseconds; 0 when unreadable.
pub(crate) fn ms(at: &str) -> i64 {
    time::OffsetDateTime::parse(at, &time::format_description::well_known::Rfc3339)
        .map(|t| (t.unix_timestamp_nanos() / 1_000_000) as i64)
        .unwrap_or(0)
}

/// Base64 (standard, padded), as Hearth's JSON carries bytes.
pub(crate) fn b64(b: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(b)
}

/// Bytes from Hearth's base64.
pub(crate) fn unb64(s: &str) -> Result<Vec<u8>> {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.decode(s).map_err(|_| Error::Crypto)
}

/// Lowercase hex.
pub(crate) fn hex(b: &[u8]) -> String {
    hearth_crypt::hex(b)
}
