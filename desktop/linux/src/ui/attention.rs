//! Needs attention (plan section 3.3): the large removal that waits, with
//! its count, a few of its items, where they would go, and its two
//! answers, Keep Files and Allow; the
//! service's stop, with the one action it needs; the items not synced,
//! with their reasons. When nothing is left the page goes back to the
//! panel by itself.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use adw::prelude::*;
use gtk::gio;
use hearth_core_desktop::hub::AccountStatus;
use hearth_core_desktop::protocol::{MassChangeLine, ProblemLine, Request};
use hearth_core_desktop::tray::{StopAction, stop_action};

use super::rows::{Section, column, icon_button, page, row_icon};
use crate::app::Shared;
use crate::format;

/// What the stop group shows: the reason and its action.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Stop {
    reason: String,
    action: StopAction,
}

/// One side's part of the large removal.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Removal {
    line: MassChangeLine,
    /// The files removed already, counted with those that wait: said once,
    /// on the first part.
    before: u64,
}

/// The Needs attention page of one account.
pub(crate) struct Attention {
    pub(crate) page: adw::NavigationPage,
    removal: Section<Removal>,
    /// Which large removal is drawn, for its answer to name.
    token: Rc<Cell<Option<u64>>>,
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
        let token = Rc::new(Cell::new(None));
        removal.group.add(&removal_answers(shared, id, &token));
        col.append(&stop.group);
        col.append(&problems.group);
        let (page, _) = page("Needs Attention", "attention", &col);
        Rc::new(Attention { page, removal, token, stop, problems, id: id.to_string(), shared: Rc::downgrade(shared) })
    }

    /// Shows account `s`'s report; back to the panel when nothing is left.
    pub(crate) fn update(&self, s: &AccountStatus) {
        let Some(r) = &s.report else { return };
        // A stop that only waits for the large removal is said by it.
        let stop: Vec<Stop> = stop_action(r)
            .map(|action| Stop { reason: r.stopped.clone().unwrap_or_default(), action })
            .into_iter()
            .collect();
        let removal: Vec<Removal> = r
            .mass_change
            .iter()
            .enumerate()
            .map(|(i, m)| Removal { line: m.clone(), before: if i == 0 { r.mass_removed_before } else { 0 } })
            .collect();
        let problems: Vec<(ProblemLine, String)> =
            r.problems.iter().map(|p| (p.clone(), format!("{}/{}", r.root, p.path))).collect();
        if r.mass_change.is_empty() && stop.is_empty() && problems.is_empty() {
            if let Some(w) = self.shared.upgrade().and_then(|s| s.window())
                && w.showing("attention")
            {
                w.back_to_panel();
            }
            return;
        }
        self.removal.show(&removal, removal_rows);
        self.token.set(r.mass_change_token);
        let (shared, id) = (self.shared.clone(), self.id.clone());
        self.stop.show(&stop, |st| stop_rows(st, &shared, &id));
        let shared = self.shared.clone();
        self.problems.show(&problems, |(p, file)| problem_row(p, file, &shared));
    }
}

/// One side of the large removal: the count and where, the examples. One
/// list row holds them, so the section stays one card.
fn removal_rows(r: &Removal) -> gtk::Widget {
    let m = &r.line;
    let list = gtk::Box::builder().orientation(gtk::Orientation::Vertical).build();
    let side = if m.side == "Hearth" { "On Hearth" } else { "On this computer" };
    let subtitle = match r.before {
        0 => side.to_string(),
        n => format!("{side} · {} removed already", format::count(n, "item", "items")),
    };
    let head = adw::ActionRow::builder()
        .title(format::count(m.count, "item", "items"))
        .subtitle(subtitle)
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
    gtk::ListBoxRow::builder().child(&list).activatable(false).build().upcast()
}

/// The two answers to the whole large removal, every side of it.
fn removal_answers(shared: &Rc<Shared>, id: &str, token: &Rc<Cell<Option<u64>>>) -> gtk::Box {
    let answers = gtk::Box::builder().spacing(12).halign(gtk::Align::End).margin_top(12).build();
    type Answer = fn(Option<u64>) -> Request;
    let keep: Answer = |token| Request::KeepMassChange { token };
    let allow: Answer = |token| Request::ApproveMassChange { token };
    for (label, class, answer) in [("Keep Files", None, keep), ("Allow", Some("destructive-action"), allow)] {
        let button = gtk::Button::builder().label(label).css_classes(["pill"]).build();
        if let Some(class) = class {
            button.add_css_class(class);
        }
        let (s, id, token) = (Rc::downgrade(shared), id.to_string(), token.clone());
        button.connect_clicked(move |_| {
            if let Some(s) = s.upgrade() {
                s.ask(id.clone(), answer(token.get()));
            }
        });
        answers.append(&button);
    }
    answers
}

/// The stop: the service's reason and the one action it needs.
fn stop_rows(st: &Stop, shared: &Weak<Shared>, id: &str) -> gtk::Widget {
    let label = match st.action {
        StopAction::ConfirmFolder => "Confirm Folder",
        StopAction::ConfirmServer => "Confirm Server",
        StopAction::SignInAgain => "Sign In Again",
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
