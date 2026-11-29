//! A contact as the system address books hold one, read from and written
//! into a vCard (3.0 or 4.0; a new card is 3.0, which every client reads).
//!
//! [`Contact::read`] takes the fields out of the card; [`Contact::apply`]
//! writes back only the fields that differ from what the card holds, so
//! a card edited on the phone keeps every line it does not know about
//! (other clients' X- properties, KEY, IMPP, a photo given by URL).
//! [`Contact::merge`] is the three-way merge a conflict needs: what the
//! phone changed since the last sync, applied over Hearth's newer card.

use crate::vobject::{Component, Property, join_escaped, split_unescaped};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;

/// A value with its kind: a phone number, an address, a web page.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Labeled {
    /// The vCard TYPE values, lower case, without `pref`, `voice` and
    /// `internet` (which say nothing an address book shows): `cell`,
    /// `home`, `work`, `fax`, `pager`, `main`, `other`.
    pub types: Vec<String>,
    /// A label of the person's own (Apple's `X-ABLabel`), empty for none.
    pub label: String,
    /// The value.
    pub value: String,
    /// Marked as the one to use first.
    pub preferred: bool,
}

/// A postal address (vCard ADR).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Address {
    /// As [`Labeled::types`].
    pub types: Vec<String>,
    /// A label of the person's own.
    pub label: String,
    /// Post office box.
    pub po_box: String,
    /// Flat, suite.
    pub extended: String,
    /// Street and number (lines joined by newlines).
    pub street: String,
    /// Town or city.
    pub city: String,
    /// State, county, region.
    pub region: String,
    /// Postal code.
    pub postcode: String,
    /// Country.
    pub country: String,
}

/// The parts of a name (vCard N).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Name {
    /// Family name.
    pub family: String,
    /// Given name.
    pub given: String,
    /// Middle names.
    pub additional: String,
    /// Mr, Dr.
    pub prefix: String,
    /// Jr, PhD.
    pub suffix: String,
}

/// A contact.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Contact {
    /// The card's UID.
    pub uid: String,
    /// The name as shown (FN).
    pub formatted_name: String,
    /// The name's parts.
    pub name: Name,
    /// Nickname.
    pub nickname: String,
    /// Organisation.
    pub organization: String,
    /// Department (ORG's second part).
    pub department: String,
    /// Job title.
    pub title: String,
    /// Phone numbers.
    pub phones: Vec<Labeled>,
    /// Email addresses.
    pub emails: Vec<Labeled>,
    /// Web pages.
    pub urls: Vec<Labeled>,
    /// Postal addresses.
    pub addresses: Vec<Address>,
    /// `1990-04-02`, or `--04-02` with no year; empty for none.
    pub birthday: String,
    /// Notes.
    pub note: String,
    /// The photo's bytes (JPEG or PNG); empty for none or one given by URL.
    pub photo: Vec<u8>,
    /// Groups the card is in (CATEGORIES).
    pub categories: Vec<String>,
}

/// TYPE values that carry no kind.
const PLAIN_TYPES: &[&str] = &["pref", "voice", "internet", "x400"];

impl Contact {
    /// The contact in a card.
    pub fn read(card: &Component) -> Contact {
        let n = card.prop("N").map(|p| split_unescaped(&p.value, ';')).unwrap_or_default();
        let part = |i: usize| n.get(i).cloned().unwrap_or_default();
        let org = card.prop("ORG").map(|p| split_unescaped(&p.value, ';')).unwrap_or_default();
        Contact {
            uid: card.text("UID"),
            formatted_name: card.text("FN"),
            name: Name { family: part(0), given: part(1), additional: part(2), prefix: part(3), suffix: part(4) },
            nickname: card.text("NICKNAME"),
            organization: org.first().cloned().unwrap_or_default(),
            department: org.get(1..).map(|r| r.join(", ")).unwrap_or_default(),
            title: card.text("TITLE"),
            phones: labeled(card, "TEL"),
            emails: labeled(card, "EMAIL"),
            urls: labeled(card, "URL"),
            addresses: card.props_named("ADR").map(|p| address_of(card, p)).collect(),
            birthday: card.prop("BDAY").map(|p| birthday_of(&p.value)).unwrap_or_default(),
            note: card.text("NOTE"),
            photo: card.prop("PHOTO").map(photo_of).unwrap_or_default(),
            categories: card
                .props_named("CATEGORIES")
                .flat_map(|p| split_unescaped(&p.value, ','))
                .filter(|c| !c.is_empty())
                .collect(),
        }
    }

    /// A new card for this contact (vCard 3.0). `uid` is kept if set.
    pub fn to_new_card(&self) -> Component {
        let mut card = Component::new("VCARD");
        card.props.push(Property::new("VERSION", "3.0"));
        card.props.push(Property::new("PRODID", crate::PRODID));
        self.apply(&mut card);
        card
    }

    /// Writes into `card` every field that differs from what it holds.
    pub fn apply(&self, card: &mut Component) {
        let was = Contact::read(card);
        let v4 = card.text("VERSION").starts_with('4');
        if self.uid != was.uid {
            card.set_text("UID", &self.uid);
        }
        // FN is required: a card without a shown name gets one from the parts.
        let shown = if self.formatted_name.is_empty() { self.name.shown() } else { self.formatted_name.clone() };
        if shown != was.formatted_name {
            card.set_text("FN", &shown);
        }
        if self.name != was.name {
            let n = &self.name;
            card.set_raw("N", &join_escaped(&[&n.family, &n.given, &n.additional, &n.prefix, &n.suffix], ';'));
        }
        if self.nickname != was.nickname {
            card.set_text("NICKNAME", &self.nickname);
        }
        if self.organization != was.organization || self.department != was.department {
            let org = if self.department.is_empty() {
                join_escaped(&[&self.organization], ';')
            } else {
                join_escaped(&[&self.organization, &self.department], ';')
            };
            card.set_raw("ORG", if self.organization.is_empty() && self.department.is_empty() { "" } else { &org });
        }
        if self.title != was.title {
            card.set_text("TITLE", &self.title);
        }
        if self.phones != was.phones {
            set_labeled(card, "TEL", &self.phones);
        }
        if self.emails != was.emails {
            set_labeled(card, "EMAIL", &self.emails);
        }
        if self.urls != was.urls {
            set_labeled(card, "URL", &self.urls);
        }
        if self.addresses != was.addresses {
            drop_labels(card, &["ADR", "LABEL"]);
            for a in &self.addresses {
                let value = join_escaped(
                    &[&a.po_box, &a.extended, &a.street, &a.city, &a.region, &a.postcode, &a.country],
                    ';',
                );
                push_labeled(card, "ADR", &a.types, &a.label, false, value);
            }
        }
        if self.birthday != was.birthday {
            card.set_raw("BDAY", &self.birthday);
        }
        if self.note != was.note {
            card.set_text("NOTE", &self.note);
        }
        if self.photo != was.photo {
            card.remove(&["PHOTO"]);
            if !self.photo.is_empty() {
                card.props.push(photo_prop(&self.photo, v4));
            }
        }
        if self.categories != was.categories {
            let cats: Vec<&str> = self.categories.iter().map(String::as_str).collect();
            card.set_raw("CATEGORIES", &join_escaped(&cats, ','));
        }
    }

    /// The three-way merge of a conflict: Hearth's newer card's fields,
    /// with each field the phone changed since `base` (what both last
    /// agreed on) taken from `local`. A field changed on both sides keeps
    /// the phone's change: it is the edit the person just made.
    pub fn merge(base: &Contact, local: &Contact, server: &Contact) -> Contact {
        let mut m = server.clone();
        macro_rules! take {
            ($($f:ident),*) => { $( if local.$f != base.$f { m.$f = local.$f.clone(); } )* };
        }
        take!(
            formatted_name,
            name,
            nickname,
            organization,
            department,
            title,
            phones,
            emails,
            urls,
            addresses,
            birthday,
            note,
            photo,
            categories
        );
        m
    }
}

impl Name {
    /// The parts joined as a name is shown: prefix, given, middle, family, suffix.
    pub fn shown(&self) -> String {
        [&self.prefix, &self.given, &self.additional, &self.family, &self.suffix]
            .iter()
            .filter(|s| !s.is_empty())
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// The kinds of a property, lower case, without the plain ones.
fn types_of(p: &Property) -> (Vec<String>, bool) {
    let mut preferred = p.param("PREF").into_iter().next().is_some();
    let mut types = Vec::new();
    for t in p.param("TYPE") {
        let t = t.to_ascii_lowercase();
        if t == "pref" {
            preferred = true;
        }
        if !PLAIN_TYPES.contains(&t.as_str()) && !types.contains(&t) {
            types.push(t);
        }
    }
    (types, preferred)
}

/// Apple's custom label for a grouped property (`item1.X-ABLabel`), with
/// its `_$!<Kind>!$_` wrapping taken off.
fn label_of(card: &Component, p: &Property) -> String {
    if p.group.is_empty() {
        return String::new();
    }
    let raw = card
        .props
        .iter()
        .find(|q| q.group.eq_ignore_ascii_case(&p.group) && q.name == "X-ABLABEL")
        .map(Property::text)
        .unwrap_or_default();
    raw.strip_prefix("_$!<").and_then(|r| r.strip_suffix(">!$_")).map(str::to_string).unwrap_or(raw)
}

fn labeled(card: &Component, name: &str) -> Vec<Labeled> {
    card.props_named(name)
        .map(|p| {
            let (types, preferred) = types_of(p);
            let mut value = p.text();
            if name == "TEL" {
                value = value.strip_prefix("tel:").map(str::to_string).unwrap_or(value);
            }
            if name == "EMAIL" {
                value = value.strip_prefix("mailto:").map(str::to_string).unwrap_or(value);
            }
            Labeled { types, label: label_of(card, p), value, preferred }
        })
        .filter(|l| !l.value.is_empty())
        .collect()
}

fn address_of(card: &Component, p: &Property) -> Address {
    let parts = split_unescaped(&p.value, ';');
    let part = |i: usize| parts.get(i).cloned().unwrap_or_default();
    let (types, _) = types_of(p);
    Address {
        types,
        label: label_of(card, p),
        po_box: part(0),
        extended: part(1),
        street: part(2),
        city: part(3),
        region: part(4),
        postcode: part(5),
        country: part(6),
    }
}

/// Removes the properties of these names and the labels grouped with them.
fn drop_labels(card: &mut Component, names: &[&str]) {
    let groups = card.remove(names);
    card.props.retain(|p| !(p.name == "X-ABLABEL" && groups.iter().any(|g| g.eq_ignore_ascii_case(&p.group))));
}

fn set_labeled(card: &mut Component, name: &str, values: &[Labeled]) {
    drop_labels(card, &[name]);
    for l in values {
        push_labeled(card, name, &l.types, &l.label, l.preferred, crate::vobject::escape(&l.value));
    }
}

/// Appends a property with its kinds, and a custom label as Apple writes
/// one (a group shared with an `X-ABLabel`), which every client keeps.
fn push_labeled(card: &mut Component, name: &str, types: &[String], label: &str, preferred: bool, value: String) {
    let mut p = Property::new(name, value);
    let mut ts: Vec<String> = types.iter().map(|t| t.to_ascii_uppercase()).collect();
    if name == "EMAIL" {
        ts.insert(0, "INTERNET".into());
    }
    if preferred {
        ts.push("PREF".into());
    }
    if !ts.is_empty() {
        p.params.push(("TYPE".into(), ts));
    }
    if !label.is_empty() {
        let group = next_group(card);
        p.group = group.clone();
        card.props.push(p);
        let mut l = Property::new("X-ABLABEL", crate::vobject::escape(label));
        l.group = group;
        card.props.push(l);
    } else {
        card.props.push(p);
    }
}

/// The first `itemN` group no property uses.
fn next_group(card: &Component) -> String {
    (1..)
        .map(|n| format!("item{n}"))
        .find(|g| !card.props.iter().any(|p| p.group.eq_ignore_ascii_case(g)))
        .expect("an unused group exists")
}

/// BDAY as `YYYY-MM-DD` or `--MM-DD`, from the forms clients write
/// (`19900402`, `1990-04-02`, `--0402`, `1990-04-02T00:00:00Z`, Apple's
/// `1604-04-02` for no year).
fn birthday_of(raw: &str) -> String {
    let date = raw.split('T').next().unwrap_or("").trim();
    let digits: String = date.chars().filter(char::is_ascii_digit).collect();
    if date.starts_with("--") && digits.len() == 4 {
        return format!("--{}-{}", &digits[0..2], &digits[2..4]);
    }
    if digits.len() == 8 {
        if &digits[0..4] == "1604" {
            return format!("--{}-{}", &digits[4..6], &digits[6..8]);
        }
        return format!("{}-{}-{}", &digits[0..4], &digits[4..6], &digits[6..8]);
    }
    String::new()
}

/// A photo's bytes: inline base64 (3.0's `ENCODING=b`, 4.0's data URI).
fn photo_of(p: &Property) -> Vec<u8> {
    let v = p.value.trim();
    let b64 = if let Some(rest) = v.strip_prefix("data:") {
        match rest.split_once(";base64,") {
            Some((_, data)) => data,
            None => return Vec::new(),
        }
    } else if p.param("ENCODING").iter().any(|e| e.eq_ignore_ascii_case("b") || e.eq_ignore_ascii_case("base64")) {
        v
    } else {
        return Vec::new();
    };
    let clean: String = b64.chars().filter(|c| !c.is_whitespace()).collect();
    B64.decode(clean).unwrap_or_default()
}

fn photo_prop(bytes: &[u8], v4: bool) -> Property {
    let png = bytes.starts_with(&[0x89, b'P', b'N', b'G']);
    let data = B64.encode(bytes);
    if v4 {
        Property::new("PHOTO", format!("data:image/{};base64,{data}", if png { "png" } else { "jpeg" }))
    } else {
        Property::new("PHOTO", data)
            .with_param("ENCODING", &["b"])
            .with_param("TYPE", &[if png { "PNG" } else { "JPEG" }])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vobject::{parse, write};

    const APPLE: &str = "BEGIN:VCARD\r\nVERSION:3.0\r\nPRODID:-//Apple Inc.//iPhone OS 18.0//EN\r\nN:Lovelace;Ada;Augusta;;\r\nFN:Ada Lovelace\r\nORG:Analytical Engines;Research\r\nitem1.TEL;type=CELL;type=VOICE;type=pref:+44 20 7946 0000\r\nTEL;TYPE=WORK,FAX:+44 20 7946 0001\r\nitem2.EMAIL;type=INTERNET:ada@example.com\r\nitem2.X-ABLabel:_$!<Other>!$_\r\nitem3.ADR;type=HOME:;;12 St James\\'s Square;London;;SW1Y 4JH;United Kingdom\r\nBDAY;VALUE=date:1815-12-10\r\nX-SOCIALPROFILE;type=twitter:x-apple:ada\r\nCATEGORIES:Family,Friends\r\nUID:ada-1\r\nEND:VCARD\r\n";

    fn card(s: &str) -> Component {
        parse(s).unwrap().remove(0)
    }

    #[test]
    fn reads_an_apple_card() {
        let c = Contact::read(&card(APPLE));
        assert_eq!(c.uid, "ada-1");
        assert_eq!(c.name.family, "Lovelace");
        assert_eq!(c.name.additional, "Augusta");
        assert_eq!((c.organization.as_str(), c.department.as_str()), ("Analytical Engines", "Research"));
        assert_eq!(
            c.phones[0],
            Labeled { types: vec!["cell".into()], label: "".into(), value: "+44 20 7946 0000".into(), preferred: true }
        );
        assert_eq!(c.phones[1].types, vec!["work", "fax"]);
        assert_eq!(c.emails[0].label, "Other");
        assert_eq!(c.addresses[0].city, "London");
        assert_eq!(c.birthday, "1815-12-10");
        assert_eq!(c.categories, vec!["Family", "Friends"]);
    }

    #[test]
    fn an_edit_rewrites_only_what_changed() {
        let mut tree = card(APPLE);
        let mut c = Contact::read(&tree);
        c.phones[1].value = "+44 20 7946 0002".into();
        c.apply(&mut tree);
        let out = write(&tree);
        assert!(out.contains("X-SOCIALPROFILE;TYPE=twitter:x-apple:ada"), "unknown lines stay: {out}");
        assert!(out.contains("item3.ADR;TYPE=HOME:"), "the untouched address keeps its group");
        assert!(out.contains("+44 20 7946 0002"));
        assert!(out.contains("ORG:Analytical Engines;Research"));
        assert_eq!(Contact::read(&tree), c, "reads back as edited");
    }

    #[test]
    fn a_new_card_round_trips() {
        let c = Contact {
            uid: "u1".into(),
            name: Name { given: "Grace".into(), family: "Hopper".into(), ..Default::default() },
            phones: vec![Labeled { types: vec!["cell".into()], value: "+1 555 0100".into(), ..Default::default() }],
            emails: vec![Labeled { label: "Navy".into(), value: "grace@example.com".into(), ..Default::default() }],
            birthday: "--12-09".into(),
            note: "line one\nline; two, three".into(),
            photo: vec![0xff, 0xd8, 0xff, 0xe0, 1, 2, 3],
            ..Default::default()
        };
        let tree = c.to_new_card();
        let text = write(&tree);
        assert!(text.contains("FN:Grace Hopper"));
        let back = Contact::read(&parse(&text).unwrap()[0]);
        assert_eq!(back, Contact { formatted_name: "Grace Hopper".into(), ..c });
    }

    #[test]
    fn birthdays_in_every_form() {
        assert_eq!(birthday_of("19900402"), "1990-04-02");
        assert_eq!(birthday_of("--0402"), "--04-02");
        assert_eq!(birthday_of("1604-04-02"), "--04-02");
        assert_eq!(birthday_of("1990-04-02T00:00:00Z"), "1990-04-02");
        assert_eq!(birthday_of("soon"), "");
    }

    #[test]
    fn a_conflict_keeps_both_sides_changes() {
        let base = Contact::read(&card(APPLE));
        let mut local = base.clone();
        local.note = "met at the RS".into();
        local.title = "Countess".into();
        let mut server = base.clone();
        server.title = "Mathematician".into();
        server.nickname = "Ada".into();
        let m = Contact::merge(&base, &local, &server);
        assert_eq!(m.note, "met at the RS");
        assert_eq!(m.nickname, "Ada", "Hearth's change stays");
        assert_eq!(m.title, "Countess", "both changed: the phone's edit wins");
    }

    #[test]
    fn vcard4_photos_are_data_uris() {
        let mut tree = card("BEGIN:VCARD\r\nVERSION:4.0\r\nFN:X\r\nEND:VCARD\r\n");
        let mut c = Contact::read(&tree);
        c.photo = vec![0x89, b'P', b'N', b'G', 9];
        c.apply(&mut tree);
        assert!(tree.prop("PHOTO").unwrap().value.starts_with("data:image/png;base64,"));
        assert_eq!(Contact::read(&tree).photo, c.photo);
    }
}
