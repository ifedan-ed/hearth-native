//! Hearth Desktop for Linux (docs/plans/desktop.md): a GTK 4 and
//! libadwaita app around Hearth's sync service. The service syncs; this
//! app draws its state (the tray icon and the window), signs devices in,
//! and holds the settings. It reaches the service only through
//! hearth-core-desktop (its control socket and its commands).
//!
//! `--background` starts it with the tray alone (the login entry does);
//! any other start shows the window.

mod app;
mod autostart;
mod config;
mod folders;
mod format;
#[cfg(feature = "test-seams")]
mod seams;
mod tray;
mod ui;

fn main() -> gtk::glib::ExitCode {
    gtk::gio::resources_register_include!("hearth-desktop.gresource").expect("the app's resources are built in");
    let background = std::env::args().skip(1).any(|a| a == "--background");
    app::run(background)
}
