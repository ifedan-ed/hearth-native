//! A page's co-editing state: the Yjs document the web editor keeps
//! (`@tiptap/y-tiptap` over Yjs), held here with yrs, Yjs's Rust
//! implementation, so a phone's edits are Yjs updates that merge with the
//! web's in any order, as two browsers' do (Hearth's
//! internal/notes/collab.go relays them; docs/notes-v2.md in Hearth, B1).
//!
//! The mapping is y-tiptap's, exactly (tools/notes/fixtures.mjs proves it
//! both ways with the web's own libraries):
//!   - the document is the XML fragment `default`;
//!   - an element node is an XmlElement named by its type, with each
//!     attribute that is not null as an attribute of any JSON value;
//!   - the text nodes side by side in a node are one XmlText, each run
//!     formatted with its marks: the mark's type as the key, its
//!     attributes (an object, `{}` for none) as the value;
//!   - inline nodes that are not text (a hard break, a Markdown chip) are
//!     XmlElements between the XmlTexts.
//!
//! Offsets are UTF-16 code units, as in Yjs (and in the apps' strings:
//! Swift's NSString and Kotlin's String count the same units).

use crate::doc::{Attrs, Mark, Node};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use yrs::types::text::YChange;
use yrs::updates::decoder::Decode;
use yrs::updates::encoder::Encode;
use yrs::{
    Any, Doc, GetString, OffsetKind, Options, ReadTxn, StateVector, Text, Transact, TransactionMut, Update, Xml,
    XmlElementPrelim, XmlElementRef, XmlFragment, XmlFragmentRef, XmlOut, XmlTextPrelim, XmlTextRef,
};

/// The name of the fragment the web editor binds (`field: 'default'`).
pub const FIELD: &str = "default";

/// A state that cannot be read (not a Yjs update).
#[derive(Debug, thiserror::Error)]
#[error("co-editing state: {0}")]
pub struct StateError(pub String);

/// One page's Yjs document.
pub struct YPage {
    doc: Doc,
    frag: XmlFragmentRef,
}

impl Default for YPage {
    fn default() -> Self {
        Self::new()
    }
}

impl YPage {
    /// An empty document with a new client id (each open page on each
    /// device writes as a client of its own, as each browser tab does).
    pub fn new() -> Self {
        let doc = Doc::with_options(Options { offset_kind: OffsetKind::Utf16, ..Options::default() });
        let frag = doc.get_or_insert_xml_fragment(FIELD);
        YPage { doc, frag }
    }

    /// The document from a whole state (Hearth's `ystate`, or one kept on
    /// the device).
    pub fn from_state(state: &[u8]) -> Result<Self, StateError> {
        let p = Self::new();
        p.apply(state)?;
        Ok(p)
    }

    /// Applies an update (another editor's, or a whole state); an empty
    /// one ([`YPage::reconcile`]'s "nothing changed") is nothing.
    pub fn apply(&self, update: &[u8]) -> Result<(), StateError> {
        if update.is_empty() {
            return Ok(());
        }
        let u = Update::decode_v1(update).map_err(|e| StateError(e.to_string()))?;
        let mut txn = self.doc.transact_mut();
        txn.apply_update(u).map_err(|e| StateError(e.to_string()))
    }

    /// Whether updates are waiting for others they depend on (applied
    /// out of order, their predecessors not here yet).
    pub fn has_missing(&self) -> bool {
        let txn = self.doc.transact();
        txn.has_missing_updates()
    }

    /// The whole state, as one update (what a save sends and the device
    /// keeps).
    pub fn state(&self) -> Vec<u8> {
        self.doc.transact().encode_state_as_update_v1(&StateVector::default())
    }

    /// The state vector: which clients' edits up to which clock are here.
    pub fn state_vector(&self) -> Vec<u8> {
        self.doc.transact().state_vector().encode_v1()
    }

    /// What this document holds beyond the state vector `sv` (empty:
    /// from nothing), as one update.
    pub fn diff_since(&self, sv: &[u8]) -> Vec<u8> {
        let sv = StateVector::decode_v1(sv).unwrap_or_default();
        self.doc.transact().encode_state_as_update_v1(&sv)
    }

    /// Whether this document holds everything the state vector `sv`
    /// describes (a base the device built its edits on). When it does not,
    /// the device's edits name items this document never had: Hearth
    /// started a new state (an outside change), and the edits must be
    /// merged as text instead (docs/notes-v2.md, B1 rule 3).
    pub fn covers(&self, sv: &[u8]) -> bool {
        let Ok(base) = StateVector::decode_v1(sv) else { return false };
        let mine = self.doc.transact().state_vector();
        base.iter().all(|(client, clock)| mine.get(client) >= *clock)
    }

    /// Writes `doc`'s children into this (empty) document, as the web's
    /// `prosemirrorJSONToYDoc` does. Answers the update.
    pub fn seed(&self, doc: &Node) -> Vec<u8> {
        let mut txn = self.doc.transact_mut();
        write_children(&mut txn, &Parent::Fragment(self.frag.clone()), 0, &doc.content);
        txn.encode_update_v1()
    }

    /// The document as the web editor reads it (`yDocToProsemirrorJSON`),
    /// in its normalised form.
    pub fn read(&self) -> Node {
        let txn = self.doc.transact();
        let content = read_children(&txn, self.frag.children(&txn));
        Node::elem("doc", Attrs::new(), content).normalized()
    }

    /// Changes this document from `current` (what it holds, as [`read`]
    /// answers) to `target`, touching only what differs: equal nodes at
    /// both ends are left alone, nodes of the same type are changed in
    /// place (attributes set, text edited by its common ends), so another
    /// editor's concurrent edits elsewhere, even in the same paragraph,
    /// merge. Answers the update (empty when nothing changed).
    ///
    /// [`read`]: YPage::read
    pub fn reconcile(&self, current: &Node, target: &Node) -> Vec<u8> {
        self.reconcile_top(0, &current.content, &target.content)
    }

    /// [`YPage::reconcile`] for a run of the document's top-level nodes:
    /// those from `at` on, `current` now, become `target` (the rest of the
    /// document is not looked at: a keystroke costs the nodes around it,
    /// not the page).
    pub fn reconcile_top(&self, at: u32, current: &[Node], target: &[Node]) -> Vec<u8> {
        if current == target {
            return Vec::new();
        }
        let mut txn = self.doc.transact_mut();
        reconcile_at(&mut txn, &Parent::Fragment(self.frag.clone()), at, current, target);
        txn.encode_update_v1()
    }
}

/// Where children go: the document's fragment or an element.
#[derive(Clone)]
enum Parent {
    Fragment(XmlFragmentRef),
    Element(XmlElementRef),
}

impl Parent {
    fn insert_elem(&self, txn: &mut TransactionMut, at: u32, tag: &str) -> XmlElementRef {
        match self {
            Parent::Fragment(f) => f.insert(txn, at, XmlElementPrelim::empty(tag)),
            Parent::Element(e) => e.insert(txn, at, XmlElementPrelim::empty(tag)),
        }
    }
    fn insert_text(&self, txn: &mut TransactionMut, at: u32) -> XmlTextRef {
        match self {
            Parent::Fragment(f) => f.insert(txn, at, XmlTextPrelim::new("")),
            Parent::Element(e) => e.insert(txn, at, XmlTextPrelim::new("")),
        }
    }
    fn remove(&self, txn: &mut TransactionMut, at: u32, len: u32) {
        match self {
            Parent::Fragment(f) => f.remove_range(txn, at, len),
            Parent::Element(e) => e.remove_range(txn, at, len),
        }
    }
    fn get<T: ReadTxn>(&self, txn: &T, at: u32) -> Option<XmlOut> {
        match self {
            Parent::Fragment(f) => f.get(txn, at),
            Parent::Element(e) => e.get(txn, at),
        }
    }
}

/// A node's children as Yjs holds them: an element per element node, one
/// text per run of text nodes side by side.
#[derive(Debug, PartialEq)]
enum Item<'a> {
    Elem(&'a Node),
    Text(&'a [Node]),
}

fn items(nodes: &[Node]) -> Vec<Item<'_>> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < nodes.len() {
        if nodes[i].is_text() {
            let start = i;
            while i < nodes.len() && nodes[i].is_text() {
                i += 1;
            }
            out.push(Item::Text(&nodes[start..i]));
        } else {
            out.push(Item::Elem(&nodes[i]));
            i += 1;
        }
    }
    out
}

fn write_children(txn: &mut TransactionMut, parent: &Parent, at: u32, nodes: &[Node]) {
    for (k, it) in items(nodes).into_iter().enumerate() {
        write_item(txn, parent, at + k as u32, &it);
    }
}

fn write_item(txn: &mut TransactionMut, parent: &Parent, at: u32, it: &Item<'_>) {
    match it {
        Item::Elem(n) => {
            let e = parent.insert_elem(txn, at, &n.kind);
            for (k, v) in &n.attrs {
                e.insert_attribute(txn, k.as_str(), to_any(v));
            }
            write_children(txn, &Parent::Element(e), 0, &n.content);
        }
        Item::Text(runs) => {
            let t = parent.insert_text(txn, at);
            let mut pos = 0;
            for r in runs.iter() {
                let s = r.text.as_deref().unwrap_or("");
                t.insert_with_attributes(txn, pos, s, mark_attrs(&r.marks));
                pos += utf16_len(s);
            }
        }
    }
}

fn read_children<T: ReadTxn>(txn: &T, children: impl Iterator<Item = XmlOut>) -> Vec<Node> {
    let mut out = Vec::new();
    for c in children {
        match c {
            XmlOut::Element(e) => out.push(read_elem(txn, &e)),
            XmlOut::Text(t) => out.extend(read_text(txn, &t)),
            XmlOut::Fragment(_) => {}
        }
    }
    out
}

fn read_elem<T: ReadTxn>(txn: &T, e: &XmlElementRef) -> Node {
    let mut attrs = Attrs::new();
    for (k, v) in e.attributes(txn) {
        if let yrs::Out::Any(a) = v {
            let j = to_json(&a);
            if !j.is_null() {
                attrs.insert(k.to_string(), j);
            }
        }
    }
    Node::elem(e.tag(), attrs, read_children(txn, e.children(txn)))
}

fn read_text<T: ReadTxn>(txn: &T, t: &XmlTextRef) -> Vec<Node> {
    let mut out = Vec::new();
    for d in t.diff(txn, YChange::identity) {
        let yrs::Out::Any(Any::String(s)) = d.insert else { continue };
        let mut marks: Vec<Mark> =
            d.attributes.map(|a| a.iter().filter_map(|(k, v)| mark_of(k, v)).collect()).unwrap_or_default();
        marks.sort();
        out.push(Node::text(&s, marks));
    }
    out
}

/// A text attribute as a mark: y-tiptap names an overlapping mark
/// `type--hash`; the hash is not part of the mark. A null value is a
/// mark taken off.
fn mark_of(key: &str, v: &Any) -> Option<Mark> {
    if matches!(v, Any::Null | Any::Undefined) {
        return None;
    }
    let kind = key.split("--").next().unwrap_or(key).to_string();
    let mut attrs = BTreeMap::new();
    if let Any::Map(m) = v {
        for (k, x) in m.iter() {
            match x {
                Any::Null | Any::Undefined => {}
                Any::String(s) => {
                    attrs.insert(k.clone(), s.to_string());
                }
                other => {
                    attrs.insert(k.clone(), to_json(other).to_string());
                }
            }
        }
    }
    Some(Mark { kind, attrs })
}

fn mark_attrs(marks: &[Mark]) -> yrs::types::Attrs {
    marks.iter().map(|m| (Arc::from(m.kind.as_str()), mark_value(m))).collect()
}

fn mark_value(m: &Mark) -> Any {
    let map: HashMap<String, Any> = m.attrs.iter().map(|(k, v)| (k.clone(), Any::String(v.as_str().into()))).collect();
    Any::Map(Arc::new(map))
}

/// The UTF-16 length of `s` (Yjs's unit).
pub fn utf16_len(s: &str) -> u32 {
    s.encode_utf16().count() as u32
}

fn to_any(v: &Value) -> Any {
    match v {
        Value::Null => Any::Null,
        Value::Bool(b) => Any::Bool(*b),
        Value::Number(n) => match n.as_i64() {
            Some(i) => Any::from(i),
            None => Any::from(n.as_f64().unwrap_or(0.0)),
        },
        Value::String(s) => Any::String(s.as_str().into()),
        Value::Array(a) => Any::Array(a.iter().map(to_any).collect::<Vec<_>>().into()),
        Value::Object(o) => Any::Map(Arc::new(o.iter().map(|(k, v)| (k.clone(), to_any(v))).collect())),
    }
}

fn to_json(a: &Any) -> Value {
    match a {
        Any::Null | Any::Undefined => Value::Null,
        Any::Bool(b) => Value::Bool(*b),
        Any::Number(n) => match n {
            yrs::any::Number::Int(i) => Value::from(*i),
            yrs::any::Number::Float(f) => {
                // Yjs writes a whole number as an integer only up to 31
                // bits; a JSON number read back the same either way.
                if f.fract() == 0.0 && f.abs() < 9.0e15 { Value::from(*f as i64) } else { Value::from(*f) }
            }
        },
        Any::String(s) => Value::String(s.to_string()),
        Any::Buffer(b) => Value::Array(b.iter().map(|x| Value::from(*x)).collect()),
        Any::Array(a) => Value::Array(a.iter().map(to_json).collect()),
        Any::Map(m) => Value::Object(m.iter().map(|(k, v)| (k.clone(), to_json(v))).collect()),
    }
}

/// Changes `parent`'s children from `cur` to `want` (see YPage::reconcile).
fn reconcile_children(txn: &mut TransactionMut, parent: &Parent, cur: &[Node], want: &[Node]) {
    reconcile_at(txn, parent, 0, cur, want)
}

/// [`reconcile_children`] for the children from index `base` on (`cur`
/// being what is there).
fn reconcile_at(txn: &mut TransactionMut, parent: &Parent, base: u32, cur: &[Node], want: &[Node]) {
    let a = items(cur);
    let b = items(want);
    // Equal items at the start and the end stay as they are.
    let mut head = 0;
    while head < a.len() && head < b.len() && a[head] == b[head] {
        head += 1;
    }
    let mut tail = 0;
    while tail < a.len() - head && tail < b.len() - head && a[a.len() - 1 - tail] == b[b.len() - 1 - tail] {
        tail += 1;
    }
    let (am, bm) = (&a[head..a.len() - tail], &b[head..b.len() - tail]);
    // In the middle, items of the same kind at the same place are
    // changed in place; the rest are replaced.
    let paired = am.len().min(bm.len());
    let mut k = 0;
    while k < paired && same_shape(&am[k], &bm[k]) {
        let at = base + (head + k) as u32;
        match (parent.get(txn, at), &am[k], &bm[k]) {
            (Some(XmlOut::Element(e)), Item::Elem(x), Item::Elem(y)) => {
                for key in x.attrs.keys() {
                    if !y.attrs.contains_key(key) {
                        e.remove_attribute(txn, key);
                    }
                }
                for (key, v) in &y.attrs {
                    if x.attrs.get(key) != Some(v) {
                        e.insert_attribute(txn, key.as_str(), to_any(v));
                    }
                }
                reconcile_children(txn, &Parent::Element(e), &x.content, &y.content);
            }
            (Some(XmlOut::Text(t)), Item::Text(x), Item::Text(y)) => edit_text(txn, &t, x, y),
            // The document is not what `cur` says: replace from here.
            _ => break,
        }
        k += 1;
    }
    let at = base + (head + k) as u32;
    let gone = (am.len() - k) as u32;
    if gone > 0 {
        parent.remove(txn, at, gone);
    }
    for (j, it) in bm[k..].iter().enumerate() {
        write_item(txn, parent, at + j as u32, it);
    }
}

/// Two items that can be changed one into the other in place: texts, or
/// elements of the same type.
fn same_shape(a: &Item<'_>, b: &Item<'_>) -> bool {
    match (a, b) {
        (Item::Text(_), Item::Text(_)) => true,
        (Item::Elem(x), Item::Elem(y)) => x.kind == y.kind,
        _ => false,
    }
}

/// One UTF-16 unit of a text with the marks on it.
type Unit<'a> = (u16, &'a [Mark]);

fn units(runs: &[Node]) -> Vec<Unit<'_>> {
    let mut out = Vec::new();
    for r in runs {
        for u in r.text.as_deref().unwrap_or("").encode_utf16() {
            out.push((u, r.marks.as_slice()));
        }
    }
    out
}

/// Edits a text from the runs `x` to the runs `y`: the common start and
/// end stay; in between, when only marks changed the range is formatted,
/// else it is deleted and the new runs inserted. Typing a letter is
/// therefore one insert of one letter, which merges with another editor's
/// typing in the same line.
fn edit_text(txn: &mut TransactionMut, t: &XmlTextRef, x: &[Node], y: &[Node]) {
    let (a, b) = (units(x), units(y));
    let mut head = 0;
    while head < a.len() && head < b.len() && a[head] == b[head] {
        head += 1;
    }
    let mut tail = 0;
    while tail < a.len() - head && tail < b.len() - head && a[a.len() - 1 - tail] == b[b.len() - 1 - tail] {
        tail += 1;
    }
    // Never split a character of two units (an emoji): the common ends
    // stop before a pair that one side breaks.
    while head > 0 && is_high(a[head - 1].0) {
        head -= 1;
    }
    while tail > 0 && is_low(a[a.len() - tail].0) {
        tail -= 1;
    }
    let (am, bm) = (&a[head..a.len() - tail], &b[head..b.len() - tail]);
    if am.len() == bm.len() && am.iter().zip(bm).all(|(p, q)| p.0 == q.0) {
        // The same letters with other marks: format each stretch.
        let mut i = 0;
        while i < bm.len() {
            let mut j = i;
            while j < bm.len() && bm[j].1 == bm[i].1 && am[j].1 == am[i].1 {
                j += 1;
            }
            if am[i].1 != bm[i].1 {
                let mut attrs = mark_attrs(bm[i].1);
                for m in am[i].1 {
                    if !bm[i].1.iter().any(|n| n.kind == m.kind) {
                        attrs.insert(Arc::from(m.kind.as_str()), Any::Null);
                    }
                }
                t.format(txn, (head + i) as u32, (j - i) as u32, attrs);
            }
            i = j;
        }
        return;
    }
    if !am.is_empty() {
        t.remove_range(txn, head as u32, am.len() as u32);
    }
    // The new middle, run by run (stretches with the same marks).
    let mut i = 0;
    let mut pos = head as u32;
    while i < bm.len() {
        let mut j = i;
        while j < bm.len() && bm[j].1 == bm[i].1 {
            j += 1;
        }
        let s = String::from_utf16_lossy(&bm[i..j].iter().map(|u| u.0).collect::<Vec<_>>());
        // Every attribute is named, nulls included: an insert next to a
        // formatted run would otherwise take that run's marks.
        let mut attrs = mark_attrs(bm[i].1);
        for m in a.iter().flat_map(|u| u.1.iter()) {
            attrs.entry(Arc::from(m.kind.as_str())).or_insert(Any::Null);
        }
        t.insert_with_attributes(txn, pos, &s, attrs);
        pos += (j - i) as u32;
        i = j;
    }
}

fn is_high(u: u16) -> bool {
    (0xD800..0xDC00).contains(&u)
}

fn is_low(u: u16) -> bool {
    (0xDC00..0xE000).contains(&u)
}

/// The text of a state's document, for tests and diagnostics.
pub fn debug_text(p: &YPage) -> String {
    let txn = p.doc.transact();
    p.frag.get_string(&txn)
}
