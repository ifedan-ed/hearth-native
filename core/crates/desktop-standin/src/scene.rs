//! The stand-in's scenes: what its status says, and how pause, resume,
//! approve and the folder choices change it. Each scene is one state the
//! desktop apps must draw, so every screen has a scene that shows it.
//!
//! Names and folders are ordinary ones (Hearth is a general app). Times
//! are counted back from the moment asked, so "2 min ago" stays true in
//! every screenshot.

use std::collections::BTreeSet;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use hearth_core_desktop::protocol::{
    ActivityKind, ActivityLine, Direction, FolderLine, LimitChange, MassChangeLine, MountLine, OriginalLine,
    ProblemLine, Reply, Request, State, StatusReport, StopKind, TransferLine,
};

/// One state of the service to draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scene {
    /// Nothing to do; recent activity.
    UpToDate,
    /// Transfers in progress that move on with time.
    Syncing,
    /// Paused by the person.
    Paused,
    /// Hearth cannot be reached.
    Offline,
    /// A guard stopped the service.
    Stopped,
    /// A large removal waits for Allow.
    MassChange,
    /// Items that cannot be synced.
    Problems,
    /// Conflict copies were made.
    Conflicts,
}

impl Scene {
    /// The scene named `name` (HEARTH_STANDIN_SCENE).
    pub(crate) fn named(name: &str) -> Option<Scene> {
        Some(match name {
            "up-to-date" => Scene::UpToDate,
            "syncing" => Scene::Syncing,
            "paused" => Scene::Paused,
            "offline" => Scene::Offline,
            "stopped" => Scene::Stopped,
            "mass-change" => Scene::MassChange,
            "problems" => Scene::Problems,
            "conflicts" => Scene::Conflicts,
            _ => return None,
        })
    }
}

/// Who and where, from `connect`.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Connected {
    pub(crate) server: String,
    pub(crate) folder: String,
    pub(crate) user: String,
    pub(crate) device: String,
    pub(crate) name: String,
}

/// The folders selective sync offers.
const FOLDERS: [&str; 8] =
    ["Documents", "Documents/Taxes", "Music", "Photos", "Photos/Raw", "Projects", "Shared", "Shared/Team"];

/// The running stand-in's state.
pub(crate) struct Service {
    scene: Scene,
    who: Connected,
    paused: bool,
    approved: bool,
    stop_cleared: bool,
    excluded: BTreeSet<String>,
    limits: (Option<u64>, Option<u64>),
    started: Instant,
}

impl Service {
    pub(crate) fn new(scene: Scene, who: Connected) -> Service {
        Service {
            scene,
            who,
            paused: scene == Scene::Paused,
            approved: false,
            stop_cleared: false,
            excluded: BTreeSet::from(["Photos/Raw".to_string()]),
            limits: (None, None),
            started: Instant::now(),
        }
    }

    /// Answers one request; `true` beside the reply means "then stop".
    pub(crate) fn answer(&mut self, request: Request) -> (Reply, bool) {
        let done = |text: &str| Reply::Done { text: text.into() };
        let reply = match request {
            Request::Status => Reply::Status(Box::new(self.status())),
            Request::Folders => Reply::Folders { folders: self.folders() },
            Request::Pause => {
                self.paused = true;
                done("Paused")
            }
            Request::Resume => {
                self.paused = false;
                self.stop_cleared = true;
                done("Resumed")
            }
            Request::Exclude { path } => {
                self.excluded.insert(path);
                done("Not synced")
            }
            Request::Include { path } => {
                self.excluded.remove(&path);
                done("Synced")
            }
            Request::ApproveMassChange { token } | Request::KeepMassChange { token }
                if token.is_none() || token != self.mass_change_token() =>
            {
                Reply::Refused { text: "nothing waits".into() }
            }
            Request::ApproveMassChange { .. } => {
                self.approved = true;
                done("Allowed")
            }
            Request::KeepMassChange { .. } => {
                self.approved = true;
                done("Kept")
            }
            Request::ConfirmInstance | Request::ConfirmRoot => {
                self.stop_cleared = true;
                done("Confirmed")
            }
            Request::Limits { upload, download } => {
                let set = |limit: &mut Option<u64>, change: LimitChange| match change {
                    LimitChange::Keep => {}
                    LimitChange::Off => *limit = None,
                    LimitChange::To(kib) => *limit = Some(kib),
                };
                set(&mut self.limits.0, upload);
                set(&mut self.limits.1, download);
                done("Limits set")
            }
            Request::Stop => return (done("Stopping"), true),
        };
        (reply, false)
    }

    fn folders(&self) -> Vec<FolderLine> {
        FOLDERS
            .iter()
            .map(|p| FolderLine {
                path: (*p).into(),
                state: if self.excluded.contains(*p) { "not synced" } else { "synced" }.into(),
            })
            .collect()
    }

    fn state(&self) -> State {
        if self.paused {
            return State::PausedByYou;
        }
        match self.scene {
            Scene::Offline => State::Offline,
            Scene::Stopped if !self.stop_cleared => State::Stopped,
            Scene::MassChange if !self.approved => State::Stopped,
            Scene::Syncing => State::Syncing,
            _ => State::UpToDate,
        }
    }

    pub(crate) fn status(&self) -> StatusReport {
        let state = self.state();
        let now = now();
        let (kind, reason) = match self.scene {
            Scene::MassChange => (StopKind::MassChange, "a large number of files would be removed"),
            _ => (StopKind::RootUnavailable, "The synced folder was replaced"),
        };
        StatusReport {
            state,
            stopped: (state == State::Stopped).then(|| reason.into()),
            stop_kind: (state == State::Stopped).then_some(kind),
            watching: true,
            server: self.who.server.clone(),
            root: self.who.folder.clone(),
            device: self.who.name.clone(),
            user: self.who.user.clone(),
            files: 4_812,
            folders: 236,
            in_flight: if state == State::Syncing { 3 } else { 0 },
            mounts: vec![MountLine { id: "m_own".into(), path: String::new(), selected: true, settled: true }],
            problems: self.problems(),
            conflicts: self.conflicts(),
            originals: self.originals(),
            recovered: if self.scene == Scene::Problems { 2 } else { 0 },
            ignored: 12,
            mass_change: self.mass_change(),
            mass_change_token: self.mass_change_token(),
            mass_removed_before: if self.mass_change().is_empty() { 0 } else { 16 },
            exclude_pending: vec![],
            activity: activity(now),
            transfers: if state == State::Syncing { self.transfers() } else { vec![] },
            upload_kib: self.limits.0,
            download_kib: self.limits.1,
        }
    }

    fn problems(&self) -> Vec<ProblemLine> {
        if self.scene != Scene::Problems {
            return vec![];
        }
        vec![
            ProblemLine {
                path: "Projects/plan: draft?.txt".into(),
                kind: "file".into(),
                reason: "The name has characters this computer refuses".into(),
            },
            ProblemLine {
                path: "Shared/Team/Budget.xlsx".into(),
                kind: "file".into(),
                reason: "Read-only on Hearth".into(),
            },
        ]
    }

    fn conflicts(&self) -> Vec<String> {
        if self.scene != Scene::Conflicts {
            return vec![];
        }
        // The engine's form (hearth-sync's names.rs, conflict_name).
        vec![
            "Documents/Report (conflict laptop, 2026-12-04 09.12.05).docx".into(),
            "Projects/roadmap (conflict desktop, 2026-12-03 17.40.22).md".into(),
        ]
    }

    /// The first copy was made here, beside its original; the second came
    /// from another computer.
    fn originals(&self) -> Vec<OriginalLine> {
        let copies = self.conflicts();
        let first = copies.into_iter().take(1);
        first.map(|copy| OriginalLine { copy, original: "Documents/Report.docx".into() }).collect()
    }

    fn mass_change_token(&self) -> Option<u64> {
        (!self.mass_change().is_empty()).then_some(7)
    }

    fn mass_change(&self) -> Vec<MassChangeLine> {
        if self.scene != Scene::MassChange || self.approved {
            return vec![];
        }
        vec![MassChangeLine {
            mount: "m_own".into(),
            side: "Hearth".into(),
            count: 1_204,
            examples: vec!["Photos/2024/IMG_2041.jpg".into(), "Photos/2024/IMG_2042.jpg".into()],
        }]
    }

    /// Three transfers whose progress moves with the seconds since start,
    /// wrapping, so the panel's bars move in a live run.
    fn transfers(&self) -> Vec<TransferLine> {
        let t = self.started.elapsed().as_millis() as u64;
        let at = |size: u64, speed: u64| (t * speed) % size;
        vec![
            TransferLine {
                path: "Photos/Lagos/IMG_3120.HEIC".into(),
                direction: Direction::Up,
                done: at(4_200_000, 600),
                size: 4_200_000,
            },
            TransferLine {
                path: "Music/Album/03 Evening.flac".into(),
                direction: Direction::Down,
                done: at(38_000_000, 4_000),
                size: 38_000_000,
            },
            TransferLine {
                path: "Documents/Lease.pdf".into(),
                direction: Direction::Up,
                done: at(820_000, 300),
                size: 820_000,
            },
        ]
    }
}

/// Recent activity, newest first, counted back from `now`.
fn activity(now: i64) -> Vec<ActivityLine> {
    let line = |path: &str, kind, minutes: i64| ActivityLine { path: path.into(), kind, at: now - minutes * 60 };
    vec![
        line("Documents/Budget 2027.xlsx", ActivityKind::Uploaded, 2),
        line("Photos/Lagos/IMG_3118.HEIC", ActivityKind::Downloaded, 5),
        line("Projects/website/index.html", ActivityKind::Uploaded, 14),
        line("Documents/Old drafts", ActivityKind::Removed, 40),
        line("Music/Album/02 Morning.flac", ActivityKind::Downloaded, 95),
        line("Projects/roadmap.md", ActivityKind::Moved, 180),
    ]
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn who() -> Connected {
        Connected {
            server: "https://hearth.example".into(),
            folder: "/home/ada/Hearth".into(),
            user: "ada".into(),
            device: "d_1".into(),
            name: "laptop".into(),
        }
    }

    #[test]
    fn pause_and_resume_move_the_state_and_are_kept() {
        let mut s = Service::new(Scene::UpToDate, who());
        s.answer(Request::Pause);
        assert_eq!(s.status().state, State::PausedByYou);
        s.answer(Request::Resume);
        assert_eq!(s.status().state, State::UpToDate);
    }

    #[test]
    fn allowing_the_large_removal_clears_it_once() {
        let mut s = Service::new(Scene::MassChange, who());
        assert_eq!(s.status().mass_change.len(), 1);
        // An answer to another question, or to none named.
        for token in [None, Some(6)] {
            assert!(matches!(s.answer(Request::ApproveMassChange { token }).0, Reply::Refused { .. }));
        }
        let token = s.status().mass_change_token;
        assert!(matches!(s.answer(Request::ApproveMassChange { token }).0, Reply::Done { .. }));
        assert!(s.status().mass_change.is_empty());
        assert!(matches!(s.answer(Request::ApproveMassChange { token }).0, Reply::Refused { .. }));
    }

    #[test]
    fn keeping_the_files_answers_the_large_removal_too() {
        let mut s = Service::new(Scene::MassChange, who());
        assert_eq!((s.status().state, s.status().stop_kind), (State::Stopped, Some(StopKind::MassChange)));
        let token = s.status().mass_change_token;
        assert!(matches!(s.answer(Request::KeepMassChange { token }).0, Reply::Done { .. }));
        assert!(s.status().mass_change.is_empty());
        assert_eq!(s.status().state, State::UpToDate);
    }

    #[test]
    fn folder_choices_show_in_the_folders() {
        let mut s = Service::new(Scene::UpToDate, who());
        s.answer(Request::Exclude { path: "Music".into() });
        s.answer(Request::Include { path: "Photos/Raw".into() });
        let f = s.folders();
        let state = |p: &str| f.iter().find(|l| l.path == p).unwrap().state.clone();
        assert_eq!(state("Music"), "not synced");
        assert_eq!(state("Photos/Raw"), "synced");
    }

    #[test]
    fn every_scene_has_a_name() {
        for n in ["up-to-date", "syncing", "paused", "offline", "stopped", "mass-change", "problems", "conflicts"] {
            assert!(Scene::named(n).is_some(), "{n}");
        }
    }

    #[test]
    fn conflict_copies_are_named_as_the_engine_names_them() {
        let s = Service::new(Scene::Conflicts, who());
        for path in s.status().conflicts {
            assert!(hearth_core_desktop::conflict::parse(&path, &[]).is_some(), "{path}");
        }
    }

    #[test]
    fn a_stop_says_which_guard() {
        let s = Service::new(Scene::Stopped, who());
        assert_eq!(s.status().stop_kind, Some(StopKind::RootUnavailable));
    }

    #[test]
    fn stop_ends_the_service() {
        assert!(Service::new(Scene::UpToDate, who()).answer(Request::Stop).1);
    }
}
