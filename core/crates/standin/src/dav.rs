//! Contacts, calendars and tasks as Hearth serves them to the system
//! accounts, for the apps' tests: the app-session operations that make
//! and revoke a device's app password (and the Apple configuration
//! profile), and a small CardDAV and CalDAV tree in Hearth's addresses
//! (`/remote.php/dav/`), with ETags, conditions, sync tokens and
//! multiget. Only what the core's client and Apple's accounts send is
//! answered; requests are read by plain text search, which is enough
//! for a stand-in that only ever meets those clients.
//!
//! Fixed data for `demo`: the address book `contacts` (Ada Lovelace),
//! the calendar `personal` (VEVENT and VTODO: the event "Planning" on
//! 2026-12-01 09:00 Europe/London and the task "Buy stamps") and the task
//! list `tasks` (VTODO only: "Renew passport"); and Hearth's Tasks API
//! over the same VTODO resources, for the app's Tasks screen.

use super::{Answer, json_answer};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use tiny_http::{Header, Method, Response};

/// The DAV tree's root.
const ROOT: &str = "/remote.php/dav";

/// One collection.
struct Col {
    href: String,
    book: bool,
    name: String,
    color: String,
    comps: &'static [&'static str],
}

/// One resource.
#[derive(Clone)]
struct Res {
    etag: String,
    data: String,
}

/// The DAV side's state.
pub(crate) struct Dav {
    /// App passwords: id to (user, secret).
    passwords: BTreeMap<i64, (String, String)>,
    next_id: i64,
    /// One-time profile tokens: token to app password id.
    profiles: HashMap<String, i64>,
    /// The app passwords a DAV client has signed in with (Hearth's
    /// lastUsedAt), so the apps can tell a profile installed from one only
    /// downloaded.
    used: BTreeSet<i64>,
    cols: Vec<Col>,
    /// Resources by href.
    items: BTreeMap<String, Res>,
    /// The change log: (number, href); a sync token is a number.
    log: Vec<(u64, String)>,
    seq: u64,
}

impl Default for Dav {
    fn default() -> Self {
        Dav::fixed()
    }
}

impl Dav {
    /// The fixed tree (the app passwords survive a reset of the data).
    pub(crate) fn fixed() -> Dav {
        let home_b = format!("{ROOT}/addressbooks/users/demo/");
        let home_c = format!("{ROOT}/calendars/demo/");
        let mut d = Dav {
            passwords: BTreeMap::new(),
            next_id: 1,
            profiles: HashMap::new(),
            used: BTreeSet::new(),
            cols: vec![
                Col {
                    href: format!("{home_b}contacts/"),
                    book: true,
                    name: "Contacts".into(),
                    color: String::new(),
                    comps: &[],
                },
                Col {
                    href: format!("{home_c}personal/"),
                    book: false,
                    name: "Personal".into(),
                    color: "#0082c9".into(),
                    comps: &["VEVENT", "VTODO"],
                },
                Col {
                    href: format!("{home_c}tasks/"),
                    book: false,
                    name: "Tasks".into(),
                    color: "#c98100".into(),
                    comps: &["VTODO"],
                },
            ],
            items: BTreeMap::new(),
            log: Vec::new(),
            seq: 0,
        };
        d.store(&format!("{home_b}contacts/ada.vcf"), ADA.into());
        d.store(&format!("{home_c}personal/planning.ics"), PLANNING.into());
        d.store(&format!("{home_c}personal/stamps.ics"), STAMPS.into());
        d.store(&format!("{home_c}tasks/passport.ics"), PASSPORT.into());
        d
    }

    /// Puts the data back as it started, keeping the app passwords.
    pub(crate) fn reset(&mut self) {
        let keep = std::mem::take(&mut self.passwords);
        let used = std::mem::take(&mut self.used);
        let next = self.next_id;
        *self = Dav::fixed();
        self.passwords = keep;
        self.used = used;
        self.next_id = next;
    }

    fn store(&mut self, href: &str, data: String) -> String {
        self.seq += 1;
        let etag = format!("\"e{}\"", self.seq);
        self.items.insert(href.into(), Res { etag: etag.clone(), data });
        self.log.push((self.seq, href.into()));
        etag
    }

    fn remove(&mut self, href: &str) {
        self.items.remove(href);
        self.seq += 1;
        self.log.push((self.seq, href.into()));
    }

    /// The app-session operations; none if the path is not one of them.
    pub(crate) fn api(
        &mut self,
        m: &Method,
        url: &url::Url,
        host: &str,
        user: Option<&str>,
        body: &Value,
    ) -> Option<Answer> {
        let path = url.path();
        if path.starts_with("/api/v1/tasks") {
            let Some(user) = user else {
                return Some(json_answer(401, &json!({"status": 401, "code": "unauthorized", "message": "Sign in"})));
            };
            return Some(self.tasks_api(m, url, user, body));
        }
        if !path.starts_with("/api/v1/native/dav-") {
            return None;
        }
        if let (Method::Get, Some(token)) = (m, path.strip_prefix("/api/v1/native/dav-profile/")) {
            return Some(self.profile(token, host));
        }
        let Some(user) = user else {
            return Some(json_answer(401, &json!({"status": 401, "code": "unauthorized", "message": "Sign in"})));
        };
        let device = body["device"].as_str().unwrap_or("device");
        Some(match (m, path) {
            (Method::Post, "/api/v1/native/dav-accounts") => {
                let (id, secret) = self.make_password(user, device);
                json_answer(
                    201,
                    &json!({"id": id, "loginName": user, "password": secret, "davUrl": format!("http://{host}{ROOT}/")}),
                )
            }
            (Method::Post, "/api/v1/native/dav-profile") => {
                let (id, _) = self.make_password(user, device);
                let token = format!("pt-{id}");
                self.profiles.insert(token.clone(), id);
                json_answer(
                    201,
                    &json!({"id": id, "url": format!("http://{host}/api/v1/native/dav-profile/{token}"), "expiresIn": 600}),
                )
            }
            (m, p) => match p.strip_prefix("/api/v1/native/dav-accounts/").and_then(|i| i.parse::<i64>().ok()) {
                Some(id) if self.passwords.get(&id).is_some_and(|(u, _)| u == user) => {
                    if *m == Method::Delete {
                        self.passwords.remove(&id);
                        self.used.remove(&id);
                        json_answer(204, &Value::Null)
                    } else {
                        let last_used = self.used.contains(&id).then_some("2026-11-29T10:05:00Z");
                        json_answer(
                            200,
                            &json!({"id": id, "name": format!("Contacts and calendars ({device})"),
                            "createdAt": "2026-11-29T10:00:00Z", "lastUsedAt": last_used}),
                        )
                    }
                }
                _ => json_answer(404, &json!({"status": 404, "code": "not_found", "message": "Not here"})),
            },
        })
    }

    fn make_password(&mut self, user: &str, _device: &str) -> (i64, String) {
        let id = self.next_id;
        self.next_id += 1;
        let secret = format!("app-pw-{id}");
        self.passwords.insert(id, (user.to_string(), secret.clone()));
        (id, secret)
    }

    /// Hearth's Tasks API over the same VTODO resources the DAV tree
    /// serves, so an edit on the Tasks screen shows over CalDAV and back.
    /// The list ids are the collections' places (1 the address book).
    fn tasks_api(&mut self, m: &Method, url: &url::Url, user: &str, body: &Value) -> Answer {
        let path = url.path().trim_start_matches("/api/v1/tasks");
        let task_cols: Vec<(i64, String)> = self
            .cols
            .iter()
            .enumerate()
            .filter(|(_, c)| c.comps.contains(&"VTODO"))
            .map(|(i, c)| (i as i64 + 1, c.href.clone()))
            .collect();
        let href_of =
            |list: i64, uri: &str| task_cols.iter().find(|(id, _)| *id == list).map(|(_, h)| format!("{h}{uri}"));
        let not_found = || json_answer(404, &json!({"status": 404, "code": "not_found", "message": "Not here"}));
        let stale =
            || json_answer(412, &json!({"status": 412, "code": "precondition_failed", "message": "Changed meanwhile"}));
        match (m, path) {
            (Method::Get, "/lists") => {
                let lists: Vec<Value> = task_cols
                    .iter()
                    .map(|(id, href)| {
                        let c = self.cols.iter().find(|c| &c.href == href).expect("listed");
                        json!({"id": id, "ownerId": 1, "owner": user, "kind": "calendar", "uri": href.trim_end_matches('/').rsplit('/').next(),
                            "name": c.name, "description": "", "color": c.color, "order": id, "timeZone": "", "components": c.comps,
                            "syncToken": self.ctag(c), "writable": true, "owned": true, "hidden": false, "published": false,
                            "updatedAt": "2026-11-29T10:00:00Z"})
                    })
                    .collect();
                json_answer(200, &json!({ "lists": lists }))
            }
            (Method::Get, "") => {
                let wanted: Vec<i64> = url
                    .query_pairs()
                    .find(|(k, _)| k == "lists")
                    .map(|(_, v)| v.split(',').filter_map(|x| x.parse().ok()).collect())
                    .unwrap_or_default();
                let mut out = Vec::new();
                for (id, href) in &task_cols {
                    if !wanted.is_empty() && !wanted.contains(id) {
                        continue;
                    }
                    for (h, r) in self.items.range(href.clone()..).take_while(|(h, _)| h.starts_with(href.as_str())) {
                        if let Some(t) = task_json(*id, &h[href.len()..], r) {
                            out.push(t);
                        }
                    }
                }
                json_answer(200, &json!({ "tasks": out }))
            }
            (Method::Post, "") => {
                let list = body["list"].as_i64().unwrap_or(0);
                self.seq += 1;
                let uri = format!("t{}.ics", self.seq);
                let Some(href) = href_of(list, &uri) else { return not_found() };
                let t = &body["task"];
                let data = vtodo(&uri, t["summary"].as_str().unwrap_or(""), "", t["due"].as_str().unwrap_or(""), false);
                self.store(&href, data);
                let r = self.items[&href].clone();
                json_answer(201, &task_json(list, &uri, &r).expect("made"))
            }
            (m, rest) => {
                let mut parts = rest.trim_start_matches('/').split('/');
                let (Some(list), Some(uri)) = (parts.next().and_then(|l| l.parse::<i64>().ok()), parts.next()) else {
                    return not_found();
                };
                let complete = parts.next() == Some("complete");
                let Some(href) = href_of(list, uri) else { return not_found() };
                let Some(r) = self.items.get(&href).cloned() else { return not_found() };
                let etag = if *m == Method::Delete {
                    url.query_pairs().find(|(k, _)| k == "etag").map(|(_, v)| v.into_owned())
                } else {
                    body["etag"].as_str().map(str::to_string)
                };
                if etag.as_ref().is_some_and(|e| !e.is_empty() && *e != r.etag) {
                    return stale();
                }
                let cur = task_json(list, uri, &r).expect("a task");
                match m {
                    Method::Delete => {
                        self.remove(&href);
                        json_answer(204, &Value::Null)
                    }
                    Method::Post if complete => {
                        let done = body["done"].as_bool().unwrap_or(false);
                        let data = vtodo(
                            uri,
                            cur["summary"].as_str().unwrap_or(""),
                            cur["description"].as_str().unwrap_or(""),
                            cur["due"].as_str().unwrap_or(""),
                            done,
                        );
                        self.store(&href, data);
                        let r = self.items[&href].clone();
                        json_answer(200, &json!({"tasks": [task_json(list, uri, &r)]}))
                    }
                    Method::Patch => {
                        let t = &body["task"];
                        let pick = |k: &str| {
                            t[k].as_str()
                                .map(str::to_string)
                                .unwrap_or_else(|| cur[k].as_str().unwrap_or("").to_string())
                        };
                        let data = vtodo(
                            uri,
                            &pick("summary"),
                            &pick("description"),
                            &pick("due"),
                            cur["status"] == "COMPLETED",
                        );
                        self.store(&href, data);
                        let r = self.items[&href].clone();
                        json_answer(200, &task_json(list, uri, &r).expect("a task"))
                    }
                    _ => not_found(),
                }
            }
        }
    }

    /// The configuration profile behind a one-time token, as Hearth's.
    fn profile(&mut self, token: &str, host: &str) -> Answer {
        let Some((user, secret)) = self.profiles.remove(token).and_then(|id| self.passwords.get(&id).cloned()) else {
            return json_answer(404, &json!({"status": 404, "code": "not_found", "message": "Not here"}));
        };
        let (hostname, port) = host.split_once(':').unwrap_or((host, "80"));
        let principal = format!("{ROOT}/principals/users/{user}/");
        let payload = |kind: &str, uuid: &str| {
            format!(
                "<dict><key>{kind}AccountDescription</key><string>Hearth</string><key>{kind}HostName</key><string>{hostname}</string><key>{kind}Port</key><integer>{port}</integer><key>{kind}PrincipalURL</key><string>{principal}</string><key>{kind}UseSSL</key><false/><key>{kind}Username</key><string>{user}</string><key>{kind}Password</key><string>{secret}</string><key>PayloadDisplayName</key><string>Hearth</string><key>PayloadIdentifier</key><string>standin.dav.{user}.{lower}</string><key>PayloadType</key><string>com.apple.{lower}.account</string><key>PayloadUUID</key><string>{uuid}</string><key>PayloadVersion</key><integer>1</integer></dict>",
                lower = kind.to_ascii_lowercase()
            )
        };
        let body = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict><key>PayloadContent</key><array>{}{}</array><key>PayloadDisplayName</key><string>Hearth</string><key>PayloadIdentifier</key><string>standin.dav.{user}</string><key>PayloadRemovalDisallowed</key><false/><key>PayloadType</key><string>Configuration</string><key>PayloadUUID</key><string>6f1a2b3c-0000-4000-8000-000000000001</string><key>PayloadVersion</key><integer>1</integer></dict></plist>\n",
            payload("CardDAV", "6f1a2b3c-0000-4000-8000-000000000002"),
            payload("CalDAV", "6f1a2b3c-0000-4000-8000-000000000003"),
        );
        Response::from_string(body)
            .with_header(Header::from_bytes("Content-Type", "application/x-apple-aspen-config").unwrap())
            .with_header(
                Header::from_bytes("Content-Disposition", "attachment; filename=\"Hearth.mobileconfig\"").unwrap(),
            )
            .boxed()
    }

    /// A DAV request; none if the path is not under the tree.
    pub(crate) fn route(&mut self, m: &Method, path: &str, headers: &[(String, String)], body: &str) -> Option<Answer> {
        let path = percent_decode(path);
        if path == "/.well-known/carddav" || path == "/.well-known/caldav" {
            return Some(
                Response::from_string("")
                    .with_status_code(301)
                    .with_header(Header::from_bytes("Location", format!("{ROOT}/")).unwrap())
                    .boxed(),
            );
        }
        if !path.starts_with(ROOT) {
            return None;
        }
        let header = |n: &str| headers.iter().find(|(k, _)| k == n).map(|(_, v)| v.as_str());
        let Some(user) = header("authorization").and_then(|a| self.basic_user(a)) else {
            return Some(
                Response::from_string("")
                    .with_status_code(401)
                    .with_header(Header::from_bytes("WWW-Authenticate", "Basic realm=\"Hearth\"").unwrap())
                    .boxed(),
            );
        };
        let depth = header("depth").unwrap_or("0");
        Some(match m.as_str() {
            "OPTIONS" => Response::from_string("")
                .with_header(Header::from_bytes("DAV", "1, 3, access-control, calendar-access, addressbook").unwrap())
                .boxed(),
            "PROPFIND" => self.propfind(&path, &user, depth),
            "REPORT" => self.report(&path, body),
            "GET" => match self.items.get(&path) {
                Some(r) => Response::from_string(r.data.clone())
                    .with_header(Header::from_bytes("ETag", r.etag.clone()).unwrap())
                    .with_header(Header::from_bytes("Content-Type", content_type(&path)).unwrap())
                    .boxed(),
                None => status(404),
            },
            "PUT" => {
                let have = self.items.get(&path).map(|r| r.etag.clone());
                let ok = match (header("if-none-match"), header("if-match"), &have) {
                    (Some("*"), _, Some(_)) => false,
                    (_, Some(want), Some(e)) => want == e,
                    (_, Some(_), None) => false,
                    _ => true,
                };
                if !ok {
                    return Some(status(412));
                }
                if self.col_of(&path).is_none() {
                    return Some(status(409));
                }
                let etag = self.store(&path, body.to_string());
                Response::from_string("")
                    .with_status_code(if have.is_some() { 204 } else { 201 })
                    .with_header(Header::from_bytes("ETag", etag).unwrap())
                    .boxed()
            }
            "DELETE" => match (self.items.get(&path).map(|r| r.etag.clone()), header("if-match")) {
                (None, _) => status(404),
                (Some(e), Some(want)) if want != e => status(412),
                _ => {
                    self.remove(&path);
                    status(204)
                }
            },
            _ => status(405),
        })
    }

    /// The user of a Basic authorisation with a working app password;
    /// the password is marked used, as Hearth's lastUsedAt.
    fn basic_user(&mut self, auth: &str) -> Option<String> {
        let raw = auth.strip_prefix("Basic ")?;
        let decoded = decode_b64(raw.trim())?;
        let (u, p) = decoded.split_once(':')?;
        let (id, (user, _)) = self.passwords.iter().find(|(_, (pu, ps))| pu == u && ps == p)?;
        self.used.insert(*id);
        Some(user.clone())
    }

    fn col_of(&self, href: &str) -> Option<&Col> {
        self.cols.iter().find(|c| href.starts_with(&c.href) && href.len() > c.href.len())
    }

    fn propfind(&self, path: &str, user: &str, depth: &str) -> Answer {
        let principal = format!("{ROOT}/principals/users/{user}/");
        let mut out = String::new();
        if path == ROOT || path == format!("{ROOT}/") {
            out.push_str(&response(
                &format!("{ROOT}/"),
                &format!("<d:current-user-principal><d:href>{principal}</d:href></d:current-user-principal><d:resourcetype><d:collection/></d:resourcetype>"),
            ));
        } else if path == principal {
            out.push_str(&response(
                &principal,
                &format!(
                    "<d:current-user-principal><d:href>{principal}</d:href></d:current-user-principal><d:principal-URL><d:href>{principal}</d:href></d:principal-URL><d:displayname>Demo Person</d:displayname><d:resourcetype><d:principal/></d:resourcetype><card:addressbook-home-set><d:href>{ROOT}/addressbooks/users/{user}/</d:href></card:addressbook-home-set><cal:calendar-home-set><d:href>{ROOT}/calendars/{user}/</d:href></cal:calendar-home-set><cal:calendar-user-address-set><d:href>mailto:demo@example.org</d:href></cal:calendar-user-address-set>"
                ),
            ));
        } else if let Some(home) = [format!("{ROOT}/addressbooks/users/{user}/"), format!("{ROOT}/calendars/{user}/")]
            .into_iter()
            .find(|h| h == path)
        {
            out.push_str(&response(&home, "<d:resourcetype><d:collection/></d:resourcetype>"));
            if depth != "0" {
                for c in self.cols.iter().filter(|c| c.href.starts_with(&home)) {
                    out.push_str(&response(&c.href, &self.col_props(c)));
                }
            }
        } else if let Some(c) = self.cols.iter().find(|c| c.href == path) {
            out.push_str(&response(&c.href, &self.col_props(c)));
            if depth != "0" {
                for (h, r) in self.items.range(c.href.clone()..).take_while(|(h, _)| h.starts_with(&c.href)) {
                    out.push_str(&response(h, &format!("<d:getetag>{}</d:getetag><d:resourcetype/>", esc(&r.etag))));
                }
            }
        } else if let Some(r) = self.items.get(path) {
            out.push_str(&response(path, &format!("<d:getetag>{}</d:getetag>", esc(&r.etag))));
        } else {
            return status(404);
        }
        multistatus(&out)
    }

    fn col_props(&self, c: &Col) -> String {
        let ctag = self.ctag(c);
        let kind = if c.book {
            "<d:collection/><card:addressbook/>".to_string()
        } else {
            "<d:collection/><cal:calendar/>".to_string()
        };
        let comps: String = c.comps.iter().map(|k| format!("<cal:comp name=\"{k}\"/>")).collect();
        let mut p = format!(
            "<d:resourcetype>{kind}</d:resourcetype><d:displayname>{}</d:displayname><cs:getctag>{ctag}</cs:getctag><d:sync-token>{ROOT}/sync/{ctag}</d:sync-token><d:current-user-privilege-set><d:privilege><d:read/></d:privilege><d:privilege><d:write/></d:privilege></d:current-user-privilege-set>",
            esc(&c.name)
        );
        if !c.book {
            p.push_str(&format!(
                "<cal:supported-calendar-component-set>{comps}</cal:supported-calendar-component-set><x1:calendar-color>{}FF</x1:calendar-color>",
                c.color
            ));
        }
        p
    }

    /// A collection's last change number.
    fn ctag(&self, c: &Col) -> u64 {
        self.log.iter().rev().find(|(_, h)| h.starts_with(&c.href)).map(|(n, _)| *n).unwrap_or(0)
    }

    fn report(&self, path: &str, body: &str) -> Answer {
        let Some(c) = self.cols.iter().find(|c| c.href == path) else { return status(404) };
        if body.contains("sync-collection") {
            let token = between(body, "sync-token>", "</").unwrap_or_default();
            let since = if token.is_empty() {
                0
            } else {
                match token.rsplit('/').next().and_then(|n| n.parse::<u64>().ok()) {
                    Some(n) if n <= self.seq => n,
                    _ => {
                        return Response::from_string(
                            "<?xml version=\"1.0\"?><d:error xmlns:d=\"DAV:\"><d:valid-sync-token/></d:error>",
                        )
                        .with_status_code(403)
                        .boxed();
                    }
                }
            };
            let mut seen = std::collections::BTreeSet::new();
            let mut out = String::new();
            for (_, h) in self.log.iter().filter(|(n, h)| *n > since && h.starts_with(&c.href)) {
                if !seen.insert(h.clone()) {
                    continue;
                }
                match self.items.get(h) {
                    Some(r) => out.push_str(&response(h, &format!("<d:getetag>{}</d:getetag>", esc(&r.etag)))),
                    None if since > 0 => out.push_str(&format!(
                        "<d:response><d:href>{}</d:href><d:status>HTTP/1.1 404 Not Found</d:status></d:response>",
                        esc(h)
                    )),
                    None => {}
                }
            }
            out.push_str(&format!("<d:sync-token>{ROOT}/sync/{}</d:sync-token>", self.ctag(c).max(since)));
            return multistatus(&out);
        }
        // addressbook-multiget and calendar-multiget.
        let data = if c.book { "card:address-data" } else { "cal:calendar-data" };
        let mut out = String::new();
        for h in all_between(body, "href>", "</").into_iter().map(|h| percent_decode(&h)) {
            match self.items.get(&h) {
                Some(r) => out.push_str(&response(
                    &h,
                    &format!("<d:getetag>{}</d:getetag><{data}>{}</{data}>", esc(&r.etag), esc(&r.data)),
                )),
                None => out.push_str(&format!(
                    "<d:response><d:href>{}</d:href><d:status>HTTP/1.1 404 Not Found</d:status></d:response>",
                    esc(&h)
                )),
            }
        }
        multistatus(&out)
    }
}

/// A VTODO resource's fields as Hearth's Tasks API answers them.
fn task_json(list: i64, uri: &str, r: &Res) -> Option<Value> {
    if !r.data.contains("BEGIN:VTODO") {
        return None;
    }
    let field = |name: &str| {
        r.data.lines().find_map(|l| {
            let (head, v) = l.split_once(':')?;
            (head.split(';').next() == Some(name)).then(|| v.trim().to_string())
        })
    };
    let due = field("DUE").map(|d| format!("{}-{}-{}", &d[0..4], &d[4..6], &d[6..8])).unwrap_or_default();
    Some(json!({
        "list": list, "uri": uri, "etag": r.etag, "uid": field("UID").unwrap_or_default(),
        "summary": field("SUMMARY").unwrap_or_default(), "description": field("DESCRIPTION").unwrap_or_default(),
        "due": due, "priority": field("PRIORITY").and_then(|p| p.parse::<i64>().ok()).unwrap_or(0), "percent": 0,
        "status": field("STATUS").unwrap_or_else(|| "NEEDS-ACTION".into()), "categories": []
    }))
}

/// A VTODO resource (the stand-in writes its fields plainly).
fn vtodo(uri: &str, summary: &str, description: &str, due: &str, done: bool) -> String {
    let uid = uri.trim_end_matches(".ics");
    let mut s = format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Hearth//EN\r\nBEGIN:VTODO\r\nUID:{uid}\r\nDTSTAMP:20261129T100000Z\r\nSUMMARY:{summary}\r\n"
    );
    if !description.is_empty() {
        s.push_str(&format!("DESCRIPTION:{description}\r\n"));
    }
    if due.len() >= 10 {
        s.push_str(&format!("DUE;VALUE=DATE:{}\r\n", due[..10].replace('-', "")));
    }
    s.push_str(if done { "STATUS:COMPLETED\r\nCOMPLETED:20261129T100000Z\r\n" } else { "STATUS:NEEDS-ACTION\r\n" });
    s.push_str("END:VTODO\r\nEND:VCALENDAR\r\n");
    s
}

fn response(href: &str, props: &str) -> String {
    format!(
        "<d:response><d:href>{}</d:href><d:propstat><d:prop>{props}</d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>",
        esc(href)
    )
}

fn multistatus(inner: &str) -> Answer {
    let body = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?><d:multistatus xmlns:d=\"DAV:\" xmlns:cal=\"urn:ietf:params:xml:ns:caldav\" xmlns:card=\"urn:ietf:params:xml:ns:carddav\" xmlns:cs=\"http://calendarserver.org/ns/\" xmlns:x1=\"http://apple.com/ns/ical/\">{inner}</d:multistatus>"
    );
    Response::from_string(body)
        .with_status_code(207)
        .with_header(Header::from_bytes("Content-Type", "application/xml; charset=utf-8").unwrap())
        .boxed()
}

fn status(code: u16) -> Answer {
    Response::from_string("").with_status_code(code).boxed()
}

fn content_type(path: &str) -> &'static str {
    if path.ends_with(".vcf") { "text/vcard; charset=utf-8" } else { "text/calendar; charset=utf-8" }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn between(s: &str, start: &str, end: &str) -> Option<String> {
    let a = s.find(start)? + start.len();
    let b = s[a..].find(end)? + a;
    Some(s[a..b].trim().to_string())
}

fn all_between(s: &str, start: &str, end: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(a) = rest.find(start) {
        let from = &rest[a + start.len()..];
        let Some(b) = from.find(end) else { break };
        out.push(from[..b].trim().to_string());
        rest = &from[b..];
    }
    out
}

/// `%20` and the like as the bytes they stand for.
fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%' && i + 2 < b.len())
            .then(|| std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()))
            .flatten();
        match hex {
            Some(v) => {
                out.push(v);
                i += 3;
            }
            None => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn decode_b64(s: &str) -> Option<String> {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut bits = 0u32;
    let mut n = 0;
    let mut out = Vec::new();
    for c in s.bytes().filter(|c| *c != b'=') {
        let v = A.iter().position(|x| *x == c)? as u32;
        bits = (bits << 6) | v;
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push((bits >> n) as u8);
            bits &= (1 << n) - 1;
        }
    }
    String::from_utf8(out).ok()
}

const ADA: &str = "BEGIN:VCARD\r\nVERSION:3.0\r\nUID:ada\r\nFN:Ada Lovelace\r\nN:Lovelace;Ada;;;\r\nORG:Analytical Engines\r\nTEL;TYPE=CELL:+44 20 7946 0000\r\nEMAIL;TYPE=INTERNET,HOME:ada@example.org\r\nEND:VCARD\r\n";
const PLANNING: &str = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Hearth//EN\r\nBEGIN:VEVENT\r\nUID:planning\r\nDTSTAMP:20261129T100000Z\r\nDTSTART;TZID=Europe/London:20261201T090000\r\nDTEND;TZID=Europe/London:20261201T100000\r\nSUMMARY:Planning\r\nLOCATION:Room 1\r\nBEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER:-PT10M\r\nEND:VALARM\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
const STAMPS: &str = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Hearth//EN\r\nBEGIN:VTODO\r\nUID:stamps\r\nDTSTAMP:20261129T100000Z\r\nSUMMARY:Buy stamps\r\nDUE;VALUE=DATE:20261202\r\nSTATUS:NEEDS-ACTION\r\nEND:VTODO\r\nEND:VCALENDAR\r\n";
const PASSPORT: &str = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Hearth//EN\r\nBEGIN:VTODO\r\nUID:passport\r\nDTSTAMP:20261129T100000Z\r\nSUMMARY:Renew passport\r\nPRIORITY:1\r\nSTATUS:NEEDS-ACTION\r\nEND:VTODO\r\nEND:VCALENDAR\r\n";
