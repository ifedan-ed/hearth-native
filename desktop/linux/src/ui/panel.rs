//! The panel (plan section 3.2): the state with its icon, what needs the
//! person (Needs attention, Conflicts, Recovered), the transfers in progress with
//! their bars, recent activity (Open, Show in Folder), and at the foot
//! Open Folder, Open Hearth, Pause/Resume and Settings. The header's menu
//! has the accounts (when there are several), Add Account, Settings,
//! About and Quit.

use std::rc::{Rc, Weak};

use adw::prelude::*;
use gtk::{gio, glib};
use hearth_core_desktop::hub::AccountStatus;
use hearth_core_desktop::protocol::{ActivityKind, StatusReport, TransferLine};
use hearth_core_desktop::server;
use hearth_core_desktop::tray::TrayState;

use super::rows::{Section, column, icon_button, row_icon};
use crate::app::{Shared, paused};
use crate::format;

/// One line of recent activity, as shown.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Recent {
    name: String,
    detail: String,
    icon: &'static str,
    /// The file on this computer; none for a removal.
    file: Option<String>,
}

/// One transfer, as shown.
#[derive(Clone, Debug, PartialEq)]
struct Transfer {
    name: String,
    detail: String,
    icon: &'static str,
    fraction: f64,
}

/// The panel page.
pub(crate) struct Panel {
    pub(crate) page: adw::NavigationPage,
    menu: gtk::MenuButton,
    state_icon: gtk::Image,
    state_label: gtk::Label,
    state_detail: gtk::Label,
    start: gtk::Button,
    attention: adw::ActionRow,
    conflicts: adw::ActionRow,
    recovered: adw::ActionRow,
    needs: adw::PreferencesGroup,
    transfers: Section<Transfer>,
    recent: Section<Recent>,
    pause: gtk::Button,
    shared: Weak<Shared>,
    menu_ids: std::cell::RefCell<Vec<String>>,
}

impl Panel {
    pub(crate) fn new(shared: &Rc<Shared>) -> Rc<Panel> {
        let menu =
            gtk::MenuButton::builder().icon_name("open-menu-symbolic").tooltip_text("Main Menu").primary(true).build();
        let header = adw::HeaderBar::new();
        header.pack_end(&menu);

        // The state, centred above the lists.
        let state_icon = gtk::Image::builder().pixel_size(48).css_classes(["state-icon"]).build();
        let state_label =
            gtk::Label::builder().css_classes(["title-2"]).wrap(true).justify(gtk::Justification::Center).build();
        let state_detail =
            gtk::Label::builder().css_classes(["dim-label"]).wrap(true).justify(gtk::Justification::Center).build();
        let start = gtk::Button::builder()
            .label("Start")
            .halign(gtk::Align::Center)
            .margin_top(6)
            .css_classes(["pill", "suggested-action"])
            .visible(false)
            .build();
        let state = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).margin_top(18).build();
        state.append(&state_icon);
        state.append(&state_label);
        state.append(&state_detail);
        state.append(&start);

        let attention = adw::ActionRow::builder().activatable(true).build();
        // It may show the service's own sentence: never markup.
        attention.set_use_markup(false);
        attention.add_prefix(&row_icon("hearth-warning-symbolic"));
        attention.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
        let conflicts = adw::ActionRow::builder().activatable(true).build();
        conflicts.add_prefix(&row_icon("hearth-conflict-symbolic"));
        conflicts.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
        let recovered = adw::ActionRow::builder().activatable(true).tooltip_text("Show in Folder").build();
        recovered.add_prefix(&row_icon("hearth-folder-symbolic"));
        recovered.add_suffix(&gtk::Image::from_icon_name("hearth-folder-open-symbolic"));
        let needs = adw::PreferencesGroup::new();
        needs.add(&attention);
        needs.add(&conflicts);
        needs.add(&recovered);

        let transfers = Section::new("Transfers");
        let recent = Section::new("Recent");
        let col = column();
        col.append(&state);
        col.append(&needs);
        col.append(&transfers.group);
        col.append(&recent.group);

        let pause = gtk::Button::builder().action_name("app.pause-resume").valign(gtk::Align::Center).build();
        let bar = gtk::ActionBar::new();
        bar.pack_start(&foot_button("hearth-folder-open-symbolic", "Open Folder", "app.open-folder"));
        bar.pack_start(&foot_button("hearth-globe-symbolic", "Open Hearth", "app.open-hearth"));
        let settings = icon_button("hearth-settings-symbolic", "Settings");
        settings.set_action_name(Some("app.settings"));
        settings.remove_css_class("circular");
        bar.pack_end(&settings);
        bar.pack_end(&pause);

        let clamp = adw::Clamp::builder().maximum_size(600).child(&col).build();
        let scroller = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&clamp)
            .build();
        let view = adw::ToolbarView::new();
        view.add_top_bar(&header);
        view.set_content(Some(&scroller));
        view.add_bottom_bar(&bar);
        let page = adw::NavigationPage::builder().title("Hearth").tag("panel").child(&view).build();

        let panel = Rc::new(Panel {
            page,
            menu,
            state_icon,
            state_label,
            state_detail,
            start,
            attention,
            conflicts,
            recovered,
            needs,
            transfers,
            recent,
            pause,
            shared: Rc::downgrade(shared),
            menu_ids: Default::default(),
        });
        let s = Rc::downgrade(shared);
        panel.attention.connect_activated(move |_| {
            if let Some(w) = s.upgrade().and_then(|s| s.window()) {
                w.show_attention();
            }
        });
        let s = Rc::downgrade(shared);
        panel.conflicts.connect_activated(move |_| {
            if let Some(w) = s.upgrade().and_then(|s| s.window()) {
                w.show_conflicts();
            }
        });
        let s = Rc::downgrade(shared);
        panel.recovered.connect_activated(move |_| {
            if let Some(s) = s.upgrade()
                && let Some(a) = s.selected()
                && let Some(folder) = a.report.as_ref().and_then(|r| r.recovered_folder())
            {
                s.launch_file(&gio::File::for_path(format!("{}/{folder}", a.account.folder)), false);
            }
        });
        let s = Rc::downgrade(shared);
        panel.start.connect_clicked(move |_| {
            if let Some(s) = s.upgrade()
                && let Some(a) = s.selected()
            {
                let hub = s.hub.clone();
                let id = a.account.id.clone();
                let s2 = s.clone();
                glib::spawn_future_local(async move {
                    if let Ok(Err(e)) = gio::spawn_blocking(move || hub.start_service(&id)).await {
                        s2.toast(&crate::app::said(&e));
                    }
                    s2.ask_now();
                });
            }
        });
        panel
    }

    /// Shows account `s` (one of `all`).
    pub(crate) fn update(&self, all: &[AccountStatus], s: &AccountStatus) {
        self.update_menu(all, s);
        self.state_icon.set_icon_name(Some(&format!("{}-symbolic", format::state_icon(s.tray.state))));
        self.state_icon.remove_css_class("attention");
        self.state_icon.remove_css_class("accent");
        match s.tray.state {
            TrayState::Attention => self.state_icon.add_css_class("attention"),
            TrayState::UpToDate | TrayState::Syncing => self.state_icon.add_css_class("accent"),
            _ => {}
        }
        self.state_label.set_label(&s.tray.label);
        self.state_detail.set_label(&format!("{} · {}", s.account.user, server::shown(&s.account.server)));
        self.start.set_visible(s.tray.state == TrayState::NotRunning);

        let report = s.report.as_ref();
        let is_paused = report.is_some_and(paused);
        self.pause.set_icon_name(if is_paused { "hearth-resume-symbolic" } else { "hearth-pause-symbolic" });
        self.pause.set_tooltip_text(Some(if is_paused { "Resume" } else { "Pause" }));
        self.pause.set_sensitive(report.is_some());

        let summary = report.and_then(attention_summary);
        self.attention.set_visible(summary.is_some());
        // The state line already says "Needs attention": the row says what.
        self.attention.set_title(summary.as_deref().unwrap_or(""));
        let n = report.map_or(0, |r| r.conflicts.len());
        self.conflicts.set_visible(n > 0);
        self.conflicts.set_title(&format::count(n as u64, "Conflict", "Conflicts"));
        let kept = report.map_or(0, |r| r.recovered);
        self.recovered.set_visible(kept > 0);
        self.recovered.set_title(&format::count(kept, "Recovered Item", "Recovered Items"));
        self.needs.set_visible(summary.is_some() || n > 0 || kept > 0);

        let transfers: Vec<Transfer> = report.map(|r| r.transfers.iter().map(transfer).collect()).unwrap_or_default();
        self.transfers.show(&transfers, transfer_row);
        let now = glib::DateTime::now_utc().map(|d| d.to_unix()).unwrap_or(0);
        let recent: Vec<Recent> = report.map(|r| recent(r, &s.account.folder, now)).unwrap_or_default();
        let shared = self.shared.clone();
        self.recent.show(&recent, move |r| recent_row(r, &shared));
    }

    /// The header's menu: the accounts when there are several, then the
    /// app's own items. Made again only when the accounts change.
    fn update_menu(&self, all: &[AccountStatus], s: &AccountStatus) {
        let ids: Vec<String> = all.iter().map(|a| a.account.id.clone()).collect();
        if let Some(shared) = self.shared.upgrade()
            && let Some(a) = shared.app.lookup_action("account")
        {
            a.change_state(&s.account.id.to_variant());
        }
        if *self.menu_ids.borrow() == ids && self.menu.menu_model().is_some() {
            return;
        }
        let menu = gio::Menu::new();
        if all.len() > 1 {
            let accounts = gio::Menu::new();
            for a in all {
                let label = format!("{} · {}", a.account.user, server::shown(&a.account.server));
                let item = gio::MenuItem::new(Some(&label), None);
                item.set_action_and_target_value(Some("app.account"), Some(&a.account.id.to_variant()));
                accounts.append_item(&item);
            }
            menu.append_section(None, &accounts);
        }
        let app = gio::Menu::new();
        app.append(Some("Add Account"), Some("app.add-account"));
        app.append(Some("Settings"), Some("app.settings"));
        menu.append_section(None, &app);
        let end = gio::Menu::new();
        end.append(Some("About Hearth"), Some("app.about"));
        end.append(Some("Quit"), Some("app.quit"));
        menu.append_section(None, &end);
        self.menu.set_menu_model(Some(&menu));
        self.menu_ids.replace(ids);
    }
}

/// A foot button: icon and label, flat.
fn foot_button(icon: &str, label: &str, action: &str) -> gtk::Button {
    let content = adw::ButtonContent::builder().icon_name(icon).label(label).build();
    gtk::Button::builder().child(&content).action_name(action).css_classes(["flat"]).build()
}

/// What Needs attention's row says, when something needs the person.
fn attention_summary(r: &StatusReport) -> Option<String> {
    if let Some(m) = r.mass_change.first() {
        return Some(format!("{} to remove", format::count(m.count, "item", "items")));
    }
    if let Some(reason) = &r.stopped {
        return Some(reason.clone());
    }
    (!r.problems.is_empty()).then(|| format::count(r.problems.len() as u64, "item not synced", "items not synced"))
}

fn transfer(t: &TransferLine) -> Transfer {
    let (name, _) = format::split(&t.path);
    Transfer {
        name: name.to_string(),
        detail: format::progress(t.done, t.size),
        icon: format::direction_icon(t.direction),
        // Rounded to a percent: the row is made again only when it moves.
        fraction: (format::fraction(t.done, t.size) * 100.0).round() / 100.0,
    }
}

fn transfer_row(t: &Transfer) -> gtk::Widget {
    let name = gtk::Label::builder().label(&t.name).xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::Middle).build();
    let bar = gtk::ProgressBar::builder().fraction(t.fraction).build();
    let detail = gtk::Label::builder().label(&t.detail).xalign(0.0).css_classes(["caption", "dim-label"]).build();
    let text = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).hexpand(true).build();
    text.append(&name);
    text.append(&bar);
    text.append(&detail);
    let row = gtk::Box::builder()
        .spacing(12)
        .margin_top(10)
        .margin_bottom(10)
        .margin_start(12)
        .margin_end(12)
        .css_classes(["transfer"])
        .build();
    row.append(&row_icon(t.icon));
    row.append(&text);
    gtk::ListBoxRow::builder().child(&row).activatable(false).build().upcast()
}

fn recent(r: &StatusReport, root: &str, now: i64) -> Vec<Recent> {
    r.activity
        .iter()
        .map(|a| {
            let (name, folder) = format::split(&a.path);
            Recent {
                name: name.to_string(),
                detail: format!("{} · {} · {}", format::kind(a.kind), folder, format::ago(now, a.at)),
                icon: format::kind_icon(a.kind),
                file: (a.kind != ActivityKind::Removed).then(|| format!("{root}/{}", a.path)),
            }
        })
        .collect()
}

fn recent_row(r: &Recent, shared: &Weak<Shared>) -> gtk::Widget {
    let row = adw::ActionRow::builder().title(&r.name).subtitle(&r.detail).title_lines(1).subtitle_lines(1).build();
    // A file name is not markup.
    row.set_use_markup(false);
    row.add_prefix(&row_icon(r.icon));
    if let Some(path) = &r.file {
        row.set_activatable(true);
        row.set_tooltip_text(Some("Open"));
        let file = gio::File::for_path(path);
        let show = icon_button("hearth-folder-open-symbolic", "Show in Folder");
        let s = shared.clone();
        let f = file.clone();
        show.connect_clicked(move |_| {
            if let Some(s) = s.upgrade() {
                s.launch_file(&f, true);
            }
        });
        row.add_suffix(&show);
        let s = shared.clone();
        row.connect_activated(move |_| {
            if let Some(s) = s.upgrade() {
                s.launch_file(&file, false);
            }
        });
    }
    row.upcast()
}

#[cfg(test)]
mod tests {
    use super::*;
    use hearth_core_desktop::protocol::{ActivityLine, MassChangeLine, ProblemLine, State};

    fn report() -> StatusReport {
        serde_json::from_str::<StatusReport>(
            r#"{"state":"up_to_date","stopped":null,"stop_kind":null,"watching":true,"server":"s","root":"/h",
            "device":"d","user":"u","files":0,"folders":0,"in_flight":0,"mounts":[],"problems":[],"conflicts":[],
            "recovered":0,"ignored":0,"mass_change":[],"mass_removed_before":0,"exclude_pending":[],
            "activity":[],"transfers":[],"upload_kib":null,"download_kib":null}"#,
        )
        .unwrap()
    }

    #[test]
    fn needs_attention_says_the_most_pressing_thing() {
        let mut r = report();
        assert_eq!(attention_summary(&r), None);
        r.problems.push(ProblemLine { path: "a".into(), kind: "file".into(), reason: "x".into() });
        assert_eq!(attention_summary(&r).as_deref(), Some("1 item not synced"));
        r.state = State::Stopped;
        r.stopped = Some("The synced folder was replaced".into());
        assert_eq!(attention_summary(&r).as_deref(), Some("The synced folder was replaced"));
        r.mass_change.push(MassChangeLine { mount: "m".into(), side: "Hearth".into(), count: 1204, examples: vec![] });
        assert_eq!(attention_summary(&r).as_deref(), Some("1,204 items to remove"));
    }

    #[test]
    fn a_removal_has_no_file_to_open() {
        let mut r = report();
        r.activity = vec![
            ActivityLine { path: "Docs/a.txt".into(), kind: ActivityKind::Uploaded, at: 100 },
            ActivityLine { path: "old".into(), kind: ActivityKind::Removed, at: 100 },
        ];
        let lines = recent(&r, "/home/ada/Hearth", 100 + 120);
        assert_eq!(lines[0].file.as_deref(), Some("/home/ada/Hearth/Docs/a.txt"));
        assert_eq!(lines[0].detail, "Uploaded · Docs · 2 min ago");
        assert_eq!(lines[1].file, None);
        assert_eq!(lines[1].detail, "Removed · Hearth · 2 min ago");
    }
}
