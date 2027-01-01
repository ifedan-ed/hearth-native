//! A chat's details (the web's Chat details panel): its members, adding
//! people to a group and taking them out, its name and description, its
//! picture, and the photos, files and voice messages sent in it.
//!
//! Adding someone who has Talk keys to an Encrypted group hands them
//! every key generation so far, wrapped for them here (Hearth refuses the
//! add otherwise), so they read the history as the web's addMembers does.
//! The media list is Hearth's page of the chat's messages with files,
//! opened like any page; its messages are held in memory (never in the
//! store, whose lines page the chat), so a file of one older than the
//! pages held still opens (`Talk::attachment`).

use crate::sync::row_of;
use crate::view::Message;
use crate::{Error, Result, Talk, b64, unb64};
use hearth_core_api::{RawRequest, types};
use std::path::Path;

/// A member of a chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    /// Hearth's user id.
    pub user_id: i64,
    /// The name to show.
    pub name: String,
    /// The username.
    pub username: String,
    /// The chat's owner (may take people out).
    pub owner: bool,
    /// Waiting for the chat's keys from a member's device.
    pub pending: bool,
    /// A guest account.
    pub guest: bool,
}

/// Which of a chat's media to list (Hearth's kinds).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    /// Photos and videos.
    Media,
    /// Files.
    File,
    /// Voice messages.
    Voice,
}

impl MediaKind {
    fn name(self) -> &'static str {
        match self {
            MediaKind::Media => "media",
            MediaKind::File => "file",
            MediaKind::Voice => "voice",
        }
    }
}

/// How many of a chat's media one page asks for.
const MEDIA_PAGE: i64 = 60;

impl Talk {
    /// The chat's members from Hearth (and their names kept for the chat).
    pub async fn members(&self, room: i64) -> Result<Vec<Member>> {
        let request = self.begin_members(room);
        let d = self.api.talk_room(room).await?;
        self.take_members(room, request, &d.members)?;
        Ok(d.members
            .into_iter()
            .map(|m| Member {
                user_id: m.user,
                name: if m.display_name.is_empty() { m.username.clone() } else { m.display_name },
                username: m.username,
                owner: m.role == "owner",
                pending: m.pending,
                guest: m.guest,
            })
            .collect())
    }

    /// Adds people to a group: those with Talk keys get every generation
    /// so far, wrapped for them, to read its history.
    pub async fn add_members(&self, room: i64, users: &[i64]) -> Result<()> {
        let r = self.store.talk_room(room)?.ok_or(Error::Missing("the chat"))?;
        let ids: Vec<String> = users.iter().map(i64::to_string).collect();
        let keys = if r.standard || r.generation < 1 {
            Vec::new()
        } else {
            self.api.talk_people_keys(Some(&ids.join(","))).await?.keys
        };
        let joiners = users
            .iter()
            .map(|&user| {
                let wraps = match keys.iter().find(|k| k.user == user) {
                    Some(k) => {
                        let public = unb64(&k.public)?;
                        (1..=r.generation)
                            .map(|g| {
                                let w = self.with_ring(|ring| Ok(ring.wrap_for(&public, room as u64, g as u32)?))?;
                                Ok(types::TalkGenWrap { r#gen: g, wrap: b64(&w) })
                            })
                            .collect::<Result<Vec<_>>>()?
                    }
                    None => Vec::new(),
                };
                Ok(types::TalkJoiner { user, wraps: (!wraps.is_empty()).then_some(wraps) })
            })
            .collect::<Result<Vec<_>>>()?;
        self.api.talk_add_members(room, &types::TalkAddInputBody { joiners }).await?;
        self.sync_rooms().await
    }

    /// Takes someone out of a group (its owner may; anyone may leave).
    pub async fn remove_member(&self, room: i64, user: i64) -> Result<()> {
        self.api.talk_remove_member(room, user).await?;
        self.sync_rooms().await
    }

    /// A group's name and description.
    pub async fn set_about(&self, room: i64, name: &str, description: &str) -> Result<()> {
        let body = types::TalkAboutInputBody { name: name.to_string(), description: description.to_string() };
        self.api.talk_about(room, &body).await?;
        self.sync_rooms().await
    }

    /// A group's picture from a file on the device (JPEG or PNG), or none.
    pub async fn set_picture(&self, room: i64, file: Option<&str>, mime: &str) -> Result<()> {
        match file {
            Some(path) => {
                let len = std::fs::metadata(path).map_err(|e| Error::Local(e.to_string()))?.len();
                let mut req: RawRequest = self.api.talk_put_picture_request(room);
                req.headers.push(("Content-Type".into(), mime.to_string()));
                let ans = self.api.send_file(&req, Path::new(path), 0, len).await?;
                if let Some(e) = ans.refusal() {
                    return Err(e.into());
                }
            }
            None => self.api.talk_delete_picture(room).await?,
        }
        self.sync_rooms().await
    }

    /// A page of the chat's photos and videos, files or voice messages,
    /// newest first, before `before_seq` (None: the newest).
    pub async fn media(&self, room: i64, kind: MediaKind, before_seq: Option<i64>) -> Result<Vec<Message>> {
        let page = self.api.talk_media_page(room, Some(kind.name()), before_seq, Some(MEDIA_PAGE)).await?;
        self.take_signers(&page.signers)?;
        let rows: Vec<_> = page.messages.iter().map(row_of).collect();
        self.hold(&rows);
        let ctx = self.page_context(room)?;
        self.rows_view(room, &rows, &ctx)
    }

    /// The messages in the chat, among those held on the device, whose
    /// words contain `query` (any case), newest first (the web's Find in
    /// chat, which searches the messages loaded).
    pub fn find(&self, room: i64, query: &str) -> Result<Vec<Message>> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return Ok(Vec::new());
        }
        let ctx = self.page_context(room)?;
        let rows = self.store.talk_lines(room, None, u32::MAX)?;
        Ok(self
            .rows_view(room, &rows, &ctx)?
            .into_iter()
            .filter(|m| m.body != crate::Body::Deleted && m.body.line().to_lowercase().contains(&q))
            .collect())
    }

    /// The Copilot's draft of a reply to the message (a Standard chat the
    /// Copilot is in): the words, for the person to change and send.
    /// Nothing is sent.
    pub async fn draft_reply(&self, room: i64, key: &str) -> Result<String> {
        let seq = self.store.talk_message_by_client(room, key)?.ok_or(Error::Missing("the message"))?.seq;
        let mut stream = self.api.talk_copilot_draft(room, &types::TalkDraftInputBody { seq, hint: None }).await?;
        let mut text = String::new();
        loop {
            let ev = match stream.next().await {
                Ok(ev) => ev,
                // The stream ended: the draft is what came.
                Err(hearth_core_api::Error::Offline) if !text.is_empty() => break,
                Err(e) => return Err(e.into()),
            };
            let Ok(turn) = serde_json::from_str::<types::TurnEvent>(&ev.data) else { continue };
            match turn.r#type.as_str() {
                "text" => text.push_str(turn.text.as_deref().unwrap_or_default()),
                "error" => {
                    return Err(Error::Local(turn.error.unwrap_or_else(|| "Copilot could not answer".into())));
                }
                "done" => break,
                _ => {}
            }
        }
        Ok(text)
    }
}
