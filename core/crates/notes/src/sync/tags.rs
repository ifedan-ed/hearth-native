//! Every tag with its pages, brought from Hearth, and a tag renamed
//! wherever it is. A page's own tags are the session's
//! ([`crate::PageSession::tags`]); what is a tag is [`crate::tags`]'.

use super::Notes;
use crate::Error;
use crate::tags::{clean, same, send, under};
use hearth_core_api::{Client, Error as ApiError, types};
use hearth_core_store::NoteTag;

/// The most pages Hearth answers to one search.
const PAGES_MAX: i64 = 50;

/// What renaming a tag did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagRenamed {
    /// The new name as Hearth wrote it.
    pub tag: String,
    /// The pages changed.
    pub changed: i64,
    /// The pages that keep the old name.
    pub skipped: i64,
}

impl Notes {
    /// Every tag with its number of pages, as last known on the device.
    pub fn tags(&self) -> Result<Vec<NoteTag>, Error> {
        Ok(self.store.note_tag_list()?)
    }

    /// The other tag `to` already names, which renaming `from` would join.
    pub fn tag_joined(&self, from: &str, to: &str) -> Result<Option<NoteTag>, Error> {
        let Some(to) = clean(to).ok().filter(|t| !same(t, from)) else { return Ok(None) };
        Ok(self.tags()?.into_iter().find(|t| same(&t.tag, &to)))
    }

    /// Reads the tags from Hearth, and again the pages of those opened on
    /// this device whose number is another now. A Hearth from before tags
    /// has none.
    pub(super) async fn load_tags(&self, api: &Client) -> Result<(), Error> {
        let tags = match api.notes_tags().await {
            Ok(r) => r.tags,
            Err(ApiError::Api { status: 404, .. }) => Vec::new(),
            Err(e) => return Err(e.into()),
        };
        let tags: Vec<NoteTag> = tags.into_iter().map(|t| NoteTag { tag: t.tag, count: t.count }).collect();
        self.store.put_note_tag_list(&tags)?;
        for tag in self.store.stale_note_tags()? {
            self.fetch_tag(api, &tag).await?;
        }
        self.sink.list_changed();
        Ok(())
    }

    /// Brings all the pages of a tag from Hearth
    /// ([`hearth_core_store::NoteScope::Tag`] lists them). A page the
    /// device has not listed yet has the notebooks read again.
    pub async fn load_tag(&self, api: &Client, tag: &str) -> Result<(), Error> {
        for id in self.fetch_tag(api, tag).await? {
            if self.store.note_page(&id)?.is_none() {
                return self.refresh(api).await;
            }
        }
        self.sink.list_changed();
        Ok(())
    }

    /// Hearth's pages of a tag into the store. Answers their ids.
    async fn fetch_tag(&self, api: &Client, tag: &str) -> Result<Vec<String>, Error> {
        let asked = format!("tag:{tag}");
        let mut ids = Vec::new();
        let mut cursor: Option<String> = None;
        loop {
            let r = api.notes_search(Some(&asked), Some(PAGES_MAX), cursor.as_deref()).await?;
            ids.extend(r.pages.into_iter().map(|p| p.id));
            cursor = r.next.filter(|n| !n.is_empty());
            if cursor.is_none() {
                break;
            }
        }
        self.store.put_note_tag_pages(tag, &ids)?;
        Ok(ids)
    }

    /// Renames a tag, and those under it, on every page the person may
    /// change; a name in use makes the two one tag. What waits here is sent
    /// first, so that no page keeps the old name for being late. Needs
    /// Hearth.
    pub async fn rename_tag(&self, api: &Client, from: &str, to: &str) -> Result<TagRenamed, Error> {
        let to = clean(to)?;
        self.send_pending(api).await?;
        let r = api.notes_tag_rename(&types::NTagRenameInputBody { from: from.into(), to }).await?;
        for page in self.store.tagged_note_pages()? {
            if self.store.note_body(&page)?.is_none_or(|b| b.can_edit) {
                self.rename_own(&page, from, &r.tag)?;
            }
        }
        self.load_tags(api).await?;
        self.fetch_tag(api, &r.tag).await?;
        self.sink.list_changed();
        Ok(TagRenamed { tag: r.tag, changed: r.changed, skipped: r.skipped })
    }

    /// A page's own list with `from`, and the tags under it, named `to`.
    fn rename_own(&self, page: &str, from: &str, to: &str) -> Result<(), Error> {
        let mut own: Vec<String> = Vec::new();
        for t in self.store.note_tags(page)? {
            let t = under(&t, from).map_or_else(|| t.clone(), |rest| format!("{to}{rest}"));
            if !own.iter().any(|o| same(o, &t)) {
                own.push(t);
            }
        }
        Ok(self.store.set_note_tags(page, &own)?)
    }

    /// Sends the tags put on or taken off a page (the app calls it after
    /// each, not waiting for it). Hearth out of reach: they wait in the
    /// outbox. One refused is taken back, and the error answered.
    pub async fn send_tags(&self, api: &Client, page: &str) -> Result<(), Error> {
        let sent = send(&self.store, api, page).await;
        self.sink.list_changed();
        sent
    }
}
