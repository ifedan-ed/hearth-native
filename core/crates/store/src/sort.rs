//! The orders Files shows its rows in: by name, date modified, size or
//! kind, either way, folders first or among the files. The same orders
//! as Hearth's web Files (its sortItems: folders first, ties broken by
//! name), plus kind and the choice to mix folders in.
//!
//! A sort is turned into an ORDER BY here, once, for every reader (a
//! folder's page, a list, the search on the device, the kept items), so
//! every list orders its rows by the same rule. The settings row keeps a
//! chosen sort as short text ([`Sort::encode`]).

/// What rows are ordered by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SortKey {
    /// The name, without case (SQLite's NOCASE, then the exact name).
    Name,
    /// The last change.
    Modified,
    /// Bytes.
    Size,
    /// The type Hearth found (its MIME type), then the name.
    Kind,
}

/// One order of rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Sort {
    /// What is compared first.
    pub key: SortKey,
    /// Largest, newest or last first.
    pub descending: bool,
    /// Folders before files (else they are ordered among them).
    pub folders_first: bool,
}

impl Sort {
    /// By name, A to Z, folders first: the order Files opens with, and
    /// the one the system's file browsers are given.
    pub const NAME: Sort = Sort { key: SortKey::Name, descending: false, folders_first: true };

    /// The ORDER BY terms after any folders-first term, for columns named
    /// with `prefix` (`""`, or `"e."` in a join). Each key ends with the
    /// name so ties always fall the same way; descending reverses it all,
    /// as the web's sort does.
    pub(crate) fn terms(&self, prefix: &str) -> String {
        let dir = if self.descending { " DESC" } else { "" };
        let name = format!("{prefix}name COLLATE NOCASE{dir}, {prefix}name{dir}");
        match self.key {
            SortKey::Name => name,
            SortKey::Modified => format!("{prefix}mtime{dir}, {name}"),
            SortKey::Size => format!("{prefix}size{dir}, {name}"),
            SortKey::Kind => format!("{prefix}mime{dir}, {name}"),
        }
    }

    /// The whole ORDER BY (without the words): folders first when asked.
    pub(crate) fn order(&self, prefix: &str) -> String {
        if self.folders_first { format!("{prefix}is_dir DESC, {}", self.terms(prefix)) } else { self.terms(prefix) }
    }

    /// The sort as the settings row keeps it: `name:asc:folders`.
    pub fn encode(&self) -> String {
        let key = match self.key {
            SortKey::Name => "name",
            SortKey::Modified => "modified",
            SortKey::Size => "size",
            SortKey::Kind => "kind",
        };
        let dir = if self.descending { "desc" } else { "asc" };
        let folders = if self.folders_first { "folders" } else { "mixed" };
        format!("{key}:{dir}:{folders}")
    }

    /// A sort read back from [`Sort::encode`]'s text; None when the text
    /// is not one (a row written by a later version), so the caller's
    /// own default stands.
    pub fn decode(s: &str) -> Option<Sort> {
        let mut parts = s.split(':');
        let key = match parts.next()? {
            "name" => SortKey::Name,
            "modified" => SortKey::Modified,
            "size" => SortKey::Size,
            "kind" => SortKey::Kind,
            _ => return None,
        };
        let descending = match parts.next()? {
            "asc" => false,
            "desc" => true,
            _ => return None,
        };
        let folders_first = match parts.next()? {
            "folders" => true,
            "mixed" => false,
            _ => return None,
        };
        parts.next().is_none().then_some(Sort { key, descending, folders_first })
    }
}
