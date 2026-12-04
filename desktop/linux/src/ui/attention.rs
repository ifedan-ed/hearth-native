//! Needs attention (plan section 3.3): the large removal that waits, with
//! its count, a few of its items, where they would go, and Allow; the
//! service's stop, with the one action it needs; the items not synced,
//! with their reasons. When nothing is left the page goes back to the
//! panel by itself.

use std::rc::{Rc, Weak};

use adw::prelude::*;
use gtk::gio;
use hearth_core_desktop::hub::AccountStatus;
use hearth_core_desktop::protocol::{MassChangeLine, ProblemLine, Request, StopAction, stop_action};

use super::rows::{Section, column, icon_button, page, row_icon};
use crate::app::Shared;
use crate::format;

/// What the stop group shows: the reason and its action.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Stop {
    reason: String,
    action: StopAction,
}

/// The Needs attention page of one account.
pub(crate) struct Attention {
    pub(crate) page: adw::NavigationPage,
    removal: Section<MassChangeLine>,
    stop: Section<Stop>,
    problems: Section<(ProblemLine, String)>,
    id: String,
    shared: Weak<Shared>,
}

impl Attention {
    pub(crate) fn new(shared: &Rc<Shared>, id: &str) -> Rc<Attention> {
        let removal = Section::new("Large Removal");
        let stop = Section::new("Stopped");
        let problems = Section::new("Not Synced");
        let col = column();
        col.append(&removal.group);
        col.append(&stop.group);
        col.append(&problems.group);
        let (page, _) = page("Needs Attention", "attention", &col);
        Rc::new(Attention { page, removal, stop, problems, id: id.to_string(), shared: Rc::downgrade(shared) })
    }

    /// Shows account `s`'s report; back to the panel when nothing is left.
    pub(crate) fn update(&self, s: &AccountStatus) {
        let Some(r) = &s.report else { return };
        let stop: Vec<Stop> =
            r.stopped.iter().map(|reason| Stop { reason: reason.clone(), action: stop_action(r.stop) }).collect();
        let problems: Vec<(ProblemLine, String)> =
            r.problems.iter().map(|p| (p.clone(), format!("{}/{}", s.account.folder, p.path))).collect();
        if r.mass_change.is_empty() && stop.is_empty() && problems.is_empty() {
            if let Some(w) = self.shared.upgrade().and_then(|s| s.window())
                && w.showing("attention")
            {
                w.back_to_panel();
            }
            return;
        }
        let (shared, id) = (self.shared.clone(), self.id.clone());
        self.removal.show(&r.mass_change, |m| removal_rows(m, &shared, &id));
        let (shared, id) = (self.shared.clone(), self.id.clone());
        self.stop.show(&stop, |st| stop_rows(st, &shared, &id));
        let shared = self.shared.clone();
        self.problems.show(&problems, |(p, file)| problem_row(p, file, &shared));
    }
}

/// The large removal: the count and where, the examples, Allow. One list
/// row holds them, so the section stays one card.
fn removal_rows(m: &MassChangeLine, shared: &Weak<Shared>, id: &str) -> gtk::Widget {
    let list = gtk::Box::builder().orientation(gtk::Orientation::Vertical).build();
    let side = if m.side == "Hearth" { "On Hearth" } else { "On this computer" };
    let head = adw::ActionRow::builder()
        .title(format!("{} of {}", format::count(m.count, "item", "items"), format::grouped(m.total)))
        .subtitle(side)
        .activatable(false)
        .build();
    head.add_prefix(&row_icon("hearth-removed-symbolic"));
    list.append(&head);
    for e in &m.examples {
        let (name, folder) = format::split(e);
        let row = adw::ActionRow::builder().title(name).subtitle(folder).activatable(false).build();
        row.set_use_markup(false);
        row.add_prefix(&row_icon("hearth-document-symbolic"));
        list.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        list.append(&row);
    }
    let allow = gtk::Button::builder()
        .label("Allow")
        .halign(gtk::Align::End)
        .margin_top(12)
        .margin_bottom(12)
        .margin_end(12)
        .css_classes(["destructive-action", "pill"])
        .build();
    let (s, id) = (shared.clone(), id.to_string());
    allow.connect_clicked(move |_| {
        if let Some(s) = s.upgrade() {
            s.ask(id.clone(), Request::ApproveMassChange);
        }
    });
    list.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    list.append(&allow);
    gtk::ListBoxRow::builder().child(&list).activatable(false).build().upcast()
}

/// The stop: the service's reason and the one action it needs.
fn stop_rows(st: &Stop, shared: &Weak<Shared>, id: &str) -> gtk::Widget {
    let label = match st.action {
        StopAction::ConfirmFolder => "Confirm Folder",
        StopAction::ConfirmServer => "Confirm Server",
        StopAction::SignInAgain => "Sign In Again",
        StopAction::Update => "Settings",
        StopAction::TryAgain => "Try Again",
    };
    let row = adw::ActionRow::builder().title(&st.reason).activatable(false).build();
    row.set_use_markup(false);
    row.add_prefix(&row_icon("hearth-error-symbolic"));
    let button =
        gtk::Button::builder().label(label).valign(gtk::Align::Center).css_classes(["suggested-action"]).build();
    let (s, id, action) = (shared.clone(), id.to_string(), st.action);
    button.connect_clicked(move |_| {
        let Some(s) = s.upgrade() else { return };
        match action {
            StopAction::ConfirmFolder => s.ask(id.clone(), Request::ConfirmRoot),
            StopAction::ConfirmServer => s.ask(id.clone(), Request::ConfirmInstance),
            StopAction::TryAgain => s.ask(id.clone(), Request::Resume),
            // Signing in again is signing out, then in: Settings' Account.
            StopAction::SignInAgain => s.show_settings(Some("account")),
            // A newer app: Settings' General has the version.
            StopAction::Update => s.show_settings(Some("general")),
        }
    });
    row.add_suffix(&button);
    row.upcast()
}

/// An item not synced: its name, the reason, Show in Folder.
fn problem_row(p: &ProblemLine, file: &str, shared: &Weak<Shared>) -> gtk::Widget {
    let (name, _) = format::split(&p.path);
    let row = adw::ActionRow::builder().title(name).subtitle(&p.reason).activatable(false).build();
    row.set_use_markup(false);
    row.add_prefix(&row_icon("hearth-warning-symbolic"));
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
