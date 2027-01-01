//! Settings (plan section 3.5), libadwaita's preferences dialog:
//!
//! - Account: each account (the person, the server, the device, the
//!   folder) with Sign Out (the folder stays), and Add Account.
//! - Folders: selective sync, a checked tree of Hearth's folders.
//! - Network: upload and download limits (none, or KB/s).
//! - General: start at login, notifications, the version.
//!
//! Every change is saved or sent at once (GNOME's settings have no Apply).

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use adw::prelude::*;
use gtk::{gio, glib};
use hearth_core_desktop::hub::AccountStatus;
use hearth_core_desktop::protocol::{FolderLine, Limit, Request};
use hearth_core_desktop::server;

use super::rows::row_icon;
use crate::app::{Shared, said};
use crate::folders::{FolderRow, rows};
use crate::{autostart, format};

/// The settings dialog.
pub(crate) struct Settings {
    pub(crate) dialog: adw::PreferencesDialog,
    accounts: adw::PreferencesPage,
    add_group: adw::PreferencesGroup,
    account_groups: RefCell<Vec<adw::PreferencesGroup>>,
    shown_accounts: RefCell<Option<Vec<(String, String)>>>,
    folders: adw::PreferencesGroup,
    folder_rows: RefCell<Vec<gtk::Widget>>,
    /// The folders as last drawn, and whether they are loading.
    shown_folders: RefCell<Option<Vec<FolderRow>>>,
    loading: Cell<bool>,
    shared: Weak<Shared>,
}

impl Settings {
    pub(crate) fn new(shared: &Rc<Shared>) -> Rc<Settings> {
        let dialog = adw::PreferencesDialog::builder()
            .title("Settings")
            .search_enabled(false)
            // As tall as the window allows: on the narrow window the dialog
            // is a sheet from the bottom, and a short sheet hides the lists.
            .content_height(640)
            .build();

        let accounts = adw::PreferencesPage::builder()
            .name("account")
            .title("Account")
            .icon_name("hearth-person-symbolic")
            .build();
        let add = adw::ButtonRow::builder()
            .title("Add Account")
            .start_icon_name("list-add-symbolic")
            .action_name("app.add-account")
            .build();
        let add_group = adw::PreferencesGroup::new();
        add_group.add(&add);

        let folders_page = adw::PreferencesPage::builder()
            .name("folders")
            .title("Folders")
            .icon_name("hearth-folder-symbolic")
            .build();
        let folders = adw::PreferencesGroup::builder().title("Synced Folders").build();
        folders_page.add(&folders);

        let network =
            adw::PreferencesPage::builder().name("network").title("Network").icon_name("hearth-globe-symbolic").build();
        let general = adw::PreferencesPage::builder()
            .name("general")
            .title("General")
            .icon_name("hearth-settings-symbolic")
            .build();

        dialog.add(&accounts);
        dialog.add(&folders_page);
        dialog.add(&network);
        dialog.add(&general);

        let st = Rc::new(Settings {
            dialog,
            accounts,
            add_group,
            account_groups: RefCell::default(),
            shown_accounts: RefCell::default(),
            folders,
            folder_rows: RefCell::default(),
            shown_folders: RefCell::default(),
            loading: Cell::new(false),
            shared: Rc::downgrade(shared),
        });
        st.network_page(&network);
        st.general_page(&general);
        st
    }

    /// Shows the accounts as last seen, and asks for the folders again.
    pub(crate) fn update(self: &Rc<Self>, statuses: &[AccountStatus]) {
        self.update_accounts(statuses);
        self.load_folders();
    }

    fn update_accounts(&self, statuses: &[AccountStatus]) {
        let key: Vec<(String, String)> = statuses
            .iter()
            .map(|s| (s.account.id.clone(), s.report.as_ref().map(|r| r.device.clone()).unwrap_or_default()))
            .collect();
        if self.shown_accounts.borrow().as_ref() == Some(&key) {
            return;
        }
        // A preferences page has no insert: the groups are put back whole,
        // the accounts in order, then Add Account.
        for g in self.account_groups.take() {
            self.accounts.remove(&g);
        }
        if self.add_group.parent().is_some() {
            self.accounts.remove(&self.add_group);
        }
        let home = glib::home_dir().display().to_string();
        for s in statuses {
            let a = &s.account;
            let group = adw::PreferencesGroup::new();
            let who = adw::ActionRow::builder().title(&a.user).subtitle(server::shown(&a.server)).build();
            who.set_use_markup(false);
            who.add_prefix(&adw::Avatar::builder().size(32).text(&a.user).show_initials(true).build());
            group.add(&who);
            let device = s.report.as_ref().map(|r| r.device.clone()).unwrap_or_else(|| a.device.clone());
            group.add(&info_row("Device", &device));
            group.add(&info_row("Folder", &format::folder_shown(&a.folder, &home)));
            let out = adw::ButtonRow::builder().title("Sign Out").build();
            // Added, not set: the row's own classes stay.
            out.add_css_class("destructive-action");
            let (shared, id, user) = (self.shared.clone(), a.id.clone(), a.user.clone());
            out.connect_activated(move |_| confirm_sign_out(&shared, &id, &user));
            // Sign Out stands apart from the account's details, as GNOME
            // sets a destructive row off.
            let out_group = adw::PreferencesGroup::new();
            out_group.add(&out);
            self.accounts.add(&group);
            self.accounts.add(&out_group);
            self.account_groups.borrow_mut().extend([group, out_group]);
        }
        self.accounts.add(&self.add_group);
        self.shown_accounts.replace(Some(key));
    }

    /// Asks the shown account's service for its folders (off the UI
    /// thread), then draws the tree.
    fn load_folders(self: &Rc<Self>) {
        let Some(shared) = self.shared.upgrade() else { return };
        let Some(s) = shared.selected() else { return };
        if self.loading.replace(true) {
            return;
        }
        let hub = shared.hub.clone();
        let id = s.account.id.clone();
        let st = self.clone();
        glib::spawn_future_local(async move {
            let id2 = id.clone();
            let r = gio::spawn_blocking(move || hub.folders(&id2)).await;
            st.loading.set(false);
            match r {
                Ok(Ok(lines)) => st.draw_folders(&id, &lines),
                Ok(Err(e)) => st.folders_message(&said(&e)),
                Err(_) => st.folders_message("Not running"),
            }
        });
    }

    /// Whether the folders have come from the service (a test run waits
    /// for them before its picture).
    #[cfg(feature = "test-seams")]
    pub(crate) fn folders_shown(&self) -> bool {
        self.shown_folders.borrow().is_some()
    }

    fn folders_message(&self, text: &str) {
        let rows = vec![info_row(text, "").upcast::<gtk::Widget>()];
        self.replace_folder_rows(rows);
        self.shown_folders.replace(None);
    }

    fn draw_folders(&self, id: &str, lines: &[FolderLine]) {
        let tree = rows(lines);
        if self.shown_folders.borrow().as_ref() == Some(&tree) {
            return;
        }
        let made = tree.iter().map(|r| self.folder_row(id, r).upcast::<gtk::Widget>()).collect();
        self.replace_folder_rows(made);
        self.shown_folders.replace(Some(tree));
    }

    fn replace_folder_rows(&self, made: Vec<gtk::Widget>) {
        for r in self.folder_rows.take() {
            self.folders.remove(&r);
        }
        for r in &made {
            self.folders.add(r);
        }
        self.folder_rows.replace(made);
    }

    /// One folder: indented by its depth, a check, its icon and name.
    fn folder_row(&self, id: &str, r: &FolderRow) -> adw::ActionRow {
        let row = adw::ActionRow::builder().title(&r.name).sensitive(r.sensitive).build();
        row.set_use_markup(false);
        if r.waiting {
            row.set_subtitle("Waiting");
        } else if let Some(word) = &r.unknown {
            row.set_subtitle(word);
        }
        let check = gtk::CheckButton::builder().active(r.checked).valign(gtk::Align::Center).build();
        check.update_property(&[gtk::accessible::Property::Label(&r.name)]);
        // Each prefix goes before the ones added earlier: the icon, then
        // the check before it, then the indent first.
        row.add_prefix(&row_icon("hearth-folder-symbolic"));
        row.add_prefix(&check);
        if r.depth > 0 {
            row.add_prefix(&gtk::Box::builder().width_request(24 * r.depth as i32).build());
        }
        row.set_activatable_widget(Some(&check));
        let (shared, id, path) = (self.shared.clone(), id.to_string(), r.path.clone());
        check.connect_toggled(move |c| {
            if let Some(s) = shared.upgrade() {
                let request = if c.is_active() {
                    Request::Include { path: path.clone() }
                } else {
                    Request::Exclude { path: path.clone() }
                };
                s.ask(id.clone(), request);
            }
        });
        row
    }

    /// Network: each limit an expander with its switch and its rate.
    fn network_page(&self, page: &adw::PreferencesPage) {
        let Some(shared) = self.shared.upgrade() else { return };
        let saved = shared.hub.settings().unwrap_or_else(|_| hearth_core_desktop::settings::Settings::first());
        let group = adw::PreferencesGroup::builder().title("Transfer Limits").build();
        let up = limit_row("Limit Upload", saved.upload);
        let down = limit_row("Limit Download", saved.download);
        group.add(&up.0);
        group.add(&down.0);
        page.add(&group);
        // Sent half a second after the last change, so typing a rate is
        // one request.
        let pending: Rc<Cell<Option<glib::SourceId>>> = Rc::default();
        let send = {
            let (shared, up, down) = (self.shared.clone(), up.clone(), down.clone());
            Rc::new(move || {
                let Some(s) = shared.upgrade() else { return };
                let (u, d) = (limit_of(&up), limit_of(&down));
                let hub = s.hub.clone();
                let s2 = s.clone();
                glib::spawn_future_local(async move {
                    if let Ok(Err(e)) = gio::spawn_blocking(move || hub.set_limits(u, d)).await {
                        s2.toast(&said(&e));
                    }
                });
            })
        };
        let later = {
            let pending = pending.clone();
            Rc::new(move || {
                if let Some(id) = pending.take() {
                    id.remove();
                }
                let (send, pending2) = (send.clone(), pending.clone());
                pending.set(Some(glib::timeout_add_local_once(Duration::from_millis(500), move || {
                    pending2.set(None);
                    send();
                })));
            })
        };
        for (expander, spin) in [&up, &down] {
            let l = later.clone();
            expander.connect_enable_expansion_notify(move |_| l());
            let l = later.clone();
            spin.connect_value_notify(move |_| l());
        }
    }

    /// General: start at login, notifications, the version.
    fn general_page(&self, page: &adw::PreferencesPage) {
        let Some(shared) = self.shared.upgrade() else { return };
        let saved = shared.hub.settings().unwrap_or_else(|_| hearth_core_desktop::settings::Settings::first());
        let group = adw::PreferencesGroup::new();
        let login = adw::SwitchRow::builder().title("Start at Login").active(saved.start_at_login).build();
        let notify = adw::SwitchRow::builder().title("Notifications").active(saved.notifications).build();
        group.add(&login);
        group.add(&notify);
        page.add(&group);
        let about = adw::PreferencesGroup::new();
        about.add(&info_row("Version", env!("CARGO_PKG_VERSION")));
        page.add(&about);

        let s = self.shared.clone();
        login.connect_active_notify(move |row| {
            let Some(s) = s.upgrade() else { return };
            let on = row.is_active();
            let r = s
                .hub
                .settings()
                .map_err(|e| said(&e))
                .and_then(|mut set| {
                    set.start_at_login = on;
                    s.hub.save_settings(&set).map_err(|e| said(&e))
                })
                .and_then(|()| autostart::apply(on));
            if let Err(e) = r {
                s.toast(&e);
            }
        });
        let s = self.shared.clone();
        notify.connect_active_notify(move |row| {
            let Some(s) = s.upgrade() else { return };
            let on = row.is_active();
            let r = s.hub.settings().and_then(|mut set| {
                set.notifications = on;
                s.hub.save_settings(&set)
            });
            if let Err(e) = r {
                s.toast(&said(&e));
            }
        });
    }
}

/// A row that shows a value (GNOME's property row: the title small above it).
fn info_row(title: &str, value: &str) -> adw::ActionRow {
    let row = adw::ActionRow::builder().title(title).subtitle(value).build();
    row.set_use_markup(false);
    row.add_css_class("property");
    row
}

/// A limit: an expander whose switch turns it on, with the rate inside.
fn limit_row(title: &str, limit: Limit) -> (adw::ExpanderRow, adw::SpinRow) {
    let rate = format::limit_kib(limit);
    let spin = adw::SpinRow::builder()
        .title("KB/s")
        .adjustment(&gtk::Adjustment::new(
            if rate == 0 { 1024.0 } else { rate as f64 },
            1.0,
            1_000_000.0,
            64.0,
            1024.0,
            0.0,
        ))
        .build();
    let expander = adw::ExpanderRow::builder()
        .title(title)
        .show_enable_switch(true)
        .enable_expansion(rate > 0)
        .expanded(rate > 0)
        .build();
    expander.add_row(&spin);
    (expander, spin)
}

/// The limit an expander and its rate say.
fn limit_of((expander, spin): &(adw::ExpanderRow, adw::SpinRow)) -> Limit {
    if expander.enables_expansion() { Limit::rate(spin.value() as u32).unwrap_or(Limit::None) } else { Limit::None }
}

/// Sign Out asks first: the device is disconnected (the folder stays).
/// One that fails offers to remove the account from this computer alone.
pub(crate) fn confirm_sign_out(shared: &Weak<Shared>, id: &str, user: &str) {
    let Some(s) = shared.upgrade() else { return };
    let Some(w) = s.window() else { return };
    let alert = adw::AlertDialog::builder().heading(format!("Sign Out of {user}?")).build();
    alert.add_responses(&[("cancel", "Cancel"), ("out", "Sign Out")]);
    alert.set_response_appearance("out", adw::ResponseAppearance::Destructive);
    alert.set_default_response(Some("cancel"));
    alert.set_close_response("cancel");
    let (s2, id) = (s.clone(), id.to_string());
    alert.connect_response(Some("out"), move |_, _| sign_out(&s2, &id));
    present(&alert, &w);
}

fn sign_out(shared: &Rc<Shared>, id: &str) {
    let (hub, id, s) = (shared.hub.clone(), id.to_string(), shared.clone());
    glib::spawn_future_local(async move {
        let to = id.clone();
        if let Ok(Err(e)) = gio::spawn_blocking(move || hub.sign_out(&to)).await {
            sign_out_failed(&s, &id, &said(&e));
        }
        s.ask_now();
    });
}

/// Why a Sign Out failed, and what can be done.
fn sign_out_failed(shared: &Rc<Shared>, id: &str, why: &str) {
    let Some(w) = shared.window() else { return };
    let alert = adw::AlertDialog::builder()
        .heading("Sign Out Failed")
        .body(format!(
            "{why}\n\nThe files stay in the folder. \
             The device can still be removed in Hearth's Settings, under Devices."
        ))
        .build();
    // Shown one under another, the first at the bottom.
    alert.add_responses(&[("remove", "Remove from This Computer"), ("cancel", "Cancel"), ("again", "Try Again")]);
    alert.set_response_appearance("remove", adw::ResponseAppearance::Destructive);
    alert.set_default_response(Some("cancel"));
    alert.set_close_response("cancel");
    let (s, id) = (shared.clone(), id.to_string());
    let (s2, id2) = (s.clone(), id.clone());
    alert.connect_response(Some("again"), move |_, _| sign_out(&s2, &id2));
    alert.connect_response(Some("remove"), move |_, _| {
        let (hub, id, s2) = (s.hub.clone(), id.clone(), s.clone());
        glib::spawn_future_local(async move {
            if let Ok(Err(e)) = gio::spawn_blocking(move || hub.remove_account(&id)).await {
                s2.toast(&said(&e));
            }
            s2.ask_now();
        });
    });
    present(&alert, &w);
}

/// Shows `alert` over Settings when that is open, else over the window.
fn present(alert: &adw::AlertDialog, w: &super::Window) {
    let parent: gtk::Widget = match w.settings.borrow().as_ref() {
        Some(st) => st.dialog.clone().upcast(),
        None => w.window.clone().upcast(),
    };
    alert.present(Some(&parent));
}
