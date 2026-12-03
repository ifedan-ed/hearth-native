//! The PDF speed budgets (docs/plans/pdf-native.md, "Speed"), measured on
//! optimised code: `cargo test --profile budget -p hearth-core-pdf
//! --features corpus --test budgets` (ci/lanes/core.sh). A debug build
//! compiles this file to nothing.
//!
//! The plan's budgets are the app's (first page drawn 200 ms from the
//! cache, a page turn in 16 ms, search over 500 pages listing hits as
//! found); the core's share of each is measured here on a generated
//! 500-page file, as a median of several runs so one busy moment on a
//! shared machine does not decide it. The apps measure the whole on the
//! devices.
#![cfg(not(debug_assertions))]

use hearth_core_pdf::{Hit, Pdf, SearchOptions, SearchSink, corpus};
use std::time::{Duration, Instant};

/// The core's share of the first page: open the cached file and know
/// every page's size, so the platform can lay out and draw page 1. Half
/// of the plan's 200 ms; the platform's drawing has the rest.
const OPEN: Duration = Duration::from_millis(100);
/// A turned page's text layer (selection, hit boxes) ready within one
/// frame at 60 Hz.
const PAGE_TEXT: Duration = Duration::from_millis(16);
/// Search over 500 pages: the first hit (on the first page) is listed
/// within this, while later pages are still being read.
const FIRST_HIT: Duration = Duration::from_millis(100);
/// The whole 500-page search.
const SEARCH: Duration = Duration::from_millis(1500);

const PAGES: usize = 500;
const RUNS: usize = 5;

fn median(mut v: Vec<Duration>) -> Duration {
    v.sort_unstable();
    v[v.len() / 2]
}

fn cached_file() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Harbour log.pdf");
    std::fs::write(&path, corpus::text(PAGES)).unwrap();
    (dir, path)
}

#[test]
fn open_and_page_sizes() {
    let (_dir, path) = cached_file();
    let times: Vec<Duration> = (0..RUNS)
        .map(|_| {
            let t = Instant::now();
            let pdf = Pdf::open(&path, None).unwrap();
            assert_eq!(pdf.page_sizes().len(), PAGES);
            t.elapsed()
        })
        .collect();
    let m = median(times.clone());
    println!("budget pdf-open-500-pages median {m:?} (budget {OPEN:?}) all {times:?}");
    assert!(m <= OPEN, "opening took {m:?}, over {OPEN:?}");
}

#[test]
fn page_turn_text() {
    let (_dir, path) = cached_file();
    let pdf = Pdf::open(&path, None).unwrap();
    // Each page read for the first time, as when turning to it.
    let times: Vec<Duration> = (100..100 + 20)
        .map(|p| {
            let t = Instant::now();
            assert!(!pdf.page_text(p).unwrap().glyphs.is_empty());
            t.elapsed()
        })
        .collect();
    let m = median(times.clone());
    println!("budget pdf-page-text median {m:?} (budget {PAGE_TEXT:?}) max {:?}", times.iter().max().unwrap());
    assert!(m <= PAGE_TEXT, "a page's text took {m:?}, over {PAGE_TEXT:?}");
}

/// Notes when the first hit came and the hits' order.
struct Timed {
    start: Instant,
    first: Option<Duration>,
    pages: Vec<u32>,
}

impl SearchSink for Timed {
    fn hit(&mut self, hit: Hit) -> bool {
        self.first.get_or_insert(self.start.elapsed());
        self.pages.push(hit.page);
        true
    }
    fn page_done(&mut self, _page: u32) -> bool {
        true
    }
}

#[test]
fn search_500_pages_lists_hits_as_found() {
    let (_dir, path) = cached_file();
    let pdf = Pdf::open(&path, None).unwrap();
    let (mut firsts, mut totals) = (Vec::new(), Vec::new());
    for _ in 0..RUNS {
        let searcher = pdf.searcher();
        let mut sink = Timed { start: Instant::now(), first: None, pages: Vec::new() };
        let done = searcher.run(corpus::RARE, SearchOptions::default(), &mut sink);
        totals.push(sink.start.elapsed());
        firsts.push(sink.first.unwrap());
        assert_eq!(done.pages as usize, PAGES);
        assert_eq!(sink.pages, (0..PAGES as u32).step_by(7).collect::<Vec<_>>());
    }
    let (first, total) = (median(firsts), median(totals));
    println!(
        "budget pdf-search-500-first-hit median {first:?} (budget {FIRST_HIT:?}); whole search median {total:?} (budget {SEARCH:?})"
    );
    assert!(first <= FIRST_HIT, "the first hit came after {first:?}, over {FIRST_HIT:?}");
    assert!(first * 5 < total, "the first hit ({first:?}) must come long before the search ends ({total:?})");
    assert!(total <= SEARCH, "searching took {total:?}, over {SEARCH:?}");
}
