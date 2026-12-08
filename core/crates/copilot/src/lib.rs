//! hearth-core-copilot: Hearth's Copilot on the device.
//!
//! The apps draw a native chat over Hearth's Copilot API; everything that
//! is not drawing is here, once for both platforms:
//!   - the chats and each opened chat's newest turns kept in the store, so
//!     the list and a chat draw at once and read offline (this module);
//!   - a turn's events read as they stream (run): the question sent, an
//!     answer again, an answer gone on with, a proposal decided; each
//!     event applied to the live turn (turn), the app pulling the turn as
//!     it is now, as often as it draws;
//!   - a turn as drawn (view): its parts, the live line, the Summary;
//!   - the answer's Markdown as blocks with citations (markdown,
//!     citeorder), and what of an answer being written is ready (ready);
//!   - the person's Copilot settings (Show steps) and the models offered;
//!   - files attached from Files, and the results' bytes (a page's HTML,
//!     a picture) kept in the account's folder;
//!   - turns made on the person's other devices heard of on Hearth's live
//!     event stream (watch), so the chat open is read again.

pub mod chats;
pub mod citeorder;
pub mod made;
pub mod markdown;
pub mod ready;
pub mod run;
pub mod speech;
pub mod turn;
pub mod view;
pub mod watch;

pub use run::{Run, Snapshot};
pub use turn::{Thread, Turn};
pub use watch::Watch;

use hearth_core_api::{Client, Error as ApiError, types};
use hearth_core_store::{CopilotChatRow, Store};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// How many turns a chat opens with: enough to fill a tall screen, few
/// enough that the newest screenful comes at once (the web's FIRST).
pub const FIRST: i64 = 10;
/// How many more come each time the person reaches the top.
pub const OLDER: i64 = 20;
/// How many chats the list keeps (Hearth's largest page).
pub const LISTED: i64 = 200;

/// What can go wrong.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A call to Hearth failed.
    #[error(transparent)]
    Api(#[from] ApiError),
    /// The store failed.
    #[error(transparent)]
    Store(#[from] hearth_core_store::Error),
    /// Anything else (a broken state, a file of the account's folder).
    #[error("{0}")]
    Internal(String),
}

/// The person's Copilot settings and the models offered, as last read.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Prefs {
    /// The Copilot is on for the person.
    pub available: bool,
    /// Show steps: `collapsed` (Summary), `expanded` (Listed), `hidden`.
    pub steps: String,
    /// The model answering by default (the person's, or the instance's).
    pub mine: String,
    /// The models a question may go to, with whether each sees pictures.
    pub models: Vec<(String, bool)>,
    /// An image model is offered (the composer's Make pictures switch).
    #[serde(default)]
    pub images: bool,
    /// The person's Make pictures setting.
    #[serde(default)]
    pub pictures: bool,
}

/// The device's setting holding [`Prefs`] (the store's settings table).
const PREFS: &str = "copilot.prefs";

/// The account's Copilot on the device.
pub struct Copilot {
    store: Arc<Store>,
    /// The account's folder for the Copilot's files (pages, pictures).
    dir: PathBuf,
    /// The runs this device streamed: their live events are its own, and
    /// a watch passes over them (the turn was read when it settled).
    mine: Mutex<HashSet<i64>>,
}

impl Copilot {
    /// The Copilot of the account whose store and folder these are.
    pub fn new(store: Arc<Store>, account_dir: PathBuf) -> Self {
        Copilot { store, dir: account_dir.join("copilot"), mine: Mutex::new(HashSet::new()) }
    }

    /// A page of the chats from the device, pinned first, then newest.
    pub fn chats(&self, limit: i64, offset: i64) -> Result<Vec<CopilotChatRow>, Error> {
        Ok(self.store.copilot_chats(limit, offset)?)
    }

    /// How many chats are kept.
    pub fn chat_count(&self) -> Result<i64, Error> {
        Ok(self.store.copilot_chat_count()?)
    }

    /// The list from Hearth, kept; answers whether it changed.
    pub async fn refresh_chats(&self, api: &Client) -> Result<bool, Error> {
        let list = api.copilot_chats(None, None, None, None, None, Some(LISTED)).await?;
        let rows: Vec<CopilotChatRow> = list.chats.iter().map(row_of).collect();
        let mut sorted = rows.clone();
        sorted.sort_by(|a, b| b.pinned.cmp(&a.pinned).then(b.updated.cmp(&a.updated)).then(a.id.cmp(&b.id)));
        Ok(self.store.copilot_replace_chats(&sorted)?)
    }

    /// A chat's turns as kept on the device.
    pub fn thread(&self, id: i64) -> Result<Option<Thread>, Error> {
        let Some(body) = self.store.copilot_thread(id)? else { return Ok(None) };
        // A thread kept by an older build that no longer reads is read
        // again from Hearth, never shown half.
        Ok(serde_json::from_str(&body).ok())
    }

    pub(crate) fn keep(&self, t: &Thread) -> Result<(), Error> {
        let body = serde_json::to_string(t).map_err(|e| Error::Internal(format!("thread: {e}")))?;
        Ok(self.store.copilot_put_thread(t.id, &body)?)
    }

    /// A chat's newest turns from Hearth, kept with the older ones the
    /// device already has before them.
    pub async fn refresh_thread(&self, api: &Client, id: i64) -> Result<Thread, Error> {
        let c = api.copilot_chat(id, None, Some(FIRST), None).await?;
        let fresh = turn::from_chat(&c);
        let t = match self.thread(id)? {
            Some(old) => with_kept(&old, fresh),
            None => fresh,
        };
        self.keep(&t)?;
        self.store.copilot_put_chat(&row_of(&info_of(&c)))?;
        Ok(t)
    }

    /// The turns above the first one kept, fetched and kept.
    pub async fn older(&self, api: &Client, id: i64) -> Result<Thread, Error> {
        let Some(t) = self.thread(id)? else { return self.refresh_thread(api, id).await };
        let Some(first) = t.turns.first().filter(|_| t.more) else { return Ok(t) };
        let c = api.copilot_chat(id, None, Some(OLDER), Some(first.key)).await?;
        let t = turn::with_older(&t, &c);
        self.keep(&t)?;
        Ok(t)
    }

    /// Deletes a chat on Hearth and from the device.
    pub async fn delete(&self, api: &Client, id: i64) -> Result<(), Error> {
        api.copilot_chat_delete(id).await?;
        Ok(self.store.copilot_remove_chat(id)?)
    }

    /// Stops the answer being written in a chat (on this device or
    /// elsewhere); Hearth keeps what was written and ends the stream.
    pub async fn stop(&self, api: &Client, id: i64) -> Result<(), Error> {
        Ok(api.copilot_chat_stop(id).await?)
    }

    /// The settings and models as last read (defaults before any).
    pub fn prefs(&self) -> Result<Prefs, Error> {
        let kept = self.store.setting(PREFS)?;
        Ok(kept
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_else(|| Prefs { steps: "collapsed".into(), ..Default::default() }))
    }

    fn keep_prefs(&self, p: &Prefs) -> Result<(), Error> {
        let s = serde_json::to_string(p).map_err(|e| Error::Internal(format!("prefs: {e}")))?;
        Ok(self.store.set_setting(PREFS, &s)?)
    }

    /// The settings and the models from Hearth, kept.
    pub async fn refresh_prefs(&self, api: &Client) -> Result<Prefs, Error> {
        let s = api.me_copilot().await?;
        let models = api.copilot_models().await?;
        let p = prefs_of(&s, &models);
        self.keep_prefs(&p)?;
        Ok(p)
    }

    /// Settings' Show steps, on Hearth (the web follows it too).
    pub async fn set_steps(&self, api: &Client, steps: &str) -> Result<Prefs, Error> {
        let change = types::CopilotChange { steps: Some(steps.to_string()), ..Default::default() };
        let s = api.me_copilot_set(&change).await?;
        let mut p = self.prefs()?;
        p.steps = s.steps;
        p.available = s.available;
        self.keep_prefs(&p)?;
        Ok(p)
    }

    /// Attaches a file of the person's Files to the next question.
    pub async fn attach(&self, api: &Client, file: i64) -> Result<types::ChatAttachment, Error> {
        Ok(api.copilot_attach(&types::CopilotAttachInputBody { file }).await?)
    }

    /// Takes an attachment off before the question is sent.
    pub async fn unattach(&self, api: &Client, id: i64) -> Result<(), Error> {
        Ok(api.copilot_unattach(id).await?)
    }

    /// Uploads a file of the device (a photo, a document) to attach to the
    /// next question; Hearth keeps it in the person's "Copilot uploads"
    /// folder. `mime` is the file's type as the system knows it (empty:
    /// unknown).
    pub async fn upload(
        &self,
        api: &Client,
        file: &std::path::Path,
        name: &str,
        mime: &str,
    ) -> Result<types::ChatAttachment, Error> {
        let len = std::fs::metadata(file).map_err(|e| Error::Internal(format!("{}: {e}", file.display())))?.len();
        let mut req = api.copilot_upload_request(Some(name));
        let mime = if mime.is_empty() { "application/octet-stream" } else { mime };
        req.headers.push(("Content-Type".into(), mime.to_string()));
        let a = api.send_file(&req, file, 0, len).await?;
        if let Some(e) = a.refusal() {
            return Err(e.into());
        }
        Ok(a.decode("attachment")?)
    }

    /// An attached picture's small preview on the device (its longest side
    /// `side` pixels), fetched once.
    pub async fn preview(&self, api: &Client, attachment: i64, side: u32) -> Result<PathBuf, Error> {
        let side = side.clamp(16, 1024);
        let path = self.file(&format!("previews/{attachment}-{side}"))?;
        if !path.exists() {
            self.fetch(api, &api.copilot_attachment_preview_request(attachment, Some(side as i64), None), &path)
                .await?;
        }
        Ok(path)
    }

    /// Saves an answer (run `run` of chat `chat`) with its sources to the
    /// top of Files as `format`: `md`, `pdf`, `docx`, `pptx` or `xlsx`.
    pub async fn save_answer(&self, api: &Client, chat: i64, run: i64, format: &str) -> Result<made::Saved, Error> {
        let body = types::SaveAs { format: format.to_string(), ..Default::default() };
        let s = api.copilot_answer_save(chat, run, &body).await?;
        Ok(made::Saved { id: s.id, path: s.path })
    }

    /// A page's HTML (make_page, edit_page), from the device when kept:
    /// a page's key names one version for good, so it is fetched once.
    pub async fn page(&self, api: &Client, key: &str) -> Result<String, Error> {
        let path = self.file(&format!("pages/{}.html", safe(key)))?;
        if !path.exists() {
            self.fetch(api, &api.copilot_page_request(key, None), &path).await?;
        }
        std::fs::read_to_string(&path).map_err(|e| Error::Internal(format!("page: {e}")))
    }

    /// A picture's file on the device (a figure in its light or dark
    /// version), fetched once.
    pub async fn picture(&self, api: &Client, key: &str, dark: bool) -> Result<PathBuf, Error> {
        let theme = if dark { "dark" } else { "light" };
        let path = self.file(&format!("pictures/{}-{theme}", safe(key)))?;
        if !path.exists() {
            self.fetch(api, &api.copilot_picture_request(key, Some(theme), None), &path).await?;
        }
        Ok(path)
    }

    /// A file in the Copilot's folder, its folder made.
    pub(crate) fn file(&self, name: &str) -> Result<PathBuf, Error> {
        let p = self.dir.join(name);
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).map_err(|e| Error::Internal(format!("{}: {e}", d.display())))?;
        }
        Ok(p)
    }

    /// Fetches into `path` through a file beside it, so a cut download is
    /// never taken for the whole.
    pub(crate) async fn fetch(
        &self,
        api: &Client,
        req: &hearth_core_api::RawRequest,
        path: &std::path::Path,
    ) -> Result<(), Error> {
        let part = path.with_extension("part");
        let a = api.fetch_to(req, &part).await?;
        if let Some(e) = a.refusal() {
            let _ = std::fs::remove_file(&part);
            return Err(e.into());
        }
        std::fs::rename(&part, path).map_err(|e| Error::Internal(format!("{}: {e}", path.display())))
    }

    /// Marks run `id` as this device's own (its stream named it).
    pub(crate) fn own(&self, id: i64) {
        self.mine.lock().unwrap_or_else(|e| e.into_inner()).insert(id);
    }

    /// Whether this device streamed run `id`.
    pub(crate) fn is_own(&self, id: i64) -> bool {
        self.mine.lock().unwrap_or_else(|e| e.into_inner()).contains(&id)
    }

    pub(crate) fn store(&self) -> &Arc<Store> {
        &self.store
    }
}

/// A key as a file name (keys are letters, digits, `-` and `_` already;
/// anything else is dropped so a key can never leave the folder).
pub(crate) fn safe(key: &str) -> String {
    key.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect()
}

/// A fresh window with the turns kept before it: the device's turns up to
/// the first one the window also has (Hearth's copy of that one and after
/// wins: it carries the new answers). With no turn in common the window
/// alone.
fn with_kept(old: &Thread, fresh: Thread) -> Thread {
    let keys: std::collections::HashSet<i64> = fresh.turns.iter().map(|t| t.key).collect();
    match old.turns.iter().position(|t| keys.contains(&t.key)) {
        Some(at) if at > 0 => {
            let mut turns = old.turns[..at].to_vec();
            turns.extend(fresh.turns);
            Thread { turns, more: old.more, sources: turn::merge_sources(&old.sources, &fresh.sources), ..fresh }
        }
        _ => fresh,
    }
}

/// A chat's list fields from a whole chat.
fn info_of(c: &types::Chat) -> types::ChatInfo {
    types::ChatInfo {
        id: c.id,
        title: c.title.clone(),
        pinned: c.pinned,
        archived: c.archived,
        created_at: c.created_at.clone(),
        updated_at: c.updated_at.clone(),
        folder: c.folder,
        share: c.share.clone(),
        ..Default::default()
    }
}

/// A chat's row for the list.
pub(crate) fn row_of(c: &types::ChatInfo) -> CopilotChatRow {
    CopilotChatRow {
        id: c.id,
        title: c.title.clone(),
        pinned: c.pinned,
        created: millis(&c.created_at),
        updated: millis(&c.updated_at),
        folder: c.folder.unwrap_or(0),
        share: c.share.clone().unwrap_or_default(),
    }
}

/// The settings and models as kept.
fn prefs_of(s: &types::CopilotSettings, m: &types::CopilotModelsOutputBody) -> Prefs {
    let mine = if s.model == "instance" || s.model.is_empty() { s.default_model.clone() } else { s.model.clone() };
    let models = if m.info.is_empty() {
        m.models.iter().map(|n| (n.clone(), false)).collect()
    } else {
        m.info.iter().map(|i| (i.name.clone(), i.vision)).collect()
    };
    Prefs {
        available: s.available,
        steps: s.steps.clone(),
        mine,
        models,
        images: !s.default_image_model.is_empty(),
        pictures: s.make_pictures,
    }
}

/// RFC 3339 to Unix milliseconds; 0 for a time Hearth did not send.
pub(crate) fn millis(s: &str) -> i64 {
    time::OffsetDateTime::parse(s, &time::format_description::well_known::Rfc3339)
        .map(|t| (t.unix_timestamp_nanos() / 1_000_000) as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests;
