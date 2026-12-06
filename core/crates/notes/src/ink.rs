//! Drawings in a page: Hearth's ink files, read and written exactly as
//! the web does (web/src/screens/notes/ink.ts), so a drawing made with
//! Apple Pencil opens on the web and the other way round.
//!
//! An ink block points at `<notebook>/_resources/<id>.ink.svg`: the
//! strokes drawn as filled outlines (so every viewer shows them) and the
//! raw points, with pressure, as JSON in the file's `<metadata
//! id="hearth-ink">`, which is what Hearth edits. Coordinates are
//! drawing units (one CSS pixel at the drawing's natural size), points
//! from the top left corner.
//!
//! A stroke is never changed in place: erasing a part of one or moving it
//! takes it away and adds new strokes with new ids. So two devices inking
//! the same drawing both keep their work: a save reads the file first and
//! merges by stroke id ([`merge`]).

use crate::freehand::{self, Options};
use rand::Rng;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// A point: x and y in drawing units, and the pen's pressure (0 to 1;
/// 0.5 throughout for a finger, which has none).
pub type Point = [f64; 3];

/// One stroke.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stroke {
    /// Its id: 12 hex digits.
    pub id: String,
    /// Its colour, `#rrggbb`.
    pub c: String,
    /// Its width in drawing units.
    pub s: f64,
    /// The points as drawn.
    pub p: Vec<Point>,
    /// A highlighter's stroke (drawn see-through, under the pen's).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hl: bool,
}

/// A drawing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ink {
    /// The format's version (1).
    pub v: u32,
    /// Its width in units.
    pub w: f64,
    /// Its height in units.
    pub h: f64,
    /// Its strokes, in the order drawn.
    pub strokes: Vec<Stroke>,
}

/// The pens' colours, the highlighters' and the widths: fixed lists, as
/// the web's, so a file only holds colours both themes can show.
pub const PEN_COLOURS: [&str; 5] = ["#1d1d1f", "#0070ad", "#c90000", "#066e03", "#7a3cc4"];
/// The highlighters' colours.
pub const HIGHLIGHT_COLOURS: [&str; 5] = ["#ffd400", "#7bd148", "#ff7eb6", "#5ec8ff", "#ffa14a"];
/// The pens' widths (thin, medium, thick).
pub const PEN_WIDTHS: [f64; 3] = [1.5, 3.0, 5.0];
/// The highlighters' widths.
pub const HIGHLIGHT_WIDTHS: [f64; 3] = [12.0, 18.0, 28.0];

impl Ink {
    /// An empty drawing `w` by `h`.
    pub fn empty(w: f64, h: f64) -> Ink {
        Ink { v: 1, w, h, strokes: Vec::new() }
    }

    /// A new drawing as wide as the column it is drawn in, as the web's
    /// (`newInkWidth`): a floor keeps a very narrow one usable.
    pub fn new_for_column(column: f64) -> Ink {
        Ink::empty(column.round().max(240.0), 280.0)
    }
}

/// A new stroke id: 12 hex digits.
pub fn stroke_id() -> String {
    let b: [u8; 6] = rand::rng().random();
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Whether a stroke was drawn without real pressure (0.5 throughout).
pub fn simulated(s: &Stroke) -> bool {
    s.p.iter().all(|p| p[2] == 0.5)
}

/// Whether a colour is so dark that it is drawn light on a dark page, as
/// text is (the file keeps it as drawn).
///
/// The colour is whatever the drawing's file says (any member of a shared
/// notebook writes it): only six ASCII digits are cut into pairs, since
/// six bytes holding a longer character have no pair boundaries to cut at.
pub fn dark(c: &str) -> bool {
    let Some(hex) = c.strip_prefix('#').filter(|h| h.len() == 6 && h.is_ascii()) else { return false };
    let ch = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    match (ch(0), ch(2), ch(4)) {
        (Some(r), Some(g), Some(b)) => r.max(g).max(b) < 0x50,
        _ => false,
    }
}

/// One tenth, as the web rounds outline points (`Math.round(n*10)/10`,
/// which rounds a half up, and prints -0 as 0).
fn tenth(n: f64) -> String {
    let r = (n * 10.0 + 0.5).floor() / 10.0;
    let r = if r == 0.0 { 0.0 } else { r };
    format!("{r}")
}

/// A stroke's outline as SVG path data, as the web's `outline()`.
pub fn outline_path(s: &Stroke) -> String {
    let pts = freehand::outline(&s.p, &Options::hearth(s.s, s.hl, simulated(s), false));
    if pts.len() < 2 {
        return String::new();
    }
    let mut d = format!("M{},{} Q", tenth(pts[0][0]), tenth(pts[0][1]));
    for i in 0..pts.len() {
        let [x0, y0] = pts[i];
        let [x1, y1] = pts[(i + 1) % pts.len()];
        d.push_str(&format!("{},{} {},{} ", tenth(x0), tenth(y0), tenth((x0 + x1) / 2.0), tenth((y0 + y1) / 2.0)));
    }
    d.push('Z');
    d
}

/// The ink file. Only numbers, colours from the fixed lists and hex ids
/// go in, so the text needs no escaping beyond the web's own.
pub fn to_svg(ink: &Ink) -> String {
    let meta = serde_json::to_string(ink).unwrap_or_default().replace('<', "\\u003c").replace('&', "\\u0026");
    let mut paths = String::new();
    // Highlighters first, so the pen's lines lie over them in any viewer.
    for s in ink.strokes.iter().filter(|s| s.hl).chain(ink.strokes.iter().filter(|s| !s.hl)) {
        let d = outline_path(s);
        if d.is_empty() {
            continue;
        }
        let colour = if is_colour(&s.c) { s.c.as_str() } else { "#1d1d1f" };
        let op = if s.hl { " fill-opacity=\"0.35\"" } else { "" };
        paths.push_str(&format!("<path d=\"{d}\" fill=\"{colour}\"{op}/>"));
    }
    let (w, h) = (num(ink.w), num(ink.h));
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\"><metadata id=\"hearth-ink\">{meta}</metadata>{paths}</svg>\n"
    )
}

/// A number as JavaScript prints it (5, not 5.0).
fn num(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 { format!("{}", n as i64) } else { format!("{n}") }
}

fn is_colour(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|x| x.is_ascii_hexdigit())
}

/// Reads the strokes back from an ink file. A stroke whose points are
/// not numbers is left out rather than failing the whole drawing; a file
/// without Hearth's metadata is an empty drawing (as the web reads it).
pub fn from_svg(text: &str) -> Ink {
    let open = "<metadata id=\"hearth-ink\">";
    let Some(start) = text.find(open).map(|i| i + open.len()) else { return Ink::empty(800.0, 280.0) };
    let Some(len) = text[start..].find("</metadata>") else { return Ink::empty(800.0, 280.0) };
    #[derive(Deserialize)]
    struct Raw {
        w: Option<serde_json::Value>,
        h: Option<serde_json::Value>,
        strokes: Vec<serde_json::Value>,
    }
    let Ok(raw) = serde_json::from_str::<Raw>(&text[start..start + len]) else { return Ink::empty(800.0, 280.0) };
    let dim = |v: Option<serde_json::Value>, d: f64| v.and_then(|x| x.as_f64()).filter(|x| *x != 0.0).unwrap_or(d);
    let strokes = raw.strokes.into_iter().filter_map(|s| serde_json::from_value::<Stroke>(s).ok()).collect();
    Ink { v: 1, w: dim(raw.w, 800.0), h: dim(raw.h, 280.0), strokes }
}

/// Joins what is in the file with this device's changes since its last
/// save: the strokes it added (by id) and those it took away. Everything
/// else is the file's, so strokes others added meanwhile stay, and a
/// stroke another device erased is not brought back.
pub fn merge(file: &Ink, mine: &Ink, added: &HashSet<String>, erased: &HashSet<String>) -> Ink {
    let mut order: Vec<String> = Vec::new();
    let mut by_id: HashMap<String, Stroke> = HashMap::new();
    for s in &file.strokes {
        if by_id.insert(s.id.clone(), s.clone()).is_none() {
            order.push(s.id.clone());
        }
    }
    for s in mine.strokes.iter().filter(|s| added.contains(&s.id)) {
        if by_id.insert(s.id.clone(), s.clone()).is_none() {
            order.push(s.id.clone());
        }
    }
    let strokes = order.into_iter().filter(|id| !erased.contains(id)).filter_map(|id| by_id.remove(&id)).collect();
    Ink { v: 1, w: file.w.max(mine.w), h: file.h.max(mine.h), strokes }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stroke(id: &str) -> Stroke {
        Stroke {
            id: id.into(),
            c: "#1d1d1f".into(),
            s: 4.0,
            p: vec![[1.0, 1.0, 0.5], [20.0, 30.0, 0.5], [40.0, 35.0, 0.5]],
            hl: false,
        }
    }

    #[test]
    fn a_file_reads_back() {
        let ink = Ink { v: 1, w: 390.0, h: 280.0, strokes: vec![stroke("aa"), Stroke { hl: true, ..stroke("bb") }] };
        let svg = to_svg(&ink);
        assert!(svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"390\" height=\"280\""));
        assert!(svg.contains("fill-opacity=\"0.35\""));
        assert_eq!(from_svg(&svg), ink);
    }

    #[test]
    fn a_web_file_reads() {
        let web = r##"<svg xmlns="http://www.w3.org/2000/svg" width="800" height="280" viewBox="0 0 800 280"><metadata id="hearth-ink">{"v":1,"w":800,"h":280,"strokes":[{"id":"0a1b2c3d4e5f","c":"#c90000","s":4,"p":[[10,10,0.5],[12,14,0.5]]},{"id":"bad","c":"#000000","s":4,"p":[["x",1,0]]}]}</metadata><path d="M1,1 Z" fill="#c90000"/></svg>"##;
        let ink = from_svg(web);
        assert_eq!(ink.strokes.len(), 1);
        assert_eq!(ink.strokes[0].c, "#c90000");
    }

    #[test]
    fn merging_keeps_others_strokes_and_drops_erased_ones() {
        let file = Ink { v: 1, w: 800.0, h: 280.0, strokes: vec![stroke("a"), stroke("b")] };
        let mine = Ink { v: 1, w: 800.0, h: 400.0, strokes: vec![stroke("a"), stroke("c")] };
        let m = merge(&file, &mine, &["c".to_string()].into(), &["a".to_string()].into());
        let ids: Vec<_> = m.strokes.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["b", "c"]);
        assert_eq!(m.h, 400.0);
    }

    #[test]
    fn rounding_is_the_webs() {
        assert_eq!(tenth(-0.04), "0");
        assert_eq!(tenth(-2.25), "-2.2");
        assert_eq!(tenth(3.0), "3");
        assert!(dark("#1d1d1f") && !dark("#c90000"));
    }

    /// A colour of six bytes that are not six characters is no colour
    /// (not dark), and not a panic: cut at byte 2 it once split a
    /// character in two.
    #[test]
    fn a_colour_with_a_long_character_is_not_cut() {
        for odd in ["#a\u{e9}aaa", "#\u{20ac}aaa", "#aaaa\u{e9}", "#\u{1f3a8}00"] {
            assert_eq!(odd.len(), 7, "{odd}");
            assert!(!dark(odd), "{odd}");
        }
    }
}
