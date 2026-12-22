// SPDX-License-Identifier: MIT OR Apache-2.0
//! Water below the street: on a level without terrain the open water is let down, the ground
//! and everything lying on it is cut along the bank, and a wall closes the edge: a stone quay
//! where streets or buildings come up to it, bare earth elsewhere. How far down the water lies
//! is not in the map; it is the same everywhere (`SINK`). With terrain the heights decide, and
//! nothing here is used.

use crate::build::{Part, Scene};
use crate::contour::{distances, surface, Grid};
use crate::mesh::Mesh;
use std::collections::{HashMap, HashSet};

type P2 = [f64; 2];

/// How far below the ground the water stands, and its bed.
pub const SINK: f64 = 0.9;
const BED: f64 = -2.4;
/// The water surfaces lie at 0.05: what is lower was hidden by them, and is cut away.
const COVERED: f32 = 0.0499;

const STONE: [f32; 3] = [0.62, 0.60, 0.55];
const EARTH: [f32; 3] = [0.44, 0.38, 0.29];
const MUD: [f32; 3] = [0.30, 0.33, 0.30];

/// The level's ground plan, one value every `step` metres: metres from the bank, above zero
/// in the water.
pub struct Plan {
    pub g: Grid,
    pub d: Vec<f32>,
    /// The end of the map data (x0, y0, x1, y1): beyond it the water goes on as it was there.
    pub clip: [f64; 4],
    /// Points in the water left of and below each point, for "is any of this block wet".
    sum: Vec<u32>,
}

impl Plan {
    fn new(g: Grid, d: Vec<f32>, clip: [f64; 4]) -> Plan {
        let w = g.nx + 1;
        let mut sum = vec![0u32; w * (g.ny + 1)];
        for j in 0..g.ny {
            let mut row = 0;
            for i in 0..g.nx {
                row += (d[j * g.nx + i] > 0.0) as u32;
                sum[(j + 1) * w + i + 1] = sum[j * w + i + 1] + row;
            }
        }
        Plan { g, d, clip, sum }
    }

    /// How many of the points (i0..=i1, j0..=j1) are in the water.
    fn wet(&self, i0: usize, j0: usize, i1: usize, j1: usize) -> u32 {
        let w = self.g.nx + 1;
        let s = |i: usize, j: usize| self.sum[j * w + i];
        s(i1 + 1, j1 + 1) + s(i0, j0) - s(i0, j1 + 1) - s(i1 + 1, j0)
    }

    /// Metres from the bank at a spot (between the points: as the cuts run).
    pub fn at(&self, p: P2) -> f64 {
        let g = &self.g;
        let u = ((p[0] - g.lo[0]) / g.step).clamp(0.0, g.nx as f64 - 1.001);
        let v = ((p[1] - g.lo[1]) / g.step).clamp(0.0, g.ny as f64 - 1.001);
        let (i, j) = (u as usize, v as usize);
        let (s, t) = (u - i as f64, v - j as f64);
        let f = |i: usize, j: usize| self.d[j * g.nx + i] as f64;
        // the two triangles of a cell, as in contour.rs
        if s >= t {
            f(i, j) + (f(i + 1, j) - f(i, j)) * s + (f(i + 1, j + 1) - f(i + 1, j)) * t
        } else {
            f(i, j) + (f(i, j + 1) - f(i, j)) * t + (f(i + 1, j + 1) - f(i, j + 1)) * s
        }
    }

    /// Cut a flat polygon to dry land; the pieces go to `out`. Whole where no water is near.
    fn carve(&self, poly: Vec<P2>, out: &mut Vec<Vec<P2>>) {
        let (nx, ny) = (self.g.nx - 1, self.g.ny - 1);
        self.block(poly, [0, 0, nx, ny], out);
    }

    /// The same within the cells (i0..i1, j0..j1).
    fn block(&self, poly: Vec<P2>, b: [usize; 4], out: &mut Vec<Vec<P2>>) {
        if poly.len() < 3 {
            return;
        }
        let g = &self.g;
        // only the cells the polygon reaches
        let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
        for p in &poly {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let cell = |x: f64, k: usize| ((x - g.lo[k]) / g.step).floor().max(0.0) as usize;
        let i0 = cell(lo[0], 0).clamp(b[0], b[2] - 1);
        let j0 = cell(lo[1], 1).clamp(b[1], b[3] - 1);
        let i1 = (cell(hi[0], 0) + 1).clamp(i0 + 1, b[2]);
        let j1 = (cell(hi[1], 1) + 1).clamp(j0 + 1, b[3]);
        let n = self.wet(i0, j0, i1, j1);
        if n == 0 {
            out.push(poly);
            return;
        }
        if n as usize == (i1 - i0 + 1) * (j1 - j0 + 1) {
            return;
        }
        if i1 - i0 == 1 && j1 - j0 == 1 {
            // one cell: its two triangles, each cut where the distance crosses zero
            let a = g.at(i0, j0);
            let side = |p: P2| (p[1] - a[1]) - (p[0] - a[0]);
            for s in [1.0, -1.0] {
                let half = clip(&poly, &|p| s * side(p));
                // (within one triangle the distance is linear: extend its plane)
                let f = |i: usize, j: usize| self.d[j * g.nx + i] as f64;
                let (o, dx, dy) = if s < 0.0 {
                    let (o, r) = (f(i0, j0), f(i1, j0));
                    (o, r - o, f(i1, j1) - r)
                } else {
                    let (o, u) = (f(i0, j0), f(i0, j1));
                    (o, f(i1, j1) - u, u - o)
                };
                let dry = clip(&half, &|p| {
                    -(o + dx * (p[0] - a[0]) / g.step + dy * (p[1] - a[1]) / g.step)
                });
                if dry.len() >= 3 {
                    out.push(dry);
                }
            }
            return;
        }
        // halve the longer side
        let (k, at) = if i1 - i0 >= j1 - j0 {
            (0, (i0 + i1) / 2)
        } else {
            (1, (j0 + j1) / 2)
        };
        let line = g.lo[k] + at as f64 * g.step;
        let below = clip(&poly, &|p| line - p[k]);
        let above = clip(&poly, &|p| p[k] - line);
        let (mut u, mut v) = ([i0, j0, i1, j1], [i0, j0, i1, j1]);
        u[k + 2] = at;
        v[k] = at;
        self.block(below, u, out);
        self.block(above, v, out);
    }

    /// The bank as line pieces, land on the left.
    fn line(&self) -> Vec<(P2, P2)> {
        let g = &self.g;
        let f = |i: usize, j: usize| self.d[j * g.nx + i] as f64;
        let mut out = Vec::new();
        for j in 0..g.ny - 1 {
            for i in 0..g.nx - 1 {
                let n = self.wet(i, j, i + 1, j + 1);
                if n == 0 || n == 4 {
                    continue;
                }
                let c = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
                for t in [[0, 1, 2], [0, 2, 3]] {
                    let (mut a, mut b) = (None, None);
                    for k in 0..3 {
                        let (p, q) = (c[t[k]], c[t[(k + 1) % 3]]);
                        let (fp, fq) = (f(p.0, p.1), f(q.0, q.1));
                        if (fp > 0.0) == (fq > 0.0) {
                            continue;
                        }
                        let s = fp / (fp - fq);
                        let (u, v) = (g.at(p.0, p.1), g.at(q.0, q.1));
                        let x = [u[0] + (v[0] - u[0]) * s, u[1] + (v[1] - u[1]) * s];
                        // counter-clockwise round the triangle: out of the water, then into it
                        if fp > 0.0 {
                            a = Some(x);
                        } else {
                            b = Some(x);
                        }
                    }
                    if let (Some(a), Some(b)) = (a, b) {
                        out.push((b, a));
                    }
                }
            }
        }
        out
    }
}

/// The part of a convex polygon where `f` (linear) is not below zero.
fn clip(poly: &[P2], f: &dyn Fn(P2) -> f64) -> Vec<P2> {
    let mut out = Vec::with_capacity(poly.len() + 1);
    for k in 0..poly.len() {
        let (a, b) = (poly[k], poly[(k + 1) % poly.len()]);
        let (fa, fb) = (f(a), f(b));
        if fa >= 0.0 {
            out.push(a);
        }
        if (fa > 0.0 && fb < 0.0) || (fa < 0.0 && fb > 0.0) {
            let s = fa / (fa - fb);
            out.push([a[0] + (b[0] - a[0]) * s, a[1] + (b[1] - a[1]) * s]);
        }
    }
    out
}

/// The outline of flat triangles as short pieces: their edges with no other triangle on the
/// far side. Pieces on the border `clip` are left out, as the water goes on there.
fn outline(tris: &[[P2; 3]], clip: [f64; 4]) -> Vec<(P2, P2)> {
    const BIN: f64 = 16.0;
    let bin = |x: f64| (x / BIN).floor() as i64;
    let mut bins: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let mut once: HashSet<[i64; 4]> = HashSet::new();
    let key = |a: P2, b: P2| {
        let k = |x: f64| (x * 1000.0).round() as i64;
        [k(a[0]), k(a[1]), k(b[0]), k(b[1])]
    };
    for (n, t) in tris.iter().enumerate() {
        let r = |k: usize| {
            let v = [t[0][k], t[1][k], t[2][k]];
            let lo = v.iter().cloned().fold(f64::MAX, f64::min);
            let hi = v.iter().cloned().fold(f64::MIN, f64::max);
            (bin(lo), bin(hi))
        };
        let (x, y) = (r(0), r(1));
        for i in x.0..=x.1 {
            for j in y.0..=y.1 {
                bins.entry((i, j)).or_default().push(n);
            }
        }
        for k in 0..3 {
            once.insert(key(t[k], t[(k + 1) % 3]));
        }
    }
    let inside = |p: P2| {
        bins.get(&(bin(p[0]), bin(p[1]))).is_some_and(|v| {
            v.iter().any(|&n| {
                let t = &tris[n];
                (0..3).all(|k| {
                    let (a, b) = (t[k], t[(k + 1) % 3]);
                    (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]) >= 0.0
                })
            })
        })
    };
    let mut out = Vec::new();
    for t in tris {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            // shared with a neighbour, which runs it the other way
            if once.contains(&key(b, a)) {
                continue;
            }
            let l = (b[0] - a[0]).hypot(b[1] - a[1]);
            if l < 1e-6 {
                continue;
            }
            let n = (l / 2.0).ceil() as usize;
            let at = |s: usize| {
                let s = s as f64 / n as f64;
                [a[0] + (b[0] - a[0]) * s, a[1] + (b[1] - a[1]) * s]
            };
            // triangles are counter-clockwise: the outside is on the right
            let right = [(b[1] - a[1]) / l * 0.15, -(b[0] - a[0]) / l * 0.15];
            for s in 0..n {
                let (p, q) = (at(s), at(s + 1));
                let m = [
                    (p[0] + q[0]) / 2.0 + right[0],
                    (p[1] + q[1]) / 2.0 + right[1],
                ];
                let border = m[0] < clip[0] || m[1] < clip[1] || m[0] > clip[2] || m[1] > clip[3];
                if !border && !inside(m) {
                    out.push((p, q));
                }
            }
        }
    }
    out
}

fn segment_distance(p: P2, a: P2, b: P2) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = (dx * dx + dy * dy).max(1e-12);
    let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0);
    (p[0] - a[0] - dx * t).hypot(p[1] - a[1] - dy * t)
}

/// The flat triangles of a part, counter-clockwise.
fn flat_tris(part: &Part) -> Vec<[P2; 3]> {
    let m = &part.mesh;
    let at = |i: u32| {
        let q = m.positions[i as usize];
        ([q[0] as f64, q[1] as f64], q[2])
    };
    m.indices
        .as_chunks::<3>()
        .0
        .iter()
        .filter_map(|t| {
            let v = t.map(at);
            if v.iter().any(|x| x.1 > 0.1) {
                return None;
            }
            let [a, b, c] = v.map(|x| x.0);
            let cross = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            (cross.abs() > 1e-6).then_some(if cross > 0.0 { [a, b, c] } else { [a, c, b] })
        })
        .collect()
}

/// Mark the points of `g` inside a triangle.
fn mark(cells: &mut [bool], g: &Grid, t: &[P2; 3]) {
    let v = |k: usize, n: usize| (t[k][n] - g.lo[n]) / g.step;
    let y = [v(0, 1), v(1, 1), v(2, 1)];
    let lo = y.iter().cloned().fold(f64::MAX, f64::min).ceil().max(0.0);
    let hi = y
        .iter()
        .cloned()
        .fold(f64::MIN, f64::max)
        .floor()
        .min(g.ny as f64 - 1.0);
    let mut r = lo;
    while r <= hi {
        let (mut a, mut b) = (f64::MAX, f64::MIN);
        for k in 0..3 {
            let q = (k + 1) % 3;
            if (y[k] <= r) != (y[q] <= r) {
                let x = v(k, 0) + (v(q, 0) - v(k, 0)) * (r - y[k]) / (y[q] - y[k]);
                a = a.min(x);
                b = b.max(x);
            }
        }
        let (c0, c1) = (a.ceil().max(0.0), b.floor().min(g.nx as f64 - 1.0));
        if c0 <= c1 {
            let row = r as usize * g.nx;
            cells[row + c0 as usize..=row + c1 as usize].fill(true);
        }
        r += 1.0;
    }
}

/// Where the water of `scene` is, for a level between `lo` and `hi` whose map data ends at
/// `clip`. None without water, or where the level is too large for the grid to follow a canal.
pub fn plan(scene: &Scene, lo: P2, hi: P2, clip: Option<[f64; 4]>) -> Option<Plan> {
    let step = ((hi[0] - lo[0]).max(hi[1] - lo[1]) / 1200.0).max(1.0);
    if step > 2.0 {
        return None;
    }
    let of = |f: &dyn Fn(&str) -> bool| -> Vec<[P2; 3]> {
        scene
            .parts
            .iter()
            .filter(|p| f(&p.name))
            .flat_map(flat_tris)
            .collect()
    };
    let water = of(&crate::water::is_water);
    if water.is_empty() {
        return None;
    }
    let shoal = of(&crate::water::is_shoal);
    // anchored to whole steps, with room round the level
    let first = lo.map(|x| ((x / step).floor() - 1.0) * step);
    let g = Grid {
        lo: first,
        nx: ((hi[0] - first[0]) / step).ceil() as usize + 2,
        ny: ((hi[1] - first[1]) / step).ceil() as usize + 2,
        step,
    };
    let clip = clip.unwrap_or([lo[0], lo[1], hi[0], hi[1]]);
    let field = |tris: &[[P2; 3]]| -> Vec<f32> {
        let mut on = vec![false; g.nx * g.ny];
        for t in tris {
            mark(&mut on, &g, t);
        }
        // past the end of the map data things go on as they were at its edge
        let inner = |v: f64, k: usize| {
            let a = ((clip[k] - g.lo[k]) / step).ceil() + 0.0;
            let b = ((clip[k + 2] - g.lo[k]) / step - 1e-6).floor();
            v.clamp(a, b.max(a)) as usize
        };
        let at = |i: usize, j: usize| (inner(i as f64, 0), inner(j as f64, 1));
        let on: Vec<bool> = (0..g.nx * g.ny)
            .map(|k| {
                let (i, j) = at(k % g.nx, k / g.nx);
                on[(j * g.nx + i).min(on.len() - 1)]
            })
            .collect();
        let off: Vec<bool> = on.iter().map(|x| !x).collect();
        let (a, b) = (distances(&off, g.nx, g.ny), distances(&on, g.nx, g.ny));
        let mut d: Vec<f32> = (0..on.len())
            .map(|k| {
                let c = if on[k] { a[k] - 0.5 } else { b[k] - 0.5 };
                (c * step as f32).min(200.0)
            })
            .collect();
        // near the bank the true distance to the outline
        let mut near = vec![f32::MAX; d.len()];
        for (p, q) in outline(tris, clip) {
            let r = 3.0;
            let c = |v: f64, k: usize| ((v - g.lo[k]) / step).clamp(0.0, 1e6) as usize;
            let (i0, i1) = (
                c(p[0].min(q[0]) - r * step, 0),
                c(p[0].max(q[0]) + r * step, 0),
            );
            let (j0, j1) = (
                c(p[1].min(q[1]) - r * step, 1),
                c(p[1].max(q[1]) + r * step, 1),
            );
            for j in j0..=j1.min(g.ny - 1) {
                for i in i0..=i1.min(g.nx - 1) {
                    let x = segment_distance(g.at(i, j), p, q) as f32;
                    let n = &mut near[j * g.nx + i];
                    *n = n.min(x);
                }
            }
        }
        for j in 0..g.ny {
            for i in 0..g.nx {
                let k = j * g.nx + i;
                // (past the data's end the row at its edge goes on)
                let (a, b) = at(i, j);
                let n = near[b * g.nx + a];
                if n < 2.0 * step as f32 {
                    d[k] = n;
                }
                if !on[k] {
                    d[k] = -d[k];
                }
            }
        }
        d
    };
    let mut d = field(&water);
    if !shoal.is_empty() {
        for (a, b) in d.iter_mut().zip(field(&shoal)) {
            *a = a.min(-b);
        }
    }
    // a point just on the line would leave slivers
    for x in &mut d {
        if x.abs() < 0.02 {
            *x = 0.02f32.copysign(*x);
        }
    }
    let p = Plan::new(g, d, clip);
    (p.wet(0, 0, p.g.nx - 1, p.g.ny - 1) > 0).then_some(p)
}

/// Things people build: with one of these close to the bank it is a quay.
fn is_built(name: &str) -> bool {
    [
        "walls_",
        "roads",
        "sidewalks",
        "ground_paving",
        "ground_parking",
    ]
    .iter()
    .any(|p| name.starts_with(p))
        && !name.starts_with("roads_unpaved")
}

/// Let the water down and close its banks. `ground` is the level's flat ground.
pub fn lower(scene: &mut Scene, ground: &mut Mesh, plan: &Plan) -> Vec<Part> {
    let g = plan.g;
    // how close the nearest built thing is
    let mut built = vec![false; g.nx * g.ny];
    for part in scene.parts.iter().filter(|p| is_built(&p.name)) {
        for q in &part.mesh.positions {
            let (i, j) = (
                ((q[0] as f64 - g.lo[0]) / g.step).round(),
                ((q[1] as f64 - g.lo[1]) / g.step).round(),
            );
            if q[2] < 0.2 && i >= 0.0 && j >= 0.0 && i < g.nx as f64 && j < g.ny as f64 {
                built[j as usize * g.nx + i as usize] = true;
            }
        }
        for t in flat_tris(part) {
            mark(&mut built, &g, &t);
        }
    }
    let town: Vec<f32> = distances(&built, g.nx, g.ny)
        .into_iter()
        .map(|c| 7.0 - c * g.step as f32)
        .collect();
    let town_at = |p: P2| {
        let i = (((p[0] - g.lo[0]) / g.step).round() as usize).min(g.nx - 1);
        let j = (((p[1] - g.lo[1]) / g.step).round() as usize).min(g.ny - 1);
        town[j * g.nx + i] > 0.0
    };

    cut(ground, plan, f32::MAX);
    for part in &mut scene.parts {
        if crate::water::is_water(&part.name) {
            for q in &mut part.mesh.positions {
                if q[2] < 0.1 {
                    q[2] -= SINK as f32;
                }
            }
            continue;
        }
        if part.name.starts_with("interior_") || part.name.starts_with("trees") {
            continue;
        }
        cut(
            &mut part.mesh,
            plan,
            if part.name == "ground_stream" {
                0.1
            } else {
                COVERED
            },
        );
        // a canal drawn as a line goes on through open water: no sides there
        if part.name == "canal_sides" {
            let m = &mut part.mesh;
            let out = |i: u32| {
                let q = m.positions[i as usize];
                plan.at([q[0] as f64, q[1] as f64]) > 0.5
            };
            let keep = m.indices.as_chunks::<3>().0.iter();
            m.indices = keep
                .filter(|t| !t.iter().all(|&i| out(i)))
                .flatten()
                .copied()
                .collect();
            drop_unused(m);
        }
        // walls, piles and posts that stand in the water go down to its bed
        for q in &mut part.mesh.positions {
            if q[2] < 0.015 && q[2] > BED as f32 && plan.at([q[0] as f64, q[1] as f64]) > 0.15 {
                q[2] = BED as f32;
            }
        }
    }

    let mut out = Vec::new();
    let mut add = |name: &str, mat: &str, col, mesh: Mesh| {
        if !mesh.indices.is_empty() {
            out.push(Part {
                name: name.into(),
                material: crate::build::material(mat, col, 0.95),
                mesh,
            });
        }
    };
    let (mut quay, mut bank) = (Mesh::default(), Mesh::default());
    for (a, b) in plan.line() {
        let stone = town_at(a);
        let (m, top) = if stone {
            (&mut quay, 0.1)
        } else {
            (&mut bank, 0.0)
        };
        let v = |p: P2, z: f64| [p[0] as f32, p[1] as f32, z as f32];
        // land on the left of a to b: the face looks right, over the water
        m.quad(v(a, BED), v(b, BED), v(b, top), v(a, top));
    }
    add("quay_walls", "quay_stone", STONE, quay);
    add("banks", "bank_earth", EARTH, bank);
    let d = |k: usize| plan.d[k];
    // the quay's edge stones
    let v: Vec<[f32; 3]> = (0..plan.d.len())
        .map(|k| [0.7 + d(k), -d(k), town[k]])
        .collect();
    add(
        "quay_edges",
        "quay_stone",
        STONE,
        surface(&g, &v, usize::MAX, &|_, _| 0.1),
    );
    // one floor under the whole level, seen only through the water
    if let Some((lo, hi)) = ground.bounds() {
        let floor = crate::mesh::ground(
            [lo[0] as f64, lo[1] as f64],
            [hi[0] as f64, hi[1] as f64],
            BED,
        );
        add("water_bed", "water_bed", MUD, floor);
    }
    out
}

/// Cut the flat, upward faces of a mesh lower than `under` to dry land.
fn cut(m: &mut Mesh, plan: &Plan, under: f32) {
    let g = &plan.g;
    let mut keep: Vec<u32> = Vec::with_capacity(m.indices.len());
    let mut pieces: Vec<(Vec<P2>, f32)> = Vec::new();
    for t in m.indices.as_chunks::<3>().0 {
        let p = t.map(|i| m.positions[i as usize]);
        let z = p[0][2];
        let flat = p
            .iter()
            .all(|q| (q[2] - z).abs() < 0.004 && q[2] < under && q[2] > -0.001);
        let up = m.normals[t[0] as usize][2] > 0.9;
        if !flat || !up {
            keep.extend(t);
            continue;
        }
        // no water under its box: as it is
        let r = |k: usize, n: usize| {
            let v = [p[0][k], p[1][k], p[2][k]].map(|x| (x as f64 - g.lo[k]) / g.step);
            let lo = v.iter().cloned().fold(f64::MAX, f64::min).floor().max(0.0);
            let hi = v.iter().cloned().fold(f64::MIN, f64::max).ceil().max(0.0);
            ((lo as usize).min(n - 1), (hi as usize).min(n - 1))
        };
        let (x, y) = (r(0, g.nx), r(1, g.ny));
        if plan.wet(x.0, y.0, x.1, y.1) == 0 {
            keep.extend(t);
            continue;
        }
        let mut poly: Vec<P2> = p.iter().map(|q| [q[0] as f64, q[1] as f64]).collect();
        if crate::mesh::signed_area(&poly) < 0.0 {
            poly.reverse();
        }
        let mut out = Vec::new();
        plan.carve(poly, &mut out);
        pieces.extend(out.into_iter().map(|p| (p, z)));
    }
    if pieces.is_empty() && keep.len() == m.indices.len() {
        return;
    }
    m.indices = keep;
    for (poly, z) in pieces {
        let first = m.positions.len() as u32;
        for p in &poly {
            m.positions.push([p[0] as f32, p[1] as f32, z]);
            m.normals.push([0.0, 0.0, 1.0]);
        }
        for k in 1..poly.len() as u32 - 1 {
            m.indices.extend([first, first + k, first + k + 1]);
        }
    }
    drop_unused(m);
}

/// Leave out the corners no face uses any more.
fn drop_unused(m: &mut Mesh) {
    let mut to = vec![u32::MAX; m.positions.len()];
    let (mut pos, mut nor) = (Vec::new(), Vec::new());
    for i in &mut m.indices {
        let k = *i as usize;
        if to[k] == u32::MAX {
            to[k] = pos.len() as u32;
            pos.push(m.positions[k]);
            nor.push(m.normals[k]);
        }
        *i = to[k];
    }
    m.positions = pos;
    m.normals = nor;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contour::area;

    fn sheet(name: &str, x: [f32; 2], y: [f32; 2], z: f32) -> Part {
        let mut m = Mesh::default();
        m.quad(
            [x[0], y[0], z],
            [x[1], y[0], z],
            [x[1], y[1], z],
            [x[0], y[1], z],
        );
        Part {
            name: name.into(),
            material: crate::build::material("m", [0.5; 3], 1.0),
            mesh: m,
        }
    }

    #[test]
    fn a_canal_is_cut_into_the_ground_and_walled() {
        // a canal 6 m wide across a 100 m level (cut at 45), a park over it, a street beside
        // it, a wall standing in it and a bridge high over it
        let mut wall = Mesh::default();
        wall.quad(
            [10.0, 0.0, 0.0],
            [12.0, 0.0, 0.0],
            [12.0, 0.0, 5.0],
            [10.0, 0.0, 5.0],
        );
        let mut parts = vec![
            sheet("ground_water", [-45.0, 45.0], [-3.0, 3.0], 0.05),
            sheet("ground_green", [-30.0, 0.0], [-20.0, 20.0], 0.02),
            sheet("roads", [-45.0, 0.0], [4.0, 8.0], 0.03),
            sheet("bridges", [-5.0, 5.0], [-10.0, 10.0], 5.0),
        ];
        parts.push(Part {
            name: "walls_x".into(),
            material: crate::build::material("m", [0.5; 3], 1.0),
            mesh: wall,
        });
        let mut scene = Scene {
            parts,
            ..Default::default()
        };
        let mut ground = crate::mesh::ground([-50.0; 2], [50.0; 2], 0.0);
        let p = plan(
            &scene,
            [-50.0; 2],
            [50.0; 2],
            Some([-45.0, -45.0, 45.0, 45.0]),
        )
        .unwrap();
        let new = lower(&mut scene, &mut ground, &p);
        let near = |a: f64, b: f64| (a - b).abs() < b * 0.01;
        // it runs on to the level's edge, past the end of the data
        assert!(near(area(&ground), 100.0 * 94.0), "{}", area(&ground));
        let part = |n: &str| scene.parts.iter().find(|p| p.name == n).unwrap();
        assert!(near(area(&part("ground_green").mesh), 30.0 * 34.0));
        assert!(near(area(&part("roads").mesh), 45.0 * 4.0));
        assert!(near(area(&part("bridges").mesh), 200.0));
        let z = |n: &str| part(n).mesh.bounds().unwrap().0[2];
        assert!((z("ground_water") + 0.85).abs() < 1e-5);
        assert!((z("walls_x") as f64 - BED).abs() < 1e-5);
        // stone by the street and the wall, earth far from both
        for n in ["quay_walls", "banks", "quay_edges", "water_bed"] {
            assert!(new.iter().any(|p| p.name == n), "{n}");
        }
        // the walls look over the water, not into the ground
        let q = &new.iter().find(|p| p.name == "banks").unwrap().mesh;
        for (a, n) in q.positions.iter().zip(&q.normals) {
            assert!(a[1] * n[1] < 0.0, "{a:?} {n:?}");
        }
    }

    #[test]
    fn a_dry_level_has_no_plan() {
        let scene = Scene {
            parts: vec![sheet("ground_green", [0.0, 9.0], [0.0, 9.0], 0.02)],
            ..Default::default()
        };
        assert!(plan(&scene, [0.0; 2], [50.0; 2], None).is_none());
    }
}
