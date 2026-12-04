//! A stroke's filled outline: a port of perfect-freehand 1.2.3 (MIT,
//! Steve Ruiz), the library Hearth's web draws ink with (web/src/screens/
//! notes/ink.ts). Hearth's ink files hold each stroke's outline as an SVG
//! path, so any viewer shows the drawing; a drawing saved from a phone
//! must look exactly as one saved from the web. The port follows the
//! original line by line (including its float loops) and is held to it
//! point for point by tests/fixtures/freehand.json, made by the library.
//!
//! Only what Hearth uses is ported: round caps or tapers with the two
//! easings Hearth names, linear pressure easing.

use std::f64::consts::PI;

/// An easing of a taper.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Ease {
    /// `t * (2 - t)` (the library's start default; Hearth's finger ends).
    OutQuad,
    /// `(t - 1)^3 + 1` (the library's end default).
    OutCubic,
}

impl Ease {
    fn at(self, t: f64) -> f64 {
        match self {
            Ease::OutQuad => t * (2.0 - t),
            Ease::OutCubic => {
                let u = t - 1.0;
                u * u * u + 1.0
            }
        }
    }
}

/// The options of perfect-freehand Hearth uses.
#[derive(Debug, Clone, Copy)]
pub struct Options {
    /// The base diameter.
    pub size: f64,
    /// How much pressure thins the line.
    pub thinning: f64,
    /// How much the outline's edges are softened.
    pub smoothing: f64,
    /// How much the line follows behind the pointer.
    pub streamline: f64,
    /// Pressure made up from speed (a finger or mouse gave none).
    pub simulate: bool,
    /// The stroke is finished (its last point is taken as it is).
    pub last: bool,
    /// The start's taper length (0: none) and its easing.
    pub taper_start: f64,
    /// The start taper's easing.
    pub ease_start: Ease,
    /// The end's taper length (0: none).
    pub taper_end: f64,
    /// The end taper's easing.
    pub ease_end: Ease,
}

impl Options {
    /// Hearth's options for a stroke of width `size` (web/src/screens/
    /// notes/ink.ts, outlinePoints(), as Saber's pens look):
    ///   - a highlighter: an even width, round ends;
    ///   - a finger or mouse (`simulate`): thinned a little by speed,
    ///     both ends tapered over a few widths;
    ///   - a pen: thinned and swelled by pressure, short tapers.
    ///
    /// `live`: the stroke still being drawn (its end not tapered yet).
    pub fn hearth(size: f64, highlighter: bool, simulate: bool, live: bool) -> Options {
        let base = Options {
            size,
            thinning: 0.0,
            smoothing: 0.62,
            streamline: 0.5,
            simulate: false,
            last: !live,
            taper_start: 0.0,
            ease_start: Ease::OutQuad,
            taper_end: 0.0,
            ease_end: Ease::OutCubic,
        };
        if highlighter {
            return Options { streamline: 0.6, ..base };
        }
        if simulate {
            return Options {
                size: size * 0.92,
                thinning: 0.2,
                simulate: true,
                taper_start: size * 3.0,
                taper_end: if live { 0.0 } else { size * 5.0 },
                ease_end: Ease::OutQuad,
                ..base
            };
        }
        let thinning = 0.65;
        Options {
            size: size * 1.2 / (1.0 + thinning),
            thinning,
            taper_start: size * 1.5,
            taper_end: if live { 0.0 } else { size * 2.5 },
            ..base
        }
    }
}

type V = [f64; 2];

const RATE_OF_PRESSURE_CHANGE: f64 = 0.275;
const FIXED_PI: f64 = PI + 0.0001;
const START_CAP_SEGMENTS: f64 = 13.0;
const END_CAP_SEGMENTS: f64 = 29.0;
const CORNER_CAP_SEGMENTS: f64 = 13.0;
const END_NOISE_THRESHOLD: f64 = 3.0;
const MIN_STREAMLINE_T: f64 = 0.15;
const STREAMLINE_T_RANGE: f64 = 0.85;
const MIN_RADIUS: f64 = 0.01;
const DEFAULT_FIRST_PRESSURE: f64 = 0.25;
const DEFAULT_PRESSURE: f64 = 0.5;

fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1]]
}
fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1]]
}
fn mul(a: V, n: f64) -> V {
    [a[0] * n, a[1] * n]
}
fn per(a: V) -> V {
    [a[1], -a[0]]
}
fn neg(a: V) -> V {
    [-a[0], -a[1]]
}
fn dpr(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn len(a: V) -> f64 {
    a[0].hypot(a[1])
}
fn uni(a: V) -> V {
    let l = len(a);
    [a[0] / l, a[1] / l]
}
fn dist(a: V, b: V) -> f64 {
    (a[1] - b[1]).hypot(a[0] - b[0])
}
fn dist2(a: V, b: V) -> f64 {
    let (dx, dy) = (a[0] - b[0], a[1] - b[1]);
    dx * dx + dy * dy
}
fn lrp(a: V, b: V, t: f64) -> V {
    add(a, mul(sub(b, a), t))
}
fn prj(a: V, b: V, c: f64) -> V {
    add(a, mul(b, c))
}
fn rot_around(a: V, c: V, r: f64) -> V {
    let (s, co) = (r.sin(), r.cos());
    let (px, py) = (a[0] - c[0], a[1] - c[1]);
    [px * co - py * s + c[0], px * s + py * co + c[1]]
}

struct StrokePoint {
    point: V,
    pressure: f64,
    vector: V,
    distance: f64,
    running: f64,
}

fn stroke_points(input: &[[f64; 3]], o: &Options) -> Vec<StrokePoint> {
    if input.is_empty() {
        return Vec::new();
    }
    let t = MIN_STREAMLINE_T + (1.0 - o.streamline) * STREAMLINE_T_RANGE;
    let mut pts: Vec<[f64; 3]> = input.to_vec();
    if pts.len() == 2 {
        let last = pts[1];
        pts.truncate(1);
        for i in 1..5 {
            let p = lrp([pts[0][0], pts[0][1]], [last[0], last[1]], i as f64 / 4.0);
            // The library pushes two-number points here: their pressure
            // is missing, which reads as the default below.
            pts.push([p[0], p[1], f64::NAN]);
        }
    }
    if pts.len() == 1 {
        let p = pts[0];
        pts.push([p[0] + 1.0, p[1] + 1.0, p[2]]);
    }
    let valid = |p: f64| !p.is_nan() && p >= 0.0;
    let mut out = vec![StrokePoint {
        point: [pts[0][0], pts[0][1]],
        pressure: if valid(pts[0][2]) { pts[0][2] } else { DEFAULT_FIRST_PRESSURE },
        vector: [1.0, 1.0],
        distance: 0.0,
        running: 0.0,
    }];
    let mut reached = false;
    let mut running = 0.0;
    let max = pts.len() - 1;
    for (i, p) in pts.iter().enumerate().skip(1) {
        let prev = out.last().map(|s| s.point).unwrap_or([0.0, 0.0]);
        let point = if o.last && i == max { [p[0], p[1]] } else { lrp(prev, [p[0], p[1]], t) };
        if prev == point {
            continue;
        }
        let d = dist(point, prev);
        running += d;
        if i < max && !reached {
            if running < o.size {
                continue;
            }
            reached = true;
        }
        out.push(StrokePoint {
            point,
            pressure: if valid(p[2]) { p[2] } else { DEFAULT_PRESSURE },
            vector: uni(sub(prev, point)),
            distance: d,
            running,
        });
    }
    out[0].vector = out.get(1).map(|s| s.vector).unwrap_or([0.0, 0.0]);
    out
}

fn simulate_pressure(prev: f64, distance: f64, size: f64) -> f64 {
    let sp = (distance / size).min(1.0);
    let rp = (1.0 - sp).min(1.0);
    (prev + (rp - prev) * (sp * RATE_OF_PRESSURE_CHANGE)).min(1.0)
}

fn radius_of(size: f64, thinning: f64, pressure: f64) -> f64 {
    size * (0.5 - thinning * (0.5 - pressure))
}

/// The outline of a stroke whose points are `[x, y, pressure]`, as a
/// closed polygon (`getStroke` with Hearth's options).
pub fn outline(points: &[[f64; 3]], o: &Options) -> Vec<V> {
    let points = stroke_points(points, o);
    if points.is_empty() || o.size <= 0.0 {
        return Vec::new();
    }
    let size = o.size;
    let total = points[points.len() - 1].running;
    let min_distance = (size * o.smoothing).powi(2);
    let mut left: Vec<V> = Vec::new();
    let mut right: Vec<V> = Vec::new();
    let mut prev_pressure = points.iter().take(10).fold(points[0].pressure, |acc, c| {
        let p = if o.simulate { simulate_pressure(acc, c.distance, size) } else { c.pressure };
        (acc + p) / 2.0
    });
    let mut radius = radius_of(size, o.thinning, points[points.len() - 1].pressure);
    let mut first_radius: Option<f64> = None;
    let mut prev_vector = points[0].vector;
    let mut prev_left = points[0].point;
    let mut prev_right = prev_left;
    let mut temp_left;
    let mut temp_right;
    let mut prev_sharp = false;

    for i in 0..points.len() {
        let mut pressure = points[i].pressure;
        let StrokePoint { point, vector, distance, running, .. } = points[i];
        let is_last = i == points.len() - 1;
        if !is_last && total - running < END_NOISE_THRESHOLD {
            continue;
        }
        if o.thinning != 0.0 {
            if o.simulate {
                pressure = simulate_pressure(prev_pressure, distance, size);
            }
            radius = radius_of(size, o.thinning, pressure);
        } else {
            radius = size / 2.0;
        }
        if first_radius.is_none() {
            first_radius = Some(radius);
        }
        let start_strength = if running < o.taper_start { o.ease_start.at(running / o.taper_start) } else { 1.0 };
        let end_strength =
            if total - running < o.taper_end { o.ease_end.at((total - running) / o.taper_end) } else { 1.0 };
        radius = (radius * start_strength.min(end_strength)).max(MIN_RADIUS);

        let next_vector = if !is_last { points[i + 1].vector } else { points[i].vector };
        let next_dpr = if !is_last { dpr(vector, next_vector) } else { 1.0 };
        let prev_dpr = dpr(vector, prev_vector);
        let sharp = prev_dpr < 0.0 && !prev_sharp;
        let next_sharp = next_dpr < 0.0;

        if sharp || next_sharp {
            let offset = mul(per(prev_vector), radius);
            let step = 1.0 / CORNER_CAP_SEGMENTS;
            let mut t = 0.0;
            temp_left = prev_left;
            temp_right = prev_right;
            while t <= 1.0 {
                temp_left = rot_around(sub(point, offset), point, FIXED_PI * t);
                left.push(temp_left);
                temp_right = rot_around(add(point, offset), point, FIXED_PI * -t);
                right.push(temp_right);
                t += step;
            }
            prev_left = temp_left;
            prev_right = temp_right;
            if next_sharp {
                prev_sharp = true;
            }
            continue;
        }
        prev_sharp = false;

        if is_last {
            let offset = mul(per(vector), radius);
            left.push(sub(point, offset));
            right.push(add(point, offset));
            continue;
        }

        let offset = mul(per(lrp(next_vector, vector, next_dpr)), radius);
        temp_left = sub(point, offset);
        if i <= 1 || dist2(prev_left, temp_left) > min_distance {
            left.push(temp_left);
            prev_left = temp_left;
        }
        temp_right = add(point, offset);
        if i <= 1 || dist2(prev_right, temp_right) > min_distance {
            right.push(temp_right);
            prev_right = temp_right;
        }
        prev_pressure = pressure;
        prev_vector = vector;
    }

    let first = points[0].point;
    let last = if points.len() > 1 { points[points.len() - 1].point } else { add(points[0].point, [1.0, 1.0]) };
    let tapered = o.taper_start != 0.0 || o.taper_end != 0.0;
    let mut start_cap = Vec::new();
    let mut end_cap = Vec::new();
    if points.len() == 1 {
        if !tapered || o.last {
            return dot(first, first_radius.unwrap_or(radius));
        }
    } else {
        if o.taper_start == 0.0
            && let Some(&r0) = right.first()
        {
            let step = 1.0 / START_CAP_SEGMENTS;
            let mut t = step;
            while t <= 1.0 {
                start_cap.push(rot_around(r0, first, FIXED_PI * t));
                t += step;
            }
        }
        let direction = per(neg(points[points.len() - 1].vector));
        if o.taper_end != 0.0 {
            end_cap.push(last);
        } else {
            let start = prj(last, direction, radius);
            let step = 1.0 / END_CAP_SEGMENTS;
            let mut t = step;
            while t < 1.0 {
                end_cap.push(rot_around(start, last, FIXED_PI * 3.0 * t));
                t += step;
            }
        }
    }
    right.reverse();
    left.extend(end_cap);
    left.extend(right);
    left.extend(start_cap);
    left
}

fn dot(center: V, radius: f64) -> Vec<V> {
    let offset = add(center, [1.0, 1.0]);
    let start = prj(center, uni(per(sub(center, offset))), -radius);
    let step = 1.0 / START_CAP_SEGMENTS;
    let mut out = Vec::new();
    let mut t = step;
    while t <= 1.0 {
        out.push(rot_around(start, center, FIXED_PI * 2.0 * t));
        t += step;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct Case {
        s: f64,
        hl: bool,
        simulate: bool,
        live: bool,
        p: Vec<[f64; 3]>,
        outline: Vec<[f64; 2]>,
    }

    #[test]
    fn matches_perfect_freehand() {
        let cases: Vec<Case> = serde_json::from_str(include_str!("../tests/fixtures/freehand.json")).unwrap();
        for (n, c) in cases.iter().enumerate() {
            let got = outline(&c.p, &Options::hearth(c.s, c.hl, c.simulate, c.live));
            assert_eq!(got.len(), c.outline.len(), "stroke {n}: point count");
            for (g, w) in got.iter().zip(&c.outline) {
                assert!((g[0] - w[0]).abs() < 1e-9 && (g[1] - w[1]).abs() < 1e-9, "stroke {n}: {g:?} != {w:?}");
            }
        }
    }
}
