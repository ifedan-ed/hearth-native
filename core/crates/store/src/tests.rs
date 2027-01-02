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
fn updating_an_old_talk_cache_keeps_its_badge_until_the_list_supplies_a_total() {
    let old = Connection::open_in_memory().unwrap();
    for sql in &MIGRATIONS[..16] {
        old.execute_batch(sql).unwrap();
    }
    old.pragma_update(None, "user_version", 16).unwrap();
    old.execute(
        "INSERT INTO talk_rooms (id, kind, name, gen, rotate, favourite, unread, read_seq, \
         last_seq, last_at, peer, peer_read, picture, members, joinable) \
         VALUES (1, 'direct', 'Ben', 1, 0, 0, 1, 6, 8, 100, 4, 0, 0, 2, 0)",
        [],
    )
    .unwrap();
    let store = Store::setup(old).unwrap();
    let mut row = store.talk_room(1).unwrap().unwrap();
    assert_eq!((row.msgs, row.read_seq, row.unread), (None, 6, 1));
    row.msgs = Some(5);
    store.put_talk_rooms(&[row], 1).unwrap();
    store.talk_room_arrived(1, 10, 200, true, Some(7)).unwrap();
    let updated = store.talk_room(1).unwrap().unwrap();
    assert_eq!((updated.msgs, updated.read_seq, updated.unread), (Some(7), 6, 3));
}

#[test]
fn what_an_older_version_hid_waits_to_be_told_and_removals_keep_the_counts() {
    let old = Connection::open_in_memory().unwrap();
    for sql in &MIGRATIONS[..19] {
        old.execute_batch(sql).unwrap();
    }
    old.pragma_update(None, "user_version", 19).unwrap();
    old.execute(
        "INSERT INTO talk_rooms (id, kind, name, gen, rotate, favourite, unread, read_seq, \
         last_seq, last_at, peer, peer_read, picture, members, joinable, msgs) \
         VALUES (1, 'direct', 'Ben', 1, 0, 0, 3, 2, 5, 100, 4, 0, 0, 2, 0, 5)",
        [],
    )
    .unwrap();
    for seq in 1..=5 {
        old.execute(
            "INSERT INTO talk_messages (room, seq, sender, kind, ref, gen, at, client, body, hidden) \
             VALUES (1, ?1, 4, 1, 0, 1, 100, 'c' || ?1, x'00', ?1 = 1)",
            [seq],
        )
        .unwrap();
    }
    let store = Store::setup(old).unwrap();
    let lines = || store.talk_lines(1, None, 50).unwrap().iter().map(|m| m.seq).collect::<Vec<_>>();
    let unread = || store.talk_room(1).unwrap().unwrap().unread;
    assert_eq!(store.talk_removed_waiting().unwrap(), [(1, vec![1])]);

    // An unread one goes, once however often it is said.
    store.remove_talk_messages(1, &[4], 9, false).unwrap();
    store.remove_talk_messages(1, &[4], 9, true).unwrap();
    assert_eq!((lines(), unread()), (vec![5, 3, 2], 2));
    // Read on another device up to 3: only 5 is left unread.
    store.confirm_talk_read(1, 3, 9, Some(3)).unwrap();
    assert_eq!(unread(), 1);

    // Hearth's total is kept only when this device has as many.
    store.talk_removed_sent(1, &[1], 3).unwrap();
    assert_eq!(store.talk_removed_totals().unwrap()[&1], 0);
    assert!(store.talk_removed_waiting().unwrap().is_empty());
    store.remove_talk_messages(1, &[5], 9, false).unwrap();
    store.put_talk_removed(1, &[2, 4, 7], 3).unwrap();
    assert_eq!(lines(), [3, 1], "Hearth's set, and what waits to be told");
    assert_eq!(store.talk_removed_totals().unwrap()[&1], 3);
    // One not held yet stays away when a page brings it.
    let mut late = store.talk_message(1, 3).unwrap().unwrap();
    (late.seq, late.client) = (7, "c7".into());
    store.put_talk_messages(&[late.clone()]).unwrap();
    assert_eq!(lines(), [3, 1]);

    // A pin list asked for before the deletion does not bring it back.
    let kept = store.talk_message(1, 3).unwrap().unwrap();
    let pin = |message| crate::TalkPinRow { pinned_by: 9, pinned_at: 100, message };
    store.put_talk_pins(1, &[pin(late), pin(kept)]).unwrap();
    assert_eq!(store.talk_pins(1).unwrap().iter().map(|p| p.message.seq).collect::<Vec<_>>(), [3]);
}

#[test]
fn folders_first_then_names_without_case() {
    let s = Store::in_memory().unwrap();
    let kids =
        [entry("/", "b.txt", false), entry("/", "Zed", true), entry("/", "A.txt", false), entry("/", "alpha", true)];
    s.replace_folder("/", &folder(), &kids).unwrap();
    let names: Vec<_> = s.page("/", &Sort::NAME, 0, 10).unwrap().into_iter().map(|e| e.name).collect();
    assert_eq!(names, ["alpha", "Zed", "A.txt", "b.txt"]);
    let second: Vec<_> = s.page("/", &Sort::NAME, 2, 1).unwrap().into_iter().map(|e| e.name).collect();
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
    let rows = s.page("/big", &Sort::NAME, 0, 60).unwrap();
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
    let found: Vec<_> = s.search("bud", &Sort::NAME, 10).unwrap().into_iter().map(|e| e.name).collect();
    assert_eq!(found, ["Bud", "Budget 2026.xlsx"]);
    assert_eq!(s.search("2026 budg", &Sort::NAME, 10).unwrap().len(), 1);
    assert!(s.search("\"*)", &Sort::NAME, 10).unwrap().is_empty(), "a person's text is never query syntax");
    s.move_entry("/Other.txt", "/Budget notes.txt").unwrap();
    assert_eq!(s.search("budget", &Sort::NAME, 10).unwrap().len(), 2);
}

#[test]
fn lists_pending_and_transfers_are_kept() {
    let s = Store::in_memory().unwrap();
    let row =
        ListRow { entry: entry("/", "a", false), owner: "Ada".into(), role: "edit".into(), share_id: 4, at_ms: 9 };
    assert!(s.replace_list("shared", std::slice::from_ref(&row)).unwrap());
    assert!(!s.replace_list("shared", std::slice::from_ref(&row)).unwrap());
    assert_eq!(s.list_page("shared", None, 0, 10).unwrap(), vec![row]);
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
    let mut row = s.due_transfers(10, false).unwrap().remove(0);
    row.done_bytes = 3;
    row.state = TransferState::Done;
    s.save_transfer(&row).unwrap();
    assert_eq!(s.transfer(t).unwrap().unwrap().state, TransferState::Done);
    assert!(s.due_transfers(10, false).unwrap().is_empty());
}

#[test]
fn a_file_only_a_list_holds_is_found_for_its_thumbnail() {
    let s = Store::in_memory().unwrap();
    let mut photo = entry("/Photos", "IMG_1.jpg", false);
    photo.has_preview = true;
    let row = ListRow { entry: photo.clone(), owner: String::new(), role: String::new(), share_id: 0, at_ms: 9 };
    s.replace_list("recent", &[row]).unwrap();
    // Its folder was never read: no folder row, but the list's.
    assert!(s.entry("/Photos/IMG_1.jpg").unwrap().is_none());
    assert_eq!(s.listed_entry("/Photos/IMG_1.jpg").unwrap(), Some(photo));
    assert_eq!(s.listed_entry("/Photos/IMG_2.jpg").unwrap(), None);
    // A share not in one's files yet has no path: never matched.
    assert_eq!(s.listed_entry("").unwrap(), None);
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

/// Every sort the apps offer, in each direction, folders first or mixed.
fn every_sort() -> Vec<Sort> {
    let mut out = Vec::new();
    for key in [SortKey::Name, SortKey::Modified, SortKey::Size, SortKey::Kind] {
        for descending in [false, true] {
            for folders_first in [true, false] {
                out.push(Sort { key, descending, folders_first });
            }
        }
    }
    out
}

/// A row for the sort tests: its size, date and type set apart.
fn sized(parent: &str, name: &str, is_dir: bool, size: i64, mtime_ms: i64, mime: &str) -> Entry {
    Entry { size, mtime_ms, mime: mime.into(), ..entry(parent, name, is_dir) }
}

#[test]
fn each_sort_orders_as_the_web_does() {
    let s = Store::in_memory().unwrap();
    let kids = [
        sized("/", "b.txt", false, 30, 300, "text/plain"),
        sized("/", "Zed", true, 5, 100, ""),
        sized("/", "A.pdf", false, 10, 200, "application/pdf"),
        sized("/", "alpha", true, 50, 400, ""),
        sized("/", "c.txt", false, 10, 200, "text/plain"),
    ];
    s.replace_folder("/", &folder(), &kids).unwrap();
    let names =
        |sort: Sort| -> Vec<String> { s.page("/", &sort, 0, 10).unwrap().into_iter().map(|e| e.name).collect() };
    let by = |key, descending, folders_first| names(Sort { key, descending, folders_first });
    assert_eq!(by(SortKey::Name, false, true), ["alpha", "Zed", "A.pdf", "b.txt", "c.txt"]);
    assert_eq!(by(SortKey::Name, true, true), ["Zed", "alpha", "c.txt", "b.txt", "A.pdf"]);
    assert_eq!(by(SortKey::Name, false, false), ["A.pdf", "alpha", "b.txt", "c.txt", "Zed"]);
    // Ties (A.pdf and c.txt, 10 bytes) fall by name, reversed with the rest.
    assert_eq!(by(SortKey::Size, false, true), ["Zed", "alpha", "A.pdf", "c.txt", "b.txt"]);
    assert_eq!(by(SortKey::Size, true, false), ["alpha", "b.txt", "c.txt", "A.pdf", "Zed"]);
    assert_eq!(by(SortKey::Modified, true, true), ["alpha", "Zed", "b.txt", "c.txt", "A.pdf"]);
    assert_eq!(by(SortKey::Kind, false, true), ["alpha", "Zed", "A.pdf", "b.txt", "c.txt"]);
    assert_eq!(by(SortKey::Kind, true, true), ["Zed", "alpha", "c.txt", "b.txt", "A.pdf"]);
}

/// Pages read across the folders' and files' ranges join into the same
/// order as one read of the whole folder, for every sort.
#[test]
fn pages_join_into_one_order() {
    let s = Store::in_memory().unwrap();
    let kids: Vec<_> = (0..57)
        .map(|i| {
            sized(
                "/d",
                &format!("n{:02}", (i * 37) % 57),
                i % 4 == 0,
                (i * 13) % 7,
                (i * 11) % 5,
                ["a", "b"][i as usize % 2],
            )
        })
        .collect();
    s.replace_folder("/d", &folder(), &kids).unwrap();
    for sort in every_sort() {
        let whole: Vec<_> = s.page("/d", &sort, 0, 100).unwrap();
        assert_eq!(whole.len(), 57);
        let mut paged = Vec::new();
        for offset in (0..57).step_by(5) {
            paged.extend(s.page("/d", &sort, offset, 5).unwrap());
        }
        assert_eq!(paged, whole, "{sort:?}");
        if sort.folders_first {
            let dirs = whole.iter().take_while(|e| e.is_dir).count();
            assert_eq!(dirs, 15, "{sort:?}: folders first");
        }
    }
}

#[test]
fn a_sort_reads_back_from_its_text() {
    for sort in every_sort() {
        assert_eq!(Sort::decode(&sort.encode()), Some(sort));
    }
    assert_eq!(Sort::decode("name:asc"), None);
    assert_eq!(Sort::decode("colour:asc:folders"), None);
    let s = Store::in_memory().unwrap();
    assert_eq!(s.setting("sort-files").unwrap(), None);
    s.set_setting("sort-files", "size:desc:mixed").unwrap();
    s.set_setting("sort-files", "kind:asc:folders").unwrap();
    assert_eq!(s.setting("sort-files").unwrap().as_deref(), Some("kind:asc:folders"));
}

#[test]
fn lists_search_and_pins_follow_the_sort() {
    let s = Store::in_memory().unwrap();
    let rows: Vec<ListRow> = [("b", 1), ("a", 3), ("c", 2)]
        .iter()
        .map(|(n, size)| ListRow {
            entry: sized("/", n, false, *size, 0, ""),
            owner: String::new(),
            role: String::new(),
            share_id: 0,
            at_ms: 0,
        })
        .collect();
    s.replace_list("recent", &rows).unwrap();
    let names = |sort: Option<&Sort>| -> Vec<String> {
        s.list_page("recent", sort, 0, 10).unwrap().into_iter().map(|r| r.entry.name).collect()
    };
    assert_eq!(names(None), ["b", "a", "c"], "Hearth's order");
    assert_eq!(names(Some(&Sort::NAME)), ["a", "b", "c"]);
    assert_eq!(names(Some(&Sort { key: SortKey::Size, descending: true, folders_first: true })), ["a", "c", "b"]);

    let kids = [
        sized("/", "Budget b", false, 1, 0, ""),
        sized("/", "Budget a", false, 9, 0, ""),
        sized("/", "Budgets", true, 5, 0, ""),
    ];
    s.replace_folder("/", &folder(), &kids).unwrap();
    let found =
        |sort: &Sort| -> Vec<String> { s.search("budget", sort, 10).unwrap().into_iter().map(|e| e.name).collect() };
    assert_eq!(found(&Sort::NAME), ["Budgets", "Budget a", "Budget b"]);
    assert_eq!(
        found(&Sort { key: SortKey::Size, descending: false, folders_first: false }),
        ["Budget b", "Budgets", "Budget a"]
    );

    s.pin("/Budget b", false).unwrap();
    s.pin("/Budgets", true).unwrap();
    s.pin("/Gone", false).unwrap();
    let pinned: Vec<_> = s.pinned_entries(&Sort::NAME).unwrap().into_iter().map(|e| e.name).collect();
    assert_eq!(pinned, ["Budgets", "Budget b"], "folders first; a pin not in the cache is not listed");
    s.unpin_all().unwrap();
    assert!(s.pins().unwrap().is_empty());
}

/// Plan 5.4 for every sort: the first rows of a folder of 10,000 entries
/// in 50 ms (each sort is an index range; folders among the files is a
/// sort of the folder). The worst is printed for docs/progress.md.
#[test]
fn first_rows_of_ten_thousand_in_every_sort_within_budget() {
    let s = Store::in_memory().unwrap();
    let kids: Vec<_> = (0..10_000)
        .map(|i| {
            sized(
                "/big",
                &format!("file {i:05}.txt"),
                i % 10 == 0,
                (i * 7919) % 10_007,
                (i * 104_729) % 99_991,
                "text/plain",
            )
        })
        .collect();
    let t = Instant::now();
    s.replace_folder("/big", &folder(), &kids).unwrap();
    println!("listing 10,000 into the store: {:?}", t.elapsed());
    for sort in every_sort() {
        let mut worst = std::time::Duration::ZERO;
        for _ in 0..3 {
            let t = Instant::now();
            let rows = s.page("/big", &sort, 0, 60).unwrap();
            let n = s.count("/big").unwrap();
            worst = worst.max(t.elapsed());
            assert_eq!((rows.len(), n), (60, 10_000));
        }
        let t = Instant::now();
        let deep = s.page("/big", &sort, 9_900, 60).unwrap();
        let deep_took = t.elapsed();
        assert_eq!(deep.len(), 60);
        println!("first rows {}: {worst:?}, rows 9,900 on: {deep_took:?}", sort.encode());
        assert!(worst.as_millis() < 50, "{sort:?}: first rows took {worst:?}");
    }
}

/// Downloads keeping files offline wait while held (Wi-Fi only on a
/// metered network); others go; removing every download cancels them;
/// an unsent upload is found by where it goes.
#[test]
fn keeps_wait_while_held() {
    let s = Store::in_memory().unwrap();
    let add = |kind, remote: &str, local: &str, purpose: &str| {
        s.add_transfer(&NewTransfer {
            kind,
            remote: remote.into(),
            local: local.into(),
            owned: false,
            size: 3,
            base_etag: String::new(),
            overwrite: false,
            purpose: purpose.into(),
            etag: String::new(),
        })
        .unwrap()
    };
    add(TransferKind::Download, "/kept", "k", "keep");
    add(TransferKind::Download, "/opened", "o", "open");
    add(TransferKind::Upload, "/edit", "copies/1/edit", "");
    let due = |hold| s.due_transfers(10, hold).unwrap().into_iter().map(|t| t.remote).collect::<Vec<_>>();
    assert_eq!(due(false), ["/kept", "/opened", "/edit"]);
    assert_eq!(due(true), ["/opened", "/edit"]);
    assert_eq!(s.pending_uploads("/edit").unwrap().len(), 1);
    assert!(s.pending_uploads("/kept").unwrap().is_empty(), "a download is not an upload");
    assert_eq!(s.cancel_queued_downloads("keep").unwrap(), 1);
    assert_eq!(due(false), ["/opened", "/edit"]);
}

/// Changes an older version queued get their keys with the update, each
/// its own, and are still there to send.
#[test]
fn task_changes_an_older_version_queued_get_a_key() {
    let old = Connection::open_in_memory().unwrap();
    for sql in &MIGRATIONS[..22] {
        old.execute_batch(sql).unwrap();
    }
    old.pragma_update(None, "user_version", 22).unwrap();
    for task in ["local-a", "local-b"] {
        old.execute("INSERT INTO task_outbox (task, kind, arg) VALUES (?1, 'quick', '{}')", [task]).unwrap();
    }
    let store = Store::setup(old).unwrap();
    store.push_task_out("local-c", "create", "{}").unwrap();
    let out = store.task_outbox().unwrap();
    assert_eq!(out.iter().map(|o| o.task.as_str()).collect::<Vec<_>>(), ["local-a", "local-b", "local-c"]);
    let keys: std::collections::HashSet<&str> = out.iter().map(|o| o.key.as_str()).collect();
    assert_eq!(keys.len(), 3, "each its own");
    assert!(keys.iter().all(|k| k.len() == 32 && k.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))));
    assert_eq!(store.task_outbox().unwrap(), out, "the same on every try");
}
