// SPDX-License-Identifier: MIT OR Apache-2.0
//! The great flat roofs of malls, stores, works and warehouses: air handling units and
//! skylights in rows along the building.
//!
//! None of it is in the map, so this is a guess (the project owner's choice, an exception to
//! CONTRIBUTING rule 2), counted apart; `--no-guessed-big-roofs` leaves it off. A hall for work
//! or goods has long skylights with an extractor here and there; a store has more machines and
//! fewer skylights. Everything keeps off the roof's edges, its courtyards and what else stands
//! on it.

use crate::mesh::{self, Mesh};

type P2 = [f64; 2];

pub const UNITS: &str = "ventilation units on large flat roofs, guessed (--no-guessed-big-roofs)";
pub const SKYLIGHTS: &str = "skylights on large flat roofs, guessed (--no-guessed-big-roofs)";

/// Smaller roofs than this (m²) stay bare.
pub const LARGE: f64 = 1000.0;

/// What the things are made of: casings and frames, fans, glass.
#[derive(Default)]
pub struct Dress {
    pub metal: Mesh,
    pub fans: Mesh,
    pub glass: Mesh,
}

/// Whether a building of this style and these tags has such a roof.
pub fn suits(style: Option<&str>, t: &crate::osm::Tags) -> bool {
    let is = |k: &str, v: &str| t.get(k).is_some_and(|x| x == v);
    // cars, plants or water up there, or a tent
    if is("parking", "rooftop")
        || is("amenity", "parking")
        || is("building", "parking")
        || is("roof:material", "grass")
        || is("roof:material", "glass")
        || is("building", "greenhouse")
    {
        return false;
    }
    is("shop", "mall") || matches!(style, Some("commercial" | "industrial"))
}

/// A box about `c`, `l` along `u` and `w` across, from `z` up `h`, its top going to `top`.
#[allow(clippy::too_many_arguments)]
fn block(c: P2, u: P2, l: f64, w: f64, z: f64, h: f64, m: &mut Mesh, top: Option<&mut Mesh>) {
    let at = |a: f64, b: f64, z: f64| {
        [
            (c[0] + u[0] * a * l / 2.0 - u[1] * b * w / 2.0) as f32,
            (c[1] + u[1] * a * l / 2.0 + u[0] * b * w / 2.0) as f32,
            z as f32,
        ]
    };
    let k = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    for i in 0..4 {
        let (a, b) = (k[i], k[(i + 1) % 4]);
        m.quad(
            at(a.0, a.1, z),
            at(b.0, b.1, z),
            at(b.0, b.1, z + h),
            at(a.0, a.1, z + h),
        );
    }
    let q = k.map(|(a, b)| at(a, b, z + h));
    top.unwrap_or(m).quad(q[0], q[1], q[2], q[3]);
}

/// Dress the roof `ring` with courtyards `holes` at height `z`, off what stands on it (`on_it`,
/// outlines) and off `avoid` (middle, radius). `hall` is a place of work or storage. Returns
/// how many ventilation units and skylights went up.
#[allow(clippy::too_many_arguments)]
pub fn dress(
    ring: &[P2],
    holes: &[Vec<P2>],
    on_it: &[&[P2]],
    avoid: &[(P2, f64)],
    z: f64,
    hall: bool,
    seed: u64,
    out: &mut Dress,
) -> (usize, usize) {
    let n = ring.len();
    let area = mesh::signed_area(ring).abs();
    if n < 3 || area < LARGE {
        return (0, 0);
    }
    // rows along the longest wall
    let Some((a, b)) = (0..n).map(|i| (ring[i], ring[(i + 1) % n])).max_by(|x, y| {
        let l = |s: &(P2, P2)| (s.1[0] - s.0[0]).hypot(s.1[1] - s.0[1]);
        l(x).total_cmp(&l(y))
    }) else {
        return (0, 0);
    };
    let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
    let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for p in ring {
        let d = [p[0] - a[0], p[1] - a[1]];
        let q = [d[0] * u[0] + d[1] * u[1], d[1] * u[0] - d[0] * u[1]];
        for k in 0..2 {
            lo[k] = lo[k].min(q[k]);
            hi[k] = hi[k].max(q[k]);
        }
    }
    // spots so far apart that even the greatest roof has a few hundred at most
    let wider = (area / 40_000.0).sqrt().max(1.0);
    let (along, across) = (11.0 * wider, 13.0 * wider);
    // the machines of a great mall are greater too
    let k = wider.min(1.8);
    let near = |r: &[P2], p: P2, d: f64| {
        (0..r.len()).any(|i| {
            let (a, b) = (r[i], r[(i + 1) % r.len()]);
            let e = [b[0] - a[0], b[1] - a[1]];
            let t = ((p[0] - a[0]) * e[0] + (p[1] - a[1]) * e[1])
                / (e[0] * e[0] + e[1] * e[1]).max(1e-12);
            let t = t.clamp(0.0, 1.0);
            (p[0] - a[0] - e[0] * t).hypot(p[1] - a[1] - e[1] * t) < d
        })
    };
    let free = |p: P2, d: f64| {
        crate::roof::contains(ring, p)
            && !near(ring, p, d)
            && !holes
                .iter()
                .map(|h| &h[..])
                .chain(on_it.iter().copied())
                .any(|h| crate::roof::contains(h, p) || near(h, p, d))
            && avoid
                .iter()
                .all(|(c, r)| (p[0] - c[0]).hypot(p[1] - c[1]) > r + d)
    };
    let steps = |k: usize, by: f64| ((hi[k] - lo[k]) / by).floor() as usize;
    let (cols, rows) = (steps(0, along), steps(1, across));
    let (mut units, mut lights) = (0, 0);
    for j in 0..=rows {
        for i in 0..=cols {
            // the grid sits in the middle of the roof
            let s = [
                (lo[0] + hi[0]) / 2.0 + (i as f64 - cols as f64 / 2.0) * along,
                (lo[1] + hi[1]) / 2.0 + (j as f64 - rows as f64 / 2.0) * across,
            ];
            let p = [
                a[0] + u[0] * s[0] - u[1] * s[1],
                a[1] + u[1] * s[0] + u[0] * s[1],
            ];
            if !free(p, 4.5 * k) {
                continue;
            }
            let pick = crate::seed::unit(seed, &format!("spot{i}:{j}"));
            // a hall: rows of skylights, one spot in six an extractor. A store: machines on
            // every other row, half its spots left empty.
            let light = if hall {
                pick > 0.17
            } else {
                j % 2 == 0 && pick < 0.6
            };
            if light {
                block(
                    p,
                    u,
                    6.0 * k,
                    1.8 * k,
                    z,
                    0.35,
                    &mut out.metal,
                    Some(&mut out.glass),
                );
                lights += 1;
            } else if hall || pick > 0.45 {
                let big = pick > 0.72;
                let (l, w, h) = if big {
                    (4.6 * k, 2.2 * k, 1.9 * k)
                } else {
                    (2.4 * k, 1.6 * k, 1.3 * k)
                };
                block(p, u, l, w, z, h, &mut out.metal, None);
                let fans: &[f64] = if big { &[-1.2, 1.2] } else { &[0.0] };
                for f in fans {
                    let q = [p[0] + u[0] * f * k, p[1] + u[1] * f * k];
                    let r = k * if big { 0.8 } else { 0.6 };
                    let rim = |e: usize| {
                        let t = e as f64 / 10.0 * std::f64::consts::TAU;
                        [
                            (q[0] + r * t.cos()) as f32,
                            (q[1] + r * t.sin()) as f32,
                            (z + h + 0.03) as f32,
                        ]
                    };
                    let mid = [q[0] as f32, q[1] as f32, (z + h + 0.03) as f32];
                    for e in 0..10 {
                        out.fans.tri(mid, rim(e), rim(e + 1));
                    }
                }
                units += 1;
            }
        }
    }
    (units, lights)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_great_roof_is_dressed_off_its_edges_and_what_stands_on_it() {
        let rect = |x0: f64, y0: f64, x1: f64, y1: f64| -> Vec<P2> {
            vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
        };
        let (roof, court, tower) = (
            rect(0.0, 0.0, 120.0, 80.0),
            rect(30.0, 30.0, 50.0, 50.0),
            rect(80.0, 20.0, 100.0, 60.0),
        );
        let run = |hall: bool| {
            let mut d = Dress::default();
            let holes = [court.clone()];
            let n = dress(&roof, &holes, &[&tower], &[], 10.0, hall, 7, &mut d);
            (n, d)
        };
        let ((units, lights), d) = run(true);
        assert!(units > 0 && lights > 2 * units, "{units} {lights}");
        let ((more, fewer), _) = run(false);
        assert!(more > units && fewer < lights, "{more} {fewer}");
        for p in d.metal.positions.iter().chain(&d.glass.positions) {
            let q = [p[0] as f64, p[1] as f64];
            assert!(crate::roof::contains(&roof, q), "{q:?}");
            assert!(!crate::roof::contains(&court, q) && !crate::roof::contains(&tower, q));
            assert!((10.0..12.0).contains(&p[2]));
        }
        assert!(d
            .glass
            .normals
            .iter()
            .chain(&d.fans.normals)
            .all(|n| n[2] > 0.99));
        // the same place, the same roof; a small one stays bare
        assert_eq!(run(true).1.metal.positions, d.metal.positions);
        let small = rect(0.0, 0.0, 30.0, 30.0);
        assert_eq!(
            dress(&small, &[], &[], &[], 0.0, true, 7, &mut Dress::default()),
            (0, 0)
        );
    }
}
