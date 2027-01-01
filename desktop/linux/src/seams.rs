//! The test runner's settings, in a `test-seams` build only (never in a
//! release): the app drives itself to one screen, renders its own window
//! to a PNG and ends (the screenshots), or measures itself (the budgets).
//!
//! - HEARTH_TEST_SHOT: the screen (`signin`, `waiting`, `denied`, `panel`,
//!   `attention`, `conflicts`, `settings-account`, `settings-folders`,
//!   `settings-network`, `settings-general`), written to HEARTH_TEST_OUT.
//! - HEARTH_TEST_PRESS: with the shot `conflicts` or `attention`, the button
//!   pressed after the picture (`Keep Both`, `Allow`...); the app ends once
//!   the service has nothing left to ask there. With `settings-account`,
//!   `Remove from This Computer`, after a Sign Out that fails.
//! - HEARTH_TEST_BUDGET=panel: started in the background, the app is
//!   activated once the service has answered and writes the milliseconds
//!   from activation to the panel's first painted frame to HEARTH_TEST_OUT.
//! - HEARTH_TEST_BUDGET=idle: the window is closed once the service has
//!   answered, and after a while the app writes its resident memory (KiB)
//!   to HEARTH_TEST_OUT.
//! - HEARTH_TEST_LOOK: `light`, `dark` or `large` (light with GNOME's
//!   largest text, 1.5 times), for every mode.
//!
//! - HEARTH_TEST_INSTANCES: a file where the primary instance writes one
//!   line per start it handles (`window` or `hidden`), its own and the
//!   ones later starts hand it, and ends after the third (the
//!   two-launches test).
//!
//! Each mode is explicit; a test-seams build with none of them runs as
//! the app does (the tray included).

use std::cell::Cell;
use std::io::Write as _;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::glib;

use crate::app::Shared;

/// What the test runner asked for.
pub(crate) struct Seams {
    shot: Option<String>,
    press: Option<String>,
    budget: Option<String>,
    look: Option<String>,
    out: Option<PathBuf>,
    instances: Option<PathBuf>,
    /// Starts handled so far (HEARTH_TEST_INSTANCES).
    starts: Cell<u32>,
}

impl Seams {
    pub(crate) fn from_env() -> Seams {
        let var = |n: &str| std::env::var(n).ok().filter(|v| !v.is_empty());
        Seams {
            shot: var("HEARTH_TEST_SHOT"),
            press: var("HEARTH_TEST_PRESS"),
            budget: var("HEARTH_TEST_BUDGET"),
            look: var("HEARTH_TEST_LOOK"),
            out: var("HEARTH_TEST_OUT").map(PathBuf::from),
            instances: var("HEARTH_TEST_INSTANCES").map(PathBuf::from),
            starts: Cell::new(0),
        }
    }

    /// Notes a start the app handled; ends the app after the third.
    pub(crate) fn note_start(&self, shared: &Rc<Shared>, hidden: bool) {
        let Some(file) = &self.instances else { return };
        let line = if hidden { "hidden\n" } else { "window\n" };
        let written = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(file)
            .and_then(|mut f| f.write_all(line.as_bytes()));
        if let Err(e) = written {
            eprintln!("hearth-desktop test run: {e}");
            std::process::exit(1);
        }
        self.starts.set(self.starts.get() + 1);
        if self.starts.get() == 3 {
            let shared = shared.clone();
            glib::idle_add_local_once(move || shared.quit());
        }
    }

    /// Whether the run draws or measures this process.
    pub(crate) fn driven(&self) -> bool {
        self.shot.is_some() || self.budget.is_some()
    }

    /// No tray in a driven run (no panel to show it, and no session bus).
    pub(crate) fn tray(&self) -> bool {
        !self.driven()
    }

    /// The panel's budget starts in the background, as the login entry does.
    pub(crate) fn starts_hidden(&self) -> bool {
        self.budget.as_deref() == Some("panel")
    }
}

/// Applies the look and starts the driven run, if one was asked for.
pub(crate) fn start(shared: &Rc<Shared>) {
    let s = &shared.seams;
    if let Some(look) = &s.look {
        apply_look(look);
    }
    if !s.driven() {
        return;
    }
    let shared = shared.clone();
    glib::spawn_future_local(async move {
        let r = drive(&shared).await;
        if let Err(e) = r {
            eprintln!("hearth-desktop test run: {e}");
            std::process::exit(1);
        }
        shared.quit();
    });
}

/// GNOME's look under a bare X server: Cantarell, the close button alone,
/// no animations (a picture never catches one half done), and the asked
/// colour scheme and text size.
fn apply_look(look: &str) {
    let settings = gtk::Settings::default().expect("a display");
    settings.set_gtk_font_name(Some("Cantarell 11"));
    settings.set_gtk_decoration_layout(Some(":close"));
    settings.set_gtk_enable_animations(false);
    let style = adw::StyleManager::default();
    match look {
        "dark" => style.set_color_scheme(adw::ColorScheme::ForceDark),
        "light" => style.set_color_scheme(adw::ColorScheme::ForceLight),
        "large" => {
            style.set_color_scheme(adw::ColorScheme::ForceLight);
            // 96 dpi times 1.5, in GTK's 1/1024 units.
            settings.set_gtk_xft_dpi(96 * 1024 * 3 / 2);
        }
        other => {
            eprintln!("HEARTH_TEST_LOOK: unknown look {other}");
            std::process::exit(2);
        }
    }
}

async fn drive(shared: &Rc<Shared>) -> Result<(), String> {
    let s = &shared.seams;
    let out = s.out.clone().ok_or("HEARTH_TEST_OUT is not set")?;
    until("the first status", || shared.asked_once.get()).await?;
    if let Some(budget) = s.budget.clone() {
        return match budget.as_str() {
            "panel" => panel_budget(shared, &out).await,
            "idle" => idle_memory(shared, &out).await,
            other => Err(format!("HEARTH_TEST_BUDGET: unknown budget {other}")),
        };
    }
    let screen = s.shot.clone().unwrap_or_default();
    let w = shared.window().ok_or("no window")?;
    let reported = || shared.selected().is_some_and(|a| a.report.is_some());
    match screen.as_str() {
        "signin" => until("sign-in", || w.showing("signin")).await?,
        "waiting" | "denied" => {
            until("sign-in", || w.showing("signin")).await?;
            w.signin.server.set_text("hearth.example");
            w.signin.submit("hearth.example");
            until("the grant", || w.showing("waiting")).await?;
            if screen == "denied" {
                until("the answer", || w.showing("signin")).await?;
            }
        }
        "panel" => until("the panel", reported).await?,
        "attention" => {
            until("the panel", reported).await?;
            w.show_attention();
        }
        "conflicts" => {
            until("the panel", reported).await?;
            w.show_conflicts();
        }
        page if page.starts_with("settings-") => {
            until("the panel", reported).await?;
            shared.show_settings(Some(&page["settings-".len()..]));
            // The folders come from the service.
            if page == "settings-folders" {
                until("the folders", || folders_drawn(&w)).await?;
            }
        }
        other => return Err(format!("HEARTH_TEST_SHOT: unknown screen {other}")),
    }
    // Two frames for the layout to settle, then the picture.
    pause(Duration::from_millis(400)).await;
    save(&w.window, &out)?;
    let Some(label) = &s.press else { return Ok(()) };
    if screen == "settings-account" {
        let a = shared.selected().ok_or("no account")?.account;
        crate::ui::confirm_sign_out(&Rc::downgrade(shared), &a.id, &a.user);
        until("Sign Out", || button(w.window.upcast_ref(), "Sign Out").is_some()).await?;
        button(w.window.upcast_ref(), "Sign Out").ok_or("no Sign Out")?.emit_clicked();
        until(label, || button(w.window.upcast_ref(), label).is_some()).await?;
        pause(Duration::from_millis(400)).await;
        save(&w.window, &out)?;
        // Try Again fails again, in a dialog of its own.
        let again = button(w.window.upcast_ref(), "Try Again").ok_or("no Try Again")?;
        again.emit_clicked();
        until("the second failure", || button(w.window.upcast_ref(), "Try Again").is_some_and(|b| b != again)).await?;
        button(w.window.upcast_ref(), label).ok_or("no button")?.emit_clicked();
        return until("the account's end", || shared.statuses().is_empty()).await;
    }
    let button = button(w.window.upcast_ref(), label).ok_or_else(|| format!("no button {label}"))?;
    button.emit_clicked();
    until(&format!("the end of {label}"), || {
        shared.selected().and_then(|a| a.report).is_some_and(|r| match screen.as_str() {
            "conflicts" => r.conflicts.is_empty(),
            _ => r.mass_change.is_empty(),
        })
    })
    .await
}

/// The button named `label` that can be pressed now, in `from`.
fn button(from: &gtk::Widget, label: &str) -> Option<gtk::Button> {
    if let Some(b) = from.downcast_ref::<gtk::Button>()
        && b.label().as_deref() == Some(label)
        && b.is_mapped()
        && b.is_sensitive()
    {
        return Some(b.clone());
    }
    let mut child = from.first_child();
    while let Some(c) = child {
        if let Some(b) = button(&c, label) {
            return Some(b);
        }
        child = c.next_sibling();
    }
    None
}

/// Whether Settings' Folders shows rows from the service.
fn folders_drawn(w: &crate::ui::Window) -> bool {
    w.settings.borrow().as_ref().is_some_and(|s| s.folders_shown())
}

/// The panel within 150 ms of activation (plan section 7): measured from
/// the activation to the end of the first frame painted with the panel.
async fn panel_budget(shared: &Rc<Shared>, out: &std::path::Path) -> Result<(), String> {
    until("a report", || shared.selected().is_some_and(|a| a.report.is_some())).await?;
    // Settled in the background, as after login.
    pause(Duration::from_millis(500)).await;
    let (tx, rx) = async_channel::bounded::<Instant>(1);
    let t0 = Instant::now();
    shared.app.activate();
    let w = shared.window().ok_or("the activation made no window")?;
    let clock = loop {
        if let Some(c) = w.window.frame_clock() {
            break c;
        }
        pause(Duration::from_millis(1)).await;
    };
    let handler = clock.connect_after_paint(move |_| {
        let _ = tx.try_send(Instant::now());
    });
    let t1 = rx.recv().await.map_err(|e| e.to_string())?;
    clock.disconnect(handler);
    if !w.showing("panel") {
        return Err("the first frame was not the panel".into());
    }
    let ms = (t1 - t0).as_secs_f64() * 1000.0;
    std::fs::write(out, format!("{ms:.1}\n")).map_err(|e| e.to_string())
}

/// The memory with the window closed (plan section 7: under 60 MB).
async fn idle_memory(shared: &Rc<Shared>, out: &std::path::Path) -> Result<(), String> {
    until("a report", || shared.selected().is_some_and(|a| a.report.is_some())).await?;
    let w = shared.window().ok_or("no window")?;
    w.window.close();
    drop(w);
    // Several status rounds with the window closed.
    pause(Duration::from_secs(8)).await;
    let status = std::fs::read_to_string("/proc/self/status").map_err(|e| e.to_string())?;
    let kib = status
        .lines()
        .find_map(|l| l.strip_prefix("VmRSS:"))
        .and_then(|v| v.trim().trim_end_matches("kB").trim().parse::<u64>().ok())
        .ok_or("no VmRSS")?;
    // The parts beside the total, for whoever reads the result.
    let parts: Vec<&str> = status.lines().filter(|l| l.starts_with("Rss")).collect();
    // The biggest mappings, so a budget that breaks says what grew.
    let smaps = std::fs::read_to_string("/proc/self/smaps").unwrap_or_default();
    let mut per: std::collections::HashMap<String, u64> = Default::default();
    let mut cur = String::new();
    for l in smaps.lines() {
        if l.contains('-') && l.split_whitespace().count() >= 5 && !l.starts_with(char::is_uppercase) {
            cur = l.split_whitespace().nth(5).unwrap_or("[anon]").to_string();
        } else if let Some(v) = l.strip_prefix("Rss:") {
            *per.entry(cur.clone()).or_default() += v.trim().trim_end_matches("kB").trim().parse::<u64>().unwrap_or(0);
        }
    }
    let mut v: Vec<_> = per.into_iter().collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.1));
    let diag: Vec<String> = v.iter().take(8).map(|(k, n)| format!("{n} {k}")).collect();
    std::fs::write(out, format!("{kib}\n{}\n{}\n", parts.join("; "), diag.join("\n"))).map_err(|e| e.to_string())
}

async fn pause(d: Duration) {
    glib::timeout_future(d).await;
}

/// Waits until `ready`, at most a minute.
async fn until(what: &str, ready: impl Fn() -> bool) -> Result<(), String> {
    let end = Instant::now() + Duration::from_secs(60);
    while !ready() {
        if Instant::now() > end {
            return Err(format!("{what} never came"));
        }
        pause(Duration::from_millis(20)).await;
    }
    Ok(())
}

/// Renders the window as the app draws it (GTK draws its own title bar,
/// so this is the whole window) and writes it as a PNG.
fn save(window: &adw::ApplicationWindow, out: &std::path::Path) -> Result<(), String> {
    let (w, h) = (window.width(), window.height());
    let paintable = gtk::WidgetPaintable::new(Some(window));
    let snapshot = gtk::Snapshot::new();
    paintable.snapshot(&snapshot, w as f64, h as f64);
    let node = snapshot.to_node().ok_or("nothing was drawn")?;
    let renderer = window.renderer().ok_or("the window has no renderer")?;
    let bounds = gtk::graphene::Rect::new(0.0, 0.0, w as f32, h as f32);
    let texture = renderer.render_texture(node, Some(&bounds));
    texture.save_to_png(out).map_err(|e| e.to_string())
}
