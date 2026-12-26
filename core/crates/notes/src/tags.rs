//! Tags: `#tag` in a page's text and the page's own list, which Hearth
//! keeps beside the text. What is a tag, and what is not, is Hearth's rule
//! (its notes/doc package): letters, digits, `-`, `_` and `/` after a `#`
//! at a text's start or after a space or an opening bracket, never digits
//! alone, never in code. Letters of either case are one tag, and
//! `area/topic` is under `area`.
//!
//! A tag put on or taken off a page is made on the device at once and kept
//! in the Notes outbox until Hearth has it ([`send`]); the tags in the text
//! go with the page's edits.

use crate::blocks::{self, Block, Kind, Splice};
use crate::doc::Node;
use crate::sync::Change;
use crate::{Error, passing};
use hearth_core_api::{Client, Error as ApiError, types};
use hearth_core_store::{NoteTag, Store};
use unicode_properties::{GeneralCategory, GeneralCategoryGroup, UnicodeGeneralCategory};

/// Whether a tag may hold the character (Hearth's `[\p{L}\p{N}_/-]`).
fn in_tag(c: char) -> bool {
    matches!(c, '_' | '/' | '-')
        || matches!(c.general_category_group(), GeneralCategoryGroup::Letter | GeneralCategoryGroup::Number)
}

/// Whether the words name a tag: not empty, not digits alone.
fn names(tag: &str) -> bool {
    tag.chars().any(|c| c.general_category() != GeneralCategory::DecimalNumber)
}

/// Whether two spellings are one tag.
pub fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// Whether a list has the tag.
fn has(tags: &[String], tag: &str) -> bool {
    tags.iter().any(|t| same(t, tag))
}

/// What of `tag` is below `of`: "" for the tag itself, "/topic" of
/// "area/topic" under "area"; None when it is another tag.
pub fn under<'a>(tag: &'a str, of: &str) -> Option<&'a str> {
    let at = tag.char_indices().map(|(i, _)| i).chain([tag.len()]).nth(of.chars().count())?;
    let (head, rest) = tag.split_at(at);
    (same(head, of) && (rest.is_empty() || rest.starts_with('/'))).then_some(rest)
}

/// A tag as a person typed it made one a page's text could hold, as
/// Hearth makes it: no `#` before it, words joined with `-`.
pub fn clean(typed: &str) -> Result<String, Error> {
    let words = typed.trim().trim_start_matches('#').split_whitespace().collect::<Vec<_>>().join("-");
    let tag = words.trim_matches('/');
    if names(tag) && tag.chars().all(in_tag) { Ok(tag.to_string()) } else { Err(Error::BadTag) }
}

/// The tags in a run of text, each with where its `#` is.
pub fn in_text(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut before = None;
    text.char_indices().filter_map(move |(at, c)| {
        let opens = before.is_none_or(|b| matches!(b, ' ' | '\t' | '\n' | '\r' | '\x0c' | '(' | '['));
        before = Some(c);
        if c != '#' || !opens {
            return None;
        }
        let rest = &text[at + 1..];
        let tag = rest[..rest.find(|c: char| !in_tag(c)).unwrap_or(rest.len())].trim_matches('/');
        names(tag).then_some((at, tag))
    })
}

/// A node's text when tags are read in it (not in code).
fn tagged_text(n: &Node) -> Option<&str> {
    n.text.as_deref().filter(|_| !n.marks.iter().any(|m| m.kind == "code"))
}

/// Whether a node's text is code or source, where `#` starts no tag.
fn is_source(kind: &str) -> bool {
    matches!(kind, "codeBlock" | "markdown")
}

/// The tags written in a document's text, in order, each once.
pub fn in_doc(doc: &Node) -> Vec<String> {
    fn walk(n: &Node, out: &mut Vec<String>) {
        if is_source(&n.kind) {
            return;
        }
        for (_, tag) in tagged_text(n).into_iter().flat_map(in_text) {
            if !has(out, tag) {
                out.push(tag.to_string());
            }
        }
        n.content.iter().for_each(|c| walk(c, out));
    }
    let mut out = Vec::new();
    walk(doc, &mut out);
    out
}

/// Takes the `#` off a tag in a node's text, the word left. Answers
/// whether it was there.
fn unhash_node(n: &mut Node, tag: &str) -> bool {
    if is_source(&n.kind) {
        return false;
    }
    let at: Vec<usize> =
        tagged_text(n).into_iter().flat_map(in_text).filter(|(_, t)| same(t, tag)).map(|(at, _)| at).collect();
    if let Some(text) = n.text.as_mut() {
        at.iter().rev().for_each(|&i| {
            text.remove(i);
        });
    }
    // Every child, not only the first that has it.
    n.content.iter_mut().fold(!at.is_empty(), |found, c| unhash_node(c, tag) || found)
}

/// The change that takes the `#` off a tag wherever a page's text has it;
/// None when the text has it nowhere.
pub(crate) fn unhash(page: &[Block], tag: &str) -> Option<Splice> {
    let mut now = page.to_vec();
    for b in now.iter_mut().filter(|b| !matches!(b.kind, Kind::Code | Kind::Markdown)) {
        b.inline.iter_mut().chain(b.node.as_mut()).for_each(|n| {
            unhash_node(n, tag);
        });
    }
    let change = blocks::diff(page, &now);
    (!change.is_empty()).then_some(change)
}

/// A page's tags as its bar shows them: its own list, then those only in
/// its text.
pub(crate) fn of_page(mut own: Vec<String>, doc: &Node) -> Vec<String> {
    for t in in_doc(doc) {
        if !has(&own, &t) {
            own.push(t);
        }
    }
    own
}

/// The known tags to offer for what is typed: those the page does not have
/// that hold it, the ones starting with it first.
pub(crate) fn offered(known: Vec<NoteTag>, present: &[String], typed: &str) -> Vec<String> {
    let typed = typed.trim().trim_start_matches('#').split_whitespace().collect::<Vec<_>>().join("-").to_lowercase();
    let mut out: Vec<String> =
        known.into_iter().map(|t| t.tag).filter(|t| !has(present, t) && t.to_lowercase().contains(&typed)).collect();
    out.sort_by_key(|t| !t.to_lowercase().starts_with(&typed));
    out
}

/// Puts a tag on a page's own list in the store and in the outbox.
pub(crate) fn put_on(store: &Store, page: &str, tag: &str) -> Result<(), Error> {
    listed(store, page, tag)?;
    store.note_tag_gained(tag, page)?;
    queue(store, page, Change { add_tag: Some(tag.into()), ..Change::default() })
}

/// Takes a tag off a page's own list in the store and in the outbox, when
/// it is on it.
pub(crate) fn take_off(store: &Store, page: &str, tag: &str) -> Result<(), Error> {
    if has(&store.note_tags(page)?, tag) {
        unlisted(store, page, tag)?;
        queue(store, page, Change { remove_tag: Some(tag.into()), ..Change::default() })?;
    }
    Ok(store.note_tag_lost(tag, page)?)
}

fn listed(store: &Store, page: &str, tag: &str) -> Result<(), Error> {
    let mut own = store.note_tags(page)?;
    if !has(&own, tag) {
        own.push(tag.to_string());
    }
    Ok(store.set_note_tags(page, &own)?)
}

fn unlisted(store: &Store, page: &str, tag: &str) -> Result<(), Error> {
    let mut own = store.note_tags(page)?;
    own.retain(|t| !same(t, tag));
    Ok(store.set_note_tags(page, &own)?)
}

fn queue(store: &Store, page: &str, change: Change) -> Result<(), Error> {
    store.push_note_out(page, "change", &serde_json::to_string(&change).unwrap_or_default())?;
    Ok(())
}

/// A page's tag changes still waiting for Hearth, oldest first, with their
/// place in the outbox.
fn waiting(store: &Store, page: &str) -> Result<Vec<(i64, Change)>, Error> {
    let out = store.note_outbox()?.into_iter().filter(|o| o.page == page && o.kind == "change" && !o.refused);
    Ok(out
        .filter_map(|o| Some((o.n, serde_json::from_str::<Change>(&o.arg).ok()?)))
        .filter(|(_, c)| c.add_tag.is_some() || c.remove_tag.is_some())
        .collect())
}

/// Keeps a page's own list as Hearth has it, with the changes still
/// waiting made to it.
pub(crate) fn keep(store: &Store, page: &str, hearths: &[String]) -> Result<(), Error> {
    store.set_note_tags(page, hearths)?;
    for (_, c) in waiting(store, page)? {
        if let Some(t) = &c.remove_tag {
            unlisted(store, page, t)?;
        }
        if let Some(t) = &c.add_tag {
            listed(store, page, t)?;
        }
    }
    Ok(())
}

/// Sends a page's waiting tag changes. A page not on Hearth yet: they wait
/// on; so they do with Hearth out of reach, whose passing error is
/// answered. One Hearth refuses is taken back here and answered as
/// Hearth's error.
pub(crate) async fn send(store: &Store, api: &Client, page: &str) -> Result<(), Error> {
    if page.starts_with("local-") {
        return Ok(());
    }
    for (n, c) in waiting(store, page)? {
        let change = types::NotePageChange {
            add_tag: c.add_tag.clone(),
            remove_tag: c.remove_tag.clone(),
            ..Default::default()
        };
        match api.notes_page_change(page, &change).await.map_err(Error::from) {
            Ok(p) => {
                store.remove_note_out(n)?;
                keep(store, page, &p.tags)?;
            }
            Err(e)
                if passing(&e)
                    || matches!(e, Error::Api(ApiError::SignedOut | ApiError::Wiped | ApiError::UpdateRequired)) =>
            {
                return Err(e);
            }
            Err(e) => {
                store.remove_note_out(n)?;
                if let Some(t) = &c.add_tag {
                    unlisted(store, page, t)?;
                    store.note_tag_lost(t, page)?;
                }
                if let Some(t) = &c.remove_tag {
                    listed(store, page, t)?;
                    store.note_tag_gained(t, page)?;
                }
                return Err(e);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::{Attrs, Mark};

    fn page(texts: &[&str]) -> Node {
        let para = |t: &&str| Node::elem("paragraph", Attrs::new(), vec![Node::text(t, vec![])]);
        Node::elem("doc", Attrs::new(), texts.iter().map(para).collect())
    }

    #[test]
    fn tags_are_read_as_hearth_reads_them() {
        let doc = page(&[
            "#home and (#work/plans) [#a-b_c], again #Home",
            "no#tag, ##no, # no, #2026, #/ and #12a #café/ #२०२६",
        ]);
        assert_eq!(in_doc(&doc), ["home", "work/plans", "a-b_c", "12a", "café"]);
    }

    #[test]
    fn code_holds_no_tags() {
        let code = Mark { kind: "code".into(), attrs: Default::default() };
        let doc = Node::elem(
            "doc",
            Attrs::new(),
            vec![
                Node::elem("codeBlock", Attrs::new(), vec![Node::text("#include", vec![])]),
                Node::elem("markdown", Attrs::new(), vec![Node::text("#source", vec![])]),
                Node::elem("paragraph", Attrs::new(), vec![Node::text("#mono", vec![code])]),
            ],
        );
        assert!(in_doc(&doc).is_empty());
        assert!(unhash(&blocks::flatten(&doc), "include").is_none());
    }

    #[test]
    fn a_typed_tag_is_cleaned_as_hearth_cleans_it() {
        assert_eq!(clean("  ##Summer  trip/ ").unwrap(), "Summer-trip");
        assert_eq!(clean("area/topic").unwrap(), "area/topic");
        for bad in ["", "#", "2026", "a,b", "/", "a#b"] {
            assert!(matches!(clean(bad), Err(Error::BadTag)), "{bad:?}");
        }
    }

    #[test]
    fn taking_a_tag_out_of_the_text_leaves_its_word() {
        let before = blocks::flatten(&page(&["first", "a #Home b #home", "#home/garden", "last"]));
        let s = unhash(&before, "home").unwrap();
        assert_eq!((s.at, s.remove), (1, 1));
        assert_eq!(s.insert[0].plain(), "a Home b home");
        assert!(unhash(&before, "work").is_none());
    }

    #[test]
    fn a_tag_in_a_table_is_taken_out_too() {
        let cell = |t: &str| {
            let p = Node::elem("paragraph", Attrs::new(), vec![Node::text(t, vec![])]);
            Node::elem("tableCell", Attrs::new(), vec![p])
        };
        let row = Node::elem("tableRow", Attrs::new(), vec![cell("#home"), cell("#home x")]);
        let doc = Node::elem("doc", Attrs::new(), vec![Node::elem("table", Attrs::new(), vec![row])]);
        let s = unhash(&blocks::flatten(&doc), "home").unwrap();
        assert!(!s.insert[0].plain().contains('#'));
    }

    #[test]
    fn a_tag_is_under_its_parent() {
        assert_eq!(under("Area/topic", "area"), Some("/topic"));
        assert_eq!(under("area", "AREA"), Some(""));
        assert_eq!(under("areas", "area"), None);
        assert_eq!(under("are", "area"), None);
    }

    #[test]
    fn offered_tags_start_with_what_is_typed_first() {
        let known = ["home", "my-home", "work"].map(|t| NoteTag { tag: t.into(), count: 1 });
        assert_eq!(offered(known.to_vec(), &[], "Ho"), ["home", "my-home"]);
        assert_eq!(offered(known.to_vec(), &["Home".into()], ""), ["my-home", "work"]);
    }

    #[test]
    fn a_list_from_hearth_keeps_what_is_still_waiting() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("t.sqlite")).unwrap();
        store.set_note_tags("p", &["home".into()]).unwrap();
        put_on(&store, "p", "new").unwrap();
        take_off(&store, "p", "HOME").unwrap();
        assert_eq!(store.note_tags("p").unwrap(), ["new"]);
        keep(&store, "p", &["home".into(), "web".into()]).unwrap();
        assert_eq!(store.note_tags("p").unwrap(), ["web", "new"]);
    }
}
