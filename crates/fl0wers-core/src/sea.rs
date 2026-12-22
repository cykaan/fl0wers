//! The sea, from the map's coastline.
//!
//! OpenStreetMap draws the coast as `natural=coastline` lines with the land on their left
//! and the sea on their right; there is no sea polygon. So every point of the level is put on
//! one side or the other by the coastline nearest to it, and the sea is drawn where the
//! signed distance is below zero: a grid of distances, cut along the zero line by
//! interpolation (marching triangles), so the shore follows the coastline smoothly rather than
//! in grid steps. Whole rows of open sea are joined into long strips to keep the mesh small.

use crate::mesh::Mesh;

type P2 = [f64; 2];

/// Coastline pieces joined end to end where they share a point (ways are often split).
pub fn chain(mut lines: Vec<Vec<P2>>) -> Vec<Vec<P2>> {
    let same = |a: P2, b: P2| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6;
    let mut out: Vec<Vec<P2>> = Vec::new();
    lines.retain(|l| l.len() >= 2);
    while let Some(mut cur) = lines.pop() {
        loop {
            let end = *cur.last().unwrap();
            let start = cur[0];
            if let Some(i) = lines.iter().position(|l| same(l[0], end)) {
                let l = lines.swap_remove(i);
                cur.extend_from_slice(&l[1..]);
            } else if let Some(i) = lines.iter().position(|l| same(*l.last().unwrap(), start)) {
                let mut l = lines.swap_remove(i);
                l.extend_from_slice(&cur[1..]);
                cur = l;
            } else {
                break;
            }
        }
        out.push(cur);
    }
    out
}

/// As `chain`, for lines that may run either way (the shores of a lake or a river).
pub fn chain_any(mut lines: Vec<Vec<P2>>) -> Vec<Vec<P2>> {
    let same = |a: P2, b: P2| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6;
    let mut out: Vec<Vec<P2>> = Vec::new();
    lines.retain(|l| l.len() >= 2);
    while let Some(mut cur) = lines.pop() {
        // to the end, then turned round, to the other end
        for _ in 0..2 {
            loop {
                let end = cur[cur.len() - 1];
                if same(cur[0], end) && cur.len() > 3 {
                    break;
                }
                let Some(i) = lines
                    .iter()
                    .position(|l| same(l[0], end) || same(l[l.len() - 1], end))
                else {
                    break;
                };
                let mut l = lines.swap_remove(i);
                if !same(l[0], end) {
                    l.reverse();
                }
                cur.extend_from_slice(&l[1..]);
            }
            cur.reverse();
        }
        out.push(cur);
    }
    out
}

/// Signed distance from `p` to the coast: below zero in the sea (right of the line).
pub struct Coast {
    lines: Vec<Vec<P2>>,
    /// The segments (line, first point) that can be nearest to some point of the area in use;
    /// all of them until `restrict` is called.
    segs: Vec<(usize, usize)>,
}

impl Coast {
    pub fn new(lines: Vec<Vec<P2>>) -> Coast {
        let lines = chain(lines);
        let segs = lines
            .iter()
            .enumerate()
            .flat_map(|(li, l)| (0..l.len().saturating_sub(1)).map(move |i| (li, i)))
            .collect();
        Coast { lines, segs }
    }

    /// Keep only the segments that can be nearest to a point of `lo`..`hi`: any point there
    /// is within (distance from the centre + half the diagonal) of the coast, so segments
    /// farther than that from the area cannot win.
    pub fn restrict(&mut self, lo: P2, hi: P2) {
        let c = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
        let reach = self.signed(c).abs() + (hi[0] - lo[0]).hypot(hi[1] - lo[1]) / 2.0;
        let lines = &self.lines;
        self.segs.retain(|&(li, i)| {
            let (a, b) = (lines[li][i], lines[li][i + 1]);
            let (x0, x1) = (a[0].min(b[0]), a[0].max(b[0]));
            let (y0, y1) = (a[1].min(b[1]), a[1].max(b[1]));
            // gap between the segment's box and the area's box
            let gx = (lo[0] - x1).max(x0 - hi[0]).max(0.0);
            let gy = (lo[1] - y1).max(y0 - hi[1]).max(0.0);
            gx.hypot(gy) <= reach
        });
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// The coast nearest to `p`: distance, line, index of the segment's first point, and
    /// where along it.
    fn nearest(&self, p: P2) -> (f64, usize, usize, f64) {
        let mut best = (f64::MAX, 0usize, 0usize, 0.0f64);
        for &(li, i) in &self.segs {
            let l = &self.lines[li];
            {
                let (a, b) = (l[i], l[i + 1]);
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let l2 = dx * dx + dy * dy;
                if l2 < 1e-12 {
                    continue;
                }
                let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0);
                let d = (p[0] - a[0] - dx * t).hypot(p[1] - a[1] - dy * t);
                if d < best.0 {
                    best = (d, li, i, t);
                }
            }
        }
        best
    }

    /// Whether the coast says nothing about the area `lo`..`hi`: no piece of it crosses the
    /// area, and the nearest one to its middle is the loose end of a line whose next piece is
    /// not in the map. Which side the area lies on is then not known.
    pub fn tells_nothing(&self, lo: P2, hi: P2) -> bool {
        let c = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
        let (d, li, i, t) = self.nearest(c);
        if d == f64::MAX {
            return true;
        }
        let l = &self.lines[li];
        let closed = l[0] == l[l.len() - 1];
        let loose = !closed && (i == 0 && t <= 0.0 || i + 2 == l.len() && t >= 1.0);
        loose && d > (hi[0] - lo[0]).hypot(hi[1] - lo[1]) / 2.0
    }

    pub fn signed(&self, p: P2) -> f64 {
        let (d, li, i, t) = self.nearest(p);
        if d == f64::MAX {
            return f64::MAX;
        }
        let l = &self.lines[li];
        // signed distance to the infinite line through segment k (left of travel: land, +)
        let side = |k: usize| {
            let (a, b) = (l[k], l[k + 1]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            (dx * (p[1] - a[1]) - dy * (p[0] - a[0])) / dx.hypot(dy).max(1e-12)
        };
        // beside the segment its own side decides; nearest to a corner, the two segments
        // meeting there together (one alone would be wrong on the outside of the corner)
        let s = if t > 0.0 && t < 1.0 {
            side(i)
        } else {
            let v = if t <= 0.0 { i } else { i + 1 };
            let mut s = 0.0;
            if v > 0 {
                s += side(v - 1);
            }
            if v < l.len() - 1 {
                s += side(v);
            }
            s
        };
        if s < 0.0 {
            -d
        } else {
            d
        }
    }
}

/// The sea over the area `lo`..`hi` on a grid of `step` metres, at height `z(x, y)`, or None
/// when no part of it is sea. Also returns the sea's area in m².
pub fn surface(
    coast: &Coast,
    lo: P2,
    hi: P2,
    step: f64,
    z: &dyn Fn(f64, f64) -> f64,
) -> Option<(Mesh, f64)> {
    if coast.is_empty() {
        return None;
    }
    let nx = ((hi[0] - lo[0]) / step).ceil().max(1.0) as usize;
    let ny = ((hi[1] - lo[1]) / step).ceil().max(1.0) as usize;
    let at = |i: usize, j: usize| -> P2 {
        [
            (lo[0] + i as f64 * step).min(hi[0]),
            (lo[1] + j as f64 * step).min(hi[1]),
        ]
    };
    let f: Vec<f64> = (0..=ny)
        .flat_map(|j| (0..=nx).map(move |i| (i, j)))
        .map(|(i, j)| coast.signed(at(i, j)))
        .collect();
    let fv = |i: usize, j: usize| f[j * (nx + 1) + i];
    let mut m = Mesh::default();
    let mut area = 0.0;
    let p3 = |q: P2| [q[0] as f32, q[1] as f32, z(q[0], q[1]) as f32];
    let mut tri = |m: &mut Mesh, a: P2, b: P2, c: P2| {
        let cross = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if cross.abs() < 1e-9 {
            return;
        }
        area += cross.abs() / 2.0;
        // facing up
        if cross > 0.0 {
            m.tri(p3(a), p3(b), p3(c));
        } else {
            m.tri(p3(a), p3(c), p3(b));
        }
    };
    let flat = (0..=ny)
        .all(|j| (0..=nx).all(|i| (z(at(i, j)[0], at(i, j)[1]) - z(lo[0], lo[1])).abs() < 1e-6));
    for j in 0..ny {
        let mut i = 0;
        while i < nx {
            let all = |i: usize| {
                fv(i, j) < 0.0 && fv(i + 1, j) < 0.0 && fv(i, j + 1) < 0.0 && fv(i + 1, j + 1) < 0.0
            };
            if all(i) && flat {
                // a run of open-sea cells: one strip
                let mut k = i + 1;
                while k < nx && all(k) {
                    k += 1;
                }
                let (a, b, c, d) = (at(i, j), at(k, j), at(k, j + 1), at(i, j + 1));
                tri(&mut m, a, b, c);
                tri(&mut m, a, c, d);
                i = k;
                continue;
            }
            // two triangles per cell, each cut to where the field is below zero
            let corners = [
                (at(i, j), fv(i, j)),
                (at(i + 1, j), fv(i + 1, j)),
                (at(i + 1, j + 1), fv(i + 1, j + 1)),
                (at(i, j + 1), fv(i, j + 1)),
            ];
            for t in [[0, 1, 2], [0, 2, 3]] {
                let poly = clip_below(&[corners[t[0]], corners[t[1]], corners[t[2]]]);
                for k in 1..poly.len().saturating_sub(1) {
                    tri(&mut m, poly[0], poly[k], poly[k + 1]);
                }
            }
            i += 1;
        }
    }
    (!m.indices.is_empty()).then_some((m, area))
}

/// The part of a triangle where the field is below zero, by linear interpolation along its
/// edges.
fn clip_below(t: &[(P2, f64); 3]) -> Vec<P2> {
    let mut out = Vec::new();
    for k in 0..3 {
        let (a, fa) = t[k];
        let (b, fb) = t[(k + 1) % 3];
        if fa < 0.0 {
            out.push(a);
        }
        if (fa < 0.0) != (fb < 0.0) {
            let s = fa / (fa - fb);
            out.push([a[0] + (b[0] - a[0]) * s, a[1] + (b[1] - a[1]) * s]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_loose_end_far_away_says_nothing() {
        // the coast runs east and stops 1.5 km west of the area; its next piece is missing
        let c = Coast::new(vec![vec![[-3000.0, -800.0], [-1500.0, 100.0]]]);
        assert!(c.tells_nothing([-200.0, -200.0], [200.0, 200.0]));
        // a piece that passes the area, near or through it, does
        let c = Coast::new(vec![vec![[-3000.0, 900.0], [3000.0, 900.0]]]);
        assert!(!c.tells_nothing([-200.0, -200.0], [200.0, 200.0]));
        let c = Coast::new(vec![vec![[-3000.0, 0.0], [10.0, 0.0]]]);
        assert!(!c.tells_nothing([-200.0, -200.0], [200.0, 200.0]));
        // an island far off is a closed line: no loose end
        let c = Coast::new(vec![vec![
            [-1500.0, 0.0],
            [-1600.0, 100.0],
            [-1600.0, -100.0],
            [-1500.0, 0.0],
        ]]);
        assert!(!c.tells_nothing([-200.0, -200.0], [200.0, 200.0]));
    }

    #[test]
    fn the_sea_is_on_the_right_of_the_coastline() {
        // coast running east along y = 0: land north (left), sea south (right)
        let c = Coast::new(vec![vec![[-100.0, 0.0], [0.0, 0.0], [100.0, 0.0]]]);
        assert!(c.signed([10.0, 5.0]) > 0.0);
        assert!(c.signed([10.0, -5.0]) < 0.0);
        assert!((c.signed([10.0, -5.0]) + 5.0).abs() < 1e-9);
    }

    #[test]
    fn corners_and_split_ways_are_handled() {
        // east along y = 0, then north along x = 0, given as two ways in either order: they
        // are joined, so the corner sees both legs; land is to the left (north-west)
        for ways in [
            vec![
                vec![[-100.0, 0.0], [0.0, 0.0]],
                vec![[0.0, 0.0], [0.0, 50.0]],
            ],
            vec![
                vec![[0.0, 0.0], [0.0, 50.0]],
                vec![[-100.0, 0.0], [0.0, 0.0]],
            ],
        ] {
            let c = Coast::new(ways);
            assert!(c.signed([-5.0, 5.0]) > 0.0);
            assert!(c.signed([5.0, -5.0]) < 0.0, "outside the corner");
            assert!(c.signed([5.0, 5.0]) < 0.0, "east of the north-going leg");
            assert!(c.signed([-5.0, -5.0]) < 0.0, "south of the east-going leg");
        }
    }

    #[test]
    fn restricting_to_an_area_gives_the_same_answers() {
        let coast = vec![vec![
            [-3000.0, 0.0],
            [0.0, 10.0],
            [40.0, -20.0],
            [3000.0, 5.0],
        ]];
        let full = Coast::new(coast.clone());
        let mut near = Coast::new(coast);
        near.restrict([-50.0, -50.0], [50.0, 50.0]);
        for p in [[-40.0, 30.0], [0.0, 0.0], [45.0, -45.0], [20.0, 20.0]] {
            assert_eq!(full.signed(p), near.signed(p));
        }
    }

    #[test]
    fn the_surface_covers_the_sea_half_and_follows_the_shore() {
        let c = Coast::new(vec![vec![[-500.0, 0.3], [500.0, 0.3]]]);
        let (m, area) = surface(&c, [-50.0, -50.0], [50.0, 50.0], 4.0, &|_, _| 0.0).unwrap();
        // the strip south of y = 0.3 over 100 m: 100 * 50.3
        assert!((area - 5030.0).abs() < 1.0, "{area}");
        assert!(m.positions.iter().all(|p| p[1] <= 0.3 + 1e-4));
        assert!(m.normals.iter().all(|n| n[2] > 0.99));
        // all land: nothing
        let land = Coast::new(vec![vec![[-500.0, -100.0], [500.0, -100.0]]]);
        assert!(surface(&land, [-50.0, -50.0], [50.0, 50.0], 4.0, &|_, _| 0.0).is_none());
    }
}
