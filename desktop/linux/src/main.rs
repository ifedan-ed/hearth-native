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
    // GTK's own renderer (cairo), never OpenGL or Vulkan: the app lives in
    // the background all day, and loading the GL driver (Mesa's alone maps
    // some 60 MB, LLVM included) took it from 50 MB to 130 MB resident
    // with its window closed (plan section 7's budget: under 60 MB). Its
    // few lists and bars draw well within the panel's 150 ms on the CPU.
    // SAFETY: nothing else runs yet (no thread has been started), so no
    // other code can be reading the environment while it is changed.
    unsafe { std::env::set_var("GDK_DISABLE", "gl,vulkan") };
    gtk::gio::resources_register_include!("hearth-desktop.gresource").expect("the app's resources are built in");
    let background = std::env::args().skip(1).any(|a| a == "--background");
    app::run(background)
}
