//! The contract with hearth-sync's control socket: lines in the form its
//! host writes (crates/cli control.rs and status.rs: serde, tagged by
//! `reply`, snake_case) are read by this crate's types, and requests are
//! written as the host reads them. The fixture is the service's form
//! without the desktop's asks (no `activity`, no `transfers`), so an
//! engine without them is proved readable. Replace the fixture with lines
//! the real service wrote once it runs on CI (docs/plans/desktop.md).

use hearth_core_desktop::protocol::{FolderChoice, Limit, Reply, Request, State, StopKind};

#[test]
fn the_services_lines_are_read() {
    let text = include_str!("fixtures/service-lines.jsonl");
    let replies: Vec<Reply> = text.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    let Reply::Status(status) = &replies[0] else { panic!("{:?}", replies[0]) };
    assert_eq!(status.state, State::UpToDate);
    assert_eq!(status.mass_change[0].count, 500);
    assert!(status.activity.is_empty() && status.transfers.is_empty() && status.stop_kind.is_none());
    let Reply::Folders { folders } = &replies[1] else { panic!() };
    let choices: Vec<_> = folders.iter().map(|f| f.choice()).collect();
    assert_eq!(choices, [Some(FolderChoice::Synced), Some(FolderChoice::NotSynced), Some(FolderChoice::Waiting)]);
    assert!(matches!(&replies[3], Reply::Refused { .. }));
}

#[test]
fn the_release_requests_and_reply_have_one_form() {
    let line = |r: &Request| serde_json::to_string(r).unwrap();
    assert_eq!(
        line(&Request::ReleaseLatest { platform: "linux".into() }),
        r#"{"ask":"release_latest","platform":"linux"}"#
    );
    let none: Reply = serde_json::from_str(r#"{"reply":"release","latest":null}"#).unwrap();
    assert_eq!(none, Reply::Release { latest: None });
    let some: Reply =
        serde_json::from_str(r#"{"reply":"release","latest":{"manifest":"bQ==","signature":"cw=="}}"#).unwrap();
    assert!(matches!(some, Reply::Release { latest: Some(_) }));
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
fn each_stop_kind_is_read_by_its_wire_name() {
    // The engine's StopReason names, snake_case (ask 7).
    let kind = |k: &str| serde_json::from_str::<StopKind>(&format!(r#""{k}""#)).unwrap();
    assert_eq!(kind("root_unavailable"), StopKind::RootUnavailable);
    assert_eq!(kind("instance_changed"), StopKind::InstanceChanged);
    assert_eq!(kind("signed_out"), StopKind::SignedOut);
    assert_eq!(kind("client_refused"), StopKind::ClientRefused);
    assert_eq!(kind("api_version"), StopKind::ApiVersion);
    assert_eq!(kind("disk_full"), StopKind::DiskFull);
    assert_eq!(kind("forbidden"), StopKind::Forbidden);
    // A newer service's kind still reads; the report is never lost.
    assert_eq!(kind("a_kind_from_later"), StopKind::Other);
}
