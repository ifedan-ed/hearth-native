//! The call's whiteboard as the apps see it (the web's call/board.ts and
//! Board.tsx): the drawing everyone in this room of the call shares,
//! carried on the room's data channel (topic [`TOPIC`]) as Excalidraw's
//! elements, the engine of Hearth's whiteboard documents. The apps show
//! it (they do not draw on it): this keeps the elements, settles which
//! copy of each wins exactly as every other device does (the higher
//! version, then the lower versionNonce), and gives the shapes in their
//! order for the app to draw.
//!
//! Packets: `{"t":"e","els":[...]}` elements changed, `{"t":"s",...}` the
//! board so far for one who asked, `{"t":"q"}` asking for it ([`ask`],
//! sent by a device coming into a room), `{"t":"o"}` someone opened it.

use std::collections::HashMap;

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
    /// The line's width, board units.
    pub stroke_width: f64,
    /// A line's, an arrow's or a stroke's points, on the board.
    pub points: Vec<BoardPoint>,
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
}

/// The packet that asks the room for its board.
pub fn ask() -> Vec<u8> {
    br#"{"t":"q"}"#.to_vec()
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
                if t == "e" && changed {
                    self.shown = true;
                }
                changed
            }
            Some("o") => !std::mem::replace(&mut self.shown, true),
            _ => false,
        }
    }

    /// The shapes to draw: not deleted, in Excalidraw's order (its
    /// fractional index, then the id), with the box they fill.
    pub fn scene(&self) -> BoardScene {
        let mut els: Vec<&serde_json::Value> = self
            .els
            .values()
            .filter(|e| !e.get("isDeleted").and_then(serde_json::Value::as_bool).unwrap_or(false))
            .collect();
        let key = |e: &serde_json::Value| {
            (
                e.get("index").and_then(serde_json::Value::as_str).unwrap_or("").to_string(),
                e.get("id").and_then(serde_json::Value::as_str).unwrap_or("").to_string(),
            )
        };
        els.sort_by_key(|e| key(e));
        let mut out = BoardScene {
            shown: self.shown,
            min_x: f64::MAX,
            min_y: f64::MAX,
            max_x: f64::MIN,
            max_y: f64::MIN,
            ..Default::default()
        };
        for e in els {
            let kind = e.get("type").and_then(serde_json::Value::as_str).unwrap_or("");
            if !matches!(kind, "rectangle" | "ellipse" | "diamond" | "line" | "arrow" | "freedraw" | "text") {
                continue;
            }
            let (x, y) = (num(e, "x"), num(e, "y"));
            let points: Vec<BoardPoint> = e
                .get("points")
                .and_then(serde_json::Value::as_array)
                .map(|ps| {
                    ps.iter()
                        .filter_map(|p| Some(BoardPoint { x: x + p.get(0)?.as_f64()?, y: y + p.get(1)?.as_f64()? }))
                        .collect()
                })
                .unwrap_or_default();
            let s = BoardShape {
                kind: kind.to_string(),
                x,
                y,
                width: num(e, "width"),
                height: num(e, "height"),
                angle: num(e, "angle"),
                stroke: colour(e, "strokeColor"),
                fill: colour(e, "backgroundColor"),
                stroke_width: num(e, "strokeWidth").max(1.0),
                points,
                text: e.get("text").and_then(serde_json::Value::as_str).unwrap_or("").to_string(),
                font_size: num(e, "fontSize").max(1.0),
            };
            let corners = [(s.x, s.y), (s.x + s.width, s.y + s.height)];
            for (px, py) in corners.into_iter().chain(s.points.iter().map(|p| (p.x, p.y))) {
                out.min_x = out.min_x.min(px);
                out.min_y = out.min_y.min(py);
                out.max_x = out.max_x.max(px);
                out.max_y = out.max_y.max(py);
            }
            out.shapes.push(s);
        }
        if out.shapes.is_empty() {
            (out.min_x, out.min_y, out.max_x, out.max_y) = (0.0, 0.0, 0.0, 0.0);
        }
        out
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
    }

    #[test]
    fn broadcast_words() {
        assert_eq!(crate::breakouts::said(br#"{"text":" Back in 5 ","at":1}"#).as_deref(), Some("Back in 5"));
        assert_eq!(crate::breakouts::said(br#"{"text":""}"#), None);
        assert_eq!(crate::breakouts::said(b"x"), None);
    }
}
