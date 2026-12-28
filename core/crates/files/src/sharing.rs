//! Sharing with Hearth's roles, as the web's sharing section words and
//! computes them (web/src/screens/files/Sharing.tsx): a role is a set of
//! permission bits (1 read, 2 update, 4 create, 8 delete, 16 share).
//!
//!   - People: Can view (read), Can edit (a file: update; a folder:
//!     update, create, delete), Custom (any other mix, left from before
//!     the roles, shown until someone picks a role). Picking a role keeps
//!     "may share on" (16) as it was and never gives more than the sharer
//!     has.
//!   - Links: Can view, Can edit, Upload only (a folder: create alone).
//!
//! The rules live here once, so the apps only show roles and call.

use super::{Error, Files, entry, millis};
use hearth_core_api::{Client, types};
use hearth_core_store::Entry;

const READ: i64 = 1;
const UPDATE: i64 = 2;
const CREATE: i64 = 4;
const DELETE: i64 = 8;
/// May share on.
pub const SHARE: i64 = 16;
const WRITE: i64 = UPDATE | CREATE | DELETE;

/// A share's role.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Can view.
    View,
    /// Can edit.
    Edit,
    /// Upload only (links to folders).
    Upload,
    /// A mix of single rights from before the roles.
    Custom,
}

impl Role {
    /// The server's word (shares.Role*), as Incoming.role carries it.
    pub fn name(self) -> &'static str {
        match self {
            Role::View => "view",
            Role::Edit => "edit",
            Role::Upload => "upload",
            Role::Custom => "custom",
        }
    }
}

/// "Edit" on a file or a folder.
fn edit_bits(is_dir: bool) -> i64 {
    if is_dir { WRITE } else { UPDATE }
}

/// The role of a share of `kind` (`link`, `email`, `user`, ...) with
/// `perms`.
pub fn role_of(kind: &str, perms: i64, is_dir: bool) -> Role {
    if kind == "link" || kind == "email" {
        if perms == CREATE {
            return Role::Upload;
        }
        return if perms & UPDATE != 0 { Role::Edit } else { Role::View };
    }
    let w = perms & WRITE;
    if w == 0 {
        Role::View
    } else if w == edit_bits(is_dir) {
        Role::Edit
    } else {
        Role::Custom
    }
}

/// The bits for `role` on a share of `kind`: `old` is the share's bits
/// now (0 for a new one; "may share on" is kept from it), `mine` what the
/// sharer may do (a role never gives more).
pub fn perms_for(kind: &str, role: Role, is_dir: bool, old: i64, mine: i64) -> i64 {
    if kind == "link" || kind == "email" {
        return match role {
            Role::Upload if is_dir => CREATE,
            Role::Edit => (READ | edit_bits(is_dir)) & (mine | READ),
            _ => READ,
        };
    }
    let base = (old & !WRITE) | READ;
    match role {
        Role::Edit => base | (edit_bits(is_dir) & mine),
        _ => base,
    }
}

/// One share of a file or folder, as the sharing screen shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct ShareInfo {
    /// Hearth's id of the share.
    pub id: i64,
    /// `user`, `group`, `team`, `link`, `email` or `remote`.
    pub kind: String,
    /// Whom it is with (a link: its label).
    pub with_name: String,
    /// The role.
    pub role: Role,
    /// The bits (for "may share on" and for changing the role).
    pub perms: i64,
    /// A link's address.
    pub url: String,
    /// A link has a password.
    pub has_password: bool,
    /// A link's end, Unix milliseconds (0: none).
    pub expires_ms: i64,
    /// Downloads through a link.
    pub downloads: i64,
    /// How many downloads a link allows (0: any number).
    pub download_limit: i64,
    /// A link's page offers no Download.
    pub hide_download: bool,
    /// This person made the share (and may change it).
    pub mine: bool,
}

/// What to change on a link; `None` leaves each as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LinkChange {
    /// A password (`""` removes it).
    pub password: Option<String>,
    /// An end date (`YYYY-MM-DD`, or `"none"`).
    pub expires: Option<String>,
    /// How many downloads it allows (0: any number).
    pub download_limit: Option<i64>,
    /// Whether its page leaves Download out.
    pub hide_download: Option<bool>,
    /// Its label (`""`: none).
    pub label: Option<String>,
}

impl ShareInfo {
    fn of(s: &types::Share) -> Self {
        ShareInfo {
            id: s.id,
            kind: s.r#type.clone(),
            with_name: if s.r#type == "link" { s.label.clone() } else { s.with_name.clone() },
            role: role_of(&s.r#type, s.permissions, s.is_dir),
            perms: s.permissions,
            url: s.url.clone().unwrap_or_default(),
            has_password: s.has_password,
            expires_ms: s.expires_at.as_deref().map(millis).unwrap_or(0),
            downloads: s.download_count,
            download_limit: s.download_limit.unwrap_or(0),
            hide_download: s.hide_download,
            mine: s.mine,
        }
    }
}

/// Whom one can share with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecipientKind {
    /// A person.
    User,
    /// A group.
    Group,
    /// A team.
    Team,
    /// An email address (a guest is made for it).
    Guest,
    /// Someone on another server (name@server).
    Remote,
}

/// A recipient found for the text typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recipient {
    /// What it is.
    pub kind: RecipientKind,
    /// Hearth's id (users, groups, teams); 0 otherwise.
    pub id: i64,
    /// The name, or the address.
    pub name: String,
    /// A second line (the username, a group's size).
    pub sub: String,
}

impl Files {
    /// The shares of a file or folder.
    pub async fn shares_of(&self, api: &Client, path: &str) -> Result<Vec<ShareInfo>, Error> {
        Ok(api.shares_of(Some(path)).await?.shares.iter().map(ShareInfo::of).collect())
    }

    /// Makes a public link with `role`, and with `password` at once: where
    /// the organisation asks one of every link, Hearth refuses a link
    /// without.
    pub async fn share_link(
        &self,
        api: &Client,
        item: &Entry,
        role: Role,
        password: Option<&str>,
    ) -> Result<ShareInfo, Error> {
        let body = types::ShareBody {
            path: Some(item.path.clone()),
            r#type: Some("link".into()),
            permissions: Some(perms_for("link", role, item.is_dir, 0, item.perms)),
            password: password.map(Into::into),
            ..Default::default()
        };
        let s = api.share_create(&body).await?;
        self.store.put_entry(&Entry { shared: "public".into(), ..item.clone() })?;
        Ok(ShareInfo::of(&s))
    }

    /// Shares with a person, group, team, address or remote account.
    pub async fn share_with(&self, api: &Client, item: &Entry, to: &Recipient, role: Role) -> Result<ShareInfo, Error> {
        let (kind, with_id, with) = match to.kind {
            RecipientKind::User => ("user", Some(to.id), None),
            RecipientKind::Group => ("group", Some(to.id), None),
            RecipientKind::Team => ("team", Some(to.id), None),
            RecipientKind::Guest => ("guest", None, Some(to.name.clone())),
            RecipientKind::Remote => ("remote", None, Some(to.name.clone())),
        };
        let body = types::ShareBody {
            path: Some(item.path.clone()),
            r#type: Some(kind.into()),
            with_id,
            with,
            permissions: Some(perms_for(kind, role, item.is_dir, 0, item.perms)),
            ..Default::default()
        };
        let s = api.share_create(&body).await?;
        if item.shared.is_empty() {
            self.store.put_entry(&Entry { shared: "people".into(), ..item.clone() })?;
        }
        Ok(ShareInfo::of(&s))
    }

    /// Gives a share another role.
    pub async fn set_role(
        &self,
        api: &Client,
        item: &Entry,
        share: &ShareInfo,
        role: Role,
    ) -> Result<ShareInfo, Error> {
        let body = types::ShareBody {
            permissions: Some(perms_for(&share.kind, role, item.is_dir, share.perms, item.perms)),
            ..Default::default()
        };
        Ok(ShareInfo::of(&api.share_update(share.id, &body).await?))
    }

    /// Turns "may share on" on or off for a person's share.
    pub async fn set_reshare(&self, api: &Client, share: &ShareInfo, on: bool) -> Result<ShareInfo, Error> {
        let perms = if on { share.perms | SHARE } else { share.perms & !SHARE };
        let body = types::ShareBody { permissions: Some(perms), ..Default::default() };
        Ok(ShareInfo::of(&api.share_update(share.id, &body).await?))
    }

    /// Changes a link's options, those of `to` that are set.
    pub async fn set_link_options(&self, api: &Client, share: &ShareInfo, to: LinkChange) -> Result<ShareInfo, Error> {
        let body = types::ShareBody {
            password: to.password,
            expires_at: to.expires,
            download_limit: to.download_limit,
            hide_download: to.hide_download,
            label: to.label,
            ..Default::default()
        };
        Ok(ShareInfo::of(&api.share_update(share.id, &body).await?))
    }

    /// Mails a link's address to someone. Hearth sends the mail, and never
    /// the link's password.
    pub async fn mail_link(&self, api: &Client, share: &ShareInfo, to: &str) -> Result<(), Error> {
        Ok(api.share_mail(share.id, &types::ShareMailInputBody { to: to.trim().into() }).await?)
    }

    /// Stops a share.
    pub async fn unshare(&self, api: &Client, share: &ShareInfo) -> Result<(), Error> {
        Ok(api.share_delete(share.id).await?)
    }

    /// Adds something shared with one to one's files (at the top).
    pub async fn place_share(&self, api: &Client, share_id: i64) -> Result<Entry, Error> {
        let e = entry(&api.share_place(share_id).await?);
        self.store.put_entry(&e)?;
        Ok(e)
    }

    /// Whom one can share with, for the text typed.
    pub async fn recipients(&self, api: &Client, q: &str) -> Result<Vec<Recipient>, Error> {
        let r = api.share_recipients(Some(q)).await?;
        let mut out = Vec::new();
        let one = |kind, x: &types::Recipient| Recipient {
            kind,
            id: x.id,
            name: x.name.clone(),
            sub: x.sub.clone().unwrap_or_default(),
        };
        out.extend(r.people.iter().map(|x| one(RecipientKind::User, x)));
        out.extend(r.groups.iter().map(|x| one(RecipientKind::Group, x)));
        out.extend(r.teams.iter().map(|x| one(RecipientKind::Team, x)));
        if let Some(e) = r.email.filter(|e| !e.is_empty()) {
            out.push(Recipient { kind: RecipientKind::Guest, id: 0, name: e, sub: String::new() });
        }
        if let Some(e) = r.remote.filter(|e| !e.is_empty()) {
            out.push(Recipient { kind: RecipientKind::Remote, id: 0, name: e, sub: String::new() });
        }
        Ok(out)
    }
}
