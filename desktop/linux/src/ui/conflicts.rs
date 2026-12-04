//! Conflicts (plan section 3.4): each conflict copy beside its original,
//! with the device and time read from the copy's name; Open Both, Show in
//! Folder, Keep This Copy (the original goes to the trash, the copy takes
//! its name) and Keep Both (the copy loses its conflict marker).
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

use super::rows::{Section, column, icon_button, page, row_icon};
use crate::app::Shared;

/// The Conflicts page of the account shown.
pub(crate) struct Conflicts {
    pub(crate) page: adw::NavigationPage,
    col: gtk::Box,
    shown: std::cell::RefCell<Option<Vec<String>>>,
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
        if self.shown.borrow().as_ref() == Some(&r.conflicts) {
            return;
        }
        for g in self.groups.take() {
            self.col.remove(&g);
        }
        let root = PathBuf::from(&s.account.folder);
        for path in &r.conflicts {
            let g = match conflict::parse(path) {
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
        self.shown.replace(Some(r.conflicts.clone()));
    }

    /// One conflict: its original and the copy, and the two ways to settle it.
    fn copy_group(&self, root: &Path, copy: ConflictCopy) -> adw::PreferencesGroup {
        let original = root.join(&copy.original);
        let (folder, name) = copy.original.rsplit_once('/').unwrap_or(("", &copy.original));
        let copy_file = root.join(&copy.path);
        let group = adw::PreferencesGroup::builder()
            .title(glib::markup_escape_text(name).as_str())
            .description(glib::markup_escape_text(if folder.is_empty() { "Hearth" } else { folder }).as_str())
            .build();
        let open_both =
            gtk::Button::builder().label("Open Both").valign(gtk::Align::Center).css_classes(["flat"]).build();
        let (s, a, b) = (self.shared.clone(), gio::File::for_path(&original), gio::File::for_path(&copy_file));
        open_both.connect_clicked(move |_| {
            if let Some(s) = s.upgrade() {
                s.launch_file(&a, false);
                s.launch_file(&b, false);
            }
        });
        group.set_header_suffix(Some(&open_both));
        group.add(&file_row("Original", "", &original, &self.shared));
        group.add(&file_row(&format!("Copy from {}", copy.device), &made_text(copy.made), &copy_file, &self.shared));

        let keep_both = gtk::Button::builder().label("Keep Both").css_classes(["pill"]).build();
        let keep_copy =
            gtk::Button::builder().label("Keep This Copy").css_classes(["pill", "suggested-action"]).build();
        let buttons = gtk::Box::builder().spacing(12).halign(gtk::Align::End).margin_top(12).build();
        buttons.append(&keep_both);
        buttons.append(&keep_copy);
        group.add(&buttons);

        let (s, root2, c) = (self.shared.clone(), root.to_path_buf(), copy.clone());
        keep_both.connect_clicked(move |_| settle(&s, Settle::KeepBoth, &root2, &c));
        let (s, root2, c) = (self.shared.clone(), root.to_path_buf(), copy);
        keep_copy.connect_clicked(move |_| settle(&s, Settle::KeepCopy, &root2, &c));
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

/// Settles `copy` off the UI thread, then asks the service again (it
/// lists the copy until it has synced the change).
fn settle(shared: &Weak<Shared>, how: Settle, root: &Path, copy: &ConflictCopy) {
    let Some(s) = shared.upgrade() else { return };
    let (root, copy) = (root.to_path_buf(), copy.clone());
    glib::spawn_future_local(async move {
        let done = gio::spawn_blocking(move || settle_files(how, &root, &copy)).await;
        match done {
            Ok(Ok(())) => {}
            Ok(Err(e)) => s.toast(&e),
            Err(_) => s.toast("The files could not be changed"),
        }
        s.ask_now();
    });
}

/// The file changes of settling: Keep This Copy sends the original to the
/// trash and gives the copy its name; Keep Both renames the copy after
/// its device.
fn settle_files(how: Settle, root: &Path, copy: &ConflictCopy) -> Result<(), String> {
    let copy_path = root.join(&copy.path);
    match how {
        Settle::KeepCopy => {
            let original = root.join(&copy.original);
            if original.exists() {
                gio::File::for_path(&original).trash(gio::Cancellable::NONE).map_err(|e| e.to_string())?;
            }
            std::fs::rename(&copy_path, &original).map_err(|e| e.to_string())
        }
        Settle::KeepBoth => {
            // The first of "(laptop)", "(laptop 2)"... not taken.
            let kept = (1..).map(|n| root.join(conflict::kept_name(copy, n))).find(|p| !p.exists());
            let kept = kept.ok_or("no free name")?;
            std::fs::rename(&copy_path, kept).map_err(|e| e.to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn copy_in(root: &Path) -> ConflictCopy {
        std::fs::create_dir_all(root.join("Docs")).unwrap();
        std::fs::write(root.join("Docs/Report.docx"), "mine").unwrap();
        std::fs::write(root.join("Docs/Report (conflict laptop, 2026-12-04 09.12.41).docx"), "theirs").unwrap();
        conflict::parse("Docs/Report (conflict laptop, 2026-12-04 09.12.41).docx").unwrap()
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
        // The original is gone already: only the rename is left to do
        // (the trash itself is the desktop's, not tested here).
        let c = copy_in(dir.path());
        std::fs::remove_file(dir.path().join("Docs/Report.docx")).unwrap();
        settle_files(Settle::KeepCopy, dir.path(), &c).unwrap();
        assert_eq!(std::fs::read_to_string(dir.path().join("Docs/Report.docx")).unwrap(), "theirs");
        assert_eq!(std::fs::read_dir(dir.path().join("Docs")).unwrap().count(), 1);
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
        let c = conflict::parse("Report (conflict laptop, 2026-12-04 09.12.41).docx").unwrap();
        assert_eq!(made_text(c.made), "2026-12-04 09:12");
    }
}
