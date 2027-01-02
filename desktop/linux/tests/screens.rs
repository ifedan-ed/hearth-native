//! Every screen in light, dark and the largest text, against the stand-in's
//! scenes, rendered by the app itself to PNG (under Xvfb in the lane):
//! HEARTH_TEST_SHOTS/<look>-<screen>.png. The pictures are looked at by a
//! person; this test proves each screen is reached and drawn.
#![cfg(feature = "test-seams")]

mod common;

use std::time::Duration;

use common::{Home, check, is_window_png, out_dir};

/// The screens and the scene each is drawn in. A name's scene runs with
/// an account signed in, except the sign-in screens (no account).
const SCREENS: &[(&str, &str, &str)] = &[
    // (picture, screen, scene)
    ("signin", "signin", ""),
    ("signin-waiting", "waiting", ""),
    ("signin-denied", "denied", ""),
    ("panel-up-to-date", "panel", "up-to-date"),
    ("panel-syncing", "panel", "syncing"),
    ("panel-paused", "panel", "paused"),
    ("panel-offline", "panel", "offline"),
    ("panel-attention", "panel", "mass-change"),
    ("panel-conflicts", "panel", "conflicts"),
    ("panel-recovered", "panel", "problems"),
    ("attention-large-removal", "attention", "mass-change"),
    ("attention-stopped", "attention", "stopped"),
    ("attention-not-synced", "attention", "problems"),
    ("conflicts", "conflicts", "conflicts"),
    ("settings-account", "settings-account", "up-to-date"),
    ("settings-folders", "settings-folders", "up-to-date"),
    ("settings-network", "settings-network", "up-to-date"),
    ("settings-general", "settings-general", "up-to-date"),
];

#[test]
fn every_screen_in_every_look() {
    let dir = out_dir();
    for look in ["light", "dark", "large"] {
        for (name, screen, scene) in SCREENS {
            let grant = match *screen {
                "denied" => "deny 600",
                // The grant waits while the picture is taken.
                "signin" | "waiting" => "allow 600000",
                // The account is signed in before the app starts.
                _ => "allow 0",
            };
            let home = Home::new(if scene.is_empty() { "up-to-date" } else { scene }, grant);
            let home = if scene.is_empty() { home } else { home.signed_in() };
            let png = dir.join(format!("{look}-{name}.png"));
            let _ = std::fs::remove_file(&png);
            let out = home.run_app(&[
                ("HEARTH_TEST_SHOT", screen),
                ("HEARTH_TEST_LOOK", look),
                ("HEARTH_TEST_OUT", png.to_str().unwrap()),
            ]);
            check(&out, &format!("{look} {name}"));
            assert!(is_window_png(&png), "{}: no picture of the window", png.display());
        }
    }
}

/// The review of 1 January 2027: the app was quit while Hearth's page
/// waited, and Allow pressed after that still connected a device.
#[test]
fn quitting_during_a_sign_in_ends_it() {
    let home = Home::new("up-to-date", "allow 10000");
    let png = home.dir.path().join("waiting.png");
    let out = home.run_app(&[("HEARTH_TEST_SHOT", "waiting"), ("HEARTH_TEST_OUT", png.to_str().unwrap())]);
    check(&out, "waiting");
    std::thread::sleep(Duration::from_secs(11));
    let accounts = home.config().join("hearth-desktop/accounts");
    assert!(!accounts.join("a1/settings.json").exists(), "a device was connected after the app was gone");
}
