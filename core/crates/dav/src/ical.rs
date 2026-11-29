//! Events and tasks as the system calendar and a task list hold them,
//! read from and written into an iCalendar resource (one VCALENDAR: a
//! series' master, its changed occurrences, the VTIMEZONEs they use).
//!
//! As vcard.rs does for contacts: [`EventSet::apply`] writes back only
//! what differs from the resource (a VTIMEZONE, an X- property, an
//! attachment, an absolute alarm stay as Hearth sent them), and the
//! `merge` functions are the three-way merge of a conflict.
//!
//! Times stay in the resource's own terms ([`When`]): the wall time and
//! its zone. The platform turns them into instants with its own zone
//! database (java.time, Foundation), which the core does not carry.

use crate::vobject::{Component, Property, escape, join_escaped, split_unescaped};

/// A time or a day as a resource gives it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct When {
    /// `2026-11-30` for a day; `2026-11-30T09:00:00` for a time.
    pub local: String,
    /// The zone: an IANA name (`Europe/London`) or the resource's own
    /// TZID; `UTC` for a time in UTC; empty for a day or a floating time.
    pub zone: String,
    /// The offset (seconds east of UTC, standard time) the resource's
    /// VTIMEZONE gives `zone`, when it has one. The platform uses it only
    /// for a TZID its zone database does not know (Outlook's Windows
    /// names), since a fixed offset cannot follow summer time.
    pub zone_offset_s: Option<i32>,
}

impl When {
    /// A day.
    pub fn is_day(&self) -> bool {
        self.local.len() == 10
    }

    /// Reads a DATE or DATE-TIME property.
    fn read(p: &Property, cal: &Component) -> When {
        let v = p.value.trim();
        let digits: String = v.chars().filter(char::is_ascii_alphanumeric).collect();
        let utc = v.ends_with('Z') || v.ends_with('z');
        let local = if digits.len() >= 15 {
            format!(
                "{}-{}-{}T{}:{}:{}",
                &digits[0..4],
                &digits[4..6],
                &digits[6..8],
                &digits[9..11],
                &digits[11..13],
                &digits[13..15]
            )
        } else if digits.len() >= 8 {
            format!("{}-{}-{}", &digits[0..4], &digits[4..6], &digits[6..8])
        } else {
            String::new()
        };
        let zone = if utc {
            "UTC".to_string()
        } else if local.len() == 10 {
            String::new()
        } else {
            p.param1("TZID").unwrap_or("").to_string()
        };
        let zone_offset_s = if zone.is_empty() || zone == "UTC" { None } else { vtimezone_offset(cal, &zone) };
        When { local, zone, zone_offset_s }
    }

    /// The property for this time.
    fn to_prop(&self, name: &str) -> Property {
        let compact: String = self.local.chars().filter(|c| *c != '-' && *c != ':').collect();
        if self.is_day() {
            return Property::new(name, compact).with_param("VALUE", &["DATE"]);
        }
        match self.zone.as_str() {
            "UTC" => Property::new(name, format!("{compact}Z")),
            "" => Property::new(name, compact),
            z => Property::new(name, compact).with_param("TZID", &[z]),
        }
    }

    /// The value as it is compared and written (`20261130T090000Z`).
    fn key(&self) -> String {
        let c: String = self.local.chars().filter(|c| *c != '-' && *c != ':').collect();
        if self.zone == "UTC" { format!("{c}Z") } else { c }
    }
}

/// The standard offset of a TZID from the resource's VTIMEZONE.
fn vtimezone_offset(cal: &Component, tzid: &str) -> Option<i32> {
    let tz = cal.children_named("VTIMEZONE").find(|t| t.text("TZID") == tzid)?;
    let part = tz.children_named("STANDARD").next().or_else(|| tz.children.first())?;
    parse_offset(&part.text("TZOFFSETTO"))
}

/// `+0100`, `-0530`, `+013000` as seconds.
fn parse_offset(s: &str) -> Option<i32> {
    let s = s.trim();
    let (sign, rest) = match s.as_bytes().first()? {
        b'+' => (1, &s[1..]),
        b'-' => (-1, &s[1..]),
        _ => (1, s),
    };
    if rest.len() < 4 || !rest.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let h: i32 = rest[0..2].parse().ok()?;
    let m: i32 = rest[2..4].parse().ok()?;
    let sec: i32 = rest.get(4..6).and_then(|x| x.parse().ok()).unwrap_or(0);
    Some(sign * (h * 3600 + m * 60 + sec))
}

/// A person invited to an event.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Attendee {
    /// Their address (the `mailto:` taken off).
    pub email: String,
    /// Their name (CN).
    pub name: String,
    /// PARTSTAT, lower case: `needs-action`, `accepted`, `declined`, `tentative`.
    pub status: String,
    /// ROLE, lower case: `req-participant`, `opt-participant`, `chair`.
    pub role: String,
}

/// One event: a lone event, a series' master or one changed occurrence.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Event {
    /// The UID (one for the series and its occurrences).
    pub uid: String,
    /// The occurrence this one replaces; none for a master or a lone event.
    pub recurrence_id: Option<When>,
    /// Title.
    pub summary: String,
    /// Where.
    pub location: String,
    /// Notes.
    pub description: String,
    /// Start.
    pub start: When,
    /// End (DTEND; for a day, the day after the last). None: see `duration`.
    pub end: Option<When>,
    /// DURATION (`PT1H`, `P1D`), when the resource gives one instead of an end.
    pub duration: String,
    /// The recurrence rule (`FREQ=WEEKLY;BYDAY=MO`), empty for none.
    pub rrule: String,
    /// Occurrences taken out of the series.
    pub exdates: Vec<When>,
    /// Occurrences added to the series.
    pub rdates: Vec<When>,
    /// STATUS, upper case: `CONFIRMED`, `TENTATIVE`, `CANCELLED`, or empty.
    pub status: String,
    /// Shown as free (TRANSP:TRANSPARENT).
    pub transparent: bool,
    /// Reminders, minutes before the start (negative: after it).
    pub alarms: Vec<i64>,
    /// The organiser's address, empty for none.
    pub organizer: String,
    /// Who is invited.
    pub attendees: Vec<Attendee>,
    /// A link.
    pub url: String,
}

/// The events of one resource: the master (if any) first, then the
/// changed occurrences.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EventSet {
    /// The events.
    pub events: Vec<Event>,
}

/// A task (VTODO).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Task {
    /// The UID.
    pub uid: String,
    /// Title.
    pub summary: String,
    /// Notes.
    pub description: String,
    /// Starts.
    pub start: Option<When>,
    /// Due.
    pub due: Option<When>,
    /// When it was done, `2026-11-30T09:00:00Z`; empty while open.
    pub completed: String,
    /// STATUS: `NEEDS-ACTION`, `IN-PROCESS`, `COMPLETED`, `CANCELLED`, or empty.
    pub status: String,
    /// 0 none, 1 (highest) to 9.
    pub priority: i32,
    /// Percent done.
    pub percent: i32,
    /// The UID of the task this is a subtask of.
    pub parent: String,
    /// Categories.
    pub categories: Vec<String>,
    /// Repeats (RRULE), empty for none.
    pub rrule: String,
}

impl Event {
    /// The event in a VEVENT of `cal`.
    pub fn read(ev: &Component, cal: &Component) -> Event {
        let when = |name: &str| ev.prop(name).map(|p| When::read(p, cal));
        Event {
            uid: ev.text("UID"),
            recurrence_id: when("RECURRENCE-ID"),
            summary: ev.text("SUMMARY"),
            location: ev.text("LOCATION"),
            description: ev.text("DESCRIPTION"),
            start: when("DTSTART").unwrap_or_default(),
            end: when("DTEND"),
            duration: ev.prop("DURATION").map(|p| p.value.trim().to_string()).unwrap_or_default(),
            rrule: ev.prop("RRULE").map(|p| p.value.trim().to_string()).unwrap_or_default(),
            exdates: dates(ev, "EXDATE", cal),
            rdates: dates(ev, "RDATE", cal),
            status: ev.text("STATUS").to_ascii_uppercase(),
            transparent: ev.text("TRANSP").eq_ignore_ascii_case("TRANSPARENT"),
            alarms: ev.children_named("VALARM").filter_map(relative_minutes).collect(),
            organizer: ev.prop("ORGANIZER").map(|p| address(&p.value)).unwrap_or_default(),
            attendees: ev
                .props_named("ATTENDEE")
                .map(|p| Attendee {
                    email: address(&p.value),
                    name: p.param1("CN").unwrap_or("").to_string(),
                    status: p.param1("PARTSTAT").unwrap_or("").to_ascii_lowercase(),
                    role: p.param1("ROLE").unwrap_or("").to_ascii_lowercase(),
                })
                .collect(),
            url: ev.text("URL"),
        }
    }

    /// Writes into `ev` what differs from it; answers whether anything did.
    fn apply(&self, ev: &mut Component, cal: &Component) -> bool {
        let was = Event::read(ev, cal);
        if *self == was {
            return false;
        }
        let mut timing = false;
        macro_rules! text {
            ($f:ident, $n:literal) => {
                if self.$f != was.$f {
                    ev.set_text($n, &self.$f);
                }
            };
        }
        text!(uid, "UID");
        text!(summary, "SUMMARY");
        text!(location, "LOCATION");
        text!(description, "DESCRIPTION");
        text!(url, "URL");
        if self.recurrence_id != was.recurrence_id {
            set_when(ev, "RECURRENCE-ID", self.recurrence_id.as_ref());
        }
        if self.start != was.start {
            set_when(ev, "DTSTART", Some(&self.start));
            timing = true;
        }
        if self.end != was.end {
            set_when(ev, "DTEND", self.end.as_ref());
            timing = true;
        }
        if self.duration != was.duration {
            ev.set_raw("DURATION", &self.duration);
            timing = true;
        }
        if self.rrule != was.rrule {
            ev.set_raw("RRULE", &self.rrule);
            timing = true;
        }
        if self.exdates != was.exdates {
            set_dates(ev, "EXDATE", &self.exdates);
            timing = true;
        }
        if self.rdates != was.rdates {
            set_dates(ev, "RDATE", &self.rdates);
            timing = true;
        }
        if self.status != was.status {
            ev.set_raw("STATUS", &self.status);
        }
        if self.transparent != was.transparent {
            ev.set_raw("TRANSP", if self.transparent { "TRANSPARENT" } else { "OPAQUE" });
        }
        if self.alarms != was.alarms {
            ev.children.retain(|a| !(a.name == "VALARM" && relative_minutes(a).is_some()));
            for m in &self.alarms {
                ev.children.push(alarm(*m));
            }
        }
        if self.organizer != was.organizer {
            ev.set_raw(
                "ORGANIZER",
                &if self.organizer.is_empty() { String::new() } else { format!("mailto:{}", self.organizer) },
            );
        }
        if self.attendees != was.attendees {
            set_attendees(ev, &self.attendees);
        }
        // A changed time is a new version of the invitation (RFC 5546).
        if timing {
            let seq: i64 = ev.text("SEQUENCE").trim().parse().unwrap_or(0);
            ev.set_raw("SEQUENCE", &(seq + 1).to_string());
        }
        stamp(ev);
        true
    }

    /// A conflict's three-way merge (as [`crate::vcard::Contact::merge`]).
    pub fn merge(base: &Event, local: &Event, server: &Event) -> Event {
        let mut m = server.clone();
        macro_rules! take {
            ($($f:ident),*) => { $( if local.$f != base.$f { m.$f = local.$f.clone(); } )* };
        }
        take!(
            summary,
            location,
            description,
            start,
            end,
            duration,
            rrule,
            exdates,
            rdates,
            status,
            transparent,
            alarms,
            organizer,
            attendees,
            url
        );
        m
    }
}

impl EventSet {
    /// The events of a resource.
    pub fn read(cal: &Component) -> EventSet {
        let mut events: Vec<Event> = cal.children_named("VEVENT").map(|e| Event::read(e, cal)).collect();
        events.sort_by_key(|e| e.recurrence_id.as_ref().map(When::key));
        EventSet { events }
    }

    /// A new resource for these events.
    pub fn to_new_calendar(&self) -> Component {
        let mut cal = calendar();
        self.apply(&mut cal);
        cal
    }

    /// Writes the events into `cal`: each event into its VEVENT (found by
    /// its RECURRENCE-ID), new ones added, ones no longer here removed.
    pub fn apply(&self, cal: &mut Component) {
        let keys: Vec<Option<String>> = self.events.iter().map(|e| e.recurrence_id.as_ref().map(When::key)).collect();
        let snapshot = cal.clone();
        cal.children.retain(|c| c.name != "VEVENT" || keys.contains(&rid_key(c, &snapshot)));
        for (e, key) in self.events.iter().zip(&keys) {
            match cal.children.iter().position(|c| c.name == "VEVENT" && rid_key(c, &snapshot) == *key) {
                Some(i) => {
                    let mut ev = std::mem::take(&mut cal.children[i]);
                    e.apply(&mut ev, &snapshot);
                    cal.children[i] = ev;
                }
                None => {
                    let mut ev = Component::new("VEVENT");
                    e.apply(&mut ev, &snapshot);
                    cal.children.push(ev);
                }
            }
        }
    }

    /// A conflict's three-way merge, occurrence by occurrence: an
    /// occurrence the phone added or removed since `base` is added or
    /// removed; one changed on both sides is merged field by field.
    pub fn merge(base: &EventSet, local: &EventSet, server: &EventSet) -> EventSet {
        let key = |e: &Event| e.recurrence_id.as_ref().map(When::key);
        let find = |s: &EventSet, k: &Option<String>| s.events.iter().find(|e| key(e) == *k).cloned();
        let mut out: Vec<Event> = Vec::new();
        for s in &server.events {
            let k = key(s);
            match (find(base, &k), find(local, &k)) {
                (Some(b), Some(l)) => out.push(Event::merge(&b, &l, s)),
                // Removed on the phone since the last sync.
                (Some(_), None) => {}
                // New on Hearth, or new on both: Hearth's.
                (None, _) => out.push(s.clone()),
            }
        }
        for l in &local.events {
            let k = key(l);
            if find(base, &k).is_none() && find(server, &k).is_none() {
                out.push(l.clone());
            }
        }
        out.sort_by_key(key);
        EventSet { events: out }
    }
}

/// The RECURRENCE-ID key of a VEVENT.
fn rid_key(ev: &Component, cal: &Component) -> Option<String> {
    ev.prop("RECURRENCE-ID").map(|p| When::read(p, cal).key())
}

impl Task {
    /// The task of a resource (its master VTODO); none if it holds none.
    pub fn read(cal: &Component) -> Option<Task> {
        let todo = cal.children_named("VTODO").find(|t| t.prop("RECURRENCE-ID").is_none())?;
        let when = |name: &str| todo.prop(name).map(|p| When::read(p, cal));
        Some(Task {
            uid: todo.text("UID"),
            summary: todo.text("SUMMARY"),
            description: todo.text("DESCRIPTION"),
            start: when("DTSTART"),
            due: when("DUE"),
            completed: todo.prop("COMPLETED").map(|p| When::read(p, cal).local + "Z").unwrap_or_default(),
            status: todo.text("STATUS").to_ascii_uppercase(),
            priority: todo.text("PRIORITY").trim().parse().unwrap_or(0),
            percent: todo.text("PERCENT-COMPLETE").trim().parse().unwrap_or(0),
            parent: todo
                .props_named("RELATED-TO")
                .find(|p| p.param1("RELTYPE").is_none_or(|t| t.eq_ignore_ascii_case("PARENT")))
                .map(Property::text)
                .unwrap_or_default(),
            categories: todo.props_named("CATEGORIES").flat_map(|p| split_unescaped(&p.value, ',')).collect(),
            rrule: todo.prop("RRULE").map(|p| p.value.trim().to_string()).unwrap_or_default(),
        })
    }

    /// A new resource for this task.
    pub fn to_new_calendar(&self) -> Component {
        let mut cal = calendar();
        cal.children.push(Component::new("VTODO"));
        self.apply(&mut cal);
        cal
    }

    /// Writes into the resource's master VTODO what differs from it.
    pub fn apply(&self, cal: &mut Component) {
        let Some(was) = Task::read(cal) else {
            cal.children.push(Component::new("VTODO"));
            return self.apply(cal);
        };
        if *self == was {
            return;
        }
        let Some(todo) = cal.children.iter_mut().find(|t| t.name == "VTODO" && t.prop("RECURRENCE-ID").is_none())
        else {
            return;
        };
        macro_rules! text {
            ($f:ident, $n:literal) => {
                if self.$f != was.$f {
                    todo.set_text($n, &self.$f);
                }
            };
        }
        text!(uid, "UID");
        text!(summary, "SUMMARY");
        text!(description, "DESCRIPTION");
        if self.start != was.start {
            set_when(todo, "DTSTART", self.start.as_ref());
        }
        if self.due != was.due {
            set_when(todo, "DUE", self.due.as_ref());
        }
        if self.completed != was.completed {
            let v: String = self.completed.chars().filter(|c| *c != '-' && *c != ':').collect();
            todo.set_raw("COMPLETED", &v);
        }
        if self.status != was.status {
            todo.set_raw("STATUS", &self.status);
        }
        if self.priority != was.priority {
            todo.set_raw("PRIORITY", &if self.priority == 0 { String::new() } else { self.priority.to_string() });
        }
        if self.percent != was.percent {
            todo.set_raw("PERCENT-COMPLETE", &if self.percent == 0 { String::new() } else { self.percent.to_string() });
        }
        if self.parent != was.parent {
            todo.props.retain(|p| {
                !(p.name == "RELATED-TO" && p.param1("RELTYPE").is_none_or(|t| t.eq_ignore_ascii_case("PARENT")))
            });
            if !self.parent.is_empty() {
                todo.props.push(Property::new("RELATED-TO", escape(&self.parent)).with_param("RELTYPE", &["PARENT"]));
            }
        }
        if self.categories != was.categories {
            let cats: Vec<&str> = self.categories.iter().map(String::as_str).collect();
            todo.set_raw("CATEGORIES", &join_escaped(&cats, ','));
        }
        if self.rrule != was.rrule {
            todo.set_raw("RRULE", &self.rrule);
        }
        stamp(todo);
    }

    /// A conflict's three-way merge.
    pub fn merge(base: &Task, local: &Task, server: &Task) -> Task {
        let mut m = server.clone();
        macro_rules! take {
            ($($f:ident),*) => { $( if local.$f != base.$f { m.$f = local.$f.clone(); } )* };
        }
        take!(summary, description, start, due, completed, status, priority, percent, parent, categories, rrule);
        m
    }
}

/// An empty VCALENDAR as this core writes one.
fn calendar() -> Component {
    let mut cal = Component::new("VCALENDAR");
    cal.props.push(Property::new("VERSION", "2.0"));
    cal.props.push(Property::new("PRODID", crate::PRODID));
    cal.props.push(Property::new("CALSCALE", "GREGORIAN"));
    cal
}

/// DTSTAMP and LAST-MODIFIED: now, in UTC.
fn stamp(c: &mut Component) {
    let now = utc_now();
    c.set_raw("DTSTAMP", &now);
    c.set_raw("LAST-MODIFIED", &now);
}

/// Now as an iCalendar UTC time (`20261130T090000Z`).
pub(crate) fn utc_now() -> String {
    let t = time::OffsetDateTime::now_utc();
    format!(
        "{:04}{:02}{:02}T{:02}{:02}{:02}Z",
        t.year(),
        u8::from(t.month()),
        t.day(),
        t.hour(),
        t.minute(),
        t.second()
    )
}

fn set_when(c: &mut Component, name: &str, w: Option<&When>) {
    let at = c.props.iter().position(|p| p.name == name);
    c.remove(&[name]);
    if let Some(w) = w.filter(|w| !w.local.is_empty()) {
        let p = w.to_prop(name);
        match at {
            Some(i) if i <= c.props.len() => c.props.insert(i, p),
            _ => c.props.push(p),
        }
    }
}

fn dates(ev: &Component, name: &str, cal: &Component) -> Vec<When> {
    let mut out = Vec::new();
    for p in ev.props_named(name) {
        for v in p.value.split(',') {
            let mut one = p.clone();
            one.value = v.to_string();
            out.push(When::read(&one, cal));
        }
    }
    out
}

/// One EXDATE or RDATE line per date: every client reads that form.
fn set_dates(ev: &mut Component, name: &str, ds: &[When]) {
    ev.remove(&[name]);
    for d in ds {
        ev.props.push(d.to_prop(name));
    }
}

/// An address property's value without `mailto:`.
fn address(v: &str) -> String {
    let v = v.trim();
    v.get(..7)
        .filter(|p| p.eq_ignore_ascii_case("mailto:"))
        .map(|_| v[7..].to_string())
        .unwrap_or_else(|| v.to_string())
}

/// Rewrites the attendees, keeping each kept attendee's other parameters
/// (RSVP, CUTYPE, SCHEDULE-STATUS) as Hearth's scheduling set them.
fn set_attendees(ev: &mut Component, attendees: &[Attendee]) {
    let old: Vec<Property> = ev.props_named("ATTENDEE").cloned().collect();
    ev.remove(&["ATTENDEE"]);
    for a in attendees {
        let mut p = old
            .iter()
            .find(|p| address(&p.value).eq_ignore_ascii_case(&a.email))
            .cloned()
            .unwrap_or_else(|| Property::new("ATTENDEE", format!("mailto:{}", a.email)));
        p.params.retain(|(n, _)| n != "CN" && n != "PARTSTAT" && n != "ROLE");
        for (n, v) in [("CN", &a.name), ("PARTSTAT", &a.status), ("ROLE", &a.role)] {
            if !v.is_empty() {
                p.params.push((n.into(), vec![if n == "CN" { v.clone() } else { v.to_ascii_uppercase() }]));
            }
        }
        ev.props.push(p);
    }
}

/// The minutes before the start of an alarm relative to the start; none
/// for one at a fixed time or relative to the end.
fn relative_minutes(a: &Component) -> Option<i64> {
    let t = a.prop("TRIGGER")?;
    if t.param1("VALUE").is_some_and(|v| v.eq_ignore_ascii_case("DATE-TIME"))
        || t.param1("RELATED").is_some_and(|r| r.eq_ignore_ascii_case("END"))
    {
        return None;
    }
    duration_seconds(&t.value).map(|s| -s / 60)
}

fn alarm(minutes_before: i64) -> Component {
    let mut a = Component::new("VALARM");
    a.props.push(Property::new("ACTION", "DISPLAY"));
    a.props.push(Property::new("DESCRIPTION", "Reminder"));
    let m = minutes_before.abs();
    let sign = if minutes_before > 0 { "-" } else { "" };
    let v = if m == 0 {
        "PT0S".to_string()
    } else if m % 1440 == 0 {
        format!("{sign}P{}D", m / 1440)
    } else {
        format!("{sign}PT{m}M")
    };
    a.props.push(Property::new("TRIGGER", v));
    a
}

/// An iCalendar DURATION (`-P1DT2H30M`, `PT15M`, `P2W`) in seconds.
pub fn duration_seconds(s: &str) -> Option<i64> {
    let s = s.trim();
    let (sign, rest) = match s.as_bytes().first()? {
        b'-' => (-1, &s[1..]),
        b'+' => (1, &s[1..]),
        _ => (1, s),
    };
    let rest = rest.strip_prefix('P').or_else(|| rest.strip_prefix('p'))?;
    let (mut total, mut num, mut in_time) = (0i64, String::new(), false);
    for c in rest.chars() {
        match c.to_ascii_uppercase() {
            'T' => in_time = true,
            d if d.is_ascii_digit() => num.push(d),
            u => {
                let n: i64 = num.parse().ok()?;
                num.clear();
                total += n * match (u, in_time) {
                    ('W', false) => 604_800,
                    ('D', false) => 86_400,
                    ('H', true) => 3_600,
                    ('M', true) => 60,
                    ('S', true) => 1,
                    _ => return None,
                };
            }
        }
    }
    if !num.is_empty() {
        return None;
    }
    Some(sign * total)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vobject::{parse, write};

    const SERIES: &str = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Hearth//EN\r\nBEGIN:VTIMEZONE\r\nTZID:W. Europe Standard Time\r\nBEGIN:STANDARD\r\nDTSTART:16010101T030000\r\nTZOFFSETFROM:+0200\r\nTZOFFSETTO:+0100\r\nEND:STANDARD\r\nBEGIN:DAYLIGHT\r\nDTSTART:16010101T020000\r\nTZOFFSETFROM:+0100\r\nTZOFFSETTO:+0200\r\nEND:DAYLIGHT\r\nEND:VTIMEZONE\r\nBEGIN:VEVENT\r\nUID:s1\r\nDTSTAMP:20261101T000000Z\r\nDTSTART;TZID=W. Europe Standard Time:20261130T090000\r\nDTEND;TZID=W. Europe Standard Time:20261130T100000\r\nRRULE:FREQ=WEEKLY;BYDAY=MO\r\nEXDATE;TZID=W. Europe Standard Time:20261207T090000,20261214T090000\r\nSUMMARY:Stand-up\r\nX-MICROSOFT-CDO-BUSYSTATUS:BUSY\r\nATTENDEE;CN=Bo;PARTSTAT=ACCEPTED;RSVP=TRUE:mailto:bo@example.com\r\nBEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER:-PT10M\r\nEND:VALARM\r\nBEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER;VALUE=DATE-TIME:20261129T120000Z\r\nEND:VALARM\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:s1\r\nRECURRENCE-ID;TZID=W. Europe Standard Time:20261221T090000\r\nDTSTART;TZID=W. Europe Standard Time:20261221T110000\r\nDTEND;TZID=W. Europe Standard Time:20261221T120000\r\nSUMMARY:Stand-up (late)\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";

    fn cal(s: &str) -> Component {
        parse(s).unwrap().remove(0)
    }

    #[test]
    fn reads_a_series_with_an_exception() {
        let set = EventSet::read(&cal(SERIES));
        assert_eq!(set.events.len(), 2);
        let m = &set.events[0];
        assert!(m.recurrence_id.is_none(), "the master first");
        assert_eq!(m.start.local, "2026-11-30T09:00:00");
        assert_eq!(m.start.zone, "W. Europe Standard Time");
        assert_eq!(m.start.zone_offset_s, Some(3600));
        assert_eq!(m.exdates.len(), 2);
        assert_eq!(m.alarms, vec![10], "the fixed-time alarm is not a reminder in minutes");
        assert_eq!(m.attendees[0].status, "accepted");
        assert_eq!(set.events[1].recurrence_id.as_ref().unwrap().local, "2026-12-21T09:00:00");
    }

    #[test]
    fn an_edit_keeps_what_it_does_not_own() {
        let mut c = cal(SERIES);
        let mut set = EventSet::read(&c);
        set.events[0].summary = "Daily".into();
        set.events[0].alarms = vec![15, 1440];
        set.events[0].attendees[0].status = "declined".into();
        set.apply(&mut c);
        let out = write(&c);
        assert!(out.contains("X-MICROSOFT-CDO-BUSYSTATUS:BUSY"));
        assert!(out.contains("BEGIN:VTIMEZONE"));
        assert!(out.contains("TRIGGER;VALUE=DATE-TIME:20261129T120000Z"), "the fixed alarm stays");
        assert!(out.contains("TRIGGER:-P1D"));
        assert!(out.contains("RSVP=TRUE"), "the attendee's other parameters stay: {out}");
        assert!(!out.contains("SEQUENCE"), "no time changed");
        assert!(out.contains("Stand-up (late)"), "the exception is untouched");
        let again = EventSet::read(&c);
        assert_eq!(again.events[0].summary, "Daily");
        assert_eq!(again.events[0].alarms, vec![15, 1440]);
    }

    #[test]
    fn moving_an_event_bumps_its_sequence_and_removing_an_exception_drops_it() {
        let mut c = cal(SERIES);
        let mut set = EventSet::read(&c);
        set.events[0].start.local = "2026-11-30T08:30:00".into();
        set.events.pop();
        set.apply(&mut c);
        let out = write(&c);
        assert!(out.contains("SEQUENCE:1"));
        assert!(!out.contains("Stand-up (late)"));
    }

    #[test]
    fn a_new_all_day_event_round_trips() {
        let e = Event {
            uid: "d1".into(),
            summary: "Holiday, at last; really".into(),
            start: When { local: "2026-12-24".into(), ..Default::default() },
            end: Some(When { local: "2026-12-27".into(), ..Default::default() }),
            alarms: vec![0],
            ..Default::default()
        };
        let set = EventSet { events: vec![e.clone()] };
        let text = write(&set.to_new_calendar());
        assert!(text.contains("DTSTART;VALUE=DATE:20261224"));
        assert!(text.contains("DTSTAMP:"));
        assert_eq!(EventSet::read(&parse(&text).unwrap()[0]), set);
    }

    #[test]
    fn utc_and_zoned_times() {
        let e = Event {
            uid: "t1".into(),
            start: When { local: "2026-12-01T09:00:00".into(), zone: "UTC".into(), zone_offset_s: None },
            end: Some(When { local: "2026-12-01T10:00:00".into(), zone: "Europe/London".into(), zone_offset_s: None }),
            ..Default::default()
        };
        let text = write(&EventSet { events: vec![e.clone()] }.to_new_calendar());
        assert!(text.contains("DTSTART:20261201T090000Z"));
        assert!(text.contains("DTEND;TZID=Europe/London:20261201T100000"));
        assert_eq!(EventSet::read(&parse(&text).unwrap()[0]).events[0], e);
    }

    #[test]
    fn a_conflict_merges_occurrences_and_fields() {
        let base = EventSet::read(&cal(SERIES));
        let mut local = base.clone();
        local.events[0].location = "Room 2".into();
        local.events.pop(); // the phone removed the exception
        let mut server = base.clone();
        server.events[0].summary = "Stand-up (renamed)".into();
        let m = EventSet::merge(&base, &local, &server);
        assert_eq!(m.events.len(), 1);
        assert_eq!(m.events[0].location, "Room 2");
        assert_eq!(m.events[0].summary, "Stand-up (renamed)");
    }

    #[test]
    fn tasks_round_trip_with_a_parent() {
        let t = Task {
            uid: "k1".into(),
            summary: "Buy stamps".into(),
            due: Some(When { local: "2026-12-02".into(), ..Default::default() }),
            status: "COMPLETED".into(),
            completed: "2026-12-01T10:00:00Z".into(),
            priority: 1,
            percent: 100,
            parent: "k0".into(),
            ..Default::default()
        };
        let text = write(&t.to_new_calendar());
        assert!(text.contains("RELATED-TO;RELTYPE=PARENT:k0"));
        assert!(text.contains("COMPLETED:20261201T100000Z"));
        assert_eq!(Task::read(&parse(&text).unwrap()[0]).unwrap(), t);
        let mut c = parse(&text).unwrap().remove(0);
        let mut open = t.clone();
        open.status = "NEEDS-ACTION".into();
        open.completed.clear();
        open.percent = 0;
        open.apply(&mut c);
        assert!(!write(&c).contains("COMPLETED:"));
    }

    #[test]
    fn durations() {
        assert_eq!(duration_seconds("-PT15M"), Some(-900));
        assert_eq!(duration_seconds("P1DT2H"), Some(93_600));
        assert_eq!(duration_seconds("P2W"), Some(1_209_600));
        assert_eq!(duration_seconds("PT"), Some(0));
        assert_eq!(duration_seconds("P1H"), None, "hours need the T");
        assert_eq!(parse_offset("-0530"), Some(-19_800));
    }
}
