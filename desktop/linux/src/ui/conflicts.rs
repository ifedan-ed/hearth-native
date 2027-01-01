//! Conflicts (plan section 3.4): each conflict copy beside its original,
//! with the device and time read from the copy's name; Open Both, Show in
//! Folder, Keep This Copy (the original goes to the trash, the copy takes
//! its name) and Keep Both (the copy loses its conflict marker). Where the
//! service does not say which file the original is, the copy stands alone,
//! with Open, Show in Folder and Keep Both.
//!
//! Settling is a change of files in the synced folder, which the service
//! then syncs as any other change; the app does it with GIO (the trash is
//! the desktop's own) off the UI thread.

use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use adw::prelude::*;
use gtk::{gio, glib};
use hearth_core_desktop::conflict::{self, ConflictCopy};
use hearth_core_desktop::hub::AccountStatus;
use hearth_core_desktop::protocol::OriginalLine;

use super::rows::{Section, column, icon_button, page, row_icon};
use crate::app::Shared;

/// The copies and their originals, as the page last drew them.
type Shown = (Vec<String>, Vec<OriginalLine>);

/// The Conflicts page of the account shown.
pub(crate) struct Conflicts {
    pub(crate) page: adw::NavigationPage,
    col: gtk::Box,
    shown: std::cell::RefCell<Option<Shown>>,
    groups: std::cell::RefCell<Vec<adw::PreferencesGroup>>,
    shared: Weak<Shared>,
}

impl Conflicts {
    pub(crate) fn new(shared: &Rc<Shared>) -> Rc<Conflicts> {
        let col = column();
        let (page, _) = page("Conflicts", "conflicts", &col);
        Rc::new(Conflicts {
            page,
            col,
            shown: Default::default(),
            groups: Default::default(),
            shared: Rc::downgrade(shared),
        })
    }

    /// Shows account `s`'s conflict copies; back to the panel when none
    /// is left.
    pub(crate) fn update(&self, s: &AccountStatus) {
        let Some(r) = &s.report else { return };
        if r.conflicts.is_empty() {
            if let Some(w) = self.shared.upgrade().and_then(|s| s.window())
                && w.showing("conflicts")
            {
                w.back_to_panel();
            }
            return;
        }
        let now = (r.conflicts.clone(), r.originals.clone());
        if self.shown.borrow().as_ref() == Some(&now) {
            return;
        }
        for g in self.groups.take() {
            self.col.remove(&g);
        }
        let root = PathBuf::from(&r.root);
        for path in &r.conflicts {
            let g = match conflict::read(&root, path, &r.originals) {
                Some(copy) => self.copy_group(&root, copy),
                // A name the app cannot read: shown as it is, with Show in Folder.
                None => {
                    let section: Section<String> = Section::new("");
                    let shared = self.shared.clone();
                    let file = root.join(path);
                    section.show(std::slice::from_ref(path), |p| file_row(p, "", &file, &shared));
                    section.group
                }
            };
            self.col.append(&g);
            self.groups.borrow_mut().push(g);
        }
        self.shown.replace(Some(now));
    }

    /// Draws every copy again at the next report.
    pub(crate) fn again(&self) {
        self.shown.take();
    }

    /// One conflict: its original and the copy, and the two ways to settle it.
    fn copy_group(&self, root: &Path, copy: ConflictCopy) -> adw::PreferencesGroup {
        let original = copy.original.as_ref().map(|o| root.join(o));
        let shown = copy.original.as_ref().unwrap_or(&copy.name);
        let (folder, name) = shown.rsplit_once('/').unwrap_or(("", shown));
        let copy_file = root.join(&copy.path);
        let group = adw::PreferencesGroup::builder()
            .title(glib::markup_escape_text(name).as_str())
            .description(glib::markup_escape_text(if folder.is_empty() { "Hearth" } else { folder }).as_str())
            .build();
        let open = gtk::Button::builder()
            .label(if original.is_some() { "Open Both" } else { "Open" })
            .valign(gtk::Align::Center)
            .css_classes(["flat"])
            .build();
        let both: Vec<gio::File> = original.iter().chain([&copy_file]).map(gio::File::for_path).collect();
        let s = self.shared.clone();
        open.connect_clicked(move |_| {
            if let Some(s) = s.upgrade() {
                both.iter().for_each(|f| s.launch_file(f, false));
            }
        });
        group.set_header_suffix(Some(&open));
        if let Some(original) = &original {
            group.add(&file_row("Original", "", original, &self.shared));
        }
        group.add(&file_row(&format!("Copy from {}", copy.device), &made_text(copy.made), &copy_file, &self.shared));

        let keep_both = gtk::Button::builder().label("Keep Both").css_classes(["pill"]).build();
        let buttons = gtk::Box::builder().spacing(12).halign(gtk::Align::End).margin_top(12).build();
        buttons.append(&keep_both);
        group.add(&buttons);

        let (s, root2, c) = (self.shared.clone(), root.to_path_buf(), copy.clone());
        let b = buttons.downgrade();
        keep_both.connect_clicked(move |_| {
            if let Some(b) = b.upgrade() {
                settle(&s, &b, Settle::KeepBoth, &root2, &c);
            }
        });
        if original.is_some() {
            let keep_copy =
                gtk::Button::builder().label("Keep This Copy").css_classes(["pill", "suggested-action"]).build();
            let (s, root2, c) = (self.shared.clone(), root.to_path_buf(), copy);
            let b = buttons.downgrade();
            keep_copy.connect_clicked(move |_| {
                if let Some(b) = b.upgrade() {
                    settle(&s, &b, Settle::KeepCopy, &root2, &c);
                }
            });
            buttons.append(&keep_copy);
        }
        group
    }
}

/// When the copy's version was made, as the device's wall clock wrote it
/// (`made` is that clock's seconds, so it is formatted without a zone).
fn made_text(made: i64) -> String {
    glib::DateTime::from_unix_utc(made).and_then(|t| t.format("%Y-%m-%d %H:%M")).map(String::from).unwrap_or_default()
}

/// A file's row: its title and subtitle, Show in Folder.
fn file_row(title: &str, subtitle: &str, file: &Path, shared: &Weak<Shared>) -> gtk::Widget {
    let row = adw::ActionRow::builder().title(title).subtitle(subtitle).activatable(false).build();
    row.set_use_markup(false);
    row.add_prefix(&row_icon("hearth-document-symbolic"));
    let show = icon_button("hearth-folder-open-symbolic", "Show in Folder");
    let (s, f) = (shared.clone(), gio::File::for_path(file));
    show.connect_clicked(move |_| {
        if let Some(s) = s.upgrade() {
            s.launch_file(&f, true);
        }
    });
    row.add_suffix(&show);
    row.upcast()
}

/// The two ways to settle a conflict.
#[derive(Clone, Copy)]
enum Settle {
    KeepCopy,
    KeepBoth,
}

/// Settles `copy` off the UI thread, its `buttons` off from then on (the
/// service lists the copy until it has synced the change), unless that
/// fails; then asks the service again.
fn settle(shared: &Weak<Shared>, buttons: &gtk::Box, how: Settle, root: &Path, copy: &ConflictCopy) {
    let Some(s) = shared.upgrade() else { return };
    buttons.set_sensitive(false);
    let (root, copy, buttons) = (root.to_path_buf(), copy.clone(), buttons.clone());
    glib::spawn_future_local(async move {
        let done = gio::spawn_blocking(move || settle_files(how, &root, &copy)).await;
        let failed = match done {
            Ok(Ok(())) => None,
            Ok(Err(e)) => Some(e),
            Err(_) => Some("The files could not be changed".into()),
        };
        if let Some(e) = failed {
            s.toast(&e);
            // Drawn again from the files as they are now.
            if let Some(w) = s.window() {
                w.conflicts_again();
            }
            buttons.set_sensitive(true);
        }
        s.ask_now();
    });
}

/// The file changes of settling: Keep This Copy gives the copy its
/// original's name and then sends the original to the trash; Keep Both
/// renames the copy after its device.
fn settle_files(how: Settle, root: &Path, copy: &ConflictCopy) -> Result<(), String> {
    match how {
        Settle::KeepCopy => {
            let replaced = conflict::take_place(root, copy).map_err(|e| e.to_string())?;
            gio::File::for_path(root.join(replaced)).trash(gio::Cancellable::NONE).map_err(|e| e.to_string())
        }
        Settle::KeepBoth => conflict::keep_both(root, copy).map(drop).map_err(|e| e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn copy_in(root: &Path) -> ConflictCopy {
        std::fs::create_dir_all(root.join("Docs")).unwrap();
        std::fs::write(root.join("Docs/Report.docx"), "mine").unwrap();
        std::fs::write(root.join("Docs/Report (conflict laptop, 2026-12-04 09.12.41).docx"), "theirs").unwrap();
        let path = "Docs/Report (conflict laptop, 2026-12-04 09.12.41).docx";
        let original = OriginalLine { copy: path.into(), original: "Docs/Report.docx".into() };
        conflict::read(root, path, &[original]).unwrap()
    }

    #[test]
    fn keep_both_renames_the_copy_after_its_device() {
        let dir = tempfile::tempdir().unwrap();
        let c = copy_in(dir.path());
        settle_files(Settle::KeepBoth, dir.path(), &c).unwrap();
        assert_eq!(std::fs::read_to_string(dir.path().join("Docs/Report (laptop).docx")).unwrap(), "theirs");
        assert_eq!(std::fs::read_to_string(dir.path().join("Docs/Report.docx")).unwrap(), "mine");
    }

    #[test]
    fn keep_this_copy_puts_the_copy_in_the_originals_place() {
        let dir = tempfile::tempdir().unwrap();
        let c = copy_in(dir.path());
        // The trash is the desktop's: it may refuse a test's folder, and
        // then the original is still beside the copy that took its place.
        let trashed = settle_files(Settle::KeepCopy, dir.path(), &c).is_ok();
        assert_eq!(std::fs::read_to_string(dir.path().join("Docs/Report.docx")).unwrap(), "theirs");
        assert!(!dir.path().join(&c.path).exists());
        let replaced = std::fs::read_to_string(dir.path().join("Docs/Report (replaced).docx"));
        assert_eq!(replaced.ok().as_deref(), if trashed { None } else { Some("mine") });
    }

    #[test]
    fn keep_both_takes_the_next_number_when_the_name_is_taken() {
        let dir = tempfile::tempdir().unwrap();
        let c = copy_in(dir.path());
        std::fs::write(dir.path().join("Docs/Report (laptop).docx"), "older").unwrap();
        settle_files(Settle::KeepBoth, dir.path(), &c).unwrap();
        assert_eq!(std::fs::read_to_string(dir.path().join("Docs/Report (laptop 2).docx")).unwrap(), "theirs");
    }

    #[test]
    fn the_copys_time_is_the_wall_clock_it_names() {
        let c = conflict::parse("Report (conflict laptop, 2026-12-04 09.12.41).docx", &[]).unwrap();
        assert_eq!(made_text(c.made), "2026-12-04 09:12");
    }
}
