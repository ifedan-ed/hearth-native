//! The call's whiteboard as the apps see it (the web's call/board.ts and
//! Board.tsx): the drawing everyone in this room of the call shares,
//! carried on the room's data channel (topic [`TOPIC`]) as Excalidraw's
//! elements, the engine of Hearth's whiteboard documents. This keeps the
//! elements, settles which copy of each wins exactly as every other device
//! does (the higher version, then the lower versionNonce), and gives the
//! shapes in their order for the app to draw. What a person draws on the
//! phone is made here as the web's engine makes it ([`draw`]), and a board
//! is kept in its chat as the web keeps it ([`save`]).
//!
//! Packets: `{"t":"e","els":[...]}` elements changed, `{"t":"s",...}` the
//! board so far for one who asked, `{"t":"q"}` asking for it ([`ask`],
//! sent by a device coming into a room), `{"t":"o"}` someone opened it
//! (sent to one who asked too, after the elements, while it is open),
//! `{"t":"c"}` the one who opened it last went back to the call, and it
//! closes for everyone. Its drawing stays, and after it only a new "o"
//! shows the board: an "e" still under way is taken in and shows nothing.

use std::collections::{HashMap, HashSet};

mod draw;
mod save;

pub use save::with_scene;

/// The board's data channel topic.
pub const TOPIC: &str = "hearth.board";

/// One point of a line or stroke, on the board.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoardPoint {
    /// Across, board units (a point's, or a shape's left edge).
    pub x: f64,
    /// Down, board units (a point's, or a shape's top edge).
    pub y: f64,
}

/// One shape to draw, in board units (the app scales the whole board).
#[derive(Debug, Clone, PartialEq)]
pub struct BoardShape {
    /// "rectangle", "ellipse", "diamond", "line", "arrow", "freedraw",
    /// "text" (anything else is left out).
    pub kind: String,
    /// Across, board units (a point's, or a shape's left edge).
    pub x: f64,
    /// Down, board units (a point's, or a shape's top edge).
    pub y: f64,
    /// Width, board units.
    pub width: f64,
    /// Height, board units.
    pub height: f64,
    /// Turned about its centre, radians.
    pub angle: f64,
    /// "#rrggbb", or "" for none.
    pub stroke: String,
    /// "#rrggbb", or "" for none.
    pub fill: String,
    /// [`BoardShape::stroke`] on the dark board.
    pub stroke_dark: String,
    /// [`BoardShape::fill`] on the dark board.
    pub fill_dark: String,
    /// The line's width, board units.
    pub stroke_width: f64,
    /// A line's, an arrow's or a stroke's points, on the board.
    pub points: Vec<BoardPoint>,
    /// An arrow's heads, each a line of three points.
    pub heads: Vec<Vec<BoardPoint>>,
    /// A text's words ("" for other shapes).
    pub text: String,
    /// A text's size, board units.
    pub font_size: f64,
}

/// The whole board: its shapes in drawing order and the box they fill.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BoardScene {
    /// The shapes, in drawing order.
    pub shapes: Vec<BoardShape>,
    /// The box the shapes fill: its left,
    pub min_x: f64,
    /// top,
    pub min_y: f64,
    /// right
    pub max_x: f64,
    /// and bottom (all 0 when empty).
    pub max_y: f64,
    /// Someone in the room opened the board.
    pub shown: bool,
}

/// One room's board.
#[derive(Debug, Default)]
pub struct Board {
    els: HashMap<String, serde_json::Value>,
    shown: bool,
    /// Closed for everyone: only a new "o" shows it again.
    closed: bool,
    /// The "o" that showed it was this device's: its person closes it for
    /// everyone.
    opener: bool,
    /// What the person is drawing now (one of `els`).
    making: Option<draw::Making>,
    /// Changed here and not sent yet.
    unsent: HashSet<String>,
}

/// The packet that asks the room for its board.
pub fn ask() -> Vec<u8> {
    br#"{"t":"q"}"#.to_vec()
}

/// The packet asks for the board.
pub fn asked(data: &[u8]) -> bool {
    serde_json::from_slice::<serde_json::Value>(data).is_ok_and(|m| m["t"] == "q")
}

fn num(v: &serde_json::Value, k: &str) -> f64 {
    v.get(k).and_then(serde_json::Value::as_f64).unwrap_or(0.0)
}

/// a is the copy to keep over b (Excalidraw's rule).
fn newer(a: &serde_json::Value, b: Option<&serde_json::Value>) -> bool {
    let Some(b) = b else { return true };
    let (va, vb) = (num(a, "version"), num(b, "version"));
    va > vb || (va == vb && num(a, "versionNonce") < num(b, "versionNonce"))
}

/// A colour as the apps take it: "#rrggbb", "" for none or anything else.
fn colour(v: &serde_json::Value, k: &str) -> String {
    match v.get(k).and_then(serde_json::Value::as_str) {
        Some(c) if c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|x| x.is_ascii_hexdigit()) => {
            c.to_ascii_lowercase()
        }
        _ => String::new(),
    }
}

/// A colour on the web's dark board, which shows the whole drawing through
/// `invert(93%) hue-rotate(180deg)` (Excalidraw's THEME_FILTER; the
/// matrices are the Filter Effects specification's). White, the board's own
/// ground, comes out as #121212.
pub fn dark(hex: &str) -> String {
    let Ok(n) = u32::from_str_radix(hex.trim_start_matches('#'), 16) else { return String::new() };
    let [r, g, b] = [16, 8, 0].map(|shift| 0.93 - 0.86 * f64::from((n >> shift) & 255) / 255.0);
    let byte = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!(
        "#{:02x}{:02x}{:02x}",
        byte(-0.574 * r + 1.43 * g + 0.144 * b),
        byte(0.426 * r + 0.43 * g + 0.144 * b),
        byte(0.426 * r + 1.43 * g - 0.856 * b)
    )
}

/// The head of an arrow at `tip`, coming from `from` (Excalidraw's "arrow"
/// head: 30 long, at most half the last stretch, 20 degrees to each side).
fn head(from: BoardPoint, tip: BoardPoint) -> Option<Vec<BoardPoint>> {
    let (dx, dy) = (from.x - tip.x, from.y - tip.y);
    let length = dx.hypot(dy);
    if length == 0.0 {
        return None;
    }
    let size = (length / 2.0).min(30.0);
    let (ux, uy) = (dx / length * size, dy / length * size);
    let side = |angle: f64| {
        let (sin, cos) = angle.to_radians().sin_cos();
        BoardPoint { x: tip.x + ux * cos - uy * sin, y: tip.y + ux * sin + uy * cos }
    };
    Some(vec![side(20.0), tip, side(-20.0)])
}

/// A line's, an arrow's or a stroke's points, on the board.
fn points(e: &serde_json::Value) -> Vec<BoardPoint> {
    let (x, y) = (num(e, "x"), num(e, "y"));
    let Some(ps) = e.get("points").and_then(serde_json::Value::as_array) else { return Vec::new() };
    ps.iter().filter_map(|p| Some(BoardPoint { x: x + p.get(0)?.as_f64()?, y: y + p.get(1)?.as_f64()? })).collect()
}

/// An element's box: left, top, width, height (before it is turned). That
/// of its points where it has some: a stroke can go left of its start.
fn frame(e: &serde_json::Value, points: &[BoardPoint]) -> (f64, f64, f64, f64) {
    let Some(first) = points.first() else { return (num(e, "x"), num(e, "y"), num(e, "width"), num(e, "height")) };
    let (mut a, mut b) = (*first, *first);
    for p in points {
        a = BoardPoint { x: a.x.min(p.x), y: a.y.min(p.y) };
        b = BoardPoint { x: b.x.max(p.x), y: b.y.max(p.y) };
    }
    (a.x, a.y, b.x - a.x, b.y - a.y)
}

fn deleted(e: &serde_json::Value) -> bool {
    e.get("isDeleted").and_then(serde_json::Value::as_bool).unwrap_or(false)
}

/// Excalidraw's order: its fractional index, then the id.
fn order(e: &serde_json::Value) -> (&str, &str) {
    let word = |k| e.get(k).and_then(serde_json::Value::as_str).unwrap_or("");
    (word("index"), word("id"))
}

/// An element as the apps draw it, or None for a kind they leave out.
fn shape(e: &serde_json::Value) -> Option<BoardShape> {
    let kind = e.get("type").and_then(serde_json::Value::as_str).unwrap_or("");
    if !matches!(kind, "rectangle" | "ellipse" | "diamond" | "line" | "arrow" | "freedraw" | "text") {
        return None;
    }
    let points = points(e);
    let (x, y, width, height) = frame(e, &points);
    let tipped = |k: &str| e.get(k).is_some_and(serde_json::Value::is_string);
    let mut heads = Vec::new();
    if let [first, second, ..] = points[..]
        && tipped("startArrowhead")
    {
        heads.extend(head(second, first));
    }
    if let [.., before, last] = points[..]
        && tipped("endArrowhead")
    {
        heads.extend(head(before, last));
    }
    let (stroke, fill) = (colour(e, "strokeColor"), colour(e, "backgroundColor"));
    // A pen's stroke is drawn by the web with a brush of 4.25 times the
    // line's width that a steady hand leaves about six tenths of.
    let brush = if kind == "freedraw" { 2.6 } else { 1.0 };
    Some(BoardShape {
        kind: kind.to_string(),
        x,
        y,
        width,
        height,
        angle: num(e, "angle"),
        stroke_dark: dark(&stroke),
        fill_dark: dark(&fill),
        stroke,
        fill,
        stroke_width: num(e, "strokeWidth").max(1.0) * brush,
        points,
        heads,
        text: e.get("text").and_then(serde_json::Value::as_str).unwrap_or("").to_string(),
        font_size: num(e, "fontSize").max(1.0),
    })
}

impl Board {
    /// A room's board, empty.
    pub fn new() -> Self {
        Self::default()
    }

    /// Takes one packet from the room; true when the board changed.
    pub fn take(&mut self, data: &[u8]) -> bool {
        let Ok(m) = serde_json::from_slice::<serde_json::Value>(data) else { return false };
        match m.get("t").and_then(serde_json::Value::as_str) {
            Some(t @ ("e" | "s")) => {
                let Some(els) = m.get("els").and_then(serde_json::Value::as_array) else { return false };
                let mut changed = false;
                for e in els {
                    let Some(id) = e.get("id").and_then(serde_json::Value::as_str) else { continue };
                    if e.get("version").and_then(serde_json::Value::as_f64).is_none() || !newer(e, self.els.get(id)) {
                        continue;
                    }
                    self.els.insert(id.to_string(), e.clone());
                    changed = true;
                }
                if t == "e" && changed && !self.closed {
                    self.shown = true;
                }
                changed
            }
            // Open already: who opened it first stays the one to close it.
            Some("o") if self.shown => false,
            Some("o") => {
                (self.shown, self.closed, self.opener) = (true, false, false);
                true
            }
            Some("c") => {
                (self.closed, self.opener) = (true, false);
                std::mem::replace(&mut self.shown, false)
            }
            _ => false,
        }
    }

    /// The person goes back to the call: the packet that closes the board
    /// for everyone in the room, or None when somebody else opened it (then
    /// only this person's own view of it goes).
    pub fn close(&mut self) -> Option<Vec<u8>> {
        if !std::mem::take(&mut self.opener) {
            return None;
        }
        (self.shown, self.closed) = (false, true);
        Some(br#"{"t":"c"}"#.to_vec())
    }

    /// The shapes to draw: not deleted, in Excalidraw's order, with the box
    /// they fill. What the person is drawing now is apart ([`Board::drawing`]),
    /// so a stroke under way never has the whole board read again.
    pub fn scene(&self) -> BoardScene {
        let making = self.making.as_ref().map(|m| m.id.as_str());
        let shapes: Vec<BoardShape> =
            self.present().into_iter().filter(|e| order(e).1 != making.unwrap_or("")).filter_map(shape).collect();
        let mut out = BoardScene { shown: self.shown, ..Default::default() };
        for (i, s) in shapes.iter().enumerate() {
            let (right, below) = (s.x + s.width, s.y + s.height);
            let first = i == 0;
            out.min_x = if first { s.x } else { out.min_x.min(s.x) };
            out.min_y = if first { s.y } else { out.min_y.min(s.y) };
            out.max_x = if first { right } else { out.max_x.max(right) };
            out.max_y = if first { below } else { out.max_y.max(below) };
        }
        out.shapes = shapes;
        out
    }

    /// The elements not deleted, in Excalidraw's order.
    fn present(&self) -> Vec<&serde_json::Value> {
        let mut els: Vec<_> = self.els.values().filter(|e| !deleted(e)).collect();
        els.sort_by(|a, b| order(a).cmp(&order(b)));
        els
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn el(id: &str, kind: &str, version: u32, nonce: u32, extra: &str) -> String {
        format!(
            r##"{{"id":"{id}","type":"{kind}","version":{version},"versionNonce":{nonce},"x":10,"y":20,"width":30,"height":40,"strokeColor":"#1E1E1E","backgroundColor":"transparent","strokeWidth":2,"index":"a{version}"{extra}}}"##
        )
    }

    #[test]
    fn newest_copy_wins_in_any_order() {
        let a = format!(r#"{{"t":"e","els":[{}]}}"#, el("r", "rectangle", 2, 5, ""));
        let b = format!(r#"{{"t":"e","els":[{}]}}"#, el("r", "rectangle", 3, 9, r#","isDeleted":true"#));
        let c = format!(r#"{{"t":"e","els":[{}]}}"#, el("r", "rectangle", 3, 1, ""));
        for order in [[&a, &b, &c], [&c, &b, &a], [&b, &a, &c]] {
            let mut board = Board::new();
            for p in order {
                board.take(p.as_bytes());
            }
            // Version 3 with the lower nonce: present, not deleted.
            let s = board.scene();
            assert_eq!(s.shapes.len(), 1, "{order:?}");
            assert_eq!(s.shapes[0].stroke, "#1e1e1e");
            assert_eq!(s.shapes[0].fill, "");
        }
    }

    #[test]
    fn strokes_points_and_bounds() {
        let mut board = Board::new();
        assert!(!board.scene().shown);
        let p = format!(
            r#"{{"t":"s","els":[{},{}]}}"#,
            el("f", "freedraw", 1, 1, r#","points":[[0,0],[50,60]]"#),
            el("i", "image", 1, 1, "")
        );
        assert!(board.take(p.as_bytes()));
        // A board handed over is not opened by it; an "o" opens it.
        assert!(!board.scene().shown);
        assert!(board.take(br#"{"t":"o"}"#));
        let s = board.scene();
        assert!(s.shown);
        assert_eq!(s.shapes.len(), 1, "an image is left out");
        assert_eq!(s.shapes[0].points, vec![BoardPoint { x: 10.0, y: 20.0 }, BoardPoint { x: 60.0, y: 80.0 }]);
        assert_eq!((s.min_x, s.min_y, s.max_x, s.max_y), (10.0, 20.0, 60.0, 80.0));
        // Not a board packet: nothing changes.
        assert!(!board.take(b"not json"));
        assert!(!board.take(br#"{"t":"q"}"#));
        assert_eq!(ask(), br#"{"t":"q"}"#.to_vec());
        assert!(asked(&ask()) && !asked(br#"{"t":"o"}"#) && !asked(b"[1]"));
    }

    /// The one who opened it last closes it for everyone, and a stroke still
    /// under way does not bring it back, whichever comes first.
    #[test]
    fn closing_is_for_everyone_until_it_is_opened_again() {
        let stroke = |id: &str| format!(r#"{{"t":"e","els":[{}]}}"#, el(id, "rectangle", 1, 1, ""));
        for late in [false, true] {
            let (mut mine, mut theirs) = (Board::new(), Board::new());
            assert!(theirs.take(&mine.open().unwrap()));
            assert_eq!(theirs.close(), None, "they did not open it");
            assert!(theirs.scene().shown && mine.scene().shown);
            let close = mine.close().unwrap();
            assert_eq!(close, br#"{"t":"c"}"#.to_vec());
            assert!(!mine.scene().shown);
            if late {
                assert!(theirs.take(&close));
                assert!(theirs.take(stroke("a").as_bytes()), "taken into the drawing");
            } else {
                assert!(theirs.take(stroke("a").as_bytes()));
                assert!(theirs.take(&close));
            }
            assert_eq!((theirs.scene().shown, theirs.scene().shapes.len()), (false, 1), "late: {late}");
            assert!(!theirs.take(&close), "closed already");
            assert_eq!(mine.close(), None, "once");
            // Their stroke comes to the one who closed it too.
            assert!(mine.take(stroke("a").as_bytes()) && !mine.scene().shown);
            // Opened again: the packet goes again, the drawing is there.
            assert!(theirs.take(&mine.open().unwrap()));
            assert_eq!((theirs.scene().shown, theirs.scene().shapes.len()), (true, 1));
            assert_eq!((mine.scene().shown, mine.scene().shapes.len()), (true, 1));
        }
        // With no "c" before it an "e" shows the board: in a new room too.
        let mut fresh = Board::new();
        assert!(fresh.take(stroke("a").as_bytes()) && fresh.scene().shown);
        assert_eq!(fresh.close(), None, "nobody's \"o\" was this device's");
    }

    #[test]
    fn who_opens_it_last_closes_it() {
        let mut board = Board::new();
        board.open().unwrap();
        // A second "o" while it is open changes nothing.
        assert!(!board.take(br#"{"t":"o"}"#), "shown already");
        assert!(board.close().is_some());
        // Somebody else's: closing it is theirs.
        assert!(board.take(br#"{"t":"o"}"#));
        assert_eq!(board.close(), None);
        assert!(board.scene().shown);
        assert!(board.take(br#"{"t":"c"}"#));
        // And back to this device with its own.
        assert!(board.open().is_some());
        assert_eq!(board.open(), None, "open already");
        assert!(board.close().is_some());
    }

    /// The web's dark board: its ground (white) is #121212 there, and its
    /// black lines near white.
    #[test]
    fn colours_on_the_dark_board() {
        for (light, dark_one) in [("#ffffff", "#121212"), ("#000000", "#ededed"), ("#1e1e1e", "#d3d3d3"), ("", "")] {
            assert_eq!(dark(light), dark_one);
        }
        let red = dark("#e03131");
        assert!(red[1..3] > red[3..5] && red[3..5] == red[5..7], "still red: {red}");
    }

    #[test]
    fn an_arrow_has_its_heads() {
        let mut board = Board::new();
        let arrow = el("a", "arrow", 1, 1, r#","points":[[0,0],[100,0]],"endArrowhead":"arrow","startArrowhead":null"#);
        board.take(format!(r#"{{"t":"e","els":[{arrow}]}}"#).as_bytes());
        let s = &board.scene().shapes[0];
        let [side, tip, other] = s.heads[0][..] else { panic!("{:?}", s.heads) };
        assert_eq!((s.heads.len(), tip), (1, BoardPoint { x: 110.0, y: 20.0 }));
        let long = |p: BoardPoint| (p.x - tip.x).hypot(p.y - tip.y).round();
        assert_eq!((long(side), long(other)), (30.0, 30.0));
        assert!(side.x < 110.0 && (side.y - 20.0 + other.y - 20.0).abs() < 1e-9 && side.y != other.y);
    }

    #[test]
    fn broadcast_words() {
        assert_eq!(crate::breakouts::said(br#"{"text":" Back in 5 ","at":1}"#).as_deref(), Some("Back in 5"));
        assert_eq!(crate::breakouts::said(br#"{"text":""}"#), None);
        assert_eq!(crate::breakouts::said(b"x"), None);
    }
}
