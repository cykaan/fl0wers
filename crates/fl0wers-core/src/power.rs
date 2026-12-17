//! High-voltage power lines: lattice pylons and the wires between them.
//!
//! Every `power=tower` node is drawn as a steel lattice pylon: four legs leaning in towards
//! the top, X bracing on each face, cross-arms, and a peak for the earth wire. Along a
//! `power=line` the pylon turns square to the line (half way between its two spans) and the
//! wires hang between neighbouring towers with a sag of about 3% of the span.
//!
//! Sizes come from the map where it gives them (`height` on the tower; `voltage`,
//! `circuits` and `cables` on the line) and from the voltage otherwise: about 40 m for
//! 220 kV and up, 30 m for 110-154 kV, 22 m below. One circuit (three wires) unless the line
//! says more.

use crate::mesh::Mesh;
use crate::osm::{OsmData, Tags};
use std::collections::{BTreeMap, BTreeSet};

type P2 = [f64; 2];
type P3 = [f64; 3];

/// What was drawn: pylons, wire spans.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Counts {
    pub pylons: usize,
    pub spans: usize,
}

fn num(t: &Tags, k: &str) -> Option<f64> {
    t.get(k)?
        .split(';')
        .next()?
        .trim()
        .trim_end_matches('m')
        .trim()
        .parse()
        .ok()
}

/// A four-sided beam of width `w` from `a` to `b` (sides only; ends are hidden in joints).
pub fn beam(m: &mut Mesh, a: P3, b: P3, w: f64) {
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if l < 1e-6 {
        return;
    }
    let d = [d[0] / l, d[1] / l, d[2] / l];
    // a side direction not parallel to the beam
    let r = if d[2].abs() < 0.9 {
        [0.0, 0.0, 1.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let cross = |p: P3, q: P3| {
        [
            p[1] * q[2] - p[2] * q[1],
            p[2] * q[0] - p[0] * q[2],
            p[0] * q[1] - p[1] * q[0],
        ]
    };
    let u = cross(d, r);
    let ul = (u[0] * u[0] + u[1] * u[1] + u[2] * u[2]).sqrt();
    let u = [
        u[0] / ul * w / 2.0,
        u[1] / ul * w / 2.0,
        u[2] / ul * w / 2.0,
    ];
    let v = cross(d, u);
    let v = [v[0], v[1], v[2]];
    let at = |o: P3, s: f64, t: f64| {
        [
            (o[0] + u[0] * s + v[0] * t) as f32,
            (o[1] + u[1] * s + v[1] * t) as f32,
            (o[2] + u[2] * s + v[2] * t) as f32,
        ]
    };
    let ring = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)];
    for k in 0..4 {
        let (s0, t0) = ring[k];
        let (s1, t1) = ring[(k + 1) % 4];
        // wound so the face looks outwards
        m.quad(at(a, s0, t0), at(a, s1, t1), at(b, s1, t1), at(b, s0, t0));
    }
}

/// A pylon's shape in its own frame: x along the line, y across it, z up from its foot.
struct Pylon {
    h: f64,
    /// half the leg spread at the foot and at the top of the body
    foot: f64,
    top: f64,
    /// cross-arm heights and half-length across the line
    arms: [f64; 3],
    reach: f64,
    circuits: usize,
}

impl Pylon {
    fn new(h: f64, circuits: usize) -> Pylon {
        Pylon {
            h,
            foot: (h * 0.1).clamp(1.5, 5.0),
            top: 0.8,
            arms: [0.68 * h, 0.79 * h, 0.9 * h],
            reach: (h * 0.17).clamp(2.5, 8.0),
            circuits: circuits.clamp(1, 2),
        }
    }

    /// Where the wires hang (below the arm tips, on 1 m insulators), in the pylon's frame.
    fn attach(&self) -> Vec<P3> {
        let ins = 1.2;
        if self.circuits == 2 {
            [-1.0, 1.0]
                .iter()
                .flat_map(|s| {
                    self.arms
                        .iter()
                        .map(move |z| [0.0, s * self.reach, z - ins])
                })
                .collect()
        } else {
            // one circuit: a wire each side on the lower arm, one on the middle arm
            vec![
                [0.0, -self.reach, self.arms[0] - ins],
                [0.0, self.reach, self.arms[0] - ins],
                [0.0, -self.reach * 0.8, self.arms[1] - ins],
            ]
        }
    }

    fn draw(&self, m: &mut Mesh, at: &dyn Fn(P3) -> P3) {
        let body = 0.9 * self.h;
        // half spread at height z (the legs lean in in a straight line)
        let spread = |z: f64| self.foot + (self.top - self.foot) * (z / body).min(1.0);
        let corner = |cx: f64, cy: f64, z: f64| at([cx * spread(z), cy * spread(z), z]);
        let corners = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)];
        for &(cx, cy) in &corners {
            beam(m, corner(cx, cy, 0.0), corner(cx, cy, body), 0.3);
        }
        // X bracing on each face, in panels getting shorter towards the top
        let levels = [0.0, 0.22, 0.42, 0.58, 0.72, 0.84, 1.0].map(|f| f * body);
        for k in 0..4 {
            let (a, b) = (corners[k], corners[(k + 1) % 4]);
            for w in levels.windows(2) {
                beam(m, corner(a.0, a.1, w[0]), corner(b.0, b.1, w[1]), 0.12);
                beam(m, corner(b.0, b.1, w[0]), corner(a.0, a.1, w[1]), 0.12);
            }
        }
        // cross-arms (both sides for two circuits; one circuit has one long lower arm and a
        // shorter middle one) and the earth-wire peak
        for (i, &z) in self.arms.iter().enumerate() {
            let (l, r) = match (self.circuits, i) {
                (2, _) => (self.reach, self.reach),
                (_, 0) => (self.reach, self.reach),
                (_, 1) => (self.reach * 0.8, 0.0),
                _ => continue,
            };
            beam(m, at([0.0, -l, z]), at([0.0, r.max(self.top), z]), 0.25);
            // a brace from each arm tip down to the body
            for (s, len) in [(-1.0, l), (1.0, r)] {
                if len > self.top {
                    beam(
                        m,
                        at([0.0, s * len, z]),
                        at([0.0, s * self.top, z - 2.0]),
                        0.12,
                    );
                }
            }
        }
        beam(m, at([0.0, 0.0, body]), at([0.0, 0.0, self.h]), 0.25);
    }
}

/// Pylons for every `power=tower` node in the area and wires along every `power=line`
/// between towers that are both in it. `xy` projects a node, `inside` says whether a point
/// is in the area, `gz` is the ground. Returns (pylons, wires, the tower nodes drawn,
/// counts).
pub fn draw(
    osm: &OsmData,
    xy: &dyn Fn(&i64) -> Option<P2>,
    inside: &dyn Fn(P2) -> bool,
    gz: &dyn Fn(f64, f64) -> f64,
) -> (Mesh, Mesh, BTreeSet<i64>, Counts) {
    let is_tower = |id: &i64| {
        osm.nodes
            .get(id)
            .is_some_and(|n| n.tags.get("power").map(String::as_str) == Some("tower"))
    };
    // for each tower: its heading (radians, along the line), its pylon
    let mut towers: BTreeMap<i64, (f64, f64, usize)> = BTreeMap::new();
    let lines: Vec<_> = osm
        .ways
        .iter()
        .filter(|w| w.tags.get("power").map(String::as_str) == Some("line"))
        .collect();
    let height_for = |line: Option<&Tags>, node: &i64| -> f64 {
        let tagged = osm.nodes.get(node).and_then(|n| num(&n.tags, "height"));
        let kv = line.and_then(|t| num(t, "voltage")).unwrap_or(154_000.0) / 1000.0;
        tagged
            .unwrap_or(if kv >= 220.0 {
                40.0
            } else if kv >= 100.0 {
                30.0
            } else {
                22.0
            })
            .clamp(10.0, 90.0)
    };
    let circuits_of = |t: &Tags| {
        num(t, "circuits")
            .map(|c| c as usize)
            .or_else(|| num(t, "cables").map(|c| (c as usize / 3).max(1)))
            .unwrap_or(1)
            .clamp(1, 2)
    };
    for w in &lines {
        let circuits = circuits_of(&w.tags);
        for (k, id) in w.refs.iter().enumerate() {
            if !is_tower(id) {
                continue;
            }
            // a tower carrying several lines: arms for the most circuits among them
            if let Some(t) = towers.get_mut(id) {
                t.2 = t.2.max(circuits);
                continue;
            }
            let Some(p) = xy(id) else { continue };
            let prev = (k > 0).then(|| xy(&w.refs[k - 1])).flatten();
            let next = w.refs.get(k + 1).and_then(xy);
            // square to the line: half way between the two spans
            let dir = |a: P2, b: P2| {
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let l = dx.hypot(dy).max(1e-9);
                [dx / l, dy / l]
            };
            let d = match (prev, next) {
                (Some(a), Some(b)) => {
                    let (u, v) = (dir(a, p), dir(p, b));
                    [u[0] + v[0], u[1] + v[1]]
                }
                (Some(a), None) => dir(a, p),
                (None, Some(b)) => dir(p, b),
                _ => [1.0, 0.0],
            };
            towers.insert(
                *id,
                (d[1].atan2(d[0]), height_for(Some(&w.tags), id), circuits),
            );
        }
    }
    // towers on no line: drawn too, facing east
    for (id, n) in &osm.nodes {
        if n.tags.get("power").map(String::as_str) == Some("tower") && !towers.contains_key(id) {
            towers.insert(*id, (0.0, height_for(None, id), 1));
        }
    }
    let frame = |p: P2, yaw: f64| {
        let (c, s) = (yaw.cos(), yaw.sin());
        let g = gz(p[0], p[1]);
        move |q: P3| {
            [
                p[0] + q[0] * c - q[1] * s,
                p[1] + q[0] * s + q[1] * c,
                g + q[2],
            ]
        }
    };
    let (mut pylons, mut wires) = (Mesh::default(), Mesh::default());
    let mut drawn = BTreeSet::new();
    let mut counts = Counts::default();
    for (id, &(yaw, h, circuits)) in &towers {
        let Some(p) = xy(id) else { continue };
        if !inside(p) {
            continue;
        }
        let f = frame(p, yaw);
        Pylon::new(h, circuits).draw(&mut pylons, &f);
        drawn.insert(*id);
        counts.pylons += 1;
    }
    // wires between neighbouring towers along each line, both drawn
    for w in &lines {
        // a span is drawn with its own line's wires at both ends, so they pair side for side
        let circuits = circuits_of(&w.tags);
        for pair in w.refs.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            if !(drawn.contains(a) && drawn.contains(b)) {
                continue;
            }
            let (Some(pa), Some(pb)) = (xy(a), xy(b)) else {
                continue;
            };
            let (ya, ha, _) = towers[a];
            let (yb, hb, _) = towers[b];
            let (fa, fb) = (frame(pa, ya), frame(pb, yb));
            let (aa, ab) = (
                Pylon::new(ha, circuits).attach(),
                Pylon::new(hb, circuits).attach(),
            );
            let span = (pb[0] - pa[0]).hypot(pb[1] - pa[1]);
            let sag = (0.03 * span).clamp(0.3, 15.0);
            // the same wire at both ends (same circuits, so the same place in the list)
            for (qa, qb) in aa.iter().zip(&ab) {
                let qb = *qb;
                let (s, e) = (fa(*qa), fb(qb));
                // never closer than 6 m to the ground at mid-span (real lines keep their
                // clearance; a long span on short towers sags less here than 3%)
                let m = [(s[0] + e[0]) / 2.0, (s[1] + e[1]) / 2.0];
                let room = (s[2] + e[2]) / 2.0 - (gz(m[0], m[1]) + 6.0);
                let sag = sag.min(room.max(0.0));
                let n = 10;
                let pts: Vec<P3> = (0..=n)
                    .map(|i| {
                        let t = i as f64 / n as f64;
                        [
                            s[0] + (e[0] - s[0]) * t,
                            s[1] + (e[1] - s[1]) * t,
                            s[2] + (e[2] - s[2]) * t - 4.0 * sag * t * (1.0 - t),
                        ]
                    })
                    .collect();
                for seg in pts.windows(2) {
                    beam(&mut wires, seg[0], seg[1], 0.08);
                }
            }
            counts.spans += 1;
        }
    }
    (pylons, wires, drawn, counts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_spans_keep_their_clearance() {
        // two short (22 m, under 100 kV) towers 800 m apart: 3% would sag 15 m, below the
        // lowest wire's height
        let mut osm = OsmData::default();
        for (id, lon) in [(1, 38.30), (2, 38.30915)] {
            osm.nodes.insert(
                id,
                crate::osm::Node {
                    lat: 38.35,
                    lon,
                    tags: [("power".to_string(), "tower".to_string())]
                        .into_iter()
                        .collect(),
                },
            );
        }
        osm.ways.push(crate::osm::Way {
            id: 10,
            refs: vec![1, 2],
            tags: [("power", "line"), ("voltage", "34500")]
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        });
        let proj = crate::build::Projection::new(38.35, 38.3045);
        let xy = |id: &i64| osm.nodes.get(id).map(|n| proj.xy(n.lat, n.lon));
        let (_, wires, _, _) = draw(&osm, &xy, &|_| true, &|_, _| 0.0);
        let low = wires
            .positions
            .iter()
            .map(|p| p[2])
            .fold(f32::MAX, f32::min);
        assert!(low > 5.5, "lowest wire {low} m");
    }

    #[test]
    fn a_span_pairs_its_wires_side_for_side_whatever_the_towers_carry() {
        // tower 2 carries a one-circuit line and a two-circuit line; the two-circuit span
        // from 2 to 3 must keep each wire on its own side (no wire crossing the line)
        let mut osm = OsmData::default();
        let tower = |lat: f64, lon: f64| crate::osm::Node {
            lat,
            lon,
            tags: [("power".to_string(), "tower".to_string())]
                .into_iter()
                .collect(),
        };
        osm.nodes.insert(1, tower(38.35, 38.300));
        osm.nodes.insert(2, tower(38.35, 38.302));
        osm.nodes.insert(3, tower(38.35, 38.304));
        let line = |id: i64, refs: Vec<i64>, c: &str| crate::osm::Way {
            id,
            refs,
            tags: [("power", "line"), ("circuits", c)]
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        };
        osm.ways.push(line(10, vec![1, 2], "1"));
        osm.ways.push(line(11, vec![2, 3], "2"));
        let proj = crate::build::Projection::new(38.35, 38.302);
        let xy = |id: &i64| osm.nodes.get(id).map(|n| proj.xy(n.lat, n.lon));
        let (_, wires, _, c) = draw(&osm, &xy, &|_| true, &|_, _| 0.0);
        assert_eq!(c.spans, 2);
        // along the east span every wire stays on one side of the line (y of one sign)
        let (x2, x3) = (xy(&2).unwrap()[0], xy(&3).unwrap()[0]);
        let mut sides = std::collections::BTreeSet::new();
        for q in wires.positions.chunks(4) {
            let (x, y) = (q[0][0] as f64, q[0][1] as f64);
            if x > x2 + 5.0 && x < x3 - 5.0 {
                sides.insert((y > 0.0) as u8);
                assert!(y.abs() > 2.0, "a wire crossing the line at {y}");
            }
        }
        assert_eq!(sides.len(), 2, "wires on both sides");
    }

    #[test]
    fn a_beam_has_four_outward_sides() {
        let mut m = Mesh::default();
        beam(&mut m, [0.0, 0.0, 0.0], [0.0, 0.0, 10.0], 0.4);
        assert_eq!(m.indices.len(), 4 * 6);
        // each side faces away from the beam's axis
        for (q, n) in m.positions.chunks(4).zip(m.normals.chunks(4)) {
            let c = [
                q.iter().map(|p| p[0]).sum::<f32>() / 4.0,
                q.iter().map(|p| p[1]).sum::<f32>() / 4.0,
            ];
            assert!(c[0] * n[0][0] + c[1] * n[0][1] > 0.0);
        }
    }

    #[test]
    fn one_circuit_has_three_wires_two_have_six() {
        assert_eq!(Pylon::new(30.0, 1).attach().len(), 3);
        assert_eq!(Pylon::new(30.0, 2).attach().len(), 6);
        // all hang below the top, above the ground
        for q in Pylon::new(30.0, 2).attach() {
            assert!(q[2] > 15.0 && q[2] < 30.0);
        }
    }
}
