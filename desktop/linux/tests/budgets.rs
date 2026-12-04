//! The plan's speed and memory budgets (docs/plans/desktop.md, section 7)
//! as tests that fail, on the optimised build (the lane runs them with
//! --release): the panel shows within 150 ms of activation with the
//! service running, and the app idles under 60 MB with its window closed.
//! Each is measured by the app itself (HEARTH_TEST_BUDGET) and written to
//! HEARTH_TEST_SHOTS/budget-*.txt beside the pictures.
#![cfg(feature = "test-seams")]

mod common;

use common::{Home, check, out_dir};

/// One budget at a time: two apps measured side by side would share the
/// machine's time and memory. Held for a whole measurement, whatever the
/// test threads. (Each run has its own session bus, so side by side they
/// would still be two apps: tests/instances.rs.)
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Runs a budget `runs` times and gives every measurement.
fn measure(budget: &str, runs: usize) -> Vec<f64> {
    let _alone = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let dir = out_dir();
    (0..runs)
        .map(|i| {
            let home = Home::new("syncing", "allow 0").signed_in();
            let file = dir.join(format!("budget-{budget}-{i}.txt"));
            // A result left by an earlier run must never be read as this one's.
            let _ = std::fs::remove_file(&file);
            let out = home.run_app(&[
                ("HEARTH_TEST_BUDGET", budget),
                ("HEARTH_TEST_LOOK", "light"),
                ("HEARTH_TEST_OUT", file.to_str().unwrap()),
            ]);
            check(&out, budget);
            std::fs::read_to_string(&file).unwrap().lines().next().unwrap_or_default().trim().parse().unwrap()
        })
        .collect()
}

#[test]
fn the_panel_shows_within_150_ms_of_activation() {
    // The median of five, so one slow frame of a shared runner is not the
    // verdict; every run is kept in the results.
    let mut ms = measure("panel", 5);
    let all = format!("{ms:?}");
    ms.sort_by(f64::total_cmp);
    let median = ms[ms.len() / 2];
    std::fs::write(out_dir().join("budget-panel.txt"), format!("median {median:.1} ms of {all}\n")).unwrap();
    assert!(median <= 150.0, "the panel took {median:.1} ms (runs: {all})");
}

#[test]
fn the_app_idles_under_60_mb_with_its_window_closed() {
    let kib = measure("idle", 1)[0];
    let parts = std::fs::read_to_string(out_dir().join("budget-idle-0.txt")).unwrap();
    let parts = parts.lines().nth(1).unwrap_or_default();
    std::fs::write(out_dir().join("budget-idle.txt"), format!("{kib} KiB resident ({parts})\n")).unwrap();
    assert!(kib < 60.0 * 1024.0, "{kib} KiB resident with the window closed ({parts})");
}
