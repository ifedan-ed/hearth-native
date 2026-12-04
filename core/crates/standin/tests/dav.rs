//! The contacts and calendar sync as Android's adapters run it, end to
//! end against the stand-in: the app password from the app's session,
//! the first fill, an edit and a delete from the device, an edit made
//! elsewhere coming down, a conflict merged three ways, a delete Hearth
//! refuses, an expired token, a revoked app password; and the Apple
//! profile's one-time address.

use hearth_core::*;
use hearth_core_dav::client::{Client as DavClient, Condition, Credentials, Kind};
use std::collections::HashMap;
use std::process::{Child, Command};
use std::sync::{Arc, Mutex};

struct Standin(Child, String);
impl Drop for Standin {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn standin() -> Standin {
    // On a free port the stand-in takes itself, read from its first line:
    // a port chosen here and handed over raced with the other tests'.
    let mut child = Command::new(env!("CARGO_BIN_EXE_hearth-standin"))
        .args(["--listen", "127.0.0.1:0"])
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut err = std::io::BufReader::new(child.stderr.take().unwrap());
    let mut line = String::new();
    std::io::BufRead::read_line(&mut err, &mut line).unwrap();
    let listen = line.trim().rsplit(' ').next().unwrap().to_string();
    assert!(line.contains("listening on"), "the stand-in did not start: {line}");
    // Its later lines go on to the test's own output.
    std::thread::spawn(move || {
        let _ = std::io::copy(&mut err, &mut std::io::stderr());
    });
    Standin(child, format!("http://{listen}"))
}

#[derive(Default)]
struct Mem(Mutex<HashMap<String, String>>);
impl SecretStore for Mem {
    fn get(&self, k: String) -> Option<String> {
        self.0.lock().unwrap().get(&k).cloned()
    }
    fn set(&self, k: String, v: String) {
        self.0.lock().unwrap().insert(k, v);
    }
    fn delete(&self, k: String) {
        self.0.lock().unwrap().remove(&k);
    }
}

struct Quiet;
impl CoreObserver for Quiet {
    fn folder_changed(&self, _: String) {}
    fn signed_out(&self) {}
    fn wiped(&self) {}
    fn transfers_changed(&self) {}
    fn transfer_progress(&self, _: i64, _: i64, _: i64, _: i64) {}
    fn transfer_notice(&self, _: String) {}
}

async fn signed_in(origin: &str, dir: &std::path::Path) -> Arc<Hearth> {
    let config = CoreConfig {
        origin: origin.into(),
        data_dir: dir.display().to_string(),
        platform: "android".into(),
        build: 1,
        version: "0.1.0".into(),
        device_name: "Test phone".into(),
    };
    let h = Hearth::new(config, Arc::new(Mem::default()), Arc::new(Quiet)).unwrap();
    let SignInStep::SignedIn { .. } = h.sign_in("demo".into(), "demo".into()).await.unwrap() else { panic!() };
    h
}

fn contact(item: &DavItem) -> &DavContact {
    match item {
        DavItem::Contact { contact } => contact,
        other => panic!("not a contact: {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn contacts_and_events_both_ways() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let h = signed_in(&s.1, dir.path()).await;
    let acct = h.dav_account_create("Test phone".into()).await.unwrap();
    assert!(acct.dav_url.ends_with("/remote.php/dav/"));
    assert!(h.dav_account_exists(acct.id).await.unwrap());
    let sync = DavSync::new(DavConfig {
        data_dir: dir.path().display().to_string(),
        user_id: 1,
        dav_url: acct.dav_url.clone(),
        username: acct.username.clone(),
        password: acct.password.clone(),
        platform: "android".into(),
        build: 1,
    })
    .unwrap();
    // Another client of the same account (the web, a second phone).
    let other = DavClient::new(
        &Credentials {
            dav_url: acct.dav_url.clone(),
            username: acct.username.clone(),
            password: acct.password.clone(),
        },
        "test",
    )
    .unwrap();

    let cols = sync.collections().await.unwrap();
    let book = cols.iter().find(|c| c.address_book).cloned().unwrap();
    let personal = cols.iter().find(|c| c.href.ends_with("/personal/")).cloned().unwrap();
    let tasks_only = cols.iter().find(|c| c.href.ends_with("/tasks/")).cloned().unwrap();
    assert_eq!(personal.components, vec!["VEVENT", "VTODO"]);
    assert_eq!(tasks_only.components, vec!["VTODO"]);
    assert_eq!(personal.color, "#0082c9", "Apple's #RRGGBBAA comes as #rrggbb");

    // The first fill.
    let first = sync.sync(book.clone(), DavWant::Contacts, vec![]).await.unwrap();
    assert_eq!(first.changed.len(), 1);
    let ada = first.changed[0].clone();
    assert_eq!(contact(&ada.item).formatted_name, "Ada Lovelace");
    sync.confirm(first.id).unwrap();
    let events = sync.sync(personal.clone(), DavWant::Events, vec![]).await.unwrap();
    assert_eq!(events.changed.len(), 1, "the task in the same calendar is not an event");
    let DavItem::Events { events: ev } = &events.changed[0].item else { panic!() };
    assert_eq!(ev[0].start.local, "2026-12-01T09:00:00");
    assert_eq!(ev[0].start.zone, "Europe/London");
    assert_eq!(ev[0].alarms, vec![10]);
    sync.confirm(events.id).unwrap();

    // Nothing changed: no work (the ctag is unchanged).
    let cols = sync.collections().await.unwrap();
    let book = cols.iter().find(|c| c.address_book).cloned().unwrap();
    let again = sync.sync(book.clone(), DavWant::Contacts, vec![]).await.unwrap();
    assert!(again.changed.is_empty() && again.removed.is_empty());
    sync.confirm(again.id).unwrap();

    // A contact made on the phone, and an edit of Ada.
    let mut edited = contact(&ada.item).clone();
    edited.note = "First programmer".into();
    let grace = DavContact {
        uid: String::new(),
        formatted_name: "Grace Hopper".into(),
        name: DavName {
            family: "Hopper".into(),
            given: "Grace".into(),
            additional: String::new(),
            prefix: String::new(),
            suffix: String::new(),
        },
        nickname: String::new(),
        organization: String::new(),
        department: String::new(),
        title: String::new(),
        phones: vec![DavLabeled {
            types: vec!["cell".into()],
            label: String::new(),
            value: "+1 555 0100".into(),
            preferred: false,
        }],
        emails: vec![],
        urls: vec![],
        addresses: vec![],
        birthday: String::new(),
        note: String::new(),
        photo: vec![],
        categories: vec![],
    };
    let up = sync
        .sync(
            book.clone(),
            DavWant::Contacts,
            vec![
                DavLocalChange {
                    local_id: 1,
                    href: Some(ada.href.clone()),
                    etag: Some(ada.etag.clone()),
                    item: Some(DavItem::Contact { contact: edited }),
                },
                DavLocalChange { local_id: 2, href: None, etag: None, item: Some(DavItem::Contact { contact: grace }) },
            ],
        )
        .await
        .unwrap();
    assert_eq!(up.uploaded.len(), 2, "{up:?}");
    assert!(up.changed.is_empty(), "our own writes do not come back down: {:?}", up.changed);
    sync.confirm(up.id).unwrap();
    let grace_href = up.uploaded.iter().find(|u| u.local_id == 2).unwrap().href.clone();
    let on_hearth = other.get(&ada.href).await.unwrap().unwrap();
    assert!(on_hearth.data.contains("NOTE:First programmer"));
    assert!(on_hearth.data.contains("ORG:Analytical Engines"), "what the phone did not touch stays");
    let ada_etag = up.uploaded.iter().find(|u| u.local_id == 1).unwrap().etag.clone();

    // Hearth changes Ada's title while the phone changes her nickname:
    // the phone's write is refused, merged and sent again.
    let changed = on_hearth.data.replace("END:VCARD", "TITLE:Countess\r\nEND:VCARD");
    other.put(&ada.href, Kind::AddressBook, changed, &Condition::Version(ada_etag.clone())).await.unwrap();
    let mut nick = contact(&ada.item).clone();
    nick.note = "First programmer".into();
    nick.nickname = "Ada".into();
    let merged = sync
        .sync(
            book.clone(),
            DavWant::Contacts,
            vec![DavLocalChange {
                local_id: 1,
                href: Some(ada.href.clone()),
                etag: Some(ada_etag),
                item: Some(DavItem::Contact { contact: nick }),
            }],
        )
        .await
        .unwrap();
    let u = &merged.uploaded[0];
    assert!(u.merged);
    assert_eq!(contact(&u.item).title, "Countess");
    assert_eq!(contact(&u.item).nickname, "Ada");
    sync.confirm(merged.id).unwrap();
    let both = other.get(&ada.href).await.unwrap().unwrap();
    assert!(both.data.contains("TITLE:Countess") && both.data.contains("NICKNAME:Ada"));

    // Removed elsewhere comes down as removed; a delete from the phone
    // of something Hearth changed meanwhile is dropped and comes back.
    let g = other.get(&grace_href).await.unwrap().unwrap();
    other.delete(&grace_href, &g.etag).await.unwrap();
    let a = other.get(&ada.href).await.unwrap().unwrap();
    let a2 = a.data.replace("TITLE:Countess", "TITLE:Countess of Lovelace");
    other.put(&ada.href, Kind::AddressBook, a2, &Condition::Version(a.etag)).await.unwrap();
    let cols = sync.collections().await.unwrap();
    let book = cols.iter().find(|c| c.address_book).cloned().unwrap();
    let mixed = sync
        .sync(
            book.clone(),
            DavWant::Contacts,
            vec![DavLocalChange { local_id: 1, href: Some(ada.href.clone()), etag: Some(u.etag.clone()), item: None }],
        )
        .await
        .unwrap();
    assert_eq!(mixed.dropped, vec![1]);
    assert_eq!(mixed.removed, vec![grace_href.clone()]);
    assert_eq!(contact(&mixed.changed[0].item).title, "Countess of Lovelace");
    sync.confirm(mixed.id).unwrap();

    // An event made on the phone goes up; deleted on the phone, it goes.
    let new_event = DavEvent {
        uid: String::new(),
        recurrence_id: None,
        summary: "Dentist".into(),
        location: String::new(),
        description: String::new(),
        start: DavWhen { local: "2026-12-03T14:00:00".into(), zone: "Europe/London".into(), zone_offset_s: None },
        end: Some(DavWhen { local: "2026-12-03T14:30:00".into(), zone: "Europe/London".into(), zone_offset_s: None }),
        duration: String::new(),
        rrule: String::new(),
        exdates: vec![],
        rdates: vec![],
        status: String::new(),
        transparent: false,
        alarms: vec![30],
        organizer: String::new(),
        attendees: vec![],
        url: String::new(),
    };
    let made = sync
        .sync(
            personal.clone(),
            DavWant::Events,
            vec![DavLocalChange {
                local_id: 9,
                href: None,
                etag: None,
                item: Some(DavItem::Events { events: vec![new_event] }),
            }],
        )
        .await
        .unwrap();
    sync.confirm(made.id).unwrap();
    let ev_href = made.uploaded[0].href.clone();
    assert!(other.get(&ev_href).await.unwrap().unwrap().data.contains("TRIGGER:-PT30M"));
    let gone = sync
        .sync(
            personal.clone(),
            DavWant::Events,
            vec![DavLocalChange {
                local_id: 9,
                href: Some(ev_href.clone()),
                etag: Some(made.uploaded[0].etag.clone()),
                item: None,
            }],
        )
        .await
        .unwrap();
    assert_eq!(gone.deleted, vec![9]);
    sync.confirm(gone.id).unwrap();
    assert!(other.get(&ev_href).await.unwrap().is_none());

    // An expired token (the stand-in started again from its fixtures):
    // the whole collection is listed and compared with what is known.
    Command::new("curl").args(["-s", "-X", "POST", &format!("{}/standin/reset", s.1)]).output().unwrap();
    let cols = sync.collections().await.unwrap();
    let book = cols.iter().find(|c| c.address_book).cloned().unwrap();
    let fresh = sync.sync(book, DavWant::Contacts, vec![]).await.unwrap();
    assert_eq!(fresh.changed.len(), 1);
    assert_eq!(contact(&fresh.changed[0].item).title, "", "the fixture's Ada again");
    sync.confirm(fresh.id).unwrap();

    // Revoked: the sync is told it is signed out.
    h.dav_account_revoke(acct.id).await.unwrap();
    assert!(!h.dav_account_exists(acct.id).await.unwrap());
    assert!(matches!(sync.collections().await, Err(CoreError::SignedOut)));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_apple_profile_downloads_once() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let h = signed_in(&s.1, dir.path()).await;
    let p = h.dav_profile("Test phone".into(), vec![]).await.unwrap();
    let fetch = |url: String| async move {
        let out = Command::new("curl")
            .args(["-s", "-o", "-", "-w", "\n%{http_code} %{content_type}", &url])
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).to_string()
    };
    let body = fetch(p.url.clone()).await;
    assert!(body.contains("com.apple.carddav.account") && body.contains("com.apple.caldav.account"), "{body}");
    assert!(body.ends_with("200 application/x-apple-aspen-config"));
    assert!(fetch(p.url).await.ends_with("404 application/json"), "one use");
    // Downloaded is not installed: the password is unused until the
    // device's Contacts or Calendar signs in with it.
    assert_eq!(h.dav_account_state(p.id).await.unwrap(), DavAccountState::Unused);
    let secret = body.split("Password</key><string>").nth(1).and_then(|r| r.split('<').next()).unwrap();
    let dav = format!("{}/remote.php/dav/principals/users/demo/", s.1);
    let used = Command::new("curl")
        .args(["-s", "-o", "/dev/null", "-w", "%{http_code}", "-X", "PROPFIND", "-H", "Depth: 0", "-u"])
        .arg(format!("demo:{secret}"))
        .arg(&dav)
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&used.stdout), "207");
    assert_eq!(h.dav_account_state(p.id).await.unwrap(), DavAccountState::Used);
    h.dav_account_revoke(p.id).await.unwrap();
    assert_eq!(h.dav_account_state(p.id).await.unwrap(), DavAccountState::Gone);
}

#[tokio::test(flavor = "multi_thread")]
async fn tasks_from_every_list_and_events_apart() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let h = signed_in(&s.1, dir.path()).await;
    let acct = h.dav_account_create("Test phone".into()).await.unwrap();
    let sync = DavSync::new(DavConfig {
        data_dir: dir.path().display().to_string(),
        user_id: 1,
        dav_url: acct.dav_url,
        username: acct.username,
        password: acct.password,
        platform: "android".into(),
        build: 1,
    })
    .unwrap();
    let cols = sync.collections().await.unwrap();
    let mut titles = Vec::new();
    // As the platform runs them: the calendar adapter first, then tasks.
    for want in [DavWant::Events, DavWant::Tasks] {
        for c in cols.iter().filter(|c| !c.address_book) {
            let out = sync.sync(c.clone(), want, vec![]).await.unwrap();
            for r in &out.changed {
                match &r.item {
                    DavItem::Task { task } => titles.push(task.summary.clone()),
                    DavItem::Events { events } => titles.push(events[0].summary.clone()),
                    DavItem::Contact { .. } => unreachable!(),
                }
            }
            sync.confirm(out.id).unwrap();
        }
    }
    titles.sort();
    assert_eq!(titles, vec!["Buy stamps", "Planning", "Renew passport"]);
}

/// The account's Hearth Mail mailbox is offered (its own, chosen), goes
/// into the profile as an Exchange account when chosen, and a mailbox not
/// offered is refused.
#[tokio::test(flavor = "multi_thread")]
async fn the_apple_profile_carries_chosen_mailboxes() {
    let s = standin();
    let dir = tempfile::tempdir().unwrap();
    let h = signed_in(&s.1, dir.path()).await;
    let offered = h.dav_profile_mailboxes().await.unwrap();
    assert_eq!(offered.len(), 1);
    assert!(offered[0].chosen && offered[0].address == "demo@mail.standin", "{:?}", offered[0].address);
    let p = h.dav_profile("Test phone".into(), vec![offered[0].id]).await.unwrap();
    let out = Command::new("curl").args(["-s", &p.url]).output().unwrap();
    let body = String::from_utf8_lossy(&out.stdout);
    assert!(body.contains("com.apple.eas.account") && body.contains("<string>demo@mail.standin</string>"), "{body}");
    let without = h.dav_profile("Test phone".into(), vec![]).await.unwrap();
    let out = Command::new("curl").args(["-s", &without.url]).output().unwrap();
    assert!(!String::from_utf8_lossy(&out.stdout).contains("com.apple.eas.account"));
    assert!(matches!(
        h.dav_profile("Test phone".into(), vec![offered[0].id + 1]).await,
        Err(CoreError::Refused { status: 422, .. })
    ));
}
