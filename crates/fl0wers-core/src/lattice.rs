// SPDX-License-Identifier: MIT OR Apache-2.0
//! Lattice towers drawn by their parts (`tower:construction=lattice`): the Eiffel Tower.
//!
//! The parts give the faces of the tower, the tag says that these are not plates but steel
//! lattice. Each face becomes a truss: a chord along every edge, level beams from edge to edge
//! and crossed braces between them, all of them bars with four sides. How close the bars stand
//! is not in the map; it follows the size of the face.

use crate::mesh::Mesh;

type V = [f64; 3];

fn add(a: V, b: V, k: f64) -> V {
    [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k]
}
fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn unit(a: V) -> Option<V> {
    let l = dot(a, a).sqrt();
    (l > 1e-9).then(|| [a[0] / l, a[1] / l, a[2] / l])
}

/// A bar from `a` to `b`, `w` wide and deep, lying in a face with normal `n`.
fn bar(a: V, b: V, w: f64, n: V, m: &mut Mesh) {
    let Some(d) = unit(add(b, a, -1.0)) else {
        return;
    };
    let Some(t) = unit(cross(d, n)) else { return };
    let h = w / 2.0;
    let at = |p: V, i: f64, j: f64| add(add(p, t, i * h), n, j * h).map(|x| x as f32);
    // round the bar, turning so that every side faces out
    const C: [(f64, f64); 4] = [(1.0, 1.0), (1.0, -1.0), (-1.0, -1.0), (-1.0, 1.0)];
    for k in 0..4 {
        let ((i, j), (p, q)) = (C[k], C[(k + 1) % 4]);
        m.quad(at(a, i, j), at(a, p, q), at(b, p, q), at(b, i, j));
    }
}

/// A flat face in its own plane: `x` level, `y` up the slope.
struct Face {
    o: V,
    u: V,
    v: V,
    n: V,
    ring: Vec<[f64; 2]>,
}

impl Face {
    fn new(poly: &[V]) -> Option<Face> {
        // (Newell's normal: the outline may turn in and out)
        let mut n = [0.0; 3];
        for (i, a) in poly.iter().enumerate() {
            let b = poly[(i + 1) % poly.len()];
            n = add(n, cross(*a, b), 1.0);
        }
        let n = unit(n)?;
        let u = unit(cross([0.0, 0.0, 1.0], n))?; // none for a level face
        let v = cross(n, u);
        let o = poly[0];
        let ring = poly
            .iter()
            .map(|p| {
                let d = add(*p, o, -1.0);
                [dot(d, u), dot(d, v)]
            })
            .collect();
        Some(Face { o, u, v, n, ring })
    }

    fn at(&self, x: f64, y: f64) -> V {
        add(add(self.o, self.u, x), self.v, y)
    }

    /// The stretches of the level line at `y` that lie in the face.
    fn across(&self, y: f64) -> Vec<[f64; 2]> {
        let r = &self.ring;
        let mut xs: Vec<f64> = (0..r.len())
            .filter_map(|i| {
                let (a, b) = (r[i], r[(i + 1) % r.len()]);
                ((a[1] > y) != (b[1] > y))
                    .then(|| a[0] + (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]))
            })
            .collect();
        xs.sort_by(f64::total_cmp);
        (1..xs.len())
            .step_by(2)
            .map(|i| [xs[i - 1], xs[i]])
            .collect()
    }

    fn span(&self) -> (f64, f64) {
        self.ring
            .iter()
            .fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p[1]), b.max(p[1])))
    }

    /// Level beams and crossed braces between two heights. Where an opening starts or ends in
    /// between, the band is halved until it is clear on both sides of that.
    fn band(&self, y0: f64, y1: f64, step: f64, deep: usize, m: &mut Mesh) {
        let e = (y1 - y0) * 1e-3;
        let (lo, hi) = (self.across(y0 + e), self.across(y1 - e));
        if lo.len() != hi.len() {
            if deep > 0 {
                let mid = (y0 + y1) / 2.0;
                self.band(y0, mid, step, deep - 1, m);
                self.band(mid, y1, step, deep - 1, m);
            }
            return;
        }
        for (a, b) in lo.iter().zip(&hi) {
            let wide = (a[1] - a[0] + b[1] - b[0]) / 2.0;
            if wide < 0.6 {
                continue;
            }
            let n = (wide / step).round().max(1.0) as usize;
            let p = |s: &[f64; 2], y: f64, k: usize| {
                self.at(s[0] + (s[1] - s[0]) * k as f64 / n as f64, y)
            };
            bar(p(a, y0, 0), p(a, y0, n), step * 0.11, self.n, m);
            for k in 0..n {
                bar(p(a, y0, k), p(b, y1, k + 1), step * 0.07, self.n, m);
                bar(p(a, y0, k + 1), p(b, y1, k), step * 0.07, self.n, m);
                if k > 0 {
                    bar(p(a, y0, k), p(b, y1, k), step * 0.09, self.n, m);
                }
            }
        }
    }

    fn truss(&self, step: f64, m: &mut Mesh) {
        let (y0, y1) = self.span();
        let n = ((y1 - y0) / step).round().max(1.0) as usize;
        for k in 0..n {
            let y = |k: usize| y0 + (y1 - y0) * k as f64 / n as f64;
            self.band(y(k), y(k + 1), step, 3, m);
        }
        for i in 0..self.ring.len() {
            let (a, b) = (self.ring[i], self.ring[(i + 1) % self.ring.len()]);
            bar(
                self.at(a[0], a[1]),
                self.at(b[0], b[1]),
                step * 0.18,
                self.n,
                m,
            );
        }
    }
}

/// How far apart the level beams of a face stand: closer on a small one.
fn step_of(rise: f64) -> f64 {
    (rise / 10.0).clamp(2.0, 5.5)
}

/// One face as a truss. A face with legs (a leaning one with an arch cut into it) is one side
/// of legs that are square in plan: it is drawn a second time, a leg's width further in.
/// False where the face is level or too small for bars, and nothing is drawn.
pub fn face(poly: &[V], m: &mut Mesh) -> bool {
    let Some(f) = (poly.len() >= 3).then(|| Face::new(poly)).flatten() else {
        return false;
    };
    let (y0, y1) = f.span();
    let step = step_of(y1 - y0);
    if y1 - y0 < 4.0 || f.across((y0 + y1) / 2.0).iter().all(|s| s[1] - s[0] < 2.0) {
        return false;
    }
    f.truss(step, m);
    let legs = f.across(y0 + 0.3 * (y1 - y0));
    if let ([a, b], Some(out)) = (&legs[..], unit([f.n[0], f.n[1], 0.0])) {
        let deep = ((a[1] - a[0]) + (b[1] - b[0])) / 2.0;
        // (a leaning face only: an upright one has its back wall in the map)
        if f.n[2] > 0.1 && deep > 2.0 {
            let inner: Vec<V> = poly.iter().map(|p| add(*p, out, -deep)).collect();
            if let Some(g) = Face::new(&inner) {
                g.truss(step, m);
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(m: &Mesh) -> f64 {
        m.indices
            .chunks(3)
            .map(|t| {
                let p = |k: usize| m.positions[t[k] as usize].map(f64::from);
                let c = cross(add(p(1), p(0), -1.0), add(p(2), p(0), -1.0));
                dot(c, c).sqrt() / 2.0
            })
            .sum()
    }

    #[test]
    fn a_wall_becomes_a_truss_one_can_see_through() {
        let wall = [
            [0.0, 0.0, 0.0],
            [20.0, 0.0, 0.0],
            [20.0, 0.0, 40.0],
            [0.0, 0.0, 40.0],
        ];
        let mut m = Mesh::default();
        assert!(face(&wall, &mut m));
        let (lo, hi) = m.bounds().unwrap();
        // within the wall but for half a bar
        for (v, want) in [(lo[0], 0.0), (hi[0], 20.0), (lo[2], 0.0), (hi[2], 40.0)] {
            assert!((v - want).abs() < 0.6, "{lo:?} {hi:?}");
        }
        assert!(lo[1] > -0.6 && hi[1] < 0.6);
        // one of the four sides of the bars faces the viewer: about half of the wall is open
        assert!(area(&m) / 4.0 < 0.55 * 800.0, "{}", area(&m));
        assert!(m.positions.iter().flatten().all(|x| x.is_finite()));
        // level faces and small ones stay as they are
        let floor = wall.map(|p| [p[0], p[2], 5.0]);
        assert!(!face(&floor, &mut m));
        assert!(!face(&wall.map(|p| [p[0] / 20.0, p[1], p[2]]), &mut m));
    }

    #[test]
    fn an_arch_stays_open_and_its_legs_get_a_back() {
        // a leaning face with a gap 20 m wide and 20 m high in the middle of its foot
        let at = |x: f64, z: f64| [x, 0.5 * z, z];
        let arch = [
            at(0.0, 0.0),
            at(10.0, 0.0),
            at(10.0, 20.0),
            at(30.0, 20.0),
            at(30.0, 0.0),
            at(40.0, 0.0),
            at(40.0, 40.0),
            at(0.0, 40.0),
        ];
        let mut m = Mesh::default();
        assert!(face(&arch, &mut m));
        let in_gap = m
            .positions
            .iter()
            .filter(|p| p[0] > 11.0 && p[0] < 29.0 && p[2] < 19.0)
            .count();
        assert_eq!(in_gap, 0);
        // the back of the legs, ten metres in (in plan), at their foot
        let deep = m
            .positions
            .iter()
            .filter(|p| p[2] < 1.0)
            .fold(f32::MIN, |a, p| a.max(p[1]));
        assert!((9.0..11.5).contains(&deep), "{deep}");
    }

    #[test]
    fn the_sides_of_a_bar_face_out() {
        let mut m = Mesh::default();
        let n = [0.0, -1.0, 0.0];
        bar([0.0, 0.0, 0.0], [0.0, 0.0, 10.0], 1.0, n, &mut m);
        for t in m.indices.chunks(3) {
            let p = |k: usize| m.positions[t[k] as usize].map(f64::from);
            let c = cross(add(p(1), p(0), -1.0), add(p(2), p(0), -1.0));
            let mid = [
                (p(0)[0] + p(1)[0] + p(2)[0]) / 3.0,
                (p(0)[1] + p(1)[1] + p(2)[1]) / 3.0,
                0.0,
            ];
            assert!(dot(c, mid) > 0.0);
        }
    }
}
