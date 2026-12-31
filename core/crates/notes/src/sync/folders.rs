//! Notebooks and sections made, renamed, moved and deleted on the device,
//! as Hearth's web offers them in its Notes sidebar (and moved by
//! Hearth's `after`, which the web's API takes).
//!
//! Each change is made in the store at once (the lists show it, offline
//! too) and queued in the Notes outbox with the pages' changes, so every
//! change reaches Hearth in the order it was made; the queue is then sent
//! straight away. A notebook or section made while Hearth cannot be
//! reached has a negative placeholder id until Hearth makes it; then, in
//! one store transaction, its rows, the pages in it and the queued
//! changes that name it take Hearth's id, and the app is told
//! ([`crate::NotesSink::folder_made`]). Pages made in it wait for it
//! (session.rs). A change Hearth refuses while the person waits comes
//! back as Hearth's error and the device's tree is read again from
//! Hearth, so it never shows what Hearth did not do.

use super::{Change, DAYS_SECTION, DIARY, Notes};
use crate::Error;
use hearth_core_api::{Client, Error as ApiError, types};
use hearth_core_store::{NoteBook, NoteOut, NoteSection};

/// The section Hearth makes in every new notebook (Hearth's
/// notes.FirstSection); the device makes its placeholder alongside.
pub const FIRST_SECTION: &str = "General";

/// The folder in each notebook that holds its pages' files: never a
/// notebook's or section's name (Hearth's notes.resourceDir).
const RESOURCES: &str = "_resources";

/// The longest name Hearth keeps, in characters (longer ones are cut).
const NAME_MAX: usize = 120;

/// The outbox's kinds for folders. The queued change's `page` holds the
/// folder's id.
pub(super) const NOTEBOOK_NEW: &str = "notebook-new";
pub(super) const NOTEBOOK_CHANGE: &str = "notebook-change";
pub(super) const NOTEBOOK_DELETE: &str = "notebook-delete";
pub(super) const SECTION_NEW: &str = "section-new";
pub(super) const SECTION_CHANGE: &str = "section-change";
pub(super) const SECTION_DELETE: &str = "section-delete";

/// A notebook or a section.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Folder {
    /// A notebook.
    Notebook,
    /// A section of a notebook.
    Section,
}

/// A queued folder change's argument (only the fields its kind uses).
#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct FolderArg {
    /// Made: its name. Changed: its new name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    /// A section made: its notebook.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    book: Option<i64>,
    /// Moved: put just after this sibling; 0 puts it first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    after: Option<i64>,
    /// A notebook made: the placeholder of its first section.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    first: Option<i64>,
    /// A notebook made: a diary.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    diary: bool,
}

/// A notebook's or section's name as Hearth makes it a folder's (Hearth's
/// notes.cleanName): slashes and control characters become spaces, runs of
/// spaces one, cut to 120 characters; empty, dot-led and Notes' own
/// resource folder's name are refused.
pub fn clean_name(name: &str) -> Result<String, Error> {
    let spaced: String = name.chars().map(|c| if matches!(c, '/' | '\\') || c < ' ' { ' ' } else { c }).collect();
    let joined = spaced.split_whitespace().collect::<Vec<_>>().join(" ");
    let cut: String = joined.chars().take(NAME_MAX).collect();
    let cut = cut.trim_end().to_string();
    if cut.is_empty() || cut.starts_with('.') || cut == RESOURCES {
        return Err(Error::BadName);
    }
    Ok(cut)
}

impl Notes {
    /// Makes a notebook or a diary (with Hearth's first section). Answers
    /// its id: Hearth's, or a placeholder while Hearth cannot be reached.
    pub async fn create_notebook(&self, api: &Client, name: &str, diary: bool) -> Result<i64, Error> {
        let name = clean_name(name)?;
        let (mut books, mut sections) = self.tree()?;
        if books.iter().any(|b| !b.shared && b.name == name) {
            return Err(Error::Exists);
        }
        let id = self.store.new_note_folder_id()?;
        let first = id - 1;
        books.push(NoteBook {
            id,
            name: name.clone(),
            color: String::new(),
            path: String::new(),
            shared: false,
            owner: String::new(),
            can_edit: true,
            default: false,
            diary,
        });
        sections.push(NoteSection {
            id: first,
            book: id,
            name: if diary { DAYS_SECTION } else { FIRST_SECTION }.into(),
            color: String::new(),
            default: false,
        });
        self.store.put_note_tree(&books, &sections)?;
        let arg = FolderArg { name: Some(name), first: Some(first), diary, ..FolderArg::default() };
        self.queue(api, NOTEBOOK_NEW, id, &arg).await?;
        Ok(self.id_of(id))
    }

    /// Makes a section at the end of a notebook. Answers its id (as
    /// [`Notes::create_notebook`]).
    pub async fn create_section(&self, api: &Client, book: i64, name: &str) -> Result<i64, Error> {
        let name = clean_name(name)?;
        let (books, mut sections) = self.tree()?;
        let nb = books.iter().find(|b| b.id == book).ok_or(Error::NotFound)?;
        if !nb.can_edit {
            return Err(Error::ReadOnly);
        }
        if nb.diary {
            return Err(Error::IntoDiary);
        }
        if sections.iter().any(|s| s.book == book && s.name == name) {
            return Err(Error::Exists);
        }
        let id = self.store.new_note_folder_id()?;
        let at = sections.iter().rposition(|s| s.book == book).map_or(sections.len(), |i| i + 1);
        sections.insert(at, NoteSection { id, book, name: name.clone(), color: String::new(), default: false });
        self.store.put_note_tree(&books, &sections)?;
        let arg = FolderArg { name: Some(name), book: Some(book), ..FolderArg::default() };
        self.queue(api, SECTION_NEW, id, &arg).await?;
        Ok(self.id_of(id))
    }

    /// Renames a notebook of one's own or a section one may change.
    pub async fn rename_folder(&self, api: &Client, kind: Folder, id: i64, name: &str) -> Result<(), Error> {
        let name = clean_name(name)?;
        let (mut books, mut sections) = self.tree()?;
        match kind {
            Folder::Notebook => {
                let nb = books.iter().find(|b| b.id == id).ok_or(Error::NotFound)?;
                if nb.shared || !nb.can_edit {
                    return Err(Error::ReadOnly);
                }
                if nb.name == name {
                    return Ok(());
                }
                if books.iter().any(|b| b.id != id && !b.shared && b.name == name) {
                    return Err(Error::Exists);
                }
                books.iter_mut().filter(|b| b.id == id).for_each(|b| b.name = name.clone());
            }
            Folder::Section => {
                let s = sections.iter().find(|s| s.id == id).ok_or(Error::NotFound)?;
                self.editable(&books, s.book)?;
                if s.name == name {
                    return Ok(());
                }
                let book = s.book;
                if sections.iter().any(|o| o.id != id && o.book == book && o.name == name) {
                    return Err(Error::Exists);
                }
                sections.iter_mut().filter(|s| s.id == id).for_each(|s| s.name = name.clone());
            }
        }
        self.store.put_note_tree(&books, &sections)?;
        let arg = FolderArg { name: Some(name), ..FolderArg::default() };
        self.queue(api, change_kind(kind), id, &arg).await
    }

    /// Moves a notebook among one's own notebooks, or a section within its
    /// notebook: just after `after` (a sibling's id), or first with 0.
    pub async fn move_folder(&self, api: &Client, kind: Folder, id: i64, after: i64) -> Result<(), Error> {
        let (mut books, mut sections) = self.tree()?;
        match kind {
            Folder::Notebook => {
                let nb = books.iter().find(|b| b.id == id).ok_or(Error::NotFound)?;
                if nb.shared || !nb.can_edit {
                    return Err(Error::ReadOnly);
                }
                place_after(&mut books, |b| b.id, id, after, |_| true)?;
            }
            Folder::Section => {
                let book = sections.iter().find(|s| s.id == id).ok_or(Error::NotFound)?.book;
                self.editable(&books, book)?;
                place_after(&mut sections, |s| s.id, id, after, |s| s.book == book)?;
            }
        }
        self.store.put_note_tree(&books, &sections)?;
        let arg = FolderArg { after: Some(after), ..FolderArg::default() };
        self.queue(api, change_kind(kind), id, &arg).await
    }

    /// Deletes a notebook or section with its pages (to Hearth's trash);
    /// a notebook shared with the person is left instead, as the web does.
    pub async fn delete_folder(&self, api: &Client, kind: Folder, id: i64) -> Result<(), Error> {
        let (mut books, mut sections) = self.tree()?;
        let gone: Vec<i64> = match kind {
            Folder::Notebook => {
                books.iter().find(|b| b.id == id).ok_or(Error::NotFound)?;
                books.retain(|b| b.id != id);
                sections.iter().filter(|s| s.book == id).map(|s| s.id).collect()
            }
            Folder::Section => {
                let book = sections.iter().find(|s| s.id == id).ok_or(Error::NotFound)?.book;
                self.editable(&books, book)?;
                vec![id]
            }
        };
        sections.retain(|s| !gone.contains(&s.id));
        self.store.remove_note_pages_in(&gone)?;
        self.store.put_note_tree(&books, &sections)?;
        let kind = match kind {
            Folder::Notebook => NOTEBOOK_DELETE,
            Folder::Section => SECTION_DELETE,
        };
        self.queue(api, kind, id, &FolderArg::default()).await
    }

    /// Refuses a change to a section of a notebook the person may only
    /// read.
    fn editable(&self, books: &[NoteBook], book: i64) -> Result<(), Error> {
        match books.iter().find(|b| b.id == book) {
            Some(b) if b.can_edit => Ok(()),
            Some(_) => Err(Error::ReadOnly),
            None => Err(Error::NotFound),
        }
    }

    /// Queues a folder change made on the device and sends the queue now.
    /// Hearth's refusal of this change comes back as its error, with the
    /// tree read again from Hearth; offline, it waits in the queue.
    async fn queue(&self, api: &Client, kind: &str, id: i64, arg: &FolderArg) -> Result<(), Error> {
        let arg = serde_json::to_string(arg).map_err(|e| Error::Internal(e.to_string()))?;
        if kind.ends_with("-new") {
            // A placeholder's id is used again once Hearth made its folder.
            self.made.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
        }
        let n = self.store.push_note_out(&id.to_string(), kind, &arg)?;
        self.sink.list_changed();
        let mut sent = self.send_queue(api).await?;
        if let Some(i) = sent.refused.iter().position(|(m, _)| *m == n) {
            let (_, e) = sent.refused.swap_remove(i);
            self.store.remove_note_out(n)?;
            if sent.waits.is_none() {
                match self.load_tree(api).await {
                    Ok(_) | Err(Error::Api(ApiError::Offline)) => {}
                    Err(e) => return Err(e),
                }
            }
            return Err(Error::Api(e));
        }
        Ok(())
    }

    /// A folder's id now: Hearth's when it made it, whichever pass sent it.
    fn id_of(&self, id: i64) -> i64 {
        self.made.lock().unwrap_or_else(|e| e.into_inner()).get(&id).copied().unwrap_or(id)
    }

    /// Sends one queued folder change. A notebook or section made answers
    /// Hearth's ids.
    pub(super) async fn send_folder(&self, api: &Client, o: &NoteOut) -> Result<(), Error> {
        let id: i64 = o.page.parse().map_err(|_| Error::Internal(format!("folder id {}", o.page)))?;
        let a: FolderArg = serde_json::from_str(&o.arg).map_err(|e| Error::Internal(e.to_string()))?;
        let style = || types::NoteStyle { name: a.name.clone(), after: a.after, color: None };
        match o.kind.as_str() {
            NOTEBOOK_NEW => {
                let nb = self.make_notebook(api, a.name.clone().unwrap_or_default(), a.diary).await?;
                let mut made = vec![(id, nb.id)];
                if let (Some(first), Some(s)) = (a.first, nb.sections.first()) {
                    made.push((first, s.id));
                }
                return self.made(o.n, &made, Some((nb.id, &nb.path)));
            }
            SECTION_NEW => {
                let book = a.book.ok_or_else(|| Error::Internal("a section without its notebook".into()))?;
                let name = a.name.clone().unwrap_or_default();
                let s = api.notes_section_create(book, &types::NSectionCreateInputBody { name }).await?;
                return self.made(o.n, &[(id, s.id)], None);
            }
            NOTEBOOK_CHANGE => api.notes_notebook_update(id, &style()).await?,
            SECTION_CHANGE => api.notes_section_update(id, &style()).await?,
            NOTEBOOK_DELETE => api.notes_notebook_delete(id).await?,
            SECTION_DELETE => api.notes_section_delete(id).await?,
            other => return Err(Error::Internal(format!("unknown change {other}"))),
        }
        Ok(self.store.remove_note_out(o.n)?)
    }

    /// Makes a notebook on Hearth. A diary made on two devices while
    /// Hearth was out of reach is one diary: one of the person's own that
    /// is on Hearth by now is this one, so its days stay together.
    async fn make_notebook(&self, api: &Client, name: String, diary: bool) -> Result<types::Notebook, Error> {
        if diary {
            let books = api.notes_notebooks().await?.notebooks;
            if let Some(own) = books.into_iter().find(|b| !b.shared && b.kind.as_deref() == Some(DIARY)) {
                return Ok(own);
            }
        }
        let kind = diary.then(|| DIARY.to_string());
        Ok(api.notes_notebook_create(&types::NNotebookBodyBody { name, kind }).await?)
    }

    /// Hearth made placeholders `made` (placeholder, Hearth's id): the
    /// store takes Hearth's ids everywhere at once (the queued making
    /// goes, later queued changes naming them are rewritten), then the
    /// app is told.
    fn made(&self, n: i64, made: &[(i64, i64)], book_path: Option<(i64, &str)>) -> Result<(), Error> {
        let rewritten: Vec<NoteOut> =
            self.store.note_outbox()?.into_iter().filter(|o| o.n != n).filter_map(|o| rewrite(o, made)).collect();
        self.store.note_folders_made(n, made, book_path, &rewritten)?;
        for &(from, to) in made {
            self.sink.folder_made(from, to);
            self.made.lock().unwrap_or_else(|e| e.into_inner()).insert(from, to);
        }
        self.sink.list_changed();
        Ok(())
    }

    /// Hearth refused to make a placeholder: pages made in it meanwhile go
    /// to the first section Hearth has outside a diary, so nothing typed is
    /// lost (its rows go when the tree is read again).
    pub(super) fn unmade(&self, o: &NoteOut) -> Result<(), Error> {
        let Ok(id) = o.page.parse::<i64>() else { return Ok(()) };
        let first = serde_json::from_str::<FolderArg>(&o.arg).ok().and_then(|a| a.first);
        let (books, sections) = self.tree()?;
        let diary = |s: &NoteSection| books.iter().any(|b| b.id == s.book && b.diary);
        // None known here: the inbox, which Hearth makes when it must. Left
        // where they were, they waited for good and held up all of Notes.
        let home = sections.iter().find(|s| s.id > 0 && !diary(s)).map_or(super::INBOX_PENDING, |s| s.id);
        for placeholder in [Some(id), first].into_iter().flatten() {
            self.store.move_note_pages(placeholder, home)?;
        }
        self.sink.list_changed();
        Ok(())
    }
}

/// The change kind for a notebook or a section.
fn change_kind(kind: Folder) -> &'static str {
    match kind {
        Folder::Notebook => NOTEBOOK_CHANGE,
        Folder::Section => SECTION_CHANGE,
    }
}

/// Whether a queued change is a folder's.
pub(super) fn is_folder(kind: &str) -> bool {
    matches!(kind, NOTEBOOK_NEW | NOTEBOOK_CHANGE | NOTEBOOK_DELETE | SECTION_NEW | SECTION_CHANGE | SECTION_DELETE)
}

/// Whether a queued change still names a placeholder (one Hearth did not
/// make: it cannot be sent).
pub(super) fn names_placeholder(o: &NoteOut) -> bool {
    if is_folder(&o.kind) {
        let a: FolderArg = serde_json::from_str(&o.arg).unwrap_or_default();
        let id_placeholder = o.page.parse::<i64>().is_ok_and(|id| id < 0) && !o.kind.ends_with("-new");
        id_placeholder || a.book.is_some_and(|b| b < 0) || a.after.is_some_and(|b| b < 0)
    } else {
        serde_json::from_str::<Change>(&o.arg).ok().and_then(|c| c.section).is_some_and(|s| s < 0)
    }
}

/// A queued change with Hearth's ids for the placeholders it names, or
/// None when it names none of them.
fn rewrite(mut o: NoteOut, made: &[(i64, i64)]) -> Option<NoteOut> {
    let map = |x: i64| made.iter().find(|(f, _)| *f == x).map_or(x, |(_, t)| *t);
    let before = (o.page.clone(), o.arg.clone());
    if is_folder(&o.kind) {
        if let Ok(id) = o.page.parse::<i64>() {
            o.page = map(id).to_string();
        }
        let mut a: FolderArg = serde_json::from_str(&o.arg).ok()?;
        a.book = a.book.map(map);
        a.after = a.after.map(map);
        a.first = a.first.map(map);
        o.arg = serde_json::to_string(&a).ok()?;
    } else if o.kind == "change" {
        let mut c: Change = serde_json::from_str(&o.arg).ok()?;
        c.section = c.section.map(map);
        o.arg = serde_json::to_string(&c).ok()?;
    }
    ((o.page.clone(), o.arg.clone()) != before).then_some(o)
}

/// Moves item `id` of `items` to just after `after` (0: before the first
/// item `sibling` accepts). Only the siblings' order changes.
fn place_after<T>(
    items: &mut Vec<T>,
    id_of: impl Fn(&T) -> i64,
    id: i64,
    after: i64,
    sibling: impl Fn(&T) -> bool,
) -> Result<(), Error> {
    let from = items.iter().position(|t| id_of(t) == id).ok_or(Error::NotFound)?;
    let item = items.remove(from);
    let at = if after == 0 {
        items.iter().position(&sibling).unwrap_or(items.len())
    } else {
        items.iter().position(|t| id_of(t) == after && sibling(t)).ok_or(Error::NotFound)? + 1
    };
    items.insert(at, item);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_cleaned_as_hearth_cleans_them() {
        assert_eq!(clean_name("  Work /  plans\tQ1 ").unwrap(), "Work plans Q1");
        assert_eq!(clean_name(&"x".repeat(130)).unwrap().chars().count(), 120);
        for bad in ["", "   ", ".hidden", "..", "_resources", "/"] {
            assert!(matches!(clean_name(bad), Err(Error::BadName)), "{bad:?}");
        }
    }

    #[test]
    fn placing_moves_only_among_siblings() {
        // (id, group): two groups, as sections of two notebooks.
        let mut v = vec![(1, 'a'), (2, 'a'), (3, 'b'), (4, 'b'), (5, 'b')];
        place_after(&mut v, |t| t.0, 5, 0, |t| t.1 == 'b').unwrap();
        assert_eq!(v.iter().map(|t| t.0).collect::<Vec<_>>(), [1, 2, 5, 3, 4]);
        place_after(&mut v, |t| t.0, 5, 4, |t| t.1 == 'b').unwrap();
        assert_eq!(v.iter().map(|t| t.0).collect::<Vec<_>>(), [1, 2, 3, 4, 5]);
        assert!(matches!(place_after(&mut v, |t| t.0, 5, 1, |t| t.1 == 'b'), Err(Error::NotFound)));
    }

    #[test]
    fn rewriting_replaces_placeholders_only() {
        let o = |n, page: &str, kind: &str, arg: &str| NoteOut {
            n,
            page: page.into(),
            kind: kind.into(),
            arg: arg.into(),
            refused: false,
            error: String::new(),
        };
        let made = [(-1, 10), (-2, 11)];
        let r = rewrite(o(1, "-2", SECTION_CHANGE, r#"{"after":-1}"#), &made).unwrap();
        assert_eq!((r.page.as_str(), r.arg.as_str()), ("11", r#"{"after":10}"#));
        let r = rewrite(o(2, "p1", "change", r#"{"section":-2}"#), &made).unwrap();
        assert_eq!(r.arg, r#"{"section":11}"#);
        assert!(rewrite(o(3, "7", NOTEBOOK_DELETE, "{}"), &made).is_none());
    }
}
