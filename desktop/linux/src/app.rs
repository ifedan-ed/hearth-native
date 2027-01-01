//! The app: one `AdwApplication` that lives in the background (the tray)
//! and opens its window on demand. It holds the accounts' latest
//! statuses, asked of the services off the UI thread on a timer, and
//! hands them to the tray and the window.
//!
//! Closing the window destroys it (the app idles small with its window
//! closed, plan section 7); the services keep syncing whatever the app
//! does. Quit ends the app alone.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use adw::prelude::*;
use gtk::{gio, glib};
use hearth_core_desktop::hub::{AccountStatus, Hub, HubError};
use hearth_core_desktop::protocol::{Request, State};
use hearth_core_desktop::tray::{self as tray_state, TrayState, TrayView};

use crate::config::{self, APP_ID};
use crate::tray::{Action, Tray};
use crate::ui::Window;

/// How often the services are asked while the window is open, and while
/// it is closed (the tray alone).
const ASK_OPEN: Duration = Duration::from_secs(1);
const ASK_CLOSED: Duration = Duration::from_secs(3);
/// How often the syncing tray icon turns.
const TURN: Duration = Duration::from_millis(250);

/// What an app action does.
type OnShared = dyn Fn(&Rc<Shared>);

/// Starts the app with its command line (`args`, the program first).
///
/// One app per session serves every account: GApplication makes the first
/// start the primary instance on the session bus, and a later start (the
/// login entry, the app's icon) hands its command line to it and ends.
/// The command line, not a bare activation, is what is handed over, so
/// the primary knows how the start was meant: `--background` (the login
/// entry) leaves the window as it is, any other start shows it.
pub(crate) fn run(args: &[String]) -> glib::ExitCode {
    let app =
        adw::Application::builder().application_id(APP_ID).flags(gio::ApplicationFlags::HANDLES_COMMAND_LINE).build();
    let started: Rc<RefCell<Option<Rc<Shared>>>> = Rc::default();
    let first = Cell::new(true);
    let open = Rc::new(move |app: &adw::Application, background: bool| {
        let shared = started.borrow_mut().get_or_insert_with(|| Shared::start(app)).clone();
        // The panel's budget starts hidden, as the login entry does.
        let hidden = background || (first.replace(false) && shared.starts_hidden());
        #[cfg(feature = "test-seams")]
        shared.seams.note_start(&shared, hidden);
        if !hidden {
            shared.show_window();
        }
    });
    // A bare activation (the tray's Open, a test's): show the window.
    let on_activate = open.clone();
    app.connect_activate(move |app| on_activate(app, false));
    app.connect_command_line(move |app, line| {
        let background = line.arguments().iter().skip(1).any(|a| a.to_str() == Some("--background"));
        open(app, background);
        glib::ExitCode::SUCCESS
    });
    // Registered first, so a start that is not the primary says so before
    // it hands over, instead of ending as a silent success.
    if let Err(e) = app.register(gio::Cancellable::NONE) {
        eprintln!("hearth-desktop: {e}");
        return glib::ExitCode::FAILURE;
    }
    // Without a session bus GApplication cannot find a running app: this
    // start then runs as an app of its own beside any other.
    if app.dbus_connection().is_none() {
        eprintln!("hearth-desktop: no session bus; this start runs as an app of its own");
    }
    if app.is_remote() {
        // A test run measures or draws this process: handed to another
        // instance it would do neither, so it fails instead.
        #[cfg(feature = "test-seams")]
        if crate::seams::Seams::from_env().driven() {
            eprintln!("hearth-desktop: another instance runs on this session bus; a test run needs its own");
            return glib::ExitCode::from(3);
        }
        eprintln!("hearth-desktop: Hearth is already running; this start was handed to it");
    }
    app.run_with_args(args)
}

/// What the app holds while it runs.
pub(crate) struct Shared {
    pub(crate) app: adw::Application,
    pub(crate) hub: Arc<Hub>,
    /// The accounts' latest statuses (empty before the first answer).
    statuses: RefCell<Vec<AccountStatus>>,
    /// Whether the services have been asked once (before, nothing is known).
    pub(crate) asked_once: Cell<bool>,
    /// The account the window shows.
    selected: RefCell<Option<String>>,
    window: RefCell<Option<Rc<Window>>>,
    tray: Option<Tray>,
    asking: Cell<bool>,
    /// Last seen: the overall state and the conflicts, for notifications.
    last_state: Cell<Option<TrayState>>,
    last_conflicts: Cell<usize>,
    #[cfg(feature = "test-seams")]
    pub(crate) seams: crate::seams::Seams,
}

impl Shared {
    fn start(app: &adw::Application) -> Rc<Shared> {
        // The app outlives its window: only Quit ends it.
        std::mem::forget(app.hold());
        let hub = match config::program().and_then(|p| Hub::open(&config::config_dir(), p).map_err(|e| e.to_string())) {
            Ok(hub) => hub,
            Err(e) => {
                eprintln!("hearth-desktop: {e}");
                std::process::exit(1);
            }
        };
        #[cfg(feature = "test-seams")]
        let seams = crate::seams::Seams::from_env();
        #[cfg(feature = "test-seams")]
        let with_tray = seams.tray();
        #[cfg(not(feature = "test-seams"))]
        let with_tray = true;
        let (tx, rx) = async_channel::unbounded();
        let tray = if with_tray { Tray::start(tx) } else { None };
        let shared = Rc::new(Shared {
            app: app.clone(),
            hub,
            statuses: RefCell::default(),
            asked_once: Cell::new(false),
            selected: RefCell::default(),
            window: RefCell::default(),
            tray,
            asking: Cell::new(false),
            last_state: Cell::new(None),
            last_conflicts: Cell::new(0),
            #[cfg(feature = "test-seams")]
            seams,
        });
        shared.add_actions();
        shared.start_services();
        // Start at login is made to match the setting at every start (on
        // by default: a first start after installing turns it on). A
        // test run leaves the runner's login alone.
        #[cfg(not(feature = "test-seams"))]
        if let Err(e) =
            shared.hub.settings().map_err(|e| said(&e)).and_then(|s| crate::autostart::apply(s.start_at_login))
        {
            eprintln!("hearth-desktop: start at login cannot be set: {e}");
        }
        Shared::keep_asking(&shared);
        let s = shared.clone();
        glib::spawn_future_local(async move {
            while let Ok(action) = rx.recv().await {
                s.tray_action(action);
            }
        });
        #[cfg(feature = "test-seams")]
        crate::seams::start(&shared);
        shared
    }

    /// Whether a test run starts with the window closed.
    fn starts_hidden(&self) -> bool {
        #[cfg(feature = "test-seams")]
        return self.seams.starts_hidden();
        #[cfg(not(feature = "test-seams"))]
        false
    }

    /// The app's actions (the window's buttons, its menu and the tray use
    /// the same ones).
    fn add_actions(self: &Rc<Self>) {
        let app = &self.app;
        let add = |name: &str, f: Box<OnShared>| {
            let action = gio::SimpleAction::new(name, None);
            let s = Rc::downgrade(self);
            action.connect_activate(move |_, _| {
                if let Some(s) = s.upgrade() {
                    f(&s);
                }
            });
            app.add_action(&action);
        };
        add("settings", Box::new(|s| s.show_settings(None)));
        add("open-folder", Box::new(|s| s.open_folder()));
        add("open-hearth", Box::new(|s| s.open_hearth()));
        add("pause-resume", Box::new(|s| s.pause_resume()));
        add("add-account", Box::new(|s| s.add_account()));
        add("about", Box::new(|s| s.about()));
        add("quit", Box::new(|s| s.quit()));
        let select = gio::SimpleAction::new_stateful("account", Some(glib::VariantTy::STRING), &"".to_variant());
        let s = Rc::downgrade(self);
        select.connect_activate(move |a, v| {
            if let (Some(s), Some(id)) = (s.upgrade(), v.and_then(|v| v.get::<String>())) {
                a.set_state(&id.to_variant());
                s.selected.replace(Some(id));
                s.redraw();
            }
        });
        app.add_action(&select);
        app.set_accels_for_action("app.settings", &["<Control>comma"]);
        app.set_accels_for_action("app.quit", &["<Control>q"]);
        app.set_accels_for_action("window.close", &["<Control>w"]);
    }

    /// Starts each account's service that is not running (the app's start
    /// stands in for the login entry until the systemd unit is installed).
    fn start_services(&self) {
        let hub = self.hub.clone();
        gio::spawn_blocking(move || {
            for s in hub.statuses() {
                if s.report.is_none()
                    && let Err(e) = hub.start_service(&s.account.id)
                {
                    eprintln!("hearth-desktop: the service of {} cannot be started: {e}", s.account.id);
                }
            }
        });
    }

    /// Asks the services on a timer, faster while the window is open, and
    /// turns the syncing icon.
    fn keep_asking(this: &Rc<Self>) {
        let s = Rc::downgrade(this);
        let mut since = Duration::ZERO;
        glib::timeout_add_local(TURN, move || {
            let Some(s) = s.upgrade() else { return glib::ControlFlow::Break };
            if let Some(t) = &s.tray {
                t.turn();
            }
            since += TURN;
            let every = if s.window.borrow().is_some() { ASK_OPEN } else { ASK_CLOSED };
            if since >= every {
                since = Duration::ZERO;
                s.ask_now();
            }
            glib::ControlFlow::Continue
        });
        this.ask_now();
    }

    /// Asks every service for its status now (once at a time), off the
    /// UI thread.
    pub(crate) fn ask_now(self: &Rc<Self>) {
        if self.asking.replace(true) {
            return;
        }
        let hub = self.hub.clone();
        let s = self.clone();
        glib::spawn_future_local(async move {
            let statuses = gio::spawn_blocking(move || hub.statuses()).await.unwrap_or_default();
            s.asking.set(false);
            s.take(statuses);
        });
    }

    /// The new statuses: kept, shown in the tray and the window, told in
    /// a notification when something waits for the person.
    fn take(&self, statuses: Vec<AccountStatus>) {
        let ids: Vec<&str> = statuses.iter().map(|s| s.account.id.as_str()).collect();
        let keep = self.selected.borrow().as_deref().is_some_and(|id| ids.contains(&id));
        if !keep {
            self.selected.replace(ids.first().map(|id| id.to_string()));
        }
        self.statuses.replace(statuses);
        self.asked_once.set(true);
        let overall = self.overall();
        if let Some(t) = &self.tray {
            let statuses = self.statuses.borrow();
            let signed_in = !statuses.is_empty();
            let all_paused = signed_in && statuses.iter().all(|s| s.report.as_ref().is_some_and(paused));
            t.show(overall.clone(), all_paused, signed_in);
        }
        self.notify(&overall);
        self.redraw();
    }

    /// The one state for every account.
    pub(crate) fn overall(&self) -> TrayView {
        let views: Vec<TrayView> = self.statuses.borrow().iter().map(|s| s.tray.clone()).collect();
        tray_state::overall(&views)
    }

    /// The statuses as last seen.
    pub(crate) fn statuses(&self) -> Vec<AccountStatus> {
        self.statuses.borrow().clone()
    }

    /// The account the window shows, as last seen.
    pub(crate) fn selected(&self) -> Option<AccountStatus> {
        let id = self.selected.borrow().clone()?;
        self.statuses.borrow().iter().find(|s| s.account.id == id).cloned()
    }

    fn redraw(&self) {
        let window = self.window.borrow().clone();
        if let Some(w) = window {
            w.update(&self.statuses(), self.selected().as_ref());
        }
    }

    /// A system notification when the state turns to needing attention,
    /// and when new conflict copies appear (the Notifications setting).
    fn notify(&self, overall: &TrayView) {
        let conflicts: usize =
            self.statuses.borrow().iter().filter_map(|s| s.report.as_ref()).map(|r| r.conflicts.len()).sum();
        let before = self.last_state.replace(Some(overall.state));
        let conflicts_before = self.last_conflicts.replace(conflicts);
        let on = self.hub.settings().map(|s| s.notifications).unwrap_or(false);
        if !on || before.is_none() {
            return;
        }
        if overall.state == TrayState::Attention && before != Some(TrayState::Attention) {
            let n = gio::Notification::new("Hearth");
            n.set_body(Some(&overall.label));
            self.app.send_notification(Some("attention"), &n);
        }
        if conflicts > conflicts_before {
            let n = gio::Notification::new("Hearth");
            n.set_body(Some(&crate::format::count(conflicts as u64, "conflict", "conflicts")));
            self.app.send_notification(Some("conflicts"), &n);
        }
    }

    /// Shows the window, making it when it was closed.
    pub(crate) fn show_window(self: &Rc<Self>) -> Rc<Window> {
        let existing = self.window.borrow().clone();
        let window = match existing {
            Some(w) => w,
            None => {
                let w = Window::new(self);
                let s = Rc::downgrade(self);
                w.window.connect_close_request(move |_| {
                    if let Some(s) = s.upgrade()
                        && let Some(w) = s.window.replace(None)
                    {
                        w.signin.cancel_grant();
                    }
                    glib::Propagation::Proceed
                });
                self.window.replace(Some(w.clone()));
                w.update(&self.statuses(), self.selected().as_ref());
                w
            }
        };
        window.window.present();
        window
    }

    /// The window, when it is open.
    pub(crate) fn window(&self) -> Option<Rc<Window>> {
        self.window.borrow().clone()
    }

    /// Shows Settings on `page` (its first page when none).
    pub(crate) fn show_settings(self: &Rc<Self>, page: Option<&str>) {
        let w = self.show_window();
        w.show_settings(page);
    }

    fn add_account(self: &Rc<Self>) {
        let w = self.show_window();
        w.add_account();
    }

    /// Opens the synced folder of the account shown in the file manager.
    fn open_folder(self: &Rc<Self>) {
        let Some(s) = self.selected() else { return };
        let file = gio::File::for_path(&s.account.folder);
        self.launch_file(&file, false);
    }

    /// Opens Hearth in the browser.
    fn open_hearth(self: &Rc<Self>) {
        let Some(s) = self.selected() else { return };
        self.launch_uri(&s.account.server);
    }

    /// Opens `file` (or its folder, with it selected) with the system's
    /// own handler, through the portal where there is one.
    pub(crate) fn launch_file(&self, file: &gio::File, containing: bool) {
        if self.no_launch() {
            return;
        }
        let parent = self.window().map(|w| w.window.clone());
        let launcher = gtk::FileLauncher::new(Some(file));
        let done = |r: Result<(), glib::Error>| {
            if let Err(e) = r {
                eprintln!("hearth-desktop: cannot open: {e}");
            }
        };
        if containing {
            launcher.open_containing_folder(parent.as_ref(), gio::Cancellable::NONE, done);
        } else {
            launcher.launch(parent.as_ref(), gio::Cancellable::NONE, done);
        }
    }

    /// Opens `uri` in the browser.
    pub(crate) fn launch_uri(&self, uri: &str) {
        if self.no_launch() {
            return;
        }
        let parent = self.window().map(|w| w.window.clone());
        gtk::UriLauncher::new(uri).launch(parent.as_ref(), gio::Cancellable::NONE, |r| {
            if let Err(e) = r {
                eprintln!("hearth-desktop: cannot open the browser: {e}");
            }
        });
    }

    /// A test run opens nothing outside the app.
    fn no_launch(&self) -> bool {
        #[cfg(feature = "test-seams")]
        return true;
        #[cfg(not(feature = "test-seams"))]
        false
    }

    /// Pauses the account shown, or resumes it when it is paused.
    fn pause_resume(self: &Rc<Self>) {
        let Some(s) = self.selected() else { return };
        let request = if s.report.as_ref().is_some_and(paused) { Request::Resume } else { Request::Pause };
        self.ask(s.account.id.clone(), request);
    }

    /// Asks account `id`'s service to do `request` off the UI thread, then
    /// asks for the status again; a refusal is shown as a toast.
    pub(crate) fn ask(self: &Rc<Self>, id: String, request: Request) {
        let hub = self.hub.clone();
        let s = self.clone();
        glib::spawn_future_local(async move {
            let r = gio::spawn_blocking(move || hub.done(&id, &request)).await;
            match r {
                Ok(Ok(_)) => {}
                Ok(Err(e)) => s.toast(&said(&e)),
                Err(_) => s.toast("The request failed"),
            }
            s.ask_now();
        });
    }

    /// A short message at the window's foot (when it is open).
    pub(crate) fn toast(&self, text: &str) {
        if let Some(w) = self.window() {
            w.toast(text);
        }
    }

    fn tray_action(self: &Rc<Self>, action: Action) {
        match action {
            Action::OpenPanel => {
                self.show_window();
            }
            Action::OpenFolder => self.open_folder(),
            Action::PauseResume => self.pause_resume(),
            Action::Settings => self.show_settings(None),
            Action::Quit => self.quit(),
        }
    }

    fn about(self: &Rc<Self>) {
        let w = self.show_window();
        let about = adw::AboutDialog::builder()
            .application_name("Hearth")
            .application_icon(APP_ID)
            .version(env!("CARGO_PKG_VERSION"))
            .license_type(gtk::License::Agpl30)
            .build();
        about.present(Some(&w.window));
    }

    /// Ends the app, and a sign-in still waiting for the person; the
    /// services keep syncing.
    pub(crate) fn quit(&self) {
        if let Some(t) = &self.tray {
            t.stop();
        }
        if let Some(w) = self.window.replace(None) {
            w.signin.cancel_grant();
            w.window.destroy();
        }
        self.app.quit();
    }
}

/// Whether a report says paused.
pub(crate) fn paused(r: &hearth_core_desktop::protocol::StatusReport) -> bool {
    r.state == State::PausedByYou
}

/// A hub error as a toast says it.
pub(crate) fn said(e: &HubError) -> String {
    match e {
        HubError::NotRunning => "Not running".into(),
        HubError::NoAccount => "No such account".into(),
        HubError::Refused(t) | HubError::Failed(t) => capitalised(t),
    }
}

/// The service's words with a capital first letter (it writes them for
/// its log, in lower case).
fn capitalised(text: &str) -> String {
    let mut c = text.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_services_words_start_with_a_capital() {
        assert_eq!(capitalised("nothing waits"), "Nothing waits");
        assert_eq!(said(&HubError::Refused("nothing waits".into())), "Nothing waits");
        assert_eq!(capitalised(""), "");
    }
}
