//! Sign in (plan section 3.1): the Server field (empty at first, the last
//! server offered after), the folder (`~/Hearth` by default, Change...
//! through the desktop's own folder chooser), Continue. Then the grant:
//! Hearth's page opens in the browser (passwords, second factors and
//! passkeys stay there) and the window shows the page's QR code for a
//! phone that is signed in, the code when Hearth gives one, Open Browser
//! Again and Cancel. Allowed: the panel. Denied, expired or failed: back
//! to the form, with the reason in a toast.
//!
//! The service carries out the grant (`connect --events`); its events are
//! read on a thread of their own and handed to the UI's loop.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use adw::prelude::*;
use gtk::{gio, glib};
use hearth_core_desktop::connect::Canceller;
use hearth_core_desktop::hub::HubError;
use hearth_core_desktop::protocol::ConnectEvent;
use hearth_core_desktop::server;

use super::qr;
use crate::app::{Shared, said};
use crate::config::APP_ID;
use crate::format;

/// The sign-in form and its waiting page.
pub(crate) struct SignIn {
    pub(crate) form: adw::NavigationPage,
    pub(crate) waiting: adw::NavigationPage,
    pub(crate) server: adw::EntryRow,
    folder_row: adw::ActionRow,
    folder: RefCell<PathBuf>,
    go: gtk::Button,
    qr: gtk::DrawingArea,
    code: gtk::Label,
    host: gtk::Label,
    page_url: RefCell<String>,
    /// Cancels the grant in progress; `None` when none is.
    cancel: RefCell<Option<Canceller>>,
    /// The grant in progress was cancelled: its last event is not shown.
    cancelled: Cell<bool>,
    shared: Weak<Shared>,
}

impl SignIn {
    pub(crate) fn new(shared: &Rc<Shared>) -> Rc<SignIn> {
        // The form.
        let icon = gtk::Image::builder().icon_name(APP_ID).pixel_size(96).css_classes(["icon-dropshadow"]).build();
        let title = gtk::Label::builder().label("Hearth").css_classes(["title-1"]).build();
        let server = adw::EntryRow::builder().title("Server").input_purpose(gtk::InputPurpose::Url).build();
        let folder_row = adw::ActionRow::builder().title("Folder").build();
        let change = gtk::Button::builder().label("Change…").valign(gtk::Align::Center).css_classes(["flat"]).build();
        folder_row.add_suffix(&change);
        let fields = adw::PreferencesGroup::new();
        fields.add(&server);
        fields.add(&folder_row);
        let not_inside = gtk::Label::builder()
            .label("The folder must not be inside iCloud, OneDrive or Dropbox.")
            .css_classes(["caption", "dim-label"])
            .wrap(true)
            .xalign(0.0)
            .margin_start(12)
            .margin_end(12)
            .build();
        let form_rows = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).build();
        form_rows.append(&fields);
        form_rows.append(&not_inside);
        let go = gtk::Button::builder()
            .label("Continue")
            .halign(gtk::Align::Center)
            .sensitive(false)
            .css_classes(["pill", "suggested-action"])
            .build();
        let col = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(24)
            .valign(gtk::Align::Center)
            .margin_top(24)
            .margin_bottom(24)
            .margin_start(12)
            .margin_end(12)
            .build();
        let head = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).build();
        head.append(&icon);
        head.append(&title);
        col.append(&head);
        col.append(&form_rows);
        col.append(&go);
        let form = page("", "signin", &col);

        // The waiting page.
        let qr_area = qr::widget();
        let code = gtk::Label::builder().css_classes(["grant-code"]).selectable(true).visible(false).build();
        let host =
            gtk::Label::builder().css_classes(["dim-label"]).wrap(true).justify(gtk::Justification::Center).build();
        let spinner = adw::Spinner::new();
        let waiting_label = gtk::Label::builder().label("Waiting for Approval").css_classes(["title-3"]).build();
        let status = gtk::Box::builder().spacing(8).halign(gtk::Align::Center).build();
        status.append(&spinner);
        status.append(&waiting_label);
        let again =
            gtk::Button::builder().label("Open Browser Again").halign(gtk::Align::Center).css_classes(["pill"]).build();
        let cancel =
            gtk::Button::builder().label("Cancel").halign(gtk::Align::Center).css_classes(["pill", "flat"]).build();
        let wcol = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(18)
            .valign(gtk::Align::Center)
            .margin_top(24)
            .margin_bottom(24)
            .margin_start(12)
            .margin_end(12)
            .build();
        wcol.append(&status);
        wcol.append(&host);
        wcol.append(&qr_area);
        wcol.append(&code);
        let buttons = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).build();
        buttons.append(&again);
        buttons.append(&cancel);
        wcol.append(&buttons);
        let waiting = page("Sign In", "waiting", &wcol);
        // Cancel is the way back: no back button over the grant.
        waiting.set_can_pop(false);

        let s = Rc::new(SignIn {
            form,
            waiting,
            server,
            folder_row,
            folder: RefCell::default(),
            go,
            qr: qr_area,
            code,
            host,
            page_url: RefCell::default(),
            cancel: RefCell::default(),
            cancelled: Cell::new(false),
            shared: Rc::downgrade(shared),
        });
        let weak = Rc::downgrade(&s);
        s.server.connect_changed(move |e| {
            if let Some(s) = weak.upgrade() {
                s.go.set_sensitive(!e.text().trim().is_empty());
            }
        });
        let weak = Rc::downgrade(&s);
        s.server.connect_entry_activated(move |e| {
            if let Some(s) = weak.upgrade() {
                s.submit(&e.text());
            }
        });
        let weak = Rc::downgrade(&s);
        s.go.connect_clicked(move |_| {
            if let Some(s) = weak.upgrade() {
                s.submit(&s.server.text());
            }
        });
        let weak = Rc::downgrade(&s);
        change.connect_clicked(move |_| {
            if let Some(s) = weak.upgrade() {
                s.choose_folder();
            }
        });
        let weak = Rc::downgrade(&s);
        again.connect_clicked(move |_| {
            if let Some(s) = weak.upgrade()
                && let Some(shared) = s.shared.upgrade()
            {
                shared.launch_uri(&s.page_url.borrow());
            }
        });
        let weak = Rc::downgrade(&s);
        cancel.connect_clicked(move |_| {
            if let Some(s) = weak.upgrade() {
                s.cancel_grant();
            }
        });
        s
    }

    /// Makes the form new: the last server offered, the folder's default.
    pub(crate) fn reset(&self, _adding: bool) {
        let Some(shared) = self.shared.upgrade() else { return };
        let last = shared.hub.last_server();
        self.server.set_text(last.as_deref().map(server::shown).unwrap_or(""));
        let taken: Vec<String> = shared.hub.accounts().into_iter().map(|a| a.folder).collect();
        let home = glib::home_dir();
        let folder = (1..)
            .map(|n| if n == 1 { home.join("Hearth") } else { home.join(format!("Hearth {n}")) })
            .find(|f| !taken.iter().any(|t| std::path::Path::new(t) == f))
            .unwrap_or_else(|| home.join("Hearth"));
        self.set_folder(folder);
    }

    fn set_folder(&self, folder: PathBuf) {
        let home = glib::home_dir().display().to_string();
        self.folder_row.set_subtitle(&format::folder_shown(&folder.display().to_string(), &home));
        self.folder.replace(folder);
    }

    /// The desktop's folder chooser (the portal's, where there is one).
    fn choose_folder(self: &Rc<Self>) {
        let Some(shared) = self.shared.upgrade() else { return };
        let parent = shared.window().map(|w| w.window.clone());
        let start = self.folder.borrow().parent().map(gio::File::for_path);
        let dialog = gtk::FileDialog::builder().title("Folder").modal(true).build();
        if let Some(f) = &start {
            dialog.set_initial_folder(Some(f));
        }
        let s = self.clone();
        dialog.select_folder(parent.as_ref(), gio::Cancellable::NONE, move |r| {
            if let Ok(f) = r
                && let Some(p) = f.path()
            {
                s.set_folder(p);
            }
        });
    }

    /// Starts the grant for what was typed (the Continue button; a test
    /// run calls it too).
    pub(crate) fn submit(self: &Rc<Self>, typed: &str) {
        let Some(shared) = self.shared.upgrade() else { return };
        let Some(origin) = server::origin(typed) else {
            shared.toast("Not a web address");
            return;
        };
        let folder = self.folder.borrow().clone();
        let device = glib::host_name().to_string();
        self.cancelled.set(false);
        self.go.set_sensitive(false);
        self.server.set_sensitive(false);
        let s = self.clone();
        glib::spawn_future_local(async move {
            // Off the UI thread: it may first have to tell Hearth of a
            // sign-in an earlier run left half done.
            let (hub, to) = (shared.hub.clone(), origin.clone());
            let mut signing = match gio::spawn_blocking(move || hub.sign_in(&to, &folder, &device)).await {
                Ok(Ok(signing)) => signing,
                Ok(Err(e)) => return s.event(Err(e), &origin),
                Err(_) => return s.event(Err(HubError::Failed("the sign-in failed".into())), &origin),
            };
            if s.cancelled.get() {
                return; // Dropping it ends it.
            }
            s.cancel.replace(signing.canceller());
            let (tx, rx) = async_channel::unbounded::<Result<ConnectEvent, HubError>>();
            std::thread::spawn(move || {
                loop {
                    let e = signing.next_event();
                    let last = !matches!(e, Ok(ConnectEvent::Grant { .. }));
                    if tx.send_blocking(e).is_err() || last {
                        break;
                    }
                }
            });
            while let Ok(e) = rx.recv().await {
                s.event(e, &origin);
            }
        });
    }

    /// One event of the grant.
    fn event(&self, e: Result<ConnectEvent, HubError>, origin: &str) {
        let Some(shared) = self.shared.upgrade() else { return };
        let Some(w) = shared.window() else { return };
        if self.cancelled.get() {
            return;
        }
        match e {
            Ok(ConnectEvent::Grant { verify_url, code, .. }) => {
                // A code grant's page is for another device (a phone that
                // is signed in), so it is shown as a QR code; a browser
                // grant's page is opened here only, never handed on
                // (sync-api.md 3.1).
                self.qr.set_visible(!code.is_empty());
                if !code.is_empty() {
                    qr::show(&self.qr, hearth_core_desktop::qr::encode(&verify_url));
                }
                self.code.set_label(&code);
                self.code.set_visible(!code.is_empty());
                self.host.set_label(server::shown(origin));
                self.page_url.replace(verify_url.clone());
                if !w.showing("waiting") {
                    w.nav.push(&self.waiting);
                }
                shared.launch_uri(&verify_url);
                return;
            }
            Ok(ConnectEvent::Connected { .. }) => {
                self.cancel.replace(None);
                self.go.set_sensitive(true);
                self.server.set_sensitive(true);
                // With accounts already, the form was over the panel.
                if w.nav.find_page("panel").is_some() {
                    w.back_to_panel();
                }
                shared.ask_now();
                return;
            }
            Ok(ConnectEvent::Denied) => shared.toast("Sign-in denied"),
            Ok(ConnectEvent::Expired) => shared.toast("Sign-in expired"),
            Ok(ConnectEvent::Failed { text }) => shared.toast(&said(&HubError::Failed(text))),
            Err(e) => shared.toast(&said(&e)),
        }
        self.back_to_form();
    }

    /// Cancel, the window closed or the app quit: the grant ends and the
    /// form comes back.
    pub(crate) fn cancel_grant(&self) {
        self.cancelled.set(true);
        if let Some(c) = self.cancel.take() {
            c.cancel();
        }
        self.back_to_form();
    }

    fn back_to_form(&self) {
        self.cancel.replace(None);
        self.server.set_sensitive(true);
        self.go.set_sensitive(!self.server.text().trim().is_empty());
        if let Some(w) = self.shared.upgrade().and_then(|s| s.window())
            && w.showing("waiting")
        {
            w.nav.pop_to_tag("signin");
        }
    }
}

/// A page with a flat header bar and `content` centred, scrolled when it
/// does not fit (the largest text).
fn page(title: &str, tag: &str, content: &gtk::Box) -> adw::NavigationPage {
    let clamp = adw::Clamp::builder().maximum_size(360).child(content).build();
    let scroller = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .child(&clamp)
        .build();
    let header = adw::HeaderBar::builder().show_title(!title.is_empty()).build();
    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);
    view.set_content(Some(&scroller));
    adw::NavigationPage::builder().title(if title.is_empty() { "Hearth" } else { title }).tag(tag).child(&view).build()
}
