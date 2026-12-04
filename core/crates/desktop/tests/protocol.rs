//! The contract with hearth-sync's control socket: lines in the form its
//! host writes (crates/cli control.rs and status.rs: serde, tagged by
//! `reply`, snake_case) are read by this crate's types, and requests are
//! written as the host reads them. The fixture is the service's form
//! without the desktop's asks (no `activity`, no `transfers`), so an
//! engine without them is proved readable. Replace the fixture with lines
//! the real service wrote once it runs on CI (docs/plans/desktop.md).

use hearth_core_desktop::protocol::{FolderChoice, Limit, Reply, Request, State, StopAction, StopKind};

#[test]
fn the_services_lines_are_read() {
    let text = include_str!("fixtures/service-lines.jsonl");
    let replies: Vec<Reply> = text.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    let Reply::Status(status) = &replies[0] else { panic!("{:?}", replies[0]) };
    assert_eq!(status.state, State::UpToDate);
    assert_eq!(status.mass_change[0].count, 500);
    assert!(status.activity.is_empty() && status.transfers.is_empty());
    assert_eq!(status.stop_kind, None);
    let Reply::Folders { folders } = &replies[1] else { panic!() };
    let choices: Vec<_> = folders.iter().map(|f| f.choice()).collect();
    assert_eq!(choices, [Some(FolderChoice::Synced), Some(FolderChoice::NotSynced), Some(FolderChoice::Waiting)]);
    assert!(matches!(&replies[3], Reply::Refused { .. }));
}

#[test]
fn requests_are_written_as_the_service_reads_them() {
    let line = |r: &Request| serde_json::to_string(r).unwrap();
    assert_eq!(line(&Request::Status), r#"{"ask":"status"}"#);
    assert_eq!(line(&Request::ApproveMassChange), r#"{"ask":"approve_mass_change"}"#);
    assert_eq!(line(&Request::Exclude { path: "Photos/Raw".into() }), r#"{"ask":"exclude","path":"Photos/Raw"}"#);
    assert_eq!(
        line(&Request::Limits { up: Limit::rate(256).unwrap(), down: Limit::None }),
        r#"{"ask":"limits","up":{"kind":"rate","kib_per_second":256},"down":{"kind":"none"}}"#
    );
}

#[test]
fn a_stop_kind_is_read_and_names_its_one_action() {
    let line = r#"{"reply":"status","state":"stopped","stopped":"The folder was replaced","stop_kind":"root_unavailable","watching":true,"server":"https://hearth.example","root":"/h","device":"d","user":"ada","files":0,"folders":0,"in_flight":0,"mounts":[],"problems":[],"conflicts":[],"held":0,"ignored":0,"mass_change":[],"exclude_pending":[]}"#;
    let Reply::Status(status) = serde_json::from_str(line).unwrap() else { panic!() };
    assert_eq!(status.stop_kind, Some(StopKind::RootUnavailable));
    let actions = [
        (StopKind::RootUnavailable, StopAction::ConfirmFolder),
        (StopKind::InstanceChanged, StopAction::ConfirmServer),
        (StopKind::SignedOut, StopAction::SignInAgain),
        (StopKind::DiskFull, StopAction::TryAgain),
    ];
    for (kind, action) in actions {
        assert_eq!(kind.action(), action, "{kind:?}");
    }
}
