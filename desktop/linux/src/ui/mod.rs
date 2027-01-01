//! The window: the panel (Linux's tray panel is the app's main window,
//! plan section 2), and over it Needs attention and Conflicts; sign-in
//! when there is no account (or Add Account); Settings as libadwaita's
//! preferences dialog. One `AdwNavigationView` holds the pages, so Back,
//! Escape and the swipe are GNOME's own.

mod attention;
mod conflicts;
mod panel;
mod qr;
mod rows;
mod settings;
mod signin;

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use adw::prelude::*;
use hearth_core_desktop::hub::AccountStatus;

use crate::app::Shared;
pub(crate) use attention::Attention;
pub(crate) use conflicts::Conflicts;
pub(crate) use panel::Panel;
pub(crate) use settings::Settings;
#[cfg(feature = "test-seams")]
pub(crate) use settings::confirm_sign_out;
pub(crate) use signin::SignIn;

/// The window and its pages.
pub(crate) struct Window {
    pub(crate) window: adw::ApplicationWindow,
    pub(crate) nav: adw::NavigationView,
    toasts: adw::ToastOverlay,
    pub(crate) panel: Rc<Panel>,
    pub(crate) signin: Rc<SignIn>,
    pub(crate) attention: RefCell<Option<Rc<Attention>>>,
    pub(crate) conflicts: RefCell<Option<Rc<Conflicts>>>,
    pub(crate) settings: RefCell<Option<Rc<Settings>>>,
    shared: Weak<Shared>,
}

impl Window {
    /// Makes the window (not shown yet).
    pub(crate) fn new(shared: &Rc<Shared>) -> Rc<Window> {
        let nav = adw::NavigationView::new();
        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(&nav));
        let window = adw::ApplicationWindow::builder()
            .application(&shared.app)
            .title("Hearth")
            .default_width(440)
            .default_height(680)
            .width_request(360)
            .height_request(480)
            .content(&toasts)
            .build();
        let panel = Panel::new(shared);
        let signin = SignIn::new(shared);
        let w = Rc::new(Window {
            window,
            nav,
            toasts,
            panel,
            signin,
            attention: RefCell::default(),
            conflicts: RefCell::default(),
            settings: RefCell::default(),
            shared: Rc::downgrade(shared),
        });
        // Pages pushed over the panel are dropped when popped.
        let weak = Rc::downgrade(&w);
        w.nav.connect_popped(move |_, page| {
            if let Some(w) = weak.upgrade() {
                match page.tag().as_deref() {
                    Some("attention") => drop(w.attention.take()),
                    Some("conflicts") => drop(w.conflicts.take()),
                    _ => {}
                }
            }
        });
        w
    }

    /// Shows what was asked: sign-in while there is no account, the
    /// panel (and the pages over it) otherwise.
    pub(crate) fn update(&self, statuses: &[AccountStatus], selected: Option<&AccountStatus>) {
        let Some(shared) = self.shared.upgrade() else { return };
        if !shared.asked_once.get() {
            return;
        }
        match selected {
            None => {
                if !self.showing("signin") && !self.showing("waiting") {
                    self.signin.reset(false);
                    self.nav.replace(std::slice::from_ref(&self.signin.form));
                }
            }
            Some(s) => {
                // A sign-in that just finished, or the first answer.
                if self.root_tag().as_deref() != Some("panel") {
                    self.nav.replace(std::slice::from_ref(&self.panel.page));
                }
                self.panel.update(statuses, s);
                // Taken out first: a page with nothing left closes itself,
                // which empties its place here.
                let attention = self.attention.borrow().clone();
                if let Some(a) = attention {
                    a.update(s);
                }
                let conflicts = self.conflicts.borrow().clone();
                if let Some(c) = conflicts {
                    c.update(s);
                }
            }
        }
        let settings = self.settings.borrow().clone();
        if let Some(st) = settings {
            st.update(statuses);
        }
    }

    fn root_tag(&self) -> Option<String> {
        let stack = self.nav.navigation_stack();
        stack.item(0).and_downcast::<adw::NavigationPage>().and_then(|p| p.tag()).map(|t| t.to_string())
    }

    /// Whether the page on top is the one tagged `tag`.
    pub(crate) fn showing(&self, tag: &str) -> bool {
        self.nav.visible_page().and_then(|p| p.tag()).as_deref() == Some(tag)
    }

    /// Opens Needs attention over the panel.
    pub(crate) fn show_attention(&self) {
        let (Some(shared), Some(s)) = (self.shared.upgrade(), self.shared.upgrade().and_then(|s| s.selected())) else {
            return;
        };
        let a = Attention::new(&shared, &s.account.id);
        a.update(&s);
        self.nav.push(&a.page);
        self.attention.replace(Some(a));
    }

    /// Opens Conflicts over the panel.
    pub(crate) fn show_conflicts(&self) {
        let (Some(shared), Some(s)) = (self.shared.upgrade(), self.shared.upgrade().and_then(|s| s.selected())) else {
            return;
        };
        let c = Conflicts::new(&shared);
        c.update(&s);
        self.nav.push(&c.page);
        self.conflicts.replace(Some(c));
    }

    /// Conflicts, when open, reads its files again at the next report.
    pub(crate) fn conflicts_again(&self) {
        if let Some(c) = self.conflicts.borrow().as_ref() {
            c.again();
        }
    }

    /// Back to the panel (a page over it has nothing left to show).
    pub(crate) fn back_to_panel(&self) {
        self.nav.pop_to_tag("panel");
    }

    /// Shows Settings, on `page` when given.
    pub(crate) fn show_settings(&self, page: Option<&str>) {
        let Some(shared) = self.shared.upgrade() else { return };
        let existing = self.settings.borrow().clone();
        let st = match existing {
            Some(st) => st,
            None => {
                let st = Settings::new(&shared);
                st.update(&shared.statuses());
                let weak = Rc::downgrade(&shared);
                st.dialog.connect_closed(move |_| {
                    if let Some(w) = weak.upgrade().and_then(|s| s.window()) {
                        w.settings.replace(None);
                    }
                });
                st.dialog.present(Some(&self.window));
                self.settings.replace(Some(st.clone()));
                st
            }
        };
        if let Some(p) = page {
            st.dialog.set_visible_page_name(p);
        }
    }

    /// Sign-in for another account, over the panel (Back returns).
    pub(crate) fn add_account(&self) {
        if let Some(st) = self.settings.take() {
            st.dialog.close();
        }
        self.signin.reset(true);
        if self.showing("signin") {
            return;
        }
        self.nav.push(&self.signin.form);
    }

    /// A short message at the window's foot.
    pub(crate) fn toast(&self, text: &str) {
        let t = adw::Toast::new(text);
        t.set_timeout(4);
        self.toasts.add_toast(t);
    }
}
