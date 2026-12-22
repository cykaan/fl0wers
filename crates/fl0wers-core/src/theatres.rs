// SPDX-License-Identifier: MIT OR Apache-2.0
//! Open-air theatres: Aspendos, Side, Hierapolis, and the small amphitheatres of parks. Türkiye
//! has some two hundred on the map, most as a plain outline that is no building.
//!
//! The outline is the map's. Seating steps up from the stage, which is at the outline's one
//! long straight side; an outline without one has its seats all round. How high the back row
//! is, where no `height` says so, follows from the depth of the seating.

use crate::mesh::Mesh;
use crate::osm::Tags;

type P2 = [f64; 2];

pub const COUNT: &str = "open-air theatres";
/// The name and colour of the seats.
pub const LOOK: (&str, [f32; 3]) = ("theatre_seats", [0.76, 0.71, 0.61]);

/// The rise of a row for its depth.
const RISE: f64 = 0.42;

/// Whether these tags are an open-air theatre with rising seats.
pub fn is_theatre(t: &Tags) -> bool {
    let get = |k: &str| t.get(k).map(String::as_str);
    if matches!(get("covered"), Some("yes")) || matches!(get("indoor"), Some("yes")) {
        return false;
    }
    // a listed playhouse or opera is historic too: only a ruin or a dig has lost its roof
    let old = matches!(get("historic"), Some("ruins" | "archaeological_site"))
        || get("ruins") == Some("yes")
        || get("historic:civilization").is_some();
    get("theatre:type") == Some("amphi")
        || get("archaeological_site") == Some("theatre")
        || get("ruins") == Some("theatre")
        || old && (get("amenity") == Some("theatre") || get("historic") == Some("theatre"))
}

/// Its middle: half way along the straight side (the stage), or the middle of the outline.
/// Also whether it has a stage side.
fn focus(ring: &[P2]) -> (P2, bool) {
    let n = ring.len();
    let area = crate::mesh::signed_area(ring).abs();
    // edges that run on in one line count as one
    let dir = |k: usize| {
        let (a, b) = (ring[k % n], ring[(k + 1) % n]);
        (b[1] - a[1]).atan2(b[0] - a[0])
    };
    let turn = |k: usize| {
        let d = dir(k + 1) - dir(k);
        (d + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI
    };
    let mut best = (0.0, ring[0]);
    for k in 0..n {
        let mut end = k + 1;
        let mut bent = 0.0f64;
        while end < k + n {
            bent += turn(end - 1);
            if bent.abs() > 0.12 {
                break;
            }
            end += 1;
        }
        let (a, b) = (ring[k], ring[end % n]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
        if l > best.0 {
            best = (l, [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]);
        }
    }
    // a half circle's straight side is 1.6 times the root of its area; a full one of many
    // corners has none longer than a quarter of it
    if best.0 > 0.75 * area.sqrt() {
        (best.1, true)
    } else {
        (crate::roof::centroid(ring), false)
    }
}

/// A theatre in its place: where it is, how deep its floor lies and how high it goes.
pub struct Bowl {
    ring: Vec<P2>,
    middle: P2,
    stage: bool,
    floor: f64,
    top: f64,
    rows: usize,
}

/// The outline without its dents (a stage side is seldom mapped as one line): its convex hull,
/// counter-clockwise.
fn hull(ring: &[P2]) -> Vec<P2> {
    let mut p = ring.to_vec();
    p.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    p.dedup();
    let half = |points: &mut dyn Iterator<Item = P2>| {
        let mut h: Vec<P2> = Vec::new();
        for q in points {
            while h.len() >= 2 {
                let (a, b) = (h[h.len() - 2], h[h.len() - 1]);
                let cross = (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0]);
                if cross > 1e-9 {
                    break;
                }
                h.pop();
            }
            h.push(q);
        }
        h.pop();
        h
    };
    let mut out = half(&mut p.iter().copied());
    out.extend(half(&mut p.iter().rev().copied()));
    out
}

/// How far out the round floor before the stage reaches.
const INNER: f64 = 0.34;

impl Bowl {
    /// On `ring` (counter-clockwise), on the ground `gz`; `height` is that of the back row over
    /// the stage. None for an outline too small.
    pub fn new(ring: &[P2], height: Option<f64>, gz: &dyn Fn(f64, f64) -> f64) -> Option<Bowl> {
        let ring = &hull(ring);
        let (c, stage) = focus(ring);
        let far = |p: &P2| (p[0] - c[0]).hypot(p[1] - c[1]);
        let deep = ring.iter().map(far).fold(0.0, f64::max);
        if ring.len() < 4 || deep < 4.0 || crate::mesh::signed_area(ring) < 30.0 {
            return None;
        }
        let depth = deep * (1.0 - INNER);
        let floor = gz(c[0], c[1]);
        // dug into a hillside, the back row comes out near its top (a row rises by no more
        // than two thirds of its depth)
        let mut back: Vec<f64> = ring
            .iter()
            .filter(|p| far(p) > 0.8 * deep)
            .map(|p| gz(p[0], p[1]) - floor)
            .collect();
        back.sort_by(f64::total_cmp);
        let hill = back[back.len() * 3 / 4];
        let top = height
            .filter(|h| *h > 0.5)
            .unwrap_or((depth * RISE).max(hill.min(depth * 0.67)))
            .clamp(0.8, 60.0);
        Some(Bowl {
            ring: ring.to_vec(),
            middle: c,
            stage,
            floor,
            top,
            rows: ((depth / 0.9).round() as usize).clamp(3, 26),
        })
    }

    /// The box round it.
    pub fn bounds(&self) -> [f64; 4] {
        self.ring
            .iter()
            .fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| {
                [
                    b[0].min(p[0]),
                    b[1].min(p[1]),
                    b[2].max(p[0]),
                    b[3].max(p[1]),
                ]
            })
    }

    /// How high the seats are over a spot; None outside. The ground must lie under them.
    pub fn at(&self, p: P2) -> Option<f64> {
        if !crate::roof::contains(&self.ring, p) {
            return None;
        }
        let c = self.middle;
        let u = [p[0] - c[0], p[1] - c[1]];
        // how far out it is on the way from the middle to the outline
        let n = self.ring.len();
        let mut out = f64::MAX;
        for k in 0..n {
            let (a, b) = (self.ring[k], self.ring[(k + 1) % n]);
            let e = [b[0] - a[0], b[1] - a[1]];
            let det = e[0] * u[1] - e[1] * u[0];
            if det.abs() < 1e-9 {
                continue;
            }
            let w = [a[0] - c[0], a[1] - c[1]];
            let t = (e[0] * w[1] - e[1] * w[0]) / det;
            let s = (u[0] * w[1] - u[1] * w[0]) / det;
            if t >= 0.999 && (-1e-6..=1.0 + 1e-6).contains(&s) {
                out = out.min(t);
            }
        }
        let share = 1.0 / out;
        Some(self.floor + self.top * ((share - INNER) / (1.0 - INNER)).clamp(0.0, 1.0))
    }

    /// The seats and the walls that close them.
    pub fn mesh(&self, gz: &dyn Fn(f64, f64) -> f64) -> Mesh {
        let (ring, c, floor, top, rows) =
            (&self.ring, self.middle, self.floor, self.top, self.rows);
        let n = ring.len();
        let at = |k: usize, s: f64| -> P2 {
            let p = ring[k % n];
            [c[0] + (p[0] - c[0]) * s, c[1] + (p[1] - c[1]) * s]
        };
        let v = |p: P2, z: f64| [p[0] as f32, p[1] as f32, z as f32];
        let mut m = Mesh::default();
        for r in 0..rows {
            // from the back row in
            let s = |r: usize| 1.0 - (1.0 - INNER) * r as f64 / rows as f64;
            let h = |r: usize| floor + top * (rows - r) as f64 / rows as f64;
            let z = h(r);
            for k in 0..n {
                let (a, b) = (at(k, s(r)), at(k + 1, s(r)));
                let (d, e) = (at(k, s(r + 1)), at(k + 1, s(r + 1)));
                // along the stage side the rings lie on one line: no seat there
                let wide = (b[0] - a[0]) * (d[1] - a[1]) - (b[1] - a[1]) * (d[0] - a[0]);
                let len = (b[0] - a[0]).hypot(b[1] - a[1]);
                if len < 1e-6 || wide.abs() / len < 0.05 {
                    continue;
                }
                m.quad(v(a, z), v(b, z), v(e, z), v(d, z));
                // the riser under its front edge
                let low = if r + 1 == rows {
                    floor - 0.3
                } else {
                    h(r + 1) - 0.05
                };
                m.quad(v(e, low), v(d, low), v(d, z), v(e, z));
                // the wall behind the back row, down to the ground outside
                let g = gz(a[0], a[1]).min(gz(b[0], b[1])) - 0.5;
                if r == 0 && g < z {
                    m.quad(v(a, g), v(b, g), v(b, z), v(a, z));
                }
            }
            if !self.stage {
                continue;
            }
            // the ends of the row at the stage side: a wall under each tread
            for k in 0..n {
                let (p, q) = (ring[k], ring[(k + 1) % n]);
                let len = (q[0] - p[0]).hypot(q[1] - p[1]).max(1e-9);
                let off = ((q[0] - p[0]) * (c[1] - p[1]) - (q[1] - p[1]) * (c[0] - p[0])) / len;
                if off.abs() > 0.05 {
                    continue;
                }
                // this side runs through the middle: both its halves carry row ends
                for (e, out) in [(k, true), (k + 1, false)] {
                    let (a, b) = (at(e, s(r)), at(e, s(r + 1)));
                    let g = floor - 0.3;
                    if out {
                        m.quad(v(a, g), v(b, g), v(b, z), v(a, z));
                    } else {
                        m.quad(v(b, g), v(a, g), v(a, z), v(b, z));
                    }
                }
            }
        }
        m
    }
}

/// Whether an outline has the one long straight side of a theatre, which an arena has not.
pub fn has_stage(ring: &[P2]) -> bool {
    focus(&hull(ring)).1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(v: &[(&str, &str)]) -> Tags {
        v.iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    /// Half a circle of radius 40 with its straight side on y = 0, seats to the north.
    fn half() -> Vec<P2> {
        (0..=16)
            .map(|k| (k as f64 / 16.0 * std::f64::consts::PI).sin_cos())
            .map(|(s, c)| [40.0 * c, 40.0 * s])
            .collect()
    }

    #[test]
    fn what_is_a_theatre() {
        assert!(is_theatre(&tags(&[("theatre:type", "amphi")])));
        assert!(is_theatre(&tags(&[("archaeological_site", "theatre")])));
        assert!(is_theatre(&tags(&[
            ("historic", "ruins"),
            ("amenity", "theatre")
        ])));
        assert!(is_theatre(&tags(&[
            ("amenity", "theatre"),
            ("ruins", "yes")
        ])));
        assert!(!is_theatre(&tags(&[("amenity", "theatre")])));
        // an opera house under protection keeps its roof
        for v in ["yes", "theatre", "building"] {
            let t = [("building", "yes"), ("amenity", "theatre"), ("historic", v)];
            assert!(!is_theatre(&tags(&t)), "{v}");
        }
        assert!(!is_theatre(&tags(&[
            ("theatre:type", "amphi"),
            ("covered", "yes")
        ])));
    }

    #[test]
    fn the_seats_rise_away_from_the_stage() {
        let (c, stage) = focus(&half());
        assert!(stage && c[0].abs() < 1e-6 && c[1].abs() < 1e-6);
        let m = Bowl::new(&half(), None, &|_, _| 0.0)
            .unwrap()
            .mesh(&|_, _| 0.0);
        let (_, hi) = m.bounds().unwrap();
        // about 11 m for 26 m of seating
        assert!((10.0..12.5).contains(&hi[2]), "{}", hi[2]);
        for (p, n) in m.positions.iter().zip(&m.normals) {
            assert!(n[2] > -1e-3, "looks down at {p:?}");
            // treads: higher further out
            if n[2] > 0.9 {
                let r = p[0].hypot(p[1]);
                assert!((p[2] / hi[2] - (r - 13.6) / 26.4).abs() < 0.08, "{p:?}");
            }
        }
        // a round one has seats all round
        let round: Vec<P2> = (0..24)
            .map(|k| (k as f64 / 24.0 * std::f64::consts::TAU).sin_cos())
            .map(|(s, c)| [30.0 * c, 30.0 * s])
            .collect();
        assert!(!focus(&round).1);
        // a stage side with dents is one all the same
        let mut dented = half();
        dented.extend([[-20.0, 0.0], [-20.0, 4.0], [15.0, 4.0], [15.0, 0.0]]);
        assert!(has_stage(&dented) && !has_stage(&round));
        // dug into a hill it rises with it, and the ground goes under its seats
        let hill = |_: f64, y: f64| y * 0.5;
        let b = Bowl::new(&half(), None, &hill).unwrap();
        let top = b.mesh(&hill).bounds().unwrap().1[2] as f64;
        assert!((14.0..18.0).contains(&top), "{top}");
        assert_eq!(b.at([0.0, 5.0]), Some(b.floor));
        assert!((b.at([0.0, 39.9]).unwrap() - top).abs() < 0.2);
        assert_eq!(b.at([0.0, -5.0]), None);
    }
}
