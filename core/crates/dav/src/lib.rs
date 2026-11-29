//! hearth-core-dav: contacts, calendars and tasks over CardDAV and
//! CalDAV, for the platform's own address book and calendar.
//!
//! Android has no built-in CardDAV or CalDAV account, so the app
//! registers its own system account whose sync adapters call this crate:
//! the client ([`client`]), vCard ([`vcard`]) and iCalendar ([`ical`])
//! read into the fields the platform's stores hold and written back
//! without losing what they do not hold, and the two-way sync of one
//! collection ([`sync`]) with ETag conditions, three-way merges and
//! sync tokens. Apple's platforms have such accounts built in; the app
//! installs a configuration profile there and this crate is not needed.
//!
//! The account is reached with an app password made for the device
//! (Hearth's native-dav-account-create), never the person's password.

pub mod client;
pub mod ical;
pub mod sync;
pub mod vcard;
pub mod vobject;
pub mod xml;

/// The PRODID of resources made on the device.
pub const PRODID: &str = "-//Hearth//Hearth for devices//EN";

pub use client::{Client, Collection, Credentials, Error, Kind};
pub use sync::{Item, LocalChange, Outcome, Remote, Sync, Uploaded, Want};
