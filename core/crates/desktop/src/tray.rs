//! The tray (menu bar) icon's state and its one-line label, from what the
//! service said. One pure function, so every app shows the same state for
//! the same report and the rule is tested once.
//!
//! A stop or a large change comes before paused and offline. Then come
//! items not synced, work in progress and, at rest, the watcher's health.
//! An idle service without a watcher cannot vouch for recent local edits.

use crate::protocol::{State, StatusReport, StopKind};

/// What the icon shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum TrayState {
    /// No account is connected.
    SignedOut,
    /// The service is not running (or did not answer).
    NotRunning,
    /// Something needs attention, including a folder no longer watched.
    Attention,
    /// The person paused syncing.
    Paused,
    /// Hearth cannot be reached.
    Offline,
    /// Starting or moving changes.
    Syncing,
    /// Nothing to do as far as anyone knows.
    UpToDate,
}

/// The icon's state and its label (the tooltip and the panel's state line).
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct TrayView {
    /// The state.
    pub state: TrayState,
    /// The label: a few words, never a sentence.
    pub label: String,
}

/// What the app knows of one account's service.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seen<'a> {
    /// No account.
    NoAccount,
    /// The service is not running, or its answer failed.
    NotRunning,
    /// The service's last report.
    Report(&'a StatusReport),
}

/// The tray's view of what was seen.
pub fn view(seen: &Seen<'_>) -> TrayView {
    let (state, label) = match seen {
        Seen::NoAccount => (TrayState::SignedOut, "Signed out".to_string()),
        Seen::NotRunning => (TrayState::NotRunning, "Not running".to_string()),
        Seen::Report(r) => of_report(r),
    };
    TrayView { state, label }
}

/// The one icon for several accounts: the state that most needs the
/// person wins (attention, then a service not running, offline,
/// syncing, paused, up to date); no account at all is signed out.
pub fn overall(views: &[TrayView]) -> TrayView {
    let rank = |s: TrayState| match s {
        TrayState::Attention => 0,
        TrayState::NotRunning => 1,
        TrayState::Offline => 2,
        TrayState::Syncing => 3,
        TrayState::Paused => 4,
        TrayState::UpToDate => 5,
        TrayState::SignedOut => 6,
    };
    views.iter().min_by_key(|v| rank(v.state)).cloned().unwrap_or_else(|| view(&Seen::NoAccount))
}

fn of_report(r: &StatusReport) -> (TrayState, String) {
    if r.state == State::Stopped || !r.mass_change.is_empty() {
        return (TrayState::Attention, "Needs attention".into());
    }
    match r.state {
        State::PausedByYou => return (TrayState::Paused, "Paused".into()),
        State::Offline => return (TrayState::Offline, "Offline".into()),
        _ => {}
    }
    if !r.problems.is_empty() {
        return (TrayState::Attention, count(r.problems.len() as u64, "item not synced", "items not synced"));
    }
    match r.state {
        State::Starting => (TrayState::Syncing, "Starting".into()),
        State::Syncing => {
            let n = r.in_flight.max(r.transfers.len() as u64);
            if n == 0 {
                (TrayState::Syncing, "Syncing".into())
            } else {
                (TrayState::Syncing, format!("Syncing {}", count(n, "file", "files")))
            }
        }
        State::UpToDate if !r.watching => (TrayState::Attention, "Folder not watched · Periodic scans only".into()),
        _ => (TrayState::UpToDate, "Up to date".into()),
    }
}

/// What the person can do about a stop: the one action each kind needs
/// (docs/plans/desktop.md, section 3.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum StopAction {
    /// The Hearth now answering is the person's (`confirm_instance`).
    ConfirmServer,
    /// The folder now at the synced folder's place is the one (`confirm_root`).
    ConfirmFolder,
    /// Sign the account out and in again (Hearth no longer takes the
    /// device's token).
    SignInAgain,
    /// Resume: the cause is outside the app (space freed, Hearth or the
    /// app updated), and a stop of a kind the service did not name.
    TryAgain,
}

/// The action for a stopped service's report; `None` when it is not
/// stopped, or only waits for the word on a large removal, which has its
/// own two answers (Allow and Keep Files).
pub fn stop_action(r: &StatusReport) -> Option<StopAction> {
    if r.state != State::Stopped || (r.stop_kind == Some(StopKind::MassChange) && !r.mass_change.is_empty()) {
        return None;
    }
    Some(match r.stop_kind {
        Some(StopKind::InstanceChanged) => StopAction::ConfirmServer,
        Some(StopKind::RootUnavailable | StopKind::VolumeChanged) => StopAction::ConfirmFolder,
        Some(StopKind::SignedOut) => StopAction::SignInAgain,
        Some(
            StopKind::ClientRefused
            | StopKind::ApiVersion
            | StopKind::Forbidden
            | StopKind::TempFolderUnreadable
            | StopKind::MassChange
            | StopKind::Other,
        )
        | None => StopAction::TryAgain,
    })
}

/// "1 file", "3 files".
fn count(n: u64, one: &str, many: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {many}") }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{Direction, MassChangeLine, ProblemLine, TransferLine};

    fn report(state: State) -> StatusReport {
        StatusReport {
            state,
            stopped: None,
            stop_kind: None,
            watching: true,
            server: "https://hearth.example".into(),
            root: "/home/a/Hearth".into(),
            device: "laptop".into(),
            user: "ada".into(),
            files: 10,
            folders: 2,
            in_flight: 0,
            mounts: vec![],
            problems: vec![],
            conflicts: vec![],
            originals: vec![],
            recovered: 0,
            ignored: 0,
            mass_change: vec![],
            mass_change_token: None,
            mass_removed_before: 0,
            exclude_pending: vec![],
            activity: vec![],
            transfers: vec![],
            upload_kib: None,
            download_kib: None,
        }
    }

    fn state_of(r: &StatusReport) -> TrayView {
        view(&Seen::Report(r))
    }

    #[test]
    fn each_state_has_its_icon_and_label() {
        let cases = [
            (State::UpToDate, TrayState::UpToDate, "Up to date"),
            (State::Starting, TrayState::Syncing, "Starting"),
            (State::Syncing, TrayState::Syncing, "Syncing"),
            (State::PausedByYou, TrayState::Paused, "Paused"),
            (State::Offline, TrayState::Offline, "Offline"),
            (State::Stopped, TrayState::Attention, "Needs attention"),
        ];
        for (state, icon, label) in cases {
            let v = state_of(&report(state));
            assert_eq!((v.state, v.label.as_str()), (icon, label), "{state:?}");
        }
        assert_eq!(view(&Seen::NoAccount).state, TrayState::SignedOut);
        assert_eq!(view(&Seen::NotRunning).label, "Not running");
    }

    #[test]
    fn several_accounts_show_the_one_that_most_needs_the_person() {
        let up = state_of(&report(State::UpToDate));
        let paused = state_of(&report(State::PausedByYou));
        let stopped = state_of(&report(State::Stopped));
        assert_eq!(overall(&[up.clone(), paused.clone()]).state, TrayState::Paused);
        assert_eq!(overall(&[up, stopped, paused]).state, TrayState::Attention);
        assert_eq!(overall(&[]).state, TrayState::SignedOut);
    }

    #[test]
    fn a_lost_watcher_is_visible_until_it_recovers() {
        let mut r = report(State::UpToDate);
        r.watching = false;
        let warning = state_of(&r);
        assert_eq!(warning.state, TrayState::Attention);
        assert!(warning.label.contains("Periodic scans only"));
        assert_eq!(overall(&[state_of(&report(State::UpToDate)), warning.clone()]), warning);
        r.state = State::Offline;
        assert_eq!(state_of(&r).state, TrayState::Offline);
        r.state = State::UpToDate;
        r.watching = true;
        assert_eq!(state_of(&r).state, TrayState::UpToDate);
    }

    #[test]
    fn syncing_counts_what_is_in_flight() {
        let mut r = report(State::Syncing);
        r.in_flight = 1;
        assert_eq!(state_of(&r).label, "Syncing 1 file");
        r.in_flight = 0;
        r.transfers = vec![
            TransferLine { path: "a".into(), direction: Direction::Up, done: 0, size: 1 },
            TransferLine { path: "b".into(), direction: Direction::Down, done: 0, size: 1 },
        ];
        assert_eq!(state_of(&r).label, "Syncing 2 files");
    }

    #[test]
    fn a_waiting_large_change_needs_attention_even_when_paused() {
        let mut r = report(State::PausedByYou);
        r.mass_change.push(MassChangeLine { mount: "m".into(), side: "Hearth".into(), count: 500, examples: vec![] });
        assert_eq!(state_of(&r).state, TrayState::Attention);
    }

    #[test]
    fn each_stop_has_its_one_action() {
        let mut r = report(State::UpToDate);
        assert_eq!(stop_action(&r), None);
        r.state = State::Stopped;
        assert_eq!(stop_action(&r), Some(StopAction::TryAgain));
        let cases = [
            (StopKind::InstanceChanged, StopAction::ConfirmServer),
            (StopKind::RootUnavailable, StopAction::ConfirmFolder),
            (StopKind::SignedOut, StopAction::SignInAgain),
            (StopKind::VolumeChanged, StopAction::ConfirmFolder),
            (StopKind::TempFolderUnreadable, StopAction::TryAgain),
            (StopKind::ApiVersion, StopAction::TryAgain),
            (StopKind::ClientRefused, StopAction::TryAgain),
        ];
        for (kind, action) in cases {
            r.stop_kind = Some(kind);
            assert_eq!(stop_action(&r), Some(action), "{kind:?}");
        }
    }

    #[test]
    fn a_large_removal_is_answered_by_its_own_buttons() {
        let mut r = report(State::Stopped);
        r.stop_kind = Some(StopKind::MassChange);
        assert_eq!(stop_action(&r), Some(StopAction::TryAgain));
        r.mass_change.push(MassChangeLine { mount: "m".into(), side: "Hearth".into(), count: 500, examples: vec![] });
        assert_eq!(stop_action(&r), None);
        assert_eq!(state_of(&r).state, TrayState::Attention);
    }

    #[test]
    fn items_not_synced_need_attention_unless_paused_or_offline() {
        let mut r = report(State::UpToDate);
        r.problems.push(ProblemLine { path: "a:b".into(), kind: "file".into(), reason: "name".into() });
        assert_eq!(state_of(&r).label, "1 item not synced");
        r.state = State::PausedByYou;
        assert_eq!(state_of(&r).state, TrayState::Paused);
    }
}
