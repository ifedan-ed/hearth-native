//! The contract with hearth-sync's control socket: lines in the form its
//! host writes (crates/cli control.rs and status.rs: serde, tagged by
//! `reply`, snake_case) are read by this crate's types, and requests are
//! written as the host reads them. The fixture's status line has every
//! field the host writes, in its order (hearth-sync's
//! crates/cli/src/status.rs at the commit ci/hearth-sync.sh pins); the
//! end-to-end run (ci/lanes/desktop-e2e.sh) reads the real service's
//! lines with the same types.

use hearth_core_desktop::protocol::{
    ActivityKind, Direction, FolderChoice, Limit, LimitChange, Reply, Request, State, StopKind,
};

#[test]
fn the_services_lines_are_read() {
    let text = include_str!("fixtures/service-lines.jsonl");
    let replies: Vec<Reply> = text.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    let Reply::Status(real) = &replies[0] else { panic!("{:?}", replies[0]) };
    assert_eq!(real.state, State::UpToDate);
    assert_eq!(real.conflicts.len(), 1);
    assert!(real.activity.iter().any(|a| a.kind == ActivityKind::Downloaded));
    let Reply::Status(status) = &replies[4] else { panic!("{:?}", replies[4]) };
    assert_eq!(status.state, State::Stopped);
    assert_eq!(status.stop_kind, Some(StopKind::InstanceChanged));
    assert_eq!((status.mass_change[0].count, status.mass_removed_before), (500, 20));
    assert_eq!(status.activity[0].kind, ActivityKind::Uploaded);
    assert_eq!(status.transfers[0].direction, Direction::Down);
    assert_eq!((status.upload_kib, status.download_kib), (Some(512), None));
    let Reply::Folders { folders } = &replies[1] else { panic!() };
    assert!(folders.iter().all(|f| f.choice() == Some(FolderChoice::Synced)), "{folders:?}");
    let Reply::Folders { folders } = &replies[5] else { panic!() };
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
        line(&Request::Limits { upload: Limit::rate(256).unwrap().into(), download: LimitChange::from(Limit::None) }),
        r#"{"ask":"limits","upload":{"to":256},"download":"off"}"#
    );
    assert_eq!(
        line(&Request::Limits { upload: LimitChange::Keep, download: LimitChange::Keep }),
        r#"{"ask":"limits","upload":"keep","download":"keep"}"#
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
    assert_eq!(kind("mass_change"), StopKind::MassChange);
    assert_eq!(kind("forbidden"), StopKind::Forbidden);
    assert_eq!(kind("temp_folder_unreadable"), StopKind::TempFolderUnreadable);
    assert_eq!(kind("volume_changed"), StopKind::VolumeChanged);
    // A newer service's kind still reads; the report is never lost.
    assert_eq!(kind("a_kind_from_later"), StopKind::Other);
}

/// hearth-sync's review of 2026-12-15, finding 1: a service from before
/// the desktop fields answers without them, and the app still reads it.
#[test]
fn a_status_from_before_the_desktop_fields_is_read() {
    let text = include_str!("fixtures/service-lines.jsonl");
    let mut line: serde_json::Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
    for key in ["stop_kind", "activity", "transfers", "upload_kib", "download_kib"] {
        assert!(line.as_object_mut().unwrap().remove(key).is_some(), "{key}");
    }
    let Reply::Status(status) = serde_json::from_value::<Reply>(line).unwrap() else { panic!() };
    assert!(status.activity.is_empty() && status.transfers.is_empty() && status.stop_kind.is_none());
}
