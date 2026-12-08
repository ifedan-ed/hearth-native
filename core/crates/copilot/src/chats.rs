//! The chats' history as the web's (History.tsx, HistoryDialogs.tsx):
//! each chat renamed, pinned, moved to a folder, archived, shared by link
//! or deleted; chat folders, each of which may be a project (instructions
//! and files every chat in it is given); the search through the person's
//! own questions and answers; the archive; a chat someone shared, read
//! only; and which version of a question or which answer a chat shows.
//!
//! The device keeps what it draws without Hearth (the chats with their
//! folder and link, the folders); searches and the archive are asked of
//! Hearth each time, as they are rare and must be whole.

use crate::turn::{self, Thread};
use crate::{Copilot, Error, FIRST, LISTED, row_of};
use hearth_core_api::Client;
use hearth_core_api::types::{self, ChatFolder, ChatInfo};
use hearth_core_store::CopilotChatRow;
use serde::{Deserialize, Serialize};

/// The device's setting holding the folders (the store's settings table).
const FOLDERS: &str = "copilot.folders";

/// A change to a chat (the fields left none stay as they are).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Change {
    /// A new title.
    pub title: Option<String>,
    /// Pinned or not.
    pub pinned: Option<bool>,
    /// The folder to put it in (0: out of any folder).
    pub folder: Option<i64>,
    /// Archived or not.
    pub archived: Option<bool>,
}

/// A chat folder; a project when it has instructions or files.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Folder {
    /// Hearth's id.
    pub id: i64,
    /// Its name.
    pub name: String,
    /// The project's instructions (empty: none).
    pub instructions: String,
    /// The project's files: id, name and path in Files.
    pub files: Vec<(i64, String, String)>,
}

fn folder_of(f: &ChatFolder) -> Folder {
    Folder {
        id: f.id,
        name: f.name.clone(),
        instructions: f.instructions.clone().unwrap_or_default(),
        files: f.files.iter().flatten().map(|p| (p.id, p.name.clone(), p.path.clone())).collect(),
    }
}

/// A chat a search found, with the words around what matched (Hearth
/// marks them `<<like this>>`).
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    /// The chat.
    pub chat: CopilotChatRow,
    /// The words around the match (may be empty: the title matched).
    pub snippet: String,
}

/// Which version of a question, or which of its answers, a chat shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Show {
    /// This version of a question (its message id).
    Version(i64),
    /// This answer (its run).
    Answer(i64),
}

impl Copilot {
    /// Renames, pins, moves or archives a chat on Hearth, and keeps it so
    /// (an archived chat leaves the list).
    pub async fn change(&self, api: &Client, id: i64, c: Change) -> Result<CopilotChatRow, Error> {
        let body = types::CopilotPatchInputBody {
            title: c.title.filter(|t| !t.trim().is_empty()).map(|t| t.trim().to_string()),
            pinned: c.pinned,
            folder: c.folder,
            archived: c.archived,
        };
        let info = api.copilot_chat_change(id, &body).await?;
        self.listed(&info)
    }

    /// Shares a chat by link (anyone signed in to this Hearth may read
    /// it) or stops sharing it; the row carries the link's token.
    pub async fn share(&self, api: &Client, id: i64, on: bool) -> Result<CopilotChatRow, Error> {
        let info = api.copilot_chat_share(id, &types::CopilotShareInputBody { on }).await?;
        self.listed(&info)
    }

    /// A chat as Hearth answered a change: kept in the list, or taken out
    /// of it when archived (its turns stay until the list is read again).
    fn listed(&self, info: &ChatInfo) -> Result<CopilotChatRow, Error> {
        let row = row_of(info);
        if info.archived {
            self.store().copilot_remove_chat(info.id)?;
        } else {
            self.store().copilot_put_chat(&row)?;
        }
        Ok(row)
    }

    /// The chats whose title, questions or answers hold `words` (the
    /// archive's instead when `archived`), from Hearth.
    pub async fn search(&self, api: &Client, words: &str, archived: bool) -> Result<Vec<Found>, Error> {
        let q = words.trim();
        let list = api
            .copilot_chats(Some(q).filter(|q| !q.is_empty()), None, None, Some(archived), None, Some(LISTED))
            .await?;
        Ok(list
            .chats
            .iter()
            .map(|c| Found {
                chat: row_of(c),
                snippet: c.r#match.as_ref().and_then(|m| m.snippet.clone()).unwrap_or_default(),
            })
            .collect())
    }

    /// The folders as last read (none before any).
    pub fn folders(&self) -> Result<Vec<Folder>, Error> {
        Ok(self.store().setting(FOLDERS)?.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default())
    }

    fn keep_folders(&self, f: &[Folder]) -> Result<(), Error> {
        let s = serde_json::to_string(f).map_err(|e| Error::Internal(format!("folders: {e}")))?;
        Ok(self.store().set_setting(FOLDERS, &s)?)
    }

    /// The folders from Hearth, in Hearth's order, kept.
    pub async fn refresh_folders(&self, api: &Client) -> Result<Vec<Folder>, Error> {
        let f: Vec<Folder> = api.copilot_folders().await?.folders.iter().map(folder_of).collect();
        self.keep_folders(&f)?;
        Ok(f)
    }

    /// Makes a folder at the top.
    pub async fn add_folder(&self, api: &Client, name: &str) -> Result<Vec<Folder>, Error> {
        api.copilot_folder_create(&types::CopilotFolderCreateInputBody { name: name.trim().to_string(), parent: None })
            .await?;
        self.refresh_folders(api).await
    }

    /// Renames a folder.
    pub async fn rename_folder(&self, api: &Client, id: i64, name: &str) -> Result<Vec<Folder>, Error> {
        let body = types::CopilotFolderChangeInputBody { name: Some(name.trim().to_string()), ..Default::default() };
        api.copilot_folder_change(id, &body).await?;
        self.refresh_folders(api).await
    }

    /// Deletes a folder; its chats stay, in no folder.
    pub async fn remove_folder(&self, api: &Client, id: i64) -> Result<Vec<Folder>, Error> {
        api.copilot_folder_delete(id).await?;
        let rows: Vec<CopilotChatRow> = self.store().copilot_chats(i64::MAX, 0)?;
        for r in rows.into_iter().filter(|r| r.folder == id) {
            self.store().copilot_put_chat(&CopilotChatRow { folder: 0, ..r })?;
        }
        self.refresh_folders(api).await
    }

    /// Makes a folder a project, or changes one: instructions every chat
    /// in it is given, and files (ids of Files) the Copilot reads when a
    /// question needs them. Emptied of both, it is a plain folder again.
    pub async fn set_project(
        &self,
        api: &Client,
        id: i64,
        instructions: &str,
        files: Vec<i64>,
    ) -> Result<Vec<Folder>, Error> {
        let body = types::CopilotFolderProjectInputBody { instructions: instructions.trim().to_string(), files };
        api.copilot_folder_project(id, &body).await?;
        self.refresh_folders(api).await
    }

    /// Shows another version of a question or another answer: Hearth keeps
    /// the choice and the branch below follows it. The chat's newest turns
    /// on that branch replace the ones kept.
    pub async fn show(&self, api: &Client, id: i64, to: Show) -> Result<Thread, Error> {
        let body = match to {
            Show::Version(message) => types::CopilotBranchInputBody { message: Some(message), run: None },
            Show::Answer(run) => types::CopilotBranchInputBody { message: None, run: Some(run) },
        };
        let c = api.copilot_chat_branch(id, Some(FIRST), None, &body).await?;
        let t = turn::from_chat(&c);
        self.keep(&t)?;
        Ok(t)
    }

    /// A chat someone shared by link (its token), read only: its newest
    /// turns and whose it is. Never kept: it is another person's.
    pub async fn shared(&self, api: &Client, token: &str) -> Result<(Thread, String), Error> {
        let c = api.copilot_shared(token, Some(FIRST), None).await?;
        Ok((turn::from_chat(&c), c.owner.clone().unwrap_or_default()))
    }

    /// The turns of a shared chat above `before` (a question's id).
    pub async fn shared_older(&self, api: &Client, token: &str, t: &Thread) -> Result<Thread, Error> {
        let Some(first) = t.turns.first().filter(|_| t.more) else { return Ok(t.clone()) };
        let c = api.copilot_shared(token, Some(crate::OLDER), Some(first.key)).await?;
        Ok(turn::with_older(t, &c))
    }
}
