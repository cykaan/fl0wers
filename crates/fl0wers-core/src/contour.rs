// SPDX-License-Identifier: MIT OR Apache-2.0
//! Surfaces with smooth edges out of values on a grid: what the ground cover and the depths of
//! water are drawn with. A surface covers the ground where every one of its values is above
//! zero, cut along the line where one crosses it.

use crate::mesh::Mesh;

type P2 = [f64; 2];

/// A grid of points: `lo` is the first, `nx` x `ny` points `step` metres apart.
#[derive(Clone, Copy, Debug)]
pub struct Grid {
    pub lo: P2,
    pub nx: usize,
    pub ny: usize,
    pub step: f64,
}

impl Grid {
    pub fn at(&self, i: usize, j: usize) -> P2 {
        [
            self.lo[0] + i as f64 * self.step,
            self.lo[1] + j as f64 * self.step,
        ]
    }
}

/// The surface where all `K` values of `v` (row by row) are above zero, at height `z`.
/// `run` is how many whole cells in a row may become one strip: many on flat ground, one
/// where the surface has to follow it.
pub fn surface<const K: usize>(
    g: &Grid,
    v: &[[f32; K]],
    run: usize,
    z: &dyn Fn(f64, f64) -> f64,
) -> Mesh {
    let mut m = Mesh::default();
    let mut fan = |poly: &[P2]| {
        if poly.len() < 3 {
            return;
        }
        let first = m.positions.len() as u32;
        for p in poly {
            m.positions
                .push([p[0] as f32, p[1] as f32, z(p[0], p[1]) as f32]);
            m.normals.push([0.0, 0.0, 1.0]);
        }
        for k in 1..poly.len() as u32 - 1 {
            m.indices.extend([first, first + k, first + k + 1]);
        }
    };
    for j in 0..g.ny.saturating_sub(1) {
        let val = |i: usize, dj: usize| &v[(j + dj) * g.nx + i];
        let up = |x: &[f32; K]| x.iter().all(|a| *a > 0.0);
        let whole =
            |i: usize| up(val(i, 0)) && up(val(i + 1, 0)) && up(val(i, 1)) && up(val(i + 1, 1));
        let mut i = 0;
        while i + 1 < g.nx {
            if whole(i) {
                let mut k = i + 1;
                while k + 1 < g.nx && k - i < run && whole(k) {
                    k += 1;
                }
                fan(&[g.at(i, j), g.at(k, j), g.at(k, j + 1), g.at(i, j + 1)]);
                i = k;
                continue;
            }
            let c = [
                (g.at(i, j), *val(i, 0)),
                (g.at(i + 1, j), *val(i + 1, 0)),
                (g.at(i + 1, j + 1), *val(i + 1, 1)),
                (g.at(i, j + 1), *val(i, 1)),
            ];
            // a value below zero at all four corners: nothing here
            if !(0..K).any(|k| c.iter().all(|x| x.1[k] <= 0.0)) {
                for t in [[0, 1, 2], [0, 2, 3]] {
                    let mut poly = vec![c[t[0]], c[t[1]], c[t[2]]];
                    for k in 0..K {
                        poly = cut(&poly, k);
                    }
                    fan(&poly.iter().map(|x| x.0).collect::<Vec<_>>());
                }
            }
            i += 1;
        }
    }
    m
}

/// The part of a polygon where value `k` is above zero, by linear interpolation.
fn cut<const K: usize>(poly: &[(P2, [f32; K])], k: usize) -> Vec<(P2, [f32; K])> {
    let mut out = Vec::with_capacity(poly.len() + 1);
    for n in 0..poly.len() {
        let (a, b) = (&poly[n], &poly[(n + 1) % poly.len()]);
        let (fa, fb) = (a.1[k], b.1[k]);
        if fa > 0.0 {
            out.push(*a);
        }
        if (fa > 0.0) != (fb > 0.0) {
            let s = fa / (fa - fb);
            let mut v = [0.0; K];
            for (q, x) in v.iter_mut().enumerate() {
                *x = a.1[q] + (b.1[q] - a.1[q]) * s;
            }
            let t = s as f64;
            out.push((
                [
                    a.0[0] + (b.0[0] - a.0[0]) * t,
                    a.0[1] + (b.0[1] - a.0[1]) * t,
                ],
                v,
            ));
        }
    }
    out
}

/// Distance from each cell to the nearest marked one, in cells (exact, between middles):
/// Felzenszwalb and Huttenlocher's two passes. No marked cell at all gives a large number.
pub fn distances(marked: &[bool], nx: usize, ny: usize) -> Vec<f32> {
    const FAR: f64 = 1e12;
    let mut d: Vec<f64> = marked.iter().map(|&m| if m { 0.0 } else { FAR }).collect();
    let n = nx.max(ny);
    let (mut f, mut v, mut z) = (vec![0.0; n], vec![0usize; n], vec![0.0; n + 1]);
    let mut pass = |d: &mut [f64], start: usize, stride: usize, len: usize| {
        for q in 0..len {
            f[q] = d[start + q * stride];
        }
        let mut k = 0;
        v[0] = 0;
        z[0] = f64::MIN;
        z[1] = f64::MAX;
        for q in 1..len {
            loop {
                let p = v[k];
                let s = ((f[q] + (q * q) as f64) - (f[p] + (p * p) as f64)) / (2 * (q - p)) as f64;
                if s <= z[k] && k > 0 {
                    k -= 1;
                    continue;
                }
                k += 1;
                v[k] = q;
                z[k] = s;
                z[k + 1] = f64::MAX;
                break;
            }
        }
        let mut k = 0;
        for q in 0..len {
            while z[k + 1] < q as f64 {
                k += 1;
            }
            let p = v[k];
            d[start + q * stride] = (q as f64 - p as f64).powi(2) + f[p];
        }
    };
    for x in 0..nx {
        pass(&mut d, x, nx, ny);
    }
    for y in 0..ny {
        pass(&mut d, y * nx, 1, nx);
    }
    d.into_iter().map(|x| x.min(FAR).sqrt() as f32).collect()
}

/// Total area of a flat or draped surface, seen from above.
pub fn area(m: &Mesh) -> f64 {
    m.indices
        .chunks(3)
        .map(|t| {
            let p = |k: usize| m.positions[t[k] as usize];
            let (a, b, c) = (p(0), p(1), p(2));
            (((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() / 2.0) as f64
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distances_are_exact() {
        let (nx, ny) = (37, 23);
        let mut m = vec![false; nx * ny];
        for (x, y) in [(3, 4), (30, 2), (12, 20), (13, 20)] {
            m[y * nx + x] = true;
        }
        let d = distances(&m, nx, ny);
        for y in 0..ny {
            for x in 0..nx {
                let best = [(3, 4), (30, 2), (12, 20), (13, 20)]
                    .iter()
                    .map(|&(a, b): &(i32, i32)| {
                        ((x as i32 - a) as f32).hypot((y as i32 - b) as f32)
                    })
                    .fold(f32::MAX, f32::min);
                assert!((d[y * nx + x] - best).abs() < 1e-4, "{x} {y}");
            }
        }
        assert!(distances(&vec![false; nx * ny], nx, ny)[0] > 1e5);
    }

    #[test]
    fn a_disc_comes_out_round_and_a_ring_open() {
        let g = Grid {
            lo: [-50.0, -50.0],
            nx: 51,
            ny: 51,
            step: 2.0,
        };
        let r = |i: usize, j: usize| {
            let p = g.at(i, j);
            p[0].hypot(p[1]) as f32
        };
        let v: Vec<[f32; 2]> = (0..g.ny)
            .flat_map(|j| (0..g.nx).map(move |i| (i, j)))
            .map(|(i, j)| [30.0 - r(i, j), r(i, j) - 10.0])
            .collect();
        for run in [1, 1000] {
            let m = surface(&g, &v, run, &|_, _| 0.0);
            let want = std::f64::consts::PI * (900.0 - 100.0);
            assert!((area(&m) / want - 1.0).abs() < 0.02, "{}", area(&m));
            assert!(m
                .positions
                .iter()
                .all(|p| (9.7..30.3).contains(&p[0].hypot(p[1]))));
        }
    }
}
