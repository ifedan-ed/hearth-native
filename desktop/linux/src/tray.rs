//! The tray icon: a StatusNotifierItem (ksni), shown by KDE, by GNOME with
//! the AppIndicator extension (Ubuntu's and Fedora's default), and by most
//! other panels. Its icon follows the tray state (the syncing one turns),
//! its menu is the state's label, Open Hearth Folder, Open Panel,
//! Pause/Resume, Settings and Quit.
//!
//! ksni serves the item on a thread of its own; a menu click there is
//! handed to the UI's loop as an [`Action`] over a channel, and the UI
//! tells the tray what to show with [`Tray::show`]. Without a tray host
//! (GNOME without the extension) the item simply has no one to show it:
//! the app keeps working from its window.
//!
//! The icons are the app's symbolic ones (design/icons.json), written
//! into the app's cache folder at start and named to the host through
//! IconThemePath, so a build that is not installed shows them too.

use std::path::{Path, PathBuf};

use hearth_core_desktop::tray::{TrayState, TrayView};

use crate::autostart::in_flatpak;
use ksni::blocking::TrayMethods;
use ksni::menu::StandardItem;

use crate::config::APP_ID;
use crate::format::state_icon;

/// What a tray menu item asks of the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    /// Show the window (a click on the icon, or Open Panel).
    OpenPanel,
    /// Open the synced folder in the file manager.
    OpenFolder,
    /// Pause syncing, or resume it.
    PauseResume,
    /// Show Settings.
    Settings,
    /// End the app (the service keeps syncing).
    Quit,
}

/// The turning frames of the syncing icon (desktop_linux_frames).
pub(crate) const SYNC_FRAMES: usize = 6;

/// The tray's state, owned by ksni's thread.
pub(crate) struct Item {
    view: TrayView,
    /// Whether every account is paused (the menu offers Resume).
    paused: bool,
    /// Whether there is an account (the folder and pause need one).
    signed_in: bool,
    frame: usize,
    icons: String,
    actions: async_channel::Sender<Action>,
}

impl Item {
    /// The icon for the state (and frame, while syncing).
    pub(crate) fn icon(&self) -> String {
        let base = state_icon(self.view.state);
        if self.view.state == TrayState::Syncing {
            format!("{base}-{}-symbolic", self.frame % SYNC_FRAMES)
        } else {
            format!("{base}-symbolic")
        }
    }

    /// The menu's items: label, action and whether it can be chosen
    /// (`None` for a separator). Kept apart from ksni's types so the menu
    /// is tested without a bus.
    pub(crate) fn entries(&self) -> Vec<Option<(String, Option<Action>, bool)>> {
        let pause = if self.paused { "Resume" } else { "Pause" };
        vec![
            Some((self.view.label.clone(), None, false)),
            None,
            Some(("Open Hearth Folder".into(), Some(Action::OpenFolder), self.signed_in)),
            Some(("Open Panel".into(), Some(Action::OpenPanel), true)),
            Some((pause.into(), Some(Action::PauseResume), self.signed_in)),
            None,
            Some(("Settings".into(), Some(Action::Settings), true)),
            Some(("Quit".into(), Some(Action::Quit), true)),
        ]
    }

    fn send(&self, action: Action) {
        // The UI's loop is gone only while the app ends.
        let _ = self.actions.send_blocking(action);
    }
}

impl ksni::Tray for Item {
    fn id(&self) -> String {
        APP_ID.into()
    }

    fn title(&self) -> String {
        "Hearth".into()
    }

    fn category(&self) -> ksni::Category {
        ksni::Category::ApplicationStatus
    }

    fn icon_theme_path(&self) -> String {
        self.icons.clone()
    }

    fn icon_name(&self) -> String {
        self.icon()
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip { title: "Hearth".into(), description: self.view.label.clone(), ..Default::default() }
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        self.send(Action::OpenPanel);
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        self.entries()
            .into_iter()
            .map(|entry| match entry {
                None => ksni::MenuItem::Separator,
                Some((label, action, enabled)) => StandardItem {
                    label,
                    enabled,
                    activate: Box::new(move |item: &mut Item| {
                        if let Some(a) = action {
                            item.send(a);
                        }
                    }),
                    ..Default::default()
                }
                .into(),
            })
            .collect()
    }
}

/// The running tray item.
pub(crate) struct Tray {
    handle: ksni::blocking::Handle<Item>,
}

impl Tray {
    /// Writes the icons and starts the item; `None` when there is no
    /// session bus at all (the app then has its window alone).
    pub(crate) fn start(actions: async_channel::Sender<Action>) -> Option<Tray> {
        let icons = match write_icons(&gtk::glib::user_cache_dir().join("hearth-desktop").join("tray-icons")) {
            Ok(dir) => dir,
            Err(e) => {
                eprintln!("hearth-desktop: the tray's icons cannot be written: {e}");
                return None;
            }
        };
        let item = Item {
            view: hearth_core_desktop::tray::view(&hearth_core_desktop::tray::Seen::NoAccount),
            paused: false,
            signed_in: false,
            frame: 0,
            icons: icons.display().to_string(),
            actions,
        };
        // A host that appears after the app (the panel starting late at
        // login) still gets the item. The Flatpak's sandbox lets an app own
        // no name but its own: there the item goes by its connection.
        match item.disable_dbus_name(in_flatpak()).assume_sni_available(true).spawn() {
            Ok(handle) => Some(Tray { handle }),
            Err(e) => {
                eprintln!("hearth-desktop: no tray: {e}");
                None
            }
        }
    }

    /// Shows a new state.
    pub(crate) fn show(&self, view: TrayView, paused: bool, signed_in: bool) {
        self.handle.update(move |item| {
            item.view = view;
            item.paused = paused;
            item.signed_in = signed_in;
        });
    }

    /// Turns the syncing icon one frame on (the app's timer calls this
    /// while syncing).
    pub(crate) fn turn(&self) {
        self.handle.update(|item| {
            if item.view.state == TrayState::Syncing {
                item.frame = (item.frame + 1) % SYNC_FRAMES;
            }
        });
    }

    /// Ends the item (Quit).
    pub(crate) fn stop(&self) {
        let _ = self.handle.shutdown();
    }
}

/// The tray's icon files, from the app's resources: each state's icon and
/// the syncing frames, both directly in `dir` and in its hicolor layout,
/// since hosts read IconThemePath either way.
fn write_icons(dir: &Path) -> Result<PathBuf, String> {
    let status = dir.join("hicolor/scalable/status");
    std::fs::create_dir_all(&status).map_err(|e| e.to_string())?;
    let states = [
        TrayState::SignedOut,
        TrayState::NotRunning,
        TrayState::Attention,
        TrayState::Paused,
        TrayState::Offline,
        TrayState::UpToDate,
    ];
    let mut names: Vec<String> = states.iter().map(|s| format!("{}-symbolic", state_icon(*s))).collect();
    names.extend((0..SYNC_FRAMES).map(|n| format!("{}-{n}-symbolic", state_icon(TrayState::Syncing))));
    for name in names {
        let resource = format!("/com/danvics/hearth/desktop/icons/scalable/actions/{name}.svg");
        let bytes = gtk::gio::resources_lookup_data(&resource, gtk::gio::ResourceLookupFlags::NONE)
            .map_err(|e| format!("{resource}: {e}"))?;
        for target in [dir.join(format!("{name}.svg")), status.join(format!("{name}.svg"))] {
            std::fs::write(&target, &bytes).map_err(|e| format!("{}: {e}", target.display()))?;
        }
    }
    Ok(dir.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;
    use hearth_core_desktop::tray::{Seen, view};

    fn item(state: TrayState, paused: bool, signed_in: bool) -> Item {
        let (tx, _rx) = async_channel::unbounded();
        let mut v = view(&Seen::NoAccount);
        v.state = state;
        v.label = "Label".into();
        Item { view: v, paused, signed_in, frame: 7, icons: String::new(), actions: tx }
    }

    #[test]
    fn the_menu_has_the_state_then_the_actions() {
        let labels = item(TrayState::UpToDate, false, true).entries();
        assert_eq!(labels[0], Some(("Label".into(), None, false)));
        assert!(labels.contains(&Some(("Pause".into(), Some(Action::PauseResume), true))));
        assert!(labels.contains(&Some(("Quit".into(), Some(Action::Quit), true))));
    }

    #[test]
    fn paused_offers_resume_and_signed_out_offers_no_folder() {
        let e = item(TrayState::Paused, true, true).entries();
        assert!(e.contains(&Some(("Resume".into(), Some(Action::PauseResume), true))));
        let e = item(TrayState::SignedOut, false, false).entries();
        assert!(e.contains(&Some(("Open Hearth Folder".into(), Some(Action::OpenFolder), false))));
    }

    #[test]
    fn the_syncing_icon_turns_through_its_frames() {
        assert_eq!(item(TrayState::Syncing, false, true).icon(), "hearth-syncing-1-symbolic");
        assert_eq!(item(TrayState::Offline, false, true).icon(), "hearth-offline-symbolic");
    }
}
