//! Lists that are not folders: favourites, recent, shared with one and by
//! one, and a search on Hearth. Each is read from Hearth whole and kept,
//! so it shows offline as it was last seen.

use super::{Error, Files, entry, millis};
use hearth_core_api::Client;
use hearth_core_store::{Entry, ListRow, Sort};

/// The lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum List {
    /// Marked as favourites.
    Favourites,
    /// Changed lately.
    Recent,
    /// What others share with one, newest first.
    SharedWithMe,
    /// What one shares with people.
    SharedByMe,
    /// One's links (public, and sent by mail).
    Links,
    /// The last search on Hearth.
    Search,
}

impl List {
    fn key(self) -> &'static str {
        match self {
            List::Favourites => "favourites",
            List::Recent => "recent",
            List::SharedWithMe => "shared-with-me",
            List::SharedByMe => "shared-by-me",
            List::Links => "links",
            List::Search => "search",
        }
    }
}

impl Files {
    /// How many rows the list has on the device.
    pub fn list_count(&self, list: List) -> Result<u64, Error> {
        Ok(self.store.list_count(list.key())?)
    }

    /// Whether the list was ever read on this device.
    pub fn list_known(&self, list: List) -> Result<bool, Error> {
        Ok(self.store.list_known(list.key())?)
    }

    /// A page of the list, in `sort`'s order (None: Hearth's order).
    pub fn list_page(&self, list: List, sort: Option<&Sort>, offset: u64, limit: u64) -> Result<Vec<ListRow>, Error> {
        Ok(self.store.list_page(list.key(), sort, offset, limit)?)
    }

    /// Reads the list from Hearth (for [`List::Search`], use
    /// [`Files::search_hearth`]). Answers whether it changed.
    pub async fn refresh_list(&self, api: &Client, list: List) -> Result<bool, Error> {
        let rows: Vec<ListRow> = match list {
            List::Favourites => api.favourites().await?.items.iter().map(|i| plain(entry(i))).collect(),
            List::Recent => recent(api.files_recent(Some(100)).await?.items.iter().map(entry)),
            List::SharedWithMe => api
                .shares_with_me()
                .await?
                .shares
                .iter()
                .map(|s| {
                    let path = s.path.clone().unwrap_or_default();
                    // What one's own cache knows of it (favourite, preview).
                    let known = (!path.is_empty()).then(|| self.store.entry(&path).ok().flatten()).flatten();
                    ListRow {
                        entry: Entry {
                            id: s.file_id,
                            parent: if path.is_empty() { String::new() } else { hearth_core_store::parent_of(&path) },
                            path,
                            name: s.name.clone(),
                            is_dir: s.is_dir,
                            size: s.size,
                            mtime_ms: millis(&s.mtime),
                            etag: known.as_ref().map(|k| k.etag.clone()).unwrap_or_default(),
                            mime: s.mime.clone(),
                            favourite: known.as_ref().is_some_and(|k| k.favourite),
                            shared: "people".into(),
                            has_preview: known.as_ref().is_some_and(|k| k.has_preview),
                            perms: known.as_ref().map(|k| k.perms).unwrap_or(1),
                        },
                        owner: s.owner_name.clone(),
                        role: s.role.clone(),
                        share_id: s.share_id,
                        at_ms: millis(&s.shared_at),
                    }
                })
                .collect(),
            List::SharedByMe | List::Links => {
                let all = api.shares_mine().await?.shares;
                let links = list == List::Links;
                all.iter()
                    .filter(|s| matches!(s.r#type.as_str(), "link" | "email") == links)
                    .map(|s| {
                        let path = s.path.clone().unwrap_or_default();
                        let known = (!path.is_empty()).then(|| self.store.entry(&path).ok().flatten()).flatten();
                        ListRow {
                            entry: Entry {
                                id: s.file_id,
                                parent: if path.is_empty() {
                                    String::new()
                                } else {
                                    hearth_core_store::parent_of(&path)
                                },
                                path,
                                name: s.name.clone(),
                                is_dir: s.is_dir,
                                size: known.as_ref().map(|k| k.size).unwrap_or(0),
                                mtime_ms: known.as_ref().map(|k| k.mtime_ms).unwrap_or(0),
                                etag: known.as_ref().map(|k| k.etag.clone()).unwrap_or_default(),
                                mime: known.as_ref().map(|k| k.mime.clone()).unwrap_or_default(),
                                favourite: known.as_ref().is_some_and(|k| k.favourite),
                                shared: if links { "public".into() } else { "people".into() },
                                has_preview: known.as_ref().is_some_and(|k| k.has_preview),
                                perms: known.as_ref().map(|k| k.perms).unwrap_or(31),
                            },
                            owner: if s.r#type == "link" { s.label.clone() } else { s.with_name.clone() },
                            role: super::role_of(s.r#type.as_str(), s.permissions, s.is_dir).name().into(),
                            share_id: s.id,
                            at_ms: millis(&s.created_at),
                        }
                    })
                    .collect()
            }
            List::Search => return Ok(false),
        };
        Ok(self.store.replace_list(list.key(), &rows)?)
    }

    /// Finds files and folders by name on Hearth; the answer is the
    /// [`List::Search`] list.
    pub async fn search_hearth(&self, api: &Client, q: &str) -> Result<bool, Error> {
        let items = api.files_search(Some(q), Some(100), None).await?.items;
        let rows: Vec<ListRow> = items.iter().map(|i| plain(entry(i))).collect();
        Ok(self.store.replace_list(List::Search.key(), &rows)?)
    }
}

fn plain(entry: Entry) -> ListRow {
    let at_ms = entry.mtime_ms;
    ListRow { entry, owner: String::new(), role: String::new(), share_id: 0, at_ms }
}

/// Whether `path` is one of Notes' own bookkeeping files: a notebook's
/// settings (`/Notebooks/<notebook>/_notebook.json`) or what its pages
/// hold (`.../_resources/...`). The pages themselves are a person's
/// files (Markdown in their Files) and are not.
fn notes_bookkeeping(path: &str) -> bool {
    let Some(inside) = path.strip_prefix("/Notebooks/") else { return false };
    inside.split('/').any(|part| part == "_notebook.json" || part == "_resources")
}

/// Recent's rows, less Notes' own bookkeeping: saving a notebook's order
/// or adding a picture to a note is not a file a person worked on, and it
/// led Home's Recent ("_notebook.json").
fn recent(entries: impl Iterator<Item = Entry>) -> Vec<ListRow> {
    entries.filter(|e| !notes_bookkeeping(&e.path)).map(plain).collect()
}

#[cfg(test)]
mod bookkeeping_tests {
    use super::notes_bookkeeping;

    /// Recent leaves out a notebook's settings and its pages' resources,
    /// and nothing else: not a page, not a file of that name elsewhere.
    #[test]
    fn recent_leaves_out_notes_bookkeeping() {
        assert!(notes_bookkeeping("/Notebooks/Work/_notebook.json"));
        assert!(notes_bookkeeping("/Notebooks/Work/_resources/ab12.png"));
        assert!(notes_bookkeeping("/Notebooks/Work/Meetings/_resources/ink.svg"));
        assert!(!notes_bookkeeping("/Notebooks/Work/Meetings/Standup.md"));
        assert!(!notes_bookkeeping("/Documents/_notebook.json"));
        assert!(!notes_bookkeeping("/Notebooks.txt"));
    }
}
