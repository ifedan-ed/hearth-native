//! The store: migrations, order, change detection and the first-rows budget.

use super::*;
use std::time::Instant;

fn entry(parent: &str, name: &str, is_dir: bool) -> Entry {
    Entry {
        id: name.bytes().map(i64::from).sum::<i64>() * 31 + name.len() as i64,
        path: crate::join(parent, name),
        parent: parent.into(),
        name: name.into(),
        is_dir,
        size: 1,
        mtime_ms: 1,
        etag: format!("e-{name}"),
        mime: String::new(),
        favourite: false,
        shared: String::new(),
        has_preview: false,
        perms: 31,
    }
}

fn folder() -> Folder {
    Folder { id: 1, etag: "f".into(), listed_at_ms: 5, validator: "v".into() }
}

#[test]
fn reopening_keeps_rows_and_runs_no_migration_twice() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.sqlite");
    Store::open(&path).unwrap().replace_folder("/", &folder(), &[entry("/", "a", false)]).unwrap();
    let s = Store::open(&path).unwrap();
    assert_eq!(s.count("/").unwrap(), 1);
    assert_eq!(s.folder("/").unwrap(), Some(folder()));
}

#[test]
fn folders_first_then_names_without_case() {
    let s = Store::in_memory().unwrap();
    let kids =
        [entry("/", "b.txt", false), entry("/", "Zed", true), entry("/", "A.txt", false), entry("/", "alpha", true)];
    s.replace_folder("/", &folder(), &kids).unwrap();
    let names: Vec<_> = s.page("/", 0, 10).unwrap().into_iter().map(|e| e.name).collect();
    assert_eq!(names, ["alpha", "Zed", "A.txt", "b.txt"]);
    let second: Vec<_> = s.page("/", 2, 1).unwrap().into_iter().map(|e| e.name).collect();
    assert_eq!(second, ["A.txt"]);
}

#[test]
fn a_listing_like_the_last_is_no_change() {
    let s = Store::in_memory().unwrap();
    let kids = [entry("/", "a", false)];
    assert!(s.replace_folder("/", &folder(), &kids).unwrap().changed);
    assert!(!s.replace_folder("/", &folder(), &kids).unwrap().changed);
    let mut moved = kids.clone();
    moved[0].etag = "other".into();
    assert!(s.replace_folder("/", &folder(), &moved).unwrap().changed);
    assert!(s.replace_folder("/", &folder(), &[]).unwrap().changed);
    assert_eq!(s.count("/").unwrap(), 0);
}

/// Plan 5.4: a folder of 10,000 entries shows its first rows in 50 ms.
#[test]
fn first_rows_of_ten_thousand_within_budget() {
    let s = Store::in_memory().unwrap();
    let kids: Vec<_> = (0..10_000).map(|i| entry("/big", &format!("file {i:05}.txt"), i % 10 == 0)).collect();
    s.replace_folder("/big", &folder(), &kids).unwrap();
    let t = Instant::now();
    let rows = s.page("/big", 0, 60).unwrap();
    let n = s.count("/big").unwrap();
    let took = t.elapsed();
    assert_eq!((rows.len(), n), (60, 10_000));
    assert!(rows[0].is_dir);
    assert!(took.as_millis() < 50, "first rows took {took:?}");
}

#[test]
fn a_first_empty_listing_is_a_change() {
    let s = Store::in_memory().unwrap();
    assert!(s.replace_folder("/Empty", &folder(), &[]).unwrap().changed);
    assert!(!s.replace_folder("/Empty", &folder(), &[]).unwrap().changed);
}

#[test]
fn changes_carry_numbers_and_what_left() {
    let s = Store::in_memory().unwrap();
    let a = entry("/", "a.txt", false);
    let d = entry("/", "D", true);
    s.replace_folder("/", &folder(), &[a.clone(), d.clone()]).unwrap();
    s.replace_folder("/D", &folder(), &[entry("/D", "in.txt", false)]).unwrap();
    let all = s.changes_since(0, 100).unwrap();
    assert_eq!(all.updated.len(), 3);
    assert!(all.gone.is_empty() && !all.more);
    // Paged: at most `limit`, then the rest from where it stopped.
    let p = s.changes_since(0, 2).unwrap();
    assert!(p.more && p.updated.len() == 2);
    assert_eq!(s.changes_since(p.seq, 2).unwrap().updated.len(), 1);
    // Nothing new: nothing changed.
    let anchor = all.seq;
    s.replace_folder("/", &folder(), &[a.clone(), d.clone()]).unwrap();
    assert!(s.changes_since(anchor, 100).unwrap().updated.is_empty());
    // The folder leaves: it and what was cached below it are gone.
    let out = s.replace_folder("/", &folder(), std::slice::from_ref(&a)).unwrap();
    assert_eq!(out.removed.len(), 2);
    let c = s.changes_since(anchor, 100).unwrap();
    assert!(c.updated.is_empty());
    let mut gone = c.gone.clone();
    gone.sort();
    let mut want = vec![d.id, entry("/D", "in.txt", false).id];
    want.sort();
    assert_eq!(gone, want);
    assert!(s.folder("/D").unwrap().is_none());
}

#[test]
fn moves_take_what_is_below_along() {
    let s = Store::in_memory().unwrap();
    s.replace_folder("/", &folder(), &[entry("/", "D", true)]).unwrap();
    s.replace_folder("/D", &folder(), &[entry("/D", "x_1%.txt", false)]).unwrap();
    s.pin("/D", true).unwrap();
    s.move_entry("/D", "/E").unwrap();
    assert!(s.entry("/D").unwrap().is_none());
    let e = s.entry("/E").unwrap().unwrap();
    assert_eq!((e.name.as_str(), e.parent.as_str()), ("E", "/"));
    let x = s.entry("/E/x_1%.txt").unwrap().unwrap();
    assert_eq!(x.parent, "/E");
    assert_eq!(s.count("/E").unwrap(), 1);
    assert!(s.folder("/E").unwrap().is_some());
    assert_eq!(s.pinned_by("/E/x_1%.txt").unwrap().as_deref(), Some("/E"));
    assert_eq!(s.pinned_by("/Elsewhere").unwrap(), None);
}

#[test]
fn names_are_found_by_word_starts() {
    let s = Store::in_memory().unwrap();
    s.replace_folder(
        "/",
        &folder(),
        &[entry("/", "Budget 2026.xlsx", false), entry("/", "Bud", true), entry("/", "Other.txt", false)],
    )
    .unwrap();
    let found: Vec<_> = s.search("bud", 10).unwrap().into_iter().map(|e| e.name).collect();
    assert_eq!(found, ["Bud", "Budget 2026.xlsx"]);
    assert_eq!(s.search("2026 budg", 10).unwrap().len(), 1);
    assert!(s.search("\"*)", 10).unwrap().is_empty(), "a person's text is never query syntax");
    s.move_entry("/Other.txt", "/Budget notes.txt").unwrap();
    assert_eq!(s.search("budget", 10).unwrap().len(), 2);
}

#[test]
fn lists_pending_and_transfers_are_kept() {
    let s = Store::in_memory().unwrap();
    let row =
        ListRow { entry: entry("/", "a", false), owner: "Ada".into(), role: "edit".into(), share_id: 4, at_ms: 9 };
    assert!(s.replace_list("shared", std::slice::from_ref(&row)).unwrap());
    assert!(!s.replace_list("shared", std::slice::from_ref(&row)).unwrap());
    assert_eq!(s.list_page("shared", 0, 10).unwrap(), vec![row]);
    let n = s.push_pending(&PendingOp::Move { from: "/a".into(), to: "/b".into() }).unwrap();
    assert_eq!(s.next_pending().unwrap().unwrap().n, n);
    s.refuse_pending(n, "No").unwrap();
    assert!(s.next_pending().unwrap().is_none());
    assert!(s.pending().unwrap()[0].refused);
    let t = s
        .add_transfer(&NewTransfer {
            kind: TransferKind::Upload,
            remote: "/a".into(),
            local: "x".into(),
            owned: true,
            size: 3,
            base_etag: String::new(),
            overwrite: false,
            purpose: String::new(),
            etag: String::new(),
        })
        .unwrap();
    let mut row = s.due_transfers(10).unwrap().remove(0);
    row.done_bytes = 3;
    row.state = TransferState::Done;
    s.save_transfer(&row).unwrap();
    assert_eq!(s.transfer(t).unwrap().unwrap().state, TransferState::Done);
    assert!(s.due_transfers(10).unwrap().is_empty());
}

#[test]
fn cached_copies_go_first_and_oldest_first() {
    let s = Store::in_memory().unwrap();
    let c = |p: &str, kept: bool, at: i64| Copy {
        path: p.into(),
        id: 1,
        local: p.into(),
        etag: "e".into(),
        size: 10,
        kept,
        used_at_ms: at,
    };
    s.put_copy(&c("/old", false, 1)).unwrap();
    s.put_copy(&c("/new", false, 5)).unwrap();
    s.put_copy(&c("/kept", true, 0)).unwrap();
    assert!(s.evictable(20).unwrap().is_empty());
    assert_eq!(s.evictable(15).unwrap().iter().map(|c| c.path.as_str()).collect::<Vec<_>>(), ["/old"]);
    assert_eq!(s.copies_size().unwrap(), (10, 20));
}
