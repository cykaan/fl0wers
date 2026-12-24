// SPDX-License-Identifier: MIT OR Apache-2.0
//! Everything on the map that is not a building, road or single tree: bridges and footbridges
//! (decks, railings, pillars, stairs, ramps), railways, walls and fences, kiosks, bus shelters,
//! benches, street lamps, signals, fountains, monuments, poles and masts, and ground covers
//! (parks, grass, water, squares, parking, pitches, woods) plus rivers and tree rows.
//!
//! Each kind lands in its own scene node (`street_furniture`, `bridges`, `ground_green`...),
//! so an engine can swap them for its own assets.

use crate::build::Projection;
use crate::mesh::{self, Mesh};
use crate::osm::{OsmData, Tags};
use crate::roof::P2;
use std::collections::{BTreeMap, HashMap, HashSet};

/// A shelter open on its sides: a roof on posts, drawn as such even when the map calls it a
/// building (`amenity=shelter` with `shelter_type` picnic_shelter, gazebo, sun_shelter,
/// public_transport or pavilion, or `building=gazebo|pavilion` of one storey). A lean-to or hut keeps its walls.
/// Only shelters mapped as ways: one mapped as a multipolygon relation stays a building.
pub fn open_shelter(t: &Tags) -> bool {
    // (a pavilion of several storeys, or one that is a museum, is a house: Küçüksu's)
    let house = is(t, "tourism", &["museum", "gallery", "hotel"])
        || num(t, "building:levels").is_some_and(|n| n > 1.0);
    is(t, "building", &["gazebo", "pavilion"]) && !house
        || is(t, "amenity", &["shelter"])
            && is(
                t,
                "shelter_type",
                &[
                    "picnic_shelter",
                    "gazebo",
                    "sun_shelter",
                    "public_transport",
                    "pavilion",
                ],
            )
            && !is(t, "building", &["house", "hut", "cabin", "shed", "garage"])
}

/// A roof with no walls under it (`building=roof`: a fuel station's canopy, a covered yard,
/// a carport roof), drawn on columns like `man_made=canopy`. Only ways: one in a
/// multipolygon relation stays a building.
pub fn walls_free_roof(t: &Tags) -> bool {
    is(t, "building", &["roof"])
}

/// Where a canopy of `len` along `u` by `wid`, centred at `c`, has its columns: one row
/// down the middle (two, at a quarter of the width in from each side, over 10 m wide), one
/// every 8 m along it (a metre in from each end).
pub(crate) fn canopy_columns(c: P2, u: P2, len: f64, wid: f64) -> Vec<P2> {
    let v = [-u[1], u[0]];
    let cols = ((len - 2.0) / 8.0).floor().max(0.0) as usize + 1;
    let rows: &[f64] = if wid > 10.0 { &[-0.25, 0.25] } else { &[0.0] };
    let mut out = Vec::new();
    for i in 0..cols {
        let a = if cols == 1 {
            0.0
        } else {
            -(len - 2.0) / 2.0 + (len - 2.0) * i as f64 / (cols - 1) as f64
        };
        for &f in rows {
            out.push([
                c[0] + u[0] * a + v[0] * f * wid,
                c[1] + u[1] * a + v[1] * f * wid,
            ]);
        }
    }
    out
}

/// One output node: name, material name, colour (sRGB), roughness, mesh.
pub struct Layer {
    pub name: &'static str,
    pub material: &'static str,
    pub color: [f32; 3],
    pub roughness: f32,
    pub mesh: Mesh,
}

#[derive(Default)]
pub struct Features {
    pub layers: Vec<Layer>,
    /// What was drawn, by kind.
    pub counts: BTreeMap<&'static str, usize>,
    /// Road ways drawn here (bridges) or not at all (tunnels): the road pass skips them.
    pub skip_ways: HashSet<i64>,
    /// Road end points that meet a raised deck: (x, y, height above ground). Roads rise to them.
    pub ramps: Vec<(P2, f64)>,
    /// Extra trees (tree rows, woods): x, y.
    /// with the tags that tell their kind (species, genus, leaf type)
    pub trees: Vec<(P2, Tags)>,
    /// Bridge decks: centre line, top height per point, half width.
    pub decks: Vec<(Vec<P2>, Vec<f64>, f64)>,
    /// Each deck's box (west, south, east, north, its reach included), made on first use by
    /// `deck_top`, so far decks are passed over at a glance. `decks` is complete by then:
    /// only `build` here adds to it, and `deck_top` is called after it (build.rs).
    deck_boxes: std::sync::OnceLock<Vec<[f64; 4]>>,
    /// Pitches and running tracks (outer rings; not whole stadium grounds), for grandstands
    /// to face.
    pub pitches: Vec<Vec<P2>>,
}

impl Features {
    /// Top of a bridge deck under (x, y), if any.
    pub fn deck_top(&self, p: P2) -> Option<f64> {
        let boxes = self.deck_boxes.get_or_init(|| {
            self.decks
                .iter()
                .map(|(line, _, half)| {
                    let r = half + 1.0;
                    line.iter()
                        .fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| {
                            [
                                b[0].min(q[0] - r),
                                b[1].min(q[1] - r),
                                b[2].max(q[0] + r),
                                b[3].max(q[1] + r),
                            ]
                        })
                })
                .collect()
        });
        let mut best: Option<f64> = None;
        for ((line, z, half), bb) in self.decks.iter().zip(boxes) {
            if p[0] < bb[0] || p[0] > bb[2] || p[1] < bb[1] || p[1] > bb[3] {
                continue;
            }
            for i in 0..line.len().saturating_sub(1) {
                let (a, b) = (line[i], line[i + 1]);
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let l2 = (dx * dx + dy * dy).max(1e-9);
                let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0);
                let (qx, qy) = (a[0] + dx * t, a[1] + dy * t);
                let d = ((p[0] - qx).powi(2) + (p[1] - qy).powi(2)).sqrt();
                if d <= half + 1.0 {
                    let zz = z[i] + (z[i + 1] - z[i]) * t;
                    best = Some(best.map_or(zz, |b: f64| b.max(zz)));
                }
            }
        }
        best
    }
}

const DECK: f64 = 0.8;

fn num(t: &Tags, k: &str) -> Option<f64> {
    t.get(k)?
        .trim()
        .trim_end_matches('m')
        .trim()
        .replace(',', ".")
        .parse()
        .ok()
}

fn is(t: &Tags, k: &str, v: &[&str]) -> bool {
    t.get(k).is_some_and(|x| v.contains(&x.as_str()))
}

/// The tags that say what kind of tree grows somewhere.
fn tree_tags(t: &Tags) -> Tags {
    [
        "species",
        "genus",
        "taxon",
        "leaf_type",
        "leaf_cycle",
        "species:en",
        "species:tr",
    ]
    .iter()
    .filter_map(|k| t.get(*k).map(|v| (k.to_string(), v.clone())))
    .collect()
}

fn len(line: &[P2]) -> f64 {
    line.windows(2)
        .map(|s| ((s[1][0] - s[0][0]).powi(2) + (s[1][1] - s[0][1]).powi(2)).sqrt())
        .sum()
}

/// Counter-clockwise rectangle centred on (cx, cy), sides sx (along yaw) and sy.
fn rect(cx: f64, cy: f64, sx: f64, sy: f64, yaw: f64) -> Vec<P2> {
    let (c, s) = (yaw.cos(), yaw.sin());
    [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
        .iter()
        .map(|(a, b)| {
            let (dx, dy) = (a * sx / 2.0, b * sy / 2.0);
            [cx + dx * c - dy * s, cy + dx * s + dy * c]
        })
        .collect()
}

fn ngon(cx: f64, cy: f64, r: f64, n: usize) -> Vec<P2> {
    (0..n)
        .map(|i| {
            let a = i as f64 / n as f64 * std::f64::consts::TAU;
            [cx + r * a.cos(), cy + r * a.sin()]
        })
        .collect()
}

fn solid(m: &mut Mesh, ring: &[P2], z0: f64, z1: f64) {
    if let Some(x) = mesh::extrude(ring, z0, z1) {
        m.append(&x);
    }
}

#[allow(clippy::too_many_arguments)]
fn cube(m: &mut Mesh, cx: f64, cy: f64, z0: f64, sx: f64, sy: f64, h: f64, yaw: f64) {
    solid(m, &rect(cx, cy, sx, sy, yaw), z0, z0 + h);
}

/// Shift a polyline sideways by `d` (left positive), mitred at the corners.
pub(crate) fn offset(line: &[P2], d: f64) -> Vec<P2> {
    let n = line.len();
    (0..n)
        .map(|i| {
            let a = line[i.saturating_sub(1)];
            let b = line[(i + 1).min(n - 1)];
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let l = (dx * dx + dy * dy).sqrt().max(1e-9);
            [line[i][0] - dy / l * d, line[i][1] + dx / l * d]
        })
        .collect()
}

/// A band of width `w` along a polyline, solid between a bottom and a top height per vertex.
fn strip(line: &[P2], w: f64, zb: &dyn Fn(usize) -> f64, zt: &dyn Fn(usize) -> f64) -> Mesh {
    let mut m = Mesh::default();
    if line.len() < 2 {
        return m;
    }
    let l = offset(line, w / 2.0);
    let r = offset(line, -w / 2.0);
    let f = |p: P2, z: f64| [p[0] as f32, p[1] as f32, z as f32];
    for i in 0..line.len() - 1 {
        let j = i + 1;
        m.quad(
            f(l[i], zt(i)),
            f(r[i], zt(i)),
            f(r[j], zt(j)),
            f(l[j], zt(j)),
        );
        m.quad(
            f(r[i], zb(i)),
            f(l[i], zb(i)),
            f(l[j], zb(j)),
            f(r[j], zb(j)),
        );
        m.quad(
            f(l[j], zb(j)),
            f(l[i], zb(i)),
            f(l[i], zt(i)),
            f(l[j], zt(j)),
        );
        m.quad(
            f(r[i], zb(i)),
            f(r[j], zb(j)),
            f(r[j], zt(j)),
            f(r[i], zt(i)),
        );
    }
    let e = line.len() - 1;
    m.quad(
        f(l[0], zb(0)),
        f(r[0], zb(0)),
        f(r[0], zt(0)),
        f(l[0], zt(0)),
    );
    m.quad(
        f(r[e], zb(e)),
        f(l[e], zb(e)),
        f(l[e], zt(e)),
        f(r[e], zt(e)),
    );
    m
}

/// A wall, fence or hedge standing on the ground along a line.
pub(crate) fn wall(line: &[P2], thick: f64, h: f64, gz: &dyn Fn(f64, f64) -> f64) -> Mesh {
    let d = mesh::densify_on(line, 4.0, gz);
    let g: Vec<f64> = d.iter().map(|p| gz(p[0], p[1])).collect();
    strip(&d, thick, &|i| g[i] - 0.2, &|i| g[i] + h)
}

/// Steps going down along `line` (first point at the top, `top` metres above ground there).
fn stairs(line: &[P2], w: f64, top: f64, gz: &dyn Fn(f64, f64) -> f64) -> Mesh {
    let mut m = Mesh::default();
    let total = len(line);
    if total < 0.5 || top <= 0.0 {
        return m;
    }
    let rise = 0.18;
    let n = (top / rise).ceil() as usize;
    let tread = (total / n as f64).clamp(0.22, 0.4);
    let mut s = 0.0;
    let mut k = 0;
    let g0 = gz(line[0][0], line[0][1]);
    while k < n {
        let (p, dir) = point_at(line, s + tread / 2.0);
        let ztop = g0 + top - (k as f64) * rise;
        let gb = gz(p[0], p[1]);
        if ztop <= gb + 0.05 {
            break;
        }
        cube(&mut m, p[0], p[1], gb - 0.1, tread, w, ztop - gb + 0.1, dir);
        s += tread;
        k += 1;
    }
    m
}

/// Point and heading (radians) at distance `s` along a polyline (clamped, extended past the end).
fn point_at(line: &[P2], s: f64) -> (P2, f64) {
    let mut left = s;
    for w in line.windows(2) {
        let (dx, dy) = (w[1][0] - w[0][0], w[1][1] - w[0][1]);
        let l = (dx * dx + dy * dy).sqrt();
        if l < 1e-9 {
            continue;
        }
        if left <= l {
            return (
                [w[0][0] + dx * left / l, w[0][1] + dy * left / l],
                dy.atan2(dx),
            );
        }
        left -= l;
    }
    let n = line.len();
    let (a, b) = (line[n - 2], line[n - 1]);
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l = (dx * dx + dy * dy).sqrt().max(1e-9);
    ([b[0] + dx / l * left, b[1] + dy / l * left], dy.atan2(dx))
}

/// `ring` with `holes` cut out of it, as one ring: each hole is joined to the outline by a cut
/// of no width, so everything that takes a ring (drawing it, `inside`, its area) leaves the
/// hole out. Holes are taken from the right; each is joined from its rightmost point straight
/// to the right, to the nearest edge on that line, so the cut crosses no other edge.
fn cut_holes(ring: Vec<P2>, mut holes: Vec<Vec<P2>>) -> Vec<P2> {
    let right = |h: &[P2]| h.iter().map(|p| p[0]).fold(f64::MIN, f64::max);
    holes.retain(|h| h.len() >= 3 && mesh::signed_area(h).abs() > 0.5);
    holes.sort_by(|a, b| right(b).total_cmp(&right(a)));
    let mut ring = ring;
    let ccw = mesh::signed_area(&ring) > 0.0;
    for mut h in holes {
        // the hole runs the other way round than the outline
        if (mesh::signed_area(&h) > 0.0) == ccw {
            h.reverse();
        }
        let m = (0..h.len())
            // (the lowest of equals: an edge counts its lower end, so a hole that reaches the
            // outline's own right side, both cut by the area's edge, still meets it)
            .max_by(|&a, &b| {
                h[a][0]
                    .total_cmp(&h[b][0])
                    .then(h[b][1].total_cmp(&h[a][1]))
            })
            .unwrap_or(0);
        let p = h[m];
        let n = ring.len();
        // the first edge to the right of p, and where it is met
        let hit = (0..n)
            .filter_map(|i| {
                let (a, b) = (ring[i], ring[(i + 1) % n]);
                if (a[1] > p[1]) == (b[1] > p[1]) {
                    return None;
                }
                let x = a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
                (x >= p[0] - 1e-9).then_some((x, i))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        // no edge there: the hole lies outside this outline
        let Some((x, i)) = hit else { continue };
        let at = [x, p[1]];
        let mut cut = vec![at];
        cut.extend((0..=h.len()).map(|k| h[(m + k) % h.len()]));
        cut.push(at);
        ring.splice(i + 1..i + 1, cut);
    }
    ring
}

/// Clip a polygon to an axis-aligned square (Sutherland-Hodgman).
fn clip_poly(ring: &[P2], q: [f64; 4]) -> Vec<P2> {
    let mut out = ring.to_vec();
    for (axis, lim, keep_above) in [
        (0, q[0], true),
        (0, q[2], false),
        (1, q[1], true),
        (1, q[3], false),
    ] {
        let inp = std::mem::take(&mut out);
        let n = inp.len();
        if n == 0 {
            break;
        }
        let inside = |p: &P2| {
            if keep_above {
                p[axis] >= lim
            } else {
                p[axis] <= lim
            }
        };
        for i in 0..n {
            let (a, b) = (inp[i], inp[(i + 1) % n]);
            let (ia, ib) = (inside(&a), inside(&b));
            if ia {
                out.push(a);
            }
            if ia != ib {
                let t = (lim - a[axis]) / (b[axis] - a[axis]);
                out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
            }
        }
    }
    out
}

/// A basketball or tennis court to mark (`true` for basketball): one kind of court only (a
/// multi-sport pitch says nothing of its lines), and only if the area leaves it whole; a cut
/// one is counted instead.
fn court_of(
    t: &Tags,
    ring: &[P2],
    whole: &[P2],
    courts: &mut Vec<(Vec<P2>, bool)>,
    counts: &mut BTreeMap<&'static str, usize>,
) {
    if !is(t, "leisure", &["pitch"]) {
        return;
    }
    let (bb, tn) = (has_sport(t, &["basketball"]), has_sport(t, &["tennis"]));
    if bb == tn || has_sport(t, &["soccer"]) {
        return;
    }
    if ring == whole {
        courts.push((ring.to_vec(), bb));
    } else {
        *counts
            .entry("courts cut by the area (not marked)")
            .or_default() += 1;
    }
}

/// The pitch layer for a `surface=*` value: its own layer name, material and colour.
fn sport_surface(surface: Option<&str>) -> (&'static str, &'static str, [f32; 3]) {
    match surface {
        Some("clay") => ("ground_sport_clay", "sport_clay", [0.72, 0.40, 0.28]),
        Some("asphalt" | "concrete" | "paved" | "paving_stones") => {
            ("ground_sport_hard", "sport_hard", [0.46, 0.47, 0.48])
        }
        Some("tartan") => ("ground_sport_tartan", "sport_tartan", [0.66, 0.31, 0.24]),
        Some("acrylic" | "hard") => ("ground_sport_acrylic", "sport_acrylic", [0.30, 0.45, 0.58]),
        Some("sand") => ("ground_sport_sand", "sport_sand", [0.82, 0.74, 0.55]),
        _ => ("ground_sport", "sport_surface", [0.36, 0.56, 0.36]),
    }
}

/// Whether one of the sports on a `sport=*` value (several are separated by `;`) is listed.
fn has_sport(t: &Tags, any: &[&str]) -> bool {
    t.get("sport")
        .is_some_and(|v| v.split(';').any(|s| any.contains(&s.trim())))
}

/// The line without the parts of it inside these outlines. What is left reaches just into them,
/// so there is no gap beside a gate, drawn in its own shape or as a plain block.
fn clear_of(line: Vec<P2>, rings: &[Vec<P2>]) -> Vec<Vec<P2>> {
    let inside = |p: P2| {
        rings
            .iter()
            .any(|r| crate::roof::contains(r, p) || crate::roof::dist_to_ring(r, p) < 0.05)
    };
    if rings.is_empty() {
        return vec![line];
    }
    let line = mesh::densify(&line, 0.25);
    let hidden: Vec<bool> = line.iter().map(|&q| inside(q)).collect();
    let mut out = vec![Vec::new()];
    for k in 0..line.len() {
        if !hidden[k] {
            if k > 0 && hidden[k - 1] {
                out.push(vec![line[k - 1]]);
            }
            out.last_mut().unwrap().push(line[k]);
        } else if k > 0 && !hidden[k - 1] {
            out.last_mut().unwrap().push(line[k]);
        }
    }
    out.retain(|l| l.len() > 1);
    out.iter().map(|l| straightened(l)).collect()
}

/// Without the points that lie on the straight between their neighbours.
fn straightened(line: &[P2]) -> Vec<P2> {
    let mut out: Vec<P2> = Vec::new();
    for (k, &p) in line.iter().enumerate() {
        if let (Some(a), Some(b)) = (out.last(), line.get(k + 1)) {
            let (u, v) = ([p[0] - a[0], p[1] - a[1]], [b[0] - p[0], b[1] - p[1]]);
            let turn = (u[0] * v[1] - u[1] * v[0]) / (u[0].hypot(u[1]) * v[0].hypot(v[1]));
            if turn.abs() < 1e-4 {
                continue;
            }
        }
        out.push(p);
    }
    out
}

/// A line with openings cut out: around point `k` of the line, `half` metres each way along
/// it. Returns the pieces that remain (each at least two points).
fn with_gaps(line: &[P2], gaps: &[(usize, f64)]) -> Vec<Vec<P2>> {
    if gaps.is_empty() || line.len() < 2 {
        return vec![line.to_vec()];
    }
    // distance along the line to each point
    let mut s = vec![0.0];
    for w in line.windows(2) {
        let d = ((w[1][0] - w[0][0]).powi(2) + (w[1][1] - w[0][1]).powi(2)).sqrt();
        s.push(s.last().unwrap() + d);
    }
    let total = *s.last().unwrap();
    let cuts: Vec<(f64, f64)> = gaps
        .iter()
        .filter(|(k, _)| *k < line.len())
        .map(|&(k, h)| (s[k] - h, s[k] + h))
        .collect();
    let blocked = |x: f64| cuts.iter().any(|&(a, b)| x > a && x < b);
    // the point at distance x along the line
    let at = |x: f64| -> P2 {
        let i = s.partition_point(|&v| v <= x).clamp(1, line.len() - 1);
        let (a, b) = (line[i - 1], line[i]);
        let t = if s[i] > s[i - 1] {
            (x - s[i - 1]) / (s[i] - s[i - 1])
        } else {
            0.0
        };
        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
    };
    // walk the breakpoints (line points and gap ends) in order, keeping the open stretches
    let mut marks: Vec<f64> = s.clone();
    for &(a, b) in &cuts {
        marks.extend([a.clamp(0.0, total), b.clamp(0.0, total)]);
    }
    marks.sort_by(f64::total_cmp);
    marks.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    let mut out = Vec::new();
    let mut cur: Vec<P2> = Vec::new();
    for w in marks.windows(2) {
        let mid = (w[0] + w[1]) / 2.0;
        if blocked(mid) {
            if cur.len() >= 2 {
                out.push(std::mem::take(&mut cur));
            }
            cur.clear();
        } else {
            if cur.is_empty() {
                cur.push(at(w[0]));
            }
            cur.push(at(w[1]));
        }
    }
    if cur.len() >= 2 {
        out.push(cur);
    }
    out
}

/// An object left for a simple shape: its spot, the direction away from the road, its tags,
/// its size, and the opening it spans (for barriers on a line).
type Simple<'a> = (P2, Option<P2>, &'a Tags, Option<f64>, Option<(P2, f64)>);

/// Painted bays on a surface car park: along its long side, rows of 2.5 m bays 5 m deep,
/// back to back in pairs with a 6 m aisle between pairs (one row if it is too narrow for
/// two). A line is painted only where both its ends lie 0.4 m or more inside the outline
/// and it is `clear` all along (off the roads and buildings in the car park).
/// Lots under 150 m² or under 7.5 m wide get none. Returns the number of bays.
fn parking_bays(
    ring: &[P2],
    lift: f64,
    gz: &dyn Fn(f64, f64) -> f64,
    clear: &dyn Fn(P2) -> bool,
    lines: &mut Mesh,
) -> usize {
    let Some((c, u, len, wid)) = min_rect(ring) else {
        return 0;
    };
    if mesh::signed_area(ring).abs() < 150.0 || wid < 7.5 {
        return 0;
    }
    let v = [-u[1], u[0]];
    let at = |a: f64, b: f64| [c[0] + u[0] * a + v[0] * b, c[1] + u[1] * a + v[1] * b];
    // well inside, and clear of roads and buildings: the point and every point 0.4 m round
    let ok = |p: P2| clear(p) && well_inside(ring, p, 0.4);
    // the rows across the width: (bay row's aisle-side edge, direction the bays go)
    let mut rows: Vec<(f64, f64)> = Vec::new();
    let mut y = -wid / 2.0 + 0.5;
    while y + 5.0 <= wid / 2.0 - 0.5 {
        if y + 5.0 + 6.0 + 5.0 <= wid / 2.0 - 0.5 {
            // a pair facing a shared aisle: bays from y to y+5, aisle, bays y+11 to y+16
            rows.push((y + 5.0, -1.0));
            rows.push((y + 11.0, 1.0));
            y += 16.0 + 1.0;
        } else {
            rows.push((y + 5.0, -1.0));
            break;
        }
    }
    let mut segs: Vec<(P2, P2)> = Vec::new();
    let mut bays = 0;
    for (edge, dir) in rows {
        let back = edge + dir * 5.0;
        let n = ((len - 1.0) / 2.5).floor() as i64;
        let start = -(n as f64) * 2.5 / 2.0;
        let mut last_ok = false;
        for i in 0..=n {
            let a = start + i as f64 * 2.5;
            let (p, q) = (at(a, edge), at(a, back));
            let good = ok(p) && ok(q) && clear_along(p, q, clear);
            if good {
                segs.push((p, q));
                // the back line of this bay
                if last_ok && clear_along(at(a - 2.5, back), q, clear) {
                    bays += 1;
                    segs.push((at(a - 2.5, back), q));
                }
            }
            last_ok = good;
        }
    }
    paint(
        &segs,
        0.1,
        &|p| (gz(p[0], p[1]) + lift + 0.015) as f32,
        lines,
    );
    bays
}

/// Road pieces joined end to end into one where they continue in a straight line (within
/// about 6 degrees) at the same width: a mapped aisle with many nodes is one aisle.
fn merge_straight(pieces: Vec<(P2, P2, f64)>) -> Vec<(P2, P2, f64)> {
    let mut out: Vec<(P2, P2, f64)> = Vec::new();
    for (a, b, h) in pieces {
        if let Some(last) = out.last_mut() {
            let (la, lb, lh) = *last;
            let d1 = [lb[0] - la[0], lb[1] - la[1]];
            let d2 = [b[0] - a[0], b[1] - a[1]];
            let (n1, n2) = (d1[0].hypot(d1[1]), d2[0].hypot(d2[1]));
            let joined = (a[0] - lb[0]).abs() < 1e-6 && (a[1] - lb[1]).abs() < 1e-6;
            if joined
                && (h - lh).abs() < 1e-6
                && n1 > 0.0
                && n2 > 0.0
                && (d1[0] * d2[0] + d1[1] * d2[1]) / (n1 * n2) > 0.995
            {
                last.1 = b;
                continue;
            }
        }
        out.push((a, b, h));
    }
    out
}

/// Whether a painted line from p to q is clear all along (checked every 0.5 m).
fn clear_along(p: P2, q: P2, clear: &dyn Fn(P2) -> bool) -> bool {
    let l = ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2)).sqrt();
    let n = (l / 0.5).ceil().max(1.0) as usize;
    (0..=n).all(|i| {
        let t = i as f64 / n as f64;
        clear([p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t])
    })
}

/// Whether a point lies inside a ring with `m` metres to spare on all four sides.
fn well_inside(ring: &[P2], p: P2, m: f64) -> bool {
    inside(ring, p)
        && [[m, 0.0], [-m, 0.0], [0.0, m], [0.0, -m]]
            .iter()
            .all(|d| inside(ring, [p[0] + d[0], p[1] + d[1]]))
}

/// Painted bays along the aisles mapped through a car park (the caller leaves out car parks
/// too small for bays): on both sides of each aisle, a
/// line every 2.5 m running 5 m out from the aisle's edge, square to it, joined at the back.
/// A line is painted only where both ends lie 0.4 m or more inside the outline and are
/// `clear`, and not
/// where an earlier aisle's row already is (two aisles too close for a row each). Returns the
/// number of bays.
fn aisle_bays(
    ring: &[P2],
    aisles: &[(P2, P2, f64)],
    lift: f64,
    gz: &dyn Fn(f64, f64) -> f64,
    clear: &dyn Fn(P2) -> bool,
    lines: &mut Mesh,
) -> usize {
    let ok = |p: P2| clear(p) && well_inside(ring, p, 0.4);
    let mut segs: Vec<(P2, P2)> = Vec::new();
    let mut bays = 0;
    for (ai, &(a, b, half)) in aisles.iter().enumerate() {
        // between two aisles too close for a row on each: the earlier aisle's row only
        let taken = |q: P2| {
            aisles[..ai]
                .iter()
                .any(|&(c, d, h)| seg_d(q, c, d) < h + 5.2)
        };
        let l = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
        if l < 5.0 {
            continue;
        }
        let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
        let n = [-u[1], u[0]];
        let count = ((l - 2.0) / 2.5).floor() as usize;
        let start = (l - count as f64 * 2.5) / 2.0;
        for side in [-1.0, 1.0] {
            let off = half + 0.4;
            let mut prev: Option<P2> = None;
            for i in 0..=count {
                let t = start + i as f64 * 2.5;
                let base = [a[0] + u[0] * t, a[1] + u[1] * t];
                let p = [base[0] + n[0] * side * off, base[1] + n[1] * side * off];
                let q = [p[0] + n[0] * side * 5.0, p[1] + n[1] * side * 5.0];
                if ok(p) && ok(q) && !taken(q) && !taken(p) && clear_along(p, q, clear) {
                    segs.push((p, q));
                    if let Some(pq) = prev.filter(|&pq| clear_along(pq, q, clear)) {
                        segs.push((pq, q));
                        bays += 1;
                    }
                    prev = Some(q);
                } else {
                    prev = None;
                }
            }
        }
    }
    paint(
        &segs,
        0.1,
        &|p| (gz(p[0], p[1]) + lift + 0.015) as f32,
        lines,
    );
    bays
}

/// A headstone 0.5 m wide and 12 cm thick at `p`, standing across the direction `yaw`: its
/// two faces and its top (the 12 cm ends are left out, to keep thousands of them light).
fn headstone(m: &mut Mesh, p: P2, z: f64, h: f64, yaw: f64) {
    let (u, v) = ([yaw.cos(), yaw.sin()], [-yaw.sin(), yaw.cos()]);
    let at = |a: f64, b: f64, up: f64| {
        [
            (p[0] + u[0] * a + v[0] * b) as f32,
            (p[1] + u[1] * a + v[1] * b) as f32,
            (z + up) as f32,
        ]
    };
    let (t, w) = (0.06, 0.25);
    // the face looking along +u, the one looking along -u, and the top (all counter-clockwise
    // seen from outside)
    m.quad(at(t, -w, 0.0), at(t, w, 0.0), at(t, w, h), at(t, -w, h));
    m.quad(at(-t, w, 0.0), at(-t, -w, 0.0), at(-t, -w, h), at(-t, w, h));
    m.quad(at(-t, -w, h), at(t, -w, h), at(t, w, h), at(-t, w, h));
}

/// Rows across a ring `spacing` apart, along its long side (from its smallest rectangle):
/// the pieces of each row line that lie inside, as (start, end), at least 1 m long.
fn rows_in(ring: &[P2], spacing: f64) -> Vec<(P2, P2)> {
    let Some((c, u, _len, wid)) = min_rect(ring) else {
        return Vec::new();
    };
    let v = [-u[1], u[0]];
    let n = ring.len();
    let mut out = Vec::new();
    // row k at offset (k + 0.5) * spacing across, from one long side to the other
    let first = -wid / 2.0 + spacing / 2.0;
    let mut off = first;
    while off < wid / 2.0 {
        // where the row line meets the ring's edges, by distance along u
        let mut hits: Vec<f64> = Vec::new();
        for i in 0..n {
            let (a, b) = (ring[i], ring[(i + 1) % n]);
            let (av, bv) = (
                (a[0] - c[0]) * v[0] + (a[1] - c[1]) * v[1] - off,
                (b[0] - c[0]) * v[0] + (b[1] - c[1]) * v[1] - off,
            );
            if (av < 0.0) != (bv < 0.0) {
                let t = av / (av - bv);
                let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                hits.push((p[0] - c[0]) * u[0] + (p[1] - c[1]) * u[1]);
            }
        }
        hits.sort_by(|a, b| a.total_cmp(b));
        let at = |s: f64| [c[0] + u[0] * s + v[0] * off, c[1] + u[1] * s + v[1] * off];
        for pair in hits.chunks(2) {
            if let [s0, s1] = pair {
                // half a spacing in from the ends, as rows stop short of the hedge
                let (s0, s1) = (s0 + spacing / 2.0, s1 - spacing / 2.0);
                if s1 - s0 >= 1.0 {
                    out.push((at(s0), at(s1)));
                }
            }
        }
        off += spacing;
    }
    out
}

/// The pieces of the row `a`-`b` that keep `margin` clear of every path (segment, half
/// width), at least 1 m long, found every 0.5 m along the row.
fn off_paths(a: P2, b: P2, paths: &[&(P2, P2, f64)], margin: f64) -> Vec<(P2, P2)> {
    let l = (b[0] - a[0]).hypot(b[1] - a[1]);
    // only the paths that come within reach of this row
    let near: Vec<&(P2, P2, f64)> = paths
        .iter()
        .copied()
        .filter(|&&(c, d, half)| {
            let r = half + margin;
            c[0].min(d[0]) - r < a[0].max(b[0])
                && c[0].max(d[0]) + r > a[0].min(b[0])
                && c[1].min(d[1]) - r < a[1].max(b[1])
                && c[1].max(d[1]) + r > a[1].min(b[1])
                && seg_seg_d(a, b, c, d) < r
        })
        .collect();
    if near.is_empty() || l < 1e-6 {
        return vec![(a, b)];
    }
    let at = |s: f64| [a[0] + (b[0] - a[0]) * s / l, a[1] + (b[1] - a[1]) * s / l];
    let clear = |p: P2| {
        near.iter()
            .all(|&&(c, d, half)| seg_d2(p, c, d) >= (half + margin) * (half + margin))
    };
    let n = (l / 0.5).ceil() as usize;
    let mut out = Vec::new();
    let mut start: Option<f64> = None;
    let mut last = 0.0;
    for i in 0..=n {
        let s = l * i as f64 / n as f64;
        if clear(at(s)) {
            start.get_or_insert(s);
            last = s;
        } else if let Some(s0) = start.take() {
            // up to the last clear point before the road
            if last - s0 >= 1.0 {
                out.push((at(s0), at(last)));
            }
        }
    }
    if let Some(s0) = start {
        if l - s0 >= 1.0 {
            out.push((at(s0), b));
        }
    }
    out
}

/// The shortest distance between the segments `a`-`b` and `c`-`d`.
fn seg_seg_d(a: P2, b: P2, c: P2, d: P2) -> f64 {
    let cross = |o: P2, p: P2, q: P2| (p[0] - o[0]) * (q[1] - o[1]) - (p[1] - o[1]) * (q[0] - o[0]);
    let (d1, d2, d3, d4) = (
        cross(a, b, c),
        cross(a, b, d),
        cross(c, d, a),
        cross(c, d, b),
    );
    if (d1 > 0.0) != (d2 > 0.0) && (d3 > 0.0) != (d4 > 0.0) {
        return 0.0;
    }
    seg_d(a, c, d)
        .min(seg_d(b, c, d))
        .min(seg_d(c, a, b))
        .min(seg_d(d, a, b))
}

/// A flat strip `w` wide from `a` to `b` at heights `z`, in one piece where the ground is
/// even and in pieces of up to 10 m where it is not.
fn row_strip(a: P2, b: P2, w: f64, z: &dyn Fn(P2) -> f64, m: &mut Mesh) {
    let l = (b[0] - a[0]).hypot(b[1] - a[1]);
    if l < 1e-6 {
        return;
    }
    let (ux, uy) = ((b[0] - a[0]) / l, (b[1] - a[1]) / l);
    let (nx, ny) = (-uy * w / 2.0, ux * w / 2.0);
    let at = |s: f64| [a[0] + ux * s, a[1] + uy * s];
    let mut steps = (l / 10.0).ceil().max(1.0) as usize;
    let (z0, z1) = (z(a), z(b));
    if (1..steps).all(|i| {
        let f = i as f64 / steps as f64;
        (z(at(l * f)) - (z0 + (z1 - z0) * f)).abs() < 0.02
    }) {
        steps = 1;
    }
    for i in 0..steps {
        let (p, q) = (
            at(l * i as f64 / steps as f64),
            at(l * (i + 1) as f64 / steps as f64),
        );
        let pt = |x: P2, s: f64| {
            let r = [x[0] + nx * s, x[1] + ny * s];
            [r[0] as f32, r[1] as f32, z(r) as f32]
        };
        m.quad(pt(p, -1.0), pt(q, -1.0), pt(q, 1.0), pt(p, 1.0));
    }
}

/// The smallest rectangle around a ring (rotating calipers over its edges): centre, unit
/// long axis, length and width.
pub(crate) fn min_rect(ring: &[P2]) -> Option<(P2, P2, f64, f64)> {
    let n = ring.len();
    let mut best: Option<(f64, P2, P2, f64, f64)> = None;
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        let l = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
        if l < 1e-6 {
            continue;
        }
        let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
        let v = [-u[1], u[0]];
        let (mut u0, mut u1, mut v0, mut v1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
        for p in ring {
            let (pu, pv) = (p[0] * u[0] + p[1] * u[1], p[0] * v[0] + p[1] * v[1]);
            u0 = u0.min(pu);
            u1 = u1.max(pu);
            v0 = v0.min(pv);
            v1 = v1.max(pv);
        }
        let area = (u1 - u0) * (v1 - v0);
        if best.is_none_or(|b| area < b.0) {
            let (cu, cv) = ((u0 + u1) / 2.0, (v0 + v1) / 2.0);
            let c = [cu * u[0] + cv * v[0], cu * u[1] + cv * v[1]];
            let (du, dv) = (u1 - u0, v1 - v0);
            best = Some(if du >= dv {
                (area, c, u, du, dv)
            } else {
                (area, c, v, dv, du)
            });
        }
    }
    best.map(|b| (b.1, b.2, b.3, b.4))
}

/// Football pitch markings on a pitch outline: touch and goal lines, the halfway line, the
/// centre circle and spot, penalty and goal areas with their spots and arcs (sizes from the
/// Laws of the Game, scaled down for small pitches), and a goal frame at each end. Lines lie
/// on the ground `lift` + 2 cm above it. Only on a near-rectangular outline of football
/// proportions; returns false otherwise.
fn football_markings(
    ring: &[P2],
    lift: f64,
    gz: &dyn Fn(f64, f64) -> f64,
    lines: &mut Mesh,
    goals: &mut Mesh,
) -> bool {
    let Some((c, u, len, wid)) = min_rect(ring) else {
        return false;
    };
    let area = mesh::signed_area(ring).abs();
    if !(25.0..=130.0).contains(&len)
        || !(0.45..=0.9).contains(&(wid / len))
        || area < 0.9 * len * wid
    {
        return false;
    }
    let v = [-u[1], u[0]];
    // a point at (along, across) from the centre
    let at = |a: f64, b: f64| [c[0] + u[0] * a + v[0] * b, c[1] + u[1] * a + v[1] * b];
    let k = (len / 105.0).min(1.0); // small pitches: everything scaled down
    let w = 0.12;
    let z = |p: P2| (gz(p[0], p[1]) + lift + 0.02) as f32;
    let (hl, hw) = (len / 2.0 - 0.5, wid / 2.0 - 0.5); // lines half a metre inside the edge
    let mut segs: Vec<(P2, P2)> = Vec::new();
    // a circle around (cx, 0) in pitch terms, keeping the pieces whose ends pass `keep`
    let arc = |segs: &mut Vec<(P2, P2)>, cx: f64, r: f64, keep: &dyn Fn(f64) -> bool| {
        let n = 40;
        for i in 0..n {
            let (t0, t1) = (
                i as f64 / n as f64 * std::f64::consts::TAU,
                (i + 1) as f64 / n as f64 * std::f64::consts::TAU,
            );
            let (a0, b0) = (cx + r * t0.cos(), r * t0.sin());
            let (a1, b1) = (cx + r * t1.cos(), r * t1.sin());
            if keep(a0) && keep(a1) {
                segs.push((at(a0, b0), at(a1, b1)));
            }
        }
    };
    // boundary and halfway line
    let corners = [at(-hl, -hw), at(hl, -hw), at(hl, hw), at(-hl, hw)];
    for i in 0..4 {
        segs.push((corners[i], corners[(i + 1) % 4]));
    }
    segs.push((at(0.0, -hw), at(0.0, hw)));
    arc(&mut segs, 0.0, 9.15 * k, &|_| true);
    arc(&mut segs, 0.0, 0.2, &|_| true); // centre spot
    for side in [-1.0, 1.0] {
        let g = side * hl; // goal line
        for (depth, half) in [(16.5, 20.16), (5.5, 9.16)] {
            let d = g - side * depth * k;
            let h = (half * k).min(hw - 0.5);
            segs.push((at(g, -h), at(d, -h)));
            segs.push((at(d, -h), at(d, h)));
            segs.push((at(d, h), at(g, h)));
        }
        let spot = g - side * 11.0 * k;
        let edge = g - side * 16.5 * k;
        arc(&mut segs, spot, 0.2, &|_| true);
        // the arc outside the penalty area
        arc(&mut segs, spot, 9.15 * k, &|a| side * (a - edge) <= 0.0);
        // the goal: two posts and a crossbar, 7.32 x 2.44 m on a full pitch. On small
        // pitches the width shrinks with the pitch (down to about 3 m), the height much less
        // (to 2 m): small-sided goals are about 3 x 2 m, not a scaled-down full goal
        let (gw, gh) = (7.32 * k.max(0.4), 2.44 * k.max(0.8));
        let ang = v[1].atan2(v[0]);
        for s in [-1.0, 1.0] {
            let p = at(g, s * gw / 2.0);
            crate::roof::block(p, gz(p[0], p[1]), 0.12, 0.12, gh, ang, goals);
        }
        let mid = at(g, 0.0);
        crate::roof::block(
            mid,
            gz(mid[0], mid[1]) + gh - 0.12,
            gw + 0.12,
            0.12,
            0.12,
            ang,
            goals,
        );
    }
    paint(&segs, w, &z, lines);
    true
}

/// Painted lines on the ground: each segment a strip `w` wide at heights from `z`, cut every
/// 5 m so it follows the ground.
fn paint(segs: &[(P2, P2)], w: f64, z: &dyn Fn(P2) -> f32, lines: &mut Mesh) {
    for &(p, q) in segs {
        let l = ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2)).sqrt();
        if l < 1e-3 {
            continue;
        }
        let (nx, ny) = (-(q[1] - p[1]) / l * w / 2.0, (q[0] - p[0]) / l * w / 2.0);
        let steps = (l / 5.0).ceil().max(1.0) as usize;
        for s in 0..steps {
            let (t0, t1) = (s as f64 / steps as f64, (s + 1) as f64 / steps as f64);
            let a = [p[0] + (q[0] - p[0]) * t0, p[1] + (q[1] - p[1]) * t0];
            let b = [p[0] + (q[0] - p[0]) * t1, p[1] + (q[1] - p[1]) * t1];
            let pt = |x: P2, sx: f64| {
                let r = [x[0] + nx * sx, x[1] + ny * sx];
                [r[0] as f32, r[1] as f32, z(r)]
            };
            lines.quad(pt(a, 1.0), pt(a, -1.0), pt(b, -1.0), pt(b, 1.0));
        }
    }
}

/// A circle (or the pieces of it whose ends pass `keep`, by their `along` coordinate) around
/// (cx, cy) in a court's own frame, as segments mapped by `at`.
fn arc_segs(
    segs: &mut Vec<(P2, P2)>,
    at: &dyn Fn(f64, f64) -> P2,
    cx: f64,
    cy: f64,
    r: f64,
    keep: &dyn Fn(f64, f64) -> bool,
) {
    let n = 40;
    for i in 0..n {
        let (t0, t1) = (
            i as f64 / n as f64 * std::f64::consts::TAU,
            (i + 1) as f64 / n as f64 * std::f64::consts::TAU,
        );
        let (a0, b0) = (cx + r * t0.cos(), cy + r * t0.sin());
        let (a1, b1) = (cx + r * t1.cos(), cy + r * t1.sin());
        if keep(a0, b0) && keep(a1, b1) {
            segs.push((at(a0, b0), at(a1, b1)));
        }
    }
}

/// A court's frame from its outline: centre, long axis, length and width, if the outline is
/// near-rectangular with a width/length ratio in `ratio` and a length in `lengths`.
fn court_frame(
    ring: &[P2],
    lengths: std::ops::RangeInclusive<f64>,
    ratio: std::ops::RangeInclusive<f64>,
) -> Option<(P2, P2, f64, f64)> {
    let (c, u, len, wid) = min_rect(ring)?;
    let area = mesh::signed_area(ring).abs();
    (lengths.contains(&len) && ratio.contains(&(wid / len)) && area >= 0.9 * len * wid)
        .then_some((c, u, len, wid))
}

/// Basketball court lines (FIBA: 28 x 15 m, centre circle, three-point lines, keys) and a
/// hoop at each end (pole, backboard and rim at 3.05 m), scaled down to fit a smaller court.
fn basketball_markings(
    ring: &[P2],
    lift: f64,
    gz: &dyn Fn(f64, f64) -> f64,
    lines: &mut Mesh,
    kit: &mut Mesh,
) -> bool {
    let Some((c, u, len, wid)) = court_frame(ring, 12.0..=40.0, 0.4..=0.75) else {
        return false;
    };
    let v = [-u[1], u[0]];
    let at = |a: f64, b: f64| [c[0] + u[0] * a + v[0] * b, c[1] + u[1] * a + v[1] * b];
    let k = ((len - 1.0) / 28.0).min((wid - 1.0) / 15.0).min(1.0);
    let (hl, hw) = (14.0 * k, 7.5 * k);
    let mut segs: Vec<(P2, P2)> = Vec::new();
    let corners = [at(-hl, -hw), at(hl, -hw), at(hl, hw), at(-hl, hw)];
    for i in 0..4 {
        segs.push((corners[i], corners[(i + 1) % 4]));
    }
    segs.push((at(0.0, -hw), at(0.0, hw)));
    arc_segs(&mut segs, &at, 0.0, 0.0, 1.8 * k, &|_, _| true);
    for side in [-1.0, 1.0] {
        let g = side * hl;
        let basket = g - side * 1.575 * k;
        // the key: 5.8 m deep, 4.9 m wide, with its free-throw circle
        let (d, h) = (g - side * 5.8 * k, 2.45 * k);
        segs.push((at(g, -h), at(d, -h)));
        segs.push((at(d, -h), at(d, h)));
        segs.push((at(d, h), at(g, h)));
        arc_segs(&mut segs, &at, d, 0.0, 1.8 * k, &|a, _| {
            side * (a - d) <= 0.0
        });
        // the three-point line: 6.75 m round the basket, straight 0.9 m in from the sides
        let (r3, side3) = (6.75 * k, hw - 0.9 * k);
        arc_segs(&mut segs, &at, basket, 0.0, r3, &|a, b| {
            side * (a - basket) <= 0.0 && b.abs() <= side3
        });
        let reach = basket - side * (r3 * r3 - side3 * side3).max(0.0).sqrt();
        for s in [-1.0, 1.0] {
            segs.push((at(g, s * side3), at(reach, s * side3)));
        }
        // the hoop: a pole behind the baseline (or on it), a backboard and the rim
        let ang = v[1].atan2(v[0]);
        let pole = at(g + side * 0.6, 0.0);
        let board = at(g - side * 1.2 * k, 0.0);
        let rim = at(basket, 0.0);
        let gz0 = gz(pole[0], pole[1]);
        crate::roof::block(pole, gz0, 0.15, 0.15, 3.3, ang, kit);
        // the arm from the backboard (1.2 m in) to the pole (0.6 m out)
        let arm = at(g + side * (0.6 - 1.2 * k) / 2.0, 0.0);
        crate::roof::block(arm, gz0 + 3.0, 0.1, 1.2 * k + 0.6, 0.1, ang, kit);
        crate::roof::block(board, gz0 + 2.9, 1.8, 0.05, 1.05, ang, kit);
        crate::roof::block(rim, gz0 + 3.03, 0.45, 0.45, 0.03, ang, kit);
    }
    paint(
        &segs,
        0.05,
        &|p| (gz(p[0], p[1]) + lift + 0.02) as f32,
        lines,
    );
    true
}

/// Tennis court lines (23.77 x 10.97 m doubles, 8.23 m singles, service lines 6.40 m from the
/// net, centre service line and marks) and the net (posts and a 0.914-1.07 m net), scaled
/// down to fit a smaller court.
fn tennis_markings(
    ring: &[P2],
    lift: f64,
    gz: &dyn Fn(f64, f64) -> f64,
    lines: &mut Mesh,
    kit: &mut Mesh,
) -> bool {
    let Some((c, u, len, wid)) = court_frame(ring, 15.0..=45.0, 0.3..=0.75) else {
        return false;
    };
    let v = [-u[1], u[0]];
    let at = |a: f64, b: f64| [c[0] + u[0] * a + v[0] * b, c[1] + u[1] * a + v[1] * b];
    let k = ((len - 2.0) / 23.77).min((wid - 1.0) / 10.97).min(1.0);
    let (hl, hw, hs, sv) = (11.885 * k, 5.485 * k, 4.115 * k, 6.40 * k);
    let mut segs: Vec<(P2, P2)> = Vec::new();
    let corners = [at(-hl, -hw), at(hl, -hw), at(hl, hw), at(-hl, hw)];
    for i in 0..4 {
        segs.push((corners[i], corners[(i + 1) % 4]));
    }
    for s in [-1.0, 1.0] {
        segs.push((at(-hl, s * hs), at(hl, s * hs))); // singles sidelines
        segs.push((at(s * sv, -hs), at(s * sv, hs))); // service lines
        segs.push((at(s * hl, 0.0), at(s * (hl - 0.1), 0.0))); // centre marks
    }
    segs.push((at(-sv, 0.0), at(sv, 0.0))); // centre service line
    paint(
        &segs,
        0.05,
        &|p| (gz(p[0], p[1]) + lift + 0.02) as f32,
        lines,
    );
    // the net across the middle, posts 0.914 m outside the doubles lines
    let ang = u[1].atan2(u[0]);
    let half = hw + 0.914;
    for s in [-1.0, 1.0] {
        let p = at(0.0, s * half);
        crate::roof::block(p, gz(p[0], p[1]), 0.08, 0.08, 1.07, ang, kit);
    }
    let mid = at(0.0, 0.0);
    crate::roof::block(
        mid,
        gz(mid[0], mid[1]) + 0.05,
        0.03,
        2.0 * half,
        0.9,
        ang,
        kit,
    );
    true
}

/// An outdoor swimming pool on its outline: a 0.4 m concrete rim standing 0.25 m above the
/// ground, its inner face down to the water, and the water surface just above the ground.
/// The ground under a pool is taken as level (its lowest point). False for an outline too
/// small or too thin to hold a rim.
fn pool(ring: &[P2], gz: &dyn Fn(f64, f64) -> f64, rim: &mut Mesh, water: &mut Mesh) -> bool {
    let mut r = ring.to_vec();
    if mesh::signed_area(&r) < 0.0 {
        r.reverse();
    }
    if r.len() < 3 || mesh::signed_area(&r) < 6.0 {
        return false;
    }
    let inner = crate::roof::offset_ring(&r, -0.4);
    if mesh::signed_area(&inner) < 2.0 {
        return false;
    }
    let g = r.iter().map(|p| gz(p[0], p[1])).fold(f64::MAX, f64::min);
    // (the ground plane is not cut, so the water sits just above it and the rim stands
    // 0.25 m proud, a raised pool edge)
    let (top, wl) = ((g + 0.25) as f32, (g + 0.03) as f32);
    let n = r.len();
    let f = |p: P2, z: f32| [p[0] as f32, p[1] as f32, z];
    for i in 0..n {
        let j = (i + 1) % n;
        // the rim's top, its outer edge, and the basin wall below its inner edge
        rim.quad(
            f(r[i], top),
            f(r[j], top),
            f(inner[j], top),
            f(inner[i], top),
        );
        rim.quad(
            f(r[i], g as f32),
            f(r[j], g as f32),
            f(r[j], top),
            f(r[i], top),
        );
        rim.quad(
            f(inner[j], wl),
            f(inner[i], wl),
            f(inner[i], top),
            f(inner[j], top),
        );
    }
    let flat: Vec<f64> = inner.iter().flat_map(|p| [p[0], p[1]]).collect();
    let Ok(tris) = earcutr::earcut(&flat, &[], 2) else {
        return false;
    };
    for t in tris.chunks(3) {
        water.tri(f(inner[t[0]], wl), f(inner[t[1]], wl), f(inner[t[2]], wl));
    }
    true
}

/// A flat cover (park, water, square) lying on the ground, triangulated and draped.
pub(crate) fn cover(ring: &[P2], lift: f64, gz: &dyn Fn(f64, f64) -> f64) -> Mesh {
    let mut m = Mesh::default();
    let mut r = ring.to_vec();
    if mesh::signed_area(&r) < 0.0 {
        r.reverse();
    }
    if r.len() < 3 || mesh::signed_area(&r) < 2.0 {
        return m;
    }
    // Add points inside on a grid so big areas follow sloping ground.
    let flat: Vec<f64> = r.iter().flat_map(|p| [p[0], p[1]]).collect();
    let Ok(tris) = earcutr::earcut(&flat, &[], 2) else {
        return m;
    };
    for t in tris.chunks(3) {
        let p: Vec<[f32; 3]> = t
            .iter()
            .map(|&i| {
                let q = r[i];
                [q[0] as f32, q[1] as f32, (gz(q[0], q[1]) + lift) as f32]
            })
            .collect();
        subdivide(&mut m, p[0], p[1], p[2], 0, lift, gz);
    }
    m
}

fn subdivide(
    m: &mut Mesh,
    a: [f32; 3],
    b: [f32; 3],
    c: [f32; 3],
    depth: u32,
    lift: f64,
    gz: &dyn Fn(f64, f64) -> f64,
) {
    let d2 = |p: [f32; 3], q: [f32; 3]| (p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2);
    let longest = d2(a, b).max(d2(b, c)).max(d2(c, a));
    if depth >= 7 || longest < 12.0 * 12.0 {
        m.tri(a, b, c);
        return;
    }
    let mid = |p: [f32; 3], q: [f32; 3]| {
        let x = (p[0] + q[0]) / 2.0;
        let y = (p[1] + q[1]) / 2.0;
        [x, y, (gz(x as f64, y as f64) + lift) as f32]
    };
    let (ab, bc, ca) = (mid(a, b), mid(b, c), mid(c, a));
    // where the ground under it is flat (or there is no terrain) one triangle is enough:
    // splitting only follows slopes
    let off = |m: [f32; 3], p: [f32; 3], q: [f32; 3]| (m[2] - (p[2] + q[2]) / 2.0).abs();
    let centre = {
        let (x, y) = ((a[0] + b[0] + c[0]) / 3.0, (a[1] + b[1] + c[1]) / 3.0);
        ((gz(x as f64, y as f64) + lift) as f32 - (a[2] + b[2] + c[2]) / 3.0).abs()
    };
    if off(ab, a, b)
        .max(off(bc, b, c))
        .max(off(ca, c, a))
        .max(centre)
        < 0.05
    {
        m.tri(a, b, c);
        return;
    }
    for (p, q, r) in [(a, ab, ca), (ab, b, bc), (ca, bc, c), (ab, bc, ca)] {
        subdivide(m, p, q, r, depth + 1, lift, gz);
    }
}

/// Distance from `p` to the segment `a`–`b`.
pub(crate) fn seg_d(p: P2, a: P2, b: P2) -> f64 {
    seg_d2(p, a, b).sqrt()
}

/// The squared distance from `p` to the segment `a`-`b` (for comparisons: no square root;
/// and no `hypot`, whose guard against overflow costs a lot and is not needed at map scale).
pub(crate) fn seg_d2(p: P2, a: P2, b: P2) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 < 1e-12 {
        0.0
    } else {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0)
    };
    let (ex, ey) = (p[0] - a[0] - t * dx, p[1] - a[1] - t * dy);
    ex * ex + ey * ey
}

pub(crate) fn inside(ring: &[P2], p: P2) -> bool {
    let mut c = false;
    let n = ring.len();
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            c = !c;
        }
    }
    c
}

/// A ground cover: outline, node, material, colour, lift above ground.
/// What lies on a square comes out on top of it, lawns there get an edging, and paved squares
/// their bands (paving.rs).
fn lay_squares(
    covers: &mut [Cover],
    guess: bool,
    gz: &dyn Fn(f64, f64) -> f64,
    bins: &mut Bins,
    counts: &mut BTreeMap<&'static str, usize>,
) {
    use crate::paving::{self, ON_SQUARE};
    let beds = paving::beds(
        &covers
            .iter()
            .map(|c| (&c.0[..], paving::paved(c.1)))
            .collect::<Vec<_>>(),
    );
    let mut edging = Mesh::default();
    for (i, bed) in beds.iter().enumerate() {
        let Some(j) = *bed else { continue };
        // a pitch keeps its place for the lines painted on it: the square is cut open there
        if covers[i].1.starts_with("ground_sport") {
            let hole = covers[i].0.clone();
            if hole.iter().all(|p| inside(&covers[j].0, *p)) {
                covers[j].0 = cut_holes(std::mem::take(&mut covers[j].0), vec![hole]);
            }
            continue;
        }
        let c = &mut covers[i];
        c.4 = if paving::paved(c.1) {
            c.4.max(ON_SQUARE - 0.004)
        } else {
            c.4.max(ON_SQUARE)
        };
        let soft = matches!(
            c.1,
            "ground_green" | "ground_flowers" | "ground_scrub" | "ground_shrubs"
        );
        if soft && mesh::signed_area(&c.0).abs() > 6.0 {
            let mut ring = c.0.clone();
            if mesh::signed_area(&ring) < 0.0 {
                ring.reverse();
            }
            let mut m = Mesh::default();
            crate::roof::parapet(&ring, 0.0, 0.12, 0.15, &mut m);
            m.drape(gz);
            edging.append(&m);
        }
    }
    if !edging.indices.is_empty() {
        bins.get("lawn_edging", "kerb", [0.72, 0.70, 0.66], 0.9)
            .append(&edging);
    }
    if !guess {
        return;
    }
    for j in 0..covers.len() {
        let stone = matches!(covers[j].1, "ground_paving" | "ground_sett");
        if !stone || beds[j].is_some_and(|k| covers[k].1 == covers[j].1) {
            continue;
        }
        let on_it: Vec<&[P2]> = covers
            .iter()
            .enumerate()
            .filter(|(i, c)| *i != j && c.4 >= covers[j].4 && beds[j] != Some(*i))
            // (of two squares of one kind over each other, the larger one has the bands)
            .filter(|(i, c)| {
                let size = |k: usize| mesh::signed_area(&covers[k].0).abs();
                c.1 != covers[j].1 || (size(*i), *i) > (size(j), j)
            })
            .map(|(_, c)| &c.0[..])
            .collect();
        let mut m = Mesh::default();
        let z = |p: P2| gz(p[0], p[1]) + ON_SQUARE;
        let strip =
            |a: P2, b: P2, w: f64, z: &dyn Fn(P2) -> f64, m: &mut Mesh| row_strip(a, b, w, z, m);
        if paving::bands(&covers[j].0, &on_it, &z, &strip, &mut m) {
            bins.get("paving_bands", "paving", [0.88, 0.86, 0.81], 0.9)
                .append(&m);
            *counts.entry(paving::BANDS).or_default() += 1;
        }
    }
}

type Cover = (Vec<P2>, &'static str, &'static str, [f32; 3], f64, Tags);

/// Points in a ring on a jittered grid of `step` metres.
fn scattered(ring: &[P2], step: f64, what: &str) -> Vec<P2> {
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for p in ring {
        lo = [lo[0].min(p[0]), lo[1].min(p[1])];
        hi = [hi[0].max(p[0]), hi[1].max(p[1])];
    }
    let mut out = Vec::new();
    let mut y = lo[1] + step / 2.0;
    while y < hi[1] {
        let mut x = lo[0] + step / 2.0;
        while x < hi[0] {
            let j = crate::seed::unit(crate::seed::key_xy(x, y), what);
            let p = [
                x + (j - 0.5) * step * 0.6,
                y + ((j * 7.0).fract() - 0.5) * step * 0.6,
            ];
            if inside(ring, p) {
                out.push(p);
            }
            x += step;
        }
        y += step;
    }
    out
}

struct Bins {
    m: HashMap<&'static str, (&'static str, [f32; 3], f32, Mesh)>,
    order: Vec<&'static str>,
}

impl Bins {
    fn get(
        &mut self,
        name: &'static str,
        mat: &'static str,
        color: [f32; 3],
        rough: f32,
    ) -> &mut Mesh {
        if !self.m.contains_key(name) {
            self.order.push(name);
        }
        &mut self
            .m
            .entry(name)
            .or_insert((mat, color, rough, Mesh::default()))
            .3
    }
}

// Colours (sRGB)
const C_CONCRETE: [f32; 3] = [0.66, 0.65, 0.62];
const C_METAL: [f32; 3] = [0.35, 0.37, 0.4];
const C_KIOSK: [f32; 3] = [0.83, 0.33, 0.22];
const C_GLASS: [f32; 3] = [0.55, 0.68, 0.75];
const C_WOOD: [f32; 3] = [0.55, 0.38, 0.24];
const C_STONE: [f32; 3] = [0.72, 0.68, 0.6];
const C_BRONZE: [f32; 3] = [0.42, 0.33, 0.22];
const C_HEDGE: [f32; 3] = [0.24, 0.42, 0.2];
const C_GRASS: [f32; 3] = [0.45, 0.6, 0.32];
const C_WOOD_GROUND: [f32; 3] = [0.3, 0.45, 0.25];
pub(crate) const C_WATER: [f32; 3] = [0.3, 0.5, 0.68];
const C_PAVING: [f32; 3] = [0.78, 0.75, 0.7];
const C_PARKING: [f32; 3] = [0.42, 0.42, 0.43];
/// Marsh, mud, sand and rock: just over the sea (0.05), which the coastline lets run under
/// a beach, as it is the line of high water.
const SHOAL_Z: f64 = 0.055;
/// Top of a track's ballast: over a road that crosses it, paint and all.
const BED: f64 = 0.16;
const C_SAND: [f32; 3] = [0.86, 0.78, 0.6];
const C_RAIL: [f32; 3] = [0.3, 0.29, 0.28];
const C_BALLAST: [f32; 3] = [0.5, 0.47, 0.44];
const C_RED: [f32; 3] = [0.75, 0.15, 0.12];
const C_YELLOW: [f32; 3] = [0.9, 0.75, 0.2];

/// Width of a road for decks and ramps (the same rule the road pass uses).
fn width_of(t: &Tags) -> f64 {
    if let Some(w) = num(t, "width").filter(|w| *w > 0.0) {
        return w;
    }
    if t.contains_key("railway") {
        return 4.5;
    }
    match t.get("highway").map(|s| s.as_str()).unwrap_or("") {
        "motorway" | "trunk" => 14.0,
        "primary" => 11.0,
        "secondary" => 9.0,
        "tertiary" => 7.5,
        "residential" | "unclassified" | "living_street" => 6.0,
        "service" => 4.0,
        "pedestrian" => 5.0,
        "footway" | "path" | "cycleway" | "steps" | "bridleway" => 2.5,
        _ => 5.0,
    }
}

fn is_foot(t: &Tags) -> bool {
    is(
        t,
        "highway",
        &[
            "footway",
            "path",
            "cycleway",
            "steps",
            "pedestrian",
            "bridleway",
        ],
    )
}

fn is_tunnel(t: &Tags) -> bool {
    is(t, "tunnel", &["yes", "culvert", "flooded"])
        || is(t, "location", &["underground"])
        || is(t, "indoor", &["yes", "corridor"])
            && t.get("level").is_some_and(|l| l.starts_with('-'))
        || is(t, "railway", &["subway"]) && !t.contains_key("bridge")
}

/// A piece of a line, and half its width.
type Piece = (P2, P2, f64);

/// Streets and railways on the ground, by 20 m squares: what passes below a bridge.
struct Below(HashMap<(i64, i64), Vec<Piece>>);

impl Below {
    fn new(on: bool, osm: &OsmData, line_of: &dyn Fn(&[i64]) -> Option<Vec<P2>>) -> Below {
        let mut m: HashMap<_, Vec<_>> = HashMap::new();
        let c = |v: f64| (v / 20.0).floor() as i64;
        for w in osm.ways.iter().filter(|_| on) {
            let t = &w.tags;
            if !(t.contains_key("highway") || t.contains_key("railway"))
                || is_bridge(t)
                || is_tunnel(t)
                || t.contains_key("area")
            {
                continue;
            }
            let half = width_of(t) / 2.0 + 0.5;
            for s in line_of(&w.refs).unwrap_or_default().windows(2) {
                let (a, b) = (s[0], s[1]);
                for x in c(a[0].min(b[0]) - half)..=c(a[0].max(b[0]) + half) {
                    for y in c(a[1].min(b[1]) - half)..=c(a[1].max(b[1]) + half) {
                        m.entry((x, y)).or_default().push((a, b, half));
                    }
                }
            }
        }
        Below(m)
    }

    /// Whether one of them runs under any of `ps`.
    fn at(&self, ps: [P2; 3]) -> bool {
        ps.iter().any(|p| {
            let k = ((p[0] / 20.0).floor() as i64, (p[1] / 20.0).floor() as i64);
            self.0.get(&k).is_some_and(|v| {
                v.iter()
                    .any(|(a, b, half)| crate::build::seg_dist(*a, *b, *p) < *half)
            })
        })
    }
}

fn is_bridge(t: &Tags) -> bool {
    t.get("bridge").is_some_and(|v| v != "no")
        || is(t, "man_made", &["bridge"]) && !t.contains_key("area")
}

/// What kind of street object tags describe, for telling duplicates apart (and how close two
/// of the same kind may stand before they count as one).
fn kind_key(t: &Tags) -> Option<(&'static str, f64)> {
    Some(if is(t, "highway", &["street_lamp"]) {
        ("lamp", 6.0)
    } else if is(t, "amenity", &["bench"]) {
        ("bench", 4.0)
    } else if is(t, "amenity", &["waste_basket"]) {
        ("bin", 4.0)
    } else if is(t, "emergency", &["fire_hydrant"]) {
        ("hydrant", 5.0)
    } else if is(t, "highway", &["traffic_signals"]) {
        ("signal", 12.0)
    } else if is(t, "power", &["pole"]) {
        ("pole", 6.0)
    } else if is(t, "man_made", &["street_cabinet"]) {
        ("cabinet", 4.0)
    } else if is(t, "amenity", &["post_box"]) {
        ("postbox", 6.0)
    } else if is(t, "amenity", &["telephone"]) {
        ("phone", 6.0)
    } else if t.contains_key("traffic_sign") {
        ("sign", 5.0)
    } else if is(t, "barrier", &["bollard"]) {
        ("bollard", 1.5)
    } else {
        return None;
    })
}

/// Map tags for a street-photo detection (Mapillary map feature value), when sure enough.
pub fn tags_for_detection(value: &str) -> Option<Tags> {
    let kv: &[(&str, &str)] = match value {
        "object--street-light" => &[("highway", "street_lamp")],
        "object--bench" => &[("amenity", "bench")],
        "object--trash-can" => &[("amenity", "waste_basket")],
        "object--fire-hydrant" => &[("emergency", "fire_hydrant")],
        "object--support--utility-pole" => &[("power", "pole")],
        "object--junction-box" => &[("man_made", "street_cabinet")],
        "object--mailbox" => &[("amenity", "post_box")],
        "object--phone-booth" => &[("amenity", "telephone")],
        "object--bollard" => &[("barrier", "bollard")],
        v if v.starts_with("object--traffic-light--") && !v.ends_with("-back") => {
            &[("highway", "traffic_signals")]
        }
        v if (v.starts_with("regulatory--")
            || v.starts_with("warning--")
            || v.starts_with("information--")
            || v.starts_with("complementary--")
            || v == "object--traffic-sign--front"
            || v == "object--traffic-sign--direction-front") =>
        {
            &[("traffic_sign", "yes")]
        }
        _ => return None,
    };
    let mut t: Tags = kv
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    t.insert("source".into(), "street_photos".into());
    Some(t)
}

fn photo_label(k: &'static str) -> &'static str {
    match k {
        "street lamps" => "street lamps (seen in street photos)",
        "benches" => "benches (seen in street photos)",
        "bins" => "bins (seen in street photos)",
        "hydrants" => "hydrants (seen in street photos)",
        "traffic lights" => "traffic lights (seen in street photos)",
        "poles" => "poles (seen in street photos)",
        "cabinets" => "cabinets (seen in street photos)",
        "post boxes" => "post boxes (seen in street photos)",
        "booths and machines" => "booths (seen in street photos)",
        "signs" => "signs (seen in street photos)",
        "bollards" => "bollards (seen in street photos)",
        _ => "other (seen in street photos)",
    }
}

#[allow(clippy::too_many_arguments)]
pub fn build(
    osm: &OsmData,
    proj: &Projection,
    gz: &dyn Fn(f64, f64) -> f64,
    clip: Option<[f64; 4]>,
    is_building: &dyn Fn(&Tags) -> bool,
    extra: &[([f64; 2], Tags)],
    guess_paving: bool,
    guess_tables: bool,
    guess_stalls: bool,
    low_bridges: Option<f64>,
    claim: &mut dyn FnMut(crate::props::Spot) -> bool,
) -> Features {
    let mut f = Features::default();
    let mut bins = Bins {
        m: HashMap::new(),
        order: Vec::new(),
    };
    let xy = |id: &i64| osm.nodes.get(id).map(|n| proj.xy(n.lat, n.lon));
    let line_of = |refs: &[i64]| -> Option<Vec<P2>> { refs.iter().map(xy).collect() };
    let in_clip =
        |p: P2| clip.is_none_or(|q| p[0] >= q[0] && p[0] <= q[2] && p[1] >= q[1] && p[1] <= q[3]);
    let cut = |l: Vec<P2>| -> Vec<Vec<P2>> {
        match clip {
            Some(q) => crate::build::clip_line(&l, q),
            None => vec![l],
        }
    };

    // Which ways touch each node (for bridge ends, steps, signal offsets).
    let mut at_node: HashMap<i64, Vec<usize>> = HashMap::new();
    for (i, w) in osm.ways.iter().enumerate() {
        if w.tags.contains_key("highway") || w.tags.contains_key("railway") {
            for r in &w.refs {
                at_node.entry(*r).or_default().push(i);
            }
        }
    }

    // ---- bridges, tunnels, railways ------------------------------------------------------
    let hung = crate::cables::find(osm, proj, &|t| num(t, "height"));
    // the ways a low bridge must not fence off
    let below = Below::new(low_bridges.is_some(), osm, &line_of);
    // node -> (deck height above ground, footbridge?, the bridge way)
    let mut deck_end: HashMap<i64, (f64, bool, usize)> = HashMap::new();
    let mut steps_drawn: HashSet<i64> = HashSet::new();
    for (wi, w) in osm.ways.iter().enumerate() {
        let t = &w.tags;
        let road = t.contains_key("highway") && !t.contains_key("area");
        let rail = is(
            t,
            "railway",
            &[
                "rail",
                "tram",
                "light_rail",
                "narrow_gauge",
                "monorail",
                "subway",
                "funicular",
            ],
        );
        if !road && !rail {
            continue;
        }
        if is_tunnel(t) {
            f.skip_ways.insert(w.id);
            *f.counts.entry("tunnels (hidden)").or_default() += 1;
            continue;
        }
        if !is_bridge(t) {
            continue;
        }
        let Some(line) = line_of(&w.refs) else {
            continue;
        };
        if line.len() < 2 || !line.iter().any(|p| in_clip(*p)) {
            continue;
        }
        f.skip_ways.insert(w.id);
        let foot = is_foot(t);
        let layer = num(t, "layer").unwrap_or(1.0).max(1.0);
        let h = if let Some(h) = low_bridges {
            // (one above another where bridges cross)
            h + 0.03 * (layer - 1.0)
        } else if foot {
            5.0 + (layer - 1.0) * 5.5
        } else {
            6.5 * layer
        };
        let width = width_of(t) + if foot { 0.6 } else { 1.0 };
        for piece in cut(line.clone()) {
            let d = mesh::densify(&piece, 4.0);
            let total = len(&d).max(1e-6);
            let (ga, gb) = (
                gz(d[0][0], d[0][1]),
                gz(d[d.len() - 1][0], d[d.len() - 1][1]),
            );
            let mut acc = vec![0.0];
            for s in d.windows(2) {
                acc.push(
                    acc.last().unwrap()
                        + ((s[1][0] - s[0][0]).powi(2) + (s[1][1] - s[0][1]).powi(2)).sqrt(),
                );
            }
            let zd: Vec<f64> = acc.iter().map(|s| ga + (gb - ga) * s / total + h).collect();
            let deck = strip(&d, width, &|i| zd[i] - DECK, &|i| zd[i]);
            f.decks.push((d.clone(), zd.clone(), width / 2.0));
            bins.get("bridges", "bridge_concrete", C_CONCRETE, 0.85)
                .append(&deck);
            // surface on top: asphalt or paving
            let top = strip(&d, width - 0.6, &|i| zd[i], &|i| zd[i] + 0.04);
            if foot {
                bins.get("bridge_walkways", "paving", C_PAVING, 0.9)
                    .append(&top);
            } else if rail {
                bins.get("bridge_walkways", "paving", C_PAVING, 0.9)
                    .append(&top);
                for side in [-0.72, 0.72] {
                    let r = offset(&d, side);
                    let m = strip(&r, 0.08, &|i| zd[i] + 0.04, &|i| zd[i] + 0.2);
                    bins.get("railways", "rail_steel", C_RAIL, 0.4).append(&m);
                }
            } else {
                bins.get("bridge_roads", "asphalt_bridge", [0.24, 0.24, 0.25], 0.95)
                    .append(&top);
            }
            // railings
            for side in [width / 2.0 - 0.08, -width / 2.0 + 0.08] {
                let r = offset(&d, side);
                if low_bridges.is_some() {
                    // at street level a railing would close the streets that pass below
                    let mut from = 0;
                    for run in r.chunk_by(|a, b| {
                        let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
                        !below.at([*a, m, *b])
                    }) {
                        let z = &zd[from..from + run.len()];
                        from += run.len();
                        let m = strip(run, 0.1, &|i| z[i], &|i| z[i] + 1.1);
                        if run.len() > 1 {
                            bins.get("bridge_railings", "railing_metal", C_METAL, 0.5)
                                .append(&m);
                        }
                    }
                    continue;
                }
                let m = strip(&r, 0.1, &|i| zd[i], &|i| zd[i] + 1.1);
                bins.get("bridge_railings", "railing_metal", C_METAL, 0.5)
                    .append(&m);
            }
            // pillars
            let gap = if foot { 12.0 } else { 18.0 };
            let n = (total / gap).floor() as usize;
            for k in 1..n.max(1) {
                let s = total * k as f64 / n.max(1) as f64;
                if n <= 1 {
                    break;
                }
                let (p, dir) = point_at(&d, s);
                if hung.iter().any(|b| b.hangs(p)) {
                    continue;
                }
                let g = gz(p[0], p[1]);
                let z = ga + (gb - ga) * s / total + h - DECK;
                if z - g > 1.0 {
                    let (sx, sy) = if foot { (0.5, 0.5) } else { (1.2, width * 0.6) };
                    cube(
                        bins.get("bridges", "bridge_concrete", C_CONCRETE, 0.85),
                        p[0],
                        p[1],
                        g - 0.3,
                        sx,
                        sy,
                        z - g + 0.3,
                        dir,
                    );
                }
            }
        }
        for (node, p) in [
            (w.refs[0], line[0]),
            (*w.refs.last().unwrap(), line[line.len() - 1]),
        ] {
            if in_clip(p) && low_bridges.is_none() {
                deck_end.insert(node, (h, foot, wi));
            }
        }
        *f.counts
            .entry(if foot {
                "footbridges"
            } else if rail {
                "rail bridges"
            } else {
                "road bridges"
            })
            .or_default() += 1;
    }

    // the cables of suspension and cable-stayed bridges, and the towers that are no buildings
    for b in &hung {
        let mut m = Mesh::default();
        if crate::cables::draw(b, &|p| f.deck_top(p), gz, &mut m) > 0 {
            bins.get("bridge_cables", "steel_cable", [0.62, 0.63, 0.65], 0.5)
                .append(&m);
            let mut g = Mesh::default();
            crate::cables::girder(b, &|p| f.deck_top(p), &mut g);
            bins.get("bridges", "bridge_concrete", C_CONCRETE, 0.85)
                .append(&g);
            *f.counts
                .entry("bridges hung from cables (how many cables, guessed)")
                .or_default() += 1;
        }
    }
    for w in &osm.ways {
        let t = &w.tags;
        if !t.contains_key("bridge:support")
            || is_building(t)
            || t.contains_key("building:part")
            || w.refs.len() < 4
            || w.refs.first() != w.refs.last()
        {
            continue;
        }
        let (Some(h), Some(mut ring)) = (num(t, "height"), line_of(&w.refs[1..])) else {
            continue;
        };
        if ring.iter().any(|p| !in_clip(*p)) {
            continue;
        }
        if mesh::signed_area(&ring) < 0.0 {
            ring.reverse();
        }
        let g = ring.iter().map(|p| gz(p[0], p[1])).fold(f64::MAX, f64::min);
        // one that lies across the deck with no lower edge in the map is the beam between the
        // legs: from the ground up it would wall off the road
        let lo = num(t, "min_height")
            .filter(|z| *z > 0.0 && *z < h)
            .or_else(|| (h > 20.0 && hung.iter().any(|b| b.across(&ring))).then_some(h - 4.0));
        let m = bins.get("bridges", "bridge_concrete", C_CONCRETE, 0.85);
        solid(m, &ring, g + lo.unwrap_or(-0.5), g + h);
        *f.counts.entry("bridge towers and piers").or_default() += 1;
    }

    // What meets each deck end: steps go down as stairs, roads and paths rise as ramps,
    // and a footbridge end with nothing attached gets its own stair.
    // What meets each deck end: steps attached go down as stairs; a footbridge end with no
    // steps gets a straight stair continuing outward; roads rise to a road bridge as ramps.
    let mut ends: Vec<(&i64, &(f64, bool, usize))> = deck_end.iter().collect();
    ends.sort_by_key(|e| *e.0);
    for (node, &(h, foot, bw)) in ends {
        let Some(p) = xy(node) else { continue };
        let mut has_steps = false;
        let mut met = false;
        for &wi in at_node.get(node).map(|v| v.as_slice()).unwrap_or(&[]) {
            let w = &osm.ways[wi];
            if f.skip_ways.contains(&w.id) {
                continue;
            }
            met = true;
            if is(&w.tags, "highway", &["steps"]) {
                let Some(mut l) = line_of(&w.refs) else {
                    continue;
                };
                if w.refs.last() == Some(node) {
                    l.reverse();
                }
                let m = stairs(&l, width_of(&w.tags).max(1.6), h, gz);
                bins.get("stairs", "stairs_concrete", C_CONCRETE, 0.85)
                    .append(&m);
                steps_drawn.insert(w.id);
                has_steps = true;
                *f.counts.entry("bridge stairs").or_default() += 1;
            }
        }
        if foot && !has_steps {
            let w = &osm.ways[bw];
            if let Some(l) = line_of(&w.refs) {
                let (a, b) = if w.refs[0] == *node {
                    (l[1], l[0])
                } else {
                    (l[l.len() - 2], l[l.len() - 1])
                };
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let k = (dx * dx + dy * dy).sqrt().max(1e-9);
                let run = h / 0.6;
                let sl = vec![p, [p[0] + dx / k * run, p[1] + dy / k * run]];
                let m = stairs(&sl, width_of(&w.tags).max(1.6), h, gz);
                bins.get("stairs", "stairs_concrete", C_CONCRETE, 0.85)
                    .append(&m);
                *f.counts.entry("bridge stairs").or_default() += 1;
            }
        } else if !foot && met {
            f.ramps.push((p, h));
        }
    }
    f.skip_ways.extend(steps_drawn.iter().copied());

    // Railways on the ground: ballast bed and two rails (trams: rails only).
    for w in &osm.ways {
        let t = &w.tags;
        if !is(
            t,
            "railway",
            &[
                "rail",
                "tram",
                "light_rail",
                "narrow_gauge",
                "monorail",
                "funicular",
            ],
        ) || f.skip_ways.contains(&w.id)
        {
            continue;
        }
        let Some(line) = line_of(&w.refs) else {
            continue;
        };
        for piece in cut(line) {
            let d = mesh::densify_on(&piece, 3.0, gz);
            let g: Vec<f64> = d.iter().map(|p| gz(p[0], p[1])).collect();
            let tram = is(t, "railway", &["tram"]);
            if !tram {
                let m = strip(&d, 3.2, &|i| g[i] - 0.1, &|i| g[i] + BED);
                bins.get("railway_beds", "ballast", C_BALLAST, 1.0)
                    .append(&m);
            }
            let base = if tram { 0.04 } else { 0.12 };
            for side in [-0.72, 0.72] {
                let r = offset(&d, side);
                let m = strip(&r, 0.08, &|i| g[i] + base, &|i| g[i] + base + 0.15);
                bins.get("railways", "rail_steel", C_RAIL, 0.4).append(&m);
            }
            *f.counts
                .entry(if tram { "tram lines" } else { "railways" })
                .or_default() += 1;
        }
    }

    // ---- barriers and waterways (lines) ---------------------------------------------------
    // a wall does not run on through a palace gate that is drawn with its way through
    let great_gates: Vec<Vec<P2>> = osm
        .ways
        .iter()
        .filter(|w| crate::landmarks::is_gate(&w.tags))
        .filter_map(|w| line_of(&w.refs))
        .filter(|l| l.len() > 3)
        .collect();
    for w in &osm.ways {
        let t = &w.tags;
        if is_building(t) {
            continue;
        }
        let Some(line) = line_of(&w.refs) else {
            continue;
        };
        // a single stone with an outline stands: a menhir as a man or higher, a boulder lower
        if is(t, "natural", &["stone"]) && line.len() > 3 && w.refs.first() == w.refs.last() {
            let ring = &line[..line.len() - 1];
            let wide = mesh::signed_area(ring).abs().sqrt();
            let c = crate::roof::centroid(ring);
            if wide > 0.4 && in_clip(c) {
                let set_up = t.contains_key("historic") || t.contains_key("megalith_type");
                let high = num(t, "height").unwrap_or(if set_up {
                    (2.0 * wide).clamp(0.8, 4.2)
                } else {
                    (0.6 * wide).clamp(0.4, 3.0)
                });
                let m = bins.get("stones", "rock", crate::landforms::ROCK, 1.0);
                crate::monuments::stone(m, ring, gz(c[0], c[1]), high);
                *f.counts.entry("single stones").or_default() += 1;
            }
            continue;
        }
        if is(t, "natural", &["cliff"]) {
            for piece in cut(line.clone()) {
                let m = bins.get("cliffs", "rock", crate::landforms::ROCK, 1.0);
                crate::landforms::cliff(m, &piece, num(t, "height"), gz);
            }
            *f.counts.entry("cliffs").or_default() += 1;
            continue;
        }
        if is(t, "man_made", &["breakwater", "groyne"]) {
            // drawn as a line, or the line round it (its stones, over the ground inside)
            let round = w.refs.first() == w.refs.last();
            let wide = num(t, "width").unwrap_or(if round { 3.0 } else { 6.0 });
            for piece in cut(line.clone()) {
                let m = bins.get("breakwaters", "rock", crate::landforms::ROCK, 1.0);
                crate::landforms::mound(m, &piece, wide.clamp(1.5, 20.0), 1.6, gz);
            }
            *f.counts.entry("breakwaters and groynes").or_default() += 1;
            if !round {
                continue;
            }
        }
        // (a dam mapped as an area is ground: cover_kind)
        let dam_area = is(t, "waterway", &["dam"]) && w.refs.first() == w.refs.last();
        if is(t, "waterway", &["weir", "dam"]) && !dam_area {
            for piece in cut(line.clone()) {
                let m = wall(
                    &piece,
                    1.2,
                    if is(t, "waterway", &["dam"]) {
                        3.0
                    } else {
                        0.7
                    },
                    gz,
                );
                bins.get("weirs", "concrete", [0.62, 0.61, 0.58], 0.9)
                    .append(&m);
            }
            *f.counts.entry("weirs and dams").or_default() += 1;
            continue;
        }
        if is(t, "barrier", &["chain"]) {
            let mut m = Mesh::default();
            for piece in cut(line.clone()) {
                crate::paving::chain(&piece, gz, &mut m);
            }
            bins.get("fences", "fence_metal", C_METAL, 0.9).append(&m);
            *f.counts.entry("chains on posts").or_default() += 1;
            continue;
        }
        if let Some(kind) = t.get("barrier") {
            let (bin, matn, col, th, hh, label): (&str, &str, [f32; 3], f64, f64, &str) = match kind
                .as_str()
            {
                "wall" | "retaining_wall" => ("walls", "stone_wall", C_STONE, 0.3, 2.0, "walls"),
                "city_wall" => ("walls", "stone_wall", C_STONE, 1.5, 6.0, "walls"),
                "fence" | "handrail" => ("fences", "fence_metal", C_METAL, 0.06, 1.6, "fences"),
                "guard_rail" => ("fences", "fence_metal", C_METAL, 0.12, 0.8, "fences"),
                "hedge" => ("hedges", "hedge", C_HEDGE, 0.8, 1.3, "hedges"),
                "jersey_barrier" => ("walls", "stone_wall", C_CONCRETE, 0.5, 0.8, "walls"),
                _ => continue,
            };
            let h = num(t, "height")
                .filter(|h| *h > 0.2 && *h < 20.0)
                .unwrap_or(hh);
            // an opening where a gate or turnstile stands in the line (as wide as the gate)
            let gaps: Vec<(usize, f64)> = w
                .refs
                .iter()
                .enumerate()
                .filter_map(|(k, id)| {
                    let n = osm.nodes.get(id)?;
                    if is(&n.tags, "barrier", &["gate", "swing_gate", "lift_gate"]) {
                        Some((
                            k,
                            num(&n.tags, "width").unwrap_or(3.5).clamp(1.0, 12.0) / 2.0,
                        ))
                    } else if is(&n.tags, "barrier", &["turnstile"]) {
                        Some((k, 0.5))
                    } else {
                        None
                    }
                })
                .collect();
            let stretches = with_gaps(&line, &gaps).into_iter();
            for open in stretches.flat_map(|l| clear_of(l, &great_gates)) {
                for piece in cut(open) {
                    let m = wall(&piece, th, h, gz);
                    let bin: &'static str = match bin {
                        "walls" => "walls",
                        "fences" => "fences",
                        _ => "hedges",
                    };
                    let matn: &'static str = match matn {
                        "stone_wall" => "stone_wall",
                        "fence_metal" => "fence_metal",
                        _ => "hedge",
                    };
                    bins.get(bin, matn, col, 0.9).append(&m);
                }
            }
            *f.counts
                .entry(match label {
                    "walls" => "walls",
                    "fences" => "fences",
                    _ => "hedges",
                })
                .or_default() += 1;
            continue;
        }
        if let Some(kind) = t.get("waterway") {
            if is_tunnel(t) {
                continue;
            }
            let wd = num(t, "width").unwrap_or(match kind.as_str() {
                "river" => 12.0,
                "canal" => 6.0,
                "stream" => 2.0,
                "ditch" | "drain" => 1.0,
                _ => continue,
            });
            // a dug channel (canal, ditch, drain) has concrete sides standing a little proud
            // of the ground; a river or stream has natural banks
            let lined = matches!(kind.as_str(), "canal" | "ditch" | "drain")
                && !is(t, "lining", &["no", "earth", "grass"]);
            for piece in cut(line.clone()) {
                let dense = mesh::densify_on(&piece, 3.0, gz);
                let mut m = mesh::ribbon(&dense, wd, 0.06);
                m.drape(gz);
                // on a slope the ground's facets would cut through it: higher where it is steep
                m.drape(|x, y| {
                    let dx = gz(x + 5.0, y) - gz(x - 5.0, y);
                    let dy = gz(x, y + 5.0) - gz(x, y - 5.0);
                    (0.06 * dx.hypot(dy)).min(0.45)
                });
                // (a stream too narrow for a bank of its own)
                let bin = if wd < 3.0 {
                    "ground_stream"
                } else {
                    "ground_water"
                };
                bins.get(bin, "water", C_WATER, 0.1).append(&m);
                if lined && dense.len() >= 2 {
                    let wall = (wd * 0.06).clamp(0.15, 0.4);
                    let kerb = bins.get("canal_sides", "concrete", [0.62, 0.61, 0.58], 0.9);
                    for side in [-1.0, 1.0] {
                        let edge = offset(&dense, side * (wd / 2.0 + wall / 2.0));
                        let g: Vec<f64> = edge.iter().map(|q| gz(q[0], q[1])).collect();
                        kerb.append(&strip(&edge, wall, &|i| g[i] - 0.05, &|i| g[i] + 0.35));
                    }
                }
            }
            *f.counts.entry("waterways").or_default() += 1;
            if lined {
                *f.counts.entry("lined channels").or_default() += 1;
            }
            continue;
        }
        if is(t, "natural", &["tree_row"]) {
            for piece in cut(line.clone()) {
                let total = len(&piece);
                let n = (total / 7.0).floor() as usize;
                for k in 0..=n {
                    f.trees
                        .push((point_at(&piece, k as f64 * 7.0).0, tree_tags(t)));
                }
            }
            *f.counts.entry("tree rows").or_default() += 1;
        }
    }

    // ---- ground covers (closed ways and multipolygons) ------------------------------------
    let cover_kind =
        |t: &Tags| -> Option<(&'static str, &'static str, [f32; 3], f64, &'static str)> {
            if is_building(t) {
                return None;
            }
            if is(t, "amenity", &["parking"])
                && !is(t, "parking", &["underground", "multi-storey", "rooftop"])
            {
                return Some((
                    "ground_parking",
                    "parking_asphalt",
                    C_PARKING,
                    0.03,
                    "parking areas",
                ));
            }
            // an outdoor swimming pool: drawn below with its rim and basin
            if is(t, "leisure", &["swimming_pool"])
                && !is(t, "indoor", &["yes"])
                && !is(t, "covered", &["yes"])
            {
                return Some((
                    "ground_pool",
                    "pool_water",
                    [0.30, 0.62, 0.78],
                    0.0,
                    "swimming pools",
                ));
            }
            if is(t, "amenity", &["fountain"]) {
                return Some(("ground_basin", "water", C_WATER, 0.05, "water areas"));
            }
            if is(t, "natural", &["water"])
                || t.contains_key("water")
                || is(t, "landuse", &["reservoir", "basin"])
                || is(t, "leisure", &["swimming_pool"])
            {
                return Some(("ground_water", "water", C_WATER, 0.05, "water areas"));
            }
            // a cemetery: its own grass, then rows of headstones (drawn below)
            if is(t, "landuse", &["cemetery"]) || is(t, "amenity", &["grave_yard"]) {
                return Some((
                    "ground_cemetery",
                    "grass",
                    [0.42, 0.52, 0.32],
                    0.02,
                    "cemeteries",
                ));
            }
            // farmed land: its own ground, then rows on it (drawn below)
            if is(t, "landuse", &["orchard"]) {
                return Some((
                    "ground_orchard",
                    "orchard",
                    [0.47, 0.55, 0.33],
                    0.02,
                    "orchards",
                ));
            }
            if is(t, "landuse", &["vineyard"]) {
                return Some((
                    "ground_vineyard",
                    "vineyard",
                    [0.58, 0.55, 0.38],
                    0.02,
                    "vineyards",
                ));
            }
            if is(t, "landuse", &["farmland"]) {
                return Some((
                    "ground_farmland",
                    "farmland",
                    [0.63, 0.57, 0.41],
                    0.02,
                    "fields",
                ));
            }
            if is(t, "landuse", &["construction", "brownfield"]) {
                return Some((
                    "ground_construction",
                    "dirt",
                    [0.52, 0.45, 0.36],
                    0.02,
                    "building sites",
                ));
            }
            if is(t, "landuse", &["forest"]) || is(t, "natural", &["wood"]) {
                return Some(("ground_woods", "woodland", C_WOOD_GROUND, 0.028, "woods"));
            }
            // planted ground: its plants stand on it (drawn below)
            if is(t, "landuse", &["flowerbed"]) {
                return Some((
                    "ground_flowers",
                    "flower_soil",
                    crate::beds::SOIL,
                    0.045,
                    "flower beds",
                ));
            }
            if is(t, "natural", &["shrubbery"]) {
                return Some((
                    "ground_shrubs",
                    "shrub_ground",
                    crate::beds::SHRUB_GROUND,
                    0.04,
                    "shrubberies",
                ));
            }
            if is(t, "natural", &["scrub", "heath"]) {
                return Some(("ground_scrub", "scrub", crate::beds::SCRUB, 0.024, "scrub"));
            }
            if is(t, "leisure", &["park", "garden", "dog_park"])
                || is(
                    t,
                    "landuse",
                    &[
                        "grass",
                        "meadow",
                        "village_green",
                        "recreation_ground",
                        "allotments",
                    ],
                )
                || is(t, "natural", &["grassland"])
            {
                return Some(("ground_green", "grass", C_GRASS, 0.02, "parks and grass"));
            }
            // a running track: red tartan, just under the pitch it rings
            if is(t, "leisure", &["track"])
                && has_sport(t, &["athletics", "running"])
                && !t.contains_key("building")
            {
                return Some((
                    "ground_track",
                    "track_tartan",
                    [0.66, 0.31, 0.24],
                    0.03,
                    "running tracks",
                ));
            }
            if is(
                t,
                "leisure",
                &["pitch", "track", "playground", "sports_centre", "stadium"],
            ) && !t.contains_key("building")
            {
                // the surface the map gives, else grass green (each its own layer)
                let (bin, mat, col) = sport_surface(t.get("surface").map(String::as_str));
                return Some((bin, mat, col, 0.035, "pitches and playgrounds"));
            }
            // a pier is a deck on piles (pier.rs), not a ground cover
            if crate::pier::is_pier(t) {
                return None;
            }
            if is(t, "place", &["square"])
                || (is(t, "highway", &["pedestrian", "footway"]) && is(t, "area", &["yes"]))
                || is(t, "amenity", &["marketplace"])
                || t.contains_key("area:highway")
                // (a square of several outlines, or with holes, is a relation)
                || (is(t, "highway", &["pedestrian"]) && is(t, "type", &["multipolygon"]))
            {
                let (bin, mat, col) = crate::paving::surface(t);
                return Some((bin, mat, col, crate::paving::SQUARE, "squares"));
            }
            if is(t, "natural", &["bare_rock", "scree", "shingle", "rock"])
                || is(t, "man_made", &["breakwater", "groyne"])
            {
                return Some((
                    "ground_outcrop",
                    "rock",
                    [0.60, 0.57, 0.51],
                    SHOAL_Z,
                    "bare rock",
                ));
            }
            if is(t, "waterway", &["dam"]) {
                return Some((
                    "ground_dam",
                    "rock",
                    [0.64, 0.61, 0.55],
                    SHOAL_Z,
                    "weirs and dams",
                ));
            }
            if is(t, "natural", &["mud", "shoal"]) || is(t, "wetland", &["tidalflat", "mud"]) {
                return Some((
                    "ground_mud",
                    "mud",
                    [0.50, 0.45, 0.36],
                    SHOAL_Z,
                    "mud flats",
                ));
            }
            if is(t, "natural", &["wetland"]) {
                return Some((
                    "ground_wetland",
                    "marsh",
                    [0.40, 0.48, 0.30],
                    SHOAL_Z,
                    "wetlands",
                ));
            }
            if is(t, "natural", &["beach", "sand"]) {
                return Some(("ground_sand", "sand", C_SAND, SHOAL_Z, "sand"));
            }
            None
        };
    let mut covers: Vec<Cover> = Vec::new();
    let mut football: Vec<Vec<P2>> = Vec::new();
    // basketball and tennis courts: (ring, true for basketball)
    let mut courts: Vec<(Vec<P2>, bool)> = Vec::new();
    let mut lots: Vec<Vec<P2>> = Vec::new();
    for w in &osm.ways {
        if w.refs.len() < 4 || w.refs.first() != w.refs.last() {
            continue;
        }
        let Some((bin, mat, col, lift, label)) = cover_kind(&w.tags) else {
            continue;
        };
        let Some(mut ring) = line_of(&w.refs[..w.refs.len() - 1]) else {
            continue;
        };
        let whole = ring.clone();
        if let Some(q) = clip {
            ring = clip_poly(&ring, q);
        }
        if ring.len() >= 3 {
            if is(&w.tags, "leisure", &["pitch", "track"]) {
                f.pitches.push(ring.clone());
            }
            court_of(&w.tags, &ring, &whole, &mut courts, &mut f.counts);
            // a surface car park, whole, gets its bays painted
            if is(&w.tags, "amenity", &["parking"])
                && (!w.tags.contains_key("parking") || is(&w.tags, "parking", &["surface"]))
                && ring == whole
            {
                lots.push(ring.clone());
            }
            // markings only on a whole pitch: a cut one would put them on the cut edge
            if is(&w.tags, "leisure", &["pitch"]) && has_sport(&w.tags, &["soccer"]) {
                if ring == whole {
                    football.push(ring.clone());
                } else {
                    // the area cuts it: no markings on a cut edge, and the count says why
                    *f.counts
                        .entry("football pitches cut by the area (not marked)")
                        .or_default() += 1;
                }
            }
            covers.push((ring, bin, mat, col, lift, tree_tags(&w.tags)));
            *f.counts.entry(label).or_default() += 1;
        }
    }
    let way_refs: HashMap<i64, &Vec<i64>> = osm.ways.iter().map(|w| (w.id, &w.refs)).collect();
    // points on dry land: a corner of every building, and of every street that is no bridge
    let dry_land: Vec<P2> = osm
        .ways
        .iter()
        .filter(|w| {
            // (parts of buildings may well stand over the water: the London Eye)
            w.tags.contains_key("building") && is_building(&w.tags)
                || w.tags.contains_key("highway")
                    && !w.tags.contains_key("bridge")
                    && !is_tunnel(&w.tags)
        })
        .filter_map(|w| osm.nodes.get(w.refs.get(w.refs.len() / 2)?))
        .map(|n| proj.xy(n.lat, n.lon))
        .collect();
    // points down the middle of the rivers and canals, with their names
    let rivers: Vec<(Option<&String>, Vec<P2>)> = osm
        .ways
        .iter()
        .filter(|w| is(&w.tags, "waterway", &["river", "canal"]) && !is_tunnel(&w.tags))
        .filter_map(|w| Some((w.tags.get("name"), line_of(&w.refs)?)))
        .map(|(name, l)| {
            let mid = |s: &[P2]| [(s[0][0] + s[1][0]) / 2.0, (s[0][1] + s[1][1]) / 2.0];
            let mids: Vec<P2> = l.windows(2).map(mid).collect();
            (name, l.into_iter().chain(mids).collect())
        })
        .collect();
    let mut cut_waters: HashSet<Vec<i64>> = HashSet::new();
    for r in &osm.relations {
        if !is(&r.tags, "type", &["multipolygon"]) {
            continue;
        }
        let Some((bin, mat, col, lift, label)) = cover_kind(&r.tags) else {
            continue;
        };
        let pieces = |inner: bool| -> Vec<Vec<i64>> {
            r.members
                .iter()
                .filter(|m| m.kind == "way" && (m.role == "inner") == inner)
                .filter_map(|m| way_refs.get(&m.id).map(|w| w.to_vec()))
                .collect()
        };
        // the islands in a lake, the clearings in a wood: left out of it
        let holes: Vec<Vec<P2>> = crate::build::assemble_rings_pub(pieces(true))
            .iter()
            .filter_map(|ids| line_of(&ids[..ids.len().saturating_sub(1)]))
            .map(|h| clip.map_or_else(|| h.clone(), |q| clip_poly(&h, q)))
            .filter(|h| h.len() >= 3)
            .collect();
        let mut any = false;
        // a wide water of which only some shores are in the map (cutwater.rs)
        let missing = r
            .members
            .iter()
            .any(|m| m.kind == "way" && !way_refs.contains_key(&m.id));
        if let (true, true, Some(q)) = (missing, is(&r.tags, "natural", &["water"]), clip) {
            let mut have: Vec<i64> = r
                .members
                .iter()
                .filter(|m| m.kind == "way" && way_refs.contains_key(&m.id))
                .map(|m| m.id)
                .collect();
            have.sort_unstable();
            // (Sydney's harbour is two relations with the same shores)
            if !cut_waters.insert(have.clone()) {
                continue;
            }
            let shores: Vec<Vec<P2>> = have.iter().filter_map(|id| line_of(way_refs[id])).collect();
            let shores = crate::sea::chain_any(shores);
            // no shore in sight in a small piece of the map (the middle of the Thames): by the
            // whole of it, then
            let whole = osm.bounds.map(|[a, b, c, d]| {
                let (lo, hi) = (proj.xy(a, b), proj.xy(c, d));
                [lo[0], lo[1], hi[0], hi[1]]
            });
            // (in a town of canals, each by its own line)
            let named = |n: &Option<&String>| n.is_some() && *n == r.tags.get("name");
            let own = rivers.iter().any(|(n, _)| named(n));
            let river: Vec<P2> = rivers
                .iter()
                .filter(|(n, _)| !own || named(n))
                .flat_map(|(_, l)| l.iter().copied())
                .collect();
            let told = |q: [f64; 4]| {
                let (sides, islands) = crate::cutwater::close(&shores, q)?;
                let w = crate::cutwater::wet(&sides, &dry_land, &river)?;
                Some((sides, islands, w))
            };
            let wider = || {
                let whole = whole?;
                let (mut sides, islands, w) = told(whole)?;
                // (the level is cut a little wider than the map: the water goes on to its edge)
                let out = |p: &P2| {
                    let mut p = *p;
                    for k in 0..2 {
                        if (p[k] - whole[k]).abs() < 1e-3 {
                            p[k] = p[k].min(q[k]);
                        } else if (p[k] - whole[k + 2]).abs() < 1e-3 {
                            p[k] = p[k].max(q[k + 2]);
                        }
                    }
                    p
                };
                for side in &mut sides {
                    let wide = side.iter().map(|r| r.iter().map(out).collect::<Vec<_>>());
                    *side = wide.map(|r| clip_poly(&r, q)).collect();
                    side.retain(|r| r.len() >= 3);
                }
                Some((sides, islands, w))
            };
            if let Some((sides, islands, w)) = told(q).or_else(wider) {
                {
                    for ring in &sides[w] {
                        let in_it: Vec<Vec<P2>> = islands
                            .iter()
                            .filter(|h| inside(ring, h[0]))
                            .cloned()
                            .collect();
                        let ring = cut_holes(ring.clone(), in_it);
                        covers.push((ring, bin, mat, col, lift, tree_tags(&r.tags)));
                    }
                    *f.counts.entry(label).or_default() += 1;
                    *f.counts
                        .entry("waters closed at the edge of the map")
                        .or_default() += 1;
                    continue;
                }
            }
        }
        for ring_ids in crate::build::assemble_rings_pub(pieces(false)) {
            let Some(mut ring) = line_of(&ring_ids[..ring_ids.len().saturating_sub(1)]) else {
                continue;
            };
            let whole = ring.clone();
            if let Some(q) = clip {
                ring = clip_poly(&ring, q);
            }
            if ring.len() >= 3 {
                if is(&r.tags, "leisure", &["pitch", "track"]) {
                    f.pitches.push(ring.clone());
                }
                court_of(&r.tags, &ring, &whole, &mut courts, &mut f.counts);
                if is(&r.tags, "leisure", &["pitch"]) && has_sport(&r.tags, &["soccer"]) {
                    if ring == whole {
                        football.push(ring.clone());
                    } else {
                        // the area cuts it: no markings on a cut edge, and the count says why
                        *f.counts
                            .entry("football pitches cut by the area (not marked)")
                            .or_default() += 1;
                    }
                }
                let in_it: Vec<Vec<P2>> = holes
                    .iter()
                    .filter(|h| h.iter().filter(|p| inside(&whole, **p)).count() * 2 > h.len())
                    .cloned()
                    .collect();
                let ring = cut_holes(ring, in_it);
                covers.push((ring, bin, mat, col, lift, tree_tags(&r.tags)));
                any = true;
            }
        }
        if any {
            *f.counts.entry(label).or_default() += 1;
        }
    }
    // Platforms beside tracks, above ground: a raised concrete slab, 55 cm for trains
    // (Turkish main-line height), 30 cm for trams, 90 cm for metros at the surface, a kerb's
    // height for other platforms (ferry or unspecified); height=* wins. Platforms underground
    // (tunnel, a layer or level below zero, indoor) are left out.
    for w in &osm.ways {
        let t = &w.tags;
        let platform = is(t, "railway", &["platform"])
            || (is(t, "public_transport", &["platform"]) && !t.contains_key("bus"));
        let below = is_tunnel(t)
            || t.get("layer")
                .and_then(|v| v.parse::<f64>().ok())
                .is_some_and(|l| l < 0.0)
            || t.get("level")
                .and_then(|v| v.parse::<f64>().ok())
                .is_some_and(|l| l < 0.0)
            || is(t, "location", &["underground", "indoor"])
            || is(t, "indoor", &["yes", "room", "area", "corridor"]);
        if !platform || below || w.refs.len() < 4 || w.refs.first() != w.refs.last() {
            continue;
        }
        let Some(mut ring) = line_of(&w.refs[..w.refs.len() - 1]) else {
            continue;
        };
        if let Some(q) = clip {
            ring = clip_poly(&ring, q);
        }
        if ring.len() < 3 || mesh::signed_area(&ring).abs() < 2.0 {
            continue;
        }
        if mesh::signed_area(&ring) < 0.0 {
            ring.reverse();
        }
        let h = num(t, "height")
            .unwrap_or(if is(t, "train", &["yes"]) {
                0.55
            } else if is(t, "tram", &["yes"]) || is(t, "light_rail", &["yes"]) {
                0.3
            } else if is(t, "subway", &["yes"]) {
                0.9
            } else {
                0.15
            })
            .clamp(0.1, 1.5);
        // a platform is level: its top `h` above the highest ground under it, its base down to
        // the lowest, so on a slope it stands up all round
        let (lo, hi) = ring
            .iter()
            .map(|p| gz(p[0], p[1]))
            .fold((f64::MAX, f64::MIN), |(a, b), g| (a.min(g), b.max(g)));
        let m = bins.get("platforms", "concrete", [0.66, 0.65, 0.62], 0.9);
        solid(m, &ring, lo - 0.05, hi + h);
        *f.counts.entry("platforms").or_default() += 1;
    }
    // Canopies (petrol stations, platforms): a roof slab at height=* (else 4.5 m) on
    // columns down the middle of its length, every 8 m or so. Open shelters (picnic
    // shelters, gazebos; see `open_shelter`) the same way, lower (2.8 m) and lighter, on a
    // post at each corner, even when the map calls them a building.
    // ways that outline a building relation: that relation draws them (as a building)
    let in_building_relation: HashSet<i64> = osm
        .relations
        .iter()
        // (the relations build.rs draws: multipolygon or building type, building tags)
        .filter(|r| is(&r.tags, "type", &["multipolygon", "building"]) && is_building(&r.tags))
        .flat_map(|r| r.members.iter().filter(|m| m.kind == "way").map(|m| m.id))
        .collect();
    for w in &osm.ways {
        let t = &w.tags;
        let shelter = open_shelter(t) && !in_building_relation.contains(&w.id);
        let roof_only = walls_free_roof(t) && !in_building_relation.contains(&w.id);
        if !(shelter || roof_only || is(t, "man_made", &["canopy"]) && !t.contains_key("building"))
            || w.refs.len() < 4
            || w.refs.first() != w.refs.last()
        {
            continue;
        }
        let Some(mut ring) = line_of(&w.refs[..w.refs.len() - 1]) else {
            continue;
        };
        if let Some(q) = clip {
            ring = clip_poly(&ring, q);
        }
        // (a shelter however small: it is skipped as a point below, so it must be drawn here)
        let min_area = if shelter { 0.5 } else { 4.0 };
        if ring.len() < 3 || mesh::signed_area(&ring).abs() < min_area {
            continue;
        }
        if mesh::signed_area(&ring) < 0.0 {
            ring.reverse();
        }
        let Some((c, u, len, wid)) = min_rect(&ring) else {
            continue;
        };
        let g = ring.iter().map(|p| gz(p[0], p[1])).fold(f64::MAX, f64::min);
        if shelter {
            // a light roof on a post at each corner (and between, every 4 m on long sides)
            let h = num(t, "height").unwrap_or(2.8).clamp(2.2, 8.0);
            let m = bins.get("shelters", "shelter_wood", [0.52, 0.38, 0.24], 0.8);
            let v = [-u[1], u[0]];
            // a gabled roof over a near-rectangular shelter (ridge along its length, 0.3 m
            // eaves), else a flat one on the outline
            if mesh::signed_area(&ring).abs() > 0.85 * len * wid {
                let rise = (wid * 0.25).clamp(0.5, 1.5);
                let at = |a: f64, b: f64, z: f64| -> [f32; 3] {
                    [
                        (c[0] + u[0] * a + v[0] * b) as f32,
                        (c[1] + u[1] * a + v[1] * b) as f32,
                        z as f32,
                    ]
                };
                let (l, w2) = (len / 2.0 + 0.3, wid / 2.0 + 0.3);
                let (eave, ridge) = (g + h, g + h + rise);
                // the underside 8 cm below the top (a board's thickness): two faces in one
                // place flicker in a renderer
                let under = |p: [f32; 3]| [p[0], p[1], p[2] - 0.08];
                for s in [1.0, -1.0] {
                    // the slope on side s, seen from above and from below
                    let (a, b, cc, d) = (
                        at(-l, s * w2, eave),
                        at(l, s * w2, eave),
                        at(l, 0.0, ridge),
                        at(-l, 0.0, ridge),
                    );
                    if s > 0.0 {
                        m.quad(a, b, cc, d);
                        m.quad(under(d), under(cc), under(b), under(a));
                    } else {
                        m.quad(b, a, d, cc);
                        m.quad(under(cc), under(d), under(a), under(b));
                    }
                    // the gable end at s * l
                    let (e0, e1, top) = (
                        at(s * l, w2, eave),
                        at(s * l, -w2, eave),
                        at(s * l, 0.0, ridge),
                    );
                    m.tri(e0, e1, top);
                    // its back 3 cm in (it stands upright: lowering it would not part them)
                    let inward = |p: [f32; 3]| {
                        [
                            p[0] - (u[0] * s * 0.03) as f32,
                            p[1] - (u[1] * s * 0.03) as f32,
                            p[2],
                        ]
                    };
                    m.tri(inward(e1), inward(e0), inward(top));
                }
            } else {
                solid(m, &ring, g + h, g + h + 0.2);
            }
            let (hl, hw) = ((len / 2.0 - 0.3).max(0.0), (wid / 2.0 - 0.3).max(0.0));
            let per = |l: f64| ((2.0 * l / 4.0).ceil() as usize).max(1);
            let (nl, nw) = (per(hl), per(hw));
            let mut posts: Vec<P2> = Vec::new();
            for i in 0..=nl {
                for j in 0..=nw {
                    // the outline of the rectangle only
                    if i != 0 && i != nl && j != 0 && j != nw {
                        continue;
                    }
                    let a = -hl + 2.0 * hl * i as f64 / nl as f64;
                    let b = -hw + 2.0 * hw * j as f64 / nw as f64;
                    posts.push([c[0] + u[0] * a + v[0] * b, c[1] + u[1] * a + v[1] * b]);
                }
            }
            for q in posts.into_iter().filter(|q| inside(&ring, *q)) {
                solid(m, &ngon(q[0], q[1], 0.08, 6), gz(q[0], q[1]), g + h);
            }
            *f.counts.entry("open shelters (roof on posts)").or_default() += 1;
            continue;
        }
        // its underside: min_height, else 0.4 m under height, else 4.5 m
        let h = num(t, "min_height")
            .or_else(|| num(t, "height").map(|h| h - 0.4))
            .unwrap_or(4.5)
            .clamp(2.2, 15.0);
        let m = bins.get("canopies", "canopy_metal", [0.82, 0.83, 0.84], 0.6);
        solid(m, &ring, g + h, g + h + 0.4);
        for q in canopy_columns(c, u, len, wid) {
            if inside(&ring, q) {
                solid(m, &ngon(q[0], q[1], 0.2, 8), gz(q[0], q[1]), g + h);
            }
        }
        *f.counts.entry("canopies").or_default() += 1;
    }
    for (ring, basketball) in &courts {
        let (mut lines, mut kit) = (Mesh::default(), Mesh::default());
        let ok = if *basketball {
            basketball_markings(ring, 0.035, gz, &mut lines, &mut kit)
        } else {
            tennis_markings(ring, 0.035, gz, &mut lines, &mut kit)
        };
        if ok {
            bins.get("pitch_lines", "line_paint", [0.93, 0.93, 0.90], 0.8)
                .append(&lines);
            bins.get("pitch_goals", "goal_frame", [0.95, 0.95, 0.95], 0.5)
                .append(&kit);
            let label = if *basketball {
                "basketball courts marked"
            } else {
                "tennis courts marked"
            };
            *f.counts.entry(label).or_default() += 1;
        }
    }
    for ring in &football {
        let (mut lines, mut goals) = (Mesh::default(), Mesh::default());
        if football_markings(ring, 0.035, gz, &mut lines, &mut goals) {
            bins.get("pitch_lines", "line_paint", [0.93, 0.93, 0.90], 0.8)
                .append(&lines);
            bins.get("pitch_goals", "goal_frame", [0.95, 0.95, 0.95], 0.5)
                .append(&goals);
            *f.counts.entry("football pitches marked").or_default() += 1;
        }
    }
    lay_squares(&mut covers, guess_paving, gz, &mut bins, &mut f.counts);
    // for headstones: every road and path on the ground (their half width, streets with
    // room for a sidewalk) and every building outline, gathered once
    let has_cemetery = covers.iter().any(|c| c.1 == "ground_cemetery");
    // (and for rows on farmed land, which stop where a road or track crosses the field)
    let has_rows = covers.iter().any(|c| {
        matches!(
            c.1,
            "ground_orchard"
                | "ground_vineyard"
                | "ground_farmland"
                | "ground_flowers"
                | "ground_shrubs"
                | "ground_scrub"
        )
    });
    let all_paths: Vec<(P2, P2, f64)> = if has_cemetery || has_rows {
        osm.ways
            .iter()
            // on the ground: a road on a bridge or in a tunnel leaves the ground under or over
            // it free
            .filter(|w| {
                w.tags.contains_key("highway")
                    && !w.tags.contains_key("area")
                    && !crate::catenary::off_ground(&w.tags)
            })
            .filter_map(|w| {
                let l = line_of(&w.refs)?;
                let street = matches!(
                    w.tags.get("highway").map(String::as_str),
                    Some("primary" | "secondary" | "tertiary" | "residential" | "unclassified")
                );
                let half = width_of(&w.tags) / 2.0 + if street { 3.0 } else { 0.0 };
                Some(l.windows(2).map(|s| (s[0], s[1], half)).collect::<Vec<_>>())
            })
            .flatten()
            .collect()
    } else {
        Vec::new()
    };
    let widest = all_paths.iter().map(|p| p.2).fold(0.0, f64::max);
    let has_plants =
        (covers.iter()).any(|c| matches!(c.1, "ground_flowers" | "ground_shrubs" | "ground_scrub"));
    let all_houses: Vec<Vec<P2>> = if has_cemetery || has_plants {
        osm.ways
            .iter()
            .filter(|w| w.tags.contains_key("building") && w.refs.len() >= 4)
            .filter_map(|w| line_of(&w.refs[..w.refs.len() - 1]))
            .collect()
    } else {
        Vec::new()
    };
    for (ring, bin, mat, col, lift, ttags) in &covers {
        if *bin == "ground_pool" {
            let (mut rim, mut water) = (Mesh::default(), Mesh::default());
            if pool(ring, gz, &mut rim, &mut water) {
                bins.get("pool_rims", "pool_coping", [0.88, 0.87, 0.83], 0.8)
                    .append(&rim);
                bins.get(bin, mat, *col, 0.1).append(&water);
            } else {
                // too small or thin for a rim: plain water on the ground as before (nothing
                // under 2 m²), glossy like the other pool water
                bins.get(bin, mat, *col, 0.1).append(&cover(ring, 0.05, gz));
            }
            continue;
        }
        let m = cover(ring, *lift, gz);
        // (a bed too large to be all flowers is a lawn with a border of them)
        let bordered =
            *bin == "ground_flowers" && mesh::signed_area(ring).abs() > crate::beds::ALL_FLOWERS;
        if bordered {
            bins.get("ground_green", "grass", C_GRASS, 0.9).append(&m);
        } else {
            bins.get(bin, mat, *col, 0.9).append(&m);
        }
        if *bin == "ground_cemetery" {
            // rows of graves 2.6 m apart along the plot's long side, a headstone every 1.6 m
            // at the head of each, standing across the row; none on the paths through it
            let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
            for p in ring {
                lo = [lo[0].min(p[0]), lo[1].min(p[1])];
                hi = [hi[0].max(p[0]), hi[1].max(p[1])];
            }
            // as far out as the widest road there is reaches into the plot (its half width with
            // any sidewalk room, plus the margin)
            let reach = widest + 1.0;
            let near = |a: P2, b: P2| {
                a[0].min(b[0]) < hi[0] + reach
                    && a[0].max(b[0]) > lo[0] - reach
                    && a[1].min(b[1]) < hi[1] + reach
                    && a[1].max(b[1]) > lo[1] - reach
            };
            let paths: Vec<&(P2, P2, f64)> =
                all_paths.iter().filter(|(a, b, _)| near(*a, *b)).collect();
            let houses: Vec<&Vec<P2>> = all_houses
                .iter()
                .filter(|r| r.iter().any(|p| near(*p, *p)))
                .collect();
            let on_path = |p: P2| {
                paths.iter().any(|&&(a, b, half)| {
                    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                    let l2 = (dx * dx + dy * dy).max(1e-12);
                    let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0);
                    (p[0] - a[0] - dx * t).hypot(p[1] - a[1] - dy * t) < half + 0.6
                })
            };
            let stones = bins.get("headstones", "grave_stone", [0.80, 0.79, 0.75], 0.7);
            let mut n = 0usize;
            for (a, b) in rows_in(ring, 2.6) {
                let l = (b[0] - a[0]).hypot(b[1] - a[1]);
                let yaw = (b[1] - a[1]).atan2(b[0] - a[0]);
                let k = (l / 1.6).floor() as usize;
                for i in 0..k {
                    let s = (i as f64 + 0.5) * l / k as f64;
                    let p = [a[0] + (b[0] - a[0]) * s / l, a[1] + (b[1] - a[1]) * s / l];
                    // nor in or against a chapel or other building in the cemetery
                    let in_house = houses.iter().any(|r| {
                        inside(r, p)
                            || r.iter().enumerate().any(|(i, a)| {
                                let b = r[(i + 1) % r.len()];
                                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                                let l2 = (dx * dx + dy * dy).max(1e-12);
                                let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2)
                                    .clamp(0.0, 1.0);
                                (p[0] - a[0] - dx * t).hypot(p[1] - a[1] - dy * t) < 0.6
                            })
                    });
                    if on_path(p) || in_house || !inside(ring, p) {
                        continue;
                    }
                    // stones differ a little in height, by place
                    let j = crate::seed::unit(crate::seed::key_xy(p[0], p[1]), "grave");
                    let h = 0.55 + 0.35 * j;
                    headstone(stones, p, gz(p[0], p[1]) + lift, h, yaw);
                    n += 1;
                }
            }
            *f.counts.entry("headstones").or_default() += n;
        }
        // rows across farmed land: tree rows in orchards (with the trees themselves where the
        // orchard is small enough), vine rows, furrows in fields; along the plot's long side
        let rowed = match *bin {
            "ground_orchard" => {
                Some(("orchard_rows", "orchard_rows", [0.33, 0.43, 0.24], 5.5, 2.4))
            }
            "ground_vineyard" => Some(("vine_rows", "vine_rows", [0.38, 0.45, 0.26], 2.5, 0.7)),
            "ground_farmland" => Some(("furrows", "furrows", [0.55, 0.49, 0.35], 3.0, 1.0)),
            _ => None,
        };
        if let Some((rbin, rmat, rcol, spacing, width)) = rowed {
            // the rows, cut where a road or path crosses the field (its half width, plus half
            // a row): a row drawn over the road would lie on its surface
            let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
            for p in ring.iter() {
                lo = [lo[0].min(p[0]), lo[1].min(p[1])];
                hi = [hi[0].max(p[0]), hi[1].max(p[1])];
            }
            let reach = widest + width;
            let crossing: Vec<&(P2, P2, f64)> = all_paths
                .iter()
                .filter(|(a, b, _)| {
                    a[0].min(b[0]) < hi[0] + reach
                        && a[0].max(b[0]) > lo[0] - reach
                        && a[1].min(b[1]) < hi[1] + reach
                        && a[1].max(b[1]) > lo[1] - reach
                })
                .collect();
            let rows: Vec<(P2, P2)> = rows_in(ring, spacing)
                .into_iter()
                .flat_map(|(a, b)| off_paths(a, b, &crossing, width / 2.0))
                .collect();
            let z = |p: P2| gz(p[0], p[1]) + lift + 0.01;
            let rm = bins.get(rbin, rmat, rcol, 0.95);
            for &(a, b) in &rows {
                row_strip(a, b, width, &z, rm);
            }
            *f.counts.entry("rows on farmed land").or_default() += rows.len();
            if *bin == "ground_orchard" {
                // a fruit tree every 4.5 m along each row, unless that is more than 600 trees
                let n: f64 = rows
                    .iter()
                    .map(|(a, b)| ((b[0] - a[0]).hypot(b[1] - a[1]) / 4.5).floor())
                    .sum();
                if n <= 600.0 {
                    let mut t = ttags.clone();
                    t.entry("species:en".into())
                        .or_insert_with(|| "fruit tree".into());
                    for &(a, b) in &rows {
                        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
                        let k = (l / 4.5).floor() as usize;
                        for i in 0..k {
                            let s = (i as f64 + 0.5) * l / k as f64;
                            let p = [a[0] + (b[0] - a[0]) * s / l, a[1] + (b[1] - a[1]) * s / l];
                            f.trees.push((p, t.clone()));
                        }
                    }
                } else {
                    *f.counts
                        .entry("orchards too big for single trees (rows only)")
                        .or_default() += 1;
                }
            }
        }
        // flowers, clipped shrubs, wild bushes: off the paths and out of the houses
        let planted = match *bin {
            // (step, widest step, most plants)
            "ground_flowers" => Some((0.55, 600.0)),
            "ground_shrubs" => Some((1.15, 500.0)),
            "ground_scrub" => Some((3.0, 1100.0)),
            _ => None,
        };
        if let Some((step, most)) = planted {
            let area = if bordered {
                crate::beds::BORDER
                    * (0..ring.len())
                        .map(|i| {
                            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                            (b[0] - a[0]).hypot(b[1] - a[1])
                        })
                        .sum::<f64>()
            } else {
                mesh::signed_area(ring).abs()
            };
            let step = (area / most).sqrt().max(step);
            let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
            for p in ring.iter() {
                lo = [lo[0].min(p[0]), lo[1].min(p[1])];
                hi = [hi[0].max(p[0]), hi[1].max(p[1])];
            }
            let over = |a: P2, b: P2, m: f64| {
                a[0].min(b[0]) < hi[0] + m
                    && a[0].max(b[0]) > lo[0] - m
                    && a[1].min(b[1]) < hi[1] + m
                    && a[1].max(b[1]) > lo[1] - m
            };
            let paths: Vec<&(P2, P2, f64)> = (all_paths.iter())
                .filter(|(a, b, half)| over(*a, *b, half + 2.0))
                .collect();
            let houses: Vec<&Vec<P2>> = (all_houses.iter())
                .filter(|r| {
                    let (mut a, mut b) = ([f64::MAX; 2], [f64::MIN; 2]);
                    for p in r.iter() {
                        a = [a[0].min(p[0]), a[1].min(p[1])];
                        b = [b[0].max(p[0]), b[1].max(p[1])];
                    }
                    over(a, b, 2.0)
                })
                .collect();
            let colours = crate::beds::palette(crate::seed::key_xy(ring[0][0], ring[0][1]));
            let mut n = 0;
            for p in scattered(ring, step, "plants") {
                let key = crate::seed::key_xy(p[0], p[1]);
                let j = crate::seed::unit(key, "plant.r");
                let size = match *bin {
                    "ground_flowers" => (0.30 + 0.08 * j) * (step / 0.55).min(1.6),
                    "ground_shrubs" => (0.52 + 0.12 * j) * (step / 1.15).min(1.6),
                    // (a wild bush here, a thicket there)
                    _ => (0.5 + 0.9 * j * j) * (step / 3.0).min(1.7),
                };
                if bordered && crate::roof::dist_to_ring(ring, p) > crate::beds::BORDER {
                    continue;
                }
                let clear = paths
                    .iter()
                    .all(|(a, b, half)| seg_d(p, *a, *b) > half + size)
                    && !houses
                        .iter()
                        .any(|r| inside(r, p) || crate::roof::dist_to_ring(r, p) < size);
                if !clear {
                    continue;
                }
                n += 1;
                let z = gz(p[0], p[1]) + lift;
                if *bin == "ground_flowers" {
                    let edge = crate::roof::dist_to_ring(ring, p);
                    let (name, colour) = crate::beds::BLOOMS[crate::beds::bloom(edge, colours)];
                    let (mut leaves, mut bloom) = (Mesh::default(), Mesh::default());
                    crate::beds::clump(&mut leaves, &mut bloom, p, z, size, j * 6.0);
                    bins.get("flower_leaves", "flower_leaves", crate::beds::LEAVES, 1.0)
                        .append(&leaves);
                    bins.get(name, name, colour, 0.9).append(&bloom);
                } else {
                    let m = if *bin == "ground_shrubs" {
                        bins.get("shrubs", "hedge", C_HEDGE, 1.0)
                    } else {
                        bins.get("shrubs_wild", "shrubs_wild", [0.32, 0.43, 0.21], 1.0)
                    };
                    crate::gardens::bush(m, p, z, size);
                }
            }
            let what = if *bin == "ground_flowers" {
                "clumps of flowers on flower beds"
            } else {
                "bushes on scrub and shrubberies"
            };
            *f.counts.entry(what).or_default() += n;
        }
        // stones on bare rock, reeds in a marsh: on a jittered grid, wider in a large one
        if *bin == "ground_outcrop" || *bin == "ground_wetland" {
            let (rock, most) = (*bin == "ground_outcrop", 900.0);
            let area = mesh::signed_area(ring).abs();
            let step = (area / most).sqrt().max(if rock { 7.0 } else { 4.0 });
            for p in scattered(ring, step, "stones") {
                let z = gz(p[0], p[1]);
                if rock {
                    let j = crate::seed::unit(crate::seed::key_xy(p[0], p[1]), "stone.r");
                    let m = bins.get("boulders", "rock", crate::landforms::ROCK, 1.0);
                    crate::landforms::boulder(m, p, z, 0.5 + 1.6 * j * j);
                } else {
                    let m = bins.get("reeds", "reed", crate::landforms::REED, 1.0);
                    crate::landforms::reeds(m, p, z);
                }
            }
        }
        if *bin == "ground_woods" {
            // every 9 m, wider in a large wood: about 2400 trees at most, over all of it
            let area = mesh::signed_area(ring).abs();
            for p in scattered(ring, (area / 2400.0).sqrt().max(9.0), "woods") {
                f.trees.push((p, ttags.clone()));
            }
        }
    }

    // ---- point features ------------------------------------------------------------------
    // Points from nodes, and small areas by their middle.
    // (where, tags, footprint size, OSM object)
    let mut points: Vec<(P2, &Tags, Option<f64>, String)> = Vec::new();
    for (id, n) in &osm.nodes {
        if n.tags.is_empty() {
            continue;
        }
        points.push((proj.xy(n.lat, n.lon), &n.tags, None, format!("node/{id}")));
    }
    // Objects seen in street photos that the map lacks (same kind not already close by).
    let mut seen: Vec<(P2, &'static str)> = points
        .iter()
        .filter_map(|(p, t, _, _)| kind_key(t).map(|k| (*p, k.0)))
        .collect();
    for (ll, t) in extra {
        let Some((k, r)) = kind_key(t) else { continue };
        let p = proj.xy(ll[0], ll[1]);
        if seen
            .iter()
            .any(|(q, kk)| *kk == k && (q[0] - p[0]).hypot(q[1] - p[1]) < r)
        {
            continue;
        }
        seen.push((p, k));
        points.push((p, t, None, "photo".to_string()));
    }
    // Lit streets (lit=yes) get lamps along their edge where none are mapped or seen.
    let lamp_tags: Tags = [
        ("highway".to_string(), "street_lamp".to_string()),
        ("source".to_string(), "lit_street".to_string()),
    ]
    .into_iter()
    .collect();
    let mut lit_lamps: Vec<P2> = Vec::new();
    for w in &osm.ways {
        let t = &w.tags;
        if !is(t, "lit", &["yes", "24/7", "automatic"])
            || !t.contains_key("highway")
            || f.skip_ways.contains(&w.id)
            || is_foot(t) && !is(t, "highway", &["pedestrian"])
        {
            continue;
        }
        let Some(line) = line_of(&w.refs) else {
            continue;
        };
        let half = width_of(t) / 2.0 + 0.8;
        for piece in cut(line) {
            let total = len(&piece);
            let mut s = 12.0;
            let mut side = 1.0;
            while s < total {
                let (c, dir) = point_at(&piece, s);
                let p = [
                    c[0] - dir.sin() * half * side,
                    c[1] + dir.cos() * half * side,
                ];
                let near = seen
                    .iter()
                    .any(|(q, k)| *k == "lamp" && (q[0] - p[0]).hypot(q[1] - p[1]) < 18.0)
                    || lit_lamps
                        .iter()
                        .any(|q| (q[0] - p[0]).hypot(q[1] - p[1]) < 18.0);
                if !near {
                    lit_lamps.push(p);
                }
                s += 30.0;
                side = -side;
            }
        }
    }
    for p in &lit_lamps {
        points.push((*p, &lamp_tags, None, "lit street".to_string()));
    }
    for w in &osm.ways {
        // (open shelters drawn as a roof on posts below, not again as a point here)
        if w.refs.len() < 4
            || w.refs.first() != w.refs.last()
            || is_building(&w.tags)
            || open_shelter(&w.tags)
        {
            continue;
        }
        let t = &w.tags;
        let interesting = is(t, "shop", &["kiosk"])
            || is(t, "historic", &["memorial", "monument"])
            || is(t, "tourism", &["artwork"])
            || is(t, "amenity", &["fountain", "shelter"])
            || (is(t, "man_made", &["tower"]) && is(t, "tower:type", &["clock"]))
            || is(t, "man_made", &["silo", "storage_tank"]);
        if !interesting {
            continue;
        }
        if let Some(r) = line_of(&w.refs[..w.refs.len() - 1]) {
            let c = [
                r.iter().map(|p| p[0]).sum::<f64>() / r.len() as f64,
                r.iter().map(|p| p[1]).sum::<f64>() / r.len() as f64,
            ];
            let size = (mesh::signed_area(&r).abs()).sqrt();
            points.push((c, t, Some(size), format!("way/{}", w.id)));
        }
    }

    // Street objects mapped on the road line itself (a bus stop is often a node of the
    // street, a lamp or sign may be off by a metre or two) are moved to the kerb: just
    // outside the carriageway, on the side they were on (right of the travel direction
    // when right on the centre line), and shelters turn their back to the road.
    let mut carriage: Vec<(P2, P2, f64)> = Vec::new();
    let mut cgrid: std::collections::HashMap<(i64, i64), Vec<usize>> = Default::default();
    for w in &osm.ways {
        let t = &w.tags;
        if !t.contains_key("highway")
            || is_foot(t)
            || is(t, "highway", &["pedestrian"])
            || t.contains_key("tunnel")
            || is(t, "area", &["yes"])
        {
            continue;
        }
        let Some(line) = line_of(&w.refs) else {
            continue;
        };
        let half = width_of(t) / 2.0;
        for s in line.windows(2) {
            let i = carriage.len();
            carriage.push((s[0], s[1], half));
            let (x0, x1) = (s[0][0].min(s[1][0]) - half, s[0][0].max(s[1][0]) + half);
            let (y0, y1) = (s[0][1].min(s[1][1]) - half, s[0][1].max(s[1][1]) + half);
            for gx in (x0 / 25.0).floor() as i64..=(x1 / 25.0).floor() as i64 {
                for gy in (y0 / 25.0).floor() as i64..=(y1 / 25.0).floor() as i64 {
                    cgrid.entry((gx, gy)).or_default().push(i);
                }
            }
        }
    }
    // Returns the moved point and, when it was moved, the outward direction (unit vector
    // pointing away from the road).
    let to_kerb = |p: P2| -> (P2, Option<P2>) {
        let mut q = p;
        let mut away = None;
        for _ in 0..3 {
            let key = ((q[0] / 25.0).floor() as i64, (q[1] / 25.0).floor() as i64);
            let mut worst: Option<(f64, P2, P2, f64)> = None; // (overlap, foot, dir, half)
            for &i in cgrid.get(&key).map(|v| v.as_slice()).unwrap_or(&[]) {
                let (a, b, half) = carriage[i];
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let l2 = dx * dx + dy * dy;
                if l2 < 1e-6 {
                    continue;
                }
                let t = (((q[0] - a[0]) * dx + (q[1] - a[1]) * dy) / l2).clamp(0.0, 1.0);
                let foot = [a[0] + t * dx, a[1] + t * dy];
                let d = (q[0] - foot[0]).hypot(q[1] - foot[1]);
                let over = half + 0.5 - d;
                if over > 0.0 && worst.is_none_or(|w| over > w.0) {
                    let l = l2.sqrt();
                    worst = Some((over, foot, [dx / l, dy / l], half));
                }
            }
            let Some((_, foot, dir, half)) = worst else {
                break;
            };
            let (vx, vy) = (q[0] - foot[0], q[1] - foot[1]);
            let d = vx.hypot(vy);
            // on the centre line: the right-hand side of the way's direction
            let n = if d > 0.3 {
                [vx / d, vy / d]
            } else {
                [dir[1], -dir[0]]
            };
            q = [foot[0] + n[0] * (half + 1.2), foot[1] + n[1] * (half + 1.2)];
            away = Some(n);
        }
        (q, away)
    };
    // Shop and street things mapped inside a building outline (an ATM in a bank's wall, a
    // café's tables, a taxi stand drawn on the building it uses) are moved out in front:
    // 1.2 m past the wall that faces the nearest road, facing away from the wall.
    let mut bld: Vec<Vec<P2>> = Vec::new();
    let mut bgrid: std::collections::HashMap<(i64, i64), Vec<usize>> = Default::default();
    for w in &osm.ways {
        if w.refs.len() < 4 || w.refs.first() != w.refs.last() || !is_building(&w.tags) {
            continue;
        }
        let Some(r) = line_of(&w.refs[..w.refs.len() - 1]) else {
            continue;
        };
        let i = bld.len();
        let (x0, x1) = r
            .iter()
            .fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p[0]), a.1.max(p[0])));
        let (y0, y1) = r
            .iter()
            .fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p[1]), a.1.max(p[1])));
        for gx in (x0 / 25.0).floor() as i64..=(x1 / 25.0).floor() as i64 {
            for gy in (y0 / 25.0).floor() as i64..=(y1 / 25.0).floor() as i64 {
                bgrid.entry((gx, gy)).or_default().push(i);
            }
        }
        bld.push(r);
    }
    let road_d = |p: P2| -> f64 {
        let (cx, cy) = ((p[0] / 25.0).floor() as i64, (p[1] / 25.0).floor() as i64);
        let mut best = f64::MAX;
        for gx in cx - 1..=cx + 1 {
            for gy in cy - 1..=cy + 1 {
                for &i in cgrid.get(&(gx, gy)).map(|v| v.as_slice()).unwrap_or(&[]) {
                    let (a, b, half) = carriage[i];
                    best = best.min(seg_d(p, a, b) - half);
                }
            }
        }
        best
    };
    let out_of_building = |p: P2| -> Option<(P2, P2)> {
        let key = ((p[0] / 25.0).floor() as i64, (p[1] / 25.0).floor() as i64);
        let r = bgrid
            .get(&key)?
            .iter()
            .map(|&i| &bld[i])
            .find(|r| inside(r, p))?;
        let ccw = mesh::signed_area(r) > 0.0;
        let mut best: Option<(f64, P2, P2)> = None;
        for k in 0..r.len() {
            let (a, b) = (r[k], r[(k + 1) % r.len()]);
            let l = (b[0] - a[0]).hypot(b[1] - a[1]);
            if l < 1.5 {
                continue;
            }
            // outward normal
            let n = if ccw {
                [(b[1] - a[1]) / l, -(b[0] - a[0]) / l]
            } else {
                [-(b[1] - a[1]) / l, (b[0] - a[0]) / l]
            };
            let t = (((p[0] - a[0]) * (b[0] - a[0]) + (p[1] - a[1]) * (b[1] - a[1])) / (l * l))
                .clamp(0.15, 0.85);
            let foot = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            let q = [foot[0] + n[0] * 1.2, foot[1] + n[1] * 1.2];
            // the wall nearest a road wins; then the one nearest the mapped point
            let score = road_d(q).min(60.0) + 0.3 * (p[0] - foot[0]).hypot(p[1] - foot[1]);
            if best.is_none_or(|b| score < b.0) {
                best = Some((score, q, n));
            }
        }
        best.map(|b| (b.1, b.2))
    };
    // Ground taken by walls: buildings and the parts a landmark is modelled from in the map
    // (İzmir's clock tower is drawn in parts there, fountains and all).
    let mut walls: Vec<Vec<P2>> = Vec::new();
    let mut sgrid: std::collections::HashMap<(i64, i64), Vec<usize>> = Default::default();
    for w in &osm.ways {
        if w.refs.len() < 4
            || w.refs.first() != w.refs.last()
            || !(is_building(&w.tags) || w.tags.contains_key("building:part"))
            || is(&w.tags, "building", &["roof", "no"])
            || w.tags.contains_key("min_height") && num(&w.tags, "min_height").unwrap_or(0.0) > 2.5
        {
            continue;
        }
        let Some(r) = line_of(&w.refs[..w.refs.len() - 1]) else {
            continue;
        };
        let i = walls.len();
        let (x0, x1) = r
            .iter()
            .fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p[0]), a.1.max(p[0])));
        let (y0, y1) = r
            .iter()
            .fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p[1]), a.1.max(p[1])));
        for gx in (x0 / 25.0).floor() as i64..=(x1 / 25.0).floor() as i64 {
            for gy in (y0 / 25.0).floor() as i64..=(y1 / 25.0).floor() as i64 {
                sgrid.entry((gx, gy)).or_default().push(i);
            }
        }
        walls.push(r);
    }
    let near_solid = |p: P2, r: f64| -> Option<usize> {
        let reach = (r / 25.0).ceil() as i64 + 1;
        let (cx, cy) = ((p[0] / 25.0).floor() as i64, (p[1] / 25.0).floor() as i64);
        for gx in cx - reach..=cx + reach {
            for gy in cy - reach..=cy + reach {
                for &i in sgrid.get(&(gx, gy)).map(|v| v.as_slice()).unwrap_or(&[]) {
                    let ring = &walls[i];
                    if inside(ring, p)
                        || (0..ring.len())
                            .any(|k| seg_d(p, ring[k], ring[(k + 1) % ring.len()]) < r)
                    {
                        return Some(i);
                    }
                }
            }
        }
        None
    };
    // Car park bays, kept off the roads through the car park and off buildings in it.
    let on_road = |p: P2| -> bool {
        let key = ((p[0] / 25.0).floor() as i64, (p[1] / 25.0).floor() as i64);
        cgrid
            .get(&key)
            .map(|v| v.as_slice())
            .unwrap_or(&[])
            .iter()
            .any(|&i| {
                let (a, b, half) = carriage[i];
                seg_d(p, a, b) < half + 0.3
            })
    };
    for ring in &lots {
        let mut lines = Mesh::default();
        let clear = |p: P2| !on_road(p) && near_solid(p, 0.3).is_none();
        // the aisles the map draws through the car park: bays line them
        let aisles = merge_straight(
            carriage
                .iter()
                .filter(|(a, b, _)| inside(ring, [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]))
                .copied()
                .collect(),
        );
        // too small or narrow for bays: none, with or without aisles
        let small = mesh::signed_area(ring).abs() < 150.0
            || min_rect(ring).is_none_or(|(_, _, _, wid)| wid < 7.5);
        let bays = if small {
            0
        } else if aisles.is_empty() {
            parking_bays(ring, 0.03, gz, &clear, &mut lines)
        } else {
            aisle_bays(ring, &aisles, 0.03, gz, &clear, &mut lines)
        };
        if bays > 0 {
            bins.get("parking_lines", "line_paint", [0.93, 0.93, 0.90], 0.8)
                .append(&lines);
            *f.counts.entry("car parks with bays painted").or_default() += 1;
        }
    }
    // a prop may lean a little into a wall's line (its footprint is a rough disc)
    let blocked = |p: P2, r: f64| near_solid(p, r * 0.6).is_some();
    let room = crate::props::Room::new(&blocked);
    // Pass 1: props, so the simple shapes of pass 2 can keep clear of them.
    // Barriers on a line (gates, boom barriers, blocks, turnstiles): the direction of the way
    // they sit on and how wide the opening is (a road's width, else a 3.5 m gateway).
    let on_line = |t: &Tags| {
        is(
            t,
            "barrier",
            &["gate", "swing_gate", "lift_gate", "block", "turnstile"],
        )
    };
    let mut line_dir: BTreeMap<i64, (P2, f64)> = BTreeMap::new();
    for w in &osm.ways {
        let road = w.tags.contains_key("highway");
        for k in 0..w.refs.len() {
            let id = w.refs[k];
            if line_dir.contains_key(&id) || !osm.nodes.get(&id).is_some_and(|n| on_line(&n.tags)) {
                continue;
            }
            let at = |j: usize| osm.nodes.get(&w.refs[j]).map(|n| proj.xy(n.lat, n.lon));
            let (Some(a), Some(b)) = (at(k.saturating_sub(1)), at((k + 1).min(w.refs.len() - 1)))
            else {
                continue;
            };
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let l = (dx * dx + dy * dy).sqrt();
            if l < 0.3 {
                continue;
            }
            let width = if road {
                width_of(&w.tags).clamp(2.0, 12.0)
            } else {
                num(&osm.nodes[&id].tags, "width")
                    .unwrap_or(3.5)
                    .clamp(1.0, 12.0)
            };
            // across a road, the barrier spans the road; on a fence or wall, it is in line
            let along = [dx / l, dy / l];
            let dir = if road { [-along[1], along[0]] } else { along };
            line_dir.insert(id, (dir, width));
        }
    }
    // power lines: lattice pylons on every tower, wires between them (power.rs)
    let (pylons, wires, _, pc) = crate::power::draw(osm, &xy, &in_clip, gz);
    if pc.pylons > 0 {
        bins.get("pylons", "pylon_steel", [0.56, 0.58, 0.59], 0.6)
            .append(&pylons);
        *f.counts.entry("power pylons").or_default() += pc.pylons;
    }
    if pc.spans > 0 {
        bins.get("power_wires", "wire", [0.12, 0.12, 0.13], 0.5)
            .append(&wires);
        *f.counts.entry("power line spans").or_default() += pc.spans;
    }
    // (spot, away from the road, tags, size, the opening a barrier spans)
    let mut simple: Vec<Simple> = Vec::new();
    let mut cafes: Vec<(P2, &Tags, String)> = Vec::new();
    // the carriageway nearest to a place: from it to the place, a unit vector
    let from_road = |p: P2, most: f64| -> Option<P2> {
        let (cx, cy) = ((p[0] / 25.0).floor() as i64, (p[1] / 25.0).floor() as i64);
        let mut best: Option<(f64, P2)> = None;
        for gx in cx - 1..=cx + 1 {
            for gy in cy - 1..=cy + 1 {
                for &i in cgrid.get(&(gx, gy)).map_or(&[][..], |v| v) {
                    let (a, b, half) = carriage[i];
                    let f = crate::build::nearest_on(a, b, p);
                    let d = (p[0] - f[0]).hypot(p[1] - f[1]);
                    if d > 0.2 && d - half < most && best.is_none_or(|x| d - half < x.0) {
                        best = Some((d - half, [(p[0] - f[0]) / d, (p[1] - f[1]) / d]));
                    }
                }
            }
        }
        best.map(|b| b.1)
    };
    // stops the map has twice
    let stops: Vec<(P2, &Tags, &String)> = points
        .iter()
        .filter(|(_, t, size, _)| {
            crate::busstop::is_stop(t) || size.is_none() && crate::busstop::is_shelter(t)
        })
        .map(|(p, t, _, id)| (*p, *t, id))
        .collect();
    let again: HashMap<String, crate::busstop::Again> = {
        let across = |a: P2, b: P2| {
            // on either side of a street between them
            let (na, nb) = (from_road(a, 15.0), from_road(b, 15.0));
            matches!((na, nb), (Some(x), Some(y)) if x[0] * y[0] + x[1] * y[1] < -0.3)
        };
        let all: Vec<(P2, &Tags)> = stops.iter().map(|s| (s.0, s.1)).collect();
        let found = crate::busstop::doubles(&all, &across);
        stops
            .iter()
            .zip(found)
            .filter_map(|(s, a)| Some((s.2.clone(), a?)))
            .collect()
    };
    // what is left of a stop whose shelter is in the map by itself: its sign, bench and bin
    let no_roof: HashMap<String, Tags> = stops
        .iter()
        .filter(|s| again.get(s.2) == Some(&crate::busstop::Again::Sign))
        .map(|(_, t, id)| {
            let mut t = (*t).clone();
            t.remove("shelter");
            ((*id).clone(), t)
        })
        .collect();
    let baskets: Vec<P2> = points
        .iter()
        .filter(|(_, t, _, _)| is(t, "amenity", &["waste_basket"]))
        .map(|x| x.0)
        .collect();
    // the ways that meet at each subway entrance
    let mut down: HashMap<i64, Vec<(&Tags, P2)>> = HashMap::new();
    for w in osm.ways.iter().filter(|w| w.tags.contains_key("highway")) {
        for (k, id) in w.refs.iter().enumerate() {
            if !(osm.nodes.get(id)).is_some_and(|n| is(&n.tags, "railway", &["subway_entrance"])) {
                continue;
            }
            for j in [k.checked_sub(1), Some(k + 1)].into_iter().flatten() {
                if let (Some(a), Some(b)) = (xy(id), w.refs.get(j).and_then(xy)) {
                    let l = (b[0] - a[0]).hypot(b[1] - a[1]);
                    if l > 0.1 {
                        let d = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
                        down.entry(*id).or_default().push((&w.tags, d));
                    }
                }
            }
        }
    }
    for (p0, t, size, osm_id) in points {
        // (minarets, bell towers, chimneys...: towers.rs, once the buildings stand)
        if !in_clip(p0) || is(t, "power", &["tower"]) || crate::towers::kind(t).is_some() {
            continue;
        }
        // a landmark the map already models in 3D (building parts) is not drawn again
        let landmark = is(t, "historic", &["monument", "memorial"])
            || is(t, "tourism", &["artwork"])
            || is(t, "amenity", &["fountain", "drinking_water"])
            || is(t, "man_made", &["tower"]);
        if landmark && !t.contains_key("building") && near_solid(p0, 0.0).is_some() {
            continue;
        }
        // (tables outside a cafe: in rows, once everything the map places stands)
        if guess_tables && size.is_none() && crate::terrace::seated(t) {
            cafes.push((p0, t, osm_id));
            continue;
        }
        let movable = size.is_none()
            && !is(t, "barrier", &["bollard"])
            && !on_line(t)
            && !t.contains_key("bridge");
        let indoor = is(t, "indoor", &["yes", "room", "area", "corridor"])
            || is(t, "location", &["indoor", "underground"])
            || t.get("level").is_some_and(|l| l.trim() != "0")
            || t.contains_key("entrance")
            || t.contains_key("building");
        let (p, away) = match (movable && !indoor).then(|| out_of_building(p0)).flatten() {
            // `away` points away from the road, i.e. back to the wall
            Some((q, n)) => (q, Some([-n[0], -n[1]])),
            None if movable => to_kerb(p0),
            None => (p0, None),
        };
        let node_id = osm_id
            .strip_prefix("node/")
            .and_then(|n| n.parse::<i64>().ok());
        let twice = again.get(&osm_id).copied();
        if twice == Some(crate::busstop::Again::Nothing) {
            continue;
        }
        let t = no_roof.get(&osm_id).unwrap_or(t);
        // stops and taxi stands beside a road face it; the way down to the subway runs as the
        // stairs in the map do
        let away = if is(t, "railway", &["subway_entrance"]) {
            node_id
                .and_then(|id| crate::busstop::way_down(down.get(&id)?))
                .or(away)
        } else if away.is_none()
            && (crate::busstop::is_stop(t)
                || crate::busstop::is_shelter(t)
                || is(t, "amenity", &["taxi"]))
        {
            from_road(p, 15.0)
        } else {
            away
        };
        // a Sculta-TR prop stands here instead of the simple shape
        if claim(crate::props::Spot {
            p,
            tags: t,
            size,
            away,
            osm: osm_id,
            room: Some(&room),
        }) {
            continue;
        }
        let span = node_id.and_then(|id| line_dir.get(&id).copied());
        simple.push((p, away, t, size, span));
    }
    if guess_tables || guess_stalls {
        use crate::terrace::ROOM;
        // what else the map has there: lamps, bins, trees and their like
        let mut kept: Vec<P2> = simple.iter().map(|s| s.0).collect();
        kept.extend(
            osm.nodes
                .values()
                .filter(|n| is(&n.tags, "natural", &["tree"]))
                .map(|n| proj.xy(n.lat, n.lon)),
        );
        let key = |p: P2| ((p[0] / 25.0).floor() as i64, (p[1] / 25.0).floor() as i64);
        let mut things: std::collections::HashMap<(i64, i64), Vec<P2>> = Default::default();
        for p in kept {
            things.entry(key(p)).or_default().push(p);
        }
        // streets people come along, those without cars too
        let mut streets: std::collections::HashMap<(i64, i64), Vec<(P2, P2)>> = Default::default();
        for w in &osm.ways {
            let t = &w.tags;
            if !t.contains_key("highway")
                || is(
                    t,
                    "highway",
                    &["service", "steps", "cycleway", "path", "corridor"],
                )
                || t.contains_key("tunnel")
            {
                continue;
            }
            for s in line_of(&w.refs).unwrap_or_default().windows(2) {
                let (a, b) = (key(s[0]), key(s[1]));
                for x in a.0.min(b.0)..=a.0.max(b.0) {
                    for y in a.1.min(b.1)..=a.1.max(b.1) {
                        streets.entry((x, y)).or_default().push((s[0], s[1]));
                    }
                }
            }
        }
        let around = |p: P2| {
            let (x, y) = key(p);
            (x - 1..=x + 1).flat_map(move |x| (y - 1..=y + 1).map(move |y| (x, y)))
        };
        let street_d = |p: P2| {
            around(p)
                .filter_map(|k| streets.get(&k))
                .flatten()
                .map(|(a, b)| seg_d(p, *a, *b))
                .fold(f64::MAX, f64::min)
        };
        let clear = |p: P2, room_for: f64| {
            in_clip(p)
                && road_d(p) > room_for - 0.1
                && near_solid(p, room_for - 0.1).is_none()
                && !room.crowded(p, room_for, 0.0)
                && !around(p)
                    .filter_map(|k| things.get(&k))
                    .flatten()
                    .any(|q| (p[0] - q[0]).hypot(p[1] - q[1]) < room_for + 0.2)
        };
        let model: Tags = [("amenity", "cafe"), ("outdoor_seating", "yes")]
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .into();
        let mut laid = 0;
        let mut lay = |p: P2, out: Option<P2>, osm: &str, r: f64| {
            let here = clear(p, r)
                && claim(crate::props::Spot {
                    p,
                    tags: &model,
                    size: None,
                    away: out.map(|n| [-n[0], -n[1]]),
                    osm: osm.to_string(),
                    room: Some(&room),
                });
            laid += here as usize;
            here
        };
        // the areas drawn for it
        let mut areas: Vec<P2> = Vec::new();
        for w in &osm.ways {
            if !guess_tables
                || !is(&w.tags, "leisure", &["outdoor_seating"])
                || w.refs.len() < 4
                || w.refs.first() != w.refs.last()
            {
                continue;
            }
            let Some(r) = line_of(&w.refs[..w.refs.len() - 1]) else {
                continue;
            };
            for p in crate::terrace::over(&r) {
                if lay(p, None, &format!("way/{}", w.id), ROOM) {
                    areas.push(p);
                }
            }
        }
        let mut none = 0;
        for (p, t, osm) in cafes {
            // seated on an area of its own already
            if areas
                .iter()
                .any(|q| (p[0] - q[0]).hypot(p[1] - q[1]) < 12.0)
            {
                continue;
            }
            // the wall nearest to it with a street before it
            let mut best: Option<(f64, P2, P2)> = None;
            // (its wall may be in the next cell; a building in several is looked at once)
            let near: std::collections::BTreeSet<usize> = around(p)
                .filter_map(|k| bgrid.get(&k))
                .flatten()
                .copied()
                .collect();
            for i in &near {
                let r = &bld[*i];
                if !inside(r, p)
                    && !(0..r.len()).any(|k| seg_d(p, r[k], r[(k + 1) % r.len()]) < 4.0)
                {
                    continue;
                }
                let turn = mesh::signed_area(r).signum();
                for k in 0..r.len() {
                    let (a, b) = (r[k], r[(k + 1) % r.len()]);
                    let l = (b[0] - a[0]).hypot(b[1] - a[1]);
                    if l < 2.5 {
                        continue;
                    }
                    let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
                    let n = [u[1] * turn, -u[0] * turn];
                    let s = ((p[0] - a[0]) * u[0] + (p[1] - a[1]) * u[1]).clamp(1.2, l - 1.2);
                    let foot = [a[0] + u[0] * s, a[1] + u[1] * s];
                    let d = (p[0] - foot[0]).hypot(p[1] - foot[1]);
                    let ahead = |x: f64| [foot[0] + n[0] * x, foot[1] + n[1] * x];
                    if best.is_none_or(|b| d < b.0)
                        && [1.0, 2.5]
                            .iter()
                            .all(|x| near_solid(ahead(*x), 0.1).is_none())
                        && street_d(ahead(3.0)) < 14.0
                    {
                        best = Some((d, foot, n));
                    }
                }
            }
            let (want, places, out) = {
                let n = crate::terrace::sets(t, crate::seed::key_xy(p[0], p[1]));
                match best {
                    Some((_, foot, out)) => (n, crate::terrace::before(foot, out), Some(out)),
                    // a stand on open ground: round it
                    None if near_solid(p, 0.1).is_none() => {
                        let mut v = crate::terrace::before([p[0], p[1] + 1.9], [0.0, -1.0]);
                        v.truncate(3);
                        (n, v, None)
                    }
                    None => {
                        none += 1;
                        continue;
                    }
                }
            };
            let mut n = 0;
            for q in places {
                if n < want && lay(q, out, &osm, ROOM) {
                    n += 1;
                }
            }
            // a narrow street: a set or two close against the wall
            if let (0, Some((_, foot, out))) = (n, best) {
                for q in crate::terrace::close(foot, out) {
                    n += (n < 2 && lay(q, Some(out), &osm, 0.75)) as usize;
                }
            }
            none += (n == 0) as usize;
        }
        if laid > 0 {
            f.counts.insert(crate::terrace::COUNT, laid);
        }
        // (with props switched off none are laid, for want of a model and not of room)
        if none > 0 && laid > 0 {
            f.counts.insert(crate::terrace::NONE, none);
        }
        if guess_stalls {
            // the markets: drawn areas (of one way or several), and points
            let mut markets: Vec<Vec<crate::market::Place>> = Vec::new();
            for w in &osm.ways {
                if w.refs.len() > 3
                    && w.refs.first() == w.refs.last()
                    && crate::market::open_air(&w.tags)
                {
                    let ring = line_of(&w.refs[..w.refs.len() - 1]);
                    markets.extend(ring.map(|r| crate::market::over(&r)));
                }
            }
            for r in &osm.relations {
                if !crate::market::open_air(&r.tags) {
                    continue;
                }
                let outer = r
                    .members
                    .iter()
                    .filter(|m| m.kind == "way" && m.role != "inner")
                    .filter_map(|m| way_refs.get(&m.id).map(|w| w.to_vec()))
                    .collect();
                for ids in crate::build::assemble_rings_pub(outer) {
                    let ring = line_of(&ids[..ids.len().saturating_sub(1)]);
                    markets.extend(
                        ring.filter(|r| r.len() > 2)
                            .map(|r| crate::market::over(&r)),
                    );
                }
            }
            for n in osm.nodes.values() {
                if !crate::market::open_air(&n.tags) {
                    continue;
                }
                let p = proj.xy(n.lat, n.lon);
                // along the street nearest to it
                let along = around(p)
                    .filter_map(|k| streets.get(&k))
                    .flatten()
                    .map(|(a, b)| (seg_d(p, *a, *b), *a, *b))
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    .map(|(_, a, b)| [b[0] - a[0], b[1] - a[1]])
                    .filter(|d| d[0].hypot(d[1]) > 0.1)
                    .map_or([1.0, 0.0], |d| {
                        let l = d[0].hypot(d[1]);
                        [d[0] / l, d[1] / l]
                    });
                markets.push(crate::market::round(p, along));
            }
            // paths through a market stay open
            let mut paths: std::collections::HashMap<(i64, i64), Vec<(P2, P2)>> =
                Default::default();
            for w in osm.ways.iter().filter(|w| {
                !markets.is_empty()
                    && w.tags.contains_key("highway")
                    && !is(&w.tags, "area", &["yes"])
                    && !w.tags.contains_key("tunnel")
            }) {
                for s in line_of(&w.refs).unwrap_or_default().windows(2) {
                    let (a, b) = (key(s[0]), key(s[1]));
                    for x in a.0.min(b.0)..=a.0.max(b.0) {
                        for y in a.1.min(b.1)..=a.1.max(b.1) {
                            paths.entry((x, y)).or_default().push((s[0], s[1]));
                        }
                    }
                }
            }
            let mut stalls = crate::market::Stalls::default();
            let mut n = 0;
            for places in markets {
                let all = places.len();
                let open: Vec<_> = places
                    .into_iter()
                    .filter(|(p, _)| {
                        let r = crate::market::ROOM;
                        clear(*p, r)
                            && near_solid(*p, crate::market::OFF_WALLS).is_none()
                            && around(*p)
                                .filter_map(|k| paths.get(&k))
                                .flatten()
                                .all(|(a, b)| seg_d(*p, *a, *b) > r + 1.0)
                    })
                    .collect();
                let open = crate::market::in_company(open);
                let mut stand: Vec<crate::market::Place> = crate::market::thin(open);
                // (two markets on one square)
                stand.retain(|(p, _)| !room.crowded(*p, crate::market::ROOM, 0.1));
                // built over but for a corner or two: a bazaar of shops
                if stand.len() < 3 || all > 60 && stand.len() * 12 < all.min(crate::market::MOST) {
                    continue;
                }
                for (p, out) in stand {
                    room.take(p, crate::market::ROOM);
                    stalls.add((p, out), gz(p[0], p[1]));
                    n += 1;
                }
            }
            if n > 0 {
                f.counts.insert(crate::market::COUNT, n);
                use crate::market::{CLOTH, WARES, WOOD};
                bins.get("market_stalls", WOOD.0, WOOD.1, 0.85)
                    .append(&stalls.wood);
                for (list, made) in [(WARES, stalls.wares), (CLOTH, stalls.cloth)] {
                    for ((name, colour), m) in list.into_iter().zip(made) {
                        if !m.indices.is_empty() {
                            bins.get(name, name, colour, 0.8).append(&m);
                        }
                    }
                }
            }
        }
    }
    // Pass 2: the simple shapes, except where a prop already stands.
    // (playground pieces drawn from the map, so their areas are not filled again)
    let mut drawn_play: Vec<P2> = Vec::new();
    for (p, away, t, size, span) in simple {
        if room.crowded(p, 0.4, 0.0) {
            continue;
        }
        let g = gz(p[0], p[1]);
        let yaw = num(t, "direction")
            .map(|d| (90.0 - d).to_radians())
            // facing the road: the object's back (+y side) away from the carriageway
            .or(away.map(|n| (-n[0]).atan2(n[1])))
            .unwrap_or(0.0);
        macro_rules! put {
            ($bin:expr, $mat:expr, $col:expr) => {
                bins.get($bin, $mat, $col, 0.7)
            };
        }
        let mut hit: Option<&'static str> = None;
        if is(t, "shop", &["kiosk"]) || is(t, "amenity", &["kiosk"]) {
            let s = size.map(|s| s.clamp(2.0, 5.0)).unwrap_or(2.6);
            cube(
                put!("kiosks", "kiosk_paint", C_KIOSK),
                p[0],
                p[1],
                g - 0.1,
                s,
                s * 0.8,
                2.6,
                yaw,
            );
            cube(
                put!("kiosks_glass", "kiosk_glass", C_GLASS),
                p[0],
                p[1],
                g + 1.0,
                s + 0.04,
                s * 0.8 + 0.04,
                1.0,
                yaw,
            );
            cube(
                put!("kiosks", "kiosk_paint", C_KIOSK),
                p[0],
                p[1],
                g + 2.5,
                s + 0.8,
                s * 0.8 + 0.8,
                0.15,
                yaw,
            );
            hit = Some("kiosks");
        } else if crate::busstop::is_stop(t) || crate::busstop::is_shelter(t) {
            let stop = crate::busstop::is_stop(t);
            let roofed = !stop || t.get("shelter").is_some_and(|v| v == "yes");
            // (its bin may be in the map by itself)
            let basket_near = baskets
                .iter()
                .any(|q| (p[0] - q[0]).hypot(p[1] - q[1]) < 7.0);
            let mut t = t.clone();
            if basket_near {
                t.remove("bin");
            }
            let m = crate::busstop::draw(&t, p, yaw, g, roofed, stop);
            for (name, material, colour, mesh) in [
                ("bus_shelters", "shelter_metal", C_METAL, m.metal),
                ("bus_shelters_glass", "shelter_glass", C_GLASS, m.glass),
                ("stop_benches", "bench_wood", C_WOOD, m.wood),
                ("signs_yellow", "sign_yellow", C_YELLOW, m.sign),
                ("sign_plates", "sign_white", [0.93, 0.93, 0.90], m.white),
                ("posters", "poster_paper", [0.62, 0.74, 0.78], m.poster),
            ] {
                if !mesh.indices.is_empty() {
                    put!(name, material, colour).append(&mesh);
                }
            }
            hit = Some(if roofed { "bus shelters" } else { "bus stops" });
        } else if is(t, "amenity", &["bench"]) {
            let m = put!("benches", "bench_wood", C_WOOD);
            cube(m, p[0], p[1], g + 0.42, 1.8, 0.45, 0.06, yaw);
            let (c, s) = (yaw.cos(), yaw.sin());
            cube(
                m,
                p[0] - 0.22 * s,
                p[1] + 0.22 * c,
                g + 0.5,
                1.8,
                0.05,
                0.45,
                yaw,
            );
            for dx in [-0.75, 0.75] {
                cube(
                    put!("street_furniture", "street_metal", C_METAL),
                    p[0] + dx * c,
                    p[1] + dx * s,
                    g,
                    0.06,
                    0.45,
                    0.42,
                    yaw,
                );
            }
            hit = Some("benches");
        } else if is(t, "highway", &["street_lamp"]) || is(t, "man_made", &["street_lamp"]) {
            let m = put!("street_furniture", "street_metal", C_METAL);
            cube(m, p[0], p[1], g, 0.14, 0.14, 6.5, 0.0);
            cube(m, p[0] + 0.5, p[1], g + 6.3, 1.1, 0.25, 0.15, 0.0);
            hit = Some("street lamps");
        } else if is(t, "highway", &["traffic_signals"]) || is(t, "crossing", &["traffic_signals"])
        {
            let m = put!("street_furniture", "street_metal", C_METAL);
            cube(m, p[0], p[1], g, 0.12, 0.12, 3.2, 0.0);
            cube(
                put!("traffic_lights", "sign_black", [0.12, 0.12, 0.12]),
                p[0],
                p[1],
                g + 2.6,
                0.3,
                0.25,
                0.9,
                0.0,
            );
            hit = Some("traffic lights");
        } else if is(t, "highway", &["stop", "give_way"])
            || t.contains_key("traffic_sign") && !t.contains_key("highway")
        {
            cube(
                put!("street_furniture", "street_metal", C_METAL),
                p[0],
                p[1],
                g,
                0.07,
                0.07,
                2.3,
                0.0,
            );
            cube(
                put!("signs_red", "sign_red", C_RED),
                p[0],
                p[1],
                g + 2.0,
                0.6,
                0.04,
                0.6,
                yaw,
            );
            hit = Some("signs");
        } else if is(t, "amenity", &["fountain"]) {
            let r = size.map(|s| s * 0.5).unwrap_or(2.5).clamp(1.0, 12.0);
            solid(
                put!("fountains", "fountain_stone", C_STONE),
                &ngon(p[0], p[1], r, 12),
                g - 0.1,
                g + 0.6,
            );
            solid(
                put!("ground_basin", "water", C_WATER),
                &ngon(p[0], p[1], r - 0.3, 12),
                g + 0.6,
                g + 0.62,
            );
            solid(
                put!("fountains", "fountain_stone", C_STONE),
                &ngon(p[0], p[1], 0.4, 8),
                g + 0.6,
                g + 1.6,
            );
            hit = Some("fountains");
        } else if is(t, "amenity", &["drinking_water"]) {
            cube(
                put!("fountains", "fountain_stone", C_STONE),
                p[0],
                p[1],
                g,
                0.5,
                0.5,
                1.0,
                yaw,
            );
            hit = Some("fountains");
        } else if is(t, "man_made", &["water_tap"]) {
            // a tap on a short post
            let m = put!("fountains", "fountain_stone", C_STONE);
            cube(m, p[0], p[1], g, 0.25, 0.25, 0.9, yaw);
            cube(m, p[0], p[1], g + 0.75, 0.1, 0.35, 0.08, yaw);
            hit = Some("water taps");
        } else if is(t, "leisure", &["picnic_table"]) {
            // a table with a bench along each long side
            let m = put!("benches", "bench_wood", C_WOOD);
            let (c, s) = (yaw.cos(), yaw.sin());
            let at = |o: f64| [p[0] - s * o, p[1] + c * o];
            cube(m, p[0], p[1], g + 0.7, 1.8, 0.8, 0.05, yaw);
            for o in [-0.3, 0.3] {
                let q = at(o);
                cube(m, q[0], q[1], g, 0.1, 0.1, 0.7, yaw);
            }
            for o in [-0.65, 0.65] {
                let q = at(o);
                cube(m, q[0], q[1], g + 0.42, 1.8, 0.3, 0.05, yaw);
                cube(m, q[0], q[1], g, 0.1, 0.1, 0.42, yaw);
            }
            hit = Some("picnic tables");
        } else if is(t, "amenity", &["charging_station"]) || is(t, "man_made", &["charge_point"]) {
            // a charging pillar with its screen
            cube(
                put!("street_furniture", "street_metal", C_METAL),
                p[0],
                p[1],
                g,
                0.45,
                0.3,
                1.5,
                yaw,
            );
            cube(
                put!("signs_green", "sign_green", [0.15, 0.55, 0.35]),
                p[0],
                p[1],
                g + 1.0,
                0.47,
                0.32,
                0.35,
                yaw,
            );
            hit = Some("charging points");
        } else if is(t, "amenity", &["ticket_validator"]) {
            let m = put!("street_furniture", "street_metal", C_METAL);
            cube(m, p[0], p[1], g, 0.08, 0.08, 1.0, yaw);
            cube(m, p[0], p[1], g + 1.0, 0.3, 0.2, 0.35, yaw);
            hit = Some("ticket validators");
        } else if is(t, "historic", &["memorial", "monument"]) || is(t, "tourism", &["artwork"]) {
            let s = size.map(|s| s * 0.6).unwrap_or(2.0).clamp(1.2, 8.0);
            let hgt = num(t, "height").unwrap_or(if is(t, "historic", &["monument"]) {
                6.0
            } else {
                3.5
            });
            cube(
                put!("monuments", "monument_stone", C_STONE),
                p[0],
                p[1],
                g - 0.1,
                s,
                s,
                hgt * 0.4 + 0.1,
                yaw,
            );
            cube(
                put!("monuments_bronze", "bronze", C_BRONZE),
                p[0],
                p[1],
                g + hgt * 0.4,
                s * 0.4,
                s * 0.4,
                hgt * 0.6,
                yaw,
            );
            hit = Some("monuments");
        } else if on_line(t) {
            // spans the opening it guards; with no way through the node, a 3.5 m one facing
            // its own direction
            let (dir, w) = span.unwrap_or(([yaw.cos(), yaw.sin()], 3.5));
            let at = |f: f64| [p[0] + dir[0] * f, p[1] + dir[1] * f];
            let ang = dir[1].atan2(dir[0]);
            let half = w / 2.0;
            if is(t, "barrier", &["lift_gate"]) {
                // a post at one side and a red-and-white arm across, at waist height
                let post = at(-half);
                cube(
                    put!("street_furniture", "street_metal", C_METAL),
                    post[0],
                    post[1],
                    g,
                    0.3,
                    0.3,
                    1.0,
                    ang,
                );
                let mid = at(0.0);
                cube(
                    put!("barrier_arms", "arm_paint", C_RED),
                    mid[0],
                    mid[1],
                    g + 0.85,
                    w,
                    0.08,
                    0.08,
                    ang,
                );
                hit = Some("boom barriers");
            } else if is(t, "barrier", &["block"]) {
                cube(
                    put!("barrier_blocks", "concrete", C_CONCRETE),
                    p[0],
                    p[1],
                    g,
                    1.2,
                    0.6,
                    0.6,
                    ang,
                );
                hit = Some("concrete blocks");
            } else if is(t, "barrier", &["turnstile"]) {
                let m = put!("street_furniture", "street_metal", C_METAL);
                cube(m, p[0], p[1], g, 0.3, 0.3, 1.0, ang);
                cube(m, p[0], p[1], g + 0.85, 0.9, 0.05, 0.05, ang + 0.6);
                hit = Some("turnstiles");
            } else {
                // a gateway: two posts 1.8 m high, the gate leaf standing open against one
                // of them, so the way stays visibly passable
                let m = put!("street_furniture", "street_metal", C_METAL);
                for f in [-half, half] {
                    let q = at(f);
                    cube(m, q[0], q[1], g, 0.15, 0.15, 1.8, ang);
                }
                let leaf = (w * 0.9).min(4.0);
                let hinge = at(-half);
                let open = [-dir[1], dir[0]];
                let c = [
                    hinge[0] + open[0] * leaf / 2.0,
                    hinge[1] + open[1] * leaf / 2.0,
                ];
                cube(
                    m,
                    c[0],
                    c[1],
                    g + 0.1,
                    leaf,
                    0.05,
                    1.5,
                    ang + std::f64::consts::FRAC_PI_2,
                );
                hit = Some("gates");
            }
        } else if is(t, "amenity", &["waste_disposal"]) {
            // a street garbage container
            cube(
                put!("containers", "container_paint", [0.20, 0.33, 0.24]),
                p[0],
                p[1],
                g,
                1.4,
                1.0,
                1.3,
                yaw,
            );
            hit = Some("bins");
        } else if is(t, "amenity", &["waste_basket", "recycling"]) {
            let (sx, h) = if is(t, "amenity", &["recycling"]) {
                (1.6, 1.5)
            } else {
                (0.45, 0.9)
            };
            cube(
                put!("street_furniture", "street_metal", C_METAL),
                p[0],
                p[1],
                g,
                sx,
                sx * 0.7,
                h,
                yaw,
            );
            hit = Some("bins");
        } else if is(t, "amenity", &["post_box"]) {
            cube(
                put!("signs_yellow", "sign_yellow", C_YELLOW),
                p[0],
                p[1],
                g,
                0.5,
                0.5,
                1.3,
                yaw,
            );
            hit = Some("post boxes");
        } else if is(
            t,
            "amenity",
            &["telephone", "vending_machine", "atm", "parcel_locker"],
        ) && !t.contains_key("building")
        {
            cube(
                put!("street_furniture", "street_metal", C_METAL),
                p[0],
                p[1],
                g,
                0.9,
                0.7,
                1.9,
                yaw,
            );
            hit = Some("booths and machines");
        } else if is(t, "amenity", &["clock"]) {
            let m = put!("street_furniture", "street_metal", C_METAL);
            cube(m, p[0], p[1], g, 0.15, 0.15, 3.5, 0.0);
            cube(m, p[0], p[1], g + 3.3, 0.7, 0.3, 0.7, yaw);
            hit = Some("clocks");
        } else if is(t, "advertising", &["column"]) {
            solid(
                put!("signs_pale", "sign_pale", [0.85, 0.8, 0.7]),
                &ngon(p[0], p[1], 0.6, 10),
                g,
                g + 3.0,
            );
            hit = Some("advertising");
        } else if is(t, "advertising", &["board", "billboard", "poster_box"]) {
            let m = put!("street_furniture", "street_metal", C_METAL);
            let big = is(t, "advertising", &["billboard"]);
            let (w, hh, z) = if big {
                (6.0, 3.0, 3.0)
            } else {
                (1.3, 1.9, 0.3)
            };
            cube(m, p[0], p[1], g, 0.2, 0.2, z, yaw);
            cube(
                put!("signs_pale", "sign_pale", [0.85, 0.8, 0.7]),
                p[0],
                p[1],
                g + z,
                w,
                0.25,
                hh,
                yaw,
            );
            hit = Some("advertising");
        } else if is(t, "emergency", &["fire_hydrant"]) {
            cube(
                put!("signs_red", "sign_red", C_RED),
                p[0],
                p[1],
                g,
                0.3,
                0.3,
                0.7,
                0.0,
            );
            hit = Some("hydrants");
        } else if is(t, "barrier", &["bollard"]) {
            cube(
                put!("street_furniture", "street_metal", C_METAL),
                p[0],
                p[1],
                g,
                0.2,
                0.2,
                0.9,
                0.0,
            );
            hit = Some("bollards");
        } else if is(t, "man_made", &["flagpole"]) {
            let h = num(t, "height").unwrap_or(10.0);
            cube(
                put!("street_furniture", "street_metal", C_METAL),
                p[0],
                p[1],
                g,
                0.15,
                0.15,
                h,
                0.0,
            );
            cube(
                put!("signs_red", "sign_red", C_RED),
                p[0] + 0.8,
                p[1],
                g + h - 1.1,
                1.5,
                0.03,
                1.0,
                0.0,
            );
            hit = Some("flagpoles");
        } else if is(t, "man_made", &["mast", "tower", "communications_tower"])
            && !t.contains_key("building")
        {
            let h = num(t, "height").unwrap_or(25.0).min(150.0);
            let m = put!("masts", "mast_steel", C_METAL);
            solid(m, &ngon(p[0], p[1], 1.2, 4), g, g + h * 0.5);
            solid(m, &ngon(p[0], p[1], 0.6, 4), g + h * 0.5, g + h);
            hit = Some("masts and towers");
        } else if is(t, "man_made", &["silo", "storage_tank"]) && !t.contains_key("building") {
            // a cylinder as wide as the outline (or diameter=*), as tall as height=* (else a
            // silo 18 m, a tank 10 m), with a low cone on top
            let silo = is(t, "man_made", &["silo"]);
            let r = num(t, "diameter")
                .map(|d| d / 2.0)
                .or(size.map(|s| s / std::f64::consts::PI.sqrt()))
                .unwrap_or(if silo { 3.5 } else { 6.0 })
                .clamp(1.0, 40.0);
            let h = num(t, "height")
                .unwrap_or(if silo { 18.0 } else { 10.0 })
                .clamp(2.0, 80.0);
            let m = put!("silos_tanks", "tank_metal", [0.74, 0.75, 0.74]);
            solid(m, &ngon(p[0], p[1], r, 24), g, g + h);
            // the cone: rings shrinking to a point, 0.25 of the radius high
            let rise = r * 0.25;
            let n = 24;
            let top = [p[0] as f32, p[1] as f32, (g + h + rise) as f32];
            let ring = ngon(p[0], p[1], r, n);
            for i in 0..n {
                let (a, b) = (ring[i], ring[(i + 1) % n]);
                m.tri(
                    [a[0] as f32, a[1] as f32, (g + h) as f32],
                    [b[0] as f32, b[1] as f32, (g + h) as f32],
                    top,
                );
            }
            hit = Some("silos and tanks");
        } else if is(t, "man_made", &["water_tower"]) && !t.contains_key("building") {
            let h = num(t, "height").unwrap_or(20.0);
            let m = put!("water_towers", "tower_concrete", C_CONCRETE);
            solid(m, &ngon(p[0], p[1], 1.5, 10), g, g + h * 0.7);
            solid(m, &ngon(p[0], p[1], 4.0, 12), g + h * 0.7, g + h);
            hit = Some("masts and towers");
        } else if is(t, "power", &["pole"]) || is(t, "man_made", &["utility_pole"]) {
            cube(
                put!("poles", "pole_wood", C_WOOD),
                p[0],
                p[1],
                g,
                0.25,
                0.25,
                9.0,
                0.0,
            );
            hit = Some("poles");
        } else if is(t, "man_made", &["street_cabinet"])
            || is(t, "power", &["transformer"]) && !t.contains_key("building")
        {
            cube(
                put!("cabinets", "cabinet_metal", [0.6, 0.62, 0.6]),
                p[0],
                p[1],
                g,
                1.0,
                0.5,
                1.3,
                yaw,
            );
            hit = Some("cabinets");
        } else if is(t, "leisure", &["playground"]) && size.is_none()
            || t.get("playground")
                .and_then(|v| crate::play::Kind::from_tag(v))
                .is_some()
        {
            // a piece of equipment where the map puts one (a playground mapped as a point:
            // a swing set)
            let kind = t
                .get("playground")
                .and_then(|v| crate::play::Kind::from_tag(v))
                .unwrap_or(crate::play::Kind::Swing);
            let mut pl = crate::play::Play::default();
            crate::play::piece(&mut pl, kind, p, g, yaw);
            put!("play_frames", "play_red", [0.80, 0.20, 0.15]).append(&pl.frame);
            put!("play_panels", "play_yellow", [0.95, 0.78, 0.15]).append(&pl.panel);
            put!("play_slides", "play_blue", [0.20, 0.45, 0.80]).append(&pl.slide);
            drawn_play.push(p);
            hit = Some("playground equipment");
        }
        if let Some(k) = hit {
            let k = match t.get("source").map(|s| s.as_str()) {
                Some("street_photos") => photo_label(k),
                Some("lit_street") => "street lamps (along lit streets)",
                _ => k,
            };
            *f.counts.entry(k).or_default() += 1;
        }
    }

    // Playground areas with no equipment drawn inside from the map (after the point pass,
    // so a mapped piece that was skipped for want of room does not leave the area bare):
    // a few pieces (play.rs)
    for w in &osm.ways {
        if !is(&w.tags, "leisure", &["playground"])
            || w.refs.len() < 4
            || w.refs.first() != w.refs.last()
        {
            continue;
        }
        let Some(ring) = line_of(&w.refs[..w.refs.len() - 1]) else {
            continue;
        };
        // only whole playgrounds in the area, and only where no mapped piece was drawn
        if !ring.iter().all(|p| in_clip(*p)) || drawn_play.iter().any(|p| inside(&ring, *p)) {
            continue;
        }
        let mut pl = crate::play::Play::default();
        let n = crate::play::fill(&ring, gz, &mut pl);
        if n > 0 {
            bins.get("play_frames", "play_red", [0.80, 0.20, 0.15], 0.6)
                .append(&pl.frame);
            bins.get("play_panels", "play_yellow", [0.95, 0.78, 0.15], 0.6)
                .append(&pl.panel);
            bins.get("play_slides", "play_blue", [0.20, 0.45, 0.80], 0.6)
                .append(&pl.slide);
            *f.counts.entry("playground equipment").or_default() += n;
        }
    }

    for name in bins.order.clone() {
        if let Some((mat, col, rough, mesh)) = bins.m.remove(name) {
            if !mesh.indices.is_empty() {
                f.layers.push(Layer {
                    name,
                    material: mat,
                    color: col,
                    roughness: rough,
                    mesh,
                });
            }
        }
    }
    f
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_headstone_faces_outwards() {
        let mut m = Mesh::default();
        headstone(&mut m, [0.0, 0.0], 0.0, 0.8, 0.0);
        // front looks along +x, back along -x, top up
        assert_eq!(m.normals.len(), 12);
        assert!(m.normals[0][0] > 0.99);
        assert!(m.normals[4][0] < -0.99);
        assert!(m.normals[8][2] > 0.99);
    }

    #[test]
    fn rows_run_along_the_long_side_inside_the_plot() {
        // a 100 x 30 m plot, turned 30 degrees
        let (c, s) = (30f64.to_radians().cos(), 30f64.to_radians().sin());
        let rot = |x: f64, y: f64| [x * c - y * s, x * s + y * c];
        let ring = vec![
            rot(0.0, 0.0),
            rot(100.0, 0.0),
            rot(100.0, 30.0),
            rot(0.0, 30.0),
        ];
        let rows = rows_in(&ring, 5.5);
        assert_eq!(rows.len(), 5);
        for (a, b) in &rows {
            // along the 100 m side, half a spacing in from each end
            assert!(((b[0] - a[0]).hypot(b[1] - a[1]) - 94.5).abs() < 1e-6);
            let d = [(b[0] - a[0]) / 94.5, (b[1] - a[1]) / 94.5];
            assert!(
                (d[0] * c + d[1] * s).abs() > 0.999,
                "parallel to the long side"
            );
            for p in [a, b] {
                assert!(inside(&ring, *p));
            }
        }
        // an L-shaped plot: a row crossing the notch is split in two
        let l = vec![
            [0.0, 0.0],
            [100.0, 0.0],
            [100.0, 40.0],
            [60.0, 40.0],
            [60.0, 20.0],
            [40.0, 20.0],
            [40.0, 40.0],
            [0.0, 40.0],
        ];
        let rows = rows_in(&l, 5.0);
        // every row above the notch (y 20-40) is two pieces, x 2.5-37.5 and 62.5-97.5, and
        // nothing is drawn over the notch itself
        let upper: Vec<(f64, f64)> = rows
            .iter()
            .filter(|(a, _)| a[1] > 20.0)
            .map(|(a, b)| (a[0].min(b[0]), a[0].max(b[0])))
            .collect();
        assert_eq!(upper.len(), 8, "{rows:?}");
        for (x0, x1) in &upper {
            let left = (x0 - 2.5).abs() < 1e-6 && (x1 - 37.5).abs() < 1e-6;
            let right = (x0 - 62.5).abs() < 1e-6 && (x1 - 97.5).abs() < 1e-6;
            assert!(left || right, "{x0}..{x1}");
        }
    }

    #[test]
    fn car_park_bays_with_and_without_aisles() {
        let flat = |_: f64, _: f64| 0.0;
        let all = |_: P2| true;
        // a 40 x 17 m lot with no aisle mapped: a pair of rows round a 6 m aisle
        let lot = vec![[0.0, 0.0], [40.0, 0.0], [40.0, 17.0], [0.0, 17.0]];
        let mut m = Mesh::default();
        let n = parking_bays(&lot, 0.03, &flat, &all, &mut m);
        assert_eq!(n, 2 * 15, "two rows of 15 bays");
        for p in &m.positions {
            assert!(
                p[0] >= 0.4 && p[0] <= 39.6 && p[1] >= 0.4 && p[1] <= 16.6,
                "{p:?}"
            );
        }
        // a mapped 6 m aisle along the middle of a 19 m wide lot: bays on both sides of it,
        // off the aisle
        let lot19 = vec![[0.0, 0.0], [40.0, 0.0], [40.0, 19.0], [0.0, 19.0]];
        let aisle = [([0.0, 9.5], [40.0, 9.5], 3.0)];
        let mut m = Mesh::default();
        let n = aisle_bays(&lot19, &aisle, 0.03, &flat, &all, &mut m);
        assert!(n >= 2 * 14, "{n}");
        for p in &m.positions {
            let d = (p[1] - 9.5).abs();
            assert!(d >= 3.3, "a line on the aisle: {p:?}");
        }
        // two aisles 12 m apart (edges 8 m apart): room for one 5 m row between them, not
        // two crossing ones. The first aisle's row there ends at y = 4 + 2.4 + 5 = 11.4; the
        // second's would end at 16 - 2.4 - 5 = 8.6, and must not be drawn
        let lot2 = vec![[0.0, 0.0], [40.0, 0.0], [40.0, 20.0], [0.0, 20.0]];
        let two = [
            ([0.0, 4.0], [40.0, 4.0], 2.0),
            ([0.0, 16.0], [40.0, 16.0], 2.0),
        ];
        let mut m = Mesh::default();
        aisle_bays(&lot2, &two, 0.03, &flat, &all, &mut m);
        let near = |y: f32| {
            m.positions
                .iter()
                .filter(|p| (p[1] - y).abs() < 0.15)
                .count()
        };
        assert!(near(11.4) > 0, "the first aisle's row is there");
        assert_eq!(near(8.6), 0, "the second aisle's facing row is not");
        // an aisle mapped with a node every 4 m is still one aisle
        let pieces: Vec<(P2, P2, f64)> = (0..10)
            .map(|i| ([i as f64 * 4.0, 9.5], [(i + 1) as f64 * 4.0, 9.5], 3.0))
            .collect();
        let merged = merge_straight(pieces);
        assert_eq!(merged.len(), 1);
        let mut m = Mesh::default();
        assert!(aisle_bays(&lot19, &merged, 0.03, &flat, &all, &mut m) >= 2 * 14);
        // a long kiosk across the first row: no bay line runs through it
        let kiosk = vec![[5.0, 3.0], [35.0, 3.0], [35.0, 4.5], [5.0, 4.5]];
        let off_kiosk = |p: P2| !inside(&kiosk, p);
        let mut m = Mesh::default();
        parking_bays(&lot, 0.03, &flat, &off_kiosk, &mut m);
        for t in m.indices.chunks(3) {
            let c = t.iter().fold([0.0f64; 2], |a, &i| {
                let p = m.positions[i as usize];
                [a[0] + p[0] as f64 / 3.0, a[1] + p[1] as f64 / 3.0]
            });
            assert!(!inside(&kiosk, c), "paint on the kiosk at {c:?}");
        }
        // too small: none
        let tiny = vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        assert_eq!(
            parking_bays(&tiny, 0.0, &flat, &all, &mut Mesh::default()),
            0
        );
    }

    #[test]
    fn a_pavilion_with_storeys_is_a_house() {
        let t = |p: &[(&str, &str)]| -> Tags {
            p.iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect()
        };
        assert!(open_shelter(&t(&[("building", "pavilion")])));
        assert!(open_shelter(&t(&[
            ("building", "pavilion"),
            ("building:levels", "1")
        ])));
        assert!(!open_shelter(&t(&[
            ("building", "pavilion"),
            ("building:levels", "3")
        ])));
        assert!(!open_shelter(&t(&[
            ("building", "pavilion"),
            ("tourism", "museum")
        ])));
    }

    #[test]
    fn a_wall_stops_at_a_great_gate() {
        let gate = vec![[4.0, 0.0], [8.0, 0.0], [8.0, 3.0], [4.0, 3.0]];
        let l = vec![[0.0, 0.0], [12.0, 0.0], [12.0, 5.0]];
        let parts = clear_of(l.clone(), &[gate]);
        assert_eq!(parts.len(), 2);
        assert!(parts[0].len() == 2 && (4.0..4.3).contains(&parts[0][1][0]));
        assert!(parts[1].len() == 3 && (7.7..8.1).contains(&parts[1][0][0]));
        assert_eq!(clear_of(l.clone(), &[]), vec![l]);
    }

    #[test]
    fn gates_cut_openings_in_lines() {
        // a 20 m line with a 3.5 m gate at its middle point
        let l = vec![[0.0, 0.0], [10.0, 0.0], [20.0, 0.0]];
        let parts = with_gaps(&l, &[(1, 1.75)]);
        assert_eq!(parts.len(), 2);
        assert!((parts[0].last().unwrap()[0] - 8.25).abs() < 1e-9);
        assert!((parts[1][0][0] - 11.75).abs() < 1e-9);
        assert_eq!(parts[1].last().unwrap()[0], 20.0);
        // a gate at the end: one piece, shortened
        let parts = with_gaps(&l, &[(2, 1.0)]);
        assert_eq!(parts.len(), 1);
        assert!((parts[0].last().unwrap()[0] - 19.0).abs() < 1e-9);
        // no gates: the line as it is
        assert_eq!(with_gaps(&l, &[]), vec![l.clone()]);
    }

    #[test]
    fn a_pool_has_a_raised_rim_and_its_water_inside_it() {
        let flat = |_: f64, _: f64| 0.0;
        let r = vec![[0.0, 0.0], [10.0, 0.0], [10.0, 5.0], [0.0, 5.0]];
        let (mut rim, mut water) = (Mesh::default(), Mesh::default());
        assert!(pool(&r, &flat, &mut rim, &mut water));
        let (lo, hi) = rim.bounds().unwrap();
        assert!((hi[2] - 0.25).abs() < 1e-4 && lo[2].abs() < 1e-4);
        for p in &water.positions {
            assert!((p[2] - 0.03).abs() < 1e-4);
            assert!(
                p[0] >= 0.39 && p[0] <= 9.61 && p[1] >= 0.39 && p[1] <= 4.61,
                "{p:?}"
            );
        }
        // the water faces up
        assert!(water.normals.iter().all(|n| n[2] > 0.99));
        // too small for a rim
        let tiny = vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        assert!(!pool(&tiny, &flat, &mut rim, &mut water));
    }

    #[test]
    fn pitch_surfaces_have_their_own_layers() {
        assert_eq!(sport_surface(Some("clay")).0, "ground_sport_clay");
        assert_eq!(sport_surface(Some("asphalt")).0, "ground_sport_hard");
        assert_eq!(sport_surface(Some("paving_stones")).0, "ground_sport_hard");
        assert_eq!(sport_surface(Some("hard")).0, "ground_sport_acrylic");
        assert_eq!(sport_surface(Some("tartan")).2, [0.66, 0.31, 0.24]);
        assert_eq!(sport_surface(Some("grass")).0, "ground_sport");
        assert_eq!(sport_surface(None).0, "ground_sport");
        // every layer is a ground_sport one (ruin overgrowth and tests rely on the prefix)
        for v in ["clay", "asphalt", "tartan", "acrylic", "sand", "grass"] {
            assert!(sport_surface(Some(v)).0.starts_with("ground_sport"));
        }
    }

    #[test]
    fn basketball_and_tennis_courts_get_lines_and_kit() {
        let flat = |_: f64, _: f64| 0.0;
        // a 30 x 17 m basketball area: a full 28 x 15 court fits
        let bb = vec![[-15.0, -8.5], [15.0, -8.5], [15.0, 8.5], [-15.0, 8.5]];
        let (mut lines, mut kit) = (Mesh::default(), Mesh::default());
        assert!(basketball_markings(&bb, 0.035, &flat, &mut lines, &mut kit));
        for p in &lines.positions {
            assert!(p[0].abs() <= 14.05 && p[1].abs() <= 7.55, "{p:?}");
        }
        let top = kit.bounds().unwrap().1[2];
        assert!((top - 3.95).abs() < 0.02, "backboard top {top}");
        // a 36 x 18 m tennis area: a full doubles court and a net of about a metre
        let tn = vec![[-18.0, -9.0], [18.0, -9.0], [18.0, 9.0], [-18.0, 9.0]];
        let (mut lines, mut kit) = (Mesh::default(), Mesh::default());
        assert!(tennis_markings(&tn, 0.035, &flat, &mut lines, &mut kit));
        for p in &lines.positions {
            assert!(p[0].abs() <= 11.91 && p[1].abs() <= 5.51, "{p:?}");
        }
        let (lo, hi) = kit.bounds().unwrap();
        assert!((hi[2] - 1.07).abs() < 0.01 && lo[2].abs() < 0.01);
        assert!((hi[1] - lo[1] - (10.97 + 2.0 * 0.914 + 0.08)).abs() < 0.05);
        // a square is neither
        let sq = vec![[0.0, 0.0], [20.0, 0.0], [20.0, 20.0], [0.0, 20.0]];
        assert!(!basketball_markings(&sq, 0.0, &flat, &mut lines, &mut kit));
        assert!(!tennis_markings(&sq, 0.0, &flat, &mut lines, &mut kit));
    }

    #[test]
    fn several_sports_on_one_pitch() {
        let t = |v: &str| -> Tags { [("sport".to_string(), v.to_string())].into_iter().collect() };
        assert!(has_sport(&t("soccer"), &["soccer"]));
        assert!(has_sport(&t("futsal; soccer"), &["soccer"]));
        assert!(!has_sport(&t("soccer_x"), &["soccer"]));
        assert!(!has_sport(&Tags::new(), &["soccer"]));
    }

    #[test]
    fn a_football_pitch_gets_its_lines_and_goals() {
        // a 105 x 68 m pitch, long side along x, centred on the origin, flat ground
        let r = vec![[-52.5, -34.0], [52.5, -34.0], [52.5, 34.0], [-52.5, 34.0]];
        let flat = |_: f64, _: f64| 0.0;
        let (mut lines, mut goals) = (Mesh::default(), Mesh::default());
        assert!(football_markings(&r, 0.035, &flat, &mut lines, &mut goals));
        // every line lies on the pitch, 2 cm above its cover
        for p in &lines.positions {
            assert!(p[0].abs() <= 52.1 && p[1].abs() <= 33.6, "{p:?}");
            assert!((p[2] - 0.055).abs() < 1e-4);
        }
        // the penalty arcs stay outside the penalty areas (goal lines at +-52, boxes 16.5 deep)
        for p in &lines.positions {
            let (x, y) = (p[0] as f64, p[1] as f64);
            for spot in [-41.0, 41.0] {
                let d = ((x - spot).powi(2) + y * y).sqrt();
                if (d - 9.15).abs() < 0.2 && y.abs() < 9.0 {
                    assert!(x.abs() <= 52.0 - 16.5 + 0.1, "arc inside the box: {p:?}");
                }
            }
        }
        // two goals 7.32 m wide, 2.44 m high, on the goal lines
        let (lo, hi) = goals.bounds().unwrap();
        assert!((hi[2] - 2.44).abs() < 0.01 && lo[2].abs() < 0.01);
        assert!((hi[1] - lo[1] - 7.44).abs() < 0.05);
        assert!((hi[0] - 52.0).abs() < 0.1);
        // a long thin strip, or a square, is not a football pitch
        let strip = vec![[0.0, 0.0], [100.0, 0.0], [100.0, 10.0], [0.0, 10.0]];
        assert!(!football_markings(
            &strip, 0.0, &flat, &mut lines, &mut goals
        ));
    }

    #[test]
    fn holes_are_left_out_of_an_area() {
        let sq = |x: f64, y: f64, r: f64| {
            vec![
                [x - r, y - r],
                [x + r, y - r],
                [x + r, y + r],
                [x - r, y + r],
            ]
        };
        for flip in [false, true] {
            let mut outer = sq(0.0, 0.0, 50.0);
            if flip {
                outer.reverse();
            }
            // two in a row to the right, one beside, one that lies outside
            let holes = vec![
                sq(-20.0, 0.0, 5.0),
                sq(20.0, 1.0, 5.0),
                sq(0.0, 30.0, 4.0),
                sq(90.0, 0.0, 5.0),
            ];
            let ring = cut_holes(outer, holes);
            let area = mesh::signed_area(&ring).abs();
            assert!(
                (area - (10_000.0 - 100.0 - 100.0 - 64.0)).abs() < 1e-6,
                "{area}"
            );
            for (p, want) in [
                ([-20.0, 0.5], false),
                ([20.0, 0.5], false),
                ([0.0, 30.5], false),
                ([0.0, 0.5], true),
                ([40.0, -40.0], true),
                ([60.0, 0.5], false),
            ] {
                assert_eq!(inside(&ring, p), want, "{p:?}");
            }
            // an island that fills the whole area leaves no water
            let all = cut_holes(sq(0.0, 0.0, 50.0), vec![sq(0.0, 0.0, 50.0)]);
            assert!(mesh::signed_area(&all).abs() < 1e-6);
            // and the drawn triangles cover just that
            let flat: Vec<f64> = ring.iter().flatten().copied().collect();
            let t = earcutr::earcut(&flat, &[], 2).unwrap();
            let drawn: f64 = t
                .chunks(3)
                .map(|t| mesh::signed_area(&[ring[t[0]], ring[t[1]], ring[t[2]]]).abs())
                .sum();
            assert!((drawn - area).abs() < 1e-6, "{drawn}");
        }
    }

    #[test]
    fn clip_polygon_to_square() {
        let r = vec![[-10.0, -10.0], [10.0, -10.0], [10.0, 10.0], [-10.0, 10.0]];
        let c = clip_poly(&r, [0.0, 0.0, 20.0, 20.0]);
        assert!((mesh::signed_area(&c) - 100.0).abs() < 1e-6);
    }

    #[test]
    fn footbridge_kiosk_and_park() {
        let xml = r#"<osm>
<node id="1" lat="39.9200" lon="32.8500"/><node id="2" lat="39.9200" lon="32.8510"/>
<node id="3" lat="39.9205" lon="32.8505"/><node id="4" lat="39.9195" lon="32.8505"/>
<node id="5" lat="39.9202" lon="32.8502"><tag k="shop" v="kiosk"/></node>
<node id="6" lat="39.9201" lon="32.8506"/><node id="7" lat="39.9201" lon="32.8509"/>
<node id="8" lat="39.9204" lon="32.8509"/><node id="9" lat="39.9204" lon="32.8506"/>
<node id="10" lat="39.9190" lon="32.8500"/><node id="11" lat="39.9190" lon="32.8503"/>
<node id="12" lat="39.9192" lon="32.8503"/><node id="13" lat="39.9192" lon="32.8500"/>
<way id="100"><nd ref="1"/><nd ref="2"/><tag k="highway" v="primary"/></way>
<way id="101"><nd ref="3"/><nd ref="4"/><tag k="highway" v="footway"/><tag k="bridge" v="yes"/><tag k="layer" v="1"/></way>
<way id="102"><nd ref="6"/><nd ref="7"/><nd ref="8"/><nd ref="9"/><nd ref="6"/><tag k="leisure" v="park"/></way>
<way id="103"><nd ref="10"/><nd ref="11"/><nd ref="12"/><nd ref="13"/><nd ref="10"/><tag k="building" v="yes"/></way>
</osm>"#;
        let (scene, st) = crate::build_from_osm(xml, &Default::default()).unwrap();
        for k in ["footbridges", "bridge stairs", "kiosks", "parks and grass"] {
            assert!(st.features.contains_key(k), "{k}: {:?}", st.features);
        }
        let names: Vec<&str> = scene.parts.iter().map(|p| p.name.as_str()).collect();
        for n in [
            "bridges",
            "bridge_railings",
            "stairs",
            "kiosks",
            "ground_green",
        ] {
            assert!(names.contains(&n), "{n}: {names:?}");
        }
        // the deck stands about five metres up
        let b = scene
            .parts
            .iter()
            .find(|p| p.name == "bridges")
            .unwrap()
            .mesh
            .bounds()
            .unwrap();
        assert!(b.1[2] > 4.5, "{b:?}");
    }

    #[test]
    fn a_thing_mapped_inside_a_building_stands_in_front_of_it() {
        // a road running east and a building north of it; a phone box mapped in its middle
        let xml = r#"<osm>
<node id="1" lat="39.9200" lon="32.8495"/><node id="2" lat="39.9200" lon="32.8515"/>
<way id="100"><nd ref="1"/><nd ref="2"/><tag k="highway" v="residential"/></way>
<node id="11" lat="39.9202" lon="32.8502"/><node id="12" lat="39.9202" lon="32.8505"/>
<node id="13" lat="39.9204" lon="32.8505"/><node id="14" lat="39.9204" lon="32.8502"/>
<way id="200"><nd ref="11"/><nd ref="12"/><nd ref="13"/><nd ref="14"/><nd ref="11"/><tag k="building" v="yes"/></way>
<node id="20" lat="39.9203" lon="32.85035"><tag k="amenity" v="telephone"/></node>
</osm>"#;
        let (scene, st) = crate::build_from_osm(xml, &Default::default()).unwrap();
        let k = 111_195.0;
        let wall_y = (39.9202 - st.centre[0]) * k;
        let road_y = (39.9200 - st.centre[0]) * k;
        let b = scene
            .parts
            .iter()
            .find(|p| p.name == "street_furniture")
            .unwrap()
            .mesh
            .bounds()
            .unwrap();
        // out in front: between the street-facing (south) wall and the road
        assert!(
            (b.1[1] as f64) < wall_y && (b.0[1] as f64) > road_y + 2.0,
            "{b:?}, wall {wall_y}"
        );
    }

    #[test]
    fn a_stop_beside_the_road_turns_its_back_from_it() {
        // a road running east, a stop with a shelter 8 m north of it and one 8 m south
        for side in [1.0, -1.0] {
            let lat = 39.92 + side * 8.0 / 111_195.0;
            let xml = format!(
                r#"<osm><node id="1" lat="39.9200" lon="32.8500"/><node id="2" lat="39.9200" lon="32.8510"/>
<node id="3" lat="{lat}" lon="32.8505"><tag k="highway" v="bus_stop"/><tag k="bin" v="yes"/><tag k="shelter" v="yes"/><tag k="name" v="Durak"/></node>
<way id="100"><nd ref="1"/><nd ref="2"/><tag k="highway" v="residential"/></way></osm>"#
            );
            let (scene, _) = crate::build_from_osm(&xml, &Default::default()).unwrap();
            let y = |name: &str| {
                let part = scene.parts.iter().find(|p| p.name == name).unwrap();
                let (lo, hi) = part.mesh.bounds().unwrap();
                ((lo[1] + hi[1]) / 2.0) as f64
            };
            // the glass behind, the name and the sign towards the road
            assert!(side * (y("bus_shelters_glass") - y("sign_plates")) > 0.4);
        }
    }

    #[test]
    fn a_bin_has_one_colour() {
        // the first to ask for a bin gives it its colour: a second colour under the same name
        // would be lost (post boxes and stop signs were as black as the traffic lights)
        let mut seen: HashMap<String, String> = HashMap::new();
        let source: String = include_str!("features.rs").split_whitespace().collect();
        for call in source.split("put!(\"").skip(1) {
            let Some((name, rest)) = call.split_once("\",") else {
                continue;
            };
            let end = if let Some(k) = rest.find(",[") {
                rest[k..].find(']').map(|e| k + e)
            } else {
                None
            };
            let first = rest.find(')').unwrap_or(rest.len());
            let look = &rest[..end.map_or(first, |e| e.min(first))];
            let look = look.trim_end_matches([',', ']']);
            if let Some(old) = seen.insert(name.to_string(), look.to_string()) {
                assert_eq!(old, look, "bin {name}");
            }
        }
        assert!(seen.len() > 20, "{}", seen.len());
    }

    #[test]
    fn bus_stop_on_the_road_line_goes_to_the_kerb() {
        // a primary road (11 m wide) running east, with the bus stop mapped on its centre line
        let xml = r#"<osm>
<node id="1" lat="39.9200" lon="32.8500"/><node id="3" lat="39.9200" lon="32.8505"><tag k="highway" v="bus_stop"/><tag k="shelter" v="yes"/></node>
<node id="2" lat="39.9200" lon="32.8510"/>
<node id="4" lat="39.92003" lon="32.8502"><tag k="amenity" v="bench"/></node>
<way id="100"><nd ref="1"/><nd ref="3"/><nd ref="2"/><tag k="highway" v="primary"/></way>
</osm>"#;
        let (scene, st) = crate::build_from_osm(xml, &Default::default()).unwrap();
        let k = 111_195.0;
        let road_y = (39.9200 - st.centre[0]) * k;
        for name in ["bus_shelters", "benches"] {
            let b = scene
                .parts
                .iter()
                .find(|p| p.name == name)
                .unwrap()
                .mesh
                .bounds()
                .unwrap();
            let near = (b.0[1] as f64 - road_y)
                .abs()
                .min((b.1[1] as f64 - road_y).abs());
            let crosses = (b.0[1] as f64) < road_y && (b.1[1] as f64) > road_y;
            assert!(
                !crosses && near > 5.5,
                "{name} at {b:?}, road at y {road_y}"
            );
        }
        // driving east, the right-hand kerb is the south side
        let b = scene
            .parts
            .iter()
            .find(|p| p.name == "bus_shelters")
            .unwrap()
            .mesh
            .bounds()
            .unwrap();
        assert!((b.1[1] as f64) < road_y, "{b:?}");
    }

    #[test]
    fn photo_objects_and_lit_streets() {
        assert!(tags_for_detection("object--street-light").is_some());
        assert!(tags_for_detection("object--sign--store").is_none());
        assert!(tags_for_detection("object--traffic-light--general-upright-back").is_none());
        let xml = r#"<osm>
<node id="1" lat="39.9200" lon="32.8500"/><node id="2" lat="39.9200" lon="32.8520"/>
<node id="3" lat="39.9201" lon="32.8505"><tag k="highway" v="street_lamp"/></node>
<node id="10" lat="39.9190" lon="32.8500"/><node id="11" lat="39.9190" lon="32.8503"/>
<node id="12" lat="39.9192" lon="32.8503"/><node id="13" lat="39.9192" lon="32.8500"/>
<way id="100"><nd ref="1"/><nd ref="2"/><tag k="highway" v="primary"/><tag k="lit" v="yes"/></way>
<way id="103"><nd ref="10"/><nd ref="11"/><nd ref="12"/><nd ref="13"/><nd ref="10"/><tag k="building" v="yes"/></way>
</osm>"#;
        // one bench seen in photos; one lamp seen right next to the mapped one (a duplicate)
        let o = crate::build::BuildOptions {
            street_objects: vec![
                (
                    [39.92005, 32.8510],
                    tags_for_detection("object--bench").unwrap(),
                ),
                (
                    [39.92010, 32.85051],
                    tags_for_detection("object--street-light").unwrap(),
                ),
            ],
            ..Default::default()
        };
        let (_, st) = crate::build_from_osm(xml, &o).unwrap();
        assert_eq!(
            st.features.get("benches (seen in street photos)"),
            Some(&1),
            "{:?}",
            st.features
        );
        assert!(!st
            .features
            .contains_key("street lamps (seen in street photos)"));
        assert!(
            st.features
                .get("street lamps (along lit streets)")
                .copied()
                .unwrap_or(0)
                >= 3,
            "{:?}",
            st.features
        );
    }

    #[test]
    fn a_road_on_a_bridge_leaves_rows_and_headstones() {
        // a field and a cemetery side by side, a road crossing both; on the ground it clears
        // its strip, on a bridge it does not
        let body = |bridge: &str| {
            format!(
                r#"<node id="1" lat="39.9200" lon="32.8500"/><node id="2" lat="39.9200" lon="32.8510"/>
<node id="3" lat="39.9205" lon="32.8510"/><node id="4" lat="39.9205" lon="32.8500"/>
<node id="5" lat="39.9210" lon="32.8510"/><node id="6" lat="39.9210" lon="32.8500"/>
<way id="10"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="4"/><nd ref="1"/><tag k="landuse" v="farmland"/></way>
<way id="11"><nd ref="4"/><nd ref="3"/><nd ref="5"/><nd ref="6"/><nd ref="4"/><tag k="landuse" v="cemetery"/></way>
<node id="7" lat="39.9195" lon="32.8505"/><node id="8" lat="39.9215" lon="32.8505"/>
<way id="12"><nd ref="7"/><nd ref="8"/><tag k="highway" v="residential"/>{bridge}</way>"#
            )
        };
        let count = |b: &str| {
            let xml = format!("<osm>{}</osm>", body(b));
            let (_, st) = crate::build_from_osm(&xml, &Default::default()).unwrap();
            let n = |k: &str| st.features.get(k).copied().unwrap_or(0);
            (n("headstones"), n("rows on farmed land"))
        };
        let (stones_ground, rows_ground) = count("");
        let (stones_bridge, rows_bridge) =
            count(r#"<tag k="bridge" v="yes"/><tag k="layer" v="1"/>"#);
        assert!(
            stones_bridge > stones_ground,
            "{stones_ground} {stones_bridge}"
        );
        // on the ground every row is cut in two
        assert!(rows_ground > rows_bridge, "{rows_ground} {rows_bridge}");
    }

    #[test]
    fn a_row_stops_where_a_road_crosses_it() {
        // a 100 m row east, a road 8 m wide crossing it north at 40 m
        let road = ([40.0, -50.0], [40.0, 50.0], 4.0);
        let pieces = off_paths([0.0, 0.0], [100.0, 0.0], &[&road], 0.5);
        assert_eq!(pieces.len(), 2, "{pieces:?}");
        assert!(
            pieces[0].1[0] <= 35.5 + 1e-9 && pieces[0].1[0] > 34.0,
            "{pieces:?}"
        );
        assert!(
            pieces[1].0[0] >= 44.5 - 1e-9 && pieces[1].0[0] < 46.0,
            "{pieces:?}"
        );
        assert_eq!(pieces[1].1, [100.0, 0.0]);
        // no road: the row whole
        assert_eq!(
            off_paths([0.0, 0.0], [100.0, 0.0], &[], 0.5),
            vec![([0.0, 0.0], [100.0, 0.0])]
        );
    }

    #[test]
    fn picnic_tables_taps_chargers_and_validators_are_drawn() {
        let xml = r#"<osm>
<node id="1" lat="39.92000" lon="32.85000"><tag k="leisure" v="picnic_table"/></node>
<node id="2" lat="39.92010" lon="32.85000"><tag k="man_made" v="water_tap"/></node>
<node id="3" lat="39.92020" lon="32.85000"><tag k="amenity" v="charging_station"/></node>
<node id="4" lat="39.92030" lon="32.85000"><tag k="man_made" v="charge_point"/></node>
<node id="5" lat="39.92040" lon="32.85000"><tag k="amenity" v="ticket_validator"/></node>
</osm>"#;
        let (_, st) = crate::build_from_osm(xml, &Default::default()).unwrap();
        for (k, n) in [
            ("picnic tables", 1),
            ("water taps", 1),
            ("charging points", 2),
            ("ticket validators", 1),
        ] {
            assert_eq!(st.features.get(k), Some(&n), "{k}: {:?}", st.features);
        }
    }

    #[test]
    fn a_picnic_shelter_is_a_roof_on_posts_not_a_house() {
        // a 6 x 4 m picnic shelter mapped as a building
        let xml = r#"<osm><node id="1" lat="39.92" lon="32.85"/><node id="2" lat="39.92" lon="32.85007"/>
<node id="3" lat="39.920036" lon="32.85007"/><node id="4" lat="39.920036" lon="32.85"/>
<way id="10"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="4"/><nd ref="1"/><tag k="building" v="yes"/><tag k="amenity" v="shelter"/><tag k="shelter_type" v="picnic_shelter"/></way></osm>"#;
        let (scene, st) = crate::build_from_osm(xml, &Default::default()).unwrap();
        assert_eq!(st.buildings, 0, "not a building");
        assert_eq!(st.features.get("open shelters (roof on posts)"), Some(&1));
        assert!(
            !st.features.contains_key("bus shelters"),
            "{:?}",
            st.features
        );
        let part = scene
            .parts
            .iter()
            .find(|p| p.name == "shelters")
            .expect("shelter part");
        // a gabled roof: eaves 2.8 m up, the ridge 1 m higher (a quarter of its 4 m width),
        // posts down to the ground
        let zs: Vec<f32> = part.mesh.positions.iter().map(|p| p[2]).collect();
        let top = zs.iter().cloned().fold(f32::MIN, f32::max);
        assert!((top - 3.8).abs() < 0.05, "{top}");
        assert!(zs.iter().any(|z| (z - 2.8).abs() < 0.01));
        assert!(zs.iter().any(|z| *z < 0.05));
        // the same without a building tag: drawn once, the same way
        let bare = xml.replace(r#"<tag k="building" v="yes"/>"#, "");
        let (_, st) = crate::build_from_osm(&bare, &Default::default()).unwrap();
        assert_eq!(st.features.get("open shelters (roof on posts)"), Some(&1));
        assert!(
            !st.features.contains_key("bus shelters"),
            "{:?}",
            st.features
        );
        // a gazebo mapped as a multipolygon (tags on the relation) stays a building, drawn once
        // (a known limit: the roof on posts is drawn from ways only)
        let mp = r#"<osm><node id="1" lat="39.92" lon="32.85"/><node id="2" lat="39.92" lon="32.85007"/>
<node id="3" lat="39.920036" lon="32.85007"/><node id="4" lat="39.920036" lon="32.85"/>
<way id="10"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="4"/><nd ref="1"/></way>
<relation id="20"><member type="way" ref="10" role="outer"/><tag k="type" v="multipolygon"/><tag k="building" v="gazebo"/></relation></osm>"#;
        let (_, st) = crate::build_from_osm(mp, &Default::default()).unwrap();
        assert_eq!(st.buildings, 1);
        assert!(!st.features.contains_key("open shelters (roof on posts)"));
        // a shelter way that is also the outline of a building relation: the relation draws it,
        // once
        let both = mp.replace(r#"<nd ref="1"/></way>"#, r#"<nd ref="1"/><tag k="amenity" v="shelter"/><tag k="shelter_type" v="picnic_shelter"/></way>"#);
        let (_, st) = crate::build_from_osm(&both, &Default::default()).unwrap();
        assert_eq!(st.buildings, 1);
        assert!(
            !st.features.contains_key("open shelters (roof on posts)"),
            "{:?}",
            st.features
        );
        // a tiny one (1.5 x 1.5 m) is still drawn
        let tiny = xml
            .replace(r#"lon="32.85007""#, r#"lon="32.850018""#)
            .replace(r#"lat="39.920036""#, r#"lat="39.9200135""#);
        let (_, st) = crate::build_from_osm(&tiny, &Default::default()).unwrap();
        assert_eq!(st.features.get("open shelters (roof on posts)"), Some(&1));
        // a lean-to keeps its walls: still a building
        let lean = xml.replace("picnic_shelter", "lean_to");
        let (_, st) = crate::build_from_osm(&lean, &Default::default()).unwrap();
        assert_eq!(st.buildings, 1);
    }

    #[test]
    fn playgrounds_get_equipment_unless_mapped() {
        // two 20 m playgrounds; the first has a slide mapped inside it
        let area = |id: u32, lon: f64| {
            let n = [
                (0.0, 0.0),
                (0.0, 0.00024),
                (0.00018, 0.00024),
                (0.00018, 0.0),
            ];
            let mut x = String::new();
            for (k, (a, b)) in n.iter().enumerate() {
                x += &format!(
                    r#"<node id="{}" lat="{}" lon="{}"/>"#,
                    id * 10 + k as u32,
                    39.92 + a,
                    lon + b
                );
            }
            let r: String = (0..5)
                .map(|k| format!(r#"<nd ref="{}"/>"#, id * 10 + (k % 4) as u32))
                .collect();
            x + &format!(r#"<way id="{id}">{r}<tag k="leisure" v="playground"/></way>"#)
        };
        let slide =
            r#"<node id="1" lat="39.92009" lon="32.85012"><tag k="playground" v="slide"/></node>"#;
        let count = |body: &str| {
            let xml = format!("<osm>{body}</osm>");
            let (_, st) = crate::build_from_osm(&xml, &Default::default()).unwrap();
            st.features
                .get("playground equipment")
                .copied()
                .unwrap_or(0)
        };
        // the mapped slide alone: the area around it is left as mapped
        assert_eq!(count(&(area(5, 32.85) + slide)), 1);
        // the second, bare playground is filled
        let both = count(&(area(5, 32.85) + slide + &area(6, 32.851)));
        assert!((2..=7).contains(&both), "{both}");
        // a playground mapped as a point, of a kind not drawn (a sandpit): a swing set
        let point = r#"<node id="2" lat="39.9195" lon="32.8495"><tag k="leisure" v="playground"/><tag k="playground" v="sandpit"/></node>"#;
        assert_eq!(count(&(area(5, 32.85) + slide + point)), 2);
        // a bare playground point inside the second area: drawn once, the area left alone
        let inner = r#"<node id="3" lat="39.92009" lon="32.85112"><tag k="leisure" v="playground"/></node>"#;
        assert_eq!(
            count(&(area(5, 32.85) + slide + &area(6, 32.851) + inner)),
            2
        );
        // a mapped slide with no room (a fountain stands on the spot) is not drawn: the
        // area gets the inferred pieces instead of staying bare
        let fountain =
            r#"<node id="4" lat="39.92009" lon="32.85012"><tag k="amenity" v="fountain"/></node>"#;
        let o = crate::BuildOptions {
            props: Some(std::sync::Arc::new(crate::props::tests::offline())),
            ..Default::default()
        };
        let xml = format!("<osm>{}{slide}{fountain}</osm>", area(5, 32.85));
        let (_, st) = crate::build_from_osm(&xml, &o).unwrap();
        let n = st
            .features
            .get("playground equipment")
            .copied()
            .unwrap_or(0);
        assert!(n >= 2, "{n} {:?}", st.features);
    }

    #[test]
    fn stairs_go_down() {
        let m = stairs(&[[0.0, 0.0], [10.0, 0.0]], 2.0, 5.0, &|_, _| 0.0);
        let (lo, hi) = m.bounds().unwrap();
        assert!(hi[2] > 4.8 && lo[2] < 0.0, "{lo:?} {hi:?}");
    }
}
