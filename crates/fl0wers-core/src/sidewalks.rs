//! Sidewalks: raised concrete strips with a kerb along both sides of city streets.
//!
//! Which side gets one:
//! - the map's own word first: `sidewalk=both|left|right|no|none|separate`, or
//!   `sidewalk:left|right|both=yes|no|separate`. `separate` means the sidewalk is mapped as its
//!   own footway, so nothing is drawn here;
//! - when the map says nothing, a street (primary to residential) gets a sidewalk on each side
//!   lined with buildings, unless a mapped footway already runs along that side. This is a
//!   deliberate exception to CONTRIBUTING rule 2, chosen by the project owner (most maps leave
//!   sidewalks out: Malatya has none tagged); the build summary splits mapped from guessed, and
//!   `--no-sidewalks` turns all of them off.
//!
//! A sidewalk is 2-3 m wide by road class (or `sidewalk:width`), 15 cm above the road, and stops
//! short of junctions so it never crosses another road.

use crate::mesh::Mesh;
use std::collections::{HashMap, HashSet};

type P2 = [f64; 2];
type Tags = HashMap<String, String>;

/// Height of the kerb above the road surface.
pub const KERB: f64 = 0.15;
/// The gutter lies this far above the road surface.
const GUTTER_UP: f64 = crate::build::GUTTER - crate::build::ROAD_TOP;

/// What the map says about one side: Some(true) drawn, Some(false) not (none, or mapped
/// separately), None when it says nothing.
fn side_tag(t: &Tags, side: &str) -> Option<bool> {
    let g = |k: &str| t.get(k).map(String::as_str);
    let yes = |v: &str| matches!(v, "yes" | "both" | "left" | "right");
    if let Some(v) = g(&format!("sidewalk:{side}")).or(g("sidewalk:both")) {
        return Some(v == "yes");
    }
    match g("sidewalk")? {
        "both" | "yes" => Some(true),
        "no" | "none" | "separate" => Some(false),
        v if v == side => Some(true),
        v if yes(v) => Some(false), // the other side
        _ => None,
    }
}

/// Which roads can have a sidewalk guessed, and how wide by class.
fn class_width(hw: &str) -> Option<f64> {
    Some(match hw {
        "primary" | "secondary" | "primary_link" | "secondary_link" => 3.0,
        "tertiary" | "tertiary_link" => 2.5,
        "residential" | "unclassified" => 2.0,
        _ => return None,
    })
}

/// The plan for one road: width, and for the left and right side whether to draw and whether
/// the map said so (true) or it was guessed (false). None when the road gets no sidewalk at
/// all from its tags or class.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plan {
    pub width: f64,
    /// (map says draw, map says nothing) for the left and the right side.
    pub left: Option<bool>,
    pub right: Option<bool>,
}

pub fn plan(t: &Tags) -> Option<Plan> {
    let hw = t.get("highway")?.as_str();
    if matches!(
        hw,
        "footway"
            | "path"
            | "cycleway"
            | "steps"
            | "pedestrian"
            | "track"
            | "bridleway"
            | "service"
            | "motorway"
            | "motorway_link"
            | "corridor"
            | "platform"
    ) || t.get("bridge").is_some_and(|v| v != "no")
        || t.get("tunnel").is_some_and(|v| v != "no")
        || t.get("area").is_some_and(|v| v == "yes")
    {
        return None;
    }
    let (left, right) = (side_tag(t, "left"), side_tag(t, "right"));
    let width = ["sidewalk:both:width", "sidewalk:width"]
        .iter()
        .find_map(|k| t.get(*k)?.trim().parse::<f64>().ok())
        .filter(|w| (0.8..=8.0).contains(w))
        .or_else(|| class_width(hw))
        .unwrap_or(2.0);
    // a side the map leaves open can only be guessed on street classes
    let guessable = class_width(hw).is_some();
    let open = |s: Option<bool>| s.is_none() && guessable;
    if left != Some(true) && right != Some(true) && !open(left) && !open(right) {
        return None;
    }
    Some(Plan { width, left, right })
}

/// Coarse 5 m cells marking where something lies.
#[derive(Default)]
pub struct Cells(HashSet<(i64, i64)>);

const CELL: f64 = 5.0;

impl Cells {
    fn key(p: P2) -> (i64, i64) {
        ((p[0] / CELL).floor() as i64, (p[1] / CELL).floor() as i64)
    }
    /// Mark the cells along a polyline (every 2 m).
    pub fn add_line(&mut self, line: &[P2]) {
        for w in line.windows(2) {
            let l = ((w[1][0] - w[0][0]).powi(2) + (w[1][1] - w[0][1]).powi(2)).sqrt();
            let n = (l / 2.0).ceil().max(1.0) as usize;
            for i in 0..=n {
                let t = i as f64 / n as f64;
                self.0.insert(Self::key([
                    w[0][0] + (w[1][0] - w[0][0]) * t,
                    w[0][1] + (w[1][1] - w[0][1]) * t,
                ]));
            }
        }
    }
    pub fn has(&self, p: P2) -> bool {
        self.0.contains(&Self::key(p))
    }
}

/// Point at distance `s` along `line` (clamped to its ends), and the unit left normal there.
fn at(line: &[P2], s: f64) -> (P2, P2) {
    let mut left = s.max(0.0);
    let mut last = (line[0], [0.0, 1.0]);
    for w in line.windows(2) {
        let (dx, dy) = (w[1][0] - w[0][0], w[1][1] - w[0][1]);
        let l = (dx * dx + dy * dy).sqrt();
        if l < 1e-9 {
            continue;
        }
        let nrm = [-dy / l, dx / l];
        if left <= l {
            return ([w[0][0] + dx * left / l, w[0][1] + dy * left / l], nrm);
        }
        left -= l;
        last = (w[1], nrm);
    }
    last
}

fn length(line: &[P2]) -> f64 {
    line.windows(2)
        .map(|w| ((w[1][0] - w[0][0]).powi(2) + (w[1][1] - w[0][1]).powi(2)).sqrt())
        .sum()
}

/// For a side the map leaves open: true when buildings line it (a third of the points every
/// 10 m along have a building within 15 m beyond the sidewalk) and no mapped footway runs along
/// it already.
pub fn guess_side(
    line: &[P2],
    half: f64,
    width: f64,
    sign: f64,
    buildings: &Cells,
    footways: &Cells,
) -> bool {
    let total = length(line);
    if total < 20.0 {
        return false;
    }
    let n = (total / 10.0).floor().max(1.0) as usize;
    let (mut built, mut walked) = (0, 0);
    for i in 0..n {
        let (p, nrm) = at(line, (i as f64 + 0.5) * total / n as f64);
        let off = |d: f64| [p[0] + nrm[0] * sign * d, p[1] + nrm[1] * sign * d];
        if [2.0, 6.0, 10.0, 15.0]
            .iter()
            .any(|d| buildings.has(off(half + width + d)))
        {
            built += 1;
        }
        if [1.0, 3.0, 5.0].iter().any(|d| footways.has(off(half + d))) {
            walked += 1;
        }
    }
    built * 3 >= n && walked * 3 < n
}

/// Where a sidewalk stops at a junction: which way its road leaves there, the sidewalk's edge
/// at the kerb and its far edge, and the side it is on, looking away from the junction.
#[derive(Debug, Clone, Copy)]
pub struct End {
    pub at: (i64, i64),
    pub out: P2,
    pub inner: P2,
    pub outer: P2,
    pub left: bool,
}

/// The ends of the sidewalk on one side of `line`, at the cuts for the junctions `nodes` (one
/// for each of `cuts`).
pub fn ends(
    line: &[P2],
    half: f64,
    width: f64,
    sign: f64,
    cuts: &[(f64, f64)],
    nodes: &[(i64, i64)],
    out: &mut Vec<End>,
) {
    let total = length(line);
    for (k, (&(c0, c1), &node)) in cuts.iter().zip(nodes).enumerate() {
        for (s, way) in [(c0, -1.0), (c1, 1.0)] {
            // off the line's end, or in the next junction's own gap: no sidewalk there
            let other = |(j, c): (usize, &(f64, f64))| j != k && s > c.0 && s < c.1;
            if s < 0.3 || s > total - 0.3 || cuts.iter().enumerate().any(other) {
                continue;
            }
            let (p, n) = at(line, s);
            let edge = |d: f64| [p[0] + n[0] * sign * d, p[1] + n[1] * sign * d];
            out.push(End {
                at: node,
                out: [n[1] * way, -n[0] * way],
                inner: edge(half),
                outer: edge(half + width),
                left: sign * way > 0.0,
            });
        }
    }
}

/// How far from a junction the sidewalk on one side of an arm (its left, looking away) must
/// stop so as not to cross the next arm's, where the two leave at a narrow angle. `way` is the
/// arm's direction, `far` how far its sidewalk's outer edge lies from the middle.
pub fn clear_of(way: f64, left: bool, arms: &[f64], far: f64) -> f64 {
    use std::f64::consts::{FRAC_PI_2, TAU};
    arms.iter()
        .map(|a| if left { a - way } else { way - a }.rem_euclid(TAU))
        .filter(|t| (0.05..FRAC_PI_2).contains(t))
        .map(|t| (far / (t / 2.0).tan() + 0.5).min(60.0))
        .fold(0.0, f64::max)
}

/// Where two lines, each a point and a direction, cross.
fn meet(p: P2, d: P2, q: P2, e: P2) -> Option<P2> {
    let k = d[0] * e[1] - d[1] * e[0];
    if k.abs() < 0.17 {
        return None; // within ten degrees of parallel
    }
    let t = ((q[0] - p[0]) * e[1] - (q[1] - p[1]) * e[0]) / k;
    Some([p[0] + d[0] * t, p[1] + d[1] * t])
}

/// Take the sidewalks round the corners of junctions, where two neighbouring roads both have
/// one on the side they share. `arms` are the directions of all the roads at each junction: no
/// corner reaches over a road between the two. Returns metres drawn.
pub fn round_corners(
    ends: &[End],
    arms: &HashMap<(i64, i64), Vec<f64>>,
    z: &dyn Fn(f64, f64) -> f64,
    top: &mut Mesh,
    kerb: &mut Mesh,
) -> f64 {
    use std::f64::consts::TAU;
    let mut at: std::collections::BTreeMap<(i64, i64), Vec<&End>> = Default::default();
    for e in ends {
        at.entry(e.at).or_default().push(e);
    }
    let turn = |from: f64, to: f64| (to - from).rem_euclid(TAU);
    let near = |a: f64, b: f64| turn(a, b).min(turn(b, a));
    let mut done = 0.0;
    for (node, here) in at {
        let Some(arms) = arms.get(&node) else {
            continue;
        };
        // the arm an end belongs to: the one nearest to its own direction
        let arm = |e: &End| {
            let a = e.out[1].atan2(e.out[0]);
            arms.iter()
                .copied()
                .min_by(|x, y| near(*x, a).total_cmp(&near(*y, a)))
                .filter(|x| near(*x, a) < 0.5)
        };
        for a in here.iter().filter(|e| e.left) {
            let Some(from) = arm(a) else { continue };
            let Some(next) = arms
                .iter()
                .copied()
                .filter(|x| near(*x, from) > 0.05)
                .min_by(|x, y| turn(from, *x).total_cmp(&turn(from, *y)))
            else {
                continue;
            };
            let wide = turn(from, next);
            let Some(b) = here
                .iter()
                .find(|e| !e.left && arm(e).is_some_and(|x| near(x, next) < 0.05))
            else {
                continue;
            };
            if !(0.35..4.0).contains(&wide) {
                continue;
            }
            // each edge bends where the two straight ones would meet
            let bend = |p: P2, q: P2| -> P2 {
                let mid = [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0];
                let gap = (q[0] - p[0]).hypot(q[1] - p[1]);
                meet(p, a.out, q, b.out)
                    .filter(|c| (c[0] - mid[0]).hypot(c[1] - mid[1]) < 1.5 * gap)
                    .unwrap_or(mid)
            };
            let (ci, co) = (bend(a.inner, b.inner), bend(a.outer, b.outer));
            const N: usize = 6;
            let on = |p: P2, c: P2, q: P2, k: usize| -> P2 {
                let t = k as f64 / N as f64;
                let w = [(1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t];
                [
                    w[0] * p[0] + w[1] * c[0] + w[2] * q[0],
                    w[0] * p[1] + w[1] * c[1] + w[2] * q[1],
                ]
            };
            let p = |q: P2, up: f64| [q[0] as f32, q[1] as f32, (z(q[0], q[1]) + up) as f32];
            for k in 0..N {
                let (i0, i1) = (on(a.inner, ci, b.inner, k), on(a.inner, ci, b.inner, k + 1));
                let (o0, o1) = (on(a.outer, co, b.outer, k), on(a.outer, co, b.outer, k + 1));
                top.quad(p(o0, KERB), p(o1, KERB), p(i1, KERB), p(i0, KERB));
                kerb.quad(p(i1, -0.05), p(i0, -0.05), p(i0, KERB), p(i1, KERB));
                kerb.quad(p(o0, -0.05), p(o1, -0.05), p(o1, KERB), p(o0, KERB));
                done += (i1[0] - i0[0]).hypot(i1[1] - i0[1]);
            }
        }
    }
    done
}

/// Draw a sidewalk on one side (`sign` +1 left, -1 right) of the road centre line `line`, the
/// road `half` wide each side, leaving out the stretches in `cuts`. `z` is the road surface
/// height. Returns metres drawn.
#[allow(clippy::too_many_arguments)]
pub fn draw(
    line: &[P2],
    half: f64,
    width: f64,
    sign: f64,
    cuts: &[(f64, f64)],
    z: &dyn Fn(f64, f64) -> f64,
    top: &mut Mesh,
    kerb: &mut Mesh,
    gutter: &mut Mesh,
) -> f64 {
    // a node repeated in place would hide the bend from the mitre and the corner piece
    let mut pts: Vec<P2> = Vec::with_capacity(line.len());
    for q in line {
        if pts
            .last()
            .is_none_or(|l: &P2| (q[0] - l[0]).hypot(q[1] - l[1]) > 1e-6)
        {
            pts.push(*q);
        }
    }
    let line = &pts[..];
    let mut done = 0.0;
    let mut s0 = 0.0;
    // on the inside of a bend the two straight pieces overlap: cut both back along the
    // bisector (a mitre), by tan(turn / 2) per metre out from the road's centre line
    let mitre: Vec<f64> = (0..line.len())
        .map(|i| {
            if i == 0 || i + 1 == line.len() {
                return 0.0;
            }
            let (u, v) = (
                [line[i][0] - line[i - 1][0], line[i][1] - line[i - 1][1]],
                [line[i + 1][0] - line[i][0], line[i + 1][1] - line[i][1]],
            );
            let (lu, lv) = (u[0].hypot(u[1]), v[0].hypot(v[1]));
            let cross = u[0] * v[1] - u[1] * v[0];
            if lu < 1e-6 || lv < 1e-6 || cross * sign <= 0.0 {
                return 0.0;
            }
            let turn = ((u[0] * v[0] + u[1] * v[1]) / (lu * lv))
                .clamp(-1.0, 1.0)
                .acos();
            // capped only to keep a near U-turn finite; each cut stops at the segment's middle
            (turn / 2.0).tan().min(100.0)
        })
        .collect();
    for (j, seg) in line.windows(2).enumerate() {
        let (a, b) = (seg[0], seg[1]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = (dx * dx + dy * dy).sqrt();
        if l < 1e-6 {
            continue;
        }
        let (ux, uy) = (dx / l, dy / l);
        let (nx, ny) = (-uy * sign, ux * sign);
        let mut on = vec![(s0, s0 + l)];
        for &(c0, c1) in cuts {
            on = on
                .into_iter()
                .flat_map(|(p0, p1)| {
                    let mut r = Vec::new();
                    if c0 > p0 {
                        r.push((p0, p1.min(c0)));
                    }
                    if c1 < p1 {
                        r.push((p0.max(c1), p1));
                    }
                    r.into_iter().filter(|(x, y)| y - x > 0.3)
                })
                .collect();
        }
        for (p0, p1) in on {
            done += p1 - p0;
            // pieces of at most 5 m where the ground bends, one piece where it is straight
            let mut steps = ((p1 - p0) / 5.0).ceil().max(1.0) as usize;
            let along = |t: f64| {
                let q = [a[0] + ux * (t - s0), a[1] + uy * (t - s0)];
                z(q[0], q[1])
            };
            let (z0, z1) = (along(p0), along(p1));
            if (1..steps).all(|i| {
                let f = i as f64 / steps as f64;
                (along(p0 + (p1 - p0) * f) - (z0 + (z1 - z0) * f)).abs() < 0.01
            }) {
                steps = 1;
            }
            for i in 0..steps {
                let t0 = p0 + (p1 - p0) * i as f64 / steps as f64 - s0;
                let t1 = p0 + (p1 - p0) * (i + 1) as f64 / steps as f64 - s0;
                let xy = |t: f64, o: f64| [a[0] + ux * t + nx * o, a[1] + uy * t + ny * o];
                let p = |q: P2, up: f64| [q[0] as f32, q[1] as f32, (z(q[0], q[1]) + up) as f32];
                // the mitre at a segment's own ends, never past its middle
                let cut = |at_end: bool, o: f64| {
                    let m = if at_end { mitre[j + 1] } else { mitre[j] };
                    (m * o).min(l / 2.0)
                };
                let (si, so) = if t0 < 1e-9 {
                    (cut(false, half), cut(false, half + width))
                } else {
                    (0.0, 0.0)
                };
                let (ei, eo) = if t1 > l - 1e-9 {
                    (cut(true, half), cut(true, half + width))
                } else {
                    (0.0, 0.0)
                };
                let (i0, i1) = (xy(t0 + si, half), xy(t1 - ei, half));
                let (o0, o1) = (xy(t0 + so, half + width), xy(t1 - eo, half + width));
                // the gutter: a strip of concrete on the road along the kerb
                let (g0, g1) = (xy(t0 + si, half - 0.35), xy(t1 - ei, half - 0.35));
                if sign > 0.0 {
                    gutter.quad(
                        p(g0, GUTTER_UP),
                        p(g1, GUTTER_UP),
                        p(i1, GUTTER_UP),
                        p(i0, GUTTER_UP),
                    );
                } else {
                    gutter.quad(
                        p(g1, GUTTER_UP),
                        p(g0, GUTTER_UP),
                        p(i0, GUTTER_UP),
                        p(i1, GUTTER_UP),
                    );
                }
                // top, wound counter-clockwise seen from above on either side
                if sign > 0.0 {
                    top.quad(p(i0, KERB), p(i1, KERB), p(o1, KERB), p(o0, KERB));
                    kerb.quad(p(i0, -0.05), p(i1, -0.05), p(i1, KERB), p(i0, KERB));
                    kerb.quad(p(o1, -0.05), p(o0, -0.05), p(o0, KERB), p(o1, KERB));
                } else {
                    top.quad(p(i1, KERB), p(i0, KERB), p(o0, KERB), p(o1, KERB));
                    kerb.quad(p(i1, -0.05), p(i0, -0.05), p(i0, KERB), p(i1, KERB));
                    kerb.quad(p(o0, -0.05), p(o1, -0.05), p(o1, KERB), p(o0, KERB));
                }
            }
        }
        s0 += l;
    }
    done += corners(line, half, width, sign, cuts, z, top, kerb);
    done
}

/// Fill the outside of each bend on this side, where the straight pieces leave a wedge open:
/// a ring sector from the road's edge to the sidewalk's, with its kerb faces. Returns metres
/// added (along the sidewalk's middle).
#[allow(clippy::too_many_arguments)]
fn corners(
    line: &[P2],
    half: f64,
    width: f64,
    sign: f64,
    cuts: &[(f64, f64)],
    z: &dyn Fn(f64, f64) -> f64,
    top: &mut Mesh,
    kerb: &mut Mesh,
) -> f64 {
    let mut added = 0.0;
    let mut s = 0.0;
    for i in 1..line.len().saturating_sub(1) {
        let (a, q, b) = (line[i - 1], line[i], line[i + 1]);
        let (u, v) = ([q[0] - a[0], q[1] - a[1]], [b[0] - q[0], b[1] - q[1]]);
        let (lu, lv) = (u[0].hypot(u[1]), v[0].hypot(v[1]));
        s += lu;
        if lu < 1e-6 || lv < 1e-6 || cuts.iter().any(|&(c0, c1)| (c0..=c1).contains(&s)) {
            continue;
        }
        // the open wedge is on the side the road turns away from
        let cross = u[0] * v[1] - u[1] * v[0];
        if cross * sign >= 0.0 {
            continue;
        }
        // angles of this side's normal before and after the bend, with the normal at angle a
        // being (sin a, cos a)
        let a1 = (-u[1] / lu * sign).atan2(u[0] / lu * sign);
        let a2 = (-v[1] / lv * sign).atan2(v[0] / lv * sign);
        let mut sweep = a2 - a1;
        while sweep > std::f64::consts::PI {
            sweep -= std::f64::consts::TAU;
        }
        while sweep < -std::f64::consts::PI {
            sweep += std::f64::consts::TAU;
        }
        let steps = (sweep.abs() / 15f64.to_radians()).ceil().max(1.0) as usize;
        let at = |t: f64, r: f64| {
            let ang = a1 + sweep * t;
            // the normal at angle ang is (sin ang, cos ang) in this parametrisation
            [q[0] + r * ang.sin(), q[1] + r * ang.cos()]
        };
        let p = |x: P2, up: f64| [x[0] as f32, x[1] as f32, (z(x[0], x[1]) + up) as f32];
        let (ri, ro) = (half, half + width);
        // a quad wound so its normal points along `want` (up, or away from / towards the bend)
        let face = |m: &mut Mesh, c: [[f32; 3]; 4], want: [f64; 3]| {
            let (e1, e2) = (
                [c[1][0] - c[0][0], c[1][1] - c[0][1], c[1][2] - c[0][2]],
                [c[2][0] - c[0][0], c[2][1] - c[0][1], c[2][2] - c[0][2]],
            );
            let n = [
                e1[1] * e2[2] - e1[2] * e2[1],
                e1[2] * e2[0] - e1[0] * e2[2],
                e1[0] * e2[1] - e1[1] * e2[0],
            ];
            let dot = n[0] as f64 * want[0] + n[1] as f64 * want[1] + n[2] as f64 * want[2];
            if dot >= 0.0 {
                m.quad(c[0], c[1], c[2], c[3]);
            } else {
                m.quad(c[3], c[2], c[1], c[0]);
            }
        };
        for k in 0..steps {
            let (t0, t1) = (k as f64 / steps as f64, (k + 1) as f64 / steps as f64);
            let (i0, i1, o0, o1) = (at(t0, ri), at(t1, ri), at(t0, ro), at(t1, ro));
            let mid = at((t0 + t1) / 2.0, 1.0);
            let out = [mid[0] - q[0], mid[1] - q[1], 0.0];
            let inw = [-out[0], -out[1], 0.0];
            face(
                top,
                [p(i0, KERB), p(i1, KERB), p(o1, KERB), p(o0, KERB)],
                [0.0, 0.0, 1.0],
            );
            // the kerb faces the road; the outer edge faces away from it
            face(
                kerb,
                [p(i0, -0.05), p(i1, -0.05), p(i1, KERB), p(i0, KERB)],
                inw,
            );
            face(
                kerb,
                [p(o0, -0.05), p(o1, -0.05), p(o1, KERB), p(o0, KERB)],
                out,
            );
        }
        added += sweep.abs() * (half + width / 2.0);
    }
    added
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(kv: &[(&str, &str)]) -> Tags {
        kv.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn the_map_decides_first() {
        let p = plan(&tags(&[("highway", "residential"), ("sidewalk", "left")])).unwrap();
        assert_eq!((p.left, p.right), (Some(true), Some(false)));
        let p = plan(&tags(&[("highway", "service"), ("sidewalk", "both")]));
        assert!(p.is_none(), "service roads never");
        // separate: the footway is mapped on its own
        assert!(plan(&tags(&[("highway", "primary"), ("sidewalk", "separate")])).is_none());
        let p = plan(&tags(&[("highway", "primary"), ("sidewalk:right", "yes")])).unwrap();
        assert_eq!(p.right, Some(true));
        assert_eq!(p.left, None);
        // untagged street: open on both sides, width by class
        let p = plan(&tags(&[("highway", "secondary")])).unwrap();
        assert_eq!((p.left, p.right, p.width), (None, None, 3.0));
        // untagged track: nothing
        assert!(plan(&tags(&[("highway", "living_street")])).is_none());
    }

    #[test]
    fn guessed_only_where_buildings_line_the_street() {
        let line = [[0.0, 0.0], [100.0, 0.0]];
        let mut b = Cells::default();
        // a row of buildings 10 m north of the road centre (left side)
        b.add_line(&[[0.0, 10.0], [100.0, 10.0]]);
        let f = Cells::default();
        assert!(guess_side(&line, 4.5, 2.0, 1.0, &b, &f));
        assert!(!guess_side(&line, 4.5, 2.0, -1.0, &b, &f));
        // a mapped footway along the left side: no second sidewalk
        let mut f = Cells::default();
        f.add_line(&[[0.0, 7.0], [100.0, 7.0]]);
        assert!(!guess_side(&line, 4.5, 2.0, 1.0, &b, &f));
    }

    #[test]
    fn the_outside_of_a_bend_is_closed() {
        // east, then north: the open wedge is on the right (south-east) side
        let line = [[0.0, 0.0], [30.0, 0.0], [30.0, 30.0]];
        let (mut top, mut kerb) = (Mesh::default(), Mesh::default());
        draw(
            &line,
            4.0,
            2.0,
            -1.0,
            &[],
            &|_, _| 0.0,
            &mut top,
            &mut kerb,
            &mut Mesh::default(),
        );
        // a top vertex on the diagonal, 6 m out from the bend
        let d = 6.0 / 2f64.sqrt();
        assert!(
            top.positions
                .iter()
                .any(|p| ((p[0] as f64) - (30.0 + d)).abs() < 0.05
                    && ((p[1] as f64) + d).abs() < 0.05)
        );
        assert!(top.normals.iter().all(|n| n[2] > 0.99));
        // the inside of the bend (left) gets no extra piece
        let (mut t2, mut k2) = (Mesh::default(), Mesh::default());
        draw(
            &line,
            4.0,
            2.0,
            1.0,
            &[],
            &|_, _| 0.0,
            &mut t2,
            &mut k2,
            &mut Mesh::default(),
        );
        assert_eq!(t2.indices.len(), 2 * 6, "two straight pieces only");
        // and they meet on the bisector, not overlapping: both end at (26, 4) and (24, 6)
        for c in [[26.0f32, 4.0], [24.0, 6.0]] {
            let n = t2
                .positions
                .iter()
                .filter(|p| (p[0] - c[0]).abs() < 1e-3 && (p[1] - c[1]).abs() < 1e-3)
                .count();
            assert_eq!(n, 2, "{c:?}");
        }
        // every kerb face on the corner faces away from or towards the bend, never up or down
        assert!(kerb.normals.iter().all(|n| n[2].abs() < 1e-3));
    }

    #[test]
    fn the_sidewalk_turns_the_corner_of_a_crossing() {
        // roads from the middle to the east and the north, 8 m wide, sidewalks 2 m
        let mut e = Vec::new();
        let node = (0, 0);
        for (line, sign) in [
            ([[0.0, 0.0], [50.0, 0.0]], 1.0),
            ([[0.0, 0.0], [0.0, 50.0]], -1.0),
        ] {
            ends(&line, 4.0, 2.0, sign, &[(-7.0, 7.0)], &[node], &mut e);
        }
        assert_eq!(e.len(), 2);
        let quarter = std::f64::consts::FRAC_PI_2;
        let (mut top, mut kerb) = (Mesh::default(), Mesh::default());
        let mut go = |arms: Vec<f64>| {
            let arms = [(node, arms)].into_iter().collect();
            round_corners(&e, &arms, &|_, _| 0.0, &mut top, &mut kerb)
        };
        // a road between the two: no corner over it
        assert_eq!(go(vec![0.0, quarter / 2.0, quarter]), 0.0);
        assert!(go(vec![0.0, quarter, -quarter]) > 3.0);
        assert!(top.normals.iter().all(|n| n[2] > 0.99));
        // it joins both ends and keeps off either road
        for want in [[7.0f32, 4.0], [7.0, 6.0], [4.0, 7.0], [6.0, 7.0]] {
            let hit = |p: &[f32; 3]| (p[0] - want[0]).hypot(p[1] - want[1]) < 1e-3;
            assert!(top.positions.iter().any(hit), "{want:?}");
        }
        assert!(top.positions.iter().all(|p| p[0] > 3.99 && p[1] > 3.99));
        // a narrow fork: the two outer edges (6 m out) are clear of each other
        let t = 0.4f64;
        let r = clear_of(0.0, true, &[0.0, t, 3.0], 6.0);
        assert!(r * (t / 2.0).tan() > 6.0 && r < 60.0);
        assert_eq!(clear_of(0.0, false, &[0.0, t, 3.0], 6.0), 0.0);
    }

    #[test]
    fn a_repeated_node_does_not_hide_the_bend() {
        let plain = [[0.0, 0.0], [30.0, 0.0], [30.0, 30.0]];
        let twice = [[0.0, 0.0], [30.0, 0.0], [30.0, 0.0], [30.0, 30.0]];
        for sign in [1.0, -1.0] {
            let (mut a, mut ak) = (Mesh::default(), Mesh::default());
            let (mut b, mut bk) = (Mesh::default(), Mesh::default());
            draw(
                &plain,
                4.0,
                2.0,
                sign,
                &[],
                &|_, _| 0.0,
                &mut a,
                &mut ak,
                &mut Mesh::default(),
            );
            draw(
                &twice,
                4.0,
                2.0,
                sign,
                &[],
                &|_, _| 0.0,
                &mut b,
                &mut bk,
                &mut Mesh::default(),
            );
            assert_eq!(a.positions, b.positions);
        }
    }

    #[test]
    fn drawn_with_cuts_and_facing_up() {
        let line = [[0.0, 0.0], [50.0, 0.0]];
        let (mut top, mut kerb) = (Mesh::default(), Mesh::default());
        let m = draw(
            &line,
            4.0,
            2.0,
            -1.0,
            &[(20.0, 30.0)],
            &|_, _| 0.0,
            &mut top,
            &mut kerb,
            &mut Mesh::default(),
        );
        assert!((m - 40.0).abs() < 1e-9);
        // the top faces up and lies on the right (south) side, 4-6 m out, 15 cm up
        assert!(top.normals.iter().all(|n| n[2] > 0.99));
        for p in &top.positions {
            assert!((-6.001..=-3.999).contains(&(p[1] as f64)), "{p:?}");
            assert!((p[2] - 0.15).abs() < 1e-6);
            assert!(!(20.0..30.0).contains(&(p[0] as f64)) || p[0] == 20.0);
        }
    }
}
