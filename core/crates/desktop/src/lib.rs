//! hearth-core-desktop: what Hearth's desktop apps (WinUI on Windows,
//! SwiftUI on the Mac, GTK on Linux) share below their drawing
//! (docs/plans/desktop.md, section 4).
//!
//! The apps draw and ask; the sync service (hearth-sync, one per account)
//! syncs. Nothing here touches the engine, its database or its token:
//! the app reaches the service only through its control endpoint
//! ([`link`]) and its commands ([`service`], [`connect`]). [`hub`] puts
//! them together for the Linux app, which links this crate as Rust. Not
//! linked into the phone apps.

pub mod accounts;
pub mod conflict;
pub mod connect;
pub mod hub;
pub mod link;
pub mod protocol;
pub mod qr;
mod saved;
pub mod server;
pub mod service;
pub mod settings;
pub mod tray;
pub mod updates;

pub use saved::SavedError;

// The scaffolding of the types above, for hearth-core-desktop-ffi.
#[cfg(feature = "ffi")]
uniffi::setup_scaffolding!();
