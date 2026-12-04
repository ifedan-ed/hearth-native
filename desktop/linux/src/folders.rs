//! Selective sync's checked tree, from the service's flat list of folders
//! (`folders`: every folder that can be chosen, with its state). Drawn as
//! indented rows in Settings: a folder inside one that is not synced is
//! not synced either, so it shows unchecked and cannot be changed until
//! its parent is synced again.

use hearth_core_desktop::protocol::{FolderChoice, FolderLine};

/// One row of the tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FolderRow {
    /// The folder, from the synced folder (what `exclude` and `include` take).
    pub(crate) path: String,
    /// Its own name.
    pub(crate) name: String,
    /// How deep it is: 0 for a folder at the top.
    pub(crate) depth: usize,
    /// Synced to this device (its own choice and its parents').
    pub(crate) checked: bool,
    /// Whether its check can be changed (no parent left out).
    pub(crate) sensitive: bool,
    /// Chosen as not synced and on neither side yet.
    pub(crate) waiting: bool,
    /// The service's word for a state this app does not know (a newer
    /// service), shown as it is.
    pub(crate) unknown: Option<String>,
}

/// The rows, parents before their children, in name order.
pub(crate) fn rows(lines: &[FolderLine]) -> Vec<FolderRow> {
    let mut sorted: Vec<&FolderLine> = lines.iter().collect();
    // By path parts, so "Photos/Raw" follows "Photos" and precedes
    // "Photos 2026" (a plain string sort puts the space before the `/`).
    sorted.sort_by(|a, b| a.path.split('/').cmp(b.path.split('/')));
    let left_out = |line: &FolderLine| matches!(line.choice(), Some(FolderChoice::NotSynced | FolderChoice::Waiting));
    let mut out: Vec<FolderRow> = Vec::with_capacity(sorted.len());
    for line in sorted {
        let parent_out = lines.iter().any(|p| left_out(p) && line.path.starts_with(&format!("{}/", p.path)));
        // Indented under the folders above it that are listed, and named
        // from the nearest one: a folder whose parent is not listed
        // ("Shared/Team" without "Shared") stays at its listed ancestor's
        // depth with its whole path, never under the row above it.
        let listed: Vec<&str> = ancestors(&line.path).filter(|a| lines.iter().any(|l| l.path == *a)).collect();
        let name = match listed.first() {
            Some(nearest) => &line.path[nearest.len() + 1..],
            None => line.path.as_str(),
        };
        let depth = listed.len();
        out.push(FolderRow {
            path: line.path.clone(),
            name: name.to_string(),
            depth,
            checked: !parent_out && !left_out(line),
            sensitive: !parent_out,
            waiting: line.choice() == Some(FolderChoice::Waiting),
            unknown: line.choice().is_none().then(|| line.state.clone()),
        });
    }
    out
}

/// The folders `path` is inside, nearest first: "a/b/c" gives "a/b", "a".
fn ancestors(path: &str) -> impl Iterator<Item = &str> {
    path.char_indices().rev().filter(|(_, c)| *c == '/').map(move |(i, _)| &path[..i])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(path: &str, state: &str) -> FolderLine {
        FolderLine { path: path.into(), state: state.into() }
    }

    #[test]
    fn children_follow_their_parents_and_are_indented() {
        let r = rows(&[line("Photos 2026", "synced"), line("Photos/Raw", "synced"), line("Photos", "synced")]);
        let order: Vec<_> = r.iter().map(|r| (r.path.as_str(), r.depth)).collect();
        assert_eq!(order, [("Photos", 0), ("Photos/Raw", 1), ("Photos 2026", 0)]);
        assert_eq!(r[1].name, "Raw");
    }

    #[test]
    fn a_folder_inside_one_left_out_is_unchecked_and_fixed() {
        let r = rows(&[line("Music", "not synced"), line("Music/Live", "synced"), line("Docs", "waiting")]);
        let music = r.iter().find(|r| r.path == "Music").unwrap();
        let live = r.iter().find(|r| r.path == "Music/Live").unwrap();
        let docs = r.iter().find(|r| r.path == "Docs").unwrap();
        assert!(!music.checked && music.sensitive);
        assert!(!live.checked && !live.sensitive);
        assert!(!docs.checked && docs.waiting);
    }

    #[test]
    fn a_state_this_app_does_not_know_is_kept_as_the_services_word() {
        let r = rows(&[line("A", "archived")]);
        assert_eq!(r[0].unknown.as_deref(), Some("archived"));
        assert!(r[0].checked);
    }

    #[test]
    fn a_folder_whose_parent_is_not_listed_is_not_drawn_under_the_row_above() {
        let r = rows(&[
            line("Projects", "synced"),
            line("Shared/Team", "synced"),
            line("A/B/C", "synced"),
            line("A", "synced"),
        ]);
        let shown: Vec<_> = r.iter().map(|r| (r.name.as_str(), r.depth)).collect();
        assert_eq!(shown, [("A", 0), ("B/C", 1), ("Projects", 0), ("Shared/Team", 0)]);
    }
}
