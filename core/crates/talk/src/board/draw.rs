//! Drawing on the call's whiteboard from the phone: the pen, the shapes,
//! words and the eraser, as elements the web's Excalidraw (0.18) takes in
//! as its own. Its reconciliation puts an element into the drawing just as
//! it came, with nothing filled in, so every field its own constructors
//! write is written here (newElement.ts). Each change raises the element's
//! version and gives it a new versionNonce (mutateElement.ts); erasing
//! leaves the element, marked deleted, so that it goes on every device and
//! no older copy brings it back.

use super::{Board, BoardPoint, BoardShape, deleted, frame, num, order, points, shape};
use hearth_core_store::now_ms;
use serde_json::{Value, json};
use std::collections::HashSet;

/// The most one packet carries, as the web's (under LiveKit's limit for a
/// reliable packet).
const LIMIT: usize = 14_000;
/// A shape smaller than this both ways was a touch, not a shape.
const SMALLEST: f64 = 2.0;
/// The web's line width and text size for a new element.
const LINE: f64 = 2.0;
const TEXT: f64 = 20.0;
/// Excalifont, the web's hand: its number in Excalidraw, its line height.
const FONT: u32 = 5;
const LINE_HEIGHT: f64 = 1.25;
/// The digits of Excalidraw's fractional indices, in order.
const DIGITS: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

/// How wide Excalifont's characters are, in thousandths of the text's size:
/// space to `~`. The web draws a text inside its width, so one measured in
/// the phone's own letters was cut off there.
const WIDTHS: [u16; 95] = [
    400, 314, 371, 783, 721, 928, 718, 218, 441, 402, 525, 550, 257, 411, 274, 561, 664, 427, 700, 608, 585, 618, 640,
    558, 636, 629, 264, 298, 550, 550, 550, 466, 829, 676, 761, 629, 780, 707, 661, 780, 573, 545, 569, 613, 543, 766,
    632, 767, 698, 768, 736, 622, 857, 730, 592, 786, 628, 564, 832, 472, 589, 497, 510, 670, 600, 576, 555, 504, 605,
    537, 497, 555, 567, 244, 328, 533, 225, 663, 526, 600, 537, 539, 412, 543, 553, 548, 525, 693, 591, 530, 572, 504,
    299, 544, 669,
];

/// What the person is drawing: the element, and where the finger came down.
#[derive(Debug)]
pub(super) struct Making {
    pub(super) id: String,
    from: BoardPoint,
    /// Others have seen it.
    sent: bool,
}

/// To a hundredth: a finger is no finer, and a stroke's packet is smaller.
fn round(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// How wide a line of words is, in thousandths of the text's size.
fn width(line: &str) -> f64 {
    line.chars()
        .map(|c| match u32::from(c) {
            n @ 32..=126 => f64::from(WIDTHS[n as usize - 32]),
            n if n < 0x1100 => 700.0,
            _ => 1000.0,
        })
        .sum()
}

/// The digits an index's whole part has, by its first letter (the
/// fractional-indexing library Excalidraw uses).
fn whole(index: &str) -> Option<&str> {
    let first = *index.as_bytes().first()?;
    let len = match first {
        b'a'..=b'z' => first - b'a' + 2,
        b'A'..=b'Z' => b'Z' - first + 2,
        _ => return None,
    };
    index.get(..usize::from(len)).filter(|_| index.bytes().all(|b| DIGITS.contains(&b)))
}

/// The index after `last`, so a new element lies over the others: the
/// library's generateKeyBetween(last, null).
fn after(last: &str) -> String {
    let Some(part) = whole(last) else { return "a0".into() };
    let mut digits = part.as_bytes().to_vec();
    for i in (1..digits.len()).rev() {
        let at = DIGITS.iter().position(|d| *d == digits[i]).unwrap_or(0);
        if at + 1 < DIGITS.len() {
            digits[i] = DIGITS[at + 1];
            return String::from_utf8_lossy(&digits).into_owned();
        }
        digits[i] = b'0';
    }
    match digits[0] {
        b'Z' => return "a0".into(),
        b'z' => return format!("{last}V"),
        first => digits[0] = first + 1,
    }
    // From "a" up each letter has a digit more, before it one fewer.
    if digits[0] > b'a' {
        digits.push(b'0')
    } else {
        digits.truncate(digits.len() - 1)
    }
    String::from_utf8_lossy(&digits).into_owned()
}

/// A new version of an element, as Excalidraw marks every change.
fn touch(e: &mut Value) {
    e["version"] = json!(num(e, "version") as i64 + 1);
    e["versionNonce"] = json!(rand::random::<u32>() >> 1);
    e["updated"] = json!(now_ms());
}

/// How far `p` is from the line a to b.
fn to_line(p: BoardPoint, a: BoardPoint, b: BoardPoint) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let long = dx * dx + dy * dy;
    let t = if long == 0.0 { 0.0 } else { (((p.x - a.x) * dx + (p.y - a.y) * dy) / long).clamp(0.0, 1.0) };
    (p.x - a.x - t * dx).hypot(p.y - a.y - t * dy)
}

/// The lines a to b and c to d cross.
fn cross(a: BoardPoint, b: BoardPoint, c: BoardPoint, d: BoardPoint) -> bool {
    let side = |p: BoardPoint, q: BoardPoint, r: BoardPoint| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
    side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0
}

/// `p` is inside the closed outline.
fn inside(p: BoardPoint, outline: &[BoardPoint]) -> bool {
    let mut last = outline[outline.len() - 1];
    let mut inside = false;
    for &q in outline {
        if (q.y > p.y) != (last.y > p.y) && p.x < (last.x - q.x) * (p.y - q.y) / (last.y - q.y) + q.x {
            inside = !inside;
        }
        last = q;
    }
    inside
}

/// An element's line as drawn, turned as it is: closed for a shape (its
/// first point again at the end).
fn outline(e: &Value) -> Vec<BoardPoint> {
    let drawn = points(e);
    let (x, y, w, h) = frame(e, &drawn);
    let at = |u: f64, v: f64| BoardPoint { x: x + w * u, y: y + h * v };
    let line = if !drawn.is_empty() {
        drawn
    } else {
        match e.get("type").and_then(Value::as_str) {
            Some("diamond") => vec![at(0.5, 0.0), at(1.0, 0.5), at(0.5, 1.0), at(0.0, 0.5), at(0.5, 0.0)],
            Some("ellipse") => (0..=32)
                .map(|i| {
                    let (sin, cos) = (f64::from(i) * std::f64::consts::TAU / 32.0).sin_cos();
                    at(0.5 + cos / 2.0, 0.5 + sin / 2.0)
                })
                .collect(),
            _ => vec![at(0.0, 0.0), at(1.0, 0.0), at(1.0, 1.0), at(0.0, 1.0), at(0.0, 0.0)],
        }
    };
    let (sin, cos) = num(e, "angle").sin_cos();
    let centre = at(0.5, 0.5);
    line.into_iter()
        .map(|p| {
            let (dx, dy) = (p.x - centre.x, p.y - centre.y);
            BoardPoint { x: centre.x + dx * cos - dy * sin, y: centre.y + dx * sin + dy * cos }
        })
        .collect()
}

/// The eraser, moved from `a` to `b`, touches the element: its line, or
/// anywhere on words and filled shapes (as the web's).
fn touches(e: &Value, a: BoardPoint, b: BoardPoint, reach: f64) -> bool {
    let line = outline(e);
    let kind = e.get("type").and_then(Value::as_str).unwrap_or("");
    let filled = e.get("backgroundColor").and_then(Value::as_str).is_some_and(|c| !matches!(c, "" | "transparent"));
    let solid = match kind {
        "line" | "arrow" | "freedraw" => false,
        "rectangle" | "ellipse" | "diamond" => filled,
        _ => true,
    };
    if solid && (inside(a, &line) || inside(b, &line)) {
        return true;
    }
    let reach = reach + num(e, "strokeWidth") / 2.0;
    let near = |c: BoardPoint, d: BoardPoint| {
        cross(a, b, c, d) || to_line(a, c, d).min(to_line(b, c, d)).min(to_line(c, a, b)).min(to_line(d, a, b)) <= reach
    };
    match line[..] {
        [only] => near(only, only),
        _ => line.windows(2).any(|w| near(w[0], w[1])),
    }
}

/// Elements as packets of kind `t`, each under [`LIMIT`]; a stroke too long
/// for one is thinned (every other point) until it fits, as the web does.
fn packets(t: &str, els: Vec<Value>) -> Vec<Vec<u8>> {
    let pack = |part: &[String]| format!(r#"{{"t":"{t}","els":[{}]}}"#, part.join(",")).into_bytes();
    let (mut out, mut part, mut size) = (Vec::new(), Vec::new(), 0);
    for mut e in els {
        let mut s = e.to_string();
        while s.len() > LIMIT - 64
            && let Some(ps) = e.get_mut("points").and_then(Value::as_array_mut).filter(|ps| ps.len() > 2)
        {
            let last = ps.len() - 1;
            let mut i = 0;
            ps.retain(|_| {
                i += 1;
                (i - 1) % 2 == 0 || i - 1 == last
            });
            s = e.to_string();
        }
        if s.len() > LIMIT - 64 {
            continue;
        }
        if size + s.len() > LIMIT - 64 && !part.is_empty() {
            out.push(pack(&part));
            part.clear();
            size = 0;
        }
        size += s.len() + 1;
        part.push(s);
    }
    if !part.is_empty() {
        out.push(pack(&part));
    }
    out
}

impl Board {
    /// The person opens the board: it shows for everyone in the room, who
    /// are sent this packet (None when it is open already).
    pub fn open(&mut self) -> Option<Vec<u8>> {
        if std::mem::replace(&mut self.shown, true) {
            return None;
        }
        (self.closed, self.opener) = (false, true);
        Some(br#"{"t":"o"}"#.to_vec())
    }

    /// The finger came down with a tool: "freedraw" (the pen), "line",
    /// "arrow", "rectangle", "ellipse" or "diamond". Nothing for another.
    pub fn begin(&mut self, kind: &str, colour: &str, at: BoardPoint) {
        self.finish();
        // A new element of the web's has rounded corners and bends: 3 for a
        // rectangle's corners, 2 for the others (Excalidraw's ROUNDNESS).
        let roundness = match kind {
            "freedraw" => Value::Null,
            "rectangle" => json!({"type": 3}),
            "line" | "arrow" | "ellipse" | "diamond" => json!({"type": 2}),
            _ => return,
        };
        let mut e = self.fresh(kind, colour, at, roundness);
        if matches!(kind, "freedraw" | "line" | "arrow") {
            e["points"] = json!([[0.0, 0.0]]);
            e["lastCommittedPoint"] = Value::Null;
        }
        if kind == "freedraw" {
            e["pressures"] = json!([]);
            e["simulatePressure"] = json!(true);
        }
        if matches!(kind, "line" | "arrow") {
            e["startBinding"] = Value::Null;
            e["endBinding"] = Value::Null;
            e["startArrowhead"] = Value::Null;
            e["endArrowhead"] = if kind == "arrow" { json!("arrow") } else { Value::Null };
        }
        if kind == "arrow" {
            e["elbowed"] = json!(false);
        }
        let id = order(&e).1.to_string();
        self.els.insert(id.clone(), e);
        self.making = Some(Making { id, from: at, sent: false });
    }

    /// The finger moved, through these points.
    pub fn extend(&mut self, through: &[BoardPoint]) {
        let (Some(m), Some(to)) = (&self.making, through.last()) else { return };
        let Some(e) = self.els.get_mut(&m.id).filter(|e| !deleted(e)) else {
            // Someone erased it, or cleared the board, meanwhile.
            self.making = None;
            return;
        };
        let (dx, dy) = (round(to.x - m.from.x), round(to.y - m.from.y));
        match e["type"].as_str().unwrap_or("") {
            "freedraw" => {
                if let Some(ps) = e["points"].as_array_mut() {
                    for p in through {
                        let p = json!([round(p.x - m.from.x), round(p.y - m.from.y)]);
                        if ps.last() != Some(&p) {
                            ps.push(p);
                        }
                    }
                }
                let (_, _, w, h) = frame(e, &points(e));
                e["width"] = json!(round(w));
                e["height"] = json!(round(h));
            }
            "line" | "arrow" => {
                e["points"] = json!([[0.0, 0.0], [dx, dy]]);
                e["width"] = json!(dx.abs());
                e["height"] = json!(dy.abs());
            }
            _ => {
                e["x"] = json!(round(m.from.x.min(to.x)));
                e["y"] = json!(round(m.from.y.min(to.y)));
                e["width"] = json!(dx.abs());
                e["height"] = json!(dy.abs());
            }
        }
        touch(e);
        self.unsent.insert(m.id.clone());
    }

    /// What the person is drawing now, over the rest of the board.
    pub fn drawing(&self) -> Option<BoardShape> {
        shape(self.els.get(&self.making.as_ref()?.id).filter(|e| !deleted(e))?)
    }

    /// The finger came up. A touch of the pen is a dot; a touch with a
    /// shape is nothing.
    pub fn finish(&mut self) {
        let Some(m) = self.making.take() else { return };
        let Some(e) = self.els.get_mut(&m.id).filter(|e| !deleted(e)) else { return };
        if e["type"] == "freedraw" {
            if let Some(ps) = e["points"].as_array_mut() {
                // Excalidraw's dot: a stroke of two points that differ.
                if ps.len() == 1 {
                    ps.push(json!([0.0001, 0.0001]));
                }
                let last = ps.last().cloned();
                e["lastCommittedPoint"] = json!(last);
            }
        } else if num(e, "width").max(num(e, "height")) < SMALLEST {
            return self.drop_made(&m);
        }
        touch(e);
        self.unsent.insert(m.id);
    }

    /// What was begun was no drawing (a second finger came down to move
    /// the board).
    pub fn cancel(&mut self) {
        if let Some(m) = self.making.take() {
            self.drop_made(&m);
        }
    }

    /// Puts words on the board, their first line's middle at `at`. False
    /// for none.
    pub fn write(&mut self, words: &str, colour: &str, at: BoardPoint) -> bool {
        let words = words.replace("\r\n", "\n").replace('\t', "        ");
        let words = words.trim_end();
        if words.trim().is_empty() {
            return false;
        }
        let at = BoardPoint { x: at.x, y: at.y - TEXT * LINE_HEIGHT / 2.0 };
        let mut e = self.fresh("text", colour, at, Value::Null);
        let lines = words.split('\n');
        e["height"] = json!(lines.clone().count() as f64 * TEXT * LINE_HEIGHT);
        e["width"] = json!(round(lines.map(width).fold(0.0, f64::max) * TEXT / 1000.0));
        for (k, v) in [
            ("text", json!(words)),
            ("originalText", json!(words)),
            ("fontSize", json!(TEXT)),
            ("fontFamily", json!(FONT)),
            ("textAlign", json!("left")),
            ("verticalAlign", json!("top")),
            ("containerId", Value::Null),
            ("autoResize", json!(true)),
            ("lineHeight", json!(LINE_HEIGHT)),
        ] {
            e[k] = v;
        }
        let id = order(&e).1.to_string();
        self.els.insert(id.clone(), e);
        self.unsent.insert(id);
        true
    }

    /// The eraser went from `a` to `b`: what it touched goes for everyone,
    /// with the rest of its group, and words with the shape they are in
    /// (the web's eraser); what is locked stays. `reach` is half the
    /// eraser's width. True when something went.
    pub fn erase(&mut self, a: BoardPoint, b: BoardPoint, reach: f64) -> bool {
        let locked = |e: &Value| e.get("locked").and_then(Value::as_bool).unwrap_or(false);
        let group = |e: &Value| e.get("groupIds").and_then(Value::as_array).and_then(|g| g.last()).cloned();
        let holder = |e: &Value| e.get("containerId").and_then(Value::as_str).map(String::from);
        let present = self.present();
        let hit: Vec<&Value> = present.iter().copied().filter(|e| !locked(e) && touches(e, a, b, reach)).collect();
        let groups: Vec<Value> = hit.iter().filter_map(|e| group(e)).collect();
        let mut gone: HashSet<String> = hit.iter().map(|e| order(e).1.to_string()).collect();
        for e in &present {
            if group(e).is_some_and(|g| groups.contains(&g)) {
                gone.insert(order(e).1.to_string());
            }
        }
        for e in &present {
            if let Some(shape) = holder(e)
                && (gone.contains(order(e).1) || gone.contains(&shape))
            {
                gone.insert(order(e).1.to_string());
                gone.insert(shape);
            }
        }
        for id in &gone {
            self.delete(id);
        }
        !gone.is_empty()
    }

    /// The packets with what changed here since they were last taken, for
    /// the app to send to the room.
    pub fn outgoing(&mut self) -> Vec<Vec<u8>> {
        let ids = std::mem::take(&mut self.unsent);
        if let Some(m) = self.making.as_mut().filter(|m| ids.contains(&m.id)) {
            m.sent = true;
        }
        let mut els: Vec<Value> = ids.iter().filter_map(|id| self.els.get(id).cloned()).collect();
        els.sort_by(|a, b| order(a).cmp(&order(b)));
        packets("e", els)
    }

    /// The packets with the whole board, what was deleted too, for one who
    /// asked, and while it is open the one that shows it (or they would
    /// open it anew and close it for everyone); none while there is nothing
    /// to hand over.
    pub fn handover(&self) -> Vec<Vec<u8>> {
        let mut els: Vec<Value> = self.els.values().cloned().collect();
        els.sort_by(|a, b| order(a).cmp(&order(b)));
        let mut out = packets("s", els);
        if self.shown {
            out.push(br#"{"t":"o"}"#.to_vec());
        }
        out
    }

    /// A new element as Excalidraw's _newElementBase makes one, over all
    /// the others.
    fn fresh(&self, kind: &str, colour: &str, at: BoardPoint, roundness: Value) -> Value {
        let last = self.els.values().map(|e| order(e).0).filter(|i| whole(i).is_some()).max().unwrap_or("");
        json!({
            "id": crate::hex(&rand::random::<[u8; 10]>()),
            "type": kind,
            "x": round(at.x),
            "y": round(at.y),
            "width": 0.0,
            "height": 0.0,
            "angle": 0,
            "strokeColor": colour,
            "backgroundColor": "transparent",
            "fillStyle": "solid",
            "strokeWidth": LINE,
            "strokeStyle": "solid",
            "roughness": 1,
            "opacity": 100,
            "groupIds": [],
            "frameId": null,
            "index": after(last),
            "roundness": roundness,
            "seed": rand::random::<u32>() >> 1,
            "version": 1,
            "versionNonce": rand::random::<u32>() >> 1,
            "isDeleted": false,
            "boundElements": null,
            "updated": now_ms(),
            "link": null,
            "locked": false,
        })
    }

    /// Something begun that came to nothing: gone here, and where others
    /// saw it.
    fn drop_made(&mut self, m: &Making) {
        if m.sent {
            self.delete(&m.id);
        } else {
            self.els.remove(&m.id);
            self.unsent.remove(&m.id);
        }
    }

    /// Marks an element deleted.
    fn delete(&mut self, id: &str) {
        if let Some(e) = self.els.get_mut(id).filter(|e| !deleted(e)) {
            e["isDeleted"] = json!(true);
            touch(e);
            self.unsent.insert(id.to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLACK: &str = "#1e1e1e";

    fn at(x: f64, y: f64) -> BoardPoint {
        BoardPoint { x, y }
    }

    /// The elements of packets, checking each is one the web takes.
    fn els(packets: &[Vec<u8>]) -> Vec<Value> {
        packets
            .iter()
            .flat_map(|p| {
                assert!(p.len() <= LIMIT, "{} bytes", p.len());
                serde_json::from_slice::<Value>(p).unwrap()["els"].as_array().unwrap().clone()
            })
            .collect()
    }

    fn one(board: &mut Board) -> Value {
        let mut all = els(&board.outgoing());
        assert_eq!(all.len(), 1);
        all.remove(0)
    }

    fn keys(e: &Value) -> Vec<&str> {
        let mut k: Vec<&str> = e.as_object().unwrap().keys().map(String::as_str).collect();
        k.sort_unstable();
        k
    }

    fn give(from: &mut Board, to: &mut Board) {
        for p in from.outgoing() {
            to.take(&p);
        }
    }

    /// What newElement.ts of Excalidraw 0.18.1 writes in every element.
    const BASE: [&str; 26] = [
        "angle",
        "backgroundColor",
        "boundElements",
        "fillStyle",
        "frameId",
        "groupIds",
        "height",
        "id",
        "index",
        "isDeleted",
        "link",
        "locked",
        "opacity",
        "roughness",
        "roundness",
        "seed",
        "strokeColor",
        "strokeStyle",
        "strokeWidth",
        "type",
        "updated",
        "version",
        "versionNonce",
        "width",
        "x",
        "y",
    ];

    /// Each kind has exactly the fields the web's own has.
    #[test]
    fn every_kind_is_whole() {
        let line = ["endArrowhead", "endBinding", "lastCommittedPoint", "points", "startArrowhead", "startBinding"];
        for (kind, own) in [
            ("rectangle", vec![]),
            ("ellipse", vec![]),
            ("diamond", vec![]),
            ("freedraw", vec!["lastCommittedPoint", "points", "pressures", "simulatePressure"]),
            ("line", line.to_vec()),
            ("arrow", [&line[..], &["elbowed"]].concat()),
        ] {
            let mut b = Board::new();
            b.begin(kind, BLACK, at(100.0, 80.0));
            b.extend(&[at(60.0, 90.0), at(40.0, 110.0)]);
            b.finish();
            let e = one(&mut b);
            let mut want = [&BASE[..], &own].concat();
            want.sort_unstable();
            assert_eq!(keys(&e), want, "{kind}");
            assert_eq!((e["type"].as_str(), e["strokeColor"].as_str()), (Some(kind), Some(BLACK)));
            assert_eq!((num(&e, "width"), num(&e, "height")), (60.0, 30.0), "{kind}");
            // A shape's corner is its top left; a line starts where the
            // finger came down.
            let corner = if own.is_empty() { (40.0, 80.0) } else { (100.0, 80.0) };
            assert_eq!((num(&e, "x"), num(&e, "y")), corner, "{kind}");
            match kind {
                "freedraw" => {
                    assert_eq!(e["points"], json!([[0.0, 0.0], [-40.0, 10.0], [-60.0, 30.0]]));
                    assert_eq!(e["lastCommittedPoint"], json!([-60.0, 30.0]));
                }
                "line" | "arrow" => assert_eq!(e["points"], json!([[0.0, 0.0], [-60.0, 30.0]])),
                _ => assert!(e["roundness"]["type"].is_u64()),
            }
            let s = b.scene();
            assert_eq!((s.min_x, s.min_y, s.max_x, s.max_y), (40.0, 80.0, 100.0, 110.0), "{kind}");
            assert_eq!(s.shapes[0].heads.len(), usize::from(kind == "arrow"));
        }
        let mut b = Board::new();
        b.begin("image", BLACK, at(0.0, 0.0));
        assert!(b.drawing().is_none(), "a tool there is not");
    }

    #[test]
    fn words_are_whole_and_as_wide_as_the_webs() {
        let mut b = Board::new();
        assert!(!b.write(" \n ", BLACK, at(0.0, 0.0)));
        assert!(b.write("Hi\r\nthere \u{1f600}  ", BLACK, at(10.0, 50.0)));
        let e = one(&mut b);
        let own = [
            "autoResize",
            "containerId",
            "fontFamily",
            "fontSize",
            "lineHeight",
            "originalText",
            "text",
            "textAlign",
            "verticalAlign",
        ];
        let mut want = [&BASE[..], &own].concat();
        want.sort_unstable();
        assert_eq!(keys(&e), want);
        assert_eq!((e["text"].as_str(), &e["originalText"]), (Some("Hi\nthere \u{1f600}"), &e["text"]));
        assert_eq!((num(&e, "x"), num(&e, "y"), num(&e, "height")), (10.0, 37.5, 50.0));
        let t = |c: char| f64::from(WIDTHS[c as usize - 32]);
        let there: f64 = "there ".chars().map(t).sum();
        assert_eq!(num(&e, "width"), round((there + 1000.0) * 0.02));
        assert_eq!((t('A'), t('i'), t('~')), (676.0, 244.0, 669.0));
    }

    /// The library's own examples of generateKeyBetween(a, null).
    #[test]
    fn a_new_element_lies_over_the_others() {
        for (last, next) in [
            ("", "a0"),
            ("a0", "a1"),
            ("a1", "a2"),
            ("aZ", "aa"),
            ("az", "b00"),
            ("b0z", "b10"),
            ("bzz", "c000"),
            ("Zz", "a0"),
            ("Yzz", "Z0"),
            ("a0V", "a1"),
            ("not one", "a0"),
            ("b0", "a0"),
        ] {
            assert_eq!(after(last), next, "{last}");
        }
        let top = format!("z{}", "z".repeat(26));
        assert_eq!(after(&top), format!("{top}V"));
        let mut b = Board::new();
        b.take(br#"{"t":"e","els":[{"id":"x","type":"rectangle","version":1,"versionNonce":1,"index":"az","isDeleted":true},
            {"id":"y","type":"rectangle","version":1,"versionNonce":1,"index":"~"}]}"#);
        b.write("over", BLACK, at(0.0, 0.0));
        assert_eq!(one(&mut b)["index"], "b00");
    }

    /// A stroke shows on the others' screens as it is drawn, each packet
    /// newer than the one before.
    #[test]
    fn a_stroke_is_seen_as_it_is_drawn() {
        let (mut me, mut ben) = (Board::new(), Board::new());
        me.begin("freedraw", BLACK, at(0.0, 0.0));
        assert!(me.outgoing().is_empty(), "a touch is not sent yet");
        assert!(me.scene().shapes.is_empty() && me.drawing().is_some());
        for x in 1..=3 {
            me.extend(&[at(f64::from(x) * 10.0, 5.0)]);
            give(&mut me, &mut ben);
            assert_eq!(ben.scene().shapes[0].points.len(), x as usize + 1);
        }
        assert!(ben.scene().shown);
        me.finish();
        give(&mut me, &mut ben);
        assert!(me.drawing().is_none() && me.outgoing().is_empty());
        assert_eq!(me.scene().shapes, ben.scene().shapes);
    }

    #[test]
    fn a_touch_is_a_dot_with_the_pen_and_nothing_with_a_shape() {
        let mut b = Board::new();
        b.begin("freedraw", BLACK, at(5.0, 5.0));
        b.finish();
        assert_eq!(one(&mut b)["points"], json!([[0.0, 0.0], [0.0001, 0.0001]]));
        b.begin("rectangle", BLACK, at(5.0, 5.0));
        b.extend(&[at(6.0, 6.0)]);
        b.finish();
        assert!(b.outgoing().is_empty() && b.scene().shapes.len() == 1);
        // A second finger: gone, also where it had been seen.
        let mut ben = Board::new();
        b.begin("line", BLACK, at(0.0, 0.0));
        b.extend(&[at(50.0, 0.0)]);
        give(&mut b, &mut ben);
        assert_eq!(ben.scene().shapes.len(), 1);
        b.cancel();
        give(&mut b, &mut ben);
        assert!(ben.scene().shapes.is_empty() && b.scene().shapes.len() == 1);
    }

    fn drawn(kind: &str, from: BoardPoint, to: BoardPoint) -> Board {
        let mut b = Board::new();
        b.begin(kind, BLACK, from);
        b.extend(&[to]);
        b.finish();
        b.outgoing();
        b
    }

    #[test]
    fn the_eraser_takes_what_it_touches() {
        let (o, z) = (at(0.0, 0.0), at(100.0, 100.0));
        for (kind, miss, hit) in [
            ("freedraw", at(80.0, 20.0), at(50.0, 52.0)),
            ("line", at(80.0, 20.0), at(50.0, 52.0)),
            ("arrow", at(80.0, 20.0), at(50.0, 52.0)),
            ("rectangle", at(50.0, 50.0), at(100.0, 30.0)),
            ("diamond", at(3.0, 3.0), at(25.0, 25.0)),
            ("ellipse", at(3.0, 3.0), at(0.0, 50.0)),
        ] {
            let mut b = drawn(kind, o, z);
            assert!(!b.erase(miss, miss, 5.0), "{kind}");
            assert!(b.outgoing().is_empty());
            assert!(b.erase(hit, hit, 5.0), "{kind}");
            assert!(b.scene().shapes.is_empty());
            let e = one(&mut b);
            assert_eq!((e["isDeleted"].as_bool(), num(&e, "version")), (Some(true), 4.0), "{kind}");
            assert!(!b.erase(hit, hit, 5.0), "gone already");
        }
        // A quick wipe across a line, its ends far from it.
        let mut b = drawn("line", o, z);
        assert!(b.erase(at(90.0, 0.0), at(0.0, 90.0), 1.0));
        // Words anywhere on them.
        let mut b = Board::new();
        b.write("Ideas", BLACK, at(0.0, 0.0));
        assert!(b.erase(at(20.0, 0.0), at(20.0, 0.0), 0.0));
    }

    #[test]
    fn the_eraser_takes_a_group_and_words_with_their_shape_but_nothing_locked() {
        let el = |id: &str, x: u32, more: &str| {
            format!(
                r#"{{"id":"{id}","type":"rectangle","version":3,"versionNonce":1,"index":"a1","x":{x},"y":0,"width":10,"height":10,"angle":0,"strokeWidth":1{more}}}"#
            )
        };
        let mut b = Board::new();
        let p = [
            el("one", 0, r#","groupIds":["in","out"]"#),
            el("two", 100, r#","groupIds":["out"]"#),
            el("box", 200, r#","groupIds":[]"#),
            el("words", 300, r#","containerId":"box""#),
            el("fixed", 400, r#","locked":true"#),
            el("turned", 500, r#","angle":0.7853981633974483"#),
        ];
        b.take(format!(r#"{{"t":"s","els":[{}]}}"#, p.join(",")).as_bytes());
        let left = |b: &Board| b.scene().shapes.iter().map(|s| s.x as u32).collect::<HashSet<_>>();
        assert!(!b.erase(at(400.0, 0.0), at(410.0, 10.0), 2.0));
        assert!(b.erase(at(0.0, 5.0), at(0.0, 5.0), 1.0));
        assert_eq!(left(&b), HashSet::from([200, 300, 400, 500]));
        assert!(b.erase(at(200.0, 5.0), at(200.0, 5.0), 1.0));
        assert_eq!(left(&b), HashSet::from([400, 500]));
        // Turned an eighth: its corner is now straight above its middle.
        assert!(!b.erase(at(500.0, 0.0), at(500.0, 0.0), 1.0));
        assert!(b.erase(at(505.0, -2.0), at(505.0, -2.0), 1.0));
    }

    /// Two people at once: whatever the order the packets come in, both
    /// boards settle on the same drawing, and what was erased stays so.
    #[test]
    fn two_peoples_changes_settle_alike() {
        let (mut me, mut ben) = (Board::new(), Board::new());
        me.begin("rectangle", BLACK, at(0.0, 0.0));
        me.extend(&[at(40.0, 40.0)]);
        me.finish();
        ben.begin("ellipse", "#e03131", at(100.0, 0.0));
        ben.extend(&[at(140.0, 40.0)]);
        ben.finish();
        let (mine, bens) = (me.outgoing(), ben.outgoing());
        mine.iter().for_each(|p| assert!(ben.take(p)));
        bens.iter().for_each(|p| assert!(me.take(p)));
        assert_eq!(me.scene().shapes, ben.scene().shapes);
        assert_eq!(me.scene().shapes.len(), 2);
        // Each erases the other's at the same moment.
        assert!(me.erase(at(100.0, 20.0), at(100.0, 20.0), 2.0));
        assert!(ben.erase(at(0.0, 20.0), at(0.0, 20.0), 2.0));
        give(&mut me, &mut ben);
        give(&mut ben, &mut me);
        // The older copies, late.
        mine.iter().chain(&bens).for_each(|p| assert!(!me.take(p) && !ben.take(p)));
        assert!(me.scene().shapes.is_empty() && ben.scene().shapes.is_empty());
    }

    /// A host clears the board while a stroke is being drawn: the stroke
    /// ends, and the boards agree.
    #[test]
    fn a_stroke_erased_by_another_ends() {
        let (mut me, mut ben) = (Board::new(), Board::new());
        me.begin("freedraw", BLACK, at(0.0, 0.0));
        me.extend(&[at(50.0, 0.0)]);
        give(&mut me, &mut ben);
        assert!(ben.erase(at(20.0, 0.0), at(20.0, 0.0), 3.0));
        give(&mut ben, &mut me);
        assert!(me.drawing().is_none());
        me.extend(&[at(80.0, 0.0)]);
        me.finish();
        assert!(me.outgoing().is_empty() && me.scene().shapes.is_empty());
    }

    #[test]
    fn someone_coming_in_is_given_the_board() {
        let mut me = drawn("rectangle", at(0.0, 0.0), at(40.0, 40.0));
        me.erase(at(0.0, 20.0), at(0.0, 20.0), 2.0);
        me.write("Ideas", BLACK, at(0.0, 0.0));
        let mut late = Board::new();
        me.handover().iter().for_each(|p| assert!(late.take(p)));
        assert_eq!(late.scene().shapes, me.scene().shapes);
        assert_eq!(late.els.len(), 2, "what was erased is told too");
        assert!(!late.scene().shown, "nobody has it open");
        // Open: it comes up for them too, and is not theirs to close.
        assert!(me.open().is_some() && me.open().is_none());
        let mut later = Board::new();
        me.handover().iter().for_each(|p| assert!(later.take(p)));
        assert!(later.scene().shown && later.close().is_none());
        assert!(me.close().is_some());
        assert!(Board::new().handover().is_empty());
    }

    #[test]
    fn a_long_stroke_is_thinned_and_a_full_board_goes_in_parts() {
        let mut b = Board::new();
        b.begin("freedraw", BLACK, at(0.0, 0.0));
        let long: Vec<_> = (1..=5000).map(|i| at(f64::from(i) * 1.37, f64::from(i % 7))).collect();
        b.extend(&long);
        b.finish();
        let sent = els(&b.outgoing());
        let ps = sent[0]["points"].as_array().unwrap();
        assert!(ps.len() > 300 && ps.len() < 1500, "{}", ps.len());
        assert_eq!((&ps[0], ps.last().unwrap()), (&json!([0.0, 0.0]), &json!([6850.0, 2.0])));
        assert_eq!(b.scene().shapes[0].points.len(), 5001, "whole here");
        for _ in 0..60 {
            b.write("Ideas", BLACK, at(0.0, 0.0));
        }
        let parts = b.outgoing();
        assert!(parts.len() > 1);
        assert_eq!(els(&parts).len(), 60);
    }
}
