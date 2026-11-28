//! The store: migrations, order, change detection and the first-rows budget.

use super::*;
use std::time::Instant;

fn entry(parent: &str, name: &str, is_dir: bool) -> Entry {
    Entry {
        id: name.len() as i64,
        path: format!("{}/{name}", parent.trim_end_matches('/')),
        name: name.into(),
        is_dir,
        size: 1,
        mtime_ms: 1,
        etag: format!("e-{name}"),
        mime: String::new(),
        favourite: false,
        shared: String::new(),
        has_preview: false,
    }
}

fn folder() -> Folder {
    Folder { id: 1, etag: "f".into(), listed_at_ms: 5 }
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
    assert!(s.replace_folder("/", &folder(), &kids).unwrap());
    assert!(!s.replace_folder("/", &folder(), &kids).unwrap());
    let mut moved = kids.clone();
    moved[0].etag = "other".into();
    assert!(s.replace_folder("/", &folder(), &moved).unwrap());
    assert!(s.replace_folder("/", &folder(), &[]).unwrap());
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
    assert!(s.replace_folder("/Empty", &folder(), &[]).unwrap());
    assert!(!s.replace_folder("/Empty", &folder(), &[]).unwrap());
}
